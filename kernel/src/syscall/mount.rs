//! mount, umount2, pivot_root, chroot.
use super::*;
use crate::fs::mount::{self, Mnt, MountNs, Pos, View};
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
const MS_SHARED: u64 = 1 << 20;
const MNT_DETACH: u64 = 2;
const MNT_EXPIRE: u64 = 4;
const UMOUNT_NOFOLLOW: u64 = 8;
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
    let ns = may_mount()?;
    let at = upath_at(AT_FDCWD, tgt, true)?;
    let node = at.node()?;
    let mflags = flags as u32 & mount::FLAGS;
    if flags & MS_REMOUNT != 0 { return remount(ns, at, mflags, flags & MS_BIND != 0); }
    if flags & MS_BIND != 0 {
        let from = upath_at(AT_FDCWD, src, true)?;
        // a namespace gets a name, and lives as long as that
        let ns_of = from.file.as_ref().and_then(|f| match &f.lock().kind { crate::fs::file::FileKind::Dev(d) if d.ns().is_some() => Some(d.clone()), _ => None });
        if let Some(d) = ns_of {
            if node.is_dir() { return Err(ENOTDIR); }
            let mnt = Mnt::new(Node::new(Kind::Ns(d), 0o444, 0, 0), "/", "nsfs", "nsfs", mflags);
            return match ns { Some(ns) => ns.mount(&target(at)?, mnt), None => vfs::mount_node(&global(at)?, mnt) };
        }
        if from.node()?.is_dir() != node.is_dir() { return Err(ENOTDIR); }
        return bind(ns, from, at, flags & MS_REC != 0);
    }
    if flags & MS_PROPAGATION != 0 {
        // nothing propagates between namespaces here: that is private (or
        // slave). `shared` is taken and does nothing: who asks for it (ip
        // netns, container programs) looks at the mounts from one namespace.
        if flags & MS_SHARED != 0 && !at.place()?.last().is_mount_root() { return Err(EINVAL); }
        return Ok(());
    }
    if flags & MS_MOVE != 0 {
        let from = upath_at(AT_FDCWD, src, true)?;
        from.node()?;
        let Some(ns) = ns else { return move_global(from, at) };
        return ns.move_mount(from.place()?, &target(at)?);
    }
    if !node.is_dir() { return Err(ENOTDIR); }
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
    if p.ephemeral() { Err(EINVAL) } else { Ok(p) }
}

/// The canonical path of a place in the initial namespace.
fn global(at: At) -> Result<String, i64> {
    let p = target(at)?;
    if p.ns.is_some() { return Err(EINVAL); }
    Ok(p.global_path())
}

/// A filesystem to mount.
fn new_mnt(ns: Option<&MountNs>, fst: &str, source: &str, flags: u64, data: &str, target: &str) -> Result<Arc<Mnt>, i64> {
    let mflags = flags as u32 & mount::FLAGS;
    let name = |d: &'static str| if source.is_empty() { String::from(d) } else { String::from(source) };
    let opt = |k: &str| data.split(',').find_map(|o| o.strip_prefix(k).and_then(|v| v.strip_prefix('=')));
    // a view of a filesystem there is only one of
    let shared = |path: &str, fst: &str| -> Result<Arc<Mnt>, i64> {
        let n = vfs::lookup(path, true)?;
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
        // (queues have no names here but those mq_open gives them)
        "tmpfs" | "ramfs" | "mqueue" => {
            let mode = match opt("mode") { Some(m) => u32::from_str_radix(m, 8).map_err(|_| EINVAL)? & 0o7777, None => 0o1777 };
            let (uid, gid) = creds();
            let id = |k: &str, own: u32, g: bool| match opt(k) { Some(v) => v.parse().ok().and_then(|v| real_id(v, g)).ok_or(EINVAL), None => Ok(own) };
            Ok(Mnt::new(Node::new_dir(mode, id("uid", uid, false)?, id("gid", gid, true)?), "/", fst, &name(if fst == "mqueue" { "mqueue" } else { "tmpfs" }), mflags))
        }
        "overlay" | "overlayfs" => {
            // (only for root: the files of a lower directory are copied as they
            // are, owner and set-id bits included)
            if !is_root() { return Err(EPERM); }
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
            // whiteouts are extended attributes
            if upper.as_ref().is_some_and(|u| { let g = u.inner.lock(); !g.on_disk && !matches!(g.vol, 0 | crate::fs::overlay::OVERLAY) }) { crate::klog!("overlay: the upper directory must be on a Linux file system or a tmpfs"); return Err(EINVAL); }
            let ro = if upper.is_none() { mount::RO } else { 0 };
            Ok(Mnt::new(crate::fs::overlay::new(lowers, upper)?, "/", "overlay", &name("overlay"), mflags | ro))
        }
        // no such filesystems: empty directories for programs at boot that
        // want them mounted
        "binfmt_misc" => { if ns.is_some() { return Err(ENODEV); } Ok(Mnt::new(vfs::lookup("/proc/sys/fs/binfmt_misc", true)?, "/", fst, &name("binfmt_misc"), mflags)) }
        "cgroup2" => {
            // the tree from the caller's cgroup namespace on, for who has one
            if ns.is_some() && proc::with_current(|p| p.ns.cgroup.is_none() && p.uid != 0) { return Err(EPERM); }
            Ok(Mnt::new(crate::cgroup::root_dir().ok_or(ENODEV)?, "/", fst, &name("cgroup2"), mflags))
        }
        "mqueue" | "cgroup" | "securityfs" | "debugfs" => {
            if ns.is_some() { return Err(ENODEV); }
            Ok(Mnt::new(Node::new_dir(0o755, 0, 0), "/", fst, &name("none"), mflags))
        }
        // a block device: FAT or ext2/3 volume
        _ => {
            if !is_root() { return Err(EPERM); }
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
    let (node, flags, vol_of) = (from.node()?, from.flags(), from.mnt().cloned());
    let p = from.place()?;
    if p.ns.is_some() { return Err(EINVAL); }
    let source = p.global_path();
    let target = global(at)?;
    // the global tree shows mounts below the source anyway. Its mount gives
    // the flags and, for a volume, keeps that mounted
    let inner = { let g = vfs::MOUNTS.lock(); g.iter().filter(|m| mount::beneath(&source, &m.target).is_some()).max_by_key(|m| m.target.len()).map(|m| (m.mnt.clone(), m.target.clone())) };
    let mnt = match inner.map(|(m, t)| (vol_of.unwrap_or(m), t)) {
        Some((m, t)) => m.again(node, &vfs::normalize("/", &alloc::format!("{}{}", m.root, mount::beneath(&source, &t).unwrap_or("")))),
        None => Mnt::new(node, &source, "none", &source, flags),
    };
    vfs::mount_node(&target, mnt)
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
    let of_volume = |m: &Mnt| match m.vol() { Some(v) if !bind => { if !is_root() { return Err(EPERM); } volume::remount(v, ro)?; vfs::mount_changed(); Ok(true) } _ => Ok(false) };
    if let Some(ns) = ns {
        let p = at.place()?;
        if p.ns.as_ref().is_some_and(|n| Arc::ptr_eq(n, &ns)) && of_volume(&p.last().mnt)? { return Ok(()); }
        return ns.remount(p, flags, bind);
    }
    let target = global(at)?;
    let Some(m) = ({ let g = vfs::MOUNTS.lock(); g.iter().rev().find(|m| m.target == target).map(|m| m.mnt.clone()) }) else {
        // the root and the filesystems made at boot stay as they are
        let known = target == "/" || mount::statics().iter().any(|s| s.0 == target);
        return Err(if !known { EINVAL } else if ro { EBUSY } else { return Ok(()) });
    };
    if of_volume(&m)? { return Ok(()); }
    if ro && !m.ro() && has_writers(&target) { return Err(EBUSY); }
    vfs::set_mount_flags(&target, flags)
}

/// Does any task have a file below `target` open for writing?
fn has_writers(target: &str) -> bool {
    use crate::fs::file::{O_ACCMODE, O_PATH, O_RDONLY};
    let all: Vec<proc::FilesRef> = proc::PROCS.lock().values().map(|p| p.files.clone()).collect();
    all.iter().any(|t| t.lock().fds.iter().flatten().any(|f| {
        let g = f.lock();
        g.flags & O_ACCMODE != O_RDONLY && g.flags & O_PATH == 0 && match &g.at { Some(p) => p.ns.is_none() && mount::beneath(&p.global_path(), target).is_some(), None => mount::beneath(&g.path, target).is_some() }
    }))
}

pub fn sys_umount(tgt: u64, flags: u64) -> i64 {
    let r = umount(tgt, flags);
    // a volume is written back when this returns: here if that was its last
    // mount, below if a namespace still has it
    mount::service();
    match r {
        Ok(vols) => { for v in vols { volume::flush(v); } 0 }
        Err(e) => e,
    }
}

/// Somebody works below this mount point, runs a program of it or has a file
/// of it open.
fn in_use(target: &str) -> bool {
    let under = |p: &str| p == target || mount::beneath(p, target).is_some();
    let files: Vec<_> = {
        let g = proc::PROCS.lock();
        if g.values().filter(|p| p.view.is_none()).any(|p| under(&p.cwd) || under(&p.exe)) { return true; }
        g.values().filter(|p| p.view.is_none()).map(|p| p.files.clone()).collect()
    };
    // a file whose lock is taken belongs to a call that is waiting on it: in use
    // or not, it is left out rather than waited for
    files.iter().any(|t| t.try_lock().is_some_and(|t| t.fds.iter().flatten().any(|f| f.try_lock().is_some_and(|f| under(&f.path)))))
}

/// Returns the volumes that were unmounted.
fn umount(tgt: u64, flags: u64) -> Result<Vec<u16>, i64> {
    if flags & !15 != 0 { return Err(EINVAL); }
    let ns = may_mount()?;
    // expiry is not implemented
    if flags & MNT_EXPIRE != 0 { return Err(EINVAL); }
    let at = upath_at(AT_FDCWD, tgt, flags & UMOUNT_NOFOLLOW == 0)?;
    at.node()?;
    let detach = flags & MNT_DETACH != 0;
    if let Some(ns) = ns { return ns.umount(at.place()?, detach); }
    let target = global(at)?;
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
        if mount::is_at(&v.root, &from) { p.view = Some(Arc::new(View { ns: v.ns.clone(), root: top.clone(), jail: v.jail })); }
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
    let mut v = View { ns, root: Arc::new(pos), jail: true };
    v.jail = mount::chrooted(&v);
    let view = if v.ns.is_none() && !v.jail { None } else { Some(Arc::new(v)) };
    proc::with_fs(|p| {
        let view = view.clone();
        p.cwd_at = view.as_ref().map(|v| v.root.clone());
        p.cwd = String::from("/");
        p.view = view;
    });
    0
}
