//! AF_NETLINK, NETLINK_ROUTE: links, addresses, routes and neighbours are
//! listed, changed and watched with it (getifaddrs, iproute2, status bars,
//! avahi). What changes by any way, ioctl included, is told to the sockets
//! that joined the multicast group of that kind.
use super::iface::{IfKind, Ifnet, IFF_LOOPBACK, IFF_RUNNING, IFF_UP};
use super::socket::EINVAL;
use super::{addr, NetState};
use alloc::vec::Vec;
use alloc::string::String;

const NLMSG_ERROR: u16 = 2;
const NLMSG_DONE: u16 = 3;
const NEWLINK: u16 = 16;
const DELLINK: u16 = 17;
const GETLINK: u16 = 18;
const SETLINK: u16 = 19;
const NEWADDR: u16 = 20;
const DELADDR: u16 = 21;
const GETADDR: u16 = 22;
const NEWROUTE: u16 = 24;
const DELROUTE: u16 = 25;
const GETROUTE: u16 = 26;
const NEWNEIGH: u16 = 28;
const DELNEIGH: u16 = 29;
const GETNEIGH: u16 = 30;
const NEWRULE: u16 = 32;
const GETRULE: u16 = 34;

const F_MULTI: u16 = 2;
const F_ACK: u16 = 4;
const F_DUMP: u16 = 0x300;
const F_REPLACE: u16 = 0x100;
const F_EXCL: u16 = 0x200;
const F_CREATE: u16 = 0x400;
const F_DUMP_FILTERED: u16 = 0x20;

// multicast groups
const G_LINK: u32 = 1;
const G_NEIGH: u32 = 3;
const G_ADDR4: u32 = 5;
const G_ROUTE4: u32 = 7;
const G_ADDR6: u32 = 9;
const G_ROUTE6: u32 = 11;

/// What a program that does not read may let pile up.
pub(super) const QUEUE_MAX: usize = 1024;

const EPERM: i64 = -1;
const ESRCH: i64 = -3;
const EEXIST: i64 = -17;
const ENODEV: i64 = -19;
const ENETUNREACH: i64 = -101;
const EADDRNOTAVAIL: i64 = -99;
const EOPNOTSUPP: i64 = -95;

fn align4(v: &mut Vec<u8>) { while v.len() % 4 != 0 { v.push(0); } }

pub(super) fn attr(v: &mut Vec<u8>, ty: u16, data: &[u8]) {
    v.extend_from_slice(&((4 + data.len()) as u16).to_le_bytes());
    v.extend_from_slice(&ty.to_le_bytes());
    v.extend_from_slice(data);
    align4(v);
}
pub(super) fn attr32(v: &mut Vec<u8>, ty: u16, x: u32) { attr(v, ty, &x.to_le_bytes()); }
fn name_attr(v: &mut Vec<u8>, i: &Ifnet) { let mut n = i.name.as_bytes().to_vec(); n.push(0); attr(v, 3, &n); }

pub(super) fn msg(ty: u16, flags: u16, seq: u32, pid: u32, body: &[u8]) -> Vec<u8> {
    let mut m = Vec::with_capacity(16 + body.len());
    m.extend_from_slice(&((16 + body.len()) as u32).to_le_bytes());
    m.extend_from_slice(&ty.to_le_bytes());
    m.extend_from_slice(&flags.to_le_bytes());
    m.extend_from_slice(&seq.to_le_bytes());
    m.extend_from_slice(&pid.to_le_bytes());
    m.extend_from_slice(body);
    align4(&mut m);
    m
}

/// One attribute of a request.
pub(super) fn find(d: &[u8], ty: u16) -> Option<&[u8]> {
    let mut at = 0;
    while at + 4 <= d.len() {
        let len = u16::from_le_bytes([d[at], d[at + 1]]) as usize;
        if len < 4 || at + len > d.len() { return None; }
        if u16::from_le_bytes([d[at + 2], d[at + 3]]) & 0x3fff == ty { return Some(&d[at + 4..at + len]); }
        at += (len + 3) & !3;
    }
    None
}
pub(super) fn find32(d: &[u8], ty: u16) -> Option<u32> { find(d, ty).and_then(|v| v.get(..4)).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]])) }
fn get32(d: &[u8], at: usize) -> u32 { d.get(at..at + 4).map_or(0, |v| u32::from_le_bytes([v[0], v[1], v[2], v[3]])) }

// ------------------------------------------------------------ what there is

/// Counters change all the time: they are in answers, not in what is compared
/// for the multicast groups.
fn link_body(i: &Ifnet, counters: bool) -> Vec<u8> {
    let lo = i.kind == IfKind::Loopback;
    let running = super::sysfs::running(i);
    let mut b = alloc::vec![0u8, 0];
    b.extend_from_slice(&(if lo { 772u16 } else if i.kind == IfKind::Tun { 65534 } else { 1 }).to_le_bytes());
    b.extend_from_slice(&i.index.to_le_bytes());
    let mut fl = super::ioctl::linux_flags(i) & !IFF_RUNNING;
    if running { fl |= IFF_RUNNING | super::iface::IFF_LOWER_UP; }
    b.extend_from_slice(&fl.to_le_bytes());
    b.extend_from_slice(&0u32.to_le_bytes());
    name_attr(&mut b, i);
    attr32(&mut b, 13, 1000); // TXQLEN
    attr(&mut b, 16, &[if lo { 0 } else if running { 6 } else { 2 }]); // OPERSTATE: unknown, up, down
    attr(&mut b, 17, &[0]); // LINKMODE
    attr32(&mut b, 4, i.mtu as u32);
    attr32(&mut b, 27, 0); // GROUP
    attr32(&mut b, 30, 0); // PROMISCUITY
    attr32(&mut b, 31, 1); attr32(&mut b, 32, 1); // NUM_TX_QUEUES, NUM_RX_QUEUES
    attr(&mut b, 33, &[running as u8]); // CARRIER
    attr(&mut b, 6, if lo { b"noqueue\0" } else { b"fq_codel\0" }); // QDISC
    if i.master != 0 { attr32(&mut b, 10, i.master); }
    if i.driver.peer() != 0 { attr32(&mut b, 5, i.driver.peer()); }
    if let Some(k) = i.driver.virt() {
        let mut info = Vec::new();
        let mut z = k.as_bytes().to_vec(); z.push(0);
        attr(&mut info, 1, &z);
        if let Some(d) = i.driver.made_of() { attr(&mut info, 2, &d); }
        if i.master != 0 { attr(&mut info, 4, b"bridge\0"); }
        attr(&mut b, 18, &info);
    }
    attr(&mut b, 1, &i.mac); // ADDRESS
    if !lo && i.driver.virt().is_none() && i.own != [0; 6] { attr(&mut b, 54, &i.own); } // PERM_ADDRESS
    attr(&mut b, 2, &if lo { [0u8; 6] } else { [0xff; 6] }); // BROADCAST
    if counters {
        let st = &i.stats;
        let f = [st.ipackets, st.opackets, st.ibytes, st.obytes, st.ierrors, st.oerrors, st.idrops, st.odrops];
        let (mut s32, mut s64) = ([0u8; 96], [0u8; 192]);
        for (k, v) in f.iter().enumerate() { s32[k * 4..k * 4 + 4].copy_from_slice(&(*v as u32).to_le_bytes()); s64[k * 8..k * 8 + 8].copy_from_slice(&v.to_le_bytes()); }
        attr(&mut b, 23, &s64); attr(&mut b, 7, &s32);
    }
    b
}

fn scope6(a: &[u8; 16]) -> u8 { if a[0] == 0xfe && a[1] & 0xc0 == 0x80 { 253 } else if *a == addr::LOOPBACK6 { 254 } else { 0 } }

fn addr_bodies(i: &Ifnet, fam: u8) -> Vec<(u32, Vec<u8>)> {
    let mut out = Vec::new();
    // valid and preferred lifetimes, creation and change times
    let life = |b: &mut Vec<u8>, forever: bool| { let mut c = [0u8; 16]; let v = if forever { u32::MAX } else { 86400 }; c[..4].copy_from_slice(&v.to_le_bytes()); c[4..8].copy_from_slice(&v.to_le_bytes()); attr(b, 6, &c); };
    if fam != 10 {
        for a in &i.v4 {
            let mut b = alloc::vec![2u8, a.prefix, 0x80, if i.kind == IfKind::Loopback { 254 } else { 0 }];
            b.extend_from_slice(&i.index.to_le_bytes());
            attr(&mut b, 1, &a.addr); attr(&mut b, 2, &a.addr); // ADDRESS, LOCAL
            if i.kind != IfKind::Loopback { attr(&mut b, 4, &a.broadcast); }
            name_attr(&mut b, i);
            attr32(&mut b, 8, 0x80); // FLAGS: permanent
            life(&mut b, true);
            out.push((G_ADDR4, b));
        }
    }
    if fam != 2 {
        for a in &i.v6 {
            let fl: u32 = if a.flags & super::iface::IN6_IFF_TENTATIVE != 0 { 0x40 } else { 0 } | if a.flags & super::iface::IN6_IFF_AUTOCONF == 0 { 0x80 } else { 0 };
            let mut b = alloc::vec![10u8, a.prefix, fl as u8, scope6(&a.addr)];
            b.extend_from_slice(&i.index.to_le_bytes());
            attr(&mut b, 1, &a.addr);
            life(&mut b, fl & 0x80 != 0);
            attr32(&mut b, 8, fl);
            out.push((G_ADDR6, b));
        }
    }
    out
}

fn route4(n: &NetState, r: &super::route::Route4) -> Vec<u8> {
    // table main, protocol kernel or boot, scope link or universe, unicast
    let mut b = alloc::vec![2u8, r.prefix, 0, 0, 254, if r.gateway.is_some() { 3 } else { 2 }, if r.gateway.is_some() { 0 } else { 253 }, 1, 0, 0, 0, 0];
    attr32(&mut b, 15, 254); // TABLE
    if r.prefix > 0 { attr(&mut b, 1, &r.dst); }
    if r.metric > 0 { attr32(&mut b, 6, r.metric); }
    if r.gateway.is_none() { if let Some(a) = n.ifp(r.ifindex).and_then(|i| i.v4.iter().find(|a| addr::match4(&r.dst, &a.addr, r.prefix)).map(|a| a.addr).or(i.primary4())) { attr(&mut b, 7, &a); } } // PREFSRC
    if let Some(g) = r.gateway { attr(&mut b, 5, &g); }
    attr32(&mut b, 4, r.ifindex);
    b
}

fn route6(r: &super::route::Route6) -> Vec<u8> {
    let mut b = alloc::vec![10u8, r.prefix, 0, 0, 254, if r.gateway.is_some() { 9 } else { 2 }, 0, 1, 0, 0, 0, 0];
    attr32(&mut b, 15, 254);
    if r.prefix > 0 { attr(&mut b, 1, &r.dst); }
    attr32(&mut b, 6, r.metric);
    if let Some(g) = r.gateway { attr(&mut b, 5, &g); }
    attr32(&mut b, 4, r.ifindex);
    attr(&mut b, 20, &[0]); // PREF: medium
    b
}

fn neigh(fam: u8, ip: &[u8], ifindex: u32, mac: Option<[u8; 6]>, permanent: bool, fresh: bool, router: bool) -> Vec<u8> {
    // NUD_: incomplete, reachable, stale, permanent
    let state: u16 = if permanent { 0x80 } else if mac.is_none() { 1 } else if fresh { 2 } else { 4 };
    let mut b = alloc::vec![fam, 0, 0, 0];
    b.extend_from_slice(&ifindex.to_le_bytes());
    b.extend_from_slice(&state.to_le_bytes());
    b.extend_from_slice(&[if router { 0x80 } else { 0 }, 1]);
    attr(&mut b, 1, ip);
    if let Some(m) = mac { attr(&mut b, 2, &m); }
    b
}

fn neighbours(n: &NetState, fam: u8) -> Vec<Vec<u8>> {
    let now = super::now_ms();
    let mut v = Vec::new();
    if fam != 10 { for e in &n.arp.entries { v.push(neigh(2, &e.ip, e.ifindex, e.mac, e.permanent, e.expires > now, false)); } }
    if fam != 2 { for e in &n.nd.entries { v.push(neigh(10, &e.ip, e.ifindex, e.mac, false, e.expires > now, e.router)); } }
    v
}

// ------------------------------------------------------------- multicast

/// Everything the groups are about, as (group, what identifies it, message).
fn state(n: &NetState, groups: u64) -> Vec<(u32, Vec<u8>, Vec<u8>)> {
    let on = |g: u32| groups & 1 << (g - 1) != 0;
    let mut v = Vec::new();
    for i in n.ifs.iter().filter(|i| i.shown()) {
        if on(G_LINK) { v.push((G_LINK, i.index.to_le_bytes().to_vec(), link_body(i, false))); }
        if on(G_ADDR4) || on(G_ADDR6) { for (g, b) in addr_bodies(i, 0) { if on(g) { let mut k = b[..2].to_vec(); k.extend_from_slice(&b[4..]); k.truncate(if g == G_ADDR4 { 14 } else { 26 }); v.push((g, k, b)); } } }
    }
    if on(G_ROUTE4) { for r in &n.routes.v4 { let b = route4(n, r); v.push((G_ROUTE4, b.clone(), b)); } }
    if on(G_ROUTE6) { for r in &n.routes.v6 { let b = route6(r); v.push((G_ROUTE6, b.clone(), b)); } }
    if on(G_NEIGH) { for b in neighbours(n, 0) { let mut k = b[..8].to_vec(); k.extend_from_slice(&b[12..if b[0] == 2 { 20 } else { 32 }]); v.push((G_NEIGH, k, b)); } }
    v
}

/// What the listeners were told last (NetState::told): their groups, and (group, key, message).
pub type Told = (u64, Vec<(u32, Vec<u8>, Vec<u8>)>);

/// A listener of NETLINK_ROUTE (NETLINK_KOBJECT_UEVENT has groups of its own).
fn routes(s: &super::socket::Socket) -> bool { s.domain == super::socket::Domain::Netlink && s.proto == 0 }

/// Tell the listeners what is different from the last time. True if there was
/// something to tell.
pub fn notify(n: &mut NetState) -> bool {
    let groups = n.sockets.values().filter(|s| routes(s)).fold(0, |a, s| a | s.nl_groups);
    if groups == 0 { if n.told.0 != 0 { n.told = (0, Vec::new()); } return false; }
    let now = state(n, groups);
    // a group nobody listened to until now starts from what there is
    let known = n.told.0;
    let before = core::mem::replace(&mut n.told, (groups, now.clone())).1;
    let mut out: Vec<(u32, Vec<u8>)> = Vec::new();
    let new_type = |g: u32| match g { G_LINK => NEWLINK, G_ADDR4 | G_ADDR6 => NEWADDR, G_NEIGH => NEWNEIGH, _ => NEWROUTE };
    for (g, k, b) in &before { if !now.iter().any(|x| x.0 == *g && x.1 == *k) { out.push((*g, msg(new_type(*g) + 1, 0, 0, 0, b))); } }
    for (g, k, b) in &now {
        if known & 1 << (g - 1) == 0 { continue; }
        if !before.iter().any(|x| x.0 == *g && x.1 == *k && x.2 == *b) { out.push((*g, msg(new_type(*g), 0, 0, 0, b))); }
    }
    if out.is_empty() { return false; }
    for s in n.sockets.values_mut().filter(|s| s.nl_groups != 0 && routes(s)) {
        for (g, m) in &out { if s.nl_groups & 1 << (g - 1) != 0 && s.nl_reply.len() < QUEUE_MAX { s.nl_reply.push_back(m.clone()); } }
    }
    true
}

// --------------------------------------------------------------- uevents

/// NETLINK_KOBJECT_UEVENT: which devices came, went or changed. Group 1 has
/// the kernel's messages, group 2 the same in the form in which udevd passes
/// them on: there is no udevd here, and libudev may listen to either. The
/// libudev of the desktop, libudev-zero, wants the kernel's in group 3.
pub const KOBJECT_UEVENT: u32 = 15;

static UEVENTS: spin::Mutex<Vec<(String, Vec<u8>)>> = spin::Mutex::new(Vec::new());
static SEQNUM: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);

/// A device came, went or changed: `path` is its directory in /sys, `props`
/// lines of KEY=VALUE. They are sent at the next tick: the caller may hold
/// any lock.
pub fn uevent(action: &str, path: &str, subsystem: &str, props: &str) {
    let dev = path.strip_prefix("/sys").unwrap_or(path);
    let seq = SEQNUM.fetch_add(1, core::sync::atomic::Ordering::Relaxed) + 1;
    let mut b = alloc::format!("ACTION={}\0DEVPATH={}\0SUBSYSTEM={}\0", action, dev, subsystem);
    for l in props.lines().filter(|l| l.contains('=')) { b.push_str(l); b.push('\0'); }
    b.push_str(&alloc::format!("SEQNUM={}\0", seq));
    let mut q = UEVENTS.lock();
    if q.len() < QUEUE_MAX { q.push((alloc::format!("{}@{}\0", action, dev), b.into_bytes())); }
}
/// Somebody writes an action into the uevent file of a device, `udevadm trigger`
/// say: the message goes out once more. After the action there may be a UUID
/// and words KEY=VALUE.
pub fn asked(path: &str, text: &[u8]) -> i64 {
    use crate::fs::vfs::{self, Kind};
    let Ok(t) = core::str::from_utf8(text) else { return EINVAL };
    let mut w = t.trim_matches(|c: char| c.is_whitespace() || c == '\0').split_whitespace();
    let Some(action) = w.next().filter(|a| ["add", "remove", "change", "move", "online", "offline", "bind", "unbind"].contains(a)) else { return EINVAL };
    // (the directory itself, not one of the links that lead there)
    let mut dir = String::new();
    let mut left: Vec<String> = path.trim_end_matches("/uevent").split('/').rev().filter(|c| !c.is_empty()).map(String::from).collect();
    let mut hops = 0;
    let link = |p: &str| vfs::lookup(p, false).ok().and_then(|n| match &n.inner.lock().kind { Kind::Symlink(t) => Some(t.clone()), _ => None });
    while let Some(c) = left.pop() {
        match c.as_str() { "." => continue, ".." => { dir.truncate(dir.rfind('/').unwrap_or(0)); continue; } _ => {} }
        let p = alloc::format!("{}/{}", dir, c);
        match link(&p) {
            Some(t) if hops < 40 => { hops += 1; if t.starts_with('/') { dir.clear(); } left.extend(t.split('/').rev().filter(|c| !c.is_empty()).map(String::from)); }
            _ => dir = p,
        }
    }
    let is = |p: &str| dir.strip_prefix(p).is_some_and(|r| !r.contains('/'));
    let sub = match link(&alloc::format!("{}/subsystem", dir)) {
        Some(t) => String::from(t.rsplit('/').next().unwrap_or("")),
        None if is("/sys/module/") => String::from("module"),
        None if is("/sys/bus/") => String::from("bus"),
        None if dir.starts_with("/sys/bus/") && dir.contains("/drivers/") => String::from("drivers"),
        // (nobody is told of what belongs nowhere)
        None => return text.len() as i64,
    };
    let made = vfs::lookup(path, true).ok().and_then(|n| match &n.inner.lock().kind { Kind::Proc(p) => Some(*p), _ => None });
    let mut props = made.map(|p| crate::fs::procfs::generate(p, 0)).or_else(|| vfs::read_file(path)).map(|d| String::from_utf8_lossy(&d).into_owned()).unwrap_or_default();
    if !props.is_empty() && !props.ends_with('\n') { props.push('\n'); }
    props.push_str(&alloc::format!("SYNTH_UUID={}\n", w.next().unwrap_or("0")));
    for a in w.filter(|a| a.contains('=')) { props.push_str(&alloc::format!("SYNTH_ARG_{}\n", a)); }
    uevent(action, &dir, &sub, &props);
    text.len() as i64
}

/// What a program sends to others here: the real udevd passes the messages on
/// when its rules have run, and hands them to its workers. `to` is a sockaddr_nl.
/// The sender goes along before the message (MARK, its port, the group, its
/// process, user and group).
const MARK: &[u8; 4] = b"\xff\xffPG";
pub struct Sender { pub port: u32, pub group: u32, pub cred: (u32, u32, u32) }
/// There is a udevd: the kernel does not play its part any more.
static UDEVD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

fn pass_on(n: &mut NetState, id: usize, data: &[u8], to: Option<&[u8]>, admin: bool, cred: (u32, u32, u32)) -> Result<i64, i64> {
    let Some((port, groups)) = to.filter(|a| a.len() >= 12).map(|a| (get32(a, 4), get32(a, 8))) else { return Ok(data.len() as i64) };
    if groups != 0 && !admin { return Err(EPERM); }
    if groups & 2 != 0 && data.starts_with(b"libudev\0") { UDEVD.store(true, core::sync::atomic::Ordering::Relaxed); }
    let mine = autobind(n, id);
    let make = |group: u32| { let mut m = Vec::with_capacity(data.len() + 24); m.extend_from_slice(MARK); for v in [mine, group, cred.0, cred.1, cred.2] { m.extend_from_slice(&v.to_le_bytes()); } m.extend_from_slice(data); m };
    let mut there = port == 0;
    for (k, s) in n.sockets.iter_mut().filter(|(_, s)| s.domain == super::socket::Domain::Netlink && s.proto == KOBJECT_UEVENT) {
        let one = port != 0 && s.nl_port == port;
        there |= one;
        let group = groups & s.nl_groups as u32;
        if !one && (group == 0 || *k == id) || s.nl_reply.len() >= QUEUE_MAX { continue; }
        s.nl_reply.push_back(make(if one { 0 } else { 1 << group.trailing_zeros() }));
    }
    if there { Ok(data.len() as i64) } else { Err(-111) }
}

/// A message and who it is from.
pub fn sent_by(m: &[u8]) -> (Sender, &[u8]) {
    if m.len() >= 24 && m.starts_with(MARK) { return (Sender { port: get32(m, 4), group: get32(m, 8), cred: (get32(m, 12), get32(m, 16), get32(m, 20)) }, &m[24..]); }
    (Sender { port: 0, group: uevent_group(m), cred: (0, 0, 0) }, m)
}

pub fn uevents_waiting() -> bool { UEVENTS.try_lock().is_some_and(|q| !q.is_empty()) }
pub fn seqnum() -> u64 { SEQNUM.load(core::sync::atomic::Ordering::Relaxed) }

/// Hand the waiting messages to those who listen. True if somebody does.
pub fn send_uevents(n: &mut NetState) -> bool {
    let all = core::mem::take(&mut *UEVENTS.lock());
    let mut any = false;
    for s in n.sockets.values_mut().filter(|s| s.domain == super::socket::Domain::Netlink && s.proto == KOBJECT_UEVENT && s.nl_groups & 7 != 0) {
        for (head, props) in &all {
            if s.nl_reply.len() >= QUEUE_MAX { break; }
            if s.nl_groups & 5 != 0 { let mut m = Vec::from(head.as_bytes()); m.extend_from_slice(props); s.nl_reply.push_back(m); }
            if s.nl_groups & 2 != 0 && !UDEVD.load(core::sync::atomic::Ordering::Relaxed) {
                // struct udev_monitor_netlink_header; the hashes are for packet
                // filters, which nobody runs here: libudev looks again itself
                let mut m = Vec::from(&b"libudev\0"[..]);
                m.extend_from_slice(&0xFEED_CAFEu32.to_be_bytes());
                for v in [40u32, 40, props.len() as u32, 0, 0, 0, 0] { m.extend_from_slice(&v.to_le_bytes()); }
                m.extend_from_slice(props);
                s.nl_reply.push_back(m);
            }
            any = true;
        }
    }
    any
}

/// The group a message came by: the kernel's, or the other.
pub fn uevent_group(m: &[u8]) -> u32 { if m.starts_with(b"libudev\0") { 2 } else { 1 } }

// -------------------------------------------------------------- requests

/// A port of its own for a socket that did not choose one.
pub fn autobind(n: &mut NetState, id: usize) -> u32 {
    let Some((port, pid)) = n.sockets.get(&id).map(|s| (s.nl_port, s.pid)) else { return 0 };
    if port != 0 { return port; }
    let taken = n.sockets.values().any(|s| s.nl_port == pid);
    let port = if taken || pid == 0 { 0x8000_0000 | id as u32 } else { pid };
    if let Some(s) = n.sockets.get_mut(&id) { s.nl_port = port; }
    port
}

/// Families that have a name instead of a number: nl80211.rs.
pub const GENERIC: u32 = 16;
/// What nftables, iptables and conntrack use.
pub const NETFILTER: u32 = 12;

pub fn request(n: &mut NetState, id: usize, data: &[u8], admin: bool, to: &Named, who: (u32, &str), dst: Option<&[u8]>, cred: (u32, u32, u32)) -> Result<i64, i64> {
    if n.sockets.get(&id).is_some_and(|s| s.proto == KOBJECT_UEVENT) { return pass_on(n, id, data, dst, admin, cred); }
    if data.len() < 16 { return Err(EINVAL); }
    let pid = autobind(n, id);
    let proto = n.sockets.get(&id).map_or(0, |s| s.proto);
    if proto == NETFILTER {
        let out = super::nft::request(n, data, pid, admin, who);
        if let Some(s) = n.sockets.get_mut(&id) { s.nl_reply.extend(out); }
        return Ok(data.len() as i64);
    }
    let mut at = 0;
    while at + 16 <= data.len() {
        let len = get32(data, at) as usize;
        if len < 16 || at + len > data.len() { break; }
        let m = &data[at..at + len];
        at += (len + 3) & !3;
        let (ty, flags, seq) = (u16::from_le_bytes([m[4], m[5]]), u16::from_le_bytes([m[6], m[7]]), get32(m, 8));
        if ty < 16 { continue; } // NOOP, DONE...
        let mut out = Vec::new();
        let r = match proto {
            0 if ty >= NEWRULE && ty != GETRULE => Err(EOPNOTSUPP),
            // GET requests are the ones that end in 2
            0 if ty & 3 == 2 => get(n, ty, flags, &m[16..], &mut out),
            0 if !admin => Err(EPERM),
            0 => set(n, ty, flags, &m[16..], to).map(|_| ()),
            GENERIC => super::nl80211::request(n, ty, flags & F_DUMP == F_DUMP, &m[16..], admin, &mut out),
            _ => Err(EOPNOTSUPP),
        };
        let mut replies = Vec::new();
        let dump = proto == GENERIC && flags & F_DUMP == F_DUMP || proto == 0 && ty & 3 == 2 && (flags & F_DUMP == F_DUMP || ty == GETADDR || ty == GETRULE);
        match r {
            Ok(()) => {
                // as much as fits a page goes together
                let mut page: Vec<u8> = Vec::new();
                for (t, b) in &out {
                    let x = msg(*t, if dump { F_MULTI } else { 0 }, seq, pid, b);
                    if page.len() + x.len() > 4096 && !page.is_empty() { replies.push(core::mem::take(&mut page)); }
                    page.extend(x);
                }
                if !page.is_empty() { replies.push(page); }
                if dump { replies.push(msg(NLMSG_DONE, F_MULTI, seq, pid, &0i32.to_le_bytes())); }
                else if flags & F_ACK != 0 { let mut b = 0i32.to_le_bytes().to_vec(); b.extend_from_slice(&m[..16]); replies.push(msg(NLMSG_ERROR, 0x100, seq, pid, &b)); }
            }
            Err(e) => { let mut b = (e as i32).to_le_bytes().to_vec(); b.extend_from_slice(m); replies.push(msg(NLMSG_ERROR, 0, seq, pid, &b)); }
        }
        if let Some(s) = n.sockets.get_mut(&id) { s.nl_reply.extend(replies); }
    }
    notify(n);
    Ok(data.len() as i64)
}

fn link_of(n: &NetState, b: &[u8]) -> Result<u32, i64> {
    let idx = get32(b, 4);
    if idx != 0 { return n.ifp(idx).map(|i| i.index).ok_or(ENODEV); }
    let name = find(b.get(16..).unwrap_or(&[]), 3).map(|v| String::from_utf8_lossy(v).trim_end_matches('\0').into()).unwrap_or(String::new());
    n.ifindex(&name).ok_or(ENODEV)
}

fn get(n: &mut NetState, ty: u16, flags: u16, b: &[u8], out: &mut Vec<(u16, Vec<u8>)>) -> Result<(), i64> {
    let dump = flags & F_DUMP == F_DUMP;
    let fam = b.first().copied().unwrap_or(0);
    let _ = F_DUMP_FILTERED;
    match ty {
        GETLINK if dump => for i in n.ifs.iter().filter(|i| i.shown()) { out.push((NEWLINK, link_body(i, true))); },
        GETLINK => { let i = link_of(n, b)?; if let Some(i) = n.ifp(i).filter(|i| i.shown()) { out.push((NEWLINK, link_body(i, true))); } }
        GETADDR => {
            let only = get32(b, 4);
            for i in n.ifs.iter().filter(|i| only == 0 || i.index == only) { for (_, a) in addr_bodies(i, fam) { out.push((NEWADDR, a)); } }
        }
        GETROUTE if dump => {
            if fam != 10 { for r in &n.routes.v4 { out.push((NEWROUTE, route4(n, r))); } }
            if fam != 2 { for r in &n.routes.v6 { out.push((NEWROUTE, route6(r))); } }
        }
        GETROUTE => {
            // which way to an address (`ip route get`)
            let dst = find(b.get(12..).ok_or(EINVAL)?, 1).ok_or(EINVAL)?;
            let mut r = alloc::vec![fam, (dst.len() * 8) as u8, 0, 0, 254, 0, 0, 1, 0, 2, 0, 0];
            attr32(&mut r, 15, 254);
            attr(&mut r, 1, dst);
            if fam == 2 {
                let d: [u8; 4] = dst.try_into().map_err(|_| EINVAL)?;
                if n.is_local(&addr::IpAddr::V4(d)) { r[7] = 2; attr32(&mut r, 4, n.ifs.iter().find(|i| i.v4.iter().any(|a| a.addr == d)).map_or(1, |i| i.index)); attr(&mut r, 7, &d); }
                else {
                    let w = n.routes.lookup4(&d).ok_or(ENETUNREACH)?;
                    if let Some(g) = w.gateway { attr(&mut r, 5, &g); }
                    attr32(&mut r, 4, w.ifindex);
                    if let Some(a) = n.ifp(w.ifindex).and_then(|i| i.primary4()) { attr(&mut r, 7, &a); }
                }
            } else {
                let d: [u8; 16] = dst.try_into().map_err(|_| EINVAL)?;
                let w = n.routes.lookup6(&d).ok_or(ENETUNREACH)?;
                if let Some(g) = w.gateway { attr(&mut r, 5, &g); }
                attr32(&mut r, 4, w.ifindex);
                if let Some(a) = n.ifp(w.ifindex).and_then(|i| i.source6(&d)) { attr(&mut r, 7, &a); }
            }
            out.push((NEWROUTE, r));
        }
        GETNEIGH if fam == 7 => {
            for (idx, master, mac, ip, always) in n.fdb_all() {
                let mut x = alloc::vec![7u8, 0, 0, 0];
                x.extend_from_slice(&idx.to_le_bytes());
                x.extend_from_slice(&(if always { 0x80u16 } else { 2 }).to_le_bytes()); // permanent, reachable
                x.extend_from_slice(&[if ip.is_some() { 2 } else { 4 }, 0]); // self, master
                attr(&mut x, 2, &mac);
                match ip { Some(super::addr::IpAddr::V4(a)) => attr(&mut x, 1, &a), Some(super::addr::IpAddr::V6(a)) => attr(&mut x, 1, &a), None => {} }
                if master != 0 { attr32(&mut x, 9, master); }
                out.push((NEWNEIGH, x));
            }
        }
        GETNEIGH => { let only = get32(b, 4); for x in neighbours(n, fam) { if only == 0 || get32(&x, 4) == only { out.push((NEWNEIGH, x)); } } }
        GETRULE => {
            // the rules every system starts with: local, main, default
            for f in [2u8, 10] {
                if fam != 0 && fam != f { continue; }
                for (prio, table) in [(0u32, 255u8), (32766, 254), (32767, 253)] {
                    if f == 10 && table == 253 { continue; }
                    let mut r = alloc::vec![f, 0, 0, 0, table, 0, 0, 1, 0, 0, 0, 0];
                    attr32(&mut r, 15, table as u32); if prio > 0 { attr32(&mut r, 6, prio); }
                    out.push((NEWRULE, r));
                }
            }
        }
        _ => return Err(EOPNOTSUPP),
    }
    Ok(())
}

/// The networks a request names by a process or a descriptor: found before the
/// caller's own network is locked.
pub type Named = Vec<(u16, u32, Result<super::NetNsRef, i64>)>;

pub fn named(data: &[u8]) -> Named {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 32 <= data.len() {
        let len = get32(data, at) as usize;
        if len < 32 || at + len > data.len() { break; }
        let m = &data[at..at + len];
        at += (len + 3) & !3;
        if !matches!(u16::from_le_bytes([m[4], m[5]]), NEWLINK | SETLINK) { continue; }
        let a = &m[32..];
        let peer = find(a, 18).and_then(|i| find(i, 2)).and_then(|d| find(d, 1)).and_then(|p| p.get(16..));
        for a in [Some(a), peer].into_iter().flatten() {
            for k in [19u16, 28] { if let Some(v) = find32(a, k) { out.push((k, v, crate::proc::ns::net_named(k == 28, v))); } }
        }
    }
    out
}

fn good_name(n: &NetState, name: &[u8]) -> Result<String, i64> {
    let s = String::from(String::from_utf8_lossy(name).trim_end_matches('\0'));
    if s.is_empty() || s.len() > 15 || s.contains(|c: char| c == '/' || c.is_whitespace()) || s == "." || s == ".." { return Err(EINVAL); }
    if let Some(p) = s.strip_suffix("%d") { return Ok(n.unit_name(p)); }
    if n.ifs.iter().any(|i| i.name == s) { return Err(EEXIST); }
    Ok(s)
}

/// `ip link add`: virtual interfaces.
fn create(n: &mut NetState, b: &[u8], to: &Named) -> Result<(), i64> {
    use super::virt;
    let a = b.get(16..).unwrap_or(&[]);
    let info = find(a, 18).ok_or(ENODEV)?;
    let kind = find(info, 1).ok_or(EINVAL)?;
    let kind = String::from_utf8_lossy(kind);
    let kind = kind.trim_end_matches('\0');
    let name = |n: &NetState, a: &[u8]| match find(a, 3) { Some(x) => good_name(n, x), None => Ok(n.unit_name(kind)) };
    let first = name(n, a)?;
    let new = |name: &str, d| Ifnet::new(name, virt::random_mac(), 1500, 0, d);
    match kind {
        "dummy" => { let idx = n.attach(new(&first, alloc::boxed::Box::new(virt::Soft("dummy")))); made(n, idx, b, to) }
        "bridge" => {
            let mut i = new(&first, alloc::boxed::Box::new(virt::Soft("bridge")));
            i.bridge = Some(alloc::boxed::Box::default());
            let idx = n.attach(i);
            made(n, idx, b, to)
        }
        "veth" => {
            let none = [0u8; 16];
            let pb = find(info, 2).and_then(|d| find(d, 1)).filter(|p| p.len() >= 16).unwrap_or(&none);
            let (x, y) = virt::veth();
            let one = n.attach(new(&first, x));
            let second = match name(n, &pb[16..]) { Ok(s) => s, Err(e) => { n.remove(one); return Err(e); } };
            let two = n.attach(new(&second, y));
            made(n, two, pb, to).and_then(|_| made(n, one, b, to)).inspect_err(|_| { n.remove(one); n.remove(two); })
        }
        "vlan" | "macvlan" | "vxlan" => {
            use super::addr::IpAddr;
            let d = find(info, 2).unwrap_or(&[]);
            let be16 = |ty| find(d, ty).and_then(|v| v.get(..2)).map(|v| u16::from_be_bytes([v[0], v[1]]));
            let ip = |v4, v6| match (find(d, v4).map(<[u8; 4]>::try_from), find(d, v6).map(<[u8; 16]>::try_from)) { (Some(Ok(a)), _) => Some(IpAddr::V4(a)), (_, Some(Ok(a))) => Some(IpAddr::V6(a)), _ => None };
            let byte = |ty, or| find(d, ty).and_then(|v| v.first().copied()).unwrap_or(or);
            let (link, kind, on) = match kind {
                "vlan" => {
                    let id = find(d, 1).and_then(|v| v.get(..2)).map(|v| u16::from_le_bytes([v[0], v[1]])).filter(|i| (1..4095).contains(i)).ok_or(EINVAL)?;
                    let tag = be16(5).unwrap_or(0x8100);
                    if !matches!(tag, 0x8100 | 0x88a8) { return Err(EINVAL); }
                    (find32(a, 5).filter(|l| *l != 0).ok_or(EINVAL)?, "vlan", virt::On::Vlan(id, tag.to_be_bytes()))
                }
                "macvlan" => { let mode = find32(d, 1).unwrap_or(2); (find32(a, 5).filter(|l| *l != 0).ok_or(EINVAL)?, "macvlan", virt::On::Macvlan(mode == 4, mode)) }
                _ => {
                    let vni = find32(d, 1).filter(|v| *v < 1 << 24).ok_or(EINVAL)?;
                    let far = virt::Far { vni, port: be16(15).filter(|p| *p != 0).unwrap_or(8472), local: ip(4, 17).unwrap_or(IpAddr::V4([0; 4])), ttl: byte(5, 0), learn: byte(7, 1) != 0,
                        all: ip(2, 16).filter(|a| !a.is_unspecified()).into_iter().collect(), at: Default::default() };
                    (find32(d, 3).unwrap_or(0), "vxlan", virt::On::Vxlan(spin::Mutex::new(far)))
                }
            };
            let i = n.stack(&first, link, kind, on)?;
            let idx = n.attach(i);
            made(n, idx, b, to)
        }
        _ => Err(EOPNOTSUPP),
    }
}

/// The rest of the request for a new interface; if it fails there is none.
fn made(n: &mut NetState, idx: u32, b: &[u8], to: &Named) -> Result<(), i64> {
    change_link(n, idx, b, to).inspect_err(|_| { n.remove(idx); })
}

fn change_link(n: &mut NetState, idx: u32, b: &[u8], to: &Named) -> Result<(), i64> {
    let (fl, change) = (get32(b, 8), get32(b, 12));
    let a = b.get(16..).unwrap_or(&[]);
    let soft = n.ifp(idx).ok_or(ENODEV)?.driver.virt().is_some();
    let away = match to.iter().find(|t| find32(a, t.0) == Some(t.1)) {
        Some(t) => { if !soft { return Err(EINVAL); } Some(t.2.clone()?) }
        None => None,
    };
    if let Some(m) = find32(a, 4) {
        let i = n.ifp_mut(idx).ok_or(ENODEV)?;
        if !(576..=if soft { 65535 } else { 9000 }).contains(&m) || !i.driver.set_mtu(m as usize) { return Err(EINVAL); }
        i.mtu = m as usize;
    }
    if let Some(x) = find(a, 3) {
        let was = n.ifp(idx).ok_or(ENODEV)?.name.clone();
        if String::from_utf8_lossy(x).trim_end_matches('\0') != was {
            let s = good_name(n, x)?;
            if let Some(i) = n.ifp_mut(idx) { i.name = s; }
        }
    }
    if let Some(m) = find(a, 1).filter(|m| m.len() == 6) {
        let m: [u8; 6] = m.try_into().map_err(|_| EINVAL)?;
        if n.ifp(idx).is_some_and(|i| i.mac != m) {
            if m[0] & 1 != 0 || m == [0; 6] { return Err(EADDRNOTAVAIL); }
            if !soft && !n.ifp_mut(idx).is_some_and(|i| i.driver.set_address(m)) { return Err(EOPNOTSUPP); }
            n.set_mac(idx, m);
        }
    }
    if let Some(m) = find32(a, 10) {
        if m != 0 && (m == idx || n.ifp(m).is_none_or(|i| i.bridge.is_none())) { return Err(EINVAL); }
        let i = n.ifp_mut(idx).ok_or(ENODEV)?;
        if m != 0 && (i.kind != IfKind::Ether || i.bridge.is_some()) { return Err(EINVAL); }
        i.master = m;
        i.driver.set_promisc(m != 0 || i.flags & 0x100 != 0);
    }
    if let Some(ns) = away {
        let mut i = n.remove(idx).ok_or(ENODEV)?;
        i.master = 0; i.v4.clear(); i.v6.clear();
        n.leaving.push((ns, i, change & fl & IFF_UP != 0));
        return Ok(());
    }
    if change & IFF_UP != 0 { n.set_up(idx, fl & IFF_UP != 0); }
    if change & 0x100 != 0 { if let Some(i) = n.ifp_mut(idx) { i.driver.set_promisc(fl & 0x100 != 0 || i.master != 0); i.flags = i.flags & !0x100 | fl & 0x100; } }
    Ok(())
}

fn set(n: &mut NetState, ty: u16, flags: u16, b: &[u8], to: &Named) -> Result<(), i64> {
    let v4 = |d: &[u8]| <[u8; 4]>::try_from(d).map_err(|_| EINVAL);
    let v6 = |d: &[u8]| <[u8; 16]>::try_from(d).map_err(|_| EINVAL);
    if b.len() < 8 { return Err(EINVAL); }
    match ty {
        NEWLINK | SETLINK => {
            let a = b.get(16..).unwrap_or(&[]);
            if b[0] == 7 { return Ok(()); } // how a port of a bridge behaves
            let idx = match link_of(n, b) {
                Ok(_) if ty == NEWLINK && flags & F_EXCL != 0 => return Err(EEXIST),
                Ok(i) => i,
                Err(_) if ty == NEWLINK && flags & F_CREATE != 0 => return create(n, b, to),
                Err(e) => return Err(e),
            };
            change_link(n, idx, b, to)
        }
        DELLINK => {
            let idx = link_of(n, b)?;
            if n.ifp(idx).is_none_or(|i| i.driver.virt().is_none()) { return Err(EOPNOTSUPP); }
            n.remove(idx);
            // (its other end, if that is here)
            while let Some(i) = n.ifs.iter().find(|i| i.driver.gone()).map(|i| i.index) { n.remove(i); }
            Ok(())
        }
        NEWADDR | DELADDR => {
            let (fam, prefix, idx) = (b[0], b[1], get32(b, 4));
            let i = n.ifp(idx).ok_or(ENODEV)?;
            let a = find(&b[8..], 2).or_else(|| find(&b[8..], 1)).ok_or(EINVAL)?;
            if prefix as usize > a.len() * 8 { return Err(EINVAL); }
            if fam == 2 {
                let a = v4(a)?;
                let have = i.v4.iter().any(|x| x.addr == a);
                if ty == DELADDR { if !have { return Err(EADDRNOTAVAIL); } n.del_addr4(idx, a); return Ok(()); }
                if have && flags & F_REPLACE == 0 { return Err(EEXIST); }
                let ether = i.flags & IFF_LOOPBACK == 0;
                n.add_addr4(idx, a, prefix);
                if ether { super::ether::announce(n, idx, a); }
            } else {
                let a = v6(a)?;
                let have = i.v6.iter().any(|x| x.addr == a);
                if ty == DELADDR { if !have { return Err(EADDRNOTAVAIL); } n.del_addr6(idx, a); return Ok(()); }
                if have && flags & F_REPLACE == 0 { return Err(EEXIST); }
                n.del_addr6(idx, a); n.add_addr6(idx, a, prefix, 0);
            }
            Ok(())
        }
        NEWROUTE | DELROUTE => {
            let a = b.get(12..).ok_or(EINVAL)?;
            let (fam, prefix) = (b[0], b[1]);
            if b[7] > 1 && ty == NEWROUTE { return Err(EOPNOTSUPP); } // blackhole, unreachable...
            if find32(a, 15).unwrap_or(b[4] as u32) & !254 != 0 && b[4] != 0 && b[4] != 254 { return Err(EOPNOTSUPP); }
            let metric = find32(a, 6);
            let oif = find32(a, 4).unwrap_or(0);
            if oif != 0 && n.ifp(oif).is_none() { return Err(ENODEV); }
            if fam == 2 {
                if prefix > 32 { return Err(EINVAL); }
                let dst = match find(a, 1) { Some(d) => v4(d)?, None => [0; 4] };
                let gw = match find(a, 5) { Some(d) => Some(v4(d)?), None => None };
                if ty == DELROUTE {
                    let before = n.routes.v4.len();
                    n.routes.v4.retain(|r| !(r.dst == dst && r.prefix == prefix && (oif == 0 || r.ifindex == oif) && (gw.is_none() || r.gateway == gw) && metric.map_or(true, |m| r.metric == m)));
                    return if n.routes.v4.len() == before { Err(ESRCH) } else { Ok(()) };
                }
                let oif = if oif != 0 { oif } else { gw.and_then(|g| n.routes.lookup4(&g)).filter(|r| r.gateway.is_none()).ok_or(ENETUNREACH)?.ifindex };
                let metric = metric.unwrap_or(0);
                let same = |r: &super::route::Route4| r.dst == dst && r.prefix == prefix && r.metric == metric;
                if flags & F_REPLACE != 0 { n.routes.v4.retain(|r| !same(r)); } else if flags & F_EXCL != 0 && n.routes.v4.iter().any(same) { return Err(EEXIST); }
                n.routes.add4(dst, prefix, gw, oif, metric);
            } else if fam == 10 {
                if prefix > 128 { return Err(EINVAL); }
                let dst = match find(a, 1) { Some(d) => v6(d)?, None => [0; 16] };
                let gw = match find(a, 5) { Some(d) => Some(v6(d)?), None => None };
                if ty == DELROUTE {
                    let before = n.routes.v6.len();
                    n.routes.v6.retain(|r| !(r.dst == dst && r.prefix == prefix && (oif == 0 || r.ifindex == oif) && (gw.is_none() || r.gateway == gw) && metric.map_or(true, |m| r.metric == m)));
                    return if n.routes.v6.len() == before { Err(ESRCH) } else { Ok(()) };
                }
                let oif = if oif != 0 { oif } else { gw.and_then(|g| n.routes.lookup6(&g)).ok_or(ENETUNREACH)?.ifindex };
                let metric = metric.filter(|m| *m != 0).unwrap_or(1024);
                let same = |r: &super::route::Route6| r.dst == dst && r.prefix == prefix && r.metric == metric;
                if flags & F_REPLACE != 0 { n.routes.v6.retain(|r| !same(r)); } else if flags & F_EXCL != 0 && n.routes.v6.iter().any(same) { return Err(EEXIST); }
                n.routes.add6(dst, prefix, gw, oif, metric);
            } else { return Err(EOPNOTSUPP); }
            Ok(())
        }
        NEWNEIGH | DELNEIGH => {
            let (fam, idx) = (b[0], get32(b, 4));
            n.ifp(idx).ok_or(ENODEV)?;
            let a = b.get(12..).ok_or(EINVAL)?;
            if fam == 7 {
                let mac: [u8; 6] = find(a, 2).ok_or(EINVAL)?.try_into().map_err(|_| EINVAL)?;
                let ip = match find(a, 1) { Some(x) if x.len() == 4 => Some(super::addr::IpAddr::V4(v4(x)?)), Some(x) => Some(super::addr::IpAddr::V6(v6(x)?)), None => None };
                return n.fdb(idx, mac, ip, ty == NEWNEIGH, flags & 0x800 != 0);
            }
            if fam != 2 { return Err(EOPNOTSUPP); }
            let ip = v4(find(a, 1).ok_or(EINVAL)?)?;
            let had = n.arp.entries.iter().any(|e| e.ifindex == idx && e.ip == ip);
            if ty == DELNEIGH && !had { return Err(-2); }
            if ty == NEWNEIGH && had && flags & F_REPLACE == 0 { return Err(EEXIST); }
            n.arp.entries.retain(|e| !(e.ifindex == idx && e.ip == ip));
            if ty == NEWNEIGH {
                let mac: [u8; 6] = find(a, 2).ok_or(EINVAL)?.try_into().map_err(|_| EINVAL)?;
                n.arp.entries.push(super::ether::ArpEntry { ip, ifindex: idx, mac: Some(mac), expires: u64::MAX, asked: 0, last_ask: 0, hold: Vec::new(), permanent: true });
            }
            Ok(())
        }
        _ => Err(EOPNOTSUPP),
    }
}
