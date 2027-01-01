//! Low level helpers: system registers, translation tables, interrupts, and
//! the window through which PCI devices have ports.
use core::arch::asm;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

macro_rules! sysreg {
    (read $r:literal) => {{ let v: u64; #[allow(unused_unsafe)] unsafe { core::arch::asm!(concat!("mrs {}, ", $r), out(reg) v, options(nomem, nostack, preserves_flags)); } v }};
    (write $r:literal, $v:expr) => {{ let v: u64 = $v; #[allow(unused_unsafe)] unsafe { core::arch::asm!(concat!("msr ", $r, ", {}"), in(reg) v, options(nostack, preserves_flags)); } }};
}
pub(crate) use sysreg;

// ---------------------------------------------------------------- ports

/// Where the ports of PCI devices are in memory (the host bridge's window),
/// and how many. Those below 0x1000 are the PC's own devices, which are not
/// here: they read as a bus with nobody on it.
static PORTS: AtomicU64 = AtomicU64::new(0);
static PORTS_N: AtomicU64 = AtomicU64::new(0);
pub fn set_ports(virt: u64, len: u64) { PORTS_N.store(len, Ordering::Relaxed); PORTS.store(virt, Ordering::Release); }
#[inline] fn port<T>(p: u16) -> Option<*mut T> {
    let at = PORTS.load(Ordering::Acquire);
    (at != 0 && p >= 0x1000 && (p as u64) < PORTS_N.load(Ordering::Relaxed)).then_some((at + p as u64) as *mut T)
}
#[inline] pub unsafe fn outb(p: u16, v: u8) { if let Some(a) = port(p) { mb(); core::ptr::write_volatile(a, v); } }
#[inline] pub unsafe fn inb(p: u16) -> u8 { port(p).map_or(!0, |a| { let v = core::ptr::read_volatile(a); mb(); v }) }
#[inline] pub unsafe fn outw(p: u16, v: u16) { if let Some(a) = port(p) { mb(); core::ptr::write_volatile(a, v); } }
#[inline] pub unsafe fn inw(p: u16) -> u16 { port(p).map_or(!0, |a| { let v = core::ptr::read_volatile(a); mb(); v }) }
#[inline] pub unsafe fn outl(p: u16, v: u32) { if let Some(a) = port(p) { mb(); core::ptr::write_volatile(a, v); } }
#[inline] pub unsafe fn inl(p: u16) -> u32 { port(p).map_or(!0, |a| { let v = core::ptr::read_volatile(a); mb(); v }) }
#[inline] pub fn io_wait() {}

/// The order of memory that a device reads and writes too: what is before
/// this is seen before what comes after, both ways.
#[inline] pub fn dma_mb() { unsafe { asm!("dmb osh", options(nostack, preserves_flags)); } }
/// Everything written so far is seen by devices before what comes next.
#[inline] pub fn mb() { unsafe { asm!("dsb sy", options(nostack, preserves_flags)); } }

// ---------------------------------------------------------------- memory

/// The kernel's own half has a register to itself (TTBR1); a program's is in
/// TTBR0. "The kernel's table" for a processor with no program stands for an
/// empty one there.
#[repr(C, align(4096))]
struct Empty([u64; 512]);
static EMPTY: Empty = Empty([0; 512]);
static EMPTY_AT: AtomicU64 = AtomicU64::new(0);
const ROOT: u64 = 0x0000_ffff_ffff_f000;

/// The table of the kernel's half.
pub fn kernel_root() -> u64 { sysreg!(read "ttbr1_el1") & ROOT }
#[inline] pub fn read_cr3() -> u64 {
    let v = sysreg!(read "ttbr0_el1") & ROOT;
    if v == EMPTY_AT.load(Ordering::Relaxed) || v == 0 { kernel_root() } else { v }
}
/// Another program's memory, or the same again: then the processor forgets
/// what it remembers of it.
#[inline] pub unsafe fn write_cr3(v: u64) {
    let v = if v & ROOT == kernel_root() { EMPTY_AT.load(Ordering::Relaxed) } else { v & ROOT };
    asm!("dsb ishst", "msr ttbr0_el1, {}", "isb", "tlbi vmalle1", "dsb nsh", "isb", in(reg) v, options(nostack, preserves_flags));
}
/// Every processor forgets the page at `addr` (the hardware tells the others).
#[inline] pub unsafe fn invlpg(addr: u64) { asm!("dsb ishst", "tlbi vaae1is, {}", "dsb ish", "isb", in(reg) addr >> 12 & 0xfff_ffff_ffff, options(nostack, preserves_flags)); }
/// (Names as on PCs, gate.rs: there address spaces have numbers.)
#[inline(always)] pub fn changed(_: u64) {}
#[inline] pub fn loaded() -> u64 { read_cr3() }
pub fn flush_space() { unsafe { write_cr3(read_cr3()); } }
pub fn flush_kernel() { unsafe { write_cr3(read_cr3()); } }
#[inline] pub fn load_space(t: u64) {
    if read_cr3() & !0xfff != t { unsafe { write_cr3(t); } }
    super::smp::this().cr3.store(t, Ordering::Release);
}
#[inline(always)] pub fn set_curproc(_: u64) {}
/// Every processor forgets all pages.
#[inline] pub fn flush_everywhere() { unsafe { asm!("dsb ishst", "tlbi vmalle1is", "dsb ish", "isb", options(nostack, preserves_flags)); } }

/// The smallest line of the data and of the instruction cache.
fn lines() -> (u64, u64) { let c = sysreg!(read "ctr_el0"); (4 << (c >> 16 & 15), 4 << (c & 15)) }
/// The frame at `phys` holds instructions now: what was written goes to where
/// instructions are fetched from, and old ones are forgotten.
pub fn sync_code(phys: u64) { sync_code_at(crate::mm::phys_to_virt(phys) as u64, 4096); }
pub fn sync_code_at(start: u64, len: u64) {
    let c = sysreg!(read "ctr_el0");
    let (d, i) = lines();
    unsafe {
        // (IDC, DIC: processors that need the one or the other no more)
        if c >> 28 & 1 == 0 { let mut a = start & !(d - 1); while a < start + len { asm!("dc cvau, {}", in(reg) a, options(nostack, preserves_flags)); a += d; } }
        asm!("dsb ish", options(nostack, preserves_flags));
        if c >> 29 & 1 == 0 {
            // (an instruction cache may be indexed by the address a program
            // uses: all of it)
            let _ = i;
            asm!("ic ialluis", "dsb ish", options(nostack, preserves_flags));
        }
        asm!("isb", options(nostack, preserves_flags));
    }
}
/// Write back (and forget) what the caches hold of [virt, virt + len), for a
/// device that does not look into them.
pub fn clean_range(virt: u64, len: u64) {
    let (d, _) = lines();
    let mut a = virt & !(d - 1);
    while a < virt + len { unsafe { asm!("dc civac, {}", in(reg) a, options(nostack, preserves_flags)); } a += d; }
    mb();
}

/// MAIR_EL1: ordinary memory, registers of devices, memory that gathers
/// writes (mm/pte.rs names them by these places). The loader's tables use
/// places of its own choice: they get what we have at first and are written
/// anew below.
const MAIR: u64 = 0xff | 0x04 << 8 | 0x44 << 16;

/// The tables the loader made name kinds of memory by its own places in MAIR:
/// give every entry ours. Runs once, on the loader's stack, with nothing else
/// at work.
pub fn own_memory_kinds() {
    let theirs = sysreg!(read "mair_el1");
    let kind = |i: u64| match theirs >> (i * 8) & 0xff { 0xff => 0u64, v if v & 0xf0 == 0 => 1, 0x44 => 2, _ => 0 };
    // first only the entries that change, through a value of MAIR where both
    // old and new places are right, if there is one: with Limine there is
    if theirs & 0xff_ffff == MAIR { return; }
    fn walk(t: u64, level: u32, kind: &dyn Fn(u64) -> u64) {
        let t = unsafe { &mut *(crate::mm::phys_to_virt(t) as *mut [u64; 512]) };
        for e in t.iter_mut() {
            if *e & 1 == 0 { continue; }
            if level < 3 && *e & 2 != 0 { walk(*e & ROOT, level + 1, kind); continue; }
            *e = *e & !(7 << 2) | kind(*e >> 2 & 7) << 2;
        }
    }
    let root = kernel_root();
    unsafe {
        // everything stays ordinary memory while the entries are changed
        sysreg!(write "mair_el1", 0xffff_ffff_ffff_ffff);
        asm!("isb", options(nostack));
        flush_everywhere();
        walk(root, 0, &kind);
        asm!("dsb ish", options(nostack));
        sysreg!(write "mair_el1", MAIR);
        asm!("isb", options(nostack));
        flush_everywhere();
    }
}

/// The registers of a processor that say how memory looks, taken from the
/// first one for the others.
#[derive(Clone, Copy)]
pub struct Modes { pub mair: u64, pub tcr: u64, pub ttbr1: u64, pub sctlr: u64 }
pub fn modes() -> Modes { Modes { mair: sysreg!(read "mair_el1"), tcr: sysreg!(read "tcr_el1"), ttbr1: sysreg!(read "ttbr1_el1"), sctlr: sysreg!(read "sctlr_el1") } }
pub unsafe fn set_modes(m: &Modes) {
    sysreg!(write "cpacr_el1", 3 << 20);
    sysreg!(write "cntkctl_el1", 1 << 1);
    sysreg!(write "mdscr_el1", 0);
    asm!("dsb ish", "msr mair_el1, {0}", "msr tcr_el1, {1}", "msr ttbr1_el1, {2}", "isb", "tlbi vmalle1", "dsb nsh", "isb", "msr sctlr_el1, {3}", "isb",
        in(reg) m.mair, in(reg) m.tcr, in(reg) m.ttbr1, in(reg) m.sctlr, options(nostack));
    write_cr3(kernel_root());
    if m.sctlr & 1 << 23 == 0 { close_user(); }
}

// what x86 code asks for; there is nothing like it here
pub fn read_cr0() -> u64 { 0 }
pub fn read_cr4() -> u64 { 0 }
/// Where the last fault was.
#[inline] pub fn read_cr2() -> u64 { sysreg!(read "far_el1") }

// ---------------------------------------------------------------- time

/// The system counter: the same on every processor, at the rate of
/// CNTFRQ_EL0 (24 MHz to 1 GHz).
#[inline] pub fn allow_tsc(_: bool) {}
#[inline] pub fn set_debug(_: Option<&[u64; 8]>) {}
pub fn debug_cause() -> u64 { 0 }
pub fn debug_ok(_: &[u64; 8]) -> bool { false }
#[inline] pub fn rdtsc() -> u64 {
    let v: u64;
    unsafe { asm!("isb", "mrs {}, cntvct_el0", out(reg) v, options(nomem, nostack, preserves_flags)); }
    v
}

// ---------------------------------------------------------------- interrupts

#[inline] pub fn cli() { unsafe { asm!("msr daifset, #3", options(nomem, nostack, preserves_flags)); } }
#[inline] pub fn sti() { unsafe { asm!("msr daifclr, #3", options(nomem, nostack, preserves_flags)); } }
/// Interrupts off; true if they were on (give it back to `irq_restore`).
#[inline] pub fn irq_save() -> bool { let on = interrupts_enabled(); cli(); on }
#[inline] pub fn irq_restore(on: bool) { if on { sti(); } }
/// Sleep until an interrupt, also one that is masked.
#[inline] pub fn hlt() { unsafe { asm!("dsb sy", "wfi", options(nomem, nostack, preserves_flags)); } }
#[inline] pub fn interrupts_enabled() -> bool { sysreg!(read "daif") & 0x80 == 0 }
pub fn halt_forever() -> ! { loop { cli(); hlt(); } }

// ---------------------------------------------------------------- what it is

/// "ARM Cortex-A76", as far as the number says so.
pub fn brand_string(buf: &mut [u8; 48]) -> &str {
    let name = name_of(sysreg!(read "midr_el1"));
    let n = name.len().min(48);
    buf[..n].copy_from_slice(&name.as_bytes()[..n]);
    core::str::from_utf8(&buf[..n]).unwrap_or("?")
}
fn name_of(m: u64) -> &'static str {
    let (maker, part) = (m >> 24 & 0xff, m >> 4 & 0xfff);
    match (maker, part) {
        (0x41, 0xd03) => "ARM Cortex-A53", (0x41, 0xd05) => "ARM Cortex-A55", (0x41, 0xd07) => "ARM Cortex-A57", (0x41, 0xd08) => "ARM Cortex-A72", (0x41, 0xd09) => "ARM Cortex-A73",
        (0x41, 0xd0a) => "ARM Cortex-A75", (0x41, 0xd0b) => "ARM Cortex-A76", (0x41, 0xd0c) => "ARM Neoverse N1", (0x41, 0xd0d) => "ARM Cortex-A77", (0x41, 0xd40) => "ARM Neoverse V1",
        (0x41, 0xd41) => "ARM Cortex-A78", (0x41, 0xd44) => "ARM Cortex-X1", (0x41, 0xd46) => "ARM Cortex-A510", (0x41, 0xd47) => "ARM Cortex-A710", (0x41, 0xd48) => "ARM Cortex-X2",
        (0x41, 0xd49) => "ARM Neoverse N2", (0x41, 0xd4d) => "ARM Cortex-A715", (0x41, 0xd4e) => "ARM Cortex-X3", (0x41, 0xd4f) => "ARM Neoverse V2",
        (0x51, 0x001) => "Qualcomm Oryon", (0x51, _) => "Qualcomm processor", (0x61, _) => "Apple processor", (0xc0, _) => "Ampere processor", (0, _) => "64-bit ARM processor (emulated)", _ => "64-bit ARM processor",
    }
}
pub fn vendor(buf: &mut [u8; 12]) -> &str {
    let m = sysreg!(read "midr_el1");
    let s = alloc::format!("{:#010x}", m & 0xffff_ffff);
    buf[..10].copy_from_slice(&s.as_bytes()[..10]);
    core::str::from_utf8(&buf[..10]).unwrap_or("?")
}

pub struct CpuidResult { pub eax: u32, pub ebx: u32, pub ecx: u32, pub edx: u32 }
/// (PCs only: a processor that has none of what is asked for)
/// Numbers of the core this processor is part of and of the cache it shares, and
/// whether it is a small one (not looked for here).
pub fn place(id: u32) -> (u32, u32, bool) { (id, 0, false) }
pub fn cpuid(_: u32, _: u32) -> CpuidResult { CpuidResult { eax: 0, ebx: 0, ecx: 0, edx: 0 } }
pub unsafe fn rdmsr(_: u32) -> u64 { 0 }
pub fn rdmsr_try(_: u32) -> Option<u64> { None }
pub fn wrmsr_try(_: u32, _: u64) -> bool { false }
pub fn msr_fault(_: u64) -> Option<u64> { None }
pub unsafe fn wrmsr(_: u32, _: u64) {}

static HAS_PAN: AtomicBool = AtomicBool::new(false);
pub fn has_pan() -> bool { HAS_PAN.load(Ordering::Relaxed) }

/// Turn on what protects the kernel, on every processor: it never writes to
/// what is read-only, never runs what programs can write, and does not touch
/// their memory by accident. (never executable for programs, never for the
/// kernel, no access by accident: the three answers)
pub fn enable_features() -> (bool, bool, bool) {
    if EMPTY_AT.load(Ordering::Relaxed) == 0 {
        let at = crate::limine::EXECUTABLE_ADDRESS.response().map_or(0, |r| &raw const EMPTY as u64 - r.virtual_base + r.physical_base);
        EMPTY_AT.store(at, Ordering::Relaxed);
        own_memory_kinds();
    }
    let mut s = sysreg!(read "sctlr_el1");
    s |= 1 << 14 | 1 << 15 | 1 << 26; // programs clean caches (DC, CTR, IC) themselves
    s |= 1 << 16 | 1 << 18;           // and may wait (WFI, WFE)
    s &= !(1 << 1 | 1 << 19 | 1 << 24 | 1 << 25); // unaligned access, writable code (JIT), little endian
    let pan = sysreg!(read "id_aa64mmfr1_el1") >> 20 & 15 != 0;
    s |= 1 << 23;                     // (`guard_user` closes programs' memory)
    sysreg!(write "sctlr_el1", s);
    HAS_PAN.store(pan, Ordering::Relaxed);
    // programs read the counter themselves, nothing else of the timer; the
    // registers for floating point are theirs too
    sysreg!(write "cntkctl_el1", 1 << 1);
    sysreg!(write "cpacr_el1", 3 << 20);
    sysreg!(write "tpidr_el0", 0);
    sysreg!(write "mdscr_el1", 0);
    unsafe { asm!("isb", options(nostack)); write_cr3(kernel_root()); }
    (true, true, pan)
}

/// A random number of the hardware, if it has one; or of the firmware or the
/// host (TRNG_RND64).
pub fn rdrand() -> Option<u64> {
    if sysreg!(read "id_aa64isar0_el1") >> 60 & 15 == 0 {
        static KNOWN: AtomicU64 = AtomicU64::new(0);
        if KNOWN.load(Ordering::Relaxed) == 0 { KNOWN.store(if super::tables::psci() && firmware(0x8400_0050, 0).0 as i32 >= 0x1_0000 { 2 } else { 1 }, Ordering::Relaxed); }
        if KNOWN.load(Ordering::Relaxed) == 1 { return None; }
        let (e, _, _, v) = firmware(0xC400_0053, 64);
        return (e == 0).then_some(v);
    }
    let (v, ok): (u64, u64);
    unsafe { asm!("mrs {}, s3_3_c2_c4_0", "cset {}, ne", out(reg) v, out(reg) ok, options(nomem, nostack)); }
    (ok != 0).then_some(v)
}

/// MIDR_EL1 of every processor: they need not be the same.
pub static KIND: [AtomicU64; crate::arch::smp::MAX_CPUS] = [const { AtomicU64::new(0) }; crate::arch::smp::MAX_CPUS];
pub fn note_kind() { KIND[crate::arch::smp::id()].store(sysreg!(read "midr_el1"), Ordering::Relaxed); }

/// /proc/cpuinfo, as Linux writes it for ARM (and the name).
pub fn describe(s: &mut alloc::string::String) {
    use core::fmt::Write;
    const NAMES: [&str; 32] = ["fp", "asimd", "evtstrm", "aes", "pmull", "sha1", "sha2", "crc32", "atomics", "fphp", "asimdhp", "cpuid", "asimdrdm", "jscvt", "fcma", "lrcpc",
        "dcpop", "sha3", "sm3", "sm4", "asimddp", "sha512", "sve", "asimdfhm", "dit", "uscat", "ilrcpc", "flagm", "ssbs", "sb", "paca", "pacg"];
    let caps = hwcap().0;
    let mut f = alloc::string::String::new();
    for (i, n) in NAMES.iter().enumerate() { if caps >> i & 1 != 0 { if !f.is_empty() { f.push(' '); } f.push_str(n); } }
    let hz = sysreg!(read "cntfrq_el0");
    for i in 0..crate::arch::smp::count() {
        let m = KIND[i].load(Ordering::Relaxed);
        let _ = writeln!(s, "processor\t: {}\nmodel name\t: {}\nBogoMIPS\t: {}.{:02}\nFeatures\t: {}", i, name_of(m), hz / 500_000, hz / 5000 % 100, f);
        let _ = writeln!(s, "CPU implementer\t: {:#04x}\nCPU architecture: 8\nCPU variant\t: {:#x}\nCPU part\t: {:#05x}\nCPU revision\t: {}\n", m >> 24 & 0xff, m >> 20 & 15, m >> 4 & 0xfff, m & 15);
    }
}

/// A program read a register that says what the processor can do. Those are
/// the kernel's, but HWCAP_CPUID promises an answer: what programs may use.
/// (op1, CRn, CRm and op2 of `mrs`; None: not one of them)
pub fn told(op1: u32, crn: u32, crm: u32, op2: u32) -> Option<u64> {
    if op1 != 0 || crn != 0 || crm > 7 { return None; }
    // fields of 4 bits that stay
    let keep = |v: u64, at: &[u32]| at.iter().fold(0, |r, a| r | v & 15 << a);
    Some(match (crm, op2) {
        (0, 0) => sysreg!(read "midr_el1"),
        (0, 5) => 1 << 31,
        (0, 6) => sysreg!(read "revidr_el1"),
        (0, _) => return None,
        // levels: 64-bit programs only
        (4, 0) => 0x11 | keep(sysreg!(read "id_aa64pfr0_el1"), &[16, 20, 48]),
        (5, 0) => 6,
        (6, 0) => keep(sysreg!(read "id_aa64isar0_el1"), &[4, 8, 12, 16, 20, 28, 32, 36, 40, 44, 48, 52]),
        (6, 1) => keep(sysreg!(read "id_aa64isar1_el1"), &[0, 12, 16, 20, 36]),
        _ => 0,
    })
}

/// What programs learn of the processor (AT_HWCAP, AT_HWCAP2), as on Linux.
pub fn hwcap() -> (u64, u64) {
    let f = |r: u64, at: u32| r >> at & 15;
    let (i0, i1, p0) = (sysreg!(read "id_aa64isar0_el1"), sysreg!(read "id_aa64isar1_el1"), sysreg!(read "id_aa64pfr0_el1"));
    let mut h = 0u64;
    let mut put = |yes: bool, bit: u32| if yes { h |= 1 << bit };
    let (fp, simd) = (f(p0, 16), f(p0, 20));
    put(fp != 15, 0); put(simd != 15, 1); put(true, 2);
    put(f(i0, 4) >= 1, 3); put(f(i0, 4) >= 2, 4); put(f(i0, 8) >= 1, 5); put(f(i0, 12) >= 1, 6); put(f(i0, 16) >= 1, 7); put(f(i0, 20) >= 2, 8);
    put(fp == 1, 9); put(simd == 1, 10); put(true, 11); put(f(i0, 28) >= 1, 12); put(f(i1, 12) >= 1, 13); put(f(i1, 16) >= 1, 14); put(f(i1, 20) >= 1, 15); put(f(i1, 0) >= 1, 16);
    put(f(i0, 32) >= 1, 17); put(f(i0, 36) >= 1, 18); put(f(i0, 40) >= 1, 19); put(f(i0, 44) >= 1, 20); put(f(i0, 12) >= 2, 21); put(f(i0, 48) >= 1, 23);
    put(f(i1, 20) >= 2, 26); put(f(i0, 52) >= 1, 27); put(f(i1, 36) >= 1, 29);
    (h, 0)
}

// ------------------------------------------------- what the kernel asks both

/// The block of this processor (smp::PerCpu).
#[inline(always)] pub fn own_block() -> u64 { let v: u64; unsafe { asm!("mrs {}, tpidr_el1", out(reg) v, options(nomem, nostack, preserves_flags)); } v }
pub unsafe fn set_own_block(p: u64) { sysreg!(write "tpidr_el1", p); asm!("isb", options(nostack)); }

/// TLBI reaches every processor by itself.
pub const TLB_SHARED: bool = true;
/// The kernel's half has a table of its own.
pub const ONE_TABLE: bool = false;
/// The kernel's table, as the loader left it, with our kinds of memory.
pub fn kernel_table() -> u64 { kernel_root() }

/// Programs' memory may be touched by the kernel from now on, or not (PAN).
#[inline(always)] pub unsafe fn open_user() { asm!(".inst 0xd500409f", options(nomem, nostack, preserves_flags)); }
#[inline(always)] pub unsafe fn close_user() { asm!(".inst 0xd500419f", options(nomem, nostack, preserves_flags)); }
#[inline(always)] pub fn user_open() -> bool { sysreg!(read "s3_0_c4_c2_3") & 1 << 22 == 0 }
pub fn can_close_user() -> bool { has_pan() }
/// From now on it is closed at every way into the kernel.
pub fn guard_user() { sysreg!(write "sctlr_el1", sysreg!(read "sctlr_el1") & !(1 << 23)); unsafe { asm!("isb", options(nostack)); close_user(); } }
pub fn has_nx() -> bool { true }
#[inline(always)] pub fn frame_pointer() -> u64 { let v: u64; unsafe { asm!("mov {}, x29", out(reg) v, options(nomem, nostack, preserves_flags)); } v }
/// (no instruction for that here: `clean_range`)
pub fn flush_caches() { mb(); }
/// No breakpoints of the debug registers.
pub fn disarm() { sysreg!(write "mdscr_el1", 0); }
/// Interrupts on and sleep until one comes, with none lost in between: one
/// that waits ends the sleep though it is masked.
/// As if another processor had called this one: that comes with the next
/// interrupt taken.
pub fn call_self(id: u32) { super::lapic::send_ipi(id, 0xF1); sti(); unsafe { asm!("isb"); } }
#[inline] pub fn sti_hlt() { hlt(); sti(); }
pub fn nap(_: *const u8, _: u32, irqs: bool) { hlt(); if irqs { sti(); } }
/// Ask the firmware, or the host of a virtual machine (SMCCC).
fn firmware(function: u32, arg: u64) -> (i64, u64, u64, u64) {
    let (r, a, b, c): (i64, u64, u64, u64);
    unsafe {
        if super::tables::psci_by_hvc() { asm!("hvc #0", inlateout("x0") function as u64 => r, inlateout("x1") arg => a, out("x2") b, out("x3") c, clobber_abi("C"), options(nostack)); }
        else { asm!("smc #0", inlateout("x0") function as u64 => r, inlateout("x1") arg => a, out("x2") b, out("x3") c, clobber_abi("C"), options(nostack)); }
    }
    (r, a, b, c)
}
/// The firmware switches the computer off or starts it again (PSCI).
pub fn psci(function: u32) -> i64 { firmware(function, 0).0 }
pub unsafe fn reset() { psci(0x8400_0009); }
pub fn off() { psci(0x8400_0008); }

/// Call the C function at `go` with `arg` on another stack.
pub unsafe fn call_on(top: usize, go: usize, arg: usize) {
    asm!("mov x20, sp", "mov sp, {top}", "blr {go}", "mov sp, x20", top = in(reg) top, go = in(reg) go, in("x0") arg, out("x20") _, clobber_abi("C"));
}
/// (block/aes.rs has code for the PC's only)
pub fn has_aes() -> bool { false }

/// Registers of devices in memory: what was written before is there first, and
/// what is read later is not older. (Plain instructions, one register, no
/// change of the address: a host that stands in for a device understands no
/// others.)
#[inline(always)] pub unsafe fn mmio_read<T: Copy>(at: *const T) -> T {
    let v: u64;
    match core::mem::size_of::<T>() {
        1 => asm!("ldrb {:w}, [{}]", "dmb oshld", out(reg) v, in(reg) at, options(nostack, preserves_flags)),
        2 => asm!("ldrh {:w}, [{}]", "dmb oshld", out(reg) v, in(reg) at, options(nostack, preserves_flags)),
        4 => asm!("ldr {:w}, [{}]", "dmb oshld", out(reg) v, in(reg) at, options(nostack, preserves_flags)),
        _ => asm!("ldr {}, [{}]", "dmb oshld", out(reg) v, in(reg) at, options(nostack, preserves_flags)),
    }
    core::mem::transmute_copy(&v)
}
#[inline(always)] pub unsafe fn mmio_write<T: Copy>(at: *mut T, v: T) {
    let mut w = 0u64;
    core::ptr::copy_nonoverlapping(&v as *const T as *const u8, &mut w as *mut u64 as *mut u8, core::mem::size_of::<T>().min(8));
    match core::mem::size_of::<T>() {
        1 => asm!("dmb oshst", "strb {:w}, [{}]", in(reg) w, in(reg) at, options(nostack, preserves_flags)),
        2 => asm!("dmb oshst", "strh {:w}, [{}]", in(reg) w, in(reg) at, options(nostack, preserves_flags)),
        4 => asm!("dmb oshst", "str {:w}, [{}]", in(reg) w, in(reg) at, options(nostack, preserves_flags)),
        _ => asm!("dmb oshst", "str {}, [{}]", in(reg) w, in(reg) at, options(nostack, preserves_flags)),
    }
}
/// The message with which PCI function `rid` raises `vector`: where, and what.
pub fn message(vector: u8, rid: u32) -> Option<(u64, u32)> { super::gic::message(vector, rid) }
