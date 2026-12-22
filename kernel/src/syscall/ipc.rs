//! System V IPC: shared memory segments (shmget/shmat/shmdt/shmctl) and
//! semaphore sets (semget/semop/semtimedop/semctl), with SEM_UNDO.
//!
//! Users: alsa-lib's dmix/dshare (the default ALSA device mixes several
//! programs through a shared segment and a semaphore), X11's MIT-SHM, Qt and
//! PulseAudio clients. Segments are shared memory objects (mm::shm), so an
//! attached segment is a MAP_SHARED mapping of the same frames in every process.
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
const SHMMAX: u64 = 1 << 32; const SEMMSL: usize = 32000; const SEMOPM: usize = 500; const SEMVMX: i32 = 32767;

#[derive(Clone)]
struct Perm { key: i32, uid: u32, gid: u32, cuid: u32, cgid: u32, mode: u32, seq: u16 }


struct Seg { perm: Perm, obj: Arc<ShmObj>, size: u64, atime: u64, dtime: u64, ctime: u64, cpid: u32, lpid: u32, nattch: u64, removed: bool }

struct Sem { val: i32, pid: u32 }
struct SemSet { perm: Perm, sems: Vec<Sem>, otime: u64, ctime: u64 }

struct Ipc {
    segs: BTreeMap<i32, Seg>,
    sets: BTreeMap<i32, SemSet>,
    /// attached segments: (tgid, address) -> (shmid, length)
    att: BTreeMap<(u32, u64), (i32, u64)>,
    /// SEM_UNDO adjustments: (tgid, semid, semnum) -> adjustment
    undo: BTreeMap<(u32, i32, u16), i32>,
    seq: u16,
}

static IPC: Mutex<Ipc> = Mutex::new(Ipc { segs: BTreeMap::new(), sets: BTreeMap::new(), att: BTreeMap::new(), undo: BTreeMap::new(), seq: 0 });

fn now() -> u64 { crate::time::now_us() / 1_000_000 }

struct Who { tgid: u32, uid: u32, gid: u32, groups: Vec<u32>, /// CAP_IPC_OWNER, CAP_SYS_ADMIN
    all: bool, admin: bool }
fn who() -> Who { proc::with_current(|p| Who { tgid: p.tgid, uid: p.uid, gid: p.gid, groups: p.groups.clone(), all: p.capable(proc::cred::CAP_IPC_OWNER), admin: p.capable(proc::cred::CAP_SYS_ADMIN) }) }

/// read (4) / write (2) permission on an object
fn allowed(p: &Perm, w: &Who, want: u32) -> bool {
    if w.all { return true; }
    let bits = if w.uid == p.uid || w.uid == p.cuid { p.mode >> 6 }
        else if w.gid == p.gid || w.gid == p.cgid || w.groups.contains(&p.gid) { p.mode >> 3 } else { p.mode };
    bits & want == want
}
fn owner(p: &Perm, w: &Who) -> bool { w.admin || w.uid == p.uid || w.uid == p.cuid }

/// a fresh id (never reused soon: stale ids of removed objects fail with EINVAL)
fn new_id(g: &mut Ipc, used: impl Fn(i32) -> bool) -> Option<i32> {
    for _ in 0..65536 {
        g.seq = g.seq.wrapping_add(1);
        let id = g.seq as i32;
        if !used(id) { return Some(id); }
    }
    None
}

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

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64) -> i64 {
    match n {
        29 => shmget(a as i32, b, c),
        30 => shmat(a as i32, b, c),
        31 => shmctl(a as i32, b, 0, c),
        67 => shmdt(a),
        64 => semget(a as i32, b as i64, c),
        65 => semop(tf, a as i32, b, c as usize, 0),
        220 => semop(tf, a as i32, b, c as usize, d),
        66 => semctl(a as i32, b as usize, c, d),
        _ => ENOSYS,
    }
}

// ------------------------------------------------------------------ shared memory

fn shmget(key: i32, size: u64, flags: u64) -> i64 {
    let w = who();
    let mut g = IPC.lock();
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
    if size == 0 || size > SHMMAX { return EINVAL; }
    let used: Vec<i32> = g.segs.keys().copied().collect();
    let Some(id) = new_id(&mut g, |i| used.contains(&i)) else { return ENOSPC };
    let seq = g.seq;
    let size_pages = (size + 0xfff) & !0xfff;
    let perm = Perm { key, uid: w.uid, gid: w.gid, cuid: w.uid, cgid: w.gid, mode: (flags & 0o777) as u32, seq };
    g.segs.insert(id, Seg { perm, obj: Arc::new(ShmObj::new(size_pages)), size, atime: 0, dtime: 0, ctime: now(), cpid: w.tgid, lpid: 0, nattch: 0, removed: false });
    id as i64
}

fn shmat(id: i32, addr: u64, flags: u64) -> i64 {
    let w = who();
    let Some(sp) = proc::current_space() else { return ENOMEM };
    let (obj, len) = {
        let g = IPC.lock();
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
            sp.munmap(addr, addr + len);
        }
        addr
    } else {
        match sp.find_free(len) { Some(a) => a, None => return ENOMEM }
    };
    let prot = if flags & SHM_RDONLY != 0 { 1 } else { 3 };
    sp.add_vma(Vma { start, end: start + len, prot, backing: Backing::Shm { obj, offset: 0, shared: true }, name: if prot & 2 != 0 { "SYSV" } else { "shared-ro" } });
    let mut g = IPC.lock();
    if let Some(s) = g.segs.get_mut(&id) { s.nattch += 1; s.atime = now(); s.lpid = w.tgid; }
    g.att.insert((w.tgid, start), (id, len));
    start as i64
}

fn detach_locked(g: &mut Ipc, tgid: u32, addr: u64) -> Option<u64> {
    let (id, len) = g.att.remove(&(tgid, addr))?;
    if let Some(s) = g.segs.get_mut(&id) {
        s.nattch = s.nattch.saturating_sub(1);
        s.dtime = now(); s.lpid = tgid;
        if s.removed && s.nattch == 0 { g.segs.remove(&id); }
    }
    Some(len)
}

fn shmdt(addr: u64) -> i64 {
    let w = who();
    let len = { let mut g = IPC.lock(); detach_locked(&mut g, w.tgid, addr) };
    let Some(len) = len else { return EINVAL };
    if let Some(sp) = proc::current_space() { sp.munmap(addr, addr + len); }
    0
}

fn shmctl(id: i32, cmd: u64, _unused: u64, buf: u64) -> i64 {
    let cmd = cmd & 0xff; // IPC_64
    let w = who();
    let mut g = IPC.lock();
    match cmd {
        IPC_INFO | SHM_INFO => {
            // struct shminfo64 / shm_info: limits and usage, enough for ipcs
            let mut b = [0u8; 80];
            if cmd == IPC_INFO {
                for (i, v) in [SHMMAX, 1, 4096, 4096, SHMMAX / 4096].iter().enumerate() { b[i * 8..i * 8 + 8].copy_from_slice(&v.to_le_bytes()); }
            } else {
                b[0..4].copy_from_slice(&(g.segs.len() as i32).to_le_bytes());
                let total: u64 = g.segs.values().map(|s| (s.size + 0xfff) / 4096).sum();
                b[8..16].copy_from_slice(&total.to_le_bytes());
                b[16..24].copy_from_slice(&total.to_le_bytes());
            }
            if buf != 0 { if let Err(e) = put_bytes(buf, &b) { return e; } }
            return g.segs.keys().max().copied().unwrap_or(0) as i64;
        }
        _ => {}
    }
    // SHM_STAT takes an index into the table
    let id = if cmd == SHM_STAT { match g.segs.keys().nth(id.max(0) as usize) { Some(&k) => k, None => return EINVAL } } else { id };
    let Some(s) = g.segs.get_mut(&id) else { return EINVAL };
    match cmd {
        IPC_STAT | SHM_STAT => {
            if !allowed(&s.perm, &w, 4) { return EACCES; }
            let mut b = [0u8; 112];
            perm_bytes(&mut b, &s.perm);
            b[48..56].copy_from_slice(&s.size.to_le_bytes());
            b[56..64].copy_from_slice(&s.atime.to_le_bytes());
            b[64..72].copy_from_slice(&s.dtime.to_le_bytes());
            b[72..80].copy_from_slice(&s.ctime.to_le_bytes());
            b[80..84].copy_from_slice(&s.cpid.to_le_bytes());
            b[84..88].copy_from_slice(&s.lpid.to_le_bytes());
            b[88..96].copy_from_slice(&s.nattch.to_le_bytes());
            if let Err(e) = put_bytes(buf, &b) { return e; }
            if cmd == SHM_STAT { id as i64 } else { 0 }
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
            if s.nattch == 0 { g.segs.remove(&id); }
            0
        }
        SHM_LOCK | SHM_UNLOCK => 0,
        _ => EINVAL,
    }
}

// ------------------------------------------------------------------ semaphores

fn semget(key: i32, nsems: i64, flags: u64) -> i64 {
    let w = who();
    let mut g = IPC.lock();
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
    if nsems <= 0 || nsems as usize > SEMMSL { return EINVAL; }
    let used: Vec<i32> = g.sets.keys().copied().collect();
    let Some(id) = new_id(&mut g, |i| used.contains(&i)) else { return ENOSPC };
    let seq = g.seq;
    let perm = Perm { key, uid: w.uid, gid: w.gid, cuid: w.uid, cgid: w.gid, mode: (flags & 0o777) as u32, seq };
    let sems = (0..nsems).map(|_| Sem { val: 0, pid: 0 }).collect();
    g.sets.insert(id, SemSet { perm, sems, otime: 0, ctime: now() });
    id as i64
}

/// semop/semtimedop: all operations at once, or none (sleeping until they can)
fn semop(tf: &mut TrapFrame, id: i32, sops: u64, nsops: usize, timeout: u64) -> i64 {
    if nsops == 0 || nsops > SEMOPM { return if nsops == 0 { EINVAL } else { E2BIG }; }
    let raw = match uslice(sops, nsops * 6) { Ok(b) => b.to_vec(), Err(e) => return e };
    let ops: Vec<(u16, i16, i16)> = raw.chunks(6).map(|c| (u16::from_le_bytes([c[0], c[1]]), i16::from_le_bytes([c[2], c[3]]), i16::from_le_bytes([c[4], c[5]]))).collect();
    let tmo_ms = if timeout != 0 {
        let t = match uslice(timeout, 16) { Ok(b) => b.to_vec(), Err(e) => return e };
        let (s, ns) = (i64::from_le_bytes(t[0..8].try_into().unwrap()), i64::from_le_bytes(t[8..16].try_into().unwrap()));
        if s < 0 || !(0..1_000_000_000).contains(&ns) { return EINVAL; }
        s * 1000 + ns / 1_000_000
    } else { -1 };
    let w = who();
    {
        let mut g = IPC.lock();
        let Some(set) = g.sets.get_mut(&id) else { return EINVAL };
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
                if *v + (op as i32) < 0 { block = Some(flg); break; }
                *v += op as i32;
            } else if *v != 0 { block = Some(flg); break; }
        }
        match block {
            None => {
                for (i, s) in set.sems.iter_mut().enumerate() { if s.val != vals[i] { s.val = vals[i]; s.pid = w.tgid; } }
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
            Some(flg) if flg & IPC_NOWAIT != 0 => return EAGAIN,
            Some(_) => {}
        }
    }
    // wait, then try again (the syscall restarts); semtimedop gives up at its timeout
    let deadline = match wait_deadline(tmo_ms) { Ok(d) => d, Err(()) => return EAGAIN };
    if proc::with_current(|p| p.sig.deliverable() != 0) { return EINTR; }
    let next = crate::arch::pit::uptime_ms() + 2;
    proc::block_current(tf, proc::Block::Until(if deadline != 0 { next.min(deadline) } else { next }));
    0
}

fn semctl(id: i32, num: usize, cmd: u64, arg: u64) -> i64 {
    let cmd = cmd & 0xff; // IPC_64
    let w = who();
    let mut g = IPC.lock();
    if cmd == IPC_INFO || cmd == SEM_INFO {
        // struct seminfo: semmap semmni semmns semmnu semmsl semopm semume semusz semvmx semaem
        let used: usize = g.sets.values().map(|s| s.sems.len()).sum();
        let v: [i32; 10] = [32000, 32000, 1 << 30, 32000, SEMMSL as i32, SEMOPM as i32, 500,
            if cmd == SEM_INFO { g.sets.len() as i32 } else { 20 }, SEMVMX, if cmd == SEM_INFO { used as i32 } else { 32767 }];
        let mut b = [0u8; 40];
        for (i, x) in v.iter().enumerate() { b[i * 4..i * 4 + 4].copy_from_slice(&x.to_le_bytes()); }
        if arg != 0 { if let Err(e) = put_bytes(arg, &b) { return e; } }
        return g.sets.keys().max().copied().unwrap_or(0) as i64;
    }
    let id = if cmd == SEM_STAT { match g.sets.keys().nth(id.max(0) as usize) { Some(&k) => k, None => return EINVAL } } else { id };
    let Some(set) = g.sets.get_mut(&id) else { return EINVAL };
    let n = set.sems.len();
    match cmd {
        IPC_STAT | SEM_STAT => {
            if !allowed(&set.perm, &w, 4) { return EACCES; }
            let mut b = [0u8; 104];
            perm_bytes(&mut b, &set.perm);
            b[48..56].copy_from_slice(&set.otime.to_le_bytes());
            b[64..72].copy_from_slice(&set.ctime.to_le_bytes());
            b[80..88].copy_from_slice(&(n as u64).to_le_bytes());
            if let Err(e) = put_bytes(arg, &b) { return e; }
            if cmd == SEM_STAT { id as i64 } else { 0 }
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
            g.undo.retain(|k, _| k.1 != id);
            0
        }
        GETVAL | GETPID | GETNCNT | GETZCNT => {
            if num >= n { return EINVAL; }
            if !allowed(&set.perm, &w, 4) { return EACCES; }
            match cmd { GETVAL => set.sems[num].val as i64, GETPID => set.sems[num].pid as i64, _ => 0 }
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
            0
        }
        _ => EINVAL,
    }
}

// ------------------------------------------------------------------ process life

/// fork: the child inherits the parent's attachments
pub fn fork(parent: u32, child: u32) {
    let mut g = IPC.lock();
    let inherited: Vec<(u64, (i32, u64))> = g.att.iter().filter(|(k, _)| k.0 == parent).map(|(k, v)| (k.1, *v)).collect();
    for (addr, (id, len)) in inherited {
        if let Some(s) = g.segs.get_mut(&id) { s.nattch += 1; }
        g.att.insert((child, addr), (id, len));
    }
}

/// exec: the old address space and its attachments are gone
pub fn exec(tgid: u32) {
    let mut g = IPC.lock();
    let mine: Vec<u64> = g.att.keys().filter(|k| k.0 == tgid).map(|k| k.1).collect();
    for a in mine { detach_locked(&mut g, tgid, a); }
}

/// exit: detach everything, apply the SEM_UNDO adjustments
pub fn exit(tgid: u32) {
    let Some(mut g) = IPC.try_lock() else { return };
    let mine: Vec<u64> = g.att.keys().filter(|k| k.0 == tgid).map(|k| k.1).collect();
    for a in mine { detach_locked(&mut g, tgid, a); }
    let undo: Vec<((u32, i32, u16), i32)> = g.undo.iter().filter(|(k, _)| k.0 == tgid).map(|(k, v)| (*k, *v)).collect();
    for ((_, id, num), adj) in undo {
        g.undo.remove(&(tgid, id, num));
        if let Some(set) = g.sets.get_mut(&id) {
            if let Some(s) = set.sems.get_mut(num as usize) { s.val = (s.val + adj).clamp(0, SEMVMX); }
        }
    }
}

/// /proc/sysvipc/{shm,sem}
pub fn proc_shm() -> alloc::string::String {
    use core::fmt::Write;
    let g = IPC.lock();
    let mut s = alloc::string::String::from("       key      shmid perms                  size  cpid  lpid nattch   uid   gid  cuid  cgid      atime      dtime      ctime\n");
    for (id, x) in &g.segs {
        let _ = writeln!(s, "{:10} {:10} {:5o} {:21} {:5} {:5} {:6} {:5} {:5} {:5} {:5} {:10} {:10} {:10}", x.perm.key, id, x.perm.mode, x.size,
            x.cpid, x.lpid, x.nattch, x.perm.uid, x.perm.gid, x.perm.cuid, x.perm.cgid, x.atime, x.dtime, x.ctime);
    }
    s
}

pub fn proc_sem() -> alloc::string::String {
    use core::fmt::Write;
    let g = IPC.lock();
    let mut s = alloc::string::String::from("       key      semid perms      nsems   uid   gid  cuid  cgid      otime      ctime\n");
    for (id, x) in &g.sets {
        let _ = writeln!(s, "{:10} {:10} {:5o} {:10} {:5} {:5} {:5} {:5} {:10} {:10}", x.perm.key, id, x.perm.mode, x.sems.len(),
            x.perm.uid, x.perm.gid, x.perm.cuid, x.perm.cgid, x.otime, x.ctime);
    }
    s
}
