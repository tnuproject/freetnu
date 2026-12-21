//! GDT + TSS. Selector layout is chosen to be SYSCALL/SYSRET compatible:
//! 0x08 kernel code, 0x10 kernel data, 0x18 user data, 0x20 user code, 0x28 TSS.
use core::arch::asm;
use core::mem::size_of;

pub const KERNEL_CS: u16 = 0x08;
pub const KERNEL_DS: u16 = 0x10;
pub const USER_DS: u16 = 0x18 | 3;
pub const USER_CS: u16 = 0x20 | 3;
const TSS_SEL: u16 = 0x28;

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
static mut GDT: [[u64; 7]; NCPU] = [[0; 7]; NCPU];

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
        g[3] = 0x00cff2000000ffff; // user data
        g[4] = 0x00affa000000ffff; // user code 64
        let base = tss as u64;
        let limit = (size_of::<Tss>() - 1) as u64;
        g[5] = (limit & 0xffff) | ((base & 0xffffff) << 16) | (0x89u64 << 40) | (((limit >> 16) & 0xf) << 48) | (((base >> 24) & 0xff) << 56);
        g[6] = base >> 32;
        let dtr = Dtr { limit: (size_of::<[u64; 7]>() - 1) as u16, base: gdt as u64 };
        asm!(
            "lgdt [{dtr}]",
            "mov ax, {kds}",
            "mov ds, ax", "mov es, ax", "mov ss, ax",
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
