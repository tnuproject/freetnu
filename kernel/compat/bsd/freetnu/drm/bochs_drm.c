/*
 * The display of QEMU's standard VGA card (and of Bochs and VirtualBox's
 * older one), written for FreeTNU: a card without an accelerator, driven
 * through the same code as the real ones. It is what the graphics stack is
 * tested with in a virtual machine.
 *
 * A buffer lives in normal memory. Showing it copies it (or the part that
 * changed) to the first screenful of video memory; the text console has the
 * second one, and draws into it directly.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/device.h>
#include <sys/malloc.h>

#include <dev/pci/pcivar.h>
#include <dev/pci/pcireg.h>
#include <dev/wscons/wsconsio.h>
#include <dev/wscons/wsdisplayvar.h>
#include <dev/rasops/rasops.h>

#include <drm/clients/drm_client_setup.h>
#include <drm/drm_atomic.h>
#include <drm/drm_atomic_helper.h>
#include <drm/drm_connector.h>
#include <drm/drm_damage_helper.h>
#include <drm/drm_drv.h>
#include <drm/drm_edid.h>
#include <drm/drm_fb_helper.h>
#include <drm/drm_fourcc.h>
#include <drm/drm_framebuffer.h>
#include <drm/drm_gem.h>
#include <drm/drm_gem_atomic_helper.h>
#include <drm/drm_gem_framebuffer_helper.h>
#include <drm/drm_modeset_helper.h>
#include <drm/drm_modeset_helper_vtables.h>
#include <drm/drm_probe_helper.h>

#include <freetnu.h>
#include "gfx.h"

/* the DISPI registers, 16 bits each, at 0x500 of the second BAR */
#define DISPI(reg)		(0x500 + (reg) * 2)
#define DISPI_XRES		1
#define DISPI_YRES		2
#define DISPI_BPP		3
#define DISPI_ENABLE		4
#define  DISPI_ENABLED		0x01
#define  DISPI_LFB		0x40
#define  DISPI_NOCLEAR		0x80
#define DISPI_VIRT_WIDTH	6
#define DISPI_X_OFFSET		8
#define DISPI_Y_OFFSET		9
#define VGA_INPUT_STATUS	0x41a	/* port 0x3da */
#define VGA_ATTRIBUTE		0x400	/* port 0x3c0 */
#define BOCHS_EDID_SIZE		0x400

#define MAX_WIDTH	2560
#define MAX_HEIGHT	1600

struct bochs_softc {
	struct device		 sc_dev;
	struct drm_device	 drm;
	bus_space_tag_t		 memt;
	bus_space_handle_t	 fbh, regh;
	bus_size_t		 fbsize;
	uint8_t			*vram;
	uint32_t		 half;		/* where the console's screen is */
	struct rasops_info	 ro;
	struct drm_plane	 plane;
	struct drm_crtc		 crtc;
	struct drm_encoder	 encoder;
	struct drm_connector	 connector;
};
#define to_bochs(d)	container_of(d, struct bochs_softc, drm)

struct bochs_bo {
	struct drm_gem_object	 base;
	struct vm_page		**pages;	/* wired while the object lives */
	int			 npages;
	int			 console;	/* no pages: it is in video memory */
};
#define to_bo(o)	container_of(o, struct bochs_bo, base)

static void
reg_write(struct bochs_softc *sc, int reg, uint16_t v)
{
	bus_space_write_2(sc->memt, sc->regh, DISPI(reg), v);
}

/* ---- buffers ---- */

static void
bo_free(struct drm_gem_object *obj)
{
	struct bochs_bo *bo = to_bo(obj);

	if (bo->pages != NULL) {
		uvm_obj_unwire(obj->uao, 0, obj->size);
		free(bo->pages, M_DRM, bo->npages * sizeof(*bo->pages));
	}
	drm_gem_object_release(obj);
	free(bo, M_DRM, sizeof(*bo));
}

static const struct drm_gem_object_funcs bo_funcs = { .free = bo_free };

static struct bochs_bo *
bo_create(struct drm_device *dev, size_t size, int console)
{
	struct bochs_bo *bo;
	struct vm_page *pg;
	struct pglist list;
	int i = 0;

	size = round_page(size);
	bo = malloc(sizeof(*bo), M_DRM, M_WAITOK | M_ZERO);
	bo->base.funcs = &bo_funcs;
	if (console) {
		bo->console = 1;
		drm_gem_private_object_init(dev, &bo->base, size);
		return (bo);
	}
	if (drm_gem_object_init(dev, &bo->base, size)) {
		free(bo, M_DRM, sizeof(*bo));
		return (NULL);
	}
	TAILQ_INIT(&list);
	if (uvm_obj_wire(bo->base.uao, 0, size, &list)) {
		drm_gem_object_put(&bo->base);
		return (NULL);
	}
	bo->npages = atop(size);
	bo->pages = malloc(bo->npages * sizeof(*bo->pages), M_DRM, M_WAITOK);
	TAILQ_FOREACH(pg, &list, pageq)
		bo->pages[i++] = pg;
	KASSERT(i == bo->npages);
	return (bo);
}

static int
bochs_dumb_create(struct drm_file *file, struct drm_device *dev,
    struct drm_mode_create_dumb *args)
{
	struct bochs_bo *bo;
	int error;

	args->pitch = roundup(args->width * howmany(args->bpp, 8), 64);
	args->size = round_page((uint64_t)args->pitch * args->height);
	if (args->size == 0 || args->size > (256 << 20))
		return (-EINVAL);
	bo = bo_create(dev, args->size, 0);
	if (bo == NULL)
		return (-ENOMEM);
	error = drm_gem_handle_create(file, &bo->base, &args->handle);
	drm_gem_object_put(&bo->base);
	return (error);
}

static int
bochs_fault(struct drm_gem_object *obj, struct uvm_faultinfo *ufi, off_t off,
    vaddr_t va, vm_page_t *pps, int npages, int centeridx, vm_prot_t access,
    int flags)
{
	struct bochs_bo *bo = to_bo(obj);
	struct vm_map_entry *entry = ufi->entry;
	int i, n, error = 0;

	off -= drm_vma_node_offset_addr(&obj->vma_node);
	if (bo->pages == NULL || off < 0 || off >= obj->size) {
		uvmfault_unlockall(ufi, NULL, &obj->uobj);
		return (EINVAL);
	}
	/* a screen is written from end to end: map ahead */
	n = MIN(16, bo->npages - atop(off));
	for (i = 0; i < n && va + ptoa(i) < entry->end; i++) {
		error = pmap_enter(ufi->orig_map->pmap, va + ptoa(i),
		    VM_PAGE_TO_PHYS(bo->pages[atop(off) + i]),
		    entry->protection, PMAP_CANFAIL | entry->protection);
		if (error)
			break;
	}
	uvmfault_unlockall(ufi, NULL, &obj->uobj);
	return (i > 0 ? 0 : ENOMEM);
}

/* ---- the screen ---- */

static const uint32_t formats[] = { DRM_FORMAT_XRGB8888 };

static const struct drm_mode_config_funcs mode_config_funcs = {
	.fb_create	= drm_gem_fb_create,
	.atomic_check	= drm_atomic_helper_check,
	.atomic_commit	= drm_atomic_helper_commit,
};

/* setting a mode resets where the picture starts: planes come after it */
static const struct drm_mode_config_helper_funcs mode_config_helpers = {
	.atomic_commit_tail = drm_atomic_helper_commit_tail_rpm,
};

static void
copy_rect(struct bochs_softc *sc, struct drm_framebuffer *fb,
    struct drm_rect *r)
{
	struct bochs_bo *bo = to_bo(fb->obj[0]);
	uint32_t pitch = sc->crtc.state->mode.hdisplay * 4;
	size_t off, len, n;
	uint8_t *dst;
	int y;

	for (y = r->y1; y < r->y2; y++) {
		off = fb->offsets[0] + (size_t)y * fb->pitches[0] + r->x1 * 4;
		len = (r->x2 - r->x1) * 4;
		dst = sc->vram + (size_t)y * pitch + r->x1 * 4;
		while (len > 0) {
			n = MIN(len, PAGE_SIZE - (off & PAGE_MASK));
			if (atop(off) >= bo->npages)
				return;
			memcpy(dst, (uint8_t *)freetnu_phystov(VM_PAGE_TO_PHYS(
			    bo->pages[atop(off)])) + (off & PAGE_MASK), n);
			off += n;
			dst += n;
			len -= n;
		}
	}
}

static int
plane_check(struct drm_plane *plane, struct drm_atomic_state *state)
{
	struct drm_plane_state *new =
	    drm_atomic_get_new_plane_state(state, plane);
	struct drm_crtc_state *crtc;

	if (new->crtc == NULL)
		return (0);
	crtc = drm_atomic_get_new_crtc_state(state, new->crtc);
	return (drm_atomic_helper_check_plane_state(new, crtc,
	    DRM_PLANE_NO_SCALING, DRM_PLANE_NO_SCALING, false, true));
}

static void
plane_update(struct drm_plane *plane, struct drm_atomic_state *state)
{
	struct bochs_softc *sc = to_bochs(plane->dev);
	struct drm_plane_state *old =
	    drm_atomic_get_old_plane_state(state, plane);
	struct drm_plane_state *new = plane->state;
	struct drm_rect r;
	uint32_t pitch;

	if (new->fb == NULL || new->crtc == NULL)
		return;
	pitch = new->crtc->state->mode.hdisplay * 4;
	if (to_bo(new->fb->obj[0])->console) {
		reg_write(sc, DISPI_VIRT_WIDTH, new->fb->pitches[0] / 4);
		reg_write(sc, DISPI_X_OFFSET, 0);
		reg_write(sc, DISPI_Y_OFFSET, sc->half / new->fb->pitches[0]);
		return;
	}
	if (old->fb == NULL || to_bo(old->fb->obj[0])->console ||
	    drm_atomic_crtc_needs_modeset(new->crtc->state)) {
		r.x1 = r.y1 = 0;
		r.x2 = MIN(new->fb->width, new->crtc->state->mode.hdisplay);
		r.y2 = MIN(new->fb->height, new->crtc->state->mode.vdisplay);
		copy_rect(sc, new->fb, &r);
	} else if (drm_atomic_helper_damage_merged(old, new, &r))
		copy_rect(sc, new->fb, &r);
	reg_write(sc, DISPI_VIRT_WIDTH, pitch / 4);
	reg_write(sc, DISPI_X_OFFSET, 0);
	reg_write(sc, DISPI_Y_OFFSET, 0);
}

static const struct drm_plane_helper_funcs plane_helper_funcs = {
	.atomic_check	= plane_check,
	.atomic_update	= plane_update,
};

static const struct drm_plane_funcs plane_funcs = {
	.update_plane	= drm_atomic_helper_update_plane,
	.disable_plane	= drm_atomic_helper_disable_plane,
	.destroy	= drm_plane_cleanup,
	.reset		= drm_atomic_helper_plane_reset,
	.atomic_duplicate_state = drm_atomic_helper_plane_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_plane_destroy_state,
};

static void
crtc_enable(struct drm_crtc *crtc, struct drm_atomic_state *state)
{
	struct bochs_softc *sc = to_bochs(crtc->dev);
	struct drm_display_mode *m = &crtc->state->mode;

	/* the attribute controller's "show the picture" bit */
	(void)bus_space_read_1(sc->memt, sc->regh, VGA_INPUT_STATUS);
	bus_space_write_1(sc->memt, sc->regh, VGA_ATTRIBUTE, 0x20);
	reg_write(sc, DISPI_ENABLE, 0);
	reg_write(sc, DISPI_BPP, 32);
	reg_write(sc, DISPI_XRES, m->hdisplay);
	reg_write(sc, DISPI_YRES, m->vdisplay);
	reg_write(sc, DISPI_VIRT_WIDTH, m->hdisplay);
	reg_write(sc, DISPI_ENABLE,
	    DISPI_ENABLED | DISPI_LFB | DISPI_NOCLEAR);
}

static void
crtc_disable(struct drm_crtc *crtc, struct drm_atomic_state *state)
{
	struct bochs_softc *sc = to_bochs(crtc->dev);

	(void)bus_space_read_1(sc->memt, sc->regh, VGA_INPUT_STATUS);
	bus_space_write_1(sc->memt, sc->regh, VGA_ATTRIBUTE, 0);
}

static enum drm_mode_status
crtc_mode_valid(struct drm_crtc *crtc, const struct drm_display_mode *m)
{
	struct bochs_softc *sc = to_bochs(crtc->dev);

	if (m->hdisplay % 8 != 0 ||
	    (uint64_t)m->hdisplay * m->vdisplay * 4 > sc->half)
		return (MODE_MEM);
	return (MODE_OK);
}

static const struct drm_crtc_helper_funcs crtc_helper_funcs = {
	.mode_valid	= crtc_mode_valid,
	.atomic_enable	= crtc_enable,
	.atomic_disable	= crtc_disable,
};

static const struct drm_crtc_funcs crtc_funcs = {
	.reset		= drm_atomic_helper_crtc_reset,
	.destroy	= drm_crtc_cleanup,
	.set_config	= drm_atomic_helper_set_config,
	.page_flip	= drm_atomic_helper_page_flip,
	.atomic_duplicate_state = drm_atomic_helper_crtc_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_crtc_destroy_state,
};

static const struct drm_encoder_funcs encoder_funcs = {
	.destroy	= drm_encoder_cleanup
};

static int
connector_modes(struct drm_connector *c)
{
	struct bochs_softc *sc = to_bochs(c->dev);
	uint8_t *edid;
	int i, n = 0;

	edid = kzalloc(BOCHS_EDID_SIZE, GFP_KERNEL);
	for (i = 0; i < BOCHS_EDID_SIZE; i++)
		edid[i] = bus_space_read_1(sc->memt, sc->regh, i);
	/* (an EDID says how many blocks of 128 bytes follow the first) */
	if (edid[0] == 0 && edid[1] == 0xff && edid[126] < 8 &&
	    drm_edid_is_valid((struct edid *)edid)) {
		drm_connector_update_edid_property(c, (struct edid *)edid);
		n = drm_add_edid_modes(c, (struct edid *)edid);
	}
	kfree(edid);
	if (n == 0) {
		n = drm_add_modes_noedid(c, MAX_WIDTH, MAX_HEIGHT);
		drm_set_preferred_mode(c, 1280, 800);
	}
	return (n);
}

static const struct drm_connector_helper_funcs connector_helper_funcs = {
	.get_modes	= connector_modes
};

static const struct drm_connector_funcs connector_funcs = {
	.fill_modes	= drm_helper_probe_single_connector_modes,
	.destroy	= drm_connector_cleanup,
	.reset		= drm_atomic_helper_connector_reset,
	.atomic_duplicate_state = drm_atomic_helper_connector_duplicate_state,
	.atomic_destroy_state = drm_atomic_helper_connector_destroy_state,
};

/* ---- the text console's screen ---- */

static const struct fb_ops fb_ops = {
	.fb_set_par	= drm_fb_helper_set_par,
	.fb_blank	= drm_fb_helper_blank,
};

static const struct drm_fb_helper_funcs fbdev_funcs = { NULL };

static int
bochs_fbdev_probe(struct drm_fb_helper *h,
    struct drm_fb_helper_surface_size *sizes)
{
	struct bochs_softc *sc = to_bochs(h->dev);
	struct drm_mode_fb_cmd2 cmd = { 0 };
	struct drm_framebuffer *fb;
	struct bochs_bo *bo;
	extern const struct drm_framebuffer_funcs drm_gem_fb_funcs;
	int error;

	cmd.width = sizes->surface_width;
	cmd.height = sizes->surface_height;
	cmd.pixel_format = DRM_FORMAT_XRGB8888;
	cmd.pitches[0] = cmd.width * 4;
	if ((uint64_t)cmd.pitches[0] * cmd.height > sc->half)
		return (-ENOMEM);
	/* the console's screen starts on a line of its own */
	sc->half = roundup(sc->fbsize / 2, cmd.pitches[0]);

	bo = bo_create(h->dev, (size_t)cmd.pitches[0] * cmd.height, 1);
	fb = kzalloc(sizeof(*fb), GFP_KERNEL);
	drm_helper_mode_fill_fb_struct(h->dev, fb,
	    drm_format_info(DRM_FORMAT_XRGB8888), &cmd);
	fb->obj[0] = &bo->base;
	error = drm_framebuffer_init(h->dev, fb, &drm_gem_fb_funcs);
	if (error) {
		kfree(fb);
		drm_gem_object_put(&bo->base);
		return (error);
	}
	h->funcs = &fbdev_funcs;
	h->fb = fb;
	h->info->fbops = &fb_ops;
	drm_fb_helper_fill_info(h->info, h, sizes);

	sc->ro.ri_bits = sc->vram + sc->half;
	sc->ro.ri_depth = 32;
	sc->ro.ri_stride = cmd.pitches[0];
	sc->ro.ri_width = cmd.width;
	sc->ro.ri_height = cmd.height;
	memset(sc->ro.ri_bits, 0, (size_t)cmd.pitches[0] * cmd.height);
	return (0);
}

static const struct drm_driver bochs_driver = {
	.driver_features = DRIVER_GEM | DRIVER_MODESET | DRIVER_ATOMIC,
	.name		= "bochs-drm",
	.desc		= "QEMU standard VGA",
	.major		= 1,
	.dumb_create	= bochs_dumb_create,
	.gem_fault	= bochs_fault,
	.fbdev_probe	= bochs_fbdev_probe,
};

static int
modeset_init(struct bochs_softc *sc)
{
	struct drm_device *dev = &sc->drm;
	int error;

	error = drmm_mode_config_init(dev);
	if (error)
		return (error);
	dev->mode_config.max_width = MAX_WIDTH;
	dev->mode_config.max_height = MAX_HEIGHT;
	dev->mode_config.preferred_depth = 24;
	dev->mode_config.funcs = &mode_config_funcs;
	dev->mode_config.helper_private = &mode_config_helpers;

	error = drm_universal_plane_init(dev, &sc->plane, 1, &plane_funcs,
	    formats, nitems(formats), NULL, DRM_PLANE_TYPE_PRIMARY, NULL);
	if (error)
		return (error);
	drm_plane_helper_add(&sc->plane, &plane_helper_funcs);
	drm_plane_enable_fb_damage_clips(&sc->plane);
	error = drm_crtc_init_with_planes(dev, &sc->crtc, &sc->plane, NULL,
	    &crtc_funcs, NULL);
	if (error)
		return (error);
	drm_crtc_helper_add(&sc->crtc, &crtc_helper_funcs);
	error = drm_encoder_init(dev, &sc->encoder, &encoder_funcs,
	    DRM_MODE_ENCODER_VIRTUAL, NULL);
	if (error)
		return (error);
	sc->encoder.possible_crtcs = 1;
	error = drm_connector_init(dev, &sc->connector, &connector_funcs,
	    DRM_MODE_CONNECTOR_VIRTUAL);
	if (error)
		return (error);
	drm_connector_helper_add(&sc->connector, &connector_helper_funcs);
	drm_connector_attach_edid_property(&sc->connector);
	drm_connector_attach_encoder(&sc->connector, &sc->encoder);
	drm_mode_config_reset(dev);
	return (0);
}

/* ---- attaching ---- */

static int
bochs_match(struct device *parent, void *match, void *aux)
{
	struct pci_attach_args *pa = aux;

	return (PCI_VENDOR(pa->pa_id) == 0x1234 &&
	    PCI_PRODUCT(pa->pa_id) == 0x1111 ? 20 : 0);
}

static void
bochs_attach(struct device *parent, struct device *self, void *aux)
{
	struct bochs_softc *sc = (struct bochs_softc *)self;
	struct pci_attach_args *pa = aux;
	struct drm_device *dev;

	printf("\n");
	sc->memt = pa->pa_memt;
	if (pci_mapreg_map(pa, 0x10, PCI_MAPREG_TYPE_MEM,
	    BUS_SPACE_MAP_LINEAR | BUS_SPACE_MAP_PREFETCHABLE, NULL, &sc->fbh,
	    NULL, &sc->fbsize, 0) ||
	    pci_mapreg_map(pa, 0x18, PCI_MAPREG_TYPE_MEM, 0, NULL, &sc->regh,
	    NULL, NULL, 0)) {
		printf("%s: can't map the card\n", sc->sc_dev.dv_xname);
		return;
	}
	sc->vram = bus_space_vaddr(sc->memt, sc->fbh);
	sc->half = sc->fbsize / 2;

	dev = drm_attach_pci(&bochs_driver, pa, 0, 1, self, &sc->drm);
	if (dev == NULL)
		return;
	if (modeset_init(sc) || drm_dev_register(dev, 0)) {
		printf("%s: no display\n", sc->sc_dev.dv_xname);
		return;
	}
	drm_client_setup(dev, NULL);
	if (sc->ro.ri_bits != NULL)
		rasops_init(&sc->ro, 160, 160);
}

static const struct cfattach bochs_ca = {
	sizeof(struct bochs_softc), bochs_match, bochs_attach
};
static struct cfdriver bochs_cd = { NULL, "bochs", DV_DULL };

int
kmod_init(void)
{
	return (freetnu_gfx_attach(&bochs_ca, &bochs_cd, "bochs"));
}
