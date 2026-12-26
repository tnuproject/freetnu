//! Paths from user space: every system call that takes one resolves it here.
//!
//! An ordinary task's path is looked up in the global tree as it is. A task
//! in a mount namespace or a chroot, a descriptor opened by one, and a tree
//! with read-only bind mounts need the walk of fs::mount, which also tells
//! the mount a file is on.
use super::*;
use crate::fs::mount::{self, Loc, Mnt, Pos, View};
use crate::fs::file;
use crate::fs::vfs::Node;
use crate::proc::cred::CAP_FOWNER;
use alloc::sync::Arc;

pub struct At {
    /// absolute, as the caller named it (symlinks and all)
    pub virt: String,
    /// where it is as its opener sees it, for display
    pub path: String,
    node: Option<Arc<Node>>,
    /// the place, and the missing last component
    pos: Option<(Pos, Option<String>)>,
    /// ends in "." or ".."
    dotted: bool,
    /// /proc/PID/fd/N of something that is in no directory: a pipe, a socket
    pub file: Option<FileRef>,
}

/// The open file /proc/PID/fd/N (or /dev/stdin) names, if the caller may see it.
/// `space`: the pid namespace /proc shows.
fn fd_link(virt: &str, space: impl Fn() -> u64) -> Result<Option<FileRef>, i64> {
    let (who, dir, name) = match virt {
        "/dev/stdin" => ("self", "fd", "0"), "/dev/stdout" => ("self", "fd", "1"), "/dev/stderr" => ("self", "fd", "2"),
        _ => match virt.strip_prefix("/dev/fd/") {
            Some(n) => ("self", "fd", n),
            None => {
                let Some((who, rest)) = virt.strip_prefix("/proc/").and_then(|r| r.split_once('/')) else { return Ok(None) };
                let (thread, rest) = match rest.strip_prefix("task/").map(|r| r.split_once('/')) { Some(Some(r)) => r, Some(None) => return Ok(None), None => (who, rest) };
                match rest.split_once('/') { Some(("fd", n)) => (who, "fd", n), Some(("ns", n)) => (thread, "ns", n), _ => return Ok(None) }
            }
        }
    };
    if who == "self" || who == "thread-self" {
        if dir == "fd" { return Ok(name.parse::<usize>().ok().and_then(|n| proc::with_current(|p| p.files.lock().fds.get(n).cloned().flatten()))); }
        return mount::fd_of(who, 0, true, name);
    }
    mount::fd_of(who, space(), dir == "ns", name)
}

/// The pid namespace of what a task has at /proc.
fn proc_at(v: &View) -> u64 {
    mount::walk_from(&v.root, (*v.root).clone(), "/proc", true, None).ok().and_then(|f| vfs::proc_space(f.pos.last().node.ino)).unwrap_or(0)
}

/// The program /proc/PID/exe names, if the caller may see it.
fn exe_link(virt: &str) -> Result<Option<At>, i64> {
    let Some((who, rest)) = virt.strip_prefix("/proc/").and_then(|r| r.split_once('/')) else { return Ok(None) };
    if rest != "exe" && !(rest.starts_with("task/") && rest.split('/').nth(2) == Some("exe") && rest.split('/').count() == 3) { return Ok(None); }
    Ok(mount::exe_of(who, 0)?.map(|(path, pos, node)| At { virt: String::from(virt), path, node: Some(node), pos: pos.map(|p| ((*p).clone(), None)), dotted: false, file: None }))
}

/// openat2 with RESOLVE_*: rules for every step of the way.
pub fn upath_how(dirfd: i64, ptr: u64, follow: bool, how: u32) -> Result<At, i64> {
    if how == 0 { return upath_at(dirfd, ptr, follow); }
    let path = ustr(ptr)?;
    if path.is_empty() { return Err(ENOENT); }
    if how & mount::CACHED != 0 { return Err(-11); }
    let (view, cwd_at) = proc::with_current(|p| (p.view.clone(), p.cwd_at.clone()));
    let root = match &view { Some(v) => v.root.clone(), None => mount::global_pos() };
    let start = if dirfd != AT_FDCWD { mount::file_pos(&get_fd(dirfd as u64)?).ok_or(ENOTDIR)? } else {
        match cwd_at { Some(c) => (*c).clone(), None => { let cwd = proc::with_current(|p| p.cwd.clone()); mount::walk_from(&root, (*root).clone(), &cwd, true, None)?.pos } }
    };
    let (uid, gid) = creds();
    let search = |n: &Node| vfs::access(n, uid, gid, 1);
    let found = mount::walk_how(&root, start, &path, follow, Some(&search), how)?;
    if let Some(f) = found.file { return Ok(At { path: path.clone(), virt: path, node: None, pos: None, dotted: false, file: Some(f) }); }
    let node = if found.missing.is_none() { Some(found.pos.last().node.clone()) } else { None };
    let mut shown = mount::show_path("", Some(&found.pos), view.as_deref());
    if shown.is_empty() { shown = path.clone(); }
    if let Some(n) = &found.missing { if !shown.ends_with('/') { shown.push('/'); } shown.push_str(n); }
    let dotted = matches!(path.trim_end_matches('/').rsplit('/').next(), Some("." | ".."));
    Ok(At { virt: path, path: shown, node, pos: Some((found.pos, found.missing)), dotted, file: None })
}

/// Resolve a user path relative to `dirfd`. Only the last component may be
/// missing (creating it is up to the caller); `follow` it if a symlink.
pub fn resolve_at(dirfd: i64, path: &str, follow: bool) -> Result<At, i64> {
    let relative = !path.starts_with('/');
    let (view, cwd, cwd_at) = proc::with_current(|p| (p.view.clone(), p.cwd.clone(), if relative { p.cwd_at.clone() } else { None }));
    let (base, start) = if !relative || dirfd == AT_FDCWD { (cwd, cwd_at.map(|c| (*c).clone())) } else {
        let f = get_fd(dirfd as u64)?;
        let (p, at) = { let g = f.lock(); (g.path.clone(), g.at.is_some()) };
        if p.is_empty() { return Err(ENOTDIR); }
        (p, if at || view.is_some() { Some(mount::file_pos(&f).ok_or(ENOTDIR)?) } else { None })
    };
    // (with a view or a place of its own the walk below does it)
    let virt = if view.is_none() && start.is_none() { vfs::physical(&base, path, 0)? } else { vfs::normalize(&base, path) };
    // the name of an open file in /proc is that file, whatever has become of
    // the path it was opened by
    if let Some(f) = if follow && !path.ends_with('/') { fd_link(&virt, || view.as_ref().map_or(0, |v| proc_at(v)))? } else { None } {
        let (at, path) = { let g = f.lock(); (g.at.clone(), g.path.clone()) };
        match file::node_of(&f) {
            Some(n) if view.is_none() || at.is_some() => return Ok(At { virt, path, node: Some(n), pos: at.map(|p| ((*p).clone(), None)), dotted: false, file: None }),
            Some(_) => {}
            None => return Ok(At { virt, path, node: None, pos: None, dotted: false, file: Some(f) }),
        }
    }
    if follow && view.is_none() { if let Some(at) = exe_link(&virt)? { return Ok(at); } }
    // the root or the working directory of a task that has a place of its own,
    // and a descriptor from a namespace, by their names in /proc: an ordinary
    // task cannot follow those links by their text
    let place = match virt.strip_prefix("/proc/").and_then(|r| r.split_once('/')) {
        Some((who, rest)) if view.is_none() && start.is_none() => {
            let (name, rest) = rest.split_once('/').unwrap_or((rest, ""));
            if (name == "root" || name == "cwd") && (follow || !rest.is_empty() || path.ends_with('/')) { mount::place_of(who, 0, name)?.map(|p| (Some(p), String::from(if rest.is_empty() { "." } else { rest }))) } else { None }
        }
        _ => None,
    };
    let (start, path) = if let Some(p) = place { p } else { match virt.strip_prefix("/proc/self/fd/").map(|r| r.split_once('/').unwrap_or((r, ""))) {
        Some((n, rest)) if view.is_none() && (follow || !rest.is_empty()) => match n.parse().ok().and_then(|n| get_fd(n).ok()).filter(|f| f.lock().at.is_some()) {
            Some(f) => (mount::file_pos(&f), String::from(rest)),
            None => (start, String::from(path)),
        },
        _ => (start, String::from(path)),
    } };
    let path = path.as_str();
    let dotted = matches!(path.trim_end_matches('/').rsplit('/').next(), Some("." | ".."));
    if view.is_none() && start.is_none() && !vfs::restricted() {
        let node = match vfs::lookup(&virt, follow) { Ok(n) => Some(n), Err(ENOENT) => None, Err(e) => return Err(e) };
        return Ok(At { path: virt.clone(), virt, node, pos: None, dotted: false, file: None });
    }
    let confined = view.is_some() || start.is_some();
    let root = match &view { Some(v) => v.root.clone(), None => mount::global_pos() };
    let (uid, gid) = creds();
    let search = |n: &Node| vfs::access(n, uid, gid, 1);
    let found = match start {
        Some(s) => mount::walk_from(&root, s, path, follow, Some(&search))?,
        // (ordinary tasks: as above, by the text of the path)
        None => mount::walk_from(&root, (*root).clone(), &virt, follow, if confined { Some(&search) } else { None })?,
    };
    if let Some(f) = found.file { return Ok(At { path: virt.clone(), virt, node: None, pos: None, dotted: false, file: Some(f) }); }
    let node = if found.missing.is_none() { Some(found.pos.last().node.clone()) } else { None };
    let mut path = mount::show_path("", Some(&found.pos), view.as_deref());
    if path.is_empty() { path = virt.clone(); }
    if let Some(n) = &found.missing { if !path.ends_with('/') { path.push('/'); } path.push_str(n); }
    Ok(At { virt, path, node, pos: Some((found.pos, found.missing)), dotted: dotted && confined, file: None })
}

pub fn upath_at(dirfd: i64, ptr: u64, follow: bool) -> Result<At, i64> {
    let s = ustr(ptr)?;
    if s.is_empty() { return Err(ENOENT); }
    resolve_at(dirfd, &s, follow)
}

impl At {
    pub fn node(&self) -> Result<Arc<Node>, i64> { self.node.clone().ok_or(ENOENT) }
    /// /proc/self/fd/N of what is no file on a disk (one in /proc, a device): it
    /// was opened somewhere, and that is what is meant.
    pub fn placed(mut self) -> At {
        if self.node.is_none() { if let Some(p) = self.file.take_if(|f| f.lock().at.is_some()).and_then(|f| mount::file_pos(&f)) { self.node = Some(p.last().node.clone()); self.pos = Some((p, None)); } }
        self
    }
    /// open(O_CREAT) made it.
    pub fn created(&mut self, node: Arc<Node>) {
        if let Some((p, missing)) = &mut self.pos {
            let mnt = p.last().mnt.clone();
            if let Some(name) = missing.take() { p.chain.push((name, Loc { node: node.clone(), mnt })); }
        }
        self.node = Some(node);
    }
    /// The node, to change it: of an overlay, the one in its upper directory.
    /// `empty`: what is in it is not needed.
    pub fn node_w(&mut self, empty: bool) -> Result<Arc<Node>, i64> {
        let n = self.node()?;
        self.check_rw()?;
        if !crate::fs::overlay::any() { return Ok(n); }
        let link = matches!(n.inner.lock().kind, vfs::Kind::Symlink(_));
        let walked = if self.pos.is_some() { None } else { let r = mount::global_pos(); mount::walk_from(&r, (*r).clone(), &self.path, !link, None).ok().map(|f| f.pos) };
        let Some(p) = walked.as_ref().or(self.pos.as_ref().map(|p| &p.0)) else { return Ok(n) };
        let k = p.chain.len();
        if k < 2 || !Arc::ptr_eq(&p.last().node, &n) { return Ok(n); }
        let new = crate::fs::overlay::copy_up(&p.chain[k - 2].1.node, &p.chain[k - 1].0, &n, empty)?;
        if let Some((p, None)) = &mut self.pos { if let Some(l) = p.chain.last_mut() { l.1.node = new.clone(); } }
        self.node = Some(new.clone());
        Ok(new)
    }
    pub fn exists(&self) -> bool { self.node.is_some() }
    pub fn mnt(&self) -> Option<&Arc<Mnt>> { self.pos.as_ref().map(|p| &p.0.last().mnt) }
    /// Flags of the mount it is on (0: an ordinary path, where none count).
    /// In the tree made at boot, not on a mount of somebody's namespace?
    pub fn pos_none(&self) -> bool { self.pos.is_none() }
    pub fn flags(&self) -> u32 { self.mnt().map_or(0, |m| m.flags()) }
    /// On a mount of the caller's own namespace?
    pub fn in_own_ns(&self) -> bool {
        let Some((p, _)) = &self.pos else { return true };
        match (proc::with_current(|p| p.view.as_ref().and_then(|v| v.ns.clone())), &p.ns) {
            (None, None) => true,
            (Some(a), Some(b)) => Arc::ptr_eq(&a, b) && a.holds(p.last().mnt.id),
            _ => false,
        }
    }
    /// Is it seen through an overlay (whose lower directories nobody changes)?
    fn in_overlay(&self) -> bool {
        if !crate::fs::overlay::any() { return false; }
        let walked = if self.pos.is_some() { None } else { let r = mount::global_pos(); mount::walk_from(&r, (*r).clone(), &self.path, false, None).ok().map(|f| f.pos) };
        let Some(p) = walked.as_ref().or(self.pos.as_ref().map(|p| &p.0)) else { return false };
        p.chain.iter().rev().take(2).any(|(_, l)| crate::fs::overlay::is_overlay(&l.node))
    }
    pub fn check_rw(&self) -> Result<(), i64> {
        // (also a filesystem the kernel can only read)
        let node = self.node.clone().or_else(|| self.pos.as_ref().map(|p| p.0.last().node.clone()));
        if node.is_some_and(|n| { let v = n.inner.lock().vol; v != 0 && v != crate::fs::overlay::OVERLAY && crate::fs::volume::read_only(v) }) && !self.in_overlay() { return Err(EROFS); }
        mount::check_rw(self.mnt())
    }
    /// The place, for a descriptor or a working directory (None: ordinary).
    pub fn pos(self) -> Option<Arc<Pos>> { self.pos.map(|p| Arc::new(p.0)) }
    /// The place, also for an ordinary path.
    pub fn place(self) -> Result<Pos, i64> {
        if self.node.is_none() { return Err(ENOENT); }
        match self.pos {
            Some((p, _)) => Ok(p),
            None => { let r = mount::global_pos(); mount::walk_from(&r, (*r).clone(), &self.virt, true, None).map(|f| f.pos) }
        }
    }

    /// The directory it is an entry of, and its name there.
    fn entry(&self) -> Result<(Arc<Node>, String), i64> {
        match &self.pos {
            None => vfs::parent_of(&self.path),
            Some((p, Some(name))) => Ok((p.last().node.clone(), name.clone())),
            Some((p, None)) => {
                let n = p.chain.len();
                if n < 2 || self.dotted { return Err(EBUSY); }
                Ok((p.chain[n - 2].1.node.clone(), p.chain[n - 1].0.clone()))
            }
        }
    }

    /// Where to create it: it must not exist, and the caller be allowed to.
    pub fn creatable(&self) -> Result<(Arc<Node>, String), i64> {
        if self.exists() { return Err(EEXIST); }
        let (dir, name) = self.entry()?;
        if !dir.is_dir() { return Err(ENOTDIR); }
        self.check_rw()?;
        writable(&dir)?;
        Ok((dir, name))
    }

    /// Where to remove it from.
    pub fn removable(&self) -> Result<(Arc<Node>, String), i64> {
        let node = self.node()?;
        let (dir, name) = self.entry()?;
        if self.pos.as_ref().is_some_and(|(p, _)| is_root(p.last())) || mount::is_graft(&dir, &name) { return Err(EBUSY); }
        self.check_rw()?;
        writable(&dir)?;
        // in a sticky directory (/tmp) only one's own
        let (mode, duid) = { let g = dir.inner.lock(); (g.mode, g.uid) };
        if mode & 0o1000 != 0 {
            let (o, g) = { let n = node.inner.lock(); (n.uid, n.gid) };
            if !proc::with_current(|p| p.uid == o || p.uid == duid || p.inode_capable(o, g, CAP_FOWNER)) { return Err(EPERM); }
        }
        Ok((dir, name))
    }

    /// The mount of the directory it is an entry of.
    fn entry_mnt(&self) -> Option<&Arc<Mnt>> {
        let (p, missing) = self.pos.as_ref()?;
        let n = p.chain.len();
        Some(&p.chain[if missing.is_none() && n > 1 { n - 2 } else { n - 1 }].1.mnt)
    }
    /// Are both entries (`file`: this file and that entry) on one mount?
    pub fn same_mount(&self, o: &At, file: bool) -> bool {
        match (if file { self.mnt() } else { self.entry_mnt() }, o.entry_mnt()) { (Some(a), Some(b)) => a.id == b.id, _ => true }
    }
}

fn is_root(l: &Loc) -> bool { Arc::ptr_eq(&l.node, &l.mnt.node) }

fn writable(dir: &Node) -> Result<(), i64> {
    let (uid, gid) = creds();
    if vfs::access(dir, uid, gid, 3) { Ok(()) } else { Err(EACCES) }
}

/// Is the file behind a descriptor on a read-only mount?
pub fn fd_check_rw(f: &FileRef) -> Result<(), i64> {
    let (at, path) = { let g = f.lock(); (g.at.clone(), if g.at.is_none() && vfs::restricted() { g.path.clone() } else { String::new() }) };
    match at {
        Some(p) => mount::check_rw(Some(&p.last().mnt)),
        None if !path.is_empty() && mount::global_flags(&path) & mount::RO != 0 => Err(EROFS),
        None => Ok(()),
    }
}

/// Make `at`, a directory the caller may enter, its working directory.
pub fn set_cwd(at: At) -> i64 {
    let n = match at.node() { Ok(n) => n, Err(e) => return e };
    if !n.is_dir() { return ENOTDIR; }
    let (uid, gid) = creds();
    if !vfs::access(&n, uid, gid, 1) { return EACCES; }
    let mut path = at.path.clone();
    let pos = at.pos();
    if pos.is_none() {
        // where it really is, not the symbolic links that led there
        let r = mount::global_pos();
        if let Ok(f) = mount::walk_from(&r, (*r).clone(), &path, true, None) {
            let real = mount::show_path("", Some(&f.pos), None);
            if f.missing.is_none() && !real.is_empty() && vfs::lookup(&real, true).is_ok_and(|x| Arc::ptr_eq(&x, &n)) { path = real; }
        }
    }
    proc::with_fs(|p| {
        let (path, pos) = (path.clone(), pos.clone());
        // an ordinary task goes on with the path alone if that leads there
        p.cwd_at = if p.view.is_none() && pos.as_ref().is_some_and(|x| x.ns.is_none()) { None } else { pos };
        p.cwd = path;
    });
    0
}

/// The open file itself (fchdir, AT_EMPTY_PATH).
pub fn at_fd(f: &FileRef) -> Result<At, i64> {
    let view: Option<Arc<View>> = proc::with_current(|p| p.view.clone());
    let (path, at) = { let g = f.lock(); (g.path.clone(), g.at.is_some()) };
    let node = crate::fs::file::node_of(f).ok_or(ENOTDIR)?;
    if view.is_none() && !at { return Ok(At { virt: path.clone(), path, node: Some(node), pos: None, dotted: false, file: None }); }
    let pos = mount::file_pos(f).ok_or(ENOTDIR)?;
    let path = mount::show_path(&path, Some(&pos), view.as_deref());
    Ok(At { virt: path.clone(), path, node: Some(node), pos: Some((pos, None)), dotted: false, file: None })
}
