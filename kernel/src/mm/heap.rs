//! Kernel heap, on the same frames everything else uses.
//!
//! - up to `SMALL_MAX` bytes: slabs. A slab is one frame, seen through the
//!   direct map, cut in equal slots, with its header at the start.
//! - up to a page: one frame, through the direct map.
//! - more: frames that need not be contiguous, mapped one after the other in
//!   a window of their own, with an unmapped page behind them (an overrun
//!   faults). Growing such a block maps more frames, or moves the page table
//!   entries to a larger range: the data is never copied.
//!
//! An address range of the window is not used again until every CPU has
//! flushed its TLB since the range was unmapped. No interrupt is sent for
//! that: a CPU looks when it takes the kernel lock (`cpu_sync`).
use super::paging::{self, P, W};
use super::pte::Pte;
use super::{align_up, phys_to_virt, pmm, PAGE_SIZE};
use core::alloc::{GlobalAlloc, Layout};
use core::ptr::null_mut;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

const PAGE: usize = PAGE_SIZE as usize;

// ------------------------------------------------------------- slabs

/// Slot sizes for alignments up to 16; as many as fit after the header.
const SIZES: [u16; 19] = [16, 32, 48, 64, 80, 96, 128, 160, 192, 256, 320, 384, 448, 576, 672, 800, 1008, 1344, 2016];
/// Slot sizes for larger alignments (the slot is aligned to its size).
const ALIGNED: [u16; 7] = [32, 64, 128, 256, 512, 1024, 2048];
const CLASSES: usize = SIZES.len() + ALIGNED.len();
const SMALL_MAX: usize = 2016;
const HEADER: usize = 64;
/// Empty slabs kept per class, so that a size used on and off does not go
/// back to the page allocator every time.
const KEEP_EMPTY: u16 = 2;
const MAGIC: u32 = 0x51ab_51ab;

#[repr(C)]
struct Slab { next: *mut Slab, prev: *mut Slab, free: *mut u8, magic: u32, class: u16, used: u16, slots: u16, fresh: u16 }

#[derive(Clone, Copy)]
struct Class { partial: *mut Slab, empty: u16 }

const fn class_table() -> [u8; SMALL_MAX / 16 + 1] {
    let mut t = [0u8; SMALL_MAX / 16 + 1];
    let (mut i, mut c) = (0, 0);
    while i < t.len() {
        if i * 16 > SIZES[c] as usize { c += 1; }
        t[i] = c as u8;
        i += 1;
    }
    t
}
static CLASS_OF: [u8; SMALL_MAX / 16 + 1] = class_table();

fn small_class(l: &Layout) -> Option<usize> {
    let (size, align) = (l.size(), l.align());
    if align <= 16 { return if size <= SMALL_MAX { Some(CLASS_OF[(size + 15) / 16] as usize) } else { None }; }
    let n = size.max(align).next_power_of_two();
    if n > 2048 { return None; }
    Some(SIZES.len() + n.trailing_zeros() as usize - 5)
}

/// (slot size, offset of the first slot)
fn geometry(c: usize) -> (usize, usize) {
    if c < SIZES.len() { (SIZES[c] as usize, HEADER) } else { let s = ALIGNED[c - SIZES.len()] as usize; (s, s.max(HEADER)) }
}

// ------------------------------------------------------ large blocks

const WINDOW: u64 = 0xffff_c000_0000_0000;
const WINDOW_END: u64 = 0xffff_d000_0000_0000;
/// Ranges are powers of two of pages, aligned to their size.
const ORDERS: usize = 32;
/// Unmapped ranges are collected in batches of this many, or of this many
/// pages (their page tables stay), before asking the CPUs to flush.
const BATCH: u32 = 64;
const BATCH_PAGES: u64 = (64 << 20) / PAGE_SIZE;

/// A free range is linked through its first page table entry. The bits are
/// inverted, so that the entry never names an address that exists (L1TF).
#[derive(Clone, Copy)]
struct Ranges { head: [u64; ORDERS], tail: [u64; ORDERS] }
impl Ranges {
    const fn new() -> Ranges { Ranges { head: [0; ORDERS], tail: [0; ORDERS] } }
}
fn link(next: u64) -> u64 { !(next | P) }
fn unlink(e: u64) -> u64 { !e & !P }

struct Heap {
    class: [Class; CLASSES],
    /// next never used address of the window
    top: u64,
    clean: Ranges,
    /// unmapped since the last flush was asked for
    dirty: Ranges,
    dirty_n: u32,
    dirty_pages: u64,
    /// waiting for every CPU to reach generation `wait_gen` (0: none)
    wait: Ranges,
    wait_gen: u64,
    pages: usize,
}
unsafe impl Send for Heap {}

static HEAP: Mutex<Heap> = Mutex::new(Heap {
    class: [Class { partial: null_mut(), empty: 0 }; CLASSES],
    top: WINDOW, clean: Ranges::new(), dirty: Ranges::new(), dirty_n: 0, dirty_pages: 0, wait: Ranges::new(), wait_gen: 0, pages: 0,
});

static GEN: AtomicU64 = AtomicU64::new(0);
static CPU_GEN: [AtomicU64; crate::arch::smp::MAX_CPUS] = [const { AtomicU64::new(0) }; crate::arch::smp::MAX_CPUS];

/// This CPU has just taken the kernel lock.
#[inline]
pub fn cpu_sync(id: usize) {
    let g = GEN.load(Ordering::Acquire);
    if CPU_GEN[id].load(Ordering::Relaxed) == g { return; }
    unsafe { crate::arch::cpu::write_cr3(crate::arch::cpu::read_cr3()); }
    CPU_GEN[id].store(g, Ordering::Release);
}

fn pte(va: u64) -> Option<&'static mut Pte> { paging::kernel_pte(va) }

impl Heap {
    // -------- slabs

    unsafe fn slab_new(&mut self, c: usize) -> *mut Slab {
        let Some(f) = pmm::alloc_reserve() else { return null_mut() };
        self.pages += 1;
        let s = phys_to_virt(f) as *mut Slab;
        let (size, first) = geometry(c);
        s.write(Slab { next: null_mut(), prev: null_mut(), free: null_mut(), magic: MAGIC, class: c as u16, used: 0, slots: ((PAGE - first) / size) as u16, fresh: 0 });
        self.class[c].empty += 1;
        self.push(s);
        s
    }

    unsafe fn push(&mut self, s: *mut Slab) {
        let head = &mut self.class[(*s).class as usize].partial;
        (*s).prev = null_mut();
        (*s).next = *head;
        if !(*head).is_null() { (**head).prev = s; }
        *head = s;
    }

    unsafe fn pull(&mut self, s: *mut Slab) {
        if (*s).prev.is_null() { self.class[(*s).class as usize].partial = (*s).next; } else { (*(*s).prev).next = (*s).next; }
        if !(*s).next.is_null() { (*(*s).next).prev = (*s).prev; }
    }

    unsafe fn small_alloc(&mut self, c: usize) -> *mut u8 {
        let mut s = self.class[c].partial;
        if s.is_null() { s = self.slab_new(c); if s.is_null() { return s as *mut u8; } }
        let sl = &mut *s;
        let p = if !sl.free.is_null() {
            let p = sl.free;
            sl.free = *(p as *const *mut u8);
            p
        } else {
            let (size, first) = geometry(c);
            let p = (s as *mut u8).add(first + size * sl.fresh as usize);
            sl.fresh += 1;
            p
        };
        if sl.used == 0 { self.class[c].empty -= 1; }
        sl.used += 1;
        if sl.used == sl.slots { self.pull(s); }
        p
    }

    unsafe fn small_free(&mut self, p: *mut u8, c: usize) {
        let s = (p as usize & !(PAGE - 1)) as *mut Slab;
        let sl = &mut *s;
        if sl.magic != MAGIC || sl.class as usize != c || sl.used == 0 {
            panic!("heap: bad free of {:p} (slab magic {:#x}, class {} for {}, {} in use)", p, sl.magic, sl.class, c, sl.used);
        }
        *(p as *mut *mut u8) = sl.free;
        sl.free = p;
        if sl.used == sl.slots { self.push(s); }
        sl.used -= 1;
        if sl.used == 0 {
            if self.class[c].empty >= KEEP_EMPTY {
                self.pull(s);
                sl.magic = 0;
                self.pages -= 1;
                pmm::free_reserve(s as u64 - super::hhdm());
            } else {
                self.class[c].empty += 1;
            }
        }
    }

    // -------- address ranges

    fn put(r: &mut Ranges, k: usize, va: u64) {
        let Some(e) = pte(va) else { return };
        e.set(link(0));
        if r.tail[k] == 0 { r.head[k] = va; } else if let Some(t) = pte(r.tail[k]) { t.set(link(va)); }
        r.tail[k] = va;
    }

    fn range(&mut self, k: usize) -> Option<u64> {
        self.recycle();
        let va = self.clean.head[k];
        if va != 0 {
            let e = pte(va)?;
            let next = unlink(e.get());
            e.set(0);
            self.clean.head[k] = next;
            if next == 0 { self.clean.tail[k] = 0; }
            return Some(va);
        }
        let size = PAGE_SIZE << k;
        let va = align_up(self.top, size);
        if va + size > WINDOW_END { return None; }
        self.top = va + size;
        Some(va)
    }

    fn range_free(&mut self, k: usize, va: u64) {
        Self::put(&mut self.dirty, k, va);
        self.dirty_n += 1;
        self.dirty_pages += 1 << k;
        if (self.dirty_n >= BATCH || self.dirty_pages >= BATCH_PAGES) && self.wait_gen == 0 {
            self.wait = self.dirty;
            self.dirty = Ranges::new();
            self.dirty_n = 0;
            self.dirty_pages = 0;
            self.wait_gen = GEN.fetch_add(1, Ordering::AcqRel) + 1;
        }
    }

    /// The ranges that waited are usable once every CPU has flushed.
    fn recycle(&mut self) {
        if self.wait_gen == 0 { return; }
        for i in 0..crate::arch::smp::count() {
            if CPU_GEN[i].load(Ordering::Acquire) < self.wait_gen { return; }
        }
        for k in 0..ORDERS {
            let (h, t) = (self.wait.head[k], self.wait.tail[k]);
            if h == 0 { continue; }
            if self.clean.tail[k] == 0 { self.clean.head[k] = h; } else if let Some(e) = pte(self.clean.tail[k]) { e.set(link(h)); }
            self.clean.tail[k] = t;
        }
        self.wait = Ranges::new();
        self.wait_gen = 0;
    }

    // -------- large blocks

    /// Is there memory for `n` more pages in a block of `all`, page tables
    /// included? Asked before anything is built: a file that grows until
    /// memory is full asks for twice its size again and again, and the tables
    /// for ranges it then did not get would take what is left.
    fn room(n: usize, all: usize) -> bool { n <= 16 || pmm::for_block(all) >= (n + all / 512 + 4) as u64 }

    /// Map frames at pages `from..to` of the range at `va`; all or nothing.
    fn fill(&mut self, va: u64, from: usize, to: usize) -> bool {
        // a large request may not take what is kept for small ones
        if to - from > 16 && pmm::for_block(to) < (to - from) as u64 { return false; }
        let nx = paging::nx();
        for i in from..to {
            let f = pmm::alloc_reserve();
            let e = if f.is_some() { paging::kernel_pte_create(va + i as u64 * PAGE_SIZE) } else { None };
            match (f, e) {
                (Some(f), Some(e)) => { e.set(f | P | W | nx); self.pages += 1; }
                (f, _) => {
                    if let Some(f) = f { pmm::free_reserve(f); }
                    self.drain(va, from, i);
                    return false;
                }
            }
        }
        true
    }

    /// Unmap pages `from..to` and free their frames.
    fn drain(&mut self, va: u64, from: usize, to: usize) {
        for i in from..to {
            let Some(e) = pte(va + i as u64 * PAGE_SIZE) else { continue };
            if *e & P == 0 { panic!("heap: page {} of {:#x} is not mapped", i, va); }
            pmm::free_reserve(*e & paging::ADDR);
            e.set(0);
            self.pages -= 1;
        }
    }

    fn large_alloc(&mut self, n: usize, k: usize) -> *mut u8 {
        if !Self::room(n, n) { return null_mut(); }
        let Some(va) = self.range(k) else { return null_mut() };
        // its first entry may hold a link later: the table must exist
        if paging::kernel_pte_create(va).is_none() || !self.fill(va, 0, n) {
            if pte(va).is_some() { self.range_free(k, va); }
            return null_mut();
        }
        va as *mut u8
    }

    fn large_free(&mut self, va: u64, n: usize, k: usize) {
        self.drain(va, 0, n);
        self.range_free(k, va);
    }

    fn large_realloc(&mut self, va: u64, n: usize, k: usize, m: usize, j: usize) -> *mut u8 {
        if j == k {
            if m > n { return if self.fill(va, n, m) { va as *mut u8 } else { null_mut() }; }
            // the freed pages may still be in some TLB: they can come back
            // here only through `fill`, so move instead when it matters
            if m == n { return va as *mut u8; }
        }
        if m > n && !Self::room(m - n, m) { return null_mut(); }
        let Some(to) = self.range(j) else { return null_mut() };
        let keep = n.min(m);
        // tables first: from here on nothing may fail half way
        let mut i = 0;
        while i < m {
            if paging::kernel_pte_create(to + i as u64 * PAGE_SIZE).is_none() { self.give_back(j, to); return null_mut(); }
            i += 1.max(512 - ((to >> 12) as usize + i) % 512);
        }
        if m > n && !self.fill(to, n, m) { self.give_back(j, to); return null_mut(); }
        for i in 0..keep {
            let o = i as u64 * PAGE_SIZE;
            if let (Some(a), Some(b)) = (pte(va + o), pte(to + o)) { b.set(a.get()); a.set(0); }
        }
        if n > keep { self.drain(va, keep, n); }
        self.range_free(k, va);
        to as *mut u8
    }

    fn give_back(&mut self, k: usize, va: u64) { if pte(va).is_some() { self.range_free(k, va); } }
}

/// (pages, order of the range) of a large block; None if it is too large.
fn large(l: &Layout) -> Option<(usize, usize)> {
    let n = l.size().max(1).div_ceil(PAGE);
    let k = ((n + 1).next_power_of_two().max(l.align() / PAGE)).trailing_zeros() as usize;
    if k < ORDERS { Some((n, k)) } else { None }
}

/// A large block should not take the reserve: file data that is on the disk too
/// goes first, then pages of programs go to swap. (Whatever is held right now
/// is left alone.)
fn make_way(n: usize) {
    if n <= 16 { return; }
    let short = || pmm::available() < n as u64 + 64;
    if short() { crate::fs::diskroot::reclaim_pages(n + 1024); }
    if short() { super::swap::make_room(n + 256, false); }
}

struct Kheap;

#[global_allocator]
static KHEAP: Kheap = Kheap;

/// The heap is also used by interrupt handlers.
fn locked<R>(f: impl FnOnce(&mut Heap) -> R) -> R {
    let on = crate::arch::cpu::irq_save();
    let r = f(&mut HEAP.lock());
    crate::arch::cpu::irq_restore(on);
    r
}

// ------------------------------------------------ what a processor has by it

/// A few free slots of every size for each processor: most of what is taken was
/// given back a moment ago by the same one, and the lock of the heap is one for
/// all of them. A free slot holds the address of the next.
#[repr(align(128))]
struct Hand { head: [*mut u8; CLASSES], n: [u8; CLASSES] }
struct Hands(core::cell::UnsafeCell<[Hand; crate::arch::smp::MAX_CPUS]>);
unsafe impl Sync for Hands {}
static HANDS: Hands = Hands(core::cell::UnsafeCell::new([const { Hand { head: [null_mut(); CLASSES], n: [0; CLASSES] } }; crate::arch::smp::MAX_CPUS]));

/// So many are fetched and given back at a time; twice that are kept.
const fn few(c: usize) -> u8 { let n = if c < SIZES.len() { SIZES[c] } else { ALIGNED[c - SIZES.len()] }; if n <= 256 { 16 } else if n <= 1024 { 8 } else { 4 } }

/// (with interrupts off)
#[inline]
unsafe fn hand() -> &'static mut Hand { &mut (*HANDS.0.get())[crate::arch::smp::id()] }

#[inline]
unsafe fn take(c: usize) -> *mut u8 {
    if !crate::arch::smp::started() { return locked(|h| h.small_alloc(c)); }
    let on = crate::arch::cpu::irq_save();
    let h = hand();
    let mut p = h.head[c];
    if p.is_null() { p = fetch(h, c); } else { h.head[c] = *(p as *const *mut u8); h.n[c] -= 1; }
    crate::arch::cpu::irq_restore(on);
    p
}
#[inline(never)]
unsafe fn fetch(h: &mut Hand, c: usize) -> *mut u8 {
    let mut g = HEAP.lock();
    let p = g.small_alloc(c);
    if p.is_null() { return p; }
    while h.n[c] < few(c) - 1 {
        let q = g.small_alloc(c);
        if q.is_null() { break; }
        *(q as *mut *mut u8) = h.head[c];
        h.head[c] = q; h.n[c] += 1;
    }
    p
}

#[inline]
unsafe fn give(p: *mut u8, c: usize) {
    if !crate::arch::smp::started() { return locked(|h| h.small_free(p, c)); }
    let on = crate::arch::cpu::irq_save();
    let h = hand();
    if h.head[c] == p { panic!("heap: {:p} is free already", p); }
    if h.n[c] >= 2 * few(c) { back(h, c, few(c)); }
    *(p as *mut *mut u8) = h.head[c];
    h.head[c] = p; h.n[c] += 1;
    crate::arch::cpu::irq_restore(on);
}
#[inline(never)]
unsafe fn back(h: &mut Hand, c: usize, n: u8) {
    let mut g = HEAP.lock();
    for _ in 0..n {
        let p = h.head[c];
        if p.is_null() { break; }
        h.head[c] = *(p as *const *mut u8); h.n[c] -= 1;
        g.small_free(p, c);
    }
}

/// The computer is about to stop, and what it says needs a little memory: from now on
/// it comes from here, whatever state the heap is in and whoever holds its lock.
pub fn spare() { SPARE_ON.store(true, Ordering::Release); }
static SPARE_ON: AtomicBool = AtomicBool::new(false);
static SPARE_AT: AtomicUsize = AtomicUsize::new(0);
#[repr(align(4096))]
struct Spare(core::cell::UnsafeCell<[u8; 256 << 10]>);
unsafe impl Sync for Spare {}
static SPARE: Spare = Spare(core::cell::UnsafeCell::new([0; 256 << 10]));
#[cold]
fn from_spare(l: &Layout) -> *mut u8 {
    let at = align_up(SPARE_AT.load(Ordering::Relaxed) as u64, l.align() as u64) as usize;
    if l.align() > PAGE || at + l.size() > 256 << 10 { return null_mut(); }
    SPARE_AT.store(at + l.size(), Ordering::Relaxed);
    unsafe { (SPARE.0.get() as *mut u8).add(at) }
}

unsafe impl GlobalAlloc for Kheap {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        if SPARE_ON.load(Ordering::Relaxed) { return from_spare(&l); }
        if let Some(c) = small_class(&l) { return take(c); }
        if l.size() <= PAGE && l.align() <= PAGE {
            return match pmm::alloc_reserve() { Some(f) => { locked(|h| h.pages += 1); phys_to_virt(f) } None => null_mut() };
        }
        match large(&l) { Some((n, k)) => { make_way(n); locked(|h| h.large_alloc(n, k)) } None => null_mut() }
    }

    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        if SPARE_ON.load(Ordering::Relaxed) { return; }
        if let Some(c) = small_class(&l) { return give(p, c); }
        if l.size() <= PAGE && l.align() <= PAGE {
            locked(|h| h.pages -= 1);
            return pmm::free_reserve(p as u64 - super::hhdm());
        }
        if let Some((n, k)) = large(&l) { locked(|h| h.large_free(p as u64, n, k)); }
    }

    unsafe fn realloc(&self, p: *mut u8, l: Layout, new: usize) -> *mut u8 {
        let nl = Layout::from_size_align_unchecked(new, l.align());
        match (small_class(&l), small_class(&nl)) {
            _ if SPARE_ON.load(Ordering::Relaxed) => {}
            (Some(a), Some(b)) if a == b => return p,
            (None, None) => match (l.size() <= PAGE && l.align() <= PAGE, new <= PAGE && l.align() <= PAGE) {
                (true, true) => return p,
                (false, false) => {
                    let (Some((n, k)), Some((m, j))) = (large(&l), large(&nl)) else { return null_mut() };
                    if m > n { make_way(m - n); }
                    return locked(|h| h.large_realloc(p as u64, n, k, m, j));
                }
                _ => {}
            },
            _ => {}
        }
        let q = self.alloc(nl);
        if !q.is_null() {
            core::ptr::copy_nonoverlapping(p, q, l.size().min(new));
            self.dealloc(p, l);
        }
        q
    }
}

/// (bytes the heap has or could have, bytes it has)
pub fn stats() -> (usize, usize) {
    let used = locked(|h| h.pages) * PAGE;
    (used + pmm::stats().1 as usize * PAGE, used)
}

/// Exercise every path once at boot; true if all is well.
pub fn self_test() -> bool {
    use alloc::vec::Vec;
    let before = stats().1;
    let mut ok = true;
    {
        // small: every class full, contents intact, alignment
        let mut v: Vec<(*mut u8, Layout)> = Vec::new();
        for i in 0..4000usize {
            let l = Layout::from_size_align(1 + i * 7 % 5000, 1 << (i % 13)).unwrap();
            let p = unsafe { KHEAP.alloc(l) };
            if p.is_null() || p as usize % l.align() != 0 { ok = false; break; }
            unsafe { p.write_bytes(i as u8, l.size()); }
            v.push((p, l));
        }
        for (i, (p, l)) in v.iter().enumerate() {
            let s = unsafe { core::slice::from_raw_parts(*p, l.size()) };
            ok &= s.iter().all(|&b| b == i as u8);
        }
        for (p, l) in v { unsafe { KHEAP.dealloc(p, l); } }
        // large: grow through every order, shrink, and use ranges again
        for round in 0..200u64 {
            let mut w: Vec<u64> = Vec::new();
            for i in 0..(3000 + round * 40) { w.push(i ^ round); }
            w.truncate(700);
            w.shrink_to_fit();
            ok &= w.iter().enumerate().all(|(i, &x)| x == i as u64 ^ round);
            cpu_sync(crate::arch::smp::id());
        }
        // impossible requests fail, they do not stop the kernel
        let mut big: Vec<u8> = Vec::new();
        ok &= big.try_reserve_exact(1 << 46).is_err();
        ok &= big.try_reserve_exact((pmm::stats().0 + 1) as usize * PAGE).is_err();
    }
    ok && stats().1 <= before + CLASSES * KEEP_EMPTY as usize * PAGE
}

pub fn in_use() -> bool { HEAP.is_locked() }
