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
const FORK: u32 = 1; const VFORK: u32 = 2; const CLONE: u32 = 3; const EXEC: u32 = 4; const VFORK_DONE: u32 = 5; const EVENT_STOP: u32 = 128;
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
        Box::new(Trace { by, opts, seized, how: How::Go, entered: false, stopped: None, told: false, listening: false, kind: Stop::Event, msg: 0, info: Info::new(SIGTRAP, 0), inject: None, queue: VecDeque::new() })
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
        if t.how != How::Calls || t.entered { return false; }
        t.entered = true;
        let s = t.calls_sig();
        t.push(s, 0, Stop::Entry, 0);
        tf.rip -= 2;
        true
    })
}
/// The call is over, unless it sleeps.
pub fn leave() {
    if !any() { return; }
    proc::with_current(|p| {
        if matches!(p.state, State::Blocked(_) | State::Zombie(_)) { return; }
        let Some(t) = p.trace.as_mut() else { return };
        done(t);
    })
}
fn done(t: &mut Trace) {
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

fn frame(p: &Process) -> &'static mut TrapFrame { unsafe { &mut *(p.frame as *mut TrapFrame) } }

/// A call that will be made again: the frame points at the instruction, the
/// tracer sees the state after it, as elsewhere.
fn again(p: &Process) -> Option<i64> {
    let t = p.trace.as_ref()?;
    match t.kind { Stop::Entry => Some(ENOSYS), Stop::Exit(true) => Some(-512), Stop::Signal if p.interrupted => Some(-512), _ => None }
}

/// struct user_regs_struct.
fn regs(p: &Process) -> [u64; 27] {
    let f = frame(p);
    let (rax, orig, rip) = match again(p) {
        Some(r) => (r as u64, f.rax, f.rip + 2),
        None => (f.rax, u64::MAX, f.rip),
    };
    [f.r15, f.r14, f.r13, f.r12, f.rbp, f.rbx, f.r11, f.r10, f.r9, f.r8, rax, f.rcx, f.rdx, f.rsi, f.rdi, orig, rip, f.cs, f.rflags & !0x100, f.rsp, f.ss,
        p.fs_base, p.c32.gs_base, p.c32.ds as u64, p.c32.es as u64, p.c32.fs as u64, p.c32.gs as u64]
}

fn set_regs(p: &mut Process, r: &[u64; 27]) -> i64 {
    let top = crate::mm::paging::USER_TOP;
    if r[21] >= top || r[22] >= top || r[16] >= top { return EIO; }
    let was = regs(p);
    let f = frame(p);
    [f.r15, f.r14, f.r13, f.r12, f.rbp, f.rbx, f.r11, f.r10, f.r9, f.r8] = r[..10].try_into().unwrap();
    [f.rcx, f.rdx, f.rsi, f.rdi] = r[11..15].try_into().unwrap();
    // IRETQ judges the selectors; ring 3 and the flags a program may change
    (f.cs, f.ss) = (r[17] & 0xffff | 3, r[20] & 0xffff | 3);
    f.rflags = r[18] & 0x24_0dd5 | 0x202;
    f.rsp = r[19];
    let entry = p.trace.as_ref().is_some_and(|t| t.kind == Stop::Entry);
    match again(p) {
        // the call is made as the tracer wants it, or not at all
        Some(_) if entry => f.rax = r[15],
        Some(_) if r[15] as i64 >= 0 && r[16] == was[16] && r[10] == was[10] => f.rax = r[15],
        _ => { f.rax = r[10]; f.rip = r[16]; p.interrupted = false; if let Some(t) = p.trace.as_mut() { if t.kind == Stop::Exit(true) { t.kind = Stop::Exit(false); } } }
    }
    p.fs_base = r[21];
    p.c32.gs_base = r[22];
    0
}

/// The registers of a 32-bit program: ebx ecx edx esi edi ebp eax ds es fs
/// gs orig_eax eip cs eflags esp ss.
const NARROW: [usize; 17] = [5, 11, 12, 13, 14, 4, 10, 23, 24, 25, 26, 15, 16, 17, 18, 19, 20];

fn fpu_out(p: &Process, n: usize) -> Vec<u8> {
    let mut b = p.fpu.0[..n].to_vec();
    if n > 512 { b[464..472].copy_from_slice(&proc::xcr0().to_le_bytes()); } // which parts there are
    b
}

fn regset(p: &mut Process, kind: u64, iov: u64, set: bool) -> i64 {
    let [at, len]: [u64; 2] = match get(iov) { Ok(v) => v, Err(e) => return e };
    let have = match kind { 1 if p.c32.on => 68, 1 => 216, 2 => 512, 0x202 if proc::xsave_on() => proc::fpu_size() as u64, _ => return EINVAL };
    let n = len.min(have);
    let r = if set {
        let b = match uslice(at, n as usize) { Ok(b) => b.to_vec(), Err(e) => return e };
        match kind {
            1 => {
                let mut r = regs(p);
                if p.c32.on { for (i, c) in b.chunks_exact(4).enumerate() { let v = u32::from_le_bytes(c.try_into().unwrap()); r[NARROW[i]] = if i == 6 || i == 11 { v as i32 as i64 as u64 } else { v as u64 }; } }
                else { for (i, c) in b.chunks_exact(8).enumerate() { r[i] = u64::from_le_bytes(c.try_into().unwrap()); } }
                set_regs(p, &r)
            }
            _ => { p.fpu.0[..n as usize].copy_from_slice(&b); proc::sanitize_fpu(&mut p.fpu); 0 }
        }
    } else {
        let b: Vec<u8> = match kind {
            1 if p.c32.on => { let r = regs(p); NARROW.iter().flat_map(|i| (r[*i] as u32).to_le_bytes()).collect() }
            1 => regs(p).iter().flat_map(|v| v.to_le_bytes()).collect(),
            _ => fpu_out(p, have as usize),
        };
        match put_bytes(at, &b[..n as usize]) { Ok(()) => 0, Err(e) => e }
    };
    if r != 0 { return r; }
    match put(iov + 8, n) { Ok(()) => 0, Err(e) => e }
}

/// struct ptrace_syscall_info.
fn call_info(p: &Process, size: u64, at: u64) -> i64 {
    let r = regs(p);
    let f = frame(p);
    let mut b = [0u8; 88];
    let arch: u32 = if p.c32.on { 0x4000_0003 } else { 0xc000_003e };
    b[4..8].copy_from_slice(&arch.to_le_bytes());
    let mut w = |o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    w(8, r[16]); w(16, r[19]);
    let (op, n) = match p.trace.as_ref().map(|t| t.kind) {
        Some(Stop::Entry) => {
            w(24, r[15]);
            let a = if p.c32.on { [f.rbx, f.rcx, f.rdx, f.rsi, f.rdi, f.rbp] } else { [f.rdi, f.rsi, f.rdx, f.r10, f.r8, f.r9] };
            for (i, v) in a.iter().enumerate() { w(32 + 8 * i, *v); }
            (1, 80)
        }
        Some(Stop::Exit(_)) => { w(24, r[10]); (2, 33) }
        _ => (0, 24),
    };
    if op == 2 { b[32] = (r[10] as i64 >= -4095 && (r[10] as i64) < 0) as u8; }
    b[0] = op;
    match put_bytes(at, &b[..(n as u64).min(size) as usize]) { Ok(()) => n, Err(e) => e }
}

// ------------------------------------------------------------ the call

/// Write into a program, also where it may only read: a debugger puts its
/// breakpoints into code. The page becomes the program's own.
pub fn poke(space: &crate::mm::paging::AddressSpace, at: u64, data: &[u8]) -> bool {
    if space.write(at, data) { return true; }
    use crate::mm::paging::Backing;
    let end = at + data.len() as u64;
    let mut page = at & !0xfff;
    while page < end {
        let vma = space.vmas.lock().iter().find(|m| m.start <= page && page < m.end).map(|m| (m.prot, matches!(m.backing, Backing::Anon | Backing::File { .. } | Backing::Shm { shared: false, .. })));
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
        if p.tgid == me || p.tgid <= 1 || p.kthread || p.trace.is_some() || matches!(p.state, State::Zombie(_)) { return EPERM; }
        let seize = req == 0x4206;
        p.trace = Some(Trace::new(me, if seize { data as u32 } else { 0 }, seize));
        if !seize { signal::send_info(&mut procs, pid, Info::new(SIGSTOP, signal::SI_USER)); }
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
        3 => { if addr & 7 != 0 || addr > 920 { return EIO; } let v = regs(p).get(addr as usize / 8).copied().unwrap_or(0); ok(put(data, v)) }
        6 => {
            if addr & 7 != 0 || addr > 920 { return EIO; }
            // (no debug registers to set)
            let mut r = regs(p);
            match r.get_mut(addr as usize / 8) { Some(x) => { *x = data; set_regs(p, &r) } None => if data == 0 { 0 } else { EINVAL } }
        }
        12 => { let b: Vec<u8> = regs(p).iter().flat_map(|v| v.to_le_bytes()).collect(); ok(put_bytes(data, &b)) }
        13 => match get::<[u64; 27]>(data) { Ok(r) => set_regs(p, &r), Err(e) => e },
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
            if req == 9 { f.rflags |= 0x100; } else { f.rflags &= !0x100; }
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
