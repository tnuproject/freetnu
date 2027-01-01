//! /sys/class/net, as Linux shows its interfaces: programs that watch the
//! network (status bars, btop, udev clients) look here and nowhere else.
//! And SIOCETHTOOL, the other half of what they ask.
use super::iface::{IfKind, Ifnet, IFF_LOOPBACK, IFF_UP};
use crate::fs::vfs::{self, Kind, ProcFile};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

const ATTRS: [&str; 20] = ["address", "addr_len", "broadcast", "carrier", "dev_id", "dev_port", "dormant", "duplex", "flags", "ifalias", "ifindex", "iflink",
    "link_mode", "mtu", "name_assign_type", "operstate", "speed", "tx_queue_len", "type", "uevent"];
const COUNTERS: [&str; 23] = ["rx_bytes", "rx_packets", "rx_errors", "rx_dropped", "tx_bytes", "tx_packets", "tx_errors", "tx_dropped", "collisions", "multicast",
    "rx_compressed", "rx_crc_errors", "rx_fifo_errors", "rx_frame_errors", "rx_length_errors", "rx_missed_errors", "rx_over_errors", "rx_nohandler",
    "tx_aborted_errors", "tx_carrier_errors", "tx_compressed", "tx_fifo_errors", "tx_heartbeat_errors"];

/// What is shown now: (index, name, directory)
static SHOWN: Mutex<Vec<(u32, String, String)>> = Mutex::new(Vec::new());

/// Is there a link the stack can use?
pub fn running(i: &Ifnet) -> bool { super::ioctl::linux_flags(i) & super::iface::IFF_RUNNING != 0 }

/// Make /sys/class/net agree with the interfaces there are. Call it with no
/// lock of the network held.
pub fn sync() {
    let now: Vec<(u32, String, IfKind, bool, String)> = super::with(|n| n.ifs.iter().filter(|i| i.shown()).map(|i| {
        // at the PCI function it is, else among the devices without a bus
        let pci = i.driver.pci();
        let parent = match (pci, i.kind) {
            (Some((b, d, f)), _) => format!("/sys/devices/pci0000:00/0000:{:02x}:{:02x}.{}", b, d, f),
            (None, IfKind::Loopback) => String::from("/sys/devices/virtual"),
            _ if i.driver.virt().is_some() => String::from("/sys/devices/virtual"),
            _ => String::from("/sys/devices/platform"),
        };
        (i.index, i.name.clone(), i.kind, pci.is_some(), parent)
    }).collect());
    let mut shown = SHOWN.lock();
    let _ = vfs::mkdir_p("/sys/class/net", 0o755, 0, 0);
    shown.retain(|(idx, name, dir)| {
        if now.iter().any(|x| x.0 == *idx && *dir == format!("{}/net/{}", x.4, name) && x.1 == *name) { return true; }
        let _ = vfs::unlink(&format!("/sys/class/net/{}", name), false);
        super::uevent("remove", dir, "net", &format!("INTERFACE={}\nIFINDEX={}", name, idx));
        for a in ATTRS { let _ = vfs::unlink(&format!("{}/{}", dir, a), false); }
        for c in COUNTERS { let _ = vfs::unlink(&format!("{}/statistics/{}", dir, c), false); }
        for l in ["subsystem", "device", "phy80211"] { let _ = vfs::unlink(&format!("{}/{}", dir, l), false); }
        let _ = vfs::unlink(&format!("/sys/class/ieee80211/phy{}", idx), false);
        for d in ["/statistics", "/wireless", ""] { let _ = vfs::unlink(&format!("{}{}", dir, d), true); }
        false
    });
    for (idx, name, kind, pci, parent) in now {
        if shown.iter().any(|x| x.0 == idx) { continue; }
        let dir = format!("{}/net/{}", parent, name);
        let _ = vfs::mkdir_p(&format!("{}/statistics", dir), 0o755, 0, 0);
        let link = |p: String, to: String| { let _ = vfs::create(&p, Kind::Symlink(to), 0o777, 0, 0); };
        for (k, a) in ATTRS.iter().enumerate() { let _ = vfs::create(&format!("{}/{}", dir, a), Kind::Proc(ProcFile::NetAttr(idx, k as u8)), if *a == "uevent" { 0o644 } else { 0o444 }, 0, 0); }
        for (k, c) in COUNTERS.iter().enumerate() { let _ = vfs::create(&format!("{}/statistics/{}", dir, c), Kind::Proc(ProcFile::NetAttr(idx, 100 + k as u8)), 0o444, 0, 0); }
        let up = "../".repeat(dir.matches('/').count() - 1);
        link(format!("{}/subsystem", dir), format!("{}class/net", up));
        if pci { link(format!("{}/device", dir), String::from("../..")); }
        if kind == IfKind::Wlan {
            let _ = vfs::mkdir_p(&format!("{}/wireless", dir), 0o755, 0, 0);
            let phy = format!("phy{}", idx);
            let _ = vfs::mkdir_p(&format!("{}/ieee80211/{}", parent, phy), 0o755, 0, 0);
            for (name, text) in [("index", format!("{}\n", idx)), ("name", format!("{}\n", phy))] { let _ = vfs::create(&format!("{}/ieee80211/{}/{}", parent, phy, name), Kind::File(text.into_bytes()), 0o444, 0, 0); }
            link(format!("{}/phy80211", dir), format!("../../ieee80211/{}", phy));
            let _ = vfs::mkdir_p("/sys/class/ieee80211", 0o755, 0, 0);
            link(format!("/sys/class/ieee80211/{}", phy), format!("../..{}/ieee80211/{}", &parent["/sys".len()..], phy));
        }
        link(format!("/sys/class/net/{}", name), format!("../..{}", &dir["/sys".len()..]));
        // (udev names a card by this: wl..., and not en...)
        super::uevent("add", &dir, "net", &format!("{}INTERFACE={}\nIFINDEX={}", if kind == IfKind::Wlan { "DEVTYPE=wlan\n" } else { "" }, name, idx));
        shown.push((idx, name, dir));
    }
}

/// ... if interfaces came or went since.
pub fn sync_if_changed() {
    let now: Vec<(u32, String)> = super::with(|n| n.ifs.iter().filter(|i| i.shown()).map(|i| (i.index, i.name.clone())).collect());
    let same = { let s = SHOWN.lock(); s.len() == now.len() && now.iter().all(|x| s.iter().any(|y| y.0 == x.0 && y.1 == x.1)) };
    if !same { sync(); }
}

/// Contents of one attribute; None when the interface is gone.
pub fn read(idx: u32, attr: u8) -> Option<String> {
    super::with(|n| {
        let i = n.ifp(idx)?;
        if attr >= 100 {
            let s = &i.stats;
            let v = [s.ibytes, s.ipackets, s.ierrors, s.idrops, s.obytes, s.opackets, s.oerrors, s.odrops];
            return Some(format!("{}\n", v.get(attr as usize - 100).copied().unwrap_or(0)));
        }
        let lo = i.flags & IFF_LOOPBACK != 0;
        let up = i.flags & IFF_UP != 0;
        Some(match *ATTRS.get(attr as usize)? {
            "address" => format!("{}\n", super::addr::fmt_mac(&i.mac)),
            "broadcast" => String::from(if lo { "00:00:00:00:00:00\n" } else { "ff:ff:ff:ff:ff:ff\n" }),
            "addr_len" => String::from("6\n"),
            "carrier" => format!("{}\n", running(i) as u8),
            "dev_id" => String::from("0x0\n"),
            "duplex" => String::from(if lo || !running(i) { "unknown\n" } else { "full\n" }),
            "flags" => format!("{:#x}\n", super::ioctl::linux_flags(i)),
            "ifalias" => String::new(),
            "ifindex" => format!("{}\n", i.index),
            "iflink" => format!("{}\n", if i.driver.peer() != 0 { i.driver.peer() } else { i.index }),
            "mtu" => format!("{}\n", i.mtu),
            // (udev gives cards other names, unless somebody has done so already: 4)
            "name_assign_type" => String::from(if super::up_at_once() { "4\n" } else { "1\n" }),
            "operstate" => String::from(if lo { "unknown\n" } else if !up || !running(i) { "down\n" } else { "up\n" }),
            "speed" => if lo || !running(i) { String::from("-1\n") } else { format!("{}\n", i.driver.speed_mbps()) },
            "tx_queue_len" => String::from("1000\n"),
            "type" => String::from(if lo { "772\n" } else if i.kind == IfKind::Tun { "65534\n" } else { "1\n" }),
            "uevent" => format!("{}INTERFACE={}\nIFINDEX={}\n", if i.kind == IfKind::Wlan { "DEVTYPE=wlan\n" } else { "" }, i.name, i.index),
            _ => String::from("0\n"),
        })
    })
}

/// SIOCETHTOOL: `b` is the caller's structure (at least its command); the
/// answer replaces it.
pub fn ethtool(name: &str, cmd: u32, b: &[u8]) -> Result<Vec<u8>, i64> {
    super::with(|n| {
        let idx = n.ifindex(name).ok_or(-19i64)?;
        let i = n.ifp(idx).ok_or(-19i64)?;
        let lo = i.flags & IFF_LOOPBACK != 0;
        let speed = if running(i) { i.driver.speed_mbps() } else { u32::MAX };
        let duplex = if running(i) { 1u8 } else { 0xff };
        let start = |len: usize| { let mut v = alloc::vec![0u8; len]; v[..4].copy_from_slice(&cmd.to_le_bytes()); v };
        let put = |v: &mut [u8], at: usize, s: &str| { let k = s.len().min(31); v[at..at + k].copy_from_slice(&s.as_bytes()[..k]); };
        Ok(match cmd {
            // ETHTOOL_GSET, GDRVINFO, GLINK, GPERMADDR, GLINKSETTINGS
            0x01 if !lo => {
                let mut v = start(44);
                v[12..14].copy_from_slice(&(speed as u16).to_le_bytes()); v[28..30].copy_from_slice(&((speed >> 16) as u16).to_le_bytes());
                v[14] = duplex; v[18] = 1; v
            }
            0x03 => {
                let mut v = start(196);
                put(&mut v, 4, i.driver.driver().as_deref().unwrap_or(i.name.trim_end_matches(|c: char| c.is_ascii_digit()))); put(&mut v, 36, env!("CARGO_PKG_VERSION"));
                if let Some((b, d, f)) = i.driver.pci() { put(&mut v, 100, &format!("0000:{:02x}:{:02x}.{}", b, d, f)); }
                v
            }
            0x0a => { let mut v = start(8); v[4] = running(i) as u8; v }
            0x20 => { let mut v = start(14); v[4] = 6; v[8..14].copy_from_slice(&i.own); v }
            0x4c if !lo => {
                // first the caller learns how long the mode masks are
                const WORDS: i8 = 4;
                let asked = b.get(15).map_or(0, |x| *x as i8);
                let mut v = start(if asked == WORDS { 48 + 3 * 4 * WORDS as usize } else { 48 });
                if asked == WORDS { v[4..8].copy_from_slice(&speed.to_le_bytes()); v[8] = duplex; v[11] = 1; v[15] = WORDS as u8; } else { v[15] = -WORDS as u8; }
                v
            }
            _ => return Err(-95),
        })
    })
}
