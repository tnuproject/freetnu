//! System V IPC: shared memory segments (shmget/shmat/shmdt/shmctl) and
//! semaphore sets (semget/semop/semtimedop/semctl), with SEM_UNDO.
//!
//! Users: alsa-lib's dmix/dshare (the default ALSA device mixes several
//! programs through a shared segment and a semaphore), X11's MIT-SHM, Qt and
//! PulseAudio clients. Segments are shared memory objects (mm::shm), so an
//! attached segment is a MAP_SHARED mapping of the same frames in every process.
use crate::sysctl::knobs::{self, Knob};
use super::*;
use crate::mm::paging::{Backing, Vma};
use crate::mm::shm::ShmObj;
use alloc::collections::BTreeMap;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

const IPC_PRIVATE: i32 = 0;
const IPC_CREAT: u64 = 0o1000; const IPC_EXCL: u64 = 0o2000; const IPC_NOWAIT: i16 = 0o4000;
const IPC_RMID: u64 = 0; const IPC_SET: u64 = 1; const IPC_STAT: u64 = 2; const IPC_INFO: u64 = 3;
const SHM_RDONLY: u64 = 0o10000; const SHM_RND: u64 = 0o20000; const SHM_REMAP: u64 = 0o40000;
const SHM_LOCK: u64 = 11; const SHM_UNLOCK: u64 = 12; const SHM_STAT: u64 = 13; const SHM_INFO: u64 = 14;
const GETPID: u64 = 11; const GETVAL: u64 = 12; const GETALL: u64 = 13; const GETNCNT: u64 = 14; const GETZCNT: u64 = 15;
const SETVAL: u64 = 16; const SETALL: u64 = 17; const SEM_STAT: u64 = 18; const SEM_INFO: u64 = 19;
const SEM_UNDO: i16 = 0x1000;
const SEMVMX: i32 = 32767;
const SHM_STAT_ANY: u64 = 15; const SEM_STAT_ANY: u64 = 20; const MSG_STAT_ANY: u64 = 13;
/// /proc/sys/kernel/sem: semaphores in a set, in all, operations in a call, sets.
fn sem_limits() -> [u64; 4] {
    let mut l = [32000, 1_024_000_000, 500, 32000];
    for (i, w) in crate::sysctl::text("kernel/sem").split_ascii_whitespace().take(4).enumerate() { if let Ok(v) = w.parse() { l[i] = v; } }
    l
}

#[derive(Clone)]
struct Perm { key: i32, uid: u32, gid: u32, cuid: u32, cgid: u32, mode: u32, seq: u16 }


struct Seg { perm: Perm, obj: Arc<ShmObj>, size: u64, atime: u64, dtime: u64, ctime: u64, cpid: u32, lpid: u32, nattch: u64, removed: bool }

struct Sem { val: i32, pid: u32 }
struct SemSet { perm: Perm, sems: Vec<Sem>, otime: u64, ctime: u64 }

/// A message queue: (type, sender's bytes) in the order they came.
struct Msgs { perm: Perm, list: Vec<(i64, Vec<u8>)>, bytes: u64, max: u64, stime: u64, rtime: u64, ctime: u64, lspid: u32, lrpid: u32 }
/// Moves whenever a message comes, goes, or a queue is removed.
static MOVED: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

struct Ipc {
    msgs: BTreeMap<i32, Msgs>,
    segs: BTreeMap<i32, Seg>,
    sets: BTreeMap<i32, SemSet>,
    /// attached segments: (tgid, address) -> (shmid, length)
    att: BTreeMap<(u32, u64), (i32, u64)>,
    /// SEM_UNDO adjustments: (tgid, semid, semnum) -> adjustment
    undo: BTreeMap<(u32, i32, u16), i32>,
    /// who waits for a semaphore, and for zero? (task -> set, number)
    wait: BTreeMap<u32, (i32, u16, bool)>,
    seq: [Places; 3],
}

/// One for every IPC namespace; 0 is the first.
static IPC: Mutex<BTreeMap<u64, Ipc>> = Mutex::new(BTreeMap::new());

/// The caller's. Those of namespaces nobody is in any more go here.
fn own(all: &mut BTreeMap<u64, Ipc>) -> &mut Ipc {
    for n in core::mem::take(&mut *proc::ns::ENDED.lock()) { all.remove(&n); super::mq::forget(n); }
    let n = proc::with_current(|p| p.ns.ipc.as_ref().map_or(0, |i| i.id));
    all.entry(n).or_insert_with(|| Ipc { msgs: BTreeMap::new(), segs: BTreeMap::new(), sets: BTreeMap::new(), att: BTreeMap::new(), undo: BTreeMap::new(), wait: BTreeMap::new(), seq: [Places::new(), Places::new(), Places::new()] })
}

fn now() -> u64 { crate::time::now_us() / 1_000_000 }

struct Who { tgid: u32, uid: u32, gid: u32, groups: Vec<u32>, /// CAP_IPC_OWNER, CAP_SYS_ADMIN
    all: bool, admin: bool, lock: bool }
fn who() -> Who { proc::with_current(|p| Who { tgid: p.tgid, uid: p.uid, gid: p.gid, groups: p.groups.clone(), all: p.capable(proc::cred::CAP_IPC_OWNER), admin: p.capable(proc::cred::CAP_SYS_ADMIN), lock: p.capable(14) }) }

/// read (4) / write (2) permission on an object
fn allowed(p: &Perm, w: &Who, want: u32) -> bool {
    if w.all { return true; }
    let bits = if w.uid == p.uid || w.uid == p.cuid { p.mode >> 6 }
        else if w.gid == p.gid || w.gid == p.cgid || w.groups.contains(&p.gid) { p.mode >> 3 } else { p.mode };
    bits & want == want
}
fn owner(p: &Perm, w: &Who) -> bool { w.admin || w.uid == p.uid || w.uid == p.cuid }

/// A fresh id: the lowest place of the table that is free (*_STAT takes it by
/// that), and above it how often places were given out again: the id of what
/// was removed is nobody's for long.
/// `next`: the one that was asked for in /proc/sys/kernel, for a single time.
fn new_id(seq: &mut Places, next: &Knob) -> Option<(i32, u16)> {
    let want = next.take(-1);
    let at = (if want >= 0 { want as i32 & PLACE } else { seq.low }..=PLACE).find(|i| !seq.used.contains_key(i))?;
    let s = if want >= 0 { (want >> 15) as u16 } else {
        if at <= seq.last { seq.turn = seq.turn.wrapping_add(1); }
        seq.last = at;
        seq.low = at + 1;
        seq.turn
    };
    let id = (s as i32) << 15 | at;
    seq.used.insert(at, id);
    Some((id, s))
}
/// The places of a table: how often they were given out again, the last one
/// given, below which none is free, and the ids that are there.
#[derive(Default)]
struct Places { turn: u16, last: i32, low: i32, used: BTreeMap<i32, i32> }
impl Places {
    fn new() -> Places { Places { last: -1, ..Default::default() } }
    fn free(&mut self, id: i32) { if self.used.remove(&(id & PLACE)).is_some() { self.low = self.low.min(id & PLACE); } }
    /// What is at the place of an id.
    fn at(&self, id: i32) -> Option<i32> { if id < 0 { None } else { self.used.get(&(id & PLACE)).copied() } }
    /// The last place in use.
    fn end(&self) -> i64 { self.used.keys().next_back().map_or(0, |k| *k as i64) }
}
const PLACE: i32 = 0x7fff;

fn perm_bytes(b: &mut [u8], p: &Perm) {
    b[0..4].copy_from_slice(&p.key.to_le_bytes());
    b[4..8].copy_from_slice(&p.uid.to_le_bytes());
    b[8..12].copy_from_slice(&p.gid.to_le_bytes());
    b[12..16].copy_from_slice(&p.cuid.to_le_bytes());
    b[16..20].copy_from_slice(&p.cgid.to_le_bytes());
    b[20..24].copy_from_slice(&p.mode.to_le_bytes());
    b[24..26].copy_from_slice(&p.seq.to_le_bytes());
}

/// IPC_SET: uid, gid and the permission bits from the caller's ipc_perm
fn perm_set(p: &mut Perm, b: &[u8]) {
    let r = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    p.uid = r(4); p.gid = r(8);
    p.mode = (p.mode & !0o777) | (r(20) & 0o777);
}

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64) -> i64 {
    match n {
        29 => shmget(a as i32, b, c),
        30 => shmat(a as i32, b, c),
        31 => shmctl(a as i32, b, 0, c),
        67 => shmdt(a),
        64 => semget(a as i32, b as i64, c),
        65 => semop(tf, a as i32, b, c as usize, 0),
        220 => semop(tf, a as i32, b, c as usize, d),
        66 => semctl(a as i32, b as usize, c, d),
        68 => msgget(a as i32, b),
        69 => msgsnd(tf, a as i32, b, c, d),
        70 => msgrcv(tf, a as i32, b, c, d as i64, e),
        71 => msgctl(a as i32, b, c),
        _ => ENOSYS,
    }
}

// ------------------------------------------------------------------ messages

/// No such queue or set: EIDRM for one that waited at it when it was removed.
fn gone() -> i64 { if proc::with_current(|p| p.waited) { -43 } else { EINVAL } }
fn moved() { proc::bump(&MOVED); }
/// The value of some semaphore changed, or one is gone.
static SEMS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
/// Sleep until messages move, then do the call again.
fn msg_wait(tf: &mut TrapFrame) -> i64 { proc::block_current(tf, proc::Block::Seq(&MOVED, MOVED.load(core::sync::atomic::Ordering::Relaxed), 0)); 0 }

fn msgget(key: i32, flags: u64) -> i64 {
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    if key != IPC_PRIVATE {
        if let Some((&id, q)) = g.msgs.iter().find(|(_, q)| q.perm.key == key) {
            if flags & IPC_CREAT != 0 && flags & IPC_EXCL != 0 { return EEXIST; }
            let want = ((flags & 0o777) >> 6) as u32 & 6;
            return if want != 0 && !allowed(&q.perm, &w, want) { EACCES } else { id as i64 };
        }
        if flags & IPC_CREAT == 0 { return ENOENT; }
    }
    if g.msgs.len() as i64 >= knobs::MSGMNI.get() { return ENOSPC; }
    let Some((id, seq)) = new_id(&mut g.seq[0], &knobs::MSG_NEXT) else { return ENOSPC };
    let perm = Perm { key, uid: w.uid, gid: w.gid, cuid: w.uid, cgid: w.gid, mode: (flags & 0o777) as u32, seq };
    g.msgs.insert(id, Msgs { perm, list: Vec::new(), bytes: 0, max: knobs::MSGMNB.get() as u64, stime: 0, rtime: 0, ctime: now(), lspid: 0, lrpid: 0 });
    id as i64
}

fn msgsnd(tf: &mut TrapFrame, id: i32, at: u64, len: u64, flags: u64) -> i64 {
    let kind = match get::<i64>(at) { Ok(k) => k, Err(e) => return e };
    if kind < 1 || len > knobs::MSGMAX.get() as u64 || id < 0 { return EINVAL; }
    let data = match uslice(at + 8, len as usize) { Ok(b) => b.to_vec(), Err(e) => return e };
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    let Some(q) = g.msgs.get_mut(&id) else { return gone() };
    if !allowed(&q.perm, &w, 2) { return EACCES; }
    if q.bytes + len > q.max || q.list.len() as u64 >= q.max {
        drop(g);
        return if flags & IPC_NOWAIT as u64 != 0 { EAGAIN } else { msg_wait(tf) };
    }
    q.list.push((kind, data));
    q.bytes += len; q.stime = now(); q.lspid = w.tgid;
    drop(g);
    moved();
    0
}

fn msgrcv(tf: &mut TrapFrame, id: i32, at: u64, len: u64, want: i64, flags: u64) -> i64 {
    const NOERROR: u64 = 0o10000; const EXCEPT: u64 = 0o20000; const COPY: u64 = 0o40000;
    if (len as i64) < 0 || flags & COPY != 0 && (flags & EXCEPT != 0 || flags & IPC_NOWAIT as u64 == 0) { return EINVAL; }
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    let Some(q) = g.msgs.get_mut(&id) else { return gone() };
    if !allowed(&q.perm, &w, 4) { return EACCES; }
    let i = match want {
        // (the number of the message, which stays where it is)
        k if flags & COPY != 0 => usize::try_from(k).ok().filter(|&k| k < q.list.len()),
        0 => (!q.list.is_empty()).then_some(0),
        t if t > 0 => q.list.iter().position(|m| (m.0 == t) != (flags & EXCEPT != 0)),
        // the lowest type up to this
        t => q.list.iter().enumerate().filter(|(_, m)| m.0 <= t.saturating_neg()).min_by_key(|(i, m)| (m.0, *i)).map(|(i, _)| i),
    };
    let Some(i) = i else { drop(g); return if flags & IPC_NOWAIT as u64 != 0 { -42 } else { msg_wait(tf) } }; // ENOMSG
    let size = q.list[i].1.len() as u64;
    if size > len && flags & NOERROR == 0 { return E2BIG; }
    let n = size.min(len) as usize;
    if let Err(e) = put(at, q.list[i].0).and_then(|_| put_bytes(at + 8, &q.list[i].1[..n])) { return e; }
    if flags & COPY != 0 { return n as i64; }
    q.list.remove(i);
    q.bytes -= size; q.rtime = now(); q.lrpid = w.tgid;
    drop(g);
    moved();
    n as i64
}

fn msgctl(id: i32, cmd: u64, buf: u64) -> i64 {
    let cmd = cmd & 0xff;
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    if cmd == IPC_INFO || cmd == 12 { // MSG_INFO
        let (n, bytes) = (g.msgs.values().map(|q| q.list.len()).sum::<usize>(), g.msgs.values().map(|q| q.bytes).sum::<u64>());
        let (most, room, sets) = (knobs::MSGMAX.get(), knobs::MSGMNB.get(), knobs::MSGMNI.get());
        // struct msginfo: msgpool msgmap msgmax msgmnb msgmni msgssz msgtql msgseg
        let v = if cmd == 12 { [g.msgs.len() as i32, n as i32, most as i32, room as i32, sets as i32, 16, bytes as i32, 0xffff] } else { [sets as i32 * 16, room as i32, most as i32, room as i32, sets as i32, 16, room as i32, 0xffff] };
        return match put(buf, v) { Ok(()) => g.seq[0].end(), Err(e) => e };
    }
    let id = if matches!(cmd, 11 | MSG_STAT_ANY) { match g.seq[0].at(id) { Some(k) => k, None => return EINVAL } } else { id }; // MSG_STAT
    let Some(q) = g.msgs.get_mut(&id) else { return EINVAL };
    match cmd {
        IPC_STAT | 11 | MSG_STAT_ANY => {
            if cmd != MSG_STAT_ANY && !allowed(&q.perm, &w, 4) { return EACCES; }
            let mut b = [0u8; 120];
            perm_bytes(&mut b, &q.perm);
            for (o, v) in [(48, q.stime), (56, q.rtime), (64, q.ctime), (72, q.bytes), (80, q.list.len() as u64), (88, q.max), (96, proc::ns::show(q.lspid) as u64 | (proc::ns::show(q.lrpid) as u64) << 32)] { b[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
            match put_bytes(buf, &b) { Ok(()) => if cmd != IPC_STAT { id as i64 } else { 0 }, Err(e) => e }
        }
        IPC_SET => {
            if !owner(&q.perm, &w) { return EPERM; }
            let b = match uslice(buf, 120) { Ok(b) => b.to_vec(), Err(e) => return e };
            let max = u64::from_le_bytes(b[88..96].try_into().unwrap());
            if max > knobs::MSGMNB.get() as u64 && !w.admin { return EPERM; }
            perm_set(&mut q.perm, &b);
            q.max = max; q.ctime = now();
            drop(g);
            moved();
            0
        }
        IPC_RMID => {
            if !owner(&q.perm, &w) { return EPERM; }
            g.msgs.remove(&id);
            g.seq[0].free(id);
            drop(g);
            moved();
            0
        }
        _ => EINVAL,
    }
}

/// /proc/sysvipc/msg
pub fn proc_msg() -> alloc::string::String {
    use core::fmt::Write;
    let mut s = alloc::string::String::from("       key      msqid perms      cbytes       qnum lspid lrpid   uid   gid  cuid  cgid      stime      rtime      ctime\n");
    let mut all = IPC.lock();
    for (id, x) in &own(&mut all).msgs {
        let _ = writeln!(s, "{:10} {:10} {:5o} {:11} {:10} {:5} {:5} {:5} {:5} {:5} {:5} {:10} {:10} {:10}", x.perm.key, id, x.perm.mode, x.bytes, x.list.len(), x.lspid, x.lrpid,
            x.perm.uid, x.perm.gid, x.perm.cuid, x.perm.cgid, x.stime, x.rtime, x.ctime);
    }
    s
}

// ------------------------------------------------------------------ shared memory

fn shmget(key: i32, size: u64, flags: u64) -> i64 {
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    if key != IPC_PRIVATE {
        if let Some((&id, s)) = g.segs.iter().find(|(_, s)| s.perm.key == key && !s.removed) {
            if flags & IPC_CREAT != 0 && flags & IPC_EXCL != 0 { return EEXIST; }
            if size > s.size { return EINVAL; }
            let want = ((flags & 0o777) >> 6) as u32 & 6;
            if want != 0 && !allowed(&s.perm, &w, want) { return EACCES; }
            return id as i64;
        }
        if flags & IPC_CREAT == 0 { return ENOENT; }
    }
    if size == 0 || size > knobs::SHMMAX.get() as u64 { return EINVAL; }
    let pages: u64 = g.segs.values().map(|s| s.size.div_ceil(4096)).sum();
    if g.segs.len() as i64 >= knobs::SHMMNI.get() || pages + size.div_ceil(4096) > knobs::SHMALL.get() as u64 { return ENOSPC; }
    if !super::mem::promised(size) { return ENOMEM; }
    let Some((id, seq)) = new_id(&mut g.seq[1], &knobs::SHM_NEXT) else { return ENOSPC };
    let size_pages = (size + 0xfff) & !0xfff;
    let perm = Perm { key, uid: w.uid, gid: w.gid, cuid: w.uid, cgid: w.gid, mode: (flags & 0o777) as u32, seq };
    g.segs.insert(id, Seg { perm, obj: Arc::new(ShmObj::new(size_pages)), size, atime: 0, dtime: 0, ctime: now(), cpid: w.tgid, lpid: 0, nattch: 0, removed: false });
    id as i64
}

fn shmat(id: i32, addr: u64, flags: u64) -> i64 {
    let w = who();
    let Some(sp) = proc::current_space() else { return ENOMEM };
    let (obj, len) = {
        let mut all = IPC.lock();
        let g = own(&mut all);
        let Some(s) = g.segs.get(&id) else { return EINVAL };
        let want = if flags & SHM_RDONLY != 0 { 4 } else { 6 };
        if !allowed(&s.perm, &w, want) { return EACCES; }
        (s.obj.clone(), (s.size + 0xfff) & !0xfff)
    };
    let addr = if flags & SHM_RND != 0 { addr & !0xfff } else { addr };
    if addr & 0xfff != 0 { return EINVAL; }
    let start = if addr != 0 {
        if !crate::mm::paging::user_range(addr, len) { return EINVAL; }
        if !sp.range_free(addr, addr + len) {
            if flags & SHM_REMAP == 0 { return EINVAL; }
            if sp.is_sealed(addr, addr + len) { return EPERM; }
            sp.munmap(addr, addr + len);
        }
        addr
    } else {
        match sp.find_free(len) { Some(a) => a, None => return ENOMEM }
    };
    let prot = if flags & SHM_RDONLY != 0 { 1 } else { 3 };
    sp.add_vma(Vma { start, end: start + len, prot, backing: Backing::Shm { obj, offset: 0, shared: true }, name: if prot & 2 != 0 { "SYSV" } else { "shared-ro" }, marks: 0 });
    let mut all = IPC.lock();
    let g = own(&mut all);
    if let Some(s) = g.segs.get_mut(&id) { s.nattch += 1; s.atime = now(); s.lpid = w.tgid; }
    g.att.insert((w.tgid, start), (id, len));
    start as i64
}

fn detach_locked(g: &mut Ipc, tgid: u32, addr: u64) -> Option<u64> {
    let (id, len) = g.att.remove(&(tgid, addr))?;
    if let Some(s) = g.segs.get_mut(&id) {
        s.nattch = s.nattch.saturating_sub(1);
        s.dtime = now(); s.lpid = tgid;
        if s.removed && s.nattch == 0 { g.segs.remove(&id); g.seq[1].free(id); }
    }
    Some(len)
}

fn shmdt(addr: u64) -> i64 {
    let w = who();
    let len = { let mut all = IPC.lock(); let g = own(&mut all); detach_locked(g, w.tgid, addr) };
    let Some(len) = len else { return EINVAL };
    if let Some(sp) = proc::current_space() { sp.munmap(addr, addr + len); }
    0
}

fn shmctl(id: i32, cmd: u64, _unused: u64, buf: u64) -> i64 {
    let cmd = cmd & 0xff; // IPC_64
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    match cmd {
        IPC_INFO | SHM_INFO => {
            // struct shminfo64 / shm_info: limits and usage, enough for ipcs
            let mut b = [0u8; 80];
            if cmd == IPC_INFO {
                for (i, v) in [knobs::SHMMAX.get() as u64, 1, knobs::SHMMNI.get() as u64, knobs::SHMMNI.get() as u64, knobs::SHMALL.get() as u64].iter().enumerate() { b[i * 8..i * 8 + 8].copy_from_slice(&v.to_le_bytes()); }
            } else {
                b[0..4].copy_from_slice(&(g.segs.len() as i32).to_le_bytes());
                let total: u64 = g.segs.values().map(|s| (s.size + 0xfff) / 4096).sum();
                b[8..16].copy_from_slice(&total.to_le_bytes());
                b[16..24].copy_from_slice(&g.segs.values().map(|s| s.obj.resident() as u64).sum::<u64>().to_le_bytes());
            }
            // shminfo64 is 9 longs and shm_info 6: a byte more would land on
            // whatever the caller keeps behind it
            let len = if cmd == IPC_INFO { 72 } else { 48 };
            if buf != 0 { if let Err(e) = put_bytes(buf, &b[..len]) { return e; } }
            return g.seq[1].end();
        }
        _ => {}
    }
    // SHM_STAT takes an index into the table
    let id = if matches!(cmd, SHM_STAT | SHM_STAT_ANY) { match g.seq[1].at(id) { Some(k) => k, None => return EINVAL } } else { id };
    let Some(s) = g.segs.get_mut(&id) else { return EINVAL };
    match cmd {
        IPC_STAT | SHM_STAT | SHM_STAT_ANY => {
            if cmd != SHM_STAT_ANY && !allowed(&s.perm, &w, 4) { return EACCES; }
            let mut b = [0u8; 112];
            perm_bytes(&mut b, &s.perm);
            b[48..56].copy_from_slice(&s.size.to_le_bytes());
            b[56..64].copy_from_slice(&s.atime.to_le_bytes());
            b[64..72].copy_from_slice(&s.dtime.to_le_bytes());
            b[72..80].copy_from_slice(&s.ctime.to_le_bytes());
            b[80..84].copy_from_slice(&proc::ns::show(s.cpid).to_le_bytes());
            b[84..88].copy_from_slice(&proc::ns::show(s.lpid).to_le_bytes());
            b[88..96].copy_from_slice(&s.nattch.to_le_bytes());
            if let Err(e) = put_bytes(buf, &b) { return e; }
            if cmd != IPC_STAT { id as i64 } else { 0 }
        }
        IPC_SET => {
            if !owner(&s.perm, &w) { return EPERM; }
            let b = match uslice(buf, 48) { Ok(b) => b.to_vec(), Err(e) => return e };
            perm_set(&mut s.perm, &b);
            s.ctime = now();
            0
        }
        IPC_RMID => {
            if !owner(&s.perm, &w) { return EPERM; }
            // gone once the last process detaches; the key is free at once
            s.removed = true;
            s.perm.key = IPC_PRIVATE;
            s.perm.mode |= 0o1000; // SHM_DEST
            if s.nattch == 0 { g.segs.remove(&id); g.seq[1].free(id); }
            0
        }
        SHM_LOCK | SHM_UNLOCK => {
            if !w.lock && w.uid != s.perm.uid && w.uid != s.perm.cuid { return EPERM; }
            if cmd == SHM_LOCK { s.perm.mode |= 0o2000; } else { s.perm.mode &= !0o2000; }
            0
        }
        _ => EINVAL,
    }
}

// ------------------------------------------------------------------ semaphores

fn semget(key: i32, nsems: i64, flags: u64) -> i64 {
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    if key != IPC_PRIVATE {
        if let Some((&id, s)) = g.sets.iter().find(|(_, s)| s.perm.key == key) {
            if flags & IPC_CREAT != 0 && flags & IPC_EXCL != 0 { return EEXIST; }
            if nsems as usize > s.sems.len() { return EINVAL; }
            let want = ((flags & 0o777) >> 6) as u32 & 6;
            if want != 0 && !allowed(&s.perm, &w, want) { return EACCES; }
            return id as i64;
        }
        if flags & IPC_CREAT == 0 { return ENOENT; }
    }
    let most = sem_limits();
    if nsems <= 0 || nsems as u64 > most[0] { return EINVAL; }
    if g.sets.len() as u64 >= most[3] || g.sets.values().map(|s| s.sems.len() as u64).sum::<u64>() + nsems as u64 > most[1] { return ENOSPC; }
    let Some((id, seq)) = new_id(&mut g.seq[2], &knobs::SEM_NEXT) else { return ENOSPC };
    let perm = Perm { key, uid: w.uid, gid: w.gid, cuid: w.uid, cgid: w.gid, mode: (flags & 0o777) as u32, seq };
    let sems = (0..nsems).map(|_| Sem { val: 0, pid: 0 }).collect();
    g.sets.insert(id, SemSet { perm, sems, otime: 0, ctime: now() });
    id as i64
}

/// semop/semtimedop: all operations at once, or none (sleeping until they can)
fn semop(tf: &mut TrapFrame, id: i32, sops: u64, nsops: usize, timeout: u64) -> i64 {
    if nsops == 0 || id < 0 { return EINVAL; }
    if nsops as u64 > sem_limits()[2] { return E2BIG; }
    let raw = match uslice(sops, nsops * 6) { Ok(b) => b.to_vec(), Err(e) => return e };
    let ops: Vec<(u16, i16, i16)> = raw.chunks(6).map(|c| (u16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]]), i16::from_le_bytes([c[4], c[5]]))).collect();
    let limit = match timespec_ns(timeout) { Ok(ns) => ns, Err(e) => return e };
    let w = who();
    {
        let mut all = IPC.lock();
        let g = own(&mut all);
        let me = proc::current_pid();
        g.wait.remove(&me);
        let Some(set) = g.sets.get_mut(&id) else { return gone() };
        let write = ops.iter().any(|o| o.1 != 0);
        if !allowed(&set.perm, &w, if write { 2 } else { 4 }) { return EACCES; }
        if ops.iter().any(|o| o.0 as usize >= set.sems.len()) { return EFBIG; }
        // try them all on a copy
        let mut vals: Vec<i32> = set.sems.iter().map(|s| s.val).collect();
        let mut block = None;
        for &(num, op, flg) in &ops {
            let v = &mut vals[num as usize];
            if op > 0 {
                if *v + op as i32 > SEMVMX { return ERANGE; }
                *v += op as i32;
            } else if op < 0 {
                if *v + (op as i32) < 0 { block = Some((flg, num, false)); break; }
                *v += op as i32;
            } else if *v != 0 { block = Some((flg, num, true)); break; }
        }
        match block {
            None => {
                let mut changed = false;
                for (i, s) in set.sems.iter_mut().enumerate() { if s.val != vals[i] { s.val = vals[i]; s.pid = w.tgid; changed = true; } }
                if changed { proc::bump(&SEMS); }
                for &(num, op, _) in &ops { set.sems[num as usize].pid = w.tgid; let _ = op; }
                set.otime = now();
                for &(num, op, flg) in &ops {
                    if flg & SEM_UNDO != 0 && op != 0 {
                        let e = g.undo.entry((w.tgid, id, num)).or_insert(0);
                        *e -= op as i32;
                    }
                }
                return 0;
            }
            Some((flg, ..)) if flg & IPC_NOWAIT != 0 => return EAGAIN,
            Some((_, num, zero)) => { g.wait.insert(me, (id, num, zero)); }
        }
    }
    // wait, then try again (the syscall restarts); semtimedop gives up at its timeout
    let deadline = match wait_deadline(limit) { Ok(d) => d, Err(()) => return EAGAIN };
    if proc::with_current(|p| p.sig.deliverable() != 0) { return EINTR; }
    proc::block_current(tf, proc::Block::Seq(&SEMS, SEMS.load(core::sync::atomic::Ordering::Relaxed), deadline));
    0
}

fn semctl(id: i32, num: usize, cmd: u64, arg: u64) -> i64 {
    let cmd = cmd & 0xff; // IPC_64
    let w = who();
    let mut all = IPC.lock();
    let g = own(&mut all);
    if cmd == IPC_INFO || cmd == SEM_INFO {
        // struct seminfo: semmap semmni semmns semmnu semmsl semopm semume semusz semvmx semaem
        let used: usize = g.sets.values().map(|s| s.sems.len()).sum();
        let l = sem_limits().map(|v| v.min(i32::MAX as u64) as i32);
        let v: [i32; 10] = [l[1], l[3], l[1], l[1], l[0], l[2], 500,
            if cmd == SEM_INFO { g.sets.len() as i32 } else { 20 }, SEMVMX, if cmd == SEM_INFO { used as i32 } else { 32767 }];
        let mut b = [0u8; 40];
        for (i, x) in v.iter().enumerate() { b[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes()); }
        if arg != 0 { if let Err(e) = put_bytes(arg, &b) { return e; } }
        return g.seq[2].end();
    }
    let id = if matches!(cmd, SEM_STAT | SEM_STAT_ANY) { match g.seq[2].at(id) { Some(k) => k, None => return EINVAL } } else { id };
    let waits = if matches!(cmd, GETNCNT | GETZCNT) {
        // (one that was woken by a signal has not told)
        let there = proc::PROCS.lock();
        g.wait.iter().filter(|(p, v)| v.0 == id && v.1 as usize == num && v.2 == (cmd == GETZCNT) && there.get(p).is_some_and(|p| matches!(&p.state, proc::State::Blocked(proc::Block::Seq(at, ..)) if core::ptr::eq(*at, &SEMS)))).count()
    } else { 0 };
    let Some(set) = g.sets.get_mut(&id) else { return EINVAL };
    let n = set.sems.len();
    match cmd {
        IPC_STAT | SEM_STAT | SEM_STAT_ANY => {
            if cmd != SEM_STAT_ANY && !allowed(&set.perm, &w, 4) { return EACCES; }
            let mut b = [0u8; 104];
            perm_bytes(&mut b, &set.perm);
            b[48..56].copy_from_slice(&set.otime.to_le_bytes());
            // (x86_64 has room for a second half after each time)
            let (ctime, sems, len) = if cfg!(target_arch = "x86_64") { (64, 80, 104) } else { (56, 64, 88) };
            b[ctime..ctime + 8].copy_from_slice(&set.ctime.to_le_bytes());
            b[sems..sems + 8].copy_from_slice(&(n as u64).to_le_bytes());
            if let Err(e) = put_bytes(arg, &b[..len]) { return e; }
            if cmd != IPC_STAT { id as i64 } else { 0 }
        }
        IPC_SET => {
            if !owner(&set.perm, &w) { return EPERM; }
            let b = match uslice(arg, 48) { Ok(b) => b.to_vec(), Err(e) => return e };
            perm_set(&mut set.perm, &b);
            set.ctime = now();
            0
        }
        IPC_RMID => {
            if !owner(&set.perm, &w) { return EPERM; }
            g.sets.remove(&id);
            g.seq[2].free(id);
            g.undo.retain(|k, _| k.1 != id);
            proc::bump(&SEMS);
            0
        }
        GETVAL | GETPID | GETNCNT | GETZCNT => {
            if num >= n { return EINVAL; }
            if !allowed(&set.perm, &w, 4) { return EACCES; }
            match cmd { GETVAL => set.sems[num].val as i64, GETPID => proc::ns::show(set.sems[num].pid) as i64, _ => waits as i64 }
        }
        GETALL => {
            if !allowed(&set.perm, &w, 4) { return EACCES; }
            let b: Vec<u8> = set.sems.iter().flat_map(|s| (s.val as u16).to_le_bytes()).collect();
            match put_bytes(arg, &b) { Ok(()) => 0, Err(e) => e }
        }
        SETVAL => {
            if num >= n { return EINVAL; }
            if !allowed(&set.perm, &w, 2) { return EACCES; }
            let v = arg as i32;
            if !(0..=SEMVMX).contains(&v) { return ERANGE; }
            set.sems[num].val = v;
            set.sems[num].pid = w.tgid;
            set.ctime = now();
            g.undo.retain(|k, _| !(k.1 == id && k.2 as usize == num));
            proc::bump(&SEMS);
            0
        }
        SETALL => {
            if !allowed(&set.perm, &w, 2) { return EACCES; }
            let b = match uslice(arg, n * 2) { Ok(b) => b.to_vec(), Err(e) => return e };
            let vals: Vec<i32> = b.chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]) as i32).collect();
            if vals.iter().any(|v| *v > SEMVMX) { return ERANGE; }
            for (i, v) in vals.into_iter().enumerate() { set.sems[i].val = v; set.sems[i].pid = w.tgid; }
            set.ctime = now();
            g.undo.retain(|k, _| k.1 != id);
            proc::bump(&SEMS);
            0
        }
        _ => EINVAL,
    }
}

// ------------------------------------------------------------------ process life

/// fork: the child inherits the parent's attachments
pub fn fork(parent: u32, child: u32) {
    for g in IPC.lock().values_mut() {
    let inherited: Vec<(u64, (i32, u64))> = g.att.iter().filter(|(k, _)| k.0 == parent).map(|(k, v)| (k.1, *v)).collect();
    for (addr, (id, len)) in inherited {
        if let Some(s) = g.segs.get_mut(&id) { s.nattch += 1; }
        g.att.insert((child, addr), (id, len));
    }
    }
}

/// exec: the old address space and its attachments are gone
pub fn exec(tgid: u32) {
    for g in IPC.lock().values_mut() { detach_all(g, tgid); }
}

/// exit: detach everything, apply the SEM_UNDO adjustments
pub fn exit(tgid: u32) {
    let Some(mut all) = IPC.try_lock() else { return };
    for g in all.values_mut() {
    detach_all(g, tgid);
    let undo: Vec<((u32, i32, u16), i32)> = g.undo.iter().filter(|(k, _)| k.0 == tgid).map(|(k, v)| (*k, *v)).collect();
    for ((_, id, num), adj) in undo {
        g.undo.remove(&(tgid, id, num));
        if let Some(set) = g.sets.get_mut(&id) {
            if let Some(s) = set.sems.get_mut(num as usize) { s.val = (s.val + adj).clamp(0, SEMVMX); proc::bump(&SEMS); }
        }
    }
    }
}

fn detach_all(g: &mut Ipc, tgid: u32) {
    let mine: Vec<u64> = g.att.keys().filter(|k| k.0 == tgid).map(|k| k.1).collect();
    for a in mine { detach_locked(g, tgid, a); }
}

/// /proc/sysvipc/{shm,sem}
pub fn proc_shm() -> alloc::string::String {
    use core::fmt::Write;
    let mut all = IPC.lock();
    let g = own(&mut all);
    let mut s = alloc::string::String::from("       key      shmid perms                  size  cpid  lpid nattch   uid   gid  cuid  cgid      atime      dtime      ctime                   rss                  swap\n");
    for (id, x) in &g.segs {
        let _ = writeln!(s, "{:10} {:10} {:5o} {:21} {:5} {:5} {:6} {:5} {:5} {:5} {:5} {:10} {:10} {:10} {:21} {:21}", x.perm.key, id, x.perm.mode, x.size,
            x.cpid, x.lpid, x.nattch, x.perm.uid, x.perm.gid, x.perm.cuid, x.perm.cgid, x.atime, x.dtime, x.ctime, x.obj.resident() * 4096, 0);
    }
    s
}

pub fn proc_sem() -> alloc::string::String {
    use core::fmt::Write;
    let mut all = IPC.lock();
    let g = own(&mut all);
    let mut s = alloc::string::String::from("       key      semid perms      nsems   uid   gid  cuid  cgid      otime      ctime\n");
    for (id, x) in &g.sets {
        let _ = writeln!(s, "{:10} {:10} {:5o} {:10} {:5} {:5} {:5} {:5} {:10} {:10}", x.perm.key, id, x.perm.mode, x.sems.len(),
            x.perm.uid, x.perm.gid, x.perm.cuid, x.perm.cgid, x.otime, x.ctime);
    }
    s
}
