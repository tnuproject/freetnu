/*
 * The little of OpenBSD's virtual memory system that the bus code needs:
 * the direct map and address translation.
 *
 * Not provided (and the place to add them, for drivers that need them, as
 * the graphics drivers do): kernel address space without memory
 * (km_alloc with kp_none), pmap_kenter_pa/pmap_kremove, struct vm_page,
 * uvm objects.
 */
#include <sys/param.h>
#include <sys/systm.h>

#include <uvm/uvm_extern.h>

#include <machine/pmap.h>

#include <freetnu.h>

/* FreeTNU's direct map of all physical memory and device memory */
vaddr_t pmap_direct_base, pmap_direct_end;
int	pmap_initialized = 1;
struct pmap kernel_pmap_store;

void
freetnu_uvm_init(void)
{
	pmap_direct_base = (vaddr_t)freetnu_phystov(0);
	pmap_direct_end = pmap_direct_base + (1UL << 44);
}

/* Only the kernel's address space. */
int
pmap_extract(struct pmap *pmap, vaddr_t va, paddr_t *pap)
{
	paddr_t pa;

	if (pmap != pmap_kernel())
		return (0);
	pa = freetnu_vtophys((const void *)va);
	if (pa == 0)
		return (0);
	if (pap != NULL)
		*pap = pa;
	return (1);
}

void
pmap_kenter_pa(vaddr_t va, paddr_t pa, vm_prot_t prot)
{
	panic("pmap_kenter_pa: not provided (see uvm_glue.c)");
}

void
pmap_kremove(vaddr_t sva, vsize_t len)
{
	panic("pmap_kremove: not provided (see uvm_glue.c)");
}
