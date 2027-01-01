//! System call layer. Numbers and structure layouts follow the Linux x86_64
//! ABI so that unmodified Linux programs (CachyOS packages, tuxjail)
//! run; FreeTNU-specific calls live at 500+.
pub mod fs;
pub mod mem;
mod mount;
pub mod net;
pub use net::{admin_of, net_admin};
pub mod path;
pub mod process;
pub mod pidfd;
pub mod mq;
pub mod keys;
mod lock;
mod misc;
mod newer;
pub mod numa;
pub mod aio;
pub mod uring;
pub mod anon;
#[cfg_attr(not(target_arch = "x86_64"), path = "compat_none.rs")]
pub mod compat;
pub mod ipc;

use crate::arch::idt::TrapFrame;
use crate::fs::file::{FileRef, Io};
use crate::fs::vfs;
use crate::proc::cred::{capable, CAP_SYS_ADMIN};
use crate::proc::{self, State};
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;
pub use path::{resolve_at, upath_at, upath_entry, At};

pub static HOSTNAME: Mutex<String> = Mutex::new(String::new());
pub static DOMAINNAME: Mutex<String> = Mutex::new(String::new());

pub const EPERM: i64 = -1; pub const ENOENT: i64 = -2; pub const ESRCH: i64 = -3; pub const EINTR: i64 = -4;
pub const EIO: i64 = -5; pub const E2BIG: i64 = -7; pub const ENOEXEC: i64 = -8; pub const EBADF: i64 = -9;
pub const ECHILD: i64 = -10; pub const EAGAIN: i64 = -11; pub const ENOMEM: i64 = -12; pub const EACCES: i64 = -13;
pub const EFAULT: i64 = -14; pub const EBUSY: i64 = -16; pub const EEXIST: i64 = -17; pub const EXDEV: i64 = -18;
pub const ENODEV: i64 = -19; pub const ENOTDIR: i64 = -20; pub const EISDIR: i64 = -21; pub const EINVAL: i64 = -22;
pub const EMFILE: i64 = -24; pub const ENOTTY: i64 = -25; pub const EFBIG: i64 = -27; pub const ENOSPC: i64 = -28;
pub const ESPIPE: i64 = -29; pub const EROFS: i64 = -30; pub const EPIPE: i64 = -32; pub const ERANGE: i64 = -34;
pub const ENAMETOOLONG: i64 = -36; pub const ENOSYS: i64 = -38; pub const ENOTEMPTY: i64 = -39; pub const ENOTSOCK: i64 = -88;
pub const EOPNOTSUPP: i64 = -95; pub const ETIMEDOUT: i64 = -110;

pub const AT_FDCWD: i64 = -100;
pub const AT_SYMLINK_NOFOLLOW: u64 = 0x100;
pub const AT_REMOVEDIR: u64 = 0x200;
pub const AT_EMPTY_PATH: u64 = 0x1000;

// ------------------------------------------------------------ user memory

fn cur_space() -> Option<alloc::sync::Arc<crate::mm::paging::AddressSpace>> { proc::current_space() }

/// Validate a user range, faulting in demand-paged memory.
pub fn check(ptr: u64, len: usize, write: bool) -> Result<(), i64> {
    if len == 0 { return Ok(()); }
    if ptr == 0 || ptr.checked_add(len as u64).map_or(true, |e| e > 0x0000_8000_0000_0000) { return if ptr >> 63 != 0 && uring::lent_mem(ptr, len) { Ok(()) } else { Err(EFAULT) }; }
    let pml4 = crate::arch::cpu::loaded();
    let mut p = ptr & !0xfff;
    let mut space = None;
    while p < ptr + len as u64 {
        if !crate::mm::paging::user_ok(pml4, p, write) {
            if space.is_none() { space = cur_space(); }
            if !space.as_ref().is_some_and(|s| s.bring_in(p.max(ptr), write)) || !crate::mm::paging::user_ok(pml4, p, write) { return Err(EFAULT); }
        }
        p += 0x1000;
    }
    Ok(())
}

/// Is the current program about to end? Long calls look at this now and then.
pub fn ending() -> bool { proc::with_current(|p| p.kill.is_some() || p.sig.pending & 1 << 8 != 0) }

pub fn uslice<'a>(ptr: u64, len: usize) -> Result<&'a [u8], i64> {
    check(ptr, len, false)?;
    if len == 0 { return Ok(&[]); }
    Ok(unsafe { core::slice::from_raw_parts(crate::mm::paging::from_user(ptr) as *const u8, len) })
}

pub fn uslice_mut<'a>(ptr: u64, len: usize) -> Result<&'a mut [u8], i64> {
    check(ptr, len, true)?;
    if len == 0 { return Ok(&mut []); }
    Ok(unsafe { core::slice::from_raw_parts_mut(crate::mm::paging::from_user(ptr) as *mut u8, len) })
}

pub fn ustr(ptr: u64) -> Result<String, i64> { ustr_max(ptr, 4096, ENAMETOOLONG) }

/// The string at `ptr`, at most `max` bytes (else `err`).
fn ustr_max(ptr: u64, max: usize, err: i64) -> Result<String, i64> {
    let mut v = Vec::new();
    let mut p = ptr;
    loop {
        // what is left of this page
        check(p, 1, false)?;
        let n = 4096 - (p & 0xfff) as usize;
        let s = uslice(p, n)?;
        let k = s.iter().position(|&b| b == 0);
        v.extend_from_slice(&s[..k.unwrap_or(n)]);
        if v.len() > max { return Err(err); }
        if k.is_some() { break; }
        p += n as u64;
    }
    Ok(String::from_utf8(v).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

/// Arguments and environment: as on Linux, 128 KiB each and 2 MiB in all.
pub fn ustr_array(ptr: u64) -> Result<Vec<String>, i64> {
    let mut out: Vec<String> = Vec::new();
    if ptr == 0 { return Ok(out); }
    let mut p = ptr;
    let mut all = 0;
    loop {
        let s: u64 = get(p)?;
        if s == 0 { break; }
        let a = ustr_max(s, 128 << 10, E2BIG)?;
        all += a.len() + 9;
        if all > 2 << 20 { return Err(E2BIG); }
        out.push(a);
        p += 8;
    }
    Ok(out)
}

pub fn put<T: Copy>(ptr: u64, v: T) -> Result<(), i64> {
    let s = uslice_mut(ptr, core::mem::size_of::<T>())?;
    unsafe { core::ptr::write_unaligned(s.as_mut_ptr() as *mut T, v); }
    Ok(())
}

pub fn get<T: Copy>(ptr: u64) -> Result<T, i64> {
    let s = uslice(ptr, core::mem::size_of::<T>())?;
    Ok(unsafe { core::ptr::read_unaligned(s.as_ptr() as *const T) })
}

/// A word of the program's memory, writable, that its other threads may be
/// changing at the same moment: for atomic operations only.
pub fn atomic_u32(ptr: u64) -> Result<&'static core::sync::atomic::AtomicU32, i64> {
    if ptr & 3 != 0 { return Err(EINVAL); }
    let s = uslice_mut(ptr, 4)?;
    Ok(unsafe { core::sync::atomic::AtomicU32::from_ptr(s.as_mut_ptr() as *mut u32) })
}

pub fn put_bytes(ptr: u64, b: &[u8]) -> Result<(), i64> { uslice_mut(ptr, b.len())?.copy_from_slice(b); Ok(()) }

// ------------------------------------------------------------ common helpers

pub fn creds() -> (u32, u32) { proc::with_current(|p| p.fs_ids.unwrap_or((p.uid, p.gid))) }
/// The effective ids, also after setfsuid.
pub fn effective() -> (u32, u32) { proc::with_current(|p| (p.uid, p.gid)) }
/// The administrator of the system: not "root" of a user namespace.
pub fn is_root() -> bool { capable(CAP_SYS_ADMIN) }

/// The file behind a descriptor, for a call that does something with it. One
/// opened with O_PATH only names a file, which nobody has been asked for: it
/// is no such descriptor.
pub fn get_fd(fd: u64) -> Result<FileRef, i64> {
    let f = get_fd_path(fd)?;
    let named = f.lock().flags & crate::fs::file::O_PATH != 0;
    if named { Err(EBADF) } else { Ok(f) }
}

/// The same, if it was opened for reading (or for writing).
pub fn get_fd_for(fd: u64, write: bool) -> Result<FileRef, i64> { get_fd(fd).and_then(|f| if crate::fs::file::may(&f, write) { Ok(f) } else { Err(EBADF) }) }

/// The same with those of O_PATH: only for calls that hand the descriptor on or
/// take it as the name of a file (fstat, fchdir, openat and its relatives, dup).
pub fn get_fd_path(fd: u64) -> Result<FileRef, i64> {
    let files = proc::with_current(|p| p.files.clone());
    let g = files.lock();
    if let Some(f) = g.at(fd as usize) { return Ok(f.clone()); }
    proc::with_current(|p| uring::lent_file(&p.uring.lent, fd)).ok_or(EBADF)
}

/// Is there room for one more descriptor? (Asked before something is made that
/// would stay behind without one.)
pub fn fd_room() -> bool {
    let (files, max) = proc::with_current(|p| (p.files.clone(), p.nofile.0));
    let g = files.lock();
    (0..max).any(|i| g.fds.get(i).is_none_or(|f| f.is_none()))
}

pub fn alloc_fd_from(f: FileRef, cloexec: bool, min: usize) -> i64 {
    let (files, max) = proc::with_current(|p| (p.files.clone(), p.nofile.0));
    let mut g = files.lock();
    let mut fd = min;
    while fd < g.fds.len() && g.fds[fd].is_some() { fd += 1; }
    if fd >= max { return EMFILE; }
    while g.fds.len() <= fd { g.fds.push(None); g.cloexec.push(false); }
    g.fds[fd] = Some(f);
    g.cloexec[fd] = cloexec;
    fd as i64
}

pub fn alloc_fd(f: FileRef, cloexec: bool) -> i64 { alloc_fd_from(f, cloexec, 0) }

/// Remove a descriptor; the file is dropped after the table lock is released.
pub fn close_fd(fd: u64) -> i64 {
    let files = proc::with_current(|p| p.files.clone());
    let old = {
        let mut g = files.lock();
        match g.fds.get_mut(fd as usize) { Some(slot) if slot.is_some() => slot.take(), _ => return EBADF }
    };
    // fcntl's locks: closing any descriptor of the file gives them up
    if let Some(n) = old.as_ref().and_then(crate::fs::file::node_of) { crate::fs::locks::closed(alloc::sync::Arc::as_ptr(&n) as usize, proc::with_current(|p| p.tgid)); }
    let r = old.as_ref().map_or(0, crate::fs::fuse::flush);
    drop(old);
    crate::compat::gfx::release_dead();
    r
}

pub fn io_result(tf: &mut TrapFrame, io: Io) -> i64 {
    match io {
        Io::Done(n) => n,
        Io::Block(b) => wait_on(tf, b),
    }
}

/// Wait and begin again, at most as long as the socket waited for allows
/// (SO_RCVTIMEO, SO_SNDTIMEO).
pub fn wait_on(tf: &mut TrapFrame, b: proc::Block) -> i64 {
    let b = match b {
        proc::Block::Files(v, 0) if v.len() == 1 => {
            let s = match &v[0].0.lock().kind { crate::fs::file::FileKind::Socket(s) => Some(s.clone()), _ => None };
            let ms = s.map_or(0, |s| s.timeout(v[0].1 & 4 != 0));
            match wait_deadline(if ms == 0 { -1 } else { ms_ns(ms as i64) }) { Ok(d) => proc::Block::Files(v, d), Err(()) => return EAGAIN }
        }
        b => b,
    };
    proc::block_current(tf, b);
    0
}

/// Deadline handling for restartable timed waits: `ns` from now, < 0: no
/// timeout. Returns Err(()) when the wait has expired.
pub fn wait_deadline(ns: i64) -> Result<u64, ()> {
    let now = crate::arch::pit::uptime_ns();
    proc::with_current(|p| {
        if p.deadline != 0 {
            if now >= p.deadline { p.deadline = 0; return Err(()); }
            return Ok(p.deadline);
        }
        if ns < 0 { return Ok(0); }
        if ns == 0 { return Err(()); }
        p.deadline = now + ns as u64;
        Ok(p.deadline)
    })
}

/// A timeout in ms (< 0: none) in ns.
pub fn ms_ns(ms: i64) -> i64 { if ms < 0 { -1 } else { ms.saturating_mul(1_000_000) } }
/// The time in a timespec in ns, -1: there is none. (One that is out of reach
/// is as good as 292 years.)
pub fn timespec_ns(ptr: u64) -> Result<i64, i64> {
    if ptr == 0 { return Ok(-1); }
    let t: [i64; 2] = get(ptr)?;
    if t[0] < 0 || t[1] < 0 || t[1] >= 1_000_000_000 { return Err(EINVAL); }
    Ok(t[0].saturating_mul(1_000_000_000).saturating_add(t[1]))
}
/// ns until the absolute time at `ptr`, by the wall clock or the uptime. Such a
/// wait by the wall clock ends sooner or later when that is set (time::moved).
pub fn until_ns(ptr: u64, wall: bool) -> Result<i64, i64> { until_clock(ptr, wall as u8) }
/// The same by clock 0: uptime, 1: wall, 2: with the time the machine slept.
pub fn until_clock(ptr: u64, clock: u8) -> Result<i64, i64> {
    let at = timespec_ns(ptr)?;
    if at < 0 { return Ok(-1); }
    proc::with_current(|p| p.by_clock = clock);
    let up = || crate::arch::pit::uptime_ns() as i64;
    let now = match clock { 1 => crate::time::now_ns() as i64, 2 => up() + crate::time::slept_us() as i64 * 1000 + proc::ns::time_off(true), _ => up() + proc::ns::time_off(false) };
    Ok(at.saturating_sub(now).max(0))
}

// ------------------------------------------------------------ dispatcher

pub fn dispatch(tf: &mut TrapFrame) {
    // system calls read and write user buffers directly: allow it (SMAP)
    // for the call; the trap entry clears AC again for anything else
    crate::hardening::stac();
    if crate::ptrace::enter(tf) { crate::hardening::clac(); return; }
    if let Some(r) = crate::seccomp::check_sud(tf.nr_seen() as u32, crate::seccomp::ARCH_64, tf.rip, tf.args_seen()) {
        tf.set_ret(r as u64);
    } else {
        match crate::seccomp::check(tf.nr_seen() as u32, crate::seccomp::ARCH_64, tf.rip, tf.args_seen()) {
            None => { dispatch_inner(tf); if crate::fs::owner::WATCHED.load(core::sync::atomic::Ordering::Relaxed) != 0 { crate::fs::owner::look(); } }
            Some(crate::seccomp::HOLD) => tf.again(),
            Some(r) => tf.set_ret(r as u64),
        }
    }
    crate::ptrace::leave();
    crate::hardening::clac();
}

/// Which arguments of a call are descriptors (bit 0: the first). They are
/// `int`s: what the program has in the upper half of the register means
/// nothing, and compilers do leave things there.
fn descriptors(n: u64) -> u32 {
    match n {
        // read, write, close, fstat, lseek, ioctl, pread64 to writev, dup
        0 | 1 | 3 | 5 | 8 | 16..=20 | 32
        // connect to getsockopt
        | 42..=52 | 54 | 55
        // fcntl to fdatasync, ftruncate, getdents, fchdir, fchmod, fchown, fstatfs
        | 72..=75 | 77 | 78 | 81 | 91 | 93 | 138
        // readahead, f*xattr, getdents64, fadvise64, epoll_wait
        | 187 | 190 | 193 | 196 | 199 | 217 | 221 | 232
        // mq_*, inotify, the *at family
        | 242..=245 | 254 | 255 | 257..=263 | 267..=269 | 280 | 281 | 285..=289
        // vmsplice, sync_file_range, preadv, pwritev, accept4..., syncfs, setns
        | 277 | 278 | 295 | 296 | 299 | 301 | 303 | 304 | 306..=308
        // execveat, preadv2, pwritev2, statx, pidfd_send_signal, close_range, openat2...
        | 322 | 426 | 427 | 327 | 328 | 332 | 424 | 428 | 431..=434 | 437..=440 | 441 | 442 | 448 | 451 | 452 | 463..=466 => 1,
        9 => 1 << 4,                            // mmap
        33 | 40 | 276 | 292 => 3,               // dup2, sendfile, tee, dup3
        // epoll_ctl, renameat, linkat, splice, renameat2, copy_file_range
        233 | 264 | 265 | 275 | 316 | 326 | 429 => 5,
        266 => 2,                               // symlinkat
        _ => 0,
    }
}

/// Carry out call `n`. (Also for an entry of an io_uring.)
fn route(tf: &mut TrapFrame, n: u64, [a, b, c, d, e, f]: [u64; 6]) -> i64 {
    match n {
        0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 | 32 | 33 | 40 | 72 | 73 | 74 | 75 | 76 | 77 | 78
        | 79 | 80 | 81 | 82 | 83 | 84 | 85 | 86 | 87 | 88 | 89 | 90 | 91 | 92 | 93 | 94 | 95 | 132 | 133 | 137 | 138 | 161 | 162
        | 165 | 166 | 167 | 168 | 187 | 188 | 189 | 190 | 191 | 192 | 193 | 194 | 195 | 196 | 197 | 198 | 199 | 206..=210 | 213 | 217 | 221 | 232 | 233 | 235 | 257 | 258 | 259 | 260 | 262 | 263 | 264 | 265 | 266 | 267
        | 268 | 269 | 270 | 271 | 277 | 280 | 281 | 284 | 285 | 290 | 291 | 292 | 293 | 295 | 296 | 306 | 316 | 326 | 327 | 328 | 332 | 333 | 428..=433 | 439 | 441 | 442 => fs::dispatch(tf, n, a, b, c, d, e, f),
        9 | 10 | 11 | 12 | 25 | 26 | 27 | 28 | 149 | 150 | 151 | 152 => mem::dispatch(tf, n, a, b, c, d, e, f),
        41..=55 | 288 | 299 | 307 => net::dispatch(tf, n, a, b, c, d, e, f),
        253 | 254 | 255 | 282 | 283 | 286 | 287 | 289 | 294 | 300 | 301 | 319 => anon::dispatch(tf, n, a, b, c, d, e),
        29 | 30 | 31 | 64..=71 | 220 => ipc::dispatch(tf, n, a, b, c, d, e),
        240..=245 => mq::dispatch(tf, n, a, b, c, d, e),
        248..=250 => keys::dispatch(n, a, b, c, d, e),
        425 => uring::setup(a as u32, b),
        426 => uring::enter(tf, a, b as u32, c as u32, d as u32, e, f),
        427 => uring::register(a, b as u32, c, d as u32),
        _ => match misc::dispatch(tf, n, a, b, c, d, e, f) { Some(r) => r, None => match newer::dispatch(tf, n, a, b, c, d, e, f) { Some(r) => r, None => process::dispatch(tf, n, a, b, c, d, e, f) } },
    }
}

pub(super) fn dispatch_inner(tf: &mut TrapFrame) {
    let mut args = tf.args();
    let n = tf.nr();
    let mut fds = descriptors(n);
    while fds != 0 { let i = fds.trailing_zeros() as usize; args[i] = args[i] as i32 as i64 as u64; fds &= fds - 1; }
    proc::ns::translate_in(n, &mut args);
    let [a, b, c, d, e, f] = args;
    proc::call_event(n, a);
    crate::services::here();
    if crate::mm::pmm::starving() && must_wait(tf, n) { return; }
    if uring::any() { uring::work(); }
    let mut r: i64 = route(tf, n, args);
    // no memory for a page of the program's: not its fault. Once more, when
    // the largest program has given its memory back
    if crate::mm::paging::take_refused() && (r == EFAULT || n == 17 && r >= 0 && r < c as i64) && proc::with_current(|p| matches!(p.state, State::Running)) && proc::kill_largest() {
        proc::block_current(tf, proc::Block::Until(proc::soon(5)));
        return;
    }
    // a blocked syscall keeps its registers intact for the restart
    let blocked = proc::with_current(|p| {
        let b = proc::leaves(p);
        if !b && !matches!(p.state, State::Zombie(_)) {
            p.deadline = 0;
            p.rem = 0;
            p.by_clock = 0;
            p.waited = false;
            p.opening = None;
            if let Some(old) = p.sig.saved_mask {
                // the end of a wait with a mask of its own. If nothing was
                // ready but the mask lets a signal in, that ends it (also with
                // a timeout of 0), and its handler restores the old mask
                if r == 0 && p.sig.acts() { r = EINTR; } else { p.sig.mask = old; p.sig.saved_mask = None; }
            }
            crate::swift::waited(p);
        }
        b
    });
    if !blocked && n != 15 {
        r = proc::ns::translate_out(n, r);
        tf.set_ret(r as u64);
    }
    if TRACING.load(core::sync::atomic::Ordering::Relaxed) && !blocked { trace(n, [a, b, c, d], r); }
}

/// Not even the kernel has memory left for itself: the largest program ends,
/// and a call that may need more waits until its memory is back. Calls that
/// give memory back, or end something, go on.
fn must_wait(tf: &mut TrapFrame, n: u64) -> bool {
    // close, munmap, rt_sigreturn, exit, wait4, kill, tkill, exit_group, tgkill, waitid
    if matches!(n, 3 | 11 | 15 | 60 | 61 | 62 | 200 | 231 | 234 | 247) { return false; }
    crate::fs::diskroot::reclaim();
    if !crate::mm::pmm::starving() || !proc::kill_largest() { return false; }
    proc::block_current(tf, proc::Block::Until(proc::soon(10)));
    true
}

/// FreeTNU syscall tracer (`ktrace <command name>`): logs every syscall of
/// matching processes to the kernel log, with string arguments decoded.
pub static TRACING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub static TRACE_COMM: spin::Mutex<String> = spin::Mutex::new(String::new());

fn trace(n: u64, a: [u64; 4], r: i64) {
    let (name, pid) = proc::with_current(|p| (p.name.clone(), p.pid));
    let spec = TRACE_COMM.lock().clone();
    // "NAME" or "NAME:n,n,..." to trace only some syscall numbers
    let (want, nums) = match spec.split_once(':') { Some((w, l)) => (w, Some(l)), None => (spec.as_str(), None) };
    if want.is_empty() || !name.starts_with(want) { return; }
    if let Some(l) = nums { if !l.split(',').any(|x| x.parse::<u64>().ok() == Some(n)) { return; } }
    let path_arg = match n { 2 | 4 | 6 | 21 | 59 | 80 | 83 | 84 | 87 | 89 | 90 | 92 | 137 | 161 => Some(a[0]), 257 | 262 | 263 | 267 | 268 | 269 | 439 => Some(a[1]), _ => None };
    let s = path_arg.and_then(|p| if p > 0x1000 && p < 0x0000_8000_0000_0000 && crate::mm::paging::user_ok(crate::arch::cpu::read_cr3() & 0x000f_ffff_ffff_f000, p, false) { ustr(p).ok() } else { None });
    match s {
        Some(s) => crate::klog!("[trace {}:{}] {}({:#x}, \"{}\", {:#x}) = {}", name, pid, n, a[0], s, a[2], r),
        None => crate::klog!("[trace {}:{}] {}({:#x}, {:#x}, {:#x}, {:#x}) = {}", name, pid, n, a[0], a[1], a[2], a[3], r),
    }
}
