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

fn my_key(addr: u64, private: bool) -> Key { proc::current_space().map_or((0, addr), |s| key(&s, addr, private)) }

pub fn wake_locked(procs: &mut BTreeMap<u32, Process>, key: Key, n: u32, bits: u32) -> u32 {
    let mut woken = 0;
    for p in procs.values_mut() {
        if woken >= n { break; }
        let State::Blocked(Block::Futex(on, _)) = &p.state else { continue };
        let Some(i) = on.iter().position(|(k, b)| *k == key && b & bits != 0) else { continue };
        p.state = State::Ready;
        p.futex_woken = i as u32 + 1;
        proc::mark(p.pid);
        woken += 1;
    }
    woken
}

fn wake(key: Key, n: u32, bits: u32) -> i64 { wake_locked(&mut PROCS.lock(), key, n, bits) as i64 }

/// Tasks other than the caller that wait for `key`.
fn waiters(key: Key) -> usize {
    let me = proc::current_pid();
    PROCS.lock().values().filter(|p| p.pid != me && matches!(&p.state, State::Blocked(Block::Futex(on, _)) if on.iter().any(|(k, _)| *k == key))).count()
}

/// Milliseconds until an absolute time.
fn until(ts: u64, realtime: bool) -> Result<i64, i64> {
    let at = timespec_ms(ts)?;
    if at < 0 { return Ok(-1); }
    let now = if realtime { (crate::time::now_us() / 1000) as i64 } else { crate::arch::pit::uptime_ms() as i64 };
    Ok((at - now).max(0))
}

fn sleep(tf: &mut TrapFrame, on: Vec<(Key, u32)>, ms: i64) -> i64 {
    let dl = match wait_deadline(ms) { Ok(d) => d, Err(()) => return ETIMEDOUT };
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
            let mut ms = -1;
            if proc::with_current(|p| p.deadline == 0) {
                let cur: u32 = match get(uaddr) { Ok(v) => v, Err(e) => return e };
                if cur != val { return EAGAIN; }
                ms = match if cmd == 9 { until(timeout, op & 256 != 0) } else { timespec_ms(timeout) } { Ok(ms) => ms, Err(e) => return e };
            }
            sleep(tf, vec![(my_key(uaddr, private), bits)], ms)
        }
        1 => wake(my_key(uaddr, private), val, u32::MAX),
        10 => if val3 == 0 { EINVAL } else { wake(my_key(uaddr, private), val, val3) },
        // FUTEX_REQUEUE, FUTEX_CMP_REQUEUE: some wake up, others wait for
        // another word from now on
        3 | 4 => {
            if uaddr2 & 3 != 0 || (val as i32) < 0 || (timeout as i32) < 0 { return EINVAL; }
            if cmd == 4 { match get::<u32>(uaddr) { Ok(v) if v != val3 => return EAGAIN, Err(e) => return e, _ => {} } }
            let (from, to) = (my_key(uaddr, private), my_key(uaddr2, private));
            let mut procs = PROCS.lock();
            let mut n = wake_locked(&mut procs, from, val, u32::MAX);
            let mut moved = 0;
            if from != to {
                for p in procs.values_mut() {
                    if moved >= timeout as u32 { break; }
                    let State::Blocked(Block::Futex(on, _)) = &mut p.state else { continue };
                    if let [(k, _)] = on.as_mut_slice() { if *k == from { *k = to; moved += 1; } }
                }
            }
            n += moved;
            n as i64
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
    let mut ms = -1;
    if proc::with_current(|p| p.deadline == 0) { ms = match until(timeout, cmd == 6 || clock_rt) { Ok(ms) => ms, Err(e) => return e }; }
    sleep(tf, vec![(k, u32::MAX)], ms)
}

/// futex_waitv: the first of up to 128 words that somebody wakes.
pub fn sys_futex_waitv(tf: &mut TrapFrame, list: u64, n: u64, flags: u32, timeout: u64, clock: u32) -> i64 {
    if n == 0 || n > 128 || flags != 0 || timeout != 0 && clock > 1 { return EINVAL; }
    let w = woken();
    if w != 0 { return w as i64 - 1; }
    let first = proc::with_current(|p| p.deadline == 0);
    let mut on = Vec::with_capacity(n as usize);
    for i in 0..n {
        let [val, addr, how]: [u64; 3] = match get(list + 24 * i) { Ok(x) => x, Err(e) => return e };
        // 32-bit words, FUTEX2_PRIVATE or not; the upper half is reserved
        if how & !0x80 != 2 || addr & 3 != 0 { return EINVAL; }
        let cur: u32 = match get(addr) { Ok(v) => v, Err(e) => return e };
        if first && cur != val as u32 { return EAGAIN; }
        on.push((my_key(addr, how & 0x80 != 0), u32::MAX));
    }
    let ms = if first { match until(timeout, clock == 0) { Ok(ms) => ms, Err(e) => return e } } else { -1 };
    sleep(tf, on, ms)
}

/// A thread died with locks (set_robust_list): mark them, and let one of
/// those who wait for each find out.
pub fn robust_exit(procs: &mut BTreeMap<u32, Process>, space: &AddressSpace, head: u64, tid: u32, wide: bool) {
    let tid = procs.get(&tid).map_or(tid, |p| proc::ns::inner(&p.ns.pid, tid));
    let word = |at: u64| -> Option<u64> {
        let mut b = [0u8; 8];
        space.read(at, &mut b[..if wide { 8 } else { 4 }]).then(|| u64::from_le_bytes(b))
    };
    let size = if wide { 8 } else { 4 };
    let (Some(mut entry), Some(offset), Some(pending)) = (word(head), word(head + size), word(head + 2 * size)) else { return };
    let offset = if wide { offset } else { offset as u32 as i32 as i64 as u64 };
    let mut died = |entry: u64, pending: bool| {
        let at = (entry & !1).wrapping_add(offset);
        if at & 3 != 0 || !crate::mm::paging::user_range(at, 4) { return; }
        let Some(phys) = space.user_page(at, true) else { return };
        // (its other threads go on using the word meanwhile)
        let w = unsafe { AtomicU32::from_ptr(crate::mm::phys_to_virt(phys) as *mut u32) };
        loop {
            let v = w.load(SeqCst);
            let k = key(space, at, false);
            // died between letting go and waking the next one
            if pending && v == 0 { wake_locked(procs, k, 1, u32::MAX); return; }
            if v & TID_MASK != tid { return; }
            if w.compare_exchange(v, v & WAITERS | OWNER_DIED, SeqCst, SeqCst).is_err() { continue; }
            if v & WAITERS != 0 {
                let n = wake_locked(procs, k, 1, u32::MAX);
                if n == 0 && k != (space.pml4, at) { wake_locked(procs, (space.pml4, at), 1, u32::MAX); }
            }
            return;
        }
    };
    for _ in 0..2048 {
        if entry & !1 == head || entry == 0 { break; }
        let next = word(entry & !1);
        if entry != pending { died(entry, false); }
        let Some(n) = next else { break };
        entry = n;
    }
    if pending != 0 { died(pending, true); }
}
