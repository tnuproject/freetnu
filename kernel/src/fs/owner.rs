//! Who is told by a signal about an open file: fcntl F_SETOWN, F_SETSIG,
//! O_ASYNC, F_NOTIFY (fs::notify finds what happened) and leases.
use super::file::{self, FileKind, FileRef, OpenFile, POLLERR, POLLHUP, POLLIN, POLLOUT};
use super::notify::{Asked, LEASED};
use super::vfs::{Kind, Node};
use crate::proc::{self, signal::Info};
use crate::sysctl::knobs;
use alloc::boxed::Box;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use spin::Mutex;

/// A thread (0), a process (1) or a group of them (2), and which signal it gets
/// (0: SIGIO, with nothing more to say).
#[derive(Clone, Copy, Default)]
pub struct Owner { kind: u32, who: u32, sig: u32, uid: u32, euid: u32 }

const EINVAL: i64 = -22; const ESRCH: i64 = -3; const EAGAIN: i64 = -11;
const SIGIO: u32 = 29;
// why (si_code), and what poll would say then
const POLL_IN: usize = 1; const POLL_OUT: usize = 2; const POLL_MSG: usize = 3; const POLL_HUP: usize = 6;
const BANDS: [u64; 7] = [0, 0x41, 0x304, 0x441, 8, 0x82, 0x18];

fn real(k: u32) -> Option<u32> { Some(proc::ns::real(k)).filter(|r| *r != proc::ns::NOBODY) }

fn exists(kind: u32, who: u32) -> bool {
    let g = proc::PROCS.lock();
    match kind { 2 => g.values().any(|p| p.pgid == who), 1 => g.values().any(|p| p.tgid == who), _ => g.contains_key(&who) }
}

fn set(f: &FileRef, kind: u32, who: u32) {
    let (uid, euid) = proc::with_current(|p| (p.ruid, p.uid));
    let mut g = f.lock();
    let sig = g.owner.as_ref().map_or(0, |o| o.sig);
    g.owner = Some(Box::new(Owner { kind, who, sig, uid, euid }));
}

/// F_SETOWN and the ioctls: a process, or minus a group.
pub fn set_owner(f: &FileRef, arg: i32) -> i64 {
    if arg == i32::MIN { return EINVAL; }
    let (kind, who) = if arg < 0 { (2, -arg) } else { (1, arg) };
    if who == 0 { set(f, 1, 0); return 0; }
    let Some(real) = real(who as u32) else { return ESRCH };
    if !exists(kind, real) { return ESRCH; }
    set(f, kind, real);
    0
}
pub fn get_owner(f: &FileRef) -> i64 {
    let o = f.lock().owner.as_deref().copied().unwrap_or_default();
    if o.who == 0 { return 0; }
    let n = proc::ns::show(o.who) as i64;
    if o.kind == 2 { -n } else { n }
}
/// F_SETOWN_EX: struct f_owner_ex { int type; pid_t pid; }
pub fn set_owner_ex(f: &FileRef, kind: i32, who: i32) -> i64 {
    if !(0..=2).contains(&kind) { return EINVAL; }
    if who == 0 { set(f, kind as u32, 0); return 0; }
    let Some(real) = (who > 0).then(|| real(who as u32)).flatten() else { return ESRCH };
    if !exists(kind as u32, real) { return ESRCH; }
    set(f, kind as u32, real);
    0
}
pub fn get_owner_ex(f: &FileRef) -> (i32, i32) {
    let o = f.lock().owner.as_deref().copied();
    match o { Some(o) => (o.kind as i32, if o.who == 0 { 0 } else { proc::ns::show(o.who) as i32 }), None => (1, 0) }
}
pub fn set_signal(f: &FileRef, sig: u64) -> i64 {
    if sig > 64 { return EINVAL; }
    let mut g = f.lock();
    let o = g.owner.get_or_insert_with(|| Box::new(Owner { kind: 1, ..Default::default() }));
    o.sig = sig as u32;
    0
}
pub fn get_signal(f: &FileRef) -> i64 { f.lock().owner.as_ref().map_or(0, |o| o.sig as i64) }

static LATER: Mutex<Vec<(Owner, i32, usize)>> = Mutex::new(Vec::new());

/// The signal, to whom it belongs.
fn send(o: Owner, fd: i32, why: usize) {
    if o.who == 0 { return; }
    let info = if o.sig == 0 { Info::new(SIGIO, crate::proc::signal::SI_KERNEL) } else {
        // (those with codes of their own: SI_SIGIO)
        let code = if o.sig != SIGIO && matches!(o.sig, 4 | 5 | 7 | 8 | 11 | 17 | 31) { -5 } else { why as i32 };
        let mut i = Info::new(o.sig, code);
        i.f = [BANDS[why], fd as u32 as u64, 0, 0];
        i
    };
    // (something may have happened where the table of tasks is in use)
    let Some(mut g) = crate::swift::patient(&proc::PROCS) else { LATER.lock().push((o, fd, why)); WATCHED.fetch_add(1, Relaxed); return };
    let may = |p: &proc::Process| o.euid == 0 || o.euid == p.ruid || o.euid == p.suid || o.uid == p.ruid || o.uid == p.suid;
    let to: Vec<u32> = g.values().filter(|p| may(p) && match o.kind { 0 => p.pid == o.who, 1 => p.tgid == o.who && p.is_leader(), _ => p.pgid == o.who && p.is_leader() }).map(|p| p.pid).collect();
    for pid in to { if o.kind == 0 { proc::signal::send_info(&mut g, pid, info.clone()); } else { proc::signal::send_group(&mut g, pid, info.clone()); } }
}

/// F_NOTIFY: the directory `f` changed.
pub fn directory_changed(f: &FileRef, fd: i32) {
    let o = f.lock().owner.as_deref().copied().unwrap_or_default();
    send(o, fd, POLL_MSG);
}
/// Whoever asks for a signal and has not said for whom means itself.
pub fn by_default(f: &FileRef) {
    if f.lock().owner.as_ref().is_some_and(|o| o.who != 0) { return; }
    let me = proc::with_current(|p| p.tgid);
    set(f, 1, me);
}

// ------------------------------------------------------------ O_ASYNC

struct Async { file: Weak<Mutex<OpenFile>>, fd: i32, seen: u16, edge: (u64, u64) }
static ASYNC: Mutex<Vec<Async>> = Mutex::new(Vec::new());
/// How many there are.
pub static WATCHED: AtomicU32 = AtomicU32::new(0);

/// F_SETFL, FIOASYNC. Files on a disk are always ready, and say nothing.
pub fn asynchronous(f: &FileRef, fd: i32, on: bool) {
    if matches!(&f.lock().kind, FileKind::Node(n) if matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_))) { return; }
    let new = on.then(|| Async { file: Arc::downgrade(f), fd, seen: file::poll(f), edge: file::edge(f) });
    let mut v = ASYNC.lock();
    v.retain(|a| a.file.strong_count() > 0 && !core::ptr::eq(a.file.as_ptr(), Arc::as_ptr(f)));
    v.extend(new);
    WATCHED.store(v.len() as u32, Relaxed);
}

/// Did anything become ready since the last look? (After system calls and at
/// the tick of the clock, when there are such files.)
pub fn look() {
    let Some(mut v) = ASYNC.try_lock() else { return };
    let mut all = core::mem::take(&mut *v);
    drop(v);
    let mut tell = core::mem::take(&mut *LATER.lock());
    all.retain_mut(|a| {
        let Some(f) = a.file.upgrade() else { return false };
        let (p, e) = (file::poll(&f), file::edge(&f));
        let new = p & !a.seen;
        let why = if new & POLLHUP != 0 { POLL_HUP } else if p & POLLIN != 0 && (new & POLLIN != 0 || e.0 != a.edge.0) { POLL_IN } else if new & POLLOUT != 0 { POLL_OUT } else if new & POLLERR != 0 { 4 } else { 0 };
        (a.seen, a.edge) = (p, e);
        if why != 0 { if let Some(o) = f.lock().owner.as_deref() { tell.push((*o, a.fd, why)); } }
        true
    });
    let mut v = ASYNC.lock();
    all.append(&mut v);
    *v = all;
    WATCHED.store(v.len() as u32, Relaxed);
    drop(v);
    for (o, fd, why) in tell { send(o, fd, why); }
}

// ------------------------------------------------------------ leases

/// F_RDLCK 0 (told before somebody writes) or F_WRLCK 1 (before anybody opens
/// it); `to`: what it has to become until when.
struct Lease { node: Arc<Node>, file: Weak<Mutex<OpenFile>>, fd: i32, kind: u32, to: Option<(u32, u64)>, wait: Vec<Arc<Asked>> }
static LEASES: Mutex<Vec<Lease>> = Mutex::new(Vec::new());

/// F_SETLEASE
pub fn lease(f: &FileRef, fd: i32, kind: u32) -> i64 {
    let (n, writes) = { let g = f.lock(); match &g.kind { FileKind::Node(n) => (n.clone(), g.flags & file::O_ACCMODE != file::O_RDONLY), _ => return EINVAL } };
    if !matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_)) || kind > 2 { return EINVAL; }
    if !proc::with_current(|p| p.uid == n.inner.lock().uid || p.capable(crate::proc::cred::CAP_LEASE)) { return -13; }
    let mine = |l: &Lease| core::ptr::eq(l.file.as_ptr(), Arc::as_ptr(f));
    if kind == 2 {
        let mut v = LEASES.lock();
        let Some(i) = v.iter().position(mine) else { return EAGAIN };
        end(v.remove(i), &v);
        return 0;
    }
    if knobs::LEASES.get() == 0 { return EINVAL; }
    let (w, all) = (n.open[0].load(Relaxed), n.open[1].load(Relaxed));
    if kind == 0 && w != 0 || kind == 1 && (w != writes as u32 || all != 1) { return EAGAIN; }
    by_default(f);
    let mut v = LEASES.lock();
    v.retain(|l| l.file.strong_count() > 0);
    // (while it is being broken only the asked change is one)
    if let Some(l) = v.iter_mut().find(|l| mine(l)) {
        if l.to.is_some_and(|t| kind != t.0 || t.0 == 2) { return EAGAIN; }
        l.kind = kind;
        if l.to.take().is_some() { for a in l.wait.drain(..) { a.answer(1); } }
        return 0;
    }
    if v.iter().any(|l| Arc::ptr_eq(&l.node, &n) && (l.kind == 1 || kind == 1 || l.to.is_some())) { return EAGAIN; }
    n.watch.fetch_or(LEASED, Relaxed);
    v.push(Lease { node: n, file: Arc::downgrade(f), fd, kind, to: None, wait: Vec::new() });
    0
}

/// F_GETLEASE
pub fn leased(f: &FileRef) -> i64 {
    LEASES.lock().iter().find(|l| core::ptr::eq(l.file.as_ptr(), Arc::as_ptr(f))).map_or(2, |l| l.to.map_or(l.kind, |t| t.0) as i64)
}

fn end(l: Lease, rest: &[Lease]) {
    if !rest.iter().any(|x| Arc::ptr_eq(&x.node, &l.node)) { l.node.watch.fetch_and(!LEASED, Relaxed); }
    for a in l.wait { a.answer(1); }
}

/// The file with a lease was closed.
pub fn closed() {
    let mut v = LEASES.lock();
    let mut i = 0;
    while i < v.len() { if v[i].file.strong_count() == 0 { let l = v.remove(i); end(l, &v); } else { i += 1; } }
}

/// Somebody opens the file, or cuts it: those with a lease on it are told, and
/// have some time to finish. Err(None): try again (O_NONBLOCK).
pub fn before(n: &Arc<Node>, write: bool, wait: bool) -> Result<(), Option<proc::Block>> {
    let now = crate::arch::pit::uptime_ns();
    let mut tell = Vec::new();
    let (mut block, mut late) = (None, false);
    {
        let mut v = LEASES.lock();
        let mut i = 0;
        while i < v.len() {
            let l = &mut v[i];
            if !Arc::ptr_eq(&l.node, n) || !write && l.kind != 1 || l.file.strong_count() == 0 { i += 1; continue; }
            let to = if write { 2 } else { 0 };
            match l.to {
                // (its time is over: it is taken away)
                Some((t, at)) if at <= now => {
                    if t == 2 { let l = v.remove(i); end(l, &v); } else { l.kind = t; l.to = None; for a in l.wait.drain(..) { a.answer(1); } }
                    continue;
                }
                Some((t, at)) => if to > t { l.to = Some((to, at)); },
                None => {
                    l.to = Some((to, now + knobs::LEASE_BREAK.get().max(0) as u64 * 1_000_000_000));
                    if let Some(f) = l.file.upgrade() { tell.push((f, l.fd)); }
                }
            }
            late = true;
            if wait && block.is_none() {
                let a = Asked::new();
                l.wait.push(a.clone());
                block = Some(proc::Block::Files(alloc::vec![(file::new_file(FileKind::Dev(a), file::O_RDONLY, ""), POLLIN)], l.to.unwrap().1));
            }
            i += 1;
        }
    }
    for (f, fd) in tell { directory_changed(&f, fd); }
    match block { Some(b) => Err(Some(b)), None if late => Err(None), None => Ok(()) }
}
