//! IPv6 (ip6_input / ip6_output), ICMPv6, Neighbor Discovery (RFC 4861)
//! and stateless address autoconfiguration (RFC 4862) with RDNSS (RFC 8106).
use super::addr::{self, IpAddr};
use super::ct::{self, Pkt, Seen};
use super::ether::{self, ETHERTYPE_IPV6};
use super::iface::{IfKind, IFF_UP, IN6_IFF_AUTOCONF};
use super::{pseudo_checksum, NetState};
use alloc::vec::Vec;

const ALL_NODES: [u8; 16] = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
const ALL_ROUTERS: [u8; 16] = [0xff, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2];
const REACHABLE_MS: u64 = 30_000;
const ND_MAX: usize = 1024;

pub struct Neighbor { pub ip: [u8; 16], pub ifindex: u32, pub mac: Option<[u8; 6]>, pub expires: u64, pub asked: u32, pub last_ask: u64, pub hold: Vec<Vec<u8>>, pub router: bool }
pub struct NeighborTable { pub entries: Vec<Neighbor> }

impl NeighborTable {
    pub fn new() -> Self { NeighborTable { entries: Vec::new() } }
    /// See ArpTable: a /64 has enough addresses to fill any memory.
    fn make_room(&mut self) {
        if self.entries.len() < ND_MAX { return; }
        let i = self.entries.iter().position(|e| e.mac.is_none()).or_else(|| self.entries.iter().position(|e| !e.router)).unwrap_or(0);
        self.entries.remove(i);
    }
    pub fn expire(&mut self) {
        let now = super::now_ms();
        self.entries.retain(|e| (e.mac.is_some() && e.expires + 10 * REACHABLE_MS > now) || (e.mac.is_none() && e.asked < 5));
        for e in self.entries.iter_mut() { if e.mac.is_none() && now - e.last_ask > 1000 { e.asked += 1; } }
    }
}

#[derive(Clone, Copy, Default)]
pub struct OutOpts6 { pub hops: u8, pub ifindex: u32, pub quiet: bool, pub tos: u8, pub df: bool }

fn scoped(a: &[u8; 16]) -> bool { (a[0] == 0xfe && a[1] & 0xc0 == 0x80) || (a[0] == 0xff && a[1] & 0x0f <= 2) }

pub fn route(n: &NetState, dst: &[u8; 16], ifhint: u32) -> Result<(u32, [u8; 16]), i64> {
    if n.is_local(&IpAddr::V6(*dst)) {
        let lo = n.ifs.iter().find(|i| i.kind == IfKind::Loopback).map(|i| i.index).unwrap_or(1);
        return Ok((lo, *dst));
    }
    if scoped(dst) {
        let idx = if ifhint != 0 { ifhint } else {
            n.ifs.iter().find(|i| i.kind != IfKind::Loopback && i.flags & IFF_UP != 0).map(|i| i.index).ok_or(super::ip::ENETUNREACH)?
        };
        return Ok((idx, *dst));
    }
    match n.routes.lookup6(dst) {
        Some(r) => Ok((r.ifindex, r.gateway.unwrap_or(*dst))),
        None => Err(super::ip::ENETUNREACH),
    }
}

pub fn source_for(n: &NetState, dst: &[u8; 16], ifhint: u32) -> Option<[u8; 16]> {
    let (idx, _) = route(n, dst, ifhint).ok()?;
    let i = n.ifp(idx)?;
    if i.kind == IfKind::Loopback { return Some(if *dst == addr::LOOPBACK6 { *dst } else { *dst }); }
    i.source6(dst)
}

pub fn output(n: &mut NetState, src: Option<[u8; 16]>, dst: [u8; 16], nh: u8, payload: &[u8], o: OutOpts6) -> Result<(), i64> {
    let (idx, nexthop) = route(n, &dst, o.ifindex)?;
    let src = match src { Some(s) if s != addr::UNSPEC6 => s, _ => source_for(n, &dst, o.ifindex).unwrap_or(addr::UNSPEC6) };
    if payload.len() > 65535 { return Err(super::ip::EMSGSIZE); }
    if o.df && payload.len() + 40 > n.ifp(idx).map_or(1500, |i| i.mtu) { return Err(super::ip::EMSGSIZE); }
    let mut pkt = Vec::with_capacity(40 + payload.len());
    pkt.extend_from_slice(&[0x60 | o.tos >> 4, o.tos << 4, 0, 0]);
    pkt.extend_from_slice(&(payload.len() as u16).to_be_bytes());
    pkt.push(nh);
    pkt.push(if o.hops != 0 { o.hops } else if dst[0] == 0xff { 1 } else { 64 });
    pkt.extend_from_slice(&src);
    pkt.extend_from_slice(&dst);
    pkt.extend_from_slice(payload);
    if o.quiet || !ct::active(n) { return send(n, idx, nexthop, pkt, None); }
    let mut k = Pkt::new(pkt, 0, None);
    k.oif = idx;
    if !ct::run(n, ct::OUT, &mut k) { return Err(-1); }
    let mut hop = nexthop;
    if k.dst() != IpAddr::V6(dst) { let IpAddr::V6(d) = k.dst() else { return Err(super::ip::ENETUNREACH) }; (k.oif, hop) = route(n, &d, 0)?; }
    if !ct::run(n, ct::POST, &mut k) { return Err(-1); }
    send(n, k.oif, hop, k.d, k.ct)
}

/// A whole packet on its way out, in pieces if it has to be.
fn send(n: &mut NetState, idx: u32, nexthop: [u8; 16], pkt: Vec<u8>, seen: Option<Seen>) -> Result<(), i64> {
    let Some((mtu, kind)) = n.ifp(idx).map(|i| (i.mtu, i.kind)) else { return Err(super::ip::ENETUNREACH) };
    n.stats.ip_out += 1;
    if kind == IfKind::Loopback && pkt.len() <= mtu { n.loopq.push_back((idx, pkt, seen)); return Ok(()); }
    if pkt.len() <= mtu { output_link(n, idx, nexthop, pkt); return Ok(()); }
    // routers do not fragment IPv6, the sender does (RFC 8200 4.5)
    let mut id = [0u8; 4];
    crate::fs::file::random_bytes(&mut id);
    let step = (mtu - 48) & !7;
    let data = &pkt[40..];
    for (i, part) in data.chunks(step).enumerate() {
        let off = (i * step) as u16 | ((i + 1) * step < data.len()) as u16;
        let mut f = Vec::with_capacity(48 + part.len());
        f.extend_from_slice(&pkt[..40]);
        f[4..6].copy_from_slice(&((8 + part.len()) as u16).to_be_bytes());
        f[6] = 44;
        f.extend_from_slice(&[pkt[6], 0]);
        f.extend_from_slice(&off.to_be_bytes());
        f.extend_from_slice(&id);
        f.extend_from_slice(part);
        if kind == IfKind::Loopback { n.loopq.push_back((idx, f, seen)); } else { output_link(n, idx, nexthop, f); }
    }
    Ok(())
}

/// For another host: on to it, if this one is a router.
fn forward(n: &mut NetState, mut k: Pkt) {
    let (IpAddr::V6(src), IpAddr::V6(dst)) = (k.src(), k.dst()) else { return };
    // (what is for this link stays on it)
    if !n.ifp(k.iif).is_some_and(|i| i.forwards6()) || scoped(&dst) || dst[0] == 0xff || scoped(&src) || src == addr::UNSPEC6 { return; }
    if k.d[7] <= 1 { let d = ct::as_sent(n, &k); return refuse(n, k.iif, &d, 3, 0, 0); }
    let Ok((out, hop)) = route(n, &dst, 0) else { let d = ct::as_sent(n, &k); return refuse(n, k.iif, &d, 1, 0, 0) };
    k.oif = out;
    k.d[7] -= 1;
    if ct::active(n) && !ct::run(n, ct::FWD, &mut k) { return; }
    let mtu = n.ifp(out).map_or(1500, |i| i.mtu);
    if k.d.len() > mtu { let d = ct::as_sent(n, &k); return refuse(n, k.iif, &d, 2, 0, mtu as u32); }
    if ct::active(n) && !ct::run(n, ct::POST, &mut k) { return; }
    let _ = send(n, out, hop, k.d, k.ct);
}

/// An ICMPv6 error to the sender of `p`, a whole packet that came in by `idx`.
pub fn refuse(n: &mut NetState, idx: u32, p: &[u8], ty: u8, code: u8, more: u32) {
    let q = Pkt::new(p.to_vec(), idx, None);
    let (IpAddr::V6(to), IpAddr::V6(dst)) = (q.src(), q.dst()) else { return };
    if q.proto == 58 && p.get(q.l4).is_none_or(|t| t & 0x80 == 0) || dst[0] == 0xff || to == addr::UNSPEC6 || to[0] == 0xff || !n.icmp_allowed() { return; }
    let own = if n.is_local(&IpAddr::V6(dst)) { Some(dst) } else { n.ifp(idx).and_then(|i| i.source6(&to)) };
    let mut m = alloc::vec![ty, code, 0, 0];
    m.extend_from_slice(&more.to_be_bytes());
    m.extend_from_slice(&p[..p.len().min(1232)]);
    let s = match own { Some(s) => s, None => match source_for(n, &to, 0) { Some(s) => s, None => return } };
    let c = pseudo_checksum(&IpAddr::V6(s), &IpAddr::V6(to), 58, &m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    n.stats.icmp_out += 1;
    let _ = output(n, Some(s), to, 58, &m, OutOpts6 { quiet: true, ..Default::default() });
}

fn output_link(n: &mut NetState, idx: u32, nexthop: [u8; 16], pkt: Vec<u8>) {
    if n.ifp(idx).is_some_and(|i| i.kind == IfKind::Tun) { n.if_output(idx, &pkt); return; }
    if nexthop[0] == 0xff { ether::output_raw(n, idx, addr::multicast_mac6(&nexthop), ETHERTYPE_IPV6, &pkt); return; }
    let now = super::now_ms();
    if let Some(e) = n.nd.entries.iter_mut().find(|e| e.ifindex == idx && e.ip == nexthop) {
        if let Some(mac) = e.mac { ether::output_raw(n, idx, mac, ETHERTYPE_IPV6, &pkt); return; }
        if e.hold.len() < 16 { e.hold.push(pkt); }
        if now - e.last_ask >= 1000 { e.last_ask = now; e.asked += 1; send_ns(n, idx, nexthop); }
        return;
    }
    n.nd.make_room();
    n.nd.entries.push(Neighbor { ip: nexthop, ifindex: idx, mac: None, expires: 0, asked: 1, last_ask: now, hold: alloc::vec![pkt], router: false });
    send_ns(n, idx, nexthop);
}

fn icmp6_send(n: &mut NetState, idx: u32, src: Option<[u8; 16]>, dst: [u8; 16], mut m: Vec<u8>, hops: u8) {
    let s = match src { Some(s) => s, None => source_for(n, &dst, idx).unwrap_or(addr::UNSPEC6) };
    m[2] = 0; m[3] = 0;
    let c = pseudo_checksum(&IpAddr::V6(s), &IpAddr::V6(dst), 58, &m);
    m[2..4].copy_from_slice(&c.to_be_bytes());
    n.stats.icmp_out += 1;
    let _ = output(n, Some(s), dst, 58, &m, OutOpts6 { hops, ifindex: idx, quiet: false, tos: 0, df: false });
}

fn send_ns(n: &mut NetState, idx: u32, target: [u8; 16]) {
    let Some(i) = n.ifp(idx) else { return };
    let mac = i.mac;
    let mut m = alloc::vec![135u8, 0, 0, 0, 0, 0, 0, 0];
    m.extend_from_slice(&target);
    m.extend_from_slice(&[1, 1]);
    m.extend_from_slice(&mac);
    icmp6_send(n, idx, None, addr::solicited_node(&target), m, 255);
}

fn send_rs(n: &mut NetState, idx: u32) {
    let Some(i) = n.ifp(idx) else { return };
    let mac = i.mac;
    let src = addr::link_local(&mac);
    let mut m = alloc::vec![133u8, 0, 0, 0, 0, 0, 0, 0];
    m.extend_from_slice(&[1, 1]);
    m.extend_from_slice(&mac);
    icmp6_send(n, idx, Some(src), ALL_ROUTERS, m, 255);
}

/// Router solicitations after an interface comes up.
pub fn periodic(n: &mut NetState) {
    let now = super::now_ms();
    let due: Vec<u32> = n.ifs.iter().filter(|i| !matches!(i.kind, IfKind::Loopback | IfKind::Tun) && i.master == 0 && i.flags & IFF_UP != 0 && i.takes_ra() && i.rs_sent < 3 && now >= i.rs_next
        && !i.v6.iter().any(|a| a.flags & IN6_IFF_AUTOCONF != 0)).map(|i| i.index).collect();
    for idx in due {
        if let Some(i) = n.ifp_mut(idx) { i.rs_sent += 1; i.rs_next = now + 4000; }
        send_rs(n, idx);
    }
    // expire autoconfigured addresses
    for i in n.ifs.iter_mut() { i.v6.retain(|a| a.valid_until == 0 || a.valid_until > now); }
}

/// `seen`: the connection it is of, if a program here sent it.
pub fn input(n: &mut NetState, idx: u32, p: &[u8], seen: Option<Seen>) { input1(n, idx, p, false, seen) }

/// `whole`: put together from fragments.
fn input1(n: &mut NetState, idx: u32, p: &[u8], whole: bool, seen: Option<Seen>) {
    n.stats.ip_in += 1;
    if p.len() < 40 || p[0] >> 4 != 6 || n.ifp(idx).is_some_and(|i| i.no_v6()) { return; }
    let plen = u16::from_be_bytes([p[4], p[5]]) as usize;
    if 40 + plen > p.len() { return; }
    let mut nh = p[6];
    // neighbour discovery must not come in fragments (RFC 6980): it asks for 255
    let hops = if whole { 0 } else { p[7] };
    let src: [u8; 16] = p[8..24].try_into().unwrap();
    let dst: [u8; 16] = p[24..40].try_into().unwrap();
    let loopback = n.ifp(idx).map(|i| i.kind == IfKind::Loopback).unwrap_or(false);
    // see ip::input; mapped IPv4 addresses do not exist on the wire
    let mapped = |a: &[u8; 16]| a[..10] == [0; 10] && a[10..12] == [0xff; 2];
    if !loopback && (src[0] == 0xff || src == addr::LOOPBACK6 || dst == addr::LOOPBACK6 || mapped(&src) || mapped(&dst) || n.is_local(&IpAddr::V6(src))) { n.stats.ip_bad += 1; return; }
    let ours = loopback || dst[0] == 0xff || n.ifp(idx).map(|i| i.has_addr(&IpAddr::V6(dst))).unwrap_or(false) || n.is_local(&IpAddr::V6(dst));
    if !ours && !n.ifp(idx).is_some_and(|i| i.forwards6()) { return; }
    let mut off = 40;
    let end = 40 + plen;
    // skip extension headers
    loop {
        match nh {
            0 | 43 | 60 => {
                if off + 8 > end { return; }
                let len = (p[off + 1] as usize + 1) * 8;
                nh = p[off];
                off += len;
            }
            44 => {
                if whole || off + 8 > end { return; }
                let h = &p[off..off + 8];
                let fo = u16::from_be_bytes([h[2], h[3]]);
                let id = u32::from_be_bytes([h[4], h[5], h[6], h[7]]);
                let key = (IpAddr::V6(src), IpAddr::V6(dst), id, h[0]);
                let Some(data) = n.frags.add(key, (fo & !7) as usize, fo & 1 != 0, &p[off + 8..end], super::now_ms()) else { return };
                let mut w = Vec::with_capacity(40 + data.len());
                w.extend_from_slice(&p[..40]);
                w[4..6].copy_from_slice(&(data.len() as u16).to_be_bytes());
                w[6] = h[0];
                w.extend_from_slice(&data);
                input1(n, idx, &w, true, seen);
                return;
            }
            _ => break,
        }
    }
    if off > end { return; }
    let (mut p, mut src, mut dst) = (p, src, dst);
    let turned: Pkt;
    if ct::active(n) {
        let mut k = Pkt::new(p[..end].to_vec(), idx, seen);
        if !ct::run(n, ct::PRE, &mut k) { return; }
        let ours = if k.dst() == IpAddr::V6(dst) { ours } else { n.is_local(&k.dst()) };
        if !ours { return forward(n, k); }
        if !ct::run(n, ct::IN, &mut k) { return; }
        turned = k;
        p = &turned.d;
        src = p[8..24].try_into().unwrap(); dst = p[24..40].try_into().unwrap();
    } else if !ours { return forward(n, Pkt::new(p[..end].to_vec(), idx, None)); }
    let data = &p[off..end];
    let (s, d) = (IpAddr::V6(src), IpAddr::V6(dst));
    if !super::filter::accept(n, idx, &s, &d, nh, hops, data) { return; }
    super::socket::raw_input(n, idx, &s, &d, nh, &p[..end], data);
    match nh {
        58 => icmp6_input(n, idx, &src, &dst, hops, data),
        6 => super::tcp::input(n, idx, &s, &d, data),
        17 => super::udp::input(n, idx, &s, &d, data, &p[..end]),
        _ => {}
    }
}

fn opt_lladdr(opts: &[u8], want: u8) -> Option<[u8; 6]> {
    let mut i = 0;
    while i + 2 <= opts.len() {
        let len = opts[i + 1] as usize * 8;
        if len == 0 || i + len > opts.len() { break; }
        if opts[i] == want && len >= 8 { return Some(opts[i + 2..i + 8].try_into().unwrap()); }
        i += len;
    }
    None
}

fn learn(n: &mut NetState, idx: u32, ip: [u8; 16], mac: [u8; 6], router: bool, create: bool) {
    let now = super::now_ms();
    let mut held = Vec::new();
    if let Some(e) = n.nd.entries.iter_mut().find(|e| e.ifindex == idx && e.ip == ip) {
        e.mac = Some(mac); e.expires = now + REACHABLE_MS; e.asked = 0; e.router |= router;
        held = core::mem::take(&mut e.hold);
    } else if create {
        n.nd.make_room();
        n.nd.entries.push(Neighbor { ip, ifindex: idx, mac: Some(mac), expires: now + REACHABLE_MS, asked: 0, last_ask: 0, hold: Vec::new(), router });
    }
    for pkt in held { ether::output_raw(n, idx, mac, ETHERTYPE_IPV6, &pkt); }
}

fn icmp6_input(n: &mut NetState, idx: u32, src: &[u8; 16], dst: &[u8; 16], hops: u8, m: &[u8]) {
    n.stats.icmp_in += 1;
    if m.len() < 4 || pseudo_checksum(&IpAddr::V6(*src), &IpAddr::V6(*dst), 58, m) != 0 { return; }
    match m[0] {
        128 => {
            let mut r = m.to_vec();
            r[0] = 129;
            let from = if dst[0] == 0xff { None } else { Some(*dst) };
            icmp6_send(n, idx, from, *src, r, 0);
        }
        130 => super::mcast::mld_input(n, idx, src, m),
        129 => { if m.len() >= 8 { super::socket::ping_input(n, idx, &IpAddr::V6(*src), &IpAddr::V6(*dst), hops, u16::from_be_bytes([m[4], m[5]]), m); } }
        135 if hops == 255 && m.len() >= 24 => {
            let target: [u8; 16] = m[8..24].try_into().unwrap();
            if let Some(mac) = opt_lladdr(&m[24..], 1) { if *src != addr::UNSPEC6 { learn(n, idx, *src, mac, false, true); } }
            let Some(i) = n.ifp(idx) else { return };
            if !i.has_addr(&IpAddr::V6(target)) { return; }
            let mac = i.mac;
            let mut a = alloc::vec![136u8, 0, 0, 0, 0x60, 0, 0, 0]; // solicited + override
            a.extend_from_slice(&target);
            a.extend_from_slice(&[2, 1]);
            a.extend_from_slice(&mac);
            let to = if *src == addr::UNSPEC6 { ALL_NODES } else { *src };
            icmp6_send(n, idx, Some(target), to, a, 255);
        }
        136 if hops == 255 && m.len() >= 24 => {
            let target: [u8; 16] = m[8..24].try_into().unwrap();
            let router = m[4] & 0x80 != 0;
            if let Some(mac) = opt_lladdr(&m[24..], 2) { learn(n, idx, target, mac, router, false); }
        }
        134 if hops == 255 && m.len() >= 16 && src[0] == 0xfe => router_advert(n, idx, src, m),
        1..=4 if m.len() >= 8 + 40 + 8 => {
            let inner = &m[8..];
            let inh = inner[6];
            let idst: [u8; 16] = inner[24..40].try_into().unwrap();
            let sport = u16::from_be_bytes([inner[40], inner[41]]);
            let dport = u16::from_be_bytes([inner[42], inner[43]]);
            let isrc: [u8; 16] = inner[8..24].try_into().unwrap();
            if (m[0], inh) == (2, 6) {
                let seq = u32::from_be_bytes([inner[44], inner[45], inner[46], inner[47]]);
                super::tcp::path_mtu(n, &(sport, dport, IpAddr::V6(isrc), IpAddr::V6(idst)), seq, u32::from_be_bytes([m[4], m[5], m[6], m[7]]));
            }
            super::errq::input(n, &super::errq::Icmp { who: IpAddr::V6(*src), ty: m[0], code: m[1], info: u32::from_be_bytes([m[4], m[5], m[6], m[7]]), ttl: hops, idx, proto: inh, src: IpAddr::V6(isrc), dst: IpAddr::V6(idst), inner, head: 40 });
        }
        _ => {}
    }
}

fn router_advert(n: &mut NetState, idx: u32, src: &[u8; 16], m: &[u8]) {
    if !n.ifp(idx).is_some_and(|i| i.takes_ra()) { return; }
    let lifetime = u16::from_be_bytes([m[6], m[7]]) as u64;
    let opts = &m[16..];
    if let Some(mac) = opt_lladdr(opts, 1) { learn(n, idx, *src, mac, true, true); }
    if lifetime > 0 {
        n.routes.del6([0; 16], 0, idx);
        n.routes.add6([0; 16], 0, Some(*src), idx, 1024);
    } else {
        n.routes.del6([0; 16], 0, idx);
    }
    let now = super::now_ms();
    let mut i = 0;
    while i + 2 <= opts.len() {
        let len = opts[i + 1] as usize * 8;
        if len == 0 || i + len > opts.len() { break; }
        let o = &opts[i..i + len];
        match o[0] {
            3 if len >= 32 => {
                let plen = o[2];
                let flags = o[3];
                let valid = u32::from_be_bytes([o[4], o[5], o[6], o[7]]) as u64;
                let mut prefix: [u8; 16] = o[16..32].try_into().unwrap();
                if prefix[0] == 0xfe && prefix[1] & 0xc0 == 0x80 { i += len; continue; }
                if flags & 0x80 != 0 { n.routes.add6(prefix, plen, None, idx, 256); }
                if flags & 0x40 != 0 && plen == 64 && valid > 0 && n.ifp(idx).is_some_and(|i| i.autoconf()) {
                    let mac = n.ifp(idx).map(|i| i.mac).unwrap_or([0; 6]);
                    addr::eui64(&mut prefix, &mac);
                    let until = if valid == 0xffff_ffff { 0 } else { now + valid * 1000 };
                    let fresh = !n.ifp(idx).map(|i| i.has_addr(&IpAddr::V6(prefix))).unwrap_or(true);
                    n.add_addr6(idx, prefix, 64, IN6_IFF_AUTOCONF);
                    if let Some(ifp) = n.ifp_mut(idx) { if let Some(a) = ifp.v6.iter_mut().find(|a| a.addr == prefix) { a.valid_until = until; } }
                    if fresh {
                        let name = n.ifp(idx).map(|i| i.name.clone()).unwrap_or_default();
                        crate::klog!("{}: SLAAC address {}/64 (router {})", name, addr::fmt6(&prefix), addr::fmt6(src));
                    }
                }
            }
            25 if len >= 24 => {
                let cnt = (len - 8) / 16;
                for k in 0..cnt {
                    let a: [u8; 16] = o[8 + k * 16..24 + k * 16].try_into().unwrap();
                    if !n.dns6.contains(&a) && n.dns6.len() < 8 { n.dns6.push(a); }
                }
            }
            5 if len >= 8 => {
                let mtu = u32::from_be_bytes([o[4], o[5], o[6], o[7]]) as usize;
                if (1280..=9000).contains(&mtu) { if let Some(ifp) = n.ifp_mut(idx) { ifp.mtu = ifp.mtu.min(mtu); } }
            }
            _ => {}
        }
        i += len;
    }
}

/// ICMPv6 port unreachable for an unwanted UDP datagram.
pub fn port_unreachable(n: &mut NetState, orig: &[u8]) {
    if orig.len() < 40 { return; }
    let src: [u8; 16] = orig[8..24].try_into().unwrap();
    let dst: [u8; 16] = orig[24..40].try_into().unwrap();
    if dst[0] == 0xff || !n.icmp_allowed() { return; }
    let mut m = alloc::vec![1u8, 4, 0, 0, 0, 0, 0, 0];
    m.extend_from_slice(&orig[..orig.len().min(1232)]);
    icmp6_send(n, 0, Some(dst), src, m, 0);
}
