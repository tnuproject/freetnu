/*
 * bus_dma(9) for PCI devices on the FreeTNU kernel.
 *
 * All memory the kernel has is in its direct map, so the physical address
 * of a buffer is a subtraction and device-visible ("DMA") addresses are
 * physical addresses; there is no IOMMU.
 *
 * Devices that address 32 bits: bus_dmamem_alloc memory and every mbuf
 * come from the arena below 4 GiB (kern_malloc.c), so the usual loads need
 * no copy on any machine. A buffer from elsewhere (malloc(9): the kernel
 * heap is usually above 4 GiB on machines that have that much) loaded into
 * a map without BUS_DMA_64BIT is bounced: the load allocates a contiguous
 * stand-in below 4 GiB, and bus_dmamap_sync copies (PREWRITE into it,
 * POSTREAD out of it), as on OpenBSD/amd64.
 */
#include <sys/param.h>
#include <sys/systm.h>
#include <sys/malloc.h>
#include <sys/mbuf.h>
#include <sys/proc.h>
#include <sys/uio.h>

#include <uvm/uvm_extern.h>

#include <machine/bus.h>

#include <freetnu.h>

#define DMA_HIGH(pa)	((pa) > 0xffffffffUL)
#define NO_BOUNCE	((vaddr_t)-1)

int
_bus_dmamap_create(bus_dma_tag_t t, bus_size_t size, int nsegments,
    bus_size_t maxsegsz, bus_size_t boundary, int flags, bus_dmamap_t *dmamp)
{
	struct bus_dmamap *map;
	size_t mapsize;

	if (nsegments < 1)
		return (EINVAL);
	mapsize = sizeof(struct bus_dmamap) +
	    (sizeof(bus_dma_segment_t) * (nsegments - 1));
	map = malloc(mapsize, M_DEVBUF,
	    ((flags & BUS_DMA_NOWAIT) || cold ? M_NOWAIT : M_WAITOK) | M_ZERO);
	if (map == NULL)
		return (ENOMEM);
	map->_dm_size = size;
	map->_dm_segcnt = nsegments;
	map->_dm_maxsegsz = maxsegsz;
	map->_dm_boundary = boundary;
	map->_dm_flags = flags & ~(BUS_DMA_WAITOK | BUS_DMA_NOWAIT);
	*dmamp = map;
	return (0);
}

/* the stand-in of a bounced load: _dm_pgva, _dm_npages pages */
static void
bounce_free(bus_dmamap_t map)
{
	if (map->_dm_npages != 0) {
		freetnu_low_free((void *)map->_dm_pgva, map->_dm_npages);
		map->_dm_npages = 0;
		map->_dm_nused = 0;
		map->_dm_pgva = 0;
	}
}

void
_bus_dmamap_destroy(bus_dma_tag_t t, bus_dmamap_t map)
{
	size_t mapsize;

	bounce_free(map);
	mapsize = sizeof(struct bus_dmamap) +
	    (sizeof(bus_dma_segment_t) * (map->_dm_segcnt - 1));
	free(map, M_DEVBUF, mapsize);
}

/* Does any page of the buffer lie where this map's device cannot reach? */
static int
needs_bounce(bus_dmamap_t map, void *buf, bus_size_t buflen)
{
	vaddr_t va, end = (vaddr_t)buf + buflen;

	if (map->_dm_flags & BUS_DMA_64BIT)
		return (0);
	for (va = trunc_page((vaddr_t)buf); va < end; va += PAGE_SIZE)
		if (DMA_HIGH(freetnu_vtophys((void *)va)))
			return (1);
	return (0);
}

/*
 * Add one buffer to the segments of a map: page by page, joining what is
 * contiguous. `bva' is where the buffer's stand-in starts if it is bounced,
 * NO_BOUNCE otherwise.
 */
static int
load_buffer(bus_dmamap_t map, void *buf, bus_size_t buflen, vaddr_t bva,
    paddr_t *lastaddrp, int *segp, int first)
{
	bus_size_t sgsize;
	bus_addr_t curaddr, lastaddr = *lastaddrp, baddr, bmask;
	vaddr_t vaddr = (vaddr_t)buf;
	int seg = *segp;

	bmask = ~(map->_dm_boundary - 1);
	while (buflen > 0) {
		if (bva != NO_BOUNCE)
			curaddr = freetnu_vtophys((void *)bva);
		else
			curaddr = freetnu_vtophys((void *)vaddr);
		if (curaddr == 0)
			return (EFAULT);

		sgsize = PAGE_SIZE - ((u_long)vaddr & PGOFSET);
		if (buflen < sgsize)
			sgsize = buflen;
		if (map->_dm_boundary > 0) {
			baddr = (curaddr + map->_dm_boundary) & bmask;
			if (sgsize > (baddr - curaddr))
				sgsize = (baddr - curaddr);
		}

		if (!first && curaddr == lastaddr &&
		    (map->dm_segs[seg].ds_len + sgsize) <= map->_dm_maxsegsz &&
		    (map->_dm_boundary == 0 ||
		    (map->dm_segs[seg].ds_addr & bmask) == (curaddr & bmask)) &&
		    (bva == NO_BOUNCE) ==
		    (map->dm_segs[seg]._ds_bounce_va == NO_BOUNCE) &&
		    (bva == NO_BOUNCE || map->dm_segs[seg]._ds_va +
		    map->dm_segs[seg].ds_len == vaddr)) {
			map->dm_segs[seg].ds_len += sgsize;
		} else {
			if (!first && ++seg >= map->_dm_segcnt)
				return (EFBIG);
			map->dm_segs[seg].ds_addr = curaddr;
			map->dm_segs[seg].ds_len = sgsize;
			map->dm_segs[seg]._ds_va = vaddr;
			map->dm_segs[seg]._ds_bounce_va = bva;
			first = 0;
		}

		lastaddr = curaddr + sgsize;
		vaddr += sgsize;
		if (bva != NO_BOUNCE)
			bva += sgsize;
		buflen -= sgsize;
	}
	*segp = seg;
	*lastaddrp = lastaddr;
	return (0);
}

/* Room below 4 GiB for `pages' pages of this load's buffers. */
static int
bounce_alloc(bus_dmamap_t map, size_t pages)
{
	void *v;

	bounce_free(map);
	v = freetnu_low_alloc(pages, 1);
	if (v == NULL)
		return (ENOMEM);
	map->_dm_pgva = (vaddr_t)v;
	map->_dm_npages = pages;
	map->_dm_nused = 0;
	return (0);
}

/* The next part of the stand-in, for a buffer at `buf': same page offset. */
static vaddr_t
bounce_take(bus_dmamap_t map, void *buf, bus_size_t buflen)
{
	vaddr_t off = (vaddr_t)buf & PGOFSET;
	vaddr_t va = map->_dm_pgva + ptoa((vaddr_t)map->_dm_nused) + off;

	map->_dm_nused += atop(round_page(off + buflen));
	return (va);
}

int
_bus_dmamap_load(bus_dma_tag_t t, bus_dmamap_t map, void *buf,
    bus_size_t buflen, struct proc *p, int flags)
{
	paddr_t lastaddr = 0;
	vaddr_t bva = NO_BOUNCE;
	int error, seg = 0;

	map->dm_mapsize = 0;
	map->dm_nsegs = 0;
	if (buflen > map->_dm_size)
		return (EINVAL);
	if (p != NULL)
		return (EOPNOTSUPP);	/* user memory: nothing here needs it */

	if (needs_bounce(map, buf, buflen)) {
		error = bounce_alloc(map,
		    atop(round_page(((vaddr_t)buf & PGOFSET) + buflen)));
		if (error)
			return (error);
		bva = bounce_take(map, buf, buflen);
	}
	error = load_buffer(map, buf, buflen, bva, &lastaddr, &seg, 1);
	if (error == 0) {
		map->dm_mapsize = buflen;
		map->dm_nsegs = seg + 1;
	} else
		bounce_free(map);
	return (error);
}

int
_bus_dmamap_load_mbuf(bus_dma_tag_t t, bus_dmamap_t map, struct mbuf *m0,
    int flags)
{
	paddr_t lastaddr = 0;
	size_t pages = 0;
	vaddr_t bva;
	int seg = 0, error = 0, first = 1;
	struct mbuf *m;

	map->dm_mapsize = 0;
	map->dm_nsegs = 0;
#ifdef DIAGNOSTIC
	if ((m0->m_flags & M_PKTHDR) == 0)
		panic("_bus_dmamap_load_mbuf: no packet header");
#endif
	if (m0->m_pkthdr.len > map->_dm_size)
		return (EINVAL);

	/* mbufs are below 4 GiB (kern_malloc.c); external storage may not be */
	for (m = m0; m != NULL; m = m->m_next)
		if (m->m_len != 0 && needs_bounce(map, m->m_data, m->m_len))
			pages += atop(round_page(
			    ((vaddr_t)m->m_data & PGOFSET) + m->m_len));
	if (pages != 0 && (error = bounce_alloc(map, pages)) != 0)
		return (error);

	for (m = m0; m != NULL && error == 0; m = m->m_next) {
		if (m->m_len == 0)
			continue;
		bva = NO_BOUNCE;
		if (pages != 0 && needs_bounce(map, m->m_data, m->m_len))
			bva = bounce_take(map, m->m_data, m->m_len);
		error = load_buffer(map, m->m_data, m->m_len, bva, &lastaddr,
		    &seg, first);
		first = 0;
	}
	if (error == 0) {
		map->dm_mapsize = m0->m_pkthdr.len;
		map->dm_nsegs = seg + 1;
	} else
		bounce_free(map);
	return (error);
}

int
_bus_dmamap_load_uio(bus_dma_tag_t t, bus_dmamap_t map, struct uio *uio,
    int flags)
{
	paddr_t lastaddr = 0;
	bus_size_t minlen, resid;
	size_t pages = 0;
	vaddr_t bva;
	struct iovec *iov;
	int seg = 0, error = 0, first = 1, i;

	map->dm_mapsize = 0;
	map->dm_nsegs = 0;
	if (uio->uio_segflg != UIO_SYSSPACE)
		return (EOPNOTSUPP);
	if (uio->uio_resid > map->_dm_size)
		return (EINVAL);

	resid = uio->uio_resid;
	iov = uio->uio_iov;
	for (i = 0; i < uio->uio_iovcnt && resid != 0; i++) {
		minlen = resid < iov[i].iov_len ? resid : iov[i].iov_len;
		if (needs_bounce(map, iov[i].iov_base, minlen))
			pages += atop(round_page(
			    ((vaddr_t)iov[i].iov_base & PGOFSET) + minlen));
		resid -= minlen;
	}
	if (pages != 0 && (error = bounce_alloc(map, pages)) != 0)
		return (error);

	resid = uio->uio_resid;
	for (i = 0; i < uio->uio_iovcnt && resid != 0 && error == 0; i++) {
		minlen = resid < iov[i].iov_len ? resid : iov[i].iov_len;
		bva = NO_BOUNCE;
		if (pages != 0 && needs_bounce(map, iov[i].iov_base, minlen))
			bva = bounce_take(map, iov[i].iov_base, minlen);
		error = load_buffer(map, iov[i].iov_base, minlen, bva,
		    &lastaddr, &seg, first);
		first = 0;
		resid -= minlen;
	}
	if (error == 0) {
		map->dm_mapsize = uio->uio_resid;
		map->dm_nsegs = seg + 1;
	} else
		bounce_free(map);
	return (error);
}

/* Memory from bus_dmamem_alloc, as segments: already device addresses. */
int
_bus_dmamap_load_raw(bus_dma_tag_t t, bus_dmamap_t map, bus_dma_segment_t *segs,
    int nsegs, bus_size_t size, int flags)
{
	bus_addr_t paddr, baddr, bmask, lastaddr = 0;
	bus_size_t plen, sgsize, mapsize;
	int first = 1;
	int i, seg = 0;

	map->dm_mapsize = 0;
	map->dm_nsegs = 0;
	if (nsegs > map->_dm_segcnt || size > map->_dm_size)
		return (EINVAL);

	mapsize = size;
	bmask = ~(map->_dm_boundary - 1);
	for (i = 0; i < nsegs && size > 0; i++) {
		paddr = segs[i].ds_addr;
		plen = MIN(segs[i].ds_len, size);

		while (plen > 0) {
			sgsize = PAGE_SIZE - ((u_long)paddr & PGOFSET);
			if (plen < sgsize)
				sgsize = plen;
			if (DMA_HIGH(paddr) &&
			    (map->_dm_flags & BUS_DMA_64BIT) == 0)
				panic("bus_dmamap_load_raw: memory above "
				    "4 GiB for a 32-bit device");
			if (map->_dm_boundary > 0) {
				baddr = (paddr + map->_dm_boundary) & bmask;
				if (sgsize > (baddr - paddr))
					sgsize = (baddr - paddr);
			}

			if (first) {
				map->dm_segs[seg].ds_addr = paddr;
				map->dm_segs[seg].ds_len = sgsize;
				first = 0;
			} else if (paddr == lastaddr &&
			    (map->dm_segs[seg].ds_len + sgsize) <=
			    map->_dm_maxsegsz &&
			    (map->_dm_boundary == 0 ||
			    (map->dm_segs[seg].ds_addr & bmask) ==
			    (paddr & bmask))) {
				map->dm_segs[seg].ds_len += sgsize;
			} else {
				if (++seg >= map->_dm_segcnt)
					return (EINVAL);
				map->dm_segs[seg].ds_addr = paddr;
				map->dm_segs[seg].ds_len = sgsize;
			}
			map->dm_segs[seg]._ds_va = 0;
			map->dm_segs[seg]._ds_bounce_va = NO_BOUNCE;

			paddr += sgsize;
			plen -= sgsize;
			size -= sgsize;
			lastaddr = paddr;
		}
	}

	map->dm_mapsize = mapsize;
	map->dm_nsegs = seg + 1;
	return (0);
}

void
_bus_dmamap_unload(bus_dma_tag_t t, bus_dmamap_t map)
{
	bounce_free(map);
	map->dm_mapsize = 0;
	map->dm_nsegs = 0;
}

/*
 * Memory is coherent on this machine: there is nothing to flush. What is
 * left is the copy to and from the stand-in of a bounced load.
 */
void
_bus_dmamap_sync(bus_dma_tag_t t, bus_dmamap_t map, bus_addr_t addr,
    bus_size_t size, int op)
{
	bus_dma_segment_t *sg;
	bus_size_t off, len;
	int i;

	if (map->_dm_npages == 0)
		return;
	for (i = 0; i < map->dm_nsegs && size > 0; i++) {
		sg = &map->dm_segs[i];
		if (addr >= sg->ds_len) {
			addr -= sg->ds_len;
			continue;
		}
		off = addr;
		len = MIN(sg->ds_len - off, size);
		addr = 0;
		size -= len;
		if (sg->_ds_bounce_va == NO_BOUNCE)
			continue;
		if (op & BUS_DMASYNC_PREWRITE)
			memcpy((void *)(sg->_ds_bounce_va + off),
			    (void *)(sg->_ds_va + off), len);
		if (op & BUS_DMASYNC_POSTREAD)
			memcpy((void *)(sg->_ds_va + off),
			    (void *)(sg->_ds_bounce_va + off), len);
	}
}

/*
 * Memory for descriptor rings and the like: contiguous, so always one
 * segment, and below 4 GiB whatever the device can do: it comes from the
 * arena, the only place in this kernel where physically contiguous memory
 * can be had (large blocks of the kernel heap are not contiguous).
 */
int
_bus_dmamem_alloc_range(bus_dma_tag_t t, bus_size_t size, bus_size_t alignment,
    bus_size_t boundary, bus_dma_segment_t *segs, int nsegs, int *rsegs,
    int flags, bus_addr_t low, bus_addr_t high)
{
	size_t pages, align;
	paddr_t pa;
	void *v;

	size = round_page(size);
	if (size == 0 || nsegs < 1)
		return (EINVAL);
	pages = atop(size);
	align = MAX(atop(alignment), 1);
	/* a run that may not cross `boundary': align it to its own size */
	if (boundary != 0 && boundary >= size)
		while (align < pages)
			align <<= 1;

	/*
	 * Graphics cards take their memory this way, in blocks of up to
	 * 2 MiB and gigabytes of it: not from the arena, if they can reach
	 * the rest. They ask for less when there is no such block.
	 */
	if (high > 0xffffffffUL && low == 0) {
		pa = freetnu_contig_alloc(pages, align, high);
		if (pa == 0)
			return (ENOMEM);
		v = freetnu_phystov(pa);
		goto done;
	}
	v = freetnu_low_alloc(pages, align);
	if (v == NULL)
		return (ENOMEM);
	pa = freetnu_vtophys(v);
	if (pa < low || pa + size - 1 > high ||
	    (boundary != 0 &&
	    (pa & ~(boundary - 1)) != ((pa + size - 1) & ~(boundary - 1)))) {
		freetnu_low_free(v, pages);
		return (ENOMEM);
	}
done:
	if (flags & BUS_DMA_ZERO)
		memset(v, 0, size);

	segs[0].ds_addr = pa;
	segs[0].ds_len = size;
	segs[0]._ds_va = (vaddr_t)v;
	segs[0]._ds_bounce_va = NO_BOUNCE;
	segs[0]._ds_boundary = boundary;
	segs[0]._ds_align = ptoa(align);
	*rsegs = 1;
	return (0);
}

int
_bus_dmamem_alloc(bus_dma_tag_t t, bus_size_t size, bus_size_t alignment,
    bus_size_t boundary, bus_dma_segment_t *segs, int nsegs, int *rsegs,
    int flags)
{
	return (_bus_dmamem_alloc_range(t, size, alignment, boundary,
	    segs, nsegs, rsegs, flags, 0,
	    (flags & BUS_DMA_64BIT) ? (bus_addr_t)-1 : 0xffffffffUL));
}

void
_bus_dmamem_free(bus_dma_tag_t t, bus_dma_segment_t *segs, int nsegs)
{
	int i;

	for (i = 0; i < nsegs; i++) {
		if (freetnu_contig_free(segs[i].ds_addr, atop(segs[i].ds_len)))
			continue;
		freetnu_low_free(freetnu_phystov(segs[i].ds_addr),
		    atop(segs[i].ds_len));
	}
}

/* It is mapped already: the direct map. */
int
_bus_dmamem_map(bus_dma_tag_t t, bus_dma_segment_t *segs, int nsegs,
    size_t size, caddr_t *kvap, int flags)
{
	if (nsegs != 1)
		return (EINVAL);
	*kvap = freetnu_phystov(segs[0].ds_addr);
	return (0);
}

void
_bus_dmamem_unmap(bus_dma_tag_t t, caddr_t kva, size_t size)
{
}

paddr_t
_bus_dmamem_mmap(bus_dma_tag_t t, bus_dma_segment_t *segs, int nsegs, off_t off,
    int prot, int flags)
{
	int i;

	for (i = 0; i < nsegs; i++) {
		if (off >= segs[i].ds_len) {
			off -= segs[i].ds_len;
			continue;
		}
		return (segs[i].ds_addr + off);
	}
	return (-1);
}

struct bus_dma_tag pci_bus_dma_tag = {
	NULL,			/* _cookie */
	_bus_dmamap_create,
	_bus_dmamap_destroy,
	_bus_dmamap_load,
	_bus_dmamap_load_mbuf,
	_bus_dmamap_load_uio,
	_bus_dmamap_load_raw,
	_bus_dmamap_unload,
	_bus_dmamap_sync,
	_bus_dmamem_alloc,
	_bus_dmamem_alloc_range,
	_bus_dmamem_free,
	_bus_dmamem_map,
	_bus_dmamem_unmap,
	_bus_dmamem_mmap,
};
