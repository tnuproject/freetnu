//! Local sockets without the kernel lock: bytes and messages between programs
//! of this machine, as X, Wayland, D-Bus and most services have them all the
//! time. Descriptors that come along, names, credentials: the long way.
use super::{fetch, file, give, give_all, grab, Done, End, Late, Quick};
use crate::fs::file::{FileKind, OpenFile, O_NONBLOCK};
use crate::net::{socket::*, tcp, unix, NetState};
use alloc::vec::Vec;
use core::sync::atomic::Ordering::Relaxed;

/// Pieces of the program's memory: where, how long.
pub type Parts<'a> = &'a [[u64; 2]];
const PIECES: usize = 8;
const MOST: u64 = 1 << 20;

/// With the sockets of the network this one is in.
fn with<R>(s: &SockHandle, f: impl FnOnce(&mut NetState) -> Option<R>) -> Option<R> {
    if s.netlink { return None; }
    s.now(f)
}
/// Somebody may wait for the socket: something came, or there is room.
fn told(r: i64, id: usize) -> End { if crate::proc::stamp(unix::stamp_of(id)) || crate::syscall::uring::any() { Late(r) } else { Done(r) } }
fn all(p: Parts) -> Option<usize> { let mut n = 0u64; for x in p { if x[1] > MOST { return None; } n += x[1]; } (n <= MOST).then_some(n as usize) }

/// `n` bytes of the program, from place `at` in the pieces on.
fn gather(to: *mut u8, p: Parts, mut at: usize, n: usize) -> bool {
    let mut done = 0;
    for x in p {
        let len = x[1] as usize;
        if at >= len { at -= len; continue; }
        let k = (len - at).min(n - done);
        if !fetch(unsafe { to.add(done) }, x[0] + at as u64, k) { return false; }
        (done, at) = (done + k, 0);
        if done == n { break; }
    }
    done == n
}
/// The first `n` of these bytes to the program.
fn scatter(p: Parts, (a, b): (&[u8], &[u8]), n: usize) -> bool {
    let mut done = 0;
    for x in p {
        let mut left = (x[1] as usize).min(n - done);
        let mut to = x[0];
        while left > 0 {
            let s = if done < a.len() { &a[done..] } else { &b[done - a.len()..] };
            let k = left.min(s.len());
            if k == 0 || !give(to, s.as_ptr(), k) { return false; }
            (done, to, left) = (done + k, to + k as u64, left - k);
        }
    }
    done == n
}

pub fn send(q: &Quick, g: &mut OpenFile, p: Parts, flags: u32) -> Option<End> {
    let FileKind::Socket(s) = &g.kind else { return None };
    if flags & !(MSG_NOSIGNAL | MSG_DONTWAIT) != 0 || crate::fs::owner::WATCHED.load(Relaxed) != 0 { return None; }
    let len = all(p)?;
    let cred = (q.numbers[0], q.numbers[6], q.numbers[7]);
    let quick = g.flags & O_NONBLOCK != 0 || flags & MSG_DONTWAIT != 0;
    let (r, to) = with(s, |n| {
        let so = n.sockets.get(&s.id)?;
        if so.shut_wr { return None; }
        if matches!(so.domain, Domain::Inet | Domain::Inet6) && so.stype == SOCK_STREAM && so.state == SoState::Connected {
            return tcp::quick_send(n, s.id, len, quick, |b, at, n| gather(b, p, at, n)).map(|(k, to)| (k as i64, to));
        }
        if so.domain != Domain::Unix { return None; }
        let (to, stype) = (so.peer?, so.stype);
        let from = if stype == SOCK_STREAM { None } else { so.unix_path.clone() };
        let peer = n.sockets.get_mut(&to)?;
        if peer.shut_rd || peer.peer_closed { return None; }
        let room = if stype == SOCK_STREAM { unix::room(peer) } else { if len > peer.rcvbuf { return None; } if peer.rq_bytes < peer.rcvbuf { usize::MAX } else { 0 } };
        if room == 0 { return if quick { Some((-11, to)) } else { None }; }
        let k = if quick { room.min(len) } else { len };
        if stype == SOCK_STREAM {
            if k == 0 { return None; }
            if !peer.stream.reserve(k) || !peer.stream.fill(k, |b, at, n| gather(b, p, at, n)) { return None; }
            unix::came(peer, k, cred);
        } else {
            let mut d: Vec<u8> = Vec::new();
            if d.try_reserve_exact(k).is_err() || !gather(d.as_mut_ptr(), p, 0, k) { return None; }
            unsafe { d.set_len(k); }
            unix::message(peer, d, from, Vec::new(), cred);
        }
        Some((k as i64, to))
    })?;
    if r != len as i64 { g.wr_seq += 1; }
    Some(if r < 0 { Done(r) } else { told(r, to) })
}

/// `msg`: a header to fill in, if there is one, and whether it has room for
/// the sender's name.
pub fn recv(g: &mut OpenFile, p: Parts, flags: u32, msg: Option<(u64, bool)>) -> Option<End> {
    let FileKind::Socket(s) = &g.kind else { return None };
    // (MSG_CMSG_CLOEXEC is for descriptors)
    if flags & !(MSG_NOSIGNAL | MSG_DONTWAIT | 0x4000_0000) != 0 || crate::fs::owner::WATCHED.load(Relaxed) != 0 { return None; }
    let len = all(p)?;
    let quick = g.flags & O_NONBLOCK != 0 || flags & MSG_DONTWAIT != 0;
    let head = |named: bool| match msg {
        None => true,
        Some((_, true)) if named => false,
        Some((m, name)) => (!name || give_all(m + 8, &0u32)) && give_all(m + 40, &0u64) && give_all(m + 48, &0u32),
    };
    let (r, whom) = with(s, |n| {
        let so = n.sockets.get_mut(&s.id)?;
        if matches!(so.domain, Domain::Inet | Domain::Inet6) && so.stype == SOCK_STREAM {
            if so.state != SoState::Connected || so.want != 0 || so.error != 0 || so.shut_rd || so.peek_off.is_some() || !head(false) { return None; }
            return match tcp::quick_recv(n, s.id, len, |b, k| scatter(p, b, k))? { Ok((k, from)) => Some((k as i64, from)), Err(()) => quick.then_some((-11, 0)) };
        }
        if so.domain != Domain::Unix || so.state == SoState::Listening || so.want != 0 || so.passcred || !so.unix_fds.is_empty() { return None; }
        let none = |so: &Socket| if so.error != 0 { None } else if so.peer_closed || so.shut_rd { (so.stype == SOCK_STREAM && head(false)).then_some((0, s.id)) } else if so.peer.is_some() && quick { Some((-11, 0)) } else { None };
        if so.stype == SOCK_STREAM {
            if so.stream.is_empty() { return none(so); }
            let k = len.min(so.stream.len());
            if k == 0 || !scatter(p, so.stream.as_slices(), k) || !head(false) { return None; }
            unix::took(so, k);
            return Some((k as i64, s.id));
        }
        let Some(d) = so.rq.front() else { return none(so) };
        if d.data.len() > len || !d.fds.is_empty() || !scatter(p, (&d.data, &[]), d.data.len()) || !head(d.unix.as_ref().is_some_and(|u| u.0.is_some())) { return None; }
        let k = d.data.len();
        so.rq.pop_front();
        so.rq_bytes = so.rq_bytes.saturating_sub(k);
        Some((k as i64, s.id))
    })?;
    g.rd_seq += 1;
    Some(if r < 0 { Done(r) } else {
        // (what the other end still held came in at once: somebody else may wait for it here)
        let more = whom != s.id && crate::proc::stamp(unix::stamp_of(s.id));
        match told(r, whom) { Done(r) if more => Late(r), e => e }
    })
}

/// The pieces in a msghdr, or of readv and writev; how many.
fn pieces(iov: u64, n: u64, p: &mut [[u64; 2]; PIECES]) -> Option<usize> {
    (n <= PIECES as u64 && fetch(p.as_mut_ptr() as *mut u8, iov, n as usize * 16)).then_some(n as usize)
}
fn on<R>(q: &Quick, fd: u64, f: impl FnOnce(&mut OpenFile) -> Option<R>) -> Option<R> {
    let o = file(q, fd)?;
    let mut g = grab(&o)?;
    if !matches!(g.kind, FileKind::Socket(_)) || g.flags & crate::fs::file::O_PATH != 0 || g.busy { return None; }
    f(&mut g)
}
/// sendto and recvfrom without an address, writev and readv
pub fn plain(q: &Quick, fd: u64, at: u64, len: u64, flags: u32, out: bool) -> Option<End> { on(q, fd, |g| if out { send(q, g, &[[at, len]], flags) } else { recv(g, &[[at, len]], flags, None) }) }
pub fn vector(q: &Quick, fd: u64, iov: u64, n: u64, out: bool) -> Option<End> {
    on(q, fd, |g| { let mut p = [[0; 2]; PIECES]; let n = pieces(iov, n, &mut p)?; if out { send(q, g, &p[..n], 0) } else { recv(g, &p[..n], 0, None) } })
}
/// sendmsg, recvmsg
pub fn message(q: &Quick, fd: u64, msg: u64, flags: u32, out: bool) -> Option<End> {
    on(q, fd, |g| {
        let (mut h, mut p) = ([0u64; 7], [[0; 2]; PIECES]);
        if !fetch(h.as_mut_ptr() as *mut u8, msg, 56) { return None; }
        let n = pieces(h[2], h[3], &mut p)?;
        if out { if h[0] != 0 && h[1] as u32 != 0 || h[4] != 0 && h[5] != 0 { return None; } return send(q, g, &p[..n], flags); }
        recv(g, &p[..n], flags, Some((msg, h[0] != 0)))
    })
}
