//! seccomp: classic BPF programs that decide about every system call of a
//! task (browsers, Wine, service managers). A filter can only be added, and
//! children and new programs keep it.
use crate::proc::{self, signal, State};
use crate::syscall::*;
use alloc::sync::Arc;
use alloc::vec::Vec;

#[derive(Clone, Copy)]
#[repr(C)]
struct Insn { code: u16, jt: u8, jf: u8, k: u32 }

pub struct Filter { prog: Vec<Insn>, prev: Option<Arc<Filter>>, depth: u32, /// SECCOMP_FILTER_FLAG_LOG
    log: bool, /// SECCOMP_MODE_STRICT
    strict: bool }

/// Syscall User Dispatch (prctl PR_SET_SYSCALL_USER_DISPATCH): per-thread
/// interception of syscalls outside `[offset, offset + len)` when `*selector`
/// is blocked (or `selector == 0`). Cleared on fork/clone and execve.
#[derive(Clone, Copy)]
pub struct Sud { pub offset: u64, pub len: u64, pub selector: u64 }

#[cfg(target_arch = "x86_64")]
pub const ARCH_64: u32 = 0xC000_003E;
#[cfg(target_arch = "aarch64")]
pub const ARCH_64: u32 = 0xC000_00B7;
/// read, write, exit and the return from a handler: all of the strict mode
#[cfg(target_arch = "x86_64")]
const STRICT: [u32; 4] = [0, 1, 60, 15];
#[cfg(target_arch = "aarch64")]
const STRICT: [u32; 4] = [63, 64, 93, 139];
pub const ARCH_32: u32 = 0x4000_0003;
/// as many filters on one task (each is run at every call)
const MAX_DEPTH: u32 = 128;

const KILL_PROCESS: u32 = 0x8000_0000;
const KILL_THREAD: u32 = 0;
const TRAP: u32 = 0x0003_0000;
const ERRNO: u32 = 0x0005_0000;
const TRACE: u32 = 0x7ff0_0000;
const LOG: u32 = 0x7ffc_0000;
const ALLOW: u32 = 0x7fff_0000;
const ACTION: u32 = 0xffff_0000;

/// What the program looks at: struct seccomp_data, in 32-bit words.
type Data = [u32; 16];

fn valid(p: &[Insn]) -> bool {
    let n = p.len();
    if n == 0 || n > 4096 || p[n - 1].code & 7 != 6 { return false; }
    p.iter().enumerate().all(|(i, x)| match x.code {
        // the call's data, a constant, its length, a scratch cell
        0x20 => x.k < 64 && x.k & 3 == 0,
        0x00 | 0x01 | 0x80 | 0x81 => true,
        0x60 | 0x61 | 0x02 | 0x03 => x.k < 16,
        0x04 | 0x14 | 0x24 | 0x44 | 0x54 | 0xa4 | 0x0c | 0x1c | 0x2c | 0x3c | 0x4c | 0x5c | 0x6c | 0x7c | 0xac | 0x84 => true,
        0x34 => x.k != 0,
        0x64 | 0x74 => x.k < 32,
        0x05 => (x.k as usize) < n - i - 1,
        0x15 | 0x25 | 0x35 | 0x45 | 0x1d | 0x2d | 0x3d | 0x4d => (x.jt.max(x.jf) as usize) < n - i - 1,
        0x06 | 0x16 | 0x07 | 0x87 => true,
        _ => false,
    })
}

fn run(p: &[Insn], d: &Data) -> u32 {
    let (mut a, mut x, mut m) = (0u32, 0u32, [0u32; 16]);
    let mut pc = 0;
    // (jumps only go forward, and the last instruction returns)
    while let Some(i) = p.get(pc) {
        pc += 1;
        let k = i.k;
        let jump = |c: bool| if c { i.jt as usize } else { i.jf as usize };
        match i.code {
            0x20 => a = d[(k / 4) as usize & 15],
            0x00 => a = k,
            0x01 => x = k,
            0x80 => a = 64,
            0x81 => x = 64,
            0x60 => a = m[k as usize & 15],
            0x61 => x = m[k as usize & 15],
            0x02 => m[k as usize & 15] = a,
            0x03 => m[k as usize & 15] = x,
            0x04 => a = a.wrapping_add(k), 0x0c => a = a.wrapping_add(x),
            0x14 => a = a.wrapping_sub(k), 0x1c => a = a.wrapping_sub(x),
            0x24 => a = a.wrapping_mul(k), 0x2c => a = a.wrapping_mul(x),
            0x34 => a = a.checked_div(k).unwrap_or(0),
            0x3c => match a.checked_div(x) { Some(v) => a = v, None => return KILL_THREAD },
            0x44 => a |= k, 0x4c => a |= x,
            0x54 => a &= k, 0x5c => a &= x,
            0xa4 => a ^= k, 0xac => a ^= x,
            0x64 => a = a.checked_shl(k).unwrap_or(0), 0x6c => a = a.checked_shl(x).unwrap_or(0),
            0x74 => a = a.checked_shr(k).unwrap_or(0), 0x7c => a = a.checked_shr(x).unwrap_or(0),
            0x84 => a = a.wrapping_neg(),
            0x05 => pc += k as usize,
            0x15 => pc += jump(a == k), 0x1d => pc += jump(a == x),
            0x25 => pc += jump(a > k), 0x2d => pc += jump(a > x),
            0x35 => pc += jump(a >= k), 0x3d => pc += jump(a >= x),
            0x45 => pc += jump(a & k != 0), 0x4d => pc += jump(a & x != 0),
            0x06 => return k,
            0x16 => return a,
            0x07 => x = a,
            0x87 => a = x,
            _ => return KILL_PROCESS,
        }
    }
    KILL_PROCESS
}

/// The tracer is asked first: the call is made again.
pub const HOLD: i64 = i64::MIN;

/// Ask the filters of the current task about call `nr`. None: go ahead;
/// Some: it does not happen, and this is its result.
pub fn check(nr: u32, arch: u32, ip: u64, args: [u64; 6]) -> Option<i64> {
    let f = proc::with_current(|p| p.seccomp.clone())?;
    let mut d: Data = [0; 16];
    d[0] = nr; d[1] = arch; d[2] = ip as u32; d[3] = (ip >> 32) as u32;
    for (i, a) in args.iter().enumerate() { d[4 + 2 * i] = *a as u32; d[5 + 2 * i] = (*a >> 32) as u32; }
    let mut verdict = ALLOW;
    let (mut log, mut strict) = (false, false);
    let mut at = Some(&f);
    while let Some(x) = at {
        let r = if x.strict {
            let ok = if arch == ARCH_64 { STRICT.contains(&nr) } else { matches!(nr, 1 | 3 | 4 | 119 | 173) };
            if ok { ALLOW } else { KILL_THREAD }
        } else { run(&x.prog, &d) };
        // the strictest wins (as a signed number the smallest), the newest filter first
        if ((r & ACTION) as i32) < (verdict & ACTION) as i32 { verdict = r; log = x.log; strict = x.strict; }
        at = x.prev.as_ref();
    }
    let data = (verdict & 0xffff) as i32;
    let say = |what: &str| { let (n, pid) = proc::with_current(|p| (p.name.clone(), p.pid)); crate::klog!("seccomp: {}[{}]: system call {}{} {}", n, pid, nr, if arch == ARCH_32 { " (32-bit)" } else { "" }, what); };
    match verdict & ACTION {
        ALLOW => None,
        LOG => { say("logged"); None }
        ERRNO => { if log { say("refused"); } Some(-(data.min(4095) as i64)) }
        TRAP => {
            // the program's own handler deals with it; the registers stay as
            // they were: rax has the number of the call, x0 on ARM the first
            // argument (the handler does the call in our place with them)
            signal::force(signal::Info { sig: signal::SIGSYS, errno: data, code: 1, f: [ip, nr as u64 | (arch as u64) << 32, 0, 0] });
            Some(if cfg!(target_arch = "aarch64") { args[0] as i64 } else { nr as i64 })
        }
        TRACE => match crate::ptrace::filtered(data as u32) { Some(true) => Some(HOLD), Some(false) => None, None => Some(ENOSYS) },
        a => {
            say("not allowed: killed");
            let (pid, tgid) = proc::with_current(|p| (p.pid, p.tgid));
            let alone = proc::PROCS.lock().values().filter(|p| p.tgid == tgid && !matches!(p.state, State::Zombie(_))).count() == 1;
            // (the strict mode kills like kill -9)
            let dumped = !strict && (a != KILL_THREAD || alone) && proc::coredump::dump(&signal::Info { sig: signal::SIGSYS, errno: data, code: 1, f: [ip, nr as u64 | (arch as u64) << 32, 0, 0] });
            let status = if strict { signal::SIGKILL as i32 } else { signal::SIGSYS as i32 | (dumped as i32) << 7 };
            let mut procs = proc::PROCS.lock();
            if a == KILL_THREAD && !alone && pid != tgid { proc::exit_locked(&mut procs, pid, status); } else { proc::exit_group_locked(&mut procs, tgid, status); }
            Some(0)
        }
    }
}

/// seccomp(2), and prctl(PR_SET_SECCOMP) in its terms. `narrow`: the
/// structure of a 32-bit program.
pub fn sys_seccomp(op: u32, flags: u64, arg: u64, narrow: bool) -> i64 {
    match op {
        0 => {
            if flags != 0 || arg != 0 { return EINVAL; }
            if proc::with_current(|p| p.seccomp.is_some()) { return EINVAL; }
            proc::with_current(|p| p.seccomp = Some(Arc::new(Filter { prog: Vec::new(), prev: None, depth: 1, log: false, strict: true })));
            0
        }
        1 => {
            // TSYNC, LOG, SPEC_ALLOW, TSYNC_ESRCH; no listener
            if flags & !0b10111 != 0 { return EINVAL; }
            let (n, at) = if narrow { match get::<[u32; 2]>(arg) { Ok(v) => (v[0] & 0xffff, v[1] as u64), Err(e) => return e } }
                else { match get::<[u64; 2]>(arg) { Ok(v) => (v[0] as u32 & 0xffff, v[1]), Err(e) => return e } };
            if n == 0 || n > 4096 { return EINVAL; }
            // (only now: browsers ask with no filter at all whether there are
            // filters, before they give up new rights, and expect EFAULT; at any
            // other answer they go without their sandbox)
            if !proc::with_current(|p| p.cred.no_new_privs || p.cred.has(proc::cred::CAP_SYS_ADMIN)) { return EACCES; }
            let prog: Vec<Insn> = match uslice(at, n as usize * 8) { Ok(b) => b.chunks_exact(8).map(|c| Insn { code: u16::from_le_bytes([c[0], c[1]]), jt: c[2], jf: c[3], k: u32::from_le_bytes([c[4], c[5], c[6], c[7]]) }).collect(), Err(e) => return e };
            if !valid(&prog) { return EINVAL; }
            let prev = proc::with_current(|p| p.seccomp.clone());
            let depth = prev.as_ref().map_or(0, |f| f.depth) + 1;
            if depth > MAX_DEPTH { return ENOMEM; }
            let new = Arc::new(Filter { prog, prev: prev.clone(), depth, log: flags & 2 != 0, strict: false });
            if flags & 1 == 0 { proc::with_current(|p| p.seccomp = Some(new)); return 0; }
            // every thread, if they have the same filters or fewer
            let mut procs = proc::PROCS.lock();
            let me = proc::current_pid();
            let Some((tgid, nnp)) = procs.get(&me).map(|p| (p.tgid, p.cred.no_new_privs)) else { return ESRCH };
            let ours = |f: &Option<Arc<Filter>>| {
                let Some(f) = f else { return true };
                let mut at = prev.as_ref();
                while let Some(x) = at { if Arc::ptr_eq(x, f) { return true; } at = x.prev.as_ref(); }
                false
            };
            if let Some(q) = procs.values().find(|p| p.tgid == tgid && p.pid != me && !matches!(p.state, State::Zombie(_)) && !ours(&p.seccomp)) { return if flags & 16 != 0 { ESRCH } else { q.pid as i64 }; }
            for p in procs.values_mut().filter(|p| p.tgid == tgid) { p.seccomp = Some(new.clone()); if nnp { p.cred.no_new_privs = true; } }
            0
        }
        // is this action known?
        2 => match get::<u32>(arg) { Ok(a) if flags == 0 => if matches!(a, KILL_PROCESS | KILL_THREAD | TRAP | ERRNO | TRACE | LOG | ALLOW) { 0 } else { EOPNOTSUPP }, Ok(_) => EINVAL, Err(e) => e },
        _ => EINVAL,
    }
}

/// prctl(PR_SET_SYSCALL_USER_DISPATCH, mode, offset, len, selector).
pub fn sys_sud(mode: u64, offset: u64, len: u64, selector: u64) -> i64 {
    match mode {
        // PR_SYS_DISPATCH_OFF
        0 => {
            if offset != 0 || len != 0 || selector != 0 { return EINVAL; }
            proc::with_current(|p| p.sud = None);
            0
        }
        // PR_SYS_DISPATCH_ON
        1 => {
            if offset != 0 && offset.checked_add(len).is_none_or(|end| end <= offset) { return EINVAL; }
            if selector != 0 && !crate::mm::paging::user_range(selector, 1) { return EFAULT; }
            proc::with_current(|p| p.sud = Some(Sud { offset, len, selector }));
            0
        }
        _ => EINVAL,
    }
}

/// Check Syscall User Dispatch for the current task. None: go ahead; Some(r):
/// do not run the syscall and return `r` (after forcing SIGSYS or killing the
/// process on an invalid/unreadable selector).
pub fn check_sud(nr: u32, arch: u32, ip: u64, args: [u64; 6]) -> Option<i64> {
    let (sd, restorer) = proc::with_current(|p| (p.sud, p.sig.actions[signal::SIGSYS as usize].restorer));
    let sd = sd?;
    if ip.wrapping_sub(sd.offset) < sd.len { return None; }
    // Allow sigreturn / rt_sigreturn from the SIGSYS handler's restorer so a
    // handler can always return even when selector == 0 or restorer is outside
    // [offset, offset + len), without exempting Windows syscalls like NtClose (15).
    let is_sigret = if arch == ARCH_32 { matches!(nr, 119 | 173) }
        else if cfg!(target_arch = "aarch64") { nr == 139 }
        else { nr == 15 };
    if is_sigret && restorer != 0 && ip.wrapping_sub(restorer) <= 32 { return None; }
    if sd.selector != 0 {
        match get::<u8>(sd.selector) {
            Ok(0) => return None, // SYSCALL_DISPATCH_FILTER_ALLOW
            Ok(1) => {}           // SYSCALL_DISPATCH_FILTER_BLOCK
            _ => {
                let tgid = proc::with_current(|p| p.tgid);
                let dumped = proc::coredump::dump(&signal::Info::new(signal::SIGSEGV, signal::SI_KERNEL));
                let mut procs = proc::PROCS.lock();
                proc::exit_group_locked(&mut procs, tgid, signal::SIGSEGV as i32 | (dumped as i32) << 7);
                return Some(0);
            }
        }
    }
    // SYS_USER_DISPATCH = 2
    signal::force(signal::Info { sig: signal::SIGSYS, errno: 0, code: 2, f: [ip, nr as u64 | (arch as u64) << 32, 0, 0] });
    Some(if cfg!(target_arch = "aarch64") { args[0] as i64 } else { nr as i64 })
}
