//! File systems on disks (fs::diskfs: ext4 and its elders, NTFS), presented
//! through the VFS: the installed root, and every other disk that is mounted.
//!
//! Directory contents and file data are read from disk the first time they
//! are needed. Changes are made to the VFS nodes in memory and written back
//! by `sync()` (sync(2), the periodic flush, shutdown, too many dirty pages)
//! as one transaction for each disk. Clean file data that no process has open is
//! dropped from memory again when the cache grows past its budget, so the
//! size of the installed system is bounded by the disk, not by RAM.
//!
//! Files of `PAGED_MIN` bytes or more are page-cache objects (mm::shm paged
//! objects): pages are read when touched (with read-ahead for sequential
//! access), written pages are written back in place at the next sync, and
//! clean pages no mapping uses are dropped when memory is short. A single
//! file can be far larger than RAM; writing one only needs memory for the
//! pages written since the last sync.
//!
//! Over the installed root, RAM-only trees (/dev, /proc, /sys, /run, /tmp, ...) are grafted over their
//! directories on disk at boot and never written.
use super::diskfs::{DiskFs, Space};
use super::ext2::{self, Fs, FT_DIR, FT_REG, FT_SYMLINK, S_IFDIR, S_IFLNK, S_IFMT, S_IFREG};
use super::vfs::{self, Kind, Node, CLEAN};
use crate::drivers::block;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use crate::mm::shm::{self, ShmObj};
use spin::Mutex;

/// Files at least this large are page-cache objects.
/// (Programs and libraries: their pages are shared by all who run them.)
pub const PAGED_MIN: u64 = 32 << 10;
/// Every page-cache object (for eviction).
static PAGED: Mutex<Vec<Weak<ShmObj>>> = Mutex::new(Vec::new());

/// A file system on a disk that is in use.
pub struct Disk {
    /// `Inner::vol` of its nodes: 0 is the installed root
    pub id: u16,
    fs: Mutex<Box<dyn DiskFs>>,
    root: Mutex<Option<Arc<Node>>>,
    /// inode -> node, so hard links share one node.
    icache: Mutex<BTreeMap<u32, Weak<Node>>>,
    /// Unlinked nodes whose inode is freed once nobody holds them open.
    orphans: Mutex<Vec<Arc<Node>>>,
    /// Inodes to free at the next sync (subtrees moved off the disk).
    free_inos: Mutex<Vec<u32>>,
    /// Entries of on-disk directories that the VFS does not show (device nodes,
    /// FIFOs and sockets created by another system), by directory node: they
    /// are kept when the directory is rewritten.
    hidden: Mutex<BTreeMap<u64, Vec<(String, u32, u8)>>>,
    /// Directories whose contents could not be read: never rewritten.
    broken: Mutex<BTreeSet<u64>>,
    saved_gen: AtomicU64,
    last_err: AtomicU64,
    sync: Mutex<()>,
}

static DISKS: Mutex<Vec<Arc<Disk>>> = Mutex::new(Vec::new());
static MOUNTED: AtomicBool = AtomicBool::new(false);
/// RAM trees grafted over on-disk directories at boot: (parent, name, disk node).
static GRAFTS: Mutex<Vec<(Arc<Node>, String, Arc<Node>)>> = Mutex::new(Vec::new());

/// The disk of the nodes with this `vol`.
fn disk(id: u16) -> Option<Arc<Disk>> { DISKS.lock().iter().find(|d| d.id == id).cloned() }

/// Page cache keys: the disk and the inode.
fn page_key(id: u16, ino: u32) -> u64 { (id as u64) << 40 | ino as u64 }

/// Directories kept in RAM over the installed root.
pub const RAM_DIRS: &[&str] = &["/dev", "/proc", "/sys", "/run", "/tmp", "/mnt", "/media", "/var/tmp", "/var/cache/tpkg/tmp"];

pub fn mounted() -> bool { MOUNTED.load(Ordering::Relaxed) }

fn ft_of(mode: u16) -> u8 {
    match mode & S_IFMT { S_IFDIR => FT_DIR, S_IFREG => FT_REG, S_IFLNK => FT_SYMLINK, _ => 0 }
}

// ------------------------------------------------------------ loading

/// The node for inode `ino` (shared with other links to it).
fn node_for(id: u16, cache: &Mutex<BTreeMap<u32, Weak<Node>>>, fs: &mut dyn DiskFs, ino: u32) -> ext2::R<Arc<Node>> {
    if let Some(n) = cache.lock().get(&ino).and_then(|w| w.upgrade()) { return Ok(n); }
    let m = fs.meta(ino)?;
    let (kind, loaded) = match m.mode & S_IFMT {
        S_IFDIR => (Kind::Dir(BTreeMap::new()), false),
        S_IFLNK => (Kind::Symlink(fs.read_link(ino)?), true),
        _ => (Kind::File(Vec::new()), m.size == 0),
    };
    let n = Node::new(kind, (m.mode & 0o7777) as u32, m.uid, m.gid);
    {
        let mut g = n.inner.lock();
        g.mtime = m.mtime;
        g.nlink = m.links as u32;
        g.vol = id;
        g.disk = ino;
        g.on_disk = true;
        g.loaded = loaded;
        g.disk_size = m.size;
        g.dirty_from = CLEAN;
        g.saved_ver = g.ver;
        g.xa_disk = m.xattr;
    }
    cache.lock().insert(ino, Arc::downgrade(&n));
    Ok(n)
}

/// Read a directory's entries or a file's data from disk.
pub fn load(node: &Node) {
    let (vol, ino, is_dir) = {
        let g = node.inner.lock();
        if g.loaded || g.disk == 0 { drop(g); node.inner.lock().loaded = true; return; }
        (g.vol, g.disk, matches!(g.kind, Kind::Dir(_)))
    };
    let Some(d) = disk(vol) else { node.inner.lock().loaded = true; return };
    let mut guard = d.fs.lock();
    let fs = guard.as_mut();
    if is_dir {
        let mut map = BTreeMap::new();
        let mut hidden = Vec::new();
        let res = (|| -> ext2::R<()> {
            for (name, e, ft) in fs.read_dir(ino)? {
                match ft {
                    FT_REG | FT_DIR | FT_SYMLINK => { map.insert(name, node_for(d.id, &d.icache, fs, e)?); }
                    _ => hidden.push((name, e, ft)),
                }
            }
            Ok(())
        })();
        drop(guard);
        if let Err(e) = res {
            crate::klog!("\x1b[31m{}: cannot read directory inode {}: {}\x1b[0m", d.name(), ino, e);
            d.broken.lock().insert(node.ino);
        }
        if !hidden.is_empty() { d.hidden.lock().insert(node.ino, hidden); }
        let mut g = node.inner.lock();
        if let Kind::Dir(m) = &mut g.kind {
            // entries already present (RAM grafts) win over the disk
            for (k, v) in map { m.entry(k).or_insert(v); }
        }
        g.loaded = true;
    } else if node.inner.lock().disk_size >= PAGED_MIN {
        drop(guard);
        let size = node.inner.lock().disk_size;
        let obj = Arc::new(ShmObj::paged(page_in, page_key(vol, ino), size));
        register(&obj);
        let mut g = node.inner.lock();
        g.kind = Kind::Shm(obj);
        g.loaded = true;
        g.dirty_from = CLEAN;
    } else {
        let mut res = fs.read_file(ino);
        drop(guard);
        if matches!(res, Err("out of memory")) && reclaim() > 0 {
            res = d.fs.lock().read_file(ino);
        }
        let mut g = node.inner.lock();
        match res {
            Ok(data) => {
                if let Kind::File(f) = &mut g.kind { *f = data; }
                g.loaded = true;
                g.dirty_from = CLEAN;
            }
            Err(e) => {
                crate::klog!("\x1b[31m{}: cannot read inode {}: {}\x1b[0m", d.name(), ino, e);
                // keep the node unloaded (no partial data is ever written back)
            }
        }
    }
}

/// Read the extended attributes of a node's inode.
pub fn load_xattrs(node: &Node) {
    let (vol, ino) = { let g = node.inner.lock(); if !g.xa_disk || g.disk == 0 { return; } (g.vol, g.disk) };
    let res = disk(vol).map(|d| d.fs.lock().read_xattrs(ino));
    let mut g = node.inner.lock();
    g.xa_disk = false;
    match res {
        Some(Ok(list)) => {
            // attributes set before they were read win
            for (k, v) in list { if !g.xattrs.iter().any(|x| x.0 == k) { g.xattrs.push((k, v)); } }
        }
        Some(Err(e)) => crate::klog!("\x1b[31mdisk: cannot read the attributes of inode {}: {}\x1b[0m", ino, e),
        None => {}
    }
}

/// Write a node's changed extended attributes.
fn sync_xattrs(fs: &mut dyn DiskFs, g: &mut vfs::Inner, cx: &mut Ctx) {
    if !g.xa_dirty || g.disk == 0 { return; }
    if g.xa_disk {
        // never replace attributes on disk that were not read
        if let Ok(list) = fs.read_xattrs(g.disk) {
            for (k, v) in list { if !g.xattrs.iter().any(|x| x.0 == k) { g.xattrs.push((k, v)); } }
        }
        g.xa_disk = false;
    }
    match fs.write_xattrs(g.disk, &g.xattrs) {
        Ok(()) => g.xa_dirty = false,
        Err(e) => cx.err = Some(e),
    }
}

// ------------------------------------------------------------ page cache

/// Pager of files on disks (read-ahead: `buf` may hold several pages).
fn page_in(key: u64, idx: u64, buf: &mut [u8]) -> bool {
    let Some(d) = disk((key >> 40) as u16) else { return false };
    let r = d.fs.lock().read_pages(key as u32, idx, buf);
    match r {
        Ok(()) => true,
        Err(e) => { crate::klog!("\x1b[31m{}: cannot read inode {} page {}: {}\x1b[0m", d.name(), key as u32, idx, e); false }
    }
}

pub fn register(o: &Arc<ShmObj>) {
    let mut l = PAGED.lock();
    if l.len() > 64 && l.len().is_power_of_two() { l.retain(|w| w.strong_count() > 0); }
    l.push(Arc::downgrade(o));
}

/// Turn the data of a file on a disk into a page-cache object
/// (it grew past PAGED_MIN, or it is mapped shared). Every page counts as
/// changed until the next sync.
pub fn make_paged(g: &mut vfs::Inner) -> bool {
    if !g.on_disk || !g.loaded { return false; }
    let Kind::File(d) = &g.kind else { return false };
    let Some(o) = ShmObj::paged_from(page_in, page_key(g.vol, g.disk), d) else { return false };
    let o = Arc::new(o);
    register(&o);
    g.kind = Kind::Shm(o);
    g.mark(0);
    true
}

/// Too much changed file data waits in memory: write it back now.
pub fn writeback_needed() -> bool {
    if DISKS.lock().is_empty() { return false; }
    shm::DIRTY.load(Ordering::Relaxed) as u64 * 4096 > crate::sysctl::DIRTY_BYTES.get()
}

/// Drop up to `max` clean, unmapped cached pages, least recently used
/// files first. Returns the pages freed.
pub fn reclaim_pages(max: usize) -> usize {
    let mut objs: Vec<(u64, Arc<ShmObj>)> = {
        let Some(l) = PAGED.try_lock() else { return 0 };
        l.iter().filter_map(|w| w.upgrade()).map(|o| { let (_, used) = o.resident(); (used, o) }).collect()
    };
    objs.sort_by_key(|(u, _)| *u);
    let mut freed = 0;
    for (_, o) in objs {
        if freed >= max { break; }
        freed += o.evict(max - freed);
    }
    freed
}

/// Keep the page cache within half of memory and some memory free.
fn trim_pages() {
    let (total, free) = crate::mm::pmm::stats();
    let cached = shm::CACHED.load(Ordering::Relaxed) as u64;
    let over = cached.saturating_sub(total / 2).max((total / 16).saturating_sub(free));
    if over > 0 { reclaim_pages(over as usize); }
}

/// Page cache numbers for /proc/meminfo: (cached, dirty) bytes.
pub fn page_cache() -> (u64, u64) {
    (shm::CACHED.load(Ordering::Relaxed) as u64 * 4096, shm::DIRTY.load(Ordering::Relaxed) as u64 * 4096)
}

// ------------------------------------------------------------ VFS hooks

/// `node` lost its last name.
pub fn orphan(node: &Arc<Node>) {
    let g = node.inner.lock();
    if !g.on_disk || g.disk == 0 { return; }
    let vol = g.vol;
    drop(g);
    if let Some(d) = disk(vol) { d.orphans.lock().push(node.clone()); }
}

/// A subtree moved between the installed root and a RAM directory.
pub fn convert(node: &Arc<Node>, to_disk: bool) {
    if !mounted() { return; }
    let mut todo = alloc::vec![node.clone()];
    while let Some(n) = todo.pop() {
        if convert_one(&n, to_disk) { todo.extend(vfs::entries(&n).into_iter().map(|e| e.1)); }
    }
}

/// Returns whether to go on with what is in it.
fn convert_one(node: &Arc<Node>, to_disk: bool) -> bool {
    if !to_disk { vfs::ensure(node); }
    let mut g = node.inner.lock();
    let disk_kind = matches!(g.kind, Kind::File(_) | Kind::Dir(_) | Kind::Symlink(_) | Kind::Shm(_));
    if let Kind::Shm(o) = &g.kind {
        if to_disk {
            // (pages still in the boot image would never reach the disk)
            if o.is_local() && !o.detach() { crate::klog!("\x1b[31mdisk: out of memory moving a {} MiB file to the disk\x1b[0m", o.size() >> 20); }
            o.attach(page_in);
            register(o);
        } else if !o.detach() {
            crate::klog!("\x1b[31mdisk: out of memory moving a {} MiB file off the disk\x1b[0m", o.size() >> 20);
        }
    }
    if to_disk {
        if !disk_kind { return false; }
        g.xa_dirty = !g.xattrs.is_empty();
        g.on_disk = true;
        g.disk = 0;
        g.saved_ver = 0;
        g.dirty_from = 0;
        if g.img == 0 { g.loaded = true; } // live files keep reading from the boot image
    } else {
        if !g.on_disk { return false; }
        g.on_disk = false;
        if let Some(d) = disk(g.vol).filter(|_| g.disk != 0) { d.free_inos.lock().push(g.disk); d.icache.lock().remove(&g.disk); }
        g.disk = 0;
    }
    matches!(g.kind, Kind::Dir(_))
}

/// Can `node` move off the disk without breaking hard links?
pub fn can_leave(node: &Arc<Node>) -> bool {
    let mut todo = alloc::vec![node.clone()];
    while let Some(n) = todo.pop() {
        { let g = n.inner.lock(); if matches!(g.kind, Kind::File(_)) && g.on_disk && g.nlink > 1 { return false; } }
        todo.extend(vfs::entries(&n).into_iter().map(|e| e.1));
    }
    true
}

// ------------------------------------------------------------ sync

/// The on-disk node behind entry `name` of `dir`: the node itself, or what a
/// RAM tree covers.
fn disk_child(dir: &Arc<Node>, name: &str, c: &Arc<Node>) -> Option<Arc<Node>> {
    if c.inner.lock().on_disk { return Some(c.clone()); }
    if !c.is_dir() { return None; }
    GRAFTS.lock().iter().find(|g| Arc::ptr_eq(&g.0, dir) && g.1 == name).map(|g| g.2.clone()).filter(|o| o.inner.lock().on_disk)
}

struct Ctx<'a> { d: &'a Disk, err: Option<&'static str>, files: usize, dirs: usize }

/// A directory being written: what is in it comes first.
struct Open {
    node: Arc<Node>,
    ino: u32,
    parent: u32,
    loaded: bool,
    changed: bool,
    children: alloc::vec::IntoIter<(String, Arc<Node>)>,
    entries: Vec<(String, u32, u8)>,
    subdirs: u16,
    /// the subdirectory being written now
    below: Option<(String, Arc<Node>)>,
}

impl Open {
    fn new(node: &Arc<Node>, parent: u32) -> Open {
        let (ino, loaded, changed) = { let g = node.inner.lock(); (g.disk, g.loaded, g.ver != g.saved_ver) };
        let children = if loaded { vfs::entries(node) } else { Vec::new() };
        Open { node: node.clone(), ino, parent, loaded, changed, entries: Vec::with_capacity(children.len()), children: children.into_iter(), subdirs: 0, below: None }
    }
    fn entry(&mut self, name: String, c: &Arc<Node>) {
        let g = c.inner.lock();
        if g.disk != 0 {
            let ft = match g.kind { Kind::Dir(_) => FT_DIR, Kind::Symlink(_) => FT_SYMLINK, _ => FT_REG };
            self.entries.push((name, g.disk, ft));
        }
    }
}

fn sync_tree(fs: &mut dyn DiskFs, root: &Arc<Node>, cx: &mut Ctx) {
    let mut open = alloc::vec![Open::new(root, fs.root())];
    while let Some(d) = open.last_mut() {
        if let Some((name, c)) = d.below.take() { d.subdirs += 1; d.entry(name, &c); }
        let Some((name, c)) = d.children.next() else {
            if let Some(d) = open.pop() { sync_dir(fs, d, cx); }
            continue;
        };
        let Some(c) = disk_child(&d.node, &name, &c) else { continue };
        let (dir, new) = { let g = c.inner.lock(); (matches!(g.kind, Kind::Dir(_)), g.disk == 0) };
        if !dir {
            sync_leaf(fs, &c, d.ino, cx);
            d.entry(name, &c);
            continue;
        }
        if new {
            let mode = S_IFDIR | (c.inner.lock().mode & 0o7777) as u16;
            match fs.alloc_inode(mode, d.ino) {
                Ok(n) => { let mut g = c.inner.lock(); g.disk = n; g.saved_ver = 0; cx.d.icache.lock().insert(n, Arc::downgrade(&c)); }
                Err(e) => { cx.err = Some(e); continue; }
            }
        }
        let next = Open::new(&c, d.ino);
        d.below = Some((name, c));
        open.push(next);
    }
}

/// Write a directory whose contents are written.
fn sync_dir(fs: &mut dyn DiskFs, d: Open, cx: &mut Ctx) {
    let Open { node, ino, parent, loaded, changed, mut entries, subdirs, .. } = d;
    if !changed || !loaded || cx.d.broken.lock().contains(&node.ino) {
        if changed && !loaded {
            // metadata only (chmod/chown/utime on a directory never listed)
            let g = node.inner.lock();
            let links = fs.meta(ino).map(|m| m.links).unwrap_or(2);
            if let Err(e) = fs.set_meta(ino, S_IFDIR | (g.mode & 0o7777) as u16, g.uid, g.gid, g.mtime, links) { cx.err = Some(e); return; }
            drop(g);
            let mut g = node.inner.lock();
            sync_xattrs(fs, &mut g, cx);
            g.saved_ver = g.ver;
        }
        return;
    }
    if let Some(h) = cx.d.hidden.lock().get(&node.ino) {
        for e in h { if !entries.iter().any(|x| x.0 == e.0) { entries.push(e.clone()); } }
    }
    if let Err(e) = fs.write_dir(ino, parent, &entries) { cx.err = Some(e); return; }
    let g = node.inner.lock();
    let (mode, uid, gid, mtime, ver) = (g.mode, g.uid, g.gid, g.mtime, g.ver);
    drop(g);
    if let Err(e) = fs.set_meta(ino, S_IFDIR | (mode & 0o7777) as u16, uid, gid, mtime, 2 + subdirs) { cx.err = Some(e); return; }
    let mut g = node.inner.lock();
    sync_xattrs(fs, &mut g, cx);
    g.saved_ver = ver;
    cx.dirs += 1;
}

fn sync_leaf(fs: &mut dyn DiskFs, c: &Arc<Node>, parent: u32, cx: &mut Ctx) {
    let mut g = c.inner.lock();
    let pages_dirty = matches!(&g.kind, Kind::Shm(o) if o.has_dirty());
    if g.ver == g.saved_ver && g.disk != 0 && !pages_dirty { return; }
    let new = g.disk == 0;
    let (tbits, perm) = match g.kind { Kind::Symlink(_) => (S_IFLNK, 0o777), _ => (S_IFREG, (g.mode & 0o7777) as u16) };
    if new {
        match fs.alloc_inode(tbits | perm, parent) {
            Ok(n) => { g.disk = n; cx.d.icache.lock().insert(n, Arc::downgrade(c)); }
            Err(e) => { cx.err = Some(e); return; }
        }
    }
    let ino = g.disk;
    let res = match &g.kind {
        Kind::File(d) => {
            if g.loaded && (new || g.dirty_from != CLEAN) {
                let from = if new { 0 } else { g.dirty_from.min(d.len()) };
                let r = fs.write_file(ino, d, from);
                if r.is_ok() { let l = d.len() as u64; g.disk_size = l; g.dirty_from = CLEAN; }
                r
            } else if new && !g.loaded {
                // a live-system file never opened: its data is still in the boot image
                match vfs::image_data(&g) { Some(img) => fs.write_file(ino, &img, 0), None if g.img != 0 => Err("out of memory"), None => Ok(()) }
            } else { Ok(()) }
        }
        Kind::Symlink(t) => if new { fs.write_link(ino, t) } else { Ok(()) },
        Kind::Shm(o) => {
            if new || o.has_dirty() {
                let o = o.clone();
                let r = o.flush(page_key(cx.d.id, ino), &mut |pages, size| fs.write_pages(ino, pages, size));
                if r.is_ok() { g.disk_size = o.size(); }
                r
            } else { Ok(()) }
        }
        _ => Ok(()),
    };
    if let Err(e) = res { cx.err = Some(e); return; }
    let links = g.nlink.clamp(1, 65000) as u16;
    if let Err(e) = fs.set_meta(ino, tbits | perm, g.uid, g.gid, g.mtime, links) { cx.err = Some(e); return; }
    sync_xattrs(fs, &mut g, cx);
    g.saved_ver = g.ver;
    cx.files += 1;
}

/// Memory for cached file data before clean, unopened files are dropped.
fn cache_budget() -> usize {
    let ram = crate::mm::pmm::stats().0 as usize * 4096;
    (ram / 10).clamp(16 << 20, 512 << 20)
}

/// Drop the data of clean on-disk files nobody has open. Returns the bytes
/// still cached.
fn evict(force: bool, freed: &mut usize) -> usize {
    let mut kept = evict_below(&vfs::root(), force, freed);
    let Some(others) = DISKS.try_lock().map(|l| l.iter().filter(|d| d.id != 0).cloned().collect::<Vec<_>>()) else { return kept };
    for d in others { let root = d.root.try_lock().and_then(|r| r.clone()); if let Some(r) = root { kept += evict_below(&r, force, freed); } }
    kept
}

fn evict_below(root: &Arc<Node>, force: bool, freed: &mut usize) -> usize {
    let mut kept = 0usize;
    let mut once = vfs::Once::new();
    let mut todo = alloc::vec![root.clone()];
    while let Some(node) = todo.pop() {
        if !once.first(&node) { continue; }
        // try_lock: this also runs from inside a write that holds a node lock
        let Some(mut g) = node.inner.try_lock() else { continue };
        let Kind::Dir(m) = &mut g.kind else { continue };
        for c in m.values() {
            let Some(mut guard) = c.inner.try_lock() else { continue };
            let cg = &mut *guard;
            if !cg.loaded { continue; }
            // files whose data can be read again: from the disk, or from the boot image
            let backed = cg.on_disk || cg.img != 0;
            // only the directory holds it: no open file, mapping or other link
            let idle = Arc::strong_count(c) == 1 && cg.nlink <= 1
                && (cg.img != 0 || (cg.dirty_from == CLEAN && cg.ver == cg.saved_ver && cg.disk != 0));
            match &mut cg.kind {
                Kind::File(d) if backed && !d.is_empty() => {
                    if idle && force {
                        *freed += d.len();
                        *d = Vec::new();
                        cg.loaded = false;
                    } else { kept += d.len(); }
                }
                Kind::Dir(_) => todo.push(c.clone()),
                _ => {}
            }
        }
    }
    kept
}

impl Disk {
    fn name(&self) -> String { self.fs.try_lock().map_or_else(|| String::from("disk"), |f| block::name(f.dev())) }

    /// Write every change since the last sync to the disk as one transaction.
    pub fn sync(&self) -> i64 {
        let _l = self.sync.lock();
        let gen = super::persist::GEN.load(Ordering::Relaxed);
        let Some(root) = self.root.lock().clone() else { return 0 };
        let mut guard = self.fs.lock();
        let fs = guard.as_mut();
        if fs.read_only() { return 0; }
        let dev = block::name(fs.dev());
        let mut cx = Ctx { d: self, err: None, files: 0, dirs: 0 };
        sync_tree(fs, &root, &mut cx);
        // inodes nobody references any more
        let mut gone: Vec<u32> = core::mem::take(&mut *self.free_inos.lock());
        self.orphans.lock().retain(|n| {
            if Arc::strong_count(n) > 1 { return true; }
            let mut g = n.inner.lock();
            if g.nlink == 0 && g.disk != 0 { gone.push(g.disk); self.icache.lock().remove(&g.disk); g.disk = 0; }
            false
        });
        for ino in gone { if let Err(e) = fs.free_inode(ino) { cx.err = Some(e); } }
        // the data just written is clean now: make room for the commit if needed
        if (crate::mm::pmm::available() as usize * 4096) < (16 << 20) + fs.pending() / 8 { evict(true, &mut 0); }
        let res = fs.commit();
        let err = cx.err;
        drop(guard);
        self.icache.lock().retain(|_, w| w.strong_count() > 0);
        if let Err(e) = res {
            crate::klog!("\x1b[31m{}: commit failed: {}\x1b[0m", dev, e);
            return -5;
        }
        if let Some(e) = err {
            // report once per distinct failure burst
            if self.last_err.swap(gen, Ordering::Relaxed) == 0 { crate::klog!("\x1b[31m{}: sync incomplete: {}\x1b[0m", dev, e); }
            return if e.contains("space") || e.contains("inodes") { -28 } else { -5 };
        }
        self.last_err.store(0, Ordering::Relaxed);
        if super::persist::GEN.load(Ordering::Relaxed) == gen { self.saved_gen.store(gen, Ordering::Relaxed); }
        0
    }

    /// Has anything changed since the last sync?
    pub fn dirty(&self) -> bool { super::persist::GEN.load(Ordering::Relaxed) != self.saved_gen.load(Ordering::Relaxed) }
    pub fn space(&self) -> Space { self.fs.lock().space() }
    pub fn magic(&self) -> i64 { self.fs.lock().magic() }
    pub fn describe(&self) -> String { self.fs.lock().describe() }
    pub fn read_only(&self) -> bool { self.fs.lock().read_only() }

    /// The last mount of it is gone.
    pub fn close(&self) {
        DISKS.lock().retain(|d| d.id != self.id);
        *self.root.lock() = None;
    }
}

/// Show the file system `fs` through the VFS: the disk and its root.
pub fn open(id: u16, mut fs: Box<dyn DiskFs>) -> Result<(Arc<Disk>, Arc<Node>), &'static str> {
    let icache = Mutex::new(BTreeMap::new());
    let ino = fs.root();
    let root = node_for(id, &icache, fs.as_mut(), ino)?;
    let d = Arc::new(Disk { id, fs: Mutex::new(fs), root: Mutex::new(Some(root.clone())), icache, orphans: Mutex::new(Vec::new()),
        free_inos: Mutex::new(Vec::new()), hidden: Mutex::new(BTreeMap::new()), broken: Mutex::new(BTreeSet::new()),
        saved_gen: AtomicU64::new(super::persist::GEN.load(Ordering::Relaxed)), last_err: AtomicU64::new(0), sync: Mutex::new(()) });
    DISKS.lock().push(d.clone());
    Ok((d, root))
}

/// Write back the installed root.
pub fn sync() -> i64 {
    let Some(d) = disk(0) else { return 0 };
    let r = d.sync();
    if r == 0 { trim(); }
    r
}

/// ... and every other disk (too much waits in memory).
pub fn sync_disks() {
    let l: Vec<Arc<Disk>> = DISKS.lock().clone();
    for d in l { if d.id == 0 { sync(); } else { d.sync(); } }
}

/// Drop cached file data when it is over the budget.
pub fn trim() {
    let mut freed = 0usize;
    if evict(false, &mut freed) > cache_budget() { evict(true, &mut freed); }
    trim_pages();
}

/// Called with no locks held: shrink the caches while there is still some
/// memory left, at most once a second.
pub fn relieve() {
    static LAST: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    if crate::mm::paging::take_out_of_memory() { crate::proc::kill_largest(); }
    if !crate::mm::pmm::short() { return; }
    let now = crate::arch::pit::uptime_ms();
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) < 1000 { return; }
    LAST.store(now, Ordering::Relaxed);
    reclaim();
}

/// Memory is short: drop the data of every clean file nobody has open.
/// Returns the bytes freed.
///
/// Every page fault comes here once memory is gone, and looking through all
/// files takes many milliseconds: where that found next to nothing it is not
/// done again at once, or the system would do nothing else.
pub fn reclaim() -> usize {
    static NOT_BEFORE: AtomicU64 = AtomicU64::new(0);
    let start = crate::arch::pit::uptime_us();
    if start < NOT_BEFORE.load(Ordering::Relaxed) { return 0; }
    // installed root: clean files read from disk; live system: files still in the boot image
    let mut freed = 0usize;
    evict(true, &mut freed);
    freed += reclaim_pages(usize::MAX) * 4096 + super::image::shrink();
    let end = crate::arch::pit::uptime_us();
    let little = (freed as u64) < crate::mm::pmm::stats().0 * 4096 / 256;
    NOT_BEFORE.store(if little { end + 100_000 + 20 * (end - start) } else { 0 }, Ordering::Relaxed);
    freed
}

pub fn dirty() -> bool { disk(0).is_some_and(|d| d.dirty()) }

pub fn status() -> String {
    let Some(d) = disk(0) else { return String::from("device=none\n") };
    let f = d.fs.lock();
    alloc::format!("device=/dev/{}\n{}dirty={}\n", block::name(f.dev()), f.describe(), d.dirty())
}

/// The type of the installed root ("ext4").
pub fn root_type() -> &'static str { disk(0).map_or("ext4", |d| d.fs.lock().name()) }

/// Numbers of the installed root for statfs.
pub fn statfs() -> Option<Space> { disk(0).map(|d| d.space()) }

// ------------------------------------------------------------ mount

/// Mount `dev` as the root filesystem. The RAM trees already set up under
/// the current root (/dev, /proc, /sys) move over to the new root.
pub fn mount_root(dev: usize) -> Result<(usize, usize), &'static str> {
    let fs = Fs::mount(dev)?;
    let files = fs.inodes - fs.free_inodes;
    let (_, root) = open(0, Box::new(fs))?;
    MOUNTED.store(true, Ordering::Relaxed);
    vfs::ensure(&root);
    let old = vfs::root();
    *vfs::ROOT.lock() = Some(root);
    for p in RAM_DIRS {
        let ram = vfs::lookup_in(&old, p).filter(|n| n.is_dir()).unwrap_or_else(|| Node::new_dir(0o755, 0, 0));
        // the directory on disk the RAM tree covers (created if missing)
        let target = match vfs::lookup(p, false) {
            Ok(n) if n.is_dir() => n,
            Ok(_) => { let _ = vfs::unlink(p, false); match vfs::mkdir_p(p, 0o755, 0, 0) { Ok(n) => n, Err(_) => continue } }
            Err(_) => match vfs::mkdir_p(p, 0o755, 0, 0) { Ok(n) => n, Err(_) => continue },
        };
        let (parent, name) = vfs::split_parent(p);
        let Ok(pdir) = vfs::lookup(&parent, true) else { continue };
        if let Kind::Dir(m) = &mut pdir.inner.lock().kind { m.insert(name.clone(), ram); }
        GRAFTS.lock().push((pdir, name, target));
    }
    if let Ok(n) = vfs::lookup("/tmp", true) { n.inner.lock().mode = 0o1777; }
    if let Ok(n) = vfs::lookup("/var/tmp", true) { n.inner.lock().mode = 0o1777; }
    // write the directories created above
    let _ = sync();
    Ok((files as usize, block::size(dev) as usize))
}

// ------------------------------------------------------------ install

fn octal(f: &[u8]) -> u64 {
    let mut v = 0u64;
    for &c in f {
        if c == 0 || c == b' ' { if v > 0 { break; } else { continue; } }
        if !(b'0'..=b'7').contains(&c) { break; }
        v = v * 8 + (c - b'0') as u64;
    }
    v
}
fn cstr(f: &[u8]) -> String { let n = f.iter().position(|&c| c == 0).unwrap_or(f.len()); String::from_utf8_lossy(&f[..n]).into_owned() }

struct Pop { ino: BTreeMap<String, u32>, kids: BTreeMap<u32, BTreeMap<String, (u32, u8)>>, parent: BTreeMap<u32, u32>, links: BTreeMap<u32, u16> }

impl Pop {
    fn dir_of(&mut self, fs: &mut Fs, path: &str, now: u64) -> ext2::R<u32> {
        if path == "/" { return Ok(ext2::ROOT_INO); }
        if let Some(&i) = self.ino.get(path) { return Ok(i); }
        let (p, name) = vfs::split_parent(path);
        let pi = self.dir_of(fs, &p, now)?;
        let i = fs.alloc_inode(S_IFDIR | 0o755, pi)?;
        fs.set_meta(i, S_IFDIR | 0o755, 0, 0, now, 2)?;
        self.ino.insert(String::from(path), i);
        self.kids.entry(pi).or_default().insert(name, (i, FT_DIR));
        self.kids.entry(i).or_default();
        self.parent.insert(i, pi);
        Ok(i)
    }
    /// Remove an existing entry before it is replaced.
    fn drop_entry(&mut self, fs: &mut Fs, path: &str) -> ext2::R<()> {
        let Some(old) = self.ino.remove(path) else { return Ok(()) };
        let (p, name) = vfs::split_parent(path);
        if let Some(&pi) = self.ino.get(&p).or(if p == "/" { Some(&ext2::ROOT_INO) } else { None }) {
            if let Some(k) = self.kids.get_mut(&pi) { k.remove(&name); }
        }
        let l = self.links.get(&old).copied().unwrap_or(1);
        if l > 1 { self.links.insert(old, l - 1); return Ok(()); }
        self.links.remove(&old);
        if self.kids.contains_key(&old) {
            // a directory replaced by a non-directory: drop the whole subtree
            let prefix = alloc::format!("{}/", path);
            let sub: Vec<String> = self.ino.keys().filter(|k| k.starts_with(&prefix)).cloned().collect();
            for s in sub.iter().rev() { self.drop_entry(fs, s)?; }
            self.kids.remove(&old);
        }
        fs.free_inode(old)
    }
}

/// Write the files of a ustar image (as made by persist::build_image) into
/// the freshly made filesystem on `dev`.
fn populate(fs: &mut Fs, img: &[u8]) -> ext2::R<(usize, u64)> {
    let now = crate::time::now();
    let mut p = Pop { ino: BTreeMap::new(), kids: BTreeMap::new(), parent: BTreeMap::new(), links: BTreeMap::new() };
    p.kids.insert(ext2::ROOT_INO, BTreeMap::new());
    p.ino.insert(String::from("/lost+found"), 11);
    p.kids.get_mut(&ext2::ROOT_INO).unwrap().insert(String::from("lost+found"), (11, FT_DIR));
    p.kids.insert(11, BTreeMap::new());
    p.parent.insert(11, ext2::ROOT_INO);
    let (mut files, mut bytes) = (0usize, 0u64);
    let mut off = 0usize;
    let mut long_name: Option<String> = None;
    let mut long_link: Option<String> = None;
    let mut last_report = 0u64;
    while off + 512 <= img.len() {
        let h = &img[off..off + 512];
        if h.iter().all(|&b| b == 0) { break; }
        let size = octal(&h[124..136]) as usize;
        let typ = h[156];
        let mode = (octal(&h[100..108]) as u32 & 0o7777) as u16;
        let uid = octal(&h[108..116]) as u32;
        let gid = octal(&h[116..124]) as u32;
        let mtime = octal(&h[136..148]);
        let mut name = String::new();
        if &h[257..262] == b"ustar" { let pre = cstr(&h[345..500]); if !pre.is_empty() { name.push_str(&pre); name.push('/'); } }
        name.push_str(&cstr(&h[0..100]));
        if let Some(l) = long_name.take() { name = l; }
        let body = &img[(off + 512).min(img.len())..(off + 512 + size).min(img.len())];
        off += 512 + ((size + 511) & !511);
        let path = vfs::normalize("/", &name);
        match typ {
            b'L' => { long_name = Some(cstr(body)); continue; }
            b'K' => { long_link = Some(cstr(body)); continue; }
            _ => {}
        }
        if path == "/" {
            if typ == b'5' { fs.set_meta(ext2::ROOT_INO, S_IFDIR | mode, uid, gid, mtime, 2)?; }
            continue;
        }
        let (parent, leaf) = vfs::split_parent(&path);
        let pi = p.dir_of(fs, &parent, now)?;
        match typ {
            b'5' => {
                match p.ino.get(&path).copied() {
                    Some(i) if p.kids.contains_key(&i) => { fs.set_meta(i, S_IFDIR | mode, uid, gid, mtime, 2)?; }
                    _ => {
                        p.drop_entry(fs, &path)?;
                        let i = fs.alloc_inode(S_IFDIR | mode, pi)?;
                        fs.set_meta(i, S_IFDIR | mode, uid, gid, mtime, 2)?;
                        p.ino.insert(path.clone(), i);
                        p.kids.entry(pi).or_default().insert(leaf, (i, FT_DIR));
                        p.kids.entry(i).or_default();
                        p.parent.insert(i, pi);
                    }
                }
            }
            b'0' | 0 | b'7' | b'2' | b'I' => {
                p.drop_entry(fs, &path)?;
                let (tb, ft) = if typ == b'2' { (S_IFLNK, FT_SYMLINK) } else { (S_IFREG, FT_REG) };
                let perm = if typ == b'2' { 0o777 } else { mode };
                let i = fs.alloc_inode(tb | perm, pi)?;
                if typ == b'2' {
                    let t = long_link.take().unwrap_or_else(|| cstr(&h[157..257]));
                    fs.write_link(i, &t)?;
                } else {
                    let len = if typ == b'I' {
                        let (at, len) = super::persist::image_ref(body).ok_or("bad boot image reference")?;
                        fs.write_from(i, len as usize, 0, |r| {
                            let mut d = alloc::vec![0u8; r.len()];
                            if super::image::read(at + r.start as u64, &mut d) { Ok(d.into()) } else { Err("the boot image cannot be read") }
                        })?;
                        len
                    } else { fs.write_file(i, body, 0)?; body.len() as u64 };
                    files += 1;
                    bytes += len;
                }
                fs.set_meta(i, tb | perm, uid, gid, mtime, 1)?;
                p.ino.insert(path.clone(), i);
                p.links.insert(i, 1);
                p.kids.entry(pi).or_default().insert(leaf, (i, ft));
            }
            b'1' => {
                let target = vfs::normalize("/", &long_link.take().unwrap_or_else(|| cstr(&h[157..257])));
                let Some(&ti) = p.ino.get(&target) else { continue };
                if p.kids.contains_key(&ti) { continue; }
                p.drop_entry(fs, &path)?;
                let l = p.links.get(&ti).copied().unwrap_or(1) + 1;
                p.links.insert(ti, l);
                let m = fs.meta(ti)?;
                fs.set_meta(ti, m.mode, m.uid, m.gid, m.mtime, l)?;
                p.ino.insert(path.clone(), ti);
                let ft = ft_of(m.mode);
                p.kids.entry(pi).or_default().insert(leaf, (ti, ft));
            }
            _ => {}
        }
        if bytes >> 26 != last_report { last_report = bytes >> 26; crate::klog!("ext4: {} files, {} MiB written", files, bytes >> 20); }
    }
    // directory contents and link counts
    let dirs: Vec<u32> = p.kids.keys().copied().collect();
    for d in dirs {
        let kids = p.kids.get(&d).cloned().unwrap_or_default();
        let parent = if d == ext2::ROOT_INO { ext2::ROOT_INO } else { p.parent.get(&d).copied().unwrap_or(ext2::ROOT_INO) };
        let entries: Vec<(String, u32, u8)> = kids.iter().map(|(n, (i, t))| (n.clone(), *i, *t)).collect();
        let subdirs = entries.iter().filter(|e| e.2 == FT_DIR).count() as u16;
        fs.write_dir(d, parent, &entries)?;
        let m = fs.meta(d)?;
        fs.set_meta(d, m.mode, m.uid, m.gid, m.mtime, 2 + subdirs)?;
    }
    Ok((files, bytes))
}

fn format_with(dev: usize, img: &[u8]) -> Result<(usize, u64), &'static str> {
    ext2::mkfs(dev, "freetnu")?;
    let mut fs = Fs::mount(dev)?;
    let r = populate(&mut fs, img)?;
    fs.commit()?;
    Ok(r)
}

/// Install the running system (+ overlay, see persist::build_image) on `dev`
/// as a new ext4 root filesystem.
pub fn install(dev: usize, overlay: Option<&str>) -> i64 {
    if block::size(dev) < 256 << 20 { return -28; }
    if DISKS.lock().iter().any(|d| d.fs.lock().dev() == dev) { return -16; }
    let img = super::persist::build_image_refs(overlay);
    crate::klog!("ext4: installing the system ({} MiB) on /dev/{}", img.len() >> 20, block::name(dev));
    match format_with(dev, &img) {
        Ok((files, bytes)) => { crate::klog!("ext4: installed {} files ({} MiB)", files, bytes >> 20); 0 }
        Err(e) => { crate::klog!("\x1b[31mext4: install failed: {}\x1b[0m", e); if e.contains("space") || e.contains("inodes") { -28 } else { -5 } }
    }
}

/// Turn a partition holding an old FreeTNU root image (already loaded into
/// the RAM tree) into an ext4 filesystem with the same contents.
pub fn convert_legacy(dev: usize) -> Result<(), &'static str> {
    let img = super::persist::build_image(None);
    crate::klog!("ext4: converting the root image on /dev/{} ({} MiB) to ext4; do not power off", block::name(dev), img.len() >> 20);
    format_with(dev, &img)?;
    crate::klog!("ext4: conversion done");
    Ok(())
}
