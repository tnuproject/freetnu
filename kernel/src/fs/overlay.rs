//! overlay: one directory tree shown over others (mount -t overlay -o
//! lowerdir=A:B,upperdir=U,workdir=W). What is written goes to the upper
//! directory; the lower ones never change.
//!
//! A directory of the overlay is a node of its own, filled on first use. A
//! file in it is the very node of the upper or lower directory it comes
//! from: reading and mapping it costs nothing, and writing to one of the
//! upper directory needs nothing more. Whoever is about to change a file of
//! a lower one asks `copy_up` first (syscall::path, `At::node_w`). Changes of
//! directories arrive from vfs::create_in and the like, and are made in the
//! upper directory and in the node shown.
//!
//! A deleted name of a lower directory is an empty file with the attribute
//! trusted.overlay.whiteout, and a directory that hides the ones below it
//! has trusted.overlay.opaque, as with Linux. (user.overlay.* in an overlay
//! mounted in a user namespace, whose root may not write the others.)
use super::vfs::{self, Kind, Node, CLEAN};
use crate::proc::cred::{self, UserNsRef};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};
use spin::Mutex;

/// `Inner::vol` of the directories here.
pub const OVERLAY: u16 = u16::MAX - 3;
const WHITEOUT: &str = "trusted.overlay.whiteout";
const OPAQUE: &str = "trusted.overlay.opaque";
const USER_WHITEOUT: &str = "user.overlay.whiteout";
const USER_OPAQUE: &str = "user.overlay.opaque";
const EOVERFLOW: i64 = -75;
const EIO: i64 = -5; const EXDEV: i64 = -18; const EROFS: i64 = -30; const ESTALE: i64 = -116;

#[derive(Clone)]
struct Info { upper: Option<Arc<Node>>, lowers: Vec<Arc<Node>>, parent: Weak<Node>, name: String, ro: bool, /** the user namespace it was mounted in */ by: UserNsRef }
/// By number of the node shown.
static DIRS: Mutex<BTreeMap<u64, Info>> = Mutex::new(BTreeMap::new());
static COUNT: AtomicUsize = AtomicUsize::new(0);

/// Is there any overlay? (Paths need no second look while there is none.)
pub fn any() -> bool { COUNT.load(Ordering::Relaxed) != 0 }
/// A node shown is gone (Node::drop).
pub fn forget(ino: u64) {
    let gone = DIRS.lock().remove(&ino);
    if gone.is_some() { COUNT.fetch_sub(1, Ordering::Relaxed); }
}

fn info(d: &Node) -> Result<Info, i64> { DIRS.lock().get(&d.ino).cloned().ok_or(EIO) }
pub fn is_overlay(d: &Node) -> bool { d.inner.lock().vol == OVERLAY }

fn has(n: &Node, attr: &str) -> bool { vfs::ensure_xattrs(n); n.inner.lock().xattrs.iter().any(|x| x.0 == attr) }
/// (mode 0: how they are all made, and nothing else is asked about)
pub fn whiteout_here(n: &Node) -> bool { n.inner.lock().mode == 0 && is_whiteout(n) }
fn is_whiteout(n: &Node) -> bool { !n.is_dir() && n.size() == 0 && (has(n, WHITEOUT) || has(n, USER_WHITEOUT)) }
fn is_opaque(n: &Node) -> bool { has(n, OPAQUE) || has(n, USER_OPAQUE) }
/// Attributes of the overlay itself.
fn ours(name: &str) -> bool { name.starts_with("trusted.overlay.") || name.starts_with("user.overlay.") }
/// What the root of a user namespace changes must belong to users of it: a
/// file of anyone else is not copied to where it can be written, and nothing
/// is made in the directory of anyone else.
fn mapped(by: &UserNsRef, n: &Node) -> Result<(), i64> {
    if by.is_none() { return Ok(()); }
    let (uid, gid) = { let g = n.inner.lock(); (g.uid, g.gid) };
    if cred::mapped(by, uid, gid) { Ok(()) } else { Err(EOVERFLOW) }
}
fn set(n: &Node, attr: &str, v: &[u8]) {
    let mut g = n.inner.lock();
    if g.xattrs.iter().any(|x| x.0 == attr) { return; }
    g.xattrs.push((attr.to_string(), v.to_vec()));
    g.xa_dirty = true;
    g.mark_meta();
}
/// Mode, owner, time and attributes of `from`, but for the overlay's own.
fn dress(from: &Node, to: &Node) {
    vfs::ensure_xattrs(from);
    let (mode, uid, gid, t, xa) = { let g = from.inner.lock(); (g.mode, g.uid, g.gid, g.t, g.xattrs.clone()) };
    let mut g = to.inner.lock();
    let own: Vec<_> = g.xattrs.iter().filter(|x| ours(&x.0)).cloned().collect();
    (g.mode, g.uid, g.gid, g.t) = (mode, uid, gid, t);
    g.xattrs = xa.into_iter().filter(|x| !ours(&x.0)).chain(own).collect();
    g.xa_dirty = true;
    g.mark_meta();
}

fn show(i: Info) -> Result<Arc<Node>, i64> {
    let src = i.upper.as_ref().or(i.lowers.first()).ok_or(EIO)?.clone();
    let n = Node::new_dir(0o755, 0, 0);
    dress(&src, &n);
    {
        let mut g = n.inner.lock();
        g.xattrs.retain(|x| !ours(&x.0));
        (g.vol, g.loaded, g.saved_ver, g.dirty_from) = (OVERLAY, false, g.ver, CLEAN);
    }
    DIRS.lock().insert(n.ino, i);
    COUNT.fetch_add(1, Ordering::Relaxed);
    Ok(n)
}

/// The root of a new overlay. `lowers`: the topmost first.
/// `by`: mounted by the root of a user namespace.
pub fn new(lowers: Vec<Arc<Node>>, upper: Option<Arc<Node>>, by: UserNsRef) -> Result<Arc<Node>, i64> {
    let ro = upper.is_none();
    if let Some(u) = &upper { mapped(&by, u)?; }
    show(Info { upper, lowers, parent: Weak::new(), name: String::new(), ro, by })
}

/// Fill a directory.
pub fn load(d: &Node) {
    let Ok(i) = info(d) else { d.inner.lock().loaded = true; return };
    let mut out: BTreeMap<String, Arc<Node>> = BTreeMap::new();
    // directories in several layers: (upper, lowers); done: decided by a layer above
    let mut dirs: BTreeMap<String, (Option<Arc<Node>>, Vec<Arc<Node>>)> = BTreeMap::new();
    let mut done: BTreeSet<String> = BTreeSet::new();
    let layers = i.upper.iter().map(|u| (u, true)).chain(i.lowers.iter().map(|l| (l, false)));
    for (layer, up) in layers {
        vfs::ensure_dir(layer);
        for (name, n) in vfs::entries(layer) {
            if done.contains(&name) { continue; }
            if n.is_dir() {
                let e = dirs.entry(name.clone()).or_default();
                if up { e.0 = Some(n.clone()); } else { e.1.push(n.clone()); }
                if is_opaque(&n) { done.insert(name); }
                continue;
            }
            // a file ends the search; below a directory it is not seen
            if !dirs.contains_key(&name) && !is_whiteout(&n) {
                if !up { n.lower.store(true, Ordering::Relaxed); }
                out.insert(name.clone(), n);
            }
            done.insert(name);
        }
    }
    let made: Vec<(String, Arc<Node>)> = dirs.into_iter().filter_map(|(name, (upper, lowers))| {
        show(Info { upper, lowers, parent: Weak::new(), name: name.clone(), ro: i.ro, by: i.by.clone() }).ok().map(|n| (name, n))
    }).collect();
    out.extend(made);
    let mut g = d.inner.lock();
    if g.loaded { return; }
    if let Kind::Dir(m) = &mut g.kind { *m = out; }
    g.loaded = true;
}

/// Children know their parent once somebody has it as an Arc: here.
fn adopt(dir: &Arc<Node>) {
    let kids: Vec<u64> = match &dir.inner.lock().kind { Kind::Dir(m) => m.values().filter(|n| !Arc::ptr_eq(n, dir) && is_overlay(n)).map(|n| n.ino).collect(), _ => return };
    let mut g = DIRS.lock();
    for k in kids { if let Some(i) = g.get_mut(&k) { if i.parent.strong_count() == 0 { i.parent = Arc::downgrade(dir); } } }
}
/// Load, for the directory a path goes through (vfs::ensure_dir has no Arc).
pub fn enter(dir: &Arc<Node>) { if any() && is_overlay(dir) { vfs::ensure_dir(dir); adopt(dir); } }

/// The directory of the upper tree for `d`, made if it is only below.
fn upper_of(d: &Arc<Node>) -> Result<Arc<Node>, i64> {
    let mut missing: Vec<Arc<Node>> = Vec::new();
    let mut at = d.clone();
    let mut up = loop {
        let i = info(&at)?;
        if i.ro { return Err(EROFS); }
        if let Some(u) = i.upper { mapped(&i.by, &u)?; break u; }
        missing.push(at.clone());
        at = i.parent.upgrade().ok_or(EIO)?;
    };
    while let Some(m) = missing.pop() {
        let Info { name, by, .. } = info(&m)?;
        mapped(&by, &m)?;
        let n = vfs::create_in(&up, &name, Kind::Dir(BTreeMap::new()), 0o755, 0, 0)?;
        dress(&m, &n);
        if let Some(i) = DIRS.lock().get_mut(&m.ino) { i.upper = Some(n.clone()); }
        up = n;
    }
    Ok(up)
}

fn entry(d: &Arc<Node>, name: &str) -> Option<Arc<Node>> {
    vfs::ensure_dir(d);
    match &d.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None }
}
/// Does a lower directory have the name?
fn below(i: &Info, name: &str) -> bool {
    for l in &i.lowers { if let Some(n) = entry(l, name) { return !is_whiteout(&n); } }
    false
}
fn whiteout(up: &Arc<Node>, name: &str) -> Result<(), i64> {
    let n = vfs::create_in(up, name, Kind::File(Vec::new()), 0, 0, 0)?;
    set(&n, WHITEOUT, b"y");
    Ok(())
}
/// mknod of the character device 0, 0: how programs that unpack the layers of
/// a container say that a name is deleted.
pub fn mark(n: &Node) { set(n, WHITEOUT, b"y"); }
/// Make room for `name` in the upper directory; true if a whiteout was there.
fn uncover(up: &Arc<Node>, name: &str) -> Result<bool, i64> {
    match entry(up, name) { Some(n) if is_whiteout(&n) => vfs::unlink_in(up, name, false).map(|_| true), _ => Ok(false) }
}
fn put(d: &Arc<Node>, name: &str, n: Option<Arc<Node>>) {
    let old = {
        let mut g = d.inner.lock();
        let old = match &mut g.kind { Kind::Dir(m) => match n { Some(n) => m.insert(name.to_string(), n), None => m.remove(name) }, _ => None };
        g.t.m = vfs::stamp();
        g.mark_meta();
        old
    };
    drop(old);
}

fn named(dir: &Arc<Node>, name: &str, node: &Arc<Node>) -> bool { entry(dir, name).is_some_and(|n| Arc::ptr_eq(&n, node)) }
/// A file of an overlay is to be changed whose place is not known, as its name
/// is deleted or another's by now, or as it is mounted by itself: not if it is a
/// lower one.
pub fn nameless(node: &Arc<Node>) -> Result<Arc<Node>, i64> { if node.lower.load(Ordering::Relaxed) { Err(ESTALE) } else { Ok(node.clone()) } }

/// `node`, entry `name` of `dir`, is about to be changed: the node to change.
/// `empty`: its data is not needed, it is truncated next.
pub fn copy_up(dir: &Arc<Node>, name: &str, node: &Arc<Node>, empty: bool) -> Result<Arc<Node>, i64> {
    if !is_overlay(dir) { return Ok(node.clone()); }
    if info(dir)?.ro { return Err(EROFS); }
    if is_overlay(node) { adopt(dir); upper_of(node)?; return Ok(node.clone()); }
    // (deleted meanwhile, or another file by now: no longer of the overlay)
    if !named(dir, name, node) { return nameless(node); }
    let up = upper_of(dir)?;
    if entry(&up, name).is_some_and(|n| Arc::ptr_eq(&n, node)) { return Ok(node.clone()); }
    mapped(&info(dir)?.by, node)?;
    if !empty { vfs::ensure(node); }
    let kind = {
        let g = node.inner.lock();
        let copy = |d: &[u8]| { let mut v = Vec::new(); if v.try_reserve_exact(d.len()).is_err() { return Err(-28); } v.extend_from_slice(d); Ok(v) };
        match &g.kind {
            Kind::File(_) if empty => Kind::File(Vec::new()),
            Kind::File(_) if !g.loaded => return Err(EIO),
            Kind::File(d) => Kind::File(copy(d)?),
            Kind::Shm(o) => Kind::File(if empty { Vec::new() } else { o.to_vec() }),
            Kind::Symlink(t) => Kind::Symlink(t.clone()),
            Kind::Dev(d) => Kind::Dev(*d),
            Kind::Fifo(p) => Kind::Fifo(p.clone()),
            Kind::Socket(s) => Kind::Socket(*s),
            _ => return Err(-1),
        }
    };
    let n = vfs::create_in(&up, name, kind, 0, 0, 0)?;
    dress(node, &n);
    put(dir, name, Some(n.clone()));
    Ok(n)
}

/// Metadata of a directory shown has changed.
pub fn changed(d: &Node) {
    if !any() || !is_overlay(d) { return; }
    if let Ok(Info { upper: Some(u), .. }) = info(d) { dress(d, &u); }
}

pub fn create(dir: &Arc<Node>, name: &str, kind: Kind, mode: u32, uid: u32, gid: u32) -> Result<Arc<Node>, i64> {
    if entry(dir, name).is_some() { return Err(-17); }
    adopt(dir);
    let up = upper_of(dir)?;
    let hid = uncover(&up, name)?;
    let is_dir = matches!(kind, Kind::Dir(_));
    let n = match vfs::create_in(&up, name, kind, mode, uid, gid) { Ok(n) => n, Err(e) => { if hid { let _ = whiteout(&up, name); } return Err(e); } };
    let shown = if is_dir {
        if hid { set(&n, OPAQUE, b"y"); }
        show(Info { upper: Some(n), lowers: Vec::new(), parent: Arc::downgrade(dir), name: name.to_string(), ro: false, by: info(dir)?.by })?
    } else { n };
    put(dir, name, Some(shown.clone()));
    Ok(shown)
}

pub fn link(dir: &Arc<Node>, name: &str, node: Arc<Node>) -> Result<(), i64> {
    if entry(dir, name).is_some() { return Err(-17); }
    adopt(dir);
    let up = upper_of(dir)?;
    uncover(&up, name)?;
    vfs::link_in(&up, name, node.clone())?;
    put(dir, name, Some(node));
    Ok(())
}

pub fn unlink(dir: &Arc<Node>, name: &str, want_dir: bool) -> Result<(), i64> {
    let node = entry(dir, name).ok_or(-2i64)?;
    match (node.is_dir(), want_dir) { (true, false) => return Err(-21), (false, true) => return Err(-20), _ => {} }
    if want_dir {
        vfs::ensure_dir(&node);
        if matches!(&node.inner.lock().kind, Kind::Dir(m) if !m.is_empty()) { return Err(-39); }
    }
    adopt(dir);
    let up = upper_of(dir)?;
    let hide = below(&info(dir)?, name);
    if let Some(u) = entry(&up, name) {
        // (an empty directory shown can have whiteouts in it)
        if want_dir { vfs::ensure_dir(&u); for (k, _) in vfs::entries(&u) { vfs::unlink_in(&u, &k, false)?; } }
        vfs::unlink_in(&up, name, want_dir)?;
    }
    if hide { whiteout(&up, name)?; }
    put(dir, name, None);
    if want_dir { node.inner.lock().nlink = 0; }
    Ok(())
}

pub fn rename(fdir: &Arc<Node>, fname: &str, tdir: &Arc<Node>, tname: &str) -> Result<(), i64> {
    if !is_overlay(fdir) || !is_overlay(tdir) { return Err(EXDEV); }
    let mut node = entry(fdir, fname).ok_or(-2i64)?;
    let is_dir = is_overlay(&node);
    // a directory with parts below would have to be copied whole: mv does that
    if is_dir && !info(&node)?.lowers.is_empty() { return Err(EXDEV); }
    if is_dir && !Arc::ptr_eq(fdir, tdir) && super::mount::find_below(&node, tdir).is_some() { return Err(-22); }
    if let Some(old) = entry(tdir, tname) {
        if Arc::ptr_eq(&old, &node) { return Ok(()); }
        match (is_dir, old.is_dir()) { (false, true) => return Err(-21), (true, false) => return Err(-20), _ => {} }
        // (nothing is lost if the copy fails)
        node = copy_up(fdir, fname, &node, false)?;
        unlink(tdir, tname, is_dir)?;
    } else { node = copy_up(fdir, fname, &node, false)?; }
    adopt(tdir);
    let (fup, tup) = (upper_of(fdir)?, upper_of(tdir)?);
    let hid = uncover(&tup, tname)?;
    vfs::rename_in(&fup, fname, &tup, tname)?;
    if below(&info(fdir)?, fname) { whiteout(&fup, fname)?; }
    if is_dir {
        let mut g = DIRS.lock();
        if let Some(i) = g.get_mut(&node.ino) {
            (i.parent, i.name) = (Arc::downgrade(tdir), tname.to_string());
            let up = i.upper.clone();
            drop(g);
            if let (true, Some(u)) = (hid, up) { set(&u, OPAQUE, b"y"); }
        }
    }
    put(fdir, fname, None);
    put(tdir, tname, Some(node));
    Ok(())
}
