//! Futexes: sleeping on a word of memory, also one that several processes
//! share, on several words at once, and what a dying thread does with the
//! locks it held.
use crate::mm::paging::{AddressSpace, Backing};
use crate::proc::{self, Block, Process, State, PROCS};
use crate::syscall::*;
use crate::arch::idt::TrapFrame;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::Cell;
use spin::Mutex;
use core::sync::atomic::{AtomicU32, Ordering::SeqCst};

/// The word: in private memory the address space and the address, in shared
/// memory the object (an odd number, no page table has one) and the offset.
pub type Key = (u64, u64);

const WAITERS: u32 = 0x8000_0000;
const OWNER_DIED: u32 = 0x4000_0000;
const TID_MASK: u32 = 0x3fff_ffff;

pub fn key(space: &AddressSpace, addr: u64, private: bool) -> Key {
    if !private {
        if let Some(v) = space.find_vma(addr) {
            if let Backing::Shm { obj, offset, shared: true } = &v.backing { return (Arc::as_ptr(obj) as *const u8 as u64 | 1, offset + (addr - v.start)); }
        }
    }
    (space.pml4, addr)
}

/// The same without the kernel lock.
pub fn key_now(space: &AddressSpace, addr: u64, private: bool) -> Option<Key> {
    if private { return Some((space.pml4, addr)); }
    let v = crate::swift::grab(&space.vmas)?;
    let v = v.at(addr)?;
    Some(if let Backing::Shm { obj, offset, shared: true } = &v.backing { (Arc::as_ptr(obj) as *const u8 as u64 | 1, offset + (addr - v.start)) } else { (space.pml4, addr) })
}

fn my_key(addr: u64, private: bool) -> Key { proc::current_space().map_or((0, addr), |s| key(&s, addr, private)) }

/// The same for a call that does not read the word itself: a shared one has to
/// be there.
fn word(addr: u64, private: bool) -> Result<Key, i64> {
    if addr >= crate::mm::paging::USER_TOP { return Err(EFAULT); }
    if !private {
        let Some(s) = proc::current_space() else { return Err(EFAULT) };
        if !s.find_vma(addr).is_some_and(|v| v.prot & 1 != 0) { return Err(EFAULT); }
        // (a file can have become shorter than its mapping)
        if s.page_there(addr, false).is_none() && !s.bring_in(addr, false) { return Err(EFAULT); }
    }
    Ok(my_key(addr, private))
}

/// Who waits for each word, in the order they came. A task is in here as long
/// as its state is Block::Futex (`sleep`, `leave`, `wake_locked`). Taken with
/// the process table locked, or alone; nothing is locked under it.
static QUEUES: Mutex<BTreeMap<Key, Vec<u32>>> = Mutex::new(BTreeMap::new());

fn enter(q: &mut BTreeMap<Key, Vec<u32>>, pid: u32, key: Key) { let l = q.entry(key).or_default(); if !l.contains(&pid) { l.push(pid); } }
fn remove(q: &mut BTreeMap<Key, Vec<u32>>, pid: u32, key: Key) {
    let Some(l) = q.get_mut(&key) else { return };
    l.retain(|p| *p != pid);
    if l.is_empty() { q.remove(&key); }
}

/// Task `pid` does not wait any longer, and nobody woke it: its time is up, a
/// signal came, or it has ended.
pub fn leave(pid: u32, was: &State) {
    let State::Blocked(Block::Futex(on, _)) = was else { return };
    let mut q = QUEUES.lock();
    for (k, _) in on { remove(&mut q, pid, *k); }
}

/// Wake up to `n` of those who wait for `key`: the higher priority of real time
/// first, else who came first.
pub fn wake_locked(procs: &mut BTreeMap<u32, Process>, key: Key, n: u32, bits: u32) -> u32 {
    if n == 0 { return 0; }
    let mut q = QUEUES.lock();
    let Some(l) = q.get(&key) else { return 0 };
    let mut who: Vec<(u8, u32, usize)> = l.iter().filter_map(|pid| {
        let p = procs.get(pid)?;
        let State::Blocked(Block::Futex(on, _)) = &p.state else { return None };
        Some((p.rtprio, *pid, on.iter().position(|(k, b)| *k == key && b & bits != 0)?))
    }).collect();
    // (equal ones stay in their order)
    if who.iter().any(|w| w.0 != 0) { who.sort_by_key(|w| core::cmp::Reverse(w.0)); }
    who.truncate(n as usize);
    for &(_, pid, i) in &who {
        let Some(p) = procs.get_mut(&pid) else { continue };
        if let State::Blocked(Block::Futex(on, _)) = core::mem::replace(&mut p.state, State::Ready) { for (k, _) in on { if k != key { remove(&mut q, pid, k); } } }
        p.futex_woken = i as u32 + 1;
        proc::mark(pid);
    }
    let mut gone: Vec<u32> = who.iter().map(|w| w.1).collect();
    gone.sort_unstable();
    if let Some(l) = q.get_mut(&key) { l.retain(|p| gone.binary_search(p).is_err()); if l.is_empty() { q.remove(&key); } }
    who.len() as u32
}

/// Up to `n` of those who wait for `from` alone wait for `to` from now on.
fn move_locked(procs: &mut BTreeMap<u32, Process>, from: Key, to: Key, n: u32) -> u32 {
    let mut q = QUEUES.lock();
    if from == to || !q.contains_key(&from) { return 0; }
    let l = q.remove(&from).unwrap_or_default();
    let (mut moved, mut stay) = (0, Vec::new());
    for pid in l {
        let one = match procs.get_mut(&pid).map(|p| &mut p.state) { Some(State::Blocked(Block::Futex(on, _))) if moved < n => if let [w] = on.as_mut_slice() { Some(w) } else { None }, _ => None };
        match one { Some(w) => { w.0 = to; moved += 1; enter(&mut q, pid, to); } None => stay.push(pid) }
    }
    if !stay.is_empty() { q.insert(from, stay); }
    moved
}

fn wake(key: Key, n: u32, bits: u32) -> i64 { wake_locked(&mut PROCS.lock(), key, n, bits) as i64 }

/// Tasks other than the caller that wait for `key`.
fn waiters(key: Key) -> usize {
    let me = proc::current_pid();
    QUEUES.lock().get(&key).map_or(0, |l| l.iter().filter(|p| **p != me).count())
}

/// Wake up to `n` from without the kernel lock (swift.rs). None: somebody is just
/// about to sleep here.
pub fn wake_now(key: Key, n: u32, bits: u32) -> Option<u32> {
    use crate::swift::grab;
    // (whoever is not in the list yet looks at the word once more: `sleep`)
    core::sync::atomic::fence(SeqCst);
    if !grab(&QUEUES)?.contains_key(&key) { return Some(0); }
    let mut procs = grab(&PROCS)?;
    if grab(&QUEUES)?.get(&key).is_some_and(|l| l.iter().any(|p| !procs.get(p).is_some_and(|p| matches!(p.state, State::Blocked(Block::Futex(..)))))) { return None; }
    Some(wake_locked(&mut procs, key, n, bits))
}

/// Sleep on these words, at most `ns` (< 0: for ever). `still`: they are as they
/// have to be; asked when all who change them see that somebody waits.
fn sleep(tf: &mut TrapFrame, on: Vec<(Key, u32)>, ns: i64, still: impl Fn() -> bool) -> i64 {
    let dl = match wait_deadline(ns) { Ok(d) => d, Err(()) => return ETIMEDOUT };
    let me = proc::current_pid();
    { let mut q = QUEUES.lock(); for (k, _) in &on { enter(&mut q, me, *k); } }
    core::sync::atomic::fence(SeqCst);
    if !still() { let mut q = QUEUES.lock(); for (k, _) in &on { remove(&mut q, me, *k); } return EAGAIN; }
    proc::block_current(tf, Block::Futex(on, dl));
    0
}

/// Woken since it went to sleep? By which word, from 1.
fn woken() -> u32 { proc::with_current(|p| core::mem::take(&mut p.futex_woken)) }

pub fn sys_futex(tf: &mut TrapFrame, uaddr: u64, op: u32, val: u32, timeout: u64, uaddr2: u64, val3: u32) -> i64 {
    let cmd = op & 127;
    let private = op & 128 != 0;
    if uaddr & 3 != 0 { return EINVAL; }
    match cmd {
        // FUTEX_WAIT, FUTEX_WAIT_BITSET (the time is absolute)
        0 | 9 => {
            if woken() != 0 { return 0; }
            let bits = if cmd == 9 { val3 } else { u32::MAX };
            if bits == 0 { return EINVAL; }
            let mut ns = -1;
            let first = proc::with_current(|p| p.deadline == 0);
            if first {
                let cur: u32 = match get(uaddr) { Ok(v) => v, Err(e) => return e };
                if cur != val { return EAGAIN; }
                ns = match if cmd == 9 { until_ns(timeout, op & 256 != 0) } else { timespec_ns(timeout) } { Ok(ns) => ns, Err(e) => return e };
            }
            sleep(tf, vec![(my_key(uaddr, private), bits)], ns, || !first || get::<u32>(uaddr) == Ok(val))
        }
        1 => match word(uaddr, private) { Ok(k) => wake(k, val, u32::MAX), Err(e) => e },
        10 => if val3 == 0 { EINVAL } else { match word(uaddr, private) { Ok(k) => wake(k, val, val3), Err(e) => e } },
        // FUTEX_REQUEUE, FUTEX_CMP_REQUEUE: some wake up, others wait for
        // another word from now on
        3 | 4 => {
            if uaddr2 & 3 != 0 || (val as i32) < 0 || (timeout as i32) < 0 { return EINVAL; }
            if cmd == 4 { match get::<u32>(uaddr) { Ok(v) if v != val3 => return EAGAIN, Err(e) => return e, _ => {} } }
            let (from, to) = match (word(uaddr, private), word(uaddr2, private)) { (Ok(a), Ok(b)) => (a, b), (Err(e), _) | (_, Err(e)) => return e };
            let mut procs = PROCS.lock();
            let n = wake_locked(&mut procs, from, val, u32::MAX);
            (n + move_locked(&mut procs, from, to, timeout as u32)) as i64
        }
        5 => {
            // FUTEX_WAKE_OP
            let opv = (val3 >> 28) & 7; let cmp = (val3 >> 24) & 15;
            // both are signed 12-bit numbers
            let mut oparg = ((val3 << 8) as i32 >> 20) as u32; let cmparg = (val3 << 20) as i32 >> 20;
            if (val3 >> 28) & 8 != 0 { oparg = 1 << (oparg & 31); }
            // in one step: the program's other threads change the same word
            // without asking the kernel (Qt's semaphores add to it)
            let w = match atomic_u32(uaddr2) { Ok(w) => w, Err(e) => return e };
            let old = match opv {
                0 => w.swap(oparg, SeqCst), 1 => w.fetch_add(oparg, SeqCst), 2 => w.fetch_or(oparg, SeqCst),
                3 => w.fetch_and(!oparg, SeqCst), 4 => w.fetch_xor(oparg, SeqCst), _ => return ENOSYS,
            } as i32;
            let mut n = wake(my_key(uaddr, private), val, u32::MAX);
            let c = match cmp { 0 => old == cmparg, 1 => old != cmparg, 2 => old < cmparg, 3 => old <= cmparg, 4 => old > cmparg, 5 => old >= cmparg, _ => false };
            if c { n += wake(my_key(uaddr2, private), timeout as u32, u32::MAX); }
            n
        }
        // FUTEX_LOCK_PI / FUTEX_LOCK_PI2 / FUTEX_TRYLOCK_PI
        6 | 13 | 8 => lock_pi(tf, uaddr, private, timeout, cmd, op & 256 != 0),
        // FUTEX_UNLOCK_PI
        7 => {
            let v: u32 = match get(uaddr) { Ok(v) => v, Err(e) => return e };
            if v & TID_MASK != proc::ns::show(proc::current_pid()) { return EPERM; }
            // release, then let one waiter retry (it marks the word again
            // when others are still queued)
            let w = match atomic_u32(uaddr) { Ok(w) => w, Err(e) => return e };
            w.store(0, SeqCst);
            wake(my_key(uaddr, private), 1, u32::MAX);
            0
        }
        _ => ENOSYS,
    }
}

/// Priority-inheritance futexes (the lock word holds the owner's TID).
/// FreeTNU does the locking part (ownership, waiters bit, dead owners,
/// timeouts) without boosting the owner's priority. Callers block like
/// FUTEX_WAIT and retry the whole operation when woken.
fn lock_pi(tf: &mut TrapFrame, uaddr: u64, private: bool, timeout: u64, cmd: u32, clock_rt: bool) -> i64 {
    // (the word holds the number the program knows)
    let me = proc::ns::show(proc::current_pid());
    woken();
    // fault the word in (and check it) before touching it atomically
    let w = match atomic_u32(uaddr) { Ok(w) => w, Err(e) => return e };
    let k = my_key(uaddr, private);
    loop {
        let v = w.load(SeqCst);
        let owner = v & TID_MASK;
        if owner == 0 || !proc::exists(proc::ns::real(owner)) {
            let died = if owner != 0 { OWNER_DIED } else { v & OWNER_DIED };
            let more = if waiters(k) > 0 { WAITERS } else { 0 };
            if w.compare_exchange(v, me | died | more, SeqCst, SeqCst).is_ok() { return 0; }
            continue;
        }
        if owner == me { return -35; } // EDEADLK
        if cmd == 8 { return EAGAIN; }
        if v & WAITERS == 0 && w.compare_exchange(v, v | WAITERS, SeqCst, SeqCst).is_err() { continue; }
        break;
    }
    // absolute timeout: CLOCK_REALTIME for LOCK_PI, CLOCK_MONOTONIC for LOCK_PI2 (unless asked)
    let mut ns = -1;
    if proc::with_current(|p| p.deadline == 0) { ns = match until_ns(timeout, cmd == 6 || clock_rt) { Ok(ns) => ns, Err(e) => return e }; }
    sleep(tf, vec![(k, u32::MAX)], ns, || true)
}

/// The word that the calls of "futex2" name: 32 bits wide (the kernel has no
/// other), of one process or shared.
fn word2(addr: u64, how: u64) -> Result<Key, i64> { if how & !0x80 != 2 || addr & 3 != 0 { Err(EINVAL) } else { Ok(my_key(addr, how & 0x80 != 0)) } }

/// futex_wake(2)
pub fn sys_futex_wake(addr: u64, bits: u64, n: i32, how: u32) -> i64 {
    let k = match word2(addr, how as u64) { Ok(k) => k, Err(e) => return e };
    if bits == 0 || bits > u32::MAX as u64 { return EINVAL; }
    if let Err(e) = check(addr, 4, false) { return e; }
    wake(k, n.max(0) as u32, bits as u32)
}

/// futex_wait(2): the time is absolute.
pub fn sys_futex_wait(tf: &mut TrapFrame, addr: u64, val: u64, bits: u64, how: u32, timeout: u64, clock: u32) -> i64 {
    if timeout != 0 && clock > 1 || bits == 0 || bits > u32::MAX as u64 || val > u32::MAX as u64 { return EINVAL; }
    let k = match word2(addr, how as u64) { Ok(k) => k, Err(e) => return e };
    if woken() != 0 { return 0; }
    let mut ns = -1;
    let first = proc::with_current(|p| p.deadline == 0);
    if first {
        match get::<u32>(addr) { Ok(v) if v as u64 != val => return EAGAIN, Err(e) => return e, _ => {} }
        ns = match until_ns(timeout, clock == 0) { Ok(ns) => ns, Err(e) => return e };
    }
    sleep(tf, vec![(k, bits as u32)], ns, || !first || get::<u32>(addr) == Ok(val as u32))
}

/// futex_requeue(2): `list` has the two words, the first with its value.
pub fn sys_futex_requeue(list: u64, flags: u32, n: i32, to: i32) -> i64 {
    if flags != 0 || n < 0 || to < 0 { return EINVAL; }
    let [val, addr, how, _, addr2, how2]: [u64; 6] = match get(list) { Ok(x) => x, Err(e) => return e };
    let (from, into) = match (word2(addr, how), word2(addr2, how2)) { (Ok(a), Ok(b)) => (a, b), (Err(e), _) | (_, Err(e)) => return e };
    if val > u32::MAX as u64 { return EINVAL; }
    match get::<u32>(addr) { Ok(v) if v as u64 != val => return EAGAIN, Err(e) => return e, _ => {} }
    let mut procs = PROCS.lock();
    (wake_locked(&mut procs, from, n as u32, u32::MAX) + move_locked(&mut procs, from, into, to as u32)) as i64
}

/// futex_waitv: the first of up to 128 words that somebody wakes.
pub fn sys_futex_waitv(tf: &mut TrapFrame, list: u64, n: u64, flags: u32, timeout: u64, clock: u32) -> i64 {
    if n == 0 || n > 128 || flags != 0 || list == 0 || timeout != 0 && clock > 1 { return EINVAL; }
    let (w, first) = proc::with_current(|p| (core::mem::take(&mut p.futex_woken), p.deadline == 0));
    if w != 0 { return w as i64 - 1; }
    let mut entries = [(0u64, false, 0u32); 128];
    let count = n as usize;
    for i in 0..count {
        let [val, addr, how]: [u64; 3] = match get(list + 24 * i as u64) { Ok(x) => x, Err(e) => return e };
        // 32-bit words, FUTEX2_PRIVATE or not; the upper half is reserved
        if how & !0x80 != 2 || addr & 3 != 0 { return EINVAL; }
        let cur: u32 = match get(addr) { Ok(v) => v, Err(e) => return e };
        if first && cur != val as u32 { return EAGAIN; }
        entries[i] = (addr, how & 0x80 != 0, val as u32);
    }
    let ns = if first { match until_ns(timeout, clock == 0) { Ok(ns) => ns, Err(e) => return e } } else { -1 };
    let space = proc::current_space();
    let mut on = Vec::with_capacity(count);
    for &(addr, private, _) in &entries[..count] {
        let k = space.as_ref().map_or((0, addr), |s| key(s, addr, private));
        on.push((k, u32::MAX));
    }
    sleep(tf, on, ns, || !first || entries[..count].iter().all(|e| get::<u32>(e.0) == Ok(e.2)))
}

/// What a thread leaves in its memory when it ends: the locks it still holds
/// (set_robust_list) are marked, and the word of set_tid_address becomes 0;
/// one of those who wait for each finds out.
pub struct Left { space: Arc<AddressSpace>, head: u64, word: u64, tid: u32, wide: bool }

impl Left {
    /// Taken from the task: it is done once.
    pub fn of(p: &mut Process) -> Option<Left> {
        let (head, word) = (core::mem::take(&mut p.robust), core::mem::take(&mut p.clear_tid));
        if head == 0 && word == 0 { return None; }
        Some(Left { space: p.space.clone()?, head, word, tid: proc::ns::inner(&p.ns.pid, p.pid), wide: !p.c32.on })
    }

    /// With the process table locked (`late` false) only memory that is there
    /// at this moment is touched: to fetch a page may take the disk, or the
    /// driver of a device, which asks who is running. False: not all of it was
    /// there. Then all is done once more, late, with no lock held; what has
    /// been done already is seen from the words.
    pub fn settle(&self, late: bool, mut wake: impl FnMut(Key) -> u32) -> bool {
        let there = Cell::new(true);
        let page = |v: u64, write: bool| {
            let p = if late { self.space.user_page(v, write) } else { self.space.page_there(v, write) };
            if p.is_none() { there.set(false); }
            p
        };
        // a word that several threads use
        let shared = |at: u64| page(at, true).map(|phys| unsafe { AtomicU32::from_ptr(crate::mm::phys_to_virt(phys) as *mut u32) });
        if self.head != 0 { self.locks(&page, &shared, &mut wake); }
        // (the lists are in memory that goes when this word is 0)
        if self.word != 0 && (there.get() || late) && crate::mm::paging::user_range(self.word, 4) {
            if self.word & 3 != 0 { if late { self.space.write(self.word, &[0; 4]); } else { there.set(false); } }
            else if let Some(w) = shared(self.word) { w.store(0, SeqCst); }
            if there.get() || late { self.tell(self.word, &mut wake); }
        }
        there.get()
    }

    /// Another process may wait for it, if it is in shared memory.
    fn tell(&self, at: u64, wake: &mut impl FnMut(Key) -> u32) {
        let k = key(&self.space, at, false);
        if wake(k) == 0 && k != (self.space.pml4, at) { wake((self.space.pml4, at)); }
    }

    fn locks(&self, page: &impl Fn(u64, bool) -> Option<u64>, shared: &impl Fn(u64) -> Option<&'static AtomicU32>, wake: &mut impl FnMut(Key) -> u32) {
        let size = if self.wide { 8 } else { 4 };
        let word = |at: u64| -> Option<u64> {
            if !crate::mm::paging::user_range(at, size) { return None; }
            let mut b = [0u8; 8];
            let one = |at: u64, b: &mut [u8]| page(at, false).map(|p| unsafe { core::ptr::copy_nonoverlapping(crate::mm::phys_to_virt(p), b.as_mut_ptr(), b.len()) });
            // (nobody promises that it does not lie across two pages)
            if at & 0xfff <= 0x1000 - size { one(at, &mut b[..size as usize])?; } else { for i in 0..size { one(at + i, &mut b[i as usize..][..1])?; } }
            Some(u64::from_le_bytes(b))
        };
        let (Some(mut entry), Some(offset), Some(pending)) = (word(self.head), word(self.head + size), word(self.head + 2 * size)) else { return };
        let offset = if self.wide { offset } else { offset as u32 as i32 as i64 as u64 };
        let mut died = |entry: u64, pending: bool| {
            let at = (entry & !1).wrapping_add(offset);
            if at & 3 != 0 || !crate::mm::paging::user_range(at, 4) { return; }
            let Some(w) = shared(at) else { return };
            // (its other threads go on using the word meanwhile)
            loop {
                let v = w.load(SeqCst);
                // died between letting go and waking the next one
                if pending && v == 0 { wake(key(&self.space, at, false)); return; }
                if v & TID_MASK != self.tid { return; }
                if w.compare_exchange(v, v & WAITERS | OWNER_DIED, SeqCst, SeqCst).is_err() { continue; }
                if v & WAITERS != 0 { self.tell(at, wake); }
                return;
            }
        };
        for _ in 0..2048 {
            if entry & !1 == self.head || entry == 0 { break; }
            let next = word(entry & !1);
            if entry != pending { died(entry, false); }
            let Some(n) = next else { break };
            entry = n;
        }
        if pending != 0 { died(pending, true); }
    }
}
