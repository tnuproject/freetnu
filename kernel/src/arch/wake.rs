//! Coming back from suspend to RAM, and starting processors without the
//! bootloader.
//!
//! In S3 only memory keeps its contents. The firmware then jumps, in real
//! mode, to the address in the FACS; the application processors wait for a
//! start-up IPI. Both arrive at the same few instructions, copied to a page
//! below 1 MiB, which go straight to long mode on page tables of their own
//! (the kernel's, plus the first 2 MiB at their own addresses) and jump to a
//! 64-bit function with a stack.
//!
//! The four pages (code, PML4, PDPT, PD) are set aside from the memory map at
//! boot, before the frame allocator sees it (`reserve`).
use super::cpu;
use crate::mm::{paging, phys_to_virt};
use core::arch::{asm, global_asm};
use core::sync::atomic::{AtomicU64, Ordering};

static PAGE: AtomicU64 = AtomicU64::new(0);
const PAGES: u64 = 4;

/// Take the trampoline's pages from a usable range below 1 MiB, once.
/// Returns what is left of the range.
pub fn reserve(base: u64, len: u64) -> (u64, u64) {
    let start = ((base + 4095) & !4095).max(4096);
    let end = start + PAGES * 4096;
    if PAGE.load(Ordering::Relaxed) != 0 || end > 0xA_0000 || end > base + len { return (base, len); }
    PAGE.store(start, Ordering::Relaxed);
    (end, base + len - end)
}

/// The trampoline's page (0: no memory below 1 MiB was found).
pub fn page() -> u64 { PAGE.load(Ordering::Relaxed) }

// offsets of the variables in the code page, below
const O_CR3: u64 = 8;
const O_FAR: u64 = 12;
const O_GDTR: u64 = 20;
const O_GDT: u64 = 32;
const O_STACK: u64 = 56;
const O_ENTRY: u64 = 64;
const O_ARG: u64 = 72;
const O_MISC: u64 = 80;
const O_EFER: u64 = 92;

global_asm!(
    ".section .rodata",
    ".balign 16",
    ".global wake_code",
    "wake_code:",
    ".code16",
    "cli",
    "cld",
    "jmp 1f",
    ".org wake_code + 8",
    ".fill 88, 1, 0",
    // CS is the page: data by offsets from its start
    "1: movw %cs, %ax",
    "movw %ax, %ds",
    // the firmware may have turned the NX bit off again (IA32_MISC_ENABLE)
    "cmpl $0, 88",
    "je 2f",
    "movl $0x1a0, %ecx",
    "movl 80, %eax",
    "movl 84, %edx",
    "wrmsr",
    "2: lgdtl 20",
    "movl $0x20, %eax", // PAE
    "movl %eax, %cr4",
    "movl 8, %eax",
    "movl %eax, %cr3",
    "movl $0xc0000080, %ecx",
    "rdmsr",
    "orl 92, %eax", // LME, NXE
    "wrmsr",
    "movl %cr0, %eax",
    "andl $0x9fffffff, %eax", // caches on
    "orl $0x80000001, %eax", // protection and paging at once
    "movl %eax, %cr0",
    "ljmpl *12",
    ".code64",
    ".global wake_code64",
    "wake_code64:",
    "movw $0x10, %ax",
    "movw %ax, %ds",
    "movw %ax, %es",
    "movw %ax, %ss",
    "xorl %eax, %eax",
    "movw %ax, %fs",
    "movw %ax, %gs",
    "leaq wake_code(%rip), %rbx",
    "movq 56(%rbx), %rsp",
    "movq 72(%rbx), %rdi",
    "movq 64(%rbx), %rax",
    "xorl %ebp, %ebp",
    "jmpq *%rax",
    ".global wake_code_end",
    "wake_code_end:",
    options(att_syntax)
);
extern "C" { static wake_code: u8; static wake_code64: u8; static wake_code_end: u8; }

unsafe fn put<T>(off: u64, v: T) { core::ptr::write_unaligned(phys_to_virt(page() + off) as *mut T, v); }

/// Write the code and its tables. The next processor to start there runs
/// `entry(arg)` on `stack`.
pub fn prepare(entry: u64, stack: u64, arg: u64) -> bool {
    let p = page();
    if p == 0 { return false; }
    paging::map_phys(p, PAGES * 4096, false);
    unsafe {
        let (c, c64, e) = (&raw const wake_code, &raw const wake_code64, &raw const wake_code_end);
        core::ptr::copy_nonoverlapping(c, phys_to_virt(p), e as usize - c as usize);
        let (pml4, pdpt, pd) = (p + 4096, p + 8192, p + 12288);
        for t in [pdpt, pd] { core::ptr::write_bytes(phys_to_virt(t), 0, 4096); }
        let (from, to) = (phys_to_virt(paging::kernel_pml4()) as *const u64, phys_to_virt(pml4) as *mut u64);
        for i in 0..512 { *to.add(i) = if i < 256 { 0 } else { *from.add(i) }; }
        *to = pdpt | 3;
        *(phys_to_virt(pdpt) as *mut u64) = pd | 3;
        *(phys_to_virt(pd) as *mut u64) = 0x83; // 2 MiB at 0
        put(O_CR3, pml4 as u32);
        put(O_FAR, (p + (c64 as u64 - c as u64)) as u32);
        put(O_FAR + 4, 0x08u16);
        put(O_GDTR, 23u16);
        put(O_GDTR + 2, (p + O_GDT) as u32);
        put(O_GDT, [0u64, 0x00af_9a00_0000_ffff, 0x00cf_9200_0000_ffff]);
        put(O_STACK, stack);
        put(O_ENTRY, entry);
        put(O_ARG, arg);
        let mut vb = [0u8; 12];
        let intel = cpu::vendor(&mut vb) == "GenuineIntel";
        let misc = if intel { cpu::rdmsr(0x1A0) } else { 0 };
        put(O_MISC, misc);
        put(O_MISC + 8, intel as u32);
        put(O_EFER, if cpu::rdmsr(0xC000_0080) & (1 << 11) != 0 { 0x900u32 } else { 0x100 });
    }
    true
}

// ---------------------------------------------------------------- the sleep

global_asm!(
    ".section .text",
    ".global wake_sleep_call",
    // rdi: a function that puts the machine to sleep and returns only when it
    // could not. 0: that; 1: back from sleep
    "wake_sleep_call:",
    "push rbx", "push rbp", "push r12", "push r13", "push r14", "push r15",
    "pushfq",
    "mov [rip + WAKE_RSP], rsp",
    "call rdi",
    "xor eax, eax",
    "jmp 1f",
    // from the trampoline, on that stack (rdi: the kernel's page tables)
    ".global wake_back",
    "wake_back:",
    "mov cr3, rdi",
    "mov eax, 1",
    "1:",
    "popfq",
    "pop r15", "pop r14", "pop r13", "pop r12", "pop rbp", "pop rbx",
    "ret",
    ".section .bss",
    ".balign 8",
    ".global WAKE_RSP",
    "WAKE_RSP: .quad 0",
);
extern "C" { fn wake_sleep_call(f: extern "C" fn()) -> u32; fn wake_back(); static mut WAKE_RSP: u64; }

static SLEEP: AtomicU64 = AtomicU64::new(0);

/// On the stack `wake_sleep_call` has just saved.
extern "C" fn go() {
    if !prepare(wake_back as *const () as u64, unsafe { WAKE_RSP }, paging::kernel_pml4()) { return; }
    let f: fn(u64) = unsafe { core::mem::transmute(SLEEP.load(Ordering::Relaxed)) };
    f(page());
}

/// What a processor needs that is not in memory.
struct Regs { cr0: u64, cr4: u64, efer: u64, pat: u64, mtrr: Mtrr, tsc_adjust: Option<u64> }

/// Memory type ranges: the firmware sets them again, in principle.
#[derive(PartialEq, Clone)]
pub struct Mtrr { n: usize, def: u64, fixed: [u64; 11], var: [(u64, u64); 16] }
const FIXED: [u32; 11] = [0x250, 0x258, 0x259, 0x268, 0x269, 0x26A, 0x26B, 0x26C, 0x26D, 0x26E, 0x26F];

pub fn mtrr_read() -> Mtrr {
    let mut m = Mtrr { n: 0, def: 0, fixed: [0; 11], var: [(0, 0); 16] };
    if cpu::cpuid(1, 0).edx & (1 << 12) == 0 { return m; }
    unsafe {
        let cap = cpu::rdmsr(0xFE);
        m.n = ((cap & 0xff) as usize).min(16);
        m.def = cpu::rdmsr(0x2FF);
        if cap & (1 << 8) != 0 { for (i, r) in FIXED.iter().enumerate() { m.fixed[i] = cpu::rdmsr(*r); } }
        for i in 0..m.n { m.var[i] = (cpu::rdmsr(0x200 + 2 * i as u32), cpu::rdmsr(0x201 + 2 * i as u32)); }
    }
    m
}

/// Make this processor's MTRRs those of `m` (SDM 12.11.7.2). Says whether
/// they were different.
pub fn mtrr_restore(m: &Mtrr) -> bool {
    if m.def & (1 << 11) == 0 || mtrr_read() == *m { return false; }
    unsafe {
        let (cr0, cr4) = (cpu::read_cr0(), cpu::read_cr4());
        cpu::write_cr0((cr0 | 1 << 30) & !(1 << 29));
        asm!("wbinvd");
        cpu::write_cr4(cr4 & !(1 << 7));
        cpu::write_cr3(cpu::read_cr3());
        cpu::wrmsr(0x2FF, m.def & !(3 << 10));
        if cpu::rdmsr(0xFE) & (1 << 8) != 0 { for (i, r) in FIXED.iter().enumerate() { cpu::wrmsr(*r, m.fixed[i]); } }
        for i in 0..m.n { cpu::wrmsr(0x200 + 2 * i as u32, m.var[i].0); cpu::wrmsr(0x201 + 2 * i as u32, m.var[i].1); }
        cpu::wrmsr(0x2FF, m.def);
        asm!("wbinvd");
        cpu::write_cr3(cpu::read_cr3());
        cpu::write_cr0(cr0);
        cpu::write_cr4(cr4);
    }
    true
}

fn save() -> Regs {
    let adj = cpu::cpuid(0, 0).eax >= 7 && cpu::cpuid(7, 0).ebx & 2 != 0;
    unsafe { Regs { cr0: cpu::read_cr0(), cr4: cpu::read_cr4(), efer: cpu::rdmsr(0xC000_0080), pat: cpu::rdmsr(0x277), mtrr: mtrr_read(),
        tsc_adjust: adj.then(|| cpu::rdmsr(0x3B)) } }
}

/// The boot processor sleeps: `sleep(trampoline page)` turns the machine off
/// and does not return if that works. True: the machine slept and is awake,
/// and this processor is as it was, its local APIC and the devices are not.
/// Interrupts are off, the other processors are stopped.
pub fn sleep(f: fn(u64)) -> bool {
    let r = save();
    SLEEP.store(f as usize as u64, Ordering::Relaxed);
    if unsafe { wake_sleep_call(go) } == 0 { return false; }
    unsafe {
        cpu::wrmsr(0xC000_0080, r.efer);
        cpu::write_cr4(r.cr4);
        cpu::write_cr0(r.cr0);
        cpu::wrmsr(0x277, r.pat);
        if let Some(a) = r.tsc_adjust { if cpu::rdmsr(0x3B) != a { cpu::wrmsr(0x3B, a); } }
    }
    super::smp::bsp_back();
    if mtrr_restore(&r.mtrr) { crate::klog!("PM: the firmware had not restored the MTRRs"); }
    true
}
