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
