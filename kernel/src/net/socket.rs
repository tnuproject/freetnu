//! The socket layer (uipc_socket / in_pcb): protocol independent socket
//! state, blocking/non-blocking semantics, socket options and the glue to
//! TCP, UDP, raw IP, ICMP "ping" sockets, AF_PACKET and AF_UNIX.
use super::addr::{self, IpAddr, SockAddr, AF_INET, AF_INET6, AF_PACKET, AF_UNIX};
use super::{tcp, udp, NetState};
use crate::fs::file::{FileRef, Io, POLLERR, POLLHUP, POLLIN, POLLOUT, POLLRDHUP};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

pub const SOCK_STREAM: u32 = 1;
pub const SOCK_DGRAM: u32 = 2;
pub const SOCK_RAW: u32 = 3;
pub const SOCK_SEQPACKET: u32 = 5;
pub const SOCK_NONBLOCK: u32 = 0o4000;
pub const SOCK_CLOEXEC: u32 = 0o2000000;

pub const EAGAIN: i64 = -11;
pub const EINVAL: i64 = -22;
pub const ENOTCONN: i64 = -107;
pub const EISCONN: i64 = -106;
pub const EADDRINUSE: i64 = -98;
pub const EADDRNOTAVAIL: i64 = -99;
pub const EOPNOTSUPP: i64 = -95;
pub const EINPROGRESS: i64 = -115;
pub const EALREADY: i64 = -114;
pub const EDESTADDRREQ: i64 = -89;
pub const EAFNOSUPPORT: i64 = -97;
pub const EPROTONOSUPPORT: i64 = -93;
pub const ENOPROTOOPT: i64 = -92;
pub const EACCES: i64 = -13;
pub const ENOENT: i64 = -2;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Domain { Inet, Inet6, Unix, Packet, Netlink }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SoState { Idle, Listening, Connecting, Connected, Closed }

pub struct Datagram { pub from: SockAddr, pub data: Vec<u8>, pub fds: Vec<FileRef>, pub ifindex: u32, pub dst: IpAddr }

pub struct Socket {
    pub domain: Domain,
    pub stype: u32,
    pub proto: u32,
    pub state: SoState,
    pub local: SockAddr,
    pub remote: SockAddr,
    pub bound: bool,
    pub connected: bool,
    pub error: i64,
    pub refs: usize,
    pub uid: u32, pub pid: u32, pub gid: u32,
    pub rq: VecDeque<Datagram>,
    pub rq_bytes: usize,
    pub rcvbuf: usize,
    pub sndbuf: usize,
    pub accept_q: VecDeque<usize>,
    pub backlog: usize,
    pub listen_parent: Option<usize>,
    pub reuseaddr: bool,
    pub broadcast: bool,
    pub bind_dev: u32,
    pub v6only: bool,
    pub nodelay: bool,
    pub keepalive: bool,
    pub ttl: u8,
    pub hdrincl: bool,
    pub shut_rd: bool,
    pub shut_wr: bool,
    pub pending_connect: bool,
    pub rcvtimeo: u64,
    pub sndtimeo: u64,
    pub linger: Option<u32>,
    pub pktinfo: bool,
    // AF_UNIX
    pub unix_path: Option<String>,
    pub peer: Option<usize>,
    pub stream: VecDeque<u8>,
    /// Descriptors under way in `stream`, with where their message starts and
    /// ends, counted like `stream_read`: all bytes ever read from it.
    pub unix_fds: VecDeque<(u64, u64, Vec<FileRef>)>,
    pub stream_read: u64,
    pub peer_cred: (u32, u32, u32),
    pub peer_closed: bool,
    // AF_PACKET
    pub pkt_proto: u16,
    pub pkt_ifindex: u32,
    // AF_NETLINK
    pub nl_reply: VecDeque<Vec<u8>>,
}

impl NetState {
    pub fn new_socket(&mut self, domain: Domain, stype: u32, proto: u32, uid: u32) -> usize {
        let id = self.next_sock;
        self.next_sock += 1;
        let local = if domain == Domain::Inet6 { SockAddr::any6() } else { SockAddr::any4() };
        self.sockets.insert(id, Socket {
            domain, stype, proto, state: SoState::Idle, local, remote: local, bound: false, connected: false, error: 0, refs: 0,
            uid, pid: 0, gid: 0, rq: VecDeque::new(), rq_bytes: 0, rcvbuf: 212_992, sndbuf: 212_992, accept_q: VecDeque::new(), backlog: 0,
            listen_parent: None, reuseaddr: false, broadcast: false, bind_dev: 0, v6only: false, nodelay: false, keepalive: false, ttl: 0,
            hdrincl: false, shut_rd: false, shut_wr: false, pending_connect: false, rcvtimeo: 0, sndtimeo: 0, linger: None, pktinfo: false,
            unix_path: None, peer: None, stream: VecDeque::new(), unix_fds: VecDeque::new(), stream_read: 0, peer_cred: (0, 0, 0), peer_closed: false,
            pkt_proto: 0, pkt_ifindex: 0, nl_reply: VecDeque::new(),
        });
        id
    }
}

/// Handle stored in the open file: the socket id.
pub struct SockHandle { pub id: usize }
pub type SocketRef = Arc<SockHandle>;

pub struct Creds { pub uid: u32, pub gid: u32, pub pid: u32 }

pub fn create(domain: u16, stype: u32, proto: u32, c: &Creds) -> Result<SocketRef, i64> {
    let t = stype & 0xf;
    let d = match domain {
        AF_INET => Domain::Inet,
        AF_INET6 => Domain::Inet6,
        AF_UNIX => Domain::Unix,
        AF_PACKET => Domain::Packet,
        super::addr::AF_NETLINK => Domain::Netlink,
        _ => return Err(EAFNOSUPPORT),
    };
    match (d, t) {
        (Domain::Inet | Domain::Inet6, SOCK_STREAM) if proto == 0 || proto == 6 => {}
        (Domain::Inet | Domain::Inet6, SOCK_DGRAM) if proto == 0 || proto == 17 || proto == 1 || proto == 58 => {}
        (Domain::Inet | Domain::Inet6, SOCK_RAW) => { if !crate::proc::cred::capable(crate::proc::cred::CAP_NET_RAW) { return Err(-1); } }
        (Domain::Unix, SOCK_STREAM | SOCK_DGRAM | SOCK_SEQPACKET) => {}
        (Domain::Packet, SOCK_RAW | SOCK_DGRAM) => { if !crate::proc::cred::capable(crate::proc::cred::CAP_NET_RAW) { return Err(-1); } }
        (Domain::Netlink, SOCK_RAW | SOCK_DGRAM) => {}
        _ => return Err(EPROTONOSUPPORT),
    }
    let id = super::with(|n| {
        let id = n.new_socket(d, t, if t == SOCK_STREAM && proto == 0 && d != Domain::Unix { 6 } else { proto }, c.uid);
        let so = n.sockets.get_mut(&id).unwrap();
        so.refs = 1; so.pid = c.pid; so.gid = c.gid;
        if d == Domain::Packet { so.pkt_proto = (proto as u16).swap_bytes(); }
        id
    });
    Ok(Arc::new(SockHandle { id }))
}

/// Last reference to the open file went away.
pub fn release(s: &SocketRef) {
    let leftovers = {
        let mut g = super::NET.lock();
        let Some(n) = g.as_mut() else { return };
        let r = close(n, s.id);
        n.drain_loopback();
        r
    };
    drop_files(leftovers);
}

/// Drop descriptors that were on their way through a socket. One can be a
/// socket with more in it, and so on for as long as a user likes: the
/// outermost call drops them all, from a list.
pub fn drop_files(files: Vec<FileRef>) {
    static LEFT: Mutex<Vec<FileRef>> = Mutex::new(Vec::new());
    static BUSY: AtomicBool = AtomicBool::new(false);
    if files.is_empty() { return; }
    LEFT.lock().extend(files);
    if BUSY.swap(true, Ordering::Relaxed) { return; }
    loop {
        let next = LEFT.lock().pop(); // (unlocked before it is dropped)
        if next.is_none() { break; }
    }
    BUSY.store(false, Ordering::Relaxed);
}

fn close(n: &mut NetState, id: usize) -> Vec<FileRef> {
    let mut out = Vec::new();
    let Some(so) = n.sockets.get_mut(&id) else { return out };
    so.refs = so.refs.saturating_sub(1);
    if so.refs > 0 { return out; }
    let domain = so.domain;
    let stype = so.stype;
    for d in so.rq.drain(..) { out.extend(d.fds); }
    for v in so.unix_fds.drain(..) { out.extend(v.2); }
    let accept: Vec<usize> = so.accept_q.drain(..).collect();
    match domain {
        Domain::Unix => { super::unix::close(n, id); }
        Domain::Inet | Domain::Inet6 if stype == SOCK_STREAM => {
            // abort embryonic and unaccepted connections of a listener
            let embryos: Vec<usize> = n.tcp.iter().filter(|(_, c)| c.listener == Some(id)).map(|(k, _)| *k).collect();
            for c in accept.into_iter().chain(embryos) { tcp::abort(n, c); n.sockets.remove(&c); }
            if n.tcp.contains_key(&id) { tcp::close(n, id); }
        }
        _ => {}
    }
    n.sockets.remove(&id);
    out
}

fn want_v6(so: &Socket) -> bool { so.domain == Domain::Inet6 }

// ------------------------------------------------------------ bind/connect

pub fn bind(s: &SocketRef, sa: &[u8], uid: u32) -> i64 {
    let fam = if sa.len() >= 2 { u16::from_le_bytes([sa[0], sa[1]]) } else { return EINVAL };
    super::with(|n| {
        let Some(so) = n.sockets.get(&s.id) else { return -9 };
        match so.domain {
            Domain::Unix => return super::unix::bind(n, s.id, sa),
            Domain::Packet => {
                if sa.len() < 12 { return EINVAL; }
                let proto = u16::from_be_bytes([sa[2], sa[3]]);
                let ifi = i32::from_le_bytes([sa[4], sa[5], sa[6], sa[7]]) as u32;
                let so = n.sockets.get_mut(&s.id).unwrap();
                if proto != 0 { so.pkt_proto = proto; }
                so.pkt_ifindex = ifi;
                so.bound = true;
                return 0;
            }
            Domain::Netlink => { let so = n.sockets.get_mut(&s.id).unwrap(); so.bound = true; return 0; }
            _ => {}
        }
        if so.bound { return EINVAL; }
        let expect = if so.domain == Domain::Inet { AF_INET } else { AF_INET6 };
        if fam != expect && !(so.domain == Domain::Inet6 && fam == AF_INET) { return EAFNOSUPPORT; }
        let mut a = match addr::parse_sockaddr(sa) { Ok(a) => a, Err(e) => return e };
        let ip = a.ip.unmap();
        if !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast() && !n.is_local(&ip) && !ip.is_loopback() { return EADDRNOTAVAIL; }
        if a.port != 0 && a.port < 1024 && uid != 0 { return EACCES; }
        let (stype, reuse) = (so.stype, so.reuseaddr);
        if a.port == 0 { a.port = n.alloc_port(); }
        else {
            let clash = n.sockets.iter().any(|(id, o)| *id != s.id && o.bound && o.local.port == a.port && o.stype == stype
                && matches!(o.domain, Domain::Inet | Domain::Inet6)
                && (o.local.ip.unmap() == ip || o.local.ip.is_unspecified() || ip.is_unspecified())
                && !(reuse && o.reuseaddr) && o.state != SoState::Closed
                && !(stype == SOCK_STREAM && n.tcp.get(id).map(|c| c.state == tcp::TcpState::TimeWait).unwrap_or(false) && reuse));
            if clash { return EADDRINUSE; }
        }
        let so = n.sockets.get_mut(&s.id).unwrap();
        if so.stype == SOCK_RAW || so.proto == 1 || so.proto == 58 && so.stype == SOCK_DGRAM { }
        so.local = a;
        so.bound = true;
        0
    })
}

fn autobind(n: &mut NetState, id: usize) {
    let port = n.alloc_port();
    if let Some(so) = n.sockets.get_mut(&id) {
        if !so.bound { so.local.port = port; so.bound = true; }
    }
}

pub fn connect(s: &SocketRef, sa: &[u8], nonblock: bool) -> Io {
    let r = super::with(|n| -> Result<Option<i64>, i64> {
        let Some(so) = n.sockets.get(&s.id) else { return Err(-9) };
        match so.domain {
            Domain::Unix => return super::unix::connect(n, s.id, sa).map(Some),
            Domain::Packet | Domain::Netlink => return Err(EOPNOTSUPP),
            _ => {}
        }
        let stype = so.stype;
        if stype == SOCK_STREAM {
            match so.state {
                SoState::Connected => { let pc = so.pending_connect; n.sockets.get_mut(&s.id).unwrap().pending_connect = false; return if pc { Ok(Some(0)) } else { Err(EISCONN) }; }
                SoState::Connecting => { return if nonblock { Err(EALREADY) } else { Ok(None) }; }
                SoState::Closed if so.error != 0 => { let e = so.error; let so = n.sockets.get_mut(&s.id).unwrap(); so.error = 0; so.pending_connect = false; return Err(e); }
                SoState::Listening => return Err(EISCONN),
                _ => {}
            }
        }
        let mut dst = addr::parse_sockaddr(sa)?;
        if sa.len() >= 2 && u16::from_le_bytes([sa[0], sa[1]]) == 0 {
            // AF_UNSPEC: dissolve the association (UDP)
            let so = n.sockets.get_mut(&s.id).unwrap();
            so.connected = false;
            return Ok(Some(0));
        }
        if so.domain == Domain::Inet && dst.ip.is_v6() { return Err(EAFNOSUPPORT); }
        let dip = dst.ip.unmap();
        if dip.is_unspecified() { dst.ip = if dip.is_v6() { IpAddr::V6(addr::LOOPBACK6) } else { IpAddr::V4([127, 0, 0, 1]) }; }
        let dip = dst.ip.unmap();
        // choose the local address now (in_pcbconnect)
        let bind_dev = so.bind_dev;
        let src = match dip {
            IpAddr::V4(d) => IpAddr::V4(super::ip::source_for(n, &d, bind_dev).ok_or(super::ip::ENETUNREACH)?),
            IpAddr::V6(d) => IpAddr::V6(super::ip6::source_for(n, &d, bind_dev).ok_or(super::ip::ENETUNREACH)?),
        };
        if matches!(dip, IpAddr::V4(d) if d != [255; 4] && d[0] & 0xf0 != 0xe0) {
            if super::ip::route(n, match &dip { IpAddr::V4(d) => d, _ => unreachable!() }, bind_dev).is_err() { return Err(super::ip::ENETUNREACH); }
        }
        autobind(n, s.id);
        let so = n.sockets.get_mut(&s.id).unwrap();
        let v6 = want_v6(so);
        if so.local.ip.unmap().is_unspecified() { so.local.ip = if v6 { src.mapped() } else { src }; }
        so.remote = SockAddr { ip: if v6 { dip.mapped() } else { dip }, port: dst.port };
        so.connected = true;
        if stype != SOCK_STREAM { so.state = SoState::Connected; return Ok(Some(0)); }
        so.state = SoState::Connecting;
        so.pending_connect = !nonblock;
        let (l, nd) = (SockAddr { ip: so.local.ip.unmap(), port: so.local.port }, so.nodelay);
        tcp::connect(n, s.id, l, SockAddr { ip: dip, port: dst.port }, bind_dev, nd);
        if nonblock { Err(EINPROGRESS) } else { Ok(None) }
    });
    match r {
        Ok(Some(v)) => Io::Done(v),
        Ok(None) => Io::Block(crate::proc::Block::Files(Vec::new(), 0)), // replaced by caller with the file
        Err(e) => Io::Done(e),
    }
}

pub fn listen(s: &SocketRef, backlog: i32) -> i64 {
    super::with(|n| {
        let Some(so) = n.sockets.get(&s.id) else { return -9 };
        match so.domain {
            Domain::Unix => return super::unix::listen(n, s.id, backlog),
            Domain::Inet | Domain::Inet6 if so.stype == SOCK_STREAM => {}
            _ => return EOPNOTSUPP,
        }
        if so.state == SoState::Connected || so.state == SoState::Connecting { return EINVAL; }
        autobind(n, s.id);
        let so = n.sockets.get_mut(&s.id).unwrap();
        so.backlog = (backlog.max(1) as usize).min(4096);
        if so.state == SoState::Listening { return 0; }
        so.state = SoState::Listening;
        let l = SockAddr { ip: so.local.ip.unmap(), port: so.local.port };
        let nd = so.nodelay;
        tcp::listen(n, s.id, l);
        if let Some(cb) = n.tcp.get_mut(&s.id) { cb.nodelay = nd; }
        0
    })
}

/// Returns the new socket id and the peer address.
pub fn accept(s: &SocketRef) -> Result<Option<(SocketRef, Vec<u8>)>, i64> {
    super::with(|n| {
        let Some(so) = n.sockets.get_mut(&s.id) else { return Err(-9) };
        if so.state != SoState::Listening { return Err(EINVAL); }
        let Some(cid) = so.accept_q.pop_front() else { return Ok(None) };
        let unix = so.domain == Domain::Unix;
        let v6 = so.domain == Domain::Inet6;
        let c = n.sockets.get_mut(&cid).ok_or(-103i64)?;
        c.refs = 1;
        c.listen_parent = None;
        if let Some(cb) = n.tcp.get_mut(&cid) { cb.listener = None; }
        let c = n.sockets.get(&cid).unwrap();
        let peer = if unix { super::unix::sockaddr(c.peer.and_then(|p| n.sockets.get(&p)).and_then(|p| p.unix_path.clone())) } else { addr::encode_sockaddr(&c.remote, v6) };
        Ok(Some((Arc::new(SockHandle { id: cid }), peer)))
    })
}

pub fn shutdown(s: &SocketRef, how: u32) -> i64 {
    super::with(|n| {
        let Some(so) = n.sockets.get_mut(&s.id) else { return -9 };
        if how == 0 || how == 2 { so.shut_rd = true; }
        if how == 1 || how == 2 { so.shut_wr = true; }
        let (domain, stype, connected) = (so.domain, so.stype, so.connected || so.state == SoState::Connected);
        if !connected && stype == SOCK_STREAM { return ENOTCONN; }
        if how >= 1 {
            match domain {
                Domain::Unix => super::unix::shutdown_write(n, s.id),
                Domain::Inet | Domain::Inet6 if stype == SOCK_STREAM => tcp::shutdown_write(n, s.id),
                _ => {}
            }
        }
        0
    })
}

pub fn sockname(s: &SocketRef, peer: bool) -> Result<Vec<u8>, i64> {
    super::with(|n| {
        let so = n.sockets.get(&s.id).ok_or(-9i64)?;
        match so.domain {
            Domain::Unix => {
                if peer {
                    let p = so.peer.ok_or(ENOTCONN)?;
                    Ok(super::unix::sockaddr(n.sockets.get(&p).and_then(|p| p.unix_path.clone())))
                } else { Ok(super::unix::sockaddr(so.unix_path.clone())) }
            }
            Domain::Netlink => { let mut b = alloc::vec![0u8; 12]; b[0] = 16; b[4..8].copy_from_slice(&so.pid.to_le_bytes()); Ok(b) }
            Domain::Packet => { let mut b = alloc::vec![0u8; 20]; b[0] = 17; b[2..4].copy_from_slice(&so.pkt_proto.to_be_bytes()); b[4..8].copy_from_slice(&so.pkt_ifindex.to_le_bytes()); Ok(b) }
            _ => {
                if peer && !so.connected { return Err(ENOTCONN); }
                Ok(addr::encode_sockaddr(if peer { &so.remote } else { &so.local }, want_v6(so)))
            }
        }
    })
}

// ------------------------------------------------------------ data transfer

pub const MSG_OOB: u32 = 1;
pub const MSG_PEEK: u32 = 2;
pub const MSG_DONTWAIT: u32 = 0x40;
pub const MSG_CTRUNC: u32 = 8;
pub const MSG_TRUNC: u32 = 0x20;
pub const MSG_WAITALL: u32 = 0x100;
pub const MSG_NOSIGNAL: u32 = 0x4000;

pub struct RecvResult { pub n: i64, pub from: Option<Vec<u8>>, pub fds: Vec<FileRef>, pub truncated: bool, pub pktinfo: Option<(u32, IpAddr)> }

/// recvfrom/recvmsg core. Io::Block means "would block" for blocking sockets.
pub fn recv(s: &SocketRef, f: &FileRef, buf: &mut [u8], flags: u32, nonblock: bool) -> Result<RecvResult, Io> {
    let block = |f: &FileRef| Err(Io::Block(crate::proc::Block::Files(alloc::vec![(f.clone(), POLLIN)], 0)));
    let res = super::with(|n| -> Result<RecvResult, i64> {
        let Some(so) = n.sockets.get_mut(&s.id) else { return Err(-9) };
        let peek = flags & MSG_PEEK != 0;
        match so.domain {
            Domain::Unix => return super::unix::recv(n, s.id, buf, flags),
            Domain::Netlink => {
                let Some(msg) = (if peek { so.nl_reply.front().cloned() } else { so.nl_reply.pop_front() }) else { return Err(EAGAIN) };
                let k = msg.len().min(buf.len());
                buf[..k].copy_from_slice(&msg[..k]);
                let mut from = alloc::vec![0u8; 12]; from[0] = 16;
                return Ok(RecvResult { n: if flags & MSG_TRUNC != 0 { msg.len() as i64 } else { k as i64 }, from: Some(from), fds: Vec::new(), truncated: k < msg.len(), pktinfo: None });
            }
            _ => {}
        }
        if so.stype == SOCK_STREAM {
            if so.state == SoState::Listening { return Err(EINVAL); }
            if so.shut_rd { return Ok(RecvResult { n: 0, from: None, fds: Vec::new(), truncated: false, pktinfo: None }); }
            if !n.tcp.contains_key(&s.id) {
                let e = so.error; so.error = 0;
                if so.state == SoState::Idle { return Err(ENOTCONN); }
                return if e != 0 { Err(e) } else { Ok(RecvResult { n: 0, from: None, fds: Vec::new(), truncated: false, pktinfo: None }) };
            }
            let r = tcp::recv(n, s.id, buf, peek);
            if r == EAGAIN { return Err(EAGAIN); }
            if r < 0 { if let Some(cb) = n.tcp.get_mut(&s.id) { if cb.error == r { cb.error = 0; } } if let Some(so) = n.sockets.get_mut(&s.id) { so.error = 0; } return Err(r); }
            return Ok(RecvResult { n: r, from: None, fds: Vec::new(), truncated: false, pktinfo: None });
        }
        // datagram sockets
        if so.error != 0 { let e = so.error; so.error = 0; return Err(e); }
        let v6 = want_v6(so);
        let is_pkt = so.domain == Domain::Packet;
        let Some(d) = (if peek { None } else { so.rq.pop_front() }).or_else(|| if peek { so.rq.front().map(|d| Datagram { from: d.from, data: d.data.clone(), fds: Vec::new(), ifindex: d.ifindex, dst: d.dst }) } else { None }) else {
            return Err(EAGAIN);
        };
        if !peek { so.rq_bytes = so.rq_bytes.saturating_sub(d.data.len()); }
        let k = d.data.len().min(buf.len());
        buf[..k].copy_from_slice(&d.data[..k]);
        let from = if is_pkt {
            let mut b = alloc::vec![0u8; 20];
            b[0..2].copy_from_slice(&AF_PACKET.to_le_bytes());
            b[2..4].copy_from_slice(&d.from.port.to_be_bytes());
            b[4..8].copy_from_slice(&d.ifindex.to_le_bytes());
            b[10] = 6;
            if let IpAddr::V6(m) = d.from.ip { b[12..18].copy_from_slice(&m[..6]); }
            b
        } else { addr::encode_sockaddr(&d.from, v6) };
        let n_ret = if flags & MSG_TRUNC != 0 { d.data.len() } else { k };
        Ok(RecvResult { n: n_ret as i64, from: Some(from), fds: d.fds, truncated: k < d.data.len(), pktinfo: Some((d.ifindex, d.dst)) })
    });
    // edge-triggered epoll: data was taken, or there was none left
    let took = match &res { Ok(r) => flags & MSG_PEEK == 0 && (r.n != 0 || r.from.is_some()), Err(_) => true };
    if took { f.lock().rd_seq += 1; }
    match res {
        Ok(r) => Ok(r),
        Err(EAGAIN) if !nonblock && flags & MSG_DONTWAIT == 0 => block(f),
        Err(e) => Err(Io::Done(e)),
    }
}

/// sendto/sendmsg core.
pub fn send(s: &SocketRef, f: &FileRef, data: &[u8], to: Option<&[u8]>, flags: u32, nonblock: bool, fds: Vec<FileRef>) -> Io {
    let res = super::with(|n| -> Result<i64, i64> {
        let Some(so) = n.sockets.get(&s.id) else { return Err(-9) };
        match so.domain {
            Domain::Unix => return super::unix::send(n, s.id, data, to, fds),
            Domain::Packet => return packet_send(n, s.id, data, to),
            Domain::Netlink => return super::netlink_request(n, s.id, data),
            _ => {}
        }
        if so.shut_wr { return Err(tcp::EPIPE); }
        if so.stype == SOCK_STREAM {
            if so.state == SoState::Connecting { return Err(EAGAIN); }
            if !n.tcp.contains_key(&s.id) { return Err(if so.state == SoState::Idle { ENOTCONN } else { tcp::EPIPE }); }
            let r = tcp::send(n, s.id, data);
            return if r < 0 { Err(r) } else { Ok(r) };
        }
        let dst = match to {
            Some(t) if t.len() >= 2 => addr::parse_sockaddr(t)?,
            _ => { if !so.connected { return Err(EDESTADDRREQ); } so.remote }
        };
        if so.domain == Domain::Inet && dst.ip.is_v6() { return Err(EAFNOSUPPORT); }
        let dip = dst.ip.unmap();
        if dip.is_broadcast() && !so.broadcast { return Err(EACCES); }
        let (stype, proto, ttl, dev, hdrincl) = (so.stype, so.proto, so.ttl, so.bind_dev, so.hdrincl);
        if stype == SOCK_RAW || (stype == SOCK_DGRAM && (proto == 1 || proto == 58)) {
            return raw_send(n, s.id, dip, data, stype, proto, ttl, dev, hdrincl);
        }
        autobind(n, s.id);
        let so = n.sockets.get(&s.id).unwrap();
        let local = so.local;
        udp::output(n, &local, &SockAddr { ip: dip, port: dst.port }, data, ttl, dev).map(|k| k as i64)
    });
    if !matches!(res, Ok(v) if v == data.len() as i64) { f.lock().wr_seq += 1; }
    match res {
        Ok(v) => Io::Done(v),
        Err(EAGAIN) if !nonblock && flags & MSG_DONTWAIT == 0 => Io::Block(crate::proc::Block::Files(alloc::vec![(f.clone(), POLLOUT)], 0)),
        Err(e) => Io::Done(e),
    }
}

pub fn read(s: &SocketRef, f: &FileRef, buf: &mut [u8], oflags: u32) -> Io {
    match recv(s, f, buf, 0, oflags & crate::fs::file::O_NONBLOCK != 0) {
        Ok(r) => { drop(r.fds); Io::Done(r.n) }
        Err(io) => io,
    }
}

pub fn write(s: &SocketRef, f: &FileRef, data: &[u8], oflags: u32) -> Io {
    send(s, f, data, None, 0, oflags & crate::fs::file::O_NONBLOCK != 0, Vec::new())
}

pub fn poll(s: &SocketRef) -> u16 {
    let g = super::NET.lock();
    let Some(n) = g.as_ref() else { return POLLERR };
    let Some(so) = n.sockets.get(&s.id) else { return POLLHUP };
    let mut r = 0;
    if so.error != 0 { r |= POLLERR; }
    match so.domain {
        Domain::Unix => return super::unix::poll(n, s.id),
        Domain::Netlink => return POLLOUT | if so.nl_reply.is_empty() { 0 } else { POLLIN },
        _ => {}
    }
    if so.stype == SOCK_STREAM {
        match so.state {
            SoState::Listening => { if !so.accept_q.is_empty() { r |= POLLIN; } }
            SoState::Connecting => {}
            SoState::Idle => r |= POLLOUT | POLLHUP,
            SoState::Closed => r |= POLLIN | POLLHUP | POLLOUT,
            SoState::Connected => {
                match n.tcp.get(&s.id) {
                    Some(cb) => {
                        if !cb.rcvbuf.is_empty() || cb.rcv_fin { r |= POLLIN; }
                        if cb.rcv_fin { r |= POLLRDHUP; }
                        if cb.error != 0 { r |= POLLERR | POLLHUP | POLLIN; }
                        if cb.state == tcp::TcpState::Closed { r |= POLLHUP | POLLIN; }
                        if cb.sndbuf.len() < cb.sndcap / 2 + 1 && !cb.fin_pending { r |= POLLOUT; }
                    }
                    None => r |= POLLIN | POLLHUP,
                }
            }
        }
        if so.shut_rd { r |= POLLIN; }
    } else {
        if !so.rq.is_empty() { r |= POLLIN; }
        r |= POLLOUT;
    }
    r
}

/// What changes when something arrives or the connection changes state, for
/// edge-triggered epoll (reader, writer).
pub fn edge(s: &SocketRef) -> (u64, u64) {
    use crate::fs::epoll::fold;
    let g = super::NET.lock();
    let Some(so) = g.as_ref().and_then(|n| n.sockets.get(&s.id)) else { return (0, 0) };
    let state = so.state as u64;
    let (len, fin, err, ts) = match g.as_ref().and_then(|n| n.tcp.get(&s.id)) {
        Some(cb) => (cb.rcvbuf.len() as u64, cb.rcv_fin as u64, cb.error as u64, cb.state as u64),
        None => (0, 0, 0, u64::MAX),
    };
    let gone = (so.domain == Domain::Unix && so.peer.is_none()) as u64;
    (fold(&[so.stream.len() as u64, so.rq.len() as u64, so.accept_q.len() as u64, so.nl_reply.len() as u64, so.peer_closed as u64,
            so.shut_rd as u64, so.error as u64, state, gone, len, fin, err, ts]),
     fold(&[so.error as u64, state, gone, err, (ts == u64::MAX) as u64]))
}

/// FIONREAD / SIOCINQ
pub fn pending_bytes(s: &SocketRef) -> usize {
    let g = super::NET.lock();
    let Some(n) = g.as_ref() else { return 0 };
    let Some(so) = n.sockets.get(&s.id) else { return 0 };
    if so.domain == Domain::Unix { return if so.stype == SOCK_STREAM { so.stream.len() } else { so.rq.front().map(|d| d.data.len()).unwrap_or(0) }; }
    if so.stype == SOCK_STREAM { n.tcp.get(&s.id).map(|c| c.rcvbuf.len()).unwrap_or(0) } else { so.rq.front().map(|d| d.data.len()).unwrap_or(0) }
}

pub fn set_nonblock_hint(_s: &SocketRef) {}

// ------------------------------------------------------------ options

pub fn setsockopt(s: &SocketRef, level: i32, opt: i32, v: &[u8]) -> i64 {
    let iv = if v.len() >= 4 { i32::from_le_bytes([v[0], v[1], v[2], v[3]]) } else if v.len() == 1 { v[0] as i32 } else { 0 };
    super::with(|n| {
        let dev_idx = if level == 1 && opt == 25 {
            let name = core::str::from_utf8(v).unwrap_or("").trim_end_matches('\0');
            if name.is_empty() { Some(0) } else { n.ifindex(name) }
        } else { Some(0) };
        let Some(so) = n.sockets.get_mut(&s.id) else { return -9 };
        match (level, opt) {
            (1, 2) => so.reuseaddr = iv != 0,
            (1, 15) => so.reuseaddr = iv != 0, // SO_REUSEPORT
            (1, 6) => so.broadcast = iv != 0,
            (1, 7) => so.sndbuf = (iv.max(4096) as usize).min(4 << 20),
            (1, 8) => {
                so.rcvbuf = (iv.max(4096) as usize).min(4 << 20) * 2;
                let rb = so.rcvbuf;
                if let Some(cb) = n.tcp.get_mut(&s.id) { if cb.state == tcp::TcpState::Closed || cb.state == tcp::TcpState::Listen { cb.rcvcap = rb.max(65536); } }
            }
            (1, 9) => { so.keepalive = iv != 0; tcp::set_keepalive(n, s.id, iv != 0); }
            (1, 13) => { so.linger = if iv != 0 && v.len() >= 8 { Some(u32::from_le_bytes([v[4], v[5], v[6], v[7]])) } else { None }; }
            (1, 20) | (1, 21) => {
                let ms = if v.len() >= 16 { u64::from_le_bytes(v[0..8].try_into().unwrap()) * 1000 + u64::from_le_bytes(v[8..16].try_into().unwrap()) / 1000 } else { 0 };
                if opt == 20 { so.rcvtimeo = ms; } else { so.sndtimeo = ms; }
            }
            (1, 25) => { match dev_idx { Some(i) => so.bind_dev = i, None => return -19 } }
            (1, _) => {}
            (6, 1) => { so.nodelay = iv != 0; if let Some(cb) = n.tcp.get_mut(&s.id) { cb.nodelay = iv != 0; } }
            (6, _) => {}
            (0, 2) => so.ttl = iv.clamp(0, 255) as u8,
            (0, 3) => so.hdrincl = iv != 0,
            (0, 8) => so.pktinfo = iv != 0,
            (0, _) => {}
            (41, 26) => so.v6only = iv != 0,
            (41, 16) | (41, 18) => so.ttl = iv.clamp(0, 255) as u8,
            (41, 49) => so.pktinfo = iv != 0,
            (41, _) => {}
            (58, _) | (255, _) | (263, _) | (270, _) => {}
            _ => return ENOPROTOOPT,
        }
        0
    })
}

pub fn getsockopt(s: &SocketRef, level: i32, opt: i32) -> Result<Vec<u8>, i64> {
    super::with(|n| {
        let so = n.sockets.get_mut(&s.id).ok_or(-9i64)?;
        let i = |v: i32| Ok(v.to_le_bytes().to_vec());
        match (level, opt) {
            (1, 3) => i(so.stype as i32),
            (1, 4) => {
                let mut e = so.error;
                so.error = 0;
                if e == 0 { if let Some(cb) = n.tcp.get_mut(&s.id) { if so.state != SoState::Connected { e = cb.error; } } }
                if e == 0 && so.state == SoState::Closed && so.stype == SOCK_STREAM && so.pending_connect { e = tcp::ECONNREFUSED; }
                i((-e) as i32)
            }
            (1, 2) | (1, 15) => i(so.reuseaddr as i32),
            (1, 6) => i(so.broadcast as i32),
            (1, 7) => i(so.sndbuf as i32),
            (1, 8) => i(so.rcvbuf as i32),
            (1, 9) => i(so.keepalive as i32),
            (1, 30) => i((so.state == SoState::Listening) as i32),
            (1, 38) => i(so.proto as i32),
            (1, 39) => i(match so.domain { Domain::Inet => 2, Domain::Inet6 => 10, Domain::Unix => 1, Domain::Packet => 17, Domain::Netlink => 16 }),
            (1, 17) => {
                let (p, u, g) = so.peer_cred;
                let (u, g) = crate::proc::cred::view_ids(u, g);
                let mut b = Vec::new();
                b.extend_from_slice(&p.to_le_bytes()); b.extend_from_slice(&u.to_le_bytes()); b.extend_from_slice(&g.to_le_bytes());
                Ok(b)
            }
            (1, 13) => { let mut b = alloc::vec![0u8; 8]; if let Some(l) = so.linger { b[0] = 1; b[4..8].copy_from_slice(&l.to_le_bytes()); } Ok(b) }
            (1, 20) | (1, 21) => Ok(alloc::vec![0u8; 16]),
            (6, 1) => i(so.nodelay as i32),
            (6, 2) => i(n.tcp.get(&s.id).map(|c| c.mss as i32).unwrap_or(536)),
            (6, 11) => {
                // TCP_INFO (only the state is filled in)
                let mut b = alloc::vec![0u8; 104];
                b[0] = n.tcp.get(&s.id).map(|c| c.state.linux_code()).unwrap_or(7);
                Ok(b)
            }
            (0, 2) => i(if so.ttl == 0 { 64 } else { so.ttl as i32 }),
            (41, 26) => i(so.v6only as i32),
            // IP_OPTIONS: none came. Not four zero bytes: sshd refuses connections
            // with IP options (they could be source routed)
            (0, 4) => Ok(Vec::new()),
            (0, _) | (41, _) | (6, _) => i(0),
            _ => Err(ENOPROTOOPT),
        }
    })
}

// ------------------------------------------------------------ raw / ping / packet

fn raw_send(n: &mut NetState, id: usize, dst: IpAddr, data: &[u8], stype: u32, proto: u32, ttl: u8, dev: u32, hdrincl: bool) -> Result<i64, i64> {
    let ping = stype == SOCK_DGRAM;
    let mut msg = data.to_vec();
    if ping {
        if msg.len() < 8 { return Err(EINVAL); }
        autobind(n, id);
        let port = n.sockets.get(&id).map(|s| s.local.port).unwrap_or(0);
        msg[4..6].copy_from_slice(&port.to_be_bytes());
    }
    match dst {
        IpAddr::V4(d) => {
            if hdrincl && stype == SOCK_RAW {
                if msg.len() < 20 { return Err(EINVAL); }
                let src: [u8; 4] = msg[12..16].try_into().unwrap();
                let p = msg[9];
                let hl = ((msg[0] & 0xf) as usize) * 4;
                super::ip::output(n, Some(src), d, p, &msg[hl..], super::ip::OutOpts { ttl: msg[8], ifindex: dev, ..Default::default() })?;
                return Ok(data.len() as i64);
            }
            if proto == 1 { msg[2] = 0; msg[3] = 0; let c = super::checksum(&msg); msg[2..4].copy_from_slice(&c.to_be_bytes()); }
            super::ip::output(n, None, d, proto as u8, &msg, super::ip::OutOpts { ttl, ifindex: dev, ..Default::default() })?;
        }
        IpAddr::V6(d) => {
            let src = super::ip6::source_for(n, &d, dev).ok_or(super::ip::ENETUNREACH)?;
            if proto == 58 {
                msg[2] = 0; msg[3] = 0;
                let c = super::pseudo_checksum(&IpAddr::V6(src), &IpAddr::V6(d), 58, &msg);
                msg[2..4].copy_from_slice(&c.to_be_bytes());
            }
            super::ip6::output(n, Some(src), d, proto as u8, &msg, super::ip6::OutOpts6 { hops: ttl, ifindex: dev })?;
        }
    }
    n.stats.icmp_out += 1;
    Ok(data.len() as i64)
}

/// Copy of every IP packet for SOCK_RAW sockets of that protocol.
pub fn raw_input(n: &mut NetState, src: &IpAddr, proto: u8, whole: &[u8], payload: &[u8]) {
    let v6 = src.is_v6();
    for so in n.sockets.values_mut() {
        if so.stype != SOCK_RAW || so.proto != proto as u32 { continue; }
        if (so.domain == Domain::Inet6) != v6 { continue; }
        let data = if v6 { payload.to_vec() } else { whole.to_vec() };
        if so.rq_bytes + data.len() > so.rcvbuf { continue; }
        so.rq_bytes += data.len();
        so.rq.push_back(Datagram { from: SockAddr { ip: *src, port: 0 }, data, fds: Vec::new(), ifindex: 0, dst: *src });
    }
}

/// ICMP echo reply for an unprivileged ping socket (id == local port).
pub fn ping_input(n: &mut NetState, src: &IpAddr, id: u16, msg: &[u8]) {
    let v6 = src.is_v6();
    for so in n.sockets.values_mut() {
        if so.stype != SOCK_DGRAM || so.local.port != id { continue; }
        if !((so.proto == 1 && !v6) || (so.proto == 58 && v6)) { continue; }
        so.rq_bytes += msg.len();
        so.rq.push_back(Datagram { from: SockAddr { ip: *src, port: 0 }, data: msg.to_vec(), fds: Vec::new(), ifindex: 0, dst: *src });
    }
}

pub fn ping_error(_n: &mut NetState, _src: &IpAddr, _msg: &[u8]) {}

/// ICMP error concerning one of our transport connections.
pub fn icmp_error(n: &mut NetState, proto: u8, dst: &IpAddr, sport: u16, dport: u16, err: i64, hard: bool) {
    match proto {
        17 => {
            for so in n.sockets.values_mut() {
                if so.stype == SOCK_DGRAM && so.connected && so.local.port == sport && so.remote.port == dport && so.remote.ip.unmap() == *dst {
                    so.error = err;
                }
            }
        }
        6 => {
            let ids: Vec<usize> = n.tcp.iter().filter(|(_, c)| c.local.port == sport && c.remote.port == dport && c.remote.ip.unmap() == *dst).map(|(k, _)| *k).collect();
            for id in ids {
                let st = n.tcp.get(&id).map(|c| c.state);
                if hard && st == Some(tcp::TcpState::SynSent) {
                    if let Some(cb) = n.tcp.get_mut(&id) { cb.state = tcp::TcpState::Closed; cb.error = err; }
                    if let Some(so) = n.sockets.get_mut(&id) { so.state = SoState::Closed; so.error = err; }
                    n.tcp.remove(&id);
                }
            }
        }
        _ => {}
    }
}

/// Deliver a link-layer frame to AF_PACKET sockets.
pub fn packet_input(n: &mut NetState, idx: u32, frame: &[u8], etype: u16) {
    if !n.sockets.values().any(|s| s.domain == Domain::Packet) { return; }
    let mut src6 = [0u8; 16];
    src6[..6].copy_from_slice(&frame[6..12]);
    for so in n.sockets.values_mut() {
        if so.domain != Domain::Packet { continue; }
        if so.pkt_proto != 0x0003 && so.pkt_proto != etype { continue; }
        if so.pkt_ifindex != 0 && so.pkt_ifindex != idx { continue; }
        let data = if so.stype == SOCK_RAW { frame.to_vec() } else { frame[14..].to_vec() };
        if so.rq_bytes + data.len() > so.rcvbuf { continue; }
        so.rq_bytes += data.len();
        so.rq.push_back(Datagram { from: SockAddr { ip: IpAddr::V6(src6), port: etype }, data, fds: Vec::new(), ifindex: idx, dst: IpAddr::V4([0; 4]) });
    }
}

fn packet_send(n: &mut NetState, id: usize, data: &[u8], to: Option<&[u8]>) -> Result<i64, i64> {
    let so = n.sockets.get(&id).ok_or(-9i64)?;
    let (mut idx, mut proto, stype) = (so.pkt_ifindex, so.pkt_proto, so.stype);
    let mut dmac = super::ether::BROADCAST;
    if let Some(t) = to {
        if t.len() >= 18 {
            proto = u16::from_be_bytes([t[2], t[3]]);
            idx = i32::from_le_bytes([t[4], t[5], t[6], t[7]]) as u32;
            dmac.copy_from_slice(&t[12..18]);
        }
    }
    if idx == 0 { return Err(-6); } // ENXIO
    if stype == SOCK_RAW { if n.if_output(idx, data) { Ok(data.len() as i64) } else { Err(-100) } }
    else if super::ether::output_raw(n, idx, dmac, proto, data) { Ok(data.len() as i64) } else { Err(-100) }
}
