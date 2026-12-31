//! What a program sees of the processor in memory: the frame of a signal
//! handler (deliver in proc/signal.rs), and its registers for a debugger.
use super::gdt::{self, USER32_CS, USER_CS, USER_DS};
use super::idt::TrapFrame;
use crate::proc::signal::*;
use crate::proc::{self, Process};
use crate::ptrace::{again, at_entry, frame, no_call};
use alloc::vec::Vec;

/// AT_PLATFORM, the machine in ELF files, AT_MINSIGSTKSZ.
pub const PLATFORM: &str = "x86_64";
pub const MACHINE: u16 = 62;
pub const LEAST_STACK: u64 = 2048;
/// Does the library say where a handler returns to (SA_RESTORER)?
pub const NEEDS_RESTORER: bool = true;
/// AT_HWCAP, AT_HWCAP2.
pub fn hwcap() -> (u64, u64) { (super::cpu::cpuid(1, 0).edx as u64, 0) }

/// The frame of `sig`'s handler for the program's stack, for the caller to
/// write (with no lock held), and registers to go on there. Empty: there is
/// no such stack.
pub fn build(p: &mut Process, tf: &mut TrapFrame, _space: &crate::mm::paging::AddressSpace, sig: u32, act: SigAction, info: &Info) -> Frame {
    if p.c32.on { frame32(p, tf, sig, act, info) } else { frame64(p, tf, sig, act, info) }
}

const FRAME_SIZE: u64 = 8 + 304 + 128;
/// uc_flags: the SS slot of the context is valid, and is to be restored even
/// for 64-bit code (Linux's UC_SIGCONTEXT_SS, UC_STRICT_RESTORE_SS)
const UC_SIGCONTEXT_SS: u64 = 2;
const UC_STRICT_RESTORE_SS: u64 = 4;

fn frame64(p: &mut Process, tf: &mut TrapFrame, sig: u32, act: SigAction, info: &Info) -> Frame {
    let (mut sp, on_alt) = stack_for(p, tf, act, 128);
    let fsz = proc::fpu_size() as u64;
    sp -= fsz + 4; // and FP_XSTATE_MAGIC2
    sp &= !63;
    let fp_addr = sp;
    sp -= FRAME_SIZE;
    sp = (sp & !15) - 8;
    let frame = sp;
    let uc = frame + 8;
    let info_at = uc + 304;

    let mut fpu = proc::Fpu::zeroed();
    proc::fxsave_current(&mut fpu);
    if proc::xsave_on() {
        // Linux's fpstate software area: tells libc an XSAVE image follows
        let sw = 464;
        fpu.0[sw..sw + 4].copy_from_slice(&0x46505853u32.to_le_bytes()); // FP_XSTATE_MAGIC1
        fpu.0[sw + 4..sw + 8].copy_from_slice(&((fsz + 4) as u32).to_le_bytes()); // extended_size
        fpu.0[sw + 8..sw + 16].copy_from_slice(&proc::xcr0().to_le_bytes());
        fpu.0[sw + 16..sw + 20].copy_from_slice(&(fsz as u32).to_le_bytes()); // xstate_size
    }
    let mut buf = [0u8; FRAME_SIZE as usize];
    let w = |b: &mut [u8], off: usize, v: u64| b[off..off + 8].copy_from_slice(&v.to_le_bytes());
    w(&mut buf, 0, act.restorer);
    let u = 8usize;
    w(&mut buf, u, UC_SIGCONTEXT_SS | UC_STRICT_RESTORE_SS | proc::xsave_on() as u64); // uc_flags, UC_FP_XSTATE
    w(&mut buf, u + 8, 0); // uc_link
    w(&mut buf, u + 16, p.sig.alt_sp);
    buf[u + 24..u + 28].copy_from_slice(&(p.sig.alt_flags | if on_alt { 1 } else { 0 }).to_le_bytes());
    w(&mut buf, u + 32, p.sig.alt_size);
    let m = u + 40;
    for (i, v) in [tf.r8, tf.r9, tf.r10, tf.r11, tf.r12, tf.r13, tf.r14, tf.r15, tf.rdi, tf.rsi, tf.rbp, tf.rbx,
                   tf.rdx, tf.rax, tf.rcx, tf.rsp, tf.rip, tf.rflags].iter().enumerate() {
        w(&mut buf, m + i * 8, *v);
    }
    // cs, gs, fs, ss (16 bits each). The signal may interrupt 32-bit code
    // of a 64-bit program; %fs and %gs stay loaded, their slots are 0
    w(&mut buf, m + 144, tf.cs & 0xffff | (tf.ss & 0xffff) << 48);
    w(&mut buf, m + 152, 0); // err
    w(&mut buf, m + 160, if sig == SIGSEGV { 14 } else { 0 }); // trapno
    w(&mut buf, m + 168, p.sig.mask);
    w(&mut buf, m + 176, p.sig.fault_addr);
    w(&mut buf, m + 184, fp_addr);
    let restore_mask = p.sig.saved_mask.take().unwrap_or(p.sig.mask);
    w(&mut buf, u + 296, restore_mask); // uc_sigmask
    let i = 8 + 304;
    buf[i..i + 128].copy_from_slice(&info.seen(&p.ns.pid));
    tf.rip = act.handler;
    tf.rsp = frame;
    tf.rdi = sig as u64;
    tf.rsi = info_at;
    tf.rdx = uc;
    tf.rax = 0;
    // handlers are 64-bit code whatever was interrupted
    tf.cs = USER_CS as u64;
    tf.ss = USER_DS as u64;
    tf.rflags &= !(1 << 10 | 1 << 8 | 1 << 16); // DF, TF, RF
    let mut image = fpu.0[..fsz as usize].to_vec();
    if proc::xsave_on() { image.extend(0x46505845u32.to_le_bytes()); } // FP_XSTATE_MAGIC2
    alloc::vec![(fp_addr, image), (frame, buf.to_vec())]
}

/// rt_sigreturn: restore the context saved by `deliver`.
pub fn sigreturn(tf: &mut TrapFrame) -> i64 {
    let uc = tf.rsp;
    let Some(space) = proc::current_space() else { return -14 };
    let mut b = [0u8; 304];
    if !space.read(uc, &mut b) { bad_frame(); return 0; }
    let r = |off: usize| u64::from_le_bytes(b[off..off + 8].try_into().unwrap());
    let m = 40;
    tf.r8 = r(m); tf.r9 = r(m + 8); tf.r10 = r(m + 16); tf.r11 = r(m + 24);
    tf.r12 = r(m + 32); tf.r13 = r(m + 40); tf.r14 = r(m + 48); tf.r15 = r(m + 56);
    tf.rdi = r(m + 64); tf.rsi = r(m + 72); tf.rbp = r(m + 80); tf.rbx = r(m + 88);
    tf.rdx = r(m + 96); tf.rax = r(m + 104); tf.rcx = r(m + 112); tf.rsp = r(m + 120);
    tf.rip = r(m + 128);
    tf.rflags = (r(m + 136) & 0x0000_0000_0024_0DD5) | 0x202; // user-modifiable flags, IF on
    // Not checked further, as on Linux: IRETQ is the judge of selectors and
    // of the instruction pointer, and its fault becomes the task's SIGSEGV
    // (trap_iret_user). Ring 3 is what makes that safe
    let segs = r(m + 144);
    tf.cs = segs & 0xffff | 3;
    tf.ss = segs >> 48 | 3;
    // a context not made by `deliver` may have no SS
    if r(0) & UC_STRICT_RESTORE_SS == 0 && tf.cs == USER_CS as u64 { tf.ss = USER_DS as u64; }
    let fp = r(m + 184);
    if fp != 0 {
        let mut f = proc::Fpu::zeroed();
        let n = proc::fpu_size();
        if space.read(fp, &mut f.0[..n]) {
            proc::sanitize_fpu(&mut f);
            proc::fxrstor_from(&f);
        }
    }
    crate::proc::signal::alt_back(r(16), r(24) as u32, r(32));
    let mask = r(296);
    unblock(mask);
    tf.rax as i64
}

// ------------------------------------------------------------ i386 frames

/// i386 rt_sigframe: pretcode, sig, pinfo, puc, siginfo (128), ucontext
/// (116: flags, link, stack_t, sigcontext (88), sigmask), retcode (8).
/// Handlers without SA_SIGINFO get the same frame: they only look at `sig`,
/// and both sigreturn calls find the ucontext from the stack pointer.
const F32_INFO: u64 = 16;
const F32_UC: u64 = 144;
const F32_SIZE: u64 = 268;

fn frame32(p: &mut Process, tf: &mut TrapFrame, sig: u32, act: SigAction, info: &Info) -> Frame {
    let (mut sp, on_alt) = stack_for(p, tf, act, 0);
    sp &= 0xffff_ffff;
    let fsz = proc::fpu_size() as u64;
    if sp < fsz + F32_SIZE + 128 { return Frame::new(); }
    sp -= fsz;
    sp &= !63;
    let fp_addr = sp;
    sp -= F32_SIZE;
    sp = ((sp + 4) & !15) - 4; // (esp + 4) 16-aligned at handler entry, as Linux
    let frame = sp;

    let mut fpu = proc::Fpu::zeroed();
    proc::fxsave_current(&mut fpu);
    let mut b = [0u8; F32_SIZE as usize];
    let w = |b: &mut [u8], off: u64, v: u32| b[off as usize..off as usize + 4].copy_from_slice(&v.to_le_bytes());
    w(&mut b, 0, act.restorer as u32);
    w(&mut b, 4, sig);
    w(&mut b, 8, (frame + F32_INFO) as u32);
    w(&mut b, 12, (frame + F32_UC) as u32);
    // siginfo
    let info = crate::syscall::compat::siginfo32(&info.seen(&p.ns.pid));
    b[F32_INFO as usize..F32_INFO as usize + 128].copy_from_slice(&info);
    // ucontext
    let u = F32_UC;
    w(&mut b, u + 8, p.sig.alt_sp as u32);
    w(&mut b, u + 12, p.sig.alt_flags | if on_alt { 1 } else { 0 });
    w(&mut b, u + 16, p.sig.alt_size as u32);
    let m = u + 20;
    let (fs, gs) = gdt::user_segs();
    let (ds, es) = gdt::user_ds_es();
    for (i, v) in [gs as u32, fs as u32, es as u32, ds as u32, tf.rdi as u32, tf.rsi as u32, tf.rbp as u32, tf.rsp as u32, tf.rbx as u32,
                   tf.rdx as u32, tf.rcx as u32, tf.rax as u32, if sig == SIGSEGV { 14 } else { 0 }, 0, tf.rip as u32,
                   tf.cs as u32, tf.rflags as u32, tf.rsp as u32, tf.ss as u32, fp_addr as u32, p.sig.mask as u32,
                   p.sig.fault_addr as u32].iter().enumerate() {
        w(&mut b, m + 4 * i as u64, *v);
    }
    let restore_mask = p.sig.saved_mask.take().unwrap_or(p.sig.mask);
    b[(u + 108) as usize..(u + 116) as usize].copy_from_slice(&restore_mask.to_le_bytes());
    tf.rip = act.handler & 0xffff_ffff;
    tf.rsp = frame;
    tf.rax = sig as u64;
    tf.rdx = frame + F32_INFO;
    tf.rcx = frame + F32_UC;
    tf.cs = USER32_CS as u64;
    tf.ss = USER_DS as u64;
    gdt::load_ds_es(USER_DS, USER_DS);
    tf.rflags &= !(1 << 10 | 1 << 8 | 1 << 16); // DF, TF, RF
    alloc::vec![(fp_addr, fpu.0[..fsz as usize].to_vec()), (frame, b.to_vec())]
}

/// sigreturn (119, `rt` false: the handler's `ret` and libc's `pop eax`
/// left esp at frame + 8) and rt_sigreturn (173: esp at frame + 4).
pub fn sigreturn32(tf: &mut TrapFrame, rt: bool) {
    let frame = (tf.rsp & 0xffff_ffff).wrapping_sub(if rt { 4 } else { 8 });
    let Some(space) = proc::current_space() else { return };
    let mut b = [0u8; 116];
    if !space.read(frame + F32_UC, &mut b) { bad_frame(); return; }
    let r = |off: usize| u32::from_le_bytes(b[off..off + 4].try_into().unwrap()) as u64;
    let m = 20;
    tf.rdi = r(m + 16); tf.rsi = r(m + 20); tf.rbp = r(m + 24); tf.rsp = r(m + 28); tf.rbx = r(m + 32);
    tf.rdx = r(m + 36); tf.rcx = r(m + 40); tf.rax = r(m + 44); tf.rip = r(m + 56);
    tf.rflags = (r(m + 64) & 0x0000_0000_0024_0DD5) | 0x202;
    // selectors: ring 3, the rest is checked by the CPU (see sigreturn);
    // a data segment that does not load becomes null
    tf.cs = r(m + 60) & 0xffff | 3;
    tf.ss = r(m + 72) & 0xffff | 3;
    let (fs_base, gs_base) = proc::with_current(|p| (p.fs_base, p.c32.gs_base));
    gdt::load_fs(r(m + 4) as u16, fs_base);
    gdt::load_gs(r(m) as u16, gs_base);
    gdt::load_ds_es(r(m + 12) as u16, r(m + 8) as u16);
    let fp = r(m + 76);
    if fp != 0 {
        let mut f = proc::Fpu::zeroed();
        let n = proc::fpu_size();
        if space.read(fp, &mut f.0[..n]) {
            proc::sanitize_fpu(&mut f);
            proc::fxrstor_from(&f);
        }
    }
    let mask = u64::from_le_bytes(b[108..116].try_into().unwrap());
    unblock(mask);
}

// ------------------------------------------------------------ for a debugger

/// struct user_regs_struct.
pub type Regs = [u64; 27];
pub fn regs_of(p: &Process) -> Regs {
    let f = frame(p);
    let (rax, orig, rip) = match again(p) {
        Some(r) => (r as u64, f.rax, f.rip + 2),
        None => (f.rax, u64::MAX, f.rip),
    };
    [f.r15, f.r14, f.r13, f.r12, f.rbp, f.rbx, f.r11, f.r10, f.r9, f.r8, rax, f.rcx, f.rdx, f.rsi, f.rdi, orig, rip, f.cs, f.rflags & !0x100, f.rsp, f.ss,
        p.fs_base, p.c32.gs_base, p.c32.ds as u64, p.c32.es as u64, p.c32.fs as u64, p.c32.gs as u64]
}

pub fn set_regs(p: &mut Process, r: &Regs) -> i64 {
    let top = crate::mm::paging::USER_TOP;
    if r[21] >= top || r[22] >= top || r[16] >= top { return -5; /* EIO */ }
    let was = regs_of(p);
    let f = frame(p);
    [f.r15, f.r14, f.r13, f.r12, f.rbp, f.rbx, f.r11, f.r10, f.r9, f.r8] = r[..10].try_into().unwrap();
    [f.rcx, f.rdx, f.rsi, f.rdi] = r[11..15].try_into().unwrap();
    // IRETQ judges the selectors; ring 3 and the flags a program may change
    (f.cs, f.ss) = (r[17] & 0xffff | 3, r[20] & 0xffff | 3);
    f.rflags = r[18] & 0x24_0dd5 | 0x202;
    f.rsp = r[19];
    match again(p) {
        // the call is made as the tracer wants it, or not at all
        Some(_) if at_entry(p) => f.rax = r[15],
        Some(_) if r[15] as i64 >= 0 && r[16] == was[16] && r[10] == was[10] => f.rax = r[15],
        _ => { f.rax = r[10]; f.rip = r[16]; no_call(p); }
    }
    p.fs_base = r[21];
    p.c32.gs_base = r[22];
    0
}

/// The registers of a 32-bit program: ebx ecx edx esi edi ebp eax ds es fs
/// gs orig_eax eip cs eflags esp ss.
const NARROW: [usize; 17] = [5, 11, 12, 13, 14, 4, 10, 23, 24, 25, 26, 15, 16, 17, 18, 19, 20];

pub fn fpu_out(p: &Process, n: usize) -> Vec<u8> {
    let mut b = p.fpu.0[..n].to_vec();
    if n > 512 { b[464..472].copy_from_slice(&proc::xcr0().to_le_bytes()); } // which parts there are
    b
}

/// The sets of registers by number (NT_PRSTATUS, NT_PRFPREG, ...), and how
/// long one is here.
pub fn set_size(p: &Process, kind: u64) -> Option<u64> { Some(match kind { 1 if p.c32.on => 68, 1 => 216, 2 => 512, 0x202 if proc::xsave_on() => proc::fpu_size() as u64, _ => return None }) }
pub fn get_set(p: &Process, kind: u64, have: usize) -> Vec<u8> {
    match kind {
        1 if p.c32.on => { let r = regs_of(p); NARROW.iter().flat_map(|i| (r[*i] as u32).to_le_bytes()).collect() }
        1 => regs_of(p).iter().flat_map(|v| v.to_le_bytes()).collect(),
        _ => fpu_out(p, have),
    }
}
/// (`b` may be shorter than the whole set)
pub fn put_set(p: &mut Process, kind: u64, b: &[u8]) -> i64 {
    if kind != 1 { p.fpu.0[..b.len()].copy_from_slice(b); proc::sanitize_fpu(&mut p.fpu); return 0; }
    let mut r = regs_of(p);
    if p.c32.on { for (i, c) in b.chunks_exact(4).enumerate() { let v = u32::from_le_bytes(c.try_into().unwrap()); r[NARROW[i]] = if i == 6 || i == 11 { v as i32 as i64 as u64 } else { v as u64 }; } }
    else { for (i, c) in b.chunks_exact(8).enumerate() { r[i] = u64::from_le_bytes(c.try_into().unwrap()); } }
    set_regs(p, &r)
}

/// What a debugger is told of a system call: AUDIT_ARCH_*, where, the stack,
/// which one, with what, and the answer.
pub fn call(p: &Process) -> (u32, u64, u64, u64, [u64; 6], u64) {
    let (r, f) = (regs_of(p), frame(p));
    let args = if p.c32.on { [f.rbx, f.rcx, f.rdx, f.rsi, f.rdi, f.rbp] } else { f.args() };
    (if p.c32.on { 0x4000_0003 } else { 0xc000_003e }, r[16], r[19], r[15], args, r[10])
}
