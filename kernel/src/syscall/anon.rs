//! memfd_create, timerfd_*, signalfd, inotify_*.
use super::*;
use crate::fs::anonfd::{Inotify, SigFd, TimerFd};
use crate::fs::file::{self, FileKind, O_CLOEXEC, O_NONBLOCK};
use crate::fs::vfs::{self, Kind, Node};
use alloc::collections::BTreeMap;
use alloc::sync::Arc;


pub fn dispatch(_tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64) -> i64 {
    match n {
        319 => memfd_create(a, b as u32),
        283 => timerfd_create(a as u32, b as u32),
        286 => timerfd_settime(a, b as u32, c, d),
        287 => timerfd_gettime(a, b),
        282 => signalfd(a as i64, b, c as usize, 0),
        289 => signalfd(a as i64, b, c as usize, d as u32),
        253 => inotify_init(0),
        294 => inotify_init(a as u32),
        254 => inotify_add_watch(a, b, c as u32),
        255 => inotify_rm_watch(a, b as i32),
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

/// A dma-buf for a DRM buffer: a shared-memory file on the same object (it
/// can be mmapped, passed to other processes and imported again).
pub fn dmabuf_fd(obj: Arc<crate::mm::shm::ShmObj>, cloexec: bool) -> i64 {
    let (uid, gid) = creds();
    let node = Node::new(Kind::Shm(obj), 0o666, uid, gid);
    node.inner.lock().nlink = 0;
    let f = file::open_node(node, alloc::string::String::from("/dmabuf:"), file::O_RDWR);
    alloc_fd(f, cloexec)
}

/// The shared-memory object behind a descriptor (dma-buf, memfd, /dev/shm).
pub fn shm_of_fd(fd: u64) -> Result<Arc<crate::mm::shm::ShmObj>, i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    match &g.kind {
        FileKind::Node(node) => match &node.inner.lock().kind { Kind::Shm(o) => Ok(o.clone()), _ => Err(EINVAL) },
        _ => Err(EINVAL),
    }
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
    let t = Arc::new(spin::Mutex::new(TimerFd { next_us: 0, interval_us: 0, realtime: matches!(clock, 0 | 8), boottime: matches!(clock, 7 | 9) }));
    let f = file::new_file(FileKind::TimerFd(t), file::O_RDWR | (flags & O_NONBLOCK), "anon_inode:[timerfd]");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn ts_us(t: [i64; 2]) -> Result<u64, i64> {
    if t[0] < 0 || t[1] < 0 || t[1] >= 1_000_000_000 { return Err(EINVAL); }
    Ok((t[0] as u64).saturating_mul(1_000_000).saturating_add(t[1] as u64 / 1000))
}
fn us_ts(us: u64) -> [i64; 2] { [(us / 1_000_000) as i64, ((us % 1_000_000) * 1000) as i64] }

fn timerfd_settime(fd: u64, flags: u32, new: u64, old: u64) -> i64 {
    let t = match get_timerfd(fd) { Ok(t) => t, Err(e) => return e };
    let v: [i64; 4] = match get(new) { Ok(v) => v, Err(e) => return e };
    let interval = match ts_us([v[0], v[1]]) { Ok(x) => x, Err(e) => return e };
    let value = match ts_us([v[2], v[3]]) { Ok(x) => x, Err(e) => return e };
    let mut g = t.lock();
    if old != 0 {
        let (rem, iv) = g.get();
        let o = us_ts(iv); let r = us_ts(rem);
        if let Err(e) = put(old, [o[0], o[1], r[0], r[1]]) { return e; }
    }
    g.interval_us = interval;
    let now = crate::arch::pit::uptime_us();
    g.next_us = if value == 0 { 0 } else if flags & 1 != 0 {
        // TFD_TIMER_ABSTIME: value is on the timer's clock
        let clock_now = if g.realtime { crate::time::now_us() } else if g.boottime { now + crate::time::slept_us() } else { now };
        now + value.saturating_sub(clock_now).max(1)
    } else { now + value.max(1) };
    0
}

fn timerfd_gettime(fd: u64, out: u64) -> i64 {
    let t = match get_timerfd(fd) { Ok(t) => t, Err(e) => return e };
    let (rem, iv) = t.lock().get();
    let o = us_ts(iv); let r = us_ts(rem);
    match put(out, [o[0], o[1], r[0], r[1]]) { Ok(()) => 0, Err(e) => e }
}

// ------------------------------------------------------------ signalfd

fn signalfd(fd: i64, mask_ptr: u64, size: usize, flags: u32) -> i64 {
    if size != 8 || flags & !(O_NONBLOCK | O_CLOEXEC) != 0 { return EINVAL; }
    let mask: u64 = match get(mask_ptr) { Ok(m) => m, Err(e) => return e };
    let mask = mask & !((1 << 8) | (1 << 18)); // SIGKILL, SIGSTOP cannot be caught
    if fd >= 0 {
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

fn get_inotify(fd: u64) -> Result<Arc<spin::Mutex<Inotify>>, i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    match &g.kind { FileKind::Inotify(i) => Ok(i.clone()), _ => Err(EINVAL) }
}

fn inotify_init(flags: u32) -> i64 {
    if flags & !(O_NONBLOCK | O_CLOEXEC) != 0 { return EINVAL; }
    let i = Arc::new(spin::Mutex::new(Inotify { watches: BTreeMap::new(), next_wd: 1, queue: Vec::new() }));
    crate::fs::anonfd::register_inotify(&i);
    let f = file::new_file(FileKind::Inotify(i), file::O_RDONLY | (flags & O_NONBLOCK), "anon_inode:inotify");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn inotify_add_watch(fd: u64, path: u64, mask: u32) -> i64 {
    let i = match get_inotify(fd) { Ok(i) => i, Err(e) => return e };
    let at = match upath_at(AT_FDCWD, path, mask & 0x0200_0000 == 0) { Ok(x) => x, Err(e) => return e }; // IN_DONT_FOLLOW
    let node = match at.node() { Ok(n) => n, Err(e) => return e };
    let (uid, gid) = creds();
    if !vfs::access(&node, uid, gid, 4) { return EACCES; }
    if mask & 0x0100_0000 != 0 && !node.is_dir() { return ENOTDIR; } // IN_ONLYDIR
    let mut g = i.lock();
    if let Some((&wd, w)) = g.watches.iter_mut().find(|(_, w)| w.0 == node.ino) {
        w.1 = if mask & 0x2000_0000 != 0 { w.1 | mask } else { mask }; // IN_MASK_ADD
        return wd as i64;
    }
    let wd = g.next_wd;
    g.next_wd += 1;
    g.watches.insert(wd, (node.ino, mask, at.path));
    wd as i64
}

fn inotify_rm_watch(fd: u64, wd: i32) -> i64 {
    let i = match get_inotify(fd) { Ok(i) => i, Err(e) => return e };
    let mut g = i.lock();
    if g.watches.remove(&wd).is_none() { return EINVAL; }
    // IN_IGNORED
    g.queue.extend_from_slice(&wd.to_le_bytes());
    g.queue.extend_from_slice(&0x8000u32.to_le_bytes());
    g.queue.extend_from_slice(&[0u8; 8]);
    0
}
