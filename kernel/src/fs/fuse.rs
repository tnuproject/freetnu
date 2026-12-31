//! FUSE: filesystems whose files a program tells of (sshfs, AppImages, the
//! documents that a desktop hands to sandboxed programs, archives...).
//!
//! The program opens /dev/fuse, mounts a filesystem with that descriptor (as a
//! rule through fusermount3, which has the right to), and then reads what is
//! asked of it and writes the answers. Whoever uses the filesystem sleeps until
//! its answer is there, holding nothing: no lock of a node is taken while a
//! question is under way.
//!
//! Names are asked for again when the time the program gave them is over, what
//! is read and written goes to it directly. Only a file that is mapped or run
//! is fetched whole and kept in memory while it is in use; shared writable
//! mappings are refused, as they are on Linux for files without a cache.
//!
//! Protocol 7.22. If the program ends, all questions fail (ENOTCONN), and
//! nobody waits any longer.
use super::devfile::DevFile;
use super::file::{FileKind, FileRef, O_ACCMODE, O_RDONLY, O_WRONLY, POLLERR, POLLIN};
use super::vfs::{self, ns_of, Device, Kind, Node, Times};
use crate::arch::pit::uptime_ms;
use crate::kthread::{self, Wake};
use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::{String, ToString};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicI64, AtomicU64, Ordering::Relaxed};
use spin::Mutex;

/// The volume numbers of these filesystems, one for each mounted.
const FIRST: u16 = 0xE000;
const LAST: u16 = 0xEFFF;
pub fn is(vol: u16) -> bool { (FIRST..=LAST).contains(&vol) }
pub fn holds(n: &Node) -> bool { is(n.inner.lock().vol) }
pub const MAGIC: i64 = 0x6573_5546;

const ENOENT: i64 = -2; const EINTR: i64 = -4; const EIO: i64 = -5; const EINVAL: i64 = -22; const ENOSYS: i64 = -38; const ESTALE: i64 = -116; const ENOTCONN: i64 = -107;

const LOOKUP: u32 = 1; const FORGET: u32 = 2; const GETATTR: u32 = 3; const SETATTR: u32 = 4; const READLINK: u32 = 5; const SYMLINK: u32 = 6;
const MKNOD: u32 = 8; const MKDIR: u32 = 9; const UNLINK: u32 = 10; const RMDIR: u32 = 11; const RENAME: u32 = 12; const LINK: u32 = 13; const OPEN: u32 = 14;
const READ: u32 = 15; const WRITE: u32 = 16; const STATFS: u32 = 17; const RELEASE: u32 = 18; const FSYNC: u32 = 20; const SETXATTR: u32 = 21; const GETXATTR: u32 = 22;
const LISTXATTR: u32 = 23; const REMOVEXATTR: u32 = 24; const FLUSH: u32 = 25; const INIT: u32 = 26; const OPENDIR: u32 = 27; const READDIR: u32 = 28;
const RELEASEDIR: u32 = 29; const CREATE: u32 = 35; const INTERRUPT: u32 = 36; const FALLOCATE: u32 = 43;

/// The most that is read or written with one question.
const PIECE: usize = 128 << 10;
/// A directory's list holds for so long (ms), so that one listing in several
/// calls asks once.
const LISTED: u64 = 1000;

struct Handle { fh: u64, acc: u32 }

/// What is known of a node besides what the node itself says.
#[derive(Default)]
struct Info {
    /// the program's number for it (0: only its name in a directory is known)
    id: u64,
    /// how often it was told of: said when it is forgotten
    looked: u64,
    /// until when (uptime, ms) its name and its attributes hold
    name: u64,
    attr: u64,
    listed: u64,
    opens: Vec<Handle>,
    /// size and time of the file that is in memory
    copy: (u64, i64),
}

struct State {
    ready: bool,
    /// opening with O_TRUNC empties the file: not asked for by itself
    empties: bool,
    dead: bool,
    max_write: usize,
    queue: VecDeque<(u64, Vec<u8>)>,
    /// questions somebody waits for, and their answers
    waits: BTreeMap<u64, Option<Result<Vec<u8>, i64>>>,
    next: u64,
    info: BTreeMap<u64, Info>,
    by_id: BTreeMap<u64, Weak<Node>>,
    /// what the program does not know (ENOSYS)
    without: BTreeSet<u32>,
    unmounted: bool,
}

struct Conn {
    vol: u16,
    dev: u64,
    owner: u32,
    others: bool,
    /// the mode bits count (default_permissions)
    strict: bool,
    max_read: usize,
    st: Mutex<State>,
    /// why the last name asked for was not found (`why`)
    last: AtomicI64,
}

static CONNS: Mutex<BTreeMap<u16, Arc<Conn>>> = Mutex::new(BTreeMap::new());
fn conn(vol: u16) -> Option<Arc<Conn>> { CONNS.lock().get(&vol).cloned() }
fn conn_of(n: &Node) -> Result<Arc<Conn>, i64> { let v = n.inner.lock().vol; conn(v).ok_or(ENOTCONN) }

fn u32_at(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes(x.try_into().unwrap())) }
fn u64_at(b: &[u8], o: usize) -> u64 { b.get(o..o + 8).map_or(0, |x| u64::from_le_bytes(x.try_into().unwrap())) }
/// A structure of 32-bit and 64-bit numbers.
macro_rules! pack { ($($x:expr),*) => {{ let mut v: Vec<u8> = Vec::new(); $(v.extend_from_slice(&$x.to_le_bytes());)* v }} }
fn until(secs: u64, nanos: u32) -> u64 { if secs == 0 && nanos == 0 { 0 } else { uptime_ms().saturating_add(secs.saturating_mul(1000)).saturating_add(nanos as u64 / 1_000_000) } }
fn cstr(s: &str) -> Vec<u8> { let mut v = s.as_bytes().to_vec(); v.push(0); v }

struct Attr { ino: u64, size: u64, t: Times, mode: u32, nlink: u32, uid: u32, gid: u32, rdev: u32 }
impl Attr {
    fn new(b: &[u8]) -> Option<Attr> {
        if b.len() < 88 { return None; }
        Some(Attr { ino: u64_at(b, 0), size: u64_at(b, 8), t: Times { a: ns_of(u64_at(b, 24) as i64, u32_at(b, 48) as i64), m: ns_of(u64_at(b, 32) as i64, u32_at(b, 52) as i64), c: ns_of(u64_at(b, 40) as i64, u32_at(b, 56) as i64), b: 0 }, mode: u32_at(b, 60), nlink: u32_at(b, 64), uid: u32_at(b, 68), gid: u32_at(b, 72), rdev: u32_at(b, 76) })
    }
}

impl Conn {
    fn chan(&self, unique: u64) -> usize { (0xF05E_0000_0000_0000 | (self.vol as u64) << 32 | unique & 0xffff_ffff) as usize }

    /// Put a question where the program reads them. `wait`: somebody wants
    /// the answer.
    fn send(&self, op: u32, node: u64, parts: &[&[u8]], wait: bool) -> u64 {
        // (what nobody waits for may come from a drop, whoever's lock is held there)
        let (uid, gid, pid) = if !wait || crate::proc::current_pid() == 0 { (0, 0, 0) } else { crate::proc::with_current(|p| (p.uid, p.gid, p.tgid)) };
        let mut st = self.st.lock();
        let unique = st.next;
        st.next += 2;
        let len = 40 + parts.iter().map(|p| p.len()).sum::<usize>();
        let mut m = pack!(len as u32, op, unique, node, uid, gid, pid, 0u32);
        for p in parts { m.extend_from_slice(p); }
        if wait { st.waits.insert(unique, None); }
        st.queue.push_back((unique, m));
        drop(st);
        crate::proc::tell(self.dev);
        unique
    }

    /// Ask, and sleep until the answer is there. The caller holds no lock.
    fn ask(&self, op: u32, node: u64, parts: &[&[u8]]) -> Result<Vec<u8>, i64> {
        if node == 0 { return Err(ESTALE); }
        if !kthread::can_sleep() { return Err(EIO); }
        loop {
            { let st = self.st.lock(); if st.dead { return Err(ENOTCONN); } if st.without.contains(&op) { return Err(ENOSYS); } if st.ready { break; } }
            if kthread::ksleep(self.chan(0), 1000, true) == Wake::Interrupted { return Err(EINTR); }
        }
        let unique = self.send(op, node, parts, true);
        let mut told = false;
        loop {
            {
                let mut st = self.st.lock();
                if let Some(Some(_)) = st.waits.get(&unique) {
                    let r = st.waits.remove(&unique).flatten().unwrap_or(Err(EIO));
                    if r == Err(ENOSYS) { st.without.insert(op); }
                    return r;
                }
                if st.dead { st.waits.remove(&unique); return Err(ENOTCONN); }
            }
            // after a signal the program is told, and says how far it got;
            // who is to end waits for nobody
            match kthread::ksleep(self.chan(unique), if told { 500 } else { 0 }, !told) {
                Wake::Interrupted => {
                    let mut st = self.st.lock();
                    let queued = st.queue.iter().position(|q| q.0 == unique);
                    if let Some(i) = queued { st.queue.remove(i); st.waits.remove(&unique); return Err(EINTR); }
                    drop(st);
                    told = true;
                    self.send(INTERRUPT, 0, &[&unique.to_le_bytes()], false);
                }
                _ => if told && crate::syscall::ending() { self.st.lock().waits.remove(&unique); return Err(EINTR); },
            }
        }
    }

    /// Nobody answers any longer.
    fn end(&self) {
        let waits: Vec<u64> = { let mut st = self.st.lock(); if st.dead { return; } st.dead = true; st.queue.clear(); st.waits.keys().copied().collect() };
        for u in waits { kthread::kwakeup(self.chan(u)); }
        kthread::kwakeup(self.chan(0));
        crate::proc::tell(self.dev);
    }

    fn id(&self, n: &Node) -> u64 { self.st.lock().info.get(&n.ino).map_or(0, |i| i.id) }
    fn with<R>(&self, n: &Node, f: impl FnOnce(&mut Info) -> R) -> R { f(self.st.lock().info.entry(n.ino).or_default()) }

    /// What the program says a node is like now.
    fn set(&self, n: &Node, a: &Attr) {
        let copy = self.with(n, |i| i.copy);
        let mut g = n.inner.lock();
        (g.mode, g.uid, g.gid, g.nlink, g.t, g.disk_size) = (a.mode & 0o7777, a.uid, a.gid, if a.mode >> 12 == 4 { a.nlink.max(1) } else { a.nlink }, a.t, a.size);
        g.number = a.ino;
        // another content than the one in memory (who has that mapped keeps it)
        if g.loaded && copy != (a.size, a.t.m) && matches!(&g.kind, Kind::Shm(_)) { g.kind = Kind::File(Vec::new()); g.loaded = false; }
    }

    /// The answer to a question that names something: its node, under that
    /// name in `dir` from now on.
    fn entry(&self, dir: &Arc<Node>, name: &str, b: &[u8]) -> Result<Arc<Node>, i64> {
        let id = u64_at(b, 0);
        let a = Attr::new(b.get(40..).unwrap_or(&[])).filter(|_| id != 0).ok_or(EIO)?;
        let t = a.mode & 0o170000;
        // (the state is let go of before a node may be: its drop comes back to it)
        let known = self.st.lock().by_id.get(&id).and_then(|w| w.upgrade());
        let known = known.filter(|n| n.type_bits() == t);
        let old = named(dir, name);
        let node = known.or_else(|| old.filter(|n| self.id(n) == 0 && n.type_bits() == t));
        let changed = node.as_ref().is_none_or(|n| { let g = n.inner.lock(); (g.disk_size, g.t.m) != (a.size, a.t.m) });
        let target = if t == vfs::S_IFLNK && changed { let v = self.ask(READLINK, id, &[])?; Some(String::from_utf8_lossy(&v).trim_end_matches('\0').to_string()) } else { None };
        let node = match node {
            Some(n) => { if let Some(s) = target { n.inner.lock().kind = Kind::Symlink(s); } n }
            None => {
                let n = blank(self.vol, t, a.rdev);
                if let Some(s) = target { n.inner.lock().kind = Kind::Symlink(s); }
                n
            }
        };
        {
            let mut st = self.st.lock();
            let i = st.info.entry(node.ino).or_default();
            i.id = id;
            i.looked += 1;
            i.name = until(u64_at(b, 16), u32_at(b, 32));
            i.attr = until(u64_at(b, 24), u32_at(b, 36));
            st.by_id.insert(id, Arc::downgrade(&node));
        }
        self.set(&node, &a);
        if !named(dir, name).is_some_and(|n| Arc::ptr_eq(&n, &node)) { rename_to(dir, name, Some(node.clone())); }
        Ok(node)
    }

    /// A handle to read (or write) with, or one just for this, and whether it is that.
    fn handle(&self, n: &Node, write: bool) -> Result<(u64, bool), i64> {
        let there = self.with(n, |i| i.opens.iter().find(|h| if write { h.acc != O_RDONLY } else { h.acc != O_WRONLY }).map(|h| h.fh));
        if let Some(fh) = there { return Ok((fh, false)); }
        let b = self.ask(OPEN, self.id(n), &[&pack!(if write { O_WRONLY } else { O_RDONLY }, 0u32)]);
        match b { Ok(b) => Ok((u64_at(&b, 0), true)), Err(ENOSYS) => Ok((0, false)), Err(e) => Err(e) }
    }
    fn release(&self, id: u64, fh: u64, acc: u32) { self.send(RELEASE, id, &[&pack!(fh, acc, 0u32, 0u64)], false); }

    fn read(&self, n: &Node, fh: u64, off: u64, len: usize) -> Result<Vec<u8>, i64> {
        let id = self.id(n);
        let mut out = Vec::new();
        while out.len() < len {
            let k = (len - out.len()).min(PIECE).min(self.max_read);
            match self.ask(READ, id, &[&pack!(fh, off + out.len() as u64, k as u32, 0u32, 0u64, 0u32, 0u32)]) {
                Ok(mut b) => { b.truncate(k); let n = b.len(); if out.try_reserve(n).is_err() { return Err(-12); } out.extend_from_slice(&b); if n < k { break; } }
                Err(e) => return if out.is_empty() { Err(e) } else { Ok(out) },
            }
        }
        Ok(out)
    }

    /// Ask for a change of attributes. `v` is what follows the first 8 bytes.
    fn setattr(&self, n: &Node, valid: u32, size: u64, (atime, mtime): (i64, i64), mode: u32, uid: u32, gid: u32) -> Result<(), i64> {
        let (s, ns) = (|t: i64| t.div_euclid(1_000_000_000), |t: i64| t.rem_euclid(1_000_000_000) as u32);
        let b = self.ask(SETATTR, self.id(n), &[&pack!(valid, 0u32, 0u64, size, 0u64, s(atime), s(mtime), 0u64, ns(atime), ns(mtime), 0u32, mode, 0u32, uid, gid, 0u32)])?;
        let a = Attr::new(b.get(16..).unwrap_or(&[])).ok_or(EIO)?;
        self.with(n, |i| i.attr = until(u64_at(&b, 0), u32_at(&b, 8)));
        self.set(n, &a);
        Ok(())
    }
}

fn named(dir: &Node, name: &str) -> Option<Arc<Node>> { match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None } }
/// Name something in a directory, or take the name away.
fn rename_to(dir: &Node, name: &str, n: Option<Arc<Node>>) {
    let _old = match &mut dir.inner.lock().kind { Kind::Dir(m) => match n { Some(n) => m.insert(name.to_string(), n), None => m.remove(name) }, _ => None };
}

/// A node of type `t` of which nothing else is known.
fn blank(vol: u16, t: u32, rdev: u32) -> Arc<Node> {
    let (kind, loaded) = match t {
        vfs::S_IFDIR => (Kind::Dir(BTreeMap::new()), false),
        vfs::S_IFLNK => (Kind::Symlink(String::new()), true),
        vfs::S_IFIFO => (Kind::Fifo(Arc::new(Mutex::new(super::file::Pipe::new()))), true),
        0o140000 => (Kind::Socket(usize::MAX), true),
        vfs::S_IFCHR | vfs::S_IFBLK => (Kind::Dev(Device::numbered((rdev >> 8 & 0xfff) << 20 | rdev >> 12 & 0xfff00 | rdev & 0xff, t == vfs::S_IFBLK)), true),
        _ => (Kind::File(Vec::new()), false),
    };
    let n = Node::new(kind, if t == vfs::S_IFDIR { 0o755 } else { 0o644 }, 0, 0);
    { let mut g = n.inner.lock(); g.vol = vol; g.loaded = loaded; }
    n
}

// ------------------------------------------------------------ /dev/fuse

/// An open /dev/fuse; with a mounted filesystem, that one's.
pub struct Dev { me: u64, conn: Mutex<Option<Arc<Conn>>> }
static NEXT: AtomicU64 = AtomicU64::new(0xF05E_0001);

pub fn open_dev(flags: u32) -> i64 { super::devfile::install(Arc::new(Dev { me: NEXT.fetch_add(1, Relaxed) << 16, conn: Mutex::new(None) }), flags) }

impl Dev { fn conn(&self) -> Option<Arc<Conn>> { self.conn.lock().clone() } }
impl Drop for Dev { fn drop(&mut self) { if let Some(c) = self.conn() { c.end(); } } }
impl DevFile for Dev {
    fn label(&self) -> String { String::from("/dev/fuse") }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let Some(c) = self.conn() else { return -1 };
        let mut st = c.st.lock();
        if st.dead { return -19; }
        let Some(q) = st.queue.front() else { return -11 };
        let n = q.1.len();
        if buf.len() < n { return EINVAL; }
        buf[..n].copy_from_slice(&q.1);
        st.queue.pop_front();
        n as i64
    }
    fn write(&self, d: &[u8]) -> i64 {
        let Some(c) = self.conn() else { return -1 };
        if d.len() < 16 || u32_at(d, 0) as usize != d.len() { return EINVAL; }
        let (err, unique) = (u32_at(d, 4) as i32, u64_at(d, 8));
        if unique == 0 { c.notice(err, &d[16..]); return d.len() as i64; }
        if err > 0 || err <= -1000 { return EINVAL; }
        let r = if err < 0 { Err(err as i64) } else { Ok(d[16..].to_vec()) };
        let mut st = c.st.lock();
        if st.dead { return -19; }
        if !st.ready && unique == 2 {
            // the answer to INIT: major, minor, readahead, flags, background, max_write
            let Ok(b) = r else { drop(st); c.end(); return d.len() as i64 };
            if u32_at(&b, 0) != 7 { drop(st); c.end(); return EINVAL; }
            st.empties = u32_at(&b, 12) & 1 << 3 != 0;
            st.max_write = (u32_at(&b, 20) as usize).clamp(4096, PIECE);
            st.ready = true;
            drop(st);
            kthread::kwakeup(c.chan(0));
            return d.len() as i64;
        }
        // (nobody waits for some: a file that was closed, a program that ended)
        let Some(w) = st.waits.get_mut(&unique) else { return d.len() as i64 };
        *w = Some(r);
        drop(st);
        kthread::kwakeup(c.chan(unique));
        d.len() as i64
    }
    fn poll(&self) -> u16 {
        let Some(c) = self.conn() else { return POLLERR };
        let st = c.st.lock();
        if st.dead { POLLERR } else if st.queue.is_empty() { 0 } else { POLLIN }
    }
    fn edge(&self) -> u64 { self.conn().map_or(0, |c| c.st.lock().next) }
    fn stamp(&self) -> Option<u64> { Some(self.me) }
    fn any(&self) -> Option<&dyn core::any::Any> { Some(self) }
}

impl Conn {
    /// The program says by itself that something is no longer as it was.
    fn notice(&self, what: i32, b: &[u8]) {
        let mut st = self.st.lock();
        let node = |st: &State, id: u64| st.by_id.get(&id).and_then(|w| w.upgrade());
        match what {
            // INVAL_INODE
            2 => { let n = node(&st, u64_at(b, 0)); if let Some(i) = n.as_ref().and_then(|n| st.info.get_mut(&n.ino)) { i.attr = 0; i.copy = (u64::MAX, 0); } drop(st); drop(n); }
            // INVAL_ENTRY, DELETE
            3 | 6 => {
                let (at, len) = if what == 3 { (16, u32_at(b, 8)) } else { (24, u32_at(b, 16)) };
                let Some(dir) = node(&st, u64_at(b, 0)) else { return };
                let name = String::from_utf8_lossy(b.get(at..at + len as usize).unwrap_or(&[])).to_string();
                drop(st);
                if let Some(n) = named(&dir, &name) { self.with(&n, |i| i.name = 0); }
                self.with(&dir, |i| { i.attr = 0; i.listed = 0; });
            }
            _ => {}
        }
    }
}

/// mount -t fuse: the root of a new filesystem. `opt` finds an option.
pub fn mount<'a>(opt: impl Fn(&str) -> Option<&'a str>, has: impl Fn(&str) -> bool) -> Result<Arc<Node>, i64> {
    let num = |k: &str| opt(k).and_then(|v| v.parse::<u32>().ok());
    let (fd, uid, gid) = (num("fd").ok_or(EINVAL)?, num("user_id").ok_or(EINVAL)?, num("group_id").ok_or(EINVAL)?);
    let mode = u32::from_str_radix(opt("rootmode").ok_or(EINVAL)?, 8).map_err(|_| EINVAL)?;
    let f = crate::syscall::get_fd(fd as u64)?;
    let d = match &f.lock().kind { FileKind::Dev(d) => d.clone(), _ => return Err(EINVAL) };
    let dev = d.any().and_then(|a| a.downcast_ref::<Dev>()).ok_or(EINVAL)?;
    if dev.conn().is_some() { return Err(EINVAL); }
    let vol = (FIRST..=LAST).find(|v| !CONNS.lock().contains_key(v)).ok_or(-24)?;
    let c = Arc::new(Conn { vol, dev: dev.me, owner: uid, others: has("allow_other"), strict: has("default_permissions"),
        max_read: num("max_read").filter(|n| *n > 0).map_or(PIECE, |n| (n as usize).max(4096)),
        st: Mutex::new(State { ready: false, empties: false, dead: false, max_write: 4096, queue: VecDeque::new(), waits: BTreeMap::new(), next: 2, info: BTreeMap::new(), by_id: BTreeMap::new(), without: BTreeSet::new(), unmounted: false }), last: AtomicI64::new(ENOENT) });
    let root = blank(vol, mode & 0o170000, 0);
    { let mut g = root.inner.lock(); (g.mode, g.uid, g.gid) = (mode & 0o7777, uid, gid); }
    if !root.is_dir() { return Err(-20); }
    { let mut st = c.st.lock(); st.info.insert(root.ino, Info { id: 1, name: u64::MAX, ..Default::default() }); st.by_id.insert(1, Arc::downgrade(&root)); }
    CONNS.lock().insert(vol, c.clone());
    *dev.conn.lock() = Some(c.clone());
    // ASYNC_READ, ATOMIC_O_TRUNC, BIG_WRITES
    c.send(INIT, 0, &[&pack!(7u32, 22u32, PIECE as u32, 1u32 | 1 << 3 | 1 << 5)], false);
    Ok(root)
}

/// The last reference to a node is gone (from its drop: nothing sleeps here).
pub fn forget(vol: u16, ino: u64) {
    let Some(c) = conn(vol) else { return };
    let mut st = c.st.lock();
    let Some(i) = st.info.remove(&ino) else { return };
    if i.id == 1 { st.unmounted = true; }
    if st.by_id.get(&i.id).is_some_and(|w| w.strong_count() == 0) { st.by_id.remove(&i.id); }
    let (over, dead) = (st.unmounted && st.info.is_empty(), st.dead);
    drop(st);
    // unmounted, and nothing of it is mounted or open elsewhere
    if over { CONNS.lock().remove(&vol); c.end(); return; }
    if i.id > 1 && i.looked > 0 && !dead { c.send(FORGET, i.id, &[&i.looked.to_le_bytes()], false); }
}

// ------------------------------------------------------------ names

/// Entry `name` of a directory.
pub fn child(dir: &Arc<Node>, name: &str) -> Option<Arc<Node>> {
    let there = named(dir, name);
    let Ok(c) = conn_of(dir) else { return there };
    if let Some(n) = &there { if c.with(n, |i| i.id != 0 && i.name > uptime_ms()) { return there; } }
    if !kthread::can_sleep() { return there; }
    let r = c.ask(LOOKUP, c.id(dir), &[&cstr(name)]).and_then(|b| if u64_at(&b, 0) == 0 { Err(ENOENT) } else { c.entry(dir, name, &b) });
    if let Err(ENOENT) = r { rename_to(dir, name, None); }
    c.last.store(r.as_ref().err().copied().unwrap_or(ENOENT), Relaxed);
    r.ok()
}
/// Why `child` found nothing just now (nobody slept since).
pub fn why(dir: &Node) -> i64 { if !holds(dir) { return ENOENT; } conn_of(dir).map_or(ENOTCONN, |c| c.last.load(Relaxed)) }

/// Read a directory's list.
pub fn list(dir: &Node) {
    let Ok(c) = conn_of(dir) else { return };
    if !kthread::can_sleep() || c.with(dir, |i| core::mem::replace(&mut i.listed, uptime_ms() + LISTED) > uptime_ms()) { return; }
    let id = c.id(dir);
    let fh = match c.ask(OPENDIR, id, &[&pack!(0u32, 0u32)]) { Ok(b) => u64_at(&b, 0), Err(ENOSYS) => 0, Err(_) => return };
    let (mut off, mut names, mut whole) = (0u64, BTreeMap::new(), false);
    // (a list without an end is cut off)
    while names.len() < 1 << 20 {
        let Ok(b) = c.ask(READDIR, id, &[&pack!(fh, off, 32768u32, 0u32, 0u64, 0u32, 0u32)]) else { break };
        let (mut at, from) = (0, off);
        while at + 24 <= b.len() {
            let (len, t) = (u32_at(&b, at + 16) as usize, u32_at(&b, at + 20));
            let Some(name) = b.get(at + 24..at + 24 + len).filter(|n| !n.is_empty()) else { break };
            off = u64_at(&b, at + 8);
            if let Ok(s) = core::str::from_utf8(name) { if s != "." && s != ".." && !s.contains('/') { names.insert(s.to_string(), t << 12); } }
            at = (at + 24 + len + 7) & !7;
        }
        if at == 0 || off == from { whole = true; break; }
    }
    c.send(RELEASEDIR, id, &[&pack!(fh, 0u32, 0u32, 0u64)], false);
    let mut gone = Vec::new();
    let mut g = dir.inner.lock();
    let vol = g.vol;
    let Kind::Dir(m) = &mut g.kind else { return };
    if whole { let old = core::mem::take(m); for (k, n) in old { if names.contains_key(&k) { m.insert(k, n); } else { gone.push(n); } } }
    for (k, t) in names { m.entry(k).or_insert_with(|| blank(vol, t, 0)); }
    drop(g);
    drop(gone);
}

fn told(dir: &Node, c: &Conn) { c.with(dir, |i| { i.attr = 0; i.listed = 0; }); }
fn sent(name: &str) -> Result<(), i64> { if name.is_empty() { Err(-17) } else if name.len() > 255 { Err(-36) } else { Ok(()) } }

/// (one lock after the other: both may be the same node)
fn together(a: &Node, b: &Node) -> bool { let v = a.inner.lock().vol; v == b.inner.lock().vol }

pub fn create(dir: &Arc<Node>, name: &str, kind: Kind, mode: u32) -> Result<Arc<Node>, i64> {
    sent(name)?;
    let (c, name0) = (conn_of(dir)?, cstr(name));
    let id = c.id(dir);
    let node = |t: u32, rdev: u32| c.ask(MKNOD, id, &[&pack!(t | mode, rdev, 0u32, 0u32), &name0]);
    let b = match &kind {
        Kind::Dir(_) => c.ask(MKDIR, id, &[&pack!(mode, 0u32), &name0]),
        Kind::Symlink(s) => c.ask(SYMLINK, id, &[&name0, &cstr(s)]),
        Kind::Fifo(_) => node(vfs::S_IFIFO, 0),
        Kind::Socket(_) => node(0o140000, 0),
        Kind::Dev(d) => { let n = d.number(); node(if d.is_blk() { vfs::S_IFBLK } else { vfs::S_IFCHR }, n >> 20 << 8 | n & 0xff | (n & 0xfff00) << 12) }
        // O_RDWR | O_CREAT | O_EXCL: the file is open with this, for the
        // open that is about to follow
        _ => match c.ask(CREATE, id, &[&pack!(0o302u32, vfs::S_IFREG | mode, 0u32, 0u32), &name0]) {
            Err(ENOSYS) => node(vfs::S_IFREG, 0),
            Ok(b) => { let n = c.entry(dir, name, &b)?; c.with(&n, |i| i.opens.push(Handle { fh: u64_at(&b, 128), acc: FRESH })); told(dir, &c); return Ok(n); }
            r => r,
        },
    }?;
    let n = c.entry(dir, name, &b)?;
    told(dir, &c);
    Ok(n)
}
/// A handle from CREATE that no open file has yet.
const FRESH: u32 = 0x8000_0002;

pub fn unlink(dir: &Arc<Node>, name: &str, want_dir: bool) -> Result<(), i64> {
    let c = conn_of(dir)?;
    let node = named(dir, name);
    c.ask(if want_dir { RMDIR } else { UNLINK }, c.id(dir), &[&cstr(name)])?;
    rename_to(dir, name, None);
    told(dir, &c);
    if let Some(n) = node { c.with(&n, |i| i.attr = 0); }
    Ok(())
}

pub fn rename(from: &Arc<Node>, a: &str, to: &Arc<Node>, b: &str) -> Result<(), i64> {
    sent(b)?;
    if !together(from, to) { return Err(-18); }
    let c = conn_of(from)?;
    c.ask(RENAME, c.id(from), &[&c.id(to).to_le_bytes(), &cstr(a), &cstr(b)])?;
    let n = named(from, a);
    rename_to(from, a, None);
    rename_to(to, b, n);
    for d in [from, to] { told(d, &c); }
    if let Some(n) = named(to, b) { c.with(&n, |i| i.name = 0); }
    Ok(())
}

pub fn link(dir: &Arc<Node>, name: &str, n: &Arc<Node>) -> Result<(), i64> {
    sent(name)?;
    if !together(dir, n) { return Err(-18); }
    let c = conn_of(dir)?;
    let b = c.ask(LINK, c.id(dir), &[&c.id(n).to_le_bytes(), &cstr(name)])?;
    c.entry(dir, name, &b)?;
    told(dir, &c);
    Ok(())
}

// ------------------------------------------------------------ files

/// The node of an open file of such a filesystem.
pub fn of(f: &FileRef) -> Option<Arc<Node>> { let g = f.lock(); match &g.kind { FileKind::Node(n) if holds(n) => Some(n.clone()), _ => None } }

/// Its attributes, asked for anew if they are too old.
pub fn fresh(n: &Node) {
    let Ok(c) = conn_of(n) else { return };
    if !kthread::can_sleep() || c.with(n, |i| i.id == 0 || i.attr > uptime_ms()) { return; }
    let Ok(b) = c.ask(GETATTR, c.id(n), &[&pack!(0u32, 0u32, 0u64)]) else { return };
    let Some(a) = Attr::new(b.get(16..).unwrap_or(&[])) else { return };
    c.with(n, |i| i.attr = until(u64_at(&b, 0), u32_at(&b, 8)));
    c.set(n, &a);
}

/// Who may use the filesystem at all: who mounted it, unless it is for all
/// (it could hold others up, or see what they do). Then the program decides,
/// or the mode bits if it wants it so: None.
pub fn may(n: &Node, uid: u32, want: u32) -> Option<bool> {
    let c = conn_of(n).ok()?;
    if !c.others && uid != c.owner { return Some(false); }
    if c.strict { return None; }
    Some(want & 1 == 0 || n.is_dir() || n.inner.lock().mode & 0o111 != 0)
}

pub fn open(n: &Arc<Node>, flags: u32) -> Result<(), i64> {
    let c = conn_of(n)?;
    let acc = flags & O_ACCMODE;
    let made = c.with(n, |i| i.opens.iter_mut().find(|h| h.acc == FRESH).map(|h| h.acc = acc).is_some());
    if made { return Ok(()); }
    let empty = flags & super::file::O_TRUNC != 0 && acc != O_RDONLY;
    let both = empty && c.st.lock().empties;
    if empty && !both { c.setattr(n, 1 << 3, 0, (0, 0), 0, 0, 0)?; }
    if both { c.with(n, |i| { i.attr = 0; i.copy = (u64::MAX, 0); }); }
    // O_CREAT, O_EXCL, O_NOCTTY and O_CLOEXEC are not the program's concern
    let fh = match c.ask(OPEN, c.id(n), &[&pack!(flags & !if both { 0o2000700u32 } else { 0o2001700 }, 0u32)]) { Ok(b) => u64_at(&b, 0), Err(ENOSYS) => 0, Err(e) => return Err(e) };
    c.with(n, |i| i.opens.push(Handle { fh, acc }));
    Ok(())
}

/// close(2): what was written is there when it returns, or it says why not.
pub fn flush(f: &FileRef) -> i64 {
    let (Some(n), acc) = (of(f), f.lock().flags & O_ACCMODE) else { return 0 };
    if n.is_dir() || f.lock().flags & super::file::O_PATH != 0 { return 0; }
    let Ok(c) = conn_of(&n) else { return 0 };
    let Some(fh) = c.with(&n, |i| i.opens.iter().find(|h| h.acc == acc).map(|h| h.fh)) else { return 0 };
    match c.ask(FLUSH, c.id(&n), &[&pack!(fh, 0u32, 0u32, 0u64)]) { Err(e) if e != ENOSYS && e != ENOTCONN => e, _ => 0 }
}

/// The last descriptor of an open file is gone (from its drop).
pub fn close(n: &Arc<Node>, flags: u32) {
    let Ok(c) = conn_of(n) else { return };
    let acc = flags & O_ACCMODE;
    let (id, h) = c.with(n, |i| (i.id, i.opens.iter().position(|h| h.acc == acc).map(|k| i.opens.remove(k))));
    if let Some(h) = h { c.release(id, h.fh, h.acc); }
    let mut g = n.inner.lock();
    if g.loaded && matches!(&g.kind, Kind::Shm(o) if Arc::strong_count(o) == 1) { g.kind = Kind::File(Vec::new()); g.loaded = false; }
}

pub fn read(n: &Arc<Node>, off: u64, len: usize) -> Result<Vec<u8>, i64> {
    let c = conn_of(n)?;
    let (fh, mine) = c.handle(n, false)?;
    let r = c.read(n, fh, off, len);
    if mine { c.release(c.id(n), fh, O_RDONLY); }
    r
}

/// Write; `off` None is the end of the file. Where it ended, and how much it was.
pub fn write(n: &Arc<Node>, off: Option<u64>, data: &[u8]) -> Result<(u64, usize), i64> {
    let c = conn_of(n)?;
    let off = match off { Some(o) => o, None => { c.with(n, |i| i.attr = 0); fresh(n); n.inner.lock().disk_size } };
    let (fh, mine) = c.handle(n, true)?;
    let (id, most) = (c.id(n), c.st.lock().max_write);
    let (mut done, mut res) = (0, Ok(()));
    while done < data.len() {
        let k = (data.len() - done).min(most);
        match c.ask(WRITE, id, &[&pack!(fh, off + done as u64, k as u32, 0u32, 0u64, 0u32, 0u32), &data[done..done + k]]) {
            Ok(b) => { let w = (u32_at(&b, 0) as usize).min(k); done += w; if w < k { break; } }
            Err(e) => { res = Err(e); break; }
        }
    }
    if mine { c.release(id, fh, O_WRONLY); }
    if done == 0 { res?; }
    let end = off + done as u64;
    c.with(n, |i| { i.attr = 0; i.copy = (u64::MAX, 0); });
    { let mut g = n.inner.lock(); g.disk_size = g.disk_size.max(end); }
    Ok((end, done))
}

/// The whole file into memory, to be mapped or run.
pub fn fill(n: &Node) -> i64 {
    if n.is_dir() { list(n); return 0; }
    fresh(n);
    let (size, mtime) = { let g = n.inner.lock(); if g.loaded { return 0; } (g.disk_size, g.t.m) };
    let c = match conn_of(n) { Ok(c) => c, Err(e) => return e };
    if size / 4096 > crate::mm::pmm::stats().1 as u64 / 2 { return -12; }
    let (fh, mine) = match c.handle(n, false) { Ok(h) => h, Err(e) => return e };
    let r = c.read(n, fh, 0, size as usize);
    if mine { c.release(c.id(n), fh, O_RDONLY); }
    let data = match r { Ok(d) => d, Err(e) => return e };
    let Some(o) = crate::mm::shm::ShmObj::from_bytes(&data) else { return -12 };
    c.with(n, |i| i.copy = (size, mtime));
    let mut g = n.inner.lock();
    if !g.loaded { g.kind = Kind::Shm(Arc::new(o)); g.loaded = true; }
    0
}

pub fn truncate(n: &Node, len: u64) -> i64 { conn_of(n).and_then(|c| c.setattr(n, 1 << 3, len, (0, 0), 0, 0, 0)).err().unwrap_or(0) }
pub fn fallocate(n: &Node, mode: u32, off: u64, len: u64) -> i64 {
    let r = conn_of(n).and_then(|c| { let (fh, mine) = c.handle(n, true)?; let r = c.ask(FALLOCATE, c.id(n), &[&pack!(fh, off, len, mode, 0u32)]); if mine { c.release(c.id(n), fh, O_WRONLY); } c.with(n, |i| { i.attr = 0; i.copy = (u64::MAX, 0); }); r });
    match r { Err(ENOSYS) => -95, Err(e) => e, _ => 0 }
}
pub fn chmod(n: &Node, mode: u32) -> i64 { let t = n.type_bits(); conn_of(n).and_then(|c| c.setattr(n, 1, 0, (0, 0), t | mode & 0o7777, 0, 0)).err().unwrap_or(0) }
pub fn chown(n: &Node, uid: u32, gid: u32) -> i64 { conn_of(n).and_then(|c| c.setattr(n, if uid == u32::MAX { 0 } else { 2 } | if gid == u32::MAX { 0 } else { 4 }, 0, (0, 0), 0, uid, gid)).err().unwrap_or(0) }
/// None: now.
/// (None: as it is; Err: now)
pub fn utime(n: &Node, a: Option<Result<i64, ()>>, m: Option<Result<i64, ()>>) -> i64 {
    let bit = |t: &Option<Result<i64, ()>>, set: u32, now: u32| match t { None => 0, Some(Ok(_)) => set, Some(Err(())) => set | now };
    let at = |t: Option<Result<i64, ()>>| t.map_or(0, |t| t.unwrap_or_else(|_| super::vfs::stamp()));
    conn_of(n).and_then(|c| c.setattr(n, bit(&a, 0x10, 0x80) | bit(&m, 0x20, 0x100), 0, (at(a), at(m)), 0, 0, 0)).err().unwrap_or(0)
}

pub fn fsync(n: &Node, data: bool) -> i64 {
    if n.is_dir() { return 0; }
    let r = conn_of(n).and_then(|c| { let (fh, mine) = c.handle(n, true)?; let r = c.ask(FSYNC, c.id(n), &[&pack!(fh, data as u32, 0u32)]); if mine { c.release(c.id(n), fh, O_WRONLY); } r });
    match r { Err(e) if e != ENOSYS => e, _ => 0 }
}

/// Blocks, free, available, files, free, block size, longest name.
pub fn statfs(n: &Node) -> Result<[i64; 7], i64> {
    let c = conn_of(n)?;
    let b = c.ask(STATFS, c.id(n), &[])?;
    let w = |i: usize| u64_at(&b, i * 8) as i64;
    let (bsize, frsize) = (u32_at(&b, 40) as i64, u32_at(&b, 48) as i64);
    Ok([w(0), w(1), w(2), w(3), w(4), if frsize != 0 { frsize } else { bsize.max(512) }, u32_at(&b, 44) as i64])
}

// ------------------------------------------------------------ extended attributes

fn no_xattr(e: i64) -> i64 { if e == ENOSYS { -95 } else { e } }
/// The value of attribute `name`, or with None the names of all.
pub fn getxattr(n: &Node, name: Option<&str>) -> Result<Vec<u8>, i64> {
    let c = conn_of(n)?;
    let (op, tail) = match name { Some(s) => (GETXATTR, cstr(s)), None => (LISTXATTR, Vec::new()) };
    c.ask(op, c.id(n), &[&pack!(65536u32, 0u32), &tail]).map_err(no_xattr)
}
pub fn setxattr(n: &Node, name: &str, v: &[u8], flags: u32) -> i64 { conn_of(n).and_then(|c| c.ask(SETXATTR, c.id(n), &[&pack!(v.len() as u32, flags), &cstr(name), v])).map_err(no_xattr).err().unwrap_or(0) }
pub fn removexattr(n: &Node, name: &str) -> i64 { conn_of(n).and_then(|c| c.ask(REMOVEXATTR, c.id(n), &[&cstr(name)])).map_err(no_xattr).err().unwrap_or(0) }
