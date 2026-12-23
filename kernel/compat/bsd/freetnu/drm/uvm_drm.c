/*
 * The parts of OpenBSD's virtual memory system that the graphics drivers
 * use: pages with a structure each, anonymous objects (the memory of buffer
 * objects), mappings of scattered pages, and page faults on objects.
 *
 * The page structures are one array over all physical addresses, filled in
 * when it is touched (kernel/src/mm/kva.rs), so a page is found by
 * arithmetic. A page belongs to whoever allocated it; there are no page
 * queues and no paging out: a driver gives memory back when it is asked to.
 *
 * All of this runs with the kernel lock held.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/malloc.h>
#include <sys/memrange.h>
#include <sys/proc.h>
#include <sys/rwlock.h>
#include <sys/uio.h>

#include <uvm/uvm_extern.h>
#include <uvm/uvm.h>
#include <uvm/uvm_page.h>
#include <uvm/uvm_fault.h>

#include <machine/pmap.h>
#include <machine/cpu.h>

#include <freetnu.h>
#include "gfx.h"

#define PAGES		((struct vm_page *)0xffffb00000000000UL)
CTASSERT(sizeof(struct vm_page) == 128);

int	physmem;
static struct vm_map kernel_map_store;
struct vm_map *kernel_map = &kernel_map_store;

/* ---- pages ---- */

static void
page_fill(uint64_t va)
{
	struct vm_page *pg = (struct vm_page *)va;
	paddr_t pa = ptoa((paddr_t)(pg - PAGES));
	int i;

	for (i = 0; i < PAGE_SIZE / sizeof(*pg); i++)
		pg[i].phys_addr = pa + ptoa((paddr_t)i);
}

struct vm_page *
PHYS_TO_VM_PAGE(paddr_t pa)
{
	return (atop(pa) < (1UL << 32) ? &PAGES[atop(pa)] : NULL);
}

struct vm_page *
uvm_atopg(vaddr_t va)
{
	paddr_t pa = freetnu_vtophys((const void *)va);

	if (pa == 0)
		panic("uvm_atopg: %lx is not mapped", va);
	return (PHYS_TO_VM_PAGE(pa));
}

/*
 * Device memory with page structures (the memory of a graphics card): all
 * of it is mapped write-combining into programs unless the driver says
 * otherwise. OpenBSD's drivers set a flag in every page for that; here the
 * range is remembered instead.
 */
static struct {
	paddr_t	start, end;
} devmem[16];
static int ndevmem;

void
uvm_page_physload(paddr_t start, paddr_t end, paddr_t avail_start,
    paddr_t avail_end, int flags)
{
	int i;

	for (i = 0; i < ndevmem; i++)
		if (devmem[i].start == start && devmem[i].end == end)
			return;
	if (ndevmem == nitems(devmem)) {
		printf("uvm_page_physload: no room for %lx-%lx\n",
		    ptoa(start), ptoa(end));
		return;
	}
	devmem[ndevmem].start = start;
	devmem[ndevmem].end = end;
	ndevmem++;
}

static int
is_devmem(paddr_t pa)
{
	int i;

	for (i = 0; i < ndevmem; i++)
		if (atop(pa) >= devmem[i].start && atop(pa) < devmem[i].end)
			return (1);
	return (0);
}

static void
page_init(struct vm_page *pg)
{
	pg->pg_flags = 0;
	pg->wire_count = 0;
	pg->uobject = NULL;
	pg->uanon = NULL;
	pg->offset = 0;
}

/*
 * `size' bytes of pages below `high'. With nsegs == 1 they are contiguous.
 * Memory that cannot be had now is asked for again for a second if the
 * caller can wait.
 */
int
uvm_pglistalloc(psize_t size, paddr_t low, paddr_t high, paddr_t alignment,
    paddr_t boundary, struct pglist *rlist, int nsegs, int flags)
{
	size_t i, n = atop(round_page(size));
	size_t run = nsegs == 1 ? n : 1, done = 0;
	size_t align = MAX(atop(alignment), 1);
	int tries = 0;
	struct vm_page *pg;
	paddr_t pa;

	/* a run that is aligned to its size crosses no larger boundary */
	if (boundary != 0)
		while (align < run)
			align <<= 1;
	while (done < n) {
		pa = freetnu_contig_alloc(run, align, high);
		if (pa == 0) {
			if ((flags & UVM_PLA_WAITOK) && run == 1 && !cold &&
			    freetnu_can_sleep() && ++tries < 100) {
				tsleep_nsec(&nowake, PVM, "pglist",
				    MSEC_TO_NSEC(10));
				continue;
			}
			while ((pg = TAILQ_FIRST(rlist)) != NULL && done > 0) {
				TAILQ_REMOVE(rlist, pg, pageq);
				freetnu_gfx_page_free(VM_PAGE_TO_PHYS(pg));
				done--;
			}
			return (ENOMEM);
		}
		if (flags & UVM_PLA_ZERO)
			memset((void *)PMAP_DIRECT_MAP(pa), 0, ptoa(run));
		pg = PHYS_TO_VM_PAGE(pa);
		for (i = 0; i < run; i++) {
			page_init(&pg[i]);
			TAILQ_INSERT_TAIL(rlist, &pg[i], pageq);
		}
		done += run;
	}
	return (0);
}

static void
page_free(struct vm_page *pg)
{
	pg->pg_flags = 0;
	pg->uobject = NULL;
	freetnu_gfx_page_free(VM_PAGE_TO_PHYS(pg));
}

void
uvm_pglistfree(struct pglist *list)
{
	struct vm_page *pg;

	while ((pg = TAILQ_FIRST(list)) != NULL) {
		TAILQ_REMOVE(list, pg, pageq);
		page_free(pg);
	}
}

void
uvm_pagecopy(struct vm_page *src, struct vm_page *dst)
{
	memcpy((void *)PMAP_DIRECT_MAP(VM_PAGE_TO_PHYS(dst)),
	    (void *)PMAP_DIRECT_MAP(VM_PAGE_TO_PHYS(src)), PAGE_SIZE);
}

void
pmap_zero_page(struct vm_page *pg)
{
	memset((void *)PMAP_DIRECT_MAP(VM_PAGE_TO_PHYS(pg)), 0, PAGE_SIZE);
}

void
uvm_wait(const char *wmsg)
{
	if (!cold && freetnu_can_sleep())
		tsleep_nsec(&nowake, PVM, wmsg, MSEC_TO_NSEC(10));
}

/* ---- objects ---- */

static const struct uvm_pagerops aobj_ops;

struct aobj {
	struct uvm_object	a_obj;
	size_t			a_npages;
	struct vm_page		**a_pages;
};

void
uvm_obj_init(struct uvm_object *uobj, const struct uvm_pagerops *pgops,
    int refs)
{
	/* i915 does this again at every mmap of an object */
	if (uobj->vmobjlock == NULL) {
		uobj->vmobjlock = malloc(sizeof(struct rwlock), M_DRM,
		    M_WAITOK | M_ZERO);
		rw_init(uobj->vmobjlock, "uobjlk");
	}
	uobj->pgops = pgops;
	RBT_INIT(uvm_objtree, &uobj->memt);
	uobj->uo_npages = 0;
	uobj->uo_refs = refs;
}

void
uvm_obj_destroy(struct uvm_object *uobj)
{
	free(uobj->vmobjlock, M_DRM, sizeof(struct rwlock));
	uobj->vmobjlock = NULL;
}

/* An anonymous object: zeroes until written. Pages come when needed. */
struct uvm_object *
uao_create(vsize_t size, int flags)
{
	struct aobj *a;

	a = malloc(sizeof(*a), M_DRM, M_WAITOK | M_ZERO);
	a->a_npages = atop(round_page(size));
	a->a_pages = mallocarray(MAX(a->a_npages, 1), sizeof(struct vm_page *),
	    M_DRM, M_WAITOK | M_ZERO);
	uvm_obj_init(&a->a_obj, &aobj_ops, 1);
	return (&a->a_obj);
}

void
uao_reference(struct uvm_object *uobj)
{
	uobj->uo_refs++;
}

static void
aobj_free_range(struct aobj *a, size_t first, size_t last)
{
	size_t i;

	for (i = first; i < last && i < a->a_npages; i++) {
		if (a->a_pages[i] == NULL || a->a_pages[i]->wire_count != 0)
			continue;
		freetnu_gfx_user_revoke(VM_PAGE_TO_PHYS(a->a_pages[i]));
		page_free(a->a_pages[i]);
		a->a_pages[i] = NULL;
		a->a_obj.uo_npages--;
	}
}

void
uao_detach(struct uvm_object *uobj)
{
	struct aobj *a = (struct aobj *)uobj;
	size_t i;

	if (--uobj->uo_refs > 0)
		return;
	for (i = 0; i < a->a_npages; i++)
		if (a->a_pages[i] != NULL)
			a->a_pages[i]->wire_count = 0;
	aobj_free_range(a, 0, a->a_npages);
	free(a->a_pages, M_DRM,
	    MAX(a->a_npages, 1) * sizeof(struct vm_page *));
	uvm_obj_destroy(uobj);
	free(a, M_DRM, sizeof(*a));
}

static struct vm_page *
aobj_page(struct aobj *a, size_t i)
{
	struct pglist one;
	struct vm_page *pg;

	if (i >= a->a_npages)
		return (NULL);
	if ((pg = a->a_pages[i]) != NULL)
		return (pg);
	TAILQ_INIT(&one);
	if (uvm_pglistalloc(PAGE_SIZE, 0, -1, 0, 0, &one, 1,
	    UVM_PLA_WAITOK | UVM_PLA_ZERO) != 0)
		return (NULL);
	pg = TAILQ_FIRST(&one);
	/* the allocation may have slept, and someone else been here */
	if (a->a_pages[i] != NULL) {
		page_free(pg);
		return (a->a_pages[i]);
	}
	pg->uobject = &a->a_obj;
	pg->offset = ptoa((voff_t)i);
	a->a_pages[i] = pg;
	a->a_obj.uo_npages++;
	return (pg);
}

int
uvm_obj_wire(struct uvm_object *uobj, voff_t start, voff_t end,
    struct pglist *list)
{
	struct aobj *a = (struct aobj *)uobj;
	struct vm_page *pg;
	size_t i;

	KASSERT(uobj->pgops == &aobj_ops);
	for (i = atop(start); i < atop(round_page(end)); i++) {
		pg = aobj_page(a, i);
		if (pg == NULL) {
			uvm_obj_unwire(uobj, start, ptoa((voff_t)i));
			return (ENOMEM);
		}
		pg->wire_count++;
		if (list != NULL)
			TAILQ_INSERT_TAIL(list, pg, pageq);
	}
	return (0);
}

void
uvm_obj_unwire(struct uvm_object *uobj, voff_t start, voff_t end)
{
	struct aobj *a = (struct aobj *)uobj;
	size_t i;

	KASSERT(uobj->pgops == &aobj_ops);
	for (i = atop(start); i < atop(round_page(end)) && i < a->a_npages; i++)
		if (a->a_pages[i] != NULL && a->a_pages[i]->wire_count > 0)
			a->a_pages[i]->wire_count--;
}

static boolean_t
aobj_flush(struct uvm_object *uobj, voff_t start, voff_t stop, int flags)
{
	struct aobj *a = (struct aobj *)uobj;

	if ((flags & PGO_FREE) == 0)
		return (TRUE);
	if (flags & PGO_ALLPAGES)
		aobj_free_range(a, 0, a->a_npages);
	else
		aobj_free_range(a, atop(start), atop(round_page(stop)));
	return (TRUE);
}

static int
aobj_fault(struct uvm_faultinfo *ufi, vaddr_t va, vm_page_t *pps, int npages,
    int centeridx, vm_fault_t type, vm_prot_t access, int flags)
{
	struct vm_map_entry *entry = ufi->entry;
	struct aobj *a = (struct aobj *)entry->object.uvm_obj;
	struct vm_page *pg;
	size_t i = atop(entry->offset + (va - entry->start));

	if (i >= a->a_npages)
		return (EACCES);
	if ((pg = aobj_page(a, i)) == NULL)
		return (ENOMEM);
	return (pmap_enter(ufi->orig_map->pmap, va, VM_PAGE_TO_PHYS(pg),
	    entry->protection, PMAP_CANFAIL));
}

static const struct uvm_pagerops aobj_ops = {
	.pgo_reference	= uao_reference,
	.pgo_detach	= uao_detach,
	.pgo_fault	= aobj_fault,
	.pgo_flush	= aobj_flush,
};

/* ---- mappings ---- */

/*
 * The address space of a program, as the fault handlers see it: they only
 * pass the pmap on to pmap_enter. They enter more pages than the one that
 * is missing, up to the whole object, so what is outside of the mapping
 * (part of it may have been unmapped since) is left out here.
 */
struct user_pmap {
	struct pmap	pm;
	const void	*space;
	vaddr_t		lo, hi;
	int		wc;
};
#define PMAP_TYPE_USER	0x55534552

static int
page_cache(paddr_t pa)
{
	if (pa & PMAP_NOCACHE)
		return (FREETNU_UC);
	if (pa & PMAP_WC)
		return (FREETNU_WC);
	pa = trunc_page(pa);
	if (is_devmem(pa) || (PHYS_TO_VM_PAGE(pa) != NULL &&
	    (PHYS_TO_VM_PAGE(pa)->pg_flags & PG_PMAP_WC)))
		return (FREETNU_WC);
	return (FREETNU_WB);
}

int
pmap_enter(struct pmap *pm, vaddr_t va, paddr_t pa, vm_prot_t prot, int flags)
{
	struct user_pmap *up = (struct user_pmap *)pm;
	int cache = page_cache(pa);

	pa &= PMAP_PA_MASK;
	if (pm == pmap_kernel())
		return (freetnu_kva_map(va, pa, (prot & PROT_WRITE) != 0,
		    cache) ? 0 : ENOMEM);
	KASSERT(pm->pm_type == PMAP_TYPE_USER);
	if (va < up->lo || va >= up->hi)
		return (0);
	if (up->wc && cache == FREETNU_WB)
		cache = FREETNU_WC;
	return (freetnu_gfx_user_enter(up->space, va, pa,
	    prot & (PROT_READ | PROT_WRITE | PROT_EXEC), cache) ? 0 : ENOMEM);
}

void
pmap_remove(struct pmap *pm, vaddr_t start, vaddr_t end)
{
	KASSERT(pm == pmap_kernel());
	freetnu_kva_unmap(start, end - start);
}

/* Take a page away from every program that has it mapped. */
void
pmap_page_remove(struct vm_page *pg)
{
	freetnu_gfx_user_revoke(VM_PAGE_TO_PHYS(pg));
}

/* the locks a fault handler gives back: none are held here */
void
uvmfault_unlockall(struct uvm_faultinfo *ufi, struct vm_amap *amap,
    struct uvm_object *uobj)
{
}

int
freetnu_uvm_fault(void *obj, const void *space, const struct freetnu_fault *f)
{
	struct uvm_object *uobj = obj;
	struct user_pmap up;
	struct vm_map map;
	struct vm_map_entry entry;
	struct uvm_faultinfo ufi;
	vm_page_t pg = NULL;

	if (uobj->pgops == NULL || uobj->pgops->pgo_fault == NULL)
		return (EACCES);
	memset(&up, 0, sizeof(up));
	up.pm.pm_type = PMAP_TYPE_USER;
	up.space = space;
	up.lo = f->lo;
	up.hi = f->hi;
	up.wc = f->wc;

	memset(&map, 0, sizeof(map));
	map.pmap = &up.pm;
	memset(&entry, 0, sizeof(entry));
	entry.start = f->start;
	entry.end = f->end;
	entry.offset = f->offset;
	entry.object.uvm_obj = uobj;
	entry.etype = UVM_ET_OBJ;
	entry.protection = entry.max_protection = f->prot;

	memset(&ufi, 0, sizeof(ufi));
	ufi.orig_map = ufi.map = &map;
	ufi.orig_rvaddr = f->addr;
	ufi.orig_size = ufi.size = PAGE_SIZE;
	ufi.entry = &entry;
	return ((*uobj->pgops->pgo_fault)(&ufi, f->addr, &pg, 1, 0,
	    VM_FAULT_INVALID, f->write ? PROT_WRITE : PROT_READ, 0));
}

/* Map an object into the current program (i915's older mmap ioctl). */
int
uvm_map(struct vm_map *map, vaddr_t *addr, vsize_t size,
    struct uvm_object *uobj, voff_t off, vsize_t align, unsigned int flags)
{
	uint64_t va;

	va = freetnu_gfx_user_map(uobj, off, size, UVM_PROTECTION(flags), 0);
	if (va == 0)
		return (ENOMEM);
	*addr = va;
	return (0);
}

/* ---- the rest ---- */

int
uiomove(void *cp, size_t n, struct uio *uio)
{
	struct iovec *iov;
	size_t cnt;
	int error;

	while (n > 0 && uio->uio_resid > 0) {
		iov = uio->uio_iov;
		cnt = MIN(iov->iov_len, n);
		if (cnt == 0) {
			uio->uio_iov++;
			uio->uio_iovcnt--;
			continue;
		}
		if (uio->uio_segflg == UIO_USERSPACE) {
			error = uio->uio_rw == UIO_READ ?
			    copyout(cp, iov->iov_base, cnt) :
			    copyin(iov->iov_base, cp, cnt);
			if (error)
				return (error);
		} else if (uio->uio_rw == UIO_READ)
			memcpy(iov->iov_base, cp, cnt);
		else
			memcpy(cp, iov->iov_base, cnt);
		iov->iov_base = (char *)iov->iov_base + cnt;
		iov->iov_len -= cnt;
		uio->uio_resid -= cnt;
		uio->uio_offset += cnt;
		cp = (char *)cp + cnt;
		n -= cnt;
	}
	return (0);
}

/* MTRRs: the page attributes do all of it */
int
mem_range_attr_set(struct mem_range_desc *mrd, int *arg)
{
	return (EOPNOTSUPP);
}

void	fpu_kernel_enter(void) { freetnu_gfx_fpu_enter(); }
void	fpu_kernel_exit(void) { freetnu_gfx_fpu_exit(); }
int	wbinvd_on_all_cpus(void) { freetnu_gfx_flush_caches(); return (0); }

void
freetnu_uvm_drm_init(void)
{
	size_t total, avail;

	freetnu_gfx_page_fill(page_fill);
	freetnu_gfx_memory(&total, &avail);
	physmem = total;
	uvmexp.npages = total;
	uvmexp.free = avail;
	uvmexp.pagesize = PAGE_SIZE;
	uvmexp.pagemask = PAGE_MASK;
	uvmexp.pageshift = PAGE_SHIFT;
	kernel_map->pmap = pmap_kernel();
	kernel_map->min_offset = 0xffffa80000000000UL;
	kernel_map->max_offset = 0xffffb00000000000UL;
}
