//! Physical frame allocator: an intrusive free list of 4 KiB frames, and the
//! parts of memory never handed out yet.
//!
//! Programs and the kernel draw from the same frames. The last ones are kept
//! for the kernel (`alloc_reserve`): a program that eats all memory is
//! stopped, not the system.
use super::{phys_to_virt, PAGE_SIZE};
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use core::panic::Location;
use spin::Mutex;

/// Says that a page is in the free list, with its address mixed in.
const MAGIC: u64 = 0x5afe_f4ee_9a6e_0001;
const MAX_REGIONS: usize = 64;
struct Pmm { head: u64, free: u64, total: u64, reserve: u64, fresh: [(u64, u64); MAX_REGIONS], regions: usize }

static PMM: Mutex<Pmm> = Mutex::new(Pmm { head: 0, free: 0, total: 0, reserve: 0, fresh: [(0, 0); MAX_REGIONS], regions: 0 });

/// The allocator is used by interrupt handlers too.
fn locked<R>(f: impl FnOnce(&mut Pmm) -> R) -> R {
    let on = crate::arch::cpu::irq_save();
    let r = f(&mut PMM.lock());
    crate::arch::cpu::irq_restore(on);
    r
}

impl Pmm {
    fn take(&mut self) -> Option<u64> {
        if self.head != 0 {
            let f = self.head;
            let w = unsafe { *(phys_to_virt(f) as *const [u64; 8]) };
            // written to after it was given back: say what is in it and who
            // gave it, before the list leads anywhere
            if w[1] != f ^ MAGIC || w[0] & (PAGE_SIZE - 1) != 0 {
                self.head = 0;
                let by = if w[2] == 0 || w[2] >> 40 != 0xff_ffff { None } else { Some(unsafe { &*(w[2] as *const Location) }) };
                panic!("free page {:#x} was changed: {:x?} freed at {:?}", f, w, by);
            }
            self.head = w[0];
            set_free(f, false);
            self.free -= 1;
            return Some(f);
        }
        while self.regions > 0 {
            let r = &mut self.fresh[self.regions - 1];
            if r.0 < r.1 { let f = r.0; r.0 += PAGE_SIZE; self.free -= 1; return Some(f); }
            self.regions -= 1;
        }
        None
    }
    #[track_caller]
    fn give(&mut self, f: u64) { self.give_by(f, Location::caller()) }
    fn give_by(&mut self, f: u64, by: &'static Location<'static>) {
        unsafe { *(phys_to_virt(f) as *mut [u64; 3]) = [self.head, f ^ MAGIC, by as *const _ as u64]; }
        unsafe { *(phys_to_virt(f) as *mut u64).add(511) = by as *const _ as u64; }
        self.head = f;
        self.free += 1;
    }
}

/// Look at every free page: how many, and the first few written to since.
pub fn check_free() -> alloc::string::String {
    use core::fmt::Write;
    let mut bad = [(0u64, [0u64; 8], 0u64); 8];
    let (mut n, mut k) = (0u64, 0usize);
    let mut prev = (0u64, [0u64; 8], 0u64);
    locked(|p| {
        let mut f = p.head;
        while f != 0 {
            let w = unsafe { *(phys_to_virt(f) as *const [u64; 8]) };
            n += 1;
            if w[1] != f ^ MAGIC || w[0] & (PAGE_SIZE - 1) != 0 {
                if k < 8 { bad[k] = (f, w, unsafe { *(phys_to_virt(f) as *const u64).add(511) }); k += 1; }
                break;
            }
            prev = (f, w, unsafe { *(phys_to_virt(f) as *const u64).add(511) });
            f = w[0];
        }
    });
    let state = |f: u64| count(f, false).map(|c| c.load(Ordering::Relaxed));
    let mut o = alloc::format!("free list: {} pages\n", n);
    for (f, w, by) in &bad[..k] {
        let by = if by >> 40 != 0xff_ffff { None } else { Some(unsafe { &*(*by as *const Location) }) };
        let _ = writeln!(o, "{:#x} changed: {:x?} freed at {:?}; counter {:x?}", f, w, by, state(*f));
        o.push_str(&super::paging::who_maps(*f));
        let (f, w, b2) = prev;
        let by = if w[2] >> 40 != 0xff_ffff { None } else { Some(unsafe { &*(w[2] as *const Location) }) };
        let _ = writeln!(o, "before it {:#x}: {:x?} freed at {:?}, tail {:x}, counter {:x?}", f, w, by, b2, state(f));
    }
    o
}

/// The physical ranges that were given to it (0, 0: none).
static RAM: Mutex<[(u64, u64); MAX_REGIONS]> = Mutex::new([(0, 0); MAX_REGIONS]);
pub fn ram() -> [(u64, u64); MAX_REGIONS] { *RAM.lock() }

/// Add a physical range (must be mapped in the HHDM) to the allocator.
pub fn add_region(base: u64, len: u64) {
    // (on a PC there is a gap below 4 GiB; elsewhere memory may go through)
    const LIMIT: u64 = 1 << 32;
    if base < LIMIT && base + len > LIMIT { add_region(base, LIMIT - base); return add_region(LIMIT, base + len - LIMIT); }
    let start = super::align_up(base, PAGE_SIZE);
    let mut end = super::align_down(base + len, PAGE_SIZE);
    if end > start { let mut r = RAM.lock(); if let Some(x) = r.iter_mut().find(|x| x.1 == 0) { *x = (start, end); } }
    // the first large region below 4 GiB gives the DMA pool its frames
    {
        let mut d = DMA.lock();
        if d.base == 0 && end > start && end - start >= 4 * DMA_POOL_BYTES && end <= 1 << 32 {
            end -= DMA_POOL_BYTES;
            d.base = end;
            DMA_BASE.store(end, Ordering::Relaxed);
        }
    }
    // and, below it, the arena for devices that address 32 bits only
    {
        let mut l = LOW.lock();
        if l.base == 0 && end > start && end <= 1 << 32 && end - start >= 128 << 20 {
            let size = super::align_down(((end - start) / 32).clamp(8 << 20, LOW_MAX_BYTES), 2 << 20);
            // on a 2 MiB boundary: low_alloc aligns by page index
            let base = super::align_down(end - size, 2 << 20);
            l.base = base;
            l.pages = (((end - base) / PAGE_SIZE) as usize).min(LOW_MAX_PAGES);
            end = base;
        }
    }
    let start = start.max(PAGE_SIZE); // keep phys 0 as "null"
    if end <= start { return; }
    locked(|p| {
        let n = (end - start) / PAGE_SIZE;
        p.free += n;
        p.total += n;
        p.reserve = (p.total / 64).clamp(RESERVE_MIN, RESERVE_MAX);
        if p.regions < MAX_REGIONS {
            p.fresh[p.regions] = (start, end);
            p.regions += 1;
        } else {
            p.free -= n;
            for i in (0..n).rev() { p.give(start + i * PAGE_SIZE); }
        }
    });
}

/// Frames kept for the kernel: 2 to 64 MiB, a 64th of memory in between.
const RESERVE_MIN: u64 = (2 << 20) / PAGE_SIZE;
const RESERVE_MAX: u64 = (64 << 20) / PAGE_SIZE;

/// A frame for a program or a cache: None when only the reserve is left.
pub fn alloc() -> Option<u64> { locked(|p| if p.free <= p.reserve { None } else { p.take() }) }
/// A frame for a program where the kernel cannot wait: half of the reserve
/// may go for that.
pub fn alloc_half() -> Option<u64> { locked(|p| if p.free <= p.reserve / 2 { None } else { p.take() }) }
/// A frame for the kernel itself.
pub fn alloc_reserve() -> Option<u64> { locked(|p| p.take()) }
/// Give back a frame from `alloc_reserve` that was never shared.
#[track_caller]
pub fn free_reserve(f: u64) {
    if f == 0 || f & (PAGE_SIZE - 1) != 0 { panic!("{:#x} given back as a page", f); }
    if set_free(f, true) { panic!("page {:#x} is free already (given back twice)", f); }
    let by = Location::caller();
    locked(|p| p.give_by(f, by));
}
/// Is in the free list. (Pages above the counters' reach are not watched.)
const FREE: u32 = 1 << 31;
/// Set in the counter of a page that a file or a shared object has, where a
/// control group is charged for that: who maps it is not charged again.
const DATA: u32 = 1 << 30;
const USERS: u32 = DATA - 1;
/// From so many users on a page is not counted any more, and never free again:
/// better lost than given to somebody else while it is mapped.
const MANY: u32 = 1 << 29;
/// Mark a page free or in use: was it free?
fn set_free(f: u64, free: bool) -> bool {
    if f >= COUNTED { return false; }
    // (one that was never counted has no counter: it was not free either)
    let Some(c) = count(f, free) else { return false };
    (if free { c.fetch_or(FREE, Ordering::AcqRel) } else { c.fetch_and(!FREE, Ordering::AcqRel) }) & FREE != 0
}
/// Frames free above the reserve.
pub fn available() -> u64 { locked(|p| p.free.saturating_sub(p.reserve)) }
/// Frames there are for one block of `n` in the kernel's heap. One of a
/// moderate size may go into the reserve (what writes to a disk needs such:
/// that is how memory becomes free), but not to its end.
pub fn for_block(n: usize) -> u64 { locked(|p| p.free.saturating_sub(if n <= 128 { p.reserve / 4 } else { p.reserve })) }
/// Is the kernel's own memory running out? Programs that take more of it
/// (mappings, open files, sockets) have to wait (syscall::must_wait).
pub fn starving() -> bool { locked(|p| p.free < p.reserve / 4) }
/// Is memory short? Caches should shrink before `alloc` starts to fail.
pub fn short() -> bool { locked(|p| p.free < p.reserve * 2 + p.total / 32) }

pub fn alloc_reserve_zeroed() -> Option<u64> {
    let f = alloc_reserve()?;
    unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize); }
    Some(f)
}

pub fn alloc_zeroed() -> Option<u64> {
    let f = alloc()?;
    unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize); }
    Some(f)
}

/// Extra references to a frame (copy-on-write between address spaces, shared
/// memory), one counter each: a fork and the exec after it touch every page of
/// the program, so finding a counter has to be next to nothing. The table has
/// three levels and only the parts in use: 512 entries, 512, 1024 counters.
static COUNTS: [AtomicU64; 512] = [const { AtomicU64::new(0) }; 512];
const COUNTED: u64 = 512 * 512 * 1024 * PAGE_SIZE; // 1 TiB
/// Memory above that.
static FAR: Mutex<alloc::collections::BTreeMap<u64, u32>> = Mutex::new(alloc::collections::BTreeMap::new());

/// The next level behind `e`; made if there is none and `make`.
fn level(e: &AtomicU64, make: bool) -> Option<u64> {
    let v = e.load(Ordering::Acquire);
    if v != 0 || !make { return (v != 0).then_some(v); }
    let f = phys_to_virt(alloc_reserve_zeroed().expect("no memory for the page counters")) as u64;
    match e.compare_exchange(0, f, Ordering::AcqRel, Ordering::Acquire) { Ok(_) => Some(f), Err(v) => { free_reserve(f - super::hhdm()); Some(v) } }
}
#[inline]
fn count(f: u64, make: bool) -> Option<&'static AtomicU32> {
    let n = f / PAGE_SIZE;
    let l2 = level(&COUNTS[(n >> 19) as usize], make)? as *const AtomicU64;
    let l1 = level(unsafe { &*l2.add((n >> 10) as usize & 511) }, make)? as *const AtomicU32;
    Some(unsafe { &*l1.add(n as usize & 1023) })
}

/// One more address space maps `f` (copy-on-write fork).
#[track_caller]
pub fn share(f: u64) {
    if f >= COUNTED { let mut g = FAR.lock(); let n = g.entry(f).or_insert(0); *n = (*n + 1).min(MANY); return; }
    if let Some(c) = count(f, true) {
        let was = c.fetch_add(1, Ordering::AcqRel);
        if was & FREE != 0 { panic!("free page {:#x} is shared", f); }
        if was & USERS >= MANY { c.fetch_sub(1, Ordering::AcqRel); }
    }
}
/// How many more than one use `f`.
pub fn sharers(f: u64) -> u32 {
    if f >= COUNTED { return FAR.lock().get(&f).map_or(0, |n| *n as u32); }
    count(f, false).map_or(0, |c| c.load(Ordering::Acquire) & USERS)
}
pub fn is_shared(f: u64) -> bool {
    if f >= COUNTED { return FAR.lock().contains_key(&f); }
    count(f, false).is_some_and(|c| c.load(Ordering::Acquire) & USERS != 0)
}
pub fn set_data(f: u64, on: bool) {
    if f >= COUNTED { return; }
    if let Some(c) = count(f, on) { if on { c.fetch_or(DATA, Ordering::AcqRel); } else { c.fetch_and(!DATA, Ordering::AcqRel); } }
}
pub fn is_data(f: u64) -> bool { f < COUNTED && count(f, false).is_some_and(|c| c.load(Ordering::Acquire) & DATA != 0) }
/// One reference less: false if `f` had no extra one.
fn unshare(f: u64) -> bool {
    if f >= COUNTED {
        let mut s = FAR.lock();
        let Some(n) = s.get_mut(&f) else { return false };
        if *n >= MANY { return true; }
        *n -= 1;
        if *n == 0 { s.remove(&f); }
        return true;
    }
    count(f, false).is_some_and(|c| c.try_update(Ordering::AcqRel, Ordering::Acquire, |n| if n & USERS == 0 { None } else if n & USERS >= MANY { Some(n) } else { Some(n - 1) }).is_ok())
}

/// At boot: a page with more users than can be counted stays in use.
pub fn selftest() -> bool {
    let Some(f) = alloc() else { return true };
    if f >= COUNTED { free(f); return true; }
    let Some(c) = count(f, true) else { return true };
    let of = |n: u32| c.load(Ordering::Acquire) == n;
    share(f);
    let mut ok = of(1) && is_shared(f);
    c.store(MANY - 1, Ordering::Release);
    for _ in 0..3 { share(f); }
    ok &= of(MANY);
    for _ in 0..3 { free(f); }
    ok &= of(MANY) && !is_data(f);
    c.store(0, Ordering::Release);
    free(f);
    ok && of(FREE)
}

/// Contiguous frames for device DMA come from a pool reserved at boot: on a
/// machine with a lot of memory the free list gets scrambled after a while,
/// and finding a run in it means walking millions of frames (seconds with
/// interrupts off: the whole system stops).
const DMA_POOL_BYTES: u64 = 16 << 20;
const DMA_POOL_FRAMES: usize = (DMA_POOL_BYTES / PAGE_SIZE) as usize;
struct DmaPool { base: u64, used: [u64; DMA_POOL_FRAMES / 64] }
static DMA_BASE: AtomicU64 = AtomicU64::new(0);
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
    if f.wrapping_sub(DMA_BASE.load(Ordering::Relaxed)) >= DMA_POOL_BYTES { return false; }
    let mut d = DMA.lock();
    if d.base == 0 || f < d.base || f >= d.base + DMA_POOL_BYTES { return false; }
    let i = ((f - d.base) / PAGE_SIZE) as usize;
    d.used[i / 64] &= !(1 << (i % 64));
    true
}

/// Drop one reference; the frame returns to the free list with the last one.
#[track_caller]
pub fn free(f: u64) {
    if pool_free(f) { return; }
    if unshare(f) { return; }
    free_reserve(f);
}

/// Base of the DMA pool, if one was reserved.
pub fn dma_pool() -> Option<u64> { let b = DMA.lock().base; if b == 0 { None } else { Some(b) } }

/// (total frames, free frames)
pub fn stats() -> (u64, u64) { locked(|p| (p.total, p.free)) }

/// Allocate `n` physically contiguous, zeroed frames (for DMA rings).
/// The free list hands out ascending addresses, so a few retries find a run.
pub fn alloc_contig(n: usize) -> Option<u64> {
    if let Some(b) = pool_alloc(n) {
        unsafe { core::ptr::write_bytes(phys_to_virt(b), 0, n * PAGE_SIZE as usize); }
        return Some(b);
    }
    // memory never used yet is one long run
    let fresh = locked(|p| {
        let len = n as u64 * PAGE_SIZE;
        let i = (0..p.regions).rev().find(|&i| p.fresh[i].1 - p.fresh[i].0 >= len)?;
        p.fresh[i].1 -= len;
        p.free -= n as u64;
        Some(p.fresh[i].1)
    });
    if let Some(b) = fresh {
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

/// `pages` contiguous frames, aligned to `align` frames, that were never used
/// yet, the last byte at or below `high`. The frames skipped for the
/// alignment go to the free list.
pub fn take_run(pages: u64, align: u64, high: u64) -> Option<u64> {
    let (len, align) = (pages * PAGE_SIZE, align * PAGE_SIZE);
    locked(|p| {
        if p.free < p.reserve + pages { return None; }
        // from the end of a region, so that single frames keep coming from
        // its start; the highest region that will do
        let (i, base) = (0..p.regions).rev().find_map(|i| {
            let (lo, hi) = (p.fresh[i].0, p.fresh[i].1.min(high.saturating_add(1)));
            // below a limit inside the region the frames above it stay fresh
            // only if the region could be split: it cannot, so leave it
            if hi != p.fresh[i].1 || hi < lo + len { return None; }
            let b = (hi - len) & !(align - 1);
            if b >= lo { Some((i, b)) } else { None }
        })?;
        let end = p.fresh[i].1;
        p.fresh[i].1 = base;
        p.free -= pages;
        let mut f = base + len;
        while f < end { p.free -= 1; p.give(f); f += PAGE_SIZE; }
        Some(base)
    })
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

/// Is this frame in the arena?
pub fn low_owns(phys: u64) -> bool { let l = LOW.lock(); l.base != 0 && phys >= l.base && phys < l.base + l.pages as u64 * PAGE_SIZE }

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

pub fn in_use() -> bool { PMM.is_locked() || FAR.is_locked() || DMA.is_locked() || LOW.is_locked() }
