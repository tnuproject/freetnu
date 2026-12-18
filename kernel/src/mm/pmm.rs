//! Physical frame allocator: an intrusive free list of 4 KiB frames.
use super::{phys_to_virt, PAGE_SIZE};
use spin::Mutex;

struct Pmm { head: u64, free: u64, total: u64 }

static PMM: Mutex<Pmm> = Mutex::new(Pmm { head: 0, free: 0, total: 0 });

/// Add a physical range (must be mapped in the HHDM) to the allocator.
pub fn add_region(base: u64, len: u64) {
    let start = super::align_up(base, PAGE_SIZE);
    let end = super::align_down(base + len, PAGE_SIZE);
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

/// Drop one reference; the frame returns to the free list with the last one.
pub fn free(f: u64) {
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

/// (total frames, free frames)
pub fn stats() -> (u64, u64) { let p = PMM.lock(); (p.total, p.free) }

/// Allocate `n` physically contiguous, zeroed frames (for DMA rings).
/// The free list hands out ascending addresses, so a few retries find a run.
pub fn alloc_contig(n: usize) -> Option<u64> {
    let mut held: alloc::vec::Vec<u64> = alloc::vec::Vec::new();
    let mut result = None;
    'outer: for _ in 0..4096 {
        let first = alloc()?;
        let mut run = alloc::vec![first];
        while run.len() < n {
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
