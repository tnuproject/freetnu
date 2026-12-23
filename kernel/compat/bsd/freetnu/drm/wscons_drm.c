/*
 * The console end of the graphics drivers. In OpenBSD a driver gives the
 * framebuffer it has set up to rasops(9), which draws text into it, and
 * attaches wsdisplay(4). Here the kernel has its own text console
 * (kernel/src/drivers/console.rs): it gets the framebuffer, and nothing
 * attaches. What the driver offers wsdisplay is kept, because it is how the
 * brightness of the panel is set.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/device.h>
#include <sys/fcntl.h>
#include <sys/proc.h>
#include <sys/task.h>

#include <dev/wscons/wsconsio.h>
#include <dev/wscons/wsdisplayvar.h>
#include <dev/rasops/rasops.h>

#include <machine/bus.h>

#include <freetnu.h>
#include "gfx.h"

int	(*ws_get_param)(struct wsdisplay_param *);
int	(*ws_set_param)(struct wsdisplay_param *);
int	vga_console_attached;

/* the firmware's display is the console, whichever card it is on */
int
vga_is_console(bus_space_tag_t iot, int type)
{
	return (1);
}

/* what the driver would have given wsdisplay(4) */
static const struct wsdisplay_accessops *ops;
static void *ops_cookie;

int
wsemuldisplaydevprint(void *aux, const char *pnp)
{
	struct wsemuldisplaydev_attach_args *aa = aux;

	ops = aa->accessops;
	ops_cookie = aa->accesscookie;
	return (QUIET);
}

int
wsemuldisplaydevsubmatch(struct device *parent, void *match, void *aux)
{
	return (0);
}

void
wsdisplay_cnattach(const struct wsscreen_descr *type, void *cookie, int ccol,
    int crow, uint32_t defattr)
{
}

/* ---- the panel's brightness ---- */

static int
param(u_long cmd, struct wsdisplay_param *dp)
{
	if (ops == NULL || ops->ioctl == NULL)
		return (ENODEV);
	dp->param = WSDISPLAYIO_PARAM_BRIGHTNESS;
	return ((*ops->ioctl)(ops_cookie, cmd, (caddr_t)dp, FREAD | FWRITE,
	    curproc) == 0 ? 0 : ENODEV);
}

int
freetnu_backlight_get(int *max, int *cur)
{
	struct wsdisplay_param dp;
	int error;

	memset(&dp, 0, sizeof(dp));
	error = param(WSDISPLAYIO_GETPARAM, &dp);
	if (error)
		return (error);
	*max = dp.max - dp.min;
	*cur = dp.curval - dp.min;
	return (0);
}

int
freetnu_backlight_set(int value)
{
	struct wsdisplay_param dp;
	int error;

	memset(&dp, 0, sizeof(dp));
	error = param(WSDISPLAYIO_GETPARAM, &dp);
	if (error)
		return (error);
	dp.curval = MAX(dp.min, MIN(dp.max, dp.min + value));
	return (param(WSDISPLAYIO_SETPARAM, &dp));
}

/* ---- rasops(9) ---- */

static struct wsdisplay_font font = {
	.name = "freetnu", .fontwidth = 8, .fontheight = 16, .stride = 1
};

static int
pack_attr(void *cookie, int fg, int bg, int flags, uint32_t *attr)
{
	*attr = 0;
	return (0);
}

int
rasops_init(struct rasops_info *ri, int wantrows, int wantcols)
{
	ri->ri_font = &font;
	ri->ri_cols = ri->ri_width / font.fontwidth;
	ri->ri_rows = ri->ri_height / font.fontheight;
	ri->ri_emuwidth = ri->ri_width;
	ri->ri_emuheight = ri->ri_height;
	ri->ri_pelbytes = ri->ri_depth / 8;
	ri->ri_origbits = ri->ri_bits;
	ri->ri_ops.pack_attr = pack_attr;
	freetnu_gfx_framebuffer((uint64_t)ri->ri_bits, ri->ri_width,
	    ri->ri_height, ri->ri_stride, ri->ri_depth);
	return (0);
}

int
rasops_alloc_screen(void *v, void **cookiep, int *curxp, int *curyp,
    uint32_t *attrp)
{
	return (ENOMEM);
}

void
rasops_free_screen(void *v, void *cookie)
{
}

int
rasops_show_screen(void *v, void *cookie, int waitok,
    void (*cb)(void *, int, int), void *cbarg)
{
	return (0);
}

int
rasops_load_font(void *v, void *cookie, struct wsdisplay_font *wsf)
{
	return (EINVAL);
}

int
rasops_list_font(void *v, struct wsdisplay_font *wsf)
{
	return (EINVAL);
}

int
rasops_getchar(void *v, int row, int col, struct wsdisplay_charcell *cell)
{
	return (EINVAL);
}

void
rasops_scrollback(void *v, void *cookie, int lines)
{
}

void
rasops_claim_framebuffer(paddr_t base, psize_t size, struct device *dev)
{
}

int
rasops_check_framebuffer(paddr_t base)
{
	return (0);
}
