//! BSD socket system calls.
use super::*;
use crate::proc::cred::CAP_NET_BIND_SERVICE;
use crate::fs::file::{self, FileKind, O_NONBLOCK, POLLIN, POLLOUT};
use crate::net::socket::{self, SockHandle, SocketRef, SOCK_CLOEXEC, SOCK_NONBLOCK};
use crate::proc::Block;
use alloc::sync::Arc;

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i64 {
    match n {
        41 => sys_socket(a as u16, b as u32, c as u32),
        42 => sys_connect(tf, a, b, c),
        43 => sys_accept(tf, a, b, c, 0),
        288 => sys_accept(tf, a, b, c, d as u32),
        44 => sys_sendto(tf, a, b, c, d as u32, e, f),
        45 => sys_recvfrom(tf, a, b, c, d as u32, e, f),
        46 => sys_sendmsg(tf, a, b, c as u32),
        47 => sys_recvmsg(tf, a, b, c as u32),
        48 => with_sock(a, |s| socket::shutdown(&s, b as u32)),
        49 => with_sock(a, |s| match addr_arg(b, c) { Ok(sa) => socket::bind(&s, &sa, net_uid(CAP_NET_BIND_SERVICE)), Err(e) => e }),
        50 => with_sock(a, |s| socket::listen(&s, b as i32)),
        51 | 52 => with_sock(a, |s| match socket::sockname(&s, n == 52) { Ok(v) => write_addr(&v, b, c), Err(e) => e }),
        53 => sys_socketpair(a as u16, b as u32, c as u32, d),
        54 if (e as i32) < 0 => EINVAL,
        54 => with_sock(a, |s| match uslice(d, (e as u32 as usize).min(256)) { Ok(v) => socket::setsockopt(&s, b as i32, c as i32, v), Err(e) => e }),
        55 => with_sock(a, |s| match get::<i32>(e) { Ok(l) if l < 0 => EINVAL, Ok(_) => match socket::getsockopt(&s, b as i32, c as i32, get::<i32>(d).ok()) { Ok(v) => write_opt(&v, d, e), Err(e) => e }, Err(e) => e }),
        299 => match timespec_ns(e) { Ok(_) => sys_recvmmsg(tf, a, b, c as u32, d as u32), Err(e) => e },
        307 => sys_sendmmsg(tf, a, b, c as u32, d as u32),
        _ => ENOSYS,
    }
}

fn sock_of(fd: u64) -> Result<(FileRef, SocketRef), i64> {
    let f = get_fd(fd)?;
    let s = match &f.lock().kind { FileKind::Socket(s) => s.clone(), _ => return Err(ENOTSOCK) };
    Ok((f, s))
}

fn with_sock(fd: u64, op: impl FnOnce(SocketRef) -> i64) -> i64 {
    match sock_of(fd) { Ok((_, s)) => op(s), Err(e) => e }
}

/// The address a program gives.
fn addr_arg(ptr: u64, len: u64) -> Result<alloc::vec::Vec<u8>, i64> {
    if len as u32 > 128 { return Err(EINVAL); }
    uslice(ptr, len as u32 as usize).map(|v| v.to_vec())
}

fn write_addr(v: &[u8], ptr: u64, lenp: u64) -> i64 {
    let len: i32 = match get(lenp) { Ok(l) => l, Err(e) => return e };
    if len < 0 { return EINVAL; }
    let k = v.len().min(len as usize);
    if k > 0 { if let Err(e) = put_bytes(ptr, &v[..k]) { return e; } }
    match put(lenp, v.len() as u32) { Ok(()) => 0, Err(e) => e }
}

fn write_opt(v: &[u8], ptr: u64, lenp: u64) -> i64 {
    let len: u32 = match get(lenp) { Ok(l) => l, Err(e) => return e };
    let k = v.len().min(len as usize);
    if let Err(e) = put_bytes(ptr, &v[..k]) { return e; }
    match put(lenp, k as u32) { Ok(()) => 0, Err(e) => e }
}

fn new_sock_fd(s: SocketRef, flags: u32) -> i64 {
    let f = file::new_file(FileKind::Socket(s), file::O_RDWR | if flags & SOCK_NONBLOCK != 0 { O_NONBLOCK } else { 0 }, "");
    alloc_fd(f, flags & SOCK_CLOEXEC != 0)
}

/// The network code asks for uid 0: what a capability gives.
pub(super) fn net_uid(cap: u32) -> u32 { if net_capable(cap) { 0 } else { effective().0.max(1) } }

/// A capability over the network the caller is in.
pub fn net_capable(cap: u32) -> bool { proc::with_current(|p| match &p.ns.net { Some(n) => p.ns_capable(&n.owner, cap), None => p.capable(cap) }) }
/// The same for the network of a socket, wherever the caller is now.
pub fn admin_of(ns: &crate::net::NetNsRef) -> bool { use crate::proc::cred::CAP_NET_ADMIN; proc::with_current(|p| match ns { Some(n) => p.ns_capable(&n.owner, CAP_NET_ADMIN), None => p.capable(CAP_NET_ADMIN) }) }
/// May the caller change the network?
pub fn net_admin() -> bool { net_capable(crate::proc::cred::CAP_NET_ADMIN) }

fn sock_creds() -> socket::Creds { let (uid, gid) = effective(); socket::Creds { uid, gid, pid: proc::with_current(|p| p.tgid) } }

fn sys_socket(domain: u16, ty: u32, proto: u32) -> i64 {
    match socket::create(domain, ty, proto, &sock_creds()) { Ok(s) => new_sock_fd(s, ty), Err(e) => e }
}

fn sys_socketpair(domain: u16, ty: u32, proto: u32, out: u64) -> i64 {
    if ty & !0xf & !(SOCK_NONBLOCK | SOCK_CLOEXEC) != 0 { return EINVAL; }
    if let Err(e) = check(out, 8, true) { return e; }
    let c = sock_creds();
    // (what cannot be made at all says so first)
    if let Err(e) = socket::create(domain, ty, proto, &c) { return e; }
    if domain != crate::net::addr::AF_UNIX { return EOPNOTSUPP; }
    let ty = if ty & 0xf == 3 { ty & !0xf | 2 } else { ty };
    let (a, b) = crate::net::with(|n| crate::net::unix::socketpair(n, ty & 0xf, c.uid, c.pid, c.gid));
    let fa = new_sock_fd(Arc::new(SockHandle { id: a, netlink: false, ns: None }), ty);
    if fa < 0 { return fa; }
    let fb = new_sock_fd(Arc::new(SockHandle { id: b, netlink: false, ns: None }), ty);
    if fb < 0 { close_fd(fa as u64); return fb; }
    let _ = put(out, [fa as i32, fb as i32]);
    0
}

fn nonblock(f: &FileRef) -> bool { f.lock().flags & O_NONBLOCK != 0 }

fn sys_connect(tf: &mut TrapFrame, fd: u64, sa: u64, len: u64) -> i64 {
    let (f, s) = match sock_of(fd) { Ok(x) => x, Err(e) => return e };
    let addr = match addr_arg(sa, len) { Ok(v) => v, Err(e) => return e };
    let nb = nonblock(&f);
    match socket::connect(&s, &addr, nb) {
        Io::Done(r) => r,
        Io::Block(_) => {
            // wait for the handshake; the restarted call reports the result
            // (after SO_SNDTIMEO it goes on by itself)
            match wait_on(tf, Block::Files(alloc::vec![(f, POLLOUT)], 0)) { EAGAIN => socket::EINPROGRESS, r => r }
        }
    }
}

fn sys_accept(tf: &mut TrapFrame, fd: u64, sa: u64, lenp: u64, flags: u32) -> i64 {
    if flags & !0x80800 != 0 { return EINVAL; } // SOCK_NONBLOCK, SOCK_CLOEXEC
    let (f, s) = match sock_of(fd) { Ok(x) => x, Err(e) => return e };
    let r = socket::accept(&s);
    f.lock().rd_seq += 1;
    match r {
        Ok(Some((ns, peer))) => {
            let nfd = new_sock_fd(ns, flags);
            if nfd >= 0 && sa != 0 { let r = write_addr(&peer, sa, lenp); if r < 0 { close_fd(nfd as u64); return r; } }
            nfd
        }
        Ok(None) => {
            if nonblock(&f) { return EAGAIN; }
            if socket::deaf(&s) { return EINVAL; }
            wait_on(tf, Block::Files(alloc::vec![(f, POLLIN)], 0))
        }
        Err(e) => e,
    }
}

fn sys_sendto(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64, flags: u32, to: u64, tolen: u64) -> i64 {
    let (f, s) = match sock_of(fd) { Ok(x) => x, Err(e) => return e };
    let data = match uslice(buf, len.min(1 << 24) as usize) { Ok(v) => v, Err(e) => return e };
    let dst = if to != 0 { match addr_arg(to, tolen) { Ok(v) => Some(v), Err(e) => return e } } else { None };
    let nb = nonblock(&f);
    let r = io_result(tf, socket::send(&s, &f, data, dst.as_deref(), flags, nb, alloc::vec::Vec::new(), None, None));
    if r == EPIPE && flags & socket::MSG_NOSIGNAL == 0 { crate::proc::signal::send(proc::current_pid(), 13); }
    r
}

fn sys_recvfrom(tf: &mut TrapFrame, fd: u64, buf: u64, len: u64, flags: u32, from: u64, fromlen: u64) -> i64 {
    let (f, s) = match sock_of(fd) { Ok(x) => x, Err(e) => return e };
    let len = len.min(0x7fff_f000) as usize;
    // MSG_TRUNC of TCP: they are dropped, wherever `buf` points
    let drop_it = flags & socket::MSG_TRUNC != 0 && socket::is_tcp(&s);
    let out = match if drop_it { Ok(&mut [][..]) } else { uslice_mut(buf, socket::room(&s, len, flags)) } { Ok(v) => v, Err(e) => return e };
    let len = if drop_it { len } else { out.len() };
    let nb = nonblock(&f);
    let block_ok = flags & socket::MSG_DONTWAIT == 0 && !nb;
    match socket::recv_n(&s, &f, out, len, flags, nb) {
        Ok(r) => {
            if from != 0 { let e = write_addr(r.from.as_deref().unwrap_or(&[]), from, fromlen); if e < 0 { return e; } }
            drop(r.fds);
            r.n
        }
        Err(Io::Block(b)) if block_ok => wait_on(tf, b),
        Err(Io::Block(_)) => EAGAIN,
        Err(Io::Done(e)) => e,
    }
}

// struct msghdr { void *name; u32 namelen; pad; iovec *iov; u64 iovlen; void *control; u64 controllen; i32 flags; }
fn read_msghdr(p: u64) -> Result<[u64; 7], i64> { get::<[u64; 7]>(p) }

fn sys_sendmsg(tf: &mut TrapFrame, fd: u64, msg: u64, flags: u32) -> i64 {
    let (f, s) = match sock_of(fd) { Ok(x) => x, Err(e) => return e };
    let m = match read_msghdr(msg) { Ok(m) => m, Err(e) => return e };
    let (name, namelen, iov, iovlen, control, controllen) = (m[0], m[1] as u32, m[2], m[3], m[4], m[5]);
    if iovlen > 1024 { return crate::net::ip::EMSGSIZE; }
    if name != 0 && (namelen as i32) < 0 { return EINVAL; }
    // (a stream takes a part, a datagram is never that long)
    let data = match super::fs::iovecs(iov, iovlen).and_then(|v| super::fs::gather(&v)) {
        Ok((_, false)) if !socket::is_stream(&s) => return crate::net::ip::EMSGSIZE,
        Ok((d, _)) => d,
        Err(e) => return e,
    };
    let dst = if name != 0 && namelen > 0 { match uslice(name, (namelen as usize).min(128)) { Ok(v) => Some(v.to_vec()), Err(e) => return e } } else { None };
    // SCM_RIGHTS, SCM_CREDENTIALS
    let mut fds = alloc::vec::Vec::new();
    let mut cred = None;
    let mut way = None;
    if control != 0 && controllen >= 16 {
        let c = match uslice(control, controllen.min(4096) as usize) { Ok(c) => c.to_vec(), Err(e) => return e };
        let mut off = 0;
        while off + 16 <= c.len() {
            let len = u64::from_le_bytes(c[off..off + 8].try_into().unwrap()) as usize;
            let level = i32::from_le_bytes(c[off + 8..off + 12].try_into().unwrap());
            let ty = i32::from_le_bytes(c[off + 12..off + 16].try_into().unwrap());
            if len < 16 || off + len > c.len() { break; }
            if level == 1 && ty == 1 {
                for k in (off + 16..off + len).step_by(4) {
                    if k + 4 > off + len { break; }
                    let fdn = i32::from_le_bytes(c[k..k + 4].try_into().unwrap());
                    match get_fd_path(fdn as u64) { Ok(x) => fds.push(x), Err(e) => return e }
                }
            }
            // who sends it: only the administrator may name another
            if level == 1 && ty == 2 {
                if len != 28 { return EINVAL; }
                let v = |k: usize| u32::from_le_bytes(c[off + 16 + k * 4..off + 20 + k * 4].try_into().unwrap());
                let (pid, uid, gid) = (proc::ns::real(v(0)), proc::cred::real_id(v(1), false), proc::cred::real_id(v(2), true));
                let (Some(uid), Some(gid)) = (uid, gid) else { return EINVAL };
                let may = proc::with_current(|p| (p.tgid == pid || p.capable(CAP_SYS_ADMIN)) && ([p.uid, p.ruid, p.suid].contains(&uid) || p.capable(proc::cred::CAP_SETUID)) && ([p.gid, p.rgid, p.cred.sgid].contains(&gid) || p.capable(proc::cred::CAP_SETGID)));
                if !may { return EPERM; }
                if !proc::PROCS.lock().contains_key(&pid) { return ESRCH; }
                cred = Some((pid, uid, gid));
            }
            // IP_PKTINFO, IPV6_PKTINFO: by which interface, from which address
            let d = &c[off + 16..off + len];
            if (level, ty) == (0, 8) {
                if d.len() < 12 { return EINVAL; }
                way = Some((u32::from_le_bytes(d[..4].try_into().unwrap()), crate::net::IpAddr::V4(d[4..8].try_into().unwrap())));
            }
            if (level, ty) == (41, 50) {
                if d.len() < 20 { return EINVAL; }
                way = Some((u32::from_le_bytes(d[16..20].try_into().unwrap()), crate::net::IpAddr::V6(d[..16].try_into().unwrap())));
            }
            off += (len + 7) & !7;
        }
    }
    let nb = nonblock(&f);
    let r = io_result(tf, socket::send(&s, &f, &data, dst.as_deref(), flags, nb, fds, cred, way));
    if r == EPIPE && flags & socket::MSG_NOSIGNAL == 0 { crate::proc::signal::send(proc::current_pid(), 13); }
    r
}

fn sys_recvmsg(tf: &mut TrapFrame, fd: u64, msg: u64, flags: u32) -> i64 {
    let (f, s) = match sock_of(fd) { Ok(x) => x, Err(e) => return e };
    let m = match read_msghdr(msg) { Ok(m) => m, Err(e) => return e };
    let (name, namelen, iov, iovlen, control, controllen) = (m[0], m[1] as u32, m[2], m[3], m[4], m[5]);
    if iovlen > 1024 { return crate::net::ip::EMSGSIZE; }
    if name != 0 && (namelen as i32) < 0 { return EINVAL; }
    let mut vecs = alloc::vec::Vec::new();
    let mut total = 0usize;
    for i in 0..iovlen {
        let v: [u64; 2] = match get(iov + i * 16) { Ok(v) => v, Err(e) => return e };
        if (v[1] as i64) < 0 { return EINVAL; }
        total = total.saturating_add(v[1] as usize);
        vecs.push(v);
    }
    let mut buf = alloc::vec![0u8; socket::room(&s, total.min(1 << 24), flags)];
    let nb = nonblock(&f);
    let r = match socket::recv(&s, &f, &mut buf, flags, nb) {
        Ok(r) => r,
        Err(Io::Block(b)) => {
            if flags & socket::MSG_DONTWAIT != 0 || nb { return EAGAIN; }
            return wait_on(tf, b);
        }
        Err(Io::Done(e)) => return e,
    };
    // scatter
    let mut off = 0usize;
    let got = (r.n as usize).min(buf.len());
    for v in &vecs {
        if off >= got { break; }
        let k = (v[1] as usize).min(got - off);
        if let Err(e) = put_bytes(v[0], &buf[off..off + k]) { return e; }
        off += k;
    }
    if name != 0 {
        if let Some(a) = &r.from {
            let k = a.len().min(namelen as usize);
            let _ = put_bytes(name, &a[..k]);
            let _ = put(msg + 8, a.len() as u32);
        } else { let _ = put(msg + 8, 0u32); }
    }
    // control messages, as far as there is room for them
    let mut cused = 0u64;
    let mut mflags = if r.truncated { socket::MSG_TRUNC } else { 0 } | flags & socket::MSG_ERRQUEUE;
    let mut tell = |level: i32, ty: i32, data: &[u8]| {
        let room = if control == 0 { 0 } else { controllen.saturating_sub(cused) };
        if room < 16 + data.len() as u64 { mflags |= socket::MSG_CTRUNC; return; }
        let mut c = alloc::vec::Vec::with_capacity(16 + data.len());
        c.extend_from_slice(&(16 + data.len() as u64).to_le_bytes());
        c.extend_from_slice(&level.to_le_bytes());
        c.extend_from_slice(&ty.to_le_bytes());
        c.extend_from_slice(data);
        let _ = put_bytes(control + cused, &c);
        cused += ((c.len() as u64 + 7) & !7).min(room);
    };
    if let Some((pid, uid, gid)) = r.cred {
        let (uid, gid) = proc::cred::view_ids(uid, gid);
        let pid = proc::ns::show(pid);
        tell(1, 2, &[pid.to_le_bytes(), uid.to_le_bytes(), gid.to_le_bytes()].concat()); // SCM_CREDENTIALS
    }
    if let Some((idx, dst, own)) = r.pktinfo {
        match (dst, own) {
            (crate::net::IpAddr::V4(a), crate::net::IpAddr::V4(own)) => tell(0, 8, &[idx.to_le_bytes(), own, a].concat()),
            (crate::net::IpAddr::V4(_), _) => {}
            (crate::net::IpAddr::V6(a), _) => tell(41, 50, &[&a[..], &idx.to_le_bytes()].concat()),
        }
    }
    for (l, t, d) in &r.more { tell(*l, *t, d); }
    // IP_TTL, IPV6_HOPLIMIT
    if let Some((v6, h)) = r.hops { let (l, t) = if v6 { (41, 52) } else { (0, 2) }; tell(l, t, &(h as i32).to_le_bytes()); }
    // SCM_RIGHTS: passed descriptors. Only those the caller can be told about
    // are installed; the others are closed
    if !r.fds.is_empty() {
        let room = if control == 0 { 0 } else { controllen.saturating_sub(cused + 16) / 4 };
        let mut fit = (room as usize).min(r.fds.len());
        if fit > 0 && check(control + cused, 16 + fit * 4, true).is_err() { fit = 0; }
        let mut c = alloc::vec![0u8; 16];
        let cloexec = flags & 0x40000000 != 0; // MSG_CMSG_CLOEXEC
        let total = r.fds.len();
        let mut fds = r.fds.into_iter();
        for f in fds.by_ref().take(fit) {
            let nfd = alloc_fd(f, cloexec);
            if nfd < 0 { break; } // too many open files
            c.extend_from_slice(&(nfd as i32).to_le_bytes());
        }
        drop(fds);
        let n = (c.len() - 16) / 4;
        if n < total { mflags |= socket::MSG_CTRUNC; }
        if n > 0 {
            let len = c.len() as u64;
            c[..8].copy_from_slice(&len.to_le_bytes());
            c[8..12].copy_from_slice(&1i32.to_le_bytes()); // SOL_SOCKET
            c[12..16].copy_from_slice(&1i32.to_le_bytes()); // SCM_RIGHTS
            let _ = put_bytes(control + cused, &c);
            cused += ((len + 7) & !7).min(controllen - cused);
        }
    }
    let _ = put(msg + 40, cused);
    let _ = put(msg + 48, mflags);
    r.n
}

fn sys_recvmmsg(tf: &mut TrapFrame, fd: u64, vec: u64, vlen: u32, flags: u32) -> i64 {
    if vlen == 0 { return 0; }
    // MSG_WAITFORONE: only the first is waited for. (So it is without: a
    // program that waits for all of them asks again.)
    let flags = flags & !0x10000;
    for i in 0..vlen.min(1024) as u64 {
        let r = sys_recvmsg(tf, fd, vec + i * 64, if i == 0 { flags } else { flags | socket::MSG_DONTWAIT });
        if r < 0 { return if i > 0 { i as i64 } else { r }; }
        if i == 0 && proc::with_current(|p| matches!(p.state, crate::proc::State::Blocked(_))) { return 0; }
        let _ = put(vec + i * 64 + 56, r as u32);
        // (the end of a stream comes once)
        if r == 0 && socket::is_tcp(&match sock_of(fd) { Ok(x) => x.1, Err(_) => return i as i64 + 1 }) { return i as i64 + 1; }
    }
    vlen.min(1024) as i64
}

fn sys_sendmmsg(tf: &mut TrapFrame, fd: u64, vec: u64, vlen: u32, flags: u32) -> i64 {
    let mut sent = 0;
    for i in 0..vlen.min(64) as u64 {
        let r = sys_sendmsg(tf, fd, vec + i * 64, flags);
        if r < 0 { return if sent > 0 { sent } else { r }; }
        if proc::with_current(|p| matches!(p.state, crate::proc::State::Blocked(_))) { return if sent > 0 { proc::with_current(|p| p.state = crate::proc::State::Running); tf.go_on(); sent } else { 0 }; }
        let _ = put(vec + i * 64 + 56, r as u32);
        sent += 1;
    }
    sent
}
