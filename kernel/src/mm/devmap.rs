//! Device memory in programs: pages a device hands out one at a time and can
//! take back.
//!
//! A GPU buffer is not a fixed piece of memory: it lives in system pages, is
//! moved into video memory, is bound into the aperture and unbound again.
//! Programs that mapped it must not notice. So a mapping of such an object
//! (`Backing::Dev`) starts empty; every first touch of a page asks the
//! object's pager (`DevPager::fault`), which enters the frame where the page
//! is *now* (`enter`), with the caching the device wants. Before the object
//! moves, the device revokes the frames (`revoke`): they vanish from every
//! address space and the next touch asks again.
//!
//! This is the contract of OpenBSD's `pgo_fault` pagers with
//! `pmap_enter`/`pmap_page_protect`, which the DRM drivers are written for;
//! see docs/design/graphics.md, section 4.
//!
//! The frames belong to the device: page tables mark them `NOFREE | DEV`,
//! an address space never frees them, and fork does not copy the entries (the
//! child asks the pager itself). Each entry is listed under its frame in
//! `RMAP`, and leaves the list when the page is unmapped, however that
//! happens (munmap, mprotect, exit).
use super::paging::{self, AddressSpace, Vma, DEV, NOFREE, P};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use spin::Mutex;

/// What a pager made of a fault.
pub enum Fault {
    /// The page is entered: the access can go on.
    Done,
    /// Nothing is entered but nothing is wrong (the object was busy and the
    /// pager waited): the access is tried again and faults again.
    Retry,
    /// There is no such page (beyond the object, or the device is gone).
    Bus,
    Oom,
}

/// How the processor caches a page (the PAT entry of its table entry).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cache {
    /// ordinary memory
    Wb,
    /// write-combining: video memory and the aperture, written in streams
    Wc,
    /// uncached: registers
    Uc,
}

pub trait DevPager: Send + Sync {
    /// A program touched `addr` inside the mapping `m` of this object and no
    /// page (or no writable page, for `write`) is there. Called without any
    /// lock of the address space held; enter pages with `enter`.
    fn fault(&self, sp: &AddressSpace, m: &Vma, addr: u64, write: bool) -> Fault;
}

const ADDR: u64 = 0x000f_ffff_ffff_f000;

/// frame -> (page table root, user address) of every place it is entered
static RMAP: Mutex<BTreeMap<u64, Vec<(u64, u64)>>> = Mutex::new(BTreeMap::new());

fn cache_bits(c: Cache) -> u64 {
    match c { Cache::Wb => 0, Cache::Wc => paging::wc_bits(), Cache::Uc => paging::uc_bits() }
}

/// Enter the frame `pa` at the user address `va` of `sp`, replacing what a
/// pager entered there before. `prot` is PROT_*; false when the page tables
/// could not be allocated, or when ordinary memory is mapped there (a pager
/// may only write into a `Backing::Dev` mapping).
pub fn enter(sp: &AddressSpace, va: u64, pa: u64, prot: u32, cache: Cache) -> bool {
    let (va, pa) = (va & !0xfff, pa & ADDR);
    if !paging::user_range(va, 0x1000) || prot == 0 { return false; }
    if let Some(pte) = paging::pte_of(sp.pml4, va) {
        if *pte & DEV != 0 {
            if *pte & ADDR == pa && *pte & P != 0 {
                // the same frame again: only the protection can differ
                let flags = paging::prot_flags(prot) | NOFREE | DEV | cache_bits(cache);
                return paging::map(sp.pml4, va, pa, flags);
            }
            forget(sp.pml4, va, *pte & ADDR);
        } else if *pte & (P | (1 << 10)) != 0 {
            return false;
        }
    }
    if !paging::map(sp.pml4, va, pa, paging::prot_flags(prot) | NOFREE | DEV | cache_bits(cache)) { return false; }
    RMAP.lock().entry(pa).or_default().push((sp.pml4, va));
    true
}

/// The page at `va` is no longer entered (the address space removed it).
pub fn forget(pml4: u64, va: u64, pa: u64) {
    let mut m = RMAP.lock();
    if let Some(v) = m.get_mut(&pa) {
        v.retain(|&(r, a)| !(r == pml4 && a == va));
        if v.is_empty() { m.remove(&pa); }
    }
}

/// Take the frame `pa` out of every address space. The next touch faults.
/// Returns how many mappings there were.
pub fn revoke(pa: u64) -> usize {
    let Some(list) = RMAP.lock().remove(&(pa & ADDR)) else { return 0 };
    let cur = crate::arch::cpu::read_cr3() & ADDR;
    let mut roots: Vec<u64> = Vec::new();
    for &(pml4, va) in &list {
        if let Some(pte) = paging::pte_of(pml4, va) {
            if *pte & DEV != 0 && *pte & ADDR == pa & ADDR {
                *pte = 0;
                if pml4 == cur { unsafe { crate::arch::cpu::invlpg(va); } }
                if !roots.contains(&pml4) { roots.push(pml4); }
            }
        }
    }
    // threads of these programs on other CPUs must stop using the frame
    // before the caller reuses it
    for r in roots { crate::arch::smp::flush_tlb_others(r); }
    list.len()
}

/// `revoke` for `pages` frames starting at `pa`.
pub fn revoke_range(pa: u64, pages: u64) -> usize {
    (0..pages).map(|i| revoke(pa + i * 0x1000)).sum()
}

/// Remove what pagers entered in [start, end) of one address space (the
/// mapping itself stays: the pages fault in again).
pub fn zap(sp: &AddressSpace, start: u64, end: u64) {
    let mut any = false;
    let mut v = start & !0xfff;
    while v < end {
        if let Some(pte) = paging::pte_of(sp.pml4, v) {
            if *pte & DEV != 0 {
                forget(sp.pml4, v, *pte & ADDR);
                *pte = 0;
                unsafe { crate::arch::cpu::invlpg(v); }
                any = true;
            }
        }
        v += 0x1000;
    }
    if any { crate::arch::smp::flush_tlb_others(sp.pml4); }
}

/// The frame a pager entered at `va`, if any (pmap_extract for device pages).
pub fn extract(sp: &AddressSpace, va: u64) -> Option<u64> {
    let pte = paging::pte_of(sp.pml4, va)?;
    if *pte & DEV != 0 && *pte & P != 0 { Some(*pte & ADDR) } else { None }
}

/// In how many places the frame is entered, and how many frames are entered
/// anywhere (reports and tests).
pub fn mappings(pa: u64) -> usize { RMAP.lock().get(&(pa & ADDR)).map_or(0, |v| v.len()) }
pub fn frames() -> usize { RMAP.lock().len() }
