//! In-memory VFS (the live system's root filesystem). Nodes are reference
//! counted so hard links are simply the same node in several directories.
use super::mount::{self, Loc, Mnt};
use super::notify;
use alloc::collections::BTreeMap;
use alloc::string::{String, ToString};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use spin::Mutex;
use super::held::Held;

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
    Vt(u8), Console, Null, Zero, Random, Urandom, Kmsg, Fb, Kbd, Full, Tun, Fuse, Uhid, Uinput, Udmabuf, Latency, Rtc, Rfkill, /// USB serial: ttyACM or ttyUSB, and its number
    TtyUsb(bool, u8), /// /dev/mapper/control (drivers::block::dm)
    DmControl, /// /dev/loop-control (drivers::block::loops)
    LoopControl, Blk(u16), BootFile(u8), Input(u8), Ptmx, PtyM(u16), Pts(u16), Dri, Card(u8),
    /// NVIDIA's driver: 255 /dev/nvidiactl, 254 /dev/nvidia-modeset, n /dev/nvidiaN
    Nvidia(u8),
    /// a sysfs-style attribute file (text read and written whole): drivers::gpu
    Attr(u16),
    /// a variable of the UEFI firmware (drivers::efi)
    Efi(u16),
    /// ALSA: 0 /dev/snd/controlC0, 1 /dev/snd/pcmC0D0p, 2 timer, 3 /dev/snd/pcmC0D0c (drivers::sound)
    Snd(u8),
    /// usbfs /dev/bus/usb/BBB/DDD: bus << 8 | device number (drivers::xhci)
    Usb(u16, u32),
    /// the reports of a HID device, /dev/hidrawN (drivers::hidraw)
    Hidraw(u8),
    /// cameras, /dev/videoN (drivers::uvc)
    Video(u8),
    /// /dev/tty: the terminal of whoever opens it
    Tty,
    /// a device there is no driver for: major << 20 | minor, block device
    Num(u32, bool),
    /// /dev/gfxtest (drivers::gfxtest), only with the `gfxtest` boot option
    GfxTest }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ProcFile {
    /** pagemap */ PidPages(u32), /** kpageflags, kpagecount */ PageFlags, PageCount, Meminfo, Uptime, Cpuinfo, Version, Release, Cmdline, Mounts, Pci, Loadavg, SchedDebug, LockStat, BootImage, FreeDebug, Stat, Filesystems,
    Keys, KeyUsers, NetDev, NetRoute, NetArp, NetTcp, NetUdp, NetTcp6, NetUdp6, NetIfInet6, NetIpv6Route, NetUnix, NetWireless, NetWlan, NetWwan, Gpu, Modules, AcpiDevices, SysvShm, SysvSem, Interrupts, Swaps, Partitions, DiskStats, BlkStat(u32), Kallsyms, LastPid, Ksm(u8), NodeInfo, RootImage, WlanDevs,
    PidStat(u32), PidStatus(u32), PidCmdline(u32), PidComm(u32), PidMaps(u32), PidEnviron(u32), PidStack(u32), PidMounts(u32),
    /** timens_offsets */ PidTimes(u32), /** coredump_filter */ PidDump(u32), PidMountinfo(u32), SysvMsg, Locks, PidLimits(u32), PidOom(u32), PidCgroup(u32), PidStatm(u32), PidChildren(u32), PidIo(u32), PidAuxZero(u32), /** how readily the memory killer takes it (-1000 never, 1000 first), the old scale */ PidOomAdj(u32), PidOomOld(u32), PidFdInfo(u32, u32), PidUidMap(u32), PidGidMap(u32), PidSetgroups(u32), /** a program's memory; the place in the file is the address */ PidMem(u32), PidAuxv(u32), /** what is in memory of each mapping; of all together */ PidSmaps(u32, bool),
    /// an attribute of /sys/class/net/<interface index>
    NetAttr(u32, u8),
    /// a setting of an interface (net::conf)
    NetConf(u32),
    /// /proc/sys/debug/exception-trace
    FaultTrace, DropCaches }

impl ProcFile {
    /// What only those may see who may look into the task (its memory, where
    /// things are in it, its files): the task.
    pub fn private(self) -> Option<u32> {
        match self {
            ProcFile::PidMem(p) | ProcFile::PidPages(p) | ProcFile::PidMaps(p) | ProcFile::PidSmaps(p, _) | ProcFile::PidEnviron(p) | ProcFile::PidAuxv(p) | ProcFile::PidIo(p) | ProcFile::PidStack(p) | ProcFile::PidFdInfo(p, _) => Some(p),
            _ => None,
        }
    }
}

pub enum Kind {
    File(Vec<u8>),
    Dir(BTreeMap<String, Arc<Node>>),
    Dev(Device),
    Proc(ProcFile),
    Symlink(String),
    /// AF_UNIX socket bound to a path
    Socket(usize),
    /// named pipe
    Fifo(crate::fs::file::PipeRef),
    /// Regular file kept in shared pages (memfd, /dev/shm, RAM files mapped
    /// MAP_SHARED): every mapping sees the same memory.
    Shm(Arc<crate::mm::shm::ShmObj>),
    /// A namespace that was given a name (mount --bind /proc/PID/ns/net FILE).
    Ns(Arc<dyn super::devfile::DevFile>),
}

/// Times of a file, in nanoseconds since 1970: when its contents changed, when
/// it was read, when anything about it changed, when it was made.
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Times { pub m: i64, pub a: i64, pub c: i64, pub b: i64 }
pub fn stamp() -> i64 { crate::time::now_ns() as i64 }
impl Times {
    /// All of them the same.
    pub fn at(ns: i64) -> Times { Times { m: ns, a: ns, c: ns, b: ns } }
    pub fn secs(s: u64) -> Times { Self::at(ns_of(s as i64, 0)) }
    pub fn m_secs(&self) -> u64 { self.m.div_euclid(1_000_000_000).max(0) as u64 }
}
pub fn ns_of(s: i64, ns: i64) -> i64 { s.saturating_mul(1_000_000_000).saturating_add(ns) }

pub struct Inner {
    pub kind: Kind,
    pub mode: u32, // permission bits only
    pub uid: u32,
    pub gid: u32,
    pub t: Times,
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
    /// The number programs see (st_ino) of what was read from a disk: its
    /// inode there, the same after every start (or what a FUSE program says).
    /// 0: `Node::ino`.
    pub number: u64,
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
    /// chattr: FS_*_FL (`fixed`), and FL_NEW when the disk has others.
    pub fl: u32,
    /// The node this is, and whether it stands in the list of changed nodes
    /// (fs::diskroot::changed).
    me: Weak<Node>,
    pub listed: bool,
}

pub const FL_IMMUTABLE: u32 = 0x10;
pub const FL_APPEND: u32 = 0x20;
pub const FL_NOATIME: u32 = 0x80;
/// What programs may set (the others describe how it lies on the disk).
pub const FL_USER: u32 = 0x3_c0ff;
pub const FL_NEW: u32 = 1 << 31;
/// Made without a name (O_TMPFILE); it may get one.
pub const FL_NAMELESS: u32 = 1 << 30;

/// Nothing of it may be changed (`FL_IMMUTABLE`), or only added (`FL_APPEND`).
pub fn fixed(n: &Node, how: u32) -> Result<(), i64> { if n.inner.lock().fl & how != 0 { Err(-1) } else { Ok(()) } }

/// `dirty_from` value of a node whose data is saved.
pub const CLEAN: usize = usize::MAX;
static NEXT_VER: AtomicU64 = AtomicU64::new(1);

impl Inner {
    /// The node this is; None: it ends.
    pub fn me(&self) -> Option<Arc<Node>> { self.me.upgrade() }
    pub fn me_weak(&self) -> Weak<Node> { self.me.clone() }
    /// File data changed from byte `from` on.
    pub fn mark(&mut self, from: usize) {
        self.ver = NEXT_VER.fetch_add(1, Ordering::Relaxed);
        self.img = 0;
        if from < self.dirty_from { self.dirty_from = from; }
        self.t.c = stamp();
        crate::fs::persist::touch();
        self.list();
    }
    /// Only metadata (mode, owner, times) changed.
    pub fn mark_meta(&mut self) {
        self.t.c = stamp();
        self.ver = NEXT_VER.fetch_add(1, Ordering::Relaxed);
        crate::fs::persist::touch();
        self.list();
    }
    /// It is read: relatime, as on Linux. The time reaches a disk when
    /// something else about the file is written.
    pub fn read_now(&mut self, always: bool) { if self.read_due(always) { self.t.a = stamp(); } }
    /// (a rough look at the clock is enough for a day)
    pub fn read_due(&self, always: bool) -> bool {
        let t = &self.t;
        always || t.a <= t.m || t.a <= t.c || crate::time::rough_ns() as i64 - (t.a as i64) >= 86_400_000_000_000
    }
    /// What is on a disk is written there from a list of what changed.
    pub fn list(&mut self) {
        if self.on_disk && !self.listed { self.listed = true; crate::fs::diskroot::changed(self.vol, self.me.clone()); }
    }
}

pub struct Node {
    pub ino: u64,
    /// Open files of it: for writing, and all (fs::file counts them).
    pub open: [AtomicU32; 2],
    /// What somebody wants to be told of it (fs::notify).
    pub watch: AtomicU32,
    pub inner: Held<Inner>,
    /// An overlay has shown it, a file of a lower directory: it is changed by
    /// its name in that directory, and by no other way.
    pub lower: AtomicBool,
    /// Something is mounted at one of its entries, or was.
    pub mounts: AtomicBool,
    /// It is what is seen where something is mounted, or was.
    pub top: AtomicBool,
}

/// (above the numbers of inodes on disks, `Inner::number`; 32-bit programs can
/// read 32 bits of it)
static NEXT_INO: AtomicU64 = AtomicU64::new(1 << 31);

/// A node is dropped: what is known of it elsewhere goes too.
fn gone(vol: u16, ino: u64) {
    if vol == super::overlay::OVERLAY { super::overlay::forget(ino); } else if super::fuse::is(vol) { super::fuse::forget(vol, ino); }
}

impl Drop for Node {
    /// A tree goes from a list, not by recursion: a program can nest
    /// directories deeper than the kernel stack is.
    fn drop(&mut self) {
        crate::swift::path::left(self);
        let _k = crate::swift::path::kernel();
        gone(self.inner.get_mut().vol, self.ino);
        let mut todo: Vec<Arc<Node>> = match core::mem::replace(&mut self.inner.get_mut().kind, Kind::File(Vec::new())) { Kind::Dir(m) => m.into_values().collect(), _ => return };
        while let Some(n) = todo.pop() {
            // (the last one of it: what is in it goes from here)
            if Arc::strong_count(&n) != 1 { continue; }
            crate::swift::path::left(&n);
            let mut g = n.inner.lock();
            if let Kind::Dir(m) = &mut g.kind { todo.extend(core::mem::take(m).into_values()); }
        }
    }
}

impl Node {
    pub fn new(kind: Kind, mode: u32, uid: u32, gid: u32) -> Arc<Node> { Node::numbered(NEXT_INO.fetch_add(1, Ordering::Relaxed), kind, mode, uid, gid) }
    fn numbered(ino: u64, kind: Kind, mode: u32, uid: u32, gid: u32) -> Arc<Node> {
        Arc::new_cyclic(|me| Node {
            open: [AtomicU32::new(0), AtomicU32::new(0)], watch: AtomicU32::new(0),
            lower: AtomicBool::new(false),
            mounts: AtomicBool::new(false),
            top: AtomicBool::new(false),
            ino,
            inner: Held::new(Inner { fl: 0, kind, mode, uid, gid, t: Times::at(stamp()), nlink: 1, ver: NEXT_VER.fetch_add(1, Ordering::Relaxed), dirty_from: 0,
                on_disk: false, loaded: true, disk: 0, number: 0, disk_size: 0, saved_ver: 0, img: 0, vol: 0,
                xattrs: Vec::new(), xa_disk: false, xa_dirty: false, me: me.clone(), listed: false }),
        })
    }
    /// st_ino, with the node's lock held by the caller
    pub fn number(&self, g: &Inner) -> u64 { if g.number != 0 { g.number } else { self.ino } }
    /// The root of the /proc of a pid namespace: the tasks (procfs::dynamic),
    /// and all else as in the first one's.
    pub fn proc_root(space: u64) -> Arc<Node> { Node::numbered(PROC_ROOTS | space, Kind::Dir(BTreeMap::new()), 0o555, 0, 0) }
    pub fn new_dir(mode: u32, uid: u32, gid: u32) -> Arc<Node> { Node::new(Kind::Dir(BTreeMap::new()), mode, uid, gid) }
    pub fn is_dir(&self) -> bool { matches!(self.inner.lock().kind, Kind::Dir(_)) }
    pub fn type_bits(&self) -> u32 {
        match self.inner.lock().kind {
            Kind::File(_) | Kind::Ns(_) | Kind::Proc(_) | Kind::Shm(_) => S_IFREG,
            Kind::Dir(_) => S_IFDIR,
            Kind::Dev(Device::Blk(_) | Device::Num(_, true)) => S_IFBLK,
            Kind::Dev(Device::BootFile(_) | Device::Attr(_) | Device::Efi(_)) => S_IFREG,
            Kind::Dev(_) => S_IFCHR,
            Kind::Symlink(_) => S_IFLNK,
            Kind::Socket(_) => 0o140000,
            Kind::Fifo(_) => S_IFIFO,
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
            Kind::Dev(Device::Efi(i)) => crate::drivers::efi::read(*i).map_or(0, |v| v.len() as u64),
            Kind::Dev(Device::Attr(_)) => 4096,
            _ => 0,
        }
    }
}

pub static ROOT: Mutex<Option<Arc<Node>>> = Mutex::new(None);
/// /dev/shm: regular files created there are shared memory objects.
pub static SHM_DIR_INO: AtomicU64 = AtomicU64::new(u64::MAX);
pub static PROC_ROOT_INO: AtomicU64 = AtomicU64::new(u64::MAX);
/// The roots of the /proc of other pid namespaces have this and its number.
const PROC_ROOTS: u64 = 1 << 62;
/// Is this the root of a /proc? The pid namespace it shows (0: the first).
pub fn proc_space(ino: u64) -> Option<u64> {
    if ino == PROC_ROOT_INO.load(Ordering::Relaxed) { Some(0) } else if ino >> 62 == 1 { Some(ino & (PROC_ROOTS - 1)) } else { None }
}

// ------------------------------------------------------------ mounts

/// A mount of the global tree. `mnt.node` replaces `original` in the tree:
/// it is entry `name` of `dir`.
pub struct Mount { pub target: String, pub mnt: Arc<Mnt>, pub original: Arc<Node>, dir: Arc<Node>, name: String }
impl Mount { pub fn at(&self, dir: &Node, name: &str) -> bool { core::ptr::eq(Arc::as_ptr(&self.dir), dir) && self.name == name } }
pub static MOUNTS: Mutex<Vec<Mount>> = Mutex::new(Vec::new());

/// Counts changes of the mount table (poll on /proc/mounts and mountinfo).
static MOUNT_EVENT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(1);
pub fn mount_event() -> u64 { MOUNT_EVENT.load(core::sync::atomic::Ordering::Relaxed) }
pub fn mount_changed() { MOUNT_EVENT.fetch_add(1, core::sync::atomic::Ordering::SeqCst); crate::swift::forget(); crate::proc::tell(crate::proc::thing::MOUNTS); }

/// Mount over the directory or file at `target` (canonical path).
pub fn mount_node(target: &str, mnt: Arc<Mnt>) -> Result<(), i64> {
    let node = mnt.node.clone();
    let (parent, name) = split_parent(target);
    if name.is_empty() { return Err(-16); }
    let dir = lookup(&parent, true)?;
    ensure_dir(&dir);
    // (both change at once for those who come by: swift::path)
    let mut mounts = MOUNTS.lock();
    let original = {
        let mut g = dir.inner.lock();
        let Kind::Dir(m) = &mut g.kind else { return Err(-20) };
        let old = m.get(&name).cloned().ok_or(-2i64)?;
        // (`dir` is locked, and with a bind of it on something below it is
        // on both sides)
        let is_dir = |n: &Arc<Node>| Arc::ptr_eq(&dir, n) || n.is_dir();
        if is_dir(&old) != is_dir(&node) { return Err(-20); }
        node.top.store(true, Ordering::Relaxed);
        dir.mounts.store(true, Ordering::Relaxed);
        m.insert(name.clone(), node);
        old
    };
    mounts.push(Mount { target: target.to_string(), mnt: mnt.clone(), original, dir, name });
    drop(mounts);
    mount::joined(target, &mnt);
    mount_changed();
    Ok(())
}

/// Undo the last mount on `target`; returns it.
pub fn umount(target: &str) -> Result<Arc<Mnt>, i64> {
    let mut mounts = MOUNTS.lock();
    let idx = mounts.iter().rposition(|m| m.target == target).ok_or(-22i64)?;
    let m = mounts.remove(idx);
    if let Kind::Dir(map) = &mut m.dir.inner.lock().kind { map.insert(m.name.clone(), m.original.clone()); }
    drop(mounts);
    mount_changed();
    Ok(m.mnt)
}

pub fn is_mountpoint(target: &str) -> bool { MOUNTS.lock().iter().any(|m| m.target == target) }

/// MS_REMOUNT | MS_BIND on a mount of the global tree.
pub fn set_mount_flags(target: &str, flags: u32) -> Result<(), i64> {
    { let g = MOUNTS.lock(); let m = &g.iter().rev().find(|m| m.target == target).ok_or(-22i64)?.mnt; m.flags.store(mount::changed(m.flags(), flags), Ordering::Relaxed); }
    mount_changed();
    Ok(())
}

/// The mount of the global tree at entry `name` of `dir`.
pub fn graft(dir: &Arc<Node>, name: &str) -> Option<Arc<Mnt>> {
    MOUNTS.lock().iter().rev().find(|m| Arc::ptr_eq(&m.dir, dir) && m.name == name).map(|m| m.mnt.clone())
}

pub fn root() -> Arc<Node> { ROOT.lock().as_ref().expect("vfs: no root").clone() }

pub fn init() {
    *ROOT.lock() = Some(Node::new_dir(0o755, 0, 0));
}

/// Read a node's directory entries or file data from the root disk if they
/// are not in memory yet.
pub fn ensure(n: &Node) {
    let (loaded, img, vol, on_disk) = { let g = n.inner.lock(); (g.loaded, g.img, g.vol, g.on_disk) };
    if loaded { return; }
    if super::fuse::is(vol) { super::fuse::fill(n); return; }
    if vol == crate::drivers::efi::UNREAD { crate::drivers::efi::fill(n); } else if vol >= super::procfs::FDINFO { super::procfs::load_dir(n, vol); } else if vol == super::overlay::OVERLAY { super::overlay::load(n); } else if img != 0 { load_image(n); } else if vol != 0 && !on_disk { crate::fs::volume::load(n); } else { crate::fs::diskroot::load(n); }
}

/// Is the file's data, as it is now, in the boot image? (`img` goes when a
/// file is written, and a shared mapping leaves changed pages.)
pub fn in_image(g: &Inner) -> bool {
    g.img != 0 && match &g.kind { Kind::Shm(o) => o.is_local() && !o.has_dirty() && o.size() == g.disk_size, _ => true }
}

/// The data of a live-system file that is not in memory yet.
pub fn image_data(g: &Inner) -> Option<Vec<u8>> {
    if g.img == 0 { return None; }
    let mut d = Vec::new();
    d.try_reserve_exact(g.disk_size as usize).ok()?;
    d.resize(g.disk_size as usize, 0);
    super::image::read(g.img - 1, &mut d).then_some(d)
}

/// Pages of a file in the boot image; `key` is `Inner::img`.
fn image_page(key: u64, idx: u64, buf: &mut [u8]) -> bool {
    let at = key - 1 + idx * 4096;
    let n = (buf.len() as u64).min(super::image::size().saturating_sub(at)) as usize;
    buf[n..].fill(0);
    n > 0 && super::image::read(at, &mut buf[..n])
}

fn load_image(n: &Node) {
    let mut g = n.inner.lock();
    if g.loaded { return; }
    let len = g.disk_size as usize;
    if g.img - 1 + g.disk_size > super::image::size() { g.loaded = true; return; }
    // (a file on its way to the installed root is written whole)
    if g.disk_size >= crate::fs::diskroot::PAGED_MIN && !g.on_disk {
        let o = Arc::new(crate::mm::shm::ShmObj::from_image(image_page, g.img, g.disk_size));
        crate::fs::diskroot::register(&o);
        g.kind = Kind::Shm(o);
        g.loaded = true;
        return;
    }
    let mut d = Vec::new();
    if d.try_reserve_exact(len).is_err() {
        // make room: drop other live files nobody has open
        drop(g);
        crate::fs::diskroot::reclaim();
        g = n.inner.lock();
        if g.loaded { return; }
        if d.try_reserve_exact(len).is_err() {
            crate::klog!("\x1b[31mvfs: out of memory loading a {} KiB file\x1b[0m", len / 1024);
            return; // stays unloaded: reads fail with EIO
        }
    }
    d.resize(len, 0);
    if !super::image::read(g.img - 1, &mut d) { return; }
    if let Kind::File(f) = &mut g.kind { *f = d; }
    g.loaded = true;
}

/// Like `ensure`, for directories only (path walks never read file data).
pub fn ensure_dir(n: &Node) {
    let (need, vol, on_disk) = { let g = n.inner.lock(); (!g.loaded && matches!(g.kind, Kind::Dir(_)), g.vol, g.on_disk) };
    if super::fuse::is(vol) { if need { super::fuse::list(n); } return; }
    if need && vol == crate::drivers::efi::UNREAD { return crate::drivers::efi::fill(n); }
    if need && vol >= super::procfs::FDINFO { return super::procfs::load_dir(n, vol); }
    if need && vol == super::overlay::OVERLAY { return super::overlay::load(n); }
    if need { if vol != 0 && !on_disk { crate::fs::volume::load(n); } else { crate::fs::diskroot::load(n); } }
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
    g.t.m = stamp();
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
    let base = if path.starts_with('/') { "" } else { cwd };
    let mut s = String::with_capacity(base.len() + path.len() + 2);
    for c in base.split('/').chain(path.split('/')) {
        match c {
            "" | "." => {}
            ".." => s.truncate(s.rfind('/').unwrap_or(0)),
            x => { s.push('/'); s.push_str(x); }
        }
    }
    if s.is_empty() { s.push('/'); }
    s
}

/// Symbolic links on one way, those met on the way of a link counted too.
const MAX_LINKS: u32 = 40;

/// May the caller look for names in this directory? None: the kernel itself,
/// which may always.
pub type Search<'a> = Option<&'a dyn Fn(&Node) -> bool>;

/// Where a path led.
pub struct Trail {
    /// None: nothing has the last name
    pub at: Option<Loc>,
    /// The directory in which the last name was looked for, and that name.
    /// None: the path had no names, it is the place it began at.
    pub dir: Option<(Loc, String)>,
    /// Was there a symbolic link that was followed?
    pub links: bool,
}

/// Is there still a name in this rest of a path?
fn more(rest: &str) -> bool { rest.split('/').any(|c| !c.is_empty() && c != ".") }

/// Go along `path` from `at` on. The last name may be missing, or be a link that
/// is not followed. Nothing is written down on the way, which most paths do not
/// need. None: this one does (it goes back up, or through the links of /proc),
/// and fs::mount has to walk it.
pub fn follow(at: Loc, path: &str, follow: bool, search: Search) -> Result<Option<Trail>, i64> {
    let Loc { node: mut cur, mut mnt } = at;
    // what is left to go: of `path`, or of a link's text and what follows it
    let (mut text, mut pos, mut links) = (alloc::borrow::Cow::Borrowed(path), 0, 0);
    let mut proc = mnt.is_proc();
    let mut dir = None;
    // ("link/." is what the link leads to)
    loop {
        while text.as_bytes().get(pos) == Some(&b'/') { pos += 1; }
        if pos == text.len() { break; }
        let c = text[pos..].split('/').next().unwrap_or("");
        pos += c.len();
        if c == "." { continue; }
        if c == ".." { return Ok(None); }
        if search.is_some_and(|f| !f(&cur)) { return Err(if cur.is_dir() { -13 } else { -20 }); }
        let rest = &text[pos..];
        let last = !more(rest);
        let top = proc_space(cur.ino).is_some();
        proc |= top;
        let Some(next) = child(&cur, c) else {
            let e = super::fuse::why(&cur);
            if e != -2 { return Err(e); }
            if !cur.is_dir() { return Err(-20); }
            // (a directory that was removed takes no new entries)
            if !last || cur.inner.lock().nlink == 0 { return Err(-2); }
            dir = Some((Loc { node: cur, mnt }, String::from(c)));
            return Ok(Some(Trail { at: None, dir, links: links > 0 }));
        };
        let to = match &next.inner.lock().kind { Kind::Symlink(t) if follow || !last || rest.contains('.') => Some(t.clone()), _ => None };
        if let Some(mut to) = to {
            // (those in the directory of a task are the thing itself)
            if proc && !top { return Ok(None); }
            links += 1;
            if links > MAX_LINKS || mnt.flags() & mount::NOSYMFOLLOW != 0 { return Err(-40); } // ELOOP
            if to.is_empty() { return Err(-2); }
            if last && search.is_some() && !trusted(&cur, &next) { return Err(-13); }
            if to.starts_with('/') { Loc { node: cur, mnt } = mount::global_root(); proc = false; }
            to.push_str(rest);
            (text, pos) = (alloc::borrow::Cow::Owned(to), 0);
            continue;
        }
        let over = mount::over(&cur, c);
        let was = core::mem::replace(&mut cur, next);
        if last { dir = Some((Loc { node: was, mnt: mnt.clone() }, String::from(c))); }
        if let Some(m) = over { proc = m.is_proc(); mnt = m; }
        if last { break; }
    }
    // a name for something in /proc must go on meaning the same: without links
    if proc && links > 0 { return Ok(None); }
    Ok(Some(Trail { at: Some(Loc { node: cur, mnt }), dir, links: links > 0 }))
}

/// May the caller follow `link` at the end of a path? In a directory where all
/// can make files (/tmp) only its own links and those of the directory's owner:
/// others put them there to have files changed that they cannot change.
pub fn trusted(dir: &Node, link: &Node) -> bool {
    if crate::sysctl::knobs::PROTECTED_SYMLINKS.get() == 0 { return true; }
    let owner = { let g = dir.inner.lock(); if g.mode & 0o1002 != 0o1002 { return true; } g.uid };
    let by = link.inner.lock().uid;
    by == owner || by == crate::proc::with_current(|p| p.uid)
}

/// `path` (absolute) with every symbolic link resolved; as it is if it leads
/// nowhere.
pub fn real(path: &str) -> String {
    let r = mount::global_pos();
    match mount::walk(&r, (*r).clone(), 0, path, true, None) { Ok(mount::Found { pos, missing: None, file: None }) => pos.global_path(), _ => String::from(path) }
}

pub fn split_parent(abs: &str) -> (String, String) {
    match abs.rfind('/') {
        Some(0) => ("/".to_string(), abs[1..].to_string()),
        Some(i) => (abs[..i].to_string(), abs[i + 1..].to_string()),
        None => ("/".to_string(), abs.to_string()),
    }
}

/// Resolve an absolute path for the kernel itself, which may search every
/// directory. Follows symlinks (also the last component when `last` is set).
pub fn lookup(abs: &str, last: bool) -> Result<Arc<Node>, i64> {
    if let Some(t) = follow(mount::global_root(), abs, last, None)? { return t.at.map(|l| l.node).ok_or(-2); }
    let r = mount::global_pos();
    match mount::walk(&r, (*r).clone(), 0, abs, last, None)? { mount::Found { pos, missing: None, file: None } => Ok(pos.last().node.clone()), _ => Err(-2) }
}

/// The task that is looking for a path and holds nothing (`patient`), and the
/// directory it needs from the disk first.
static LOOKING: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
static AWAITED: spin::Mutex<Option<Arc<Node>>> = spin::Mutex::new(None);

/// Look for a path with `look`, which changes nothing. A directory on the way
/// that was not read yet comes from the disk while the other processors use the
/// kernel, and it is looked for again: the caller holds nothing.
pub fn patient<T>(mut look: impl FnMut() -> Result<T, i64>) -> Result<T, i64> {
    use core::sync::atomic::Ordering::Relaxed;
    if !crate::arch::smp::may_leave() { return look(); }
    for _ in 0..64 {
        LOOKING.store(crate::proc::current_pid(), Relaxed);
        let r = look();
        LOOKING.store(0, Relaxed);
        let Some(d) = AWAITED.lock().take() else { return r };
        crate::fs::diskroot::bring(&d);
        ensure_dir(&d);
    }
    look()
}

/// Entry `name` of directory `dir` (/proc/<pid> is made on the spot).
pub fn child(dir: &Arc<Node>, name: &str) -> Option<Arc<Node>> {
    if let Some(space) = proc_space(dir.ino) {
        if let Some(n) = super::procfs::dynamic(name, space) { return Some(n); }
        if space != 0 { return child(&lookup("/proc", true).ok()?, name); }
    }
    if let Some(v6) = super::procfs::conf_dir(dir.ino) { return super::procfs::conf(v6, name); }
    super::overlay::enter(dir);
    if super::fuse::holds(dir) { return super::fuse::child(dir, name); }
    let g = dir.inner.lock();
    if g.loaded { return match &g.kind { Kind::Dir(m) => m.get(name).cloned(), _ => None }; }
    let (far, dirs) = (g.on_disk && g.disk != 0, matches!(g.kind, Kind::Dir(_)));
    drop(g);
    if far && dirs && LOOKING.load(core::sync::atomic::Ordering::Relaxed) == crate::proc::current_pid() && crate::proc::current_pid() != 0 {
        *AWAITED.lock() = Some(dir.clone());
        return None;
    }
    ensure_dir(dir);
    match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None }
}

/// The directory of `abs` and the name in it.
pub fn parent_of(abs: &str) -> Result<(Arc<Node>, String), i64> {
    let (parent, name) = split_parent(abs);
    Ok((lookup(&parent, true)?, name))
}

pub fn create(abs: &str, kind: Kind, mode: u32, uid: u32, gid: u32) -> Result<Arc<Node>, i64> {
    let (dir, name) = parent_of(abs)?;
    create_in(&dir, &name, kind, mode, uid, gid)
}

pub fn create_in(dir: &Arc<Node>, name: &str, kind: Kind, mode: u32, uid: u32, gid: u32) -> Result<Arc<Node>, i64> {
    crate::fs::persist::touch();
    if name.is_empty() { return Err(-17); }
    if name.len() > 255 { return Err(-36); }
    if let Some(r) = crate::cgroup::make(dir, name, &kind, uid, gid) { return r; }
    if let Some(r) = crate::drivers::efi::make(dir, name, &kind) { return r; }
    if let Some(r) = crate::syscall::mq::make(dir, name, &kind, mode, uid, gid) { return r; }
    if super::fuse::holds(dir) { return super::fuse::create(dir, name, kind, mode).inspect(|n| notify::entry(notify::CREATE, dir, name, n, 0)); }
    ensure_dir(dir);
    let kind = match kind {
        Kind::File(d) if dir.ino == SHM_DIR_INO.load(Ordering::Relaxed) => match crate::mm::shm::ShmObj::from_bytes(&d) {
            Some(o) => Kind::Shm(Arc::new(o)),
            None => return Err(-28),
        },
        k => k,
    };
    let dvol = dir.inner.lock().vol;
    if dvol == super::overlay::OVERLAY { return super::overlay::create(dir, name, kind, mode, uid, gid).inspect(|n| notify::entry(notify::CREATE, dir, name, n, 0)); }
    if dvol != 0 {
        if crate::fs::volume::read_only(dvol) { return Err(-30); } // EROFS
        if !crate::fs::volume::allows(dvol, &kind) { return Err(-1); } // EPERM: FAT has no symlinks or device nodes
    }
    let on_disk = dir.inner.lock().on_disk;
    if kind.keeps(dvol) && !crate::fs::room::one_more(dvol, on_disk, matches!(kind, Kind::Dir(_))) { return Err(-28); }
    let (mode, gid) = below(dir, &kind, mode, gid);
    let node = Node::new(kind, mode, uid, gid);
    node.inner.lock().vol = dvol;
    let mut g = dir.inner.lock();
    match &mut g.kind {
        Kind::Dir(m) => {
            if m.contains_key(name) { return Err(-17); }
            m.insert(name.to_string(), node.clone());
        }
        _ => return Err(-20),
    }
    if g.on_disk {
        let mut n = node.inner.lock();
        if n.kind.keeps(g.vol) { n.on_disk = true; }
    }
    let default_acl = g.xattrs.iter().find(|(k, _)| k == "system.posix_acl_default").map(|(_, v)| v.clone());
    dir_changed(&mut g);
    drop(g);
    if let Some(def) = default_acl { inherit_acl(&node, &def); }
    notify::entry(notify::CREATE, dir, name, &node, 0);
    Ok(node)
}

/// A file on the filesystem of `dir` that has no name (O_TMPFILE). `link`: it
/// may get one later.
pub fn nameless(dir: &Arc<Node>, mode: u32, uid: u32, gid: u32, link: bool) -> Result<Arc<Node>, i64> {
    let (vol, on_disk) = { let g = dir.inner.lock(); (g.vol, g.on_disk) };
    if super::fuse::holds(dir) || crate::cgroup::holds(dir) || crate::drivers::efi::holds(dir) || vol == super::overlay::OVERLAY || vol != 0 && !on_disk { return Err(-95); }
    if vol != 0 && crate::fs::volume::read_only(vol) { return Err(-30); }
    let kind = if dir.ino == SHM_DIR_INO.load(Ordering::Relaxed) { Kind::Shm(Arc::new(crate::mm::shm::ShmObj::new(0))) } else { Kind::File(Vec::new()) };
    if kind.keeps(vol) && !crate::fs::room::one_more(vol, on_disk, false) { return Err(-28); }
    let (mode, gid) = below(dir, &kind, mode, gid);
    let node = Node::new(kind, mode, uid, gid);
    {
        let mut g = node.inner.lock();
        g.vol = vol;
        g.on_disk = on_disk && g.kind.keeps(vol);
        g.nlink = 0;
        if link { g.fl |= FL_NAMELESS; }
    }
    let acl = dir.inner.lock().xattrs.iter().find(|(k, _)| k == "system.posix_acl_default").map(|(_, v)| v.clone());
    if let Some(def) = acl { inherit_acl(&node, &def); }
    Ok(node)
}

/// In a directory with the set-group-id bit everything belongs to its group, and
/// directories have the bit too.
fn below(dir: &Node, kind: &Kind, mode: u32, gid: u32) -> (u32, u32) {
    let (dm, dg) = { let g = dir.inner.lock(); (g.mode, g.gid) };
    if dm & 0o2000 == 0 { return (mode, gid); }
    if matches!(kind, Kind::Dir(_)) { return (mode | 0o2000, dg); }
    // (nobody makes a program with the rights of a group that is not their own)
    let foreign = mode & 0o2010 == 0o2010 && crate::proc::current_pid() != 0 && !crate::proc::with_current(|p| p.in_group(dg) || p.capable(crate::proc::cred::CAP_FSETID));
    (if foreign { mode & !0o2000 } else { mode }, dg)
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
    let need = { let g = n.inner.lock(); g.xa_disk && g.on_disk };
    if need { crate::fs::diskroot::load_xattrs(n); }
}

/// The contents or the owner of a file change: what it could do with the
/// rights of its owner, or by its capabilities, is no longer what it was.
pub fn written(n: &Node) {
    let (uid, gid, ids, attrs) = { let g = n.inner.lock(); (g.uid, g.gid, g.mode & 0o6000 != 0 && matches!(g.kind, Kind::File(_) | Kind::Shm(_)), g.xa_disk || !g.xattrs.is_empty()) };
    if ids && crate::proc::current_pid() != 0 && !crate::proc::with_current(|p| p.inode_capable(uid, gid, crate::proc::cred::CAP_FSETID)) {
        let mut g = n.inner.lock();
        // (set-group-id without group execute is something else)
        g.mode &= if g.mode & 0o010 != 0 { !0o6000 } else { !0o4000 };
        g.mark_meta();
    }
    if attrs {
        ensure_xattrs(n);
        let mut g = n.inner.lock();
        if let Some(i) = g.xattrs.iter().position(|x| x.0 == "security.capability") { g.xattrs.remove(i); g.xa_dirty = true; g.mark_meta(); }
    }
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
    let (dir, name) = parent_of(abs)?;
    link_in(&dir, &name, node)
}

fn linked(dir: &Arc<Node>, name: &str, node: &Arc<Node>) {
    notify::itself(notify::ATTRIB, node);
    notify::entry(notify::CREATE, dir, name, node, 0);
}

pub fn link_in(dir: &Arc<Node>, name: &str, node: Arc<Node>) -> Result<(), i64> {
    crate::fs::persist::touch();
    if name.is_empty() { return Err(-17); }
    if name.len() > 255 { return Err(-36); }
    if super::fuse::holds(dir) { return super::fuse::link(dir, name, &node).inspect(|_| linked(dir, name, &node)); }
    ensure_dir(dir);
    if dir.inner.lock().vol == super::overlay::OVERLAY { return super::overlay::link(dir, name, node.clone()).inspect(|_| linked(dir, name, &node)); }
    let mut g = dir.inner.lock();
    if g.on_disk != node.inner.lock().on_disk || g.vol != node.inner.lock().vol { return Err(-18); } // EXDEV
    if g.vol != 0 && !g.on_disk { return Err(-1); } // FAT has no hard links
    match &mut g.kind {
        Kind::Dir(m) => {
            if m.contains_key(name) { return Err(-17); }
            { let mut n = node.inner.lock(); n.nlink += 1; n.fl &= !FL_NAMELESS; n.mark_meta(); }
            m.insert(name.to_string(), node.clone());
        }
        _ => return Err(-20),
    }
    dir_changed(&mut g);
    drop(g);
    linked(dir, name, &node);
    Ok(())
}

pub fn unlink(abs: &str, want_dir: bool) -> Result<(), i64> {
    let (dir, name) = parent_of(abs)?;
    unlink_in(&dir, &name, want_dir)
}

/// What a directory has under a name (that it knows of).
fn kid(dir: &Arc<Node>, name: &str) -> Option<Arc<Node>> { match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None } }
fn gone_from(dir: &Arc<Node>, name: &str, node: Option<&Arc<Node>>) {
    let Some(n) = node else { return };
    if !n.is_dir() { notify::itself(notify::ATTRIB, n); }
    notify::ended(n);
    notify::entry(notify::DELETE, dir, name, n, 0);
}

pub fn unlink_in(dir: &Arc<Node>, name: &str, want_dir: bool) -> Result<(), i64> { unlink_as(dir, name, want_dir, true) }
/// (`told`: those who watch hear of it)
fn unlink_as(dir: &Arc<Node>, name: &str, want_dir: bool, told: bool) -> Result<(), i64> {
    crate::fs::persist::touch();
    if name.is_empty() { return Err(-16); } // EBUSY (root)
    if let Some(r) = crate::cgroup::remove(dir, name, want_dir) { return r; }
    if let Some(r) = crate::drivers::efi::remove(dir, name, want_dir) { return r; }
    if super::fuse::holds(dir) { let n = kid(dir, name); return super::fuse::unlink(dir, name, want_dir).inspect(|_| gone_from(dir, name, n.as_ref())); }
    ensure_dir(dir);
    if dir.inner.lock().vol == super::overlay::OVERLAY { let n = kid(dir, name); return super::overlay::unlink(dir, name, want_dir).inspect(|_| gone_from(dir, name, n.as_ref())); }
    { let v = dir.inner.lock().vol; if v != 0 && crate::fs::volume::read_only(v) { return Err(-30); } }
    let node = match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned().ok_or(-2i64)?, _ => return Err(-20) };
    if crate::mm::swap::is_area(&node) { return Err(-1); }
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
    m.remove(name);
    dir_changed(&mut g);
    drop(g);
    let gone = {
        let mut ni = node.inner.lock();
        ni.nlink = if want_dir { 0 } else { ni.nlink.saturating_sub(1) };
        ni.mark_meta();
        ni.nlink == 0
    };
    if gone { crate::fs::diskroot::orphan(&node); } else if !want_dir { crate::fs::diskroot::one_less(&node); }
    super::mount::deleted(dir, name, &node, gone);
    if told { gone_from(dir, name, Some(&node)); }
    Ok(())
}

pub fn rename_in(fdir: &Arc<Node>, fname: &str, tdir: &Arc<Node>, tname: &str) -> Result<(), i64> {
    crate::fs::persist::touch();
    if fname.is_empty() || tname.is_empty() { return Err(-16); }
    if crate::cgroup::holds(fdir) || crate::cgroup::holds(tdir) || crate::drivers::efi::holds(fdir) || crate::drivers::efi::holds(tdir) { return Err(-1); }
    if tname.len() > 255 { return Err(-36); }
    if !tdir.is_dir() { return Err(-20); }
    if super::fuse::holds(fdir) || super::fuse::holds(tdir) {
        let was = (kid(fdir, fname), kid(tdir, tname));
        return super::fuse::rename(fdir, fname, tdir, tname).inspect(|_| if let Some(n) = &was.0 { notify::moved((fdir, fname), (tdir, tname), n, was.1.as_ref()); });
    }
    ensure_dir(fdir);
    ensure_dir(tdir);
    if fdir.inner.lock().vol == super::overlay::OVERLAY || tdir.inner.lock().vol == super::overlay::OVERLAY {
        let was = (kid(fdir, fname), kid(tdir, tname));
        return super::overlay::rename(fdir, fname, tdir, tname).inspect(|_| if let Some(n) = &was.0 { notify::moved((fdir, fname), (tdir, tname), n, was.1.as_ref()); });
    }
    let get = |d: &Arc<Node>, n: &str| match &d.inner.lock().kind { Kind::Dir(m) => m.get(n).cloned(), _ => None };
    let node = get(fdir, fname).ok_or(-2i64)?;
    // a directory cannot move into itself (looked up by the nodes: a path
    // can go through symlinks, or be older than another rename)
    if !Arc::ptr_eq(fdir, tdir) && node.is_dir() && super::mount::find_below(&node, tdir).is_some() { return Err(-22); }
    let (fvol, tvol) = (node.inner.lock().vol, tdir.inner.lock().vol);
    if fvol != tvol { return Err(-18); } // EXDEV: mv copies across volumes
    if tvol != 0 && crate::fs::volume::read_only(tvol) { return Err(-30); }
    let (from_disk, to_disk) = (node.inner.lock().on_disk, tdir.inner.lock().on_disk);
    // (a file whose pages are shared, as after it was mapped or run, is one too:
    // left out, it is in the directory until the next start and then gone)
    let crossing = from_disk != to_disk && { let g = node.inner.lock(); matches!(g.kind, Kind::Shm(_)) || g.kind.keeps(tvol) };
    if crossing && from_disk && !crate::fs::diskroot::can_leave(&node) { return Err(-18); }
    let mut gone = None;
    if let Some(existing) = get(tdir, tname) {
        if Arc::ptr_eq(&existing, &node) { return Ok(()); }
        // a directory replaces only an empty directory
        match (node.is_dir(), existing.is_dir()) { (false, true) => return Err(-21), (true, false) => return Err(-20), _ => {} }
        unlink_as(tdir, tname, existing.is_dir(), false)?;
        gone = Some(existing);
    }
    { let mut g = fdir.inner.lock(); if let Kind::Dir(m) = &mut g.kind { m.remove(fname); } dir_changed(&mut g); }
    { let mut g = tdir.inner.lock(); if let Kind::Dir(m) = &mut g.kind { m.insert(tname.to_string(), node.clone()); } dir_changed(&mut g); }
    // a moved directory's ".." changes
    node.inner.lock().mark_meta();
    if crossing { crate::fs::diskroot::convert(&node, to_disk); }
    notify::moved((fdir, fname), (tdir, tname), &node, gone.as_ref());
    Ok(())
}

/// RENAME_EXCHANGE: two names change places, with no moment without either.
pub fn exchange_in(fdir: &Arc<Node>, fname: &str, tdir: &Arc<Node>, tname: &str) -> Result<(), i64> {
    crate::fs::persist::touch();
    if super::fuse::holds(fdir) || super::fuse::holds(tdir) { return Err(-22); }
    ensure_dir(fdir);
    ensure_dir(tdir);
    let get = |d: &Arc<Node>, n: &str| match &d.inner.lock().kind { Kind::Dir(m) => m.get(n).cloned(), _ => None };
    let (a, b) = (get(fdir, fname).ok_or(-2i64)?, get(tdir, tname).ok_or(-2i64)?);
    if Arc::ptr_eq(&a, &b) { return Ok(()); }
    if !Arc::ptr_eq(fdir, tdir) && (a.is_dir() && super::mount::find_below(&a, tdir).is_some() || b.is_dir() && super::mount::find_below(&b, fdir).is_some()) { return Err(-22); }
    let of = |n: &Arc<Node>| { let g = n.inner.lock(); (g.vol, g.on_disk) };
    // mounted volumes (FAT...) write a rename out in their own way
    if of(&a).0 != of(&b).0 || of(fdir) != of(tdir) { return Err(-18); }
    if of(fdir).0 != 0 && !of(fdir).1 { return Err(-22); }
    for (d, name, n) in [(fdir, fname, &b), (tdir, tname, &a)] { let mut g = d.inner.lock(); if let Kind::Dir(m) = &mut g.kind { m.insert(name.to_string(), n.clone()); } dir_changed(&mut g); }
    a.inner.lock().mark_meta(); b.inner.lock().mark_meta();
    notify::moved((fdir, fname), (tdir, tname), &a, None);
    notify::moved((tdir, tname), (fdir, fname), &b, None);
    Ok(())
}

/// Search permission on a directory, for each step of each path: most are open
/// to all, which is told by the mode alone.
pub fn search(dir: &Node, uid: u32, gid: u32) -> bool {
    { let g = dir.inner.lock(); if g.mode & 0o111 == 0o111 && !super::fuse::is(g.vol) && !g.xa_disk && g.xattrs.is_empty() && matches!(g.kind, Kind::Dir(_)) { return true; } }
    access(dir, uid, gid, 1)
}

/// Unix permission check. `want`: 4 read, 2 write, 1 exec.
pub fn access(node: &Node, uid: u32, gid: u32, want: u32) -> bool {
    if super::fuse::holds(node) { if let Some(ok) = super::fuse::may(node, uid, want) { return ok; } }
    if access_as(node, uid, gid, want, false) { return true; }
    // only what the mode denies needs a capability
    let (ouid, ogid, attr) = { let g = node.inner.lock(); (g.uid, g.gid, match g.kind { Kind::Dev(Device::Attr(i)) => Some(i), _ => None }) };
    if want & 1 == 0 && attr.is_some_and(crate::sysctl::of_network) && crate::syscall::net_admin() { return true; }
    if want & 1 == 0 && attr.is_some_and(crate::sysctl::of_names) && crate::syscall::process::may_name() { return true; }
    if want & 1 == 0 && attr == Some(crate::sysctl::MAX_USERNS_ID) && crate::proc::cred::may_limit() { return true; }
    // (the kernel's own work at boot has no task)
    let over = if crate::proc::current_pid() == 0 { uid == 0 } else {
        // (to read everything and search every directory there is another one)
        let looks = want & 2 == 0 && (want & 1 == 0 || node.is_dir());
        crate::proc::with_current(|p| p.inode_capable(ouid, ogid, crate::proc::cred::CAP_DAC_OVERRIDE) || looks && p.inode_capable(ouid, ogid, crate::proc::cred::CAP_DAC_READ_SEARCH))
    };
    over && access_as(node, uid, gid, want, true)
}

/// The same with `over`, CAP_DAC_OVERRIDE for this node, given.
pub fn access_as(node: &Node, uid: u32, gid: u32, want: u32, over: bool) -> bool {
    if over {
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

// ------------------------------------------------------------ walks of whole trees

// They keep a list of what is left to do instead of recursing: a user can
// nest directories deeper than the kernel stack is.

/// The entries of directory `dir` as its filesystem has them: the nodes that
/// mounts on them cover, not what is mounted. A tree walked with this has no
/// loops, and what is written back or installed is what belongs there.
pub fn entries(dir: &Arc<Node>) -> Vec<(String, Arc<Node>)> {
    // (of several mounts on one name the first covers the real entry)
    let covered: Vec<(String, Arc<Node>)> = MOUNTS.lock().iter().rev().filter(|m| Arc::ptr_eq(&m.dir, dir)).map(|m| (m.name.clone(), m.original.clone())).collect();
    let mut v: Vec<(String, Arc<Node>)> = match &dir.inner.lock().kind { Kind::Dir(m) => m.iter().map(|(k, n)| (k.clone(), n.clone())).collect(), _ => return Vec::new() };
    for (name, node) in covered { if let Some(e) = v.iter_mut().find(|e| e.0 == name) { e.1 = node; } }
    v
}

/// For walks of what the tree shows, mounts included: a bind mount can show a
/// directory inside itself. Every way back leads through the root of a mount,
/// so only those have to be remembered.
pub struct Once(BTreeMap<u64, bool>);
impl Once {
    pub fn new() -> Once { Once(MOUNTS.lock().iter().map(|m| (m.mnt.node.ino, false)).collect()) }
    /// Is this directory reached for the first time?
    pub fn first(&mut self, d: &Node) -> bool { self.0.get_mut(&d.ino).map_or(true, |seen| !core::mem::replace(seen, true)) }
}

/// Files, directories and the like in the tree, and the bytes of the files
/// in memory.
pub fn count_nodes(root: &Arc<Node>) -> (usize, u64) {
    let (mut n, mut bytes) = (0, 0);
    let mut once = Once::new();
    let mut todo = alloc::vec![root.clone()];
    while let Some(d) = todo.pop() {
        if !once.first(&d) { continue; }
        n += 1;
        let g = d.inner.lock();
        let Kind::Dir(m) = &g.kind else { continue };
        for c in m.values() {
            if Arc::ptr_eq(c, &d) { continue; }
            match &c.inner.lock().kind {
                Kind::Dir(_) => todo.push(c.clone()), // counted when it is its turn
                Kind::File(f) => { n += 1; bytes += f.len() as u64; }
                _ => n += 1,
            }
        }
    }
    (n, bytes)
}

/// The /dev the kernel fills: programs may see another.
pub static DEVICES: Mutex<Option<Arc<Node>>> = Mutex::new(None);

impl Kind {
    /// Does a node of this kind stay on disk `vol`?
    pub fn keeps(&self, vol: u16) -> bool {
        match self {
            Kind::File(_) | Kind::Dir(_) | Kind::Symlink(_) => true,
            Kind::Fifo(_) | Kind::Socket(_) | Kind::Dev(_) => crate::fs::diskroot::special(vol),
            _ => false,
        }
    }
}

impl Device {
    pub fn is_blk(&self) -> bool { matches!(self, Device::Blk(_) | Device::Num(_, true)) }
    /// major << 20 | minor
    pub fn number(&self) -> u32 {
        let r = crate::syscall::fs::rdev_of(*self);
        ((r >> 8 & 0xFFF) as u32) << 20 | (r & 0xFF | r >> 12 & 0xFFF00) as u32
    }
    /// The device with this number: what a node in /dev has it for, if one has.
    pub fn numbered(n: u32, blk: bool) -> Device {
        fn find(node: &Arc<Node>, n: u32, blk: bool, deep: u8) -> Option<Device> {
            let kids: Vec<Arc<Node>> = match &node.inner.patient()?.kind {
                Kind::Dev(d) => return (!matches!(d, Device::Num(..)) && d.is_blk() == blk && d.number() == n).then_some(*d),
                Kind::Dir(m) if deep < 4 => m.values().cloned().collect(),
                _ => return None,
            };
            kids.iter().find_map(|k| find(k, n, blk, deep + 1))
        }
        DEVICES.lock().as_ref().and_then(|d| find(d, n, blk, 0)).unwrap_or(Device::Num(n, blk))
    }
    pub fn is_tty(&self) -> bool { matches!(self, Device::Console | Device::Vt(_) | Device::PtyM(_) | Device::Pts(_)) }
    /// The virtual terminal behind a console device (/dev/console is tty1).
    pub fn vt(&self) -> Option<usize> {
        match self { Device::Console => Some(0), Device::Vt(n) => Some(*n as usize), _ => None }
    }
}
