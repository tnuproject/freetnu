//! Process, thread, signal, time, identity and system information calls.
use super::*;
use crate::fs::vfs::Kind;
use crate::mm::paging::{AddressSpace, USER_TOP};
use crate::fs::mount;
use crate::proc::cred::{self, CAP_SETGID, CAP_SETUID, CAP_SYSLOG, CAP_SYS_BOOT, CAP_SYS_TIME};
use crate::proc::{elf, signal, Block, MAX_FDS};
use alloc::sync::Arc;
use alloc::vec;

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, _f: u64) -> i64 {
    match n {
        13 => sys_sigaction(a as u32, b, c),
        14 => sys_sigprocmask(a as u32, b, c),
        15 => signal::sigreturn(tf),
        24 => 0,
        34 => { proc::block_current(tf, Block::Forever); 0 }
        35 => sys_nanosleep(tf, a, b, false, 1),
        36 => sys_getitimer(a as u32, b),
        37 => sys_alarm(a),
        38 => sys_setitimer(a as u32, b, c),
        39 => proc::with_current(|p| p.tgid) as i64,
        56 => sys_clone(tf, a, b, c, d, e),
        57 => proc::fork(tf),
        58 => sys_clone(tf, 0x4000 | 0x100 | 17, 0, 0, 0, 0),
        59 => sys_execve(tf, AT_FDCWD, a, b, c, 0),
        60 => { proc::exit_thread((a & 0xff) as i32); 0 }
        61 => sys_wait4(tf, a as i32 as i64, b, c, d),
        62 => sys_kill(a as i32 as i64, b as u32),
        63 => sys_uname(a),
        96 => sys_gettimeofday(a),
        97 => sys_prlimit(0, a as u32, 0, b),
        98 => sys_getrusage(b),
        99 => sys_sysinfo_linux(a),
        100 => sys_times(a),
        102 => cred::view_id(proc::with_current(|p| p.ruid), false) as i64,
        104 => cred::view_id(proc::with_current(|p| p.rgid), true) as i64,
        105 => sys_setuid(a as u32),
        106 => sys_setgid(a as u32),
        107 => cred::view_id(proc::with_current(|p| p.uid), false) as i64,
        108 => cred::view_id(proc::with_current(|p| p.gid), true) as i64,
        109 => sys_setpgid(a as u32, b as u32),
        110 => proc::with_current(|p| p.ppid) as i64,
        111 => proc::with_current(|p| p.pgid) as i64,
        112 => sys_setsid(),
        113 => sys_setreuid(a as u32, b as u32),
        114 => sys_setregid(a as u32, b as u32),
        115 => sys_getgroups(a as i32, b),
        116 => sys_setgroups(a, b),
        117 => sys_setresuid(a as u32, b as u32, c as u32),
        118 => proc::with_current(|p| (p.ruid, p.uid, p.suid)).pipe(|(r, e, s)| put3(a, b, c, cred::view_id(r, false), cred::view_id(e, false), cred::view_id(s, false))),
        119 => sys_setresgid(a as u32, b as u32, c as u32),
        120 => proc::with_current(|p| (p.rgid, p.gid, p.cred.sgid)).pipe(|(r, e, s)| put3(a, b, c, cred::view_id(r, true), cred::view_id(e, true), cred::view_id(s, true))),
        121 => sys_getpgid(a as u32),
        122 => cred::view_id(proc::with_current(|p| p.uid), false) as i64,
        123 => cred::view_id(proc::with_current(|p| p.gid), true) as i64,
        124 => sys_getsid(a as u32),
        125 => sys_capget(a, b),
        126 => sys_capset(a, b),
        127 => match put(a, proc::with_current(|p| p.sig.pending)) { Ok(()) => 0, Err(e) => e },
        128 => sys_sigtimedwait(tf, a, b, c),
        130 => sys_sigsuspend(tf, a),
        131 => sys_sigaltstack(a, b),
        140 => 20,
        141 | 144 | 203 => 0,
        142 | 143 => match put(b, 0i32) { Ok(()) => 0, Err(e) => e },
        145 | 146 | 147 => 0,
        148 => match put(b, [0i64, 10_000_000]) { Ok(()) => 0, Err(e) => e },
        157 => sys_prctl(a, b, c, d, e),
        158 => sys_arch_prctl(a, b),
        160 => sys_prlimit(0, a as u32, b, 0),
        169 => sys_reboot(a, b, c),
        170 => sys_setname(&HOSTNAME, a, b),
        171 => sys_setname(&DOMAINNAME, a, b),
        186 => proc::current_pid() as i64,
        200 => sys_tgkill(0, a as u32, b as u32),
        201 => { let t = crate::time::now() as i64; if a != 0 { let _ = put(a, t); } t }
        202 => sys_futex(tf, a, b as u32, c as u32, d, e, _f as u32),
        204 => { // sched_getaffinity: every online CPU
            let mut m = vec![0u8; (b as usize).min(128)];
            for i in 0..crate::arch::smp::count().min(m.len() * 8) { m[i / 8] |= 1 << (i % 8); }
            match put_bytes(c, &m) { Ok(()) => m.len() as i64, Err(e) => e }
        }
        218 => { proc::with_current(|p| p.clear_tid = a); proc::current_pid() as i64 }
        228 => sys_clock_gettime(a, b),
        164 => sys_settime(a, 1000),         // settimeofday (timeval)
        227 => if a == 0 { sys_settime(b, 1) } else { EINVAL }, // clock_settime(CLOCK_REALTIME)
        229 => { if b != 0 { let _ = put(b, [0i64, 1000]); } 0 }
        230 => sys_nanosleep(tf, c, d, b & 1 != 0, a),
        231 => { proc::exit_current((a & 0xff) as i32); 0 }
        234 => sys_tgkill(a as u32, b as u32, c as u32),
        247 => sys_waitid(tf, a as u32, b as u32, c, d as u32),
        273 | 274 => 0,
        155 => super::mount::sys_pivot_root(a, b),
        154 => super::compat::modify_ldt(a, b, c),
        272 => sys_unshare(a),
        // setns: namespaces cannot be opened, so no descriptor is one
        308 => match get_fd(a) { Ok(_) => EINVAL, Err(e) => e },
        302 => sys_prlimit(a as u32, b as u32, c, d),
        309 => { if a != 0 { let _ = put(a, 0u32); } if b != 0 { let _ = put(b, 0u32); } 0 }
        318 => match uslice_mut(a, (b as usize).min(1 << 20)) { Ok(s) => { crate::fs::file::random_bytes(s); s.len() as i64 } Err(e) => e },
        322 => sys_execve(tf, a as i64, b, c, d, e),
        324 => 0,
        // FreeTNU private calls
        500 => sys_proclist(a, b),
        501 => match uslice_mut(a, b as usize) { Ok(s) => crate::log::dmesg(s) as i64, Err(e) => e },
        103 => sys_syslog(a as i32, b, c as i64),
        502 => sys_keymap(a, b),
        503 => match uslice_mut(a, b as usize) { Ok(s) => { let l = crate::drivers::keyboard::layout(); let l = l.as_bytes(); let k = l.len().min(s.len()); s[..k].copy_from_slice(&l[..k]); k as i64 } Err(e) => e },
        504 => match uslice(a, b as usize) { Ok(s) => { if let Ok(t) = core::str::from_utf8(s) { crate::klog!("{}", t.trim_end()); } 0 } Err(e) => e },
        505 => sys_sysinfo_tnu(a),
        506 => sys_persist_install(a, b),
        507 => text_out(a, b, crate::drivers::block::describe_all()),
        508 => text_out(a, b, crate::fs::persist::status()),
        509 => {
            if !is_root() { return EPERM; }
            let s = if a == 0 { String::new() } else { match ustr(a) { Ok(s) => s, Err(e) => return e } };
            super::TRACING.store(!s.is_empty(), core::sync::atomic::Ordering::Relaxed);
            *super::TRACE_COMM.lock() = s;
            0
        }
        _ => ENOSYS,
    }
}

trait Pipe: Sized { fn pipe<R>(self, f: impl FnOnce(Self) -> R) -> R { f(self) } }
impl<T> Pipe for T {}

fn put3(a: u64, b: u64, c: u64, x: u32, y: u32, z: u32) -> i64 {
    for (p, v) in [(a, x), (b, y), (c, z)] { if p != 0 { if let Err(e) = put(p, v) { return e; } } }
    0
}

// ------------------------------------------------------------ signals

fn sys_sigaction(sig: u32, act: u64, old: u64) -> i64 {
    if sig == 0 || sig > 64 { return EINVAL; }
    if act != 0 && (sig == signal::SIGKILL || sig == signal::SIGSTOP) { return EINVAL; }
    let new: Option<[u64; 4]> = if act != 0 { match get(act) { Ok(v) => Some(v), Err(e) => return e } } else { None };
    let prev = proc::with_current(|p| {
        let prev = p.sig.actions[sig as usize];
        if let Some(v) = new {
            p.sig.actions[sig as usize] = signal::SigAction { handler: v[0], flags: v[1], restorer: v[2], mask: v[3] };
        }
        prev
    });
    if new.is_some_and(|v| signal::action_ignores(sig, v[0])) {
        let (tgid, bit) = (proc::with_current(|p| p.tgid), 1u64 << (sig - 1));
        signal::clear_group_pending(tgid, bit);
        crate::fs::anonfd::signal_dropped(tgid, bit);
    }
    if old != 0 { if let Err(e) = put(old, [prev.handler, prev.flags, prev.restorer, prev.mask]) { return e; } }
    0
}

const UNBLOCKABLE: u64 = (1 << 8) | (1 << 18);

fn sys_sigprocmask(how: u32, set: u64, old: u64) -> i64 {
    let new: Option<u64> = if set != 0 { match get(set) { Ok(v) => Some(v), Err(e) => return e } } else { None };
    let prev = proc::with_current(|p| {
        let prev = p.sig.mask;
        if let Some(s) = new {
            p.sig.mask = match how { 0 => prev | s, 1 => prev & !s, 2 => s, _ => return Err(EINVAL) } & !UNBLOCKABLE;
        }
        Ok(prev)
    });
    let prev = match prev { Ok(v) => v, Err(e) => return e };
    if old != 0 { if let Err(e) = put(old, prev) { return e; } }
    0
}

fn sys_sigsuspend(tf: &mut TrapFrame, mask: u64) -> i64 {
    let m: u64 = match get(mask) { Ok(v) => v, Err(e) => return e };
    proc::with_current(|p| p.sig.wait_with(m & !UNBLOCKABLE));
    proc::block_current(tf, Block::Forever);
    0
}

/// ppoll, pselect6, epoll_pwait: wait with the signal mask at `mask` (0: the
/// present one). It stays while the task is blocked, also when the call is
/// restarted; `dispatch_inner` or the handler that ends the wait puts the old
/// one back.
pub fn wait_mask(mask: u64, size: u64) -> Result<(), i64> {
    if mask == 0 { return Ok(()); }
    if size != 8 { return Err(EINVAL); }
    let m: u64 = get(mask)?;
    proc::with_current(|p| p.sig.wait_with(m & !UNBLOCKABLE));
    Ok(())
}

fn sys_sigtimedwait(tf: &mut TrapFrame, set: u64, info: u64, ts: u64) -> i64 {
    let s: u64 = match get(set) { Ok(v) => v, Err(e) => return e };
    let take = |p: &mut proc::Process, m: u64| {
        if m == 0 { return 0; }
        let sig = m.trailing_zeros() + 1;
        p.sig.pending &= !(1u64 << (sig - 1));
        sig
    };
    let (mut hit, pid, tgid) = proc::with_current(|p| { let m = p.sig.pending & s; (take(p, m), p.pid, p.tgid) });
    if hit == 0 && pid != tgid {
        // kill() leaves a signal every thread blocks with the first one: it
        // belongs to the process, whoever waits for it gets it (mariadbd)
        if let Some(l) = proc::PROCS.lock().get_mut(&tgid) { let m = l.sig.pending & s & l.sig.mask; hit = take(l, m); }
    }
    if hit != 0 {
        if info != 0 { let mut b = [0u8; 128]; b[0..4].copy_from_slice(&(hit as i32).to_le_bytes()); let _ = put_bytes(info, &b); }
        return hit as i64;
    }
    let ms = match timespec_ms(ts) { Ok(m) => m, Err(e) => return e };
    match wait_deadline(ms) {
        Err(()) => EAGAIN,
        Ok(dl) => {
            let next = crate::arch::pit::uptime_ms() + 10;
            proc::block_current(tf, Block::Until(if dl == 0 { next } else { dl.min(next) }));
            0
        }
    }
}

fn sys_sigaltstack(ss: u64, old: u64) -> i64 {
    let cur = proc::with_current(|p| (p.sig.alt_sp, p.sig.alt_flags, p.sig.alt_size));
    if old != 0 {
        let mut b = [0u8; 24];
        b[0..8].copy_from_slice(&cur.0.to_le_bytes());
        b[8..12].copy_from_slice(&cur.1.to_le_bytes());
        b[16..24].copy_from_slice(&cur.2.to_le_bytes());
        if let Err(e) = put_bytes(old, &b) { return e; }
    }
    if ss != 0 {
        let b: [u8; 24] = match get(ss) { Ok(v) => v, Err(e) => return e };
        let sp = u64::from_le_bytes(b[0..8].try_into().unwrap());
        let flags = u32::from_le_bytes(b[8..12].try_into().unwrap());
        let size = u64::from_le_bytes(b[16..24].try_into().unwrap());
        if flags & 2 == 0 && size < 2048 { return -12; } // ENOMEM: below MINSIGSTKSZ
        proc::with_current(|p| {
            if flags & 2 != 0 { p.sig.alt_sp = 0; p.sig.alt_size = 0; p.sig.alt_flags = 2; }
            else { p.sig.alt_sp = sp; p.sig.alt_size = size; p.sig.alt_flags = 0; }
        });
    }
    0
}

fn sys_kill(pid: i64, sig: u32) -> i64 {
    if sig > 64 { return EINVAL; }
    let (my_pgid, me) = proc::with_current(|p| (p.pgid, p.tgid));
    let mut procs = proc::PROCS.lock();
    let targets: Vec<u32> = match pid {
        p if p > 0 => procs.values().filter(|q| q.tgid as i64 == p && q.is_leader()).map(|q| q.pid).collect(),
        0 => procs.values().filter(|q| q.pgid == my_pgid && q.is_leader() && q.pid != 0).map(|q| q.pid).collect(),
        -1 => procs.values().filter(|q| q.pid > 1 && q.tgid != me && q.is_leader()).map(|q| q.pid).collect(),
        p => procs.values().filter(|q| q.pgid as i64 == -p && q.is_leader() && q.pid != 0).map(|q| q.pid).collect(),
    };
    if targets.is_empty() { return ESRCH; }
    let mut sent = 0;
    for t in targets {
        if !may_signal(&procs, t, sig) { continue; }
        if t == 1 && sig != 0 && sig != 1 && sig != 15 && sig != 10 && sig != 12 { continue; } // init only takes signals it handles
        if sig != 0 {
            // a thread that has not blocked it, the first one if possible
            let open = |q: &proc::Process| q.sig.mask & (1u64 << (sig - 1)) == 0 && !matches!(q.state, State::Zombie(_));
            let to = if procs.get(&t).is_some_and(|q| open(q)) { t } else { procs.values().find(|q| q.tgid == t && open(q)).map(|q| q.pid).unwrap_or(t) };
            signal::send_locked(&mut procs, to, sig);
        }
        sent += 1;
    }
    if sent == 0 { EPERM } else { 0 }
}

fn may_signal(procs: &alloc::collections::BTreeMap<u32, proc::Process>, t: u32, sig: u32) -> bool {
    match (procs.get(&proc::current_pid()), procs.get(&t)) { (Some(me), Some(t)) => cred::may_signal(me, t, sig), _ => false }
}

fn sys_tgkill(tgid: u32, tid: u32, sig: u32) -> i64 {
    if sig > 64 { return EINVAL; }
    let mut procs = proc::PROCS.lock();
    match procs.get(&tid) {
        Some(p) if tgid == 0 || p.tgid == tgid => {
            if !may_signal(&procs, tid, sig) { return EPERM; }
            if sig != 0 { signal::send_locked(&mut procs, tid, sig); }
            0
        }
        _ => ESRCH,
    }
}

// ------------------------------------------------------------ time

fn sys_nanosleep(tf: &mut TrapFrame, req: u64, _rem: u64, abs: bool, clk: u64) -> i64 {
    let dl_set = proc::with_current(|p| p.deadline != 0);
    let ms = if dl_set { 0 } else {
        let ms = match timespec_ms(req) { Ok(m) => m, Err(e) => return e };
        if abs {
            let now_ms = if clk == 0 { (crate::time::now_us() / 1000) as i64 } else { crate::arch::pit::uptime_ms() as i64 };
            (ms - now_ms).max(0)
        } else { ms }
    };
    if !dl_set && ms == 0 { return 0; }
    match wait_deadline(ms) {
        Err(()) => 0,
        Ok(dl) => { proc::block_current(tf, Block::Until(dl)); 0 }
    }
}

fn sys_alarm(secs: u64) -> i64 {
    let now = crate::arch::pit::uptime_ms();
    proc::with_current(|p| {
        let left = if p.alarm_ms > now { (p.alarm_ms - now + 999) / 1000 } else { 0 };
        p.alarm_ms = if secs == 0 { 0 } else { now + secs * 1000 };
        left as i64
    })
}

fn sys_getitimer(which: u32, out: u64) -> i64 {
    if which != 0 { return match put(out, [0i64; 4]) { Ok(()) => 0, Err(e) => e }; }
    let now = crate::arch::pit::uptime_ms();
    let left = proc::with_current(|p| if p.alarm_ms > now { p.alarm_ms - now } else { 0 });
    match put(out, [0i64, 0, (left / 1000) as i64, ((left % 1000) * 1000) as i64]) { Ok(()) => 0, Err(e) => e }
}

fn sys_setitimer(which: u32, new: u64, old: u64) -> i64 {
    if old != 0 { let r = sys_getitimer(which, old); if r < 0 { return r; } }
    if which != 0 || new == 0 { return 0; }
    let v: [i64; 4] = match get(new) { Ok(v) => v, Err(e) => return e };
    let ms = (v[2] * 1000 + v[3] / 1000) as u64;
    let now = crate::arch::pit::uptime_ms();
    proc::with_current(|p| p.alarm_ms = if ms == 0 { 0 } else { now + ms });
    0
}

fn sys_gettimeofday(tv: u64) -> i64 {
    if tv == 0 { return 0; }
    let us = crate::time::now_us();
    match put(tv, [(us / 1_000_000) as i64, (us % 1_000_000) as i64]) { Ok(()) => 0, Err(e) => e }
}

/// settimeofday (timeval, second field in µs: unit 1000) and
/// clock_settime (timespec, second field in ns: unit 1).
fn sys_settime(ptr: u64, sub_per_us: u64) -> i64 {
    if ptr == 0 { return 0; }
    if !capable(CAP_SYS_TIME) { return EPERM; }
    let t: [i64; 2] = match get(ptr) { Ok(t) => t, Err(e) => return e };
    if t[0] < 0 || t[1] < 0 { return EINVAL; }
    let frac_us = if sub_per_us == 1000 { t[1] as u64 } else { t[1] as u64 / 1000 };
    crate::time::set_us(t[0] as u64 * 1_000_000 + frac_us);
    0
}

fn sys_clock_gettime(clk: u64, out: u64) -> i64 {
    let us = match clk {
        0 | 5 | 8 | 11 => crate::time::now_us(),
        1 | 4 | 6 | 7 | 9 => crate::arch::pit::uptime_us(),
        2 | 3 => proc::with_current(|p| p.cpu_ms) * 1000,
        _ => return EINVAL,
    };
    match put(out, [(us / 1_000_000) as i64, ((us % 1_000_000) * 1000) as i64]) { Ok(()) => 0, Err(e) => e }
}

fn sys_times(out: u64) -> i64 {
    let t = proc::with_current(|p| p.cpu_ms / 10) as i64;
    if out != 0 { if let Err(e) = put(out, [t, 0i64, 0, 0]) { return e; } }
    (crate::arch::pit::uptime_ms() / 10) as i64
}

fn sys_getrusage(out: u64) -> i64 {
    let ms = proc::with_current(|p| p.cpu_ms);
    let mut b = [0i64; 18];
    b[0] = (ms / 1000) as i64; b[1] = ((ms % 1000) * 1000) as i64;
    b[4] = proc::with_current(|p| p.mem_kb()) as i64;
    match put(out, b) { Ok(()) => 0, Err(e) => e }
}

// ------------------------------------------------------------ limits / info

/// Only RLIMIT_NOFILE can be changed; the others are what the kernel does anyway.
fn sys_prlimit(pid: u32, res: u32, new: u64, old: u64) -> i64 {
    let me = proc::with_current(|p| p.tgid);
    let nofile = proc::with_current(|p| p.nofile);
    if res == 7 && new != 0 && (pid == 0 || pid == me) {
        let v: [u64; 2] = match get(new) { Ok(v) => v, Err(e) => return e };
        if v[0] > v[1] { return EINVAL; }
        if v[1] > MAX_FDS as u64 || (v[1] > nofile.1 as u64 && !capable(cred::CAP_SYS_RESOURCE)) { return EPERM; }
        proc::with_current(|p| p.nofile = (v[0] as usize, v[1] as usize));
    }
    if old != 0 {
        const INF: u64 = u64::MAX;
        let v: [u64; 2] = match res {
            3 => [crate::proc::USER_STACK_SIZE, INF],
            4 => [0, INF],
            6 => [4096, 4096],
            7 => [nofile.0 as u64, nofile.1 as u64],
            8 => [64 << 10, 64 << 10],
            _ => [INF, INF],
        };
        if let Err(e) = put(old, v) { return e; }
    }
    0
}

fn sys_sysinfo_linux(out: u64) -> i64 {
    let (total, free) = crate::mm::pmm::stats();
    let mut b = [0u8; 112];
    let w = |b: &mut [u8], o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    w(&mut b, 0, crate::arch::pit::uptime_ms() / 1000);
    w(&mut b, 32, total * 4096);
    w(&mut b, 40, free * 4096);
    b[80..82].copy_from_slice(&(proc::count() as u16).to_le_bytes());
    b[104..108].copy_from_slice(&1u32.to_le_bytes());
    match put_bytes(out, &b) { Ok(()) => 0, Err(e) => e }
}

#[repr(C)]
#[derive(Clone, Copy)]
struct TnuSysInfo { uptime_ms: u64, total_kb: u64, free_kb: u64, procs: u64, heap_total: u64, heap_used: u64, boot_time: u64, fs_nodes: u64, fs_bytes: u64 }

fn sys_sysinfo_tnu(out: u64) -> i64 {
    let (total, free) = crate::mm::pmm::stats();
    let (ht, hu) = crate::mm::heap::stats();
    let (nodes, bytes) = vfs::count_nodes(&vfs::root());
    let si = TnuSysInfo {
        uptime_ms: crate::arch::pit::uptime_ms(), total_kb: total * 4, free_kb: free * 4,
        procs: proc::count() as u64, heap_total: ht as u64, heap_used: hu as u64, boot_time: crate::time::boot_time(),
        fs_nodes: nodes as u64, fs_bytes: bytes,
    };
    match put(out, si) { Ok(()) => 0, Err(e) => e }
}

fn sys_uname(out: u64) -> i64 {
    let mut u = [[0u8; 65]; 6];
    let host = HOSTNAME.lock().clone();
    let dom = DOMAINNAME.lock().clone();
    // inside a chroot (tuxjail) present a Linux-compatible identity
    let jailed = proc::with_current(|p| p.view.as_ref().is_some_and(|v| v.jail));
    let rel = alloc::format!("6.6.0-freetnu-{}", crate::RELEASE);
    let fields = if jailed { ["Linux", host.as_str(), rel.as_str(), crate::BUILD, "x86_64", if dom.is_empty() { "(none)" } else { dom.as_str() }] }
        // the release keeps a Linux-style version first: programs (libusb,
        // glibc, build systems) parse it to tell which kernel features exist
        else { ["FreeTNU", host.as_str(), rel.as_str(), crate::BUILD, "x86_64", if dom.is_empty() { "(none)" } else { dom.as_str() }] };
    for (i, f) in fields.iter().enumerate() {
        let b = f.as_bytes();
        u[i][..b.len().min(64)].copy_from_slice(&b[..b.len().min(64)]);
    }
    match put(out, u) { Ok(()) => 0, Err(e) => e }
}

/// syslog(2)/klogctl: read the ring buffer, and turn kernel messages on the
/// console off (6) / on (7) / set the console level (8, 1..=8).
fn sys_syslog(action: i32, buf: u64, len: i64) -> i64 {
    use core::sync::atomic::Ordering::Relaxed;
    match action {
        0 | 1 => 0,
        2 | 3 | 4 => match uslice_mut(buf, len.max(0) as usize) { Ok(s) => crate::log::dmesg(s) as i64, Err(e) => e },
        5 => 0,
        6 | 7 | 8 => {
            if !capable(CAP_SYSLOG) { return EPERM; }
            let on = match action { 6 => false, 7 => true, _ => len > 1 };
            crate::log::QUIET.store(!on, Relaxed);
            0
        }
        9 => 0,
        10 => 128 * 1024,
        _ => EINVAL,
    }
}

fn sys_setname(m: &Mutex<String>, p: u64, len: u64) -> i64 {
    if !is_root() { return EPERM; }
    if len > 64 { return EINVAL; }
    let s = match uslice(p, len as usize) { Ok(s) => s, Err(e) => return e };
    match core::str::from_utf8(s) { Ok(h) => { *m.lock() = String::from(h); 0 } Err(_) => EINVAL }
}

fn sys_reboot(m1: u64, m2: u64, cmd: u64) -> i64 {
    if !capable(CAP_SYS_BOOT) { return EPERM; }
    if m1 != 0xfee1dead || (m2 != 672274793 && m2 != 85072278 && m2 != 369367448 && m2 != 537993216) { return EINVAL; }
    if matches!(cmd, 0x01234567 | 0x4321FEDC | 0xCDEF0123) {
        if crate::fs::persist::ROOTDEV.lock().is_some() { crate::klog!("persist: saving the root filesystem"); }
        let _ = crate::fs::persist::sync(true);
        crate::drivers::block::flush_all();
        crate::drivers::console::sync();
    }
    match cmd {
        0x01234567 => { crate::klog!("reboot: Restarting system"); crate::drivers::acpi::reboot(); }
        0x4321FEDC => { crate::klog!("reboot: Power down"); crate::drivers::acpi::poweroff(); }
        0xCDEF0123 => { crate::klog!("reboot: System halted"); crate::arch::cpu::halt_forever(); }
        0 | 0x89ABCDEF => 0, // CAD off/on
        _ => EINVAL,
    }
}

fn sys_prctl(opt: u64, a: u64, b: u64, c: u64, d: u64) -> i64 {
    if let Some(r) = cred::prctl(opt, a, b, c, d) { return r; }
    // on the process, not the thread
    let leader = |f: &dyn Fn(&mut proc::Process)| { let mut g = proc::PROCS.lock(); let t = g.get(&proc::current_pid()).map_or(0, |p| p.tgid); if let Some(p) = g.get_mut(&t) { f(p); } 0 };
    match opt {
        15 => match ustr(a) { Ok(s) => { proc::with_current(|p| p.name = s.chars().take(15).collect()); 0 } Err(e) => e },
        16 => { let mut n = [0u8; 16]; let s = proc::with_current(|p| p.name.clone()); let k = s.len().min(15); n[..k].copy_from_slice(&s.as_bytes()[..k]); match put(a, n) { Ok(()) => 0, Err(e) => e } }
        // PDEATHSIG
        1 => { if a > 64 { return EINVAL; } leader(&|p| p.pdeath = a as u32) }
        2 => { let v = { let g = proc::PROCS.lock(); let t = g.get(&proc::current_pid()).map_or(0, |p| p.tgid); g.get(&t).map_or(0, |p| p.pdeath) }; match put(a, v as i32) { Ok(()) => 0, Err(e) => e } }
        3 => proc::with_current(|p| p.dumpable) as i64,
        4 => { if a > 1 { return EINVAL; } proc::with_current(|p| p.dumpable = a as u32); 0 }
        29 => 0, // SET_TIMERSLACK: timers have a fixed resolution
        30 => 50_000,
        36 => leader(&|p| p.subreaper = a != 0),
        37 => { let v = { let g = proc::PROCS.lock(); let t = g.get(&proc::current_pid()).map_or(0, |p| p.tgid); g.get(&t).map_or(false, |p| p.subreaper) }; match put(a, v as i32) { Ok(()) => 0, Err(e) => e } }
        _ => EINVAL,
    }
}

fn sys_arch_prctl(code: u64, addr: u64) -> i64 {
    use crate::arch::{cpu::rdmsr, gdt};
    match code {
        // SET_GS, SET_FS: the base, with a null selector; the other
        // register is not touched. Non-canonical bases would fault in WRMSR
        0x1001 | 0x1002 => {
            if addr >= USER_TOP { return EPERM; }
            if code == 0x1001 {
                proc::with_current(|p| p.c32.gs_base = addr);
                gdt::load_gs(0, addr);
            } else {
                proc::with_current(|p| p.fs_base = addr);
                gdt::load_fs(0, addr);
            }
            0
        }
        // GET_FS, GET_GS: the live base, which may be a descriptor's. In the
        // kernel the user's GS base is the swapped-out one
        0x1003 => match put(addr, unsafe { rdmsr(0xC000_0100) }) { Ok(()) => 0, Err(e) => e },
        0x1004 => match put(addr, unsafe { rdmsr(0xC000_0102) }) { Ok(()) => 0, Err(e) => e },
        _ => EINVAL,
    }
}

/// The header of capget and capset: how many 32-bit words of each set the
/// caller's structure has, and the task it is about.
fn cap_header(hdr: u64) -> Result<(usize, u32), i64> {
    let [version, pid]: [u32; 2] = get(hdr)?;
    let words = match version { 0x1998_0330 => 1, 0x2007_1026 | 0x2008_0522 => 2, _ => { put(hdr, 0x2008_0522u32)?; return Err(EINVAL) } };
    if pid as i32 >= 0 { Ok((words, pid)) } else { Err(EINVAL) }
}

fn sys_capget(hdr: u64, data: u64) -> i64 {
    let (words, pid) = match cap_header(hdr) { Ok(x) => x, Err(e) => return if data == 0 && e == EINVAL { 0 } else { e } };
    if data == 0 { return 0; }
    let pid = if pid == 0 { proc::current_pid() } else { pid };
    let Some(c) = proc::PROCS.lock().get(&pid).map(|p| p.cred) else { return ESRCH };
    for w in 0..words {
        let part = |v: u64| (v >> (32 * w)) as u32;
        if let Err(e) = put(data + 12 * w as u64, [part(c.eff), part(c.perm), part(c.inh)]) { return e; }
    }
    0
}

fn sys_capset(hdr: u64, data: u64) -> i64 {
    let (words, pid) = match cap_header(hdr) { Ok(x) => x, Err(e) => return e };
    if pid != 0 && pid != proc::current_pid() { return EPERM; }
    let mut v = [0u64; 3];
    for w in 0..words {
        let d: [u32; 3] = match get(data + 12 * w as u64) { Ok(d) => d, Err(e) => return e };
        for i in 0..3 { v[i] |= (d[i] as u64) << (32 * w); }
    }
    proc::with_current(|p| cred::capset(p, v[0], v[1], v[2]))
}

// ------------------------------------------------------------ identity

fn sys_unshare(flags: u64) -> i64 {
    // CLONE_THREAD, CLONE_SIGHAND, CLONE_VM: nothing to do for one thread;
    // CLONE_FS: threads have a working directory each
    const SAME: u64 = proc::CLONE_THREAD | proc::CLONE_SIGHAND | proc::CLONE_VM;
    if flags & !(SAME | proc::CLONE_FS | proc::CLONE_FILES | proc::CLONE_NEWNS | proc::CLONE_NEWUSER) != 0 { return EINVAL; }
    if flags & (SAME | proc::CLONE_NEWUSER) != 0 {
        let g = proc::PROCS.lock();
        let t = g.get(&proc::current_pid()).map_or(0, |p| p.tgid);
        if g.values().filter(|p| p.tgid == t && !matches!(p.state, State::Zombie(_))).count() > 1 { return EINVAL; }
    }
    if flags & (proc::CLONE_NEWNS | proc::CLONE_NEWUSER) != 0 {
        match proc::new_namespaces(flags) { Ok(s) => proc::with_current(|p| s.enter(p)), Err(e) => return e }
    }
    if flags & proc::CLONE_FILES != 0 {
        let own = proc::with_current(|p| p.files.clone()).lock().duplicate();
        let old = proc::with_current(|p| core::mem::replace(&mut p.files, own));
        drop(old); // not under the process table: it may close files
    }
    0
}

/// Ids given by the caller, as real ones; one that is not mapped in its
/// user namespace is invalid.
fn real_ids<const N: usize>(ids: [u32; N], gid: bool) -> Option<[u32; N]> {
    let mut out = ids;
    for v in out.iter_mut() { *v = cred::real_id(*v, gid)?; }
    Some(out)
}

fn sys_setresuid(r: u32, e: u32, s: u32) -> i64 {
    let Some([r, e, s]) = real_ids([r, e, s], false) else { return EINVAL };
    proc::with_current(|p| cred::set_uids(p, r, e, s))
}

fn sys_setresgid(r: u32, e: u32, s: u32) -> i64 {
    let Some([r, e, s]) = real_ids([r, e, s], true) else { return EINVAL };
    proc::with_current(|p| cred::set_gids(p, r, e, s))
}

fn sys_setuid(u: u32) -> i64 {
    if u == u32::MAX { return EINVAL; }
    let Some([u]) = real_ids([u], false) else { return EINVAL };
    proc::with_current(|p| if p.cred.has(CAP_SETUID) { cred::set_uids(p, u, u, u) } else if u == p.ruid || u == p.suid { cred::set_uids(p, u32::MAX, u, u32::MAX) } else { EPERM })
}

fn sys_setgid(g: u32) -> i64 {
    if g == u32::MAX { return EINVAL; }
    let Some([g]) = real_ids([g], true) else { return EINVAL };
    proc::with_current(|p| if p.cred.has(CAP_SETGID) { cred::set_gids(p, g, g, g) } else if g == p.rgid || g == p.cred.sgid { cred::set_gids(p, u32::MAX, g, u32::MAX) } else { EPERM })
}

/// setreuid, setregid: the saved id follows the effective one when the real
/// one is set, or the effective to something else than the real.
fn sys_setreuid(r: u32, e: u32) -> i64 {
    let Some([r, e]) = real_ids([r, e], false) else { return EINVAL };
    proc::with_current(|p| {
        if !p.cred.has(CAP_SETUID) && r != u32::MAX && r != p.ruid && r != p.uid { return EPERM; }
        let s = if r != u32::MAX || e != u32::MAX && e != p.ruid { if e == u32::MAX { p.uid } else { e } } else { u32::MAX };
        cred::set_uids(p, r, e, s)
    })
}

fn sys_setregid(r: u32, e: u32) -> i64 {
    let Some([r, e]) = real_ids([r, e], true) else { return EINVAL };
    proc::with_current(|p| {
        if !p.cred.has(CAP_SETGID) && r != u32::MAX && r != p.rgid && r != p.gid { return EPERM; }
        let s = if r != u32::MAX || e != u32::MAX && e != p.rgid { if e == u32::MAX { p.gid } else { e } } else { u32::MAX };
        cred::set_gids(p, r, e, s)
    })
}

fn sys_getgroups(n: i32, out: u64) -> i64 {
    let g = proc::with_current(|p| p.groups.clone());
    if n < 0 { return EINVAL; }
    if n == 0 { return g.len() as i64; }
    if (n as usize) < g.len() { return EINVAL; }
    for (i, x) in g.iter().enumerate() { if let Err(e) = put(out + i as u64 * 4, cred::view_id(*x, true)) { return e; } }
    g.len() as i64
}

fn sys_setgroups(n: u64, list: u64) -> i64 {
    // in a user namespace: only once its groups are mapped, and not if it
    // gave that up to map them (leaving a group can give access)
    let ok = proc::with_current(|p| p.cred.has(CAP_SETGID) && p.userns.as_ref().map_or(true, |u| !u.setgroups_deny.load(core::sync::atomic::Ordering::Relaxed) && !u.gid_map.lock().is_empty()));
    if !ok { return EPERM; }
    if n > 65536 { return EINVAL; }
    let mut v = Vec::new();
    for i in 0..n {
        match get::<u32>(list + i * 4) {
            Ok(u32::MAX) => return EINVAL,
            Ok(x) => match cred::real_id(x, true) { Some(x) => v.push(x), None => return EINVAL },
            Err(e) => return e,
        }
    }
    proc::with_current(|p| p.groups = v);
    0
}

fn sys_setpgid(pid: u32, pgid: u32) -> i64 {
    let me = proc::with_current(|p| p.tgid);
    let target = if pid == 0 { me } else { pid };
    let mut procs = proc::PROCS.lock();
    let Some(p) = procs.get_mut(&target) else { return ESRCH };
    if p.tgid != me && p.ppid != me { return ESRCH; }
    p.pgid = if pgid == 0 { target } else { pgid };
    0
}

fn sys_setsid() -> i64 {
    proc::with_current(|p| {
        if p.pgid == p.tgid && p.sid == p.tgid && p.tgid != 1 { return EPERM; }
        p.sid = p.tgid; p.pgid = p.tgid;
        p.tgid as i64
    })
}

fn sys_getpgid(pid: u32) -> i64 {
    if pid == 0 { return proc::with_current(|p| p.pgid) as i64; }
    proc::PROCS.lock().get(&pid).map(|p| p.pgid as i64).unwrap_or(ESRCH)
}

fn sys_getsid(pid: u32) -> i64 {
    if pid == 0 { return proc::with_current(|p| p.sid) as i64; }
    proc::PROCS.lock().get(&pid).map(|p| p.sid as i64).unwrap_or(ESRCH)
}

// ------------------------------------------------------------ process lifecycle

fn sys_clone(tf: &mut TrapFrame, flags: u64, stack: u64, ptid: u64, ctid: u64, tls: u64) -> i64 {
    // the child's FS base, as arch_prctl (WRMSR faults on a non-canonical one)
    if flags & proc::CLONE_SETTLS != 0 && tls >= USER_TOP { return EPERM; }
    let r = proc::clone(tf, flags, stack, ptid, ctid, tls);
    if r > 0 && flags & proc::CLONE_VFORK != 0 {
        // parent sleeps until the child execs or exits (no syscall restart)
        tf.rax = r as u64;
        proc::with_current(|p| p.state = crate::proc::State::Blocked(Block::Vfork(r as u32)));
    }
    r
}

fn sys_wait4(tf: &mut TrapFrame, pid: i64, status: u64, options: u64, rusage: u64) -> i64 {
    match proc::try_wait(pid, options & 0x0100_0000 == 0) {
        Ok(Some((cpid, st))) => {
            if status != 0 { if let Err(e) = put(status, st) { return e; } }
            if rusage != 0 { let _ = put(rusage, [0i64; 18]); }
            cpid as i64
        }
        Ok(None) => {
            if options & 1 != 0 { return 0; } // WNOHANG
            proc::block_current(tf, Block::Child(pid));
            0
        }
        Err(e) => e,
    }
}

fn sys_waitid(tf: &mut TrapFrame, idtype: u32, id: u32, info: u64, options: u32) -> i64 {
    let target: i64 = match idtype { 0 => -1, 1 => id as i64, 2 => -(id as i64), _ => return EINVAL };
    let target = if idtype == 2 && id == 0 { 0 } else { target };
    match proc::try_wait(target, options & 0x0100_0000 == 0) {
        Ok(Some((cpid, st))) => {
            if info != 0 {
                let mut b = [0u8; 128];
                b[0..4].copy_from_slice(&17i32.to_le_bytes());
                let (code, val) = if st & 0x7f == 0 { (1, (st >> 8) & 0xff) } else if st & 0x80 != 0 { (3, st & 0x7f) } else { (2, st & 0x7f) };
                b[8..12].copy_from_slice(&(code as i32).to_le_bytes());
                b[16..20].copy_from_slice(&(cpid as i32).to_le_bytes());
                b[24..28].copy_from_slice(&val.to_le_bytes());
                if let Err(e) = put_bytes(info, &b) { return e; }
            }
            0
        }
        Ok(None) => {
            if options & 1 != 0 { if info != 0 { let _ = put_bytes(info, &[0u8; 128]); } return 0; }
            proc::block_current(tf, Block::Child(target));
            0
        }
        Err(e) => e,
    }
}

/// The contents of a file to execute.
fn program(at: &At) -> Result<Vec<u8>, i64> {
    let node = at.node()?;
    let (uid, gid) = creds();
    if node.is_dir() || at.flags() & mount::NOEXEC != 0 || !vfs::access(&node, uid, gid, 1) { return Err(EACCES); }
    vfs::ensure(&node);
    let g = node.inner.lock();
    if !g.loaded { return Err(EIO); }
    match &g.kind { Kind::File(d) => Ok(d.clone()), Kind::Shm(o) => Ok(o.to_vec()), _ => Err(EACCES) }
}

/// The ids a program's set-user-id and set-group-id bits give it, if they
/// count: not after PR_SET_NO_NEW_PRIVS, on a nosuid mount or one of another
/// namespace, nor for ids that do not exist in the user namespace.
fn set_ids(at: &At, node: &vfs::Node) -> (Option<u32>, Option<u32>) {
    let (mode, uid, gid) = { let g = node.inner.lock(); (g.mode, g.uid, g.gid) };
    // (set-group-id without group execute marked mandatory locking)
    let (su, sg) = (mode & 0o4000 != 0, mode & 0o2010 == 0o2010);
    if !su && !sg { return (None, None); }
    let nosuid = match at.mnt() { Some(m) => m.flags(), None => mount::global_flags(&canonical(&at.path)) } & mount::NOSUID != 0;
    let ok = !nosuid && at.in_own_ns() && proc::with_current(|p| !p.cred.no_new_privs && (p.userns.is_none() || p.inode_mapped(uid, gid)));
    if ok { (su.then_some(uid), sg.then_some(gid)) } else { (None, None) }
}

fn sys_execve(tf: &mut TrapFrame, dirfd: i64, p: u64, argv: u64, envp: u64, flags: u64) -> i64 {
    let s = match ustr(p) { Ok(s) => s, Err(e) => return e };
    let mut at = match if s.is_empty() && flags & AT_EMPTY_PATH != 0 { get_fd(dirfd as u64).and_then(|f| super::path::at_fd(&f)) }
        else if s.is_empty() { Err(ENOENT) } else { resolve_at(dirfd, &s, flags & AT_SYMLINK_NOFOLLOW == 0) } { Ok(a) => a, Err(e) => return e };
    let mut args = match ustr_array(argv) { Ok(a) => a, Err(e) => return e };
    let env = match ustr_array(envp) { Ok(a) => a, Err(e) => return e };
    if args.is_empty() { args.push(at.virt.clone()); }
    let mut data;
    let mut depth = 0;
    loop {
        data = match program(&at) { Ok(d) => d, Err(e) => return e };
        if data.starts_with(b"#!") {
            if depth >= 4 { return -40; }
            let line_end = data.iter().position(|&c| c == b'\n').unwrap_or(data.len()).min(256);
            let line = core::str::from_utf8(&data[2..line_end]).unwrap_or("").trim();
            let mut it = line.splitn(2, |c: char| c == ' ' || c == '\t');
            let interp = String::from(it.next().unwrap_or(""));
            if interp.is_empty() { return ENOEXEC; }
            let mut nargs = vec![interp.clone()];
            if let Some(x) = it.next() { let x = x.trim(); if !x.is_empty() { nargs.push(String::from(x)); } }
            nargs.push(at.virt.clone());
            nargs.extend(args.iter().skip(1).cloned());
            args = nargs;
            at = match resolve_at(AT_FDCWD, &interp, true) { Ok(x) => x, Err(e) => return e };
            depth += 1;
            continue;
        }
        break;
    }
    if !elf::is_elf(&data) { return ENOEXEC; }
    let Some(space) = AddressSpace::new() else { return ENOMEM };
    // (of the interpreter, for a script)
    let (setuid, setgid) = match at.node() { Ok(n) => set_ids(&at, &n), Err(e) => return e };
    let virt = at.virt.clone();
    let cr = {
        let (ruid, rgid, uid, gid) = proc::with_current(|p| (p.ruid, p.rgid, setuid.unwrap_or(p.uid), setgid.unwrap_or(p.gid)));
        let ((vr, vrg), (ve, veg)) = (cred::view_ids(ruid, rgid), cred::view_ids(uid, gid));
        elf::Creds { uid: vr, euid: ve, gid: vrg, egid: veg, secure: uid != ruid || gid != rgid }
    };
    let img = match elf::load(&space, &data, &args, &env, &virt, &cr, &|ip| resolve_at(AT_FDCWD, ip, true).and_then(|a| program(&a))) { Ok(i) => i, Err(e) => return e };
    drop(data);
    let name = String::from(virt.rsplit('/').next().unwrap_or(&virt));
    // /proc/self/exe is the file itself, symlinks resolved, as on Linux
    // (musl and glibc expand $ORIGIN from it: /usr/bin/java -> .../jvm/.../bin/java)
    let (exe, exe_at) = { let p = at.path.clone(); match at.pos() { Some(x) => (p, Some(x)), None => (canonical(&p), None) } };
    let pid = proc::current_pid();
    // de-thread: other threads of the group die
    {
        let mut procs = proc::PROCS.lock();
        let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
        let others: Vec<u32> = procs.values().filter(|p| p.tgid == tgid && p.pid != pid).map(|p| p.pid).collect();
        for o in others { if let Some(p) = procs.get_mut(&o) { p.autoreap = true; } proc::exit_locked(&mut procs, o, 0); }
    }
    let (old_space, closed) = proc::with_current(|pr| {
        space.activate();
        pr.brk_start = img.brk;
        pr.brk = img.brk;
        pr.name = name;
        pr.exe = exe;
        pr.exe_at = exe_at;
        pr.cmdline = args.clone();
        cred::exec(pr, setuid, setgid);
        pr.fs_base = 0;
        pr.clear_tid = 0;
        pr.c32 = proc::Compat { on: img.compat, ..Default::default() };
        pr.sig.exec_reset();
        // a private descriptor table, close-on-exec applied
        let mut files = pr.files.lock().duplicate();
        let mut closed = Vec::new();
        {
            let mut g = files.lock();
            for i in 0..g.fds.len() { if g.cloexec[i] { if let Some(f) = g.fds[i].take() { closed.push(f); } g.cloexec[i] = false; } }
        }
        core::mem::swap(&mut pr.files, &mut files);
        (pr.space.replace(Arc::new(space)), (closed, files))
    });
    // a new program has no LDT, no TLS descriptors and flat segments (while
    // the old LDT still exists)
    {
        use crate::arch::gdt;
        gdt::load_fs(0, 0);
        gdt::load_gs(0, 0);
        gdt::load_ds_es(gdt::USER_DS, gdt::USER_DS);
        gdt::set_tls(&[0; 3]);
        gdt::set_ldt(None);
    }
    drop(closed);
    drop(old_space);
    let tgid = proc::with_current(|p| p.tgid);
    crate::syscall::ipc::exec(tgid);
    proc::exec_signals(tgid);
    proc::fxrstor_from(&proc::fresh_fpu());
    proc::vfork_release(pid);
    *tf = TrapFrame {
        rip: img.entry, cs: if img.compat { crate::arch::gdt::USER32_CS } else { crate::arch::gdt::USER_CS } as u64, ss: crate::arch::gdt::USER_DS as u64,
        rflags: 0x202, rsp: img.rsp, vector: tf.vector, ..Default::default()
    };
    0
}

// ------------------------------------------------------------ futex

fn sys_futex(tf: &mut TrapFrame, uaddr: u64, op: u32, val: u32, timeout: u64, uaddr2: u64, val3: u32) -> i64 {
    let cmd = op & 127;
    if uaddr & 3 != 0 { return EINVAL; }
    match cmd {
        0 | 9 => {
            if proc::with_current(|p| core::mem::replace(&mut p.futex_woken, false)) { return 0; }
            let restarted = proc::with_current(|p| p.deadline != 0);
            let mut ms = -1i64;
            if !restarted {
                let cur: u32 = match get(uaddr) { Ok(v) => v, Err(e) => return e };
                if cur != val { return EAGAIN; }
                if timeout != 0 {
                    let t: [i64; 2] = match get(timeout) { Ok(t) => t, Err(e) => return e };
                    ms = t[0].saturating_mul(1000) + t[1] / 1_000_000;
                    if cmd == 9 {
                        let now = if op & 256 != 0 { (crate::time::now_us() / 1000) as i64 } else { crate::arch::pit::uptime_ms() as i64 };
                        ms = (ms - now).max(0);
                    }
                }
            }
            let dl = match wait_deadline(ms) { Ok(d) => d, Err(()) => return ETIMEDOUT };
            let pml4 = proc::current_space().map(|s| s.pml4).unwrap_or(0);
            proc::block_current(tf, Block::Futex(pml4, uaddr, dl));
            0
        }
        1 | 10 => proc::futex_wake(uaddr, val) as i64,
        3 | 4 => {
            if cmd == 4 { match get::<u32>(uaddr) { Ok(v) if v != val3 => return EAGAIN, Err(e) => return e, _ => {} } }
            let n2 = timeout as u32; // val2 is passed in the timeout slot
            let w = proc::futex_wake(uaddr, val);
            let r = proc::futex_wake(uaddr, n2); // requeue approximated by waking (spurious wakeups are allowed)
            let _ = uaddr2;
            (w + r.min(n2)) as i64
        }
        5 => {
            // FUTEX_WAKE_OP
            use core::sync::atomic::Ordering::SeqCst;
            let opv = (val3 >> 28) & 7; let cmp = (val3 >> 24) & 15;
            // both are signed 12-bit numbers
            let mut oparg = ((val3 << 8) as i32 >> 20) as u32; let cmparg = (val3 << 20) as i32 >> 20;
            if (val3 >> 28) & 8 != 0 { oparg = 1 << (oparg & 31); }
            // in one step: the program's other threads change the same word
            // without asking the kernel (Qt's semaphores add to it)
            let w = match super::atomic_u32(uaddr2) { Ok(w) => w, Err(e) => return e };
            let old = match opv {
                0 => w.swap(oparg, SeqCst), 1 => w.fetch_add(oparg, SeqCst), 2 => w.fetch_or(oparg, SeqCst),
                3 => w.fetch_and(!oparg, SeqCst), 4 => w.fetch_xor(oparg, SeqCst), _ => return ENOSYS,
            } as i32;
            let mut w = proc::futex_wake(uaddr, val);
            let c = match cmp { 0 => old == cmparg, 1 => old != cmparg, 2 => old < cmparg, 3 => old <= cmparg, 4 => old > cmparg, 5 => old >= cmparg, _ => false };
            if c { w += proc::futex_wake(uaddr2, timeout as u32); }
            w as i64
        }
        // FUTEX_LOCK_PI / FUTEX_LOCK_PI2 / FUTEX_TRYLOCK_PI
        6 | 13 | 8 => futex_lock_pi(tf, uaddr, timeout, cmd, op & 256 != 0),
        // FUTEX_UNLOCK_PI
        7 => {
            let me = proc::current_pid();
            let v: u32 = match get(uaddr) { Ok(v) => v, Err(e) => return e };
            if v & FUTEX_TID_MASK != me { return EPERM; }
            // release, then let one waiter retry (it marks the word again
            // when others are still queued)
            let w = match super::atomic_u32(uaddr) { Ok(w) => w, Err(e) => return e };
            w.store(0, core::sync::atomic::Ordering::SeqCst);
            proc::futex_wake(uaddr, 1);
            0
        }
        _ => ENOSYS,
    }
}

const FUTEX_WAITERS: u32 = 0x8000_0000;
const FUTEX_OWNER_DIED: u32 = 0x4000_0000;
const FUTEX_TID_MASK: u32 = 0x3fff_ffff;

/// Priority-inheritance futexes (the lock word holds the owner's TID).
/// FreeTNU does the locking part (ownership, waiters bit, dead owners,
/// timeouts) without boosting the owner's priority. Callers block like
/// FUTEX_WAIT and retry the whole operation when woken.
fn futex_lock_pi(tf: &mut TrapFrame, uaddr: u64, timeout: u64, cmd: u32, clock_rt: bool) -> i64 {
    use core::sync::atomic::Ordering::SeqCst;
    let me = proc::current_pid();
    proc::with_current(|p| p.futex_woken = false);
    // fault the word in (and check it) before touching it atomically
    let w = match super::atomic_u32(uaddr) { Ok(w) => w, Err(e) => return e };
    let pml4 = proc::current_space().map(|s| s.pml4).unwrap_or(0);
    loop {
        let v = w.load(SeqCst);
        let owner = v & FUTEX_TID_MASK;
        if owner == 0 || !proc::exists(owner) {
            let died = if owner != 0 { FUTEX_OWNER_DIED } else { v & FUTEX_OWNER_DIED };
            let waiters = if proc::futex_waiters(pml4, uaddr) > 0 { FUTEX_WAITERS } else { 0 };
            if w.compare_exchange(v, me | died | waiters, SeqCst, SeqCst).is_ok() { return 0; }
            continue;
        }
        if owner == me { return -35; } // EDEADLK
        if cmd == 8 { return EAGAIN; }
        if v & FUTEX_WAITERS == 0 && w.compare_exchange(v, v | FUTEX_WAITERS, SeqCst, SeqCst).is_err() { continue; }
        break;
    }
    // absolute timeout: CLOCK_REALTIME for LOCK_PI, CLOCK_MONOTONIC for LOCK_PI2 (unless asked)
    let restarted = proc::with_current(|p| p.deadline != 0);
    let mut ms = -1i64;
    if timeout != 0 && !restarted {
        let t: [i64; 2] = match get(timeout) { Ok(t) => t, Err(e) => return e };
        let at = t[0].saturating_mul(1000) + t[1] / 1_000_000;
        let now = if cmd == 6 || clock_rt { (crate::time::now_us() / 1000) as i64 } else { crate::arch::pit::uptime_ms() as i64 };
        ms = (at - now).max(0);
    }
    let dl = match wait_deadline(ms) { Ok(d) => d, Err(()) => return ETIMEDOUT };
    proc::block_current(tf, Block::Futex(pml4, uaddr, dl));
    0
}

// ------------------------------------------------------------ FreeTNU private

fn sys_proclist(buf: u64, max: u64) -> i64 {
    let max = (max as usize).min(1024);
    let sz = core::mem::size_of::<proc::ProcInfo>();
    let out = match uslice_mut(buf, max * sz) { Ok(s) => s, Err(e) => return e };
    let mut tmp: Vec<proc::ProcInfo> = Vec::with_capacity(max);
    unsafe { tmp.set_len(max); }
    let n = proc::list(&mut tmp);
    unsafe { core::ptr::copy_nonoverlapping(tmp.as_ptr() as *const u8, out.as_mut_ptr(), n * sz); }
    n as i64
}

fn sys_keymap(p: u64, len: u64) -> i64 {
    let s = match uslice(p, len as usize) { Ok(s) => s, Err(e) => return e };
    if s.starts_with(b"TKM1") {
        if !super::is_root() { return -1; }
        return if crate::drivers::keyboard::load_table(s) { 0 } else { EINVAL };
    }
    let Ok(name) = core::str::from_utf8(s) else { return EINVAL };
    if crate::drivers::keyboard::set_layout(name.trim()) { 0 } else { EINVAL }
}

/// FreeTNU 506: write the running system (+ overlay dir) as a root image to a block device.
fn sys_persist_install(dev: u64, overlay: u64) -> i64 {
    if !is_root() { return EPERM; }
    let dev = match ustr(dev) { Ok(s) => s, Err(e) => return e };
    let ov = if overlay == 0 { None } else { match ustr(overlay) { Ok(s) => Some(s), Err(e) => return e } };
    let Some(b) = crate::drivers::block::find(&dev) else { return -19 };
    crate::fs::persist::install(b, ov.as_deref())
}

/// Copy text to a user buffer; returns the full length (call again with a bigger buffer if needed).
fn text_out(buf: u64, len: u64, t: alloc::string::String) -> i64 {
    if len > 0 {
        match uslice_mut(buf, len as usize) {
            Ok(s) => { let k = s.len().min(t.len()); s[..k].copy_from_slice(&t.as_bytes()[..k]); }
            Err(e) => return e,
        }
    }
    t.len() as i64
}

/// `path` (absolute, of an ordinary task) with every symlink resolved
fn canonical(path: &str) -> String {
    let mut out: Vec<String> = Vec::new();
    let mut todo: alloc::collections::VecDeque<String> = path.split('/').map(String::from).collect();
    let mut links = 0;
    while let Some(c) = todo.pop_front() {
        if c.is_empty() || c == "." { continue; }
        if c == ".." { out.pop(); continue; }
        out.push(c);
        let cur = alloc::format!("/{}", out.join("/"));
        let target = match vfs::lookup(&cur, false) {
            Ok(n) => match &n.inner.lock().kind { crate::fs::vfs::Kind::Symlink(t) => Some(t.clone()), _ => None },
            Err(_) => return String::from(path),
        };
        if let Some(t) = target {
            links += 1;
            if links > 40 { return String::from(path); }
            out.pop();
            if t.starts_with('/') { out.clear(); }
            let mut rest: alloc::collections::VecDeque<String> = t.split('/').map(String::from).collect();
            rest.extend(todo.drain(..));
            todo = rest;
        }
    }
    alloc::format!("/{}", out.join("/"))
}
