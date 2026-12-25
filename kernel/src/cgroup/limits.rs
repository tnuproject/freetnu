//! What a control group may use: memory, processor time, processors, and
//! whether its tasks run at all (cgroup.freeze).
//!
//! The scheduler and the page faults ask often, so what counts for a group
//! together with those above it is kept in plain numbers per group.
use super::*;
use core::sync::atomic::AtomicU32;

pub const FREEZE: u16 = 15;
pub const MEM: u16 = 16; pub const MEM_MAX: u16 = 17; pub const MEM_HIGH: u16 = 18; pub const MEM_LOW: u16 = 19; pub const MEM_MIN: u16 = 20; pub const MEM_PEAK: u16 = 21;
pub const MEM_EVENTS: u16 = 22; pub const MEM_STAT: u16 = 23; pub const OOM_GROUP: u16 = 24; pub const SWAP: u16 = 25; pub const SWAP_MAX: u16 = 26;
pub const CPU_MAX: u16 = 27; pub const CPU_WEIGHT: u16 = 28; pub const CPU_NICE: u16 = 29;
pub const CPUS: u16 = 30; pub const CPUS_NOW: u16 = 31; pub const NODES: u16 = 32; pub const NODES_NOW: u16 = 33;
pub const FILES: [(&str, u16, u32, bool); 19] = [("cgroup.freeze", FREEZE, 0o644, false), ("memory.current", MEM, 0o444, false), ("memory.max", MEM_MAX, 0o644, false), ("memory.high", MEM_HIGH, 0o644, false),
    ("memory.low", MEM_LOW, 0o644, false), ("memory.min", MEM_MIN, 0o644, false), ("memory.peak", MEM_PEAK, 0o444, false), ("memory.events", MEM_EVENTS, 0o444, false), ("memory.stat", MEM_STAT, 0o444, true),
    ("memory.oom.group", OOM_GROUP, 0o644, false), ("memory.swap.current", SWAP, 0o444, false), ("memory.swap.max", SWAP_MAX, 0o644, false), ("cpu.max", CPU_MAX, 0o644, false), ("cpu.weight", CPU_WEIGHT, 0o644, false),
    ("cpu.weight.nice", CPU_NICE, 0o644, false), ("cpuset.cpus", CPUS, 0o644, false), ("cpuset.cpus.effective", CPUS_NOW, 0o444, true), ("cpuset.mems", NODES, 0o644, false), ("cpuset.mems.effective", NODES_NOW, 0o444, true)];

/// The controllers, in the order of the bits of `Group::gives`.
pub const NAMES: [&str; 4] = ["cpuset", "cpu", "memory", "pids"];
pub fn names(set: u8) -> String { let v: Vec<&str> = NAMES.iter().enumerate().filter(|(i, _)| set >> i & 1 != 0).map(|x| *x.1).collect(); v.join(" ") }

/// Memory in bytes; `None`: no limit. Times in microseconds.
pub struct Limits {
    frozen: bool,
    max: Option<u64>, high: Option<u64>, low: u64, min: u64, swap: Option<u64>,
    /// counted at the last look, and what was handed out since
    seen: u64, fresh: u64, peak: u64,
    maxed: u32, killed: u32, together: bool,
    quota: Option<u64>, period: u64, start: u64, used: u64, periods: u64, throttled: u64, lost: u64,
    weight: u32, cpus: u64,
}
impl Limits { pub const fn new() -> Limits { Limits { frozen: false, max: None, high: None, low: 0, min: 0, swap: None, seen: 0, fresh: 0, peak: 0, maxed: 0, killed: 0, together: false, quota: None, period: 100_000, start: 0, used: 0, periods: 0, throttled: 0, lost: 0, weight: 100, cpus: 0 } } }

/// By group: until when its tasks do not run (uptime in ms; all ones: frozen),
/// the processors they may use, their share in percent.
static HOLD: [AtomicU64; MOST] = [const { AtomicU64::new(0) }; MOST];
static MAY: [AtomicU64; MOST] = [const { AtomicU64::new(!0) }; MOST];
static SHARE: [AtomicU32; MOST] = [const { AtomicU32::new(100) }; MOST];
/// Is there any group with such a limit?
static HELD: AtomicBool = AtomicBool::new(false);
static QUOTAS: AtomicBool = AtomicBool::new(false);
static MEMORY: AtomicBool = AtomicBool::new(false);
/// Pages handed to programs that nobody was charged for yet.
static PAGES: AtomicU32 = AtomicU32::new(0);

/// Must it wait for its group? One that is to end does not.
pub fn held(p: &Process) -> bool {
    if p.cgroup == 0 || !HELD.load(Relaxed) || p.kill.is_some() || p.sig.pending & 1 << 8 != 0 { return false; }
    let h = HOLD[p.cgroup as usize].load(Relaxed);
    h != 0 && (h == !0 || crate::arch::pit::uptime_ms() < h)
}
/// When it may go on, if that is known.
pub fn until(p: &Process) -> Option<u64> { Some(HOLD[p.cgroup as usize].load(Relaxed)).filter(|h| *h != 0 && *h != !0) }
/// The processors a task may run on.
pub fn cpus(p: &Process) -> u64 { if p.cgroup == 0 { return p.cpus; } let m = p.cpus & MAY[p.cgroup as usize].load(Relaxed); if m == 0 { p.cpus } else { m } }
pub fn share(p: &Process) -> u32 { if p.cgroup == 0 { 100 } else { SHARE[p.cgroup as usize].load(Relaxed) } }

/// Groups were made, removed or changed: what counts for each of them.
pub fn apply(gs: &[Option<Group>]) {
    let (mut any, mut quotas, mut memory) = (false, false, false);
    for i in 1..gs.len() {
        let (mut hold, mut may, mut share, mut up) = (0u64, !0u64, 100u64, i as u16);
        while up != 0 {
            let Some(Some(g)) = gs.get(up as usize) else { break };
            if g.l.frozen { hold = !0; }
            if g.l.cpus != 0 { may &= g.l.cpus; }
            share = (share * g.l.weight as u64 / 100).clamp(1, 100_000);
            quotas |= g.l.quota.is_some();
            memory |= g.l.max.is_some();
            up = g.parent;
        }
        let was = HOLD[i].load(Relaxed);
        if hold == 0 && was != !0 && gs[i].is_some() { hold = was; }
        any |= hold != 0;
        HOLD[i].store(hold, Relaxed);
        MAY[i].store(if may == 0 { !0 } else { may }, Relaxed);
        SHARE[i].store(share as u32, Relaxed);
    }
    HELD.store(any || quotas, Relaxed);
    QUOTAS.store(quotas, Relaxed);
    MEMORY.store(memory, Relaxed);
    crate::proc::runq::mark_all();
}

/// A task of group `id` has run for `us` (PROCS is locked).
pub fn ran(id: u16, us: u64) {
    if id == 0 || !QUOTAS.load(Relaxed) { return; }
    let now = crate::arch::pit::uptime_us();
    let mut gs = GROUPS.lock();
    let mut up = id;
    while up != 0 {
        let Some(Some(g)) = gs.get_mut(up as usize) else { return };
        let parent = g.parent;
        let l = &mut g.l;
        let mut stop = 0;
        if let Some(q) = l.quota {
            l.turn(now, q);
            l.used += us;
            if l.used >= q {
                let to = l.start + l.used / q * l.period;
                l.throttled += 1;
                l.lost += to.saturating_sub(now);
                stop = to.div_ceil(1000);
            }
        }
        if stop != 0 { for i in 0..gs.len() { if gs[i].is_some() && within(&gs, i as u16, up) { HOLD[i].fetch_max(stop, Relaxed); } } }
        up = parent;
    }
}
impl Limits {
    fn turn(&mut self, now: u64, q: u64) {
        let k = now.saturating_sub(self.start) / self.period;
        if k == 0 { return; }
        self.periods += if self.used != 0 { 1 } else { 0 };
        self.used = self.used.saturating_sub(q.saturating_mul(k));
        self.start += k * self.period;
    }
}
/// Has the task that runs, for `us` now, used up what its group has?
pub fn over(id: u16, us: u64) -> bool {
    if id == 0 || !QUOTAS.load(Relaxed) { return false; }
    let now = crate::arch::pit::uptime_us();
    let gs = GROUPS.lock();
    let mut up = id;
    while up != 0 {
        let Some(Some(g)) = gs.get(up as usize) else { return false };
        if let Some(q) = g.l.quota { let k = now.saturating_sub(g.l.start) / g.l.period; if g.l.used.saturating_sub(q.saturating_mul(k)) + us >= q { return true; } }
        up = g.parent;
    }
    false
}

/// A page went to the program that runs.
pub fn page() { if MEMORY.load(Relaxed) { PAGES.fetch_add(1, Relaxed); } }

/// Charge for the pages, with no locks held: a group that has too many loses
/// its largest program.
pub fn charge() {
    if !MEMORY.load(Relaxed) || PAGES.load(Relaxed) == 0 { return; }
    let n = PAGES.swap(0, Relaxed) as u64 * 4096;
    let mut up = proc::with_current(|p| p.cgroup);
    while up != 0 {
        let look = {
            let mut gs = GROUPS.lock();
            let Some(Some(g)) = gs.get_mut(up as usize) else { return };
            g.l.fresh += n;
            (g.l.max.is_some_and(|m| g.l.seen + g.l.fresh > m), g.parent)
        };
        if look.0 { full(up); }
        up = look.1;
    }
}

/// Is group `id` really above its limit? Then somebody ends.
fn full(id: u16) {
    let now = usage(id).0;
    let dir = {
        let mut gs = GROUPS.lock();
        let Some(Some(g)) = gs.get_mut(id as usize) else { return };
        (g.l.seen, g.l.fresh, g.l.peak) = (now, 0, g.l.peak.max(now));
        if g.l.max.is_none_or(|m| now <= m) { return; }
        g.l.maxed += 1;
        g.dir.clone()
    };
    let (in_it, all) = (inside(id), GROUPS.lock().get(id as usize).is_some_and(|g| g.as_ref().is_some_and(|g| g.l.together)));
    let Some(ended) = proc::kill_largest_of(Some(&in_it)) else { return };
    if !ended { return; } // (one is on its way out)
    if all { end_all(id); }
    if let Some(Some(g)) = GROUPS.lock().get_mut(id as usize) { g.l.killed += 1; }
    told(&dir, "memory.events");
}

/// Bytes in memory and in swap; a page several programs use counts in parts.
fn usage(id: u16) -> (u64, u64) {
    let i = inside(id);
    let mut spaces: Vec<Arc<crate::mm::paging::AddressSpace>> = Vec::new();
    for p in PROCS.lock().values().filter(|p| !matches!(p.state, State::Zombie(_)) && i.get(p.cgroup as usize) == Some(&true)) {
        if let Some(s) = &p.space { if !spaces.iter().any(|x| Arc::ptr_eq(x, s)) { spaces.push(s.clone()); } }
    }
    spaces.iter().map(|s| s.charged()).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1))
}

fn told(dir: &Arc<Node>, name: &str) {
    crate::fs::anonfd::notify(dir.ino, name, crate::fs::anonfd::IN_MODIFY);
    let file = match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None };
    if let Some(f) = file { crate::fs::anonfd::notify(f.ino, "", crate::fs::anonfd::IN_MODIFY); }
}

pub fn frozen(id: u16) -> bool { HOLD[id as usize].load(Relaxed) == !0 }

fn list(m: u64) -> String {
    let mut s = String::new();
    let mut i = 0;
    while i < 64 {
        if m >> i & 1 == 0 { i += 1; continue; }
        let from = i;
        while i < 64 && m >> i & 1 != 0 { i += 1; }
        if !s.is_empty() { s.push(','); }
        let _ = if i - from == 1 { write!(s, "{}", from) } else { write!(s, "{}-{}", from, i - 1) };
    }
    s
}
fn unlist(t: &str) -> Option<u64> {
    let mut m = 0u64;
    for w in t.split(',').map(|w| w.trim()).filter(|w| !w.is_empty()) {
        let (a, b) = match w.split_once('-') { Some((a, b)) => (a.parse::<u32>().ok()?, b.parse::<u32>().ok()?), None => { let a = w.parse().ok()?; (a, a) } };
        if a > b || b > 63 { return None; }
        for i in a..=b { m |= 1 << i; }
    }
    Some(m)
}
fn online() -> u64 { let n = crate::arch::smp::count(); if n >= 64 { !0 } else { (1 << n) - 1 } }

/// A size: bytes, or with K, M, G; `max`.
fn size(t: &str) -> Option<Option<u64>> {
    if t == "max" { return Some(None); }
    let (n, by) = match t.as_bytes().last()? { b'k' | b'K' => (&t[..t.len() - 1], 10), b'm' | b'M' => (&t[..t.len() - 1], 20), b'g' | b'G' => (&t[..t.len() - 1], 30), _ => (t, 0) };
    Some(Some(n.parse::<u64>().ok()?.checked_mul(1 << by)? & !4095))
}

/// The share of a program with this `nice` value.
const NICE: [u32; 40] = [8867, 7008, 5479, 4256, 3390, 2616, 2090, 1690, 1337, 1041, 826, 656, 515, 415, 329, 253, 205, 165, 134, 107, 100, 81, 64, 51, 40, 33, 26, 21, 16, 13, 10, 8, 7, 5, 4, 3, 3, 2, 2, 1];

pub fn read(id: u16, file: u16, s: &mut String) {
    let max = |s: &mut String, v: Option<u64>| { let _ = match v { Some(v) => writeln!(s, "{}", v), None => writeln!(s, "max") }; };
    if matches!(file, MEM | MEM_PEAK | MEM_STAT | SWAP) {
        let (now, away) = usage(id);
        let mut gs = GROUPS.lock();
        let Some(Some(g)) = gs.get_mut(id as usize) else { return };
        (g.l.seen, g.l.fresh, g.l.peak) = (now, 0, g.l.peak.max(now));
        let _ = match file {
            MEM => writeln!(s, "{}", now), MEM_PEAK => writeln!(s, "{}", g.l.peak), SWAP => writeln!(s, "{}", away),
            _ => writeln!(s, "anon {}\nfile 0\nkernel 0\nkernel_stack 0\npagetables 0\nsock 0\nshmem 0\nfile_mapped 0\nfile_dirty 0\nfile_writeback 0\nswapcached 0\ninactive_anon 0\nactive_anon {}\ninactive_file 0\nactive_file 0\nunevictable 0\nslab_reclaimable 0\nslab_unreclaimable 0\nslab 0", now, now),
        };
        return;
    }
    let gs = GROUPS.lock();
    let Some(Some(g)) = gs.get(id as usize) else { return };
    let l = &g.l;
    match file {
        FREEZE => { let _ = writeln!(s, "{}", l.frozen as u8); }
        MEM_MAX => max(s, l.max), MEM_HIGH => max(s, l.high), SWAP_MAX => max(s, l.swap),
        MEM_LOW => { let _ = writeln!(s, "{}", l.low); }
        MEM_MIN => { let _ = writeln!(s, "{}", l.min); }
        MEM_EVENTS => { let _ = write!(s, "low 0\nhigh 0\nmax {}\noom {}\noom_kill {}\noom_group_kill {}\n", l.maxed, l.maxed, l.killed, if l.together { l.killed } else { 0 }); }
        OOM_GROUP => { let _ = writeln!(s, "{}", l.together as u8); }
        CPU_MAX => { let _ = match l.quota { Some(q) => writeln!(s, "{} {}", q, l.period), None => writeln!(s, "max {}", l.period) }; }
        CPU_WEIGHT => { let _ = writeln!(s, "{}", l.weight); }
        CPU_NICE => { let i = (0..40).min_by_key(|i| NICE[*i].abs_diff(l.weight)).unwrap_or(20); let _ = writeln!(s, "{}", i as i32 - 20); }
        CPUS => { let _ = writeln!(s, "{}", list(l.cpus)); }
        CPUS_NOW => { let _ = writeln!(s, "{}", list(if id == 0 { online() } else { MAY[id as usize].load(Relaxed) & online() })); }
        NODES => s.push('\n'),
        NODES_NOW => s.push_str("0\n"),
        _ => {}
    }
}
/// The rest of cpu.stat.
pub fn stat(id: u16, s: &mut String) { if let Some(Some(g)) = GROUPS.lock().get(id as usize) { let _ = write!(s, "nr_periods {}\nnr_throttled {}\nthrottled_usec {}\n", g.l.periods, g.l.throttled, g.l.lost); } }

pub fn write(id: u16, file: u16, t: &str) -> Result<(), i64> {
    const EINVAL: i64 = -22;
    if file == NODES { return if t.is_empty() || t == "0" { Ok(()) } else { Err(EINVAL) }; }
    let (dir, froze, mut look) = {
        let mut gs = GROUPS.lock();
        let Some(Some(g)) = gs.get_mut(id as usize) else { return Err(-19) };
        let l = &mut g.l;
        let mut look = false;
        let mut froze = false;
        match file {
            FREEZE => { let v = match t { "0" => false, "1" => true, _ => return Err(EINVAL) }; froze = v != l.frozen; l.frozen = v; }
            MEM_MAX => { l.max = size(t).ok_or(EINVAL)?; (l.seen, l.fresh) = (0, 0); look = l.max.is_some(); }
            MEM_HIGH => l.high = size(t).ok_or(EINVAL)?,
            SWAP_MAX => l.swap = size(t).ok_or(EINVAL)?,
            MEM_LOW => l.low = size(t).ok_or(EINVAL)?.unwrap_or(!4095),
            MEM_MIN => l.min = size(t).ok_or(EINVAL)?.unwrap_or(!4095),
            OOM_GROUP => l.together = match t { "0" => false, "1" => true, _ => return Err(EINVAL) },
            CPU_MAX => {
                let mut w = t.split_whitespace();
                let q = match w.next().ok_or(EINVAL)? { "max" => None, q => Some(q.parse::<u64>().ok().filter(|q| *q >= 1000).ok_or(EINVAL)?) };
                if let Some(p) = w.next() { l.period = p.parse::<u64>().ok().filter(|p| (1000..=1_000_000).contains(p)).ok_or(EINVAL)?; }
                (l.quota, l.used, l.start) = (q, 0, crate::arch::pit::uptime_us());
            }
            CPU_WEIGHT => l.weight = t.parse::<u32>().ok().filter(|w| (1..=10000).contains(w)).ok_or(EINVAL)?,
            CPU_NICE => l.weight = NICE[(t.parse::<i32>().ok().filter(|n| (-20..20).contains(n)).ok_or(EINVAL)? + 20) as usize],
            CPUS => { let m = unlist(t).ok_or(EINVAL)?; if m != 0 && m & online() == 0 { return Err(EINVAL); } l.cpus = m; }
            _ => return Err(EINVAL),
        }
        let dir = g.dir.clone();
        apply(&gs);
        (dir, froze, look)
    };
    if froze { told(&dir, "cgroup.events"); }
    // the ones it has may be too many already
    if core::mem::take(&mut look) { full(id); }
    Ok(())
}
