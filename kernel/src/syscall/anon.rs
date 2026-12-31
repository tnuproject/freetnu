//! memfd_create, timerfd_*, signalfd, inotify_*.
use super::*;
use crate::fs::anonfd::{SigFd, TimerFd};
use crate::fs::notify;
use crate::fs::file::{self, FileKind, O_CLOEXEC, O_NONBLOCK};
use crate::fs::vfs::{self, Kind, Node};
use alloc::sync::Arc;


pub fn dispatch(_tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64) -> i64 {
    match n {
        319 => memfd_create(a, b as u32),
        283 => timerfd_create(a as u32, b as u32),
        286 => timerfd_settime(a, b as u32, c, d),
        287 => timerfd_gettime(a, b),
        282 => signalfd(a as i32 as i64, b, c as usize, 0),
        289 => signalfd(a as i32 as i64, b, c as usize, d as u32),
        253 => inotify_init(0),
        294 => inotify_init(a as u32),
        254 => inotify_add_watch(a, b, c as u32),
        255 => inotify_rm_watch(a, b as i32),
        300 => fanotify_init(a as u32, b as u32),
        301 => fanotify_mark(a, b as u32, c, d as i32 as i64, e),
        _ => ENOSYS,
    }
}

fn memfd_create(name: u64, flags: u32) -> i64 {
    let name = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if name.len() > 249 { return EINVAL; }
    // CLOEXEC, ALLOW_SEALING, NOEXEC_SEAL, EXEC (not both); HUGETLB is not
    // there. Programs find out what is by asking for flags that do not exist
    if flags & !0x1b != 0 || flags & 0x18 == 0x18 { return EINVAL; }
    let (uid, gid) = creds();
    let obj = crate::mm::shm::ShmObj::new(0);
    let (seals, mode) = match flags { f if f & 8 != 0 => (crate::mm::shm::SEAL_EXEC, 0o666), f if f & 2 != 0 => (0, 0o777), _ => (crate::mm::shm::SEAL_SEAL, 0o777) };
    obj.seals.store(seals, core::sync::atomic::Ordering::Relaxed);
    let node = Node::new(Kind::Shm(Arc::new(obj)), mode, uid, gid);
    node.inner.lock().nlink = 0;
    let f = file::open_node(node, alloc::format!("/memfd:{} (deleted)", name), file::O_RDWR);
    alloc_fd(f, flags & 1 != 0) // MFD_CLOEXEC
}

// ------------------------------------------------------------ timerfd

fn get_timerfd(fd: u64) -> Result<Arc<spin::Mutex<TimerFd>>, i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    match &g.kind { FileKind::TimerFd(t) => Ok(t.clone()), _ => Err(EINVAL) }
}

fn timerfd_create(clock: u32, flags: u32) -> i64 {
    // CLOCK_REALTIME 0, MONOTONIC 1, BOOTTIME 7, REALTIME_ALARM 8, BOOTTIME_ALARM 9
    if !matches!(clock, 0 | 1 | 7 | 8 | 9) || flags & !(O_NONBLOCK | O_CLOEXEC) != 0 { return EINVAL; }
    let t = TimerFd::new(match clock { 0 | 8 => 1, 7 | 9 => 2, _ => 0 });
    let f = file::new_file(FileKind::TimerFd(t), file::O_RDWR | (flags & O_NONBLOCK), "anon_inode:[timerfd]");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn ts_ns(t: [i64; 2]) -> Result<u64, i64> {
    if t[0] < 0 || t[1] < 0 || t[1] >= 1_000_000_000 { return Err(EINVAL); }
    // (years are as good as for ever, and can be added)
    Ok((t[0] as u64).saturating_mul(1_000_000_000).saturating_add(t[1] as u64).min(u64::MAX / 4))
}
fn ns_ts(ns: u64) -> [i64; 2] { [(ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64] }

fn timerfd_settime(fd: u64, flags: u32, new: u64, old: u64) -> i64 {
    // TFD_TIMER_ABSTIME, TFD_TIMER_CANCEL_ON_SET
    if flags & !3 != 0 { return EINVAL; }
    let t = match get_timerfd(fd) { Ok(t) => t, Err(e) => return e };
    let v: [i64; 4] = match get(new) { Ok(v) => v, Err(e) => return e };
    let interval = match ts_ns([v[0], v[1]]) { Ok(x) => x, Err(e) => return e };
    let value = match ts_ns([v[2], v[3]]) { Ok(x) => x, Err(e) => return e };
    if old != 0 {
        let (rem, iv) = t.lock().get();
        let o = ns_ts(iv); let r = ns_ts(rem);
        if let Err(e) = put(old, [o[0], o[1], r[0], r[1]]) { return e; }
    }
    let mut g = t.lock();
    g.interval = interval;
    let now = crate::arch::pit::uptime_ns();
    g.abs = flags & 1 != 0;
    g.cancel = flags == 3 && g.clock == 1;
    g.cancelled = false;
    g.next = if value == 0 { 0 } else if g.abs {
        // the value is on the timer's clock
        let clock_now = match g.clock { 1 => crate::time::now_ns(), 2 => (now + crate::time::slept_us() * 1000).saturating_add_signed(proc::ns::time_off(true)), _ => now.saturating_add_signed(proc::ns::time_off(false)) };
        // (a time that is over: how often it has run out since counts)
        if value >= clock_now { now + (value - clock_now) } else { now.saturating_sub(clock_now - value).max(1) }
    } else { now + value };
    0
}

fn timerfd_gettime(fd: u64, out: u64) -> i64 {
    let t = match get_timerfd(fd) { Ok(t) => t, Err(e) => return e };
    let (rem, iv) = t.lock().get();
    let o = ns_ts(iv); let r = ns_ts(rem);
    match put(out, [o[0], o[1], r[0], r[1]]) { Ok(()) => 0, Err(e) => e }
}

// ------------------------------------------------------------ signalfd

fn signalfd(fd: i64, mask_ptr: u64, size: usize, flags: u32) -> i64 {
    if size != 8 || flags & !(O_NONBLOCK | O_CLOEXEC) != 0 { return EINVAL; }
    let mask: u64 = match get(mask_ptr) { Ok(m) => m, Err(e) => return e };
    let mask = mask & !((1 << 8) | (1 << 18)); // SIGKILL, SIGSTOP cannot be caught
    if fd != -1 {
        let f = match get_fd(fd as u64) { Ok(f) => f, Err(e) => return e };
        let g = f.lock();
        return match &g.kind { FileKind::SignalFd(s) => { s.lock().mask = mask; fd } _ => EINVAL };
    }
    let tgid = proc::with_current(|p| p.tgid);
    let s = Arc::new(spin::Mutex::new(SigFd { tgid, mask, pending: 0 }));
    crate::fs::anonfd::register_sigfd(&s);
    let f = file::new_file(FileKind::SignalFd(s), file::O_RDONLY | (flags & O_NONBLOCK), "anon_inode:[signalfd]");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

// ------------------------------------------------------------ inotify

fn get_inotify(fd: u64) -> Result<notify::GroupRef, i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    match &g.kind { FileKind::Inotify(i) => Ok(i.clone()), _ => Err(EINVAL) }
}

fn inotify_init(flags: u32) -> i64 {
    if flags & !(O_NONBLOCK | O_CLOEXEC) != 0 { return EINVAL; }
    let i = match notify::new_inotify() { Ok(i) => i, Err(e) => return e };
    let f = file::new_file(FileKind::Inotify(i), file::O_RDONLY | (flags & O_NONBLOCK), "anon_inode:inotify");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn inotify_add_watch(fd: u64, path: u64, mask: u32) -> i64 {
    // (at least one event, and not both ways to treat a watch there is)
    if mask & 0xfff == 0 && mask & 0xf700_e000 == 0 || mask & (notify::MASK_ADD | notify::MASK_CREATE) == notify::MASK_ADD | notify::MASK_CREATE { return EINVAL; }
    let i = match get_inotify(fd) { Ok(i) => i, Err(e) => return e };
    let at = match upath_at(AT_FDCWD, path, mask & 0x0200_0000 == 0) { Ok(x) => x, Err(e) => return e }; // IN_DONT_FOLLOW
    let node = match at.node() { Ok(n) => n, Err(e) => return e };
    if mask & 0x0100_0000 != 0 && !node.is_dir() { return ENOTDIR; } // IN_ONLYDIR
    let (uid, gid) = creds();
    if !vfs::access(&node, uid, gid, 4) { return EACCES; }
    notify::watch(&i, &node, mask)
}

fn inotify_rm_watch(fd: u64, wd: i32) -> i64 { match get_inotify(fd) { Ok(i) => notify::unwatch(&i, wd), Err(e) => e } }

// ------------------------------------------------------------ fanotify

pub fn fanotify_init(flags: u32, open: u32) -> i64 {
    use notify::*;
    // CLOEXEC, NONBLOCK, the classes, no limits, audit, what is reported
    if flags & !0x3fff != 0 { return EINVAL; }
    let root = proc::cred::capable(proc::cred::CAP_SYS_ADMIN);
    // an ordinary user is told of its own files, by handles
    if !root && (flags & (CONTENT | PRE_CONTENT | UNLIMITED_QUEUE | UNLIMITED_MARKS | REPORT_TID | REPORT_PIDFD | REPORT_FD_ERROR | 0x40) != 0 || flags & FID == 0) { return EPERM; }
    if flags & REPORT_PIDFD != 0 && flags & REPORT_TID != 0 { return EINVAL; }
    // O_ACCMODE, APPEND, NONBLOCK, DSYNC, SYNC, LARGEFILE, NOATIME, CLOEXEC
    if open & !0o7106003 & !0o4010000 & !0o100000 != 0 || open & 3 == 3 { return EINVAL; }
    let class = flags & (CONTENT | PRE_CONTENT);
    if class == CONTENT | PRE_CONTENT || flags & FID != 0 && class != 0 { return EINVAL; }
    if flags & REPORT_NAME != 0 && flags & REPORT_DIR == 0 || flags & REPORT_TARGET != 0 && flags & (REPORT_NAME | REPORT_FID) != REPORT_NAME | REPORT_FID { return EINVAL; }
    let g = match new_fan(flags | if root { 0 } else { UNPRIVILEGED }, open) { Ok(g) => g, Err(e) => return e };
    let f = file::new_file(FileKind::Dev(Arc::new(g)), file::O_RDWR | if flags & 2 != 0 { O_NONBLOCK } else { 0 }, "anon_inode:[fanotify]");
    alloc_fd(f, flags & 1 != 0)
}

pub fn fanotify_mark(fd: u64, flags: u32, mask: u64, dirfd: i64, path: u64) -> i64 {
    use notify::*;
    const ADD: u32 = 1; const REMOVE: u32 = 2; const DONT_FOLLOW: u32 = 4; const ONLYDIR: u32 = 8; const MOUNT: u32 = 0x10; const IGNORED: u32 = 0x20; const FLUSH: u32 = 0x80; const FILESYSTEM: u32 = 0x100;
    const ERROR: u32 = 0x8000; const DIRENT: u32 = CREATE | DELETE | MOVED_FROM | MOVED_TO | RENAME;
    if mask >> 32 != 0 || flags & !0x7ff != 0 { return EINVAL; }
    let mut mask = mask as u32;
    let sort = flags & (MOUNT | FILESYSTEM);
    if sort == MOUNT | FILESYSTEM { return EINVAL; }
    match flags & (ADD | REMOVE | FLUSH) { ADD | REMOVE => if mask == 0 { return EINVAL; }, FLUSH => if flags & !(MOUNT | FILESYSTEM | FLUSH) != 0 { return EINVAL; }, _ => return EINVAL }
    if mask & !(0x1fff & !0x1000 | OPEN_EXEC | ERROR | PERM | ON_CHILD | RENAME | ISDIR) != 0 { return EINVAL; }
    let ignore = flags & (IGNORED | IGNORE_FLAGS);
    if ignore == IGNORED | IGNORE_FLAGS { return EINVAL; }
    if ignore == IGNORED { mask &= !(ISDIR | ON_CHILD); }
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let g = { let l = f.lock(); let FileKind::Dev(d) = &l.kind else { return EINVAL }; match d.any().and_then(|a| a.downcast_ref::<Fan>()) { Some(x) => x.0.clone(), None => return EINVAL } };
    let has = g.lock().fan_flags();
    if has & UNPRIVILEGED != 0 && (mask & PERM != 0 || sort != 0) { return EPERM; }
    if mask & PERM != 0 && has & (CONTENT | PRE_CONTENT) == 0 { return EINVAL; }
    if mask & ERROR != 0 && sort != FILESYSTEM || flags & EVICTABLE != 0 && sort != 0 { return EINVAL; }
    // what happens in directories has no file to open: only with handles, and not of a mount
    if mask & (DIRENT | ATTRIB | DELETE_SELF | MOVE_SELF | ERROR) != 0 && (has & FID == 0 || sort == MOUNT) || mask & RENAME != 0 && has & REPORT_NAME == 0 { return EINVAL; }
    if flags & FLUSH != 0 { mark_flush(&g, match sort { MOUNT => On::Mnt(0), FILESYSTEM => On::Fs(0), _ => On::Node(0) }); return 0; }
    let (node, mnt) = if path == 0 {
        if dirfd == AT_FDCWD { let at = match super::path::resolve_at(AT_FDCWD, ".", true) { Ok(a) => a, Err(e) => return e }; (at.node(), at.mnt().cloned()) }
        else { let f = match super::get_fd_path(dirfd as u64) { Ok(f) => f, Err(e) => return e }; let n = file::node_of(&f); let m = f.lock().mount().cloned(); (n.ok_or(EINVAL), m) }
    } else {
        let at = match upath_at(dirfd, path, flags & DONT_FOLLOW == 0) { Ok(a) => a, Err(e) => return e };
        (at.node(), at.mnt().cloned())
    };
    let node = match node { Ok(n) => n, Err(e) => return e };
    if flags & ONLYDIR != 0 && !node.is_dir() { return ENOTDIR; }
    let (uid, gid) = creds();
    if !vfs::access(&node, uid, gid, 4) { return EACCES; }
    let dir = node.is_dir();
    // (nothing in /proc waits for permission)
    if mask & PERM != 0 && mnt.as_ref().is_some_and(|m| m.is_proc()) { return EINVAL; }
    if (has & REPORT_TARGET != 0 || mask & RENAME != 0 || ignore == IGNORE_FLAGS) && mask & (DIRENT | ON_CHILD | ISDIR) != 0 && sort == 0 && !dir { return ENOTDIR; }
    if ignore == IGNORE_FLAGS && flags & SURVIVES == 0 && flags & ADD != 0 { if sort != 0 { return EINVAL; } if dir { return -21; } }
    let mnt = mnt.unwrap_or_else(|| crate::fs::mount::global_root().mnt);
    let mut keep = if ignore == IGNORED { ISDIR | ON_CHILD } else { 0 };
    if sort != 0 || !dir { mask &= !ON_CHILD; keep |= ON_CHILD; }
    let c = match sort {
        MOUNT => Change { on: On::Mnt(mnt.id), node: None, mnt: Some(&mnt), mask, ignore: ignore != 0, flags, keep },
        FILESYSTEM => Change { on: On::Fs(super::fs::dev_of(&node)), node: None, mnt: None, mask, ignore: ignore != 0, flags, keep },
        _ => Change { on: On::Node(node.ino), node: Some(&node), mnt: None, mask, ignore: ignore != 0, flags, keep },
    };
    if flags & ADD != 0 { mark_add(&g, c) } else { mark_remove(&g, c) }
}
