//! Network interface drivers. Like the BSD drivers they attach an `ifnet`
//! named after the driver (vtnet0, em0, rl0, re0, wlan0) and are polled by
//! the stack from the timer tick, so no interrupt wiring is needed.
pub mod bsd;
pub mod e1000;
pub mod iwx;
pub mod r8169;
pub mod rtl8139;
pub mod wlsim;

use crate::drivers::pci::{self, PciDevice};
use crate::mm::{paging::map_phys, phys_to_virt, pmm};
use crate::net::iface::{Ifnet, NetDriver, IFF_UP};
use alloc::boxed::Box;
use alloc::vec::Vec;

/// A physically contiguous DMA area.
pub struct Dma { pub phys: u64, pub virt: *mut u8, pub len: usize }
unsafe impl Send for Dma {}

impl Dma {
    pub fn new(len: usize) -> Option<Dma> {
        let pages = (len + 4095) / 4096;
        let phys = if pages == 1 { pmm::alloc_zeroed()? } else { pmm::alloc_contig(pages)? };
        Some(Dma { phys, virt: phys_to_virt(phys), len: pages * 4096 })
    }
    /// For a device that knows 32 bits of an address only.
    pub fn low(len: usize) -> Option<Dma> {
        let pages = (len + 4095) / 4096;
        let phys = pmm::low_alloc(pages, 1)?;
        unsafe { core::ptr::write_bytes(phys_to_virt(phys), 0, pages * 4096); }
        Some(Dma { phys, virt: phys_to_virt(phys), len: pages * 4096 })
    }
    #[inline] pub fn at<T>(&self, off: usize) -> *mut T { unsafe { self.virt.add(off) as *mut T } }
    pub fn slice(&self, off: usize, len: usize) -> &[u8] { unsafe { core::slice::from_raw_parts(self.virt.add(off), len) } }
    pub fn slice_mut(&mut self, off: usize, len: usize) -> &mut [u8] { unsafe { core::slice::from_raw_parts_mut(self.virt.add(off), len) } }
}

pub fn bar(d: &PciDevice, n: u8) -> (u64, bool) {
    let off = 0x10 + n * 4;
    let v = pci::read32(d.bus, d.dev, d.func, off);
    if v & 1 != 0 { return ((v & !3) as u64, true); }
    let mut base = (v & !0xF) as u64;
    if v & 0x6 == 0x4 { base |= (pci::read32(d.bus, d.dev, d.func, off + 4) as u64) << 32; }
    (base, false)
}

pub fn enable(d: &PciDevice) {
    let cmd = pci::read32(d.bus, d.dev, d.func, 0x04);
    pci::write32(d.bus, d.dev, d.func, 0x04, (cmd | 0x7) & !(1 << 10)); // IO + MEM + bus master, INTx enabled
}

pub fn map_mmio(base: u64, len: u64) -> u64 {
    map_phys(base, len, true);
    phys_to_virt(base) as u64
}

pub fn spin_ms(ms: u64) {
    let end = crate::arch::pit::uptime_ms() + ms;
    // interrupts are off in kernel mode during early init; fall back to TSC-ish busy loop
    let mut guard: u64 = 0;
    while crate::arch::pit::uptime_ms() < end && guard < ms * 2_000_000 { core::hint::spin_loop(); guard += 1; }
}

pub fn register(name_prefix: &str, mac: [u8; 6], drv: Box<dyn NetDriver>, wlan: bool) { register_mtu(name_prefix, mac, drv, wlan, 1500) }

/// `register` for a link whose MTU the device dictates (virtio-net in a cloud).
pub fn register_mtu(name_prefix: &str, mac: [u8; 6], drv: Box<dyn NetDriver>, wlan: bool, mtu: usize) {
    let desc = drv.describe();
    let mut name = alloc::string::String::new();
    crate::net::with(|n| {
        name = n.unit_name(name_prefix);
        let mut ifp = Ifnet::new(&name, mac, mtu, 0, drv);
        if wlan {
            ifp.kind = crate::net::iface::IfKind::Wlan;
            ifp.wlan = Some(Box::new(crate::net::wlan::Vap::new()));
        }
        let idx = n.attach(ifp);
        if crate::net::up_at_once() { n.set_up(idx, true); }
        let _ = IFF_UP;
    });
    crate::net::sysfs::sync();
    crate::klog!("{}: <{}> ether {}", name, desc, crate::net::addr::fmt_mac(&mac));
}

/// Devices for which there is a driver written in Rust here and one from
/// OpenBSD in compat/bsd: OpenBSD's, which knows every variant of the chip,
/// takes them. The boot option `em=rust`, `rl=rust` or `re=rust` gives them to
/// the other.
pub fn bsd_driver(name: &str) -> bool { crate::cmdline_arg(name) != Some("rust") }
/// OpenBSD's drivers want an interrupt, and away from the PC only messages
/// reach the processor: a card without them (the RTL8139) is polled by ours.
fn heard(d: &PciDevice) -> bool { cfg!(target_arch = "x86_64") || crate::drivers::irq::has_msi(d) || crate::drivers::irq::msix_count(d) != 0 }

/// /proc/driver/net: every interface, its driver, and what came of it. No
/// addresses: people show this to others when something does not work.
pub fn report() -> alloc::string::String {
    use alloc::string::String;
    use core::fmt::Write;
    let mut s = String::new();
    crate::net::with(|n| for i in n.ifs.iter().filter(|i| i.driver.virt().is_none() && i.kind != crate::net::iface::IfKind::Loopback) {
        let link = i.driver.link_up();
        let _ = write!(s, "{}: {}, {}", i.name, i.driver.describe(), if i.flags & crate::net::iface::IFF_UP == 0 { "down" } else if link { "link up" } else { "no link" });
        if link { let _ = write!(s, " {} Mbit/s", i.driver.speed_mbps()); }
        let _ = write!(s, ", {}, in {} ({} errors), out {} ({} errors)", if i.v4.is_empty() { "no IPv4 address" } else { "has an IPv4 address" }, i.stats.ipackets, i.stats.ierrors, i.stats.opackets, i.stats.oerrors);
        if let Some((bus, dev, func)) = i.driver.pci() {
            if let Some(d) = pci::DEVICES.lock().iter().find(|d| (d.bus, d.dev, d.func) == (bus, dev, func)) { let _ = write!(s, ", interrupts {}", super::irq::describe(d)); }
        }
        s.push('\n');
    });
    for d in pci::DEVICES.lock().iter().filter(|d| d.class == 2) {
        if !crate::net::with(|n| n.ifs.iter().any(|i| i.driver.pci() == Some((d.bus, d.dev, d.func)))) {
            let _ = writeln!(s, "{:04x}:{:04x} at {:02x}:{:02x}.{}: {}, no interface", d.vendor, d.device, d.bus, d.dev, d.func, if d.subclass == 0x80 { "wireless" } else { "ethernet" });
        }
    }
    s
}

/// Scan the PCI bus for supported network controllers.
pub fn probe() {
    if crate::cmdline_arg("wlansim") == Some("rust") {
        let (sim, mac) = wlsim::attach();
        register("wlan", mac, Box::new(sim), true);
    }
    let devs: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 0x02).cloned().collect();
    for d in devs {
        if d.vendor == 0x8086 && iwx::supported(d.device) && !bsd_driver("iwx") {
            crate::drivers::wlan::pci_device(&d);
            if crate::cmdline_arg("iwx") == Some("off") { crate::klog!("iwx: disabled on the boot command line (iwx=off)"); continue; }
            crate::compat::bsd::claim(&d, "iwx");
            if let Some((mac, drv)) = iwx::attach(&d) { register("wlan", mac, drv, true); }
            continue;
        }
        if d.vendor == 0x1af4 && matches!(d.device, 0x1000 | 0x1041) {
            crate::compat::bsd::claim(&d, "vtnet");
            if let Some((mac, drv, mtu)) = crate::drivers::virtio::net::attach(&d) { register_mtu("vtnet", mac, drv, false, mtu); }
            continue;
        }
        let r: Option<(&str, [u8; 6], Box<dyn NetDriver>)> = match (d.vendor, d.device) {
            (0x8086, id) if e1000::supported(id) && (!bsd_driver("em") || !heard(&d)) => e1000::attach(&d).map(|(m, b)| ("em", m, b)),
            (0x10ec, 0x8139) if !bsd_driver("rl") || !heard(&d) => rtl8139::attach(&d).map(|(m, b)| ("rl", m, b)),
            (0x10ec, 0x8168) | (0x10ec, 0x8169) | (0x10ec, 0x8161) | (0x10ec, 0x8136) | (0x1186, 0x4300) if !bsd_driver("re") || !heard(&d) => r8169::attach(&d).map(|(m, b)| ("re", m, b)),
            (_, _) if crate::drivers::wlan::pci_device(&d) => None,
            // left for the drivers from OpenBSD (compat/bsd), which attach
            // after this; what they do not take either is reported by
            // /proc/driver/net
            (_, _) if d.subclass != 0x80 => None,
            (v, id) => {
                let kind = if d.subclass == 0x80 { "wireless" } else { "ethernet" };
                crate::klog!("net: {} controller {:04x}:{:04x} at {:02x}:{:02x}.{} has no driver", kind, v, id, d.bus, d.dev, d.func);
                if d.subclass == 0x80 { crate::klog!("net: hint: not in the BSD driver tables; use a USB ethernet/WiFi adapter supported by FreeTNU"); }
                None
            }
        };
        match r {
            Some((p, mac, drv)) => {
                // a Rust driver runs the device: not for the OpenBSD ones
                crate::compat::bsd::claim(&d, p);
                register(p, mac, drv, false)
            }
            None => {}
        }
    }
}

#[inline] pub unsafe fn r32(a: u64) -> u32 { crate::arch::cpu::mmio_read(a as *const u32) }
#[inline] pub unsafe fn w32(a: u64, v: u32) { crate::arch::cpu::mmio_write(a as *mut u32, v) }
#[inline] pub unsafe fn r16(a: u64) -> u16 { crate::arch::cpu::mmio_read(a as *const u16) }
#[inline] pub unsafe fn w16(a: u64, v: u16) { crate::arch::cpu::mmio_write(a as *mut u16, v) }
#[inline] pub unsafe fn r8(a: u64) -> u8 { crate::arch::cpu::mmio_read(a as *const u8) }
#[inline] pub unsafe fn w8(a: u64, v: u8) { crate::arch::cpu::mmio_write(a as *mut u8, v) }
#[inline] pub fn barrier() { crate::arch::cpu::dma_mb(); }
