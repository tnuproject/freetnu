//! io_uring: a program writes the system calls it wants into a ring in memory
//! it shares with the kernel, and finds the results in another ring.
//!
//! Each entry is carried out by the system call of the same name, on behalf
//! of the task that submitted it: rights, limits and errors are the same. One
//! that would have to wait keeps the reason (`Block`) and stays in `pend`;
//! when that is over the call is made again, by the same task: on its next
//! way into or out of the kernel (`work`), and a sleeping one is woken for it
//! (`due`). What the entry points to besides the data (vectors, addresses,
//! message headers, times) is copied at submission, as programs expect, and
//! lent to the system call (`Lent`).
//!
//! There is no thread that watches the ring (SQPOLL): such a ring says that
//! its thread sleeps, so programs call io_uring_enter to wake it.
use super::*;
use crate::fs::devfile::{self, DevFile};
use crate::fs::file::{self, FileKind, POLLERR, POLLHUP, POLLIN, POLLOUT, POLL_ALL, POLL_EXACT};
use crate::mm::devmap::{self, Cache, DevPager, Fault};
use crate::mm::paging::{AddressSpace, Backing, Vma};
use crate::mm::{phys_to_virt, pmm};
use crate::proc::{Block, Gate, State};
use alloc::collections::{BTreeMap, VecDeque};
use alloc::sync::{Arc, Weak};
use core::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*};

const ECANCELED: i64 = -125; const ETIME: i64 = -62; const ENOBUFS: i64 = -105; const EINPROGRESS: i64 = -115; const EALREADY: i64 = -114;
const EISCONN: i64 = -106; const EBADFD: i64 = -77; const ENXIO: i64 = -6; const EOVERFLOW: i64 = -75; const ENFILE: i64 = -23;

// io_uring_setup
const SQPOLL: u32 = 1 << 1; const SQ_AFF: u32 = 1 << 2; const CQSIZE: u32 = 1 << 3; const CLAMP: u32 = 1 << 4; const ATTACH_WQ: u32 = 1 << 5;
const R_DISABLED: u32 = 1 << 6; const SUBMIT_ALL: u32 = 1 << 7; const SQE128: u32 = 1 << 10; const CQE32: u32 = 1 << 11;
const SINGLE_ISSUER: u32 = 1 << 12; const DEFER_TASKRUN: u32 = 1 << 13; const NO_SQARRAY: u32 = 1 << 16;
/// all up to DEFER_TASKRUN, and NO_SQARRAY
const SETUP: u32 = 0x3fff | NO_SQARRAY;
/// SINGLE_MMAP, NODROP, SUBMIT_STABLE, RW_CUR_POS, CUR_PERSONALITY, FAST_POLL, POLL_32BITS,
/// SQPOLL_NONFIXED, EXT_ARG, NATIVE_WORKERS, CQE_SKIP, LINKED_FILE, REG_REG_RING
const FEATURES: u32 = 0x3ff | 1 << 11 | 1 << 12 | 1 << 13;
// entries
const FIXED_FILE: u8 = 1; const DRAIN: u8 = 2; const LINK: u8 = 4; const HARDLINK: u8 = 8; const SELECT: u8 = 32; const SKIP_SUCCESS: u8 = 64;
// results
const F_BUFFER: u32 = 1; const F_MORE: u32 = 2; const F_NONEMPTY: u32 = 4; const F_NOTIF: u32 = 8; const F_BUF_MORE: u32 = 16;
// flags of the submission ring
const NEED_WAKEUP: u32 = 1; const CQ_OVERFLOW: u32 = 2;
// io_uring_enter
const GETEVENTS: u32 = 1; const EXT_ARG: u32 = 8; const REGISTERED_RING: u32 = 16; const ABS_TIMER: u32 = 32;

/// Descriptors that stand for the files of an entry (`Lent`): no program has
/// that many.
const FD1: u64 = 0x7fff_fff0;
const FD2: u64 = 0x7fff_fff1;

// ------------------------------------------------------------ memory

/// Pages the kernel and the program both see. They stay where they are.
struct Pages(Vec<u64>);
impl Pages {
    fn new(len: usize) -> Option<Arc<Pages>> {
        let mut p = Pages(Vec::new());
        for _ in 0..len.div_ceil(4096) { p.0.push(pmm::alloc_zeroed()?); }
        Some(Arc::new(p))
    }
    fn at(&self, off: usize) -> *mut u8 { unsafe { phys_to_virt(self.0[off / 4096]).add(off % 4096) } }
    fn word(&self, off: usize) -> &AtomicU32 { unsafe { &*(self.at(off) as *const AtomicU32) } }
}
impl Drop for Pages { fn drop(&mut self) { for &f in &self.0 { devmap::revoke(f); pmm::free(f); } } }
struct Pager(Arc<Pages>);
impl DevPager for Pager {
    fn fault(&self, sp: &AddressSpace, m: &Vma, addr: u64, _write: bool) -> Fault {
        let Backing::Dev { offset, .. } = &m.backing else { return Fault::Bus };
        let Some(&frame) = self.0.0.get(((offset + (addr - m.start)) / 4096) as usize) else { return Fault::Bus };
        if devmap::enter(sp, addr, frame, m.prot, Cache::Wb) { Fault::Done } else { Fault::Oom }
    }
}

// what is where in the first mapping
const SQ_HEAD: usize = 0; const SQ_TAIL: usize = 64; const CQ_HEAD: usize = 128; const CQ_TAIL: usize = 192; const SQ_MASK: usize = 256; const CQ_MASK: usize = 260;
const SQ_N: usize = 264; const CQ_N: usize = 268; const SQ_DROPPED: usize = 272; const SQ_FLAGS: usize = 276; const CQ_FLAGS: usize = 280; const CQ_OVER: usize = 284; const CQES: usize = 320;

/// What a task lends to a system call it makes for an entry: files in the
/// place of descriptors, and memory of the kernel in the place of its own.
#[derive(Default)]
pub struct Lent { files: [Option<FileRef>; 2], mem: (u64, u64) }
/// get_fd of a number that is not in the table.
pub fn lent_file(l: &Lent, fd: u64) -> Option<FileRef> { match fd { FD1 => l.files[0].clone(), FD2 => l.files[1].clone(), _ => None } }
/// An address that is not the program's: is it lent?
pub fn lent_mem(ptr: u64, len: usize) -> bool { proc::with_current(|p| { let (a, n) = p.uring.lent.mem; n != 0 && ptr >= a && ptr.checked_add(len as u64).is_some_and(|e| e <= a + n) }) }

/// What a task has to do with rings.
#[derive(Default)]
pub struct Mine {
    /// those with entries of its that wait
    rings: Vec<Weak<Ring>>,
    /// IORING_REGISTER_RING_FDS
    fds: Vec<Option<FileRef>>,
    /// io_uring_enter waits and has submitted this many
    pub entered: Option<u32>,
    pub lent: Lent,
    /// chains to carry out, and whether somebody further up is at it: one entry
    /// can start another chain, that one the next, and the stack is small
    todo: VecDeque<(Arc<Ring>, VecDeque<Op>)>,
    busy: bool,
}
impl Mine { pub fn waiting(&self) -> bool { !self.rings.is_empty() } }

// ------------------------------------------------------------ the ring

struct Group { list: VecDeque<(u64, u32, u16)>, ring: Option<BufRing> }
struct BufRing { addr: u64, own: Option<Arc<Pages>>, n: u32, head: u16, inc: bool }

#[derive(Default)]
struct St {
    /// those that wait, in the order in which they came
    pend: BTreeMap<u64, Op>,
    /// behind an entry that waits for all before it, and lets nothing pass
    held: VecDeque<VecDeque<Op>>,
    /// such an entry has begun and is not done
    wall: bool,
    over: VecDeque<[u64; 4]>,
    files: Option<Vec<Option<FileRef>>>,
    bufs: Option<Vec<(u64, u64)>>,
    groups: BTreeMap<u16, Group>,
    event: Option<(FileRef, bool)>,
    range: Option<(u32, u32)>,
    workers: [u32; 2],
}

pub struct Ring {
    flags: u32, sq_n: u32, cq_n: u32, array: usize,
    ring: Arc<Pages>, sqes: Arc<Pages>,
    st: Mutex<St>,
    /// what the entries of one task depend on
    gate: Mutex<(u32, Gate)>,
    // (read by `poll`, which runs with any lock held)
    head: AtomicU32, tail: AtomicU32, over: AtomicUsize, want: AtomicU32, done: AtomicU32, off: AtomicU32,
    /// results of timeouts (which timeouts do not count), and how many there
    /// were when a task began to wait: one more ends its waiting
    times: AtomicU32, timed: AtomicU32,
    /// SINGLE_ISSUER: the only task that may use it; 0: any
    owner: AtomicU32,
    /// there are entries of tasks that have ended
    left: AtomicU32,
}

/// Entries that wait, in all rings.
static IDS: AtomicU64 = AtomicU64::new(0);
/// How many may wait in one ring, and how many results are kept that do not fit.
const MOST: usize = 1 << 17;
static WAITING: AtomicUsize = AtomicUsize::new(0);
pub fn any() -> bool { WAITING.load(Relaxed) != 0 }

struct RingFile(Arc<Ring>);
impl DevFile for RingFile {
    fn label(&self) -> String { String::from("anon_inode:[io_uring]") }
    fn poll(&self) -> u16 {
        let r = &self.0;
        let n = r.ready();
        (if n > 0 { POLLIN } else { 0 }) | (if r.sq_left() < r.sq_n { POLLOUT } else { 0 }) | if n >= r.want.load(Relaxed) || r.times.load(Relaxed) != r.timed.load(Relaxed) { POLL_ALL } else { 0 }
    }
    fn edge(&self) -> u64 { self.0.done.load(Relaxed) as u64 }
    fn stamp(&self) -> Option<u64> { Some(Arc::as_ptr(&self.0) as u64) }
    fn any(&self) -> Option<&dyn core::any::Any> { Some(self) }
    fn mmap(&self, off: u64, len: u64, _prot: u32, shared: bool) -> Result<Backing, i64> {
        if !shared { return Err(EINVAL); }
        let p = match off & 0xf800_0000 {
            0 | 0x800_0000 if off & 0x7ff_ffff == 0 => self.0.ring.clone(),
            0x1000_0000 if off & 0x7ff_ffff == 0 => self.0.sqes.clone(),
            0x8000_0000 => match self.0.st.lock().groups.get(&((off >> 16) as u16 & 0x7ff)).and_then(|g| g.ring.as_ref()).and_then(|r| r.own.clone()) { Some(p) => p, None => return Err(EINVAL) },
            _ => return Err(EINVAL),
        };
        if len > p.0.len() as u64 * 4096 { return Err(EINVAL); }
        Ok(Backing::Dev { obj: Arc::new(Pager(p)), offset: 0 })
    }
}
impl Drop for RingFile {
    fn drop(&mut self) {
        // nobody can see the results any more
        let (pend, held) = { let mut g = self.0.st.lock(); (core::mem::take(&mut g.pend), core::mem::take(&mut g.held)) };
        WAITING.fetch_sub(pend.len(), Relaxed);
        drop((pend, held));
    }
}

fn ring_of(f: &FileRef) -> Option<Arc<Ring>> {
    let d = match &f.lock().kind { FileKind::Dev(d) => d.clone(), _ => return None };
    let r = d.any()?.downcast_ref::<RingFile>()?.0.clone();
    Some(r)
}

impl Ring {
    /// Results so far, as timeouts count them.
    fn count(&self) -> u32 { self.done.load(Relaxed).wrapping_sub(self.times.load(Relaxed)) }
    fn foreign(&self) -> bool { self.flags & SQPOLL == 0 && self.owner.load(Relaxed) != 0 && self.owner.load(Relaxed) != proc::current_pid() }
    fn sq_left(&self) -> u32 { self.ring.word(SQ_TAIL).load(Acquire).wrapping_sub(self.head.load(Relaxed)) }
    /// Results the program has not taken.
    fn ready(&self) -> u32 { self.tail.load(Relaxed).wrapping_sub(self.ring.word(CQ_HEAD).load(Acquire)).min(self.cq_n).saturating_add(self.over.load(Relaxed) as u32) }

    /// A result. If the ring is full, it is kept until there is room.
    fn post(self: &Arc<Self>, data: u64, res: i64, flags: u32, extra: [u64; 2]) -> bool { let fit = self.enter(data, res, flags, extra); self.tell(); fit }
    /// (false: it is lost, there are too many already)
    fn enter(self: &Arc<Self>, data: u64, res: i64, flags: u32, extra: [u64; 2]) -> bool {
        self.done.fetch_add(1, Relaxed);
        {
            let mut g = self.st.lock();
            if g.over.is_empty() && self.room() { self.put([data, res as i32 as u32 as u64 | (flags as u64) << 32, extra[0], extra[1]]); true } else {
                if g.over.len() >= 2 * MOST { self.ring.word(CQ_OVER).fetch_add(1, Relaxed); return false; }
                g.over.push_back([data, res as i32 as u32 as u64 | (flags as u64) << 32, extra[0], extra[1]]);
                self.over.store(g.over.len(), Relaxed);
                self.ring.word(SQ_FLAGS).fetch_or(CQ_OVERFLOW, Release);
                true
            }
        }
    }
    fn room(&self) -> bool { self.tail.load(Relaxed).wrapping_sub(self.ring.word(CQ_HEAD).load(Acquire)) < self.cq_n }
    fn put(&self, c: [u64; 4]) {
        let (t, big) = (self.tail.load(Relaxed), self.flags & CQE32 != 0);
        let p = self.ring.at(CQES + (t & (self.cq_n - 1)) as usize * if big { 32 } else { 16 }) as *mut u64;
        unsafe { for (i, v) in c.iter().enumerate().take(if big { 4 } else { 2 }) { p.add(i).write_volatile(*v); } }
        self.tail.store(t.wrapping_add(1), Relaxed);
        self.ring.word(CQ_TAIL).store(t.wrapping_add(1), Release);
    }
    /// Results that did not fit before.
    fn flush(&self) {
        if self.over.load(Relaxed) == 0 { return; }
        let mut g = self.st.lock();
        while self.room() { match g.over.pop_front() { Some(c) => self.put(c), None => break } }
        self.over.store(g.over.len(), Relaxed);
        if g.over.is_empty() { self.ring.word(SQ_FLAGS).fetch_and(!CQ_OVERFLOW, Release); }
    }
    /// Wake those who wait for a result.
    fn tell(self: &Arc<Self>) {
        proc::stamp(proc::stamp_of(Arc::as_ptr(self) as u64));
        let e = match &self.st.lock().event { Some((f, _)) if self.ring.word(CQ_FLAGS).load(Relaxed) & 1 == 0 => f.clone(), _ => return };
        file::write(&e, &1u64.to_le_bytes());
        file::touched(&e);
    }

    fn file(&self, i: i32) -> Option<FileRef> { self.st.lock().files.as_ref()?.get(i as usize)?.clone() }
    /// Put a file among the registered ones: `at` is their number plus one, or
    /// !0 for any free one. The result for the entry.
    fn place(&self, f: FileRef, at: u32) -> i64 {
        let old;
        let r = {
            let mut g = self.st.lock();
            let range = g.range;
            let Some(v) = &mut g.files else { return if at == !0 { ENFILE } else { ENXIO } };
            let i = if at == !0 {
                let (a, n) = range.map_or((0, v.len()), |r| (r.0 as usize, r.1 as usize));
                match v.iter().enumerate().skip(a).take(n).find(|(_, f)| f.is_none()) { Some((i, _)) => i, None => return ENFILE }
            } else { at as usize - 1 };
            let Some(s) = v.get_mut(i) else { return EINVAL };
            old = s.replace(f);
            if at == !0 { i as i64 } else { 0 }
        };
        drop(old);
        r
    }

    /// A buffer of a group for up to `len` bytes (0: all of it).
    fn pick(&self, group: u16, len: u32) -> Result<(u64, u32, u16), i64> {
        let (b, at) = {
            let g = self.st.lock();
            let g = g.groups.get(&group).ok_or(ENOBUFS)?;
            match &g.ring {
                None => (*g.list.front().ok_or(ENOBUFS)?, 0),
                Some(r) => {
                    let base = match &r.own { Some(p) => (0, Some(p.clone())), None => (r.addr, None) };
                    let head = r.head;
                    let slot = (head as u32 & (r.n - 1)) as usize * 16;
                    let e: ([u8; 2], [u8; 16]) = match &base.1 {
                        Some(p) => unsafe { ((p.at(14) as *const [u8; 2]).read_volatile(), (p.at(slot) as *const [u8; 16]).read_volatile()) },
                        None => (get(base.0 + 14)?, get(base.0 + slot as u64)?),
                    };
                    if u16::from_le_bytes(e.0) == head { return Err(ENOBUFS); }
                    let q = e.1;
                    ((u64::from_le_bytes(q[..8].try_into().unwrap()), u32::from_le_bytes(q[8..12].try_into().unwrap()), u16::from_le_bytes([q[12], q[13]])), 1)
                }
            }
        };
        let _ = at;
        Ok((b.0, if len == 0 { b.1 } else { b.1.min(len) }, b.2))
    }
    /// `n` bytes went into the buffer `pick` gave: the flags for the result.
    fn used(&self, group: u16, bid: u16, n: u32) -> u32 {
        let mut f = F_BUFFER | (bid as u32) << 16;
        let mut g = self.st.lock();
        let Some(g) = g.groups.get_mut(&group) else { return f };
        match &mut g.ring {
            None => { g.list.pop_front(); }
            Some(r) => {
                if r.inc {
                    let slot = (r.head as u32 & (r.n - 1)) as usize * 16;
                    let e: Option<(u64, u32)> = match &r.own { Some(p) => Some(unsafe { ((p.at(slot) as *const u64).read_volatile(), (p.at(slot + 8) as *const u32).read_volatile()) }), None => get::<u64>(r.addr + slot as u64).ok().zip(get::<u32>(r.addr + slot as u64 + 8).ok()) };
                    if let Some((a, l)) = e {
                        if n < l {
                            match &r.own { Some(p) => unsafe { (p.at(slot) as *mut u64).write_volatile(a + n as u64); (p.at(slot + 8) as *mut u32).write_volatile(l - n); }, None => { let _ = put(r.addr + slot as u64, a + n as u64); let _ = put(r.addr + slot as u64 + 8, l - n); } }
                            f |= F_BUF_MORE;
                            return f;
                        }
                    }
                }
                r.head = r.head.wrapping_add(1);
            }
        }
        f
    }
}

// ------------------------------------------------------------ entries

pub struct Op {
    e: [u8; 64],
    id: u64,
    pid: u32,
    files: [Option<FileRef>; 2],
    /// copies of what the entry points to
    mem: Vec<u8>,
    wait: Option<Block>,
    /// what a system call that is made again remembers (Process)
    keep: (u64, (usize, u64, u64), Option<(FileRef, u64)>),
    /// the entries that follow when this one is done
    link: VecDeque<Op>,
    /// a time limit: when, and the entry it came from
    limit: Option<(u64, u64, u8)>,
    /// a time (ms), or a count of results
    at: u64, count: Option<(u32, u32)>,
    again: u32,
    /// what was reported already (poll, more than once)
    seen: Option<(u64, u64)>,
    started: bool,
}

enum Out { Done(i64, u32), More(i64, u32), Wait(Block) }
use Out::*;

impl Op {
    fn code(&self) -> u8 { self.e[0] }
    fn flags(&self) -> u8 { self.e[1] }
    fn u16(&self, o: usize) -> u16 { u16::from_le_bytes([self.e[o], self.e[o + 1]]) }
    fn u32(&self, o: usize) -> u32 { u32::from_le_bytes(self.e[o..o + 4].try_into().unwrap()) }
    fn u64(&self, o: usize) -> u64 { u64::from_le_bytes(self.e[o..o + 8].try_into().unwrap()) }
    fn prio(&self) -> u16 { self.u16(2) }
    fn fd(&self) -> i32 { self.u32(4) as i32 }
    fn off(&self) -> u64 { self.u64(8) }
    fn addr(&self) -> u64 { self.u64(16) }
    fn len(&self) -> u32 { self.u32(24) }
    fn rw(&self) -> u32 { self.u32(28) }
    fn data(&self) -> u64 { self.u64(32) }
    fn buf(&self) -> u16 { self.u16(40) }
    fn slot(&self) -> u32 { self.u32(44) }
    /// The time a timeout was given.
    fn time(&self) -> [i64; 2] { let w = |o: usize| i64::from_le_bytes(self.mem[o..o + 8].try_into().unwrap()); [w(0), w(8)] }
    fn lent(&self) -> u64 { self.mem.as_ptr() as u64 }
    /// Is `fd` a descriptor of a file the entry works on?
    fn on_file(&self) -> bool { matches!(self.code(), 1..=6 | 8..=10 | 13 | 16 | 17 | 22..=24 | 26 | 27 | 29 | 30 | 33 | 34 | 40 | 41 | 43 | 46..=49 | 54..=57 | 59..=61) }
}

/// Which entries there are.
fn known(code: u8) -> bool { matches!(code, 0..=49 | 54..=57 | 59..=62) }

fn time_ms(b: [i64; 2]) -> Result<u64, i64> { if b[0] < 0 || b[1] < 0 { return Err(EINVAL); } Ok((b[0] as u64).saturating_mul(1000).saturating_add((b[1] as u64).div_ceil(1_000_000))) }
/// When a time given with these flags (IORING_TIMEOUT_ABS, REALTIME) is, in ms of uptime.
fn moment(b: [i64; 2], flags: u32) -> Result<u64, i64> {
    let t = time_ms(b)?;
    let now = crate::arch::pit::uptime_ms();
    if flags & 1 == 0 { return Ok(now.saturating_add(t)); }
    let clock = if flags & 8 != 0 { crate::time::now_ns() / 1_000_000 } else if flags & 4 != 0 { now + crate::time::slept_us() / 1000 } else { now };
    Ok(now.saturating_add(t.saturating_sub(clock)))
}

/// Check an entry and copy what it points to.
fn prep(op: &mut Op) -> Result<(), i64> {
    let c = op.code();
    if !known(c) || op.flags() & 0x80 != 0 || op.u16(42) != 0 { return Err(EINVAL); }
    // what an operation does not use must be zero
    let prio = op.prio();
    let zero = match c {
        // the class and the level of the I/O priority
        1 | 2 | 4 | 5 | 22 | 23 | 49 | 60 | 61 => prio >> 13 > 3 || prio >> 13 == 0 && prio != 0,
        9 | 10 | 13 | 26 | 27 | 47 | 48 => false,
        _ => prio != 0,
    } || match c {
        55 => op.rw() != 0 || op.addr() != 0 || op.len() != 0 || op.buf() != 0 || op.slot() != 0,
        56 => op.len() != 0 || op.buf() != 0 || op.rw() != 0 || op.slot() != 0,
        57 => op.addr() != 0 || op.off() != 0 || op.buf() != 0 || op.rw() != 0 || op.slot() != 0,
        54 => op.off() != 0 || op.addr() != 0 || op.len() != 0 || op.buf() != 0 || op.slot() != 0 || op.rw() & !1 != 0,
        7 | 12 | 14 => op.buf() != 0 || op.slot() != 0,
        15 => op.off() != 0 || op.buf() != 0 || op.slot() != 0,
        11 => op.buf() != 0 || op.slot() != 0,
        _ => false,
    };
    if zero { return Err(EINVAL); }
    if op.flags() & SELECT != 0 && !matches!(c, 1 | 10 | 22 | 27 | 49) { return Err(EOPNOTSUPP); }
    let bytes = |a: u64, n: usize| -> Result<Vec<u8>, i64> { Ok(uslice(a, n)?.to_vec()) };
    match c {
        // READV, WRITEV, their relatives
        1 | 2 | 60 | 61 => { if op.len() > 1024 { return Err(EINVAL); } op.mem = bytes(op.addr(), op.len() as usize * 16)?; }
        // SENDMSG, RECVMSG, SENDMSG_ZC: the header, then its vector
        9 | 10 | 48 => {
            let mut m = bytes(op.addr(), 56)?;
            let n = u64::from_le_bytes(m[24..32].try_into().unwrap());
            if n > 1024 { return Err(-90); }
            if op.flags() & SELECT != 0 && n > 1 || c == 10 && op.prio() & 2 != 0 && (op.flags() & SELECT == 0 || op.rw() & 0x100 != 0) { return Err(EINVAL); }
            m.extend_from_slice(&bytes(u64::from_le_bytes(m[16..24].try_into().unwrap()), n as usize * 16)?);
            // (its address is known now)
            let at = m.as_ptr() as u64 + 56;
            m[16..24].copy_from_slice(&at.to_le_bytes());
            op.mem = m;
        }
        11 | 15 => {
            let f = op.rw();
            if op.len() != 1 || f & 0xc == 0xc || f & !0x6d != 0 { return Err(EINVAL); }
            op.mem = bytes(op.addr(), 16)?;
            time_ms(op.time())?;
            if f & 0x40 != 0 { if f & 1 != 0 { return Err(EINVAL); } op.again = if op.off() == 0 { !0 } else { op.off() as u32 }; }
        }
        12 if op.rw() & 2 != 0 || op.rw() & 16 != 0 => { op.at = moment(get(op.off())?, op.rw())?; }
        16 | 56 => op.mem = bytes(op.addr(), (op.off() as usize).min(128))?,
        29 if op.addr() != 0 => op.mem = bytes(op.addr(), 12)?,
        // where a splice begins and ends: the call wants to be told where that is
        26 | 47 if op.off() != 0 => { let n = op.u16(44) as usize; if n > 128 { return Err(EINVAL); } op.mem = bytes(op.off(), n)?; }
        30 => { op.mem = op.addr().to_le_bytes().to_vec(); op.mem.extend_from_slice(&op.off().to_le_bytes()); }
        46 => { if op.u32(8) > 3 { return Err(EOPNOTSUPP); } op.mem = op.u32(44).to_le_bytes().to_vec(); op.mem.extend_from_slice(&[0; 4]); }
        _ => {}
    }
    if matches!(c, 26 | 27 | 47) && op.prio() & !(1 | 2 | 4 | 8) != 0 { return Err(EINVAL); }
    if matches!(c, 27 | 49) && (op.prio() & 2 != 0 || c == 49) && op.flags() & SELECT == 0 { return Err(EINVAL); }
    Ok(())
}

/// Is what it waited for there?
fn ready(r: &Ring, op: &Op, now: u64) -> bool {
    if op.limit.is_some_and(|l| now >= l.0) { return true; }
    if op.code() == 11 { return now >= op.at || op.count.is_some_and(|c| r.count().wrapping_sub(c.0) >= c.1); }
    match &op.wait {
        Some(b) => {
            if let (Some(seen), Block::Files(f, _)) = (&op.seen, b) { if f.iter().all(|(f, _)| file::edge(f) == *seen) { return false; } }
            proc::block_over(b)
        }
        None => true,
    }
}

/// One system call for `op`, on the files and the memory it lends.
fn call(op: &mut Op, n: u64, a: [u64; 6]) -> Out {
    let keep = core::mem::take(&mut op.keep);
    let lent = Lent { files: op.files.clone(), mem: (op.lent(), op.mem.len() as u64) };
    let mine = proc::with_current(|p| { p.uring.lent = lent; (core::mem::replace(&mut p.deadline, keep.0), core::mem::replace(&mut p.saving, keep.1), core::mem::replace(&mut p.opening, keep.2)) });
    proc::call_event(n, a[0]);
    let mut tf: TrapFrame = unsafe { core::mem::zeroed() };
    tf.rax = n;
    let r = route(&mut tf, n, a);
    let (block, keep) = proc::with_current(|p| {
        p.uring.lent = Lent::default();
        let b = match core::mem::replace(&mut p.state, State::Running) { State::Blocked(b) => Some(b), s => { p.state = s; None } };
        (b, (core::mem::replace(&mut p.deadline, mine.0), core::mem::replace(&mut p.saving, mine.1), core::mem::replace(&mut p.opening, mine.2)))
    });
    match block { Some(b) => { op.keep = keep; Wait(b) } None => Done(r, 0) }
}

/// The same, for a file that does not wait by itself (O_NONBLOCK): an entry
/// waits all the same, unless it says that it does not want to.
fn waiting(op: &mut Op, n: u64, a: [u64; 6], ev: u16, dont: bool) -> Out {
    match call(op, n, a) {
        Done(EAGAIN, _) if !dont => match &op.files[0] { Some(f) if pollable(f) => Wait(Block::Files(alloc::vec![(f.clone(), ev)], 0)), _ => Done(EAGAIN, 0) },
        o => o,
    }
}
fn pollable(f: &FileRef) -> bool { !matches!(&f.lock().kind, FileKind::Node(n) if matches!(n.inner.lock().kind, vfs::Kind::File(_) | vfs::Kind::Shm(_) | vfs::Kind::Dir(_))) }
/// Has it positions one can read at?
fn seekable(f: &FileRef) -> bool {
    match &f.lock().kind { FileKind::Snapshot(_) => true, FileKind::Node(n) => matches!(n.inner.lock().kind, vfs::Kind::File(_) | vfs::Kind::Shm(_) | vfs::Kind::Dir(_) | vfs::Kind::Dev(vfs::Device::Blk(_) | vfs::Device::Fb)), _ => false }
}

/// The new descriptor `r` of an entry that wants it among the registered files.
fn keep_fd(ring: &Ring, op: &Op, o: Out) -> Out {
    let Done(fd, f) = o else { return o };
    if fd < 0 || op.slot() == 0 { return Done(fd, f); }
    match take_fd(fd as u64) { Some(file) => Done(ring.place(file, op.slot()), f), None => Done(EBADF, 0) }
}
fn take_fd(fd: u64) -> Option<FileRef> { let files = proc::with_current(|p| p.files.clone()); let f = files.lock().fds.get_mut(fd as usize)?.take(); f }

fn exec(ring: &Arc<Ring>, op: &mut Op) -> Out {
    let c = op.code();
    if op.on_file() && op.files[0].is_none() {
        let f = if op.flags() & FIXED_FILE != 0 { ring.file(op.fd()) } else { get_fd(op.fd() as i64 as u64).ok() };
        if f.is_none() { return Done(EBADF, 0); }
        op.files[0] = f;
    }
    let (fd, addr, off, len, rw) = (FD1, op.addr(), op.off(), op.len() as u64, op.rw() as u64);
    let dir = op.fd() as i64 as u64;
    let fixed = matches!(c, 4 | 5) || matches!(c, 26 | 27 | 47) && op.prio() & 4 != 0;
    if fixed {
        let ok = ring.st.lock().bufs.as_ref().and_then(|b| b.get(op.buf() as usize).copied()).is_some_and(|(a, n)| addr >= a && addr.checked_add(len).is_some_and(|e| e <= a + n));
        if !ok { return Done(EFAULT, 0); }
    }
    match c {
        0 => Done(if rw & 1 != 0 { op.len() as i32 as i64 } else { 0 }, 0),
        // READV, WRITEV, READ_FIXED, WRITE_FIXED, READ, WRITE, READ_MULTISHOT, READV_FIXED, WRITEV_FIXED
        1 | 2 | 4 | 5 | 22 | 23 | 49 | 60 | 61 => {
            let write = matches!(c, 2 | 5 | 23 | 61);
            let vec = matches!(c, 1 | 2 | 60 | 61);
            let cur = off == !0 || !seekable(op.files[0].as_ref().unwrap());
            if c == 49 && !pollable(op.files[0].as_ref().unwrap()) { return Done(EBADFD, 0); }
            let (mut a, mut n, mut bid) = (addr, len, None);
            if op.flags() & SELECT != 0 {
                let want = if vec { u64::from_le_bytes(op.mem.get(8..16).map_or([0; 8], |b| b.try_into().unwrap())) as u32 } else { op.len() };
                match ring.pick(op.buf(), want) { Ok(b) => { a = b.0; n = b.1 as u64; bid = Some(b.2); } Err(e) => return Done(e, 0) }
            }
            let ev = if write { POLLOUT } else { POLLIN };
            let dont = rw & 8 != 0; // RWF_NOWAIT
            let o = if vec && bid.is_none() || rw != 0 {
                if !vec || bid.is_some() { op.mem = [a.to_le_bytes(), n.to_le_bytes()].concat(); n = 1; }
                let v = op.lent();
                waiting(op, if write { 328 } else { 327 }, [fd, v, n, if cur { !0 } else { off }, 0, rw], ev, dont)
            } else if cur { waiting(op, write as u64, [fd, a, n, 0, 0, 0], ev, dont) } else { waiting(op, if write { 18 } else { 17 }, [fd, a, n, off, 0, 0], ev, dont) };
            match (o, bid) {
                (Done(r, _), Some(b)) if r >= 0 => { let f = ring.used(op.buf(), b, r as u32); if c == 49 && r > 0 { More(r, f) } else { Done(r, f) } }
                (o, _) => o,
            }
        }
        3 => call(op, if rw & 1 != 0 { 75 } else { 74 }, [fd, 0, 0, 0, 0, 0]),
        6 => {
            let f = op.files[0].clone().unwrap();
            let ev = op.rw() as u16;
            let r = file::poll(&f) & (ev | POLLERR | POLLHUP) & 0x3fff;
            let edge = file::edge(&f);
            // (the eventfd that the ring itself writes to: an event of an event of...)
            let own = op.len() & 1 != 0 && ring.st.lock().event.as_ref().is_some_and(|e| Arc::ptr_eq(&e.0, &f)) || super::super::fs::epoll::holds(&f, |f| ring_of(f).is_some());
            if op.len() & 1 == 0 || own { return if r != 0 { Done(r as i64, 0) } else { Wait(Block::Files(alloc::vec![(f, ev)], 0)) }; }
            if r != 0 && op.seen != Some(edge) { op.seen = Some(edge); return More(r as i64, 0); }
            Wait(Block::Files(alloc::vec![(f, ev)], 0))
        }
        // POLL_REMOVE, and changes
        7 => {
            let up = op.len();
            let Some(mut t) = take(ring, |o| o.code() == 6 && o.data() == addr) else { return Done(ENOENT, 0) };
            if up & 6 == 0 { cancel(ring, t); return Done(0, 0); }
            if up & 2 != 0 { t.e[28..32].copy_from_slice(&op.rw().to_le_bytes()); if up & 1 != 0 { t.e[24] |= 1; } }
            if up & 4 != 0 { t.e[32..40].copy_from_slice(&off.to_le_bytes()); }
            t.wait = None;
            t.seen = None;
            hold(ring, t);
            Done(0, 0)
        }
        8 => call(op, 277, [fd, off, len, rw, 0, 0]),
        10 if op.prio() & 2 != 0 => {
            // struct io_uring_recvmsg_out, the name, the control data, what came
            let (a, n, bid) = match ring.pick(op.buf(), 0) { Ok(b) => b, Err(e) => return Done(e, 0) };
            let h: [u64; 7] = match get(addr) { Ok(h) => h, Err(e) => return Done(e, 0) };
            let (name, ctl) = (h[1] as u32 as u64, h[5]);
            let head = 16 + name + ctl;
            if name > 128 || ctl > 1 << 16 || (n as u64) < head { return Done(EFAULT, 0); }
            let mut m = alloc::vec![0u8; 72];
            for (o, v) in [(0, if name != 0 { a + 16 } else { 0 }), (8, name), (24, 1), (32, if ctl != 0 { a + 16 + name } else { 0 }), (40, ctl), (56, a + head), (64, n as u64 - head)] { m[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
            let v = m.as_ptr() as u64 + 56;
            m[16..24].copy_from_slice(&v.to_le_bytes());
            op.mem = m;
            let m = op.lent();
            return match waiting(op, 47, [fd, m, rw, 0, 0, 0], POLLIN, rw & 0x40 != 0) {
                Done(r, _) if r >= 0 => {
                    let w = |o: usize| u32::from_le_bytes(op.mem[o..o + 4].try_into().unwrap());
                    if let Err(e) = put(a, [w(8), w(40), r as u32, w(48)]) { return Done(e, 0); }
                    let got = head + (r as u64).min(n as u64 - head);
                    // (nothing more comes from a stream that has ended)
                    let f = ring.used(op.buf(), bid, got as u32) | nonempty(op);
                    if r == 0 && w(8) == 0 { Done(got as i64, f) } else { More(got as i64, f) }
                }
                o => o,
            };
        }
        9 | 10 | 48 => {
            let m = op.lent();
            let mut bid = None;
            if op.flags() & SELECT != 0 {
                let want = op.mem.get(64..72).map_or(0, |b| u64::from_le_bytes(b.try_into().unwrap())) as u32;
                let b = match ring.pick(op.buf(), want) { Ok(b) => b, Err(e) => return Done(e, 0) };
                if op.mem.len() < 72 { return Done(EINVAL, 0); }
                op.mem[56..64].copy_from_slice(&b.0.to_le_bytes());
                op.mem[64..72].copy_from_slice(&(b.1 as u64).to_le_bytes());
                bid = Some(b.2);
            }
            let o = waiting(op, if c == 10 { 47 } else { 46 }, [fd, m, rw, 0, 0, 0], if c == 10 { POLLIN } else { POLLOUT }, rw & 0x40 != 0);
            if let Done(r, _) = o {
                if c == 10 && r >= 0 {
                    // the lengths and flags go to the program's own header
                    for (at, n) in [(8, 4), (40, 8), (48, 4)] { if let Err(e) = put_bytes(addr + at, &op.mem[at as usize..at as usize + n]) { return Done(e, 0); } }
                    return Done(r, bid.map_or(0, |b| ring.used(op.buf(), b, r as u32)) | nonempty(op));
                }
                if c == 48 { return zc(ring, op, r); }
            }
            o
        }
        // (its time has come, or the results it counts)
        11 => {
            let now = crate::arch::pit::uptime_ms();
            if !op.started {
                op.started = true;
                op.at = moment(op.time(), op.rw()).unwrap_or(now);
                if op.again == 0 && off != 0 { op.count = Some((ring.count(), off as u32)); }
            }
            if op.count.is_some_and(|c| ring.count().wrapping_sub(c.0) >= c.1) { return Done(0, 0); }
            if now < op.at { return Wait(Block::Until(op.at)); }
            if op.again > 1 {
                if op.again != !0 { op.again -= 1; }
                op.at = now.max(op.at + time_ms(op.time()).unwrap_or(1).max(1));
                return More(ETIME, 0);
            }
            Done(ETIME, 0)
        }
        12 => {
            let link = rw & 16 != 0;
            if rw & 18 != 0 {
                let at = op.at;
                let mut g = ring.st.lock();
                let hit = if link { g.pend.values_mut().find_map(|o| o.limit.as_mut().filter(|l| l.1 == addr)).map(|l| l.0 = at) } else { g.pend.values_mut().find(|o| o.code() == 11 && o.data() == addr).map(|o| { o.at = at; o.wait = Some(Block::Until(at)); }) };
                ring.gate.lock().1.forget();
                drop(g);
                return Done(if hit.is_some() { 0 } else { ENOENT }, 0);
            }
            match take(ring, |o| o.code() == 11 && o.data() == addr) { Some(t) => { cancel(ring, t); Done(0, 0) } None => Done(ENOENT, 0) }
        }
        13 => {
            if op.slot() != 0 && (rw & 0x80000 != 0 || op.prio() & 1 != 0 && op.slot() != !0) { return Done(EINVAL, 0); }
            let o = waiting(op, 288, [fd, addr, off, rw, 0, 0], POLLIN, op.prio() & 2 != 0);
            let multi = op.prio() & 1 != 0;
            match keep_fd(ring, op, o) { Done(r, _) if multi && r >= 0 => More(r, 0), o => o }
        }
        14 => {
            let f = op.rw();
            let file = if f & 2 != 0 { let f = if f & 8 != 0 { ring.file(op.fd()) } else { get_fd(op.fd() as i64 as u64).ok() }; if f.is_none() { return Done(EBADF, 0); } f } else { None };
            Done(cancel_all(ring, f, addr, file, op.len() as u8), 0)
        }
        16 => {
            let a = op.lent();
            match call(op, 42, [fd, a, op.mem.len() as u64, 0, 0, 0]) {
                Done(EINPROGRESS | EALREADY, _) => { op.started = true; Wait(Block::Files(alloc::vec![(op.files[0].clone().unwrap(), POLLOUT)], 0)) }
                Done(EISCONN, _) if op.started => Done(0, 0),
                Wait(b) => { op.started = true; Wait(b) }
                o => o,
            }
        }
        17 => call(op, 285, [fd, len, off, addr, 0, 0]),
        18 => { let o = call(op, 257, [dir, addr, rw, len, 0, 0]); keep_fd(ring, op, o) }
        19 => {
            if op.slot() != 0 {
                if op.fd() != 0 { return Done(EINVAL, 0); }
                let f = { let mut g = ring.st.lock(); match &mut g.files { Some(v) => match v.get_mut(op.slot() as usize - 1) { Some(f) => f.take(), None => return Done(EINVAL, 0) }, None => return Done(ENXIO, 0) } };
                if let Some(f) = &f { file::touched(f); }
                return Done(if f.is_some() { 0 } else { EBADF }, 0);
            }
            if get_fd(dir).ok().and_then(|f| ring_of(&f)).is_some() { return Done(EBADF, 0); }
            call(op, 3, [dir, 0, 0, 0, 0, 0])
        }
        20 => Done(files_update(ring, op.off() as u32, addr, len as u32), 0),
        21 => call(op, 332, [dir, addr, rw, len, off, 0]),
        24 => call(op, 221, [fd, off, len, rw, 0, 0]),
        25 => call(op, 28, [addr, len, rw, 0, 0, 0]),
        26 | 47 => {
            let to = [if off != 0 { op.lent() } else { 0 }, op.mem.len() as u64];
            let o = waiting(op, 44, [fd, addr, len, rw, to[0], to[1]], POLLOUT, rw & 0x40 != 0);
            match o { Done(r, _) if c == 47 => zc(ring, op, r), o => o }
        }
        27 => {
            let (mut a, mut n, mut bid) = (addr, len, None);
            if op.flags() & SELECT != 0 { match ring.pick(op.buf(), op.len()) { Ok(b) => { a = b.0; n = b.1 as u64; bid = Some(b.2); } Err(e) => return Done(e, 0) } }
            match waiting(op, 45, [fd, a, n, rw, 0, 0], POLLIN, rw & 0x40 != 0) {
                Done(r, _) if r >= 0 => {
                    let f = nonempty(op) | if let Some(b) = bid { if r > 0 { ring.used(op.buf(), b, r as u32) } else { 0 } } else { 0 };
                    if op.prio() & 2 != 0 && r > 0 { More(r, f) } else { Done(r, f) }
                }
                o => o,
            }
        }
        28 => { let o = call(op, 437, [dir, addr, off, len, 0, 0]); keep_fd(ring, op, o) }
        29 => { let e = if op.mem.is_empty() { 0 } else { op.lent() }; call(op, 233, [fd, len, off as i32 as i64 as u64, e, 0, 0]) }
        30 | 33 => {
            if op.files[1].is_none() {
                op.files[1] = if rw >> 31 != 0 { ring.file(op.slot() as i32) } else { get_fd(op.slot() as i32 as i64 as u64).ok() };
                if op.files[1].is_none() { return Done(EBADF, 0); }
            }
            let f = rw & 0x7fff_ffff;
            if c == 33 && (addr != 0 || off != 0) { return Done(EINVAL, 0); }
            if c == 33 { return call(op, 276, [FD2, fd, len, f, 0, 0]); }
            let m = op.lent();
            call(op, 275, [FD2, if addr == !0 { 0 } else { m }, fd, if off == !0 { 0 } else { m + 8 }, len, f])
        }
        // PROVIDE_BUFFERS, REMOVE_BUFFERS
        31 | 32 => {
            let n = op.fd();
            if n <= 0 || n > 65536 || c == 31 && (len == 0 || addr.checked_add(len * n as u64).is_none()) { return Done(EINVAL, 0); }
            let mut g = ring.st.lock();
            if c == 32 {
                let Some(b) = g.groups.get_mut(&op.buf()) else { return Done(ENOENT, 0) };
                if b.ring.is_some() { return Done(EINVAL, 0); }
                let k = b.list.len().min(n as usize);
                b.list.drain(..k);
                return Done(k as i64, 0);
            }
            if off + n as u64 > 65536 { return Done(-7, 0); }
            let b = g.groups.entry(op.buf()).or_insert_with(|| Group { list: VecDeque::new(), ring: None });
            if b.ring.is_some() { return Done(EINVAL, 0); }
            for i in 0..n as u64 { b.list.push_back((addr + i * len, len as u32, (off + i) as u16)); }
            Done(0, 0)
        }
        34 => call(op, 48, [fd, len, 0, 0, 0, 0]),
        35 => call(op, 316, [dir, addr, len as i32 as i64 as u64, off, rw, 0]),
        36 => call(op, 263, [dir, addr, rw, 0, 0, 0]),
        37 => call(op, 258, [dir, addr, len, 0, 0, 0]),
        38 => call(op, 266, [addr, dir, off, 0, 0, 0]),
        39 => call(op, 265, [dir, addr, len as i32 as i64 as u64, off, rw, 0]),
        40 => {
            let Some(to) = op.files[0].as_ref().and_then(ring_of) else { return Done(EBADFD, 0) };
            if to.off.load(Relaxed) != 0 { return Done(EBADFD, 0); }
            let (mut res, flags) = (op.len() as i32 as i64, if rw & 2 != 0 { op.slot() } else { 0 });
            match addr {
                0 => {}
                1 => {
                    let Some(f) = ring.file(op.u64(48) as i32) else { return Done(EBADF, 0) };
                    if op.slot() == 0 { return Done(EINVAL, 0); }
                    res = to.place(f, op.slot());
                    if res < 0 || rw & 1 != 0 { return Done(res, 0); }
                }
                _ => return Done(EINVAL, 0),
            }
            Done(if to.post(off, res, flags, [0; 2]) { if addr == 1 { res } else { 0 } } else { EOVERFLOW }, 0)
        }
        41 => call(op, 190, [fd, addr, off, len, rw, 0]),
        42 => call(op, 188, [op.u64(48), addr, off, len, rw, 0]),
        43 => call(op, 193, [fd, addr, off, len, 0, 0]),
        44 => call(op, 191, [op.u64(48), addr, off, len, 0, 0]),
        45 => { if rw != 0 { return Done(EINVAL, 0); } let o = call(op, 41, [op.fd() as u32 as u64, off, len, 0, 0, 0]); keep_fd(ring, op, o) }
        // commands to a socket: SIOCINQ, SIOCOUTQ, GETSOCKOPT, SETSOCKOPT
        46 => {
            let m = op.lent();
            let (level, name, val) = (op.u32(16) as u64, op.u32(20) as u64, op.u64(48));
            match op.u32(8) {
                k @ (0 | 1) => match call(op, 16, [fd, if k == 0 { 0x541B } else { 0x5411 }, m, 0, 0, 0]) { Done(0, _) => Done(i32::from_le_bytes(op.mem[..4].try_into().unwrap()) as i64, 0), o => o },
                2 => match call(op, 55, [fd, level, name, val, m, 0]) { Done(0, _) => Done(i32::from_le_bytes(op.mem[..4].try_into().unwrap()) as i64, 0), o => o },
                _ => { let n = op.u32(44) as u64; call(op, 54, [fd, level, name, val, n, 0]) }
            }
        }
        54 => {
            if op.flags() & FIXED_FILE == 0 { return Done(EBADF, 0); }
            Done(alloc_fd(op.files[0].clone().unwrap(), rw & 1 == 0), 0)
        }
        55 => call(op, 77, [fd, off, 0, 0, 0, 0]),
        56 => { let a = op.lent(); let n = op.mem.len() as u64; call(op, 49, [fd, a, n, 0, 0, 0]) }
        57 => call(op, 50, [fd, len, 0, 0, 0, 0]),
        59 => waiting(op, 232, [fd, addr, len, 0, 0, 0], POLLIN, false).none_yet(op),
        62 => {
            let o = call(op, 293, [addr, rw, 0, 0, 0, 0]);
            if op.slot() == 0 { return o; }
            let Done(0, _) = o else { return o };
            let Ok(p) = get::<[i32; 2]>(addr) else { return Done(EFAULT, 0) };
            let mut out = [0i32; 2];
            for i in 0..2 {
                let Some(f) = take_fd(p[i] as u64) else { return Done(EBADF, 0) };
                let s = ring.place(f, if op.slot() == !0 { !0 } else { op.slot() + i as u32 });
                if s < 0 { if i == 0 { close_fd(p[1] as u64); } return Done(s, 0); }
                out[i] = if op.slot() == !0 { s as i32 } else { op.slot() as i32 - 1 + i as i32 };
            }
            Done(put(addr, out).map_or_else(|e| e, |_| 0), 0)
        }
        _ => Done(EINVAL, 0),
    }
}

impl Out {
    /// EPOLL_WAIT with no time to wait found nothing: the entry waits.
    fn none_yet(self, op: &Op) -> Out { match self { Done(0, _) => Wait(Block::Files(alloc::vec![(op.files[0].clone().unwrap(), POLLIN)], 0)), o => o } }
}

/// A send without a copy: there is one, and it is over at once.
fn zc(ring: &Arc<Ring>, op: &Op, r: i64) -> Out {
    ring.post(op.data(), r, F_MORE, [0; 2]);
    Done(if op.prio() & 8 != 0 { 1i64 << 31 } else { 0 }, F_NOTIF)
}
fn nonempty(op: &Op) -> u32 {
    let s = match op.files[0].as_ref().map(|f| f.lock()) { Some(g) => match &g.kind { FileKind::Socket(s) => s.clone(), _ => return 0 }, None => return 0 };
    if crate::net::socket::pending_bytes(&s) > 0 { F_NONEMPTY } else { 0 }
}

// ------------------------------------------------------------ carrying out

/// `op` waits.
fn hold(ring: &Arc<Ring>, op: Op) {
    let pid = op.pid;
    let w = Arc::downgrade(ring);
    let add = |p: &mut proc::Process| { p.uring.rings.retain(|r| r.strong_count() != 0); if !p.uring.rings.iter().any(|r| r.ptr_eq(&w)) { p.uring.rings.push(w.clone()); } };
    if pid == proc::current_pid() { proc::with_current(add); } else {
        let there = proc::PROCS.lock().get_mut(&pid).filter(|p| !matches!(p.state, State::Zombie(_))).map(add).is_some();
        // (its task is gone)
        if !there { ring.post(op.data(), ECANCELED, 0, [0; 2]); for o in &op.link { ring.post(o.data(), ECANCELED, 0, [0; 2]); } return; }
    }
    {
        let mut g = ring.st.lock();
        g.pend.insert(op.id, op);
        ring.gate.lock().1.forget();
    }
    WAITING.fetch_add(1, Relaxed);
}
/// A waiting entry, no longer in the list.
fn take(ring: &Ring, f: impl Fn(&Op) -> bool) -> Option<Op> {
    let g = ring.st.lock();
    let id = *g.pend.iter().find(|(_, o)| f(o))?.0;
    drop(g);
    pull(ring, id)
}
fn pull(ring: &Ring, id: u64) -> Option<Op> {
    let mut g = ring.st.lock();
    let o = g.pend.remove(&id)?;
    ring.gate.lock().1.forget();
    WAITING.fetch_sub(1, Relaxed);
    Some(o)
}
/// `op` ends without having been done, and with it what follows.
fn cancel(ring: &Arc<Ring>, op: Op) { end(ring, op, ECANCELED, 0); }

fn cancel_all(ring: &Arc<Ring>, f: u32, data: u64, file: Option<FileRef>, code: u8) -> i64 {
    // (bits: 1 all, 2 by file, 4 any, 16 by user_data as well, 32 by operation)
    let hit = |o: &Op| f & 4 != 0 || file.as_ref().is_none_or(|x| o.files[0].as_ref().is_some_and(|y| Arc::ptr_eq(x, y))) && (f & 32 == 0 || o.code() == code) && (f & 34 != 0 && f & 16 == 0 || o.data() == data);
    let mut n = 0;
    while let Some(t) = take(ring, hit) { cancel(ring, t); n += 1; if f & 5 == 0 { return 0; } }
    if f & 5 == 0 { ENOENT } else { n }
}

/// The result of `op`; then those behind it, unless it failed.
fn end(ring: &Arc<Ring>, mut op: Op, r: i64, flags: u32) {
    let c = op.code();
    let failed = match c {
        11 => r != 0 && !(r == ETIME && op.rw() & 32 != 0),
        // less than was asked for breaks the chain too
        4 | 5 | 22 | 23 => r != op.len() as i64,
        1 | 2 => r < 0 || op.flags() & SELECT == 0 && r as u64 != op.mem.chunks_exact(16).map(|v| u64::from_le_bytes(v[8..16].try_into().unwrap())).sum::<u64>(),
        26 | 27 if op.rw() & 0x100 != 0 => r != op.len() as i64,
        6 => r < 0,
        47 | 48 => false,
        _ => r < 0,
    };
    if c == 11 { ring.times.fetch_add(1, Relaxed); }
    if op.flags() & SKIP_SUCCESS == 0 || r < 0 || failed { ring.post(op.data(), r, flags, [0; 2]); }
    if let Some((_, data, f)) = op.limit.take() { if f & SKIP_SUCCESS == 0 { ring.post(data, ECANCELED, 0, [0; 2]); } }
    let link = core::mem::take(&mut op.link);
    let (hard, quiet) = (op.flags() & HARDLINK != 0, op.flags() & SKIP_SUCCESS != 0);
    drop(op);
    if link.is_empty() { return; }
    // (one that tells only of failures speaks for all behind it)
    if failed && !hard { if !quiet { for o in link { ring.post(o.data(), ECANCELED, 0, [0; 2]); } } return; }
    run(ring, link);
}

/// Carry out a chain until one has to wait.
fn run(ring: &Arc<Ring>, chain: VecDeque<Op>) {
    let Some(pid) = chain.front().map(|o| o.pid) else { return };
    // (another task's: it goes on with it, with its files and its rights)
    if pid != proc::current_pid() { if let Some(op) = start(ring, chain) { hold(ring, op); } return; }
    if proc::with_current(|p| { p.uring.todo.push_back((ring.clone(), chain)); core::mem::replace(&mut p.uring.busy, true) }) { return; }
    while let Some((ring, chain)) = proc::with_current(|p| { let n = p.uring.todo.pop_front(); p.uring.busy = n.is_some(); n }) {
        if let Some(op) = start(&ring, chain) { go(&ring, op); }
    }
}
/// The first of a chain, with its time limit and what follows it.
fn start(ring: &Arc<Ring>, mut chain: VecDeque<Op>) -> Option<Op> {
    let mut op = chain.pop_front()?;
    if op.code() == 15 {
        // nothing before it that it could limit
        op.link = chain;
        end(ring, op, EINVAL, 0);
        return None;
    }
    if chain.front().is_some_and(|n| n.code() == 15) && op.flags() & (LINK | HARDLINK) != 0 {
        let l = chain.pop_front().unwrap();
        op.limit = Some((moment(l.time(), l.rw()).unwrap_or(0), l.data(), l.flags()));
        // (what follows the limit follows the entry)
        if l.flags() & (LINK | HARDLINK) == 0 { op.e[1] &= !(LINK | HARDLINK); }
    }
    op.link = chain;
    Some(op)
}
fn go(ring: &Arc<Ring>, mut op: Op) {
    let now = crate::arch::pit::uptime_ms();
    if let Some((t, data, f)) = op.limit {
        // out of time, and still nothing there
        if now >= t && op.wait.as_ref().is_some_and(|b| !proc::block_over(b)) {
            op.limit = None;
            end(ring, op, ECANCELED, 0);
            if f & SKIP_SUCCESS == 0 { ring.post(data, ETIME, 0, [0; 2]); }
            return;
        }
    }
    let mut rounds = 0;
    loop {
        match exec(ring, &mut op) {
            Done(r, f) => return end(ring, op, r, f),
            Wait(b) => { op.wait = Some(b); return hold(ring, op); }
            More(r, f) => {
                // no room for more results: the program has to ask again
                if !ring.room() || ring.over.load(Relaxed) != 0 { return end(ring, op, r, f); }
                ring.post(op.data(), r, f | F_MORE, [0; 2]);
                rounds += 1;
                if rounds == 64 { op.wait = None; return hold(ring, op); }
            }
        }
    }
}

/// Take `n` entries of the submission ring.
fn submit(ring: &Arc<Ring>, n: u32) -> i64 {
    let pid = proc::current_pid();
    let mut chain: VecDeque<Op> = VecDeque::new();
    let mut bad: Option<(usize, i64)> = None;
    let mut done = 0;
    let n = n.min(ring.sq_n);
    while done < n && ring.sq_left() != 0 {
        if chain.is_empty() && { let g = ring.st.lock(); g.pend.len() + g.held.len() >= MOST } { return if done > 0 { done as i64 } else { EAGAIN }; }
        let h = ring.head.load(Relaxed);
        let i = h & (ring.sq_n - 1);
        let i = if ring.flags & NO_SQARRAY != 0 { i } else { ring.ring.word(ring.array + i as usize * 4).load(Relaxed) };
        let mut e = [0u8; 64];
        if i < ring.sq_n { let p = ring.sqes.at(i as usize * if ring.flags & SQE128 != 0 { 128 } else { 64 }); unsafe { for k in 0..8 { e[k * 8..k * 8 + 8].copy_from_slice(&(p as *const u64).add(k).read_volatile().to_le_bytes()); } } }
        ring.head.store(h.wrapping_add(1), Relaxed);
        ring.ring.word(SQ_HEAD).store(h.wrapping_add(1), Release);
        if i >= ring.sq_n { ring.ring.word(SQ_DROPPED).fetch_add(1, Relaxed); break; }
        done += 1;
        let mut op = Op { e, id: IDS.fetch_add(1, Relaxed), pid, files: [None, None], mem: Vec::new(), wait: None, keep: Default::default(), link: VecDeque::new(), limit: None, at: 0, count: None, again: 0, seen: None, started: false };
        let ok = prep(&mut op);
        let more = op.flags() & (LINK | HARDLINK) != 0;
        if let (Err(e), None) = (ok, &bad) { bad = Some((chain.len(), e)); }
        chain.push_back(op);
        if !more || done == n || ring.sq_left() == 0 { begin(ring, core::mem::take(&mut chain), bad.take()); }
        // (a chain is always taken whole)
        if ok.is_err() && chain.is_empty() && !more && ring.flags & SUBMIT_ALL == 0 { break; }
    }
    if !chain.is_empty() { begin(ring, chain, bad); }
    done as i64
}

fn begin(ring: &Arc<Ring>, chain: VecDeque<Op>, bad: Option<(usize, i64)>) {
    if let Some((i, e)) = bad {
        for (k, o) in chain.into_iter().enumerate() { ring.post(o.data(), if k == i { e } else { ECANCELED }, 0, [0; 2]); }
        return;
    }
    {
        let mut g = ring.st.lock();
        if g.pend.is_empty() { g.wall = false; }
        if !g.held.is_empty() || g.wall || chain[0].flags() & DRAIN != 0 && !g.pend.is_empty() { g.held.push_back(chain); return; }
    }
    walled(ring, chain);
}

/// Go on with the entries of the current task whose wait is over.
pub fn work() {
    let (pid, rings) = proc::with_current(|p| (p.pid, if matches!(p.state, State::Running) { p.uring.rings.clone() } else { Vec::new() }));
    for w in rings {
        let Some(ring) = w.upgrade() else { continue };
        if !moved(&ring, pid) { continue; }
        for _ in 0..4 {
            let now = crate::arch::pit::uptime_ms();
            let ids: Vec<u64> = ring.st.lock().pend.values().filter(|o| (o.pid == pid || o.pid == 0) && ready(&ring, o, now)).map(|o| o.id).collect();
            if ids.is_empty() { break; }
            for id in ids { if let Some(op) = pull(&ring, id) { if op.pid == 0 && op.code() != 11 { cancel(&ring, op); } else { go(&ring, op); } } }
        }
        release(&ring);
        if !ring.st.lock().pend.values().any(|o| o.pid == pid || o.pid == 0) { proc::with_current(|p| p.uring.rings.retain(|r| !r.ptr_eq(&w) && r.strong_count() != 0)); }
    }
}

fn walled(ring: &Arc<Ring>, chain: VecDeque<Op>) {
    let wall = chain[0].flags() & DRAIN != 0;
    run(ring, chain);
    if wall { let mut g = ring.st.lock(); g.wall = !g.pend.is_empty(); }
}

/// What waited for all before it.
fn release(ring: &Arc<Ring>) {
    loop {
        let c = { let mut g = ring.st.lock(); if g.pend.is_empty() { g.wall = false; } match g.held.front() { Some(c) if !g.wall && (c[0].flags() & DRAIN == 0 || g.pend.is_empty()) => g.held.pop_front().unwrap(), _ => return } };
        walled(ring, c);
    }
}

/// Is there something for `work` to do for this sleeping task?
pub fn due(p: &proc::Process) -> bool { p.uring.rings.iter().filter_map(|w| w.upgrade()).any(|ring| moved(&ring, p.pid)) }

/// Can an entry of task `pid` go on? (They are looked at only when something
/// they depend on has moved.)
fn moved(ring: &Arc<Ring>, pid: u32) -> bool {
    let g = ring.st.lock();
    let now = crate::arch::pit::uptime_ms();
    let mine = || g.pend.values().filter(|o| o.pid == pid || o.pid == 0);
    let mut gate = ring.gate.lock();
    if gate.0 != pid { gate.0 = pid; gate.1.forget(); }
    proc::gate_check(&mut gate.1, || mine().any(|o| ready(ring, o, now)), |gate| for o in mine() {
        for t in [o.limit.map_or(0, |l| l.0), if o.code() == 11 { o.at } else { 0 }] { if t != 0 && (gate.until == 0 || t < gate.until) { gate.until = t; } }
        if o.count.is_some() { gate.on.push(proc::stamp_of(Arc::as_ptr(ring) as u64)); }
        if let Some(b) = &o.wait { proc::gate_on(b, gate); }
    })
}

/// A ring with entries of tasks that have ended: whoever enters it takes care
/// of them.
fn adopt(ring: &Arc<Ring>) {
    if ring.left.load(Relaxed) == 0 { return; }
    if !ring.st.lock().pend.values().any(|o| o.pid == 0) { ring.left.store(0, Relaxed); return; }
    let w = Arc::downgrade(ring);
    proc::with_current(|p| if !p.uring.rings.iter().any(|r| r.ptr_eq(&w)) { p.uring.rings.push(w); });
}

/// A task ends (its timeouts go on, and what else waits is cancelled when its
/// time has come), or becomes another program. (With PROCS held.)
pub fn leave(p: &mut proc::Process, ends: bool) {
    let (pid, mine) = (p.pid, core::mem::take(&mut p.uring));
    for ring in mine.rings.iter().filter_map(|w| w.upgrade()) {
        let gone: Vec<Op> = {
            let mut g = ring.st.lock();
            let mut gone = Vec::new();
            for (id, mut o) in core::mem::take(&mut g.pend) {
                if o.pid != pid { g.pend.insert(id, o); continue; }
                // (one that waits for a ring would keep it alive)
                if !ends || o.files.iter().flatten().any(|f| ring_of(f).is_some()) { gone.push(o); continue; }
                o.pid = 0;
                for l in o.link.iter_mut() { l.pid = 0; }
                g.pend.insert(id, o);
                ring.left.store(1, Relaxed);
            }
            ring.gate.lock().1.forget();
            gone
        };
        WAITING.fetch_sub(gone.len(), Relaxed);
        for o in gone { ring.enter(o.data(), ECANCELED, 0, [0; 2]); for l in &o.link { ring.enter(l.data(), ECANCELED, 0, [0; 2]); } }
        proc::stamp(proc::stamp_of(Arc::as_ptr(&ring) as u64));
    }
}

// ------------------------------------------------------------ system calls

pub fn setup(n: u32, params: u64) -> i64 {
    match crate::sysctl::IO_URING_DISABLED.get() { 0 => {} 1 if is_root() => {} _ => return EPERM }
    // (its structures are those of 64-bit programs)
    if proc::with_current(|p| p.c32.on) { return ENOSYS; }
    let mut b = match uslice(params, 120) { Ok(b) => b.to_vec(), Err(e) => return e };
    let w = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let flags = w(8);
    if b[28..40].iter().any(|x| *x != 0) || flags & !SETUP != 0 || flags & SQ_AFF != 0 && flags & SQPOLL == 0 { return EINVAL; }
    if flags & DEFER_TASKRUN != 0 && (flags & SINGLE_ISSUER == 0 || flags & SQPOLL != 0) { return EINVAL; }
    if flags & ATTACH_WQ != 0 { match get_fd(w(24) as i32 as i64 as u64) { Ok(f) if ring_of(&f).is_none() => return EINVAL, Err(_) => return ENXIO, _ => {} } }
    if flags & SQ_AFF != 0 && w(12) as usize >= crate::arch::smp::count() as usize { return EINVAL; }
    if n == 0 || n > 32768 && flags & CLAMP == 0 { return EINVAL; }
    let sq = n.min(32768).next_power_of_two();
    let cq = if flags & CQSIZE != 0 {
        let c = w(4);
        if c == 0 || c > 65536 && flags & CLAMP == 0 { return EINVAL; }
        let c = c.min(65536).next_power_of_two();
        if c < sq { return EINVAL; }
        c
    } else { sq * 2 };
    let array = CQES + cq as usize * if flags & CQE32 != 0 { 32 } else { 16 };
    let (Some(ring), Some(sqes)) = (Pages::new(array + sq as usize * 4), Pages::new(sq as usize * if flags & SQE128 != 0 { 128 } else { 64 })) else { return ENOMEM };
    for (o, v) in [(SQ_MASK, sq - 1), (CQ_MASK, cq - 1), (SQ_N, sq), (CQ_N, cq), (SQ_FLAGS, if flags & SQPOLL != 0 { NEED_WAKEUP } else { 0 })] { ring.word(o).store(v, Relaxed); }
    let mut out = |o: usize, v: usize| b[o..o + 4].copy_from_slice(&(v as u32).to_le_bytes());
    for (o, v) in [(0, sq as usize), (4, cq as usize), (20, FEATURES as usize),
        (40, SQ_HEAD), (44, SQ_TAIL), (48, SQ_MASK), (52, SQ_N), (56, SQ_FLAGS), (60, SQ_DROPPED), (64, if flags & NO_SQARRAY != 0 { 0 } else { array }), (68, 0),
        (80, CQ_HEAD), (84, CQ_TAIL), (88, CQ_MASK), (92, CQ_N), (96, CQ_OVER), (100, CQES), (104, CQ_FLAGS), (108, 0)] { out(o, v); }
    if let Err(e) = put_bytes(params, &b) { return e; }
    let r = Arc::new(Ring { flags, sq_n: sq, cq_n: cq, array, ring, sqes, st: Mutex::new(St::default()), gate: Mutex::new(Default::default()),
        head: AtomicU32::new(0), tail: AtomicU32::new(0), over: AtomicUsize::new(0), want: AtomicU32::new(1), done: AtomicU32::new(0), off: AtomicU32::new((flags & R_DISABLED != 0) as u32), times: AtomicU32::new(0), timed: AtomicU32::new(0),
        owner: AtomicU32::new(if flags & SINGLE_ISSUER != 0 && flags & R_DISABLED == 0 { proc::current_pid() } else { 0 }), left: AtomicU32::new(0) });
    devfile::install(Arc::new(RingFile(r)), 2 | file::O_CLOEXEC)
}

/// The ring `fd` means: a descriptor, or the number of a registered one.
fn ring_fd(fd: u64, registered: bool) -> Result<(FileRef, Arc<Ring>), i64> {
    let f = if registered { proc::with_current(|p| p.uring.fds.get(fd as usize).cloned().flatten()).ok_or(EBADF)? } else { get_fd(fd)? };
    let r = ring_of(&f).ok_or(EOPNOTSUPP)?;
    Ok((f, r))
}

pub fn enter(tf: &mut TrapFrame, fd: u64, n: u32, min: u32, flags: u32, arg: u64, argsz: u64) -> i64 {
    if flags & !0xbf != 0 { return EINVAL; }
    let (f, ring) = match ring_fd(fd, flags & REGISTERED_RING != 0) { Ok(x) => x, Err(e) => return e };
    if ring.off.load(Relaxed) != 0 { return EBADFD; }
    if ring.foreign() { return EEXIST; }
    adopt(&ring);
    let before = proc::with_current(|p| p.uring.entered.take());
    let sent = match before {
        Some(n) => n as i64,
        None => { ring.flush(); if n != 0 { submit(&ring, n) } else { 0 } }
    };
    work();
    release(&ring);
    if flags & GETEVENTS == 0 { return sent; }
    ring.flush();
    let mut ms = -1;
    let (mut mask, mut size) = (arg, argsz);
    if flags & EXT_ARG != 0 {
        // struct io_uring_getevents_arg: sigmask, its size, min_wait_usec, ts
        if argsz != 24 { return if sent > 0 { sent } else { EINVAL }; }
        let a: [u64; 3] = match get(arg) { Ok(a) => a, Err(e) => return if sent > 0 { sent } else { e } };
        (mask, size) = (a[0], a[1] as u32 as u64);
        if a[2] != 0 {
            let t = get::<[i64; 2]>(a[2]).and_then(time_ms);
            ms = match t { Ok(t) => if flags & ABS_TIMER != 0 { t.saturating_sub(crate::arch::pit::uptime_ms()) } else { t }.min(i64::MAX as u64) as i64, Err(e) => return if sent > 0 { sent } else { e } };
        }
    }
    let min = min.min(ring.cq_n);
    if ring.ready() >= min || before.is_some() && ring.times.load(Relaxed) != ring.timed.load(Relaxed) { return sent; }
    if before.is_none() { ring.timed.store(ring.times.load(Relaxed), Relaxed); }
    if mask != 0 {
        if size != 8 { return if sent > 0 { sent } else { EINVAL }; }
        let m: u64 = match get(mask) { Ok(m) => m, Err(e) => return if sent > 0 { sent } else { e } };
        proc::with_current(|p| if p.sig.saved_mask.is_none() { p.sig.saved_mask = Some(p.sig.mask); p.sig.mask = m & !(1 << 8 | 1 << 18); });
    }
    let dl = match wait_deadline(ms) { Ok(d) => d, Err(()) => return if sent > 0 { sent } else { ETIME } };
    ring.want.store(min, Relaxed);
    proc::with_current(|p| p.uring.entered = Some(sent as u32));
    proc::block_current(tf, Block::Files(alloc::vec![(f, POLL_EXACT | POLL_ALL)], dl));
    0
}

/// A file to register: not a ring, which could then hold itself.
fn own_file(fd: i32) -> Result<FileRef, i64> { let f = get_fd(fd as i64 as u64)?; if ring_of(&f).is_some() { Err(EBADF) } else { Ok(f) } }

fn files_update(ring: &Ring, at: u32, fds: u64, n: u32) -> i64 {
    let v = match uslice(fds, n as usize * 4) { Ok(v) => v.to_vec(), Err(e) => return e };
    let len = match &ring.st.lock().files { Some(v) => v.len(), None => return ENXIO };
    if at == !0 {
        // to free places, whose numbers are written back
        for (i, b) in v.chunks_exact(4).enumerate() {
            let r = match own_file(i32::from_le_bytes(b.try_into().unwrap())) { Ok(f) => ring.place(f, !0), Err(e) => e };
            let r = if r < 0 { r } else { match put(fds + i as u64 * 4, r as i32) { Ok(()) => 0, Err(e) => e } };
            if r < 0 { return if i > 0 { i as i64 } else { r }; }
        }
        return n as i64;
    }
    if n == 0 || at as usize + n as usize > len { return EINVAL; }
    for (i, b) in v.chunks_exact(4).enumerate() {
        let fd = i32::from_le_bytes(b.try_into().unwrap());
        if fd == -2 { continue; }
        let f = if fd == -1 { None } else { match own_file(fd) { Ok(f) => Some(f), Err(e) => return if i > 0 { i as i64 } else { e } } };
        let old = ring.st.lock().files.as_mut().and_then(|v| v.get_mut(at as usize + i)).map(|s| core::mem::replace(s, f));
        drop(old);
    }
    n as i64
}

pub fn register(fd: u64, op: u32, arg: u64, n: u32) -> i64 {
    // (what is not known may be the number of the call with this bit)
    let (op, reg) = (op & 0x7fff_ffff, op >> 31 != 0);
    let (_, ring) = match ring_fd(fd, reg) { Ok(x) => x, Err(e) => return if reg && op > 40 { EINVAL } else { e } };
    if ring.foreign() { return EEXIST; }
    match reg_op(&ring, op, arg, n) { Ok(r) => r, Err(e) => e }
}

fn reg_op(ring: &Arc<Ring>, op: u32, arg: u64, n: u32) -> Result<i64, i64> {
    let none = arg == 0 && n == 0;
    let bufs = |at: u64, n: usize| -> Result<Vec<(u64, u64)>, i64> {
        if at == 0 { return Ok(alloc::vec![(0, 0); n]); }
        uslice(at, n * 16)?.to_vec().chunks_exact(16).map(|v| {
            let (a, l) = (u64::from_le_bytes(v[..8].try_into().unwrap()), u64::from_le_bytes(v[8..].try_into().unwrap()));
            if a == 0 && l != 0 || l > 1 << 30 || a != 0 && l == 0 { return Err(EFAULT); }
            check(a, l as usize, false).map(|_| (a, l))
        }).collect()
    };
    let files = |at: u64, n: usize| -> Result<Vec<Option<FileRef>>, i64> {
        if at == 0 { return Ok(alloc::vec![None; n]); }
        uslice(at, n * 4)?.to_vec().chunks_exact(4).map(|b| match i32::from_le_bytes(b.try_into().unwrap()) { -1 => Ok(None), fd => own_file(fd).map(Some) }).collect()
    };
    // struct io_uring_rsrc_register, _update2: nothing is told when a file or
    // buffer with a tag is let go (RSRC_TAGS is not among the features)
    let tags = |at: u64, n: usize| -> Result<(), i64> { if at != 0 && uslice(at, n * 8)?.iter().any(|b| *b != 0) { Err(EINVAL) } else { Ok(()) } };
    match op {
        0 | 15 => {
            let v = if op == 0 { if n == 0 || n > 1 << 14 { return Err(EINVAL); } bufs(arg, n as usize)? } else {
                let r: [u64; 4] = get(arg)?;
                let (nr, sparse) = (r[0] as u32 as usize, r[0] >> 32 & 1 != 0);
                if n != 32 || nr == 0 || nr > 1 << 14 || sparse && r[2] != 0 { return Err(EINVAL); }
                tags(r[3], nr)?;
                bufs(r[2], nr)?
            };
            let mut g = ring.st.lock();
            if g.bufs.is_some() { return Err(EBUSY); }
            g.bufs = Some(v);
            Ok(0)
        }
        1 if none => if ring.st.lock().bufs.take().is_some() { Ok(0) } else { Err(ENXIO) },
        2 | 13 => {
            let v = if op == 2 { if n == 0 || n > 1 << 15 { return Err(EINVAL); } files(arg, n as usize)? } else {
                let r: [u64; 4] = get(arg)?;
                let nr = r[0] as u32 as usize;
                if n != 32 || nr == 0 || nr > 1 << 15 { return Err(EINVAL); }
                tags(r[3], nr)?;
                files(r[2], nr)?
            };
            let mut g = ring.st.lock();
            if g.files.is_some() { return Err(EBUSY); }
            g.files = Some(v);
            Ok(0)
        }
        3 if none => { let v = ring.st.lock().files.take(); if v.is_some() { Ok(0) } else { Err(ENXIO) } }
        4 | 7 if n == 1 => {
            let f = get_fd(get::<i32>(arg)? as i64 as u64)?;
            if !matches!(f.lock().kind, FileKind::EventFd(_)) { return Err(EINVAL); }
            let mut g = ring.st.lock();
            if g.event.is_some() { return Err(EBUSY); }
            g.event = Some((f, op == 7));
            Ok(0)
        }
        5 if none => { let e = ring.st.lock().event.take(); if e.is_some() { Ok(0) } else { Err(ENXIO) } }
        6 => { let u: [u64; 2] = get(arg)?; Ok(files_update(ring, u[0] as u32, u[1], n)) }
        14 => { let u: [u64; 4] = get(arg)?; if n != 32 { return Err(EINVAL); } tags(u[2], u[3] as u32 as usize)?; Ok(files_update(ring, u[0] as u32, u[1], u[3] as u32)) }
        16 => {
            let u: [u64; 4] = get(arg)?;
            let (at, nr) = (u[0] as u32 as usize, u[3] as u32 as usize);
            if n != 32 || nr == 0 || nr > 1 << 14 { return Err(EINVAL); }
            tags(u[2], nr)?;
            let v = bufs(u[1], nr)?;
            let mut g = ring.st.lock();
            let b = g.bufs.as_mut().ok_or(ENXIO)?;
            b.get_mut(at..at + nr).ok_or(EINVAL)?.copy_from_slice(&v);
            Ok(nr as i64)
        }
        8 => {
            let k = (n as usize).min(63);
            if n > 256 || uslice(arg, 16 + k * 8)?.iter().any(|b| *b != 0) { return Err(EINVAL); }
            let mut o = alloc::vec![0u8; 16 + k * 8];
            (o[0], o[1]) = (62, k as u8);
            for i in 0..k { o[16 + i * 8] = i as u8; o[18 + i * 8] = known(i as u8) as u8; }
            put_bytes(arg, &o)?;
            Ok(0)
        }
        12 if none => {
            if ring.off.swap(0, Relaxed) == 0 { return Err(EBADFD); }
            if ring.flags & SINGLE_ISSUER != 0 { ring.owner.store(proc::current_pid(), Relaxed); }
            Ok(0)
        }
        // the threads that carry out what waits: there are none
        17 | 18 => Ok(0),
        19 if n == 2 => {
            let new: [u32; 2] = get(arg)?;
            let mut g = ring.st.lock();
            let old = g.workers.map(|w| if w == 0 { 128 } else { w });
            for i in 0..2 { if new[i] != 0 { g.workers[i] = new[i]; } }
            drop(g);
            put(arg, old)?;
            Ok(0)
        }
        20 | 21 => {
            if n == 0 || n > 16 { return Err(EINVAL); }
            for i in 0..n as u64 {
                let u: [u64; 2] = get(arg + i * 16)?;
                let at = u[0] as u32;
                if op == 21 { proc::with_current(|p| p.uring.fds.get_mut(at as usize).map(|f| f.take())); continue; }
                let f = get_fd(u[1] as i32 as i64 as u64)?;
                if ring_of(&f).is_none() { return if i > 0 { Ok(i as i64) } else { Err(EOPNOTSUPP) }; }
                let r = proc::with_current(|p| {
                    let v = &mut p.uring.fds;
                    if v.len() < 16 { v.resize(16, None); }
                    let k = if at == !0 { v.iter().position(|f| f.is_none())? } else { at as usize };
                    let s = v.get_mut(k)?;
                    if s.is_some() { return None; }
                    *s = Some(f);
                    Some(k as u32)
                });
                match r { Some(k) => put(arg + i * 16, k)?, None => return if i > 0 { Ok(i as i64) } else { Err(EBUSY) } }
            }
            Ok(n as i64)
        }
        22 if n == 1 => {
            let r: [u64; 5] = get(arg)?;
            let (addr, entries, group, flags) = (r[0], r[1] as u32, (r[1] >> 32) as u16, (r[1] >> 48) as u16);
            if flags & !3 != 0 || entries == 0 || entries > 32768 || !entries.is_power_of_two() { return Err(EINVAL); }
            let own = if flags & 1 != 0 { if addr != 0 { return Err(EINVAL); } Some(Pages::new(entries as usize * 16).ok_or(ENOMEM)?) } else { if addr & 4095 != 0 { return Err(EINVAL); } check(addr, entries as usize * 16, true)?; None };
            let mut g = ring.st.lock();
            if g.groups.get(&group).is_some_and(|g| g.ring.is_some() || !g.list.is_empty()) { return Err(EEXIST); }
            g.groups.insert(group, Group { list: VecDeque::new(), ring: Some(BufRing { addr, own, n: entries, head: 0, inc: flags & 2 != 0 }) });
            Ok(0)
        }
        23 if n == 1 => {
            let r: [u64; 5] = get(arg)?;
            let mut g = ring.st.lock();
            let k = (r[1] >> 32) as u16;
            match g.groups.get(&k) { None => Err(ENOENT), Some(x) if x.ring.is_none() => Err(EINVAL), Some(_) => { g.groups.remove(&k); Ok(0) } }
        }
        24 if n == 1 => {
            let b: [u64; 8] = get(arg)?;
            let (fd, f) = (b[1] as u32 as i32, (b[1] >> 32) as u32);
            let file = if f & 2 != 0 { Some(if f & 8 != 0 { ring.file(fd) } else { get_fd(fd as i64 as u64).ok() }.ok_or(EBADF)?) } else { None };
            match cancel_all(ring, f, b[0], file, b[4] as u8) { 0 if f & 5 != 0 => Err(ENOENT), e if e < 0 => Err(e), _ => Ok(0) }
        }
        25 => {
            let r: [u32; 2] = get(arg)?;
            if r[0].checked_add(r[1]).is_none() { return Err(EOVERFLOW); }
            let mut g = ring.st.lock();
            let len = g.files.as_ref().ok_or(ENXIO)?.len();
            if n != 0 || r[0] as usize + r[1] as usize > len { return Err(EINVAL); }
            g.range = Some((r[0], r[1]));
            Ok(0)
        }
        26 if n == 1 => {
            let mut s: [u32; 10] = get(arg)?;
            { let g = ring.st.lock(); let Some(r) = g.groups.get(&(s[0] as u16)).and_then(|g| g.ring.as_ref()) else { return Err(ENOENT) }; s[1] = r.head as u32; }
            put(arg, s)?;
            Ok(0)
        }
        29 => { let c: [u32; 4] = get(arg)?; if matches!(c[0], 1 | 7) { Ok(0) } else { Err(EINVAL) } }
        _ => Err(EINVAL),
    }
}
