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
pub enum Device { Console, Null, Zero, Random, Kmsg, Fb, Kbd, Full, Tun, Blk(u16), BootFile(u8), Input(u8), Ptmx, PtyM(u16), Pts(u16) }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProcFile { Meminfo, Uptime, Cpuinfo, Version, Cmdline, Mounts, Pci, Loadavg, Stat, Filesystems,
    NetDev, NetRoute, NetArp, NetTcp, NetUdp, NetTcp6, NetUdp6, NetIfInet6, NetIpv6Route, NetUnix, NetWireless, Interrupts, Swaps, Partitions, RootImage, WlanDevs,
    PidStat(u32), PidStatus(u32), PidCmdline(u32), PidComm(u32), PidMaps(u32), PidEnviron(u32), PidMounts(u32) }

pub enum Kind {
    File(Vec<u8>),
    Dir(BTreeMap<String, Arc<Node>>),
    Dev(Device),
    Proc(ProcFile),
    Symlink(String),
    /// AF_UNIX socket bound to a path
    Socket(usize),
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
}

/// `dirty_from` value of a node whose data is saved.
pub const CLEAN: usize = usize::MAX;
static NEXT_VER: AtomicU64 = AtomicU64::new(1);

impl Inner {
    /// File data changed from byte `from` on.
    pub fn mark(&mut self, from: usize) {
        self.ver = NEXT_VER.fetch_add(1, Ordering::Relaxed);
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
            inner: Mutex::new(Inner { kind, mode, uid, gid, mtime: crate::time::now(), nlink: 1, ver: NEXT_VER.fetch_add(1, Ordering::Relaxed), dirty_from: 0 }),
        })
    }
    pub fn new_dir(mode: u32, uid: u32, gid: u32) -> Arc<Node> { Node::new(Kind::Dir(BTreeMap::new()), mode, uid, gid) }
    pub fn is_dir(&self) -> bool { matches!(self.inner.lock().kind, Kind::Dir(_)) }
    pub fn type_bits(&self) -> u32 {
        match self.inner.lock().kind {
            Kind::File(_) | Kind::Proc(_) => S_IFREG,
            Kind::Dir(_) => S_IFDIR,
            Kind::Dev(Device::Blk(_)) => S_IFBLK,
            Kind::Dev(Device::BootFile(_)) => S_IFREG,
            Kind::Dev(_) => S_IFCHR,
            Kind::Symlink(_) => S_IFLNK,
            Kind::Socket(_) => 0o140000,
        }
    }
    pub fn size(&self) -> u64 {
        match &self.inner.lock().kind {
            Kind::File(d) => d.len() as u64,
            Kind::Dir(m) => m.len() as u64,
            Kind::Symlink(s) => s.len() as u64,
            Kind::Dev(Device::Blk(b)) => crate::drivers::block::size(*b as usize),
            Kind::Dev(Device::BootFile(i)) => crate::fs::persist::boot_file(*i).len() as u64,
            _ => 0,
        }
    }
}

pub static ROOT: Mutex<Option<Arc<Node>>> = Mutex::new(None);
pub static PROC_ROOT_INO: AtomicU64 = AtomicU64::new(u64::MAX);

/// Map a path as seen by the current task (inside its chroot) to a real
/// absolute path.
pub fn chroot_path(virt: &str) -> String {
    let root = crate::proc::CUR_ROOT.try_lock().map(|r| r.clone()).unwrap_or_default();
    if root.is_empty() || root == "/" { return normalize("/", virt); }
    let v = normalize("/", virt);
    if v == "/" { root } else { alloc::format!("{}{}", root, v) }
}

/// Join a chroot root and a virtual path into a real path.
pub fn chroot_join(root: &str, virt: &str) -> String {
    let v = normalize("/", virt);
    if root.is_empty() || root == "/" { v } else if v == "/" { root.to_string() } else { alloc::format!("{}{}", root, v) }
}

/// Inverse of chroot_path (for getcwd, readlink of /proc/self/exe, ...).
pub fn unchroot_path(real: &str, root: &str) -> String {
    if root.is_empty() || root == "/" { return real.to_string(); }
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

pub fn root() -> Arc<Node> { ROOT.lock().as_ref().expect("vfs: no root").clone() }

pub fn init() {
    *ROOT.lock() = Some(Node::new_dir(0o755, 0, 0));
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
    let comps: Vec<&str> = abs.split('/').filter(|c| !c.is_empty()).collect();
    let mut walked = String::new();
    for (i, c) in comps.iter().enumerate() {
        let next = {
            let dynamic = if cur.ino == PROC_ROOT_INO.load(Ordering::Relaxed) { super::procfs::dynamic(c) } else { None };
            match dynamic {
                Some(n) => n,
                None => {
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
    let node = Node::new(kind, mode, uid, gid);
    let mut g = dir.inner.lock();
    match &mut g.kind {
        Kind::Dir(m) => {
            if m.contains_key(&name) { return Err(-17); }
            m.insert(name, node.clone());
        }
        _ => return Err(-20),
    }
    g.mtime = crate::time::now();
    Ok(node)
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
    let mut g = dir.inner.lock();
    match &mut g.kind {
        Kind::Dir(m) => {
            if m.contains_key(&name) { return Err(-17); }
            node.inner.lock().nlink += 1;
            m.insert(name, node);
            Ok(())
        }
        _ => Err(-20),
    }
}

pub fn unlink(abs: &str, want_dir: bool) -> Result<(), i64> {
    crate::fs::persist::touch();
    let (parent, name) = split_parent(abs);
    if name.is_empty() { return Err(-16); } // EBUSY (root)
    let dir = lookup(&parent, true)?;
    let mut g = dir.inner.lock();
    let Kind::Dir(m) = &mut g.kind else { return Err(-20) };
    let node = m.get(&name).cloned().ok_or(-2i64)?;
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
    let mut ni = node.inner.lock();
    ni.nlink = ni.nlink.saturating_sub(1);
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
    // replace an existing non-directory target
    if let Ok(existing) = lookup(to, false) {
        if existing.is_dir() { return Err(-21); }
        unlink(to, false)?;
    }
    let fdir = lookup(&fp, true)?;
    if let Kind::Dir(m) = &mut fdir.inner.lock().kind { m.remove(&fname); }
    if let Kind::Dir(m) = &mut tdir.inner.lock().kind { m.insert(tname, node); }
    Ok(())
}

/// Unix permission check. `want`: 4 read, 2 write, 1 exec.
pub fn access(node: &Node, uid: u32, gid: u32, want: u32) -> bool {
    if uid == 0 {
        // root may do anything except execute files without any x bit
        if want & 1 != 0 && !node.is_dir() { return node.inner.lock().mode & 0o111 != 0; }
        return true;
    }
    let g = node.inner.lock();
    let bits = if g.uid == uid { (g.mode >> 6) & 7 } else if g.gid == gid { (g.mode >> 3) & 7 } else { g.mode & 7 };
    bits & want == want
}

/// Write a whole file, creating it if needed (kernel-internal helper).
pub fn write_file(abs: &str, data: &[u8], mode: u32) -> Result<(), i64> {
    let node = match lookup(abs, true) {
        Ok(n) => n,
        Err(_) => create(abs, Kind::File(Vec::new()), mode, 0, 0)?,
    };
    let mut g = node.inner.lock();
    if let Kind::File(d) = &mut g.kind { d.clear(); d.extend_from_slice(data); }
    g.mark(0);
    Ok(())
}

pub fn read_file(abs: &str) -> Option<Vec<u8>> {
    let n = lookup(abs, true).ok()?;
    let g = n.inner.lock();
    if let Kind::File(d) = &g.kind { Some(d.clone()) } else { None }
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
