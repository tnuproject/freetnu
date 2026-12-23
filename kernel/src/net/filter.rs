//! Host packet filter (/proc/net/filter): decides which new incoming flows
//! reach the protocols. Stateful without a connection tracker of its own:
//! the TCP control blocks already know every connection, and a small table
//! remembers where this host sent UDP datagrams.
//!
//! `accept` runs once per packet for this host, after reassembly (rules see
//! whole datagrams, so a port cannot hide in a later fragment) and before
//! any socket sees it. AF_PACKET sockets (tcpdump, dhclient) get frames
//! earlier, as on Linux.
//!
//! Dropped packets are not answered: no RST, no ICMP error.
use super::addr::IpAddr;
use super::fwrule::{Packet, RuleSet};
use super::iface::IfKind;
use super::NetState;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

/// A reply is expected for this long after the last datagram either way.
const UDP_FLOW_MS: u64 = 180_000;
const UDP_FLOWS_MAX: usize = 8192;
/// Text of a full rule set with room for comments.
const MAX_TEXT: usize = 256 * 1024;

type FlowKey = (u16, IpAddr, u16); // local port, remote address, remote port

pub struct Filter {
    set: RuleSet,
    /// false: no rules and accept by default, nothing to look at
    on: bool,
    hits: Vec<u64>,
    default_hits: u64,
    known_hits: u64,
    flows: BTreeMap<FlowKey, u64>, // -> expiry
}

impl Filter {
    pub fn new() -> Filter { Filter { set: RuleSet::default(), on: false, hits: Vec::new(), default_hits: 0, known_hits: 0, flows: BTreeMap::new() } }

    pub fn expire(&mut self) { let now = super::now_ms(); self.flows.retain(|_, t| *t > now); }

    /// This host sent a datagram: replies may come in. Recorded even while
    /// the filter is off, so enabling it does not cut running exchanges.
    pub fn udp_sent(&mut self, lport: u16, to: IpAddr, rport: u16) {
        let exp = super::now_ms() + UDP_FLOW_MS;
        let key = (lport, to, rport);
        if let Some(t) = self.flows.get_mut(&key) { *t = exp; return; }
        if self.flows.len() >= UDP_FLOWS_MAX { self.make_room(lport); }
        self.flows.insert(key, exp);
    }

    /// The table is full. A server answering a flood of spoofed requests
    /// fills it from one port: that port replaces its own entries, so the
    /// flows of other programs (the resolver) are not pushed out.
    fn make_room(&mut self, lport: u16) {
        let own = self.flows.range((lport, IpAddr::V4([0; 4]), 0)..).next().map(|(k, _)| *k).filter(|k| k.0 == lport);
        if let Some(k) = own.or_else(|| self.flows.iter().min_by_key(|(_, t)| **t).map(|(k, _)| *k)) { self.flows.remove(&k); }
    }

    fn udp_known(&mut self, lport: u16, from: &IpAddr, rport: u16) -> bool {
        let now = super::now_ms();
        match self.flows.get_mut(&(lport, *from, rport)) { Some(t) if *t > now => { *t = now + UDP_FLOW_MS; true } _ => false }
    }
}

fn std_ip(a: &IpAddr) -> core::net::IpAddr {
    match a { IpAddr::V4(v) => core::net::IpAddr::V4((*v).into()), IpAddr::V6(v) => core::net::IpAddr::V6((*v).into()) }
}

/// May this packet reach the protocols? `d` is the transport payload;
/// `hops` the received hop limit (0 for a reassembled packet).
pub fn accept(n: &mut NetState, idx: u32, src: &IpAddr, dst: &IpAddr, proto: u8, hops: u8, d: &[u8]) -> bool {
    if !n.filter.on || n.ifp(idx).map_or(false, |i| i.kind == IfKind::Loopback) { return true; }
    let mut port = None;
    let known = match proto {
        6 | 17 => {
            if d.len() < 8 { return false; } // not even the ports: nothing would take it
            let (sport, dport) = (u16::from_be_bytes([d[0], d[1]]), u16::from_be_bytes([d[2], d[3]]));
            port = Some(dport);
            if proto == 6 { super::tcp::known(n, dst, dport, src, sport, d) }
            else {
                // DHCP answers go to an address this host does not have yet,
                // from a server it only asked by broadcast
                matches!((src, sport, dport), (IpAddr::V4(_), 67, 68) | (IpAddr::V6([0xfe, 0x80, ..]), 547, 546)) || n.filter.udp_known(dport, src, sport)
            }
        }
        // errors about our own packets (the stack checks what they refer to)
        // and answers to our pings
        1 => matches!(d.first(), Some(0 | 3 | 11 | 12)),
        // the same, multicast listener discovery, and neighbour discovery,
        // which never crosses a router (hop limit 255): IPv6 stops without it
        58 => match d.first() { Some(1..=4 | 129..=132 | 143) => true, Some(133..=137) => hops == 255, _ => false },
        _ => false,
    };
    if known { n.filter.known_hits += 1; return true; }
    let iface = n.ifs.iter().find(|i| i.index == idx).map_or("", |i| i.name.as_str());
    let f = &mut n.filter;
    let (rule, ok) = f.set.judge(&Packet { proto, port, src: std_ip(src), iface });
    match rule { Some(i) => f.hits[i] += 1, None => f.default_hits += 1 }
    ok
}

/// Reading /proc/net/filter: the rules, each with its counter as a comment,
/// so the text can be written back as it is.
pub fn text() -> String {
    super::with_mine(|n| {
        let f = &n.filter;
        let mut s = String::new();
        let _ = writeln!(s, "default in {} # packets={}", if f.set.accept.unwrap_or(true) { "accept" } else { "drop" }, f.default_hits);
        for (r, h) in f.set.rules.iter().zip(&f.hits) { let _ = writeln!(s, "{} # packets={}", r, h); }
        let _ = writeln!(s, "# established and replies: packets={}", f.known_hits);
        s
    })
}

/// Writing it: one write is one complete rule set. It is parsed before the
/// stack is touched and swapped in under the network lock, so no packet ever
/// sees half of it; a bad set changes nothing (the reason goes to dmesg).
pub fn replace(data: &[u8]) -> i64 {
    let bad = |line: usize, why: &str| { crate::klog!("filter: rules not changed: line {}: {}", line, why); super::socket::EINVAL };
    if data.len() > MAX_TEXT { return bad(1, "the text is too long"); }
    let Ok(text) = core::str::from_utf8(data) else { return bad(1, "not text") };
    let set = match RuleSet::parse(text) { Ok(s) => s, Err((l, e)) => return bad(l, e) };
    super::with_mine(|n| {
        let f = &mut n.filter;
        f.on = !set.rules.is_empty() || set.accept == Some(false);
        f.hits = alloc::vec![0; set.rules.len()];
        f.default_hits = 0;
        f.known_hits = 0;
        f.set = set;
    });
    data.len() as i64
}
