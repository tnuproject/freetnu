//! USB devices in /sys, the way libusb, usbutils, printers and scanners look
//! for them: /sys/bus/usb/devices has usbB (the controller itself), B-P.P
//! (a device, by the ports on the way to it) and B-P.P:C.I (its interfaces),
//! links to directories below the controller's PCI device.
use crate::fs::vfs::{self, Device, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

/// What there is to know of a new device.
pub struct Info {
    pub bus: u8, pub num: u8,
    /// the directory of the controller
    pub pci: String,
    /// ports from the controller to the device
    pub ports: Vec<u8>,
    /// xHCI's number of the speed, 1..=5
    pub speed: u32,
    /// device descriptor and configuration descriptor
    pub desc: Vec<u8>,
    /// manufacturer, product, serial number
    pub names: [String; 3],
    pub hub_ports: u8, pub root_ports: u8,
}

const BUS: &str = "/sys/bus/usb/devices";

fn text(d: &str, name: &str, s: &str) { bytes(d, name, s.as_bytes()) }
fn bytes(d: &str, name: &str, s: &[u8]) {
    let p = format!("{}/{}", d, name);
    let _ = vfs::unlink(&p, false);
    let _ = vfs::create(&p, Kind::File(Vec::from(s)), 0o444, 0, 0);
}
fn link(path: &str, to: &str) {
    let _ = vfs::unlink(path, false);
    let _ = vfs::create(path, Kind::Symlink(String::from(to)), 0o777, 0, 0);
}
fn dir(p: &str) { let _ = vfs::mkdir_p(p, 0o755, 0, 0); }
fn w16(d: &[u8], i: usize) -> u16 { d.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) }

/// "1-4.2": the name of a device, from its bus and its ports.
pub fn name(bus: u8, ports: &[u8]) -> String {
    if ports.is_empty() { return format!("usb{}", bus); }
    let mut s = format!("{}-{}", bus, ports[0]);
    for p in &ports[1..] { s.push_str(&format!(".{}", p)); }
    s
}
/// Its directory: every hub on the way has one, and the device is below it.
fn place(pci: &str, bus: u8, ports: &[u8]) -> String {
    let mut s = format!("{}/usb{}", pci, bus);
    for n in 1..=ports.len() { s.push('/'); s.push_str(&name(bus, &ports[..n])); }
    s
}
fn node(bus: u8, num: u8) -> String { format!("/dev/bus/usb/{:03}/{:03}", bus, num) }

fn uevent_text(i: &Info, minor: u32) -> String {
    let d = &i.desc;
    format!("MAJOR=189\nMINOR={}\nDEVNAME=bus/usb/{:03}/{:03}\nDEVTYPE=usb_device\nDRIVER=usb\nPRODUCT={:x}/{:x}/{:x}\nTYPE={}/{}/{}\nBUSNUM={:03}\nDEVNUM={:03}\n",
        minor, i.bus, i.num, w16(d, 8), w16(d, 10), w16(d, 12), d[4], d[5], d[6], i.bus, i.num)
}

/// Is there something for it already? The controllers get theirs with the
/// first device on them.
pub fn add(i: &Info) {
    if i.desc.len() < 18 + 9 { return; }
    if !i.ports.is_empty() && vfs::lookup(&format!("{}/usb{}", BUS, i.bus), true).is_err() { add(&root(i)); }
    let at = place(&i.pci, i.bus, &i.ports);
    let n = name(i.bus, &i.ports);
    let minor = (i.bus as u32 - 1) * 128 + i.num as u32 - 1;
    let d = &i.desc;
    dir(&at); dir(BUS); dir("/sys/dev/char");
    for (f, v) in [("bDeviceClass", d[4]), ("bDeviceSubClass", d[5]), ("bDeviceProtocol", d[6])] { text(&at, f, &format!("{:02x}\n", v)); }
    for (f, v) in [("idVendor", w16(d, 8)), ("idProduct", w16(d, 10)), ("bcdDevice", w16(d, 12))] { text(&at, f, &format!("{:04x}\n", v)); }
    for (f, v) in [("bMaxPacketSize0", if i.speed >= 4 { 9 } else { d[7] }), ("bNumConfigurations", d[17]), ("bConfigurationValue", d[18 + 5]), ("busnum", i.bus), ("devnum", i.num), ("maxchild", i.hub_ports)] { text(&at, f, &format!("{}\n", v)); }
    text(&at, "bNumInterfaces", &format!("{:2}\n", d[18 + 4]));
    text(&at, "bmAttributes", &format!("{:02x}\n", d[18 + 7]));
    text(&at, "bMaxPower", &format!("{}mA\n", d[18 + 8] as u32 * if i.speed >= 4 { 8 } else { 2 }));
    text(&at, "version", &format!("{:2x}.{:02x}\n", d[3], d[2]));
    text(&at, "speed", match i.speed { 1 => "12\n", 2 => "1.5\n", 3 => "480\n", 4 => "5000\n", _ => "10000\n" });
    text(&at, "devpath", &if i.ports.is_empty() { String::from("0\n") } else { format!("{}\n", n.split_once('-').map_or("", |x| x.1)) });
    text(&at, "configuration", "\n");
    text(&at, "authorized", "1\n");
    text(&at, "rx_lanes", "1\n");
    text(&at, "tx_lanes", "1\n");
    text(&at, "urbnum", "0\n");
    text(&at, "removable", "unknown\n");
    text(&at, "dev", &format!("189:{}\n", minor));
    for (f, s) in ["manufacturer", "product", "serial"].iter().zip(&i.names) { if !s.is_empty() { text(&at, f, &format!("{}\n", s)); } }
    bytes(&at, "descriptors", d);
    let ue = uevent_text(i, minor);
    text(&at, "uevent", &ue);
    link(&format!("{}/subsystem", at), "/sys/bus/usb");
    link(&format!("{}/{}", BUS, n), &format!("../../..{}", &at["/sys".len()..]));
    link(&format!("/sys/dev/char/189:{}", minor), &format!("../..{}", &at["/sys".len()..]));
    if !i.ports.is_empty() {
        let p = node(i.bus, i.num);
        dir(p.rsplit_once('/').unwrap().0);
        let _ = vfs::unlink(&p, false);
        let _ = vfs::create(&p, Kind::Dev(Device::Usb((i.bus as u16) << 8 | (i.num - 1) as u16)), 0o664, 0, 0);
    }
    crate::net::uevent("add", &at, "usb", &ue);
    interfaces(i, &at, &n);
}

/// The interfaces of the configuration, each in its first setting.
fn interfaces(i: &Info, at: &str, n: &str) {
    let c = &i.desc[18..];
    let (mut k, mut cur) = (0, None::<String>);
    let mut seen: Vec<u8> = Vec::new();
    while k + 2 <= c.len() {
        let len = c[k] as usize;
        if len < 2 || k + len > c.len() { break; }
        let b = &c[k..k + len];
        if b[1] == 4 && len >= 9 {
            cur = None;
            if !seen.contains(&b[2]) {
                seen.push(b[2]);
                let name = format!("{}:{}.{}", if i.ports.is_empty() { format!("{}-0", i.bus) } else { String::from(n) }, c[5], b[2]);
                let d = format!("{}/{}", at, name);
                dir(&d);
                for (f, v) in [("bInterfaceNumber", b[2]), ("bNumEndpoints", b[4]), ("bInterfaceClass", b[5]), ("bInterfaceSubClass", b[6]), ("bInterfaceProtocol", b[7])] { text(&d, f, &format!("{:02x}\n", v)); }
                text(&d, "bAlternateSetting", &format!("{:2}\n", b[3]));
                let e = &i.desc;
                let alias = format!("usb:v{:04X}p{:04X}d{:04X}dc{:02X}dsc{:02X}dp{:02X}ic{:02X}isc{:02X}ip{:02X}in{:02X}", w16(e, 8), w16(e, 10), w16(e, 12), e[4], e[5], e[6], b[5], b[6], b[7], b[2]);
                text(&d, "modalias", &format!("{}\n", alias));
                let ue = format!("DEVTYPE=usb_interface\nPRODUCT={:x}/{:x}/{:x}\nTYPE={}/{}/{}\nINTERFACE={}/{}/{}\nMODALIAS={}\n", w16(e, 8), w16(e, 10), w16(e, 12), e[4], e[5], e[6], b[5], b[6], b[7], alias);
                text(&d, "uevent", &ue);
                link(&format!("{}/subsystem", d), "/sys/bus/usb");
                link(&format!("{}/{}", BUS, name), &format!("../../..{}", &d["/sys".len()..]));
                crate::net::uevent("add", &d, "usb", &ue);
                cur = Some(d);
            }
        } else if b[1] == 5 && len >= 7 {
            if let Some(d) = &cur {
                let e = format!("{}/ep_{:02x}", d, b[2]);
                dir(&e);
                text(&e, "bEndpointAddress", &format!("{:02x}\n", b[2]));
                text(&e, "bmAttributes", &format!("{:02x}\n", b[3]));
                text(&e, "wMaxPacketSize", &format!("{:04x}\n", w16(b, 4)));
                text(&e, "bInterval", &format!("{:02x}\n", b[6]));
                text(&e, "type", match b[3] & 3 { 0 => "Control\n", 1 => "Isoc\n", 2 => "Bulk\n", _ => "Interrupt\n" });
                text(&e, "direction", if b[2] & 0x80 != 0 { "in\n" } else { "out\n" });
            }
        }
        k += len;
    }
}

/// The controller as a hub, which it is to its users.
fn root(of: &Info) -> Info {
    let mut desc = Vec::new();
    desc.extend_from_slice(&[18, 1, 0x10, 3, 9, 0, 3, 9, 0, 0, 1, 0, 0, 1, 3, 2, 1, 1]);
    desc.extend_from_slice(&[9, 2, 25, 0, 1, 1, 0, 0xE0, 0]);
    desc.extend_from_slice(&[9, 4, 0, 0, 1, 9, 0, 0, 0]);
    desc.extend_from_slice(&[7, 5, 0x81, 3, 4, 0, 12]);
    let pci = of.pci.rsplit('/').next().unwrap_or("");
    Info { bus: of.bus, num: 1, pci: of.pci.clone(), ports: Vec::new(), speed: 4, desc, names: [String::from("FreeTNU"), String::from("USB controller"), String::from(pci)], hub_ports: of.root_ports, root_ports: 0 }
}

fn number(bus: u8, num: u8) -> String { format!("/sys/dev/char/189:{}", (bus as u32 - 1) * 128 + num as u32 - 1) }

/// The directory of a device
pub fn dir_of(bus: u8, num: u8) -> Option<String> {
    let n = vfs::lookup(&number(bus, num), false).ok()?;
    let to = match &n.inner.lock().kind { Kind::Symlink(s) => s.clone(), _ => return None };
    Some(format!("/sys{}", to.trim_start_matches("../..")))
}

/// Everything about device `num` of bus `bus` goes again.
pub fn remove(bus: u8, num: u8) {
    let _ = vfs::unlink(&node(bus, num), false);
    let Some(at) = dir_of(bus, num) else { return };
    let _ = vfs::unlink(&number(bus, num), false);
    let ue = vfs::read_file(&format!("{}/uevent", at)).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    if let Ok(d) = vfs::lookup(&at, true) {
        for (name, _) in vfs::entries(&d) {
            if name.contains(':') { let _ = vfs::unlink(&format!("{}/{}", BUS, name), false); crate::net::uevent("remove", &format!("{}/{}", at, name), "usb", ""); }
        }
    }
    if let Some(name) = at.rsplit('/').next() { let _ = vfs::unlink(&format!("{}/{}", BUS, name), false); }
    rmtree(&at);
    crate::net::uevent("remove", &at, "usb", &ue);
}

pub fn rmtree(path: &str) {
    let Ok(n) = vfs::lookup(path, false) else { return };
    if n.is_dir() {
        for (name, _) in vfs::entries(&n) { rmtree(&format!("{}/{}", path, name)); }
        let _ = vfs::unlink(path, true);
    } else {
        let _ = vfs::unlink(path, false);
    }
}
