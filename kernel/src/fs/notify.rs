//! What happens to files, told to those who asked for it: inotify, dnotify
//! (fcntl F_NOTIFY) and fanotify.
//!
//! A *group* is what a program opened to be told; its *marks* say which file,
//! directory, mount or filesystem and which events. A file that is marked says
//! so in itself (`Node::watch`), and so a read or a write of any other costs one
//! look at a number.
use super::file::{self, FileKind, FileRef, OpenFile, POLLIN, POLLOUT};
use super::mount::Mnt;
use super::vfs::{Kind, Node};
use crate::sysctl::knobs;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering::Relaxed};
use spin::Mutex;

pub const ACCESS: u32 = 1;
pub const MODIFY: u32 = 2;
pub const ATTRIB: u32 = 4;
pub const CLOSE_WRITE: u32 = 8;
pub const CLOSE_NOWRITE: u32 = 0x10;
pub const OPEN: u32 = 0x20;
pub const MOVED_FROM: u32 = 0x40;
pub const MOVED_TO: u32 = 0x80;
pub const CREATE: u32 = 0x100;
pub const DELETE: u32 = 0x200;
pub const DELETE_SELF: u32 = 0x400;
pub const MOVE_SELF: u32 = 0x800;
pub const OPEN_EXEC: u32 = 0x1000;
pub const UNMOUNT: u32 = 0x2000;
const OVERFLOW: u32 = 0x4000;
const IGNORED: u32 = 0x8000;
pub const OPEN_PERM: u32 = 0x1_0000;
pub const ACCESS_PERM: u32 = 0x2_0000;
pub const EXEC_PERM: u32 = 0x4_0000;
pub const ON_CHILD: u32 = 0x0800_0000;
pub const RENAME: u32 = 0x1000_0000;
/// Not an event: somebody has a lease on the file (fs::owner).
pub const LEASED: u32 = 0x2000_0000;
pub const ISDIR: u32 = 0x4000_0000;
/// Something in a directory came, went or moved.
const DIRENT: u32 = CREATE | DELETE | MOVED_FROM | MOVED_TO | RENAME;
pub const PERM: u32 = OPEN_PERM | ACCESS_PERM | EXEC_PERM;

// flags of an inotify watch
const EXCL_UNLINK: u32 = 0x0400_0000;
pub const MASK_CREATE: u32 = 0x1000_0000;
pub const MASK_ADD: u32 = 0x2000_0000;
const ONESHOT: u32 = 0x8000_0000;

// flags of a fanotify group
pub const CONTENT: u32 = 4;
pub const PRE_CONTENT: u32 = 8;
pub const UNLIMITED_QUEUE: u32 = 0x10;
pub const UNLIMITED_MARKS: u32 = 0x20;
pub const REPORT_PIDFD: u32 = 0x80;
pub const REPORT_TID: u32 = 0x100;
pub const REPORT_FID: u32 = 0x200;
pub const REPORT_DIR: u32 = 0x400;
pub const REPORT_NAME: u32 = 0x800;
pub const REPORT_TARGET: u32 = 0x1000;
pub const REPORT_FD_ERROR: u32 = 0x2000;
pub const FID: u32 = REPORT_FID | REPORT_DIR | REPORT_NAME | REPORT_TARGET;
/// Made without CAP_SYS_ADMIN (not a flag of the call).
pub const UNPRIVILEGED: u32 = 1 << 31;
// of a mark
pub const SURVIVES: u32 = 0x40;
pub const EVICTABLE: u32 = 0x200;
pub const IGNORE_FLAGS: u32 = 0x400;

/// What is marked: a file by its number, a mount by its number, the
/// filesystem with a device number.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum On { Node(u64), Mnt(u64), Fs(u64) }

pub struct Mark {
    pub on: On,
    /// (it stays in memory as long as it is marked)
    node: Option<Arc<Node>>,
    mnt: Option<Weak<Mnt>>,
    pub mask: u32,
    pub ignored: u32,
    pub flags: u32,
}

#[derive(Clone)]
struct Object { node: Arc<Node>, from: Option<Arc<Node>>, mnt: Option<Arc<Mnt>>, path: String }

/// An event of fanotify: who did it, and the parts a group can ask for.
struct Told {
    pid: u32,
    obj: Option<Object>,
    /// the directory (and the name in it), the new one of a rename, the file itself
    dir: Option<(Arc<Node>, String)>,
    to: Option<(Arc<Node>, String)>,
    child: Option<Arc<Node>>,
    ask: Option<Arc<Asked>>,
}

struct Event { mask: u32, wd: i32, cookie: u32, name: String, fan: Option<Box<Told>> }

/// What a signal instead of an event needs (dnotify).
struct Dir { file: Weak<Mutex<OpenFile>>, fd: i32 }

enum Way { Inotify, Fan { flags: u32, open: u32 }, Signal(Dir) }

pub struct Group {
    way: Way,
    uid: u32,
    pub marks: BTreeMap<i32, Mark>,
    next: i32,
    queue: VecDeque<Event>,
    /// "some were lost" stands in the queue
    lost: bool,
    asked: Vec<(i32, Arc<Asked>)>,
    /// moves with each event
    count: u64,
}
pub type GroupRef = Arc<Mutex<Group>>;

/// Groups there are, and the marks by what they are on.
static GROUPS: Mutex<Vec<Weak<Mutex<Group>>>> = Mutex::new(Vec::new());
static TARGETS: Mutex<BTreeMap<On, Vec<(Weak<Mutex<Group>>, i32)>>> = Mutex::new(BTreeMap::new());
/// What marks of mounts and filesystems ask for, all together.
static WIDE: AtomicU32 = AtomicU32::new(0);
pub fn wide_any() -> bool { WIDE.load(Relaxed) != 0 }
static COOKIE: AtomicU32 = AtomicU32::new(0);
pub fn cookie() -> u32 { COOKIE.fetch_add(1, Relaxed).wrapping_add(1).max(1) }

fn address(g: &GroupRef) -> u64 { Arc::as_ptr(g) as *const u8 as u64 }

impl Mark {
    // (one of a whole mount is looked for only when somebody asks for the event: also to leave it out)
    fn wants(&self) -> u32 { self.mask & !(ONESHOT | EXCL_UNLINK) | if self.node.is_none() { self.ignored } else { 0 } | if self.ignored != 0 && self.flags & SURVIVES == 0 { MODIFY } else { 0 } }
}

/// The marks on `on` changed: what the file says about itself.
fn recount(on: On, node: Option<&Arc<Node>>) {
    let all: Vec<(GroupRef, i32)> = {
        let mut t = TARGETS.lock();
        let Some(v) = t.get_mut(&on) else { if let Some(n) = node { n.watch.fetch_and(LEASED, Relaxed); } return wide(); };
        v.retain(|(g, _)| g.strong_count() > 0);
        let all = v.iter().filter_map(|(g, wd)| Some((g.upgrade()?, *wd))).collect();
        if v.is_empty() { t.remove(&on); }
        all
    };
    let mask = all.iter().fold(0, |m, (g, wd)| m | g.lock().marks.get(wd).map_or(0, |k| k.wants()));
    if let Some(n) = node { let old = n.watch.load(Relaxed); n.watch.store(mask | old & LEASED, Relaxed); }
    if !matches!(on, On::Node(_)) { wide(); }
}
fn wide() {
    let all: Vec<(GroupRef, i32)> = TARGETS.lock().iter().filter(|(o, _)| !matches!(o, On::Node(_))).flat_map(|(_, v)| v.iter().filter_map(|(g, wd)| Some((g.upgrade()?, *wd)))).collect();
    WIDE.store(all.iter().fold(0, |m, (g, wd)| m | g.lock().marks.get(wd).map_or(0, |k| k.wants())), Relaxed);
}

impl Drop for Group {
    fn drop(&mut self) {
        for (_, a) in self.asked.drain(..) { a.answer(1); }
        for e in self.queue.drain(..) { if let Some(a) = e.fan.and_then(|t| t.ask) { a.answer(1); } }
        for m in core::mem::take(&mut self.marks).into_values() { recount(m.on, m.node.as_ref()); }
    }
}

fn new(way: Way) -> GroupRef {
    let uid = crate::proc::with_current(|p| p.uid);
    let g = Arc::new(Mutex::new(Group { way, uid, marks: BTreeMap::new(), next: 1, queue: VecDeque::new(), lost: false, asked: Vec::new(), count: 0 }));
    let mut v = GROUPS.lock();
    v.retain(|w| w.strong_count() > 0);
    v.push(Arc::downgrade(&g));
    g
}

/// How many groups of one kind, and marks of them, the caller has.
fn mine(fan: bool) -> (usize, usize) {
    let uid = crate::proc::with_current(|p| p.uid);
    let all: Vec<GroupRef> = GROUPS.lock().iter().filter_map(|w| w.upgrade()).collect();
    all.iter().fold((0, 0), |n, g| { let g = g.lock(); let same = g.uid == uid && match g.way { Way::Inotify => !fan, Way::Fan { .. } => fan, _ => false }; if same { (n.0 + 1, n.1 + g.marks.len()) } else { n } })
}

impl Group {
    fn is_fan(&self) -> bool { matches!(self.way, Way::Fan { .. }) }
    pub fn fan_flags(&self) -> u32 { if let Way::Fan { flags, .. } = self.way { flags } else { 0 } }
    pub fn is_empty(&self) -> bool { self.queue.is_empty() }
    pub fn count(&self) -> u64 { self.count }
    fn limit(&self) -> usize {
        match self.way {
            Way::Fan { flags, .. } if flags & UNLIMITED_QUEUE != 0 => usize::MAX,
            Way::Fan { .. } => knobs::FANOTIFY_EVENTS.get() as usize,
            _ => knobs::INOTIFY_EVENTS.get() as usize,
        }
    }
    fn push(&mut self, e: Event) {
        self.count += 1;
        // the same once more tells nothing new
        if e.fan.is_none() {
            if self.queue.back().is_some_and(|l| (l.mask, l.wd) == (e.mask, e.wd) && l.name == e.name) { return; }
        } else if let Some(old) = self.queue.iter_mut().rev().take(128).find(|l| merges(l, &e)) { old.mask |= e.mask; return; }
        if self.queue.len() >= self.limit() {
            if let Some(a) = e.fan.and_then(|t| t.ask) { a.answer(1); }
            if !self.lost {
                self.lost = true;
                let fan = self.is_fan().then(|| Box::new(Told { pid: 0, obj: None, dir: None, to: None, child: None, ask: None }));
                self.queue.push_back(Event { mask: OVERFLOW, wd: -1, cookie: 0, name: String::new(), fan });
            }
            return;
        }
        self.queue.push_back(e);
    }
    /// A watch of inotify is gone, which is an event as well.
    fn drop_mark(&mut self, wd: i32) -> Option<Mark> {
        let m = self.marks.remove(&wd)?;
        if matches!(self.way, Way::Inotify) { self.push(Event { mask: IGNORED, wd, cookie: 0, name: String::new(), fan: None }); }
        Some(m)
    }
}

/// Two events of fanotify that can be told as one: of the same file, by the
/// same process.
fn merges(a: &Event, b: &Event) -> bool {
    let (Some(x), Some(y)) = (&a.fan, &b.fan) else { return false };
    if x.ask.is_some() || y.ask.is_some() || a.mask & OVERFLOW != 0 || x.pid != y.pid || (a.mask ^ b.mask) & ISDIR != 0 || (a.mask | b.mask) & RENAME != 0 { return false; }
    let node = |a: &Option<Arc<Node>>, b: &Option<Arc<Node>>| match (a, b) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(a, b), _ => false };
    let obj = match (&x.obj, &y.obj) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(&a.node, &b.node) && a.path == b.path, _ => false };
    let dir = match (&x.dir, &y.dir) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(&a.0, &b.0) && a.1 == b.1, _ => false };
    obj && dir && node(&x.child, &y.child)
}

/// A file as an event sees it: the directory it was opened in, by which name,
/// and on which mount (None: that of "/").
#[derive(Clone, Copy)]
pub struct What<'a> { pub node: &'a Arc<Node>, pub from: Option<&'a Arc<Node>>, pub path: &'a str, pub mnt: Option<&'a Arc<Mnt>> }

impl OpenFile {
    pub fn what(&self) -> Option<What<'_>> {
        if self.quiet || self.flags & file::O_PATH != 0 { return None; }
        let node = match &self.kind { FileKind::Node(n) => n, _ => &self.fifo.as_ref()?.0 };
        Some(What { node, from: self.from.as_ref(), path: &self.path, mnt: self.mount() })
    }
}

/// The same, kept: whoever is told may look at the open file, which must not be locked.
pub struct Kept { node: Arc<Node>, from: Option<Arc<Node>>, path: String, mnt: Option<Arc<Mnt>> }
impl Kept {
    /// (None: nobody wants to know)
    pub fn new(mask: u32, f: &OpenFile) -> Option<Kept> {
        let w = f.what().filter(|w| wanted(mask, w.node, w.from))?;
        Some(Kept { node: w.node.clone(), from: w.from.cloned(), path: String::from(w.path), mnt: w.mnt.cloned() })
    }
    pub fn what(&self) -> What<'_> { What { node: &self.node, from: self.from.as_ref(), path: &self.path, mnt: self.mnt.as_ref() } }
}
/// This happened to an open file.
#[inline]
pub fn of(mask: u32, f: &file::FileRef) { let k = Kept::new(mask, &f.lock()); if let Some(k) = k { file(mask, k.what()); } }

/// Does anybody want to know that this happened to the file?
#[inline]
pub fn wanted(mask: u32, node: &Node, from: Option<&Arc<Node>>) -> bool {
    (node.watch.load(Relaxed) | from.map_or(0, |d| d.watch.load(Relaxed)) | WIDE.load(Relaxed)) & mask != 0
}

/// The file was opened, read, changed, closed.
#[inline]
pub fn file(mask: u32, w: What) { if wanted(mask, w.node, w.from) { tell(mask, w, None, None, 0); } }

/// `name` came into the directory, or went.
pub fn entry(mask: u32, dir: &Arc<Node>, name: &str, child: &Arc<Node>, cookie: u32) {
    if wanted(mask, dir, None) { tell(mask, What { node: dir, from: None, path: "", mnt: None }, Some((name, child)), None, cookie); }
}

/// To the file itself: its attributes, its removal.
pub fn itself(mask: u32, node: &Arc<Node>) {
    if wanted(mask, node, None) { tell(mask, What { node, from: None, path: "", mnt: None }, None, None, 0); }
}

/// The file at `name` of `dir` got other attributes.
pub fn attributes(node: &Arc<Node>, dir: Option<&Arc<Node>>, name: &str, mask: u32) { file(mask, What { node, from: dir, path: name, mnt: None }); }

/// A file (or directory) got another name; `gone`: what had that one before.
pub fn moved(from: (&Arc<Node>, &str), to: (&Arc<Node>, &str), node: &Arc<Node>, gone: Option<&Arc<Node>>) {
    let c = cookie();
    if WIDE.load(Relaxed) & RENAME != 0 || (from.0.watch.load(Relaxed) | to.0.watch.load(Relaxed)) & RENAME != 0 {
        tell(RENAME, What { node: from.0, from: None, path: "", mnt: None }, Some((from.1, node)), Some(to), 0);
    }
    entry(MOVED_FROM, from.0, from.1, node, c);
    entry(MOVED_TO, to.0, to.1, node, c);
    if let Some(g) = gone { itself(ATTRIB, g); ended(g); }
    itself(MOVE_SELF, node);
}

/// A name of the file was removed: when it was the last and nobody has it open,
/// that is its end, and that of the marks on it.
pub fn ended(node: &Arc<Node>) {
    if node.watch.load(Relaxed) & !LEASED == 0 && WIDE.load(Relaxed) & DELETE_SELF == 0 { return; }
    if node.open[1].load(Relaxed) != 0 || node.inner.lock().nlink != 0 { return; }
    itself(DELETE_SELF, node);
    unmark(On::Node(node.ino));
}

/// All marks on something go.
fn unmark(on: On) {
    let Some(v) = TARGETS.lock().remove(&on) else { return };
    for (g, wd) in v {
        let Some(g) = g.upgrade() else { continue };
        let m = g.lock().drop_mark(wd);
        if let Some(n) = m.and_then(|m| m.node) { n.watch.fetch_and(LEASED, Relaxed); }
        crate::proc::tell(address(&g));
    }
}

/// The filesystem of these files is no longer mounted.
pub fn unmounted(is: impl Fn(&Node) -> bool) {
    let all: Vec<GroupRef> = GROUPS.lock().iter().filter_map(|w| w.upgrade()).collect();
    for g in all {
        let gone: Vec<(i32, On, bool)> = g.lock().marks.iter().filter(|(_, m)| m.node.as_ref().is_some_and(|n| is(n))).map(|(wd, m)| (*wd, m.on, true)).collect();
        for (wd, on, _) in &gone {
            { let mut g = g.lock(); if matches!(g.way, Way::Inotify) { g.push(Event { mask: UNMOUNT, wd: *wd, cookie: 0, name: String::new(), fan: None }); } }
            if let Some(v) = TARGETS.lock().get_mut(on) { v.retain(|(w, k)| *k != *wd || !core::ptr::eq(w.as_ptr(), Arc::as_ptr(&g))); }
            let m = g.lock().drop_mark(*wd);
            if let Some(m) = m { recount(m.on, m.node.as_ref()); }
        }
        if !gone.is_empty() { crate::proc::tell(address(&g)); }
    }
}

/// Caches are emptied (/proc/sys/vm/drop_caches): marks that do not keep their
/// file in memory go with it.
pub fn evict() {
    let all: Vec<GroupRef> = GROUPS.lock().iter().filter_map(|w| w.upgrade()).collect();
    for g in all {
        let gone: Vec<i32> = g.lock().marks.iter().filter(|(_, m)| m.flags & EVICTABLE != 0 && m.node.as_ref().is_some_and(|n| n.open[1].load(Relaxed) == 0)).map(|(wd, _)| *wd).collect();
        for wd in gone { let m = g.lock().drop_mark(wd); if let Some(m) = m { forget(&g, wd, &m); } }
    }
}

/// The name `node` has in `dir`: most often the last of `path`.
fn name_in(dir: &Arc<Node>, node: &Arc<Node>, path: &str) -> Option<String> {
    let last = path.rsplit('/').next().unwrap_or("");
    let g = dir.inner.lock();
    let Kind::Dir(m) = &g.kind else { return None };
    if m.get(last).is_some_and(|n| Arc::ptr_eq(n, node)) { return Some(String::from(last)); }
    m.iter().find(|(_, n)| Arc::ptr_eq(n, node)).map(|(k, _)| k.clone())
}

#[derive(Clone, Copy, PartialEq)]
enum Rel { Parent, Own, Second, Wide }

fn tell(mask: u32, w: What, entry: Option<(&str, &Arc<Node>)>, to: Option<(&Arc<Node>, &str)>, cookie: u32) {
    let object = entry.map_or(w.node, |e| e.1);
    let mask = mask | if object.is_dir() { ISDIR } else { 0 };
    let mut hits: Vec<(GroupRef, Vec<(i32, Rel)>)> = Vec::new();
    {
        let mut on: Vec<(On, Rel)> = Vec::new();
        if let (Some(d), None) = (w.from, entry) { on.push((On::Node(d.ino), Rel::Parent)); }
        on.push((On::Node(w.node.ino), Rel::Own));
        if let Some((d, _)) = to { if d.ino != w.node.ino { on.push((On::Node(d.ino), Rel::Second)); } }
        if WIDE.load(Relaxed) & mask != 0 {
            if entry.is_none() && !w.path.is_empty() { on.push((On::Mnt(w.mnt.map_or_else(|| super::mount::global_root().mnt.id, |m| m.id)), Rel::Wide)); }
            on.push((On::Fs(crate::syscall::fs::dev_of(w.node)), Rel::Wide));
        }
        let t = TARGETS.lock();
        for (on, rel) in on {
            for (g, wd) in t.get(&on).into_iter().flatten() {
                let Some(g) = g.upgrade() else { continue };
                match hits.iter_mut().find(|h| Arc::ptr_eq(&h.0, &g)) { Some(h) => h.1.push((*wd, rel)), None => hits.push((g, alloc::vec![(*wd, rel)])) }
            }
        }
    }
    for (g, marks) in hits {
        let (way, before) = { let g = g.lock(); (match g.way { Way::Inotify => 0, Way::Fan { .. } => 1, Way::Signal(_) => 2 }, g.count) };
        match way {
            // (F_NOTIFY tells of other names in the directory, not of what leaves it)
            2 if mask & RENAME != 0 && to.is_some_and(|t| !Arc::ptr_eq(t.0, w.node)) => {}
            0 | 2 => for (wd, rel) in marks { inotify(&g, wd, rel, mask, &w, entry, cookie); },
            _ => {
                if mask & MODIFY != 0 {
                    let mut g = g.lock();
                    for (wd, _) in &marks { if let Some(m) = g.marks.get_mut(wd) { if m.flags & SURVIVES == 0 { m.ignored = 0; } } }
                }
                if let Some(e) = fan_event(&g, &marks, mask, &w, entry, to) { g.lock().push(e); }
            }
        }
        if g.lock().count != before { crate::proc::tell(address(&g)); }
    }
}

fn inotify(g: &GroupRef, wd: i32, rel: Rel, mask: u32, w: &What, entry: Option<(&str, &Arc<Node>)>, cookie: u32) {
    let asked = match g.lock().marks.get(&wd) { Some(m) => m.mask, None => return };
    // (inotify and dnotify are told one thing at a time, and nothing of programs)
    let mask = mask & (0xfff | ISDIR | UNMOUNT | RENAME);
    if asked & mask & (0xfff | RENAME) == 0 { return; }
    let name = match (rel, entry) {
        (_, Some((n, _))) => String::from(n),
        (Rel::Parent, None) => match name_in(w.from.unwrap(), w.node, w.path) {
            Some(n) => n,
            None if asked & EXCL_UNLINK != 0 => return,
            None => String::from(w.path.rsplit('/').next().unwrap_or("")),
        },
        _ => String::new(),
    };
    let mut l = g.lock();
    if let Way::Signal(d) = &l.way {
        let (f, fd) = (d.file.upgrade(), d.fd);
        drop(l);
        if let Some(f) = f { super::owner::directory_changed(&f, fd); }
        if asked & ONESHOT != 0 { let m = g.lock().marks.remove(&wd); if let Some(m) = m { recount(m.on, m.node.as_ref()); } }
        return;
    }
    // (a directory that goes or moves is not called one here, for historical reasons)
    let shown = if mask & (DELETE_SELF | MOVE_SELF) != 0 { mask & !ISDIR } else { mask };
    l.push(Event { mask: shown & (asked | ISDIR | UNMOUNT), wd, cookie, name, fan: None });
    if asked & ONESHOT != 0 {
        let m = l.drop_mark(wd);
        drop(l);
        if let Some(m) = m { forget(g, wd, &m); }
    }
}

fn forget(g: &GroupRef, wd: i32, m: &Mark) {
    if let Some(v) = TARGETS.lock().get_mut(&m.on) { v.retain(|(x, k)| *k != wd || !core::ptr::eq(x.as_ptr(), Arc::as_ptr(g))); }
    recount(m.on, m.node.as_ref());
}

/// What of `mask` a group of fanotify wants by these marks of it.
fn asked_for(g: &Group, marks: &[(i32, Rel)], mask: u32, w: &What, entry: bool) -> u32 {
    let flags = g.fan_flags();
    let dir = mask & ISDIR != 0;
    if flags & FID == 0 {
        if entry || w.path.is_empty() { return 0; }
        if !matches!(w.node.inner.lock().kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_)) { return 0; }
    } else if flags & REPORT_FID == 0 && !entry && w.from.is_none() && !dir { return 0; }
    let applies = |m: u32, rel: Rel| (!dir || m & ISDIR != 0) && (rel != Rel::Parent || m & ON_CHILD != 0);
    let (mut want, mut not) = (0, 0);
    for (wd, rel) in marks {
        let Some(m) = g.marks.get(wd) else { continue };
        let ign = if m.ignored == 0 || m.flags & IGNORE_FLAGS != 0 { m.ignored } else { m.ignored | ISDIR | m.mask & ON_CHILD };
        if applies(ign, *rel) { not |= ign & !(ISDIR | ON_CHILD); }
        if applies(m.mask, *rel) { want |= m.mask; }
    }
    let got = mask & want & !not;
    if got & !(ISDIR | ON_CHILD) == 0 { 0 } else if flags & FID == 0 { got & !(ISDIR | ON_CHILD) } else { got & !ON_CHILD }
}

fn fan_event(g: &GroupRef, marks: &[(i32, Rel)], mask: u32, w: &What, entry: Option<(&str, &Arc<Node>)>, to: Option<(&Arc<Node>, &str)>) -> Option<Event> {
    let (got, flags) = { let g = g.lock(); (asked_for(&g, marks, mask, w, entry.is_some()), g.fan_flags()) };
    if got == 0 { return None; }
    let pid = who(flags);
    let mut t = Told { pid, obj: None, dir: None, to: None, child: None, ask: None };
    if flags & FID == 0 {
        t.obj = Some(Object { node: w.node.clone(), from: w.from.cloned(), mnt: w.mnt.cloned(), path: String::from(w.path) });
        return Some(Event { mask: got, wd: 0, cookie: 0, name: String::new(), fan: Some(Box::new(t)) });
    }
    let dirent = entry.is_some();
    let object = entry.map_or(w.node, |e| e.1);
    let ondir = mask & ISDIR != 0;
    // the file itself; for something in a directory that one, unless asked otherwise
    let id = if dirent && flags & REPORT_TARGET == 0 { w.node } else { object };
    let dir = if dirent { Some(w.node) } else if ondir { Some(w.node) } else { w.from };
    match dir {
        Some(d) if flags & REPORT_DIR != 0 => {
            let more = flags & REPORT_FID != 0 && !Arc::ptr_eq(id, d) && (!ondir || dirent);
            let name = if flags & REPORT_NAME == 0 { String::new() } else if let Some((n, _)) = entry { String::from(n) } else if ondir { String::from(".") } else {
                name_in(d, w.node, w.path).unwrap_or_else(|| String::from(w.path.rsplit('/').next().unwrap_or("")))
            };
            t.dir = Some((d.clone(), name));
            if more { t.child = Some(id.clone()); }
            if let (Some((d2, n2)), true) = (to, got & RENAME != 0) {
                let of = |r: Rel| marks.iter().any(|m| m.1 == r || m.1 == Rel::Wide);
                if of(Rel::Second) || Arc::ptr_eq(d2, d) { t.to = Some((d2.clone(), String::from(n2))); }
                if !of(Rel::Own) { t.dir = None; }
            }
        }
        _ => t.child = Some(id.clone()),
    }
    Some(Event { mask: got, wd: 0, cookie: 0, name: String::new(), fan: Some(Box::new(t)) })
}

fn who(flags: u32) -> u32 {
    let pid = crate::proc::current_pid();
    // (told of from a place that has the table of tasks: then the number of the thread)
    if flags & REPORT_TID != 0 { pid } else { crate::swift::patient(&crate::proc::PROCS).and_then(|g| g.get(&pid).map(|p| p.tgid)).unwrap_or(pid) }
}

// ------------------------------------------------------------ asking first

/// Somebody waits to be allowed something.
pub struct Asked { answer: AtomicU32 }
impl Asked {
    pub fn new() -> Arc<Asked> { Arc::new(Asked { answer: AtomicU32::new(0) }) }
    pub fn answer(&self, a: u32) { self.answer.store(a, Relaxed); crate::proc::tell(self as *const Asked as u64); }
}
impl super::devfile::DevFile for Asked {
    fn label(&self) -> String { String::from("anon_inode:[fanotify]") }
    fn poll(&self) -> u16 { if self.answer.load(Relaxed) != 0 { POLLIN } else { 0 } }
    fn stamp(&self) -> Option<u64> { Some(self as *const Asked as u64) }
}

/// What a task is waiting to be allowed: what, who said yes, and who is asked.
struct Waiting { mask: u32, ino: u64, yes: Vec<usize>, now: Option<(usize, Arc<Asked>)> }
static WAITING: Mutex<BTreeMap<u32, Waiting>> = Mutex::new(BTreeMap::new());

/// May the caller do this? Err(None): no. Err(Some): it has to wait for the
/// answer, and ask again then.
pub fn permission(mask: u32, w: What) -> Result<(), Option<crate::proc::Block>> {
    if !wanted(mask, w.node, w.from) { return Ok(()); }
    let me = crate::proc::current_pid();
    let mask = mask | if w.node.is_dir() { ISDIR } else { 0 };
    let mut groups: Vec<(GroupRef, Vec<(i32, Rel)>)> = Vec::new();
    {
        let t = TARGETS.lock();
        let on = [w.from.map(|d| (On::Node(d.ino), Rel::Parent)), Some((On::Node(w.node.ino), Rel::Own)), Some((On::Mnt(w.mnt.map_or_else(|| super::mount::global_root().mnt.id, |m| m.id)), Rel::Wide)), Some((On::Fs(crate::syscall::fs::dev_of(w.node)), Rel::Wide))];
        for (on, rel) in on.into_iter().flatten() {
            for (g, wd) in t.get(&on).into_iter().flatten() {
                let Some(g) = g.upgrade() else { continue };
                match groups.iter_mut().find(|h| Arc::ptr_eq(&h.0, &g)) { Some(h) => h.1.push((*wd, rel)), None => groups.push((g, alloc::vec![(*wd, rel)])) }
            }
        }
    }
    groups.retain(|(g, m)| { let g = g.lock(); g.is_fan() && asked_for(&g, m, mask, &w, false) != 0 });
    if groups.is_empty() { WAITING.lock().remove(&me); return Ok(()); }
    // those who may change the contents before they are read come first
    groups.sort_by_key(|(g, _)| core::cmp::Reverse(g.lock().fan_flags() & (CONTENT | PRE_CONTENT)));
    let mut all = WAITING.lock();
    if all.get(&me).is_none_or(|x| x.mask != mask || x.ino != w.node.ino) {
        let live: Vec<u32> = all.keys().copied().filter(|p| !crate::proc::exists(*p)).collect();
        for p in live { all.remove(&p); }
        all.insert(me, Waiting { mask, ino: w.node.ino, yes: Vec::new(), now: None });
    }
    let x = all.get_mut(&me).unwrap();
    let wait = |a: &Arc<Asked>| Err(Some(crate::proc::Block::Files(alloc::vec![(file::new_file(FileKind::Dev(a.clone()), file::O_RDONLY, ""), POLLIN)], 0)));
    if let Some((g, a)) = &x.now {
        match a.answer.load(Relaxed) { 0 => return wait(a), 1 => { x.yes.push(*g); x.now = None; } _ => { all.remove(&me); return Err(None); } }
    }
    for (g, m) in &groups {
        if x.yes.contains(&(address(g) as usize)) { continue; }
        let a = Asked::new();
        x.now = Some((address(g) as usize, a.clone()));
        if let Some(mut e) = fan_event(g, m, mask, &w, None, None) {
            if let Some(t) = &mut e.fan { t.ask = Some(a.clone()); }
            g.lock().push(e);
            crate::proc::tell(address(g));
        }
        return wait(&a);
    }
    all.remove(&me);
    Ok(())
}

// ------------------------------------------------------------ the files of the groups

pub fn new_inotify() -> Result<GroupRef, i64> {
    if mine(false).0 as i64 >= knobs::INOTIFY_INSTANCES.get() { return Err(-24); }
    Ok(new(Way::Inotify))
}

/// inotify_add_watch
pub fn watch(g: &GroupRef, node: &Arc<Node>, mask: u32) -> i64 {
    let on = On::Node(node.ino);
    let keep = mask & (0xfff | UNMOUNT | EXCL_UNLINK | ONESHOT);
    let old = { let mut l = g.lock(); l.marks.iter_mut().find(|(_, m)| m.on == on).map(|(wd, m)| {
        if mask & MASK_CREATE == 0 { m.mask = if mask & MASK_ADD != 0 { m.mask | keep } else { keep }; }
        *wd
    }) };
    if let Some(wd) = old {
        if mask & MASK_CREATE != 0 { return -17; }
        recount(on, Some(node));
        return wd as i64;
    }
    if mine(false).1 as i64 >= knobs::INOTIFY_WATCHES.get() { return -28; }
    add(g, Mark { on, node: Some(node.clone()), mnt: None, mask: keep, ignored: 0, flags: 0 }) as i64
}

fn add(g: &GroupRef, m: Mark) -> i32 {
    let (on, node) = (m.on, m.node.clone());
    let wd = { let mut l = g.lock(); let wd = l.next; l.next += 1; l.marks.insert(wd, m); wd };
    TARGETS.lock().entry(on).or_default().push((Arc::downgrade(g), wd));
    recount(on, node.as_ref());
    wd
}

/// inotify_rm_watch
pub fn unwatch(g: &GroupRef, wd: i32) -> i64 {
    let Some(m) = g.lock().drop_mark(wd) else { return -22 };
    forget(g, wd, &m);
    crate::proc::tell(address(g));
    0
}

/// Whole events, as many as fit.
pub fn read_inotify(g: &GroupRef, buf: &mut [u8]) -> i64 {
    let mut l = g.lock();
    let mut n = 0;
    while let Some(e) = l.queue.front() {
        // struct inotify_event { int wd; u32 mask, cookie, len; char name[len]; }
        let nl = if e.name.is_empty() { 0 } else { (e.name.len() + 1 + 15) & !15 };
        if n + 16 + nl > buf.len() { if n == 0 { return -22; } break; }
        for (i, v) in [e.wd as u32, e.mask, e.cookie, nl as u32].into_iter().enumerate() { buf[n + i * 4..n + i * 4 + 4].copy_from_slice(&v.to_le_bytes()); }
        buf[n + 16..n + 16 + nl].fill(0);
        buf[n + 16..n + 16 + e.name.len()].copy_from_slice(e.name.as_bytes());
        n += 16 + nl;
        if e.mask & OVERFLOW != 0 { l.lost = false; }
        l.queue.pop_front();
    }
    n as i64
}

/// Bytes to read (FIONREAD).
pub fn pending(g: &GroupRef) -> usize { g.lock().queue.iter().map(|e| if e.fan.is_some() { 24 } else { 16 + if e.name.is_empty() { 0 } else { (e.name.len() + 16) & !15 } }).sum() }

/// /proc/PID/fdinfo
pub fn show(g: &GroupRef, out: &mut String) {
    use core::fmt::Write;
    let g = g.lock();
    if let Way::Fan { flags, open } = g.way { let _ = writeln!(out, "fanotify flags:{:x} event-flags:{:x}", flags & !UNPRIVILEGED, open); }
    let fan = g.is_fan();
    for (wd, m) in &g.marks {
        let (what, tail) = match (m.on, &m.node) {
            (On::Node(_), Some(n)) => {
                let (t, h) = super::handle::of(n);
                let dev = crate::syscall::fs::dev_of(n);
                let mut s = alloc::format!(" fhandle-bytes:{:x} fhandle-type:{:x} f_handle:", h.len(), t);
                for b in h { let _ = write!(s, "{:02x}", b); }
                (alloc::format!("ino:{:x} sdev:{:x}", n.number(&n.inner.lock()), dev), s)
            }
            (On::Mnt(id), _) if m.mnt.as_ref().is_some_and(|m| m.strong_count() > 0) => (alloc::format!("mnt_id:{:x}", id), String::new()),
            (On::Fs(d), _) => (alloc::format!("sdev:{:x}", d), String::new()),
            _ => continue,
        };
        if fan { let _ = writeln!(out, "fanotify {} mflags:{:x} mask:{:x} ignored_mask:{:x}{}", what, m.flags, m.mask, m.ignored, tail); }
        else { let _ = writeln!(out, "inotify wd:{:x} {} mask:{:x} ignored_mask:0{}", wd, what, m.mask, tail); }
    }
}

/// F_NOTIFY: a signal when something in the directory `f` changes; the marks go
/// with the file.
pub fn directory(f: &FileRef, fd: i32, node: &Arc<Node>, arg: u32) -> i64 {
    // DN_ACCESS, MODIFY, CREATE, DELETE, RENAME, ATTRIB; MULTISHOT
    let mut mask = 0;
    for (bit, m) in [(1, ACCESS), (2, MODIFY), (4, CREATE), (8, DELETE), (16, RENAME), (32, ATTRIB)] { if arg & bit != 0 { mask |= m; } }
    if mask == 0 { f.lock().told = None; return 0; }
    if arg & 1 << 31 == 0 { mask |= ONESHOT; }
    let g = new(Way::Signal(Dir { file: Arc::downgrade(f), fd }));
    // (asked again, the two are one)
    let old = f.lock().told.take();
    if let Some(m) = old.as_ref().and_then(|o| o.lock().marks.values().next().map(|m| m.mask)) { mask |= m & !ONESHOT; if m & ONESHOT == 0 { mask &= !ONESHOT; } }
    drop(old);
    add(&g, Mark { on: On::Node(node.ino), node: Some(node.clone()), mnt: None, mask, ignored: 0, flags: 0 });
    f.lock().told = Some(g);
    0
}

// ------------------------------------------------------------ fanotify

/// What fanotify_init opens.
pub struct Fan(pub GroupRef);

pub fn new_fan(flags: u32, open: u32) -> Result<Fan, i64> {
    if flags & UNLIMITED_MARKS == 0 && mine(true).0 as i64 >= knobs::FANOTIFY_GROUPS.get() { return Err(-24); }
    Ok(Fan(new(Way::Fan { flags, open })))
}

/// What a mark is on, and how it is changed.
pub struct Change<'a> { pub on: On, pub node: Option<&'a Arc<Node>>, pub mnt: Option<&'a Arc<Mnt>>, pub mask: u32, /** to the events not wanted */ pub ignore: bool, pub flags: u32, pub keep: u32 }

pub fn mark_add(g: &GroupRef, c: Change) -> i64 {
    let had = {
        let mut l = g.lock();
        match l.marks.values_mut().find(|m| m.on == c.on) {
            Some(m) => {
                if c.ignore && m.ignored != 0 && (m.flags ^ c.flags) & IGNORE_FLAGS != 0 && m.flags & IGNORE_FLAGS != 0 { return -17; }
                if c.flags & EVICTABLE != 0 && m.flags & EVICTABLE == 0 { return -17; }
                if c.ignore { m.ignored |= c.mask; m.flags |= c.flags & (SURVIVES | IGNORE_FLAGS); } else { m.mask |= c.mask; }
                if c.flags & EVICTABLE == 0 { m.flags &= !EVICTABLE; }
                true
            }
            None => false,
        }
    };
    if had { recount(c.on, c.node); return 0; }
    if g.lock().fan_flags() & UNLIMITED_MARKS == 0 && mine(true).1 as i64 >= knobs::FANOTIFY_MARKS.get() { return -28; }
    let (mask, ignored) = if c.ignore { (0, c.mask) } else { (c.mask, 0) };
    add(g, Mark { on: c.on, node: c.node.cloned(), mnt: c.mnt.map(Arc::downgrade), mask, ignored, flags: c.flags & (EVICTABLE | if c.ignore { SURVIVES | IGNORE_FLAGS } else { 0 }) });
    0
}

pub fn mark_remove(g: &GroupRef, c: Change) -> i64 {
    let gone = {
        let mut l = g.lock();
        let Some((wd, m)) = l.marks.iter_mut().find(|(_, m)| m.on == c.on) else { return -2 };
        if c.ignore { m.ignored &= !c.mask; } else { m.mask &= !c.mask; }
        // (what is left of flags alone is nothing)
        let empty = m.mask & !c.keep == 0 && m.ignored & !c.keep == 0;
        let wd = *wd;
        if empty { l.marks.remove(&wd).map(|m| (wd, m)) } else { None }
    };
    match gone { Some((wd, m)) => forget(g, wd, &m), None => recount(c.on, c.node) }
    0
}

/// All marks of one sort.
pub fn mark_flush(g: &GroupRef, like: On) {
    let v: Vec<i32> = g.lock().marks.iter().filter(|(_, m)| core::mem::discriminant(&m.on) == core::mem::discriminant(&like)).map(|(w, _)| *w).collect();
    for wd in v { let m = g.lock().marks.remove(&wd); if let Some(m) = m { forget(g, wd, &m); } }
}

impl super::devfile::DevFile for Fan {
    fn label(&self) -> String { String::from("anon_inode:[fanotify]") }
    fn any(&self) -> Option<&dyn core::any::Any> { Some(self) }
    fn poll(&self) -> u16 { (if self.0.lock().queue.is_empty() { 0 } else { POLLIN }) | if self.0.lock().asked.is_empty() { 0 } else { POLLOUT } }
    fn edge(&self) -> u64 { self.0.lock().count }
    fn stamp(&self) -> Option<u64> { Some(address(&self.0)) }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        if req != 0x541B { return -25; }
        crate::syscall::put(arg, pending(&self.0) as i32).map_or_else(|e| e, |_| 0)
    }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let (flags, open) = match self.0.lock().way { Way::Fan { flags, open } => (flags, open), _ => return -22 };
        let mut n = 0;
        loop {
            let e = { let mut g = self.0.lock(); let Some(e) = g.queue.pop_front() else { break }; if e.mask & OVERFLOW != 0 { g.lost = false; } e };
            let t = e.fan.as_ref().unwrap();
            let mut more: Vec<u8> = Vec::new();
            if flags & FID != 0 && e.mask & OVERFLOW == 0 { records(&mut more, flags, &e, t); }
            let len = 24 + more.len() + if flags & REPORT_PIDFD != 0 { 8 } else { 0 };
            if n + len > buf.len() {
                self.0.lock().queue.push_front(e);
                if n == 0 { return -22; }
                break;
            }
            let mut fd = -1i32;
            if let Some(o) = &t.obj {
                let r = open_object(o, open);
                if r < 0 {
                    if let Some(a) = &t.ask { a.answer(2); }
                    if flags & REPORT_FD_ERROR != 0 { fd = r as i32; } else if n == 0 { return r; } else { continue; }
                } else { fd = r as i32; }
            } else if e.mask & OVERFLOW != 0 && flags & REPORT_FD_ERROR != 0 { fd = -9; }
            if let Some(a) = &t.ask { self.0.lock().asked.push((fd, a.clone())); }
            // (an ordinary user is not told who it was, except itself)
            let mine = crate::proc::with_current(|p| p.tgid);
            let pid = if flags & UNPRIVILEGED != 0 && t.pid != mine { 0 } else { crate::proc::ns::show(t.pid) };
            if flags & REPORT_PIDFD != 0 {
                let p = if t.pid == 0 || crate::proc::ns::show(t.pid) == 0 { if flags & REPORT_FD_ERROR != 0 { -3 } else { -1 } } else { match crate::syscall::pidfd::open(t.pid, false) { p if p >= 0 => p as i32, _ => -1 } };
                more.extend_from_slice(&[4, 0, 8, 0]);
                more.extend_from_slice(&p.to_le_bytes());
            }
            let mut h = [0u8; 24];
            h[..4].copy_from_slice(&(len as u32).to_le_bytes());
            h[4] = 3;
            h[6] = 24;
            h[8..16].copy_from_slice(&(e.mask as u64).to_le_bytes());
            h[16..20].copy_from_slice(&fd.to_le_bytes());
            h[20..24].copy_from_slice(&pid.to_le_bytes());
            buf[n..n + 24].copy_from_slice(&h);
            buf[n + 24..n + len].copy_from_slice(&more);
            n += len;
        }
        if n == 0 { -11 } else { n as i64 }
    }
    /// The answers: struct fanotify_response { s32 fd; u32 response; }
    fn write(&self, data: &[u8]) -> i64 {
        if data.len() < 8 { return -22; }
        let fd = i32::from_le_bytes(data[..4].try_into().unwrap());
        let r = u32::from_le_bytes(data[4..8].try_into().unwrap());
        let flags = self.0.lock().fan_flags();
        if r & !0x33 != 0 || !matches!(r & 3, 1 | 2) || r & 0x10 != 0 && flags & 0x40 == 0 { return -22; }
        let a = { let mut g = self.0.lock(); let i = g.asked.iter().position(|(x, _)| *x == fd); i.map(|i| g.asked.remove(i).1) };
        // (an answer with more to say, about nobody, is asked whether it is known)
        if fd == -1 && r & 0x20 != 0 { return data.len() as i64; }
        match a { Some(a) => { a.answer(r & 3); data.len() as i64 } None => -2 }
    }
}

/// The file of an event, opened for the one who is told; what is done with it
/// is told to nobody.
fn open_object(o: &Object, flags: u32) -> i64 {
    let writes = flags & file::O_ACCMODE != file::O_RDONLY;
    if writes && o.node.is_dir() { return -21; }
    if writes && o.mnt.as_ref().is_some_and(|m| m.ro()) { return -30; }
    if !o.node.is_dir() { super::vfs::ensure(&o.node); }
    let f = file::open_node(o.node.clone(), o.path.clone(), flags & !file::O_CLOEXEC);
    { let mut g = f.lock(); g.mnt = o.mnt.clone(); g.from = o.from.clone(); g.quiet = true; }
    crate::syscall::alloc_fd(f, flags & file::O_CLOEXEC != 0)
}

/// The records after an event that names files by handles.
fn records(out: &mut Vec<u8>, flags: u32, e: &Event, t: &Told) {
    let mut one = |kind: u8, n: &Arc<Node>, name: Option<&str>| {
        let at = out.len();
        out.extend_from_slice(&[kind, 0, 0, 0]);
        for x in super::handle::fsid(n) { out.extend_from_slice(&x.to_le_bytes()); }
        let (ty, h) = super::handle::of(n);
        out.extend_from_slice(&(h.len() as u32).to_le_bytes());
        out.extend_from_slice(&(ty as u32).to_le_bytes());
        out.extend_from_slice(&h);
        if let Some(s) = name { out.extend_from_slice(s.as_bytes()); out.push(0); }
        while out.len() % 4 != 0 { out.push(0); }
        let len = (out.len() - at) as u16;
        out[at + 2..at + 4].copy_from_slice(&len.to_le_bytes());
    };
    let named = |n: &String| !n.is_empty();
    if e.mask & RENAME != 0 {
        if let Some((d, n)) = &t.dir { one(10, d, Some(n)); }
        if let Some((d, n)) = &t.to { one(12, d, Some(n)); }
    } else if let Some((d, n)) = &t.dir {
        if named(n) { one(2, d, Some(n)); } else { one(3, d, None); }
    }
    if let Some(c) = &t.child { let _ = flags; one(1, c, None); }
}
