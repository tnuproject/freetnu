/* radeon.kmod: AMD graphics before GCN 1.2, on top of drm.kmod */
#include <sys/param.h>
#include <sys/device.h>
#include <freetnu.h>
#include "gfx.h"

extern const struct cfattach radeondrm_ca;
extern struct cfdriver radeondrm_cd;

int
kmod_init(void)
{
	return (freetnu_gfx_attach(&radeondrm_ca, &radeondrm_cd, "radeon"));
}
