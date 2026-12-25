//! netutils — FreeTNU network tools (multi-call): ifconfig, route, ping,
//! ping6, dhclient, netstat, arp, host, nslookup, nc, httpget.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::net::{self, Ip};
use tnu::{env, fs, process, sys, util};

tnu::entry!(main);

fn main() -> i32 {
    let args = env::args();
    let me = args.first().map(|a| String::from(a.rsplit('/').next().unwrap_or(a))).unwrap_or_default();
    let (cmd, rest) = if me == "netutils" && args.len() > 1 { (args[1].clone(), args[2..].to_vec()) } else { (me, args[1..].to_vec()) };
    match cmd.as_str() {
        "ifconfig" => ifconfig(&rest),
        "route" => route(&rest),
        "ping" => ping(&rest, false),
        "ping6" => ping(&rest, true),
        "dhclient" => dhclient(&rest),
        "timesync" | "ntpdate" => timesync(&rest),
        "netstat" => netstat(&rest),
        "arp" => { print!("{}", fs::read_to_string("/proc/net/arp").unwrap_or_default()); 0 }
        "host" | "nslookup" => host(&rest),
        "nc" => tnu::nc::nc(&rest),
        "httpget" => httpget(&rest),
        _ => { eprintln!("netutils: commands: ifconfig route ping ping6 dhclient netstat arp host nslookup nc httpget"); 1 }
    }
}

fn mac_str(m: &[u8; 6]) -> String { format!("{:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x}", m[0], m[1], m[2], m[3], m[4], m[5]) }
fn ip4(a: [u8; 4]) -> String { Ip::V4(a).to_string() }
fn prefix_of(m: [u8; 4]) -> u8 { u32::from_be_bytes(m).leading_ones() as u8 }

fn flag_names(f: u32) -> String {
    let names = [(0x1, "UP"), (0x2, "BROADCAST"), (0x8, "LOOPBACK"), (0x10, "POINTOPOINT"), (0x40, "RUNNING"), (0x100, "PROMISC"), (0x1000, "MULTICAST")];
    let mut v: Vec<&str> = names.iter().filter(|(b, _)| f & b != 0).map(|(_, n)| *n).collect();
    if f & 0x10000 != 0 { v.push("LOWER_UP"); }
    v.join(",")
}

fn v6_addrs() -> Vec<(String, String)> {
    net::text_ioctl(0x89F4, "", &[]).unwrap_or_default().lines().filter_map(|l| { let mut it = l.splitn(2, ' '); Some((String::from(it.next()?), String::from(it.next()?))) }).collect()
}

fn show_if(name: &str, v6: &[(String, String)]) {
    let Some(i) = net::ifinfo(name) else { eprintln!("ifconfig: {}: no such interface", name); return };
    println!("{}: flags={:x}<{}> mtu {}", i.name, i.flags & 0xffff, flag_names(i.flags), i.mtu);
    if let Some(a) = i.addr { println!("\tinet {} netmask {} broadcast {}", ip4(a), ip4(i.mask), ip4(i.bcast)); }
    for (n, a) in v6 { if n == name { println!("\tinet6 {}", a); } }
    if i.flags & 0x8 == 0 { println!("\tether {}  txqueuelen 1000  (Ethernet)", mac_str(&i.mac)); }
    else { println!("\tloop  txqueuelen 1000  (Local Loopback)"); }
    if let Ok(w) = net::text_ioctl(0x89F2, name, &[]) { if !w.is_empty() { for l in w.lines() { println!("\t{}", l); } } }
    println!("\tRX packets {}  bytes {} ({})", i.rx.0, i.rx.1, util::human_size(i.rx.1));
    println!("\tRX errors {}", i.errs.0);
    println!("\tTX packets {}  bytes {} ({})", i.tx.0, i.tx.1, util::human_size(i.tx.1));
    println!("\tTX errors {}\n", i.errs.1);
}

fn ifconfig(a: &[String]) -> i32 {
    let v6 = v6_addrs();
    if a.is_empty() || a[0] == "-a" { for n in net::interfaces() { show_if(&n, &v6); } return 0; }
    let name = &a[0];
    if a.len() == 1 { show_if(name, &v6); return 0; }
    let mut i = 1;
    while i < a.len() {
        let w = a[i].as_str();
        let r = match w {
            "up" => net::set_flags(name, 1, 0),
            "down" => net::set_flags(name, 0, 1),
            "mtu" => { i += 1; let m: i32 = a.get(i).and_then(|s| s.parse().ok()).unwrap_or(1500); let mut r = net::ifreq(name); r[16..20].copy_from_slice(&m.to_le_bytes()); net::ifioctl(0x8922, &mut r) }
            "netmask" => { i += 1; match a.get(i).and_then(|s| net::parse4(s)) { Some(m) => { let mut r = net::ifreq(name); net::set_sin(&mut r, m); net::ifioctl(0x891c, &mut r) } None => -22 } }
            "delete" | "-alias" => { i += 1; match a.get(i).and_then(|s| net::parse4(s.split('/').next().unwrap_or(""))) { Some(x) => net::del_addr(name, x), None => -22 } }
            "inet" => 0,
            "inet6" => { eprintln!("ifconfig: IPv6 addresses are configured automatically (SLAAC)"); 0 }
            _ => {
                let (ad, pre) = match w.split_once('/') { Some((x, p)) => (x, p.parse().unwrap_or(24)), None => (w, 24u8) };
                match net::parse4(ad) {
                    Some(x) => { let r = net::set_addr(name, x, pre); if r == 0 { net::set_flags(name, 1, 0); } r }
                    None => { eprintln!("ifconfig: unknown argument '{}'", w); return 1; }
                }
            }
        };
        if r < 0 { eprintln!("ifconfig: {}: {}", name, sys::strerror(r)); return 1; }
        i += 1;
    }
    0
}

fn hex4(s: &str) -> [u8; 4] { u32::from_str_radix(s, 16).unwrap_or(0).to_le_bytes() }

fn route(a: &[String]) -> i32 {
    if a.is_empty() || a[0] == "-n" || a[0] == "show" || a[0] == "print" {
        println!("Kernel IP routing table");
        println!("{:<16} {:<16} {:<16} {:<5} {:<6} {}", "Destination", "Gateway", "Genmask", "Flags", "Metric", "Iface");
        for l in fs::read_to_string("/proc/net/route").unwrap_or_default().lines().skip(1) {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 8 { continue; }
            let fl = u32::from_str_radix(f[3], 16).unwrap_or(0);
            let flags = format!("{}{}{}", if fl & 1 != 0 { "U" } else { "" }, if fl & 2 != 0 { "G" } else { "" }, if fl & 4 != 0 { "H" } else { "" });
            let dst = hex4(f[1]);
            println!("{:<16} {:<16} {:<16} {:<5} {:<6} {}", if dst == [0; 4] && a.is_empty() { String::from("default") } else { ip4(dst) },
                if hex4(f[2]) == [0; 4] { String::from("0.0.0.0") } else { ip4(hex4(f[2])) }, ip4(hex4(f[7])), flags, f[6], f[0]);
        }
        let r6 = fs::read_to_string("/proc/net/ipv6_route").unwrap_or_default();
        if !r6.is_empty() {
            println!("\nKernel IPv6 routing table");
            for l in r6.lines() {
                let f: Vec<&str> = l.split_whitespace().collect();
                if f.len() < 10 { continue; }
                let p = |h: &str| { let mut b = [0u8; 16]; for i in 0..16 { b[i] = u8::from_str_radix(&h[2 * i..2 * i + 2], 16).unwrap_or(0); } net::fmt6(&b) };
                println!("{:<40} {:<26} {}", format!("{}/{}", p(f[0]), u8::from_str_radix(f[1], 16).unwrap_or(0)), p(f[4]), f[9]);
            }
        }
        return 0;
    }
    // route add|del default|-net X/len|-host X [gw G] [dev D] [metric M]
    let add = match a[0].as_str() { "add" => true, "del" | "delete" => false, _ => { eprintln!("usage: route [-n] | route add|del [-net|-host] <dst>[/len] [gw <gw>] [dev <if>] [metric <n>]"); return 1; } };
    let (mut dst, mut pre, mut gw, mut dev, mut metric) = ([0u8; 4], 0u8, None, None::<String>, 0i16);
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "default" => { dst = [0; 4]; pre = 0; }
            "-net" | "-host" => { let host = a[i] == "-host"; i += 1; let s = a.get(i).cloned().unwrap_or_default(); let (x, p) = s.split_once('/').map(|(x, p)| (String::from(x), p.parse().unwrap_or(32))).unwrap_or((s.clone(), if host { 32 } else { 24 })); dst = net::parse4(&x).unwrap_or([0; 4]); pre = p; }
            "gw" => { i += 1; gw = a.get(i).and_then(|s| net::parse4(s)); }
            "dev" => { i += 1; dev = a.get(i).cloned(); }
            "metric" => { i += 1; metric = a.get(i).and_then(|s| s.parse().ok()).unwrap_or(0); }
            "netmask" => { i += 1; pre = a.get(i).and_then(|s| net::parse4(s)).map(prefix_of).unwrap_or(pre); }
            s => { if let Some((x, p)) = s.split_once('/') { dst = net::parse4(x).unwrap_or([0; 4]); pre = p.parse().unwrap_or(32); } else if let Some(x) = net::parse4(s) { dst = x; pre = 32; } }
        }
        i += 1;
    }
    let r = net::route_change(add, dst, pre, gw, dev.as_deref(), metric);
    if r < 0 { eprintln!("route: {}", sys::strerror(r)); 1 } else { 0 }
}

fn cksum(d: &[u8]) -> u16 {
    let mut s: u32 = 0;
    for c in d.chunks(2) { s += u16::from_be_bytes([c[0], *c.get(1).unwrap_or(&0)]) as u32; }
    while s >> 16 != 0 { s = (s & 0xffff) + (s >> 16); }
    !(s as u16)
}

fn ping(a: &[String], force6: bool) -> i32 {
    let mut count: u32 = u32::MAX; let mut target = None; let mut v6 = force6; let mut interval = 1000u64; let mut size = 56usize;
    let (mut quiet, mut wait_ms, mut end_ms, mut hops, mut dev) = (false, 0u64, u64::MAX, 0i32, String::new());
    let usage = "usage: ping [-46nq] [-c count] [-I interface] [-i interval] [-s size] [-t ttl] [-W timeout] [-w deadline] host";
    let ms = |v: &str| v.parse::<f64>().ok().filter(|f| *f >= 0.0).map(|f| (f * 1000.0) as u64);
    let mut i = 0;
    while i < a.len() {
        let s = a[i].as_str();
        i += 1;
        if s.len() < 2 || !s.starts_with('-') { target = Some(String::from(s)); continue; }
        for (k, c) in s.char_indices().skip(1) {
            match c {
                '4' | 'n' => {} '6' => v6 = true, 'q' => quiet = true,
                'c' | 'i' | 's' | 't' | 'I' | 'W' | 'w' => {
                    // the rest of this word, or the next one
                    let v = if k + 1 < s.len() { &s[k + 1..] } else { i += 1; a.get(i - 1).map_or("", |x| x.as_str()) };
                    let ok = match c {
                        'c' => v.parse().ok().filter(|n| *n > 0).map(|n| count = n),
                        's' => v.parse::<usize>().ok().filter(|n| *n <= 65507).map(|n| size = n),
                        't' => v.parse::<i32>().ok().filter(|n| (1..256).contains(n)).map(|n| hops = n),
                        'I' => Some(v).filter(|v| !v.is_empty()).map(|v| dev = String::from(v)),
                        'i' => ms(v).map(|n| interval = n.max(200)),
                        'W' => ms(v).map(|n| wait_ms = n.max(1)),
                        _ => ms(v).map(|n| end_ms = n),
                    };
                    if ok.is_none() { eprintln!("ping: invalid value for -{}: '{}'", c, v); return 2; }
                    break;
                }
                _ => { eprintln!("ping: unknown option -{}\n{}", c, usage); return 2; }
            }
        }
    }
    let wait_ms = if wait_ms == 0 { interval.max(1000) } else { wait_ms };
    let Some(t) = target else { eprintln!("{}", usage); return 2 };
    let ips = match net::resolve(&t) { Ok(v) => v, Err(e) => { eprintln!("ping: {}", e); return 2; } };
    let Some(ip) = ips.iter().copied().find(|x| x.is_v6() == v6).or_else(|| ips.first().copied()) else { return 2 };
    let v6 = ip.is_v6();
    let fd = net::socket(if v6 { net::AF_INET6 } else { net::AF_INET }, net::SOCK_DGRAM | net::SOCK_CLOEXEC, if v6 { net::IPPROTO_ICMPV6 } else { net::IPPROTO_ICMP });
    if fd < 0 { eprintln!("ping: socket: {}", sys::strerror(fd)); return 2; }
    let fd = fd as i32;
    net::set_timeout(fd, wait_ms);
    if hops != 0 { net::setsockopt(fd, if v6 { 41 } else { 0 }, if v6 { 16 } else { 2 }, &hops.to_le_bytes()); }
    if !dev.is_empty() { let r = net::setsockopt(fd, 1, 25, dev.as_bytes()); if r < 0 { eprintln!("ping: {}: {}", dev, sys::strerror(r)); return 2; } }
    println!("PING {} ({}): {} data bytes", t, ip, size);
    let sa = net::sockaddr(ip, 0);
    let (mut sent, mut recv) = (0u32, 0u32);
    let (mut tmin, mut tmax, mut tsum) = (u64::MAX, 0u64, 0u64);
    let start = sys::clock_monotonic_ms();
    let mut seq: u16 = 0;
    let mut buf = vec![0u8; size + 2048];
    while sent < count && sys::clock_monotonic_ms() - start < end_ms {
        let mut p = vec![0u8; 8 + size];
        p[0] = if v6 { 128 } else { 8 };
        p[6..8].copy_from_slice(&seq.to_be_bytes());
        let t0 = sys::clock_monotonic_ms();
        p[8..16.min(8 + size)].copy_from_slice(&t0.to_le_bytes()[..8.min(size)]);
        for (k, b) in p[16.min(8 + size)..].iter_mut().enumerate() { *b = k as u8; }
        if !v6 { let c = cksum(&p); p[2..4].copy_from_slice(&c.to_be_bytes()); }
        let r = net::sendto(fd, &p, Some(&sa));
        sent += 1;
        if r < 0 { println!("ping: sendto: {}", sys::strerror(r)); }
        // (nothing will answer what was not sent)
        let deadline = if r < 0 { t0 } else { t0 + wait_ms };
        loop {
            let (n, from) = net::recvfrom(fd, &mut buf);
            let now = sys::clock_monotonic_ms();
            if n < 0 { break; }
            let n = n as usize;
            if n >= 8 && buf[0] == (if v6 { 129 } else { 0 }) && u16::from_be_bytes([buf[6], buf[7]]) == seq {
                let rtt = now - t0;
                recv += 1; tmin = tmin.min(rtt); tmax = tmax.max(rtt); tsum += rtt;
                if !quiet { println!("{} bytes from {}: icmp_seq={} time={} ms", n, from.map(|f| f.0.to_string()).unwrap_or_default(), seq, rtt); }
                break;
            }
            if now >= deadline { break; }
        }
        seq = seq.wrapping_add(1);
        if sent >= count { break; }
        let now = sys::clock_monotonic_ms();
        if now < t0 + interval { sys::sleep_ms(t0 + interval - now); }
    }
    let loss = if sent == 0 { 0 } else { (sent - recv) * 100 / sent };
    println!("\n--- {} ping statistics ---", t);
    println!("{} packets transmitted, {} packets received, {}% packet loss, time {} ms", sent, recv, loss, sys::clock_monotonic_ms() - start);
    if recv > 0 { println!("round-trip min/avg/max = {}/{}/{} ms", tmin, tsum / recv as u64, tmax); }
    sys::close(fd);
    if recv > 0 { 0 } else { 1 }
}

// ------------------------------------------------------------ DHCP client (RFC 2131)

struct Lease { ip: [u8; 4], mask: [u8; 4], router: Option<[u8; 4]>, dns: Vec<[u8; 4]>, server: [u8; 4], lease: u32, domain: String, mtu: Option<u16> }

fn dhcp_packet(mac: &[u8; 6], xid: u32, mtype: u8, req: Option<([u8; 4], [u8; 4])>, ciaddr: [u8; 4], bcast: bool) -> Vec<u8> {
    let mut p = vec![0u8; 240];
    p[0] = 1; p[1] = 1; p[2] = 6;
    p[4..8].copy_from_slice(&xid.to_be_bytes());
    // broadcast flag: ask for broadcast replies. Some servers ignore it or are
    // slow to honour it, so retries alternate (the stack accepts unicast to an
    // interface without an address too).
    if ciaddr == [0; 4] && bcast { p[10] = 0x80; }
    p[12..16].copy_from_slice(&ciaddr);
    p[28..34].copy_from_slice(mac);
    p[236..240].copy_from_slice(&[99, 130, 83, 99]);
    p.extend_from_slice(&[53, 1, mtype]);
    p.extend_from_slice(&[61, 7, 1]); p.extend_from_slice(mac);
    if let Some((ip, server)) = req {
        if ciaddr == [0; 4] { p.extend_from_slice(&[50, 4]); p.extend_from_slice(&ip); }
        if server != [0; 4] && ciaddr == [0; 4] { p.extend_from_slice(&[54, 4]); p.extend_from_slice(&server); }
    }
    let host = fs::read_to_string("/etc/hostname").unwrap_or_default();
    let host = host.trim();
    if !host.is_empty() && host.len() < 64 { p.push(12); p.push(host.len() as u8); p.extend_from_slice(host.as_bytes()); }
    p.extend_from_slice(&[60, 7]); p.extend_from_slice(b"FreeTNU");
    p.extend_from_slice(&[55, 6, 1, 3, 6, 15, 26, 51]);
    p.extend_from_slice(&[57, 2, 0x05, 0xdc]);
    p.push(255);
    while p.len() < 300 { p.push(0); }
    p
}

fn dhcp_parse(p: &[u8], xid: u32) -> Option<(u8, Lease)> {
    if p.len() < 240 || p[0] != 2 || u32::from_be_bytes(p[4..8].try_into().ok()?) != xid || p[236..240] != [99, 130, 83, 99] { return None; }
    let mut l = Lease { ip: p[16..20].try_into().ok()?, mask: [255, 255, 255, 0], router: None, dns: Vec::new(), server: p[20..24].try_into().ok()?, lease: 3600, domain: String::new(), mtu: None };
    let mut mt = 0;
    let mut i = 240;
    while i < p.len() {
        let o = p[i]; if o == 255 { break; } if o == 0 { i += 1; continue; }
        if i + 1 >= p.len() { break; }
        let len = p[i + 1] as usize; let d = &p[(i + 2).min(p.len())..(i + 2 + len).min(p.len())];
        match o {
            53 if !d.is_empty() => mt = d[0],
            1 if len == 4 => l.mask = d.try_into().ok()?,
            3 if len >= 4 => l.router = Some(d[..4].try_into().ok()?),
            6 => { for c in d.chunks(4) { if c.len() == 4 { l.dns.push(c.try_into().ok()?); } } }
            15 => l.domain = String::from_utf8_lossy(d).trim_end_matches('\0').into(),
            26 if len == 2 => l.mtu = Some(u16::from_be_bytes([d[0], d[1]])),
            51 if len == 4 => l.lease = u32::from_be_bytes(d.try_into().ok()?),
            54 if len == 4 => l.server = d.try_into().ok()?,
            _ => {}
        }
        i += 2 + len;
    }
    Some((mt, l))
}

fn dhcp_exchange(fd: i32, ifname: &str, mac: &[u8; 6], xid: u32, mtype: u8, req: Option<([u8; 4], [u8; 4])>, ciaddr: [u8; 4], want: &[u8], tries: u32) -> Option<(u8, Lease)> {
    let dst = net::sockaddr(Ip::V4(if ciaddr != [0; 4] { req.map(|r| r.1).unwrap_or([255; 4]) } else { [255; 4] }), 67);
    let mut buf = vec![0u8; 1500];
    for t in 0..tries {
        let pkt = dhcp_packet(mac, xid, mtype, req, ciaddr, t % 2 == 0);
        if net::sendto(fd, &pkt, Some(&dst)) < 0 { sys::sleep_ms(500); continue; }
        let end = sys::clock_monotonic_ms() + 2000 * (1 << t.min(2));
        while sys::clock_monotonic_ms() < end {
            let (n, _) = net::recvfrom(fd, &mut buf);
            if n < 0 { continue; }
            if let Some((mt, l)) = dhcp_parse(&buf[..n as usize], xid) { if want.contains(&mt) { return Some((mt, l)); } }
        }
        let _ = ifname;
    }
    None
}

const NETCONF: &str = "/etc/network.conf";
const WLANCONF: &str = "/etc/wlan.conf";

fn apply_lease(ifname: &str, l: &Lease, old: Option<[u8; 4]>) {
    if let Some(o) = old { if o != l.ip { net::del_addr(ifname, o); } }
    net::set_addr(ifname, l.ip, prefix_of(l.mask));
    if let Some(m) = l.mtu { let mut r = net::ifreq(ifname); r[16..20].copy_from_slice(&(m as i32).to_le_bytes()); net::ifioctl(0x8922, &mut r); }
    if let Some(gw) = l.router { net::route_change(false, [0; 4], 0, None, None, 0); net::route_change(true, [0; 4], 0, Some(gw), Some(ifname), 0); }
    let mut rc = String::from("# generated by dhclient\n");
    if !l.domain.is_empty() { rc.push_str(&format!("search {}\n", l.domain)); }
    // servers set by the administrator win over what the network says
    let own: Vec<String> = fs::read_to_string(NETCONF).unwrap_or_default().lines().filter_map(|l| l.strip_prefix("dns ").map(|d| d.trim().to_string())).collect();
    let dns = if !own.is_empty() { own } else {
        l.dns.iter().map(|d| ip4(*d)).chain(net::text_ioctl(0x89F5, "", &[]).unwrap_or_default().lines().map(|d| d.trim().to_string()).filter(|d| !d.is_empty())).collect()
    };
    for d in &dns { rc.push_str(&format!("nameserver {}\n", d)); }
    let _ = fs::write("/etc/resolv.conf", rc.as_bytes());
    let _ = fs::mkdir_p("/var/db", 0o755);
    let _ = fs::write(&format!("/var/db/dhclient.leases.{}", ifname), format!("ip {}\nmask {}\nrouter {}\nserver {}\nlease {}\n", ip4(l.ip), ip4(l.mask), l.router.map(ip4).unwrap_or_default(), ip4(l.server), l.lease).as_bytes());
}

// ---------------------------------------------------------------- SNTP

/// Set the clock from the network (SNTP, RFC 4330). A PC whose CMOS clock is
/// wrong (flat battery, reset firmware) otherwise fails every HTTPS
/// certificate check.
fn timesync(a: &[String]) -> i32 {
    let quiet = a.iter().any(|x| x == "-q");
    let only_print = a.iter().any(|x| x == "-n");
    let mut servers: Vec<String> = a.iter().filter(|x| !x.starts_with('-')).cloned().collect();
    if servers.is_empty() { servers = ["time.cloudflare.com", "pool.ntp.org", "time.google.com"].iter().map(|s| s.to_string()).collect(); }
    if !only_print && sys::geteuid() != 0 { eprintln!("timesync: must be root"); return 1; }
    for name in &servers {
        let ips = match net::resolve(name) { Ok(v) => v, Err(_) => continue };
        for ip in ips.into_iter().filter(|i| matches!(i, Ip::V4(_))).take(2) {
            let fd = net::socket(net::AF_INET, net::SOCK_DGRAM | net::SOCK_CLOEXEC, 0);
            if fd < 0 { continue; }
            let fd = fd as i32;
            net::set_timeout(fd, 1500);
            let mut req = [0u8; 48];
            req[0] = 0x23; // LI 0, version 4, client
            let t1 = now_us();
            if net::sendto(fd, &req, Some(&net::sockaddr(ip, 123))) < 0 { sys::close(fd); continue; }
            let mut buf = [0u8; 128];
            let (n, _) = net::recvfrom(fd, &mut buf);
            let t4 = now_us();
            sys::close(fd);
            if n < 48 || buf[0] & 0x07 != 4 || buf[1] == 0 || buf[1] > 15 { continue; } // server mode, synchronized stratum
            let secs = u32::from_be_bytes([buf[40], buf[41], buf[42], buf[43]]) as i64 - 2_208_988_800; // 1900 -> 1970
            let frac = u32::from_be_bytes([buf[44], buf[45], buf[46], buf[47]]) as i64 * 1_000_000 >> 32;
            if secs < 1_700_000_000 { continue; }
            let t = secs * 1_000_000 + frac + (t4 - t1) / 2; // half the round trip
            let off = (t - t4) as f64 / 1e6;
            if only_print { println!("{}: offset {:+.3} s", name, off); return 0; }
            if sys::settimeofday(t / 1_000_000, t % 1_000_000) < 0 { eprintln!("timesync: cannot set the clock"); return 1; }
            if !quiet || off.abs() > 1.0 { println!("timesync: clock set from {} (was off by {:+.1} s)", name, off); }
            return 0;
        }
    }
    if !quiet { eprintln!("timesync: no time server answered"); }
    1
}

fn now_us() -> i64 { let (s, ns) = sys::clock_realtime(); s as i64 * 1_000_000 + ns as i64 / 1000 }

/// `dhclient -w`, the network service: a client for every wired interface
/// that has a cable, now or later: a card without a cable at boot, a USB
/// adapter or a phone plugged in, a cable moved to another network. A
/// wireless adapter that comes later joins a saved network. One that is on a
/// network without having an address gets a client too, when no `wifi` command
/// is about to start one.
fn dhcp_watch() -> i32 {
    struct If { name: String, wlan: bool, carrier: bool, pid: i32, tries: u32, next: u64 }
    let start = |cmd: &[&str]| -> i32 {
        let pid = sys::fork() as i32;
        if pid == 0 {
            if cmd[0] == "wifi" { sys::execve("/bin/wifi", cmd, &[String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin")]); sys::exit(127); }
            sys::exit(dhclient(&cmd[1..].iter().map(|s| String::from(*s)).collect::<Vec<_>>()));
        }
        pid
    };
    let mut known: Vec<If> = Vec::new();
    let mut first = true;
    loop {
        let conf = fs::read_to_string(NETCONF).unwrap_or_default();
        let fixed: Vec<&str> = conf.lines().filter_map(|l| l.strip_prefix("static ")?.split_whitespace().next()).collect();
        // (the cables and bridges of containers get their addresses from who made them)
        let names: Vec<String> = net::interfaces().into_iter().filter(|n| !fixed.contains(&n.as_str()) && !fs::exists(&format!("/sys/devices/virtual/net/{}", n))).collect();
        known.retain(|k| names.contains(&k.name));
        let now = sys::clock_monotonic_ms();
        for n in names {
            let Some(info) = net::ifinfo(&n) else { continue };
            if info.flags & 0x8 != 0 { continue; }
            let k = match known.iter().position(|k| k.name == n) {
                Some(k) => k,
                None => {
                    let wlan = net::text_ioctl(0x89F2, &n, &[]).map_or(false, |s| s.lines().any(|l| l.starts_with("state: ")));
                    if !wlan { net::set_flags(&n, 1, 0); }
                    // (at boot the network script has already run `wifi auto`)
                    if wlan && !first && fs::exists(WLANCONF) { start(&["wifi", "auto", "-q"]); }
                    known.push(If { name: n.clone(), wlan, carrier: false, pid: 0, tries: 0, next: 0 });
                    known.len() - 1
                }
            };
            let k = &mut known[k];
            let carrier = if k.wlan {
                info.addr.is_none_or(|a| a == [0; 4]) && !fs::exists(&format!("/run/wifi-{}.lock", n))
                    && net::text_ioctl(0x89F2, &n, &[]).map_or(false, |s| s.lines().any(|l| l == "state: Run"))
            } else { info.flags & 0x40 != 0 };
            // (`wifi` and the desktop's panel ask for an address themselves: they come first)
            if carrier && !k.carrier { k.next = now + if k.wlan { 3000 } else { 0 }; k.tries = 0; }
            k.carrier = carrier;
            // again after 5, 10, 20 ... 300 s when no server has answered
            if carrier && k.pid == 0 && k.next != 0 && now >= k.next {
                k.next = 0;
                k.pid = start(&["dhclient", "-b", "-q", &n]);
            }
        }
        let mut st = 0;
        loop {
            let pid = sys::wait4(-1, &mut st, process::WNOHANG) as i32;
            if pid <= 0 { break; }
            if let Some(k) = known.iter_mut().find(|k| k.pid == pid) {
                k.pid = 0;
                if process::exit_code(st) != 0 { k.next = sys::clock_monotonic_ms() + (5000u64 << k.tries.min(6)).min(300_000); k.tries += 1; }
            }
        }
        first = false;
        sys::sleep_ms(1000);
    }
}

/// In the background: nobody who reads what this program printed (`wifi
/// connect x | tail`) waits for it to end.
fn detach() {
    tnu::io::flush();
    let n = sys::open("/dev/null", sys::O_RDWR, 0) as i32;
    if n >= 0 { for fd in 0..3 { sys::dup2(n, fd); } if n > 2 { sys::close(n); } }
}

fn dhclient(a: &[String]) -> i32 {
    if sys::geteuid() != 0 { eprintln!("dhclient: must be root"); return 1; }
    if a.iter().any(|x| x == "-w") { return dhcp_watch(); }
    let once = a.iter().any(|x| x == "-1");
    let background = a.iter().any(|x| x == "-b");
    let quiet = a.iter().any(|x| x == "-q");
    let mut ifs: Vec<String> = a.iter().filter(|x| !x.starts_with('-')).cloned().collect();
    if ifs.is_empty() {
        ifs = net::interfaces().into_iter().filter(|n| net::ifinfo(n).map(|i| i.flags & 0x8 == 0).unwrap_or(false)).collect();
        // those with a fixed address keep it, unless named on the command line
        let conf = fs::read_to_string(NETCONF).unwrap_or_default();
        let fixed: Vec<&str> = conf.lines().filter_map(|l| l.strip_prefix("static ")?.split_whitespace().next()).collect();
        ifs.retain(|n| !fixed.contains(&n.as_str()));
        if ifs.is_empty() && !fixed.is_empty() { return 0; }
    }
    if ifs.is_empty() { eprintln!("dhclient: no network interfaces"); return 1; }
    // one client per interface: an older one (started at boot by 'wifi auto'
    // or the network service) would compete for port 68 and the replies. Two
    // that start together (`wifi auto` and the desktop's panel at login) take
    // turns, and the second is content with what the first one got
    let locks: Vec<i32> = ifs.iter().map(|n| sys::open(&format!("/run/dhclient-{}.lock", n), sys::O_RDWR | sys::O_CREAT | sys::O_CLOEXEC, 0o600) as i32).filter(|fd| *fd >= 0).collect();
    let client = |n: &str| fs::read_to_string(&format!("/run/dhclient-{}.pid", n)).ok().and_then(|t| t.trim().parse::<i32>().ok())
        .filter(|&p| p > 1 && p != sys::getpid() as i32 && fs::read_to_string(&format!("/proc/{}/cmdline", p)).map_or(false, |c| c.contains("dhclient")));
    let mut waited = false;
    for fd in &locks { if sys::flock(*fd, 2 | 4) < 0 { waited = true; sys::flock(*fd, 2); } }
    let unlock = || for fd in &locks { sys::flock(*fd, 8); };
    if waited && ifs.iter().all(|n| client(n).is_some() && net::ifinfo(n).and_then(|i| i.addr).is_some_and(|a| a != [0; 4])) {
        for n in &ifs { if let (false, Some(a)) = (quiet, net::ifinfo(n).and_then(|i| i.addr)) { println!("bound to {} ({}, by another dhclient)", ip4(a), n); } }
        return 0;
    }
    for ifname in &ifs {
        if let Some(pid) = client(ifname) {
            sys::kill(pid, 9); // nothing to clean up: the new client takes over the lease
            sys::sleep_ms(200);
        }
        sys::unlink(&format!("/run/dhclient-{}.pid", ifname));
    }
    let mut leases: Vec<(String, [u8; 6], Lease)> = Vec::new();
    for ifname in &ifs {
        let Some(info) = net::ifinfo(ifname) else { eprintln!("dhclient: {}: no such interface", ifname); continue };
        net::set_flags(ifname, 1, 0);
        // wireless: no DHCP before the association and WPA2 handshake are done
        // (the replies could not get through, and the error would mislead)
        let wl = net::text_ioctl(0x89F2, ifname, &[]).ok();
        let wl_down = wl.as_ref().map_or(false, |s| s.lines().any(|l| l.starts_with("state: ")) && !s.lines().any(|l| l == "state: Run"));
        if wl_down || info.flags & 0x10000 == 0 && wl.as_ref().map(|s| s.contains("status: no carrier") || s.contains("not associated")).unwrap_or(false) {
            if !quiet { println!("dhclient: {}: no carrier (wireless not associated: use: wifi connect <ssid>)", ifname); }
            continue;
        }
        let fd = net::socket(net::AF_INET, net::SOCK_DGRAM | net::SOCK_CLOEXEC, 0);
        if fd < 0 { eprintln!("dhclient: socket: {}", sys::strerror(fd)); return 1; }
        let fd = fd as i32;
        net::setsockopt_int(fd, net::SOL_SOCKET, net::SO_REUSEADDR, 1);
        net::setsockopt_int(fd, net::SOL_SOCKET, net::SO_BROADCAST, 1);
        net::setsockopt(fd, net::SOL_SOCKET, net::SO_BINDTODEVICE, &sys::cstr(ifname));
        net::set_timeout(fd, 500);
        if net::bind(fd, &net::sockaddr(Ip::V4([0; 4]), 68)) < 0 { eprintln!("dhclient: bind port 68 failed"); sys::close(fd); continue; }
        let xid = (sys::clock_monotonic_ms() as u32).wrapping_mul(2654435761) ^ u32::from_be_bytes([info.mac[2], info.mac[3], info.mac[4], info.mac[5]]);
        if !quiet { println!("DHCPDISCOVER on {} to 255.255.255.255 port 67", ifname); }
        let Some((_, offer)) = dhcp_exchange(fd, ifname, &info.mac, xid, 1, None, [0; 4], &[2], 6) else {
            println!("dhclient: {}: no DHCPOFFERS received", ifname);
            // wireless: say what the radio got, so the cause shows (no group key, decrypt errors...)
            if let Ok(st) = net::text_ioctl(0x89F2, ifname, &[]) {
                for l in st.lines() {
                    if let Some(rx) = l.strip_prefix("rx: ") { println!("dhclient: {}: radio {}", ifname, rx); }
                    if let Some(c) = l.strip_prefix("counters: ") { println!("dhclient: {}: driver: {}", ifname, c); }
                }
            }
            if info.mac == [0; 6] { println!("dhclient: {}: the interface has no address of its own (00:00:00:00:00:00)", ifname); }
            sys::close(fd); continue
        };
        if !quiet { println!("DHCPOFFER of {} from {}", ip4(offer.ip), ip4(offer.server)); println!("DHCPREQUEST for {} on {}", ip4(offer.ip), ifname); }
        match dhcp_exchange(fd, ifname, &info.mac, xid, 3, Some((offer.ip, offer.server)), [0; 4], &[5, 6], 3) {
            Some((5, ack)) => {
                if !quiet { println!("DHCPACK of {} from {}", ip4(ack.ip), ip4(ack.server)); }
                apply_lease(ifname, &ack, info.addr);
                println!("bound to {} -- renewal in {} seconds. ({}: gw {}, dns {})", ip4(ack.ip), ack.lease / 2, ifname,
                    ack.router.map(ip4).unwrap_or(String::from("none")), ack.dns.iter().map(|d| ip4(*d)).collect::<Vec<_>>().join(" "));
                leases.push((ifname.clone(), info.mac, ack));
            }
            Some(_) => println!("dhclient: {}: DHCPNAK", ifname),
            None => println!("dhclient: {}: no DHCPACK", ifname),
        }
        sys::close(fd);
    }
    if leases.is_empty() { return 1; }
    // the network is up: set the clock (HTTPS needs it) without holding up the caller
    if sys::fork() == 0 { if background { detach(); } sys::exit(timesync(&[String::from("-q")])); }
    if once { unlock(); return 0; }
    // keep the leases: renew at T1 (lease/2); -b detaches first
    if background { if sys::fork() != 0 { return 0; } detach(); }
    let me = format!("{}\n", sys::getpid());
    for (ifname, _, _) in &leases { let _ = fs::write(&format!("/run/dhclient-{}.pid", ifname), me.as_bytes()); }
    unlock();
    loop {
        let wait = leases.iter().map(|l| (l.2.lease as u64 / 2).max(60)).min().unwrap_or(1800);
        sys::sleep_ms(wait * 1000);
        for (ifname, mac, l) in leases.iter_mut() {
            let fd = net::socket(net::AF_INET, net::SOCK_DGRAM | net::SOCK_CLOEXEC, 0) as i32;
            if fd < 0 { continue; }
            net::setsockopt_int(fd, net::SOL_SOCKET, net::SO_REUSEADDR, 1);
            net::setsockopt_int(fd, net::SOL_SOCKET, net::SO_BROADCAST, 1);
            net::setsockopt(fd, net::SOL_SOCKET, net::SO_BINDTODEVICE, &sys::cstr(ifname));
            net::set_timeout(fd, 500);
            net::bind(fd, &net::sockaddr(Ip::V4([0; 4]), 68));
            let xid = sys::clock_monotonic_ms() as u32 ^ 0x5a5a1234;
            if let Some((5, ack)) = dhcp_exchange(fd, ifname, mac, xid, 3, Some((l.ip, l.server)), l.ip, &[5, 6], 3) {
                apply_lease(ifname, &ack, Some(l.ip));
                sys::klog(&format!("dhclient: {}: renewed {} for {} s", ifname, ip4(ack.ip), ack.lease));
                *l = ack;
            }
            sys::close(fd);
        }
    }
}

// ------------------------------------------------------------ netstat

const TCP_STATES: [&str; 12] = ["", "ESTABLISHED", "SYN_SENT", "SYN_RECV", "FIN_WAIT1", "FIN_WAIT2", "TIME_WAIT", "CLOSE", "CLOSE_WAIT", "LAST_ACK", "LISTEN", "CLOSING"];

fn proc_addr(s: &str) -> String {
    let Some((a, p)) = s.split_once(':') else { return String::from(s) };
    let port = u16::from_str_radix(p, 16).unwrap_or(0);
    let ip = if a.len() == 8 { Ip::V4(hex4(a)) } else {
        let mut b = [0u8; 16];
        for k in 0..4 { let w = u32::from_str_radix(&a[8 * k..8 * k + 8], 16).unwrap_or(0).to_le_bytes(); b[4 * k..4 * k + 4].copy_from_slice(&w); }
        Ip::V6(b)
    };
    let ps = if port == 0 { String::from("*") } else { port.to_string() };
    match ip { Ip::V6(_) => format!("[{}]:{}", ip, ps), _ => format!("{}:{}", ip, ps) }
}

fn netstat(a: &[String]) -> i32 {
    let opts: String = a.iter().filter(|x| x.starts_with('-')).map(|x| x.trim_start_matches('-')).collect();
    if opts.contains('r') { return route(&[String::from("-n")]); }
    if opts.contains('i') {
        println!("{:<8} {:>6} {:>10} {:>6} {:>10} {:>6}", "Iface", "MTU", "RX-OK", "RX-ERR", "TX-OK", "TX-ERR");
        for n in net::interfaces() { if let Some(i) = net::ifinfo(&n) { println!("{:<8} {:>6} {:>10} {:>6} {:>10} {:>6}", n, i.mtu, i.rx.0, i.errs.0, i.tx.0, i.errs.1); } }
        return 0;
    }
    let all = opts.contains('a') || opts.contains('l');
    let only_listen = opts.contains('l');
    let want_tcp = opts.contains('t') || !opts.contains('u');
    let want_udp = opts.contains('u') || !opts.contains('t');
    println!("Active Internet connections{}", if all { " (servers and established)" } else { " (w/o servers)" });
    println!("{:<6} {:>6} {:>6} {:<42} {:<42} {}", "Proto", "Recv-Q", "Send-Q", "Local Address", "Foreign Address", "State");
    for (file, proto) in [("/proc/net/tcp", "tcp"), ("/proc/net/tcp6", "tcp6"), ("/proc/net/udp", "udp"), ("/proc/net/udp6", "udp6")] {
        if proto.starts_with("tcp") && !want_tcp { continue; }
        if proto.starts_with("udp") && !want_udp { continue; }
        for l in fs::read_to_string(file).unwrap_or_default().lines().skip(1) {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 5 { continue; }
            let st = usize::from_str_radix(f[3], 16).unwrap_or(0);
            let state = if proto.starts_with("tcp") { TCP_STATES.get(st).copied().unwrap_or("?") } else { "" };
            let listening = state == "LISTEN" || (proto.starts_with("udp") && f[2].ends_with(":0000"));
            if only_listen && !listening { continue; }
            if !all && listening { continue; }
            let (tx, rx) = f[4].split_once(':').unwrap_or(("0", "0"));
            println!("{:<6} {:>6} {:>6} {:<42} {:<42} {}", proto, u64::from_str_radix(rx, 16).unwrap_or(0), u64::from_str_radix(tx, 16).unwrap_or(0), proc_addr(f[1]), proc_addr(f[2]), state);
        }
    }
    if opts.contains('x') || (all && !opts.contains('t') && !opts.contains('u')) {
        println!("Active UNIX domain sockets");
        for l in fs::read_to_string("/proc/net/unix").unwrap_or_default().lines().skip(1) {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() >= 7 { println!("unix   {:<8} {}", if f[4] == "0001" { "STREAM" } else { "DGRAM" }, f.get(7).copied().unwrap_or("")); }
        }
    }
    0
}

// ------------------------------------------------------------ wireless


// ------------------------------------------------------------ DNS / TCP tools

fn host(a: &[String]) -> i32 {
    let Some(name) = a.iter().find(|x| !x.starts_with('-')) else { eprintln!("usage: host <name>"); return 1 };
    match net::resolve(name) {
        Ok(v) => { for ip in v { println!("{} has {}address {}", name, if ip.is_v6() { "IPv6 " } else { "" }, ip); } 0 }
        Err(e) => { eprintln!("host: {}", e); 1 }
    }
}

/// Plain HTTP/1.1 GET (https is handled by curl/wget from universev2).
fn httpget(a: &[String]) -> i32 {
    let pos: Vec<&String> = a.iter().filter(|x| !x.starts_with('-')).collect();
    let Some(url) = pos.first() else { eprintln!("usage: httpget [-O file] http://host[:port]/path"); return 1 };
    let out = a.iter().position(|x| x == "-O").and_then(|p| a.get(p + 1)).cloned();
    let Some(rest) = url.strip_prefix("http://") else { eprintln!("httpget: only http:// URLs (use curl for https)"); return 1 };
    let (hostport, path) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "/") };
    let (h, port) = match hostport.rsplit_once(':') { Some((h, p)) if !h.contains(':') || h.ends_with(']') => (h, p.parse().unwrap_or(80)), _ => (hostport, 80) };
    let fd = match net::tcp_connect(h, port) { Ok(f) => f, Err(e) => { eprintln!("httpget: {}", e); return 1; } };
    let req = format!("GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: FreeTNU-httpget/1.0\r\nConnection: close\r\n\r\n", path, hostport);
    net::write_all(fd, req.as_bytes());
    let mut data = Vec::new(); let mut b = [0u8; 16384];
    loop { let n = sys::read(fd, &mut b); if n <= 0 { break; } data.extend_from_slice(&b[..n as usize]); }
    sys::close(fd);
    let Some(hend) = data.windows(4).position(|w| w == b"\r\n\r\n") else { eprintln!("httpget: malformed response"); return 1 };
    let head = String::from_utf8_lossy(&data[..hend]).into_owned();
    let mut body = data[hend + 4..].to_vec();
    eprintln!("{}", head.lines().next().unwrap_or(""));
    if head.to_ascii_lowercase().contains("transfer-encoding: chunked") {
        let mut outb = Vec::new(); let mut i = 0;
        while i < body.len() {
            let Some(e) = body[i..].windows(2).position(|w| w == b"\r\n") else { break };
            let sz = usize::from_str_radix(core::str::from_utf8(&body[i..i + e]).unwrap_or("0").split(';').next().unwrap_or("0").trim(), 16).unwrap_or(0);
            if sz == 0 { break; }
            let s = i + e + 2; outb.extend_from_slice(&body[s..(s + sz).min(body.len())]); i = s + sz + 2;
        }
        body = outb;
    }
    match out { Some(f) => { if fs::write(&f, &body).is_err() { eprintln!("httpget: cannot write {}", f); return 1; } eprintln!("saved {} bytes to {}", body.len(), f); } None => { if !net::write_all(1, &body) { return 1; } } }
    0
}
