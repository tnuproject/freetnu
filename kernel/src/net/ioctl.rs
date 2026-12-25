//! Interface and routing ioctls (SIOC*), Linux numbering so that
//! busybox/net-tools `ifconfig`/`route` and our own tools work, plus the
//! FreeTNU private 802.11 control requests (`wlanctl`).
use super::addr::{self, IpAddr};
use super::iface::{IfKind, IFF_LOOPBACK, IFF_LOWER_UP, IFF_RUNNING, IFF_UP};
use super::NetState;
use alloc::string::String;
use alloc::vec::Vec;

pub const SIOCADDRT: u32 = 0x890B;
pub const SIOCDELRT: u32 = 0x890C;
pub const SIOCGIFNAME: u32 = 0x8910;
pub const SIOCGIFCONF: u32 = 0x8912;
pub const SIOCGIFFLAGS: u32 = 0x8913;
pub const SIOCSIFFLAGS: u32 = 0x8914;
pub const SIOCGIFADDR: u32 = 0x8915;
pub const SIOCSIFADDR: u32 = 0x8916;
pub const SIOCGIFBRDADDR: u32 = 0x8919;
pub const SIOCSIFBRDADDR: u32 = 0x891a;
pub const SIOCGIFNETMASK: u32 = 0x891b;
pub const SIOCSIFNETMASK: u32 = 0x891c;
pub const SIOCGIFMETRIC: u32 = 0x891d;
pub const SIOCGIFMTU: u32 = 0x8921;
pub const SIOCSIFMTU: u32 = 0x8922;
pub const SIOCGIFHWADDR: u32 = 0x8927;
pub const SIOCDIFADDR: u32 = 0x8936;
pub const SIOCGIFINDEX: u32 = 0x8933;
pub const SIOCGIFTXQLEN: u32 = 0x8942;
pub const SIOCETHTOOL: u32 = 0x8946;
pub const SIOCGIWNAME: u32 = 0x8B01;
// FreeTNU private: 802.11 control (struct { char ifname[16]; char data[240]; })
pub const SIOCWLANSCAN: u32 = 0x89F0;
pub const SIOCWLANJOIN: u32 = 0x89F1;
pub const SIOCWLANSTATUS: u32 = 0x89F2;
pub const SIOCWLANLEAVE: u32 = 0x89F3;
// FreeTNU private: IPv6 address / route / DNS info
pub const SIOCTNUADDR6: u32 = 0x89F4;
pub const SIOCTNUDNS6: u32 = 0x89F5;

pub const IFREQ: usize = 40;
pub const WLANREQ: usize = 256;

fn ifname(b: &[u8]) -> String {
    let end = b[..16].iter().position(|&c| c == 0).unwrap_or(16);
    String::from_utf8_lossy(&b[..end]).into_owned()
}

fn put_sin(b: &mut [u8], a: [u8; 4]) {
    for x in &mut b[16..32] { *x = 0; }
    b[16..18].copy_from_slice(&addr::AF_INET.to_le_bytes());
    b[20..24].copy_from_slice(&a);
}

fn get_sin(b: &[u8]) -> [u8; 4] { [b[20], b[21], b[22], b[23]] }

pub fn linux_flags(i: &super::iface::Ifnet) -> u32 {
    let mut f = i.flags & 0xffff;
    if i.flags & IFF_UP != 0 && i.driver.link_up() && (i.kind != IfKind::Wlan || i.flags & IFF_LOWER_UP != 0) { f |= IFF_RUNNING; } else { f &= !IFF_RUNNING; }
    f
}

pub fn is_net_ioctl(cmd: u32) -> bool { (0x8900..0x8A00).contains(&cmd) || cmd == SIOCGIWNAME }

pub fn arg_size(cmd: u32) -> usize {
    match cmd {
        SIOCADDRT | SIOCDELRT => 120,
        SIOCWLANSCAN | SIOCWLANJOIN | SIOCWLANSTATUS | SIOCWLANLEAVE | SIOCTNUADDR6 | SIOCTNUDNS6 => WLANREQ,
        SIOCETHTOOL => IFREQ,
        _ => IFREQ,
    }
}

/// Handle a struct ifreq / rtentry style request. `dev` is the resolved
/// rt_dev string for routing requests. Returns 0 or -errno.
pub fn ioctl(cmd: u32, b: &mut [u8], uid: u32, dev: Option<String>) -> i64 {
    let privileged = matches!(cmd, SIOCADDRT | SIOCDELRT | SIOCSIFFLAGS | SIOCSIFADDR | SIOCSIFNETMASK | SIOCSIFBRDADDR | SIOCSIFMTU | SIOCDIFADDR | SIOCWLANJOIN | SIOCWLANLEAVE | SIOCWLANSCAN);
    if privileged && uid != 0 { return -1; }
    super::with_mine(|n| match cmd {
        SIOCADDRT | SIOCDELRT => route_req(n, cmd, b, dev),
        SIOCGIFNAME => {
            let idx = i32::from_le_bytes([b[16], b[17], b[18], b[19]]) as u32;
            let Some(i) = n.ifp(idx) else { return -19 };
            for x in &mut b[..16] { *x = 0; }
            let nm = i.name.as_bytes();
            b[..nm.len().min(15)].copy_from_slice(&nm[..nm.len().min(15)]);
            0
        }
        SIOCWLANSCAN | SIOCWLANJOIN | SIOCWLANSTATUS | SIOCWLANLEAVE => wlan_req(n, cmd, b),
        SIOCTNUADDR6 => {
            use core::fmt::Write;
            let mut s = String::new();
            for i in &n.ifs { for a in &i.v6 { let _ = writeln!(s, "{} {}/{}{}", i.name, addr::fmt6(&a.addr), a.prefix, if a.flags & super::iface::IN6_IFF_AUTOCONF != 0 { " autoconf" } else { "" }); } }
            fill(b, &s); 0
        }
        SIOCTNUDNS6 => {
            use core::fmt::Write;
            let mut s = String::new();
            for d in &n.dns6 { let _ = writeln!(s, "{}", addr::fmt6(d)); }
            fill(b, &s); 0
        }
        _ => {
            let name = ifname(b);
            let Some(idx) = n.ifindex(&name) else { return -19 };
            match cmd {
                SIOCGIFINDEX => { b[16..20].copy_from_slice(&idx.to_le_bytes()); 0 }
                SIOCGIFFLAGS => { let f = linux_flags(n.ifp(idx).unwrap()); b[16..18].copy_from_slice(&(f as u16).to_le_bytes()); 0 }
                SIOCSIFFLAGS => {
                    let f = u16::from_le_bytes([b[16], b[17]]) as u32;
                    n.set_up(idx, f & IFF_UP != 0);
                    if let Some(i) = n.ifp_mut(idx) { if (i.flags ^ f) & 0x100 != 0 { i.driver.set_promisc(f & 0x100 != 0); } i.flags = (i.flags & !0x100) | (f & 0x100); }
                    0
                }
                SIOCGIFADDR | SIOCGIFNETMASK | SIOCGIFBRDADDR => {
                    let i = n.ifp(idx).unwrap();
                    let Some(a) = i.v4.first() else { return -99 };
                    let v = match cmd { SIOCGIFADDR => a.addr, SIOCGIFNETMASK => addr::mask4(a.prefix), _ => a.broadcast };
                    put_sin(b, v); 0
                }
                SIOCSIFADDR => {
                    let a = get_sin(b);
                    let prefix = n.ifp(idx).and_then(|i| i.v4.first()).map(|x| x.prefix).unwrap_or(match a[0] { 0..=127 => 8, 128..=191 => 16, _ => 24 });
                    n.del_addr4(idx, [0; 4]);
                    if a != [0; 4] { n.add_addr4(idx, a, prefix); super::ether::announce(n, idx, a); }
                    0
                }
                SIOCDIFADDR => { let a = get_sin(b); n.del_addr4(idx, a); 0 }
                SIOCSIFNETMASK => {
                    let m = get_sin(b);
                    let Some(a) = n.ifp(idx).and_then(|i| i.v4.first()).map(|x| x.addr) else { return -99 };
                    n.del_addr4(idx, a);
                    n.add_addr4(idx, a, addr::prefix_of_mask4(m));
                    0
                }
                SIOCSIFBRDADDR => 0,
                SIOCGIFMTU => { let m = n.ifp(idx).unwrap().mtu as i32; b[16..20].copy_from_slice(&m.to_le_bytes()); 0 }
                SIOCSIFMTU => {
                    let m = i32::from_le_bytes([b[16], b[17], b[18], b[19]]);
                    if !(576..=9000).contains(&m) { return -22; }
                    let i = n.ifp_mut(idx).unwrap();
                    if !i.driver.set_mtu(m as usize) { return -22; }
                    i.mtu = m as usize; 0
                }
                SIOCGIFMETRIC => { for x in &mut b[16..20] { *x = 0; } 0 }
                SIOCGIFTXQLEN => { b[16..20].copy_from_slice(&1000i32.to_le_bytes()); 0 }
                SIOCGIFHWADDR => {
                    let i = n.ifp(idx).unwrap();
                    let fam: u16 = if i.flags & IFF_LOOPBACK != 0 { 772 } else if i.kind == IfKind::Tun { 65534 } else { 1 }; // ARPHRD_LOOPBACK / NONE / ETHER
                    b[16..18].copy_from_slice(&fam.to_le_bytes());
                    b[18..24].copy_from_slice(&i.mac);
                    0
                }
                SIOCGIWNAME => {
                    let i = n.ifp(idx).unwrap();
                    if i.kind != IfKind::Wlan { return -95; }
                    for x in &mut b[16..32] { *x = 0; }
                    b[16..27].copy_from_slice(b"IEEE 802.11");
                    0
                }
                _ => -25,
            }
        }
    })
}

fn fill(b: &mut [u8], s: &str) {
    for x in &mut b[16..] { *x = 0; }
    let k = s.len().min(b.len() - 17);
    b[16..16 + k].copy_from_slice(&s.as_bytes()[..k]);
}

fn wlan_req(n: &mut NetState, cmd: u32, b: &mut [u8]) -> i64 {
    let name = ifname(b);
    let idx = if name.is_empty() { n.ifs.iter().find(|i| i.kind == IfKind::Wlan).map(|i| i.index) } else { n.ifindex(&name) };
    let Some(idx) = idx else { return -19 };
    // the Intel adapter starts on first use, not at boot
    crate::drivers::net::iwx::WANTED.store(true, core::sync::atomic::Ordering::Relaxed);
    match cmd {
        SIOCWLANSCAN => super::wlan::scan(n, idx),
        SIOCWLANLEAVE => { super::wlan::disconnect(n, idx); 0 }
        SIOCWLANSTATUS => { let s = super::wlan::status(n, idx); fill(b, &s); 0 }
        SIOCWLANJOIN => {
            // data: "ssid\0passphrase\0"
            let d = &b[16..];
            let mut parts = d.split(|&c| c == 0);
            let ssid = String::from_utf8_lossy(parts.next().unwrap_or(&[])).into_owned();
            let pass = String::from_utf8_lossy(parts.next().unwrap_or(&[])).into_owned();
            if ssid.is_empty() || ssid.len() > 32 { return -22; }
            if !pass.is_empty() && (pass.len() < 8 || pass.len() > 64) { return -22; }
            super::wlan::join(n, idx, &ssid, if pass.is_empty() { None } else { Some(&pass) })
        }
        _ => -25,
    }
}

fn route_req(n: &mut NetState, cmd: u32, b: &mut [u8], dev: Option<String>) -> i64 {
    let fam = u16::from_le_bytes([b[8], b[9]]);
    if fam != addr::AF_INET { return -97; }
    let dst = [b[12], b[13], b[14], b[15]];
    let gw = [b[28], b[29], b[30], b[31]];
    let mask = [b[44], b[45], b[46], b[47]];
    let flags = u16::from_le_bytes([b[56], b[57]]);
    let metric = i16::from_le_bytes([b[80], b[81]]).max(0) as u32;
    let prefix = if flags & 0x4 != 0 { 32 } else { addr::prefix_of_mask4(mask) };
    let gateway = if flags & 0x2 != 0 && gw != [0; 4] { Some(gw) } else { None };
    let mut idx = match dev { Some(d) => match n.ifindex(&d) { Some(i) => i, None => return -19 }, None => 0 };
    if idx == 0 {
        let via = gateway.unwrap_or(dst);
        idx = n.routes.lookup4(&via).filter(|r| gateway.is_some() || r.prefix > 0).map_or(0, |r| r.ifindex);
        if idx == 0 && cmd == SIOCADDRT { return -101; }
    }
    if cmd == SIOCADDRT {
        n.routes.add4(dst, prefix, gateway, idx, metric);
        0
    } else if n.routes.del4(dst, prefix, idx) { 0 } else { -3 }
}

/// SIOCGIFCONF: array of struct ifreq with IPv4 addresses.
pub fn ifconf() -> Vec<u8> {
    super::with_mine(|n| {
        let mut out = Vec::new();
        for i in &n.ifs {
            for a in &i.v4 {
                let mut r = [0u8; IFREQ];
                let nm = i.name.as_bytes();
                r[..nm.len().min(15)].copy_from_slice(&nm[..nm.len().min(15)]);
                put_sin(&mut r, a.addr);
                out.extend_from_slice(&r);
            }
        }
        out
    })
}

pub fn ip_of(a: &IpAddr) -> String { addr::fmt_ip(a) }
