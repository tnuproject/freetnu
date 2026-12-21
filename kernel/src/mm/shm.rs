//! Shared memory objects: the pages behind memfd_create, /dev/shm files,
//! MAP_SHARED|MAP_ANONYMOUS regions and RAM files mapped MAP_SHARED.
//!
//! Every mapping of an object maps the same physical frames, so writes by one
//! process are seen by all the others at once (Wayland wl_shm buffers, Qt and
//! Firefox shared memory). The object holds one reference to each frame and
//! every page table entry one more (`pmm::share`), so a frame is freed when
//! the object and the last mapping are gone.
use super::{phys_to_virt, pmm, PAGE_SIZE};
use alloc::vec::Vec;
use spin::Mutex;

pub struct ShmObj {
    inner: Mutex<Inner>,
}

struct Inner { frames: Vec<u64>, size: u64 }

impl ShmObj {
    pub fn new(size: u64) -> ShmObj { ShmObj { inner: Mutex::new(Inner { frames: Vec::new(), size }) } }

    pub fn from_bytes(data: &[u8]) -> Option<ShmObj> {
        let o = ShmObj::new(0);
        if o.write(0, data) != data.len() { return None; }
        Some(o)
    }

    pub fn size(&self) -> u64 { self.inner.lock().size }

    /// The frame of page `idx`, allocated (zeroed) on first use. `None`
    /// when memory is exhausted.
    fn frame_locked(g: &mut Inner, idx: usize) -> Option<u64> {
        if g.frames.len() <= idx { g.frames.resize(idx + 1, 0); }
        if g.frames[idx] == 0 { g.frames[idx] = pmm::alloc_zeroed()?; }
        Some(g.frames[idx])
    }

    /// Frame for a mapping of page `idx` (with a reference for the PTE).
    /// Pages past the end of the object cannot be mapped (SIGBUS on Linux).
    pub fn map_frame(&self, idx: usize) -> Option<u64> {
        let mut g = self.inner.lock();
        if idx as u64 * PAGE_SIZE >= g.size.max(PAGE_SIZE) && idx as u64 * PAGE_SIZE >= g.size { return None; }
        let f = Self::frame_locked(&mut g, idx)?;
        pmm::share(f);
        Some(f)
    }

    /// The frame of page `idx` (allocated if needed), held by the object:
    /// for drivers that hand the pages to a device (DMA buffers)
    pub fn frame(&self, idx: usize) -> Option<u64> {
        let mut g = self.inner.lock();
        Self::frame_locked(&mut g, idx)
    }

    /// Copy of page `idx` for a private mapping.
    pub fn copy_page(&self, idx: usize, dst: u64) {
        let g = self.inner.lock();
        if let Some(&f) = g.frames.get(idx) {
            if f != 0 { unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f), phys_to_virt(dst), PAGE_SIZE as usize); } }
        }
    }

    pub fn read(&self, off: u64, buf: &mut [u8]) -> usize {
        let g = self.inner.lock();
        if off >= g.size { return 0; }
        let n = (buf.len() as u64).min(g.size - off) as usize;
        let mut done = 0;
        while done < n {
            let pos = off + done as u64;
            let idx = (pos / PAGE_SIZE) as usize;
            let po = (pos % PAGE_SIZE) as usize;
            let k = (PAGE_SIZE as usize - po).min(n - done);
            match g.frames.get(idx) {
                Some(&f) if f != 0 => unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f).add(po), buf.as_mut_ptr().add(done), k); },
                _ => buf[done..done + k].fill(0),
            }
            done += k;
        }
        n
    }

    /// Write at `off`, growing the object. Returns the bytes written (less
    /// than asked only when memory runs out).
    pub fn write(&self, off: u64, data: &[u8]) -> usize {
        let mut g = self.inner.lock();
        let mut done = 0;
        while done < data.len() {
            let pos = off + done as u64;
            let idx = (pos / PAGE_SIZE) as usize;
            let po = (pos % PAGE_SIZE) as usize;
            let k = (PAGE_SIZE as usize - po).min(data.len() - done);
            let Some(f) = Self::frame_locked(&mut g, idx) else { break };
            unsafe { core::ptr::copy_nonoverlapping(data.as_ptr().add(done), phys_to_virt(f).add(po), k); }
            done += k;
        }
        let end = off + done as u64;
        if end > g.size { g.size = end; }
        done
    }

    /// ftruncate: shrinking frees the object's references to the pages past
    /// the end (and zeroes the tail of the last page).
    pub fn truncate(&self, size: u64) {
        let mut g = self.inner.lock();
        let keep = ((size + PAGE_SIZE - 1) / PAGE_SIZE) as usize;
        if size < g.size {
            while g.frames.len() > keep { let f = g.frames.pop().unwrap(); if f != 0 { pmm::free(f); } }
            let po = (size % PAGE_SIZE) as usize;
            if po != 0 {
                if let Some(&f) = g.frames.get(keep - 1) {
                    if f != 0 { unsafe { core::ptr::write_bytes(phys_to_virt(f).add(po), 0, PAGE_SIZE as usize - po); } }
                }
            }
        }
        g.size = size;
    }

    /// All the data (exec of a memfd, conversion back to a plain file).
    pub fn to_vec(&self) -> Vec<u8> {
        let n = self.size() as usize;
        let mut v = alloc::vec![0u8; n];
        self.read(0, &mut v);
        v
    }
}

impl Drop for ShmObj {
    fn drop(&mut self) {
        for &f in self.inner.get_mut().frames.iter() { if f != 0 { pmm::free(f); } }
    }
}
