//! POSIX message queues (mq_overview(7)): named, bounded, the message with
//! the highest priority first.
use super::*;
use crate::fs::devfile::{self, DevFile};
use crate::fs::vfs::{Kind, Node};
use crate::net::socket::SocketRef;
use crate::sysctl::knobs;
use crate::fs::file::{FileKind, O_ACCMODE, O_CLOEXEC, O_NONBLOCK, O_RDONLY, O_WRONLY, POLLIN, POLLOUT};
use crate::proc::{cred, signal, Block};
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};

const O_CREAT: u32 = 0o100;
const O_EXCL: u32 = 0o200;
/// What the superuser may have; the others: /proc/sys/fs/mqueue.
const HARD_MSGS: i64 = 65536;
const HARD_SIZE: i64 = 16 << 20;

struct Queue { msgs: Vec<(u32, Vec<u8>)>, max: i64, size: i64, /// mq_notify
    notify: Option<Told> }
/// Who wants to know of the first message: the process, how (0 a signal, 1 not at
/// all, 2 a thread: 32 bytes go to a netlink socket, where the C library waits).
struct Told { pid: u32, how: i32, sig: u32, value: u64, to: Option<(SocketRef, [u8; 32])> }
type QueueRef = Arc<Mutex<Queue>>;
pub struct MqFile { q: QueueRef }

/// One directory for each IPC namespace: what mounting `mqueue` shows.
static ROOTS: Mutex<BTreeMap<u64, Arc<Node>>> = Mutex::new(BTreeMap::new());
pub fn root() -> Arc<Node> {
    let ns = proc::with_current(|p| p.ns.ipc.as_ref().map_or(0, |i| i.id));
    ROOTS.lock().entry(ns).or_insert_with(|| Node::new_dir(0o1777, 0, 0)).clone()
}
/// A file made in such a directory is a queue.
pub fn make(dir: &Arc<Node>, name: &str, kind: &Kind, mode: u32, uid: u32, gid: u32) -> Option<Result<Arc<Node>, i64>> {
    if !ROOTS.lock().values().any(|r| r.ino == dir.ino) { return GONE.lock().iter().any(|g| g.strong_count() > 0 && core::ptr::eq(g.as_ptr(), Arc::as_ptr(dir))).then_some(Err(EACCES)); }
    if !matches!(kind, Kind::File(_)) { return Some(Err(EPERM)); }
    let (max, size) = usual();
    let mut g = dir.inner.lock();
    let Kind::Dir(m) = &mut g.kind else { return None };
    if m.contains_key(name) { return Some(Err(EEXIST)); }
    if m.len() as i64 >= knobs::MQ_QUEUES.get() && !proc::with_current(|p| p.capable(cred::CAP_SYS_RESOURCE)) { return Some(Err(ENOSPC)); }
    let n = Node::new(Kind::Ns(Arc::new(MqFile { q: Arc::new(Mutex::new(Queue { msgs: Vec::new(), max, size, notify: None })) })), mode & 0o777, uid, gid);
    m.insert(String::from(name), n.clone());
    Some(Ok(n))
}
/// The size of a queue nobody gave one.
fn usual() -> (i64, i64) { (knobs::MQ_MSGS_DEFAULT.get().min(knobs::MQ_MSGS.get()), knobs::MQ_SIZE_DEFAULT.get().min(knobs::MQ_SIZE.get())) }
/// Nobody is in that namespace any more.
pub fn forget(ns: u64) {
    let Some(r) = ROOTS.lock().remove(&ns) else { return };
    let mut g = GONE.lock();
    g.retain(|w| w.strong_count() > 0);
    g.push(Arc::downgrade(&r));
}
/// Directories still mounted somewhere whose namespace has ended: nothing new
/// is made in them.
static GONE: Mutex<Vec<alloc::sync::Weak<Node>>> = Mutex::new(Vec::new());
/// Moves with every message sent or taken.
static MOVED: AtomicU64 = AtomicU64::new(0);

impl DevFile for MqFile {
    fn label(&self) -> String { String::from("mqueue:") }
    fn poll(&self) -> u16 { let g = self.q.lock(); (if g.msgs.is_empty() { 0 } else { POLLIN }) | if (g.msgs.len() as i64) < g.max { POLLOUT } else { 0 } }
    fn edge(&self) -> u64 { MOVED.load(Ordering::Relaxed) }
    fn stamp(&self) -> Option<u64> { Some(&MOVED as *const _ as u64) }
    fn mqueue(&self) -> Option<&MqFile> { Some(self) }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let g = self.q.lock();
        let (pid, sig) = g.notify.as_ref().map_or((0, 0), |n| (n.pid, n.sig));
        let how = g.notify.as_ref().map_or(0, |n| n.how);
        let s = alloc::format!("QSIZE:{:<10} NOTIFY:{:<5} SIGNO:{:<5} NOTIFY_PID:{:<6}\n", g.msgs.iter().map(|m| m.1.len()).sum::<usize>(), how, sig, pid);
        let n = s.len().min(buf.len());
        buf[..n].copy_from_slice(&s.as_bytes()[..n]);
        n as i64
    }
}

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64) -> i64 {
    match n {
        240 => open(a, b as u32, c as u32, d),
        241 => {
            let name = match name(a) { Ok(n) => n, Err(e) => return e };
            let uid = creds().0;
            let dir = root();
            let mut g = dir.inner.lock();
            let Kind::Dir(m) = &mut g.kind else { return ENOENT };
            match m.get(&name) { None => ENOENT, Some(q) if uid != 0 && q.inner.lock().uid != uid => EACCES, _ => { let q = m.remove(&name); drop(g); drop(q); 0 } }
        }
        242 => send(tf, a, b, c, d as u32, e),
        243 => receive(tf, a, b, c, d, e),
        244 => notify(a, b),
        _ => getsetattr(a, b, c),
    }
}

/// (libc has taken the slash away)
fn name(p: u64) -> Result<String, i64> {
    let s = ustr(p)?;
    if s.is_empty() { return Err(EINVAL); }
    if s.contains('/') { return Err(EACCES); }
    if s.len() > 255 { return Err(ENAMETOOLONG); }
    Ok(s)
}

fn open(at: u64, flags: u32, mode: u32, attr: u64) -> i64 {
    let name = match name(at) { Ok(n) => n, Err(e) => return e };
    let (uid, gid) = creds();
    if !super::fd_room() { return EMFILE; }
    let q = {
        let dir = root();
        let mut g = dir.inner.lock();
        let Kind::Dir(m) = &mut g.kind else { return ENOENT };
        let there = m.get(&name).and_then(|n| match &n.inner.lock().kind { Kind::Ns(d) => d.mqueue().map(|m| (m.q.clone(), n.clone())), _ => None });
        match there {
            Some(_) if flags & O_CREAT != 0 && flags & O_EXCL != 0 => return EEXIST,
            Some((q, n)) => {
                let want = match flags & O_ACCMODE { O_RDONLY => 4, O_WRONLY => 2, _ => 6 };
                if !crate::fs::vfs::access(&n, uid, gid, want) { return EACCES; }
                q
            }
            None if flags & O_CREAT == 0 => return ENOENT,
            None => {
                let (max, size) = if attr == 0 { usual() } else { match get::<[i64; 4]>(attr) { Ok(a) => (a[1], a[2]), Err(e) => return e } };
                let (most, s) = if proc::with_current(|p| p.capable(cred::CAP_SYS_RESOURCE)) { (HARD_MSGS, HARD_SIZE) } else { (knobs::MQ_MSGS.get(), knobs::MQ_SIZE.get()) };
                if max <= 0 || size <= 0 || max > most || size > s { return EINVAL; }
                if m.len() as i64 >= knobs::MQ_QUEUES.get() && !proc::with_current(|p| p.capable(cred::CAP_SYS_RESOURCE)) { return ENOSPC; }
                let mode = mode & 0o777 & !proc::with_current(|p| p.umask);
                let q = Arc::new(Mutex::new(Queue { msgs: Vec::new(), max, size, notify: None }));
                m.insert(name, Node::new(Kind::Ns(Arc::new(MqFile { q: q.clone() })), mode, uid, gid));
                q
            }
        }
    };
    devfile::install(Arc::new(MqFile { q }), flags & (O_ACCMODE | O_NONBLOCK) | O_CLOEXEC)
}

fn queue(fd: u64) -> Result<(QueueRef, u32), i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    let FileKind::Dev(d) = &g.kind else { return Err(EBADF) };
    d.mqueue().map(|m| (m.q.clone(), g.flags)).ok_or(EBADF)
}

/// Sleep until messages move, or an absolute time (0: for ever).
fn wait(tf: &mut TrapFrame, flags: u32, until: u64) -> i64 {
    if flags & O_NONBLOCK != 0 { return EAGAIN; }
    let ns = match until_ns(until, true) { Ok(ns) => ns, Err(e) => return e };
    match wait_deadline(ns) { Ok(dl) => { proc::block_current(tf, Block::Seq(&MOVED, MOVED.load(Ordering::Relaxed), dl)); 0 } Err(()) => ETIMEDOUT }
}

fn send(tf: &mut TrapFrame, fd: u64, at: u64, len: u64, prio: u32, until: u64) -> i64 {
    let (q, flags) = match queue(fd) { Ok(x) => x, Err(e) => return e };
    if flags & O_ACCMODE == O_RDONLY { return EBADF; }
    if prio >= 32768 { return EINVAL; }
    let mut g = q.lock();
    if len as i64 > g.size || (len as i64) < 0 { return -90; } // EMSGSIZE
    if g.msgs.len() as i64 >= g.max { drop(g); return wait(tf, flags, until); }
    let m = match uslice(at, len as usize) { Ok(b) => b.to_vec(), Err(e) => return e };
    // highest first, equals in the order they came
    let i = g.msgs.iter().position(|x| x.0 < prio).unwrap_or(g.msgs.len());
    let told = if g.msgs.is_empty() { g.notify.take() } else { None };
    g.msgs.insert(i, (prio, m));
    drop(g);
    proc::bump(&MOVED);
    proc::event();
    if let Some(Told { pid, how, sig, value, to }) = told {
        if let Some((s, mut cookie)) = to { cookie[31] = 1; hand(&s, &cookie); } // NOTIFY_WOKENUP
        if how == 0 {
            let (me, uid) = proc::with_current(|p| (p.tgid, p.ruid));
            signal::send_group(&mut proc::PROCS.lock(), pid, signal::Info::from(sig, -3, me, uid, value)); // SI_MESGQ
        }
    }
    0
}

fn receive(tf: &mut TrapFrame, fd: u64, at: u64, len: u64, prio: u64, until: u64) -> i64 {
    let (q, flags) = match queue(fd) { Ok(x) => x, Err(e) => return e };
    if flags & O_ACCMODE == O_WRONLY { return EBADF; }
    let mut g = q.lock();
    if (len as i64) < g.size { return -90; }
    if g.msgs.is_empty() { drop(g); return wait(tf, flags, until); }
    let out = match uslice_mut(at, g.msgs[0].1.len()) { Ok(o) => o, Err(e) => return e };
    out.copy_from_slice(&g.msgs[0].1);
    if prio != 0 { if let Err(e) = put(prio, g.msgs[0].0) { return e; } }
    let n = g.msgs.remove(0).1.len();
    drop(g);
    proc::bump(&MOVED);
    proc::event();
    n as i64
}

/// To a program's netlink socket.
fn hand(to: &SocketRef, m: &[u8]) { to.with(|n| if let Some(s) = n.sockets.get_mut(&to.id) { s.nl_reply.push_back(m.to_vec()); }); proc::event(); }

fn notify(fd: u64, ev: u64) -> i64 {
    // (what is wrong with the request comes first)
    let new = if ev == 0 { None } else {
        let (value, [sig, how]) = match get::<u64>(ev).and_then(|v| Ok((v, get::<[i32; 2]>(ev + 8)?))) { Ok(x) => x, Err(e) => return e };
        Some(match how {
            0 if (1..=64).contains(&sig) => Told { pid: 0, how, sig: sig as u32, value, to: None },
            1 => Told { pid: 0, how, sig: 0, value, to: None },
            2 => {
                let mut c = [0u8; 32];
                match uslice(value, 32) { Ok(b) => c.copy_from_slice(b), Err(e) => return e }
                let id = match get_fd(sig as u64) { Ok(f) => match &f.lock().kind { FileKind::Socket(s) if s.with(|n| n.sockets.get(&s.id).is_some_and(|x| x.domain == crate::net::socket::Domain::Netlink)) => Some(s.clone()), _ => None }, Err(e) => return e };
                let Some(id) = id else { return EBADF };
                Told { pid: 0, how, sig: 0, value: 0, to: Some((id, c)) }
            }
            _ => return EINVAL,
        })
    };
    let (q, _) = match queue(fd) { Ok(x) => x, Err(e) => return e };
    let me = proc::with_current(|p| p.tgid);
    let mut g = q.lock();
    if g.notify.as_ref().is_some_and(|n| !proc::exists(n.pid)) { g.notify = None; }
    let Some(new) = new else {
        if g.notify.as_ref().is_some_and(|n| n.pid == me) {
            let old = g.notify.take();
            drop(g);
            if let Some((s, mut cookie)) = old.and_then(|n| n.to) { cookie[31] = 2; hand(&s, &cookie); } // NOTIFY_REMOVED
        }
        return 0;
    };
    if g.notify.is_some() { return EBUSY; }
    g.notify = Some(Told { pid: me, ..new });
    0
}

fn getsetattr(fd: u64, new: u64, old: u64) -> i64 {
    let (q, flags) = match queue(fd) { Ok(x) => x, Err(e) => return e };
    let want = if new == 0 { None } else { match get::<[i64; 4]>(new) { Ok(a) if a[0] & !(O_NONBLOCK as i64) == 0 => Some(a[0] as u32), Ok(_) => return EINVAL, Err(e) => return e } };
    let a = { let g = q.lock(); [(flags & O_NONBLOCK) as i64, g.max, g.size, g.msgs.len() as i64, 0, 0, 0, 0] };
    if old != 0 { if let Err(e) = put(old, a) { return e; } }
    if let (Some(w), Ok(f)) = (want, get_fd(fd)) { let mut g = f.lock(); g.flags = g.flags & !O_NONBLOCK | w; }
    0
}
