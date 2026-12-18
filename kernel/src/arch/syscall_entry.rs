//! SYSCALL fast path. Builds an interrupt-style TrapFrame on the kernel stack
//! of the current task, so syscalls share the scheduler/return path with IRQs.
use core::arch::global_asm;
use super::cpu::{rdmsr, wrmsr};
use core::sync::atomic::{AtomicU64, Ordering};

pub const SYSCALL_VECTOR: u64 = 0x80;

#[no_mangle]
static KSTACK_TOP: AtomicU64 = AtomicU64::new(0);
#[no_mangle]
static USER_RSP_SCRATCH: AtomicU64 = AtomicU64::new(0);

global_asm!(
    ".section .text",
    ".global syscall_entry",
    "syscall_entry:",
    "mov [rip + USER_RSP_SCRATCH], rsp",
    "mov rsp, [rip + KSTACK_TOP]",
    "push 0x1b",
    "push qword ptr [rip + USER_RSP_SCRATCH]",
    "push r11",
    "push 0x23",
    "push rcx",
    "push 0",
    "push 0x80",
    "jmp trap_common",
);

extern "C" { fn syscall_entry(); }

pub fn init() {
    unsafe {
        wrmsr(0xC000_0080, rdmsr(0xC000_0080) | 1); // EFER.SCE
        // STAR: kernel CS=0x08 (SS=0x10); sysret base 0x10 -> user SS=0x1b, CS=0x23
        wrmsr(0xC000_0081, (0x0013u64 << 48) | (0x0008u64 << 32));
        wrmsr(0xC000_0082, syscall_entry as usize as u64); // LSTAR
        wrmsr(0xC000_0084, 0x0000_0700); // FMASK: TF, IF, DF
    }
}

pub fn set_kernel_stack(top: u64) { KSTACK_TOP.store(top, Ordering::Relaxed); }
