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
//!
//! A set may hold thousands of files of which few have something to tell. The
//! ones found idle are put aside (`by`), under the counters that move before
//! they can have news; only the others (`hot`) are asked each time.
use super::file::{self, FileKind, FileRef, OpenFile, POLLERR, POLLHUP, POLLOUT};
use super::vfs::{Device, Kind};
use crate::proc::runq;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::ops::Bound;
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
    idle: Idle,
    /// It is put aside, not among the hot ones.
    calm: bool,
}

/// There was nothing to tell of the file, and there is not until one of these
/// counters moves (proc::stamp) or a time comes.
#[derive(Clone, Copy, Default)]
struct Idle { known: bool, n: u8, on: [u16; 2], stood: (u32, u64), until: u64 }
impl Idle {
    fn of(f: &FileRef) -> Idle {
        match file::still(f) { Some((on, n, until)) => Idle { known: true, n, on, stood: crate::proc::stand(&on[..n as usize]), until }, None => Idle::default() }
    }
    /// The counters, each once.
    fn counters(&self) -> impl Iterator<Item = u16> + use<> { let (on, n) = (self.on, if self.known { self.n as usize } else { 0 }); (0..n).filter(move |&j| !on[..j].contains(&on[j])).map(move |j| on[j]) }
    #[inline]
    fn still(&self) -> bool { self.known && self.stood == crate::proc::stand(&self.on[..self.n as usize]) && (self.until == 0 || crate::arch::pit::uptime_ns() < self.until) }
}

/// `above`: how many sets it is nested in, at the most there ever were.
/// `large`: with so many items some may be of files that are gone.
/// `at`: the news (proc::runq::news) up to here, and the events for all, are
/// known, and who had any is hot. None: every item has to be looked at.
/// `until`: at that time too. `vain`: looks without the kernel lock that found
/// a hot one idle, since the last with it.
pub struct Epoll { items: BTreeMap<Key, Item>, last: Key, above: u32, large: usize, hot: BTreeSet<Key>, by: BTreeMap<u16, Vec<Key>>, at: Option<(u64, u64)>, until: u64, vain: u32 }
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
    /// The program has been told.
    fn told(&mut self, r: u16, e: (u64, u64)) {
        (self.seen, self.edge) = (r, e);
        if self.events & EPOLLONESHOT != 0 { self.events &= !EV_BITS; }
    }
    fn exclusive(&self) -> bool { self.events & (EPOLLET | EPOLLEXCLUSIVE) == EPOLLET | EPOLLEXCLUSIVE }
    /// Readiness bits to report now (0 = nothing), without consuming them.
    fn check(&mut self, f: &FileRef) -> (u16, (u64, u64)) {
        let r = self.look(f);
        if r.0 != 0 { return r; }
        // nothing: so it stays until it is told. (What is announced after this
        // is not in `idle`, what came before is seen by the second look.)
        let idle = Idle::of(f);
        if !idle.known { return r; }
        let r = self.look(f);
        if r.0 == 0 { self.idle = idle; }
        r
    }
    fn look(&mut self, f: &FileRef) -> (u16, (u64, u64)) {
        if self.events & EV_BITS == 0 { return (0, (0, 0)); }
        let r = file::poll(f);
        self.judge(f, r, || file::edge(f))
    }
    fn judge(&mut self, f: &FileRef, r: u16, edge: impl FnOnce() -> (u64, u64)) -> (u16, (u64, u64)) {
        let r = r & (self.events & EV_BITS) as u16;
        if self.events & EPOLLET == 0 { return (r, (0, 0)); }
        self.seen &= r; // a bit that went away counts as new when it comes back
        if r == 0 { return (0, (0, 0)); }
        let e = edge();
        let (i, o) = (r & !POLLOUT, r & POLLOUT);
        if self.exclusive() && e != self.born && f.lock().claimed == e { return (0, e); }
        let new = r & !self.seen != 0 || (i != 0 && e.0 != self.edge.0) || (o != 0 && e.1 != self.edge.1);
        (if new { r } else { 0 }, e)
    }
}

type By = BTreeMap<u16, Vec<Key>>;
/// Item `k` is put aside / taken from there.
fn aside(by: &mut By, k: Key, i: &mut Item) {
    i.calm = true;
    for c in i.idle.counters() { by.entry(c).or_insert_with(|| { runq::watch(c, true); Vec::new() }).push(k); }
}
fn back(by: &mut By, k: Key, i: &mut Item) {
    if !core::mem::replace(&mut i.calm, false) { return; }
    for c in i.idle.counters() {
        let Some(v) = by.get_mut(&c) else { continue };
        v.retain(|x| *x != k);
        if v.is_empty() { by.remove(&c); runq::watch(c, false); }
    }
}
/// The key after `from` in a round that began after `start`.
fn after(hot: &BTreeSet<Key>, start: Key, from: &mut Key, round: &mut bool) -> Option<Key> {
    if !*round {
        if let Some(k) = hot.range((Bound::Excluded(*from), Bound::Unbounded)).next() { *from = *k; return Some(*k); }
        (*round, *from) = (true, (i32::MIN, 0));
    }
    let k = hot.range((Bound::Excluded(*from), Bound::Unbounded)).next().copied().filter(|k| *k <= start)?;
    *from = k;
    Some(k)
}
impl Drop for Epoll { fn drop(&mut self) { for c in self.by.keys() { runq::watch(*c, false); } } }

impl Epoll {
    pub fn new() -> EpollRef { Arc::new(Mutex::new(Epoll { items: BTreeMap::new(), last: (-1, 0), above: 0, large: 64, hot: BTreeSet::new(), by: BTreeMap::new(), at: None, until: 0, vain: 0 })) }

    fn purge(&mut self) {
        let gone: Vec<Key> = self.items.iter().filter(|(_, i)| i.file.strong_count() == 0).map(|(k, _)| *k).collect();
        for k in gone { self.forget(k); }
        self.large = 64.max(self.items.len() * 2);
    }
    fn forget(&mut self, k: Key) -> Option<Item> {
        let mut i = self.items.remove(&k)?;
        back(&mut self.by, k, &mut i);
        self.hot.remove(&k);
        Some(i)
    }

    /// Who has news is hot after this. False: that is not known.
    fn news(&mut self) -> bool {
        let Some((from, events)) = self.at else { return false };
        if events != crate::proc::events() || self.until != 0 && crate::arch::pit::uptime_ns() >= self.until { self.at = None; return false; }
        let to = runq::news();
        if to == from { return true; }
        let (items, hot, by) = (&mut self.items, &mut self.hot, &mut self.by);
        let all = runq::since(from, to, |c| {
            for k in by.get(&c).cloned().unwrap_or_default() {
                let Some(i) = items.get_mut(&k) else { continue };
                back(by, k, i);
                hot.insert(k);
            }
        });
        self.at = all.then_some((to, events));
        all
    }

    /// Ask who may have something to tell, beginning after `from`: `each` gets
    /// those that do, and says whether to go on. With the kernel lock.
    fn scan(&mut self, from: Key, mut each: impl FnMut(Key, &mut Item, &FileRef, u16, (u64, u64)) -> bool) {
        let (mut on, mut gone) = (true, false);
        self.vain = 0;
        if self.news() {
            let (mut k, mut round) = (from, false);
            while let Some(k) = after(&self.hot, from, &mut k, &mut round) {
                if !on { break; }
                let Some(i) = self.items.get_mut(&k) else { self.hot.remove(&k); continue };
                let Some(f) = i.file.upgrade() else { gone = true; continue };
                let (r, e) = i.check(&f);
                if r != 0 { on = each(k, i, &f, r, e); continue; }
                if !i.idle.still() { continue; }
                aside(&mut self.by, k, i);
                // (it may have moved before anybody noted that)
                if !i.idle.still() { back(&mut self.by, k, i); continue; }
                self.hot.remove(&k);
                if i.idle.until != 0 && (self.until == 0 || i.idle.until < self.until) { self.until = i.idle.until; }
            }
        } else {
            let at = (runq::news(), crate::proc::events());
            let (mut until, mut all) = (0, true);
            'all: for side in sides(from) {
                for (k, i) in self.items.range_mut(side) {
                    if !on { all = false; break 'all; }
                    if !i.calm || !i.idle.still() {
                        let Some(f) = i.file.upgrade() else { gone = true; continue };
                        let was = i.idle;
                        let (r, e) = i.check(&f);
                        if r != 0 || !i.idle.still() || i.calm && (was.on, was.n) != (i.idle.on, i.idle.n) {
                            let now = core::mem::replace(&mut i.idle, was);
                            if i.calm { back(&mut self.by, *k, i); self.hot.insert(*k); }
                            i.idle = now;
                        }
                        if r != 0 { on = each(*k, i, &f, r, e); continue; }
                        if !i.calm && i.idle.still() {
                            aside(&mut self.by, *k, i);
                            if i.idle.still() { self.hot.remove(k); } else { back(&mut self.by, *k, i); }
                        }
                    }
                    if i.calm && i.idle.until != 0 && (until == 0 || i.idle.until < until) { until = i.idle.until; }
                }
            }
            if all { (self.at, self.until) = (Some(at), until); }
        }
        if gone { self.purge(); }
    }

    /// Is there anything epoll_wait would return?
    pub fn ready(&mut self) -> bool {
        let mut any = false;
        self.scan((-1, 0), |_, _, _, _, _| { any = true; false });
        any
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
        self.scan((-1, 0), |k, _, f, _, _| { let e = file::edge(f); h = fold(&[h, k.0 as u64, e.0, e.1]); true });
        h
    }

    /// Take up to `max` events as (events, data). The scan starts after the
    /// last one reported, so a busy descriptor cannot starve the others.
    pub fn take(&mut self, max: usize) -> Vec<(u32, u64)> {
        let (mut out, mut at) = (Vec::new(), self.last);
        self.scan(at, |k, i, f, r, e| {
            if i.exclusive() {
                let mut g = f.lock();
                if g.claimed == e && e != i.born { return true; }
                g.claimed = e;
            }
            i.told(r, e);
            file::poll_ack(f, r);
            out.push((r as u32, i.data));
            at = k;
            out.len() < max
        });
        self.last = at;
        out
    }

    /// The same without the kernel lock (swift.rs): `put` hands over one event
    /// and says whether it could. None: it is not known what there is. The
    /// files looked at go to `kept`, to be let go when nothing is locked. All
    /// that is ready is told, or nothing is: a program may take it that what is
    /// not among them was not ready (and nobody is told of it before that).
    pub fn take_now(&mut self, max: usize, kept: &mut Vec<FileRef>, mut put: impl FnMut(usize, u32, u64) -> bool) -> Option<usize> {
        // (only with the kernel lock can they be put aside)
        if self.vain >= 32 { self.vain = 0; return None; }
        const MANY: usize = 32;
        let (mut n, mut asked, mut sure, start) = (0, 0, true, self.last);
        let mut found = [((0, 0), 0u16, (0u64, 0u64)); MANY];
        let mut one = |k: Key, i: &mut Item, vain: &mut u32, large: &mut usize| -> bool {
            if n >= max { return false; }
            if i.idle.still() { return true; }
            let Some(f) = i.file.upgrade() else { *large = 0; return true };
            kept.push(f);
            let f = &kept[kept.len() - 1];
            let now = if i.exclusive() || asked >= MANY { None } else { file::poll_now(f) };
            let Some((r, e)) = now else { sure = false; return false };
            asked += 1;
            let (r, e) = i.judge(f, r, || e);
            if r == 0 { *vain += 1; return true; }
            if !put(n, r as u32, i.data) { sure = false; return false; }
            found[n] = (k, r, e);
            n += 1;
            true
        };
        if self.news() {
            let (mut k, mut round) = (start, false);
            while let Some(k) = after(&self.hot, start, &mut k, &mut round) {
                if let Some(i) = self.items.get_mut(&k) { if !one(k, i, &mut self.vain, &mut self.large) { break; } }
            }
        } else {
            self.vain += 1;
            'all: for side in sides(start) { for (k, i) in self.items.range_mut(side) { if !one(*k, i, &mut self.vain, &mut self.large) { break 'all; } } }
        }
        if !sure { return None; }
        for (k, r, e) in &found[..n] { if let Some(i) = self.items.get_mut(k) { i.told(*r, *e); } }
        if n > 0 { self.last = found[n - 1].0; }
        Some(n)
    }
}
/// First those after the last one reported, then the others.
fn sides(last: Key) -> [(Bound<Key>, Bound<Key>); 2] { [(Bound::Excluded(last), Bound::Unbounded), (Bound::Unbounded, Bound::Included(last))] }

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
    let mut all: Vec<FileRef> = Vec::new();
    let mut s = ep.lock();
    let mut one = |i: &Item, g: &mut crate::proc::Gate| {
        let d = &i.idle;
        if !d.still() { all.extend(i.file.upgrade()); return; }
        g.on.extend_from_slice(&d.on[..d.n as usize]);
        if d.until != 0 && (g.until == 0 || d.until < g.until) { g.until = d.until; }
    };
    if s.news() {
        g.on.extend(s.by.keys());
        if s.until != 0 && (g.until == 0 || s.until < g.until) { g.until = s.until; }
        for k in &s.hot { if let Some(i) = s.items.get(k) { one(i, g); } }
    } else { for i in s.items.values() { one(i, g); } }
    drop(s);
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
    if g.items.len() >= g.large { g.purge(); }
    if events & EPOLLEXCLUSIVE != 0 {
        if op != 1 || events & !(0x1d | EPOLLET | EPOLLEXCLUSIVE | 1 << 29) != 0 || matches!(f.lock().kind, FileKind::Epoll(_)) { return -22; }
    }
    let born = if events & EPOLLEXCLUSIVE != 0 { file::edge(f) } else { (0, 0) };
    if op == 3 && g.items.get(&key).is_some_and(|i| i.events & EPOLLEXCLUSIVE != 0) { return -22; }
    let item = Item { born, file: Arc::downgrade(f), events: events | (POLLERR | POLLHUP) as u32, data, seen: 0, edge: (0, 0), idle: Idle::default(), calm: false };
    match op {
        1 => {
            if g.items.contains_key(&key) { return -17; }
            g.items.insert(key, item);
            g.hot.insert(key);
            let n = g.above + 1;
            drop(g);
            sink(f, n);
            0
        }
        2 => if g.forget(key).is_some() { 0 } else { -2 },
        3 => { if g.forget(key).is_none() { return -2; } g.items.insert(key, item); g.hot.insert(key); 0 }
        _ => -22,
    }
}
