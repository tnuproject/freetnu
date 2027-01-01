//! Shared memory objects: the pages behind memfd_create, /dev/shm files,
//! MAP_SHARED|MAP_ANONYMOUS regions, RAM files mapped MAP_SHARED, and the
//! page cache of large files on the installed root.
//!
//! Every mapping of an object maps the same physical frames, so writes by one
//! process are seen by all the others at once (Wayland wl_shm buffers, Qt and
//! Firefox shared memory). The object holds one reference to each frame and
//! every page table entry one more (`pmm::share`), so a frame is freed when
//! the object and the last mapping are gone.
//!
//! A *paged* object is a file on disk: a page is read in by the pager the
//! first time it is touched, written pages are remembered as dirty until the
//! filesystem writes them back (`flush`), and clean pages no mapping uses
//! can be dropped again (`evict`) when memory is needed. Only the pages in
//! use are in memory, so a file can be much larger than RAM.
use super::{phys_to_virt, pmm, PAGE_SIZE};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::Arc;
use alloc::vec::Vec;
use crate::cgroup::Data;
use core::sync::atomic::{AtomicUsize, Ordering};
use spin::Mutex;

/// Reads page `idx` of the file `key` into `buf` (4 KiB, zeroed by the
/// caller). False on an I/O error.
pub type PageIn = fn(key: u64, idx: u64, buf: &mut [u8]) -> bool;

/// Where on which device the pages `idx..idx + n` of the file `key` are:
/// (byte of the request, byte of the device, length); what is missing reads as
/// zeros. None: only the pager itself can read them.
pub type Place = fn(key: u64, idx: u64, n: usize) -> Option<(usize, Vec<(usize, u64, usize)>)>;

/// Pages read at once, at places that are a multiple of it.
const AHEAD: u64 = 32;

/// Frames held by paged objects (all of them) and how many are dirty.
pub static CACHED: AtomicUsize = AtomicUsize::new(0);
pub static DIRTY: AtomicUsize = AtomicUsize::new(0);

/// Seals (F_ADD_SEALS): what can no longer be done to a memfd.
pub const SEAL_SEAL: u32 = 1;
pub const SEAL_SHRINK: u32 = 2;
pub const SEAL_GROW: u32 = 4;
pub const SEAL_WRITE: u32 = 8;
pub const SEAL_FUTURE_WRITE: u32 = 16;
pub const SEAL_EXEC: u32 = 32;
/// Not a seal: the object is no memfd, and has none.
pub const NO_SEALS: u32 = 1 << 31;

pub struct ShmObj {
    pub seals: core::sync::atomic::AtomicU32,
    inner: crate::fs::held::Held<Inner>,
}

struct Pager {
    load: PageIn,
    place: Option<Place>,
    /// counts what changes the file on the disk: what was read before is old
    turn: u64,
    /// Pager key (the inode number; 0 = not on disk yet).
    key: u64,
    dirty: BTreeSet<u64>,
    /// Bytes from here on are not valid on disk (truncated, or never
    /// written): such pages start zeroed instead of being read.
    disk_valid: u64,
    /// The size differs from the one on disk.
    size_dirty: bool,
    /// It was shorter meanwhile (so much was left): what the disk has behind
    /// that goes before anything is written.
    cut: u64,
    /// Pages given back (holes) whose place the disk still has.
    gone: BTreeSet<u64>,
    /// Room it takes on the disk, in 512 bytes, if that is known; and the
    /// range somebody asked room for (fallocate).
    stored: Option<u64>,
    promised: super::ranges::Ranges<()>,
    /// a file of the boot image: what is changed stays in memory, nothing
    /// waits to be written
    local: bool,
    /// Last use (uptime ms), for choosing what to evict first.
    used: u64,
    /// Page after the last read-in (sequential access: read ahead).
    next: u64,
    /// Nothing of it could be dropped: not looked for again before this time.
    bare: u64,
}

/// What `flush` hands on: changed pages (one without data is a hole) and the
/// size, or a part of the file that has to have room on the disk.
pub enum Put<'a> { Pages(&'a [(u64, &'a [u8])], u64), Room(u64, u64) }

struct Inner { frames: BTreeMap<u64, u64>, size: u64, pager: Option<Pager>, bill: Bill }

/// The control group that pays for the pages (the first that had one of them
/// brought), and for how many.
struct Bill { who: Option<Arc<Data>>, n: u64 }
impl Bill {
    fn came(&mut self, f: u64, paged: bool) {
        if self.who.is_none() { self.who = crate::cgroup::data(); }
        if let Some(w) = &self.who { pmm::set_data(f, true); self.n += 1; w.add(paged, 1); }
    }
    fn went(&mut self, paged: bool, n: usize) {
        let n = (n as u64).min(self.n);
        if let Some(w) = &self.who { self.n -= n; w.add(paged, -(n as i64)); }
    }
}
impl Bill { /** pages of a file on a disk now, or no more */ fn moved(&self, paged: bool) { if let Some(w) = &self.who { w.add(!paged, -(self.n as i64)); w.add(paged, self.n as i64); } } }
fn let_go(f: u64) { pmm::set_data(f, false); pmm::free(f); }

impl Inner {
    fn set_dirty(&mut self, idx: u64) {
        if let Some(p) = &mut self.pager {
            if p.dirty.insert(idx) && !p.local { DIRTY.fetch_add(1, Ordering::Relaxed); }
            if !p.gone.is_empty() { p.gone.remove(&idx); }
        }
    }
}

/// What a page is wanted for when memory runs out.
#[derive(Clone, Copy, PartialEq)]
enum For {
    /// a program that has a right to it: another program goes instead
    Program,
    /// more data in a file: that ends with "no space left"
    Data,
    /// the same, and every page has to stay
    Whole,
}

impl ShmObj {
    pub fn new(size: u64) -> ShmObj { ShmObj { seals: core::sync::atomic::AtomicU32::new(NO_SEALS), inner: crate::fs::held::Held::new(Inner { frames: BTreeMap::new(), size, pager: None, bill: Bill { who: None, n: 0 } }) } }

    pub fn from_bytes(data: &[u8]) -> Option<ShmObj> {
        let o = ShmObj::new(0);
        if o.write(0, data) != data.len() { return None; }
        Some(o)
    }

    /// A file of `size` bytes on disk whose pages `load` reads on demand.
    pub fn paged(load: PageIn, key: u64, size: u64) -> ShmObj {
        let o = ShmObj::new(size);
        o.inner.lock().pager = Some(Pager { load, place: None, turn: 0, key, dirty: BTreeSet::new(), disk_valid: size, size_dirty: false, cut: u64::MAX, gone: BTreeSet::new(), stored: None, promised: Default::default(), local: false, used: crate::arch::pit::uptime_ms(), next: 0, bare: 0 });
        o
    }

    /// A file of the boot image, read from there page by page.
    pub fn from_image(load: PageIn, key: u64, size: u64) -> ShmObj {
        let o = ShmObj::paged(load, key, size);
        o.inner.lock().pager.as_mut().unwrap().local = true;
        o
    }

    /// A file whose data is `data` (all of it still to be written to disk).
    pub fn paged_from(load: PageIn, key: u64, data: &[u8]) -> Option<ShmObj> {
        let o = ShmObj::paged(load, key, 0);
        {
            let mut g = o.inner.lock();
            let p = g.pager.as_mut().unwrap();
            p.disk_valid = 0;
            p.size_dirty = true;
            p.stored = Some(0);
        }
        if o.write(0, data) != data.len() { return None; }
        Some(o)
    }

    /// Its pages can also be read by themselves (`bring`).
    pub fn placed(self, place: Place) -> ShmObj { if let Some(p) = &mut self.inner.lock().pager { p.place = Some(place); } self }

    /// Page `idx` is not in memory: which ones to read with it. One after the
    /// other in a file, or (`around`) a program's own page and its neighbours:
    /// a disk needs for 128 KiB hardly longer than for 4.
    fn window(frames: &BTreeMap<u64, u64>, p: &Pager, size: u64, idx: u64, around: bool) -> (u64, u64) {
        let valid = (p.disk_valid.min(size) + PAGE_SIZE - 1) / PAGE_SIZE;
        // (reading ahead is for when there is room)
        if pmm::short() { return (idx, 1); }
        let (from, to) = if idx == p.next || idx == 0 { (idx, idx + AHEAD) } else if around { (idx & !(AHEAD - 1), (idx & !(AHEAD - 1)) + AHEAD) } else { (idx, idx + 1) };
        let from = frames.range(from..idx).next_back().map_or(from, |f| f.0 + 1);
        let to = frames.range(idx + 1..to).next().map_or(to, |f| *f.0).min(valid.max(idx + 1));
        // (holes are not read)
        let from = p.gone.range(from..idx).next_back().map_or(from, |g| g + 1);
        let to = p.gone.range(idx + 1..to).next().copied().unwrap_or(to);
        (from, to - from)
    }

    /// Pages of from..=to in memory, and how many of them wait to be written.
    pub fn present(&self, from: u64, to: u64) -> (u64, u64) {
        let g = self.inner.lock();
        if from > to { return (0, 0); }
        (g.frames.range(from..=to).count() as u64, g.pager.as_ref().map_or(0, |p| p.dirty.range(from..=to).count() as u64))
    }

    /// Is page `idx` past the end?
    pub fn ends(&self, idx: usize) -> bool { idx as u64 * PAGE_SIZE >= self.inner.lock().size.max(PAGE_SIZE) }

    /// The first page of from..=to that is not in memory.
    pub fn missing(&self, from: u64, to: u64) -> Option<u64> {
        let g = self.inner.lock();
        if g.pager.is_none() { return None; }
        let to = to.min((g.size + PAGE_SIZE - 1) / PAGE_SIZE);
        let mut at = from;
        for &i in g.frames.range(from..to.max(from)).map(|f| f.0) { if i != at { break; } at += 1; }
        (at < to).then_some(at)
    }

    /// Read page `idx` and others with it from the disk, and let the other
    /// processors use the kernel meanwhile (smp::unlocked: the caller holds
    /// nothing). False: nothing came of it, the pager has to do it.
    pub fn bring(&self, idx: u64, around: bool) -> bool {
        if !crate::arch::smp::may_leave() { return false; }
        let (key, turn, valid, place, from, n) = {
            let g = self.inner.lock();
            if g.frames.contains_key(&idx) { return true; }
            let Some(p) = &g.pager else { return false };
            let Some(place) = p.place else { return false };
            if p.key == 0 || idx * PAGE_SIZE >= p.disk_valid || p.gone.contains(&idx) { return false; }
            let (from, n) = Self::window(&g.frames, p, g.size, idx, around);
            (p.key, p.turn, p.disk_valid, place, from, n)
        };
        let Some((dev, runs)) = place(key, from, n as usize) else { return false };
        let mut fresh: Vec<u64> = Vec::with_capacity(n as usize);
        for _ in 0..n { let Some(f) = pmm::alloc() else { break }; fresh.push(f); }
        if (from + fresh.len() as u64) <= idx || fresh.len() < n as usize { for f in fresh { pmm::free(f); } return false; }
        let whole = runs.iter().map(|r| r.2).sum::<usize>() == (n * PAGE_SIZE) as usize;
        let ok = {
            let fresh = &fresh[..];
            crate::drivers::block::read_unlocked(dev, &runs, &mut || {
                if !whole { for &f in fresh { unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize); } } }
            }, &mut |at, bytes| {
                let mut done = 0;
                while done < bytes.len() {
                    let (pg, po) = ((at + done) / PAGE_SIZE as usize, (at + done) % PAGE_SIZE as usize);
                    let k = (PAGE_SIZE as usize - po).min(bytes.len() - done);
                    unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr().add(done), phys_to_virt(fresh[pg]).add(po), k); }
                    done += k;
                }
            })
        };
        let mut g = self.inner.lock();
        let Inner { frames, pager, bill, .. } = &mut *g;
        let same = ok && pager.as_ref().is_some_and(|p| p.key == key && p.turn == turn && p.disk_valid == valid);
        if !same { for f in fresh { pmm::free(f); } return false; }
        let p = pager.as_mut().unwrap();
        p.used = crate::arch::pit::uptime_ms();
        p.next = from + n;
        for (k, f) in fresh.into_iter().enumerate() {
            let i = from + k as u64;
            if frames.contains_key(&i) { pmm::free(f); continue; }
            // bytes past the valid end (a truncation not written yet)
            let v = valid.saturating_sub(i * PAGE_SIZE).min(PAGE_SIZE) as usize;
            if v < PAGE_SIZE as usize { unsafe { core::ptr::write_bytes(phys_to_virt(f).add(v), 0, PAGE_SIZE as usize - v); } }
            frames.insert(i, f);
            bill.came(f, true);
            CACHED.fetch_add(1, Ordering::Relaxed);
        }
        true
    }

    /// The frames of those of the pages idx..idx + out.len() that are in
    /// memory, each with a reference for a page table entry (0: not there).
    pub fn near(&self, idx: u64, out: &mut [u64]) {
        let g = self.inner.lock();
        let end = (idx + out.len() as u64).min((g.size + PAGE_SIZE - 1) / PAGE_SIZE);
        if end <= idx { return; }
        for (&i, &f) in g.frames.range(idx..end) { pmm::share(f); out[(i - idx) as usize] = f; }
    }

    /// The same without the kernel lock, of those that are in `want`. None:
    /// the one at `me` is not in memory, or it would count as changed (`write`).
    pub fn near_now(&self, idx: u64, out: &mut [u64], me: usize, want: u32, write: bool) -> Option<()> {
        let g = crate::swift::hold(&self.inner)?;
        if write && g.pager.is_some() || !g.frames.contains_key(&(idx + me as u64)) || (idx + me as u64) * PAGE_SIZE >= g.size.max(PAGE_SIZE) { return None; }
        let end = (idx + out.len() as u64).min(g.size.max(PAGE_SIZE).div_ceil(PAGE_SIZE));
        for (&i, &f) in g.frames.range(idx..end) { let k = (i - idx) as usize; if want >> k & 1 != 0 { pmm::share(f); out[k] = f; } }
        Some(())
    }
    /// `copy_page` without it, if the page is in memory.
    pub fn copy_now(&self, idx: u64, to: u64) -> Option<()> {
        let g = crate::swift::hold(&self.inner)?;
        if idx * PAGE_SIZE >= g.size.max(PAGE_SIZE) { return None; }
        let f = *g.frames.get(&idx)?;
        unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f), phys_to_virt(to), PAGE_SIZE as usize); }
        Some(())
    }

    pub fn sealed(&self, what: u32) -> bool { let s = self.seals.load(Ordering::Relaxed); s & NO_SEALS == 0 && s & what != 0 }
    pub fn is_paged(&self) -> bool { self.inner.lock().pager.is_some() }
    pub fn is_local(&self) -> bool { self.inner.lock().pager.as_ref().is_some_and(|p| p.local) }
    pub fn key(&self) -> u64 { self.inner.lock().pager.as_ref().map_or(0, |p| p.key) }

    pub fn size(&self) -> u64 { self.inner.lock().size }
    /// Pages of it that are in memory.
    pub fn resident(&self) -> usize { self.inner.lock().frames.len() }
    /// How much room it has on its disk now, in 512 bytes.
    pub fn set_stored(&self, n: Option<u64>) { if let Some(p) = &mut self.inner.lock().pager { p.stored = n; } }
    /// Somebody asked for room for this range.
    pub fn promise(&self, from: u64, to: u64) {
        if let Some(p) = &mut self.inner.lock().pager { if from < to { p.promised.set(from, to, ()); } }
    }
    /// The room a file on a disk takes, in 512 bytes: what is there, and what
    /// will be when all is written.
    pub fn room(&self) -> u64 { ShmObj::room_of(&self.inner.lock()) }
    /// Its size and room, if nobody has it locked for longer.
    /// How often it was changed (fs::held).
    #[inline] pub fn turn(&self) -> u64 { self.inner.turn() }
    pub fn facts_now(&self) -> Option<(u64, u64)> { crate::swift::hold(&self.inner).map(|g| (g.size, ShmObj::room_of(&g))) }
    fn room_of(g: &Inner) -> u64 {
        let all = g.size.div_ceil(PAGE_SIZE);
        let Some(p) = &g.pager else { return g.frames.len() as u64 * 8 };
        let most = all.saturating_sub(p.gone.len() as u64) * 8;
        let Some(n) = p.stored else { return most };
        let (new, back) = (p.dirty.len() as u64 - p.gone.len() as u64, p.gone.range(..p.disk_valid.div_ceil(PAGE_SIZE)).count() as u64);
        (n + new * 8 + p.promised.all().iter().map(|r| r.1 - r.0).sum::<u64>().div_ceil(512)).saturating_sub(back * 8).min(most)
    }

    /// (memory is short: other files' clean pages go first)
    fn new_frame(why: For) -> Option<u64> {
        if why == For::Program { return super::paging::user_frame(true); }
        pmm::alloc_zeroed().or_else(|| { crate::fs::diskroot::reclaim(); pmm::alloc_zeroed() })
    }

    /// The frame of page `idx`: read from disk (paged objects) or zeroed on
    /// first use. `None` when memory is exhausted or the read fails.
    fn frame_locked(g: &mut Inner, idx: u64, why: For, around: bool) -> Option<u64> {
        if let Some(&f) = g.frames.get(&idx) { return Some(f); }
        let Inner { frames, size, pager, bill } = g;
        let Some(p) = pager else {
            let f = Self::new_frame(why)?;
            frames.insert(idx, f);
            bill.came(f, false);
            return Some(f);
        };
        p.used = crate::arch::pit::uptime_ms();
        let start = idx * PAGE_SIZE;
        // A file larger than what is left of memory: its own first pages make
        // room for the next ones. (Whoever looks for memory further on does
        // not come to this file: it is held here.)
        if why != For::Whole && p.key != 0 && p.used >= p.bare && pmm::available() < 2 * AHEAD {
            let n = Self::forget(frames, p, bill, 1024, idx..idx + 1);
            if n < 64 { p.bare = p.used + 100; }
        }
        if p.key == 0 || start >= p.disk_valid || p.gone.contains(&idx) {
            let f = Self::new_frame(why)?;
            frames.insert(idx, f);
            bill.came(f, true);
            CACHED.fetch_add(1, Ordering::Relaxed);
            return Some(f);
        }
        // (the page fault is served again when the page has come: trap.rs)
        let c = crate::arch::smp::this();
        if c.lazy && p.place.is_some() { c.wants = true; return None; }
        let (mut from, mut n) = Self::window(frames, p, *size, idx, around);
        let mut tmp: Vec<u8> = Vec::new();
        if n > 1 && tmp.try_reserve_exact((n * PAGE_SIZE) as usize).is_err() { (from, n) = (idx, 1); }
        let first = Self::new_frame(why)?;
        if n == 1 {
            let buf = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(first), PAGE_SIZE as usize) };
            if !(p.load)(p.key, idx, buf) { pmm::free(first); return None; }
        } else {
            tmp.resize((n * PAGE_SIZE) as usize, 0);
            if !(p.load)(p.key, from, &mut tmp) { pmm::free(first); return None; }
        }
        p.next = from + n;
        for k in 0..n {
            let f = if from + k == idx { first } else { match Self::new_frame(why) { Some(f) => f, None => continue } };
            let pg = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(f), PAGE_SIZE as usize) };
            if n > 1 { pg.copy_from_slice(&tmp[(k * PAGE_SIZE) as usize..((k + 1) * PAGE_SIZE) as usize]); }
            // bytes past the valid end (a truncation not written yet)
            let s = (from + k) * PAGE_SIZE;
            let valid = p.disk_valid.saturating_sub(s).min(PAGE_SIZE) as usize;
            pg[valid..].fill(0);
            frames.insert(from + k, f);
            bill.came(f, true);
            CACHED.fetch_add(1, Ordering::Relaxed);
        }
        Some(first)
    }

    /// Frame for a mapping of page `idx` (with a reference for the PTE).
    /// Pages past the end of the object cannot be mapped (SIGBUS on Linux).
    /// A writable shared mapping of a file page counts as a change to it.
    pub fn map_frame(&self, idx: usize, write: bool) -> Option<u64> {
        let mut g = self.inner.lock();
        let idx = idx as u64;
        if idx * PAGE_SIZE >= g.size.max(PAGE_SIZE) { return None; }
        let f = Self::frame_locked(&mut g, idx, For::Program, true)?;
        if write && g.pager.is_some() { g.set_dirty(idx); crate::fs::persist::touch(); }
        pmm::share(f);
        Some(f)
    }

    /// The frame of page `idx` (allocated if needed), held by the object:
    /// for drivers that hand the pages to a device (DMA buffers)
    pub fn frame(&self, idx: usize) -> Option<u64> {
        let mut g = self.inner.lock();
        Self::frame_locked(&mut g, idx as u64, For::Data, false)
    }

    /// Copy of page `idx` for a private mapping. False: it could not be read,
    /// or there is no memory for it (zeros must not take its place).
    pub fn copy_page(&self, idx: usize, dst: u64) -> bool {
        let mut g = self.inner.lock();
        let idx = idx as u64;
        let f = if g.pager.is_some() {
            if idx * PAGE_SIZE >= g.size { return true; }
            let f = Self::frame_locked(&mut g, idx, For::Program, true);
            if f.is_none() { return false; }
            f
        } else { g.frames.get(&idx).copied() };
        if let Some(f) = f {
            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f), phys_to_virt(dst), PAGE_SIZE as usize); }
        }
        true
    }

    /// Read at `off`. Returns the bytes read (fewer at the end of the
    /// object, or when a page cannot be read from disk).
    pub fn read(&self, off: u64, buf: &mut [u8]) -> usize {
        let mut g = self.inner.lock();
        if off >= g.size { return 0; }
        let n = (buf.len() as u64).min(g.size - off) as usize;
        let paged = g.pager.is_some();
        let mut done = 0;
        while done < n {
            let pos = off + done as u64;
            let idx = pos / PAGE_SIZE;
            let po = (pos % PAGE_SIZE) as usize;
            let k = (PAGE_SIZE as usize - po).min(n - done);
            let f = if paged { match Self::frame_locked(&mut g, idx, For::Program, false) { Some(f) => Some(f), None => break } } else { g.frames.get(&idx).copied() };
            match f {
                Some(f) => unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f).add(po), buf.as_mut_ptr().add(done), k); },
                None => buf[done..done + k].fill(0),
            }
            done += k;
        }
        done
    }

    /// `read` for a call that holds nothing and waits for nothing (swift.rs), to
    /// the program's memory. None: a page is not here, or not there.
    pub fn give(&self, off: u64, to: u64, len: usize) -> Option<usize> {
        let g = crate::swift::share(&self.inner)?;
        if off >= g.size { return Some(0); }
        let n = (len as u64).min(g.size - off) as usize;
        let mut done = 0;
        let mut pages = g.frames.range(off / PAGE_SIZE..).map(|(&i, &f)| (i, f)).peekable();
        while done < n {
            let pos = off + done as u64;
            let po = (pos % PAGE_SIZE) as usize;
            let mut k = (PAGE_SIZE as usize - po).min(n - done);
            let (mut i, f) = pages.next()?;
            if i != pos / PAGE_SIZE { return None; }
            // (pages that lie behind one another in memory go in one piece)
            while done + k < n && pages.next_if_eq(&(i + 1, f + (po + k) as u64)).is_some() { i += 1; k += (PAGE_SIZE as usize).min(n - done - k); }
            if !crate::swift::give(to + done as u64, unsafe { phys_to_virt(f).add(po) }, k) { return None; }
            done += k;
        }
        Some(n)
    }
    pub fn try_size(&self) -> Option<u64> { crate::swift::hold(&self.inner).map(|g| g.size) }

    /// Write at `off`, growing the object. Returns the bytes written (less
    /// than asked only when memory runs out).
    pub fn write(&self, off: u64, data: &[u8]) -> usize {
        let mut g = self.inner.lock();
        let mut done = 0;
        while done < data.len() {
            let pos = off + done as u64;
            let idx = pos / PAGE_SIZE;
            let po = (pos % PAGE_SIZE) as usize;
            let k = (PAGE_SIZE as usize - po).min(data.len() - done);
            let Some(f) = Self::frame_locked(&mut g, idx, For::Data, false) else { break };
            unsafe { core::ptr::copy_nonoverlapping(data.as_ptr().add(done), phys_to_virt(f).add(po), k); }
            g.set_dirty(idx);
            done += k;
        }
        let end = off + done as u64;
        if end > g.size {
            g.size = end;
            if let Some(p) = &mut g.pager { p.size_dirty = true; }
        }
        done
    }

    /// The first place from `off` on that has something in it, or (`hole`) that
    /// has nothing: zeros take no room, whoever wrote them. None: there is none.
    pub fn next(&self, off: u64, hole: bool) -> Option<u64> { self.next_of(off, hole, None) }
    /// The same for a file on a disk, `there`: what the disk has of it (from,
    /// to), in order.
    pub fn next_of(&self, off: u64, hole: bool, there: Option<&[(u64, u64)]>) -> Option<u64> {
        let g = self.inner.lock();
        if off >= g.size { return None; }
        if let (Some(p), Some(l)) = (g.pager.as_ref(), there) {
            let end = g.size.div_ceil(PAGE_SIZE);
            let mut k = 0;
            for i in off / PAGE_SIZE..end {
                while l.get(k).is_some_and(|r| r.1 <= i * PAGE_SIZE) { k += 1; }
                let something = match g.frames.get(&i) {
                    Some(&f) if p.dirty.contains(&i) => unsafe { core::slice::from_raw_parts(phys_to_virt(f) as *const u64, PAGE_SIZE as usize / 8) }.iter().any(|w| *w != 0),
                    _ => i * PAGE_SIZE < p.disk_valid && !p.gone.contains(&i) && l.get(k).is_some_and(|r| r.0 < (i + 1) * PAGE_SIZE),
                };
                if something != hole { return Some((i * PAGE_SIZE).max(off)); }
            }
            return if hole { Some(g.size) } else { None };
        }
        let end = g.size.div_ceil(PAGE_SIZE);
        // (what is not in memory and may be on the disk counts as something)
        let known = g.pager.as_ref().map_or(0, |p| if p.key != 0 { p.disk_valid.div_ceil(PAGE_SIZE) } else { 0 });
        let mut i = off / PAGE_SIZE;
        let found = |p: u64| Some((p * PAGE_SIZE).max(off).min(g.size));
        for (&k, &f) in g.frames.range(i..end) {
            if hole { if i.max(known) < k { return found(i.max(known)); } } else if i < k.min(known) { return found(i); }
            let empty = unsafe { core::slice::from_raw_parts(phys_to_virt(f) as *const u64, PAGE_SIZE as usize / 8) }.iter().all(|w| *w == 0);
            if empty == hole { return found(k); }
            i = k + 1;
        }
        if hole { found(i.max(known)) } else if i < known.min(end) { found(i) } else { None }
    }
    /// Every page of [off, off + len) is there, with zeros where there was nothing.
    pub fn fill(&self, off: u64, len: u64) -> bool {
        let mut g = self.inner.lock();
        (off / PAGE_SIZE..off.saturating_add(len).min(g.size).div_ceil(PAGE_SIZE)).all(|i| Self::frame_locked(&mut g, i, For::Data, false).is_some())
    }

    /// Zero `len` bytes at `off` (a punched hole), for everybody who maps them.
    pub fn zero(&self, off: u64, len: u64) -> bool {
        let mut g = self.inner.lock();
        if let Some(p) = &mut g.pager { p.promised.cut(off, off.saturating_add(len), |_| true); }
        let end = off.saturating_add(len).min(g.size);
        let mut pos = off;
        while pos < end {
            let idx = pos / PAGE_SIZE;
            let po = pos % PAGE_SIZE;
            let k = (PAGE_SIZE - po).min(end - pos);
            // a whole page of a file on a disk: its place there is given back
            // with the next writing
            if k == PAGE_SIZE && g.pager.is_some() {
                let f = g.frames.get(&idx).copied();
                if let Some(f) = f {
                    if pmm::is_shared(f) { unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize); } } else {
                        g.frames.remove(&idx);
                        g.bill.went(true, 1);
                        CACHED.fetch_sub(1, Ordering::Relaxed);
                        let_go(f);
                    }
                }
                g.set_dirty(idx);
                let p = g.pager.as_mut().unwrap();
                p.gone.insert(idx);
                p.turn += 1;
                pos += k;
                continue;
            }
            // a page nobody has used is zero already, unless the disk has it
            let f = if g.pager.is_some() { let Some(f) = Self::frame_locked(&mut g, idx, For::Data, false) else { return false }; Some(f) } else { g.frames.get(&idx).copied() };
            // (a whole page only the file has goes back)
            if let Some(f) = f.filter(|f| k == PAGE_SIZE && !pmm::is_shared(*f)) {
                g.frames.remove(&idx);
                g.bill.went(false, 1);
                let_go(f);
            } else if let Some(f) = f {
                unsafe { core::ptr::write_bytes(phys_to_virt(f).add(po as usize), 0, k as usize); }
                g.set_dirty(idx);
            }
            pos += k;
        }
        true
    }

    /// ftruncate: shrinking frees the object's references to the pages past
    /// the end (and zeroes the tail of the last page).
    pub fn truncate(&self, size: u64) {
        let mut g = self.inner.lock();
        let keep = (size + PAGE_SIZE - 1) / PAGE_SIZE;
        if size < g.size {
            // the rest of the last page is zero from now on, on the disk too
            if size % PAGE_SIZE != 0 && g.pager.as_ref().is_some_and(|p| p.key != 0 && size < p.disk_valid) { let _ = Self::frame_locked(&mut g, keep - 1, For::Data, false); }
            let gone: Vec<u64> = g.frames.range(keep..).map(|(&i, _)| i).collect();
            let paged = g.pager.is_some();
            g.bill.went(paged, gone.len());
            for i in gone {
                let f = g.frames.remove(&i).unwrap();
                let_go(f);
                if let Some(p) = &mut g.pager {
                    CACHED.fetch_sub(1, Ordering::Relaxed);
                    if p.dirty.remove(&i) && !p.local { DIRTY.fetch_sub(1, Ordering::Relaxed); }
                }
            }
            if let Some(p) = &mut g.pager {
                p.gone.split_off(&keep);
                // (holes wait without a page)
                let n = p.dirty.split_off(&keep).len();
                if !p.local { DIRTY.fetch_sub(n, Ordering::Relaxed); }
            }
            let po = (size % PAGE_SIZE) as usize;
            if po != 0 {
                if let Some(&f) = g.frames.get(&(keep - 1)) {
                    unsafe { core::ptr::write_bytes(phys_to_virt(f).add(po), 0, PAGE_SIZE as usize - po); }
                    g.set_dirty(keep - 1);
                }
            }
        }
        let old = g.size;
        if let Some(p) = &mut g.pager {
            p.turn += 1;
            if size < p.disk_valid { p.disk_valid = size; }
            if size < old { p.cut = p.cut.min(size); p.promised.cut(size, u64::MAX, |_| true); }
            if size != old { p.size_dirty = true; }
        }
        g.size = size;
    }

    /// Give back up to `n` of the last pages, for one that has the object to
    /// itself and lets go of a large one in steps (no file on a disk). False:
    /// there are none left.
    pub fn shed(&self, n: usize) -> bool {
        let mut g = self.inner.lock();
        if g.pager.is_some() { return false; }
        let mut gone = 0;
        while gone < n { let Some((_, f)) = g.frames.pop_last() else { break }; let_go(f); gone += 1; }
        g.bill.went(false, gone);
        !g.frames.is_empty()
    }

    /// All the data (exec of a memfd, conversion back to a plain file).
    pub fn to_vec(&self) -> Vec<u8> {
        let n = self.size() as usize;
        let mut v = Vec::new();
        if v.try_reserve_exact(n).is_err() { return v; }
        v.resize(n, 0);
        let k = self.read(0, &mut v);
        v.truncate(k);
        v
    }

    // ------------------------------------------------------------ page cache

    pub fn dirty_frames(&self) -> alloc::vec::Vec<u64> { let g = self.inner.lock(); g.pager.as_ref().map_or(alloc::vec::Vec::new(), |p| p.dirty.iter().filter_map(|i| g.frames.get(i).copied()).collect()) }
    pub fn dirty_pages(&self) -> usize { self.inner.lock().pager.as_ref().map_or(0, |p| p.dirty.len()) }

    pub fn has_dirty(&self) -> bool {
        let g = self.inner.lock();
        g.pager.as_ref().map_or(false, |p| !p.dirty.is_empty() || p.size_dirty || p.key == 0 || p.promised.all().first().is_some_and(|r| r.0 < g.size))
    }

    /// Write the dirty pages back: `out(key, pages, size)` gets each dirty
    /// page (index and contents) and the size; on success the pages are
    /// clean and `key` is the file from now on.
    /// At most `max` pages; true if that was all.
    pub fn flush(&self, key: u64, max: usize, out: &mut dyn FnMut(Put) -> Result<(), &'static str>) -> Result<bool, &'static str> {
        let mut g = self.inner.lock();
        let size = g.size;
        let Some(p) = &g.pager else { return Ok(true) };
        let idxs: Vec<u64> = p.dirty.iter().copied().filter(|&i| i * PAGE_SIZE < size).take(max).collect();
        // (a page that is not written yet stays, changed, in memory: nobody
        // reads its place on the disk)
        let part = idxs.len() == max && p.dirty.len() > max;
        let mut list: Vec<(u64, &[u8])> = Vec::with_capacity(idxs.len());
        for &i in &idxs {
            let hole = p.gone.contains(&i);
            if let Some(&f) = g.frames.get(&i) {
                let d = unsafe { core::slice::from_raw_parts(phys_to_virt(f), PAGE_SIZE as usize) };
                list.push((i, if hole && d.iter().all(|b| *b == 0) { &[] } else { d }));
            } else if hole { list.push((i, &[])); }
        }
        if p.cut < size && p.key != 0 { out(Put::Pages(&[], p.cut))?; }
        // (first what goes, then the room that is asked for, then the rest)
        let room: Vec<(u64, u64)> = p.promised.all().iter().map(|r| (r.0, r.1.min(size))).filter(|r| r.0 < r.1).collect();
        if !room.is_empty() {
            let holes: Vec<(u64, &[u8])> = list.iter().filter(|p| p.1.is_empty()).copied().collect();
            out(Put::Pages(&holes, size))?;
            list.retain(|p| !p.1.is_empty());
            for (a, b) in &room { out(Put::Room(*a, *b))?; }
        }
        out(Put::Pages(&list, size))?;
        drop(list);
        let p = g.pager.as_mut().unwrap();
        if part {
            for i in &idxs { p.dirty.remove(i); p.gone.remove(i); }
            DIRTY.fetch_sub(idxs.len(), Ordering::Relaxed);
        } else {
            DIRTY.fetch_sub(p.dirty.len(), Ordering::Relaxed);
            p.dirty.clear();
            p.gone.clear();
        }
        p.cut = u64::MAX;
        for (a, b) in room { p.promised.cut(a, b, |_| true); }
        p.turn += 1;
        p.key = key;
        p.disk_valid = size;
        p.size_dirty = false;
        Ok(!part)
    }

    /// Drop clean pages no mapping uses. Returns the frames freed.
    pub fn evict(&self, max: usize) -> usize {
        let Some(mut g) = self.inner.try_lock() else { return 0 };
        let g = &mut *g;
        let Some(p) = &g.pager else { return 0 };
        if p.key == 0 { return 0; }
        let Inner { frames, pager, bill, .. } = g;
        Self::forget(frames, pager.as_ref().unwrap(), bill, max, 0..0)
    }

    /// Drop up to `max` clean pages that no mapping uses, but not those of `but`.
    fn forget(frames: &mut BTreeMap<u64, u64>, p: &Pager, bill: &mut Bill, max: usize, but: core::ops::Range<u64>) -> usize {
        // (there may be no memory for a list of them: a few at a time)
        let (mut n, mut from) = (0, 0u64);
        loop {
            let mut gone = [0u64; 256];
            let mut k = 0;
            for (&i, &f) in frames.range(from..) {
                if k == gone.len() || n + k >= max { break; }
                from = i + 1;
                if !p.dirty.contains(&i) && !but.contains(&i) && !pmm::is_shared(f) { gone[k] = i; k += 1; }
            }
            for i in &gone[..k] { if let Some(f) = frames.remove(i) { let_go(f); } }
            n += k;
            if k < gone.len() { break; }
        }
        CACHED.fetch_sub(n, Ordering::Relaxed);
        bill.went(true, n);
        n
    }

    /// Does one of these pay for it?
    pub fn paid_by(&self, who: &[Arc<Data>]) -> bool { self.inner.try_lock().is_some_and(|g| g.bill.who.as_ref().is_some_and(|w| w.now().is_some_and(|w| who.iter().any(|x| Arc::ptr_eq(x, &w))))) }

    /// When it was last used. None: it is in use right now (this is asked
    /// where memory is short, maybe by the one that has it).
    pub fn last_used(&self) -> Option<u64> { self.inner.try_lock().map(|g| g.pager.as_ref().map_or(0, |p| p.used)) }

    /// Stop being a disk file: read every page in (the object becomes a
    /// plain RAM object). False when memory runs out.
    pub fn detach(&self) -> bool {
        let mut g = self.inner.lock();
        if g.pager.is_none() { return true; }
        let pages = (g.size + PAGE_SIZE - 1) / PAGE_SIZE;
        for i in 0..pages { if Self::frame_locked(&mut g, i, For::Whole, false).is_none() { return false; } }
        let p = g.pager.take().unwrap();
        CACHED.fetch_sub(g.frames.len(), Ordering::Relaxed);
        g.bill.moved(false);
        if !p.local { DIRTY.fetch_sub(p.dirty.len(), Ordering::Relaxed); }
        true
    }

    /// Become a disk file (a RAM object moved onto the installed root): every
    /// page is dirty and `key` 0 until the first flush.
    pub fn attach(&self, load: PageIn, place: Place) {
        let mut g = self.inner.lock();
        if g.pager.is_some() { return; }
        let dirty: BTreeSet<u64> = g.frames.keys().copied().collect();
        CACHED.fetch_add(g.frames.len(), Ordering::Relaxed);
        g.bill.moved(true);
        DIRTY.fetch_add(dirty.len(), Ordering::Relaxed);
        g.pager = Some(Pager { load, place: Some(place), turn: 0, key: 0, dirty, disk_valid: 0, size_dirty: true, cut: u64::MAX, gone: BTreeSet::new(), stored: Some(0), promised: Default::default(), local: false, used: crate::arch::pit::uptime_ms(), next: 0, bare: 0 });
    }
}

impl Drop for ShmObj {
    fn drop(&mut self) {
        let g = self.inner.get_mut();
        g.bill.went(g.pager.is_some(), usize::MAX);
        for &f in g.frames.values() { let_go(f); }
        if let Some(p) = &g.pager {
            CACHED.fetch_sub(g.frames.len(), Ordering::Relaxed);
            if !p.local { DIRTY.fetch_sub(p.dirty.len(), Ordering::Relaxed); }
        }
    }
}
