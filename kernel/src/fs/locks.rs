//! File locks: flock(2), and the byte ranges of fcntl(2), which belong to a
//! process (F_SETLK) or to an open file (F_OFD_SETLK). All are advisory.
use crate::proc::{self, Block, State, PROCS};
use alloc::collections::BTreeMap;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Owner { Process(u32), File(usize) }

#[derive(Clone, Copy)]
pub struct Lock { pub owner: Owner, pub flock: bool, pub excl: bool, /// bytes start..end; u64::MAX: to the end of the file, wherever that is
    pub start: u64, pub end: u64 }

/// By file (the address of its node, which an open file keeps in memory).
static LOCKS: Mutex<BTreeMap<usize, Vec<Lock>>> = Mutex::new(BTreeMap::new());
/// Locks there are: most closed files have none.
static COUNT: AtomicUsize = AtomicUsize::new(0);
/// Which files have some, or had since there were none at all: a bit for many.
static WHERE: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
fn bit(file: usize) -> (&'static AtomicU64, u64) { let h = (file as u64 >> 4).wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 54; (&WHERE[(h >> 6) as usize], 1 << (h & 63)) }
/// Can there be a lock on the file?
pub fn maybe(file: usize) -> bool { let (w, b) = bit(file); COUNT.load(Ordering::Relaxed) != 0 && w.load(Ordering::Relaxed) & b != 0 }
/// Moves whenever a lock is given up.
static FREED: AtomicU64 = AtomicU64::new(0);
/// Processes that wait, and the one each waits for.
static WAITS: Mutex<BTreeMap<u32, u32>> = Mutex::new(BTreeMap::new());

fn update(file: usize, f: impl FnOnce(&mut Vec<Lock>)) {
    let (w, b) = bit(file);
    if COUNT.load(Ordering::Relaxed) == 0 { for w in &WHERE { w.store(0, Ordering::Relaxed); } }
    w.fetch_or(b, Ordering::SeqCst);
    let mut g = LOCKS.lock();
    let v = g.entry(file).or_default();
    let n = v.len();
    f(v);
    let m = v.len();
    if v.is_empty() { g.remove(&file); }
    if m >= n { COUNT.fetch_add(m - n, Ordering::Relaxed); } else { COUNT.fetch_sub(n - m, Ordering::Relaxed); }
}

/// The lock of somebody else that is in the way of `l`.
pub fn conflict(file: usize, l: &Lock) -> Option<Lock> {
    LOCKS.lock().get(&file)?.iter().find(|x| x.flock == l.flock && x.owner != l.owner && (x.excl || l.excl) && x.start < l.end && l.start < x.end).copied()
}

/// Give up `l`'s range, whatever kind of lock it holds there.
pub fn unlock(file: usize, l: &Lock) {
    update(file, |v| {
        // (what is left stays where it was: they are in order)
        let mut i = 0;
        while i < v.len() {
            let x = v[i];
            if x.flock != l.flock || x.owner != l.owner || x.start >= l.end || l.start >= x.end { i += 1; continue; }
            v.remove(i);
            if x.start < l.start { v.insert(i, Lock { end: l.start, ..x }); i += 1; }
            if x.end > l.end { v.insert(i, Lock { start: l.end, ..x }); i += 1; }
        }
    });
    crate::proc::bump(&FREED);
}

/// Take `l` in place of what its owner held there; Err: who is in the way.
pub fn lock(file: usize, l: Lock) -> Result<(), Lock> {
    if let Some(x) = conflict(file, &l) { return Err(x); }
    unlock(file, &l);
    update(file, |v| {
        // one lock for neighbouring ranges
        let mut l = l;
        v.retain(|x| {
            if x.flock || l.flock || x.owner != l.owner || x.excl != l.excl || x.start > l.end || l.start > x.end { return true; }
            l.start = l.start.min(x.start);
            l.end = l.end.max(x.end);
            false
        });
        // those of one owner stand together, by their place in the file: F_GETLK
        // tells of the first that is in the way
        let at = v.iter().position(|x| x.owner == l.owner && !x.flock && x.start > l.start).or_else(|| v.iter().rposition(|x| x.owner == l.owner).map(|i| i + 1)).unwrap_or(v.len());
        v.insert(at, l);
    });
    Ok(())
}

/// Would waiting for `x` never end, because its owner waits for us?
pub fn deadlock(x: &Lock) -> bool {
    let me = proc::with_current(|p| p.tgid);
    let Owner::Process(mut at) = x.owner else { return false };
    let waits = WAITS.lock();
    let procs = PROCS.lock();
    for _ in 0..64 {
        if at == me { return true; }
        if !procs.values().any(|p| p.tgid == at && matches!(&p.state, State::Blocked(Block::Seq(s, ..)) if core::ptr::eq(*s, &FREED))) { return false; }
        match waits.get(&at) { Some(n) => at = *n, None => return false }
    }
    false
}

/// What to block on until a lock is given up. `x`: the one in the way.
pub fn wait(x: &Lock) -> Block {
    let me = proc::with_current(|p| p.tgid);
    if let Owner::Process(o) = x.owner { WAITS.lock().insert(me, o); } else { WAITS.lock().remove(&me); }
    Block::Seq(&FREED, FREED.load(Ordering::Relaxed), 0)
}

fn release(file: Option<usize>, owner: Owner) {
    if COUNT.load(Ordering::Relaxed) == 0 { return; }
    let files: Vec<usize> = match file { Some(f) => alloc::vec![f], None => LOCKS.lock().iter().filter(|(_, v)| v.iter().any(|l| l.owner == owner)).map(|(k, _)| *k).collect() };
    for f in files {
        if !LOCKS.lock().get(&f).is_some_and(|v| v.iter().any(|l| l.owner == owner)) { continue; }
        update(f, |v| v.retain(|l| l.owner != owner));
        crate::proc::bump(&FREED);
    }
}

/// The open file `f` (its address) is gone.
pub fn file_gone(file: usize, f: usize) { release(Some(file), Owner::File(f)); }
/// Process `tgid` closed a descriptor of the file, any of them.
pub fn closed(file: usize, tgid: u32) { release(Some(file), Owner::Process(tgid)); }
/// Process `tgid` ended.
pub fn exit(tgid: u32) { release(None, Owner::Process(tgid)); WAITS.lock().remove(&tgid); }

/// /proc/locks
pub fn report(ino: impl Fn(usize) -> u64) -> alloc::string::String {
    use core::fmt::Write;
    let mut s = alloc::string::String::new();
    let mut n = 0;
    for (file, v) in LOCKS.lock().iter() {
        for l in v {
            n += 1;
            let (kind, pid) = match (l.flock, l.owner) { (true, _) => ("FLOCK ", -1), (_, Owner::Process(p)) => ("POSIX ", p as i64), _ => ("OFDLCK", -1) };
            let _ = write!(s, "{}: {} ADVISORY  {} {} 00:01:{} {} ", n, kind, if l.excl { "WRITE" } else { "READ " }, pid, ino(*file), l.start);
            if l.end == u64::MAX { s.push_str("EOF\n"); } else { let _ = writeln!(s, "{}", l.end - 1); }
        }
    }
    s
}
