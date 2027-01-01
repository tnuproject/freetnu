//! System calls without the kernel lock.
//!
//! The calls programs make most do little: a number, a few bytes out of the
//! page cache or through a pipe. For these the way through `trap::dispatch`,
//! with the kernel lock, the table of the tasks and the scheduler, is many
//! times the work itself, and one processor at a time can go it. So each such
//! call is tried here first. What this may do is little:
//!
//!  * it waits for nobody: a lock that is not free after a moment, a page of
//!    the program that is not there, anything out of the ordinary, and it
//!    gives up. It has changed nothing then, and the call takes the long way;
//!  * what it has to know of the task stands in the block of the processor
//!    (`Quick`), written when the task gets the processor (`learn`). Who
//!    changes any of that says so: `doubt`, `doubt_all`, `ends`;
//!  * interrupts stay off. Another processor that takes pages away from the
//!    program waits for an answer of this one (smp::flush_tlb_others), so they
//!    are not given to others while something is copied. `grab` answers;
//!  * whoever sleeps until a pipe has something for it is woken by the long
//!    way back: the call ends as `Late` (runq::stamp says whether somebody does).
use crate::arch::idt::TrapFrame;
use crate::arch::{cpu, smp};
use crate::fs::file::{self, FileKind, FileRef, OpenFile, Pipe};
use crate::fs::vfs::{Device, Kind, Node};
use crate::proc::{self, Files, Process, State};
use core::sync::atomic::{AtomicU32, Ordering::{Relaxed, Release, SeqCst}};
use crate::fs::held::{Held, HeldGuard, SharedGuard};
use spin::{Mutex, MutexGuard};
pub mod path;
mod ways;
pub use ways::forget;
pub mod local;
pub mod page;

/// What is known of the task that runs here.
pub struct Quick {
    state: AtomicU32,
    /// which of the calls are for it: its numbers are what it sees, its clock
    /// is that of the machine
    ids: bool,
    clock: bool,
    numbers: [u32; 8],
    files: *const Mutex<Files>,
    space: *const crate::mm::paging::AddressSpace,
    /// files by names are for it (not under Landlock); its root and mounts, if
    /// they are not those of the machine; its working directory, the path of it,
    /// and the way there if it has a root of its own
    tree: bool,
    view: *const crate::fs::mount::View,
    way: *const crate::fs::mount::Pos,
    cwd: (*const Node, *const crate::fs::mount::Mnt, *const str),
    /// where its paths begin, those from the root (only if it has one of its
    /// own) and the others, as the known ways are told apart
    begin: (ways::From, ways::From),
    /// with whose rights; those also for access(2); all may be read and searched
    fs: (u32, u32),
    groups: *const [u32],
    same: bool,
    dac: bool,
    /// whose ids it is shown
    whose: *const crate::proc::cred::UserNs,
    nofile: usize,
    /// in such a call now
    inside: bool,
    /// calls made here, and those that took the long way after all
    made: u64,
    gave_up: u64,
    /// pages given (swift/page.rs)
    pages: u64,
}
impl Quick {
    pub const fn new() -> Quick { Quick { state: AtomicU32::new(UNKNOWN), ids: false, clock: false, numbers: [0; 8], files: core::ptr::null(), space: core::ptr::null(), tree: false, view: core::ptr::null(), way: core::ptr::null(), whose: core::ptr::null(), cwd: (core::ptr::null(), core::ptr::null(), ""), begin: (ways::From::NONE, ways::From::NONE), fs: (0, 0), groups: &[], same: false, dac: false, nofile: 0, inside: false, made: 0, gave_up: 0, pages: 0 } }
}

/// Nothing is known; nothing yet, somebody is about to ask; it takes the long
/// way, always or now; all is known.
const UNKNOWN: u32 = 0;
const ASKING: u32 = 1;
const NEVER: u32 = 2;
const NOT_NOW: u32 = 3;
const KNOWN: u32 = 4;

/// The end of such a call.
pub enum End { /** with this result */ Done(i64), /** and somebody waits for what it did */ Late(i64) }
use End::*;

/// Off with `noswift` on the command line.
static OFF: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn init() { if crate::cmdline_arg("noswift").is_some() { OFF.store(true, Relaxed); doubt_all(); } }

// ------------------------------------------------------------ the task

/// Task `p` runs here from now on (or is asked about).
pub fn learn(q: &mut Quick, p: &Process) -> u32 {
    if OFF.load(Relaxed) || crate::syscall::TRACING.load(Relaxed) || p.kthread || p.trace.is_some() || p.seccomp.is_some() || p.sud.is_some() { return NEVER; }
    // (in the middle of a call that waits, or a signal came in the middle of
    // it: `dispatch_inner` puts these back)
    if !matches!(p.state, State::Running) || p.kill.is_some() || p.stop != 0 || p.deadline != 0 || p.rem != 0 || p.waited || p.opening.is_some() || p.sig.saved_mask.is_some() || p.uring.waiting() { return NOT_NOW; }
    q.ids = p.ns.pid.is_none() && p.userns.is_none();
    q.clock = p.ns.time.is_none();
    q.numbers = [p.tgid, p.pid, p.ppid, p.pgid, p.ruid, p.rgid, p.uid, p.gid];
    q.files = alloc::sync::Arc::as_ptr(&p.files);
    q.space = p.space.as_ref().map_or(core::ptr::null(), |s| alloc::sync::Arc::as_ptr(s));
    q.tree = p.land.is_none();
    q.view = p.view.as_ref().map_or(core::ptr::null(), |v| alloc::sync::Arc::as_ptr(v));
    q.way = p.cwd_at.as_ref().map_or(core::ptr::null(), |c| alloc::sync::Arc::as_ptr(c));
    q.cwd = match (&p.view, &p.cwd_at) {
        (None, None) => path::place(p.cwd_in.as_ref(), &p.cwd),
        (Some(v), Some(c)) if c.of(v.ns.as_ref()) && !c.last().mnt.is_proc() => (alloc::sync::Arc::as_ptr(&c.last().node), alloc::sync::Arc::as_ptr(&c.last().mnt), ""),
        _ => (core::ptr::null(), core::ptr::null(), ""),
    };
    q.begin = path::begins(p.view.as_deref(), q.cwd.0, q.cwd.1);
    q.fs = p.fs_ids.unwrap_or((p.uid, p.gid));
    q.groups = &p.groups[..];
    q.same = p.fs_ids.is_none() && p.ruid == p.uid && p.rgid == p.gid;
    q.dac = p.userns.is_none() && p.cred.has(crate::proc::cred::CAP_DAC_OVERRIDE);
    q.whose = p.userns.as_ref().map_or(core::ptr::null(), |u| alloc::sync::Arc::as_ptr(u));
    q.nofile = p.nofile.0;
    KNOWN
}
pub fn starts(p: &Process) { let q = &mut smp::this().quick; let s = learn(q, p); q.state.store(s, Release); }

/// The call it waited in is over: it is the time for others again.
pub fn waited(p: &Process) { if smp::this().quick.state.load(Relaxed) == NOT_NOW { starts(p); } }

fn ask(q: &mut Quick) -> bool {
    if q.state.load(Relaxed) == NEVER { return false; }
    q.state.store(ASKING, SeqCst);
    let s = match grab(&proc::PROCS) { Some(l) => l.get(&proc::current_pid()).map_or(UNKNOWN, |p| learn(q, p)), None => UNKNOWN };
    // (somebody had doubts meanwhile)
    q.state.compare_exchange(ASKING, s, SeqCst, Relaxed).is_ok() && s == KNOWN
}

/// The task here is about to be, or has been, changed in what `learn` knows.
pub fn doubt() { smp::this().quick.state.store(UNKNOWN, SeqCst); }
/// Any task may have been.
pub fn doubt_all() { for i in 0..smp::MAX_CPUS { smp::cpu(i).quick.state.store(UNKNOWN, SeqCst); } }
/// Task `p` ends, perhaps while it runs elsewhere, in the middle of such a
/// call: that is over when this returns, and there will be no other.
pub fn ends(p: &Process) {
    let Some(i) = (p.on_cpu as usize).checked_sub(1) else { return };
    smp::cpu(i).quick.state.store(UNKNOWN, SeqCst);
    if i != smp::id() { smp::ask(i); }
}

/// Is this in the middle of such a call, without the kernel lock?
#[inline]
pub fn inside() -> bool { smp::this().quick.inside }

/// Call `n` has gone the long way: is what `learn` knows still so?
pub fn after(n: u64) {
    let q = &smp::this().quick;
    // read to brk, sigaction to access, pipe to madvise, dup, nanosleep,
    // getpid to recvmsg, getdents to rmdir (not chdir), link to readlink ...
    let same = matches!(n, 0..=14 | 16..=30 | 32..=55 | 61 | 62 | 72..=79 | 82..=94 | 96..=100 | 102 | 104 | 107 | 108 | 110 | 111 | 131 | 137 | 138 | 162 | 186 | 187 | 200..=202 | 217 | 221 | 228..=230
        | 232..=235 | 247 | 254 | 255 | 257 | 258 | 260 | 262 | 263 | 265..=271 | 280 | 281 | 284..=293 | 295 | 296 | 299 | 307 | 309 | 316 | 318 | 319 | 326 | 332 | 334 | 435 | 437 | 439 | 441 | 449);
    if !same || q.state.load(Relaxed) == NOT_NOW { q.state.store(UNKNOWN, SeqCst); }
    // what reaches others: setpgid, ptrace, prlimit, seccomp
    if matches!(n, 101 | 103 | 109 | 302 | 317) { doubt_all(); }
}

/// /proc/lock_stat
pub fn report(s: &mut alloc::string::String) {
    use core::fmt::Write;
    let (mut made, mut not, mut pages) = (0, 0, 0);
    for i in 0..smp::count() { let q = &smp::cpu(i).quick; made += q.made; not += q.gave_up; pages += q.pages; }
    let _ = writeln!(s, "swift_calls {}\nswift_gave_up {}\nswift_pages {}", made, not, pages);
}

// ------------------------------------------------------------ what it holds

/// The lock, if it is free in a moment. Whoever has it may be waiting for this
/// processor (TLB): that is answered.
#[inline]
pub fn grab<T: ?Sized>(m: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    if let Some(g) = m.try_lock() { return Some(g); }
    grab_slowly(m)
}
/// The same for a node.
#[inline]
pub fn hold<T>(m: &Held<T>) -> Option<HeldGuard<'_, T>> {
    if let Some(g) = m.try_lock() { return Some(g); }
    grab_slowly(m)
}
/// To look at it only, which others do meanwhile.
#[inline]
pub fn share<T>(m: &Held<T>) -> Option<SharedGuard<'_, T>> {
    for _ in 0..2000 {
        if let Some(g) = m.share() { return Some(g); }
        smp::serve();
        core::hint::spin_loop();
    }
    None
}
/// What can be tried.
trait Lock { type Guard<'a> where Self: 'a; fn free(&self) -> Option<Self::Guard<'_>>; }
impl<T: ?Sized> Lock for Mutex<T> { type Guard<'a> = MutexGuard<'a, T> where Self: 'a; #[inline] fn free(&self) -> Option<MutexGuard<'_, T>> { self.try_lock() } }
impl<T> Lock for Held<T> { type Guard<'a> = HeldGuard<'a, T> where Self: 'a; #[inline] fn free(&self) -> Option<HeldGuard<'_, T>> { self.try_lock() } }
#[inline(never)]
fn grab_slowly<M: Lock + ?Sized>(m: &M) -> Option<M::Guard<'_>> {
    for _ in 0..2000 {
        smp::serve();
        core::hint::spin_loop();
        if let Some(g) = m.free() { return Some(g); }
    }
    None
}

/// For those with the kernel lock who take a lock that is not free for one they
/// have themselves: it may be a call here that has it, for a moment.
pub fn patient<T: ?Sized>(m: &Mutex<T>) -> Option<MutexGuard<'_, T>> {
    for _ in 0..if smp::count() > 1 { 20_000 } else { 1 } { if let Some(g) = m.try_lock() { return Some(g); } core::hint::spin_loop(); }
    None
}

/// The open file behind a descriptor.
#[inline]
fn file(q: &Quick, fd: u64) -> Option<FileRef> {
    for _ in 0..2000 {
        // (the table is there as long as nobody has doubts, and nobody else
        // got an answer of this processor since: `ends`)
        if q.state.load(SeqCst) != KNOWN { return None; }
        if let Some(t) = unsafe { &*q.files }.try_lock() { return t.at(fd as u32 as usize).cloned(); }
        smp::serve();
        core::hint::spin_loop();
    }
    None
}

use crate::mm::paging::from_user;
extern "C" {
    fn swift_copy(to: *mut u8, from: *const u8, n: usize) -> usize;
    fn swift_zero(to: *mut u8, n: usize) -> usize;
    fn swift_end();
}
/// Did the copy meet a page that is not there? It ends there.
#[inline]
pub fn fault(tf: &mut TrapFrame) -> bool {
    let (from, to) = (swift_copy as *const () as usize as u64, swift_end as *const () as usize as u64);
    if tf.rip < from || tf.rip >= to { return false; }
    tf.rip = to;
    true
}
fn user<R>(f: impl FnOnce() -> R) -> R { crate::hardening::stac(); let r = f(); crate::hardening::clac(); r }
/// To the program; false: not all of it could be written.
#[inline]
pub fn give(to: u64, from: *const u8, n: usize) -> bool { crate::mm::paging::user_range(to, n as u64) && user(|| unsafe { swift_copy(from_user(to) as *mut u8, from, n) }) == 0 }
/// From the program.
#[inline]
pub fn fetch(to: *mut u8, from: u64, n: usize) -> bool { crate::mm::paging::user_range(from, n as u64) && user(|| unsafe { swift_copy(to, from_user(from) as *const u8, n) }) == 0 }
fn blank(to: u64, n: usize) -> bool { crate::mm::paging::user_range(to, n as u64) && user(|| unsafe { swift_zero(from_user(to) as *mut u8, n) }) == 0 }
fn give_all<T: Copy>(to: u64, v: &T) -> bool { give(to, v as *const T as *const u8, core::mem::size_of::<T>()) }

/// Something happened to the pipe or counter at `at`: does anybody wait for it?
fn changed(r: i64, at: *const u8) -> End {
    let c = smp::this();
    c.stamps.store(c.stamps.load(Relaxed).wrapping_add(1), SeqCst);
    if proc::runq::stamp(proc::stamp_of(at as u64)) || crate::syscall::uring::any() { Late(r) } else { Done(r) }
}

// ------------------------------------------------------------ the calls

/// 0: it has to take the long way. 1: done, back to the program. 2: done, but
/// the scheduler has to look (`trap::late`).
#[no_mangle]
pub extern "C" fn syscall_swift(tf: &mut TrapFrame) -> u32 {
    let c = smp::this();
    let q = &mut c.quick;
    let n = tf.nr();
    if !matches!(n, 0..=8 | 14 | 17 | 19..=21 | 39 | 44..=47 | 72 | 89 | 96 | 102 | 104 | 107 | 108 | 110 | 111 | 186 | 201 | 202 | 228 | 232 | 234 | 257 | 262 | 267 | 269 | 271 | 281 | 309 | 332) { return 0; }
    if q.state.load(Relaxed) != KNOWN && !ask(q) { return 0; }
    crate::mm::heap::cpu_sync(c.id as usize);
    // (the time of one in sixteen counts for all)
    q.made += 1;
    let from = if q.made & 15 == 0 { cpu::rdtsc() } else { 0 };
    q.inside = true;
    let r = call(q, n, tf.args());
    q.inside = false;
    if from != 0 { c.sys += cpu::rdtsc().saturating_sub(from) * 16; }
    match r {
        Some(Done(r)) => { tf.set_ret(r as u64); 1 }
        Some(Late(r)) => { tf.set_ret(r as u64); 2 }
        None => { q.gave_up += 1; 0 }
    }
}

#[inline]
fn call(q: &Quick, n: u64, [a, b, c, d, e, f]: [u64; 6]) -> Option<End> {
    const HERE: i64 = -100;
    let at = a as i32 as i64;
    match n {
        2 => path::open(q, HERE, a, b as u32),
        257 => path::open(q, at, b, c as u32),
        3 => path::close(q, a),
        4 => path::stat(q, HERE, a, b, 0),
        6 => path::stat(q, HERE, a, b, 0x100),
        262 => path::stat(q, at, b, c, d),
        5 => path::fstat(q, a, 0, b),
        332 => path::statx(q, at, b, c as u32, d as u32, e),
        21 => path::access(q, HERE, a, b as u32),
        269 => path::access(q, at, b, c as u32),
        89 => path::readlink(q, HERE, a, b, c),
        267 => path::readlink(q, at, b, c, d),
        72 => path::fcntl(q, a, b as u32, c),
        0 => read(q, a, b, c),
        1 => write(q, a, b, c),
        202 => futex(q, a, b as u32, c as u32, f as u32),
        19 | 20 => local::vector(q, a, b, c, n == 20),
        44 => if e == 0 { local::plain(q, a, b, c, d as u32, true) } else { None },
        45 => if e == 0 { local::plain(q, a, b, c, d as u32, false) } else { None },
        46 | 47 => local::message(q, a, b, c as u32, n == 46),
        7 => poll(q, a, b, c as i32 == 0),
        271 => if d == 0 && c != 0 { let mut t = [1u64; 2]; if !fetch(t.as_mut_ptr() as *mut u8, c, 16) { return None; } poll(q, a, b, t == [0, 0]) } else if d == 0 { poll(q, a, b, false) } else { None },
        232 => epoll(q, a, b, c as i32, d as i32 == 0),
        281 => if e == 0 { epoll(q, a, b, c as i32, d as i32 == 0) } else { None },
        8 => lseek(q, a, b as i64, c as u32),
        17 => pread(q, a, b, c, d as i64),
        234 => tell(q, a as i64, b as i64, c),
        14 => if d == 8 { mask(a as u32, b, c) } else { None },
        39 | 102 | 104 | 107 | 108 | 110 | 111 | 186 => {
            if !q.ids { return None; }
            Some(Done(q.numbers[match n { 39 => 0, 186 => 1, 110 => 2, 111 => 3, 102 => 4, 104 => 5, 107 => 6, _ => 7 }] as i64))
        }
        228 => {
            if !q.clock { return None; }
            let ns = match a {
                0 | 5 | 8 | 11 => crate::time::now_ns(),
                1 | 4 | 6 => crate::arch::pit::uptime_ns(),
                7 | 9 => crate::arch::pit::uptime_ns() + crate::time::slept_us() * 1000,
                _ => return None,
            };
            give_all(b, &[ns / 1_000_000_000, ns % 1_000_000_000]).then_some(Done(0))
        }
        96 => { let us = crate::time::now_us(); (b == 0 && give_all(a, &[us / 1_000_000, us % 1_000_000])).then_some(Done(0)) }
        201 => { let t = crate::time::now(); (a == 0 || give_all(a, &t)).then_some(Done(t as i64)) }
        309 => { let id = smp::id() as u32; ((a == 0 || give_all(a, &id)) && (b == 0 || give_all(b, &0u32))).then_some(Done(0)) }
        _ => None,
    }
}

/// tgkill(2) of a task to itself (raise) with a signal that it ignores.
fn tell(q: &Quick, group: i64, task: i64, sig: u64) -> Option<End> {
    if !q.ids || group != q.numbers[0] as i64 || task != q.numbers[1] as i64 || sig > 64 || sig == 9 || (18..=22).contains(&sig) { return None; }
    if sig == 0 { return Some(Done(0)); }
    let l = grab(&proc::PROCS)?;
    let me = l.get(&proc::current_pid())?;
    (me.trace.is_none() && me.sig.mask & 1 << (sig - 1) == 0 && proc::signal::action_ignores(sig as u32, me.sig.actions[sig as usize].handler)).then_some(Done(0))
}

/// The signals this task does not want now. (Every pthread_create, fork and
/// raise of the C library asks twice.)
fn mask(how: u32, set: u64, old: u64) -> Option<End> {
    let mut s = 0u64;
    if set != 0 && (how > 2 || !fetch(&mut s as *mut u64 as *mut u8, set, 8)) { return None; }
    let mut l = grab(&proc::PROCS)?;
    let me = l.get(&proc::current_pid())?;
    let was = me.sig.mask;
    let new = if set == 0 { was } else { (match how { 0 => was | s, 1 => was & !s, _ => s }) & !crate::syscall::process::UNBLOCKABLE };
    // (one that waits for just this is delivered on the way out of a call)
    if was & !new != 0 && (me.sig.pending | if me.tgid != me.pid { l.get(&me.tgid).map_or(!0, |l| l.sig.pending) } else { 0 }) & was & !new != 0 { return None; }
    if old != 0 && !give_all(old, &was) { return None; }
    if new != was { l.get_mut(&proc::current_pid())?.sig.mask = new; }
    Some(Done(0))
}

/// poll(2): `at_once`, or something is there already.
fn poll(q: &Quick, at: u64, n: u64, at_once: bool) -> Option<End> {
    const MANY: usize = 32;
    let mut v = [[0u16; 4]; MANY];
    let n = n as usize;
    if n > MANY || !fetch(v.as_mut_ptr() as *mut u8, at, n * 8) { return None; }
    let mut hit = 0;
    for e in &mut v[..n] {
        let fd = (e[0] as u32 | (e[1] as u32) << 16) as i32;
        e[3] = 0;
        if fd < 0 { continue; }
        let f = file(q, fd as u64)?;
        e[3] = file::poll_now(&f)?.0 & (e[2] | file::POLLERR | file::POLLHUP);
        hit += (e[3] != 0) as i64;
    }
    ((hit > 0 || at_once) && give(at, v.as_ptr() as *const u8, n * 8)).then_some(Done(hit))
}
fn epoll(q: &Quick, fd: u64, to: u64, max: i32, at_once: bool) -> Option<End> {
    use crate::syscall::fs::EVENT;
    if max <= 0 { return None; }
    let ep = { let f = file(q, fd)?; let g = grab(&f)?; let FileKind::Epoll(e) = &g.kind else { return None }; e.clone() };
    let mut kept = alloc::vec::Vec::new();
    let mut set = grab(&ep)?;
    let n = set.take_now(max as usize, &mut kept, |i, r, data| {
        let mut b = [0u8; EVENT];
        b[..4].copy_from_slice(&r.to_le_bytes());
        b[EVENT - 8..].copy_from_slice(&data.to_le_bytes());
        give(to + (i * EVENT) as u64, b.as_ptr(), EVENT)
    })?;
    (n > 0 || at_once).then_some(Done(n as i64))
}

/// To wake those who wait for a word, most often nobody; to wait for one that
/// is not any more what it should be.
fn futex(q: &Quick, at: u64, op: u32, val: u32, bits: u32) -> Option<End> {
    let mut now = 0u32;
    // (the word is there)
    if at & 3 != 0 || !fetch(&mut now as *mut u32 as *mut u8, at, 4) { return None; }
    let cmd = op & 127;
    let bits = if cmd < 9 { u32::MAX } else { bits };
    if bits == 0 { return None; }
    match cmd {
        0 | 9 => (now != val).then_some(Done(-11)),
        1 | 10 => {
            if q.space.is_null() || q.state.load(SeqCst) != KNOWN { return None; }
            let k = crate::futex::key_now(unsafe { &*q.space }, at, op & 128 != 0)?;
            Some(match crate::futex::wake_now(k, val, bits)? { 0 => Done(0), n => Late(n as i64) })
        }
        _ => None,
    }
}

/// May such a file be read or written here? Nobody wants to be told of it, and
/// its position is its own.
fn plain(g: &OpenFile, write: bool) -> bool {
    let way = g.flags & file::O_ACCMODE;
    way != 3 && way != (if write { file::O_RDONLY } else { file::O_WRONLY }) && g.flags & (file::O_PATH | file::O_DIRECT) == 0 && !g.busy && !crate::fs::notify::wide_any()
        && crate::fs::owner::WATCHED.load(Relaxed) == 0
        && g.fifo.as_ref().is_none_or(|f| f.0.watch.load(Relaxed) == 0) && g.from.as_ref().is_none_or(|d| d.watch.load(Relaxed) == 0)
}
/// Not more at once: interrupts are off.
const MOST: u64 = 1 << 20;

fn read(q: &Quick, fd: u64, to: u64, len: u64) -> Option<End> {
    if len > MOST { return None; }
    let f = file(q, fd)?;
    let mut g = grab(&f)?;
    if !matches!(g.kind, FileKind::EventFd(_)) && !plain(&g, false) { return None; }
    if let FileKind::Socket(_) = &g.kind { return local::recv(&mut g, &[[to, len]], 0, None); }
    let g = &mut *g;
    let (r, end) = match &g.kind {
        FileKind::Node(n) => {
            let (r, data) = read_node(n, g.offset, to, len, g.flags, g.mount_flags())?;
            if data { g.offset += r as u64; }
            (r as i64, Done(r as i64))
        }
        FileKind::PipeRead(p) => {
            if len == 0 { return Some(Done(0)); }
            let mut pp = grab(p)?;
            if pp.buf.is_empty() && pp.writers != 0 && g.flags & file::O_NONBLOCK == 0 { pp = linger(p, pp, 1, |p| !p.buf.is_empty())?; }
            pp.last[0] = cpu::rdtsc();
            if pp.buf.is_empty() {
                if pp.writers == 0 { (0, Done(0)) } else if g.flags & file::O_NONBLOCK != 0 { (-11, Done(-11)) } else { return None }
            } else {
                let n = (len as usize).min(pp.buf.len());
                let (a, b) = pp.buf.as_slices();
                let k = n.min(a.len());
                if !give(to, a.as_ptr(), k) || n > k && !give(to + k as u64, b.as_ptr(), n - k) { return None; }
                let full = !pp.roomy();
                pp.buf.drop_front(n);
                if full && pp.roomy() { pp.room += 1; }
                drop(pp);
                // (who writes waits only when it was nearly full)
                (n as i64, if full { changed(n as i64, address(p)) } else { Done(n as i64) })
            }
        }
        FileKind::EventFd(e) => {
            if len < 8 || g.busy || crate::fs::owner::WATCHED.load(Relaxed) != 0 { return None; }
            let mut v = grab(e)?;
            if v.count == 0 { if g.flags & file::O_NONBLOCK != 0 { (-11, Done(-11)) } else { return None } } else {
                let n = if v.semaphore { 1 } else { v.count };
                if !give_all(to, &n) { return None; }
                v.count -= n;
                drop(v);
                (8, changed(8, alloc::sync::Arc::as_ptr(e) as *const u8))
            }
        }
        _ => return None,
    };
    if r != 0 { g.rd_seq += 1; }
    Some(end)
}
fn address(p: &alloc::sync::Arc<Mutex<Pipe>>) -> *const u8 { alloc::sync::Arc::as_ptr(p) as *const u8 }

fn pread(q: &Quick, fd: u64, to: u64, len: u64, at: i64) -> Option<End> {
    if len > MOST || at < 0 { return None; }
    let f = file(q, fd)?;
    // (what kind of file it is does not change, so the lock can go)
    let (n, flags, mount) = { let g = grab(&f)?; if !plain(&g, false) { return None; } let FileKind::Node(n) = &g.kind else { return None }; (n as *const alloc::sync::Arc<Node>, g.flags, g.mount_flags()) };
    let n = unsafe { &*n };
    let (r, true) = read_node(n, at as u64, to, len, flags, mount)? else { return None };
    let r = r as i64;
    if r != 0 { grab(&f)?.rd_seq += 1; }
    Some(Done(r))
}

/// How much, and whether that moves the place in the file on.
fn read_node(n: &Node, at: u64, to: u64, len: u64, flags: u32, mount: u32) -> Option<(usize, bool)> {
    if n.watch.load(Relaxed) != 0 { return None; }
    use crate::fs::mount::{NOATIME, RO, STRICTATIME};
    let stamp = len > 0 && flags & file::O_NOATIME == 0 && mount & (RO | NOATIME) == 0;
    let g = share(&n.inner)?;
    if !g.loaded || crate::fs::fuse::is(g.vol) { return None; }
    let r = match &g.kind {
        Kind::Shm(o) => o.give(at, to, len as usize)?,
        Kind::File(d) => {
            let n = (len as usize).min(d.len().saturating_sub(at.min(d.len() as u64) as usize));
            if n > 0 && !give(to, d[at as usize..].as_ptr(), n) { return None; }
            n
        }
        Kind::Dev(Device::Null) => return Some((0, false)),
        Kind::Dev(Device::Zero) => return blank(to, len as usize).then_some((len as usize, false)),
        _ => return None,
    };
    if stamp && g.read_due(mount & STRICTATIME != 0) { drop(g); hold(&n.inner)?.read_now(mount & STRICTATIME != 0); }
    Some((r, true))
}

/// The other end of a pipe is at work on another processor, and will have done
/// its part in less time than it takes to go to sleep and to be woken: this one
/// waits for it awake, for twenty microseconds at most, if nothing else wants to
/// run here. Where that was in vain a few times it is not tried any more, but
/// now and then.
fn linger<'a>(p: &'a file::PipeRef, mut g: spin::MutexGuard<'a, file::Pipe>, other: usize, there: impl Fn(&file::Pipe) -> bool) -> Option<spin::MutexGuard<'a, file::Pipe>> {
    let t0 = cpu::rdtsc();
    let us = crate::arch::pit::tsc_khz() / 1000;
    if t0.wrapping_sub(g.last[other]) > 40 * us || proc::runq::pending() || smp::count() < 2 { return Some(g); }
    if g.pace <= 0 { g.pace -= 1; if g.pace > -32 { return Some(g); } g.pace = 1; }
    loop {
        drop(g);
        for _ in 0..8 { core::hint::spin_loop(); }
        smp::serve();
        // (somebody is to run here, or the time is up: to sleep after all)
        let late = cpu::rdtsc().wrapping_sub(t0) > 20 * us || proc::runq::pending();
        g = grab(p)?;
        if there(&g) { g.pace = (g.pace + 1).min(4); return Some(g); }
        if late || g.readers == 0 || g.writers == 0 { g.pace -= 1; return Some(g); }
    }
}

fn write(q: &Quick, fd: u64, from: u64, len: u64) -> Option<End> {
    if len > MOST { return None; }
    let f = file(q, fd)?;
    let mut g = grab(&f)?;
    if !matches!(g.kind, FileKind::EventFd(_)) && !plain(&g, true) { return None; }
    if let FileKind::Socket(_) = &g.kind { return local::send(q, &mut g, &[[from, len]], 0); }
    let g = &mut *g;
    match &g.kind {
        FileKind::Node(n) => {
            if n.watch.load(Relaxed) != 0 || !matches!(hold(&n.inner)?.kind, Kind::Dev(Device::Null)) || !crate::mm::paging::user_range(from, len) { return None; }
            Some(Done(len as i64))
        }
        FileKind::PipeWrite(p) => {
            let mut pp = grab(p)?;
            // (SIGPIPE; to wait for room)
            if pp.readers == 0 || len == 0 { return None; }
            if pp.cap <= pp.buf.len() && g.flags & file::O_NONBLOCK == 0 { pp = linger(p, pp, 0, |p| p.cap > p.buf.len())?; }
            pp.last[1] = cpu::rdtsc();
            let space = pp.cap.saturating_sub(pp.buf.len());
            let quick = g.flags & file::O_NONBLOCK != 0;
            let n = if quick { space.min(len as usize) } else { len as usize };
            if space == 0 && !quick { return None; }
            if space == 0 || quick && len as usize <= file::PIPE_BUF && space < len as usize { g.wr_seq += 1; return Some(Done(-11)); }
            if !pp.buf.reserve(n) || !pp.buf.fill(n, |to, at, n| fetch(to, from + at as u64, n)) { return None; }
            pp.came += 1;
            drop(pp);
            if n < len as usize { g.wr_seq += 1; }
            Some(changed(n as i64, address(p)))
        }
        FileKind::EventFd(e) => {
            let mut v = 0u64;
            if len < 8 || g.busy || crate::fs::owner::WATCHED.load(Relaxed) != 0 || !fetch(&mut v as *mut u64 as *mut u8, from, 8) || v == u64::MAX { return None; }
            let mut w = grab(e)?;
            if u64::MAX - w.count <= v { return None; }
            w.count += v;
            w.writes += 1;
            drop(w);
            if len != 8 { g.wr_seq += 1; }
            Some(changed(8, alloc::sync::Arc::as_ptr(e) as *const u8))
        }
        _ => None,
    }
}

fn lseek(q: &Quick, fd: u64, to: i64, whence: u32) -> Option<End> {
    let f = file(q, fd)?;
    let mut g = grab(&f)?;
    if g.busy || g.flags & file::O_PATH != 0 { return None; }
    let size = {
        let FileKind::Node(n) = &g.kind else { return None };
        let i = hold(&n.inner)?;
        if crate::fs::fuse::is(i.vol) { return None; }
        match &i.kind { Kind::File(d) if i.loaded || whence < 2 => d.len() as i64, Kind::Shm(_) if whence < 2 => 0, Kind::Shm(o) => o.try_size()? as i64, _ => return None }
    };
    let new = match whence { 0 => to, 1 => (g.offset as i64).checked_add(to)?, 2 => size.checked_add(to)?, _ => return None };
    if new < 0 { return None; }
    g.offset = new as u64;
    Some(Done(new))
}
