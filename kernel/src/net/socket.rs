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

pub struct Datagram { pub from: SockAddr, pub data: Vec<u8>, pub fds: Vec<FileRef>, pub ifindex: u32, pub ttl: u8, pub dst: IpAddr, /// when it came (ns)
    pub at: u64,
    /// a local socket's: the name of the sender's, and who sent it
    pub unix: Option<(Option<String>, Cred)> }

/// Process, user and group (SCM_CREDENTIALS).
pub type Cred = (u32, u32, u32);

pub struct Socket {
    pub domain: Domain,
    pub stype: u32,
    pub proto: u32,
    pub state: SoState,
    pub local: SockAddr,
    pub remote: SockAddr,
    pub bound: bool,
    pub connected: bool,
    /// the local address was chosen by connect(), not by bind()
    pub picked: bool,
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
    pub reuseport: bool,
    pub broadcast: bool,
    pub bind_dev: u32,
    pub v6only: bool,
    pub nodelay: bool,
    /// what bind() was given: the address, the port
    pub own: (bool, bool),
    /// MSG_MORE, UDP_CORK: a datagram that is not complete
    pub cork: Option<(SockAddr, Vec<u8>)>,
    /// options that change nothing here but can be read again: level, number, value
    pub kept: Vec<(i32, i32, i32)>,
    pub keepalive: bool,
    pub keep: tcp::Keep,
    /// receive and send buffer sizes set by the program for TCP (0: default)
    pub tcp_bufs: (usize, usize),
    pub ttl: u8,
    pub hdrincl: bool,
    pub shut_rd: bool,
    pub shut_wr: bool,
    pub pending_connect: bool,
    pub rcvtimeo: u64,
    pub sndtimeo: u64,
    pub linger: Option<u32>,
    pub pktinfo: bool,
    /// IP_RECVTTL, IPV6_RECVHOPLIMIT
    pub tell_ttl: bool,
    /// what ICMP said (IP_RECVERR)
    pub errs: super::errq::Queue,
    /// of AF_PACKET
    pub pkt: alloc::boxed::Box<super::packet::Opts>,
    pub mc: super::mcast::Mcast,
    // AF_UNIX
    pub unix_path: Option<String>,
    pub peer: Option<usize>,
    pub stream: crate::fs::ring::Ring,
    /// Descriptors under way in `stream`, with where their message starts and
    /// ends, counted like `stream_read`: all bytes ever read from it.
    pub unix_fds: VecDeque<(u64, u64, Vec<FileRef>)>,
    pub stream_read: u64,
    /// Who sent the bytes up to each count, one entry for a run of one sender.
    pub unix_creds: VecDeque<(u64, Cred)>,
    /// SO_PASSCRED: received messages tell who sent them.
    pub passcred: bool,
    pub peer_cred: (u32, u32, u32),
    pub peer_closed: bool,
    /// the name of the other side, which is gone
    pub peer_was: Option<Option<String>>,
    // AF_PACKET
    pub pkt_proto: u16,
    /// what its maker had given up (landlock)
    pub land: crate::landlock::DomainRef,
    pub pkt_ifindex: u32,
    // AF_NETLINK
    pub nl_reply: VecDeque<Vec<u8>>,
    pub nl_port: u32,
    /// multicast groups joined: bit 0 is group 1
    pub nl_groups: u64,
    /// of the name a Unix socket is bound to
    pub mode: u32,
    pub filter: Option<Arc<crate::bpf::Filter>>,
    /// SO_PEEK_OFF: where the next MSG_PEEK begins (None: at the first byte)
    pub peek_off: Option<usize>,
    /// SO_RCVLOWAT: bytes that make it readable
    pub lowat: usize,
    /// bytes somebody waits for (MSG_WAITALL)
    pub want: usize,
}

/// What a queued datagram costs besides its data: empty datagrams must not
/// fill the kernel's memory for free.
const DGRAM_COST: usize = 128;

impl Socket {
    /// A read or a look at `k` bytes of a stream moves where the next look begins.
    pub fn looked(&mut self, k: usize, peek: bool) {
        if let Some(o) = &mut self.peek_off { *o = if peek { *o + k } else { o.saturating_sub(k) }; }
    }
    pub fn tcp_options(&self) -> tcp::Options {
        tcp::Options { nodelay: self.nodelay, keepalive: self.keepalive, keep: self.keep, rcvcap: self.tcp_bufs.0, sndcap: self.tcp_bufs.1 }
    }

    /// Queue a received datagram, or drop it when the program is too far behind.
    pub fn queue(&mut self, d: Datagram) {
        let cost = d.data.len() + DGRAM_COST;
        if !self.rq.is_empty() && self.rq_bytes + cost > self.rcvbuf { return; }
        self.rq_bytes += cost;
        self.rq.push_back(Datagram { at: crate::time::now_ns(), ..d });
        crate::proc::tell(crate::proc::thing::NET);
    }
}

/// The backlog of listen(2) within net.core.somaxconn (-1 asks for the most).
pub fn backlog(b: i32) -> usize { (b as u32 as usize).min(crate::sysctl::SOMAXCONN.get() as usize) }

impl NetState {
    pub fn new_socket(&mut self, domain: Domain, stype: u32, proto: u32, uid: u32) -> usize {
        let id = self.next_sock;
        self.next_sock += 1;
        let local = if domain == Domain::Inet6 { SockAddr::any6() } else { SockAddr::any4() };
        self.sockets.insert(id, Socket {
            domain, stype, proto, state: SoState::Idle, local, remote: local, bound: false, connected: false, picked: false, error: 0, refs: 0,
            uid, pid: 0, gid: 0, rq: VecDeque::new(), rq_bytes: 0, rcvbuf: 212_992, sndbuf: 212_992, accept_q: VecDeque::new(), backlog: 0,
            listen_parent: None, reuseaddr: false, reuseport: false, broadcast: false, bind_dev: 0, v6only: false, nodelay: false, own: (false, false), cork: None, kept: Vec::new(), keepalive: false, keep: tcp::Keep::default(), tcp_bufs: (0, 0), ttl: 0,
            hdrincl: false, shut_rd: false, shut_wr: false, pending_connect: false, rcvtimeo: 0, sndtimeo: 0, linger: None, pktinfo: false, tell_ttl: false, errs: Default::default(), pkt: Default::default(), mc: super::mcast::Mcast::new(),
            unix_path: None, peer: None, stream: Default::default(), unix_fds: VecDeque::new(), stream_read: 0, unix_creds: VecDeque::new(), passcred: false, peer_cred: (0, 0, 0), peer_closed: false, peer_was: None,
            peek_off: None, lowat: 1, want: 0, land: crate::landlock::mine(), pkt_proto: 0, pkt_ifindex: 0, nl_reply: VecDeque::new(), nl_port: 0, nl_groups: 0, mode: 0o777, filter: None,
        });
        match (domain, stype) {
            (Domain::Packet, _) | (Domain::Inet | Domain::Inet6, SOCK_RAW) => {
                self.raws.insert(id);
                // (IPPROTO_RAW: headers are the program's from the start)
                if domain == Domain::Inet && proto == 255 { if let Some(s) = self.sockets.get_mut(&id) { s.hdrincl = true; } }
            }
            (Domain::Inet | Domain::Inet6, SOCK_DGRAM) => { self.dgrams.insert(id); }
            _ => {}
        }
        id
    }
}

/// Handle stored in the open file: the socket id.
pub struct SockHandle { pub id: usize, pub netlink: bool, pub ns: super::NetNsRef }
impl SockHandle {
    pub fn with<R>(&self, f: impl FnOnce(&mut NetState) -> R) -> R { super::with_in(&self.ns, f) }
    /// The same without the kernel lock (swift.rs).
    pub fn now<R>(&self, f: impl FnOnce(&mut NetState) -> Option<R>) -> Option<R> {
        use crate::swift::grab;
        match &self.ns { None => f(grab(&super::NET)?.as_mut()?), Some(n) => f(&mut *grab(n.state())?) }
    }
    /// How long a program waits at most to read or to write (ms; 0: as long as it takes).
    pub fn timeout(&self, write: bool) -> u64 { self.with(|n| n.sockets.get(&self.id).map_or(0, |s| if write { s.sndtimeo } else { s.rcvtimeo })) }
}
pub type SocketRef = Arc<SockHandle>;

pub struct Creds { pub uid: u32, pub gid: u32, pub pid: u32 }

pub fn create(domain: u16, stype: u32, proto: u32, c: &Creds) -> Result<SocketRef, i64> {
    if stype & !0xf & !(SOCK_NONBLOCK | SOCK_CLOEXEC) != 0 || stype & 0xf > 10 { return Err(EINVAL); }
    // (of a local socket "raw" is another word for datagrams)
    let t = if domain == AF_UNIX && stype & 0xf == SOCK_RAW { SOCK_DGRAM } else { stype & 0xf };
    if matches!(domain, AF_INET | AF_INET6) && proto > 262 { return Err(EINVAL); }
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
        (Domain::Inet | Domain::Inet6, SOCK_DGRAM) if proto == 1 || proto == 58 => {
            let (a, b) = super::with_mine(|n| n.ping_groups);
            if !crate::proc::with_current(|p| (a..=b).contains(&p.gid) || p.groups.iter().any(|g| (a..=b).contains(g))) { return Err(-13); }
        }
        (Domain::Inet | Domain::Inet6, SOCK_DGRAM) if proto == 0 || proto == 17 => {}
        (Domain::Inet | Domain::Inet6, SOCK_RAW) if proto == 0 => return Err(EPROTONOSUPPORT),
        (Domain::Inet | Domain::Inet6, SOCK_RAW) => { if !crate::syscall::net::net_capable(crate::proc::cred::CAP_NET_RAW) { return Err(-1); } }
        (Domain::Unix, SOCK_STREAM | SOCK_DGRAM | SOCK_SEQPACKET) if proto <= 1 => {}
        (Domain::Packet, SOCK_RAW | SOCK_DGRAM) => { if !crate::syscall::net::net_capable(crate::proc::cred::CAP_NET_RAW) { return Err(-1); } }
        // (no audit in this kernel: PAM goes on without it when it is told so)
        (Domain::Netlink, SOCK_RAW | SOCK_DGRAM) if proto == 9 || proto > 22 => return Err(EPROTONOSUPPORT),
        (Domain::Netlink, SOCK_RAW | SOCK_DGRAM) => {}
        (Domain::Inet | Domain::Inet6 | Domain::Unix, SOCK_STREAM | SOCK_DGRAM) | (Domain::Unix, SOCK_SEQPACKET) => return Err(EPROTONOSUPPORT),
        _ => return Err(-94), // ESOCKTNOSUPPORT
    }
    let ns = if d == Domain::Unix { None } else { super::mine() };
    let id = super::with_in(&ns, |n| {
        let id = n.new_socket(d, t, if t == SOCK_STREAM && proto == 0 && d != Domain::Unix { 6 } else { proto }, c.uid);
        let so = n.sockets.get_mut(&id).unwrap();
        so.refs = 1; so.pid = c.pid; so.gid = c.gid;
        if d == Domain::Packet { so.pkt_proto = (proto as u16).swap_bytes(); }
        id
    });
    Ok(Arc::new(SockHandle { id, netlink: d == Domain::Netlink, ns }))
}

/// Last reference to the open file went away.
pub fn release(s: &SocketRef) {
    let leftovers = s.with(|n| close(n, s.id));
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
    if so.domain == Domain::Packet { super::packet::closing(n, id); }
    let Some(so) = n.sockets.get_mut(&id) else { return out };
    let domain = so.domain;
    let stype = so.stype;
    let reset = so.linger == Some(0);
    // (the messages stay for now: the other side hears that they were not read)
    for d in so.rq.iter_mut() { out.append(&mut d.fds); }
    for v in so.unix_fds.drain(..) { out.extend(v.2); }
    let accept: Vec<usize> = so.accept_q.drain(..).collect();
    match domain {
        Domain::Unix => {
            for c in &accept { if let Some(s) = n.sockets.get_mut(c) {
                for d in s.rq.iter_mut() { out.append(&mut d.fds); }
                for v in s.unix_fds.drain(..) { out.extend(v.2); }
            } }
            super::unix::close(n, id, accept);
        }
        Domain::Inet | Domain::Inet6 if stype == SOCK_STREAM => {
            refuse(n, id, accept);
            tcp::close(n, id, reset);
        }
        _ => {}
    }
    n.dgrams.remove(&id);
    n.raws.remove(&id);
    n.sockets.remove(&id);
    out
}

/// Abort the connections to a listener that nobody took (`accept`) and those
/// whose handshake is still under way.
fn refuse(n: &mut NetState, id: usize, accept: Vec<usize>) {
    let embryos = n.tcp.half_ids(id);
    for c in accept.into_iter().chain(embryos) { tcp::abort(n, c); n.sockets.remove(&c); }
}

/// connect() to AF_UNSPEC: the connection ends at once, and the socket can
/// begin again.
fn dissolve(n: &mut NetState, id: usize) {
    let queue = n.sockets.get_mut(&id).map(|so| core::mem::take(&mut so.accept_q)).unwrap_or_default();
    refuse(n, id, queue.into_iter().collect());
    tcp::abort(n, id);
    n.tcp.remove(&id);
    let Some(so) = n.sockets.get_mut(&id) else { return };
    so.state = SoState::Idle; so.connected = false; so.pending_connect = false; so.error = 0; so.shut_rd = false; so.shut_wr = false; so.want = 0;
    so.remote = if so.domain == Domain::Inet { SockAddr::any4() } else { SockAddr::any6() };
    if !so.own.0 { so.local.ip = so.remote.ip; }
    if !so.own.1 { so.local.port = 0; so.bound = false; }
}

fn want_v6(so: &Socket) -> bool { so.domain == Domain::Inet6 }

// ------------------------------------------------------------ bind/connect

/// Would socket `id` on address `a` get another socket's packets (EADDRINUSE)?
/// Two sockets may share an address if both set SO_REUSEADDR and none of them
/// listens (a server restarting while old connections live on), or if both
/// set SO_REUSEPORT and belong to the same user.
fn in_use(n: &NetState, id: usize, a: &SockAddr) -> bool {
    let Some(me) = n.sockets.get(&id) else { return false };
    let ip = a.ip.unmap();
    // which families an address receives: [::] takes IPv4 too unless v6only
    let fams = |so: &Socket, ip: &IpAddr| (!ip.is_v6() || ip.is_unspecified() && !so.v6only, ip.is_v6());
    let (m4, m6) = fams(me, &ip);
    n.sockets.iter().any(|(oid, o)| {
        if *oid == id || !o.bound || o.local.port != a.port || o.stype != me.stype || o.state == SoState::Closed || !matches!(o.domain, Domain::Inet | Domain::Inet6) { return false; }
        let oip = o.local.ip.unmap();
        let (o4, o6) = fams(o, &oip);
        (m4 && o4 || m6 && o6) && (oip == ip || oip.is_unspecified() || ip.is_unspecified())
            && !(me.reuseport && o.reuseport && me.uid == o.uid)
            && !(me.reuseaddr && o.reuseaddr && o.state != SoState::Listening)
    })
}

pub fn bind(s: &SocketRef, sa: &[u8], uid: u32) -> i64 {
    let fam = if sa.len() >= 2 { u16::from_le_bytes([sa[0], sa[1]]) } else { return EINVAL };
    s.with(|n| {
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
            Domain::Netlink => {
                if sa.len() < 12 { return EINVAL; }
                let (port, groups) = (u32::from_le_bytes([sa[4], sa[5], sa[6], sa[7]]), u32::from_le_bytes([sa[8], sa[9], sa[10], sa[11]]));
                if port != 0 && n.sockets.iter().any(|(k, x)| *k != s.id && x.domain == Domain::Netlink && x.proto == n.sockets[&s.id].proto && x.nl_port == port) { return EADDRINUSE; }
                let so = n.sockets.get_mut(&s.id).unwrap();
                if port != 0 { so.nl_port = port; }
                so.nl_groups = so.nl_groups & !0xffff_ffff | groups as u64;
                so.bound = true;
                super::netlink::autobind(n, s.id);
                super::netlink::notify(n);
                return 0;
            }
            _ => {}
        }
        if so.stype == SOCK_STREAM { if let Err(e) = crate::landlock::port(sa, so.domain != Domain::Inet, crate::landlock::BIND_TCP) { return e; } }
        if so.bound { return EINVAL; }
        let expect = if so.domain == Domain::Inet { AF_INET } else { AF_INET6 };
        if fam != expect && !(so.domain == Domain::Inet6 && fam == AF_INET) { return EAFNOSUPPORT; }
        let mut a = match addr::parse_sockaddr(sa) { Ok(a) => a, Err(e) => return e };
        let ip = a.ip.unmap();
        let own = (!ip.is_unspecified(), a.port != 0);
        if !ip.is_unspecified() && !ip.is_multicast() && !ip.is_broadcast() && !n.is_local(&ip) && !ip.is_loopback() { return EADDRNOTAVAIL; }
        if a.port != 0 && a.port < 1024 && uid != 0 { return EACCES; }
        if a.port == 0 {
            a.port = n.alloc_port(so.stype, None);
            if a.port == 0 { return EADDRINUSE; }
        } else if in_use(n, s.id, &a) { return EADDRINUSE; }
        let so = n.sockets.get_mut(&s.id).unwrap();
        so.own = own;
        so.local = a;
        so.bound = true;
        0
    })
}

/// Give an unbound socket a local port; `peer` as for NetState::alloc_port.
fn autobind(n: &mut NetState, id: usize, peer: Option<(IpAddr, IpAddr, u16)>) -> Result<(), i64> {
    let Some(so) = n.sockets.get(&id) else { return Err(-9) };
    if so.bound { return Ok(()); }
    let port = n.alloc_port(so.stype, peer);
    if port == 0 { return Err(EADDRNOTAVAIL); }
    if let Some(so) = n.sockets.get_mut(&id) { so.local.port = port; so.bound = true; }
    Ok(())
}

pub fn connect(s: &SocketRef, sa: &[u8], nonblock: bool) -> Io {
    let r = s.with(|n| -> Result<Option<i64>, i64> {
        let Some(so) = n.sockets.get(&s.id) else { return Err(-9) };
        match so.domain {
            Domain::Unix => return super::unix::connect(n, s.id, sa).map(Some),
            Domain::Packet => return Err(EOPNOTSUPP),
            // only the kernel answers here: port 0
            Domain::Netlink => {
                if sa.len() < 12 { return Err(EINVAL); }
                if sa[4..8] != [0; 4] { return Err(-111); }
                n.sockets.get_mut(&s.id).unwrap().connected = true;
                super::netlink::autobind(n, s.id);
                return Ok(Some(0));
            }
            _ => {}
        }
        let stype = so.stype;
        if stype == SOCK_STREAM { crate::landlock::port(sa, so.domain != Domain::Inet, crate::landlock::CONNECT_TCP)?; }
        if stype == SOCK_STREAM && sa.len() >= 2 && sa[..2] == [0, 0] { dissolve(n, s.id); return Ok(Some(0)); }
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
            so.remote = if so.domain == Domain::Inet { SockAddr::any4() } else { SockAddr::any6() };
            // (getaddrinfo asks one socket for the source towards each address)
            if core::mem::take(&mut so.picked) { so.local.ip = so.remote.ip; }
            return Ok(Some(0));
        }
        if so.domain == Domain::Inet && dst.ip.is_v6() { return Err(EAFNOSUPPORT); }
        let dip = dst.ip.unmap();
        if dip.is_unspecified() { dst.ip = if dip.is_v6() { IpAddr::V6(addr::LOOPBACK6) } else { IpAddr::V4([127, 0, 0, 1]) }; }
        let dip = dst.ip.unmap();
        // choose the local address now (in_pcbconnect)
        let scope = scope_of(sa);
        if scope != 0 && so.bind_dev != scope {
            if so.bind_dev != 0 { return Err(EINVAL); }
            if n.ifp(scope).is_none() { return Err(-19); }
            n.sockets.get_mut(&s.id).unwrap().bind_dev = scope;
        }
        let Some(so) = n.sockets.get(&s.id) else { return Err(-9) };
        let bind_dev = so.bind_dev;
        let src = match dip {
            IpAddr::V4(d) => IpAddr::V4(super::ip::source_for(n, &d, bind_dev).ok_or(super::ip::ENETUNREACH)?),
            IpAddr::V6(d) => IpAddr::V6(super::ip6::source_for(n, &d, bind_dev).ok_or(super::ip::ENETUNREACH)?),
        };
        if matches!(dip, IpAddr::V4(d) if d != [255; 4] && d[0] & 0xf0 != 0xe0) {
            if super::ip::route(n, match &dip { IpAddr::V4(d) => d, _ => unreachable!() }, bind_dev).is_err() { return Err(super::ip::ENETUNREACH); }
        }
        // the address pair must be new: a connection in TIME_WAIT with the
        // same one would swallow the answers
        let bound = Some(so.local.ip.unmap()).filter(|a| !a.is_unspecified()).unwrap_or(src);
        let peer = if stype == SOCK_STREAM { Some((bound, dip, dst.port)) } else { None };
        autobind(n, s.id, peer)?;
        if stype == SOCK_STREAM {
            let t = (n.sockets.get(&s.id).map_or(0, |so| so.local.port), dst.port, bound, dip);
            if n.tcp.conn(&t).is_some() || n.tcp.tw_get(&t).is_some() { return Err(EADDRNOTAVAIL); }
        }
        let so = n.sockets.get_mut(&s.id).unwrap();
        let v6 = want_v6(so);
        if so.local.ip.unmap().is_unspecified() { so.local.ip = if v6 { src.mapped() } else { src }; so.picked = true; }
        so.remote = SockAddr { ip: if v6 { dip.mapped() } else { dip }, port: dst.port };
        so.connected = true;
        if stype != SOCK_STREAM { so.state = SoState::Connected; return Ok(Some(0)); }
        so.state = SoState::Connecting;
        so.pending_connect = !nonblock;
        let (l, o) = (SockAddr { ip: so.local.ip.unmap(), port: so.local.port }, so.tcp_options());
        tcp::connect(n, s.id, l, SockAddr { ip: dip, port: dst.port }, bind_dev, o);
        if nonblock { Err(EINPROGRESS) } else { Ok(None) }
    });
    match r {
        Ok(Some(v)) => Io::Done(v),
        Ok(None) => Io::Block(crate::proc::Block::Files(Vec::new(), 0)), // replaced by caller with the file
        Err(e) => Io::Done(e),
    }
}

pub fn listen(s: &SocketRef, backlog: i32) -> i64 {
    s.with(|n| {
        let Some(so) = n.sockets.get(&s.id) else { return -9 };
        match so.domain {
            Domain::Unix => return super::unix::listen(n, s.id, backlog),
            Domain::Inet | Domain::Inet6 if so.stype == SOCK_STREAM => {}
            _ => return EOPNOTSUPP,
        }
        if so.state == SoState::Connected || so.state == SoState::Connecting { return EINVAL; }
        let again = so.state == SoState::Listening;
        if let Err(e) = autobind(n, s.id, None) { return e; }
        // bind() lets two sockets with SO_REUSEADDR have the address, but only
        // one of them can listen
        let local = n.sockets.get(&s.id).map_or(SockAddr::any4(), |so| so.local);
        if !again && in_use(n, s.id, &local) { return EADDRINUSE; }
        let so = n.sockets.get_mut(&s.id).unwrap();
        so.backlog = self::backlog(backlog);
        if again { return 0; }
        so.state = SoState::Listening;
        let l = SockAddr { ip: so.local.ip.unmap(), port: so.local.port };
        let o = so.tcp_options();
        tcp::listen(n, s.id, l, o);
        0
    })
}

/// Returns the new socket id and the peer address.
pub fn accept(s: &SocketRef) -> Result<Option<(SocketRef, Vec<u8>)>, i64> {
    s.with(|n| {
        let Some(so) = n.sockets.get_mut(&s.id) else { return Err(-9) };
        if !matches!(so.stype, SOCK_STREAM | SOCK_SEQPACKET) { return Err(EOPNOTSUPP); }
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
        Ok(Some((Arc::new(SockHandle { id: cid, netlink: false, ns: s.ns.clone() }), peer)))
    })
}

/// Nobody can connect to this local socket any more: whoever waits in
/// accept() for the next one does so in vain.
pub fn deaf(s: &SocketRef) -> bool { s.with(|n| n.sockets.get(&s.id).is_some_and(|so| so.shut_rd)) }

pub fn shutdown(s: &SocketRef, how: u32) -> i64 {
    if how > 2 { return EINVAL; }
    let (rd, wr) = (how != 1, how != 0);
    s.with(|n| {
        let Some(so) = n.sockets.get_mut(&s.id) else { return -9 };
        let tcp = match so.domain {
            Domain::Unix => {
                so.shut_rd |= rd;
                so.shut_wr |= wr;
                if wr { super::unix::shutdown_write(n, s.id); }
                return 0;
            }
            Domain::Netlink | Domain::Packet => return EOPNOTSUPP,
            Domain::Inet | Domain::Inet6 => so.stype == SOCK_STREAM,
        };
        if tcp && so.state == SoState::Listening {
            // It stops listening and is a socket with an address again; a
            // thread in accept() is told so. (SHUT_WR changes nothing.)
            if rd {
                so.state = SoState::Idle;
                let accept = so.accept_q.drain(..).collect();
                refuse(n, s.id, accept);
                n.tcp.remove(&s.id);
            }
            return 0;
        }
        if tcp && n.tcp.get(&s.id).is_some_and(|cb| cb.state == tcp::TcpState::SynSent) { tcp::drop_conn(n, s.id, tcp::ECONNRESET); return 0; }
        so.shut_rd |= rd;
        so.shut_wr |= wr;
        // (without a connection too: who waits for a datagram is woken)
        if !so.connected || so.state == SoState::Closed { return ENOTCONN; }
        if tcp && wr { tcp::shutdown_write(n, s.id); }
        0
    })
}

pub fn sockname(s: &SocketRef, peer: bool) -> Result<Vec<u8>, i64> {
    s.with(|n| {
        let so = n.sockets.get(&s.id).ok_or(-9i64)?;
        match so.domain {
            Domain::Unix => {
                if peer {
                    if let (None, Some(name)) = (so.peer, &so.peer_was) { return Ok(super::unix::sockaddr(name.clone())); }
                    let p = so.peer.ok_or(ENOTCONN)?;
                    Ok(super::unix::sockaddr(n.sockets.get(&p).and_then(|p| p.unix_path.clone())))
                } else { Ok(super::unix::sockaddr(so.unix_path.clone())) }
            }
            Domain::Netlink if peer => { let mut b = alloc::vec![0u8; 12]; b[0] = 16; Ok(b) }
            Domain::Netlink => { let mut b = alloc::vec![0u8; 12]; b[0] = 16; b[4..8].copy_from_slice(&so.nl_port.to_le_bytes()); b[8..12].copy_from_slice(&(so.nl_groups as u32).to_le_bytes()); Ok(b) }
            Domain::Packet => { let mut b = alloc::vec![0u8; 20]; b[0] = 17; b[2..4].copy_from_slice(&so.pkt_proto.to_be_bytes()); b[4..8].copy_from_slice(&so.pkt_ifindex.to_le_bytes()); Ok(b) }
            _ => {
                if peer && !so.connected { return Err(ENOTCONN); }
                Ok(on_link(addr::encode_sockaddr(if peer { &so.remote } else { &so.local }, want_v6(so)), so.bind_dev))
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
pub const MSG_ERRQUEUE: u32 = 0x2000;
pub const MSG_MORE: u32 = 0x8000;

pub struct RecvResult { pub n: i64, pub from: Option<Vec<u8>>, pub fds: Vec<FileRef>, pub truncated: bool, /// where it came in, whom it was sent to, and this host's address there
    pub pktinfo: Option<(u32, IpAddr, IpAddr)>, pub hops: Option<(bool, u8)>, pub cred: Option<Cred>,
    /// other control messages: level, type, contents
    pub more: Vec<(i32, i32, Vec<u8>)> }

/// SCM_TIMESTAMP, SCM_TIMESTAMPNS: when it came, if the program wants to know.
pub fn stamp(so: &Socket, at: u64) -> Option<(i32, i32, Vec<u8>)> {
    let on = |o: i32| so.kept.iter().any(|k| k.0 == 1 && k.1 == o && k.2 != 0);
    let ty = [35, 64, 29, 63].into_iter().find(|o| on(*o))?;
    let part = at % 1_000_000_000 / if matches!(ty, 29 | 63) { 1000 } else { 1 };
    Some((1, ty, [(at / 1_000_000_000).to_le_bytes(), part.to_le_bytes()].concat()))
}

/// Most that MSG_WAITALL waits for in one piece.
const MAX_WANT: usize = 64 << 20;
/// (inside: MSG_WAITALL has to wait)
const EMORE: i64 = -4095;

/// Is it a stream over TCP (whose data MSG_TRUNC drops unread)?
pub fn is_stream(s: &SocketRef) -> bool { s.with(|n| n.sockets.get(&s.id).is_some_and(|so| so.stype == SOCK_STREAM)) }
pub fn is_tcp(s: &SocketRef) -> bool { s.with(|n| n.sockets.get(&s.id).is_some_and(|so| so.stype == SOCK_STREAM && matches!(so.domain, Domain::Inet | Domain::Inet6))) }
/// Room for one recvmsg: no more than is there, of a stream.
pub fn room(s: &SocketRef, asked: usize, flags: u32) -> usize {
    if flags & MSG_WAITALL != 0 { return asked; }
    s.with(|n| match n.sockets.get(&s.id) { Some(so) if so.stype == SOCK_STREAM => asked.min(pending_in(n, s).max(1)), _ => asked })
}

/// recvfrom/recvmsg core. Io::Block means "would block" for blocking sockets.
pub fn recv(s: &SocketRef, f: &FileRef, buf: &mut [u8], flags: u32, nonblock: bool) -> Result<RecvResult, Io> {
    let len = buf.len();
    recv_n(s, f, buf, len, flags, nonblock)
}
/// `len`: how many bytes; more than `buf` has only to drop them (MSG_TRUNC).
pub fn recv_n(s: &SocketRef, f: &FileRef, buf: &mut [u8], len: usize, flags: u32, nonblock: bool) -> Result<RecvResult, Io> {
    let wait = |f: &FileRef, ev: u16| Err(Io::Block(crate::proc::Block::Files(alloc::vec![(f.clone(), ev)], 0)));
    let all = flags & (MSG_WAITALL | MSG_PEEK | MSG_DONTWAIT) == MSG_WAITALL && !nonblock;
    // the queue of errors: nobody waits for it
    if flags & MSG_ERRQUEUE != 0 && !s.with(|n| n.sockets.get(&s.id).is_none_or(|so| so.domain == Domain::Unix)) { return super::errq::recv(s, buf, flags).map_err(Io::Done); }
    let res = s.with(|n| -> Result<RecvResult, i64> {
        let Some(so) = n.sockets.get_mut(&s.id) else { return Err(-9) };
        let peek = flags & MSG_PEEK != 0;
        if flags & MSG_OOB != 0 && so.stype != SOCK_STREAM && (so.domain != Domain::Inet && so.domain != Domain::Inet6 || so.stype == SOCK_RAW) { return Err(if so.domain == Domain::Packet { EINVAL } else { EOPNOTSUPP }); }
        match so.domain {
            Domain::Unix => {
                if all && so.stype == SOCK_STREAM && so.unix_fds.is_empty() && !so.stream.is_empty() && !so.peer_closed && !so.shut_rd && so.stream.len() < len.min(MAX_WANT) { so.want = len.min(MAX_WANT); return Err(EMORE); }
                so.want = 0;
                return super::unix::recv(n, s.id, buf, flags);
            }
            Domain::Netlink => {
                let Some(msg) = (if peek { so.nl_reply.front().cloned() } else { so.nl_reply.pop_front() }) else { return Err(EAGAIN) };
                let mut from = alloc::vec![0u8; 12]; from[0] = 16;
                let (mut msg, mut cred) = (&msg[..], (0, 0, 0));
                if so.proto == super::netlink::KOBJECT_UEVENT {
                    let (by, m) = super::netlink::sent_by(msg);
                    from[4..8].copy_from_slice(&by.port.to_le_bytes()); from[8..12].copy_from_slice(&by.group.to_le_bytes());
                    msg = m; cred = (by.cred.0 as _, by.cred.1 as _, by.cred.2 as _);
                }
                let k = msg.len().min(buf.len());
                buf[..k].copy_from_slice(&msg[..k]);
                return Ok(RecvResult { n: if flags & MSG_TRUNC != 0 { msg.len() as i64 } else { k as i64 }, from: Some(from), fds: Vec::new(), truncated: k < msg.len(), pktinfo: None, hops: None, cred: so.passcred.then_some(cred), more: Vec::new() });
            }
            _ => {}
        }
        if so.stype == SOCK_STREAM {
            if so.state == SoState::Listening { return Err(ENOTCONN); }
            if flags & MSG_OOB != 0 { return Err(EINVAL); } // nothing urgent came
            // (after shutdown(SHUT_RD) what is there can still be read, then it ends)
            let shut = so.shut_rd;
            if !n.tcp.contains_key(&s.id) {
                let e = so.error; so.error = 0;
                if so.state == SoState::Idle && !shut { return Err(ENOTCONN); }
                return if e != 0 { Err(e) } else { Ok(RecvResult { n: 0, from: None, fds: Vec::new(), truncated: false, pktinfo: None, hops: None, cred: None, more: Vec::new() }) };
            }
            let from = if peek { Some(so.peek_off.unwrap_or(0)) } else { None };
            so.want = 0;
            if all && !shut && tcp::want(n, s.id, len.min(MAX_WANT)) { if let Some(so) = n.sockets.get_mut(&s.id) { so.want = len.min(MAX_WANT); } return Err(EMORE); }
            let r = tcp::recv(n, s.id, buf, len, from);
            if r == EAGAIN && !shut { return Err(EAGAIN); }
            let r = if r == EAGAIN { 0 } else { r };
            if r > 0 { if let Some(so) = n.sockets.get_mut(&s.id) { so.looked(r as usize, peek); } }
            if r < 0 { if let Some(cb) = n.tcp.get_mut(&s.id) { if cb.error == r { cb.error = 0; } } if let Some(so) = n.sockets.get_mut(&s.id) { so.error = 0; } return Err(r); }
            return Ok(RecvResult { n: r, from: None, fds: Vec::new(), truncated: false, pktinfo: None, hops: None, cred: None, more: Vec::new() });
        }
        // datagram sockets
        if so.error != 0 { let e = so.error; so.error = 0; return Err(e); }
        let v6 = want_v6(so);
        let is_pkt = so.domain == Domain::Packet;
        let Some(d) = (if peek { None } else { so.rq.pop_front() }).or_else(|| if peek { so.rq.front().map(|d| Datagram { from: d.from, data: d.data.clone(), fds: Vec::new(), ifindex: d.ifindex, ttl: d.ttl, dst: d.dst, at: d.at, unix: None }) } else { None }) else {
            return Err(EAGAIN);
        };
        if !peek { so.rq_bytes = so.rq_bytes.saturating_sub(d.data.len() + DGRAM_COST); }
        let k = d.data.len().min(buf.len());
        buf[..k].copy_from_slice(&d.data[..k]);
        let from = if is_pkt {
            let IpAddr::V6(m) = d.from.ip else { return Err(EINVAL) };
            super::packet::sll(n, d.ifindex, d.from.port, d.ttl, m[..6].try_into().unwrap()).to_vec()
        } else { on_link(addr::encode_sockaddr(&d.from, v6), d.ifindex) };
        let own = match d.dst { IpAddr::V4(a) if d.dst.is_multicast() || d.dst.is_broadcast() || n.is_bcast4(d.ifindex, &a) => n.ifp(d.ifindex).and_then(|i| i.v4.first()).map_or(IpAddr::V4([0; 4]), |a| IpAddr::V4(a.addr)), a => a };
        let Some(so) = n.sockets.get(&s.id) else { return Err(-9) };
        let n_ret = if flags & MSG_TRUNC != 0 { d.data.len() } else { k };
        let mut more: Vec<_> = stamp(so, d.at).into_iter().collect();
        // PACKET_AUXDATA: status, length, how much of it is here, where it begins
        if let (true, IpAddr::V4(whole)) = (is_pkt && so.pkt.auxdata, d.dst) {
            let mut b = [0u8; 20];
            b[0] = 1;
            b[4..8].copy_from_slice(&whole);
            b[8..12].copy_from_slice(&(d.data.len() as u32).to_le_bytes());
            b[14] = if so.stype == SOCK_RAW { 14 } else { 0 };
            b[8..12].copy_from_slice(&((d.data.len() - if so.pkt.vnet { 10 } else { 0 }) as u32).to_le_bytes());
            more.push((263, 8, b.to_vec()));
        }
        Ok(RecvResult { n: n_ret as i64, from: Some(from), fds: d.fds, truncated: k < d.data.len(), pktinfo: if so.pktinfo && !is_pkt { Some((d.ifindex, d.dst, own)) } else { None }, hops: (so.tell_ttl && !is_pkt).then_some((d.dst.is_v6(), d.ttl)), cred: None, more })
    });
    // edge-triggered epoll: data was taken, or there was none left
    let took = match &res { Ok(r) => flags & MSG_PEEK == 0 && (r.n != 0 || r.from.is_some()), Err(_) => true };
    if took { f.lock().rd_seq += 1; }
    match res {
        Ok(r) => Ok(r),
        Err(EMORE) => wait(f, crate::fs::file::POLL_ALL),
        // (nothing comes any more after shutdown(SHUT_RD): threads are woken with that)
        Err(EAGAIN) if !nonblock && flags & MSG_DONTWAIT == 0 => if s.with(|n| n.sockets.get(&s.id).is_some_and(|so| so.shut_rd)) {
            Ok(RecvResult { n: 0, from: None, fds: Vec::new(), truncated: false, pktinfo: None, hops: None, cred: None, more: Vec::new() })
        } else { wait(f, POLLIN) },
        Err(e) => Err(Io::Done(e)),
    }
}

/// The interface in an IPv6 address of one link (sin6_scope_id), else 0.
fn scope_of(sa: &[u8]) -> u32 {
    if sa.len() < 28 || u16::from_le_bytes([sa[0], sa[1]]) != addr::AF_INET6 || !link_only(sa) { return 0; }
    u32::from_le_bytes([sa[24], sa[25], sa[26], sa[27]])
}
fn link_only(sa: &[u8]) -> bool { sa[8] == 0xfe && sa[9] & 0xc0 == 0x80 || sa[8] == 0xff && sa[9] & 15 <= 2 }
/// A socket address for a program: one of a link says of which.
fn on_link(mut sa: Vec<u8>, idx: u32) -> Vec<u8> {
    if sa.len() == 28 && link_only(&sa) { sa[24..28].copy_from_slice(&idx.to_le_bytes()); }
    sa
}

/// sendto/sendmsg core. `way`: the interface (0: any) and the source address
/// (unspecified: any) for this one message.
pub fn send(s: &SocketRef, f: &FileRef, data: &[u8], to: Option<&[u8]>, flags: u32, nonblock: bool, fds: Vec<FileRef>, cred: Option<Cred>, way: Option<(u32, IpAddr)>) -> Io {
    let cred = cred.unwrap_or_else(|| crate::proc::with_current(|p| (p.tgid, p.uid, p.gid)));
    let admin = s.netlink && crate::syscall::admin_of(&s.ns);
    let who = if s.netlink { crate::proc::with_current(|p| p.name.clone()) } else { Default::default() };
    let whole = !nonblock && flags & MSG_DONTWAIT == 0;
    let named = if admin { super::netlink::named(data) } else { Vec::new() };
    let res = s.with(|n| -> Result<i64, i64> {
        let Some(so) = n.sockets.get(&s.id) else { return Err(-9) };
        if flags & MSG_OOB != 0 && so.stype != SOCK_STREAM { return Err(EOPNOTSUPP); }
        match so.domain {
            Domain::Unix => return super::unix::send(n, s.id, data, to, fds, cred, whole),
            Domain::Packet => {
                let Some(l) = super::packet::to_send(n, s.id) else { return packet_send(n, s.id, data, to) };
                let mut sum = 0;
                for d in l { sum += packet_send(n, s.id, &d, to)?; }
                return Ok(sum);
            }
            Domain::Netlink => return super::netlink_request(n, s.id, data, admin, &named, (cred.0 as u32, &who), to, (cred.0 as u32, cred.1 as u32, cred.2 as u32)),
            _ => {}
        }
        if so.shut_wr { return Err(tcp::EPIPE); }
        if so.stype == SOCK_STREAM {
            if so.state == SoState::Connecting { return Err(EAGAIN); }
            if !n.tcp.contains_key(&s.id) { return Err(tcp::EPIPE); }
            let r = tcp::send(n, s.id, data, flags & MSG_MORE != 0, whole);
            return if r < 0 { Err(r) } else { Ok(r) };
        }
        let dst = match to {
            Some(t) => addr::parse_sockaddr(t)?,
            None => { if !so.connected { return Err(EDESTADDRREQ); } so.remote }
        };
        if so.domain == Domain::Inet && dst.ip.is_v6() { return Err(EAFNOSUPPORT); }
        let dip = dst.ip.unmap();
        if dip.is_broadcast() && !so.broadcast { return Err(EACCES); }
        let (stype, proto, mut ttl, mut dev, hdrincl) = (so.stype, so.proto, so.ttl, so.bind_dev, so.hdrincl);
        let group = dip.is_multicast();
        let echo = group && so.mc.echo;
        if group { ttl = so.mc.ttl; if dev == 0 { dev = so.mc.dev; } }
        let scope = to.map_or(0, |t| scope_of(t));
        for idx in [scope, way.map_or(0, |w| w.0)] {
            if idx == 0 { continue; }
            if so.bind_dev != 0 && so.bind_dev != idx { return Err(EINVAL); }
            if n.ifp(idx).is_none() { return Err(-19); }
            dev = idx;
        }
        let from = way.map(|w| w.1.unmap()).filter(|a| !a.is_unspecified());
        if from.is_some_and(|a| !a.is_loopback() && !n.is_local(&a)) { return Err(EINVAL); }
        let (df, tos) = manner(so, dip.is_v6());
        if stype == SOCK_RAW || (stype == SOCK_DGRAM && (proto == 1 || proto == 58)) {
            let r = raw_send(n, s.id, dip, data, stype, proto, (ttl, tos, df), dev, hdrincl);
            if r == Err(super::ip::EMSGSIZE) { too_large(n, s.id, &dst, dev, data); }
            return r;
        }
        autobind(n, s.id, None)?;
        let so = n.sockets.get_mut(&s.id).unwrap();
        // a datagram in parts
        let (asked, whole);
        let (data, dst, dip) = if flags & MSG_MORE != 0 || so.cork.is_some() || so.kept.contains(&(17, 1, 1)) {
            asked = data.len();
            let c = so.cork.get_or_insert_with(|| (dst, Vec::new()));
            if c.1.len() + data.len() > 65507 { so.cork = None; return Err(super::ip::EMSGSIZE); }
            c.1.extend_from_slice(data);
            if flags & MSG_MORE != 0 || so.kept.contains(&(17, 1, 1)) { return Ok(asked as i64); }
            whole = so.cork.take().unwrap();
            (&whole.1[..], whole.0, whole.0.ip.unmap())
        } else { asked = data.len(); (data, dst, dip) };
        let mut local = so.local;
        if let Some(a) = from { local.ip = a; }
        // (to a group with a ttl of 0: for this host only)
        if !group || ttl != 0 {
            let r = udp::output(n, &local, &SockAddr { ip: dip, port: dst.port }, data, (ttl, tos, df), dev);
            if r == Err(super::ip::EMSGSIZE) { too_large(n, s.id, &dst, dev, data); }
            r?;
        }
        if echo { udp::echo(n, &local, &dip, dst.port, data, dev, ttl); }
        Ok(asked as i64)
    });
    if admin {
        let list = s.with(|n| core::mem::take(&mut n.leaving));
        if !list.is_empty() { super::virt::deliver(list); }
        if s.ns.is_none() { super::sysfs::sync_if_changed(); }
    }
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
    send(s, f, data, None, 0, oflags & crate::fs::file::O_NONBLOCK != 0, Vec::new(), None, None)
}

/// `poll` and `edge` without the kernel lock.
pub fn poll_now(s: &SockHandle) -> Option<(u16, (u64, u64))> {
    s.now(|n| if n.sockets.get(&s.id)?.domain == Domain::Packet { None } else { Some((poll_in(n, s), edge_in(n, s))) })
}
pub fn poll(s: &SocketRef) -> u16 { s.with(|n| poll_in(n, s)) }
fn poll_in(n: &NetState, s: &SockHandle) -> u16 {
    let Some(so) = n.sockets.get(&s.id) else { return POLLHUP };
    let mut r = 0;
    if so.error != 0 || !so.errs.is_empty() { r |= POLLERR; }
    match so.domain {
        Domain::Unix => return super::unix::poll(n, s.id),
        Domain::Packet if so.pkt.has_ring() => return r | POLLOUT | if so.pkt.ready() { POLLIN } else { 0 },
        Domain::Netlink => return POLLOUT | if so.nl_reply.is_empty() { 0 } else { POLLIN },
        _ => {}
    }
    if so.stype == SOCK_STREAM {
        match so.state {
            SoState::Listening => { if !so.accept_q.is_empty() { r |= POLLIN; } }
            SoState::Connecting => {}
            SoState::Idle => r |= POLLOUT | POLLHUP,
            SoState::Closed => r |= POLLIN | POLLHUP | POLLOUT | crate::fs::file::POLL_ALL,
            SoState::Connected => {
                match n.tcp.get(&s.id) {
                    Some(cb) => {
                        if cb.rcvbuf.len() >= so.lowat { r |= POLLIN; }
                        if so.want != 0 && (cb.rcvbuf.len() >= so.want || cb.rcv_fin || so.shut_rd || cb.error != 0 || cb.state == tcp::TcpState::Closed) { r |= crate::fs::file::POLL_ALL; }
                        r |= ends(cb.rcv_fin || so.shut_rd, so.shut_wr);
                        if cb.error != 0 { r |= POLLERR | POLLHUP | POLLIN; }
                        if cb.state == tcp::TcpState::Closed { r |= POLLHUP | POLLIN; }
                        // (a write after shutdown(SHUT_WR) does not wait, it fails)
                        if cb.sndbuf.len() < cb.sndcap / 2 + 1 && !cb.fin_pending || so.shut_wr { r |= POLLOUT; }
                    }
                    None => r |= POLLIN | POLLHUP | crate::fs::file::POLL_ALL,
                }
            }
        }
    } else {
        if !so.rq.is_empty() { r |= POLLIN; }
        r |= POLLOUT | ends(so.shut_rd, so.shut_wr);
    }
    r
}
/// What poll says of a socket that nothing comes into any more (`rd`), and
/// nothing goes out of either (`wr`).
pub(super) fn ends(rd: bool, wr: bool) -> u16 {
    if !rd { return 0; }
    POLLIN | POLLRDHUP | if wr { POLLHUP } else { 0 }
}

/// What changes when something arrives or the connection changes state, for
/// edge-triggered epoll (reader, writer).
pub fn edge(s: &SocketRef) -> (u64, u64) { s.with(|n| edge_in(n, s)) }
fn edge_in(n: &NetState, s: &SockHandle) -> (u64, u64) {
    use crate::fs::epoll::fold;
    let Some(so) = n.sockets.get(&s.id) else { return (0, 0) };
    let state = so.state as u64;
    let (len, fin, err, ts) = match n.tcp.get(&s.id) {
        Some(cb) => (cb.rcvbuf.len() as u64, cb.rcv_fin as u64, cb.error as u64, cb.state as u64),
        None => (0, 0, 0, u64::MAX),
    };
    let gone = (so.domain == Domain::Unix && so.peer.is_none()) as u64;
    let shut = so.shut_rd as u64 | (so.shut_wr as u64) << 1 | (so.peer.and_then(|p| n.sockets.get(&p)).is_some_and(|p| p.shut_rd) as u64) << 2;
    (fold(&[so.stream.len() as u64, so.rq.len() as u64, so.accept_q.len() as u64, so.nl_reply.len() as u64, so.peer_closed as u64,
            shut, so.error as u64, state, gone, len, fin, err, ts]),
     fold(&[so.error as u64, state, gone, shut, err, (ts == u64::MAX) as u64]))
}

/// FIONREAD / SIOCINQ
pub fn pending_bytes(s: &SocketRef) -> usize { s.with(|n| pending_in(n, s)) }
fn pending_in(n: &NetState, s: &SocketRef) -> usize {
    let Some(so) = n.sockets.get(&s.id) else { return 0 };
    if so.domain == Domain::Unix { return if so.stype == SOCK_STREAM { so.stream.len() } else { so.rq.front().map(|d| d.data.len()).unwrap_or(0) }; }
    if so.stype == SOCK_STREAM { n.tcp.get(&s.id).map(|c| c.rcvbuf.len()).unwrap_or(0) } else { so.rq.front().map(|d| d.data.len()).unwrap_or(0) }
}

/// Bytes sent that the other side has not taken yet (SIOCOUTQ).
pub fn unsent_bytes(s: &SocketRef) -> usize {
    s.with(|n| {
        let Some(so) = n.sockets.get(&s.id) else { return 0 };
        if so.domain == Domain::Unix { return so.peer.and_then(|p| n.sockets.get(&p)).map_or(0, |p| if so.stype == SOCK_STREAM { p.stream.len() } else { p.rq.iter().map(|d| d.data.len()).sum() }); }
        n.tcp.get(&s.id).map_or(0, |c| c.sndbuf.len())
    })
}

pub fn set_nonblock_hint(_s: &SocketRef) {}

// ------------------------------------------------------------ options

pub fn set_mode(s: &SocketRef, mode: u32) { s.with(|n| if let Some(so) = n.sockets.get_mut(&s.id) { so.mode = mode; }) }

pub fn setsockopt(s: &SocketRef, level: i32, opt: i32, v: &[u8]) -> i64 {
    // SO_ATTACH_FILTER, SO_DETACH_FILTER, SO_ATTACH_BPF
    if level == 1 && matches!(opt, 26 | 27 | 50) {
        let f = match opt {
            26 => crate::bpf::Filter::classic(v).map(|f| Some(Arc::new(f))),
            50 if v.len() >= 4 => crate::bpf::prog(u32::from_le_bytes([v[0], v[1], v[2], v[3]])).and_then(|p| if p.kind == crate::bpf::SOCKET_FILTER { Ok(Some(Arc::new(crate::bpf::Filter::Prog(p)))) } else { Err(EINVAL) }),
            50 => Err(EINVAL),
            _ => Ok(None),
        };
        let f = match f { Ok(f) => f, Err(e) => return e };
        let old = s.with(|n| n.sockets.get_mut(&s.id).map(|so| core::mem::replace(&mut so.filter, f)));
        return match old { None => -9, Some(None) if opt == 27 => -2, _ => 0 };
    }
    if level == 1 && opt != 25 && v.len() < match opt { 13 => 8, 20 | 21 | 66 | 67 => 16, _ => 4 } { return EINVAL; }
    let iv = if v.len() >= 4 { i32::from_le_bytes([v[0], v[1], v[2], v[3]]) } else if v.len() == 1 { v[0] as i32 } else { 0 };
    s.with(|n| {
        let dev_idx = if level == 1 && opt == 25 {
            let name = core::str::from_utf8(v).unwrap_or("").trim_end_matches('\0');
            if name.is_empty() { Some(0) } else { n.ifindex(name) }
        } else { Some(0) };
        if let Some(r) = super::mcast::set(n, s.id, level, opt, v, iv) { return r; }
        if level == 263 && n.sockets.get(&s.id).is_some_and(|so| so.domain == Domain::Packet) { return super::packet::setsockopt(n, s.id, opt, v); }
        let Some(so) = n.sockets.get_mut(&s.id) else { return -9 };
        if so.domain == Domain::Unix && level != 1 { return EOPNOTSUPP; }
        if default_of(so, level, opt).is_some() { so.kept.retain(|k| (k.0, k.1) != (level, opt)); so.kept.push((level, opt, iv)); }
        else if !takes(so, level, opt) { return ENOPROTOOPT; }
        match (level, opt) {
            // NETLINK_ADD_MEMBERSHIP, DROP_MEMBERSHIP
            (270, 1 | 2) => {
                if !(1..=64).contains(&iv) { return EINVAL; }
                let bit = 1u64 << (iv - 1);
                if opt == 1 { so.nl_groups |= bit; } else { so.nl_groups &= !bit; }
                super::netlink::notify(n);
            }
            (270, _) => {}
            (1, 2) => so.reuseaddr = iv != 0,
            (1, 16) => so.passcred = iv != 0,
            (1, 15) => so.reuseport = iv != 0,
            (1, 6) => so.broadcast = iv != 0,
            (1, 7 | 32) => { so.sndbuf = (iv.max(4096) as usize).min(4 << 20); so.tcp_bufs.1 = so.sndbuf * 2; }
            (1, 8 | 33) => {
                so.rcvbuf = (iv.max(4096) as usize).min(4 << 20) * 2;
                // for connections made from now on (the window scale is agreed then)
                so.tcp_bufs.0 = so.rcvbuf.max(65536);
            }
            (1, 9) => { so.keepalive = iv != 0; let k = so.keep; tcp::set_keepalive(n, s.id, iv != 0, k); }
            (1, 13) => { so.linger = if iv != 0 && v.len() >= 8 { Some(u32::from_le_bytes([v[4], v[5], v[6], v[7]])) } else { None }; }
            (1, 20 | 21 | 66 | 67) => {
                if u64::from_le_bytes(v[8..16].try_into().unwrap()) >= 1_000_000 { return -33; } // EDOM
                let ms = if v.len() >= 16 { u64::from_le_bytes(v[0..8].try_into().unwrap()) * 1000 + u64::from_le_bytes(v[8..16].try_into().unwrap()) / 1000 } else { 0 };
                if matches!(opt, 20 | 66) { so.rcvtimeo = ms; } else { so.sndtimeo = ms; }
            }
            (1, 25) => { match dev_idx { Some(i) => so.bind_dev = i, None => return -19 } }
            (1, 62) => { if iv < 0 { return EINVAL; } so.bind_dev = iv as u32; }
            (1, 18) => so.lowat = (iv.max(1) as usize).min(so.rcvbuf / 2),
            // SO_PEEK_OFF: of streams only
            (1, 42) => { if so.stype != SOCK_STREAM { return EOPNOTSUPP; } so.peek_off = usize::try_from(iv).ok(); }
            // What changes nothing a program could count on: debug, dontroute, oobinline,
            // no_check, priority, sndlowat, the timestamps (their absence is seen), mark,
            // rxq_ovfl, nofcs, lock_filter, select_err_queue, busy_poll, max_pacing_rate,
            // incoming_cpu, the programs of reuseport, cnx_advice, busy polling, buf_lock, txrehash
            (1, 1 | 5 | 10 | 11 | 12 | 19 | 29 | 35 | 63 | 64 | 36 | 40 | 43 | 44 | 45 | 46 | 47 | 49 | 51 | 52 | 53 | 69 | 70 | 72 | 74) => {}
            // zero-copy sends, send times, ...: who gets no error waits for what never comes
            (1, _) => return ENOPROTOOPT,
            (6, 3) => if let Some(cb) = n.tcp.get_mut(&s.id) { cb.cork = iv != 0; if iv == 0 { cb.more = false; cb.t_cork = 0; tcp::output(n, s.id); } }
            // UDP_CORK, taken away: what was collected goes
            (17, 1) => if iv == 0 { if let Some((dst, data)) = so.cork.take() {
                let (local, ttl, dev) = (so.local, so.ttl, so.bind_dev);
                if let Err(e) = udp::output(n, &local, &SockAddr { ip: dst.ip.unmap(), port: dst.port }, &data, (ttl, 0, false), dev) { return e; }
            } }
            (17, _) => {}
            // IPV6_ADDRFORM: a connection to a mapped address becomes one of the old kind
            (41, 1) => {
                if iv != 2 || so.domain != Domain::Inet6 { return EINVAL; }
                if !so.connected && so.state != SoState::Connected { return ENOTCONN; }
                if !matches!(so.remote.ip.unmap(), IpAddr::V4(_)) { return -99; }
                so.domain = Domain::Inet; so.remote.ip = so.remote.ip.unmap(); so.local.ip = so.local.ip.unmap();
            }
            (6, 1) => { so.nodelay = iv != 0; if let Some(cb) = n.tcp.get_mut(&s.id) { cb.nodelay = iv != 0; } }
            // TCP_KEEPIDLE, TCP_KEEPINTVL (seconds), TCP_KEEPCNT
            (6, 4..=6) => {
                if iv < 1 || iv > if opt == 6 { 127 } else { 32767 } { return EINVAL; }
                match opt { 4 => so.keep.idle_ms = iv as u64 * 1000, 5 => so.keep.intvl_ms = iv as u64 * 1000, _ => so.keep.count = iv as u32 }
                let (on, k) = (so.keepalive, so.keep);
                tcp::set_keepalive(n, s.id, on, k);
            }
            // TCP_CONGESTION: there is one kind
            (6, 13) => { if !v.starts_with(b"reno") { return -2; } }
            // TCP_ULP (tls): not here; without the error data would go out in the clear
            (6, 31) => return -2,
            // md5 and ao signatures, repair, zero-copy receive, inq, tx_delay
            (6, 14 | 19..=22 | 32 | 35..=43) => return ENOPROTOOPT,
            (6, _) => {}
            // the tables of the old iptables
            (0 | 41, 64..=67) => return ENOPROTOOPT,
            (0, 2) => so.ttl = iv.clamp(0, 255) as u8,
            (0, 3) => so.hdrincl = iv != 0,
            (0, 8) => so.pktinfo = iv != 0,
            (0, 12) | (41, 51) => so.tell_ttl = iv != 0,
            (0, _) => {}
            (41, 26) => so.v6only = iv != 0,
            (41, 16) => so.ttl = iv.clamp(0, 255) as u8,
            (41, 49) => so.pktinfo = iv != 0,
            (41, _) => {}
            (58, _) | (255, _) | (270, _) => {}
            _ => return ENOPROTOOPT,
        }
        0
    })
}

/// An option that is kept but changes nothing here, with what it is at first.
fn default_of(so: &Socket, level: i32, opt: i32) -> Option<i32> {
    let inet = matches!(so.domain, Domain::Inet | Domain::Inet6);
    Some(match (level, opt) {
        (1, 47) => -1,
        (1, 1 | 5 | 10 | 11 | 12 | 29 | 34..=36 | 40 | 43..=46 | 63 | 64 | 69 | 70 | 72 | 74) => 0,
        (1, 19) => 1,
        // of IP: MTU_DISCOVER, MULTICAST_ALL; TOS, ROUTER_ALERT, RECVOPTS, RETOPTS, RECVERR,
        // RECVTOS, FREEBIND, PASSSEC, TRANSPARENT, ... , UNICAST_IF, LOCAL_PORT_RANGE
        (0, 10 | 49) if inet => 1,
        (0, 1 | 5..=7 | 11 | 13 | 15 | 18..=26 | 50 | 51) if inet => 0,
        (41, 23 | 29) if so.domain == Domain::Inet6 => 1,
        (41, 2..=8 | 10 | 11 | 15 | 22 | 25 | 27 | 28 | 30 | 31 | 33 | 48 | 53..=62 | 66..=79) if so.domain == Domain::Inet6 => 0,
        _ if so.stype == SOCK_STREAM && inet && level == 6 => match opt { 3 | 9 | 10 | 16..=18 | 23..=25 | 27 | 30 | 33 | 34 | 44 => 0, 7 => 6, 8 => 60, 12 => 1, _ => return None },
        // UDP_CORK, UDP_SEGMENT is not here
        (17, 1 | 101 | 102) if inet && so.stype == SOCK_DGRAM => 0,
        _ => return None,
    })
}

/// Is there such an option at all?
fn takes(so: &Socket, level: i32, opt: i32) -> bool {
    match so.domain {
        Domain::Inet | Domain::Inet6 => match level {
            1 | 58 | 255 => true,
            0 => (1..=67).contains(&opt),
            41 => (1..=80).contains(&opt),
            6 => so.stype == SOCK_STREAM && (1..=45).contains(&opt),
            _ => false,
        },
        Domain::Unix => level == 1,
        Domain::Packet => level == 1 || level == 263,
        Domain::Netlink => level == 1 || level == 270,
    }
}

/// `asked`: what the program put where the answer goes
pub fn getsockopt(s: &SocketRef, level: i32, opt: i32, asked: Option<i32>) -> Result<Vec<u8>, i64> {
    if (level, opt) == (1, 28) { return sockname(s, true); } // SO_PEERNAME
    s.with(|n| {
        if let Some(v) = super::mcast::get(n, s.id, level, opt) { return Ok(v); }
        if level == 263 && n.sockets.get(&s.id).is_some_and(|so| so.domain == Domain::Packet) { return super::packet::getsockopt(n, s.id, opt, asked); }
        let so = n.sockets.get_mut(&s.id).ok_or(-9i64)?;
        let i = |v: i32| Ok(v.to_le_bytes().to_vec());
        if so.domain == Domain::Unix && level != 1 { return Err(EOPNOTSUPP); }
        if let Some(d) = default_of(so, level, opt) { return i(so.kept.iter().find(|k| (k.0, k.1) == (level, opt)).map_or(d, |k| k.2)); }
        match (level, opt) {
            (1, 3) => i(so.stype as i32),
            (1, 4) => {
                let mut e = so.error;
                so.error = 0;
                if e == 0 { if let Some(cb) = n.tcp.get_mut(&s.id) { if so.state != SoState::Connected { e = cb.error; } } }
                if e == 0 && so.state == SoState::Closed && so.stype == SOCK_STREAM && so.pending_connect { e = tcp::ECONNREFUSED; }
                i((-e) as i32)
            }
            (1, 2) => i(so.reuseaddr as i32),
            (1, 16) => i(so.passcred as i32),
            (0, 8) | (41, 49) => i(so.pktinfo as i32),
            (0, 12) | (41, 51) => i(so.tell_ttl as i32),
            (1, 15) => i(so.reuseport as i32),
            (1, 6) => i(so.broadcast as i32),
            (1, 18) => i(so.lowat as i32),
            (1, 42) => i(so.peek_off.map_or(-1, |o| o as i32)),
            (1, 62) => i(so.bind_dev as i32),
            (6, 13) => { let mut b = b"reno".to_vec(); b.resize(16, 0); Ok(b) }
            (1, 7) => i(so.sndbuf as i32),
            (1, 8) => i(so.rcvbuf as i32),
            (1, 9) => i(so.keepalive as i32),
            (1, 30) => i((so.state == SoState::Listening) as i32),
            (1, 38) => i(so.proto as i32),
            (1, 39) => i(match so.domain { Domain::Inet => 2, Domain::Inet6 => 10, Domain::Unix => 1, Domain::Packet => 17, Domain::Netlink => 16 }),
            (1, 17) => {
                let (p, u, g) = so.peer_cred;
                let p = crate::proc::ns::show(p);
                let (u, g) = crate::proc::cred::view_ids(u, g);
                let mut b = Vec::new();
                b.extend_from_slice(&p.to_le_bytes()); b.extend_from_slice(&u.to_le_bytes()); b.extend_from_slice(&g.to_le_bytes());
                Ok(b)
            }
            (1, 13) => { let mut b = alloc::vec![0u8; 8]; if let Some(l) = so.linger { b[0] = 1; b[4..8].copy_from_slice(&l.to_le_bytes()); } Ok(b) }
            (1, 20) | (1, 21) => {
                let ms = if opt == 20 { so.rcvtimeo } else { so.sndtimeo };
                Ok([(ms / 1000).to_le_bytes(), (ms % 1000 * 1000).to_le_bytes()].concat())
            }
            (6, 1) => i(so.nodelay as i32),
            (6, 4) => i((if so.keep.idle_ms != 0 { so.keep.idle_ms / 1000 } else { crate::sysctl::KEEPALIVE_TIME.get() }) as i32),
            (6, 5) => i((if so.keep.intvl_ms != 0 { so.keep.intvl_ms / 1000 } else { crate::sysctl::KEEPALIVE_INTVL.get() }) as i32),
            (6, 6) => i(if so.keep.count != 0 { so.keep.count as i32 } else { crate::sysctl::KEEPALIVE_PROBES.get() as i32 }),
            (6, 2) => i(n.tcp.get(&s.id).map(|c| c.mss as i32).unwrap_or(536)),
            (6, 11) => {
                // TCP_INFO (only the state is filled in)
                let mut b = alloc::vec![0u8; 104];
                b[0] = n.tcp.get(&s.id).map(|c| c.state.linux_code()).unwrap_or(7);
                Ok(b)
            }
            (0, 2) | (41, 16) => i(if so.ttl == 0 { 64 } else { so.ttl as i32 }),
            (0, 3) => i(so.hdrincl as i32),
            (0, 52) => i(so.proto as i32),
            // IP_MTU, IPV6_MTU: of the way to the other side
            (0, 14) | (41, 24) => {
                if !so.connected && so.state != SoState::Connected { return if level == 0 { Err(ENOTCONN) } else { i(1500) }; }
                let (dst, dev) = (so.remote.ip.unmap(), so.bind_dev);
                let dev = if dev != 0 { dev } else if let IpAddr::V4(d) = dst { super::ip::route(n, &d, 0).map_or(0, |r| r.0) } else { 0 };
                i(n.ifp(dev).map_or(1500, |f| f.mtu as i32))
            }
            (41, 26) => i(so.v6only as i32),
            // IP_OPTIONS: none came. Not four zero bytes: sshd refuses connections
            // with IP options (they could be source routed)
            (0, 4) => Ok(Vec::new()),
            // SO_ORIGINAL_DST, IP6T_SO_ORIGINAL_DST
            (0 | 41, 80) => {
                let (l, r) = (so.local, so.remote);
                match super::ct::original(n, (l.ip.unmap(), l.port), (r.ip.unmap(), r.port)) { Some((ip, port)) => Ok(addr::encode_sockaddr(&SockAddr { ip, port }, level == 41)), None => Err(-2) }
            }
            // (a level nobody knows)
            _ if matches!(so.domain, Domain::Inet | Domain::Inet6) && !matches!(level, 0 | 1 | 6 | 41 | 58 | 255) => Err(EOPNOTSUPP),
            _ => Err(ENOPROTOOPT),
        }
    })
}

// ------------------------------------------------------------ raw / ping / packet

/// IP_MTU_DISCOVER (never in pieces), IP_TOS; IPV6_MTU_DISCOVER, IPV6_TCLASS.
fn manner(so: &Socket, v6: bool) -> (bool, u8) {
    if so.kept.is_empty() { return (false, 0); }
    let of = |l: i32, o: i32| so.kept.iter().find(|k| (k.0, k.1) == (l, o)).map_or(0, |k| k.2);
    if v6 { (of(41, 23) >= 2, of(41, 67).max(0) as u8) } else { (matches!(of(0, 10), 2 | 3), of(0, 1) as u8) }
}
fn too_large(n: &mut NetState, id: usize, dst: &SockAddr, dev: u32, data: &[u8]) {
    let dev = match dst.ip.unmap() { _ if dev != 0 => dev, IpAddr::V4(d) => super::ip::route(n, &d, 0).map_or(0, |r| r.0), IpAddr::V6(d) => super::ip6::route(n, &d, 0).map_or(0, |r| r.0) };
    let mtu = n.ifp(dev).map_or(1500, |i| i.mtu as u32);
    if let Some(so) = n.sockets.get_mut(&id) { super::errq::too_large(so, dst, mtu, data); }
}

/// `how`: time to live, type of service, not in pieces
fn raw_send(n: &mut NetState, id: usize, dst: IpAddr, data: &[u8], stype: u32, proto: u32, how: (u8, u8, bool), dev: u32, hdrincl: bool) -> Result<i64, i64> {
    let ping = stype == SOCK_DGRAM;
    let (ttl, tos, df) = how;
    let mut msg = data.to_vec();
    if ping {
        if msg.len() < 8 { return Err(EINVAL); }
        autobind(n, id, None)?;
        let port = n.sockets.get(&id).map(|s| s.local.port).unwrap_or(0);
        msg[4..6].copy_from_slice(&port.to_be_bytes());
    }
    match dst {
        IpAddr::V4(d) => {
            if hdrincl && stype == SOCK_RAW {
                if msg.len() < 20 { return Err(EINVAL); }
                let hl = ((msg[0] & 0xf) as usize) * 4;
                if hl < 20 || hl > msg.len() { return Err(EINVAL); }
                super::ip::output_whole(n, d, msg, hl, dev)?;
                return Ok(data.len() as i64);
            }
            if proto == 1 { msg[2] = 0; msg[3] = 0; let c = super::checksum(&msg); msg[2..4].copy_from_slice(&c.to_be_bytes()); }
            super::ip::output(n, None, d, proto as u8, &msg, super::ip::OutOpts { ttl, tos, df, ifindex: dev, ..Default::default() })?;
        }
        IpAddr::V6(d) => {
            let src = super::ip6::source_for(n, &d, dev).ok_or(super::ip::ENETUNREACH)?;
            if proto == 58 {
                msg[2] = 0; msg[3] = 0;
                let c = super::pseudo_checksum(&IpAddr::V6(src), &IpAddr::V6(d), 58, &msg);
                msg[2..4].copy_from_slice(&c.to_be_bytes());
            }
            super::ip6::output(n, Some(src), d, proto as u8, &msg, super::ip6::OutOpts6 { hops: ttl, ifindex: dev, quiet: false, tos, df })?;
        }
    }
    n.stats.icmp_out += 1;
    Ok(data.len() as i64)
}

/// Copy of every IP packet for SOCK_RAW sockets of that protocol.
pub fn raw_input(n: &mut NetState, idx: u32, src: &IpAddr, dst: &IpAddr, proto: u8, whole: &[u8], payload: &[u8]) {
    let v6 = src.is_v6();
    let ttl = whole[if v6 { 7 } else { 8 }];
    for id in n.raws.iter() {
        let Some(so) = n.sockets.get_mut(id) else { continue };
        if so.domain == Domain::Packet || so.proto != proto as u32 { continue; }
        if (so.domain == Domain::Inet6) != v6 { continue; }
        let mut data = if v6 { payload } else { whole };
        if let Some(f) = &so.filter { match f.keep(data, if v6 { 0x86dd } else { 0x800 }, 0) { 0 => continue, k => data = &data[..k.min(data.len())] } }
        let data = data.to_vec();
        so.queue(Datagram { from: SockAddr { ip: *src, port: 0 }, data, fds: Vec::new(), ifindex: idx, ttl, dst: *dst, at: 0, unix: None });
    }
}

/// ICMP echo reply for an unprivileged ping socket (id == local port).
pub fn ping_input(n: &mut NetState, idx: u32, src: &IpAddr, dst: &IpAddr, ttl: u8, id: u16, msg: &[u8]) {
    let v6 = src.is_v6();
    for sid in n.dgrams.iter() {
        let Some(so) = n.sockets.get_mut(sid) else { continue };
        if so.local.port != id || !((so.proto == 1 && !v6) || (so.proto == 58 && v6)) { continue; }
        so.queue(Datagram { from: SockAddr { ip: *src, port: 0 }, data: msg.to_vec(), fds: Vec::new(), ifindex: idx, ttl, dst: *dst, at: 0, unix: None });
    }
}

/// An IP packet without a link header, for AF_PACKET sockets. That of the
/// loopback interface is shown with one of zeroes, as on Linux.
pub fn packet_input_ip(n: &mut NetState, idx: u32, p: &[u8], header: bool) {
    if p.is_empty() || !n.raws.iter().any(|id| n.sockets.get(id).is_some_and(|s| s.domain == Domain::Packet)) { return; }
    let etype: u16 = if p[0] >> 4 == 6 { 0x86dd } else { 0x800 };
    let mut f = alloc::vec![0u8; 14 + p.len()];
    f[12..14].copy_from_slice(&etype.to_be_bytes());
    f[14..].copy_from_slice(p);
    packet_input_from(n, idx, &f, etype, if header { 0 } else { 14 });
}

/// What mmap of a packet socket shows: its ring.
pub fn ring(s: &SocketRef, len: u64) -> Option<Arc<crate::mm::shm::ShmObj>> { s.with(|n| n.sockets.get(&s.id).and_then(|so| so.pkt.mapped(len))) }

/// Deliver a link-layer frame to AF_PACKET sockets.
pub fn packet_input(n: &mut NetState, idx: u32, frame: &[u8], etype: u16) { packet_input_from(n, idx, frame, etype, 0) }

/// `skip`: what a raw socket does not get of the frame
fn packet_input_from(n: &mut NetState, idx: u32, frame: &[u8], etype: u16, skip: usize) { packet_seen(n, idx, frame, etype, skip, None, 0) }

/// A frame that goes out, for those who watch. `but`: the socket that sends it.
pub fn packet_output(n: &mut NetState, idx: u32, frame: &[u8], but: usize) {
    if frame.len() >= 14 { packet_seen(n, idx, frame, u16::from_be_bytes([frame[12], frame[13]]), 0, Some(super::packet::OUTGOING), but); }
}

fn packet_seen(n: &mut NetState, idx: u32, frame: &[u8], etype: u16, skip: usize, kind: Option<u8>, but: usize) {
    if n.raws.is_empty() { return; }
    let kind = kind.unwrap_or_else(|| super::packet::kind_of(n, idx, &frame[..6]));
    let sll = super::packet::sll(n, idx, etype, kind, frame[6..12].try_into().unwrap());
    let mut src6 = [0u8; 16];
    src6[..6].copy_from_slice(&frame[6..12]);
    let NetState { raws, sockets, .. } = n;
    for id in raws.iter() {
        let Some(so) = sockets.get_mut(id) else { continue };
        if so.domain != Domain::Packet { continue; }
        if so.pkt_proto != 0x0003 && so.pkt_proto != etype { continue; }
        if so.pkt_ifindex != 0 && so.pkt_ifindex != idx { continue; }
        // (what goes out is for those only that want all there is)
        if kind == super::packet::OUTGOING && so.pkt_proto != 3 || !so.pkt.wants(kind) || but == *id { continue; }
        let raw = so.stype == SOCK_RAW;
        let mut data = if raw { &frame[skip..] } else { &frame[14..] };
        let whole = data.len() as u32;
        if let Some(f) = &so.filter { match f.keep(data, etype, idx) { 0 => continue, k => data = &data[..k.min(data.len())] } }
        if so.pkt.has_ring() { so.pkt.take(raw, 14 - skip as u32, data, whole, &sll); continue; }
        let (data, before) = (if so.pkt.vnet { [&[0u8; 10][..], data].concat() } else { data.to_vec() }, so.rq.len());
        // (kept as time to live and destination: which kind it is, how long it was)
        so.queue(Datagram { from: SockAddr { ip: IpAddr::V6(src6), port: etype }, data, fds: Vec::new(), ifindex: idx, ttl: kind, dst: IpAddr::V4(whole.to_le_bytes()), at: 0, unix: None });
        let took = so.rq.len() > before;
        so.pkt.counts(took);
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
    // (a header of a virtio card in front that asks for nothing)
    let (data, front) = if so.pkt.vnet { if data.len() < 10 || data[1] != 0 { return Err(EINVAL); } (&data[10..], 10) } else { (data, 0) };
    if stype == SOCK_RAW { if n.if_output_of(idx, data, id) { Ok((data.len() + front) as i64) } else { Err(-100) } }
    else if super::ether::output_raw(n, idx, dmac, proto, data) { Ok(data.len() as i64) } else { Err(-100) }
}
