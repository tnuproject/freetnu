//! IPv4 (ip_input / ip_output / fragmentation and reassembly) and ICMP.
use super::addr::IpAddr;
use super::{checksum, NetState};
use alloc::vec::Vec;

pub const PROTO_ICMP: u8 = 1;
pub const PROTO_TCP: u8 = 6;
pub const PROTO_UDP: u8 = 17;
pub const PROTO_ICMPV6: u8 = 58;

pub const ENETUNREACH: i64 = -101;
pub const EHOSTUNREACH: i64 = -113;
pub const EMSGSIZE: i64 = -90;

#[derive(Clone, Copy, Default)]
pub struct OutOpts { pub ttl: u8, pub tos: u8, pub ifindex: u32, pub df: bool, pub broadcast_ok: bool }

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
    let maxp = (mtu - 20) & !7;
    if payload.len() > mtu - 20 && o.df { return Err(EMSGSIZE); }
    let mut off = 0;
    loop {
        let len = (payload.len() - off).min(if payload.len() > mtu - 20 { maxp } else { payload.len() });
        let more = off + len < payload.len();
        let mut h = [0u8; 20];
        h[0] = 0x45; h[1] = o.tos;
        h[2..4].copy_from_slice(&((20 + len) as u16).to_be_bytes());
        h[4..6].copy_from_slice(&id.to_be_bytes());
        let fl: u16 = ((off / 8) as u16) | if more { 0x2000 } else { 0 } | if o.df { 0x4000 } else { 0 };
        h[6..8].copy_from_slice(&fl.to_be_bytes());
        h[8] = ttl; h[9] = proto;
        h[12..16].copy_from_slice(&src);
        h[16..20].copy_from_slice(&dst);
        let c = checksum(&h);
        h[10..12].copy_from_slice(&c.to_be_bytes());
        let mut pkt = Vec::with_capacity(20 + len);
        pkt.extend_from_slice(&h);
        pkt.extend_from_slice(&payload[off..off + len]);
        n.stats.ip_out += 1;
        let kind = n.ifp(idx).map(|i| i.kind);
        match kind {
            Some(super::iface::IfKind::Loopback) => {
                if let Some(i) = n.ifp_mut(idx) { i.stats.opackets += 1; i.stats.obytes += pkt.len() as u64; i.stats.ipackets += 1; i.stats.ibytes += pkt.len() as u64; }
                n.loopq.push_back((idx, pkt));
            }
            Some(super::iface::IfKind::Tun) => { n.if_output(idx, &pkt); }
            Some(_) => { super::ether::output4(n, idx, nexthop, pkt); }
            None => return Err(ENETUNREACH),
        }
        off += len;
        if !more { break; }
    }
    Ok(())
}

pub fn input(n: &mut NetState, idx: u32, p: &[u8]) {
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
    let turned: Vec<u8>;
    let (mut idx, mut s, mut d, mut src, mut dst) = (idx, s, d, src, dst);
    if !n.nat.idle() {
        match super::nat::input(n, idx, p, hl, ours) {
            super::nat::Verdict::Local => {}
            super::nat::Verdict::Done => return,
            // an answer for a program here, with the addresses it knows
            super::nat::Verdict::Here(q) => {
                turned = q;
                p = &turned;
                src = p[12..16].try_into().unwrap(); dst = p[16..20].try_into().unwrap();
                (s, d) = (IpAddr::V4(src), IpAddr::V4(dst));
                if let Some(lo) = n.ifs.iter().find(|i| i.kind == super::iface::IfKind::Loopback) { idx = lo.index; }
            }
        }
    }
    let data = &p[hl..];
    if !super::filter::accept(n, idx, &s, &d, proto, p[8], data) { return; }
    super::socket::raw_input(n, &s, proto, p, data);
    match proto {
        PROTO_ICMP => icmp_input(n, idx, &src, &dst, data, &p[..hl]),
        PROTO_TCP => super::tcp::input(n, idx, &s, &d, data),
        PROTO_UDP => super::udp::input(n, idx, &s, &d, data, p),
        _ => {}
    }
}

fn icmp_input(n: &mut NetState, idx: u32, src: &[u8; 4], dst: &[u8; 4], m: &[u8], _iph: &[u8]) {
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
        0 => super::socket::ping_input(n, &IpAddr::V4(*src), u16::from_be_bytes([m[4], m[5]]), m),
        3 | 11 => {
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
            let err = match (m[0], m[1]) { (3, 3) | (3, 2) => -111, (3, 4) => EMSGSIZE, (3, _) => EHOSTUNREACH, _ => -110 };
            super::socket::icmp_error(n, iproto, &IpAddr::V4(isrc), &IpAddr::V4(idst), sport, dport, err, m[0] == 3 && (m[1] == 2 || m[1] == 3));
            super::socket::ping_error(n, &IpAddr::V4(*src), m);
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
    let take = (hl + 8).min(orig.len());
    let mut m = alloc::vec![3u8, 3, 0, 0, 0, 0, 0, 0];
    m.extend_from_slice(&orig[..take]);
    let c = checksum(&m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    n.stats.icmp_out += 1;
    let _ = output(n, Some(dst), src, PROTO_ICMP, &m, OutOpts::default());
}
