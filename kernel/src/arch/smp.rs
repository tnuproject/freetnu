//! Symmetric multiprocessing.
//!
//! The application processors are started through the Limine MP request.
//! Every CPU has a `PerCpu` block reached through GS (SWAPGS on the way in
//! and out of ring 3), its own GDT/TSS, double-fault stack, idle context and
//! local APIC timer.
//!
//! Kernel code runs under one big kernel lock (BKL), taken on every trap,
//! interrupt and system call and released once the CPU has switched to the
//! stack it returns on: user programs run truly in parallel on all CPUs,
//! the kernel itself one CPU at a time (the classic "Giant" design).
//!
//! IPIs: TLB shootdown (0xF0, handled without the lock), reschedule (0xF1),
//! halt (0xF2, panic).
use super::cpu;
use crate::proc::alarm;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

pub const MAX_CPUS: usize = 64;
pub const IPI_TLB: u8 = 0xF0;
pub const IPI_RESCHED: u8 = 0xF1;
pub const IPI_HALT: u8 = 0xF2;

/// Per-CPU block. The first fields are read by the SYSCALL entry stub
/// (gs:[0] kernel stack, gs:[8] user rsp scratch) and by `this()` (gs:[24]).
#[repr(C, align(64))]
pub struct PerCpu {
    pub kstack_top: u64,      // 0
    pub user_rsp: u64,        // 8 (64-bit ARM: the stack for a kernel stack that has run out)
    pub id: u64,              // 16
    pub self_ptr: u64,        // 24
    pub current: AtomicU32,   // pid running here (0 = idle)
    /// it was called to work and has not looked yet (`call`); for a task of
    /// real time
    pub rush: AtomicBool,
    pub cr3: AtomicU64,       // address space loaded here
    pub flush: AtomicU32,     // TLB shootdowns requested, counted
    pub online: AtomicBool,
    pub lapic_id: u32,
    pub bkl_depth: u32,
    pub idle_frame: u64,
    pub idle_stack_top: u64,
    /// timer ticks spent running tasks / idle (for /proc/stat)
    pub busy_ticks: AtomicU64,
    pub idle_ticks: AtomicU64,
    /// application processors: timer stopped while idle (uptime in us when
    /// it went idle, for the idle accounting), 0 = ticking
    pub tickless_since: AtomicU64,
    /// with `flush`: the LDT of the address space loaded here appeared or
    /// changed (its address), 0 = no
    pub ldt_want: AtomicU64,
    /// in an interrupt handler, the timer tick or a callout: no sleeping
    pub in_irq: u32,
    /// for the C code in compat/bsd, which reads it through %gs (curproc in
    /// sys/systm.h): the `struct proc` of the task running here (0: it has
    /// none yet, or this is the idle context)
    pub bsd_curproc: u64,
    pub flushed: AtomicU32,   // the count this CPU has served
    pub whole: AtomicBool,    // with the next one: the kernel's pages too
    pub empty: AtomicBool,    // with the next one, write back the caches too
    pub park: AtomicBool,     // with the next one, stop: suspend to RAM
    /// since when the task here runs (uptime in ns), for the accounts (under
    /// the kernel lock)
    pub ran_from: u64,
    /// time stamp counter when the task here came into the kernel (0: it is
    /// not there), and what was counted since its account was brought up to date
    pub sys_from: u64,
    pub sys: u64,
    pub sys_all: AtomicU64,
    pub minor: u64,
    pub major: u64,
    /// RDTSC is a fault for the program here
    pub no_tsc: bool,
    /// the debug registers hold something
    pub debug: bool,
    /// a signal ended a nanosleep of the task here, that wants to know how
    /// much was left
    pub rem: bool,
    /// until when the task here may run (uptime in ns), and whether it gave up
    /// its turn (proc/fair.rs)
    pub cut: AtomicU64,
    pub yielded: bool,
    /// when it was called to work and has not looked yet, 0: it was not
    pub called: AtomicU64,
    /// it has nothing to do and watches `called`: no interrupt is needed
    pub watches: AtomicBool,
    /// numbers of the core it is part of and of the cache it uses with others,
    /// and whether it is one of the small ones
    pub core: u32,
    pub cache: u32,
    pub small: bool,
    /// a kernel thread runs here
    pub kthread: bool,
    /// the task it goes on with has just been chosen (trap::trap_switched)
    pub fresh: bool,
    /// how often this CPU has taken the kernel lock (lockup.rs)
    pub bkl_turn: AtomicU32,
    /// Interrupts of its timer, and calls of the other processors to look for work.
    pub timer_irqs: AtomicU64,
    pub calls: AtomicU64,
    /// what it holds the kernel lock for (`held`) and since when (TSC)
    pub why: u16,
    pub since: u64,
    /// serving a page fault that can be done again: what would have to wait
    /// for a disk says so in `wants` and gives up
    pub lazy: bool,
    pub wants: bool,
    /// the last fault that came to nothing was in a mapping that is longer
    /// than what is behind it
    pub nothing: bool,
    /// and its memory is broken
    pub broken: bool,
    /// a task of real time runs here: it does not queue for the kernel lock
    pub hurry: bool,
    /// the control group of the task that runs (0: the top one, or none)
    pub group: u16,
    /// what calls without the kernel lock know of the task here (swift.rs), and
    /// how often such a call changed what somebody may wait for
    pub quick: crate::swift::Quick,
    pub stamps: AtomicU32,
}
const _: () = assert!(core::mem::offset_of!(PerCpu, bsd_curproc) == 120);

const fn blank() -> PerCpu {
    PerCpu {
        quick: crate::swift::Quick::new(), stamps: AtomicU32::new(0), debug: false, kstack_top: 0, user_rsp: 0, id: 0, self_ptr: 0, current: AtomicU32::new(0), rush: AtomicBool::new(false), ran_from: 0, sys_from: 0, sys: 0, sys_all: AtomicU64::new(0), minor: 0, major: 0, no_tsc: false, rem: false, cut: AtomicU64::new(0), yielded: false, called: AtomicU64::new(0), watches: AtomicBool::new(false), core: 0, cache: 0, small: false, kthread: false, fresh: false,
        cr3: AtomicU64::new(0), flush: AtomicU32::new(0), flushed: AtomicU32::new(0), whole: AtomicBool::new(false), empty: AtomicBool::new(false), park: AtomicBool::new(false), online: AtomicBool::new(false), lapic_id: 0, bkl_depth: 0,
        idle_frame: 0, idle_stack_top: 0, busy_ticks: AtomicU64::new(0), idle_ticks: AtomicU64::new(0), timer_irqs: AtomicU64::new(0), calls: AtomicU64::new(0), why: 0, since: 0, lazy: false, wants: false, nothing: false, broken: false, hurry: false, group: 0,
        tickless_since: AtomicU64::new(0), ldt_want: AtomicU64::new(0), in_irq: 0, bsd_curproc: 0, bkl_turn: AtomicU32::new(0),
    }
}

static mut CPUS: [PerCpu; MAX_CPUS] = [const { blank() }; MAX_CPUS];
static READY: AtomicBool = AtomicBool::new(false);
static COUNT: AtomicUsize = AtomicUsize::new(1);
static STARTED: AtomicBool = AtomicBool::new(false);
/// The kernel lock: everybody takes a number and waits until it is served, so
/// that nobody who holds it often keeps it from the others.
static NEXT: AtomicU32 = AtomicU32::new(0);
static SERVED: AtomicU32 = AtomicU32::new(0);
/// Who holds it: processor + 1 (for lockup.rs).
static OWNER: AtomicU32 = AtomicU32::new(0);
/// Those that do not queue: tasks of real time (the desktop, sound) and the
/// interrupts of devices. With a dozen processors full of programs the queue
/// is so long that a picture made of a hundred system calls comes too late.
/// How many of them wait, whether the lock is handed to one of them now (its
/// number in the queue stays with whoever had it), and how often in a row that
/// was so: after eight the queue has its turn.
static HURRY: AtomicU32 = AtomicU32::new(0);
static GRANT: AtomicBool = AtomicBool::new(false);
static ROW: AtomicU32 = AtomicU32::new(0);
/// The kernel has panicked: no lock any more.
static BROKEN: AtomicBool = AtomicBool::new(false);

/// Control registers of the BSP, copied onto every AP.
static MODES: spin::Mutex<Option<cpu::Modes>> = spin::Mutex::new(None);

#[inline]
pub fn cpu(i: usize) -> &'static mut PerCpu { unsafe { &mut (*(&raw mut CPUS))[i] } }

/// This CPU's block.
#[inline]
pub fn this() -> &'static mut PerCpu {
    if !READY.load(Ordering::Relaxed) { return cpu(0); }
    unsafe { &mut *(cpu::own_block() as *mut PerCpu) }
}

/// Is there a block for every processor that runs?
pub fn ready() -> bool { READY.load(Ordering::Relaxed) }
#[inline] pub fn id() -> usize { this().id as usize }
/// CPUs running (1 until the APs are up).
pub fn count() -> usize { COUNT.load(Ordering::Relaxed) }
pub fn started() -> bool { STARTED.load(Ordering::Relaxed) }

fn set_own(c: &mut PerCpu) {
    c.self_ptr = c as *mut PerCpu as u64;
    unsafe { cpu::set_own_block(c.self_ptr); }
}

/// Early on the BSP, right after the GDT: GS points at CPU 0's block.
pub fn init_bsp() {
    let c = cpu(0);
    c.id = 0;
    c.online.store(true, Ordering::Relaxed);
    set_own(c);
    READY.store(true, Ordering::SeqCst);
}

// ---------------------------------------------------------------- the lock

/// Take the kernel lock (nested entries only count). While waiting, TLB
/// shootdowns addressed to this CPU are served, or the holder would wait
/// for us forever.
pub fn bkl_enter() { bkl_enter_for(this().hurry) }
/// `hurry`: before those that queue.
pub fn bkl_enter_for(hurry: bool) {
    let c = this();
    if c.bkl_depth > 0 { c.bkl_depth += 1; return; }
    if hurry { if !free_now() { bkl_wait_first(c); } } else {
        let me = NEXT.fetch_add(1, Ordering::Relaxed);
        if SERVED.load(Ordering::Acquire) != me { bkl_wait(c, me); }
    }
    OWNER.store(c.id as u32 + 1, Ordering::Relaxed);
    c.bkl_turn.store(c.bkl_turn.load(Ordering::Relaxed).wrapping_add(1), Ordering::Relaxed);
    c.bkl_depth = 1;
    c.since = cpu::rdtsc();
    crate::mm::heap::cpu_sync(c.id as usize);
}

/// Give the kernel lock back.
#[inline]
fn bkl_free(c: &mut PerCpu) {
    let t = cpu::rdtsc().wrapping_sub(c.since);
    unsafe {
        let h = &mut (*(&raw mut HELD))[c.why as usize % HELD_FOR];
        h.0 += 1; h.1 += t; if t > h.2 { h.2 = t; }
    }
    OWNER.store(0, Ordering::Relaxed);
    if HURRY.load(Ordering::Acquire) != 0 {
        let n = ROW.load(Ordering::Relaxed);
        if n < 8 { ROW.store(n + 1, Ordering::Relaxed); GRANT.store(true, Ordering::Release); return; }
    }
    ROW.store(0, Ordering::Relaxed);
    SERVED.store(SERVED.load(Ordering::Relaxed).wrapping_add(1), Ordering::Release);
}

/// The lock is free and nobody queues: take the next number, which is served.
#[inline]
fn free_now() -> bool {
    let s = SERVED.load(Ordering::Acquire);
    NEXT.load(Ordering::Relaxed) == s && NEXT.compare_exchange(s, s.wrapping_add(1), Ordering::Acquire, Ordering::Relaxed).is_ok()
}

/// Wait for the kernel lock before those that queue: until whoever has it
/// lets it go.
#[inline(never)]
fn bkl_wait_first(c: &PerCpu) {
    let mut watch = crate::lockup::Watch::new();
    let mut n = 0u32;
    let t0 = cpu::rdtsc();
    WAITING.fetch_add(1, Ordering::Relaxed);
    HURRY.fetch_add(1, Ordering::AcqRel);
    while !BROKEN.load(Ordering::Relaxed) {
        if GRANT.load(Ordering::Relaxed) && GRANT.compare_exchange(true, false, Ordering::Acquire, Ordering::Relaxed).is_ok() { break; }
        if free_now() { break; }
        if c.flush.load(Ordering::Acquire) != c.flushed.load(Ordering::Relaxed) { flush_local(); }
        core::hint::spin_loop();
        n = n.wrapping_add(1);
        if n & 0xfff == 0 { watch.look(OWNER.load(Ordering::Relaxed)); }
    }
    HURRY.fetch_sub(1, Ordering::AcqRel);
    WAITING.fetch_sub(1, Ordering::Relaxed);
    let t = cpu::rdtsc().wrapping_sub(t0);
    FIRST_N.fetch_add(1, Ordering::Relaxed);
    FIRST.fetch_add(t, Ordering::Relaxed);
    FIRST_LONGEST.fetch_max(t, Ordering::Relaxed);
}

/// What the kernel lock was held for: how often, how long altogether and at
/// most (TSC). By number of the system call, then of the interrupt or
/// exception; under the lock itself. /proc/lock_stat
const HELD_FOR: usize = 1024 + 256;
static mut HELD: [(u64, u64, u64); HELD_FOR] = [(0, 0, 0); HELD_FOR];
/// ... and how long processors waited for it.
static WAITED: AtomicU64 = AtomicU64::new(0);
static WAITED_N: AtomicU64 = AtomicU64::new(0);
static LONGEST: AtomicU64 = AtomicU64::new(0);
/// The same for those that do not queue.
static FIRST: AtomicU64 = AtomicU64::new(0);
static FIRST_N: AtomicU64 = AtomicU64::new(0);
static FIRST_LONGEST: AtomicU64 = AtomicU64::new(0);
pub const fn why_call(n: u64) -> u16 { if n < 1024 { n as u16 } else { 1023 } }
pub const fn why_trap(v: u64) -> u16 { 1024 + (v & 255) as u16 }

pub fn lock_stat() -> alloc::string::String {
    use core::fmt::Write;
    let khz = crate::arch::pit::tsc_khz().max(1); let us = |t: u64| t as u128 * 1000 / khz as u128;
    let mut s = alloc::string::String::new();
    let _ = writeln!(s, "uptime_us {}\nwaits {}\nwaited_us {}\nlongest_wait_us {}\nfirst_waits {}\nfirst_waited_us {}\nfirst_longest_us {}\n# what           times      total_us   longest_us", crate::arch::pit::uptime_us(), WAITED_N.load(Ordering::Relaxed), us(WAITED.load(Ordering::Relaxed)), us(LONGEST.swap(0, Ordering::Relaxed)), FIRST_N.load(Ordering::Relaxed), us(FIRST.load(Ordering::Relaxed)), us(FIRST_LONGEST.swap(0, Ordering::Relaxed)));
    crate::swift::report(&mut s);
    // (the longest: since this was read the last time)
    let mut l: alloc::vec::Vec<(usize, (u64, u64, u64))> = (0..HELD_FOR).map(|i| (i, unsafe { let h = &mut (*(&raw mut HELD))[i]; let was = *h; h.2 = 0; was })).filter(|h| h.1.0 > 0).collect();
    l.sort_by_key(|h| core::cmp::Reverse(h.1.1));
    for (i, h) in l {
        let n = if i < 1024 { alloc::format!("call {}", i) } else { alloc::format!("trap {}", i - 1024) };
        let _ = writeln!(s, "{:12} {:>9} {:>13} {:>12}", n, h.0, us(h.1), us(h.2));
    }
    s
}

/// Wait for the kernel lock, and see to it that this has an end.
#[inline(never)]
fn bkl_wait(c: &PerCpu, me: u32) {
    let mut watch = crate::lockup::Watch::new();
    let mut n = 0u32;
    let t0 = cpu::rdtsc();
    WAITING.fetch_add(1, Ordering::Relaxed);
    while SERVED.load(Ordering::Acquire) != me && !BROKEN.load(Ordering::Relaxed) {
        if c.flush.load(Ordering::Acquire) != c.flushed.load(Ordering::Relaxed) { flush_local(); }
        core::hint::spin_loop();
        n = n.wrapping_add(1);
        if n & 0xfff == 0 { watch.look(OWNER.load(Ordering::Relaxed)); }
    }
    WAITING.fetch_sub(1, Ordering::Relaxed);
    let t = cpu::rdtsc().wrapping_sub(t0);
    WAITED_N.fetch_add(1, Ordering::Relaxed);
    WAITED.fetch_add(t, Ordering::Relaxed);
    LONGEST.fetch_max(t, Ordering::Relaxed);
}
static WAITING: AtomicU32 = AtomicU32::new(0);

/// In the middle of long work for the current program: whoever waits for the
/// kernel gets it first. Only where a system call holds nothing: no lock, no
/// address it checked, nothing it remembers of what others can change.
pub fn breathe() {
    let c = this();
    if WAITING.load(Ordering::Relaxed) == 0 || c.bkl_depth != 1 || c.in_irq != 0 { return; }
    c.bkl_depth = 0;
    bkl_free(c);
    bkl_enter();
}

/// Do `f`, which waits for a device, without the kernel lock if that is
/// possible: only where `breathe` is allowed. `f` uses nothing of the kernel's
/// but what it has or has locked: no heap, no log. While it waits it calls
/// `serve`.
pub fn unlocked<R>(f: impl FnOnce() -> R) -> R {
    let c = this();
    let out = c.bkl_depth == 1 && c.in_irq == 0;
    if out { c.bkl_depth = 0; bkl_free(c); }
    let r = f();
    if out { bkl_enter(); }
    r
}
/// Could `unlocked` let the others work?
pub fn may_leave() -> bool { let c = this(); c.bkl_depth == 1 && c.in_irq == 0 }
/// Another processor may want this one to flush its TLB, and wait for it.
#[inline]
pub fn serve() {
    let c = this();
    if c.flush.load(Ordering::Acquire) != c.flushed.load(Ordering::Relaxed) { flush_local(); }
}

/// Wait for a device for about `us` microseconds, without the kernel lock if
/// that is possible: only where `breathe` is allowed.
pub fn away(us: u64) {
    let c = this();
    let out = c.bkl_depth == 1 && c.in_irq == 0;
    if out { c.bkl_depth = 0; bkl_free(c); }
    let start = crate::arch::pit::uptime_us();
    while crate::arch::pit::uptime_us().saturating_sub(start) < us {
        if out && c.flush.load(Ordering::Acquire) != c.flushed.load(Ordering::Relaxed) { flush_local(); }
        core::hint::spin_loop();
    }
    if out { bkl_enter(); }
}

/// An exception inside the kernel that returns without having taken the lock:
/// if the interrupted code holds it, balance the `bkl_exit` on the way out.
pub fn bkl_nest() { let c = this(); if c.bkl_depth > 0 { c.bkl_depth += 1; } }

/// Leave the kernel lock (called after the switch to the returning stack).
pub fn bkl_exit() {
    let c = this();
    if c.bkl_depth == 0 { return; }
    c.bkl_depth -= 1;
    if c.bkl_depth == 0 { bkl_free(c); }
}

/// Break the lock for the panic screen.
pub unsafe fn bkl_force_release() { BROKEN.store(true, Ordering::SeqCst); OWNER.store(0, Ordering::Relaxed); this().bkl_depth = 0; }

// ---------------------------------------------------------------- IPIs

/// Serve the requests made so far. Which ones is read before the entries are
/// dropped: one that comes in between stays open. (With a mere flag, the late
/// interrupt of a request already served while waiting for the kernel lock
/// could answer the next request without having seen its page tables.)
fn flush_local() {
    let c = this();
    let asked = c.flush.load(Ordering::SeqCst);
    if c.whole.swap(false, Ordering::AcqRel) { cpu::flush_kernel(); } else { cpu::flush_space(); }
    if c.empty.swap(false, Ordering::AcqRel) { cpu::flush_caches(); }
    if c.park.load(Ordering::Acquire) {
        super::lapic::alarm(alarm::NEVER);
        // not on page tables that may go away
        cpu::load_space(crate::mm::paging::kernel_pml4());
        cpu::flush_caches();
        c.park.store(false, Ordering::Release);
        c.flushed.store(asked, Ordering::Release);
        c.online.store(false, Ordering::Release);
        crate::drivers::power::park();
    }
    let ldt = c.ldt_want.swap(0, Ordering::AcqRel);
    if ldt != 0 {
        super::gdt::set_ldt(Some(ldt));
        super::gdt::reload_user_segs();
    }
    c.flushed.store(asked, Ordering::Release);
}

/// The LDT of address space `pml4` (at `table`) changed: the other CPUs
/// running it load it, and the segments they use from it, before this
/// returns. Called with the kernel lock held, so none of them is switching.
pub fn ldt_changed(pml4: u64, table: u64) {
    if !started() { return; }
    let me = id();
    for i in 0..count() {
        let c = cpu(i);
        if i != me && c.online.load(Ordering::Acquire) && c.cr3.load(Ordering::Acquire) & !0xfff == pml4 & !0xfff {
            c.ldt_want.store(table, Ordering::Release);
        }
    }
    flush_tlb_others(pml4);
}

/// IPI handler for vectors 0xF0..0xF2 that must not take the lock.
/// Returns true if the vector was handled here.
pub fn ipi(vector: u64) -> bool {
    match vector as u8 {
        IPI_TLB => { flush_local(); super::lapic::eoi(); true }
        IPI_HALT => { super::lapic::eoi(); cpu::halt_forever(); }
        _ => false,
    }
}

/// After changing the page tables of `pml4`: make every other CPU that runs
/// it drop its TLB entries, and wait until they have.
pub fn flush_tlb_others(pml4: u64) {
    cpu::changed(pml4);
    if !started() { return; }
    // (there are processors that tell each other)
    if cpu::TLB_SHARED { cpu::flush_everywhere(); return; }
    let me = id();
    let mut sent = [false; MAX_CPUS];
    let mut any = false;
    for i in 0..count() {
        let c = cpu(i);
        if i == me || !c.online.load(Ordering::Acquire) { continue; }
        if c.cr3.load(Ordering::Acquire) & !0xfff != pml4 & !0xfff { continue; }
        c.flush.fetch_add(1, Ordering::SeqCst);
        super::lapic::send_ipi(c.lapic_id, IPI_TLB);
        sent[i] = true;
        any = true;
    }
    if any { wait_flushed(&sent); }
}

/// Processor `i` answers: what it was in the middle of without the kernel lock
/// (swift.rs) is over.
pub fn ask(i: usize) {
    let c = cpu(i);
    if !started() || i == id() || !c.online.load(Ordering::Acquire) { return; }
    c.flush.fetch_add(1, Ordering::SeqCst);
    super::lapic::send_ipi(c.lapic_id, IPI_TLB);
    let mut sent = [false; MAX_CPUS];
    sent[i] = true;
    wait_flushed(&sent);
}

/// After removing kernel mappings: every CPU drops its TLB entries.
pub fn flush_tlb_kernel() {
    if cpu::TLB_SHARED { cpu::flush_everywhere(); return; }
    this().whole.store(true, Ordering::Release);
    flush_local();
    if !started() { return; }
    let me = id();
    let mut sent = [false; MAX_CPUS];
    for i in 0..count() {
        let c = cpu(i);
        if i == me || !c.online.load(Ordering::Acquire) { continue; }
        c.whole.store(true, Ordering::SeqCst);
        c.flush.fetch_add(1, Ordering::SeqCst);
        super::lapic::send_ipi(c.lapic_id, IPI_TLB);
        sent[i] = true;
    }
    wait_flushed(&sent);
}

/// Every CPU writes back and empties its caches (devices that do not look
/// into them: old GPUs).
pub fn flush_caches() {
    cpu::flush_caches();
    if !started() { return; }
    let me = id();
    let mut sent = [false; MAX_CPUS];
    for i in 0..count() {
        let c = cpu(i);
        if i == me || !c.online.load(Ordering::Acquire) { continue; }
        c.empty.store(true, Ordering::Release);
        c.flush.fetch_add(1, Ordering::SeqCst);
        super::lapic::send_ipi(c.lapic_id, IPI_TLB);
        sent[i] = true;
    }
    wait_flushed(&sent);
}

fn wait_flushed(sent: &[bool; MAX_CPUS]) {
    let start = super::pit::uptime_us();
    for i in 0..count() {
        if !sent[i] { continue; }
        // only the holder of the kernel lock asks: the count stands still
        let asked = cpu(i).flush.load(Ordering::Relaxed);
        while cpu(i).flushed.load(Ordering::Acquire) != asked {
            if super::pit::uptime_us() - start > 100_000 {
                crate::klog!("smp: CPU{} did not answer a TLB shootdown", i);
                break;
            }
            core::hint::spin_loop();
        }
    }
}

/// Processor `i` looks for work, or whether the task there may go on.
pub fn call(i: usize) {
    let c = cpu(i);
    if !started() || !c.online.load(Ordering::Acquire) { return; }
    c.called.store(super::pit::uptime_ns().max(1), Ordering::Relaxed);
    super::lapic::send_ipi(c.lapic_id, IPI_RESCHED);
}
/// The same, for who holds the run queue: a processor that watches sees it.
/// (It looks at the queue with that lock, so nothing is missed in between.)
pub fn nudge(i: usize) {
    let c = cpu(i);
    if started() && c.online.load(Ordering::Acquire) && c.watches.load(Ordering::SeqCst) {
        c.called.store(super::pit::uptime_ns().max(1), Ordering::SeqCst);
        if c.watches.load(Ordering::SeqCst) { return; }
    }
    call(i)
}
/// This idle processor watches for `ns` whether it is called, awake: to fall
/// asleep and to be woken by an interrupt takes longer than many a wait, in a
/// virtual machine above all. Interrupts are off before and after. False:
/// nobody called.
pub fn watch(ns: u64) -> bool {
    let c = this();
    c.watches.store(true, Ordering::SeqCst);
    cpu::sti();
    let end = super::pit::uptime_ns() + ns;
    while c.called.load(Ordering::Acquire) == 0 && super::pit::uptime_ns() < end { for _ in 0..16 { core::hint::spin_loop(); } }
    cpu::cli();
    c.watches.store(false, Ordering::SeqCst);
    if c.called.load(Ordering::SeqCst) == 0 { return false; }
    cpu::call_self(c.lapic_id);
    true
}
/// Two threads of one core?
pub fn same_core(i: usize, j: usize) -> bool { cpu(i).core == cpu(j).core }
/// Do they share a cache?
pub fn near(i: usize, j: usize) -> bool { cpu(i).cache == cpu(j).cache }
pub fn small(i: usize) -> bool { cpu(i).small }
fn find_place(c: &mut PerCpu) { (c.core, c.cache, c.small) = cpu::place(c.id as u32); }

/// Wake an idle CPU (other than this one) to pick up runnable work.
pub fn kick_idle() {
    if !started() { return; }
    let me = id();
    // (the one that has slept for the shortest time sleeps least deeply)
    let idle = |i: &usize| { let c = cpu(*i); *i != me && c.online.load(Ordering::Acquire) && c.current.load(Ordering::Acquire) == 0 };
    if let Some(i) = (0..count()).filter(idle).max_by_key(|i| { let c = cpu(*i); (c.called.load(Ordering::Relaxed) == 0, c.tickless_since.load(Ordering::Relaxed)) }) { call(i); }
}

/// Stop every other CPU (kernel panic).
pub fn halt_others() {
    if !started() { return; }
    let me = id();
    for i in 0..count() {
        let c = cpu(i);
        if i != me && c.online.load(Ordering::Acquire) { super::lapic::send_ipi(c.lapic_id, IPI_HALT); }
    }
}

// ---------------------------------------------------------------- bring-up

pub use super::start::{MpInfo, MpResponse};
use super::start::{ap_helper, ap_rest, ap_trampoline};

const AP_STACK: usize = 64 * 1024;

/// Stages of a processor that helps during boot: not asked, on its way, at
/// work, done and waiting for `start_aps`, let in.
const ASKED: u32 = 1; const WORKS: u32 = 2; const WAITS: u32 = 3; const LET_IN: u32 = 4;
static HELP: [AtomicU32; MAX_CPUS] = [const { AtomicU32::new(0) }; MAX_CPUS];
static HELP_WITH: AtomicU64 = AtomicU64::new(0);

fn cpu_limit() -> usize { crate::cmdline_arg("maxcpus").and_then(|v| v.parse::<usize>().ok()).unwrap_or(MAX_CPUS).clamp(1, MAX_CPUS) }

fn save_modes() { *MODES.lock() = Some(cpu::modes()); }
fn load_modes() { let m = *MODES.lock(); if let Some(m) = &m { unsafe { cpu::set_modes(m); } } }

/// Do a long piece of the boot on every processor. `work(n)` runs on each of
/// them at the same time (n: 0 here, up to `MAX_CPUS` - 1) and returns when
/// nothing is left to take. The others have no interrupts, no traps and no
/// per-CPU data yet: `work` only computes, in memory that is there already.
/// They wait for `start_aps` afterwards.
pub fn everybody(work: fn(usize)) {
    let r = if crate::cmdline_arg("nosmp").is_some() { None } else { crate::limine::MP.response() };
    if let Some(r) = r.filter(|_| HELP_WITH.load(Ordering::SeqCst) == 0) {
        save_modes();
        HELP_WITH.store(work as usize as u64, Ordering::SeqCst);
        let (max, mut next) = (cpu_limit(), 1);
        for i in 0..r.cpu_count as usize {
            let info = unsafe { &mut **r.cpus.add(i) };
            if info.name() == r.first() { continue; }
            if next >= max { break; }
            let c = cpu(next);
            c.lapic_id = info.name();
            c.idle_stack_top = new_stack();
            info.extra_argument = c.idle_stack_top;
            HELP[next].store(ASKED, Ordering::SeqCst);
            info.goto_address.store(ap_helper as usize as u64, Ordering::SeqCst);
            next += 1;
        }
    }
    work(0);
    // who is still on the way has nothing left to do
    for h in &HELP {
        let _ = h.compare_exchange(ASKED, WAITS, Ordering::SeqCst, Ordering::SeqCst);
        while h.load(Ordering::Acquire) == WORKS { core::hint::spin_loop(); }
    }
}

#[no_mangle]
extern "C" fn ap_help(info: *const MpInfo) -> ! {
    let lapic = unsafe { (*info).name() };
    load_modes();
    let idx = (1..MAX_CPUS).find(|&i| HELP[i].load(Ordering::Acquire) != 0 && cpu(i).lapic_id == lapic).unwrap_or(0);
    if idx == 0 { loop { cpu::cli(); cpu::hlt(); } }
    if HELP[idx].compare_exchange(ASKED, WORKS, Ordering::SeqCst, Ordering::SeqCst).is_ok() {
        let work: fn(usize) = unsafe { core::mem::transmute(HELP_WITH.load(Ordering::SeqCst) as usize) };
        work(idx);
        HELP[idx].store(WAITS, Ordering::SeqCst);
    }
    while HELP[idx].load(Ordering::Acquire) != LET_IN { core::hint::spin_loop(); }
    ap_main(info)
}

fn new_stack() -> u64 {
    let stack = alloc::vec![0u8; AP_STACK].leak();
    (stack.as_ptr() as u64 + AP_STACK as u64) & !0xF
}

/// Processors that rest for good.
#[no_mangle]
static AP_RESTS: AtomicU32 = AtomicU32::new(0);
/// Who is not wanted (nosmp, maxcpus, more than MAX_CPUS) still waits in the boot loader's
/// code, whose memory is about to be somebody else's and not for code: it would fault with
/// nothing to handle that, and the computer would start again. It rests in the kernel's.
fn put_away() {
    let Some(r) = crate::limine::MP.response() else { return };
    let mut n = 0;
    for i in 0..r.cpu_count as usize {
        let info = unsafe { &**r.cpus.add(i) };
        if info.name() != r.first() && info.goto_address.compare_exchange(0, ap_rest as usize as u64, Ordering::SeqCst, Ordering::SeqCst).is_ok() { n += 1; }
    }
    let t0 = super::pit::uptime_us();
    while AP_RESTS.load(Ordering::Acquire) < n && super::pit::uptime_us() - t0 < 200_000 { core::hint::spin_loop(); }
    if n > 0 { crate::klog!("smp: {} of {} other processors are not used", AP_RESTS.load(Ordering::Acquire), n); }
}

/// Start the application processors (after init is running).
pub fn start_aps() { start_them(); put_away(); }
fn start_them() {
    // (its timer ends the sleeps, also of a single processor)
    let apic = super::lapic::setup_for_smp(super::pit::HZ);
    if crate::cmdline_arg("nosmp").is_some() { crate::klog!("smp: disabled (nosmp)"); return; }
    if !apic { crate::klog!("smp: no usable local APIC, staying on one CPU"); return; }
    find_place(cpu(0));
    let Some(r) = crate::limine::MP.response() else { crate::klog!("smp: the bootloader started no other CPUs"); return };
    let max = cpu_limit();
    save_modes();
    cpu(0).lapic_id = r.first();
    cpu(0).cr3.store(cpu::loaded(), Ordering::SeqCst);
    let n = r.cpu_count as usize;
    let mut next = 1;
    for i in 0..n {
        let info = unsafe { &**r.cpus.add(i) };
        if info.name() == r.first() { continue; }
        if next >= max { break; }
        let c = cpu(next);
        c.id = next as u64;
        c.lapic_id = info.name();
        COUNT.store(next + 1, Ordering::SeqCst);
        if HELP[next].load(Ordering::SeqCst) != 0 {
            // it helped with the boot image and waits
            HELP[next].store(LET_IN, Ordering::SeqCst);
        } else {
            c.idle_stack_top = new_stack();
            let info = unsafe { &mut **r.cpus.add(i) };
            info.extra_argument = c.idle_stack_top;
            info.goto_address.store(ap_trampoline as usize as u64, Ordering::SeqCst);
        }
        // wait for it to come up before starting the next one
        let t0 = super::pit::uptime_us();
        while !c.online.load(Ordering::Acquire) && super::pit::uptime_us() - t0 < 1_000_000 { super::tsc::answer(); core::hint::spin_loop(); }
        if !c.online.load(Ordering::Acquire) {
            crate::klog!("smp: CPU{} (APIC {}) did not start", next, info.name());
            COUNT.store(next, Ordering::SeqCst);
            break;
        }
        next += 1;
    }
    if next > 1 { STARTED.store(true, Ordering::SeqCst); }
    super::tsc::report(count());
    publish_sysfs();
    crate::klog!("smp: {} CPUs online ({} reported by firmware), big kernel lock, per-CPU run queues, {} idle", count(), n,
        if super::lapic::tsc_deadline() { "timers with deadlines, tickless" } else { "APIC timers, tickless" });
}

#[no_mangle]
extern "C" fn ap_main(info: *const MpInfo) -> ! {
    let lapic = unsafe { (*info).name() };
    let idx = (1..count()).find(|&i| cpu(i).lapic_id == lapic).unwrap_or(0);
    ap_run(idx, true)
}

/// An application processor, on its idle stack: everything it needs, then
/// idle. Not `first`: again, after suspend to RAM.
fn ap_run(idx: usize, first: bool) -> ! {
    let c = cpu(idx);
    load_modes();
    super::fpu::on_cpu();
    if first { super::gdt::init_cpu(idx); } else {
        super::gdt::reload(idx);
        if let Some(m) = &*MTRRS.lock() { super::wake::mtrr_restore(m); }
    }
    set_own(c);
    super::spec::on_cpu();
    super::idt::load();
    super::tsc::align(idx);
    super::syscall_entry::init();
    super::lapic::ap_init();
    alarm::reset();
    find_place(c);
    c.cr3.store(cpu::loaded(), Ordering::SeqCst);
    c.current.store(0, Ordering::SeqCst);
    c.tickless_since.store(super::pit::uptime_us().max(1), Ordering::SeqCst);
    c.online.store(true, Ordering::Release);
    loop { cpu::cli(); crate::drivers::power::rest(); }
}

// ---------------------------------------------------------------- suspend to RAM

static MTRRS: spin::Mutex<Option<super::wake::Mtrr>> = spin::Mutex::new(None);

/// Stop the other processors for good: they are idle (nothing runs on them)
/// and start again from the beginning with `unpark`. The kernel lock is held.
/// False: one did not answer.
pub fn park_others() -> bool {
    *MTRRS.lock() = Some(super::wake::mtrr_read());
    if !started() { return true; }
    for i in 0..count() {
        let c = cpu(i);
        if i == id() || !c.online.load(Ordering::Acquire) { continue; }
        c.park.store(true, Ordering::Release);
        c.flush.fetch_add(1, Ordering::SeqCst);
        super::lapic::send_ipi(c.lapic_id, IPI_TLB);
        let t0 = super::pit::uptime_us();
        while c.online.load(Ordering::Acquire) {
            if super::pit::uptime_us() - t0 > 2_000_000 { crate::klog!("smp: CPU{} does not stop", i); c.park.store(false, Ordering::Release); return false; }
            core::hint::spin_loop();
        }
    }
    // those that stopped while they queued for the kernel lock have left the
    // queue: their numbers would be served, and nobody would ever pass it on
    WAITING.store(0, Ordering::Relaxed);
    HURRY.store(0, Ordering::Relaxed);
    GRANT.store(false, Ordering::Relaxed);
    NEXT.store(SERVED.load(Ordering::Relaxed).wrapping_add(1), Ordering::Release);
    true
}

extern "C" fn ap_again(idx: u64) -> ! { ap_run(idx as usize, false) }

/// Start the processors `park_others` stopped. Returns how many came.
pub fn unpark() -> usize {
    let mut n = 0;
    for i in 1..count() {
        let c = cpu(i);
        if c.online.load(Ordering::Acquire) { continue; }
        // whatever it was doing on its idle stack is forgotten
        c.bkl_depth = 0;
        c.in_irq = 0;
        c.flushed.store(c.flush.load(Ordering::SeqCst), Ordering::SeqCst);
        if !super::wake::prepare(ap_again as *const () as u64, c.idle_stack_top - 8, i as u64) { break; }
        for sipi in 0..2 {
            if sipi == 0 { super::lapic::send_init(c.lapic_id); super::pit::udelay(10_000); }
            super::lapic::send_startup(c.lapic_id, super::wake::page());
            let t0 = super::pit::uptime_us();
            while !c.online.load(Ordering::Acquire) && super::pit::uptime_us() - t0 < if sipi == 0 { 20_000 } else { 500_000 } { super::tsc::answer(); core::hint::spin_loop(); }
            if c.online.load(Ordering::Acquire) { n += 1; break; }
        }
        if !c.online.load(Ordering::Acquire) { crate::klog!("smp: CPU{} (APIC {}) did not come back", i, c.lapic_id); }
    }
    n
}

/// The boot processor after suspend to RAM: control registers are set.
pub fn bsp_back() {
    super::fpu::on_cpu();
    super::gdt::reload(0);
    set_own(cpu(0));
    super::spec::on_cpu();
    super::idt::load();
    super::syscall_entry::init();
}

/// This application processor goes idle: stop its tick (tickless idle).
pub fn go_idle() {
    let c = this();
    if c.id == 0 || c.tickless_since.load(Ordering::Relaxed) != 0 { return; }
    alarm::stop();
    c.tickless_since.store(super::pit::uptime_us().max(1), Ordering::Release);
}

/// This application processor has work again: restart its tick and count
/// the time it slept as idle time.
pub fn go_busy() {
    let c = this();
    c.watches.store(false, Ordering::SeqCst);
    crate::drivers::power::nap_over();
    crate::drivers::power::hurry();
    let since = c.tickless_since.swap(0, Ordering::AcqRel);
    if c.id == 0 || since == 0 { return; }
    let slept_ms = super::pit::uptime_us().saturating_sub(since) * super::pit::HZ / 1_000_000;
    c.idle_ticks.fetch_add(slept_ms, Ordering::Relaxed);
    alarm::start();
}

/// Idle time of CPU `i` in ticks, including a tickless sleep in progress.
pub fn idle_ticks(i: usize) -> u64 {
    let c = cpu(i);
    let since = c.tickless_since.load(Ordering::Acquire);
    let now = if since != 0 { super::pit::uptime_us().saturating_sub(since) * super::pit::HZ / 1_000_000 } else { 0 };
    c.idle_ticks.load(Ordering::Relaxed) + now
}

/// Number of CPUs sleeping without a tick.
pub fn tickless_cpus() -> usize {
    (1..count()).filter(|&i| { let c = cpu(i); c.online.load(Ordering::Relaxed) && c.tickless_since.load(Ordering::Relaxed) != 0 }).count()
}

/// Account one timer tick on this CPU.
pub fn account_tick() {
    let c = this();
    let n = if c.id == 0 { crate::drivers::power::step() } else { 1 };
    if (c.idle_ticks.load(Ordering::Relaxed) + c.busy_ticks.load(Ordering::Relaxed)) & 1023 == 0 {
        super::tsc::watch();
        if c.id == 0 { super::tsc::tell(); }
    }
    if c.current.load(Ordering::Relaxed) == 0 { c.idle_ticks.fetch_add(n, Ordering::Relaxed); } else { c.busy_ticks.fetch_add(n, Ordering::Relaxed); }
}

/// /sys/devices/system/cpu/{online,possible,present,cpuN} (glibc's get_nprocs
/// and many runtimes, Java's among them, read these).
fn publish_sysfs() {
    use crate::fs::vfs::{self, Kind};
    let n = count();
    let range = if n > 1 { alloc::format!("0-{}\n", n - 1) } else { alloc::string::String::from("0\n") };
    crate::syscall::numa::processors(n);
    let base = "/sys/devices/system/cpu";
    let _ = vfs::mkdir_p(base, 0o755, 0, 0);
    for f in ["online", "possible", "present"] {
        let p = alloc::format!("{}/{}", base, f);
        let _ = vfs::unlink(&p, false);
        let _ = vfs::create(&p, Kind::File(range.clone().into_bytes()), 0o444, 0, 0);
    }
    let _ = vfs::mkdir_p(&alloc::format!("{}/vulnerabilities", base), 0o755, 0, 0);
    for f in super::spec::NAMES {
        let p = alloc::format!("{}/vulnerabilities/{}", base, f);
        let _ = vfs::unlink(&p, false);
        let _ = vfs::create(&p, Kind::File((super::spec::report(f) + "\n").into_bytes()), 0o444, 0, 0);
    }
    for i in 0..n {
        let d = alloc::format!("{}/cpu{}", base, i);
        let _ = vfs::mkdir_p(&d, 0o755, 0, 0);
        let p = alloc::format!("{}/online", d);
        let _ = vfs::unlink(&p, false);
        let _ = vfs::create(&p, Kind::File(alloc::vec::Vec::from(&b"1\n"[..])), 0o444, 0, 0);
        #[cfg(target_arch = "aarch64")]
        {
            let _ = vfs::mkdir_p(&alloc::format!("{}/regs/identification", d), 0o755, 0, 0);
            let v = super::cpu::KIND[i].load(core::sync::atomic::Ordering::Relaxed);
            let _ = vfs::create(&alloc::format!("{}/regs/identification/midr_el1", d), Kind::File(alloc::format!("{:#018x}\n", v).into_bytes()), 0o444, 0, 0);
        }
    }
}
