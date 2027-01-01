//! Low level CPU helpers: port I/O, MSRs, control registers.
use core::arch::asm;

#[inline] pub unsafe fn outb(port: u16, v: u8) { asm!("out dx, al", in("dx") port, in("al") v, options(nomem, nostack, preserves_flags)); }
#[inline] pub unsafe fn inb(port: u16) -> u8 { let v: u8; asm!("in al, dx", out("al") v, in("dx") port, options(nomem, nostack, preserves_flags)); v }
#[inline] pub unsafe fn outw(port: u16, v: u16) { asm!("out dx, ax", in("dx") port, in("ax") v, options(nomem, nostack, preserves_flags)); }
#[inline] pub unsafe fn inw(port: u16) -> u16 { let v: u16; asm!("in ax, dx", out("ax") v, in("dx") port, options(nomem, nostack, preserves_flags)); v }
#[inline] pub unsafe fn outl(port: u16, v: u32) { asm!("out dx, eax", in("dx") port, in("eax") v, options(nomem, nostack, preserves_flags)); }
#[inline] pub unsafe fn inl(port: u16) -> u32 { let v: u32; asm!("in eax, dx", out("eax") v, in("dx") port, options(nomem, nostack, preserves_flags)); v }
#[inline] pub fn io_wait() { unsafe { outb(0x80, 0) } }

#[inline] pub unsafe fn rdmsr(msr: u32) -> u64 {
    let (lo, hi): (u32, u32);
    asm!("rdmsr", in("ecx") msr, out("eax") lo, out("edx") hi, options(nomem, nostack));
    ((hi as u64) << 32) | lo as u64
}
#[inline] pub unsafe fn wrmsr(msr: u32, v: u64) {
    asm!("wrmsr", in("ecx") msr, in("eax") v as u32, in("edx") (v >> 32) as u32, options(nomem, nostack));
}

// The same for a register that this processor may not have: the exception is
// noticed (trap.rs asks `msr_fault`), and the answer is that it failed.
core::arch::global_asm!(".pushsection .text.msr_try, \"ax\"",
    ".global msr_try_read, msr_try_write, msr_try_read_at, msr_try_write_at, msr_try_no",
    "msr_try_read:", "mov ecx, edi", "msr_try_read_at: rdmsr", "shl rdx, 32", "or rax, rdx", "mov edx, 1", "jmp __x86_return_thunk",
    "msr_try_write:", "mov ecx, edi", "mov rax, rsi", "mov rdx, rsi", "shr rdx, 32", "msr_try_write_at: wrmsr", "mov edx, 1", "jmp __x86_return_thunk",
    "msr_try_no: xor eax, eax", "xor edx, edx", "jmp __x86_return_thunk", ".popsection");
#[repr(C)] struct Got(u64, u64);
extern "C" { fn msr_try_read(msr: u32) -> Got; fn msr_try_write(msr: u32, v: u64) -> Got; fn msr_try_read_at(); fn msr_try_write_at(); fn msr_try_no(); }
pub fn rdmsr_try(msr: u32) -> Option<u64> { let g = unsafe { msr_try_read(msr) }; (g.1 != 0).then_some(g.0) }
pub fn wrmsr_try(msr: u32, v: u64) -> bool { unsafe { msr_try_write(msr, v) }.1 != 0 }
/// Where to go on after a general protection fault at `rip`, if it was one of these.
pub fn msr_fault(rip: u64) -> Option<u64> { (rip == msr_try_read_at as *const () as u64 || rip == msr_try_write_at as *const () as u64).then_some(msr_try_no as *const () as u64) }

#[inline] pub fn read_cr3() -> u64 { let v: u64; unsafe { asm!("mov {}, cr3", out(reg) v, options(nomem, nostack)); } v }
#[inline] pub unsafe fn write_cr3(v: u64) { asm!("mov cr3, {}", in(reg) v, options(nostack)); }
#[inline] pub fn read_cr2() -> u64 { let v: u64; unsafe { asm!("mov {}, cr2", out(reg) v, options(nomem, nostack)); } v }
#[inline] pub fn read_cr0() -> u64 { let v: u64; unsafe { asm!("mov {}, cr0", out(reg) v, options(nomem, nostack)); } v }
#[inline] pub unsafe fn write_cr0(v: u64) { asm!("mov cr0, {}", in(reg) v, options(nostack)); }
#[inline] pub fn read_cr4() -> u64 { let v: u64; unsafe { asm!("mov {}, cr4", out(reg) v, options(nomem, nostack)); } v }
/// The debug registers of the program that runs next (0-3 places, 7 what is
/// watched there); most have none.
#[inline] pub fn set_debug(d: Option<&[u64; 8]>) {
    let c = super::smp::this();
    if d.is_none() && !c.debug { return; }
    unsafe {
        asm!("mov dr7, {}", in(reg) 0x400u64, options(nomem, nostack));
        c.debug = d.is_some();
        if let Some(d) = d {
            asm!("mov dr0, {}", "mov dr1, {}", "mov dr2, {}", "mov dr3, {}", in(reg) d[0], in(reg) d[1], in(reg) d[2], in(reg) d[3], options(nomem, nostack));
            asm!("mov dr7, {}", in(reg) d[7] | 0x400, options(nomem, nostack));
        }
    }
}
/// Why the debug exception came: bits 0-3 which place, 14 a single step.
pub fn debug_cause() -> u64 {
    let v: u64;
    unsafe { asm!("mov {}, dr6", out(reg) v, options(nomem, nostack)); asm!("mov dr6, {}", in(reg) 0xffff_0ff0u64, options(nomem, nostack)); }
    v ^ 0xffff_0ff0
}
/// May a program have this as its debug register `i`?
pub fn debug_ok(d: &[u64; 8]) -> bool {
    if d[7] >> 32 != 0 { return false; }
    (0..4).all(|i| {
        if d[i] >= crate::mm::paging::USER_TOP { return false; }
        if d[7] >> (2 * i) & 3 == 0 { return true; }
        // what: 0 execute, 1 write, 2 a port, 3 read or write; how long - 1
        let (what, len) = (d[7] >> (16 + 4 * i) & 3, d[7] >> (18 + 4 * i) & 3);
        match what { 0 => len == 0, 2 => false, _ => d[i] & [0, 1, 7, 3][len as usize] == 0 }
    })
}

/// May the program that runs next read the time stamp counter?
#[inline] pub fn allow_tsc(yes: bool) {
    let c = super::smp::this();
    if c.no_tsc != yes { return; }
    c.no_tsc = !yes;
    unsafe { write_cr4(read_cr4() & !(1 << 2) | if yes { 0 } else { 1 << 2 }); }
}
#[inline] pub unsafe fn write_cr4(v: u64) { asm!("mov cr4, {}", in(reg) v, options(nostack)); }
pub use super::gate::{changed, flush_kernel, flush_space, invlpg, load_space, loaded, set_curproc, set_own_block};

#[inline] pub fn rdtsc() -> u64 {
    let (lo, hi): (u32, u32);
    unsafe { asm!("rdtsc", out("eax") lo, out("edx") hi, options(nomem, nostack)); }
    ((hi as u64) << 32) | lo as u64
}

#[inline] pub fn cli() { unsafe { asm!("cli", options(nomem, nostack)); } }
/// Interrupts off; true if they were on (give it back to `irq_restore`).
#[inline] pub fn irq_save() -> bool { let on = interrupts_enabled(); cli(); on }
#[inline] pub fn irq_restore(on: bool) { if on { sti(); } }
#[inline] pub fn sti() { unsafe { asm!("sti", options(nomem, nostack)); } }
#[inline] pub fn hlt() { unsafe { asm!("hlt", options(nomem, nostack)); } }
#[inline] pub fn interrupts_enabled() -> bool {
    let f: u64; unsafe { asm!("pushfq; pop {}", out(reg) f, options(nomem)); } f & 0x200 != 0
}

pub fn halt_forever() -> ! { loop { cli(); hlt(); } }

/// Numbers of the core this processor is part of and of the cache it shares with
/// others, and whether it is one of the small ones beside larger ones. (Its own
/// answers: CPUID tells about the processor that asks.)
pub fn place(id: u32) -> (u32, u32, bool) {
    let (top, more) = (cpuid(0, 0).eax, cpuid(0x8000_0000, 0).eax);
    // threads, cores: how many bits of the number tell them apart
    let of = [0x1f, 0xb].into_iter().find(|l| top >= *l && cpuid(*l, 0).ebx & 0xffff != 0).map(|l| cpuid(l, 0));
    let (id, thread) = match of { Some(r) => (r.edx, if r.ecx >> 8 & 255 == 1 { r.eax & 31 } else { 0 }), None => (id, 0) };
    // the last cache (AMD has a list of its own of the same form)
    let list = if more >= 0x8000_001d && cpuid(0x8000_0001, 0).ecx & 1 << 22 != 0 { 0x8000_001d } else if top >= 4 { 4 } else { 0 };
    let mut users = 1;
    for i in 0..8 { let r = if list == 0 { break } else { cpuid(list, i).eax }; if r & 31 == 0 { break; } if r & 31 != 2 { users = (r >> 14 & 0xfff) + 1; } }
    let mixed = top >= 0x1a && cpuid(7, 0).edx & 1 << 15 != 0;
    (id >> thread, id >> users.next_power_of_two().trailing_zeros(), mixed && cpuid(0x1a, 0).eax >> 24 == 0x20)
}

pub struct CpuidResult { pub eax: u32, pub ebx: u32, pub ecx: u32, pub edx: u32 }
pub fn cpuid(leaf: u32, sub: u32) -> CpuidResult {
    let r = unsafe { core::arch::x86_64::__cpuid_count(leaf, sub) };
    CpuidResult { eax: r.eax, ebx: r.ebx, ecx: r.ecx, edx: r.edx }
}

/// CPU brand string (e.g. "AMD Ryzen 7 5800X 8-Core Processor").
pub fn brand_string(buf: &mut [u8; 48]) -> &str {
    if cpuid(0x8000_0000, 0).eax < 0x8000_0004 { return "unknown x86_64 CPU"; }
    for i in 0..3u32 {
        let r = cpuid(0x8000_0002 + i, 0);
        for (j, reg) in [r.eax, r.ebx, r.ecx, r.edx].iter().enumerate() {
            let o = (i as usize) * 16 + j * 4;
            buf[o..o + 4].copy_from_slice(&reg.to_le_bytes());
        }
    }
    let end = buf.iter().position(|&b| b == 0).unwrap_or(48);
    core::str::from_utf8(&buf[..end]).unwrap_or("?").trim()
}

pub fn vendor(buf: &mut [u8; 12]) -> &str {
    let r = cpuid(0, 0);
    buf[0..4].copy_from_slice(&r.ebx.to_le_bytes());
    buf[4..8].copy_from_slice(&r.edx.to_le_bytes());
    buf[8..12].copy_from_slice(&r.ecx.to_le_bytes());
    core::str::from_utf8(buf).unwrap_or("?")
}

/// Enable modern CPU protection features when available:
/// write-protect in ring 0, NX, SMEP, SMAP is left off (we copy user memory directly), UMIP.
pub fn enable_features() -> (bool, bool, bool) {
    unsafe {
        write_cr0(read_cr0() | (1 << 16)); // WP
        let ext = cpuid(0x8000_0001, 0);
        let nx = ext.edx & (1 << 20) != 0;
        if nx { wrmsr(0xC000_0080, rdmsr(0xC000_0080) | (1 << 11)); }
        let l7 = cpuid(7, 0);
        let smep = l7.ebx & (1 << 7) != 0;
        let umip = l7.ecx & (1 << 2) != 0;
        let mut cr4 = read_cr4();
        if smep { cr4 |= 1 << 20; }
        if umip { cr4 |= 1 << 11; }
        // FSGSBASE off, whatever the firmware left: user bases come from
        // arch_prctl and descriptors only, so the kernel knows them and they
        // are never in the upper half (the NMI entry relies on it)
        cr4 &= !(1 << 16);
        write_cr4(cr4);
        (nx, smep, umip)
    }
}

/// Hardware random number (RDRAND) when supported.
pub fn rdrand() -> Option<u64> {
    if cpuid(1, 0).ecx & (1 << 30) == 0 { return None; }
    let v: u64; let ok: u8;
    unsafe { asm!("rdrand {}", "setc {}", out(reg) v, out(reg_byte) ok, options(nomem, nostack)); }
    if ok != 0 { Some(v) } else { None }
}

/// No breakpoints of the debug registers.
pub fn disarm() { unsafe { asm!("mov dr7, {0}", "mov dr6, {0}", in(reg) 0u64, options(nomem, nostack)); } }

/// Programs' memory may be touched by the kernel from now on, or not (SMAP).
#[inline(always)] pub unsafe fn open_user() { asm!("stac", options(nomem, nostack)); }
#[inline(always)] pub unsafe fn close_user() { asm!("clac", options(nomem, nostack)); }
#[inline(always)] pub fn user_open() -> bool { let f: u64; unsafe { asm!("pushfq", "pop {}", out(reg) f, options(nomem)); } f & 1 << 18 != 0 }
/// Has the processor such a thing? And switch it on.
pub fn can_close_user() -> bool { cpuid(7, 0).ebx & 1 << 20 != 0 }
pub fn guard_user() { unsafe { write_cr4(read_cr4() | 1 << 21); } }
/// Are pages that may not be executed known here?
pub fn has_nx() -> bool { unsafe { rdmsr(0xC000_0080) & 1 << 11 != 0 } }
/// The frame pointer of who asks.
#[inline(always)] pub fn frame_pointer() -> u64 { let v: u64; unsafe { asm!("mov {}, rbp", out(reg) v, options(nomem, nostack)); } v }
/// All caches to memory.
pub fn flush_caches() { unsafe { asm!("wbinvd", options(nostack)); } }
/// As if another processor had called this one (smp::IPI_RESCHED). There is
/// nothing for the local APIC to end then, which it ignores.
pub fn call_self(_: u32) { unsafe { asm!("int 0xF1"); } }
/// Interrupts on and sleep until one comes, with none lost in between.
#[inline] pub fn sti_hlt() { unsafe { asm!("sti", "hlt", options(nostack)); } }
/// Sleep as deep as `hint` says until `line` is written to or, with `irqs`, an
/// interrupt comes (one after `sti` is taken only when `mwait` has begun).
pub fn nap(line: *const u8, hint: u32, irqs: bool) {
    unsafe {
        asm!("monitor", in("rax") line, in("ecx") 0, in("edx") 0, options(nostack));
        if irqs { asm!("sti", "mwait", in("eax") hint, in("ecx") 1, options(nostack)); } else { asm!("mwait", in("eax") hint, in("ecx") 0, options(nostack)); }
    }
}
/// The last way to start again: a fault that nothing can handle.
pub unsafe fn reset() { let null: [u8; 10] = [0; 10]; asm!("lidt [{}]", "int3", in(reg) &null); }

/// The block of this processor (smp::PerCpu).
#[inline(always)] pub fn own_block() -> u64 { let p: u64; unsafe { asm!("mov {}, gs:[24]", out(reg) p, options(nostack, readonly, preserves_flags)); } p }
/// Number of the microcode that is loaded.
pub fn microcode() -> u32 { unsafe { wrmsr(0x8B, 0); cpuid(1, 0); (rdmsr(0x8B) >> 32) as u32 } }

/// Control registers, for the other processors.
#[derive(Clone, Copy)]
pub struct Modes { cr0: u64, cr4: u64, efer: u64, pat: u64 }
pub fn modes() -> Modes { unsafe { Modes { cr0: read_cr0(), cr4: read_cr4(), efer: rdmsr(0xC000_0080), pat: rdmsr(0x277) } } }
pub unsafe fn set_modes(m: &Modes) {
    write_cr3(crate::mm::paging::kernel_pml4());
    wrmsr(0xC000_0080, m.efer);
    write_cr0(m.cr0);
    write_cr4(m.cr4);
    wrmsr(0x277, m.pat);
}

/// Does what one processor forgets of the page tables reach the others by
/// itself? Here it takes an interrupt (smp::flush_tlb_others).
pub const TLB_SHARED: bool = false;
pub fn flush_everywhere() {}

/// One table for the kernel's half and the program's.
pub const ONE_TABLE: bool = true;
/// The kernel's table, as the loader left it.
pub fn kernel_table() -> u64 { read_cr3() }

/// Call the C function at `go` with `arg` on another stack.
pub unsafe fn call_on(top: usize, go: usize, arg: usize) {
    asm!("mov r12, rsp", "mov rsp, {top}", "call {go}", "mov rsp, r12", top = in(reg) top, go = in(reg) go, in("rdi") arg, out("r12") _, clobber_abi("C"));
}
/// Instructions for AES?
pub fn has_aes() -> bool { cpuid(1, 0).ecx & 1 << 25 != 0 }

/// The order of memory that a device reads and writes too: what is before
/// this is seen before what comes after, both ways.
#[inline] pub fn dma_mb() { core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst); }

/// Registers of devices in memory. (Everything arrives in the order it was
/// written here; on other processors that has to be asked for.)
#[inline(always)] pub unsafe fn mmio_read<T: Copy>(at: *const T) -> T { core::ptr::read_volatile(at) }
#[inline(always)] pub unsafe fn mmio_write<T: Copy>(at: *mut T, v: T) { core::ptr::write_volatile(at, v) }
/// The message with which PCI function `rid` raises `vector`: where, and what.
pub fn message(vector: u8, _rid: u32) -> Option<(u64, u32)> { Some((0xFEE0_0000 | (super::lapic::id() as u64 & 0xFF) << 12, vector as u32)) }
