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
use crate::fs::mount::{Pos, View};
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
    Until(u64), // uptime ms
    /// poll/select/epoll/sockets: wake when any file is ready or at deadline (0 = none)
    Files(Vec<(FileRef, u16)>, u64),
    /// epoll_wait: wake when the set has something to report, or at deadline
    Epoll(crate::fs::epoll::EpollRef, u64),
    /// any of these (key, bits), until the deadline (ms, 0: none)
    Futex(Vec<(crate::futex::Key, u32)>, u64),
    /// until a counter is no longer this, or the deadline
    Seq(&'static AtomicU64, u64, u64),
    Vfork(u32),
    Forever,
    /// Asleep in the middle of kernel code (kthread::ksleep): wake-up comes
    /// from kwakeup, at the deadline (uptime ms, 0 = none), or, if the sleep
    /// may be interrupted, from a signal
    Sleep(u64, bool),
}

pub enum State { Ready, Running, Blocked(Block), Zombie(i32) }

pub struct Files { pub fds: Vec<Option<FileRef>>, pub cloexec: Vec<bool> }
pub type FilesRef = Arc<Mutex<Files>>;

impl Files {
    pub fn new() -> FilesRef { Arc::new(Mutex::new(Files { fds: Vec::new(), cloexec: Vec::new() })) }
    pub fn duplicate(&self) -> FilesRef { Arc::new(Mutex::new(Files { fds: self.fds.clone(), cloexec: self.cloexec.clone() })) }
}

/// User FPU/vector state: the fxsave image, or the XSAVE area (AVX, AVX-512)
/// when the CPU has it. FPU_MAX covers x87..AVX-512 (AMX is left off).
pub const FPU_MAX: usize = 4096;
#[repr(C, align(64))]
#[derive(Clone)]
pub struct Fpu(pub [u8; FPU_MAX]);
impl Fpu { pub fn zeroed() -> Box<Fpu> { unsafe { Box::new_zeroed().assume_init() } } }
static XSAVE_ON: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static XSAVE_SIZE: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(512);
static XCR0: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(3);
/// Bytes of user FPU state (512 without XSAVE).
pub fn fpu_size() -> usize { XSAVE_SIZE.load(Ordering::Relaxed) }
pub fn xcr0() -> u64 { XCR0.load(Ordering::Relaxed) }
pub fn xsave_on() -> bool { XSAVE_ON.load(Ordering::Relaxed) }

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
    /// the program itself: /proc/PID/exe is it even when its name is gone
    pub exe_node: Option<Arc<crate::fs::vfs::Node>>,
    pub umask: u32,
    /// RLIMIT_NOFILE (soft, hard)
    pub nofile: (usize, usize),
    pub start_ms: u64,
    pub cpu_us: u64,
    /// of its children that were waited for, and of its threads that ended
    pub child_us: u64,
    pub dead_us: u64,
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
    pub deadline: u64,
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
    pub home: u32,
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

impl Process {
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
    let (set, view, cwd, cwd_at, old, uid, gid, admin) = with_current(|p| (p.ns.clone(), p.view.clone(), p.cwd.clone(), p.cwd_at.clone(), p.userns.clone(), p.uid, p.gid, p.cred.has(cred::CAP_SYS_ADMIN)));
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
        let (v, c) = crate::fs::mount::unshare(view.as_deref(), &cwd, cwd_at.as_ref(), userns.clone())?;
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

pub mod runq;
pub use runq::{mark, stamp};

pub static PROCS: Mutex<BTreeMap<u32, Process>> = Mutex::new(BTreeMap::new());
static NEXT_PID: AtomicU32 = AtomicU32::new(1);
static FPU_INIT: Mutex<Option<Box<Fpu>>> = Mutex::new(None);

pub fn current_pid() -> u32 { crate::arch::smp::this().current.load(Ordering::Relaxed) }

/// Dead and off every CPU: its stack and address space can go.
fn gone(p: &Process) -> bool { matches!(p.state, State::Zombie(_)) && p.on_cpu == 0 }
/// A live (not exited) process with this pid.
pub fn exists(pid: u32) -> bool { PROCS.lock().get(&pid).map_or(false, |p| !matches!(p.state, State::Zombie(_))) }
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

// ------------------------------------------------------------ FPU / SSE

#[inline] fn fxsave(f: &mut Fpu) {
    unsafe {
        if xsave_on() { core::arch::asm!("xsave64 [{}]", in(reg) f.0.as_mut_ptr(), in("eax") u32::MAX, in("edx") u32::MAX, options(nostack)); }
        else { core::arch::asm!("fxsave64 [{}]", in(reg) f.0.as_mut_ptr(), options(nostack)); }
    }
}
#[inline] fn fxrstor(f: &Fpu) {
    unsafe {
        if xsave_on() { core::arch::asm!("xrstor64 [{}]", in(reg) f.0.as_ptr(), in("eax") u32::MAX, in("edx") u32::MAX, options(nostack)); }
        else { core::arch::asm!("fxrstor64 [{}]", in(reg) f.0.as_ptr(), options(nostack)); }
    }
}
/// Make an XSAVE image from user memory safe for xrstor (a bad header or
/// reserved MXCSR bits would fault in the kernel).
pub fn sanitize_fpu(f: &mut Fpu) {
    let mx = u32::from_le_bytes(f.0[24..28].try_into().unwrap()) & 0xFFFF;
    f.0[24..28].copy_from_slice(&mx.to_le_bytes());
    if xsave_on() {
        let bv = u64::from_le_bytes(f.0[512..520].try_into().unwrap()) & xcr0();
        f.0[512..520].copy_from_slice(&bv.to_le_bytes());
        for b in &mut f.0[520..576] { *b = 0; } // XCOMP_BV (standard format) and reserved
    }
}
pub fn fxsave_current(f: &mut Fpu) { fxsave(f); }
pub fn fxrstor_from(f: &Fpu) { fxrstor(f); }

/// The registers of SSE, which the AES instructions use. (An encrypted root is
/// opened before there are programs.)
pub fn sse_on() {
    unsafe {
        let mut cr0 = crate::arch::cpu::read_cr0();
        cr0 &= !(1 << 2); // EM
        cr0 |= 1 << 1;    // MP
        cr0 &= !(1 << 3); // TS
        crate::arch::cpu::write_cr0(cr0);
        crate::arch::cpu::write_cr4(crate::arch::cpu::read_cr4() | (1 << 9) | (1 << 10)); // OSFXSR, OSXMMEXCPT
    }
}

/// Enable SSE for user mode (the kernel itself is soft-float and never
/// touches vector registers) and capture a clean initial FPU image.
pub fn fpu_init() {
    sse_on();
    unsafe {
        // XSAVE: AVX/AVX2 (and AVX-512) for user programs, llvmpipe above all
        let c1 = crate::arch::cpu::cpuid(1, 0);
        if c1.ecx & (1 << 26) != 0 && crate::arch::cpu::cpuid(0, 0).eax >= 0xD {
            let supported = { let d = crate::arch::cpu::cpuid(0xD, 0); d.eax as u64 | (d.edx as u64) << 32 };
            let mut want = 3u64; // x87, SSE
            if c1.ecx & (1 << 28) != 0 { want |= 4; } // AVX
            if crate::arch::cpu::cpuid(7, 0).ebx & (1 << 16) != 0 && supported & 0xE0 == 0xE0 { want |= 0xE0; } // AVX-512
            want &= supported;
            crate::arch::cpu::write_cr4(crate::arch::cpu::read_cr4() | (1 << 18)); // OSXSAVE
            core::arch::asm!("xsetbv", in("ecx") 0u32, in("eax") want as u32, in("edx") (want >> 32) as u32, options(nostack));
            let size = crate::arch::cpu::cpuid(0xD, 0).ebx as usize;
            if size <= FPU_MAX && size >= 576 {
                XCR0.store(want, Ordering::Relaxed);
                XSAVE_SIZE.store(size, Ordering::Relaxed);
                XSAVE_ON.store(true, Ordering::Relaxed);
                crate::klog!("cpu: XSAVE on, {} bytes of state{}{}", size, if want & 4 != 0 { ", AVX" } else { "" }, if want & 0xE0 != 0 { ", AVX-512" } else { "" });
            } else {
                core::arch::asm!("xsetbv", in("ecx") 0u32, in("eax") 3u32, in("edx") 0u32, options(nostack));
            }
        }
        core::arch::asm!("fninit", options(nostack));
        let mxcsr: u32 = 0x1F80;
        core::arch::asm!("ldmxcsr [{}]", in(reg) &mxcsr, options(nostack));
    }
    let mut f = Fpu::zeroed();
    fxsave(&mut f);
    *FPU_INIT.lock() = Some(f);
}

pub fn fresh_fpu() -> Box<Fpu> {
    let g = FPU_INIT.lock();
    match g.as_ref() { Some(f) => f.clone(), None => Fpu::zeroed() }
}

// ------------------------------------------------------------ creation

fn blank(pid: u32, name: &str, kstack: Box<[u8]>, frame: u64) -> Process {
    Process {
        pid, tgid: pid, ppid: 0, pgid: pid, sid: pid, uid: 0, ruid: 0, suid: 0, gid: 0, rgid: 0, groups: Vec::new(),
        name: String::from(name), exe: String::new(), cmdline: Vec::new(),
        state: State::Ready, gate: Mutex::new(Gate::default()), kstack, frame, space: None, files: Files::new(), cwd: String::from("/"), view: None, cwd_at: None, exe_at: None, exe_node: None,
        umask: 0o022, nofile: (DEF_FDS, 65536), start_ms: pit::uptime_ms(), cpu_us: 0, child_us: 0, dead_us: 0, stop: 0, report: 0, done: None, robust: 0, args_at: (0, 0, 0), trace: None, fs_group: 0, pidfd: None, nice: 0, policy: 0, rtprio: 0, plain_heirs: false, cpus: !0, persona: 0, limits: LIMITS, seccomp: None, deadline: 0, opening: None,
        fpu: fresh_fpu(), fs_base: 0, sig: signal::SigState::new(), clear_tid: 0, futex_woken: 0, saving: (0, 0, 0), uring: Default::default(), interrupted: false,
        autoreap: false, exit_signal: 17, vfork_parent: 0, on_cpu: 0, home: 0, c32: Compat::default(),
        cred: cred::Cred::root(), userns: None, ns: ns::Set::default(), cgroup: 0, numbers: ns::Numbers::none(), pdeath: 0, dumpable: 1, exec_ns: None, oom_adj: 0, oom_min: 0, subreaper: false,
        kthread: false, kctx: false, kill: None, bsd: crate::compat::bsd::Task::none(),
    }
}

/// Create PID 0 (idle, ring 0) and make it current.
pub fn init() {
    fpu_init();
    let mut kstack = new_kstack();
    let mut tf = TrapFrame {
        rip: idle_loop as *const () as u64, cs: gdt::KERNEL_CS as u64, ss: gdt::KERNEL_DS as u64,
        rflags: 0x202, rsp: 0, ..Default::default()
    };
    tf.rsp = (kstack.as_ptr() as u64 + KSTACK_SIZE as u64 - 0x1000) & !0xF;
    let frame = push_frame(&mut kstack, &tf);
    let mut idle = blank(0, "idle", kstack, frame);
    idle.state = State::Running;
    idle.pgid = 0; idle.sid = 0;
    PROCS.lock().insert(0, idle);
    crate::arch::smp::this().current.store(0, Ordering::Relaxed);
}

/// Spawn the first user process (PID 1) from a path in the VFS.
pub fn spawn_init(path: &str, args: &[&str]) -> Result<u32, i64> {
    let read = |p: &str| crate::fs::vfs::lookup(p, true).map_err(|_| -2i64).and_then(|n| elf::Prog::of(&n, p));
    let data = read(path)?;
    let space = AddressSpace::new().ok_or(-12i64)?;
    let argv: Vec<String> = args.iter().map(|s| String::from(*s)).collect();
    let envp = vec![String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin"), String::from("HOME=/root"), String::from("TERM=linux")];
    let cr = elf::Creds { uid: 0, euid: 0, gid: 0, egid: 0, secure: false };
    let img = elf::load(&space, &data, &argv, &envp, path, &cr, &read)?;
    let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
    let mut kstack = new_kstack();
    let tf = TrapFrame {
        rip: img.entry, cs: if img.compat { gdt::USER32_CS } else { gdt::USER_CS } as u64, ss: gdt::USER_DS as u64, rflags: 0x202, rsp: img.rsp,
        rdi: img.rsp, ..Default::default()
    };
    let frame = push_frame(&mut kstack, &tf);
    let con = crate::fs::file::console();
    let mut p = blank(pid, path.rsplit('/').next().unwrap_or(path), kstack, frame);
    p.space = Some(Arc::new(space));
    p.files = Arc::new(Mutex::new(Files { fds: vec![Some(con.clone()), Some(con.clone()), Some(con)], cloexec: vec![false; 3] }));
    p.args_at = img.args;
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
    let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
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
/// A 32-bit task was cloned: the child gets the caller's i386 registers
/// (the native call clobbered some), eax 0, the new stack, and the TLS
/// descriptor of CLONE_SETTLS (`struct user_desc`).
pub fn compat_child(pid: u32, regs: &TrapFrame, stack: u32, tls: Option<(usize, u64)>) {
    let mut procs = PROCS.lock();
    let fs_base = procs.get(&current_pid()).map_or(0, |p| p.fs_base);
    let Some(c) = procs.get_mut(&pid) else { return };
    let f = unsafe { &mut *(c.frame as *mut TrapFrame) };
    let (rip, cs, ss) = (f.rip, f.cs, f.ss);
    *f = TrapFrame { rax: 0, rip, cs, ss, ..*regs };
    if stack != 0 { f.rsp = stack as u64; }
    if let Some((i, d)) = tls { c.c32.tls[i] = d; }
    // here CLONE_SETTLS set a descriptor, not the FS base: %fs is the parent's
    c.c32.fs = gdt::user_segs().0;
    c.fs_base = if gdt::is_null(c.c32.fs) { fs_base } else { 0 };
}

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
    let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
    let numbers = match ns::Numbers::give(birth.clone(), pid) { Ok(n) => n, Err(e) => return e };
    let (known, own) = (ns::inner(&parent.ns.pid, pid), ns::inner(&birth, pid));
    let mut kstack = new_kstack();
    let mut ctf = *tf;
    ctf.rax = 0;
    if stack != 0 { ctf.rsp = stack; }
    let frame = push_frame(&mut kstack, &ctf);
    // live segment registers: the parent is current. A 64-bit TLS is an FS
    // base, with a null %fs; the base of a real selector is its descriptor's
    let settls = flags & CLONE_SETTLS != 0;
    let (fs, gs) = gdt::user_segs();
    let (ds, es) = gdt::user_ds_es();
    let fs = if settls { 0 } else { fs };
    let c32 = Compat { fs, gs, ds, es, scratch: 0, gs_base: if gdt::is_null(gs) { parent.c32.gs_base } else { 0 }, ..parent.c32 };
    let fs_base = if settls { tls } else if gdt::is_null(fs) { parent.fs_base } else { 0 };
    let mut fpu = Fpu::zeroed();
    fxsave(&mut fpu); // parent is current: live registers are its state
    let mut child = Process {
        pid, tgid: if thread { parent.tgid } else { pid },
        ppid: if thread || flags & CLONE_PARENT != 0 { parent.ppid } else { parent.tgid },
        pgid: parent.pgid, sid: parent.sid, uid: parent.uid, ruid: parent.ruid, suid: parent.suid, gid: parent.gid, rgid: parent.rgid,
        groups: parent.groups.clone(), name: parent.name.clone(), exe: parent.exe.clone(), cmdline: parent.cmdline.clone(),
        state: State::Ready, gate: Mutex::new(Gate::default()), kstack, frame, space,
        files: if flags & CLONE_FILES != 0 { parent.files.clone() } else { parent.files.lock().duplicate() },
        cwd: parent.cwd.clone(), view: parent.view.clone(), cwd_at: parent.cwd_at.clone(), exe_at: parent.exe_at.clone(), exe_node: parent.exe_node.clone(), umask: parent.umask, nofile: parent.nofile,
        start_ms: pit::uptime_ms(), cpu_us: 0, child_us: 0, dead_us: 0, stop: 0, report: 0, done: None, robust: 0, args_at: parent.args_at, trace: None, fs_group: if flags & CLONE_FS != 0 { parent.fs_group } else { new_fs_group() }, pidfd: None, nice: if parent.plain_heirs { parent.nice.max(0) } else { parent.nice }, policy: if parent.plain_heirs { 0 } else { parent.policy }, rtprio: if parent.plain_heirs { 0 } else { parent.rtprio }, plain_heirs: false, cpus: parent.cpus, persona: parent.persona, limits: parent.limits, seccomp: parent.seccomp.clone(), deadline: 0, opening: None,
        fpu, fs_base,
        sig: parent.sig.inherit(share_vm && flags & CLONE_VFORK == 0), clear_tid: if flags & CLONE_CHILD_CLEARTID != 0 { ctid } else { 0 },
        futex_woken: 0, saving: (0, 0, 0), uring: Default::default(), interrupted: false, autoreap: thread,
        exit_signal: if thread { 0 } else { (flags & 0xff) as u32 },
        vfork_parent: if flags & CLONE_VFORK != 0 { parent.pid } else { 0 },
        on_cpu: 0, home: 0, c32,
        cred: parent.cred, userns: parent.userns.clone(), ns: parent.ns.clone(), cgroup: parent.cgroup, numbers, pdeath: 0, dumpable: parent.dumpable, exec_ns: parent.exec_ns.clone(), oom_adj: parent.oom_adj, oom_min: parent.oom_min, subreaper: thread && parent.subreaper,
        kthread: false, kctx: false, kill: None, bsd: crate::compat::bsd::Task::none(),
    };
    if let Some(s) = spaces { s.enter(&mut child); }
    (child.ns.pid, child.ns.kids) = (birth, None);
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
    p.state = State::Zombie(status);
    if p.uring.waiting() { crate::syscall::uring::leave(p, true); }
    // whoever waits for it, or for a file it had
    event();
    runq::died();
    p.files = Files::new();
    // a mount it was in is free now, not when somebody waits for it
    p.view = None; p.cwd_at = None; p.exe_at = None; p.exe_node = None;
    let (tgid, ppid, leader, exit_signal, vfork_parent) = (p.tgid, p.ppid, p.pid == p.tgid, p.exit_signal, p.vfork_parent);
    let (pgid, sid, uid, us, group) = (p.pgid, p.sid, p.uid, p.cpu_us, p.cgroup);
    crate::cgroup::left(group, us, procs);
    thread_end(procs, pid);
    if vfork_parent != 0 { wake_vfork_locked(procs, pid); }
    // its tracer waits for a thread as well
    if !leader && procs.get(&pid).map_or(0, crate::ptrace::tracer) != 0 { if let Some(p) = procs.get_mut(&pid) { p.autoreap = false; } event(); }
    if !leader { if let Some(l) = procs.get_mut(&tgid) { l.dead_us += us; } return; }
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

/// What a thread leaves in its memory when it ends: the word of
/// set_tid_address, and the robust locks it held.
fn thread_end(procs: &mut BTreeMap<u32, Process>, pid: u32) {
    let Some(p) = procs.get_mut(&pid) else { return };
    let Some(s) = p.space.clone() else { return };
    let (tid, head) = (core::mem::take(&mut p.clear_tid), core::mem::take(&mut p.robust));
    let wide = !p.c32.on;
    if head != 0 { crate::futex::robust_exit(procs, &s, head, pid, wide); }
    if tid != 0 {
        s.write(tid, &0u32.to_le_bytes());
        // (another process may wait for it, if it is in shared memory)
        let key = crate::futex::key(&s, tid, false);
        crate::futex::wake_locked(procs, key, 1, u32::MAX);
        if key != (s.pml4, tid) { crate::futex::wake_locked(procs, (s.pml4, tid), 1, u32::MAX); }
    }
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
    if KILLS.load(Ordering::Relaxed) == 0 { return; }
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
    let mut procs = PROCS.lock();
    let pid = current_pid();
    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
    exit_group_locked(&mut procs, tgid, (code & 0xff) << 8);
}

/// exit(2): only the calling thread, unless it is the last one.
pub fn exit_thread(code: i32) {
    let mut procs = PROCS.lock();
    let pid = current_pid();
    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
    let status = (code & 0xff) << 8;
    let others = procs.values().any(|p| p.tgid == tgid && p.pid != pid && p.done.is_none() && !matches!(p.state, State::Zombie(_)));
    if others && pid != tgid {
        exit_locked(&mut procs, pid, status);
    } else if others {
        // main() called pthread_exit: the process ends with its last thread
        thread_end(&mut procs, pid);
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
pub struct Waited { pub pid: u32, pub status: i32, pub uid: u32, pub us: u64 }

/// wait4 semantics: Some if a child ended (it is reaped), stopped or went
/// on, Err(-ECHILD) if there is nothing to wait for, Ok(None) would block.
pub fn try_wait(target: i64, options: u32) -> Result<Option<Waited>, i64> {
    let mut procs = PROCS.lock();
    let Some((me, pgid)) = procs.get(&current_pid()).map(|p| (p.tgid, p.pgid)) else { return Err(-10) };
    let mut has_child = false;
    let mut found = None;
    for p in procs.values().filter(|p| waited(p, me, pgid, target)) {
        has_child = true;
        if let Some(status) = news(p, me, options, &procs) { found = Some(Waited { pid: p.pid, status, uid: p.ruid, us: p.cpu_us + p.dead_us }); break; }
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
        let below = procs.get(&pid).map_or(0, |p| p.child_us);
        for t in threads { if t != current_pid() { procs.remove(&t); } }
        if let Some(l) = procs.get_mut(&me) { l.child_us += w.us + below; }
    }
    Ok(Some(w))
}

/// CPU time of a process (µs): its own, and that of the children it waited for.
pub fn cpu_time(tgid: u32) -> (u64, u64) {
    let procs = PROCS.lock();
    let own = procs.values().filter(|p| p.tgid == tgid && !gone(p)).map(|p| p.cpu_us).sum::<u64>();
    procs.get(&tgid).map_or((own, 0), |l| (own + l.dead_us, l.child_us))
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
static STAMPS: [AtomicU32; 1024] = [const { AtomicU32::new(0) }; 1024];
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
    pub const DISPLAY: u64 = 0x403;
    /// changes of these are an event for all (`event`)
    pub const ALL: u64 = 0x404;
    pub const PTY: u64 = 0x10000;
}
/// `object` changed: who waits for it looks again.
pub fn tell(object: u64) { stamp(stamp_of(object)); }

/// The counter of an object, from its address or number.
pub fn stamp_of(object: u64) -> u16 { (object.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as u16 }

/// What a sleeper found not ready depends on, and where that stood then.
#[derive(Default)]
pub struct Gate { pub on: Vec<u16>, pub timed: bool, /// a timer runs out (uptime ms)
    pub until: u64, events: u64, ticks: u64, sum: u32, pub listed: runq::Listed }

impl Gate {
    pub fn forget(&mut self) { self.events = 0; }
    fn sum(&self) -> u32 { self.on.iter().fold(0, |a, i| a.wrapping_add(STAMPS[*i as usize & 1023].load(Ordering::Relaxed))) }
    /// Nothing moved since the last look (`events` 0: there was none).
    fn still(&self) -> bool {
        self.events == EVENTS.load(Ordering::Relaxed) && (!self.timed || self.ticks == TICKS.load(Ordering::Relaxed)) && self.sum == self.sum()
            && (self.until == 0 || pit::uptime_ms() < self.until)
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
    matches!(n, 2 | 4..=15 | 21..=25 | 27 | 28 | 32 | 35 | 38 | 39 | 41 | 53 | 56..=58 | 61..=63 | 72..=75 | 77 | 79 | 80 | 82..=95 | 96 | 97 | 98 | 99 | 102 | 104 | 107 | 108 | 110 | 111 | 131 | 137 | 138 | 141 | 157 | 158 | 186 | 191..=196 | 200
        | 201 | 202 | 204 | 213 | 217 | 218 | 221 | 228..=230 | 232 | 234 | 247 | 254 | 257..=271 | 273 | 280 | 281 | 283 | 284 | 290 | 291 | 293 | 302 | 316 | 318 | 319 | 324 | 332 | 334 | 435 | 439 | 441)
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
    if g.still() { return dl != 0 && pit::uptime_ms() >= dl; }
    let (events, ticks) = (EVENTS.load(Ordering::Relaxed), TICKS.load(Ordering::Relaxed));
    let why = if g.events == 0 { 3 } else if g.events != events { 0 } else if g.timed && g.ticks != ticks { 1 } else { 2 };
    LOOKS[why].fetch_add(1, Ordering::Relaxed);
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
    false
}

/// The same for others that wait (an entry of an io_uring): `look`, unless
/// nothing in the gate moved since the last time; then `deps` fills it anew.
pub fn gate_check(g: &mut Gate, look: impl FnOnce() -> bool, deps: impl FnOnce(&mut Gate)) -> bool {
    if g.events != 0 && g.still() { return false; }
    let (events, ticks) = (EVENTS.load(Ordering::Relaxed), TICKS.load(Ordering::Relaxed));
    if look() { g.events = 0; return true; }
    g.on.clear();
    g.timed = false;
    g.until = 0;
    deps(g);
    g.on.sort_unstable();
    g.on.dedup();
    (g.events, g.ticks, g.sum) = (events, ticks, g.sum());
    false
}
/// What `b` depends on.
pub fn gate_on(b: &Block, g: &mut Gate) {
    match b {
        Block::PipeRead(p) | Block::PipeWrite(p) => g.on.push(stamp_of(Arc::as_ptr(p) as *const u8 as u64)),
        Block::Files(fs, dl) => { for (f, _) in fs.iter() { crate::fs::file::depends(f, g); } if *dl != 0 && (g.until == 0 || *dl < g.until) { g.until = *dl; } }
        Block::Until(t) => if g.until == 0 || *t < g.until { g.until = *t; },
        Block::Tty(n) => g.on.push(stamp_of(thing::TTY + *n as u64)),
        _ => g.timed = true,
    }
}
/// Is this wait over (one that no task's state is needed for)?
pub fn block_over(b: &Block) -> bool {
    match b {
        Block::Tty(n) => crate::tty::has_input(*n as usize),
        Block::PipeRead(pp) => { let g = pp.lock(); !g.buf.is_empty() || g.writers == 0 }
        Block::PipeWrite(pp) => { let g = pp.lock(); g.buf.len() < crate::fs::file::PIPE_CAP || g.readers == 0 }
        Block::Fifo(pp, side, seen) => pp.lock().opened[*side] != *seen,
        Block::Until(t) => pit::uptime_ms() >= *t,
        Block::Files(fs, dl) => (*dl != 0 && pit::uptime_ms() >= *dl) || fs.iter().any(|(f, ev)| crate::fs::file::poll(f) & (if *ev & crate::fs::file::POLL_EXACT != 0 { *ev & !crate::fs::file::POLL_EXACT } else { *ev | 0x18 }) != 0),
        Block::Epoll(e, dl) => (*dl != 0 && pit::uptime_ms() >= *dl) || e.lock().ready(),
        Block::Seq(s, seen, dl) => s.load(Ordering::Relaxed) != *seen || (*dl != 0 && pit::uptime_ms() >= *dl),
        _ => true,
    }
}

fn look(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    match &p.state {
        State::Ready | State::Running => true,
        State::Zombie(_) => false,
        State::Blocked(b) => match b {
            Block::Futex(_, dl) => *dl != 0 && pit::uptime_ms() >= *dl,
            Block::Forever => false,
            Block::Sleep(dl, _) => (*dl != 0 && pit::uptime_ms() >= *dl) || crate::kthread::woken(p.pid),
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

/// Block the current task; the syscall will be restarted.
pub fn block_current(tf: &mut TrapFrame, b: Block) {
    tf.rip -= 2; // re-execute `syscall`
    with_current(|p| { p.state = State::Blocked(b); p.gate.get_mut().events = 0; });
}

/// Can `p` be picked by this CPU now?
fn pickable(p: &Process, procs: &BTreeMap<u32, Process>) -> bool { allowed(p, crate::arch::smp::id()) && ready(p, procs) }
/// May `p` run on CPU `c` (sched_setaffinity)?
fn allowed(p: &Process, c: usize) -> bool { crate::cgroup::cpus(p) >> (c & 63) & 1 != 0 }
/// The CPU to wake for `p`, if it cannot go to any.
fn wake_for(p: &Process) { let cpus = crate::cgroup::cpus(p); if cpus == !0 { crate::arch::smp::kick_idle() } else { crate::arch::smp::kick_one(cpus) } }

fn ready(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    crate::drivers::power::may_run(p) && p.pid != 0 && p.on_cpu == 0 && (p.stop == 0 && !crate::ptrace::held(p) && !crate::cgroup::held(p) || p.kctx) && !matches!(p.state, State::Running) && runnable(p, procs)
}

/// Real time (SCHED_FIFO, SCHED_RR): such a task goes before all ordinary ones
/// as soon as it has something to do, on whatever processor notices it first.
/// 0: ordinary. All of them together get 95% of the time of the processors; a
/// program that never stops cannot take the rest from the others.
fn level(p: &Process) -> u8 { if p.rtprio == 0 || !matches!(p.policy, 1 | 2) || FAST_US.load(Ordering::Relaxed) > 950_000 * crate::arch::smp::count() as u64 { 0 } else { p.rtprio } }
static FAST_US: AtomicU64 = AtomicU64::new(0);
static FAST_SINCE: AtomicU64 = AtomicU64::new(0);
fn fast_ran(us: u64) {
    let now = pit::uptime_ms();
    if now.saturating_sub(FAST_SINCE.load(Ordering::Relaxed)) >= 1000 { FAST_SINCE.store(now, Ordering::Relaxed); FAST_US.store(0, Ordering::Relaxed); }
    FAST_US.fetch_add(us, Ordering::Relaxed);
}

/// Per CPU: the last time slice that went to a waiting task in turn (pid and
/// uptime ms), the highest pid of this round, when needs_resched last looked
/// for woken tasks, and whether the current slice may be cut short by one.
struct Turn { pid: AtomicU32, last: AtomicU32, at: AtomicU32, looked: AtomicU32, whole: AtomicBool, /// the last one of real time
    fast: AtomicU32 }
static TURNS: [Turn; crate::arch::smp::MAX_CPUS] =
    [const { Turn { pid: AtomicU32::new(0), last: AtomicU32::new(0), at: AtomicU32::new(0), looked: AtomicU32::new(0), whole: AtomicBool::new(false), fast: AtomicU32::new(0) } }; crate::arch::smp::MAX_CPUS];

/// Asked on a CPU's tick without the kernel lock: can its program just go on?
/// Every fourth tick looks for woken tasks and signals all the same.
pub fn tick_alone() -> bool {
    let c = crate::arch::smp::this();
    let now = pit::uptime_ms() as u32;
    let ran = now.wrapping_sub(c.slice_start.load(Ordering::Relaxed)) as u64;
    // (entries of an io_uring go on when the timer interrupts their task)
    if crate::syscall::uring::any() { return false; }
    c.current.load(Ordering::Relaxed) != 0 && ran + 1 < c.slice_len as u64 && now.wrapping_add(c.id as u32) % 4 != 0
}

/// The current task gives up the rest of its time slice (sched_yield): the
/// next one in turn runs, if there is one.
pub fn give_way() {
    let c = crate::arch::smp::this();
    c.slice_start.store((pit::uptime_ms() as u32).wrapping_sub(c.slice_len), Ordering::Relaxed);
}

pub fn needs_resched() -> bool {
    let c = crate::arch::smp::this();
    let procs = PROCS.lock();
    let cur = c.current.load(Ordering::Relaxed);
    if cur == 0 {
        let mut q = runq::RUNQ.lock();
        q.refresh(&procs);
        return q.ready.iter().any(|pid| procs.get(pid).is_some_and(|p| allowed(p, c.id as usize)));
    }
    let Some(p) = procs.get(&cur) else { return true };
    if !crate::drivers::power::may_run(p) { return true; } // suspending: off the CPU
    if !matches!(p.state, State::Running) || (p.stop != 0 || crate::ptrace::held(p) || crate::cgroup::held(p) || crate::cgroup::over(p.cgroup, pit::uptime_us().saturating_sub(c.slice_us))) && !p.kctx { return true; }
    // a kernel thread was woken (by an interrupt handler, as a rule): it
    // runs now, not when this task's time is up
    if !p.kthread && crate::kthread::urgent() { return true; }
    // what this program just did may have woken another: an idle CPU takes it
    // now, not at the next tick
    let mut q = runq::RUNQ.lock();
    if runq::pending() {
        q.refresh(&procs);
        if !q.ready.is_empty() { crate::arch::smp::kick_idle(); }
    }
    // real time does not wait until somebody's time is up
    if !q.first.is_empty() { let mine = level(p); if q.first.iter().filter_map(|pid| procs.get(pid)).any(|r| level(r) > mine && allowed(r, c.id as usize)) { return true; } }
    let now = pit::uptime_ms() as u32;
    let ran = now.wrapping_sub(c.slice_start.load(Ordering::Relaxed)) as u64;
    if ran >= c.slice_len as u64 || !allowed(p, c.id as usize) { return true; }
    // wake-up preemption: a task that waited for something (a key, a packet)
    // goes before one that only computes. Looked for once per ms: this runs
    // after every system call
    let (turn, wakeup) = (&TURNS[c.id as usize], crate::sysctl::WAKEUP.get());
    if wakeup == 0 || ran < wakeup || turn.whole.load(Ordering::Relaxed) || turn.looked.swap(now, Ordering::Relaxed) == now { return false; }
    let me = c.id as u32 + 1;
    q.ready.iter().filter_map(|pid| procs.get(pid)).any(|q| matches!(q.state, State::Blocked(_)) && (q.home == me || q.home == 0) && allowed(q, c.id as usize))
}

/// Timer bookkeeping.
pub fn tick() {
    // CPUs in tickless idle do not look for work themselves: wake one when
    // something became runnable (a sleep ended, a file got ready)
    if crate::arch::smp::tickless_cpus() > 0 {
        if let Some(procs) = PROCS.try_lock() {
            let mut q = runq::RUNQ.lock();
            q.refresh(&procs);
            if let Some(p) = q.ready.first().and_then(|pid| procs.get(pid)) { wake_for(p); }
        }
    }
    timers::tick();
    load_tick();
}

/// When (uptime in ms) somebody next wants the clock: a sleep that ends, a
/// timer, a callout. `now`: at the next tick, for all we know.
pub fn next_due(now: u64) -> u64 {
    let Some(q) = runq::RUNQ.try_lock() else { return now };
    let Some(p) = q.due() else { return now };
    p.min(timers::due()).min(crate::kthread::due())
}

/// Load averages over 1, 5 and 15 minutes, 11 bits of fraction: tasks that
/// run or could, looked at every 5 s.
pub static LOAD: [AtomicU64; 3] = [const { AtomicU64::new(0) }; 3];
fn load_tick() {
    static NEXT: AtomicU64 = AtomicU64::new(5000);
    let now = pit::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) { return; }
    let Some(procs) = PROCS.try_lock() else { return };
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
        (me.start_ms, me.child_us, me.ppid) = (first.start_ms, first.child_us, first.ppid);
        me.autoreap = core::mem::replace(&mut first.autoreap, true);
        me.dead_us += first.dead_us;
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

/// How long a task may run while others wait, in ms: a step of `nice` is a
/// tenth more or less of the processor, as on other systems, as far as whole
/// clock ticks allow. Real-time tasks get the longest one.
fn slice(p: &Process) -> u32 {
    let base = crate::sysctl::TIMESLICE.get() as u32;
    let nice = match p.policy { 1 | 2 => -20, 5 => 19, _ => p.nice as i32 };
    let mut w = 1024u64 * base as u64;
    for _ in 0..nice.unsigned_abs() { w = if nice < 0 { w * 9 / 8 } else { w * 7 / 8 }; }
    w = w * crate::cgroup::share(p) as u64 / 100;
    (w / 1024).clamp(1, 200) as u32
}

pub fn schedule(frame: *mut TrapFrame) -> *mut TrapFrame {
    let c = crate::arch::smp::this();
    let mut procs = PROCS.lock();
    let cur = c.current.load(Ordering::Relaxed);
    let now = pit::uptime_ms();
    if cur == 0 {
        c.idle_frame = frame as u64;
    } else if let Some(p) = procs.get_mut(&cur) {
        p.frame = frame as u64;
        let ran = pit::uptime_us().saturating_sub(c.slice_us).min(1_000_000);
        p.cpu_us += ran;
        crate::cgroup::ran(p.cgroup, ran);
        if p.rtprio != 0 { fast_ran(ran); }
        if matches!(p.state, State::Running) { p.state = State::Ready; }
        fxsave(&mut p.fpu);
        // 64-bit programs can load selectors too (Wine running 32-bit code).
        // Loading one replaced the base arch_prctl had set (as on Linux)
        (p.c32.fs, p.c32.gs) = gdt::user_segs();
        (p.c32.ds, p.c32.es) = gdt::user_ds_es();
        if !gdt::is_null(p.c32.fs) { p.fs_base = 0; }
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

    // per-CPU run queues: round robin over this CPU's own runnable tasks
    // (first runnable pid after the last one served in turn, wrapping), else
    // steal one of another CPU's, else idle. With wake-up preemption, tasks
    // that just woke up go first, but only for two time slices: then the next
    // one in turn gets a whole slice, so they cannot starve the others
    let me = c.id as u32 + 1;
    let turn = &TURNS[c.id as usize];
    let from = turn.pid.load(Ordering::Relaxed);
    let since = (now as u32).wrapping_sub(turn.at.load(Ordering::Relaxed)) as u64;
    let prefer = crate::sysctl::WAKEUP.get() != 0 && since < 2 * crate::sysctl::TIMESLICE.get();
    let mut next = None;
    let mut woken = None;
    let mut stolen = None;
    let mut more = false;
    // woken kernel threads first, whatever CPU they ran on last; the turns
    // of the others are not touched
    let mut urgent = None;
    while let Some(pid) = crate::kthread::take_urgent() {
        if procs.get(&pid).is_some_and(|p| pickable(p, &procs)) { urgent = Some(pid); break; }
    }
    // then real time: the highest first, those of one level in turn
    if urgent.is_none() && !q.first.is_empty() {
        let from = turn.fast.load(Ordering::Relaxed);
        urgent = q.first.iter().filter_map(|pid| procs.get(pid)).filter(|p| level(p) > 0 && allowed(p, c.id as usize)).max_by_key(|p| (level(p), p.pid > from, core::cmp::Reverse(p.pid))).map(|p| p.pid);
        if let Some(p) = urgent { turn.fast.store(p, Ordering::Relaxed); }
    }
    // one that may not run here and nobody else is at (its CPU sleeps)
    let mut elsewhere = None;
    if urgent.is_none() {
        // the rest of this round, then a new one from the lowest pid. Tasks
        // that appeared since the round began come last: a program that forks
        // all the time would otherwise always have the next pid
        let last = turn.last.load(Ordering::Relaxed);
        let r = &q.ready;
        let (a, b, e) = (r.partition_point(|p| *p <= from), r.partition_point(|p| *p <= last), r.len());
        for &pid in r[a..b.max(a)].iter().chain(&r[..a]).chain(&r[b.max(a)..e]) {
            let Some(p) = procs.get(&pid) else { continue };
            if !allowed(p, c.id as usize) { if elsewhere.is_none() { elsewhere = Some(crate::cgroup::cpus(p)); } continue; }
            if p.home == me || p.home == 0 {
                if prefer && matches!(p.state, State::Blocked(_)) {
                    if woken.is_none() { woken = Some(pid); continue; }
                } else if next.is_none() { next = Some(pid); continue; }
            } else if stolen.is_none() { stolen = Some(pid); continue; }
            more = true;
            if next.is_some() && (woken.is_some() || !prefer) { break; }
        }
    }
    if urgent.is_some() {
        next = urgent;
        more = true;
    } else if woken.is_some() && next.is_some() {
        more = true;
        next = woken;
        turn.whole.store(false, Ordering::Relaxed);
    } else if next.is_some() || woken.is_some() {
        // nobody in turn was passed over
        next = next.or(woken);
        let pid = next.unwrap_or(0);
        if pid <= from || pid > turn.last.load(Ordering::Relaxed) { turn.last.store(procs.keys().next_back().copied().unwrap_or(0), Ordering::Relaxed); }
        turn.pid.store(pid, Ordering::Relaxed);
        turn.at.store(now as u32, Ordering::Relaxed);
        turn.whole.store(!prefer, Ordering::Relaxed);
    }
    if let Some(cpus) = elsewhere { crate::arch::smp::kick_one(cpus); }
    if next.is_none() { next = stolen; } else if stolen.is_some() { more = true; }
    c.slice_start.store(now as u32, Ordering::Relaxed);
    c.slice_us = pit::uptime_us();
    let Some(next) = next else {
        // nothing to run: this CPU's idle context, in the kernel address space
        c.current.store(0, Ordering::Release);
        c.hurry = false;
        c.group = 0;
        c.bsd_curproc = 0;
        let k = paging::kernel_pml4();
        if crate::arch::cpu::read_cr3() & !0xfff != k { unsafe { crate::arch::cpu::write_cr3(k); } }
        c.cr3.store(k, Ordering::Release);
        gdt::set_ldt(None); // the table may be freed while we sleep
        crate::arch::smp::go_idle();
        return c.idle_frame as *mut TrapFrame;
    };
    q.take(next);
    drop(q);
    let met = procs.get(&next).map(|p| condition_met(p, &procs)).unwrap_or(true);
    let p = procs.get_mut(&next).unwrap();
    if !met { p.interrupted = true; } // woken by a signal, not by its condition
    p.state = State::Running;
    p.on_cpu = me;
    p.home = me;
    c.slice_len = slice(p);
    c.hurry = level(p) > 0;
    c.group = p.cgroup;
    crate::arch::smp::go_busy();
    c.current.store(next, Ordering::Release);
    c.bsd_curproc = p.bsd.ptr();
    let top = p.kstack_top();
    gdt::set_kernel_stack(top);
    syscall_entry::set_kernel_stack(top);
    let cr3 = match &p.space { Some(s) => s.pml4, None => paging::kernel_pml4() };
    if crate::arch::cpu::read_cr3() & !0xfff != cr3 { unsafe { crate::arch::cpu::write_cr3(cr3); } }
    c.cr3.store(cr3, Ordering::Release);
    fxrstor(&p.fpu);
    gdt::set_tls(&p.c32.tls);
    gdt::set_ldt(p.space.as_ref().and_then(|s| s.ldt.lock().as_ref().map(|t| t.as_ptr() as u64)));
    // after the tables they refer to
    gdt::load_fs(p.c32.fs, p.fs_base);
    gdt::load_gs(p.c32.gs, p.c32.gs_base);
    gdt::load_ds_es(p.c32.ds, p.c32.es);
    let f = p.frame as *mut TrapFrame;
    drop(procs);
    // more work than this CPU can take: wake an idle one
    if more { crate::arch::smp::kick_idle(); }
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
    let total = crate::mm::pmm::stats().0 as i64;
    let mut procs = PROCS.lock();
    let victim = procs.iter().filter(|(pid, p)| **pid == p.tgid && p.tgid > 1 && !matches!(p.state, State::Zombie(_)))
        .filter(|(_, p)| p.oom_adj != -1000 && p.kill.is_none() && groups.is_none_or(|g| g.get(p.cgroup as usize) == Some(&true)))
        .filter_map(|(pid, p)| p.space.as_ref().map(|s| { let (r, away) = s.pages(); let r = r + away; (r as i64 + p.oom_adj as i64 * total / 1000, r, *pid, s.clone(), p.name.clone()) })).max_by_key(|v| v.0);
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
    match PROCS.try_lock() {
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
    for p in procs.values_mut().filter(|p| p.fs_group == group && !matches!(p.state, State::Zombie(_))) { f(p); }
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
