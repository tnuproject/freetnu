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

pub fn read32(bus: u8, dev: u8, func: u8, off: u8) -> u32 {
    let addr = 0x8000_0000u32 | (bus as u32) << 16 | (dev as u32) << 11 | (func as u32) << 8 | (off as u32 & 0xFC);
    unsafe { outl(0xCF8, addr); inl(0xCFC) }
}

pub fn write32(bus: u8, dev: u8, func: u8, off: u8, v: u32) {
    let addr = 0x8000_0000u32 | (bus as u32) << 16 | (dev as u32) << 11 | (func as u32) << 8 | (off as u32 & 0xFC);
    unsafe { outl(0xCF8, addr); outl(0xCFC, v) }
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
