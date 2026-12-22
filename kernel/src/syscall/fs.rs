//! File and filesystem system calls.
use super::*;
use crate::fs::file::{self, Epoll, EpollItem, EventFd, FileKind, O_ACCMODE, O_APPEND, O_CLOEXEC, O_CREAT, O_DIRECTORY, O_EXCL, O_NOFOLLOW,
    O_NONBLOCK, O_PATH, O_RDONLY, O_TRUNC, O_WRONLY, POLLERR, POLLHUP, POLLIN, POLLNVAL, POLLOUT};
use crate::fs::vfs::{Device, Kind, Node};
use crate::proc::Block;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec;

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, _f: u64) -> i64 {
    match n {
        0 => sys_read(tf, a, b, c),
        1 => sys_write(tf, a, b, c),
        188..=190 => sys_setxattr(n - 188, a, b, c, d, e),
        191..=193 => sys_getxattr(n - 191, a, b, c, d),
        194..=196 => sys_listxattr(n - 194, a, b, c),
        197..=199 => sys_removexattr(n - 197, a, b),
        2 => sys_openat(AT_FDCWD, a, b as u32, c as u32),
        3 => close_fd(a),
        4 => sys_fstatat(AT_FDCWD, a, b, 0),
        5 => sys_fstat(a, b),
        6 => sys_fstatat(AT_FDCWD, a, b, AT_SYMLINK_NOFOLLOW),
        7 => sys_poll(tf, a, b, c as i32 as i64),
        8 => sys_lseek(a, b as i64, c as u32),
        16 => sys_ioctl(tf, a, b as u32, c),
        17 => sys_pread(tf, a, b, c, d as i64, false),
        18 => sys_pread(tf, a, b, c, d as i64, true),
        19 => sys_readv(tf, a, b, c, -1),
        20 => sys_writev(tf, a, b, c, -1),
        21 => sys_faccessat(AT_FDCWD, a, b as u32),
        22 => sys_pipe(a, 0),
        23 => sys_select(tf, a as i32, b, c, d, e, false),
        32 => match get_fd(a) { Ok(f) => alloc_fd(f, false), Err(e) => e },
        33 => sys_dup3(a, b, 0, true),
        40 => sys_sendfile(tf, a, b, c, d),
        72 => sys_fcntl(a, b as u32, c),
        // sync, syncfs, fsync, fdatasync: commit the changes to the root journal
        162 | 306 | 74 | 75 => crate::fs::persist::sync(false),
        73 | 187 | 221 | 277 => 0, // flock, readahead, fadvise, sync_file_range
        76 => sys_truncate(a, b as i64),
        77 => sys_ftruncate(a, b as i64),
        78 => sys_getdents(a, b, c, false),
        79 => sys_getcwd(a, b),
        80 => sys_chdir(a),
        81 => sys_fchdir(a),
        82 => sys_renameat(AT_FDCWD, a, AT_FDCWD, b, 0),
        83 => sys_mkdirat(AT_FDCWD, a, b as u32),
        84 => sys_unlinkat(AT_FDCWD, a, AT_REMOVEDIR),
        85 => sys_openat(AT_FDCWD, a, (O_CREAT | O_WRONLY | O_TRUNC) as u32, b as u32),
        86 => sys_linkat(AT_FDCWD, a, AT_FDCWD, b),
        87 => sys_unlinkat(AT_FDCWD, a, 0),
        88 => sys_symlinkat(a, AT_FDCWD, b),
        89 => sys_readlinkat(AT_FDCWD, a, b, c),
        90 => sys_fchmodat(AT_FDCWD, a, b as u32),
        91 => sys_fchmod(a, b as u32),
        92 => sys_fchownat(AT_FDCWD, a, b as u32, c as u32, 0),
        93 => sys_fchown(a, b as u32, c as u32),
        94 => sys_fchownat(AT_FDCWD, a, b as u32, c as u32, AT_SYMLINK_NOFOLLOW),
        95 => proc::with_current(|p| { let o = p.umask; p.umask = a as u32 & 0o777; o as i64 }),
        132 => sys_utime(AT_FDCWD, a, b, 1),
        133 => sys_mknodat(AT_FDCWD, a, b as u32),
        137 => sys_statfs(Some(a), None, b),
        138 => sys_statfs(None, Some(a), b),
        161 => sys_chroot(a),
        165 => sys_mount(a, b, c, d, e),
        166 => sys_umount(a, b),
        213 => sys_epoll_create(0),
        217 => sys_getdents(a, b, c, true),
        232 => sys_epoll_wait(tf, a, b, c as i32, d as i32 as i64),
        233 => sys_epoll_ctl(a, b as u32, c, d),
        235 => sys_utime(AT_FDCWD, a, b, 2),
        257 => sys_openat(a as i64, b, c as u32, d as u32),
        258 => sys_mkdirat(a as i64, b, c as u32),
        259 => sys_mknodat(a as i64, b, c as u32),
        260 => sys_fchownat(a as i64, b, c as u32, d as u32, e),
        262 => sys_fstatat(a as i64, b, c, d),
        263 => sys_unlinkat(a as i64, b, c),
        264 => sys_renameat(a as i64, b, c as i64, d, 0),
        265 => sys_linkat(a as i64, b, c as i64, d),
        266 => sys_symlinkat(a, b as i64, c),
        267 => sys_readlinkat(a as i64, b, c, d),
        268 => sys_fchmodat(a as i64, b, c as u32),
        269 | 439 => sys_faccessat(a as i64, b, c as u32),
        270 => sys_select(tf, a as i32, b, c, d, e, true),
        271 => { let ms = match timespec_ms(c) { Ok(m) => m, Err(e) => return e }; sys_poll(tf, a, b, ms) }
        280 => sys_utimensat(a as i64, b, c, d),
        281 | 441 => sys_epoll_wait(tf, a, b, c as i32, d as i32 as i64),
        284 => sys_eventfd(a, 0),
        285 => sys_fallocate(a, b as u32, c as i64, d as i64),
        290 => sys_eventfd(a, b as u32),
        291 => sys_epoll_create(a as u32),
        292 => sys_dup3(a, b, c as u32, false),
        293 => sys_pipe(a, b as u32),
        // preadv, pwritev and their v2 forms (-1: the file's own position)
        295 => sys_prwv(tf, a, b, c, d as i64, false),
        296 => sys_prwv(tf, a, b, c, d as i64, true),
        327 => if d as i64 == -1 { sys_readv(tf, a, b, c, -1) } else { sys_prwv(tf, a, b, c, d as i64, false) },
        328 => if d as i64 == -1 { sys_writev(tf, a, b, c, -1) } else { sys_prwv(tf, a, b, c, d as i64, true) },
        316 => sys_renameat(a as i64, b, c as i64, d, e as u32),
        326 => ENOSYS, // copy_file_range: callers fall back to read/write
        _ => ENOSYS,
    }
}

// ------------------------------------------------------------ stat

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Stat {
    dev: u64, ino: u64, nlink: u64, mode: u32, uid: u32, gid: u32, _pad0: u32, rdev: u64, size: i64, blksize: i64, blocks: i64,
    atime: i64, atime_ns: i64, mtime: i64, mtime_ns: i64, ctime: i64, ctime_ns: i64, _unused: [i64; 3],
}

fn rdev_of(d: Device) -> u64 {
    let (maj, min) = match d {
        Device::Null => (1, 3), Device::Zero => (1, 5), Device::Full => (1, 7), Device::Random => (1, 8), Device::Kmsg => (1, 11),
        Device::Console => (5, 1), Device::Vt(n) => (4, n as u64 + 1), Device::Fb => (29, 0), Device::Kbd => (10, 150), Device::Tun => (10, 200),
        Device::Blk(b) => return crate::drivers::block::rdev(b as usize),
        Device::BootFile(_) | Device::Attr(_) => return 0,
        Device::Snd(d) => (116, match d { 0 => 0, 1 => 16, 3 => 24, _ => 33 }),
        Device::Usb(u) => (189, ((u >> 8) as u64).saturating_sub(1) * 128 + ((u & 0xFF) as u64).saturating_sub(1)),
        Device::Input(i) => (13, 64 + i as u64),
        Device::Ptmx => (5, 2),
        Device::Dri => (226, 0),
        Device::PtyM(i) => (128 + (i as u64 >> 8), i as u64 & 0xff),
        Device::Pts(i) => (136 + (i as u64 >> 8), i as u64 & 0xff),
    };
    (maj << 8) | min
}

pub fn stat_node(n: &Node) -> Stat {
    let tb = n.type_bits();
    let size = n.size();
    let g = n.inner.lock();
    let rdev = if let Kind::Dev(d) = g.kind { rdev_of(d) } else { 0 };
    let dev = if matches!(g.kind, Kind::Proc(_)) { 3 } else { 1 };
    Stat {
        dev, ino: n.ino, nlink: g.nlink as u64, mode: tb | g.mode, uid: g.uid, gid: g.gid, rdev, size: size as i64, blksize: 4096,
        blocks: ((size + 511) / 512) as i64, atime: g.mtime as i64, mtime: g.mtime as i64, ctime: g.mtime as i64, ..Default::default()
    }
}

fn stat_file(f: &FileRef) -> Stat {
    if let Some(n) = file::node_of(f) { return stat_node(&n); }
    let g = f.lock();
    let (mode, size, ino) = match &g.kind {
        FileKind::Snapshot(d) => (vfs::S_IFREG | 0o444, d.len() as i64, 0),
        FileKind::Socket(s) => (0o140000 | 0o777, 0, s.id as u64),
        FileKind::PipeRead(p) | FileKind::PipeWrite(p) => (vfs::S_IFIFO | 0o600, p.lock().buf.len() as i64, Arc::as_ptr(p) as u64 & 0xffffff),
        _ => (0o600, 0, 0),
    };
    let now = crate::time::now() as i64;
    Stat { dev: 8, ino, nlink: 1, mode, size, blksize: 4096, atime: now, mtime: now, ctime: now, ..Default::default() }
}

fn sys_fstat(fd: u64, out: u64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    match put(out, stat_file(&f)) { Ok(()) => 0, Err(e) => e }
}

fn sys_fstatat(dirfd: i64, p: u64, out: u64, flags: u64) -> i64 {
    let s = match ustr(p) { Ok(s) => s, Err(e) => return e };
    if s.is_empty() {
        if flags & AT_EMPTY_PATH != 0 { return if dirfd == AT_FDCWD { match vfs::lookup(&real(&cwd()), true) { Ok(n) => match put(out, stat_node(&n)) { Ok(()) => 0, Err(e) => e }, Err(e) => e } } else { sys_fstat(dirfd as u64, out) }; }
        return ENOENT;
    }
    let (_, r) = match resolve_at(dirfd, &s) { Ok(x) => x, Err(e) => return e };
    match vfs::lookup(&r, flags & AT_SYMLINK_NOFOLLOW == 0) {
        Ok(n) => match put(out, stat_node(&n)) { Ok(()) => 0, Err(e) => e },
        Err(e) => e,
    }
}

fn sys_statfs(path: Option<u64>, fd: Option<u64>, out: u64) -> i64 {
    let node = if let Some(p) = path {
        let (_, r) = match upath_at(AT_FDCWD, p) { Ok(x) => x, Err(e) => return e };
        match vfs::lookup(&r, true) { Ok(n) => Some(n), Err(e) => return e }
    } else { match get_fd(fd.unwrap()) { Ok(f) => file::node_of(&f), Err(e) => return e } };
    let procfs = node.as_ref().map(|n| matches!(n.inner.lock().kind, Kind::Proc(_)) || n.ino == vfs::PROC_ROOT_INO.load(core::sync::atomic::Ordering::Relaxed)).unwrap_or(false);
    let (total, free) = crate::mm::pmm::stats();
    let mut s = [0i64; 15];
    s[0] = if procfs { 0x9fa0 } else { 0x01021994 }; // PROC_SUPER_MAGIC / TMPFS_MAGIC
    s[1] = 4096;
    s[2] = total as i64; s[3] = free as i64; s[4] = free as i64;
    s[5] = 1 << 20; s[6] = 1 << 19;
    s[8] = 255; s[9] = 4096;
    let vol = node.as_ref().map(|n| n.inner.lock().vol).unwrap_or(0);
    if vol != 0 {
        if let Some((magic, bs, blocks, freeb)) = crate::fs::volume::statfs(vol) {
            s[0] = magic; s[1] = bs as i64; s[9] = bs as i64;
            s[2] = blocks as i64; s[3] = freeb as i64; s[4] = freeb as i64;
            s[5] = 0; s[6] = 0;
        }
        return match put(out, s) { Ok(()) => 0, Err(e) => e };
    }
    let on_disk = node.as_ref().map(|n| n.inner.lock().on_disk).unwrap_or(false);
    if on_disk {
        if let Some((bs, blocks, freeb, inodes, freei)) = crate::fs::diskroot::statfs() {
            s[0] = 0xEF53; // EXT2/3/4_SUPER_MAGIC
            s[1] = bs as i64; s[9] = bs as i64;
            s[2] = blocks as i64; s[3] = freeb as i64; s[4] = freeb as i64;
            s[5] = inodes as i64; s[6] = freei as i64;
        }
    }
    match put(out, s) { Ok(()) => 0, Err(e) => e }
}

// ------------------------------------------------------------ open / read / write

fn parent_writable(real_path: &str) -> Result<(), i64> {
    let (parent, _) = vfs::split_parent(real_path);
    let dir = vfs::lookup(&parent, true)?;
    if !dir.is_dir() { return Err(ENOTDIR); }
    let (uid, gid) = creds();
    if !vfs::access(&dir, uid, gid, 3) { return Err(EACCES); }
    Ok(())
}

fn umask() -> u32 { proc::with_current(|p| p.umask) }

fn sys_openat(dirfd: i64, p: u64, flags: u32, mode: u32) -> i64 {
    let (vpath, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    let (uid, gid) = creds();
    let follow = flags & O_NOFOLLOW == 0;
    // the creator gets the access it asked for, whatever the new mode
    let mut created = false;
    let node = match vfs::lookup(&path, follow) {
        Ok(n) => {
            if flags & O_CREAT != 0 && flags & O_EXCL != 0 { return EEXIST; }
            if !follow && matches!(n.inner.lock().kind, Kind::Symlink(_)) && flags & O_PATH == 0 { return -40; }
            n
        }
        Err(ENOENT) if flags & O_CREAT != 0 => {
            if let Err(e) = parent_writable(&path) { return e; }
            created = true;
            match vfs::create(&path, Kind::File(Vec::new()), mode & 0o7777 & !umask(), uid, gid) { Ok(n) => n, Err(e) => return e }
        }
        Err(e) => return e,
    };
    if matches!(node.inner.lock().kind, Kind::Socket(_)) && flags & O_PATH == 0 { return -6; } // ENXIO
    let is_dir = node.is_dir();
    if flags & O_DIRECTORY != 0 && !is_dir { return ENOTDIR; }
    let acc = flags & O_ACCMODE;
    if flags & O_PATH == 0 {
        if is_dir && acc != O_RDONLY { return EISDIR; }
        let want = match acc { O_RDONLY => 4, O_WRONLY => 2, _ => 6 };
        if !created && !vfs::access(&node, uid, gid, want) { return EACCES; }
        if flags & O_TRUNC != 0 && acc != O_RDONLY {
            let mut g = node.inner.lock();
            if let Kind::File(d) = &mut g.kind { d.clear(); g.loaded = true; g.mtime = crate::time::now(); g.mark(0); }
            if g.vol != 0 && matches!(&g.kind, Kind::Shm(o) if o.is_paged()) { g.kind = Kind::File(Vec::new()); g.dirty_from = crate::fs::vfs::CLEAN; g.mark(0); }
            if let Kind::Shm(o) = &g.kind { o.truncate(0); g.mtime = crate::time::now(); g.mark(0); }
        }
        vfs::ensure(&node);
    }
    let dev = if let Kind::Dev(d) = node.inner.lock().kind { Some(d) } else { None };
    let (node, path) = match dev {
        // /dev/tty is the caller's controlling terminal: a pty slave if it has one
        Some(Device::Console) if path == "/dev/tty" => {
            let sid = proc::with_current(|p| p.sid);
            let p = match (crate::pty::ctty_of(sid), crate::tty::ctty_of(sid)) {
                (Some(i), _) => Some(alloc::format!("/dev/pts/{}", i)),
                (None, Some(v)) => Some(alloc::format!("/dev/tty{}", v + 1)),
                _ => None,
            };
            match p.and_then(|p| vfs::lookup(&p, true).ok().map(|n| (n, p))) { Some(x) => x, None => (node, path) }
        }
        Some(Device::Ptmx) if flags & O_PATH == 0 => {
            let i = match crate::pty::alloc(uid) { Ok(i) => i, Err(e) => return e };
            (vfs::Node::new(Kind::Dev(Device::PtyM(i)), 0o620, uid, 5), path)
        }
        _ => (node, path),
    };
    if let Some(n) = { let k = node.inner.lock(); if let Kind::Dev(d) = k.kind { d.vt() } else { None } } {
        if flags & O_PATH == 0 { crate::tty::open(n, flags & 0o400 != 0); }
    }
    if let Kind::Dev(Device::Pts(i)) = node.inner.lock().kind {
        if flags & O_PATH == 0 && !crate::pty::slave_open(i, flags & 0o400 != 0) { return -5; } // EIO: locked or no master
    }
    let f = file::open_node(node, path, flags & !(O_CREAT | O_EXCL | O_TRUNC | O_CLOEXEC));
    if proc::with_current(|p| p.mnt_ns.is_some() && p.root == "/") {
        f.lock().vpath = Some(super::process::canonical(&vpath));
    }
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn sigpipe(r: i64) -> i64 {
    if r == EPIPE { crate::proc::signal::send(proc::current_pid(), 13); }
    r
}

fn sys_read(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let fl = f.lock().flags;
    if fl & O_ACCMODE == O_WRONLY || fl & O_PATH != 0 { return EBADF; }
    let s = match uslice_mut(buf, len.min(1 << 24) as usize) { Ok(s) => s, Err(e) => return e };
    let io = file::read(&f, s);
    io_result(tf, io)
}

fn sys_write(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let fl = f.lock().flags;
    if (fl & O_ACCMODE == O_RDONLY && !file::is_tty(&f) && !matches!(f.lock().kind, FileKind::Socket(_) | FileKind::EventFd(_) | FileKind::PipeWrite(_))) || fl & O_PATH != 0 { return EBADF; }
    let s = match uslice(buf, len.min(1 << 24) as usize) { Ok(s) => s, Err(e) => return e };
    let io = file::write(&f, s);
    let r = io_result(tf, io);
    sigpipe(r)
}

fn seekable(f: &FileRef) -> bool {
    match &f.lock().kind {
        FileKind::Node(n) => matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_) | Kind::Dev(Device::Fb) | Kind::Dev(Device::Kmsg) | Kind::Dev(Device::Blk(_)) | Kind::Dev(Device::BootFile(_))),
        FileKind::Snapshot(_) => true,
        _ => false,
    }
}

fn sys_pread(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64, off: i64, write: bool) -> i64 {
    if off < 0 { return EINVAL; }
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if !seekable(&f) { return ESPIPE; }
    let saved = f.lock().offset;
    f.lock().offset = off as u64;
    let appending = f.lock().flags & O_APPEND;
    f.lock().flags &= !O_APPEND;
    let r = if write {
        match uslice(buf, len.min(1 << 24) as usize) { Ok(s) => io_result(tf, file::write(&f, s)), Err(e) => e }
    } else {
        match uslice_mut(buf, len.min(1 << 24) as usize) { Ok(s) => io_result(tf, file::read(&f, s)), Err(e) => e }
    };
    let mut g = f.lock();
    g.offset = saved;
    g.flags |= appending;
    r
}

fn iovecs(iov: u64, cnt: u64) -> Result<Vec<(u64, u64)>, i64> {
    if cnt > 1024 { return Err(EINVAL); }
    let mut v = Vec::with_capacity(cnt as usize);
    for i in 0..cnt { let x: [u64; 2] = get(iov + i * 16)?; v.push((x[0], x[1])); }
    Ok(v)
}

fn sys_prwv(tf: &mut TrapFrame, fd: u64, iov: u64, cnt: u64, off: i64, write: bool) -> i64 {
    if off < 0 { return EINVAL; }
    let v = match iovecs(iov, cnt) { Ok(v) => v, Err(e) => return e };
    if v.is_empty() { return match get_fd(fd) { Ok(_) => 0, Err(e) => e }; }
    let mut total = 0i64;
    for (base, len) in v {
        if len == 0 { continue; }
        let r = sys_pread(tf, fd, base, len, off + total, write);
        if r < 0 { return if total > 0 { total } else { r }; }
        total += r;
        if (r as u64) < len { break; }
    }
    total
}

fn sys_readv(tf: &mut TrapFrame, fd: u64, iov: u64, cnt: u64, _off: i64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let v = match iovecs(iov, cnt) { Ok(v) => v, Err(e) => return e };
    let mut total = 0i64;
    for (base, len) in v {
        if len == 0 { continue; }
        let s = match uslice_mut(base, len as usize) { Ok(s) => s, Err(e) => return if total > 0 { total } else { e } };
        match file::read(&f, s) {
            Io::Done(n) if n < 0 => return if total > 0 { total } else { n },
            Io::Done(n) => { total += n; if (n as u64) < len { break; } }
            Io::Block(b) => { if total == 0 { proc::block_current(tf, b); return 0; } break; }
        }
    }
    total
}

fn sys_writev(tf: &mut TrapFrame, fd: u64, iov: u64, cnt: u64, _off: i64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let v = match iovecs(iov, cnt) { Ok(v) => v, Err(e) => return e };
    // sockets and pipes: gather into one write so records are not split
    let gather = !matches!(f.lock().kind, FileKind::Node(_));
    if gather {
        let mut buf = Vec::new();
        for (base, len) in &v { match uslice(*base, *len as usize) { Ok(s) => buf.extend_from_slice(s), Err(e) => return e } }
        let r = io_result(tf, file::write(&f, &buf));
        return sigpipe(r);
    }
    let mut total = 0i64;
    for (base, len) in v {
        if len == 0 { continue; }
        let s = match uslice(base, len as usize) { Ok(s) => s, Err(e) => return if total > 0 { total } else { e } };
        match file::write(&f, s) {
            Io::Done(n) if n < 0 => return if total > 0 { total } else { sigpipe(n) },
            Io::Done(n) => { total += n; if (n as u64) < len { break; } }
            Io::Block(b) => { if total == 0 { proc::block_current(tf, b); return 0; } break; }
        }
    }
    total
}

fn sys_sendfile(tf: &mut TrapFrame, out: u64, inp: u64, offp: u64, count: u64) -> i64 {
    let fo = match get_fd(out) { Ok(f) => f, Err(e) => return e };
    let fi = match get_fd(inp) { Ok(f) => f, Err(e) => return e };
    if file::poll(&fo) & POLLOUT == 0 {
        if fo.lock().flags & O_NONBLOCK != 0 { return EAGAIN; }
        proc::block_current(tf, Block::Files(vec![(fo, POLLOUT)], 0));
        return 0;
    }
    let mut buf = vec![0u8; count.min(256 * 1024) as usize];
    let saved = fi.lock().offset;
    if offp != 0 { match get::<i64>(offp) { Ok(o) => fi.lock().offset = o as u64, Err(e) => return e } }
    let n = match file::read(&fi, &mut buf) {
        Io::Done(n) if n < 0 => return n,
        Io::Done(n) => n as usize,
        Io::Block(b) => { if offp != 0 { fi.lock().offset = saved; } proc::block_current(tf, b); return 0; }
    };
    let w = match file::write(&fo, &buf[..n]) { Io::Done(w) => w, Io::Block(_) => 0 };
    let w = if w < 0 { if offp != 0 { fi.lock().offset = saved; } return sigpipe(w); } else { w as usize };
    if w < n && seekable(&fi) { fi.lock().offset -= (n - w) as u64; }
    if offp != 0 { let end = fi.lock().offset; let _ = put(offp, end as i64); fi.lock().offset = saved; }
    w as i64
}

fn sys_lseek(fd: u64, off: i64, whence: u32) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let mut g = f.lock();
    let size: Result<i64, i64> = match &g.kind {
        FileKind::Node(n) => match &n.inner.lock().kind {
            Kind::File(d) => Ok(d.len() as i64),
            Kind::Shm(o) => Ok(o.size() as i64),
            Kind::Dir(_) => Ok(0),
            Kind::Dev(Device::Fb) => Ok(crate::drivers::fbdev::info().map(|i| (i.pitch * i.height) as i64).unwrap_or(0)),
            Kind::Dev(Device::Blk(b)) => Ok(crate::drivers::block::size(*b as usize) as i64),
            Kind::Dev(Device::BootFile(i)) => Ok(crate::fs::persist::boot_file(*i).len() as i64),
            Kind::Dev(_) => Err(0),
            _ => Ok(0),
        },
        FileKind::Snapshot(d) => Ok(d.len() as i64),
        _ => Err(ESPIPE),
    };
    let size = match size { Ok(s) => s, Err(e) => return e };
    let new = match whence { 0 => off, 1 => g.offset as i64 + off, 2 => size + off, 3 => if off < size { off } else { return -6 }, 4 => size, _ => return EINVAL };
    if new < 0 { return EINVAL; }
    g.offset = new as u64;
    new
}

fn sys_truncate(p: u64, len: i64) -> i64 {
    let (_, r) = match upath_at(AT_FDCWD, p) { Ok(x) => x, Err(e) => return e };
    let n = match vfs::lookup(&r, true) { Ok(n) => n, Err(e) => return e };
    let (uid, gid) = creds();
    if !vfs::access(&n, uid, gid, 2) { return EACCES; }
    truncate_node(&n, len)
}

fn truncate_node(n: &Node, len: i64) -> i64 {
    if len < 0 { return EINVAL; }
    if len == 0 { n.inner.lock().loaded = true; } else { vfs::ensure(n); }
    let mut g = n.inner.lock();
    if !crate::fs::volume::unpage(&mut g) { return -12; }
    match &mut g.kind {
        Kind::File(d) => { let from = d.len().min(len as usize); if !vfs::grow(d, len as usize) { return -28; } d.truncate(len as usize); g.mtime = crate::time::now(); g.mark(from); 0 }
        Kind::Shm(o) => { o.truncate(len as u64); g.mtime = crate::time::now(); g.mark(len as usize); 0 }
        Kind::Dir(_) => EISDIR,
        _ => EINVAL,
    }
}

/// fallocate: storage is memory, so only the size matters: mode 0 grows
/// the file to off+len (memfd users such as xkbcommon rely on it).
fn sys_fallocate(fd: u64, mode: u32, off: i64, len: i64) -> i64 {
    if off < 0 || len <= 0 { return EINVAL; }
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if f.lock().flags & O_ACCMODE == O_RDONLY { return EBADF; }
    let Some(n) = file::node_of(&f) else { return -19 };
    if mode & 1 != 0 { return 0; } // FALLOC_FL_KEEP_SIZE
    if mode != 0 { return -95; }   // punch hole, collapse...: EOPNOTSUPP
    let end = off.saturating_add(len);
    let cur = match &n.inner.lock().kind { Kind::File(d) => d.len() as i64, Kind::Shm(o) => o.size() as i64, Kind::Dir(_) => return EISDIR, _ => return -19 };
    if end > cur { truncate_node(&n, end) } else { 0 }
}

fn sys_ftruncate(fd: u64, len: i64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if f.lock().flags & O_ACCMODE == O_RDONLY { return EINVAL; }
    match file::node_of(&f) { Some(n) => truncate_node(&n, len), None => EINVAL }
}

// ------------------------------------------------------------ descriptors

fn sys_pipe(out: u64, flags: u32) -> i64 {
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
    let f = match get_fd(old) { Ok(f) => f, Err(e) => return e };
    if new as usize >= proc::with_current(|p| p.nofile.0) { return EBADF; }
    if old == new { return if dup2 { new as i64 } else { EINVAL }; }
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

fn sys_fcntl(fd: u64, cmd: u32, arg: u64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let files = proc::with_current(|p| p.files.clone());
    match cmd {
        0 => alloc_fd_from(f, false, arg as usize),
        1030 => alloc_fd_from(f, true, arg as usize),
        1 => files.lock().cloexec.get(fd as usize).map(|&c| c as i64).unwrap_or(0),
        2 => { if let Some(c) = files.lock().cloexec.get_mut(fd as usize) { *c = arg & 1 != 0; } 0 }
        3 => f.lock().flags as i64,
        4 => {
            let mut g = f.lock();
            let keep = O_ACCMODE | O_PATH | O_DIRECTORY;
            g.flags = (g.flags & keep) | (arg as u32 & (O_NONBLOCK | O_APPEND | 0o40000 | 0o1000000));
            0
        }
        5 => { // F_GETLK: nothing is ever locked
            if let Ok(mut l) = get::<[u8; 32]>(arg) { l[0..2].copy_from_slice(&2i16.to_le_bytes()); let _ = put(arg, l); }
            0
        }
        6 | 7 | 36 | 37 | 38 => 0, // F_SETLK/F_SETLKW/OFD locks: advisory, single user of the file
        8 | 9 | 10 | 11 => 0,
        1024 | 1025 => 0, // F_SETLEASE/F_GETLEASE
        1031 | 1032 => file::PIPE_CAP as i64,
        1033 | 1034 => 0, // seals
        _ => EINVAL,
    }
}

fn sys_ioctl(tf: &mut TrapFrame, fd: u64, req: u32, arg: u64) -> i64 {
    let _ = tf;
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    // generic
    match req {
        0x5421 => { // FIONBIO
            let on = match get::<i32>(arg) { Ok(v) => v != 0, Err(e) => return e };
            let mut g = f.lock();
            if on { g.flags |= O_NONBLOCK; } else { g.flags &= !O_NONBLOCK; }
            return 0;
        }
        0x5452 => { // FIOASYNC: the flag is kept (F_GETFL shows it); nobody is sent SIGIO.
            // nginx refuses to start its workers when this fails, and then polls anyway
            const O_ASYNC: u32 = 0o20000;
            let on = match get::<i32>(arg) { Ok(v) => v != 0, Err(e) => return e };
            let mut g = f.lock();
            if on { g.flags |= O_ASYNC; } else { g.flags &= !O_ASYNC; }
            return 0;
        }
        0x5451 | 0x5450 => {
            let files = proc::with_current(|p| p.files.clone());
            if let Some(c) = files.lock().cloexec.get_mut(fd as usize) { *c = req == 0x5451; }
            return 0;
        }
        _ => {}
    }
    let sock = if let FileKind::Socket(s) = &f.lock().kind { Some(s.clone()) } else { None };
    if let Some(s) = sock {
        if req == 0x541B { return match put(arg, crate::net::socket::pending_bytes(&s) as i32) { Ok(()) => 0, Err(e) => e }; }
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
            let dev = if req == crate::net::ioctl::SIOCADDRT || req == crate::net::ioctl::SIOCDELRT {
                let p = u64::from_le_bytes(buf[88..96].try_into().unwrap());
                if p != 0 { ustr(p).ok() } else { None }
            } else { None };
            let r = crate::net::ioctl::ioctl(req, &mut buf, creds().0, dev);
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
            FileKind::PipeRead(p) => Some(p.lock().buf.len()),
            FileKind::Inotify(i) => Some(i.lock().queue.len()),
            FileKind::EventFd(_) | FileKind::TimerFd(_) => Some(8),
            FileKind::Snapshot(v) => Some(v.len().saturating_sub(g.offset as usize)),
            FileKind::Node(n) => {
                let dev = matches!(n.inner.lock().kind, Kind::Dev(_) | Kind::Dir(_) | Kind::Socket(_));
                if dev { None } else { Some(n.size().saturating_sub(g.offset) as usize) }
            }
            _ => None,
        };
        drop(g);
        if let Some(n) = n { return match put(arg, n.min(i32::MAX as usize) as i32) { Ok(()) => 0, Err(e) => e }; }
    }
    match &f.lock().kind {
        _ => {}
    }
    let dev = file::node_of(&f).and_then(|n| if let Kind::Dev(d) = n.inner.lock().kind { Some(d) } else { None });
    match dev {
        Some(d @ (Device::Console | Device::Vt(_))) => tty_ioctl(d.vt().unwrap_or(0), req, arg),
        Some(Device::PtyM(i)) => pty_ioctl(i, true, req, arg),
        Some(Device::Pts(i)) => pty_ioctl(i, false, req, arg),
        Some(Device::Fb) => match req {
            0x4600 => match crate::drivers::fbdev::vscreeninfo() { Some(v) => match put_bytes(arg, &v) { Ok(()) => 0, Err(e) => e }, None => ENODEV },
            0x4602 => match crate::drivers::fbdev::fscreeninfo() { Some(v) => match put_bytes(arg, &v) { Ok(()) => 0, Err(e) => e }, None => ENODEV },
            0x4601 | 0x4606 | 0x4611 | 0x4604 | 0x4605 => 0,
            _ => ENOTTY,
        },
        Some(Device::Dri) => crate::drivers::drm::ioctl(&f, req as u64, arg),
        Some(Device::Snd(d)) => {
            let (key, nonblock, append) = { let g = f.lock(); (&*g as *const crate::fs::file::OpenFile as usize, g.flags & O_NONBLOCK != 0, g.flags & O_APPEND != 0) };
            match crate::drivers::sound::ioctl(d, key, req as u64, arg, nonblock, append) {
                crate::drivers::sound::Ioctl::Done(v) => v,
                crate::drivers::sound::Ioctl::Block(dl) => { proc::block_current(tf, proc::Block::Files(alloc::vec![(f.clone(), 4)], dl)); 0 }
            }
        }
        Some(Device::Usb(u)) => {
            let (key, nonblock) = { let g = f.lock(); (&*g as *const crate::fs::file::OpenFile as usize, g.flags & O_NONBLOCK != 0) };
            match crate::drivers::xhci::usbfs_ioctl(u, key, req as u64, arg, nonblock) {
                crate::drivers::xhci::UIoctl::Done(v) => v,
                crate::drivers::xhci::UIoctl::Block(dl) => { proc::block_current(tf, proc::Block::Files(alloc::vec![(f.clone(), 4)], dl)); 0 }
            }
        }
        Some(Device::Kbd) => match req { 0x4B44 => { let _ = put(arg, 0i32); 0 } 0x4B45 => 0, _ => ENOTTY },
        Some(Device::Input(i)) => match crate::drivers::input::ioctl(i as usize, req as u64, super::get::<u32>(arg).unwrap_or(0)) {
            Some((out, r)) => {
                if r >= 0 && !out.is_empty() && (req >> 30) & 2 != 0 { if let Err(e) = put_bytes(arg, &out) { return e; } }
                r
            }
            None => ENOTTY,
        },
        Some(Device::Blk(b)) => {
            let b = b as usize;
            let ss = crate::drivers::block::info(b).map(|i| i.ss).unwrap_or(512);
            let sz = crate::drivers::block::size(b);
            let r = match req {
                0x8008_1272 => put(arg, sz),                 // BLKGETSIZE64
                0x1260 => put(arg, sz / 512),                // BLKGETSIZE
                0x1268 | 0x127B => put(arg, ss as i32),      // BLKSSZGET, BLKPBSZGET
                0x8008_1270 => put(arg, ss as u64),          // BLKBSZGET
                0x4008_1271 => Ok(()),                       // BLKBSZSET
                0x125E => put(arg, 0i32),                    // BLKROGET
                0x1261 => { crate::drivers::block::flush(b); Ok(()) } // BLKFLSBUF
                0x125F => { if !is_root() { return -1; } return crate::drivers::block::rescan(b); } // BLKRRPART
                _ => return ENOTTY,
            };
            match r { Ok(()) => 0, Err(e) => e }
        }
        _ => ENOTTY,
    }
}

fn tty_ioctl(n: usize, req: u32, arg: u64) -> i64 {
    use crate::tty;
    let r = match req {
        0x5401 => { let t = tty::termios(n); put(arg, t).map(|_| 0) }
        0x5402 | 0x5403 | 0x5404 => get::<tty::Termios>(arg).map(|t| { tty::set_termios(n, t, req == 0x5404); 0 }),
        0x540F => put(arg, tty::fg(n) as i32).map(|_| 0),
        0x5410 => get::<i32>(arg).map(|g| { tty::set_fg(n, g as u32); 0 }),
        0x5413 => { let (rows, cols) = tty::winsize(n); put(arg, [rows, cols, 0u16, 0u16]).map(|_| 0) }
        0x5414 => get::<[u16; 4]>(arg).map(|w| { tty::set_winsize(n, w[0], w[1]); 0 }),
        0x541B => put(arg, tty::available(n) as i32).map(|_| 0),
        0x540B => { if arg != 1 { tty::flush_input(n); } Ok(0) } // TCFLSH
        0x540E => { let (sid, pg) = proc::with_current(|p| (p.sid, p.pgid)); tty::set_ctty(n, sid, pg); Ok(0) } // TIOCSCTTY
        0x5422 => { tty::clear_ctty(n); Ok(0) } // TIOCNOTTY
        0x5409 | 0x540A | 0x5425 | 0x5427 | 0x5428 => Ok(0), // TCSBRK, TCXONC, TCSBRKP...
        0x5429 => put(arg, proc::with_current(|p| p.sid) as i32).map(|_| 0), // TIOCGSID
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
        0x5480 => Ok(0),
        _ => Err(ENOTTY),
    };
    r.unwrap_or_else(|e| e)
}

fn pty_ioctl(i: u16, master: bool, req: u32, arg: u64) -> i64 {
    use crate::pty;
    let r = match req {
        0x5401 => put(arg, pty::termios(i)).map(|_| 0),
        0x5402 | 0x5403 | 0x5404 => get::<crate::tty::Termios>(arg).map(|t| { pty::set_termios(i, t, req == 0x5404); 0 }),
        0x540F => put(arg, pty::fg(i) as i32).map(|_| 0),                        // TIOCGPGRP
        0x5410 => get::<i32>(arg).map(|g| { pty::set_fg(i, g as u32); 0 }),       // TIOCSPGRP
        0x5413 => { let (r, c) = pty::winsize(i); put(arg, [r, c, 0u16, 0u16]).map(|_| 0) }
        0x5414 => get::<[u16; 4]>(arg).map(|w| { pty::set_winsize(i, w[0], w[1]); 0 }),
        0x541B => put(arg, pty::input_pending(i, master) as i32).map(|_| 0),      // FIONREAD
        0x540B => { pty::flush(i, arg != 1, arg != 0); Ok(0) }                     // TCFLSH
        0x540E => { let (sid, pg) = proc::with_current(|p| (p.sid, p.pgid)); pty::set_ctty(i, sid, pg); Ok(0) } // TIOCSCTTY
        0x5422 => { pty::clear_ctty(i); Ok(0) }                                    // TIOCNOTTY
        0x5429 => { let s = pty::sid(i); if s == 0 { Err(ENOTTY) } else { put(arg, s as i32).map(|_| 0) } } // TIOCGSID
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
    vfs::ensure_dir(&node);
    let mut entries: Vec<(u64, u8, String)> = {
        let g = node.inner.lock();
        let Kind::Dir(m) = &g.kind else { return ENOTDIR };
        let mut v = vec![(node.ino, 4u8, String::from(".")), (node.ino, 4u8, String::from(".."))];
        for (name, n) in m.iter() {
            let t = if Arc::ptr_eq(n, &node) { 4 } else {
                match n.inner.lock().kind { Kind::Dir(_) => 4, Kind::File(_) | Kind::Proc(_) | Kind::Shm(_) => 8, Kind::Dev(_) => 2, Kind::Symlink(_) => 10, Kind::Socket(_) => 12 }
            };
            v.push((n.ino, t, name.clone()));
        }
        v
    };
    if node.ino == vfs::PROC_ROOT_INO.load(core::sync::atomic::Ordering::Relaxed) {
        entries.push((1_000_000, 10, String::from("self")));
        for (pid, leader) in proc::PROCS.lock().iter().map(|(k, p)| (*k, p.is_leader())) {
            if pid != 0 && leader { entries.push((1_000_000 + pid as u64, 4, alloc::format!("{}", pid))); }
        }
    }
    let out = match uslice_mut(buf, len as usize) { Ok(s) => s, Err(e) => return e };
    let mut g = f.lock();
    let mut idx = g.offset as usize;
    let mut pos = 0usize;
    while idx < entries.len() {
        let (ino, t, name) = &entries[idx];
        let reclen = if is64 { (19 + name.len() + 1 + 7) & !7 } else { (18 + name.len() + 2 + 7) & !7 };
        if pos + reclen > out.len() { break; }
        let r = &mut out[pos..pos + reclen];
        r.fill(0);
        r[0..8].copy_from_slice(&ino.to_le_bytes());
        r[8..16].copy_from_slice(&((idx + 1) as u64).to_le_bytes());
        r[16..18].copy_from_slice(&(reclen as u16).to_le_bytes());
        if is64 {
            r[18] = *t;
            r[19..19 + name.len()].copy_from_slice(name.as_bytes());
        } else {
            r[18..18 + name.len()].copy_from_slice(name.as_bytes());
            r[reclen - 1] = *t;
        }
        pos += reclen;
        idx += 1;
    }
    if pos == 0 && idx < entries.len() { return EINVAL; }
    g.offset = idx as u64;
    pos as i64
}

fn sys_getcwd(buf: u64, size: u64) -> i64 {
    let c = cwd();
    if c.len() + 1 > size as usize { return ERANGE; }
    let mut v = c.into_bytes();
    v.push(0);
    match put_bytes(buf, &v) { Ok(()) => v.len() as i64, Err(e) => e }
}

fn set_cwd(virt: String, r: &str) -> i64 {
    let n = match vfs::lookup(r, true) { Ok(n) => n, Err(e) => return e };
    if !n.is_dir() { return ENOTDIR; }
    let (uid, gid) = creds();
    if !vfs::access(&n, uid, gid, 1) { return EACCES; }
    proc::with_current(|p| p.cwd = virt);
    0
}

fn sys_chdir(p: u64) -> i64 {
    let (v, r) = match upath_at(AT_FDCWD, p) { Ok(x) => x, Err(e) => return e };
    set_cwd(v, &r)
}

fn sys_fchdir(fd: u64) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let r = f.lock().path.clone();
    let root = proc::with_current(|p| p.root.clone());
    let v = file::ns_path(&f).unwrap_or_else(|| vfs::unchroot_path(&r, &root));
    set_cwd(v, &r)
}

fn sys_mkdirat(dirfd: i64, p: u64, mode: u32) -> i64 {
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    if vfs::lookup(&path, false).is_ok() { return EEXIST; }
    if let Err(e) = parent_writable(&path) { return e; }
    let (uid, gid) = creds();
    match vfs::create(&path, Kind::Dir(BTreeMap::new()), mode & 0o7777 & !umask(), uid, gid) { Ok(_) => 0, Err(e) => e }
}

fn sys_mknodat(dirfd: i64, p: u64, mode: u32) -> i64 {
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    if vfs::lookup(&path, false).is_ok() { return EEXIST; }
    if let Err(e) = parent_writable(&path) { return e; }
    let (uid, gid) = creds();
    match mode & vfs::S_IFMT {
        0 | 0o100000 => match vfs::create(&path, Kind::File(Vec::new()), mode & 0o7777 & !umask(), uid, gid) { Ok(_) => 0, Err(e) => e },
        _ => EPERM,
    }
}

fn sys_unlinkat(dirfd: i64, p: u64, flags: u64) -> i64 {
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    if let Err(e) = parent_writable(&path) { return e; }
    if vfs::is_mountpoint(&path) { return EBUSY; }
    match vfs::unlink(&path, flags & AT_REMOVEDIR != 0) { Ok(()) => 0, Err(e) => e }
}

fn sys_renameat(od: i64, a: u64, nd: i64, b: u64, flags: u32) -> i64 {
    let (_, from) = match upath_at(od, a) { Ok(x) => x, Err(e) => return e };
    let (_, to) = match upath_at(nd, b) { Ok(x) => x, Err(e) => return e };
    if let Err(e) = parent_writable(&from) { return e; }
    if let Err(e) = parent_writable(&to) { return e; }
    if flags & 1 != 0 && vfs::lookup(&to, false).is_ok() { return EEXIST; }
    if from == to { return 0; }
    match vfs::rename(&from, &to) { Ok(()) => 0, Err(e) => e }
}

fn sys_linkat(od: i64, a: u64, nd: i64, b: u64) -> i64 {
    let (_, from) = match upath_at(od, a) { Ok(x) => x, Err(e) => return e };
    let (_, to) = match upath_at(nd, b) { Ok(x) => x, Err(e) => return e };
    let n = match vfs::lookup(&from, false) { Ok(n) => n, Err(e) => return e };
    if n.is_dir() { return EPERM; }
    if let Err(e) = parent_writable(&to) { return e; }
    match vfs::link(&to, n) { Ok(()) => 0, Err(e) => e }
}

fn sys_symlinkat(t: u64, dirfd: i64, l: u64) -> i64 {
    let target = match ustr(t) { Ok(s) => s, Err(e) => return e };
    let (_, path) = match upath_at(dirfd, l) { Ok(x) => x, Err(e) => return e };
    if vfs::lookup(&path, false).is_ok() { return EEXIST; }
    if let Err(e) = parent_writable(&path) { return e; }
    let (uid, gid) = creds();
    match vfs::create(&path, Kind::Symlink(target), 0o777, uid, gid) { Ok(_) => 0, Err(e) => e }
}

fn sys_readlinkat(dirfd: i64, p: u64, buf: u64, len: u64) -> i64 {
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    let n = match vfs::lookup(&path, false) { Ok(n) => n, Err(e) => return e };
    let t = match &n.inner.lock().kind { Kind::Symlink(t) => t.clone(), _ => return EINVAL };
    let k = t.len().min(len as usize);
    match put_bytes(buf, &t.as_bytes()[..k]) { Ok(()) => k as i64, Err(e) => e }
}

fn chmod_node(n: &Node, mode: u32) -> i64 {
    let (uid, _) = creds();
    vfs::ensure_xattrs(n);
    let mut g = n.inner.lock();
    if uid != 0 && g.uid != uid { return EPERM; }
    g.mode = mode & 0o7777;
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
fn xattr_node(kind: u64, a: u64) -> Result<Arc<Node>, i64> {
    match kind {
        2 => { let f = get_fd(a)?; file::node_of(&f).ok_or(EBADF) }
        k => { let (_, path) = upath_at(AT_FDCWD, a)?; vfs::lookup(&path, k == 0) }
    }
}

/// May the caller read (`write` false) or change attribute `name` of `n`?
fn xattr_allowed(n: &Node, name: &str, write: bool) -> Result<(), i64> {
    let (uid, gid) = creds();
    if n.inner.lock().vol != 0 { return Err(ENOTSUP); }
    if name.starts_with("user.") {
        let g = n.inner.lock();
        // user attributes only on regular files and directories
        if !matches!(g.kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_)) { return Err(if write { EPERM } else { ENODATA }); }
        drop(g);
        if !vfs::access(n, uid, gid, if write { 2 } else { 4 }) { return Err(EACCES); }
        Ok(())
    } else if name.starts_with("trusted.") {
        if uid != 0 { return Err(if write { EPERM } else { ENODATA }); }
        Ok(())
    } else if name.starts_with("security.") {
        if write && uid != 0 { return Err(EPERM); }
        Ok(())
    } else if name == "system.posix_acl_access" || name == "system.posix_acl_default" {
        if write && uid != 0 && n.inner.lock().uid != uid { return Err(EPERM); }
        if name.ends_with("default") && !n.is_dir() { return Err(if write { EACCES } else { ENODATA }); }
        Ok(())
    } else {
        Err(ENOTSUP)
    }
}

fn sys_setxattr(kind: u64, a: u64, name: u64, val: u64, size: u64, flags: u64) -> i64 {
    let n = match xattr_node(kind, a) { Ok(n) => n, Err(e) => return e };
    let name = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if name.is_empty() || name.len() > 255 { return ERANGE; }
    if size > 65536 { return E2BIG; }
    let v = match uslice(val, size as usize) { Ok(s) => s.to_vec(), Err(e) => return e };
    if let Err(e) = xattr_allowed(&n, &name, true) { return e; }
    let acl = name.starts_with("system.posix_acl_");
    if acl && !v.is_empty() && !vfs::acl_valid(&v) { return EINVAL; }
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
    0
}

fn sys_getxattr(kind: u64, a: u64, name: u64, val: u64, size: u64) -> i64 {
    let n = match xattr_node(kind, a) { Ok(n) => n, Err(e) => return e };
    let name = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if let Err(e) = xattr_allowed(&n, &name, false) { return e; }
    vfs::ensure_xattrs(&n);
    let v = match n.inner.lock().xattrs.iter().find(|x| x.0 == name) { Some(x) => x.1.clone(), None => return ENODATA };
    if size == 0 { return v.len() as i64; }
    if (size as usize) < v.len() { return ERANGE; }
    match put_bytes(val, &v) { Ok(()) => v.len() as i64, Err(e) => e }
}

fn sys_listxattr(kind: u64, a: u64, list: u64, size: u64) -> i64 {
    let n = match xattr_node(kind, a) { Ok(n) => n, Err(e) => return e };
    if n.inner.lock().vol != 0 { return 0; }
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

fn sys_removexattr(kind: u64, a: u64, name: u64) -> i64 {
    let n = match xattr_node(kind, a) { Ok(n) => n, Err(e) => return e };
    let name = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if let Err(e) = xattr_allowed(&n, &name, true) { return e; }
    vfs::ensure_xattrs(&n);
    let mut g = n.inner.lock();
    let Some(i) = g.xattrs.iter().position(|x| x.0 == name) else { return ENODATA };
    g.xattrs.remove(i);
    g.xa_dirty = true;
    g.mark_meta();
    0
}

fn sys_fchmodat(dirfd: i64, p: u64, mode: u32) -> i64 {
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    match vfs::lookup(&path, true) { Ok(n) => chmod_node(&n, mode), Err(e) => e }
}

fn sys_fchmod(fd: u64, mode: u32) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    match file::node_of(&f) { Some(n) => chmod_node(&n, mode), None => EINVAL }
}

fn chown_node(n: &Node, nuid: u32, ngid: u32) -> i64 {
    let (uid, _) = creds();
    let mut g = n.inner.lock();
    if uid != 0 && (nuid != u32::MAX && nuid != g.uid || g.uid != uid) { return EPERM; }
    if nuid != u32::MAX { g.uid = nuid; }
    if ngid != u32::MAX { g.gid = ngid; }
    if uid != 0 { g.mode &= !0o6000; }
    g.mark_meta();
    0
}

fn sys_fchownat(dirfd: i64, p: u64, uid: u32, gid: u32, flags: u64) -> i64 {
    let s = match ustr(p) { Ok(s) => s, Err(e) => return e };
    if s.is_empty() && flags & AT_EMPTY_PATH != 0 { return sys_fchown(dirfd as u64, uid, gid); }
    let (_, path) = match resolve_at(dirfd, &s) { Ok(x) => x, Err(e) => return e };
    match vfs::lookup(&path, flags & AT_SYMLINK_NOFOLLOW == 0) { Ok(n) => chown_node(&n, uid, gid), Err(e) => e }
}

fn sys_fchown(fd: u64, uid: u32, gid: u32) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    match file::node_of(&f) { Some(n) => chown_node(&n, uid, gid), None => EINVAL }
}

fn sys_faccessat(dirfd: i64, p: u64, mode: u32) -> i64 {
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    let n = match vfs::lookup(&path, true) { Ok(n) => n, Err(e) => return e };
    if mode == 0 { return 0; }
    let (ruid, rgid) = proc::with_current(|p| (p.ruid, p.rgid));
    if ruid == 0 {
        // root: X needs at least one execute bit (or a directory)
        if mode & 1 != 0 && !n.is_dir() && n.inner.lock().mode & 0o111 == 0 { return EACCES; }
        return 0;
    }
    if vfs::access(&n, ruid, rgid, mode & 7) { 0 } else { EACCES }
}

fn set_mtime(path: &str, follow: bool, t: Option<u64>) -> i64 {
    let n = match vfs::lookup(path, follow) { Ok(n) => n, Err(e) => return e };
    let (uid, _) = creds();
    let mut g = n.inner.lock();
    if uid != 0 && g.uid != uid && t.is_some() { return EPERM; }
    g.mtime = t.unwrap_or_else(crate::time::now);
    g.mark_meta();
    0
}

fn sys_utime(dirfd: i64, p: u64, times: u64, kind: u32) -> i64 {
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    let t = if times == 0 { None } else if kind == 1 { get::<[i64; 2]>(times).ok().map(|x| x[1] as u64) } else { get::<[i64; 4]>(times).ok().map(|x| x[2] as u64) };
    set_mtime(&path, true, t)
}

fn sys_utimensat(dirfd: i64, p: u64, times: u64, flags: u64) -> i64 {
    let t = if times == 0 { None } else {
        match get::<[i64; 4]>(times) {
            Ok(x) => {
                if x[3] == (1 << 30) - 2 { return 0; } // UTIME_OMIT for mtime
                if x[3] == (1 << 30) - 1 { None } else { Some(x[2] as u64) }
            }
            Err(e) => return e,
        }
    };
    if p == 0 {
        let f = match get_fd(dirfd as u64) { Ok(f) => f, Err(e) => return e };
        let path = f.lock().path.clone();
        return set_mtime(&path, true, t);
    }
    let (_, path) = match upath_at(dirfd, p) { Ok(x) => x, Err(e) => return e };
    set_mtime(&path, flags & AT_SYMLINK_NOFOLLOW == 0, t)
}

// ------------------------------------------------------------ chroot / mount

fn sys_chroot(p: u64) -> i64 {
    if !proc::mount_privileged() { return EPERM; }
    let (_, r) = match upath_at(AT_FDCWD, p) { Ok(x) => x, Err(e) => return e };
    let n = match vfs::lookup(&r, true) { Ok(n) => n, Err(e) => return e };
    if !n.is_dir() { return ENOTDIR; }
    let r2 = if r == "/" { String::from("/") } else { r };
    proc::with_current(|p| { p.root = r2.clone(); p.cwd = String::from("/"); });
    *proc::CUR_ROOT.lock() = r2;
    0
}

const MS_REMOUNT: u64 = 32;
const MS_BIND: u64 = 4096;
const MS_MOVE: u64 = 8192;
/// MS_UNBINDABLE, MS_PRIVATE, MS_SLAVE, MS_SHARED
const MS_PROPAGATION: u64 = 0xF << 17;

/// A namespace path with its symlinks resolved, and the real path.
fn ns_target(p: u64) -> Result<(String, String), i64> {
    let (v, _) = upath_at(AT_FDCWD, p)?;
    let v = super::process::canonical(&v);
    let r = real(&v);
    vfs::lookup(&r, true)?;
    Ok((v, r))
}

/// mount(2) inside a private mount namespace: recorded in its table only.
fn ns_mount(ns: &vfs::MountNs, src: u64, tgt: u64, fst: &str, flags: u64, data: u64) -> i64 {
    let (t, _) = match ns_target(tgt) { Ok(x) => x, Err(e) => return e };
    let source = if src != 0 { ustr(src).unwrap_or_default() } else { String::new() };
    if flags & (MS_BIND | MS_MOVE) != 0 {
        let (sv, sr) = match ns_target(src) { Ok(x) => x, Err(e) => return e };
        if flags & MS_MOVE != 0 {
            let mut m = ns.mounts.lock();
            let mut found = false;
            for x in m.iter_mut() {
                if x.target == sv || x.target.starts_with(&alloc::format!("{}/", sv)) {
                    x.target = alloc::format!("{}{}", t, &x.target[sv.len()..]);
                    found = true;
                }
            }
            return if found { 0 } else { EINVAL };
        }
        ns.add(&t, sr, "none", &sv, None);
        return 0;
    }
    let opts = if data != 0 { ustr(data).unwrap_or_default() } else { String::new() };
    match fst {
        "proc" => ns.add(&t, String::from("/proc"), "proc", "proc", None),
        "devtmpfs" | "devfs" => ns.add(&t, String::from("/dev"), "devtmpfs", "devtmpfs", None),
        "sysfs" => ns.add(&t, String::from("/sys"), "sysfs", "sysfs", None),
        "devpts" => { let _ = vfs::mkdir_p("/dev/pts", 0o755, 0, 0); ns.add(&t, String::from("/dev/pts"), "devpts", "devpts", None) }
        "tmpfs" | "ramfs" | "mqueue" | "cgroup" | "cgroup2" | "securityfs" | "debugfs" | "binfmt_misc" | "overlay" => {
            let mode = opts.split(',').find_map(|o| o.strip_prefix("mode=")).and_then(|m| u32::from_str_radix(m, 8).ok()).unwrap_or(0o1777);
            let (uid, gid) = proc::with_current(|p| (p.uid, p.gid));
            ns.add_private(&t, fst, if source.is_empty() { fst } else { &source }, mode & 0o7777, uid, gid);
        }
        _ => return EPERM, // block devices: only in the initial namespace
    }
    0
}

fn sys_mount(src: u64, tgt: u64, fstype: u64, flags: u64, data: u64) -> i64 {
    if !proc::mount_privileged() { return EPERM; }
    if flags & MS_REMOUNT != 0 { return 0; }
    if flags & MS_PROPAGATION != 0 && flags & (MS_BIND | MS_MOVE) == 0 { return 0; } // propagation type only
    let fst = if fstype != 0 { ustr(fstype).unwrap_or_default() } else { String::new() };
    if let Some(ns) = proc::with_current(|p| p.mnt_ns.clone()) {
        if !(is_root() && !fst.is_empty() && !matches!(fst.as_str(), "proc" | "devtmpfs" | "devfs" | "sysfs" | "devpts" | "tmpfs" | "ramfs" | "mqueue" | "cgroup" | "cgroup2" | "securityfs" | "debugfs" | "binfmt_misc" | "overlay") && flags & MS_BIND == 0) {
            return ns_mount(&ns, src, tgt, &fst, flags, data);
        }
    }
    if !is_root() { return EPERM; }
    let (_, target) = match upath_at(AT_FDCWD, tgt) { Ok(x) => x, Err(e) => return e };
    let source = if src != 0 { ustr(src).unwrap_or_default() } else { String::new() };
    let node = if flags & 4096 != 0 { // MS_BIND
        let (_, s) = match resolve_at(AT_FDCWD, &source) { Ok(x) => x, Err(e) => return e };
        match vfs::lookup(&s, true) { Ok(n) => n, Err(e) => return e }
    } else {
        match fst.as_str() {
            "proc" => match vfs::lookup("/proc", true) { Ok(n) => n, Err(e) => return e },
            "devtmpfs" | "devfs" => match vfs::lookup("/dev", true) { Ok(n) => n, Err(e) => return e },
            "sysfs" => vfs::lookup("/sys", true).unwrap_or_else(|_| Node::new_dir(0o555, 0, 0)),
            "tmpfs" | "ramfs" | "devpts" | "mqueue" | "cgroup" | "cgroup2" | "securityfs" | "debugfs" | "binfmt_misc" => Node::new_dir(0o1777, 0, 0),
            _ => {
                // a block device: FAT or ext2/3 volume
                let (_, dev_path) = match resolve_at(AT_FDCWD, &source) { Ok(x) => x, Err(e) => return e };
                let Some(dev) = vfs::lookup(&dev_path, true).ok().and_then(|n| match n.inner.lock().kind { Kind::Dev(crate::fs::vfs::Device::Blk(b)) => Some(b as usize), _ => None }) else { return -15 }; // ENOTBLK
                if !matches!(vfs::lookup(&target, true), Ok(ref t) if t.is_dir()) { return ENOENT; }
                let opts = crate::fs::volume::Opts::parse(flags, &if data != 0 { ustr(data).unwrap_or_default() } else { String::new() });
                let (root, name) = match crate::fs::volume::mount(dev, &target, &fst, opts) { Ok(x) => x, Err(e) => return e };
                return match vfs::mount_node(&target, root, &source, name) {
                    Ok(()) => 0,
                    Err(e) => { crate::fs::volume::umount(&target); e }
                };
            }
        }
    };
    if !node.is_dir() { return ENOTDIR; }
    let fs_name = if flags & 4096 != 0 { "none" } else { fst.as_str() };
    match vfs::mount_node(&target, node, &source, fs_name) { Ok(()) => 0, Err(e) => e }
}

fn sys_umount(tgt: u64, flags: u64) -> i64 {
    if !proc::mount_privileged() { return EPERM; }
    if let Some(ns) = proc::with_current(|p| p.mnt_ns.clone()) {
        let (v, _) = match upath_at(AT_FDCWD, tgt) { Ok(x) => x, Err(e) => return e };
        let v = super::process::canonical(&v);
        if ns.remove(&v, flags & 2 != 0) { return 0; }
        // "/" and a detached old root (pivot_root(".", ".")) are already gone
        if v == "/" || flags & 2 != 0 { return 0; }
        return EINVAL;
    }
    if !is_root() { return EPERM; }
    let (_, target) = match upath_at(AT_FDCWD, tgt) { Ok(x) => x, Err(e) => return e };
    if !vfs::is_mountpoint(&target) { return EINVAL; }
    crate::fs::volume::umount(&target);
    match vfs::umount(&target) {
        Ok(()) => { if target.starts_with("/media/") { let _ = vfs::unlink(&target, true); } 0 }
        Err(e) => e,
    }
}

// ------------------------------------------------------------ poll / select / epoll / eventfd

fn sys_poll(tf: &mut TrapFrame, fds: u64, nfds: u64, timeout_ms: i64) -> i64 {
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
                Ok(f) => { let r = file::poll(&f) & (ev | POLLERR | POLLHUP); watch.push((f, ev)); r }
                Err(_) => POLLNVAL,
            }
        };
        e[6..8].copy_from_slice(&rev.to_le_bytes());
        if rev != 0 { ready += 1; }
    }
    if ready > 0 { return ready; }
    match wait_deadline(timeout_ms) {
        Err(()) => 0,
        Ok(dl) => { proc::block_current(tf, Block::Files(watch, dl)); 0 }
    }
}

fn sys_select(tf: &mut TrapFrame, nfds: i32, r: u64, w: u64, x: u64, tv: u64, pselect: bool) -> i64 {
    if nfds < 0 || nfds > 1024 { return EINVAL; }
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
        if want_x && ev & 2 != 0 { xo[wi] |= bit; ready += 1; }
        watch.push((f, (if want_r { POLLIN } else { 0 }) | (if want_w { POLLOUT } else { 0 })));
    }
    let write_back = |ro: &[u64], wo: &[u64], xo: &[u64]| {
        for i in 0..words {
            if r != 0 { let _ = put(r + i as u64 * 8, ro[i]); }
            if w != 0 { let _ = put(w + i as u64 * 8, wo[i]); }
            if x != 0 { let _ = put(x + i as u64 * 8, xo[i]); }
        }
    };
    if ready > 0 { write_back(&ro, &wo, &xo); return ready; }
    let ms = if tv == 0 { -1 } else if pselect { match timespec_ms(tv) { Ok(m) => m, Err(e) => return e } } else {
        match get::<[i64; 2]>(tv) { Ok(t) => t[0] * 1000 + (t[1] + 999) / 1000, Err(e) => return e }
    };
    match wait_deadline(ms) {
        Err(()) => { write_back(&ro, &wo, &xo); 0 }
        Ok(dl) => { proc::block_current(tf, Block::Files(watch, dl)); 0 }
    }
}

fn sys_epoll_create(flags: u32) -> i64 {
    let f = file::new_file(FileKind::Epoll(Arc::new(spin::Mutex::new(Epoll { items: BTreeMap::new() }))), file::O_RDWR, "anon_inode:[eventpoll]");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

fn epoll_of(fd: u64) -> Result<Arc<spin::Mutex<Epoll>>, i64> {
    let f = get_fd(fd)?;
    let g = f.lock();
    if let FileKind::Epoll(e) = &g.kind { Ok(e.clone()) } else { Err(EINVAL) }
}

fn sys_epoll_ctl(epfd: u64, op: u32, fd: u64, ev: u64) -> i64 {
    let ep = match epoll_of(epfd) { Ok(e) => e, Err(e) => return e };
    let target = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if epfd == fd { return EINVAL; }
    let mut g = ep.lock();
    // an entry left by a closed file whose number is in use again is not this one
    let known = g.items.get(&(fd as i32)).is_some_and(|i| i.file.as_ptr() == Arc::as_ptr(&target));
    match op {
        1 | 3 => {
            let b: [u8; 12] = match get(ev) { Ok(b) => b, Err(e) => return e };
            let events = u32::from_le_bytes(b[0..4].try_into().unwrap());
            let data = u64::from_le_bytes(b[4..12].try_into().unwrap());
            if op == 1 && known { return EEXIST; }
            if op == 3 && !known { return ENOENT; }
            g.items.insert(fd as i32, EpollItem { file: Arc::downgrade(&target), events, data });
            0
        }
        2 => if known { g.items.remove(&(fd as i32)); 0 } else { ENOENT },
        _ => EINVAL,
    }
}

fn sys_epoll_wait(tf: &mut TrapFrame, epfd: u64, out: u64, max: i32, timeout: i64) -> i64 {
    if max <= 0 { return EINVAL; }
    let ep = match epoll_of(epfd) { Ok(e) => e, Err(e) => return e };
    let items: Vec<(i32, FileRef, u32, u64)> = {
        let mut g = ep.lock();
        g.items.retain(|_, i| i.file.strong_count() > 0);
        g.items.iter().filter_map(|(k, i)| Some((*k, i.file.upgrade()?, i.events, i.data))).collect()
    };
    let mut n = 0usize;
    let mut oneshot = Vec::new();
    for (fd, f, events, data) in &items {
        if n >= max as usize { break; }
        if *events & 0x3fff == 0 { continue; }
        let r = file::poll(f) as u32 & (*events | 0x18);
        if r != 0 {
            let mut b = [0u8; 12];
            b[0..4].copy_from_slice(&r.to_le_bytes());
            b[4..12].copy_from_slice(&data.to_le_bytes());
            if let Err(e) = put_bytes(out + n as u64 * 12, &b) { return e; }
            n += 1;
            if events & (1 << 30) != 0 { oneshot.push(*fd); }
        }
    }
    if !oneshot.is_empty() { let mut g = ep.lock(); for fd in oneshot { if let Some(i) = g.items.get_mut(&fd) { i.events &= !0x3fff; } } }
    if n > 0 { return n as i64; }
    match wait_deadline(timeout) {
        Err(()) => 0,
        Ok(dl) => {
            let watch: Vec<(FileRef, u16)> = items.into_iter().filter(|i| i.2 & 0x3fff != 0).map(|(_, f, ev, _)| (f, ev as u16)).collect();
            proc::block_current(tf, Block::Files(watch, dl));
            0
        }
    }
}

fn sys_eventfd(init: u64, flags: u32) -> i64 {
    let e = Arc::new(spin::Mutex::new(EventFd { count: init, semaphore: flags & 1 != 0 }));
    let f = file::new_file(FileKind::EventFd(e), file::O_RDWR | (flags & O_NONBLOCK), "anon_inode:[eventfd]");
    alloc_fd(f, flags & O_CLOEXEC != 0)
}

/// pivot_root(new_root, put_old): only inside a private mount namespace.
pub(super) fn sys_pivot_root(new_root: u64, put_old: u64) -> i64 {
    if !proc::mount_privileged() { return EPERM; }
    let Some(ns) = proc::with_current(|p| p.mnt_ns.clone()) else { return EINVAL };
    let (n, nr) = match ns_target(new_root) { Ok(x) => x, Err(e) => return e };
    let (o, _) = match ns_target(put_old) { Ok(x) => x, Err(e) => return e };
    if !matches!(vfs::lookup(&nr, true), Ok(ref d) if d.is_dir()) { return ENOTDIR; }
    if n == "/" || !(o == n || o.starts_with(&alloc::format!("{}/", n))) { return EINVAL; }
    ns.pivot(&n, &o);
    proc::ns_changed();
    0
}
