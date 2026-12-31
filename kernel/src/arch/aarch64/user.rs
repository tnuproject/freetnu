//! What a program sees of the processor in memory: the frame of a signal
//! handler (deliver in proc/signal.rs), and its registers for a debugger.
use super::idt::TrapFrame;
use crate::proc::signal::*;
use crate::proc::{self, Process};
use crate::ptrace::{again, at_entry, frame, no_call};
use alloc::vec::Vec;

/// AT_PLATFORM, the machine in ELF files, AT_MINSIGSTKSZ.
pub const PLATFORM: &str = "aarch64";
pub const MACHINE: u16 = 183;
pub const LEAST_STACK: u64 = 5120;
/// Does the library say where a handler returns to (SA_RESTORER)? Here the
/// kernel's own way back will do.
pub const NEEDS_RESTORER: bool = false;

pub fn hwcap() -> (u64, u64) { super::cpu::hwcap() }

/// struct rt_sigframe: siginfo (128), then the context: flags, link, the other
/// stack (40), the mask (128 with what is free); the registers from 176 on:
/// fault address, x0 to x30, sp, pc, pstate; then records (each: what it is,
/// how long) for the vectors and the cause of the fault.
const INFO: usize = 128;
const MASK: usize = INFO + 40;
const REGS: usize = INFO + 176;
const RECORDS: usize = REGS + 288;
const SIZE: usize = INFO + 4560;
const FPSIMD: u32 = 0x4650_8001;
const ESR: u32 = 0x4553_5201;

fn put(b: &mut [u8], at: usize, v: u64) { b[at..at + 8].copy_from_slice(&v.to_le_bytes()); }
fn word(b: &[u8], at: usize) -> u32 { u32::from_le_bytes(b[at..at + 4].try_into().unwrap()) }
fn long(b: &[u8], at: usize) -> u64 { u64::from_le_bytes(b[at..at + 8].try_into().unwrap()) }

/// The frame of `sig`'s handler for the program's stack, for the caller to
/// write (with no lock held), and registers to go on there. Empty: there is
/// no such stack.
pub fn build(p: &mut Process, tf: &mut TrapFrame, space: &crate::mm::paging::AddressSpace, sig: u32, act: SigAction, info: &Info) -> Frame {
    let (sp, on_alt) = stack_for(p, tf, act, 0);
    // above the frame: where the handler was "called" from, for debuggers
    let link = (sp & !15).wrapping_sub(16);
    let at = link.wrapping_sub(SIZE as u64);
    let back = if act.flags & SA_RESTORER != 0 && act.restorer != 0 { act.restorer } else {
        let Some(vdso) = space.vmas.lock().iter().find(|m| m.name == "vdso").map(|m| m.start) else { return Frame::new() };
        vdso + (crate::vdso::CODE + super::vdso::sigreturn()) as u64
    };
    let mut b = alloc::vec![0u8; SIZE];
    b[..128].copy_from_slice(&info.seen(&p.ns.pid));
    put(&mut b, INFO + 16, p.sig.alt_sp);
    b[INFO + 24..INFO + 28].copy_from_slice(&(p.sig.alt_flags | if on_alt { 1 } else { 0 }).to_le_bytes());
    put(&mut b, INFO + 32, p.sig.alt_size);
    let restore = p.sig.saved_mask.take().unwrap_or(p.sig.mask);
    put(&mut b, MASK, restore);
    put(&mut b, REGS, p.sig.fault_addr);
    for (i, v) in outof(tf).iter().enumerate() { put(&mut b, REGS + 8 + 8 * i, *v); }
    // the vectors: FPSR and FPCR come first here
    let mut fpu = proc::Fpu::zeroed();
    proc::fxsave_current(&mut fpu);
    put(&mut b, RECORDS, FPSIMD as u64 | 528 << 32);
    b[RECORDS + 8..RECORDS + 16].copy_from_slice(&fpu.0[512..520]);
    b[RECORDS + 16..RECORDS + 528].copy_from_slice(&fpu.0[..512]);
    if matches!(sig, SIGSEGV | 7) && p.sig.fault_addr != 0 {
        put(&mut b, RECORDS + 528, ESR as u64 | 16 << 32);
        put(&mut b, RECORDS + 536, tf.esr);
    }
    let mut l = [0u8; 16];
    put(&mut l, 0, tf.rbp);
    put(&mut l, 8, tf.lr);
    tf.x[0] = sig as u64;
    tf.x[1] = at;
    tf.x[2] = at + INFO as u64;
    tf.rbp = link;
    tf.lr = back;
    tf.rsp = at;
    tf.rip = act.handler;
    tf.set_flags(0);
    alloc::vec![(link, l.to_vec()), (at, b)]
}

/// rt_sigreturn: the context `build` saved, as the handler left it.
pub fn sigreturn(tf: &mut TrapFrame) -> i64 {
    let at = tf.rsp;
    let Some(space) = proc::current_space() else { return -14 };
    let mut b = alloc::vec![0u8; SIZE];
    if at & 15 != 0 || !space.read(at, &mut b) { bad_frame(); return 0; }
    let mut r = [0u64; 34];
    for (i, v) in r.iter_mut().enumerate() { *v = long(&b, REGS + 8 + 8 * i); }
    into(tf, &r);
    let mut i = RECORDS;
    while i + 16 <= SIZE {
        let (what, len) = (word(&b, i), word(&b, i + 4) as usize);
        if what == 0 || len < 16 || len & 15 != 0 || i + len > SIZE { break; }
        if what == FPSIMD && len == 528 {
            let mut f = proc::Fpu::zeroed();
            f.0[..512].copy_from_slice(&b[i + 16..i + 528]);
            f.0[512..520].copy_from_slice(&b[i + 8..i + 16]);
            proc::sanitize_fpu(&mut f);
            proc::fxrstor_from(&f);
        }
        i += len;
    }
    crate::proc::signal::alt_back(long(&b, INFO + 16), word(&b, INFO + 24), long(&b, INFO + 32));
    unblock(long(&b, MASK));
    tf.x[0] as i64
}
/// (32-bit programs are not known here)
pub fn sigreturn32(_: &mut TrapFrame, _: bool) {}

/// x0 to x30, sp, pc, pstate.
fn outof(tf: &TrapFrame) -> Regs {
    let mut r = [0u64; 34];
    r[..29].copy_from_slice(&tf.x);
    (r[29], r[30], r[31], r[32], r[33]) = (tf.rbp, tf.lr, tf.rsp, tf.rip, tf.flags());
    r
}
fn into(tf: &mut TrapFrame, r: &Regs) {
    tf.x.copy_from_slice(&r[..29]);
    (tf.rbp, tf.lr, tf.rsp, tf.rip) = (r[29], r[30], r[31], r[32]);
    tf.set_flags(r[33]);
}

// ------------------------------------------------------------ for a debugger

pub type Regs = [u64; 34];
pub fn regs_of(p: &Process) -> Regs {
    let f = frame(p);
    let mut r = outof(f);
    // a call that will be made again: as if it were over
    if let Some(v) = again(p) { if !at_entry(p) { r[0] = v as u64; } r[32] += 4; }
    r
}
pub fn set_regs(p: &mut Process, r: &Regs) -> i64 {
    if r[32] >= crate::mm::paging::USER_TOP { return -5; } // EIO
    let was = regs_of(p);
    let f = frame(p);
    let keep = f.x[0];
    into(f, r);
    match again(p) {
        Some(_) if at_entry(p) => f.again(),
        // the call is made once more, unless the debugger has other plans
        Some(_) if r[32] == was[32] && r[0] == was[0] => { f.x[0] = keep; f.again(); }
        Some(_) => no_call(p),
        None => {}
    }
    0
}
pub fn fpu_out(p: &Process, n: usize) -> Vec<u8> { p.fpu.0[..n].to_vec() }

/// The sets of registers by number (NT_PRSTATUS, NT_PRFPREG, NT_ARM_TLS,
/// NT_ARM_SYSTEM_CALL), and how long one is.
pub fn set_size(_: &Process, kind: u64) -> Option<u64> { Some(match kind { 1 => 272, 2 => 528, 0x401 => 8, 0x404 => 4, _ => return None }) }
pub fn get_set(p: &Process, kind: u64, have: usize) -> Vec<u8> {
    match kind {
        1 => regs_of(p).iter().flat_map(|v| v.to_le_bytes()).collect(),
        2 => fpu_out(p, have),
        0x401 => p.fs_base.to_le_bytes().to_vec(),
        _ => (frame(p).nr_seen() as u32).to_le_bytes().to_vec(),
    }
}
/// (`b` may be shorter than the whole set)
pub fn put_set(p: &mut Process, kind: u64, b: &[u8]) -> i64 {
    match kind {
        1 => {
            let mut r = regs_of(p);
            for (i, c) in b.chunks_exact(8).enumerate() { r[i] = u64::from_le_bytes(c.try_into().unwrap()); }
            set_regs(p, &r)
        }
        2 => { p.fpu.0[..b.len()].copy_from_slice(b); proc::sanitize_fpu(&mut p.fpu); 0 }
        0x401 if b.len() == 8 => { p.fs_base = long(b, 0); 0 }
        0x404 if b.len() == 4 => { frame(p).x[8] = word(b, 0) as u64; 0 }
        _ => -22,
    }
}

/// What a debugger is told of a system call: AUDIT_ARCH_*, where, the stack,
/// which one, with what, and the answer.
pub fn call(p: &Process) -> (u32, u64, u64, u64, [u64; 6], u64) {
    let (r, f) = (regs_of(p), frame(p));
    (0xc000_00b7, r[32], r[31], f.nr_seen(), f.args_seen(), r[0])
}
