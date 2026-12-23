/*
 * The little of OpenBSD's virtual memory system that the bus code needs:
 * the direct map, address translation, and mapping pages into the kernel's
 * address space. The rest that the graphics drivers need (struct vm_page,
 * uvm objects, mappings in programs) is in their image: drm/uvm_drm.c.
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
	int cache = 0;

	if (pa & PMAP_WC)
		cache = 1;
	else if (pa & PMAP_NOCACHE)
		cache = 2;
	if (!freetnu_kva_map(va, pa & PMAP_PA_MASK, (prot & PROT_WRITE) != 0,
	    cache))
		panic("pmap_kenter_pa: out of memory for page tables");
}

void
pmap_kremove(vaddr_t sva, vsize_t len)
{
	freetnu_kva_unmap(sva, len);
}
