//! tnu-udisksd: the UDisks2 D-Bus API (org.freedesktop.UDisks2) for USB
//! disks, on top of FreeTNU's block devices and volume mounts.
//!
//! Plasma's Disks & Devices notifier, Dolphin's Places panel and every
//! program using KDE Solid or GIO find removable disks through UDisks2. The
//! kernel already mounts a USB stick on /media/<label> when it is plugged
//! in; this service publishes the stick's drive and block devices, their
//! filesystems and mount points, and carries out Mount, Unmount, Eject and
//! PowerOff (unmount every volume so the stick can be pulled out).
//! Internal disks are not exported: the FreeTNU root and the EFI partition
//! are not something to mount from a file manager.
//!
//! Objects (as UDisks 2.10):
//!   /org/freedesktop/UDisks2                     ObjectManager
//!   /org/freedesktop/UDisks2/Manager             Manager
//!   /org/freedesktop/UDisks2/drives/<id>         Drive
//!   /org/freedesktop/UDisks2/block_devices/<sdX> Block (+ Filesystem, Partition, PartitionTable)
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::collections::BTreeMap;
use tnu::dbus::{self, as_, asasv, asv, ay, o, s, Bus, Msg, Val};
use tnu::{fs, sys};

tnu::entry!(main);

const ROOT: &str = "/org/freedesktop/UDisks2";
const MANAGER: &str = "/org/freedesktop/UDisks2/Manager";
const I_OM: &str = "org.freedesktop.DBus.ObjectManager";
const I_MGR: &str = "org.freedesktop.UDisks2.Manager";
const I_DRIVE: &str = "org.freedesktop.UDisks2.Drive";
const I_BLOCK: &str = "org.freedesktop.UDisks2.Block";
const I_FS: &str = "org.freedesktop.UDisks2.Filesystem";
const I_PART: &str = "org.freedesktop.UDisks2.Partition";
const I_PTABLE: &str = "org.freedesktop.UDisks2.PartitionTable";
const E_FAILED: &str = "org.freedesktop.UDisks2.Error.Failed";

#[derive(Clone, PartialEq)]
struct Dev {
    name: String,
    size: u64,
    /// the whole disk this belongs to (itself for a disk)
    disk: String,
    part: u32,
    model: String,
    serial: String,
    part_name: String,
    part_uuid: String,
    part_type: String,
    fstype: String,
    label: String,
    uuid: String,
    mounts: Vec<String>,
}

impl Dev {
    fn path(&self) -> String { format!("{}/block_devices/{}", ROOT, self.name) }
    fn drive(&self) -> String { format!("{}/drives/usb_{}", ROOT, self.disk) }
}

fn le16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn le32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

/// (type, label, uuid) from the superblock, as blkid reports them.
fn probe(name: &str) -> (String, String, String) {
    let fd = sys::open(&format!("/dev/{}", name), sys::O_RDONLY, 0);
    if fd < 0 { return Default::default(); }
    let mut b = vec![0u8; 4096];
    let n = sys::read(fd as i32, &mut b);
    sys::close(fd as i32);
    if n < 2048 { return Default::default(); }
    let txt = |x: &[u8]| String::from_utf8_lossy(&x[..x.iter().position(|&c| c == 0).unwrap_or(x.len())]).trim().to_string();
    if le16(&b, 1024 + 56) == 0xEF53 {
        let (compat, incompat) = (le32(&b, 1024 + 92), le32(&b, 1024 + 96));
        let t = if incompat & 0x2c0 != 0 { "ext4" } else if compat & 4 != 0 { "ext3" } else { "ext2" };
        let u = &b[1024 + 104..1024 + 120];
        let uuid = format!("{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            u[0], u[1], u[2], u[3], u[4], u[5], u[6], u[7], u[8], u[9], u[10], u[11], u[12], u[13], u[14], u[15]);
        return (String::from(t), txt(&b[1024 + 120..1024 + 136]), uuid);
    }
    if &b[3..11] == b"EXFAT   " {
        let sn = le32(&b, 100);
        return (String::from("exfat"), String::new(), format!("{:04X}-{:04X}", sn >> 16, sn & 0xffff));
    }
    if &b[3..11] == b"NTFS    " { return (String::from("ntfs"), String::new(), String::new()); }
    let fat32 = &b[82..87] == b"FAT32";
    if fat32 || &b[54..59] == b"FAT16" || &b[54..59] == b"FAT12" {
        let (lo, so) = if fat32 { (71, 67) } else { (43, 39) };
        let mut l = txt(&b[lo..lo + 11]);
        if l == "NO NAME" { l.clear(); }
        let sn = le32(&b, so);
        return (String::from("vfat"), l, format!("{:04X}-{:04X}", sn >> 16, sn & 0xffff));
    }
    Default::default()
}

/// The USB disks and their partitions.
fn scan(old: &[Dev]) -> Vec<Dev> {
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let mut out: Vec<Dev> = Vec::new();
    let mut disk = String::new();
    let mut usb = false;
    let (mut model, mut serial) = (String::new(), String::new());
    for l in sys::block_devices().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 5 { continue; }
        let part = f[3] == "part";
        if !part { disk = f[0].to_string(); usb = f[3] == "USB"; model = f[4].trim().to_string(); serial = f.get(7).map(|x| x.to_string()).unwrap_or_default(); }
        if !usb { continue; }
        let name = f[0].to_string();
        let dev = format!("/dev/{}", name);
        let mut ms: Vec<String> = mounts.lines().filter_map(|m| {
            let x: Vec<&str> = m.split_whitespace().collect();
            if x.len() > 1 && x[0] == dev { Some(x[1].replace("\\040", " ")) } else { None }
        }).collect();
        ms.sort();
        // superblocks are read again only when something changed
        let (fstype, mut label, uuid) = match old.iter().find(|d| d.name == name && d.size == f[1].parse().unwrap_or(0)) {
            Some(d) => (d.fstype.clone(), d.label.clone(), d.uuid.clone()),
            None => probe(&name),
        };
        // exFAT keeps its label in the root directory: the automount point is named after it
        if fstype == "exfat" && label.is_empty() {
            if let Some(m) = ms.iter().find(|m| m.starts_with("/media/")) { label = m.trim_start_matches("/media/").to_string(); }
        }
        let num = if part { name.trim_start_matches(disk.as_str()).trim_start_matches('p').parse().unwrap_or(0) } else { 0 };
        out.push(Dev {
            name, size: f[1].parse().unwrap_or(0), disk: disk.clone(), part: num, model: model.clone(), serial: serial.clone(),
            part_name: if part { f[4].to_string() } else { String::new() },
            part_uuid: f.get(5).map(|x| x.to_string()).unwrap_or_default(),
            part_type: f.get(6).map(|x| x.to_string()).unwrap_or_default(),
            fstype, label, uuid, mounts: ms,
        });
    }
    out
}

fn cstr_ay(p: &str) -> Val { let mut b = p.as_bytes().to_vec(); b.push(0); ay(&b) }
fn aay(list: &[String]) -> Val { Val::A("ay".into(), list.iter().map(|p| cstr_ay(p)).collect()) }

fn has_parts(devs: &[Dev], d: &Dev) -> bool { d.part == 0 && devs.iter().any(|x| x.part != 0 && x.disk == d.name) }

fn drive_props(devs: &[Dev], d: &Dev) -> Vec<(&'static str, Val)> {
    let (vendor, model) = match d.model.split_once(' ') { Some((v, m)) => (v.to_string(), m.to_string()), None => (String::new(), d.model.clone()) };
    let _ = devs;
    vec![
        ("Vendor", s(&vendor)), ("Model", s(&model)), ("Revision", s("")), ("Serial", s(&d.serial)), ("WWN", s("")),
        ("Id", s(&format!("usb-{}", d.name))), ("Configuration", asv(Vec::new())), ("Media", s("thumb")),
        ("MediaCompatibility", as_(&["thumb"])), ("MediaRemovable", Val::B(false)), ("MediaAvailable", Val::B(true)),
        ("MediaChangeDetected", Val::B(true)), ("Size", Val::T(d.size)), ("TimeDetected", Val::T(0)), ("TimeMediaDetected", Val::T(0)),
        ("Optical", Val::B(false)), ("OpticalBlank", Val::B(false)), ("OpticalNumTracks", Val::U(0)), ("OpticalNumAudioTracks", Val::U(0)),
        ("OpticalNumDataTracks", Val::U(0)), ("OpticalNumSessions", Val::U(0)), ("RotationRate", Val::I(0)),
        ("ConnectionBus", s("usb")), ("Seat", s("seat0")), ("Removable", Val::B(true)), ("Ejectable", Val::B(true)),
        ("SortKey", s(&format!("01hotplug/{}", d.name))), ("CanPowerOff", Val::B(true)), ("SiblingId", s("")),
    ]
}

/// Interfaces and properties of a block device object.
fn block_ifaces(devs: &[Dev], d: &Dev) -> Vec<(&'static str, Vec<(&'static str, Val)>)> {
    let dev = format!("/dev/{}", d.name);
    let usage = if d.fstype.is_empty() { "" } else { "filesystem" };
    let mut v = vec![(I_BLOCK, vec![
        ("Device", cstr_ay(&dev)), ("PreferredDevice", cstr_ay(&dev)), ("Symlinks", aay(&[])),
        ("DeviceNumber", Val::T(0)), ("Id", s(&if d.uuid.is_empty() { String::new() } else { format!("by-uuid-{}", d.uuid) })),
        ("Size", Val::T(d.size)), ("ReadOnly", Val::B(false)), ("Drive", o(&d.drive())),
        ("MDRaid", o("/")), ("MDRaidMember", o("/")), ("IdUsage", s(usage)), ("IdType", s(&d.fstype)),
        ("IdVersion", s(match d.fstype.as_str() { "vfat" => "FAT32", "exfat" => "1.0", _ => "" })),
        ("IdLabel", s(&d.label)), ("IdUUID", s(&d.uuid)),
        ("Configuration", Val::A("(sa{sv})".into(), Vec::new())), ("CryptoBackingDevice", o("/")),
        ("HintPartitionable", Val::B(d.part == 0)), ("HintSystem", Val::B(false)), ("HintIgnore", Val::B(false)),
        ("HintAuto", Val::B(true)), ("HintName", s("")), ("HintIconName", s("")), ("HintSymbolicIconName", s("")),
        ("UserspaceMountOptions", as_(&[])),
    ])];
    if !d.fstype.is_empty() {
        v.push((I_FS, vec![("MountPoints", aay(&d.mounts)), ("Size", Val::T(d.size))]));
    }
    if d.part != 0 {
        v.push((I_PART, vec![
            ("Number", Val::U(d.part)), ("Type", s(&d.part_type.to_lowercase())), ("Flags", Val::T(0)), ("Offset", Val::T(0)),
            ("Size", Val::T(d.size)), ("Name", s(&d.part_name)), ("UUID", s(&d.part_uuid.to_lowercase())),
            ("Table", o(&format!("{}/block_devices/{}", ROOT, d.disk))), ("IsContainer", Val::B(false)), ("IsContained", Val::B(false)),
        ]));
    } else if has_parts(devs, d) {
        let parts: Vec<String> = devs.iter().filter(|x| x.part != 0 && x.disk == d.name).map(|x| x.path()).collect();
        let ty = if d.part_type.is_empty() && devs.iter().any(|x| x.disk == d.name && x.part_type.len() <= 4 && x.part != 0) { "dos" } else { "gpt" };
        v.push((I_PTABLE, vec![("Type", s(ty)), ("Partitions", dbus::ao(&parts))]));
    }
    v
}

fn mgr_props() -> Vec<(&'static str, Val)> {
    vec![("Version", s("2.10.1")), ("SupportedFilesystems", as_(&["vfat", "exfat", "ext2", "ext3", "ext4", "ntfs"])),
        ("SupportedEncryptionTypes", as_(&[])), ("DefaultEncryptionType", s(""))]
}

/// Every object: path -> interfaces.
fn objects(devs: &[Dev]) -> BTreeMap<String, Vec<(&'static str, Vec<(&'static str, Val)>)>> {
    let mut m = BTreeMap::new();
    m.insert(String::from(MANAGER), vec![(I_MGR, mgr_props())]);
    for d in devs {
        if d.part == 0 { m.insert(d.drive(), vec![(I_DRIVE, drive_props(devs, d))]); }
        m.insert(d.path(), block_ifaces(devs, d));
    }
    m
}

fn ifaces_val(list: Vec<(&'static str, Vec<(&'static str, Val)>)>) -> Val { asasv(list) }

fn introspect(devs: &[Dev], path: &str) -> String {
    let mut x = String::from("<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n<node>\n");
    x.push_str(" <interface name=\"org.freedesktop.DBus.Properties\"/>\n <interface name=\"org.freedesktop.DBus.Introspectable\"/>\n <interface name=\"org.freedesktop.DBus.Peer\"/>\n");
    let objs = objects(devs);
    if path == ROOT {
        x.push_str(&format!(" <interface name=\"{}\"><method name=\"GetManagedObjects\"><arg type=\"a{{oa{{sa{{sv}}}}}}\" direction=\"out\"/></method>\
            <signal name=\"InterfacesAdded\"><arg type=\"o\"/><arg type=\"a{{sa{{sv}}}}\"/></signal><signal name=\"InterfacesRemoved\"><arg type=\"o\"/><arg type=\"as\"/></signal></interface>\n", I_OM));
        x.push_str(" <node name=\"Manager\"/>\n <node name=\"block_devices\"/>\n <node name=\"drives\"/>\n");
    } else if path == "/" || path == "/org" || path == "/org/freedesktop" {
        x.push_str(&format!(" <node name=\"{}\"/>\n", match path { "/" => "org", "/org" => "freedesktop", _ => "UDisks2" }));
    } else if path == format!("{}/block_devices", ROOT) || path == format!("{}/drives", ROOT) {
        for k in objs.keys() { if let Some(rest) = k.strip_prefix(&format!("{}/", path)) { x.push_str(&format!(" <node name=\"{}\"/>\n", rest)); } }
    } else if let Some(list) = objs.get(path) {
        for (iface, props) in list {
            x.push_str(&format!(" <interface name=\"{}\">\n", iface));
            let methods: &[&str] = match *iface {
                I_FS => &["<method name=\"Mount\"><arg name=\"options\" type=\"a{sv}\" direction=\"in\"/><arg name=\"mount_path\" type=\"s\" direction=\"out\"/></method>",
                          "<method name=\"Unmount\"><arg name=\"options\" type=\"a{sv}\" direction=\"in\"/></method>"],
                I_DRIVE => &["<method name=\"Eject\"><arg name=\"options\" type=\"a{sv}\" direction=\"in\"/></method>",
                             "<method name=\"PowerOff\"><arg name=\"options\" type=\"a{sv}\" direction=\"in\"/></method>"],
                I_BLOCK => &["<method name=\"Rescan\"><arg name=\"options\" type=\"a{sv}\" direction=\"in\"/></method>"],
                _ => &[],
            };
            for m in methods { x.push_str("  "); x.push_str(m); x.push('\n'); }
            for (n, v) in props { x.push_str(&format!("  <property name=\"{}\" type=\"{}\" access=\"read\"/>\n", n, v.sig())); }
            x.push_str(" </interface>\n");
        }
    }
    x.push_str("</node>\n");
    x
}

fn unmount_all(d: &Dev) -> Result<(), String> {
    for m in &d.mounts {
        sys::sync();
        let r = sys::umount(m);
        if r < 0 { return Err(format!("cannot unmount {}: {}", m, sys::strerror(r))); }
        if m.starts_with("/media/") { let _ = sys::rmdir(m); }
    }
    Ok(())
}

fn mount(bus: &mut Bus, d: &Dev, sender: &str) -> Result<String, String> {
    if let Some(m) = d.mounts.first() { return Err(format!("already mounted at {}", m)); }
    let base: String = if d.label.is_empty() { d.name.clone() } else { d.label.chars().map(|c| if c == '/' || c.is_control() { '_' } else { c }).collect() };
    let mut target = format!("/media/{}", base);
    let mut k = 1;
    while fs::exists(&target) { k += 1; target = format!("/media/{}_{}", base, k); }
    fs::mkdir_p(&target, 0o755).map_err(|e| format!("{}: {}", target, sys::strerror(e)))?;
    let uid = bus.uid_of(sender).unwrap_or(0);
    let data = if matches!(d.fstype.as_str(), "vfat" | "exfat") { format!("uid={},gid={},fmask=0022,dmask=0022", uid, uid) } else { String::new() };
    let r = sys::mount_data(&format!("/dev/{}", d.name), &target, "", 0, &data);
    if r < 0 { let _ = sys::rmdir(&target); return Err(format!("cannot mount /dev/{}: {}", d.name, sys::strerror(r))); }
    sys::klog(&format!("udisks: /dev/{} mounted on {}", d.name, target));
    Ok(target)
}

struct St { devs: Vec<Dev> }

fn handle(bus: &mut Bus, st: &mut St, m: &Msg) -> bool {
    let a = m.args();
    let arg_s = |i: usize| a.get(i).and_then(|x| x.str()).unwrap_or("").to_string();
    let mut changed = false;
    match (m.iface.as_str(), m.member.as_str()) {
        ("org.freedesktop.DBus.Peer", "Ping") => bus.reply(m, &[]),
        (_, "Introspect") => bus.reply(m, &[s(&introspect(&st.devs, &m.path))]),
        (I_OM, "GetManagedObjects") | ("", "GetManagedObjects") => {
            let items: Vec<Val> = objects(&st.devs).into_iter().map(|(p, l)| Val::E(Box::new(o(&p)), Box::new(ifaces_val(l)))).collect();
            bus.reply(m, &[Val::A("{oa{sa{sv}}}".into(), items)]);
        }
        ("org.freedesktop.DBus.Properties", "Get") | ("org.freedesktop.DBus.Properties", "GetAll") => {
            let (iface, name) = (arg_s(0), arg_s(1));
            let objs = objects(&st.devs);
            let props = objs.get(&m.path).and_then(|l| l.iter().find(|(i, _)| *i == iface).map(|(_, p)| p.clone()));
            match (m.member.as_str(), props) {
                ("GetAll", p) => bus.reply(m, &[asv(p.unwrap_or_default())]),
                (_, Some(p)) => match p.into_iter().find(|(k, _)| *k == name) {
                    Some((_, v)) => bus.reply(m, &[dbus::v(v)]),
                    None => bus.error(m, "org.freedesktop.DBus.Error.UnknownProperty", &format!("no property {}", name)),
                },
                _ => bus.error(m, "org.freedesktop.DBus.Error.UnknownInterface", &format!("no interface {}", iface)),
            }
        }
        (I_FS, "Mount") => {
            match st.devs.iter().find(|d| d.path() == m.path).cloned() {
                Some(d) => match mount(bus, &d, &m.sender) {
                    Ok(t) => { bus.reply(m, &[s(&t)]); changed = true; }
                    Err(e) => bus.error(m, if e.starts_with("already") { "org.freedesktop.UDisks2.Error.AlreadyMounted" } else { E_FAILED }, &e),
                },
                None => bus.error(m, E_FAILED, "no such device"),
            }
        }
        (I_FS, "Unmount") => {
            match st.devs.iter().find(|d| d.path() == m.path).cloned() {
                Some(d) if d.mounts.is_empty() => bus.error(m, "org.freedesktop.UDisks2.Error.NotMounted", "not mounted"),
                Some(d) => match unmount_all(&d) {
                    Ok(()) => { sys::klog(&format!("udisks: /dev/{} unmounted", d.name)); bus.reply(m, &[]); changed = true; }
                    Err(e) => bus.error(m, "org.freedesktop.UDisks2.Error.DeviceBusy", &e),
                },
                None => bus.error(m, E_FAILED, "no such device"),
            }
        }
        (I_DRIVE, "Eject") | (I_DRIVE, "PowerOff") => {
            let devs: Vec<Dev> = st.devs.iter().filter(|d| d.drive() == m.path).cloned().collect();
            if devs.is_empty() { bus.error(m, E_FAILED, "no such drive"); return false; }
            let mut err = None;
            for d in &devs { if let Err(e) = unmount_all(d) { err = Some(e); break; } }
            match err {
                Some(e) => bus.error(m, "org.freedesktop.UDisks2.Error.DeviceBusy", &e),
                None => { sys::sync(); sys::klog(&format!("udisks: /dev/{} can be removed safely", devs[0].disk)); bus.reply(m, &[]); changed = true; }
            }
        }
        (I_BLOCK, "Rescan") => { bus.reply(m, &[]); changed = true; }
        _ => { if !m.no_reply() { bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("no method {}.{}", m.iface, m.member)); } }
    }
    changed
}

/// Signal what changed between two scans.
fn publish(bus: &mut Bus, old: &[Dev], new: &[Dev]) {
    let (a, b) = (objects(old), objects(new));
    for (p, l) in &a {
        if !b.contains_key(p) {
            let names: Vec<&str> = l.iter().map(|(i, _)| *i).collect();
            bus.signal(ROOT, I_OM, "InterfacesRemoved", &[o(p), as_(&names)]);
        }
    }
    for (p, l) in b {
        if !a.contains_key(&p) {
            bus.signal(ROOT, I_OM, "InterfacesAdded", &[o(&p), ifaces_val(l)]);
        }
    }
    for d in new {
        if let Some(od) = old.iter().find(|x| x.name == d.name) {
            if od.mounts != d.mounts && !d.fstype.is_empty() {
                bus.props_changed(&d.path(), I_FS, vec![("MountPoints", aay(&d.mounts))]);
            }
            if od.label != d.label { bus.props_changed(&d.path(), I_BLOCK, vec![("IdLabel", s(&d.label))]); }
        }
    }
}

fn main() -> i32 {
    let mut bus = None;
    for _ in 0..150 {
        match Bus::connect(dbus::SYSTEM_BUS) { Ok(b) => { bus = Some(b); break; } Err(_) => sys::sleep_ms(200) }
    }
    let Some(mut bus) = bus else { eprintln!("tnu-udisksd: cannot connect to the system bus"); return 1; };
    if !bus.own("org.freedesktop.UDisks2") { eprintln!("tnu-udisksd: cannot own org.freedesktop.UDisks2"); return 1; }
    let mut st = St { devs: scan(&[]) };
    sys::klog(&format!("tnu-udisksd: providing org.freedesktop.UDisks2 ({} USB block devices)", st.devs.len()));
    let mut last = sys::clock_monotonic_ms();
    loop {
        let now = sys::clock_monotonic_ms();
        let wait = (last + 1500).saturating_sub(now).min(1500) as i32;
        let mut rescan = false;
        match bus.recv(wait) {
            Err(()) => { eprintln!("tnu-udisksd: the system bus went away"); return 1; }
            Ok(Some(m)) => { if m.kind == dbus::CALL { rescan = handle(&mut bus, &mut st, &m); } if !rescan { continue; } }
            Ok(None) => {}
        }
        last = sys::clock_monotonic_ms();
        let new = scan(&st.devs);
        if new != st.devs { publish(&mut bus, &st.devs, &new); st.devs = new; }
    }
}
