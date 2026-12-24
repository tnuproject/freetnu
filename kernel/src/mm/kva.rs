//! Kernel address space without memory, for code that maps its own: the
//! graphics drivers map lists of scattered frames, or device memory, as one
//! range (vmap, ioremap), and take the mapping away again.
//!
//! And the window of page structures. OpenBSD's drivers describe a frame by
//! a `struct vm_page` and compute with pointers to them (the page after
//! `pg` is `pg + 1`), so there must be one array for all of physical memory,
//! device memory included. The array has its own part of the address space
//! and is filled in when it is touched: a machine that uses 1 GiB of GPU
//! buffers has 32 MiB of it, one without a graphics driver nothing.
use super::{paging, pmm};
use alloc::collections::BTreeMap;
use core::sync::atomic::{AtomicUsize, Ordering};
use spin::Mutex;

const PAGE: u64 = 4096;
const WINDOW: u64 = 0xffff_a800_0000_0000;
const WINDOW_END: u64 = 0xffff_b000_0000_0000;

struct Kva { next: u64, free: BTreeMap<u64, u64> }
static KVA: Mutex<Kva> = Mutex::new(Kva { next: WINDOW, free: BTreeMap::new() });

/// `pages` pages of address space, and one more that is never mapped.
pub fn alloc(pages: u64) -> Option<u64> {
    let len = (pages + 1) * PAGE;
    let mut k = KVA.lock();
    if let Some((s, l)) = k.free.iter().find(|(_, l)| **l >= len).map(|(s, l)| (*s, *l)) {
        k.free.remove(&s);
        if l > len { k.free.insert(s + len, l - len); }
        return Some(s);
    }
    if k.next + len > WINDOW_END { return None; }
    k.next += len;
    Some(k.next - len)
}

/// The mapping must be gone (`unmap`).
pub fn free(va: u64, pages: u64) {
    let (mut s, mut len) = (va, (pages + 1) * PAGE);
    let mut k = KVA.lock();
    if let Some(l) = k.free.remove(&(s + len)) { len += l; }
    if let Some((p, l)) = k.free.range(..s).next_back().map(|(p, l)| (*p, *l)) {
        if p + l == s { k.free.remove(&p); s = p; len += l; }
    }
    if s + len == k.next { k.next = s; } else { k.free.insert(s, len); }
}

/// Map one page; replaces what was there (this CPU's view only, which is
/// enough: code that maps an address again does so before each use, with
/// the kernel lock held).
pub fn map(va: u64, pa: u64, write: bool, cache: super::devmap::Cache) -> bool {
    let bits = match cache {
        super::devmap::Cache::Wb => 0,
        super::devmap::Cache::Wc => paging::wc_bits(),
        super::devmap::Cache::Uc => paging::uc_bits(),
    };
    paging::map(paging::kernel_pml4(), va, pa, paging::nx() | bits | if write { paging::W } else { 0 })
}

/// Remove the mappings of a range. Every CPU has forgotten them on return.
pub fn unmap(va: u64, len: u64) {
    let mut any = false;
    let mut v = va;
    while v < va + len {
        if let Some(e) = paging::kernel_pte(v) { if *e != 0 { *e = 0; any = true; } }
        v += PAGE;
    }
    if any { crate::arch::smp::flush_tlb_kernel(); }
}

// ---------------------------------------------------------------- page structures

/// The array: 128 bytes for each of 2^32 frames (16 TiB of addresses).
pub const PAGES: u64 = 0xffff_b000_0000_0000;
pub const PAGE_STRUCT: u64 = 128;
const PAGES_END: u64 = PAGES + (PAGE_STRUCT << 32);
/// C function that initialises the 32 structures in a page of the array.
static FILL: AtomicUsize = AtomicUsize::new(0);

pub fn set_page_fill(f: extern "C" fn(u64)) { FILL.store(f as usize, Ordering::Release); }

/// A page fault in the kernel at `addr`: if it is in the array, make the
/// page. False when the fault is something else.
pub fn page_struct_fault(addr: u64) -> bool {
    if addr < PAGES || addr >= PAGES_END { return false; }
    let f = FILL.load(Ordering::Acquire);
    if f == 0 { return false; }
    let va = addr & !(PAGE - 1);
    if paging::translate(paging::kernel_pml4(), va).is_some() { return false; }
    let Some(frame) = pmm::alloc_reserve_zeroed() else { return false };
    if !paging::map(paging::kernel_pml4(), va, frame, paging::W | paging::nx()) { return false; }
    let fill: extern "C" fn(u64) = unsafe { core::mem::transmute(f) };
    fill(va);
    true
}
