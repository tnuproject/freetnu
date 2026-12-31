//! AF_UNIX (local) sockets: stream, datagram and seqpacket, filesystem and
//! abstract names, socketpair, SO_PEERCRED, SCM_RIGHTS descriptor passing and
//! SCM_CREDENTIALS.
use super::socket::{Cred, Datagram, Domain, RecvResult, SoState, EAGAIN, EINVAL, ENOTCONN, SOCK_DGRAM, SOCK_STREAM};
use super::{NetState, SockAddr};
use crate::fs::file::{FileRef, POLLHUP, POLLIN, POLLOUT};
use alloc::string::String;
use alloc::vec::Vec;

const ECONNREFUSED: i64 = -111;
const EADDRINUSE: i64 = -98;
const EPIPE: i64 = -32;
const ECONNRESET: i64 = -104;
const STREAM_CAP: usize = 256 * 1024;

fn parse_path(sa: &[u8]) -> Result<String, i64> {
    if sa.len() < 3 { return Err(EINVAL); }
    let p = &sa[2..];
    if p[0] == 0 {
        // abstract namespace
        let name: Vec<u8> = p[1..].to_vec();
        let name = String::from_utf8_lossy(&name);
        let name = name.trim_end_matches('\0');
        // (another network's have its number in front)
        return Ok(match super::mine() { Some(n) => alloc::format!("@\x01{}\x01{}", n.id, name), None => alloc::format!("@{}", name) });
    }
    let end = p.iter().position(|&c| c == 0).unwrap_or(p.len());
    // ('@' marks an abstract name here)
    core::str::from_utf8(&p[..end]).map(|s| if s.starts_with('@') { alloc::format!("./{}", s) } else { String::from(s) }).map_err(|_| EINVAL)
}

/// sockaddr_un for a (possibly unnamed) socket.
pub fn sockaddr(path: Option<String>) -> Vec<u8> {
    let mut b = alloc::vec![1u8, 0];
    if let Some(p) = path {
        if let Some(a) = p.strip_prefix('@') { let a = a.strip_prefix('\x01').and_then(|x| x.split_once('\x01')).map_or(a, |x| x.1); b.push(0); b.extend_from_slice(a.as_bytes()); }
        else { b.extend_from_slice(p.as_bytes()); b.push(0); } // as it was bound
    }
    b
}

fn resolve(path: &str, follow: bool) -> Result<crate::syscall::At, i64> { crate::syscall::resolve_at(crate::syscall::AT_FDCWD, path, follow) }

pub fn bind(n: &mut NetState, id: usize, sa: &[u8]) -> i64 {
    // no name at all: an abstract one of the kernel's choice
    let taken = n.sockets.get(&id).is_some_and(|s| s.bound);
    if taken && sa.len() == 2 { return 0; }
    let path = if sa.len() == 2 { alloc::format!("@{:05x}", id & 0xfffff) } else { match parse_path(sa) { Ok(p) => p, Err(e) => return e } };
    if taken { return EINVAL; }
    if path.starts_with('@') {
        if n.sockets.values().any(|s| s.domain == Domain::Unix && s.unix_path.as_deref() == Some(path.as_str())) { return EADDRINUSE; }
    } else {
        let (uid, gid, mode) = n.sockets.get(&id).map(|s| (s.uid, s.gid, s.mode)).unwrap_or((0, 0, 0o777));
        let mode = mode & !crate::proc::with_current(|p| p.umask);
        let made = resolve(&path, false).and_then(|at| { let x = at.creatable()?; crate::landlock::entry(&at, crate::landlock::MAKE_SOCK)?; Ok(x) }).and_then(|(d, name)| crate::fs::vfs::create_in(&d, &name, crate::fs::vfs::Kind::Socket(id), mode, uid, gid));
        if let Err(e) = made { return if e == -17 { EADDRINUSE } else { e }; }
    }
    let Some(so) = n.sockets.get_mut(&id) else { return -9 };
    so.unix_path = Some(path);
    so.bound = true;
    0
}

pub fn listen(n: &mut NetState, id: usize, backlog: i32) -> i64 {
    let Some(so) = n.sockets.get_mut(&id) else { return -9 };
    if so.stype == SOCK_DGRAM { return -95; }
    if !so.bound { return EINVAL; }
    so.state = SoState::Listening;
    so.backlog = super::socket::backlog(backlog);
    0
}

fn find_bound(n: &NetState, path: &str, stype: u32) -> Result<usize, i64> {
    let id = if !path.starts_with('@') {
        let node = resolve(path, true).and_then(|a| a.node())?;
        let (uid, gid) = crate::syscall::creds();
        if !crate::fs::vfs::access(&node, uid, gid, 2) { return Err(-13); }
        let kind = match node.inner.lock().kind { crate::fs::vfs::Kind::Socket(id) => Some(id), _ => None };
        kind.filter(|id| n.sockets.contains_key(id)).ok_or(ECONNREFUSED)? // no socket, or whose owner is gone
    } else { n.sockets.iter().find(|(_, s)| s.domain == Domain::Unix && s.unix_path.as_deref() == Some(path)).map(|(k, _)| *k).ok_or(ECONNREFUSED)? };
    if path.starts_with('@') && n.sockets.get(&id).is_some_and(|s| crate::landlock::outside(&crate::landlock::mine(), &s.land, crate::landlock::ABSTRACT)) { return Err(-1); }
    if n.sockets.get(&id).is_some_and(|s| s.stype != stype) { return Err(-91); } // EPROTOTYPE
    Ok(id)
}

pub fn connect(n: &mut NetState, id: usize, sa: &[u8]) -> Result<i64, i64> {
    let (stype, uid, pid, gid) = { let s = n.sockets.get(&id).ok_or(-9i64)?; (s.stype, s.uid, s.pid, s.gid) };
    if stype == SOCK_DGRAM && sa.len() >= 2 && sa[..2] == [0, 0] {
        // AF_UNSPEC: no longer connected
        let so = n.sockets.get_mut(&id).unwrap();
        so.peer = None; so.connected = false; so.state = SoState::Idle;
        return Ok(0);
    }
    let path = parse_path(sa)?;
    let target = find_bound(n, &path, stype)?;
    if stype == SOCK_DGRAM {
        let so = n.sockets.get_mut(&id).unwrap();
        so.peer = Some(target);
        so.connected = true;
        so.state = SoState::Connected;
        return Ok(0);
    }
    if n.sockets.get(&id).map(|s| s.state == SoState::Connected).unwrap_or(false) { return Err(super::socket::EISCONN); }
    let (tstate, ttype, tq, tbl, tcred, passcred) = { let t = n.sockets.get(&target).unwrap(); (t.state, t.stype, t.accept_q.len(), t.backlog, (t.pid, t.uid, t.gid), t.passcred) };
    if tstate != SoState::Listening || ttype != stype || n.sockets.get(&target).is_some_and(|t| t.shut_rd) { return Err(ECONNREFUSED); }
    if tq >= tbl * 2 + 4 { return Err(EAGAIN); }
    // server side endpoint, queued for accept()
    let sid = n.new_socket(Domain::Unix, stype, 0, tcred.1);
    let tpath = n.sockets.get(&target).and_then(|t| t.unix_path.clone());
    {
        let s = n.sockets.get_mut(&sid).unwrap();
        s.peer = Some(id); s.state = SoState::Connected; s.connected = true; s.unix_path = tpath; s.listen_parent = Some(target);
        s.peer_cred = (pid, uid, gid);
        s.pid = tcred.0; s.gid = tcred.2; s.passcred = passcred;
    }
    {
        let c = n.sockets.get_mut(&id).unwrap();
        c.peer = Some(sid); c.state = SoState::Connected; c.connected = true;
        c.peer_cred = tcred;
    }
    n.sockets.get_mut(&target).unwrap().accept_q.push_back(sid);
    crate::proc::stamp(stamp_of(target));
    Ok(0)
}

pub fn socketpair(n: &mut NetState, stype: u32, uid: u32, pid: u32, gid: u32) -> (usize, usize) {
    let a = n.new_socket(Domain::Unix, stype, 0, uid);
    let b = n.new_socket(Domain::Unix, stype, 0, uid);
    for (x, y) in [(a, b), (b, a)] {
        let s = n.sockets.get_mut(&x).unwrap();
        s.peer = Some(y); s.state = SoState::Connected; s.connected = true; s.refs = 1; s.pid = pid; s.gid = gid;
        s.peer_cred = (pid, uid, gid);
    }
    (a, b)
}

/// `whole`: who writes waits, and does so for all of it: once there is room it
/// is taken at one go, as with pipes (fs/file.rs).
pub fn send(n: &mut NetState, id: usize, data: &[u8], to: Option<&[u8]>, fds: Vec<FileRef>, cred: Cred, whole: bool) -> Result<i64, i64> {
    let so = n.sockets.get(&id).ok_or(-9i64)?;
    if so.shut_wr { return Err(EPIPE); }
    let stype = so.stype;
    let from = so.unix_path.clone();
    let target = match to {
        Some(t) if t.len() > 2 && stype == SOCK_DGRAM => { let p = parse_path(t)?; find_bound(n, &p, stype)? }
        _ => match so.peer { Some(p) => p, None => return Err(match (so.peer_closed, stype == SOCK_DGRAM) { (true, true) => ECONNREFUSED, (true, false) => EPIPE, _ => ENOTCONN }) },
    };
    crate::proc::stamp(stamp_of(target));
    let Some(peer) = n.sockets.get_mut(&target) else { return Err(if stype == SOCK_DGRAM { ECONNREFUSED } else { EPIPE }) };
    if peer.shut_rd || peer.peer_closed && stype != SOCK_DGRAM { return Err(EPIPE); }
    if stype == SOCK_STREAM {
        let space = room(peer);
        if space == 0 { return Err(EAGAIN); }
        let k = if whole { data.len() } else { space.min(data.len()) };
        let at = peer.stream_read + peer.stream.len() as u64;
        if !peer.stream.extend(&data[..k]) { return Err(-105); } // ENOBUFS
        // (they travel with bytes: without any, nothing is sent)
        if !fds.is_empty() && k > 0 { peer.unix_fds.push_back((at, at + k as u64, fds)); }
        if k > 0 { came(peer, k, cred); }
        Ok(k as i64)
    } else {
        if data.len() > peer.rcvbuf { return Err(-90); } // EMSGSIZE
        // (the last one may go over: poll says "room" by the same measure)
        if peer.rq_bytes >= peer.rcvbuf { return Err(EAGAIN); }
        message(peer, data.to_vec(), from, fds, cred);
        Ok(data.len() as i64)
    }
}

/// How much goes into the stream of `so` now.
pub fn room(so: &super::socket::Socket) -> usize { STREAM_CAP.max(so.want).saturating_sub(so.stream.len()) }
/// The last `k` bytes in its stream are of `cred`.
pub fn came(so: &mut super::socket::Socket, k: usize, cred: Cred) {
    let end = so.stream_read + so.stream.len() as u64;
    match so.unix_creds.back_mut() { Some(l) if l.1 == cred && k > 0 => l.0 = end, _ => so.unix_creds.push_back((end, cred)) }
}
/// The first `k` bytes of it were read.
pub fn took(so: &mut super::socket::Socket, k: usize) {
    so.looked(k, false);
    so.stream.drop_front(k);
    so.stream_read += k as u64;
    while so.unix_creds.front().is_some_and(|c| c.0 <= so.stream_read) { so.unix_creds.pop_front(); }
}
pub fn message(so: &mut super::socket::Socket, data: Vec<u8>, from: Option<String>, fds: Vec<FileRef>, cred: Cred) {
    so.rq_bytes += data.len();
    so.rq.push_back(Datagram { from: SockAddr::any4(), data, fds, ifindex: 0, ttl: 0, dst: super::IpAddr::V4([0; 4]), at: crate::time::now_ns(), unix: Some((from, cred)) });
}

pub fn recv(n: &mut NetState, id: usize, buf: &mut [u8], flags: u32) -> Result<RecvResult, i64> {
    let peek = flags & super::socket::MSG_PEEK != 0;
    let so = n.sockets.get_mut(&id).ok_or(-9i64)?;
    if so.state == SoState::Listening { return Err(EINVAL); }
    if so.stype == SOCK_STREAM {
        if so.stream.is_empty() {
            if so.error != 0 { return Err(core::mem::take(&mut so.error)); }
            if so.peer_closed || so.shut_rd { return Ok(RecvResult { n: 0, from: None, fds: Vec::new(), truncated: false, pktinfo: None, hops: None, cred: None, more: Vec::new() }); }
            if so.peer.is_none() { return Err(ENOTCONN); }
            return Err(EAGAIN);
        }
        let skip = if peek { so.peek_off.unwrap_or(0) } else { 0 };
        if skip >= so.stream.len() { return Err(EAGAIN); }
        let mut k = buf.len().min(so.stream.len() - skip);
        // descriptors come with the bytes they were sent with, not with those
        // before; one call takes those of one message and stops at its end
        let with_fds = match so.unix_fds.front() {
            Some(&(start, end, _)) if skip == 0 && start < so.stream_read + k as u64 => { k = k.min((end - so.stream_read) as usize); k > 0 }
            _ => false,
        };
        // and one call never mixes the bytes of two senders, if it is to tell
        let cred = if so.passcred { so.unix_creds.front().copied() } else { None };
        if let Some((end, _)) = cred.filter(|_| skip == 0) { k = k.min((end - so.stream_read) as usize); }
        let (a, b) = so.stream.as_slices();
        let first = k.min(a.len().saturating_sub(skip));
        buf[..first].copy_from_slice(&a[skip.min(a.len())..][..first]);
        buf[first..k].copy_from_slice(&b[skip.saturating_sub(a.len())..][..k - first]);
        let mut fds = Vec::new();
        if peek { so.looked(k, true); } else {
            took(so, k);
            if with_fds { fds = so.unix_fds.pop_front().map(|f| f.2).unwrap_or_default(); }
        }
        return Ok(RecvResult { n: k as i64, from: None, fds, truncated: false, pktinfo: None, hops: None, cred: cred.map(|c| c.1), more: Vec::new() });
    }
    let Some(d) = (if peek { so.rq.front().map(|d| Datagram { from: d.from, data: d.data.clone(), fds: Vec::new(), ifindex: d.ifindex, ttl: 0, dst: d.dst, at: d.at, unix: d.unix.clone() }) } else { so.rq.pop_front() }) else {
        if so.error != 0 { return Err(core::mem::take(&mut so.error)); }
        if so.stype != SOCK_DGRAM && so.peer.is_none() && !so.peer_closed { return Err(ENOTCONN); }
        if (so.peer_closed || so.shut_rd) && so.stype != SOCK_DGRAM { return Ok(RecvResult { n: 0, from: None, fds: Vec::new(), truncated: false, pktinfo: None, hops: None, cred: None, more: Vec::new() }); }
        return Err(EAGAIN);
    };
    if !peek { so.rq_bytes = so.rq_bytes.saturating_sub(d.data.len()); }
    let (path, cred) = d.unix.unwrap_or((None, (0, 0, 0)));
    let data = &d.data[..];
    let k = data.len().min(buf.len());
    buf[..k].copy_from_slice(&data[..k]);
    let total = data.len();
    Ok(RecvResult { n: if flags & super::socket::MSG_TRUNC != 0 { total as i64 } else { k as i64 }, from: Some(path.map_or(Vec::new(), |p| sockaddr(Some(p)))), fds: d.fds, truncated: k < total, pktinfo: None, hops: None, cred: so.passcred.then_some(cred), more: super::socket::stamp(so, d.at).into_iter().collect() })
}

pub fn poll(n: &NetState, id: usize) -> u16 {
    let Some(so) = n.sockets.get(&id) else { return POLLHUP };
    let mut r = 0;
    if so.state == SoState::Listening {
        if !so.accept_q.is_empty() { r |= POLLIN; }
        return r | super::socket::ends(so.shut_rd, so.shut_wr);
    }
    let peer = so.peer.and_then(|p| n.sockets.get(&p));
    // a write fails at once: this side shut it down, or the other one its reads
    let shut = so.shut_wr || peer.is_some_and(|p| p.shut_rd);
    let full = |p: &super::socket::Socket| if so.stype == SOCK_STREAM { p.stream.len() >= STREAM_CAP.max(p.want) } else { p.rq_bytes >= p.rcvbuf };
    if shut || !peer.is_some_and(full) { r |= POLLOUT; }
    if so.stype == SOCK_DGRAM {
        if !so.rq.is_empty() { r |= POLLIN; }
        return r | super::socket::ends(so.shut_rd, so.shut_wr);
    }
    let over = so.peer_closed || so.shut_rd;
    if so.stype == SOCK_STREAM {
        if so.stream.len() >= so.lowat { r |= POLLIN; }
        if so.want != 0 && (so.stream.len() >= so.want || over || !so.unix_fds.is_empty()) { r |= crate::fs::file::POLL_ALL; }
    } else if !so.rq.is_empty() { r |= POLLIN; }
    // (only half closed: no hang-up while we can still answer)
    if peer.is_none() { r |= POLLHUP; }
    r | super::socket::ends(over, shut)
}

pub fn shutdown_write(n: &mut NetState, id: usize) {
    let peer = n.sockets.get(&id).filter(|s| s.stype != SOCK_DGRAM).and_then(|s| s.peer);
    if let Some(p) = peer { if let Some(ps) = n.sockets.get_mut(&p) { ps.peer_closed = true; } }
}

/// `accept`: connections to it that nobody took.
pub fn close(n: &mut NetState, id: usize, accept: Vec<usize>) {
    let (peer, path, unread) = match n.sockets.get_mut(&id) {
        Some(s) => (s.peer, s.unix_path.clone(), !s.stream.is_empty() || !s.rq.is_empty()),
        None => return,
    };
    if let Some(p) = peer {
        if let Some(ps) = n.sockets.get_mut(&p) {
            ps.peer_closed = true;
            // it still knows who it was, and hears if something was not read
            if ps.stype != SOCK_DGRAM { ps.peer = None; ps.peer_was = Some(path.clone()); if unread { ps.error = ECONNRESET; } }
        }
    }
    // unaccepted connections of a listener
    for c in accept {
        let cp = n.sockets.get(&c).and_then(|s| s.peer);
        if let Some(cp) = cp { if let Some(s) = n.sockets.get_mut(&cp) { s.peer_closed = true; s.peer = None; s.peer_was = Some(path.clone()); s.error = ECONNRESET; } }
        n.sockets.remove(&c);
    }
    // a listening/bound socket leaves its filesystem entry behind (like Unix);
    // datagram receivers drop their peers' association
    let is_listener = n.sockets.get(&id).map(|s| s.state == SoState::Listening || s.stype == SOCK_DGRAM).unwrap_or(false);
    if is_listener {
        for s in n.sockets.values_mut() { if s.peer == Some(id) { s.peer = None; s.peer_closed = true; } }
    }
}

pub fn stamp_of(id: usize) -> u16 { crate::proc::stamp_of((id as u64) << 1 | 1) }

/// The counters (proc::STAMPS) of a local socket: its own and its peer's (a
/// writer waits for room there). `connect` and `send` tell the socket they
/// reach. The other families have one for all: something arrived, or a timer
/// of a connection ran out.
pub fn stamps(s: &super::socket::SocketRef, on: &mut Vec<u16>) -> bool {
    s.with(|n| {
        let Some(so) = n.sockets.get(&s.id) else { return false };
        if so.domain != Domain::Unix { on.push(crate::proc::stamp_of(crate::proc::thing::NET)); if so.stype == SOCK_STREAM { on.push(stamp_of(s.id)); } return true; }
        on.push(stamp_of(s.id));
        if let Some(peer) = so.peer { on.push(stamp_of(peer)); }
        true
    })
}
