//! i386 compatibility: system calls of 32-bit Linux programs (`int 0x80`,
//! from any code segment, or SYSCALL from compatibility mode on AMD CPUs).
//!
//! Numbers are mapped onto the native x86_64 calls. Arguments are taken from
//! ebx, ecx, edx, esi, edi, ebp; structures whose layout differs on i386
//! (timespec, stat64, iovec, msghdr, sigaction, siginfo, ...) are converted
//! through a per-thread scratch area mapped above 4 GiB, where the 32-bit
//! program itself cannot reach it. The program's registers are restored
//! after the call, except eax (the result); a call that blocks keeps them
//! all, so it restarts as on Linux.
use super::*;
use crate::arch::gdt;
use crate::mm::paging::{Backing, Vma, PROT_READ, PROT_WRITE};

const SIGCHLD: u32 = 17;

enum Ret {
    Val(i64),
    /// the task sleeps: registers are restored and the call restarts
    Blocked,
    /// a new user context (execve, sigreturn): the frame is left alone
    Replaced,
}

fn sx(v: u32) -> u64 { v as i32 as i64 as u64 }
fn zx(v: u32) -> u64 { v as u64 }

pub fn dispatch(tf: &mut TrapFrame) {
    crate::hardening::stac();
    if crate::ptrace::enter(tf) { crate::hardening::clac(); return; }
    let saved = *tf;
    // SYSCALL from compatibility mode (marked by the entry stub): ecx holds
    // the return address, so the second argument is in ebp and the sixth on
    // the user stack, as in Linux's entry_SYSCALL_compat
    let mut a = [tf.rbx as u32, tf.rcx as u32, tf.rdx as u32, tf.rsi as u32, tf.rdi as u32, tf.rbp as u32];
    if tf.error == 1 {
        a[1] = tf.rbp as u32;
        a[5] = get::<u32>(tf.rsp as u32 as u64).unwrap_or(0);
    }
    if let Some(r) = crate::seccomp::check_sud(tf.rax as u32, crate::seccomp::ARCH_32, tf.rip & 0xffff_ffff, a.map(zx)) {
        tf.rax = r as i32 as i64 as u64;
        crate::ptrace::leave();
        crate::hardening::clac();
        return;
    }
    if let Some(r) = crate::seccomp::check(tf.rax as u32, crate::seccomp::ARCH_32, tf.rip & 0xffff_ffff, a.map(zx)) {
        tf.rax = r as i32 as i64 as u64;
        crate::ptrace::leave();
        crate::hardening::clac();
        return;
    }
    let r = match call(tf, &saved, tf.rax as u32, a) { Ok(r) => r, Err(e) => Ret::Val(e) };
    match r {
        Ret::Val(v) => {
            let rip = tf.rip;
            *tf = saved;
            tf.rip = rip; // vfork returns already blocked, rip untouched
            tf.rax = v as i32 as i64 as u64;
        }
        Ret::Blocked => {
            let rip = tf.rip;
            *tf = saved;
            tf.rip = rip;
        }
        Ret::Replaced => {}
    }
    crate::ptrace::leave();
    crate::hardening::clac();
}

/// Run native system call `n`.
fn native(tf: &mut TrapFrame, saved: &TrapFrame, n: u64, a: [u64; 6]) -> Ret {
    tf.rax = n; tf.rdi = a[0]; tf.rsi = a[1]; tf.rdx = a[2]; tf.r10 = a[3]; tf.r8 = a[4]; tf.r9 = a[5];
    super::dispatch_inner(tf);
    let blocked = proc::with_current(|p| matches!(p.state, State::Blocked(_)));
    if blocked { return Ret::Blocked; }
    if tf.rip != saved.rip || tf.cs != saved.cs { return Ret::Replaced; }
    Ret::Val(tf.rax as i64)
}

/// Native call whose result is needed for a conversion afterwards.
macro_rules! nat {
    ($tf:expr, $saved:expr, $n:expr, $($a:expr),*) => {{
        let mut v = [0u64; 6];
        let args = [$($a as u64),*];
        v[..args.len()].copy_from_slice(&args);
        match native($tf, $saved, $n, v) { Ret::Val(r) => r, other => return Ok(other) }
    }};
}

// ------------------------------------------------------------ scratch area

/// Bump allocator in this thread's scratch area (user memory above 4 GiB).
struct Scratch { base: u64, off: u64 }

const SCRATCH_LEN: u64 = 1 << 20;

impl Scratch {
    fn new() -> Result<Self, i64> {
        let s = proc::with_current(|p| p.c32.scratch);
        if s != 0 { return Ok(Scratch { base: s, off: 0 }); }
        let sp = proc::current_space().ok_or(EFAULT)?;
        let a = sp.find_free_in(SCRATCH_LEN, 0x1_0000_0000, crate::mm::paging::MMAP_TOP).ok_or(ENOMEM)?;
        sp.add_vma(Vma { start: a, end: a + SCRATCH_LEN, prot: PROT_READ | PROT_WRITE, backing: Backing::Anon, name: "compat", marks: 0 });
        proc::with_current(|p| p.c32.scratch = a);
        Ok(Scratch { base: a, off: 0 })
    }
    fn alloc(&mut self, n: u64) -> Result<u64, i64> {
        let a = self.base + self.off;
        self.off = (self.off + n + 15) & !15;
        if self.off > SCRATCH_LEN { return Err(E2BIG); }
        Ok(a)
    }
    /// A native copy of `b`.
    fn bytes(&mut self, b: &[u8]) -> Result<u64, i64> { let a = self.alloc(b.len() as u64)?; put_bytes(a, b)?; Ok(a) }
}

/// Free the scratch area of an exiting thread (the address space lives on).
fn drop_scratch() {
    let s = proc::with_current(|p| core::mem::replace(&mut p.c32.scratch, 0));
    if s != 0 { if let Some(sp) = proc::current_space() { sp.munmap(s, s + SCRATCH_LEN); } }
}

// ------------------------------------------------------------ conversions

fn rd32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn rd64(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }
fn wr32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
fn wr64(b: &mut [u8], o: usize, v: u64) { b[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
fn wr16(b: &mut [u8], o: usize, v: u16) { b[o..o + 2].copy_from_slice(&v.to_le_bytes()); }

/// struct timespec/timeval (two 32-bit longs) -> native copy; 0 stays 0.
fn tv_in(sc: &mut Scratch, p: u32) -> Result<u64, i64> {
    if p == 0 { return Ok(0); }
    let t: [i32; 2] = get(zx(p))?;
    let a = sc.alloc(16)?;
    put(a, [t[0] as i64, t[1] as i64])?;
    Ok(a)
}

/// `n` consecutive timespecs/timevals.
fn tvs_in(sc: &mut Scratch, p: u32, n: usize) -> Result<u64, i64> {
    if p == 0 { return Ok(0); }
    let a = sc.alloc(16 * n as u64)?;
    for i in 0..n {
        let t: [i32; 2] = get(zx(p) + 8 * i as u64)?;
        put(a + 16 * i as u64, [t[0] as i64, t[1] as i64])?;
    }
    Ok(a)
}

fn tvs_out(native: u64, p: u32, n: usize) -> Result<(), i64> {
    if p == 0 || native == 0 { return Ok(()); }
    for i in 0..n {
        let t: [i64; 2] = get(native + 16 * i as u64)?;
        put(zx(p) + 8 * i as u64, [t[0] as i32, t[1] as i32])?;
    }
    Ok(())
}

/// Native struct stat -> i386 struct stat64 (96 bytes, packed).
fn stat64_out(native: u64, p: u32) -> Result<(), i64> {
    let s: [u8; 144] = get(native)?;
    let mut o = [0u8; 96];
    wr64(&mut o, 0, rd64(&s, 0));
    wr32(&mut o, 12, rd64(&s, 8) as u32);
    wr32(&mut o, 16, rd32(&s, 24));
    wr32(&mut o, 20, rd64(&s, 16) as u32);
    wr32(&mut o, 24, rd32(&s, 28));
    wr32(&mut o, 28, rd32(&s, 32));
    wr64(&mut o, 32, rd64(&s, 40));
    wr64(&mut o, 44, rd64(&s, 48));
    wr32(&mut o, 52, rd64(&s, 56) as u32);
    wr64(&mut o, 56, rd64(&s, 64));
    for (i, off) in [72usize, 80, 88, 96, 104, 112].iter().enumerate() { wr32(&mut o, 64 + 4 * i, rd64(&s, *off) as u32); }
    wr64(&mut o, 88, rd64(&s, 8));
    put_bytes(zx(p), &o)
}

/// Native struct stat -> the old i386 struct stat (64 bytes).
fn stat_old_out(native: u64, p: u32) -> Result<(), i64> {
    let s: [u8; 144] = get(native)?;
    let size = rd64(&s, 48);
    if size > 0x7fff_ffff || rd64(&s, 8) > 0xffff_ffff { return Err(-75); } // EOVERFLOW
    let mut o = [0u8; 64];
    wr32(&mut o, 0, rd64(&s, 0) as u32);
    wr32(&mut o, 4, rd64(&s, 8) as u32);
    wr16(&mut o, 8, rd32(&s, 24) as u16);
    wr16(&mut o, 10, rd64(&s, 16) as u16);
    wr16(&mut o, 12, rd32(&s, 28) as u16);
    wr16(&mut o, 14, rd32(&s, 32) as u16);
    wr32(&mut o, 16, rd64(&s, 40) as u32);
    wr32(&mut o, 20, size as u32);
    wr32(&mut o, 24, rd64(&s, 56) as u32);
    wr32(&mut o, 28, rd64(&s, 64) as u32);
    for (i, off) in [72usize, 80, 88, 96, 104, 112].iter().enumerate() { wr32(&mut o, 32 + 4 * i, rd64(&s, *off) as u32); }
    put_bytes(zx(p), &o)
}

/// Native struct statfs (120 bytes) -> i386 statfs (64) or statfs64 (84).
fn statfs_out(native: u64, p: u32, wide: bool) -> Result<(), i64> {
    let s: [u8; 120] = get(native)?;
    let mut o = [0u8; 84];
    wr32(&mut o, 0, rd64(&s, 0) as u32);
    wr32(&mut o, 4, rd64(&s, 8) as u32);
    let mut off = 8;
    for i in 0..5 {
        let v = rd64(&s, 16 + 8 * i);
        if wide { wr64(&mut o, off, v); off += 8; } else { wr32(&mut o, off, v.min(0xffff_ffff) as u32); off += 4; }
    }
    o[off..off + 8].copy_from_slice(&s[56..64]); // f_fsid
    off += 8;
    for i in 0..3 { wr32(&mut o, off, rd64(&s, 64 + 8 * i) as u32); off += 4; } // namelen, frsize, flags
    let len = if wide { 84 } else { 64 };
    put_bytes(zx(p), &o[..len])
}

/// Native siginfo -> i386 siginfo (the union starts at 12, not 16).
pub fn siginfo32(s: &[u8; 128]) -> [u8; 128] {
    let mut o = [0u8; 128];
    o[..12].copy_from_slice(&s[..12]);
    let signo = rd32(s, 0);
    let code = rd32(s, 8) as i32;
    if signo == SIGCHLD {
        o[12..24].copy_from_slice(&s[16..28]); // pid, uid, status
        wr32(&mut o, 24, rd64(s, 32) as u32);
        wr32(&mut o, 28, rd64(s, 40) as u32);
    } else if matches!(signo, 4 | 7 | 8 | 11) && code > 0 {
        wr32(&mut o, 12, rd64(s, 16) as u32); // si_addr
    } else if signo == 31 && code > 0 {
        wr32(&mut o, 12, rd64(s, 16) as u32); // address of the call, its number, the architecture
        o[16..24].copy_from_slice(&s[24..32]);
    } else {
        o[12..24].copy_from_slice(&s[16..28]); // pid/tid, uid/overrun, sigval
    }
    o
}

fn siginfo_out(native: u64, p: u32) -> Result<(), i64> {
    if p == 0 { return Ok(()); }
    let s: [u8; 128] = get(native)?;
    put_bytes(zx(p), &siginfo32(&s))
}

fn rusage_out(native: u64, p: u32) -> Result<(), i64> {
    if p == 0 { return Ok(()); }
    let r: [i64; 18] = get(native)?;
    let mut o = [0i32; 18];
    for i in 0..18 { o[i] = r[i] as i32; }
    put(zx(p), o)
}

/// What sigqueue(3) sends: signal, errno, code, pid, uid, value.
fn siginfo_in(sc: &mut Scratch, p: u32) -> Result<u64, i64> {
    let s: [u8; 128] = get(zx(p))?;
    let mut b = [0u8; 128];
    b[..12].copy_from_slice(&s[..12]);
    b[16..28].copy_from_slice(&s[12..24]);
    sc.bytes(&b)
}

/// struct sigevent: value, signal, how, thread.
fn sigevent_in(sc: &mut Scratch, p: u32) -> Result<u64, i64> {
    if p == 0 { return Ok(0); }
    let e: [u32; 4] = get(zx(p))?;
    let mut b = [0u8; 64];
    wr32(&mut b, 0, e[0]); wr32(&mut b, 8, e[1]); wr32(&mut b, 12, e[2]); wr32(&mut b, 16, e[3]);
    sc.bytes(&b)
}

/// struct iovec[n] (32-bit) -> native.
fn iov_in(sc: &mut Scratch, p: u32, n: u32) -> Result<u64, i64> {
    if n > 1024 { return Err(EINVAL); }
    let a = sc.alloc(16 * n as u64)?;
    for i in 0..n as u64 {
        let v: [u32; 2] = get(zx(p) + 8 * i)?;
        put(a + 16 * i, [v[0] as u64, v[1] as u64])?;
    }
    Ok(a)
}

/// i386 struct sigaction (handler, flags, restorer, mask) -> native.
fn sigaction_in(sc: &mut Scratch, p: u32) -> Result<u64, i64> {
    if p == 0 { return Ok(0); }
    let v: [u32; 5] = get(zx(p))?;
    let a = sc.alloc(32)?;
    put(a, [v[0] as u64, v[1] as u64, v[2] as u64, v[3] as u64 | (v[4] as u64) << 32])?;
    Ok(a)
}

fn sigaction_out(native: u64, p: u32) -> Result<(), i64> {
    if p == 0 { return Ok(()); }
    let v: [u64; 4] = get(native)?;
    put(zx(p), [v[0] as u32, v[1] as u32, v[2] as u32, v[3] as u32, (v[3] >> 32) as u32])
}

/// A NULL-terminated array of 32-bit pointers -> native.
fn ptr_array_in(sc: &mut Scratch, p: u32) -> Result<u64, i64> {
    if p == 0 { return Ok(0); }
    let mut v: Vec<u64> = Vec::new();
    loop {
        let x: u32 = get(zx(p) + 4 * v.len() as u64)?;
        v.push(x as u64);
        if x == 0 { break; }
        if v.len() > 65536 { return Err(E2BIG); }
    }
    let a = sc.alloc(8 * v.len() as u64)?;
    let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
    put_bytes(a, &b)?;
    Ok(a)
}

/// i386 struct flock (16 bytes) or flock64 (24 bytes, packed) -> native.
fn flock_in(sc: &mut Scratch, p: u32, wide: bool) -> Result<u64, i64> {
    let mut o = [0u8; 32];
    if wide {
        let b: [u8; 24] = get(zx(p))?;
        o[..4].copy_from_slice(&b[..4]);
        o[8..24].copy_from_slice(&b[4..20]);
        o[24..28].copy_from_slice(&b[20..24]);
    } else {
        let b: [u8; 16] = get(zx(p))?;
        o[..4].copy_from_slice(&b[..4]);
        wr64(&mut o, 8, rd32(&b, 4) as i32 as i64 as u64);
        wr64(&mut o, 16, rd32(&b, 8) as i32 as i64 as u64);
        o[24..28].copy_from_slice(&b[12..16]);
    }
    sc.bytes(&o)
}

fn flock_out(native: u64, p: u32, wide: bool) -> Result<(), i64> {
    let b: [u8; 32] = get(native)?;
    if wide {
        let mut o = [0u8; 24];
        o[..4].copy_from_slice(&b[..4]);
        o[4..20].copy_from_slice(&b[8..24]);
        o[20..24].copy_from_slice(&b[24..28]);
        put_bytes(zx(p), &o)
    } else {
        let mut o = [0u8; 16];
        o[..4].copy_from_slice(&b[..4]);
        wr32(&mut o, 4, rd64(&b, 8) as u32);
        wr32(&mut o, 8, rd64(&b, 16) as u32);
        o[12..16].copy_from_slice(&b[24..28]);
        put_bytes(zx(p), &o)
    }
}

/// i386 msghdr (with iovecs and control messages) -> native msghdr.
/// Returns (native msghdr, native control buffer, its size).
fn msghdr_in(sc: &mut Scratch, p: u32, recv: bool) -> Result<(u64, u64, u64), i64> {
    let m: [u32; 7] = get(zx(p))?;
    let iov = if m[3] != 0 { iov_in(sc, m[2], m[3])? } else { 0 };
    let (ctl, ctl_len) = if m[4] != 0 && m[5] != 0 {
        if m[5] > 65536 { return Err(EINVAL); }
        if recv {
            // room for as many descriptors as fit in the caller's buffer (its
            // header is 4 bytes shorter): those that do not are not received
            if m[5] < 16 { (0, 0) } else { let n = m[5] as u64 + 4; (sc.alloc(n)?, n) }
        } else {
            // cmsghdr {u32 len, int level, int type} -> {u64 len, int, int}
            let src = uslice(zx(m[4]), m[5] as usize)?.to_vec();
            let mut out: Vec<u8> = Vec::new();
            let mut off = 0usize;
            while off + 12 <= src.len() {
                let len = rd32(&src, off) as usize;
                if len < 12 || off + len > src.len() { break; }
                let data = &src[off + 12..off + len];
                let mut h = [0u8; 16];
                wr64(&mut h, 0, (16 + data.len()) as u64);
                h[8..16].copy_from_slice(&src[off + 4..off + 12]);
                out.extend_from_slice(&h);
                out.extend_from_slice(data);
                while out.len() % 8 != 0 { out.push(0); }
                off += (len + 3) & !3;
            }
            let n = out.len() as u64;
            (if n > 0 { sc.bytes(&out)? } else { 0 }, n)
        }
    } else { (0, 0) };
    let mut h = [0u8; 56];
    wr64(&mut h, 0, m[0] as u64);
    wr32(&mut h, 8, m[1]);
    wr64(&mut h, 16, iov);
    wr64(&mut h, 24, m[3] as u64);
    wr64(&mut h, 32, ctl);
    wr64(&mut h, 40, ctl_len);
    wr32(&mut h, 48, m[6]);
    Ok((sc.bytes(&h)?, ctl, ctl_len))
}

/// After recvmsg: name length, flags and control messages back to i386.
fn msghdr_out(native: u64, p: u32) -> Result<(), i64> {
    let h: [u8; 56] = get(native)?;
    let mut m: [u32; 7] = get(zx(p))?;
    m[1] = rd32(&h, 8);
    let mut flags = rd32(&h, 48);
    let ctl = rd64(&h, 32);
    let ctl_len = rd64(&h, 40) as usize;
    if m[4] != 0 && ctl != 0 {
        let src = uslice(ctl, ctl_len)?.to_vec();
        let mut out: Vec<u8> = Vec::new();
        let mut off = 0usize;
        while off + 16 <= src.len() {
            let len = rd64(&src, off) as usize;
            if len < 16 || off + len > src.len() { break; }
            let data = &src[off + 16..off + len];
            let mut c = [0u8; 12];
            wr32(&mut c, 0, (12 + data.len()) as u32);
            c[4..12].copy_from_slice(&src[off + 8..off + 16]);
            let mut rec = c.to_vec();
            rec.extend_from_slice(data);
            while rec.len() % 4 != 0 { rec.push(0); }
            if out.len() + rec.len() > m[5] as usize { flags |= 8; break; } // MSG_CTRUNC
            out.extend_from_slice(&rec);
            off += (len + 7) & !7;
        }
        put_bytes(zx(m[4]), &out)?;
        m[5] = out.len() as u32;
    } else {
        m[5] = 0;
    }
    m[6] = flags;
    put(zx(p), m)
}

// ------------------------------------------------------------ dispatcher

/// i386 numbers that map 1:1 onto a native call: (native number, mask of
/// arguments that are signed ints and must be sign-extended).
fn simple(nr: u32) -> Option<(u64, u8)> {
    Some(match nr {
        1 => (60, 1), 3 => (0, 1), 4 => (1, 1), 5 => (2, 0), 6 => (3, 1), 8 => (85, 0), 9 => (86, 0), 10 => (87, 0),
        12 => (80, 0), 14 => (133, 0), 15 => (90, 0), 20 => (39, 0), 21 => (165, 0), 27 => (37, 0), 29 => (34, 0),
        33 => (21, 0), 36 => (162, 0), 37 => (62, 3), 38 => (82, 0), 39 => (83, 0), 40 => (84, 0), 41 => (32, 1),
        42 => (22, 0), 45 => (12, 0), 52 => (166, 0), 54 => (16, 1), 57 => (109, 3), 60 => (95, 0), 61 => (161, 0),
        63 => (33, 3), 64 => (110, 0), 65 => (111, 0), 66 => (112, 0), 74 => (170, 0), 83 => (88, 0), 85 => (89, 0), 87 => (167, 0), 115 => (168, 0),
        88 => (169, 0), 91 => (11, 0), 92 => (76, 2), 93 => (77, 3), 94 => (91, 1), 96 => (140, 0), 97 => (141, 4),
        103 => (103, 5), 118 => (74, 1), 121 => (171, 0), 122 => (63, 0), 125 => (10, 0), 132 => (121, 1),
        133 => (81, 1), 143 => (73, 1), 144 => (26, 0), 147 => (124, 1), 148 => (75, 1), 150 => (149, 0),
        151 => (150, 0), 152 => (151, 0), 153 => (152, 0), 154 => (142, 1), 155 => (143, 1), 156 => (144, 1),
        157 => (145, 1), 158 => (24, 0), 159 => (146, 0), 160 => (147, 0), 163 => (25, 0), 168 => (7, 4),
        175 => (14, 0), 176 => (127, 0), 179 => (130, 0), 183 => (79, 0), 184 => (125, 0),
        185 => (126, 0), 198 => (94, 6), 199 => (102, 0), 200 => (104, 0), 201 => (107, 0), 202 => (108, 0),
        203 => (113, 3), 204 => (114, 3), 205 => (115, 1), 206 => (116, 1), 207 => (93, 7), 208 => (117, 7),
        209 => (118, 0), 210 => (119, 7), 211 => (120, 0), 212 => (92, 6), 213 => (105, 1), 214 => (106, 1),
        215 => (122, 1), 216 => (123, 1), 217 => (155, 0), 218 => (27, 0), 219 => (28, 0), 220 => (217, 1),
        224 => (186, 0), 226 => (188, 0), 227 => (189, 0), 228 => (190, 1), 229 => (191, 0), 230 => (192, 0),
        231 => (193, 1), 232 => (194, 0), 233 => (195, 0), 234 => (196, 1), 235 => (197, 0), 236 => (198, 0),
        237 => (199, 1), 238 => (200, 1), 239 => (40, 3), 241 => (203, 1), 242 => (204, 1), 252 => (231, 1),
        254 => (213, 0), 255 => (233, 5), 256 => (232, 9), 258 => (218, 0), 270 => (234, 3), 291 => (253, 0),
        292 => (254, 1), 293 => (255, 3), 295 => (257, 1), 296 => (258, 1), 297 => (259, 1), 298 => (260, 13),
        301 => (263, 1), 302 => (264, 5), 303 => (265, 5), 304 => (266, 2), 305 => (267, 1), 306 => (268, 1),
        307 => (269, 1), 310 => (272, 0), 311 => (273, 0), 312 => (274, 1), 313 => (275, 5), 318 => (309, 0),
        319 => (281, 9), 321 => (282, 1), 322 => (283, 0), 323 => (284, 0), 327 => (289, 1), 328 => (290, 0),
        329 => (291, 0), 330 => (292, 3), 331 => (293, 0), 332 => (294, 0), 340 => (302, 1), 344 => (306, 1),
        346 => (308, 1), 353 => (316, 5), 355 => (318, 0), 356 => (319, 0), 359 => (41, 0), 360 => (53, 0),
        361 => (49, 1), 362 => (42, 1), 363 => (50, 1), 364 => (288, 1), 365 => (55, 1), 367 => (51, 1),
        368 => (52, 1), 369 => (44, 1), 371 => (45, 1), 373 => (48, 1), 375 => (324, 0), 377 => (326, 5),
        383 => (332, 1), 403 => (228, 0), 404 => (227, 0), 406 => (229, 0), 407 => (230, 0), 410 => (287, 1),
        411 => (286, 1), 412 => (280, 1), 414 => (271, 0), 422 => (202, 0),
        424 | 434 | 436 | 437 | 438 | 439 | 441 | 452 => (nr as u64, 1), 449 | 454 | 455 | 456 => (nr as u64, 0),
        136 => (135, 0), 262 => (225, 1), 263 => (226, 1), 278 => (241, 0), 289 => (251, 3), 290 => (252, 3), 315 => (276, 3), 349 => (312, 0), 351 => (314, 1), 352 => (315, 1),
        376 => (325, 0), 405 => (305, 1), 408 => (224, 1), 409 => (223, 1), 418 => (242, 1), 419 => (243, 1),
        _ => return None,
    })
}

/// The requests of ioctl(2) whose structure is another one for a 32-bit
/// program: type, number, and the members in order. `i`: 32 bits; `l`: a long
/// or a pointer; `q`: 64 bits, which i386 aligns to 4. All of them are the
/// graphics drivers': every newer structure is laid out alike for both.
const IOCTLS: [(u32, u32, &str); 6] = [
    (0x64, 0x00, "iiillllll"),              // DRM_IOCTL_VERSION
    (0x64, 0x01, "ll"),                     // DRM_IOCTL_GET_UNIQUE
    (0x64, 0x05, "iillll"),                 // DRM_IOCTL_GET_CLIENT
    (0x64, 0x3a, "iill"),                   // DRM_IOCTL_WAIT_VBLANK
    (0x64, 0x46, "il"),                     // DRM_IOCTL_I915_GETPARAM
    (0x64, 0xb8, "iiiiiiiiiiiiiiiiiqqqq"),  // DRM_IOCTL_MODE_ADDFB2
];

/// Where each member is, for i386 and natively: (length, offset, offset), and
/// both sizes.
fn layout(members: &str) -> (Vec<(usize, usize, usize)>, usize, usize) {
    let (mut at, mut o, mut n) = (Vec::new(), 0usize, 0usize);
    for m in members.bytes() {
        let (small, wide) = match m { b'i' => (4, 4), b'l' => (4, 8), _ => (8, 8) };
        n = (n + wide - 1) & !(wide - 1);
        at.push((small, o, n));
        o += small; n += wide;
    }
    (at, o, (n + 7) & !7)
}

/// ioctl(2) with a structure to convert; None: the native call will do.
fn ioctl(tf: &mut TrapFrame, saved: &TrapFrame, a: [u32; 6]) -> Option<Result<Ret, i64>> {
    let (req, p) = (a[1], zx(a[2]));
    let members = IOCTLS.iter().find(|e| e.0 == req >> 8 & 0xff && e.1 == req & 0xff)?.2;
    let (at, small, wide) = layout(members);
    if (req >> 16 & 0x3fff) as usize != small { return None; }
    let mut go = || -> Result<Ret, i64> {
        let mut sc = Scratch::new()?;
        let old = uslice(p, small)?.to_vec();
        let mut b = alloc::vec![0u8; wide];
        for &(k, o, n) in &at { b[n..n + k].copy_from_slice(&old[o..o + k]); }
        let q = sc.bytes(&b)?;
        let r = nat!(tf, saved, 16, sx(a[0]), zx(req & !(0x3fff << 16) | (wide as u32) << 16), q);
        if req & 2 << 30 != 0 {
            b.copy_from_slice(uslice(q, wide)?);
            let mut new = old;
            for &(k, o, n) in &at { new[o..o + k].copy_from_slice(&b[n..n + k]); }
            put_bytes(p, &new)?;
        }
        Ok(Ret::Val(r))
    };
    Some(go())
}

fn call(tf: &mut TrapFrame, saved: &TrapFrame, nr: u32, a: [u32; 6]) -> Result<Ret, i64> {
    if nr == 54 { if let Some(r) = ioctl(tf, saved, a) { return r; } }
    let s = |i: usize| sx(a[i]);
    let z = |i: usize| zx(a[i]);
    let v = |r: i64| Ok(Ret::Val(r));
    if let Some((n, mask)) = simple(nr) {
        if nr == 1 { drop_scratch(); }
        let mut args = [0u64; 6];
        for i in 0..6 { args[i] = if mask & (1 << i) != 0 { s(i) } else { z(i) }; }
        return Ok(native(tf, saved, n, args));
    }
    let mut sc = Scratch::new()?;
    match nr {
        0 => v(EINTR), // restart_syscall
        2 | 190 => {
            // fork/vfork: no arguments, so the child's registers stay the caller's
            tf.rax = if nr == 2 { 57 } else { 58 };
            super::dispatch_inner(tf);
            v(tf.rax as i64)
        }
        120 => {
            // clone(flags, stack, parent_tid, tls, child_tid); with
            // CLONE_VFORK the parent comes back already asleep, result set
            let flags = z(0);
            let tls = if flags & proc::CLONE_SETTLS != 0 {
                let u: [u32; 4] = get(z(3))?;
                Some((tls_index(u[0]).ok_or(EINVAL)?, gdt::tls_desc(u[1], u[2], u[3]).ok_or(EINVAL)?))
            } else { None };
            tf.rax = 56; tf.rdi = flags; tf.rsi = z(1); tf.rdx = z(2); tf.r10 = z(4); tf.r8 = 0;
            super::dispatch_inner(tf);
            let r = tf.rax as i64;
            if r > 0 { compat_child(r as u32, saved, a[1], tls); }
            v(r)
        }
        435 => v(ENOSYS), // clone3: libcs fall back to clone
        7 => Ok(native(tf, saved, 61, [s(0), z(1), z(2), 0, 0, 0])),
        11 | 358 => {
            let (n, args) = if nr == 11 {
                (59, [z(0), ptr_array_in(&mut sc, a[1])?, ptr_array_in(&mut sc, a[2])?, 0, 0, 0])
            } else {
                (322, [s(0), z(1), ptr_array_in(&mut sc, a[2])?, ptr_array_in(&mut sc, a[3])?, z(4), 0])
            };
            Ok(native(tf, saved, n, args))
        }
        13 => {
            let r = nat!(tf, saved, 201, 0);
            if r >= 0 && a[0] != 0 { put(z(0), r as u32)?; }
            v(r)
        }
        19 => Ok(native(tf, saved, 8, [s(0), s(1), z(2), 0, 0, 0])),
        140 => {
            // _llseek(fd, high, low, result, whence)
            let off = (z(1) << 32 | z(2)) as i64;
            let r = nat!(tf, saved, 8, s(0), off, z(4));
            if r >= 0 { put(z(3), r)?; }
            v(if r >= 0 { 0 } else { r })
        }
        180 | 181 => Ok(native(tf, saved, if nr == 180 { 17 } else { 18 }, [s(0), z(1), z(2), z(3) | z(4) << 32, 0, 0])),
        193 => Ok(native(tf, saved, 76, [z(0), z(1) | z(2) << 32, 0, 0, 0, 0])),
        194 => Ok(native(tf, saved, 77, [s(0), z(1) | z(2) << 32, 0, 0, 0, 0])),
        324 => Ok(native(tf, saved, 285, [s(0), z(1), z(2) | z(3) << 32, z(4) | z(5) << 32, 0, 0])),
        250 => Ok(native(tf, saved, 221, [s(0), z(1) | z(2) << 32, z(3), z(4), 0, 0])),
        272 => Ok(native(tf, saved, 221, [s(0), z(1) | z(2) << 32, z(3) | z(4) << 32, z(5), 0, 0])),
        30 => {
            // utime(path, struct utimbuf {long actime, modtime})
            let t = if a[1] != 0 { let x: [i32; 2] = get(z(1))?; sc.bytes(&[(x[0] as i64).to_le_bytes(), (x[1] as i64).to_le_bytes()].concat())? } else { 0 };
            Ok(native(tf, saved, 132, [z(0), t, 0, 0, 0, 0]))
        }
        271 => { let t = tvs_in(&mut sc, a[1], 2)?; Ok(native(tf, saved, 235, [z(0), t, 0, 0, 0, 0])) }
        320 => { let t = tvs_in(&mut sc, a[2], 2)?; Ok(native(tf, saved, 280, [s(0), z(1), t, z(3), 0, 0])) }
        43 => {
            let t = sc.alloc(32)?;
            let r = nat!(tf, saved, 100, if a[0] != 0 { t } else { 0 });
            if a[0] != 0 { let x: [i64; 4] = get(t)?; put(z(0), [x[0] as i32, x[1] as i32, x[2] as i32, x[3] as i32])?; }
            v(r)
        }
        78 => {
            let t = sc.alloc(16)?;
            let r = nat!(tf, saved, 96, if a[0] != 0 { t } else { 0 }, z(1));
            if r >= 0 { tvs_out(t, a[0], 1)?; }
            v(r)
        }
        79 => { let t = tv_in(&mut sc, a[0])?; Ok(native(tf, saved, 164, [t, z(1), 0, 0, 0, 0])) }
        104 => {
            // setitimer(which, new, old): struct itimerval = 2 timevals
            let n = tvs_in(&mut sc, a[1], 2)?;
            let o = sc.alloc(32)?;
            let r = nat!(tf, saved, 38, z(0), n, if a[2] != 0 { o } else { 0 });
            if r >= 0 { tvs_out(o, a[2], 2)?; }
            v(r)
        }
        105 => {
            let o = sc.alloc(32)?;
            let r = nat!(tf, saved, 36, z(0), o);
            if r >= 0 { tvs_out(o, a[1], 2)?; }
            v(r)
        }
        162 => { let t = tv_in(&mut sc, a[0])?; Ok(native(tf, saved, 35, [t, if a[1] != 0 { 1 << 63 | z(1) } else { 0 }, 0, 0, 0, 0])) }
        267 => { let t = tv_in(&mut sc, a[2])?; Ok(native(tf, saved, 230, [z(0), z(1), t, if a[3] != 0 { 1 << 63 | z(3) } else { 0 }, 0, 0])) }
        264 => { let t = tv_in(&mut sc, a[1])?; Ok(native(tf, saved, 227, [z(0), t, 0, 0, 0, 0])) }
        265 | 266 => {
            let t = sc.alloc(16)?;
            let r = nat!(tf, saved, if nr == 265 { 228 } else { 229 }, z(0), t);
            if r >= 0 { tvs_out(t, a[1], 1)?; }
            v(r)
        }
        240 => {
            // futex: the fourth argument is a timeout only for the waits
            let cmd = a[1] & 127;
            let t = if matches!(cmd, 0 | 6 | 9 | 11 | 13) { tv_in(&mut sc, a[3])? } else { z(3) };
            Ok(native(tf, saved, 202, [z(0), z(1), z(2), t, z(4), z(5)]))
        }
        106 | 107 | 108 | 195 | 196 | 197 | 300 => {
            let st = sc.alloc(144)?;
            let r = match nr {
                106 | 195 => nat!(tf, saved, 4, z(0), st),
                107 | 196 => nat!(tf, saved, 6, z(0), st),
                108 | 197 => nat!(tf, saved, 5, s(0), st),
                _ => nat!(tf, saved, 262, s(0), z(1), st, z(3)),
            };
            if r >= 0 {
                let out = if nr == 300 { a[2] } else { a[1] };
                if nr >= 195 { stat64_out(st, out)?; } else { stat_old_out(st, out)?; }
            }
            v(r)
        }
        99 | 100 | 268 | 269 => {
            let st = sc.alloc(120)?;
            let wide = nr >= 268;
            let r = if nr == 99 || nr == 268 { nat!(tf, saved, 137, z(0), st) } else { nat!(tf, saved, 138, s(0), st) };
            if r >= 0 { statfs_out(st, if wide { a[2] } else { a[1] }, wide)?; }
            v(r)
        }
        55 | 221 => {
            let cmd = a[1];
            let (ncmd, wide) = match (nr, cmd) {
                (_, 5 | 6 | 7) => (cmd, false),
                (221, 12 | 13 | 14) => (cmd - 7, true),
                (_, 36 | 37 | 38) => (cmd, true),
                _ => return Ok(native(tf, saved, 72, [s(0), z(1), if cmd == 8 { s(2) } else { z(2) }, 0, 0, 0])),
            };
            let fl = flock_in(&mut sc, a[2], wide)?;
            let r = nat!(tf, saved, 72, s(0), ncmd, fl);
            if r >= 0 && (ncmd == 5 || ncmd == 36) { flock_out(fl, a[2], wide)?; }
            v(r)
        }
        75 => {
            let l: [u32; 2] = get(z(1))?;
            let w = |x: u32| if x == 0xffff_ffff { u64::MAX } else { x as u64 };
            let n = sc.bytes(&[w(l[0]).to_le_bytes(), w(l[1]).to_le_bytes()].concat())?;
            Ok(native(tf, saved, 302, [0, z(0), n, 0, 0, 0]))
        }
        76 | 191 => {
            let o = sc.alloc(16)?;
            let r = nat!(tf, saved, 302, 0, z(0), 0, o);
            if r >= 0 {
                let l: [u64; 2] = get(o)?;
                let max = if nr == 76 { 0x7fff_ffff } else { 0xffff_ffff };
                put(z(1), [l[0].min(max) as u32, l[1].min(max) as u32])?;
            }
            v(r)
        }
        77 => {
            let o = sc.alloc(144)?;
            let r = nat!(tf, saved, 98, s(0), o);
            if r >= 0 { rusage_out(o, a[1])?; }
            v(r)
        }
        114 => {
            let o = sc.alloc(144)?;
            let r = nat!(tf, saved, 61, s(0), z(1), z(2), if a[3] != 0 { o } else { 0 });
            if r > 0 { rusage_out(o, a[3])?; }
            v(r)
        }
        284 => {
            let info = sc.alloc(128)?;
            let ru = sc.alloc(144)?;
            let r = nat!(tf, saved, 247, z(0), z(1), if a[2] != 0 { info } else { 0 }, z(3), if a[4] != 0 { ru } else { 0 });
            if r >= 0 { siginfo_out(info, a[2])?; rusage_out(ru, a[4])?; }
            v(r)
        }
        116 => {
            let o = sc.alloc(112)?;
            let r = nat!(tf, saved, 99, o);
            if r >= 0 {
                let b: [u8; 112] = get(o)?;
                let mut unit = rd32(&b, 104).max(1) as u64;
                let mut vals = [0u64; 8]; // totalram, freeram, sharedram, bufferram, totalswap, freeswap, totalhigh, freehigh
                for i in 0..6 { vals[i] = rd64(&b, 32 + 8 * i); }
                vals[6] = rd64(&b, 88); vals[7] = rd64(&b, 96);
                while vals.iter().any(|x| *x > 0xffff_ffff) { for x in vals.iter_mut() { *x >>= 1; } unit <<= 1; }
                let mut o32 = [0u8; 64];
                wr32(&mut o32, 0, rd64(&b, 0) as u32);
                for i in 0..3 { wr32(&mut o32, 4 + 4 * i, rd64(&b, 8 + 8 * i) as u32); }
                for i in 0..6 { wr32(&mut o32, 16 + 4 * i, vals[i] as u32); }
                o32[40..42].copy_from_slice(&b[80..82]); // procs
                wr32(&mut o32, 44, vals[6] as u32);
                wr32(&mut o32, 48, vals[7] as u32);
                wr32(&mut o32, 52, unit as u32);
                put_bytes(z(0), &o32)?;
            }
            v(r)
        }
        119 => { crate::arch::user::sigreturn32(tf, false); Ok(Ret::Replaced) }
        173 => { crate::arch::user::sigreturn32(tf, true); Ok(Ret::Replaced) }
        174 => {
            let act = sigaction_in(&mut sc, a[1])?;
            let old = sc.alloc(32)?;
            let r = nat!(tf, saved, 13, z(0), act, if a[2] != 0 { old } else { 0 }, z(3));
            if r >= 0 { sigaction_out(old, a[2])?; }
            v(r)
        }
        186 => {
            // sigaltstack: stack_t {void *sp; int flags; size_t size}
            let n = if a[0] != 0 {
                let x: [u32; 3] = get(z(0))?;
                let p = sc.alloc(24)?;
                put(p, [x[0] as u64, x[1] as u64, x[2] as u64])?;
                p
            } else { 0 };
            let o = sc.alloc(24)?;
            let r = nat!(tf, saved, 131, n, if a[1] != 0 { o } else { 0 });
            if r >= 0 && a[1] != 0 { let x: [u64; 3] = get(o)?; put(z(1), [x[0] as u32, x[1] as u32, x[2] as u32])?; }
            v(r)
        }
        177 | 421 => {
            let info = sc.alloc(128)?;
            let t = if nr == 177 { tv_in(&mut sc, a[2])? } else { z(2) };
            let r = nat!(tf, saved, 128, z(0), if a[1] != 0 { info } else { 0 }, t, z(3));
            if r > 0 { siginfo_out(info, a[1])?; }
            v(r)
        }
        172 if a[0] == 22 => v(match a[1] { 1 => crate::seccomp::sys_seccomp(0, 0, 0, true), 2 => crate::seccomp::sys_seccomp(1, 0, z(2), true), _ => EINVAL }),
        178 => { let i = siginfo_in(&mut sc, a[2])?; Ok(native(tf, saved, 129, [s(0), z(1), i, 0, 0, 0])) }
        335 => { let i = siginfo_in(&mut sc, a[3])?; Ok(native(tf, saved, 297, [s(0), s(1), z(2), i, 0, 0])) }
        259 => { let e = sigevent_in(&mut sc, a[1])?; Ok(native(tf, saved, 222, [s(0), e, z(2), 0, 0, 0])) }
        260 => {
            let n = tvs_in(&mut sc, a[2], 2)?;
            let o = sc.alloc(32)?;
            let r = nat!(tf, saved, 223, s(0), z(1), n, if a[3] != 0 { o } else { 0 });
            if r >= 0 { tvs_out(o, a[3], 2)?; }
            v(r)
        }
        261 => { let o = sc.alloc(32)?; let r = nat!(tf, saved, 224, s(0), o); if r >= 0 { tvs_out(o, a[1], 2)?; } v(r) }
        124 | 343 => {
            // struct timex with longs of 4 bytes: modes, 8 numbers, the time, tick, 5 more, TAI
            let (p, n) = if nr == 124 { (z(0), 124) } else { (z(1), a[0]) };
            let t: [i32; 21] = get(p)?;
            let mut b = [0u8; 208];
            wr32(&mut b, 0, t[0] as u32);
            for i in 1..20 { wr64(&mut b, 8 * i, t[i] as i64 as u64); }
            let o = sc.bytes(&b)?;
            let r = if n == 124 { nat!(tf, saved, 159, o) } else { nat!(tf, saved, 305, n as u64, o) };
            if r >= 0 {
                let b: [u8; 208] = get(o)?;
                let mut t = [0u32; 21];
                for i in 1..20 { t[i] = rd64(&b, 8 * i) as u32; }
                t[0] = rd32(&b, 0);
                t[20] = rd32(&b, 160);
                put(p, t)?;
            }
            v(r)
        }
        347 | 348 => {
            let (l, m) = (iov_in(&mut sc, a[1], a[2])?, iov_in(&mut sc, a[3], a[4])?);
            Ok(native(tf, saved, if nr == 347 { 310 } else { 311 }, [z(0), l, z(2), m, z(4), z(5)]))
        }
        316 => { let i = iov_in(&mut sc, a[1], a[2])?; Ok(native(tf, saved, 278, [s(0), i, z(2), z(3), 0, 0])) }
        277 => {
            let at = if a[3] != 0 { let m: [i32; 8] = get(z(3))?; let o = sc.alloc(64)?; put(o, m.map(|x| x as i64))?; o } else { 0 };
            Ok(native(tf, saved, 240, [z(0), z(1), z(2), at, 0, 0]))
        }
        279 | 280 => { let t = tv_in(&mut sc, a[4])?; Ok(native(tf, saved, if nr == 279 { 242 } else { 243 }, [s(0), z(1), z(2), z(3), t, 0])) }
        281 => { let e = sigevent_in(&mut sc, a[1])?; Ok(native(tf, saved, 244, [s(0), e, 0, 0, 0, 0])) }
        282 => {
            let new = if a[1] != 0 { let m: [i32; 8] = get(z(1))?; let o = sc.alloc(64)?; put(o, m.map(|x| x as i64))?; o } else { 0 };
            let o = sc.alloc(64)?;
            let r = nat!(tf, saved, 245, s(0), new, if a[2] != 0 { o } else { 0 });
            if r >= 0 && a[2] != 0 { let m: [i64; 8] = get(o)?; put(z(2), m.map(|x| x as i32))?; }
            v(r)
        }
        172 => Ok(native(tf, saved, 157, [z(0), z(1), z(2), z(3), z(4), 0])),
        145 | 146 => { let iov = iov_in(&mut sc, a[1], a[2])?; Ok(native(tf, saved, if nr == 145 { 19 } else { 20 }, [s(0), iov, z(2), 0, 0, 0])) }
        187 => {
            let off = if a[2] != 0 { let o: i32 = get(z(2))?; sc.bytes(&(o as i64).to_le_bytes())? } else { 0 };
            let r = nat!(tf, saved, 40, s(0), s(1), off, z(3));
            if r >= 0 && a[2] != 0 { let o: i64 = get(off)?; put(z(2), o as i32)?; }
            v(r)
        }
        90 => { let m: [u32; 6] = get(z(0))?; mmap(tf, saved, m, m[5] as u64) }
        192 => mmap(tf, saved, a, (a[5] as u64) << 12),
        142 | 308 | 413 => {
            // select / pselect6: fd_set bitmaps are the same bytes, but the
            // native call works on whole 64-bit words, so copy them out
            let n = a[0].min(1024) as usize;
            let bytes = (n + 31) / 32 * 4;
            let mut sets = [0u64; 3];
            for i in 0..3 {
                if a[1 + i] != 0 {
                    let mut b = uslice(z(1 + i), bytes)?.to_vec();
                    b.resize((bytes + 7) & !7, 0);
                    sets[i] = sc.bytes(&b)?;
                }
            }
            let r = if nr == 142 {
                let t = sc.alloc(16)?;
                if a[4] != 0 { let x: [i32; 2] = get(z(4))?; put(t, [x[0] as i64, x[1] as i64])?; }
                let r = nat!(tf, saved, 23, a[0], sets[0], sets[1], sets[2], if a[4] != 0 { t } else { 0 });
                if a[4] != 0 { tvs_out(t, a[4], 1)?; }
                r
            } else {
                let t = if nr == 308 { tv_in(&mut sc, a[4])? } else { z(4) };
                let mask = if a[5] != 0 { let m: [u32; 2] = get(z(5))?; sc.bytes(&[(m[0] as u64).to_le_bytes(), (m[1] as u64).to_le_bytes()].concat())? } else { 0 };
                nat!(tf, saved, 270, a[0], sets[0], sets[1], sets[2], t, mask)
            };
            if r >= 0 {
                for i in 0..3 { if a[1 + i] != 0 { let b = uslice(sets[i], bytes)?.to_vec(); put_bytes(z(1 + i), &b)?; } }
            }
            v(r)
        }
        309 => { let t = tv_in(&mut sc, a[2])?; Ok(native(tf, saved, 271, [z(0), z(1), t, z(3), z(4), 0])) }
        325 => {
            let n = tvs_in(&mut sc, a[2], 2)?;
            let o = sc.alloc(32)?;
            let r = nat!(tf, saved, 286, s(0), z(1), n, if a[3] != 0 { o } else { 0 });
            if r >= 0 { tvs_out(o, a[3], 2)?; }
            v(r)
        }
        326 => {
            let o = sc.alloc(32)?;
            let r = nat!(tf, saved, 287, s(0), o);
            if r >= 0 { tvs_out(o, a[1], 2)?; }
            v(r)
        }
        366 => {
            // setsockopt: SO_RCVTIMEO / SO_SNDTIMEO take a struct timeval
            if a[1] == 1 && (a[2] == 20 || a[2] == 21) && a[3] != 0 {
                let t = tv_in(&mut sc, a[3])?;
                return Ok(native(tf, saved, 54, [s(0), z(1), z(2), t, 16, 0]));
            }
            Ok(native(tf, saved, 54, [s(0), z(1), z(2), z(3), z(4), 0]))
        }
        370 => { let (m, _, _) = msghdr_in(&mut sc, a[1], false)?; Ok(native(tf, saved, 46, [s(0), m, z(2), 0, 0, 0])) }
        372 => {
            let (m, _, _) = msghdr_in(&mut sc, a[1], true)?;
            let r = nat!(tf, saved, 47, s(0), m, z(2));
            if r >= 0 { msghdr_out(m, a[1])?; }
            v(r)
        }
        102 => socketcall(tf, saved, a[0], a[1]),
        117 => ipc(tf, saved, &mut sc, a),
        393 => Ok(native(tf, saved, 64, [z(0), s(1), z(2), 0, 0, 0])),
        394 => semctl(tf, saved, z(0), z(1), z(2), a[3]),
        399 => Ok(native(tf, saved, 68, [z(0), z(1), 0, 0, 0, 0])),
        400 => { let m = msg_in(&mut sc, a[1], a[2])?; Ok(native(tf, saved, 69, [z(0), m, z(2), z(3), 0, 0])) }
        401 => msgrcv(tf, saved, &mut sc, [z(0), z(1), z(2), s(3), z(4)]),
        402 if a[1] & 0xff == 0 => Ok(native(tf, saved, 71, [z(0), 0, 0, 0, 0, 0])),
        395 => Ok(native(tf, saved, 29, [z(0), z(1), z(2), 0, 0, 0])),
        396 => Ok(native(tf, saved, 31, [z(0), z(1) & !0x100, z(2), 0, 0, 0])),
        397 => Ok(native(tf, saved, 30, [z(0), z(1), z(2), 0, 0, 0])),
        398 => Ok(native(tf, saved, 67, [z(0), 0, 0, 0, 0, 0])),
        243 => v(set_thread_area(a[0])),
        123 => v(modify_ldt(z(0), z(1), z(2))),
        244 => v(get_thread_area(a[0])),
        354 => v(crate::seccomp::sys_seccomp(a[0], z(1), z(2), true)),
        23 | 46 => { let id = if a[0] & 0xffff == 0xffff { u64::MAX } else { z(0) & 0xffff }; Ok(native(tf, saved, if nr == 23 { 105 } else { 106 }, [id, 0, 0, 0, 0, 0])) }
        24 | 47 | 49 | 50 => {
            let n = match nr { 24 => 102, 47 => 104, 49 => 107, _ => 108 };
            let r = nat!(tf, saved, n, 0);
            v(if r > 0xffff { 65534 } else { r })
        }
        374 => v(ENOSYS), // userfaultfd
        384 => v(EINVAL), // arch_prctl
        386 => v(ENOSYS), // rseq
        _ => {
            static UNKNOWN: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
            if UNKNOWN.fetch_add(1, core::sync::atomic::Ordering::Relaxed) < 64 {
                let name = proc::with_current(|p| p.name.clone());
                crate::klog!("{}: i386 system call {} not implemented", name, nr);
            }
            v(ENOSYS)
        }
    }
}

fn mmap(tf: &mut TrapFrame, saved: &TrapFrame, a: [u32; 6], off: u64) -> Result<Ret, i64> {
    let r = nat!(tf, saved, 9, a[0] as u64, a[1] as u64, a[2] as u64, a[3] as u64, sx(a[4]), off);
    if r >= 0 && r as u64 + a[1] as u64 > 0x1_0000_0000 {
        // never hand a 32-bit program memory it cannot address
        if let Some(sp) = proc::current_space() { sp.munmap(r as u64, r as u64 + a[1] as u64); }
        return Ok(Ret::Val(ENOMEM));
    }
    Ok(Ret::Val(r))
}

/// socketcall(call, args): the BSD socket calls before Linux 4.3.
fn socketcall(tf: &mut TrapFrame, saved: &TrapFrame, call_nr: u32, args: u32) -> Result<Ret, i64> {
    let nargs = match call_nr { 1 | 2 | 3 | 5 | 6 | 7 | 16 | 17 => 3, 4 | 13 => 2, 8 | 9 | 10 | 18 => 4, 11 | 12 => 6, 14 | 15 => 5, _ => return Ok(Ret::Val(EINVAL)) };
    let mut a = [0u32; 6];
    for i in 0..nargs { a[i] = get(zx(args) + 4 * i as u64)?; }
    let nr = match call_nr {
        1 => 359, 2 => 361, 3 => 362, 4 => 363, 6 => 367, 7 => 368, 8 => 360, 11 => 369, 12 => 371,
        13 => 373, 14 => 366, 15 => 365, 16 => 370, 17 => 372, 18 => 364,
        5 => { a[3] = 0; 364 } // accept
        9 => { a[4] = 0; a[5] = 0; 369 } // send
        10 => { a[4] = 0; a[5] = 0; 371 } // recv
        _ => return Ok(Ret::Val(EINVAL)),
    };
    call(tf, saved, nr, a)
}

/// ipc(call, first, second, third, ptr, fifth): SysV shared memory.
/// semctl: the commands whose argument is a number or an array of shorts
/// (struct semid_ds is laid out differently).
fn semctl(tf: &mut TrapFrame, saved: &TrapFrame, id: u64, num: u64, cmd: u64, arg: u32) -> Result<Ret, i64> {
    match cmd & 0xff { 0 | 11..=17 => Ok(native(tf, saved, 66, [id, num, cmd & 0xff, zx(arg), 0, 0])), _ => Err(EINVAL) }
}

/// struct msgbuf: the type is a long.
fn msg_in(sc: &mut Scratch, at: u32, len: u32) -> Result<u64, i64> {
    if len > 8192 { return Err(EINVAL); }
    let kind: i32 = get(zx(at))?;
    let mut b = (kind as i64).to_le_bytes().to_vec();
    b.extend_from_slice(uslice(zx(at) + 4, len as usize)?);
    sc.bytes(&b)
}
fn msgrcv(tf: &mut TrapFrame, saved: &TrapFrame, sc: &mut Scratch, a: [u64; 5]) -> Result<Ret, i64> {
    let o = sc.alloc(8 + a[2].min(8192))?;
    let r = nat!(tf, saved, 70, a[0], o, a[2].min(8192), a[3], a[4]);
    if r >= 0 {
        let b = uslice(o, 8 + r as usize)?.to_vec();
        put_bytes(a[1], &b[..4])?;
        put_bytes(a[1] + 4, &b[8..])?;
    }
    Ok(Ret::Val(r))
}

fn ipc(tf: &mut TrapFrame, saved: &TrapFrame, sc: &mut Scratch, a: [u32; 6]) -> Result<Ret, i64> {
    match a[0] & 0xffff {
        1 => Ok(native(tf, saved, 65, [zx(a[1]), zx(a[4]), zx(a[2]), 0, 0, 0])),
        2 => Ok(native(tf, saved, 64, [zx(a[1]), a[2] as i32 as i64 as u64, zx(a[3]), 0, 0, 0])),
        3 => { let arg: u32 = get(zx(a[4]))?; semctl(tf, saved, zx(a[1]), zx(a[2]), zx(a[3]), arg) }
        4 => { let t = tv_in(sc, a[5])?; Ok(native(tf, saved, 220, [zx(a[1]), zx(a[4]), zx(a[2]), t, 0, 0])) }
        11 => { let m = msg_in(sc, a[4], a[2])?; Ok(native(tf, saved, 69, [zx(a[1]), m, zx(a[2]), zx(a[3]), 0, 0])) }
        12 => {
            // the old form passes the buffer and the type in a structure
            let (buf, kind) = if a[0] >> 16 == 0 { let x: [u32; 2] = get(zx(a[4]))?; (x[0], x[1]) } else { (a[4], a[5]) };
            msgrcv(tf, saved, sc, [zx(a[1]), zx(buf), zx(a[2]), kind as i32 as i64 as u64, zx(a[3])])
        }
        13 => Ok(native(tf, saved, 68, [zx(a[1]), zx(a[2]), 0, 0, 0, 0])),
        14 if a[2] & 0xff == 0 => Ok(native(tf, saved, 71, [zx(a[1]), 0, 0, 0, 0, 0])),
        21 => {
            let r = nat!(tf, saved, 30, a[1], a[4], a[2]);
            if r >= 0 { put(zx(a[3]), r as u32)?; return Ok(Ret::Val(0)); }
            Ok(Ret::Val(r))
        }
        22 => Ok(native(tf, saved, 67, [zx(a[4]), 0, 0, 0, 0, 0])),
        23 => Ok(native(tf, saved, 29, [zx(a[1]), zx(a[2]), zx(a[3]), 0, 0, 0])),
        24 => Ok(native(tf, saved, 31, [zx(a[1]), zx(a[2]) & !0x100, zx(a[4]), 0, 0, 0])),
        _ => Ok(Ret::Val(ENOSYS)),
    }
}

// ------------------------------------------------------------ TLS

fn set_thread_area(p: u32) -> i64 {
    let Ok(mut u) = get::<[u32; 4]>(zx(p)) else { return EFAULT };
    let Some(d) = gdt::tls_desc(u[1], u[2], u[3]) else { return EINVAL };
    let idx = if u[0] == 0xffff_ffff {
        match proc::with_current(|c| c.c32.tls.iter().position(|d| *d == 0)) {
            Some(i) => { u[0] = (gdt::TLS_MIN + i) as u32; if put(zx(p), u[0]).is_err() { return EFAULT; } i }
            None => return ESRCH,
        }
    } else {
        match tls_index(u[0]) { Some(i) => i, None => return EINVAL }
    };
    let tls = proc::with_current(|c| { c.c32.tls[idx] = d; c.c32.tls });
    gdt::set_tls(&tls);
    gdt::reload_user_segs();
    0
}

/// The `struct user_desc` of a TLS entry number (12-14).
fn tls_index(e: u32) -> Option<usize> { (e as usize).checked_sub(gdt::TLS_MIN).filter(|i| *i < 3) }

/// A 32-bit task was cloned: the child gets the caller's i386 registers
/// (the native call clobbered some), eax 0, the new stack, and the TLS
/// descriptor of CLONE_SETTLS (`struct user_desc`).
fn compat_child(pid: u32, regs: &TrapFrame, stack: u32, tls: Option<(usize, u64)>) {
    let mut procs = proc::PROCS.lock();
    let fs_base = procs.get(&proc::current_pid()).map_or(0, |p| p.fs_base);
    let Some(c) = procs.get_mut(&pid) else { return };
    let f = unsafe { &mut *(c.frame as *mut TrapFrame) };
    let (rip, cs, ss) = (f.rip, f.cs, f.ss);
    *f = TrapFrame { rax: 0, rip, cs, ss, ..*regs };
    if stack != 0 { f.rsp = stack as u64; }
    if let Some((i, d)) = tls { c.c32.tls[i] = d; }
    // here CLONE_SETTLS set a descriptor, not the FS base: %fs is the parent's
    c.c32.fs = gdt::user_segs().0;
    c.fs_base = if gdt::is_null(c.c32.fs) { fs_base } else { 0 };
}

/// modify_ldt(2): read (0) or write (1, 0x11) this address space's LDT.
pub(super) fn modify_ldt(func: u64, ptr: u64, count: u64) -> i64 {
    use gdt::LDT_ENTRIES;
    let Some(space) = proc::with_current(|p| p.space.clone()) else { return EINVAL };
    match func {
        0 => {
            // the entries in use, then zeroes up to the size asked for
            let n = (count as usize).min(LDT_ENTRIES * 8);
            let bytes: alloc::vec::Vec<u8> = match space.ldt.lock().as_ref() {
                Some(t) => t.iter().flat_map(|d| d.to_le_bytes()).take(n).collect(),
                None => return 0,
            };
            if put_bytes(ptr, &bytes).is_err() { return EFAULT; }
            n as i64
        }
        2 => {
            // the default LDT: 128 bytes of nothing, as Linux
            let n = (count as usize).min(128);
            if put_bytes(ptr, &[0u8; 128][..n]).is_err() { return EFAULT; }
            n as i64
        }
        1 | 0x11 => {
            if count != 16 { return EINVAL; }
            let Ok(u) = get::<[u32; 4]>(ptr) else { return EFAULT };
            let e = u[0] as usize;
            if e >= LDT_ENTRIES { return EINVAL; }
            let mut flags = u[3];
            // the old interface (1) has no "useable" bit and no conforming
            // code, and a zero base and limit clear the entry
            if func == 1 {
                if (flags >> 1) & 3 == 3 { return EINVAL; }
                flags &= !64;
            }
            let d = if func == 1 && u[1] == 0 && u[2] == 0 { 0 } else {
                match gdt::desc_from_user(u[1], u[2], flags) { Some(d) => d, None => return EINVAL }
            };
            let base = {
                let mut g = space.ldt.lock();
                if g.is_none() {
                    let mut t = alloc::vec::Vec::new();
                    if t.try_reserve_exact(LDT_ENTRIES).is_err() { return ENOMEM; }
                    t.resize(LDT_ENTRIES, 0u64);
                    *g = Some(t.into_boxed_slice());
                }
                let Some(t) = g.as_mut() else { return ENOMEM };
                // in one store: other CPUs may be reading the entry right now
                unsafe { core::ptr::write_volatile(&mut t[e], d); }
                t.as_ptr() as u64
            };
            // every CPU running this address space: LDTR, and the segments
            // loaded from the table
            gdt::set_ldt(Some(base));
            gdt::reload_user_segs();
            crate::arch::smp::ldt_changed(space.pml4, base);
            0
        }
        _ => ENOSYS,
    }
}

fn get_thread_area(p: u32) -> i64 {
    let Ok(e) = get::<u32>(zx(p)) else { return EFAULT };
    let Some(i) = tls_index(e) else { return EINVAL };
    let d = proc::with_current(|c| c.c32.tls[i]);
    let base = ((d >> 16) & 0xff_ffff) as u32 | (((d >> 56) as u32) << 24);
    let limit = (d & 0xffff) as u32 | (((d >> 48) & 0xf) as u32) << 16;
    let typ = (d >> 40) & 0xff;
    let flags = ((d >> 54) & 1) as u32 // seg_32bit
        | (((typ >> 2) & 3) as u32) << 1 // contents
        | if typ & 2 == 0 { 8 } else { 0 } // read_exec_only
        | (((d >> 55) & 1) as u32) << 4 // limit_in_pages
        | if typ & 0x80 == 0 { 32 } else { 0 } // seg_not_present
        | (((d >> 52) & 1) as u32) << 6; // useable
    let flags = if d == 0 { 8 | 32 } else { flags };
    match put(zx(p), [e, base, limit, flags]) { Ok(()) => 0, Err(e) => e }
}
