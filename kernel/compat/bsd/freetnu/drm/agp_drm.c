/*
 * AGP: the bus of graphics cards before 2004, and the name under which the
 * address translation of Intel's chipsets before 2010 (up to generation 5)
 * is driven. Not provided: there is no AGP bridge.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/device.h>
#include <dev/pci/pcivar.h>
#include <dev/pci/agpvar.h>

struct cfdriver intagp_cd = { NULL, "intagp", DV_DULL };

void	*agp_find_device(int unit) { return (NULL); }
enum agp_acquire_state agp_state(void *dev) { return (AGP_ACQUIRE_FREE); }
void	agp_get_info(void *dev, struct agp_info *info) { memset(info, 0, sizeof(*info)); }
int	agp_acquire(void *dev) { return (ENODEV); }
int	agp_release(void *dev) { return (ENODEV); }
int	agp_enable(void *dev, u_int32_t mode) { return (ENODEV); }
