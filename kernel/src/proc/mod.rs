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
pub mod signal;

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
pub const MAX_FDS: usize = 65536;
pub const USER_STACK_TOP: u64 = 0x0000_7fff_ffff_0000;
pub const USER_STACK_SIZE: u64 = 8 * 1024 * 1024;

pub enum Block {
    Tty(u8),
    PipeRead(PipeRef),
    PipeWrite(PipeRef),
    /// open() of a FIFO: until its side (0 readers, 1 writers) was opened
    /// more often than this
    Fifo(PipeRef, usize, u64),
    Child(i64),
    Until(u64), // uptime ms
    /// poll/select/epoll/sockets: wake when any file is ready or at deadline (0 = none)
    Files(Vec<(FileRef, u16)>, u64),
    /// epoll_wait: wake when the set has something to report, or at deadline
    Epoll(crate::fs::epoll::EpollRef, u64),
    Futex(u64, u64, u64), // (address-space pml4, user address, deadline ms or 0)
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
    pub umask: u32,
    /// RLIMIT_NOFILE (soft, hard)
    pub nofile: (usize, usize),
    pub brk_start: u64,
    pub brk: u64,
    pub start_ms: u64,
    pub cpu_ms: u64,
    pub deadline: u64,
    /// The FIFO this task is opening, and Block::Fifo's count.
    pub opening: Option<(FileRef, u64)>,
    pub fpu: Box<Fpu>,
    pub fs_base: u64,
    pub sig: signal::SigState,
    pub clear_tid: u64,
    pub futex_woken: bool,
    pub interrupted: bool,
    pub autoreap: bool,
    pub exit_signal: u32,
    pub alarm_ms: u64,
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
    /// prctl: signal when the parent dies, dumpable, adopter of orphans
    pub pdeath: u32,
    pub dumpable: u32,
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
/// cgroup, uts, ipc, pid, net: refused, a program that asks for one relies
/// on being isolated
pub const CLONE_NEW_OTHER: u64 = 0x0200_0000 | 0x0400_0000 | 0x0800_0000 | 0x2000_0000 | 0x4000_0000;

/// What unshare(2) and clone(2) change of a task.
pub struct Spaces { view: Option<Arc<View>>, cwd_at: Option<Arc<Pos>>, userns: cred::UserNsRef, new_user: bool }

/// The current task's namespaces after `flags`. Walks paths, so it cannot
/// be called with PROCS locked.
pub fn new_namespaces(flags: u64) -> Result<Spaces, i64> {
    if flags & CLONE_NEW_OTHER != 0 { return Err(-22); }
    let (view, cwd, cwd_at, old, uid, gid, admin) = with_current(|p| (p.view.clone(), p.cwd.clone(), p.cwd_at.clone(), p.userns.clone(), p.uid, p.gid, p.cred.has(cred::CAP_SYS_ADMIN)));
    let new_user = flags & CLONE_NEWUSER != 0;
    let userns = if new_user {
        // in a chroot its new capabilities would lead out of it
        if view.as_ref().is_some_and(|v| crate::fs::mount::chrooted(v)) { return Err(-1); }
        Some(cred::UserNs::new(old, uid, gid)?)
    } else { old };
    let (view, cwd_at) = if flags & CLONE_NEWNS != 0 {
        if !new_user && !admin { return Err(-1); }
        let (v, c) = crate::fs::mount::unshare(view.as_deref(), &cwd, cwd_at.as_ref(), userns.clone())?;
        (Some(v), c)
    } else { (view, cwd_at) };
    Ok(Spaces { view, cwd_at, userns, new_user })
}

impl Spaces {
    pub fn enter(self, p: &mut Process) {
        p.view = self.view;
        p.cwd_at = self.cwd_at;
        p.userns = self.userns;
        // every capability in the new namespace, none outside it
        if self.new_user { p.cred = cred::Cred { sgid: p.cred.sgid, no_new_privs: p.cred.no_new_privs, ..cred::Cred::root() }; }
    }
}

/// 32-bit (i386) state of a task. 64-bit programs have some too: they can
/// load selectors and run 32-bit code (Wine).
#[derive(Clone, Copy)]
pub struct Compat {
    pub on: bool,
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
    fn default() -> Self { Compat { on: false, tls: [0; 3], fs: 0, gs: 0, ds: gdt::USER_DS, es: gdt::USER_DS, scratch: 0, gs_base: 0 } }
}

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

pub fn current_space() -> Option<Arc<AddressSpace>> { with_current(|p| p.space.clone()) }

fn new_kstack() -> Box<[u8]> { vec![0u8; KSTACK_SIZE].into_boxed_slice() }

fn push_frame(kstack: &mut [u8], tf: &TrapFrame) -> u64 {
    let top = (kstack.as_ptr() as u64 + kstack.len() as u64) & !0xF;
    let at = top - core::mem::size_of::<TrapFrame>() as u64;
    unsafe { *(at as *mut TrapFrame) = *tf; }
    at
}

extern "C" fn idle_loop() -> ! {
    loop { crate::arch::cpu::sti(); crate::arch::cpu::hlt(); }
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

/// Enable SSE for user mode (the kernel itself is soft-float and never
/// touches vector registers) and capture a clean initial FPU image.
pub fn fpu_init() {
    unsafe {
        let mut cr0 = crate::arch::cpu::read_cr0();
        cr0 &= !(1 << 2); // EM
        cr0 |= 1 << 1;    // MP
        cr0 &= !(1 << 3); // TS
        crate::arch::cpu::write_cr0(cr0);
        crate::arch::cpu::write_cr4(crate::arch::cpu::read_cr4() | (1 << 9) | (1 << 10)); // OSFXSR, OSXMMEXCPT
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
        state: State::Ready, gate: Mutex::new(Gate::default()), kstack, frame, space: None, files: Files::new(), cwd: String::from("/"), view: None, cwd_at: None, exe_at: None,
        umask: 0o022, nofile: (DEF_FDS, MAX_FDS), brk_start: 0, brk: 0, start_ms: pit::uptime_ms(), cpu_ms: 0, deadline: 0, opening: None,
        fpu: fresh_fpu(), fs_base: 0, sig: signal::SigState::new(), clear_tid: 0, futex_woken: false, interrupted: false,
        autoreap: false, exit_signal: 17, alarm_ms: 0, vfork_parent: 0, on_cpu: 0, home: 0, c32: Compat::default(),
        cred: cred::Cred::root(), userns: None, pdeath: 0, dumpable: 1, subreaper: false,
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
    let data = crate::fs::vfs::read_file(path).ok_or(-2i64)?;
    let space = AddressSpace::new().ok_or(-12i64)?;
    let argv: Vec<String> = args.iter().map(|s| String::from(*s)).collect();
    let envp = vec![String::from("PATH=/bin:/sbin:/usr/bin:/usr/sbin"), String::from("HOME=/root"), String::from("TERM=linux")];
    let cr = elf::Creds { uid: 0, euid: 0, gid: 0, egid: 0, secure: false };
    let img = elf::load(&space, &data, &argv, &envp, path, &cr, &|p| crate::fs::vfs::read_file(p).ok_or(-2))?;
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
    p.brk_start = img.brk; p.brk = img.brk;
    p.c32.on = img.compat;
    p.exe = String::from(path);
    p.cmdline = argv;
    PROCS.lock().insert(pid, p);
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
    if flags & CLONE_NEWUSER != 0 && flags & (CLONE_THREAD | CLONE_FS) != 0 || flags & CLONE_NEWNS != 0 && flags & CLONE_FS != 0 { return -22; }
    let spaces = if flags & (CLONE_NEWUSER | CLONE_NEWNS | CLONE_NEW_OTHER) != 0 { match new_namespaces(flags) { Ok(x) => Some(x), Err(e) => return e } } else { None };
    let mut procs = PROCS.lock();
    let parent = procs.get(&current_pid()).unwrap();
    let share_vm = flags & CLONE_VM != 0 && flags & CLONE_VFORK == 0;
    let space = if share_vm { parent.space.clone() } else {
        match parent.space.as_ref().and_then(|s| s.clone_user()) { Some(s) => Some(Arc::new(s)), None => return -12 }
    };
    let pid = NEXT_PID.fetch_add(1, Ordering::Relaxed);
    let mut kstack = new_kstack();
    let mut ctf = *tf;
    ctf.rax = 0;
    if stack != 0 { ctf.rsp = stack; }
    let frame = push_frame(&mut kstack, &ctf);
    let thread = flags & CLONE_THREAD != 0;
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
        cwd: parent.cwd.clone(), view: parent.view.clone(), cwd_at: parent.cwd_at.clone(), exe_at: parent.exe_at.clone(), umask: parent.umask, nofile: parent.nofile,
        brk_start: parent.brk_start, brk: parent.brk, start_ms: pit::uptime_ms(), cpu_ms: 0, deadline: 0, opening: None,
        fpu, fs_base,
        sig: parent.sig.inherit(), clear_tid: if flags & CLONE_CHILD_CLEARTID != 0 { ctid } else { 0 },
        futex_woken: false, interrupted: false, autoreap: thread,
        exit_signal: if thread { 0 } else { (flags & 0xff) as u32 }, alarm_ms: 0,
        vfork_parent: if flags & CLONE_VFORK != 0 { parent.pid } else { 0 },
        on_cpu: 0, home: 0, c32,
        cred: parent.cred, userns: parent.userns.clone(), pdeath: 0, dumpable: parent.dumpable, subreaper: thread && parent.subreaper,
        kthread: false, kctx: false, kill: None, bsd: crate::compat::bsd::Task::none(),
    };
    if let Some(s) = spaces { s.enter(&mut child); }
    let child_space = child.space.clone();
    let parent_space = parent.space.clone();
    let parent_tgid = parent.tgid;
    procs.insert(pid, child);
    drop(procs);
    if flags & CLONE_PARENT_SETTID != 0 && ptid != 0 {
        if let Some(s) = &parent_space { s.write(ptid, &(pid as i32).to_le_bytes()); }
    }
    if flags & CLONE_CHILD_SETTID != 0 && ctid != 0 {
        if let Some(s) = &child_space { s.write(ctid, &(pid as i32).to_le_bytes()); }
    }
    if !share_vm && !thread { crate::syscall::ipc::fork(parent_tgid, pid); }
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
fn exit_signals(procs: &mut BTreeMap<u32, Process>, mut todo: Vec<(u32, u32)>) {
    while let Some((pid, sig)) = todo.pop() {
        if sig != signal::SIGKILL { signal::send_locked(procs, pid, sig); continue; }
        let Some(tgid) = procs.get(&pid).filter(|p| !matches!(p.state, State::Zombie(_))).map(|p| p.tgid) else { continue };
        exit_members(procs, tgid, sig as i32, &mut todo);
    }
}

/// The end of one task; signals to send for it go to `todo`.
fn exit_one(procs: &mut BTreeMap<u32, Process>, pid: u32, status: i32, todo: &mut Vec<(u32, u32)>) {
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
    p.files = Files::new();
    // a mount it was in is free now, not when somebody waits for it
    p.view = None; p.cwd_at = None; p.exe_at = None;
    let (tgid, ppid, leader, clear_tid, space, exit_signal, vfork_parent) =
        (p.tgid, p.ppid, p.pid == p.tgid, p.clear_tid, p.space.clone(), p.exit_signal, p.vfork_parent);
    p.clear_tid = 0;
    if clear_tid != 0 {
        if let Some(s) = &space {
            s.write(clear_tid, &0u32.to_le_bytes());
            futex_wake_locked(procs, s.pml4, clear_tid, 1);
        }
    }
    if vfork_parent != 0 { wake_vfork_locked(procs, pid); }
    if !leader { return; }
    crate::syscall::ipc::exit(tgid);
    crate::drivers::console::release_display(tgid);
    // orphans go to the nearest ancestor that adopts them, or to init
    let (mut heir, mut up) = (1, ppid);
    while up > 1 {
        let Some(q) = procs.get(&up) else { break };
        if q.subreaper && !matches!(q.state, State::Zombie(_)) { heir = up; break; }
        up = q.ppid;
    }
    // (taken from the end: the parent hears of it last)
    if exit_signal != 0 { todo.push((ppid, exit_signal)); }
    for q in procs.values_mut() {
        if q.ppid != tgid || q.tgid == tgid { continue; }
        q.ppid = heir;
        // the signal it was cloned with was for its parent, not for init
        if q.is_leader() { q.exit_signal = SIGCHLD; }
        if q.pdeath != 0 { todo.push((q.pid, q.pdeath)); }
        if heir != 1 && q.is_leader() && matches!(q.state, State::Zombie(_)) { todo.push((heir, SIGCHLD)); }
    }
    if pid == 1 {
        crate::klog!("\x1b[31mbootd (PID 1) exited with status {:#x} - system halted\x1b[0m", status);
    }
}

/// Exit every task of a thread group (exit_group, fatal signals).
pub fn exit_group_locked(procs: &mut BTreeMap<u32, Process>, tgid: u32, status: i32) {
    let mut todo = Vec::new();
    exit_members(procs, tgid, status, &mut todo);
    exit_signals(procs, todo);
}

fn exit_members(procs: &mut BTreeMap<u32, Process>, tgid: u32, status: i32, todo: &mut Vec<(u32, u32)>) {
    let members: Vec<u32> = procs.values().filter(|p| p.tgid == tgid && p.pid != tgid).map(|p| p.pid).collect();
    for m in members {
        if let Some(p) = procs.get_mut(&m) { p.autoreap = true; }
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
    let others = procs.values().any(|p| p.tgid == tgid && p.pid != pid && !matches!(p.state, State::Zombie(_)));
    if others && pid != tgid {
        exit_locked(&mut procs, pid, (code & 0xff) << 8);
    } else {
        exit_group_locked(&mut procs, tgid, (code & 0xff) << 8);
    }
}

/// Kill a process group by signal (terminal ^C etc).
pub fn signal_group(pgid: u32, sig: u32) {
    let mut procs = PROCS.lock();
    let pids: Vec<u32> = procs.values().filter(|p| p.pgid == pgid && p.pid > 1 && p.is_leader()).map(|p| p.pid).collect();
    for pid in pids { signal::send_locked(&mut procs, pid, sig); }
}

/// wait4 semantics: Some((pid, status)) if a zombie child was reaped,
/// Err(-ECHILD) if there is nothing to wait for, Ok(None) would block.
pub fn try_wait(target: i64, reap: bool) -> Result<Option<(u32, i32)>, i64> {
    let mut procs = PROCS.lock();
    let me = procs.get(&current_pid()).map(|p| p.tgid).unwrap_or(0);
    let my_pgid = procs.get(&current_pid()).map(|p| p.pgid).unwrap_or(0);
    let mut has_child = false;
    let mut found = None;
    for p in procs.values() {
        if p.ppid != me || p.tgid == me || !p.is_leader() { continue; }
        if target > 0 && p.pid as i64 != target { continue; }
        if target == 0 && p.pgid != my_pgid { continue; }
        if target < -1 && p.pgid as i64 != -target { continue; }
        has_child = true;
        if let (State::Zombie(st), true) = (&p.state, gone(p)) { let st = *st;
            // a group leader is reapable once every thread is gone
            if procs.values().any(|t| t.tgid == p.pid && t.pid != p.pid && !gone(t)) { continue; }
            found = Some((p.pid, st)); break;
        }
    }
    if let Some((pid, st)) = found {
        if reap {
            let threads: Vec<u32> = procs.values().filter(|t| t.tgid == pid).map(|t| t.pid).collect();
            for t in threads { if t != current_pid() { procs.remove(&t); } }
        }
        return Ok(Some((pid, st)));
    }
    if has_child { Ok(None) } else { Err(-10) }
}

// ------------------------------------------------------------ futex / vfork

pub fn futex_wake_locked(procs: &mut BTreeMap<u32, Process>, pml4: u64, addr: u64, n: u32) -> u32 {
    let mut woken = 0;
    for p in procs.values_mut() {
        if woken >= n { break; }
        if let State::Blocked(Block::Futex(s, a, _)) = &p.state {
            if *s == pml4 && *a == addr { p.state = State::Ready; p.futex_woken = true; woken += 1; }
        }
    }
    woken
}

/// Tasks of address space `pml4` (other than the caller) waiting on `addr`.
pub fn futex_waiters(pml4: u64, addr: u64) -> u32 {
    let me = current_pid();
    PROCS.lock().iter().filter(|(pid, p)| **pid != me && matches!(&p.state, State::Blocked(Block::Futex(s, a, _)) if *s == pml4 && *a == addr)).count() as u32
}

pub fn futex_wake(addr: u64, n: u32) -> u32 {
    let mut procs = PROCS.lock();
    let pml4 = procs.get(&current_pid()).and_then(|p| p.space.as_ref().map(|s| s.pml4)).unwrap_or(0);
    futex_wake_locked(&mut procs, pml4, addr, n)
}

fn wake_vfork_locked(procs: &mut BTreeMap<u32, Process>, child: u32) {
    let parent = procs.get(&child).map(|c| c.vfork_parent).unwrap_or(0);
    if let Some(c) = procs.get_mut(&child) { c.vfork_parent = 0; }
    if let Some(p) = procs.get_mut(&parent) {
        if let State::Blocked(Block::Vfork(c)) = p.state { if c == child { p.state = State::Ready; } }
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
///    known better, and every 64 ms in any case, so that a change nobody
///    announced is late but never lost);
///  * `STAMPS`: one object, a pipe, an eventfd, a timer, an epoll set, an
///    inotify queue, a local socket; several may share a counter, which only
///    costs a look in vain;
///  * `TICKS`: for files without such a counter (terminals, network sockets,
///    devices), every tick and every operation on one of them.
static EVENTS: AtomicU64 = AtomicU64::new(1);
static TICKS: AtomicU64 = AtomicU64::new(1);
static STAMPS: [AtomicU32; 1024] = [const { AtomicU32::new(0) }; 1024];
#[inline]
pub fn event() { EVENTS.fetch_add(1, Ordering::Relaxed); }
/// The clock ticked (first CPU).
pub fn tick_event() { TICKS.fetch_add(1, Ordering::Relaxed); if pit::ticks() % 64 == 0 { event(); } }

/// The counter of an object, from its address or number.
pub fn stamp_of(object: u64) -> u16 { (object.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54) as u16 }
/// The object behind this counter changed.
pub fn stamp(i: u16) { STAMPS[i as usize & 1023].fetch_add(1, Ordering::Relaxed); }

/// What a sleeper found not ready depends on, and where that stood then.
#[derive(Default)]
pub struct Gate { pub on: Vec<u16>, pub timed: bool, /// a timer runs out (uptime ms)
    pub until: u64, events: u64, ticks: u64, sum: u32 }

impl Gate {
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
    s
}

/// System calls that make no file ready for anybody (or only a file opened by
/// name, which the look every 64 ms finds).
pub fn quiet_call(n: u64) -> bool {
    matches!(n, 2 | 4..=14 | 21..=25 | 27 | 28 | 32 | 35 | 39 | 41 | 53 | 56..=58 | 61 | 63 | 72 | 74 | 75 | 77 | 79 | 82..=95 | 96 | 97 | 98 | 99 | 102 | 104 | 107 | 108 | 110 | 111 | 131 | 157 | 158 | 186
        | 201 | 202 | 204 | 213 | 217 | 218 | 221 | 228..=230 | 232 | 247 | 257..=271 | 273 | 280 | 281 | 283 | 284 | 290 | 291 | 293 | 302 | 316 | 318 | 319 | 332 | 334 | 435 | 439 | 441)
}

/// Before system call `n` on descriptor `fd`: tell those who wait.
pub fn call_event(n: u64, fd: u64) {
    if quiet_call(n) { return; }
    // read, write, close, ioctl, their relatives, the calls on sockets,
    // epoll_ctl, timerfd_settime
    if matches!(n, 0 | 1 | 3 | 16..=20 | 42..=52 | 54 | 55 | 233 | 286 | 288 | 295 | 296 | 299 | 307 | 327 | 328) {
        let Ok(f) = crate::syscall::get_fd(fd) else { return };
        if !crate::fs::file::touched(&f) { TICKS.fetch_add(1, Ordering::Relaxed); }
        return;
    }
    LOOKS[5].fetch_add(1, Ordering::Relaxed);
    event();
}

fn condition_met(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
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
        _ => g.timed = true,
    }
    (g.events, g.ticks, g.sum) = (events, ticks, g.sum());
    false
}

fn look(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    match &p.state {
        State::Ready | State::Running => true,
        State::Zombie(_) => false,
        State::Blocked(b) => match b {
            Block::Tty(n) => crate::tty::has_input(*n as usize),
            Block::PipeRead(pp) => { let g = pp.lock(); !g.buf.is_empty() || g.writers == 0 }
            Block::PipeWrite(pp) => { let g = pp.lock(); g.buf.len() < crate::fs::file::PIPE_CAP || g.readers == 0 }
            Block::Fifo(pp, side, seen) => pp.lock().opened[*side] != *seen,
            Block::Until(t) => pit::uptime_ms() >= *t,
            Block::Files(fs, dl) => (*dl != 0 && pit::uptime_ms() >= *dl) || fs.iter().any(|(f, ev)| crate::fs::file::poll(f) & (if *ev & crate::fs::file::POLL_EXACT != 0 { *ev & !crate::fs::file::POLL_EXACT } else { *ev | 0x18 }) != 0),
            Block::Epoll(e, dl) => (*dl != 0 && pit::uptime_ms() >= *dl) || e.lock().ready(),
            Block::Futex(_, _, dl) => *dl != 0 && pit::uptime_ms() >= *dl,
            Block::Forever => false,
            Block::Sleep(dl, _) => (*dl != 0 && pit::uptime_ms() >= *dl) || crate::kthread::woken(p.pid),
            Block::Vfork(c) => !procs.contains_key(c),
            Block::Child(target) => procs.values().any(|c| {
                c.ppid == p.tgid && c.tgid != p.tgid && c.is_leader()
                    && (*target <= 0 || c.pid as i64 == *target)
                    && gone(c)
            }) || !procs.values().any(|c| c.ppid == p.tgid && c.tgid != p.tgid),
        },
    }
}

fn runnable(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    if condition_met(p, procs) { return true; }
    // (a sleep in the kernel that cannot be interrupted waits for its wake-up
    // whatever is pending, and kernel threads have no signals)
    matches!(p.state, State::Blocked(_)) && !matches!(p.state, State::Blocked(Block::Sleep(_, false))) && p.sig.deliverable() != 0
}

/// Block the current task; the syscall will be restarted.
pub fn block_current(tf: &mut TrapFrame, b: Block) {
    tf.rip -= 2; // re-execute `syscall`
    with_current(|p| { p.state = State::Blocked(b); p.gate.get_mut().events = 0; });
}

/// Can `p` be picked by a CPU now?
fn pickable(p: &Process, procs: &BTreeMap<u32, Process>) -> bool {
    !crate::drivers::power::frozen() && p.pid != 0 && p.on_cpu == 0 && !matches!(p.state, State::Running) && runnable(p, procs)
}

/// Per CPU: the last time slice that went to a waiting task in turn (pid and
/// uptime ms), the highest pid of this round, when needs_resched last looked
/// for woken tasks, and whether the current slice may be cut short by one.
struct Turn { pid: AtomicU32, last: AtomicU32, at: AtomicU32, looked: AtomicU32, whole: AtomicBool }
static TURNS: [Turn; crate::arch::smp::MAX_CPUS] =
    [const { Turn { pid: AtomicU32::new(0), last: AtomicU32::new(0), at: AtomicU32::new(0), looked: AtomicU32::new(0), whole: AtomicBool::new(false) } }; crate::arch::smp::MAX_CPUS];

/// Asked on a CPU's tick without the kernel lock: can its program just go on?
/// Every fourth tick looks for woken tasks and signals all the same.
pub fn tick_alone() -> bool {
    let c = crate::arch::smp::this();
    let now = pit::uptime_ms() as u32;
    let ran = now.wrapping_sub(c.slice_start.load(Ordering::Relaxed)) as u64;
    c.current.load(Ordering::Relaxed) != 0 && ran + 1 < crate::sysctl::TIMESLICE.get() && now.wrapping_add(c.id as u32) % 4 != 0
}

pub fn needs_resched() -> bool {
    let c = crate::arch::smp::this();
    let procs = PROCS.lock();
    let cur = c.current.load(Ordering::Relaxed);
    if cur == 0 { return procs.values().any(|q| pickable(q, &procs)); }
    if crate::drivers::power::frozen() { return true; } // s2idle: off the CPU
    let Some(p) = procs.get(&cur) else { return true };
    if !matches!(p.state, State::Running) { return true; }
    // a kernel thread was woken (by an interrupt handler, as a rule): it
    // runs now, not when this task's time is up
    if !p.kthread && crate::kthread::urgent() { return true; }
    let now = pit::uptime_ms() as u32;
    let ran = now.wrapping_sub(c.slice_start.load(Ordering::Relaxed)) as u64;
    if ran >= crate::sysctl::TIMESLICE.get() { return true; }
    // wake-up preemption: a task that waited for something (a key, a packet)
    // goes before one that only computes. Looked for once per ms: this runs
    // after every system call
    let (turn, wakeup) = (&TURNS[c.id as usize], crate::sysctl::WAKEUP.get());
    if wakeup == 0 || ran < wakeup || turn.whole.load(Ordering::Relaxed) || turn.looked.swap(now, Ordering::Relaxed) == now { return false; }
    let me = c.id as u32 + 1;
    procs.values().any(|q| matches!(q.state, State::Blocked(_)) && (q.home == me || q.home == 0) && pickable(q, &procs))
}

/// Timer bookkeeping: alarm(2) expiry.
pub fn tick() {
    // CPUs in tickless idle do not look for work themselves: wake one when
    // something became runnable (a sleep ended, a file got ready)
    if crate::arch::smp::tickless_cpus() > 0 {
        if let Some(procs) = PROCS.try_lock() {
            let any = procs.values().any(|q| pickable(q, &procs));
            drop(procs);
            if any { crate::arch::smp::kick_idle(); }
        }
    }
    if pit::ticks() % 10 != 0 { return; }
    let Some(mut procs) = PROCS.try_lock() else { return };
    let now = pit::uptime_ms();
    let due: Vec<u32> = procs.values().filter(|p| p.alarm_ms != 0 && now >= p.alarm_ms).map(|p| p.pid).collect();
    for pid in due {
        if let Some(p) = procs.get_mut(&pid) { p.alarm_ms = 0; }
        signal::send_locked(&mut procs, pid, 14);
    }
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
        let ran = now.wrapping_sub(c.slice_start.load(Ordering::Relaxed) as u64) & 0xffff_ffff;
        p.cpu_ms += ran.min(1000);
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
    }
    // reap finished threads (never the one whose stack we are on)
    let dead: Vec<u32> = procs.values().filter(|p| p.autoreap && gone(p) && p.pid != cur).map(|p| p.pid).collect();
    for d in dead { procs.remove(&d); }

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
    if urgent.is_none() {
        // the rest of this round, then a new one from the lowest pid. Tasks
        // that appeared since the round began come last: a program that forks
        // all the time would otherwise always have the next pid
        let last = turn.last.load(Ordering::Relaxed);
        let rest = if from < last { procs.range(from + 1..=last) } else { procs.range(1..1) };
        let wrap = if from >= 1 { procs.range(1..=from) } else { procs.range(1..1) };
        for (&pid, p) in rest.chain(wrap).chain(procs.range(from.max(last) + 1..)) {
            if !pickable(p, &procs) { continue; }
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
    if next.is_none() { next = stolen; } else if stolen.is_some() { more = true; }
    c.slice_start.store(now as u32, Ordering::Relaxed);
    let Some(next) = next else {
        // nothing to run: this CPU's idle context, in the kernel address space
        c.current.store(0, Ordering::Release);
        c.bsd_curproc = 0;
        let k = paging::kernel_pml4();
        if crate::arch::cpu::read_cr3() & !0xfff != k { unsafe { crate::arch::cpu::write_cr3(k); } }
        c.cr3.store(k, Ordering::Release);
        gdt::set_ldt(None); // the table may be freed while we sleep
        crate::arch::smp::go_idle();
        return c.idle_frame as *mut TrapFrame;
    };
    let met = procs.get(&next).map(|p| condition_met(p, &procs)).unwrap_or(true);
    let p = procs.get_mut(&next).unwrap();
    if !met { p.interrupted = true; } // woken by a signal, not by its condition
    p.state = State::Running;
    p.on_cpu = me;
    p.home = me;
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
pub fn kill_largest() -> bool {
    let mut procs = PROCS.lock();
    let victim = procs.iter().filter(|(pid, p)| **pid == p.tgid && p.tgid > 1 && !matches!(p.state, State::Zombie(_)))
        .filter_map(|(pid, p)| p.space.as_ref().map(|s| (s.rss(), *pid, p.name.clone()))).max_by_key(|v| v.0);
    let Some((pages, pid, name)) = victim else { return false };
    // asked already, and still on its way out: just wait for its memory
    if procs.get(&pid).is_some_and(|p| p.sig.pending & 1 << 9 == 0) {
        crate::klog!("\x1b[31mOut of memory: killed {} (process {}, {} MiB)\x1b[0m", name, pid, pages / 256);
    }
    signal::send_locked(&mut procs, pid, 9)
}

/// Demand paging entry point for the current task.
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
    for p in procs.values() {
        if p.pid == 0 || !p.is_leader() || n >= out.len() { continue; }
        let mut name = [0u8; 32];
        let b = p.name.as_bytes();
        name[..b.len().min(31)].copy_from_slice(&b[..b.len().min(31)]);
        out[n] = ProcInfo {
            pid: p.pid, ppid: p.ppid, uid: p.uid, pgid: p.pgid,
            state: match p.state { State::Running => b'R', State::Ready => b'R', State::Blocked(_) => b'S', State::Zombie(_) => b'Z' },
            _pad: [0; 7], cpu_ms: p.cpu_ms, mem_kb: p.mem_kb(), start_ms: p.start_ms, name,
        };
        n += 1;
    }
    n
}
