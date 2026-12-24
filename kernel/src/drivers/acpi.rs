//! ACPI power management without an AML interpreter, following what Linux
//! and FreeBSD do on x86:
//!
//! * poweroff: S5 through the FADT PM1a/PM1b control registers (64-bit
//!   X_ registers preferred, I/O or memory space) or the sleep control
//!   register on hardware-reduced ACPI, with SLP_TYP taken from the \_S5
//!   package in the DSDT or any SSDT; then EFI ResetSystem(shutdown); then
//!   the emulator ports.
//! * reboot: the FADT reset register (I/O, memory or PCI configuration
//!   space), EFI ResetSystem(cold), the keyboard controller, port 0xCF9,
//!   and a triple fault as the last resort.
//! * power button: the fixed-hardware power button status bit is polled, and
//!   a press asks init for an orderly poweroff (which saves the root).
use crate::arch::cpu::{inb, inl, inw, outb, outl, outw};
use crate::mm::{paging::map_phys, phys_to_virt};
use core::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};

/// A Generic Address Structure (space 0 = memory, 1 = I/O, 2 = PCI config).
#[derive(Clone, Copy, Default)]
struct Gas { space: u8, width: u8, addr: u64 }

struct Reg { space: AtomicU8, width: AtomicU8, addr: AtomicU64 }
impl Reg {
    const fn new() -> Reg { Reg { space: AtomicU8::new(0), width: AtomicU8::new(0), addr: AtomicU64::new(0) } }
    fn set(&self, g: Gas) { self.space.store(g.space, Relaxed); self.width.store(g.width, Relaxed); self.addr.store(g.addr, Relaxed); }
    fn get(&self) -> Gas { Gas { space: self.space.load(Relaxed), width: self.width.load(Relaxed), addr: self.addr.load(Relaxed) } }
}

static PM1A_CNT: Reg = Reg::new();
static PM1B_CNT: Reg = Reg::new();
static PM1A_EVT: Reg = Reg::new();
static PM1B_EVT: Reg = Reg::new();
static SLEEP_CTL: Reg = Reg::new();
static RESET: Reg = Reg::new();
static PM1_EVT_LEN: AtomicU8 = AtomicU8::new(0);
static RESET_VAL: AtomicU8 = AtomicU8::new(0);
static SLP_A: AtomicU16 = AtomicU16::new(0xffff);
static SLP_B: AtomicU16 = AtomicU16::new(0xffff);
static SMI_CMD: AtomicU32 = AtomicU32::new(0);
static ACPI_ENABLE: AtomicU8 = AtomicU8::new(0);
static HW_REDUCED: AtomicBool = AtomicBool::new(false);
static PWRBTN: AtomicBool = AtomicBool::new(false);
static PWRBTN_PRESSED: AtomicBool = AtomicBool::new(false);
static LAST_POLL: AtomicU64 = AtomicU64::new(0);

unsafe fn rd<T: Copy>(p: u64) -> T { core::ptr::read_unaligned(phys_to_virt(p) as *const T) }
unsafe fn table_len(p: u64) -> u32 { map_phys(p, 36, false); let l: u32 = rd(p + 4); map_phys(p, l as u64, false); l }

unsafe fn gas_at(p: u64) -> Gas { Gas { space: rd(p), width: rd(p + 1), addr: rd(p + 4) } }

/// Read a register of `bits` width (8, 16, 32).
unsafe fn reg_read(g: Gas, bits: u8) -> u32 {
    match g.space {
        1 => match bits { 8 => inb(g.addr as u16) as u32, 16 => inw(g.addr as u16) as u32, _ => inl(g.addr as u16) },
        0 => {
            map_phys(g.addr, 4, true);
            let v = phys_to_virt(g.addr);
            match bits { 8 => core::ptr::read_volatile(v) as u32, 16 => core::ptr::read_volatile(v as *const u16) as u32, _ => core::ptr::read_volatile(v as *const u32) }
        }
        _ => 0,
    }
}

unsafe fn reg_write(g: Gas, bits: u8, val: u32) {
    match g.space {
        1 => match bits { 8 => outb(g.addr as u16, val as u8), 16 => outw(g.addr as u16, val as u16), _ => outl(g.addr as u16, val) },
        0 => {
            map_phys(g.addr, 4, true);
            let v = phys_to_virt(g.addr);
            match bits { 8 => core::ptr::write_volatile(v, val as u8), 16 => core::ptr::write_volatile(v as *mut u16, val as u16), _ => core::ptr::write_volatile(v as *mut u32, val) }
        }
        2 => {
            // PCI configuration space of segment 0, bus 0: device, function, offset
            let (dev, func, off) = (((g.addr >> 32) & 0x1f) as u32, ((g.addr >> 16) & 7) as u32, (g.addr & 0xff) as u32);
            let cfg = 0x8000_0000 | (dev << 11) | (func << 8) | (off & 0xfc);
            outl(0xCF8, cfg);
            outb(0xCFC + (off & 3) as u16, val as u8);
        }
        _ => {}
    }
}

/// Returns (RSDP revision, number of tables).
pub fn init(rsdp_addr: u64) -> Option<(u8, usize)> {
    unsafe {
        // Limine gives the RSDP as a physical address (base revision 3).
        let rsdp = if rsdp_addr >= crate::mm::hhdm() { rsdp_addr - crate::mm::hhdm() } else { rsdp_addr };
        map_phys(rsdp, 36, false);
        let sig: [u8; 8] = rd(rsdp);
        if &sig != b"RSD PTR " { return None; }
        let rev: u8 = rd(rsdp + 15);
        let xsdt: u64 = if rev >= 2 { rd(rsdp + 24) } else { 0 };
        let (root, entry) = if xsdt != 0 { (xsdt, 8u64) } else { (rd::<u32>(rsdp + 16) as u64, 4u64) };
        let len = table_len(root);
        let n = ((len as u64).saturating_sub(36) / entry) as usize;
        let mut ssdts = alloc::vec::Vec::new();
        let mut dsdt = 0u64;
        for i in 0..n {
            let p = if entry == 8 { rd::<u64>(root + 36 + i as u64 * 8) } else { rd::<u32>(root + 36 + i as u64 * 4) as u64 };
            if p == 0 { continue; }
            table_len(p);
            TABLES.lock().push(p);
            let s: [u8; 4] = rd(p);
            if &s == b"FACP" { dsdt = parse_fadt(p); }
            if &s == b"SSDT" { ssdts.push(p); }
        }
        if dsdt != 0 { DSDT.store(dsdt, Relaxed); }
        // \_S5 is normally in the DSDT, sometimes in an SSDT
        let mut found = dsdt != 0 && find_s5(dsdt);
        for t in ssdts { if found { break; } found = find_s5(t); }
        if !found { crate::klog!("ACPI: no \\_S5 package found: poweroff will use EFI or fall back"); }
        enable_power_button();
        Some((rev, n))
    }
}

/// Physical addresses of the tables the firmware lists (all are mapped).
static TABLES: spin::Mutex<alloc::vec::Vec<u64>> = spin::Mutex::new(alloc::vec::Vec::new());
static DSDT: AtomicU64 = AtomicU64::new(0);
/// Every table's address, the DSDT first.
pub fn addresses() -> alloc::vec::Vec<u64> {
    core::iter::once(DSDT.load(Relaxed)).filter(|p| *p != 0).chain(TABLES.lock().iter().copied()).collect()
}
/// Table number `n`, for drivers that look for theirs (amdgpu: the video
/// BIOS is in VFCT).
pub fn table(n: usize) -> Option<*const u8> { TABLES.lock().get(n).map(|p| phys_to_virt(*p) as *const u8) }

/// Returns the DSDT address.
unsafe fn parse_fadt(f: u64) -> u64 {
    let flen: u32 = rd(f + 4);
    let at = |o: u32| o + 12 <= flen;
    SMI_CMD.store(rd::<u32>(f + 48), Relaxed);
    ACPI_ENABLE.store(rd::<u8>(f + 52), Relaxed);
    let io16 = |a: u32| Gas { space: 1, width: 16, addr: a as u64 };
    PM1A_EVT.set(io16(rd::<u32>(f + 56)));
    PM1B_EVT.set(io16(rd::<u32>(f + 60)));
    PM1A_CNT.set(io16(rd::<u32>(f + 64)));
    PM1B_CNT.set(io16(rd::<u32>(f + 68)));
    PM1_EVT_LEN.store(rd::<u8>(f + 88), Relaxed);
    let flags: u32 = if flen >= 116 { rd(f + 112) } else { 0 };
    // RESET_REG (GAS) at 116, RESET_VALUE at 128 (ACPI 2+)
    if flen >= 129 {
        let g = gas_at(f + 116);
        if g.addr != 0 && (flags & (1 << 10) != 0 || g.space <= 2) { RESET.set(g); RESET_VAL.store(rd(f + 128), Relaxed); }
    }
    // 64-bit X_ registers win when present
    let mut x = |off: u32, r: &Reg| { if at(off) { let g = gas_at(f + off as u64); if g.addr != 0 && g.space <= 1 { r.set(g); } } };
    x(148, &PM1A_EVT); x(160, &PM1B_EVT); x(172, &PM1A_CNT); x(184, &PM1B_CNT);
    if flags & (1 << 20) != 0 {
        HW_REDUCED.store(true, Relaxed);
        if at(244) { let g = gas_at(f + 244); if g.addr != 0 { SLEEP_CTL.set(g); } }
    }
    // fixed-hardware power button (flag bit 4 clear)
    PWRBTN.store(flags & (1 << 4) == 0 && !HW_REDUCED.load(Relaxed), Relaxed);
    let xdsdt: u64 = if flen >= 148 { rd(f + 140) } else { 0 };
    if xdsdt != 0 { xdsdt } else { rd::<u32>(f + 40) as u64 }
}

/// Decode an AML integer (ZeroOp, OneOp, OnesOp, Byte/Word/DWord/QWord prefix).
unsafe fn aml_int(p: &mut u64) -> u64 {
    let op: u8 = rd(*p);
    *p += 1;
    match op {
        0x00 => 0,
        0x01 => 1,
        0xFF => !0,
        0x0A => { let v: u8 = rd(*p); *p += 1; v as u64 }
        0x0B => { let v: u16 = rd(*p); *p += 2; v as u64 }
        0x0C => { let v: u32 = rd(*p); *p += 4; v as u64 }
        0x0E => { let v: u64 = rd(*p); *p += 8; v }
        _ => 0,
    }
}

/// Find `Name(\_S5, Package(){a, b, ...})` in an AML table.
unsafe fn find_s5(t: u64) -> bool {
    let len = table_len(t) as u64;
    let mut i = 36;
    while i + 8 < len {
        if rd::<[u8; 4]>(t + i) == *b"_S5_" {
            let b1: u8 = rd(t + i - 1);
            let b2: u8 = rd(t + i - 2);
            let named = b1 == 0x08 || ((b1 == b'\\' || b1 == b'^') && b2 == 0x08);
            if named && rd::<u8>(t + i + 4) == 0x12 {
                let mut p = t + i + 5;
                let lead: u8 = rd(p);
                p += 1 + ((lead >> 6) & 3) as u64; // PkgLength
                let count: u8 = rd(p);
                p += 1;
                if count == 0 { i += 1; continue; }
                let a = aml_int(&mut p) as u16 & 7;
                let b = if count > 1 { aml_int(&mut p) as u16 & 7 } else { a };
                SLP_A.store(a, Relaxed);
                SLP_B.store(b, Relaxed);
                return true;
            }
        }
        i += 1;
    }
    false
}

/// Switch the chipset to ACPI mode (SCI_EN), as Linux does at boot.
unsafe fn acpi_mode() {
    let cnt = PM1A_CNT.get();
    if cnt.addr == 0 || HW_REDUCED.load(Relaxed) { return; }
    if reg_read(cnt, 16) & 1 != 0 { return; }
    let (smi, en) = (SMI_CMD.load(Relaxed), ACPI_ENABLE.load(Relaxed));
    if smi == 0 || en == 0 { return; }
    outb(smi as u16, en);
    for _ in 0..3000 { if reg_read(cnt, 16) & 1 != 0 { break; } crate::arch::pit::udelay(1000); }
}

fn enable_power_button() {
    if !PWRBTN.load(Relaxed) || crate::cmdline_arg("acpi").map_or(false, |v| v == "nopwrbtn") { PWRBTN.store(false, Relaxed); return; }
    let evt = PM1A_EVT.get();
    let half = (PM1_EVT_LEN.load(Relaxed) / 2) as u64;
    if evt.addr == 0 || half == 0 { PWRBTN.store(false, Relaxed); return; }
    unsafe {
        acpi_mode();
        let en = Gas { addr: evt.addr + half, ..evt };
        reg_write(evt, 16, 1 << 8); // clear PWRBTN_STS
        reg_write(en, 16, reg_read(en, 16) | (1 << 8)); // PWRBTN_EN
    }
}

/// Called often from process context: a power button press asks init
/// (bootd) for an orderly poweroff.
/// s2idle: was the power button pressed? (clears it; no shutdown)
pub fn take_power_button() -> bool {
    if !PWRBTN.load(Relaxed) { return false; }
    let evt = PM1A_EVT.get();
    unsafe {
        if reg_read(evt, 16) & (1 << 8) == 0 { return false; }
        reg_write(evt, 16, 1 << 8);
    }
    true
}

pub fn poll_power_button() {
    if !PWRBTN.load(Relaxed) { return; }
    let now = crate::arch::pit::ticks();
    if now.wrapping_sub(LAST_POLL.load(Relaxed)) < 100 { return; }
    LAST_POLL.store(now, Relaxed);
    let evt = PM1A_EVT.get();
    unsafe {
        if reg_read(evt, 16) & (1 << 8) == 0 { return; }
        reg_write(evt, 16, 1 << 8);
    }
    if PWRBTN_PRESSED.swap(true, Relaxed) { return; }
    crate::klog!("ACPI: power button pressed, shutting down");
    if let Ok(n) = crate::fs::vfs::lookup("/run/bootd/control", true) {
        let mut g = n.inner.lock();
        if let crate::fs::vfs::Kind::File(d) = &mut g.kind { d.extend_from_slice(b"poweroff\n"); }
    }
}

unsafe fn sleep_s5() {
    let (a, b) = (SLP_A.load(Relaxed), SLP_B.load(Relaxed));
    if a == 0xffff { return; }
    if HW_REDUCED.load(Relaxed) {
        let g = SLEEP_CTL.get();
        if g.addr != 0 { reg_write(g, 8, (((a & 7) << 2) | (1 << 5)) as u32); }
        return;
    }
    let cnt = PM1A_CNT.get();
    if cnt.addr == 0 { return; }
    acpi_mode();
    // clear WAK_STS, then write SLP_TYP and SLP_TYP|SLP_EN (as ACPICA does)
    let evt = PM1A_EVT.get();
    if evt.addr != 0 { reg_write(evt, 16, 1 << 15); }
    for (reg, typ) in [(cnt, a), (PM1B_CNT.get(), b)] {
        if reg.addr == 0 { continue; }
        let v = (reg_read(reg, 16) & !((7 << 10) | (1 << 13))) | ((typ as u32 & 7) << 10);
        reg_write(reg, 16, v);
    }
    for (reg, typ) in [(cnt, a), (PM1B_CNT.get(), b)] {
        if reg.addr == 0 { continue; }
        let v = (reg_read(reg, 16) & !((7 << 10) | (1 << 13))) | ((typ as u32 & 7) << 10) | (1 << 13);
        reg_write(reg, 16, v);
    }
    crate::arch::pit::udelay(200_000);
}

pub fn poweroff() -> ! {
    crate::arch::cpu::cli();
    unsafe {
        if SLP_A.load(Relaxed) != 0xffff { crate::klog!("poweroff: ACPI S5"); sleep_s5(); }
        if super::efi::available() { crate::klog!("poweroff: EFI ResetSystem"); super::efi::reset_system(super::efi::RESET_SHUTDOWN); }
        crate::klog!("poweroff: emulator ports");
        // emulators (QEMU/Bochs, old QEMU, VirtualBox, Cloud Hypervisor)
        outw(0x604, 0x2000);
        outw(0xB004, 0x2000);
        outw(0x4004, 0x3400);
        outb(0x600, 0x34);
    }
    crate::kprintln!("\nSystem halted. It is now safe to turn off the computer.");
    crate::arch::cpu::halt_forever()
}

pub fn reboot() -> ! {
    crate::arch::cpu::cli();
    unsafe {
        let r = RESET.get();
        if r.addr != 0 {
            crate::klog!("reboot: ACPI reset register");
            reg_write(r, 8, RESET_VAL.load(Relaxed) as u32);
            crate::arch::pit::udelay(100_000);
        }
        if super::efi::available() { crate::klog!("reboot: EFI ResetSystem"); super::efi::reset_system(super::efi::RESET_COLD); }
        crate::klog!("reboot: keyboard controller, 0xCF9, triple fault");
        // i8042: pulse the CPU reset line
        for _ in 0..3 {
            for _ in 0..10000 { if inb(0x64) & 2 == 0 { break; } crate::arch::pit::udelay(10); }
            outb(0x64, 0xFE);
            crate::arch::pit::udelay(50_000);
        }
        // PCI reset control register: soft, then hard, then full reset
        let cf9 = inb(0xCF9) & !6;
        outb(0xCF9, cf9 | 2);
        crate::arch::pit::udelay(50);
        outb(0xCF9, cf9 | 6);
        crate::arch::pit::udelay(50_000);
        outb(0xCF9, 0x0E);
        crate::arch::pit::udelay(50_000);
        // triple fault
        let null: [u8; 10] = [0; 10];
        core::arch::asm!("lidt [{}]", "int3", in(reg) &null);
    }
    crate::arch::cpu::halt_forever()
}

/// Boot log summary.
pub fn describe() -> alloc::string::String {
    alloc::format!("S5 {}, reset register {}, power button {}{}",
        if SLP_A.load(Relaxed) != 0xffff { "ready" } else { "not found" },
        if RESET.get().addr != 0 { "present" } else { "absent" },
        if PWRBTN.load(Relaxed) { "enabled" } else { "not handled" },
        if HW_REDUCED.load(Relaxed) { ", hardware-reduced ACPI" } else { "" })
}
