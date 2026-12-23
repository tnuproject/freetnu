/* amdgpu.kmod: AMD graphics from GCN on, on top of drm.kmod */
#include <sys/param.h>
#include <sys/device.h>
#include <freetnu.h>
#include "gfx.h"

extern const struct cfattach amdgpu_ca;
extern struct cfdriver amdgpu_cd;

int
kmod_init(void)
{
	return (freetnu_gfx_attach(&amdgpu_ca, &amdgpu_cd, "amdgpu"));
}
