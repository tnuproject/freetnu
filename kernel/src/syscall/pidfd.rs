//! pidfd: a descriptor that stands for a process, whatever becomes of its
//! number, and that is readable once the process has ended.
use super::*;
use crate::fs::devfile::{self, DevFile};
use crate::fs::file::{FileKind, O_CLOEXEC, O_NONBLOCK, POLLIN};
use crate::proc::{cred, signal};
use alloc::sync::Arc;
use core::sync::atomic::{AtomicBool, Ordering};

pub struct PidFile { pid: u32, dead: AtomicBool }

impl DevFile for PidFile {
    fn label(&self) -> String { String::from("anon_inode:[pidfd]") }
    fn poll(&self) -> u16 { if self.dead.load(Ordering::Relaxed) { POLLIN } else { 0 } }
    fn stamp(&self) -> Option<u64> { Some(crate::proc::thing::ALL) }
    fn pidfd(&self) -> Option<&PidFile> { Some(self) }
}

impl PidFile {
    /// The process ended (called with the process table locked).
    pub fn ended(&self) { self.dead.store(true, Ordering::Relaxed); proc::event(); }
}

/// A new descriptor for process `pid`.
pub fn open(pid: u32, nonblock: bool) -> i64 {
    let f = {
        let mut procs = proc::PROCS.lock();
        let Some(p) = procs.get_mut(&pid) else { return ESRCH };
        if !p.is_leader() { return EINVAL; }
        let dead = matches!(p.state, State::Zombie(_));
        p.pidfd.get_or_insert_with(|| Arc::new(PidFile { pid, dead: AtomicBool::new(dead) })).clone()
    };
    devfile::install(f, O_CLOEXEC | 2 | if nonblock { O_NONBLOCK } else { 0 })
}

pub fn sys_open(pid: u32, flags: u32) -> i64 { if flags & !O_NONBLOCK != 0 || pid as i32 <= 0 { EINVAL } else { open(pid, flags != 0) } }

/// The process behind an open file, and whether it is non-blocking.
pub fn of(f: &FileRef) -> Result<(u32, bool), i64> {
    let g = f.lock();
    let FileKind::Dev(d) = &g.kind else { return Err(EBADF) };
    d.pidfd().map(|p| (p.pid, g.flags & O_NONBLOCK != 0)).ok_or(EBADF)
}

/// The number, if it still is that process (it may have been waited for).
pub(super) fn alive(fd: u64) -> Result<u32, i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    // (a directory /proc/PID does as well)
    if let FileKind::Node(n) = &g.kind { 
        let n = n.clone();
        drop(g);
        let p = crate::fs::procfs::pid_of(&n).ok_or(EBADF)?;
        // (and still that of the same process, not of one that got its number)
        let now = crate::fs::vfs::lookup(&alloc::format!("/proc/{}", p), true).is_ok_and(|m| Arc::ptr_eq(&m, &n));
        return if now && proc::exists(p) { Ok(p) } else { Err(ESRCH) };
    }
    let FileKind::Dev(d) = &g.kind else { return Err(EBADF) };
    let p = d.pidfd().ok_or(EBADF)?;
    let same = proc::PROCS.lock().get(&p.pid).is_some_and(|q| q.pidfd.as_ref().is_some_and(|x| core::ptr::eq(&**x, p)));
    if same { Ok(p.pid) } else { Err(ESRCH) }
}

pub fn sys_send_signal(fd: u64, sig: u32, info: u64, flags: u32) -> i64 {
    // PIDFD_SIGNAL_THREAD, THREAD_GROUP, PROCESS_GROUP: one of them, or none
    if !matches!(flags, 0 | 1 | 2 | 4) || sig > 64 { return EINVAL; }
    let pid = match alive(fd) { Ok(p) => p, Err(e) => return e };
    let (me, uid) = proc::with_current(|p| (p.tgid, p.ruid));
    let mut i = signal::Info::from(sig, signal::SI_USER, me, uid, 0);
    if info != 0 {
        let b: [u8; 128] = match get(info) { Ok(b) => b, Err(e) => return e };
        i.code = i32::from_le_bytes([b[8], b[9], b[10], b[11]]);
        if u32::from_le_bytes([b[0], b[1], b[2], b[3]]) != sig { return EINVAL; }
        if (i.code >= 0 || i.code == signal::SI_TKILL) && pid != me { return EPERM; }
        for (k, v) in i.f.iter_mut().enumerate() { *v = u64::from_le_bytes(b[16 + 8 * k..24 + 8 * k].try_into().unwrap()); }
    }
    let mut procs = proc::PROCS.lock();
    match (procs.get(&proc::current_pid()), procs.get(&pid)) { (Some(m), Some(t)) if cred::may_signal(m, t, sig) => {} (_, None) => return ESRCH, _ => return EPERM }
    if flags == 4 {
        let all: Vec<u32> = { let g = procs.get(&pid).map_or(0, |p| p.pgid); procs.values().filter(|q| q.pgid == g && q.is_leader() && q.pid != 0).map(|q| q.pid).collect() };
        for t in all { if sig != 0 && !proc::ns::shielded(&procs, t, sig) && procs.get(&proc::current_pid()).zip(procs.get(&t)).is_some_and(|(m, t)| cred::may_signal(m, t, sig)) { signal::send_group(&mut procs, t, i); } }
        return 0;
    }
    if sig != 0 && !signal::room(&procs, pid, &i) { return EAGAIN; }
    if sig != 0 && !proc::ns::shielded(&procs, pid, sig) { if flags == 1 { signal::send_info(&mut procs, pid, i); } else { let t = procs.get(&pid).map_or(pid, |p| p.tgid); signal::send_group(&mut procs, t, i); } }
    0
}

/// May the current process look into `pid` (ptrace's rule)?
pub fn may_look(pid: u32) -> Result<(), i64> {
    let procs = proc::PROCS.lock();
    let (Some(me), Some(t)) = (procs.get(&proc::current_pid()), procs.get(&pid)) else { return Err(ESRCH) };
    if cred::may_look(me, t) { Ok(()) } else { Err(EPERM) }
}

pub fn sys_getfd(fd: u64, target: u64, flags: u32) -> i64 {
    if flags != 0 { return EINVAL; }
    let pid = match alive(fd) { Ok(p) => p, Err(e) => return e };
    if let Err(e) = may_look(pid) { return e; }
    let Some(files) = proc::PROCS.lock().get(&pid).map(|p| p.files.clone()) else { return ESRCH };
    let f = files.lock().fds.get(target as usize).and_then(|f| f.clone());
    match f { Some(f) => alloc_fd(f, true), None => EBADF }
}
