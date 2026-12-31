//! ptrace(2): one process looks into another and decides when it runs (gdb,
//! strace, crash reporters).
//!
//! A traced task stops only on its way back to user mode, in
//! `signal::deliver`: what it has to report waits in `Trace::queue`, so its
//! registers are always complete in its trap frame. While `Trace::stopped`
//! is set the scheduler passes it over. A system call seen at its entry is
//! made again (like one that slept) when the tracer lets the task go on.
use crate::arch::idt::TrapFrame;
use crate::proc::signal::{self, Info};
use crate::proc::{self, Process, State, PROCS};
use crate::syscall::{get, put, put_bytes, uslice};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};

const EPERM: i64 = -1; const ESRCH: i64 = -3; const EIO: i64 = -5; const EFAULT: i64 = -14; const EINVAL: i64 = -22; const ENOSYS: i64 = -38;
const SIGTRAP: u32 = 5;
const SIGSTOP: u32 = 19;
/// events, in the third byte of the wait status
const FORK: u32 = 1; const VFORK: u32 = 2; const CLONE: u32 = 3; const EXEC: u32 = 4; const VFORK_DONE: u32 = 5; const SECCOMP: u32 = 7; const EVENT_STOP: u32 = 128;
const O_SYSGOOD: u32 = 1; const O_EXITKILL: u32 = 1 << 20;
const O_ALL: u32 = 0x3000ff;

#[derive(Clone, Copy, PartialEq)]
pub enum How { Go, Calls, Step }
#[derive(Clone, Copy, PartialEq)]
enum Stop { /// about to deliver a signal
    Signal, Entry, /// a call returned; true: it was interrupted and will be made again
    Exit(bool), Event }

pub struct Trace {
    /// the tracer (a process)
    pub by: u32,
    opts: u32,
    seized: bool,
    how: How,
    /// inside a call whose entry was reported
    entered: bool,
    /// a filter has asked the tracer about the call that is made now
    asked: bool,
    /// wait status of the stop it is in
    pub stopped: Option<i32>,
    /// the tracer has waited for that
    pub told: bool,
    listening: bool,
    kind: Stop,
    msg: u64,
    info: Info,
    /// signal to deliver without another stop
    inject: Option<Info>,
    queue: VecDeque<(i32, Stop, u64, Info)>,
}

/// Tasks being traced: with none, nothing here costs anything.
static TRACED: AtomicU32 = AtomicU32::new(0);
pub fn any() -> bool { TRACED.load(Ordering::Relaxed) != 0 }

/// The caller's process namespace.
fn view() -> proc::ns::PidNsRef { PROCS.lock().get(&proc::current_pid()).and_then(|p| p.ns.pid.clone()) }
fn status(sig: u32, event: u32) -> i32 { (0x7f | sig << 8 | event << 16) as i32 }

impl Trace {
    fn new(by: u32, opts: u32, seized: bool) -> Box<Trace> {
        TRACED.fetch_add(1, Ordering::Relaxed);
        Box::new(Trace { by, opts, seized, how: How::Go, entered: false, asked: false, stopped: None, told: false, listening: false, kind: Stop::Event, msg: 0, info: Info::new(SIGTRAP, 0), inject: None, queue: VecDeque::new() })
    }
    fn push(&mut self, sig: u32, event: u32, kind: Stop, msg: u64) {
        let mut i = Info::new(sig, if event != 0 { (event << 8 | SIGTRAP) as i32 } else { SIGTRAP as i32 });
        if kind != Stop::Event { i.code = SIGTRAP as i32 | if self.opts & O_SYSGOOD != 0 { 0x80 } else { 0 }; }
        self.queue.push_back((status(sig, event), kind, msg, i));
    }
    fn calls_sig(&self) -> u32 { SIGTRAP | if self.opts & O_SYSGOOD != 0 { 0x80 } else { 0 } }
}
impl Drop for Trace { fn drop(&mut self) { TRACED.fetch_sub(1, Ordering::Relaxed); } }

/// Does the tracer hold this task?
pub fn held(p: &Process) -> bool { p.trace.as_ref().is_some_and(|t| t.stopped.is_some()) }
/// Has it something to report before it goes on?
pub fn waiting(p: &Process) -> bool { p.trace.as_ref().is_some_and(|t| t.stopped.is_none() && !t.queue.is_empty()) }
pub fn stepping(p: &Process) -> bool { p.trace.as_ref().is_some_and(|t| t.how == How::Step) }
pub fn tracer(p: &Process) -> u32 { p.trace.as_ref().map_or(0, |t| t.by) }

/// The task stops now, and its tracer hears of it.
fn halt(procs: &mut BTreeMap<u32, Process>, pid: u32, st: i32, kind: Stop, msg: u64, info: Info) {
    let Some(p) = procs.get_mut(&pid) else { return };
    let (uid, us) = (p.ruid, p.cpu_us);
    let Some(t) = p.trace.as_mut() else { return };
    (t.stopped, t.told, t.kind, t.msg, t.info, t.listening) = (Some(st), false, kind, msg, info, false);
    let by = t.by;
    let mut i = Info::child(signal::SIGCHLD, pid, uid, st, us / 1000);
    i.code = 4; // CLD_TRAPPED
    if procs.get(&by).is_some_and(|q| q.sig.actions[signal::SIGCHLD as usize].flags & signal::SA_NOCLDSTOP == 0) { signal::send_group(procs, by, i); }
    { proc::event(); proc::runq::mark_all(); }
}

/// On the way to user mode. True: the task stops here. `interrupted`: a call
/// is to be made again.
pub fn pause(procs: &mut BTreeMap<u32, Process>, pid: u32, interrupted: bool) -> bool {
    let Some(p) = procs.get_mut(&pid) else { return false };
    let Some(t) = p.trace.as_mut() else { return false };
    if t.stopped.is_some() { return true; }
    if let Some((st, kind, msg, i)) = t.queue.pop_front() { halt(procs, pid, st, kind, msg, i); return true; }
    if interrupted && t.entered {
        t.entered = false;
        if t.how == How::Calls { let s = t.calls_sig(); let i = Info::new(SIGTRAP, s as i32); halt(procs, pid, status(s, 0), Stop::Exit(true), 0, i); return true; }
    }
    false
}

/// A signal is about to be delivered: the tracer decides. True: it stops.
pub fn signalled(procs: &mut BTreeMap<u32, Process>, pid: u32, i: Info) -> bool {
    if i.sig == signal::SIGKILL || procs.get(&pid).is_none_or(|p| p.trace.is_none()) { return false; }
    halt(procs, pid, status(i.sig, 0), Stop::Signal, 0, i);
    true
}
/// The signal the tracer let through.
pub fn injected(p: &mut Process) -> Option<Info> { p.trace.as_mut().and_then(|t| t.inject.take()) }

/// The process stops by job control: a traced thread stops for its tracer.
pub fn group_stop(procs: &mut BTreeMap<u32, Process>, pid: u32, sig: u32) {
    let Some(seized) = procs.get(&pid).and_then(|p| p.trace.as_ref()).filter(|t| t.stopped.is_none()).map(|t| t.seized) else { return };
    halt(procs, pid, status(sig, if seized { EVENT_STOP } else { 0 }), Stop::Event, 0, Info::new(sig, if seized { (EVENT_STOP << 8 | sig) as i32 } else { signal::SI_KERNEL }));
}
/// SIGCONT: a listening tracer hears of the end of the stop.
pub fn group_continue(p: &mut Process) {
    if let Some(t) = p.trace.as_mut().filter(|t| t.listening) { t.stopped = Some(status(SIGTRAP, EVENT_STOP)); t.told = false; t.listening = false; { proc::event(); proc::runq::mark_all(); } }
}

/// The current task makes a system call. True: not yet, it stops first.
pub fn enter(tf: &mut TrapFrame) -> bool {
    if !any() { return false; }
    proc::with_current(|p| {
        let Some(t) = p.trace.as_mut() else { return false };
        // (a filter stopped it here before: its beginning is over)
        if t.asked { t.entered = t.how == How::Calls; return false; }
        if t.how != How::Calls || t.entered { return false; }
        t.entered = true;
        let s = t.calls_sig();
        t.push(s, 0, Stop::Entry, 0);
        tf.again();
        true
    })
}
/// A filter leaves the call to the tracer (PTRACE_O_TRACESECCOMP). True: it
/// stops first; false: it was asked, go on. None: nobody to ask.
pub fn filtered(data: u32) -> Option<bool> {
    proc::with_current(|p| {
        let t = p.trace.as_mut().filter(|t| t.opts & 1 << SECCOMP != 0)?;
        if core::mem::take(&mut t.asked) { return Some(false); }
        t.asked = true;
        t.push(SIGTRAP, SECCOMP, Stop::Entry, data as u64);
        Some(true)
    })
}
/// The call is over, unless it sleeps.
pub fn leave() {
    if !any() { return; }
    proc::with_current(|p| {
        if proc::leaves(p) || matches!(p.state, State::Zombie(_)) { return; }
        let Some(t) = p.trace.as_mut() else { return };
        done(t);
    })
}
fn done(t: &mut Trace) {
    t.asked = false;
    let entered = core::mem::replace(&mut t.entered, false);
    if t.how == How::Calls && entered { let s = t.calls_sig(); t.push(s, 0, Stop::Exit(false), 0); }
    else if t.how == How::Step { t.push(SIGTRAP, 0, Stop::Signal, 0); }
}

/// `child` was made by the current task: it is traced too if its tracer wants that.
pub fn cloned(child: u32, flags: u64) {
    if !any() { return; }
    let mut procs = PROCS.lock();
    let me = proc::current_pid();
    let event = if flags & proc::CLONE_VFORK != 0 { VFORK } else if flags & 0xff == signal::SIGCHLD as u64 && flags & proc::CLONE_THREAD == 0 { FORK } else { CLONE };
    let Some((by, opts, seized)) = procs.get(&me).and_then(|p| p.trace.as_ref()).filter(|t| t.opts & 1 << event != 0).map(|t| (t.by, t.opts, t.seized)) else { return };
    if let Some(c) = procs.get_mut(&child) {
        let mut t = Trace::new(by, opts, seized);
        if seized { t.push(SIGTRAP, EVENT_STOP, Stop::Event, 0); }
        c.trace = Some(t);
    }
    if !seized { signal::send_info(&mut procs, child, Info::new(SIGSTOP, signal::SI_USER)); }
    if event == VFORK {
        // it is asleep until the child is done: say so now
        halt(&mut procs, me, status(SIGTRAP, VFORK), Stop::Event, child as u64, Info::new(SIGTRAP, (VFORK << 8 | SIGTRAP) as i32));
    } else if let Some(t) = procs.get_mut(&me).and_then(|p| p.trace.as_mut()) { t.push(SIGTRAP, event, Stop::Event, child as u64); }
}
/// The child of a vfork let its parent go on.
pub fn vfork_over(p: &mut Process, child: u32) {
    let Some(t) = p.trace.as_mut() else { return };
    if t.opts & 1 << VFORK_DONE != 0 { t.push(SIGTRAP, VFORK_DONE, Stop::Event, child as u64); }
    done(t);
}
/// The current task runs a new program; `old`: the number of the thread that did it.
pub fn execed(old: u32) {
    if !any() { return; }
    let mut procs = PROCS.lock();
    let me = proc::current_pid();
    let Some(t) = procs.get_mut(&me).and_then(|p| p.trace.as_mut()) else { return };
    if t.opts & 1 << EXEC != 0 { t.push(SIGTRAP, EXEC, Stop::Event, old as u64); }
    else if !t.seized { signal::send_info(&mut procs, me, Info::new(SIGTRAP, signal::SI_USER)); }
}

/// The tracer ended: its tasks are free, or go with it. Returns those that go.
pub fn tracer_gone(procs: &mut BTreeMap<u32, Process>, by: u32) -> Vec<u32> {
    let mut kill = Vec::new();
    if !any() { return kill; }
    for p in procs.values_mut() {
        if p.trace.as_ref().is_none_or(|t| t.by != by) { continue; }
        let t = p.trace.take();
        if t.is_some_and(|t| t.opts & O_EXITKILL != 0) { kill.push(p.pid); }
        if matches!(p.state, State::Zombie(_)) && !p.is_leader() { p.autoreap = true; proc::runq::died(); }
    }
    { proc::event(); proc::runq::mark_all(); }
    kill
}

// ------------------------------------------------------------ registers

pub fn frame(p: &Process) -> &'static mut TrapFrame { unsafe { &mut *(p.frame as *mut TrapFrame) } }

/// A call that will be made again: the frame points at the instruction, the
/// tracer sees the state after it, as elsewhere.
pub fn again(p: &Process) -> Option<i64> {
    let t = p.trace.as_ref()?;
    match t.kind { Stop::Entry => Some(ENOSYS), Stop::Exit(true) => Some(-512), Stop::Signal if p.interrupted => Some(-512), _ => None }
}

use crate::arch::user::{self, fpu_out, regs_of, set_regs, Regs};

/// The registers have been set, the call that was about to be made (again) is not made.
pub fn no_call(p: &mut Process) { p.interrupted = false; if let Some(t) = p.trace.as_mut() { t.asked = false; if t.kind == Stop::Exit(true) { t.kind = Stop::Exit(false); } } }
/// Is it stopped where a call begins?
pub fn at_entry(p: &Process) -> bool { p.trace.as_ref().is_some_and(|t| t.kind == Stop::Entry) }

fn regset(p: &mut Process, kind: u64, iov: u64, set: bool) -> i64 {
    let [at, len]: [u64; 2] = match get(iov) { Ok(v) => v, Err(e) => return e };
    let Some(have) = user::set_size(p, kind) else { return EINVAL };
    let n = len.min(have);
    let r = if set {
        let b = match uslice(at, n as usize) { Ok(b) => b.to_vec(), Err(e) => return e };
        user::put_set(p, kind, &b)
    } else {
        match put_bytes(at, &user::get_set(p, kind, have as usize)[..n as usize]) { Ok(()) => 0, Err(e) => e }
    };
    if r != 0 { return r; }
    match put(iov + 8, n) { Ok(()) => 0, Err(e) => e }
}

/// struct ptrace_syscall_info.
fn call_info(p: &Process, size: u64, at: u64) -> i64 {
    let (arch, pc, sp, nr, args, ret) = user::call(p);
    let mut b = [0u8; 88];
    b[4..8].copy_from_slice(&arch.to_le_bytes());
    let mut w = |o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    w(8, pc); w(16, sp);
    let (op, n) = match p.trace.as_ref().map(|t| t.kind) {
        Some(Stop::Entry) => {
            w(24, nr);
            for (i, v) in args.iter().enumerate() { w(32 + 8 * i, *v); }
            (1, 80)
        }
        Some(Stop::Exit(_)) => { w(24, ret); (2, 33) }
        _ => (0, 24),
    };
    // stopped by a filter: PTRACE_SYSCALL_INFO_SECCOMP, with what it said
    let told = p.trace.as_ref().filter(|t| t.stopped.is_some_and(|s| s >> 16 == SECCOMP as i32)).map(|t| t.msg as u32);
    let (op, n) = if let Some(m) = told { b[80..84].copy_from_slice(&m.to_le_bytes()); (3, 84) } else { (op, n) };
    if op == 2 { b[32] = (ret as i64 >= -4095 && (ret as i64) < 0) as u8; }
    b[0] = op;
    match put_bytes(at, &b[..(n as u64).min(size) as usize]) { Ok(()) => n, Err(e) => e }
}

// ------------------------------------------------------------ the call

/// Write into a program, also where it may only read: a debugger puts its
/// breakpoints into code. The page becomes the program's own.
pub fn poke(space: &crate::mm::paging::AddressSpace, at: u64, data: &[u8]) -> bool {
    if space.write(at, data) { return true; }
    use crate::mm::paging::Backing;
    let Some(end) = at.checked_add(data.len() as u64) else { return false };
    let mut page = at & !0xfff;
    while page < end {
        let vma = space.vmas.lock().at(page).map(|m| (m.prot, matches!(m.backing, Backing::Anon | Backing::File { .. } | Backing::Shm { shared: false, .. })));
        let Some((prot, own)) = vma else { return false };
        if !own { return false; }
        let (from, to) = (at.max(page), end.min(page + 4096));
        let part = &data[(from - at) as usize..(to - at) as usize];
        if prot & 2 == 0 && !space.mprotect(page, page + 4096, prot | 3) { return false; }
        let ok = space.write(from, part);
        if prot & 2 == 0 { space.mprotect(page, page + 4096, prot); }
        if !ok { return false; }
        page += 4096;
    }
    true
}

/// A debug register in struct user.
fn debug_word(addr: u64) -> Option<usize> { (848..912).contains(&addr).then(|| (addr as usize - 848) / 8) }

pub fn sys_ptrace(req: u64, pid: u32, addr: u64, data: u64) -> i64 {
    let me = proc::with_current(|p| p.tgid);
    if req == 0 {
        // PTRACE_TRACEME
        return proc::with_current(|p| if p.trace.is_some() || p.ppid <= 1 { EPERM } else { p.trace = Some(Trace::new(p.ppid, 0, false)); 0 });
    }
    if req == 16 || req == 0x4206 {
        // PTRACE_ATTACH, PTRACE_SEIZE
        if req == 0x4206 && (addr != 0 || data & !(O_ALL as u64) != 0) { return EIO; }
        if let Err(e) = crate::syscall::pidfd::may_look(pid) { return e; }
        let mut procs = PROCS.lock();
        let Some(p) = procs.get_mut(&pid) else { return ESRCH };
        if p.tgid == me || p.tgid == 0 || p.kthread || p.trace.is_some() || matches!(p.state, State::Zombie(_)) { return EPERM; }
        let seize = req == 0x4206;
        p.trace = Some(Trace::new(me, if seize { data as u32 } else { 0 }, seize));
        if !seize && p.stop != 0 && p.on_cpu == 0 {
            // it stands still already, and belongs to its tracer from now on
            halt(&mut procs, pid, status(SIGSTOP, 0), Stop::Signal, 0, Info::new(SIGSTOP, signal::SI_USER));
            if let Some(p) = procs.get_mut(&pid) { p.stop = 0; }
        } else if !seize { signal::send_info(&mut procs, pid, Info::new(SIGSTOP, signal::SI_USER)); }
        return 0;
    }
    let ns = view();
    let mut procs = PROCS.lock();
    let Some(p) = procs.get_mut(&pid).filter(|p| tracer(p) == me && !matches!(p.state, State::Zombie(_))) else { return ESRCH };
    if req == 8 { signal::send_info(&mut procs, pid, Info::new(signal::SIGKILL, signal::SI_USER)); return 0; }
    if req == 0x4207 {
        // PTRACE_INTERRUPT
        let t = p.trace.as_mut().unwrap();
        if !t.seized { return EIO; }
        if t.stopped.is_none() || t.listening {
            if t.listening { t.stopped = Some(status(SIGTRAP, EVENT_STOP)); t.told = false; t.listening = false; } else { t.push(SIGTRAP, EVENT_STOP, Stop::Event, 0); }
        }
        { proc::event(); proc::runq::mark_all(); }
        return 0;
    }
    // the rest needs it to stand still
    if !held(p) || p.on_cpu != 0 { return ESRCH; }
    let Some(space) = p.space.clone() else { return ESRCH };
    let ok = |r: Result<(), i64>| match r { Ok(()) => 0, Err(e) => e };
    let t = p.trace.as_mut().unwrap();
    match req {
        // memory; the C library passes a place for the word
        1 | 2 => { drop(procs); let mut b = [0u8; 8]; if space.read(addr, &mut b) { ok(put_bytes(data, &b)) } else { EIO } }
        4 | 5 => { drop(procs); if poke(&space, addr, &data.to_le_bytes()) { 0 } else { EIO } }
        3 => { if addr & 7 != 0 || addr > 920 { return EIO; } let v = regs_of(p).get(addr as usize / 8).copied().unwrap_or_else(|| debug_word(addr).and_then(|i| p.dbg.as_ref().map(|d| if i == 6 { d[6] ^ 0xffff_0ff0 } else { d[i] })).unwrap_or(0)); ok(put(data, v)) }
        6 => {
            if addr & 7 != 0 || addr > 920 { return EIO; }
            if let Some(i) = debug_word(addr) {
                let mut d = p.dbg.as_deref().copied().unwrap_or([0; 8]);
                d[i] = data;
                if !cfg!(target_arch = "x86_64") || i == 4 || i == 5 { return if data == 0 { 0 } else { EIO }; }
                if !crate::arch::cpu::debug_ok(&d) { return EINVAL; }
                p.dbg = if d.iter().all(|v| *v == 0) { None } else { Some(Box::new(d)) };
                return 0;
            }
            let mut r = regs_of(p);
            match r.get_mut(addr as usize / 8) { Some(x) => { *x = data; set_regs(p, &r) } None => if data == 0 { 0 } else { EINVAL } }
        }
        12 => { let b: Vec<u8> = regs_of(p).iter().flat_map(|v| v.to_le_bytes()).collect(); ok(put_bytes(data, &b)) }
        13 => match get::<Regs>(data) { Ok(r) => set_regs(p, &r), Err(e) => e },
        14 => { let b = fpu_out(p, 512); ok(put_bytes(data, &b)) }
        15 => match uslice(data, 512) { Ok(b) => { p.fpu.0[..512].copy_from_slice(b); proc::sanitize_fpu(&mut p.fpu); 0 } Err(e) => e },
        7 | 9 | 17 | 24 => {
            // go on: PTRACE_CONT, SINGLESTEP, DETACH, SYSCALL
            if data > 64 { return EIO; }
            let sig = data as u32;
            let inject = if sig == 0 { None } else if sig == t.info.sig { Some(t.info) } else { Some(Info::new(sig, signal::SI_USER)) };
            // (a signal may only be given at a stop for one)
            t.inject = if t.kind == Stop::Signal { inject } else { None };
            let later = if t.kind == Stop::Signal { None } else { inject };
            t.how = match req { 24 => How::Calls, 9 => How::Step, _ => How::Go };
            (t.stopped, t.listening) = (None, false);
            let f = frame(p);
            f.step(req == 9);
            if req == 17 {
                let last = p.trace.take().and_then(|t| t.inject);
                if let Some(i) = last { signal::send_info(&mut procs, pid, i); }
            }
            if let Some(i) = later { signal::send_info(&mut procs, pid, i); }
            drop(procs);
            { proc::event(); proc::runq::mark_all(); }
            crate::arch::smp::kick_idle();
            0
        }
        0x4200 => { if data & !(O_ALL as u64) != 0 { return EINVAL; } t.opts = data as u32; 0 }
        0x4201 => { let m = t.msg; ok(put(data, if t.stopped.is_some_and(|s| (1..=5).contains(&(s >> 16))) { crate::proc::ns::inner(&ns, m as u32) as u64 } else { m })) }
        0x4202 => { let i = t.info; ok(put_bytes(data, &i.seen(&ns))) }
        0x4203 => match uslice(data, 128) {
            Ok(b) => {
                let w = |o: usize| i32::from_le_bytes(b[o..o + 4].try_into().unwrap());
                let mut i = Info { sig: w(0) as u32, errno: w(4), code: w(8), f: [0; 4] };
                for (k, v) in i.f.iter_mut().enumerate() { *v = u64::from_le_bytes(b[16 + 8 * k..24 + 8 * k].try_into().unwrap()); }
                if i.sig == 0 || i.sig > 64 { return EINVAL; }
                if ns.is_some() && i.code != signal::SI_TIMER && i.code <= 0 { i.f[0] = i.f[0] & !0xffff_ffff | crate::proc::ns::outer(&ns, i.f[0] as u32).unwrap_or(0) as u64; }
                t.info = i;
                0
            }
            Err(e) => e,
        },
        0x4204 => regset(p, addr, data, false),
        0x4205 => regset(p, addr, data, true),
        0x4208 => { if !t.seized || t.stopped.is_none_or(|s| s >> 16 != EVENT_STOP as i32) { return EIO; } t.listening = true; t.told = true; 0 }
        0x4209 => {
            // PTRACE_PEEKSIGINFO: struct { u64 off; u32 flags; s32 nr }
            let [off, n]: [u64; 2] = match get(addr) { Ok(v) => v, Err(e) => return e };
            let list: Vec<Info> = if n as u32 & 1 != 0 { Vec::new() } else { p.sig.queue.iter().skip(off as usize).take((n >> 32) as usize).copied().collect() };
            for (i, x) in list.iter().enumerate() { if put_bytes(data + 128 * i as u64, &x.seen(&ns)).is_err() { return EFAULT; } }
            list.len() as i64
        }
        0x420a if addr == 8 => { let m = p.sig.mask; ok(put(data, m)) }
        0x420b if addr == 8 => match get::<u64>(data) { Ok(m) => { p.sig.mask = m & !(1 << 8 | 1 << 18); 0 } Err(e) => e },
        0x420e => call_info(p, addr, data),
        _ => EIO,
    }
}
