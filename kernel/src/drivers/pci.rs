//! PCI enumeration through the legacy configuration mechanism (0xCF8/0xCFC).
use crate::arch::cpu::{inl, outl};
use alloc::vec::Vec;
use spin::Mutex;

#[derive(Clone, Copy, Debug)]
pub struct PciDevice {
    pub bus: u8, pub dev: u8, pub func: u8,
    pub vendor: u16, pub device: u16,
    pub class: u8, pub subclass: u8, pub prog_if: u8,
}

pub static DEVICES: Mutex<Vec<PciDevice>> = Mutex::new(Vec::new());

fn raw_read(bus: u8, dev: u8, func: u8, off: u8) -> u32 {
    let addr = 0x8000_0000u32 | (bus as u32) << 16 | (dev as u32) << 11 | (func as u32) << 8 | (off as u32 & 0xFC);
    unsafe { outl(0xCF8, addr); inl(0xCFC) }
}
fn raw_write(bus: u8, dev: u8, func: u8, off: u8, v: u32) {
    let addr = 0x8000_0000u32 | (bus as u32) << 16 | (dev as u32) << 11 | (func as u32) << 8 | (off as u32 & 0xFC);
    unsafe { outl(0xCF8, addr); outl(0xCFC, v) }
}

pub fn read32(bus: u8, dev: u8, func: u8, off: u8) -> u32 {
    if let Some(m) = masked(bus, dev, func, off) {
        return match m { Mask::Value(v) => v, Mask::At((b, d, f), r) => raw_read(b, d, f, r) };
    }
    raw_read(bus, dev, func, off)
}

pub fn write32(bus: u8, dev: u8, func: u8, off: u8, v: u32) {
    match masked(bus, dev, func, off) {
        Some(Mask::At((b, d, f), r)) => raw_write(b, d, f, r, v),
        Some(Mask::Value(_)) => {}
        None => raw_write(bus, dev, func, off, v),
    }
}

/// Configuration registers that answer something else, for driver tests: the
/// host of a virtual machine (nobody else) can dress a memory card of QEMU's
/// up as a device it does not have (tests/qemu/fakepci.py). In
/// opt/freetnu.pcimask, a line `BB:DD.F REG VALUE` or `BB:DD.F REG @BB:DD.F
/// REG` (a base address may be followed by an offset to it) for each, all hexadecimal; `BB:DD.F poke OFFSET VALUE` writes to the
/// memory behind its first BAR.
#[derive(Clone, Copy)]
enum Mask { Value(u32), At((u8, u8, u8), u8) }
static MASKS: spin::Once<Vec<((u8, u8, u8), u8, Mask)>> = spin::Once::new();

fn masked(bus: u8, dev: u8, func: u8, off: u8) -> Option<Mask> {
    let m = MASKS.get()?;
    if m.is_empty() { return None; }
    m.iter().find(|(a, r, _)| *a == (bus, dev, func) && *r == off & 0xFC).map(|(_, _, m)| *m)
}

fn read_masks() -> Vec<((u8, u8, u8), u8, Mask)> {
    let hex = |s: &str| u32::from_str_radix(s, 16).ok();
    let place = |s: &str| {
        let (b, r) = s.split_once(':')?;
        let (d, f) = r.split_once('.')?;
        Some((hex(b)? as u8, hex(d)? as u8, hex(f)? as u8))
    };
    let Some(t) = super::fwcfg::file("opt/freetnu.pcimask") else { return Vec::new() };
    core::str::from_utf8(&t).unwrap_or("").lines().filter_map(|l| {
        let mut w = l.split_whitespace();
        let (at, reg) = (place(w.next()?)?, w.next()?);
        if reg == "poke" {
            let bar = (raw_read(at.0, at.1, at.2, 0x14) as u64) << 32 | (raw_read(at.0, at.1, at.2, 0x10) & !15) as u64;
            raw_write(at.0, at.1, at.2, 4, raw_read(at.0, at.1, at.2, 4) | 6);
            let p = bar + hex(w.next()?)? as u64;
            crate::mm::paging::map_phys(p, 4, true);
            unsafe { core::ptr::write_volatile(crate::mm::phys_to_virt(p) as *mut u32, hex(w.next()?)?) }
            return None;
        }
        let (reg, v) = (hex(reg)? as u8, w.next()?);
        Some((at, reg, match v.strip_prefix('@') { Some(o) => {
            let (p, r) = (place(o)?, hex(w.next()?)? as u8);
            match w.next().and_then(hex) { Some(add) => Mask::Value((raw_read(p.0, p.1, p.2, r) & !15).wrapping_add(add)), None => Mask::At(p, r) }
        } None => Mask::Value(hex(v)?) }))
    }).collect()
}

pub fn class_name(c: u8, s: u8, p: u8) -> &'static str {
    match (c, s, p) {
        (0x01, 0x01, _) => "IDE controller",
        (0x01, 0x06, _) => "SATA controller (AHCI)",
        (0x01, 0x08, _) => "NVMe controller",
        (0x01, _, _) => "Storage controller",
        (0x02, 0x00, _) => "Ethernet controller",
        (0x02, 0x80, _) => "Network controller",
        (0x02, _, _) => "Network controller",
        (0x03, _, _) => "VGA compatible controller",
        (0x04, 0x03, _) => "Audio device",
        (0x04, _, _) => "Multimedia controller",
        (0x06, 0x00, _) => "Host bridge",
        (0x06, 0x01, _) => "ISA bridge",
        (0x06, 0x04, _) => "PCI bridge",
        (0x06, _, _) => "Bridge",
        (0x0C, 0x03, 0x00) => "USB controller (UHCI)",
        (0x0C, 0x03, 0x10) => "USB controller (OHCI)",
        (0x0C, 0x03, 0x20) => "USB controller (EHCI)",
        (0x0C, 0x03, 0x30) => "USB controller (xHCI)",
        (0x0C, 0x05, _) => "SMBus",
        (0x08, _, _) => "System peripheral",
        (0x11, _, _) => "Signal processing controller",
        _ => "Unclassified device",
    }
}

pub fn scan() -> usize {
    if MASKS.call_once(read_masks).len() != 0 { crate::klog!("pci: the virtual machine's host masks configuration registers (driver test)"); }
    let mut list = Vec::new();
    for bus in 0..=255u8 {
        for dev in 0..32u8 {
            let id = read32(bus, dev, 0, 0);
            if id & 0xFFFF == 0xFFFF { continue; }
            let hdr = (read32(bus, dev, 0, 0x0C) >> 16) as u8;
            let nf = if hdr & 0x80 != 0 { 8 } else { 1 };
            for func in 0..nf {
                let id = read32(bus, dev, func, 0);
                if id & 0xFFFF == 0xFFFF { continue; }
                let cls = read32(bus, dev, func, 0x08);
                list.push(PciDevice {
                    bus, dev, func,
                    vendor: id as u16, device: (id >> 16) as u16,
                    class: (cls >> 24) as u8, subclass: (cls >> 16) as u8, prog_if: (cls >> 8) as u8,
                });
            }
        }
    }
    let n = list.len();
    *DEVICES.lock() = list;
    n
}
