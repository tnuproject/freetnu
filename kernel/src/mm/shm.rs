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
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};
use spin::Mutex;

/// Reads page `idx` of the file `key` into `buf` (4 KiB, zeroed by the
/// caller). False on an I/O error.
pub type PageIn = fn(key: u64, idx: u64, buf: &mut [u8]) -> bool;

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
    inner: Mutex<Inner>,
}

struct Pager {
    load: PageIn,
    /// Pager key (the inode number; 0 = not on disk yet).
    key: u64,
    dirty: BTreeSet<u64>,
    /// Bytes from here on are not valid on disk (truncated, or never
    /// written): such pages start zeroed instead of being read.
    disk_valid: u64,
    /// The size differs from the one on disk.
    size_dirty: bool,
    /// a file of the boot image: what is changed stays in memory, nothing
    /// waits to be written
    local: bool,
    /// Last use (uptime ms), for choosing what to evict first.
    used: u64,
    /// Page after the last read-in (sequential access: read ahead).
    next: u64,
}

struct Inner { frames: BTreeMap<u64, u64>, size: u64, pager: Option<Pager> }

impl Inner {
    fn set_dirty(&mut self, idx: u64) {
        if let Some(p) = &mut self.pager {
            if p.dirty.insert(idx) && !p.local { DIRTY.fetch_add(1, Ordering::Relaxed); }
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
}

impl ShmObj {
    pub fn new(size: u64) -> ShmObj { ShmObj { seals: core::sync::atomic::AtomicU32::new(NO_SEALS), inner: Mutex::new(Inner { frames: BTreeMap::new(), size, pager: None }) } }

    pub fn from_bytes(data: &[u8]) -> Option<ShmObj> {
        let o = ShmObj::new(0);
        if o.write(0, data) != data.len() { return None; }
        Some(o)
    }

    /// A file of `size` bytes on disk whose pages `load` reads on demand.
    pub fn paged(load: PageIn, key: u64, size: u64) -> ShmObj {
        let o = ShmObj::new(size);
        o.inner.lock().pager = Some(Pager { load, key, dirty: BTreeSet::new(), disk_valid: size, size_dirty: false, local: false, used: crate::arch::pit::uptime_ms(), next: 0 });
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
        }
        if o.write(0, data) != data.len() { return None; }
        Some(o)
    }

    pub fn sealed(&self, what: u32) -> bool { let s = self.seals.load(Ordering::Relaxed); s & NO_SEALS == 0 && s & what != 0 }
    pub fn is_paged(&self) -> bool { self.inner.lock().pager.is_some() }
    pub fn is_local(&self) -> bool { self.inner.lock().pager.as_ref().is_some_and(|p| p.local) }
    pub fn key(&self) -> u64 { self.inner.lock().pager.as_ref().map_or(0, |p| p.key) }

    pub fn size(&self) -> u64 { self.inner.lock().size }

    /// (memory is short: other files' clean pages go first)
    fn new_frame(why: For) -> Option<u64> {
        if why == For::Program { return super::paging::user_frame(true); }
        pmm::alloc_zeroed().or_else(|| { crate::fs::diskroot::reclaim(); pmm::alloc_zeroed() })
    }

    /// The frame of page `idx`: read from disk (paged objects) or zeroed on
    /// first use. `None` when memory is exhausted or the read fails.
    fn frame_locked(g: &mut Inner, idx: u64, why: For) -> Option<u64> {
        if let Some(&f) = g.frames.get(&idx) { return Some(f); }
        let Inner { frames, size, pager } = g;
        let Some(p) = pager else {
            let f = Self::new_frame(why)?;
            frames.insert(idx, f);
            return Some(f);
        };
        p.used = crate::arch::pit::uptime_ms();
        let start = idx * PAGE_SIZE;
        if p.key == 0 || start >= p.disk_valid {
            let f = Self::new_frame(why)?;
            frames.insert(idx, f);
            CACHED.fetch_add(1, Ordering::Relaxed);
            return Some(f);
        }
        // sequential reads fetch up to 32 pages (128 KiB) at once
        let valid_pages = (p.disk_valid.min(*size) + PAGE_SIZE - 1) / PAGE_SIZE;
        let max = if idx == p.next || idx == 0 { 32 } else { 1 };
        let mut n = 1u64;
        while n < max && idx + n < valid_pages && !frames.contains_key(&(idx + n)) { n += 1; }
        // (reading ahead is for when there is room)
        if pmm::short() { n = 1; }
        let mut tmp: Vec<u8> = Vec::new();
        if n > 1 && tmp.try_reserve_exact((n * PAGE_SIZE) as usize).is_err() { n = 1; }
        let first = Self::new_frame(why)?;
        if n == 1 {
            let buf = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(first), PAGE_SIZE as usize) };
            if !(p.load)(p.key, idx, buf) { pmm::free(first); return None; }
        } else {
            tmp.resize((n * PAGE_SIZE) as usize, 0);
            if !(p.load)(p.key, idx, &mut tmp) { pmm::free(first); return None; }
        }
        p.next = idx + n;
        for k in 0..n {
            let f = if k == 0 { first } else { match Self::new_frame(why) { Some(f) => f, None => break } };
            let pg = unsafe { core::slice::from_raw_parts_mut(phys_to_virt(f), PAGE_SIZE as usize) };
            if n > 1 { pg.copy_from_slice(&tmp[(k * PAGE_SIZE) as usize..((k + 1) * PAGE_SIZE) as usize]); }
            // bytes past the valid end (a truncation not written yet)
            let s = (idx + k) * PAGE_SIZE;
            let valid = p.disk_valid.saturating_sub(s).min(PAGE_SIZE) as usize;
            pg[valid..].fill(0);
            frames.insert(idx + k, f);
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
        let f = Self::frame_locked(&mut g, idx, For::Program)?;
        if write && g.pager.is_some() { g.set_dirty(idx); crate::fs::persist::touch(); }
        pmm::share(f);
        Some(f)
    }

    /// The frame of page `idx` (allocated if needed), held by the object:
    /// for drivers that hand the pages to a device (DMA buffers)
    pub fn frame(&self, idx: usize) -> Option<u64> {
        let mut g = self.inner.lock();
        Self::frame_locked(&mut g, idx as u64, For::Data)
    }

    /// Copy of page `idx` for a private mapping. False: it could not be read,
    /// or there is no memory for it (zeros must not take its place).
    pub fn copy_page(&self, idx: usize, dst: u64) -> bool {
        let mut g = self.inner.lock();
        let idx = idx as u64;
        let f = if g.pager.is_some() {
            if idx * PAGE_SIZE >= g.size { return true; }
            let f = Self::frame_locked(&mut g, idx, For::Program);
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
            let f = if paged { match Self::frame_locked(&mut g, idx, For::Program) { Some(f) => Some(f), None => break } } else { g.frames.get(&idx).copied() };
            match f {
                Some(f) => unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f).add(po), buf.as_mut_ptr().add(done), k); },
                None => buf[done..done + k].fill(0),
            }
            done += k;
        }
        done
    }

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
            let Some(f) = Self::frame_locked(&mut g, idx, For::Data) else { break };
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

    /// Zero `len` bytes at `off` (a punched hole), for everybody who maps them.
    pub fn zero(&self, off: u64, len: u64) -> bool {
        let mut g = self.inner.lock();
        let end = off.saturating_add(len).min(g.size);
        let mut pos = off;
        while pos < end {
            let idx = pos / PAGE_SIZE;
            let po = pos % PAGE_SIZE;
            let k = (PAGE_SIZE - po).min(end - pos);
            // a page nobody has used is zero already, unless the disk has it
            let f = if g.pager.is_some() { let Some(f) = Self::frame_locked(&mut g, idx, For::Data) else { return false }; Some(f) } else { g.frames.get(&idx).copied() };
            if let Some(f) = f {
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
            let gone: Vec<u64> = g.frames.range(keep..).map(|(&i, _)| i).collect();
            for i in gone {
                let f = g.frames.remove(&i).unwrap();
                pmm::free(f);
                if let Some(p) = &mut g.pager {
                    CACHED.fetch_sub(1, Ordering::Relaxed);
                    if p.dirty.remove(&i) && !p.local { DIRTY.fetch_sub(1, Ordering::Relaxed); }
                }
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
            if size < p.disk_valid { p.disk_valid = size; }
            if size != old { p.size_dirty = true; }
        }
        g.size = size;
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

    pub fn dirty_pages(&self) -> usize { self.inner.lock().pager.as_ref().map_or(0, |p| p.dirty.len()) }

    pub fn has_dirty(&self) -> bool {
        let g = self.inner.lock();
        g.pager.as_ref().map_or(false, |p| !p.dirty.is_empty() || p.size_dirty || p.key == 0)
    }

    /// Write the dirty pages back: `out(key, pages, size)` gets each dirty
    /// page (index and contents) and the size; on success the pages are
    /// clean and `key` is the file from now on.
    /// At most `max` pages; true if that was all.
    pub fn flush(&self, key: u64, max: usize, out: &mut dyn FnMut(&[(u64, &[u8])], u64) -> Result<(), &'static str>) -> Result<bool, &'static str> {
        let mut g = self.inner.lock();
        let size = g.size;
        let Some(p) = &g.pager else { return Ok(true) };
        let idxs: Vec<u64> = p.dirty.iter().copied().filter(|&i| i * PAGE_SIZE < size).take(max).collect();
        // (a page that is not written yet stays, changed, in memory: nobody
        // reads its place on the disk)
        let part = idxs.len() == max && p.dirty.len() > max;
        let mut list: Vec<(u64, &[u8])> = Vec::with_capacity(idxs.len());
        for &i in &idxs {
            if let Some(&f) = g.frames.get(&i) {
                list.push((i, unsafe { core::slice::from_raw_parts(phys_to_virt(f), PAGE_SIZE as usize) }));
            }
        }
        out(&list, size)?;
        drop(list);
        let p = g.pager.as_mut().unwrap();
        if part {
            for i in &idxs { p.dirty.remove(i); }
            DIRTY.fetch_sub(idxs.len(), Ordering::Relaxed);
        } else {
            DIRTY.fetch_sub(p.dirty.len(), Ordering::Relaxed);
            p.dirty.clear();
        }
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
        // (there may be no memory for a list of them: a few at a time)
        let (mut n, mut from) = (0, 0u64);
        loop {
            let mut gone = [0u64; 256];
            let mut k = 0;
            for (&i, &f) in g.frames.range(from..) {
                if k == gone.len() || n + k >= max { break; }
                from = i + 1;
                if !p.dirty.contains(&i) && !pmm::is_shared(f) { gone[k] = i; k += 1; }
            }
            for i in &gone[..k] { if let Some(f) = g.frames.remove(i) { pmm::free(f); } }
            n += k;
            if k < gone.len() { break; }
        }
        CACHED.fetch_sub(n, Ordering::Relaxed);
        n
    }

    /// Bytes of the object in memory, and when it was last used.
    pub fn resident(&self) -> (usize, u64) {
        let g = self.inner.lock();
        (g.frames.len() * PAGE_SIZE as usize, g.pager.as_ref().map_or(0, |p| p.used))
    }

    /// Stop being a disk file: read every page in (the object becomes a
    /// plain RAM object). False when memory runs out.
    pub fn detach(&self) -> bool {
        let mut g = self.inner.lock();
        if g.pager.is_none() { return true; }
        let pages = (g.size + PAGE_SIZE - 1) / PAGE_SIZE;
        for i in 0..pages { if Self::frame_locked(&mut g, i, For::Data).is_none() { return false; } }
        let p = g.pager.take().unwrap();
        CACHED.fetch_sub(g.frames.len(), Ordering::Relaxed);
        if !p.local { DIRTY.fetch_sub(p.dirty.len(), Ordering::Relaxed); }
        true
    }

    /// Become a disk file (a RAM object moved onto the installed root): every
    /// page is dirty and `key` 0 until the first flush.
    pub fn attach(&self, load: PageIn) {
        let mut g = self.inner.lock();
        if g.pager.is_some() { return; }
        let dirty: BTreeSet<u64> = g.frames.keys().copied().collect();
        CACHED.fetch_add(g.frames.len(), Ordering::Relaxed);
        DIRTY.fetch_add(dirty.len(), Ordering::Relaxed);
        g.pager = Some(Pager { load, key: 0, dirty, disk_valid: 0, size_dirty: true, local: false, used: crate::arch::pit::uptime_ms(), next: 0 });
    }
}

impl Drop for ShmObj {
    fn drop(&mut self) {
        let g = self.inner.get_mut();
        for &f in g.frames.values() { pmm::free(f); }
        if let Some(p) = &g.pager {
            CACHED.fetch_sub(g.frames.len(), Ordering::Relaxed);
            if !p.local { DIRTY.fetch_sub(p.dirty.len(), Ordering::Relaxed); }
        }
    }
}
