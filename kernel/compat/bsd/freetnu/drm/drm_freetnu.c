/*
 * drm.kmod's side of kernel/src/compat/gfx.rs: a card opened, controlled
 * and mapped by programs, the list of its outputs, the change between the
 * text console and a graphical program, and the way a driver image attaches
 * to its card.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/conf.h>
#include <sys/device.h>
#include <sys/event.h>
#include <sys/fcntl.h>
#include <sys/malloc.h>
#include <sys/proc.h>
#include <sys/task.h>
#include <sys/uio.h>
#include <sys/vnode.h>

#include <dev/pci/pcivar.h>
#include <dev/pci/pcireg.h>

#include <drm/drm_atomic.h>
#include <drm/drm_atomic_helper.h>
#include <drm/drm_client_event.h>
#include <drm/drm_connector.h>
#include <drm/drm_device.h>
#include <drm/drm_drv.h>
#include <drm/drm_edid.h>
#include <drm/drm_encoder.h>
#include <drm/drm_file.h>
#include <drm/drm_gem.h>
#include <drm/drm_modeset_lock.h>
#include <drm/drm_print.h>

#include <freetnu.h>
#include "gfx.h"

#define DRM_MAJOR	226
#define CLONE_BITS	8	/* CLONE_SHIFT of drm_drv.c */
#define NCLONES		4096

int	drmopen(dev_t, int, int, struct proc *);
int	drmclose(dev_t, int, int, struct proc *);
int	drmread(dev_t, struct uio *, int);
int	drmioctl(dev_t, u_long, caddr_t, int, struct proc *);
paddr_t	drmmmap(dev_t, off_t, int);
struct drm_device *drm_get_device_from_kdev(dev_t);
struct drm_file *drm_find_file_by_minor(struct drm_device *, int);
struct uvm_object *udv_attach_drm(dev_t, vm_prot_t, voff_t, vsize_t);

/* udv_attach_drm() asks whether the device is DRM's */
struct cdevsw cdevsw[DRM_MAJOR + 1] = {
	[DRM_MAJOR] = { .d_mmap = drmmmap }
};

/* the card programs see as card0: the first one a driver runs on */
static struct drm_device *card;
static int card_unit;

static struct drm_atomic_state *saved;	/* see gfx_vt() */
static int text_shown;

/* ---- open files: every one has a minor number of its own ---- */

static uint32_t clones[NCLONES / 32] = { 1 };	/* 0 is the node itself */

static int
gfx_open(int unit, int flags, int *minorp)
{
	int i, m, error, oflags = FREAD | FWRITE;

	if (card == NULL)
		return (ENXIO);
	for (i = 0; i < NCLONES; i++)
		if ((clones[i / 32] & (1U << (i % 32))) == 0)
			break;
	if (i == NCLONES)
		return (EMFILE);
	clones[i / 32] |= 1U << (i % 32);
	m = (i << CLONE_BITS) | (unit + card_unit);
	error = drmopen(makedev(DRM_MAJOR, m), oflags, S_IFCHR, curproc);
	if (error) {
		clones[i / 32] &= ~(1U << (i % 32));
		return (error);
	}
	*minorp = m;
	return (0);
}

static void
gfx_close(int m)
{
	int i = m >> CLONE_BITS;

	drmclose(makedev(DRM_MAJOR, m), FREAD | FWRITE, S_IFCHR, curproc);
	/* the program whose picture was to come back is gone */
	if (saved != NULL && card->master == NULL) {
		drm_atomic_state_put(saved);
		saved = NULL;
	}
	clones[i / 32] &= ~(1U << (i % 32));
}

/* Does this request change what is on the screen? */
static int
shows(u_long cmd, caddr_t data)
{
	switch (cmd) {
	case DRM_IOCTL_MODE_ATOMIC:
		return ((((struct drm_mode_atomic *)data)->flags &
		    DRM_MODE_ATOMIC_TEST_ONLY) == 0);
	case DRM_IOCTL_MODE_SETCRTC:
	case DRM_IOCTL_MODE_PAGE_FLIP:
	case DRM_IOCTL_MODE_SETPLANE:
	case DRM_IOCTL_MODE_DIRTYFB:
	case DRM_IOCTL_MODE_CURSOR:
	case DRM_IOCTL_MODE_CURSOR2:
		return (1);
	}
	return (0);
}

static int
gfx_ioctl(int m, u_long cmd, caddr_t data)
{
	int error;

	/* (kernel code is not interrupted between the test and the sleep) */
	while (text_shown && shows(cmd, data)) {
		error = tsleep_nsec(&text_shown, PWAIT | PCATCH, "drmvt",
		    INFSLP);
		if (error)
			return (error);
	}
	return (drmioctl(makedev(DRM_MAJOR, m), cmd, data, FREAD | FWRITE,
	    curproc));
}

static int
gfx_read(int m, void *buf, size_t len, size_t *done)
{
	struct iovec iov = { buf, len };
	struct uio uio;
	int error;

	memset(&uio, 0, sizeof(uio));
	uio.uio_iov = &iov;
	uio.uio_iovcnt = 1;
	uio.uio_resid = len;
	uio.uio_segflg = UIO_SYSSPACE;
	uio.uio_rw = UIO_READ;
	uio.uio_procp = curproc;
	/* the kernel does the waiting, with the poll function below */
	error = drmread(makedev(DRM_MAJOR, m), &uio, IO_NDELAY);
	*done = len - uio.uio_resid;
	return (error);
}

static int
gfx_poll(int m)
{
	struct drm_device *dev = drm_get_device_from_kdev(m);
	struct drm_file *f;
	int ready;

	if (dev == NULL)
		return (0);
	/* (no lock: nothing else runs, and nothing here sleeps) */
	f = drm_find_file_by_minor(dev, m);
	if (f == NULL)
		return (0);
	mtx_enter(&dev->event_lock);
	ready = !list_empty(&f->event_list);
	mtx_leave(&dev->event_lock);
	return (ready);
}

static void *
gfx_mmap(int m, int prot, uint64_t off, uint64_t len)
{
	return (udv_attach_drm(makedev(DRM_MAJOR, m), prot, off, len));
}

static void
gfx_uobj_rele(void *v)
{
	struct uvm_object *uobj = v;

	if (uobj->pgops != NULL && uobj->pgops->pgo_detach != NULL)
		(*uobj->pgops->pgo_detach)(uobj);
}

/* ---- the outputs, for /sys/class/drm ---- */

static struct task outputs_task;

static void
outputs(void *arg)
{
	struct drm_device *dev = arg;
	struct drm_connector_list_iter iter;
	struct drm_connector *c;
	struct drm_display_mode *mode;
	struct freetnu_connector *list;
	int i, n = 0, max = 32;
	char *names;
	size_t len;

	if (!drm_core_check_feature(dev, DRIVER_MODESET))
		return;
	list = malloc(max * sizeof(*list), M_DRM, M_WAITOK | M_ZERO);
	mutex_lock(&dev->mode_config.mutex);
	drm_connector_list_iter_begin(dev, &iter);
	drm_for_each_connector_iter(c, &iter) {
		if (n == max ||
		    c->connector_type == DRM_MODE_CONNECTOR_WRITEBACK)
			continue;
		names = malloc(4096, M_DRM, M_WAITOK | M_ZERO);
		len = 0;
		list_for_each_entry(mode, &c->modes, head) {
			if (len + strlen(mode->name) + 2 > 4096)
				break;
			len += snprintf(names + len, 4096 - len, "%s\n",
			    mode->name);
		}
		list[n].name = c->name;
		list[n].connected = c->status == connector_status_connected;
		list[n].enabled = c->encoder != NULL ||
		    (c->state != NULL && c->state->crtc != NULL);
		if (c->edid_blob_ptr != NULL) {
			list[n].edid = c->edid_blob_ptr->data;
			list[n].edid_len = c->edid_blob_ptr->length;
		}
		list[n].modes = names;
		n++;
	}
	drm_connector_list_iter_end(&iter);
	freetnu_gfx_connectors(list, n);
	mutex_unlock(&dev->mode_config.mutex);
	for (i = 0; i < n; i++)
		free((void *)list[i].modes, M_DRM, 4096);
	free(list, M_DRM, max * sizeof(*list));
}

/*
 * DRM tells the watchers of the device that something changed: a monitor
 * was plugged in or out, or the brightness was set.
 */
void
knote_locked(struct klist *list, long hint)
{
	if (card != NULL && list == &card->note)
		task_add(systq, &outputs_task);
}

/* ---- text console and graphical program ---- */

/*
 * The text console is shown: the driver's own framebuffer goes on all
 * outputs, whoever is master. What the graphical program had set up is
 * remembered and comes back with it. The program is not told: a request of
 * its that would change the screen waits until it has the screen again.
 */
static struct drm_atomic_state *
save_state(struct drm_device *dev)
{
	struct drm_modeset_acquire_ctx ctx;
	struct drm_atomic_state *state = NULL;
	int ret;

	DRM_MODESET_LOCK_ALL_BEGIN(dev, ctx, 0, ret);
	state = drm_atomic_helper_duplicate_state(dev, &ctx);
	ret = IS_ERR(state) ? PTR_ERR(state) : 0;
	DRM_MODESET_LOCK_ALL_END(dev, ctx, ret);
	return (ret ? NULL : state);
}

static int
restore_state(struct drm_device *dev, struct drm_atomic_state *state)
{
	struct drm_modeset_acquire_ctx ctx;
	int ret;

	DRM_MODESET_LOCK_ALL_BEGIN(dev, ctx, 0, ret);
	ret = drm_atomic_helper_commit_duplicated_state(state, &ctx);
	DRM_MODESET_LOCK_ALL_END(dev, ctx, ret);
	drm_atomic_state_put(state);
	return (ret);
}

static void
gfx_vt(int what)
{
	struct drm_atomic_state *state;
	int ret;

	if (card == NULL)
		return;
	if (what != GFX_VT_BACK) {
		text_shown = what == GFX_VT_AWAY;
		if (text_shown && saved == NULL &&
		    drm_drv_uses_atomic_modeset(card))
			saved = save_state(card);
		drm_client_dev_restore(card, true);
		return;
	}
	if ((state = saved) != NULL) {
		saved = NULL;
		ret = restore_state(card, state);
		if (ret)
			printf("drm: the screen could not be given back: %d\n",
			    ret);
	}
	text_shown = 0;
	wakeup(&text_shown);
}

static struct freetnu_gfx_ops gfx_ops = {
	.open		= gfx_open,
	.close		= gfx_close,
	.ioctl		= gfx_ioctl,
	.read		= gfx_read,
	.poll		= gfx_poll,
	.mmap		= gfx_mmap,
	.fault		= freetnu_uvm_fault,
	.uobj_rele	= gfx_uobj_rele,
	.file_rele	= freetnu_file_rele,
	.file_poll	= freetnu_file_poll,
	.file_ioctl	= freetnu_file_ioctl,
	.file_size	= freetnu_file_size,
	.file_mmap	= freetnu_file_mmap,
	.file_label	= freetnu_file_label,
	.vt		= gfx_vt,
};

/* ---- attaching ---- */

extern struct cfdriver drm_cd;
extern const struct cfattach drm_ca;
static long drm_loc[] = { -1 };		/* primary: not specified */
static long pci_loc[] = { -1, -1 };	/* any device, any function */

static struct freetnu_cfimage *
cfimage(const struct cfattach *ca, struct cfdriver *cd, long *loc,
    const char *parent)
{
	static short no_parents[] = { -1 };
	struct freetnu_cfimage *im;

	im = malloc(sizeof(*im), M_DEVBUF, M_WAITOK | M_ZERO);
	im->cf.cf_attach = ca;
	im->cf.cf_driver = cd;
	im->cf.cf_fstate = FSTATE_STAR;
	im->cf.cf_loc = loc;
	im->cf.cf_parents = no_parents;
	im->parent = parent;
	freetnu_config_image(im);
	return (im);
}

/* A card that a driver runs on becomes card0, if there is none yet. */
static void
card_found(void)
{
	struct drm_softc *sc;
	struct drm_device *dev;
	int i;

	for (i = 0; i < drm_cd.cd_ndevs && card == NULL; i++) {
		sc = drm_cd.cd_devs[i];
		if (sc == NULL || (dev = sc->sc_drm) == NULL ||
		    dev->dev_private == NULL || !dev->registered)
			continue;
		card = dev;
		card_unit = i;
		task_set(&outputs_task, outputs, dev);
		freetnu_gfx_card_up(dev->pdev->bus->number,
		    PCI_SLOT(dev->pdev->devfn), PCI_FUNC(dev->pdev->devfn),
		    dev->driver->name,
		    drm_core_check_feature(dev, DRIVER_RENDER));
		outputs(dev);
	}
}

int
freetnu_gfx_attach(const struct cfattach *ca, struct cfdriver *cd,
    const char *name)
{
	int found;

	cfimage(ca, cd, pci_loc, "pci");
	cfimage(&drm_ca, &drm_cd, drm_loc, cd->cd_name);
	found = freetnu_pci_probe_class(PCI_CLASS_DISPLAY);
	card_found();
	if (found == 0)
		printf("%s: no device for this driver\n", name);
	return (found != 0 && card != NULL ? 0 : ENXIO);
}

int
kmod_init(void)
{
	freetnu_uvm_drm_init();
	freetnu_acpi_drm_init();
	freetnu_gfx_register(&gfx_ops);
	return (0);
}
