//! Process, thread, signal, time, identity and system information calls.
use super::*;
use crate::mm::paging::{AddressSpace, USER_TOP};
use crate::fs::mount;
use crate::proc::cred::{self, CAP_SETGID, CAP_SETUID, CAP_SYSLOG, CAP_SYS_BOOT, CAP_SYS_TIME};
use crate::proc::{elf, signal, timers, Block};
use alloc::sync::Arc;
use alloc::vec;

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, _f: u64) -> i64 {
    match n {
        13 | 14 if d != 8 => EINVAL,
        13 => sys_sigaction(a as u32, b, c),
        14 => sys_sigprocmask(a as u32, b, c),
        15 => crate::arch::user::sigreturn(tf),
        24 => { if !next_period(tf) { proc::give_way(); } 0 }
        34 => { proc::block_current(tf, Block::Forever); 0 }
        35 => sys_nanosleep(tf, a, b, false, 1),
        36 => sys_getitimer(a as u32, b),
        37 => sys_alarm(a),
        38 => sys_setitimer(a as u32, b, c),
        39 => proc::with_current(|p| p.tgid) as i64,
        56 => sys_clone(tf, a, b, c, d, e),
        57 => { let r = proc::fork(tf); born(r); r }
        58 => sys_clone(tf, 0x4000 | 0x100 | 17, 0, 0, 0, 0),
        59 => sys_execve(tf, AT_FDCWD, a, b, c, 0),
        60 => { proc::exit_thread((a & 0xff) as i32); 0 }
        61 => sys_wait4(tf, a as i32 as i64, b, c, d),
        62 => sys_kill(a as i32 as i64, b as u32),
        63 => sys_uname(a, b == 0x55_4E54_4652), // (FreeTNU's own programs say who they are)
        96 => sys_gettimeofday(a, b),
        97 => sys_prlimit(0, a as u32, 0, b),
        98 => sys_getrusage(a as i32, b),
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
        129 => sys_sigqueue(0, a as u32, b as u32, c),
        297 => if a as i32 <= 0 || b as i32 <= 0 { EINVAL } else { sys_sigqueue(a as u32, b as u32, c as u32, d) },
        222 => sys_timer_create(a, b, c),
        223 => sys_timer_settime(a as i32, b as u32, c, d),
        224 => match timers::get(tgid(), a as i32) { Some((left, every)) if a as i32 >= 0 => put_itimer(b, left, every, 1), _ => EINVAL },
        225 => timers::with(tgid(), a as i32, |t| t.overrun as i64).unwrap_or(EINVAL),
        226 => if a as i32 >= 0 && timers::delete(tgid(), a as i32) { 0 } else { EINVAL },
        317 => crate::seccomp::sys_seccomp(a as u32, b, c, false),
        449 => crate::futex::sys_futex_waitv(tf, a, b, c as u32, d, e as u32),
        454 => crate::futex::sys_futex_wake(a, b, c as i32, d as u32),
        455 => crate::futex::sys_futex_wait(tf, a, b, c, d as u32, e, _f as u32),
        456 => crate::futex::sys_futex_requeue(a, b as u32, c as i32, d as i32),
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
        122 | 123 => { let to = if a as u32 == u32::MAX { None } else { cred::real_id(a as u32, n == 123) }; cred::view_id(proc::with_current(|p| cred::set_fs_id(p, to, n == 123)), n == 123) as i64 }
        124 => sys_getsid(a as u32),
        125 => sys_capget(a, b),
        126 => sys_capset(a, b),
        127 | 130 if b > 8 || n == 130 && b != 8 => EINVAL,
        128 if d != 8 => EINVAL,
        127 => match put(a, group_pending()) { Ok(()) => 0, Err(e) => e },
        128 => sys_sigtimedwait(tf, a, b, c),
        130 => sys_sigsuspend(tf, a),
        131 => sys_sigaltstack(a, b, tf.rsp),
        101 => crate::ptrace::sys_ptrace(a, b as u32, c, d),
        157 => sys_prctl(a, b, c, d, e),
        158 => sys_arch_prctl(a, b),
        160 => sys_prlimit(0, a as u32, b, 0),
        169 => sys_reboot(a, b, c),
        170 => sys_setname(false, a, b),
        171 => sys_setname(true, a, b),
        186 => proc::current_pid() as i64,
        200 => if a as i32 <= 0 { EINVAL } else { sys_tgkill(0, a as u32, b as u32) },
        201 => { let t = crate::time::now() as i64; if a != 0 { let _ = put(a, t); } t }
        202 => crate::futex::sys_futex(tf, a, b as u32, c as u32, d, e, _f as u32),
        218 => { proc::with_current(|p| p.clear_tid = a); proc::current_pid() as i64 }
        228 => sys_clock_gettime(a, b),
        164 => sys_settimeofday(a, b),
        227 => match a as i32 {
            0 => match get::<[i64; 2]>(b) { Ok(t) => settime(t, None), Err(e) => e },
            // (the clocks of processes are, and nobody may set them)
            c if c < 0 => if c & 3 == 3 { EINVAL } else { EPERM },
            _ => EINVAL,
        },
        229 => {
            // clock_getres. The coarse clocks tick
            let ns = match a as i32 { 0..=4 | 7..=9 | 11 => 1i64, 5 | 6 => 4_000_000, c if c < 0 && c & 3 != 3 => if cpu_clock(c).is_some() { 1 } else { return EINVAL }, _ => return EINVAL };
            if b != 0 { if let Err(e) = put(b, [0i64, ns]) { return e; } }
            0
        }
        230 => sys_nanosleep(tf, c, d, b & 1 != 0, a),
        231 => { proc::exit_current((a & 0xff) as i32); 0 }
        234 => if a as i32 <= 0 || b as i32 <= 0 { EINVAL } else { sys_tgkill(a as u32, b as u32, c as u32) },
        247 => sys_waitid(tf, a as u32, b as u32, c, d as u32, e),
        273 => proc::with_current(|p| if b != if p.c32.on { 12 } else { 24 } { EINVAL } else { p.robust = a; 0 }),
        274 => {
            if a != 0 { if let Err(e) = super::pidfd::may_look(a as u32) { return e; } }
            let Some(head) = (if a == 0 { Some(proc::with_current(|p| p.robust)) } else { proc::PROCS.lock().get(&(a as u32)).map(|p| p.robust) }) else { return ESRCH };
            let r = if proc::with_current(|p| p.c32.on) { put(b, head as u32).and_then(|_| put(c, 12u32)) } else { put(b, head).and_then(|_| put(c, 24u64)) };
            match r { Ok(()) => 0, Err(e) => e }
        }
        155 => super::mount::sys_pivot_root(a, b),
        154 => super::compat::modify_ldt(a, b, c),
        272 => sys_unshare(a),
        308 => proc::ns::setns(a, b),
        302 => sys_prlimit(a as u32, b as u32, c, d),
        318 if c as u32 & !7 != 0 || c & 6 == 6 => EINVAL,
        318 => match uslice_mut(a, (b as usize).min(1 << 20)) { Ok(s) => { crate::fs::file::random_bytes(s); s.len() as i64 } Err(e) => e },
        322 => sys_execve(tf, a as i64, b, c, d, e),
        // FreeTNU private calls
        500 => sys_proclist(a, b),
        501 => match uslice_mut(a, (b as usize).min(1 << 20)) { Ok(s) => crate::log::dmesg(s) as i64, Err(e) => e },
        103 => sys_syslog(a as i32, b, c as i64),
        502 => sys_keymap(a, b),
        503 => match uslice_mut(a, b as usize) { Ok(s) => { let l = crate::drivers::keyboard::layout(); let l = l.as_bytes(); let k = l.len().min(s.len()); s[..k].copy_from_slice(&l[..k]); k as i64 } Err(e) => e },
        504 => match uslice(a, b as usize) { Ok(s) => { if let Ok(t) = core::str::from_utf8(s) { crate::klog!("{}", t.trim_end()); } 0 } Err(e) => e },
        505 => sys_sysinfo_tnu(a),
        506 => sys_persist_install(a, b, c),
        507 => text_out(a, b, crate::drivers::block::describe_all()),
        508 => text_out(a, b, crate::fs::persist::status()),
        509 => {
            if !is_root() { return EPERM; }
            let s = if a == 0 { String::new() } else { match ustr(a) { Ok(s) => s, Err(e) => return e } };
            super::TRACING.store(!s.is_empty(), core::sync::atomic::Ordering::Relaxed);
            crate::swift::doubt_all();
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
        p.sig.actions[sig as usize]
    });
    // the actions belong to the process, not to the thread
    if let Some(v) = new {
        let tgid = tgid();
        for p in proc::PROCS.lock().values_mut().filter(|p| p.tgid == tgid) { p.sig.actions[sig as usize] = signal::SigAction { handler: v[0], flags: v[1], restorer: v[2], mask: v[3] }; }
    }
    if new.is_some_and(|v| signal::action_ignores(sig, v[0])) {
        let (tgid, bit) = (proc::with_current(|p| p.tgid), 1u64 << (sig - 1));
        signal::clear_group_pending(tgid, bit);
        crate::fs::anonfd::signal_dropped(tgid, bit);
    }
    if old != 0 { if let Err(e) = put(old, [prev.handler, prev.flags, prev.restorer, prev.mask]) { return e; } }
    0
}

pub const UNBLOCKABLE: u64 = (1 << 8) | (1 << 18);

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
        p.sig.awaited = 0;
        if m == 0 { return None; }
        let mut i = p.sig.take(m.trailing_zeros() + 1);
        timers::taken(p.tgid, &mut i);
        Some(i)
    };
    let (mut hit, pid, tgid) = proc::with_current(|p| { let m = p.sig.pending & s; (take(p, m), p.pid, p.tgid) });
    if hit.is_none() && pid != tgid {
        // kill() leaves a signal every thread blocks with the first one: it
        // belongs to the process, whoever waits for it gets it (mariadbd)
        if let Some(l) = proc::PROCS.lock().get_mut(&tgid) { let m = l.sig.pending & s & l.sig.mask; hit = take(l, m); }
    }
    if let Some(hit) = hit {
        if info != 0 { if let Err(e) = put_bytes(info, &hit.seen(&proc::with_current(|p| p.ns.pid.clone()))) { return e; } }
        return hit.sig as i64;
    }
    let ns = match timespec_ns(ts) { Ok(n) => n, Err(e) => return e };
    match wait_deadline(ns) { Err(()) => EAGAIN, Ok(dl) => { proc::with_current(|p| p.sig.awaited = s); proc::block_current(tf, Block::Signal(s, dl)); 0 } }
}

fn sys_sigaltstack(ss: u64, old: u64, sp: u64) -> i64 {
    let mut cur = proc::with_current(|p| (p.sig.alt_sp, p.sig.alt_flags, p.sig.alt_size));
    // (with SS_AUTODISARM nobody is on it: it is given back at once)
    let on = cur.1 & signal::AUTODISARM == 0 && cur.2 != 0 && sp >= cur.0 && sp < cur.0 + cur.2;
    if on { cur.1 |= 1; }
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
        if on { return EPERM; }
        if !matches!(flags & !signal::AUTODISARM, 0 | 1 | 2) { return EINVAL; }
        if flags & 2 == 0 && size < 2048 { return -12; } // ENOMEM: below MINSIGSTKSZ
        proc::with_current(|p| {
            if flags & 2 != 0 { p.sig.alt_sp = 0; p.sig.alt_size = 0; p.sig.alt_flags = 2; }
            else { p.sig.alt_sp = sp; p.sig.alt_size = size; p.sig.alt_flags = flags & signal::AUTODISARM; }
        });
    }
    0
}

fn sys_kill(pid: i64, sig: u32) -> i64 {
    if sig > 64 { return EINVAL; }
    let (my_pgid, me, uid, ns) = proc::with_current(|p| (p.pgid, p.tgid, p.ruid, p.ns.pid.clone()));
    let mut procs = proc::PROCS.lock();
    // "is it alive?": Steam asks this thousands of times a second
    if pid > 0 && sig == 0 {
        let Some(t) = u32::try_from(pid).ok().and_then(|t| procs.get(&t).map(|q| q.tgid)) else { return ESRCH };
        return if may_signal(&procs, t, 0) { 0 } else { EPERM };
    }
    let targets: Vec<u32> = match pid {
        // (the number of a thread stands for its process here)
        p if p > 0 => u32::try_from(p).ok().and_then(|t| procs.get(&t).map(|q| q.tgid)).into_iter().collect(),
        0 => procs.values().filter(|q| q.pgid == my_pgid && q.is_leader() && q.pid != 0).map(|q| q.pid).collect(),
        -1 => procs.values().filter(|q| q.pid > 1 && q.tgid != me && q.is_leader() && (ns.is_none() || proc::ns::inner(&ns, q.pid) > 1)).map(|q| q.pid).collect(),
        p => procs.values().filter(|q| q.pgid as i64 == -p && q.is_leader() && q.pid != 0).map(|q| q.pid).collect(),
    };
    if targets.is_empty() { return ESRCH; }
    let mut sent = 0;
    for t in targets {
        if !may_signal(&procs, t, sig) { continue; }
        if t == 1 && sig != 0 && sig != 1 && sig != 15 && sig != 10 && sig != 12 { continue; } // init only takes signals it handles
        if sig != 0 && !proc::ns::shielded(&procs, t, sig) { signal::send_group(&mut procs, t, signal::Info::from(sig, signal::SI_USER, me, uid, 0)); }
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
            if sig != 0 && !proc::ns::shielded(&procs, tid, sig) {
                let (me, uid) = procs.get(&proc::current_pid()).map_or((0, 0), |p| (p.tgid, p.ruid));
                let i = signal::Info::from(sig, signal::SI_TKILL, me, uid, 0);
                if !signal::room(&procs, tid, &i) { return EAGAIN; }
                signal::send_info(&mut procs, tid, i);
            }
            0
        }
        _ => ESRCH,
    }
}

fn tgid() -> u32 { proc::with_current(|p| p.tgid) }

/// Signals pending for the thread or its process.
fn group_pending() -> u64 {
    let procs = proc::PROCS.lock();
    let Some(me) = procs.get(&proc::current_pid()) else { return 0 };
    me.sig.pending | procs.get(&me.tgid).map_or(0, |l| l.sig.pending & l.sig.mask & me.sig.mask)
}

/// rt_sigqueueinfo, rt_tgsigqueueinfo (`tg` 0: to the process `pid`): a
/// signal with a value.
fn sys_sigqueue(tg: u32, pid: u32, sig: u32, info: u64) -> i64 {
    if sig > 64 { return EINVAL; }
    let b: [u8; 128] = match get(info) { Ok(b) => b, Err(e) => return e };
    let code = i32::from_le_bytes([b[8], b[9], b[10], b[11]]);
    // nobody pretends to be the kernel or kill(2), except to itself
    if (code >= 0 || code == signal::SI_TKILL) && pid != proc::current_pid() && pid != tgid() { return EPERM; }
    let mut i = signal::Info { sig, errno: i32::from_le_bytes([b[4], b[5], b[6], b[7]]), code, f: [0; 4] };
    for (k, v) in i.f.iter_mut().enumerate() { *v = u64::from_le_bytes(b[16 + 8 * k..24 + 8 * k].try_into().unwrap()); }
    // (the sender's number, as it wrote it)
    if code != signal::SI_TIMER { i.f[0] = i.f[0] & !0xffff_ffff | proc::ns::real(i.f[0] as u32) as u64; }
    let mut procs = proc::PROCS.lock();
    let Some(t) = procs.get(&pid).filter(|p| tg == 0 || p.tgid == tg) else { return ESRCH };
    let pid = if tg == 0 { t.tgid } else { pid };
    if !may_signal(&procs, pid, sig) { return EPERM; }
    if sig != 0 && !signal::room(&procs, pid, &i) { return EAGAIN; }
    if sig != 0 && !proc::ns::shielded(&procs, pid, sig) { if tg == 0 { signal::send_group(&mut procs, pid, i); } else { signal::send_info(&mut procs, pid, i); } }
    0
}

// ------------------------------------------------------------ timers

/// struct itimerspec (`unit` 1) or itimerval (1000: µs), in ns.
fn get_itimer(at: u64, unit: u64) -> Result<(u64, u64), i64> {
    let v: [i64; 4] = get(at)?;
    // (years are as good as for ever, and can be added)
    let ns = |s: i64, f: i64| if s < 0 || f < 0 || f as u64 >= 1_000_000_000 / unit { Err(EINVAL) } else { Ok((s as u64).saturating_mul(1_000_000_000).saturating_add(f as u64 * unit).min(u64::MAX / 4)) };
    Ok((ns(v[2], v[3])?, ns(v[0], v[1])?))
}
fn put_itimer(at: u64, first: u64, every: u64, unit: u64) -> i64 {
    // (never less than what is left)
    let p = |ns: u64| { let n = ns.div_ceil(unit); [n / (1_000_000_000 / unit), n % (1_000_000_000 / unit)] };
    let (a, b) = (p(every), p(first));
    match put(at, [a[0], a[1], b[0], b[1]]) { Ok(()) => 0, Err(e) => e }
}

fn sys_timer_create(clock: u64, ev: u64, out: u64) -> i64 {
    let boot = matches!(clock as i32, 7 | 9);
    let clock = match clock as i32 { 0 | 8 | 11 => timers::Clock::Wall, 1 | 7 | 9 | 4 | 6 => timers::Clock::Uptime, 2 => timers::Clock::Cpu, 3 => timers::Clock::Task(proc::current_pid()), c if c < 0 && c & 7 == 6 => { let n = !c as u32 >> 3; let t = if n == 0 { proc::current_pid() } else { proc::ns::real(n) }; if proc::PROCS.lock().get(&t).is_none_or(|p| p.tgid != tgid()) { return EINVAL; } timers::Clock::Task(t) } c if c < 0 => timers::Clock::Cpu, _ => return EINVAL };
    // struct sigevent: value, signal, how, thread
    let (value, sig, tid) = if ev == 0 { (u64::MAX, 14, 0) } else {
        let (value, [sig, how, tid]) = match get::<u64>(ev).and_then(|v| Ok((v, get::<[i32; 3]>(ev + 8)?))) { Ok(x) => x, Err(e) => return e };
        match how {
            1 => (value, 0, 0),
            0 | 2 | 4 if sig >= 1 && sig <= 64 => {
                if how == 4 && tid <= 0 { return EINVAL; }
                (value, sig as u32, if how == 4 { tid as u32 } else { 0 })
            }
            _ => return EINVAL,
        }
    };
    let me = tgid();
    let tid = if tid != 0 { proc::ns::real(tid) } else { 0 };
    if tid != 0 && proc::PROCS.lock().get(&tid).map(|p| p.tgid) != Some(me) { return EINVAL; }
    let id = timers::create(timers::Timer { tgid: me, id: 0, clock, boot, sig, tid, value, next: 0, by: clock, interval: 0, missed: 0, overrun: 0 });
    if id < 0 { return id; }
    match put(out, id as i32) { Ok(()) => 0, Err(e) => { timers::delete(me, id as i32); e } }
}

fn sys_timer_settime(id: i32, flags: u32, new: u64, old: u64) -> i64 {
    let me = tgid();
    if new == 0 { return EINVAL; }
    let (first, every) = match get_itimer(new, 1) { Ok(x) => x, Err(e) => return e };
    let Some(was) = timers::get(me, id).filter(|_| id >= 0) else { return EINVAL };
    if old != 0 { let r = put_itimer(old, was.0, was.1, 1); if r < 0 { return r; } }
    timers::set(me, id, first, every, flags & 1 != 0);
    0
}

/// Set one of setitimer's three; what it was.
fn itimer(which: u32, new: Option<(u64, u64)>) -> (u64, u64) {
    let (me, id) = (tgid(), timers::ITIMER - which as i32);
    let old = timers::get(me, id).unwrap_or((0, 0));
    if let Some((first, every)) = new {
        if first == 0 { timers::delete(me, id); return old; }
        let (clock, sig) = match which { 0 => (timers::Clock::Uptime, 14), 1 => (timers::Clock::Cpu, 26), _ => (timers::Clock::Cpu, 27) };
        if timers::with(me, id, |_| ()).is_none() { timers::create(timers::Timer { tgid: me, id, clock, boot: false, sig, tid: 0, value: 0, next: 0, by: clock, interval: 0, missed: 0, overrun: 0 }); }
        timers::set(me, id, first, every, false);
    }
    old
}

// ------------------------------------------------------------ time

/// nanosleep, clock_nanosleep. A handler that ends it early finds the rest of
/// the time at `rem` (proc::rest_of_sleep), unless the time was absolute.
fn sys_nanosleep(tf: &mut TrapFrame, req: u64, rem: u64, abs: bool, clk: u64) -> i64 {
    let begun = proc::with_current(|p| p.deadline != 0);
    let mut ns = 0;
    if !begun {
        ns = match (abs, clk) {
            // (processor time: not to sleep by)
            (_, 2..=6) => return EOPNOTSUPP,
            (_, 10 | 12..) => return EINVAL,
            (false, _) => match timespec_ns(req) { Ok(n) => n, Err(e) => return e },
            // the wall clock, TAI and the like; the clock that goes on while the machine sleeps
            (true, 0 | 8 | 11) => match until_ns(req, true) { Ok(n) => n, Err(e) => return e },
            (true, _) => match until_clock(req, if matches!(clk, 7 | 9) { 2 } else { 0 }) { Ok(n) => n, Err(e) => return e },
        };
        if ns < 0 { return EFAULT; }
        if ns == 0 { return 0; }
    }
    match wait_deadline(ns) {
        Err(()) => 0,
        Ok(dl) => {
            proc::with_current(|p| p.rem = if abs { 0 } else { rem });
            proc::block_current(tf, Block::Until(dl));
            0
        }
    }
}

fn sys_alarm(secs: u64) -> i64 { itimer(0, Some((secs.min(1 << 33) * 1_000_000_000, 0))).0.div_ceil(1_000_000_000) as i64 }

fn sys_getitimer(which: u32, out: u64) -> i64 {
    if which > 2 { return EINVAL; }
    let (left, every) = itimer(which, None);
    put_itimer(out, left, every, 1000)
}

fn sys_setitimer(which: u32, new: u64, old: u64) -> i64 {
    if which > 2 { return EINVAL; }
    let v = if new == 0 { (0, 0) } else { match get_itimer(new, 1000) { Ok(v) => v, Err(e) => return e } };
    if old != 0 { let r = sys_getitimer(which, old); if r < 0 { return r; } }
    itimer(which, Some(v));
    0
}

/// The zone settimeofday was told: minutes west of Greenwich, kind of DST.
static ZONE: [core::sync::atomic::AtomicI32; 2] = [const { core::sync::atomic::AtomicI32::new(0) }; 2];

fn sys_gettimeofday(tv: u64, tz: u64) -> i64 {
    let us = crate::time::now_us();
    if tv != 0 { if let Err(e) = put(tv, [(us / 1_000_000) as i64, (us % 1_000_000) as i64]) { return e; } }
    if tz != 0 { if let Err(e) = put(tz, [0, 1].map(|i: usize| ZONE[i].load(core::sync::atomic::Ordering::Relaxed))) { return e; } }
    0
}

fn sys_settimeofday(tv: u64, tz: u64) -> i64 {
    let mut t = None;
    if tv != 0 {
        let v: [i64; 2] = match get(tv) { Ok(v) => v, Err(e) => return e };
        if !(0..=1_000_000).contains(&v[1]) { return EINVAL; }
        t = Some([v[0], v[1] * 1000]);
    }
    let z = if tz != 0 { match get::<[i32; 2]>(tz) { Ok(z) => Some(z), Err(e) => return e } } else { None };
    match t { Some(t) => settime(t, z), None => zone(z) }
}

/// Set the wall clock (seconds, ns), and a zone with it.
fn settime(t: [i64; 2], z: Option<[i32; 2]>) -> i64 {
    // (up to the year 2262; the machine did not start before 1970)
    if t[0] < 0 || !(0..1_000_000_000).contains(&t[1]) || t[0] > 9_223_372_036 - 30 * 365 * 86400 { return EINVAL; }
    if !capable(CAP_SYS_TIME) { return EPERM; }
    let us = t[0] as u64 * 1_000_000 + t[1] as u64 / 1000;
    if us < crate::arch::pit::uptime_us() { return EINVAL; }
    let r = zone(z);
    if r < 0 { return r; }
    crate::time::set_us(us);
    0
}

/// The zone (minutes west of Greenwich) is that of the CMOS clock, as Linux takes it.
fn zone(z: Option<[i32; 2]>) -> i64 {
    if !capable(CAP_SYS_TIME) { return EPERM; }
    let Some(z) = z else { return 0 };
    if !(-15 * 60..=15 * 60).contains(&z[0]) { return EINVAL; }
    for i in 0..2 { ZONE[i].store(z[i], core::sync::atomic::Ordering::Relaxed); }
    crate::time::zone(z[0] as i64 * -60);
    0
}

/// The processor time (ns) behind the clock of another process or thread
/// (clock_getcpuclockid): ~pid << 3 | 4 for a thread | which.
fn cpu_clock(c: i32) -> Option<u64> {
    if c & 3 == 3 { return None; }
    let (pid, thread) = (proc::ns::real(!c as u32 >> 3), c & 4 != 0);
    if pid == 0 { return Some(if thread { proc::with_current(|p| p.used()) } else { proc::cpu_ns(tgid()) }); }
    if thread { return proc::PROCS.lock().get(&pid).map(|p| p.used()); }
    proc::exists(pid).then(|| proc::cpu_ns(pid))
}

fn sys_clock_gettime(clk: u64, out: u64) -> i64 {
    let ns = match clk {
        0 | 5 | 8 | 11 => Some(crate::time::now_ns()),
        1 | 4 | 6 => Some(crate::arch::pit::uptime_ns().saturating_add_signed(proc::ns::time_off(false))),
        7 | 9 => Some((crate::arch::pit::uptime_ns() + crate::time::slept_us() * 1000).saturating_add_signed(proc::ns::time_off(true))),
        _ => None,
    };
    if let Some(ns) = ns { return match put(out, [(ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64]) { Ok(()) => 0, Err(e) => e }; }
    let ns = match clk {
        2 => proc::cpu_ns(tgid()),
        3 => proc::with_current(|p| p.used()),
        c if (c as i32) < 0 => match cpu_clock(c as i32) { Some(ns) => ns, None => return EINVAL },
        _ => return EINVAL,
    };
    match put(out, [(ns / 1_000_000_000) as i64, (ns % 1_000_000_000) as i64]) { Ok(()) => 0, Err(e) => e }
}

fn sys_times(out: u64) -> i64 {
    let part = |who| { let (us, u) = proc::used(who); let sys = u.sys_us(us); [(us - sys) / 10_000, sys / 10_000] };
    if out != 0 { let (a, b) = (part(0), part(-1)); if let Err(e) = put(out, [a[0], a[1], b[0], b[1]]) { return e; } }
    (crate::arch::pit::uptime_ms() / 10) as i64
}

/// RUSAGE_SELF, RUSAGE_CHILDREN (-1), RUSAGE_THREAD (1).
fn sys_getrusage(who: i32, out: u64) -> i64 {
    if !(-1..=1).contains(&who) { return EINVAL; }
    let (us, u) = proc::used(who);
    match put(out, rusage(us, &u)) { Ok(()) => 0, Err(e) => e }
}
fn rusage(us: u64, u: &proc::Used) -> [u64; 18] {
    let mut b = [0; 18];
    let sys = u.sys_us(us);
    (b[0], b[1]) = ((us - sys) / 1_000_000, (us - sys) % 1_000_000);
    (b[2], b[3]) = (sys / 1_000_000, sys % 1_000_000);
    (b[4], b[8], b[9], b[16], b[17]) = (u.rss_kb, u.minor, u.major, u.gave, u.lost);
    b
}

/// A process was made: a limit of its processor time counts from now on.
fn born(r: i64) {
    if r <= 0 { return; }
    let l = proc::with_current(|p| p.limits[0]);
    if l != (u64::MAX, u64::MAX) { timers::cpu_limit(r as u32, l.0, l.1); }
}

/// sched_yield of a task with SCHED_DEADLINE: its work of this period is done.
fn next_period(tf: &mut TrapFrame) -> bool {
    let Some([_, _, period, since]) = proc::with_current(|p| p.deadline_job) else { return false };
    let now = crate::arch::pit::uptime_ns();
    let next = since + ((now - since.min(now)) / period + 1) * period;
    tf.set_ret(0);
    proc::with_current(|p| p.state = State::Blocked(Block::Until(next)));
    true
}

// ------------------------------------------------------------ limits / info

fn sys_prlimit(pid: u32, res: u32, new: u64, old: u64) -> i64 {
    if res > 15 { return EINVAL; }
    let me = tgid();
    let pid = if pid == 0 { me } else { pid };
    if pid != me { if let Err(e) = super::pidfd::may_look(pid) { return e; } }
    let raise = capable(cred::CAP_SYS_RESOURCE);
    let want: Option<[u64; 2]> = if new == 0 { None } else { match get(new) { Ok(v) => Some(v), Err(e) => return e } };
    let mut procs = proc::PROCS.lock();
    let Some(p) = procs.get(&pid) else { return ESRCH };
    let was = if res == 7 { (p.nofile.0 as u64, p.nofile.1 as u64) } else { p.limits[res as usize] };
    let tgid = p.tgid;
    if let Some([soft, hard]) = want {
        if soft > hard { return EINVAL; }
        if hard > was.1 && !raise || res == 7 && hard > crate::sysctl::knobs::NR_OPEN.get() as u64 { return EPERM; }
        for p in procs.values_mut().filter(|p| p.tgid == tgid) { if res == 7 { p.nofile = (soft as usize, hard as usize); } else { p.limits[res as usize] = (soft, hard); } }
    }
    drop(procs);
    if let (0, Some([soft, hard])) = (res, want) { timers::cpu_limit(tgid, soft, hard); }
    if old != 0 { if let Err(e) = put(old, [was.0, was.1]) { return e; } }
    0
}

fn sys_sysinfo_linux(out: u64) -> i64 {
    let (total, free) = crate::mm::pmm::stats();
    let mut b = [0u8; 112];
    let w = |b: &mut [u8], o: usize, v: u64| b[o..o + 8].copy_from_slice(&v.to_le_bytes());
    // (a second that has begun counts)
    w(&mut b, 0, (crate::arch::pit::uptime_ms() + crate::time::slept_us() / 1000).saturating_add_signed(proc::ns::time_off(true) / 1_000_000).div_ceil(1000));
    for (i, l) in proc::LOAD.iter().enumerate() { w(&mut b, 8 + 8 * i, l.load(core::sync::atomic::Ordering::Relaxed) << 5); } // 16 bits of fraction
    w(&mut b, 32, total * 4096);
    w(&mut b, 40, free * 4096);
    let (all, used) = crate::mm::swap::stats();
    w(&mut b, 64, all * 4096);
    w(&mut b, 72, all.saturating_sub(used) * 4096);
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
    // (counted anew once in a while: it goes through all of them)
    static COUNTED: spin::Mutex<Option<(u64, usize, u64)>> = spin::Mutex::new(None);
    let now = crate::arch::pit::uptime_ms();
    let old = *COUNTED.lock();
    let (nodes, bytes) = match old {
        Some((at, n, b)) if now - at < 3000 => (n, b),
        _ => { let (n, b) = vfs::count_nodes(&vfs::root()); *COUNTED.lock() = Some((now, n, b)); (n, b) }
    };
    let si = TnuSysInfo {
        uptime_ms: crate::arch::pit::uptime_ms(), total_kb: total * 4, free_kb: free * 4,
        procs: proc::count() as u64, heap_total: ht as u64, heap_used: hu as u64, boot_time: crate::time::boot_time(),
        fs_nodes: nodes as u64, fs_bytes: bytes,
    };
    match put(out, si) { Ok(()) => 0, Err(e) => e }
}

/// The kernel's name for itself: "freetnu-0.6.0".
///
/// Many programs do not show the release but take it apart: they want three
/// numbers, and to be larger than those of the Linux they were made for (old
/// C libraries, libusb, LVM). For these it is FreeTNU's version with a
/// hundred in front, "100.6.0-freetnu"; there is no Linux with that number.
/// Those that show it are known by name.
pub fn release(plain: bool) -> String {
    let plain = plain || !contained() && shows() && !packaging();
    fn shows() -> bool {
        const SHOW: &[&str] = &["uname", "fastfetch", "flashfetch", "neofetch", "hyfetch", "pfetch", "screenfetch", "inxi", "hostnamectl", "kinfocenter", "systemsettings", "kcmshell6", "plasmashell", "kde-inhibit",
        "drkonqi", "plasma-systemmonitor", "ksystemstats", "htop", "btop", "bottom", "btm", "glances", "hardinfo", "cpu-x", "gnome-control-center", "xfce4-about", "lxqt-about", "login", "getty", "agetty", "sddm", "sddm-greeter", "sddm-greeter-qt6",
        "sysctl", "cat", "tsh", "sh", "bash", "busybox", "grep", "head", "less"];
        proc::with_current(|p| { let e = p.exe.rsplit('/').next().unwrap_or(""); SHOW.contains(&e) || SHOW.contains(&p.name.as_str()) })
    }
    if plain { return alloc::format!("freetnu-{}", crate::RELEASE); }
    let mut n = crate::RELEASE.split(|c: char| !c.is_ascii_digit()).filter_map(|x| x.parse::<u32>().ok());
    alloc::format!("{}.{}.{}-freetnu", 100 + n.next().unwrap_or(0), n.next().unwrap_or(0), n.next().unwrap_or(0))
}

/// Is this part of installing a package? The scripts in packages compare what
/// `uname` says with the least Linux they want (Debian's libc6).
fn packaging() -> bool {
    let all = proc::PROCS.lock();
    let mut at = proc::current_pid();
    for _ in 0..12 {
        let Some(p) = all.get(&at) else { return false };
        if matches!(p.exe.rsplit('/').next().unwrap_or(""), "dpkg" | "rpm" | "dnf" | "dnf5" | "zypper" | "pacman" | "apk" | "xbps-install") { return true; }
        at = p.ppid;
    }
    false
}

/// In a container (a process namespace of its own): what runs there was made
/// for Linux, its scripts look for that name and take the numbers apart.
fn contained() -> bool { proc::with_current(|p| p.ns.pid.is_some()) }

fn sys_uname(out: u64, own: bool) -> i64 {
    let mut u = [[0u8; 65]; 6];
    let (host, dom) = match proc::with_current(|p| p.ns.uts.clone()) { Some(u) => (u.host.lock().clone(), u.domain.lock().clone()), None => (HOSTNAME.lock().clone(), DOMAINNAME.lock().clone()) };
    // inside a chroot (tuxjail) and to programs for glibc present a Linux-compatible identity
    let jailed = proc::with_current(|p| p.c32.glibc || p.view.as_ref().is_some_and(|v| v.jail) || p.ns.pid.is_some()) && !own;
    let rel = release(own);
    let fields = if jailed { ["Linux", host.as_str(), rel.as_str(), crate::BUILD, crate::arch::user::PLATFORM, if dom.is_empty() { "(none)" } else { dom.as_str() }] }
        else { ["FreeTNU", host.as_str(), rel.as_str(), crate::BUILD, crate::arch::user::PLATFORM, if dom.is_empty() { "(none)" } else { dom.as_str() }] };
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
    let len = len as i32 as i64;
    if matches!(action, 2..=4) { if !capable(CAP_SYSLOG) && (action != 3 || crate::sysctl::knobs::DMESG_RESTRICT.get() != 0) { return EPERM; } if buf == 0 || len < 0 { return EINVAL; } if len == 0 { return 0; } }
    if matches!(action, 0 | 1) && !capable(CAP_SYSLOG) { return EPERM; }
    if action == 8 && !(1..=8).contains(&len) && capable(CAP_SYSLOG) { return EINVAL; }
    match action {
        0 | 1 => 0,
        2 if !capable(CAP_SYSLOG) => EPERM,
        2 => match uslice_mut(buf, len.max(0) as usize) { Ok(s) => crate::log::unread(s) as i64, Err(e) => e },
        4 | 5 if !capable(CAP_SYSLOG) => EPERM,
        3 | 4 => match uslice_mut(buf, len.max(0) as usize) { Ok(s) => { let n = crate::log::dmesg(s) as i64; if action == 4 { crate::log::clear(); } n } Err(e) => e },
        5 => { crate::log::clear(); 0 }
        6 | 7 | 8 => {
            if !capable(CAP_SYSLOG) { return EPERM; }
            let on = match action { 6 => false, 7 => true, _ => len > 1 };
            crate::log::QUIET.store(!on, Relaxed);
            if action == 8 { crate::log::LEVEL.store(len as u8, Relaxed); }
            0
        }
        9 if !capable(CAP_SYSLOG) => EPERM,
        9 => crate::log::unread_len() as i64,
        10 => 128 * 1024,
        _ => EINVAL,
    }
}

fn sys_setname(domain: bool, p: u64, len: u64) -> i64 {
    if !may_name() { return EPERM; }
    if len > 64 { return EINVAL; }
    let s = match uslice(p, len as usize) { Ok(s) => s, Err(e) => return e };
    match core::str::from_utf8(s) { Ok(h) => set_name(domain, h), Err(_) => EINVAL }
}
/// May the caller name the machine (its namespace)?
pub fn may_name() -> bool { proc::with_current(|p| p.ns_capable(&p.ns.uts.as_ref().and_then(|u| u.owner.clone()), CAP_SYS_ADMIN)) }
pub fn name_of(domain: bool) -> String {
    match (proc::with_current(|p| p.ns.uts.clone()), domain) { (Some(u), false) => u.host.lock().clone(), (Some(u), true) => u.domain.lock().clone(), (None, false) => HOSTNAME.lock().clone(), _ => DOMAINNAME.lock().clone() }
}
pub fn set_name(domain: bool, name: &str) -> i64 {
    if !may_name() { return EPERM; }
    let uts = proc::with_current(|p| p.ns.uts.clone());
    let m = match (&uts, domain) { (Some(u), false) => &u.host, (Some(u), true) => &u.domain, (None, false) => &HOSTNAME, _ => &DOMAINNAME };
    *m.lock() = String::from(name);
    0
}

fn sys_reboot(m1: u64, m2: u64, cmd: u64) -> i64 {
    if !capable(CAP_SYS_BOOT) { return EPERM; }
    if m1 != 0xfee1dead || (m2 != 672274793 && m2 != 85072278 && m2 != 369367448 && m2 != 537993216) { return EINVAL; }
    if matches!(cmd, 0x01234567 | 0x4321FEDC | 0xCDEF0123) {
        if crate::fs::persist::ROOTDEV.lock().is_some() { crate::klog!("persist: saving the root filesystem"); }
        let _ = crate::fs::persist::sync(true);
        crate::fs::diskroot::settle();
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

/// PR_GET_ and PR_SET_SPECULATION_CTRL: what the processor may do ahead of time
/// for the calling task. 0: loads that overtake stores, 1: indirect branches.
fn speculation(what: u64, set: Option<u64>) -> i64 {
    use crate::arch::spec::*;
    let (bit, good, can, is) = match what { 0 => (NO_BYPASS, BYPASS_FOR_GOOD, by_task().0, subject().0), 1 => (NO_BRANCH, BRANCH_FOR_GOOD, by_task().1, subject().1), _ => return ENODEV };
    let now = proc::with_current(|p| p.spec);
    let Some(want) = set else {
        if !is { return 0; }
        if !can { return 2; }
        return 1 | if now & good != 0 { 8 } else if what == 0 && now & BYPASS_UNTIL_EXEC != 0 { 16 } else if now & bit != 0 { 4 } else { 2 };
    };
    if what == 0 && !can { return -6; } // ENXIO
    let new = match want {
        2 if now & good != 0 => return EPERM,
        2 => now & !(bit | if what == 0 { BYPASS_UNTIL_EXEC } else { 0 }),
        4 | 8 if !can => return EPERM,
        4 => now & !if what == 0 { BYPASS_UNTIL_EXEC } else { 0 } | bit,
        8 => now | bit | good,
        16 if what == 0 && now & good != 0 => return EPERM,
        16 if what == 0 => now | bit | BYPASS_UNTIL_EXEC,
        _ => return ERANGE,
    };
    let space = proc::with_current(|p| { p.spec = new; p.space.as_ref().map(|s| s.pml4) });
    if let Some(s) = space { switch(s, new); }
    0
}

fn sys_prctl(opt: u64, a: u64, b: u64, c: u64, d: u64) -> i64 {
    match opt {
        // PR_SET_MEMORY_MERGE, PR_GET_MEMORY_MERGE: all memory of its own, now and later
        67 | 68 => {
            if b | c | d != 0 || opt == 68 && a != 0 { return EINVAL; }
            let Some(sp) = proc::current_space() else { return EINVAL };
            use core::sync::atomic::Ordering::Relaxed;
            if opt == 68 { return sp.merge_new.load(Relaxed) as i64; }
            let on = a != 0;
            sp.merge_new.store(on, Relaxed);
            let all: Vec<(u64, u64)> = sp.vmas.lock().iter().filter(|m| matches!(m.backing, crate::mm::paging::Backing::Anon)).map(|m| (m.start, m.end)).collect();
            for (s, e) in all { sp.vmas.lock().mark(s, e, if on { crate::mm::ksm::MERGE } else { 0 }, if on { 0 } else { crate::mm::ksm::MERGE }); if !on { crate::mm::ksm::part(&sp, s, e); } }
            if on { sp.merges.store(true, Relaxed); }
            return 0;
        }
        21 => return proc::with_current(|p| if p.seccomp.is_some() { 2 } else { 0 }),
        22 => return match a { 1 => crate::seccomp::sys_seccomp(0, 0, 0, false), 2 => crate::seccomp::sys_seccomp(1, 0, b, false), _ => EINVAL },
        59 => return crate::seccomp::sys_sud(a, b, c, d),
        _ => {}
    }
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
        // SET_TIMERSLACK, GET_TIMERSLACK (ns); 0: what it began with
        29 => { proc::with_current(|p| p.slack.0 = if a as i64 <= 0 { p.slack.1 } else { a.min(4_000_000_000) }); 0 }
        30 => proc::with_current(|p| p.slack.0) as i64,
        36 => leader(&|p| p.subreaper = a != 0),
        // SET_TIMING (statistical), THP_DISABLE, MCE_KILL, PERF_EVENTS
        13 => 0,
        14 => if a == 0 { 0 } else { EINVAL },
        31 | 32 => 0,
        33 => if a <= 1 && c == 0 && d == 0 { 0 } else { EINVAL },
        34 => 2,
        41 => if a <= 1 && b | c | d == 0 { proc::with_current(|p| p.no_huge = a != 0); 0 } else { EINVAL },
        42 => if a | b | c | d == 0 { proc::with_current(|p| p.no_huge) as i64 } else { EINVAL },
        // GET_SPECULATION_CTRL, SET_SPECULATION_CTRL
        52 => if b | c | d != 0 { EINVAL } else { speculation(a, None) },
        53 => if c | d != 0 { EINVAL } else { speculation(a, Some(b)) },
        // GET_TSC, SET_TSC
        25 if cfg!(target_arch = "x86_64") => match put(a, 1 + proc::with_current(|p| p.no_tsc) as i32) { Ok(()) => 0, Err(e) => e },
        26 if cfg!(target_arch = "x86_64") => {
            if a != 1 && a != 2 { return EINVAL; }
            proc::with_current(|p| p.no_tsc = a == 2);
            crate::arch::cpu::allow_tsc(a == 1);
            0
        }
        40 => match put(a, proc::with_current(|p| p.clear_tid)) { Ok(()) => 0, Err(e) => e },
        // GET_AUXV
        0x4155_5856 => {
            if c | d != 0 { return EINVAL; }
            let (at, n) = proc::with_current(|p| p.aux_at);
            let v: Vec<u8> = match uslice(at, n as usize) { Ok(s) => s.to_vec(), Err(e) => return e };
            let k = v.len().min(b as usize);
            if let Err(e) = put_bytes(a, &v[..k]) { return e; }
            v.len() as i64
        }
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
        // GET_CPUID: it may; SET_CPUID: no processor here is told to refuse it
        0x1011 => 1,
        0x1012 => ENODEV,
        // GET_XCOMP_SUPP, GET_XCOMP_PERM: all there is may be used
        0x1021 | 0x1022 => match put(addr, proc::xcr0()) { Ok(()) => 0, Err(e) => e },
        0x1023 => if addr < 64 && proc::xcr0() >> addr & 1 != 0 { 0 } else { EOPNOTSUPP },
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
    let pid = if pid == 0 { proc::current_pid() } else { proc::ns::real(pid) };
    let Some(c) = proc::PROCS.lock().get(&pid).map(|p| p.cred) else { return ESRCH };
    for w in 0..words {
        let part = |v: u64| (v >> (32 * w)) as u32;
        if let Err(e) = put(data + 12 * w as u64, [part(c.eff), part(c.perm), part(c.inh)]) { return e; }
    }
    0
}

fn sys_capset(hdr: u64, data: u64) -> i64 {
    let (words, pid) = match cap_header(hdr) { Ok(x) => x, Err(e) => return e };
    if pid != 0 && proc::ns::real(pid) != proc::current_pid() { return EPERM; }
    let mut v = [0u64; 3];
    for w in 0..words {
        let d: [u32; 3] = match get(data + 12 * w as u64) { Ok(d) => d, Err(e) => return e };
        for i in 0..3 { v[i] |= (d[i] as u64) << (32 * w); }
    }
    proc::with_current(|p| cred::capset(p, v[0], v[1], v[2]))
}

// ------------------------------------------------------------ identity

fn sys_unshare(flags: u64) -> i64 {
    if flags & proc::ns::NEWTIME != 0 { return EINVAL; }
    let flags = if flags & proc::ns::NEWTIME_USER != 0 { flags & !proc::ns::NEWTIME_USER | proc::ns::NEWTIME } else { flags };
    // CLONE_THREAD, CLONE_SIGHAND, CLONE_VM: nothing to do for one thread;
    // CLONE_FS: this thread gets a working directory of its own
    const SAME: u64 = proc::CLONE_THREAD | proc::CLONE_SIGHAND | proc::CLONE_VM;
    if flags & !(SAME | proc::CLONE_FS | proc::CLONE_FILES | proc::CLONE_NEWNS | proc::CLONE_NEWUSER | proc::ns::ALL) != 0 { return EINVAL; }
    if flags & (SAME | proc::CLONE_NEWUSER) != 0 {
        let g = proc::PROCS.lock();
        let t = g.get(&proc::current_pid()).map_or(0, |p| p.tgid);
        if g.values().filter(|p| p.tgid == t && !matches!(p.state, State::Zombie(_))).count() > 1 { return EINVAL; }
    }
    if flags & (proc::CLONE_NEWNS | proc::CLONE_NEWUSER | proc::ns::ALL) != 0 {
        match proc::new_namespaces(flags) { Ok(s) => proc::with_current(|p| s.enter(p)), Err(e) => return e }
    }
    if flags & (proc::CLONE_FS | proc::CLONE_NEWNS | proc::CLONE_NEWUSER) != 0 { proc::with_current(|p| proc::own_fs(p)); }
    if flags & proc::CLONE_FILES != 0 {
        // (more than a table may have by now)
        let most = crate::sysctl::knobs::NR_OPEN.get() as usize;
        if proc::with_current(|p| p.files.clone()).lock().fds.iter().rposition(|f| f.is_some()).is_some_and(|i| i >= most) { return EMFILE; }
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
    if (pgid as i32) < 0 { return EINVAL; }
    let (me, sid) = proc::with_current(|p| (p.tgid, p.sid));
    let target = if pid == 0 { me } else { pid };
    let pgid = if pgid == 0 { target } else { pgid };
    let mut procs = proc::PROCS.lock();
    let Some(p) = procs.get(&target) else { return ESRCH };
    if !p.is_leader() || p.tgid != me && p.ppid != me { return ESRCH; }
    if p.tgid != me && p.sid == sid && p.execed { return EACCES; }
    // not out of its session, and not the leader of one
    if p.sid != sid || p.sid == target && p.pgid != pgid { return EPERM; }
    if pgid != target && !procs.values().any(|q| q.pgid == pgid && q.sid == sid) { return EPERM; }
    for p in procs.values_mut().filter(|p| p.tgid == target) { p.pgid = pgid; }
    0
}

fn sys_setsid() -> i64 {
    let mut procs = proc::PROCS.lock();
    let Some((me, pgid, sid)) = procs.get(&proc::current_pid()).map(|p| (p.tgid, p.pgid, p.sid)) else { return ESRCH };
    if pgid == me && sid == me && me != 1 { return EPERM; }
    for p in procs.values_mut().filter(|p| p.tgid == me) { p.sid = me; p.pgid = me; }
    me as i64
}

fn sys_getpgid(pid: u32) -> i64 {
    if pid == 0 { return proc::with_current(|p| p.pgid) as i64; }
    proc::PROCS.lock().get(&pid).filter(|p| !proc::no_more(p)).map(|p| p.pgid as i64).unwrap_or(ESRCH)
}

fn sys_getsid(pid: u32) -> i64 {
    if pid == 0 { return proc::with_current(|p| p.sid) as i64; }
    proc::PROCS.lock().get(&pid).filter(|p| !proc::no_more(p)).map(|p| p.sid as i64).unwrap_or(ESRCH)
}

// ------------------------------------------------------------ process lifecycle

fn sys_clone(tf: &mut TrapFrame, flags: u64, stack: u64, ptid: u64, ctid: u64, tls: u64) -> i64 {
    // the child's FS base, as arch_prctl (WRMSR faults on a non-canonical one)
    if flags & proc::CLONE_SETTLS != 0 && tls >= USER_TOP { return EPERM; }
    // CLONE_PIDFD: `ptid` gets a descriptor of the child
    const PIDFD: u64 = 0x1000;
    if flags & PIDFD != 0 && flags & (proc::CLONE_PARENT_SETTID | proc::CLONE_THREAD) != 0 { return EINVAL; }
    if flags & PIDFD != 0 { if let Err(e) = check(ptid, 4, true) { return e; } }
    clone_with(tf, flags & !PIDFD, stack, ptid, ctid, tls, if flags & PIDFD != 0 { ptid } else { 0 })
}

/// `pidfd`: where a descriptor of the child goes (0: nowhere).
pub(super) fn clone_with(tf: &mut TrapFrame, flags: u64, stack: u64, ptid: u64, ctid: u64, tls: u64, pidfd: u64) -> i64 {
    if flags & proc::CLONE_SETTLS != 0 && tls >= USER_TOP { return EPERM; }
    if pidfd != 0 && flags & proc::CLONE_THREAD != 0 { return EINVAL; }
    let r = proc::clone(tf, flags, stack, ptid, ctid, tls);
    if flags & proc::CLONE_THREAD == 0 { born(r); }
    if r > 0 && pidfd != 0 { let _ = put(pidfd, super::pidfd::open(r as u32, false) as i32); }
    if r > 0 && flags & proc::CLONE_VFORK != 0 {
        // parent sleeps until the child execs or exits (no syscall restart)
        tf.set_ret(proc::ns::show(r as u32) as u64);
        proc::with_current(|p| p.state = crate::proc::State::Blocked(Block::Vfork(r as u32)));
        crate::ptrace::cloned(r as u32, flags);
    }
    r
}

fn sys_wait4(tf: &mut TrapFrame, pid: i64, status: u64, options: u64, usage: u64) -> i64 {
    // WNOHANG, WUNTRACED, WCONTINUED, __WNOTHREAD, __WALL, __WCLONE
    if options & !0xE000_000B != 0 { return EINVAL; }
    if pid == i32::MIN as i64 { return ESRCH; }
    let opts = options as u32 & (proc::WSTOPPED | proc::WCONTINUED) | proc::WEXITED;
    match proc::try_wait(pid, opts) {
        Ok(Some(w)) => {
            if status != 0 { if let Err(e) = put(status, w.status) { return e; } }
            if usage != 0 { if let Err(e) = put(usage, rusage(w.us, &w.used)) { return e; } }
            w.pid as i64
        }
        Ok(None) => {
            if options as u32 & proc::WNOHANG != 0 { return 0; }
            proc::block_current(tf, Block::Child(pid, opts));
            0
        }
        Err(e) => e,
    }
}

fn sys_waitid(tf: &mut TrapFrame, idtype: u32, id: u32, info: u64, options: u32, usage: u64) -> i64 {
    let opts = options & (proc::WSTOPPED | proc::WEXITED | proc::WCONTINUED);
    if opts == 0 { return EINVAL; }
    let mut hang = options & proc::WNOHANG == 0;
    let target: i64 = match idtype {
        0 => -1,
        1 if id > 0 => id as i64,
        2 => if id == 0 { 0 } else { -(id as i64) },
        // P_PIDFD
        3 => match get_fd(id as u64).and_then(|f| super::pidfd::of(&f)) { Ok((pid, nonblock)) => { hang &= !nonblock; pid as i64 } Err(e) => return e },
        _ => return EINVAL,
    };
    match proc::try_wait(target, opts | options & proc::WNOWAIT) {
        Ok(Some(w)) => {
            if info != 0 {
                let mut i = signal::Info::child(signal::SIGCHLD, w.pid, w.uid, w.status, w.us / 1000);
                i.f[2] = 0;
                if let Err(e) = put_bytes(info, &i.bytes()) { return e; }
            }
            if usage != 0 { if let Err(e) = put(usage, rusage(w.us, &w.used)) { return e; } }
            0
        }
        Ok(None) => {
            if !hang {
                if idtype == 3 && options & proc::WNOHANG == 0 { return EAGAIN; }
                if info != 0 { let _ = put_bytes(info, &[0u8; 128]); }
                return 0;
            }
            proc::block_current(tf, Block::Child(target, opts));
            0
        }
        Err(e) => e,
    }
}

/// The contents of a file to execute. `calm`: the caller holds nothing.
fn program(at: &At, calm: bool) -> Result<elf::Prog, i64> {
    let node = at.node()?;
    let (uid, gid) = creds();
    if node.is_dir() || at.flags() & mount::NOEXEC != 0 || !vfs::access(&node, uid, gid, 1) { return Err(EACCES); }
    crate::landlock::file(at, crate::landlock::EXECUTE | crate::landlock::READ_FILE)?;
    if calm {
        crate::fs::diskroot::bring(&node);
        let o = match &node.inner.lock().kind { vfs::Kind::Shm(o) => Some(o.clone()), _ => None };
        if let Some(o) = o { o.bring(0, true); }
    }
    elf::Prog::of(&node, &at.path)
}

/// The ids a program's set-user-id and set-group-id bits give it, if they
/// count: not after PR_SET_NO_NEW_PRIVS, on a nosuid mount or one of another
/// namespace, nor for ids that do not exist in the user namespace.
fn set_ids(at: &At, node: &vfs::Node) -> (Option<u32>, Option<u32>) {
    let (mode, uid, gid) = { let g = node.inner.lock(); (g.mode, g.uid, g.gid) };
    // (set-group-id without group execute marked mandatory locking)
    let (su, sg) = (mode & 0o4000 != 0, mode & 0o2010 == 0o2010);
    if !su && !sg { return (None, None); }
    let nosuid = at.flags() & mount::NOSUID != 0;
    let ok = !nosuid && at.in_own_ns() && proc::with_current(|p| !p.cred.no_new_privs && (p.userns.is_none() || p.inode_mapped(uid, gid)));
    if ok { (su.then_some(uid), sg.then_some(gid)) } else { (None, None) }
}

/// The capabilities the file gives, under the same conditions.
fn file_caps(at: &At, node: &Arc<vfs::Node>) -> Option<cred::FileCaps> {
    vfs::ensure_xattrs(node);
    let v = node.inner.lock().xattrs.iter().find(|x| x.0 == "security.capability").map(|x| x.1.clone())?;
    let nosuid = at.flags() & mount::NOSUID != 0;
    if nosuid || !at.in_own_ns() { return None; }
    proc::with_current(|p| if p.cred.no_new_privs { None } else { cred::FileCaps::of(p, &v) })
}

fn sys_execve(tf: &mut TrapFrame, dirfd: i64, p: u64, argv: u64, envp: u64, flags: u64) -> i64 {
    // (AT_EXECVE_CHECK: only whether it could be started)
    if flags & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH | 0x10000) != 0 { return EINVAL; }
    let s = match ustr(p) { Ok(s) => s, Err(e) => return e };
    let mut at = match if s.is_empty() && flags & AT_EMPTY_PATH != 0 { get_fd_path(dirfd as u64).and_then(|f| super::path::at_fd(&f)) }
        else if s.is_empty() { Err(ENOENT) } else { resolve_at(dirfd, &s, flags & AT_SYMLINK_NOFOLLOW == 0) } { Ok(a) => a, Err(e) => return e };
    if flags & AT_SYMLINK_NOFOLLOW != 0 && at.node().is_ok_and(|n| matches!(n.inner.lock().kind, vfs::Kind::Symlink(_))) { return -40; }
    let mut args = match ustr_array(argv) { Ok(a) => a, Err(e) => return e };
    let env = match ustr_array(envp) { Ok(a) => a, Err(e) => return e };
    if args.is_empty() { args.push(at.virt.clone()); }
    let prog;
    let mut depth = 0;
    loop {
        let file = match program(&at, true) { Ok(d) => d, Err(e) => return e };
        if flags & 0x10000 != 0 { return 0; }
        let data = &file.head;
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
        if let Some((interp, argv0)) = crate::binfmt::find(&at.virt, data) {
            if depth >= 4 { return -40; }
            let mut nargs = vec![interp.clone(), at.virt.clone()];
            if argv0 { nargs.push(args[0].clone()); }
            nargs.extend(args.iter().skip(1).cloned());
            args = nargs;
            at = match resolve_at(AT_FDCWD, &interp, true) { Ok(x) => x, Err(e) => return e };
            depth += 1;
            continue;
        }
        prog = file;
        break;
    }
    if !elf::is_elf(&prog.head) { return ENOEXEC; }
    if let Ok(n) = at.node() {
        use crate::fs::notify;
        let from = at.entry().ok().map(|e| e.0);
        if notify::wanted(notify::PERM | notify::OPEN | notify::OPEN_EXEC | notify::ACCESS | notify::CLOSE_NOWRITE, &n, from.as_ref()) {
            if let Some(r) = super::fs::asked(tf, &at, &n, notify::OPEN_PERM | notify::EXEC_PERM) { return r; }
            for m in [notify::OPEN | notify::OPEN_EXEC, notify::ACCESS, notify::CLOSE_NOWRITE] { notify::file(m, notify::What { node: &n, from: from.as_ref(), path: &at.path, mnt: at.mnt() }); }
        }
    }
    // (what is being written does not run: ETXTBSY)
    if at.node().is_ok_and(|n| n.open[0].load(core::sync::atomic::Ordering::Relaxed) != 0) { return -26; }
    let Some(space) = AddressSpace::new() else { return ENOMEM };
    // (of the interpreter, for a script)
    let ((setuid, setgid), caps) = match at.node() { Ok(n) => (set_ids(&at, &n), file_caps(&at, &n)), Err(e) => return e };
    if caps.is_some_and(|c| proc::with_current(|p| c.for_task(p).is_none())) { return EPERM; }
    // nobody gets more rights while somebody without them holds the strings
    let (setuid, setgid, caps) = {
        let g = proc::PROCS.lock();
        let by = g.get(&proc::current_pid()).map_or(0, crate::ptrace::tracer);
        if by != 0 && g.get(&by).is_none_or(|t| !t.capable(cred::CAP_SYS_PTRACE)) { (None, None, None) } else { (setuid, setgid, caps) }
    };
    let virt = at.virt.clone();
    let cr = {
        let (ruid, rgid, uid, gid) = proc::with_current(|p| (p.ruid, p.rgid, setuid.unwrap_or(p.uid), setgid.unwrap_or(p.gid)));
        let ((vr, vrg), (ve, veg)) = (cred::view_ids(ruid, rgid), cred::view_ids(uid, gid));
        elf::Creds { uid: vr, euid: ve, gid: vrg, egid: veg, secure: uid != ruid || gid != rgid || caps.is_some() && uid != 0 }
    };
    let img = match elf::load(&space, &prog, &args, &env, &virt, &cr, &|ip| resolve_at(AT_FDCWD, ip, true).and_then(|a| program(&a, false))) { Ok(i) => i, Err(e) => return e };
    drop(prog);
    let name = String::from(virt.rsplit('/').next().unwrap_or(&virt));
    // /proc/self/exe is the file itself, symlinks resolved, as on Linux
    // (musl and glibc expand $ORIGIN from it: /usr/bin/java -> .../jvm/.../bin/java)
    let exe_in = at.loc();
    let exe = at.settled();
    let exe_at = at.pos();
    // (the locks it held in the old memory, before that is gone)
    proc::leave_memory();
    // de-thread: other threads of the group die, and this one gets the
    // process's number if it was not the first
    let was = proc::current_pid();
    let pid = {
        let mut procs = proc::PROCS.lock();
        let pid = proc::lead(&mut procs, proc::current_pid());
        let tgid = pid;
        let others: Vec<u32> = procs.values().filter(|p| p.tgid == tgid && p.pid != pid).map(|p| p.pid).collect();
        for o in others { if let Some(p) = procs.get_mut(&o) { p.autoreap = true; proc::runq::died(); } proc::exit_locked(&mut procs, o, 0); }
        pid
    };
    let (old_space, closed) = proc::with_current(|pr| {
        space.activate();
        pr.name = name;
        pr.exe = exe;
        pr.exe_at = exe_at;
        pr.exe_in = exe_in;
        pr.cmdline = args.clone();
        pr.args_at = img.args;
        pr.aux_at = img.aux;
        cred::exec(pr, setuid, setgid, caps);
        pr.fs_base = 0;
        pr.clear_tid = 0;
        pr.robust = 0;
        pr.sud = None;
        pr.c32 = proc::Compat { on: img.compat, glibc: img.glibc, ..Default::default() };
        pr.sig.exec_reset();
        pr.execed = true;
        pr.keys.exec();
        pr.no_tsc = false;
        if pr.spec & crate::arch::spec::BYPASS_UNTIL_EXEC != 0 { pr.spec &= !(crate::arch::spec::BYPASS_UNTIL_EXEC | crate::arch::spec::NO_BYPASS); }
        super::uring::leave(pr, false);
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
    timers::forget(tgid, true);
    proc::fxrstor_from(&proc::fresh_fpu());
    proc::exec_fs();
    proc::vfork_release(pid);
    crate::ptrace::execed(was);
    *tf = TrapFrame { vector: tf.vector, ..TrapFrame::user(img.entry, img.rsp, img.compat) };
    tf.set_arg(0);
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

/// FreeTNU 506: write the running system (+ overlay dir) as a root image to a
/// block device. With a passphrase the partition is encrypted first; it stays
/// open as /dev/mapper/newroot.
fn sys_persist_install(dev: u64, overlay: u64, pass: u64) -> i64 {
    if !is_root() { return EPERM; }
    let dev = match ustr(dev) { Ok(s) => s, Err(e) => return e };
    let ov = if overlay == 0 { None } else { match ustr(overlay) { Ok(s) => Some(s), Err(e) => return e } };
    let Some(mut b) = crate::drivers::block::find(&dev) else { return -19 };
    if pass != 0 {
        let p = match ustr(pass) { Ok(s) => crate::drivers::block::luks::Secret(String::from(s).into_bytes()), Err(e) => return e };
        if p.0.is_empty() || p.0.len() > 512 { return EINVAL; }
        if crate::fs::volume::in_use(b) || crate::drivers::block::dm::holds(b) { return -16; }
        b = match crate::drivers::block::luks::format(b, &p.0, "newroot") { Ok(b) => b, Err(e) => { crate::klog!("luks: {}: {}", dev, e); return -5; } };
    }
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
