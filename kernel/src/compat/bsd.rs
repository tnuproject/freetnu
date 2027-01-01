//! What the OpenBSD code in kernel/compat/bsd stands on.
//!
//! The C side (compat/bsd/freetnu/*.c) implements OpenBSD's kernel
//! interfaces; this file gives it the few things only the Rust kernel can
//! do: memory, sleeping and waking, threads, time, PCI configuration space,
//! interrupts. Every function here is `extern "C"`, starts with `freetnu_`
//! and is declared in compat/bsd/freetnu/include/freetnu.h.
//!
//! Locking: all C code runs with the big kernel lock held, as all kernel code
//! does, and with interrupts off. A sleep (freetnu_ksleep) releases the lock;
//! nothing else does. See compat/bsd/README.md.
use crate::drivers::{irq, pci};
use crate::kthread;
use crate::mm::{self, paging, pmm};
use alloc::alloc::{alloc_zeroed, dealloc, Layout};
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_void};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

// ------------------------------------------------------------ per task

/// A task's `struct proc` on the C side (see `freetnu_curproc_alloc`).
pub struct Task { ptr: usize, size: usize }

impl Task {
    pub const fn none() -> Task { Task { ptr: 0, size: 0 } }
    pub fn ptr(&self) -> u64 { self.ptr as u64 }
}
impl Drop for Task {
    fn drop(&mut self) {
        // the C side keeps no pointer to it: it only ever reaches it as
        // "the current task", and this task will not run again
        if self.ptr != 0 { unsafe { dealloc(self.ptr as *mut u8, Layout::from_size_align_unchecked(self.size, 64)); } }
    }
}

/// `size` zeroed bytes that live as long as the current task, remembered as
/// its `struct proc` (curproc reads the pointer from the per-CPU block).
/// Null in the idle context, which has no task.
#[no_mangle]
pub extern "C" fn freetnu_curproc_alloc(size: usize) -> *mut u8 {
    let c = crate::arch::smp::this();
    if c.current.load(Ordering::Relaxed) == 0 { return core::ptr::null_mut(); }
    crate::proc::with_current(|p| {
        if p.bsd.ptr == 0 {
            let m = unsafe { alloc_zeroed(Layout::from_size_align(size, 64).unwrap()) };
            if m.is_null() { panic!("out of memory for a task's BSD state"); }
            p.bsd = Task { ptr: m as usize, size };
        }
        c.bsd_curproc = p.bsd.ptr as u64;
        crate::arch::cpu::set_curproc(c.bsd_curproc);
        p.bsd.ptr as *mut u8
    })
}

#[no_mangle]
pub extern "C" fn freetnu_curpid() -> u32 { crate::proc::current_pid() }

/// The name of the current task into `buf` (NUL terminated).
#[no_mangle]
pub extern "C" fn freetnu_curname(buf: *mut u8, len: usize) {
    if len == 0 { return; }
    let out = unsafe { core::slice::from_raw_parts_mut(buf, len) };
    out[0] = 0;
    if crate::proc::current_pid() == 0 { return; }
    crate::proc::with_current(|p| {
        let n = p.name.as_bytes();
        let k = n.len().min(len - 1);
        out[..k].copy_from_slice(&n[..k]);
        out[k] = 0;
    });
}

// ------------------------------------------------------------ CPUs

#[no_mangle]
pub extern "C" fn freetnu_cpu() -> c_int { crate::arch::smp::this().id as c_int }

// ------------------------------------------------------------ messages

pub fn cstr<'a>(s: *const c_char) -> &'a str {
    if s.is_null() { return "(null)"; }
    unsafe {
        let mut n = 0;
        while *s.add(n) != 0 { n += 1; }
        core::str::from_utf8(core::slice::from_raw_parts(s as *const u8, n)).unwrap_or("(not UTF-8)")
    }
}

/// One line for the kernel log (the C side collects characters up to the
/// newline).
#[no_mangle]
pub extern "C" fn freetnu_log(s: *const u8, len: usize) {
    let b = unsafe { core::slice::from_raw_parts(s, len) };
    crate::klog!("{}", String::from_utf8_lossy(b).trim_end());
}

/// panic(9) and failed assertions end here, with the message OpenBSD's
/// panic() formatted.
#[no_mangle]
pub extern "C" fn freetnu_panic(msg: *const c_char) -> ! {
    if crate::kmod::give_up(cstr(msg), 0) { crate::kmod::abandon(); }
    crate::guard::rescue(|| alloc::string::String::from(cstr(msg)), crate::arch::cpu::frame_pointer());
    panic!("{}", cstr(msg));
}

/// A function's stack canary was overwritten (the compiler calls this in C
/// code built for OpenBSD's ABI; the guard value itself is the Rust
/// kernel's, see linker.ld).
#[no_mangle]
pub extern "C" fn __stack_smash_handler(func: *const c_char) -> ! {
    panic!("stack smashing detected in {}: a kernel stack canary was overwritten", cstr(func));
}

// ------------------------------------------------------------ memory

/// Kernel heap. Null when there is none left.
#[no_mangle]
pub extern "C" fn freetnu_alloc(size: usize, align: usize) -> *mut u8 {
    match Layout::from_size_align(size.max(1), align.max(16)) {
        Ok(l) => unsafe { alloc::alloc::alloc(l) },
        Err(_) => core::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn freetnu_free(p: *mut u8, size: usize, align: usize) {
    if p.is_null() { return; }
    unsafe { dealloc(p, Layout::from_size_align_unchecked(size.max(1), align.max(16))); }
}

/// Physically contiguous memory below 4 GiB, for devices that can only
/// address 32 bits and for everything they may be handed (network buffers):
/// `pages` pages aligned to `align` pages, at their direct-map address.
/// Null when there is none left. Not zeroed.
#[no_mangle]
pub extern "C" fn freetnu_low_alloc(pages: usize, align: usize) -> *mut u8 {
    match pmm::low_alloc(pages, align.max(1)) {
        Some(p) => mm::phys_to_virt(p),
        None => core::ptr::null_mut(),
    }
}

#[no_mangle]
pub extern "C" fn freetnu_low_free(va: *mut u8, pages: usize) {
    pmm::low_free(va as u64 - mm::hhdm(), pages);
}

/// (pages in the low arena, pages in use)
#[no_mangle]
pub extern "C" fn freetnu_low_stats(total: *mut usize, used: *mut usize) {
    let (t, u) = pmm::low_stats();
    unsafe { *total = t; *used = u; }
}

/// The physical address behind a kernel address (0: not mapped). The heap,
/// the low arena and device memory are in the direct map, where it is a
/// subtraction; anything else (the kernel image) is looked up.
#[no_mangle]
pub extern "C" fn freetnu_vtophys(va: *const u8) -> u64 {
    let v = va as u64;
    let h = mm::hhdm();
    if v >= h && v - h < DIRECT_MAP_SIZE { return v - h; }
    paging::translate(paging::kernel_pml4(), v).unwrap_or(0)
}
/// Limine's direct map is below the kernel image and the vmap window; this
/// much of it can hold RAM or devices (52 address bits are not all used).
const DIRECT_MAP_SIZE: u64 = 1 << 44;

#[no_mangle]
pub extern "C" fn freetnu_phystov(pa: u64) -> *mut u8 { mm::phys_to_virt(pa) }

/// Map device memory; returns its address. `wc`: write-combining (frame
/// buffers), otherwise uncached.
#[no_mangle]
pub extern "C" fn freetnu_map_device(pa: u64, size: u64, wc: c_int) -> *mut u8 {
    if wc != 0 { return paging::map_wc(pa, size) as *mut u8; }
    paging::map_phys(pa, size, true);
    mm::phys_to_virt(pa)
}

/// Map a contiguous physical range into KVA using large pages where aligned.
#[no_mangle]
pub extern "C" fn freetnu_kva_map_range(va: u64, pa: u64, pages: usize, write: c_int, c: c_int) -> c_int {
    let cache = match c { 1 => mm::devmap::Cache::Wc, 2 => mm::devmap::Cache::Uc, _ => mm::devmap::Cache::Wb };
    mm::kva::map_range(va, pa, pages as u64, write != 0, cache) as c_int
}

/// Copy between the kernel and the current process. 0 or EFAULT (14).
#[no_mangle]
pub extern "C" fn freetnu_copyin(uaddr: u64, kaddr: *mut u8, len: usize) -> c_int {
    if len == 0 { return 0; }
    if crate::proc::current_pid() == 0 || !paging::user_range(uaddr, len as u64) { return 14; }
    let Some(sp) = crate::proc::current_space() else { return 14 };
    if sp.read(uaddr, unsafe { core::slice::from_raw_parts_mut(kaddr, len) }) { 0 } else { 14 }
}

#[no_mangle]
pub extern "C" fn freetnu_copyout(kaddr: *const u8, uaddr: u64, len: usize) -> c_int {
    if len == 0 { return 0; }
    if crate::proc::current_pid() == 0 || !paging::user_range(uaddr, len as u64) { return 14; }
    let Some(sp) = crate::proc::current_space() else { return 14 };
    if sp.write(uaddr, unsafe { core::slice::from_raw_parts(kaddr, len) }) { 0 } else { 14 }
}

// ------------------------------------------------------------ time

#[no_mangle]
pub extern "C" fn freetnu_uptime_us() -> u64 { crate::arch::pit::uptime_us() }
/// Wall clock, microseconds since 1970.
#[no_mangle]
pub extern "C" fn freetnu_time_us() -> u64 { crate::time::now_us() }
/// Busy wait.
#[no_mangle]
pub extern "C" fn freetnu_delay(us: u32) { crate::arch::pit::udelay(us as u64); }

#[no_mangle]
pub extern "C" fn freetnu_random(buf: *mut u8, len: usize) {
    crate::fs::file::random_bytes(unsafe { core::slice::from_raw_parts_mut(buf, len) });
}

// ------------------------------------------------------------ sleeping

/// May the caller sleep? (Not in an interrupt handler or timeout, not
/// during boot, not in the idle context.)
#[no_mangle]
pub extern "C" fn freetnu_can_sleep() -> c_int { kthread::can_sleep() as c_int }
#[no_mangle]
pub extern "C" fn freetnu_in_interrupt() -> c_int { kthread::in_interrupt() as c_int }

/// Sleep on `chan` until freetnu_kwakeup(chan), for at most `timeout_ms`
/// (0: no limit); `intr`: a signal ends the sleep. 0 woken, 1 timed out,
/// 2 interrupted. The kernel lock is released while asleep.
#[no_mangle]
pub extern "C" fn freetnu_ksleep(chan: usize, timeout_ms: u64, intr: c_int) -> c_int {
    match kthread::ksleep(chan, timeout_ms, intr != 0) {
        kthread::Wake::Woken => 0,
        kthread::Wake::Timeout => 1,
        kthread::Wake::Interrupted => 2,
    }
}

#[no_mangle]
pub extern "C" fn freetnu_ksleep_seq(chan: usize, seq: *const u64, expected: u64, timeout_ms: u64, intr: c_int) -> c_int {
    match kthread::ksleep_if_eq(chan, seq, expected, timeout_ms, intr != 0) {
        kthread::Wake::Woken => 0,
        kthread::Wake::Timeout => 1,
        kthread::Wake::Interrupted => 2,
    }
}

/// Wake the sleepers on `chan`: all of them, or one if `one`.
#[no_mangle]
pub extern "C" fn freetnu_kwakeup(chan: usize, one: c_int) {
    if one != 0 { kthread::kwakeup_one(chan); } else { kthread::kwakeup(chan); }
}

/// Would a sleep with `intr` be refused, because a signal waits for the
/// current task or it was killed? (SIGPENDING of the BSD and Linux code.)
#[no_mangle]
pub extern "C" fn freetnu_sigpending() -> c_int { kthread::signal_pending() as c_int }

/// C code waits for memory, and holds no lock of ours: the largest program ends.
#[no_mangle]
pub extern "C" fn freetnu_out_of_memory() { crate::fs::diskroot::reclaim(); crate::proc::kill_largest(); }
#[no_mangle]
pub extern "C" fn freetnu_yield() { kthread::yield_now(); }
#[no_mangle]
pub extern "C" fn freetnu_should_yield() -> c_int { kthread::should_yield() as c_int }

struct SendPtr(usize);
unsafe impl Send for SendPtr {}

/// Start a kernel thread running `f(arg)`. During boot the thread starts
/// once the first process exists.
#[no_mangle]
pub extern "C" fn freetnu_kthread_spawn(f: extern "C" fn(*mut c_void), arg: *mut c_void, name: *const c_char) {
    let a = SendPtr(arg as usize);
    kthread::spawn(cstr(name), move || { let a = a; f(a.0 as *mut c_void); });
}

#[no_mangle]
pub extern "C" fn freetnu_kthread_exit() -> ! { kthread::exit() }

// ------------------------------------------------------------ the clock

/// The C side's hardclock(): timeout(9) is driven from it, `hz` times a
/// second, from the timer tick of the boot CPU.
static HARDCLOCK: AtomicUsize = AtomicUsize::new(0);
static HARDCLOCK_NEXT: AtomicU64 = AtomicU64::new(0);
/// OpenBSD's hz on amd64.
pub const HZ: u64 = 100;

#[no_mangle]
pub extern "C" fn freetnu_set_hardclock(f: extern "C" fn()) { HARDCLOCK.store(f as usize, Ordering::Release); }

/// Timer tick, boot CPU, kernel lock held, interrupt context.
pub fn tick() {
    let f = HARDCLOCK.load(Ordering::Acquire);
    if f == 0 { return; }
    let now = crate::arch::pit::uptime_ms();
    if now < HARDCLOCK_NEXT.load(Ordering::Relaxed) { return; }
    HARDCLOCK_NEXT.store(now + 1000 / HZ, Ordering::Relaxed);
    let f: extern "C" fn() = unsafe { core::mem::transmute(f) };
    f();
}

// ------------------------------------------------------------ PCI

#[no_mangle]
pub extern "C" fn freetnu_pci_read(bus: c_int, dev: c_int, func: c_int, reg: c_int) -> u32 {
    pci::read_ext(bus as u8, dev as u8, func as u8, reg as u16)
}
#[no_mangle]
pub extern "C" fn freetnu_pci_write(bus: c_int, dev: c_int, func: c_int, reg: c_int, v: u32) {
    pci::write_ext(bus as u8, dev as u8, func as u8, reg as u16, v)
}

/// How many bytes of configuration registers a device has: 4096 if it is PCI
/// Express and the firmware says where they are.
#[no_mangle]
pub extern "C" fn freetnu_pci_conf_size(bus: c_int, dev: c_int, func: c_int) -> c_int {
    if pci::read_ext(bus as u8, dev as u8, func as u8, 0x100) == !0 { 256 } else { 4096 }
}

/// The next bus number above `after` (-1 to start) that has devices, or -1.
#[no_mangle]
pub extern "C" fn freetnu_pci_next_bus(after: c_int) -> c_int {
    pci::DEVICES.lock().iter().map(|d| d.bus as c_int).filter(|&b| b > after).min().unwrap_or(-1)
}

/// Devices a Rust driver runs, or that are kept away from the C drivers
/// for another reason: (bus, dev, func) -> who has it.
static CLAIMED: Mutex<Vec<((u8, u8, u8), &'static str)>> = Mutex::new(Vec::new());

/// A Rust driver takes a device: the OpenBSD drivers will not be offered it.
pub fn claim(d: &pci::PciDevice, who: &'static str) {
    let mut c = CLAIMED.lock();
    if !c.iter().any(|(k, _)| *k == (d.bus, d.dev, d.func)) { c.push(((d.bus, d.dev, d.func), who)); }
}
pub fn claimed(bus: u8, dev: u8, func: u8) -> Option<&'static str> {
    CLAIMED.lock().iter().find(|(k, _)| *k == (bus, dev, func)).map(|(_, w)| *w)
}
#[no_mangle]
pub extern "C" fn freetnu_pci_claimed(bus: c_int, dev: c_int, func: c_int) -> c_int {
    claimed(bus as u8, dev as u8, func as u8).is_some() as c_int
}

fn device(bus: c_int, dev: c_int, func: c_int) -> Option<pci::PciDevice> {
    pci::DEVICES.lock().iter().find(|d| d.bus as c_int == bus && d.dev as c_int == dev && d.func as c_int == func).copied()
}

// ------------------------------------------------------------ interrupts

/// What a device can do: bit 0 a routed INTx line, bit 1 MSI, bit 2 MSI-X;
/// the number of MSI-X table entries in bits 16 and up.
#[no_mangle]
pub extern "C" fn freetnu_intr_caps(bus: c_int, dev: c_int, func: c_int) -> u32 {
    let Some(d) = device(bus, dev, func) else { return 0 };
    let mut caps = 0;
    if irq::intx_line(&d).is_some() { caps |= 1; }
    if irq::has_msi(&d) && irq::usable() { caps |= 2; }
    let n = irq::msix_count(&d) as u32;
    if n != 0 && irq::usable() { caps |= 4 | n << 16; }
    caps
}

/// Names of established interrupts live for ever (they are few, and the
/// interrupt table keeps `&'static str`).
fn leak_name(name: *const c_char) -> &'static str { alloc::boxed::Box::leak(String::from(cstr(name)).into_boxed_str()) }

/// Hand interrupts of a device to `handler(arg)`. `kind`: 0 INTx, 1 MSI,
/// 2 MSI-X entry `entry`. Returns a handle for freetnu_intr_disestablish
/// (> 0), or 0 when the interrupt cannot be had. The handler runs with the
/// kernel lock held and must not sleep; it returns non-zero when the
/// interrupt was its device's (shared INTx lines).
#[no_mangle]
pub extern "C" fn freetnu_intr_establish(bus: c_int, dev: c_int, func: c_int, kind: c_int, entry: c_int,
    handler: extern "C" fn(usize) -> c_int, arg: usize, name: *const c_char) -> u64 {
    let Some(d) = device(bus, dev, func) else { return 0 };
    let name = leak_name(name);
    match kind {
        0 => { let id = irq::establish_intx(&d, name, irq::Handler::C(handler), arg); if id == 0 { 0 } else { 1 << 32 | id as u64 } }
        1 => irq::establish_msi(&d, name, irq::Handler::C(handler), arg).map_or(0, |v| 2 << 32 | v as u64),
        2 => irq::establish_msix(&d, entry as u16, name, irq::Handler::C(handler), arg).map_or(0, |v| 2 << 32 | v as u64),
        _ => 0,
    }
}

#[no_mangle]
pub extern "C" fn freetnu_intr_disestablish(handle: u64) {
    match handle >> 32 {
        1 => irq::disestablish_intx(handle as u32),
        2 => irq::disestablish(handle as u8),
        _ => {}
    }
}

/// The legacy line of a device (for messages), or -1.
#[no_mangle]
pub extern "C" fn freetnu_intr_line(bus: c_int, dev: c_int, func: c_int) -> c_int {
    device(bus, dev, func).and_then(|d| irq::intx_line(&d)).map_or(-1, |l| l as c_int)
}

// ------------------------------------------------------------ firmware

/// loadfirmware(9): the file /lib/firmware/`name`, copied into memory from
/// freetnu_alloc (align 16) that the caller frees. 0, or an errno: ENOENT
/// (2) when there is no such file, EAGAIN (35 on OpenBSD) when the root
/// filesystem cannot be read yet. Sleeps; from a thread only.
#[no_mangle]
pub extern "C" fn freetnu_firmware(name: *const c_char, buf: *mut *mut u8, len: *mut usize) -> c_int {
    if !kthread::can_sleep() { return 35; }
    let d = match crate::drivers::firmware::load(cstr(name)) { Ok(d) => d, Err(-22) => return 22, Err(-27) => return 27, Err(_) => return 2 };
    let m = freetnu_alloc(d.len(), 16);
    if m.is_null() { return 12; }
    // (that of NVIDIA's GPUs has 70 MB: a little at a time)
    for (i, c) in d.chunks(4 << 20).enumerate() { kthread::yield_now(); unsafe { core::ptr::copy_nonoverlapping(c.as_ptr(), m.add(i * (4 << 20)), c.len()); } }
    unsafe { *buf = m; *len = d.len(); }
    0
}

#[no_mangle]
pub extern "C" fn freetnu_option(name: *const c_char) -> c_int { crate::cmdline_arg(cstr(name)).is_some() as c_int }
/// NAME=off: this driver takes no device, and another may (kern/subr_autoconf.c).
#[no_mangle]
pub extern "C" fn freetnu_option_off(name: *const c_char) -> c_int { (crate::cmdline_arg(cstr(name)) == Some("off")) as c_int }

extern "C" { static mut hw_power: c_int; }
/// Mains or battery, for drivers that choose clocks by it.
pub fn on_mains(yes: bool) { unsafe { hw_power = yes as c_int; } }

/// The number given to an option of the boot command line (`drm.debug=0x1e`),
/// 0 without it.
#[no_mangle]
pub extern "C" fn freetnu_option_num(name: *const c_char) -> u64 { freetnu_option_or(name, 0) as u64 }

/// ... `def` without it, or if it is no number (`i915.enable_psr=-1`).
#[no_mangle]
pub extern "C" fn freetnu_option_or(name: *const c_char, def: i64) -> i64 {
    let Some(v) = crate::cmdline_arg(cstr(name)) else { return def };
    match v.strip_prefix("0x") { Some(h) => u64::from_str_radix(h, 16).map(|n| n as i64), None => v.parse() }.unwrap_or(def)
}


// ------------------------------------------------------------ start

extern "C" {
    /// compat/bsd/freetnu/kern_init.c
    fn freetnu_bsd_init();
    fn freetnu_bsd_start();
    fn freetnu_bsd_activate(act: c_int) -> c_int;
    fn freetnu_level() -> u64;
    fn freetnu_recover(level: u64);
}

static UP: AtomicBool = AtomicBool::new(false);

/// Boot: set the C side up and let its drivers find their devices
/// (OpenBSD's autoconf, in boot context as there: no sleeping). Called once
/// the Rust drivers have taken theirs.
pub fn init() {
    if crate::guard::run("drivers", || unsafe { freetnu_bsd_init() }).is_none() { return; }
    UP.store(true, Ordering::Release);
    // the part that needs threads and the root filesystem (firmware,
    // interfaces up) runs as a thread, which starts with the first process
    kthread::spawn("bsd", || unsafe { freetnu_bsd_start() });
}

/// Where the C code is with its priorities, and back there after a failure (guard.rs).
pub fn level() -> u64 { unsafe { freetnu_level() } }
pub fn recover(level: u64) { unsafe { freetnu_recover(level); } }

/// Tell every driver about suspend and resume (DVACT_*). False: one refuses.
pub fn activate(act: c_int) -> bool { !up() || unsafe { freetnu_bsd_activate(act) } == 0 }

pub fn up() -> bool { UP.load(Ordering::Acquire) }
