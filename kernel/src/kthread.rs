//! Kernel threads, and sleeping in the middle of kernel code.
//!
//! Until 0.5.1 a task could only leave the CPU at the edge of the kernel:
//! a system call that had to wait rewound itself and ran again from the top.
//! Drivers taken from the BSDs cannot work like that: they sleep where they
//! stand (`tsleep`) and expect to go on from there. This module gives the
//! kernel that, on top of the scheduler that is already there.
//!
//! How a sleep works. `ksleep` marks the task `Blocked(Sleep)` and calls
//! `kswitch`, which pushes a `TrapFrame` describing "return from kswitch, in
//! ring 0, on this stack" and hands it to the scheduler as the place where
//! the task continues. The scheduler therefore sees nothing new: a sleeping
//! kernel context is one more saved frame, picked and resumed like any
//! other, on any CPU. The callee-saved registers and the stack pointer are in
//! that frame; the user's FPU state, segments and address space are saved and
//! restored by `schedule` exactly as for a task that was preempted in ring 3
//! (the kernel never touches vector registers).
//!
//! The rules (they are what makes this correct; keep them):
//!
//! * The kernel lock belongs to a CPU, not to a task. A task that sleeps
//!   gives it up with the CPU (the next task releases it on its way to ring
//!   3, or keeps it if it continues in the kernel) and takes it again first
//!   thing when it is resumed. Between the test of a condition and `ksleep`
//!   the lock is never released, and `kwakeup` runs with the lock: there are
//!   no lost wake-ups, and no "wake-up before sleep" window to close.
//! * Tasks are switched only where the lock is held exactly once
//!   (`bkl_depth == 1`): never from an interrupt handler, the timer tick, a
//!   callout, or a fault taken inside the kernel. `ksleep` panics there.
//!   Before the scheduler runs (boot, the idle task) nothing can sleep
//!   either: `can_sleep()` tells.
//! * No spin lock (`spin::Mutex`: PROCS, NET, a driver's state) may be held
//!   across `ksleep`: the next task to want it would spin with the kernel
//!   lock held, for ever.
//! * A task is on one CPU at a time: `schedule` clears `on_cpu` while the
//!   lock is held and the lock is not released before the stack switch.
//! * Kernel code runs with interrupts off, threads included. A thread that
//!   computes for long must `yield_now()`; nothing preempts it.
//! * Signals. A task asleep in the kernel has work on its stack that only
//!   the sleeping code can finish or undo, so it is never ended from outside.
//!   SIGKILL (and the end of its thread group) is recorded in
//!   `Process::kill`; a sleep entered with `intr = true` returns
//!   `Wake::Interrupted` at once, one with `intr = false` runs to its
//!   wake-up or timeout. The task then dies at one defined point: when it
//!   gets back to the system call boundary (`trap::finish`), before it can
//!   run another instruction in ring 3. Other signals only interrupt
//!   `intr` sleeps and are delivered at the same boundary. Kernel threads
//!   take no signals at all.
//!
//! On top of this: `spawn` (kernel threads with stacks of their own), a
//! system work queue (`work`), and callouts (`callout_after`): functions run
//! from the timer tick after a delay, which may not sleep.
use crate::arch::idt::TrapFrame;
use crate::arch::gdt;
use crate::proc::{self, Block, State, PROCS};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use core::arch::global_asm;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

/// How a sleep ended.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Wake { Woken, Timeout, Interrupted }

struct Sleeper { chan: usize, intr: bool, woken: bool, interrupted: bool, kthread: bool }

/// Tasks in `ksleep`, by pid. A lock of its own, below PROCS (the scheduler
/// asks `woken` with PROCS held), so that `kwakeup` can be called from
/// anywhere, also from code that holds PROCS.
static SLEEPERS: Mutex<BTreeMap<u32, Sleeper>> = Mutex::new(BTreeMap::new());
/// Kernel threads that were woken and have not run since: they go before
/// user tasks (an interrupt handler hands its work to a thread, and that
/// work is as urgent as the interrupt was). The scheduler empties this.
static URGENT: Mutex<VecDeque<u32>> = Mutex::new(VecDeque::new());
static URGENT_ANY: AtomicBool = AtomicBool::new(false);

/// For the scheduler: is a woken kernel thread waiting for a CPU?
pub fn urgent() -> bool { URGENT_ANY.load(Ordering::Acquire) }
/// For the scheduler: the next of them (it is then no longer in the list).
pub fn take_urgent() -> Option<u32> {
    let mut u = URGENT.lock();
    let p = u.pop_front();
    if u.is_empty() { URGENT_ANY.store(false, Ordering::Release); }
    p
}
fn mark_urgent(pid: u32) {
    URGENT.lock().push_back(pid);
    URGENT_ANY.store(true, Ordering::Release);
}

/// For the scheduler: has `pid`'s sleep ended?
pub fn woken(pid: u32) -> bool {
    SLEEPERS.lock().get(&pid).map_or(true, |s| s.woken || s.interrupted)
}

/// Task `old` is called `new` from now on.
pub fn renumber(old: u32, new: u32) { let mut s = SLEEPERS.lock(); if let Some(x) = s.remove(&old) { s.insert(new, x); } }

/// `pid` was killed while asleep in the kernel: end the sleep if it allows.
pub fn interrupt(pid: u32) {
    if let Some(s) = SLEEPERS.lock().get_mut(&pid) { if s.intr { s.interrupted = true; proc::mark(pid); } }
}

/// Wake every task sleeping on `chan`. Returns how many.
pub fn kwakeup(chan: usize) -> usize {
    let mut n = 0;
    for (pid, s) in SLEEPERS.lock().iter_mut() {
        if s.chan == chan && !s.woken { s.woken = true; n += 1; proc::mark(*pid); if s.kthread { mark_urgent(*pid); } }
    }
    // this CPU may go back to what it was doing: let an idle one take them
    if n > 0 { crate::arch::smp::kick_idle(); }
    n
}

/// Wake one task sleeping on `chan` (the one with the lowest pid).
pub fn kwakeup_one(chan: usize) -> bool {
    for (pid, s) in SLEEPERS.lock().iter_mut() {
        if s.chan == chan && !s.woken { s.woken = true; proc::mark(*pid); if s.kthread { mark_urgent(*pid); } crate::arch::smp::kick_idle(); return true; }
    }
    false
}

/// May the code running now sleep? Not before the first task switch, not the
/// idle task, not an interrupt handler or anything else nested in a trap.
pub fn can_sleep() -> bool {
    let c = crate::arch::smp::this();
    c.current.load(Ordering::Relaxed) != 0 && c.in_irq == 0 && c.bkl_depth == 1
}

/// Is this an interrupt handler, the timer tick or a callout?
pub fn in_interrupt() -> bool { crate::arch::smp::this().in_irq != 0 }

global_asm!(
    ".section .text",
    ".global kswitch",
    "kswitch:",
    // a trap frame for "return to our caller": ss, rsp, rflags, cs, rip,
    // error code, vector, then the registers as trap_common pushes them.
    // One word of padding keeps the stack aligned for the call below
    "mov rax, rsp",
    "sub rsp, 8",
    "push 0x10",
    "push rax",
    "pushfq",
    "push 0x08",
    "lea rax, [rip + 2f]",
    "push rax",
    "push 0",
    "push 0x100",
    // the system call that sleeps had opened user memory (SMAP): the
    // scheduler and the next task do not inherit that
    "cmp byte ptr [rip + SMAP_ON], 0",
    "je 3f",
    "clac",
    "3:",
    "push rax", "push rbx", "push rcx", "push rdx", "push rsi", "push rdi", "push rbp",
    "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
    "cld",
    "mov rdi, rsp",
    "call kswitch_pick",
    "mov rsp, rax",
    // on the next task's stack: the kernel lock can go (if that task is
    // another sleeper it takes it again at 2: below, in its own ksleep)
    "call trap_switched",
    "jmp trap_return",
    // resumed, by IRETQ: ring 0, interrupts off, the lock not held
    "2:",
    "ret",
);

extern "C" { fn kswitch(); }

#[no_mangle]
extern "C" fn kswitch_pick(frame: *mut TrapFrame) -> *mut TrapFrame { crate::trap::switch_from(frame) }

/// Give the CPU away; comes back when the scheduler picks this task again.
/// The caller has set the task's state. Lock held on entry and on return.
fn switch_away() {
    let c = crate::arch::smp::this();
    assert!(c.bkl_depth == 1 && c.in_irq == 0 && c.current.load(Ordering::Relaxed) != 0, "kthread: task switch in interrupt or nested trap context");
    unsafe { kswitch(); }
    // possibly on another CPU now
    crate::arch::smp::bkl_enter();
}

/// Does something wait for `p` that ends a sleep with `intr`?
fn has_signal(p: &proc::Process) -> bool { p.kill.is_some() || !p.kthread && p.sig.deliverable() != 0 }

/// Would the current task's `ksleep` with `intr` be refused? Code that loops
/// around such a sleep must ask, and give up.
pub fn signal_pending() -> bool { can_sleep() && proc::with_current(|p| has_signal(p)) }

/// Sleep until `kwakeup(chan)`, for at most `timeout_ms` (0: no limit). With
/// `intr`, a signal ends the sleep too. See the rules at the top of the file.
pub fn ksleep(chan: usize, timeout_ms: u64, intr: bool) -> Wake {
    if !can_sleep() { panic!("ksleep({:#x}) where the kernel cannot sleep (interrupt, boot or idle context)", chan); }
    let pid = proc::current_pid();
    let deadline = if timeout_ms == 0 { 0 } else { crate::arch::pit::uptime_ms() + timeout_ms };
    {
        let mut procs = PROCS.lock();
        let p = procs.get_mut(&pid).expect("no current process");
        // already killed, or a signal is waiting: do not go to sleep at all
        if intr && has_signal(p) { return Wake::Interrupted; }
        SLEEPERS.lock().insert(pid, Sleeper { chan, intr, woken: false, interrupted: false, kthread: p.kthread });
        p.state = State::Blocked(Block::Sleep(deadline, intr));
        p.kctx = true;
    }
    switch_away();
    let s = SLEEPERS.lock().remove(&pid);
    proc::with_current(|p| {
        p.kctx = false;
        // (the scheduler's note for restartable system calls: not for us)
        p.interrupted = false;
    });
    match s {
        Some(s) if s.woken => Wake::Woken,
        _ if deadline != 0 && crate::arch::pit::uptime_ms() >= deadline => Wake::Timeout,
        Some(_) if intr => Wake::Interrupted,
        // an uninterruptible sleep that ended early cannot happen (the
        // scheduler only picks it when woken or due); say "woken" so that
        // callers re-check their condition, as they must anyway
        _ => Wake::Woken,
    }
}

/// Let other tasks run, then continue.
pub fn yield_now() {
    if !can_sleep() { return; }
    proc::with_current(|p| { p.state = State::Ready; p.kctx = true; });
    switch_away();
    proc::with_current(|p| { p.kctx = false; p.interrupted = false; });
}

// ---------------------------------------------------------------- threads

type Entry = Box<dyn FnOnce() + Send + 'static>;

/// First code of a new kernel thread: reached by IRETQ from the scheduler,
/// in ring 0 with interrupts off and without the kernel lock.
extern "C" fn kthread_start(arg: *mut Entry) -> ! {
    crate::arch::smp::bkl_enter();
    let f = unsafe { Box::from_raw(arg) };
    f();
    exit()
}

/// End the calling kernel thread.
pub fn exit() -> ! {
    proc::with_current(|p| {
        assert!(p.kthread, "kthread::exit called by a process");
        p.autoreap = true; proc::runq::died();
        p.state = State::Zombie(0);
    });
    // never picked again; a later schedule() frees the stack once this CPU
    // has left it
    unsafe { kswitch(); }
    unreachable!()
}

/// Leave the current task for good (it is a zombie already).
pub unsafe fn leave() -> ! { kswitch(); unreachable!() }

/// Threads asked for before there was a process table (drivers attach
/// early): started by `init`.
static EARLY: Mutex<alloc::vec::Vec<(alloc::string::String, Entry)>> = Mutex::new(alloc::vec::Vec::new());
static READY: AtomicBool = AtomicBool::new(false);

/// Start a kernel thread running `f`. Returns its pid (kernel threads are
/// in the process table, as on Linux and the BSDs; `ps` shows them), or 0
/// during early boot, when the thread is only noted and starts with init.
pub fn spawn(name: &str, f: impl FnOnce() + Send + 'static) -> u32 {
    if !READY.load(Ordering::Acquire) {
        EARLY.lock().push((alloc::string::String::from(name), Box::new(f)));
        return 0;
    }
    spawn_entry(name, Box::new(f))
}

fn spawn_entry(name: &str, f: Entry) -> u32 {
    let entry: *mut Entry = Box::into_raw(Box::new(f));
    // the stack begins below the initial frame; RSP as after a call
    let pid = proc::new_kthread(name, |top| TrapFrame {
        rip: kthread_start as *const () as u64, cs: gdt::KERNEL_CS as u64, ss: gdt::KERNEL_DS as u64,
        rflags: 0x2, rsp: top - 0x200 - 8, rdi: entry as u64, ..Default::default()
    });
    crate::arch::smp::kick_idle();
    pid
}

// ---------------------------------------------------------------- work queue

/// Deferred work: closures run one after the other in a kernel thread, where
/// they may sleep.
pub struct WorkQueue { items: Mutex<VecDeque<Entry>>, running: AtomicBool, done: AtomicU64, queued: AtomicU64 }

impl WorkQueue {
    pub const fn new() -> WorkQueue { WorkQueue { items: Mutex::new(VecDeque::new()), running: AtomicBool::new(false), done: AtomicU64::new(0), queued: AtomicU64::new(0) } }
    fn chan(&self) -> usize { self as *const WorkQueue as usize }

    /// Start the queue's thread (once).
    pub fn start(&'static self, name: &str) {
        if self.running.swap(true, Ordering::AcqRel) { return; }
        spawn(name, move || loop {
            let next = self.items.lock().pop_front();
            match next {
                Some(f) => { f(); self.done.fetch_add(1, Ordering::Release); kwakeup(self.chan() + 1); }
                None => { ksleep(self.chan(), 0, false); }
            }
        });
    }

    /// Queue `f`. Callable from anywhere, interrupt handlers included.
    pub fn queue(&self, f: impl FnOnce() + Send + 'static) {
        self.items.lock().push_back(Box::new(f));
        self.queued.fetch_add(1, Ordering::Release);
        kwakeup(self.chan());
    }

    /// Wait until everything queued before this call has run.
    pub fn flush(&self) {
        let want = self.queued.load(Ordering::Acquire);
        while self.done.load(Ordering::Acquire) < want { ksleep(self.chan() + 1, 100, false); }
    }
}

/// The system work queue ("kworker").
pub static WORK: WorkQueue = WorkQueue::new();

// ---------------------------------------------------------------- callouts

struct Callout { f: fn(usize), arg: usize }
/// By (deadline in uptime ms, id).
static CALLOUTS: Mutex<BTreeMap<(u64, u64), Callout>> = Mutex::new(BTreeMap::new());
static NEXT_CALLOUT: AtomicU64 = AtomicU64::new(1);
/// The earliest deadline, so that the tick does not take the lock for nothing.
static CALLOUT_DUE: AtomicU64 = AtomicU64::new(u64::MAX);

/// A callout that has not run yet.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CalloutId(u64, u64);

/// Run `f(arg)` from the timer tick in `ms` milliseconds (kernel lock held,
/// interrupt context: it may not sleep; give long work to a work queue).
pub fn callout_after(ms: u64, f: fn(usize), arg: usize) -> CalloutId {
    let at = crate::arch::pit::uptime_ms() + ms.max(1);
    let id = NEXT_CALLOUT.fetch_add(1, Ordering::Relaxed);
    let mut c = CALLOUTS.lock();
    c.insert((at, id), Callout { f, arg });
    CALLOUT_DUE.store(c.keys().next().map_or(u64::MAX, |k| k.0), Ordering::Release);
    CalloutId(at, id)
}

/// Cancel a callout. True if it had not run yet (and now never will).
pub fn callout_cancel(id: CalloutId) -> bool {
    let mut c = CALLOUTS.lock();
    let was = c.remove(&(id.0, id.1)).is_some();
    CALLOUT_DUE.store(c.keys().next().map_or(u64::MAX, |k| k.0), Ordering::Release);
    was
}

/// Uptime (ms) of the next callout.
pub fn due() -> u64 { CALLOUT_DUE.load(Ordering::Acquire) }

/// Timer tick (boot CPU, kernel lock held): run what is due.
pub fn tick() {
    let now = crate::arch::pit::uptime_ms();
    if CALLOUT_DUE.load(Ordering::Acquire) > now { return; }
    // bounded: a callout that re-arms itself for "now" runs at the next tick
    for _ in 0..256 {
        let due = {
            let mut c = CALLOUTS.lock();
            let k = match c.keys().next() { Some(k) if k.0 <= now => *k, _ => { CALLOUT_DUE.store(c.keys().next().map_or(u64::MAX, |k| k.0), Ordering::Release); return; } };
            c.remove(&k)
        };
        if let Some(c) = due { (c.f)(c.arg); }
    }
}

/// After PID 1 exists (it must be the first pid handed out).
pub fn init() {
    READY.store(true, Ordering::Release);
    WORK.start("kworker");
    spawn("reaper", crate::mm::paging::undertaker);
    let early: alloc::vec::Vec<_> = core::mem::take(&mut *EARLY.lock());
    for (name, f) in early { spawn_entry(&name, f); }
}

/// /proc/kthreads: what the self-test and the docs point at.
pub fn report(out: &mut alloc::string::String) {
    use core::fmt::Write;
    let _ = writeln!(out, "sleepers {} callouts {} work queued {} done {}", SLEEPERS.lock().len(), CALLOUTS.lock().len(), WORK.queued.load(Ordering::Relaxed), WORK.done.load(Ordering::Relaxed));
    for (pid, s) in SLEEPERS.lock().iter() { let _ = writeln!(out, "  pid {} chan {:#x}{}", pid, s.chan, if s.intr { " intr" } else { "" }); }
}
