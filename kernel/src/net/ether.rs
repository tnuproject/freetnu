//! Ethernet (if_ethersubr) and ARP (if_ether / llinfo).
use super::addr::{self, IpAddr};
use super::NetState;
use alloc::vec::Vec;

pub const ETHERTYPE_IP: u16 = 0x0800;
pub const ETHERTYPE_ARP: u16 = 0x0806;
pub const ETHERTYPE_IPV6: u16 = 0x86dd;
pub const ETHERTYPE_PAE: u16 = 0x888e;
pub const BROADCAST: [u8; 6] = [0xff; 6];

const ARP_MAX_AGE: u64 = 20 * 60 * 1000;
const ARP_RETRY_MS: u64 = 1000;
const ARP_MAX_TRIES: u32 = 5;
const ARP_MAX: usize = 1024;

pub struct ArpEntry {
    pub ip: [u8; 4],
    pub ifindex: u32,
    pub mac: Option<[u8; 6]>,
    pub expires: u64,
    pub asked: u32,
    pub last_ask: u64,
    pub hold: Vec<Vec<u8>>, // IP packets waiting for resolution (la_hold)
    pub permanent: bool,
}

pub struct ArpTable { pub entries: Vec<ArpEntry> }

impl ArpTable {
    pub fn new() -> Self { ArpTable { entries: Vec::new() } }
    fn find(&mut self, ifindex: u32, ip: &[u8; 4]) -> Option<&mut ArpEntry> {
        self.entries.iter_mut().find(|e| e.ifindex == ifindex && e.ip == *ip)
    }
    /// Anybody on the link can make us add entries: keep their number bounded
    /// (the oldest goes, unresolved ones first).
    fn make_room(&mut self) {
        if self.entries.len() < ARP_MAX { return; }
        let i = self.entries.iter().position(|e| e.mac.is_none()).or_else(|| self.entries.iter().position(|e| !e.permanent));
        if let Some(i) = i { self.entries.remove(i); }
    }
    pub fn expire(&mut self) {
        let now = super::now_ms();
        self.entries.retain(|e| e.permanent || (e.mac.is_some() && e.expires > now) || (e.mac.is_none() && e.asked < ARP_MAX_TRIES + 2));
        for e in self.entries.iter_mut() { if e.mac.is_none() && now - e.last_ask > ARP_RETRY_MS { e.asked += 1; } }
    }
}

pub fn input(n: &mut NetState, idx: u32, f: &[u8]) {
    if f.len() < 14 { return; }
    let etype = u16::from_be_bytes([f[12], f[13]]);
    let payload = &f[14..];
    super::socket::packet_input(n, idx, f, etype);
    // for another machine: not to be passed on by the way
    if f[0] & 1 == 0 && n.ifp(idx).is_some_and(|i| f[..6] != i.mac && (n.nat.forward || i.forwards6() || i.driver.virt().is_some())) { return; }
    match etype {
        ETHERTYPE_IP => super::ip::input(n, idx, payload, None),
        ETHERTYPE_IPV6 => super::ip6::input(n, idx, payload, None),
        ETHERTYPE_ARP => arp_input(n, idx, payload),
        _ => {}
    }
}

/// Send an L3 packet to a link-layer destination.
pub fn output_raw(n: &mut NetState, idx: u32, dst: [u8; 6], etype: u16, payload: &[u8]) -> bool {
    let Some(i) = n.ifp(idx) else { return false };
    let mut f = Vec::with_capacity(14 + payload.len().max(46));
    f.extend_from_slice(&dst);
    f.extend_from_slice(&i.mac);
    f.extend_from_slice(&etype.to_be_bytes());
    f.extend_from_slice(payload);
    while f.len() < 60 { f.push(0); }
    n.if_output(idx, &f)
}

/// ether_output for IPv4: resolve `nexthop` with ARP, queue if needed.
pub fn output4(n: &mut NetState, idx: u32, nexthop: [u8; 4], pkt: Vec<u8>) -> bool {
    if n.is_bcast4(idx, &nexthop) { return output_raw(n, idx, BROADCAST, ETHERTYPE_IP, &pkt); }
    if nexthop[0] & 0xf0 == 0xe0 {
        let mac = [0x01, 0x00, 0x5e, nexthop[1] & 0x7f, nexthop[2], nexthop[3]];
        return output_raw(n, idx, mac, ETHERTYPE_IP, &pkt);
    }
    let now = super::now_ms();
    if let Some(e) = n.arp.find(idx, &nexthop) {
        if let Some(mac) = e.mac {
            if e.permanent || e.expires > now { return output_raw(n, idx, mac, ETHERTYPE_IP, &pkt); }
        }
        if e.hold.len() < 16 { e.hold.push(pkt); }
        if now - e.last_ask >= ARP_RETRY_MS {
            e.last_ask = now; e.asked += 1;
            send_arp(n, idx, 1, BROADCAST, [0; 6], nexthop);
        }
        return true;
    }
    n.arp.make_room();
    n.arp.entries.push(ArpEntry { ip: nexthop, ifindex: idx, mac: None, expires: 0, asked: 1, last_ask: now, hold: alloc::vec![pkt], permanent: false });
    send_arp(n, idx, 1, BROADCAST, [0; 6], nexthop);
    true
}

fn send_arp(n: &mut NetState, idx: u32, op: u16, dst_mac: [u8; 6], target_mac: [u8; 6], target_ip: [u8; 4]) {
    let Some(i) = n.ifp(idx) else { return };
    let src_ip = i.v4.iter().find(|a| addr::match4(&a.addr, &target_ip, a.prefix)).or(i.v4.first()).map(|a| a.addr).unwrap_or([0; 4]);
    let mac = i.mac;
    let mut p = Vec::with_capacity(28);
    p.extend_from_slice(&[0, 1, 8, 0, 6, 4]);
    p.extend_from_slice(&op.to_be_bytes());
    p.extend_from_slice(&mac);
    p.extend_from_slice(&src_ip);
    p.extend_from_slice(&target_mac);
    p.extend_from_slice(&target_ip);
    output_raw(n, idx, dst_mac, ETHERTYPE_ARP, &p);
}

/// Gratuitous ARP after configuring an address.
pub fn announce(n: &mut NetState, idx: u32, ip: [u8; 4]) {
    send_arp(n, idx, 1, BROADCAST, [0; 6], ip);
}

fn arp_input(n: &mut NetState, idx: u32, p: &[u8]) {
    if p.len() < 28 || p[0..6] != [0, 1, 8, 0, 6, 4] { return; }
    let op = u16::from_be_bytes([p[6], p[7]]);
    let sha: [u8; 6] = p[8..14].try_into().unwrap();
    let spa: [u8; 4] = p[14..18].try_into().unwrap();
    let tpa: [u8; 4] = p[24..28].try_into().unwrap();
    if spa == [0; 4] && op == 1 && n.ifp(idx).map(|i| i.has_addr(&IpAddr::V4(tpa))).unwrap_or(false) {
        // DAD probe for our address: answer it
        send_arp(n, idx, 2, sha, sha, spa);
        return;
    }
    let for_us = n.ifp(idx).map(|i| i.has_addr(&IpAddr::V4(tpa))).unwrap_or(false);
    // update existing entry (or create one if the request is for us)
    let now = super::now_ms();
    let mut held = Vec::new();
    if let Some(e) = n.arp.find(idx, &spa) {
        if !e.permanent { e.mac = Some(sha); e.expires = now + ARP_MAX_AGE; e.asked = 0; }
        held = core::mem::take(&mut e.hold);
    } else if for_us && spa != [0; 4] {
        n.arp.make_room();
        n.arp.entries.push(ArpEntry { ip: spa, ifindex: idx, mac: Some(sha), expires: now + ARP_MAX_AGE, asked: 0, last_ask: 0, hold: Vec::new(), permanent: false });
    }
    for pkt in held { output_raw(n, idx, sha, ETHERTYPE_IP, &pkt); }
    if op == 1 && for_us { send_arp(n, idx, 2, sha, sha, spa); }
}

/// arp -s / arp -d support (SIOCSARP/SIOCDARP).
pub fn set_static(n: &mut NetState, idx: u32, ip: [u8; 4], mac: Option<[u8; 6]>) {
    n.arp.entries.retain(|e| !(e.ifindex == idx && e.ip == ip));
    if let Some(m) = mac {
        n.arp.entries.push(ArpEntry { ip, ifindex: idx, mac: Some(m), expires: u64::MAX, asked: 0, last_ask: 0, hold: Vec::new(), permanent: true });
    }
}
