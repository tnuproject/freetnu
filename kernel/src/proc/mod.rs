//! Processes, threads, signals and the round-robin preemptive scheduler.
//!
//! Every task owns a kernel stack; its saved context is the `TrapFrame` that
//! was pushed when it last entered the kernel. Switching tasks is returning a
//! different frame pointer from the trap dispatcher. Blocking syscalls rewind
//! RIP to the `syscall` instruction and are simply re-executed when the block
//! condition can be satisfied (restartable syscalls, no kernel continuations).
//!
//! Threads (clone with CLONE_VM|CLONE_THREAD) are tasks sharing an address
//! space, a file table and a thread group id (tgid). getpid() returns the
//! tgid, gettid() the task id, like Linux.
pub mod elf;
pub mod cred;
pub mod coredump;
pub mod ns;
pub mod signal;
pub mod timers;

use crate::arch::idt::TrapFrame;
use crate::arch::{gdt, pit, syscall_entry};
use crate::fs::file::{FileRef, PipeRef};
use crate::mm::paging::{self, AddressSpace};
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use crate::fs::mount::{Loc, Pos, View};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

pub const KSTACK_SIZE: usize = 64 * 1024;
/// RLIMIT_NOFILE: what a process gets, and what it may raise its limit to
/// (servers do: one descriptor per connection)
pub const DEF_FDS: usize = 1024;
pub const MAX_FDS: usize = 1 << 20;
const INF: u64 = u64::MAX;
/// Resource limits by number (soft, hard); RLIMIT_NOFILE (7) is `nofile`.
/// Kept and handed on; NPROC and FSIZE also have an effect.
pub const LIMITS: [(u64, u64); 16] = [(INF, INF), (INF, INF), (INF, INF), (USER_STACK_SIZE, INF), (0, INF), (INF, INF), (15360, 15360), (0, 0),
    (64 << 10, 64 << 10), (INF, INF), (INF, INF), (15360, 15360), (819200, 819200), (0, 0), (0, 0), (INF, INF)];
pub const USER_STACK_TOP: u64 = 0x0000_7fff_ffff_0000;
pub const USER_STACK_SIZE: u64 = 8 * 1024 * 1024;

pub enum Block {
    Tty(u8),
    PipeRead(PipeRef),
    PipeWrite(PipeRef),
    /// open() of a FIFO: until its side (0 readers, 1 writers) was opened
    /// more often than this
    Fifo(PipeRef, usize, u64),
    /// wait4, waitid: whom, and what about them (the options)
    Child(i64, u32),
    /// until this time. All times here are ns of uptime, 0: none
    Until(u64),
    /// poll/select/epoll/sockets: wake when any file is ready or at the deadline
    Files(Vec<(FileRef, u16)>, u64),
    /// epoll_wait: wake when the set has something to report, or at deadline
    Epoll(crate::fs::epoll::EpollRef, u64),
    /// any of these (key, bits), until the deadline
    Futex(Vec<(crate::futex::Key, u32)>, u64),
    /// until a counter (`bump`) is no longer this, or the deadline
    Seq(&'static AtomicU64, u64, u64),
    Vfork(u32),
    Forever,
    /// sigtimedwait: until one of these signals is there, or the deadline
    Signal(u64, u64),
    /// Asleep in the middle of kernel code (kthread::ksleep): wake-up comes
    /// from kwakeup, at the deadline, or, if the sleep may
    /// be interrupted, from a signal
    Sleep(u64, bool),
}

pub enum State { Ready, Running, Blocked(Block), Zombie(i32) }

pub struct Files { pub fds: Vec<Option<FileRef>>, pub cloexec: Vec<bool> }
pub type FilesRef = Arc<Mutex<Files>>;

impl Files {
    pub fn new() -> FilesRef { Arc::new(Mutex::new(Files { fds: Vec::new(), cloexec: Vec::new() })) }
    pub fn duplicate(&self) -> FilesRef { Arc::new(Mutex::new(Files { fds: self.fds.clone(), cloexec: self.cloexec.clone() })) }
    /// The file with this number, which a program said (arch::spec::within).
    #[inline(always)]
    pub fn at(&self, fd: usize) -> Option<&FileRef> {
        let n = self.fds.len();
        if fd >= n { return None; }
        self.fds[crate::arch::spec::within(fd, n)].as_ref()
    }
}

pub use crate::arch::fpu::*;

pub struct Process {
    pub pid: u32,
    pub tgid: u32,
    pub ppid: u32,
    pub pgid: u32,
    pub sid: u32,
    pub uid: u32,
    pub ruid: u32,
    pub suid: u32,
    pub gid: u32,
    pub rgid: u32,
    pub groups: Vec<u32>,
    pub name: String,
    pub exe: String,
    pub cmdline: Vec<String>,
    pub state: State,
    /// what the files it waits for depend on
    pub gate: Mutex<Gate>,
    pub kstack: Box<[u8]>,
    pub frame: u64,
    pub space: Option<Arc<AddressSpace>>,
    pub files: FilesRef,
    pub cwd: String,
    /// In a mount namespace or a chroot: what it sees, and where its working
    /// directory is (`cwd` is then only its path). None for ordinary tasks.
    pub view: Option<Arc<View>>,
    pub cwd_at: Option<Arc<Pos>>,
    pub exe_at: Option<Arc<Pos>>,
    /// The working directory of an ordinary task itself: `cwd` was its path, and
    /// may be another's by now. None: "/".
    pub cwd_in: Option<Loc>,
    /// the program itself: /proc/PID/exe is it even when its name is gone
    pub exe_in: Option<Loc>,
    pub umask: u32,
    /// RLIMIT_NOFILE (soft, hard)
    pub nofile: (usize, usize),
    pub start_ms: u64,
    pub cpu_us: u64,
    /// ... and what is left over (ns)
    pub cpu_rest: u32,
    /// of its children that were waited for, and of its threads that ended
    pub child_us: u64,
    pub dead_us: u64,
    /// what else was counted: its own, of its threads that ended, of its
    /// children that were waited for
    pub own: Used,
    pub dead: Used,
    pub kids: Used,
    /// it has run a program of its own (setpgid)
    pub execed: bool,
    /// what ioprio_set said
    pub ioprio: u16,
    /// ports it may use (ioperm: a bit that is 0; iopl 3: all)
    pub ports: Option<Arc<Vec<u8>>>,
    pub iopl: u8,
    /// RDTSC is a fault (PR_SET_TSC)
    pub no_tsc: bool,
    /// what the processor may not do ahead of time for it (arch spec.rs)
    pub spec: u8,
    /// debug registers its tracer set
    pub dbg: Option<Box<[u64; 8]>>,
    /// PR_SET_THP_DISABLE
    pub no_huge: bool,
    /// setfsuid, setfsgid: who it is for files, if not the effective ids
    pub fs_ids: Option<(u32, u32)>,
    /// SCHED_DEADLINE: runtime, deadline, period (ns), and since when
    pub deadline_job: Option<[u64; 4]>,
    /// Stopped by this signal (0: not); a sleep inside the kernel goes on
    /// until the task is back at the system call boundary.
    pub stop: u8,
    /// First thread: what its parent can still learn with WUNTRACED (a wait
    /// status) or WCONTINUED (0xffff); 0 nothing.
    pub report: i32,
    /// The first thread ended before the others (its exit status): it is not
    /// a zombie yet, because the process goes on.
    pub done: Option<i32>,
    /// set_robust_list: locks other threads must hear of when it dies
    pub robust: u64,
    /// where its arguments start, its environment starts and ends
    pub args_at: (u64, u64, u64),
    /// the words for its C library: where, how many bytes
    pub aux_at: (u64, u64),
    /// somebody looks into it (ptrace)
    pub trace: Option<Box<crate::ptrace::Trace>>,
    /// tasks with the same number share directory, root and umask (CLONE_FS)
    pub fs_group: u32,
    /// pidfds of it share this
    pub pidfd: Option<Arc<crate::syscall::pidfd::PidFile>>,
    /// nice value; SCHED_OTHER, FIFO, RR, BATCH, IDLE; real-time priority
    pub nice: i8,
    pub policy: u8,
    pub rtprio: u8,
    /// SCHED_RESET_ON_FORK: what it starts is an ordinary task again
    pub plain_heirs: bool,
    /// CPUs it may run on (one bit each)
    pub cpus: u64,
    pub persona: u32,
    pub limits: [(u64, u64); 16],
    pub seccomp: Option<Arc<crate::seccomp::Filter>>,
    /// what it gave up (landlock)
    pub land: crate::landlock::DomainRef,
    /// where new pages are to be (set_mempolicy)
    pub nodes: crate::syscall::numa::Policy,
    pub sud: Option<crate::seccomp::Sud>,
    /// when the wait of the system call it is in is over (uptime in ns, 0:
    /// never), also while that is made again
    pub deadline: u64,
    /// the clock that was given for that: 0 the uptime, 1 the wall clock, 2 the
    /// uptime and the time the machine slept
    pub by_clock: u8,
    /// the system call it is in has waited already
    pub waited: bool,
    /// nanosleep: where the rest of the time goes if a signal ends it (0:
    /// nowhere; with the highest bit set, two 32-bit words)
    pub rem: u64,
    /// how much longer (ns) a sleep may take, so that it ends together with
    /// others; and what that was when the program started
    pub slack: (u64, u64),
    /// The FIFO this task is opening, and Block::Fifo's count.
    pub opening: Option<(FileRef, u64)>,
    pub fpu: Box<Fpu>,
    pub fs_base: u64,
    pub sig: signal::SigState,
    pub clear_tid: u64,
    /// woken by FUTEX_WAKE: which one of those it waits for, plus one
    pub futex_woken: u32,
    /// The fsync or sync being done in pieces: of what (0: none), since when
    /// (uptime in ms), and the commit it waits for.
    pub saving: (usize, u64, u64),
    /// keyrings (keys.rs)
    pub keys: crate::syscall::keys::Mine,
    /// io_uring
    pub uring: crate::syscall::uring::Mine,
    pub interrupted: bool,
    pub autoreap: bool,
    pub exit_signal: u32,
    pub vfork_parent: u32,
    /// CPU (id + 1) whose stack this task is on; 0 = none. A task is never
    /// reaped or picked by another CPU while it is set.
    pub on_cpu: u32,
    /// The CPU (id + 1) whose run queue this task is on: the one it last
    /// ran on, 0 = any. A CPU runs its own tasks first and steals from the
    /// others only when it has none (cache and TLB affinity).
    pub home: AtomicU32,
    /// its virtual run time there (fair.rs), 0: it is new
    pub vrun: AtomicU64,
    /// it waits for a processor after it slept
    pub woken: AtomicBool,
    pub c32: Compat,
    /// capabilities and the like
    pub cred: cred::Cred,
    pub userns: cred::UserNsRef,
    pub ns: ns::Set,
    /// control group (cgroup.rs)
    pub cgroup: u16,
    pub numbers: ns::Numbers,
    /// prctl: signal when the parent dies, dumpable, adopter of orphans
    pub pdeath: u32,
    pub dumpable: u32,
    /// what of its memory a core dump has (/proc/PID/coredump_filter)
    pub dump_filter: u32,
    /// the user namespace the program was started in
    pub exec_ns: cred::UserNsRef,
    /// /proc/PID/oom_score_adj, and the least value it may get back to
    pub oom_adj: i32, pub oom_min: i32,
    pub subreaper: bool,
    /// A kernel thread: no address space of its own, never returns to ring
    /// 3, takes no signals.
    pub kthread: bool,
    /// Off the CPU in the middle of kernel code (its saved frame continues
    /// in ring 0, with live stack frames above it): it cannot be ended from
    /// outside. `kill` keeps the status for when it is back at the system
    /// call boundary.
    pub kctx: bool,
    /// what the OpenBSD code in compat/bsd knows this task as (its `struct
    /// proc`): made when the task first runs such code, freed with the task
    pub bsd: crate::compat::bsd::Task,
    pub kill: Option<i32>,
}

/// What a task has used, besides its processor time as a whole.
#[derive(Clone, Copy, Default)]
pub struct Used {
    /// inside the kernel, in cycles of the time stamp counter
    pub sys: u64,
    /// pages that were not mapped, and those that came from a disk
    pub minor: u64, pub major: u64,
    /// how often it waited, and how often another one had its turn
    pub gave: u64, pub lost: u64,
    /// the most memory it had (KiB)
    pub rss_kb: u64,
}
impl Used {
    pub fn add(&mut self, o: &Used) {
        self.sys += o.sys; self.minor += o.minor; self.major += o.major; self.gave += o.gave; self.lost += o.lost;
        self.rss_kb = self.rss_kb.max(o.rss_kb);
    }
    /// The part of `us` that was spent in the kernel.
    pub fn sys_us(&self, us: u64) -> u64 { ((self.sys as u128 * 1000 / pit::tsc_khz().max(1) as u128) as u64).min(us) }
}

/// What this processor has counted for the task on it goes to its account.
fn settle(p: &mut Process) {
    let c = crate::arch::smp::this();
    if c.sys_from != 0 { let now = crate::arch::cpu::rdtsc(); c.sys += now.saturating_sub(c.sys_from); c.sys_from = now; }
    let n = core::mem::take(&mut c.sys);
    c.sys_all.store(c.sys_all.load(Ordering::Relaxed) + n, Ordering::Relaxed);
    p.own.sys += n;
    p.own.minor += core::mem::take(&mut c.minor);
    p.own.major += core::mem::take(&mut c.major);
}

/// Processor time (µs) and the rest, of the thread (`who` 1), its process (0)
/// or the children that were waited for (-1).
pub fn used(who: i32) -> (u64, Used) {
    let mut procs = PROCS.lock();
    let Some(p) = procs.get_mut(&current_pid()) else { return (0, Used::default()) };
    settle(p);
    let peak = p.space.as_ref().map_or(0, |s| s.rss_peak() * 4);
    let tgid = p.tgid;
    if who == 1 { let mut u = p.own; u.rss_kb = peak; return (p.used() / 1000, u); }
    let l = procs.get(&tgid);
    if who == -1 { return l.map_or((0, Used::default()), |l| (l.child_us, l.kids)); }
    let mut u = l.map_or(Used::default(), |l| l.dead);
    for p in procs.values().filter(|p| p.tgid == tgid && !gone(p)) { u.add(&p.own); }
    u.rss_kb = u.rss_kb.max(peak);
    (cpu_of(&procs, tgid) / 1000, u)
}

impl Process {
    /// Processor time it has had (ns), up to now.
    pub fn used(&self) -> u64 {
        let here = if self.on_cpu == 0 { 0 } else { pit::uptime_ns().saturating_sub(crate::arch::smp::cpu(self.on_cpu as usize - 1).ran_from) };
        self.cpu_us * 1000 + self.cpu_rest as u64 + here
    }
    pub fn kstack_top(&self) -> u64 { (self.kstack.as_ptr() as u64 + self.kstack.len() as u64) & !0xF }
    pub fn mem_kb(&self) -> u64 { self.space.as_ref().map(|s| s.rss() * 4).unwrap_or(0) }
    pub fn is_leader(&self) -> bool { self.pid == self.tgid }
}

pub const CLONE_NEWNS: u64 = 0x0002_0000;
pub const CLONE_NEWUSER: u64 = 0x1000_0000;

/// What unshare(2) and clone(2) change of a task.
pub struct Spaces { view: Option<Arc<View>>, cwd_at: Option<Arc<Pos>>, userns: cred::UserNsRef, new_user: bool, set: ns::Set }

/// The current task's namespaces after `flags`. Walks paths, so it cannot
/// be called with PROCS locked.
pub fn new_namespaces(flags: u64) -> Result<Spaces, i64> {
    let (set, view, cwd, cwd_in, cwd_at, old, uid, gid, admin) = with_current(|p| (p.ns.clone(), p.view.clone(), p.cwd.clone(), p.cwd_in.clone(), p.cwd_at.clone(), p.userns.clone(), p.uid, p.gid, p.cred.has(cred::CAP_SYS_ADMIN)));
    let new_user = flags & CLONE_NEWUSER != 0;
    let userns = if new_user {
        // in a chroot its new capabilities would lead out of it
        if view.as_ref().is_some_and(|v| crate::fs::mount::chrooted(v)) { return Err(-1); }
        Some(cred::UserNs::new(old, uid, gid)?)
    } else { old };
    if flags & ns::ALL != 0 && !new_user && !admin { return Err(-1); }
    let set = set.unshare(flags, &userns)?;
    let (view, cwd_at) = if flags & CLONE_NEWNS != 0 {
        if !new_user && !admin { return Err(-1); }
        let (v, c) = crate::fs::mount::unshare(view.as_deref(), (&cwd, cwd_in.as_ref()), cwd_at.as_ref(), userns.clone())?;
        (Some(v), c)
    } else { (view, cwd_at) };
    Ok(Spaces { view, cwd_at, userns, new_user, set })
}

impl Spaces {
    pub fn enter(self, p: &mut Process) {
        p.view = self.view;
        p.cwd_at = self.cwd_at;
        p.userns = self.userns;
        p.ns = self.set;
        // every capability in the new namespace, none outside it
        if self.new_user { p.cred = cred::Cred { sgid: p.cred.sgid, no_new_privs: p.cred.no_new_privs, ..cred::Cred::root() }; }
    }
}

/// 32-bit (i386) state of a task. 64-bit programs have some too: they can
/// load selectors and run 32-bit code (Wine).
#[derive(Clone, Copy)]
pub struct Compat {
    pub on: bool,
    /// a program for glibc (elf::Image)
    pub glibc: bool,
    /// TLS descriptors (GDT entries 12-14, set_thread_area)
    pub tls: [u64; 3],
    /// the user's %fs and %gs selectors while it is off the CPU
    pub fs: u16,
    pub gs: u16,
    /// ... and its %ds and %es
    pub ds: u16,
    pub es: u16,
    /// per-thread scratch area below 4 GiB for converting structures
    pub scratch: u64,
    /// the user's GS base (arch_prctl ARCH_SET_GS; Wine keeps its TEB there)
    pub gs_base: u64,
}

impl Default for Compat {
    fn default() -> Self { Compat { on: false, glibc: false, tls: [0; 3], fs: 0, gs: 0, ds: gdt::USER_DS, es: gdt::USER_DS, scratch: 0, gs_base: 0 } }
}

pub mod alarm;
mod fair;
pub mod runq;
pub use runq::{mark, stamp};

pub static PROCS: Mutex<BTreeMap<u32, Process>> = Mutex::new(BTreeMap::new());
static NEXT_PID: AtomicU32 = AtomicU32::new(1);
static AGAIN: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// /proc/sys/kernel/ns_last_pid: the number that was given last, and another one in its place.
pub fn last_pid() -> u32 { let ns = with_current(|p| p.ns.pid.clone()); ns.map_or_else(|| NEXT_PID.load(Ordering::Relaxed).saturating_sub(1), |n| n.last_given()) }
pub fn set_last_pid(v: u32) {
    match with_current(|p| p.ns.pid.clone()) { Some(n) => n.set_last(v), None => { AGAIN.store(true, Ordering::Relaxed); NEXT_PID.store(v + 1, Ordering::Relaxed); } }
}
/// The number of a new task: the next one that is nobody's, not that of a
/// group or a session either; from 300 on again after the largest.
fn fresh_pid(procs: &BTreeMap<u32, Process>) -> u32 {
    let most = crate::sysctl::knobs::PID_MAX.get() as u32;
    let mut k = NEXT_PID.load(Ordering::Relaxed);
    for _ in 0..most {
        if k >= most { k = 300; AGAIN.store(true, Ordering::Relaxed); }
        if !AGAIN.load(Ordering::Relaxed) || !procs.contains_key(&k) && !procs.values().any(|p| p.pgid == k || p.sid == k || p.tgid == k) { break; }
        k += 1;
    }
    NEXT_PID.store(k + 1, Ordering::Relaxed);
    k
}

/// Every address space there is, once.
pub fn spaces() -> Vec<Arc<crate::mm::paging::AddressSpace>> {
    let mut v: Vec<Arc<crate::mm::paging::AddressSpace>> = PROCS.lock().values().filter_map(|p| p.space.clone()).collect();
    v.sort_by_key(|s| Arc::as_ptr(s) as usize);
    v.dedup_by(|a, b| Arc::ptr_eq(a, b));
    v
}

pub fn current_pid() -> u32 { crate::arch::smp::this().current.load(Ordering::Relaxed) }

/// Dead and off every CPU: its stack and address space can go.
fn gone(p: &Process) -> bool { matches!(p.state, State::Zombie(_)) && p.on_cpu == 0 }
/// It ended and nobody waits for it: only its stack is still to be freed.
pub fn no_more(p: &Process) -> bool { matches!(p.state, State::Zombie(_)) && p.autoreap }
/// A live (not exited) process with this pid.
pub fn exists(pid: u32) -> bool { PROCS.lock().get(&pid).map_or(false, |p| !matches!(p.state, State::Zombie(_))) }
/// Is this the program of some task?
pub fn has_program(n: &Arc<crate::fs::vfs::Node>) -> bool { PROCS.lock().values().any(|p| !matches!(p.state, State::Zombie(_)) && p.exe_in.as_ref().is_some_and(|l| Arc::ptr_eq(&l.node, n))) }
pub fn count() -> usize { PROCS.lock().values().filter(|p| p.pid != 0 && p.is_leader()).count() }

/// Run `f` with the current process.
pub fn with_current<R>(f: impl FnOnce(&mut Process) -> R) -> R {
    let mut p = PROCS.lock();
    let cur = p.get_mut(&current_pid()).expect("no current process");
    f(cur)
}

/// Is `pid` a kernel thread? For code without the kernel lock: also "yes"
/// when the process table is in use.
pub fn is_kthread_quiet(pid: u32) -> bool { PROCS.try_lock().map_or(true, |p| p.get(&pid).map_or(true, |p| p.kthread)) }

pub fn current_space() -> Option<Arc<AddressSpace>> { with_current(|p| p.space.clone()) }

fn new_kstack() -> Box<[u8]> { vec![0u8; KSTACK_SIZE].into_boxed_slice() }

fn push_frame(kstack: &mut [u8], tf: &TrapFrame) -> u64 {
    let top = (kstack.as_ptr() as u64 + kstack.len() as u64) & !0xF;
    let at = top - core::mem::size_of::<TrapFrame>() as u64;
    unsafe { *(at as *mut TrapFrame) = *tf; }
    at
}

extern "C" fn idle_loop() -> ! {
    loop { crate::arch::cpu::cli(); crate::drivers::power::rest(); }
}

// ------------------------------------------------------------ creation

fn blank(pid: u32, name: &str, kstack: Box<[u8]>, frame: u64) -> Process {
    Process {
        pid, tgid: pid, ppid: 0, pgid: pid, sid: pid, uid: 0, ruid: 0, suid: 0, gid: 0, rgid: 0, groups: Vec::new(),
        name: String::from(name), exe: String::new(), cmdline: Vec::new(),
        state: State::Ready, gate: Mutex::new(Gate::default()), kstack, frame, space: None, files: Files::new(), cwd: String::from("/"), view: None, cwd_at: None, exe_at: None, cwd_in: None, exe_in: None,
        umask: 0o022, nofile: (DEF_FDS, 65536), start_ms: pit::uptime_ms(), cpu_us: 0, cpu_rest: 0, child_us: 0, dead_us: 0, own: Used::default(), dead: Used::default(), kids: Used::default(), execed: false, ioprio: 0, ports: None, iopl: 0, dbg: None, no_tsc: false, spec: 0, no_huge: false, fs_ids: None, deadline_job: None, stop: 0, report: 0, done: None, robust: 0, args_at: (0, 0, 0), aux_at: (0, 0), trace: None, fs_group: 0, pidfd: None, nice: 0, policy: 0, rtprio: 0, plain_heirs: false, cpus: !0, persona: 0, limits: LIMITS, seccomp: None, land: None, nodes: Default::default(), sud: None, deadline: 0, by_clock: 0, waited: false, rem: 0, slack: (50_000, 50_000), opening: None,
        fpu: fresh_fpu(), fs_base: 0, sig: signal::SigState::new(), clear_tid: 0, futex_woken: 0, saving: (0, 0, 0), keys: Default::default(), uring: Default::default(), interrupted: false,
        autoreap: false, exit_signal: 17, vfork_parent: 0, on_cpu: 0, home: AtomicU32::new(0), vrun: AtomicU64::new(0), woken: AtomicBool::new(false), c32: Compat::default(),
        cred: cred::Cred::root(), userns: None, ns: ns::Set::default(), cgroup: 0, numbers: ns::Numbers::none(), pdeath: 0, dumpable: 1, dump_filter: coredump::FILTER, exec_ns: None, oom_adj: 0, oom_min: 0, subreaper: false,
        kthread: false, kctx: false, kill: None, bsd: crate::compat::bsd::Task::none(),
    }
}

/// Create PID 0 (idle, ring 0) and make it current.
pub fn init() {
    fpu_init();
    let mut kstack = new_kstack();
    let tf = TrapFrame::kernel(idle_loop as *const () as u64, (kstack.as_ptr() as u64 + KSTACK_SIZE as u64 - 0x1000) & !0xF, true);
    let frame = push_frame(&mut kstack, &tf);
    let mut idle = blank(0, "idle", kstack, frame);
    idle.state = State::Running;
    idle.pgid = 0; idle.sid = 0;
    PROCS.lock().insert(0, idle);
    crate::arch::smp::this().current.store(0, Ordering::Relaxed);
}

/// Spawn the first user process (PID 1) from a path in the VFS.
pub fn spawn_init(path: &str, args: &[&str]) -> Result<u32, i64> {
    crate::fs::mount::boot();
    start(path, args, None)
}

/// A program the kernel itself wants to run, as root and outside of every
/// namespace, with `input` to read from. Nobody waits for it.
pub fn helper(path: &str, args: &[&str], input: Option<crate::fs::file::FileRef>) -> Result<u32, i64> {
    let null = || crate::fs::vfs::lookup("/dev/null", true).map(|n| crate::fs::file::open_node(n, String::from("/dev/null"), 2)).unwrap_or_else(|_| crate::fs::file::console());
    start(path, args, Some(input.unwrap_or_else(null)))
}

fn start(path: &str, args: &[&str], input: Option<crate::fs::file::FileRef>) -> Result<u32, i64> {
    let read = |p: &str| crate::fs::vfs::lookup(p, true).map_err(|_| -2i64).and_then(|n| elf::Prog::of(&n, p));
    let (name, mut path) = (path, String::from(path));
    let mut argv: Vec<String> = args.iter().map(|s| String::from(*s)).collect();
    let mut data = read(&path)?;
    // (a script: a first system is often one)
    for depth in 0.. {
        let Some((interp, word)) = data.head.strip_prefix(b"#!").map(|l| {
            let l = l.split(|&c| c == b'\n').next().unwrap_or(l); let l = core::str::from_utf8(&l[..l.len().min(254)]).unwrap_or("").trim();
            let (i, w) = l.split_once([' ', '\t']).unwrap_or((l, "")); (String::from(i), String::from(w.trim()))
        }) else { break };
        if interp.is_empty() { return Err(-8); }
        if depth == 4 { return Err(-40); }
        let rest = argv.iter().skip(1).cloned().collect::<Vec<_>>();
        argv = vec![interp.clone()];
        if !word.is_empty() { argv.push(word); }
        argv.push(core::mem::replace(&mut path, interp)); argv.extend(rest);
        data = read(&path)?;
    }
    let path = path.as_str();
    let space = AddressSpace::new().ok_or(-12i64)?;
    let envp = vec![String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin"), String::from("HOME=/root"), String::from("TERM=linux")];
    let cr = elf::Creds { uid: 0, euid: 0, gid: 0, egid: 0, secure: false };
    let img = elf::load(&space, &data, &argv, &envp, path, &cr, &read)?;
    let pid = fresh_pid(&PROCS.lock());
    let mut kstack = new_kstack();
    let tf = TrapFrame::user(img.entry, img.rsp, img.compat);
    let frame = push_frame(&mut kstack, &tf);
    let con = crate::fs::file::console();
    let mut p = blank(pid, name.rsplit('/').next().unwrap_or(name), kstack, frame);
    p.space = Some(Arc::new(space));
    if input.is_some() { p.autoreap = true; p.exit_signal = 0; }
    p.files = Arc::new(Mutex::new(Files { fds: vec![Some(input.unwrap_or_else(|| con.clone())), Some(con.clone()), Some(con)], cloexec: vec![false; 3] }));
    p.args_at = img.args;
    p.aux_at = img.aux;
    p.c32.on = img.compat; p.c32.glibc = img.glibc;
    p.exe = String::from(path);
    p.cmdline = argv;
    PROCS.lock().insert(pid, p);
    mark(pid);
    Ok(pid)
}

/// A kernel thread, ready to run. `frame(top)` is its first frame, given the
/// top of its new stack (see kthread::spawn).
pub fn new_kthread(name: &str, frame: impl FnOnce(u64) -> TrapFrame) -> u32 {
    let pid = fresh_pid(&PROCS.lock());
    let mut kstack = new_kstack();
    let top = (kstack.as_ptr() as u64 + kstack.len() as u64) & !0xF;
    let at = push_frame(&mut kstack, &frame(top));
    let mut p = blank(pid, name, kstack, at);
    p.kthread = true;
    // in nobody's process group or session: no terminal signal reaches it
    p.pgid = 0; p.sid = 0;
    p.exit_signal = 0;
    PROCS.lock().insert(pid, p);
    mark(pid);
    pid
}

const SIGCHLD: u32 = 17;

pub const CLONE_VM: u64 = 0x100;
pub const CLONE_FS: u64 = 0x200;
pub const CLONE_FILES: u64 = 0x400;
pub const CLONE_SIGHAND: u64 = 0x800;
pub const CLONE_VFORK: u64 = 0x4000;
pub const CLONE_PARENT: u64 = 0x8000;
pub const CLONE_THREAD: u64 = 0x10000;
pub const CLONE_SETTLS: u64 = 0x80000;
pub const CLONE_PARENT_SETTID: u64 = 0x100000;
pub const CLONE_CHILD_CLEARTID: u64 = 0x200000;
pub const CLONE_CHILD_SETTID: u64 = 0x1000000;

/// fork()/vfork()/clone(). `tf` is the parent's syscall frame.
pub fn clone(tf: &TrapFrame, flags: u64, stack: u64, ptid: u64, ctid: u64, tls: u64) -> i64 {
    // the memory of a thread group, and a working directory shared with it,
    // cannot be in two namespaces
    if flags & CLONE_NEWUSER != 0 && flags & (CLONE_THREAD | CLONE_FS) != 0 || flags & CLONE_NEWNS != 0 && flags & CLONE_FS != 0 || flags & ns::NEWPID != 0 && flags & (CLONE_THREAD | CLONE_PARENT) != 0 { return -22; }
    let spaces = if flags & (CLONE_NEWUSER | CLONE_NEWNS | ns::ALL) != 0 { match new_namespaces(flags) { Ok(x) => Some(x), Err(e) => return e } } else { None };
    let mut procs = PROCS.lock();
    let parent = procs.get(&current_pid()).unwrap();
    // RLIMIT_NPROC: tasks of the user
    let (uid, most) = (parent.ruid, parent.limits[6].0);
    if uid != 0 && !parent.capable(cred::CAP_SYS_RESOURCE) && procs.values().filter(|p| p.ruid == uid && !matches!(p.state, State::Zombie(_))).count() as u64 >= most { return -11; }
    if !crate::cgroup::may_fork(parent.cgroup, &procs) { return -11; }
    // where the child is born
    let birth = spaces.as_ref().map_or_else(|| parent.ns.birth(), |s| s.set.birth());
    let thread = flags & CLONE_THREAD != 0;
    if thread && parent.ns.kids.is_some() { return -22; }
    let share_vm = flags & CLONE_VM != 0;
    let space = if share_vm { parent.space.clone() } else {
        match parent.space.as_ref().and_then(|s| s.clone_user()) { Some(s) => Some(Arc::new(s)), None => return -12 }
    };
    let pid = fresh_pid(&procs);
    let numbers = match ns::Numbers::give(birth.clone(), pid) { Ok(n) => n, Err(e) => return e };
    let (known, own) = (ns::inner(&parent.ns.pid, pid), ns::inner(&birth, pid));
    let mut kstack = new_kstack();
    let mut ctf = *tf;
    ctf.set_ret(0);
    if stack != 0 { ctf.rsp = stack; }
    let frame = push_frame(&mut kstack, &ctf);
    // live segment registers: the parent is current. A 64-bit TLS is an FS
    // base, with a null %fs; the base of a real selector is its descriptor's
    let settls = flags & CLONE_SETTLS != 0;
    let (fs, gs) = gdt::user_segs();
    let (ds, es) = gdt::user_ds_es();
    let fs = if settls { 0 } else { fs };
    let c32 = Compat { fs, gs, ds, es, scratch: 0, gs_base: if gdt::is_null(gs) { parent.c32.gs_base } else { 0 }, ..parent.c32 };
    let fs_base = if settls { tls } else if gdt::is_null(fs) { gdt::thread_pointer().unwrap_or(parent.fs_base) } else { 0 };
    let mut fpu = Fpu::zeroed();
    fxsave(&mut fpu); // parent is current: live registers are its state
    let mut child = Process {
        pid, tgid: if thread { parent.tgid } else { pid },
        ppid: if thread || flags & CLONE_PARENT != 0 { parent.ppid } else { parent.tgid },
        pgid: parent.pgid, sid: parent.sid, uid: parent.uid, ruid: parent.ruid, suid: parent.suid, gid: parent.gid, rgid: parent.rgid,
        groups: parent.groups.clone(), name: parent.name.clone(), exe: parent.exe.clone(), cmdline: parent.cmdline.clone(),
        state: State::Ready, gate: Mutex::new(Gate::default()), kstack, frame, space,
        files: if flags & CLONE_FILES != 0 { parent.files.clone() } else { parent.files.lock().duplicate() },
        cwd: parent.cwd.clone(), view: parent.view.clone(), cwd_at: parent.cwd_at.clone(), exe_at: parent.exe_at.clone(), cwd_in: parent.cwd_in.clone(), exe_in: parent.exe_in.clone(), umask: parent.umask, nofile: parent.nofile,
        start_ms: pit::uptime_ms(), cpu_us: 0, cpu_rest: 0, child_us: 0, dead_us: 0, own: Used::default(), dead: Used::default(), kids: Used::default(), execed: false, ioprio: parent.ioprio, ports: parent.ports.clone(), iopl: parent.iopl, no_tsc: parent.no_tsc, spec: parent.spec, no_huge: parent.no_huge, fs_ids: parent.fs_ids, deadline_job: None, stop: 0, report: 0, done: None, robust: 0, args_at: parent.args_at, aux_at: parent.aux_at, trace: None, fs_group: if flags & CLONE_FS != 0 { parent.fs_group } else { new_fs_group() }, pidfd: None, nice: if parent.plain_heirs { parent.nice.max(0) } else { parent.nice }, policy: if parent.plain_heirs { 0 } else { parent.policy }, rtprio: if parent.plain_heirs { 0 } else { parent.rtprio }, plain_heirs: false, cpus: parent.cpus, persona: parent.persona, limits: parent.limits, seccomp: parent.seccomp.clone(), land: parent.land.clone(), nodes: parent.nodes, sud: None, deadline: 0, by_clock: 0, waited: false, rem: 0, slack: (parent.slack.0, parent.slack.0), opening: None,
        fpu, fs_base, dbg: None,
        sig: parent.sig.inherit(share_vm && flags & CLONE_VFORK == 0), clear_tid: if flags & CLONE_CHILD_CLEARTID != 0 { ctid } else { 0 },
        futex_woken: 0, saving: (0, 0, 0), keys: parent.keys.inherit(thread), uring: Default::default(), interrupted: false, autoreap: thread,
        exit_signal: if thread { 0 } else { (flags & 0xff) as u32 },
        vfork_parent: if flags & CLONE_VFORK != 0 { parent.pid } else { 0 },
        on_cpu: 0, home: AtomicU32::new(parent.home.load(Ordering::Relaxed)), vrun: AtomicU64::new(0), woken: AtomicBool::new(false), c32,
        cred: parent.cred, userns: parent.userns.clone(), ns: parent.ns.clone(), cgroup: parent.cgroup, numbers, pdeath: 0, dumpable: parent.dumpable, dump_filter: parent.dump_filter, exec_ns: parent.exec_ns.clone(), oom_adj: parent.oom_adj, oom_min: parent.oom_min, subreaper: thread && parent.subreaper,
        kthread: false, kctx: false, kill: None, bsd: crate::compat::bsd::Task::none(),
    };
    if let Some(s) = spaces { s.enter(&mut child); }
    (child.ns.pid, child.ns.kids) = (birth, None);
    if !share_vm && child.ns.time_born() { if let Some(s) = &child.space { crate::vdso::suit(s, child.ns.time.is_some()); } }
    let child_space = child.space.clone();
    let parent_space = parent.space.clone();
    let parent_tgid = parent.tgid;
    procs.insert(pid, child);
    mark(pid);
    drop(procs);
    if flags & CLONE_PARENT_SETTID != 0 && ptid != 0 {
        if let Some(s) = &parent_space { s.write(ptid, &(known as i32).to_le_bytes()); }
    }
    if flags & CLONE_CHILD_SETTID != 0 && ctid != 0 {
        if let Some(s) = &child_space { s.write(ctid, &(own as i32).to_le_bytes()); }
    }
    if !share_vm && !thread { crate::syscall::ipc::fork(parent_tgid, pid); }
    if flags & CLONE_VFORK == 0 { crate::ptrace::cloned(pid, flags); }
    pid as i64
}

pub fn fork(tf: &TrapFrame) -> i64 { clone(tf, 17, 0, 0, 0, 0) }

/// Mark a task dead. Resources still in use (address space, kernel stack)
/// are released when it is reaped. `status` is a Linux wait status.
pub fn exit_locked(procs: &mut BTreeMap<u32, Process>, pid: u32, status: i32) {
    let mut todo = Vec::new();
    exit_one(procs, pid, status, &mut todo);
    exit_signals(procs, todo);
}

/// Send the signals of tasks that ended. One may end the next task, and that
/// one another (PR_SET_PDEATHSIG, the exit signal of clone): a user can make
/// chains longer than the kernel stack is, so they are followed in a loop.
fn exit_signals(procs: &mut BTreeMap<u32, Process>, mut todo: Vec<(u32, signal::Info)>) {
    while let Some((pid, info)) = todo.pop() {
        let sig = info.sig;
        if sig != signal::SIGKILL { signal::send_group(procs, pid, info); continue; }
        let Some(tgid) = procs.get(&pid).filter(|p| !matches!(p.state, State::Zombie(_))).map(|p| p.tgid) else { continue };
        exit_members(procs, tgid, sig as i32, &mut todo);
    }
}

/// There is news for `p` (a signal, its end): if it computes on another
/// processor, that one looks now and not at its next tick.
pub fn nudge(p: &Process) {
    let on = p.on_cpu as usize;
    if on != 0 && on - 1 != crate::arch::smp::id() { crate::arch::smp::call(on - 1); }
}

/// The end of one task; signals to send for it go to `todo`.
fn exit_one(procs: &mut BTreeMap<u32, Process>, pid: u32, status: i32, todo: &mut Vec<(u32, signal::Info)>) {
    let Some(p) = procs.get_mut(&pid) else { return };
    if matches!(p.state, State::Zombie(_)) { return; }
    if p.kctx {
        // asleep inside the kernel, for a driver: its stack holds work that
        // must be finished or undone by the code that sleeps. It is woken if
        // the sleep allows it, and ends when it gets back to the system call
        // boundary (trap::finish -> deferred_exit)
        if p.kill.is_none() { p.kill = Some(status); KILLS.fetch_add(1, Ordering::Relaxed); }
        crate::kthread::interrupt(pid);
        return;
    }
    if p.kill.take().is_some() { KILLS.fetch_sub(1, Ordering::Relaxed); }
    crate::futex::leave(pid, &core::mem::replace(&mut p.state, State::Zombie(status)));
    nudge(p);
    if p.uring.waiting() { crate::syscall::uring::leave(p, true); }
    // whoever waits for it, or for a file it had
    event();
    runq::died();
    // (it may use them at this moment, without the kernel lock)
    crate::swift::ends(p);
    p.files = Files::new();
    // a mount it was in is free now, not when somebody waits for it
    p.view = None; p.cwd_at = None; p.exe_at = None; p.cwd_in = None; p.exe_in = None;
    let (tgid, ppid, leader, exit_signal, vfork_parent) = (p.tgid, p.ppid, p.pid == p.tgid, p.exit_signal, p.vfork_parent);
    let (pgid, sid, uid, us, group) = (p.pgid, p.sid, p.uid, p.cpu_us, p.cgroup);
    if pid == current_pid() { settle(p); }
    if let Some(s) = &p.space { p.own.rss_kb = s.rss_peak() * 4; }
    let own = p.own;
    crate::cgroup::left(group, us, procs);
    thread_end(procs, pid);
    if vfork_parent != 0 { wake_vfork_locked(procs, pid); }
    // its tracer waits for a thread as well
    if !leader && procs.get(&pid).map_or(0, crate::ptrace::tracer) != 0 { if let Some(p) = procs.get_mut(&pid) { p.autoreap = false; } event(); }
    if !leader { if let Some(l) = procs.get_mut(&tgid) { l.dead_us += us; l.dead.add(&own); } return; }
    for q in crate::ptrace::tracer_gone(procs, tgid) { todo.push((q, signal::Info::new(signal::SIGKILL, signal::SI_KERNEL))); }
    let by = procs.get(&tgid).map_or(0, crate::ptrace::tracer);
    if by != 0 && by != ppid { todo.push((by, signal::Info::child(SIGCHLD, tgid, uid, status, us / 1000))); }
    crate::syscall::ipc::exit(tgid);
    timers::forget(tgid, false);
    crate::fs::locks::exit(tgid);
    if let Some(f) = procs.get(&tgid).and_then(|p| p.pidfd.as_ref()) { f.ended(); }
    crate::drivers::console::release_display(tgid);
    // orphans go to the nearest ancestor that adopts them, or to init
    let (mut heir, mut up) = (procs.get(&tgid).map_or(1, ns::reaper), ppid);
    let first = heir;
    while up > 1 && up != first {
        let Some(q) = procs.get(&up) else { break };
        if q.subreaper && !matches!(q.state, State::Zombie(_)) { heir = up; break; }
        up = q.ppid;
    }
    // the first process of a namespace takes the others with it
    let others = ns::ended(procs, tgid);
    if !others.is_empty() {
        heir = procs.get(&tgid).map_or(1, ns::reaper);
        for &q in &others {
            // (nobody is left to wait for them)
            if let Some(p) = procs.get_mut(&q) { p.autoreap = true; runq::died(); p.exit_signal = 0; }
            todo.push((q, signal::Info::new(signal::SIGKILL, signal::SI_KERNEL)));
        }
    }
    // (taken from the end: the parent hears of it last)
    let us = procs.get(&pid).map_or(0, |p| p.cpu_us + p.dead_us);
    if exit_signal != 0 { todo.push((ppid, signal::Info::child(exit_signal, tgid, uid, status, us / 1000))); }
    // a parent that ignores SIGCHLD does not want to wait for anybody
    if exit_signal == SIGCHLD && procs.get(&ppid).is_some_and(|q| { let a = &q.sig.actions[SIGCHLD as usize]; a.handler == 1 || a.flags & signal::SA_NOCLDWAIT != 0 }) {
        if let Some(p) = procs.get_mut(&pid) { p.autoreap = true; runq::died(); }
    }
    // process groups that somebody could still continue
    let mut groups: Vec<u32> = procs.values().filter(|q| q.ppid == tgid && q.tgid != tgid && q.sid == sid && q.pgid != pgid && q.is_leader()).map(|q| q.pgid).collect();
    // (its own only if it was the one who could: a group that nobody could continue before does not become an orphan now)
    if procs.get(&ppid).is_some_and(|q| q.pgid != pgid && q.sid == sid) { groups.push(pgid); }
    groups.retain(|g| procs.values().any(|q| q.pgid == *g && q.stop != 0));
    groups.dedup();
    for q in procs.values_mut() {
        if q.ppid != tgid || q.tgid == tgid { continue; }
        q.ppid = heir;
        crate::swift::doubt_all();
        // the signal it was cloned with was for its parent, not for init
        if q.is_leader() && !others.contains(&q.pid) { q.exit_signal = SIGCHLD; }
        if q.pdeath != 0 { todo.push((q.pid, signal::Info::from(q.pdeath, signal::SI_USER, tgid, uid, 0))); }
        if let (true, true, State::Zombie(st)) = (heir != 1, q.is_leader(), &q.state) { todo.push((heir, signal::Info::child(SIGCHLD, q.pid, q.uid, *st, q.cpu_us / 1000))); }
    }
    // those left without anybody who can: SIGHUP, and on they go (taken from the end)
    for g in groups {
        if !signal::orphaned(procs, g) { continue; }
        for q in procs.values().filter(|q| q.pgid == g && q.is_leader() && q.pid != tgid) {
            todo.push((q.pid, signal::Info::new(signal::SIGCONT, signal::SI_KERNEL)));
            todo.push((q.pid, signal::Info::new(1, signal::SI_KERNEL)));
        }
    }
    if pid == 1 {
        crate::klog!("\x1b[31mbootd (PID 1) exited with status {:#x} - system halted\x1b[0m", status);
    }
}

/// What ended threads leave in memory that was not there at that moment.
static LEFT: Mutex<Vec<crate::futex::Left>> = Mutex::new(Vec::new());

/// A thread ends, with the process table locked.
fn thread_end(procs: &mut BTreeMap<u32, Process>, pid: u32) {
    let Some(l) = procs.get_mut(&pid).and_then(crate::futex::Left::of) else { return };
    if !l.settle(false, |k| crate::futex::wake_locked(procs, k, 1, u32::MAX)) { LEFT.lock().push(l); crate::services::ask(crate::services::ENDS); }
}

/// The current thread is about to end or to become another program, and
/// nothing is locked: its memory can be fetched.
pub fn leave_memory() {
    let Some(l) = with_current(crate::futex::Left::of) else { return };
    l.settle(true, |k| crate::futex::wake_locked(&mut PROCS.lock(), k, 1, u32::MAX));
}

/// By the thread of services.rs: the rest of `thread_end`.
pub fn settle_ends() {
    for l in core::mem::take(&mut *LEFT.lock()) { l.settle(true, |k| crate::futex::wake_locked(&mut PROCS.lock(), k, 1, u32::MAX)); }
}

/// Exit every task of a thread group (exit_group, fatal signals).
pub fn exit_group_locked(procs: &mut BTreeMap<u32, Process>, tgid: u32, status: i32) {
    let mut todo = Vec::new();
    exit_members(procs, tgid, status, &mut todo);
    exit_signals(procs, todo);
}

fn exit_members(procs: &mut BTreeMap<u32, Process>, tgid: u32, status: i32, todo: &mut Vec<(u32, signal::Info)>) {
    let members: Vec<u32> = procs.values().filter(|p| p.tgid == tgid && p.pid != tgid).map(|p| p.pid).collect();
    for m in members {
        if let Some(p) = procs.get_mut(&m) { p.autoreap = true; runq::died(); }
        exit_one(procs, m, status, todo);
    }
    exit_one(procs, tgid, status, todo);
}

/// execve: a new program did not agree on the signal of clone(2), and may
/// have more rights. It gets SIGCHLD from its children, and its parent from it.
pub fn exec_signals(tgid: u32) {
    for p in PROCS.lock().values_mut() {
        if p.is_leader() && (p.tgid == tgid || p.ppid == tgid) { p.exit_signal = SIGCHLD; }
    }
}

/// Tasks whose end waits for them to leave the kernel (`Process::kill`).
static KILLS: AtomicU32 = AtomicU32::new(0);

/// The current task is about to return to ring 3: if it was killed while it
/// slept in the kernel, it ends here.
pub fn deferred_exit() {
    if !kill_pending() { return; }
    leave_memory();
    let mut procs = PROCS.lock();
    let pid = current_pid();
    let Some(st) = procs.get_mut(&pid).and_then(|p| p.kill.take()) else { return };
    KILLS.fetch_sub(1, Ordering::Relaxed);
    exit_locked(&mut procs, pid, st);
}

/// Has the current task been killed while it slept in the kernel? Long
/// operations look at this between steps and give up.
pub fn kill_pending() -> bool {
    KILLS.load(Ordering::Relaxed) != 0 && with_current(|p| p.kill.is_some())
}

pub fn exit_current(code: i32) {
    leave_memory();
    let mut procs = PROCS.lock();
    let pid = current_pid();
    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
    exit_group_locked(&mut procs, tgid, (code & 0xff) << 8);
}

/// exit(2): only the calling thread, unless it is the last one.
pub fn exit_thread(code: i32) {
    leave_memory();
    let mut procs = PROCS.lock();
    let pid = current_pid();
    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
    let status = (code & 0xff) << 8;
    let others = procs.values().any(|p| p.tgid == tgid && p.pid != pid && p.done.is_none() && !matches!(p.state, State::Zombie(_)));
    if others && pid != tgid {
        exit_locked(&mut procs, pid, status);
    } else if others {
        // main() called pthread_exit: the process ends with its last thread
        if let Some(p) = procs.get_mut(&pid) {
            p.done = Some(status);
            p.sig.mask = !0;
            p.state = State::Blocked(Block::Forever);
            let (sent, queue) = (core::mem::take(&mut p.sig.pending), core::mem::take(&mut p.sig.queue));
            for i in queue { if sent & 1u64 << (i.sig - 1) != 0 { signal::send_group(&mut procs, tgid, i); } }
        }
    } else {
        let status = procs.get(&tgid).and_then(|p| p.done).unwrap_or(status);
        exit_group_locked(&mut procs, tgid, status);
    }
}

/// Kill a process group by signal (terminal ^C etc).
pub fn signal_group(pgid: u32, sig: u32) {
    let mut procs = PROCS.lock();
    let pids: Vec<u32> = procs.values().filter(|p| p.pgid == pgid && p.pid > 1 && p.is_leader()).map(|p| p.pid).collect();
    for pid in pids { signal::send_group(&mut procs, pid, signal::Info::new(sig, signal::SI_KERNEL)); }
}
/// Is anybody left in process group `pgid`?
pub fn group_exists(pgid: u32) -> bool { PROCS.lock().values().any(|p| p.pgid == pgid && p.is_leader() && !matches!(p.state, State::Zombie(_))) }

/// The current task wants to use its controlling terminal (session `sid`,
/// foreground group `fg`): Err if it is in the background and `sig` (SIGTTIN,
/// SIGTTOU) has to be dealt with first. The call is then restarted.
pub fn background(sid: u32, fg: u32, sig: u32) -> Result<(), i64> {
    let (s, pgid, off) = with_current(|p| (p.sid, p.pgid, p.sig.mask & 1u64 << (sig - 1) != 0 || p.sig.actions[sig as usize].handler == 1));
    // (a foreground group that is gone leaves the terminal to the session)
    if sid == 0 || s != sid || pgid == fg || fg == 0 || !group_exists(fg) { return Ok(()); }
    if off { return if sig == signal::SIGTTIN { Err(-5) } else { Ok(()) }; }
    if signal::orphaned(&PROCS.lock(), pgid) { return Err(-5); }
    signal_group(pgid, sig);
    Err(RESTART)
}
/// `background`: block with Block::Forever, the signal ends it.
pub const RESTART: i64 = -512;

/// Options of wait4 and waitid.
pub const WNOHANG: u32 = 1;
pub const WSTOPPED: u32 = 2;
pub const WEXITED: u32 = 4;
pub const WCONTINUED: u32 = 8;
pub const WNOWAIT: u32 = 0x0100_0000;

/// Is `p` a child of process `me` (in group `pgid`) that `target` means?
fn waited(p: &Process, me: u32, pgid: u32, target: i64) -> bool {
    (p.ppid == me && p.tgid != me && p.is_leader() && !(p.autoreap && gone(p)) || crate::ptrace::tracer(p) == me)
        && match target { t if t > 0 => p.pid as i64 == t, 0 => p.pgid == pgid, -1 => true, t => p.pgid as i64 == -t }
}

/// What `p` has to tell a parent that waits with `options`.
fn news(p: &Process, me: u32, options: u32, procs: &BTreeMap<u32, Process>) -> Option<i32> {
    if let Some(t) = &p.trace {
        if t.by == me && !matches!(p.state, State::Zombie(_)) { if let (Some(st), false, 0) = (t.stopped, t.told, p.on_cpu) { return Some(st); } }
        if t.by == me && !p.is_leader() { return match p.state { State::Zombie(st) if gone(p) => Some(st), _ => None }; }
        // (the end of it is the tracer's to know first)
        if t.by != me && matches!(p.state, State::Zombie(_)) || p.ppid != me && !matches!(p.state, State::Zombie(_)) { return None; }
    }
    if let State::Zombie(st) = p.state {
        // a process can be waited for once every thread is gone
        return (options & WEXITED != 0 && gone(p) && !procs.values().any(|t| t.tgid == p.pid && t.pid != p.pid && !gone(t))).then_some(st);
    }
    (p.report != 0 && options & if p.report == 0xffff { WCONTINUED } else { WSTOPPED } != 0).then_some(p.report)
}

/// A child that was waited for: number, wait status, real uid, CPU time (µs).
/// (`pid` as the caller knows it: a reaped task has no numbers any more)
pub struct Waited { pub pid: u32, pub status: i32, pub uid: u32, pub us: u64, pub used: Used }

/// wait4 semantics: Some if a child ended (it is reaped), stopped or went
/// on, Err(-ECHILD) if there is nothing to wait for, Ok(None) would block.
pub fn try_wait(target: i64, options: u32) -> Result<Option<Waited>, i64> {
    let mut procs = PROCS.lock();
    let Some((me, pgid)) = procs.get(&current_pid()).map(|p| (p.tgid, p.pgid)) else { return Err(-10) };
    let mut has_child = false;
    let mut found = None;
    for p in procs.values().filter(|p| waited(p, me, pgid, target)) {
        has_child = true;
        if let Some(status) = news(p, me, options, &procs) { found = Some(Waited { pid: p.pid, status, uid: p.ruid, us: p.cpu_us + p.dead_us, used: { let mut u = p.own; u.add(&p.dead); u } }); break; }
    }
    let Some(mut w) = found else { return if has_child { Ok(None) } else { Err(-10) } };
    let pid = w.pid;
    w.pid = procs.get(&current_pid()).map_or(pid, |p| ns::inner(&p.ns.pid, pid));
    if options & WNOWAIT != 0 { return Ok(Some(w)); }
    if let Some(p) = procs.get_mut(&pid).filter(|p| crate::ptrace::tracer(p) == me) {
        if !matches!(p.state, State::Zombie(_)) {
            if let Some(t) = p.trace.as_mut().filter(|t| t.stopped.is_some() && !t.told) { t.told = true; return Ok(Some(w)); }
        } else if !p.is_leader() { procs.remove(&pid); return Ok(Some(w)); }
        else if p.ppid != me { p.trace = None; event(); return Ok(Some(w)); } // now its parent's turn
    }
    let alive = procs.get_mut(&pid).is_some_and(|p| { p.report = 0; !matches!(p.state, State::Zombie(_)) });
    if !alive {
        let threads: Vec<u32> = procs.values().filter(|t| t.tgid == pid).map(|t| t.pid).collect();
        let (below, kids) = procs.get(&pid).map_or((0, Used::default()), |p| (p.child_us, p.kids));
        for t in threads { if t != current_pid() { procs.remove(&t); } }
        if let Some(l) = procs.get_mut(&me) { l.child_us += w.us + below; l.kids.add(&w.used); l.kids.add(&kids); }
    }
    Ok(Some(w))
}

/// CPU time of a process (µs): its own, and that of the children it waited for.
pub fn cpu_time(tgid: u32) -> (u64, u64) {
    let procs = PROCS.lock();
    (cpu_of(&procs, tgid) / 1000, procs.get(&tgid).map_or(0, |l| l.child_us))
}
/// Its own, in ns.
pub fn cpu_ns(tgid: u32) -> u64 { cpu_of(&PROCS.lock(), tgid) }
pub fn cpu_of(procs: &BTreeMap<u32, Process>, tgid: u32) -> u64 {
    procs.values().filter(|p| p.tgid == tgid && !gone(p)).map(|p| p.used()).sum::<u64>() + procs.get(&tgid).map_or(0, |l| l.dead_us * 1000)
}

// ------------------------------------------------------------ vfork

fn wake_vfork_locked(procs: &mut BTreeMap<u32, Process>, child: u32) {
    let parent = procs.get(&child).map(|c| c.vfork_parent).unwrap_or(0);
    if let Some(c) = procs.get_mut(&child) { c.vfork_parent = 0; }
    if let Some(p) = procs.get_mut(&parent) {
        if let State::Blocked(Block::Vfork(c)) = p.state { if c == child { p.state = State::Ready; mark(parent); crate::ptrace::vfork_over(p, child); } }
    }
}

/// execve finished in a vfork child: let the parent run again.
pub fn vfork_release(pid: u32) { let mut procs = PROCS.lock(); wake_vfork_locked(&mut procs, pid); }

// ------------------------------------------------------------ scheduling

/// Who has to be looked at again? Asking every file of every sleeper after
/// each system call and page fault, with the kernel lock held, stopped a
/// desktop whose programs all start at once. So a sleeper is asked again only
/// when something it depends on has moved:
///  * `EVENTS`: may concern anybody (device interrupts, system calls not
///    known better);
///  * `STAMPS`: one object, a pipe, an eventfd, a timer, an epoll set, an
///    inotify queue, a local socket; several may share a counter, which only
///    costs a look in vain;
///  * `TICKS`: for files without such a counter (terminals, network sockets,
///    devices), every tick and every operation on one of them.
static EVENTS: AtomicU64 = AtomicU64::new(1);
static TICKS: AtomicU64 = AtomicU64::new(1);
static STAMPS: [Count; 1024] = [const { Count { at: AtomicU32::new(0), watched: AtomicU32::new(0) } }; 1024];
/// Where it stands, and how many epoll sets have idle files that hang on it
/// (runq::watch).
struct Count { at: AtomicU32, watched: AtomicU32 }
/// How many there were.
pub fn events() -> u64 { EVENTS.load(Ordering::SeqCst) }
#[inline]
pub fn event() { EVENTS.fetch_add(1, Ordering::Relaxed); runq::moved(); }
/// The clock ticked (first CPU).
pub fn tick_event() { TICKS.fetch_add(1, Ordering::Relaxed); runq::moved(); }
/// Something about a file whose waiters are not known by object: a device interrupt.
pub fn device_event() { tick_event(); }

/// Things without an address whose changes are announced (`tell`), as numbers
/// no address has; the ones with a number behind them have 256 of these.
pub mod thing {
    pub const INPUT: u64 = 0x100;
    pub const TTY: u64 = 0x200;
    pub const SOUND: u64 = 0x300;
    pub const NET: u64 = 0x400;
    pub const MOUNTS: u64 = 0x401;
    pub const LOG: u64 = 0x402;
    /// changes of these are an event for all (`event`)
    pub const ALL: u64 = 0x404;
    pub const PTY: u64 = 0x10000;
}
/// `object` changed: who waits for it looks again.
pub fn tell(object: u64) { stamp(stamp_of(object)); }
/// A number that is another one after each `tell` (for edge-triggered epoll).
pub fn told(object: u64) -> u64 { STAMPS[stamp_of(object) as usize & 1023].at.load(Ordering::Relaxed) as u64 }

/// A counter moved that tasks wait for (Block::Seq).
pub fn bump(c: &'static AtomicU64) { c.fetch_add(1, Ordering::Relaxed); tell(c as *const _ as u64); }
/// `ms` from now, as a deadline.
pub fn soon(ms: u64) -> u64 { pit::uptime_ns().saturating_add(ms.saturating_mul(alarm::MS)) }

/// The wall clock was moved by `d` ns, or the machine slept so long: a wait for
/// a time by such a clock ends sooner or later than was thought.
pub fn clock_moved(d: i64, slept: bool) {
    for p in PROCS.lock().values_mut() {
        if p.by_clock == 0 || p.by_clock == 2 && !slept || p.deadline == 0 { continue; }
        p.deadline = p.deadline.saturating_add_signed(-d).max(1);
        let at = p.deadline;
        if let State::Blocked(Block::Until(dl) | Block::Futex(_, dl) | Block::Seq(_, _, dl)) = &mut p.state { *dl = at; }
        mark(p.pid);
    }
}

/// The counter of an object, from its address or number.
pub fn stamp_of(object: u64) -> u16 { (object.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as u16 }

/// What a sleeper found not ready depends on, and where that stood then.
#[derive(Default)]
pub struct Gate { pub on: Vec<u16>, pub timed: bool, /// a timer runs out (uptime ns)
    pub until: u64, events: u64, ticks: u64, sum: u32, pub listed: runq::Listed }

/// Where the counters `on` stand, and the one for all.
pub fn stand(on: &[u16]) -> (u32, u64) { (on.iter().fold(0, |a, i| a.wrapping_add(STAMPS[*i as usize & 1023].at.load(Ordering::SeqCst))), EVENTS.load(Ordering::SeqCst)) }

impl Gate {
    pub fn forget(&mut self) { self.events = 0; }
    /// Something it depends on moved since then.
    fn moved(&self) -> bool { self.sum != self.sum() }
    fn sum(&self) -> u32 { self.on.iter().fold(0, |a, i| a.wrapping_add(STAMPS[*i as usize & 1023].at.load(Ordering::Relaxed))) }
    /// Nothing moved since the last look (`events` 0: there was none).
    fn still(&self) -> bool {
        self.events == EVENTS.load(Ordering::Relaxed) && (!self.timed || self.ticks == TICKS.load(Ordering::Relaxed)) && self.sum == self.sum()
            && (self.until == 0 || pit::uptime_ns() < self.until)
    }
}

/// Looks at sleepers' files: for an event, a tick, an object of theirs, going
/// to sleep; those that found something; system calls taken for events.
static LOOKS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
/// ... by number
static CALLS: [AtomicU32; 512] = [const { AtomicU32::new(0) }; 512];
/// /proc/sched_debug
pub fn sched_debug() -> String {
    let n = |i: usize| LOOKS[i].load(Ordering::Relaxed);
    let mut s = alloc::format!("uptime_ms {}\nevents {}\nlooks_event {}\nlooks_tick {}\nlooks_object {}\nlooks_new {}\nlooks_ready {}\ncall_events {}\n", pit::uptime_ms(), EVENTS.load(Ordering::Relaxed), n(0), n(1), n(2), n(3), n(4), n(5));
    let procs = PROCS.lock();
    let (mut asleep, mut timed) = (0, Vec::new());
    for p in procs.values() {
        let g = p.gate.lock();
        if g.events != 0 && matches!(p.state, State::Blocked(_)) { asleep += 1; if g.timed { timed.push(p); } }
    }
    s.push_str(&alloc::format!("waiting_for_files {}\non_every_tick {}:", asleep, timed.len()));
    for p in timed { s.push_str(&alloc::format!(" {}({})", p.name, p.pid)); }
    s.push('\n');
    s.push_str(&runq::RUNQ.lock().debug());
    s.push_str(&alarm::report());
    let mut calls: Vec<(u32, usize)> = CALLS.iter().enumerate().map(|(n, c)| (c.load(Ordering::Relaxed), n)).filter(|c| c.0 != 0).collect();
    calls.sort_unstable_by(|a, b| b.cmp(a));
    s.push_str("event_calls");
    for (c, n) in calls.iter().take(16) { s.push_str(&alloc::format!(" {}:{}", n, c)); }
    s.push('\n');
    s
}

/// System calls that make no file ready for anybody (or only a file opened by
/// name, which the look every 64 ms finds). A signal tells its target itself.
pub fn quiet_call(n: u64) -> bool {
    // (semaphores and message queues tell those who wait: `bump`)
    matches!(n, 2 | 4..=15 | 21..=25 | 27..=32 | 35..=39 | 41 | 53 | 56..=58 | 61..=75 | 77 | 79..=102 | 104 | 107 | 108 | 110 | 111 | 128 | 131 | 137 | 138 | 141 | 157 | 158 | 186 | 191..=204
        | 208 | 213 | 217 | 218 | 220..=226 | 228..=230 | 232 | 234 | 240..=244 | 247 | 254 | 257..=271 | 273 | 274 | 280 | 281 | 283 | 284 | 290 | 291 | 293 | 302 | 303 | 309..=311 | 316..=319 | 324 | 332 | 334 | 435 | 437 | 439 | 441 | 449 | 454..=456)
}

/// Before system call `n` on descriptor `fd`: tell those who wait.
pub fn call_event(n: u64, fd: u64) {
    if quiet_call(n) { return; }
    // read, write, close, ioctl, their relatives, the calls on sockets,
    // epoll_ctl, timerfd_settime
    if matches!(n, 0 | 1 | 3 | 16..=20 | 42..=52 | 54 | 55 | 233 | 286 | 288 | 295 | 296 | 299 | 307 | 327 | 328) {
        let Ok(f) = crate::syscall::get_fd(fd) else { return };
        if !crate::fs::file::touched(&f) { device_event(); }
        return;
    }
    LOOKS[5].fetch_add(1, Ordering::Relaxed);
    if let Some(c) = CALLS.get(n as usize) { c.fetch_add(1, Ordering::Relaxed); }
    event();
}

fn condition_met(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    // an entry of an io_uring can go on: the call it waits in is made again,
    // and on the way that is done
    if p.uring.waiting() && matches!(&p.state, State::Blocked(b) if !matches!(b, Block::Sleep(..) | Block::Vfork(_))) && crate::syscall::uring::due(p) { return true; }
    let State::Blocked(b @ (Block::Tty(_) | Block::PipeRead(_) | Block::PipeWrite(_) | Block::Files(..) | Block::Epoll(..))) = &p.state else { return look(p, procs) };
    let dl = match b { Block::Files(_, dl) | Block::Epoll(_, dl) => *dl, _ => 0 };
    let mut g = p.gate.lock();
    if g.still() { return over(dl); }
    let (events, ticks) = (EVENTS.load(Ordering::Relaxed), TICKS.load(Ordering::Relaxed));
    let why = if g.events == 0 { 3 } else if g.events != events { 0 } else if g.timed && g.ticks != ticks { 1 } else { 2 };
    LOOKS[why].fetch_add(1, Ordering::Relaxed);
    let before = moves();
    if look(p, procs) { g.events = 0; LOOKS[4].fetch_add(1, Ordering::Relaxed); return true; }
    g.on.clear();
    g.timed = false;
    g.until = 0;
    match b {
        Block::PipeRead(pp) | Block::PipeWrite(pp) => g.on.push(stamp_of(Arc::as_ptr(pp) as *const u8 as u64)),
        Block::Files(fs, _) => for (f, _) in fs.iter() { crate::fs::file::depends(f, &mut g); },
        Block::Epoll(e, _) => crate::fs::epoll::depends(e, &mut g),
        Block::Tty(n) => g.on.push(stamp_of(thing::TTY + *n as u64)),
        _ => g.timed = true,
    }
    (g.events, g.ticks, g.sum) = (events, ticks, g.sum());
    if moves() != before && look(p, procs) { g.events = 0; return true; }
    false
}
/// How often something was changed without the kernel lock (swift.rs), perhaps
/// between a look and the note of what it depends on.
fn moves() -> u32 { (0..crate::arch::smp::count()).fold(0, |n, i| n.wrapping_add(crate::arch::smp::cpu(i).stamps.load(Ordering::SeqCst))) }

/// The same for others that wait (an entry of an io_uring): `look`, unless
/// nothing in the gate moved since the last time; then `deps` fills it anew.
pub fn gate_check(g: &mut Gate, look: impl Fn() -> bool, deps: impl FnOnce(&mut Gate)) -> bool {
    if g.events != 0 && g.still() { return false; }
    let (events, ticks) = (EVENTS.load(Ordering::Relaxed), TICKS.load(Ordering::Relaxed));
    let before = moves();
    if look() { g.events = 0; return true; }
    g.on.clear();
    g.timed = false;
    g.until = 0;
    deps(g);
    g.on.sort_unstable();
    g.on.dedup();
    (g.events, g.ticks, g.sum) = (events, ticks, g.sum());
    if moves() != before && look() { g.events = 0; return true; }
    false
}
/// What `b` depends on.
pub fn gate_on(b: &Block, g: &mut Gate) {
    match b {
        Block::PipeRead(p) | Block::PipeWrite(p) => g.on.push(stamp_of(Arc::as_ptr(p) as *const u8 as u64)),
        Block::Files(fs, dl) => { for (f, _) in fs.iter() { crate::fs::file::depends(f, g); } if *dl != 0 && (g.until == 0 || *dl < g.until) { g.until = *dl; } }
        Block::Until(t) => if g.until == 0 || *t < g.until { g.until = *t; },
        Block::Seq(s, _, dl) => { g.on.push(stamp_of(*s as *const _ as u64)); if *dl != 0 && (g.until == 0 || *dl < g.until) { g.until = *dl; } }
        Block::Tty(n) => g.on.push(stamp_of(thing::TTY + *n as u64)),
        _ => g.timed = true,
    }
}
/// Is it later than that (0: never)?
#[inline]
fn over(dl: u64) -> bool { dl != 0 && pit::uptime_ns() >= dl }
/// Is this wait over (one that no task's state is needed for)?
pub fn block_over(b: &Block) -> bool {
    match b {
        Block::Tty(n) => crate::tty::has_input(*n as usize),
        Block::PipeRead(pp) => { let g = pp.lock(); !g.buf.is_empty() || g.writers == 0 }
        Block::PipeWrite(pp) => { let g = pp.lock(); g.buf.len() < g.cap || g.readers == 0 }
        Block::Fifo(pp, side, seen) => pp.lock().opened[*side] != *seen,
        Block::Until(t) => over(*t),
        Block::Files(fs, dl) => over(*dl) || fs.iter().any(|(f, ev)| crate::fs::file::poll(f) & (if *ev & crate::fs::file::POLL_EXACT != 0 { *ev & !crate::fs::file::POLL_EXACT } else { *ev | 0x18 }) != 0),
        Block::Epoll(e, dl) => over(*dl) || e.lock().ready(),
        Block::Seq(s, seen, dl) => s.load(Ordering::Relaxed) != *seen || over(*dl),
        _ => true,
    }
}

fn look(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    match &p.state {
        State::Ready | State::Running => true,
        State::Zombie(_) => false,
        State::Blocked(b) => match b {
            Block::Futex(_, dl) => over(*dl),
            Block::Forever => false,
            // (one sent to the process, with its first thread)
            Block::Signal(set, dl) => over(*dl) || p.sig.pending & set != 0 || p.pid != p.tgid && procs.get(&p.tgid).is_some_and(|l| l.sig.pending & l.sig.mask & set != 0),
            Block::Sleep(dl, _) => over(*dl) || crate::kthread::woken(p.pid),
            Block::Vfork(c) => !procs.contains_key(c),
            b @ (Block::Tty(_) | Block::PipeRead(_) | Block::PipeWrite(_) | Block::Fifo(..) | Block::Until(_) | Block::Files(..) | Block::Epoll(..) | Block::Seq(..)) => block_over(b),
            Block::Child(target, options) => {
                let (mut any, mut hit) = (false, false);
                for c in procs.values().filter(|c| waited(c, p.tgid, p.pgid, *target)) { any = true; if news(c, p.tgid, *options, procs).is_some() { hit = true; break; } }
                hit || !any
            }
        },
    }
}

fn runnable(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    if condition_met(p, procs) { return true; }
    // (a sleep in the kernel that cannot be interrupted waits for its wake-up
    // whatever is pending, and kernel threads have no signals)
    matches!(p.state, State::Blocked(_)) && !matches!(p.state, State::Blocked(Block::Sleep(_, false))) && (p.sig.deliverable() != 0 || crate::ptrace::waiting(p))
}

/// A signal has ended the sleep of the current task: tell it how much was left
/// (nanosleep). On its way back to the program, no lock held.
pub fn rest_of_sleep() -> bool {
    let (at, dl, space, narrow) = with_current(|p| (core::mem::take(&mut p.rem), p.deadline, p.space.clone(), p.c32.on));
    let (Some(space), true) = (space, at != 0 && dl != 0) else { return true };
    let left = dl.saturating_sub(pit::uptime_ns());
    let t = [left / 1_000_000_000, left % 1_000_000_000];
    if narrow && at >> 63 != 0 { let mut b = [0u8; 8]; for i in 0..2 { b[i * 4..i * 4 + 4].copy_from_slice(&(t[i].min(i32::MAX as u64) as u32).to_le_bytes()); } space.write(at << 1 >> 1, &b) }
    else { let mut b = [0u8; 16]; for i in 0..2 { b[i * 8..i * 8 + 8].copy_from_slice(&t[i].to_le_bytes()); } space.write(at, &b) }
}

/// Does the running task `p` leave its call to come back to it? (It is not in
/// `Blocked` any more if somebody woke it in the meantime, without the kernel
/// lock: futex::wake_now.)
pub fn leaves(p: &Process) -> bool { matches!(p.state, State::Blocked(_) | State::Ready) }

/// Block the current task; the syscall will be restarted.
pub fn block_current(tf: &mut TrapFrame, b: Block) {
    tf.again();
    with_current(|p| { p.state = State::Blocked(b); p.waited = true; p.gate.get_mut().events = 0; });
}

/// Can `p` be picked by this CPU now?
fn pickable(p: &Process, procs: &BTreeMap<u32, Process>) -> bool { allowed(p, crate::arch::smp::id()) && ready(p, procs) }
/// May `p` run on CPU `c` (sched_setaffinity)?
fn allowed(p: &Process, c: usize) -> bool { crate::cgroup::cpus(p) >> (c & 63) & 1 != 0 }

fn ready(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    crate::drivers::power::may_run(p) && p.pid != 0 && p.on_cpu == 0 && (p.stop == 0 && !crate::ptrace::held(p) && !crate::cgroup::held(p) || p.kctx) && !matches!(p.state, State::Running) && runnable(p, procs)
}

/// Real time (SCHED_FIFO, SCHED_RR): such a task goes before all ordinary ones
/// as soon as it has something to do, on whatever processor notices it first.
/// 0: ordinary. All of them together get 95% of the time of the processors; a
/// program that never stops cannot take the rest from the others.
fn level(p: &Process) -> u8 {
    if p.rtprio == 0 || !matches!(p.policy, 1 | 2 | 6) { return 0; }
    if FAST_US.load(Ordering::Relaxed) > 950_000 * crate::arch::smp::count() as u64 && pit::uptime_us() / 1_000_000 == FAST_SECOND.load(Ordering::Relaxed) { 0 } else { p.rtprio }
}
/// What they had of this second.
static FAST_US: AtomicU64 = AtomicU64::new(0);
static FAST_SECOND: AtomicU64 = AtomicU64::new(0);
fn fast_ran(us: u64) {
    let now = pit::uptime_us();
    let second = now / 1_000_000;
    if FAST_SECOND.swap(second, Ordering::Relaxed) != second { FAST_US.store(0, Ordering::Relaxed); }
    // (what of it was in the second before is not in that one's sum: a little
    // of it counts now, or two such seconds could follow each other in which
    // the others get nothing)
    FAST_US.fetch_add(us.min(now % 1_000_000 + 50_000), Ordering::Relaxed);
}

/// The last real-time task that got its turn on each processor.
static FAST: [AtomicU32; crate::arch::smp::MAX_CPUS] = [const { AtomicU32::new(0) }; crate::arch::smp::MAX_CPUS];

/// Asked on a CPU's tick without the kernel lock: can its program just go on?
/// Every fourth tick looks for signals and the like all the same.
pub fn tick_alone() -> bool {
    let c = crate::arch::smp::this();
    // (entries of an io_uring go on when the timer interrupts their task)
    if crate::syscall::uring::any() { return false; }
    let now = pit::uptime_ns();
    c.current.load(Ordering::Relaxed) != 0 && now + 200_000 < c.cut.load(Ordering::Relaxed) && !alarm::due() && (now / alarm::MS + c.id) % 4 != 0
}

/// The current task gives up the rest of its time slice (sched_yield): the
/// next one in turn runs, if there is one.
pub fn give_way() { crate::arch::smp::this().yielded = true; }

pub fn needs_resched() -> bool {
    let c = crate::arch::smp::this();
    let procs = PROCS.lock();
    let cur = c.current.load(Ordering::Relaxed);
    let me = c.id as usize;
    c.called.store(0, Ordering::Relaxed);
    if cur == 0 {
        let mut q = runq::RUNQ.lock();
        q.refresh(&procs);
        alarm::rearm(true);
        return crate::kthread::urgent() || q.any(me, &procs);
    }
    let Some(p) = procs.get(&cur) else { return true };
    if !crate::drivers::power::may_run(p) { return true; } // suspending: off the CPU
    if !matches!(p.state, State::Running) || (p.stop != 0 || crate::ptrace::held(p) || crate::cgroup::held(p) || crate::cgroup::over(p.cgroup, pit::uptime_ns().saturating_sub(c.ran_from) / 1000)) && !p.kctx { return true; }
    // a kernel thread was woken (by an interrupt handler, as a rule): it
    // runs now, not when this task's time is up
    if !p.kthread && crate::kthread::urgent() { return true; }
    // what this program just did may have woken another: it goes to a processor
    // now, not at the next tick
    let mut q = runq::RUNQ.lock();
    if runq::pending() || alarm::due() {
        q.refresh(&procs);
        alarm::rearm(false);
    }
    if !allowed(p, me) { return true; }
    let (now, mine) = (pit::uptime_ns(), level(p));
    // real time does not wait until somebody's time is up; among equals the
    // next one has its turn after a time slice (SCHED_RR), or if this one says so
    if !q.first.is_empty() {
        let top = q.first.iter().filter_map(|pid| procs.get(pid)).filter(|r| allowed(r, me)).map(level).max().unwrap_or(0);
        if top > mine || top != 0 && top == mine && (c.yielded || p.policy == 2 && now.saturating_sub(c.ran_from) >= crate::sysctl::knobs::RR_SLICE.get().max(1) as u64 * 1_000_000) { return true; }
    }
    let gives = core::mem::take(&mut c.yielded) && q.waits(me);
    if gives && mine == 0 { c.yielded = true; return true; }
    // (one of real time stops now and then to be counted, and then goes on)
    if mine > 0 { return now >= c.cut.load(Ordering::Relaxed); }
    // (it was one, and has had more than such tasks may have)
    if q.running(me).is_some_and(|r| r.0 > 0) && q.waits(me) || now >= c.cut.load(Ordering::Relaxed) { return true; }
    if me == 0 && q.leave_first(p, now) { return true; }
    q.pull(me, &procs, now) && now >= c.cut.load(Ordering::Relaxed)
}

/// Timer bookkeeping.
pub fn tick() {
    // CPUs in tickless idle do not look for work themselves: wake one when
    // something became runnable (a sleep ended, a file got ready)
    if crate::arch::smp::tickless_cpus() > 0 {
        if let Some(procs) = crate::swift::patient(&PROCS) {
            let mut q = runq::RUNQ.lock();
            q.refresh(&procs);
            q.rescue(&procs, pit::uptime_ns());
        }
    }
    timers::tick();
    load_tick();
}

/// When (uptime in ms) somebody next wants the first processor's tick: a
/// callout. `now`: with the next one, for all we know. (Sleeps and timers have
/// their own interrupts: alarm.rs.)
pub fn next_due(now: u64) -> u64 {
    match runq::RUNQ.try_lock() { Some(q) if !q.busy() => crate::kthread::due(), _ => now }
}

/// Load averages over 1, 5 and 15 minutes, 11 bits of fraction: tasks that
/// run or could, looked at every 5 s.
pub static LOAD: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
fn load_tick() {
    static NEXT: AtomicU64 = AtomicU64::new(5000);
    let now = pit::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) { return; }
    let Some(procs) = crate::swift::patient(&PROCS) else { return };
    let running = |p: &Process| matches!(p.state, State::Running) && !p.kthread && p.pid != 0;
    let n = (procs.values().filter(|p| running(p)).count() + runq::RUNQ.lock().ready.iter().filter(|pid| procs.get(pid).is_some_and(|p| !p.kthread)).count()) as u64;
    drop(procs);
    NEXT.store(now + 5000, Ordering::Relaxed);
    for (l, e) in LOAD.iter().zip([1884u64, 2014, 2037]) { l.store((l.load(Ordering::Relaxed) * e + n * 2048 * (2048 - e) + 1024) / 2048, Ordering::Relaxed); }
}

/// The current thread takes the place of its process's first one (execve
/// leaves one thread, and that one has the process's number). The first one
/// goes on under the other number. Returns the current task's new number.
pub fn lead(procs: &mut BTreeMap<u32, Process>, pid: u32) -> u32 {
    let Some(tgid) = procs.get(&pid).map(|p| p.tgid) else { return pid };
    if pid == tgid { return pid; }
    let Some(mut me) = procs.remove(&pid) else { return pid };
    if let Some(mut first) = procs.remove(&tgid) {
        core::mem::swap(&mut me.exit_signal, &mut first.exit_signal);
        core::mem::swap(&mut me.pidfd, &mut first.pidfd);
        core::mem::swap(&mut me.vfork_parent, &mut first.vfork_parent);
        core::mem::swap(&mut me.report, &mut first.report);
        // (its numbers are those of the first thread now)
        core::mem::swap(&mut me.numbers, &mut first.numbers);
        (me.start_ms, me.child_us, me.kids, me.ppid) = (first.start_ms, first.child_us, first.kids, first.ppid);
        me.autoreap = core::mem::replace(&mut first.autoreap, true);
        me.dead_us += first.dead_us;
        me.dead.add(&first.dead);
        first.dead_us = 0;
        first.pid = pid;
        first.done = None;
        // (a task that runs is known by its number there)
        for i in 0..crate::arch::smp::count() {
            let c = &crate::arch::smp::cpu(i).current;
            if c.load(Ordering::Relaxed) == tgid { c.store(pid, Ordering::Relaxed); }
        }
        crate::kthread::renumber(tgid, pid);
        first.gate.get_mut().listed = Default::default();
        procs.insert(pid, first);
        mark(pid);
        runq::died();
    }
    me.pid = tgid;
    me.gate.get_mut().listed = Default::default();
    procs.insert(tgid, me);
    mark(tgid);
    crate::arch::smp::this().current.store(tgid, Ordering::Relaxed);
    tgid
}

pub fn schedule(frame: *mut TrapFrame) -> *mut TrapFrame {
    let c = crate::arch::smp::this();
    let mut procs = PROCS.lock();
    let cur = c.current.load(Ordering::Relaxed);
    let me = c.id as usize;
    let begun = pit::uptime_ns();
    let v = runq::RUNQ.lock().end_or_none(me, begun);
    let yielded = core::mem::take(&mut c.yielded);
    if cur == 0 {
        c.idle_frame = frame as u64;
    } else if let Some(p) = procs.get_mut(&cur) {
        p.frame = frame as u64;
        if let Some(v) = v { p.vrun.store(v, Ordering::Relaxed); }
        let ns = begun.saturating_sub(c.ran_from) + p.cpu_rest as u64;
        let ran = ns / 1000;
        p.cpu_us += ran;
        p.cpu_rest = (ns % 1000) as u32;
        crate::cgroup::ran(p.cgroup, ran);
        if p.rtprio != 0 { fast_ran(ran); }
        settle(p);
        c.sys_from = 0;
        if !matches!(p.state, State::Running) { p.own.gave += 1; } else { p.state = State::Ready; let l = &mut p.gate.get_mut().listed; (l.waits, l.since) = (true, begun); }
        fxsave(&mut p.fpu);
        // 64-bit programs can load selectors too (Wine running 32-bit code).
        // Loading one replaced the base arch_prctl had set (as on Linux)
        (p.c32.fs, p.c32.gs) = gdt::user_segs();
        (p.c32.ds, p.c32.es) = gdt::user_ds_es();
        if !gdt::is_null(p.c32.fs) { p.fs_base = 0; }
        if let Some(t) = gdt::thread_pointer() { p.fs_base = t; }
        if !gdt::is_null(p.c32.gs) { p.c32.gs_base = 0; }
        // still on its stack until the switch, but the kernel lock is only
        // released after it: no other CPU can pick or reap it before
        p.on_cpu = 0;
        // now it is gone, and can be waited for (`news`)
        if matches!(p.state, State::Zombie(_)) {
            let up = [p.ppid, crate::ptrace::tracer(p)];
            for q in procs.values().filter(|q| up.contains(&q.tgid) && matches!(q.state, State::Blocked(Block::Child(..)))) { mark(q.pid); }
        }
    }
    // reap finished threads, never the one whose stack we are on. That need
    // not be `cur`: when a signal ends the task just chosen, trap::deliver_at
    // comes here again without having left the stack of the one before it
    let here = &c as *const _ as u64;
    let under_us = |p: &Process| { let low = p.kstack.as_ptr() as u64; here >= low && here < low + p.kstack.len() as u64 };
    runq::reap(&mut procs, |p| p.pid == cur || under_us(p));
    let mut q = runq::RUNQ.lock();
    if cur != 0 { q.add(cur); }
    q.refresh(&procs);

    c.called.store(0, Ordering::Relaxed);
    // woken kernel threads first, whatever CPU they ran on last
    let mut next = None;
    while let Some(pid) = crate::kthread::take_urgent() {
        if procs.get(&pid).is_some_and(|p| pickable(p, &procs)) { next = Some(pid); break; }
    }
    // then real time: the highest first, those of one level in turn (one with
    // SCHED_FIFO keeps the processor until it says so)
    if next.is_none() && !q.first.is_empty() {
        let from = FAST[me].load(Ordering::Relaxed);
        let here = || q.first.iter().filter_map(|pid| procs.get(pid)).filter(|p| level(p) > 0 && allowed(p, me));
        next = here().max_by_key(|p| (level(p), p.pid == cur && p.policy == 1 && !yielded, p.pid > from, core::cmp::Reverse(p.pid))).map(|p| p.pid);
        if let Some(p) = next { FAST[me].store(p, Ordering::Relaxed); }
    }
    // then the others, as fair.rs says
    let now = pit::uptime_ns();
    if next.is_none() { next = q.pick(me, (yielded && cur != 0).then_some(cur), &procs); }
    c.ran_from = now;
    let Some(next) = next else {
        // if `cur` was rehomed away (e.g. `leave_first`) and is waiting in
        // `ready`, wake its target CPU before this CPU goes idle
        if let Some(p) = procs.get(&cur).filter(|p| cur != 0 && q.ready.binary_search(&p.pid).is_ok()) { q.offer(p, now); }
        // nothing to run: this CPU's idle context, in the kernel address space
        c.current.store(0, Ordering::Release);
        c.hurry = false;
        c.kthread = false;
        c.group = 0;
        c.bsd_curproc = 0;
        crate::arch::cpu::set_curproc(0);
        crate::swift::doubt();
        let k = paging::kernel_pml4();
        crate::arch::cpu::load_space(k);
        gdt::set_ldt(None); // the table may be freed while we sleep
        crate::arch::smp::go_idle();
        alarm::rearm(true);
        return c.idle_frame as *mut TrapFrame;
    };
    q.take(next);
    if let Some(p) = procs.get(&next) {
        let since = { let l = &mut p.gate.lock().listed; l.waits = false; if p.woken.swap(false, Ordering::Relaxed) { l.since } else { 0 } };
        p.home.store(me as u32 + 1, Ordering::Relaxed);
        q.begin(me, p, since, now);
    }
    q.survey(&procs, now);
    if cur != 0 && cur != next { if let Some(p) = procs.get_mut(&cur).filter(|p| matches!(p.state, State::Ready)) { p.own.lost += 1; } }
    // the one that had to go: perhaps another processor has nothing to do
    if let Some(p) = procs.get(&cur).filter(|p| cur != next && q.ready.binary_search(&p.pid).is_ok()) { q.offer(p, now); }
    drop(q);
    let met = procs.get(&next).map(|p| condition_met(p, &procs)).unwrap_or(true);
    let p = procs.get_mut(&next).unwrap();
    // woken by a signal, not by its condition
    if !met { p.interrupted = true; c.rem = p.rem != 0; }
    crate::futex::leave(next, &core::mem::replace(&mut p.state, State::Running));
    p.on_cpu = me as u32 + 1;
    c.hurry = level(p) > 0;
    c.kthread = p.kthread;
    c.group = p.cgroup;
    crate::arch::smp::go_busy();
    alarm::rearm(false);
    c.current.store(next, Ordering::Release);
    c.bsd_curproc = p.bsd.ptr();
    crate::arch::cpu::set_curproc(c.bsd_curproc);
    let top = p.kstack_top();
    crate::arch::gate::set_kernel_stack(top);
    let cr3 = match &p.space { Some(s) => s.pml4, None => paging::kernel_pml4() };
    crate::arch::cpu::load_space(cr3);
    crate::arch::spec::switch(cr3, p.spec);
    fxrstor(&p.fpu);
    gdt::set_tls(&p.c32.tls);
    gdt::set_ldt(p.space.as_ref().and_then(|s| s.ldt.lock().as_ref().map(|t| t.as_ptr() as u64)));
    // after the tables they refer to
    gdt::load_fs(p.c32.fs, p.fs_base);
    gdt::load_gs(p.c32.gs, p.c32.gs_base);
    gdt::load_ds_es(p.c32.ds, p.c32.es);
    crate::arch::cpu::allow_tsc(!p.no_tsc);
    crate::arch::cpu::set_debug(p.dbg.as_deref());
    let f = p.frame as *mut TrapFrame;
    // (in the middle of a call: its time in the kernel goes on)
    c.sys_from = if p.kthread || unsafe { (*f).from_user() } { 0 } else { crate::arch::cpu::rdtsc() };
    crate::swift::starts(p);
    drop(procs);
    f
}

/// The task on this CPU has exited (killed from another CPU while running):
/// it must not run any more kernel code.
pub fn current_dead() -> bool {
    let cur = current_pid();
    if cur == 0 { return false; }
    PROCS.lock().get(&cur).map(|p| matches!(p.state, State::Zombie(_))).unwrap_or(true)
}

/// Memory has run out: kill the program that holds most of it (never init).
/// False if there is none to kill.
pub fn kill_largest() -> bool { kill_largest_of(None).is_some() }
/// Only among the tasks of these control groups. None: there is none to end;
/// false: the last one is on its way out still.
pub fn kill_largest_of(groups: Option<&[bool]>) -> Option<bool> {
    // the one before is on its way out: its threads end one after the other,
    // and its memory is back only after the last. Ending more programs in the
    // meantime would end them all.
    static VICTIM: Mutex<Option<(alloc::sync::Weak<AddressSpace>, u64)>> = Mutex::new(None);
    // (or has ended, and only its pages have to be given back)
    if crate::mm::paging::graves() { crate::mm::paging::bury(4096); return Some(false); }
    let now = pit::uptime_ms();
    let mut last = VICTIM.lock();
    if last.as_ref().is_some_and(|(space, until)| space.strong_count() != 0 && now < *until) { return Some(false); }
    // (a buffer whose last mapping has gone counts for nobody any more)
    crate::drivers::drm::settle();
    let total = crate::mm::pmm::stats().0 as i64;
    let mut procs = PROCS.lock();
    let victim = procs.iter().filter(|(pid, p)| **pid == p.tgid && p.tgid > 1 && !matches!(p.state, State::Zombie(_)))
        .filter(|(_, p)| p.oom_adj != -1000 && p.kill.is_none() && groups.is_none_or(|g| g.get(p.cgroup as usize) == Some(&true)))
        .filter_map(|(pid, p)| p.space.as_ref().map(|s| { let (r, away) = s.pages(); let r = r + away + crate::compat::payers::held(*pid, p.start_ms, r); (r as i64 + p.oom_adj as i64 * total / 1000, r, *pid, s.clone(), p.name.clone()) })).max_by_key(|v| v.0);
    let (_, pages, pid, space, name) = victim?;
    crate::klog!("\x1b[31mOut of memory{}: killed {} (process {}, {} MiB)\x1b[0m", if groups.is_some() { " in a control group" } else { "" }, name, pid, pages / 256);
    *last = Some((Arc::downgrade(&space), now + 5000));
    drop(space);
    // (the caller goes on after this: its own process ends at the signal)
    if procs.get(&current_pid()).is_some_and(|p| p.tgid == pid) { return signal::send_group(&mut procs, pid, signal::Info::new(9, signal::SI_KERNEL)).then_some(true); }
    exit_group_locked(&mut procs, pid, 9);
    Some(true)
}

/// /proc/PID/oom_score_adj
pub fn oom_adj(pid: u32) -> i32 { let g = PROCS.lock(); g.get(&pid).and_then(|p| g.get(&p.tgid)).map_or(0, |p| p.oom_adj) }

/// Demand paging entry point for the current task.
/// Whether the current program has a mapping at `addr`.
pub fn mapped(addr: u64) -> bool {
    let space = PROCS.lock().get(&current_pid()).and_then(|p| p.space.clone());
    space.is_some_and(|s| s.find_vma(addr).is_some())
}

/// May the program run what is at this address?
pub fn runs(addr: u64) -> bool {
    let space = PROCS.lock().get(&current_pid()).and_then(|p| p.space.clone());
    space.and_then(|s| s.find_vma(addr)).is_some_and(|m| m.prot & 4 != 0)
}

pub fn handle_fault(addr: u64, write: bool) -> bool {
    if addr >= 0x0000_8000_0000_0000 { return false; }
    match crate::swift::patient(&PROCS) {
        Some(procs) => {
            let space = procs.get(&current_pid()).and_then(|p| p.space.clone());
            drop(procs);
            space.map(|s| s.fault(addr, write)).unwrap_or(false)
        }
        None => false,
    }
}

/// Get the page of a file that is mapped at `addr` from the disk, without
/// keeping the others from the kernel (nothing is held here).
pub fn bring(addr: u64) {
    let Some(space) = PROCS.lock().get(&current_pid()).and_then(|p| p.space.clone()) else { return };
    let Some(m) = space.find_vma(addr) else { return };
    if crate::mm::swap::bring(&space, &m, addr & !0xfff) { return; }
    let page = (addr & !0xfff) - m.start;
    match &m.backing {
        crate::mm::paging::Backing::Shm { obj, offset, .. } => { obj.bring((offset + page) / 4096, true); }
        crate::mm::paging::Backing::File { node, offset } => {
            let o = match &node.inner.lock().kind { crate::fs::vfs::Kind::Shm(o) => o.clone(), _ => return };
            o.bring((offset + page) / 4096, true);
        }
        _ => {}
    }
}

#[repr(C)]
pub struct ProcInfo {
    pub pid: u32, pub ppid: u32, pub uid: u32, pub pgid: u32,
    pub state: u8, pub _pad: [u8; 7],
    pub cpu_ms: u64, pub mem_kb: u64, pub start_ms: u64,
    pub name: [u8; 32],
}

pub fn list(out: &mut [ProcInfo]) -> usize {
    let procs = PROCS.lock();
    let mut n = 0;
    let ns = procs.get(&current_pid()).and_then(|p| p.ns.pid.clone());
    let num = |v: u32| ns::inner(&ns, v);
    for p in procs.values() {
        if p.pid == 0 || !ns::visible(&ns, p) || !p.is_leader() || n >= out.len() { continue; }
        let mut name = [0u8; 32];
        let b = p.name.as_bytes();
        name[..b.len().min(31)].copy_from_slice(&b[..b.len().min(31)]);
        out[n] = ProcInfo {
            pid: num(p.pid), ppid: num(p.ppid), uid: p.uid, pgid: num(p.pgid),
            state: if p.stop != 0 { b'T' } else { match p.state { State::Running => b'R', State::Ready => b'R', State::Blocked(_) => b'S', State::Zombie(_) => b'Z' } },
            _pad: [0; 7], cpu_ms: (p.cpu_us + p.dead_us) / 1000, mem_kb: p.mem_kb(), start_ms: p.start_ms, name,
        };
        n += 1;
    }
    n
}

/// Directory, root and umask belong to everybody created with CLONE_FS: the
/// threads of a process, and children that asked for it (a browser's sandbox
/// changes its root from such a child).
pub fn with_fs(f: impl Fn(&mut Process)) {
    let mut procs = PROCS.lock();
    let Some(group) = procs.get(&current_pid()).map(|p| p.fs_group) else { return };
    // (`ends`: nobody looks at the old directory any more)
    for p in procs.values_mut().filter(|p| p.fs_group == group && !matches!(p.state, State::Zombie(_))) { crate::swift::ends(p); f(p); }
}
static FS_GROUP: AtomicU32 = AtomicU32::new(1);
fn new_fs_group() -> u32 { FS_GROUP.fetch_add(1, Ordering::Relaxed) }
/// From now on the task has a directory, root and umask of its own.
pub fn own_fs(p: &mut Process) { p.fs_group = new_fs_group(); }
/// execve: a new program shares them with no other process.
pub fn exec_fs() {
    let mut procs = PROCS.lock();
    let Some((tgid, group)) = procs.get(&current_pid()).map(|p| (p.tgid, p.fs_group)) else { return };
    if procs.values().any(|p| p.fs_group == group && p.tgid != tgid && !matches!(p.state, State::Zombie(_))) {
        if let Some(p) = procs.get_mut(&current_pid()) { own_fs(p); }
    }
}
