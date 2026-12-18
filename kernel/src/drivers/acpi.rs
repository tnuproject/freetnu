//! Just enough ACPI for power management: locate the FADT, find \_S5 in the
//! DSDT and perform an S5 soft-off. Also used to report table info at boot.
use crate::arch::cpu::{inw, outb, outw};
use crate::mm::{paging::map_phys, phys_to_virt};
use core::sync::atomic::{AtomicU16, AtomicU32, AtomicU8, Ordering};

static PM1A: AtomicU32 = AtomicU32::new(0);
static PM1B: AtomicU32 = AtomicU32::new(0);
static SLP_A: AtomicU16 = AtomicU16::new(0);
static SLP_B: AtomicU16 = AtomicU16::new(0);
static SMI_CMD: AtomicU32 = AtomicU32::new(0);
static ACPI_ENABLE: AtomicU8 = AtomicU8::new(0);
static RESET_PORT: AtomicU32 = AtomicU32::new(0);
static RESET_VAL: AtomicU8 = AtomicU8::new(0);

unsafe fn rd<T: Copy>(p: u64) -> T { core::ptr::read_unaligned(phys_to_virt(p) as *const T) }

unsafe fn table_len(p: u64) -> u32 { map_phys(p, 36, false); let l: u32 = rd(p + 4); map_phys(p, l as u64, false); l }

/// Returns a short description for the boot log.
pub fn init(rsdp_addr: u64) -> Option<(u8, usize)> {
    unsafe {
        // Limine gives the RSDP as a physical address (base revision 3).
        let rsdp = if rsdp_addr >= crate::mm::hhdm() { rsdp_addr - crate::mm::hhdm() } else { rsdp_addr };
        map_phys(rsdp, 36, false);
        let sig: [u8; 8] = rd(rsdp);
        if &sig != b"RSD PTR " { return None; }
        let rev: u8 = rd(rsdp + 15);
        let (root, entry) = if rev >= 2 { (rd::<u64>(rsdp + 24), 8u64) } else { (rd::<u32>(rsdp + 16) as u64, 4u64) };
        let len = table_len(root);
        let n = ((len as u64 - 36) / entry) as usize;
        for i in 0..n {
            let p = if entry == 8 { rd::<u64>(root + 36 + i as u64 * 8) } else { rd::<u32>(root + 36 + i as u64 * 4) as u64 };
            table_len(p);
            let s: [u8; 4] = rd(p);
            if &s == b"FACP" { parse_fadt(p); }
        }
        Some((rev, n))
    }
}

unsafe fn parse_fadt(f: u64) {
    let flen: u32 = rd(f + 4);
    let dsdt: u32 = rd(f + 40);
    SMI_CMD.store(rd::<u32>(f + 48), Ordering::Relaxed);
    ACPI_ENABLE.store(rd::<u8>(f + 52), Ordering::Relaxed);
    PM1A.store(rd::<u32>(f + 64), Ordering::Relaxed);
    PM1B.store(rd::<u32>(f + 68), Ordering::Relaxed);
    if flen >= 129 {
        // RESET_REG (GAS) at 116, RESET_VALUE at 128; only I/O space supported
        let space: u8 = rd(f + 116);
        let addr: u64 = rd(f + 120);
        if space == 1 { RESET_PORT.store(addr as u32, Ordering::Relaxed); RESET_VAL.store(rd(f + 128), Ordering::Relaxed); }
    }
    let dsdt = dsdt as u64;
    if dsdt == 0 { return; }
    let len = table_len(dsdt) as u64;
    // search for "_S5_" package: 08 5F 53 35 5F 12 ...
    let mut i = 36;
    while i + 4 < len {
        if rd::<[u8; 4]>(dsdt + i) == *b"_S5_" {
            let before: u8 = rd(dsdt + i - 1);
            let before2: u8 = rd(dsdt + i - 2);
            if (before == 0x08 || (before2 == 0x08 && before == b'\\')) && rd::<u8>(dsdt + i + 4) == 0x12 {
                let mut p = dsdt + i + 5;
                let pkglen: u8 = rd(p);
                p += ((pkglen >> 6) & 3) as u64 + 2; // skip PkgLength and NumElements
                let mut val = |p: &mut u64| -> u16 {
                    let mut b: u8 = rd(*p);
                    if b == 0x0A { *p += 1; b = rd(*p); }
                    *p += 1;
                    b as u16
                };
                let a = val(&mut p);
                let b = val(&mut p);
                SLP_A.store(a << 10, Ordering::Relaxed);
                SLP_B.store(b << 10, Ordering::Relaxed);
                return;
            }
        }
        i += 1;
    }
}

pub fn poweroff() -> ! {
    crate::arch::cpu::cli();
    unsafe {
        let pm1a = PM1A.load(Ordering::Relaxed) as u16;
        if pm1a != 0 {
            let smi = SMI_CMD.load(Ordering::Relaxed) as u16;
            let en = ACPI_ENABLE.load(Ordering::Relaxed);
            if smi != 0 && en != 0 && inw(pm1a) & 1 == 0 {
                outb(smi, en);
                for _ in 0..300 { if inw(pm1a) & 1 != 0 { break; } crate::arch::pit::udelay(1000); }
            }
            outw(pm1a, SLP_A.load(Ordering::Relaxed) | (1 << 13));
            let pm1b = PM1B.load(Ordering::Relaxed) as u16;
            if pm1b != 0 { outw(pm1b, SLP_B.load(Ordering::Relaxed) | (1 << 13)); }
        }
        // emulators
        outw(0x604, 0x2000);
        outw(0xB004, 0x2000);
        outw(0x4004, 0x3400);
    }
    crate::arch::cpu::halt_forever()
}

pub fn reboot() -> ! {
    crate::arch::cpu::cli();
    unsafe {
        let port = RESET_PORT.load(Ordering::Relaxed);
        if port != 0 { outb(port as u16, RESET_VAL.load(Ordering::Relaxed)); }
        crate::arch::pit::udelay(50_000);
        // i8042 pulse reset line
        for _ in 0..10000 { if crate::arch::cpu::inb(0x64) & 2 == 0 { break; } }
        outb(0x64, 0xFE);
        crate::arch::pit::udelay(50_000);
        // PCI reset control register
        outb(0xCF9, 0x0E);
        crate::arch::pit::udelay(50_000);
        // triple fault
        let null: [u8; 10] = [0; 10];
        core::arch::asm!("lidt [{}]", "int3", in(reg) &null);
    }
    crate::arch::cpu::halt_forever()
}
