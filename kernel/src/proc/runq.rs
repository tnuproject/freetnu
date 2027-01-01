//! Which tasks could run. A look at every task of the system at each switch,
//! with the kernel lock held, is what a desktop with a hundred programs spent
//! its time on. So the scheduler looks at candidates only:
//!
//!  * a task that is ready stays a candidate until it runs;
//!  * one that is found waiting is parked: with the counters of the objects it
//!    waits for (`stamp`), its deadline, or one of the lists of those who wait
//!    for something less exact (`event`, a clock tick);
//!  * whatever may end a wait says so: `mark(pid)`, `stamp(object)`, `event()`.
//!
//! None of that is needed for correctness: every task is looked at ten times a
//! second. What that look finds and nobody announced is a mistake here, and
//! costs a tenth of a second at worst; /proc/sched_debug counts it.
use super::fair::{Lane, Waited};
use super::{alarm, gone, Block, Process, State, EVENTS, STAMPS, TICKS};
use crate::arch::smp;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, fence, Ordering::{AcqRel, Relaxed, SeqCst}};
use spin::Mutex;

pub(super) type Procs = BTreeMap<u32, Process>;

pub struct Runq {
    /// candidates, sorted by pid
    on: Vec<u32>,
    /// those of them that can run now, sorted by pid
    pub ready: Vec<u32>,
    /// those of them that go before all others (`level`)
    pub first: Vec<u32>,
    /// by counter: who waits for the objects behind it
    waiters: Vec<Vec<u32>>,
    timed: Vec<u32>,
    asleep: Vec<u32>,
    /// by processor: whose deadline its timer is set for (alarm.rs), as (the
    /// latest moment, the task, the deadline)
    until: Vec<BTreeSet<(u64, u32, u64)>>,
    /// the task that left the first processor last, and when (fair.rs)
    pub(super) sent: (u32, u64),
    /// by processor: who waits for it (fair.rs)
    pub(super) lanes: Vec<Lane>,
    pub(super) waited: Waited,
    events: u64,
    ticks: u64,
    full: u64,
    swept: u64,
    /// wake-ups only the look at everybody found, the last of them
    late: u64,
    last_late: String,
    /// sleeps another processor's timer should have ended
    missed: u64,
}

/// Taken after PROCS.
pub static RUNQ: Mutex<Runq> = Mutex::new(Runq { on: Vec::new(), ready: Vec::new(), first: Vec::new(), waiters: Vec::new(), timed: Vec::new(), asleep: Vec::new(), until: Vec::new(), lanes: Vec::new(), waited: Waited::new(), sent: (0, 0), events: 0, ticks: 0, full: 0, swept: 0, late: 0, last_late: String::new(), missed: 0 });
static MARKS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static DIRTY: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
/// Counters somebody may be parked on. A change that finds nobody costs no
/// more than the look here; so whoever parks sets this first, and looks at the
/// counter once more then.
static HAS: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
static FULL: AtomicBool = AtomicBool::new(false);
/// Something was announced since the last look.
static MOVED: AtomicBool = AtomicBool::new(false);

/// Task `pid` may be able to run: it was made ready, got a signal, was
/// continued. From anywhere, also with PROCS held.
pub fn mark(pid: u32) { MARKS.lock().push(pid); MOVED.store(true, Relaxed); }
/// Anybody may (a debugger let tasks go, the machine woke up).
pub fn mark_all() { FULL.store(true, Relaxed); MOVED.store(true, Relaxed); }
/// The object behind counter `i` (proc::stamp_of) changed. True: somebody
/// waits for it.
pub fn stamp(i: u16) -> bool {
    let i = i as usize & 1023;
    STAMPS[i].at.fetch_add(1, SeqCst);
    fence(SeqCst);
    if STAMPS[i].watched.load(SeqCst) != 0 { let n = NEWS.0.fetch_add(1, SeqCst); LAST[n as usize % KEPT].store(n << 10 | i as u64, SeqCst); }
    if HAS[i / 64].load(SeqCst) >> (i % 64) & 1 == 0 { return false; }
    DIRTY[i / 64].fetch_or(1 << (i % 64), Relaxed);
    MOVED.store(true, SeqCst);
    true
}
/// The counters some epoll set watches, in the order they moved: the last
/// `KEPT` of them, each with its number.
const KEPT: usize = 256;
#[repr(align(64))]
struct Alone(AtomicU64);
static NEWS: Alone = Alone(AtomicU64::new(KEPT as u64));
static LAST: [AtomicU64; KEPT] = [const { AtomicU64::new(0) }; KEPT];
/// From now on / no longer it is noted when counter `i` moves.
pub fn watch(i: u16, on: bool) { let w = &STAMPS[i as usize & 1023].watched; if on { w.fetch_add(1, SeqCst); } else { w.fetch_sub(1, SeqCst); } }
/// Where that stands.
pub fn news() -> u64 { NEWS.0.load(SeqCst) }
/// The ones that moved from there to there. False: not all are known any more.
pub fn since(from: u64, to: u64, mut each: impl FnMut(u16)) -> bool {
    if to - from > KEPT as u64 / 2 { return false; }
    (from..to).all(|n| { let v = LAST[n as usize % KEPT].load(SeqCst); let ok = v >> 10 == n << 10 >> 10; if ok { each(v as u16 & 1023); } ok })
}
pub fn moved() { MOVED.store(true, Relaxed); }
pub fn pending() -> bool { MOVED.load(Relaxed) }

/// Where a parked task is listed (in its gate).
#[derive(Default)]
pub struct Listed { /// in `until`: there, and of which processor
    until: Option<(u64, u64, u8)>, timed: bool, asleep: bool,
    /// it waits for a processor, since then (uptime in ns)
    pub(super) waits: bool, pub(super) since: u64 }

impl Runq {
    /// Does somebody have to be looked at with every tick?
    pub fn busy(&self) -> bool { !self.timed.is_empty() || !self.ready.is_empty() || pending() }

    /// Task `p` no longer waits for a deadline / waits for `at`, or up to
    /// `last` if more ends then. This processor's timer will tell.
    fn deadline(&mut self, pid: u32, l: &mut Listed, at: Option<(u64, u64)>) {
        if at.is_some_and(|at| l.until.is_some_and(|u| (u.0, u.1) == at)) { return; }
        if let Some((last, dl, c)) = l.until.take() { if self.until[c as usize].remove(&(last, pid, dl)) { self.first_of(c as usize); } }
        if let Some((last, dl)) = at {
            let c = smp::id();
            self.until[c].insert((last, pid, dl));
            self.first_of(c);
            l.until = Some((last, dl, c as u8));
        }
    }
    fn first_of(&self, c: usize) { alarm::first(c, self.until[c].first().map_or(alarm::NEVER, |u| u.0)); }
    /// Those whose time has come. (Not the ones another processor's timer is
    /// set for, unless it is late: it is about to wake up for them.)
    fn over(&mut self, now: u64, procs: &Procs) {
        let me = smp::id();
        for c in 0..self.until.len() {
            let limit = if c == me { now } else { now.saturating_sub(alarm::MS) };
            let mut any = false;
            while let Some(&(last, pid, dl)) = self.until[c].first() {
                if dl > limit { break; }
                self.until[c].pop_first();
                any = true;
                if c != me { self.missed += 1; }
                if let Some(p) = procs.get(&pid) { let mut g = p.gate.lock(); if g.listed.until == Some((last, dl, c as u8)) { g.listed.until = None; } self.on.push(pid); }
            }
            if any { self.first_of(c); }
        }
    }
    /// Look at everybody something was announced for; `ready` is right after.
    pub fn refresh(&mut self, procs: &Procs) {
        let now = crate::arch::pit::uptime_ns();
        if self.waiters.is_empty() { self.waiters.resize_with(1024, Vec::new); self.until.resize_with(smp::MAX_CPUS, BTreeSet::new); self.lanes.resize_with(smp::MAX_CPUS, Lane::new); }
        if MOVED.swap(false, AcqRel) {
            self.on.append(&mut MARKS.lock());
            for (w, d) in DIRTY.iter().enumerate() {
                if d.load(Relaxed) == 0 { continue; }
                let mut b = d.swap(0, AcqRel);
                HAS[w].fetch_and(!b, SeqCst);
                while b != 0 { let i = b.trailing_zeros() as usize; b &= b - 1; self.on.append(&mut self.waiters[w * 64 + i]); }
            }
            let (events, ticks) = (EVENTS.load(Relaxed), TICKS.load(Relaxed));
            let on = &mut self.on;
            if self.ticks != ticks {
                self.ticks = ticks;
                self.timed.retain(|pid| procs.get(pid).is_some_and(|p| { let mut g = p.gate.lock(); g.listed.timed = g.timed && matches!(p.state, State::Blocked(_)); if g.listed.timed { on.push(*pid); } g.listed.timed }));
            }
            if self.events != events {
                self.events = events;
                self.asleep.retain(|pid| procs.get(pid).is_some_and(|p| { let mut g = p.gate.lock(); g.listed.asleep = matches!(p.state, State::Blocked(_)); if g.listed.asleep { on.push(*pid); } g.listed.asleep }));
            }
        }
        self.over(now, procs);
        self.on.sort_unstable();
        self.on.dedup();
        let asked = FULL.swap(false, AcqRel);
        let mut others = Vec::new();
        if asked || now >= self.full {
            self.full = now + 100 * alarm::MS;
            // the ones that ended are in the lists still
            if now >= self.swept { self.swept = now + 5000 * alarm::MS; self.waiters.iter_mut().for_each(|w| w.retain(|p| procs.contains_key(p))); self.until.iter_mut().for_each(|u| u.retain(|(_, p, _)| procs.contains_key(p))); }
            if asked { alarm::repair(); }
            others = procs.keys().copied().filter(|p| *p != 0 && self.on.binary_search(p).is_err()).collect();
        }
        // asleep until the machine wakes up (which marks everybody)
        if crate::drivers::power::frozen() {
            self.ready = procs.values().filter(|p| super::ready(p, procs)).map(|p| p.pid).collect();
            self.first.clear();
            self.survey(procs, now);
            FULL.store(true, Relaxed);
            return;
        }
        let on = core::mem::take(&mut self.on);
        self.ready.clear();
        self.first.clear();
        for pid in on { if self.look(pid, procs) { self.on.push(pid); } }
        let known = self.ready.len();
        // (nothing it knows of moved: ask its files all the same)
        let mut late = String::new();
        for pid in others {
            // (one whose deadline has just come is no mistake)
            let due = procs.get(&pid).and_then(|p| { let mut g = p.gate.lock(); g.events = 0; g.listed.until }).map_or(alarm::NEVER, |u| u.1);
            if self.look(pid, procs) { self.on.push(pid); }
            if !asked && self.ready.last() == Some(&pid) && due > crate::arch::pit::uptime_ns() {
                self.late += 1;
                if let Some(p) = procs.get(&pid) { late += &alloc::format!(" {}({}) {}", p.name, pid, what(p)); }
            }
        }
        if !late.is_empty() { self.last_late = late; }
        if self.ready.len() > known { self.ready.sort_unstable(); }
        if self.on.len() > 1 { self.on.sort_unstable(); }
        self.survey(procs, crate::arch::pit::uptime_ns());
    }

    /// Is `pid` still a candidate? One that can run goes to `ready`.
    fn look(&mut self, pid: u32, procs: &Procs) -> bool {
        for _ in 0..4 { if let Some(r) = self.look_once(pid, procs) { return r; } }
        moved();
        true
    }
    /// None: what it waits for changed while it was put away.
    fn look_once(&mut self, pid: u32, procs: &Procs) -> Option<bool> {
        let Some(p) = procs.get(&pid) else { return Some(false) };
        if super::ready(p, procs) {
            let new = {
                let mut g = p.gate.lock();
                if g.listed.until.is_some() { self.deadline(pid, &mut g.listed, None); }
                !core::mem::replace(&mut g.listed.waits, true)
            };
            // (or it may not run any more where it waits)
            if new || !super::allowed(p, (p.home.load(Relaxed) as usize).saturating_sub(1)) {
                let now = crate::arch::pit::uptime_ns();
                if new { p.gate.lock().listed.since = now; }
                self.arrive(p, now);
            }
            self.ready.push(pid);
            if super::level(p) > 0 { self.first.push(pid); }
            return Some(true);
        }
        if core::mem::replace(&mut p.gate.lock().listed.waits, false) {
            if let Some(h) = (p.home.load(Relaxed) as usize).checked_sub(1) {
                if let Some(l) = self.lanes.get_mut(h) { l.waits = l.waits.saturating_sub(1); }
            }
        }
        // its control group has used up its time (a frozen one is marked when
        // it goes on): look again then, at what it waits for too
        if crate::cgroup::held(p) {
            if let Some(t) = crate::cgroup::until(p) { self.deadline(pid, &mut p.gate.lock().listed, Some((t, t))); }
            return Some(false);
        }
        // (a stopped one is marked when it goes on; one that runs comes back
        // here when it stops running)
        match &p.state { State::Blocked(b) if p.on_cpu == 0 => self.park(p, b), _ => Some(false) }
    }

    /// `p` waits at the counter.
    fn wait_at(&mut self, i: u16, pid: u32) {
        let i = i as usize & 1023;
        let w = &mut self.waiters[i];
        if !w.contains(&pid) { w.push(pid); }
        // (only `refresh` takes it away, and that has this lock too)
        if HAS[i / 64].load(SeqCst) >> (i % 64) & 1 == 0 { HAS[i / 64].fetch_or(1 << (i % 64), SeqCst); }
    }
    fn park(&mut self, p: &Process, b: &Block) -> Option<bool> {
        // (what its io_uring waits for is asked every time)
        if p.uring.waiting() { return Some(true); }
        let mut g = p.gate.lock();
        let g = &mut *g;
        let until = match b {
            Block::Until(t) => (*t, 0),
            Block::Futex(_, dl) | Block::Sleep(dl, _) | Block::Signal(_, dl) => (*dl, 0),
            Block::Seq(s, _, dl) => { self.wait_at(super::stamp_of(*s as *const _ as u64), p.pid); (*dl, 0) }
            Block::Forever => (0, 0),
            // rare, and nobody tells: these are asked every time
            Block::Fifo(..) => return Some(true),
            _ => {
                if !g.listed.asleep { g.listed.asleep = true; self.asleep.push(p.pid); }
                let dl = match b { Block::Files(_, dl) | Block::Epoll(_, dl) => *dl, _ => 0 };
                if matches!(b, Block::Child(..) | Block::Vfork(_)) { (0, 0) } else {
                    for i in &g.on { self.wait_at(*i, p.pid); }
                    fence(SeqCst);
                    if g.moved() { return None; }
                    if g.timed && !g.listed.timed { g.listed.timed = true; self.timed.push(p.pid); }
                    (dl, g.until)
                }
            }
        };
        // (its own deadline may be stretched a little, the time of a timer it
        // waits for not)
        let at = match until {
            (0, 0) => None,
            (0, u) => Some((u, u)),
            (dl, u) => { let last = dl + alarm::slack(p, dl, crate::arch::pit::uptime_ns(), matches!(b, Block::Files(..) | Block::Epoll(..))); Some(if u == 0 { (last, dl) } else { (last.min(u), dl.min(u)) }) }
        };
        self.deadline(p.pid, &mut g.listed, at);
        Some(false)
    }

    /// The task left the processor (or was never listed): a candidate.
    pub fn add(&mut self, pid: u32) { if let Err(i) = self.on.binary_search(&pid) { self.on.insert(i, pid); } }
    /// It runs now.
    pub fn take(&mut self, pid: u32) {
        if let Ok(i) = self.on.binary_search(&pid) { self.on.remove(i); }
        if let Ok(i) = self.ready.binary_search(&pid) { self.ready.remove(i); }
        self.first.retain(|p| *p != pid);
    }

    pub fn debug(&mut self) -> String {
        alloc::format!("candidates {}\nready {}\nin_timed {}\nin_asleep {}\nin_until {}\nmissed {}\nlate {}:{}\n", self.on.len(), self.ready.len(), self.timed.len(), self.asleep.len(), self.until.iter().map(|u| u.len()).sum::<usize>(), self.missed, self.late, self.last_late) + &self.waited()
    }
}

fn what(p: &Process) -> String {
    match &p.state {
        State::Ready => "ready".into(),
        State::Blocked(b) => match b {
            Block::Tty(_) => "tty".into(), Block::PipeRead(_) | Block::PipeWrite(_) => "pipe".into(), Block::Fifo(..) => "fifo".into(), Block::Child(..) => "child".into(),
            Block::Until(_) => "until".into(), Block::Epoll(..) => "epoll".into(), Block::Futex(..) => "futex".into(), Block::Seq(..) => "seq".into(), Block::Vfork(_) => "vfork".into(),
            Block::Forever => "forever".into(), Block::Signal(..) => "signal".into(), Block::Sleep(..) => "sleep".into(),
            // (with an exclamation mark: what is ready)
            Block::Files(f, _) => f.iter().map(|(f, ev)| alloc::format!("[{}{}]", crate::fs::file::describe(f), if crate::fs::file::poll(f) & (*ev | 0x18) != 0 { "!" } else { "" })).collect(),
        },
        _ => String::new(),
    }
}

/// Finished threads to free (schedule looks for them only then).
static DEAD: AtomicBool = AtomicBool::new(false);
pub fn died() { DEAD.store(true, Relaxed); }
/// Free finished threads, except those `keep` names; and the memory of those
/// that somebody still has to wait for, which may take its time.
pub fn reap(procs: &mut Procs, keep: impl Fn(&Process) -> bool) {
    if !DEAD.swap(false, AcqRel) { return; }
    let mut left = false;
    for p in procs.values_mut().filter(|p| !p.autoreap && p.space.is_some() && matches!(p.state, State::Zombie(_))) {
        if gone(p) && !keep(p) { p.space = None; } else { left = true; }
    }
    let dead: Vec<u32> = procs.values().filter(|p| p.autoreap && matches!(p.state, State::Zombie(_))).filter(|p| { let k = !gone(p) || keep(p); left |= k; !k }).map(|p| p.pid).collect();
    for d in dead { procs.remove(&d); }
    if left { died(); }
}

