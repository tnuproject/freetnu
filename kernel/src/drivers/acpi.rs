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
static SLP3_A: AtomicU16 = AtomicU16::new(0xffff);
static SLP3_B: AtomicU16 = AtomicU16::new(0xffff);
/// the firmware control structure, which takes the wake-up address
static FACS: AtomicU64 = AtomicU64::new(0);
/// general purpose events: status registers, then as many enable registers
static GPE0: Reg = Reg::new();
static GPE1: Reg = Reg::new();
static GPE0_LEN: AtomicU8 = AtomicU8::new(0);
static GPE1_LEN: AtomicU8 = AtomicU8::new(0);
static GPE1_BASE: AtomicU8 = AtomicU8::new(0);
static FLAGS: AtomicU32 = AtomicU32::new(0);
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
        let find = |name| core::iter::once(dsdt).chain(ssdts.iter().copied()).filter(|t| *t != 0).find_map(|t| find_sleep(t, name));
        if let Some((a, b)) = find(b"_S3_") { SLP3_A.store(a, Relaxed); SLP3_B.store(b, Relaxed); }
        let found = find(b"_S5_");
        if let Some((a, b)) = found { SLP_A.store(a, Relaxed); SLP_B.store(b, Relaxed); }
        if found.is_none() && cfg!(target_arch = "x86_64") { crate::klog!("ACPI: no \\_S5 package found: poweroff will use EFI or fall back"); }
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
    FLAGS.store(flags, Relaxed);
    GPE0.set(io16(rd::<u32>(f + 80)));
    GPE1.set(io16(rd::<u32>(f + 84)));
    GPE0_LEN.store(rd(f + 92), Relaxed);
    GPE1_LEN.store(rd(f + 93), Relaxed);
    GPE1_BASE.store(rd(f + 94), Relaxed);
    let xfacs: u64 = if flen >= 140 { rd(f + 132) } else { 0 };
    let facs = if xfacs != 0 { xfacs } else { rd::<u32>(f + 36) as u64 };
    if facs != 0 { map_phys(facs, 64, false); if rd::<[u8; 4]>(facs) == *b"FACS" { FACS.store(facs, Relaxed); } }
    super::rtc::ALARM_DAY.store(rd::<u8>(f + 106), Relaxed);
    // 64-bit X_ registers win when present
    let mut x = |off: u32, r: &Reg| { if at(off) { let g = gas_at(f + off as u64); if g.addr != 0 && g.space <= 1 { r.set(g); } } };
    x(220, &GPE0); x(232, &GPE1); x(148, &PM1A_EVT); x(160, &PM1B_EVT); x(172, &PM1A_CNT); x(184, &PM1B_CNT);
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

/// Find `Name(\_Sx, Package(){a, b, ...})` in an AML table: SLP_TYP for the
/// two control registers.
unsafe fn find_sleep(t: u64, name: &[u8; 4]) -> Option<(u16, u16)> {
    let len = table_len(t) as u64;
    let mut i = 36;
    while i + 8 < len {
        if rd::<[u8; 4]>(t + i) == *name {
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
                return Some((a, b));
            }
        }
        i += 1;
    }
    None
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

/// Is there a power button of the fixed kind?
pub fn power_button() -> bool { PWRBTN.load(Relaxed) }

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

/// When the machine woke up last (uptime in ms).
static WOKE: AtomicU64 = AtomicU64::new(0);

/// The machine is up again. The press that woke it is not one to turn it
/// off, and it may show only now, or stay until somebody looks.
pub fn woke() {
    WOKE.store(crate::arch::pit::uptime_ms().max(1), Relaxed);
    if !PWRBTN.load(Relaxed) { return; }
    let evt = PM1A_EVT.get();
    unsafe { if reg_read(evt, 16) & PWR != 0 { reg_write(evt, 16, PWR); } }
}

/// Called often from process context. A desktop that listens to the buttons is
/// told of a press, as the ACPI button driver of Linux does it, and decides;
/// where nobody listens, or nobody has heard it for a while, init (bootd) is
/// asked for an orderly poweroff.
pub fn poll_power_button() {
    if !PWRBTN.load(Relaxed) { return; }
    let now = crate::arch::pit::ticks();
    if now.wrapping_sub(LAST_POLL.load(Relaxed)) < 100 { return; }
    LAST_POLL.store(now, Relaxed);
    let told = TOLD.load(Relaxed);
    if told != 0 {
        if !super::input::unheard(super::input::BUTTONS) { TOLD.store(0, Relaxed); }
        else if crate::arch::pit::uptime_ms() - told > 5000 { TOLD.store(0, Relaxed); return power_off("nobody answers the power button"); }
    }
    let evt = PM1A_EVT.get();
    unsafe {
        if reg_read(evt, 16) & (1 << 8) == 0 { return; }
        reg_write(evt, 16, 1 << 8);
    }
    // the press that woke the machine up is not one to turn it off
    let woke = WOKE.load(Relaxed);
    if woke != 0 && crate::arch::pit::uptime_ms() - woke < 2000 { return; }
    if super::input::listened(super::input::BUTTONS) {
        super::input::button(super::input::KEY_POWER);
        TOLD.store(crate::arch::pit::uptime_ms().max(1), Relaxed);
        return;
    }
    power_off("power button pressed");
}

/// When the last press was handed on (uptime in ms); 0: it was read.
static TOLD: AtomicU64 = AtomicU64::new(0);

fn power_off(why: &str) {
    if PWRBTN_PRESSED.swap(true, Relaxed) { return; }
    crate::klog!("ACPI: {}, shutting down", why);
    if let Ok(n) = crate::fs::vfs::lookup("/run/bootd/control", true) {
        let mut g = n.inner.lock();
        if let crate::fs::vfs::Kind::File(d) = &mut g.kind { d.extend_from_slice(b"poweroff\n"); }
    }
}

/// Write SLP_TYP, then SLP_TYP | SLP_EN (as ACPICA does).
unsafe fn sleep_now(a: u16, b: u16) {
    let cnt = PM1A_CNT.get();
    for en in [0u32, 1 << 13] {
        for (reg, typ) in [(cnt, a), (PM1B_CNT.get(), b)] {
            if reg.addr == 0 { continue; }
            let v = (reg_read(reg, 16) & !((7 << 10) | (1 << 13))) | ((typ as u32 & 7) << 10) | en;
            reg_write(reg, 16, v);
        }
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
    if PM1A_CNT.get().addr == 0 { return; }
    acpi_mode();
    // clear WAK_STS
    let evt = PM1A_EVT.get();
    if evt.addr != 0 { reg_write(evt, 16, 1 << 15); }
    sleep_now(a, b);
    crate::arch::pit::udelay(200_000);
}

// ---------------------------------------------------------------- suspend

/// PM1 events: power button, sleep button, real time clock, awake
const PWR: u32 = 1 << 8;
const SLPBTN: u32 = 1 << 9;
const RTC: u32 = 1 << 10;
const WAK: u32 = 1 << 15;

pub fn has_s3() -> bool { SLP3_A.load(Relaxed) != 0xffff && FACS.load(Relaxed) != 0 && !HW_REDUCED.load(Relaxed) && PM1A_CNT.get().addr != 0 && PM1A_EVT.get().addr != 0 }
/// The firmware prefers idle to S3 (FADT flag LOW_POWER_S0_IDLE_CAPABLE).
pub fn prefers_idle() -> bool { FLAGS.load(Relaxed) & (1 << 21) != 0 }

/// The events (GPEs) that wake the machine: of the lid and of the buttons.
static WAKE_GPES: spin::Mutex<alloc::vec::Vec<u32>> = spin::Mutex::new(alloc::vec::Vec::new());
static GPE_SAVED: spin::Mutex<alloc::vec::Vec<(Gas, u8)>> = spin::Mutex::new(alloc::vec::Vec::new());

fn aml_call(path: &str, arg: u64) {
    if let Err(e) = super::aml::eval_opt(path, alloc::vec![super::aml::int(arg)]) { crate::klog!("PM: {}: {}", path, e); }
}

/// Tell the firmware (`\_PTS`) and find what may wake the machine.
pub fn prepare_to_sleep(state: u64) {
    if !super::aml::loaded() { if let Err(e) = super::aml::load() { crate::klog!("PM: {}", e); } }
    let mut g = WAKE_GPES.lock();
    g.clear();
    for d in super::laptop::wake_devices() {
        let Ok(Some(o)) = super::aml::eval_opt(&alloc::format!("{}._PRW", d), alloc::vec::Vec::new()) else { continue };
        if let Some(n) = super::laptop::first_int(&o) { if n < 256 { g.push(n as u32); } }
    }
    drop(g);
    aml_call("\\_TTS", state);
    aml_call("\\_PTS", state);
}

/// Every GPE enable register, with its number of the first event.
fn gpe_enables() -> alloc::vec::Vec<(Gas, Gas, u32)> {
    let mut v = alloc::vec::Vec::new();
    for (r, len, base) in [(&GPE0, &GPE0_LEN, 0u32), (&GPE1, &GPE1_LEN, GPE1_BASE.load(Relaxed) as u32)] {
        let (g, half) = (r.get(), len.load(Relaxed) as u64 / 2);
        if g.addr == 0 { continue; }
        for i in 0..half { v.push((Gas { addr: g.addr + i, ..g }, Gas { addr: g.addr + half + i, ..g }, base + 8 * i as u32)); }
    }
    v
}

/// The machine goes off; returns only when it does not. `page`: where the
/// firmware continues, in real mode.
pub fn enter_s3(page: u64) {
    let facs = FACS.load(Relaxed);
    unsafe {
        core::ptr::write_volatile(phys_to_virt(facs + 12) as *mut u32, page as u32);
        if rd::<u32>(facs + 4) >= 32 { core::ptr::write_unaligned(phys_to_virt(facs + 24) as *mut u64, 0); }
        let half = (PM1_EVT_LEN.load(Relaxed) / 2) as u64;
        for evt in [PM1A_EVT.get(), PM1B_EVT.get()] {
            if evt.addr == 0 { continue; }
            reg_write(evt, 16, reg_read(evt, 16)); // write 1 to clear
            let f = FLAGS.load(Relaxed);
            let en = if f & (1 << 4) == 0 { PWR } else { 0 } | if f & (1 << 5) == 0 { SLPBTN } else { 0 } | if super::rtc::alarm() != 0 { RTC } else { 0 };
            reg_write(Gas { addr: evt.addr + half, ..evt }, 16, en);
        }
        let want = WAKE_GPES.lock().clone();
        let mut saved = GPE_SAVED.lock();
        saved.clear();
        for (sts, en, first) in gpe_enables() {
            saved.push((en, reg_read(en, 8) as u8));
            reg_write(en, 8, 0);
            reg_write(sts, 8, 0xFF);
            reg_write(en, 8, want.iter().filter(|n| **n >= first && **n < first + 8).fold(0, |a, n| a | 1 << (n - first)));
        }
        drop(saved);
        crate::arch::cpu::flush_caches();
        sleep_now(SLP3_A.load(Relaxed), SLP3_B.load(Relaxed));
        // it takes a moment
        let t = crate::arch::pit::uptime_us();
        while reg_read(PM1A_EVT.get(), 16) & WAK == 0 && crate::arch::pit::uptime_us() - t < 2_000_000 { core::hint::spin_loop(); }
    }
}

/// Do the registers of the power management answer?
pub fn answers() -> bool {
    let evt = PM1A_EVT.get();
    evt.addr == 0 || unsafe { reg_read(evt, 16) } & 0xFFFF != 0xFFFF
}

/// Awake again (or still): events as they were, `\_WAK`. Says what woke the
/// machine.
pub fn awake(state: u64) -> &'static str {
    let mut why = 0;
    unsafe {
        acpi_mode();
        let half = (PM1_EVT_LEN.load(Relaxed) / 2) as u64;
        for evt in [PM1A_EVT.get(), PM1B_EVT.get()] {
            if evt.addr == 0 { continue; }
            let s = reg_read(evt, 16);
            why |= s;
            reg_write(evt, 16, s);
            reg_write(Gas { addr: evt.addr + half, ..evt }, 16, if PWRBTN.load(Relaxed) { PWR } else { 0 });
        }
        for (en, v) in GPE_SAVED.lock().drain(..) { reg_write(en, 8, v as u32); }
    }
    PWRBTN_PRESSED.store(false, Relaxed);
    aml_call("\\_WAK", state);
    if why & PWR != 0 { "power button" } else if why & RTC != 0 { "clock" } else if why & SLPBTN != 0 { "sleep button" } else { "lid, keyboard or another device" }
}

/// c4eb40a0-6cd2-11e2-bcfd-0800200c9a66
const LPS0_INTEL: [u8; 16] = [0xa0, 0x40, 0xeb, 0xc4, 0xd2, 0x6c, 0xe2, 0x11, 0xbc, 0xfd, 0x08, 0x00, 0x20, 0x0c, 0x9a, 0x66];

/// The platform's own low power state while everything is idle: the methods
/// of the device PNP0D80 (Intel's and Microsoft's _DSM), which laptops
/// without S3 want to be called.
pub fn low_power_s0(enter: bool) {
    use super::aml::{self, buf, int};
    // c4eb40a0-... and 11e00d56-ce64-47ce-837b-1f898f9aa461
    const INTEL: [u8; 16] = LPS0_INTEL;
    const MICROSOFT: [u8; 16] = [0x56, 0x0d, 0xe0, 0x11, 0x64, 0xce, 0xce, 0x47, 0x83, 0x7b, 0x1f, 0x89, 0x8f, 0x9a, 0xa4, 0x61];
    let Some(path) = super::laptop::low_power_device() else { return };
    let dsm = alloc::format!("{}._DSM", path);
    let call = |uuid: &[u8; 16], rev: u64, f: u64| aml::eval_opt(&dsm, alloc::vec![buf(uuid), int(rev), int(f), aml::package()]);
    let mask = |uuid: &[u8; 16], rev| call(uuid, rev, 0).ok().flatten().and_then(|o| super::laptop::first_byte(&o)).unwrap_or(0);
    let (i, m) = (mask(&INTEL, 0), mask(&MICROSOFT, 0));
    // screen off 3, screen on 4, entry 5, exit 6; Microsoft: 7 and 8 around them
    let steps: &[(u64, bool)] = if enter { &[(3, true), (7, false), (5, true)] } else { &[(6, true), (8, false), (4, true)] };
    for &(f, both) in steps {
        if both && i & (1 << f) != 0 { let _ = call(&INTEL, 0, f); }
        if m & (1 << f) != 0 { let _ = call(&MICROSOFT, 0, f); }
    }
    if enter { crate::klog!("PM: low power S0 device {} (functions {:#x}, {:#x})", path, i, m); }
}

/// What the platform waits for before it goes off (function 1 of Intel's
/// _DSM): the devices whose state counts, and that state.
pub fn low_power_wants() -> alloc::vec::Vec<(alloc::string::String, u64)> {
    use super::aml::{self, buf, int, Object};
    let mut v = alloc::vec::Vec::new();
    let Some(path) = super::laptop::low_power_device() else { return v };
    let Ok(Some(o)) = aml::eval_opt(&alloc::format!("{}._DSM", path), alloc::vec![buf(&LPS0_INTEL), int(0), int(1), aml::package()]) else { return v };
    let Object::Package(list) = &*o else { return v };
    for e in list {
        // {device, enabled, {revision, {who, lowest state}, ...}}
        let Object::Package(e) = &**e else { continue };
        if e.len() < 3 || matches!(&*e[1], Object::Integer(0)) { continue; }
        let name = match &*e[0] { Object::Device(n) | Object::Other(n) | Object::String(n) => n.clone(), _ => continue };
        let Object::Package(d) = &*e[2] else { continue };
        let least = d.iter().skip(1).filter_map(|x| if let Object::Package(x) = &**x { x.get(1).and_then(|s| if let Object::Integer(s) = &**s { Some(*s) } else { None }) } else { None }).max();
        if let Some(l) = least { v.push((name, l.min(3))); }
    }
    v
}

// ---------------------------------------------------------------- the event interrupt

/// Something happened that the firmware reports with its interrupt (SCI).
/// Only used while the machine sleeps in idle: awake, events are asked for.
static EVENT: AtomicBool = AtomicBool::new(false);
static LISTENS: AtomicBool = AtomicBool::new(false);
static VAIN: AtomicU8 = AtomicU8::new(0);
static SCI: spin::Once<Option<u32>> = spin::Once::new();

fn sci_came(_: usize) {
    if let Some(Some(g)) = SCI.get() { super::irq::gsi_mask(*g, true); }
    if LISTENS.load(Relaxed) {
        EVENT.store(true, Relaxed);
        super::power::look_now();
    }
}

/// Where the interrupt comes in: the FADT names a line of the old
/// controller, the MADT where that went and how it behaves.
fn sci_route() -> Option<(u32, bool, bool)> {
    let find = |sig: &[u8; 4]| (0..).map_while(table).find(|t| unsafe { core::slice::from_raw_parts(*t, 4) } == sig);
    let irq = unsafe { (find(b"FACP")?.add(46) as *const u16).read_unaligned() } as u32;
    let t = find(b"APIC")?;
    let len = unsafe { (t.add(4) as *const u32).read_unaligned() } as usize;
    let b = unsafe { core::slice::from_raw_parts(t, len) };
    let mut at = 44;
    while at + 2 <= len && b[at + 1] >= 2 {
        if b[at] == 2 && at + 10 <= len && b[at + 3] as u32 == irq {
            let gsi = u32::from_le_bytes([b[at + 4], b[at + 5], b[at + 6], b[at + 7]]);
            let flags = u16::from_le_bytes([b[at + 8], b[at + 9]]);
            return Some((gsi, flags >> 2 & 3 != 1, flags & 3 != 1));
        }
        at += b[at + 1] as usize;
    }
    Some((irq, true, true))
}

/// The events that end the sleep: of the lid, the buttons and the embedded
/// controller.
fn wake_events() -> alloc::vec::Vec<u32> {
    let mut v = alloc::vec::Vec::new();
    for d in super::laptop::wake_devices() {
        let Ok(Some(o)) = super::aml::eval_opt(&alloc::format!("{}._PRW", d), alloc::vec::Vec::new()) else { continue };
        if let Some(n) = super::laptop::first_int(&o) { if n < 256 { v.push(n as u32); } }
    }
    let ec = super::aml::EC_PATH.lock().clone();
    if !ec.is_empty() { if let Some(n) = super::aml::eval_int(&alloc::format!("{}._GPE", ec)) { if n < 256 { v.push(n as u32); } } }
    v.sort();
    v.dedup();
    v
}

/// While the machine sleeps in idle: let the firmware's events interrupt, so
/// that nobody has to look for them all the time.
pub fn listen(on: bool) {
    if HW_REDUCED.load(Relaxed) || PM1A_EVT.get().addr == 0 || crate::cmdline_arg("sci") == Some("off") { return; }
    let half = (PM1_EVT_LEN.load(Relaxed) / 2) as u64;
    unsafe {
        if on {
            let want = wake_events();
            *WAKE_GPES.lock() = want.clone();
            let mut saved = GPE_SAVED.lock();
            saved.clear();
            for (sts, en, first) in gpe_enables() {
                saved.push((en, reg_read(en, 8) as u8));
                reg_write(en, 8, 0);
                reg_write(sts, 8, 0xFF);
                reg_write(en, 8, want.iter().filter(|n| **n >= first && **n < first + 8).fold(0, |a, n| a | 1 << (n - first)));
            }
            drop(saved);
            for evt in [PM1A_EVT.get(), PM1B_EVT.get()] {
                if evt.addr == 0 { continue; }
                reg_write(evt, 16, reg_read(evt, 16));
                reg_write(Gas { addr: evt.addr + half, ..evt }, 16, if PWRBTN.load(Relaxed) { PWR } else { 0 } | if super::rtc::alarm() != 0 { RTC } else { 0 });
            }
            VAIN.store(0, Relaxed);
            EVENT.store(false, Relaxed);
            LISTENS.store(true, Relaxed);
            let gsi = SCI.call_once(|| {
                let (gsi, level, low) = sci_route()?;
                super::irq::establish_gsi(gsi, level, low, "acpi", super::irq::Handler::Rust(sci_came), 0).map(|_| gsi)
            });
            match gsi { Some(g) => super::irq::gsi_mask(*g, false), None => LISTENS.store(false, Relaxed) }
            crate::klog!("PM: the firmware can wake with its events {:x?}{}", want, if gsi.is_some() { "" } else { " (without an interrupt: looked for)" });
        } else {
            if let Some(Some(g)) = SCI.get() { super::irq::gsi_mask(*g, true); }
            LISTENS.store(false, Relaxed);
            for evt in [PM1A_EVT.get(), PM1B_EVT.get()] {
                if evt.addr != 0 { reg_write(Gas { addr: evt.addr + half, ..evt }, 16, if PWRBTN.load(Relaxed) { PWR } else { 0 }); }
            }
            for (en, v) in GPE_SAVED.lock().drain(..) { reg_write(en, 8, v as u32); }
        }
    }
}

/// The look for a reason to wake up is about to be made: run the firmware's
/// methods for the events that came. After it, `heard` lets the next one in.
pub fn events_came() {
    if !EVENT.swap(false, Relaxed) { return; }
    let ec = super::aml::EC_PATH.lock().clone();
    let ec = if ec.is_empty() { None } else { super::aml::eval_int(&alloc::format!("{}._GPE", ec)) };
    let mut any = false;
    for (sts, en, first) in gpe_enables() {
        let s = unsafe { reg_read(sts, 8) & reg_read(en, 8) } & 0xFF;
        for n in (0..8).filter(|n| s >> n & 1 != 0) {
            any = true;
            let n = first + n;
            // (the embedded controller is asked by laptop::poll)
            if ec == Some(n as u64) { super::laptop::ask_soon(); continue; }
            for m in [alloc::format!("\\_GPE._L{:02X}", n), alloc::format!("\\_GPE._E{:02X}", n)] {
                if super::aml::exists(&m) { if let Err(e) = super::aml::eval_opt(&m, alloc::vec::Vec::new()) { crate::klog!("PM: {}: {}", m, e); } }
            }
            super::laptop::ask_soon();
        }
        unsafe { if s != 0 { reg_write(sts, 8, s); } }
    }
    let evt = PM1A_EVT.get();
    any |= unsafe { reg_read(evt, 16) } & (PWR | RTC) != 0;
    // (an interrupt that nobody can explain is let in a few times, no more)
    VAIN.store(if any { 0 } else { VAIN.load(Relaxed).saturating_add(1) }, Relaxed);
}
pub fn heard() {
    if !LISTENS.load(Relaxed) || VAIN.load(Relaxed) > 20 { return; }
    let evt = PM1A_EVT.get();
    unsafe { if reg_read(evt, 16) & RTC != 0 { reg_write(evt, 16, RTC); } }
    if let Some(Some(g)) = SCI.get() { super::irq::gsi_mask(*g, false); }
}

pub fn poweroff() -> ! {
    crate::arch::cpu::cli();
    super::serial::flush();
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
    super::serial::flush();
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
        crate::arch::cpu::reset();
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
