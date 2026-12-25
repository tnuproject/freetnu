//! NVIDIA's GPUs, driven by NVIDIA's own open kernel modules (MIT), which are
//! two driver images: nvidia.kmod (the resource manager) and
//! nvidia-modeset.kmod (displays). See kmod.rs and docs/design/graphics.md,
//! section 10; the C side is kernel/compat/nvidia/freetnu.
//!
//! The images register what they can do with a file (`Ops`), and this file
//! makes the device nodes that NVIDIA's libraries open: /dev/nvidiactl,
//! /dev/nvidia0 and on, /dev/nvidia-modeset. They also find here what only
//! the Rust kernel can do: pages of programs, descriptors, mappings.
//!
//! As with the DRM drivers, the last reference to a file or a mapping can go
//! away under a lock, while closing sleeps: a drop puts the object on a list
//! that is worked through where sleeping is allowed.
use crate::fs::devfile::{self, DevFile};
use crate::fs::vfs::{self, Device, Kind, Node};
use crate::kmod::export;
use crate::mm::devmap::{self, Cache, DevPager, Fault};
use crate::mm::paging::{AddressSpace, Backing, Vma};
use crate::mm::{align_up, pmm};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};
use core::sync::atomic::{AtomicBool, AtomicPtr, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

/// `struct nv_file_ops` (compat/nvidia/freetnu/kern.h). Results: 0 or a
/// negative Linux error number.
#[repr(C)]
pub struct Ops {
    open: extern "C" fn(c_int, c_int, *mut *mut c_void) -> c_int,
    close: extern "C" fn(*mut c_void),
    ioctl: extern "C" fn(*mut c_void, u32, u64) -> c_int,
    poll: extern "C" fn(*mut c_void) -> c_int,
    map: extern "C" fn(*mut c_void, u64, u64, c_int, *mut c_void, *mut CMap) -> c_int,
    unmap: extern "C" fn(*mut c_void),
}
#[repr(C)]
struct CMap { object: *mut c_void, cache: c_int, write: c_int }

/// [0]: /dev/nvidiactl and the GPUs, [1]: /dev/nvidia-modeset
static OPS: [AtomicPtr<Ops>; 2] = [AtomicPtr::new(core::ptr::null_mut()), AtomicPtr::new(core::ptr::null_mut())];
const MODESET: u8 = 254;
const CONTROL: u8 = 255;
fn ops(minor: u8) -> Option<&'static Ops> { unsafe { OPS[(minor == MODESET) as usize].load(Ordering::Acquire).as_ref() } }

struct Gpu { minor: u8, addr: String, name: String, failed: Option<String> }
static GPUS: Mutex<Vec<Gpu>> = Mutex::new(Vec::new());
static EVENTS: AtomicU64 = AtomicU64::new(1);

// ------------------------------------------------------------ releasing

enum Dead { File(u8, usize), Memory(u8, usize) }
static DEAD: Mutex<Vec<Dead>> = Mutex::new(Vec::new());
static QUEUED: AtomicBool = AtomicBool::new(false);

fn bury(d: Dead) {
    DEAD.lock().push(d);
    if !QUEUED.swap(true, Ordering::AcqRel) {
        crate::kthread::WORK.queue(|| { QUEUED.store(false, Ordering::Release); release_dead(); });
    }
}

/// Close what programs no longer use. Sleeps: call it with no lock held.
pub fn release_dead() {
    if !crate::kthread::can_sleep() { return; }
    loop {
        let list = core::mem::take(&mut *DEAD.lock());
        if list.is_empty() { return; }
        for d in list {
            match d {
                Dead::File(m, f) => if let Some(o) = ops(m) { (o.close)(f as *mut c_void) },
                Dead::Memory(m, p) => if let Some(o) = ops(m) { (o.unmap)(p as *mut c_void) },
            }
        }
    }
}

// ------------------------------------------------------------ files and mappings

struct NvFile { minor: u8, file: usize, node: Arc<Node> }
impl Drop for NvFile { fn drop(&mut self) { bury(Dead::File(self.minor, self.file)); } }

/// What a program mapped: runs of physical memory, entered on first touch.
struct Mapping { minor: u8, object: usize, runs: Vec<(u64, u64)>, cache: Cache, write: bool }
impl Drop for Mapping { fn drop(&mut self) { if self.object != 0 { bury(Dead::Memory(self.minor, self.object)); } } }

impl Mapping {
    fn frame(&self, mut off: u64) -> Option<u64> {
        // (one run for registers and video memory, one per page otherwise)
        if self.runs.len() > 1 && self.runs[0].1 == 4096 && self.runs[self.runs.len() - 1].1 == 4096 {
            return self.runs.get((off / 4096) as usize).map(|r| r.0);
        }
        for &(pa, len) in &self.runs { if off < len { return Some(pa + (off & !0xfff)); } off -= len; }
        None
    }
}

impl DevPager for Mapping {
    fn fault(&self, sp: &AddressSpace, m: &Vma, addr: u64, write: bool) -> Fault {
        let Backing::Dev { offset, .. } = &m.backing else { return Fault::Bus };
        if write && !self.write { return Fault::Bus; }
        let prot = if self.write { m.prot } else { m.prot & !2 };
        // a program that touches one page of a buffer touches the next ones
        let first = addr & !0xfff;
        for i in 0..16 {
            let va = first + i * 4096;
            if va >= m.end { break; }
            let Some(pa) = self.frame(offset + (va - m.start)) else { if i == 0 { return Fault::Bus } else { break } };
            if i > 0 && devmap::extract(sp, va).is_some() { continue; }
            if !devmap::enter(sp, va, pa, prot, self.cache) { if i == 0 { return Fault::Oom } else { break } }
        }
        Fault::Done
    }
}

impl DevFile for NvFile {
    fn label(&self) -> String { path(self.minor) }
    fn node(&self) -> Option<Arc<Node>> { Some(self.node.clone()) }
    fn nv_file(&self) -> Option<(u8, usize)> { Some((self.minor, self.file)) }
    fn poll(&self) -> u16 { ops(self.minor).map_or(8, |o| (o.poll)(self.file as *mut c_void) as u16) }
    fn edge(&self) -> u64 { EVENTS.load(Ordering::Relaxed) }
    fn stamp(&self) -> Option<u64> { Some(crate::proc::thing::ALL) }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        let Some(o) = ops(self.minor) else { return -19 };
        (o.ioctl)(self.file as *mut c_void, req as u32, arg) as i64
    }
    fn mmap(&self, off: u64, len: u64, prot: u32, shared: bool) -> Result<Backing, i64> {
        let o = ops(self.minor).ok_or(-19i64)?;
        if !shared { return Err(-22); }
        let len = align_up(len, 4096);
        let mut runs: Vec<(u64, u64)> = Vec::new();
        let mut c = CMap { object: core::ptr::null_mut(), cache: 2, write: 0 };
        let r = (o.map)(self.file as *mut c_void, off, len, prot as c_int, &mut runs as *mut _ as *mut c_void, &mut c);
        if r < 0 { return Err(r as i64); }
        // (built first: dropping it gives the reference to the memory back)
        let m = Mapping { minor: self.minor, object: c.object as usize, runs, cache: match c.cache { 0 => Cache::Wb, 1 => Cache::Wc, _ => Cache::Uc }, write: c.write != 0 };
        if m.runs.iter().map(|r| r.1).sum::<u64>() < len || m.runs.iter().any(|r| (r.0 | r.1) & 0xfff != 0) { return Err(-22); }
        if prot & 2 != 0 && !m.write { return Err(-13); }
        Ok(Backing::Dev { obj: Arc::new(m), offset: 0 })
    }
}

fn path(minor: u8) -> String {
    match minor { CONTROL => String::from("/dev/nvidiactl"), MODESET => String::from("/dev/nvidia-modeset"), n => format!("/dev/nvidia{}", n) }
}

/// open(2) of one of the nodes.
pub fn open(node: &Arc<Node>, minor: u8, flags: u32) -> i64 {
    let Some(o) = ops(minor) else { return -6 };
    release_dead();
    let mut file: *mut c_void = core::ptr::null_mut();
    let r = (o.open)(minor as c_int, flags as c_int, &mut file);
    if r < 0 { return r as i64; }
    devfile::install(Arc::new(NvFile { minor, file: file as usize, node: node.clone() }), flags)
}

// ------------------------------------------------------------ called by the images

fn add_node(minor: u8) {
    // everybody may use a GPU, as with NVIDIA's own setup: what a program
    // can reach through it is the resource manager's business
    let _ = vfs::unlink(&path(minor), false);
    let _ = vfs::create(&path(minor), Kind::Dev(Device::Nvidia(minor)), 0o666, 0, 0);
}

extern "C" fn register(kind: c_int, o: *mut Ops) {
    OPS[(kind == 1) as usize].store(o, Ordering::Release);
    add_node(if kind == 1 { MODESET } else { CONTROL });
    if kind == 1 { return; }
    let _ = vfs::mkdir_p("/proc/driver/nvidia", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/driver/nvidia/version", format!("NVRM version: NVIDIA UNIX Open Kernel Module for x86_64  {}  Release Build  (FreeTNU)\nGCC version:  clang\n", VERSION).as_bytes(), 0o444);
    if vfs::lookup("/proc/devices", true).is_err() { let _ = vfs::write_file("/proc/devices", b"Character devices:\n195 nvidia\n195 nvidiactl\n195 nvidia-modeset\n226 drm\n\nBlock devices:\n", 0o444); }
}
/// The release of the sources in kernel/compat/nvidia (version.mk), which
/// NVIDIA's libraries must have too.
pub const VERSION: &str = env!("NVIDIA_VERSION");

extern "C" fn device(minor: c_int, bus: c_int, dev: c_int, func: c_int, name: *const c_char) {
    let (minor, name) = (minor as u8, String::from(super::bsd::cstr(name)));
    let addr = format!("0000:{:02x}:{:02x}.{}", bus, dev, func);
    add_node(minor);
    let dir = format!("/proc/driver/nvidia/gpus/{}", addr);
    let _ = vfs::mkdir_p(&dir, 0o555, 0, 0);
    let _ = vfs::write_file(&format!("{}/information", dir), format!("Model: \t\t {}\nBus Type: \t PCIe\nBus Location: \t {}\nDevice Minor: \t {}\nGPU Firmware: \t {}\n", name, addr, minor, VERSION).as_bytes(), 0o444);
    let pci = crate::drivers::pci::DEVICES.lock().iter().find(|d| (d.bus as c_int, d.dev as c_int, d.func as c_int) == (bus, dev, func)).copied();
    if let Some(d) = pci { crate::drivers::gpu::bind("nvidia", &d); }
    GPUS.lock().push(Gpu { minor, addr, name, failed: None });
}

/// A program opened the GPU and it did not start (or did again).
extern "C" fn failed(minor: c_int, why: *const c_char) {
    let why = if why.is_null() { None } else { Some(String::from(super::bsd::cstr(why).trim_end())) };
    let mut g = GPUS.lock();
    let Some(g) = g.iter_mut().find(|g| g.minor as c_int == minor) else { return };
    let p = format!("/proc/driver/nvidia/gpus/{}/failure", g.addr);
    match &why { Some(w) => { let _ = vfs::write_file(&p, format!("{}\n", w).as_bytes(), 0o444); } None => if g.failed.is_some() { let _ = vfs::unlink(&p, false); } }
    g.failed = why;
}

extern "C" fn params(text: *const c_char) {
    let _ = vfs::mkdir_p("/proc/driver/nvidia", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/driver/nvidia/params", super::bsd::cstr(text).as_bytes(), 0o444);
}

extern "C" fn range(runs: *mut c_void, pa: u64, size: u64) { unsafe { (*(runs as *mut Vec<(u64, u64)>)).push((pa, size)); } }

/// The driver's file behind a descriptor of the caller; `hold` keeps it open
/// until `file_put`.
extern "C" fn file_get(fd: c_int, minor: *mut c_int, hold: *mut *mut c_void) -> *mut c_void {
    let Some(d) = devfile::get(fd as u64) else { return core::ptr::null_mut() };
    let Some((m, f)) = d.nv_file() else { return core::ptr::null_mut() };
    unsafe { *minor = m as c_int; *hold = Box::into_raw(Box::new(d)) as *mut c_void; }
    f as *mut c_void
}
extern "C" fn file_put(hold: *mut c_void) { if !hold.is_null() { drop(unsafe { Box::from_raw(hold as *mut Arc<dyn DevFile>) }); } }

/// What the driver does when the machine goes to sleep (0) and wakes up (1).
static POWER: AtomicUsize = AtomicUsize::new(0);
extern "C" fn on_power(f: extern "C" fn(c_int) -> c_int) { POWER.store(f as usize, Ordering::Release); }
/// GPUs that a program uses put their state away (their memory is lost, as
/// with NVIDIA's own setup), all of them go to sleep; and back.
pub fn power(on: bool) {
    let f = POWER.load(Ordering::Acquire);
    if f == 0 { return; }
    let f: extern "C" fn(c_int) -> c_int = unsafe { core::mem::transmute(f) };
    if f(on as c_int) != 0 { crate::klog!("PM: a GPU of NVIDIA's driver {}", if on { "does not come back" } else { "stays awake" }); }
}

extern "C" fn event() { EVENTS.fetch_add(1, Ordering::Relaxed); crate::proc::event(); }

/// A page of the calling program, which stays in memory until it is unpinned
/// whatever the program does with the address.
extern "C" fn user_page(va: u64, write: c_int, pa: *mut u64) -> c_int {
    let Some(sp) = crate::proc::current_space() else { return 0 };
    if !crate::mm::paging::user_range(va, 4096) || devmap::extract(&sp, va).is_some() { return 0; }
    // (not a page of a device: those are not memory with a count of users)
    if sp.find_vma(va).map_or(true, |m| matches!(m.backing, Backing::Dev { .. } | Backing::Phys { .. })) { return 0; }
    let Some(f) = sp.user_page(va, write != 0) else { return 0 };
    pmm::share(f & !0xfff);
    unsafe { *pa = f & !0xfff; }
    1
}
extern "C" fn user_unpin(pa: u64) { pmm::free(pa); }

extern "C" fn user_device_page(va: u64) -> u64 {
    let Some(sp) = crate::proc::current_space() else { return 0 };
    if !crate::mm::paging::user_range(va, 4096) { return 0; }
    if let Some(p) = devmap::extract(&sp, va) { return p; }
    sp.fault(va, false);
    devmap::extract(&sp, va).unwrap_or(0)
}

extern "C" fn console(pa: *mut u64, w: *mut u32, h: *mut u32, depth: *mut u32, pitch: *mut u32) -> c_int {
    let Some(i) = crate::drivers::fbdev::info() else { return 0 };
    unsafe { *pa = i.phys; *w = i.width as u32; *h = i.height as u32; *depth = i.bpp as u32; *pitch = i.pitch as u32; }
    1
}
extern "C" fn euid() -> u32 { crate::proc::with_current(|p| p.uid) }
extern "C" fn capable(cap: c_int) -> c_int { crate::proc::cred::capable(cap as u32) as c_int }
extern "C" fn exiting() -> c_int { crate::proc::with_current(|p| if p.space.is_none() { 2 } else { 0 }) }
extern "C" fn ncpu() -> c_int { crate::arch::smp::count() as c_int }
extern "C" fn memory(total: *mut u64, free: *mut u64) { let (t, f) = pmm::stats(); unsafe { *total = t * 4096; *free = f * 4096; } }
extern "C" fn flush_caches() { crate::arch::smp::flush_caches(); }

pub fn export_symbols() {
    for (n, a) in [
        ("freetnu_nv_register", register as *const () as usize), ("freetnu_nv_device", device as *const () as usize), ("freetnu_nv_failed", failed as *const () as usize), ("freetnu_nv_range", range as *const () as usize),
        ("freetnu_nv_file_get", file_get as *const () as usize), ("freetnu_nv_file_put", file_put as *const () as usize), ("freetnu_nv_event", event as *const () as usize),
        ("freetnu_nv_user_page", user_page as *const () as usize), ("freetnu_nv_user_unpin", user_unpin as *const () as usize), ("freetnu_nv_user_device_page", user_device_page as *const () as usize),
        ("freetnu_nv_console", console as *const () as usize), ("freetnu_nv_euid", euid as *const () as usize), ("freetnu_nv_capable", capable as *const () as usize),
        ("freetnu_nv_exiting", exiting as *const () as usize), ("freetnu_nv_ncpu", ncpu as *const () as usize), ("freetnu_nv_memory", memory as *const () as usize),
        ("freetnu_nv_flush_caches", flush_caches as *const () as usize), ("freetnu_nv_params", params as *const () as usize), ("freetnu_nv_on_power", on_power as *const () as usize),
        // (the C code in the kernel does not call these, so they are not in its symbol table)
        ("freetnu_cpu", super::bsd::freetnu_cpu as *const () as usize), ("freetnu_in_interrupt", super::bsd::freetnu_in_interrupt as *const () as usize),
    ] { export(n, a as u64); }
}

/// For /proc/driver/gpu.
pub fn report() -> String {
    GPUS.lock().iter().map(|g| {
        let mut s = format!("nvidia: {} is /dev/nvidia{} ({}), driver {}\n", g.addr, g.minor, g.name, VERSION);
        // (the line that names the failure's code comes last)
        if let Some(l) = g.failed.as_ref().and_then(|f| f.lines().rev().find(|l| !l.starts_with("state:"))) { s.push_str(&format!("nvidia: {} did not start: {}\n", g.addr, l)); }
        s
    }).collect()
}
