//! nc: TCP, UDP and Unix sockets for scripts, with the options of OpenBSD's.
use crate::net::{self, Ip};
use crate::prelude::*;
use crate::sys;

const USAGE: &str = "nc [-46dNnuUvz] [-p port] [-s address] [-w seconds] host port[-port]\n       nc -l [-46dkNuUv] [-w seconds] [-s address] [-p] port";

fn poll(p: &mut [[i32; 2]], ms: i64) -> i64 { unsafe { sys::syscall3(7, p.as_mut_ptr() as u64, p.len() as u64, ms as u64) } }
fn shut(fd: i32) { unsafe { sys::syscall3(48, fd as u64, 1, 0); } }

fn port(s: &str, udp: bool) -> Option<u16> {
    s.parse().ok().or_else(|| crate::fs::read_to_string("/etc/services").ok()?.lines().find_map(|l| {
        let mut w = l.split('#').next()?.split_whitespace();
        let (name, p) = (w.next()?, w.next()?);
        let (n, proto) = p.split_once('/')?;
        if proto == if udp { "udp" } else { "tcp" } && (name == s || w.any(|a| a == s)) { n.parse().ok() } else { None }
    }))
}

fn unix(path: &str) -> Vec<u8> { let mut v = 1u16.to_le_bytes().to_vec(); v.extend(path.as_bytes()); v.push(0); v }

/// Copy both ways until the other side is done. A closed standard input
/// closes only our half: what is still coming is printed.
fn relay(fd: i32, stdin: bool, udp: bool, idle: i64) -> i32 {
    let mut b = vec![0u8; 65536];
    let (mut rd, mut wr) = (stdin, true);
    if !stdin && !udp { shut(fd); }
    while wr || rd {
        // (events in the low half, results in the high one)
        let mut p = [[if wr { fd } else { -1 }, 1], [if rd { 0 } else { -1 }, 1]];
        let ms = if udp && !rd && idle < 0 { 1000 } else { idle };
        let n = poll(&mut p, ms);
        if n == 0 { return 0; }
        if n < 0 { if n == -4 { continue; } return 1; }
        if p[1][1] >> 16 != 0 {
            let n = sys::read(0, &mut b);
            if n <= 0 { rd = false; if !udp { shut(fd); } }
            // a datagram for each read, small enough for any network
            else if udp { for c in b[..n as usize].chunks(1400) { net::sendto(fd, c, None); } }
            else if !net::write_all(fd, &b[..n as usize]) { return 1; }
        }
        if p[0][1] >> 16 != 0 {
            let n = sys::read(fd, &mut b);
            if n > 0 { if !net::write_all(1, &b[..n as usize]) { return 1; } }
            else if n < 0 { if n != -11 { eprintln!("nc: {}", sys::strerror(n)); return 1; } }
            else if !udp {
                wr = false;
                // nobody is typing for a connection that is gone
                if crate::io::is_tty(0) { return 0; }
            }
        }
    }
    0
}

pub fn nc(a: &[String]) -> i32 {
    let (mut f, mut vals, mut rest) = (Vec::new(), Vec::<(char, String)>::new(), Vec::new());
    let mut it = a.iter();
    while let Some(x) = it.next() {
        if !x.starts_with('-') || x == "-" { rest.push(x.clone()); continue; }
        for (i, c) in x.char_indices().skip(1) {
            match c {
                '4' | '6' | 'd' | 'k' | 'l' | 'N' | 'n' | 'u' | 'U' | 'v' | 'z' | 'r' => f.push(c),
                'p' | 's' | 'w' | 'q' | 'i' => {
                    // "-l -p 80" and "-lp 80" as well as "-l 80"
                    let v = if i + 1 < x.len() { Some(x[i + 1..].to_string()) } else { it.next().cloned() };
                    let Some(v) = v else { eprintln!("nc: -{} needs a value", c); return 1 };
                    vals.push((c, v));
                    break;
                }
                'h' => { println!("usage: {}", USAGE); return 0; }
                _ => { eprintln!("nc: unknown option -{}\nusage: {}", c, USAGE); return 1; }
            }
        }
    }
    let has = |c: char| f.contains(&c);
    let val = |c: char| vals.iter().rev().find(|v| v.0 == c).map(|v| v.1.as_str());
    let (udp, say, stdin) = (has('u'), has('v'), !has('d'));
    let wait: Option<i64> = match val('w').map(|w| w.parse::<i64>()) { Some(Ok(w)) => Some(w * 1000), Some(Err(_)) => { eprintln!("nc: -w takes seconds"); return 1; } None => None };
    let ty = if udp { net::SOCK_DGRAM } else { net::SOCK_STREAM } | net::SOCK_CLOEXEC;
    let err = |what: &str, e: i64| { eprintln!("nc: {}: {}", what, sys::strerror(e)); 1 };
    let from = match val('s') { Some(s) => match Ip::parse(s) { Some(ip) => Some(ip), None => { eprintln!("nc: -s: not an address: {}", s); return 1; } }, None => None };

    if has('l') {
        let (s, name) = if has('U') {
            let Some(p) = rest.first() else { eprintln!("usage: {}", USAGE); return 1 };
            let s = net::socket(1, ty, 0) as i32;
            let r = net::bind(s, &unix(p));
            if r < 0 { return err(p, r); }
            (s, p.clone())
        } else {
            let Some(p) = rest.last().map(|s| s.as_str()).or(val('p')).and_then(|p| port(p, udp)) else { eprintln!("usage: {}", USAGE); return 1 };
            let ip = from.or_else(|| if rest.len() > 1 { Ip::parse(&rest[0]) } else { None }).unwrap_or(if has('4') { Ip::V4([0; 4]) } else { Ip::V6([0; 16]) });
            let s = net::socket(if ip.is_v6() { net::AF_INET6 } else { net::AF_INET }, ty, 0) as i32;
            net::setsockopt_int(s, net::SOL_SOCKET, net::SO_REUSEADDR, 1);
            if has('6') { net::setsockopt_int(s, 41, 26, 1); }
            let r = net::bind(s, &net::sockaddr(ip, p));
            if r < 0 { return err(&format!("port {}", p), r); }
            (s, format!("port {}", p))
        };
        if udp {
            if say { eprintln!("Listening on {}/udp", name); }
            // the first sender becomes the peer
            let mut b = vec![0u8; 65536];
            let (n, who) = net::recvfrom(s, &mut b);
            if n < 0 { return err(&name, n); }
            net::write_all(1, &b[..n as usize]);
            if let Some((ip, p)) = who { if say { eprintln!("From {} port {}", ip, p); } net::connect(s, &net::sockaddr(ip, p)); }
            return relay(s, stdin, true, wait.unwrap_or(-1));
        }
        let r = net::listen(s, 16);
        if r < 0 { return err(&name, r); }
        if say { eprintln!("Listening on {}", name); }
        loop {
            let c = net::accept(s);
            if c == -4 { continue; }
            if c < 0 { return err("accept", c); }
            if say { eprintln!("Connection received"); }
            let r = relay(c as i32, stdin, false, wait.unwrap_or(-1));
            sys::close(c as i32);
            if !has('k') { if has('U') { sys::unlink(&name); } return r; }
        }
    }

    if has('U') {
        let Some(p) = rest.first() else { eprintln!("usage: {}", USAGE); return 1 };
        let s = net::socket(1, ty, 0) as i32;
        let r = net::connect(s, &unix(p));
        if r < 0 { return err(p, r); }
        return if has('z') { 0 } else { relay(s, stdin, udp, wait.unwrap_or(-1)) };
    }
    let [host, ports] = rest.as_slice() else { eprintln!("usage: {}", USAGE); return 1 };
    let range = match port(ports, udp) { Some(p) => p..=p, None => match ports.split_once('-').and_then(|(a, b)| Some((a.parse().ok()?, b.parse().ok()?))) { Some((a, b)) => a..=b, None => { eprintln!("nc: invalid port: {}", ports); return 1; } } };
    let ips = if has('n') { Ip::parse(host).map(|i| vec![i]).ok_or_else(|| format!("not an address: {}", host)) } else { net::resolve(host) };
    let mut ips = match ips { Ok(v) => v, Err(e) => { eprintln!("nc: {}", e); return 1; } };
    ips.retain(|i| !(has('4') && i.is_v6() || has('6') && !i.is_v6()));
    ips.sort_by_key(|i| i.is_v6());
    let one = range.start() == range.end();
    let mut code = 1;
    for p in range {
        let mut last = -99;
        for &ip in &ips {
            let s = net::socket(if ip.is_v6() { net::AF_INET6 } else { net::AF_INET }, ty, 0) as i32;
            if s < 0 { last = s as i64; continue; }
            if from.is_some() || val('p').is_some() {
                net::setsockopt_int(s, net::SOL_SOCKET, net::SO_REUSEADDR, 1);
                let any = if ip.is_v6() { Ip::V6([0; 16]) } else { Ip::V4([0; 4]) };
                let r = net::bind(s, &net::sockaddr(from.unwrap_or(any), val('p').and_then(|p| port(p, udp)).unwrap_or(0)));
                if r < 0 { return err("local address", r); }
            }
            last = connect(s, &net::sockaddr(ip, p), wait);
            // nothing answers a UDP "connection": an empty datagram brings back
            // the refusal of a closed port
            if last == 0 && udp && has('z') {
                net::sendto(s, &[], None);
                net::set_timeout(s, wait.unwrap_or(1000) as u64);
                let n = net::recvfrom(s, &mut [0u8; 1]).0;
                if n < 0 && n != -11 { last = n; }
            }
            if last == 0 {
                if say || (has('z') && !one) { eprintln!("Connection to {} ({}) {} port [{}] succeeded!", host, ip, p, if udp { "udp" } else { "tcp" }); }
                code = 0;
                if has('z') { sys::close(s); break; }
                return relay(s, stdin, udp, wait.unwrap_or(-1));
            }
            sys::close(s);
        }
        if last != 0 && (one || say) { eprintln!("nc: {} port {}: {}", host, p, if last == -99 { "no such address" } else { sys::strerror(last) }); }
    }
    code
}

fn connect(s: i32, to: &[u8], wait: Option<i64>) -> i64 {
    let Some(ms) = wait else { return net::connect(s, to) };
    let fl = sys::fcntl(s, 3, 0);
    sys::fcntl(s, 4, fl as u64 | 0o4000);
    let mut r = net::connect(s, to);
    if r == -115 {
        r = if poll(&mut [[s, 4]], ms) <= 0 { -110 } else {
            let (mut e, mut l) = (0i32, 4u32);
            unsafe { sys::syscall6(55, s as u64, net::SOL_SOCKET as u64, 4, &mut e as *mut i32 as u64, &mut l as *mut u32 as u64, 0); }
            -(e as i64)
        };
    }
    sys::fcntl(s, 4, fl as u64);
    r
}
