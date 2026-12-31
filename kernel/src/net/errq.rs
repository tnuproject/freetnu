//! What ICMP says about packets this host has sent: the error of the socket,
//! and with IP_RECVERR, IPV6_RECVERR a queue that tells the packet, the host
//! that complained and why (recvmsg with MSG_ERRQUEUE).
use super::socket::{Domain, RecvResult, Socket, SocketRef, SoState, MSG_PEEK, MSG_TRUNC, SOCK_RAW, SOCK_STREAM};
use super::{addr, IpAddr, NetState, SockAddr};
use alloc::collections::VecDeque;
use alloc::vec::Vec;

const EAGAIN: i64 = -11;
const EACCES: i64 = -13; const EPROTO: i64 = -71; const EMSGSIZE: i64 = -90; const ENOPROTOOPT: i64 = -92; const EOPNOTSUPP: i64 = -95;
const ENETUNREACH: i64 = -101; const ECONNREFUSED: i64 = -111; const EHOSTDOWN: i64 = -112; const EHOSTUNREACH: i64 = -113; const ENONET: i64 = -64;
/// Messages one socket keeps.
const MOST: usize = 128;

/// An ICMP message about a packet: who sent it, type, code, the word after
/// the checksum, its time to live, and from the header of that packet on.
pub struct Icmp<'a> { pub who: IpAddr, pub ty: u8, pub code: u8, pub info: u32, pub ttl: u8, pub idx: u32, pub proto: u8, pub src: IpAddr, pub dst: IpAddr, pub inner: &'a [u8], pub head: usize }

/// Which error that is, and whether it is final.
pub fn meaning(v6: bool, ty: u8, code: u8) -> (i64, bool) {
    if v6 {
        return match (ty, code) { (1, 0) => (ENETUNREACH, false), (1, 1 | 5 | 6) => (EACCES, true), (1, 4) => (ECONNREFUSED, true), (2, _) => (EMSGSIZE, false), (4, _) => (EPROTO, true), _ => (EHOSTUNREACH, false) };
    }
    match (ty, code) {
        (3, 0 | 11) => (ENETUNREACH, false), (3, 6 | 9) => (ENETUNREACH, true),
        (3, 2) => (ENOPROTOOPT, true), (3, 3) => (ECONNREFUSED, true), (3, 4) => (EMSGSIZE, false), (3, 5) => (EOPNOTSUPP, false),
        (3, 7) => (EHOSTDOWN, true), (3, 8) => (ENONET, true), (3, 10 | 13..=15) => (EHOSTUNREACH, true),
        (12, _) => (EPROTO, true), _ => (EHOSTUNREACH, false),
    }
}

/// One message of the queue.
#[derive(Clone)]
pub struct Told { data: Vec<u8>, to: SockAddr, who: Option<IpAddr>, err: i64, ty: u8, code: u8, info: u32, ttl: u8, idx: u32, at: u64 }
pub type Queue = VecDeque<Told>;

fn wants(so: &Socket) -> bool { so.kept.iter().any(|k| matches!((k.0, k.1), (0, 11) | (41, 25)) && k.2 != 0) }

fn tell(so: &mut Socket, m: &Icmp, to: u16, data: &[u8]) {
    let (err, hard) = meaning(m.src.is_v6(), m.ty, m.code);
    let wants = wants(so);
    if wants && so.errs.len() < MOST {
        so.errs.push_back(Told { data: data.to_vec(), to: SockAddr { ip: m.dst, port: to }, who: Some(m.who), err, ty: m.ty, code: m.code,
            info: if m.ty == if m.src.is_v6() { 2 } else { 3 } && err == EMSGSIZE { m.info } else { 0 }, ttl: m.ttl, idx: m.idx, at: crate::time::now_ns() });
    }
    // (who does not ask hears of what is final only, and of whom it talks to)
    if wants || hard && (so.connected || so.stype == SOCK_RAW) { so.error = err; crate::proc::tell(crate::proc::thing::NET); }
}

/// A packet that is too large for the way was not sent at all.
pub fn too_large(so: &mut Socket, to: &SockAddr, mtu: u32, data: &[u8]) {
    if !wants(so) || so.errs.len() >= MOST { return; }
    so.errs.push_back(Told { data: data.to_vec(), to: *to, who: None, err: EMSGSIZE, ty: 0, code: 0, info: mtu, ttl: 0, idx: 0, at: crate::time::now_ns() });
}

pub fn input(n: &mut NetState, m: &Icmp) {
    let Some(p) = m.inner.get(m.head..m.head + 8) else { return };
    let (sport, dport) = (u16::from_be_bytes([p[0], p[1]]), u16::from_be_bytes([p[2], p[3]]));
    let NetState { raws, dgrams, sockets, .. } = n;
    for id in raws.iter() {
        let Some(so) = sockets.get_mut(id) else { continue };
        if so.domain == Domain::Packet || so.proto != m.proto as u32 || (so.domain == Domain::Inet6) != m.src.is_v6() { continue; }
        if so.connected && so.remote.ip.unmap() != m.dst || !so.local.ip.is_unspecified() && so.local.ip.unmap() != m.src { continue; }
        let from = if so.hdrincl { 0 } else { m.head };
        tell(so, m, 0, &m.inner[from..]);
    }
    match m.proto {
        // UDP, and the pings of who has no rights
        17 | 1 | 58 => {
            let ping = m.proto != 17;
            let port = if ping { u16::from_be_bytes([p[4], p[5]]) } else { sport };
            for id in dgrams.iter() {
                let Some(so) = sockets.get_mut(id) else { continue };
                if so.local.port != port || matches!(so.proto, 1 | 58) != ping { continue; }
                if !so.local.ip.is_unspecified() && so.local.ip.unmap() != m.src { continue; }
                if so.connected && (so.remote.ip.unmap() != m.dst || !ping && so.remote.port != dport) { continue; }
                tell(so, m, if ping { 0 } else { dport }, &m.inner[if ping { m.head } else { m.head + 8 }..]);
            }
        }
        6 => {
            let (err, _) = meaning(m.src.is_v6(), m.ty, m.code);
            if err == EMSGSIZE { return; }
            let Some(id) = n.tcp.conn(&(sport, dport, m.src, m.dst)) else { return };
            // (a connection that is there goes on: the way may come back)
            if n.tcp.get(&id).map(|c| c.state) == Some(super::tcp::TcpState::SynSent) {
                super::tcp::drop_conn(n, id, err);
                n.tcp.remove(&id);
            }
        }
        _ => {}
    }
}

/// recvmsg(MSG_ERRQUEUE).
pub fn recv(s: &SocketRef, buf: &mut [u8], flags: u32) -> Result<RecvResult, i64> {
    s.with(|n| {
        let so = n.sockets.get_mut(&s.id).ok_or(-9i64)?;
        let v6 = so.domain == Domain::Inet6;
        let Some(t) = (if flags & MSG_PEEK != 0 { so.errs.front().cloned() } else { so.errs.pop_front() }) else { return Err(EAGAIN) };
        // (the error of the socket is that of the next one)
        if flags & MSG_PEEK == 0 && so.stype != SOCK_STREAM && so.state != SoState::Closed { so.error = so.errs.front().map_or(0, |t| t.err); }
        let k = t.data.len().min(buf.len());
        buf[..k].copy_from_slice(&t.data[..k]);
        // struct sock_extended_err, and the address of who complained
        let six = t.to.ip.is_v6();
        let mut b = Vec::with_capacity(44);
        b.extend_from_slice(&((-t.err) as u32).to_le_bytes());
        b.extend_from_slice(&[match t.who { None => 1, Some(_) if six => 3, Some(_) => 2 }, t.ty, t.code, 0]);
        b.extend_from_slice(&t.info.to_le_bytes());
        b.extend_from_slice(&[0; 4]);
        match t.who {
            Some(ip) => b.extend_from_slice(&addr::encode_sockaddr(&SockAddr { ip, port: 0 }, v6)),
            None => b.resize(16 + if v6 { 28 } else { 16 }, 0),
        }
        let mut more = alloc::vec![(if v6 { 41 } else { 0 }, if v6 { 25 } else { 11 }, b)];
        more.extend(super::socket::stamp(so, t.at));
        let _ = t.idx;
        Ok(RecvResult { n: if flags & MSG_TRUNC != 0 { t.data.len() } else { k } as i64, from: Some(addr::encode_sockaddr(&t.to, v6)), fds: Vec::new(), truncated: k < t.data.len(), pktinfo: None,
            hops: (so.tell_ttl && t.who.is_some()).then_some((six, t.ttl)), cred: None, more })
    })
}
