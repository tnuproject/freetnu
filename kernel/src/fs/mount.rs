//! Mounts, mount namespaces, and path walks for tasks confined to one or
//! to a chroot.
//!
//! The global tree has its mounts grafted into it (vfs::mount_node), so an
//! ordinary task's paths need no mount table: vfs::follow is all most of them
//! use. A task in a mount namespace or a chroot has a `View` instead, and its
//! paths are walked here one component at a time, as are those of ordinary
//! tasks that go back up behind a link or through the links of /proc. The walk
//! keeps the chain of directories it came through, so ".." goes back to where
//! it came from and never above the task's root, whatever a symlink says or
//! whoever renames a directory meanwhile. Mounts are found by the directory
//! they are on (the node, not its path), as on Linux: renaming uncovers nothing.
use super::vfs::{self, Kind, Node};
use crate::proc::cred::{same_ns, UserNsRef};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::Relaxed};
use spin::Mutex;

// mount flags, with the values of mount(2)
pub const RO: u32 = 1;
pub const NOSUID: u32 = 2;
pub const NODEV: u32 = 4;
pub const NOEXEC: u32 = 8;
pub const NOSYMFOLLOW: u32 = 0x100;
pub const NOATIME: u32 = 0x400;
pub const NODIRATIME: u32 = 0x800;
pub const STRICTATIME: u32 = 0x100_0000;
pub const FLAGS: u32 = 15 | NOSYMFOLLOW | NOATIME | NODIRATIME | STRICTATIME;
/// The flags of a mount changed with MS_REMOUNT: what it says about times stays
/// when the new ones say nothing.
pub fn changed(old: u32, new: u32) -> u32 { (new | if new & (ATIME | 1 << 21) == 0 { old & ATIME } else { 0 }) & FLAGS }
/// The three that say when a file's time of reading changes; none: relatime.
pub const ATIME: u32 = NOATIME | NODIRATIME | STRICTATIME;

/// Mounts in one namespace, detached ones included.
const MAX_MOUNTS: usize = 4096;
/// Directories a place can be deep: every open file remembers them.
const MAX_DEPTH: usize = 4096;
const MAX_LINKS: u32 = 40;

const EPERM: i64 = -1; const ENOENT: i64 = -2; const EACCES: i64 = -13; const EBUSY: i64 = -16; const ENOTDIR: i64 = -20;
const EINVAL: i64 = -22; const ENOSPC: i64 = -28; const EROFS: i64 = -30; const ELOOP: i64 = -40;

/// Something mounted: a directory (or a file, for bind mounts) shown
/// elsewhere, with flags of its own.
pub struct Mnt {
    pub id: u64,
    /// the first mount of the same file system: its number is that of the device
    sb: AtomicU64,
    pub node: Arc<Node>,
    /// path of `node` in its filesystem (mountinfo)
    pub root: String,
    pub fstype: String,
    pub source: String,
    pub flags: AtomicU32,
    /// flags set by a more privileged namespace: they cannot be cleared
    pub lock: AtomicU32,
    /// files open for writing: they keep it from becoming read-only
    pub writers: AtomicU32,
    /// what is mounted on one of a group appears on all of them (MS_SHARED)
    pub group: AtomicU64,
    /// ... and what happens in this group here too, not the other way (MS_SLAVE)
    pub master: AtomicU64,
    /// not to be mounted once more (MS_UNBINDABLE)
    pub unbindable: AtomicBool,
    /// somebody came through here since umount2(MNT_EXPIRE) asked
    pub used: AtomicBool,
    /// the volume it is of: unmounted when the last mount of it goes
    vol: Option<Arc<Volume>>,
}
static NEXT_GROUP: AtomicU64 = AtomicU64::new(1);
/// The walk of umount itself is nobody's use of a mount.
static QUIET: AtomicBool = AtomicBool::new(false);
pub fn quietly<T>(f: impl FnOnce() -> T) -> T { QUIET.store(true, Relaxed); let r = f(); QUIET.store(false, Relaxed); r }

static NEXT_ID: AtomicU64 = AtomicU64::new(32);
/// mountinfo ids of the global root and the filesystems made at boot
pub const ROOT_ID: u64 = 20;
/// What the numbers of statx, statmount and listmount begin after: they are
/// not to be taken for those of mountinfo.
pub const UNIQUE: u64 = 1 << 31;

impl Mnt {
    pub fn new(node: Arc<Node>, root: &str, fstype: &str, source: &str, flags: u32) -> Arc<Mnt> {
        Self::with(NEXT_ID.fetch_add(1, Relaxed), node, root, fstype, source, flags, 0, None)
    }
    fn with(id: u64, node: Arc<Node>, root: &str, fstype: &str, source: &str, flags: u32, lock: u32, vol: Option<Arc<Volume>>) -> Arc<Mnt> {
        Arc::new(Mnt { id, sb: AtomicU64::new(id), node, root: root.to_string(), fstype: fstype.to_string(), source: source.to_string(), flags: AtomicU32::new(flags),
            lock: AtomicU32::new(lock), writers: AtomicU32::new(0), group: AtomicU64::new(0), master: AtomicU64::new(0), unbindable: AtomicBool::new(false), used: AtomicBool::new(true), vol })
    }
    /// A volume from fs::volume.
    pub fn volume(root: Arc<Node>, vol: Arc<Volume>, fstype: &str, source: &str, flags: u32) -> Arc<Mnt> {
        Self::with(NEXT_ID.fetch_add(1, Relaxed), root, "/", fstype, source, flags, 0, Some(vol))
    }
    pub fn vol(&self) -> Option<u16> { self.vol.as_ref().map(|v| v.0) }
    /// The same thing mounted again (bind, new namespace), from `node` on.
    pub fn again(&self, node: Arc<Node>, root: &str) -> Arc<Mnt> {
        let m = Self::with(NEXT_ID.fetch_add(1, Relaxed), node, root, &self.fstype, &self.source, self.flags(), self.lock.load(Relaxed), self.vol.clone());
        m.sb.store(self.sb.load(Relaxed), Relaxed);
        m.group.store(self.group(), Relaxed);
        m.master.store(self.master(), Relaxed);
        m.unbindable.store(self.unbindable.load(Relaxed), Relaxed);
        m
    }
    /// The device number (st_dev) of what is in it: the disk's, or one with major 0.
    pub fn dev(&self) -> u64 {
        if let Some(b) = self.source.strip_prefix("/dev/").and_then(crate::drivers::block::find) { return crate::drivers::block::rdev(b); }
        let n = self.sb.load(Relaxed);
        n & 0xff | (n & 0xfff00) << 12
    }
    /// The same, when nobody has to be asked.
    pub fn dev_now(&self) -> Option<u64> { if self.source.starts_with("/dev/") { return None; } let n = self.sb.load(Relaxed); Some(n & 0xff | (n & 0xfff00) << 12) }
    pub fn group(&self) -> u64 { self.group.load(Relaxed) }
    pub fn master(&self) -> u64 { self.master.load(Relaxed) }
    /// It is in a group from now on, alone if it was in none.
    pub fn share(&self) {
        if self.group() == 0 { self.group.store(NEXT_GROUP.fetch_add(1, Relaxed), Relaxed); }
        self.unbindable.store(false, Relaxed);
    }
    /// A copy for who may not change the original: it hears, and is not heard.
    fn listen(&self) { if self.group() != 0 { self.master.store(self.group.swap(0, Relaxed), Relaxed); } }
    pub fn flags(&self) -> u32 { self.flags.load(Relaxed) }
    pub fn ro(&self) -> bool { self.flags() & RO != 0 }
    pub fn is_overlay(&self) -> bool { self.fstype == "overlay" }
    /// A /proc: most of its directories are made anew for each look.
    pub fn is_proc(&self) -> bool { self.fstype == "proc" }
}

/// The last mount of a volume can go under any lock (a task that exits):
/// `service` writes the volume back later.
pub struct Volume(u16);
impl Volume { pub fn new(id: u16) -> Arc<Volume> { Arc::new(Volume(id)) } }
static DEAD_VOLUMES: Mutex<Vec<u16>> = Mutex::new(Vec::new());
static HAVE_DEAD: AtomicBool = AtomicBool::new(false);
impl Drop for Volume {
    fn drop(&mut self) { DEAD_VOLUMES.lock().push(self.0); HAVE_DEAD.store(true, Relaxed); crate::services::ask(crate::services::VOLUMES); }
}
/// At system call entry: finish the unmounts of volumes nobody uses.
pub fn service() {
    if !HAVE_DEAD.swap(false, Relaxed) { return; }
    let v = core::mem::take(&mut *DEAD_VOLUMES.lock());
    for id in v { super::volume::umount(id); }
}

/// A place in the tree: a node, and the mount it was reached through.
#[derive(Clone)]
pub struct Loc { pub node: Arc<Node>, pub mnt: Arc<Mnt> }

impl Loc {
    fn root_of(mnt: &Arc<Mnt>) -> Loc { Loc { node: mnt.node.clone(), mnt: mnt.clone() } }
    pub fn same(&self, o: &Loc) -> bool { Arc::ptr_eq(&self.node, &o.node) && self.mnt.id == o.mnt.id }
    pub fn is_mount_root(&self) -> bool { Arc::ptr_eq(&self.node, &self.mnt.node) }
}

/// A place with the directories above it, as they were when it was reached.
#[derive(Clone)]
pub struct Pos { pub ns: Option<Arc<MountNs>>, pub chain: Vec<(String, Loc)> }

/// What a confined task sees: its mount namespace (None: the initial one)
/// and its root directory.
pub struct View { pub ns: Option<Arc<MountNs>>, pub root: Arc<Pos>, pub jail: bool, /// no other has or had it
    pub id: u64 }
static NEXT_VIEW: AtomicU64 = AtomicU64::new(1);
impl View { pub fn new(ns: Option<Arc<MountNs>>, root: Arc<Pos>, jail: bool) -> View { View { ns, root, jail, id: NEXT_VIEW.fetch_add(1, Relaxed) } } }
/// (places files were opened at are kept: swift/ways.rs)
impl Drop for View { fn drop(&mut self) { crate::swift::forget(); } }

fn same_mnt_ns(a: &Option<Arc<MountNs>>, b: &Option<Arc<MountNs>>) -> bool {
    match (a, b) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(a, b), _ => false }
}

impl Pos {
    /// Is it among the mounts of `ns`?
    pub fn of(&self, ns: Option<&Arc<MountNs>>) -> bool { match (&self.ns, ns) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(a, b), _ => false } }
    fn at(ns: Option<Arc<MountNs>>, loc: Loc) -> Pos { Pos { ns, chain: alloc::vec![(String::new(), loc)] } }
    /// A place of the global tree with nothing known above it.
    pub fn alone(path: &str, loc: Loc) -> Pos { Pos { ns: None, chain: alloc::vec![(String::from(path), loc)] } }
    /// Is the way there from the root known?
    pub fn whole(&self) -> bool { self.ns.is_some() || self.chain[0].1.same(&global_root()) }
    pub fn last(&self) -> &Loc { &self.chain[self.chain.len() - 1].1 }
    /// Index of `root` in the chain; None: not below it.
    fn floor(&self, root: &Pos) -> Option<usize> {
        if !same_mnt_ns(&self.ns, &root.ns) { return None; }
        self.chain.iter().rposition(|(_, l)| l.same(root.last()))
    }
    fn names(&self, from: usize) -> String {
        let mut s = String::new();
        for (n, _) in &self.chain[from..] { s.push('/'); s.push_str(n.trim_start_matches('/')); }
        if s.is_empty() { s.push('/'); }
        s
    }
    /// Path in the initial namespace of a place there.
    pub fn global_path(&self) -> String {
        if self.chain[0].1.same(&global_root()) { self.names(1) } else { self.names(0) }
    }
    /// The path a task with this root gives it, and whether it can reach it.
    pub fn show(&self, root: &Pos) -> (String, bool) {
        match self.floor(root) { Some(i) => (self.names(i + 1), true), None => (self.names(1), false) }
    }
    /// In the directory of a task in /proc, which is made anew for each look:
    /// nothing can be mounted there.
    pub fn ephemeral(&self) -> bool {
        self.chain.windows(2).any(|w| vfs::proc_space(w[0].1.node.ino).is_some() && (matches!(w[1].0.as_str(), "self" | "thread-self") || w[1].0.parse::<u32>().is_ok()))
    }
    /// Path of the last place inside its own mount ("" for its root).
    pub fn in_mount(&self) -> String {
        let id = self.last().mnt.id;
        let mut i = self.chain.len();
        while i > 0 && self.chain[i - 1].1.mnt.id == id && !self.chain[i - 1].1.is_mount_root() { i -= 1; }
        let mut s = String::new();
        for (n, _) in &self.chain[i..] { s.push('/'); s.push_str(n.trim_start_matches('/')); }
        s
    }
}

/// The initial namespace's root.
pub fn global_root() -> Loc {
    static ROOT: Mutex<Option<Arc<Mnt>>> = Mutex::new(None);
    let node = vfs::root();
    let mut g = ROOT.lock();
    // the root changes once at boot, when the disk is mounted
    if !g.as_ref().is_some_and(|m| Arc::ptr_eq(&m.node, &node)) {
        let (src, fst) = root_source();
        *g = Some(Mnt::with(ROOT_ID, node, "/", fst, &src, 0, 0, None));
        crate::swift::path::root_is(g.as_ref().unwrap());
    }
    Loc::root_of(g.as_ref().unwrap())
}

pub fn global_pos() -> Arc<Pos> { Arc::new(Pos::at(None, global_root())) }

fn root_source() -> (String, &'static str) {
    let st = super::diskroot::status();
    match st.lines().find_map(|l| l.strip_prefix("device=")).filter(|_| super::diskroot::mounted()) {
        Some(dev) => {
            use crate::drivers::block;
            let title = block::find(dev).and_then(block::dm::title);
            (title.map_or(dev.to_string(), |t| alloc::format!("/dev/mapper/{}", t)), super::diskroot::root_type())
        }
        None => (String::from("rootfs"), "tnuramfs"),
    }
}

/// The filesystems made at boot: part of the tree, not in vfs::MOUNTS.
/// (target, type, source, flags)
pub fn statics() -> Vec<(&'static str, &'static str, &'static str, u32)> {
    let mut v = Vec::new();
    if super::diskroot::mounted() { v.push(("/tmp", "tmpfs", "tmpfs", NOSUID | NODEV)); v.push(("/run", "tmpfs", "tmpfs", NOSUID | NODEV)); }
    v.push(("/proc", "proc", "proc", NOSUID | NODEV | NOEXEC));
    v.push(("/dev", "devtmpfs", "devfs", NOSUID));
    v.push(("/sys", "sysfs", "sysfs", NOSUID | NODEV | NOEXEC));
    v.push((crate::cgroup::TOP, "cgroup2", "cgroup2", NOSUID | NODEV | NOEXEC));
    if crate::drivers::efi::dir().is_some() { v.push(("/sys/firmware/efi/efivars", "efivarfs", "efivarfs", NOSUID | NODEV | NOEXEC)); }
    v
}

pub fn beneath<'a>(path: &'a str, top: &str) -> Option<&'a str> {
    if top == "/" { return Some(if path == "/" { "" } else { path }); }
    path.strip_prefix(top).filter(|r| r.is_empty() || r.starts_with('/'))
}

/// The same as mounts, each with the directory it is in and its name there.
static BOOT: Mutex<Vec<(Arc<Node>, String, Arc<Mnt>)>> = Mutex::new(Vec::new());
/// Before the first program starts: the root and what is in it are in place.
pub fn boot() {
    let mut v = Vec::new();
    for (i, (t, fst, src, f)) in statics().into_iter().enumerate() {
        let (dir, name) = vfs::split_parent(t);
        let (Ok(dir), Ok(node)) = (vfs::lookup(&dir, true), vfs::lookup(t, true)) else { continue };
        dir.mounts.store(true, Relaxed);
        node.top.store(true, Relaxed);
        v.push((dir, name, Mnt::with(ROOT_ID + 1 + i as u64, node, "/", fst, src, f, 0, None)));
    }
    *BOOT.lock() = v;
}

/// What is mounted at entry `name` of `dir` in the global tree.
pub fn over(dir: &Arc<Node>, name: &str) -> Option<Arc<Mnt>> {
    // (nearly every directory has nothing mounted in it)
    if !dir.mounts.load(Relaxed) { return None; }
    vfs::graft(dir, name).or_else(|| BOOT.lock().iter().find(|b| Arc::ptr_eq(&b.0, dir) && b.1 == name).map(|b| b.2.clone()))
}

/// The same without the kernel lock. None: it cannot be told now.
pub fn over_now(dir: &Node, name: &str) -> Option<Option<Arc<Mnt>>> {
    use crate::swift::grab;
    let is = |d: &Arc<Node>| core::ptr::eq(Arc::as_ptr(d), dir);
    if let Some(m) = grab(&vfs::MOUNTS)?.iter().rev().find(|m| m.at(dir, name)) { return Some(Some(m.mnt.clone())); }
    Some(grab(&BOOT)?.iter().find(|b| is(&b.0) && b.1 == name).map(|b| b.2.clone()))
}

impl MountNs {
    /// The same in this namespace (`Table::cross`), for `node`, reached on `mnt`
    /// as `name` in `dir`: the place, if it is another one. A node or directory
    /// where that may be is marked (`top`, `mounts`).
    pub fn over_now(&self, dir: &Node, name: &str, node: &Arc<Node>, mnt: impl Fn() -> Arc<Mnt>) -> Option<Option<Loc>> {
        let t = crate::swift::grab(&self.table)?;
        let mut l: Option<Loc> = None;
        if dir.mounts.load(Relaxed) {
            let m = mnt();
            let k = (m.id, dir as *const Node as usize, String::from(name));
            if let Some(e) = t.on_name.get(&k).and_then(|&id| t.mount(id)) { l = Some(Loc::root_of(&e.mnt)); }
            else if let Some(x) = t.masks.get(&k) { l = Some(Loc { node: x.under.clone(), mnt: m }); }
            else if let Some(x) = crate::swift::grab(&vfs::MOUNTS)?.iter().rev().find(|x| x.at(dir, name)) { l = Some(Loc { node: node.clone(), mnt: x.mnt.clone() }); }
        }
        loop {
            let k = match &l { Some(l) => (l.mnt.id, addr(&l.node)), None => (mnt().id, addr(node)) };
            match t.on_node.get(&k).and_then(|&id| t.mount(id)) { Some(e) => l = Some(Loc::root_of(&e.mnt)), None => break }
        }
        if let Some(l) = &l { if !QUIET.load(Relaxed) && !l.mnt.used.load(Relaxed) { l.mnt.used.store(true, Relaxed); } }
        Some(l)
    }
}

// ------------------------------------------------------------ namespaces

/// How a mount is found from its parent.
#[derive(Clone)]
enum On {
    /// the namespace's root
    Root,
    /// on this node
    Node(Arc<Node>),
    /// already in the tree under this name (mounts of the global tree);
    /// `under` is what it covers
    Graft { dir: Arc<Node>, name: String, under: Arc<Node> },
}

#[derive(Clone)]
struct Entry {
    mnt: Arc<Mnt>,
    parent: u64,
    on: On,
    /// path of the mount point in the parent mount, for display
    rel: String,
    /// from a more privileged namespace: umount would show what it covers
    locked: bool,
}

/// An unmounted graft: the name shows what was below it.
#[derive(Clone)]
struct Mask { parent: u64, dir: Arc<Node>, name: String, under: Arc<Node> }

/// The mounts of a namespace by id, and by where they are: a user can make
/// thousands, and every component of a path looks for one.
#[derive(Default)]
struct Table {
    live: BTreeMap<u64, Entry>,
    /// Trees detached while in use (group, entry). They stay together, or
    /// the descriptors still in them would see what the mounts covered.
    dead: BTreeMap<u64, (u64, Entry)>,
    /// (parent, node) and (parent, directory, name) -> mount, live or dead.
    /// The entry keeps the node, so its address stays its own.
    on_node: BTreeMap<(u64, usize), u64>,
    on_name: BTreeMap<(u64, usize, String), u64>,
    masks: BTreeMap<(u64, usize, String), Mask>,
}

fn addr(n: &Arc<Node>) -> usize { Arc::as_ptr(n) as usize }

pub struct MountNs {
    pub id: u64,
    pub owner: UserNsRef,
    /// a tree that is mounted nowhere yet (open_tree, fsmount): only
    /// descriptors lead there
    pub anon: bool,
    table: Mutex<Table>,
}
static NEXT_NS: AtomicU64 = AtomicU64::new(1);
static ALL: Mutex<Vec<alloc::sync::Weak<MountNs>>> = Mutex::new(Vec::new());

impl Table {
    fn index(&mut self, id: u64, parent: u64, on: &On, add: bool) {
        match on {
            On::Root => {}
            On::Node(n) => { let k = (parent, addr(n)); if add { n.top.store(true, Relaxed); self.on_node.insert(k, id); } else { self.on_node.remove(&k); } }
            On::Graft { dir, name, .. } => { let k = (parent, addr(dir), name.clone()); if add { dir.mounts.store(true, Relaxed); self.on_name.insert(k, id); } else { self.on_name.remove(&k); } }
        }
    }
    fn insert(&mut self, e: Entry) {
        self.index(e.mnt.id, e.parent, &e.on, true);
        self.live.insert(e.mnt.id, e);
    }
    /// Put mount `id` somewhere else.
    fn relocate(&mut self, id: u64, parent: u64, on: On, rel: String) {
        let Some(mut e) = self.live.remove(&id) else { return };
        self.index(id, e.parent, &e.on, false);
        e.parent = parent; e.on = on; e.rel = rel;
        self.insert(e);
    }
    fn mask(&mut self, m: Mask) { m.dir.mounts.store(true, Relaxed); self.masks.insert((m.parent, addr(&m.dir), m.name.clone()), m); }
    /// A graft leaves its place: its name shows what it covered.
    fn unmask(&mut self, id: u64) {
        let Some(e) = self.live.get(&id) else { return };
        if let On::Graft { dir, name, under } = e.on.clone() { let parent = e.parent; self.mask(Mask { parent, dir, name, under }); }
    }
    fn mount(&self, id: u64) -> Option<&Entry> { self.live.get(&id).or_else(|| self.dead.get(&id).map(|d| &d.1)) }

    /// What `l` shows, reached as `via` (directory, name): mounts on it.
    fn cross(&self, mut l: Loc, via: Option<(&Arc<Node>, &str)>) -> Loc {
        if let Some((d, n)) = via {
            let k = (l.mnt.id, addr(d), String::from(n));
            if let Some(e) = self.on_name.get(&k).and_then(|&id| self.mount(id)) {
                l = Loc::root_of(&e.mnt);
            } else if let Some(m) = self.masks.get(&k) {
                l.node = m.under.clone();
            } else if let Some(m) = vfs::graft(d, n) {
                // mounted in the global tree since, or shown twice by it: not
                // a mount of this namespace, but its flags count
                l.mnt = m;
            }
        }
        while let Some(e) = self.on_node.get(&(l.mnt.id, addr(&l.node))).and_then(|&id| self.mount(id)) { l = Loc::root_of(&e.mnt); }
        if !QUIET.load(Relaxed) && !l.mnt.used.load(Relaxed) { l.mnt.used.store(true, Relaxed); }
        l
    }

    /// The mount whose place is `on` in mount `parent`.
    fn on(&self, parent: u64, on: &On) -> Option<u64> {
        match on {
            On::Root => None,
            On::Node(n) => self.on_node.get(&(parent, addr(n))).copied(),
            On::Graft { dir, name, .. } => self.on_name.get(&(parent, addr(dir), name.clone())).copied(),
        }
    }

    /// The mounts on mount `id`.
    fn children(&self, id: u64) -> Vec<u64> {
        let named = self.on_name.range((id, 0, String::new())..(id + 1, 0, String::new())).map(|x| *x.1);
        self.on_node.range((id, 0)..(id + 1, 0)).map(|x| *x.1).chain(named).collect()
    }
    /// Mount `id` and everything mounted below it, parents first.
    fn tree(&self, id: u64) -> Vec<u64> {
        let mut v = alloc::vec![id];
        let mut i = 0;
        while i < v.len() { let c = self.children(v[i]); v.extend(c); i += 1; }
        v
    }

    /// Take mount `id` with what is on it (`tree`) out of the namespace.
    fn detach(&mut self, id: u64, tree: Vec<u64>) -> Vec<u16> {
        let mut vols = Vec::new();
        for m in tree { if let Some(e) = self.live.remove(&m) { vols.extend(e.mnt.vol()); self.dead.insert(m, (id, e)); } }
        // the place is free; what was below stays together
        if let Some((p, on)) = self.dead.get(&id).map(|d| (d.1.parent, d.1.on.clone())) { self.index(id, p, &on, false); }
        if let Some(d) = self.dead.get_mut(&id) { d.1.on = On::Root; }
        self.collect();
        vols
    }

    /// Forget detached trees nobody is in any more.
    fn collect(&mut self) {
        if self.dead.is_empty() { return; }
        let used: BTreeSet<u64> = self.dead.values().filter(|(_, e)| Arc::strong_count(&e.mnt) > 1).map(|d| d.0).collect();
        let gone: Vec<u64> = self.dead.iter().filter(|d| !used.contains(&d.1.0)).map(|d| *d.0).collect();
        if gone.is_empty() { return; }
        for id in gone {
            let Some((_, e)) = self.dead.remove(&id) else { continue };
            self.index(id, e.parent, &e.on, false);
        }
        let (live, dead) = (&self.live, &self.dead);
        self.masks.retain(|k, _| live.contains_key(&k.0) || dead.contains_key(&k.0));
    }

    /// Path of the mount point of `e` below `top` in their mount; None: it
    /// is somewhere else. By the nodes: the recorded path may be outdated.
    fn within(top: &Arc<Node>, mnt: &Mnt, e: &Entry) -> Option<String> {
        let (at, tail) = match &e.on { On::Root => return None, On::Node(n) => (n, String::new()), On::Graft { dir, name, .. } => (dir, format!("/{}", name)) };
        let recorded = e.rel.strip_suffix(tail.as_str()).unwrap_or(&e.rel);
        let (mut cur, mut from) = (mnt.node.clone(), None);
        if Arc::ptr_eq(&cur, top) { from = Some(0); }
        let mut n = 0;
        for c in recorded.split('/').filter(|c| !c.is_empty()) {
            let next = match &cur.inner.lock().kind { Kind::Dir(m) => m.get(c).cloned(), _ => None };
            let Some(x) = next else { break };
            cur = x;
            n += 1 + c.len();
            if from.is_none() && Arc::ptr_eq(&cur, top) { from = Some(n); }
        }
        if Arc::ptr_eq(&cur, at) && n == recorded.len() { return from.map(|f| format!("{}{}", &recorded[f..], tail)); }
        // renamed since: look for it
        find_below(top, at).map(|p| format!("{}{}", p, tail))
    }
}

/// Path from directory `top` to `node`, by searching the directories in
/// memory (one that is held is always in memory).
pub fn find_below(top: &Arc<Node>, node: &Arc<Node>) -> Option<String> { let mut left = usize::MAX; find_near(top, node, &mut left) }
/// The same in no more than `left` directories.
fn find_near(top: &Arc<Node>, node: &Arc<Node>, left: &mut usize) -> Option<String> {
    if Arc::ptr_eq(top, node) { return Some(String::new()); }
    let mut seen = BTreeSet::new();
    let mut todo = alloc::vec![(top.clone(), String::new())];
    while let Some((d, path)) = todo.pop() {
        if *left == 0 { return None; }
        *left -= 1;
        // a bind mount of the global tree can contain itself
        if !seen.insert(d.ino) { continue; }
        let g = d.inner.lock();
        let Kind::Dir(m) = &g.kind else { continue };
        for (n, c) in m {
            if Arc::ptr_eq(c, node) { return Some(format!("{}/{}", path, n)); }
            if !Arc::ptr_eq(c, &d) && c.is_dir() { todo.push((c.clone(), format!("{}/{}", path, n))); }
        }
    }
    None
}

impl MountNs {
    fn new(owner: UserNsRef) -> Arc<MountNs> { Self::make(owner, false) }
    fn make(owner: UserNsRef, anon: bool) -> Arc<MountNs> {
        let ns = Arc::new(MountNs { id: NEXT_NS.fetch_add(1, Relaxed), owner, anon, table: Mutex::new(Table::default()) });
        let mut all = ALL.lock();
        all.retain(|w| w.strong_count() != 0);
        all.push(Arc::downgrade(&ns));
        ns
    }

    /// The mounts of the global tree as a namespace.
    fn from_global(owner: UserNsRef) -> Arc<MountNs> {
        let ns = Self::new(owner);
        let g = global_root();
        let root = g.mnt.again(g.node.clone(), "/");
        ns.table.lock().insert(Entry { parent: root.id, mnt: root.clone(), on: On::Root, rel: String::new(), locked: false });
        let mut rows: Vec<(String, Arc<Mnt>, Arc<Node>)> = Vec::new();
        for (t, fst, src, f) in statics() {
            if let Ok(n) = vfs::lookup(t, true) { rows.push((t.to_string(), Mnt::new(n, "/", fst, src, f), Node::new_dir(0o755, 0, 0))); }
        }
        for m in vfs::MOUNTS.lock().iter() {
            // one mounted over another replaced it in the tree
            rows.retain(|r| r.0 != m.target);
            rows.push((m.target.clone(), m.mnt.again(m.mnt.node.clone(), &m.mnt.root), m.original.clone()));
        }
        let start = Pos::at(Some(ns.clone()), Loc::root_of(&root));
        for (t, mnt, under) in rows {
            let (dir, name) = vfs::split_parent(&t);
            let Ok(Found { pos, missing: None, file: None }) = walk(&start, start.clone(), 0, &dir, true, None) else { continue };
            let d = pos.last();
            let rel = format!("{}/{}", pos.in_mount(), name);
            ns.table.lock().insert(Entry { mnt, parent: d.mnt.id, on: On::Graft { dir: d.node.clone(), name, under }, rel, locked: false });
        }
        ns
    }

    /// CLONE_NEWNS: a copy, and the new mount of each old one. A namespace
    /// with less privileges cannot take apart what it was given.
    fn copy(&self, owner: UserNsRef) -> (Arc<MountNs>, BTreeMap<u64, Arc<Mnt>>) {
        let ns = Self::new(owner);
        let t = self.table.lock();
        let map: BTreeMap<u64, Arc<Mnt>> = t.live.values().map(|e| (e.mnt.id, e.mnt.again(e.mnt.node.clone(), &e.mnt.root))).collect();
        {
            let mut n = ns.table.lock();
            for e in t.live.values() { n.insert(Entry { mnt: map[&e.mnt.id].clone(), parent: map[&e.parent].id, on: e.on.clone(), rel: e.rel.clone(), locked: e.locked }); }
            for m in t.masks.values() { if let Some(p) = map.get(&m.parent) { n.mask(Mask { parent: p.id, ..m.clone() }); } }
        }
        drop(t);
        (ns, map)
    }

    fn lock_all(&self) {
        for e in self.table.lock().live.values_mut() {
            e.locked = true;
            e.mnt.lock.fetch_or(e.mnt.flags(), Relaxed);
        }
    }

    fn cross(&self, l: Loc, via: Option<(&Arc<Node>, &str)>) -> Loc { self.table.lock().cross(l, via) }
    /// Is this mount one of ours (and not detached)?
    pub fn holds(&self, id: u64) -> bool { self.table.lock().live.contains_key(&id) }

    fn attach(&self, on: &Pos, mut new: Vec<Entry>, masks: Vec<Mask>) -> Result<(), i64> {
        let mut t = self.table.lock();
        t.collect();
        if t.live.len() + t.dead.len() + new.len() > MAX_MOUNTS { return Err(ENOSPC); }
        let mut top = on.last().clone();
        let rel = on.in_mount();
        // "." or "/" with something mounted on it: on top of that
        top = t.cross(top, None);
        if !t.live.contains_key(&top.mnt.id) { return Err(EINVAL); }
        if top.node.inner.lock().nlink == 0 { return Err(ENOENT); } // removed meanwhile
        if top.node.is_dir() != new[0].mnt.node.is_dir() { return Err(ENOTDIR); }
        new[0].parent = top.mnt.id;
        new[0].rel = if top.same(on.last()) { rel } else { String::new() };
        new[0].on = On::Node(top.node);
        let shared = top.mnt.group() != 0;
        if shared {
            if new[0].mnt.unbindable.load(Relaxed) { return Err(EINVAL); }
            for e in &new { e.mnt.share(); }
        }
        for e in &new { t.insert(e.clone()); }
        for m in &masks { t.mask(m.clone()); }
        drop(t);
        if shared { self.spread(&top.mnt, new, masks); }
        vfs::mount_changed();
        Ok(())
    }

    /// `new` was mounted on `on`, which shares what happens to it: the same on
    /// every mount of its group, and on those that listen to it.
    fn spread(&self, on: &Arc<Mnt>, new: Vec<Entry>, masks: Vec<Mask>) {
        let steps = hearers(on, &new[0].rel, &new);
        let mut trees = alloc::vec![(new, masks)];
        for s in steps {
            let (old, hidden) = &trees[s.from];
            let mut ids: BTreeMap<u64, u64> = BTreeMap::new();
            let mut copy: Vec<Entry> = Vec::new();
            let foreign = !same_ns(&s.ns.owner, &self.owner);
            for (i, e) in old.iter().enumerate() {
                let mnt = e.mnt.again(e.mnt.node.clone(), &e.mnt.root);
                if s.slave { mnt.listen(); if s.group != 0 { mnt.share(); } }
                if foreign { mnt.lock.fetch_or(mnt.flags(), Relaxed); }
                ids.insert(e.mnt.id, mnt.id);
                copy.push(Entry { parent: if i == 0 { s.mnt } else { ids.get(&e.parent).copied().unwrap_or(s.mnt) }, on: e.on.clone(), rel: if i == 0 { s.rel.clone() } else { e.rel.clone() }, locked: i > 0 && (e.locked || foreign), mnt });
            }
            let hidden: Vec<Mask> = hidden.iter().filter_map(|m| Some(Mask { parent: *ids.get(&m.parent)?, ..m.clone() })).collect();
            let mut t = s.ns.table.lock();
            if t.live.contains_key(&s.mnt) && t.live.len() + t.dead.len() + copy.len() <= MAX_MOUNTS {
                // what is there already stays on top
                if let Some(q) = t.on(s.mnt, &copy[0].on) { t.unmask(q); t.relocate(q, copy[0].mnt.id, On::Node(copy[0].mnt.node.clone()), String::new()); }
                for e in &copy { t.insert(e.clone()); }
                for m in &hidden { t.mask(m.clone()); }
            }
            drop(t);
            trees.push((copy, hidden));
        }
    }

    /// Mount something new (a private tmpfs, a view of /proc, a volume).
    pub fn mount(&self, on: &Pos, mnt: Arc<Mnt>) -> Result<(), i64> {
        self.attach(on, alloc::vec![Entry { mnt, parent: 0, on: On::Root, rel: String::new(), locked: false }], Vec::new())
    }

    /// mount --bind, --rbind
    pub fn bind(&self, src: &Pos, on: &Pos, recurse: bool) -> Result<(), i64> {
        let (new, masks) = self.pick(src, recurse)?;
        self.attach(on, new, masks)
    }

    /// open_tree(OPEN_TREE_CLONE): a copy of what is at `src`, mounted nowhere.
    pub fn clone_tree(&self, src: &Pos, recurse: bool, owner: UserNsRef) -> Result<Pos, i64> {
        let (new, masks) = self.pick(src, recurse)?;
        Ok(Self::apart(new, masks, owner))
    }
    /// fsmount: a new mount, mounted nowhere.
    pub fn detached(mnt: Arc<Mnt>, owner: UserNsRef) -> Pos {
        Self::apart(alloc::vec![Entry { mnt, parent: 0, on: On::Root, rel: String::new(), locked: false }], Vec::new(), owner)
    }
    fn apart(mut new: Vec<Entry>, masks: Vec<Mask>, owner: UserNsRef) -> Pos {
        let ns = Self::make(owner, true);
        let top = Loc::root_of(&new[0].mnt);
        new[0].parent = top.mnt.id;
        {
            let mut t = ns.table.lock();
            for e in new { t.insert(e); }
            for m in masks { t.mask(m); }
        }
        Pos::at(Some(ns), top)
    }
    /// The mounts of such a tree, the topmost first, each with its path there.
    pub fn parts(&self) -> Vec<(String, Arc<Mnt>)> {
        let t = self.table.lock();
        let Some(top) = t.live.values().find(|e| matches!(e.on, On::Root)) else { return Vec::new() };
        let mut path: BTreeMap<u64, String> = BTreeMap::new();
        t.tree(top.mnt.id).into_iter().filter_map(|id| {
            let e = t.live.get(&id)?;
            let p = if id == top.mnt.id { String::new() } else { format!("{}{}", path.get(&e.parent)?, e.rel) };
            path.insert(id, p.clone());
            Some((p, e.mnt.clone()))
        }).collect()
    }
    /// It is mounted somewhere now.
    pub fn emptied(&self) { *self.table.lock() = Table::default(); }
    /// move_mount: such a tree is mounted here. Returns its new place.
    pub fn adopt(self: &Arc<Self>, from: &MountNs, on: &Pos, beneath: bool) -> Result<Pos, i64> {
        let (mut all, masks) = {
            let t = from.table.lock();
            let Some(top) = t.live.values().find(|e| matches!(e.on, On::Root)) else { return Err(EINVAL) };
            (t.tree(top.mnt.id).iter().filter_map(|i| t.live.get(i).cloned()).collect::<Vec<Entry>>(), t.masks.values().cloned().collect::<Vec<Mask>>())
        };
        let top = Loc::root_of(&all[0].mnt);
        // who has less rights than who made it cannot take it apart
        if !same_ns(&from.owner, &self.owner) { for (i, e) in all.iter_mut().enumerate() { e.locked = i > 0; e.mnt.lock.fetch_or(e.mnt.flags(), Relaxed); } }
        if beneath { self.slip(on, all, masks)?; } else { self.attach(on, all, masks)?; }
        from.emptied();
        let mut chain = on.chain.clone();
        if let Some(l) = chain.last_mut() { l.1 = top; }
        Ok(Pos { ns: Some(self.clone()), chain })
    }
    /// MOVE_MOUNT_BENEATH: under the mount `on` is the top of. Who unmounts
    /// that sees the new one.
    fn slip(&self, on: &Pos, mut new: Vec<Entry>, masks: Vec<Mask>) -> Result<(), i64> {
        let mut t = self.table.lock();
        t.collect();
        let e = self.topmost(&t, on.clone())?;
        if matches!(e.on, On::Root) || e.locked { return Err(EINVAL); }
        if t.live.len() + t.dead.len() + new.len() > MAX_MOUNTS { return Err(ENOSPC); }
        if e.mnt.node.is_dir() != new[0].mnt.node.is_dir() { return Err(ENOTDIR); }
        // (with others that hear of it there would be two answers)
        if t.live.get(&e.parent).is_none_or(|p| p.mnt.group() != 0) { return Err(EINVAL); }
        (new[0].parent, new[0].on, new[0].rel) = (e.parent, e.on.clone(), e.rel.clone());
        t.relocate(e.mnt.id, new[0].mnt.id, On::Node(new[0].mnt.node.clone()), String::new());
        for e in new { t.insert(e); }
        for m in masks { t.mask(m); }
        vfs::mount_changed();
        Ok(())
    }

    /// The mount at `at`, and with `all` those on it: how they hear of others.
    pub fn propagation(&self, at: Pos, how: How, all: bool) -> Result<(), i64> {
        let on: Vec<Arc<Mnt>> = {
            let t = self.table.lock();
            let e = self.topmost(&t, at)?;
            if all { t.tree(e.mnt.id) } else { alloc::vec![e.mnt.id] }.iter().filter_map(|i| t.live.get(i)).map(|e| e.mnt.clone()).collect()
        };
        for m in on { become_(&m, how); }
        vfs::mount_changed();
        Ok(())
    }

    /// mount_setattr: flags of a mount, and with `all` of those on it.
    pub fn setattr(&self, at: Pos, set: u32, clear: u32, all: bool) -> Result<(), i64> {
        let t = self.table.lock();
        let e = self.topmost(&t, at)?;
        let ids = if all { t.tree(e.mnt.id) } else { alloc::vec![e.mnt.id] };
        let on: Vec<(&Arc<Mnt>, u32)> = ids.iter().filter_map(|i| t.live.get(i)).map(|e| (&e.mnt, (e.mnt.flags() & !clear | set) & FLAGS)).collect();
        for (m, f) in &on {
            if m.lock.load(Relaxed) & !f != 0 { return Err(EPERM); }
            if f & RO != 0 && !m.ro() && m.writers.load(Relaxed) > 0 { return Err(EBUSY); }
        }
        for (m, f) in &on { m.flags.store(*f, Relaxed); }
        vfs::mount_changed();
        Ok(())
    }

    /// What a bind mount of `src` consists of, the topmost mount first.
    fn pick(&self, src: &Pos, recurse: bool) -> Result<(Vec<Entry>, Vec<Mask>), i64> {
        let l = src.last();
        let mut masks: Vec<Mask> = Vec::new();
        let new = {
            let t = self.table.lock();
            if !t.live.contains_key(&l.mnt.id) || l.mnt.unbindable.load(Relaxed) { return Err(EINVAL); }
            let path = vfs::normalize("/", &format!("{}{}", l.mnt.root, src.in_mount()));
            let mut new = alloc::vec![Entry { mnt: l.mnt.again(l.node.clone(), &path), parent: 0, on: On::Root, rel: String::new(), locked: false }];
            let id = new[0].mnt.id;
            let mut ids = BTreeMap::new();
            for e in t.children(l.mnt.id).into_iter().filter_map(|c| t.live.get(&c)) {
                let Some(rel) = Table::within(&l.node, &l.mnt, e) else { continue };
                if recurse {
                    for x in t.tree(e.mnt.id) {
                        let Some(o) = t.live.get(&x) else { continue };
                        // (one that is not to be mounted again stays out, and what is on it)
                        if o.mnt.unbindable.load(Relaxed) || x != e.mnt.id && !ids.contains_key(&o.parent) { continue; }
                        // each once more, but not without end
                        if t.live.len() + new.len() > MAX_MOUNTS { return Err(ENOSPC); }
                        let m = o.mnt.again(o.mnt.node.clone(), &o.mnt.root);
                        ids.insert(x, m.id);
                        let first = x == e.mnt.id;
                        new.push(Entry { mnt: m, parent: if first { id } else { ids[&o.parent] }, on: o.on.clone(), rel: if first { rel.clone() } else { o.rel.clone() }, locked: o.locked });
                    }
                } else if e.locked {
                    return Err(EINVAL); // it would show what is below
                } else if let On::Graft { dir, name, under } = &e.on {
                    masks.push(Mask { parent: id, dir: dir.clone(), name: name.clone(), under: under.clone() });
                }
            }
            ids.insert(l.mnt.id, id);
            for m in t.masks.values() { if let Some(&p) = ids.get(&m.parent) { masks.push(Mask { parent: p, ..m.clone() }); } }
            new
        };
        Ok((new, masks))
    }

    /// The mount whose root `at` is, with what is stacked on it.
    fn topmost(&self, t: &Table, at: Pos) -> Result<Entry, i64> {
        let l = t.cross(at.last().clone(), None);
        if !l.is_mount_root() { return Err(EINVAL); }
        t.live.get(&l.mnt.id).cloned().ok_or(EINVAL)
    }

    /// MS_MOVE
    pub fn move_mount(&self, src: Pos, on: &Pos) -> Result<(), i64> {
        let mut t = self.table.lock();
        let e = self.topmost(&t, src)?;
        if matches!(e.on, On::Root) || e.locked { return Err(EINVAL); }
        let top = t.cross(on.last().clone(), None);
        let id = e.mnt.id;
        if !t.live.contains_key(&top.mnt.id) { return Err(EINVAL); }
        let tree = t.tree(id);
        if tree.contains(&top.mnt.id) { return Err(ELOOP); }
        if top.node.is_dir() != e.mnt.node.is_dir() { return Err(ENOTDIR); }
        // it would have to leave the other mounts of the group as well
        if t.live.get(&e.parent).is_some_and(|p| p.mnt.group() != 0) { return Err(EINVAL); }
        let shared = top.mnt.group() != 0;
        if shared && tree.iter().filter_map(|i| t.live.get(i)).any(|e| e.mnt.unbindable.load(Relaxed)) { return Err(EINVAL); }
        let rel = if top.same(on.last()) { on.in_mount() } else { String::new() };
        t.unmask(id);
        t.relocate(id, top.mnt.id, On::Node(top.node), rel);
        if shared {
            let new: Vec<Entry> = tree.iter().filter_map(|i| t.live.get(i).cloned()).collect();
            let masks = t.masks.values().filter(|m| tree.contains(&m.parent)).cloned().collect();
            for e in &new { e.mnt.share(); }
            drop(t);
            self.spread(&top.mnt, new, masks);
        }
        vfs::mount_changed();
        Ok(())
    }

    /// MS_REMOUNT: new flags for the mount at `at`. Those a more privileged
    /// namespace set stay.
    pub fn remount(&self, at: Pos, flags: u32, bind: bool) -> Result<(), i64> {
        let t = self.table.lock();
        let e = self.topmost(&t, at)?;
        let m = &e.mnt;
        // without MS_BIND the filesystem itself changes: only one of ours
        if !bind && self.owner.is_some() && !(m.fstype == "tmpfs" && !e.locked && m.lock.load(Relaxed) == 0) { return Err(EPERM); }
        if m.lock.load(Relaxed) & !flags != 0 { return Err(EPERM); }
        if flags & RO != 0 && !m.ro() && m.writers.load(Relaxed) > 0 { return Err(EBUSY); }
        m.flags.store(changed(m.flags(), flags), Relaxed);
        vfs::mount_changed();
        Ok(())
    }

    /// Returns the volumes unmounted here: others may still have them.
    pub fn umount(&self, at: Pos, detach: bool) -> Result<Vec<u16>, i64> {
        let mut t = self.table.lock();
        let e = self.topmost(&t, at)?; // `at` is gone now: only others count as users
        if matches!(e.on, On::Root) || e.locked { return Err(EINVAL); }
        let id = e.mnt.id;
        let tree = t.tree(id);
        // (the table and `e`)
        if !detach && (tree.len() > 1 || Arc::strong_count(&e.mnt) > 2) { return Err(EBUSY); }
        let (on, rel) = (e.on.clone(), e.rel.clone());
        let parent = t.live.get(&e.parent).map(|p| p.mnt.clone()).filter(|p| p.group() != 0);
        drop(e);
        // the same place in the mounts that hear of it (not if more is mounted there)
        let mut others = Vec::new();
        if let Some(p) = &parent {
            drop(t);
            for s in hearers(p, &rel, &[]) {
                let g = s.ns.table.lock();
                let Some(q) = g.on(s.mnt, &on).filter(|&q| detach || g.children(q).is_empty()) else { continue };
                if !detach && g.live.get(&q).is_some_and(|e| Arc::strong_count(&e.mnt) > 1) { return Err(EBUSY); }
                drop(g);
                others.push((s.ns, q));
            }
            t = self.table.lock();
        }
        let left: Vec<Arc<Mnt>> = tree.iter().filter_map(|i| t.live.get(i)).filter(|e| e.mnt.group() != 0).map(|e| e.mnt.clone()).collect();
        t.unmask(id);
        let mut vols = t.detach(id, tree);
        drop(t);
        let mut left = left;
        for (ns, q) in others {
            let mut g = ns.table.lock();
            let tree = g.tree(q);
            left.extend(tree.iter().filter_map(|i| g.live.get(i)).filter(|e| e.mnt.group() != 0).map(|e| e.mnt.clone()));
            g.unmask(q);
            vols.extend(g.detach(q, tree));
        }
        for m in left { abandon(&m); }
        vfs::mount_changed();
        Ok(vols)
    }

    /// pivot_root(2). Returns the old root and the new one: the caller
    /// moves the tasks that were in the old.
    pub fn pivot(&self, root: &Pos, new: &Pos, old: &Pos) -> Result<(Loc, Loc), i64> {
        let mut t = self.table.lock();
        let (r, n) = (root.last().clone(), new.last().clone());
        let o = t.cross(old.last().clone(), None);
        let (Some(re), Some(ne), true) = (t.live.get(&r.mnt.id).cloned(), t.live.get(&n.mnt.id).cloned(), t.live.contains_key(&o.mnt.id)) else { return Err(EINVAL) };
        if n.mnt.id == r.mnt.id || o.mnt.id == r.mnt.id { return Err(EBUSY); }
        if !r.is_mount_root() || !n.is_mount_root() || ne.locked || matches!(ne.on, On::Root) { return Err(EINVAL); }
        // put_old at or below new_root, and new_root below the root
        if old.floor(new).is_none() || new.floor(root).is_none() || !t.tree(n.mnt.id).contains(&o.mnt.id) || !t.tree(r.mnt.id).contains(&n.mnt.id) { return Err(EINVAL); }
        // none of the three may have to tell others
        if [r.mnt.id, re.parent, ne.parent].iter().any(|i| t.live.get(i).is_some_and(|e| e.mnt.group() != 0)) { return Err(EINVAL); }
        let rel = if o.same(old.last()) { old.in_mount() } else { String::new() };
        t.unmask(n.mnt.id);
        // the new one leaves its place first, then takes that of the old
        let top = matches!(re.on, On::Root);
        t.relocate(n.mnt.id, n.mnt.id, On::Root, String::new());
        t.relocate(r.mnt.id, o.mnt.id, On::Node(o.node), rel);
        t.relocate(n.mnt.id, if top { n.mnt.id } else { re.parent }, re.on, re.rel);
        if let Some(e) = t.live.get_mut(&n.mnt.id) { e.locked = re.locked; }
        if let Some(e) = t.live.get_mut(&r.mnt.id) { e.locked = false; }
        vfs::mount_changed();
        Ok((r, n))
    }

    /// Is a whole instance of this filesystem visible? A new one may show no
    /// more than those there are. Some(flags it must keep). (What is mounted
    /// on it in the tree made at boot is in the new one as well.)
    pub fn visible(&self, node: &Arc<Node>) -> Option<u32> {
        let t = self.table.lock();
        t.live.values().find(|e| (Arc::ptr_eq(&e.mnt.node, node) || vfs::proc_space(node.ino).is_some() && vfs::proc_space(e.mnt.node.ino).is_some()) && t.children(e.mnt.id).iter().all(|c| t.mount(*c).is_some_and(|c| matches!(c.on, On::Graft { .. }))) && !t.masks.keys().any(|m| m.0 == e.mnt.id)).map(|e| e.mnt.lock.load(Relaxed))
    }
}

// ------------------------------------------------------------ who hears of a mount

/// MS_SHARED, MS_SLAVE, MS_PRIVATE, MS_UNBINDABLE
#[derive(Clone, Copy, PartialEq)]
pub enum How { Shared, Slave, Private, Unbindable }

/// Every mount there is, but those of trees mounted nowhere.
fn everyone() -> Vec<(Option<Arc<MountNs>>, Arc<Mnt>)> {
    let all: Vec<Arc<MountNs>> = ALL.lock().iter().filter_map(|w| w.upgrade()).filter(|n| !n.anon).collect();
    let mut v: Vec<(Option<Arc<MountNs>>, Arc<Mnt>)> = alloc::vec![(None, global_root().mnt)];
    v.extend(BOOT.lock().iter().map(|b| (None, b.2.clone())));
    v.extend(vfs::MOUNTS.lock().iter().map(|m| (None, m.mnt.clone())));
    for ns in all { let t = ns.table.lock(); v.extend(t.live.values().map(|e| (Some(ns.clone()), e.mnt.clone()))); }
    v
}

/// One mount that hears of something: where, and from whom (`from`: 0 the
/// mount it happened on, n the one of step n - 1).
struct Hearer { ns: Arc<MountNs>, mnt: u64, group: u64, rel: String, from: usize, slave: bool }

/// Who hears of what happens at `rel` in mount `on`, one after the other: its
/// group first, then who listens to that, with the groups those are in.
/// (Those of `new` are being mounted now: they do not hear of themselves.)
fn hearers(on: &Arc<Mnt>, rel: &str, new: &[Entry]) -> Vec<Hearer> {
    if on.group() == 0 { return Vec::new(); }
    let full = vfs::normalize("/", &format!("{}{}", on.root, rel));
    // (the global tree shows its own mounts everywhere: it needs no telling)
    let all: Vec<(Arc<MountNs>, Arc<Mnt>, String)> = everyone().into_iter().filter_map(|(ns, m)| {
        if m.id == on.id || m.group() == 0 && m.master() == 0 || new.iter().any(|e| e.mnt.id == m.id) { return None; }
        let rel = beneath(&full, &m.root)?.to_string();
        Some((ns?, m, rel))
    }).collect();
    let mut steps = Vec::new();
    let mut told = BTreeSet::new();
    let mut groups = BTreeSet::new();
    groups.insert(on.group());
    let mut todo = alloc::collections::VecDeque::new();
    todo.push_back((on.group(), 0));
    while let Some((g, from)) = todo.pop_front() {
        for (ns, m, rel) in all.iter().filter(|x| x.1.group() == g) {
            if told.insert(m.id) { steps.push(Hearer { ns: ns.clone(), mnt: m.id, group: g, rel: rel.clone(), from, slave: false }); }
        }
        for (ns, m, rel) in all.iter().filter(|x| x.1.master() == g) {
            // (the first of a group; the others hear it from that one)
            if told.contains(&m.id) || m.group() != 0 && !groups.insert(m.group()) { continue; }
            told.insert(m.id);
            steps.push(Hearer { ns: ns.clone(), mnt: m.id, group: m.group(), rel: rel.clone(), from, slave: true });
            if m.group() != 0 { todo.push_back((m.group(), steps.len())); }
        }
    }
    steps
}

/// `m` is not in its group any more. The last one of it leaves who listened
/// to it to the group it listened to itself.
fn abandon(m: &Arc<Mnt>) -> bool {
    let g = m.group.swap(0, Relaxed);
    if g == 0 { return false; }
    let all = everyone();
    if all.iter().any(|x| x.1.group() == g) { return true; }
    for x in all.iter().filter(|x| x.1.master() == g) { x.1.master.store(m.master(), Relaxed); }
    false
}

fn become_(m: &Arc<Mnt>, how: How) {
    match how {
        How::Shared => m.share(),
        How::Slave => { let g = m.group(); if abandon(m) { m.master.store(g, Relaxed); } }
        How::Private | How::Unbindable => { abandon(m); m.master.store(0, Relaxed); m.unbindable.store(how == How::Unbindable, Relaxed); }
    }
}

/// The same for the mount of the global tree at `path`, and with `all` those
/// below it.
pub fn global_propagation(path: &str, how: How, all: bool) -> Result<(), i64> {
    let mut on: Vec<(String, Arc<Mnt>)> = alloc::vec![(String::from("/"), global_root().mnt)];
    on.extend(statics().into_iter().enumerate().filter_map(|(i, s)| Some((s.0.to_string(), boot_mount(ROOT_ID + 1 + i as u64)?))));
    on.extend(vfs::MOUNTS.lock().iter().map(|m| (m.target.clone(), m.mnt.clone())));
    if !on.iter().any(|m| m.0 == path) { return Err(EINVAL); }
    for (_, m) in on.iter().filter(|m| m.0 == path || all && beneath(&m.0, path).is_some()) { become_(m, how); }
    vfs::mount_changed();
    Ok(())
}
fn boot_mount(id: u64) -> Option<Arc<Mnt>> { BOOT.lock().iter().find(|b| b.2.id == id).map(|b| b.2.clone()) }

/// A mount of the global tree at `target`: shared if what it is on is.
pub fn joined(target: &str, mnt: &Arc<Mnt>) {
    let up = vfs::MOUNTS.lock().iter().filter(|m| m.mnt.id != mnt.id && beneath(target, &m.target).is_some()).max_by_key(|m| m.target.len()).map(|m| m.mnt.clone());
    let up = up.or_else(|| statics().into_iter().enumerate().filter(|(_, s)| beneath(target, s.0).is_some()).max_by_key(|(_, s)| s.0.len()).and_then(|(i, _)| boot_mount(ROOT_ID + 1 + i as u64)));
    if up.unwrap_or_else(|| global_root().mnt).group() != 0 { mnt.share(); }
}

/// MOVE_MOUNT_SET_GROUP: `to`, which is in none, hears and is heard as `from`.
pub fn same_group(from: &Loc, to: &Loc) -> Result<(), i64> {
    if !from.is_mount_root() || !to.is_mount_root() { return Err(EINVAL); }
    let (f, t) = (&from.mnt, &to.mnt);
    if f.group() == 0 && f.master() == 0 || t.group() != 0 || t.master() != 0 || f.fstype != t.fstype || f.source != t.source || beneath(&t.root, &f.root).is_none() { return Err(EINVAL); }
    t.group.store(f.group(), Relaxed);
    t.master.store(f.master(), Relaxed);
    vfs::mount_changed();
    Ok(())
}

// ------------------------------------------------------------ views

/// unshare(CLONE_NEWNS), clone: the view and working directory of a task
/// in a new namespace that `owner` owns, made from its present ones.
pub fn unshare(view: Option<&View>, cwd: (&str, Option<&Loc>), cwd_at: Option<&Arc<Pos>>, owner: UserNsRef) -> Result<(Arc<View>, Option<Arc<Pos>>), i64> {
    if let Some(ns) = view.and_then(|v| v.ns.as_ref()) {
        let v = view.unwrap();
        let (new, map) = ns.copy(owner.clone());
        if !same_ns(&ns.owner, &owner) { new.lock_all(); for m in map.values() { m.listen(); } }
        let moved = |p: &Pos| -> Option<Arc<Pos>> {
            if !p.ns.as_ref().is_some_and(|n| Arc::ptr_eq(n, ns)) { return None; }
            // only from the last mount on: above it can be detached ones
            let mut chain: Vec<(String, Loc)> = Vec::new();
            for (n, l) in p.chain.iter().rev() {
                let Some(m) = map.get(&l.mnt.id) else { break };
                chain.push((n.clone(), Loc { node: l.node.clone(), mnt: m.clone() }));
            }
            chain.reverse();
            if chain.is_empty() { None } else { Some(Arc::new(Pos { ns: Some(new.clone()), chain })) }
        };
        let root = moved(&v.root).ok_or(EINVAL)?;
        let cwd = cwd_at.map(|c| moved(c).unwrap_or_else(|| c.clone()));
        return Ok((Arc::new(View::new(Some(new), root, v.jail)), cwd));
    }
    let new = MountNs::from_global(owner.clone());
    if owner.is_some() { new.lock_all(); for e in new.table.lock().live.values() { e.mnt.listen(); } }
    let first = new.table.lock().live.values().find(|e| matches!(e.on, On::Root)).map(|e| Loc::root_of(&e.mnt)).ok_or(EINVAL)?;
    let top = Pos::at(Some(new.clone()), first);
    // the same places by path, if they are still there
    let find = |p: &str, node: Option<&Arc<Node>>| -> Option<Arc<Pos>> {
        let Ok(Found { pos, missing: None, file: None }) = walk(&top, top.clone(), 0, p, true, None) else { return None };
        if node.is_some_and(|n| !Arc::ptr_eq(n, &pos.last().node)) { return None; }
        Some(Arc::new(pos))
    };
    let root = match view { Some(v) => find(&v.root.names(1), Some(&v.root.last().node)).ok_or(EINVAL)?, None => Arc::new(top.clone()) };
    let old = match cwd_at { Some(c) => find(&c.names(1), Some(&c.last().node)).or_else(|| Some(c.clone())), None => {
        // (by where it is now: its name may lead somewhere else)
        let now = cwd.1.and_then(|l| settle(cwd.0, l)).map(|p| p.global_path());
        find(now.as_deref().unwrap_or(cwd.0), cwd.1.filter(|l| !l.mnt.is_proc()).map(|l| &l.node))
    } };
    let cwd = old.or_else(|| Some(root.clone()));
    Ok((Arc::new(View::new(Some(new), root, view.is_some_and(|v| v.jail))), cwd))
}

/// Is the task's root something else than its namespace's?
pub fn chrooted(v: &View) -> bool {
    match &v.ns {
        None => !v.root.last().same(&global_root()),
        Some(ns) => { let t = ns.table.lock(); !t.live.values().any(|e| matches!(e.on, On::Root) && Loc::root_of(&e.mnt).same(v.root.last())) }
    }
}

/// A task's root after pivot_root made `new` the root of `ns`.
pub fn pivoted(ns: &Arc<MountNs>, new: &Loc) -> Arc<Pos> { Arc::new(Pos::at(Some(ns.clone()), new.clone())) }
pub fn is_at(p: &Pos, l: &Loc) -> bool { p.last().same(l) }

// ------------------------------------------------------------ the walk

pub struct Found {
    pub pos: Pos,
    /// the last component, if nothing has that name
    pub missing: Option<String>,
    /// a pipe or socket, by its link in /proc/self/fd
    pub file: Option<super::file::FileRef>,
}

/// Ids and rights the walk is made with (None: the kernel's).
pub type Walker<'a> = Option<&'a dyn Fn(&Node) -> bool>;

/// `walk` from a working directory or descriptor: not above the root if it
/// is below that, and not above itself if it is somewhere else.
pub fn walk_from(root: &Pos, start: Pos, path: &str, follow: bool, may_search: Walker) -> Result<Found, i64> {
    let floor = start.floor(root).unwrap_or(start.chain.len() - 1);
    walk(root, start, floor, path, follow, may_search)
}

const EXDEV: i64 = -18;
// RESOLVE_* of openat2
pub const NO_XDEV: u32 = 1;
pub const NO_MAGICLINKS: u32 = 2;
pub const NO_SYMLINKS: u32 = 4;
pub const BENEATH: u32 = 8;
pub const IN_ROOT: u32 = 0x10;
pub const CACHED: u32 = 0x20;

/// `walk_from` with the rules of openat2: staying below `start` (BENEATH: an
/// error to leave it, IN_ROOT: it is the root), on one mount, without links.
pub fn walk_how(root: &Pos, start: Pos, path: &str, follow: bool, may_search: Walker, how: u32) -> Result<Found, i64> {
    if how & IN_ROOT != 0 {
        let (own, floor) = (start.clone(), start.chain.len() - 1);
        return steps(&own, start, floor, path, follow, may_search, how);
    }
    let floor = if how & BENEATH != 0 { start.chain.len() - 1 } else { start.floor(root).unwrap_or(start.chain.len() - 1) };
    steps(root, start, floor, path, follow, may_search, how)
}

/// A file or directory was deleted: what other namespaces have mounted on it
/// goes too, as on Linux. (`ip netns del` counts on it: a program started in
/// another network has a copy of every network's mount, and would keep it.)
pub fn deleted(dir: &Arc<Node>, name: &str, node: &Arc<Node>, last: bool) {
    let all: Vec<Arc<MountNs>> = ALL.lock().iter().filter_map(|w| w.upgrade()).collect();
    for ns in all {
        let Some(mut t) = crate::swift::patient(&ns.table) else { continue };
        let on: Vec<u64> = t.live.values().filter(|e| match &e.on { On::Root => false, On::Node(n) => last && Arc::ptr_eq(n, node), On::Graft { dir: d, name: n, .. } => Arc::ptr_eq(d, dir) && n == name }).map(|e| e.mnt.id).collect();
        if on.is_empty() { continue; }
        for id in on { let tree = t.tree(id); t.detach(id, tree); }
        let d = addr(dir);
        t.masks.retain(|k, _| k.1 != d || k.2 != name);
        drop(t);
        vfs::mount_changed();
    }
}

/// Is entry `name` of `dir` a mount of the global tree?
pub fn is_graft(dir: &Arc<Node>, name: &str) -> bool { over(dir, name).is_some() }

/// Follow `path` from `start`, ".." not going above chain index `floor`,
/// absolute symlinks starting again at `root`.
pub fn walk(root: &Pos, start: Pos, floor: usize, path: &str, follow: bool, may_search: Walker) -> Result<Found, i64> {
    steps(root, start, floor, path, follow, may_search, 0)
}

fn steps(root: &Pos, start: Pos, floor: usize, path: &str, follow: bool, may_search: Walker, how: u32) -> Result<Found, i64> {
    if how & BENEATH != 0 && path.starts_with('/') { return Err(EXDEV); }
    if how & NO_XDEV != 0 && path.starts_with('/') && root.last().mnt.id != start.last().mnt.id { return Err(EXDEV); }
    let mut todo: Vec<String> = path.split('/').rev().filter(|c| !c.is_empty() && *c != ".").map(String::from).collect();
    let (mut ns, mut chain, mut floor) = if path.starts_with('/') { (root.ns.clone(), root.chain.clone(), root.chain.len() - 1) } else { (start.ns, start.chain, floor) };
    let mut links = 0;
    // ("link/." is what the link leads to)
    let follow = follow || path.trim_end_matches('/').ends_with("/.");
    while let Some(c) = todo.pop() {
        let cur = chain[chain.len() - 1].1.clone();
        if !cur.node.is_dir() { return Err(ENOTDIR); }
        if may_search.is_some_and(|f| !f(&cur.node)) { return Err(EACCES); }
        if c == ".." {
            if chain.len() - 1 <= floor && how & BENEATH != 0 { return Err(EXDEV); }
            if chain.len() - 1 > floor {
                chain.pop();
                let i = chain.len() - 1;
                // the parent may have been mounted over since
                if let (Some(n), true) = (&ns, i > floor) { chain[i].1 = n.cross(chain[i].1.clone(), None); }
                if how & NO_XDEV != 0 && chain[i].1.mnt.id != cur.mnt.id { return Err(EXDEV); }
            }
            continue;
        }
        if c.len() > 255 || chain.len() >= MAX_DEPTH { return Err(-36); }
        let Some(node) = vfs::child(&cur.node, &c) else {
            let e = crate::fs::fuse::why(&cur.node);
            if e != ENOENT { return Err(e); }
            if !todo.is_empty() { return Err(ENOENT); }
            // a directory that was removed takes no new entries
            if cur.node.inner.lock().nlink == 0 { return Err(ENOENT); }
            return Ok(Found { pos: Pos { ns, chain }, missing: Some(c), file: None });
        };
        let link = match &node.inner.lock().kind { Kind::Symlink(t) => Some(t.clone()), _ => None };
        if let (Some(t), true) = (link, follow || !todo.is_empty()) {
            links += 1;
            if links > MAX_LINKS || how & NO_SYMLINKS != 0 || cur.mnt.flags() & NOSYMFOLLOW != 0 { return Err(ELOOP); }
            // the links of /proc/PID that are the thing itself
            if how != 0 && magic(&chain) {
                if how & NO_MAGICLINKS != 0 { return Err(ELOOP); }
                if how & (BENEATH | IN_ROOT | NO_XDEV) != 0 { return Err(EXDEV); }
            }
            if let Some(f) = own_fd(&chain, &c)? {
                let Some(p) = file_pos(&f) else {
                    return if todo.is_empty() { Ok(Found { pos: Pos { ns, chain }, missing: None, file: Some(f) }) } else { Err(ENOTDIR) };
                };
                // /proc/self/fd/N is the open file itself, not its path
                match p.floor(root) { Some(i) => floor = i, None => floor = p.chain.len() - 1 }
                (ns, chain) = (p.ns, p.chain);
                continue;
            }
            if let Some((path, at, l)) = own_exe(&chain, &c)? {
                let p = match at { Some(p) => (*p).clone(), None => Pos::alone(&path, l) };
                match p.floor(root) { Some(i) => floor = i, None => floor = p.chain.len() - 1 }
                (ns, chain) = (p.ns, p.chain);
                continue;
            }
            if let Some(p) = own_place(&chain, &c)? {
                match p.floor(root) { Some(i) => floor = i, None => floor = p.chain.len() - 1 }
                (ns, chain) = (p.ns, p.chain);
                continue;
            }
            if t.is_empty() { return Err(ENOENT); }
            if todo.is_empty() && may_search.is_some() && !vfs::trusted(&cur.node, &node) { return Err(EACCES); }
            if t.starts_with('/') && how & BENEATH != 0 { return Err(EXDEV); }
            if t.starts_with('/') && how & NO_XDEV != 0 && root.last().mnt.id != cur.mnt.id { return Err(EXDEV); }
            if t.starts_with('/') { (ns, chain, floor) = (root.ns.clone(), root.chain.clone(), root.chain.len() - 1); }
            todo.extend(t.split('/').rev().filter(|c| !c.is_empty() && *c != ".").map(String::from));
            continue;
        }
        let l = Loc { node, mnt: cur.mnt.clone() };
        let l = match &ns {
            Some(n) => n.cross(l, Some((&cur.node, &c))),
            None => match over(&cur.node, &c) { Some(m) => Loc { node: l.node, mnt: m }, None => l },
        };
        if how & NO_XDEV != 0 && l.mnt.id != cur.mnt.id { return Err(EXDEV); }
        chain.push((c, l));
    }
    Ok(Found { pos: Pos { ns, chain }, missing: None, file: None })
}

/// Is this a directory of /proc whose links are not followed by their text?
fn magic(chain: &[(String, Loc)]) -> bool {
    chain.iter().position(|(_, l)| vfs::proc_space(l.node.ino).is_some()).is_some_and(|i| chain.len() - 1 > i)
}

/// The program of the task `who` (a name in /proc), if the caller may see it:
/// its path, its place and the file itself. `space`: whose /proc it is.
/// EACCES: it is there, but not for the caller (programs tell that from
/// ENOENT, a task that ended).
pub type Exe = (String, Option<Arc<Pos>>, Loc);
fn exe_of(who: &str, space: u64) -> Result<Option<Exe>, i64> {
    use crate::proc;
    let Some(pid) = proc::ns::named(who, space) else { return Ok(None) };
    let g = proc::PROCS.lock();
    let (Some(p), Some(me)) = (g.get(&pid), g.get(&proc::current_pid())) else { return Ok(None) };
    if !proc::cred::may_look(me, p) { return Err(EACCES); }
    Ok(p.exe_in.clone().map(|l| (p.exe.clone(), p.exe_at.clone(), l)))
}

/// The task a directory of /proc is about, if `chain` ends in PID/`dir`, or
/// in PID/task/TID/`dir` (then that thread, if `thread`): its name, and whose
/// /proc it is.
fn proc_dir<'a>(chain: &'a [(String, Loc)], thread: bool) -> Option<(&'a str, u64)> {
    let i = chain.iter().rposition(|(_, l)| vfs::proc_space(l.node.ino).is_some())?;
    let space = vfs::proc_space(chain[i].1.node.ino)?;
    let who = match &chain[i + 1..] { [p, _] => p, [p, t, tid, _] if t.0 == "task" => if thread { tid } else { p }, _ => return None };
    Some((&who.0, space))
}

/// The task whose directory in /proc `chain` ends in, PID or PID/task/TID.
fn proc_task(chain: &[(String, Loc)]) -> Option<(&str, u64)> {
    let i = chain.iter().rposition(|(_, l)| vfs::proc_space(l.node.ino).is_some())?;
    let who = match &chain[i + 1..] { [p] => p, [_, t, tid] if t.0 == "task" => tid, _ => return None };
    Some((&who.0, vfs::proc_space(chain[i].1.node.ino)?))
}

/// `name` in /proc/PID: the program.
fn own_exe(chain: &[(String, Loc)], name: &str) -> Result<Option<Exe>, i64> {
    if name != "exe" { return Ok(None); }
    match proc_task(chain) { Some((who, space)) => exe_of(who, space), None => Ok(None) }
}

/// `root` or `cwd` in /proc/PID: the directory itself, whatever its text leads
/// to for the caller, who may live among other mounts.
fn own_place(chain: &[(String, Loc)], name: &str) -> Result<Option<Pos>, i64> {
    use crate::proc;
    if name != "root" && name != "cwd" { return Ok(None); }
    let Some((who, space)) = proc_task(chain) else { return Ok(None) };
    let Some(pid) = proc::ns::named(who, space) else { return Ok(None) };
    let (at, text, here) = {
        let g = proc::PROCS.lock();
        let (Some(t), Some(me)) = (g.get(&pid), g.get(&proc::current_pid())) else { return Ok(None) };
        if !proc::cred::may_look(me, t) { return Err(EACCES); }
        if name == "root" { return Ok(Some(t.view.as_ref().map_or_else(|| Pos::at(None, global_root()), |v| (*v.root).clone()))); }
        (t.cwd_at.clone(), t.cwd.clone(), t.cwd_in.clone())
    };
    Ok(at.map(|p| (*p).clone()).or_else(|| here.map(|l| place(&text, &l))))
}

/// `name` in the directory /proc/PID/fd: that file; in /proc/PID/ns: that
/// namespace.
fn own_fd(chain: &[(String, Loc)], name: &str) -> Result<Option<super::file::FileRef>, i64> {
    let dir = chain.last().map_or("", |c| c.0.as_str());
    if dir != "fd" && dir != "ns" { return Ok(None); }
    let Some((who, space)) = proc_dir(chain, dir == "ns") else { return Ok(None) };
    fd_of(who, space, dir == "ns", name)
}
/// The open file `name` (or the namespace) of the task `who` in the /proc of `space`.
fn fd_of(who: &str, space: u64, ns: bool, name: &str) -> Result<Option<super::file::FileRef>, i64> {
    use crate::proc;
    let Some(pid) = proc::ns::named(who, space) else { return Ok(None) };
    if ns { return match proc::ns::open(pid, name) { Ok(f) => Ok(Some(f)), Err(-1) => Err(EACCES), Err(_) => Ok(None) }; }
    let Ok(fd) = name.parse::<usize>() else { return Ok(None) };
    let files = {
        let g = proc::PROCS.lock();
        let (Some(t), Some(me)) = (g.get(&pid), g.get(&proc::current_pid())) else { return Ok(None) };
        if !proc::cred::may_look(me, t) { return Err(EACCES); }
        t.files.clone()
    };
    let f = files.lock().fds.get(fd).cloned().flatten();
    Ok(f)
}

/// Where an open file is.
pub fn file_pos(f: &super::file::FileRef) -> Option<Pos> {
    let (at, path) = { let g = f.lock(); (g.at.clone(), g.path.clone()) };
    if let Some(p) = at { return Some((*p).clone()); }
    // (the walk is made with the file unlocked)
    Some(place(&path, &super::file::loc(f)?))
}

/// The place `l` of the global tree with the directories above it. `text` is
/// the path it was reached by; others may have given that name to something
/// else since, and then it is looked for near there.
pub fn settle(text: &str, l: &Loc) -> Option<Pos> {
    let r = Pos::at(None, global_root());
    let walk = |t: &str, follow| match steps(&r, r.clone(), 0, t, follow, None, NO_MAGICLINKS) {
        // (what is in /proc/PID is another node each time)
        Ok(Found { pos, missing: None, file: None }) if pos.last().same(l) || l.mnt.is_proc() && pos.last().mnt.id == l.mnt.id => Some(pos),
        _ => None,
    };
    walk(text, true).or_else(|| walk(text, false)).or_else(|| walk(&moved(text, &l.node)?, true))
}
/// The same, or `l` alone, with nothing above it, if it cannot be found.
pub fn place(text: &str, l: &Loc) -> Pos { settle(text, l).unwrap_or_else(|| Pos::alone(text, l.clone())) }

/// Where directory `node` is, which had the path `text` before it or one above
/// it was renamed: most often it is still near.
fn moved(text: &str, node: &Arc<Node>) -> Option<String> {
    { let g = node.inner.lock(); if g.nlink == 0 || !matches!(g.kind, Kind::Dir(_)) { return None; } }
    let mut up = alloc::vec![(String::new(), vfs::root())];
    for c in text.split('/').filter(|c| !c.is_empty()) {
        let (path, dir) = &up[up.len() - 1];
        let Some(n) = vfs::child(dir, c).filter(|n| n.is_dir()) else { break };
        let path = format!("{}/{}", path, c);
        up.push((path, n));
    }
    // (looking through a whole disk would keep the others waiting)
    let mut left = 4096;
    up.iter().rev().find_map(|(path, dir)| find_near(dir, node, &mut left).map(|p| format!("{}{}", path, p)))
}

// ------------------------------------------------------------ /proc/mounts, mountinfo

pub struct Row { pub id: u64, pub parent: u64, pub root: String, pub point: String, pub fstype: String, pub source: String, pub opts: String, /** the fields of mountinfo before the dash */ pub more: String, pub mnt: Option<Arc<Mnt>> }

fn more(m: &Mnt) -> String {
    let mut s = String::new();
    if m.group() != 0 { s = format!("shared:{} ", m.group()); }
    if m.master() != 0 { s = format!("{}master:{} ", s, m.master()); }
    if m.unbindable.load(Relaxed) { s.push_str("unbindable "); }
    s
}

fn opts(f: u32, vol: Option<u16>) -> String {
    // a volume has options of its own (uid, masks)
    let (ro, more) = vol.map_or((false, String::new()), super::volume::mount_opts);
    let mut s = String::from(if ro || f & RO != 0 { "ro" } else { "rw" });
    for (b, n) in [(NOSUID, ",nosuid"), (NODEV, ",nodev"), (NOEXEC, ",noexec"), (NOATIME, ",noatime"), (NODIRATIME, ",nodiratime"), (NOSYMFOLLOW, ",nosymfollow")] { if f & b != 0 { s.push_str(n); } }
    if f & (NOATIME | STRICTATIME) == 0 { s.push_str(",relatime"); }
    s.push_str(&more);
    s
}

/// The mounts a task with this view sees, with paths from its root.
pub fn rows(view: Option<&View>) -> Vec<Row> {
    let row = |m: &Arc<Mnt>, parent: u64, point: String| Row { mnt: Some(m.clone()), id: m.id, parent, root: m.root.clone(), point, fstype: m.fstype.clone(), source: m.source.clone(), opts: opts(m.flags(), m.vol()), more: more(m) };
    let Some(v) = view else { return global_rows() };
    let base = v.root.in_mount();
    let top = v.root.last().mnt.id;
    if v.ns.is_none() {
        // a chroot in the initial namespace: what is below its root
        let real = v.root.global_path();
        let mut out: Vec<Row> = Vec::new();
        for mut r in global_rows() {
            let p = match beneath(&r.point, &real) { Some("") => String::from("/"), Some(x) => x.to_string(), None => continue };
            r.point = p;
            out.push(r);
        }
        // the root itself, even if it is not a mount point
        if !out.iter().any(|r| r.point == "/") {
            let mut r = row(&v.root.last().mnt, ROOT_ID, String::from("/"));
            r.root = vfs::normalize("/", &format!("{}{}", r.root, base));
            out.insert(0, r);
        }
        return out;
    }
    let t = v.ns.as_ref().unwrap().table.lock();
    // where each mount is, from the mount the task's root is in (None: not
    // below it); every one is worked out once
    let mut at: BTreeMap<u64, Option<String>> = BTreeMap::new();
    at.insert(top, Some(String::new()));
    let mut out = Vec::new();
    for e in t.live.values() {
        let mut up = Vec::new();
        let mut cur = e;
        while !at.contains_key(&cur.mnt.id) {
            up.push(cur);
            match t.live.get(&cur.parent) { Some(p) if !matches!(cur.on, On::Root) => cur = p, _ => { at.insert(cur.mnt.id, None); up.pop(); } }
        }
        while let Some(x) = up.pop() { let p = at[&x.parent].as_ref().map(|p| format!("{}{}", p, x.rel)); at.insert(x.mnt.id, p); }
        let Some(path) = &at[&e.mnt.id] else { continue };
        if e.mnt.id == top { out.push(row(&e.mnt, e.parent, String::from("/"))); continue; }
        let p = if base.is_empty() { path.as_str() } else { match beneath(path, &base) { Some(p) => p, None => continue } };
        out.push(row(&e.mnt, e.parent, if p.is_empty() { String::from("/") } else { p.to_string() }));
    }
    out
}

fn global_rows() -> Vec<Row> {
    let (src, fst) = root_source();
    let mut out = alloc::vec![Row { mnt: Some(global_root().mnt), id: ROOT_ID, parent: 1, root: String::from("/"), point: String::from("/"), fstype: fst.to_string(), source: src, opts: opts(0, None), more: more(&global_root().mnt) }];
    let mut add = |id: u64, root: &str, point: &str, fst: &str, src: &str, opts: String, mnt: Option<Arc<Mnt>>| {
        let more = mnt.as_ref().map_or(String::new(), |m| more(m));
        let parent = out.iter().rev().filter(|r| beneath(point, &r.point).is_some()).max_by_key(|r| r.point.len()).map_or(ROOT_ID, |r| r.id);
        out.push(Row { id, parent, root: root.to_string(), point: point.to_string(), fstype: fst.to_string(), source: src.to_string(), opts, more, mnt });
    };
    for (i, (t, fst, src, f)) in statics().into_iter().enumerate() { add(ROOT_ID + 1 + i as u64, "/", t, fst, src, opts(f, None), boot_mount(ROOT_ID + 1 + i as u64)); }
    for m in vfs::MOUNTS.lock().iter() {
        add(m.mnt.id, &m.mnt.root, &m.target, &m.mnt.fstype, &m.mnt.source, opts(m.mnt.flags(), m.mnt.vol()), Some(m.mnt.clone()));
    }
    out
}

/// Is there a mount with this number in the namespace, seen from this root or not?
pub fn there(view: Option<&View>, id: u64) -> bool {
    match view.and_then(|v| v.ns.as_ref()) { Some(ns) => ns.table.lock().live.contains_key(&id), None => global_rows().iter().any(|r| r.id == id) }
}

/// Blanks and backslashes in a field, as the kernel writes them.
fn esc(s: &str) -> String {
    let mut o = String::new();
    for c in s.chars() { match c { ' ' => o.push_str("\\040"), '\t' => o.push_str("\\011"), '\n' => o.push_str("\\012"), '\\' => o.push_str("\\134"), c => o.push(c) } }
    if o.is_empty() { o.push_str("none"); }
    o
}

pub fn proc_mounts(view: Option<&View>, s: &mut String) {
    use core::fmt::Write;
    for r in rows(view) { let _ = writeln!(s, "{} {} {} {} 0 0", esc(&r.source), esc(&r.point), r.fstype, r.opts); }
}

pub fn mountinfo(view: Option<&View>, s: &mut String) {
    use core::fmt::Write;
    for r in rows(view) {
        let rw = if r.opts.starts_with("ro") { "ro" } else { "rw" };
        let dev = match &r.mnt { Some(m) => m.dev(), None => r.source.strip_prefix("/dev/").and_then(crate::drivers::block::find).map_or(r.id, crate::drivers::block::rdev) };
        let _ = writeln!(s, "{} {} {}:{} {} {} {} {}- {} {} {}", r.id, r.parent, crate::drivers::block::split(dev).0, crate::drivers::block::split(dev).1, esc(&r.root), esc(&r.point), r.opts, r.more, r.fstype, esc(&r.source), rw);
    }
}

pub fn check_rw(m: Option<&Arc<Mnt>>) -> Result<(), i64> { if m.is_some_and(|m| m.ro()) { Err(EROFS) } else { Ok(()) } }

/// The path of something as a task with this view sees it: `path` is what
/// its opener saw, `at` where it is. One that does not lead there says so:
/// it must not name another file of the reader's.
pub fn show_path(path: &str, at: Option<&Pos>, view: Option<&View>) -> String {
    match (at, view) {
        (Some(p), Some(v)) => { let (s, ok) = p.show(&v.root); if ok { s } else { format!("(unreachable){}", s) } }
        (Some(p), None) => { let (s, ok) = p.show(&Pos::at(None, global_root())); if ok { s } else { format!("(unreachable){}", s) } }
        (None, Some(v)) if v.ns.is_none() => match beneath(path, &v.root.global_path()) { Some("") => String::from("/"), Some(s) => s.to_string(), None => path.to_string() },
        _ => path.to_string(),
    }
}
