//! Timers that end in a signal: alarm, setitimer, timer_create.
use super::{signal, Process, State, PROCS};
use crate::arch::pit;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// What a timer measures.
#[derive(Clone, Copy, PartialEq)]
pub enum Clock { Uptime, Wall, /// of the process
    Cpu }

/// setitimer(2): REAL, VIRTUAL, PROF. Others have the numbers of
/// timer_create, from 0.
pub const ITIMER: i32 = -1;

pub struct Timer {
    pub tgid: u32,
    pub id: i32,
    pub clock: Clock,
    /// 0: none (SIGEV_NONE)
    pub sig: u32,
    /// the thread that gets it, 0: the process
    pub tid: u32,
    pub value: u64,
    /// µs of its clock; 0 = not running
    pub next: u64,
    pub interval: u64,
    /// ran out this often while its signal was still pending; of the last one
    pub missed: u64,
    pub overrun: i32,
}

static TIMERS: Mutex<Vec<Timer>> = Mutex::new(Vec::new());
/// Uptime (µs) before which no timer runs out.
static NEXT: AtomicU64 = AtomicU64::new(u64::MAX);
const MAX: usize = 1024;

pub fn now(clock: Clock, tgid: u32) -> u64 {
    match clock { Clock::Uptime => pit::uptime_us(), Clock::Wall => crate::time::now_us(), Clock::Cpu => super::cpu_time(tgid).0 }
}

/// A timer of the current process changed: look at the next tick.
fn changed() { NEXT.store(0, Ordering::Relaxed); }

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

/// (left, interval) in µs; (0, _) not running.
pub fn get(tgid: u32, id: i32) -> Option<(u64, u64)> {
    let (clock, next, interval) = TIMERS.lock().iter().find(|t| t.tgid == tgid && t.id == id).map(|t| (t.clock, t.next, t.interval))?;
    Some((if next == 0 { 0 } else { next.saturating_sub(now(clock, tgid)).max(1) }, interval))
}

/// Start (`first` µs from now, 0: stop).
pub fn set(tgid: u32, id: i32, first: u64, interval: u64) -> bool {
    let Some(clock) = TIMERS.lock().iter().find(|t| t.tgid == tgid && t.id == id).map(|t| t.clock) else { return false };
    let at = if first == 0 { 0 } else { now(clock, tgid) + first };
    with(tgid, id, |t| { t.next = at; t.interval = interval; t.missed = 0; });
    true
}

/// The signal of a timer is delivered: how often it ran out since it was sent.
fn told(p: &Process, t: &Timer) -> bool { p.sig.queue.iter().any(|q| q.code == signal::SI_TIMER && q.f[0] as u32 as i32 == t.id && q.sig == t.sig) }

/// Uptime (ms) of the next one.
pub fn due() -> u64 { NEXT.load(Ordering::Relaxed) / 1000 }

/// Every clock tick of the first CPU.
pub fn tick() {
    let up = pit::uptime_us();
    if up < NEXT.load(Ordering::Relaxed) { return; }
    let (Some(mut g), Some(mut procs)) = (TIMERS.try_lock(), PROCS.try_lock()) else { return };
    let wall = crate::time::now_us();
    let mut next = u64::MAX;
    for t in g.iter_mut() {
        if t.next == 0 { continue; }
        let now = match t.clock {
            Clock::Uptime => up,
            Clock::Wall => wall,
            Clock::Cpu => procs.values().filter(|p| p.tgid == t.tgid).map(|p| p.cpu_us + p.dead_us).sum(),
        };
        if now >= t.next {
            let times = if t.interval == 0 { t.next = 0; 1 } else { let n = 1 + (now - t.next) / t.interval; t.next += n * t.interval; n };
            let to = if t.tid != 0 { t.tid } else { signal::receiver(&procs, t.tgid, t.sig) };
            if t.sig != 0 && procs.get(&to).is_some_and(|p| !matches!(p.state, State::Zombie(_))) {
                if t.id < 0 { signal::send_info(&mut procs, to, signal::Info::new(t.sig, signal::SI_KERNEL)); }
                else if procs.get(&to).is_some_and(|p| told(p, t)) { t.missed += times; }
                else {
                    t.overrun = (t.missed + times - 1).min(i32::MAX as u64) as i32;
                    t.missed = 0;
                    signal::send_info(&mut procs, to, signal::Info { sig: t.sig, errno: 0, code: signal::SI_TIMER, f: [t.id as u32 as u64 | (t.overrun as u64) << 32, t.value, 0, 0] });
                }
            }
        }
        if t.next != 0 {
            // (processor time and the wall clock do not run like the uptime)
            next = next.min(match t.clock { Clock::Uptime => t.next, Clock::Wall => up + (t.next - now).min(100_000), Clock::Cpu => up + 4_000 });
        }
    }
    NEXT.store(next, Ordering::Relaxed);
}
