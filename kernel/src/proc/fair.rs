//! Who runs next, where, and for how long.
//!
//! Ordinary tasks share a processor by virtual run time: the time a task had,
//! divided by its weight (nice, SCHED_IDLE, the share of its control group). The
//! one with the least of it is next, so everybody gets what is due to him in the
//! long run. Each processor has a clock that follows the least virtual run time
//! there; a task keeps its distance to it when it moves to another one.
//!
//! A task that slept comes back a little behind the clock, by a time slice at
//! most: it goes before those that only compute, and takes the processor from
//! one of them as soon as that one is ahead of it by more than the wake-up
//! granularity. Sleeping longer brings no more than that, so nobody can save up
//! time and then keep the others waiting.
//!
//! Where a task goes that wakes up is decided when it does (`arrive`): to a
//! processor with nothing to do if there is one, else to the one where it may go
//! first; that one is told by an interrupt. Real time (proc::level) goes before
//! all that. All of this is under the locks of the tasks and of the run queue.
use super::runq::{Procs, Runq};
use super::{alarm::{MS, NEVER}, allowed, level, Process};
use crate::arch::{pit, smp};
use core::sync::atomic::Ordering::Relaxed;

/// Weights by nice, from -20: each step is a quarter more than the next, so of
/// two tasks a step apart one gets 55 and the other 45 %.
const WEIGHTS: [u32; 40] = {
    let (mut w, mut up, mut down, mut i) = ([0; 40], 1024u64 << 20, 1024u64 << 20, 0);
    while i < 20 {
        up = up * 5 / 4;
        w[19 - i] = (up >> 20) as u32;
        w[20 + i] = (down + (1 << 19) >> 20) as u32;
        down = down * 4 / 5;
        i += 1;
    }
    w
};
/// Of SCHED_IDLE: what is left over, nearly.
const IDLE: u64 = 3;
/// The clocks begin here, so that nothing before it is below zero.
const START: u64 = 1 << 40;
/// Further than this (virtual ns) nobody is ahead of the clock: a real-time
/// task that becomes an ordinary one has to wait, but not for ever.
const AHEAD: i64 = 100 * MS as i64;
/// A processor that was called to work and has not come for so long is not
/// counted on any more.
const LOST: u64 = 3 * MS;

fn weight(p: &Process) -> u64 {
    let w = match p.policy { 5 => IDLE, 1 | 2 => 1024, _ => WEIGHTS[(p.nice as i32 + 20).clamp(0, 39) as usize] as u64 };
    (w * crate::cgroup::share(p) as u64 / 100).max(1)
}
/// Virtual run time for `ns` of a processor.
fn vtime(ns: u64, w: u64) -> u64 { (ns as u128 * 1024 / w as u128) as u64 }
pub fn slice() -> u64 { crate::sysctl::TIMESLICE.get() * MS }
fn home(p: &Process) -> Option<usize> { (p.home.load(Relaxed) as usize).checked_sub(1) }

/// Who has a processor now.
struct Run { v: u64, w: u64, level: u8, since: u64, kthread: bool }
impl Run {
    fn at(&self, now: u64) -> u64 { self.v + vtime(now.saturating_sub(self.since), self.w) }
    /// When its virtual run time is `v`.
    fn when(&self, v: u64) -> u64 { self.since + (v.saturating_sub(self.v) as u128 * self.w as u128 / 1024) as u64 }
}

/// A processor and those that wait for it.
pub struct Lane {
    clock: u64,
    run: Option<Run>,
    pub(super) waits: u32,
    load: u64,
    /// when it last looked for work elsewhere, and took some to be fair
    looked: u64,
    pulled: u64,
}
impl Lane {
    pub const fn new() -> Lane { Lane { clock: START, run: None, waits: 0, load: 0, looked: 0, pulled: 0 } }
    fn all(&self) -> u64 { self.load + self.run.as_ref().map_or(0, |r| if r.level > 0 { 8192 } else { r.w }) }
}

/// How long tasks that woke up waited for a processor (ns): how many up to each
/// of these, and more; the longest. /proc/sched_debug
const STEPS: [u64; 7] = [20_000, 50_000, 200_000, 1_000_000, 4_000_000, 10_000_000, 50_000_000];
pub struct Waited { times: [u64; STEPS.len() + 1], longest: u64, moved: u64, called: u64 }
impl Waited { pub const fn new() -> Waited { Waited { times: [0; STEPS.len() + 1], longest: 0, moved: 0, called: 0 } } }

impl Runq {
    /// Processor `i` has nothing to do, and nobody is on the way to it.
    fn free(&self, i: usize, now: u64) -> bool {
        let (l, c) = (&self.lanes[i], smp::cpu(i));
        let called = c.called.load(Relaxed);
        l.run.is_none() && l.waits == 0 && c.online.load(Relaxed) && (called == 0 || called + LOST < now)
    }
    /// Processor `i` is idle and can be woken now (even if tasks are already
    /// homed to it, e.g. after a missed/cleared IPI or `leave_first`).
    fn idle_callable(&self, i: usize, now: u64) -> bool {
        let (l, c) = (&self.lanes[i], smp::cpu(i));
        let called = c.called.load(Relaxed);
        l.run.is_none() && c.online.load(Relaxed) && (called == 0 || called + LOST < now)
    }
    /// A processor for `p` that has nothing to do: near the one it ran on, with
    /// its whole core at rest, and in the lightest sleep.
    fn idle(&self, p: &Process, home: usize, now: u64) -> Option<usize> {
        if allowed(p, home) && self.free(home, now) { return Some(home); }
        let n = smp::count();
        (0..n).filter(|i| allowed(p, *i) && self.free(*i, now)).max_by_key(|&i| {
            let whole = !(0..n).any(|j| j != i && smp::same_core(i, j) && self.lanes[j].run.is_some());
            (whole, smp::near(i, home), !smp::small(i), smp::cpu(i).tickless_since.load(Relaxed))
        })
    }
    /// The first processor has the interrupts of nearly all devices, and what
    /// runs there keeps them waiting while it is in the kernel. A program that
    /// has worked there for a while goes to another one with nothing to do.
    pub(super) fn leave_first(&mut self, p: &Process, now: u64) -> bool {
        if !self.lanes[0].run.as_ref().is_some_and(|r| r.level == 0 && !r.kthread && now.saturating_sub(r.since) >= 4 * MS) { return false; }
        let Some(i) = self.idle(p, 0, now).filter(|i| *i != 0 && smp::small(*i) == smp::small(0)) else { return false };
        // (half of a core is worse than what it has)
        if (1..smp::count()).any(|j| j != i && smp::same_core(i, j) && self.lanes[j].run.is_some()) { return false; }
        self.rehome(p, i);
        self.sent = (p.pid, now);
        true
    }
    /// `p` can run now and could not before: where?
    pub(super) fn arrive(&mut self, p: &Process, now: u64) {
        let (me, lv, w) = (smp::id(), level(p), weight(p));
        let from = home(p).unwrap_or(me);
        let woken = p.vrun.load(Relaxed) != 0;
        let ahead = match p.vrun.load(Relaxed) {
            // (a new one begins behind the others, or who starts many would get more)
            0 => vtime(slice() / 2, w).min(AHEAD as u64) as i64,
            v => (v.wrapping_sub(self.lanes[from].clock) as i64).clamp(if woken { -(slice() as i64) } else { 0 }, AHEAD),
        };
        let (to, call) = self.choose(p, from, lv, w, woken, ahead, now);
        p.vrun.store(self.lanes[to].clock.saturating_add_signed(ahead), Relaxed);
        p.home.store(to as u32 + 1, Relaxed);
        p.woken.store(woken, Relaxed);
        self.lanes[to].waits += 1;
        self.lanes[to].load += w;
        if to != me && (call || self.lanes[to].run.is_none()) { self.call(to, lv > 0, now); }
    }
    fn call(&mut self, i: usize, rush: bool, now: u64) {
        let c = smp::cpu(i);
        if rush { c.rush.store(true, Relaxed); }
        let was = c.called.load(Relaxed);
        if was != 0 && was + LOST >= now { return; }
        self.waited.called += 1;
        smp::nudge(i);
    }
    /// The processor for `p`, and whether that has to be told.
    fn choose(&self, p: &Process, from: usize, lv: u8, w: u64, woken: bool, ahead: i64, now: u64) -> (usize, bool) {
        let (me, n) = (smp::id(), smp::count());
        let can = |i: &usize| allowed(p, *i) && smp::cpu(*i).online.load(Relaxed);
        // (a kernel thread runs right here, before anybody else, unless there is
        // one already)
        if p.kthread && can(&me) && !self.lanes[me].run.as_ref().is_some_and(|r| r.kthread) { return (me, false); }
        // (this one is awake already: nothing is faster)
        if can(&me) && self.free(me, now) && (me == from || smp::near(me, from)) { return (me, false); }
        if let Some(i) = self.idle(p, from, now) { return (i, true); }
        let from = if can(&from) { from } else if can(&me) { me } else { (0..n).find(can).unwrap_or(from) };
        if lv > 0 {
            let of = |i: usize| self.lanes[i].run.as_ref().map_or(0, |r| r.level);
            let i = (0..n).filter(can).min_by_key(|&i| (of(i), i != from, i != me)).unwrap_or(from);
            return (i, of(i) < lv);
        }
        let wakeup = crate::sysctl::WAKEUP.get() * MS;
        if woken && wakeup != 0 {
            // by how much whoever runs there is ahead of it
            let lead = |i: usize| match &self.lanes[i].run { Some(r) if r.level == 0 => r.at(now).wrapping_sub(self.lanes[i].clock) as i64 - ahead, _ => i64::MIN };
            let enough = vtime(wakeup, w) as i64;
            if lead(from) > enough { return (from, true); }
            if let Some(i) = (0..n).filter(can).max_by_key(|i| lead(*i)) { if lead(i) > enough { return (i, true); } }
        }
        // it has to wait: where the fewest do
        let i = (0..n).filter(can).min_by_key(|i| self.lanes[*i].all()).unwrap_or(from);
        (if self.lanes[i].all() + w / 2 < self.lanes[from].all() { i } else { from }, false)
    }

    /// Who waits for which processor, how long the one that runs there may go
    /// on, and what time it is there.
    pub(super) fn survey(&mut self, procs: &Procs, now: u64) {
        let n = smp::count();
        let mut first = [(u64::MAX, u64::MAX); smp::MAX_CPUS];
        for l in &mut self.lanes { (l.waits, l.load) = (0, 0); }
        let wakeup = crate::sysctl::WAKEUP.get() * MS;
        for p in self.ready.iter().filter_map(|pid| procs.get(pid)) {
            let (h, w) = (home(p).unwrap_or(0), weight(p));
            self.lanes[h].waits += 1;
            self.lanes[h].load += w;
            if level(p) > 0 { continue; }
            let v = p.vrun.load(Relaxed);
            first[h].0 = first[h].0.min(v);
            if wakeup != 0 && p.woken.load(Relaxed) { first[h].1 = first[h].1.min(v + vtime(wakeup, w)); }
        }
        let whole = slice();
        for i in 0..n {
            let (l, (v, woken)) = (&mut self.lanes[i], first[i]);
            // (with many it is shorter: the turn of each comes round soon)
            let slice = (2 * whole / (l.waits as u64 + 1)).clamp(whole / 4, whole);
            let cut = match &l.run {
                None => 0,
                Some(r) if r.level > 0 => if self.ready.is_empty() { NEVER } else { r.since + whole },
                Some(r) => (if v == u64::MAX { NEVER } else { r.when(v).max(r.since + slice) }).min(if woken == u64::MAX { NEVER } else { r.when(woken) }),
            };
            smp::cpu(i).cut.store(cut, Relaxed);
            let least = l.run.as_ref().filter(|r| r.level == 0).map_or(v, |r| v.min(r.at(now)));
            if least != u64::MAX { l.clock = l.clock.max(least); }
        }
    }

    /// The next ordinary task for processor `me`, and whether another one has to
    /// give it away. `back`: gave up its turn (sched_yield).
    fn find(&self, me: usize, back: Option<u32>, procs: &Procs) -> Option<(u32, bool)> {
        let now = pit::uptime_ns();
        let of = || self.ready.iter().filter_map(|pid| procs.get(pid)).filter(|p| allowed(p, me));
        if let Some(p) = of().filter(|p| home(p) == Some(me)).min_by_key(|p| (Some(p.pid) == back, p.vrun.load(Relaxed))) { return Some((p.pid, false)); }
        // the longest queue has something to spare. (Also one that another
        // processor was called for: this one is awake, and the other may take
        // its time to become so)
        of().filter(|p| me != 0 || p.pid != self.sent.0 || now > self.sent.1 + LOST).max_by_key(|p| (home(p).map_or(0, |h| self.lanes[h].all()), core::cmp::Reverse(p.vrun.load(Relaxed)))).map(|p| (p.pid, true))
    }
    pub(super) fn any(&self, me: usize, procs: &Procs) -> bool { self.find(me, None, procs).is_some() }
    pub(super) fn pick(&mut self, me: usize, back: Option<u32>, procs: &Procs) -> Option<u32> {
        let (pid, moves) = self.find(me, back, procs)?;
        let p = procs.get(&pid)?;
        if moves { self.rehome(p, me); }
        // (behind the one it let go first)
        if let Some(b) = back.filter(|b| *b != pid).and_then(|b| procs.get(&b)) { b.vrun.fetch_max(p.vrun.load(Relaxed), Relaxed); }
        Some(pid)
    }
    fn rehome(&mut self, p: &Process, to: usize) {
        let from = home(p).unwrap_or(to);
        if from == to && p.home.load(Relaxed) != 0 { return; }
        let ahead = (p.vrun.load(Relaxed).wrapping_sub(self.lanes[from].clock) as i64).clamp(-(slice() as i64), AHEAD);
        p.vrun.store(self.lanes[to].clock.saturating_add_signed(ahead), Relaxed);
        p.home.store(to as u32 + 1, Relaxed);
        self.waited.moved += 1;
    }

    /// Processor `me` is busy: does more wait elsewhere than here? Now and then
    /// also if it is the same after one has moved, only the other way round: with
    /// five tasks for four processors it is not always the same two that share one.
    pub(super) fn pull(&mut self, me: usize, procs: &Procs, now: u64) -> bool {
        if self.ready.is_empty() || now < self.lanes[me].looked + 20 * MS { return false; }
        self.lanes[me].looked = now;
        let (mine, turn) = (self.lanes[me].all(), now >= self.lanes[me].pulled + 250 * MS);
        let most = self.ready.iter().filter_map(|pid| procs.get(pid)).filter(|p| level(p) == 0 && allowed(p, me)).filter_map(|p: &Process| {
            let h = home(p).filter(|h| *h != me && self.lanes[*h].run.is_some())?;
            let (more, w) = (self.lanes[h].all().saturating_sub(mine), weight(p));
            (more > w || turn && more == w).then_some((more, core::cmp::Reverse(p.vrun.load(Relaxed)), p.pid))
        }).max();
        let Some(p) = most.and_then(|m| procs.get(&m.2)) else { return false };
        self.lanes[me].pulled = now;
        self.rehome(p, me);
        self.survey(procs, now);
        true
    }

    /// `p` runs on `me` from now on, after it waited since `since` (0: it did
    /// not have to wake up).
    pub(super) fn begin(&mut self, me: usize, p: &Process, since: u64, now: u64) {
        let v = p.vrun.load(Relaxed).max(1);
        self.lanes[me].run = Some(Run { v, w: weight(p), level: level(p), since: now, kthread: p.kthread });
        if since == 0 { return; }
        let t = now.saturating_sub(since);
        self.waited.times[STEPS.iter().position(|s| t <= *s).unwrap_or(STEPS.len())] += 1;
        self.waited.longest = self.waited.longest.max(t);
    }
    /// The task that ran on `me` stops: its virtual run time.
    pub(super) fn end_or_none(&mut self, me: usize, now: u64) -> Option<u64> { self.lanes.get_mut(me)?.run.take().map(|r| r.at(now)) }
    /// Is the one that runs on `me` of real time, and since when does it run?
    pub(super) fn running(&self, me: usize) -> Option<(u8, u64)> { self.lanes[me].run.as_ref().map(|r| (r.level, r.since)) }
    pub(super) fn waits(&self, me: usize) -> bool { self.lanes[me].waits != 0 }

    /// `p` was sent back to the queue: is there a processor that could take it?
    pub(super) fn offer(&mut self, p: &Process, now: u64) {
        let h = home(p).unwrap_or(0);
        if allowed(p, h) && self.idle_callable(h, now) { self.call(h, level(p) > 0, now); return; }
        if let Some(i) = self.idle(p, h, now) { self.call(i, level(p) > 0, now); return; }
        if let Some(i) = (0..smp::count()).find(|&i| allowed(p, i) && self.idle_callable(i, now)) { self.call(i, level(p) > 0, now); }
    }
    /// Nobody waits for long while a processor has nothing to do, whatever went
    /// wrong (asked at the first processor's tick).
    pub(super) fn rescue(&mut self, procs: &Procs, now: u64) {
        for i in 0..smp::count().min(self.lanes.len()) {
            if self.lanes[i].waits > 0 && self.idle_callable(i, now) { self.call(i, false, now); }
        }
        for i in 0..self.ready.len() {
            let Some(p) = procs.get(&self.ready[i]) else { continue };
            if p.gate.lock().listed.since + LOST < now { self.offer(p, now); }
        }
    }

    pub(super) fn waited(&mut self) -> alloc::string::String {
        use core::fmt::Write;
        let mut s = alloc::string::String::from("woken_waited_us");
        for (i, n) in self.waited.times.iter().enumerate() { let _ = match STEPS.get(i) { Some(t) => write!(s, " {}:{}", t / 1000, n), None => write!(s, " more:{}", n) }; }
        let _ = write!(s, "\nlongest_us {}\nmoved {}\ncalled {}\nlanes", core::mem::take(&mut self.waited.longest) / 1000, self.waited.moved, self.waited.called);
        let now = pit::uptime_ns();
        for (i, l) in self.lanes[..smp::count().min(self.lanes.len())].iter().enumerate() {
            let cut = smp::cpu(i).cut.load(Relaxed);
            let _ = write!(s, " {}:{}/{}/{}", i, l.waits, l.all(), if cut == NEVER || cut == 0 { -1 } else { (cut as i64 - now as i64) / 1000 });
        }
        s.push('\n');
        s
    }
}
