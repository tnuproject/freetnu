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
//! Kept for tasks that see the mounts of the machine; what a task with others
//! asks is walked.
use super::path::{ordinary, On, Text};
use super::{hold, Quick};
use crate::arch::smp;
use crate::fs::held::HeldGuard;
use crate::fs::mount::Mnt;
use crate::fs::vfs::{self, Inner, Kind, Node};
use crate::mm::shm::ShmObj;
use crate::syscall::fs::Stat;
use alloc::boxed::Box;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::cell::UnsafeCell;

const WAYS: usize = 512;
/// Steps of a way that is kept, at most.
const STEPS: usize = 14;
/// Anybody may go there; only who may go everywhere; else the user.
const ALL: u64 = 1 << 40;
const ROOT: u64 = 1 << 41;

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
    from: *const Node,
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
pub struct Ways { of: Vec<Option<Box<Way>>>, /** what was asked for once */ once: Vec<u32>, stale: u32 }
struct Own(UnsafeCell<Option<Box<Ways>>>);
unsafe impl Sync for Own {}
static WAYS_OF: [Own; smp::MAX_CPUS] = [const { Own(UnsafeCell::new(None)) }; smp::MAX_CPUS];

fn mine() -> &'static mut Ways {
    let w = unsafe { &mut *WAYS_OF[smp::id()].0.get() };
    w.get_or_insert_with(|| { let mut of = Vec::with_capacity(WAYS); of.resize_with(WAYS, || None); Box::new(Ways { of, once: alloc::vec![0; WAYS], stale: 0 }) })
}

pub fn hash(path: &[u8], from: *const Node, follow: bool) -> u64 {
    const K: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut h = (from as u64 >> 4 ^ follow as u64).wrapping_mul(K);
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
    There(&'static Node, HeldGuard<'static, Inner>, On, *const Weak<Node>),
}

/// Is `path` (the first `len` bytes of the text) a known way? If it has links
/// on it, the text becomes the one without. (`len` is that of what stands
/// there then.)
pub fn known(q: &Quick, t: &mut Text, len: &mut usize, from: *const Node, follow: bool, root: &'static Mnt) -> Option<Known> {
    let h = hash(&t.b[..*len], from, follow);
    let w = mine().of[place(h)].as_deref()?;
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
    let dir = w.steps.iter().rev().find(|s| !core::ptr::eq(s.0.as_ptr(), n)).map_or(core::ptr::null(), |s| &s.0 as *const Weak<Node>);
    Some(Known::There(n, g, on, dir))
}

/// What is known of what is at the end of a known way.
pub fn facts(q: &Quick, h: u64, path: &[u8], from: *const Node, follow: bool) -> Option<&'static Stat> {
    let w = mine().of[place(h)].as_deref()?;
    let (f, to) = (w.facts.as_ref()?, w.to.as_ref()?);
    if w.hash != h || w.from != from || w.follow != follow || *w.path != *path { return None; }
    if w.who != ALL && !q.dac && w.who != q.fs.0 as u64 { return None; }
    (unsafe { &*to.0.as_ptr() }.inner.turn() == f.at && f.of.as_ref().is_none_or(|o| unsafe { &*o.0.as_ptr() }.turn() == o.1) && w.stands()).then_some(&f.st)
}
pub fn learn(h: u64, n: *const Node, f: Facts) {
    if let Some(w) = mine().of[place(h)].as_deref_mut() { if w.hash == h && w.to.as_ref().is_some_and(|t| t.0.as_ptr() == n) { w.facts = Some(f); } }
}

/// Is it worth keeping: was it asked for before?
pub fn again(path: &[u8], from: *const Node, follow: bool) -> bool {
    let h = hash(path, from, follow);
    let m = mine();
    // (one that has changed: it may do so all the time)
    if m.of[place(h)].as_ref().is_some_and(|w| w.hash == h) { m.stale += 1; return m.stale % 8 == 0; }
    let s = &mut m.once[(h >> 20) as usize % WAYS];
    core::mem::replace(s, h as u32) == h as u32
}

/// This is where it led. Nothing is locked now.
pub fn keep(path: &[u8], from: *const Node, follow: bool, trail: Trail, to: Option<(Weak<Node>, Option<Weak<Mnt>>)>, real: Option<&[u8]>) {
    if !trail.good || trail.steps.is_empty() { return; }
    let h = hash(path, from, follow);
    let w = Way { hash: h, path: path.into(), from, follow, who: trail.who, mounts: trail.mounts, steps: trail.steps, to, real: real.map(|r| r.into()), facts: None };
    let _old = mine().of[place(h)].replace(Box::new(w));
}
