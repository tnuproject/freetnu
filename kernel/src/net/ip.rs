//! IPv4 (ip_input / ip_output / fragmentation and reassembly) and ICMP.
use super::addr::IpAddr;
use super::ct::{self, Pkt, Seen};
use super::{checksum, NetState};
use alloc::vec::Vec;

pub const PROTO_ICMP: u8 = 1;
pub const PROTO_TCP: u8 = 6;
pub const PROTO_UDP: u8 = 17;
pub const PROTO_ICMPV6: u8 = 58;

pub const ENETUNREACH: i64 = -101;
pub const EHOSTUNREACH: i64 = -113;
pub const EMSGSIZE: i64 = -90;
const EPERM: i64 = -1;

#[derive(Clone, Copy, Default)]
/// `quiet`: past all rules
pub struct OutOpts { pub ttl: u8, pub tos: u8, pub ifindex: u32, pub df: bool, pub broadcast_ok: bool, pub quiet: bool }

/// Choose the output interface and next hop for `dst`.
pub fn route(n: &NetState, dst: &[u8; 4], ifhint: u32) -> Result<(u32, [u8; 4]), i64> {
    if n.is_local(&IpAddr::V4(*dst)) || dst[0] == 127 {
        let lo = n.ifs.iter().find(|i| i.kind == super::iface::IfKind::Loopback).filter(|i| i.flags & super::iface::IFF_UP != 0).map(|i| i.index).ok_or(ENETUNREACH)?;
        return Ok((lo, *dst));
    }
    if ifhint != 0 && (*dst == [255; 4] || dst[0] & 0xf0 == 0xe0 || n.ifp(ifhint).map(|i| i.v4.is_empty()).unwrap_or(false)) {
        return Ok((ifhint, *dst));
    }
    if *dst == [255; 4] || dst[0] & 0xf0 == 0xe0 {
        // limited broadcast / multicast: first non-loopback interface that is up
        let i = n.ifs.iter().find(|i| i.kind != super::iface::IfKind::Loopback && i.flags & super::iface::IFF_UP != 0).ok_or(ENETUNREACH)?;
        return Ok((i.index, *dst));
    }
    match n.routes.lookup4(dst) {
        Some(r) if ifhint == 0 || r.ifindex == ifhint => Ok((r.ifindex, r.gateway.unwrap_or(*dst))),
        Some(_) | None if ifhint != 0 => Ok((ifhint, *dst)),
        _ => Err(ENETUNREACH),
    }
}

/// Preferred source address for `dst`.
pub fn source_for(n: &NetState, dst: &[u8; 4], ifhint: u32) -> Option<[u8; 4]> {
    let (idx, _) = route(n, dst, ifhint).ok()?;
    let i = n.ifp(idx)?;
    if i.kind == super::iface::IfKind::Loopback && dst[0] != 127 { return Some(*dst); }
    i.v4.iter().find(|a| super::addr::match4(&a.addr, dst, a.prefix)).or(i.v4.first()).map(|a| a.addr).or(Some([0; 4]))
}

pub fn output(n: &mut NetState, src: Option<[u8; 4]>, dst: [u8; 4], proto: u8, payload: &[u8], o: OutOpts) -> Result<(), i64> {
    let (idx, nexthop) = route(n, &dst, o.ifindex)?;
    let src = match src { Some(s) if s != [0; 4] => s, _ => source_for(n, &dst, o.ifindex).unwrap_or([0; 4]) };
    let mtu = n.ifp(idx).map(|i| i.mtu).unwrap_or(1500);
    n.ip_id = n.ip_id.wrapping_add(1);
    let id = n.ip_id;
    let ttl = if o.ttl == 0 { if dst[0] & 0xf0 == 0xe0 { 1 } else { 64 } } else { o.ttl };
    if payload.len() > mtu - 20 && o.df { return Err(EMSGSIZE); }
    let mut h = [0u8; 20];
    h[0] = 0x45; h[1] = o.tos;
    h[2..4].copy_from_slice(&((20 + payload.len()).min(65535) as u16).to_be_bytes());
    h[4..6].copy_from_slice(&id.to_be_bytes());
    h[6..8].copy_from_slice(&(if o.df { 0x4000u16 } else { 0 }).to_be_bytes());
    h[8] = ttl; h[9] = proto;
    h[12..16].copy_from_slice(&src);
    h[16..20].copy_from_slice(&dst);
    let c = checksum(&h);
    h[10..12].copy_from_slice(&c.to_be_bytes());
    let mut pkt = Vec::with_capacity(20 + payload.len());
    pkt.extend_from_slice(&h);
    pkt.extend_from_slice(payload);
    if o.quiet || pkt.len() > 65535 || !ct::active(n) { return send(n, idx, nexthop, pkt, None); }
    let mut k = Pkt::new(pkt, 0, None);
    k.oif = idx;
    if !ct::run(n, ct::OUT, &mut k) { return Err(EPERM); }
    let mut hop = nexthop;
    if k.dst() != IpAddr::V4(dst) { let IpAddr::V4(d) = k.dst() else { return Err(ENETUNREACH) }; (k.oif, hop) = route(n, &d, 0)?; }
    if !ct::run(n, ct::POST, &mut k) { return Err(EPERM); }
    send(n, k.oif, hop, k.d, k.ct)
}

/// A packet whose header a program made (IP_HDRINCL): the length, the sum, and
/// what it left empty of source and number are the kernel's.
pub fn output_whole(n: &mut NetState, dst: [u8; 4], mut pkt: Vec<u8>, hl: usize, ifindex: u32) -> Result<(), i64> {
    if pkt.len() > 65535 { return Err(EMSGSIZE); }
    let (idx, hop) = route(n, &dst, ifindex)?;
    if pkt.len() > n.ifp(idx).map_or(1500, |i| i.mtu) { return Err(EMSGSIZE); }
    let len = pkt.len() as u16;
    pkt[2..4].copy_from_slice(&len.to_be_bytes());
    if pkt[4..6] == [0, 0] { n.ip_id = n.ip_id.wrapping_add(1); pkt[4..6].copy_from_slice(&n.ip_id.to_be_bytes()); }
    if pkt[12..16] == [0; 4] { let s = source_for(n, &dst, ifindex).unwrap_or([0; 4]); pkt[12..16].copy_from_slice(&s); }
    pkt[10..12].copy_from_slice(&[0, 0]);
    let c = checksum(&pkt[..hl]);
    pkt[10..12].copy_from_slice(&c.to_be_bytes());
    if !ct::active(n) { return send(n, idx, hop, pkt, None); }
    let mut k = Pkt::new(pkt, 0, None);
    k.oif = idx;
    if !ct::run(n, ct::OUT, &mut k) || !ct::run(n, ct::POST, &mut k) { return Err(EPERM); }
    send(n, k.oif, hop, k.d, k.ct)
}

/// A whole packet on its way out, in pieces if it has to be.
fn send(n: &mut NetState, idx: u32, nexthop: [u8; 4], pkt: Vec<u8>, seen: Option<Seen>) -> Result<(), i64> {
    let Some((mtu, kind)) = n.ifp(idx).map(|i| (i.mtu, i.kind)) else { return Err(ENETUNREACH) };
    let mut one = |n: &mut NetState, pkt: Vec<u8>| {
        n.stats.ip_out += 1;
        match kind {
            super::iface::IfKind::Loopback => {
                if let Some(i) = n.ifp_mut(idx) { i.stats.opackets += 1; i.stats.obytes += pkt.len() as u64; i.stats.ipackets += 1; i.stats.ibytes += pkt.len() as u64; }
                n.loopq.push_back((idx, pkt, seen));
            }
            super::iface::IfKind::Tun => { n.if_output(idx, &pkt); }
            _ => { super::ether::output4(n, idx, nexthop, pkt); }
        }
    };
    if pkt.len() <= mtu { one(n, pkt); return Ok(()); }
    if pkt[6] & 0x40 != 0 { return Err(EMSGSIZE); }
    let hl = (pkt[0] & 15) as usize * 4;
    let (step, end) = ((mtu - hl) & !7, pkt.len());
    // (it may be a piece already)
    let was = u16::from_be_bytes([pkt[6], pkt[7]]);
    let mut at = hl;
    while at < end {
        let len = step.min(end - at);
        let mut f = Vec::with_capacity(hl + len);
        f.extend_from_slice(&pkt[..hl]);
        f.extend_from_slice(&pkt[at..at + len]);
        f[2..4].copy_from_slice(&((hl + len) as u16).to_be_bytes());
        let off = (was & 0x1fff) + ((at - hl) / 8) as u16 | if at + len < end { 0x2000 } else { was & 0x2000 };
        f[6..8].copy_from_slice(&off.to_be_bytes());
        ct::header_sum(&mut f);
        one(n, f);
        at += len;
    }
    Ok(())
}

/// For another host: on to it, if this one is a router.
fn forward(n: &mut NetState, mut k: Pkt) {
    let (IpAddr::V4(src), IpAddr::V4(dst)) = (k.src(), k.dst()) else { return };
    if !n.nat.forward || dst[0] & 0xf0 == 0xe0 || dst[0] == 0 || dst == [255; 4] || src == [0; 4] { return; }
    if k.d[8] <= 1 { let d = ct::as_sent(n, &k); return refuse(n, k.iif, &d, 11, 0, 0); }
    let Ok((out, hop)) = route(n, &dst, 0) else { let d = ct::as_sent(n, &k); return refuse(n, k.iif, &d, 3, 0, 0) };
    k.oif = out;
    k.d[8] -= 1;
    ct::header_sum(&mut k.d);
    if ct::active(n) && (!ct::run(n, ct::FWD, &mut k) || !super::nat::passes(n, &k)) { return; }
    let mtu = n.ifp(out).map_or(1500, |i| i.mtu);
    if k.d.len() > mtu && k.d[6] & 0x40 != 0 { let d = ct::as_sent(n, &k); return refuse(n, k.iif, &d, 3, 4, mtu as u16); }
    if ct::active(n) && !ct::run(n, ct::POST, &mut k) { return; }
    let _ = send(n, out, hop, k.d, k.ct);
}

/// An ICMP error to the sender of `p`, a whole packet that came in by `idx`.
pub fn refuse(n: &mut NetState, idx: u32, p: &[u8], ty: u8, code: u8, mtu: u16) {
    let hl = (p[0] & 15) as usize * 4;
    let (to, dst): ([u8; 4], [u8; 4]) = (p[12..16].try_into().unwrap(), p[16..20].try_into().unwrap());
    if p[9] == PROTO_ICMP && !matches!(p.get(hl), Some(0 | 8)) || dst[0] & 0xf0 == 0xe0 || dst == [255; 4] || to == [0; 4] || !n.icmp_allowed() { return; }
    let own = if n.is_local(&IpAddr::V4(dst)) { dst } else { match n.ifp(idx).and_then(|i| i.primary4()).or_else(|| source_for(n, &to, 0)) { Some(a) => a, None => return } };
    let mut m = alloc::vec![ty, code, 0, 0, 0, 0];
    m.extend_from_slice(&mtu.to_be_bytes());
    m.extend_from_slice(&p[..p.len().min(548)]);
    let c = checksum(&m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    n.stats.icmp_out += 1;
    let _ = output(n, Some(own), to, PROTO_ICMP, &m, OutOpts { quiet: true, ..OutOpts::default() });
}

/// `seen`: the connection it is of, if a program here sent it.
pub fn input(n: &mut NetState, idx: u32, p: &[u8], seen: Option<Seen>) {
    n.stats.ip_in += 1;
    if p.len() < 20 || p[0] >> 4 != 4 { n.stats.ip_bad += 1; return; }
    let hl = ((p[0] & 0xf) as usize) * 4;
    let total = u16::from_be_bytes([p[2], p[3]]) as usize;
    if hl < 20 || total < hl || total > p.len() || checksum(&p[..hl]) != 0 { n.stats.ip_bad += 1; return; }
    let p = &p[..total];
    let src: [u8; 4] = p[12..16].try_into().unwrap();
    let dst: [u8; 4] = p[16..20].try_into().unwrap();
    let proto = p[9];
    let loopback = n.ifp(idx).map(|i| i.kind == super::iface::IfKind::Loopback).unwrap_or(false);
    // From the network nobody may claim to be this host, a group or a
    // loopback address, nor reach services bound to 127.0.0.1 only
    if !loopback && (src[0] == 127 || dst[0] == 127 && !super::conf::localnet(n, idx) || src[0] & 0xf0 == 0xe0 || src == [255; 4] || n.is_local(&IpAddr::V4(src))) { n.stats.ip_bad += 1; return; }
    let unconfigured = n.ifp(idx).map(|i| i.v4.is_empty()).unwrap_or(true);
    let ours = n.is_local(&IpAddr::V4(dst)) || n.is_bcast4(idx, &dst) || dst[0] & 0xf0 == 0xe0 || unconfigured || loopback;
    if !loopback && !unconfigured && !super::conf::plausible(n, idx, &src) { n.stats.ip_bad += 1; return; }
    if !ours && !n.ifp(idx).is_some_and(|i| i.forwards()) { return; }
    let fl = u16::from_be_bytes([p[6], p[7]]);
    let (s, d) = (IpAddr::V4(src), IpAddr::V4(dst));
    let whole: Vec<u8>;
    let (p, hl) = if fl & 0x3fff != 0 {
        let id = u16::from_be_bytes([p[4], p[5]]);
        let off = ((fl & 0x1fff) as usize) * 8;
        let Some(data) = n.frags.add((s, d, id as u32, proto), off, fl & 0x2000 != 0, &p[hl..], super::now_ms()) else { return };
        // from here on it looks like it came in one piece
        let mut w = Vec::with_capacity(20 + data.len());
        w.extend_from_slice(&p[..20]);
        w[0] = 0x45;
        w[2..4].copy_from_slice(&((20 + data.len()).min(65535) as u16).to_be_bytes());
        w[6..8].fill(0);
        w[10..12].fill(0);
        let c = checksum(&w);
        w[10..12].copy_from_slice(&c.to_be_bytes());
        w.extend_from_slice(&data);
        whole = w;
        (&whole[..], 20)
    } else { (p, hl) };
    let mut p = p;
    let turned: Pkt;
    let (mut idx, mut s, mut d, mut src, mut dst) = (idx, s, d, src, dst);
    if ct::active(n) {
        let mut k = Pkt::new(p.to_vec(), idx, seen);
        if !ct::run(n, ct::PRE, &mut k) { return; }
        // (a rule may have sent it here, or from here to another)
        let ours = if k.dst() == d { ours } else { n.is_local(&k.dst()) || k.dst().is_loopback() };
        if !ours { return forward(n, k); }
        if !ct::run(n, ct::IN, &mut k) { return; }
        turned = k;
        p = &turned.d;
        src = p[12..16].try_into().unwrap(); dst = p[16..20].try_into().unwrap();
        // an answer for a program here, with the addresses it knows
        if dst[0] == 127 && d != IpAddr::V4(dst) { if let Some(lo) = n.ifs.iter().find(|i| i.kind == super::iface::IfKind::Loopback) { idx = lo.index; } }
        (s, d) = (IpAddr::V4(src), IpAddr::V4(dst));
    } else if !ours { return forward(n, Pkt::new(p.to_vec(), idx, None)); }
    let data = &p[hl..];
    if !super::filter::accept(n, idx, &s, &d, proto, p[8], data) { return; }
    super::socket::raw_input(n, idx, &s, &d, proto, p, data);
    match proto {
        2 => super::mcast::igmp_input(n, idx, data),
        PROTO_ICMP => icmp_input(n, idx, &src, &dst, data, &p[..hl]),
        PROTO_TCP => super::tcp::input(n, idx, &s, &d, data),
        PROTO_UDP => super::udp::input(n, idx, &s, &d, data, p),
        _ => {}
    }
}

fn icmp_input(n: &mut NetState, idx: u32, src: &[u8; 4], dst: &[u8; 4], m: &[u8], iph: &[u8]) {
    n.stats.icmp_in += 1;
    if m.len() < 8 || checksum(m) != 0 { return; }
    match m[0] {
        8 => {
            // echo request -> echo reply (not to broadcasts, like BSD's default)
            if n.is_bcast4(idx, dst) || dst[0] & 0xf0 == 0xe0 { return; }
            let mut r = m.to_vec();
            r[0] = 0; r[2] = 0; r[3] = 0;
            let c = checksum(&r);
            r[2..4].copy_from_slice(&c.to_be_bytes());
            n.stats.icmp_out += 1;
            let _ = output(n, Some(*dst), *src, PROTO_ICMP, &r, OutOpts::default());
        }
        0 => super::socket::ping_input(n, idx, &IpAddr::V4(*src), &IpAddr::V4(*dst), iph[8], u16::from_be_bytes([m[4], m[5]]), m),
        3 | 11 | 12 => {
            // error about a packet we sent: inner IP header + 8 bytes
            if m.len() < 8 + 20 + 8 { return; }
            let inner = &m[8..];
            let ihl = ((inner[0] & 0xf) as usize) * 4;
            if inner.len() < ihl + 8 { return; }
            let iproto = inner[9];
            let isrc: [u8; 4] = inner[12..16].try_into().unwrap();
            let idst: [u8; 4] = inner[16..20].try_into().unwrap();
            let sport = u16::from_be_bytes([inner[ihl], inner[ihl + 1]]);
            let dport = u16::from_be_bytes([inner[ihl + 2], inner[ihl + 3]]);
            super::errq::input(n, &super::errq::Icmp { who: IpAddr::V4(*src), ty: m[0], code: m[1], info: u16::from_be_bytes([m[6], m[7]]) as u32, ttl: iph[8], idx, proto: iproto, src: IpAddr::V4(isrc), dst: IpAddr::V4(idst), inner, head: ihl });
        }
        _ => {}
    }
}

/// ICMP port unreachable for a UDP datagram nobody wanted.
pub fn port_unreachable(n: &mut NetState, orig: &[u8]) {
    if orig.len() < 20 { return; }
    let src: [u8; 4] = orig[12..16].try_into().unwrap();
    let dst: [u8; 4] = orig[16..20].try_into().unwrap();
    if dst[0] & 0xf0 == 0xe0 || dst == [255; 4] || !n.icmp_allowed() { return; }
    let hl = ((orig[0] & 0xf) as usize) * 4;
    // (as much of it as fits in what every host takes, as RFC 1812 wants)
    let take = orig.len().min(548);
    let _ = hl;
    let mut m = alloc::vec![3u8, 3, 0, 0, 0, 0, 0, 0];
    m.extend_from_slice(&orig[..take]);
    let c = checksum(&m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    n.stats.icmp_out += 1;
    let _ = output(n, Some(dst), src, PROTO_ICMP, &m, OutOpts::default());
}
