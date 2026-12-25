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
    pub fn new() -> Self { SigState { actions: [SigAction::default(); 65], mask: 0, pending: 0, queue: Vec::new(), alt_sp: 0, alt_size: 0, alt_flags: 2, fault_addr: 0, saved_mask: None } }
    /// fork/clone: handlers and mask are inherited, pending signals are not.
    /// The alternate stack is not either by one that runs in the same memory
    /// at the same time (`beside`): two handlers would write over each other.
    pub fn inherit(&self, beside: bool) -> Self {
        let mut s = self.clone();
        s.pending = 0; s.queue.clear();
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
    pub fn exec_reset(&mut self) {
        for a in self.actions.iter_mut() { if a.handler != SIG_IGN { *a = SigAction::default(); } }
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
/// not blocked it, else the first one that lives.
pub fn receiver(procs: &BTreeMap<u32, Process>, tgid: u32, sig: u32) -> u32 {
    let bit = 1u64 << (sig.max(1) - 1);
    let lives = |q: &&Process| !matches!(q.state, super::State::Zombie(_)) && q.done.is_none();
    if procs.get(&tgid).as_ref().is_some_and(|q| lives(q) && q.sig.mask & bit == 0) { return tgid; }
    // (threads have higher numbers than the first one, unless they wrapped)
    let mut any = None;
    for q in procs.values().filter(|q| q.tgid == tgid).filter(lives) {
        if q.sig.mask & bit == 0 { return q.pid; }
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
    for p in procs.values_mut() { if p.tgid == tgid && p.trace.is_none() && !matches!(p.state, super::State::Zombie(_)) { p.stop = sig as u8; } }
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
    p.sig.pending |= bit;
    super::mark(p.pid);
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
        if info.is_none() && p.sig.pending & bit != 0 { info = Some(p.sig.take(sig)); }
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
    p.sig.queue.push(Info { sig, errno: 0, code: if sig == 5 && crate::ptrace::stepping(p) { 2 } else { code }, f: [addr, 0, 0, 0] });
    p.sig.fault_addr = addr;
    true
}

/// The signal frame of the current task cannot be read: SIGSEGV, to its
/// handler if it has one, else the end of the process.
fn bad_frame() {
    if fault_signal(SIGSEGV, 0, SI_KERNEL) { return; }
    let mut procs = PROCS.lock();
    let pid = super::current_pid();
    let Some(p) = procs.get(&pid) else { return };
    let tgid = p.tgid;
    crate::klog!("{}[{}]: bad frame in sigreturn - killed", p.name, pid);
    exit_group_locked(&mut procs, tgid, SIGSEGV as i32 | 0x80);
}

const FRAME_SIZE: u64 = 8 + 304 + 128;
/// uc_flags: the SS slot of the context is valid, and is to be restored even
/// for 64-bit code (Linux's UC_SIGCONTEXT_SS, UC_STRICT_RESTORE_SS)
const UC_SIGCONTEXT_SS: u64 = 2;
const UC_STRICT_RESTORE_SS: u64 = 4;

/// Deliver one pending signal to the current task if it is about to return
/// to user mode. Called at the very end of trap handling. False: the task
/// ended or stopped, another one has to run.
pub fn deliver(tf: &mut TrapFrame) -> bool {
    let mut procs = PROCS.lock();
    let pid = super::current_pid();
    let Some(p) = procs.get_mut(&pid) else { return true };
    if p.stop != 0 && p.kill.is_none() { return false; }
    let interrupted = core::mem::replace(&mut p.interrupted, false);
    loop {
        if crate::ptrace::pause(&mut procs, pid, interrupted) {
            if let Some(p) = procs.get_mut(&pid) { p.interrupted = interrupted; }
            tf.rflags &= !0x100; // a single step is over
            return false;
        }
        let Some(p) = procs.get_mut(&pid) else { return true };
        let injected = crate::ptrace::injected(p);
        let d = p.sig.deliverable();
        if d == 0 && injected.is_none() { return true; }
        // what the thread did itself comes first
        const SYNC: u64 = 1 << 3 | 1 << 4 | 1 << 6 | 1 << 7 | 1 << 10 | 1 << 30;
        let sig = if d & SYNC != 0 { d & SYNC } else { d }.trailing_zeros().min(63) + 1;
        let info = match injected {
            Some(i) => i,
            None => {
                let i = p.sig.take(sig);
                if crate::ptrace::any() && crate::ptrace::signalled(&mut procs, pid, i) {
                    if let Some(p) = procs.get_mut(&pid) { p.interrupted = interrupted; }
                    tf.rflags &= !0x100;
                    return false;
                }
                i
            }
        };
        let sig = info.sig;
        let Some(p) = procs.get_mut(&pid) else { return true };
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
                    return false;
                }
                d => {
                    let tgid = p.tgid;
                    let name = p.name.clone();
                    if sig == SIGSEGV || d == Default::Core && sig != 3 && sig != 6 {
                        crate::klog!("{}[{}]: terminated by signal {}", name, pid, sig);
                    }
                    let st = sig as i32 | if d == Default::Core { 0x80 } else { 0 };
                    exit_group_locked(&mut procs, tgid, st);
                    return false;
                }
            }
        }
        if act.flags & SA_RESTORER == 0 || act.restorer == 0 {
            let tgid = p.tgid;
            exit_group_locked(&mut procs, tgid, sig as i32);
            return false;
        }
        if interrupted {
            p.deadline = 0;
            p.opening = None;
            let in_suspend = p.sig.saved_mask.is_some();
            // signal(7): waits that never restart, whatever the handler asks for
            // (poll, select, nanosleep, epoll, sigtimedwait, semop, msgrcv, msgsnd)
            let never = !p.c32.on && matches!(tf.rax, 7 | 23 | 35 | 65 | 69 | 70 | 128 | 220 | 230 | 232 | 270 | 271 | 281 | 441);
            // (io_uring_enter: what it submitted counts, not that it could not wait)
            let sent = p.uring.entered.take().filter(|_| tf.rax == 426).map(|n| n as u64);
            if sent.is_some() || act.flags & SA_RESTART == 0 || in_suspend || never { tf.rip += 2; tf.rax = sent.filter(|n| *n != 0).unwrap_or((-4i64) as u64); } // EINTR
        }
        let Some(space) = p.space.clone() else { return true };
        if p.c32.on {
            if !frame32(p, tf, &space, sig, act, &info) {
                let tgid = p.tgid;
                crate::klog!("{}[{}]: cannot build signal frame - killed", p.name, pid);
                exit_group_locked(&mut procs, tgid, SIGSEGV as i32);
                return false;
            }
            return true;
        }
        // pick the stack
        let mut sp = tf.rsp;
        let on_alt = p.sig.alt_size != 0 && sp >= p.sig.alt_sp && sp < p.sig.alt_sp + p.sig.alt_size;
        if act.flags & SA_ONSTACK != 0 && p.sig.alt_size != 0 && p.sig.alt_flags & 2 == 0 && !on_alt {
            sp = p.sig.alt_sp + p.sig.alt_size;
        } else {
            sp -= 128; // red zone
        }
        let fsz = super::fpu_size() as u64;
        sp -= fsz + 4; // and FP_XSTATE_MAGIC2
        sp &= !63;
        let fp_addr = sp;
        sp -= FRAME_SIZE;
        sp = (sp & !15) - 8;
        let frame = sp;
        let uc = frame + 8;
        let info_at = uc + 304;

        let mut fpu = super::Fpu::zeroed();
        super::fxsave_current(&mut fpu);
        if super::xsave_on() {
            // Linux's fpstate software area: tells libc an XSAVE image follows
            let sw = 464;
            fpu.0[sw..sw + 4].copy_from_slice(&0x46505853u32.to_le_bytes()); // FP_XSTATE_MAGIC1
            fpu.0[sw + 4..sw + 8].copy_from_slice(&((fsz + 4) as u32).to_le_bytes()); // extended_size
            fpu.0[sw + 8..sw + 16].copy_from_slice(&super::xcr0().to_le_bytes());
            fpu.0[sw + 16..sw + 20].copy_from_slice(&(fsz as u32).to_le_bytes()); // xstate_size
        }
        let mut buf = [0u8; FRAME_SIZE as usize];
        let w = |b: &mut [u8], off: usize, v: u64| b[off..off + 8].copy_from_slice(&v.to_le_bytes());
        w(&mut buf, 0, act.restorer);
        let u = 8usize;
        w(&mut buf, u, UC_SIGCONTEXT_SS | UC_STRICT_RESTORE_SS | super::xsave_on() as u64); // uc_flags, UC_FP_XSTATE
        w(&mut buf, u + 8, 0); // uc_link
        w(&mut buf, u + 16, p.sig.alt_sp);
        buf[u + 24..u + 28].copy_from_slice(&(p.sig.alt_flags | if on_alt { 1 } else { 0 }).to_le_bytes());
        w(&mut buf, u + 32, p.sig.alt_size);
        let m = u + 40;
        for (i, v) in [tf.r8, tf.r9, tf.r10, tf.r11, tf.r12, tf.r13, tf.r14, tf.r15, tf.rdi, tf.rsi, tf.rbp, tf.rbx,
                       tf.rdx, tf.rax, tf.rcx, tf.rsp, tf.rip, tf.rflags].iter().enumerate() {
            w(&mut buf, m + i * 8, *v);
        }
        // cs, gs, fs, ss (16 bits each). The signal may interrupt 32-bit code
        // of a 64-bit program; %fs and %gs stay loaded, their slots are 0
        w(&mut buf, m + 144, tf.cs & 0xffff | (tf.ss & 0xffff) << 48);
        w(&mut buf, m + 152, 0); // err
        w(&mut buf, m + 160, if sig == SIGSEGV { 14 } else { 0 }); // trapno
        w(&mut buf, m + 168, p.sig.mask);
        w(&mut buf, m + 176, p.sig.fault_addr);
        w(&mut buf, m + 184, fp_addr);
        let restore_mask = p.sig.saved_mask.take().unwrap_or(p.sig.mask);
        w(&mut buf, u + 296, restore_mask); // uc_sigmask
        let i = 8 + 304;
        buf[i..i + 128].copy_from_slice(&info.seen(&p.ns.pid));
        let magic2 = !super::xsave_on() || space.write(fp_addr + fsz, &0x46505845u32.to_le_bytes());
        if !magic2 || !space.write(fp_addr, &fpu.0[..fsz as usize]) || !space.write(frame, &buf) {
            let tgid = p.tgid;
            crate::klog!("{}[{}]: cannot build signal frame - killed", p.name, pid);
            exit_group_locked(&mut procs, tgid, SIGSEGV as i32);
            return false;
        }
        p.sig.mask |= act.mask;
        if act.flags & SA_NODEFER == 0 { p.sig.mask |= 1u64 << (sig - 1); }
        p.sig.mask &= !((1u64 << (SIGKILL - 1)) | (1u64 << (SIGSTOP - 1)));
        if act.flags & SA_RESETHAND != 0 { p.sig.actions[sig as usize] = SigAction::default(); }
        p.sig.fault_addr = 0;
        tf.rip = act.handler;
        tf.rsp = frame;
        tf.rdi = sig as u64;
        tf.rsi = info_at;
        tf.rdx = uc;
        tf.rax = 0;
        // handlers are 64-bit code whatever was interrupted
        tf.cs = crate::arch::gdt::USER_CS as u64;
        tf.ss = crate::arch::gdt::USER_DS as u64;
        tf.rflags &= !(1 << 10 | 1 << 8 | 1 << 16); // DF, TF, RF
        // fresh FPU state for the handler
        super::fxrstor_from(&super::fresh_fpu());
        return true;
    }
}

/// rt_sigreturn: restore the context saved by `deliver`.
pub fn sigreturn(tf: &mut TrapFrame) -> i64 {
    let uc = tf.rsp;
    let Some(space) = super::current_space() else { return -14 };
    let mut b = [0u8; 304];
    if !space.read(uc, &mut b) { bad_frame(); return 0; }
    let r = |off: usize| u64::from_le_bytes(b[off..off + 8].try_into().unwrap());
    let m = 40;
    tf.r8 = r(m); tf.r9 = r(m + 8); tf.r10 = r(m + 16); tf.r11 = r(m + 24);
    tf.r12 = r(m + 32); tf.r13 = r(m + 40); tf.r14 = r(m + 48); tf.r15 = r(m + 56);
    tf.rdi = r(m + 64); tf.rsi = r(m + 72); tf.rbp = r(m + 80); tf.rbx = r(m + 88);
    tf.rdx = r(m + 96); tf.rax = r(m + 104); tf.rcx = r(m + 112); tf.rsp = r(m + 120);
    tf.rip = r(m + 128);
    tf.rflags = (r(m + 136) & 0x0000_0000_0024_0DD5) | 0x202; // user-modifiable flags, IF on
    // Not checked further, as on Linux: IRETQ is the judge of selectors and
    // of the instruction pointer, and its fault becomes the task's SIGSEGV
    // (trap_iret_user). Ring 3 is what makes that safe
    let segs = r(m + 144);
    tf.cs = segs & 0xffff | 3;
    tf.ss = segs >> 48 | 3;
    // a context not made by `deliver` may have no SS
    if r(0) & UC_STRICT_RESTORE_SS == 0 && tf.cs == crate::arch::gdt::USER_CS as u64 { tf.ss = crate::arch::gdt::USER_DS as u64; }
    let fp = r(m + 184);
    if fp != 0 {
        let mut f = super::Fpu::zeroed();
        let n = super::fpu_size();
        if space.read(fp, &mut f.0[..n]) {
            super::sanitize_fpu(&mut f);
            super::fxrstor_from(&f);
        }
    }
    let mask = r(296);
    super::with_current(|p| p.sig.mask = mask & !((1u64 << (SIGKILL - 1)) | (1u64 << (SIGSTOP - 1))));
    tf.rax as i64
}

// ------------------------------------------------------------ i386 frames

/// i386 rt_sigframe: pretcode, sig, pinfo, puc, siginfo (128), ucontext
/// (116: flags, link, stack_t, sigcontext (88), sigmask), retcode (8).
/// Handlers without SA_SIGINFO get the same frame: they only look at `sig`,
/// and both sigreturn calls find the ucontext from the stack pointer.
const F32_INFO: u64 = 16;
const F32_UC: u64 = 144;
const F32_SIZE: u64 = 268;

fn frame32(p: &mut Process, tf: &mut TrapFrame, space: &crate::mm::paging::AddressSpace, sig: u32, act: SigAction, info: &Info) -> bool {
    let mut sp = tf.rsp & 0xffff_ffff;
    let on_alt = p.sig.alt_size != 0 && sp >= p.sig.alt_sp && sp < p.sig.alt_sp + p.sig.alt_size;
    if act.flags & SA_ONSTACK != 0 && p.sig.alt_size != 0 && p.sig.alt_flags & 2 == 0 && !on_alt {
        sp = p.sig.alt_sp + p.sig.alt_size;
    }
    let fsz = super::fpu_size() as u64;
    if sp < fsz + F32_SIZE + 128 { return false; }
    sp -= fsz;
    sp &= !63;
    let fp_addr = sp;
    sp -= F32_SIZE;
    sp = ((sp + 4) & !15) - 4; // (esp + 4) 16-aligned at handler entry, as Linux
    let frame = sp;

    let mut fpu = super::Fpu::zeroed();
    super::fxsave_current(&mut fpu);
    let mut b = [0u8; F32_SIZE as usize];
    let w = |b: &mut [u8], off: u64, v: u32| b[off as usize..off as usize + 4].copy_from_slice(&v.to_le_bytes());
    w(&mut b, 0, act.restorer as u32);
    w(&mut b, 4, sig);
    w(&mut b, 8, (frame + F32_INFO) as u32);
    w(&mut b, 12, (frame + F32_UC) as u32);
    // siginfo
    let info = crate::syscall::compat::siginfo32(&info.seen(&p.ns.pid));
    b[F32_INFO as usize..F32_INFO as usize + 128].copy_from_slice(&info);
    // ucontext
    let u = F32_UC;
    w(&mut b, u + 8, p.sig.alt_sp as u32);
    w(&mut b, u + 12, p.sig.alt_flags | if on_alt { 1 } else { 0 });
    w(&mut b, u + 16, p.sig.alt_size as u32);
    let m = u + 20;
    let (fs, gs) = crate::arch::gdt::user_segs();
    let (ds, es) = crate::arch::gdt::user_ds_es();
    for (i, v) in [gs as u32, fs as u32, es as u32, ds as u32, tf.rdi as u32, tf.rsi as u32, tf.rbp as u32, tf.rsp as u32, tf.rbx as u32,
                   tf.rdx as u32, tf.rcx as u32, tf.rax as u32, if sig == SIGSEGV { 14 } else { 0 }, 0, tf.rip as u32,
                   tf.cs as u32, tf.rflags as u32, tf.rsp as u32, tf.ss as u32, fp_addr as u32, p.sig.mask as u32,
                   p.sig.fault_addr as u32].iter().enumerate() {
        w(&mut b, m + 4 * i as u64, *v);
    }
    let restore_mask = p.sig.saved_mask.take().unwrap_or(p.sig.mask);
    b[(u + 108) as usize..(u + 116) as usize].copy_from_slice(&restore_mask.to_le_bytes());
    if !space.write(fp_addr, &fpu.0[..fsz as usize]) || !space.write(frame, &b) { return false; }
    p.sig.mask |= act.mask;
    if act.flags & SA_NODEFER == 0 { p.sig.mask |= 1u64 << (sig - 1); }
    p.sig.mask &= !((1u64 << (SIGKILL - 1)) | (1u64 << (SIGSTOP - 1)));
    if act.flags & SA_RESETHAND != 0 { p.sig.actions[sig as usize] = SigAction::default(); }
    p.sig.fault_addr = 0;
    tf.rip = act.handler & 0xffff_ffff;
    tf.rsp = frame;
    tf.rax = sig as u64;
    tf.rdx = frame + F32_INFO;
    tf.rcx = frame + F32_UC;
    tf.cs = crate::arch::gdt::USER32_CS as u64;
    tf.ss = crate::arch::gdt::USER_DS as u64;
    crate::arch::gdt::load_ds_es(crate::arch::gdt::USER_DS, crate::arch::gdt::USER_DS);
    tf.rflags &= !(1 << 10 | 1 << 8 | 1 << 16); // DF, TF, RF
    super::fxrstor_from(&super::fresh_fpu());
    true
}

/// sigreturn (119, `rt` false: the handler's `ret` and libc's `pop eax`
/// left esp at frame + 8) and rt_sigreturn (173: esp at frame + 4).
pub fn sigreturn32(tf: &mut TrapFrame, rt: bool) {
    let frame = (tf.rsp & 0xffff_ffff).wrapping_sub(if rt { 4 } else { 8 });
    let Some(space) = super::current_space() else { return };
    let mut b = [0u8; 116];
    if !space.read(frame + F32_UC, &mut b) { bad_frame(); return; }
    let r = |off: usize| u32::from_le_bytes(b[off..off + 4].try_into().unwrap()) as u64;
    let m = 20;
    tf.rdi = r(m + 16); tf.rsi = r(m + 20); tf.rbp = r(m + 24); tf.rsp = r(m + 28); tf.rbx = r(m + 32);
    tf.rdx = r(m + 36); tf.rcx = r(m + 40); tf.rax = r(m + 44); tf.rip = r(m + 56);
    tf.rflags = (r(m + 64) & 0x0000_0000_0024_0DD5) | 0x202;
    // selectors: ring 3, the rest is checked by the CPU (see sigreturn);
    // a data segment that does not load becomes null
    tf.cs = r(m + 60) & 0xffff | 3;
    tf.ss = r(m + 72) & 0xffff | 3;
    let (fs_base, gs_base) = super::with_current(|p| (p.fs_base, p.c32.gs_base));
    crate::arch::gdt::load_fs(r(m + 4) as u16, fs_base);
    crate::arch::gdt::load_gs(r(m) as u16, gs_base);
    crate::arch::gdt::load_ds_es(r(m + 12) as u16, r(m + 8) as u16);
    let fp = r(m + 76);
    if fp != 0 {
        let mut f = super::Fpu::zeroed();
        let n = super::fpu_size();
        if space.read(fp, &mut f.0[..n]) {
            super::sanitize_fpu(&mut f);
            super::fxrstor_from(&f);
        }
    }
    let mask = u64::from_le_bytes(b[108..116].try_into().unwrap());
    super::with_current(|p| p.sig.mask = mask & !((1u64 << (SIGKILL - 1)) | (1u64 << (SIGSTOP - 1))));
}
