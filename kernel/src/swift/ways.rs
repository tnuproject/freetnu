//! Paths this processor has walked before. A path that is asked for again and
//! again leads over the same few directories, and to lock each of them on every
//! processor for every call is most of what a call costs.
//!
//! What is kept is the way: every directory that was searched and every link
//! that was followed, each with the count of its changes (fs/held.rs). If the
//! counts are the same, the way is: no lock is taken but that of the place it
//! leads to. That one is taken first and the counts are read after it: a node
//! that is still in its directory then stays until it is let go (`path::left`).
//! The nodes are not held, only their memory is.
//!
//! A task with mounts or a root of its own (`View`) has ways of its own.
use super::path::{ordinary, On, Text};
use super::{hold, Quick};
use crate::arch::smp;
use crate::fs::held::HeldGuard;
use crate::fs::mount::{Mnt, Pos};
use crate::fs::vfs::{self, Inner, Kind, Node};
use crate::mm::shm::ShmObj;
use crate::syscall::fs::Stat;
use alloc::boxed::Box;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use crate::fs::file::Place;
use core::sync::atomic::{fence, AtomicBool, Ordering::{Relaxed, SeqCst}};
use spin::{Mutex, MutexGuard};

const WAYS: usize = 512;
/// Steps of a way that is kept, at most.
const STEPS: usize = 14;
/// Anybody may go there; only who may go everywhere; else the user.
const ALL: u64 = 1 << 40;
const ROOT: u64 = 1 << 41;

/// Where a way begins: the node, the mount it was reached through (0: that of
/// the root), and who sees it so (0: who sees the mounts of the machine).
#[derive(Clone, Copy, PartialEq)]
pub struct From { pub node: *const Node, pub mnt: u64, pub view: u64 }
impl From {
    pub const NONE: From = From { node: core::ptr::null(), mnt: 0, view: 0 };
    pub fn is_none(&self) -> bool { self.node.is_null() }
}

/// A way being walked, for `keep`.
pub struct Trail { steps: Vec<(Weak<Node>, u64)>, who: u64, pub good: bool, mounts: u64 }
impl Trail {
    pub fn new() -> Trail { Trail { steps: Vec::with_capacity(8), who: ALL, good: true, mounts: vfs::mount_event() } }
    /// Over this one, which is locked. `searched`: a directory, not a link.
    pub fn over(&mut self, n: &Node, g: &Inner, searched: bool) {
        if self.steps.len() == STEPS { self.good = false; }
        if !self.good { return; }
        if searched && g.mode & 0o111 != 0o111 {
            let to = if g.mode & 0o100 != 0 { g.uid as u64 } else { ROOT };
            if self.who == ALL || self.who == to { self.who = to; } else { self.who = ROOT; }
        }
        self.steps.push((g.me_weak(), n.inner.turn()));
    }
    /// The way so far, as one that leads here.
    pub fn part(&self) -> Trail { Trail { steps: self.steps.clone(), who: self.who, good: self.good, mounts: self.mounts } }
}

struct Way {
    hash: u64,
    path: Box<[u8]>,
    /// where it begins, and whether a link at its end is followed
    from: From,
    follow: bool,
    who: u64,
    mounts: u64,
    steps: Vec<(Weak<Node>, u64)>,
    /// where it leads, and on which mount (None: that of the root); None: there
    /// is no such thing
    to: Option<(Weak<Node>, Option<Weak<Mnt>>)>,
    /// the same without links, if there are any on it
    real: Option<Box<[u8]>>,
    /// what stat(2) says of it
    facts: Option<Facts>,
}
impl Way {
    fn stands(&self) -> bool { self.steps.iter().all(|s| unsafe { &*s.0.as_ptr() }.inner.turn() == s.1) && self.mounts == vfs::mount_event() }
}

/// What stat(2) says, as long as nobody has changed the node or its contents.
pub struct Facts { at: u64, of: Option<(Weak<ShmObj>, u64)>, st: Stat }
impl Facts {
    pub fn begin(g: &Inner) -> Option<(Weak<ShmObj>, u64)> { match &g.kind { Kind::Shm(o) => Some((Arc::downgrade(o), o.turn())), _ => None } }
}
pub trait Ending { fn end(self, n: &Node, st: Stat) -> Facts; }
/// (with the node still locked)
impl Ending for Option<(Weak<ShmObj>, u64)> { fn end(self, n: &Node, st: Stat) -> Facts { Facts { at: n.inner.turn(), of: self, st } } }

/// What a processor knows. Used by itself only, with interrupts off.
pub struct Ways { of: Vec<Option<Box<Way>>>, /** what was asked for once */ once: Vec<u32>, stale: u32, /** see `Opening` */ opens: Vec<Option<Opening>> }
/// (locked: others may ask for something to be forgotten)
#[repr(align(128))]
struct Own(Mutex<Option<Box<Ways>>>);
// (the pointers in it are only compared)
unsafe impl Send for Ways {}
static WAYS_OF: [Own; smp::MAX_CPUS] = [const { Own(Mutex::new(None)) }; smp::MAX_CPUS];
/// A processor keeps places files were opened at; one that could not be asked
/// has to forget them itself.
static OPENS: AtomicBool = AtomicBool::new(false);
static FORGET: [AtomicBool; smp::MAX_CPUS] = [const { AtomicBool::new(false) }; smp::MAX_CPUS];

/// What a file that is opened again and again would need each time. It holds
/// the directory and the mount: `forget` when one of those is to go.
struct Opening { hash: u64, to: Weak<Node>, at: u64, dir: bool, spot: Arc<Place>, /** the way there, in a view */ pos: Option<Arc<Pos>> }

type Mine = MutexGuard<'static, Option<Box<Ways>>>;
fn mine() -> Option<Mine> {
    let me = smp::id();
    let mut w = WAYS_OF[me].0.try_lock()?;
    let m = w.get_or_insert_with(|| {
        let (mut of, mut opens) = (Vec::with_capacity(WAYS), Vec::with_capacity(WAYS));
        of.resize_with(WAYS, || None); opens.resize_with(WAYS, || None);
        Box::new(Ways { of, once: alloc::vec![0; WAYS], stale: 0, opens })
    });
    Some(w)
}
fn at(w: &Mine) -> &Ways { w.as_deref().unwrap() }

/// A directory or a mount goes: nobody keeps it because a file was opened there.
pub fn forget() {
    if !OPENS.swap(false, SeqCst) { return; }
    let mut old = Vec::new();
    for i in 0..smp::count() {
        match WAYS_OF[i].0.try_lock() {
            Some(mut w) => if let Some(m) = w.as_deref_mut() { old.extend(m.opens.iter_mut().filter_map(|o| o.take())); },
            None => { FORGET[i].store(true, SeqCst); OPENS.store(true, SeqCst); }
        }
    }
}

pub fn hash(path: &[u8], from: From, follow: bool) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = (from.node as u64 >> 4 ^ follow as u64 ^ from.mnt << 44 ^ from.view << 52).wrapping_mul(K);
    let mut c = path.chunks_exact(8);
    for w in &mut c { h = (h.rotate_left(23) ^ u64::from_le_bytes(w.try_into().unwrap())).wrapping_mul(K); }
    let mut last = [0u8; 8];
    last[..c.remainder().len()].copy_from_slice(c.remainder());
    h = (h.rotate_left(23) ^ u64::from_le_bytes(last) ^ (path.len() as u64) << 56).wrapping_mul(K);
    h ^ h >> 29
}
fn place(h: u64) -> usize { (h >> 32) as usize % WAYS }

/// Where a known way leads.
pub enum Known {
    /// there is no such file
    Nothing,
    /// here, and the directory it is in
    There(&'static Node, HeldGuard<'static, Inner>, On, Option<Arc<Node>>),
}

/// Is `path` (the first `len` bytes of the text) a known way? If it has links
/// on it, the text becomes the one without. (`len` is that of what stands
/// there then.)
pub fn known(q: &Quick, t: &mut Text, len: &mut usize, from: From, follow: bool, root: &'static Mnt, dir: bool) -> Option<Known> {
    let h = hash(&t.b[..*len], from, follow);
    let m = mine()?;
    let w = at(&m).of[place(h)].as_deref()?;
    if w.hash != h || w.from != from || w.follow != follow || *w.path != t.b[..*len] { return None; }
    if w.who != ALL && !q.dac && w.who != q.fs.0 as u64 || !w.stands() { return None; }
    let Some((to, mnt)) = &w.to else { return Some(Known::Nothing) };
    let on = match mnt { None => On::Root(root), Some(m) => On::Own(m.upgrade()?) };
    let n: &'static Node = unsafe { &*to.as_ptr() };
    let g = hold(&n.inner)?;
    // (on x86 the lock was one)
    #[cfg(not(target_arch = "x86_64"))]
    core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
    // (`grab` may have answered others, but nobody else was here)
    if !w.stands() || !ordinary(&g) { drop(g); return None; }
    if let Some(r) = &w.real { if !t.put(0, *len, r) { drop(g); return None; } *len = r.len(); t.whole = r.first() == Some(&b'/'); }
    let of = if dir { w.steps.iter().rev().find(|s| !core::ptr::eq(s.0.as_ptr(), n)).and_then(|s| s.0.upgrade()) } else { None };
    Some(Known::There(n, g, on, of))
}

/// What is known of what is at the end of a known way.
pub fn facts(q: &Quick, h: u64, path: &[u8], from: From, follow: bool) -> Option<Stat> {
    let m = mine()?;
    let w = at(&m).of[place(h)].as_deref()?;
    let (f, to) = (w.facts.as_ref()?, w.to.as_ref()?);
    if w.hash != h || w.from != from || w.follow != follow || *w.path != *path { return None; }
    if w.who != ALL && !q.dac && w.who != q.fs.0 as u64 { return None; }
    (unsafe { &*to.0.as_ptr() }.inner.turn() == f.at && f.of.as_ref().is_none_or(|o| unsafe { &*o.0.as_ptr() }.turn() == o.1) && w.stands()).then_some(f.st)
}
pub fn learn(h: u64, n: *const Node, f: Facts) {
    let Some(mut m) = mine() else { return };
    if let Some(w) = m.as_deref_mut().unwrap().of[place(h)].as_deref_mut() { if w.hash == h && w.to.as_ref().is_some_and(|t| t.0.as_ptr() == n) { w.facts = Some(f); } }
}

/// The file at the end of a known way, to be read by anybody: the node, the
/// place, is it a directory.
pub fn opening(q: &Quick, h: u64, path: &[u8], from: From, follow: bool) -> Option<(Arc<Node>, Arc<Place>, Option<Arc<Pos>>, bool)> {
    if FORGET[smp::id()].load(Relaxed) { forget_mine(); return None; }
    let m = mine()?;
    let r = {
        let g = at(&m);
        let o = g.opens[place(h)].as_ref().filter(|o| o.hash == h)?;
        let w = g.of[place(h)].as_deref()?;
        if w.hash != h || w.from != from || w.follow != follow || *w.path != *path || !w.to.as_ref().is_some_and(|t| Weak::ptr_eq(&t.0, &o.to)) { return None; }
        if w.who != ALL && !q.dac && w.who != q.fs.0 as u64 { return None; }
        let n = o.to.upgrade()?;
        // (it is ours, and then: is it still in its directory? Who takes it out
        // looks the other way round, diskroot::gone)
        fence(SeqCst);
        let ok = n.inner.turn() == o.at && w.stands();
        (n, ok.then(|| (o.spot.clone(), o.pos.clone())), o.dir)
    };
    // (what may end here ends with nothing locked)
    drop(m);
    let (spot, pos) = r.1?;
    Some((r.0, spot, pos, r.2))
}
pub fn learn_open(h: u64, n: &Arc<Node>, turn: u64, dir: bool, spot: &Arc<Place>, pos: &Option<Arc<Pos>>) {
    let Some(mut m) = mine() else { return };
    let g = m.as_deref_mut().unwrap();
    if !g.of[place(h)].as_ref().is_some_and(|w| w.hash == h) { return; }
    let old = g.opens[place(h)].replace(Opening { hash: h, to: Arc::downgrade(n), at: turn, dir, spot: spot.clone(), pos: pos.clone() });
    drop(m);
    OPENS.store(true, SeqCst);
    drop(old);
}
/// (somebody wanted it while this was in use)
#[cold]
fn forget_mine() {
    let me = smp::id();
    let Some(mut m) = WAYS_OF[me].0.try_lock() else { return };
    FORGET[me].store(false, SeqCst);
    let old: Vec<Opening> = m.as_deref_mut().map_or(Vec::new(), |m| m.opens.iter_mut().filter_map(|o| o.take()).collect());
    drop(m); drop(old);
}

/// Is it worth keeping: was it asked for before?
pub fn again(path: &[u8], from: From, follow: bool) -> bool {
    let h = hash(path, from, follow);
    let Some(mut m) = mine() else { return false };
    let m = m.as_deref_mut().unwrap();
    // (one that has changed: it may do so all the time)
    if m.of[place(h)].as_ref().is_some_and(|w| w.hash == h) { m.stale += 1; return m.stale % 8 == 0; }
    let s = &mut m.once[(h >> 20) as usize % WAYS];
    core::mem::replace(s, h as u32) == h as u32
}

/// This is where it led. Nothing is locked now.
pub fn keep(path: &[u8], from: From, follow: bool, trail: Trail, to: Option<(Weak<Node>, Option<Weak<Mnt>>)>, real: Option<&[u8]>) {
    if !trail.good || trail.steps.is_empty() { return; }
    let h = hash(path, from, follow);
    let w = Way { hash: h, path: path.into(), from, follow, who: trail.who, mounts: trail.mounts, steps: trail.steps, to, real: real.map(|r| r.into()), facts: None };
    let Some(mut m) = mine() else { return };
    // (weak ones only: nothing ends here)
    let _old = m.as_deref_mut().unwrap().of[place(h)].replace(Box::new(w));
}
