//! Addresses for the PCI devices that the firmware left without one. PC
//! firmware places what it needs to boot and leaves the rest to the system:
//! on many laptops the I2C controller with the touchpad behind it has no
//! registers anywhere until somebody gives them a place.
//!
//! The room is in the windows of the host bridge (_CRS): what they hold minus
//! memory, the other devices' registers, the windows of the PCI bridges and
//! what ACPI reserves for the mainboard. Only devices of the first bus are
//! served; those behind a bridge would need a window of its.
use super::{aml, pci::{self, PciDevice}};
use alloc::{format, string::String, vec::Vec};

type Range = (u64, u64); // first, last

fn read(d: &PciDevice, r: u8) -> u32 { pci::read32(d.bus, d.dev, d.func, r) }
fn write(d: &PciDevice, r: u8, v: u32) { pci::write32(d.bus, d.dev, d.func, r, v) }

struct Bar { reg: u8, wide: bool, at: u64, size: u64 }

/// The memory BARs of a device. How large one is can only be asked by moving
/// it, so the device does not answer to memory accesses meanwhile.
fn bars(d: &PciDevice) -> Vec<Bar> {
    let kind = (read(d, 0x0C) >> 16) & 0x7F;
    let (mut r, end) = (0x10u8, match kind { 0 => 0x28, 1 => 0x18, _ => return Vec::new() });
    let cmd = read(d, 4) & 0xFFFF;
    let mut out = Vec::new();
    while r < end {
        let lo = read(d, r);
        if lo & 1 != 0 { r += 4; continue; }
        let wide = lo & 6 == 4 && r + 4 < end;
        let hi = if wide { read(d, r + 4) } else { 0 };
        write(d, 4, cmd & !2);
        write(d, r, !0);
        let mut mask = (read(d, r) & !0xF) as u64 | 0xFFFF_FFFF_0000_0000;
        if wide { write(d, r + 4, !0); mask = mask & 0xFFFF_FFFF | (read(d, r + 4) as u64) << 32; write(d, r + 4, hi); }
        write(d, r, lo);
        write(d, 4, cmd);
        if mask & 0xFFFF_FFFF != 0 || wide && mask >> 32 != 0 {
            out.push(Bar { reg: r, wide, at: (hi as u64) << 32 | (lo & !0xF) as u64, size: mask & mask.wrapping_neg() });
        }
        r += if wide { 8 } else { 4 };
    }
    out
}

/// Memory ranges in a resource template: (range, true if a window that a
/// bridge hands on, false if the device's own).
fn ranges(crs: &[u8]) -> Vec<(Range, bool)> {
    let n = |o: usize, k: usize| crs.get(o..o + k).map_or(0, |b| b.iter().rev().fold(0u64, |a, x| a << 8 | *x as u64));
    let (mut i, mut out) = (0, Vec::new());
    while i + 3 <= crs.len() {
        if crs[i] & 0x80 == 0 { if (crs[i] >> 3) & 0xF == 0xF { break; } i += 1 + (crs[i] & 7) as usize; continue; }
        let (min, max, len, window) = match crs[i] {
            0x85 => (n(i + 4, 4), n(i + 4, 4) + n(i + 16, 4).max(1) - 1, n(i + 16, 4), false),
            0x86 => (n(i + 4, 4), n(i + 4, 4) + n(i + 8, 4).max(1) - 1, n(i + 8, 4), false),
            0x87 if n(i + 3, 1) == 0 => (n(i + 10, 4), n(i + 14, 4), n(i + 22, 4), n(i + 4, 1) & 1 == 0),
            0x8A if n(i + 3, 1) == 0 => (n(i + 14, 8), n(i + 22, 8), n(i + 38, 8), n(i + 4, 1) & 1 == 0),
            _ => (0, 0, 0, false),
        };
        if len != 0 && max > min { out.push(((min, max), window)); }
        i += 3 + n(i + 1, 2) as usize;
    }
    out
}

fn template(path: &str) -> Vec<u8> {
    match aml::eval_opt(&format!("{}._CRS", path), Vec::new()).ok().flatten().as_deref() { Some(aml::Object::Buffer(b)) => b.clone(), _ => Vec::new() }
}

/// The highest free place for `size` bytes in the windows.
fn place(size: u64, windows: &[Range], used: &[Range], limit: u64) -> Option<u64> {
    let size = size.max(0x1000);
    let mut best = None;
    for w in windows {
        let top = w.1.min(limit);
        let mut at = match (top + 1).checked_sub(size) { Some(a) => a & !(size - 1), None => continue };
        while at >= w.0 && at != 0 {
            match used.iter().filter(|u| u.0 <= at + size - 1 && u.1 >= at).map(|u| u.0).min() {
                None => { best = best.max(Some(at)); break; }
                Some(first) => match first.checked_sub(size) { Some(a) => at = a & !(size - 1), None => break },
            }
        }
    }
    best
}

/// Give every device of the first bus that lacks one an address.
pub fn assign() {
    let devices: Vec<PciDevice> = pci::DEVICES.lock().clone();
    // (cheap to ask first: most machines need nothing)
    let lacks = |d: &PciDevice| d.bus == 0 && (d.class, d.subclass) != (6, 0) && (read(d, 0x0C) >> 16) & 0x7F == 0
        && (0..6).any(|i| { let r = 0x10 + 4 * i; let v = read(d, r); v & 1 == 0 && v & !0xF == 0 && (v & 6 != 4 || i == 5 || read(d, r + 4) == 0) });
    if !devices.iter().any(lacks) { return; }
    let mut need = Vec::new();
    let mut used: Vec<Range> = Vec::new();
    for d in &devices {
        if (d.class, d.subclass) == (6, 0) { continue; }
        for b in bars(d) {
            if b.at != 0 { used.push((b.at, b.at + (b.size - 1))); } else if d.bus == 0 && b.size <= 64 << 20 { need.push((*d, b)); }
        }
        if (read(d, 0x0C) >> 16) & 0x7F == 1 {
            let (m, p) = (read(d, 0x20), read(d, 0x24));
            let part = |v: u32| ((v & 0xFFF0) as u64) << 16;
            if part(m >> 16) >= part(m) && m != 0 { used.push((part(m), part(m >> 16) | 0xF_FFFF)); }
            let (lo, hi) = (part(p) | (read(d, 0x28) as u64) << 32, part(p >> 16) | 0xF_FFFF | (read(d, 0x2C) as u64) << 32);
            if hi >= lo && p != 0 { used.push((lo, hi)); }
        }
    }
    if need.is_empty() { return; }
    let mut windows = Vec::new();
    for (path, hid, cid, _) in aml::devices() {
        let is = |s: &str| hid == s || cid.split(',').any(|c| c == s);
        if is("PNP0A08") || is("PNP0A03") {
            for (r, window) in ranges(&template(&path)) { if window && r.0 >= 1 << 20 { windows.push(r) } else { used.push(r) } }
        } else if is("PNP0C02") || is("PNP0C01") || is("PNP0C04") {
            used.extend(ranges(&template(&path)).into_iter().map(|r| r.0));
        }
    }
    if windows.is_empty() { crate::klog!("pci: {} device registers have no address, and ACPI names no room for them", need.len()); return; }
    let mut reserved = Vec::new();
    if let Some(m) = crate::limine::MEMMAP.response() {
        for e in m.entries() {
            let r = (e.base, e.base + e.length.max(1) - 1);
            if e.kind == crate::limine::MEMMAP_RESERVED { reserved.push(r) } else { used.push(r) }
        }
    }
    let limit = (1u64 << (crate::arch::cpu::cpuid(0x8000_0008, 0).eax & 0xFF).clamp(32, 46)) - 1;
    let (high, low): (Vec<Range>, Vec<Range>) = windows.iter().partition(|w| w.0 >= 1 << 32);
    for (d, b) in need {
        // firmware that reserves its whole window in the memory map still
        // means it to be used
        let all: Vec<Range> = used.iter().chain(&reserved).copied().collect();
        let mut at = None;
        for u in [&all, &used] {
            if b.wide { at = at.or_else(|| place(b.size, &high, u, limit)); }
            at = at.or_else(|| place(b.size, &low, u, limit.min(0xFFFF_FFFF)));
        }
        let name = format!("{:02x}:{:02x}.{} [{:04x}:{:04x}]", d.bus, d.dev, d.func, d.vendor, d.device);
        let Some(at) = at else { crate::klog!("pci: {}: no room for {:#x} bytes of registers", name, b.size); continue };
        // (a device that comes back from D3 forgets its addresses)
        if super::gpu::power_state(&d).unwrap_or(0) != 0 { super::gpu::set_power(&d, 0); }
        let cmd = read(&d, 4) & 0xFFFF;
        write(&d, 4, cmd & !2);
        write(&d, b.reg, at as u32);
        if b.wide { write(&d, b.reg + 4, (at >> 32) as u32); }
        let now = (read(&d, b.reg) & !0xF) as u64 | if b.wide { (read(&d, b.reg + 4) as u64) << 32 } else { 0 };
        write(&d, 4, cmd);
        used.push((at, at + b.size.max(0x1000) - 1));
        let note = if now == at { String::new() } else { format!(", but it says {:#x}", now) };
        crate::klog!("pci: {}: {} KiB of registers placed at {:#x}{}", name, b.size.max(1024) / 1024, at, note);
    }
}
