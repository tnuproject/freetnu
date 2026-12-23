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

#[inline] pub fn read_cr3() -> u64 { let v: u64; unsafe { asm!("mov {}, cr3", out(reg) v, options(nomem, nostack)); } v }
#[inline] pub unsafe fn write_cr3(v: u64) { asm!("mov cr3, {}", in(reg) v, options(nostack)); }
#[inline] pub fn read_cr2() -> u64 { let v: u64; unsafe { asm!("mov {}, cr2", out(reg) v, options(nomem, nostack)); } v }
#[inline] pub fn read_cr0() -> u64 { let v: u64; unsafe { asm!("mov {}, cr0", out(reg) v, options(nomem, nostack)); } v }
#[inline] pub unsafe fn write_cr0(v: u64) { asm!("mov cr0, {}", in(reg) v, options(nostack)); }
#[inline] pub fn read_cr4() -> u64 { let v: u64; unsafe { asm!("mov {}, cr4", out(reg) v, options(nomem, nostack)); } v }
#[inline] pub unsafe fn write_cr4(v: u64) { asm!("mov cr4, {}", in(reg) v, options(nostack)); }
#[inline] pub unsafe fn invlpg(addr: u64) { asm!("invlpg [{}]", in(reg) addr, options(nostack)); }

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
