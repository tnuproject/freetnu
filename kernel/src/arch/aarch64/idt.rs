//! The way into the kernel and out of it: exceptions, interrupts and system
//! calls all build the same `TrapFrame` on the kernel stack of whatever ran.
//! The dispatcher (trap.rs) returns the frame to go on with, which is how the
//! scheduler switches between tasks.
//!
//! The kernel knows vectors by the numbers of the PC (14 a page that is not
//! there, 6 an instruction that does not exist, 0x80 a system call, 32 the
//! tick): `kind_of` translates.
use super::cpu::sysreg;
use super::nr;
use core::arch::global_asm;

#[repr(C, align(16))]
#[derive(Clone, Copy, Default)]
pub struct TrapFrame {
    pub x: [u64; 29],
    /// x29, x30, the stack pointer, the program counter, PSTATE
    pub rbp: u64, pub lr: u64, pub rsp: u64, pub rip: u64, pub rflags: u64,
    pub vector: u64, pub error: u64, pub far: u64, pub esr: u64,
}
const SIZE: usize = 304;
const _: () = assert!(core::mem::size_of::<TrapFrame>() == SIZE);

/// PSTATE: the kernel on its own stack; which interrupts wait; no access to
/// programs' memory (PAN).
const EL1H: u64 = 5;
const MASKED: u64 = 3 << 6;
const PAN: u64 = 1 << 22;
/// What of PSTATE belongs to a program: the four conditions, and that its
/// timing shall not depend on data.
const FLAGS: u64 = 0xf << 28 | 1 << 24;

/// Has a debugger ever asked for single steps?
#[no_mangle]
static STEPS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A call leaves nothing on the stack.
pub const CALL_PUSH: u64 = 0;

impl TrapFrame {
    pub fn from_user(&self) -> bool { self.rflags & 0xf == 0 }
    /// The first moment of a program.
    pub fn user(rip: u64, rsp: u64, _narrow: bool) -> TrapFrame { TrapFrame { rip, rsp, ..Default::default() } }
    /// The first moment of something in the kernel, with interrupts or without.
    pub fn kernel(rip: u64, rsp: u64, irqs: bool) -> TrapFrame {
        TrapFrame { rip, rsp, rflags: EL1H | if irqs { 0 } else { MASKED } | if crate::hardening::smap_on() { PAN } else { 0 }, ..Default::default() }
    }
    /// The system call that is asked for, by the number the kernel knows it
    /// by, what it is about, and the answer.
    pub fn nr(&self) -> u64 { nr::known(self.x[8]) }
    pub fn args(&self) -> [u64; 6] {
        let [a, b, c, d, e, f] = self.args_seen();
        // clone: the last two the other way round
        if self.x[8] == nr::CLONE { [a, b, c, e, d, f] } else { [a, b, c, d, e, f] }
    }
    pub fn set_nr(&mut self, n: u64) { self.x[8] = nr::own(n); }
    /// The same as the program knows them (seccomp, ptrace).
    pub fn nr_seen(&self) -> u64 { self.x[8] }
    pub fn args_seen(&self) -> [u64; 6] { [self.x[0], self.x[1], self.x[2], self.x[3], self.x[4], self.x[5]] }
    pub fn ret(&self) -> u64 { self.x[0] }
    pub fn set_ret(&mut self, v: u64) { self.x[0] = v; }
    pub fn set_arg(&mut self, v: u64) { self.x[0] = v; }
    /// Make the call once more when the program goes on; or not after all.
    pub fn again(&mut self) { self.rip = self.rip.wrapping_sub(4); }
    pub fn go_on(&mut self) { self.rip = self.rip.wrapping_add(4); }
    /// One instruction, then a trap.
    pub fn step(&mut self, on: bool) { if on { STEPS.store(true, core::sync::atomic::Ordering::SeqCst); self.rflags |= 1 << 21; } else { self.rflags &= !(1 << 21); } }
    pub fn plain(&mut self) {}
    /// (hardening.rs) May the kernel touch the program's memory here?
    pub fn open(&self) -> bool { self.rflags & PAN == 0 }
    pub fn set_open(&mut self) { self.rflags &= !PAN; }
    /// PSTATE as a program may have it.
    pub fn set_flags(&mut self, v: u64) { self.rflags = v & FLAGS | self.rflags & 1 << 21; }
    pub fn flags(&self) -> u64 { self.rflags & FLAGS }
    /// For the log.
    pub fn text(&self) -> alloc::string::String {
        use core::fmt::Write;
        let mut s = alloc::format!("pc={:x} sp={:x} lr={:x} fp={:x} pstate={:x} esr={:x} far={:x}", self.rip, self.rsp, self.lr, self.rbp, self.rflags, self.esr, self.far);
        for (i, v) in self.x.iter().enumerate() { let _ = write!(s, " x{}={:x}", i, v); }
        s
    }
}

global_asm!(
    ".macro enter kind",
    ".balign 128",
    "sub sp, sp, #304",
    "stp x0, x1, [sp]",
    "mov x0, #\\kind",
    "b trap_common",
    ".endm",
    // An exception of our own. When a kernel stack has run out, the page below it
    // has none of its registers to give, and saving them there is the next
    // exception, and so on until the stack of somebody else is reached: such an
    // address (within 2 KiB of the stack pointer) is told on a stack kept for that.
    // The first register waits in one that programs may read, so it is cleared.
    ".macro enter_own",
    ".balign 128",
    "msr tpidrro_el0, x0",
    "mrs x0, esr_el1", "lsr x0, x0, #26", "cmp x0, #0x25", "b.ne 8f",
    "mrs x0, far_el1", "sub x0, sp, x0", "add x0, x0, #2048", "cmp x0, #1, lsl #12", "b.hs 8f",
    "mrs x0, tpidr_el1", "cbz x0, 8f", "ldr x0, [x0, #8]", "cbnz x0, trap_deep",
    "8:", "mrs x0, tpidrro_el0", "msr tpidrro_el0, xzr",
    "sub sp, sp, #304",
    "stp x0, x1, [sp]",
    "mov x0, #0",
    "b trap_common",
    ".endm",
    ".section .text",
    ".balign 2048",
    ".global trap_vectors",
    "trap_vectors:",
    // on the stack of programs (we never are), on our own, a program, an old
    // 32-bit one (there are none): each an exception, IRQ, FIQ, bad memory
    "enter 0", "enter 1", "enter 2", "enter 3",
    "enter_own", "enter 1", "enter 2", "enter 3",
    "enter 0", "enter 1", "enter 2", "enter 3",
    "enter 0", "enter 1", "enter 2", "enter 3",
    ".balign 128",
    // x0: the top of the other stack. They change places without a third register.
    "trap_deep:",
    "add sp, sp, x0", "sub x0, sp, x0", "sub sp, sp, x0",
    "sub sp, sp, #304",
    "str x1, [sp, #8]", "mrs x1, tpidrro_el0", "msr tpidrro_el0, xzr", "str x1, [sp]",
    "stp x2, x3, [sp, #16]", "stp x4, x5, [sp, #32]", "stp x6, x7, [sp, #48]", "stp x8, x9, [sp, #64]",
    "stp x10, x11, [sp, #80]", "stp x12, x13, [sp, #96]", "stp x14, x15, [sp, #112]", "stp x16, x17, [sp, #128]",
    "stp x18, x19, [sp, #144]", "stp x20, x21, [sp, #160]", "stp x22, x23, [sp, #176]", "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]", "stp x28, x29, [sp, #224]",
    "mrs x3, elr_el1", "mrs x4, spsr_el1", "mrs x5, esr_el1", "mrs x6, far_el1",
    "mov x2, x0", "mov x0, #8",
    "stp x30, x2, [sp, #240]", "stp x3, x4, [sp, #256]", "stp x0, xzr, [sp, #272]", "stp x6, x5, [sp, #288]",
    "mov x0, sp",
    "bl trap_dispatch",
    // (nobody comes back from there)
    "5:", "wfi", "b 5b",
    "trap_common:",
    "stp x2, x3, [sp, #16]", "stp x4, x5, [sp, #32]", "stp x6, x7, [sp, #48]", "stp x8, x9, [sp, #64]",
    "stp x10, x11, [sp, #80]", "stp x12, x13, [sp, #96]", "stp x14, x15, [sp, #112]", "stp x16, x17, [sp, #128]",
    "stp x18, x19, [sp, #144]", "stp x20, x21, [sp, #160]", "stp x22, x23, [sp, #176]", "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]", "stp x28, x29, [sp, #224]",
    "mrs x3, elr_el1", "mrs x4, spsr_el1", "mrs x5, esr_el1", "mrs x6, far_el1",
    "add x2, sp, #304",
    "tst x4, #0xf",
    "b.ne 1f",
    "mrs x2, sp_el0",
    // (a program's frame pointer is not one of the kernel's)
    "mov x29, xzr",
    "1:",
    "stp x30, x2, [sp, #240]", "stp x3, x4, [sp, #256]", "stp x0, xzr, [sp, #272]", "stp x6, x5, [sp, #288]",
    "mov x0, sp",
    "bl trap_dispatch",
    "6:",
    "mov sp, x0",
    // on the stack we return on: now the kernel lock can go, unless it is
    // another task's turn after all
    "bl trap_switched",
    "mov x9, sp", "cmp x0, x9",
    "b.ne 6b",
    ".global trap_return",
    "trap_return:",
    "msr daifset, #3",
    "ldp x9, x10, [sp, #256]",
    "msr elr_el1, x9", "msr spsr_el1, x10",
    "mov x0, sp",
    "ldr x1, [sp, #248]",
    "tst x10, #0xf",
    "b.ne 2f",
    "msr sp_el0, x1",
    "add x1, sp, #304",
    // a debugger lets it do one instruction: the processor has a switch for
    // that besides the bit in PSTATE (asked for only once somebody has)
    "adrp x9, STEPS", "ldrb w9, [x9, :lo12:STEPS]",
    "cbz w9, 2f",
    "ubfx x9, x10, #21, #1",
    "msr mdscr_el1, x9",
    "isb",
    "2:",
    // where the stack goes on may be anywhere (a new thread's): the last two
    // registers come from just below it
    "ldp x2, x3, [x0]",
    "stp x2, x3, [x1, #-16]",
    "ldp x2, x3, [x0, #16]", "ldp x4, x5, [x0, #32]", "ldp x6, x7, [x0, #48]", "ldp x8, x9, [x0, #64]",
    "ldp x10, x11, [x0, #80]", "ldp x12, x13, [x0, #96]", "ldp x14, x15, [x0, #112]", "ldp x16, x17, [x0, #128]",
    "ldp x18, x19, [x0, #144]", "ldp x20, x21, [x0, #160]", "ldp x22, x23, [x0, #176]", "ldp x24, x25, [x0, #192]",
    "ldp x26, x27, [x0, #208]", "ldp x28, x29, [x0, #224]", "ldr x30, [x0, #240]",
    "mov sp, x1",
    "ldp x0, x1, [sp, #-16]",
    "eret",
    // (nothing after it is run ahead of time)
    "dsb nsh", "isb",

    // (kthread.rs) a task in the kernel gives the processor away: a frame for
    // "return to who called", then whatever the scheduler picks
    ".global kswitch",
    "kswitch:",
    "sub sp, sp, #304",
    "stp x0, x1, [sp]",
    "stp x18, x19, [sp, #144]", "stp x20, x21, [sp, #160]", "stp x22, x23, [sp, #176]", "stp x24, x25, [sp, #192]",
    "stp x26, x27, [sp, #208]", "stp x28, x29, [sp, #224]",
    "add x2, sp, #304",
    "adr x3, 3f",
    "mrs x4, daif",
    "mov x5, #5", "orr x4, x4, x5",
    "adrp x5, SMAP_ON",
    "ldrb w5, [x5, :lo12:SMAP_ON]",
    "cbz w5, 4f",
    "mrs x5, s3_0_c4_c2_3",
    "orr x4, x4, x5",
    // the system call that sleeps had opened the program's memory: the
    // scheduler and the next task do not inherit that
    ".inst 0xd500419f",
    "4:",
    "stp x30, x2, [sp, #240]", "stp x3, x4, [sp, #256]", "stp xzr, xzr, [sp, #272]", "stp xzr, xzr, [sp, #288]",
    "mov x0, sp",
    "bl kswitch_pick",
    "6:",
    "mov sp, x0",
    "bl trap_switched",
    "mov x9, sp", "cmp x0, x9",
    "b.ne 6b",
    "b trap_return",
    "3: ret",
);
extern "C" { static trap_vectors: u8; }

/// For a kernel stack that has run out, one for each processor.
const DEEP: usize = 16384;
#[repr(C, align(16))]
struct Deep([[u8; DEEP]; super::super::smp::MAX_CPUS]);
static mut DEEPS: Deep = Deep([[0; DEEP]; super::super::smp::MAX_CPUS]);

pub fn init() { load(); }
/// (the processor's own block is there already)
pub fn load() {
    let c = super::super::smp::this();
    c.user_rsp = &raw const DEEPS as u64 + ((c.id as usize + 1) * DEEP) as u64;
    sysreg!(write "vbar_el1", &raw const trap_vectors as u64); unsafe { core::arch::asm!("isb"); }
}

/// What has happened, by the PC's numbers, and the "error code" of a page
/// fault (1 the page is there, 2 a write, 4 a program, 16 an instruction).
fn kind_of(f: &TrapFrame) -> (u64, u64) {
    let (class, iss) = (f.esr >> 26 & 0x3f, f.esr & 0x1ff_ffff);
    let user = if f.from_user() { 4 } else { 0 };
    let page = |more: u64| match iss & 0x3f {
        0x04..=0x07 | 0x00..=0x03 => (14, user | more),
        0x08..=0x0f => (14, user | more | 1),
        0x21 => (17, 0),
        0x30 => (14, user | more), // two translations at once: once more
        _ => (18 - (user >> 2), 0), // no such memory: SIGBUS, or the end
    };
    match class {
        0x15 => (0x80, 0),
        0x20 | 0x21 => page(16),
        // (cleaning a cache counts as a write, but asks for no such right)
        0x24 | 0x25 => page(if iss & 1 << 6 != 0 && iss & 1 << 8 == 0 { 2 } else { 0 }),
        0x22 | 0x26 => (17, 0),
        0x2c => (19, 0),
        0x30..=0x35 => (1, 0),
        0x3c => (3, 0),
        _ => (6, 0),
    }
}

/// `mrs` of a register about the processor, by a program: answered, and on.
fn told(f: &mut TrapFrame) -> bool {
    if f.rip & 3 != 0 { return false; }
    let Some(at) = crate::mm::paging::translate(super::cpu::read_cr3(), f.rip) else { return false };
    let i = unsafe { (crate::mm::phys_to_virt(at) as *const u32).read_volatile() };
    if i >> 19 != 0b1101_0101_0011_1 { return false; }
    let Some(v) = super::cpu::told(i >> 16 & 7, i >> 12 & 15, i >> 8 & 15, i >> 5 & 7) else { return false };
    match i & 31 { 31 => {} 30 => f.lr = v, 29 => f.rbp = v, n => f.x[n as usize] = v }
    f.rip += 4;
    true
}

#[no_mangle]
extern "C" fn trap_dispatch(frame: *mut TrapFrame) -> *mut TrapFrame {
    let f = unsafe { &mut *frame };
    // a system call: first without the kernel lock
    if f.vector == 0 && f.esr >> 26 & 0x3f == 0x15 && f.from_user() {
        match crate::swift::syscall_swift(f) { 0 => {} 1 => return frame, _ => return crate::trap::swift_late(frame) }
    }
    match f.vector {
        0 => {
            if matches!(f.esr >> 26 & 0x3f, 0 | 0x18) && f.from_user() && told(f) { return frame; }
            (f.vector, f.error) = kind_of(f);
            // the first use of a page that was marked as unused
            if f.vector == 14 && matches!(f.esr & 0x3f, 0x08..=0x0b) && f.far < crate::mm::paging::USER_TOP {
                if crate::mm::paging::touched(f.far) { return frame; }
            }
        }
        3 => (f.vector, f.error) = (18, 0),
        // (trap_deep: the PC calls it a double fault)
        8 => {}
        _ => match super::gic::take() { Some(v) => (f.vector, f.error) = (v, 0), None => return frame },
    }
    crate::trap::dispatch(frame)
}
