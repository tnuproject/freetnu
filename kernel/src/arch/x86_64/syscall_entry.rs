//! SYSCALL fast path. Builds an interrupt-style TrapFrame on the kernel stack
//! of the current task, so syscalls share the scheduler/return path with IRQs.
use core::arch::global_asm;
use super::{cpu::{rdmsr, wrmsr}, fix};

pub const SYSCALL_VECTOR: u64 = 0x80;

// SWAPGS: in ring 0 GS points at this CPU's page (gate.rs: gs:[0] the kernel
// stack, gs:[8] one register for a moment). What stands in `fix!` is only there
// on processors that need it (spec.rs)
global_asm!(
    ".section .text.gate, \"ax\"",
    ".global syscall_entry",
    "syscall_entry:",
    "swapgs",
    "mov gs:[8], rsp",
    fix!("1", "mov rsp, gs:[32]", "mov cr3, rsp"),
    "mov rsp, gs:[0]",
    "push 0x2b",
    "push qword ptr gs:[8]",
    "push r11",
    "push 0x33",
    "push rcx",
    "push 0",
    "push 0x80",
    "push rax", "push rbx", "push rcx", "push rdx", "push rsi", "push rdi", "push rbp",
    "push r8", "push r9", "push r10", "push r11", "push r12", "push r13", "push r14", "push r15",
    fix!("4", "mov ecx, 0x48", "mov eax, gs:[64]", "xor edx, edx", "wrmsr"),
    fix!("6", "call gate_untrain"),
    // the history of branches: more taken ones than the processor remembers,
    // in calls within calls (Intel's guidance on Branch History Injection)
    fix!("5", "mov ecx, 5", "call 21f", "jmp 25f", ".balign 64", "21:", "call 22f", "ret", ".balign 64", "22:", "mov eax, 5", "23:", "jmp 24f", "nop", "24:", "sub eax, 1", "jnz 23b", "sub ecx, 1", "jnz 21b", "ret", "25:", "lfence"),
    // first without the kernel lock (swift.rs)
    "mov rdi, rsp",
    "call syscall_swift",
    "cmp eax, 1",
    "jb trap_pushed",
    "mov rdi, rsp",
    "ja trap_late",
    // Done. SYSRET instead of IRETQ, which takes much longer: RCX and R11 are
    // the address and the flags. It would fault in ring 0 on an address that
    // is none, and does not know the flags of a debugger (TF, RF)
    "mov rcx, [rsp + 136]",
    "mov r11, [rsp + 152]",
    "mov rax, rcx",
    "shr rax, 47",
    "jnz trap_return",
    "test r11d, 0x10100",
    "jnz trap_return",
    fix!("4", "mov r8, rcx", "mov ecx, 0x48", "mov eax, gs:[72]", "xor edx, edx", "wrmsr", "mov rcx, r8"),
    "mov r10, [rsp + 40]",
    "mov r9, [rsp + 48]",
    "mov r8, [rsp + 56]",
    "mov rdi, [rsp + 72]",
    "mov rsi, [rsp + 80]",
    "mov rdx, [rsp + 88]",
    "mov rax, [rsp + 112]",
    "mov rsp, [rsp + 160]",
    fix!("1", "mov gs:[8], rsp", "mov rsp, gs:[40]", "mov cr3, rsp", "mov rsp, gs:[48]", "mov gs:[40], rsp", "mov rsp, gs:[8]"),
    fix!("3", "verw word ptr [rip + gate_data]"),
    "swapgs",
    "sysretq",
);

// SYSCALL from compatibility mode (AMD only; Intel raises #UD): same frame
// with the 32-bit code selector, error code 1 marks the calling convention
global_asm!(
    ".section .text.gate, \"ax\"",
    ".global syscall_entry_compat",
    "syscall_entry_compat:",
    "swapgs",
    "mov gs:[8], rsp",
    fix!("1", "mov rsp, gs:[32]", "mov cr3, rsp"),
    "mov rsp, gs:[0]",
    "push 0x2b",
    "push qword ptr gs:[8]",
    "push r11",
    "push 0x23",
    "push rcx",
    "push 1",
    "push 0x80",
    "jmp trap_common_gs",
);

extern "C" { fn syscall_entry(); fn syscall_entry_compat(); }

pub fn init() {
    unsafe {
        wrmsr(0xC000_0080, rdmsr(0xC000_0080) | 1); // EFER.SCE
        // STAR: kernel CS=0x08 (SS=0x10); sysret base 0x23 -> user SS=0x2b, CS=0x33 (as Linux)
        wrmsr(0xC000_0081, (0x0023u64 << 48) | (0x0008u64 << 32));
        wrmsr(0xC000_0082, syscall_entry as usize as u64); // LSTAR
        wrmsr(0xC000_0083, syscall_entry_compat as usize as u64); // CSTAR
        // FMASK, as Linux: IF, TF, DF, but also NT (IRETQ faults in ring 0
        // with it set), AC (it would open SMAP), IOPL, RF, ID and the
        // arithmetic flags. The user's own come back with the frame
        wrmsr(0xC000_0084, 0x0025_7fd5);
    }
}

