//! In-memory VFS (the live system's root filesystem). Nodes are reference
//! counted so hard links are simply the same node in several directories.
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

pub const S_IFMT: u32 = 0o170000;
pub const S_IFDIR: u32 = 0o040000;
pub const S_IFREG: u32 = 0o100000;
pub const S_IFCHR: u32 = 0o020000;
pub const S_IFLNK: u32 = 0o120000;
pub const S_IFIFO: u32 = 0o010000;
pub const S_IFBLK: u32 = 0o060000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Device {
    /// virtual terminal tty1..tty6 (0-based)
    Vt(u8), Console, Null, Zero, Random, Kmsg, Fb, Kbd, Full, Tun, Blk(u16), BootFile(u8), Input(u8), Ptmx, PtyM(u16), Pts(u16), Dri,
    /// a sysfs-style attribute file (text read and written whole): drivers::gpu
    Attr(u16),
    /// ALSA: 0 /dev/snd/controlC0, 1 /dev/snd/pcmC0D0p, 2 timer, 3 /dev/snd/pcmC0D0c (drivers::sound)
    Snd(u8),
    /// usbfs /dev/bus/usb/BBB/DDD: bus << 8 | device number (drivers::xhci)
    Usb(u16) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProcFile { Meminfo, Uptime, Cpuinfo, Version, Cmdline, Mounts, Pci, Loadavg, Stat, Filesystems,
    NetDev, NetRoute, NetArp, NetTcp, NetUdp, NetTcp6, NetUdp6, NetIfInet6, NetIpv6Route, NetUnix, NetWireless, NetWlan, Gpu, AcpiDevices, SysvShm, SysvSem, Interrupts, Swaps, Partitions, RootImage, WlanDevs,
    PidStat(u32), PidStatus(u32), PidCmdline(u32), PidComm(u32), PidMaps(u32), PidEnviron(u32), PidMounts(u32),
    PidMountinfo(u32), PidUidMap(u32), PidGidMap(u32), PidSetgroups(u32) }

pub enum Kind {
    File(Vec<u8>),
    Dir(BTreeMap<String, Arc<Node>>),
    Dev(Device),
    Proc(ProcFile),
    Symlink(String),
    /// AF_UNIX socket bound to a path
    Socket(usize),
    /// Regular file kept in shared pages (memfd, /dev/shm, RAM files mapped
    /// MAP_SHARED): every mapping sees the same memory.
    Shm(Arc<crate::mm::shm::ShmObj>),
}

pub struct Inner {
    pub kind: Kind,
    pub mode: u32, // permission bits only
    pub uid: u32,
    pub gid: u32,
    pub mtime: u64,
    pub nlink: u32,
    /// Change version (bumped on every content or metadata change) and the
    /// first byte of file data changed since the last save: both drive the
    /// incremental root journal in fs::persist.
    pub ver: u64,
    pub dirty_from: usize,
    /// Installed root (fs::diskroot): the node lives on the ext3 root
    /// filesystem as inode `disk` (0 = not written yet). `loaded` is false
    /// while a directory's entries or a file's data are still only on disk
    /// (`disk_size` is then the file size). `saved_ver` is the `ver` last
    /// written.
    pub on_disk: bool,
    pub loaded: bool,
    pub disk: u32,
    pub disk_size: u64,
    pub saved_ver: u64,
    /// Live system: the file's data is still only in the boot image, at
    /// offset `img - 1` of the initramfs module (`disk_size` bytes). It is
    /// copied in when the file is first opened, and can be dropped again
    /// while nobody uses it (`img` is cleared once the data is changed).
    pub img: u64,
    /// Secondary volume (fs::volume) the node belongs to; 0 = none.
    pub vol: u16,
    /// Extended attributes ("user.x", "system.posix_acl_access" in the
    /// Linux xattr format, ...). `xa_disk`: the inode on disk has some that
    /// are not read yet; `xa_dirty`: changed since the last sync.
    pub xattrs: Vec<(String, Vec<u8>)>,
    pub xa_disk: bool,
    pub xa_dirty: bool,
}

/// `dirty_from` value of a node whose data is saved.
pub const CLEAN: usize = usize::MAX;
static NEXT_VER: AtomicU64 = AtomicU64::new(1);

impl Inner {
    /// File data changed from byte `from` on.
    pub fn mark(&mut self, from: usize) {
        self.ver = NEXT_VER.fetch_add(1, Ordering::Relaxed);
        self.img = 0;
        if from < self.dirty_from { self.dirty_from = from; }
        crate::fs::persist::touch();
    }
    /// Only metadata (mode, owner, times) changed.
    pub fn mark_meta(&mut self) {
        self.ver = NEXT_VER.fetch_add(1, Ordering::Relaxed);
        crate::fs::persist::touch();
    }
}

pub struct Node {
    pub ino: u64,
    pub inner: Mutex<Inner>,
}

static NEXT_INO: AtomicU64 = AtomicU64::new(1);

impl Node {
    pub fn new(kind: Kind, mode: u32, uid: u32, gid: u32) -> Arc<Node> {
        Arc::new(Node {
            ino: NEXT_INO.fetch_add(1, Ordering::Relaxed),
            inner: Mutex::new(Inner { kind, mode, uid, gid, mtime: crate::time::now(), nlink: 1, ver: NEXT_VER.fetch_add(1, Ordering::Relaxed), dirty_from: 0,
                on_disk: false, loaded: true, disk: 0, disk_size: 0, saved_ver: 0, img: 0, vol: 0,
                xattrs: Vec::new(), xa_disk: false, xa_dirty: false }),
        })
    }
    pub fn new_dir(mode: u32, uid: u32, gid: u32) -> Arc<Node> { Node::new(Kind::Dir(BTreeMap::new()), mode, uid, gid) }
    pub fn is_dir(&self) -> bool { matches!(self.inner.lock().kind, Kind::Dir(_)) }
    pub fn type_bits(&self) -> u32 {
        match self.inner.lock().kind {
            Kind::File(_) | Kind::Proc(_) | Kind::Shm(_) => S_IFREG,
            Kind::Dir(_) => S_IFDIR,
            Kind::Dev(Device::Blk(_)) => S_IFBLK,
            Kind::Dev(Device::BootFile(_)) | Kind::Dev(Device::Attr(_)) => S_IFREG,
            Kind::Dev(_) => S_IFCHR,
            Kind::Symlink(_) => S_IFLNK,
            Kind::Socket(_) => 0o140000,
        }
    }
    pub fn size(&self) -> u64 {
        let g = self.inner.lock();
        match &g.kind {
            Kind::File(_) if !g.loaded => g.disk_size,
            Kind::File(d) => d.len() as u64,
            Kind::Shm(o) => o.size(),
            Kind::Dir(m) => m.len() as u64,
            Kind::Symlink(s) => s.len() as u64,
            Kind::Dev(Device::Blk(b)) => crate::drivers::block::size(*b as usize),
            Kind::Dev(Device::BootFile(i)) => crate::fs::persist::boot_file(*i).len() as u64,
            Kind::Dev(Device::Attr(_)) => 4096,
            _ => 0,
        }
    }
}

pub static ROOT: Mutex<Option<Arc<Node>>> = Mutex::new(None);
/// /dev/shm: regular files created there are shared memory objects.
pub static SHM_DIR_INO: AtomicU64 = AtomicU64::new(u64::MAX);
pub static PROC_ROOT_INO: AtomicU64 = AtomicU64::new(u64::MAX);

/// Map a path as seen by the current task (inside its chroot or mount
/// namespace) to a real absolute path.
pub fn chroot_path(virt: &str) -> String {
    let root = crate::proc::CUR_ROOT.try_lock().map(|r| r.clone()).unwrap_or_default();
    let v = normalize("/", virt);
    // the private filesystems of mount namespaces are reached only through
    // a namespace's own mount table
    if v.starts_with(NS_MAGIC) { return String::from("/\u{2}"); }
    if root.is_empty() || root == "/" {
        return match cur_ns() { Some(ns) => ns.translate(&v), None => v };
    }
    if v == "/" { root } else { alloc::format!("{}{}", root, v) }
}

/// Join a chroot root and a virtual path into a real path.
pub fn chroot_join(root: &str, virt: &str) -> String {
    let v = normalize("/", virt);
    if root.is_empty() || root == "/" { v } else if v == "/" { root.to_string() } else { alloc::format!("{}{}", root, v) }
}

/// Inverse of chroot_path (for getcwd, readlink of /proc/self/exe, ...).
pub fn unchroot_path(real: &str, root: &str) -> String {
    if root.is_empty() || root == "/" {
        return match cur_ns() { Some(ns) => ns.reverse(real), None => real.to_string() };
    }
    match real.strip_prefix(root) {
        Some("") => "/".to_string(),
        Some(rest) if rest.starts_with('/') => rest.to_string(),
        _ => real.to_string(),
    }
}

// ------------------------------------------------------------ mounts

pub struct Mount { pub target: String, pub source: String, pub fstype: String, pub original: Option<Arc<Node>> }
pub static MOUNTS: Mutex<Vec<Mount>> = Mutex::new(Vec::new());

/// Bind `node` over the directory at `target` (real path).
pub fn mount_node(target: &str, node: Arc<Node>, source: &str, fstype: &str) -> Result<(), i64> {
    let (parent, name) = split_parent(target);
    if name.is_empty() { return Err(-16); }
    let dir = lookup(&parent, true)?;
    ensure_dir(&dir);
    let original = {
        let mut g = dir.inner.lock();
        let Kind::Dir(m) = &mut g.kind else { return Err(-20) };
        let old = m.get(&name).cloned().ok_or(-2i64)?;
        if !old.is_dir() { return Err(-20); }
        m.insert(name, node);
        old
    };
    MOUNTS.lock().push(Mount { target: target.to_string(), source: source.to_string(), fstype: fstype.to_string(), original: Some(original) });
    Ok(())
}

pub fn umount(target: &str) -> Result<(), i64> {
    let mut mounts = MOUNTS.lock();
    let idx = mounts.iter().rposition(|m| m.target == target).ok_or(-22i64)?;
    let m = mounts.remove(idx);
    drop(mounts);
    let (parent, name) = split_parent(target);
    let dir = lookup(&parent, true)?;
    if let (Kind::Dir(map), Some(orig)) = (&mut dir.inner.lock().kind, m.original) { map.insert(name, orig); }
    Ok(())
}

pub fn is_mountpoint(target: &str) -> bool { MOUNTS.lock().iter().any(|m| m.target == target) }

// ------------------------------------------------------------ mount namespaces

/// Real paths of the private filesystems (tmpfs) of mount namespaces:
/// "/\u{1}ns/<n>/..." is found through NS_NODES, never in the tree, so
/// sandboxes never show up in the global filesystem or its persistence.
pub const NS_MAGIC: &str = "/\u{1}ns/";
static NS_NODES: Mutex<BTreeMap<u64, alloc::sync::Weak<Node>>> = Mutex::new(BTreeMap::new());
static NS_NEXT: AtomicU64 = AtomicU64::new(1);

/// A mount in a namespace: `target` as the namespace sees it, `real` the
/// kernel path it shows.
#[derive(Clone)]
pub struct NsMount {
    pub id: u32,
    pub target: String,
    pub real: String,
    pub fstype: String,
    pub source: String,
    pub ro: bool,
    /// a private filesystem kept alive by its mounts
    pub node: Option<Arc<Node>>,
}

/// A mount namespace (CLONE_NEWNS): its own mount table on top of the
/// global tree. Without a mount on "/", "/" is the global root.
pub struct MountNs {
    pub id: u64,
    pub mounts: Mutex<Vec<NsMount>>,
    next_id: core::sync::atomic::AtomicU32,
}

pub static CUR_NS: Mutex<Option<Arc<MountNs>>> = Mutex::new(None);

pub fn cur_ns() -> Option<Arc<MountNs>> { CUR_NS.try_lock().and_then(|g| g.clone()) }

fn under(path: &str, prefix: &str) -> Option<usize> {
    if prefix == "/" { return Some(0); }
    if path == prefix { return Some(prefix.len()); }
    if path.starts_with(prefix) && path.as_bytes()[prefix.len()] == b'/' { return Some(prefix.len()); }
    None
}

fn join_rest(base: &str, rest: &str) -> String {
    if rest.is_empty() || rest == "/" { return base.to_string(); }
    if base == "/" { return rest.to_string(); }
    alloc::format!("{}{}", base, rest)
}

impl MountNs {
    pub fn new(from: Option<&MountNs>) -> Arc<MountNs> {
        let mounts = from.map(|f| f.mounts.lock().clone()).unwrap_or_default();
        let next = mounts.iter().map(|m| m.id).max().unwrap_or(1) + 1;
        Arc::new(MountNs { id: NS_NEXT.fetch_add(1, Ordering::Relaxed), mounts: Mutex::new(mounts), next_id: core::sync::atomic::AtomicU32::new(next) })
    }

    /// Namespace path -> real path (the last of the longest mounts wins).
    pub fn translate(&self, v: &str) -> String {
        let m = self.mounts.lock();
        let mut best: Option<(usize, &NsMount)> = None;
        for x in m.iter() {
            if let Some(n) = under(v, &x.target) {
                if best.map_or(true, |(b, _)| x.target.len() >= b) { best = Some((x.target.len(), x)); }
                let _ = n;
            }
        }
        match best {
            Some((_, x)) => { let rest = if x.target == "/" { v } else { &v[x.target.len()..] }; join_rest(&x.real, rest) }
            None => v.to_string(),
        }
    }

    /// Real path -> namespace path, for getcwd and /proc links.
    pub fn reverse(&self, r: &str) -> String {
        let m = self.mounts.lock();
        let root_mounted = m.iter().any(|x| x.target == "/");
        let mut best: Option<(usize, String)> = if root_mounted { None } else { Some((1, r.to_string())) };
        for x in m.iter() {
            if let Some(n) = under(r, &x.real) {
                let len = x.real.len().max(1);
                if best.as_ref().map_or(true, |(b, _)| len >= *b) {
                    let rest = if x.real == "/" { r } else { &r[n..] };
                    best = Some((len, join_rest(&x.target, rest)));
                }
            }
        }
        best.map(|b| b.1).unwrap_or_else(|| r.to_string())
    }

    pub fn add(&self, target: &str, real: String, fstype: &str, source: &str, node: Option<Arc<Node>>) {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let node = node.or_else(|| ns_root_node(&real));
        self.mounts.lock().push(NsMount { id, target: target.to_string(), real, fstype: fstype.to_string(), source: source.to_string(), ro: false, node });
    }

    /// A new private filesystem (tmpfs) mounted at `target`.
    pub fn add_private(&self, target: &str, fstype: &str, source: &str, mode: u32, uid: u32, gid: u32) {
        let node = Node::new_dir(mode, uid, gid);
        let k = NS_NEXT.fetch_add(1, Ordering::Relaxed);
        NS_NODES.lock().insert(k, Arc::downgrade(&node));
        self.add(target, alloc::format!("{}{}", NS_MAGIC, k), fstype, source, Some(node));
    }

    /// umount: the topmost mount at `target`; with MNT_DETACH also the ones
    /// below it. Returns false when nothing is mounted there.
    pub fn remove(&self, target: &str, detach: bool) -> bool {
        let mut m = self.mounts.lock();
        // the namespace's root mount stays (pivot_root(".", ".") already
        // dropped the old root the caller is detaching)
        if target == "/" && m.iter().filter(|x| x.target == "/").count() <= 1 { return m.iter().any(|x| x.target == "/"); }
        let Some(i) = m.iter().rposition(|x| x.target == target) else { return false };
        m.remove(i);
        if detach && target != "/" { m.retain(|x| under(&x.target, target).is_none()); }
        true
    }

    /// pivot_root(new_root, put_old), both namespace paths.
    pub fn pivot(&self, new_root: &str, put_old: &str) {
        let new_real = self.translate(new_root);
        let new_node = ns_root_node(&new_real);
        let mut m = self.mounts.lock();
        let old: Vec<NsMount> = core::mem::take(&mut *m);
        let rebase = |t: &str| -> Option<String> { under(t, new_root).map(|n| if t.len() == n { String::from("/") } else { String::from(&t[n..]) }) };
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        m.push(NsMount { id, target: String::from("/"), real: new_real, fstype: String::from("none"), source: String::from(new_root), ro: false,
            node: new_node });
        let same = put_old == new_root;
        if !same {
            // the old root (and its mounts) appear below put_old
            let put = rebase(put_old).unwrap_or_else(|| String::from(put_old));
            let root_real = old.iter().rev().find(|x| x.target == "/").map(|x| x.real.clone()).unwrap_or_else(|| String::from("/"));
            let id = self.next_id.fetch_add(1, Ordering::Relaxed);
            m.push(NsMount { id, target: put.clone(), real: root_real, fstype: String::from("none"), source: String::from("/"), ro: false, node: None });
            for x in old.iter() {
                if x.target == "/" { continue; }
                let mut y = x.clone();
                y.target = join_rest(&put, &x.target);
                m.push(y);
            }
        }
        // pivot_root(".", "."): the old root is stacked on the new one and
        // detached right away by the caller; it is simply dropped here
        for x in old.iter() {
            if let Some(t) = rebase(&x.target) {
                if t == "/" { continue; }
                let mut y = x.clone();
                y.target = t;
                m.push(y);
            }
        }
    }
}

/// The root of the private namespace filesystem a real path is in.
fn ns_root_node(real: &str) -> Option<Arc<Node>> {
    let rest = real.strip_prefix(NS_MAGIC)?;
    let k: u64 = rest.split('/').next()?.parse().ok()?;
    NS_NODES.lock().get(&k)?.upgrade()
}

/// The node of a private namespace filesystem from its real path.
fn ns_node(abs: &str) -> Option<(Arc<Node>, String)> {
    let rest = abs.strip_prefix(NS_MAGIC)?;
    let (k, tail) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "") };
    let k: u64 = k.parse().ok()?;
    let n = NS_NODES.lock().get(&k)?.upgrade()?;
    Some((n, alloc::format!("{}{}", &abs[..NS_MAGIC.len() + k.to_string().len()], tail)))
}

pub fn root() -> Arc<Node> { ROOT.lock().as_ref().expect("vfs: no root").clone() }

pub fn init() {
    *ROOT.lock() = Some(Node::new_dir(0o755, 0, 0));
}

/// Read a node's directory entries or file data from the root disk if they
/// are not in memory yet.
pub fn ensure(n: &Node) {
    let (loaded, img, vol) = { let g = n.inner.lock(); (g.loaded, g.img, g.vol) };
    if loaded { return; }
    if img != 0 { load_image(n); } else if vol != 0 { crate::fs::volume::load(n); } else { crate::fs::diskroot::load(n); }
}

/// The boot image bytes of a live-system file that is not in memory yet.
pub fn image_data(g: &Inner) -> Option<&'static [u8]> {
    if g.img == 0 { return None; }
    let (base, size) = *crate::fs::persist::IMAGE.lock();
    let off = g.img - 1;
    if base == 0 || off + g.disk_size > size { return None; }
    Some(unsafe { core::slice::from_raw_parts((base + off) as *const u8, g.disk_size as usize) })
}

fn load_image(n: &Node) {
    let mut g = n.inner.lock();
    if g.loaded { return; }
    let Some(src) = image_data(&g) else { g.loaded = true; return };
    let mut d = Vec::new();
    if d.try_reserve_exact(src.len()).is_err() {
        // make room: drop other live files nobody has open
        drop(g);
        crate::fs::diskroot::reclaim();
        g = n.inner.lock();
        if g.loaded { return; }
        if d.try_reserve_exact(src.len()).is_err() {
            crate::klog!("\x1b[31mvfs: out of memory loading a {} KiB file\x1b[0m", src.len() / 1024);
            return; // stays unloaded: reads fail with EIO
        }
    }
    d.extend_from_slice(src);
    if let Kind::File(f) = &mut g.kind { *f = d; }
    g.loaded = true;
}

/// Like `ensure`, for directories only (path walks never read file data).
pub fn ensure_dir(n: &Node) {
    let (need, vol) = { let g = n.inner.lock(); (!g.loaded && matches!(g.kind, Kind::Dir(_)), g.vol) };
    if need { if vol != 0 { crate::fs::volume::load(n); } else { crate::fs::diskroot::load(n); } }
}

/// Grow file data to `len` bytes without aborting the kernel when memory
/// runs out (the caller returns ENOSPC, like a full tmpfs).
pub fn grow(d: &mut Vec<u8>, len: usize) -> bool {
    if len <= d.len() { return true; }
    let extra = len - d.len();
    if d.try_reserve(extra).is_err() && d.try_reserve_exact(extra).is_err() {
        // drop cached data of clean, unopened files on the root disk and retry
        if crate::fs::diskroot::reclaim() == 0 || d.try_reserve_exact(extra).is_err() { return false; }
    }
    d.resize(len, 0);
    true
}

/// A directory's entries changed.
fn dir_changed(g: &mut Inner) {
    g.mtime = crate::time::now();
    g.mark_meta();
}

/// Resolve `abs` below `base` without following symlinks.
pub fn lookup_in(base: &Arc<Node>, abs: &str) -> Option<Arc<Node>> {
    let mut cur = base.clone();
    for c in abs.split('/').filter(|c| !c.is_empty()) {
        ensure_dir(&cur);
        let next = match &cur.inner.lock().kind { Kind::Dir(m) => m.get(c).cloned()?, _ => return None };
        cur = next;
    }
    Some(cur)
}

// ------------------------------------------------------------ path handling

pub fn normalize(cwd: &str, path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    let full = if path.starts_with('/') { path.to_string() } else { alloc::format!("{}/{}", cwd, path) };
    for c in full.split('/') {
        match c {
            "" | "." => {}
            ".." => { parts.pop(); }
            x => parts.push(x),
        }
    }
    let mut s = String::from("/");
    s.push_str(&parts.join("/"));
    s
}

pub fn split_parent(abs: &str) -> (String, String) {
    match abs.rfind('/') {
        Some(0) => ("/".to_string(), abs[1..].to_string()),
        Some(i) => (abs[..i].to_string(), abs[i + 1..].to_string()),
        None => ("/".to_string(), abs.to_string()),
    }
}

/// Resolve an absolute normalized path. Follows symlinks (also the last
/// component when `follow` is set).
pub fn lookup(abs: &str, follow: bool) -> Result<Arc<Node>, i64> { lookup_depth(abs, follow, 0) }

fn lookup_depth(abs: &str, follow: bool, depth: u32) -> Result<Arc<Node>, i64> {
    if depth > 8 { return Err(-40); } // ELOOP
    let mut cur = root();
    let mut walked = String::new();
    let mut abs = abs;
    if abs.starts_with(NS_MAGIC) {
        let (n, _) = ns_node(abs).ok_or(-2i64)?;
        let rest = &abs[NS_MAGIC.len()..];
        let cut = rest.find('/').map(|i| NS_MAGIC.len() + i).unwrap_or(abs.len());
        walked = String::from(&abs[..cut]);
        cur = n;
        abs = &abs[cut..];
    }
    let comps: Vec<&str> = abs.split('/').filter(|c| !c.is_empty()).collect();
    for (i, c) in comps.iter().enumerate() {
        let next = {
            let dynamic = if cur.ino == PROC_ROOT_INO.load(Ordering::Relaxed) { super::procfs::dynamic(c) } else { None };
            match dynamic {
                Some(n) => n,
                None => {
                    ensure_dir(&cur);
                    let g = cur.inner.lock();
                    match &g.kind {
                        Kind::Dir(m) => m.get(*c).cloned().ok_or(-2i64)?,
                        _ => return Err(-20),
                    }
                }
            }
        };
        let last = i + 1 == comps.len();
        let link = if let Kind::Symlink(t) = &next.inner.lock().kind { Some(t.clone()) } else { None };
        if let Some(target) = link {
            if !last || follow {
                let base = if walked.is_empty() { "/".to_string() } else { walked.clone() };
                let mut rest = if target.starts_with('/') { chroot_path(&target) } else { normalize(&base, &target) };
                for r in &comps[i + 1..] { rest.push('/'); rest.push_str(r); }
                return lookup_depth(&normalize("/", &rest), follow, depth + 1);
            }
        }
        walked.push('/');
        walked.push_str(c);
        cur = next;
    }
    Ok(cur)
}

pub fn create(abs: &str, kind: Kind, mode: u32, uid: u32, gid: u32) -> Result<Arc<Node>, i64> {
    crate::fs::persist::touch();
    let (parent, name) = split_parent(abs);
    if name.is_empty() { return Err(-17); }
    if name.len() > 255 { return Err(-36); }
    let dir = lookup(&parent, true)?;
    ensure_dir(&dir);
    let kind = match kind {
        Kind::File(d) if dir.ino == SHM_DIR_INO.load(Ordering::Relaxed) => match crate::mm::shm::ShmObj::from_bytes(&d) {
            Some(o) => Kind::Shm(Arc::new(o)),
            None => return Err(-28),
        },
        k => k,
    };
    let dvol = dir.inner.lock().vol;
    if dvol != 0 {
        if crate::fs::volume::read_only(dvol) { return Err(-30); } // EROFS
        if !crate::fs::volume::allows(dvol, &kind) { return Err(-1); } // EPERM: FAT has no symlinks or device nodes
    }
    let node = Node::new(kind, mode, uid, gid);
    node.inner.lock().vol = dvol;
    let mut g = dir.inner.lock();
    match &mut g.kind {
        Kind::Dir(m) => {
            if m.contains_key(&name) { return Err(-17); }
            m.insert(name.clone(), node.clone());
        }
        _ => return Err(-20),
    }
    crate::fs::anonfd::notify(dir.ino, &name, crate::fs::anonfd::IN_CREATE | if matches!(node.inner.lock().kind, Kind::Dir(_)) { crate::fs::anonfd::IN_ISDIR } else { 0 });
    if g.on_disk {
        let mut n = node.inner.lock();
        if matches!(n.kind, Kind::File(_) | Kind::Dir(_) | Kind::Symlink(_)) { n.on_disk = true; }
    }
    let default_acl = g.xattrs.iter().find(|(k, _)| k == "system.posix_acl_default").map(|(_, v)| v.clone());
    dir_changed(&mut g);
    drop(g);
    if let Some(def) = default_acl { inherit_acl(&node, &def); }
    Ok(node)
}

/// A new node in a directory with a default ACL gets it as its access ACL
/// (restricted by the mode it was created with); directories also inherit
/// the default ACL.
fn inherit_acl(node: &Node, def: &[u8]) {
    let mut g = node.inner.lock();
    if matches!(g.kind, Kind::Symlink(_)) { return; }
    let mode = g.mode;
    let mut acl = def.to_vec();
    let has_mask = acl_entries(&acl).any(|(t, _, _)| t == ACL_MASK);
    let mut o = 4;
    while o + 8 <= acl.len() {
        let tag = u16::from_le_bytes([acl[o], acl[o + 1]]);
        let shift = match tag { ACL_USER_OBJ => Some(6), ACL_MASK => Some(3), ACL_GROUP_OBJ if !has_mask => Some(3), ACL_OTHER => Some(0), _ => None };
        if let Some(sh) = shift {
            let p = u16::from_le_bytes([acl[o + 2], acl[o + 3]]) & ((mode >> sh) & 7) as u16;
            acl[o + 2..o + 4].copy_from_slice(&p.to_le_bytes());
        }
        o += 8;
    }
    g.mode = (g.mode & !0o777) | acl_mode(&acl);
    let dir = matches!(g.kind, Kind::Dir(_));
    g.xattrs.push((String::from("system.posix_acl_access"), acl));
    if dir { g.xattrs.push((String::from("system.posix_acl_default"), def.to_vec())); }
    g.xa_dirty = true;
}

pub const ACL_USER_OBJ: u16 = 1;
pub const ACL_USER: u16 = 2;
pub const ACL_GROUP_OBJ: u16 = 4;
pub const ACL_GROUP: u16 = 8;
pub const ACL_MASK: u16 = 0x10;
pub const ACL_OTHER: u16 = 0x20;

/// (tag, perm, id) of each entry of a Linux xattr ACL (version 2).
pub fn acl_entries(v: &[u8]) -> impl Iterator<Item = (u16, u32, u32)> + '_ {
    let body = if v.len() >= 4 { &v[4..] } else { &v[..0] };
    body.chunks_exact(8).map(|e| (u16::from_le_bytes([e[0], e[1]]), u16::from_le_bytes([e[2], e[3]]) as u32, u32::from_le_bytes([e[4], e[5], e[6], e[7]])))
}

/// A well-formed ACL: version 2, one owner/group/other entry each, a mask
/// when there are named entries.
pub fn acl_valid(v: &[u8]) -> bool {
    if v.len() < 4 || (v.len() - 4) % 8 != 0 || u32::from_le_bytes([v[0], v[1], v[2], v[3]]) != 2 { return false; }
    let (mut uo, mut go, mut ot, mut mask, mut named) = (0, 0, 0, 0, 0);
    for (t, p, _) in acl_entries(v) {
        if p > 7 { return false; }
        match t { ACL_USER_OBJ => uo += 1, ACL_GROUP_OBJ => go += 1, ACL_OTHER => ot += 1, ACL_MASK => mask += 1, ACL_USER | ACL_GROUP => named += 1, _ => return false }
    }
    uo == 1 && go == 1 && ot == 1 && mask <= 1 && (named == 0 || mask == 1)
}

/// Permission bits an access ACL stands for (owner, mask or group, other).
pub fn acl_mode(v: &[u8]) -> u32 {
    let (mut u, mut g, mut m, mut o) = (0, 0, None, 0);
    for (t, p, _) in acl_entries(v) {
        match t { ACL_USER_OBJ => u = p, ACL_GROUP_OBJ => g = p, ACL_MASK => m = Some(p), ACL_OTHER => o = p, _ => {} }
    }
    (u << 6) | (m.unwrap_or(g) << 3) | o
}

/// chmod on a file with an access ACL: the ACL follows the new bits.
pub fn acl_chmod(g: &mut Inner) {
    let mode = g.mode;
    let Some((_, acl)) = g.xattrs.iter_mut().find(|(k, _)| k == "system.posix_acl_access") else { return };
    let has_mask = acl_entries(acl).any(|(t, _, _)| t == ACL_MASK);
    let mut o = 4;
    while o + 8 <= acl.len() {
        let tag = u16::from_le_bytes([acl[o], acl[o + 1]]);
        let shift = match tag { ACL_USER_OBJ => Some(6), ACL_MASK => Some(3), ACL_GROUP_OBJ if !has_mask => Some(3), ACL_OTHER => Some(0), _ => None };
        if let Some(sh) = shift { acl[o + 2..o + 4].copy_from_slice(&(((mode >> sh) & 7) as u16).to_le_bytes()); }
        o += 8;
    }
    g.xa_dirty = true;
}

/// Read a node's extended attributes from disk if they are not in memory.
pub fn ensure_xattrs(n: &Node) {
    let (need, vol) = { let g = n.inner.lock(); (g.xa_disk, g.vol) };
    if need && vol == 0 { crate::fs::diskroot::load_xattrs(n); }
}

pub fn mkdir_p(abs: &str, mode: u32, uid: u32, gid: u32) -> Result<Arc<Node>, i64> {
    let mut cur = String::new();
    let mut node = root();
    for c in abs.split('/').filter(|c| !c.is_empty()) {
        cur.push('/');
        cur.push_str(c);
        node = match lookup(&cur, true) {
            Ok(n) => n,
            Err(_) => create(&cur, Kind::Dir(BTreeMap::new()), mode, uid, gid)?,
        };
    }
    Ok(node)
}

pub fn link(abs: &str, node: Arc<Node>) -> Result<(), i64> {
    crate::fs::persist::touch();
    let (parent, name) = split_parent(abs);
    let dir = lookup(&parent, true)?;
    ensure_dir(&dir);
    let mut g = dir.inner.lock();
    if g.on_disk != node.inner.lock().on_disk || g.vol != node.inner.lock().vol { return Err(-18); } // EXDEV
    if g.vol != 0 { return Err(-1); } // no hard links on secondary volumes
    match &mut g.kind {
        Kind::Dir(m) => {
            if m.contains_key(&name) { return Err(-17); }
            { let mut n = node.inner.lock(); n.nlink += 1; n.mark_meta(); }
            m.insert(name, node);
        }
        _ => return Err(-20),
    }
    dir_changed(&mut g);
    Ok(())
}

pub fn unlink(abs: &str, want_dir: bool) -> Result<(), i64> {
    crate::fs::persist::touch();
    let (parent, name) = split_parent(abs);
    if name.is_empty() { return Err(-16); } // EBUSY (root)
    let dir = lookup(&parent, true)?;
    ensure_dir(&dir);
    { let v = dir.inner.lock().vol; if v != 0 && crate::fs::volume::read_only(v) { return Err(-30); } }
    let node = match &dir.inner.lock().kind { Kind::Dir(m) => m.get(&name).cloned().ok_or(-2i64)?, _ => return Err(-20) };
    ensure_dir(&node);
    let mut g = dir.inner.lock();
    let Kind::Dir(m) = &mut g.kind else { return Err(-20) };
    {
        let ni = node.inner.lock();
        match &ni.kind {
            Kind::Dir(c) => {
                if !want_dir { return Err(-21); }
                if !c.is_empty() { return Err(-39); }
            }
            _ => if want_dir { return Err(-20); },
        }
    }
    m.remove(&name);
    dir_changed(&mut g);
    drop(g);
    crate::fs::anonfd::notify(dir.ino, &name, crate::fs::anonfd::IN_DELETE | if want_dir { crate::fs::anonfd::IN_ISDIR } else { 0 });
    let gone = {
        let mut ni = node.inner.lock();
        ni.nlink = if want_dir { 0 } else { ni.nlink.saturating_sub(1) };
        ni.mark_meta();
        ni.nlink == 0
    };
    if gone { crate::fs::diskroot::orphan(&node); }
    Ok(())
}

pub fn rename(from: &str, to: &str) -> Result<(), i64> {
    crate::fs::persist::touch();
    if to.starts_with(from) && to.as_bytes().get(from.len()) == Some(&b'/') { return Err(-22); }
    let node = lookup(from, false)?;
    let (fp, fname) = split_parent(from);
    let (tp, tname) = split_parent(to);
    let tdir = lookup(&tp, true)?;
    if !tdir.is_dir() { return Err(-20); }
    let fdir = lookup(&fp, true)?;
    ensure_dir(&fdir);
    ensure_dir(&tdir);
    let (fvol, tvol) = (node.inner.lock().vol, tdir.inner.lock().vol);
    if fvol != tvol { return Err(-18); } // EXDEV: mv copies across volumes
    if tvol != 0 && crate::fs::volume::read_only(tvol) { return Err(-30); }
    let (from_disk, to_disk) = (node.inner.lock().on_disk, tdir.inner.lock().on_disk);
    let crossing = from_disk != to_disk && matches!(node.inner.lock().kind, Kind::File(_) | Kind::Dir(_) | Kind::Symlink(_));
    if crossing && from_disk && !crate::fs::diskroot::can_leave(&node) { return Err(-18); }
    if let Ok(existing) = lookup(to, false) {
        if Arc::ptr_eq(&existing, &node) { return Ok(()); }
        if existing.is_dir() { return Err(-21); }
        unlink(to, false)?;
    }
    { let mut g = fdir.inner.lock(); if let Kind::Dir(m) = &mut g.kind { m.remove(&fname); } dir_changed(&mut g); }
    { let mut g = tdir.inner.lock(); if let Kind::Dir(m) = &mut g.kind { m.insert(tname.clone(), node.clone()); } dir_changed(&mut g); }
    crate::fs::anonfd::notify(fdir.ino, &fname, crate::fs::anonfd::IN_MOVED_FROM);
    crate::fs::anonfd::notify(tdir.ino, &tname, crate::fs::anonfd::IN_MOVED_TO);
    // a moved directory's ".." changes
    node.inner.lock().mark_meta();
    if crossing { crate::fs::diskroot::convert(&node, to_disk); }
    Ok(())
}

/// Unix permission check. `want`: 4 read, 2 write, 1 exec.
pub fn access(node: &Node, uid: u32, gid: u32, want: u32) -> bool {
    if want & 2 != 0 { let v = node.inner.lock().vol; if v != 0 && crate::fs::volume::read_only(v) { return false; } }
    if uid == 0 {
        // root may do anything except execute files without any x bit
        if want & 1 != 0 && !node.is_dir() { return node.inner.lock().mode & 0o111 != 0; }
        return true;
    }
    ensure_xattrs(node);
    let (ouid, ogid, mode, acl) = {
        let g = node.inner.lock();
        (g.uid, g.gid, g.mode, g.xattrs.iter().find(|(k, _)| k == "system.posix_acl_access").map(|(_, v)| v.clone()))
    };
    if ouid == uid { return ((mode >> 6) & 7) & want == want; }
    let groups: Vec<u32> = if crate::proc::current_pid() != 0 { crate::proc::with_current(|p| p.groups.clone()) } else { Vec::new() };
    let in_group = |x: u32| x == gid || groups.contains(&x);
    if let Some(acl) = acl {
        // POSIX.1e: named user, then any matching group entry, then other
        let mask = acl_entries(&acl).find(|e| e.0 == ACL_MASK).map_or(7, |e| e.1);
        if let Some(e) = acl_entries(&acl).find(|e| e.0 == ACL_USER && e.2 == uid) { return (e.1 & mask) & want == want; }
        let mut matched = false;
        for (t, p, id) in acl_entries(&acl) {
            let hit = match t { ACL_GROUP_OBJ => in_group(ogid), ACL_GROUP => in_group(id), _ => false };
            if hit {
                matched = true;
                if (p & mask) & want == want { return true; }
            }
        }
        if matched { return false; }
        return acl_entries(&acl).find(|e| e.0 == ACL_OTHER).map_or(0, |e| e.1) & want == want;
    }
    let bits = if in_group(ogid) { (mode >> 3) & 7 } else { mode & 7 };
    bits & want == want
}

/// Write a whole file, creating it if needed (kernel-internal helper).
pub fn write_file(abs: &str, data: &[u8], mode: u32) -> Result<(), i64> {
    let node = match lookup(abs, true) {
        Ok(n) => n,
        Err(_) => create(abs, Kind::File(Vec::new()), mode, 0, 0)?,
    };
    let mut g = node.inner.lock();
    g.loaded = true;
    match &mut g.kind {
        Kind::File(d) => { d.clear(); d.extend_from_slice(data); }
        Kind::Shm(o) => { o.truncate(0); o.write(0, data); }
        _ => {}
    }
    g.mark(0);
    Ok(())
}

pub fn read_file(abs: &str) -> Option<Vec<u8>> {
    let n = lookup(abs, true).ok()?;
    ensure(&n);
    let g = n.inner.lock();
    if !g.loaded { return None; }
    match &g.kind { Kind::File(d) => Some(d.clone()), Kind::Shm(o) => Some(o.to_vec()), _ => None }
}

pub fn count_nodes(node: &Arc<Node>) -> (usize, u64) {
    let g = node.inner.lock();
    match &g.kind {
        Kind::Dir(m) => {
            let mut n = 1; let mut b = 0;
            for c in m.values() {
                if Arc::ptr_eq(c, node) { continue; }
                let (cn, cb) = count_nodes(c);
                n += cn; b += cb;
            }
            (n, b)
        }
        Kind::File(d) => (1, d.len() as u64),
        _ => (1, 0),
    }
}

impl Device {
    /// The virtual terminal behind a console device (/dev/console is tty1).
    pub fn vt(&self) -> Option<usize> {
        match self { Device::Console => Some(0), Device::Vt(n) => Some(*n as usize), _ => None }
    }
}
