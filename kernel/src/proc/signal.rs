//! POSIX signals with Linux x86_64 ABI: rt_sigaction, masks, alternate
//! stacks, rt_sigframe construction and rt_sigreturn.
use super::{exit_group_locked, Process, PROCS};
use crate::arch::idt::TrapFrame;
use alloc::collections::BTreeMap;
use alloc::vec::Vec;

pub const SIGKILL: u32 = 9;
pub const SIGSEGV: u32 = 11;
pub const SIGSTOP: u32 = 19;
pub const SA_SIGINFO: u64 = 4;
pub const SA_RESTORER: u64 = 0x0400_0000;
pub const SA_ONSTACK: u64 = 0x0800_0000;
pub const SA_RESTART: u64 = 0x1000_0000;
pub const SA_NODEFER: u64 = 0x4000_0000;
pub const SA_RESETHAND: u64 = 0x8000_0000;
const SIG_DFL: u64 = 0;
const SIG_IGN: u64 = 1;

#[derive(Clone, Copy, Default)]
#[repr(C)]
pub struct SigAction { pub handler: u64, pub flags: u64, pub restorer: u64, pub mask: u64 }

/// siginfo of a queued signal: `f` is what follows the 16-byte head in the
/// 64-bit structure (pid and uid, then value, status or address).
#[derive(Clone, Copy, Default)]
pub struct Info { pub sig: u32, pub errno: i32, pub code: i32, pub f: [u64; 4] }

pub const SI_USER: i32 = 0;
pub const SI_KERNEL: i32 = 0x80;
pub const SI_QUEUE: i32 = -1;
pub const SI_TIMER: i32 = -2;
pub const SI_TKILL: i32 = -6;
/// Queued signals one task can have (RLIMIT_SIGPENDING is per user; this is
/// what keeps the kernel's memory safe)
const QUEUE_MAX: usize = 4096;

impl Info {
    pub fn new(sig: u32, code: i32) -> Self { Info { sig, errno: 0, code, f: [0; 4] } }
    /// Sent by a program (kill, tgkill, sigqueue).
    pub fn from(sig: u32, code: i32, pid: u32, uid: u32, value: u64) -> Self { Info { sig, errno: 0, code, f: [pid as u64 | (uid as u64) << 32, value, 0, 0] } }
    /// SIGCHLD: how child `pid` ended (`status` as wait4 tells it), stopped
    /// or went on.
    pub fn child(sig: u32, pid: u32, uid: u32, status: i32, cpu_ms: u64) -> Self {
        let (code, v) = child_code(status);
        Info { sig, errno: 0, code, f: [pid as u64 | (uid as u64) << 32, v as u32 as u64, cpu_ms / 10, 0] }
    }
    /// The structure for a program in process namespace `ns`: who sent it has
    /// another number there.
    pub fn seen(&self, ns: &super::ns::PidNsRef) -> [u8; 128] {
        let who = if self.sig == SIGCHLD && self.code > 0 { self.code != SI_KERNEL } else { self.code <= 0 && self.code != SI_TIMER };
        if ns.is_none() || !who { return self.bytes(); }
        let mut i = *self;
        i.f[0] = i.f[0] & !0xffff_ffff | super::ns::inner(ns, i.f[0] as u32) as u64;
        i.bytes()
    }
    pub fn bytes(&self) -> [u8; 128] {
        let mut b = [0u8; 128];
        b[0..4].copy_from_slice(&self.sig.to_le_bytes());
        b[4..8].copy_from_slice(&self.errno.to_le_bytes());
        b[8..12].copy_from_slice(&self.code.to_le_bytes());
        for (i, v) in self.f.iter().enumerate() { b[16 + 8 * i..24 + 8 * i].copy_from_slice(&v.to_le_bytes()); }
        b
    }
}

/// si_code and si_status of a wait status.
pub fn child_code(st: i32) -> (i32, i32) {
    if st == 0xffff { (6, SIGCONT as i32) } else if st & 0xff == 0x7f { (5, st >> 8 & 0xff) }
    else if st & 0x7f == 0 { (1, st >> 8 & 0xff) } else if st & 0x80 != 0 { (3, st & 0x7f) } else { (2, st & 0x7f) }
}

pub const SIGCHLD: u32 = 17;
pub const SIGCONT: u32 = 18;
pub const SIGTTIN: u32 = 21;
pub const SIGTTOU: u32 = 22;
pub const SIGSYS: u32 = 31;
pub const SA_NOCLDSTOP: u64 = 1;
pub const SA_NOCLDWAIT: u64 = 2;
const STOPS: u64 = 0b1111 << 18; // SIGSTOP, SIGTSTP, SIGTTIN, SIGTTOU

#[derive(Clone)]
pub struct SigState {
    pub actions: [SigAction; 65],
    pub mask: u64,
    pub pending: u64,
    /// what is known about the pending ones; real-time signals once for
    /// every time they were sent
    pub queue: Vec<Info>,
    pub alt_sp: u64,
    pub alt_size: u64,
    pub alt_flags: u32,
    /// fault info for synchronous SIGSEGV/SIGBUS
    pub fault_addr: u64,
    /// mask to go back to after a wait with another one (`wait_with`)
    pub saved_mask: Option<u64>,
    /// what sigtimedwait waits for: it is for the call, not for a handler
    pub awaited: u64,
}

#[derive(PartialEq)]
enum Default { Term, Core, Ignore, Stop }

fn default_action(sig: u32) -> Default {
    match sig {
        17 | 18 | 23 | 28 => Default::Ignore,
        19 | 20 | 21 | 22 => Default::Stop,
        3 | 4 | 5 | 6 | 7 | 8 | 11 | 24 | 25 | 31 => Default::Core,
        _ => Default::Term,
    }
}

impl SigState {
    pub fn new() -> Self { SigState { actions: [SigAction::default(); 65], mask: 0, pending: 0, queue: Vec::new(), alt_sp: 0, alt_size: 0, alt_flags: 2, fault_addr: 0, saved_mask: None, awaited: 0 } }
    /// fork/clone: handlers and mask are inherited, pending signals are not.
    /// The alternate stack is not either by one that runs in the same memory
    /// at the same time (`beside`): two handlers would write over each other.
    pub fn inherit(&self, beside: bool) -> Self {
        let mut s = self.clone();
        s.pending = 0; s.queue.clear(); s.awaited = 0;
        if beside { s.alt_sp = 0; s.alt_size = 0; s.alt_flags = 2; }
        s
    }
    /// One of the pending signals is delivered.
    pub fn take(&mut self, sig: u32) -> Info {
        let i = self.queue.iter().position(|q| q.sig == sig).map(|i| self.queue.remove(i));
        if !self.queue.iter().any(|q| q.sig == sig) { self.pending &= !(1u64 << (sig - 1)); }
        i.unwrap_or(Info::new(sig, SI_USER))
    }
    /// Pending signals are forgotten.
    pub fn discard(&mut self, bits: u64) {
        if self.pending & bits == 0 { return; }
        self.pending &= !bits;
        self.queue.retain(|q| bits & 1u64 << (q.sig - 1) == 0);
    }
    /// execve: caught signals are reset to default, ignored stay ignored.
    /// What has a handler does the usual again; what is ignored stays so.
    pub fn forget_handlers(&mut self) { for a in self.actions.iter_mut() { if a.handler != SIG_IGN { *a = SigAction::default(); } } }
    pub fn exec_reset(&mut self) {
        self.forget_handlers();
        self.alt_sp = 0; self.alt_size = 0; self.alt_flags = 2;
    }
    pub fn deliverable(&self) -> u64 {
        let unblockable = (1u64 << (SIGKILL - 1)) | (1u64 << (SIGSTOP - 1));
        self.pending & (!self.mask | unblockable)
    }
    /// Another mask while a call waits (sigsuspend, ppoll). The call may be
    /// restarted: the mask to go back to is the one of the first time.
    pub fn wait_with(&mut self, mask: u64) {
        if self.saved_mask.is_none() { self.saved_mask = Some(self.mask); }
        self.mask = mask;
    }
    /// Will `deliver` run a handler or end the process now?
    pub fn acts(&self) -> bool {
        let d = self.deliverable();
        (1..=64).any(|s| d & (1u64 << (s - 1)) != 0 && {
            let h = self.actions[s as usize].handler;
            h != SIG_IGN && (h != SIG_DFL || !matches!(default_action(s), Default::Ignore | Default::Stop))
        })
    }
}

/// A new action discards what is pending if it ignores the signal, also
/// by default (POSIX).
pub fn action_ignores(sig: u32, handler: u64) -> bool { handler == SIG_IGN || handler == SIG_DFL && default_action(sig) == Default::Ignore }

/// Queue `sig` for thread group / task `pid`.
pub fn send_locked(procs: &mut BTreeMap<u32, Process>, pid: u32, sig: u32) -> bool { send_info(procs, pid, Info::new(sig, SI_KERNEL)) }

/// The thread that takes a signal sent to its process: the first one that has
/// not blocked it or waits for it, else the first one that lives.
pub fn receiver(procs: &BTreeMap<u32, Process>, tgid: u32, sig: u32) -> u32 {
    let bit = 1u64 << (sig.max(1) - 1);
    let lives = |q: &&Process| !matches!(q.state, super::State::Zombie(_)) && q.done.is_none();
    // (sigwait takes one that is blocked)
    let takes = |q: &Process| q.sig.mask & bit == 0 || matches!(q.state, super::State::Blocked(super::Block::Signal(set, _)) if set & bit != 0);
    if procs.get(&tgid).as_ref().is_some_and(|q| lives(q) && takes(q)) { return tgid; }
    // (threads have higher numbers than the first one, unless they wrapped)
    let mut any = None;
    for q in procs.values().filter(|q| q.tgid == tgid).filter(lives) {
        if takes(q) { return q.pid; }
        any = any.or(Some(q.pid));
    }
    if procs.get(&tgid).as_ref().is_some_and(lives) { tgid } else { any.unwrap_or(tgid) }
}

/// Send a signal to a process.
pub fn send_group(procs: &mut BTreeMap<u32, Process>, tgid: u32, info: Info) -> bool { let to = receiver(procs, tgid, info.sig); send_info(procs, to, info) }

/// The parent of `tgid` hears that it stopped (`status` 0x7f, signal) or went
/// on (0xffff), unless it does not want to.
fn tell_parent(procs: &mut BTreeMap<u32, Process>, tgid: u32, status: i32) {
    let Some(l) = procs.get_mut(&tgid) else { return };
    l.report = status;
    let (parent, uid, ms) = (l.ppid, l.uid, l.cpu_us / 1000);
    if procs.get(&parent).is_none_or(|p| p.sig.actions[SIGCHLD as usize].flags & SA_NOCLDSTOP != 0) { return; }
    send_group(procs, parent, Info::child(SIGCHLD, tgid, uid, status, ms));
}

/// Job control: every thread of the process stops, wherever it is.
fn stop_group(procs: &mut BTreeMap<u32, Process>, tgid: u32, sig: u32) {
    for p in procs.values_mut() { if p.tgid == tgid && p.trace.is_none() && !matches!(p.state, super::State::Zombie(_)) { p.stop = sig as u8; super::nudge(p); } }
    if crate::ptrace::any() {
        let traced: Vec<u32> = procs.values().filter(|p| p.tgid == tgid && p.trace.is_some() && !matches!(p.state, super::State::Zombie(_))).map(|p| p.pid).collect();
        for t in traced { crate::ptrace::group_stop(procs, t, sig); }
        // (a tracer that is the parent has heard already)
        if procs.get(&tgid).is_some_and(|p| crate::ptrace::tracer(p) == p.ppid && p.ppid != 0) { return; }
    }
    tell_parent(procs, tgid, (sig as i32) << 8 | 0x7f);
}

/// SIGCONT, whatever the program does with it: the process goes on.
fn continue_group(procs: &mut BTreeMap<u32, Process>, tgid: u32) {
    let mut stopped = false;
    for p in procs.values_mut() {
        if p.tgid != tgid { continue; }
        p.sig.discard(STOPS);
        stopped |= p.stop != 0;
        p.stop = 0;
        super::mark(p.pid);
        crate::ptrace::group_continue(p);
    }
    if stopped { tell_parent(procs, tgid, 0xffff); super::event(); }
}

/// A process group nobody can continue: no member has its parent in another
/// group of the session. The keys that stop do nothing to it (POSIX).
pub fn orphaned(procs: &BTreeMap<u32, Process>, pgid: u32) -> bool {
    !procs.values().any(|q| q.pgid == pgid && q.is_leader() && !matches!(q.state, super::State::Zombie(_))
        && procs.get(&q.ppid).is_some_and(|p| p.pgid != pgid && p.sid == q.sid))
}

/// Queue a signal for task `pid`.
pub fn send_info(procs: &mut BTreeMap<u32, Process>, pid: u32, info: Info) -> bool {
    let sig = info.sig;
    if sig == 0 || sig > 64 { return procs.contains_key(&pid); }
    // the first thread may have ended before the others
    let pid = match procs.get(&pid) { Some(p) if p.done.is_some() => receiver(procs, p.tgid, sig), _ => pid };
    let Some(p) = procs.get_mut(&pid) else { return false };
    if matches!(p.state, super::State::Zombie(_)) || p.kthread { return true; }
    let tgid = p.tgid;
    if sig == SIGCONT { continue_group(procs, tgid); }
    else if STOPS & 1u64 << (sig - 1) != 0 { for q in procs.values_mut() { if q.tgid == tgid { q.sig.discard(1 << (SIGCONT - 1)); } } }
    let Some(p) = procs.get_mut(&pid) else { return false };
    if sig == SIGKILL {
        let tgid = p.tgid;
        exit_group_locked(procs, tgid, sig as i32);
        return true;
    }
    let act = p.sig.actions[sig as usize];
    // a blocked signal is queued even if ignored (Linux's sig_ignored): the
    // handler may change, sigwait or a signalfd reads it (bwrap's SIGCHLD,
    // PostgreSQL wakes itself with SIGURG)
    // (a tracer wants to see them all)
    let blocked = sig != SIGSTOP && p.sig.mask & (1u64 << (sig - 1)) != 0 || p.trace.is_some();
    if !blocked {
        if act.handler == SIG_IGN { return true; }
        if act.handler == SIG_DFL && default_action(sig) == Default::Ignore { return true; }
        // the first process of a namespace gets only what it handles
        if act.handler == SIG_DFL && sig != SIGSTOP && super::ns::is_init(p) { return true; }
    }
    let bit = 1u64 << (sig - 1);
    // an ordinary signal is pending once, with what was said first
    if (p.sig.pending & bit == 0 || sig >= 32) && p.sig.queue.len() < QUEUE_MAX { p.sig.queue.push(info); }
    let new = p.sig.pending & bit == 0;
    p.sig.pending |= bit;
    super::mark(p.pid);
    if new && !blocked { super::nudge(p); }
    crate::fs::anonfd::signal_sent(tgid, sig);
    true
}

/// A signal was consumed through a signalfd: drop it from every thread of
/// the group.
pub fn clear_group_pending(tgid: u32, bit: u64) {
    let mut procs = PROCS.lock();
    for p in procs.values_mut() { if p.tgid == tgid { p.sig.discard(bit); } }
}

/// Take a pending signal of the current process out of whichever thread has
/// it (signalfd); the second value says that there are more of it.
pub fn take_group(tgid: u32, sig: u32) -> (Info, bool) {
    let mut procs = PROCS.lock();
    let bit = 1u64 << (sig - 1);
    let mut info = None;
    let mut more = false;
    for p in procs.values_mut().filter(|p| p.tgid == tgid) {
        if info.is_none() && p.sig.pending & bit != 0 { let mut i = p.sig.take(sig); super::timers::taken(tgid, &mut i); info = Some(i); }
        more |= p.sig.pending & bit != 0;
    }
    (info.unwrap_or(Info::new(sig, SI_USER)), more)
}

/// A signal for the current thread caused by what it just did, which it must
/// not miss (SIGSYS of a filter): blocked or ignored, it ends the process.
pub fn force(info: Info) {
    let mut procs = PROCS.lock();
    let Some(p) = procs.get_mut(&super::current_pid()) else { return };
    let bit = 1u64 << (info.sig - 1);
    if p.sig.mask & bit != 0 || p.sig.actions[info.sig as usize].handler == SIG_IGN {
        p.sig.mask &= !bit;
        p.sig.actions[info.sig as usize] = SigAction::default();
    }
    p.sig.queue.push(info);
    p.sig.pending |= bit;
    super::mark(p.pid);
}

pub fn send(pid: u32, sig: u32) -> bool { let mut procs = PROCS.lock(); send_locked(&mut procs, pid, sig) }

/// Synchronous fault signal for the current task (page fault, #GP, ...).
/// Returns false when the task has no handler (caller kills it with a log).
pub fn fault_signal(sig: u32, addr: u64, code: i32) -> bool {
    let mut procs = PROCS.lock();
    let Some(p) = procs.get_mut(&super::current_pid()) else { return false };
    let act = p.sig.actions[sig as usize];
    let blocked = p.sig.mask & (1u64 << (sig - 1)) != 0;
    if p.trace.is_some() {
        // the tracer first: a breakpoint, a step, a crash
        if blocked || act.handler == SIG_IGN { p.sig.mask &= !(1u64 << (sig - 1)); p.sig.actions[sig as usize] = SigAction::default(); }
    } else if act.handler <= SIG_IGN || blocked { return false; }
    p.sig.discard(1u64 << (sig - 1));
    p.sig.pending |= 1u64 << (sig - 1);
    // `code`: SEGV_MAPERR, SEGV_ACCERR or SI_KERNEL (a general protection fault has
    // no address); BUS_ADRALN, FPE_INTDIV, ILL_ILLOPC: all 1
    // (broken memory: how much of it, a page)
    p.sig.queue.push(Info { sig, errno: 0, code: if sig == 5 && crate::ptrace::stepping(p) { 2 } else { code }, f: [addr, if sig == 7 && code == 4 { 12 } else { 0 }, 0, 0] });
    p.sig.fault_addr = addr;
    true
}

/// The signal frame of the current task cannot be read: SIGSEGV, to its
/// handler if it has one, else the end of the process.
pub fn bad_frame() {
    if fault_signal(SIGSEGV, 0, SI_KERNEL) { return; }
    let dumped = super::coredump::dump(&Info { sig: SIGSEGV, errno: 0, code: SI_KERNEL, f: [0; 4] });
    let mut procs = PROCS.lock();
    let pid = super::current_pid();
    let Some(p) = procs.get(&pid) else { return };
    let tgid = p.tgid;
    crate::klog!("{}[{}]: bad frame in sigreturn - killed", p.name, pid);
    exit_group_locked(&mut procs, tgid, SIGSEGV as i32 | (dumped as i32) << 7);
}

/// Deliver one pending signal to the current task if it is about to return
/// to user mode. Called at the very end of trap handling. False: the task
/// ended or stopped, another one has to run.
pub fn deliver(tf: &mut TrapFrame) -> bool {
    let (space, frame, was) = match next(tf) { Next::Go => return true, Next::Stay => return false, Next::Handler(s, f, w) => (s, f, w) };
    // The process table is no longer locked: the stack may be in memory that
    // has to be fetched, from the disk or by the driver of a device. Nobody
    // else touches this task meanwhile, but it can be told to end.
    let there = !frame.is_empty() && frame.iter().all(|(at, b)| space.write(*at, b));
    // fresh FPU state for the handler (without its frame the program's own
    // stays: it is still to be saved)
    if there { super::fxrstor_from(&super::fresh_fpu()); }
    if there && !super::kill_pending() { return true; }
    super::deferred_exit();
    if there { return false; }
    // no place for the frame: SIGSEGV instead, if the program has a handler
    if was.1 != SIGSEGV {
        *tf = was.0;
        super::with_current(|p| (p.sig.mask, p.sig.saved_mask) = (was.2, was.3));
        if fault_signal(SIGSEGV, 0, SI_KERNEL) { return deliver(tf); }
    }
    let mut procs = PROCS.lock();
    let pid = super::current_pid();
    let Some(p) = procs.get(&pid) else { return false };
    if matches!(p.state, super::State::Zombie(_)) { return false; }
    let tgid = p.tgid;
    crate::klog!("{}[{}]: cannot build signal frame - killed", p.name, pid);
    exit_group_locked(&mut procs, tgid, SIGSEGV as i32);
    false
}

/// Pieces of a program's stack that are to be written.
pub type Frame = alloc::vec::Vec<(u64, alloc::vec::Vec<u8>)>;

enum Next {
    /// back to the program
    Go,
    /// not back to it: it ended or stopped
    Stay,
    /// into a handler, when its frame is on the stack
    /// (and what was before, with the signal, if there is no place for it)
    Handler(alloc::sync::Arc<crate::mm::paging::AddressSpace>, Frame, alloc::boxed::Box<(TrapFrame, u32, u64, Option<u64>)>),
}

/// What the pending signals of the current task lead to. For a handler `tf`
/// is set up already.
fn next(tf: &mut TrapFrame) -> Next {
    let mut procs = PROCS.lock();
    let pid = super::current_pid();
    let Some(p) = procs.get_mut(&pid) else { return Next::Go };
    if p.stop != 0 && p.kill.is_none() { return Next::Stay; }
    let interrupted = core::mem::replace(&mut p.interrupted, false);
    loop {
        if crate::ptrace::pause(&mut procs, pid, interrupted) {
            if let Some(p) = procs.get_mut(&pid) { p.interrupted = interrupted; }
            tf.step(false); // a single step is over
            return Next::Stay;
        }
        let Some(p) = procs.get_mut(&pid) else { return Next::Go };
        let injected = crate::ptrace::injected(p);
        let d = p.sig.deliverable() & !p.sig.awaited;
        if d == 0 && injected.is_none() { return Next::Go; }
        // what the thread did itself comes first
        const SYNC: u64 = 1 << 3 | 1 << 4 | 1 << 6 | 1 << 7 | 1 << 10 | 1 << 30;
        let sig = if d & SYNC != 0 { d & SYNC } else { d }.trailing_zeros().min(63) + 1;
        let info = match injected {
            Some(i) => i,
            None => {
                let mut i = p.sig.take(sig);
                super::timers::taken(p.tgid, &mut i);
                if crate::ptrace::any() && crate::ptrace::signalled(&mut procs, pid, i) {
                    if let Some(p) = procs.get_mut(&pid) { p.interrupted = interrupted; }
                    tf.step(false);
                    return Next::Stay;
                }
                i
            }
        };
        let sig = info.sig;
        let Some(p) = procs.get_mut(&pid) else { return Next::Go };
        let act = p.sig.actions[sig as usize];
        if act.handler == SIG_IGN { continue; }
        if act.handler == SIG_DFL {
            match default_action(sig) {
                Default::Ignore => continue,
                Default::Stop => {
                    let (tgid, pgid) = (p.tgid, p.pgid);
                    if tgid == 1 || sig != SIGSTOP && orphaned(&procs, pgid) { continue; }
                    // (a call it was in the middle of goes on after SIGCONT)
                    if let Some(p) = procs.get_mut(&pid) { p.interrupted = interrupted; }
                    stop_group(&mut procs, tgid, sig);
                    return Next::Stay;
                }
                d => {
                    let tgid = p.tgid;
                    let name = p.name.clone();
                    if sig == SIGSEGV || d == Default::Core && sig != 3 && sig != 6 {
                        crate::klog!("{}[{}]: terminated by signal {}", name, pid, sig);
                    }
                    let mut st = sig as i32;
                    if d == Default::Core { drop(procs); if super::coredump::dump(&info) { st |= 0x80; } procs = PROCS.lock(); }
                    exit_group_locked(&mut procs, tgid, st);
                    return Next::Stay;
                }
            }
        }
        if crate::arch::user::NEEDS_RESTORER && (act.flags & SA_RESTORER == 0 || act.restorer == 0) {
            let tgid = p.tgid;
            exit_group_locked(&mut procs, tgid, sig as i32);
            return Next::Stay;
        }
        if interrupted {
            // (a wait for a time that was given from its start on would begin
            // anew: futex, sockets with a timeout)
            let timed = p.deadline != 0 && !(if p.c32.on { matches!(tf.nr(), 279 | 280 | 418 | 419) } else { matches!(tf.nr(), 242 | 243) });
            p.deadline = 0;
            // (the rest of a sleep had nowhere to go: EFAULT)
            let ends = if p.rem == u64::MAX { -14i64 } else { -4 };
            p.rem = 0;
            p.by_clock = 0;
            p.waited = false;
            p.opening = None;
            let in_suspend = p.sig.saved_mask.is_some();
            // signal(7): waits that never restart, whatever the handler asks for
            // (poll, select, nanosleep, epoll, sigtimedwait, semop, msgrcv, msgsnd)
            let never = timed || if p.c32.on { matches!(tf.nr(), 29 | 142 | 162 | 168 | 177 | 256 | 267 | 308 | 309 | 319 | 407 | 413 | 414 | 421) }
                else { matches!(tf.nr(), 7 | 23 | 34 | 35 | 65 | 69 | 70 | 128 | 220 | 230 | 232 | 270 | 271 | 281 | 441) };
            // (io_uring_enter: what it submitted counts, not that it could not wait)
            let sent = p.uring.entered.take().filter(|_| tf.nr() == 426).map(|n| n as u64);
            if sent.is_some() || act.flags & SA_RESTART == 0 || in_suspend || never { tf.go_on(); tf.set_ret(sent.filter(|n| *n != 0).unwrap_or(ends as u64)); } // EINTR
        }
        let Some(space) = p.space.clone() else { return Next::Go };
        p.sig.awaited = 0;
        let was = alloc::boxed::Box::new((*tf, sig, p.sig.mask, p.sig.saved_mask));
        // (none: there is no such place)
        let frame = crate::arch::user::build(p, tf, &space, sig, act, &info);
        p.sig.mask |= act.mask;
        if act.flags & SA_NODEFER == 0 { p.sig.mask |= 1u64 << (sig - 1); }
        p.sig.mask &= !UNMASKABLE;
        if act.flags & SA_RESETHAND != 0 { p.sig.actions[sig as usize].handler = SIG_DFL; }
        p.sig.fault_addr = 0;
        if p.sig.alt_flags & AUTODISARM != 0 { p.sig.alt_sp = 0; p.sig.alt_size = 0; p.sig.alt_flags = 2; }
        return Next::Handler(space, frame, was);
    }
}
const UNMASKABLE: u64 = 1 << (SIGKILL - 1) | 1 << (SIGSTOP - 1);

/// Where the frame of a handler goes: below what the program has on its stack,
/// (and what it keeps under it) or on the other one it named. And is it on
/// that one already?
pub fn stack_for(p: &Process, tf: &TrapFrame, act: SigAction, red_zone: u64) -> (u64, bool) {
    let sp = tf.rsp;
    let on_alt = p.sig.alt_size != 0 && p.sig.alt_flags & AUTODISARM == 0 && sp >= p.sig.alt_sp && sp < p.sig.alt_sp + p.sig.alt_size;
    if act.flags & SA_ONSTACK != 0 && p.sig.alt_size != 0 && p.sig.alt_flags & 2 == 0 && !on_alt { (p.sig.alt_sp + p.sig.alt_size, on_alt) } else { (sp.wrapping_sub(red_zone), on_alt) }
}

/// SS_AUTODISARM of sigaltstack: the stack is given back when a handler starts.
pub const AUTODISARM: u32 = 1 << 31;
/// ... and the other stack is the one its frame names.
pub fn alt_back(sp: u64, flags: u32, size: u64) {
    if !matches!(flags & !AUTODISARM, 0 | 1 | 2) || flags & 2 == 0 && size < 2048 { return; }
    super::with_current(|p| if flags & 2 != 0 { (p.sig.alt_sp, p.sig.alt_size, p.sig.alt_flags) = (0, 0, 2); } else { (p.sig.alt_sp, p.sig.alt_size, p.sig.alt_flags) = (sp, size, flags & AUTODISARM); });
}

/// May one more signal with a value wait for `pid`? (RLIMIT_SIGPENDING counts
/// those of its user. An ordinary one, and those of kill, always may: at worst
/// nobody knows who sent it.)
pub fn room(procs: &BTreeMap<u32, Process>, pid: u32, i: &Info) -> bool {
    if i.sig < 32 || i.code == SI_USER || i.code == SI_KERNEL { return true; }
    let Some(p) = procs.get(&pid) else { return true };
    p.sig.queue.len() < QUEUE_MAX && procs.values().filter(|q| q.ruid == p.ruid).map(|q| q.sig.queue.len() as u64).sum::<u64>() < p.limits[11].0
}

/// A handler has returned: what was blocked before is again.
pub fn unblock(mask: u64) { super::with_current(|p| p.sig.mask = mask & !UNMASKABLE); }
