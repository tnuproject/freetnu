//! Address types and helpers (in_addr, in6_addr, sockaddr conversion).
use alloc::string::String;
use core::fmt::Write;

pub const LOOPBACK6: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
pub const UNSPEC6: [u8; 16] = [0; 16];

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum IpAddr { V4([u8; 4]), V6([u8; 16]) }

impl IpAddr {
    pub fn is_v6(&self) -> bool { matches!(self, IpAddr::V6(_)) }
    pub fn is_unspecified(&self) -> bool {
        match self { IpAddr::V4(a) => *a == [0; 4], IpAddr::V6(a) => *a == UNSPEC6 }
    }
    pub fn unspec_like(&self) -> IpAddr { if self.is_v6() { IpAddr::V6(UNSPEC6) } else { IpAddr::V4([0; 4]) } }
    /// ::ffff:a.b.c.d -> a.b.c.d
    pub fn unmap(&self) -> IpAddr {
        if let IpAddr::V6(a) = self {
            if a[..10] == [0; 10] && a[10] == 0xff && a[11] == 0xff { return IpAddr::V4([a[12], a[13], a[14], a[15]]); }
        }
        *self
    }
    pub fn mapped(&self) -> IpAddr {
        match self {
            IpAddr::V4(a) => { let mut m = [0u8; 16]; m[10] = 0xff; m[11] = 0xff; m[12..].copy_from_slice(a); IpAddr::V6(m) }
            v => *v,
        }
    }
    pub fn is_multicast(&self) -> bool {
        match self { IpAddr::V4(a) => a[0] & 0xf0 == 0xe0, IpAddr::V6(a) => a[0] == 0xff }
    }
    pub fn is_broadcast(&self) -> bool { matches!(self, IpAddr::V4([255, 255, 255, 255])) }
    pub fn is_loopback(&self) -> bool {
        match self { IpAddr::V4(a) => a[0] == 127, IpAddr::V6(a) => *a == LOOPBACK6 }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct SockAddr { pub ip: IpAddr, pub port: u16 }

impl SockAddr {
    pub const fn any4() -> Self { SockAddr { ip: IpAddr::V4([0; 4]), port: 0 } }
    pub const fn any6() -> Self { SockAddr { ip: IpAddr::V6(UNSPEC6), port: 0 } }
}

pub const AF_UNIX: u16 = 1;
pub const AF_INET: u16 = 2;
pub const AF_INET6: u16 = 10;
pub const AF_NETLINK: u16 = 16;
pub const AF_PACKET: u16 = 17;

/// Parse a struct sockaddr_in / sockaddr_in6.
pub fn parse_sockaddr(b: &[u8]) -> Result<SockAddr, i64> {
    if b.len() < 2 { return Err(-22); }
    let fam = u16::from_le_bytes([b[0], b[1]]);
    match fam {
        AF_INET => {
            if b.len() < 16 { return Err(-22); }
            Ok(SockAddr { ip: IpAddr::V4([b[4], b[5], b[6], b[7]]), port: u16::from_be_bytes([b[2], b[3]]) })
        }
        AF_INET6 => {
            if b.len() < 24 { return Err(-22); }
            let mut a = [0u8; 16];
            a.copy_from_slice(&b[8..24]);
            Ok(SockAddr { ip: IpAddr::V6(a), port: u16::from_be_bytes([b[2], b[3]]) })
        }
        0 => Ok(SockAddr::any4()), // AF_UNSPEC (disconnect)
        _ => Err(-97), // EAFNOSUPPORT
    }
}

/// Encode into sockaddr_in (16 bytes) or sockaddr_in6 (28 bytes).
pub fn encode_sockaddr(a: &SockAddr, want_v6: bool) -> alloc::vec::Vec<u8> {
    let ip = if want_v6 { a.ip.mapped() } else { a.ip.unmap() };
    match ip {
        IpAddr::V4(v) => {
            let mut b = alloc::vec![0u8; 16];
            b[0..2].copy_from_slice(&AF_INET.to_le_bytes());
            b[2..4].copy_from_slice(&a.port.to_be_bytes());
            b[4..8].copy_from_slice(&v);
            b
        }
        IpAddr::V6(v) => {
            let mut b = alloc::vec![0u8; 28];
            b[0..2].copy_from_slice(&AF_INET6.to_le_bytes());
            b[2..4].copy_from_slice(&a.port.to_be_bytes());
            b[8..24].copy_from_slice(&v);
            b
        }
    }
}

pub fn mask4(prefix: u8) -> [u8; 4] {
    let m: u32 = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix.min(32)) };
    m.to_be_bytes()
}

pub fn prefix_of_mask4(m: [u8; 4]) -> u8 { u32::from_be_bytes(m).leading_ones() as u8 }

pub fn match4(a: &[u8; 4], b: &[u8; 4], prefix: u8) -> bool {
    let m = u32::from_be_bytes(mask4(prefix));
    u32::from_be_bytes(*a) & m == u32::from_be_bytes(*b) & m
}

pub fn match6(a: &[u8; 16], b: &[u8; 16], prefix: u8) -> bool {
    let full = (prefix / 8) as usize;
    if a[..full] != b[..full] { return false; }
    let rem = prefix % 8;
    if rem == 0 || full >= 16 { return true; }
    let m = 0xffu8 << (8 - rem);
    a[full] & m == b[full] & m
}

pub fn fmt4(a: &[u8; 4]) -> String { alloc::format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]) }

pub fn fmt6(a: &[u8; 16]) -> String {
    let w: [u16; 8] = core::array::from_fn(|i| u16::from_be_bytes([a[2 * i], a[2 * i + 1]]));
    // longest run of zeros
    let (mut best, mut blen, mut cur, mut clen) = (8usize, 0usize, 0usize, 0usize);
    for i in 0..8 {
        if w[i] == 0 { if clen == 0 { cur = i; } clen += 1; if clen > blen { best = cur; blen = clen; } } else { clen = 0; }
    }
    let mut s = String::new();
    let mut i = 0;
    while i < 8 {
        if blen > 1 && i == best { s.push_str("::"); i += blen; continue; }
        if !s.is_empty() && !s.ends_with(':') { s.push(':'); }
        let _ = write!(s, "{:x}", w[i]);
        i += 1;
    }
    if s.is_empty() { s.push_str("::"); }
    s
}

pub fn fmt_ip(a: &IpAddr) -> String { match a { IpAddr::V4(v) => fmt4(v), IpAddr::V6(v) => fmt6(v) } }

pub fn fmt_mac(m: &[u8; 6]) -> String { alloc::format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]) }

/// Linux /proc/net/tcp address encoding.
pub fn proc_hex(a: &IpAddr) -> String {
    let mut s = String::new();
    match a {
        IpAddr::V4(v) => { let _ = write!(s, "{:08X}", u32::from_le_bytes(*v)); }
        IpAddr::V6(v) => { for c in v.chunks(4) { let _ = write!(s, "{:08X}", u32::from_le_bytes([c[0], c[1], c[2], c[3]])); } }
    }
    s
}

/// EUI-64 interface identifier from a MAC.
pub fn link_local(mac: &[u8; 6]) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[0] = 0xfe; a[1] = 0x80;
    eui64(&mut a, mac);
    a
}

pub fn eui64(a: &mut [u8; 16], mac: &[u8; 6]) {
    a[8] = mac[0] ^ 2; a[9] = mac[1]; a[10] = mac[2]; a[11] = 0xff; a[12] = 0xfe; a[13] = mac[3]; a[14] = mac[4]; a[15] = mac[5];
}

pub fn solicited_node(a: &[u8; 16]) -> [u8; 16] {
    let mut m = [0u8; 16];
    m[0] = 0xff; m[1] = 0x02; m[11] = 0x01; m[12] = 0xff; m[13] = a[13]; m[14] = a[14]; m[15] = a[15];
    m
}

pub fn multicast_mac6(a: &[u8; 16]) -> [u8; 6] { [0x33, 0x33, a[12], a[13], a[14], a[15]] }
