//! File and filesystem system calls.
use crate::landlock;
use super::*;
use crate::fs::file::{self, EventFd, FileKind, O_ACCMODE, O_APPEND, O_CLOEXEC, O_CREAT, O_DIRECTORY, O_EXCL, O_NOFOLLOW,
    O_NONBLOCK, O_PATH, O_RDONLY, O_TRUNC, O_WRONLY, POLLERR, POLLHUP, POLLIN, POLLNVAL, POLLOUT, POLLPRI};
use super::path::{at_fd, fd_check_rw, set_cwd};
use super::process::wait_mask;
use crate::fs::{fuse, mount, notify};
use crate::tty;
use core::sync::atomic::Ordering::Relaxed;
use crate::fs::vfs::{Device, Kind, Node};
use crate::proc::cred::{self, real_id, CAP_CHOWN, CAP_DAC_OVERRIDE, CAP_FOWNER, CAP_FSETID};
use crate::proc::Block;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec;

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i64 {
    match n {
        0 => sys_read(tf, a, b, c),
        1 => sys_write(tf, a, b, c),
        188..=190 => sys_setxattr(n - 188, a, b, c, d, e),
        191..=193 => sys_getxattr(n - 191, a, b, c, d),
        194..=196 => sys_listxattr(n - 194, a, b, c),
        197..=199 => sys_removexattr(n - 197, a, b),
        2 => sys_openat(tf, AT_FDCWD, a, b as u32, c as u32),
        3 => close_fd(a),
        4 => sys_fstatat(AT_FDCWD, a, b, 0),
        5 => sys_fstat(a, b),
        6 => sys_fstatat(AT_FDCWD, a, b, AT_SYMLINK_NOFOLLOW),
        7 => sys_poll(tf, a, b, ms_ns(c as i32 as i64)),
        8 => sys_lseek(a, b as i64, c as u32),
        16 => sys_ioctl(tf, a, b as u32, c),
        17 => sys_pread(tf, a, b, c, d as i64, false),
        206 => super::aio::setup(a, b),
        207 => super::aio::destroy(a),
        208 => super::aio::getevents(tf, a, b as i64, c as i64, d, e),
        209 => super::aio::submit(tf, a, b as i64, c),
        210 => super::aio::cancel(a, b, c),
        333 => {
            let [mask, size]: [u64; 2] = if f == 0 { [0; 2] } else { match get(f) { Ok(x) => x, Err(e) => return e } };
            if let Err(e) = wait_mask(mask, size) { return e; }
            super::aio::getevents(tf, a, b as i64, c as i64, d, e)
        }
        18 => sys_pread(tf, a, b, c, d as i64, true),
        19 => sys_readv(tf, a, b, c, -1),
        20 => sys_writev(tf, a, b, c, -1),
        21 => sys_faccessat(AT_FDCWD, a, b as u32, 0),
        22 => sys_pipe(a, 0),
        23 => sys_select(tf, a as i32, b, c, d, e, false),
        32 => match get_fd_path(a) { Ok(f) => alloc_fd(f, false), Err(e) => e },
        33 => sys_dup3(a, b, 0, true),
        40 => sys_sendfile(tf, a, b, c, d),
        72 => sys_fcntl(tf, a, b as u32, c),
        73 => super::lock::sys_flock(tf, a, b as u32),
        // sync, syncfs, fsync, fdatasync: commit the changes to the root journal
        162 | 306 => sys_sync(tf),
        74 | 75 => match get_fd(a) { Ok(f) => sys_fsync(tf, &f, n == 75), Err(e) => e },
        187 | 221 | 277 => sys_advise(n, a, b as i64, c as i64, d),
        76 => sys_truncate(tf, a, b as i64),
        77 => sys_ftruncate(a, b as i64),
        78 => sys_getdents(a, b, c, false),
        79 => sys_getcwd(a, b),
        80 => sys_chdir(a),
        81 => sys_fchdir(a),
        82 => sys_renameat(AT_FDCWD, a, AT_FDCWD, b, 0),
        83 => sys_mkdirat(AT_FDCWD, a, b as u32),
        84 => sys_unlinkat(AT_FDCWD, a, AT_REMOVEDIR),
        85 => sys_openat(tf, AT_FDCWD, a, (O_CREAT | O_WRONLY | O_TRUNC) as u32, b as u32),
        86 => sys_linkat(AT_FDCWD, a, AT_FDCWD, b, 0),
        87 => sys_unlinkat(AT_FDCWD, a, 0),
        88 => sys_symlinkat(a, AT_FDCWD, b),
        89 => sys_readlinkat(AT_FDCWD, a, b, c),
        90 => sys_fchmodat(AT_FDCWD, a, b as u32),
        91 => sys_fchmod(a, b as u32),
        92 => sys_fchownat(AT_FDCWD, a, b as u32, c as u32, 0),
        93 => sys_fchown(a, b as u32, c as u32),
        94 => sys_fchownat(AT_FDCWD, a, b as u32, c as u32, AT_SYMLINK_NOFOLLOW),
        95 => { let o = umask(); proc::with_fs(|p| p.umask = a as u32 & 0o777); o as i64 }
        132 => sys_utime(AT_FDCWD, a, b, 1),
        133 => sys_mknodat(AT_FDCWD, a, b as u32, c),
        137 => sys_statfs(Some(a), None, b),
        138 => sys_statfs(None, Some(a), b),
        161 => super::mount::sys_chroot(a),
        165 => super::mount::sys_mount(a, b, c, d, e),
        166 => super::mount::sys_umount(a, b),
        428 => super::mount::sys_open_tree(a as i64, b, c as u32 as u64),
        429 => super::mount::sys_move_mount(a as i64, b, c as i64, d, e as u32 as u64),
        430 => super::mount::sys_fsopen(a, b as u32 as u64),
        431 => super::mount::sys_fsconfig(a, b as u32 as u64, c, d, e as i32 as i64),
        432 => super::mount::sys_fsmount(a, b as u32 as u64, c as u32 as u64),
        433 => super::mount::sys_fspick(a as i64, b, c as u32 as u64),
        442 => super::mount::sys_mount_setattr(a as i64, b, c as u32 as u64, d, e),
        167 | 168 => {
            let at = match upath_at(AT_FDCWD, a, true) { Ok(x) => x, Err(e) => return e };
            let node = match at.node() { Ok(n) => n, Err(e) => return e };
            if n == 167 { crate::mm::swap::on(&node, &at.path, b as u32) } else { crate::mm::swap::off(&node) }
        }
        213 => if a as i32 <= 0 { EINVAL } else { sys_epoll_create(0) },
        217 => sys_getdents(a, b, c, true),
        232 => sys_epoll_wait(tf, a, b, c as i32, ms_ns(d as i32 as i64)),
        233 => sys_epoll_ctl(a, b as u32, c, d),
        235 => sys_utime(AT_FDCWD, a, b, 2),
        257 => sys_openat(tf, a as i64, b, c as u32, d as u32),
        258 => sys_mkdirat(a as i64, b, c as u32),
        259 => sys_mknodat(a as i64, b, c as u32, d),
        260 => sys_fchownat(a as i64, b, c as u32, d as u32, e),
        262 => sys_fstatat(a as i64, b, c, d),
        263 => sys_unlinkat(a as i64, b, c),
        264 => sys_renameat(a as i64, b, c as i64, d, 0),
        265 => sys_linkat(a as i64, b, c as i64, d, e),
        266 => sys_symlinkat(a, b as i64, c),
        267 => sys_readlinkat(a as i64, b, c, d),
        268 => sys_fchmodat(a as i64, b, c as u32),
        269 => sys_faccessat(a as i64, b, c as u32, 0),
        439 => sys_faccessat(a as i64, b, c as u32, d),
        270 => { // the mask and its size are in memory: there are only six arguments
            let [mask, size]: [u64; 2] = if f == 0 { [0; 2] } else { match get(f) { Ok(x) => x, Err(e) => return e } };
            if let Err(e) = wait_mask(mask, size) { return e; }
            sys_select(tf, a as i32, b, c, d, e, true)
        }
        271 => match timespec_ns(c).and_then(|ns| wait_mask(d, e).map(|_| ns)) { Ok(ns) => sys_poll(tf, a, b, ns), Err(e) => e },
        280 => sys_utimensat(a as i64, b, c, d),
        281 => match wait_mask(e, f) { Ok(()) => sys_epoll_wait(tf, a, b, c as i32, ms_ns(d as i32 as i64)), Err(e) => e },
        441 => match timespec_ns(d).and_then(|ns| wait_mask(e, f).map(|_| ns)) { Ok(ns) => sys_epoll_wait(tf, a, b, c as i32, ns), Err(e) => e }, // epoll_pwait2
        284 => sys_eventfd(a, 0),
        285 => sys_fallocate(a, b as u32, c as i64, d as i64),
        290 => sys_eventfd(a, b as u32),
        291 => sys_epoll_create(a as u32),
        292 => sys_dup3(a, b, c as u32, false),
        293 => sys_pipe(a, b as u32),
        // preadv, pwritev and their v2 forms (-1: the file's own position)
        295 => sys_prwv(tf, a, b, c, d as i64, false),
        296 => sys_prwv(tf, a, b, c, d as i64, true),
        327 | 328 => sys_prwv2(tf, n == 328, a, b, c, d as i64, f as u32),
        316 => sys_renameat(a as i64, b, c as i64, d, e as u32),
        332 => sys_statx(a as i64, b, c as u32, d as u32, e),
        326 => sys_copy_file_range(a, b, c, d, e, f),
        _ => ENOSYS,
    }
}

// ------------------------------------------------------------ stat

#[cfg(target_arch = "x86_64")]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stat {
    dev: u64, ino: u64, nlink: u64, mode: u32, uid: u32, gid: u32, _pad0: u32, rdev: u64, size: i64, blksize: i64, blocks: i64,
    atime: i64, atime_ns: i64, mtime: i64, mtime_ns: i64, ctime: i64, ctime_ns: i64, _unused: [i64; 3],
}
/// (the "generic" one of newer architectures)
#[cfg(not(target_arch = "x86_64"))]
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stat {
    dev: u64, ino: u64, mode: u32, nlink: u32, uid: u32, gid: u32, rdev: u64, _pad0: u64, size: i64, blksize: i32, _pad1: i32, blocks: i64,
    atime: i64, atime_ns: i64, mtime: i64, mtime_ns: i64, ctime: i64, ctime_ns: i64, _unused: [u32; 2],
}

impl Stat {
    pub fn owner(&mut self) -> (&mut u32, &mut u32) { (&mut self.uid, &mut self.gid) }
    pub fn id(&self) -> (u64, u64) { (self.dev, self.ino) }
    fn times(mut self, t: &vfs::Times) -> Stat {
        let two = |t: i64| (t.div_euclid(1_000_000_000), t.rem_euclid(1_000_000_000));
        ((self.atime, self.atime_ns), (self.mtime, self.mtime_ns), (self.ctime, self.ctime_ns)) = (two(t.a), two(t.m), two(t.c));
        self
    }
}

/// The same with the node locked as `g`, on mount `m`, and nothing else done for
/// it. None: that is not enough (swift::path has seen to it that the file is no
/// special one).
pub fn stat_now(n: &Node, g: &vfs::Inner, m: &mount::Mnt) -> Option<Stat> {
    if g.mode == 0 { return None; }
    let (tb, size, blocks, rdev) = match &g.kind {
        Kind::File(d) => { let s = if g.loaded { d.len() as u64 } else { g.disk_size }; (vfs::S_IFREG, s, if g.on_disk { s.div_ceil(4096) * 8 } else { s.div_ceil(512) }, 0) }
        Kind::Shm(o) => { let (s, r) = o.facts_now()?; (vfs::S_IFREG, s, r, 0) }
        Kind::Dir(d) => (vfs::S_IFDIR, d.len() as u64, (d.len() as u64).div_ceil(512), 0),
        Kind::Symlink(t) => (vfs::S_IFLNK, t.len() as u64, (t.len() as u64).div_ceil(512), 0),
        Kind::Dev(d @ (Device::Null | Device::Zero | Device::Full | Device::Random | Device::Urandom | Device::Tty)) => (vfs::S_IFCHR, 0, 0, rdev_of(*d)),
        _ => return None,
    };
    let nlink = match &g.kind {
        Kind::Dir(_) if g.nlink == 0 => 0,
        Kind::Dir(_) if !g.loaded => return None,
        Kind::Dir(d) if d.len() > 4096 => 1,
        Kind::Dir(d) => { let mut k = 2; for c in d.values() { if core::ptr::eq(Arc::as_ptr(c), n) || matches!(crate::swift::hold(&c.inner)?.kind, Kind::Dir(_)) { k += 1; } } k }
        _ => g.nlink as u64,
    };
    let dev = if g.on_disk { crate::fs::diskroot::number_now(g.vol)? } else { m.dev_now()? };
    Some(Stat {
        dev, ino: n.number(g), nlink: nlink as _, mode: tb | g.mode, uid: g.uid, gid: g.gid, rdev, size: size as i64,
        blksize: if g.vol != 0 { crate::fs::volume::block_size(g.vol) as _ } else { 4096 }, blocks: blocks as i64, ..Default::default()
    }.times(&g.t))
}

/// The number of the filesystem a file is on.
pub fn dev_of(n: &Node) -> u64 { stat_node(n).dev }

pub fn rdev_of(d: Device) -> u64 {
    let (maj, min) = match d {
        Device::Null => (1, 3), Device::Zero => (1, 5), Device::Full => (1, 7), Device::Random => (1, 8), Device::Urandom => (1, 9), Device::Kmsg => (1, 11),
        Device::Tty => (5, 0), Device::Num(n, _) => ((n >> 20) as u64, (n & 0xF_FFFF) as u64),
        Device::Console => (5, 1), Device::Vt(n) => (4, n as u64 + 1), Device::Fb => (29, 0), Device::Kbd => (10, 150), Device::Tun => (10, 200), Device::Fuse => (10, 229), Device::Uhid => (10, 239), Device::Uinput => (10, 223), Device::Udmabuf => (10, 125), Device::Latency => (10, 259), Device::Rtc => (249, 0), Device::Hidraw(n) => (crate::drivers::hidraw::MAJOR as u64, n as u64), Device::TtyUsb(acm, n) => (if acm { 166 } else { 188 }, n as u64), Device::Rfkill => (10, 242), Device::DmControl => (10, 236), Device::LoopControl => (10, 237),
        Device::Blk(b) => return crate::drivers::block::rdev(b as usize),
        Device::BootFile(_) | Device::Attr(_) | Device::Efi(_) => return 0,
        Device::Snd(d) => (116, crate::drivers::sound::minor(d) as u64),
        Device::Usb(u, _) => (189, ((u >> 8) as u64).saturating_sub(1) * 128 + (u & 0xFF) as u64),
        Device::Video(n) => (81, n as u64),
        Device::Input(i) => (13, 64 + i as u64),
        Device::Ptmx => (5, 2),
        Device::Dri => (226, 0),
        Device::Card(n) => (226, n as u64),
        Device::Nvidia(n) => (195, n as u64),
        Device::GfxTest => (10, 240),
        Device::PtyM(i) => (128 + (i as u64 >> 8), i as u64 & 0xff),
        Device::Pts(i) => (136 + (i as u64 >> 8), i as u64 & 0xff),
    };
    (min & 0xff) | maj << 8 | (min & 0xfff00) << 12
}

/// Device, number and, of a device, which one it is.
pub fn numbers(n: &Node) -> (u64, u64, u64) { let s = stat_node(n); (s.dev, s.ino, s.rdev) }
pub fn stat_node(n: &Node) -> Stat {
    if fuse::holds(n) { fuse::fresh(n); }
    let tb = if crate::fs::overlay::whiteout_here(n) { vfs::S_IFCHR } else { n.type_bits() };
    let size = n.size();
    let (uid, gid) = { let g = n.inner.lock(); (g.uid, g.gid) };
    let (uid, gid) = cred::view_ids(uid, gid);
    if tb == vfs::S_IFDIR && n.inner.lock().vol == crate::fs::procfs::TASKS { vfs::ensure_dir(n); }
    // the children are looked at without the lock: one of them may be this
    // very directory (bind mounts)
    let kids: Option<Vec<Arc<Node>>> = match &n.inner.lock().kind { Kind::Dir(m) if m.len() <= 4096 => Some(m.values().cloned().collect()), _ => None };
    let subdirs = kids.map(|k| k.iter().filter(|c| c.type_bits() == vfs::S_IFDIR).count() as u64);
    let g = n.inner.lock();
    if let Kind::Ns(d) = &g.kind { 
        // (a message queue: what stat(2) says of it is its own)
        let mine = Stat { ino: n.ino, dev: 26, nlink: 1, mode: vfs::S_IFREG | g.mode, uid: g.uid, gid: g.gid, size: 80, blksize: 4096, ..Default::default() }.times(&g.t);
        let d = d.clone();
        drop(g);
        return stat_ns(&*d).unwrap_or(mine);
    }
    // a directory: its name, its "." and the ".." of each directory in it
    // (Chromium counts threads by the links of /proc/self/task). Of a very
    // large one this is not counted: 1, "unknown", as btrfs says of all
    let nlink = match &g.kind {
        Kind::Dir(_) if g.nlink == 0 => 0,
        Kind::Dir(_) if g.loaded => subdirs.map_or(1, |n| 2 + n),
        _ => g.nlink as u64,
    };
    let rdev = if let Kind::Dev(d) = g.kind { rdev_of(d) } else { 0 };
    let dev = if matches!(g.kind, Kind::Proc(_)) { 3 } else if fuse::is(g.vol) { let m = (g.vol & 0xfff) as u64 + 64; m & 0xff | (m & 0xfff00) << 12 } else if g.on_disk { crate::fs::diskroot::number_of(g.vol).unwrap_or(1) } else { 1 };
    Stat {
        dev, ino: n.number(&g), nlink: nlink as _, mode: tb | g.mode, uid, gid, rdev, size: size as i64, blksize: if g.vol != 0 { crate::fs::volume::block_size(g.vol) as _ } else { 4096 },
        // (of a file in memory: the pages there are)
        blocks: match &g.kind { Kind::Shm(o) => o.room() as i64, Kind::File(_) if g.on_disk => size.div_ceil(4096) as i64 * 8, _ => ((size + 511) / 512) as i64 }, ..Default::default()
    }.times(&g.t)
}

/// Has a file the attributes of chattr? Those of ext4 and of memory do.
fn keeps_attrs(n: &Node) -> bool {
    let g = n.inner.lock();
    matches!(g.kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_)) && !fuse::is(g.vol) && (g.vol == 0 || crate::fs::diskroot::has_flags(g.vol))
}

/// FS_IOC_GETFLAGS and FS_IOC_FSGETXATTR, and to set them.
fn attributes(f: &FileRef, req: u32, arg: u64) -> i64 {
    // (the second form has other numbers for the same)
    const X: [(u32, u32); 5] = [(8, 0x10), (0x10, 0x20), (0x20, 8), (0x40, 0x80), (0x80, 0x40)];
    let Some(n) = file::node_of(f).filter(|n| keeps_attrs(n)) else { return ENOTTY };
    let now = { let g = n.inner.lock(); g.fl & vfs::FL_USER | if g.on_disk && matches!(g.kind, Kind::File(_) | Kind::Shm(_)) { 0x8_0000 } else { 0 } };
    let new = match req {
        0x8008_6601 | 0x8004_6601 => return put(arg, now).map_or_else(|e| e, |_| 0),
        0x801c_581f => { let x = X.iter().fold(0u32, |x, (a, b)| x | if now & b != 0 { *a } else { 0 }); return put(arg, [x, 0, 0, 0, 0, 0, 0]).map_or_else(|e| e, |_| 0); }
        0x401c_5820 => {
            let x = match get::<[u32; 7]>(arg) { Ok(x) => x, Err(e) => return e };
            if x[0] & !0xf8 != 0 || x[1] != 0 || x[3] != 0 || x[4] != 0 { return EOPNOTSUPP; }
            X.iter().fold(now & !0xf8, |f, (a, b)| f | if x[0] & a != 0 { *b } else { 0 })
        }
        _ => match get::<u32>(arg) { Ok(v) => v, Err(e) => return e },
    };
    if let Err(e) = fd_check_rw(f) { return e; }
    let (uid, gid) = { let g = n.inner.lock(); (g.uid, g.gid) };
    if !owner_or(uid, gid, CAP_FOWNER) { return EPERM; }
    if new & !0x705b_dfff != 0 { return EOPNOTSUPP; }
    if (new ^ now) & (vfs::FL_IMMUTABLE | vfs::FL_APPEND) != 0 && !cred::capable(cred::CAP_LINUX_IMMUTABLE) { return EPERM; }
    let mut g = n.inner.lock();
    g.fl = new & vfs::FL_USER | vfs::FL_NEW;
    g.mark_meta();
    0
}

/// FS_IOC_FIEMAP: where a file lies on its disk.
fn fiemap(f: &FileRef, arg: u64) -> i64 {
    let Some(n) = file::node_of(f).filter(|n| matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_))) else { return ENOTTY };
    let h = match get::<[u64; 4]>(arg) { Ok(h) => h, Err(e) => return e };
    let (flags, room) = (h[2] as u32, h[3] as u32 as usize);
    if h[1] == 0 { return EINVAL; }
    if flags & !1 != 0 { return match put(arg + 16, flags & !1) { Ok(()) => -53, Err(e) => e }; } // EBADR
    if room > 1 << 20 { return EINVAL; }
    let end = h[0].saturating_add(h[1]);
    let Some(l) = crate::fs::diskroot::places(&n, h[0], end, if room == 0 { usize::MAX } else { room + 1 }) else { return EOPNOTSUPP };
    let shown = if room == 0 { l.len() } else { l.len().min(room) };
    if let Err(e) = put(arg + 20, shown as u32) { return e; }
    if room == 0 { return 0; }
    for (i, (at, disk, len, how)) in l.iter().take(room).enumerate() {
        // (FIEMAP_EXTENT_LAST)
        let last = i + 1 == l.len() && end >= n.size() as u64;
        if let Err(e) = put(arg + 32 + i as u64 * 56, [*at, *disk, *len, 0, 0, (*how | last as u32) as u64, 0]) { return e; }
    }
    0
}

fn stat_ns(d: &dyn crate::fs::devfile::DevFile) -> Option<Stat> {
    let ino = d.ns().and_then(|_| d.label().split(['[', ']']).nth(1).and_then(|n| n.parse().ok()))?;
    Some(Stat { dev: 4, ino, nlink: 1, mode: vfs::S_IFREG | 0o444, blksize: 4096, ..Default::default() })
}

impl Stat {
    /// What is in memory has the device number of what is mounted there.
    fn on(&mut self, m: &mount::Mnt) { if matches!(self.dev, 1 | 3) { self.dev = m.dev(); } }
}
fn stat_file(f: &FileRef) -> Stat {
    if let Some(n) = file::node_of(f) { return stat_node(&n); }
    let fifo = f.lock().fifo.as_ref().map(|x| x.0.clone());
    if let Some(n) = fifo { return stat_node(&n); }
    let card = match &f.lock().kind { FileKind::Dev(d) => d.node(), _ => None };
    if let Some(n) = card { return stat_node(&n); }
    let g = f.lock();
    // a namespace: the same number for everybody in it (nsfs)
    if let FileKind::Dev(d) = &g.kind {
        if let Some(s) = stat_ns(&**d) { return s; }
    }
    let mut own = (0, 0);
    let (mode, size, ino) = match &g.kind {
        FileKind::Snapshot(d) => (vfs::S_IFREG | 0o444, d.len() as i64, 0),
        FileKind::Socket(s) => (0o140000 | 0o777, 0, s.id as u64),
        FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => { let q = p.lock(); own = (q.own.0, q.own.1); (vfs::S_IFIFO | q.own.2, q.buf.len() as i64, Arc::as_ptr(p) as u64 & 0xffffff) }
        FileKind::Dev(d) => (0o600, d.size().unwrap_or(0) as i64, Arc::as_ptr(d) as *const u8 as u64 & 0xffffff),
        _ => (0o600, 0, 0),
    };
    let now = crate::time::now() as i64;
    Stat { dev: 8, ino, nlink: 1, mode, uid: own.0, gid: own.1, size, blksize: 4096, atime: now, mtime: now, ctime: now, ..Default::default() }
}

fn sys_fstat(fd: u64, out: u64) -> i64 {
    let f = match get_fd_path(fd) { Ok(f) => f, Err(e) => return e };
    let mut s = stat_file(&f);
    if let Some(m) = f.lock().mount() { s.on(m); }
    match put(out, s) { Ok(()) => 0, Err(e) => e }
}

fn stat_at(dirfd: i64, p: u64, flags: u64) -> Result<Stat, i64> { stat_more(dirfd, p, flags).map(|x| x.0) }
/// And what only statx tells: the node, and the number of its mount.
fn stat_more(dirfd: i64, p: u64, flags: u64) -> Result<(Stat, Option<Arc<Node>>, Arc<mount::Mnt>), i64> {
    let of = |f: &FileRef| { let m = f.lock().mount().cloned().unwrap_or_else(|| mount::global_root().mnt); let mut s = stat_file(f); s.on(&m); (s, file::node_of(f), m) };
    let on = |at: &At| at.mnt().cloned().unwrap_or_else(|| mount::global_root().mnt);
    // statx takes no name at all with AT_EMPTY_PATH
    let s = if p == 0 && flags & AT_EMPTY_PATH != 0 { String::new() } else { ustr(p)? };
    if s.is_empty() {
        if flags & AT_EMPTY_PATH == 0 { return Err(ENOENT); }
        if dirfd != AT_FDCWD { return Ok(of(&get_fd_path(dirfd as u64)?)); }
        let at = resolve_at(AT_FDCWD, ".", true)?;
        let n = at.node()?;
        let (mut s, m) = (stat_node(&n), on(&at));
        s.on(&m);
        return Ok((s, Some(n), m));
    }
    let at = vfs::patient(|| resolve_at(dirfd, &s, flags & AT_SYMLINK_NOFOLLOW == 0))?;
    if let Some(f) = &at.file { return Ok(of(f)); }
    let n = at.node()?;
    let (mut s, m) = (stat_node(&n), on(&at));
    s.on(&m);
    Ok((s, Some(n), m))
}

fn sys_fstatat(dirfd: i64, p: u64, out: u64, flags: u64) -> i64 {
    if flags as u32 & !0x7900 != 0 { return EINVAL; }
    match stat_at(dirfd, p, flags).and_then(|s| put(out, s)) { Ok(()) => 0, Err(e) => e }
}

/// The same facts in a structure of fixed size (256 bytes) that says which of
/// them it holds.
fn sys_statx(dirfd: i64, p: u64, flags: u32, mask: u32, out: u64) -> i64 {
    // NOFOLLOW, NO_AUTOMOUNT, EMPTY_PATH, and how fresh the answer must be
    if flags & !0x7900 != 0 || flags & 0x6000 == 0x6000 || mask & 1 << 31 != 0 { return EINVAL; }
    let (s, node, mnt) = match stat_more(dirfd, p, flags as u64) { Ok(s) => s, Err(e) => return e };
    let (made, fl) = node.as_ref().map_or((0, 0), |n| { let g = n.inner.lock(); (g.t.b, g.fl) });
    let keeps = node.as_ref().is_some_and(|n| keeps_attrs(n));
    let top = node.as_ref().is_some_and(|n| Arc::ptr_eq(n, &mnt.node));
    let mut x = statx_words(&s, made, fl, keeps, &mnt, top, mask);
    // (STATX_DIOALIGN: what O_DIRECT is to be aligned to)
    if mask & 0x2000 != 0 { if let Some(n) = &node { if let Some(ss) = direct(n) { x[0] |= 0x2000; x[38] = crate::drivers::block::DMA_ALIGN; x[39] = ss; } } }
    match put(out, x) { Ok(()) => 0, Err(e) => e }
}
/// `made`: when; `keeps`: it can have the attributes `fl` of chattr; `top`: it
/// is what is mounted there.
pub fn statx_words(s: &Stat, made: i64, fl: u32, keeps: bool, mnt: &mount::Mnt, top: bool, mask: u32) -> [u32; 64] {
    let two = |d: u64| [(d >> 8 & 0xfff) as u32 | (d >> 32) as u32 & !0xfff, (d & 0xff) as u32 | (d >> 12) as u32 & !0xff];
    let mut x = [0u32; 64];
    let mut long = |at: usize, v: u64| { x[at] = v as u32; x[at + 1] = (v >> 32) as u32; };
    long(8, s.ino); long(10, s.size as u64); long(12, s.blocks as u64);
    for (at, t, ns) in [(16, s.atime, s.atime_ns), (24, s.ctime, s.ctime_ns), (28, s.mtime, s.mtime_ns), (20, made.div_euclid(1_000_000_000), made.rem_euclid(1_000_000_000))] { long(at, t as u64); long(at + 2, ns as u64); }
    // (STATX_MNT_ID_UNIQUE: the one that is never given again)
    let once = mask & 0x4000 != 0;
    long(36, if once { mnt.id + mount::UNIQUE } else { mnt.id });
    if top { x[2] |= 0x2000; } // STATX_ATTR_MOUNT_ROOT
    // (compressed 4, fixed 0x10, only added to 0x20, not dumped 0x40, enciphered 0x800)
    x[2] |= fl & 0x74;
    x[14] = 0x2000 | if keeps { 0x874 } else { 0 };
    x[0] = 0x7ff | if once { 0x4000 } else { 0x1000 } | if made != 0 { 0x800 } else { 0 }; x[1] = s.blksize as u32; x[4] = s.nlink as u32; x[5] = s.uid; x[6] = s.gid; x[7] = s.mode;
    x[32..34].copy_from_slice(&two(s.rdev)); x[34..36].copy_from_slice(&two(s.dev));
    x
}

/// The sectors below a file or a disk.
fn direct(n: &Arc<Node>) -> Option<u32> {
    let b = match n.inner.lock().kind { Kind::Dev(Device::Blk(b)) => Some(b as usize), Kind::File(_) | Kind::Shm(_) => None, _ => return None };
    crate::drivers::block::info(b.or_else(|| crate::fs::diskroot::device_of(n))?).map(|i| i.ss as u32)
}

/// Free blocks (of 1024 bytes) and inodes of the filesystem with this device number.
pub(super) fn space_of_dev(dev: u64) -> Option<(u64, u64)> {
    let view = proc::with_current(|p| p.view.clone());
    for r in crate::fs::mount::rows(view.as_deref()) {
        let Ok(at) = resolve_at(AT_FDCWD, &r.point, true) else { continue };
        let Ok(n) = at.node() else { continue };
        let mut s = stat_node(&n);
        if let Some(m) = at.mnt() { s.on(m); }
        if s.dev != dev { continue; }
        let (vol, on_disk) = { let g = n.inner.lock(); (g.vol, g.on_disk) };
        if vol != 0 { if let Some((_, bs, _, free, _, left)) = crate::fs::volume::statfs(vol) { return Some((free as u64 * bs as u64 / 1024, left as u64)); } }
        else if on_disk { if let Some(s) = crate::fs::diskroot::statfs() { return Some((s.free as u64 * s.bs as u64 / 1024, s.free_inodes as u64)); } }
        return Some((crate::mm::pmm::stats().1 as u64 * 4, 0));
    }
    None
}

/// The flags of a mount in the numbers of statfs(2).
fn st_flags(f: u32) -> i64 {
    (f & 15 | 0x20 | if f & mount::NOATIME != 0 { 0x400 } else { 0 } | if f & mount::NODIRATIME != 0 { 0x800 } else { 0 }
        | if f & (mount::NOATIME | mount::STRICTATIME) == 0 { 0x1000 } else { 0 } | if f & mount::NOSYMFOLLOW != 0 { 0x2000 } else { 0 }) as i64
}

fn sys_statfs(path: Option<u64>, fd: Option<u64>, out: u64) -> i64 {
    // the kernel's own trees have no size
    let magic = |p: &str| -> i64 {
        let of = |d: &str| p == d || p.strip_prefix(d).is_some_and(|r| r.starts_with('/'));
        if of("/proc") { 0x9fa0 } else if of("/sys/firmware/efi/efivars") { crate::drivers::efi::MAGIC } else if of("/sys") { 0x62656572 } else if of("/dev") && !of("/dev/shm") { 0x1373 } else { 0 }
    };
    let (node, mflags, pseudo) = if let Some(p) = path {
        let at = match upath_at(AT_FDCWD, p, true) { Ok(x) => x, Err(e) => return e };
        // the name of a namespace, a pipe or a socket in /proc
        if let Some(f) = &at.file {
            let kind = match &f.lock().kind { FileKind::Dev(d) if d.ns().is_some() => 0x6e73_6673, FileKind::PipeRead(_) | FileKind::PipeWrite(_) | FileKind::PipeBoth(_) => 0x5049_5045, FileKind::Socket(_) => 0x534f_434b, _ => 0x0904_1934 };
            let mut s = [0i64; 15];
            (s[0], s[1], s[8], s[9], s[10]) = (kind, 4096, 255, 4096, 0x20);
            return match put(out, s) { Ok(()) => 0, Err(e) => e };
        }
        match at.node() { Ok(n) => (Some(n), at.flags(), magic(&at.path)), Err(e) => return e }
    } else { match get_fd_path(fd.unwrap()) { Ok(f) => { let n = file::node_of(&f); let g = f.lock(); (n, g.mount_flags(), magic(&g.path)) } Err(e) => return e } };
    let pseudo = if node.as_ref().is_some_and(crate::cgroup::holds) { 0x6367_7270 } else { pseudo };
    // a namespace is on nsfs, by whatever name it was opened
    let space = node.as_ref().is_some_and(|n| matches!(n.inner.lock().kind, Kind::Ns(_)))
        || node.is_none() && fd.and_then(|fd| get_fd_path(fd).ok()).is_some_and(|f| matches!(&f.lock().kind, FileKind::Dev(d) if d.ns().is_some()));
    let pseudo = if space { 0x6e73_6673 } else { pseudo };
    match statfs_node(node.as_ref(), mflags, pseudo).and_then(|s| put(out, s)) { Ok(()) => 0, Err(e) => e }
}

/// struct statfs of what is at `node`. `pseudo`: the number of the kernel's own tree it is in.
pub(super) fn statfs_node(node: Option<&Arc<Node>>, mflags: u32, pseudo: i64) -> Result<[i64; 15], i64> {
    let procfs = node.map(|n| matches!(n.inner.lock().kind, Kind::Proc(_)) || vfs::proc_space(n.ino).is_some()).unwrap_or(false);
    if let Some(n) = node.filter(|n| fuse::holds(n)) {
        let r = match fuse::statfs(n) { Ok(r) => r, Err(e) => return Err(e) };
        let s = [fuse::MAGIC, r[5], r[0], r[1], r[2], r[3], r[4], 0, r[6], r[5], st_flags(mflags), 0, 0, 0, 0];
        return Ok(s);
    }
    let (total, free) = crate::mm::pmm::stats();
    let mut s = [0i64; 15];
    if let Some(n) = node { let f = crate::fs::handle::fsid(n); s[7] = (f[0] as u64 | (f[1] as u64) << 32) as i64; }
    s[0] = if procfs { 0x9fa0 } else { 0x01021994 }; // PROC_SUPER_MAGIC / TMPFS_MAGIC
    s[1] = 4096;
    s[2] = total as i64; s[3] = free as i64; s[4] = free as i64;
    // files take memory, not entries of a table: no count to give, as btrfs
    s[5] = 0; s[6] = 0;
    s[8] = 255; s[9] = 4096;
    s[10] = st_flags(mflags); // ST_RDONLY, ST_NOSUID...: as the mount flags; ST_VALID
    if pseudo != 0 && !procfs { s[0] = pseudo; }
    if pseudo != 0 || procfs { s[2] = 0; s[3] = 0; s[4] = 0; return Ok(s); }
    let vol = node.map(|n| n.inner.lock().vol).unwrap_or(0);
    if vol == crate::fs::overlay::OVERLAY { s[0] = 0x794c7630; return Ok(s); }
    if vol != 0 {
        if let Some((magic, bs, blocks, freeb, inodes, freei)) = crate::fs::volume::statfs(vol) {
            s[0] = magic; s[1] = bs as i64; s[9] = bs as i64;
            s[2] = blocks as i64; s[3] = freeb as i64; s[4] = freeb as i64;
            s[5] = inodes as i64; s[6] = freei as i64;
            if crate::fs::volume::read_only(vol) { s[10] |= 1; }
        }
        return Ok(s);
    }
    let on_disk = node.map(|n| n.inner.lock().on_disk).unwrap_or(false);
    if on_disk {
        if let Some(crate::fs::diskfs::Space { bs, blocks, free: freeb, inodes, free_inodes: freei }) = crate::fs::diskroot::statfs() {
            s[0] = 0xEF53; // EXT2/3/4_SUPER_MAGIC
            s[1] = bs as i64; s[9] = bs as i64;
            s[2] = blocks as i64; s[3] = freeb as i64; s[4] = freeb as i64;
            s[5] = inodes as i64; s[6] = freei as i64;
        }
    }
    Ok(s)
}

// ------------------------------------------------------------ open / read / write

fn umask() -> u32 { proc::with_current(|p| p.umask) }
/// The mode of something made in `dir`. A program of a group its maker is not
/// in does not get that group's rights, also when the umask makes it none.
fn masked(dir: &Node, mode: u32) -> u32 {
    let (dm, dg) = { let g = dir.inner.lock(); (g.mode, g.gid) };
    let foreign = mode & 0o2010 == 0o2010 && dm & 0o2000 != 0 && !proc::with_current(|p| p.in_group(dg) || p.capable(CAP_FSETID));
    mode & !umask() & if foreign { !0o2000 } else { !0 }
}

/// The end of open() on a FIFO: it waits for somebody at the other side.
/// Those who watch with fanotify and are to allow it are asked: what to answer
/// the program, when it cannot go on.
pub fn asked(tf: &mut TrapFrame, at: &At, node: &Arc<Node>, mask: u32) -> Option<i64> {
    let from = at.entry().ok().map(|e| e.0);
    match notify::permission(mask, notify::What { node, from: from.as_ref(), path: &at.path, mnt: at.mnt() }) {
        Ok(()) => None,
        Err(None) => Some(EPERM),
        Err(Some(b)) => { proc::block_current(tf, b); Some(0) }
    }
}

/// `f` was opened: told to those who watch, and so will be its end.
pub fn told_open(f: &FileRef, mask: u32) {
    { let mut g = f.lock(); if g.quiet || g.flags & O_PATH != 0 { return; } g.told_open = true; }
    notify::of(mask, f);
}

fn finish_fifo(tf: &mut TrapFrame, f: FileRef, seen: u64) -> i64 {
    let (p, other, flags) = { let g = f.lock(); match &g.kind { FileKind::PipeRead(p) => (p.clone(), 1, g.flags), FileKind::PipeWrite(p) => (p.clone(), 0, g.flags), _ => { let fl = g.flags; drop(g); return alloc_fd(f, fl & O_CLOEXEC != 0); } } };
    let there = { let g = p.lock(); g.opened[other] != seen || (if other == 1 { g.writers } else { g.readers }) > 0 };
    if !there && flags & O_NONBLOCK != 0 && other == 0 { return -6; } // ENXIO
    if !there && flags & O_NONBLOCK == 0 {
        proc::with_current(|p| p.opening = Some((f, seen)));
        proc::block_current(tf, proc::Block::Fifo(p, other, seen));
        return 0;
    }
    f.lock().flags &= !O_CLOEXEC;
    told_open(&f, notify::OPEN);
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

pub fn sys_openat(tf: &mut TrapFrame, dirfd: i64, p: u64, flags: u32, mode: u32) -> i64 { open_how(tf, dirfd, p, flags, mode, 0) }

/// `how`: RESOLVE_* of openat2
pub fn open_how(tf: &mut TrapFrame, dirfd: i64, p: u64, flags: u32, mode: u32, how: u32) -> i64 {
    if let Some((f, seen)) = proc::with_current(|p| p.opening.take()) { return finish_fifo(tf, f, seen); }
    // with O_PATH nobody is asked whether the file may be read or written: so
    // nothing is created or cut off, and the descriptor has no access mode
    let flags = if flags & O_PATH != 0 { flags & (O_PATH | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC) } else { flags };
    let follow = flags & O_NOFOLLOW == 0;
    let mut at = match vfs::patient(|| super::path::upath_how(dirfd, p, follow, how)) { Ok(x) => x, Err(e) => return e };
    if flags & O_CREAT != 0 && ustr(p).is_ok_and(|s| s.ends_with('/')) { return EISDIR; }
    let (uid, gid) = creds();
    if let Some(f) = at.file.take() {
        // a pipe can be opened anew by its name in /proc; sockets and the like cannot
        if flags & O_PATH != 0 { return alloc_fd(file::named(&f), flags & O_CLOEXEC != 0); }
        let p = match &f.lock().kind { FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => p.clone(), 
            FileKind::Dev(d) if d.ns().is_some() => return alloc_fd(f.clone(), flags & O_CLOEXEC != 0), _ => return -6 };
        if !file::may_reopen(&f, flags) { return EACCES; }
        return alloc_fd(file::reopen_pipe(p, f.lock().fifo.clone(), flags & !(O_CREAT | O_EXCL | O_TRUNC | O_CLOEXEC)), flags & O_CLOEXEC != 0);
    }
    // the creator gets the access it asked for, whatever the new mode
    let mut created = false;
    // a file that has no name (yet)
    let flags = if flags & file::O_NAMELESS != 0 && flags & O_PATH == 0 {
        if flags & O_CREAT != 0 || flags & O_DIRECTORY == 0 || flags & O_ACCMODE == O_RDONLY { return EINVAL; }
        let d = match at.node() { Ok(d) => d, Err(e) => return e };
        if !d.is_dir() { return ENOTDIR; }
        if let Err(e) = at.check_rw() { return e; }
        if ["/sys", "/proc", "/dev/pts", "/dev/mqueue"].iter().any(|d| mount::beneath(&at.path, d).is_some()) { return -95; }
        if !vfs::access(&d, uid, gid, 3) { return EACCES; }
        let n = match vfs::nameless(&d, masked(&d, mode & 0o7777), uid, gid, flags & O_EXCL == 0) { Ok(n) => n, Err(e) => return e };
        at.nameless(n);
        created = true;
        flags & !(file::O_NAMELESS | O_DIRECTORY | O_EXCL)
    } else { flags };
    let mut node = match at.node() {
        Ok(n) => {
            if flags & O_CREAT != 0 && flags & O_EXCL != 0 { return EEXIST; }
            if flags & O_CREAT != 0 && flags & O_PATH == 0 && n.is_dir() { return EISDIR; }
            if !follow && matches!(n.inner.lock().kind, Kind::Symlink(_)) && flags & O_PATH == 0 { return if flags & O_DIRECTORY != 0 { ENOTDIR } else { -40 }; }
            n
        }
        Err(ENOENT) if flags & O_CREAT != 0 => {
            // the files of /sys and /proc are the kernel's: programs look whether one is
            // there by opening it, and must not make it that way
            if at.pos_none() && ["/sys", "/proc"].iter().any(|d| mount::beneath(&at.path, d).is_some()) && !["/sys/fs", "/sys/firmware/efi", "/sys/kernel/debug"].iter().any(|d| mount::beneath(&at.path, d).is_some()) { return EACCES; }
            let n = match at.creatable().and_then(|x| landlock::entry(&at, landlock::MAKE_REG).map(|_| x)).and_then(|(d, n)| vfs::create_in(&d, &n, Kind::File(Vec::new()), masked(&d, mode & 0o7777), uid, gid)) { Ok(n) => n, Err(e) => return e };
            created = true;
            at.created(n.clone());
            n
        }
        Err(e) => return e,
    };
    if matches!(node.inner.lock().kind, Kind::Socket(_)) && flags & O_PATH == 0 { return -6; } // ENXIO
    // those who have a lease on it are told first, those who are to allow it are asked
    if flags & O_PATH == 0 && !created && matches!(node.inner.lock().kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_)) {
        if node.watch.load(Relaxed) & notify::LEASED != 0 && !node.is_dir() {
            let (uid, gid) = creds();
            if vfs::access(&node, uid, gid, match flags & O_ACCMODE { O_RDONLY => 4, O_WRONLY => 2, _ => 6 }) {
                match crate::fs::owner::before(&node, flags & O_ACCMODE != O_RDONLY || flags & O_TRUNC != 0, flags & O_NONBLOCK == 0) { Ok(()) => {} Err(None) => return EAGAIN, Err(Some(b)) => { proc::block_current(tf, b); return 0; } }
            }
        }
        if let Some(r) = asked(tf, &at, &node, notify::OPEN_PERM) { return r; }
    }
    if flags & O_PATH == 0 && !created {
        let fl = node.inner.lock().fl;
        let changes = flags & O_ACCMODE != O_RDONLY || flags & O_TRUNC != 0;
        if changes && fl & vfs::FL_IMMUTABLE != 0 || fl & vfs::FL_APPEND != 0 && (flags & O_ACCMODE != O_RDONLY && flags & O_APPEND == 0 || flags & O_TRUNC != 0) { return EPERM; }
        // what somebody else put into /tmp under a name a program is going to make
        if flags & O_CREAT != 0 {
            use crate::sysctl::knobs::{PROTECTED_FIFOS, PROTECTED_REGULAR};
            let most = match node.inner.lock().kind { Kind::Fifo(_) => PROTECTED_FIFOS.get(), Kind::File(_) | Kind::Shm(_) => PROTECTED_REGULAR.get(), _ => 0 };
            if most != 0 {
                if let Ok((d, _)) = at.entry() {
                    let (dm, du) = { let g = d.inner.lock(); (g.mode, g.uid) };
                    let own = node.inner.lock().uid;
                    if dm & 0o1000 != 0 && own != du && own != creds().0 && (dm & 2 != 0 || dm & 0o20 != 0 && most >= 2) { return EACCES; }
                }
            }
        }
    }
    // a device by its number: perhaps its driver has come since
    let num = match node.inner.lock().kind { Kind::Dev(Device::Num(n, blk)) if flags & O_PATH == 0 => Some((n, blk)), _ => None };
    if let Some((n, blk)) = num {
        if at.flags() & mount::NODEV != 0 { return EACCES; }
        let mut d = Device::numbered(n, blk);
        // (a loop device is made when somebody wants it)
        if matches!(d, Device::Num(..)) && blk && n >> 20 == crate::drivers::block::loops::MAJOR { crate::drivers::block::loops::add(n & 0xfffff); d = Device::numbered(n, blk); }
        if matches!(d, Device::Num(..)) { return -6; }
        node.inner.lock().kind = Kind::Dev(d);
    }
    if flags & O_PATH == 0 { let ns = if let Kind::Ns(d) = &node.inner.lock().kind { Some(d.clone()) } else { None }; if let Some(d) = ns {
        if d.mqueue().is_none() { return crate::fs::devfile::install(d, flags & file::O_CLOEXEC); }
        let want = match flags & O_ACCMODE { O_RDONLY => 4, O_WRONLY => 2, _ => 6 };
        if !created && !vfs::access(&node, uid, gid, want) { return EACCES; }
        return crate::fs::devfile::install(d, flags & (O_ACCMODE | O_NONBLOCK | file::O_CLOEXEC));
    } }
    let is_dir = node.is_dir();
    if flags & O_DIRECTORY != 0 && !is_dir { return ENOTDIR; }
    let acc = flags & O_ACCMODE;
    // (a file is known by its own name, not by that of a link to it)
    let path = if at.pos_none() && !at.mnt().is_some_and(|m| m.is_proc()) { at.settled() } else { at.path.clone() };
    let mut opened = None;
    let mut denied = 0;
    if flags & O_PATH == 0 {
        if is_dir && acc != O_RDONLY { return EISDIR; }
        let device = matches!(node.inner.lock().kind, Kind::Dev(d) if !matches!(d, Device::Attr(_) | Device::BootFile(_) | Device::Efi(_)));
        if device && at.flags() & mount::NODEV != 0 { return EACCES; }
        if let (true, Kind::Dev(d)) = (device, &node.inner.lock().kind) { if !crate::cgroup::may_use(*d, match acc { O_RDONLY => 2, O_WRONLY => 4, _ => 6 }) { return EPERM; } }
        // a device is written to, not the filesystem it is on
        if !device && (acc != O_RDONLY || flags & O_TRUNC != 0) { if let Err(e) = at.check_rw() { return e; } }
        let want = match acc { O_RDONLY => 4, O_WRONLY => 2, _ => 6 };
        if !created && !vfs::access(&node, uid, gid, want) { return EACCES; }
        if flags & file::O_NOATIME != 0 && !created { let (o, g) = { let n = node.inner.lock(); (n.uid, n.gid) }; if !owner_or(o, g, CAP_FOWNER) { return EPERM; } }
        denied = match landlock::open(&at, flags, is_dir, device, created) { Ok(d) => d, Err(e) => return e };
        // (a program that runs is not changed: ETXTBSY)
        if acc != O_RDONLY && !device && !created && node.inner.lock().mode & 0o111 != 0 && proc::has_program(&node) { return -26; }
        if !created && !device && acc != O_RDONLY { node = match at.node_w(flags & O_TRUNC != 0) { Ok(n) => n, Err(e) => return e }; }
        // (the kernel writes to its swap files by itself: ETXTBSY)
        if acc != O_RDONLY && crate::mm::swap::is_area(&node) { return -26; }
        let told = fuse::holds(&node) && !is_dir;
        if told {
            if matches!(node.inner.lock().kind, Kind::File(_) | Kind::Shm(_)) { opened = Some(node.clone()); }
        }
        if flags & O_TRUNC != 0 && acc != O_RDONLY && !told {
            if !created { if let Kind::Shm(o) = &node.inner.lock().kind { if o.size() > 0 && o.sealed(crate::mm::shm::SEAL_SHRINK) { return EPERM; } } }
            let mut g = node.inner.lock();
            if let Kind::File(d) = &mut g.kind { d.clear(); g.loaded = true; g.t.m = vfs::stamp(); g.mark(0); }
            if g.vol != 0 && !g.on_disk && matches!(&g.kind, Kind::Shm(o) if o.is_paged()) { g.kind = Kind::File(Vec::new()); g.dirty_from = crate::fs::vfs::CLEAN; g.mark(0); }
            if let Kind::Shm(o) = &g.kind { o.truncate(0); g.t.m = vfs::stamp(); g.mark(0); }
        }
        // (it may be read, and nothing is held: the others go on until it is there)
        if !created && !told { crate::fs::diskroot::bring(&node); }
        if !told { vfs::ensure(&node); }
    }
    if let Some(n) = opened { if let Err(e) = fuse::open(&n, flags) { return e; } }
    let fifo = if let Kind::Fifo(p) = &node.inner.lock().kind { Some(p.clone()) } else { None };
    if let (Some(p), true) = (fifo, flags & O_PATH == 0) {
        let (f, seen) = file::open_fifo(&node, p, path, flags & !(O_CREAT | O_EXCL | O_TRUNC));
        at.opened(&f);
        return finish_fifo(tf, f, seen);
    }
    let dev = if let Kind::Dev(d) = node.inner.lock().kind { Some(d) } else { None };
    let (node, path) = match dev {
        // /dev/tty is the caller's controlling terminal: a pty slave if it has one
        Some(Device::Tty) if flags & O_PATH == 0 => {
            let sid = proc::with_current(|p| p.sid);
            let p = match (crate::pty::ctty_of(sid), crate::tty::ctty_of(sid)) {
                (Some(i), _) => Some(alloc::format!("/dev/pts/{}", i)),
                (None, Some(v)) => Some(alloc::format!("/dev/tty{}", v + 1)),
                _ => None,
            };
            match p.and_then(|p| vfs::lookup(&p, true).ok().map(|n| (n, p))) { Some(x) => x, None => return -6 } // ENXIO
        }
        Some(Device::Ptmx) if flags & O_PATH == 0 => {
            let i = match crate::pty::alloc(uid) { Ok(i) => i, Err(e) => return e };
            (vfs::Node::new(Kind::Dev(Device::PtyM(i)), 0o620, uid, 5), path)
        }
        _ => (node, path),
    };
    if let Some(n) = { let k = node.inner.lock(); if let Kind::Dev(d) = k.kind { d.vt() } else { None } } {
        // (/dev/console and /dev/tty0 never become the terminal of a session)
        if flags & O_PATH == 0 { crate::tty::open(n, flags & 0o400 != 0 || matches!(path.as_str(), "/dev/console" | "/dev/tty0")); }
    }
    if let Kind::Dev(Device::Pts(i)) = node.inner.lock().kind {
        if flags & O_PATH == 0 && !crate::pty::slave_open(i, flags & 0o400 != 0) { return -5; } // EIO: locked or no master
    }
    if let Some(Device::Rfkill) = dev {
        if flags & O_PATH == 0 { return crate::drivers::rfkill::open(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Tun) = dev {
        if flags & O_PATH == 0 { return crate::net::virt::open(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Fuse) = dev {
        if flags & O_PATH == 0 { return fuse::open_dev(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Latency) = dev {
        if flags & O_PATH == 0 { return crate::drivers::latency::open(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Rtc) = dev {
        if flags & O_PATH == 0 { return crate::drivers::rtc::open(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Udmabuf) = dev {
        if flags & O_PATH == 0 { return crate::drivers::drm::udmabuf(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Uinput) = dev {
        if flags & O_PATH == 0 { return crate::drivers::evdev::uinput(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::TtyUsb(acm, n)) = dev {
        if flags & O_PATH == 0 { return crate::drivers::ttyusb::open(acm, n as usize, node.clone(), flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Input(n)) = dev {
        if flags & O_PATH == 0 && n as usize >= crate::drivers::evdev::FIRST { return crate::drivers::evdev::open(n as usize, node.clone(), flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Hidraw(n)) = dev {
        if flags & O_PATH == 0 { return crate::drivers::hidraw::open(n as usize, node.clone(), flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Uhid) = dev {
        if flags & O_PATH == 0 { return crate::drivers::uhid::open(flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Dri) = dev {
        if flags & O_PATH == 0 { return crate::drivers::drm::open(&node, flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Card(n)) = dev {
        if flags & O_PATH == 0 { return crate::compat::gfx::open(&node, n >= 128, flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    if let Some(Device::Nvidia(n)) = dev {
        if flags & O_PATH == 0 { return crate::compat::nvidia::open(&node, n, flags & !(O_CREAT | O_EXCL | O_TRUNC)); }
    }
    // a disk for oneself: mkfs and fsck learn like this that it is mounted
    if let Some(Device::Blk(b)) = dev { if flags & O_EXCL != 0 && flags & O_PATH == 0 && crate::drivers::block::claimed(b as usize) { return -16; } }
    // the memory of a program: for those who may debug it (its owner's other
    // programs may not, when it has more rights than they)
    let of = match node.inner.lock().kind { Kind::Proc(p) if flags & O_PATH == 0 => p.private(), _ => None };
    if let Some(Err(e)) = of.map(super::pidfd::may_look) { return if e == EPERM { EACCES } else { e }; }
    let f = file::open_node(node, path, flags & !(O_CREAT | O_EXCL | O_TRUNC | O_CLOEXEC));
    if let (Some(Device::Blk(b)), 0) = (dev, flags & O_PATH) { crate::drivers::block::loops::opened(b as usize); }
    at.opened(&f);
    f.lock().denied = denied;
    if flags & O_TRUNC != 0 && acc != O_RDONLY && !created { notify::of(notify::MODIFY, &f); }
    told_open(&f, notify::OPEN);
    if flags & O_ASYNC != 0 { f.lock().flags &= !O_ASYNC; }
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

/// A file found by a handle (open_by_handle_at).
pub fn open_found(node: Arc<Node>, mnt: Option<Arc<mount::Mnt>>, path: String, flags: u32) -> i64 {
    let (uid, gid) = creds();
    let acc = flags & O_ACCMODE;
    if flags & O_DIRECTORY != 0 && !node.is_dir() { return ENOTDIR; }
    if node.is_dir() && acc != O_RDONLY { return EISDIR; }
    if matches!(node.inner.lock().kind, Kind::Symlink(_)) && flags & O_PATH == 0 { return -40; }
    if flags & O_PATH == 0 {
        if !vfs::access(&node, uid, gid, match acc { O_RDONLY => 4, O_WRONLY => 2, _ => 6 }) { return EACCES; }
        if acc != O_RDONLY { if let Err(e) = mount::check_rw(mnt.as_ref()) { return e; } }
        if node.is_dir() { vfs::ensure_dir(&node); } else { vfs::ensure(&node); }
        if flags & O_TRUNC != 0 && acc != O_RDONLY { let r = truncate_node(&node, 0); if r < 0 { return r; } }
    }
    let f = file::open_node(node, path, flags & !(O_CREAT | O_EXCL | O_TRUNC | O_CLOEXEC));
    f.lock().mnt = mnt;
    told_open(&f, notify::OPEN);
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

const O_ASYNC: u32 = 0o20000;
fn sigpipe(r: i64) -> i64 {
    if r == EPIPE { crate::proc::signal::send(proc::current_pid(), 13); }
    r
}

/// Bytes read or written before others get their turn at the kernel.
const PIECE: u64 = 128 << 10;

/// A long read or write of a file, piece by piece: `one` does `n` bytes from
/// byte `at` of the request on.
fn in_turns(fd: u64, len: u64, mut one: impl FnMut(u64, u64) -> i64) -> i64 {
    let len = len.min(0x7fff_f000);
    if len <= PIECE || !get_fd(fd).is_ok_and(|f| file::node_of(&f).is_some_and(|n| matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_)))) { return one(0, len); }
    let mut done = 0;
    while done < len {
        let n = (len - done).min(PIECE);
        let r = one(done, n);
        if r < 0 { return if done > 0 { done as i64 } else { r }; }
        done += r as u64;
        if (r as u64) < n { break; }
        crate::cgroup::charge();
        if ending() { break; }
        crate::arch::smp::breathe();
    }
    done as i64
}

fn sys_read(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64) -> i64 { in_turns(fd, len, |at, n| { let r = read_piece(tf, fd, buf.wrapping_add(at), n); crate::cgroup::pay(); r }) }
fn sys_write(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64) -> i64 { in_turns(fd, len, |at, n| { let r = write_piece(tf, fd, buf.wrapping_add(at), n); not_too_fast(); crate::cgroup::pay(); r }) }

/// So much waits to be written that the program has to wait for the disk; the
/// others do not.
fn not_too_fast() {
    if !crate::fs::diskroot::writeback_needed() || !crate::kthread::can_sleep() || !proc::with_current(|p| matches!(p.state, proc::State::Running) && p.kill.is_none()) { return; }
    for _ in 0..200 { if !crate::fs::diskroot::fed() { break; } crate::drivers::block::nap(); }
}

pub(super) fn sys_pread(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64, off: i64, write: bool) -> i64 { in_turns(fd, len, |at, n| { let r = pread_piece(tf, fd, buf.wrapping_add(at), n, off.saturating_add(at as i64), write); if write { not_too_fast(); } crate::cgroup::pay(); r }) }

/// What a read from `off` (None: where the file is) will want of the disk
/// comes first, while the other processors use the kernel. Nothing is held.
fn bring(f: &FileRef, off: Option<u64>, len: u64) {
    let (n, off) = { let g = f.lock(); let FileKind::Node(n) = &g.kind else { return }; (n.clone(), off.unwrap_or(g.offset)) };
    crate::fs::diskroot::bring(&n);
    let o = match &n.inner.lock().kind { Kind::Shm(o) => o.clone(), _ => return };
    let (mut at, end) = (off / 4096, off.saturating_add(len.min(PIECE)).div_ceil(4096));
    while let Some(i) = o.missing(at, end) {
        if !o.bring(i, false) { return; }
        at = i + 1;
    }
}

fn read_piece(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64) -> i64 {
    let f = match get_fd_for(fd, false) { Ok(f) => f, Err(e) => return e };
    bring(&f, None, len);
    if let Some(n) = fuse::of(&f) { let off = f.lock().offset; let r = told_io(&n, &f, buf, len, Some(off), false); if let Ok((end, _)) = r { f.lock().offset = end; } return r.map_or_else(|e| e, |r| r.1); }
    let s = match uslice_mut(buf, len.min(1 << 24) as usize) { Ok(s) => s, Err(e) => return e };
    let io = file::read(&f, s);
    io_result(tf, io)
}

/// Whoever writes to a disk itself, faster than it takes it, sleeps until it has room, instead of waiting
/// for it with the kernel in hand.
fn patience(f: &FileRef) {
    let b = { let g = f.lock(); let FileKind::Node(n) = &g.kind else { return }; let Kind::Dev(Device::Blk(b)) = n.inner.lock().kind else { return }; b as usize };
    if crate::kthread::can_sleep() { while crate::drivers::block::busy(b) { crate::drivers::block::nap(); } }
}

/// Read or write a file that a program tells of (fs::fuse), which sleeps: the
/// data is copied before or after that. Where it ended, and how much it was.
fn told_io(n: &Arc<Node>, f: &FileRef, buf: u64, len: u64, off: Option<u64>, write: bool) -> Result<(u64, i64), i64> {
    let len = len.min(1 << 20) as usize;
    let end = if write {
        let data = uslice(buf, len)?.to_vec();
        let off = if f.lock().flags & O_APPEND != 0 { None } else { off };
        if off.is_some_and(|o| file::too_large(o + len as u64)) { return Err(-27); }
        fuse::write(n, off, &data).map(|(e, k)| (e, k as i64))?
    } else {
        let off = off.unwrap_or(0);
        uslice_mut(buf, len)?;
        let data = fuse::read(n, off, len)?;
        put_bytes(buf, &data)?;
        (off + data.len() as u64, data.len() as i64)
    };
    Ok(end)
}

fn write_piece(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64) -> i64 {
    let f = match get_fd_for(fd, true) { Ok(f) => f, Err(e) => return e };
    patience(&f);
    if let Some(n) = fuse::of(&f) { let off = f.lock().offset; let r = told_io(&n, &f, buf, len, Some(off), true); if let Ok((end, _)) = r { f.lock().offset = end; } return r.map_or_else(|e| e, |r| r.1); }
    let s = match uslice(buf, len.min(1 << 24) as usize) { Ok(s) => s, Err(e) => return e };
    let io = file::write(&f, s);
    let r = io_result(tf, io);
    sigpipe(r)
}

fn seekable(f: &FileRef) -> bool {
    match &f.lock().kind {
        FileKind::Node(n) => matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_) | Kind::Dev(Device::Fb) | Kind::Dev(Device::Kmsg) | Kind::Dev(Device::Blk(_)) | Kind::Dev(Device::BootFile(_))),
        FileKind::Snapshot(_) | FileKind::Mem(_) => true,
        _ => false,
    }
}

fn pread_piece(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64, off: i64, write: bool) -> i64 {
    if off < 0 { return EINVAL; }
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if !seekable(&f) { return if file::node_of(&f).is_some_and(|n| n.is_dir()) { if write { EBADF } else { EISDIR } } else { ESPIPE }; }
    if !file::may(&f, write) { return EBADF; }
    if write { patience(&f); } else { bring(&f, Some(off as u64), len); }
    if let Some(n) = fuse::of(&f) { return told_io(&n, &f, buf, len, Some(off as u64), write).map_or_else(|e| e, |r| r.1); }
    // (a file opened with O_APPEND is written at its end: Linux does so here
    // too, against POSIX, and programs know it)
    at_offset(&f, off as u64, |f| if write {
        match uslice(buf, len.min(1 << 24) as usize) { Ok(s) => io_result(tf, file::write(f, s)), Err(e) => e }
    } else {
        match uslice_mut(buf, len.min(1 << 24) as usize) { Ok(s) => io_result(tf, file::read(f, s)), Err(e) => e }
    }).0
}

/// All of them together are no longer than one read or write can be.
pub fn iovecs(iov: u64, cnt: u64) -> Result<Vec<(u64, u64)>, i64> {
    if cnt > 1024 { return Err(EINVAL); }
    let mut v = Vec::with_capacity(cnt as usize);
    let mut left = 0x7fff_f000u64;
    for i in 0..cnt {
        let x: [u64; 2] = get(iov.wrapping_add(i * 16))?;
        if x[1] > i64::MAX as u64 { return Err(EINVAL); }
        let n = x[1].min(left);
        left -= n;
        v.push((x[0], n));
    }
    Ok(v)
}

/// What a device, a pipe or a socket takes or gives in one call.
const MOST: u64 = 1 << 24;

/// The pieces in one buffer, MOST bytes of them, and whether that is all.
/// (The same memory can be named a thousand times: the sum counts.)
pub fn gather(v: &[(u64, u64)]) -> Result<(Vec<u8>, bool), i64> {
    let all: u64 = v.iter().map(|p| p.1).sum();
    let mut buf = Vec::new();
    if buf.try_reserve_exact(all.min(MOST) as usize).is_err() { return Err(ENOMEM); }
    for &(base, len) in v {
        let n = len.min(MOST - buf.len() as u64);
        buf.extend_from_slice(uslice(base, n as usize)?);
        if n < len { return Ok((buf, false)); }
    }
    Ok((buf, true))
}

fn sys_prwv(tf: &mut TrapFrame, fd: u64, iov: u64, cnt: u64, off: i64, write: bool) -> i64 {
    if off < 0 { return EINVAL; }
    let v = match iovecs(iov, cnt) { Ok(v) => v, Err(e) => return e };
    if v.is_empty() { return match get_fd_for(fd, write) { Ok(_) => 0, Err(e) => e }; }
    let (mut total, mut last) = (0i64, 0i64);
    for (base, len) in v {
        // (what has places in it is a file or a disk: all of it is done)
        if !turn(true, total, &mut last) { break; }
        if len == 0 { continue; }
        let r = sys_pread(tf, fd, base, len, off.saturating_add(total), write);
        if r < 0 { return if total > 0 { total } else { r }; }
        total += r;
        if (r as u64) < len { break; }
    }
    total
}

/// preadv2, pwritev2: a place (-1: the file's own) and RWF_* flags.
fn sys_prwv2(tf: &mut TrapFrame, write: bool, fd: u64, iov: u64, cnt: u64, off: i64, flags: u32) -> i64 {
    flagged(write, fd, off, flags, || match (off == -1, write) { (true, false) => sys_readv(tf, fd, iov, cnt, -1), (true, true) => sys_writev(tf, fd, iov, cnt, -1), (false, w) => sys_prwv(tf, fd, iov, cnt, off, w) })
}
/// The same with one piece, or with a list (aio.rs).
pub(super) fn sys_prw2(tf: &mut TrapFrame, write: bool, fd: u64, (at, len): (u64, u64), list: bool, off: i64, flags: u32) -> i64 {
    if list { return sys_prwv2(tf, write, fd, at, len, off, flags); }
    flagged(write, fd, off, flags, || match (off == -1, write) { (true, false) => sys_read(tf, fd, at, len), (true, true) => sys_write(tf, fd, at, len), (false, w) => sys_pread(tf, fd, at, len, off, w) })
}
/// Read or write under RWF_*.
fn flagged(write: bool, fd: u64, off: i64, flags: u32, go: impl FnOnce() -> i64) -> i64 {
    const DSYNC: u32 = 2; const SYNC: u32 = 4; const NOWAIT: u32 = 8; const APPEND: u32 = 0x10; const NOAPPEND: u32 = 0x20;
    // (HIPRI and DONTCACHE are advice)
    if flags & !(1 | DSYNC | SYNC | NOWAIT | APPEND | NOAPPEND | 0x80) != 0 || flags & (APPEND | NOAPPEND) == APPEND | NOAPPEND { return ENOTSUP; }
    if off < -1 { return EINVAL; }
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if off != -1 && !seekable(&f) && !file::node_of(&f).is_some_and(|n| n.is_dir()) { return ESPIPE; }
    if !file::may(&f, write) { return EBADF; }
    let was = f.lock().flags;
    let now = was & !if flags & NOAPPEND != 0 { O_APPEND } else { 0 } | if flags & APPEND != 0 { O_APPEND } else { 0 } | if flags & NOWAIT != 0 { O_NONBLOCK } else { 0 };
    f.lock().flags = now;
    let r = go();
    f.lock().flags = was;
    if write && r > 0 && flags & (DSYNC | SYNC) != 0 {
        if let Some(n) = file::node_of(&f) { if n.inner.lock().on_disk { let _ = crate::fs::diskroot::sync_node(&n); } }
    }
    r
}

/// readahead, fadvise64, sync_file_range: advice, which can still be wrong.
fn sys_advise(n: u64, fd: u64, off: i64, len: i64, what: u64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let kind = file::node_of(&f).map(|n| match &n.inner.lock().kind { Kind::File(_) | Kind::Shm(_) => 1, Kind::Dev(Device::Blk(_)) => 2, Kind::Dir(_) => 3, _ => 4 }).unwrap_or(0);
    match n {
        187 => if !file::may(&f, false) { EBADF } else if matches!(kind, 1 | 2) { bring(&f, Some(off.max(0) as u64), len as u64 & 0xff_ffff); 0 } else { EINVAL },
        221 => {
            if kind == 0 { return ESPIPE; }
            if len < 0 || what > 5 { return EINVAL; }
            if what == 3 && kind == 1 && file::may(&f, false) { bring(&f, Some(off.max(0) as u64), if len == 0 { 1 << 20 } else { len as u64 }.min(1 << 20)); }
            0
        }
        _ => {
            if what as u32 & !7 != 0 || off < 0 || len < 0 || off.checked_add(len).is_none() { return EINVAL; }
            if matches!(kind, 1 | 2 | 3) { 0 } else { ESPIPE }
        }
    }
}

fn gathered(f: &FileRef) -> bool { file::node_of(f).is_some_and(|n| matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_))) }

/// Between two pieces of a readv or writev that has done `total` bytes: a
/// device has done enough at some point, with a file (or the memory of another
/// program) the others get their turn. False: no more. (Nothing is held.)
pub(super) fn turn(file: bool, total: i64, last: &mut i64) -> bool {
    if !file { return (total as u64) < MOST; }
    if total - *last < PIECE as i64 { return true; }
    *last = total;
    if ending() { return false; }
    crate::cgroup::charge();
    crate::arch::smp::breathe();
    true
}

fn sys_readv(tf: &mut TrapFrame, fd: u64, iov: u64, cnt: u64, _off: i64) -> i64 {
    let f = match get_fd_for(fd, false) { Ok(f) => f, Err(e) => return e };
    let v = match iovecs(iov, cnt) { Ok(v) => v, Err(e) => return e };
    let (mut total, mut last, file) = (0i64, 0i64, gathered(&f));
    for (base, len) in v {
        if !turn(file, total, &mut last) { break; }
        let len = if file { len } else { len.min(MOST - total as u64) };
        if len == 0 { continue; }
        if len > PIECE && file {
            let r = sys_read(tf, fd, base, len);
            if r < 0 { return if total > 0 { total } else { r }; }
            total += r;
            if (r as u64) < len { break; }
            continue;
        }
        let s = match uslice_mut(base, len as usize) { Ok(s) => s, Err(e) => return if total > 0 { total } else { e } };
        match file::read(&f, s) {
            Io::Done(n) if n < 0 => return if total > 0 { total } else { n },
            Io::Done(n) => { total += n; if (n as u64) < len { break; } }
            Io::Block(b) => { if total == 0 { return wait_on(tf, b); } break; }
        }
    }
    crate::cgroup::pay();
    total
}

fn sys_writev(tf: &mut TrapFrame, fd: u64, iov: u64, cnt: u64, _off: i64) -> i64 {
    let f = match get_fd_for(fd, true) { Ok(f) => f, Err(e) => return e };
    let v = match iovecs(iov, cnt) { Ok(v) => v, Err(e) => return e };
    // sockets and pipes: gather into one write so records are not split
    let gather = !matches!(f.lock().kind, FileKind::Node(_));
    if gather {
        let buf = match self::gather(&v) { Ok(b) => b.0, Err(e) => return e };
        let r = io_result(tf, file::write(&f, &buf));
        return sigpipe(r);
    }
    let (mut total, mut last, file) = (0i64, 0i64, gathered(&f));
    for (base, len) in v {
        if !turn(file, total, &mut last) { break; }
        let len = if file { len } else { len.min(MOST - total as u64) };
        if len == 0 { continue; }
        if len > PIECE && file {
            let r = sys_write(tf, fd, base, len);
            if r < 0 { return if total > 0 { total } else { r }; }
            total += r;
            if (r as u64) < len { break; }
            continue;
        }
        patience(&f);
        let s = match uslice(base, len as usize) { Ok(s) => s, Err(e) => return if total > 0 { total } else { e } };
        match file::write(&f, s) {
            Io::Done(n) if n < 0 => return if total > 0 { total } else { sigpipe(n) },
            Io::Done(n) => { total += n; if (n as u64) < len { break; } }
            Io::Block(b) => { if total == 0 { return wait_on(tf, b); } break; }
        }
    }
    crate::cgroup::pay();
    total
}

fn sys_sendfile(tf: &mut TrapFrame, out: u64, inp: u64, offp: u64, count: u64) -> i64 {
    let fo = match get_fd_for(out, true) { Ok(f) => f, Err(e) => return e };
    let fi = match get_fd_for(inp, false) { Ok(f) => f, Err(e) => return e };
    if offp != 0 { if let Err(e) = check(offp, 8, true) { return e; } }
    if file::poll(&fo) & POLLOUT == 0 {
        if fo.lock().flags & O_NONBLOCK != 0 { return EAGAIN; }
        proc::block_current(tf, Block::Files(vec![(fo, POLLOUT)], 0));
        return 0;
    }
    let mut buf = vec![0u8; count.min(256 * 1024) as usize];
    let saved = fi.lock().offset;
    if offp != 0 {
        if !seekable(&fi) { return ESPIPE; }
        match get::<i64>(offp) { Ok(o) if o < 0 => return EINVAL, Ok(o) => { let mut g = fi.lock(); (g.offset, g.busy) = (o as u64, true); } Err(e) => return e }
    }
    let home = || if offp != 0 { let mut g = fi.lock(); (g.offset, g.busy) = (saved, false); };
    let n = match file::read(&fi, &mut buf) {
        Io::Done(n) if n < 0 => { home(); return n; }
        Io::Done(n) => n as usize,
        Io::Block(b) => { home(); proc::block_current(tf, b); return 0; }
    };
    let w = match file::write(&fo, &buf[..n]) { Io::Done(w) => w, Io::Block(_) => 0 };
    let w = if w < 0 { home(); return sigpipe(w); } else { w as usize };
    if w < n && seekable(&fi) { fi.lock().offset -= (n - w) as u64; }
    if offp != 0 { let end = fi.lock().offset; let _ = put(offp, end as i64); home(); }
    crate::cgroup::pay();
    w as i64
}

/// Read from or write to an open file at `at`, its own position untouched.
fn at_offset<R>(f: &FileRef, at: u64, io: impl FnOnce(&FileRef) -> R) -> (R, u64) {
    let saved = { let mut g = f.lock(); g.busy = true; core::mem::replace(&mut g.offset, at) };
    let r = io(f);
    let end = { let mut g = f.lock(); g.busy = false; core::mem::replace(&mut g.offset, saved) };
    (r, end)
}

fn sys_copy_file_range(inp: u64, inoff: u64, out: u64, outoff: u64, len: u64, flags: u64) -> i64 {
    if flags != 0 { return EINVAL; }
    let (fi, fo) = match (get_fd(inp), get_fd(out)) { (Ok(a), Ok(b)) => (a, b), _ => return EBADF };
    let (Some(ni), Some(no)) = (file::node_of(&fi), file::node_of(&fo)) else { return EINVAL };
    if ni.is_dir() || no.is_dir() { return EISDIR; }
    let regular = |n: &Node| matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_));
    if !regular(&ni) || !regular(&no) { return EINVAL; }
    if !file::may(&fi, false) || !file::may(&fo, true) || fo.lock().flags & O_APPEND != 0 { return EBADF; }
    if vfs::fixed(&no, vfs::FL_IMMUTABLE).is_err() { return EPERM; }
    if crate::mm::swap::is_area(&ni) || crate::mm::swap::is_area(&no) { return -26; }
    let place = |f: &FileRef, p: u64| if p == 0 { Ok(f.lock().offset) } else { get::<i64>(p).and_then(|o| if o < 0 { Err(EINVAL) } else { Ok(o as u64) }) };
    let (mut from, mut to) = match (place(&fi, inoff), place(&fo, outoff)) { (Ok(a), Ok(b)) => (a, b), (Err(e), _) | (_, Err(e)) => return e };
    if from.checked_add(len).is_none_or(|e| e > i64::MAX as u64) || to.checked_add(len).is_none_or(|e| e > i64::MAX as u64) { if from.checked_add(len).is_none() || to.checked_add(len).is_none() { return -75; } if to >= i64::MAX as u64 & !4095 { return -27; } }
    let len = len.min(1 << 30);
    if Arc::ptr_eq(&ni, &no) && from < to.saturating_add(len) && to < from.saturating_add(len) { return EINVAL; }
    let mut buf = vec![0u8; len.min(256 << 10) as usize];
    let mut done = 0u64;
    while done < len {
        let n = ((len - done) as usize).min(buf.len());
        let (r, _) = at_offset(&fi, from, |f| file::read(f, &mut buf[..n]));
        let n = match r { Io::Done(n) if n > 0 => n as usize, Io::Done(n) if n < 0 && done == 0 => return n, _ => break };
        let (w, _) = at_offset(&fo, to, |f| file::write(f, &buf[..n]));
        let w = match w { Io::Done(w) if w > 0 => w as u64, Io::Done(w) if w < 0 && done == 0 => return w, _ => break };
        from += w; to += w; done += w;
        if w < n as u64 || proc::with_current(|p| p.kill.is_some()) { break; }
        crate::arch::smp::breathe();
    }
    if inoff == 0 { fi.lock().offset = from; } else if let Err(e) = put(inoff, from) { return e; }
    if outoff == 0 { fo.lock().offset = to; } else if let Err(e) = put(outoff, to) { return e; }
    done as i64
}

/// A pipe at one end: data moves without passing through the program.
pub fn sys_splice(tf: &mut TrapFrame, inp: u64, inoff: u64, out: u64, outoff: u64, len: u64, flags: u32) -> i64 {
    let (fi, fo) = match (get_fd(inp), get_fd(out)) { (Ok(a), Ok(b)) => (a, b), _ => return EBADF };
    if len == 0 { return 0; }
    let pipe = |f: &FileRef| match &f.lock().kind { FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => Some(p.clone()), _ => None };
    let (pi, po) = (pipe(&fi), pipe(&fo));
    if pi.is_none() && po.is_none() { return EINVAL; }
    if pi.is_some() && inoff != 0 || po.is_some() && outoff != 0 { return ESPIPE; }
    if let (Some(a), Some(b)) = (&pi, &po) { if Arc::ptr_eq(a, b) { return EINVAL; } }
    if !file::may(&fi, false) || !file::may(&fo, true) { return EBADF; }
    if file::node_of(&fi).is_some_and(|n| n.is_dir()) { return EINVAL; }
    let ao = fo.lock().flags;
    if po.is_none() && ao & O_APPEND != 0 { return EINVAL; }
    if file::poll(&fo) & (POLLOUT | 0x18) == 0 {
        if flags & 2 != 0 || ao & O_NONBLOCK != 0 { return EAGAIN; }
        proc::block_current(tf, Block::Files(vec![(fo, POLLOUT)], 0));
        return 0;
    }
    if let Some(p) = &po { if p.lock().readers == 0 { return sigpipe(EPIPE); } }
    let room = po.as_ref().map_or(usize::MAX, |p| { let g = p.lock(); g.cap.saturating_sub(g.buf.len()) });
    let mut buf = vec![0u8; (len as usize).min(1 << 20).min(room.max(1))];
    let at = if inoff != 0 { match get::<i64>(inoff) { Ok(o) if o >= 0 => Some(o as u64), Ok(_) => return EINVAL, Err(e) => return e } } else { None };
    let to = if outoff != 0 { match get::<i64>(outoff) { Ok(o) if o >= 0 => Some(o as u64), Ok(_) => return EINVAL, Err(e) => return e } } else { None };
    if flags & 2 != 0 && pi.as_ref().is_some_and(|p| { let g = p.lock(); g.buf.is_empty() && g.writers > 0 }) { return EAGAIN; }
    let r = match at { Some(o) => at_offset(&fi, o, |f| file::read(f, &mut buf)).0, None => file::read(&fi, &mut buf) };
    let n = match r { Io::Done(n) if n <= 0 => return n, Io::Done(n) => n as usize, Io::Block(b) => { proc::block_current(tf, b); return 0; } };
    let w = match to { Some(o) => at_offset(&fo, o, |f| file::write(f, &buf[..n])).0, None => file::write(&fo, &buf[..n]) };
    let w = match w { Io::Done(w) => w, Io::Block(_) => EAGAIN };
    // what was not taken goes back
    let took = w.max(0) as usize;
    if took < n {
        if let Some(p) = &pi { let mut g = p.lock(); g.buf.put_back(&buf[took..n]); }
        else if at.is_none() && seekable(&fi) { fi.lock().offset -= (n - took) as u64; }
    }
    if w < 0 { return sigpipe(w); }
    if let Some(o) = at { let _ = put(inoff, o + w as u64); }
    if let Some(o) = to { let _ = put(outoff, o + w as u64); }
    w
}

/// Copy what is in one pipe to another one, and leave it there.
pub fn sys_tee(tf: &mut TrapFrame, inp: u64, out: u64, len: u64, flags: u32) -> i64 {
    let (fi, fo) = match (get_fd(inp), get_fd(out)) { (Ok(a), Ok(b)) => (a, b), _ => return EBADF };
    if len == 0 { return 0; }
    let (FileKind::PipeRead(pi) | FileKind::PipeBoth(pi)) = fi.lock().kind.clone() else { return EINVAL };
    let (FileKind::PipeWrite(po) | FileKind::PipeBoth(po)) = fo.lock().kind.clone() else { return EINVAL };
    if Arc::ptr_eq(&pi, &po) { return EINVAL; }
    let data: Vec<u8> = { let g = pi.lock(); if g.buf.is_empty() && g.writers == 0 { return 0; } g.buf.peek((len as usize).min(g.buf.len())) };
    let wait = |tf: &mut TrapFrame, b| { if flags & 2 != 0 { return EAGAIN; } proc::block_current(tf, b); 0 };
    if data.is_empty() { return wait(tf, Block::PipeRead(pi)); }
    let mut g = po.lock();
    if g.readers == 0 { drop(g); return sigpipe(EPIPE); }
    let n = data.len().min(g.cap.saturating_sub(g.buf.len()));
    if n == 0 { drop(g); return wait(tf, Block::PipeWrite(po)); }
    if !g.buf.extend(&data[..n]) { return ENOMEM; }
    n as i64
}

pub fn sys_vmsplice(tf: &mut TrapFrame, fd: u64, iov: u64, n: u64, flags: u32) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if flags & !15 != 0 { return EINVAL; }
    if flags & 2 != 0 && file::poll(&f) & (POLLIN | POLLOUT | POLLHUP | POLLERR) == 0 && file::poll(&f) == 0 { return EAGAIN; }
    let reads = match &f.lock().kind { FileKind::PipeRead(_) => true, FileKind::PipeWrite(_) | FileKind::PipeBoth(_) => false, _ => return EBADF };
    if reads { sys_readv(tf, fd, iov, n, -1) } else { sys_writev(tf, fd, iov, n, -1) }
}

fn sys_lseek(fd: u64, off: i64, whence: u32) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let told = fuse::of(&f).map(|n| { if whence > 1 { fuse::fresh(&n); } n.size() as i64 });
    let mut g = f.lock();
    let size: Result<i64, i64> = match &g.kind {
        FileKind::Node(n) => match &n.inner.lock().kind {
            Kind::File(d) => Ok(told.unwrap_or(d.len() as i64)),
            Kind::Shm(o) => Ok(told.unwrap_or(o.size() as i64)),
            Kind::Dir(_) => Ok(0),
            Kind::Dev(Device::Fb) => Ok(crate::drivers::fbdev::info().map(|i| (i.pitch * i.height) as i64).unwrap_or(0)),
            Kind::Dev(Device::Blk(b)) => Ok(crate::drivers::block::size(*b as usize) as i64),
            Kind::Dev(Device::BootFile(i)) => Ok(crate::fs::persist::boot_file(*i).len() as i64),
            Kind::Dev(Device::Usb(..)) => if whence < 2 { Ok(0) } else { Err(EINVAL) },
            Kind::Dev(_) => Err(0),
            _ => Ok(0),
        },
        FileKind::Snapshot(d) => Ok(d.len() as i64),
        FileKind::Mem(_) if whence < 2 => Ok(0),
        // a dma-buf has a size and nothing to read: Mesa asks with SEEK_END
        FileKind::Dev(d) => d.size().map(|s| s as i64).ok_or(ESPIPE),
        _ => Err(ESPIPE),
    };
    // /dev/kmsg: the first message, the next one to come, the first since the last clearing
    if matches!(&g.kind, FileKind::Node(n) if matches!(n.inner.lock().kind, Kind::Dev(Device::Kmsg))) {
        if off != 0 { return ESPIPE; }
        g.offset = match whence { 0 => 0, 2 => crate::log::end(), 3 => crate::log::cleared(), _ => return EINVAL };
        return 0;
    }
    let size = match size { Ok(s) => s, Err(e) => return e };
    let new = match whence { 0 => off, 1 => match (g.offset as i64).checked_add(off) { Some(o) => o, None => return EINVAL }, 2 => match size.checked_add(off) { Some(o) => o, None => return EINVAL },
        // (where something is, where nothing is)
        3 | 4 if off < 0 || off >= size => return -6,
        3 | 4 => match &g.kind {
            FileKind::Node(n) if told.is_none() => { vfs::ensure(n); let there = crate::fs::diskroot::written(n, off as u64); match &n.inner.lock().kind {
                Kind::File(d) => match (off as usize / 4096..d.len().div_ceil(4096)).find(|i| d[i * 4096..(i * 4096 + 4096).min(d.len())].iter().all(|b| *b == 0) == (whence == 4)) {
                    Some(i) => (i as i64 * 4096).max(off), None if whence == 4 => size, None => return -6 },
                Kind::Shm(o) => match o.next_of(off as u64, whence == 4, there.as_deref()) { Some(p) => p as i64, None if whence == 4 => size, None => return -6 },
                _ => if whence == 3 { off } else { size },
            } }
            _ => if whence == 3 { off } else { size },
        },
        _ => return EINVAL };
    if new < 0 { return EINVAL; }
    g.offset = new as u64;
    new
}

/// fsync, fdatasync, sync: what was written is on its disk when the call
/// returns. The disk is waited for without the kernel, and a lot is written in
/// pieces: the call comes back until all is done (`Process::saving` remembers
/// what for). One that has gone on for ten seconds writes the rest at once:
/// another program may be adding all the time.
fn save(tf: &mut TrapFrame, n: Option<&alloc::sync::Arc<vfs::Node>>, data: bool) -> Option<i64> {
    use crate::fs::diskroot;
    let key = n.map_or(1, |n| alloc::sync::Arc::as_ptr(n) as usize);
    let vol = n.map_or(0, |n| n.inner.lock().vol);
    let t0 = crate::arch::pit::uptime_us();
    let now = (t0 / 1000).max(1);
    let (since, mut number) = proc::with_current(|p| { if p.saving.0 != key { p.saving = (key, now, 0); } (p.saving.1, p.saving.2) });
    let r = loop {
        // (the number of a commit, or what the disk calls these pages)
        const PAGES: u64 = 1 << 63;
        if data && number == 0 { if let Some(t) = n.and_then(diskroot::contents) { number = t | PAGES; proc::with_current(|p| p.saving.2 = number); } }
        let wait = if number & PAGES != 0 {
            match diskroot::settled(vol, number & !PAGES) { Some(ok) => break if ok { 0 } else { -5 }, None => true }
        } else if number != 0 {
            match diskroot::landed(vol, number) { Some(r) => break r, None => true }
        } else if diskroot::busy(vol) { true }
        else if now - since.min(now) < 10_000 && diskroot::piece(n) { false }
        else {
            match diskroot::begin(n) { Ok(0) => break 0, Ok(k) => number = k, Err(e) => break e }
            proc::with_current(|p| p.saving.2 = number);
            true
        };
        // a fast disk is ready before another program has run
        if wait && crate::arch::pit::uptime_us() - t0 < 300 { crate::arch::smp::away(20); continue; }
        // (after a piece whoever waits for the kernel gets it, in the order they
        // came; those who wait for this processor get that, from time to time)
        if !wait && crate::arch::pit::uptime_us() - t0 < 3000 { crate::arch::smp::away(1); continue; }
        let pause = if !wait { 1000 } else if now.saturating_sub(since) < 4 { 100_000 } else { 500_000 };
        proc::block_current(tf, proc::Block::Until(crate::arch::pit::uptime_ns() + pause));
        return None;
    };
    proc::with_current(|p| p.saving = (0, 0, 0));
    Some(r)
}

fn sys_sync(tf: &mut TrapFrame) -> i64 {
    if proc::with_current(|p| p.saving.0 != 1) && crate::kthread::can_sleep() { crate::fs::volume::sync_gently(); }
    if crate::fs::diskroot::mounted() {
        if proc::with_current(|p| p.saving.0 != 1) { crate::fs::diskroot::idle(); }
        return save(tf, None, false).unwrap_or(0);
    }
    crate::fs::persist::sync(false)
}

pub(super) fn sys_fsync(tf: &mut TrapFrame, f: &file::FileRef, data: bool) -> i64 {
    let Some(n) = file::node_of(f) else { return EINVAL }; // a pipe, a socket
    if matches!(&n.inner.lock().kind, Kind::Dev(d) if !matches!(d, vfs::Device::Blk(_))) { return EINVAL; }
    let (vol, on_disk, blk) = { let g = n.inner.lock(); (g.vol, g.on_disk, match &g.kind { Kind::Dev(vfs::Device::Blk(b)) => Some(*b as usize), _ => None }) };
    if let Some(b) = blk { return if crate::drivers::block::settle(b) { 0 } else { -5 }; }
    if fuse::is(vol) { return fuse::fsync(&n, false); }
    if on_disk { return save(tf, Some(&n), data).unwrap_or(0); }
    if vol == crate::fs::overlay::OVERLAY { return crate::fs::persist::sync(false); }
    if vol != 0 { return if crate::kthread::can_sleep() { crate::fs::volume::flush_gently(vol) } else { crate::fs::volume::flush(vol) }; }
    0
}

fn sys_truncate(tf: &mut TrapFrame, p: u64, len: i64) -> i64 {
    let mut at = match upath_at(AT_FDCWD, p, true) { Ok(x) => x, Err(e) => return e };
    let n = match at.node() { Ok(n) => n, Err(e) => return e };
    if n.is_dir() { return EISDIR; }
    if crate::mm::swap::is_area(&n) { return -26; }
    if let Err(e) = at.check_rw() { return e; }
    let (uid, gid) = creds();
    if !vfs::access(&n, uid, gid, 2) { return EACCES; }
    if let Err(e) = landlock::file(&at, landlock::TRUNCATE) { return e; }
    if proc::has_program(&n) { return -26; }
    if vfs::fixed(&n, vfs::FL_APPEND).is_err() { return EPERM; }
    if n.watch.load(Relaxed) & notify::LEASED != 0 { match crate::fs::owner::before(&n, true, true) { Ok(()) => {} Err(None) => return EAGAIN, Err(Some(b)) => { proc::block_current(tf, b); return 0; } } }
    let n = match at.node_w(len == 0) { Ok(n) => n, Err(e) => return e };
    let r = truncate_node(&n, len);
    if r == 0 { let e = at.entry().ok(); notify::attributes(&n, e.as_ref().map(|e| &e.0), e.as_ref().map_or("", |e| &e.1), notify::MODIFY); }
    r
}

fn truncate_node(n: &Node, len: i64) -> i64 {
    if len < 0 { return EINVAL; }
    if fuse::holds(n) { return fuse::truncate(n, len as u64); }
    vfs::written(n);
    if len == 0 { n.inner.lock().loaded = true; } else { vfs::ensure(n); }
    let size = match &n.inner.lock().kind { Kind::File(d) => d.len() as i64, Kind::Shm(o) => o.size() as i64, _ => i64::MAX };
    if len > size && file::too_large(len as u64) { return -27; }
    // (where there are holes they take nothing yet)
    let (vol, holes) = { let g = n.inner.lock(); (g.vol, g.on_disk) };
    if len > size && vol != 0 && !holes && len as u64 > crate::fs::volume::largest(vol) { return -27; }
    if len > size && vol != 0 && !holes { match crate::fs::room::grow(n, None, (len - size) as u64) { Ok(l) if l == (len - size) as u64 => {} Ok(_) => return -28, Err(e) => return e } }
    let mut g = n.inner.lock();
    if !crate::fs::volume::unpage(&mut g) { return -12; }
    // (a large hole takes no memory in pages)
    if holes && len >= size + 4096 && crate::fs::diskroot::has_flags(vol) { crate::fs::diskroot::make_paged(&mut g); }
    if vol == 0 && !holes && len > size + (1 << 20) { if let Some(o) = match &g.kind { Kind::File(d) => crate::mm::shm::ShmObj::from_bytes(d), _ => None } { g.kind = Kind::Shm(Arc::new(o)); } }
    match &mut g.kind {
        Kind::File(d) => { let from = d.len().min(len as usize); if !vfs::grow(d, len as usize) { return -28; } d.truncate(len as usize); g.t.m = vfs::stamp(); g.mark(from); 0 }
        Kind::Shm(o) if len as u64 != o.size() && o.sealed(if (len as u64) < o.size() { crate::mm::shm::SEAL_SHRINK } else { crate::mm::shm::SEAL_GROW }) => EPERM,
        Kind::Shm(o) => { o.truncate(len as u64); g.t.m = vfs::stamp(); g.mark(len as usize); 0 }
        Kind::Dir(_) => EISDIR,
        _ => EINVAL,
    }
}

/// fallocate: storage is memory, so only the size matters: mode 0 grows
/// the file to off+len (memfd users such as xkbcommon rely on it).
fn sys_fallocate(fd: u64, mode: u32, off: i64, len: i64) -> i64 {
    let r = allocate(fd, mode, off, len);
    if r == 0 { if let Ok(f) = get_fd(fd) { notify::of(notify::MODIFY, &f); } }
    r
}
fn allocate(fd: u64, mode: u32, off: i64, len: i64) -> i64 {
    if off < 0 || len <= 0 { return EINVAL; }
    if off.checked_add(len).is_none() { return -27; } // EFBIG
    let f = match get_fd_for(fd, true) { Ok(f) => f, Err(e) => return e };
    let Some(n) = file::node_of(&f) else { return -19 };
    if fuse::holds(&n) { return fuse::fallocate(&n, mode, off as u64, len as u64); }
    if vfs::fixed(&n, vfs::FL_IMMUTABLE | if mode & !1 != 0 { vfs::FL_APPEND } else { 0 }).is_err() { return EPERM; }
    if crate::mm::swap::is_area(&n) { return -26; }
    // 1 keep the size, 2 punch a hole (only with 1), 8 take the range out, 0x10
    // zero it, 0x20 put one in, 0x40 let nobody share it (nobody does)
    let mode = mode & !0x40;
    if mode & !0x3b != 0 || mode & 3 == 2 || mode & 0x12 == 0x12 { return -95; }
    if mode & 0x28 != 0 && mode & (mode - 1) != 0 { return EINVAL; }
    if mode & 0x3a != 0 || len >= 4096 && { let g = n.inner.lock(); g.on_disk && crate::fs::diskroot::has_flags(g.vol) } { vfs::ensure(&n); in_pages(&n); }
    if mode & 0x28 != 0 { return shift(&n, off as u64, len as u64, mode == 8); }
    if mode & 0x12 != 0 {
        let r = clear(&n, off as u64, len as u64, mode & 0x10 != 0);
        if r < 0 { return r; }
    }
    let end = off.saturating_add(len);
    let promise = || { let mut g = n.inner.lock(); if let Kind::Shm(o) = &g.kind { o.promise(off as u64, end as u64); g.mark(off as usize); } };
    if mode & 2 == 0 { promise(); }
    if mode & 1 != 0 { return 0; }
    let cur = match &n.inner.lock().kind { Kind::File(d) => d.len() as i64, Kind::Shm(o) => o.size() as i64, Kind::Dir(_) => return EISDIR, _ => return -19 };
    if end <= cur { return 0; }
    match crate::fs::room::grow(&n, None, (end - cur) as u64) { Ok(l) if l == (end - cur) as u64 => { let r = truncate_node(&n, end); if r == 0 { promise(); } r } Ok(_) => -28, Err(e) => e }
}

/// Nothing but zeros in [off, off + len), and (`!room`) no room taken by them.
fn clear(n: &Arc<Node>, off: u64, len: u64, room: bool) -> i64 {
    let mut g = n.inner.lock();
    let g = &mut *g;
    match &mut g.kind {
        Kind::File(d) => { let (a, b) = ((off as usize).min(d.len()), (off.saturating_add(len) as usize).min(d.len())); d[a..b].fill(0); g.t.m = vfs::stamp(); g.mark(a); }
        Kind::Shm(o) if o.sealed(crate::mm::shm::SEAL_WRITE | crate::mm::shm::SEAL_FUTURE_WRITE) => return EPERM,
        Kind::Shm(o) => { if !o.zero(off, len) || room && !o.is_paged() && !o.fill(off, len) { return EIO; } g.t.m = vfs::stamp(); g.mark(off as usize); }
        Kind::Dir(_) => return EISDIR,
        _ => return -19,
    }
    0
}
/// Can a file have holes that take no room (for a loop device)?
pub fn holey(n: &Arc<Node>) -> bool { let g = n.inner.lock(); matches!(g.kind, Kind::File(_) | Kind::Shm(_)) && (!g.on_disk || crate::fs::diskroot::has_flags(g.vol)) }
/// A hole in a file.
pub fn punch(n: &Arc<Node>, off: u64, len: u64) -> i64 { vfs::ensure(n); in_pages(n); clear(n, off, len, false) }

/// A file whose room is counted: in pages, not in one piece.
fn in_pages(n: &Arc<Node>) {
    let mut g = n.inner.lock();
    if g.on_disk { if crate::fs::diskroot::has_flags(g.vol) { crate::fs::diskroot::make_paged(&mut g); } return; }
    if g.vol != 0 { return; }
    if let Some(o) = match &g.kind { Kind::File(d) => crate::mm::shm::ShmObj::from_bytes(d), _ => None } { g.kind = Kind::Shm(Arc::new(o)); }
}

/// fallocate: what is behind [off, off + len) moves there (`out`), or gives
/// room for as much at `off`.
fn shift(n: &Arc<Node>, off: u64, len: u64, out: bool) -> i64 {
    let size = n.size();
    if off % 4096 != 0 || len % 4096 != 0 || off + if out { len } else { 0 } >= size { return EINVAL; }
    let o = {
        let mut g = n.inner.lock();
        if let Kind::File(d) = &mut g.kind {
            if out { d.drain(off as usize..(off + len) as usize); } else { d.splice(off as usize..off as usize, core::iter::repeat_n(0, len as usize)); }
            g.t.m = vfs::stamp();
            g.mark(off as usize);
            return 0;
        }
        match &g.kind { Kind::Shm(o) => o.clone(), Kind::Dir(_) => return EISDIR, _ => return -19 }
    };
    if o.sealed(crate::mm::shm::SEAL_WRITE | crate::mm::shm::SEAL_FUTURE_WRITE | if out { crate::mm::shm::SEAL_SHRINK } else { crate::mm::shm::SEAL_GROW }) { return EPERM; }
    if !out { let r = truncate_node(n, (size + len) as i64); if r < 0 { return r; } }
    let mut b = vec![0u8; 4096];
    let (count, first) = ((size - if out { off + len } else { off }).div_ceil(4096), off / 4096);
    for i in 0..count {
        let (from, to) = if out { ((first + i) * 4096 + len, (first + i) * 4096) } else { ((first + count - 1 - i) * 4096, (first + count - 1 - i) * 4096 + len) };
        b.fill(0);
        let k = o.read(from, &mut b);
        if b.iter().all(|x| *x == 0) { if !o.zero(to, 4096) { return -5; } } else if o.write(to, &b[..k]) < k { return -28; }
        if i % 32 == 31 { if ending() { return EINTR; } crate::arch::smp::breathe(); }
    }
    if out { truncate_node(n, (size - len) as i64) } else { if !o.zero(off, len) { return -5; } let mut g = n.inner.lock(); g.t.m = vfs::stamp(); g.mark(off as usize); 0 }
}

fn sys_ftruncate(fd: u64, len: i64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if !file::may(&f, true) { return EINVAL; }
    if f.lock().denied & landlock::TRUNCATE != 0 { return EACCES; }
    match file::node_of(&f) { Some(n) if crate::mm::swap::is_area(&n) => -26, Some(n) if vfs::fixed(&n, vfs::FL_APPEND).is_err() => EPERM, Some(n) => { let r = truncate_node(&n, len); if r == 0 { notify::of(notify::MODIFY, &f); } r } None => EINVAL }
}

// ------------------------------------------------------------ descriptors

fn sys_pipe(out: u64, flags: u32) -> i64 {
    // (O_DIRECT, packets, is taken for a plain pipe)
    if flags & !(O_NONBLOCK | O_CLOEXEC | file::O_DIRECT) != 0 { return EINVAL; }
    if let Err(e) = check(out, 8, true) { return e; }
    let (r, w) = file::new_pipe();
    if flags & O_NONBLOCK != 0 { r.lock().flags |= O_NONBLOCK; w.lock().flags |= O_NONBLOCK; }
    let cloexec = flags & O_CLOEXEC != 0;
    let rfd = alloc_fd(r, cloexec);
    if rfd < 0 { return rfd; }
    let wfd = alloc_fd(w, cloexec);
    if wfd < 0 { close_fd(rfd as u64); return wfd; }
    let _ = put(out, [rfd as i32, wfd as i32]);
    0
}

fn sys_dup3(old: u64, new: u64, flags: u32, dup2: bool) -> i64 {
    if flags & !O_CLOEXEC != 0 || old == new && !dup2 { return EINVAL; }
    let f = match get_fd_path(old) { Ok(f) => f, Err(e) => return e };
    if new as usize >= proc::with_current(|p| p.nofile.0) { return EBADF; }
    if old == new { return new as i64; }
    let files = proc::with_current(|p| p.files.clone());
    let prev = {
        let mut g = files.lock();
        while g.fds.len() <= new as usize { g.fds.push(None); g.cloexec.push(false); }
        g.cloexec[new as usize] = flags & O_CLOEXEC != 0;
        g.fds[new as usize].replace(f)
    };
    drop(prev);
    new as i64
}

fn sys_fcntl(tf: &mut TrapFrame, fd: u64, cmd: u32, arg: u64) -> i64 {
    // the descriptor itself, not the file: also with O_PATH
    let f = match if matches!(cmd, 0..=3 | 1030) { get_fd_path(fd) } else { get_fd(fd) } { Ok(f) => f, Err(e) => return e };
    let files = proc::with_current(|p| p.files.clone());
    match cmd {
        0 => alloc_fd_from(f, false, arg as usize),
        1030 => alloc_fd_from(f, true, arg as usize),
        1 => files.lock().cloexec.get(fd as usize).map(|&c| c as i64).unwrap_or(0),
        2 => { if let Some(c) = files.lock().cloexec.get_mut(fd as usize) { *c = arg & 1 != 0; } 0 }
        3 => (f.lock().flags & !O_CREAT) as i64,
        4 => {
            if arg as u32 & O_APPEND == 0 && f.lock().flags & O_APPEND != 0 && file::node_of(&f).is_some_and(|n| vfs::fixed(&n, vfs::FL_APPEND).is_err()) { return EPERM; }
            let mut g = f.lock();
            let had = g.flags & O_ASYNC != 0;
            if arg as u32 & file::O_NOATIME != 0 && g.flags & file::O_NOATIME == 0 {
                if let FileKind::Node(n) = &g.kind { let (o, w) = { let n = n.inner.lock(); (n.uid, n.gid) }; if !owner_or(o, w, CAP_FOWNER) { return EPERM; } }
            }
            let keep = O_ACCMODE | O_PATH | O_DIRECTORY;
            g.flags = (g.flags & keep) | (arg as u32 & (O_NONBLOCK | O_APPEND | O_ASYNC | file::O_DIRECT | 0o1000000));
            let is = g.flags & O_ASYNC != 0;
            drop(g);
            if is != had { crate::fs::owner::asynchronous(&f, fd as i32, is); }
            0
        }
        5 | 6 | 7 | 36 | 37 | 38 => super::lock::fcntl(tf, &f, cmd, arg),
        8 => crate::fs::owner::set_owner(&f, arg as i32),
        9 => crate::fs::owner::get_owner(&f),
        10 => crate::fs::owner::set_signal(&f, arg),
        11 => crate::fs::owner::get_signal(&f),
        15 => match get::<[i32; 2]>(arg) { Ok([kind, who]) => crate::fs::owner::set_owner_ex(&f, kind, who), Err(e) => e },
        16 => { let o = crate::fs::owner::get_owner_ex(&f); put(arg, [o.0, o.1]).map_or_else(|e| e, |_| 0) }
        1024 => crate::fs::owner::lease(&f, fd as i32, arg as u32),
        1025 => crate::fs::owner::leased(&f),
        1026 => { // F_NOTIFY
            let Some(n) = file::node_of(&f).filter(|n| n.is_dir()) else { return ENOTDIR };
            crate::fs::owner::by_default(&f);
            notify::directory(&f, fd as i32, &n, arg as u32)
        }
        1031 | 1032 => { // F_SETPIPE_SZ, F_GETPIPE_SZ
            let (FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p)) = f.lock().kind.clone() else { return EBADF };
            let mut g = p.lock();
            if cmd == 1031 {
                let want = arg as u32 as usize;
                if want > 1 << 31 { return EINVAL; }
                let size = want.max(4096).next_power_of_two();
                if size as i64 > crate::sysctl::knobs::PIPE_MAX.get() && size > g.cap && !capable(cred::CAP_SYS_RESOURCE) { return EPERM; }
                if size < g.buf.len() { return EBUSY; }
                g.cap = size;
            }
            g.cap as i64
        }
        // F_ADD_SEALS, F_GET_SEALS: of memfds only
        1033 | 1034 => {
            let Some(n) = file::node_of(&f) else { return EINVAL };
            let o = match &n.inner.lock().kind { Kind::Shm(o) => o.clone(), _ => return EINVAL };
            let now = o.seals.load(core::sync::atomic::Ordering::Relaxed);
            if now & crate::mm::shm::NO_SEALS != 0 { return EINVAL; }
            if cmd == 1034 { return now as i64; }
            let add = arg as u32;
            if !file::may(&f, true) { return EPERM; }
            if add & !0x3f != 0 { return EINVAL; }
            if now & crate::mm::shm::SEAL_SEAL != 0 { return EPERM; }
            // somebody could still write through a mapping
            if add & crate::mm::shm::SEAL_WRITE != 0 && crate::mm::paging::mapped_writable(&o) { return EBUSY; }
            o.seals.fetch_or(add, core::sync::atomic::Ordering::Relaxed);
            0
        }
        _ => EINVAL,
    }
}

fn sys_ioctl(tf: &mut TrapFrame, fd: u64, req: u32, arg: u64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if f.lock().denied & landlock::IOCTL_DEV != 0 && !landlock::common(req) { return EACCES; }
    // generic
    match req {
        0x5421 => { // FIONBIO
            let on = match get::<i32>(arg) { Ok(v) => v != 0, Err(e) => return e };
            let mut g = f.lock();
            if on { g.flags |= O_NONBLOCK; } else { g.flags &= !O_NONBLOCK; }
            return 0;
        }
        // FIOASYNC: SIGIO is only a hint next to poll, and never sent here.
        // nginx sets it on the pipe to its workers and gives up if it cannot
        0x5452 => { // FIOASYNC
            let on = match get::<i32>(arg) { Ok(v) => v != 0, Err(e) => return e };
            { let mut g = f.lock(); g.flags = g.flags & !O_ASYNC | if on { O_ASYNC } else { 0 }; }
            crate::fs::owner::asynchronous(&f, fd as i32, on);
            return 0;
        }
        // FIOSETOWN, SIOCSPGRP, FIOGETOWN, SIOCGPGRP
        0x8901 | 0x8902 if matches!(f.lock().kind, FileKind::Socket(_)) => return match get::<i32>(arg) { Ok(v) => crate::fs::owner::set_owner(&f, v), Err(e) => e },
        0x8903 | 0x8904 if matches!(f.lock().kind, FileKind::Socket(_)) => return put(arg, crate::fs::owner::get_owner(&f) as i32).map_or_else(|e| e, |_| 0),
        0x5451 | 0x5450 => {
            let files = proc::with_current(|p| p.files.clone());
            if let Some(c) = files.lock().cloexec.get_mut(fd as usize) { *c = req == 0x5451; }
            return 0;
        }
        0x8008_6601 | 0x8004_6601 | 0x4008_6602 | 0x4004_6602 | 0x801c_581f | 0x401c_5820 => return attributes(&f, req, arg),
        0xc020_660b => return fiemap(&f, arg),
        // FICLONE, FICLONERANGE: blocks belong to one file only here
        0x4004_9409 | 0x4020_940d if file::node_of(&f).is_some_and(|n| matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_))) => return EOPNOTSUPP,
        0xc018_5879 => { // FITRIM: from, length, least
            if !capable(crate::proc::cred::CAP_SYS_ADMIN) { return EPERM; }
            let [from, len, least] = match get::<[u64; 3]>(arg) { Ok(v) => v, Err(e) => return e };
            let Some(n) = file::node_of(&f) else { return ENOTTY };
            let vol = { let g = n.inner.lock(); if !g.on_disk { return ENOTTY; } g.vol };
            if len < 512 { return EINVAL; }
            let r = crate::fs::diskroot::give_back(vol, from, from.saturating_add(len), least);
            if r < 0 { return r; }
            return match put(arg + 8, r as u64) { Ok(()) => 0, Err(e) => e };
        }
        0x4008_6610 => { // EXT4_IOC_RESIZE_FS: the file system this file is on
            if !is_root() { return EPERM; }
            let to = match get::<u64>(arg) { Ok(v) => v, Err(e) => return e };
            let Some(n) = file::node_of(&f) else { return ENOTTY };
            let vol = n.inner.lock().vol;
            return crate::fs::diskroot::grow(vol, to);
        }
        _ => {}
    }
    let sock = if let FileKind::Socket(s) = &f.lock().kind { Some(s.clone()) } else { None };
    if let Some(s) = sock {
        if req == 0x541B { return match put(arg, crate::net::socket::pending_bytes(&s) as i32) { Ok(()) => 0, Err(e) => e }; }
        if req == 0x5411 { return match put(arg, crate::net::socket::unsent_bytes(&s) as i32) { Ok(()) => 0, Err(e) => e }; }
        // SIOCATMARK: of streams only
        if req == 0x8905 { return if crate::net::socket::is_stream(&s) { put(arg, 0i32).map_or_else(|e| e, |_| 0) } else { ENOTTY }; }
        if req == 0x8912 { // SIOCGIFCONF
            let conf: [u64; 2] = match get(arg) { Ok(c) => c, Err(e) => return e };
            let len = conf[0] as i32 as usize;
            let data = crate::net::ioctl::ifconf();
            if conf[1] == 0 { let _ = put(arg, data.len() as i32); return 0; }
            let k = data.len().min(len) / crate::net::ioctl::IFREQ * crate::net::ioctl::IFREQ;
            if let Err(e) = put_bytes(conf[1], &data[..k]) { return e; }
            let _ = put(arg, k as i32);
            return 0;
        }
        if crate::net::ioctl::is_net_ioctl(req) {
            let sz = crate::net::ioctl::arg_size(req);
            let mut buf = match uslice(arg, sz) { Ok(s) => s.to_vec(), Err(e) => return e };
            if req == crate::net::ioctl::SIOCETHTOOL {
                let name = alloc::string::String::from_utf8_lossy(buf[..16].split(|c| *c == 0).next().unwrap_or(&[])).into_owned();
                let p = u64::from_le_bytes(buf[16..24].try_into().unwrap());
                let cmd = match uslice(p, 4) { Ok(s) => u32::from_le_bytes(s.try_into().unwrap()), Err(e) => return e };
                let given = if cmd == 0x4c { match uslice(p, 48) { Ok(s) => s.to_vec(), Err(e) => return e } } else { alloc::vec::Vec::new() };
                return match crate::net::sysfs::ethtool(&name, cmd, &given) { Ok(v) => match put_bytes(p, &v) { Ok(_) => 0, Err(e) => e }, Err(e) => e };
            }
            let dev = if req == crate::net::ioctl::SIOCADDRT || req == crate::net::ioctl::SIOCDELRT {
                let p = u64::from_le_bytes(buf[88..96].try_into().unwrap());
                if p != 0 { ustr(p).ok() } else { None }
            } else { None };
            let r = crate::net::ioctl::ioctl(req, &mut buf, super::net::net_uid(cred::CAP_NET_ADMIN), dev);
            if r == 0 { if let Err(e) = put_bytes(arg, &buf) { return e; } }
            return r;
        }
        return ENOTTY;
    }
    if req == 0x541B {
        // FIONREAD on every readable kind (Qt's file watcher needs it on
        // inotify, or it never drains the queue and spins at 100% CPU)
        let g = f.lock();
        let n: Option<usize> = match &g.kind {
            FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) => Some(p.lock().buf.len()),
            FileKind::Inotify(i) => Some(notify::pending(i)),
            FileKind::EventFd(_) | FileKind::TimerFd(_) => Some(8),
            FileKind::Snapshot(v) => Some(v.len().saturating_sub(g.offset as usize)),
            FileKind::Node(n) => {
                let dev = matches!(n.inner.lock().kind, Kind::Dev(_) | Kind::Dir(_) | Kind::Socket(_) | Kind::Fifo(_));
                if dev { None } else { Some(n.size().saturating_sub(g.offset) as usize) }
            }
            _ => None,
        };
        drop(g);
        if let Some(n) = n { return match put(arg, n.min(i32::MAX as usize) as i32) { Ok(()) => 0, Err(e) => e }; }
    }
    let obj = match &f.lock().kind { FileKind::Dev(d) => Some(d.clone()), _ => None };
    if let Some(d) = obj { return d.ioctl(req as u64, arg); }
    let dev = file::node_of(&f).and_then(|n| if let Kind::Dev(d) = n.inner.lock().kind { Some(d) } else { None });
    match dev {
        Some(d @ (Device::Console | Device::Vt(_))) => tty_ioctl(tf, d.vt().unwrap_or(0), req, arg),
        Some(Device::PtyM(i)) => pty_ioctl(tf, i, true, req, arg),
        Some(Device::Pts(i)) => pty_ioctl(tf, i, false, req, arg),
        Some(Device::Fb) => match req {
            0x4600 => match crate::drivers::fbdev::vscreeninfo() { Some(v) => match put_bytes(arg, &v) { Ok(()) => 0, Err(e) => e }, None => ENODEV },
            0x4602 => match crate::drivers::fbdev::fscreeninfo() { Some(v) => match put_bytes(arg, &v) { Ok(()) => 0, Err(e) => e }, None => ENODEV },
            0x4601 | 0x4606 | 0x4611 | 0x4604 | 0x4605 => 0,
            _ => ENOTTY,
        },
        Some(Device::GfxTest) => crate::drivers::gfxtest::ioctl(req as u64, arg),
        Some(Device::Snd(d)) => {
            let (key, nonblock, append) = { let g = f.lock(); (&*g as *const crate::fs::file::OpenFile as usize, g.flags & O_NONBLOCK != 0, g.flags & O_APPEND != 0) };
            match crate::drivers::sound::ioctl(d, key, req as u64, arg, nonblock, append) {
                crate::drivers::sound::Ioctl::Done(v) => v,
                crate::drivers::sound::Ioctl::Block(dl) => { proc::block_current(tf, proc::Block::Files(alloc::vec![(f.clone(), 4)], dl)); 0 }
            }
        }
        Some(Device::Usb(u, uid)) => {
            let (key, nonblock, write) = { let g = f.lock(); (&*g as *const crate::fs::file::OpenFile as usize, g.flags & O_NONBLOCK != 0, g.flags & O_ACCMODE != O_RDONLY) };
            match crate::drivers::xhci::usbfs_ioctl(u, uid, key, req as u32 as u64, arg, nonblock, write) {
                crate::drivers::xhci::UIoctl::Done(v) => v,
                crate::drivers::xhci::UIoctl::Block(dl) => { proc::block_current(tf, proc::Block::Files(alloc::vec![(f.clone(), 4)], dl)); 0 }
            }
        }
        Some(Device::Video(n)) => {
            let (key, nonblock) = { let g = f.lock(); (&*g as *const crate::fs::file::OpenFile as usize, g.flags & O_NONBLOCK != 0) };
            match crate::drivers::uvc::ioctl(n, key, req as u32 as u64, arg, nonblock) {
                crate::drivers::xhci::UIoctl::Done(v) => v,
                crate::drivers::xhci::UIoctl::Block(dl) => { proc::block_current(tf, proc::Block::Files(alloc::vec![(f.clone(), 1)], dl)); 0 }
            }
        }
        Some(Device::Random | Device::Urandom) => match req {
            0x8004_5200 => put(arg, 256i32).map_or_else(|e| e, |_| 0), // RNDGETENTCNT
            // RNDADDTOENTCNT, RNDADDENTROPY, RNDZAPENTCNT, RNDCLEARPOOL, RNDRESEEDCRNG
            0x4004_5201 | 0x4008_5203 | 0x5204 | 0x5206 | 0x5207 => {
                if !is_root() { return EPERM; }
                if req == 0x4008_5203 {
                    let [bits, len]: [i32; 2] = match get(arg) { Ok(v) => v, Err(e) => return e };
                    if bits < 0 || len < 0 { return EINVAL; }
                    match uslice(arg + 8, len.min(4096) as usize) { Ok(b) => { let _ = file::add_entropy(b); } Err(e) => return e }
                }
                0
            }
            _ => EINVAL,
        },
        Some(Device::Kbd) => match req { 0x4B44 => { let _ = put(arg, 0i32); 0 } 0x4B45 => 0, _ => ENOTTY },
        Some(Device::Input(i)) => match crate::drivers::input::ioctl(i as usize, req as u64, super::get::<u32>(arg).unwrap_or(0)) {
            Some((out, r)) => {
                if r >= 0 && !out.is_empty() && (req >> 30) & 2 != 0 { if let Err(e) = put_bytes(arg, &out) { return e; } }
                r
            }
            None => ENOTTY,
        },
        Some(Device::LoopControl) => crate::drivers::block::loops::control(req, arg),
        Some(Device::DmControl) => { if !is_root() { return EPERM; } crate::drivers::block::dm::ioctl(req, arg) }
        Some(Device::Blk(b)) => {
            let b = b as usize;
            if let Some(r) = crate::drivers::block::loops::ioctl(b, &f, req, arg) { return r; }
            let ss = crate::drivers::block::info(b).map(|i| i.ss).unwrap_or(512);
            let sz = crate::drivers::block::size(b);
            let r = match req {
                0x8008_1272 => put(arg, sz),                 // BLKGETSIZE64
                0x1260 => put(arg, sz / 512),                // BLKGETSIZE
                0x1268 | 0x127B => put(arg, ss as i32),      // BLKSSZGET, BLKPBSZGET
                0x8008_1270 => put(arg, ss as u64),          // BLKBSZGET
                0x4008_1271 => Ok(()),                       // BLKBSZSET
                0x127E => put(arg, crate::drivers::block::rotates(b) as u16), // BLKROTATIONAL
                0x1278 => put(arg, ss as u32),               // BLKIOMIN
                0x1279 | 0x127A | 0x127C => put(arg, 0u32),  // BLKIOOPT, BLKALIGNOFF, BLKDISCARDZEROES
                0x1263 | 0x1265 => put(arg, crate::drivers::block::ahead(b)), // BLKRAGET, BLKFRAGET
                0x1267 => put(arg, 256u16),                  // BLKSECTGET
                0x1262 | 0x1264 => { if !is_root() { return EACCES; } crate::drivers::block::set_ahead(b, arg); Ok(()) } // BLKRASET, BLKFRASET
                0x125D => { if !is_root() { return EACCES; } match get::<i32>(arg) { Ok(v) => { crate::drivers::block::protect(b, v != 0); Ok(()) } Err(e) => Err(e) } } // BLKROSET
                // BLKDISCARD, BLKSECDISCARD, BLKZEROOUT: start and length
                0x1277 | 0x127D | 0x127F => {
                    if !file::may(&f, true) { return EBADF; }
                    let [at, len]: [u64; 2] = match get(arg) { Ok(v) => v, Err(e) => return e };
                    if req == 0x127D { return EOPNOTSUPP; }
                    if at % 512 != 0 || len % 512 != 0 || len == 0 || at.checked_add(len).is_none_or(|e| e > sz) { return EINVAL; }
                    if req == 0x1277 { return crate::drivers::block::discard(b, at, len); }
                    let zero = vec![0u8; 256 << 10];
                    let mut k = 0;
                    while k < len {
                        let r = crate::drivers::block::write(b, at + k, &zero[..(len - k).min(256 << 10) as usize]);
                        if r <= 0 { return if r < 0 { r } else { EIO }; }
                        k += r as u64;
                        if ending() { return EINTR; }
                        crate::arch::smp::breathe();
                    }
                    Ok(())
                }
                0x125E => put(arg, crate::drivers::block::read_only(b) as i32), // BLKROGET
                0x5309 => return crate::drivers::block::cd::eject(b), // CDROMEJECT
                0x1261 => { crate::drivers::block::flush(b); Ok(()) } // BLKFLSBUF
                0x125F => { if !is_root() { return -1; } return crate::drivers::block::rescan(b); } // BLKRRPART
                0x1269 => { // BLKPG: struct { op, flags, datalen, *{ start, length, number } }
                    if !is_root() { return -13; }
                    let (op, data) = match get::<i32>(arg).and_then(|o| Ok((o, get::<u64>(arg + 16)?))) { Ok(v) => v, Err(e) => return e };
                    let ([start, len], num) = match get::<[i64; 2]>(data).and_then(|r| Ok((r, get::<i32>(data + 16)?))) { Ok(v) => v, Err(e) => return e };
                    if start < 0 || len < 0 || num <= 0 { return EINVAL; }
                    return crate::drivers::block::partition(b, op, num as u32, start as u64, len as u64);
                }
                0x4010_4601 => { // FreeTNU: an empty ext4 file system with this name (16 bytes)
                    if !is_root() { return EPERM; }
                    let name = match get::<[u8; 16]>(arg) { Ok(v) => v, Err(e) => return e };
                    if crate::drivers::block::read_only(b) { return -30; }
                    if crate::drivers::block::claimed(b) { return -16; }
                    let name = String::from_utf8_lossy(&name[..name.iter().position(|&c| c == 0).unwrap_or(16)]).into_owned();
                    return match crate::fs::ext2::mkfs(b, &name) { Ok(()) => 0, Err(e) => { crate::klog!("{}: mkfs: {}", crate::drivers::block::name(b), e); if e.contains("smaller") { -28 } else { -5 } } };
                }
                _ => return ENOTTY,
            };
            match r { Ok(()) => 0, Err(e) => e }
        }
        _ => ENOTTY,
    }
}

/// A background process may not change its terminal: SIGTTOU stops it, and
/// the call is made again when it is back in the foreground.
fn bg(tf: &mut TrapFrame, sid: u32, fg: u32) -> Result<(), i64> {
    match proc::background(sid, fg, crate::proc::signal::SIGTTOU) {
        Err(proc::RESTART) => { proc::block_current(tf, Block::Forever); Err(0) }
        r => r,
    }
}

/// TCGETA, TCGETS2.
fn put_termios(t: tty::Termios, req: u32, arg: u64) -> Result<i64, i64> {
    if req == 0x5405 { put_bytes(arg, &tty::old_form(&t)) } else { put(arg, tty::with_speed(&t)) }.map(|_| 0)
}
/// TCSETA, TCSETAW, TCSETAF and TCSETS2, ..: what is to be set; the last of them drops the input.
fn get_termios(was: tty::Termios, req: u32, arg: u64) -> Result<(tty::Termios, bool), i64> {
    if req < 0x5409 { get::<[u8; 18]>(arg).map(|b| (tty::from_old(was, &b), req == 0x5408)) } else { get::<[u32; 11]>(arg).map(|b| (tty::from_speed(&b), req == 0x402c_542d)) }
}

/// TIOCGPTPEER: the slave of this master, without its name in /dev/pts.
fn pty_peer(i: u16, flags: u32) -> i64 {
    let path = alloc::format!("/dev/pts/{}", i); let r = mount::global_pos();
    let (node, mnt) = match mount::walk(&r, (*r).clone(), 0, &path, true, None) { Ok(mount::Found { pos, missing: None, file: None }) => (pos.last().node.clone(), pos.last().mnt.clone()), _ => return -5 };
    if !matches!(node.inner.lock().kind, Kind::Dev(Device::Pts(n)) if n == i) { return -5; }
    if !crate::pty::slave_open(i, flags & 0o400 != 0) { return -5; } // EIO: locked
    // (it is on /dev/pts like one that was opened by its name: ttyname looks at that)
    let f = file::open_node(node, path, flags & (O_ACCMODE | O_NONBLOCK)); f.lock().mnt = Some(mnt);
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn tty_ioctl(tf: &mut TrapFrame, n: usize, req: u32, arg: u64) -> i64 {
    let r = match req {
        0x5405 | 0x802c_542a => put_termios(tty::termios(n), req, arg),
        0x5406..=0x5408 | 0x402c_542b..=0x402c_542d => bg(tf, tty::sid_of(n), tty::fg(n)).and_then(|_| get_termios(tty::termios(n), req, arg)).map(|(t, f)| { tty::set_termios(n, t, f); 0 }),
        0x5401 => { let t = tty::termios(n); put(arg, t).map(|_| 0) }
        0x5402 | 0x5403 | 0x5404 => bg(tf, tty::sid_of(n), tty::fg(n)).and_then(|_| get::<tty::Termios>(arg)).map(|t| { tty::set_termios(n, t, req == 0x5404); 0 }),
        0x540F => put(arg, proc::ns::show(tty::fg(n)) as i32).map(|_| 0),
        0x5410 => bg(tf, tty::sid_of(n), tty::fg(n)).and_then(|_| get::<i32>(arg)).and_then(|g| if g <= 0 { Err(EINVAL) } else { tty::set_fg(n, proc::ns::real(g as u32)); Ok(0) }),
        0x5413 => { let ((rows, cols), (x, y)) = (tty::winsize(n), tty::pixels(n)); put(arg, [rows, cols, x, y]).map(|_| 0) }
        0x5414 => get::<[u16; 4]>(arg).map(|w| { tty::set_winsize(n, w[0], w[1]); tty::set_pixels(n, w[2], w[3]); 0 }),
        0x541B => put(arg, tty::available(n) as i32).map(|_| 0),
        0x540B => { if arg != 1 { tty::flush_input(n); } Ok(0) } // TCFLSH
        0x540E => { let (sid, pg) = proc::with_current(|p| (p.sid, p.pgid)); tty::set_ctty(n, sid, pg); Ok(0) } // TIOCSCTTY
        0x5422 => { tty::clear_ctty(n); Ok(0) } // TIOCNOTTY
        0x5409 | 0x540A | 0x5425 | 0x5427 | 0x5428 => Ok(0), // TCSBRK, TCXONC, TCSBRKP...
        0x5429 => put(arg, proc::ns::show(proc::with_current(|p| p.sid)) as i32).map(|_| 0), // TIOCGSID
        0x4B33 => put(arg, 2u8).map(|_| 0), // KDGKBTYPE: KB_101
        0x4B3A => { crate::drivers::console::set_graphics(arg == 1); Ok(0) } // KDSETMODE
        0x4B3B => put(arg, if crate::drivers::console::graphics() { 1i32 } else { 0 }).map(|_| 0),
        0x4B44 => put(arg, 1i32).map(|_| 0), // KDGKBMODE: K_XLATE
        0x4B45 | 0x4B46 | 0x4B47 => Ok(0),
        // VT_OPENQRY: the first VT without a session
        0x5600 => put(arg, (0..tty::NVT).find(|&i| tty::sid_of(i) == 0).map(|i| i as i32 + 1).unwrap_or(-1)).map(|_| 0),
        0x5601 | 0x5602 | 0x5605 | 0x5607 => Ok(0),
        // VT_GETSTATE: active VT (1-based), signal, mask of VTs in use
        0x5603 => {
            let mask = (0..tty::NVT).filter(|&i| tty::sid_of(i) != 0).fold(1u16, |m, i| m | 1 << (i + 1));
            put(arg, [tty::active() as u16 + 1, 0, mask]).map(|_| 0)
        }
        0x5606 => { if arg >= 1 && (arg as usize) <= tty::NVT { crate::drivers::console::switch_vt(arg as usize - 1); } Ok(0) } // VT_ACTIVATE
        // VT_SETACTIVATE: the console's number, then a vt_mode
        0x560F => get::<[u32; 3]>(arg).and_then(|v| if v[0] >= 1 && v[0] as usize <= tty::NVT { crate::drivers::console::switch_vt(v[0] as usize - 1); Ok(0) } else { Err(-6) }),
        0x5480 => Ok(0),
        _ => Err(ENOTTY),
    };
    r.unwrap_or_else(|e| e)
}

fn pty_ioctl(tf: &mut TrapFrame, i: u16, master: bool, req: u32, arg: u64) -> i64 {
    use crate::pty;
    let r = match req {
        0x5405 | 0x802c_542a => put_termios(pty::termios(i), req, arg),
        0x5441 => if master { Ok(pty_peer(i, arg as u32)) } else { Err(-5) },
        0x5406..=0x5408 | 0x402c_542b..=0x402c_542d => (if master { Ok(()) } else { bg(tf, pty::sid(i), pty::fg(i)) }).and_then(|_| get_termios(pty::termios(i), req, arg)).map(|(t, f)| { pty::set_termios(i, t, f); 0 }),
        0x5401 => put(arg, pty::termios(i)).map(|_| 0),
        0x5402 | 0x5403 | 0x5404 => (if master { Ok(()) } else { bg(tf, pty::sid(i), pty::fg(i)) }).and_then(|_| get::<crate::tty::Termios>(arg)).map(|t| { pty::set_termios(i, t, req == 0x5404); 0 }),
        0x540F => put(arg, proc::ns::show(pty::fg(i)) as i32).map(|_| 0),                        // TIOCGPGRP
        0x5410 => (if master { Ok(()) } else { bg(tf, pty::sid(i), pty::fg(i)) }).and_then(|_| get::<i32>(arg)).and_then(|g| if g <= 0 { Err(EINVAL) } else { pty::set_fg(i, proc::ns::real(g as u32)); Ok(0) }),       // TIOCSPGRP
        0x5413 => { let ((r, c), (x, y)) = (pty::winsize(i), pty::pixels(i)); put(arg, [r, c, x, y]).map(|_| 0) }
        0x5414 => get::<[u16; 4]>(arg).map(|w| { pty::set_pixels(i, w[2], w[3]); pty::set_winsize(i, w[0], w[1]); 0 }),
        0x541B => put(arg, pty::input_pending(i, master) as i32).map(|_| 0),      // FIONREAD
        0x540B => { pty::flush(i, arg != 1, arg != 0); Ok(0) }                     // TCFLSH
        0x540E => { let (sid, pg) = proc::with_current(|p| (p.sid, p.pgid)); pty::set_ctty(i, sid, pg); Ok(0) } // TIOCSCTTY
        0x5422 => { pty::clear_ctty(i); Ok(0) }                                    // TIOCNOTTY
        0x5437 => if proc::cred::capable(proc::cred::CAP_SYS_ADMIN) { pty::hang_up(i); Ok(0) } else { Err(EPERM) } // TIOCVHANGUP
        0x5429 => { let s = pty::sid(i); if s == 0 { Err(ENOTTY) } else { put(arg, proc::ns::show(s) as i32).map(|_| 0) } } // TIOCGSID
        0x5409 | 0x540A | 0x5425 | 0x5427 | 0x5428 | 0x5420 | 0x5421 => Ok(0),   // TCSBRK, TCXONC, TCSBRKP, TIOCPKT, FIONBIO...
        0x8004_5430 if master => put(arg, i as u32).map(|_| 0),                    // TIOCGPTN
        0x4004_5431 if master => get::<i32>(arg).map(|l| { pty::set_locked(i, l != 0); 0 }), // TIOCSPTLCK
        0x8004_5439 if master => put(arg, pty::locked(i) as i32).map(|_| 0),      // TIOCGPTLCK
        0x4B33 => put(arg, 2u8).map(|_| 0),
        _ => Err(ENOTTY),
    };
    r.unwrap_or_else(|e| e)
}

// ------------------------------------------------------------ directories

fn sys_getdents(fd: u64, buf: u64, len: u64, is64: bool) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let Some(node) = file::node_of(&f) else { return ENOTDIR };
    notify::of(notify::ACCESS, &f);
    { let g = f.lock(); file::accessed(&node, g.flags, g.mount_flags()); }
    crate::fs::diskroot::bring(&node);
    vfs::ensure_dir(&node);
    // (looking at the buffer touches each page of it)
    let out = match uslice_mut(buf, (len as u32 as usize).min(1 << 20)) { Ok(s) => s, Err(e) => return e };
    let mut pos = 0usize;
    let mut full = false;
    // one record; false when there is no room for it
    let mut put = |next: u64, ino: u64, t: u8, name: &str| -> bool {
        let reclen = if is64 { (19 + name.len() + 1 + 7) & !7 } else { (18 + name.len() + 2 + 7) & !7 };
        if pos + reclen > out.len() { full = true; return false; }
        let r = &mut out[pos..pos + reclen];
        r.fill(0);
        r[0..8].copy_from_slice(&ino.to_le_bytes());
        r[8..16].copy_from_slice(&next.to_le_bytes());
        r[16..18].copy_from_slice(&(reclen as u16).to_le_bytes());
        let at = if is64 { r[18] = t; 19 } else { r[reclen - 1] = t; 18 };
        r[at..at + name.len()].copy_from_slice(name.as_bytes());
        pos += reclen;
        true
    };
    // a /proc of another pid namespace: the same but for the tasks
    let space = vfs::proc_space(node.ino);
    let node = if space.is_some_and(|s| s != 0) { match vfs::lookup("/proc", true) { Ok(n) => n, Err(e) => return e } } else { node };
    let mut f = f.lock();
    let mut idx = f.offset;
    let mut last: Option<String> = None;
    let d = node.inner.lock();
    let Kind::Dir(m) = &d.kind else { return ENOTDIR };
    let end = 2 + m.len() as u64;
    let mut go = true;
    while go && idx < 2 { go = put(idx + 1, node.number(&d), 4, ["." , ".."][idx as usize]); if go { idx += 1; } }
    if d.nlink == 0 { return ENOENT; }
    if go {
        use core::ops::Bound::{Excluded, Unbounded};
        let known = f.listed.as_ref().filter(|(at, _)| *at == idx && idx > 2);
        let (range, skip) = match known {
            Some((_, name)) => (m.range::<str, _>((Excluded(name.as_str()), Unbounded)), 0),
            None => (m.range::<str, _>(..), idx as usize - 2),
        };
        let mut prev: Option<&String> = None;
        for (name, n) in range.skip(skip) {
            let (t, ino) = if Arc::ptr_eq(n, &node) { (4, n.number(&d)) } else {
                let g = n.inner.lock();
                (match g.kind { Kind::Dir(_) => 4, Kind::File(_) | Kind::Ns(_) | Kind::Proc(_) | Kind::Shm(_) => 8, Kind::Dev(_) => 2, Kind::Symlink(_) => 10, Kind::Socket(_) => 12, Kind::Fifo(_) => 1 }, n.number(&g))
            };
            go = put(idx + 1, ino, t, name);
            if !go { break; }
            idx += 1;
            prev = Some(name);
        }
        last = prev.cloned();
    }
    drop(d);
    if go && crate::fs::procfs::conf_dir(node.ino).is_some() {
        for (i, name) in crate::net::conf::names().iter().enumerate().skip(idx.saturating_sub(end) as usize) { if !put(end + i as u64 + 1, 1_100_000 + i as u64, 4, name) { break; } idx = end + i as u64 + 1; }
        last = None;
    }
    if let (true, Some(Some(ns))) = (go, space.map(proc::ns::by_id)) {
        // the tasks, after the entries that are always there: numbered by pid
        let base = end.max(1 << 20);
        if idx < base - 1 && put(base - 1, 1_000_000, 10, "self") { idx = base - 1; }
        if idx == base - 1 && put(base, 1_000_001, 10, "thread-self") { idx = base; }
        if idx >= base {
            let from = (idx - base) as u32;
            let mut pids: Vec<u32> = { let g = proc::PROCS.lock();
                g.values().filter(|p| p.is_leader()).map(|p| proc::ns::inner(&ns, p.pid)).filter(|k| *k > from).collect() };
            pids.sort_unstable();
            for pid in pids {
                if !put(base + pid as u64, 1_000_000 + pid as u64, 4, &alloc::format!("{}", pid)) { break; }
                idx = base + pid as u64;
            }
        }
        last = None;
    }
    if pos == 0 && full { return EINVAL; }
    if let Some(n) = last { f.listed = Some((idx, n)); }
    f.offset = idx;
    pos as i64
}

fn sys_getcwd(buf: u64, size: u64) -> i64 {
    let (c, at, here, view) = proc::with_current(|p| (p.cwd.clone(), p.cwd_at.clone(), p.cwd_in.clone(), p.view.clone()));
    let c = match here { _ if at.is_some() => mount::show_path(&c, at.as_deref(), view.as_deref()), Some(l) => match super::path::cwd_now(c, &l) { Ok(c) => c, Err(e) => return e }, None => c };
    if c.len() + 1 > size as usize { return ERANGE; }
    let mut v = c.into_bytes();
    v.push(0);
    match put_bytes(buf, &v) { Ok(()) => v.len() as i64, Err(e) => e }
}

fn sys_chdir(p: u64) -> i64 { match vfs::patient(|| upath_at(AT_FDCWD, p, true)) { Ok(at) => set_cwd(at), Err(e) => e } }

fn sys_fchdir(fd: u64) -> i64 { match get_fd_path(fd).and_then(|f| at_fd(&f)) { Ok(at) => set_cwd(at), Err(e) => e } }

fn making(k: &Kind) -> u32 { match k { Kind::Dir(_) => landlock::MAKE_DIR, Kind::Symlink(_) => landlock::MAKE_SYM, Kind::Fifo(_) => landlock::MAKE_FIFO, Kind::Socket(_) => landlock::MAKE_SOCK, Kind::Dev(d) if d.is_blk() => landlock::MAKE_BLOCK, Kind::Dev(_) => landlock::MAKE_CHAR, _ => landlock::MAKE_REG } }
/// Create something at a path that must not exist.
fn make(dirfd: i64, p: u64, kind: Kind, mode: u32) -> i64 {
    let (uid, gid) = creds();
    match upath_entry(dirfd, p, true).and_then(|at| { let x = at.creatable()?; landlock::entry(&at, making(&kind))?; Ok(x) }).and_then(|(d, n)| { let mode = if matches!(kind, Kind::Symlink(_)) { mode } else { masked(&d, mode) }; vfs::create_in(&d, &n, kind, mode, uid, gid) }) { Ok(_) => 0, Err(e) => e }
}

fn sys_mkdirat(dirfd: i64, p: u64, mode: u32) -> i64 { make(dirfd, p, Kind::Dir(BTreeMap::new()), mode & 0o1777) }

fn sys_mknodat(dirfd: i64, p: u64, mode: u32, rdev: u64) -> i64 {
    match mode & vfs::S_IFMT {
        0 | 0o100000 => make(dirfd, p, Kind::File(Vec::new()), mode & 0o7777),
        vfs::S_IFIFO => make(dirfd, p, Kind::Fifo(Arc::new(spin::Mutex::new(file::Pipe::new()))), mode & 0o7777),
        t @ (0o020000 | 0o060000) => {
            let n = ((rdev >> 8 & 0xfff) as u32) << 20 | (rdev & 0xff | rdev >> 12 & 0xfff00) as u32;
            if !is_root() && (n != 0 || t != vfs::S_IFCHR) { return match upath_entry(dirfd, p, true).and_then(|at| at.creatable()) { Ok(_) => EPERM, Err(e) => e }; }
            if n == 0 && t == vfs::S_IFCHR {
                let (uid, gid) = creds();
                return match upath_entry(dirfd, p, true).and_then(|at| { let x = at.creatable()?; landlock::entry(&at, landlock::MAKE_CHAR)?; Ok(x) }).and_then(|(d, n)| vfs::create_in(&d, &n, Kind::File(Vec::new()), 0, uid, gid)) { Ok(n) => { crate::fs::overlay::mark(&n); 0 } Err(e) => e };
            }
            // another name for a device; one nobody drives can have a node too
            let d = Device::numbered(n, t == 0o060000);
            if !crate::cgroup::may_use(d, 1) { return EPERM; }
            make(dirfd, p, Kind::Dev(d), mode & 0o7777)
        }
        0o140000 => make(dirfd, p, Kind::Socket(usize::MAX), mode & 0o7777),
        vfs::S_IFDIR => EPERM,
        _ => EINVAL,
    }
}

fn sys_unlinkat(dirfd: i64, p: u64, flags: u64) -> i64 {
    if flags as u32 as u64 & !AT_REMOVEDIR != 0 { return EINVAL; }
    if flags & AT_REMOVEDIR != 0 {
        match ustr(p).as_deref().map(|s| s.trim_end_matches('/').rsplit('/').next().unwrap_or("")) { Ok(".") => return EINVAL, Ok("..") => return -39, _ => {} } // ENOTEMPTY
    }
    match upath_entry(dirfd, p, false).and_then(|at| { if at.dotted && flags & AT_REMOVEDIR == 0 { return Err(at.node().map_or_else(|e| e, |_| EISDIR)); } let x = at.removable()?; landlock::entry(&at, landlock::removing(flags & AT_REMOVEDIR != 0))?; Ok(x) }).and_then(|(d, n)| vfs::unlink_in(&d, &n, flags & AT_REMOVEDIR != 0)) { Ok(()) => 0, Err(e) => e }
}

fn sys_renameat(od: i64, a: u64, nd: i64, b: u64, flags: u32) -> i64 {
    // NOREPLACE or EXCHANGE; RENAME_WHITEOUT is for overlay file systems
    if flags & !3 != 0 || flags == 3 { return EINVAL; }
    let rename = || -> Result<(), i64> {
        let from = upath_entry(od, a, false)?;
        let to = upath_entry(nd, b, false)?;
        if !from.same_mount(&to, false) { return Err(EXDEV); }
        let (fd, fname) = from.removable()?;
        if flags & 2 != 0 { let (td, tname) = to.removable()?; landlock::refer(&from, &to, false, true)?; return vfs::exchange_in(&fd, &fname, &td, &tname); }
        if flags & 1 != 0 && to.exists() { return Err(EEXIST); }
        let (td, tname) = if to.exists() { to.removable()? } else { to.creatable()? };
        landlock::refer(&from, &to, false, false)?;
        vfs::rename_in(&fd, &fname, &td, &tname)
    };
    rename().err().unwrap_or(0)
}

fn sys_linkat(od: i64, a: u64, nd: i64, b: u64, flags: u64) -> i64 {
    if flags as u32 & !(0x400 | 0x1000) != 0 { return EINVAL; }
    let link = || -> Result<(), i64> {
        // AT_SYMLINK_FOLLOW; without a name, the open file itself: for those who
        // may read every file, as the descriptor can come from anywhere
        let empty = flags & AT_EMPTY_PATH != 0 && proc::cred::capable(proc::cred::CAP_DAC_READ_SEARCH);
        let mut from = super::mount::at_or_fd(od, a, empty, flags & 0x400 != 0)?;
        let n = from.node()?;
        let to = upath_entry(nd, b, true)?;
        let (dir, name) = to.creatable()?;
        if n.is_dir() { return Err(EPERM); }
        if !from.same_mount(&to, true) { return Err(EXDEV); }
        // a deleted file (through /proc/self/fd) stays deleted
        if { let g = n.inner.lock(); g.nlink == 0 && g.fl & vfs::FL_NAMELESS == 0 } { return Err(ENOENT); }
        landlock::refer(&from, &to, true, false)?;
        let n = from.node_w(false)?;
        vfs::fixed(&n, vfs::FL_APPEND)?;
        // (one more name for a program with its owner's rights would keep it after an update)
        if crate::sysctl::knobs::PROTECTED_LINKS.get() != 0 {
            let (uid, gid) = creds();
            let (mode, ouid, ogid, plain) = { let g = n.inner.lock(); (g.mode, g.uid, g.gid, matches!(g.kind, Kind::File(_) | Kind::Shm(_))) };
            let safe = plain && mode & 0o4000 == 0 && mode & 0o2010 != 0o2010 && vfs::access(&n, uid, gid, 6);
            if !safe && !owner_or(ouid, ogid, CAP_FOWNER) { return Err(EPERM); }
        }
        vfs::link_in(&dir, &name, n)
    };
    link().err().unwrap_or(0)
}

fn sys_symlinkat(t: u64, dirfd: i64, l: u64) -> i64 {
    match ustr(t) { Ok(s) if s.is_empty() => ENOENT, Ok(s) => make(dirfd, l, Kind::Symlink(s), 0o777), Err(e) => e }
}

fn sys_readlinkat(dirfd: i64, p: u64, buf: u64, len: u64) -> i64 {
    // without a name: the link that `dirfd` is (O_PATH | O_NOFOLLOW)
    let empty = matches!(ustr(p), Ok(s) if s.is_empty());
    if empty && dirfd == AT_FDCWD { return ENOENT; }
    let n = if empty {
        match get_fd_path(dirfd as u64) { Ok(f) => match &f.lock().kind { FileKind::Node(n) => n.clone(), _ => return ENOENT }, Err(e) => return e }
    } else { match vfs::patient(|| upath_at(dirfd, p, false)).and_then(|a| a.node()) { Ok(n) => n, Err(e) => return e } };
    let t = match &n.inner.lock().kind { Kind::Symlink(t) => t.clone(), _ => return if empty { ENOENT } else { EINVAL } };
    // only links of /proc/PID can be empty: not for the caller, or a task of the
    // kernel, which runs no file
    if t.is_empty() { return if capable(crate::proc::cred::CAP_SYS_PTRACE) { ENOENT } else { EACCES }; }
    if len as i32 <= 0 { return EINVAL; }
    let k = t.len().min(len as usize);
    match put_bytes(buf, &t.as_bytes()[..k]) { Ok(()) => k as i64, Err(e) => e }
}

/// Does the caller own a file with these ids, or have `cap` over it?
fn owner_or(uid: u32, gid: u32, cap: u32) -> bool { proc::with_current(|p| p.uid == uid || p.inode_capable(uid, gid, cap)) }

fn chmod_node(n: &Node, mode: u32) -> i64 {
    if matches!(n.inner.lock().kind, Kind::Symlink(_)) { return ENOTSUP; }
    if vfs::fixed(n, vfs::FL_APPEND).is_err() { return EPERM; }
    vfs::ensure_xattrs(n);
    let (ouid, ogid) = { let g = n.inner.lock(); (g.uid, g.gid) };
    if !owner_or(ouid, ogid, CAP_FOWNER) { return EPERM; }
    // set-group-id for a group one is not in would hand out its rights
    let keep = proc::with_current(|p| p.in_group(ogid) || p.inode_capable(ouid, ogid, CAP_FSETID));
    if fuse::holds(n) { return fuse::chmod(n, mode & if keep { 0o7777 } else { 0o5777 }); }
    let mut g = n.inner.lock();
    g.mode = mode & if keep { 0o7777 } else { 0o5777 };
    vfs::acl_chmod(&mut g);
    g.mark_meta();
    0
}

// ------------------------------------------------------------ extended attributes

const ENODATA: i64 = -61;
const ERANGE: i64 = -34;
const ENOTSUP: i64 = -95;
const XATTR_CREATE: u64 = 1;
const XATTR_REPLACE: u64 = 2;

/// The node a *xattr call names: path (following symlinks or not) or fd.
fn xattr_node(kind: u64, a: u64, write: bool) -> Result<Arc<Node>, i64> {
    match kind {
        2 => { let f = get_fd(a)?; if write { let n = fd_node_w(&f)?; vfs::fixed(&n, vfs::FL_APPEND)?; return Ok(n); }
            if let Some(n) = file::node_of(&f) { return Ok(n); }
            if let Some(n) = f.lock().fifo.as_ref() { return Ok(n.0.clone()); }
            // (a pipe, a socket: nothing of the kind a file has)
            Ok(Node::new(Kind::Symlink(String::new()), 0o777, 0, 0)) }
        k => { let mut at = upath_at(AT_FDCWD, a, k == 0)?; if write { let n = at.node_w(false)?; vfs::fixed(&n, vfs::FL_APPEND)?; Ok(n) } else { at.node() } }
    }
}

/// The ids in an ACL, from the caller's user namespace or to it.
fn acl_ids(v: &mut [u8], to_real: bool) -> Result<(), i64> {
    for e in v.get_mut(4..).unwrap_or_default().chunks_exact_mut(8) {
        let gid = match e[0] { 2 => false, 8 => true, _ => continue }; // ACL_USER, ACL_GROUP
        let id = u32::from_le_bytes([e[4], e[5], e[6], e[7]]);
        let id = if to_real { real_id(id, gid).ok_or(EINVAL)? } else { cred::view_id(id, gid) };
        e[4..8].copy_from_slice(&id.to_le_bytes());
    }
    Ok(())
}

/// May the caller read (`write` false) or change attribute `name` of `n`?
fn xattr_allowed(n: &Node, name: &str, write: bool) -> Result<(), i64> {
    let (uid, gid) = creds();
    if { let g = n.inner.lock(); !g.on_disk && !fuse::is(g.vol) && !matches!(g.vol, 0 | crate::fs::overlay::OVERLAY) } { return Err(ENOTSUP); }
    if name.starts_with("user.") {
        let g = n.inner.lock();
        // user attributes only on regular files, directories and sockets
        if !matches!(g.kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_) | Kind::Socket(_)) { return Err(if write { EPERM } else { ENODATA }); }
        drop(g);
        if !vfs::access(n, uid, gid, if write { 2 } else { 4 }) { return Err(EACCES); }
        Ok(())
    } else if name.starts_with("trusted.") {
        if !is_root() { return Err(if write { EPERM } else { ENODATA }); }
        Ok(())
    } else if name == "security.capability" {
        let (ouid, ogid) = { let g = n.inner.lock(); (g.uid, g.gid) };
        if write && !proc::with_current(|p| p.inode_capable(ouid, ogid, 31)) { return Err(EPERM); }
        Ok(())
    } else if name.starts_with("security.") {
        if write && !is_root() { return Err(EPERM); }
        Ok(())
    } else if name == "system.posix_acl_access" || name == "system.posix_acl_default" {
        let (ouid, ogid) = { let g = n.inner.lock(); (g.uid, g.gid) };
        if write && !owner_or(ouid, ogid, CAP_FOWNER) { return Err(EPERM); }
        if name.ends_with("default") && !n.is_dir() { return Err(if write { EACCES } else { ENODATA }); }
        Ok(())
    } else {
        Err(ENOTSUP)
    }
}

fn sys_setxattr(kind: u64, a: u64, name: u64, val: u64, size: u64, flags: u64) -> i64 { match xattr_node(kind, a, true) { Ok(n) => { let r = xattr_set(n.clone(), name, val, size, flags); if r == 0 { notify::itself(notify::ATTRIB, &n); } r } Err(e) => e } }
pub(super) fn xattr_set(n: Arc<Node>, name: u64, val: u64, size: u64, flags: u64) -> i64 {
    if flags as u32 as u64 & !(XATTR_CREATE | XATTR_REPLACE) != 0 { return EINVAL; }
    let name = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if name.is_empty() || name.len() > 255 { return ERANGE; }
    if size > 65536 { return E2BIG; }
    let mut v = match uslice(val, size as usize) { Ok(s) => s.to_vec(), Err(e) => return e };
    if let Err(e) = xattr_allowed(&n, &name, true) { return e; }
    let acl = name.starts_with("system.posix_acl_");
    if acl && !v.is_empty() && !vfs::acl_valid(&v) { return EINVAL; }
    if acl { if let Err(e) = acl_ids(&mut v, true) { return e; } }
    if fuse::holds(&n) { return fuse::setxattr(&n, &name, &v, flags as u32); }
    if name == "security.capability" { v = match proc::with_current(|p| cred::caps_to_disk(p, &v)) { Some(v) => v, None => return EINVAL }; }
    vfs::ensure_xattrs(&n);
    let mut g = n.inner.lock();
    let pos = g.xattrs.iter().position(|x| x.0 == name);
    if flags & XATTR_CREATE != 0 && pos.is_some() { return -17; }
    if flags & XATTR_REPLACE != 0 && pos.is_none() { return ENODATA; }
    if acl && v.is_empty() {
        if let Some(i) = pos { g.xattrs.remove(i); }
    } else {
        match pos { Some(i) => g.xattrs[i].1 = v.clone(), None => g.xattrs.push((name.clone(), v.clone())) }
    }
    if name == "system.posix_acl_access" && !v.is_empty() {
        // the owner/group/other bits follow the ACL
        g.mode = (g.mode & !0o777) | vfs::acl_mode(&v);
    }
    g.xa_dirty = true;
    g.mark_meta();
    drop(g);
    crate::fs::overlay::changed(&n);
    0
}

fn sys_getxattr(kind: u64, a: u64, name: u64, val: u64, size: u64) -> i64 { match xattr_node(kind, a, false) { Ok(n) => xattr_get(n, name, val, size), Err(e) => e } }
pub(super) fn xattr_get(n: Arc<Node>, name: u64, val: u64, size: u64) -> i64 {
    let name = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if let Err(e) = xattr_allowed(&n, &name, false) { return e; }
    vfs::ensure_xattrs(&n);
    let mut v = if fuse::holds(&n) { match fuse::getxattr(&n, Some(&name)) { Ok(v) => v, Err(e) => return e } } else { match n.inner.lock().xattrs.iter().find(|x| x.0 == name) { Some(x) => x.1.clone(), None => return ENODATA } };
    if name.starts_with("system.posix_acl_") { let _ = acl_ids(&mut v, false); }
    if name == "security.capability" { v = proc::with_current(|p| cred::caps_from_disk(p, v)); }
    if size == 0 { return v.len() as i64; }
    if (size as usize) < v.len() { return ERANGE; }
    match put_bytes(val, &v) { Ok(()) => v.len() as i64, Err(e) => e }
}

fn sys_listxattr(kind: u64, a: u64, list: u64, size: u64) -> i64 { match xattr_node(kind, a, false) { Ok(n) => xattr_list(n, list, size), Err(e) => e } }
pub(super) fn xattr_list(n: Arc<Node>, list: u64, size: u64) -> i64 {
    if fuse::holds(&n) {
        let v = match fuse::getxattr(&n, None) { Ok(v) => v, Err(-95) => Vec::new(), Err(e) => return e };
        if size == 0 { return v.len() as i64; }
        if (size as usize) < v.len() { return ERANGE; }
        return match put_bytes(list, &v) { Ok(()) => v.len() as i64, Err(e) => e };
    }
    if { let g = n.inner.lock(); !g.on_disk && !matches!(g.vol, 0 | crate::fs::overlay::OVERLAY) } { return 0; }
    vfs::ensure_xattrs(&n);
    let root = is_root();
    let mut out = Vec::new();
    for (k, _) in n.inner.lock().xattrs.iter() {
        if k.starts_with("trusted.") && !root { continue; }
        out.extend_from_slice(k.as_bytes());
        out.push(0);
    }
    if size == 0 { return out.len() as i64; }
    if (size as usize) < out.len() { return ERANGE; }
    match put_bytes(list, &out) { Ok(()) => out.len() as i64, Err(e) => e }
}

fn sys_removexattr(kind: u64, a: u64, name: u64) -> i64 { match xattr_node(kind, a, true) { Ok(n) => { let r = xattr_remove(n.clone(), name); if r == 0 { notify::itself(notify::ATTRIB, &n); } r } Err(e) => e } }
pub(super) fn xattr_remove(n: Arc<Node>, name: u64) -> i64 {
    let name = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if let Err(e) = xattr_allowed(&n, &name, true) { return e; }
    if fuse::holds(&n) { return fuse::removexattr(&n, &name); }
    vfs::ensure_xattrs(&n);
    let mut g = n.inner.lock();
    let Some(i) = g.xattrs.iter().position(|x| x.0 == name) else { return ENODATA };
    g.xattrs.remove(i);
    g.xa_dirty = true;
    g.mark_meta();
    drop(g);
    crate::fs::overlay::changed(&n);
    0
}

/// Run `f` on the file a path or descriptor names, unless it is on a
/// read-only mount.
fn change(at: Result<At, i64>, f: impl FnOnce(&Node) -> i64) -> i64 { change_as(at, notify::ATTRIB, f) }
/// (`what`: the event it is)
fn change_as(at: Result<At, i64>, what: u32, f: impl FnOnce(&Node) -> i64) -> i64 {
    if let Ok(At { file: Some(x), .. }) = &at { if file::node_of(x).is_none() { return change_nameless(x, f); } }
    match at.and_then(|mut at| Ok((at.node_w(false)?, at.entry().ok()))) {
        Ok((n, e)) => { let r = f(&n); crate::fs::overlay::changed(&n); if r == 0 { notify::attributes(&n, e.as_ref().map(|e| &e.0), e.as_ref().map_or("", |e| &e.1), what); } r }
        Err(e) => e,
    }
}
fn fchange(fd: u64, f: impl FnOnce(&Node) -> i64) -> i64 { get_fd(fd).map_or_else(|e| e, |x| fchange_at(x, notify::ATTRIB, f)) }
/// (AT_EMPTY_PATH: also of a file opened with O_PATH.)
fn fchange_at(file: FileRef, what: u32, f: impl FnOnce(&Node) -> i64) -> i64 {
    if file::node_of(&file).is_none() { return change_nameless(&file, f); }
    match fd_node_w(&file) { Ok(n) => { let r = f(&n); crate::fs::overlay::changed(&n); if r == 0 { notify::of(what, &file); } r } Err(e) => e }
}
/// Owner and mode of a pipe or a socket, which are in no directory.
fn change_nameless(file: &FileRef, f: impl FnOnce(&Node) -> i64) -> i64 {
    let g = file.lock();
    let p = match &g.kind { FileKind::Socket(_) if g.fifo.is_none() => return 0, FileKind::PipeRead(p) | FileKind::PipeWrite(p) | FileKind::PipeBoth(p) if g.fifo.is_none() => p.clone(), _ => return EINVAL };
    drop(g);
    let (uid, gid, mode) = p.lock().own;
    let n = Node::new(Kind::File(Default::default()), mode, uid, gid);
    let r = f(&n);
    let g = n.inner.lock();
    p.lock().own = (g.uid, g.gid, g.mode & 0o7777);
    r
}
/// The node behind a descriptor, to change its owner, mode or attributes.
fn fd_node_w(f: &FileRef) -> Result<Arc<Node>, i64> {
    let n = file::node_of(f).ok_or(EBADF)?;
    fd_check_rw(f)?;
    vfs::fixed(&n, vfs::FL_IMMUTABLE)?;
    // (one that was open before it was copied up keeps what it has)
    if !crate::fs::overlay::any() { return Ok(n); }
    at_fd(f)?.node_w(false)
}

/// A file (or directory) without a name: only by its descriptor.
pub fn chmod_fd(fd: u64, mode: u32) -> i64 {
    let at = if fd as i32 as i64 == AT_FDCWD { resolve_at(AT_FDCWD, ".", true) } else { get_fd_path(fd).and_then(|f| at_fd(&f)) };
    change(at, |n| chmod_node(n, mode))
}

pub fn sys_fchmodat(dirfd: i64, p: u64, mode: u32) -> i64 { change(upath_at(dirfd, p, true), |n| chmod_node(n, mode)) }

fn sys_fchmod(fd: u64, mode: u32) -> i64 {
    // of a socket: the mode its name gets when it is bound
    if let Ok(f) = get_fd(fd) { let s = if let FileKind::Socket(s) = &f.lock().kind { Some(s.clone()) } else { None }; if let Some(s) = s { crate::net::socket::set_mode(&s, mode & 0o7777); return 0; } }
    fchange(fd, |n| chmod_node(n, mode)) }

fn chown_node(n: &Node, uid: u32, gid: u32) -> i64 {
    if vfs::fixed(n, vfs::FL_APPEND).is_err() { return EPERM; }
    let (Some(uid), Some(gid)) = (real_id(uid, false), real_id(gid, true)) else { return EINVAL };
    let (ouid, ogid) = { let g = n.inner.lock(); (g.uid, g.gid) };
    let (ok, own, keep) = proc::with_current(|p| {
        let (over, mine) = (p.inode_capable(ouid, ogid, CAP_CHOWN), p.uid == ouid);
        // the owner may give it to a group it is in
        (over || (uid == u32::MAX || mine && uid == ouid) && (gid == u32::MAX || mine && (gid == ogid || p.in_group(gid))), over || mine, p.in_group(ogid) || p.inode_capable(ouid, ogid, CAP_FSETID))
    });
    if !ok { return EPERM; }
    // nobody else's file loses its set-user-id bit by a call that changes nothing
    if !own { return 0; }
    if fuse::holds(n) { return fuse::chown(n, uid, gid); }
    let mut g = n.inner.lock();
    if uid != u32::MAX { g.uid = uid; }
    if gid != u32::MAX { g.gid = gid; }
    // (the group's bit without its right to execute once meant something else)
    if !matches!(g.kind, Kind::Dir(_)) { g.mode &= if g.mode & 0o010 != 0 || !keep { !0o6000 } else { !0o4000 }; }
    g.mark_meta();
    drop(g);
    vfs::written(n);
    0
}

fn sys_fchownat(dirfd: i64, p: u64, uid: u32, gid: u32, flags: u64) -> i64 {
    if flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH) != 0 { return EINVAL; }
    let s = match ustr(p) { Ok(s) => s, Err(e) => return e };
    if s.is_empty() { return if flags & AT_EMPTY_PATH == 0 { ENOENT } else if dirfd == AT_FDCWD { change(resolve_at(dirfd, ".", true), |n| chown_node(n, uid, gid)) } else { get_fd_path(dirfd as u64).map_or_else(|e| e, |f| fchange_at(f, notify::ATTRIB, |n| chown_node(n, uid, gid))) }; }
    change(resolve_at(dirfd, &s, flags & AT_SYMLINK_NOFOLLOW == 0), |n| chown_node(n, uid, gid))
}

fn sys_fchown(fd: u64, uid: u32, gid: u32) -> i64 { fchange(fd, |n| chown_node(n, uid, gid)) }

fn sys_faccessat(dirfd: i64, p: u64, mode: u32, flags: u64) -> i64 {
    if mode & !7 != 0 || flags as u32 & !(0x200 | 0x100 | 0x1000) != 0 { return EINVAL; }
    // with the real ids, or the effective ones (AT_EACCESS)
    let (uid, gid, own) = proc::with_current(|p| if flags & 0x200 != 0 || p.ruid == p.uid && p.rgid == p.gid { (p.uid, p.gid, true) } else { (p.ruid, p.rgid, false) });
    let may = |n: &Node, want: u32| {
        if own { return vfs::access(n, uid, gid, want); }
        let (ouid, ogid) = { let g = n.inner.lock(); (g.uid, g.gid) };
        let over = proc::with_current(|p| p.real_root() && p.cred.perm & (1 << CAP_DAC_OVERRIDE) != 0 && (p.userns.is_none() || p.inode_mapped(ouid, ogid)));
        vfs::access_as(n, uid, gid, want, over)
    };
    let s = match ustr(p) { Ok(s) if s.is_empty() => return ENOENT, Ok(s) => s, Err(e) => return e };
    let at = match vfs::patient(|| super::path::resolve_by(dirfd, &s, flags & AT_SYMLINK_NOFOLLOW == 0, &|n| may(n, 1))) { Ok(x) => x, Err(e) => return e };
    if at.file.is_some() { return 0; }
    let n = match at.node() { Ok(n) => n, Err(e) => return e };
    if mode == 0 { return 0; }
    let special = matches!(n.inner.lock().kind, Kind::Dev(_) | Kind::Socket(_) | Kind::Fifo(_));
    if mode & 1 != 0 && !n.is_dir() && at.flags() & mount::NOEXEC != 0 { return EACCES; }
    if !may(&n, mode & 7) { return EACCES; }
    if mode & 2 != 0 && !special { if let Err(e) = at.check_rw() { return e; } }
    0
}

/// The times of reading and writing: as it is (None), now (Err), or a time.
type When = Option<Result<i64, ()>>;
fn set_times(n: &Node, a: When, m: When) -> i64 {
    if (a, m) != (NOW, NOW) && vfs::fixed(n, vfs::FL_APPEND).is_err() { return EPERM; }
    let (ouid, ogid) = { let g = n.inner.lock(); (g.uid, g.gid) };
    if !owner_or(ouid, ogid, CAP_FOWNER) {
        // (who may write may say that it was now)
        if (a, m) != (Some(Err(())), Some(Err(()))) { return EPERM; }
        let (uid, gid) = creds();
        if !vfs::access(n, uid, gid, 2) { return EACCES; }
    }
    if fuse::holds(n) { return fuse::utime(n, a, m); }
    let now = vfs::stamp();
    let mut g = n.inner.lock();
    if let Some(a) = a { g.t.a = a.unwrap_or(now); }
    if let Some(m) = m { g.t.m = m.unwrap_or(now); }
    g.mark_meta();
    0
}
const NOW: When = Some(Err(()));
/// The event of it: as if it was read, written, or both changed.
fn timed(a: When, m: When) -> u32 { match (a, m) { (Some(_), None) => notify::ACCESS, (None, Some(_)) => notify::MODIFY, _ => notify::ATTRIB } }

/// `kind` 1: two times in seconds (utime), 2: with microseconds (utimes).
pub fn sys_utime(dirfd: i64, p: u64, times: u64, kind: u32) -> i64 {
    let (a, m) = if times == 0 { (NOW, NOW) } else if kind == 1 {
        match get::<[i64; 2]>(times) { Ok(t) => (Some(Ok(vfs::ns_of(t[0], 0))), Some(Ok(vfs::ns_of(t[1], 0)))), Err(e) => return e }
    } else {
        match get::<[i64; 4]>(times) {
            Ok(t) if !(0..1_000_000).contains(&t[1]) || !(0..1_000_000).contains(&t[3]) => return EINVAL,
            Ok(t) => (Some(Ok(vfs::ns_of(t[0], t[1] * 1000))), Some(Ok(vfs::ns_of(t[2], t[3] * 1000)))),
            Err(e) => return e,
        }
    };
    change_as(upath_at(dirfd, p, true), timed(a, m), |n| set_times(n, a, m))
}

fn sys_utimensat(dirfd: i64, p: u64, times: u64, flags: u64) -> i64 {
    let when = |t: [i64; 2]| match t[1] { 0x3fff_ffff => Ok(NOW), 0x3fff_fffe => Ok(None), 0..=999_999_999 => Ok(Some(Ok(vfs::ns_of(t[0], t[1])))), _ => Err(EINVAL) };
    let (a, m) = if times == 0 { (NOW, NOW) } else {
        match get::<[i64; 4]>(times).and_then(|x| Ok((when([x[0], x[1]])?, when([x[2], x[3]])?))) { Ok((None, None)) => return 0, Ok(x) => x, Err(e) => return e }
    };
    if flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH) != 0 { return EINVAL; }
    if p == 0 {
        if dirfd == AT_FDCWD { return EFAULT; }
        return if flags != 0 { EINVAL } else { get_fd(dirfd as u64).map_or_else(|e| e, |x| fchange_at(x, timed(a, m), |n| set_times(n, a, m))) };
    }
    if flags & AT_EMPTY_PATH != 0 && matches!(ustr(p), Ok(s) if s.is_empty()) && dirfd != AT_FDCWD { return get_fd_path(dirfd as u64).map_or_else(|e| e, |f| fchange_at(f, timed(a, m), |n| set_times(n, a, m))); }
    change_as(upath_at(dirfd, p, flags & AT_SYMLINK_NOFOLLOW == 0), timed(a, m), |n| set_times(n, a, m))
}

// ------------------------------------------------------------ poll / select / epoll / eventfd

/// (`timeout`, here and below: in ns, < 0 for none)
fn sys_poll(tf: &mut TrapFrame, fds: u64, nfds: u64, timeout: i64) -> i64 {
    if nfds > proc::MAX_FDS as u64 { return EINVAL; }
    let raw = match uslice_mut(fds, nfds as usize * 8) { Ok(s) => s, Err(e) => return e };
    let mut ready = 0;
    let mut watch = Vec::new();
    for i in 0..nfds as usize {
        let e = &mut raw[i * 8..i * 8 + 8];
        let fd = i32::from_le_bytes([e[0], e[1], e[2], e[3]]);
        let ev = u16::from_le_bytes([e[4], e[5]]);
        let rev: u16 = if fd < 0 { 0 } else {
            match get_fd(fd as u64) {
                Ok(f) => { let r = file::poll(&f) & (ev | POLLERR | POLLHUP); file::poll_ack(&f, r); watch.push((f, ev & 0x7fff)); r }
                Err(_) => POLLNVAL,
            }
        };
        e[6..8].copy_from_slice(&rev.to_le_bytes());
        if rev != 0 { ready += 1; }
    }
    if ready > 0 { return ready; }
    match wait_deadline(timeout) {
        Err(()) => 0,
        Ok(dl) => { proc::block_current(tf, Block::Files(watch, dl)); 0 }
    }
}

fn sys_select(tf: &mut TrapFrame, nfds: i32, r: u64, w: u64, x: u64, tv: u64, pselect: bool) -> i64 {
    if nfds < 0 || nfds > 1024 { return EINVAL; }
    let ns = if tv == 0 { -1 } else if pselect { match timespec_ns(tv) { Ok(n) => n, Err(e) => return e } } else {
        match get::<[i64; 2]>(tv) { Ok(t) if t[0] < 0 || t[1] < 0 => return EINVAL, Ok(t) => t[0].saturating_mul(1_000_000_000).saturating_add(t[1].saturating_mul(1000)), Err(e) => return e }
    };
    // (select tells how much of the time is left: programs that wait in rounds use that)
    let left = || if tv != 0 && !pselect {
        let dl = proc::with_current(|p| p.deadline);
        let n = if dl == 0 { ns } else { dl.saturating_sub(crate::arch::pit::uptime_ns()) as i64 };
        let _ = put(tv, [n / 1_000_000_000, n % 1_000_000_000 / 1000]);
    };
    let words = ((nfds as usize) + 63) / 64;
    let rd = |p: u64| -> Result<Vec<u64>, i64> { if p == 0 { Ok(vec![0; words]) } else { (0..words).map(|i| get::<u64>(p + i as u64 * 8)).collect() } };
    let (rs, ws, xs) = match (rd(r), rd(w), rd(x)) { (Ok(a), Ok(b), Ok(c)) => (a, b, c), (Err(e), _, _) | (_, Err(e), _) | (_, _, Err(e)) => return e };
    let mut ro = vec![0u64; words]; let mut wo = vec![0u64; words]; let mut xo = vec![0u64; words];
    let mut ready = 0;
    let mut watch = Vec::new();
    for fd in 0..nfds as usize {
        let (wi, bit) = (fd / 64, 1u64 << (fd % 64));
        let want_r = rs[wi] & bit != 0; let want_w = ws[wi] & bit != 0; let want_x = xs[wi] & bit != 0;
        if !(want_r || want_w || want_x) { continue; }
        let f = match get_fd(fd as u64) { Ok(f) => f, Err(e) => return e };
        let ev = file::poll(&f);
        if want_r && ev & (POLLIN | POLLHUP | POLLERR) != 0 { ro[wi] |= bit; ready += 1; }
        if want_w && ev & (POLLOUT | POLLERR) != 0 { wo[wi] |= bit; ready += 1; }
        if want_x && ev & POLLPRI != 0 { xo[wi] |= bit; ready += 1; }
        if want_x { file::poll_ack(&f, ev & POLLPRI); }
        // exactly the bits tested above: a hang-up does not make a file writable
        watch.push((f, file::POLL_EXACT | (if want_r { POLLIN | POLLHUP | POLLERR } else { 0 }) | (if want_w { POLLOUT | POLLERR } else { 0 }) | if want_x { POLLPRI } else { 0 }));
    }
    let write_back = |ro: &[u64], wo: &[u64], xo: &[u64]| {
        for i in 0..words {
            if r != 0 { let _ = put(r + i as u64 * 8, ro[i]); }
            if w != 0 { let _ = put(w + i as u64 * 8, wo[i]); }
            if x != 0 { let _ = put(x + i as u64 * 8, xo[i]); }
        }
    };
    if ready > 0 { write_back(&ro, &wo, &xo); left(); return ready; }
    match wait_deadline(ns) {
        Err(()) => { write_back(&ro, &wo, &xo); left(); 0 }
        Ok(dl) => { proc::block_current(tf, Block::Files(watch, dl)); 0 }
    }
}

fn sys_epoll_create(flags: u32) -> i64 {
    if flags & !O_CLOEXEC != 0 { return EINVAL; }
    let f = file::new_file(FileKind::Epoll(crate::fs::epoll::Epoll::new()), file::O_RDWR, "anon_inode:[eventpoll]");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn epoll_of(fd: u64) -> Result<crate::fs::epoll::EpollRef, i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    if let FileKind::Epoll(e) = &g.kind { Ok(e.clone()) } else { Err(EINVAL) }
}

/// struct epoll_event: without padding on x86_64 alone.
pub const EVENT: usize = if cfg!(target_arch = "x86_64") { 12 } else { 16 };

fn sys_epoll_ctl(epfd: u64, op: u32, fd: u64, ev: u64) -> i64 {
    let ep = match epoll_of(epfd) { Ok(e) => e, Err(e) => return e };
    let target = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if epfd == fd { return EINVAL; }
    let (events, data) = if op == 2 { (0, 0) } else {
        let b: [u8; EVENT] = match get(ev) { Ok(b) => b, Err(e) => return e };
        (u32::from_le_bytes(b[0..4].try_into().unwrap()), u64::from_le_bytes(b[EVENT - 8..].try_into().unwrap()))
    };
    crate::fs::epoll::ctl(&ep, op, fd as i32, &target, events, data)
}

fn sys_epoll_wait(tf: &mut TrapFrame, epfd: u64, out: u64, max: i32, timeout: i64) -> i64 {
    if max <= 0 { return EINVAL; }
    let ep = match epoll_of(epfd) { Ok(e) => e, Err(e) => return e };
    let events = ep.lock().take(max as usize);
    for (n, (r, data)) in events.iter().enumerate() {
        let mut b = [0u8; EVENT];
        b[0..4].copy_from_slice(&r.to_le_bytes());
        b[EVENT - 8..].copy_from_slice(&data.to_le_bytes());
        if let Err(e) = put_bytes(out + (n * EVENT) as u64, &b) { return e; }
    }
    if !events.is_empty() { return events.len() as i64; }
    match wait_deadline(timeout) {
        Err(()) => 0,
        // the set itself is watched, so descriptors added meanwhile count too
        Ok(dl) => { proc::block_current(tf, Block::Epoll(ep, dl)); 0 }
    }
}

fn sys_eventfd(init: u64, flags: u32) -> i64 {
    if flags & !(1 | O_NONBLOCK | O_CLOEXEC) != 0 { return EINVAL; }
    let init = init as u32 as u64;
    let e = Arc::new(spin::Mutex::new(EventFd { count: init, semaphore: flags & 1 != 0, writes: 0 }));
    let f = file::new_file(FileKind::EventFd(e), file::O_RDWR | (flags & O_NONBLOCK), "anon_inode:[eventfd]");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}
