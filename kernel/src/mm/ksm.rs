//! Pages with the same content become one page (KSM): of the memory a program
//! names (MADV_MERGEABLE) or of all it has (PR_SET_MEMORY_MERGE). Off until
//! somebody writes 1 to /sys/kernel/mm/ksm/run.
//!
//! A page that did not change between two rounds is looked for among those that
//! are shared already, then among those seen in this round. Whoever writes to
//! a shared one gets a copy, as after a fork. One use of a shared page is ours:
//! it is found again while programs come and go.
use super::paging::{AddressSpace, Backing, ADDR, COW, NOFREE, P, SHM, W};
use super::{pmm, phys_to_virt, PAGE_SIZE};
use crate::sysctl::knobs::{KSM_MAX, KSM_MS, KSM_PAGES, KSM_RUN, KSM_SMART};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use spin::Mutex;

/// Pages may be merged (a mark of a mapping).
pub const MERGE: u8 = 16;

/// What is known of a page: the sum of its content, for how many rounds it has
/// been looked at in vain, how many rounds it is left alone, the last round.
struct Item { sum: u32, age: u8, skip: u8, round: u64 }

struct State {
    /// still to look at in this round
    todo: Vec<(Weak<AddressSpace>, u64, u64)>,
    stable: BTreeMap<u32, Vec<u64>>,
    /// the same frames
    ours: BTreeSet<u64>,
    fresh: BTreeMap<u32, Vec<(Weak<AddressSpace>, u64)>>,
    seen: BTreeMap<(usize, u64), Item>,
    round: u64,
    /// alone and restless pages of this round, and of the last whole one
    now: [u64; 2],
    last: [u64; 2],
}
static STATE: Mutex<State> = Mutex::new(State { todo: Vec::new(), stable: BTreeMap::new(), ours: BTreeSet::new(), fresh: BTreeMap::new(), seen: BTreeMap::new(), round: 0, now: [0; 2], last: [0; 2] });
static ROUNDS: AtomicU64 = AtomicU64::new(0);
static SKIPPED: AtomicU64 = AtomicU64::new(0);
static SCANNED: AtomicU64 = AtomicU64::new(0);
static BORN: AtomicBool = AtomicBool::new(false);

fn bytes(f: u64) -> &'static [u64] { unsafe { core::slice::from_raw_parts(phys_to_virt(f) as *const u64, PAGE_SIZE as usize / 8) } }
fn sum(f: u64) -> u32 {
    let h = bytes(f).iter().fold(0xcbf2_9ce4_8422_2325u64, |h, w| (h ^ w).wrapping_mul(0x0000_0100_0000_01b3).rotate_left(23));
    (h ^ h >> 32) as u32
}

/// The frame a page of the program's own is in.
fn own(sp: &AddressSpace, va: u64) -> Option<u64> {
    let e = sp.pte(va)?.get();
    if e & P == 0 || e & (NOFREE | SHM) != 0 || pmm::is_data(e & ADDR) { None } else { Some(e & ADDR) }
}
/// From now on whoever writes there comes to the kernel first.
fn still(sp: &AddressSpace, va: u64) {
    let Some(p) = sp.pte(va) else { return };
    let e = p.get();
    if e & W == 0 && e & COW != 0 { return; }
    p.set(e & !W | COW);
    sp.flush();
}
/// The page at `va` is frame `to` from now on (its content is the same).
fn join(sp: &AddressSpace, va: u64, to: u64) {
    let Some(p) = sp.pte(va) else { return };
    let e = p.get();
    pmm::share(to);
    p.set(e & !(ADDR | W) | to | COW);
    sp.flush();
    pmm::free(e & ADDR);
}

/// The frames of the mappings that may be merged.
fn begin(s: &mut State) {
    // what nobody uses any more goes
    let State { stable, ours, .. } = s;
    for v in stable.values_mut() { v.retain(|f| { let used = pmm::sharers(*f) != 0; if !used { ours.remove(f); pmm::free(*f); } used }); }
    s.stable.retain(|_, v| !v.is_empty());
    let round = s.round;
    s.seen.retain(|_, i| i.round == round);
    s.last = s.now;
    s.now = [0; 2];
    s.fresh.clear();
    s.round += 1;
    for sp in crate::proc::spaces().into_iter().filter(|sp| sp.merges.load(Relaxed)) {
        for m in sp.vmas.lock().iter().filter(|m| m.marks & MERGE != 0 && matches!(m.backing, Backing::Anon)) { s.todo.push((Arc::downgrade(&sp), m.start, m.end)); }
    }
}

/// One page. False: there is none.
fn look(s: &mut State, w: &Weak<AddressSpace>, sp: &AddressSpace, va: u64) -> bool {
    let Some(f) = own(sp, va) else { return false };
    SCANNED.fetch_add(1, Relaxed);
    let round = s.round;
    let key = (w.as_ptr() as usize, va);
    if s.ours.contains(&f) { if let Some(i) = s.seen.get_mut(&key) { i.round = round; i.age = 0; } return true; }
    // (somebody else uses it too: after a fork, or a device)
    if pmm::is_shared(f) { s.now[1] += 1; return true; }
    if let Some(i) = s.seen.get_mut(&key) {
        i.round = round;
        i.age = i.age.saturating_add(1);
        if KSM_SMART.get() != 0 && i.age >= 3 {
            if i.skip > 0 { i.skip -= 1; SKIPPED.fetch_add(1, Relaxed); s.now[0] += 1; return true; }
            i.skip = match i.age { ..=5 => 1, 6..=8 => 2, _ => 8 };
        }
    }
    let h = sum(f);
    let most = KSM_MAX.get().max(2) as u32;
    if let Some(g) = s.stable.get(&h).and_then(|v| v.iter().copied().find(|g| pmm::sharers(*g) < most && bytes(*g) == bytes(f))) {
        still(sp, va);
        if bytes(g) == bytes(f) { join(sp, va, g); return true; }
    }
    match s.seen.get_mut(&key) {
        Some(i) if i.sum == h => {}
        Some(i) => { i.sum = h; i.age = 0; i.skip = 0; s.now[1] += 1; return true; }
        None => { s.seen.insert(key, Item { sum: h, age: 0, skip: 0, round }); s.now[1] += 1; return true; }
    }
    let other = s.fresh.get(&h).and_then(|v| v.iter().enumerate().find_map(|(i, (w, at))| {
        let o = w.upgrade()?;
        let g = own(&o, *at).filter(|g| *g != f && !pmm::is_shared(*g) && bytes(*g) == bytes(f))?;
        Some((i, o, *at, g))
    }));
    if let Some((i, o, at, g)) = other {
        still(&o, at);
        still(sp, va);
        if bytes(g) == bytes(f) {
            pmm::share(g);
            s.stable.entry(h).or_default().push(g);
            s.ours.insert(g);
            if let Some(v) = s.fresh.get_mut(&h) { v.swap_remove(i); if v.is_empty() { s.fresh.remove(&h); } }
            s.now[0] = s.now[0].saturating_sub(1);
            join(sp, va, g);
            return true;
        }
    }
    s.fresh.entry(h).or_default().push((w.clone(), va));
    s.now[0] += 1;
    true
}

/// `n` pages, or what is left of the round.
fn scan(n: usize) {
    let mut s = STATE.lock();
    let mut left = n;
    while left > 0 {
        let Some((w, at, end)) = s.todo.pop() else {
            if s.round != 0 { ROUNDS.fetch_add(1, Relaxed); }
            begin(&mut s);
            return;
        };
        let Some(sp) = w.upgrade() else { continue };
        let mut va = at;
        while va < end && left > 0 {
            // (where there is no table there are no pages)
            if sp.pte(va).is_none() { va = (va >> 21) + 1 << 21; left = left.saturating_sub(1); continue; }
            if look(&mut s, &w, &sp, va) { left -= 1; }
            va += PAGE_SIZE;
        }
        if va < end { s.todo.push((w, va, end)); }
    }
}

/// Every page of [from, to) that is shared like this is the program's own again.
pub fn part(sp: &AddressSpace, from: u64, to: u64) {
    let frames = STATE.lock().ours.clone();
    if frames.is_empty() { return; }
    let mut va = from;
    while va < to {
        if sp.pte(va).is_none() { va = (va >> 21) + 1 << 21; continue; }
        if let Some(f) = own(sp, va).filter(|f| frames.contains(f)) {
            let Some(n) = super::paging::user_frame(false) else { return };
            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f), phys_to_virt(n), PAGE_SIZE as usize); }
            if let Some(p) = sp.pte(va) { p.set(p.get() & !ADDR | n); }
            sp.flush();
            pmm::free(f);
        }
        va += PAGE_SIZE;
    }
}

/// `run` was written: 2 takes everything apart.
pub fn asked() {
    if KSM_RUN.get() == 2 {
        for sp in crate::proc::spaces().into_iter().filter(|sp| sp.merges.load(Relaxed)) {
            let all: Vec<(u64, u64)> = sp.vmas.lock().iter().filter(|m| m.marks & MERGE != 0).map(|m| (m.start, m.end)).collect();
            for (a, b) in all { part(&sp, a, b); }
        }
        let mut s = STATE.lock();
        s.todo.clear();
        s.seen.clear();
        begin(&mut s);
        s.todo.clear();
        s.last = [0; 2];
    }
    if KSM_RUN.get() == 1 && !BORN.swap(true, Relaxed) { crate::kthread::spawn("ksmd", watch); }
    crate::kthread::kwakeup(&raw const ROUNDS as usize);
}

fn watch() {
    let me = &raw const ROUNDS as usize;
    loop {
        if KSM_RUN.get() != 1 { crate::kthread::ksleep(me, 0, false); continue; }
        let mut n = KSM_PAGES.get().max(1) as usize;
        let was = ROUNDS.load(Relaxed);
        while n > 0 && KSM_RUN.get() == 1 && ROUNDS.load(Relaxed) == was {
            scan(n.min(64));
            n = n.saturating_sub(64);
            crate::kthread::yield_now();
        }
        match KSM_MS.get() { 0 => { crate::kthread::yield_now(); } ms => { crate::kthread::ksleep(me, ms as u64, false); } }
    }
}

/// The numbers of /sys/kernel/mm/ksm that only tell.
pub const TOLD: [&str; 10] = ["full_scans", "pages_shared", "pages_sharing", "pages_unshared", "pages_volatile", "pages_skipped", "pages_scanned", "stable_node_chains", "stable_node_dups", "general_profit"];
pub fn told(i: u8) -> i64 {
    let s = STATE.lock();
    let users = || s.stable.values().flatten().map(|f| pmm::sharers(*f) as i64).filter(|n| *n != 0);
    match i {
        0 => ROUNDS.load(Relaxed) as i64,
        1 => users().count() as i64,
        2 => users().map(|n| n - 1).sum(),
        3 => s.last[0] as i64,
        4 => s.last[1] as i64,
        5 => SKIPPED.load(Relaxed) as i64,
        6 => SCANNED.load(Relaxed) as i64,
        7 => s.stable.values().filter(|v| v.len() > 1).count() as i64,
        8 => s.stable.values().filter(|v| v.len() > 1).map(|v| v.len() as i64).sum(),
        _ => users().map(|n| (n - 1) * PAGE_SIZE as i64).sum::<i64>() - (s.seen.len() * 64) as i64,
    }
}
