//! A driver that fails must not take the computer with it.
//!
//! What a device or the firmware says can surprise a driver: an index that
//! is not there, a pointer to nothing, an assertion of code that was written for
//! other hardware. That used to end in the stop screen, on a computer that only
//! had one odd device. Now such work runs in `run`, which remembers where it was
//! called. When the work panics or faults, `rescue` writes down what happened
//! and goes back there: `run` returns None, and the caller goes on without it.
//! A system call that fails outside of such work ends the program that made it.
//!
//! What the work had locked stays locked and what it had allocated is lost. So
//! `run` belongs around the start of a driver, one device, one interrupt, one
//! thread, not around file systems, memory or the scheduler; and when a lock
//! that everything needs is held, there is nothing to go on with (`stuck`), and
//! the stop screen comes as before. Work may sleep: places to go back to are kept by
//! task (by processor where there is no task: boot, interrupts).
//!
//! `fail=NAME` on the command line panics in the first work whose name starts
//! so, `fault=NAME` reads from nowhere, `deep=NAME` runs out of stack: how tests/qemu/guard tries all of this.
//! `guard=off`: every failure ends in the stop screen, as before.
use crate::arch::smp;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use spin::Mutex;

/// One call of `run`, on the stack of the caller.
#[repr(C)]
struct Frame { regs: [u64; 14], prev: u64, level: u64, depth: u32, irq: u32, name: [u8; 40], len: usize }

struct Slot { pid: AtomicU32, top: AtomicU64 }
const fn slot() -> Slot { Slot { pid: AtomicU32::new(0), top: AtomicU64::new(0) } }
/// The innermost Frame of each task that has one (pid 0: free), and of each
/// processor. Under the kernel lock.
static TASKS: [Slot; 256] = [const { slot() }; 256];
static CPUS: [Slot; smp::MAX_CPUS] = [const { slot() }; smp::MAX_CPUS];
static BUSY: AtomicBool = AtomicBool::new(false);
static OFF: AtomicBool = AtomicBool::new(false);
/// The next failure is meant to stop the computer.
pub fn off() { OFF.store(true, Relaxed); }
static FAILED: AtomicU32 = AtomicU32::new(0);
static TOLD: Mutex<Vec<String>> = Mutex::new(Vec::new());

/// The slot of who runs here, and its pid (0: a processor). A task that has none
/// gets a free one with `new`.
fn mine(new: bool) -> Option<(&'static Slot, u32)> {
    let c = smp::this(); let pid = c.current.load(Relaxed);
    if c.in_irq != 0 || pid == 0 { return CPUS.get(c.id as usize).map(|s| (s, 0)); }
    let at = |p: u32| TASKS.iter().find(|s| s.pid.load(Relaxed) == p);
    at(pid).or_else(|| if new { at(0) } else { None }).map(|s| (s, pid))
}

#[cfg(target_arch = "x86_64")]
core::arch::global_asm!(r#"
.global guard_call
guard_call:
    mov [rdi], rbx
    mov [rdi + 8], rbp
    mov [rdi + 16], r12
    mov [rdi + 24], r13
    mov [rdi + 32], r14
    mov [rdi + 40], r15
    mov [rdi + 48], rsp
    sub rsp, 8
    mov rdi, rdx
    mov r11, rsi
    call __x86_indirect_thunk_r11
    add rsp, 8
    xor eax, eax
    jmp __x86_return_thunk
.global guard_leave
guard_leave:
    mov rbx, [rdi]
    mov rbp, [rdi + 8]
    mov r12, [rdi + 16]
    mov r13, [rdi + 24]
    mov r14, [rdi + 32]
    mov r15, [rdi + 40]
    mov rsp, [rdi + 48]
    cld
    mov eax, 1
    jmp __x86_return_thunk
"#);
#[cfg(target_arch = "aarch64")]
core::arch::global_asm!(r#"
.global guard_call
guard_call:
    stp x19, x20, [x0]
    stp x21, x22, [x0, #16]
    stp x23, x24, [x0, #32]
    stp x25, x26, [x0, #48]
    stp x27, x28, [x0, #64]
    stp x29, x30, [x0, #80]
    mov x9, sp
    str x9, [x0, #96]
    stp x29, x30, [sp, #-16]!
    mov x29, sp
    mov x0, x2
    blr x1
    ldp x29, x30, [sp], #16
    mov x0, #0
    ret
.global guard_leave
guard_leave:
    ldp x19, x20, [x0]
    ldp x21, x22, [x0, #16]
    ldp x23, x24, [x0, #32]
    ldp x25, x26, [x0, #48]
    ldp x27, x28, [x0, #64]
    ldp x29, x30, [x0, #80]
    ldr x9, [x0, #96]
    mov sp, x9
    mov x0, #1
    ret
"#);
extern "C" { fn guard_call(f: *mut Frame, go: usize, arg: usize) -> u64; fn guard_leave(f: *mut Frame) -> !; }

/// Do `f`, called `name`. None: it failed (the log says how).
pub fn run<R>(name: &str, f: impl FnOnce() -> R) -> Option<R> {
    struct Job<F, R>(Option<F>, Option<R>);
    extern "C" fn go<F: FnOnce() -> R, R>(j: *mut Job<F, R>) { unsafe { let f = (*j).0.take().unwrap(); (*j).1 = Some(f()); } }
    fn entry<F: FnOnce() -> R, R>(_: &Job<F, R>) -> usize { go::<F, R> as *const () as usize }
    let f = || { test(name); f() };
    let Some((s, pid)) = mine(true) else { return Some(f()) };
    let c = smp::this();
    let mut fr = Frame { regs: [0; 14], prev: s.top.load(Relaxed), level: crate::compat::bsd::level(), depth: c.bkl_depth, irq: c.in_irq, name: [0; 40], len: name.len().min(40) };
    fr.name[..fr.len].copy_from_slice(&name.as_bytes()[..fr.len]);
    let mut job = Job(Some(f), None);
    let at = &raw mut fr;
    s.pid.store(pid, Relaxed); s.top.store(at as u64, Relaxed);
    let bad = unsafe { guard_call(at, entry(&job), &raw mut job as usize) };
    let prev = unsafe { core::ptr::read_volatile(&raw const (*at).prev) };
    s.top.store(prev, Relaxed);
    if prev == 0 { s.pid.store(0, Relaxed); }
    if bad != 0 { core::mem::forget(job); None } else { job.1.take() }
}

/// The task running here ends without coming back to where it was called.
pub fn forget() { if let Some((s, _)) = mine(false) { s.top.store(0, Relaxed); s.pid.store(0, Relaxed); } }

/// A lock that nothing works without is held by the work that failed.
fn stuck(program: bool) -> Option<&'static str> {
    if crate::mm::locked() { return Some("memory"); }
    if crate::swift::patient(&crate::proc::PROCS).is_none() { return Some("tasks"); }
    if crate::log::locked() { return Some("the log"); }
    if program && (crate::drivers::block::at_work() || crate::fs::diskroot::at_work()) { return Some("a disk"); }
    None
}

/// Something failed that would end in the stop screen. If it was work inside `run`,
/// this does not return. `rbp` is where the call trace begins.
pub fn rescue(what: impl FnOnce() -> String, rbp: u64) {
    let c = smp::this();
    if OFF.load(Relaxed) || crate::cmdline_arg("guard") == Some("off") { return; }
    let f = mine(false).map_or(core::ptr::null_mut(), |s| s.0.top.load(Relaxed) as *mut Frame);
    // (an interrupt that came in the middle of guarded work is not that work)
    let f = if f.is_null() || unsafe { (*f).irq } != c.in_irq { None } else { Some(unsafe { &mut *f }) };
    // a program whose system call failed ends, as on Linux; not the first one, and not
    // in the middle of writing to a disk
    let program = f.is_none() && c.in_irq == 0 && c.current.load(Relaxed) > 1;
    if f.is_none() && !program { return; }
    if let Some(l) = stuck(program) { crate::kprintln!("guard: the lock of {} is held, there is no going on", l); return; }
    // (what is written down here may fail itself)
    if BUSY.swap(true, AcqRel) { return; }
    if crate::drivers::console::locked() { unsafe { crate::drivers::console::force_unlock(); } }
    let task = if program { let (kthread, n) = crate::proc::with_current(|p| (p.kthread, p.name.clone())); if kthread { BUSY.store(false, Release); return; } n } else { String::new() };
    let name = match &f { Some(f) => core::str::from_utf8(&f.name[..f.len]).unwrap_or("?"), None => task.as_str() };
    let trace = crate::trap::trace(rbp, |_| {});
    let line = alloc::format!("{} failed, {}: {}", name, if program { "the program is ended" } else { "going on without it" }, what());
    crate::klog!("\x1b[31mguard: {}\x1b[0m", line);
    crate::klog!("guard: called by {}", trace);
    if let Some(mut t) = TOLD.try_lock() { if t.len() < 32 { t.push(alloc::format!("{} ({})", line, trace.trim())); } }
    FAILED.fetch_add(1, AcqRel);
    BUSY.store(false, Release);
    crate::hardening::clac();
    c.lazy = false;
    let Some(f) = f else {
        while c.bkl_depth > 1 { smp::bkl_exit(); }
        crate::drivers::let_go();
        drop((task, trace, line));
        crate::kmod::abandon();
    };
    c.in_irq = f.irq;
    if f.depth == 0 { while c.bkl_depth > 0 { smp::bkl_exit(); } } else { c.bkl_depth = f.depth; }
    crate::compat::bsd::recover(f.level);
    drop((task, trace, line));
    unsafe { guard_leave(f) }
}

/// The holder of this lock is gone, if it is taken still: a program ended in the middle of a driver.
/// (Whoever works without the kernel lock has it for a moment only.)
pub fn unlock<T>(m: &Mutex<T>) {
    for _ in 0..10_000 { if !m.is_locked() { return; } crate::arch::pit::udelay(1); }
    unsafe { m.force_unlock(); }
}

/// Something for the same list: what the last start ended with (laststop.rs).
pub fn tell(l: String) { if let Some(mut t) = TOLD.try_lock() { t.push(l); } }
/// The work that is being done here, for the stop screen.
pub fn work() -> Option<String> {
    let f = mine(false).map(|s| s.0.top.load(Relaxed) as *const Frame).filter(|f| !f.is_null())?;
    let f = unsafe { &*f };
    Some(core::str::from_utf8(&f.name[..f.len.min(40)]).unwrap_or("?").into())
}
/// How often it has happened.
pub fn failures() -> u32 { FAILED.load(Acquire) }
/// /proc/driver/failed
pub fn report() -> String { let mut s = String::new(); for l in TOLD.lock().iter() { s.push_str(l); s.push('\n'); } s }

/// Part of the timer tick: `f`, until it has failed three times. `free` lets go of
/// what it had locked.
pub fn part(name: &'static str, off: &AtomicU32, f: fn(), free: fn()) {
    if off.load(Relaxed) >= 3 { return; }
    if run(name, f).is_none() { free(); if off.fetch_add(1, Relaxed) == 2 { crate::klog!("guard: {} is not called any more", name); } }
}

/// (also called in the requests of programs to drivers, with their locks taken)
#[inline(never)]
pub fn test(name: &str) {
    static DONE: AtomicBool = AtomicBool::new(false);
    static WANT: spin::Once<[Option<&'static str>; 3]> = spin::Once::new();
    // (before the command line is known nothing is tested)
    if DONE.load(Relaxed) || crate::cmdline().is_empty() { return; }
    let [fail, fault, deep] = *WANT.call_once(|| ["fail", "fault", "deep"].map(crate::cmdline_arg));
    if fail.is_none() && fault.is_none() && deep.is_none() { DONE.store(true, Relaxed); return; }
    // (a name on the command line has no spaces)
    let is = |w: Option<&str>| w.is_some_and(|w| !w.is_empty() && name.replace(' ', "-").starts_with(w));
    if is(fail) { DONE.store(true, Relaxed); panic!("fail={}", name); }
    if is(deep) {
        #[inline(never)]
        fn down(n: u64) -> u64 { let a = core::hint::black_box([n; 60]); if n == 0 { 0 } else { down(n - 1) + a[n as usize % 60] } }
        DONE.store(true, Relaxed); core::hint::black_box(down(1 << 20));
    }
    if is(fault) { DONE.store(true, Relaxed); let p = core::hint::black_box(0x10usize); unsafe { core::ptr::read_volatile(p as *const u32); } }
}

/// For the C code: `f(arg)`; not 0 when it failed.
#[no_mangle]
extern "C" fn freetnu_guard(f: extern "C" fn(*mut core::ffi::c_void), arg: *mut core::ffi::c_void, name: *const core::ffi::c_char) -> i32 {
    run(crate::compat::bsd::cstr(name), || f(arg)).is_none() as i32
}

/// The attach function of a device. When it fails, the interrupts it had asked for
/// do not come any more: nothing calls a driver that is half there.
#[no_mangle]
extern "C" fn freetnu_guard_attach(f: extern "C" fn(usize, usize, usize), parent: usize, dev: usize, aux: usize, name: *const core::ffi::c_char) -> i32 {
    let before = crate::drivers::irq::mark();
    let bad = run(crate::compat::bsd::cstr(name), || f(parent, dev, aux)).is_none();
    if bad { crate::drivers::irq::undo(before); }
    bad as i32
}
