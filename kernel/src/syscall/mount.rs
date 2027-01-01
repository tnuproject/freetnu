//! mount, umount2, pivot_root, chroot.
use super::*;
use crate::fs::mount::{self, Loc, Mnt, MountNs, Pos, View};
use crate::fs::vfs::{Device, Kind, Node};
use crate::fs::volume;
use crate::proc::cred::{real_id, CAP_SYS_ADMIN, CAP_SYS_CHROOT};
use alloc::sync::Arc;

const MS_REMOUNT: u64 = 32;
const MS_BIND: u64 = 4096;
const MS_MOVE: u64 = 8192;
const MS_REC: u64 = 16384;
/// MS_UNBINDABLE, MS_PRIVATE, MS_SLAVE, MS_SHARED
const MS_PROPAGATION: u64 = 0xF << 17;
const MS_SILENT: u64 = 1 << 15;
fn how(flags: u64) -> Result<mount::How, i64> {
    Ok(match flags { 0x2_0000 => mount::How::Unbindable, 0x4_0000 => mount::How::Private, 0x8_0000 => mount::How::Slave, 0x10_0000 => mount::How::Shared, _ => return Err(EINVAL) })
}
const MNT_DETACH: u64 = 2;
const MNT_EXPIRE: u64 = 4;
const UMOUNT_NOFOLLOW: u64 = 8;
const EOVERFLOW: i64 = -75;
const ELOOP: i64 = -40;

/// May the caller change the mounts it sees? The namespace is the result:
/// it takes CAP_SYS_ADMIN in the user namespace that owns it.
fn may_mount() -> Result<Option<Arc<MountNs>>, i64> {
    proc::with_current(|p| match p.view.as_ref().and_then(|v| v.ns.clone()) {
        Some(ns) => if p.ns_capable(&ns.owner, CAP_SYS_ADMIN) { Ok(Some(ns)) } else { Err(EPERM) },
        None => if p.capable(CAP_SYS_ADMIN) { Ok(None) } else { Err(EPERM) },
    })
}

fn opt_str(p: u64) -> Result<String, i64> { if p == 0 { Ok(String::new()) } else { ustr(p) } }

pub fn sys_mount(src: u64, tgt: u64, fstype: u64, flags: u64, data: u64) -> i64 {
    // old programs put a magic number in the upper half
    let flags = if flags & 0xffff_0000 == 0xC0ED_0000 { flags & 0xffff } else { flags };
    mount(src, tgt, fstype, flags, data).err().unwrap_or(0)
}

fn mount(src: u64, tgt: u64, fstype: u64, flags: u64, data: u64) -> Result<(), i64> {
    if crate::landlock::mounts() { return Err(EPERM); }
    let ns = may_mount()?;
    let at = upath_at(AT_FDCWD, tgt, true)?.placed();
    let node = at.node()?;
    let mflags = flags as u32 & mount::FLAGS;
    if flags & MS_REMOUNT != 0 { return remount(ns, at, mflags | flags as u32 & 1 << 21, flags & MS_BIND != 0); }
    if flags & MS_BIND != 0 {
        let from = upath_at(AT_FDCWD, src, true)?;
        // a namespace gets a name, and lives as long as that
        let ns_of = from.file.as_ref().and_then(|f| match &f.lock().kind { crate::fs::file::FileKind::Dev(d) if d.ns().is_some() => Some(d.clone()), _ => None });
        if let Some(d) = ns_of {
            if node.is_dir() { return Err(ENOTDIR); }
            let mnt = Mnt::new(Node::new(Kind::Ns(d), 0o444, 0, 0), "/", "nsfs", "nsfs", mflags);
            return match ns { Some(ns) => ns.mount(&target(at)?, mnt), None => vfs::mount_node(&global(at)?, mnt) };
        }
        let from = from.placed();
        if from.node()?.is_dir() != node.is_dir() { return Err(ENOTDIR); }
        return bind(ns, from, at, flags & MS_REC != 0);
    }
    if flags & MS_PROPAGATION != 0 {
        let how = how(flags & !(MS_REC | MS_SILENT))?;
        let p = at.place()?;
        if !p.last().is_mount_root() { return Err(EINVAL); }
        return match if is_anon(&p) { p.ns.clone() } else { ns } {
            Some(ns) => ns.propagation(p, how, flags & MS_REC != 0),
            None => mount::global_propagation(&global_at(&p)?, how, flags & MS_REC != 0),
        };
    }
    if flags & MS_MOVE != 0 {
        let from = upath_at(AT_FDCWD, src, true)?;
        from.node()?;
        let Some(ns) = ns else { return move_global(from, at) };
        return ns.move_mount(from.place()?, &target(at)?);
    }
    if !node.is_dir() { return Err(ENOTDIR); }
    if fstype == 0 { return Err(EINVAL); }
    let (fst, source, data) = (opt_str(fstype)?, opt_str(src)?, opt_str(data)?);
    let mnt = new_mnt(ns.as_deref(), &fst, &source, flags, &data, &at.path)?;
    // the same volume over itself
    if mnt.vol().is_some() && Arc::ptr_eq(&mnt.node, &node) { return Err(EBUSY); }
    match ns {
        Some(ns) => ns.mount(&target(at)?, mnt),
        None => vfs::mount_node(&global(at)?, mnt),
    }
}

/// Where to mount something.
fn target(at: At) -> Result<Pos, i64> {
    let p = at.place()?;
    if p.ephemeral() { Err(ENOENT) } else { Ok(p) }
}

/// The canonical path of a place in the initial namespace.
fn global(at: At) -> Result<String, i64> { global_at(&target(at)?) }
fn global_at(p: &Pos) -> Result<String, i64> {
    if p.ns.is_some() { return Err(EINVAL); }
    // (its name is gone, or another's by now)
    if !p.whole() { return Err(ENOENT); }
    Ok(p.global_path())
}

/// A filesystem to mount.
fn new_mnt(ns: Option<&MountNs>, fst: &str, source: &str, flags: u64, data: &str, target: &str) -> Result<Arc<Mnt>, i64> {
    let mflags = flags as u32 & mount::FLAGS;
    let name = |d: &'static str| if source.is_empty() { String::from(d) } else { String::from(source) };
    let opt = |k: &str| data.split(',').find_map(|o| o.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
    // a view of a filesystem there is only one of
    let shared = |path: &str, fst: &str| -> Result<Arc<Mnt>, i64> {
        let n = if fst == "proc" { proc::ns::proc_root()? } else { vfs::lookup(path, true)? };
        // a namespace of an ordinary user gets one only where it sees all of
        // another: mounts over parts of it may hide them on purpose
        let lock = match ns { Some(ns) if ns.owner.is_some() => ns.visible(&n).ok_or(EPERM)?, _ => 0 };
        if lock & mount::RO & !mflags != 0 { return Err(EPERM); }
        let m = Mnt::new(n, "/", fst, &name(if fst == "proc" { "proc" } else { "none" }), mflags | lock);
        m.lock.store(lock, core::sync::atomic::Ordering::Relaxed);
        Ok(m)
    };
    match fst {
        "proc" => shared("/proc", fst),
        "sysfs" => shared("/sys", fst),
        "devtmpfs" | "devfs" => {
            if !is_root() { return Err(EPERM); }
            Ok(Mnt::new(vfs::lookup("/dev", true)?, "/", "devtmpfs", &name("devtmpfs"), mflags))
        }
        // one instance: every terminal has its owner and mode
        "devpts" => {
            vfs::mkdir_p("/dev/pts", 0o755, 0, 0)?;
            Ok(Mnt::new(vfs::lookup("/dev/pts", true)?, "/", fst, &name("devpts"), mflags))
        }
        // (the queues of the caller's namespace)
        "mqueue" => Ok(Mnt::new(super::mq::root(), "/", fst, &name("mqueue"), mflags)),
        "tmpfs" | "ramfs" => {
            let mode = match opt("mode") { Some(m) => u32::from_str_radix(m, 8).map_err(|_| EINVAL)? & 0o7777, None => 0o1777 };
            let (uid, gid) = creds();
            let id = |k: &str, own: u32, g: bool| match opt(k) { Some(v) => v.parse().ok().and_then(|v| real_id(v, g)).ok_or(EINVAL), None => Ok(own) };
            Ok(Mnt::new(Node::new_dir(mode, id("uid", uid, false)?, id("gid", gid, true)?), "/", fst, &name("tmpfs"), mflags))
        }
        _ if fst == "fuse" || fst == "fuseblk" || fst.starts_with("fuse.") || fst.starts_with("fuseblk.") => {
            let all: Vec<&str> = data.split(',').collect();
            Ok(Mnt::new(crate::fs::fuse::mount(opt, |k| all.contains(&k))?, "/", fst, &name("fuse"), mflags))
        }
        "overlay" | "overlayfs" => {
            // (the files of a lower directory are copied as they are, owner and
            // set-id bits included: by the root of a user namespace, only those
            // of its users)
            let by = if is_root() { None } else { match ns { Some(ns) if ns.owner.is_some() => ns.owner.clone(), _ => return Err(EPERM) } };
            // (a colon in a name is written \\:)
            let dir = |p: &str| -> Result<Arc<Node>, i64> { let n = resolve_at(AT_FDCWD, &p.replace("\\:", ":"), true)?.node()?; if n.is_dir() { Ok(n) } else { Err(-20) } };
            let list = opt("lowerdir").ok_or(EINVAL)?;
            let mut names: Vec<String> = alloc::vec![String::new()];
            let mut esc = false;
            for c in list.chars() {
                if c == ':' && !esc { names.push(String::new()); } else if let Some(n) = names.last_mut() { n.push(c); }
                esc = c == '\\' && !esc;
            }
            let mut lowers = Vec::new();
            for n in names.iter().filter(|n| !n.is_empty()) { lowers.push(dir(n)?); }
            if lowers.is_empty() || lowers.len() > 500 { return Err(EINVAL); }
            let upper = match opt("upperdir") { Some(u) => { if opt("workdir").is_none() { return Err(EINVAL); } Some(dir(u)?) } None => None };
            // nothing is made where its root could not have
            if by.is_some() && upper.as_ref().is_some_and(|u| { let (o, g) = { let g = u.inner.lock(); (g.uid, g.gid) }; let (uid, gid) = creds(); !vfs::access(u, uid, gid, 2) && !proc::with_current(|p| p.inode_capable(o, g, crate::proc::cred::CAP_DAC_OVERRIDE)) }) { return Err(EACCES); }
            // whiteouts are extended attributes
            if upper.as_ref().is_some_and(|u| { let g = u.inner.lock(); !g.on_disk && !matches!(g.vol, 0 | crate::fs::overlay::OVERLAY) }) { crate::klog!("overlay: the upper directory must be on a Linux file system or a tmpfs"); return Err(EINVAL); }
            // nothing here needs a place to work in, but Docker looks for the
            // directory that Linux makes there
            if let (true, Some(w)) = (upper.is_some(), opt("workdir")) {
                let w = dir(w)?;
                let (uid, gid) = creds();
                match vfs::create_in(&w, "work", Kind::Dir(Default::default()), 0, uid, gid) { Ok(_) | Err(-17) => {} Err(e) => return Err(e) }
            }
            let ro = if upper.is_none() { mount::RO } else { 0 };
            Ok(Mnt::new(crate::fs::overlay::new(lowers, upper, by)?, "/", "overlay", &name("overlay"), mflags | ro))
        }
        // no such filesystems: empty directories for programs at boot that
        // want them mounted
        "binfmt_misc" => { if ns.is_some() { return Err(ENODEV); } Ok(Mnt::new(vfs::lookup("/proc/sys/fs/binfmt_misc", true)?, "/", fst, &name("binfmt_misc"), mflags)) }
        "cgroup2" => {
            // the tree from the caller's cgroup namespace on, for who has one
            if ns.is_some() && proc::with_current(|p| p.ns.cgroup.is_none() && p.uid != 0) { return Err(EPERM); }
            Ok(Mnt::new(crate::cgroup::root_dir().ok_or(ENODEV)?, "/", fst, &name("cgroup2"), mflags))
        }
        "efivarfs" => {
            if ns.is_some() { return Err(EPERM); }
            Ok(Mnt::new(crate::drivers::efi::dir().ok_or(ENODEV)?, "/", fst, &name("efivarfs"), mflags))
        }
        "securityfs" => { if ns.is_some() { return Err(EPERM); } vfs::mkdir_p("/sys/kernel/security", 0o755, 0, 0)?; Ok(Mnt::new(vfs::lookup("/sys/kernel/security", true)?, "/", fst, &name("securityfs"), mflags)) }
        "cgroup" | "debugfs" => {
            if ns.is_some() { return Err(ENODEV); }
            Ok(Mnt::new(Node::new_dir(0o755, 0, 0), "/", fst, &name("none"), mflags))
        }
        // a block device: FAT or ext2/3 volume
        _ => {
            if !is_root() { return Err(EPERM); }
            if source.is_empty() { return Err(EINVAL); }
            let dev = resolve_at(AT_FDCWD, source, true)?;
            if dev.flags() & mount::NODEV != 0 { return Err(EACCES); }
            let dev = match dev.node()?.inner.lock().kind { Kind::Dev(Device::Blk(b)) => b as usize, _ => return Err(-15) }; // ENOTBLK
            // (its name in messages)
            let target = match ns { Some(ns) => alloc::format!("{} (namespace {})", target, ns.id), None => String::from(target) };
            let (root, fst, held) = volume::mount(dev, &target, fst, volume::Opts::parse(flags, data))?;
            Ok(Mnt::volume(root, held, fst, source, mflags))
        }
    }
}

fn bind(ns: Option<Arc<MountNs>>, from: At, at: At, recurse: bool) -> Result<(), i64> {
    if let Some(ns) = ns { return ns.bind(&from.place()?, &target(at)?, recurse); }
    let mnt = again(from)?;
    vfs::mount_node(&global(at)?, mnt)
}

/// What is at a place of the global tree, to be mounted once more.
fn again(from: At) -> Result<Arc<Mnt>, i64> {
    let p = from.place()?;
    if p.ns.is_some() || p.last().mnt.unbindable.load(core::sync::atomic::Ordering::Relaxed) { return Err(EINVAL); }
    if !p.whole() { return Err(ENOENT); }
    // the global tree shows mounts below the source anyway. Its mount gives
    // the flags and, for a volume, keeps that mounted
    let Loc { node, mnt } = p.last().clone();
    if mnt.id != mount::ROOT_ID { return Ok(mnt.again(node, &vfs::normalize("/", &alloc::format!("{}{}", mnt.root, p.in_mount())))); }
    let source = p.global_path();
    Ok(Mnt::new(node, &source, "none", &source, mnt.flags()))
}

fn move_global(from: At, at: At) -> Result<(), i64> {
    let (from, to) = (global(from)?, global(at)?);
    if mount::beneath(&to, &from).is_some() { return Err(ELOOP); }
    let nested = |m: &vfs::Mount| m.target != from && mount::beneath(&m.target, &from).is_some();
    let mnt = {
        let g = vfs::MOUNTS.lock();
        if g.iter().any(nested) { return Err(EBUSY); }
        g.iter().rev().find(|m| m.target == from).ok_or(EINVAL)?.mnt.clone()
    };
    vfs::mount_node(&to, mnt)?;
    vfs::umount(&from).map(|_| ())
}

fn remount(ns: Option<Arc<MountNs>>, at: At, flags: u32, bind: bool) -> Result<(), i64> {
    let ro = flags & mount::RO != 0;
    // the options of a volume are its own, for all its mounts
    let of_volume = |m: &Mnt| match m.vol() { Some(v) if !bind => { if !is_root() { return Err(EPERM); } if ro && !m.ro() && vol_writers(v) { return Err(EBUSY); } volume::remount(v, ro)?; vfs::mount_changed(); Ok(()) } _ => Ok(()) };
    if let Some(ns) = ns {
        let p = at.place()?;
        if p.ns.as_ref().is_some_and(|n| Arc::ptr_eq(n, &ns)) { of_volume(&p.last().mnt)?; }
        return ns.remount(p, flags, bind);
    }
    let target = global(at)?;
    let Some(m) = ({ let g = vfs::MOUNTS.lock(); g.iter().rev().find(|m| m.target == target).map(|m| m.mnt.clone()) }) else {
        // the root and the filesystems made at boot stay as they are
        let known = target == "/" || mount::statics().iter().any(|s| s.0 == target);
        return Err(if !known { EINVAL } else if ro { EBUSY } else { return Ok(()) });
    };
    of_volume(&m)?;
    if ro && !m.ro() && has_writers(&target, m.id) { return Err(EBUSY); }
    vfs::set_mount_flags(&target, flags)
}

/// Does any task have a file of volume `vol` open for writing?
fn vol_writers(vol: u16) -> bool {
    use crate::fs::file::{FileKind, O_ACCMODE, O_PATH, O_RDONLY};
    let all: Vec<proc::FilesRef> = proc::PROCS.lock().values().map(|p| p.files.clone()).collect();
    all.iter().any(|t| t.lock().fds.iter().flatten().any(|f| {
        let g = f.lock();
        g.flags & O_ACCMODE != O_RDONLY && g.flags & O_PATH == 0 && matches!(&g.kind, FileKind::Node(n) if { let n = n.inner.lock(); n.vol == vol && !matches!(n.kind, Kind::Dev(_)) })
    }))
}

/// Does any task have a file of mount `id` or below `target` open for writing?
fn has_writers(target: &str, id: u64) -> bool {
    use crate::fs::file::{O_ACCMODE, O_PATH, O_RDONLY};
    let all: Vec<proc::FilesRef> = proc::PROCS.lock().values().map(|p| p.files.clone()).collect();
    all.iter().any(|t| t.lock().fds.iter().flatten().any(|f| {
        let g = f.lock();
        g.flags & O_ACCMODE != O_RDONLY && g.flags & O_PATH == 0 && match &g.at { Some(p) => p.ns.is_none() && mount::beneath(&p.global_path(), target).is_some(), None => g.mnt.as_ref().is_some_and(|m| m.id == id) || mount::beneath(&g.path, target).is_some() }
    }))
}

pub fn sys_umount(tgt: u64, flags: u64) -> i64 {
    let r = umount(tgt, flags);
    // a volume is written back when this returns: here if that was its last
    // mount, below if a namespace still has it
    mount::service();
    match r {
        Ok(vols) => { for v in vols { let _ = volume::flush(v); } 0 }
        Err(e) => e,
    }
}

/// Somebody works below this mount point, runs a program of it or has a file
/// of it open. (By the mount, and by the names for what is mounted in it.)
fn in_use(target: &str) -> bool {
    let id = vfs::MOUNTS.lock().iter().rev().find(|m| m.target == target).map(|m| m.mnt.id);
    let on = |m: Option<&Arc<Mnt>>| id.is_some() && m.map(|m| m.id) == id;
    let under = |p: &str| p == target || mount::beneath(p, target).is_some();
    let files: Vec<_> = {
        let g = proc::PROCS.lock();
        if g.values().filter(|p| p.view.is_none()).any(|p| under(&p.cwd) || under(&p.exe) || on(p.cwd_in.as_ref().map(|l| &l.mnt)) || on(p.exe_in.as_ref().map(|l| &l.mnt))) { return true; }
        g.values().filter(|p| p.view.is_none()).map(|p| p.files.clone()).collect()
    };
    // a file whose lock is taken belongs to a call that is waiting on it: in use
    // or not, it is left out rather than waited for
    files.iter().any(|t| crate::swift::patient(t).is_some_and(|t| t.fds.iter().flatten().any(|f| crate::swift::patient(f).is_some_and(|f| under(&f.path) || on(f.mnt.as_ref())))))
}

/// Returns the volumes that were unmounted.
fn umount(tgt: u64, flags: u64) -> Result<Vec<u16>, i64> {
    if flags & !15 != 0 { return Err(EINVAL); }
    if crate::landlock::mounts() { return Err(EPERM); }
    let ns = may_mount()?;
    crate::swift::forget();
    if flags & MNT_EXPIRE != 0 && flags & (MNT_DETACH | 1) != 0 { return Err(EINVAL); }
    let place = mount::quietly(|| -> Result<Pos, i64> { let at = upath_at(AT_FDCWD, tgt, flags & UMOUNT_NOFOLLOW == 0)?.placed(); at.node()?; at.place() })?;
    let detach = flags & MNT_DETACH != 0;
    // MNT_EXPIRE: the first time it is only marked, and it goes the next time
    // if nobody has come through since
    if flags & MNT_EXPIRE != 0 && place.last().is_mount_root() && place.last().mnt.used.swap(false, core::sync::atomic::Ordering::Relaxed) { return Err(EAGAIN); }
    if let Some(ns) = ns { return ns.umount(place, detach); }
    if place.ephemeral() { return Err(EINVAL); }
    let target = global_at(&place)?;
    drop(place);
    if !vfs::is_mountpoint(&target) {
        return Err(if target == "/" || mount::statics().iter().any(|s| s.0 == target) { EBUSY } else { EINVAL });
    }
    // what is mounted below it goes first
    let mut below: Vec<String> = vfs::MOUNTS.lock().iter().map(|m| m.target.clone()).filter(|t| *t != target && mount::beneath(t, &target).is_some()).collect();
    if !below.is_empty() && !detach { return Err(EBUSY); }
    if !detach && in_use(&target) { return Err(EBUSY); }
    if vfs::lookup(&target, true).is_ok_and(|n| { let vol = n.inner.lock().vol; crate::mm::swap::on_volume(vol) }) { return Err(EBUSY); }
    below.reverse();
    let mut vols = Vec::new();
    for t in below { vols.extend(vfs::umount(&t)?.vol()); }
    vols.extend(vfs::umount(&target)?.vol());
    if target.starts_with("/media/") { let _ = vfs::unlink(&target, true); }
    Ok(vols)
}

/// pivot_root(new_root, put_old): only in a mount namespace of its own.
pub fn sys_pivot_root(new_root: u64, put_old: u64) -> i64 { pivot_root(new_root, put_old).err().unwrap_or(0) }

fn pivot_root(new_root: u64, put_old: u64) -> Result<(), i64> {
    if crate::landlock::mounts() { return Err(EPERM); }
    let Some(ns) = may_mount()? else { return Err(EINVAL) };
    let new = upath_at(AT_FDCWD, new_root, true)?;
    let old = upath_at(AT_FDCWD, put_old, true)?;
    if !new.node()?.is_dir() || !old.node()?.is_dir() { return Err(ENOTDIR); }
    let (new, old) = (new.place()?, old.place()?);
    let root = proc::with_current(|p| p.view.as_ref().map(|v| v.root.clone())).ok_or(EINVAL)?;
    let (from, to) = ns.pivot(&root, &new, &old)?;
    // the tasks that were in the old root are in the new one now
    let top = mount::pivoted(&ns, &to);
    for p in proc::PROCS.lock().values_mut() {
        let Some(v) = p.view.clone() else { continue };
        if !v.ns.as_ref().is_some_and(|n| Arc::ptr_eq(n, &ns)) { continue; }
        // (nobody is on his way from there any more)
        crate::swift::ends(p);
        if mount::is_at(&v.root, &from) { p.view = Some(Arc::new(View::new(v.ns.clone(), top.clone(), v.jail))); }
        if p.cwd_at.as_ref().is_some_and(|c| mount::is_at(c, &from)) { p.cwd_at = Some(top.clone()); }
    }
    Ok(())
}

pub fn sys_chroot(path: u64) -> i64 {
    let at = match upath_at(AT_FDCWD, path, true) { Ok(x) => x, Err(e) => return e };
    let n = match at.node() { Ok(n) => n, Err(e) => return e };
    if !n.is_dir() { return ENOTDIR; }
    let (uid, gid) = creds();
    if !vfs::access(&n, uid, gid, 1) { return EACCES; }
    if !proc::cred::own_capable(CAP_SYS_CHROOT) { return EPERM; }
    let pos = match at.place() { Ok(p) => p, Err(e) => return e };
    let view = proc::with_current(|p| p.view.clone());
    // a directory of another namespace, through a descriptor
    let ns = view.as_ref().and_then(|v| v.ns.clone());
    if !match (&ns, &pos.ns) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(a, b), _ => false } { return EINVAL; }
    let mut v = View::new(ns, Arc::new(pos), true);
    v.jail = mount::chrooted(&v);
    let view = if v.ns.is_none() && !v.jail { None } else { Some(Arc::new(v)) };
    // (the working directory stays where it is: programs go to the new "/" themselves)
    let (cwd, at, here) = proc::with_current(|p| (p.cwd.clone(), p.cwd_at.clone(), p.cwd_in.clone()));
    let at = at.or_else(|| view.as_ref().map(|_| Arc::new(mount::place(&cwd, &here.unwrap_or_else(mount::global_root)))));
    proc::with_fs(|p| {
        if at.is_some() { p.cwd_at = at.clone(); p.cwd_in = None; }
        p.view = view.clone();
    });
    0
}

// ------------------------------------------------------------ mounts as descriptors
//
// open_tree, move_mount, fsopen, fsconfig, fsmount, fspick, mount_setattr: a
// tree of mounts is made or copied first, is reached by a descriptor, and
// gets a name when all of it is as it should be.

const OPEN_TREE_CLONE: u64 = 1;
const AT_RECURSIVE: u64 = 0x8000;
const AT_NO_AUTOMOUNT: u64 = 0x800;
const ENODATA: i64 = -61;

fn is_anon(p: &Pos) -> bool { p.ns.as_ref().is_some_and(|n| n.anon) }
fn owner(ns: &Option<Arc<MountNs>>) -> crate::proc::cred::UserNsRef { ns.as_ref().and_then(|n| n.owner.clone()) }

/// A descriptor (O_PATH) for a place.
fn place_fd(pos: Pos, cloexec: bool) -> i64 {
    let node = pos.last().node.clone();
    let f = crate::fs::file::open_node(node, String::from("/"), crate::fs::file::O_PATH);
    f.lock().place(Arc::new(pos));
    alloc_fd(f, cloexec)
}

/// The path of the *at calls, or the descriptor itself.
pub(super) fn at_or_fd(dfd: i64, path: u64, empty: bool, follow: bool) -> Result<At, i64> {
    if empty && (path == 0 || ustr(path)?.is_empty()) {
        if dfd == AT_FDCWD { return resolve_at(AT_FDCWD, ".", true); }
        return super::path::at_fd(&get_fd_path(dfd as u64)?).map(|a| a.placed());
    }
    upath_at(dfd, path, follow).map(|a| a.placed())
}

pub fn sys_open_tree(dfd: i64, path: u64, flags: u64) -> i64 {
    let cloexec = flags & crate::fs::file::O_CLOEXEC as u64 != 0;
    if flags & !(OPEN_TREE_CLONE | crate::fs::file::O_CLOEXEC as u64 | AT_EMPTY_PATH | AT_NO_AUTOMOUNT | AT_RECURSIVE | AT_SYMLINK_NOFOLLOW) != 0 || flags & (AT_RECURSIVE | OPEN_TREE_CLONE) == AT_RECURSIVE { return EINVAL; }
    let one = || -> Result<Pos, i64> {
        let ns = if flags & OPEN_TREE_CLONE != 0 { may_mount()? } else { None };
        let at = at_or_fd(dfd, path, flags & AT_EMPTY_PATH != 0, flags & AT_SYMLINK_NOFOLLOW == 0)?;
        at.node()?;
        if flags & OPEN_TREE_CLONE == 0 { return at.place(); }
        let p = at.place()?;
        let from = if is_anon(&p) { p.ns.clone() } else { ns.clone() };
        match from {
            Some(from) => from.clone_tree(&p, flags & AT_RECURSIVE != 0, owner(&ns)),
            None => Ok(MountNs::detached(again(at_or_fd(dfd, path, flags & AT_EMPTY_PATH != 0, flags & AT_SYMLINK_NOFOLLOW == 0)?)?, None)),
        }
    };
    match one() { Ok(p) => place_fd(p, cloexec), Err(e) => e }
}

pub fn sys_move_mount(fdfd: i64, fpath: u64, tdfd: i64, tpath: u64, flags: u64) -> i64 {
    // F_SYMLINKS, F_AUTOMOUNTS, F_EMPTY_PATH, T_SYMLINKS, T_AUTOMOUNTS,
    // T_EMPTY_PATH, SET_GROUP, BENEATH
    if flags & !0x377 != 0 || flags & 0x300 == 0x300 { return EINVAL; }
    let one = || -> Result<(), i64> {
        if crate::landlock::mounts() { return Err(EPERM); }
        let ns = may_mount()?;
        let from = at_or_fd(fdfd, fpath, flags & 4 != 0, flags & 1 != 0)?;
        from.node()?;
        let to = at_or_fd(tdfd, tpath, flags & 0x40 != 0, flags & 0x10 != 0)?;
        to.node()?;
        let p = from.place()?;
        if flags & 0x100 != 0 { return mount::same_group(p.last(), to.place()?.last()); }
        let under = flags & 0x200 != 0;
        if under && (ns.is_none() || !is_anon(&p)) { return Err(EINVAL); }
        let Some(tree) = p.ns.clone().filter(|n| n.anon) else {
            let Some(ns) = ns else { return move_global(at_or_fd(fdfd, fpath, flags & 4 != 0, flags & 1 != 0)?, to) };
            return ns.move_mount(p, &target(to)?);
        };
        // only the whole tree
        if p.chain.len() != 1 { return Err(EINVAL); }
        let now = match ns {
            Some(ns) => ns.adopt(&tree, &target(to)?, under)?,
            None => {
                let on = target(to)?;
                if on.ns.is_some() { return Err(EINVAL); }
                let (path, parts) = (on.global_path(), tree.parts());
                let mut done: Vec<String> = Vec::new();
                if parts.is_empty() { return Err(EINVAL); }
                for (rel, m) in parts {
                    let t = vfs::normalize("/", &alloc::format!("{}{}", path, rel));
                    if let Err(e) = vfs::mount_node(&t, m) { for t in done.iter().rev() { let _ = vfs::umount(t); } return Err(e); }
                    done.push(t);
                }
                tree.emptied();
                let r = mount::global_pos();
                mount::walk_from(&r, (*r).clone(), &path, true, None)?.pos
            }
        };
        // the descriptor goes on meaning the same mount
        if flags & 4 != 0 { if let Ok(f) = get_fd_path(fdfd as u64) { let mut g = f.lock(); if g.at.as_ref().is_some_and(|a| is_anon(a)) { g.at = Some(Arc::new(now)); } } }
        Ok(())
    };
    one().err().unwrap_or(0)
}

/// What fsopen begins: a filesystem with its options.
struct FsCtx(spin::Mutex<Ctx>);
struct Ctx { fst: String, source: String, opts: Vec<String>, ro: bool, made: Option<Arc<Mnt>>, done: bool, /** fspick: the mount to change */ of: Option<Pos> }
impl crate::fs::devfile::DevFile for FsCtx {
    fn label(&self) -> String { String::from("anon_inode:[fscontext]") }
    fn waits(&self) -> bool { false }
    // (messages of the filesystem: they are in the kernel's log)
    fn read(&self, _: &mut [u8]) -> i64 { ENODATA }
    fn any(&self) -> Option<&dyn core::any::Any> { Some(self) }
}
fn with_ctx(fd: u64, f: impl FnOnce(&mut Ctx) -> Result<i64, i64>) -> i64 {
    let file = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let d = match &file.lock().kind { crate::fs::file::FileKind::Dev(d) => d.clone(), _ => return EINVAL };
    let Some(c) = d.any().and_then(|a| a.downcast_ref::<FsCtx>()) else { return EINVAL };
    let r = f(&mut c.0.lock());
    r.unwrap_or_else(|e| e)
}

pub fn sys_fsopen(name: u64, flags: u64) -> i64 {
    if let Err(e) = may_mount() { return e; }
    if flags & !1 != 0 { return EINVAL; }
    let fst = match ustr(name) { Ok(s) => s, Err(e) => return e };
    if !matches!(fst.as_str(), "proc" | "sysfs" | "devtmpfs" | "devpts" | "tmpfs" | "ramfs" | "mqueue" | "overlay" | "fuse" | "cgroup2" | "efivarfs" | "binfmt_misc" | "ext2" | "ext3" | "ext4" | "vfat" | "msdos" | "exfat" | "ntfs" | "ntfs3" | "xfs" | "btrfs" | "iso9660" | "udf" | "squashfs") { return ENODEV; }
    let c = Ctx { fst, source: String::new(), opts: Vec::new(), ro: false, made: None, done: false, of: None };
    crate::fs::devfile::install(Arc::new(FsCtx(spin::Mutex::new(c))), 2 | if flags & 1 != 0 { crate::fs::file::O_CLOEXEC } else { 0 })
}

pub fn sys_fspick(dfd: i64, path: u64, flags: u64) -> i64 {
    // CLOEXEC, SYMLINK_NOFOLLOW, NO_AUTOMOUNT, EMPTY_PATH
    if flags & !15 != 0 { return EINVAL; }
    let one = || -> Result<Pos, i64> { may_mount()?; at_or_fd(dfd, path, flags & 8 != 0, flags & 2 == 0)?.place() };
    let p = match one() { Ok(p) => p, Err(e) => return e };
    if !p.last().is_mount_root() { return EINVAL; }
    let m = p.last().mnt.clone();
    let c = Ctx { fst: m.fstype.clone(), source: m.source.clone(), opts: Vec::new(), ro: m.ro(), made: None, done: true, of: Some(p) };
    crate::fs::devfile::install(Arc::new(FsCtx(spin::Mutex::new(c))), 2 | if flags & 1 != 0 { crate::fs::file::O_CLOEXEC } else { 0 })
}

pub fn sys_fsconfig(fd: u64, cmd: u64, key: u64, value: u64, aux: i64) -> i64 {
    if (fd as i32) < 0 { return EINVAL; }
    let aux = aux as i32 as i64;
    // FLAG, STRING, BINARY, PATH, PATH_EMPTY, FD, CREATE, RECONFIGURE, CREATE_EXCL
    if !match cmd {
        0 => key != 0 && value == 0 && aux == 0,
        1 => key != 0 && value != 0 && aux == 0,
        2 => key != 0 && value != 0 && aux > 0 && aux <= 1 << 20,
        3 | 4 => key != 0 && value != 0 && (aux == AT_FDCWD || aux >= 0),
        5 => key != 0 && value == 0 && aux >= 0,
        6..=8 => key == 0 && value == 0 && aux == 0,
        _ => return EOPNOTSUPP,
    } { return EINVAL; }
    with_ctx(fd, |c| {
        let k = opt_str(key)?;
        match cmd {
            // FSCONFIG_SET_FLAG
            0 => { if k.is_empty() || value != 0 { return Err(EINVAL); } match k.as_str() { "ro" => c.ro = true, "rw" => c.ro = false, _ => c.opts.push(k) } }
            // SET_STRING, SET_PATH, SET_PATH_EMPTY, SET_FD
            1 | 3 | 4 | 5 => {
                if k.is_empty() { return Err(EINVAL); }
                let v = match cmd {
                    5 => { get_fd_path(aux as u64)?; alloc::format!("/proc/self/fd/{}", aux) }
                    1 => ustr(value)?,
                    _ => { let at = at_or_fd(aux, value, cmd == 4, true)?; at.node()?; at.path }
                };
                match k.as_str() {
                    "source" => c.source = v,
                    // one layer at a time
                    "lowerdir+" => {
                        let v = v.replace(':', "\\:");
                        match c.opts.iter_mut().find(|o| o.starts_with("lowerdir=")) { Some(o) => { o.push(':'); o.push_str(&v); } None => c.opts.push(alloc::format!("lowerdir={}", v)) }
                    }
                    _ => { let start = alloc::format!("{}=", k); c.opts.retain(|o| !o.starts_with(&start)); c.opts.push(alloc::format!("{}={}", k, v)); }
                }
            }
            // CMD_CREATE, CMD_CREATE_EXCL
            6 | 8 => {
                if c.made.is_some() || c.done { return Err(EBUSY); }
                let ns = may_mount()?;
                c.made = Some(new_mnt(ns.as_deref(), &c.fst, &c.source, c.ro as u64, &c.opts.join(","), "a new mount")?);
            }
            // CMD_RECONFIGURE
            7 => {
                let Some(p) = c.of.clone() else { return if c.done { Ok(0) } else { Err(EINVAL) } };
                let flags = p.last().mnt.flags() & !mount::RO | c.ro as u32;
                let ns = may_mount()?;
                if !is_anon(&p) && ns.is_none() {
                    let top = p.global_path();
                    // the root and the filesystems made at boot stay as they are
                    if !vfs::MOUNTS.lock().iter().any(|m| m.target == top) { return if c.ro { Err(EBUSY) } else { Ok(0) }; }
                    return Ok(vfs::set_mount_flags(&top, flags).err().unwrap_or(0));
                }
                let of = if is_anon(&p) { p.ns.clone() } else { ns };
                of.ok_or(EINVAL)?.remount(p, flags, false)?;
            }
            // (no filesystem here takes raw bytes)
            _ => return Err(EINVAL),
        }
        Ok(0)
    })
}

/// MOUNT_ATTR_* as the flags of a mount.
const ATTRS: u64 = 0x2000ff;
fn attrs(a: u64) -> Result<u32, i64> {
    if a & !ATTRS != 0 { return Err(EINVAL); }
    let time = match a & 0x70 { 0 => 0, 0x10 => mount::NOATIME, 0x20 => mount::STRICTATIME, _ => return Err(EINVAL) };
    Ok(a as u32 & 15 | time | if a & 0x80 != 0 { mount::NODIRATIME } else { 0 } | if a & 0x20_0000 != 0 { mount::NOSYMFOLLOW } else { 0 })
}

pub fn sys_fsmount(fd: u64, flags: u64, attr: u64) -> i64 {
    if flags & !1 != 0 { return EINVAL; }
    let attr = match attrs(attr) { Ok(a) => a, Err(e) => return e };
    let ns = match may_mount() { Ok(n) => n, Err(e) => return e };
    with_ctx(fd, |c| {
        let m = c.made.take().ok_or(EINVAL)?;
        c.done = true;
        m.flags.fetch_or(attr, core::sync::atomic::Ordering::Relaxed);
        Ok(place_fd(MountNs::detached(m, owner(&ns)), flags & 1 != 0))
    })
}

pub fn sys_mount_setattr(dfd: i64, path: u64, flags: u64, attr: u64, size: u64) -> i64 {
    if flags & !(AT_EMPTY_PATH | AT_NO_AUTOMOUNT | AT_RECURSIVE | AT_SYMLINK_NOFOLLOW) != 0 || size < 32 { return EINVAL; }
    if size > 4096 { return E2BIG; }
    let mut a = [0u64; 4];
    for (i, x) in a.iter_mut().enumerate() { *x = match get(attr + i as u64 * 8) { Ok(v) => v, Err(e) => return e }; }
    let one = || -> Result<(), i64> {
        let ns = may_mount()?;
        // (no maps of owners for a mount)
        // (when a file was read is one choice of three: all of it is taken back, or nothing)
        let time = a[1] & 0x70;
        let prop = if a[2] == 0 { None } else { Some(how(a[2])?) };
        if a[1] & !ATTRS != 0 || time != 0 && time != 0x70 || a[0] & 0x70 != 0 && time == 0 { return Err(EINVAL); }
        let (set, clear) = (attrs(a[0])?, attrs(a[1] & !0x70)? | if time != 0 { mount::NOATIME | mount::STRICTATIME } else { 0 });
        let at = at_or_fd(dfd, path, flags & AT_EMPTY_PATH != 0, flags & AT_SYMLINK_NOFOLLOW == 0)?;
        at.node()?;
        let p = at.place()?;
        if !p.last().is_mount_root() { return Err(EINVAL); }
        let all = flags & AT_RECURSIVE != 0;
        if set | clear == 0 && prop.is_none() { return Ok(()); }
        if let Some(n) = if is_anon(&p) { p.ns.clone() } else { ns } {
            if set | clear != 0 { n.setattr(p.clone(), set, clear, all)?; }
            return prop.map_or(Ok(()), |h| n.propagation(p, h, all));
        }
        if p.ns.is_some() { return Err(EINVAL); }
        let top = p.global_path();
        if !p.whole() { return Err(ENOENT); }
        if let Some(h) = prop { mount::global_propagation(&top, h, all)?; if set | clear == 0 { return Ok(()); } }
        let on: Vec<(String, u64, u32)> = vfs::MOUNTS.lock().iter().filter(|m| m.target == top || all && mount::beneath(&m.target, &top).is_some()).map(|m| (m.target.clone(), m.mnt.id, m.mnt.flags() & !clear | set)).collect();
        // the filesystems made at boot stay as they are
        if on.is_empty() { return if set & mount::RO != 0 { Err(EBUSY) } else { Ok(()) }; }
        for (t, id, f) in on { if f & mount::RO != 0 && has_writers(&t, id) { return Err(EBUSY); } vfs::set_mount_flags(&t, f)?; }
        Ok(())
    };
    one().err().unwrap_or(0)
}

// ------------------------------------------------------------ mounts by number

/// struct mnt_id_req: which mount, and what of it.
fn request(at: u64) -> Result<(u64, u64), i64> {
    let size: u32 = get(at)?;
    if size < 24 { return Err(EINVAL); }
    if size > 4096 { return Err(E2BIG); }
    let [head, id, param]: [u64; 3] = get(at)?;
    let ns = if size >= 32 { get::<u64>(at + 24)? } else { 0 };
    for k in 32..size as u64 { if get::<u8>(at + k)? != 0 { return Err(E2BIG); } }
    // (a namespace by its descriptor or number: only the caller's own)
    let fd = (head >> 32) as i32;
    if fd != 0 { get_fd(fd as u64)?; return Err(EINVAL); }
    if ns != 0 && ns != own_ns() { return Err(ENOENT); }
    if id <= mount::UNIQUE { return Err(EINVAL); }
    Ok((id, param))
}
fn own_ns() -> u64 { proc::with_current(proc::ns::ids_of_mounts) }

/// listmount(2): the numbers of the mounts below one, from a number on.
pub fn sys_listmount(req: u64, out: u64, room: u64, flags: u64) -> i64 {
    // LISTMOUNT_REVERSE
    if flags & !1 != 0 { return EINVAL; }
    if room > 1_000_000 { return EOVERFLOW; }
    let (id, after) = match request(req) { Ok(r) => r, Err(e) => return e };
    if after != 0 && after <= mount::UNIQUE { return EINVAL; }
    let view = proc::with_current(|p| p.view.clone());
    let rows = mount::rows(view.as_deref());
    let mut ids: Vec<u64> = if id == u64::MAX { rows.iter().map(|r| r.id).collect() } else {
        let id = id - mount::UNIQUE;
        if !rows.iter().any(|r| r.id == id) { return if mount::there(view.as_deref(), id) { EPERM } else { ENOENT }; }
        let up: alloc::collections::BTreeMap<u64, u64> = rows.iter().map(|r| (r.id, r.parent)).collect();
        let under = |mut k: u64| { for _ in 0..rows.len() { match up.get(&k) { Some(&p) if p == id => return true, Some(&p) if p != k => k = p, _ => return false } } false };
        rows.iter().map(|r| r.id).filter(|k| *k != id && under(*k)).collect()
    };
    ids.sort_unstable();
    if flags & 1 != 0 { ids.reverse(); }
    let from = after.wrapping_sub(mount::UNIQUE);
    let ids: Vec<u8> = ids.into_iter().filter(|k| after == 0 || if flags & 1 != 0 { *k < from } else { *k > from }).take(room as usize).flat_map(|k| (k + mount::UNIQUE).to_le_bytes()).collect();
    match put_bytes(out, &ids) { Ok(()) => ids.len() as i64 / 8, Err(e) => e }
}

/// statmount(2): struct statmount, then the texts it tells the places of.
pub fn sys_statmount(req: u64, out: u64, size: u64, flags: u64) -> i64 { statmount(req, out, size, flags).err().unwrap_or(0) }
fn statmount(req: u64, out: u64, size: u64, flags: u64) -> Result<(), i64> {
    const HEAD: usize = 512;
    if flags != 0 { return Err(EINVAL); }
    let (id, want) = request(req)?;
    if id == u64::MAX { return Err(ENOENT); }
    let id = id - mount::UNIQUE;
    let view = proc::with_current(|p| p.view.clone());
    let rows = mount::rows(view.as_deref());
    let Some(r) = rows.iter().find(|r| r.id == id) else { return Err(if mount::there(view.as_deref(), id) { EPERM } else { ENOENT }) };
    let m = r.mnt.as_ref().ok_or(ENOENT)?;
    let mut b = alloc::vec![0u8; HEAD];
    let mut text: Vec<u8> = Vec::new();
    let mut mask = 0u64;
    let mut w4 = |b: &mut Vec<u8>, at: usize, v: u32| b[at..at + 4].copy_from_slice(&v.to_le_bytes());
    let w8 = |b: &mut Vec<u8>, at: usize, v: u64| b[at..at + 8].copy_from_slice(&v.to_le_bytes());
    // SB_BASIC: the device, the kind, read-only or not
    if want & 1 != 0 {
        let dev = crate::drivers::block::split(super::fs::dev_of(&m.node));
        w4(&mut b, 16, dev.0 as u32); w4(&mut b, 20, dev.1 as u32);
        w8(&mut b, 24, super::fs::statfs_node(Some(&m.node), m.flags(), kind_of(&m.fstype))?[0] as u64);
        w4(&mut b, 32, (r.opts.starts_with("ro") && (m.vol().is_none_or(|v| volume::mount_opts(v).0))) as u32);
        mask |= 1;
    }
    // MNT_BASIC: its numbers, flags and who it shares with
    if want & 2 != 0 {
        w8(&mut b, 40, id + mount::UNIQUE); w8(&mut b, 48, r.parent + mount::UNIQUE);
        w4(&mut b, 56, id as u32); w4(&mut b, 60, r.parent as u32);
        let f = m.flags();
        let mut a = (f & 15) as u64;
        for (bit, v) in [(mount::NOATIME, 0x10), (mount::STRICTATIME, 0x20), (mount::NODIRATIME, 0x80), (mount::NOSYMFOLLOW, 0x20_0000)] { if f & bit != 0 { a |= v; } }
        w8(&mut b, 64, a);
        let mut p = 0;
        if m.group() != 0 { p |= 0x10_0000; }
        if m.master() != 0 { p |= 0x8_0000; }
        if m.unbindable.load(core::sync::atomic::Ordering::Relaxed) { p |= 0x2_0000; }
        w8(&mut b, 72, if p == 0 { 0x4_0000 } else { p });
        w8(&mut b, 80, m.group()); w8(&mut b, 88, m.master());
        mask |= 2;
    }
    // PROPAGATE_FROM: the nearest group it listens to that the caller sees
    if want & 4 != 0 {
        let seen = |g: u64| rows.iter().any(|r| r.mnt.as_ref().is_some_and(|m| m.group() == g));
        if m.master() != 0 && seen(m.master()) { w8(&mut b, 96, m.master()); }
        mask |= 4;
    }
    let (kind, sub) = r.fstype.split_once('.').map_or((r.fstype.as_str(), ""), |x| x);
    // MNT_ROOT, MNT_POINT, FS_TYPE, MNT_OPTS, FS_SUBTYPE, SB_SOURCE
    let own = r.opts.split(',').filter(|o| o.contains('=')).collect::<Vec<_>>().join(",");
    for (bit, at, s) in [(0x20u64, 36, kind), (8, 104, r.root.as_str()), (0x10, 108, r.point.as_str()), (0x80, 4, own.as_str()), (0x100, 120, sub), (0x200, 124, r.source.as_str())] {
        // (what there is nothing of is not said to be there)
        if want & bit == 0 || s.is_empty() { continue; }
        w4(&mut b, at, text.len() as u32);
        text.extend_from_slice(s.as_bytes());
        text.push(0);
        mask |= bit;
    }
    if want & 0x40 != 0 { w8(&mut b, 112, own_ns()); mask |= 0x40; }
    if want & 0x1000 != 0 { w8(&mut b, 144, 0x13ff); mask |= 0x1000; }
    w8(&mut b, 8, mask);
    if !text.is_empty() && size < (HEAD + text.len()) as u64 { return Err(EOVERFLOW); }
    w4(&mut b, 0, (HEAD + text.len()) as u32);
    b.truncate(HEAD.min(size as usize));
    b.extend_from_slice(&text);
    put_bytes(out, &b)
}
/// What statfs says of the kernel's own trees.
fn kind_of(fst: &str) -> i64 {
    match fst { "proc" => 0x9fa0, "sysfs" => 0x6265_6572, "devtmpfs" => 0x1373, "efivarfs" => crate::drivers::efi::MAGIC, "nsfs" => 0x6e73_6673, _ => 0 }
}
