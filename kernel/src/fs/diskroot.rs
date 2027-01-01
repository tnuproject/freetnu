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
use super::ext2::{self, Fs, FT_BLK, FT_CHR, FT_DIR, FT_FIFO, FT_REG, FT_SOCK, FT_SYMLINK, S_IFDIR, S_IFLNK, S_IFMT, S_IFREG};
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
    /// the block device it is on, and its number
    dev: usize,
    num: u64,
    special: bool,
    fs: Mutex<Box<dyn DiskFs>>,
    root: Mutex<Option<Arc<Node>>>,
    /// inode -> node, so hard links share one node.
    icache: Mutex<BTreeMap<u32, Weak<Node>>>,
    /// Unlinked nodes whose inode is freed once nobody holds them open.
    orphans: Mutex<Vec<Arc<Node>>>,
    /// Files that lost one of their names and have others: until the disk
    /// knows how many are left. (The directories the others are in may never
    /// have been read, and then nothing else holds the node.)
    fewer: Mutex<Vec<Arc<Node>>>,
    /// Inodes to free at the next sync (subtrees moved off the disk).
    free_inos: Mutex<Vec<u32>>,
    /// Entries of on-disk directories that are of no known type, by directory
    /// node: they are kept when the directory is rewritten.
    hidden: Mutex<BTreeMap<u64, Vec<(String, u32, u8)>>>,
    /// Directories whose contents could not be read: never rewritten.
    broken: Mutex<BTreeSet<u64>>,
    saved_gen: AtomicU64,
    /// There are files that have a place on the disk, but no directory names
    /// them there yet: no commit now without the directories.
    loose: core::sync::atomic::AtomicBool,
    /// Directories to be written that are new or have moved, and the one they
    /// are in: what the disk says about that is not true yet. Kept until they
    /// are written, which may be in another round than the one they are in.
    up: Mutex<BTreeMap<u32, u32>>,
    last_err: AtomicU64,
    sync: Mutex<()>,
    /// Size of `icache` at which it is cleaned up.
    icache_max: core::sync::atomic::AtomicUsize,
}

static DISKS: Mutex<Vec<Arc<Disk>>> = Mutex::new(Vec::new());
/// Is a file system on a disk being changed at this moment? (guard.rs)
pub fn at_work() -> bool { DISKS.try_lock().is_none_or(|l| l.iter().any(|d| d.fs.is_locked() || d.sync.is_locked())) }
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
    match mode & S_IFMT { S_IFDIR => FT_DIR, S_IFREG => FT_REG, S_IFLNK => FT_SYMLINK, 0o020000 => FT_CHR, 0o060000 => FT_BLK, 0o010000 => FT_FIFO, 0o140000 => FT_SOCK, _ => 0 }
}

/// The type bits of a node's mode
fn bits_of(k: &Kind) -> u16 {
    match k { Kind::Dir(_) => S_IFDIR, Kind::Symlink(_) => S_IFLNK, Kind::Fifo(_) => 0o010000, Kind::Socket(_) => 0o140000, Kind::Dev(d) => if d.is_blk() { 0o060000 } else { 0o020000 }, _ => S_IFREG }
}

/// Can pipes, sockets and devices be kept on this disk?
pub fn special(vol: u16) -> bool { disk(vol).is_some_and(|d| d.special) }

// ------------------------------------------------------------ loading

/// The node for inode `ino` (shared with other links to it).
fn node_for(id: u16, cache: &Mutex<BTreeMap<u32, Weak<Node>>>, fs: &mut dyn DiskFs, ino: u32) -> ext2::R<Arc<Node>> {
    if let Some(n) = cache.lock().get(&ino).and_then(|w| w.upgrade()) { return Ok(n); }
    let m = fs.meta(ino)?;
    let (kind, loaded) = match m.mode & S_IFMT {
        S_IFDIR => (Kind::Dir(BTreeMap::new()), false),
        S_IFLNK => (Kind::Symlink(fs.read_link(ino)?), true),
        0o010000 => (Kind::Fifo(Arc::new(Mutex::new(super::file::Pipe::new()))), true),
        // (whoever listened there is long gone)
        0o140000 => (Kind::Socket(usize::MAX), true),
        t @ (0o020000 | 0o060000) => (Kind::Dev(vfs::Device::numbered(fs.read_dev(ino)?, t == 0o060000)), true),
        _ => (Kind::File(Vec::new()), m.size == 0),
    };
    let n = Node::new(kind, (m.mode & 0o7777) as u32, m.uid, m.gid);
    {
        let mut g = n.inner.lock();
        g.t = m.t;
        g.nlink = m.links as u32;
        g.vol = id;
        g.disk = ino;
        g.number = ino as u64;
        g.on_disk = true;
        g.loaded = loaded;
        g.disk_size = m.size;
        g.dirty_from = CLEAN;
        g.saved_ver = g.ver;
        g.xa_disk = m.xattr;
        g.fl = m.fl;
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
                    FT_REG | FT_DIR | FT_SYMLINK | FT_CHR | FT_BLK | FT_FIFO | FT_SOCK => { map.insert(name, node_for(d.id, &d.icache, fs, e)?); }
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
        let room = fs.takes(ino);
        drop(guard);
        let size = node.inner.lock().disk_size;
        let obj = Arc::new(ShmObj::paged(page_in, page_key(vol, ino), size).placed(place));
        obj.set_stored(room);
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
                KEPT.fetch_add(data.len(), Ordering::Relaxed);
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

/// `load` for those who hold nothing: what it needs of the disk is read while
/// the other processors use the kernel.
pub fn bring(node: &Arc<Node>) {
    let look = || { let g = node.inner.lock(); (g.loaded || g.disk == 0 || !g.on_disk, g.vol, g.disk, matches!(g.kind, Kind::Dir(_)), g.disk_size) };
    let (there, vol, ino, is_dir, size) = look();
    if there || !crate::arch::smp::may_leave() { return; }
    let Some(d) = disk(vol) else { return };
    // (a large file has its pages brought one by one: shm::bring)
    if !is_dir && size >= PAGED_MIN { return load(node); }
    let dev = d.fs.lock().dev();
    for _ in 0..4096 {
        let mut want = d.fs.lock().missing(ino);
        if want.is_empty() { break; }
        want.sort_unstable();
        let mut runs: Vec<(usize, u64, usize)> = Vec::new();
        let mut len = 0;
        for w in &want {
            match runs.last_mut() { Some(r) if r.1 + r.2 as u64 == w.0 => r.2 += w.1, _ => runs.push((len, w.0, w.1)) }
            len += w.1;
        }
        let mut buf = alloc::vec![0u8; len];
        let ok = block::read_unlocked(dev, &runs, &mut || (), &mut |at, b| buf[at..at + b.len()].copy_from_slice(b));
        let mut at = 0;
        let got = if ok { want.iter().map(|w| { at += w.1; (w.0, buf[at - w.1..at].to_vec()) }).collect() } else { Vec::new() };
        d.fs.lock().have(got);
        if !ok || look().0 { break; }
    }
    if is_dir { return load(node); }
    // a small file: all of it at once
    let place = d.fs.lock().where_is(ino, 0, (size as usize).div_ceil(4096));
    let Some(runs) = place else { return };
    let mut data = alloc::vec![0u8; runs.iter().map(|r| r.0 + r.2).max().unwrap_or(0).max(size as usize)];
    if !block::read_unlocked(dev, &runs, &mut || (), &mut |at, b| data[at..at + b.len()].copy_from_slice(b)) { return; }
    data.truncate(size as usize);
    let mut g = node.inner.lock();
    // (whoever changed it or took it away had to load it, or its number is gone)
    if g.loaded || g.disk != ino || g.disk_size != size { return; }
    let Kind::File(f) = &mut g.kind else { return };
    KEPT.fetch_add(data.len(), Ordering::Relaxed);
    *f = data;
    g.loaded = true;
    g.dirty_from = CLEAN;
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

fn place(key: u64, idx: u64, n: usize) -> Option<(usize, Vec<(usize, u64, usize)>)> {
    let d = disk((key >> 40) as u16)?;
    let mut fs = d.fs.lock();
    let dev = fs.dev();
    fs.where_is(key as u32, idx, n).map(|r| (dev, r))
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
    let o = Arc::new(o.placed(place));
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

/// Whoever writes is let in more slowly than this, and still.
fn far_too_much() -> bool { shm::DIRTY.load(Ordering::Relaxed) as u64 * 4096 > crate::sysctl::DIRTY_BYTES.get().saturating_mul(2) }

/// Drop up to `max` clean, unmapped cached pages, least recently used
/// files first. Returns the pages freed.
pub fn reclaim_pages(max: usize) -> usize {
    let mut objs: Vec<(u64, Arc<ShmObj>)> = {
        let Some(l) = PAGED.try_lock() else { return 0 };
        l.iter().filter_map(|w| w.upgrade()).filter_map(|o| Some((o.last_used()?, o))).collect()
    };
    objs.sort_by_key(|(u, _)| *u);
    let mut freed = 0;
    for (_, o) in objs {
        if freed >= max { break; }
        freed += o.evict(max - freed);
    }
    freed
}

/// The same for what these control groups pay for. `hard`: what has changed is
/// written first (nothing is held).
pub fn reclaim_of(who: &[Arc<crate::cgroup::Data>], max: usize, hard: bool) -> usize {
    let mut objs: Vec<(u64, Arc<ShmObj>)> = PAGED.lock().iter().filter_map(|w| w.upgrade()).filter(|o| o.paid_by(who)).filter_map(|o| Some((o.last_used()?, o))).collect();
    objs.sort_by_key(|(u, _)| *u);
    let mut freed = 0;
    for (_, o) in objs {
        if freed >= max { break; }
        if hard && o.has_dirty() { sync_object(&o); }
        freed += o.evict(max - freed);
    }
    freed
}

/// The device a file is on.
pub fn device_of(n: &Node) -> Option<usize> {
    let vol = { let g = n.inner.lock(); if !g.on_disk { return None; } g.vol };
    disk(vol).map(|d| d.dev)
}
/// The number of the device a file is on (st_dev), if it is on one.
pub fn number_of(vol: u16) -> Option<u64> { number_now(vol).or_else(|| disk(vol).map(|d| d.num)) }
/// The numbers of the last ones, each with the disk's `id` above it.
static NUMBERS: [AtomicU64; 64] = [const { AtomicU64::new(0) }; 64];
pub fn number_now(vol: u16) -> Option<u64> { let n = NUMBERS[vol as usize % 64].load(Ordering::Relaxed); (n != 0 && n >> 48 == vol as u64).then_some(n & (1 << 48) - 1) }

/// Is there less than twice what `short` asks for?
fn tight() -> bool { let (total, free) = crate::mm::pmm::stats(); free < total / 16 + (32 << 8) }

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
    if matches!(g.kind, Kind::Dir(_)) && Arc::strong_count(node) > 1 { drop(g); crate::swift::forget(); return orphan_(node); }
    drop(g);
    orphan_(node)
}
fn orphan_(node: &Arc<Node>) {
    let g = node.inner.lock();
    if !g.on_disk || g.disk == 0 { return; }
    let vol = g.vol;
    drop(g);
    if let Some(d) = disk(vol) { d.orphans.lock().push(node.clone()); }
}

/// One name of `node` is gone, not the last one.
pub fn one_less(node: &Arc<Node>) {
    let g = node.inner.lock();
    if !g.on_disk || g.disk == 0 { return; }
    let vol = g.vol;
    drop(g);
    if let Some(d) = disk(vol) { d.fewer.lock().push(node.clone()); }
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
    let disk_kind = matches!(g.kind, Kind::Shm(_)) || g.kind.keeps(0);
    if let Kind::Shm(o) = &g.kind {
        if to_disk {
            // (pages still in the boot image would never reach the disk)
            if o.is_local() && !o.detach() { crate::klog!("\x1b[31mdisk: out of memory moving a {} MiB file to the disk\x1b[0m", o.size() >> 20); }
            o.attach(page_in, place);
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
        g.number = 0;
    }
    matches!(g.kind, Kind::Dir(_))
}

/// Can `node` move off the disk without breaking hard links?
pub fn can_leave(node: &Arc<Node>) -> bool {
    let mut todo = alloc::vec![node.clone()];
    while let Some(n) = todo.pop() {
        { let g = n.inner.lock(); if matches!(g.kind, Kind::File(_) | Kind::Shm(_)) && g.on_disk && g.nlink > 1 { return false; } }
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

/// A directory being written, when all that is new in it has a number.
struct Open {
    node: Arc<Node>,
    ino: u32,
    loaded: bool,
    changed: bool,
    entries: Vec<(String, u32, u8)>,
    subdirs: u16,
}

/// Nodes on disks that changed since they were written, by the number of
/// their disk. A node is in it once (`Inner::listed`).
static CHANGED: Mutex<Vec<(u16, Weak<Node>)>> = Mutex::new(Vec::new());
pub fn changed(vol: u16, n: Weak<Node>) { CHANGED.lock().push((vol, n)); }

/// How much of what changed is to be written.
#[derive(Clone, Copy)]
pub enum What<'a> {
    All,
    /// fsync: this node, every directory and every small file. Other large
    /// files that have been written once can wait.
    Node(&'a Arc<Node>),
    /// Too much waits: about so many pages of the large files. (What the
    /// metadata says about them counts only after the next commit.)
    Pages(usize),
}

/// Write what changed. It is found from the list, never by looking through
/// the tree: that takes as long as there are files, and all stands still.
/// Returns whether there was anything.
fn sync_changed(fs: &mut dyn DiskFs, what: What, cx: &mut Ctx) -> bool {
    let id = cx.d.id;
    if let What::Pages(max) = what {
        // files that have their place on the disk already are enough mostly
        let l: Vec<Arc<ShmObj>> = PAGED.lock().iter().filter_map(|w| w.upgrade()).filter(|o| { let k = o.key(); k != 0 && (k >> 40) as u16 == id && o.dirty_pages() >= 16 }).collect();
        let before = shm::DIRTY.load(Ordering::Relaxed);
        for o in l {
            let done = before.saturating_sub(shm::DIRTY.load(Ordering::Relaxed));
            if done >= max { break; }
            let Some(n) = cx.d.icache.lock().get(&(o.key() as u32)).and_then(|w| w.upgrade()) else { continue };
            { let g = n.inner.lock(); if g.nlink == 0 || !matches!(&g.kind, Kind::Shm(x) if Arc::ptr_eq(x, &o)) { continue; } }
            sync_leaf(fs, &n, 0, max - done, cx);
            let mut g = n.inner.lock();
            if g.ver != g.saved_ver { g.list(); }
        }
        if shm::DIRTY.load(Ordering::Relaxed) < before { return true; }
    }
    let mut mine: Vec<Weak<Node>> = Vec::new();
    CHANGED.lock().retain(|(v, n)| { if *v != id { return true; } mine.push(n.clone()); false });
    let mut dirs: Vec<Arc<Node>> = Vec::new();
    let mut leaves: Vec<Arc<Node>> = Vec::new();
    for n in mine.into_iter().filter_map(|w| w.upgrade()) {
        let dir = {
            let mut g = n.inner.lock();
            g.listed = false;
            // (gone: `orphans` has it; or it left the disk)
            if !g.on_disk || g.nlink == 0 { continue; }
            matches!(g.kind, Kind::Dir(_))
        };
        if dir { dirs.push(n) } else { leaves.push(n) }
    }
    // pages changed through a mapping: nobody marked the node
    let objs: Vec<Arc<ShmObj>> = PAGED.lock().iter().filter_map(|w| w.upgrade()).filter(|o| { let k = o.key(); k != 0 && (k >> 40) as u16 == id && o.has_dirty() }).collect();
    for o in objs {
        let Some(n) = cx.d.icache.lock().get(&(o.key() as u32)).and_then(|w| w.upgrade()) else { continue };
        let g = n.inner.lock();
        let has = g.nlink != 0 && matches!(&g.kind, Kind::Shm(x) if Arc::ptr_eq(x, &o));
        drop(g);
        if has { leaves.push(n); }
    }
    if dirs.is_empty() && leaves.is_empty() { return false; }

    // first everything new gets its number and its contents, from the
    // directory down that it is in
    let mut parent: BTreeMap<u32, u32> = BTreeMap::new();
    let mut open: Vec<Open> = Vec::new();
    let mut seen: BTreeSet<u32> = BTreeSet::new();
    let (mut early, mut undone): (Vec<Arc<Node>>, Vec<Arc<Node>>) = (Vec::new(), Vec::new());
    while let Some(n) = dirs.pop() {
        let (ino, loaded, changed) = { let g = n.inner.lock(); (g.disk, g.loaded, g.ver != g.saved_ver) };
        // (a new one: comes with the directory it is in)
        if ino == 0 { early.push(n); continue; }
        if !changed || !seen.insert(ino) { continue; }
        let children = if loaded { vfs::entries(&n) } else { Vec::new() };
        let mut d = Open { node: n.clone(), ino, loaded, changed, entries: Vec::with_capacity(children.len()), subdirs: 0 };
        for (name, c) in children {
            let Some(c) = disk_child(&n, &name, &c) else { continue };
            let (dir, new) = { let g = c.inner.lock(); (matches!(g.kind, Kind::Dir(_)), g.disk == 0) };
            if dir {
                if new {
                    let mode = S_IFDIR | (c.inner.lock().mode & 0o7777) as u16;
                    match fs.alloc_inode(mode, ino) {
                        Ok(k) => { let mut g = c.inner.lock(); g.disk = k; g.saved_ver = 0; drop(g); cx.d.icache.lock().insert(k, Arc::downgrade(&c)); dirs.push(c.clone()); }
                        Err(e) => { cx.err = Some(e); }
                    }
                }
                d.subdirs += 1;
                parent.insert(c.inner.lock().disk, ino);
                cx.d.up.lock().remove(&c.inner.lock().disk);
            } else if new { sync_leaf(fs, &c, ino, usize::MAX, cx); }
            let g = c.inner.lock();
            if g.disk == 0 { drop(g); undone.push(n.clone()); continue; }
            d.entries.push((name, g.disk, ft_of(bits_of(&g.kind))));
        }
        open.push(d);
    }
    for d in open {
        let up = if d.ino == fs.root() { d.ino } else { match parent.get(&d.ino) { Some(p) => *p, None => cx.d.parent_of(fs, d.ino) } };
        sync_dir(fs, d, up, cx);
    }
    // a directory without some of what is in it is not done
    for n in undone { let mut g = n.inner.lock(); g.saved_ver = 0; g.list(); }
    for n in early { let mut g = n.inner.lock(); if g.disk == 0 && g.nlink != 0 { g.list(); } }

    let mut left = match what { What::Pages(n) => n, _ => usize::MAX };
    for n in leaves {
        {
            let mut g = n.inner.lock();
            let large = matches!(&g.kind, Kind::Shm(o) if o.key() != 0);
            let wait = g.disk == 0 || match what { What::Node(m) => large && !Arc::ptr_eq(m, &n), What::Pages(_) => large && left == 0, What::All => false };
            if wait { if g.nlink != 0 { g.list(); } continue; }
        }
        let before = shm::DIRTY.load(Ordering::Relaxed);
        sync_leaf(fs, &n, 0, left, cx);
        if left != usize::MAX { left = left.saturating_sub(before.saturating_sub(shm::DIRTY.load(Ordering::Relaxed))); }
        // (it could not be written, or not all)
        let mut g = n.inner.lock();
        if g.ver != g.saved_ver { g.list(); }
    }
    true
}

/// Before a sync: contents of files that changed, new ones too, for as long as
/// `until` (uptime in us) allows. Then the sync itself has little to do but
/// the directories. Returns whether it stopped with work left.
fn ahead(fs: &mut dyn DiskFs, only: Option<&Arc<Node>>, until: u64, cx: &mut Ctx) -> bool {
    let id = cx.d.id;
    let list: Vec<Arc<Node>> = CHANGED.lock().iter().filter(|(v, _)| *v == id).filter_map(|(_, n)| n.upgrade()).collect();
    let mut some = false;
    let mut leaf = |fs: &mut dyn DiskFs, n: &Arc<Node>, up: u32, cx: &mut Ctx| {
        { let g = n.inner.lock(); if g.ver == g.saved_ver && g.disk != 0 || !g.on_disk || g.nlink == 0 { return false; }
          // (as `What::Node`; one without a number needs it before its directory)
          if only.is_some_and(|m| !Arc::ptr_eq(m, n)) && g.disk != 0 && matches!(&g.kind, Kind::Shm(o) if o.key() != 0) { return false; } }
        if some && crate::arch::pit::uptime_us() >= until { return true; }
        some = true;
        sync_leaf(fs, n, up, PIECE, cx);
        n.inner.lock().list();
        false
    };
    let mut dirs: Vec<Arc<Node>> = Vec::new();
    for n in &list {
        let (dir, ino) = { let g = n.inner.lock(); (matches!(g.kind, Kind::Dir(_)), g.disk) };
        // (new files and directories come below, from the directory they are in)
        if ino == 0 { continue; }
        if dir { dirs.push(n.clone()); } else if leaf(fs, n, 0, cx) { return true; }
    }
    let mut new: BTreeSet<u32> = BTreeSet::new();
    // the directories themselves, once everything in them has its number
    let mut ready: Vec<Arc<Node>> = Vec::new();
    while let Some(n) = dirs.pop() {
        let (ino, look) = { let g = n.inner.lock(); (g.disk, g.loaded && g.ver != g.saved_ver && g.on_disk && g.nlink != 0) };
        if !look || cx.d.broken.lock().contains(&n.ino) { continue; }
        if !new.insert(ino) { continue; }
        for (name, c) in vfs::entries(&n) {
            let Some(c) = disk_child(&n, &name, &c) else { continue };
            let (dir, disk, mode, dirty) = { let g = c.inner.lock(); (matches!(g.kind, Kind::Dir(_)), g.disk, g.mode, g.ver != g.saved_ver) };
            if disk != 0 { if dir && dirty { cx.d.up.lock().insert(disk, ino); } continue; }
            cx.d.loose.store(true, Ordering::Relaxed);
            if !dir { if leaf(fs, &c, ino, cx) { return true; } continue; }
            match fs.alloc_inode(S_IFDIR | (mode & 0o7777) as u16, ino) {
                Ok(k) => { let mut g = c.inner.lock(); g.disk = k; g.saved_ver = 0; g.list(); drop(g); cx.d.icache.lock().insert(k, Arc::downgrade(&c)); cx.d.up.lock().insert(k, ino); dirs.push(c.clone()); }
                Err(e) => { cx.err = Some(e); return false; }
            }
        }
        ready.push(n);
    }
    let mut first = true;
    for n in ready {
        if !first && crate::arch::pit::uptime_us() >= until { return true; }
        first = false;
        let ino = n.inner.lock().disk;
        let mut d = Open { node: n.clone(), ino, loaded: true, changed: true, entries: Vec::new(), subdirs: 0 };
        for (name, c) in vfs::entries(&n) {
            let Some(c) = disk_child(&n, &name, &c) else { continue };
            let g = c.inner.lock();
            // (something new has come since: later)
            if g.disk == 0 { return true; }
            let t = ft_of(bits_of(&g.kind));
            if t == FT_DIR { d.subdirs += 1; }
            d.entries.push((name, g.disk, t));
        }
        let up = if ino == fs.root() { ino } else { cx.d.parent_of(fs, ino) };
        cx.d.loose.store(true, Ordering::Relaxed);
        sync_dir(fs, d, up, cx);
        if cx.err.is_some() { return false; }
    }
    false
}

/// `sync.check` on the command line: is everything on the disk after a sync?
/// Looks through the whole tree, as writing back once did.
fn check(d: &Disk) {
    let Some(root) = d.root.lock().clone() else { return };
    let mut todo = alloc::vec![(root, String::new())];
    let mut bad = 0;
    while let Some((n, path)) = todo.pop() {
        let (dirty, dir) = {
            let g = n.inner.lock();
            (g.disk == 0 || g.ver != g.saved_ver || matches!(&g.kind, Kind::Shm(o) if o.has_dirty()), matches!(g.kind, Kind::Dir(_)) && g.loaded)
        };
        if dirty { bad += 1; if bad < 8 { crate::klog!("\x1b[31msync.check: /{} is not on the disk\x1b[0m", path); } }
        if dir {
            let me = n.inner.lock().disk;
            for (name, c) in vfs::entries(&n) {
                let Some(c) = disk_child(&n, &name, &c) else { continue };
                let p = alloc::format!("{}/{}", path, name);
                let k = { let g = c.inner.lock(); if matches!(g.kind, Kind::Dir(_)) { g.disk } else { 0 } };
                if k != 0 && d.fs.lock().parent(k).is_ok_and(|u| u != me) { bad += 1; if bad < 8 { crate::klog!("\x1b[31msync.check: /{} is not on the disk: wrong ..\x1b[0m", p); } }
                todo.push((c, p));
            }
        }
    }
    static RUNS: AtomicU64 = AtomicU64::new(0);
    let k = RUNS.fetch_add(1, Ordering::Relaxed);
    if k % 50 == 0 { crate::klog!("sync.check: {} syncs looked at", k + 1); }
}

/// Write a directory whose contents are written.
fn sync_dir(fs: &mut dyn DiskFs, d: Open, parent: u32, cx: &mut Ctx) {
    let Open { node, ino, loaded, changed, mut entries, subdirs } = d;
    if !changed || !loaded || cx.d.broken.lock().contains(&node.ino) {
        if changed && !loaded {
            // metadata only (chmod/chown/utime on a directory never listed, or it has moved)
            if let Err(e) = fs.set_parent(ino, parent) { cx.err = Some(e); return; }
            cx.d.up.lock().remove(&ino);
            let g = node.inner.lock();
            let links = fs.meta(ino).map(|m| m.links).unwrap_or(2);
            if let Err(e) = fs.set_meta(ino, S_IFDIR | (g.mode & 0o7777) as u16, g.uid, g.gid, g.t, links) { cx.err = Some(e); return; }
            drop(g);
            let mut g = node.inner.lock();
            sync_xattrs(fs, &mut g, cx);
            sync_flags(fs, &mut g, cx);
            g.saved_ver = g.ver;
        }
        return;
    }
    if let Some(h) = cx.d.hidden.lock().get(&node.ino) {
        for e in h { if !entries.iter().any(|x| x.0 == e.0) { entries.push(e.clone()); } }
    }
    if let Err(e) = fs.write_dir(ino, parent, &entries) { cx.err = Some(e); return; }
    let g = node.inner.lock();
    let (mode, uid, gid, t, ver) = (g.mode, g.uid, g.gid, g.t, g.ver);
    drop(g);
    if let Err(e) = fs.set_meta(ino, S_IFDIR | (mode & 0o7777) as u16, uid, gid, t, 2 + subdirs) { cx.err = Some(e); return; }
    let mut g = node.inner.lock();
    sync_xattrs(fs, &mut g, cx);
    sync_flags(fs, &mut g, cx);
    g.saved_ver = ver;
    cx.d.up.lock().remove(&ino);
    cx.dirs += 1;
}

/// chattr was used on it.
fn sync_flags(fs: &mut dyn DiskFs, g: &mut vfs::Inner, cx: &mut Ctx) {
    if g.fl & vfs::FL_NEW == 0 { return; }
    if let Err(e) = fs.set_flags(g.disk, g.fl) { cx.err = Some(e); return; }
    g.fl &= !vfs::FL_NEW;
}

/// `max`: pages of a large file; the rest stays for the next time.
fn sync_leaf(fs: &mut dyn DiskFs, c: &Arc<Node>, parent: u32, max: usize, cx: &mut Ctx) {
    let mut g = c.inner.lock();
    let pages_dirty = matches!(&g.kind, Kind::Shm(o) if o.has_dirty());
    if g.ver == g.saved_ver && g.disk != 0 && !pages_dirty { return; }
    let new = g.disk == 0;
    let (tbits, perm) = match g.kind { Kind::Symlink(_) => (S_IFLNK, 0o777), _ => (bits_of(&g.kind), (g.mode & 0o7777) as u16) };
    if new {
        match fs.alloc_inode(tbits | perm, parent) {
            Ok(n) => { g.disk = n; cx.d.icache.lock().insert(n, Arc::downgrade(c)); }
            Err(e) => { cx.err = Some(e); return; }
        }
    }
    let ino = g.disk;
    let mut whole = true;
    let res = match &g.kind {
        Kind::File(d) => {
            if g.loaded && (new || g.dirty_from != CLEAN) {
                let from = if new { 0 } else { g.dirty_from.min(d.len()) };
                let r = fs.write_file(ino, d, from);
                KEPT.fetch_add(d.len() - from, Ordering::Relaxed);
                if r.is_ok() { let l = d.len() as u64; g.disk_size = l; g.dirty_from = CLEAN; }
                r
            } else if new && !g.loaded {
                // a live-system file never opened: its data is still in the boot image
                match vfs::image_data(&g) { Some(img) => fs.write_file(ino, &img, 0), None if g.img != 0 => Err("out of memory"), None => Ok(()) }
            } else { Ok(()) }
        }
        Kind::Symlink(t) => if new { fs.write_link(ino, t) } else { Ok(()) },
        Kind::Dev(d) => if new { fs.write_dev(ino, d.number()) } else { Ok(()) },
        Kind::Shm(o) => {
            if new || o.has_dirty() {
                let o = o.clone();
                static ZERO: [u8; 4096] = [0; 4096];
                let r = o.flush(page_key(cx.d.id, ino), max, &mut |put| {
                    let (pages, size) = match put {
                        crate::mm::shm::Put::Pages(p, s) => (p, s),
                        crate::mm::shm::Put::Room(a, b) => return if fs.holes() { fs.reserve(ino, a, b) } else { Ok(()) },
                    };
                    if fs.holes() || pages.iter().all(|p| !p.1.is_empty()) { return fs.write_pages(ino, pages, size); }
                    let full: Vec<(u64, &[u8])> = pages.iter().map(|p| if p.1.is_empty() { (p.0, &ZERO[..]) } else { *p }).collect();
                    fs.write_pages(ino, &full, size)
                });
                if r.is_ok() { g.disk_size = o.size(); o.set_stored(fs.takes(ino)); }
                r.map(|all| whole = all)
            } else { Ok(()) }
        }
        _ => Ok(()),
    };
    if let Err(e) = res { cx.err = Some(e); return; }
    let links = g.nlink.clamp(1, 65000) as u16;
    if let Err(e) = fs.set_meta(ino, tbits | perm, g.uid, g.gid, g.t, links) { cx.err = Some(e); return; }
    sync_xattrs(fs, &mut g, cx);
    sync_flags(fs, &mut g, cx);
    if whole { g.saved_ver = g.ver; }
    cx.files += 1;
}

/// Memory for cached file data before clean, unopened files are dropped.
fn cache_budget() -> usize {
    let ram = crate::mm::pmm::stats().0 as usize * 4096;
    (ram / 10).clamp(16 << 20, 512 << 20)
}

/// Bytes of small files in memory, at most: counted when `evict` has looked at
/// all of them, and what came since. (Looking takes long.)
static KEPT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);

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
    pub fn sync(&self) -> i64 { let r = self.write(What::All); if r == 0 { self.finish() } else { r } }

    /// The number of the commit that is under way.
    pub fn under_way(&self) -> Option<u64> { let (number, on) = self.fs.lock().last(); on.then_some(number) }

    /// The commit under way, to its end.
    fn finish(&self) -> i64 {
        let r = self.fs.lock().finish();
        if r.is_err() { self.saved_gen.store(0, Ordering::Relaxed); return -5; }
        0
    }

    /// Write changes, and begin a commit of them.
    pub fn write(&self, what: What) -> i64 {
        let _l = self.sync.lock();
        let gen = super::persist::GEN.load(Ordering::Relaxed);
        if self.root.lock().is_none() { return 0; }
        let mut guard = self.fs.lock();
        let fs = guard.as_mut();
        if fs.read_only() { return 0; }
        let dev = block::name(fs.dev());
        let mut cx = Ctx { d: self, err: None, files: 0, dirs: 0 };
        let mut some = sync_changed(fs, what, &mut cx);
        if matches!(what, What::Pages(_)) && cx.err.is_none() {
            if fs.pending() < 8 << 20 { return 0; }
            if self.loose.load(Ordering::Relaxed) { some |= sync_changed(fs, What::All, &mut cx); }
        }
        self.loose.store(false, Ordering::Relaxed);
        let gone = self.gone();
        let open: Vec<u32> = self.orphans.lock().iter().filter_map(|n| { let g = n.inner.lock(); (g.nlink == 0 && g.disk != 0).then_some(g.disk) }).collect();
        if let Err(e) = fs.deleted(&open) { cx.err = Some(e); }
        if !some && gone.is_empty() && fs.pending() == 0 {
            if matches!(what, What::All) { self.saved_gen.store(gen, Ordering::Relaxed); }
            return 0;
        }
        for ino in gone { self.up.lock().remove(&ino); if let Err(e) = fs.free_inode(ino) { cx.err = Some(e); } }
        // the data just written is clean now: make room for the commit if needed
        if (crate::mm::pmm::available() as usize * 4096) < (16 << 20) + fs.pending() / 8 { evict(true, &mut 0); }
        let res = fs.begin();
        let err = cx.err;
        drop(guard);
        {
            // (nodes that are gone; looking at all of them pays when there are many)
            let mut c = self.icache.lock();
            if c.len() > self.icache_max.load(Ordering::Relaxed) {
                c.retain(|_, w| w.strong_count() > 0);
                self.icache_max.store(c.len() * 2 + 1024, Ordering::Relaxed);
            }
        }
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
        if matches!(what, What::All) && super::persist::GEN.load(Ordering::Relaxed) == gen { self.saved_gen.store(gen, Ordering::Relaxed); }
        if matches!(what, What::All) && crate::cmdline_arg("sync.check").is_some() { check(self); }
        0
    }

    fn parent_of(&self, fs: &mut dyn DiskFs, ino: u32) -> u32 { let p = self.up.lock().get(&ino).copied(); p.or_else(|| fs.parent(ino).ok()).unwrap_or(ino) }

    /// Inodes nobody references any more.
    fn gone(&self) -> Vec<u32> {
        self.fewer.lock().retain(|n| { let g = n.inner.lock(); g.on_disk && g.nlink != 0 && g.ver != g.saved_ver });
        let mut gone: Vec<u32> = core::mem::take(&mut *self.free_inos.lock());
        // (who opens one by a known way counts first and looks then: swift/ways.rs)
        core::sync::atomic::fence(Ordering::SeqCst);
        self.orphans.lock().retain(|n| {
            if Arc::strong_count(n) > 1 { return true; }
            let mut g = n.inner.lock();
            // (a mapping holds the pages, not the node: they are still read from there)
            if matches!(&g.kind, Kind::Shm(o) if Arc::strong_count(o) > 1) { return true; }
            if g.nlink == 0 && g.disk != 0 { gone.push(g.disk); self.icache.lock().remove(&g.disk); g.disk = 0; }
            false
        });
        gone
    }

    /// Some pages of one large file, without a commit.
    fn write_part(&self, n: &Arc<Node>) {
        let _l = self.sync.lock();
        let mut guard = self.fs.lock();
        if guard.read_only() { return; }
        let mut cx = Ctx { d: self, err: None, files: 0, dirs: 0 };
        sync_leaf(guard.as_mut(), n, 0, PIECE, &mut cx);
        drop(guard);
        n.inner.lock().list();
    }

    /// Write contents of changed files for a few milliseconds; is there more?
    fn ahead(&self, only: Option<&Arc<Node>>) -> bool {
        let _l = self.sync.lock();
        let mut guard = self.fs.lock();
        if guard.read_only() || self.root.lock().is_none() { return false; }
        let mut cx = Ctx { d: self, err: None, files: 0, dirs: 0 };
        let until = crate::arch::pit::uptime_us() + 3000;
        if only.is_none() {
            // deleted files too, with the directories they were in
            let mut gone = self.gone();
            while let Some(ino) = gone.pop() {
                self.loose.store(true, Ordering::Relaxed);
                self.up.lock().remove(&ino);
                if let Err(e) = guard.free_inode(ino) { cx.err = Some(e); }
                if crate::arch::pit::uptime_us() >= until { break; }
            }
            if !gone.is_empty() { self.free_inos.lock().append(&mut gone); return cx.err.is_none(); }
        }
        ahead(guard.as_mut(), only, until, &mut cx) && cx.err.is_none()
    }

    /// Has anything changed since the last sync?
    pub fn dirty(&self) -> bool { super::persist::GEN.load(Ordering::Relaxed) != self.saved_gen.load(Ordering::Relaxed) }
    pub fn space(&self) -> Space { self.fs.lock().space() }
    pub fn magic(&self) -> i64 { self.fs.lock().magic() }
    pub fn describe(&self) -> String { self.fs.lock().describe() }
    pub fn read_only(&self) -> bool { self.fs.lock().read_only() }

    /// Everything in its place on the disk, for whoever reads it next.
    pub fn settle(&self) {
        let mut fs = self.fs.lock();
        if let Err(e) = fs.settle() { crate::klog!("\x1b[31m{}: {}\x1b[0m", block::name(fs.dev()), e); }
    }

    /// The last mount of it is gone.
    pub fn close(&self) {
        DISKS.lock().retain(|d| d.id != self.id);
        *self.root.lock() = None;
        self.settle();
    }
}

/// Show the file system `fs` through the VFS: the disk and its root.
pub fn open(id: u16, mut fs: Box<dyn DiskFs>) -> Result<(Arc<Disk>, Arc<Node>), &'static str> {
    let icache = Mutex::new(BTreeMap::new());
    let ino = fs.root();
    let root = node_for(id, &icache, fs.as_mut(), ino)?;
    let dev = fs.dev();
    let d = Arc::new(Disk { id, dev, num: block::rdev(dev), special: fs.special(), fs: Mutex::new(fs), root: Mutex::new(Some(root.clone())), icache, orphans: Mutex::new(Vec::new()), fewer: Mutex::new(Vec::new()),
        free_inos: Mutex::new(Vec::new()), hidden: Mutex::new(BTreeMap::new()), broken: Mutex::new(BTreeSet::new()),
        saved_gen: AtomicU64::new(super::persist::GEN.load(Ordering::Relaxed)), last_err: AtomicU64::new(0), loose: core::sync::atomic::AtomicBool::new(false), up: Mutex::new(BTreeMap::new()), sync: Mutex::new(()), icache_max: core::sync::atomic::AtomicUsize::new(1024) });
    if d.num >> 48 == 0 { NUMBERS[id as usize % 64].store((id as u64) << 48 | d.num, Ordering::Relaxed); }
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

/// Disks where nothing changes put things in their place (at every sync).
pub fn idle() {
    let l: Vec<Arc<Disk>> = DISKS.lock().clone();
    for d in l { if !d.dirty() { let mut fs = d.fs.lock(); if let Err(e) = fs.idle() { crate::klog!("\x1b[31m{}: {}\x1b[0m", block::name(fs.dev()), e); } } }
}

/// Called often, with no lock held: work of the file systems that can wait, a
/// little every other millisecond.
pub fn tend() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    if !super::ext2::TEND.load(Ordering::Relaxed) { return; }
    let now = crate::arch::pit::uptime_ms();
    if now < NEXT.load(Ordering::Relaxed) { return; }
    NEXT.store(now + 2, Ordering::Relaxed);
    let Some(l) = DISKS.try_lock().map(|l| l.clone()) else { return };
    let mut more = false;
    for d in l {
        let Some(mut fs) = d.fs.try_lock() else { more = true; continue };
        match fs.tend() { Ok(m) => more |= m, Err(e) => crate::klog!("\x1b[31m{}: {}\x1b[0m", block::name(fs.dev()), e) }
    }
    if !more { super::ext2::TEND.store(false, Ordering::Relaxed); }
}

/// The computer is about to go off, after the last sync. Nobody runs any more
/// who could use a file without a name.
pub fn settle() {
    let l: Vec<Arc<Disk>> = DISKS.lock().clone();
    for d in l {
        let open: Vec<Arc<Node>> = core::mem::take(&mut *d.orphans.lock());
        let mut some = false;
        for n in open {
            let mut g = n.inner.lock();
            if g.nlink == 0 && g.disk != 0 { d.icache.lock().remove(&g.disk); d.free_inos.lock().push(g.disk); g.disk = 0; g.on_disk = false; some = true; }
        }
        if some { d.sync(); }
        d.settle();
    }
}

/// Too much waits in memory. Some of it is written and the program that
/// writes goes on; all of it at once would hold up everybody.
pub fn sync_disks() {
    let l: Vec<Arc<Disk>> = DISKS.lock().clone();
    for d in l {
        // (it has enough to do; unless there is far too much already)
        if block::busy(d.fs.lock().dev()) && !far_too_much() { continue; }
        if !d.ahead(None) || d.fs.lock().pending() >= 8 << 20 { d.write(What::Pages(PIECE)); }
    }
}

/// Pages of files written before others get their turn at the kernel (512 KiB).
const PIECE: usize = 128;

/// Before a sync: is there so much to write (all, or this file) that it is
/// better done in pieces? Then one has been written, and the call is made
/// again after others had their turn.
pub fn piece(n: Option<&Arc<Node>>) -> bool {
    let (dirty, vol) = match n {
        Some(n) => { let g = n.inner.lock(); (match &g.kind { Kind::Shm(o) if g.on_disk && g.disk != 0 => o.dirty_pages(), _ => 0 }, Some(g.vol)) }
        None => (shm::DIRTY.load(Ordering::Relaxed), None),
    };
    // (this file first, if it is a large one)
    if n.is_none() || dirty <= 2 * PIECE {
        let l: Vec<Arc<Disk>> = DISKS.lock().iter().filter(|d| vol.is_none_or(|v| v == d.id)).cloned().collect();
        if l.iter().any(|d| d.ahead(n)) { return true; }
        if dirty <= 2 * PIECE { return false; }
    }
    let l: Vec<Arc<Disk>> = DISKS.lock().iter().filter(|d| vol.is_none_or(|v| v == d.id)).cloned().collect();
    match n {
        Some(n) => { for d in l { d.write_part(n); } }
        None => for d in l { d.write(What::Pages(PIECE)); },
    }
    let after = match n { Some(n) => { let g = n.inner.lock(); match &g.kind { Kind::Shm(o) => o.dirty_pages(), _ => 0 } } None => shm::DIRTY.load(Ordering::Relaxed) };
    after < dirty // (else it does not work this way)
}

/// fsync: this file, or this directory with what is in it.
pub fn sync_node(n: &Arc<Node>) -> i64 {
    let r = begin_node(n);
    if r != 0 { return r; }
    let vol = n.inner.lock().vol;
    disk(vol).map_or(0, |d| d.finish())
}

fn begin_node(n: &Arc<Node>) -> i64 {
    let (vol, clean) = {
        let g = n.inner.lock();
        if !g.on_disk { return 0; }
        (g.vol, g.disk != 0 && g.ver == g.saved_ver && !matches!(&g.kind, Kind::Shm(o) if o.has_dirty()))
    };
    let Some(d) = disk(vol) else { return 0 };
    if clean {
        // written, by a sync that is not at its end: where it is on the disk
        // may be known only in memory. (Never a commit without the
        // directories: see `loose`.)
        if d.fs.lock().pending() == 0 { return 0; }
    }
    d.write(What::Node(n))
}

/// fdatasync of a file that is where it was and as long as it was: its changed
/// pages go to the disk and no commit is needed (the times wait for the next
/// one, as on Linux). Some(ticket): `settled` tells when they are there. None:
/// this file needs more than that.
pub fn contents(n: &Arc<Node>) -> Option<u64> {
    let (vol, on_disk) = { let g = n.inner.lock(); (g.vol, g.on_disk && g.disk != 0) };
    if !on_disk { return None; }
    let d = disk(vol)?;
    let _l = d.sync.lock();
    if d.loose.load(Ordering::Relaxed) { return None; }
    let mut fs = d.fs.lock();
    let mut g = n.inner.lock();
    let (ino, size) = (g.disk, g.disk_size);
    match &g.kind {
        Kind::Shm(o) => {
            let o = o.clone();
            if o.size() != size || o.dirty_pages() > 256 { return None; }
            if !o.has_dirty() { if !fs.overwrite(ino, &[], size).ok()? { return None; } } else {
                o.flush(page_key(d.id, ino), usize::MAX, &mut |put| match put {
                    crate::mm::shm::Put::Pages(p, s) if s == size && fs.overwrite(ino, p, size)? => Ok(()),
                    _ => Err("not in its place"),
                }).ok()?;
            }
        }
        Kind::File(b) if g.loaded && b.len() as u64 == size && size != 0 => {
            if g.dirty_from == CLEAN || g.dirty_from >= b.len() { if !fs.overwrite(ino, &[], size).ok()? { return None; } } else {
                let first = g.dirty_from / 4096;
                if b.len() - first * 4096 > 1 << 20 { return None; }
                let mut tail = b[first * 4096..].to_vec();
                tail.resize(tail.len().next_multiple_of(4096), 0);
                let pages: Vec<(u64, &[u8])> = tail.chunks(4096).enumerate().map(|(i, c)| ((first + i) as u64, c)).collect();
                if !fs.overwrite(ino, &pages, size).ok()? { return None; }
                g.dirty_from = CLEAN;
            }
        }
        _ => return None,
    }
    Some(block::ticket(fs.dev()))
}
/// Is what was written until that ticket safe? None: not yet.
pub fn settled(vol: u16, ticket: u64) -> Option<bool> { let d = disk(vol)?; block::landed(d.dev, ticket) }

/// Begin to save this file, or everything on the installed root. Ok(0): there
/// is nothing to wait for; else what `landed` asks for.
pub fn begin(n: Option<&Arc<Node>>) -> Result<u64, i64> {
    let vol = n.map_or(0, |n| n.inner.lock().vol);
    let Some(d) = disk(vol) else { return Ok(0) };
    let r = match n { Some(n) => begin_node(n), None if d.dirty() => d.write(What::All), None => 0 };
    if r != 0 { return Err(r); }
    // (what was written before may be in one that has not ended)
    Ok(d.under_way().unwrap_or(0))
}

/// Has that commit ended? None: not yet.
pub fn landed(vol: u16, number: u64) -> Option<i64> {
    let Some(d) = disk(vol) else { return Some(0) };
    let r = d.fs.lock().step(number)?;
    if r.is_err() { d.saved_gen.store(0, Ordering::Relaxed); return Some(-5); }
    if vol == 0 { trim(); }
    Some(0)
}

/// Is the disk still busy with what was written to this file system?
pub fn busy(vol: u16) -> bool { disk(vol).is_some_and(|d| { let dev = d.fs.lock().dev(); block::busy(dev) }) }

/// Has a disk with a file system enough to do for now?
pub fn fed() -> bool { let l: Vec<Arc<Disk>> = DISKS.lock().clone(); l.iter().any(|d| { let dev = d.fs.lock().dev(); block::busy(dev) }) }

/// msync of a mapped file.
pub fn sync_object(o: &ShmObj) -> i64 {
    let k = o.key();
    if k == 0 { return super::persist::sync(false); }
    let n = disk((k >> 40) as u16).and_then(|d| { let n = d.icache.lock().get(&(k as u32)).and_then(|w| w.upgrade()); n });
    n.map_or(0, |n| sync_node(&n))
}

/// Drop cached file data when it is over the budget.
pub fn trim() {
    // (this looks at every file)
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = crate::arch::pit::uptime_ms();
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) < 30_000 && !crate::mm::pmm::short() { return; }
    LAST.store(now, Ordering::Relaxed);
    let mut freed = 0usize;
    if KEPT.load(Ordering::Relaxed) > cache_budget() {
        let mut kept = evict(false, &mut freed);
        if kept > cache_budget() { kept = evict(true, &mut freed); }
        KEPT.store(kept, Ordering::Relaxed);
    }
    trim_pages();
}

/// Called with no locks held: shrink the caches while there is still some
/// memory left, at most once a second (a fast disk fills all of it in less:
/// where only the reserve is left, fifty times).
pub fn relieve() {
    static LAST: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    // what programs that ended still hold comes first (nothing is held here:
    // others may go in between)
    while crate::mm::paging::graves() && crate::mm::pmm::short() { crate::mm::paging::bury(1024); crate::arch::smp::breathe(); }
    if crate::mm::paging::take_out_of_memory() && crate::mm::pmm::short() { crate::proc::kill_largest(); }
    if !crate::mm::pmm::short() { return; }
    let now = crate::arch::pit::uptime_ms();
    if now.saturating_sub(LAST.load(Ordering::Relaxed)) >= if crate::mm::pmm::available() < 256 { 20 } else { 1000 } {
        LAST.store(now, Ordering::Relaxed);
        // a few megabytes at a time, the oldest first, until it is enough
        let most = (crate::mm::pmm::stats().0 / 8 / 4096).max(1);
        for _ in 0..most {
            let n = reclaim_pages(4096);
            crate::arch::smp::breathe();
            if n == 0 || !tight() { break; }
        }
        if crate::mm::pmm::short() { reclaim(); }
        if !crate::mm::pmm::short() { return; }
    }
    // (no page of the program is in use by the kernel here.) One write at a
    // time, the others go in between
    for _ in 0..16 {
        if crate::mm::swap::make_room(crate::mm::swap::BATCH, true) < crate::mm::swap::BATCH / 4 || !crate::mm::pmm::short() { break; }
        crate::arch::smp::breathe();
    }
}

/// Does this file system keep the attributes of chattr?
pub fn has_flags(vol: u16) -> bool { disk(vol).is_some_and(|d| d.fs.lock().has_flags()) }

/// Where a file lies on its device (FS_IOC_FIEMAP), once it is written.
pub fn places(node: &Arc<Node>, at: u64, end: u64, max: usize) -> Option<Vec<(u64, u64, u64, u32)>> {
    let vol = { let g = node.inner.lock(); if !g.on_disk { return None; } g.vol };
    let d = disk(vol)?;
    if !d.fs.lock().has_flags() { return None; }
    if d.sync() != 0 { return None; }
    let ino = node.inner.lock().disk;
    let r = d.fs.lock().places(ino, at, end, max);
    r.ok()
}

/// The parts of a file the disk has something for, from `from` on.
pub fn written(node: &Arc<Node>, from: u64) -> Option<Vec<(u64, u64)>> {
    let (vol, ino, size) = { let g = node.inner.lock(); if !g.on_disk || g.disk == 0 || !matches!(g.kind, Kind::Shm(_)) { return None; } (g.vol, g.disk, g.disk_size) };
    let l = disk(vol)?.fs.lock().places(ino, from, size.max(from + 1), usize::MAX).ok()?;
    Some(l.into_iter().filter(|p| p.3 & 0x800 == 0).map(|p| (p.0, p.0 + p.2)).collect())
}
/// Where a file lies on its device, page by page, for swap. It is on the disk
/// then, and whole.
pub fn extents(node: &Arc<Node>) -> Result<(usize, Vec<crate::mm::swap::Extent>), &'static str> {
    let (vol, on_disk) = { let g = node.inner.lock(); (g.vol, g.on_disk) };
    let d = disk(vol).filter(|_| on_disk).ok_or("not a file on a disk")?;
    if d.sync() != 0 { return Err("the file system cannot be written"); }
    let ino = node.inner.lock().disk;
    if ino == 0 { return Err("not a file on a disk"); }
    let mut fs = d.fs.lock();
    let l = fs.extents(ino)?;
    Ok((fs.dev(), l))
}

/// The device of a mounted file system got longer: use it (EXT4_IOC_RESIZE_FS).
pub fn grow(vol: u16, blocks: u64) -> i64 {
    let Some(d) = disk(vol) else { return -25 };
    let _sync = d.sync.lock();
    let r = d.fs.lock().grow(blocks);
    match r {
        Ok(()) => 0,
        Err(e) => { crate::klog!("{}: cannot grow: {}", block::name(d.dev), e); if e.contains("read-only") { -30 } else if e.contains("only grow") { -22 } else if e.contains("cannot change") { -95 } else { -5 } }
    }
}

/// Tell the device which parts of [from, to) no file uses (FITRIM): how many
/// bytes that were.
pub fn give_back(vol: u16, from: u64, to: u64, least: u64) -> i64 {
    let Some(d) = disk(vol) else { return -25 };
    let (size, dev, group) = { let mut f = d.fs.lock(); if f.read_only() { return -30; } if !f.holes() { return -95; } let s = f.space(); (s.blocks * s.bs, f.dev(), s.bs * s.bs * 8) };
    if block::discard_max(dev) == 0 { return -95; }
    if from >= size || least > group { return -22; }
    if d.sync() != 0 { return -5; }
    let mut done = 0;
    for n in (from / group) as u32.. {
        // (what is free now stays so until the device has been told)
        let mut f = d.fs.lock();
        let list = match f.unused(n, least) { Ok(Some(l)) => l, Ok(None) => break, Err(_) => return -5 };
        for (at, len) in list {
            let (a, b) = (at.max(from), (at + len).min(to));
            if a >= b { continue; }
            let r = block::discard(dev, a, b - a);
            if r < 0 { return r; }
            done += b - a;
        }
        drop(f);
        if crate::proc::kill_pending() { return -4; }
        crate::arch::smp::breathe();
        if (n as u64 + 1).saturating_mul(group) >= to { break; }
    }
    done as i64
}

/// Is a file system mounted from `dev`?
pub fn on_device(dev: usize) -> bool { DISKS.lock().iter().any(|d| d.fs.lock().dev() == dev) }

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
        fs.set_meta(i, S_IFDIR | 0o755, 0, 0, vfs::Times::secs(now), 2)?;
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
        let t = vfs::Times::secs(octal(&h[136..148]));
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
            if typ == b'5' { fs.set_meta(ext2::ROOT_INO, S_IFDIR | mode, uid, gid, t, 2)?; }
            continue;
        }
        let (parent, leaf) = vfs::split_parent(&path);
        let pi = p.dir_of(fs, &parent, now)?;
        match typ {
            b'5' => {
                match p.ino.get(&path).copied() {
                    Some(i) if p.kids.contains_key(&i) => { fs.set_meta(i, S_IFDIR | mode, uid, gid, t, 2)?; }
                    _ => {
                        p.drop_entry(fs, &path)?;
                        let i = fs.alloc_inode(S_IFDIR | mode, pi)?;
                        fs.set_meta(i, S_IFDIR | mode, uid, gid, t, 2)?;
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
                fs.set_meta(i, tb | perm, uid, gid, t, 1)?;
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
                fs.set_meta(ti, m.mode, m.uid, m.gid, m.t, l)?;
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
        fs.set_meta(d, m.mode, m.uid, m.gid, m.t, 2 + subdirs)?;
    }
    Ok((files, bytes))
}

fn format_with(dev: usize, img: &[u8]) -> Result<(usize, u64), &'static str> {
    ext2::mkfs(dev, "freetnu")?;
    let mut fs = Fs::mount(dev)?;
    let r = populate(&mut fs, img)?;
    fs.commit()?;
    fs.settle()?;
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
