//! The parts of /sys and /dev that graphics programs find their device by.
//!
//! There is no udev here. libdrm (`drmGetDevices2`), Mesa's loader and
//! libudev-zero (which KWin uses) start from the device node, take its
//! numbers to /sys/dev/char/226:N, and walk from there: `device` is the
//! hardware, its `subsystem` link names the bus, and for PCI the files
//! `vendor`, `device`, ... say which chip it is, which is how Mesa chooses
//! its driver. So:
//!
//! - every PCI device gets its directory (`pci_devices`, at boot: it needs no
//!   driver);
//! - a DRM card is registered below its hardware (`add_card`), a platform
//!   device for the firmware framebuffer or a PCI device for a real driver,
//!   and can be taken away again (`remove_card`) when a driver replaces the
//!   firmware framebuffer or fails to attach.
use crate::drivers::pci::{self, PciDevice};
use crate::fs::vfs::{self, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

fn text(path: &str, s: &str) {
    let _ = vfs::unlink(path, false);
    let _ = vfs::create(path, Kind::File(Vec::from(s.as_bytes())), 0o444, 0, 0);
}
fn link(path: &str, to: &str) {
    let _ = vfs::unlink(path, false);
    let _ = vfs::create(path, Kind::Symlink(String::from(to)), 0o777, 0, 0);
}
fn dir(path: &str) { let _ = vfs::mkdir_p(path, 0o755, 0, 0); }

/// Where a DRM card's hardware is.
#[derive(Clone, Copy)]
pub enum Parent {
    /// /sys/devices/platform/NAME (the firmware framebuffer)
    Platform(&'static str),
    Pci(PciDevice),
}

pub fn pci_name(d: &PciDevice) -> String { format!("0000:{:02x}:{:02x}.{}", d.bus, d.dev, d.func) }
/// All PCI devices are listed directly under the root bridge, also those
/// behind bridges: nothing that reads these paths looks at more than the
/// last component.
pub fn pci_dir(d: &PciDevice) -> String { format!("/sys/devices/pci0000:00/{}", pci_name(d)) }

impl Parent {
    pub fn dir(&self) -> String {
        match self { Parent::Platform(n) => format!("/sys/devices/platform/{}", n), Parent::Pci(d) => pci_dir(d) }
    }
    /// Name under /dev/dri/by-path, as udev's rules make it.
    fn by_path(&self) -> String {
        match self { Parent::Platform(n) => format!("platform-{}", n), Parent::Pci(d) => format!("pci-{}", pci_name(d)) }
    }
}

fn pci_uevent(d: &PciDevice, sub: u32, driver: Option<&str>) -> String {
    let class = (d.class as u32) << 16 | (d.subclass as u32) << 8 | d.prog_if as u32;
    let mut s = String::new();
    if let Some(n) = driver { s.push_str(&format!("DRIVER={}\n", n)); }
    s.push_str(&format!("PCI_CLASS={:X}\nPCI_ID={:04X}:{:04X}\nPCI_SUBSYS_ID={:04X}:{:04X}\nPCI_SLOT_NAME={}\n", class, d.vendor, d.device, sub & 0xffff, sub >> 16, pci_name(d)));
    s.push_str(&format!("MODALIAS=pci:v{:08X}d{:08X}sv{:08X}sd{:08X}bc{:02X}sc{:02X}i{:02X}\n", d.vendor, d.device, sub & 0xffff, sub >> 16, d.class, d.subclass, d.prog_if));
    s
}

fn subsystem_id(d: &PciDevice) -> u32 { pci::read32(d.bus, d.dev, d.func, 0x2C) }

/// /sys/devices/pci0000:00/<address>/ and /sys/bus/pci/devices/<address> for
/// every PCI device. `boot_vga` names the display controller the firmware
/// used: compositors take it as the primary GPU of a machine with two.
pub fn pci_devices(boot_vga: Option<PciDevice>) {
    dir("/sys/bus/pci/devices");
    dir("/sys/bus/pci/drivers");
    for d in pci::DEVICES.lock().iter() {
        let p = pci_dir(d);
        dir(&p);
        let sub = subsystem_id(d);
        let rev = pci::read32(d.bus, d.dev, d.func, 0x08) & 0xff;
        text(&format!("{}/vendor", p), &format!("0x{:04x}\n", d.vendor));
        text(&format!("{}/device", p), &format!("0x{:04x}\n", d.device));
        text(&format!("{}/subsystem_vendor", p), &format!("0x{:04x}\n", sub & 0xffff));
        text(&format!("{}/subsystem_device", p), &format!("0x{:04x}\n", sub >> 16));
        text(&format!("{}/revision", p), &format!("0x{:02x}\n", rev));
        text(&format!("{}/class", p), &format!("0x{:02x}{:02x}{:02x}\n", d.class, d.subclass, d.prog_if));
        text(&format!("{}/uevent", p), &pci_uevent(d, sub, None));
        // the registers as they are now; programs read ids, class and capabilities from it
        let mut cfg = Vec::with_capacity(256);
        for off in (0..256u16).step_by(4) { cfg.extend_from_slice(&pci::read_ext(d.bus, d.dev, d.func, off).to_le_bytes()); }
        let _ = vfs::unlink(&format!("{}/config", p), false);
        let _ = vfs::create(&format!("{}/config", p), Kind::File(cfg), 0o444, 0, 0);
        if d.class == 0x03 {
            let boot = boot_vga.map_or(false, |b| (b.bus, b.dev, b.func) == (d.bus, d.dev, d.func));
            text(&format!("{}/boot_vga", p), if boot { "1\n" } else { "0\n" });
        }
        link(&format!("{}/subsystem", p), "../../../bus/pci");
        link(&format!("/sys/bus/pci/devices/{}", pci_name(d)), &format!("../../../devices/pci0000:00/{}", pci_name(d)));
    }
}

/// A driver took (Some) or released (None) a PCI device: the `driver` link
/// and the DRIVER= line of its uevent, which is where libdrm and Mesa read
/// the kernel driver's name without asking the device.
pub fn pci_bound(d: &PciDevice, driver: Option<&str>) {
    let p = pci_dir(d);
    text(&format!("{}/uevent", p), &pci_uevent(d, subsystem_id(d), driver));
    let _ = vfs::unlink(&format!("{}/driver", p), false);
    if let Some(n) = driver {
        dir(&format!("/sys/bus/pci/drivers/{}", n));
        link(&format!("{}/driver", p), &format!("../../../bus/pci/drivers/{}", n));
        link(&format!("/sys/bus/pci/drivers/{}/{}", n, pci_name(d)), &format!("../../../../devices/pci0000:00/{}", pci_name(d)));
    }
}

/// One output of a card, as /sys/class/drm/cardN-NAME shows it.
pub struct Connector<'a> { pub name: &'a str, pub connected: bool, pub enabled: bool, pub edid: &'a [u8], pub modes: &'a [String] }

fn minor_node(parent: &Parent, name: &str, minor: u32, up: &str) {
    let d = format!("{}/drm/{}", parent.dir(), name);
    dir(&d);
    text(&format!("{}/dev", d), &format!("226:{}\n", minor));
    text(&format!("{}/uevent", d), &format!("MAJOR=226\nMINOR={}\nDEVNAME=dri/{}\nDEVTYPE=drm_minor\n", minor, name));
    link(&format!("{}/device", d), "../..");
    link(&format!("{}/subsystem", d), &format!("{}/class/drm", up));
    // from /sys/class/drm and /sys/dev/char, two levels below /sys
    let target = format!("../..{}", &d["/sys".len()..]);
    link(&format!("/sys/class/drm/{}", name), &target);
    link(&format!("/sys/dev/char/226:{}", minor), &target);
}

/// Register card `index` (and its render node `render`, a minor from 128)
/// below `parent`. The device nodes themselves are made by the caller, who
/// knows what answers them.
pub fn add_card(parent: &Parent, index: u32, render: Option<u32>) {
    dir("/sys/class/drm");
    dir("/sys/dev/char");
    dir("/dev/dri/by-path");
    text("/sys/class/drm/version", "drm 1.1.0 20060810\n");
    // .../drm/cardN/subsystem -> /sys/class/drm, relative like Linux's
    let depth = parent.dir().matches('/').count() + 1;
    let up = core::iter::repeat("..").take(depth).collect::<Vec<_>>().join("/");
    if let Parent::Platform(n) = parent {
        dir("/sys/bus/platform/devices");
        link(&format!("{}/subsystem", parent.dir()), "../../../bus/platform");
        link(&format!("/sys/bus/platform/devices/{}", n), &format!("../../../devices/platform/{}", n));
    }
    minor_node(parent, &format!("card{}", index), index, &up);
    link(&format!("/dev/dri/by-path/{}-card", parent.by_path()), &format!("../card{}", index));
    if let Some(r) = render {
        minor_node(parent, &format!("renderD{}", r), r, &up);
        link(&format!("/dev/dri/by-path/{}-render", parent.by_path()), &format!("../renderD{}", r));
    }
}

/// The outputs of card `index`, replacing the ones listed before. True if
/// a monitor came or went.
pub fn set_connectors(parent: &Parent, index: u32, list: &[Connector]) -> bool {
    static LAST: spin::Mutex<Vec<(u32, String, bool, Vec<u8>)>> = spin::Mutex::new(Vec::new());
    let now: Vec<_> = list.iter().map(|c| (index, String::from(c.name), c.connected, Vec::from(c.edid))).collect();
    let mut last = LAST.lock();
    let changed = !last.is_empty() && *last != now;
    *last = now;
    drop(last);
    let card = format!("{}/drm/card{}", parent.dir(), index);
    remove_connectors(&card, index);
    for c in list {
        let name = format!("card{}-{}", index, c.name);
        let d = format!("{}/{}", card, name);
        dir(&d);
        text(&format!("{}/status", d), if c.connected { "connected\n" } else { "disconnected\n" });
        text(&format!("{}/enabled", d), if c.enabled { "enabled\n" } else { "disabled\n" });
        text(&format!("{}/dpms", d), if c.enabled { "On\n" } else { "Off\n" });
        text(&format!("{}/modes", d), &c.modes.iter().map(|m| format!("{}\n", m)).collect::<String>());
        let _ = vfs::unlink(&format!("{}/edid", d), false);
        let _ = vfs::create(&format!("{}/edid", d), Kind::File(Vec::from(c.edid)), 0o444, 0, 0);
        link(&format!("/sys/class/drm/{}", name), &format!("../..{}", &d["/sys".len()..]));
    }
    changed
}

fn rmtree(path: &str) {
    let Ok(n) = vfs::lookup(path, false) else { return };
    if n.is_dir() {
        for (name, _) in vfs::entries(&n) { rmtree(&format!("{}/{}", path, name)); }
        let _ = vfs::unlink(path, true);
    } else {
        let _ = vfs::unlink(path, false);
    }
}

fn remove_connectors(card: &str, index: u32) {
    let Ok(n) = vfs::lookup(card, false) else { return };
    let prefix = format!("card{}-", index);
    for (name, _) in vfs::entries(&n) {
        if name.starts_with(&prefix) {
            rmtree(&format!("{}/{}", card, name));
            let _ = vfs::unlink(&format!("/sys/class/drm/{}", name), false);
        }
    }
}

/// Take card `index` (and its render node) away again.
pub fn remove_card(parent: &Parent, index: u32, render: Option<u32>) {
    let card = format!("{}/drm/card{}", parent.dir(), index);
    remove_connectors(&card, index);
    rmtree(&card);
    let _ = vfs::unlink(&format!("/sys/class/drm/card{}", index), false);
    let _ = vfs::unlink(&format!("/sys/dev/char/226:{}", index), false);
    let _ = vfs::unlink(&format!("/dev/dri/by-path/{}-card", parent.by_path()), false);
    if let Some(r) = render {
        rmtree(&format!("{}/drm/renderD{}", parent.dir(), r));
        let _ = vfs::unlink(&format!("/sys/class/drm/renderD{}", r), false);
        let _ = vfs::unlink(&format!("/sys/dev/char/226:{}", r), false);
        let _ = vfs::unlink(&format!("/dev/dri/by-path/{}-render", parent.by_path()), false);
    }
    let _ = vfs::unlink(&format!("{}/drm", parent.dir()), true);
}
