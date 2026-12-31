//! Graphics cards driven by OpenBSD's DRM code, which is not in the kernel
//! but in driver images (kmod.rs, docs/design/graphics.md).
//!
//! `drm.kmod` contains the DRM core and the C glue for it
//! (compat/bsd/freetnu/drm). It finds here what only the Rust kernel can do:
//! address space, contiguous memory, pages in programs, descriptors, waking
//! pollers, the console's framebuffer. In return it registers a table of
//! functions (`Ops`), and this file makes files of them: /dev/dri/card0 and
//! renderD128, dma-bufs and sync files.
//!
//! Three things differ between Linux, whose programs we run, and OpenBSD,
//! whose drivers these are, and are translated here: the direction bits of
//! ioctl numbers, the error numbers, and the file description (a program's
//! open file is a minor number of its own in OpenBSD's DRM).
//!
//! Closing. The last reference to a file or a mapping can go away anywhere,
//! also under a spin lock (the table of an exiting process), and the drivers
//! sleep when they release an object. So a drop only puts the object on a
//! list; the list is worked through at the end of close(2), before the next
//! open, and by the kernel's work queue for everything else.
use crate::drivers::gfxsysfs::{self, Parent};
use super::payers::{charge, program};
use crate::fs::devfile::{self, DevFile};
use crate::fs::file::{FileKind, POLLIN, O_CLOEXEC, O_NONBLOCK, O_RDWR};
use crate::fs::vfs::{self, Device, Kind, Node};
use crate::kmod::export;
use crate::mm::devmap::{self, Cache, DevPager, Entered, Fault};
use crate::mm::paging::{self, AddressSpace, Backing, Vma};
use crate::mm::{contig, kva, pmm};
use crate::syscall::{put_bytes, uslice};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::cell::Cell;
use core::ffi::{c_char, c_int, c_void};
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU32, Ordering};
use spin::Mutex;

/// `struct freetnu_gfx_ops` (compat/bsd/freetnu/drm/gfx.h). Results are 0 or
/// an OpenBSD error number.
#[repr(C)]
pub struct Ops {
    open: extern "C" fn(c_int, c_int, *mut c_int) -> c_int,
    close: extern "C" fn(c_int),
    ioctl: extern "C" fn(c_int, u64, *mut u8) -> c_int,
    read: extern "C" fn(c_int, *mut u8, usize, *mut usize) -> c_int,
    poll: extern "C" fn(c_int) -> c_int,
    mmap: extern "C" fn(c_int, c_int, u64, u64) -> *mut c_void,
    fault: extern "C" fn(*mut c_void, *const c_void, *const FaultArgs) -> c_int,
    uobj_rele: extern "C" fn(*mut c_void),
    file_rele: extern "C" fn(*mut c_void),
    file_poll: extern "C" fn(*mut c_void) -> c_int,
    file_ioctl: extern "C" fn(*mut c_void, u64, *mut u8) -> c_int,
    file_size: extern "C" fn(*mut c_void) -> i64,
    file_mmap: extern "C" fn(*mut c_void, c_int, *mut u64, u64) -> *mut c_void,
    file_label: extern "C" fn(*mut c_void) -> *const c_char,
    vt: extern "C" fn(c_int),
    master: extern "C" fn(c_int) -> c_int,
    events: extern "C" fn(c_int) -> usize,
}

#[repr(C)]
struct FaultArgs { start: u64, end: u64, offset: u64, addr: u64, lo: u64, hi: u64, prot: c_int, write: c_int, wc: c_int }

static OPS: AtomicPtr<Ops> = AtomicPtr::new(core::ptr::null_mut());
fn ops() -> Option<&'static Ops> { unsafe { OPS.load(Ordering::Acquire).as_ref() } }

/// Does a driver image drive the display (rather than the firmware
/// framebuffer of drivers/drm.rs)?
pub fn active() -> bool { CARD.lock().is_some() }
/// ... and does it calculate too (3D)?
pub fn renders() -> bool { CARD.lock().as_ref().is_some_and(|c| c.render) }

// ------------------------------------------------------------ errors

/// An OpenBSD error number as a Linux system call result.
fn errno(e: c_int) -> i64 {
    -match e {
        0 => return 0,
        // ERESTART, EJUSTRETURN: a signal came; libdrm calls again
        i32::MIN..=-1 => 4,
        11 => 35, // EDEADLK
        1..=34 => e as i64,
        35 => 11, // EAGAIN
        36 => 115, 37 => 114,
        38..=61 => (e + 50) as i64, // ENOTSOCK .. ECONNREFUSED: same order
        62 => 40, 63 => 36, 64 => 112, 65 => 113, 66 => 39, 69 => 122, 70 => 116,
        77 => 37, 78 => 38,
        84 => 84, 87 => 75, 88 => 125, 89 => 43, 90 => 42, 91 => 95, 92 => 74, 93 => 131, 94 => 130, 95 => 71,
        _ => 5,
    }
}

// ------------------------------------------------------------ releasing

enum Dead { Minor(c_int), File(usize), Object(usize) }
static DEAD: Mutex<Vec<Dead>> = Mutex::new(Vec::new());
static WORK_QUEUED: AtomicBool = AtomicBool::new(false);

fn bury(d: Dead) {
    DEAD.lock().push(d);
    if !WORK_QUEUED.swap(true, Ordering::AcqRel) {
        crate::kthread::WORK.queue(|| { WORK_QUEUED.store(false, Ordering::Release); release_dead(); });
    }
}

/// Release what programs no longer use. Sleeps: call it with no lock held.
pub fn release_dead() {
    super::nvidia::release_dead();
    let Some(o) = ops() else { return };
    if !crate::kthread::can_sleep() { return; }
    loop {
        let list = core::mem::take(&mut *DEAD.lock());
        if list.is_empty() { return; }
        for d in list {
            match d {
                Dead::Minor(m) => (o.close)(m),
                Dead::File(f) => (o.file_rele)(f as *mut c_void),
                Dead::Object(u) => (o.uobj_rele)(u as *mut c_void),
            }
        }
    }
}

// ------------------------------------------------------------ mappings

/// A reference to a `struct uvm_object` whose pages the driver decides.
/// `offset` and `len` are those of the mapping as it was made: the drivers
/// recognise it by them, also when only a part of it is left (a program may
/// unmap the rest, or change its protection, which splits it).
struct Object { uobj: usize, offset: u64, len: u64, wc: bool }
impl Drop for Object { fn drop(&mut self) { bury(Dead::Object(self.uobj)); } }

impl DevPager for Object {
    fn fault(&self, sp: &AddressSpace, m: &Vma, addr: u64, write: bool) -> Fault {
        let (Some(o), Backing::Dev { offset, .. }) = (ops(), &m.backing) else { return Fault::Bus };
        let start = m.start.wrapping_sub(offset.wrapping_sub(self.offset));
        // (the drivers count on it: past the end there is nothing to map)
        if addr.wrapping_sub(start) >= self.len { return Fault::Bus; }
        let a = FaultArgs { start, end: start.wrapping_add(self.len), offset: self.offset, addr: addr & !0xfff, lo: m.start, hi: m.end, prot: m.prot as c_int, write: write as c_int, wc: self.wc as c_int };
        let t = Touch { sp, m, stale: Cell::new(false) };
        match (o.fault)(self.uobj as *mut c_void, &t as *const Touch as *const c_void, &a) {
            _ if t.stale.get() => Fault::Retry,
            // (a signal ended the driver's wait for the buffer: first the signal, then again)
            0 if !paging::user_ok(sp.pml4, addr & !0xfff, write) && crate::kthread::signal_pending() => Fault::Retry,
            0 => Fault::Done,
            i32::MIN..=-1 | 35 => Fault::Retry,
            12 => Fault::Oom,
            e => { crate::klog!("drm: page fault at {:#x} (object offset {:#x}): error {}", addr, offset + (addr - m.start), e); Fault::Bus }
        }
    }
}

fn cache(c: c_int) -> Cache { match c { 1 => Cache::Wc, 2 => Cache::Uc, _ => Cache::Wb } }

/// The fault a driver is working on: what it hands back to `user_enter`.
struct Touch<'a> { sp: &'a AddressSpace, m: &'a Vma, stale: Cell<bool> }

/// A driver enters a page in the program that faulted.
extern "C" fn user_enter(touch: *const c_void, va: u64, pa: u64, prot: c_int, c: c_int) -> c_int {
    let Some(t) = (unsafe { (touch as *const Touch).as_ref() }) else { return 0 };
    match devmap::enter(t.sp, t.m, va, pa, prot as u32, cache(c)) {
        Entered::Yes => 1,
        // (no error for the driver: the program touches the address again)
        Entered::Stale => { t.stale.set(true); 1 }
        Entered::No => 0,
    }
}
extern "C" fn user_revoke(pa: *const u64, n: usize) { if n != 0 { devmap::revoke_all(unsafe { core::slice::from_raw_parts(pa, n) }.iter().copied()); } }

/// The current program's address space, to write to it later from a thread
/// of a driver; NULL in a thread of the kernel. To be given back.
extern "C" fn space_get() -> *const c_void { crate::proc::current_space().map_or(core::ptr::null(), |s| Arc::into_raw(s) as *const c_void) }
extern "C" fn space_put(space: *const c_void) { if !space.is_null() { drop(unsafe { Arc::from_raw(space as *const AddressSpace) }); } }
extern "C" fn space_write(space: *const c_void, va: u64, buf: *const u8, len: usize) -> c_int {
    let Some(sp) = (unsafe { (space as *const AddressSpace).as_ref() }) else { return 0 };
    sp.write(va, unsafe { core::slice::from_raw_parts(buf, len) }) as c_int
}
extern "C" fn in_program() -> c_int { crate::proc::current_space().is_some() as c_int }

/// Map an object into the current program (uvm_map): the address, or 0.
/// Takes over one reference to the object if it succeeds.
extern "C" fn user_map(uobj: *mut c_void, off: u64, len: u64, prot: c_int, wc: c_int) -> u64 {
    let len = crate::mm::align_up(len, 4096);
    let Some(sp) = crate::proc::current_space() else { return 0 };
    let Some(start) = sp.find_free(len) else { return 0 };
    sp.add_vma(Vma { start, end: start + len, prot: prot as u32, backing: Backing::Dev { obj: Arc::new(Object { uobj: uobj as usize, offset: off, len, wc: wc != 0 }), offset: off }, name: "dev", marks: 0 });
    start
}

fn object(u: *mut c_void, offset: u64, len: u64, shared: bool) -> Result<Backing, i64> {
    if u.is_null() { return Err(-22); }
    // (built first: the reference is ours now, and dropping it gives it back)
    let obj = Arc::new(Object { uobj: u as usize, offset, len: crate::mm::align_up(len, 4096), wc: false });
    if !shared { return Err(-22); }
    Ok(Backing::Dev { obj, offset })
}

// ------------------------------------------------------------ memory

extern "C" fn page_free(pa: u64) { contig::free_page(pa); }
extern "C" fn memory(total: *mut usize, free: *mut usize) {
    let (t, f) = pmm::stats();
    unsafe { *total = t as usize; *free = f as usize; }
}
extern "C" fn set_page_fill(f: extern "C" fn(u64)) { kva::set_page_fill(f); }

// ------------------------------------------------------------ who asks

extern "C" fn breathe_c() { crate::arch::smp::breathe(); }
extern "C" fn charge_c(program: u64, n: i64) -> c_int { charge(program, n) as c_int }

/// A driver asks whether the program that makes the request may do it. What
/// the kernel does by itself (a card that starts, a thread of a driver) may.
/// Priority on the GPU is for the program that has the display, too: that is
/// an ordinary user's compositor.
extern "C" fn capable(cap: c_int) -> c_int {
    const SYS_NICE: c_int = 23;
    (in_program() == 0 || crate::proc::cred::capable(cap as u32) || cap == SYS_NICE && has_display()) as c_int
}

/// Has the running program the card open as its master?
fn has_display() -> bool {
    let Some(o) = ops() else { return false };
    let files = crate::proc::with_current(|p| p.files.clone());
    let open: Vec<_> = files.lock().fds.iter().flatten().cloned().collect();
    open.iter().any(|f| match f.try_lock().map(|f| match &f.kind { FileKind::Dev(d) => Some(d.clone()), _ => None }) {
        Some(Some(d)) => d.any().and_then(|a| a.downcast_ref::<CardFile>()).is_some_and(|c| !c.render && (o.master)(c.minor) != 0),
        _ => false,
    })
}

// ------------------------------------------------------------ processor

static FPU: Mutex<Option<alloc::boxed::Box<crate::proc::Fpu>>> = Mutex::new(None);
static FPU_DEPTH: AtomicU32 = AtomicU32::new(0);

/// The display code of amdgpu computes in floating point. The vector
/// registers belong to the program that made the system call: they are saved
/// here and put back. No sleeping in between (as on Linux and OpenBSD).
extern "C" fn fpu_enter() {
    if FPU_DEPTH.fetch_add(1, Ordering::AcqRel) != 0 { return; }
    let mut g = FPU.lock();
    let f = g.get_or_insert_with(crate::proc::Fpu::zeroed);
    crate::proc::fxsave_current(f);
    crate::proc::fxrstor_from(&crate::proc::fresh_fpu());
}
extern "C" fn fpu_exit() {
    if FPU_DEPTH.fetch_sub(1, Ordering::AcqRel) != 1 { return; }
    if let Some(f) = FPU.lock().as_ref() { crate::proc::fxrstor_from(f); }
}
extern "C" fn flush_caches() { crate::arch::smp::flush_caches(); }

// ------------------------------------------------------------ descriptors

/// A `struct file` of OpenBSD's code (dma-buf, sync_file) as a file of ours.
/// Holds one reference to it.
struct BsdFile(usize);
impl Drop for BsdFile { fn drop(&mut self) { bury(Dead::File(self.0)); } }

const DMA_BUF_TYPE: u64 = b'b' as u64;
const SYNC_TYPE: u64 = b'>' as u64;

/// Copies the argument of a Linux ioctl in, calls `f`, copies it out.
fn with_arg(req: u64, arg: u64, f: impl FnOnce(*mut u8) -> i64) -> i64 {
    let size = (req >> 16 & 0x3fff) as usize;
    if size == 0 { return f(core::ptr::null_mut()); }
    // what the driver does not get from the program is zero
    let mut b = if req & 1 << 30 != 0 { match uslice(arg, size) { Ok(s) => s.to_vec(), Err(e) => return e } } else { alloc::vec![0u8; size] };
    let r = f(b.as_mut_ptr());
    // (also after an error, as on Linux: a wait that timed out says what is left)
    if req & 2 << 30 != 0 { if let Err(e) = put_bytes(arg, &b) { return e; } }
    r
}

impl DevFile for BsdFile {
    fn label(&self) -> String {
        ops().map(|o| super::bsd::cstr((o.file_label)(self.0 as *mut c_void))).map_or(String::from("anon_inode:drm"), String::from)
    }
    fn bsd_file(&self) -> usize { self.0 }
    fn poll(&self) -> u16 { ops().map_or(0, |o| (o.file_poll)(self.0 as *mut c_void) as u16) }
    fn stamp(&self) -> Option<u64> { Some(self.0 as u64) }
    fn size(&self) -> Option<u64> {
        let s = (ops()?.file_size)(self.0 as *mut c_void);
        if s < 0 { None } else { Some(s as u64) }
    }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        let Some(o) = ops() else { return -19 };
        if !matches!(req >> 8 & 0xff, DMA_BUF_TYPE | SYNC_TYPE) { return -25; }
        with_arg(req, arg, |b| errno((o.file_ioctl)(self.0 as *mut c_void, req, b)))
    }
    fn mmap(&self, off: u64, len: u64, prot: u32, shared: bool) -> Result<Backing, i64> {
        let o = ops().ok_or(-19i64)?;
        let mut at = off;
        object((o.file_mmap)(self.0 as *mut c_void, prot as c_int, &mut at, len), at, len, shared)
    }
}

/// A descriptor number that is taken but has no file yet (the driver decides
/// the number first, does the work, then puts the file there or gives up).
struct Reserved;
impl DevFile for Reserved { fn label(&self) -> String { String::from("anon_inode:[reserved]") } }

extern "C" fn fd_reserve() -> c_int { devfile::install(Arc::new(Reserved), O_RDWR | O_CLOEXEC) as c_int }

/// Put `file` (whose reference goes with it) at the reserved number `fd`.
extern "C" fn fd_set(fd: c_int, file: *mut c_void, cloexec: c_int) {
    let f = devfile::open(Arc::new(BsdFile(file as usize)), O_RDWR);
    let files = crate::proc::with_current(|p| p.files.clone());
    let old = {
        let mut g = files.lock();
        let i = fd as usize;
        if i >= g.fds.len() { drop(g); drop(f); return; }
        g.cloexec[i] = cloexec != 0;
        g.fds[i].replace(f)
    };
    drop(old);
}
extern "C" fn fd_unset(fd: c_int) { crate::syscall::close_fd(fd as u64); }
/// The `struct file` behind a descriptor, or null. The caller takes its own
/// reference before anything else can run.
extern "C" fn fd_get(fd: c_int) -> *mut c_void {
    devfile::get(fd as u64).map_or(0, |d| d.bsd_file()) as *mut c_void
}

/// Something came for this open file (a card's by `Ops::events`, or a fence's
/// or buffer's): the programs that wait for it look again, no others.
extern "C" fn tell(file: usize) { crate::proc::tell(file as u64); }

extern "C" fn eventfd_get(fd: c_int) -> *mut c_void {
    let Ok(f) = crate::syscall::get_fd(fd as u64) else { return core::ptr::null_mut() };
    let e = match &f.lock().kind {
        FileKind::EventFd(e) => e.clone(),
        _ => return core::ptr::null_mut(),
    };
    Arc::into_raw(e) as *mut c_void
}

extern "C" fn eventfd_signal(ctx: *mut c_void) {
    if ctx.is_null() { return; }
    let e = unsafe { &*(ctx as *const Mutex<crate::fs::file::EventFd>) };
    {
        let mut g = e.lock();
        g.count = g.count.saturating_add(1);
        g.writes += 1;
    }
    crate::proc::tell(ctx as u64);
}

extern "C" fn eventfd_put(ctx: *mut c_void) {
    if !ctx.is_null() {
        drop(unsafe { Arc::from_raw(ctx as *const Mutex<crate::fs::file::EventFd>) });
    }
}

// ------------------------------------------------------------ the card

struct Card { pci: Option<crate::drivers::pci::PciDevice>, render: bool, driver: String }
static CARD: Mutex<Option<Card>> = Mutex::new(None);
/// The minor whose file shows its framebuffers on the screen, plus one.
static MASTER: AtomicU32 = AtomicU32::new(0);
static MASTER_TGID: AtomicU32 = AtomicU32::new(0);

/// An open card or render node: a minor number in OpenBSD's DRM.
struct CardFile { minor: c_int, node: Arc<Node>, render: bool, events: u64 }

impl Drop for CardFile {
    fn drop(&mut self) {
        if MASTER.compare_exchange(self.minor as u32 + 1, 0, Ordering::AcqRel, Ordering::Relaxed).is_ok() {
            // the driver shows its console framebuffer again when the last
            // file is closed; the keyboard goes back to the text console
            crate::drivers::console::release_display(MASTER_TGID.load(Ordering::Relaxed));
        }
        bury(Dead::Minor(self.minor));
    }
}

/// ioctls that put a program's picture on the screen
const SETCRTC: u64 = 0xA2;
const PAGE_FLIP: u64 = 0xB0;
const ATOMIC: u64 = 0xBC;

/// ETIME is what Linux's DRM says when a wait ends without its event, and
/// Mesa tests for exactly that; OpenBSD has no such number and says ETIMEDOUT.
fn is_wait(nr: u64) -> bool { matches!(nr, 0xC3 | 0xCA | 0xCF | 0x6C) }

impl DevFile for CardFile {
    fn any(&self) -> Option<&dyn core::any::Any> { Some(self) }
    fn label(&self) -> String { String::from(if self.render { "/dev/dri/renderD128" } else { "/dev/dri/card0" }) }
    fn node(&self) -> Option<Arc<Node>> { Some(self.node.clone()) }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let Some(o) = ops() else { return -19 };
        let mut b = alloc::vec![0u8; buf.len().min(4096)];
        let mut n = 0usize;
        let r = errno((o.read)(self.minor, b.as_mut_ptr(), b.len(), &mut n));
        if n == 0 && r < 0 { return r; }
        match put_bytes(buf.as_mut_ptr() as u64, &b[..n]) { Ok(()) => n as i64, Err(e) => e }
    }
    fn poll(&self) -> u16 { if ops().map_or(false, |o| (o.poll)(self.minor) != 0) { POLLIN } else { 0 } }
    fn stamp(&self) -> Option<u64> { Some(self.events) }
    fn edge(&self) -> u64 { crate::proc::told(self.events) }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        let Some(o) = ops() else { return -19 };
        if req >> 8 & 0xff != 0x64 { return -25; }
        let nr = req & 0xff;
        // the direction bits: Linux writes 1 << 30 for "the kernel reads",
        // OpenBSD 1 << 31, and the other way round
        let cmd = req & 0x3fff_ffff | (req >> 30 & 1) << 31 | (req >> 31 & 1) << 30;
        let r = with_arg(req, arg, |b| {
            let mut none = [0u8; 8];
            errno((o.ioctl)(self.minor, cmd, if b.is_null() { none.as_mut_ptr() } else { b }))
        });
        if matches!(nr, PAGE_FLIP | ATOMIC) { crate::drivers::latency::used(); }
        if r == 0 && matches!(nr, SETCRTC | PAGE_FLIP | ATOMIC) && MASTER.load(Ordering::Relaxed) != self.minor as u32 + 1 {
            let tgid = crate::proc::with_current(|p| p.tgid);
            MASTER.store(self.minor as u32 + 1, Ordering::Release);
            MASTER_TGID.store(tgid, Ordering::Relaxed);
            crate::drivers::console::claim_display_drm(tgid);
        }
        if r == -110 && is_wait(nr) { return -62; }
        r
    }
    fn mmap(&self, off: u64, len: u64, prot: u32, shared: bool) -> Result<Backing, i64> {
        let o = ops().ok_or(-19i64)?;
        object((o.mmap)(self.minor, prot as c_int, off, crate::mm::align_up(len, 4096)), off, len, shared)
    }
}

/// open(2) of /dev/dri/card0 (`render` false) or renderD128 while a driver
/// image drives them.
pub fn open(node: &Arc<Node>, render: bool, flags: u32) -> i64 {
    let Some(o) = ops() else { return -19 };
    release_dead();
    let mut minor: c_int = 0;
    let r = errno((o.open)(if render { 128 } else { 0 }, (flags & (3 | O_NONBLOCK)) as c_int, &mut minor));
    if r < 0 { return r; }
    devfile::install(Arc::new(CardFile { minor, node: node.clone(), render, events: (o.events)(minor) as u64 }), flags)
}

/// Who has the screen (GFX_VT_* in gfx.h).
#[derive(Clone, Copy, PartialEq)]
pub enum Vt { Back = 0, Away = 1, Text = 2 }

/// The text console comes to the screen, or the graphical program gets it
/// back.
pub fn switch(to: Vt) {
    if ops().is_none() || !active() { return; }
    crate::kthread::WORK.queue(move || if let Some(o) = ops() { (o.vt)(to as c_int) });
}

// ------------------------------------------------------------ called by drm.kmod

extern "C" fn register(o: *mut Ops) { OPS.store(o, Ordering::Release); }

/// A driver has attached: /dev/dri/card0 is its card from now on.
extern "C" fn card_up(bus: c_int, dev: c_int, func: c_int, driver: *const c_char, render: c_int) {
    let name = String::from(super::bsd::cstr(driver));
    let pci = crate::drivers::pci::DEVICES.lock().iter().find(|d| (d.bus as c_int, d.dev as c_int, d.func as c_int) == (bus, dev, func)).copied();
    crate::drivers::drm::retire();
    let parent = match pci { Some(d) => Parent::Pci(d), None => Parent::Platform("simple-framebuffer.0") };
    let _ = vfs::mkdir_p("/dev/dri", 0o755, 0, 0);
    let _ = vfs::unlink("/dev/dri/card0", false);
    let _ = vfs::create("/dev/dri/card0", Kind::Dev(Device::Card(0)), 0o660, 0, 27);
    if render != 0 {
        let _ = vfs::unlink("/dev/dri/renderD128", false);
        let _ = vfs::create("/dev/dri/renderD128", Kind::Dev(Device::Card(128)), 0o666, 0, 27);
    }
    gfxsysfs::add_card(&parent, 0, if render != 0 { Some(128) } else { None });
    if let Some(d) = pci { crate::drivers::gpu::bind(crate::drivers::gpu::static_name(&name), &d); }
    *CARD.lock() = Some(Card { pci, render: render != 0, driver: name });
}

/// The driver failed after it had attached: its card goes, programs get the
/// simple one on the firmware framebuffer (drivers/drm.rs) again. Nothing
/// calls the image any more: whatever it had locked stays locked.
pub fn card_down() {
    let Some(c) = CARD.lock().take() else { return };
    OPS.store(core::ptr::null_mut(), Ordering::Release);
    let parent = match c.pci { Some(d) => Parent::Pci(d), None => Parent::Platform("simple-framebuffer.0") };
    gfxsysfs::remove_card(&parent, 0, if c.render { Some(128) } else { None });
    let _ = vfs::unlink("/dev/dri/renderD128", false);
    let mode = vfs::lookup("/dev/dri/card0", true).map_or(0o660, |n| n.inner.lock().mode & 0o777);
    let _ = vfs::unlink("/dev/dri/card0", false);
    let _ = vfs::create("/dev/dri/card0", Kind::Dev(Device::Dri), mode, 0, 27);
    crate::drivers::drm::register_sysfs();
}

#[repr(C)]
struct CConnector { name: *const c_char, connected: c_int, enabled: c_int, edid: *const u8, edid_len: usize, modes: *const c_char }

/// The outputs, after attach and after a monitor was plugged in or out.
/// `modes`: names separated by newlines.
extern "C" fn connectors(list: *const CConnector, n: usize) {
    let parent = match &*CARD.lock() { Some(Card { pci: Some(d), .. }) => Parent::Pci(*d), Some(_) => Parent::Platform("simple-framebuffer.0"), None => return };
    let list = unsafe { core::slice::from_raw_parts(list, n) };
    let modes: Vec<Vec<String>> = list.iter().map(|c| super::bsd::cstr(c.modes).lines().map(String::from).collect()).collect();
    let all: Vec<gfxsysfs::Connector> = list.iter().zip(&modes).map(|(c, m)| gfxsysfs::Connector {
        name: super::bsd::cstr(c.name), connected: c.connected != 0, enabled: c.enabled != 0,
        edid: if c.edid.is_null() { &[] } else { unsafe { core::slice::from_raw_parts(c.edid, c.edid_len) } }, modes: m,
    }).collect();
    if gfxsysfs::set_connectors(&parent, 0, &all) { crate::net::uevent("change", &format!("{}/drm/card0", parent.dir()), "drm", "HOTPLUG=1\nMAJOR=226\nMINOR=0\nDEVNAME=dri/card0\nDEVTYPE=drm_minor"); }
    crate::proc::event();
}

/// The driver's own framebuffer replaces the firmware's: the text console
/// and /dev/fb0 move there. `va` is a kernel mapping that stays.
extern "C" fn framebuffer(va: u64, width: c_int, height: c_int, stride: c_int, depth: c_int) {
    if va == 0 || depth != 32 { return; }
    crate::drivers::console::adopt(va, width as usize, height as usize, stride as usize);
}

/// ACPI table number `n` as mapped memory, or null after the last.
extern "C" fn acpi_table(n: c_int) -> *const u8 { crate::drivers::acpi::table(n as usize).map_or(core::ptr::null(), |t| t as *const u8) }

/// Bytes of the framebuffer the firmware left: amdgpu keeps them out of what
/// it gives to programs until it has a picture of its own.
extern "C" fn efifb_stolen() -> usize { crate::drivers::fbdev::info().map_or(0, |f| f.pitch as usize * f.height as usize) }

pub fn export_symbols() {
    for (n, a) in [
        ("freetnu_gfx_register", register as *const () as usize), ("freetnu_gfx_card_up", card_up as *const () as usize), ("freetnu_gfx_connectors", connectors as *const () as usize),
        ("freetnu_gfx_framebuffer", framebuffer as *const () as usize), ("freetnu_gfx_user_enter", user_enter as *const () as usize), ("freetnu_gfx_user_revoke", user_revoke as *const () as usize),
        ("efifb_stolen", efifb_stolen as *const () as usize), ("freetnu_option_or", super::bsd::freetnu_option_or as *const () as usize), ("freetnu_option_num", super::bsd::freetnu_option_num as *const () as usize), ("freetnu_irq_asked", crate::drivers::irq::freetnu_irq_asked as *const () as usize),
        ("freetnu_gfx_space_get", space_get as *const () as usize), ("freetnu_gfx_space_put", space_put as *const () as usize), ("freetnu_gfx_space_write", space_write as *const () as usize), ("freetnu_gfx_in_program", in_program as *const () as usize),
        ("freetnu_gfx_user_map", user_map as *const () as usize), ("freetnu_gfx_page_free", page_free as *const () as usize), ("freetnu_gfx_memory", memory as *const () as usize),
        ("freetnu_gfx_page_fill", set_page_fill as *const () as usize), ("freetnu_gfx_fpu_enter", fpu_enter as *const () as usize), ("freetnu_gfx_fpu_exit", fpu_exit as *const () as usize),
        ("freetnu_gfx_flush_caches", flush_caches as *const () as usize), ("freetnu_gfx_fd_reserve", fd_reserve as *const () as usize), ("freetnu_gfx_fd_set", fd_set as *const () as usize),
        ("freetnu_gfx_fd_unset", fd_unset as *const () as usize), ("freetnu_gfx_fd_get", fd_get as *const () as usize), ("freetnu_gfx_tell", tell as *const () as usize),
        ("freetnu_gfx_eventfd_get", eventfd_get as *const () as usize), ("freetnu_gfx_eventfd_signal", eventfd_signal as *const () as usize), ("freetnu_gfx_eventfd_put", eventfd_put as *const () as usize),
        ("freetnu_gfx_acpi_table", acpi_table as *const () as usize), ("freetnu_gfx_program", program as *const () as usize), ("freetnu_gfx_breathe", breathe_c as *const () as usize), ("freetnu_gfx_charge", charge_c as *const () as usize),
        ("freetnu_gfx_capable", capable as *const () as usize),
    ] { export(n, a as u64); }
}

/// For /proc/driver/gpu.
pub fn report() -> String {
    let (blocks, used) = contig::stats();
    match &*CARD.lock() {
        Some(c) => alloc::format!("drm: {} on card0{}, {} pages in programs, {} MiB of contiguous blocks ({} pages in use)\n", c.driver, if c.render { " and renderD128" } else { "" }, devmap::frames(), blocks * 2, used),
        None => String::new(),
    }
}
