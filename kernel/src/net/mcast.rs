//! Multicast: which programs joined which groups, what a socket sends to them,
//! and telling the switches (IGMPv2, RFC 2236; MLDv1, RFC 2710). They give a
//! group only to the ports somebody asked for it at.
use super::addr::IpAddr;
use super::iface::{IfKind, IFF_UP};
use super::socket::EINVAL;
use super::{ip, ip6, NetState};
use alloc::vec::Vec;

/// What a socket does with groups.
pub struct Mcast { pub dev: u32, pub ttl: u8, pub echo: bool, pub groups: Vec<(IpAddr, u32)> }
impl Mcast { pub const fn new() -> Self { Mcast { dev: 0, ttl: 1, echo: true, groups: Vec::new() } } }

const EADDRINUSE: i64 = -98;
const EADDRNOTAVAIL: i64 = -99;
const ENODEV: i64 = -19;
const ENOBUFS: i64 = -105;
/// net.ipv4.igmp_max_memberships
const MOST: usize = 256;

fn word(v: &[u8], at: usize) -> u32 { v.get(at..at + 4).map_or(0, |b| u32::from_le_bytes(b.try_into().unwrap())) }

impl NetState {
    /// The interface a program means: by number, by its address, or the one groups are sent to.
    fn mc_dev(&self, idx: u32, at: [u8; 4]) -> Option<u32> {
        if idx != 0 { return self.ifp(idx).map(|i| i.index); }
        if at != [0; 4] { return self.ifs.iter().find(|i| i.v4.iter().any(|a| a.addr == at)).map(|i| i.index); }
        self.ifs.iter().find(|i| i.kind != IfKind::Loopback && i.flags & IFF_UP != 0).map(|i| i.index)
    }

    /// Somebody here wants what is sent to this group.
    pub fn mc_joined(&self, g: &IpAddr, idx: u32) -> bool {
        self.dgrams.iter().chain(self.raws.iter()).any(|id| self.sockets.get(id).is_some_and(|s| s.mc.groups.iter().any(|m| m == &(*g, idx))))
    }
}

/// The options of groups; None: not one of them.
pub fn set(n: &mut NetState, id: usize, level: i32, opt: i32, v: &[u8], iv: i32) -> Option<i64> {
    let four = |at: usize| -> [u8; 4] { v.get(at..at + 4).map_or([0; 4], |b| b.try_into().unwrap()) };
    let r = match (level, opt) {
        // IP_MULTICAST_IF: in_addr, ip_mreq or ip_mreqn
        (0, 32) => {
            if v.len() < 4 { return Some(EINVAL); }
            let (at, idx) = if v.len() >= 8 { (four(4), word(v, 8)) } else { (four(0), 0) };
            let dev = if idx == 0 && at == [0; 4] { Some(0) } else { n.mc_dev(idx, at) };
            let Some(dev) = dev else { return Some(EADDRNOTAVAIL) };
            n.sockets.get_mut(&id)?.mc.dev = dev; 0
        }
        // IPV6_MULTICAST_IF
        (41, 17) => { if iv != 0 && n.ifp(iv as u32).is_none() { return Some(ENODEV); } n.sockets.get_mut(&id)?.mc.dev = iv as u32; 0 }
        // IP_MULTICAST_TTL, IPV6_MULTICAST_HOPS (-1: the usual)
        (0, 33) | (41, 18) => { if !(-1..=255).contains(&iv) { return Some(EINVAL); } n.sockets.get_mut(&id)?.mc.ttl = if iv < 0 { 1 } else { iv as u8 }; 0 }
        (0, 34) | (41, 19) => { n.sockets.get_mut(&id)?.mc.echo = iv != 0; 0 }
        // IP_ADD_MEMBERSHIP, IP_DROP_MEMBERSHIP
        (0, 35 | 36) => {
            if v.len() < 8 { return Some(EINVAL); }
            let dev = n.mc_dev(word(v, 8), four(4));
            member(n, id, IpAddr::V4(four(0)), dev, word(v, 8) != 0 || four(4) != [0; 4], opt == 35)
        }
        // IPV6_JOIN_GROUP, IPV6_LEAVE_GROUP
        (41, 20 | 21) => {
            if v.len() < 20 { return Some(EINVAL); }
            let dev = n.mc_dev(word(v, 16), [0; 4]);
            member(n, id, IpAddr::V6(v[..16].try_into().unwrap()), dev, word(v, 16) != 0, opt == 20)
        }
        // MCAST_JOIN_GROUP, MCAST_LEAVE_GROUP: the number, then a socket address
        (0 | 41, 42 | 45) => {
            let a = match v.get(8..).map(super::addr::parse_sockaddr) { Some(Ok(a)) => a.ip, _ => return Some(EINVAL) };
            let dev = n.mc_dev(word(v, 0), [0; 4]);
            member(n, id, a, dev, word(v, 0) != 0, opt == 42)
        }
        _ => return None,
    };
    Some(r)
}

pub fn get(n: &NetState, id: usize, level: i32, opt: i32) -> Option<Vec<u8>> {
    let m = &n.sockets.get(&id)?.mc;
    let v = match (level, opt) {
        (0, 32) => return Some(n.ifp(m.dev).and_then(|i| i.v4.first()).map_or([0; 4], |a| a.addr).to_vec()),
        (41, 17) => m.dev as i32,
        (0, 33) | (41, 18) => m.ttl as i32,
        (0, 34) | (41, 19) => m.echo as i32,
        _ => return None,
    };
    Some(v.to_le_bytes().to_vec())
}

/// `named`: the program said which interface.
fn member(n: &mut NetState, id: usize, g: IpAddr, dev: Option<u32>, named: bool, join: bool) -> i64 {
    if !g.is_multicast() { return EINVAL; }
    let Some(so) = n.sockets.get(&id) else { return -9 };
    if !join {
        let at = so.mc.groups.iter().position(|m| m.0 == g && (!named || Some(m.1) == dev));
        let Some(at) = at else { return EADDRNOTAVAIL };
        if let Some(so) = n.sockets.get_mut(&id) { so.mc.groups.swap_remove(at); }
        return 0;
    }
    let Some(dev) = dev else { return ENODEV };
    if so.mc.groups.contains(&(g, dev)) { return EADDRINUSE; }
    if so.mc.groups.len() >= MOST { return ENOBUFS; }
    let first = !n.mc_joined(&g, dev);
    if let Some(so) = n.sockets.get_mut(&id) { so.mc.groups.push((g, dev)); }
    if first { report(n, &g, dev); }
    0
}

/// "This group is wanted here." Not about those everybody is in.
fn report(n: &mut NetState, g: &IpAddr, idx: u32) {
    if n.ifp(idx).is_none_or(|i| i.kind == IfKind::Loopback || i.flags & IFF_UP == 0) { return; }
    match *g {
        IpAddr::V4(g) if g != [224, 0, 0, 1] => {
            let mut m = [0x16, 0, 0, 0, g[0], g[1], g[2], g[3]];
            let c = super::checksum(&m); m[2..4].copy_from_slice(&c.to_be_bytes());
            let _ = ip::output(n, None, g, 2, &m, ip::OutOpts { ttl: 1, ifindex: idx, ..Default::default() });
        }
        IpAddr::V6(g) if g[1] & 15 > 1 && g[2..] != [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1] => {
            // from the address of this link only, with the option "routers, look"
            let Some(src) = ip6::source_for(n, &g, idx).filter(|a| a[..2] == [0xfe, 0x80]) else { return };
            let mut m = alloc::vec![131u8, 0, 0, 0, 0, 0, 0, 0]; m.extend_from_slice(&g);
            let c = super::pseudo_checksum(&IpAddr::V6(src), &IpAddr::V6(g), 58, &m); m[2..4].copy_from_slice(&c.to_be_bytes());
            let mut p = alloc::vec![58u8, 0, 5, 2, 0, 0, 1, 0]; p.extend_from_slice(&m);
            let _ = ip6::output(n, Some(src), g, 0, &p, ip6::OutOpts6 { hops: 1, ifindex: idx, quiet: true, ..Default::default() });
        }
        _ => {}
    }
}

/// A router asks who wants what (`g`: one group, or None).
fn asked(n: &mut NetState, idx: u32, v6: bool, g: Option<IpAddr>) {
    let mut l: Vec<IpAddr> = n.sockets.values().flat_map(|s| s.mc.groups.iter()).filter(|m| m.1 == idx && m.0.is_v6() == v6 && g.is_none_or(|g| g == m.0)).map(|m| m.0).collect();
    l.sort_unstable_by_key(|a| match a { IpAddr::V4(a) => (0, u128::from(u32::from_be_bytes(*a))), IpAddr::V6(a) => (1, u128::from_be_bytes(*a)) }); l.dedup();
    for g in l { report(n, &g, idx); }
}

pub fn igmp_input(n: &mut NetState, idx: u32, m: &[u8]) {
    if m.len() < 8 || m[0] != 0x11 || super::checksum(m) != 0 { return; }
    let g: [u8; 4] = m[4..8].try_into().unwrap();
    asked(n, idx, false, (g != [0; 4]).then_some(IpAddr::V4(g)));
}
/// (the checksum has been looked at)
pub fn mld_input(n: &mut NetState, idx: u32, src: &[u8; 16], m: &[u8]) {
    if m.len() < 24 || src[..2] != [0xfe, 0x80] { return; }
    let g: [u8; 16] = m[8..24].try_into().unwrap();
    asked(n, idx, true, (g != [0; 16]).then_some(IpAddr::V6(g)));
}
