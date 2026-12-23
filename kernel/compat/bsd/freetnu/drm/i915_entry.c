/* i915.kmod: Intel's graphics, on top of drm.kmod */
#include <sys/param.h>
#include <sys/device.h>
#include <freetnu.h>
#include "gfx.h"

extern const struct cfattach inteldrm_ca;
extern struct cfdriver inteldrm_cd;

int
kmod_init(void)
{
	return (freetnu_gfx_attach(&inteldrm_ca, &inteldrm_cd, "i915"));
}
