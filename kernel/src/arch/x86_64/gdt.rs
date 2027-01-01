//! GDT + TSS. User selectors are Linux's (programs and Wine's WoW64 rely on
//! them): 0x23 user code 32-bit, 0x2b user data, 0x33 user code 64-bit; the
//! SYSRET base 0x23 gives SS 0x2b and CS 0x33. Kernel: 0x08 code, 0x10
//! data; 0x40 TSS; entries 12-14 (0x63, 0x6b, 0x73) are the per-thread TLS
//! descriptors of 32-bit programs (set_thread_area).
use core::arch::{asm, global_asm};
use core::mem::size_of;
use core::sync::atomic::Ordering;

pub const KERNEL_CS: u16 = 0x08;
pub const KERNEL_DS: u16 = 0x10;
pub const USER32_CS: u16 = 0x20 | 3;
pub const USER_DS: u16 = 0x28 | 3;
pub const USER_CS: u16 = 0x30 | 3;
const TSS_SEL: u16 = 0x40;
/// entries 10-11: this CPU's LDT descriptor (the running task's modify_ldt table)
const LDT_SEL: u16 = 0x50;
/// LDT size (as Linux's LDT_ENTRIES)
pub const LDT_ENTRIES: usize = 8192;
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
/// Each table within one page: the processor reads a TSS by physical address
/// (Intel's manual forbids a page boundary in it), and an emulator that finds
/// one while a 32-bit program runs reads the second half from the wrong place.
#[repr(C, align(128))]
struct Whole<T>(T);
/// Nothing else in their pages: programs' page tables show them (gate.rs).
#[repr(C, align(4096))]
struct Alone<T>(T);
static mut TSS: Alone<[Whole<Tss>; NCPU]> = Alone([const { Whole(BLANK_TSS) }; NCPU]);
static mut GDT: Alone<[Whole<[u64; NENT]>; NCPU]> = Alone([const { Whole([0; NENT]) }; NCPU]);
const _: () = assert!(size_of::<Whole<Tss>>() == 128 && size_of::<Whole<[u64; NENT]>>() == 128);

/// Stacks of the exceptions that cannot trust RSP: double fault, NMI,
/// machine check, debug (IST 1-4).
const NIST: usize = 4;
const IST_SIZE: usize = 16384;
#[repr(C, align(4096))]
struct Stacks([[u8; IST_SIZE]; NIST]);
static mut IST_STACKS: Stacks = Stacks([[0; IST_SIZE]; NIST]);

/// The interrupt stack (IST number, 0 = none) of a vector.
pub fn ist(vector: usize) -> u8 { match vector { 8 => 1, 2 => 2, 18 => 3, 1 => 4, _ => 0 } }

#[repr(C, packed)]
struct Dtr { limit: u16, base: u64 }

/// The BSP's GDT and TSS (CPU 0).
pub fn init() { load(0, &raw mut IST_STACKS as u64); }

/// What the processor looks at while a program runs, and when it is
/// interrupted (gate.rs).
pub fn places() -> [(u64, u64); 3] {
    [(&raw const TSS as u64, size_of::<Alone<[Whole<Tss>; NCPU]>>() as u64), (&raw const GDT as u64, size_of::<Alone<[Whole<[u64; NENT]>; NCPU]>>() as u64), (&raw const IST_STACKS as u64, size_of::<Stacks>() as u64)]
}

/// An application processor: its own GDT, TSS and exception stacks.
pub fn init_cpu(cpu: usize) {
    let st = alloc::vec![0u8; NIST * IST_SIZE + 4096].leak();
    let at = (st.as_ptr() as u64 + 4095) & !0xFFF;
    super::gate::show(at, (NIST * IST_SIZE) as u64);
    load(cpu, at);
}

/// A processor starts again after suspend to RAM: the tables it had.
pub fn reload(cpu: usize) {
    let first = unsafe { (*(&raw const TSS)).0[cpu].0.ist[0] };
    load(cpu, first - IST_SIZE as u64);
}

fn load(cpu: usize, stacks: u64) {
    unsafe {
        let gdt = &raw mut (*(&raw mut GDT)).0[cpu].0;
        let tss = &raw mut (*(&raw mut TSS)).0[cpu].0;
        for i in 0..NIST { (*tss).ist[i] = stacks + ((i + 1) * IST_SIZE) as u64; }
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
    unsafe { (*(&raw mut TSS)).0[c].0.rsp[0] = top; }
}

/// Install the TLS descriptors of the task about to run on this CPU.
pub fn set_tls(desc: &[u64; 3]) {
    let c = super::smp::id();
    unsafe {
        let g = &mut (*(&raw mut GDT)).0[c].0;
        g[TLS_MIN..TLS_MIN + 3].copy_from_slice(desc);
    }
}

/// Point this CPU's LDT at `table` (LDT_ENTRIES descriptors; None: no LDT).
pub fn set_ldt(table: Option<u64>) {
    let me = super::smp::this();
    // whatever another CPU asked for before is out of date now
    me.ldt_want.store(0, Ordering::Relaxed);
    unsafe {
        let g = &mut (*(&raw mut GDT)).0[me.id as usize].0;
        match table {
            Some(base) => {
                let limit = (LDT_ENTRIES * 8 - 1) as u64;
                g[10] = (limit & 0xffff) | ((base & 0xffffff) << 16) | (0x82u64 << 40) | (((limit >> 16) & 0xf) << 48) | (((base >> 24) & 0xff) << 56);
                g[11] = base >> 32;
                asm!("lldt {0:x}", in(reg) LDT_SEL as u64, options(nostack));
            }
            None => {
                if g[10] == 0 { return; }
                g[10] = 0; g[11] = 0;
                asm!("lldt {0:x}", in(reg) 0u64, options(nostack));
            }
        }
    }
}

// Loading a selector reads the descriptor and faults (#GP, #NP) if it is not
// one the user may have: the entry was cleared meanwhile, or the selector
// comes from a signal frame. Each load is the first instruction of a function
// so that `seg_fixup` knows it by its address; it then loads null instead.
//
// %gs: MOV writes the active base, which is the kernel's. The caller puts the
// kernel's base in the inactive MSR first, so if MOV faults GS is still right,
// and if it works SWAPGS exchanges the two (and an NMI in between sees one
// base of each kind, as everywhere else).
global_asm!(
    ".section .text",
    ".global seg_load_ds", "seg_load_ds:", "mov ds, edi", "jmp __x86_return_thunk",
    ".global seg_load_es", "seg_load_es:", "mov es, edi", "jmp __x86_return_thunk",
    ".global seg_load_fs", "seg_load_fs:", "mov fs, edi", "jmp __x86_return_thunk",
    ".global seg_load_gs", "seg_load_gs:", "mov gs, edi", "swapgs", "jmp __x86_return_thunk",
);
extern "C" { fn seg_load_ds(sel: u32); fn seg_load_es(sel: u32); fn seg_load_fs(sel: u32); fn seg_load_gs(sel: u32); }

/// A fault in ring 0: was it the load of a user's selector? Then retry with
/// a null one.
pub fn seg_fixup(tf: &mut super::idt::TrapFrame) -> bool {
    let at = [seg_load_ds, seg_load_es, seg_load_fs, seg_load_gs].map(|f| f as *const () as u64);
    if !at.contains(&tf.rip) { return false; }
    tf.rdi = 0;
    true
}

/// Does `sel` name a descriptor (0-3 are all null)?
pub fn is_null(sel: u16) -> bool { sel & !3 == 0 }
/// Ring 3 whatever the user wrote: a kernel segment then fails to load.
fn user_rpl(sel: u16) -> u32 { if is_null(sel) { sel as u32 } else { sel as u32 | 3 } }

/// Load the user's %fs. A null selector has the base `base` (arch_prctl);
/// any other has its descriptor's, and is always loaded: the same selector
/// may name another descriptor than the one the CPU has cached.
pub fn load_fs(sel: u16, base: u64) {
    unsafe {
        if !is_null(sel) || user_segs().0 != sel { seg_load_fs(user_rpl(sel)); }
        if is_null(user_segs().0) { super::cpu::wrmsr(0xC000_0100, base); }
    }
}

/// Load the user's %gs, as `load_fs`. The user's base waits in
/// KERNEL_GS_BASE for the SWAPGS on the way out.
pub fn load_gs(sel: u16, base: u64) {
    unsafe {
        if !is_null(sel) || user_segs().1 != sel {
            let on = super::cpu::interrupts_enabled();
            super::cpu::cli();
            super::cpu::wrmsr(0xC000_0102, super::cpu::rdmsr(0xC000_0101));
            seg_load_gs(user_rpl(sel));
            // a null load may keep the old base, here the kernel's: never leave it to the user
            if is_null(user_segs().1) { super::cpu::wrmsr(0xC000_0102, base); }
            if on { super::cpu::sti(); }
        } else { super::cpu::wrmsr(0xC000_0102, base); }
    }
}

/// Load the user's %ds and %es (the kernel itself does not use them).
pub fn load_ds_es(ds: u16, es: u16) {
    let (d, e) = user_ds_es();
    let stale = |sel: u16, live: u16| sel != live || !(is_null(sel) || sel == USER_DS);
    unsafe {
        if stale(ds, d) { seg_load_ds(user_rpl(ds)); }
        if stale(es, e) { seg_load_es(user_rpl(es)); }
    }
}

/// The user's %fs and %gs selectors (unchanged by kernel entry).
pub fn user_segs() -> (u16, u16) {
    let (f, g): (u64, u64);
    unsafe { asm!("mov {0:x}, fs", "mov {1:x}, gs", out(reg) f, out(reg) g, options(nomem, nostack, preserves_flags)); }
    (f as u16, g as u16)
}

/// The user's %ds and %es selectors.
pub fn user_ds_es() -> (u16, u16) {
    let (d, e): (u64, u64);
    unsafe { asm!("mov {0:x}, ds", "mov {1:x}, es", out(reg) d, out(reg) e, options(nomem, nostack, preserves_flags)); }
    (d as u16, e as u16)
}

/// A TLS or LDT descriptor changed: the CPU works on cached copies, so load
/// the user's selectors again (null if theirs is gone).
pub fn reload_user_segs() {
    let (f, g) = user_segs();
    let (d, e) = user_ds_es();
    load_ds_es(d, e);
    if !is_null(f) { load_fs(f, 0); }
    if !is_null(g) { load_gs(g, 0); }
}

/// A user segment descriptor from a Linux `struct user_desc` (base, limit,
/// flags), for the TLS entries and the LDT. None if it is refused:
///
/// * 16-bit segments (as a Linux kernel without CONFIG_X86_16BIT): IRETQ to a
///   16-bit stack segment restores only SP, so the program would see bits
///   16-31 of the kernel's stack pointer, and lose its own;
/// * conforming code, unless not present.
///
/// The `lm` bit (64-bit code) is ignored, as on Linux: code from the LDT is
/// always 32-bit.
pub fn desc_from_user(base: u32, limit: u32, flags: u32) -> Option<u64> {
    let seg_32bit = flags & 1 != 0;
    let contents = (flags >> 1) & 3;
    let read_exec_only = flags & 8 != 0;
    let limit_in_pages = flags & 16 != 0;
    let not_present = flags & 32 != 0;
    let useable = flags & 64 != 0;
    // an empty descriptor clears the entry (as Linux's LDT_empty)
    if base == 0 && limit == 0 && contents == 0 && read_exec_only && !seg_32bit && !limit_in_pages && not_present && !useable { return Some(0); }
    if !seg_32bit || (contents == 3 && !not_present) { return None; }
    let mut d: u64 = (limit as u64 & 0xffff) | ((base as u64 & 0xffffff) << 16) | (((limit as u64 >> 16) & 0xf) << 48) | (((base as u64) >> 24) << 56);
    let mut typ: u64 = 0x10 | ((contents as u64) << 2); // S=1, data/code type bits
    if !read_exec_only { typ |= 2; }
    typ |= 1; // accessed
    d |= (typ | (3 << 5) | if not_present { 0 } else { 0x80 }) << 40;
    if useable { d |= 1 << 52; }
    d |= 1 << 54;
    if limit_in_pages { d |= 1 << 55; }
    Some(d)
}

/// The same for set_thread_area and CLONE_SETTLS: data segments only, and
/// all zeroes clear the entry too (Linux's tls_desc_okay).
pub fn tls_desc(base: u32, limit: u32, flags: u32) -> Option<u64> {
    if base == 0 && limit == 0 && flags & 0x7f == 0 { return Some(0); }
    let d = desc_from_user(base, limit, flags)?;
    if d != 0 && ((flags >> 1) & 3 > 1 || flags & 32 != 0) { return None; }
    Some(d)
}
/// (programs set it through arch_prctl: the kernel knows it already)
pub fn thread_pointer() -> Option<u64> { None }
