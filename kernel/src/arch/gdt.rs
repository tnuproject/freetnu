//! GDT + TSS. User selectors are Linux's (programs and Wine's WoW64 rely on
//! them): 0x23 user code 32-bit, 0x2b user data, 0x33 user code 64-bit; the
//! SYSRET base 0x23 gives SS 0x2b and CS 0x33. Kernel: 0x08 code, 0x10
//! data; 0x40 TSS; entries 12-14 (0x63, 0x6b, 0x73) are the per-thread TLS
//! descriptors of 32-bit programs (set_thread_area).
use core::arch::asm;
use core::mem::size_of;

pub const KERNEL_CS: u16 = 0x08;
pub const KERNEL_DS: u16 = 0x10;
pub const USER32_CS: u16 = 0x20 | 3;
pub const USER_DS: u16 = 0x28 | 3;
pub const USER_CS: u16 = 0x30 | 3;
const TSS_SEL: u16 = 0x40;
/// First TLS entry (set_thread_area), as Linux's GDT_ENTRY_TLS_MIN
pub const TLS_MIN: usize = 12;
const NENT: usize = 16;

#[repr(C, packed)]
pub struct Tss {
    _r0: u32,
    pub rsp: [u64; 3],
    _r1: u64,
    pub ist: [u64; 7],
    _r2: u64,
    _r3: u16,
    iomap: u16,
}

const BLANK_TSS: Tss = Tss { _r0: 0, rsp: [0; 3], _r1: 0, ist: [0; 7], _r2: 0, _r3: 0, iomap: size_of::<Tss>() as u16 };
const NCPU: usize = super::smp::MAX_CPUS;
static mut TSS: [Tss; NCPU] = [BLANK_TSS; NCPU];
static mut GDT: [[u64; NENT]; NCPU] = [[0; NENT]; NCPU];

#[repr(C, align(16))]
struct Stack([u8; 16384]);
static mut DF_STACK: Stack = Stack([0; 16384]);

#[repr(C, packed)]
struct Dtr { limit: u16, base: u64 }

/// The BSP's GDT and TSS (CPU 0).
pub fn init() {
    let df = (&raw mut DF_STACK as u64) + 16384;
    load(0, df);
}

/// An application processor: its own GDT, TSS and double-fault stack.
pub fn init_cpu(cpu: usize) {
    let st = alloc::vec![0u8; 16384].leak();
    load(cpu, (st.as_ptr() as u64 + 16384) & !0xF);
}

fn load(cpu: usize, df_top: u64) {
    unsafe {
        let gdt = &raw mut (*(&raw mut GDT))[cpu];
        let tss = &raw mut (*(&raw mut TSS))[cpu];
        (*tss).ist[0] = df_top;
        let g = &mut *gdt;
        g[0] = 0;
        g[1] = 0x00af9a000000ffff; // kernel code 64
        g[2] = 0x00cf92000000ffff; // kernel data
        g[4] = 0x00cffa000000ffff; // user code 32
        g[5] = 0x00cff2000000ffff; // user data
        g[6] = 0x00affa000000ffff; // user code 64
        let base = tss as u64;
        let limit = (size_of::<Tss>() - 1) as u64;
        g[8] = (limit & 0xffff) | ((base & 0xffffff) << 16) | (0x89u64 << 40) | (((limit >> 16) & 0xf) << 48) | (((base >> 24) & 0xff) << 56);
        g[9] = base >> 32;
        let dtr = Dtr { limit: (size_of::<[u64; NENT]>() - 1) as u16, base: gdt as u64 };
        asm!(
            "lgdt [{dtr}]",
            "mov ax, {kds}",
            "mov ss, ax",
            "mov ax, {uds}",
            "mov ds, ax", "mov es, ax",
            "xor eax, eax",
            "mov fs, ax", "mov gs, ax",
            "push {kcs}",
            "lea rax, [rip + 2f]",
            "push rax",
            "retfq",
            "2:",
            "mov ax, {tss}",
            "ltr ax",
            dtr = in(reg) &dtr,
            kds = const KERNEL_DS as u64,
            uds = const USER_DS as u64,
            kcs = const KERNEL_CS as u64,
            tss = const TSS_SEL as u64,
            out("rax") _,
        );
    }
}

/// Set the stack used when an interrupt arrives while in ring 3 (this CPU).
pub fn set_kernel_stack(top: u64) {
    let c = super::smp::id();
    unsafe { (*(&raw mut TSS))[c].rsp[0] = top; }
}

/// Install the TLS descriptors of the task about to run on this CPU.
pub fn set_tls(desc: &[u64; 3]) {
    let c = super::smp::id();
    unsafe {
        let g = &mut (*(&raw mut GDT))[c];
        g[TLS_MIN..TLS_MIN + 3].copy_from_slice(desc);
    }
}

/// Load the user's %fs and %gs selectors (32-bit programs keep their TLS
/// there). %gs is loaded between two SWAPGS, so the descriptor base lands
/// in the user's GS base and not in this CPU's kernel GS base.
pub fn load_user_segs(fs: u16, gs: u16) {
    unsafe {
        core::arch::asm!(
            "pushfq", "cli",
            "mov fs, {f:x}",
            "swapgs", "mov gs, {g:x}", "swapgs",
            "popfq",
            f = in(reg) fs as u64, g = in(reg) gs as u64,
        );
    }
}

/// The user's %fs and %gs selectors (unchanged by kernel entry).
pub fn user_segs() -> (u16, u16) {
    let (f, g): (u64, u64);
    unsafe { core::arch::asm!("mov {0:x}, fs", "mov {1:x}, gs", out(reg) f, out(reg) g, options(nomem, nostack)); }
    (f as u16, g as u16)
}

/// A user segment descriptor from a Linux `struct user_desc`.
pub fn desc_from_user(base: u32, limit: u32, flags: u32) -> u64 {
    let seg_32bit = flags & 1 != 0;
    let contents = (flags >> 1) & 3;
    let read_exec_only = flags & 8 != 0;
    let limit_in_pages = flags & 16 != 0;
    let not_present = flags & 32 != 0;
    let useable = flags & 64 != 0;
    let lm = flags & 128 != 0;
    // an empty descriptor clears the entry (as Linux's LDT_empty)
    if base == 0 && limit == 0 && contents == 0 && read_exec_only && !seg_32bit && not_present && !useable { return 0; }
    let mut d: u64 = (limit as u64 & 0xffff) | ((base as u64 & 0xffffff) << 16) | (((limit as u64 >> 16) & 0xf) << 48) | (((base as u64) >> 24) << 56);
    let mut typ: u64 = 0x10 | ((contents as u64) << 2); // S=1, data/code type bits
    if !read_exec_only { typ |= 2; }
    typ |= 1; // accessed
    d |= (typ | (3 << 5) | if not_present { 0 } else { 0x80 }) << 40;
    if useable { d |= 1 << 52; }
    if lm { d |= 1 << 53; }
    if seg_32bit { d |= 1 << 54; }
    if limit_in_pages { d |= 1 << 55; }
    d
}
