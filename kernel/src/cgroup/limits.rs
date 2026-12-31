//! What a control group may use: memory, processor time, processors, and
//! whether its tasks run at all (cgroup.freeze).
//!
//! The scheduler and the page faults ask often, so what counts for a group
//! together with those above it is kept in plain numbers per group.
use super::*;
use core::sync::atomic::{AtomicI64, AtomicU32};

pub const FREEZE: u16 = 15;
pub const MEM: u16 = 16; pub const MEM_MAX: u16 = 17; pub const MEM_HIGH: u16 = 18; pub const MEM_LOW: u16 = 19; pub const MEM_MIN: u16 = 20; pub const MEM_PEAK: u16 = 21;
pub const MEM_EVENTS: u16 = 22; pub const MEM_STAT: u16 = 23; pub const OOM_GROUP: u16 = 24; pub const SWAP: u16 = 25; pub const SWAP_MAX: u16 = 26;
pub const CPU_MAX: u16 = 27; pub const CPU_WEIGHT: u16 = 28; pub const CPU_NICE: u16 = 29;
pub const CPUS: u16 = 30; pub const CPUS_NOW: u16 = 31; pub const NODES: u16 = 32; pub const NODES_NOW: u16 = 33;
pub const IO_MAX: u16 = 34; pub const IO_STAT: u16 = 35;
pub const FILES: [(&str, u16, u32, bool); 21] = [("io.max", IO_MAX, 0o644, false), ("io.stat", IO_STAT, 0o444, true), ("cgroup.freeze", FREEZE, 0o644, false), ("memory.current", MEM, 0o444, false), ("memory.max", MEM_MAX, 0o644, false), ("memory.high", MEM_HIGH, 0o644, false),
    ("memory.low", MEM_LOW, 0o644, false), ("memory.min", MEM_MIN, 0o644, false), ("memory.peak", MEM_PEAK, 0o444, false), ("memory.events", MEM_EVENTS, 0o444, false), ("memory.stat", MEM_STAT, 0o444, true),
    ("memory.oom.group", OOM_GROUP, 0o644, false), ("memory.swap.current", SWAP, 0o444, false), ("memory.swap.max", SWAP_MAX, 0o644, false), ("cpu.max", CPU_MAX, 0o644, false), ("cpu.weight", CPU_WEIGHT, 0o644, false),
    ("cpu.weight.nice", CPU_NICE, 0o644, false), ("cpuset.cpus", CPUS, 0o644, false), ("cpuset.cpus.effective", CPUS_NOW, 0o444, true), ("cpuset.mems", NODES, 0o644, false), ("cpuset.mems.effective", NODES_NOW, 0o444, true)];

/// The controllers, in the order of the bits of `Group::gives`.
pub const NAMES: [&str; 5] = ["cpuset", "cpu", "memory", "pids", "io"];
pub const ALL: u8 = 0x1f;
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
    slowed: u32,
    /// by the number of the disk
    io: BTreeMap<u64, Io>,
}
/// What went to and from a disk, and how much may in a second (0: no limit).
#[derive(Default)]
struct Io { bytes: [u64; 2], times: [u64; 2], bps: [u64; 2], iops: [u64; 2], /** when that is paid for (uptime in us) */ until: [u64; 2] }
impl Limits { pub const fn new() -> Limits { Limits { frozen: false, max: None, high: None, low: 0, min: 0, swap: None, seen: 0, fresh: 0, peak: 0, maxed: 0, killed: 0, together: false, quota: None, period: 100_000, start: 0, used: 0, periods: 0, throttled: 0, lost: 0, weight: 100, cpus: 0, slowed: 0, io: BTreeMap::new() } } }

/// By group: until when its tasks do not run (uptime in ns; all ones: frozen),
/// the processors they may use, their share in percent.
static HOLD: [AtomicU64; MOST] = [const { AtomicU64::new(0) }; MOST];
static MAY: [AtomicU64; MOST] = [const { AtomicU64::new(!0) }; MOST];
static SHARE: [AtomicU32; MOST] = [const { AtomicU32::new(100) }; MOST];
/// Is there any group with such a limit?
static HELD: AtomicBool = AtomicBool::new(false);
static QUOTAS: AtomicBool = AtomicBool::new(false);
static MEMORY: AtomicBool = AtomicBool::new(false);
static IOS: AtomicBool = AtomicBool::new(false);
/// Pages handed to programs that nobody was charged for yet.
static PAGES: AtomicU32 = AtomicU32::new(0);

/// Must it wait for its group? One that is to end does not.
pub fn held(p: &Process) -> bool {
    if p.cgroup == 0 || !HELD.load(Relaxed) || p.kill.is_some() || p.sig.pending & 1 << 8 != 0 { return false; }
    let h = HOLD[p.cgroup as usize].load(Relaxed);
    h != 0 && (h == !0 || crate::arch::pit::uptime_ns() < h)
}
/// When it may go on, if that is known.
pub fn until(p: &Process) -> Option<u64> { Some(HOLD[p.cgroup as usize].load(Relaxed)).filter(|h| *h != 0 && *h != !0) }
/// The processors a task may run on.
pub fn cpus(p: &Process) -> u64 { if p.cgroup == 0 { return p.cpus; } let m = p.cpus & MAY[p.cgroup as usize].load(Relaxed); if m == 0 { p.cpus } else { m } }
pub fn share(p: &Process) -> u32 { if p.cgroup == 0 { 100 } else { SHARE[p.cgroup as usize].load(Relaxed) } }

/// Groups were made, removed or changed: what counts for each of them.
pub fn apply(gs: &[Option<Group>]) {
    let (mut any, mut quotas, mut memory, mut ios) = (false, false, false, false);
    for i in 1..gs.len() {
        let (mut hold, mut may, mut share, mut up) = (0u64, !0u64, 100u64, i as u16);
        while up != 0 {
            let Some(Some(g)) = gs.get(up as usize) else { break };
            if g.l.frozen { hold = !0; }
            if g.l.cpus != 0 { may &= g.l.cpus; }
            // (one that belongs to somebody else than the group above it gets
            // no more than the others there)
            let own = |g: &Group| g.dir.inner.lock().uid;
            let guest = own(g) != 0 && gs.get(g.parent as usize).and_then(|p| p.as_ref()).is_some_and(|p| own(p) != own(g));
            share = (share * if guest { g.l.weight.min(100) } else { g.l.weight } as u64 / 100).clamp(1, 100_000);
            quotas |= g.l.quota.is_some();
            memory |= g.l.max.is_some() || g.l.high.is_some();
            ios |= g.l.io.values().any(|i| i.limited());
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
    IOS.store(ios, Relaxed);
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
                stop = to * 1000;
            }
        }
        if stop != 0 { for i in 0..gs.len() { if gs[i].is_some() && within(&gs, i as u16, up) { HOLD[i].fetch_max(stop, Relaxed); } } }
        up = parent;
    }
}
impl Limits {
    /// Where it begins to matter.
    fn most(&self) -> Option<u64> { match (self.max, self.high) { (Some(a), Some(b)) => Some(a.min(b)), (a, b) => a.or(b) } }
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

/// Is there a group whose memory is counted?
pub fn watches_memory() -> bool { MEMORY.load(Relaxed) }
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
            (g.l.most().is_some_and(|m| g.l.seen + g.l.fresh > m), g.parent)
        };
        if look.0 { full(up); }
        up = look.1;
    }
}

/// Is group `id` really above its limit? Then the file data goes that is on
/// the disk too, and if that is not enough, somebody ends.
fn full(id: u16) {
    let mut u = usage(id);
    let (most, sure) = match GROUPS.lock().get(id as usize) { Some(Some(g)) => match g.l.most() { Some(m) => (m, g.l.max), None => return }, _ => return };
    if u.now() > most && u.file != 0 {
        let who = payers(id);
        // (some more than asked for: this is not for every page)
        let want = (u.now() - most + (most / 16).min(8 << 20)).div_ceil(4096) as usize;
        let mut got = crate::fs::diskroot::reclaim_of(&who, want, false);
        if (got as u64) < (u.now() - most) / 4096 && crate::kthread::can_sleep() { got += crate::fs::diskroot::reclaim_of(&who, want - got, true); }
        if got != 0 { u = usage(id); }
    }
    if sure.is_none_or(|m| u.now() <= m) {
        let slow = {
            let mut gs = GROUPS.lock();
            let Some(Some(g)) = gs.get_mut(id as usize) else { return };
            (g.l.seen, g.l.fresh, g.l.peak) = (u.now(), 0, g.l.peak.max(u.now()));
            let slow = u.now() > most;
            if slow { g.l.slowed += 1; }
            slow
        };
        // above `memory.high`: it goes on, but slowly
        if slow && crate::kthread::can_sleep() { for _ in 0..10 { crate::drivers::block::nap(); } }
        return;
    }
    // what is still to be written goes when the disk has it
    let now = u.now() - u.file;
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
fn usage(id: u16) -> Usage {
    let i = inside(id);
    let limit = GROUPS.lock().get(id as usize).and_then(|g| g.as_ref()).and_then(|g| g.l.swap);
    let (mut file, mut shm) = (0, 0);
    for d in payers(id) { file += d.file.load(Relaxed).max(0) as u64 * 4096; shm += d.shm.load(Relaxed).max(0) as u64 * 4096; }
    let mut spaces: Vec<Arc<crate::mm::paging::AddressSpace>> = Vec::new();
    for p in PROCS.lock().values().filter(|p| !matches!(p.state, State::Zombie(_)) && i.get(p.cgroup as usize) == Some(&true)) {
        if let Some(s) = &p.space { if !spaces.iter().any(|x| Arc::ptr_eq(x, s)) { spaces.push(s.clone()); } }
    }
    let (anon, away) = spaces.iter().map(|s| s.charged()).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
    Usage { anon, away, file, shm, much: limit.map_or(0, |l| away.saturating_sub(l)) }
}
/// Bytes. `much`: more in swap than is allowed there, which counts as memory.
struct Usage { anon: u64, away: u64, file: u64, shm: u64, much: u64 }
impl Usage { fn now(&self) -> u64 { self.anon + self.file + self.shm + self.much } }
fn payers(id: u16) -> Vec<Arc<Data>> { let gs = GROUPS.lock(); (0..gs.len()).filter(|i| within(&gs, *i as u16, id)).filter_map(|i| gs[i].as_ref()).map(|g| g.data.clone()).collect() }

/// Pages of files on disks, and of files in memory and shared memory, that a
/// group pays for. When the group is gone, the one above it does.
#[derive(Default)]
pub struct Data { file: AtomicI64, shm: AtomicI64, to: Mutex<Option<Option<Arc<Data>>>> }
impl Data {
    pub fn add(&self, file: bool, n: i64) {
        let to = self.to.lock().clone();
        match to { None => { if file { &self.file } else { &self.shm }.fetch_add(n, Relaxed); if n > 0 { for _ in 0..n { page(); } } } Some(Some(t)) => t.add(file, n), Some(None) => {} }
    }
    /// Who really pays (nobody: the top group).
    pub fn now(self: &Arc<Data>) -> Option<Arc<Data>> { let to = self.to.lock().clone(); match to { None => Some(self.clone()), Some(Some(t)) => t.now(), Some(None) => None } }
    pub fn move_to(&self, to: Option<Arc<Data>>) {
        if let Some(t) = &to { t.file.fetch_add(self.file.swap(0, Relaxed), Relaxed); t.shm.fetch_add(self.shm.swap(0, Relaxed), Relaxed); }
        *self.to.lock() = Some(to);
    }
}
/// Who pays for data the running program brings.
pub fn data() -> Option<Arc<Data>> {
    let id = crate::arch::smp::this().group;
    if id == 0 { return None; }
    GROUPS.lock().get(id as usize)?.as_ref().map(|g| g.data.clone())
}

// ------------------------------------------------------------ disks

impl Io { fn limited(&self) -> bool { self.bps != [0; 2] || self.iops != [0; 2] } }

/// The running program had `n` bytes read from block device `b`, or gave them
/// to a file there. What it may do in a second is seen to by `pay`.
pub fn io(b: usize, write: bool, n: u64) {
    let id = crate::arch::smp::this().group;
    if id == 0 { return; }
    let dev = crate::drivers::block::rdev(crate::drivers::block::whole(b));
    let (now, w) = (crate::arch::pit::uptime_us(), write as usize);
    let mut gs = GROUPS.lock();
    let mut up = id;
    while up != 0 {
        let Some(Some(g)) = gs.get_mut(up as usize) else { return };
        let i = g.l.io.entry(dev).or_default();
        i.bytes[w] += n;
        i.times[w] += 1;
        let t = |n: u64, a: u64| if a == 0 { 0 } else { n.saturating_mul(1_000_000) / a };
        if i.limited() { i.until[w] = i.until[w].max(now) + t(n, i.bps[w]).max(t(1, i.iops[w])); }
        up = g.parent;
    }
}

/// The program waits until its group may use the disk again. Nothing is held.
pub fn pay() {
    if !IOS.load(Relaxed) || crate::arch::smp::this().group == 0 || !crate::kthread::can_sleep() { return; }
    loop {
        if !proc::with_current(|p| matches!(p.state, State::Running) && p.kill.is_none() && p.sig.pending & 1 << 8 == 0) { return; }
        let mut until = 0;
        {
            let gs = GROUPS.lock();
            let mut up = proc::with_current(|p| p.cgroup);
            while up != 0 {
                let Some(Some(g)) = gs.get(up as usize) else { break };
                until = g.l.io.values().filter(|i| i.limited()).fold(until, |a, i| a.max(i.until[0]).max(i.until[1]));
                up = g.parent;
            }
        }
        // (a short time ahead is as good as none)
        let left = until.saturating_sub(crate::arch::pit::uptime_us()) / 1000;
        if left < 10 { return; }
        static ME: u8 = 0;
        crate::kthread::ksleep(&ME as *const u8 as usize, left.min(200), false);
    }
}

/// `MAJ:MIN rbps=N wbps=N riops=N wiops=N`, each a number or `max`.
fn io_max(l: &mut Limits, t: &str) -> Option<()> {
    let mut w = t.split_whitespace();
    let (a, b) = w.next()?.split_once(':')?;
    let b = crate::drivers::block::by_number(a.parse().ok()?, b.parse().ok()?)?;
    let i = l.io.entry(crate::drivers::block::rdev(crate::drivers::block::whole(b))).or_default();
    for x in w {
        let (k, v) = x.split_once('=')?;
        let v = if v == "max" { 0 } else { v.parse::<u64>().ok().filter(|v| *v != 0)? };
        match k { "rbps" => i.bps[0] = v, "wbps" => i.bps[1] = v, "riops" => i.iops[0] = v, "wiops" => i.iops[1] = v, _ => return None }
    }
    i.until = [0; 2];
    Some(())
}

fn told(dir: &Arc<Node>, name: &str) {
    let file = match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None };
    if let Some(f) = file { crate::fs::notify::attributes(&f, Some(dir), name, crate::fs::notify::MODIFY); }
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
        let u = usage(id);
        let (now, away) = (u.now(), u.away);
        let mut gs = GROUPS.lock();
        let Some(Some(g)) = gs.get_mut(id as usize) else { return };
        (g.l.seen, g.l.fresh, g.l.peak) = (now, 0, g.l.peak.max(now));
        let _ = match file {
            MEM => writeln!(s, "{}", now), MEM_PEAK => writeln!(s, "{}", g.l.peak), SWAP => writeln!(s, "{}", away),
            _ => writeln!(s, "anon {0}\nfile {1}\nkernel 0\nkernel_stack 0\npagetables 0\nsock 0\nshmem {2}\nfile_mapped 0\nfile_dirty 0\nfile_writeback 0\nswapcached 0\ninactive_anon {2}\nactive_anon {0}\ninactive_file {1}\nactive_file 0\nunevictable 0\nslab_reclaimable 0\nslab_unreclaimable 0\nslab 0", u.anon, u.file, u.shm),
        };
        return;
    }
    let gs = GROUPS.lock();
    let Some(Some(g)) = gs.get(id as usize) else { return };
    let l = &g.l;
    match file {
        FREEZE => { let _ = writeln!(s, "{}", l.frozen as u8); }
        IO_STAT => for (d, i) in &l.io { let _ = writeln!(s, "{}:{} rbytes={} wbytes={} rios={} wios={} dbytes=0 dios=0", crate::drivers::block::split(*d).0, crate::drivers::block::split(*d).1, i.bytes[0], i.bytes[1], i.times[0], i.times[1]); },
        IO_MAX => for (d, i) in l.io.iter().filter(|i| i.1.limited()) {
            let _ = write!(s, "{}:{}", crate::drivers::block::split(*d).0, crate::drivers::block::split(*d).1);
            for (k, v) in [("rbps", i.bps[0]), ("wbps", i.bps[1]), ("riops", i.iops[0]), ("wiops", i.iops[1])] { let _ = if v == 0 { write!(s, " {}=max", k) } else { write!(s, " {}={}", k, v) }; }
            s.push('\n');
        },
        MEM_MAX => max(s, l.max), MEM_HIGH => max(s, l.high), SWAP_MAX => max(s, l.swap),
        MEM_LOW => { let _ = writeln!(s, "{}", l.low); }
        MEM_MIN => { let _ = writeln!(s, "{}", l.min); }
        MEM_EVENTS => { let _ = write!(s, "low 0\nhigh {}\nmax {}\noom {}\noom_kill {}\noom_group_kill {}\n", l.slowed, l.maxed, l.maxed, l.killed, if l.together { l.killed } else { 0 }); }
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
            MEM_HIGH => { l.high = size(t).ok_or(EINVAL)?; (l.seen, l.fresh) = (0, 0); look = l.high.is_some(); }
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
            IO_MAX => io_max(l, t).ok_or(EINVAL)?,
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
