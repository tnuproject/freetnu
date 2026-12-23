/*
 * Memory for the OpenBSD code: malloc(9) on the kernel heap, and
 * km_alloc(9), from which kern/subr_pool.c takes its pages.
 *
 * Two kinds of memory. Ordinary memory is the kernel heap: anywhere in
 * physical memory, and a block of more than a page is not physically
 * contiguous (kernel/src/mm/heap.rs). Memory "for DMA"
 * (km_alloc with a constraint: every pool that asks for one, which is all
 * mbufs and clusters, and bus_dmamem_alloc) is contiguous and below 4 GiB,
 * from the arena reserved at boot (kernel/src/mm/pmm.rs), so that devices
 * with 32-bit addressing need no bounce copies for network buffers.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/kernel.h>
#include <sys/malloc.h>
#include <sys/proc.h>

#include <uvm/uvm_extern.h>

#include <freetnu.h>

/* ---- malloc(9) ---- */

/*
 * free(9) is told the size, but 0 is allowed ("unknown"), and the heap
 * wants it: every allocation is preceded by its size.
 */
struct mhdr {
	size_t		mh_size;
	uint64_t	mh_magic;
};
#define MH_MAGIC	0x6d616c6c6f636564ULL
#define MH_FREED	0x6672656564212121ULL

void *
malloc(size_t size, int type, int flags)
{
	struct mhdr *h;
	int tries = 0;

	KASSERT(flags & (M_WAITOK | M_NOWAIT));
	if (size > (1UL << 31)) {
		if (flags & M_CANFAIL)
			return (NULL);
		panic("malloc: allocation too large (%zu bytes, type %d)",
		    size, type);
	}
	while ((h = freetnu_alloc(size + sizeof(*h), 16)) == NULL) {
		if (flags & (M_NOWAIT | M_CANFAIL))
			return (NULL);
		/* M_WAITOK: memory may come back; give up after a second */
		if (cold || !freetnu_can_sleep() || ++tries > 100)
			panic("malloc: out of memory (%zu bytes, type %d)",
			    size, type);
		tsleep_nsec(&nowake, PVM, "malloc", MSEC_TO_NSEC(10));
	}
	h->mh_size = size;
	h->mh_magic = MH_MAGIC;
	if (flags & M_ZERO)
		memset(h + 1, 0, size);
	return (h + 1);
}

void *
mallocarray(size_t nmemb, size_t size, int type, int flags)
{
	if (size != 0 && nmemb > SIZE_MAX / size) {
		if (flags & M_CANFAIL)
			return (NULL);
		panic("mallocarray: overflow %zu * %zu", nmemb, size);
	}
	return (malloc(size * nmemb, type, flags));
}

void
free(void *addr, int type, size_t freedsize)
{
	struct mhdr *h;

	if (addr == NULL)
		return;
	h = (struct mhdr *)addr - 1;
	if (h->mh_magic != MH_MAGIC)
		panic("free: %p (type %d) is not from malloc, or was freed "
		    "or overwritten", addr, type);
	if (freedsize != 0 && freedsize != h->mh_size)
		panic("free: %p (type %d) has %zu bytes, freed as %zu", addr,
		    type, h->mh_size, freedsize);
	h->mh_magic = MH_FREED;
	freetnu_free(h, h->mh_size + sizeof(*h), 16);
}

size_t
malloc_roundup(size_t sz)
{
	return (roundup(sz, 16));
}

/* ---- km_alloc(9) ---- */

struct uvm_constraint_range dma_constraint = { 0x0, 0xffffffffUL };
struct uvm_constraint_range no_constraint = { 0x0, (paddr_t)-1 };

const struct kmem_va_mode kv_any = { .kv_map = NULL };
const struct kmem_va_mode kv_intrsafe = { .kv_map = NULL };
const struct kmem_va_mode kv_page = { .kv_singlepage = 1 };

const struct kmem_pa_mode kp_dirty = { .kp_constraint = &no_constraint };
const struct kmem_pa_mode kp_zero = {
	.kp_constraint = &no_constraint, .kp_zero = 1
};
const struct kmem_pa_mode kp_dma = { .kp_constraint = &dma_constraint };
const struct kmem_pa_mode kp_dma_contig = {
	.kp_constraint = &dma_constraint, .kp_maxseg = 1
};
const struct kmem_pa_mode kp_dma_zero = {
	.kp_constraint = &dma_constraint, .kp_zero = 1
};
/* mbufs: below 4 GiB, so that any device can be handed any mbuf */
const struct kmem_pa_mode kp_mbuf_contig = {
	.kp_constraint = &dma_constraint, .kp_maxseg = 1
};
const struct kmem_pa_mode kp_pageable = {
	.kp_constraint = &no_constraint, .kp_pageable = 1
};
/* address space without memory, to map pages into (pmap_enter) */
const struct kmem_pa_mode kp_none = {
	.kp_constraint = &no_constraint, .kp_nomem = 1
};

const struct kmem_dyn_mode kd_waitok = { .kd_waitok = 1 };
const struct kmem_dyn_mode kd_nowait = { 0 };
const struct kmem_dyn_mode kd_trylock = { .kd_trylock = 1 };

static int
km_low(const struct kmem_pa_mode *kp)
{
	return (kp->kp_constraint != NULL &&
	    kp->kp_constraint->ucr_high <= dma_constraint.ucr_high);
}

void *
km_alloc(size_t sz, const struct kmem_va_mode *kv,
    const struct kmem_pa_mode *kp, const struct kmem_dyn_mode *kd)
{
	size_t align;
	void *v;

	if (kp->kp_pageable)
		panic("km_alloc: pageable memory is not provided "
		    "(see compat/bsd/README.md)");
	sz = round_page(sz);
	if (kp->kp_nomem)
		return ((void *)freetnu_kva_alloc(sz / PAGE_SIZE));
	align = MAX(MAX(kv->kv_align, kp->kp_align), PAGE_SIZE);
	if (km_low(kp))
		v = freetnu_low_alloc(sz / PAGE_SIZE, align / PAGE_SIZE);
	else
		v = freetnu_alloc(sz, align);
	if (v != NULL && kp->kp_zero)
		memset(v, 0, sz);
	return (v);
}

void
km_free(void *v, size_t sz, const struct kmem_va_mode *kv,
    const struct kmem_pa_mode *kp)
{
	size_t align;

	sz = round_page(sz);
	if (kp->kp_nomem) {
		freetnu_kva_free((uint64_t)v, sz / PAGE_SIZE);
		return;
	}
	align = MAX(MAX(kv->kv_align, kp->kp_align), PAGE_SIZE);
	if (km_low(kp))
		freetnu_low_free(v, sz / PAGE_SIZE);
	else
		freetnu_free(v, sz, align);
}
