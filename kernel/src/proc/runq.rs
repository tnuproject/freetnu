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
use super::{gone, Block, Process, State, EVENTS, STAMPS, TICKS};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::{AcqRel, Relaxed}};
use spin::Mutex;

type Procs = BTreeMap<u32, Process>;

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
    until: BTreeSet<(u64, u32)>,
    events: u64,
    ticks: u64,
    full: u64,
    swept: u64,
    /// wake-ups only the look at everybody found, the last of them
    late: u64,
    last_late: String,
}

/// Taken after PROCS.
pub static RUNQ: Mutex<Runq> = Mutex::new(Runq { on: Vec::new(), ready: Vec::new(), first: Vec::new(), waiters: Vec::new(), timed: Vec::new(), asleep: Vec::new(), until: BTreeSet::new(), events: 0, ticks: 0, full: 0, swept: 0, late: 0, last_late: String::new() });
static MARKS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static DIRTY: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
static FULL: AtomicBool = AtomicBool::new(false);
/// Something was announced since the last look.
static MOVED: AtomicBool = AtomicBool::new(false);

/// Task `pid` may be able to run: it was made ready, got a signal, was
/// continued. From anywhere, also with PROCS held.
pub fn mark(pid: u32) { MARKS.lock().push(pid); MOVED.store(true, Relaxed); }
/// Anybody may (a debugger let tasks go, the machine woke up).
pub fn mark_all() { FULL.store(true, Relaxed); MOVED.store(true, Relaxed); }
/// The object behind counter `i` (proc::stamp_of) changed.
pub fn stamp(i: u16) {
    let i = i as usize & 1023;
    STAMPS[i].fetch_add(1, Relaxed);
    DIRTY[i / 64].fetch_or(1 << (i % 64), Relaxed);
    MOVED.store(true, Relaxed);
}
pub fn moved() { MOVED.store(true, Relaxed); }
pub fn pending() -> bool { MOVED.load(Relaxed) }

/// Where a parked task is listed (in its gate).
#[derive(Default)]
pub struct Listed { until: u64, timed: bool, asleep: bool }

impl Runq {
    /// The next deadline (uptime in ms). None: somebody has to be looked at
    /// with every tick.
    pub fn due(&self) -> Option<u64> {
        if !self.timed.is_empty() || !self.ready.is_empty() || pending() { return None; }
        Some(self.until.first().map_or(u64::MAX, |u| u.0))
    }
    /// Look at everybody something was announced for; `ready` is right after.
    pub fn refresh(&mut self, procs: &Procs) {
        let now = crate::arch::pit::uptime_ms();
        if self.waiters.is_empty() { self.waiters.resize_with(1024, Vec::new); }
        if MOVED.swap(false, AcqRel) {
            self.on.append(&mut MARKS.lock());
            for (w, d) in DIRTY.iter().enumerate() {
                if d.load(Relaxed) == 0 { continue; }
                let mut b = d.swap(0, AcqRel);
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
        while let Some(&(t, pid)) = self.until.first() {
            if t > now { break; }
            self.until.pop_first();
            if let Some(p) = procs.get(&pid) { let mut g = p.gate.lock(); if g.listed.until == t { g.listed.until = 0; } self.on.push(pid); }
        }
        self.on.sort_unstable();
        self.on.dedup();
        let asked = FULL.swap(false, AcqRel);
        let mut others = Vec::new();
        if asked || now >= self.full {
            self.full = now + 100;
            // the ones that ended are in the lists still
            if now >= self.swept { self.swept = now + 5000; self.waiters.iter_mut().for_each(|w| w.retain(|p| procs.contains_key(p))); self.until.retain(|(_, p)| procs.contains_key(p)); }
            others = procs.keys().copied().filter(|p| *p != 0 && self.on.binary_search(p).is_err()).collect();
        }
        // asleep until the machine wakes up (which marks everybody)
        if crate::drivers::power::frozen() {
            self.ready = procs.values().filter(|p| super::ready(p, procs)).map(|p| p.pid).collect();
            self.first.clear();
            FULL.store(true, Relaxed);
            return;
        }
        let on = core::mem::take(&mut self.on);
        self.ready.clear();
        self.first.clear();
        for pid in on { if self.look(pid, procs) { self.on.push(pid); } }
        let known = self.ready.len();
        // (nothing it knows of moved: ask its files all the same)
        for pid in others { if let Some(p) = procs.get(&pid) { p.gate.lock().events = 0; } if self.look(pid, procs) { self.on.push(pid); } }
        if self.ready.len() > known {
            // (a deadline that came during this look is no mistake)
            let now = crate::arch::pit::uptime_ms();
            let late = |p: &&u32| procs.get(p).is_some_and(|p| { let t = p.gate.lock().listed.until; t == 0 || t > now + 1 });
            let n = self.ready[known..].iter().filter(late).count();
            if !asked && n != 0 {
                self.late += n as u64;
                self.last_late = self.ready[known..].iter().filter(late).filter_map(|p| procs.get(p)).map(|p| alloc::format!(" {}({}) {}", p.name, p.pid, what(p))).collect();
            }
            self.ready.sort_unstable();
        }
        if self.on.len() > 1 { self.on.sort_unstable(); }
    }

    /// Is `pid` still a candidate? One that can run goes to `ready`.
    fn look(&mut self, pid: u32, procs: &Procs) -> bool {
        let Some(p) = procs.get(&pid) else { return false };
        if super::ready(p, procs) { self.ready.push(pid); if super::level(p) > 0 { self.first.push(pid); } return true; }
        // its control group has used up its time (a frozen one is marked when
        // it goes on): look again then, at what it waits for too
        if crate::cgroup::held(p) {
            if let Some(t) = crate::cgroup::until(p) { p.gate.lock().listed.until = t; self.until.insert((t, pid)); }
            return false;
        }
        // (a stopped one is marked when it goes on; one that runs comes back
        // here when it stops running)
        match &p.state { State::Blocked(b) if p.on_cpu == 0 => self.park(p, b), _ => false }
    }

    fn park(&mut self, p: &Process, b: &Block) -> bool {
        // (what its io_uring waits for is asked every time)
        if p.uring.waiting() { return true; }
        let mut g = p.gate.lock();
        let g = &mut *g;
        let until = match b {
            Block::Until(t) => *t,
            Block::Futex(_, dl) | Block::Sleep(dl, _) => *dl,
            Block::Forever => 0,
            // rare, and nobody tells: these are asked every time
            Block::Fifo(..) | Block::Seq(..) => return true,
            _ => {
                if !g.listed.asleep { g.listed.asleep = true; self.asleep.push(p.pid); }
                let dl = match b { Block::Files(_, dl) | Block::Epoll(_, dl) => *dl, _ => 0 };
                if matches!(b, Block::Child(..) | Block::Vfork(_)) { 0 } else {
                    for i in &g.on { let w = &mut self.waiters[*i as usize & 1023]; if !w.contains(&p.pid) { w.push(p.pid); } }
                    if g.timed && !g.listed.timed { g.listed.timed = true; self.timed.push(p.pid); }
                    match (dl, g.until) { (0, u) => u, (d, 0) => d, (d, u) => d.min(u) }
                }
            }
        };
        if g.listed.until != until {
            if g.listed.until != 0 { self.until.remove(&(g.listed.until, p.pid)); }
            if until != 0 { self.until.insert((until, p.pid)); }
            g.listed.until = until;
        }
        false
    }

    /// The task left the processor (or was never listed): a candidate.
    pub fn add(&mut self, pid: u32) { if let Err(i) = self.on.binary_search(&pid) { self.on.insert(i, pid); } }
    /// It runs now.
    pub fn take(&mut self, pid: u32) {
        if let Ok(i) = self.on.binary_search(&pid) { self.on.remove(i); }
        if let Ok(i) = self.ready.binary_search(&pid) { self.ready.remove(i); }
        self.first.retain(|p| *p != pid);
    }

    pub fn debug(&self) -> String {
        alloc::format!("candidates {}\nready {}\nin_timed {}\nin_asleep {}\nin_until {}\nlate {}:{}\n", self.on.len(), self.ready.len(), self.timed.len(), self.asleep.len(), self.until.len(), self.late, self.last_late)
    }
}

fn what(p: &Process) -> String {
    match &p.state {
        State::Ready => "ready".into(),
        State::Blocked(b) => match b {
            Block::Tty(_) => "tty".into(), Block::PipeRead(_) | Block::PipeWrite(_) => "pipe".into(), Block::Fifo(..) => "fifo".into(), Block::Child(..) => "child".into(),
            Block::Until(_) => "until".into(), Block::Epoll(..) => "epoll".into(), Block::Futex(..) => "futex".into(), Block::Seq(..) => "seq".into(), Block::Vfork(_) => "vfork".into(),
            Block::Forever => "forever".into(), Block::Sleep(..) => "sleep".into(),
            // (with an exclamation mark: what is ready)
            Block::Files(f, _) => f.iter().map(|(f, ev)| alloc::format!("[{}{}]", crate::fs::file::describe(f), if crate::fs::file::poll(f) & (*ev | 0x18) != 0 { "!" } else { "" })).collect(),
        },
        _ => String::new(),
    }
}

/// Finished threads to free (schedule looks for them only then).
static DEAD: AtomicBool = AtomicBool::new(false);
pub fn died() { DEAD.store(true, Relaxed); }
/// Free finished threads, except those `keep` names.
pub fn reap(procs: &mut Procs, keep: impl Fn(&Process) -> bool) {
    if !DEAD.swap(false, AcqRel) { return; }
    let mut left = false;
    let dead: Vec<u32> = procs.values().filter(|p| p.autoreap && matches!(p.state, State::Zombie(_))).filter(|p| { let k = !gone(p) || keep(p); left |= k; !k }).map(|p| p.pid).collect();
    for d in dead { procs.remove(&d); }
    if left { died(); }
}

