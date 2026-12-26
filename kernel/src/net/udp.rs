//! UDP (udp_usrreq / udp_input / udp_output) for IPv4 and IPv6.
use super::addr::{IpAddr, SockAddr};
use super::socket::{Datagram, Domain};
use super::{pseudo_checksum, NetState};
use alloc::vec::Vec;

pub fn input(n: &mut NetState, idx: u32, src: &IpAddr, dst: &IpAddr, seg: &[u8], orig: &[u8]) {
    n.stats.udp_in += 1;
    if seg.len() < 8 { return; }
    let sport = u16::from_be_bytes([seg[0], seg[1]]);
    let dport = u16::from_be_bytes([seg[2], seg[3]]);
    let len = u16::from_be_bytes([seg[4], seg[5]]) as usize;
    if len < 8 || len > seg.len() { return; }
    let seg = &seg[..len];
    let ck = u16::from_be_bytes([seg[6], seg[7]]);
    if (ck != 0 || src.is_v6()) && pseudo_checksum(src, dst, 17, seg) != 0 { return; }
    let data = &seg[8..];
    let mcast = dst.is_multicast() || dst.is_broadcast() || matches!(dst, IpAddr::V4(d) if n.is_bcast4(idx, d));
    if n.vxlan_input(dport, src, data) { return; }
    // candidate sockets, scored by specificity
    let mut best: Option<(usize, u32)> = None;
    let mut all = Vec::new();
    for id in n.dgrams.iter() {
        let Some(so) = n.sockets.get(id) else { continue };
        if so.local.port != dport || matches!(so.proto, 1 | 58) { continue; }
        let v6sock = matches!(so.domain, Domain::Inet6);
        match so.domain { Domain::Inet if src.is_v6() => continue, Domain::Inet6 if !src.is_v6() && so.v6only => continue, Domain::Inet | Domain::Inet6 => {} _ => continue }
        let lip = so.local.ip.unmap();
        let mut score = 0;
        if !lip.is_unspecified() {
            if lip != *dst && !mcast { continue; }
            score += 2;
        }
        if so.connected {
            if so.remote.ip.unmap() != *src || so.remote.port != sport { continue; }
            score += 4;
        }
        if so.bind_dev != 0 { if so.bind_dev != idx { continue; } score += 1; }
        let _ = v6sock;
        if mcast { all.push(*id); }
        if best.map(|(_, s)| score > s).unwrap_or(true) { best = Some((*id, score)); }
    }
    let targets = if mcast { all } else { best.map(|(id, _)| alloc::vec![id]).unwrap_or_default() };
    if targets.is_empty() {
        n.stats.udp_noport += 1;
        if !mcast {
            if src.is_v6() { super::ip6::port_unreachable(n, orig); } else { super::ip::port_unreachable(n, orig); }
        }
        return;
    }
    for id in targets {
        if let Some(so) = n.sockets.get_mut(&id) {
            so.queue(Datagram { from: SockAddr { ip: *src, port: sport }, data: data.to_vec(), fds: Vec::new(), ifindex: idx, dst: *dst, unix: None });
        }
    }
}

pub fn output(n: &mut NetState, src: &SockAddr, dst: &SockAddr, data: &[u8], ttl: u8, ifindex: u32) -> Result<usize, i64> {
    if data.len() > 65507 { return Err(super::ip::EMSGSIZE); }
    let dip = dst.ip.unmap();
    let sip = match src.ip.unmap() {
        IpAddr::V4(s) if s != [0; 4] => IpAddr::V4(s),
        IpAddr::V6(s) if s != [0; 16] => IpAddr::V6(s),
        _ => match dip {
            IpAddr::V4(d) => IpAddr::V4(super::ip::source_for(n, &d, ifindex).unwrap_or([0; 4])),
            IpAddr::V6(d) => IpAddr::V6(super::ip6::source_for(n, &d, ifindex).ok_or(super::ip::ENETUNREACH)?),
        },
    };
    let mut seg = Vec::with_capacity(8 + data.len());
    seg.extend_from_slice(&src.port.to_be_bytes());
    seg.extend_from_slice(&dst.port.to_be_bytes());
    seg.extend_from_slice(&((8 + data.len()) as u16).to_be_bytes());
    seg.extend_from_slice(&[0, 0]);
    seg.extend_from_slice(data);
    let mut c = pseudo_checksum(&sip, &dip, 17, &seg);
    if c == 0 { c = 0xffff; }
    seg[6..8].copy_from_slice(&c.to_be_bytes());
    n.stats.udp_out += 1;
    if !dip.is_loopback() && !dip.is_multicast() && !dip.is_broadcast() { n.filter.udp_sent(src.port, dip, dst.port); }
    match (sip, dip) {
        (IpAddr::V4(s), IpAddr::V4(d)) => super::ip::output(n, Some(s), d, 17, &seg, super::ip::OutOpts { ttl, ifindex, ..Default::default() })?,
        (IpAddr::V6(s), IpAddr::V6(d)) => super::ip6::output(n, Some(s), d, 17, &seg, super::ip6::OutOpts6 { hops: ttl, ifindex, quiet: false })?,
        _ => return Err(-97),
    }
    Ok(data.len())
}
