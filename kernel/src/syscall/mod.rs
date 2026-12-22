//! System call layer. Numbers and structure layouts follow the Linux x86_64
//! ABI so that unmodified musl/glibc binaries (Alpine packages, tuxjail)
//! run; FreeTNU-specific calls live at 500+.
mod fs;
mod mem;
mod net;
mod process;
pub mod anon;
pub mod compat;
pub mod ipc;

use crate::arch::idt::TrapFrame;
use crate::fs::file::{FileRef, Io};
use crate::fs::vfs;
use crate::proc::{self, State};
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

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
    if ptr == 0 || ptr.checked_add(len as u64).map_or(true, |e| e > 0x0000_8000_0000_0000) { return Err(EFAULT); }
    let pml4 = crate::arch::cpu::read_cr3() & 0x000f_ffff_ffff_f000;
    let mut p = ptr & !0xfff;
    let mut space = None;
    while p < ptr + len as u64 {
        if !crate::mm::paging::user_ok(pml4, p, write) {
            if space.is_none() { space = cur_space(); }
            let ok = space.as_ref().map(|s| s.fault(p.max(ptr), write)).unwrap_or(false);
            if !ok || !crate::mm::paging::user_ok(pml4, p, write) { return Err(EFAULT); }
        }
        p += 0x1000;
    }
    Ok(())
}

pub fn uslice<'a>(ptr: u64, len: usize) -> Result<&'a [u8], i64> {
    check(ptr, len, false)?;
    if len == 0 { return Ok(&[]); }
    Ok(unsafe { core::slice::from_raw_parts(ptr as *const u8, len) })
}

pub fn uslice_mut<'a>(ptr: u64, len: usize) -> Result<&'a mut [u8], i64> {
    check(ptr, len, true)?;
    if len == 0 { return Ok(&mut []); }
    Ok(unsafe { core::slice::from_raw_parts_mut(ptr as *mut u8, len) })
}

pub fn ustr(ptr: u64) -> Result<String, i64> {
    let mut v = Vec::new();
    let mut p = ptr;
    loop {
        if p & 0xfff == 0 || v.is_empty() { check(p, 1, false)?; }
        let b = unsafe { *(p as *const u8) };
        if b == 0 { break; }
        v.push(b);
        if v.len() > 4096 { return Err(ENAMETOOLONG); }
        p += 1;
    }
    Ok(String::from_utf8(v).unwrap_or_else(|e| String::from_utf8_lossy(e.as_bytes()).into_owned()))
}

pub fn ustr_array(ptr: u64) -> Result<Vec<String>, i64> {
    let mut out = Vec::new();
    if ptr == 0 { return Ok(out); }
    let mut p = ptr;
    loop {
        let s: u64 = get(p)?;
        if s == 0 { break; }
        out.push(ustr(s)?);
        if out.len() > 8192 { return Err(E2BIG); }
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

pub fn put_bytes(ptr: u64, b: &[u8]) -> Result<(), i64> { uslice_mut(ptr, b.len())?.copy_from_slice(b); Ok(()) }

// ------------------------------------------------------------ common helpers

pub fn creds() -> (u32, u32) { proc::with_current(|p| (p.uid, p.gid)) }
pub fn is_root() -> bool { creds().0 == 0 }

/// Virtual (inside chroot) absolute path → real VFS path.
pub fn real(virt: &str) -> String { vfs::chroot_path(virt) }

fn cwd() -> String { proc::with_current(|p| p.cwd.clone()) }

/// Resolve a user path relative to `dirfd`; returns (virtual, real).
pub fn resolve_at(dirfd: i64, path: &str) -> Result<(String, String), i64> {
    let base = if path.starts_with('/') || dirfd == AT_FDCWD { cwd() } else {
        let f = get_fd(dirfd as u64)?;
        let p = f.lock().path.clone();
        if p.is_empty() { return Err(ENOTDIR); }
        // stored paths are real; convert back to the caller's view
        match crate::fs::file::ns_path(&f) { Some(v) => v, None => vfs::unchroot_path(&p, &proc::with_current(|p| p.root.clone())) }
    };
    let v = vfs::normalize(&base, path);
    let r = real(&v);
    Ok((v, r))
}

pub fn upath_at(dirfd: i64, ptr: u64) -> Result<(String, String), i64> {
    let s = ustr(ptr)?;
    if s.is_empty() { return Err(ENOENT); }
    resolve_at(dirfd, &s)
}

pub fn get_fd(fd: u64) -> Result<FileRef, i64> {
    let files = proc::with_current(|p| p.files.clone());
    let g = files.lock();
    g.fds.get(fd as usize).and_then(|f| f.clone()).ok_or(EBADF)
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
    drop(old);
    0
}

pub fn io_result(tf: &mut TrapFrame, io: Io) -> i64 {
    match io {
        Io::Done(n) => n,
        Io::Block(b) => { proc::block_current(tf, b); 0 }
    }
}

/// Deadline handling for restartable timed waits. `ms` < 0: no timeout.
/// Returns Err(()) when the wait has expired.
pub fn wait_deadline(ms: i64) -> Result<u64, ()> {
    let now = crate::arch::pit::uptime_ms();
    proc::with_current(|p| {
        if p.deadline != 0 {
            if now >= p.deadline { p.deadline = 0; return Err(()); }
            return Ok(p.deadline);
        }
        if ms < 0 { return Ok(0); }
        if ms == 0 { return Err(()); }
        p.deadline = now + ms as u64;
        Ok(p.deadline)
    })
}

pub fn timespec_ms(ptr: u64) -> Result<i64, i64> {
    if ptr == 0 { return Ok(-1); }
    let t: [i64; 2] = get(ptr)?;
    if t[0] < 0 || t[1] < 0 || t[1] >= 1_000_000_000 { return Err(EINVAL); }
    Ok(t[0].saturating_mul(1000).saturating_add((t[1] + 999_999) / 1_000_000))
}

// ------------------------------------------------------------ dispatcher

pub fn dispatch(tf: &mut TrapFrame) {
    // system calls read and write user buffers directly: allow it (SMAP)
    // for the call; the trap entry clears AC again for anything else
    crate::hardening::stac();
    dispatch_inner(tf);
    crate::hardening::clac();
}

/// The signal mask argument of ppoll, pselect6 and epoll_pwait: it holds while
/// the call waits, as in rt_sigsuspend. sshd takes SIGTERM only this way.
fn wait_mask(n: u64, d: u64, e: u64, f: u64) -> Result<Option<u64>, i64> {
    let ptr = match n {
        271 => d,
        281 | 441 => e,
        270 if f != 0 => get::<[u64; 2]>(f)?[0],
        _ => 0,
    };
    if ptr == 0 { Ok(None) } else { get(ptr).map(Some) }
}

pub(super) fn dispatch_inner(tf: &mut TrapFrame) {
    let (n, a, b, c, d, e, f) = (tf.rax, tf.rdi, tf.rsi, tf.rdx, tf.r10, tf.r8, tf.r9);
    crate::pty::deliver_pending();
    crate::drivers::acpi::poll_power_button();
    crate::drivers::laptop::poll();
    crate::drivers::xhci::service();
    crate::drivers::xhci::service_usbfs();
    crate::drivers::firmware::service();
    // 32-bit programs come with other structures: their masks are not applied
    let masked = matches!(n, 270 | 271 | 281 | 441) && !proc::with_current(|p| p.c32.on);
    if masked {
        match wait_mask(n, d, e, f) {
            Ok(Some(m)) => proc::with_current(|p| {
                if p.sig.saved_mask.is_none() { p.sig.saved_mask = Some(p.sig.mask); }
                p.sig.mask = m & !((1 << 8) | (1 << 18));
            }),
            Ok(None) => {}
            Err(e) => { tf.rax = e as u64; return; }
        }
    }
    let r: i64 = match n {
        0 | 1 | 2 | 3 | 4 | 5 | 6 | 7 | 8 | 16 | 17 | 18 | 19 | 20 | 21 | 22 | 23 | 32 | 33 | 40 | 72 | 73 | 74 | 75 | 76 | 77 | 78
        | 79 | 80 | 81 | 82 | 83 | 84 | 85 | 86 | 87 | 88 | 89 | 90 | 91 | 92 | 93 | 94 | 95 | 132 | 133 | 137 | 138 | 161 | 162
        | 165 | 166 | 187 | 188 | 189 | 190 | 191 | 192 | 193 | 194 | 195 | 196 | 197 | 198 | 199 | 213 | 217 | 221 | 232 | 233 | 235 | 257 | 258 | 259 | 260 | 262 | 263 | 264 | 265 | 266 | 267
        | 268 | 269 | 270 | 271 | 277 | 280 | 281 | 284 | 285 | 290 | 291 | 292 | 293 | 295 | 296 | 306 | 316 | 326 | 327 | 328 | 439 | 441 => fs::dispatch(tf, n, a, b, c, d, e, f),
        9 | 10 | 11 | 12 | 25 | 26 | 27 | 28 | 149 | 150 | 151 | 152 => mem::dispatch(tf, n, a, b, c, d, e, f),
        41..=55 | 288 | 299 | 307 => net::dispatch(tf, n, a, b, c, d, e, f),
        253 | 254 | 255 | 282 | 283 | 286 | 287 | 289 | 294 | 319 => anon::dispatch(tf, n, a, b, c, d),
        29 | 30 | 31 | 64 | 65 | 66 | 67 | 220 => ipc::dispatch(tf, n, a, b, c, d),
        _ => process::dispatch(tf, n, a, b, c, d, e, f),
    };
    // a blocked syscall keeps its registers intact for the restart
    let blocked = proc::with_current(|p| {
        let b = matches!(p.state, State::Blocked(_));
        if !b && !matches!(p.state, State::Zombie(_)) { p.deadline = 0; }
        if !b && masked { if let Some(m) = p.sig.saved_mask.take() { p.sig.mask = m; } }
        b
    });
    if !blocked && n != 15 {
        tf.rax = r as u64;
    }
    if TRACING.load(core::sync::atomic::Ordering::Relaxed) && !blocked { trace(n, [a, b, c, d], r); }
}

/// FreeTNU syscall tracer (`ktrace <command name>`): logs every syscall of
/// matching processes to the kernel log, with string arguments decoded.
pub static TRACING: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub static TRACE_COMM: spin::Mutex<String> = spin::Mutex::new(String::new());

fn trace(n: u64, a: [u64; 4], r: i64) {
    let name = proc::with_current(|p| p.name.clone());
    let spec = TRACE_COMM.lock().clone();
    // "NAME" or "NAME:n,n,..." to trace only some syscall numbers
    let (want, nums) = match spec.split_once(':') { Some((w, l)) => (w, Some(l)), None => (spec.as_str(), None) };
    if want.is_empty() || !name.starts_with(want) { return; }
    if let Some(l) = nums { if !l.split(',').any(|x| x.parse::<u64>().ok() == Some(n)) { return; } }
    let path_arg = match n { 2 | 4 | 6 | 21 | 59 | 80 | 83 | 84 | 87 | 89 | 90 | 92 | 137 | 161 => Some(a[0]), 257 | 262 | 263 | 267 | 268 | 269 | 439 => Some(a[1]), _ => None };
    let s = path_arg.and_then(|p| if p > 0x1000 && p < 0x0000_8000_0000_0000 && crate::mm::paging::user_ok(crate::arch::cpu::read_cr3() & 0x000f_ffff_ffff_f000, p, false) { ustr(p).ok() } else { None });
    match s {
        Some(s) => crate::klog!("[trace {}] {}({:#x}, \"{}\", {:#x}) = {}", name, n, a[0], s, a[2], r),
        None => crate::klog!("[trace {}] {}({:#x}, {:#x}, {:#x}, {:#x}) = {}", name, n, a[0], a[1], a[2], a[3], r),
    }
}
