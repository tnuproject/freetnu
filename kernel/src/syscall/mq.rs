//! POSIX message queues (mq_overview(7)): named, bounded, the message with
//! the highest priority first.
use super::*;
use crate::fs::devfile::{self, DevFile};
use crate::fs::file::{FileKind, O_ACCMODE, O_CLOEXEC, O_NONBLOCK, O_RDONLY, O_WRONLY, POLLIN, POLLOUT};
use crate::proc::{cred, signal, Block};
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use core::sync::atomic::{AtomicU64, Ordering};

const O_CREAT: u32 = 0o100;
const O_EXCL: u32 = 0o200;
/// /proc/sys/fs/mqueue: queues in the system, messages in a queue, bytes in
/// a message
const QUEUES: usize = 256;
const MSG_MAX: i64 = 10;
const SIZE_MAX: i64 = 8192;
const HARD_MSGS: i64 = 65536;
const HARD_SIZE: i64 = 16 << 20;

struct Queue { msgs: Vec<(u32, Vec<u8>)>, max: i64, size: i64, mode: u32, uid: u32, gid: u32, /// mq_notify: process, signal, value
    notify: Option<(u32, u32, u64)> }
type QueueRef = Arc<Mutex<Queue>>;
pub struct MqFile { q: QueueRef }

static NAMES: Mutex<BTreeMap<String, QueueRef>> = Mutex::new(BTreeMap::new());
/// Moves with every message sent or taken.
static MOVED: AtomicU64 = AtomicU64::new(0);

impl DevFile for MqFile {
    fn label(&self) -> String { String::from("mqueue:") }
    fn poll(&self) -> u16 { let g = self.q.lock(); (if g.msgs.is_empty() { 0 } else { POLLIN }) | if (g.msgs.len() as i64) < g.max { POLLOUT } else { 0 } }
    fn edge(&self) -> u64 { MOVED.load(Ordering::Relaxed) }
    fn stamp(&self) -> Option<u64> { Some(crate::proc::thing::ALL) }
    fn mqueue(&self) -> Option<&MqFile> { Some(self) }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let g = self.q.lock();
        let (pid, sig) = g.notify.map_or((0, 0), |n| (n.0, n.1));
        let s = alloc::format!("QSIZE:{:<10} NOTIFY:{:<5} SIGNO:{:<5} NOTIFY_PID:{:<6}\n", g.msgs.iter().map(|m| m.1.len()).sum::<usize>(), 0, sig, pid);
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
            let mut g = NAMES.lock();
            match g.get(&name) { None => ENOENT, Some(q) if uid != 0 && q.lock().uid != uid => EACCES, _ => { g.remove(&name); 0 } }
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
    // (those of another IPC namespace have its number before the name)
    Ok(match proc::with_current(|p| p.ns.ipc.as_ref().map(|i| i.id)) { Some(id) => alloc::format!("{}/{}", id, s), None => s })
}

fn open(at: u64, flags: u32, mode: u32, attr: u64) -> i64 {
    let name = match name(at) { Ok(n) => n, Err(e) => return e };
    let (uid, gid) = creds();
    let q = {
        let mut g = NAMES.lock();
        match g.get(&name) {
            Some(_) if flags & O_CREAT != 0 && flags & O_EXCL != 0 => return EEXIST,
            Some(q) => {
                let (mode, u, gr) = { let x = q.lock(); (x.mode, x.uid, x.gid) };
                let want = match flags & O_ACCMODE { O_RDONLY => 4, O_WRONLY => 2, _ => 6 };
                let bits = if uid == u { mode >> 6 } else if proc::with_current(|p| p.in_group(gr)) { mode >> 3 } else { mode };
                if uid != 0 && bits & want != want { return EACCES; }
                q.clone()
            }
            None if flags & O_CREAT == 0 => return ENOENT,
            None => {
                let (max, size) = if attr == 0 { (MSG_MAX, SIZE_MAX) } else { match get::<[i64; 4]>(attr) { Ok(a) => (a[1], a[2]), Err(e) => return e } };
                let (m, s) = if proc::with_current(|p| p.capable(cred::CAP_SYS_RESOURCE)) { (HARD_MSGS, HARD_SIZE) } else { (MSG_MAX, SIZE_MAX) };
                if max <= 0 || size <= 0 || max > m || size > s { return EINVAL; }
                if g.len() >= QUEUES { return ENOSPC; }
                let mode = mode & 0o777 & !proc::with_current(|p| p.umask);
                let q = Arc::new(Mutex::new(Queue { msgs: Vec::new(), max, size, mode, uid, gid, notify: None }));
                g.insert(name, q.clone());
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
    let ms = match timespec_ms(until) { Ok(ms) => ms, Err(e) => return e };
    let ms = if ms < 0 { -1 } else { (ms - (crate::time::now_us() / 1000) as i64).max(0) };
    match wait_deadline(ms) { Ok(dl) => { proc::block_current(tf, Block::Seq(&MOVED, MOVED.load(Ordering::Relaxed), dl)); 0 } Err(()) => ETIMEDOUT }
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
    MOVED.fetch_add(1, Ordering::Relaxed);
    proc::event();
    if let Some((pid, sig, value)) = told {
        if sig != 0 {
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
    MOVED.fetch_add(1, Ordering::Relaxed);
    proc::event();
    n as i64
}

fn notify(fd: u64, ev: u64) -> i64 {
    let (q, _) = match queue(fd) { Ok(x) => x, Err(e) => return e };
    let me = proc::with_current(|p| p.tgid);
    let mut g = q.lock();
    if g.notify.is_some_and(|n| !proc::exists(n.0)) { g.notify = None; }
    if ev == 0 { if g.notify.is_some_and(|n| n.0 == me) { g.notify = None; } return 0; }
    let (value, [sig, how]) = match get::<u64>(ev).and_then(|v| Ok((v, get::<[i32; 2]>(ev + 8)?))) { Ok(x) => x, Err(e) => return e };
    let sig = match how { 1 => 0, 0 if (1..=64).contains(&sig) => sig as u32, _ => return EINVAL }; // (threads: not here)
    if g.notify.is_some() { return EBUSY; }
    g.notify = Some((me, sig, value));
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
