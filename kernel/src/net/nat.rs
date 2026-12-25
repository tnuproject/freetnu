//! IPv4 forwarding and address translation (/proc/net/nat): this host as the
//! router of its containers and virtual machines.
//!
//!     default forward accept|drop
//!     masquerade from CIDR [on IFACE]
//!     forward tcp|udp PORT[-PORT] to ADDRESS[:PORT] [on IFACE]
//!
//! `masquerade`: what comes from CIDR and goes elsewhere gets this host's
//! address. `forward`: what arrives for a port of this host goes to another.
//! Nothing is forwarded while net.ipv4.ip_forward is 0. With `default forward
//! drop` only what these lines are about passes, and the answers to it.
//!
//! Every flow has two entries, one for each direction, each with what its
//! packets turn into. The reverse of what a packet turned into is the key of
//! the other entry.
use super::addr::{self, IpAddr};
use super::iface::IfKind;
use super::ip::{self, OutOpts, PROTO_ICMP, PROTO_TCP, PROTO_UDP};
use super::{checksum, NetState};
use super::fwrule::{parse_ports, Cidr};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

const FLOWS_MAX: usize = 32768;
/// Ports for masqueraded flows: above those the programs here get.
const PORTS: core::ops::RangeInclusive<u16> = 61000..=65535;

/// protocol, source and its port, destination and its port. An echo has its
/// identifier on the side of who asked.
type Tuple = (u8, [u8; 4], u16, [u8; 4], u16);
fn back(t: &Tuple) -> Tuple { (t.0, t.3, t.4, t.1, t.2) }

struct Entry { to: Tuple, until: u64, heard: bool }

#[derive(Clone, PartialEq)]
struct Masq { from: Cidr, on: Option<String> }
#[derive(Clone, PartialEq)]
struct Port { proto: u8, ports: (u16, u16), to: [u8; 4], port: u16, on: Option<String> }

#[derive(Default)]
pub struct Nat { pub forward: bool, drop: bool, masq: Vec<Masq>, ports: Vec<Port>, flows: BTreeMap<Tuple, Entry> }

/// What becomes of a packet.
pub enum Verdict { Local, Here(Vec<u8>), Done }

fn is4(c: &Cidr, a: &[u8; 4]) -> bool { c.contains(core::net::IpAddr::V4((*a).into())) }

impl Nat {
    pub fn idle(&self) -> bool { !self.forward && self.ports.is_empty() && self.flows.is_empty() }
    pub fn expire(&mut self) { let now = super::now_ms(); self.flows.retain(|_, e| e.until > now); }

    fn time(p: u8, open: bool) -> u64 { match p { PROTO_TCP => if open { 7_200_000 } else { 120_000 }, PROTO_UDP => 180_000, _ => 30_000 } }

    /// What this packet turns into, if its flow is known.
    fn known(&mut self, t: &Tuple, ends: bool) -> Option<Tuple> {
        let now = super::now_ms();
        let e = self.flows.get(t).filter(|e| e.until > now)?;
        let (to, mate) = (e.to, back(&e.to));
        // both sides were heard: a connection. One of them ends it: not for long.
        let both = !ends && self.flows.get(&mate).is_some_and(|m| m.heard);
        let until = now + Self::time(t.0, both);
        if let Some(e) = self.flows.get_mut(t) { e.until = until; e.heard = !ends; }
        if let Some(m) = self.flows.get_mut(&mate) { m.until = until; if ends { m.heard = false; } }
        Some(to)
    }

    fn add(&mut self, t: Tuple, to: Tuple) {
        if self.flows.len() >= FLOWS_MAX {
            self.expire();
            if self.flows.len() >= FLOWS_MAX {
                let Some((k, m)) = self.flows.iter().min_by_key(|(_, e)| e.until).map(|(k, e)| (*k, back(&e.to))) else { return };
                self.flows.remove(&k); self.flows.remove(&m);
            }
        }
        let until = super::now_ms() + Self::time(t.0, false);
        self.flows.insert(t, Entry { to, until, heard: true });
        self.flows.insert(back(&to), Entry { to: back(&t), until, heard: false });
    }

    /// A free port of ours for a flow to `dst`.
    fn port(&self, p: u8, own: [u8; 4], dst: ([u8; 4], u16)) -> Option<u16> {
        let count = PORTS.len();
        let mut r = [0u8; 4];
        crate::fs::file::random_bytes(&mut r);
        let start = u32::from_le_bytes(r) as usize % count;
        (0..count).map(|i| *PORTS.start() + ((start + i) % count) as u16).find(|q| !self.flows.contains_key(&(p, dst.0, dst.1, own, *q)))
    }
}

fn tuple(p: &[u8], hl: usize) -> Option<Tuple> {
    let (s, d): ([u8; 4], [u8; 4]) = (p[12..16].try_into().unwrap(), p[16..20].try_into().unwrap());
    let x = &p[hl..];
    let w = |o: usize| u16::from_be_bytes([x[o], x[o + 1]]);
    if x.len() < 8 { return None; }
    match p[9] {
        PROTO_TCP if x.len() >= 20 => Some((PROTO_TCP, s, w(0), d, w(2))),
        PROTO_UDP => Some((PROTO_UDP, s, w(0), d, w(2))),
        PROTO_ICMP if x[0] == 8 => Some((PROTO_ICMP, s, w(4), d, 0)),
        PROTO_ICMP if x[0] == 0 => Some((PROTO_ICMP, s, 0, d, w(4))),
        _ => None,
    }
}

/// The checksum at `at` after `old` became `new` (RFC 1624).
fn fix(x: &mut [u8], at: usize, old: &[u8], new: &[u8]) {
    let mut sum = !u16::from_be_bytes([x[at], x[at + 1]]) as u32;
    for c in old.chunks(2) { sum += !u16::from_be_bytes([c[0], c[1]]) as u32; }
    for c in new.chunks(2) { sum += u16::from_be_bytes([c[0], c[1]]) as u32; }
    let c = super::csum_fold(sum);
    x[at..at + 2].copy_from_slice(&c.to_be_bytes());
}

fn header_sum(p: &mut [u8], hl: usize) { p[10..12].fill(0); let c = checksum(&p[..hl]); p[10..12].copy_from_slice(&c.to_be_bytes()); }

fn rewrite(p: &mut [u8], hl: usize, t: &Tuple) {
    let mut old = [0u8; 12];
    old[..8].copy_from_slice(&p[12..20]);
    let mut new = [0u8; 12];
    new[..4].copy_from_slice(&t.1); new[4..8].copy_from_slice(&t.3);
    p[12..20].copy_from_slice(&new[..8]);
    let x = &mut p[hl..];
    if t.0 == PROTO_ICMP {
        let id = if x[0] == 8 { t.2 } else { t.4 }.to_be_bytes();
        let was = [x[4], x[5]];
        x[4..6].copy_from_slice(&id);
        fix(x, 2, &was, &id);
    } else {
        old[8..12].copy_from_slice(&x[..4]);
        new[8..10].copy_from_slice(&t.2.to_be_bytes()); new[10..12].copy_from_slice(&t.4.to_be_bytes());
        x[..4].copy_from_slice(&new[8..12]);
        let at = if t.0 == PROTO_TCP { 16 } else { 6 };
        // (UDP: 0 means there is none)
        if t.0 == PROTO_TCP || x[6..8] != [0, 0] { fix(x, at, &old, &new); if t.0 == PROTO_UDP && x[6..8] == [0, 0] { x[6..8].fill(0xff); } }
    }
    header_sum(p, hl);
}

/// An error about a packet of a translated flow: for the one who sent it.
fn error(n: &mut NetState, p: &[u8], hl: usize) -> Option<Vec<u8>> {
    let x = &p[hl..];
    if p[9] != PROTO_ICMP || x.len() < 8 + 28 || !matches!(x[0], 3 | 11 | 12) { return None; }
    let inner = &x[8..];
    let ihl = (inner[0] & 15) as usize * 4;
    if ihl < 20 || inner.len() < ihl + 8 { return None; }
    let (s, d): ([u8; 4], [u8; 4]) = (inner[12..16].try_into().unwrap(), inner[16..20].try_into().unwrap());
    let w = |o: usize| u16::from_be_bytes([inner[ihl + o], inner[ihl + o + 1]]);
    let t: Tuple = match inner[9] { PROTO_TCP | PROTO_UDP => (inner[9], s, w(0), d, w(2)), PROTO_ICMP if inner[ihl] == 8 => (PROTO_ICMP, s, w(4), d, 0), PROTO_ICMP if inner[ihl] == 0 => (PROTO_ICMP, s, 0, d, w(4)), _ => return None };
    let was = back(&n.nat.flows.get(&back(&t))?.to);
    let mut out = p.to_vec();
    {
        let i = &mut out[hl + 8..];
        i[12..16].copy_from_slice(&was.1); i[16..20].copy_from_slice(&was.3);
        if was.0 == PROTO_ICMP { let id = if i[ihl] == 8 { was.2 } else { was.4 }; i[ihl + 4..ihl + 6].copy_from_slice(&id.to_be_bytes()); }
        else { i[ihl..ihl + 2].copy_from_slice(&was.2.to_be_bytes()); i[ihl + 2..ihl + 4].copy_from_slice(&was.4.to_be_bytes()); }
        header_sum(i, ihl);
    }
    // the router that says it stays; if it was the other end, its name changes too
    if out[12..16] == t.3 { out[12..16].copy_from_slice(&was.3); }
    out[16..20].copy_from_slice(&was.1);
    out[hl + 2..hl + 4].fill(0);
    let c = checksum(&out[hl..]);
    out[hl + 2..hl + 4].copy_from_slice(&c.to_be_bytes());
    header_sum(&mut out, hl);
    Some(out)
}

/// A whole packet that came in by `idx`; `ours`: it is for an address here.
pub fn input(n: &mut NetState, idx: u32, p: &[u8], hl: usize, ours: bool) -> Verdict {
    let dst: [u8; 4] = p[16..20].try_into().unwrap();
    let src: [u8; 4] = p[12..16].try_into().unwrap();
    let Some(t) = tuple(p, hl) else {
        if let Some(e) = error(n, p, hl) { return carry(n, idx, e); }
        if ours { return Verdict::Local; }
        if n.nat.forward && !n.nat.drop { return carry(n, idx, p.to_vec()); }
        return Verdict::Done;
    };
    let ends = t.0 == PROTO_TCP && p[hl + 13] & 5 != 0;
    if let Some(to) = n.nat.known(&t, ends) {
        let mut q = p.to_vec();
        if to != t { rewrite(&mut q, hl, &to); }
        return carry(n, idx, q);
    }
    let name = n.ifp(idx).map(|i| i.name.clone()).unwrap_or_default();
    let on = |r: &Option<String>, name: &str| r.as_ref().is_none_or(|r| r == name);
    let mut to = t;
    let mut wanted = false;
    if ours {
        // a published port (`on`: only from that side)
        let Some(r) = n.nat.ports.iter().find(|r| r.proto == t.0 && r.ports.0 <= t.4 && t.4 <= r.ports.1 && on(&r.on, &name)).cloned() else { return Verdict::Local };
        if !n.nat.forward || n.is_local(&IpAddr::V4(r.to)) { return Verdict::Local; }
        to.3 = r.to; to.4 = r.port + (t.4 - r.ports.0);
        wanted = true;
    } else if !n.nat.forward { return Verdict::Done; }
    let Ok((out, _)) = ip::route(n, &to.3, 0) else { return unreachable(n, idx, p, hl, 0) };
    let Some(o) = n.ifp(out) else { return Verdict::Done };
    let mut hide = false;
    if ours {
        // the answer has to come back here: from this host, or by the same way
        hide = out == idx || n.is_local(&IpAddr::V4(src)) || src[0] == 127;
    } else if let Some(m) = n.nat.masq.iter().find(|m| is4(&m.from, &src)) {
        wanted = true;
        hide = !is4(&m.from, &dst) && on(&m.on, &o.name);
    } else if n.nat.masq.iter().any(|m| is4(&m.from, &dst)) && n.nat.drop { return Verdict::Done; }
    if n.nat.drop && !wanted { return Verdict::Done; }
    if hide {
        let Some(own) = ip::source_for(n, &to.3, 0).filter(|a| *a != [0; 4]) else { return Verdict::Done };
        let far = (to.3, to.4);
        let Some(q) = n.nat.port(t.0, own, far) else { return Verdict::Done };
        to.1 = own; to.2 = q;
    }
    if to != t || n.nat.drop { n.nat.add(t, to); }
    let mut q = p.to_vec();
    if to != t { rewrite(&mut q, hl, &to); }
    carry(n, idx, q)
}

/// On its way: to a program here, or out by another interface.
fn carry(n: &mut NetState, idx: u32, mut p: Vec<u8>) -> Verdict {
    let hl = (p[0] & 15) as usize * 4;
    let (src, dst): ([u8; 4], [u8; 4]) = (p[12..16].try_into().unwrap(), p[16..20].try_into().unwrap());
    if dst[0] == 127 || n.is_local(&IpAddr::V4(dst)) { return Verdict::Here(p); }
    if !n.nat.forward || dst[0] & 0xf0 == 0xe0 || dst[0] == 0 || dst == [255; 4] { return Verdict::Done; }
    // (from here it did not come through a router yet)
    let here = n.ifp(idx).is_some_and(|i| i.kind == IfKind::Loopback);
    if !here { if p[8] <= 1 { return tell(n, idx, &p, hl, 11, 0, 0); } p[8] -= 1; }
    let o = OutOpts { ttl: p[8], tos: p[1], df: p[6] & 0x40 != 0, ..OutOpts::default() };
    match ip::output(n, Some(src), dst, p[9], &p[hl..], o) {
        Err(ip::EMSGSIZE) => { let mtu = ip::route(n, &dst, 0).ok().and_then(|r| n.ifp(r.0)).map_or(1500, |i| i.mtu); tell(n, idx, &p, hl, 3, 4, mtu as u16) }
        Err(_) => unreachable(n, idx, &p, hl, 0),
        Ok(()) => Verdict::Done,
    }
}

fn unreachable(n: &mut NetState, idx: u32, p: &[u8], hl: usize, code: u8) -> Verdict { tell(n, idx, p, hl, 3, code, 0) }

/// An ICMP error to the sender of `p`.
fn tell(n: &mut NetState, idx: u32, p: &[u8], hl: usize, ty: u8, code: u8, mtu: u16) -> Verdict {
    let to: [u8; 4] = p[12..16].try_into().unwrap();
    if p[9] == PROTO_ICMP && !matches!(p[hl], 0 | 8) || !n.icmp_allowed() { return Verdict::Done; }
    let Some(own) = n.ifp(idx).and_then(|i| i.primary4()) else { return Verdict::Done };
    let mut m = alloc::vec![ty, code, 0, 0, 0, 0];
    m.extend_from_slice(&mtu.to_be_bytes());
    m.extend_from_slice(&p[..(hl + 8).min(p.len())]);
    let c = checksum(&m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    let _ = ip::output(n, Some(own), to, PROTO_ICMP, &m, OutOpts::default());
    Verdict::Done
}

// -------------------------------------------------------- /proc/net/nat

pub fn text() -> String {
    super::with_mine(|n| {
        let f = &n.nat;
        let mut s = String::new();
        let on = |o: &Option<String>| o.as_ref().map_or(String::new(), |o| alloc::format!(" on {}", o));
        let _ = writeln!(s, "default forward {}", if f.drop { "drop" } else { "accept" });
        for m in &f.masq { let _ = writeln!(s, "masquerade from {}{}", m.from, on(&m.on)); }
        for r in &f.ports {
            let ports = if r.ports.0 == r.ports.1 { alloc::format!("{}", r.ports.0) } else { alloc::format!("{}-{}", r.ports.0, r.ports.1) };
            let _ = writeln!(s, "forward {} {} to {}:{}{}", if r.proto == PROTO_TCP { "tcp" } else { "udp" }, ports, addr::fmt4(&r.to), r.port, on(&r.on));
        }
        let _ = writeln!(s, "# flows: {}{}", f.flows.len() / 2, if f.forward { "" } else { "; net.ipv4.ip_forward is 0: nothing is forwarded" });
        s
    })
}

fn line(l: &str, new: &mut Nat) -> Result<(), &'static str> {
    let w: Vec<&str> = l.split('#').next().unwrap_or("").split_whitespace().collect();
    let on = |r: &[&str]| match r { [] => Ok(None), ["on", i] if i.len() < 16 => Ok(Some(String::from(*i))), _ => Err("expected 'on INTERFACE'") };
    match w[..] {
        [] => {}
        ["default", "forward", "accept"] => new.drop = false,
        ["default", "forward", "drop"] => new.drop = true,
        ["masquerade", "from", c, ref r @ ..] => {
            let from = Cidr::parse(c)?;
            if !from.net.is_ipv4() { return Err("IPv4 only"); }
            new.masq.push(Masq { from, on: on(r)? });
        }
        ["forward", p @ ("tcp" | "udp"), ports, "to", to, ref r @ ..] => {
            let ports = parse_ports(ports)?;
            let (a, port) = match to.split_once(':') { Some((a, q)) => (a, parse_ports(q)?.0), None => (to, ports.0) };
            let a: core::net::Ipv4Addr = a.parse().map_err(|_| "invalid address")?;
            if port as u32 + (ports.1 - ports.0) as u32 > 65535 { return Err("invalid port"); }
            new.ports.push(Port { proto: if p == "tcp" { PROTO_TCP } else { PROTO_UDP }, ports, to: a.octets(), port, on: on(r)? });
        }
        _ => return Err("expected 'default forward', 'masquerade from' or 'forward tcp|udp'"),
    }
    if new.masq.len() + new.ports.len() > super::fwrule::MAX_RULES { return Err("too many rules"); }
    Ok(())
}

/// One write is the whole set; a bad one changes nothing. Flows go on.
pub fn replace(data: &[u8]) -> i64 {
    let Ok(text) = core::str::from_utf8(data) else { return -22 };
    let mut new = Nat::default();
    for (i, l) in text.lines().enumerate() { if let Err(e) = line(l, &mut new) { crate::klog!("nat: rules not changed: line {}: {}", i + 1, e); return -22; } }
    super::with_mine(|n| { n.nat.drop = new.drop; n.nat.masq = new.masq; n.nat.ports = new.ports; });
    data.len() as i64
}
