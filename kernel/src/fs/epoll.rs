//! epoll: level- and edge-triggered interest lists.
//!
//! An item does not keep its file open: closing the last descriptor of a file
//! removes it from every epoll set, as on Linux. Items are keyed by descriptor
//! and open file, so a descriptor number can be reused straight away.
//!
//! EPOLLET needs to know whether something *happened* since the last report,
//! not whether the file is ready. Every file has an "edge" value per direction
//! that changes when data arrives, when the caller drained it (or ran out of
//! space writing) and when its state changes; an edge-triggered item is
//! reported when a new readiness bit appears or that value moved.
use super::file::{self, FileKind, FileRef, OpenFile, POLLERR, POLLHUP, POLLOUT};
use super::vfs::{Device, Kind};
use alloc::collections::BTreeMap;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use spin::Mutex;

pub const EPOLLONESHOT: u32 = 1 << 30;
pub const EPOLLET: u32 = 1 << 31;
const EPOLLEXCLUSIVE: u32 = 1 << 28;
/// Readiness bits of `events`; the rest are flags. None left: disarmed.
const EV_BITS: u32 = 0x3fff;
/// How deep epoll sets may be nested (Linux: EP_MAX_NESTS).
const MAX_NEST: u32 = 4;

type Key = (i32, usize);

struct Item {
    file: Weak<Mutex<OpenFile>>,
    events: u32,
    data: u64,
    /// EPOLLET: bits already reported, and the edges at that time.
    seen: u16,
    edge: (u64, u64),
    /// EPOLLEXCLUSIVE with it: the edges when it came here. Of what comes later
    /// one set is told, not all.
    born: (u64, u64),
}

/// `above`: how many sets it is nested in, at the most there ever were.
pub struct Epoll { items: BTreeMap<Key, Item>, last: Key, above: u32 }
pub type EpollRef = Arc<Mutex<Epoll>>;

/// Is there such a file in the epoll set `f`?
pub fn holds(f: &FileRef, is: impl Fn(&FileRef) -> bool) -> bool {
    let e = match &f.lock().kind { FileKind::Epoll(e) => e.clone(), _ => return false };
    let v: Vec<FileRef> = e.lock().items.values().filter_map(|i| i.file.upgrade()).collect();
    v.iter().any(is)
}

/// Order-dependent mix of a few counters into one value.
pub fn fold(v: &[u64]) -> u64 {
    v.iter().fold(0xcbf2_9ce4_8422_2325, |h, x| (h ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29))
}

impl Item {
    fn exclusive(&self) -> bool { self.events & (EPOLLET | EPOLLEXCLUSIVE) == EPOLLET | EPOLLEXCLUSIVE }
    /// Readiness bits to report now (0 = nothing), without consuming them.
    fn check(&mut self, f: &FileRef) -> (u16, (u64, u64)) {
        let want = (self.events & EV_BITS) as u16;
        if want == 0 { return (0, (0, 0)); }
        let r = file::poll(f) & want;
        if self.events & EPOLLET == 0 { return (r, (0, 0)); }
        self.seen &= r; // a bit that went away counts as new when it comes back
        if r == 0 { return (0, (0, 0)); }
        let e = file::edge(f);
        let (i, o) = (r & !POLLOUT, r & POLLOUT);
        if self.exclusive() && e != self.born && f.lock().claimed == e { return (0, e); }
        let new = r & !self.seen != 0 || (i != 0 && e.0 != self.edge.0) || (o != 0 && e.1 != self.edge.1);
        (if new { r } else { 0 }, e)
    }
}

impl Epoll {
    pub fn new() -> EpollRef { Arc::new(Mutex::new(Epoll { items: BTreeMap::new(), last: (-1, 0), above: 0 })) }

    fn purge(&mut self) { self.items.retain(|_, i| i.file.strong_count() > 0); }

    /// Is there anything epoll_wait would return?
    pub fn ready(&mut self) -> bool {
        self.items.values_mut().any(|i| match i.file.upgrade() { Some(f) => i.check(&f).0 != 0, None => false })
    }

    /// For /proc/PID/stack: descriptor, events asked, ready now, edge state.
    pub fn show(&mut self, out: &mut alloc::string::String) {
        use core::fmt::Write;
        for (k, i) in self.items.iter_mut() {
            let Some(f) = i.file.upgrade() else { continue };
            let (r, e) = (file::poll(&f), file::edge(&f));
            let _ = writeln!(out, "    fd {} {} events={:x} ready={:x} seen={:x} edge={}", k.0, file::describe(&f), i.events, r, i.seen,
                if i.events & EPOLLET == 0 { "-" } else if e == i.edge { "same" } else { "moved" });
        }
    }

    /// Edge value of the whole set, for a set watched by another one.
    pub fn edge(&mut self) -> u64 {
        let mut h = 0u64;
        for (k, i) in self.items.iter_mut() {
            let Some(f) = i.file.upgrade() else { continue };
            if i.check(&f).0 != 0 { let e = file::edge(&f); h = fold(&[h, k.0 as u64, e.0, e.1]); }
        }
        h
    }

    /// Take up to `max` events as (events, data). The scan starts after the
    /// last one reported, so a busy descriptor cannot starve the others.
    pub fn take(&mut self, max: usize) -> Vec<(u32, u64)> {
        self.purge();
        let last = self.last;
        let keys: Vec<Key> = self.items.keys().filter(|k| **k > last).chain(self.items.keys().filter(|k| **k <= last)).copied().collect();
        let mut out = Vec::new();
        for k in keys {
            if out.len() >= max { break; }
            let Some(i) = self.items.get_mut(&k) else { continue };
            let Some(f) = i.file.upgrade() else { continue };
            let (r, e) = i.check(&f);
            if r == 0 { continue; }
            if i.exclusive() {
                let mut g = f.lock();
                if g.claimed == e && e != i.born { continue; }
                g.claimed = e;
            }
            i.seen = r;
            i.edge = e;
            if i.events & EPOLLONESHOT != 0 { i.events &= !EV_BITS; }
            file::poll_ack(&f, r);
            out.push((r as u32, i.data));
            self.last = k;
        }
        out
    }
}

/// Does the epoll set in `f` contain `target`, directly or not? Too deep a
/// nesting counts as a loop.
fn reaches(f: &FileRef, target: &EpollRef, depth: u32) -> bool {
    let e = match &f.lock().kind { FileKind::Epoll(e) => e.clone(), _ => return false };
    if Arc::ptr_eq(&e, target) || depth >= MAX_NEST { return true; }
    let inner: Vec<FileRef> = e.lock().items.values().filter_map(|i| i.file.upgrade()).collect();
    inner.iter().any(|i| reaches(i, target, depth + 1))
}

/// Levels of epoll sets from `f` down, 0 if it is none.
fn height(f: &FileRef) -> u32 {
    if !matches!(f.lock().kind, FileKind::Epoll(_)) { return 0; }
    1 + nested(f).iter().map(height).max().unwrap_or(0)
}

/// The epoll sets directly in the one in `f`.
fn nested(f: &FileRef) -> Vec<FileRef> {
    let e = match &f.lock().kind { FileKind::Epoll(e) => e.clone(), _ => return Vec::new() };
    let all: Vec<FileRef> = e.lock().items.values().filter_map(|i| i.file.upgrade()).collect();
    all.into_iter().filter(|i| matches!(i.lock().kind, FileKind::Epoll(_))).collect()
}

/// The set in `f` is below `n` others now.
fn sink(f: &FileRef, n: u32) {
    match &f.lock().kind { FileKind::Epoll(e) => { let mut g = e.lock(); g.above = g.above.max(n); } _ => return }
    for i in nested(f) { sink(&i, n + 1); }
}

/// Regular files and directories are always ready; Linux refuses them and
/// event loops rely on that to fall back to plain reads.
fn pollable(f: &FileRef) -> bool {
    let g = f.lock();
    match &g.kind {
        FileKind::Dev(d) => d.waits(),
        // (what has no text but the one of a task cannot get another one)
        FileKind::Snapshot(_) => g.mnt_event.is_some() || !g.path.starts_with("/proc/") || g.path.starts_with("/proc/sys/") || g.path.starts_with("/proc/pressure/") || matches!(&g.path[..], "/proc/swaps" | "/proc/kmsg" | "/proc/mdstat" | "/proc/bus/input/devices"),
        FileKind::Node(n) => !matches!(n.inner.lock().kind, Kind::File(_) | Kind::Shm(_) | Kind::Dir(_) | Kind::Dev(Device::Null | Device::Zero | Device::Full | Device::Blk(_))),
        _ => true,
    }
}

/// A task sleeps on the set: everything in it, and the set itself.
pub fn depends(ep: &EpollRef, g: &mut crate::proc::Gate) {
    g.on.push(crate::proc::stamp_of(Arc::as_ptr(ep) as *const u8 as u64));
    let all: Vec<FileRef> = ep.lock().items.values().filter_map(|i| i.file.upgrade()).collect();
    for f in &all { file::depends(f, g); }
}

/// epoll_ctl(2).
pub fn ctl(ep: &EpollRef, op: u32, fd: i32, f: &FileRef, events: u32, data: u64) -> i64 {
    if !pollable(f) { return -1; } // EPERM
    let is_self = matches!(&f.lock().kind, FileKind::Epoll(e) if Arc::ptr_eq(e, ep));
    if is_self { return -22; }
    if op == 1 {
        // sets above it count too: they can be made from the top down, and
        // every level is one more on the kernel stack in poll
        let above = ep.lock().above;
        if reaches(f, ep, 0) || above + height(f) > MAX_NEST { return -40; } // ELOOP
    }
    let key = (fd, Arc::as_ptr(f) as usize);
    let mut g = ep.lock();
    g.purge();
    if events & EPOLLEXCLUSIVE != 0 {
        if op != 1 || events & !(0x1d | EPOLLET | EPOLLEXCLUSIVE | 1 << 29) != 0 || matches!(f.lock().kind, FileKind::Epoll(_)) { return -22; }
    }
    let born = if events & EPOLLEXCLUSIVE != 0 { file::edge(f) } else { (0, 0) };
    if op == 3 && g.items.get(&key).is_some_and(|i| i.events & EPOLLEXCLUSIVE != 0) { return -22; }
    let item = Item { born, file: Arc::downgrade(f), events: events | (POLLERR | POLLHUP) as u32, data, seen: 0, edge: (0, 0) };
    match op {
        1 => {
            if g.items.contains_key(&key) { return -17; }
            g.items.insert(key, item);
            let n = g.above + 1;
            drop(g);
            sink(f, n);
            0
        }
        2 => if g.items.remove(&key).is_some() { 0 } else { -2 },
        3 => { if !g.items.contains_key(&key) { return -2; } g.items.insert(key, item); 0 }
        _ => -22,
    }
}
