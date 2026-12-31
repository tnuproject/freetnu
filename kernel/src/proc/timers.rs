//! Timers that end in a signal: alarm, setitimer, timer_create.
use super::{signal, Process, State, PROCS};
use crate::arch::pit;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

/// What a timer measures.
#[derive(Clone, Copy, PartialEq)]
pub enum Clock { Uptime, Wall, /// of the process
    Cpu, /// of one thread
    Task(u32) }

/// setitimer(2): REAL, VIRTUAL, PROF. Others have the numbers of
/// timer_create, from 0.
pub const ITIMER: i32 = -1;

/// RLIMIT_CPU: `value` is the hard limit in seconds.
const LIMIT: i32 = ITIMER - 3;

pub struct Timer {
    pub tgid: u32,
    pub id: i32,
    pub clock: Clock,
    /// CLOCK_BOOTTIME, not CLOCK_MONOTONIC
    pub boot: bool,
    /// 0: none (SIGEV_NONE)
    pub sig: u32,
    /// the thread that gets it, 0: the process
    pub tid: u32,
    pub value: u64,
    /// ns of `by`; 0 = not running
    pub next: u64,
    /// the clock it counts by: its own, or the uptime when it was started for
    /// a time from then on (that the wall clock is set does not concern it)
    pub by: Clock,
    pub interval: u64,
    /// ran out this often while its signal was still pending; of the last one
    pub missed: u64,
    pub overrun: i32,
}

static TIMERS: Mutex<Vec<Timer>> = Mutex::new(Vec::new());
/// Uptime (ns) before which no timer runs out, and the processor whose own
/// timer is set for that (alarm.rs).
static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);
static OWNER: AtomicUsize = AtomicUsize::new(0);
const MAX: usize = 1024;

pub fn now(clock: Clock, tgid: u32) -> u64 {
    match clock { Clock::Uptime => pit::uptime_ns(), Clock::Wall => crate::time::now_ns(), Clock::Cpu => super::cpu_ns(tgid), Clock::Task(t) => PROCS.lock().get(&t).map_or(0, |p| p.used()) }
}

/// A timer changed, or the wall clock did: look at them all, now or with the
/// next tick.
pub fn changed() { NEXT.store(0, Ordering::Relaxed); tick(); }

pub fn create(mut t: Timer) -> i64 {
    let mut g = TIMERS.lock();
    if g.iter().filter(|x| x.tgid == t.tgid).count() >= MAX { return -11; }
    if t.id >= 0 {
        let mut id = 0;
        while g.iter().any(|x| x.tgid == t.tgid && x.id == id) { id += 1; }
        t.id = id;
        if t.sig != 0 && t.value == u64::MAX { t.value = id as u64; } // no sigevent: the number
    }
    let id = t.id;
    g.push(t);
    id as i64
}

/// RLIMIT_CPU of a process is `soft` now: SIGXCPU then, and every second after
/// that; SIGKILL at `hard`.
pub fn cpu_limit(tgid: u32, soft: u64, hard: u64) {
    delete(tgid, LIMIT);
    if soft == u64::MAX && hard == u64::MAX { return; }
    create(Timer { tgid, id: LIMIT, clock: Clock::Cpu, boot: false, sig: 24, tid: 0, value: hard, next: 0, by: Clock::Cpu, interval: 0, missed: 0, overrun: 0 });
    set(tgid, LIMIT, soft.min(hard).clamp(1, u64::MAX / 4_000_000_000) * 1_000_000_000, 1_000_000_000, true);
}

pub fn delete(tgid: u32, id: i32) -> bool {
    let mut g = TIMERS.lock();
    let n = g.len();
    g.retain(|t| t.tgid != tgid || t.id != id);
    g.len() != n
}

/// The process ends, or (`exec`) becomes another program, which keeps those
/// of setitimer.
pub fn forget(tgid: u32, exec: bool) { TIMERS.lock().retain(|t| t.tgid != tgid || exec && t.id < 0); }

pub fn with<R>(tgid: u32, id: i32, f: impl FnOnce(&mut Timer) -> R) -> Option<R> {
    let r = TIMERS.lock().iter_mut().find(|t| t.tgid == tgid && t.id == id).map(f);
    changed();
    r
}

/// (left, interval) in ns; (0, _) not running.
pub fn get(tgid: u32, id: i32) -> Option<(u64, u64)> {
    let (clock, next, interval) = TIMERS.lock().iter().find(|t| t.tgid == tgid && t.id == id).map(|t| (t.by, t.next, t.interval))?;
    Some((if next == 0 { 0 } else { next.saturating_sub(now(clock, tgid)).max(1) }, interval))
}

/// Start: `first` ns from now, or at that time of its clock (`abs`; one that is
/// over runs out at once). 0: stop.
pub fn set(tgid: u32, id: i32, first: u64, interval: u64, abs: bool) -> bool {
    let Some(clock) = TIMERS.lock().iter().find(|t| t.tgid == tgid && t.id == id).map(|t| t.clock) else { return false };
    let by = if !abs && clock == Clock::Wall { Clock::Uptime } else { clock };
    let boot = with(tgid, id, |t| t.boot).unwrap_or(false);
    let first = if first != 0 && abs && by == Clock::Uptime { super::ns::time_real(first, boot).saturating_sub(if boot { crate::time::slept_us() * 1000 } else { 0 }).max(1) } else { first };
    let at = if first == 0 { 0 } else if abs { first } else { now(by, tgid) + first };
    with(tgid, id, |t| { t.next = at; t.by = by; t.interval = interval; t.missed = 0; });
    true
}

/// The signal of a timer is delivered: how often it ran out since it was sent.
fn told(p: &Process, t: &Timer) -> bool { p.sig.queue.iter().any(|q| q.code == signal::SI_TIMER && q.f[0] as u32 as i32 == t.id && q.sig == t.sig) }

/// A signal of a timer is taken: how often it ran out more than once until now
/// is what the program is told from here on.
pub fn taken(tgid: u32, i: &mut signal::Info) {
    if i.code != signal::SI_TIMER { return; }
    let id = i.f[0] as u32 as i32;
    if let Some(t) = TIMERS.lock().iter_mut().find(|t| t.tgid == tgid && t.id == id) {
        let n = ((i.f[0] >> 32) + core::mem::take(&mut t.missed)).min(i32::MAX as u64);
        t.overrun = n as i32;
        i.f[0] = id as u32 as u64 | n << 32;
    }
}

/// When this processor's timer has to interrupt for one of them (uptime).
pub fn due_here() -> u64 { if OWNER.load(Ordering::Relaxed) == crate::arch::smp::id() { NEXT.load(Ordering::Relaxed) } else { u64::MAX } }

/// From the interrupts of the timers: does one run out?
pub fn tick() {
    let up = pit::uptime_ns();
    if up < NEXT.load(Ordering::Relaxed) { return; }
    let (Some(mut g), Some(mut procs)) = (TIMERS.try_lock(), crate::swift::patient(&PROCS)) else { return };
    let wall = crate::time::now_ns();
    let cpus = crate::arch::smp::count() as u64;
    let mut next = u64::MAX;
    // (a process that ends forgets its timers: not while they are looked at)
    let mut kills = Vec::new();
    for t in g.iter_mut() {
        if t.next == 0 { continue; }
        let now = match t.by {
            Clock::Uptime => up,
            Clock::Wall => wall,
            Clock::Cpu => super::cpu_of(&procs, t.tgid),
            Clock::Task(p) => procs.get(&p).map_or(0, |p| p.used()),
        };
        if now >= t.next {
            let times = if t.interval == 0 { t.next = 0; 1 } else { let n = 1 + (now - t.next) / t.interval; t.next += n * t.interval; n };
            let to = if t.tid != 0 { t.tid } else { signal::receiver(&procs, t.tgid, t.sig) };
            if t.sig != 0 && procs.get(&to).is_some_and(|p| !matches!(p.state, State::Zombie(_))) {
                if t.sig == signal::SIGKILL || t.id == LIMIT && now / 1_000_000_000 >= t.value { kills.push(to); }
                else if t.id < 0 { signal::send_info(&mut procs, to, signal::Info::new(t.sig, signal::SI_KERNEL)); }
                else if procs.get(&to).is_some_and(|p| told(p, t)) { t.missed += times; }
                else {
                    let over = (t.missed + times - 1).min(i32::MAX as u64);
                    t.missed = 0;
                    signal::send_info(&mut procs, to, signal::Info { sig: t.sig, errno: 0, code: signal::SI_TIMER, f: [t.id as u32 as u64 | over << 32, t.value, 0, 0] });
                }
            }
        }
        if t.next != 0 {
            // (the wall clock may run a little faster than the uptime: a while
            // before it a second look. Processor time passes as fast as there
            // are processors, or not at all)
            let left = t.next - now;
            next = next.min(match t.by { Clock::Uptime => t.next, Clock::Wall => up + if left > 10_000_000 { left - left / 1000 } else { left }, Clock::Cpu => up + (left / cpus).max(1_000_000), Clock::Task(_) => up + left.max(1_000_000) });
        }
    }
    OWNER.store(crate::arch::smp::id(), Ordering::Relaxed);
    NEXT.store(next, Ordering::Relaxed);
    drop(g);
    for to in kills { signal::send_info(&mut procs, to, signal::Info::new(signal::SIGKILL, signal::SI_KERNEL)); }
    drop(procs);
    super::alarm::rearm(false);
}
