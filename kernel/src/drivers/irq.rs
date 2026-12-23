//! Message-signalled interrupts (PCI MSI) for devices.
//!
//! A driver asks for an MSI vector with a handler; the device then writes
//! straight to the boot CPU's local APIC (no IOAPIC or ACPI routing). The
//! timer-driven polling stays as a safety net: an interrupt only makes the
//! work happen right away. A vector firing more than STORM times a second
//! is switched off again (the device falls back to polling), so a device
//! that keeps its interrupt line asserted cannot lock the machine up.
//! Boot with `nomsi` to keep everything polled.
use super::pci::{self, PciDevice};
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};
use spin::Mutex;

/// MSI vectors 0x90..0xCF (below the IPIs, clear of the PIC range and of
/// the 0x80 system call gate).
pub const FIRST: u8 = 0x90;
const STORM: u32 = 20_000;

struct Line {
    name: &'static str,
    dev: PciDevice,
    cap: u8,
    handler: fn(usize),
    arg: usize,
    off: bool,
    x: bool,
}

static LINES: Mutex<Vec<Line>> = Mutex::new(Vec::new());
static COUNT: [AtomicU32; 64] = [const { AtomicU32::new(0) }; 64];
static TOTAL: [AtomicU32; 64] = [const { AtomicU32::new(0) }; 64];

/// Offset of PCI capability `id`, if the function has it.
pub fn find_cap(d: &PciDevice, id: u8) -> Option<u8> {
    if pci::read32(d.bus, d.dev, d.func, 0x04) & (1 << 20) == 0 { return None; }
    let mut p = (pci::read32(d.bus, d.dev, d.func, 0x34) & 0xFC) as u8;
    for _ in 0..48 {
        if p < 0x40 { return None; }
        let h = pci::read32(d.bus, d.dev, d.func, p);
        if h as u8 == id { return Some(p); }
        p = ((h >> 8) & 0xFC) as u8;
    }
    None
}

fn set_msi_enable(d: &PciDevice, cap: u8, on: bool) {
    let c = pci::read32(d.bus, d.dev, d.func, cap);
    let v = if on { c | 1 << 16 } else { c & !(1 << 16) };
    pci::write32(d.bus, d.dev, d.func, cap, v);
}

/// Mask a line (storm): MSI enable bit, or the MSI-X function mask.
fn mask(l: &Line) {
    if l.x {
        let c = pci::read32(l.dev.bus, l.dev.dev, l.dev.func, l.cap);
        pci::write32(l.dev.bus, l.dev.dev, l.dev.func, l.cap, c | 1 << 30);
    } else {
        set_msi_enable(&l.dev, l.cap, false);
    }
}

/// Physical address of memory BAR `n`.
fn bar(d: &PciDevice, n: u8) -> u64 {
    let lo = pci::read32(d.bus, d.dev, d.func, 0x10 + 4 * n);
    if lo & 1 != 0 { return 0; }
    let mut a = (lo & !0xF) as u64;
    if lo & 0x6 == 0x4 { a |= (pci::read32(d.bus, d.dev, d.func, 0x14 + 4 * n) as u64) << 32; }
    a
}

/// MSI-X: program table entry 0 and mask all the others.
fn setup_msix(d: &PciDevice, cap: u8, vector: u8, dest: u32) -> bool {
    let ctrl = pci::read32(d.bus, d.dev, d.func, cap) >> 16;
    let size = (ctrl & 0x7FF) as u64 + 1;
    let t = pci::read32(d.bus, d.dev, d.func, cap + 4);
    let base = bar(d, (t & 7) as u8);
    if base == 0 { return false; }
    let table = crate::drivers::net::map_mmio(base + (t & !7) as u64, (size * 16).max(0x1000));
    // function mask on while the table is written
    let c = pci::read32(d.bus, d.dev, d.func, cap);
    pci::write32(d.bus, d.dev, d.func, cap, c | 1 << 31 | 1 << 30);
    unsafe {
        for i in 0..size {
            let e = table + i * 16;
            core::ptr::write_volatile((e + 12) as *mut u32, 1); // masked
        }
        core::ptr::write_volatile(table as *mut u32, 0xFEE0_0000 | (dest & 0xFF) << 12);
        core::ptr::write_volatile((table + 4) as *mut u32, 0);
        core::ptr::write_volatile((table + 8) as *mut u32, vector as u32);
        core::ptr::write_volatile((table + 12) as *mut u32, 0); // unmask entry 0
    }
    let c = pci::read32(d.bus, d.dev, d.func, cap) & !(1 << 30);
    pci::write32(d.bus, d.dev, d.func, cap, c | 1 << 31);
    true
}

/// Route the device's MSI (or MSI-X entry 0) to a new vector running
/// `handler(arg)`. Returns the vector, or None (no capability, `nomsi`).
pub fn request_msi(d: &PciDevice, name: &'static str, handler: fn(usize), arg: usize) -> Option<u8> {
    if crate::cmdline_arg("nomsi").is_some() { return None; }
    let msi = find_cap(d, 0x05);
    let msix = find_cap(d, 0x11);
    if msi.is_none() && msix.is_none() { return None; }
    if !crate::arch::lapic::setup_for_smp(crate::arch::pit::HZ) { return None; }
    let mut lines = LINES.lock();
    if lines.len() >= 64 { return None; }
    let vector = FIRST + lines.len() as u8;
    let dest = crate::arch::lapic::id();
    let Some(cap) = msi else {
        let cap = msix?;
        if !setup_msix(d, cap, vector, dest) { return None; }
        let cmd = pci::read32(d.bus, d.dev, d.func, 0x04);
        pci::write32(d.bus, d.dev, d.func, 0x04, cmd | 1 << 10);
        lines.push(Line { name, dev: *d, cap, handler, arg, off: false, x: true });
        crate::klog!("irq: {} {:02x}:{:02x}.{} uses MSI-X vector {:#x}", name, d.bus, d.dev, d.func, vector);
        return Some(vector);
    };
    let ctrl = pci::read32(d.bus, d.dev, d.func, cap) >> 16;
    let is64 = ctrl & (1 << 7) != 0;
    set_msi_enable(d, cap, false);
    pci::write32(d.bus, d.dev, d.func, cap + 4, 0xFEE0_0000 | (dest & 0xFF) << 12);
    let data_off = if is64 { pci::write32(d.bus, d.dev, d.func, cap + 8, 0); cap + 12 } else { cap + 8 };
    pci::write32(d.bus, d.dev, d.func, data_off, vector as u32); // fixed, edge
    // one message (MME = 0), then enable; INTx off
    let c = pci::read32(d.bus, d.dev, d.func, cap) & !(0x7 << 20);
    pci::write32(d.bus, d.dev, d.func, cap, c | 1 << 16);
    let cmd = pci::read32(d.bus, d.dev, d.func, 0x04);
    pci::write32(d.bus, d.dev, d.func, 0x04, cmd | 1 << 10);
    lines.push(Line { name, dev: *d, cap, handler, arg, off: false, x: false });
    crate::klog!("irq: {} {:02x}:{:02x}.{} uses MSI vector {:#x}", name, d.bus, d.dev, d.func, vector);
    Some(vector)
}

static WINDOW: [AtomicU32; 64] = [const { AtomicU32::new(0) }; 64];

/// An MSI vector fired (called with the kernel lock held). Storms are
/// caught here, not from the timer: a device interrupting non-stop at a
/// higher priority would starve the timer itself.
pub fn dispatch(vector: u8) {
    let i = (vector - FIRST) as usize;
    if i >= 64 { return; }
    TOTAL[i].fetch_add(1, Ordering::Relaxed);
    crate::rng::interrupt();
    let now = crate::arch::pit::uptime_ms() as u32;
    if now.wrapping_sub(WINDOW[i].load(Ordering::Relaxed)) >= 1000 { WINDOW[i].store(now, Ordering::Relaxed); COUNT[i].store(0, Ordering::Relaxed); }
    let n = COUNT[i].fetch_add(1, Ordering::Relaxed) + 1;
    let mut lines = LINES.lock();
    let Some(l) = lines.get_mut(i) else { return };
    if l.off { return; }
    if n > STORM {
        l.off = true;
        mask(l);
        crate::klog!("irq: {} raised {} interrupts in under a second: MSI off, polling instead", l.name, n);
        return;
    }
    let (f, a) = (l.handler, l.arg);
    drop(lines);
    f(a);
}

pub fn tick() {}

/// /proc/interrupts lines for MSI vectors.
pub fn report(out: &mut alloc::string::String) {
    use core::fmt::Write;
    for (i, l) in LINES.lock().iter().enumerate() {
        let _ = writeln!(out, "{:>4}: {:>10}  {}  {:02x}:{:02x}.{}  {}{}", FIRST as usize + i, TOTAL[i].load(Ordering::Relaxed), if l.x { "PCI-MSI-X" } else { "PCI-MSI  " },
            l.dev.bus, l.dev.dev, l.dev.func, l.name, if l.off { " (off)" } else { "" });
    }
}
