//! Calls of Linux that stand on their own: descriptors by the range, other
//! processes' memory, scheduling, the clock's discipline.
use super::*;
use crate::proc::cred;
use alloc::sync::Arc;
use alloc::vec;
use core::sync::atomic::{AtomicI64, Ordering};

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> Option<i64> {
    Some(match n {
        // personality: the old one. Of its bits only ADDR_NO_RANDOMIZE counts
        135 => proc::with_current(|p| { let old = p.persona; if a as u32 != u32::MAX { p.persona = a as u32; } old as i64 }),
        140 => getpriority(a as u32, b as u32),
        141 => setpriority(a as u32, b as u32, c as i32),
        142 | 143 if b == 0 || (a as i32) < 0 => EINVAL,
        144 if c == 0 || (a as i32) < 0 => EINVAL,
        145 | 148 if (a as i32) < 0 => EINVAL,
        142 => match get::<i32>(b) { Ok(prio) => { let pol = match of(a as u32, |p| p.policy) { Ok(p) => p, Err(e) => return Some(e) }; set_policy(a as u32, pol as i32, prio) } Err(e) => e },
        143 => match of(a as u32, |p| if p.policy == 6 { 0 } else { p.rtprio as i32 }) { Ok(v) => ok(put(b, v)), Err(e) => e },
        144 => match get::<i32>(c) { Ok(prio) => set_policy(a as u32, b as i32, prio), Err(e) => e },
        145 => match of(a as u32, |p| p.policy as i64 | if p.plain_heirs { 0x4000_0000 } else { 0 }) { Ok(v) => v, Err(e) => e },
        146 | 147 => match a { 1 | 2 => if n == 146 { 99 } else { 1 }, 0 | 3 | 5 | 6 => 0, _ => EINVAL },
        // (0: one of SCHED_FIFO goes on until it stops)
        148 => match of(a as u32, |p| p.policy) { Ok(policy) => { let ns = match policy { 1 | 6 => 0, 2 => crate::sysctl::knobs::RR_SLICE.get().max(1) as i64 * 1_000_000, _ => crate::sysctl::TIMESLICE.get() as i64 * 1_000_000 }; ok(put(b, [0i64, ns])) } Err(e) => e },
        153 => if is_root() { 0 } else { EPERM }, // vhangup
        159 => adjtimex(a),
        172 => iopl(a as u32),
        173 => ioperm(a, b, c != 0),
        203 => setaffinity(a as u32, b, c),
        204 => getaffinity(a as u32, b, c),
        237 => super::numa::mbind(a, b, c as u32, d, e, f as u32),
        238 => super::numa::set(a as u32, b, c),
        239 => super::numa::get_policy(a, b, c, d, e as u32),
        251 => ioprio(a as u32, b as u32, Some(c as u32)),
        252 => ioprio(a as u32, b as u32, None),
        261 => super::fs::sys_utime(a as i64, b, c, 2),
        275 => super::fs::sys_splice(tf, a, b, c, d, e, f as u32),
        276 => super::fs::sys_tee(tf, a, b, c, d as u32),
        278 => super::fs::sys_vmsplice(tf, a, b, c, d as u32),
        303 => crate::fs::handle::sys_name(a as i32 as i64, b, c, d, e as u32),
        304 => crate::fs::handle::sys_open(a as i32 as i64, b, c as u32),
        305 => match a as i32 { 0 => adjtimex(b), 1 | 4..=9 | 11 => EOPNOTSUPP, 2 | 3 => EOPNOTSUPP, _ => EINVAL },
        309 => { if let Err(e) = (if a == 0 { Ok(()) } else { put(a, crate::arch::smp::id() as u32) }).and_then(|_| if b == 0 { Ok(()) } else { put(b, 0u32) }) { return Some(e); } 0 }
        310 | 311 => process_vm(a as u32, b, c, d, e, f, n == 311),
        312 => kcmp(a as u32, b as u32, c as u32, d, e),
        314 => if b == 0 || (a as i32) < 0 || c as u32 != 0 { EINVAL } else { sched_setattr(a as u32, b) },
        315 => if b == 0 || (a as i32) < 0 || d as u32 != 0 { EINVAL } else { sched_getattr(a as u32, b, c as u32) },
        321 => crate::bpf::sys_bpf(a as u32, b, c),
        324 => membarrier(a as i32, b as u32),
        325 => if c & !1 != 0 { EINVAL } else { super::mem::sys_mlock(149, a, b, c as u32) },
        424 => super::pidfd::sys_send_signal(a, b as u32, c, d as u32),
        434 => super::pidfd::sys_open(a as u32, b as u32),
        436 => close_range(a, b, c as u32),
        437 => openat2(tf, a as i64, b, c, d),
        438 => super::pidfd::sys_getfd(a, b, c as u32),
        452 => if d & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH) != 0 { EINVAL } else if d & AT_EMPTY_PATH != 0 && ustr(b).is_ok_and(|s| s.is_empty()) { super::fs::chmod_fd(a, c as u32) } else if d & AT_SYMLINK_NOFOLLOW != 0 { fchmod_link(a as i64, b, c as u32) } else { super::fs::sys_fchmodat(a as i64, b, c as u32) },
        _ => return None,
    })
}

fn ok(r: Result<(), i64>) -> i64 { match r { Ok(()) => 0, Err(e) => e } }

/// Something about task `pid` (0: the caller).
fn of<R>(pid: u32, f: impl FnOnce(&proc::Process) -> R) -> Result<R, i64> {
    let pid = if pid == 0 { proc::current_pid() } else { pid };
    proc::PROCS.lock().get(&pid).filter(|p| !matches!(p.state, State::Zombie(_))).map(f).ok_or(ESRCH)
}

// ------------------------------------------------------------ descriptors

fn close_range(first: u64, last: u64, flags: u32) -> i64 {
    if flags & !6 != 0 || first > last || first > u32::MAX as u64 { return EINVAL; }
    if flags & 2 != 0 {
        // a table of its own first
        let own = proc::with_current(|p| p.files.clone()).lock().duplicate();
        let old = proc::with_current(|p| core::mem::replace(&mut p.files, own));
        drop(old);
    }
    let files = proc::with_current(|p| p.files.clone());
    let open: Vec<u64> = { let g = files.lock(); (first as usize..g.fds.len().min((last as usize).saturating_add(1))).filter(|i| g.fds[*i].is_some()).map(|i| i as u64).collect() };
    for fd in open { if flags & 4 != 0 { files.lock().cloexec[fd as usize] = true; } else { close_fd(fd); } }
    0
}

fn openat2(tf: &mut TrapFrame, dirfd: i64, path: u64, how: u64, size: u64) -> i64 {
    if size < 24 { return EINVAL; }
    let h: [u64; 3] = match get(how) { Ok(h) => h, Err(e) => return e };
    if size > 24 { match uslice(how + 24, (size - 24).min(4096) as usize) { Ok(b) if b.iter().all(|x| *x == 0) => {} Ok(_) => return E2BIG, Err(e) => return e } }
    if h[0] >> 32 != 0 || h[1] & !0o7777 != 0 || h[2] & !0x3f != 0 { return EINVAL; }
    // creating needs a mode, and nothing else has one
    if h[1] != 0 && h[0] & 0o100 == 0 && h[0] & 0o20200000 != 0o20200000 { return EINVAL; }
    // RESOLVE_BENEATH and RESOLVE_IN_ROOT exclude each other
    if h[2] & 0x18 == 0x18 { return EINVAL; }
    super::fs::open_how(tf, dirfd, path, h[0] as u32, h[1] as u32, h[2] as u32)
}

/// fchmodat2 with AT_SYMLINK_NOFOLLOW: a symbolic link has no mode of its own.
fn fchmod_link(dirfd: i64, path: u64, mode: u32) -> i64 {
    match upath_at(dirfd, path, false).and_then(|a| a.node()) {
        Ok(n) if matches!(n.inner.lock().kind, vfs::Kind::Symlink(_)) => EOPNOTSUPP,
        Ok(_) => super::fs::sys_fchmodat(dirfd, path, mode),
        Err(e) => e,
    }
}

/// Do two tasks share this? 0 yes, 1 or 2 the order of their addresses.
fn kcmp(p1: u32, p2: u32, what: u32, x: u64, y: u64) -> i64 {
    for p in [p1, p2] { if let Err(e) = super::pidfd::may_look(p) { return e; } }
    let g = proc::PROCS.lock();
    let (Some(a), Some(b)) = (g.get(&p1), g.get(&p2)) else { return ESRCH };
    let file = |p: &proc::Process, fd: u64| p.files.lock().at(fd as usize).cloned().map(|f| Arc::as_ptr(&f) as *const u8 as usize).ok_or(EBADF);
    let (l, r) = match what {
        0 => match (file(a, x), file(b, y)) { (Ok(l), Ok(r)) => (l, r), _ => return EBADF },
        1 => (a.space.as_ref().map_or(0, |s| Arc::as_ptr(s) as usize), b.space.as_ref().map_or(0, |s| Arc::as_ptr(s) as usize)),
        2 => (Arc::as_ptr(&a.files) as usize, Arc::as_ptr(&b.files) as usize),
        3 => (a.fs_group as usize, b.fs_group as usize),
        4 => (a.tgid as usize, b.tgid as usize),
        // (requests to disks and semaphores to undo: neither has a list of its own)
        5 | 6 => (0, 0),
        _ => return EINVAL,
    };
    match l.cmp(&r) { core::cmp::Ordering::Equal => 0, core::cmp::Ordering::Less => 1, core::cmp::Ordering::Greater => 2 }
}

/// process_vm_readv, process_vm_writev.
fn process_vm(pid: u32, local: u64, nl: u64, remote: u64, nr: u64, flags: u64, write: bool) -> i64 {
    if flags != 0 { return EINVAL; }
    let (l, r) = match (super::fs::iovecs(local, nl), super::fs::iovecs(remote, nr)) { (Ok(l), Ok(r)) => (l, r), (Err(e), _) | (_, Err(e)) => return e };
    if let Err(e) = super::pidfd::may_look(pid) { return e; }
    let Some(space) = proc::PROCS.lock().get(&pid).and_then(|p| p.space.clone()) else { return ESRCH };
    let mut mine = l.into_iter().filter(|v| v.1 != 0);
    let (mut at, mut left) = (0, 0);
    let mut done = 0i64;
    let mut buf = vec![0u8; 64 << 10];
    let mut last = 0i64;
    for (mut from, mut n) in r {
        while n > 0 {
            if !super::fs::turn(true, done, &mut last) { return done; }
            if left == 0 { match mine.next() { Some(v) => (at, left) = v, None => return done } }
            let k = n.min(left).min(buf.len() as u64) as usize;
            let good = if write { match uslice(at, k) { Ok(b) => space.write(from, b), Err(_) => false } }
                else { space.read(from, &mut buf[..k]) && put_bytes(at, &buf[..k]).is_ok() };
            if !good { return if done > 0 { done } else { EFAULT }; }
            from += k as u64; n -= k as u64; at += k as u64; left -= k as u64; done += k as i64;
        }
    }
    done
}

// ------------------------------------------------------------ scheduling

/// Tasks that PRIO_PROCESS, PRIO_PGRP or PRIO_USER with `who` mean.
fn meant(p: &proc::Process, which: u32, who: u32, me: &(u32, u32, u32)) -> bool {
    if p.pid == 0 || p.kthread || matches!(p.state, State::Zombie(_)) { return false; }
    match which { 0 => p.pid == if who == 0 { me.0 } else { who }, 1 => p.pgid == if who == 0 { me.1 } else { who }, _ => p.ruid == if who == 0 { me.2 } else { who } }
}

fn getpriority(which: u32, who: u32) -> i64 {
    if which > 2 { return EINVAL; }
    let me = proc::with_current(|p| (p.pid, p.pgid, p.ruid));
    proc::PROCS.lock().values().filter(|p| meant(p, which, who, &me)).map(|p| 20 - p.nice as i64).max().unwrap_or(ESRCH)
}

fn setpriority(which: u32, who: u32, nice: i32) -> i64 {
    if which > 2 { return EINVAL; }
    let nice = nice.clamp(-20, 19) as i8;
    let (me, uid, may) = proc::with_current(|p| ((p.pid, p.pgid, p.ruid), p.uid, p.capable(cred::CAP_SYS_NICE)));
    let mut r = ESRCH;
    for p in proc::PROCS.lock().values_mut().filter(|p| meant(p, which, who, &me)) {
        if !may && uid != p.ruid && uid != p.uid { r = EPERM; continue; }
        if !may && nice < p.nice && (20 - nice as i64) as u64 > p.limits[13].0 { r = EACCES; continue; }
        p.nice = nice;
        if r == ESRCH { r = 0; }
    }
    r
}

/// May the caller change how `p` is scheduled?
fn may_schedule(pid: u32) -> Result<u32, i64> {
    let pid = if pid == 0 { proc::current_pid() } else { pid };
    let (uid, may) = proc::with_current(|p| (p.uid, p.capable(cred::CAP_SYS_NICE)));
    let other = of(pid, |p| uid != p.ruid && uid != p.uid)?;
    if other && !may { Err(EPERM) } else { Ok(pid) }
}

fn set_policy(pid: u32, policy: i32, prio: i32) -> i64 {
    let plain = policy & 0x4000_0000 != 0; // SCHED_RESET_ON_FORK
    let policy = policy & !0x4000_0000;
    let rt = matches!(policy, 1 | 2);
    if !matches!(policy, 0 | 1 | 2 | 3 | 5) || rt != (1..=99).contains(&prio) || !rt && prio != 0 { return EINVAL; }
    let pid = match may_schedule(pid) { Ok(p) => p, Err(e) => return e };
    let may = proc::with_current(|p| p.capable(cred::CAP_SYS_NICE));
    match proc::PROCS.lock().get_mut(&pid) {
        Some(p) => {
            // (without the right to it: what the limit allows, or less than it has)
            if !may && (rt && prio > p.rtprio as i32 && prio as u64 > p.limits[14].0 || rt && policy as u8 != p.policy && p.limits[14].0 == 0 || p.plain_heirs && !plain) { return EPERM; }
            (p.policy, p.rtprio, p.plain_heirs, p.deadline_job) = (policy as u8, prio as u8, plain, None);
            if pid == proc::current_pid() { crate::arch::smp::this().hurry = rt; }
            0
        }
        None => ESRCH,
    }
}

fn sched_setattr(pid: u32, at: u64) -> i64 {
    // struct sched_attr: size, policy, flags (8), nice, priority, runtime,
    // deadline, period (8 each), utilization (version 1)
    const NEWEST: u32 = 56;
    let size = match get::<u32>(at) { Ok(0) => 48, Ok(n) => n, Err(e) => return e };
    if !(48..=4096).contains(&size) { let _ = put(at, NEWEST); return E2BIG; }
    let mut b = [0u8; NEWEST as usize];
    match uslice(at, size as usize) {
        Ok(s) => { if s.iter().skip(b.len()).any(|&x| x != 0) { let _ = put(at, NEWEST); return E2BIG; } let k = s.len().min(b.len()); b[..k].copy_from_slice(&s[..k]); }
        Err(e) => return e,
    }
    let w = |i: usize| u32::from_le_bytes(b[i..i + 4].try_into().unwrap());
    let l = |i: usize| u64::from_le_bytes(b[i..i + 8].try_into().unwrap());
    let (policy, flags, nice, prio) = (w(4), l(8), w(16) as i32, w(20) as i32);
    if flags & !0x7f != 0 { return EINVAL; }
    let heirs = if flags & 1 != 0 { 0x4000_0000 } else { 0 };
    // KEEP_POLICY, KEEP_PARAMS
    let (was, had) = match of(pid, |p| (p.policy as u32, p.rtprio as i32)) { Ok(x) => x, Err(e) => return e };
    let policy = if flags & 8 != 0 { was } else { policy };
    let prio = if flags & 0x10 != 0 && matches!(policy, 1 | 2) { had } else { prio };
    if policy == 6 {
        if flags & 0x10 != 0 { return 0; }
        return deadline(pid, l(24), l(32), l(40), heirs != 0);
    }
    let r = set_policy(pid, policy as i32 | heirs, prio);
    if r == 0 && matches!(policy, 0 | 3) && flags & 0x10 == 0 { return setpriority(0, pid, nice); }
    r
}

/// SCHED_DEADLINE: `run` ns of work within `dead` ns, once in every `period`.
/// It goes before every other task; what it asks for has to be there (95 % of
/// the processors for all of them), and sched_yield ends its turn.
fn deadline(pid: u32, run: u64, dead: u64, period: u64, plain: bool) -> i64 {
    let period = if period == 0 { dead } else { period };
    if dead == 0 || run < 1024 || (run | dead | period) >> 63 != 0 || period < dead || dead < run || !(100_000..=(1 << 22) * 1000).contains(&period) { return EINVAL; }
    let pid = match may_schedule(pid) { Ok(p) => p, Err(e) => return e };
    if !proc::with_current(|p| p.capable(cred::CAP_SYS_NICE)) { return EPERM; }
    let mut g = proc::PROCS.lock();
    let share = |r: u64, p: u64| (r as u128 * 1_000_000 / p as u128) as u64;
    let others: u64 = g.values().filter(|p| p.pid != pid).filter_map(|p| p.deadline_job).map(|j| share(j[0], j[2])).sum();
    if others + share(run, period) > 950_000 * crate::arch::smp::count() as u64 { return EBUSY; }
    let Some(p) = g.get_mut(&pid) else { return ESRCH };
    (p.policy, p.rtprio, p.plain_heirs, p.deadline_job) = (6, 100, plain, Some([run, dead, period, crate::arch::pit::uptime_ns()]));
    if pid == proc::current_pid() { crate::arch::smp::this().hurry = true; }
    0
}

fn sched_getattr(pid: u32, at: u64, size: u32) -> i64 {
    if !(48..=4096).contains(&size) { return EINVAL; }
    let (policy, plain, nice, prio, job) = match of(pid, |p| (p.policy as u32, p.plain_heirs as u32, p.nice as i32, if p.policy == 6 { 0 } else { p.rtprio as u32 }, p.deadline_job)) { Ok(x) => x, Err(e) => return e };
    let [run, dead, period, _] = job.unwrap_or_default();
    let size = size.min(56);
    let v = [size as u64 | (policy as u64) << 32, plain as u64, nice as u32 as u64 | (prio as u64) << 32, run, dead, period, 1024 << 32];
    let mut b = [0u8; 56];
    for (o, w) in b.chunks_exact_mut(8).zip(v) { o.copy_from_slice(&w.to_le_bytes()); }
    ok(put_bytes(at, &b[..size as usize]))
}

/// ioprio_get, ioprio_set (`to`): class and level for requests to disks, of a
/// thread, a process group or a user. (Every request is served in turn: they
/// are only kept.)
fn ioprio(which: u32, who: u32, to: Option<u32>) -> i64 {
    if let Some(v) = to {
        let (class, level) = (v as u16 >> 13, v & 7);
        match class {
            0 if v & 0x1fff != 0 => return EINVAL,
            0 | 3 => {}
            1 | 2 if v >> 3 & 0x3ff == 0 || level <= 7 => {}
            _ => return EINVAL,
        }
        if class == 1 && !capable(CAP_SYS_ADMIN) && !capable(cred::CAP_SYS_NICE) { return EPERM; }
    }
    let (me, pgid, uid) = proc::with_current(|p| (p.pid, p.pgid, p.ruid));
    let who = if who != 0 { who } else { match which { 1 => me, 2 => pgid, _ => uid } };
    let may = proc::with_current(|p| p.capable(cred::CAP_SYS_NICE));
    let mine = proc::with_current(|p| p.uid);
    let mut g = proc::PROCS.lock();
    let (mut found, mut best) = (false, 0u16);
    for p in g.values_mut().filter(|p| !matches!(p.state, State::Zombie(_)) && match which { 1 => p.pid == who, 2 => p.pgid == who, 3 => p.ruid == who, _ => false }) {
        found = true;
        match to {
            Some(v) => { if !may && p.ruid != mine && p.ruid != uid { return EPERM; } p.ioprio = v as u16; }
            // (none of its own counts as best effort, level 4)
            None => { let n = |v: u16| if v >> 13 == 0 { 2 << 13 | 4 } else { v }; best = if best == 0 { p.ioprio } else if n(p.ioprio) < n(best) { p.ioprio } else { best }; }
        }
    }
    if !(1..=3).contains(&which) { return EINVAL; }
    if !found { return ESRCH; }
    if to.is_some() { 0 } else { best as i64 }
}

/// iopl, ioperm: ports of the PC for a program with the right to them. The
/// processor still refuses the instruction, and the kernel carries it out
/// (arch::ports).
fn iopl(level: u32) -> i64 {
    if !cfg!(target_arch = "x86_64") { return ENOSYS; }
    if level > 3 { return EINVAL; }
    if level as u8 > proc::with_current(|p| p.iopl) && !capable(cred::CAP_SYS_RAWIO) { return EPERM; }
    proc::with_current(|p| p.iopl = level as u8);
    0
}
fn ioperm(from: u64, n: u64, on: bool) -> i64 {
    if !cfg!(target_arch = "x86_64") { return ENOSYS; }
    if n == 0 || from.checked_add(n).is_none_or(|e| e > 65536) { return EINVAL; }
    if on && !capable(cred::CAP_SYS_RAWIO) { return EPERM; }
    proc::with_current(|p| {
        if !on && p.ports.is_none() { return; }
        let map = Arc::make_mut(p.ports.get_or_insert_with(|| Arc::new(vec![0xff; 8192])));
        for i in from as usize..(from + n) as usize { if on { map[i / 8] &= !(1 << (i % 8)); } else { map[i / 8] |= 1 << (i % 8); } }
    });
    0
}

/// The CPUs there are, one bit each.
fn online() -> u64 { let n = crate::arch::smp::count(); if n >= 64 { !0 } else { (1 << n) - 1 } }

fn setaffinity(pid: u32, len: u64, at: u64) -> i64 {
    let mut b = [0u8; 8];
    let n = len.min(8) as usize;
    match uslice(at, n) { Ok(s) => b[..n].copy_from_slice(s), Err(e) => return e }
    let want = u64::from_le_bytes(b) & online();
    if want == 0 { return EINVAL; }
    let pid = match may_schedule(pid) { Ok(p) => p, Err(e) => return e };
    // (all of them: no restriction, the scheduler's quick way)
    match proc::PROCS.lock().get_mut(&pid) { Some(p) => { p.cpus = if want == online() { !0 } else { want }; 0 } None => ESRCH }
}

fn getaffinity(pid: u32, len: u64, at: u64) -> i64 {
    if len < 8 || len & 7 != 0 { return EINVAL; }
    match of(pid, |p| crate::cgroup::cpus(p) & online()) { Ok(m) => match put(at, m) { Ok(()) => 8, Err(e) => e }, Err(e) => e }
}

/// Every thread that runs has passed a memory barrier when this returns: an
/// interrupt is one.
fn membarrier(cmd: i32, flags: u32) -> i64 {
    if flags != 0 { return EINVAL; }
    let Some(sp) = proc::current_space() else { return EINVAL };
    match cmd {
        0 => 1 | 2 | 4 | 8 | 16 | 32 | 64 | 512, // QUERY: the ones below
        512 => sp.barriers.load(Ordering::Relaxed) as i64, // GET_REGISTRATIONS
        4 | 16 | 64 => { sp.barriers.fetch_or(cmd as u32, Ordering::Relaxed); 0 }
        // (within the program: it has to say before that it will)
        8 | 32 if sp.barriers.load(Ordering::Relaxed) & (cmd as u32) << 1 == 0 => EPERM,
        1 | 2 | 8 | 32 => { core::sync::atomic::fence(Ordering::SeqCst); crate::arch::smp::flush_tlb_kernel(); core::sync::atomic::fence(Ordering::SeqCst); 0 }
        _ => EINVAL,
    }
}

// ------------------------------------------------------------ time

/// What ntpd and chrony told the clock and may ask back: frequency, maximal
/// and estimated error, status, time constant, TAI offset.
static NTP: [AtomicI64; 6] = [const { AtomicI64::new(0) }; 6];
/// µs a tick of 1/100 s lasts: 1 more is 100 ppm more.
static TICK: AtomicI64 = AtomicI64::new(10_000);

fn adjtimex(at: u64) -> i64 {
    let mut b: [u8; 208] = match get(at) { Ok(b) => b, Err(e) => return e };
    let modes = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    let long = |b: &[u8; 208], o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    if modes & 0x8000 != 0 {
        // ADJ_ADJTIME: a single shift, with ADJ_OFFSET; ADJ_OFFSET_READONLY only asks
        if modes & 1 == 0 { return EINVAL; }
        if modes & 0x2000 == 0 && !cred::capable(cred::CAP_SYS_TIME) { return EPERM; }
    } else {
        if modes != 0 && !cred::capable(cred::CAP_SYS_TIME) { return EPERM; }
        if modes & 0x4000 != 0 && !(9_000..=11_000).contains(&long(&b, 88)) { return EINVAL; } // ADJ_TICK
        if modes & 0x100 != 0 && !(0..if modes & 0x2000 != 0 { 1_000_000_000 } else { 1_000_000 }).contains(&long(&b, 80)) { return EINVAL; } // ADJ_SETOFFSET
        if modes & 2 != 0 && long(&b, 16).unsigned_abs() > i64::MAX as u64 / (1000 * 65536 / 1000) { return EINVAL; }
    }
    let nano = modes & 0x2000 != 0 || NTP[3].load(Ordering::Relaxed) & 0x2000 != 0;
    let mut step = 0i64; // µs
    if modes & 0x8000 != 0 { step = long(&b, 8); } // adjtime(3)
    else if modes & 1 != 0 { step = long(&b, 8) / if nano { 1000 } else { 1 }; }
    if modes & 0x100 != 0 && modes & 0x8000 == 0 { step = long(&b, 72) * 1_000_000 + long(&b, 80) / if nano { 1000 } else { 1 }; }
    if step != 0 && modes != 0xa001 { crate::time::shift_us(step); }
    // after a jump nobody knows how good the time is, until somebody says so (16 s is the most
    // there is). By this chrony sees that the jump exists; its other way is not in its own filter
    if modes & 0x100 != 0 && modes & 0x8000 == 0 { NTP[1].store(16_000_000, Ordering::Relaxed); NTP[2].store(16_000_000, Ordering::Relaxed); NTP[3].fetch_or(0x40, Ordering::Relaxed); }
    if modes & 0x8000 == 0 {
        // ppm with 16 bits of fraction, at most 500
        if modes & 2 != 0 { let f = long(&b, 16).clamp(-32_768_000, 32_768_000); NTP[0].store(f, Ordering::Relaxed); }
        if modes & 0x4000 != 0 { TICK.store(long(&b, 88), Ordering::Relaxed); }
        if modes & 0x4002 != 0 { crate::time::set_freq(NTP[0].load(Ordering::Relaxed) + ((TICK.load(Ordering::Relaxed) - 10_000) * 100 << 16)); }
        for (bit, i, o) in [(4, 1, 24), (8, 2, 32), (32, 4, 48)] { if modes & bit != 0 { NTP[i].store(long(&b, o), Ordering::Relaxed); } }
        if modes & 16 != 0 { NTP[3].store(i32::from_le_bytes([b[40], b[41], b[42], b[43]]) as i64 & 0x20ff | NTP[3].load(Ordering::Relaxed) & 0x2000, Ordering::Relaxed); }
        if modes & 0x2000 != 0 { NTP[3].fetch_or(0x2000, Ordering::Relaxed); }
        if modes & 0x1000 != 0 { NTP[3].fetch_and(!0x2000, Ordering::Relaxed); }
        if modes & 0x80 != 0 { NTP[5].store(long(&b, 48), Ordering::Relaxed); }
    }
    let nano = NTP[3].load(Ordering::Relaxed) & 0x2000 != 0;
    let us = crate::time::now_us();
    let n = |i: usize| NTP[i].load(Ordering::Relaxed);
    for (o, v) in [(8, 0), (16, n(0)), (24, n(1)), (32, n(2)), (40, n(3)), (48, n(4)), (56, 1), (64, 32_768_000), (72, (us / 1_000_000) as i64),
        (80, (us % 1_000_000) as i64 * if nano { 1000 } else { 1 }), (88, TICK.load(Ordering::Relaxed))] { b[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
    b[160..164].copy_from_slice(&(n(5) as i32).to_le_bytes());
    match put(at, b) { Ok(()) => if n(3) & 0x40 != 0 { 5 } else { 0 }, Err(e) => e } // TIME_ERROR while unsynchronised
}
