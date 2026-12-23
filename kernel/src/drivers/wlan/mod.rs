//! Wireless hardware recognition. `ids.rs` is generated from the match
//! tables of every 802.11 driver in OpenBSD, NetBSD and FreeBSD (including
//! FreeBSD's LinuxKPI iwlwifi/rtw88/rtw89/mt76/ath1xk ports), so any WiFi
//! chip one of the BSDs supports is identified at boot with the BSD driver
//! that runs it and the firmware it needs. Drivers that have been ported to
//! FreeTNU attach through `drivers::net`; the rest are reported in
//! /proc/wlandevs (see `wifi hw`) with their porting status.
pub mod ids;

use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

/// Drivers with a native FreeTNU implementation (attach in drivers::net).
/// All but iwx's second one, in Rust, are OpenBSD's (compat/bsd).
pub const PORTED: &[&str] = &["acx", "an", "ath", "athn", "atu", "atw", "bwfm", "bwi", "ipw", "iwi", "iwm", "iwn", "iwx", "malo", "mtw", "mwx", "otus", "pgt", "qwx", "qwz", "ral", "rsu", "rtw", "rtwn", "rum", "run",
    "uath", "upgt", "ural", "urtw", "urtwn", "wi", "wpi", "zyd"];

pub struct Seen { pub bus: &'static str, pub vendor: u16, pub device: u16, pub location: String, pub driver: usize, pub oses: u8 }

pub static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());

fn lookup(table: &[(u16, u16, u8, u8)], v: u16, d: u16) -> Vec<(usize, u8)> {
    // tables are sorted by (vendor, device); several drivers may claim one ID
    let start = table.partition_point(|e| (e.0, e.1) < (v, d));
    table[start..].iter().take_while(|e| e.0 == v && e.1 == d).map(|e| (e.2 as usize, e.3)).collect()
}

fn oses(bits: u8) -> String {
    let mut v = Vec::new();
    if bits & 1 != 0 { v.push("FreeBSD"); }
    if bits & 2 != 0 { v.push("OpenBSD"); }
    if bits & 4 != 0 { v.push("NetBSD"); }
    v.join("/")
}

fn report(bus: &'static str, v: u16, d: u16, loc: String) -> bool {
    let m = lookup(if bus == "usb" { ids::USB } else { ids::PCI }, v, d);
    if m.is_empty() { return false; }
    // prefer the native net80211 driver over a LinuxKPI one when both match
    let pick = m.iter().find(|(i, _)| !matches!(ids::DRIVERS[*i].0, "iwlwifi" | "rtw88" | "rtw89" | "mt76" | "ath10k" | "ath11k" | "ath12k")).unwrap_or(&m[0]);
    let (name, desc, fw, _) = ids::DRIVERS[pick.0];
    let others: Vec<&str> = m.iter().filter(|x| x.0 != pick.0).map(|x| ids::DRIVERS[x.0].0).collect();
    let ported = PORTED.contains(&name);
    crate::klog!("wlan: {} {:04x}:{:04x} at {}: {} — BSD driver {}({}){}{}",
        bus, v, d, loc, desc, name, oses(pick.1),
        if others.is_empty() { String::new() } else { alloc::format!(", also {}", others.join(", ")) },
        if ported { String::new() } else { alloc::format!("; native port pending{}", if fw.is_empty() { String::new() } else { alloc::format!(", needs {}", fw) }) });
    SEEN.lock().push(Seen { bus, vendor: v, device: d, location: loc, driver: pick.0, oses: pick.1 });
    true
}

/// Called by drivers::net for PCI network controllers without a driver.
pub fn pci_device(d: &crate::drivers::pci::PciDevice) -> bool {
    report("pci", d.vendor, d.device, alloc::format!("{:02x}:{:02x}.{}", d.bus, d.dev, d.func))
}

/// Called by the xHCI driver for every enumerated USB device.
pub fn usb_device(v: u16, d: u16, port: u8) -> bool { report("usb", v, d, alloc::format!("usb port {}", port)) }

/// /proc/wlandevs
pub fn proc_text() -> String {
    use core::fmt::Write;
    let mut s = String::new();
    let _ = writeln!(s, "# bus id location driver systems status firmware description");
    for e in SEEN.lock().iter() {
        let (name, desc, fw, _) = ids::DRIVERS[e.driver];
        let _ = writeln!(s, "{}\t{:04x}:{:04x}\t{}\t{}\t{}\t{}\t{}\t{}", e.bus, e.vendor, e.device, e.location, name, oses(e.oses),
            if PORTED.contains(&name) { "native" } else { "recognized" }, if fw.is_empty() { "-" } else { fw }, desc);
    }
    s
}

pub fn table_size() -> (usize, usize, usize) { (ids::PCI.len(), ids::USB.len(), ids::DRIVERS.len()) }
