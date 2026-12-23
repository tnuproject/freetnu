//! Physical frame allocator: an intrusive free list of 4 KiB frames.
use super::{phys_to_virt, PAGE_SIZE};
use spin::Mutex;

struct Pmm { head: u64, free: u64, total: u64 }

static PMM: Mutex<Pmm> = Mutex::new(Pmm { head: 0, free: 0, total: 0 });

/// Add a physical range (must be mapped in the HHDM) to the allocator.
pub fn add_region(base: u64, len: u64) {
    let start = super::align_up(base, PAGE_SIZE);
    let mut end = super::align_down(base + len, PAGE_SIZE);
    // the first large region below 4 GiB gives the DMA pool its frames
    {
        let mut d = DMA.lock();
        if d.base == 0 && end > start && end - start >= 4 * DMA_POOL_BYTES && end <= 1 << 32 {
            end -= DMA_POOL_BYTES;
            d.base = end;
        }
    }
    // and, below it, the arena for devices that address 32 bits only
    {
        let mut l = LOW.lock();
        if l.base == 0 && end > start && end <= 1 << 32 && end - start >= 128 << 20 {
            let size = super::align_down(((end - start) / 32).clamp(8 << 20, LOW_MAX_BYTES), 2 << 20);
            end -= size;
            l.base = end;
            l.pages = (size / PAGE_SIZE) as usize;
        }
    }
    let mut p = PMM.lock();
    let mut f = end;
    while f > start {
        f -= PAGE_SIZE;
        if f == 0 { continue; } // keep phys 0 as "null"
        unsafe { *(phys_to_virt(f) as *mut u64) = p.head; }
        p.head = f;
        p.free += 1;
        p.total += 1;
    }
}

pub fn alloc() -> Option<u64> {
    let mut p = PMM.lock();
    if p.head == 0 { return None; }
    let f = p.head;
    p.head = unsafe { *(phys_to_virt(f) as *const u64) };
    p.free -= 1;
    Some(f)
}

pub fn alloc_zeroed() -> Option<u64> {
    let f = alloc()?;
    unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize); }
    Some(f)
}

/// Frames shared copy-on-write between address spaces: frame -> extra references.
static SHARED: Mutex<alloc::collections::BTreeMap<u64, u32>> = Mutex::new(alloc::collections::BTreeMap::new());

/// One more address space maps `f` (copy-on-write fork).
pub fn share(f: u64) { *SHARED.lock().entry(f).or_insert(0) += 1; }
pub fn is_shared(f: u64) -> bool { SHARED.lock().contains_key(&f) }

/// Contiguous frames for device DMA come from a pool reserved at boot: on a
/// machine with a lot of memory the free list gets scrambled after a while,
/// and finding a run in it means walking millions of frames (seconds with
/// interrupts off: the whole system stops).
const DMA_POOL_BYTES: u64 = 16 << 20;
const DMA_POOL_FRAMES: usize = (DMA_POOL_BYTES / PAGE_SIZE) as usize;
struct DmaPool { base: u64, used: [u64; DMA_POOL_FRAMES / 64] }
static DMA: Mutex<DmaPool> = Mutex::new(DmaPool { base: 0, used: [0; DMA_POOL_FRAMES / 64] });

fn pool_alloc(n: usize) -> Option<u64> {
    let mut d = DMA.lock();
    if d.base == 0 || n == 0 || n > DMA_POOL_FRAMES { return None; }
    let used = |d: &DmaPool, i: usize| d.used[i / 64] >> (i % 64) & 1 != 0;
    let mut i = 0;
    while i + n <= DMA_POOL_FRAMES {
        match (i..i + n).rev().find(|&j| used(&d, j)) {
            Some(j) => i = j + 1,
            None => {
                for j in i..i + n { d.used[j / 64] |= 1 << (j % 64); }
                return Some(d.base + i as u64 * PAGE_SIZE);
            }
        }
    }
    None
}

/// A frame of the DMA pool goes back to the pool (true), not the free list.
fn pool_free(f: u64) -> bool {
    let mut d = DMA.lock();
    if d.base == 0 || f < d.base || f >= d.base + DMA_POOL_BYTES { return false; }
    let i = ((f - d.base) / PAGE_SIZE) as usize;
    d.used[i / 64] &= !(1 << (i % 64));
    true
}

/// Drop one reference; the frame returns to the free list with the last one.
pub fn free(f: u64) {
    if pool_free(f) { return; }
    {
        let mut s = SHARED.lock();
        if let Some(n) = s.get_mut(&f) {
            *n -= 1;
            if *n == 0 { s.remove(&f); }
            return;
        }
    }
    let mut p = PMM.lock();
    unsafe { *(phys_to_virt(f) as *mut u64) = p.head; }
    p.head = f;
    p.free += 1;
}

/// Base of the DMA pool, if one was reserved.
pub fn dma_pool() -> Option<u64> { let b = DMA.lock().base; if b == 0 { None } else { Some(b) } }

/// (total frames, free frames)
pub fn stats() -> (u64, u64) { let p = PMM.lock(); (p.total, p.free) }

/// Allocate `n` physically contiguous, zeroed frames (for DMA rings).
/// The free list hands out ascending addresses, so a few retries find a run.
pub fn alloc_contig(n: usize) -> Option<u64> {
    if let Some(b) = pool_alloc(n) {
        unsafe { core::ptr::write_bytes(phys_to_virt(b), 0, n * PAGE_SIZE as usize); }
        return Some(b);
    }
    // pool full (or no pool): look for a run in the free list, bounded so it
    // can never walk the whole memory
    let mut held: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
    let mut result = None;
    'outer: for _ in 0..1 {
        let Some(first) = alloc() else { break };
        let mut run = alloc::vec![first];
        while run.len() < n {
            if held.len() > 65536 { held.extend(run); break 'outer; }
            let Some(f) = alloc() else { held.extend(run); break 'outer; };
            if f == run[run.len() - 1] + PAGE_SIZE { run.push(f); } else { held.extend(run); run = alloc::vec![f]; }
        }
        result = Some(run[0]);
        break;
    }
    for f in held { free(f); }
    if let Some(b) = result { unsafe { core::ptr::write_bytes(phys_to_virt(b), 0, n * PAGE_SIZE as usize); } }
    result
}

// ------------------------------------------------------------ low arena
//
// Memory below 4 GiB for the drivers from OpenBSD (compat/bsd): descriptor
// rings and every network buffer come from here, so that a device that can
// only address 32 bits never needs a bounce copy, whatever the machine has
// above 4 GiB (the kernel heap is usually up there). Reserved at boot, a
// thirty-second of the first large region below 4 GiB (8 to 64 MiB),
// because contiguous runs cannot be found in the free list later (see the
// DMA pool above).
const LOW_MAX_BYTES: u64 = 64 << 20;
const LOW_MAX_PAGES: usize = (LOW_MAX_BYTES / PAGE_SIZE) as usize;
struct Low { base: u64, pages: usize, used: [u64; LOW_MAX_PAGES / 64], in_use: usize, hint: usize }
static LOW: Mutex<Low> = Mutex::new(Low { base: 0, pages: 0, used: [0; LOW_MAX_PAGES / 64], in_use: 0, hint: 0 });

/// `n` contiguous pages below 4 GiB, aligned to `align` pages (a power of
/// two). Not zeroed.
pub fn low_alloc(n: usize, align: usize) -> Option<u64> {
    let mut l = LOW.lock();
    if l.base == 0 || n == 0 || n > l.pages { return None; }
    let used = |l: &Low, i: usize| l.used[i / 64] >> (i % 64) & 1 != 0;
    // the arena starts on a 2 MiB boundary, so aligning the index aligns
    // the address for every alignment up to that
    let align = align.max(1).next_power_of_two();
    for pass in 0..2 {
        let mut i = if pass == 0 { l.hint } else { 0 };
        i = (i + align - 1) & !(align - 1);
        while i + n <= l.pages {
            match (i..i + n).rev().find(|&j| used(&l, j)) {
                Some(j) => i = (j + align) & !(align - 1),
                None => {
                    for j in i..i + n { l.used[j / 64] |= 1 << (j % 64); }
                    l.in_use += n;
                    l.hint = i + n;
                    return Some(l.base + i as u64 * PAGE_SIZE);
                }
            }
        }
    }
    None
}

pub fn low_free(phys: u64, n: usize) {
    let mut l = LOW.lock();
    if l.base == 0 || phys < l.base || phys + n as u64 * PAGE_SIZE > l.base + l.pages as u64 * PAGE_SIZE { return; }
    let i = ((phys - l.base) / PAGE_SIZE) as usize;
    for j in i..i + n {
        if l.used[j / 64] >> (j % 64) & 1 != 0 { l.used[j / 64] &= !(1 << (j % 64)); l.in_use -= 1; }
    }
    if i < l.hint { l.hint = i; }
}

/// (pages in the arena, pages in use)
pub fn low_stats() -> (usize, usize) { let l = LOW.lock(); (l.pages, l.in_use) }
