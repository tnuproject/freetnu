//! Sockets, interface ioctls and a DNS stub resolver (Linux ABI).
use crate::sys::{self, syscall6};
use alloc::string::String;
use alloc::vec::Vec;
use alloc::format;

pub const AF_UNIX: u32 = 1; pub const AF_INET: u32 = 2; pub const AF_INET6: u32 = 10; pub const AF_PACKET: u32 = 17;
pub const SOCK_STREAM: u32 = 1; pub const SOCK_DGRAM: u32 = 2; pub const SOCK_RAW: u32 = 3;
pub const SOCK_NONBLOCK: u32 = 0o4000; pub const SOCK_CLOEXEC: u32 = 0o2000000;
pub const SOL_SOCKET: u32 = 1; pub const SO_REUSEADDR: u32 = 2; pub const SO_BROADCAST: u32 = 6; pub const SO_RCVTIMEO: u32 = 20; pub const SO_BINDTODEVICE: u32 = 25;
pub const IPPROTO_ICMP: u32 = 1; pub const IPPROTO_ICMPV6: u32 = 58;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ip { V4([u8; 4]), V6([u8; 16]) }

impl Ip {
    pub fn parse(s: &str) -> Option<Ip> {
        if let Some(a) = parse4(s) { return Some(Ip::V4(a)); }
        parse6(s).map(Ip::V6)
    }
    pub fn is_v6(&self) -> bool { matches!(self, Ip::V6(_)) }
}
impl core::fmt::Display for Ip {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self { Ip::V4(a) => write!(f, "{}.{}.{}.{}", a[0], a[1], a[2], a[3]), Ip::V6(a) => f.write_str(&fmt6(a)) }
    }
}

pub fn parse4(s: &str) -> Option<[u8; 4]> {
    let mut o = [0u8; 4]; let mut i = 0;
    for p in s.split('.') { if i == 4 || p.is_empty() || p.len() > 3 { return None; } o[i] = p.parse().ok()?; i += 1; }
    if i == 4 { Some(o) } else { None }
}

pub fn parse6(s: &str) -> Option<[u8; 16]> {
    let s = s.split('%').next()?;
    if !s.contains(':') { return None; }
    let (head, tail) = match s.find("::") { Some(i) => (&s[..i], Some(&s[i + 2..])), None => (s, None) };
    let parse_groups = |t: &str| -> Option<Vec<u16>> {
        if t.is_empty() { return Some(Vec::new()); }
        let mut v = Vec::new();
        for (k, g) in t.split(':').enumerate() {
            if g.contains('.') { let a = parse4(g)?; let _ = k; v.push(u16::from_be_bytes([a[0], a[1]])); v.push(u16::from_be_bytes([a[2], a[3]])); }
            else { v.push(u16::from_str_radix(g, 16).ok()?); }
        }
        Some(v)
    };
    let h = parse_groups(head)?;
    let t = match tail { Some(t) => parse_groups(t)?, None => Vec::new() };
    if tail.is_none() && h.len() != 8 { return None; }
    if h.len() + t.len() > 8 { return None; }
    let mut g = [0u16; 8];
    for (i, x) in h.iter().enumerate() { g[i] = *x; }
    for (i, x) in t.iter().enumerate() { g[8 - t.len() + i] = *x; }
    let mut o = [0u8; 16];
    for i in 0..8 { o[2 * i..2 * i + 2].copy_from_slice(&g[i].to_be_bytes()); }
    Some(o)
}

pub fn fmt6(a: &[u8; 16]) -> String {
    let g: Vec<u16> = (0..8).map(|i| u16::from_be_bytes([a[2 * i], a[2 * i + 1]])).collect();
    let (mut bs, mut bl, mut cs, mut cl) = (8, 0, 0, 0);
    for i in 0..8 { if g[i] == 0 { if cl == 0 { cs = i; } cl += 1; if cl > bl { bl = cl; bs = cs; } } else { cl = 0; } }
    if bl < 2 { bs = 8; bl = 0; }
    let mut s = String::new();
    let mut i = 0;
    while i < 8 {
        if i == bs { s.push_str("::"); i += bl; continue; }
        if !s.is_empty() && !s.ends_with(':') { s.push(':'); }
        s.push_str(&format!("{:x}", g[i]));
        i += 1;
    }
    if s.is_empty() { s.push_str("::"); }
    s
}

/// struct sockaddr_in / sockaddr_in6 encoding.
pub fn sockaddr(ip: Ip, port: u16) -> Vec<u8> {
    match ip {
        Ip::V4(a) => { let mut b = alloc::vec![0u8; 16]; b[0..2].copy_from_slice(&(AF_INET as u16).to_le_bytes()); b[2..4].copy_from_slice(&port.to_be_bytes()); b[4..8].copy_from_slice(&a); b }
        Ip::V6(a) => { let mut b = alloc::vec![0u8; 28]; b[0..2].copy_from_slice(&(AF_INET6 as u16).to_le_bytes()); b[2..4].copy_from_slice(&port.to_be_bytes()); b[8..24].copy_from_slice(&a); b }
    }
}
pub fn parse_sockaddr(b: &[u8]) -> Option<(Ip, u16)> {
    if b.len() < 8 { return None; }
    let fam = u16::from_le_bytes([b[0], b[1]]) as u32;
    let port = u16::from_be_bytes([b[2], b[3]]);
    match fam { AF_INET => Some((Ip::V4(b[4..8].try_into().ok()?), port)), AF_INET6 if b.len() >= 24 => Some((Ip::V6(b[8..24].try_into().ok()?), port)), _ => None }
}

fn sc(n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i64 { unsafe { syscall6(n, a, b, c, d, e, f) } }
pub fn socket(dom: u32, ty: u32, proto: u32) -> i64 { sc(41, dom as u64, ty as u64, proto as u64, 0, 0, 0) }
pub fn connect(fd: i32, sa: &[u8]) -> i64 { sc(42, fd as u64, sa.as_ptr() as u64, sa.len() as u64, 0, 0, 0) }
pub fn bind(fd: i32, sa: &[u8]) -> i64 { sc(49, fd as u64, sa.as_ptr() as u64, sa.len() as u64, 0, 0, 0) }
pub fn listen(fd: i32, backlog: i32) -> i64 { sc(50, fd as u64, backlog as u64, 0, 0, 0, 0) }
pub fn accept(fd: i32) -> i64 { sc(43, fd as u64, 0, 0, 0, 0, 0) }
pub fn sendto(fd: i32, d: &[u8], to: Option<&[u8]>) -> i64 {
    let (p, l) = to.map(|t| (t.as_ptr() as u64, t.len() as u64)).unwrap_or((0, 0));
    sc(44, fd as u64, d.as_ptr() as u64, d.len() as u64, 0, p, l)
}
pub fn recvfrom(fd: i32, buf: &mut [u8]) -> (i64, Option<(Ip, u16)>) {
    let mut sa = [0u8; 128]; let mut sl: u32 = 128;
    let r = sc(45, fd as u64, buf.as_mut_ptr() as u64, buf.len() as u64, 0, sa.as_mut_ptr() as u64, &mut sl as *mut u32 as u64);
    (r, if r >= 0 { parse_sockaddr(&sa[..sl as usize]) } else { None })
}
pub fn setsockopt(fd: i32, level: u32, opt: u32, v: &[u8]) -> i64 { sc(54, fd as u64, level as u64, opt as u64, v.as_ptr() as u64, v.len() as u64, 0) }
pub fn setsockopt_int(fd: i32, level: u32, opt: u32, v: i32) -> i64 { setsockopt(fd, level, opt, &v.to_le_bytes()) }
pub fn set_timeout(fd: i32, ms: u64) -> i64 { let tv = [(ms / 1000) as i64, ((ms % 1000) * 1000) as i64]; let b: [u8; 16] = unsafe { core::mem::transmute(tv) }; setsockopt(fd, SOL_SOCKET, SO_RCVTIMEO, &b) }
pub fn getsockname(fd: i32) -> Option<(Ip, u16)> { let mut sa = [0u8; 128]; let mut sl: u32 = 128; if sc(51, fd as u64, sa.as_mut_ptr() as u64, &mut sl as *mut u32 as u64, 0, 0, 0) < 0 { None } else { parse_sockaddr(&sa[..sl as usize]) } }

// ------------------------------------------------------------ ifreq helpers

pub fn ifreq(name: &str) -> [u8; 40] { let mut b = [0u8; 40]; let n = name.len().min(15); b[..n].copy_from_slice(&name.as_bytes()[..n]); b }
pub fn ifioctl(cmd: u64, r: &mut [u8]) -> i64 {
    let fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if fd < 0 { return fd; }
    let x = sys::ioctl(fd as i32, cmd, r.as_mut_ptr() as u64);
    sys::close(fd as i32);
    x
}
pub fn sin_at(r: &[u8]) -> [u8; 4] { [r[20], r[21], r[22], r[23]] }
pub fn set_sin(r: &mut [u8], a: [u8; 4]) { r[16..18].copy_from_slice(&(AF_INET as u16).to_le_bytes()); r[20..24].copy_from_slice(&a); }

pub struct IfInfo { pub name: String, pub flags: u32, pub mtu: u32, pub mac: [u8; 6], pub addr: Option<[u8; 4]>, pub mask: [u8; 4], pub bcast: [u8; 4], pub rx: (u64, u64), pub tx: (u64, u64), pub errs: (u64, u64) }

pub fn interfaces() -> Vec<String> {
    let dev = crate::fs::read_to_string("/proc/net/dev").unwrap_or_default();
    dev.lines().skip(2).filter_map(|l| l.split(':').next().map(|s| String::from(s.trim()))).filter(|s| !s.is_empty()).collect()
}

pub fn ifinfo(name: &str) -> Option<IfInfo> {
    let mut r = ifreq(name);
    if ifioctl(0x8913, &mut r) < 0 { return None; }
    let flags = u16::from_le_bytes([r[16], r[17]]) as u32;
    let mut r2 = ifreq(name); ifioctl(0x8921, &mut r2);
    let mtu = u32::from_le_bytes(r2[16..20].try_into().unwrap());
    let mut r3 = ifreq(name); ifioctl(0x8927, &mut r3);
    let mac: [u8; 6] = r3[18..24].try_into().unwrap();
    let mut r4 = ifreq(name);
    let addr = if ifioctl(0x8915, &mut r4) >= 0 { Some(sin_at(&r4)) } else { None };
    let mut r5 = ifreq(name); ifioctl(0x891b, &mut r5);
    let mut r6 = ifreq(name); ifioctl(0x8919, &mut r6);
    let mut info = IfInfo { name: String::from(name), flags, mtu, mac, addr, mask: sin_at(&r5), bcast: sin_at(&r6), rx: (0, 0), tx: (0, 0), errs: (0, 0) };
    let dev = crate::fs::read_to_string("/proc/net/dev").unwrap_or_default();
    for l in dev.lines().skip(2) {
        let Some((n, rest)) = l.split_once(':') else { continue };
        if n.trim() != name { continue; }
        let v: Vec<u64> = rest.split_whitespace().map(|x| x.parse().unwrap_or(0)).collect();
        if v.len() >= 16 { info.rx = (v[1], v[0]); info.tx = (v[9], v[8]); info.errs = (v[2], v[10]); }
    }
    Some(info)
}

pub fn set_flags(name: &str, set: u32, clear: u32) -> i64 {
    let mut r = ifreq(name);
    let x = ifioctl(0x8913, &mut r); if x < 0 { return x; }
    let f = (u16::from_le_bytes([r[16], r[17]]) as u32 | set) & !clear;
    r[16..18].copy_from_slice(&(f as u16).to_le_bytes());
    ifioctl(0x8914, &mut r)
}

pub fn set_addr(name: &str, a: [u8; 4], prefix: u8) -> i64 {
    let mut r = ifreq(name); set_sin(&mut r, a);
    let x = ifioctl(0x8916, &mut r); if x < 0 { return x; }
    let m = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix as u32) };
    let mut r = ifreq(name); set_sin(&mut r, m.to_be_bytes());
    ifioctl(0x891c, &mut r)
}

pub fn del_addr(name: &str, a: [u8; 4]) -> i64 { let mut r = ifreq(name); set_sin(&mut r, a); ifioctl(0x8936, &mut r) }

/// struct rtentry for SIOCADDRT / SIOCDELRT.
pub fn route_change(add: bool, dst: [u8; 4], prefix: u8, gw: Option<[u8; 4]>, dev: Option<&str>, metric: i16) -> i64 {
    let mut rt = [0u8; 120];
    let sin = |b: &mut [u8], a: [u8; 4]| { b[0..2].copy_from_slice(&(AF_INET as u16).to_le_bytes()); b[4..8].copy_from_slice(&a); };
    sin(&mut rt[8..24], dst);
    sin(&mut rt[24..40], gw.unwrap_or([0; 4]));
    let m = if prefix == 0 { 0 } else { u32::MAX << (32 - prefix as u32) };
    sin(&mut rt[40..56], m.to_be_bytes());
    let mut flags: u16 = 0x1; // RTF_UP
    if gw.is_some() { flags |= 0x2; }
    if prefix == 32 { flags |= 0x4; }
    rt[56..58].copy_from_slice(&flags.to_le_bytes());
    rt[80..82].copy_from_slice(&metric.to_le_bytes());
    let devc = dev.map(|d| sys::cstr(d));
    if let Some(d) = &devc { rt[88..96].copy_from_slice(&(d.as_ptr() as u64).to_le_bytes()); }
    let fd = socket(AF_INET, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if fd < 0 { return fd; }
    let x = sys::ioctl(fd as i32, if add { 0x890B } else { 0x890C }, rt.as_ptr() as u64);
    sys::close(fd as i32);
    x
}

/// FreeTNU text ioctls (wlan status, IPv6 addresses, RDNSS servers).
pub fn text_ioctl(cmd: u64, ifname: &str, payload: &[u8]) -> Result<String, i64> {
    let mut b = [0u8; 256];
    let n = ifname.len().min(15); b[..n].copy_from_slice(&ifname.as_bytes()[..n]);
    let k = payload.len().min(239); b[16..16 + k].copy_from_slice(&payload[..k]);
    let r = ifioctl(cmd, &mut b);
    if r < 0 { return Err(r); }
    let end = b[16..].iter().position(|&c| c == 0).map(|p| p + 16).unwrap_or(256);
    Ok(String::from_utf8_lossy(&b[16..end]).into_owned())
}

// ------------------------------------------------------------ DNS

pub fn nameservers() -> Vec<Ip> {
    let mut v: Vec<Ip> = crate::fs::read_to_string("/etc/resolv.conf").unwrap_or_default().lines()
        .filter_map(|l| { let mut it = l.split_whitespace(); if it.next() == Some("nameserver") { it.next().and_then(Ip::parse) } else { None } }).collect();
    if v.is_empty() { if let Ok(s) = text_ioctl(0x89F5, "", &[]) { v.extend(s.lines().filter_map(Ip::parse)); } }
    v
}

fn hosts_lookup(name: &str) -> Vec<Ip> {
    crate::fs::read_to_string("/etc/hosts").unwrap_or_default().lines().filter_map(|l| {
        let l = l.split('#').next()?; let mut it = l.split_whitespace();
        let ip = Ip::parse(it.next()?)?;
        if it.any(|h| h.eq_ignore_ascii_case(name)) { Some(ip) } else { None }
    }).collect()
}

fn dns_query(server: Ip, name: &str, qtype: u16, id: u16) -> Result<Vec<u8>, &'static str> {
    let mut q = Vec::new();
    q.extend_from_slice(&id.to_be_bytes()); q.extend_from_slice(&[1, 0, 0, 1, 0, 0, 0, 0, 0, 0]);
    for label in name.trim_end_matches('.').split('.') { if label.is_empty() || label.len() > 63 { return Err("invalid name"); } q.push(label.len() as u8); q.extend_from_slice(label.as_bytes()); }
    q.push(0); q.extend_from_slice(&qtype.to_be_bytes()); q.extend_from_slice(&[0, 1]);
    let fd = socket(if server.is_v6() { AF_INET6 } else { AF_INET }, SOCK_DGRAM | SOCK_CLOEXEC, 0);
    if fd < 0 { return Err("socket failed"); }
    let fd = fd as i32;
    set_timeout(fd, 2000);
    let sa = sockaddr(server, 53);
    let mut buf = alloc::vec![0u8; 1500];
    for _ in 0..2 {
        if sendto(fd, &q, Some(&sa)) < 0 { sys::close(fd); return Err("network unreachable"); }
        loop {
            let (n, _) = recvfrom(fd, &mut buf);
            if n < 0 { break; }
            if n >= 12 && u16::from_be_bytes([buf[0], buf[1]]) == id { buf.truncate(n as usize); sys::close(fd); return Ok(buf); }
        }
    }
    sys::close(fd);
    Err("timed out")
}

fn skip_name(p: &[u8], mut i: usize) -> usize {
    while i < p.len() { let l = p[i]; if l == 0 { return i + 1; } if l & 0xc0 == 0xc0 { return i + 2; } i += 1 + l as usize; }
    i
}

/// Parse the answers of a DNS reply: (A/AAAA addresses, CNAME seen).
fn dns_answers(p: &[u8]) -> Result<Vec<Ip>, &'static str> {
    let rcode = p[3] & 0xf;
    if rcode == 3 { return Err("host not found (NXDOMAIN)"); }
    if rcode != 0 { return Err("server failure"); }
    let qd = u16::from_be_bytes([p[4], p[5]]) as usize;
    let an = u16::from_be_bytes([p[6], p[7]]) as usize;
    let mut i = 12;
    for _ in 0..qd { i = skip_name(p, i) + 4; }
    let mut out = Vec::new();
    for _ in 0..an {
        i = skip_name(p, i);
        if i + 10 > p.len() { break; }
        let ty = u16::from_be_bytes([p[i], p[i + 1]]);
        let rl = u16::from_be_bytes([p[i + 8], p[i + 9]]) as usize;
        let d = &p[i + 10..(i + 10 + rl).min(p.len())];
        if ty == 1 && rl == 4 { out.push(Ip::V4(d.try_into().unwrap())); }
        if ty == 28 && rl == 16 { out.push(Ip::V6(d.try_into().unwrap())); }
        i += 10 + rl;
    }
    Ok(out)
}

/// Resolve a host name (numeric address, /etc/hosts, then DNS A + AAAA).
pub fn resolve(name: &str) -> Result<Vec<Ip>, String> {
    if let Some(ip) = Ip::parse(name.trim_start_matches('[').trim_end_matches(']')) { return Ok(alloc::vec![ip]); }
    let h = hosts_lookup(name);
    if !h.is_empty() { return Ok(h); }
    if name.eq_ignore_ascii_case("localhost") { return Ok(alloc::vec![Ip::V4([127, 0, 0, 1]), Ip::V6([0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1])]); }
    let servers = nameservers();
    if servers.is_empty() { return Err(String::from("no DNS servers configured (/etc/resolv.conf)")); }
    let mut last = "no servers";
    let id = (sys::clock_monotonic_ms() as u16) ^ (sys::getpid() as u16).rotate_left(7);
    for s in servers {
        let mut all = Vec::new();
        let mut ok = false;
        for (k, qt) in [1u16, 28].iter().enumerate() {
            match dns_query(s, name, *qt, id.wrapping_add(k as u16)).and_then(|r| dns_answers(&r)) {
                Ok(v) => { ok = true; all.extend(v); }
                Err(e) => { last = e; if e.starts_with("host not found") { return Err(format!("{}: {}", name, e)); } }
            }
        }
        if ok && !all.is_empty() { return Ok(all); }
        if ok { last = "no address records"; }
    }
    Err(format!("{}: {}", name, last))
}

/// Connect a TCP stream to host:port, trying every resolved address.
pub fn tcp_connect(host: &str, port: u16) -> Result<i32, String> {
    let ips = resolve(host)?;
    let mut err = String::from("no address");
    // IPv4 first: the most common working path behind NAT
    let mut order: Vec<Ip> = ips.iter().copied().filter(|i| !i.is_v6()).collect();
    order.extend(ips.iter().copied().filter(|i| i.is_v6()));
    for ip in order {
        let fd = socket(if ip.is_v6() { AF_INET6 } else { AF_INET }, SOCK_STREAM | SOCK_CLOEXEC, 0);
        if fd < 0 { err = String::from(sys::strerror(fd)); continue; }
        let r = connect(fd as i32, &sockaddr(ip, port));
        if r == 0 { return Ok(fd as i32); }
        err = format!("{}: {}", ip, sys::strerror(r));
        sys::close(fd as i32);
    }
    Err(err)
}

pub fn write_all(fd: i32, mut d: &[u8]) -> bool {
    while !d.is_empty() { let n = sys::write(fd, d); if n <= 0 { return false; } d = &d[n as usize..]; }
    true
}
