//! What processors do ahead of time and take back leaves traces, and others
//! can read from the traces what it was about (Meltdown, Spectre and those
//! that came after). What this processor is subject to, what is done about it,
//! and what /sys/devices/system/cpu/vulnerabilities says.
//!
//! The code is written with everything in place; what this processor does not
//! need is taken out at the start (`.fixes`, and the calls through the thunk),
//! so that it costs nothing. `mitigations=off` takes out all of it.
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::*};
use alloc::string::{String, ToString};
use alloc::format;
use super::cpu::{self, cpuid, rdmsr, wrmsr};

// pieces of code that can go, by number (idt.rs, syscall_entry.rs)
/// Programs have page tables of their own.
const F_APART: u32 = 1;
/// A fence behind SWAPGS (Spectre, variant 1).
const F_FENCE: u32 = 2;
/// VERW on the way out: the buffers of the processor are emptied.
const F_VERW: u32 = 3;
/// SPEC_CTRL is written on the way in and out (IBRS).
const F_IBRS: u32 = 4;
/// The history of branches is overwritten on the way in.
const F_HISTORY: u32 = 5;
/// What the processor believes of returns is overwritten on the way in.
const F_UNTRAIN: u32 = 6;
static KEPT: AtomicU32 = AtomicU32::new(0);
fn keep(f: u32) -> bool { KEPT.load(Relaxed) & 1 << f != 0 }

// how indirect branches of the kernel are kept from going where a program
// would have them (Spectre, variant 2)
#[derive(Clone, Copy, PartialEq, Debug)]
enum Branch { Safe, Open, Retpoline, Ibrs, Enhanced, Automatic }
// how its returns are kept from that: as they are; in the upper half of a line
// (Intel, where the lower one is mixed up with others); or by a return nobody
// else can have trained (AMD: the first two Zen, and the next two)
#[derive(Clone, Copy, PartialEq, Debug)]
enum Back { Plain, Upper, Inside, Alias }

#[derive(Clone, Copy)]
struct Facts {
    intel: bool, amd: bool, zhaoxin: bool, family: u32, model: u32, step: u32,
    /// IA32_ARCH_CAPABILITIES, 0: there is none
    arch: u64,
    d7: u32, d72: u32, b88: u32, a821: u32, c821: u32,
    /// a machine inside another: what its processor can do may not be told
    guest: bool,
    off: bool, branch: Branch, back: Back, melt: bool,
}
static mut FACTS: Facts = Facts { intel: false, amd: false, zhaoxin: false, family: 0, model: 0, step: 0, arch: 0, d7: 0, d72: 0, b88: 0, a821: 0, c821: 0, guest: false, off: false, branch: Branch::Safe, back: Back::Plain, melt: false };
fn facts() -> &'static Facts { unsafe { &*(&raw const FACTS) } }

const SPEC_CTRL: u32 = 0x48;
const PRED_CMD: u32 = 0x49;
const IBRS: u64 = 1;
const STIBP: u64 = 2;
const SSBD: u64 = 4;
const BHI_DIS: u64 = 1 << 10;

impl Facts {
    fn read() -> Facts {
        let mut vb = [0u8; 12];
        let v = cpu::vendor(&mut vb).to_string();
        let a = cpuid(1, 0).eax;
        let mut family = a >> 8 & 15; let mut model = a >> 4 & 15;
        if family == 15 { family += a >> 20 & 255; }
        if family >= 6 { model |= (a >> 16 & 15) << 4; }
        let top = cpuid(0, 0).eax;
        let d7 = if top >= 7 { cpuid(7, 0).edx } else { 0 };
        let d72 = if top >= 7 && cpuid(7, 0).eax >= 2 { cpuid(7, 2).edx } else { 0 };
        let ext = cpuid(0x8000_0000, 0).eax;
        let b88 = if ext >= 0x8000_0008 { cpuid(0x8000_0008, 0).ebx } else { 0 };
        let (a821, c821) = if ext >= 0x8000_0021 { let c = cpuid(0x8000_0021, 0); (c.eax, c.ecx) } else { (0, 0) };
        let intel = v == "GenuineIntel"; let amd = v == "AuthenticAMD" || v == "HygonGenuine";
        Facts { intel, amd, zhaoxin: v == "CentaurHauls" || v == "  Shanghai  ", family, model, step: a & 15,
            arch: if d7 & 1 << 29 != 0 { unsafe { rdmsr(0x10A) } } else { 0 },
            d7, d72, b88: if amd { b88 } else { 0 }, a821: if amd { a821 } else { 0 }, c821: if amd { c821 } else { 0 }, guest: cpuid(1, 0).ecx & 1 << 31 != 0, off: false, branch: Branch::Safe, back: Back::Plain, melt: false }
    }
    fn cap(&self, bit: u32) -> bool { self.arch & 1 << bit != 0 }
    /// Does nothing ahead of time that could be seen: the first Atoms and what
    /// came before the Pentium Pro.
    fn plain(&self) -> bool { self.intel && (self.family < 6 || self.family == 6 && matches!(self.model, 0x1C | 0x26 | 0x27 | 0x35 | 0x36)) || self.family < 5 }
    fn small(&self) -> bool { self.intel && self.family == 6 && matches!(self.model, 0x37 | 0x4A | 0x4C | 0x4D | 0x5A | 0x5C | 0x5F | 0x6E | 0x75 | 0x7A | 0x86 | 0x96 | 0x9C) }
    fn old_small(&self) -> bool { self.small() && matches!(self.model, 0x37 | 0x4A | 0x4C | 0x4D | 0x5A | 0x6E | 0x75) }

    /// A program reads the kernel's memory through its own page tables.
    fn meltdown(&self) -> bool { !self.plain() && !self.amd && (self.intel || self.zhaoxin) && !self.cap(0) }
    fn l1tf(&self) -> bool { self.intel && !self.plain() && !self.cap(0) && !self.small() }
    fn mds(&self) -> bool { self.intel && self.family == 6 && !self.plain() && !self.cap(5) && !(self.small() && !self.old_small()) }
    fn tsx(&self) -> bool { self.intel && cpuid(0, 0).eax >= 7 && cpuid(7, 0).ebx & 1 << 11 != 0 }
    fn taa(&self) -> bool { self.tsx() && !self.cap(8) }
    /// Registers of devices leave something behind.
    fn mmio(&self) -> bool {
        self.intel && self.family == 6 && matches!(self.model, 0x3F | 0x4F | 0x56 | 0x55 | 0x4E | 0x5E | 0x8E | 0x9E | 0x7E | 0x6A | 0x6C | 0xA5 | 0xA6 | 0x8A | 0xA7 | 0x86 | 0x96 | 0x9C)
            && !(self.cap(13) && self.cap(14) && self.cap(15))
    }
    fn registers(&self) -> bool { self.intel && self.family == 6 && !self.cap(27) && (self.cap(28) || matches!(self.model, 0x5C | 0x5F | 0x7A | 0x86 | 0x96 | 0x9C | 0x97 | 0x9A | 0xB7 | 0xBA | 0xBF | 0xBE)) }
    /// Of AMD's, the third and fourth Zen: what a load or store had in hand.
    // (a virtual machine may go on to one of the affected processors)
    fn tsa(&self) -> bool { self.amd && (self.family == 0x19 || self.guest && matches!(self.family, 0x17..=0x1A)) && self.c821 & 6 != 6 }
    fn enhanced(&self) -> bool { self.intel && self.cap(1) && self.d7 & 1 << 26 != 0 }
    fn automatic(&self) -> bool { self.a821 & 1 << 8 != 0 }
    /// Returns go by the branch predictor too when the stack for them is empty.
    fn retbleed(&self) -> bool {
        self.intel && self.family == 6 && matches!(self.model, 0x4E | 0x5E | 0x55 | 0x8E | 0x9E | 0x66 | 0x7E | 0x6A | 0x6C | 0xA5 | 0xA6 | 0x8A | 0xA7)
            || self.amd && matches!(self.family, 0x15..=0x18) && self.b88 & 1 << 29 == 0
    }
    fn history(&self) -> bool { self.intel && self.family == 6 && !self.plain() && !self.small() && !self.cap(20) && (self.enhanced() || self.d72 & 1 << 4 != 0) }
    fn rstack(&self) -> bool { self.amd && matches!(self.family, 0x17..=0x1A) && self.a821 & 1 << 29 == 0 }
    fn bypass(&self) -> bool { !self.plain() && !self.old_small() && !self.cap(4) && self.b88 & 1 << 26 == 0 && (self.intel || self.amd || self.zhaoxin) }
    fn can_bypass(&self) -> bool { self.d7 & 1 << 31 != 0 || self.b88 & 1 << 24 != 0 }
    fn can_ibpb(&self) -> bool { self.d7 & 1 << 26 != 0 || self.b88 & 1 << 12 != 0 }
    fn can_stibp(&self) -> bool { self.d7 & 1 << 27 != 0 || self.b88 & 1 << 15 != 0 }
    fn has_ctrl(&self) -> bool { self.d7 & (1 << 26 | 1 << 27 | 1 << 31) != 0 || self.b88 & (1 << 14 | 1 << 15 | 1 << 24) != 0 }
    fn clears(&self) -> bool { self.d7 & 1 << 10 != 0 }
    fn srbds(&self) -> bool { self.intel && self.family == 6 && matches!(self.model, 0x3A | 0x3C | 0x45 | 0x46 | 0x3D | 0x47 | 0x4E | 0x5E) || self.intel && self.family == 6 && (self.model == 0x8E && self.step <= 12 || self.model == 0x9E && self.step <= 13) }
    fn gather(&self) -> bool { self.intel && self.family == 6 && matches!(self.model, 0x55 | 0x4E | 0x5E | 0x8E | 0x9E | 0x66 | 0x7E | 0x6A | 0x6C | 0xA5 | 0xA6 | 0x8C | 0x8D | 0xA7) && !self.cap(26) && cpuid(7, 0).ebx & 1 << 5 != 0 }
    /// (a machine inside another may be moved to one that has it; those with
    /// BHI_CTRL never do)
    fn target(&self) -> bool { self.intel && self.family == 6 && (self.guest && self.d72 & 1 << 4 == 0 || matches!(self.model, 0x7E | 0x6A | 0x6C | 0xA5 | 0xA6 | 0x8C | 0x8D | 0xA7) || self.model == 0x55 && self.step > 5 || self.model == 0x8E && self.step > 11 || self.model == 0x9E && self.step > 12) && self.arch & 1 << 62 == 0 }
}

/// What a word of the command line says: Some(false) is "off".
fn word(k: &str) -> Option<&'static str> { crate::cmdline_arg(k) }

/// Before anything of the kernel can be interrupted: what this processor
/// needs, and the rest is taken out of the code.
pub fn init() {
    let mut f = Facts::read();
    f.off = word("mitigations") == Some("off");
    let pti = word("pti");
    f.melt = if word("nopti").is_some() || pti == Some("off") { false } else if pti == Some("on") { true } else { !f.off && f.meltdown() };
    let v2 = word("spectre_v2").unwrap_or(if word("nospectre_v2").is_some() || f.off { "off" } else { "auto" });
    f.branch = if f.plain() { Branch::Safe } else {
        match v2 {
            "off" => Branch::Open,
            "retpoline" => Branch::Retpoline,
            "ibrs" if f.d7 & 1 << 26 != 0 || f.b88 & 1 << 14 != 0 => Branch::Ibrs,
            _ if f.automatic() => Branch::Automatic,
            _ if f.enhanced() => Branch::Enhanced,
            _ if f.retbleed() && f.intel && f.d7 & 1 << 26 != 0 => Branch::Ibrs,
            _ => Branch::Retpoline,
        }
    };
    // (by its family: the words are there to try the others)
    f.back = match word("returns") {
        Some("plain") => Back::Plain, Some("upper") => Back::Upper, Some("inside") => Back::Inside, Some("alias") => Back::Alias,
        _ if f.off || f.branch == Branch::Open || f.plain() => Back::Plain,
        _ if f.target() => Back::Upper,
        _ if f.amd && matches!(f.family, 0x17 | 0x18 | 0x1A) && (f.retbleed() || f.rstack()) => Back::Inside,
        _ if f.amd && f.family == 0x19 && f.rstack() => Back::Alias,
        _ => Back::Plain,
    };
    let mut k = 0;
    if f.melt { k |= 1 << F_APART; }
    if !f.off && !f.plain() && word("nospectre_v1").is_none() { k |= 1 << F_FENCE; }
    if !f.off && word("mds") != Some("off") && (f.clears() && (f.mds() || f.taa()) || f.registers() && f.cap(28) || f.tsa() && (f.a821 & 1 << 5 != 0 || f.guest)) { k |= 1 << F_VERW; }
    if word("mds") == Some("full") { k |= 1 << F_VERW; }
    if f.branch == Branch::Ibrs { k |= 1 << F_IBRS; }
    if f.branch == Branch::Enhanced && f.history() && f.d72 & 1 << 4 == 0 && word("spectre_bhi") != Some("off") || word("spectre_bhi") == Some("on") { k |= 1 << F_HISTORY; }
    if matches!(f.back, Back::Inside | Back::Alias) { k |= 1 << F_UNTRAIN; }
    if f.back == Back::Alias && !alias() { f.back = Back::Inside; }
    KEPT.store(k, Relaxed);
    unsafe { FACTS = f; }
    fix(k, f.branch == Branch::Retpoline, f.back);
    on_cpu();
}

/// Every processor: what is set once.
pub fn on_cpu() {
    let f = facts();
    unsafe {
        if f.branch == Branch::Automatic { wrmsr(0xC000_0080, rdmsr(0xC000_0080) | 1 << 21); }
        // transactions are given up where they give something away
        if !f.off && f.taa() && f.cap(7) { wrmsr(0x122, 3); }
        if f.has_ctrl() { wrmsr(SPEC_CTRL, kernel_ctrl(0)); }
    }
    if super::smp::ready() { super::gate::set_spec(kernel_ctrl(0), user_ctrl(0)); }
}
fn kernel_ctrl(task: u64) -> u64 {
    let f = facts();
    task | match f.branch { Branch::Ibrs => IBRS, Branch::Enhanced => IBRS | if f.history() && f.d72 & 1 << 4 != 0 { BHI_DIS } else { 0 }, _ => 0 }
}
fn user_ctrl(task: u64) -> u64 { if facts().branch == Branch::Ibrs { task } else { kernel_ctrl(task) } }

// ---------------------------------------------------------- between programs

/// What a task has asked for (prctl PR_SET_SPECULATION_CTRL): a bit each.
pub const NO_BYPASS: u8 = 1;
pub const NO_BRANCH: u8 = 2;
pub const BYPASS_FOR_GOOD: u8 = 4;
pub const BRANCH_FOR_GOOD: u8 = 8;
pub const BYPASS_UNTIL_EXEC: u8 = 16;
/// Can it be asked for here? (bypass, branches)
pub fn by_task() -> (bool, bool) { let f = facts(); (f.bypass() && f.can_bypass() && !f.off, !f.plain() && f.branch != Branch::Open && f.can_ibpb()) }
/// Is it something at all here?
pub fn subject() -> (bool, bool) { let f = facts(); (f.bypass(), !f.plain()) }

static LAST: [AtomicU64; super::smp::MAX_CPUS] = [const { AtomicU64::new(0) }; super::smp::MAX_CPUS];

/// Another task goes on here: `space` its address space, `asks` what it asked for.
#[inline]
pub fn switch(space: u64, asks: u8) {
    let f = facts();
    // returns that come from nowhere go to a place where nothing happens
    if matches!(f.branch, Branch::Retpoline | Branch::Ibrs | Branch::Enhanced) { stuff(); }
    let me = super::smp::id();
    let was = LAST[me].load(Relaxed);
    let now = space | asks as u64;
    if was == now { return; }
    LAST[me].store(now, Relaxed);
    if (was | now) & NO_BRANCH as u64 != 0 && was & !0xfff != space && f.can_ibpb() && f.branch != Branch::Open { unsafe { wrmsr(PRED_CMD, 1); } }
    if (was ^ now) & (NO_BRANCH | NO_BYPASS) as u64 != 0 && f.has_ctrl() {
        let t = if asks & NO_BYPASS != 0 && f.can_bypass() { SSBD } else { 0 } | if asks & NO_BRANCH != 0 && f.can_stibp() { STIBP } else { 0 };
        super::gate::set_spec(kernel_ctrl(t), user_ctrl(t));
        unsafe { wrmsr(SPEC_CTRL, kernel_ctrl(t)); }
    }
}

#[inline(always)]
fn stuff() {
    unsafe {
        core::arch::asm!("mov {n:e}, 16", "2:", "call 3f", "int3", "3:", "call 4f", "int3", "4:", "add rsp, 16", "dec {n:e}", "jnz 2b", "lfence", n = out(reg) _);
    }
}

/// The processor is about to sleep: its other half must not find anything.
#[inline] pub fn before_sleep() { if keep(F_VERW) { let s: u16 = 0x10; unsafe { core::arch::asm!("verw word ptr [{}]", in(reg) &s, options(nostack)); } } }

/// A number from a program that chooses from `n` things: 0 if it is too
/// large, also for a processor that goes on before it has looked.
#[cfg(target_arch = "x86_64")]
#[inline(always)]
pub fn within(i: usize, n: usize) -> usize {
    let m: usize;
    unsafe { core::arch::asm!("cmp {i}, {n}", "sbb {m}, {m}", i = in(reg) i, n = in(reg) n, m = out(reg) m, options(nomem, nostack)); }
    i & m
}

/// Nothing that follows begins before everything up to here is certain.
#[inline(always)]
pub fn settle() { unsafe { core::arch::asm!("lfence", options(nostack)); } }

/// The processor does not forget global pages with INVLPG while address
/// spaces have numbers (Alder Lake and its successors, older microcode).
pub fn bad_invlpg() -> bool {
    let f = Facts::read();
    let need = match f.model { 0x97 => 0x2e, 0x9A => 0x42c, 0xBE => 0x11, 0xB7 => 0x118, 0xBA => 0x4117, 0xBF => 0x2e, _ => return false };
    f.intel && f.family == 6 && super::cpu::microcode() < need
}

// -------------------------------------------------------- the code itself

#[repr(C)] struct Fix { at: i32, len: u16, what: u16 }
extern "C" { static __fixes_start: Fix; static __fixes_end: Fix; static __text_start: u8; static __text_end: u8; fn __x86_indirect_thunk_r11(); fn __x86_return_thunk(); fn gate_upper_r11(); fn gate_inside(); fn gate_inside_untrain(); fn gate_untrain(); }

// An indirect branch without the predictor: the processor is led to go on, in
// its thoughts, at a place where it does nothing. (Every indirect call and
// jump of the kernel comes here: the compiler's -Zretpoline-external-thunk.)
core::arch::global_asm!(
    ".section .text.gate, \"ax\"", ".balign 64",
    ".global __x86_indirect_thunk_r11", "__x86_indirect_thunk_r11:",
    "call 2f", "3:", "pause", "lfence", "jmp 3b",
    ".balign 16", "2:", "mov [rsp], r11", "ret", "int3",
    // every return of the kernel (-Zfunction-return)
    ".balign 64", ".skip 32, 0xcc",
    ".global __x86_return_thunk", "__x86_return_thunk:", "ret", ".skip 15, 0xcc",
    ".global gate_upper_r11", "gate_upper_r11:", "jmp r11", "int3",
    // what is done against foreign returns on the way in
    ".balign 16", ".global gate_untrain", "gate_untrain:", "ret", ".skip 15, 0xcc",
    // AMD's first two Zen ("Technical Update Regarding Speculative Return Stack
    // Overflow"): the return at the start of a line is, read from ten bytes
    // before, the number of a MOV, and no return at all; running it that way
    // overwrites what the processor believes of it. The return itself always
    // comes from the CALL before it, whose way back is known
    ".balign 64", ".skip 62, 0xcc",
    ".global gate_inside_untrain", "gate_inside_untrain:",
    ".byte 0x48, 0xb8", // movabs rax, the eight bytes that follow
    "20:", "lea rsp, [rsp + 8]", "ret", "int3", "int3",
    "lfence",
    ".global gate_inside", "gate_inside:",
    "call 20b", "ud2");

/// As long a piece of nothing as it takes.
unsafe fn blank(mut at: *mut u8, mut n: usize) {
    const NOPS: [&[u8]; 9] = [&[0x90], &[0x66, 0x90], &[0x0f, 0x1f, 0], &[0x0f, 0x1f, 0x40, 0], &[0x0f, 0x1f, 0x44, 0, 0], &[0x66, 0x0f, 0x1f, 0x44, 0, 0], &[0x0f, 0x1f, 0x80, 0, 0, 0, 0], &[0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0], &[0x66, 0x0f, 0x1f, 0x84, 0, 0, 0, 0, 0]];
    if n > 24 && n < 129 { *at = 0xeb; *at.add(1) = (n - 2) as u8; at = at.add(2); n -= 2; }
    while n > 0 { let k = n.min(9); core::ptr::copy_nonoverlapping(NOPS[k - 1].as_ptr(), at, k); at = at.add(k); n -= k; }
}

static CALLS: AtomicU32 = AtomicU32::new(0);

/// The one processor there is, before interrupts.
fn fix(kept: u32, thunk: bool, back: Back) {
    unsafe {
        let cr0 = cpu::read_cr0();
        cpu::write_cr0(cr0 & !(1 << 16));
        let (mut p, end) = (&raw const __fixes_start, &raw const __fixes_end);
        while p < end {
            let f = &*p;
            if kept & 1 << f.what == 0 { blank((&raw const f.at as *const u8).offset(f.at as isize) as *mut u8, f.len as usize); }
            p = p.add(1);
        }
        let (from, to) = (&raw const __text_start as u64, &raw const __text_end as u64);
        let (thunk_at, back_at) = (__x86_indirect_thunk_r11 as *const () as u64, __x86_return_thunk as *const () as u64);
        let jump = |at: u64, to: u64| { *(at as *mut u8) = 0xe9; ((at + 1) as *mut i32).write_unaligned(to.wrapping_sub(at + 5) as i32); };
        match back {
            Back::Plain | Back::Upper => {}
            Back::Inside => { jump(back_at, gate_inside as *const () as u64); jump(gate_untrain as *const () as u64, gate_inside_untrain as *const () as u64); }
            Back::Alias => { let a = ALIAS.load(Relaxed); jump(back_at, a + 32); jump(gate_untrain as *const () as u64, a); }
        }
        if !thunk {
            // jmp r11: here, or where it counts as that
            if back == Back::Upper { jump(thunk_at, gate_upper_r11 as *const () as u64); } else { core::ptr::copy_nonoverlapping([0x41u8, 0xff, 0xe3, 0xcc].as_ptr(), thunk_at as *mut u8, 4); }
        }
        CALLS.store(direct(from, to, if thunk || back == Back::Upper { 0 } else { thunk_at }, if back == Back::Plain { back_at } else { 0 }), Relaxed);
        cpu::write_cr0(cr0);
        // (what was read ahead of it is thrown away)
        cpuid(0, 0);
    }
}

/// AMD's third and fourth Zen mix up branches whose addresses differ in the bits
/// 2, 8, 14 and 20 alone: two pages of their own, near the kernel, hold the
/// return and the code that overwrites what is believed of it.
static ALIAS: AtomicU64 = AtomicU64::new(0);
fn alias() -> bool {
    use crate::mm::{paging, pmm};
    extern "C" { static __kernel_end: u8; }
    const BITS: u64 = 1 << 2 | 1 << 8 | 1 << 14 | 1 << 20;
    let a = (&raw const __kernel_end as u64 + 0x3f_ffff) & !0x1f_ffff;
    let b = a ^ BITS;
    if b >> 32 != 0xffff_ffff { return false; }
    let (Some(f), Some(g)) = (pmm::alloc_zeroed(), pmm::alloc_zeroed()) else { return false };
    unsafe {
        // (at `a`: nop, lfence, and back as everybody; 32 behind it: the return thunk)
        let p = crate::mm::phys_to_virt(f) as *mut u8; core::ptr::write_bytes(p, 0xcc, 4096);
        let q = crate::mm::phys_to_virt(g) as *mut u8; core::ptr::write_bytes(q, 0xcc, 4096);
        core::ptr::copy_nonoverlapping([0x66u8, 0x90, 0x0f, 0xae, 0xe8, 0xe9, 22, 0, 0, 0].as_ptr(), p, 10);
        *p.add(32) = 0xe8; (p.add(33) as *mut i32).write_unaligned(b.wrapping_sub(a + 37) as i32); *p.add(37) = 0x0f; *p.add(38) = 0x0b;
        // lea rsp, [rsp + 8]; ret
        core::ptr::copy_nonoverlapping([0x48u8, 0x8d, 0x64, 0x24, 8, 0xc3].as_ptr(), q.add((b & 4095) as usize), 6);
    }
    let k = paging::kernel_pml4();
    if !paging::map(k, a, f, 0) || !paging::map(k, b & !4095, g, 0) { return false; }
    ALIAS.store(a, Relaxed);
    true
}

/// Calls and jumps to the thunk become what they stand for: `call r11` and
/// `jmp r11` in the same five bytes, and `ret`. They are found by where they go: that
/// four bytes name the thunk by chance happens once in many billions.
unsafe fn direct(from: u64, to: u64, thunk: u64, back: u64) -> u32 {
    if thunk | back == 0 { return 0; }
    let (mut p, mut n) = (from, 0);
    while p + 5 <= to {
        // eight bytes at once: is there an E8 or E9 among them?
        let w = (p as *const u64).read_unaligned();
        let x = (w | 0x0101_0101_0101_0101) ^ 0xe9e9_e9e9_e9e9_e9e9;
        let hit = x.wrapping_sub(0x0101_0101_0101_0101) & !x & 0x8080_8080_8080_8080;
        if hit == 0 { p += 8; continue; }
        p += hit.trailing_zeros() as u64 / 8;
        if p + 5 > to { break; }
        let d = ((p + 1) as *const i32).read_unaligned() as i64;
        let goal = (p + 5).wrapping_add(d as u64);
        let call = *(p as *const u8) == 0xe8;
        let b: [u8; 5] = match goal {
            _ if goal == thunk && thunk != 0 => if call { [0x41, 0xff, 0xd3, 0x66, 0x90] } else { [0x41, 0xff, 0xe3, 0xcc, 0xcc] },
            _ if goal == back && back != 0 && !call => [0xc3, 0xcc, 0xcc, 0xcc, 0xcc],
            _ => { p += 1; continue; }
        };
        core::ptr::copy_nonoverlapping(b.as_ptr(), p as *mut u8, 5);
        n += 1; p += 5;
    }
    n
}

// ------------------------------------------------------------- what is said

pub const NAMES: [&str; 18] = ["gather_data_sampling", "ghostwrite", "indirect_target_selection", "itlb_multihit", "l1tf", "mds", "meltdown", "mmio_stale_data", "reg_file_data_sampling", "retbleed",
    "spec_rstack_overflow", "spec_store_bypass", "spectre_v1", "spectre_v2", "srbds", "tsa", "tsx_async_abort", "vmscape"];

/// More than one thread in a core?
fn threads() -> bool { use super::smp::*; (0..count()).any(|i| (0..i).any(|j| cpu(i).core == cpu(j).core)) }

pub fn report(name: &str) -> String {
    let f = facts();
    let none = || "Not affected".to_string();
    let smt = || if threads() { "; SMT vulnerable" } else { "; SMT disabled" };
    let buffers = |hit: bool, can: bool| if !hit { none() } else if f.off { "Vulnerable".into() } else if keep(F_VERW) { format!("Mitigation: Clear CPU buffers{}", smt()) } else if can { "Vulnerable".into() } else { format!("Vulnerable: Clear CPU buffers attempted, no microcode{}", smt()) };
    match name {
        "meltdown" => if !f.meltdown() && !f.melt { none() } else if f.melt { "Mitigation: PTI".into() } else { "Vulnerable".into() },
        "l1tf" => if !f.l1tf() { none() } else { "Mitigation: PTE Inversion".into() },
        "mds" => buffers(f.mds(), f.clears()),
        "tsx_async_abort" => if !f.taa() || f.intel && f.mds() && !f.tsx() { none() } else if !f.off && f.cap(7) { "Mitigation: TSX disabled".into() } else { buffers(true, f.clears()) },
        "mmio_stale_data" => if !f.mmio() { none() } else { buffers(true, f.clears() || f.cap(17)) },
        "reg_file_data_sampling" => if !f.registers() { none() } else if keep(F_VERW) && f.cap(28) { "Mitigation: Clear Register File".into() } else if f.cap(28) { "Vulnerable".into() } else { "Vulnerable: No microcode".into() },
        "tsa" => if !f.tsa() { none() } else if keep(F_VERW) && f.a821 & 1 << 5 == 0 { "Vulnerable: Clear CPU buffers attempted, no microcode".into() } else if keep(F_VERW) { format!("Mitigation: Clear CPU buffers{}", smt()) } else if f.a821 & 1 << 5 != 0 { "Vulnerable".into() } else { "Vulnerable: No microcode".into() },
        "spectre_v1" => if f.plain() { none() } else if keep(F_FENCE) { "Mitigation: usercopy/swapgs barriers and __user pointer sanitization".into() } else { "Vulnerable: __user pointer sanitization and usercopy barriers only; no swapgs barriers".into() },
        "spectre_v2" => {
            let b = match f.branch {
                Branch::Safe => return none(),
                Branch::Open => "Vulnerable".to_string(),
                Branch::Retpoline => "Mitigation: Retpolines".into(),
                Branch::Ibrs => "Mitigation: IBRS".into(),
                Branch::Enhanced => "Mitigation: Enhanced / Automatic IBRS".into(),
                Branch::Automatic => "Mitigation: Enhanced / Automatic IBRS".into(),
            };
            format!("{b}; IBPB: {}; STIBP: {}{}{}", if by_task().1 { "conditional" } else { "disabled" }, if by_task().1 && f.can_stibp() { "conditional" } else { "disabled" },
                if matches!(f.branch, Branch::Retpoline | Branch::Ibrs | Branch::Enhanced) { "; RSB filling" } else { "" },
                if !f.history() { "" } else if keep(F_HISTORY) { "; BHI: SW loop, KVM: SW loop" } else if f.branch == Branch::Enhanced { "; BHI: BHI_DIS_S" } else if f.branch == Branch::Open { "; BHI: Vulnerable" } else { "; BHI: Retpoline" })
        }
        "retbleed" => if !f.retbleed() { none() } else if f.amd { if f.back == Back::Inside { format!("Mitigation: untrained return thunk{}", smt()) } else { "Vulnerable".into() } } else { match f.branch { Branch::Ibrs => "Mitigation: IBRS".into(), Branch::Enhanced => "Mitigation: Enhanced IBRS".into(), _ => "Vulnerable".into() } },
        "spec_rstack_overflow" => if !f.rstack() { none() } else if f.back == Back::Plain { "Vulnerable".into() }
            else if f.family == 0x17 && !threads() { "Mitigation: SMT disabled".into() }
            // (the barrier between programs clears returns too only with newer microcode)
            else if f.a821 & 1 << 28 == 0 { "Vulnerable: Safe RET, no microcode".into() } else { "Mitigation: Safe RET".into() },
        "spec_store_bypass" => if !f.bypass() { none() } else if by_task().0 { "Mitigation: Speculative Store Bypass disabled via prctl".into() } else { "Vulnerable".into() },
        "srbds" => if !f.srbds() { none() } else if f.d7 & 1 << 9 == 0 { "Vulnerable: No microcode".into() } else if unsafe { rdmsr(0x123) } & 1 != 0 { "Vulnerable".into() } else { "Mitigation: Microcode".into() },
        "gather_data_sampling" => if !f.gather() { none() } else if !f.cap(25) { "Vulnerable: No microcode".into() } else if unsafe { rdmsr(0x123) } & 1 << 4 != 0 { "Vulnerable".into() } else { "Mitigation: Microcode".into() },
        "indirect_target_selection" => if !f.target() { none() } else if f.back == Back::Upper { "Mitigation: Aligned branch/return thunks".into() } else { "Vulnerable".into() },
        // (only for guests of virtual machines, which there are none of)
        "itlb_multihit" => if f.intel && f.family == 6 && !f.cap(6) && !f.small() && !f.plain() { "KVM: Mitigation: VMX unsupported".into() } else { none() },
        "vmscape" => none(),
        _ => none(),
    }
}

/// The short names of /proc/cpuinfo ("bugs").
pub fn bugs() -> String {
    let mut o = String::new();
    for (n, short) in [("meltdown", "cpu_meltdown"), ("spectre_v1", "spectre_v1"), ("spectre_v2", "spectre_v2"), ("spec_store_bypass", "spec_store_bypass"), ("l1tf", "l1tf"), ("mds", "mds"), ("tsx_async_abort", "taa"), ("itlb_multihit", "itlb_multihit"), ("srbds", "srbds"), ("mmio_stale_data", "mmio_stale_data"), ("retbleed", "retbleed"), ("gather_data_sampling", "gds"), ("spec_rstack_overflow", "srso"), ("reg_file_data_sampling", "rfds"), ("indirect_target_selection", "its"), ("tsa", "tsa")] {
        if report(n) != "Not affected" { if !o.is_empty() { o.push(' '); } o.push_str(short); }
    }
    o
}

static SAID: AtomicBool = AtomicBool::new(false);
pub fn say() {
    if SAID.swap(true, Relaxed) { return; }
    for n in ["meltdown", "spectre_v2", "mds", "retbleed"] { let r = report(n); if r != "Not affected" { crate::klog!("CPU: {}: {}", n, r); } }
    let n = CALLS.load(Relaxed);
    if n != 0 { crate::klog!("CPU: {} indirect branches and returns as they are", n); }
}
/// The tables programs run on, and numbers for address spaces.
pub fn tables() { if facts().melt { super::gate::part(); } super::gate::remember(); }
