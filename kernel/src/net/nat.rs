//! This host as the router of its containers and virtual machines, said in a
//! few lines (/proc/net/nat); nftables (nft) can say more.
//!
//!     default forward accept|drop
//!     masquerade from CIDR [on IFACE]
//!     forward tcp|udp PORT[-PORT] to ADDRESS[:PORT] [on IFACE]
//!
//! `masquerade`: what comes from CIDR and goes elsewhere gets this host's
//! address. `forward`: what arrives for a port of this host goes to another.
//! Nothing is forwarded while net.ipv4.ip_forward is 0. With `default forward
//! drop` only what these lines are about passes, and the answers to it. The
//! connections themselves are those of `ct`.
use super::addr::{self, IpAddr};
use super::ct::{self, Pkt, Range};
use super::fwrule::{parse_ports, Cidr};
use super::ip::{PROTO_TCP, PROTO_UDP};
use super::NetState;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

#[derive(Clone, PartialEq)]
struct Masq { from: Cidr, on: Option<String> }
#[derive(Clone, PartialEq)]
struct Port { proto: u8, ports: (u16, u16), to: [u8; 4], port: u16, on: Option<String> }

#[derive(Default)]
pub struct Nat { pub forward: bool, drop: bool, masq: Vec<Masq>, ports: Vec<Port> }

fn is4(c: &Cidr, a: &IpAddr) -> bool { match a { IpAddr::V4(a) => c.contains(core::net::IpAddr::V4((*a).into())), _ => false } }
fn on(r: &Option<String>, name: &str) -> bool { r.as_ref().is_none_or(|r| r == name) }

impl Nat { pub fn rules(&self) -> bool { self.drop || !self.masq.is_empty() || !self.ports.is_empty() } }

/// A new connection: do these lines say what it turns into?
pub fn choose(n: &mut NetState, hook: usize, p: &Pkt, id: u32) {
    if p.v6 || !n.nat.rules() { return; }
    let name = |n: &NetState, i: u32| n.ifp(i).map(|i| i.name.clone()).unwrap_or_default();
    let (src, dst) = (p.src(), p.dst());
    match hook {
        // a published port (`on`: only from that side)
        ct::PRE | ct::OUT => {
            let Some(q) = p.port(true).filter(|_| n.nat.forward && n.is_local(&dst)) else { return };
            let came = if hook == ct::OUT { p.oif } else { p.iif };
            let name = name(n, came);
            let Some(r) = n.nat.ports.iter().find(|r| r.proto == p.proto && r.ports.0 <= q && q <= r.ports.1 && on(&r.on, &name)).cloned() else { return };
            let to = IpAddr::V4(r.to);
            if n.is_local(&to) { return; }
            // the answer has to come back here: from this host, or by the same way
            let same = super::ip::route(n, &r.to, 0).is_ok_and(|o| o.0 == p.iif);
            let hide = same || src.is_loopback() || n.is_local(&src);
            ct::setup(n, id, false, &Range { ip: Some((to, to)), port: Some((r.port + (q - r.ports.0), r.port + (q - r.ports.0))), ..Default::default() });
            if let Some(c) = n.ct.conns.get_mut(&id) { c.hide = hide; }
        }
        ct::POST => {
            let name = name(n, p.oif);
            if !(n.ct.conns.get(&id).is_some_and(|c| c.hide) || n.nat.masq.iter().any(|m| is4(&m.from, &src) && !is4(&m.from, &dst) && on(&m.on, &name))) || ct::is_lo(n, p.oif) { return; }
            super::nft::masquerade(n, p, None, 0);
        }
        _ => {}
    }
}

/// May this pass? (`default forward drop`)
pub fn passes(n: &NetState, p: &Pkt) -> bool {
    if p.v6 || !n.nat.drop { return true; }
    let known = p.ct.is_some_and(|s| s.state & (ct::ESTABLISHED | ct::RELATED) != 0);
    known || p.ct.and_then(|s| n.ct.conns.get(&s.id)).is_some_and(|c| c.status & ct::DST_NAT != 0) || n.nat.masq.iter().any(|m| is4(&m.from, &p.src()))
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
        let _ = writeln!(s, "# flows: {}{}", n.ct.len(), if f.forward { "" } else { "; net.ipv4.ip_forward is 0: nothing is forwarded" });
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
