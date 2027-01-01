//! Paths from user space: every system call that takes one resolves it here.
//!
//! An ordinary task's path is followed through the global tree (vfs::follow).
//! A task in a mount namespace or a chroot, a descriptor opened by one, and the
//! paths that need the way back take the walk of fs::mount. Both tell the mount
//! a file is on and the directory it is in. What is done with the file goes by
//! these and not by the text of its path: others can give the names in it to
//! something else meanwhile.
use super::*;
use crate::fs::mount::{self, Found, Loc, Mnt, Pos, View};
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
    /// in the global tree, for an ordinary task, instead of `pos`: its mount, and
    /// the directory it is an entry of with its name there, which may be missing
    mnt: Option<Arc<Mnt>>,
    dir: Option<(Loc, String)>,
    /// no symbolic link is in `path`
    real: bool,
    /// ends in "." or ".."
    pub dotted: bool,
    /// /proc/PID/fd/N of something that is in no directory: a pipe, a socket
    pub file: Option<FileRef>,
}

fn dotted(path: &str) -> bool { matches!(path.trim_end_matches('/').rsplit('/').next(), Some("." | "..")) }

/// "self" in a path in /proc: which task that is, as the path may be kept for
/// longer and used by others.
fn whose(path: String) -> String {
    let Some(rest) = path.strip_prefix("/proc/") else { return path };
    let (who, tail) = rest.split_at(rest.find('/').unwrap_or(rest.len()));
    let pid = match who { "self" => proc::with_current(|p| p.tgid), "thread-self" => proc::current_pid(), _ => return path };
    alloc::format!("/proc/{}{}", pid, tail)
}

impl At {
    /// What the walk of fs::mount found.
    fn of(virt: String, path: &str, found: Found, view: Option<&View>) -> At {
        let dotted = dotted(path);
        if let Some(f) = found.file { return At { path: virt.clone(), virt, node: None, pos: None, mnt: None, dir: None, real: false, dotted: false, file: Some(f) }; }
        let Found { pos, missing, .. } = found;
        let node = if missing.is_none() { Some(pos.last().node.clone()) } else { None };
        let add = |mut s: String| { if let Some(n) = &missing { if !s.ends_with('/') { s.push('/'); } s.push_str(n); } s };
        if view.is_none() && pos.ns.is_none() {
            let (real, path, mnt) = (pos.whole(), add(pos.global_path()), pos.last().mnt.clone());
            let mut chain = pos.chain;
            let last = chain.pop();
            let dir = match missing { Some(name) => last.map(|l| (l.1, name)), None => chain.pop().zip(last).map(|(d, l)| (d.1, l.0)) };
            let path = if mnt.is_proc() { whose(path) } else { path };
            return At { virt, path, node, pos: None, mnt: Some(mnt), dir, real, dotted, file: None };
        }
        let mut path = mount::show_path("", Some(&pos), view);
        if path.is_empty() { path = virt.clone(); }
        At { virt, path: add(path), node, pos: Some((pos, missing)), mnt: None, dir: None, real: false, dotted, file: None }
    }
}

/// openat2 with RESOLVE_*: rules for every step of the way.
pub fn upath_how(dirfd: i64, ptr: u64, follow: bool, how: u32) -> Result<At, i64> {
    if how == 0 { return upath_at(dirfd, ptr, follow); }
    let path = ustr(ptr)?;
    if path.is_empty() { return Err(ENOENT); }
    if how & mount::CACHED != 0 { return Err(-11); }
    let (view, cwd, cwd_at, cwd_in) = proc::with_current(|p| (p.view.clone(), p.cwd.clone(), p.cwd_at.clone(), p.cwd_in.clone()));
    let root = match &view { Some(v) => v.root.clone(), None => mount::global_pos() };
    let start = if dirfd != AT_FDCWD { mount::file_pos(&get_fd_path(dirfd as u64)?).ok_or(ENOTDIR)? } else {
        match (cwd_at, cwd_in) { (Some(c), _) => (*c).clone(), (None, Some(l)) => mount::place(&cwd, &l), (None, None) => mount::walk_from(&root, (*root).clone(), &cwd, true, None)?.pos }
    };
    let (uid, gid) = creds();
    let search = |n: &Node| vfs::access(n, uid, gid, 1);
    let slash = path.ends_with('/');
    let found = mount::walk_how(&root, start, &path, follow || slash, Some(&search), how)?;
    let at = At::of(path.clone(), &path, found, view.as_deref());
    if (slash || path.ends_with("/.")) && at.no_dir() { return Err(ENOTDIR); }
    Ok(at)
}

/// Resolve a user path relative to `dirfd`. Only the last component may be
/// missing (creating it is up to the caller); `follow` it if a symlink.
pub fn resolve_at(dirfd: i64, path: &str, follow: bool) -> Result<At, i64> {
    let (uid, gid) = creds();
    resolve_by(dirfd, path, follow, &|n| vfs::search(n, uid, gid))
}

/// The same with `may`: which directories the caller may search. The one the
/// path begins at is asked for too, those above it are not: a task can be where
/// it could not go, after it gave up its rights or was handed a descriptor.
/// (`follow` or not, "link/" is what the link leads to.)
pub fn resolve_by(dirfd: i64, path: &str, follow: bool, may: &dyn Fn(&Node) -> bool) -> Result<At, i64> {
    let slash = path.ends_with('/');
    let at = entry_by(dirfd, path, follow || slash, may)?;
    if (slash || path.ends_with("/.")) && at.no_dir() { return Err(ENOTDIR); }
    Ok(at)
}

fn entry_by(dirfd: i64, path: &str, follow: bool, may: &dyn Fn(&Node) -> bool) -> Result<At, i64> {
    let relative = !path.starts_with('/');
    let (view, cwd, cwd_at, cwd_in) = proc::with_current(|p| if relative { (p.view.clone(), p.cwd.clone(), p.cwd_at.clone(), p.cwd_in.clone()) } else { (p.view.clone(), String::new(), None, None) });
    let (base, start, here) = if !relative || dirfd == AT_FDCWD { (cwd, cwd_at.map(|c| (*c).clone()), cwd_in) } else {
        let f = get_fd_path(dirfd as u64)?;
        let (p, at) = { let g = f.lock(); (g.path.clone(), g.at.is_some()) };
        if at || view.is_some() { (p, Some(mount::file_pos(&f).ok_or(ENOTDIR)?), None) } else { (p, None, Some(file::loc(&f).ok_or(ENOTDIR)?)) }
    };
    if view.is_none() && start.is_none() { return ordinary(&base, !relative || dirfd == AT_FDCWD, here, path, follow, may); }
    let virt = vfs::normalize(&base, path);
    let root = match &view { Some(v) => v.root.clone(), None => mount::global_pos() };
    let found = match start {
        Some(s) => mount::walk_from(&root, s, path, follow, Some(may))?,
        None => mount::walk_from(&root, (*root).clone(), if relative { &virt } else { path }, follow, Some(may))?,
    };
    Ok(At::of(virt, path, found, view.as_deref()))
}

/// The path of an ordinary task. A relative one begins at `here` (None: "/"),
/// which had the path `base`; `real`: with no links in it.
fn ordinary(base: &str, real: bool, here: Option<Loc>, path: &str, follow: bool, may: &dyn Fn(&Node) -> bool) -> Result<At, i64> {
    let start = match here {
        // (a directory of a task is made anew for each look, and nobody can give
        // its name to something else)
        Some(l) if l.mnt.is_proc() => match vfs::follow(mount::global_root(), base, true, None) {
            Ok(Some(vfs::Trail { at: Some(now), .. })) if now.mnt.id == l.mnt.id => now,
            _ => mount::settle(base, &l).ok_or(ENOENT)?.last().clone(),
        },
        Some(l) => l,
        None => mount::global_root(),
    };
    let virt = vfs::normalize(base, path);
    if let Some(t) = vfs::follow(start.clone(), path, follow, Some(may))? {
        let mnt = t.at.as_ref().or(t.dir.as_ref().map(|d| &d.0)).map(|l| l.mnt.clone());
        let shown = if mnt.as_ref().is_some_and(|m| m.is_proc()) { whose(virt.clone()) } else { virt.clone() };
        return Ok(At { virt, path: shown, node: t.at.map(|l| l.node), pos: None, mnt, dir: t.dir, real: real && !t.links, dotted: dotted(path), file: None });
    }
    let root = mount::global_pos();
    let from = if path.starts_with('/') { (*root).clone() } else { mount::place(base, &start) };
    // the names after the last ".." stay as they were given
    let (mut at, mut up) = (0, 0);
    for c in path.split('/') { at += c.len(); if c == ".." { up = at; } at += 1; }
    let rest = path[up..].trim_start_matches('/');
    let (from, virt) = if up == 0 { (from, virt) } else {
        if !from.whole() { return Err(ENOENT); }
        let f = mount::walk_from(&root, from, &path[..up], true, Some(may))?;
        let virt = vfs::normalize(&f.pos.global_path(), rest);
        (f.pos, virt)
    };
    Ok(At::of(virt, path, mount::walk_from(&root, from, rest, follow, Some(may))?, None))
}

pub fn upath_at(dirfd: i64, ptr: u64, follow: bool) -> Result<At, i64> {
    let s = ustr(ptr)?;
    if s.is_empty() { return Err(ENOENT); }
    resolve_at(dirfd, &s, follow)
}

/// An entry of a directory that is to be made, moved or removed: a link is the
/// link, also with a slash behind it, and then it is no directory (`new`: it is there).
pub fn upath_entry(dirfd: i64, ptr: u64, new: bool) -> Result<At, i64> {
    let s = ustr(ptr)?;
    if s.is_empty() { return Err(ENOENT); }
    let (uid, gid) = creds();
    let at = entry_by(dirfd, &s, false, &|n| vfs::search(n, uid, gid))?;
    if (!new && s.ends_with('/') || s.ends_with("/.")) && at.no_dir() { return Err(ENOTDIR); }
    Ok(at)
}

impl At {
    /// It is there, and no directory.
    fn no_dir(&self) -> bool { self.file.is_some() || self.node.as_ref().is_some_and(|n| !n.is_dir()) }
    pub fn node(&self) -> Result<Arc<Node>, i64> { self.node.clone().ok_or(ENOENT) }
    /// /proc/self/fd/N of what is no file on a disk (one in /proc, a device): it
    /// was opened somewhere, and that is what is meant.
    pub fn placed(mut self) -> At {
        if self.node.is_none() { if let Some(p) = self.file.take_if(|f| f.lock().at.is_some()).and_then(|f| mount::file_pos(&f)) { self.node = Some(p.last().node.clone()); self.pos = Some((p, None)); } }
        self
    }
    /// What it is and the mount it is on.
    pub fn loc(&self) -> Option<Loc> { Some(Loc { node: self.node.clone()?, mnt: self.mnt().cloned().unwrap_or_else(|| mount::global_root().mnt) }) }
    /// open(O_CREAT) made it.
    pub fn created(&mut self, node: Arc<Node>) {
        if let Some((p, missing)) = &mut self.pos {
            let mnt = p.last().mnt.clone();
            if let Some(name) = missing.take() { p.chain.push((name, Loc { node: node.clone(), mnt })); }
        }
        self.node = Some(node);
    }
    /// open(O_TMPFILE) made it in this directory.
    pub fn nameless(&mut self, node: Arc<Node>) {
        let name = alloc::format!("#{}", node.ino);
        self.path = alloc::format!("{}/{}", self.path.trim_end_matches('/'), name);
        if let Some((p, None)) = &mut self.pos { let mnt = p.last().mnt.clone(); p.chain.push((name, Loc { node: node.clone(), mnt })); }
        self.node = Some(node);
    }
    /// The node, to change it: of an overlay, the one in its upper directory.
    /// `empty`: what is in it is not needed.
    pub fn node_w(&mut self, empty: bool) -> Result<Arc<Node>, i64> {
        let n = self.node()?;
        self.check_rw()?;
        vfs::fixed(&n, vfs::FL_IMMUTABLE)?;
        let Some(m) = self.mnt().filter(|m| m.is_overlay()) else { return Ok(n) };
        // (a file mounted by itself is an entry of no directory here)
        let entry = if Arc::ptr_eq(&n, &m.node) { None } else { match &self.pos {
            Some((p, _)) => p.chain.len().checked_sub(2).map(|k| (&p.chain[k].1.node, &p.chain[k + 1].0)),
            None => self.dir.as_ref().map(|d| (&d.0.node, &d.1)),
        } };
        let Some((dir, name)) = entry else { return crate::fs::overlay::nameless(&n) };
        let new = crate::fs::overlay::copy_up(dir, name, &n, empty)?;
        if let Some((p, None)) = &mut self.pos { if let Some(l) = p.chain.last_mut() { l.1.node = new.clone(); } }
        self.node = Some(new.clone());
        Ok(new)
    }
    pub fn exists(&self) -> bool { self.node.is_some() }
    pub fn mnt(&self) -> Option<&Arc<Mnt>> { self.pos.as_ref().map(|p| &p.0.last().mnt).or(self.mnt.as_ref()) }
    /// In the tree made at boot, not on a mount of somebody's namespace?
    pub fn pos_none(&self) -> bool { self.pos.is_none() }
    /// Flags of the mount it is on.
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
    pub fn check_rw(&self) -> Result<(), i64> {
        // (also a filesystem the kernel can only read, but not one below an
        // overlay, which nobody changes)
        let node = self.node.as_ref().or(self.pos.as_ref().map(|p| &p.0.last().node)).or(self.dir.as_ref().map(|d| &d.0.node));
        if node.is_some_and(|n| { let v = n.inner.lock().vol; v != 0 && v != crate::fs::overlay::OVERLAY && crate::fs::volume::read_only(v) }) && !self.mnt().is_some_and(|m| m.is_overlay()) { return Err(EROFS); }
        mount::check_rw(self.mnt())
    }
    /// The place, for a program (None: ordinary).
    pub fn pos(self) -> Option<Arc<Pos>> { self.pos.map(|p| Arc::new(p.0)) }
    /// `f` was opened here.
    pub fn opened(self, f: &FileRef) {
        let mut g = f.lock();
        g.from = match &self.pos { Some((p, _)) => p.chain.len().checked_sub(2).map(|i| p.chain[i].1.node.clone()), None => self.dir.as_ref().map(|d| d.0.node.clone()) };
        if let Some((p, _)) = self.pos { return g.place(Arc::new(p)); }
        g.dir = self.dir.filter(|_| self.mnt.as_ref().is_some_and(|m| m.is_overlay()));
        g.mnt = self.mnt;
    }
    /// `path` without symbolic links, for an ordinary path: by the file itself,
    /// as its names may lead somewhere else by now.
    pub fn settled(&self) -> String {
        if self.real { return self.path.clone(); }
        self.loc().and_then(|l| mount::settle(&self.path, &l)).map_or_else(|| self.path.clone(), |p| p.global_path())
    }
    /// The place, also for an ordinary path.
    pub fn place(self) -> Result<Pos, i64> {
        let l = self.loc().ok_or(ENOENT)?;
        Ok(match self.pos { Some((p, _)) => p, None => mount::place(&self.path, &l) })
    }

    /// The place, or that of the directory it is an entry of. None: it is in no
    /// directory at all.
    pub fn above(&self, own: bool) -> Option<Pos> {
        if self.file.is_some() { return None; }
        if let Some((p, missing)) = &self.pos {
            let mut p = p.clone();
            if !own && missing.is_none() && p.chain.len() > 1 { p.chain.pop(); }
            return Some(p);
        }
        if own && self.node.is_some() { return Some(mount::place(&self.path, &self.loc()?)); }
        let up = self.path.trim_end_matches('/').rsplit_once('/').map_or("/", |x| if x.0.is_empty() { "/" } else { x.0 });
        Some(mount::place(up, &self.dir.as_ref()?.0))
    }
    /// The directory it is an entry of, and its name there.
    pub fn entry(&self) -> Result<(Arc<Node>, String), i64> {
        match &self.pos {
            None => {
                let (dir, name) = self.dir.as_ref().filter(|_| !self.dotted || self.node.is_none()).ok_or(EBUSY)?;
                Ok((dir.node.clone(), name.clone()))
            }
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
        vfs::fixed(&dir, vfs::FL_IMMUTABLE)?;
        writable(&dir)?;
        Ok((dir, name))
    }

    /// Where to remove it from.
    pub fn removable(&self) -> Result<(Arc<Node>, String), i64> {
        let node = self.node()?;
        let (dir, name) = self.entry()?;
        if self.mnt().is_some_and(|m| Arc::ptr_eq(&node, &m.node)) || mount::is_graft(&dir, &name) { return Err(EBUSY); }
        self.check_rw()?;
        vfs::fixed(&dir, vfs::FL_IMMUTABLE | vfs::FL_APPEND)?;
        writable(&dir)?;
        vfs::fixed(&node, vfs::FL_IMMUTABLE | vfs::FL_APPEND)?;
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
        match (if file { self.pos.as_ref().map(|p| &p.0.last().mnt) } else { self.entry_mnt() }, o.entry_mnt()) { (Some(a), Some(b)) => a.id == b.id, _ => true }
    }
}

fn writable(dir: &Node) -> Result<(), i64> {
    let (uid, gid) = creds();
    if vfs::access(dir, uid, gid, 3) { Ok(()) } else { Err(EACCES) }
}

/// Is the file behind a descriptor on a read-only mount?
pub fn fd_check_rw(f: &FileRef) -> Result<(), i64> { mount::check_rw(f.lock().mount()) }

/// Make `at`, a directory the caller may enter, its working directory.
pub fn set_cwd(at: At) -> i64 {
    let l = match at.loc().ok_or(ENOENT) { Ok(l) => l, Err(e) => return e };
    if !l.node.is_dir() { return ENOTDIR; }
    let (uid, gid) = creds();
    if !vfs::access(&l.node, uid, gid, 1) { return EACCES; }
    // (an ordinary task: where it really is, not the links that led there)
    let (path, here) = if at.pos.is_none() { (at.settled(), Some(l)) } else { (at.path.clone(), None) };
    let pos = at.pos();
    proc::with_fs(|p| (p.cwd, p.cwd_at, p.cwd_in) = (path.clone(), pos.clone(), here.clone()));
    0
}

/// The path of an ordinary task's working directory now, as it or one above it
/// can have been renamed since. ENOENT: it was removed.
pub fn cwd_now(path: String, here: &Loc) -> Result<String, i64> {
    if here.node.inner.lock().nlink == 0 { return Err(ENOENT); }
    if let Ok(Some(vfs::Trail { at: Some(l), .. })) = vfs::follow(mount::global_root(), &path, true, None) { if l.same(here) { return Ok(path); } }
    Ok(mount::settle(&path, here).map_or(path, |p| p.global_path()))
}

/// The open file itself (fchdir, AT_EMPTY_PATH).
pub fn at_fd(f: &FileRef) -> Result<At, i64> {
    let view: Option<Arc<View>> = proc::with_current(|p| p.view.clone());
    let l = file::loc(f).ok_or(ENOTDIR)?;
    let (path, at, dir) = { let g = f.lock(); (g.path.clone(), g.at.is_some(), g.dir.clone()) };
    if view.is_none() && !at { return Ok(At { virt: path.clone(), path, node: Some(l.node), pos: None, mnt: Some(l.mnt), dir, real: false, dotted: false, file: None }); }
    let pos = mount::file_pos(f).ok_or(ENOTDIR)?;
    Ok(At::of(path.clone(), &path, Found { pos, missing: None, file: None }, view.as_deref()))
}
