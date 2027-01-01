//! Paths, and the calls about files with a name, without the kernel lock.
//!
//! The way goes from lock to lock: the entry of a directory is looked up and
//! its node locked before the directory is let go. So what stands at the place
//! reached is there as long as it is locked: a node that ends waits for that
//! (`left`, in its `drop`), and nobody gets to it any more by then. No counts
//! are kept on the way, only at its end for those who want to have the thing.
//!
//! What is out of the ordinary goes the long way: /proc, FUSE, overlays, what
//! is not read from the disk yet, access lists, all that is denied. That
//! there is no such file is ordinary: programs look for many.
use super::{fetch, file as opened, give, give_all, grab, hold, inside, End, End::Done, Quick, KNOWN};
use crate::arch::smp;
use crate::fs::file::{self, FileKind, FileRef, OpenFile};
use crate::fs::mount::{self, Loc, Mnt, Pos, View};
use crate::fs::vfs::{self, Inner, Kind, Node};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicPtr, Ordering::{Relaxed, SeqCst}};
use crate::fs::held::HeldGuard;
use super::ways::{self, Ending, Facts, From, Known, Trail};

/// Where the paths of ordinary tasks begin. (It changes once at boot; the old
/// one stays.)
static ROOT: AtomicPtr<Mnt> = AtomicPtr::new(core::ptr::null_mut());
pub fn root_is(m: &Arc<Mnt>) { ROOT.store(Arc::into_raw(m.clone()) as *mut Mnt, SeqCst); }

/// Where a path begins, if it may be a known way (swift/ways.rs).
fn beginning(q: &Quick, dirfd: i64, t: &Text) -> From {
    if t.len == 0 || t.b[t.len - 1] == b'/' || q.state.load(SeqCst) != KNOWN { return From::NONE; }
    if !t.whole { return if dirfd == -100 { q.begin.1 } else { From::NONE }; }
    if q.view.is_null() { From { node: root_node(), mnt: 0, view: 0 } } else { q.begin.0 }
}
/// (noted with the kernel lock)
pub fn begins(v: Option<&View>, cwd: *const Node, mnt: *const Mnt) -> (From, From) {
    let view = v.map_or(0, |v| v.id);
    let root = v.map_or(From::NONE, |v| { let l = v.root.last(); From { node: Arc::as_ptr(&l.node), mnt: l.mnt.id, view } });
    (root, if cwd.is_null() || mnt.is_null() { From::NONE } else { From { node: cwd, mnt: unsafe { &*mnt }.id, view } })
}
fn root_node() -> *const Node { let r = ROOT.load(Relaxed); if r.is_null() { core::ptr::null() } else { Arc::as_ptr(unsafe { &(*r).node }) } }

/// Where a task is, as it is known here.
pub fn place(l: Option<&mount::Loc>, name: &str) -> (*const Node, *const Mnt, *const str) {
    let none = core::ptr::null();
    match l {
        Some(l) if l.mnt.is_proc() => (none, core::ptr::null(), name),
        Some(l) => (Arc::as_ptr(&l.node), Arc::as_ptr(&l.mnt), name),
        None => { let r = ROOT.load(Relaxed); if r.is_null() { (none, r, name) } else { (Arc::as_ptr(unsafe { &(*r).node }), r, name) } }
    }
}

/// A node ends: whoever is on his way over it has let it go when this returns.
pub fn left(n: &Node) {
    let me = smp::this();
    n.inner.over();
    while n.inner.is_locked() { if me.bkl_depth == 0 { smp::serve(); } core::hint::spin_loop(); }
}
/// The end of something that needs the kernel lock, if it is in such a call.
pub fn kernel() -> Option<Kernel> { if !inside() || smp::this().bkl_depth != 0 { return None; } smp::bkl_enter(); Some(Kernel) }
pub struct Kernel;
impl Drop for Kernel { fn drop(&mut self) { smp::bkl_exit(); } }

/// The mount a place was reached through.
pub enum On { Root(&'static Mnt), Own(Arc<Mnt>) }
impl core::ops::Deref for On { type Target = Mnt; fn deref(&self) -> &Mnt { match self { On::Root(m) => m, On::Own(m) => m } } }
impl On {
    fn weak(&self) -> Option<alloc::sync::Weak<Mnt>> { match self { On::Own(m) => Some(Arc::downgrade(m)), On::Root(_) => None } }
    fn keep(self) -> Arc<Mnt> { match self { On::Own(m) => m, On::Root(m) => unsafe { Arc::increment_strong_count(m); Arc::from_raw(m) } } }
    fn arc(&self) -> Arc<Mnt> { match self { On::Own(m) => m.clone(), On::Root(m) => unsafe { Arc::increment_strong_count(*m); Arc::from_raw(*m) } } }
    fn of(m: &Arc<Mnt>) -> On { let r = ROOT.load(Relaxed); if Arc::as_ptr(m) == r { On::Root(unsafe { &*r }) } else { On::Own(m.clone()) } }
}

const LONGEST: usize = 384;
const DEEPEST: usize = 40;
/// `whole`: from the root on.
/// (`names`: where they begin, after the walk.)
pub(super) struct Text { pub b: [u8; LONGEST], pub len: usize, pub whole: bool, names: [u16; DEEPEST], steps: usize }
impl Text {
    /// The name a program gives; None: too long, not there, not in UTF-8.
    fn get(from: u64) -> Option<Text> {
        let mut t = Text { b: [0; LONGEST], len: 0, whole: false, names: [0; DEEPEST], steps: 0 };
        while t.len < LONGEST {
            let at = from + t.len as u64;
            let k = (64 - (at & 63) as usize).min(LONGEST - t.len);
            if !fetch(t.b[t.len..].as_mut_ptr(), at, k) { return None; }
            if let Some(z) = t.b[t.len..t.len + k].iter().position(|c| *c == 0) { t.len += z; t.whole = t.b[0] == b'/'; return core::str::from_utf8(&t.b[..t.len]).is_ok().then_some(t); }
            t.len += k;
        }
        None
    }
    fn text(&self) -> &str { unsafe { core::str::from_utf8_unchecked(&self.b[..self.len]) } }
    /// `with` in place of what stands from `from` to `to`.
    pub fn put(&mut self, from: usize, to: usize, with: &[u8]) -> bool {
        let end = from + with.len() + self.len - to;
        if end > LONGEST { return false; }
        self.b.copy_within(to..self.len, from + with.len());
        self.b[from..from + with.len()].copy_from_slice(with);
        self.len = end;
        true
    }
}

/// What a path leads to, and nobody else changes it now.
/// (In this order it is let go: what may be the last of its kind when nothing
/// is locked any more.)
/// `way`: every step, if that was asked for, in a view of its own.
struct Spot { node: &'static Node, g: HeldGuard<'static, Inner>, mnt: On, dir: Option<Arc<Node>>, was: Vec<On>, on: Vec<Arc<Node>>, way: Vec<Loc>, _by: Option<FileRef> }
impl Spot { fn at(node: &'static Node, g: HeldGuard<'static, Inner>, mnt: On, by: Option<FileRef>) -> Option<Spot> { Some(Spot { node, g, mnt, dir: None, was: Vec::new(), on: Vec::new(), way: Vec::new(), _by: by }) } }

/// May the task do this (4 read, 1 search or run) with the node? false: it is
/// not as simple as that, or it may not.
fn may(q: &Quick, g: &Inner, want: u32) -> bool {
    if g.xa_disk || !g.xattrs.is_empty() && g.xattrs.iter().any(|x| x.0 == "system.posix_acl_access") { return false; }
    if q.dac { return want & 1 == 0 || g.mode & 0o111 != 0 || matches!(g.kind, Kind::Dir(_)); }
    let bits = if g.uid == q.fs.0 { g.mode >> 6 } else if g.gid == q.fs.1 || unsafe { &*q.groups }.contains(&g.gid) { g.mode >> 3 } else { g.mode };
    bits & want == want
}
/// Everybody may read it.
fn free(g: &Inner) -> bool { g.mode & 0o444 == 0o444 && !g.xa_disk && g.xattrs.is_empty() }
/// Nothing but what is in memory, with nothing behind it.
pub(super) fn ordinary(g: &Inner) -> bool { g.vol < 0xE000 }

/// What a task with a root or mounts of its own sees. It keeps that until its
/// call is over: declared before what is locked on the way. None: not now.
struct Own(Option<Arc<View>>);
fn view(q: &Quick) -> Option<Own> {
    if q.view.is_null() { return Some(Own(None)); }
    if q.state.load(SeqCst) != KNOWN { return None; }
    Some(Own(Some(unsafe { Arc::increment_strong_count(q.view); Arc::from_raw(q.view) })))
}

/// The node a path begins at.
fn start(q: &Quick, v: &Own, dirfd: i64, t: &Text) -> Option<Spot> {
    let root = ROOT.load(Relaxed);
    if root.is_null() { return None; }
    let root: &'static Mnt = unsafe { &*root };
    if let (true, Some(v)) = (t.whole, &v.0) { let l = v.root.last(); let n: &'static Node = unsafe { &*Arc::as_ptr(&l.node) }; return Spot::at(n, hold(&n.inner)?, On::of(&l.mnt), None); }
    if t.whole { let n: &'static Node = unsafe { &*Arc::as_ptr(&root.node) }; return Spot::at(n, hold(&n.inner)?, On::Root(root), None); }
    if dirfd == -100 {
        if q.cwd.0.is_null() { return None; }
        // (its directory is there as long as nobody has doubts: see `super::file`)
        for _ in 0..2000 {
            if q.state.load(SeqCst) != KNOWN { return None; }
            let n: &'static Node = unsafe { &*q.cwd.0 };
            if let Some(g) = n.inner.try_lock() {
                let m = if q.cwd.1 == root as *const Mnt { On::Root(root) } else { unsafe { Arc::increment_strong_count(q.cwd.1); On::Own(Arc::from_raw(q.cwd.1)) } };
                return Spot::at(n, g, m, None);
            }
            smp::serve();
            core::hint::spin_loop();
        }
        return None;
    }
    let f = opened(q, dirfd as u64)?;
    let (n, g, m) = {
        let o = grab(&f)?;
        let FileKind::Node(n) = &o.kind else { return None };
        let mnt = match (&v.0, &o.at) { (None, None) => o.mnt.as_ref(), (Some(v), Some(at)) if at.of(v.ns.as_ref()) => Some(&at.last().mnt), _ => return None };
        if mnt.is_some_and(|m| m.is_proc()) { return None; }
        let n: &'static Node = unsafe { &*Arc::as_ptr(n) };
        (n, hold(&n.inner)?, match mnt { Some(m) => On::of(m), None => On::Root(root) })
    };
    Spot::at(n, g, m, Some(f))
}

/// Go along the path. Err: what the call returns. `dir`: also in which
/// directory it is.
fn walk(q: &Quick, v: &Own, dirfd: i64, t: &mut Text, follow: bool, dir: bool) -> Option<Result<Spot, i64>> {
    if !q.tree || t.len == 0 { return None; }
    let space = v.0.as_ref().and_then(|v| v.ns.as_deref());
    let mut links = 0;
    // a way that is known, or one to the directory it is in
    let from = beginning(q, dirfd, t);
    // (to open a file in a view every step is wanted)
    let every = dir && v.0.is_some();
    let mut begin: Option<(Spot, usize)> = None;
    // (what is to be kept of this one: the path as it was, and the length of the part)
    let (mut trail, mut was, mut part): (Option<Trail>, Vec<u8>, Option<usize>) = (None, Vec::new(), None);
    let mut kept = false;
    if !from.is_none() {
        let root: &'static Mnt = unsafe { &*ROOT.load(Relaxed) };
        let mut len = t.len;
        match if every { None } else { ways::known(q, t, &mut len, from, follow, root, dir) } {
            Some(Known::Nothing) => return Some(Err(-2)),
            Some(Known::There(n, g, on, d)) => {
                let mut s = Spot::at(n, g, on, None)?;
                if dir { s.dir = Some(d?); }
                t.steps = 0;
                return Some(Ok(s));
            }
            None => {}
        }
        let cut = t.b[..t.len].iter().rposition(|c| *c == b'/').filter(|&i| i > 0 && t.b[i - 1] != b'/' && !matches!(&t.b[i + 1..t.len], b"." | b".."));
        if ways::again(&t.b[..t.len], from, follow) { trail = Some(Trail::new()); was = t.b[..t.len].to_vec(); }
        else if let (Some(i), false) = (cut, every) {
            let mut len = i;
            match ways::known(q, t, &mut len, from, true, root, false) {
                Some(Known::Nothing) => return Some(Err(-2)),
                Some(Known::There(n, g, on, _)) => begin = Some((Spot::at(n, g, on, None)?, len)),
                None => if ways::again(&t.b[..i], from, true) { trail = Some(Trail::new()); was = t.b[..i].to_vec(); part = Some(t.len - i); }
            }
        }
    }
    'again: loop {
        let resumed = begin.is_some();
        let (mut s, mut pos) = match begin.take() { Some(b) => b, None => (start(q, v, dirfd, t)?, 0) };
        let (mut deep, mut names) = (0, [0u16; DEEPEST]);
        loop {
            while pos < t.len && t.b[pos] == b'/' { pos += 1; }
            if pos == t.len { break; }
            let end = t.b[pos..t.len].iter().position(|c| *c == b'/').map_or(t.len, |i| pos + i);
            if !ordinary(&s.g) || !may(q, &s.g, 1) || vfs::proc_space(s.node.ino).is_some() || crate::fs::procfs::conf_dir(s.node.ino).is_some() { return None; }
            let Kind::Dir(m) = &s.g.kind else { return None };
            if t.b[pos] == b'.' {
                if end == pos + 1 { pos = end; continue; }
                // back up: the same way without the last name (there are no
                // links in what is behind)
                if end == pos + 2 && t.b[pos + 1] == b'.' {
                    if deep == 0 && resumed {
                        // (behind the known part)
                        let at = t.b[..pos - 1].iter().rposition(|c| *c == b'/').filter(|&i| i > 0)?;
                        if !t.put(at, end, b"") { return None; }
                        continue 'again;
                    }
                    if deep == 0 { if !t.whole { return None; } pos = end; continue; }
                    if !t.put(names[deep - 1] as usize, end, b"") { return None; }
                    if t.len == 0 { return None; }
                    continue 'again;
                }
            }
            if !s.g.loaded { return None; }
            if let Some(w) = &mut trail {
                if part == Some(t.len + 1 - pos) && !kept { let mut p = w.part(); p.good &= pos > 1; let to = Some((s.g.me_weak(), s.mnt.weak())); ways::keep(&was, from, true, p, to, (t.b[..pos - 1] != was[..]).then_some(&t.b[..pos - 1])); kept = true; }
                w.over(s.node, &s.g, true);
            }
            let Some(it) = m.get(unsafe { core::str::from_utf8_unchecked(&t.b[pos..end]) }) else {
                if end - pos > 255 { return None; }
                if let (Some(w), None) = (trail, part) { ways::keep(&was, from, follow, w, None, None); }
                return Some(Err(-2));
            };
            let mut next: &'static Node = unsafe { &*Arc::as_ptr(it) };
            if core::ptr::eq(next, s.node) { return None; }
            let mut ng = hold(&next.inner)?;
            let last = t.b[end..t.len].iter().all(|c| *c == b'/');
            if let Kind::Symlink(to) = &ng.kind {
                if follow || !last {
                    links += 1;
                    if links > 40 || to.is_empty() || !ordinary(&ng) || s.mnt.flags() & mount::NOSYMFOLLOW != 0 { return None; }
                    if last && s.g.mode & 0o1002 == 0o1002 && ng.uid != s.g.uid && ng.uid != q.numbers[6] { return None; }
                    if let Some(w) = &mut trail { w.over(next, &ng, false); w.good &= s.g.mode & 0o1002 != 0o1002; }
                    let whole = to.starts_with('/');
                    if !t.put(if whole { 0 } else { pos }, end, to.as_bytes()) { return None; }
                    if whole { t.whole = true; continue 'again; }
                    continue;
                }
                if end != t.len { return None; }
            }
            if let Some(space) = space {
                if next.top.load(Relaxed) || s.node.mounts.load(Relaxed) {
                    if let Some(l) = space.over_now(s.node, unsafe { core::str::from_utf8_unchecked(&t.b[pos..end]) }, it, || s.mnt.arc())? {
                        if l.mnt.is_proc() || l.mnt.is_overlay() { s.on.push(l.node); s.was.push(On::Own(l.mnt)); return None; }
                        let was = core::mem::replace(&mut s.mnt, On::of(&l.mnt));
                        if let On::Own(_) = was { s.was.push(was); }
                        if !core::ptr::eq(Arc::as_ptr(&l.node), next) {
                            let n: &'static Node = unsafe { &*Arc::as_ptr(&l.node) };
                            // (locked before it is let go: see above; the place may be one that is gone since)
                            s.on.push(l.node);
                            s.was.push(On::Own(l.mnt));
                            if core::ptr::eq(n, s.node) { return None; }
                            (next, ng) = (n, hold(&n.inner)?);
                        }
                    }
                }
            } else if next.top.load(Relaxed) && s.node.mounts.load(Relaxed) {
                if let Some(m) = mount::over_now(s.node, unsafe { core::str::from_utf8_unchecked(&t.b[pos..end]) })? {
                    let was = core::mem::replace(&mut s.mnt, On::of(&m));
                    if let On::Own(_) = was { s.was.push(was); }
                    if m.is_proc() || m.is_overlay() { return None; }
                }
            }
            if last && dir { s.dir = Some(s.g.me()?); }
            if dir && v.0.is_some() { let l = Loc { node: ng.me()?, mnt: s.mnt.arc() }; s.way.push(l); }
            if deep == DEEPEST { return None; }
            names[deep] = pos as u16;
            deep += 1;
            (s.node, s.g) = (next, ng);
            pos = end;
        }
        t.steps = deep;
        t.names = names;
        if !ordinary(&s.g) || t.b[t.len - 1] == b'/' && !matches!(s.g.kind, Kind::Dir(_)) { return None; }
        if let (Some(w), None) = (trail, part) { let to = Some((s.g.me_weak(), s.mnt.weak())); ways::keep(&was, from, follow, w, to, (t.b[..t.len] != was[..]).then_some(&t.b[..t.len])); }
        return Some(Ok(s));
    }
}

/// The owner, as the task sees him.
fn owner(q: &Quick, mut s: crate::syscall::fs::Stat) -> Option<crate::syscall::fs::Stat> {
    if q.whose.is_null() { return Some(s); }
    if q.state.load(SeqCst) != KNOWN { return None; }
    let u = unsafe { Arc::increment_strong_count(q.whose); Arc::from_raw(q.whose) };
    let o = s.owner();
    let shown = (u.show_now(*o.0, false)?, u.show_now(*o.1, true)?);
    (*o.0, *o.1) = shown;
    Some(s)
}

/// stat, lstat, newfstatat
pub fn stat(q: &Quick, dirfd: i64, p: u64, out: u64, flags: u64) -> Option<End> {
    if flags as u32 & !0x100 != 0 { return if flags as u32 & !0x1100 == 0 { fstat(q, dirfd as u64, p, out) } else { None }; }
    let mut t = Text::get(p)?;
    let from = beginning(q, dirfd, &t);
    let way = if from.is_none() { 0 } else { ways::hash(&t.b[..t.len], from, flags & 0x100 == 0) };
    if way != 0 { if let Some(st) = ways::facts(q, way, &t.b[..t.len], from, flags & 0x100 == 0) { return give_all(out, &owner(q, st)?).then_some(Done(0)); } }
    let v = view(q)?;
    let s = match walk(q, &v, dirfd, &mut t, flags & 0x100 == 0, false)? { Ok(s) => s, Err(e) => return Some(Done(e)) };
    let f = Facts::begin(&s.g);
    let st = crate::syscall::fs::stat_now(s.node, &s.g, &s.mnt)?;
    let (f, n) = (f.end(s.node, st), s.node as *const Node);
    drop(s);
    if way != 0 { ways::learn(way, n, f); }
    give_all(out, &owner(q, st)?).then_some(Done(0))
}
/// `name`: that of newfstatat with AT_EMPTY_PATH, which has to be none (0: fstat)
pub fn fstat(q: &Quick, fd: u64, name: u64, out: u64) -> Option<End> {
    if name != 0 { let mut c = 1u8; if !fetch(&mut c, name, 1) || c != 0 { return None; } }
    let f = opened(q, fd)?;
    let st = (|| {
        let g = grab(&f)?;
        let FileKind::Node(n) = &g.kind else { return None };
        let root = ROOT.load(Relaxed);
        let m: &Mnt = match g.mount() { Some(m) => m, None if root.is_null() => return None, None => unsafe { &*root } };
        let i = hold(&n.inner)?;
        if !ordinary(&i) { return None; }
        crate::syscall::fs::stat_now(n, &i, m)
    })();
    drop(f);
    give_all(out, &owner(q, st?)?).then_some(Done(0))
}
pub fn statx(q: &Quick, dirfd: i64, p: u64, flags: u32, mask: u32, out: u64) -> Option<End> {
    if flags & !0x6900 != 0 || flags & 0x6000 == 0x6000 || mask & (1 << 31 | 0x2000) != 0 { return None; }
    let v = view(q)?;
    let mut t = Text::get(p)?;
    let s = match walk(q, &v, dirfd, &mut t, flags & 0x100 == 0, false)? { Ok(s) => s, Err(e) => return Some(Done(e)) };
    let st = owner(q, crate::syscall::fs::stat_now(s.node, &s.g, &s.mnt)?)?;
    let keeps = matches!(s.g.kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_));
    if keeps && s.g.vol != 0 { return None; }
    let x = crate::syscall::fs::statx_words(&st, s.g.t.b, s.g.fl, keeps, &s.mnt, core::ptr::eq(Arc::as_ptr(&s.mnt.node), s.node), mask);
    drop(s);
    give_all(out, &x).then_some(Done(0))
}
/// access, faccessat
pub fn access(q: &Quick, dirfd: i64, p: u64, mode: u32) -> Option<End> {
    // (asked with the real ids)
    if mode & !5 != 0 || !q.same { return None; }
    let v = view(q)?;
    let mut t = Text::get(p)?;
    let s = match walk(q, &v, dirfd, &mut t, true, false)? { Ok(s) => s, Err(e) => return Some(Done(e)) };
    if mode & 1 != 0 && s.mnt.flags() & mount::NOEXEC != 0 || mode != 0 && !may(q, &s.g, mode) { return None; }
    Some(Done(0))
}
pub fn readlink(q: &Quick, dirfd: i64, p: u64, to: u64, len: u64) -> Option<End> {
    let v = view(q)?;
    let mut t = Text::get(p)?;
    let s = match walk(q, &v, dirfd, &mut t, false, false)? { Ok(s) => s, Err(e) => return Some(Done(e)) };
    let Kind::Symlink(l) = &s.g.kind else { return matches!(s.g.kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_)).then_some(Done(-22)) };
    if l.is_empty() || len as i32 <= 0 { return None; }
    let k = l.len().min(len as usize);
    give(to, l.as_ptr(), k).then_some(Done(k as i64))
}

/// Only to read, and what is there.
pub fn open(q: &Quick, dirfd: i64, p: u64, flags: u32) -> Option<End> {
    // (and O_LARGEFILE)
    if flags & !(file::O_CLOEXEC | file::O_NONBLOCK | file::O_DIRECTORY | file::O_NOFOLLOW | file::O_NOCTTY | 0o100000 | 0o400000) != 0 { return None; }
    let mut t = Text::get(p)?;
    let (start, follow) = (beginning(q, dirfd, &t), flags & file::O_NOFOLLOW == 0);
    let known = if start.is_none() { 0 } else { ways::hash(&t.b[..t.len], start, follow) };
    if known != 0 { if let Some((it, spot, at, dir)) = ways::opening(q, known, &t.b[..t.len], start, follow) {
        let told = it.watch.load(Relaxed) != 0 || spot.from.as_ref().is_some_and(|d| d.watch.load(Relaxed) != 0) || crate::fs::notify::wide_any();
        if told || !dir && flags & file::O_DIRECTORY != 0 { return None; }
        return number(q, file::plain_open(it, spot, flags & !file::O_CLOEXEC, at), flags);
    } }
    let v = view(q)?;
    let s = match walk(q, &v, dirfd, &mut t, follow, true)? { Ok(s) => s, Err(e) => return Some(Done(e)) };
    let dir = matches!(s.g.kind, Kind::Dir(_));
    if !s.g.loaded || !dir && (flags & file::O_DIRECTORY != 0 || !matches!(s.g.kind, Kind::File(_) | Kind::Shm(_))) || !may(q, &s.g, 4) { return None; }
    // (somebody wants to know, or to be asked)
    if s.node.watch.load(Relaxed) != 0 || s.dir.as_ref().is_some_and(|d| d.watch.load(Relaxed) != 0) || crate::fs::notify::wide_any() { return None; }
    let it = s.g.me()?;
    let (all, turn) = (free(&s.g), s.node.inner.turn());
    let Spot { node: _, g, mnt, dir: mut from, was: _was, on: _on, way, _by } = s;
    drop(g);
    let mut at = None;
    let name = if let Some(v) = &v.0 {
        // (the way there, by every directory: `Pos`)
        let base: Arc<Pos> = if t.whole { v.root.clone() } else if dirfd == -100 {
            if q.state.load(SeqCst) != KNOWN || q.way.is_null() { return None; }
            unsafe { Arc::increment_strong_count(q.way); Arc::from_raw(q.way) }
        } else {
            let f = opened(q, dirfd as u64)?;
            let r = grab(&f).map(|g| g.at.clone());
            drop(f);
            r??
        };
        let mut pos = Pos { ns: v.ns.clone(), chain: Vec::with_capacity(base.chain.len() + way.len()) };
        pos.chain.extend(base.chain.iter().cloned());
        if way.len() != t.steps { return None; }
        for (l, from) in way.into_iter().zip(t.names) {
            let s = &t.text()[from as usize..];
            pos.chain.push((String::from(&s[..s.find('/').unwrap_or(s.len())]), l));
        }
        if from.is_none() { from = pos.chain.len().checked_sub(2).map(|i| pos.chain[i].1.node.clone()); }
        let name = mount::show_path("", Some(&pos), Some(v));
        at = Some(Arc::new(pos));
        name
    } else {
        // (with no links in it)
        let name = t.text();
        if t.whole { vfs::normalize("", name) } else if dirfd == -100 {
            if q.state.load(SeqCst) != KNOWN { return None; }
            vfs::normalize(unsafe { &*q.cwd.2 }, name.trim_start_matches('/'))
        } else {
            let f = opened(q, dirfd as u64)?;
            let r = grab(&f).map(|g| vfs::normalize(&g.path, name.trim_start_matches('/')));
            drop(f);
            r?
        }
    };
    let mnt = if at.is_none() { Some(mnt.keep()) } else { None };
    let spot = Arc::new(file::Place { path: name, mnt, from });
    if known != 0 && all { ways::learn_open(known, &it, turn, dir, &spot, &at); }
    number(q, file::plain_open(it, spot, flags & !file::O_CLOEXEC, at), flags)
}
/// The file gets a place in the table.
fn number(q: &Quick, f: FileRef, flags: u32) -> Option<End> {
    let mut f = Some(f);
    let r = descriptors(q, |t| {
        let fd = t.fds.iter().position(|x| x.is_none()).unwrap_or(t.fds.len());
        if fd >= q.nofile { return -24; }
        if fd == t.fds.len() { t.fds.push(None); t.cloexec.push(false); }
        t.fds[fd] = f.take();
        t.cloexec[fd] = flags & file::O_CLOEXEC != 0;
        fd as i64
    });
    drop(f);
    Some(Done(r?))
}
/// The table of descriptors, locked (`super::file` says why it is there).
fn descriptors<R>(q: &Quick, f: impl FnOnce(&mut crate::proc::Files) -> R) -> Option<R> {
    for _ in 0..2000 {
        if q.state.load(SeqCst) != KNOWN { return None; }
        if let Some(mut t) = unsafe { &*q.files }.try_lock() { return Some(f(&mut t)); }
        smp::serve();
        core::hint::spin_loop();
    }
    None
}

/// A file whose end is nothing but that.
pub fn simple(o: &OpenFile) -> bool {
    let FileKind::Node(n) = &o.kind else { return false };
    if o.flags & file::O_PATH != 0 || o.at.is_some() && o.flags & file::O_ACCMODE != file::O_RDONLY || o.told.is_some() || o.owner.is_some() || o.map.is_some() || o.dir.is_some() || o.fifo.is_some() || o.quiet { return false; }
    if n.watch.load(Relaxed) != 0 || o.from.as_ref().is_some_and(|d| d.watch.load(Relaxed) != 0) || crate::fs::notify::wide_any() || crate::fs::locks::maybe(Arc::as_ptr(n) as usize) { return false; }
    o.plain || hold(&n.inner).is_some_and(|g| ordinary(&g) && matches!(g.kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_)))
}
pub fn close(q: &Quick, fd: u64) -> Option<End> {
    let f: FileRef = opened(q, fd)?;
    let ok = grab(&f).is_some_and(|g| simple(&g));
    // (what is there now may be another one)
    let old = if ok { descriptors(q, |t| t.fds.get_mut(fd as u32 as usize).and_then(|s| s.take_if(|x| Arc::ptr_eq(x, &f)))) } else { None };
    drop(f);
    old??;
    Some(Done(0))
}
/// The flags of a descriptor, and those of the file.
pub fn fcntl(q: &Quick, fd: u64, cmd: u32, arg: u64) -> Option<End> {
    match cmd {
        1 | 2 => descriptors(q, |t| { let i = fd as u32 as usize; if !t.fds.get(i).is_some_and(|f| f.is_some()) { return None; } if cmd == 2 { t.cloexec[i] = arg & 1 != 0; return Some(Done(0)); } Some(Done(t.cloexec[i] as i64)) })?,
        3 => { let f = opened(q, fd)?; let r = grab(&f).map(|g| g.flags); drop(f); let r = r?; (r & file::O_PATH == 0).then_some(Done((r & !file::O_CREAT) as i64)) }
        _ => None,
    }
}
