//! /dev/gfxtest: a pretend GPU memory manager, for testing what real
//! graphics drivers will rely on without having one (tests/progs/devmap.c).
//! The device exists only when the kernel is booted with `gfxtest`.
//!
//! It hands out buffers the way a GPU driver does: an anonymous file per
//! buffer (like a dma-buf) whose mapping is paged in on demand through
//! mm::devmap, can be moved to other frames while mapped, and can be given
//! write-combining pages; and fences (like a sync_file) that become readable
//! after a time.
use crate::fs::devfile::{self, DevFile};
use crate::mm::devmap::{self, Cache, DevPager, Fault};
use crate::mm::paging::{AddressSpace, Backing, Vma};
use crate::mm::{phys_to_virt, pmm};
use crate::syscall::{put_bytes, uslice};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

// ioctls of /dev/gfxtest
const GT_CREATE: u64 = 0x4701; // arg: { u32 pages, u32 flags } -> buffer descriptor
const GT_FENCE: u64 = 0x4702;  // arg: milliseconds -> fence descriptor
const GT_FRAMES: u64 = 0x4703; // -> frames entered anywhere in the system
const GT_FIRMWARE: u64 = 0x4704; // arg: name (C string) -> size of the file, as a driver would load it
// ioctls of a buffer
const GB_MOVE: u64 = 0x4710;   // move to new frames -> mappings revoked
const GB_REVOKE: u64 = 0x4711; // revoke only -> mappings revoked
const GB_STAT: u64 = 0x4712;   // arg: out { u64 faults, u64 mappings }
const GB_PTE: u64 = 0x4713;    // arg: in/out u64: address -> its page table entry
const GB_KFILL: u64 = 0x4714;  // arg: byte: the device writes it into every page

const F_WC: u32 = 1;
/// first touch by a read enters the page read-only, so that a later write
/// has to come back to the pager
const F_RO_FIRST: u32 = 2;

struct Buf { frames: Mutex<Vec<u64>>, flags: u32, faults: AtomicU64 }

impl Buf {
    fn new(pages: usize, flags: u32) -> Option<Buf> {
        let mut frames = Vec::with_capacity(pages);
        for _ in 0..pages {
            match pmm::alloc_zeroed() {
                Some(f) => frames.push(f),
                None => { for f in frames { pmm::free(f); } return None; }
            }
        }
        Some(Buf { frames: Mutex::new(frames), flags, faults: AtomicU64::new(0) })
    }
    fn revoke(&self) -> usize { self.frames.lock().iter().map(|&f| devmap::revoke(f)).sum() }
    /// Copy every page to a fresh frame and give the old ones back, as a
    /// driver does when it moves a buffer between memory regions.
    fn relocate(&self) -> i64 {
        let n = self.revoke();
        let mut g = self.frames.lock();
        for f in g.iter_mut() {
            let Some(new) = pmm::alloc() else { return -12 };
            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(*f), phys_to_virt(new), 4096); }
            // poison the old frame: a mapping that survived would show it
            unsafe { core::ptr::write_bytes(phys_to_virt(*f), 0xDE, 4096); }
            pmm::free(*f);
            *f = new;
        }
        n as i64
    }
}

impl Drop for Buf {
    fn drop(&mut self) {
        // nothing maps it any more: mappings hold the Arc
        for &f in self.frames.lock().iter() { devmap::revoke(f); pmm::free(f); }
    }
}

struct Pager(Arc<Buf>);

impl DevPager for Pager {
    fn fault(&self, sp: &AddressSpace, m: &Vma, addr: u64, write: bool) -> Fault {
        let Backing::Dev { offset, .. } = &m.backing else { return Fault::Bus };
        let idx = ((offset + (addr - m.start)) / 4096) as usize;
        let Some(&frame) = self.0.frames.lock().get(idx) else { return Fault::Bus };
        self.0.faults.fetch_add(1, Ordering::Relaxed);
        let prot = if self.0.flags & F_RO_FIRST != 0 && !write { m.prot & !2 } else { m.prot };
        let cache = if self.0.flags & F_WC != 0 { Cache::Wc } else { Cache::Wb };
        if devmap::enter(sp, addr, frame, prot, cache) { Fault::Done } else { Fault::Oom }
    }
}

struct BufFile(Arc<Buf>);

impl DevFile for BufFile {
    fn label(&self) -> String { String::from("anon_inode:gfxtest-buf") }
    fn size(&self) -> Option<u64> { Some(self.0.frames.lock().len() as u64 * 4096) }
    fn mmap(&self, off: u64, _len: u64, _prot: u32, shared: bool) -> Result<Backing, i64> {
        if !shared { return Err(-22); } // a private copy of device memory makes no sense
        Ok(Backing::Dev { obj: Arc::new(Pager(self.0.clone())), offset: off })
    }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        match req {
            GB_MOVE => self.0.relocate(),
            GB_REVOKE => self.0.revoke() as i64,
            GB_STAT => {
                let maps: usize = self.0.frames.lock().iter().map(|&f| devmap::mappings(f)).sum();
                let mut b = [0u8; 16];
                b[..8].copy_from_slice(&self.0.faults.load(Ordering::Relaxed).to_le_bytes());
                b[8..].copy_from_slice(&(maps as u64).to_le_bytes());
                match put_bytes(arg, &b) { Ok(()) => 0, Err(e) => e }
            }
            GB_PTE => {
                let Ok(s) = uslice(arg, 8) else { return -14 };
                let va = u64::from_le_bytes(s.try_into().unwrap());
                let Some(sp) = crate::proc::current_space() else { return -14 };
                let pte = crate::mm::paging::pte_of(sp.pml4, va).map_or(0, |p| *p);
                match put_bytes(arg, &pte.to_le_bytes()) { Ok(()) => 0, Err(e) => e }
            }
            GB_KFILL => {
                for &f in self.0.frames.lock().iter() { unsafe { core::ptr::write_bytes(phys_to_virt(f), arg as u8, 4096); } }
                0
            }
            _ => -25,
        }
    }
}

/// Readable (POLLIN) once the time has come, like a sync_file whose fence
/// has signalled.
struct Fence { at_ms: u64 }

impl DevFile for Fence {
    fn label(&self) -> String { String::from("anon_inode:gfxtest-fence") }
    fn poll(&self) -> u16 { if crate::arch::pit::uptime_ms() >= self.at_ms { crate::fs::file::POLLIN } else { 0 } }
}

pub fn enabled() -> bool { crate::cmdline_arg("gfxtest").is_some() }

pub fn ioctl(req: u64, arg: u64) -> i64 {
    match req {
        GT_CREATE => {
            let Ok(s) = uslice(arg, 8) else { return -14 };
            let pages = u32::from_le_bytes(s[..4].try_into().unwrap()) as usize;
            let flags = u32::from_le_bytes(s[4..].try_into().unwrap());
            if pages == 0 || pages > 4096 { return -22; }
            let Some(b) = Buf::new(pages, flags) else { return -12 };
            devfile::install(Arc::new(BufFile(Arc::new(b))), crate::fs::file::O_RDWR | crate::fs::file::O_CLOEXEC)
        }
        GT_FENCE => devfile::install(Arc::new(Fence { at_ms: crate::arch::pit::uptime_ms() + arg.min(60_000) }), crate::fs::file::O_RDONLY | crate::fs::file::O_CLOEXEC),
        GT_FRAMES => devmap::frames() as i64,
        GT_FIRMWARE => match crate::syscall::ustr(arg) {
            Ok(name) => match crate::drivers::firmware::load(&name) { Ok(d) => d.len() as i64, Err(e) => e },
            Err(e) => e,
        },
        _ => -25,
    }
}
