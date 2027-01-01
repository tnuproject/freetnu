//! FreeTNU network stack.
//!
//! The architecture follows the 4.4BSD / FreeBSD design: network interfaces
//! (`ifnet`) with a link layer (`ether`, ARP `llinfo` and IPv6 neighbor
//! discovery), `ip_input`/`ip_output` and `ip6_input`/`ip6_output`, protocol
//! control blocks for UDP and TCP (`inpcb`, `tcpcb` with the BSD/RFC 793
//! state machine, Jacobson/Karels RTT estimation and NewReno congestion
//! control), a routing table with longest prefix match, and a socket layer
//! (`uipc_socket`) on top that also implements AF_UNIX and AF_PACKET.
//!
//! The whole stack is protected by one lock (`NET`), like the "Giant" lock
//! of early SMP FreeBSD: on this kernel interrupts are disabled while in
//! kernel mode, so the lock is never contended by interrupt handlers.
//! Received frames are pulled from the NIC rings by `poll()` on every timer
//! tick (1 kHz), which is also where protocol timers run.
pub mod addr;
pub mod ether;
pub mod filter;
pub mod frag;
pub mod fwrule;
pub mod iface;
pub mod ioctl;
pub mod ip;
pub mod ip6;
pub mod nat;
pub mod conf;
pub mod errq;
pub mod ct;
pub mod mcast;
pub mod netlink;
pub mod packet;
pub mod nl80211;
pub mod nft;
pub mod route;
pub mod socket;
pub mod sysfs;
pub mod tcp;
pub mod tcptab;
pub mod udp;
pub mod unix;
pub mod virt;
pub mod wlan;

use alloc::collections::{BTreeMap, BTreeSet, VecDeque};
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

pub use addr::{IpAddr, SockAddr};
/// A new card is turned on by the kernel, and finds its IPv6 address itself.
/// With `net=down` it waits for a program to do so, as in Linux:
/// NetworkManager takes one that is on already for somebody else's.
pub fn up_at_once() -> bool { crate::cmdline_arg("net") != Some("down") }

pub use netlink::{asked as uevent_asked, request as netlink_request, uevent};

pub struct NetState {
    pub ifs: Vec<iface::Ifnet>,
    pub arp: ether::ArpTable,
    pub nd: ip6::NeighborTable,
    pub routes: route::Table,
    pub sockets: BTreeMap<usize, socket::Socket>,
    /// ids of the UDP and ping sockets, and of the raw and packet sockets:
    /// what an incoming datagram (any packet) is matched against, without
    /// walking every connection
    pub dgrams: BTreeSet<usize>,
    pub raws: BTreeSet<usize>,
    pub next_sock: usize,
    pub tcp: tcptab::TcpTable, // keyed by socket id
    pub ip_id: u16,
    pub loopq: VecDeque<(u32, Vec<u8>, Option<ct::Seen>)>,
    pub frags: frag::Reassembly,
    pub filter: filter::Filter,
    /// ICMP errors that may still be sent in this second
    pub icmp_tokens: u32,
    pub stats: Stats,
    pub dns6: Vec<[u8; 16]>,
    pub hostname_hint: String,
    told: netlink::Told,
    last_index: u32,
    pub nat: nat::Nat,
    pub nft: nft::Nft,
    pub ct: ct::Table,
    pub conf_all: conf::Conf,
    /// groups that may open sockets for ping (net.ipv4.ping_group_range)
    pub ping_groups: (u32, u32),
    pub conf_default: conf::Conf,
    /// Interfaces that go to another network when this one is unlocked, and
    /// whether they are to be up there.
    leaving: Vec<(NetNsRef, iface::Ifnet, bool)>,
    /// Interfaces (of this or of other networks) on top of one of ours.
    uppers: Vec<alloc::sync::Arc<virt::Upper>>,
}

#[derive(Default, Clone, Copy)]
pub struct Stats {
    pub ip_in: u64, pub ip_out: u64, pub ip_bad: u64, pub icmp_in: u64, pub icmp_out: u64,
    pub tcp_in: u64, pub tcp_out: u64, pub tcp_rexmt: u64, pub tcp_conn: u64, pub tcp_accepts: u64,
    pub udp_in: u64, pub udp_out: u64, pub udp_noport: u64,
}

pub static NET: Mutex<Option<NetState>> = Mutex::new(None);

pub fn with<R>(f: impl FnOnce(&mut NetState) -> R) -> R {
    let mut g = NET.lock();
    let n = g.as_mut().expect("net: not initialized");
    let r = f(n);
    n.drain_loopback();
    r
}

pub fn now_ms() -> u64 { crate::arch::pit::uptime_ms() }

/// A network of its own (a network namespace): a stack with a loopback
/// interface and nothing else. Local sockets are not in it: those bound to a
/// file work across networks, and abstract names carry its number.
pub struct NetNs { pub id: u64, pub owner: crate::proc::cred::UserNsRef, state: Mutex<NetState> }
pub type NetNsRef = Option<alloc::sync::Arc<NetNs>>;
static SPACES: Mutex<Vec<alloc::sync::Weak<NetNs>>> = Mutex::new(Vec::new());

impl NetNs {
    pub fn state(&self) -> &Mutex<NetState> { &self.state }
    pub fn new(id: u64, owner: crate::proc::cred::UserNsRef) -> alloc::sync::Arc<NetNs> {
        let mut n = NetState::empty();
        // (down, and without its address, until somebody asks)
        n.attach(iface::Ifnet::new("lo", [0; 6], 65536, iface::IFF_LOOPBACK, alloc::boxed::Box::new(iface::Loopback)));
        let s = alloc::sync::Arc::new(NetNs { id, owner, state: Mutex::new(n) });
        let mut all = SPACES.lock();
        all.retain(|w| w.strong_count() != 0);
        all.push(alloc::sync::Arc::downgrade(&s));
        s
    }
}

/// The network the current task is in.
pub fn mine() -> NetNsRef { crate::proc::with_current(|p| p.ns.net.clone()) }

pub fn with_in<R>(ns: &NetNsRef, f: impl FnOnce(&mut NetState) -> R) -> R {
    let Some(s) = ns else { return with(f) };
    let mut n = s.state.lock();
    let r = f(&mut n);
    n.drain_loopback();
    r
}
/// ... of the current task.
pub fn with_mine<R>(f: impl FnOnce(&mut NetState) -> R) -> R { with_in(&mine(), f) }

/// Is the network of the current task in use further up this very stack? (A
/// name for a socket is looked up with it.) The kernel lock is held, so
/// nobody else can have it.
pub fn busy() -> bool { match &mine() { None => NET.try_lock().is_none(), Some(s) => s.state.try_lock().is_none() } }

/// All networks but the first.
fn spaces() -> Vec<alloc::sync::Arc<NetNs>> { SPACES.lock().iter().filter_map(|w| w.upgrade()).collect() }

/// Protocol timers of the other networks.
fn poll_spaces(t: u64) {
    if t % 10 != 0 { return; }
    let Some(all) = SPACES.try_lock() else { return };
    let live: Vec<_> = all.iter().filter_map(|w| w.upgrade()).collect();
    drop(all);
    for s in &live {
        let Some(mut n) = s.state.try_lock() else { continue };
        tcp::timers(&mut n);
        if !n.raws.is_empty() { packet::tick(&mut n); }
        if t % 1000 == 0 { n.frags.expire(now_ms()); n.icmp_tokens = ICMP_PER_SEC; n.arp.expire(); n.nd.expire(); n.ct.expire(); }
        if t % 50 == 0 && netlink::notify(&mut n) { virt::WORK.store(true, core::sync::atomic::Ordering::Relaxed); }
        n.drain_loopback();
    }
}

/// At a tick nobody can be waited for: what is locked comes later.
fn pump_spaces() -> bool {
    let Some(all) = SPACES.try_lock() else { return false };
    let live: Vec<_> = all.iter().filter_map(|w| w.upgrade()).collect();
    drop(all);
    virt::WORK.store(false, core::sync::atomic::Ordering::Relaxed);
    let mut left = false;
    for s in &live { match s.state.try_lock() { Some(mut n) => n.pump(), None => left = true } }
    match NET.try_lock() { Some(mut g) => { if let Some(n) = g.as_mut() { n.pump(); } } None => left = true }
    if left { virt::WORK.store(true, core::sync::atomic::Ordering::Relaxed); }
    true
}

/// Bring up the stack: loopback, then probe NIC drivers.
pub fn init() {
    *NET.lock() = Some(NetState::empty());
    with(|n| {
        let lo = n.attach(iface::Ifnet::new("lo", [0; 6], 65536, iface::IFF_LOOPBACK, alloc::boxed::Box::new(iface::Loopback)));
        n.add_addr4(lo, [127, 0, 0, 1], 8);
        n.add_addr6(lo, addr::LOOPBACK6, 128, 0);
        n.set_up(lo, true);
    });
    sysfs::sync();
    if !crate::rng::selftest() { crate::klog!("random: WARNING: ChaCha20 self-test FAILED"); }
    if !wlan::crypto::selftest() { crate::klog!("net: WARNING: 802.11 crypto self-test FAILED"); }
    crate::klog!("net: BSD-style TCP/IP stack: IPv4, IPv6 (SLAAC), ICMP, UDP, TCP (NewReno), AF_UNIX, AF_PACKET");
    crate::guard::run("network cards", crate::drivers::net::probe);
}

/// What a failure of `poll` had locked (guard.rs).
pub fn free() { unsafe { NET.force_unlock(); } }

/// Timer tick: receive frames, run protocol timers.
pub fn poll() {
    poll_spaces(crate::arch::pit::ticks());
    if virt::WORK.load(core::sync::atomic::Ordering::Relaxed) && pump_spaces() { crate::proc::event(); }
    let Some(mut g) = NET.try_lock() else { return };
    let Some(n) = g.as_mut() else { return };
    let mut budget = 256;
    let t = crate::arch::pit::ticks();
    for i in 0..n.ifs.len() {
        if n.ifs[i].driver.virt().is_some() { continue; }
        while budget > 0 {
            let Some(frame) = n.ifs[i].driver.receive() else { break };
            budget -= 1;
            let idx = n.ifs[i].index;
            n.ifs[i].stats.ipackets += 1;
            n.ifs[i].stats.ibytes += frame.len() as u64;
            if n.ifs[i].flags & iface::IFF_UP == 0 { continue; }
            n.input(idx, &frame);
        }
        n.ifs[i].driver.poll_link();
        if t % 100 == 0 { n.watch_link(i); }
    }
    if t % 10 == 0 { tcp::timers(n); if !n.raws.is_empty() { packet::tick(n); } }
    let air = t % 100 == 0 && { wlan::periodic(n); nl80211::notify(n) };
    if t % 1000 == 0 { n.arp.expire(); n.nd.expire(); n.ct.expire(); n.frags.expire(now_ms()); n.icmp_tokens = ICMP_PER_SEC; ip6::periodic(n); }
    if t % 10_000 == 0 { n.filter.expire(); }
    n.drain_loopback();
    let told = netlink::uevents_waiting() && netlink::send_uevents(n);
    // links, addresses and routes that changed by themselves or by an ioctl
    if t % 50 == 0 && netlink::notify(n) || told || air { drop(g); crate::proc::event(); }
}

impl NetState {
    fn empty() -> NetState { NetState {
        ifs: Vec::new(), arp: ether::ArpTable::new(), nd: ip6::NeighborTable::new(), routes: route::Table::new(),
        sockets: BTreeMap::new(), dgrams: BTreeSet::new(), raws: BTreeSet::new(), next_sock: 1, tcp: tcptab::TcpTable::new(),
        ip_id: crate::arch::cpu::rdtsc() as u16, loopq: VecDeque::new(), frags: frag::Reassembly::new(), filter: filter::Filter::new(), icmp_tokens: ICMP_PER_SEC, stats: Stats::default(),
        dns6: Vec::new(), hostname_hint: String::new(), told: (0, Vec::new()), uppers: Vec::new(), last_index: 0, nat: nat::Nat::default(), nft: nft::Nft::new(), ct: Default::default(), conf_all: Default::default(), ping_groups: (0, i32::MAX as u32), conf_default: Default::default(), leaving: Vec::new(),
    } }

    pub fn drain_loopback(&mut self) {
        let mut guard = 0;
        while let Some((idx, pkt, seen)) = self.loopq.pop_front() {
            guard += 1;
            if guard > 10000 { break; }
            crate::proc::tell(crate::proc::thing::NET);
            socket::packet_input_ip(self, idx, &pkt, true);
            if pkt.first().map(|b| b >> 4) == Some(6) { ip6::input(self, idx, &pkt, seen); } else { ip::input(self, idx, &pkt, seen); }
        }
    }

    /// Frame received on interface `idx`.
    pub fn input(&mut self, idx: u32, frame: &[u8]) {
        crate::proc::tell(crate::proc::thing::NET);
        let (kind, master) = match self.ifp(idx) { Some(i) => (Some(i.kind), i.master), None => return };
        if !self.uppers.is_empty() && kind == Some(iface::IfKind::Ether) && self.for_upper(idx, frame) { return; }
        if master != 0 {
            if frame.len() >= 14 { socket::packet_input(self, idx, frame, u16::from_be_bytes([frame[12], frame[13]])); }
            return self.bridge_input(master, idx, frame);
        }
        match kind {
            Some(iface::IfKind::Loopback | iface::IfKind::Tun) => {
                socket::packet_input_ip(self, idx, frame, false);
                if frame.first().map(|b| b >> 4) == Some(6) { ip6::input(self, idx, frame, None); } else { ip::input(self, idx, frame, None); }
            }
            Some(iface::IfKind::Wlan) => {
                for eth in wlan::to_ether(self, idx, frame) { if self.uppers.is_empty() || !self.for_upper(idx, &eth) { ether::input(self, idx, &eth); } }
            }
            Some(_) => ether::input(self, idx, frame),
            None => {}
        }
    }

    pub fn ifp(&self, idx: u32) -> Option<&iface::Ifnet> { self.ifs.iter().find(|i| i.index == idx) }
    pub fn ifp_mut(&mut self, idx: u32) -> Option<&mut iface::Ifnet> { self.ifs.iter_mut().find(|i| i.index == idx) }
    /// (`lo` is what Linux programs call the loopback)
    pub fn ifindex(&self, name: &str) -> Option<u32> { self.ifs.iter().find(|i| i.name == name || name == "lo0" && i.kind == iface::IfKind::Loopback).map(|i| i.index) }

    /// An ephemeral port (net.ipv4.ip_local_port_range), starting at a random
    /// one: predictable ports help to forge DNS answers. For a TCP connection
    /// to `peer` (local and remote address, remote port) ports of connections
    /// to other places may be shared, so the range limits the connections per
    /// server, not all of them. 0: none is free.
    pub fn alloc_port(&self, stype: u32, peer: Option<(IpAddr, IpAddr, u16)>) -> u16 {
        let (lo, hi) = crate::sysctl::port_range();
        let count = (hi - lo) as usize + 1;
        // one pass over the sockets, not one per candidate
        let mut used = alloc::vec![false; count];
        for s in self.sockets.values() {
            if s.stype != stype || !matches!(s.domain, socket::Domain::Inet | socket::Domain::Inet6) || peer.is_some() && s.connected { continue; }
            if (lo..=hi).contains(&s.local.port) { used[(s.local.port - lo) as usize] = true; }
        }
        let mut r = [0u8; 4];
        crate::fs::file::random_bytes(&mut r);
        let start = u32::from_le_bytes(r) as usize % count;
        for i in 0..count {
            let k = (start + i) % count;
            if used[k] { continue; }
            let p = lo + k as u16;
            if let Some((l, r, rport)) = peer { let t = (p, rport, l, r); if self.tcp.conn(&t).is_some() || self.tcp.tw_get(&t).is_some() { continue; } }
            return p;
        }
        0
    }

    /// May another ICMP error be sent? Floods to closed ports would
    /// otherwise be answered packet by packet.
    pub fn icmp_allowed(&mut self) -> bool { let ok = self.icmp_tokens > 0; self.icmp_tokens -= ok as u32; ok }
}

const ICMP_PER_SEC: u32 = 1000;

// ------------------------------------------------------------ checksums

pub fn csum_add(mut sum: u32, data: &[u8]) -> u32 {
    let mut i = 0;
    while i + 1 < data.len() { sum += u16::from_be_bytes([data[i], data[i + 1]]) as u32; i += 2; }
    if i < data.len() { sum += (data[i] as u32) << 8; }
    sum
}

pub fn csum_fold(mut sum: u32) -> u16 {
    while sum >> 16 != 0 { sum = (sum & 0xffff) + (sum >> 16); }
    !(sum as u16)
}

pub fn checksum(data: &[u8]) -> u16 { csum_fold(csum_add(0, data)) }

/// Transport checksum with the IPv4/IPv6 pseudo header.
pub fn pseudo_checksum(src: &IpAddr, dst: &IpAddr, proto: u8, seg: &[u8]) -> u16 {
    let mut sum = 0u32;
    match (src, dst) {
        (IpAddr::V4(s), IpAddr::V4(d)) => {
            sum = csum_add(sum, s); sum = csum_add(sum, d);
            sum += proto as u32; sum += seg.len() as u32;
        }
        (IpAddr::V6(s), IpAddr::V6(d)) => {
            sum = csum_add(sum, s); sum = csum_add(sum, d);
            sum += (seg.len() as u32 >> 16) + (seg.len() as u32 & 0xffff); sum += proto as u32;
        }
        _ => {}
    }
    csum_fold(csum_add(sum, seg))
}

// ------------------------------------------------------------ /proc/net

pub fn procfs(p: crate::fs::vfs::ProcFile, s: &mut String) {
    use crate::fs::vfs::ProcFile as P;
    use core::fmt::Write;
    with_mine(|n| match p {
        P::NetDev => {
            let _ = writeln!(s, "Inter-|   Receive                                                |  Transmit");
            let _ = writeln!(s, " face |bytes    packets errs drop fifo frame compressed multicast|bytes    packets errs drop fifo colls carrier compressed");
            for i in &n.ifs {
                let st = &i.stats;
                let _ = writeln!(s, "{:>6}: {:>8} {:>7} {:>4} {:>4}    0     0          0         0 {:>8} {:>7} {:>4} {:>4}    0     0       0          0",
                    i.name, st.ibytes, st.ipackets, st.ierrors, st.idrops, st.obytes, st.opackets, st.oerrors, st.odrops);
            }
        }
        P::NetRoute => {
            let _ = writeln!(s, "Iface\tDestination\tGateway \tFlags\tRefCnt\tUse\tMetric\tMask\t\tMTU\tWindow\tIRTT");
            for r in n.routes.v4.iter() {
                let name = n.ifp(r.ifindex).map(|i| i.name.as_str()).unwrap_or("?");
                let mask = addr::mask4(r.prefix);
                let hx = |a: [u8; 4]| u32::from_le_bytes(a);
                let flags = 1 | if r.gateway.is_some() { 2 } else { 0 } | if r.prefix == 32 { 4 } else { 0 };
                let _ = writeln!(s, "{}\t{:08X}\t{:08X}\t{:04X}\t0\t0\t{}\t{:08X}\t0\t0\t0", name, hx(r.dst), hx(r.gateway.unwrap_or([0; 4])), flags, r.metric, hx(mask));
            }
        }
        P::NetIpv6Route => {
            for r in n.routes.v6.iter() {
                let name = n.ifp(r.ifindex).map(|i| i.name.as_str()).unwrap_or("?");
                let hx = |a: &[u8; 16]| { let mut t = String::new(); for b in a { let _ = write!(t, "{:02x}", b); } t };
                let flags = 1 | if r.gateway.is_some() { 2 } else { 0 };
                let _ = writeln!(s, "{} {:02x} 00000000000000000000000000000000 00 {} {:08x} 00000000 00000000 {:08x} {:>8}",
                    hx(&r.dst), r.prefix, hx(&r.gateway.unwrap_or([0; 16])), r.metric, flags, name);
            }
        }
        P::NetArp => {
            let _ = writeln!(s, "IP address       HW type     Flags       HW address            Mask     Device");
            for e in n.arp.entries.iter() {
                let name = n.ifp(e.ifindex).map(|i| i.name.as_str()).unwrap_or("?");
                let _ = writeln!(s, "{:<16} 0x1         {:<11} {}     *        {}", addr::fmt4(&e.ip), if e.mac.is_some() { "0x2" } else { "0x0" },
                    addr::fmt_mac(&e.mac.unwrap_or([0; 6])), name);
            }
        }
        P::NetIfInet6 => {
            for i in &n.ifs {
                for a in &i.v6 {
                    let mut hx = String::new();
                    for b in a.addr.iter() { let _ = write!(hx, "{:02x}", b); }
                    let scope = if a.addr[0] == 0xfe && a.addr[1] & 0xc0 == 0x80 { 0x20 } else if a.addr == addr::LOOPBACK6 { 0x10 } else { 0 };
                    let _ = writeln!(s, "{} {:02x} {:02x} {:02x} {:02x} {:>8}", hx, i.index, a.prefix, scope, 0x80, i.name);
                }
            }
        }
        P::NetTcp | P::NetTcp6 => {
            let v6 = matches!(p, P::NetTcp6);
            let _ = writeln!(s, "{}st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode", table_head(v6));
            for (k, (id, cb)) in n.tcp.iter().enumerate() {
                if cb.local.ip.is_v6() != v6 || cb.state == tcp::TcpState::Closed { continue; }
                let uid = n.sockets.get(id).map(|so| so.uid).unwrap_or(0);
                let _ = writeln!(s, "{:>4}: {}:{:04X} {}:{:04X} {:02X} {:08X}:{:08X} 00:00000000 00000000 {:>5}        0 {}",
                    k, addr::proc_hex(&cb.local.ip), cb.local.port, addr::proc_hex(&cb.remote.ip), cb.remote.port, cb.state.linux_code(),
                    // a listener shows its backlog and the connections waiting for accept()
                    if cb.state == tcp::TcpState::Listen { n.sockets.get(id).map_or(0, |so| so.backlog) } else { cb.sndbuf.len() },
                    if cb.state == tcp::TcpState::Listen { n.sockets.get(id).map_or(0, |so| so.accept_q.len()) } else { cb.rcvbuf.len() }, uid, id);
            }
            for (k, ((lp, rp, l, r), _)) in n.tcp.tw_iter().filter(|(t, _)| t.2.is_v6() == v6).enumerate() {
                let _ = writeln!(s, "{:>4}: {}:{:04X} {}:{:04X} 06 00000000:00000000 00:00000000 00000000     0        0 0", k, addr::proc_hex(l), lp, addr::proc_hex(r), rp);
            }
        }
        P::NetUdp | P::NetUdp6 => {
            let v6 = matches!(p, P::NetUdp6);
            let _ = writeln!(s, "{}st tx_queue rx_queue tr tm->when retrnsmt   uid  timeout inode ref pointer drops", table_head(v6));
            for (k, (id, so)) in n.sockets.iter().filter(|(_, so)| so.stype == socket::SOCK_DGRAM && matches!(so.domain, socket::Domain::Inet | socket::Domain::Inet6)).enumerate() {
                if so.local.ip.is_v6() != v6 { continue; }
                let _ = writeln!(s, "{:>4}: {}:{:04X} {}:{:04X} 07 00000000:{:08X} 00:00000000 00000000 {:>5}        0 {} 2 0000000000000000 0",
                    k, addr::proc_hex(&so.local.ip), so.local.port, addr::proc_hex(&so.remote.ip), so.remote.port, so.rq_bytes, so.uid, id);
            }
        }
        P::NetUnix => {
            let _ = writeln!(s, "Num       RefCount Protocol Flags    Type St Inode Path");
            for (id, so) in n.sockets.iter().filter(|(_, so)| matches!(so.domain, socket::Domain::Unix)) {
                let _ = writeln!(s, "{:016x}: 00000002 00000000 00010000 {:04X} 01 {} {}", id, so.stype, id, so.unix_path.as_deref().unwrap_or(""));
            }
        }
        P::NetWireless => {
            let _ = writeln!(s, "Inter-| sta-|   Quality        |   Discarded packets               | Missed | WE\n face | tus | link level noise |  nwid  crypt   frag  retry   misc | beacon | 22");
            for i in n.ifs.iter().filter(|i| i.kind == iface::IfKind::Wlan) {
                let (link, level) = wlan::quality(i);
                let _ = writeln!(s, "{:>6}: 0000   {:>3}.  {:>4}.  -256        0      0      0      0      0        0", i.name, link, level);
            }
        }
        P::NetWwan => for i in &n.ifs {
            if let Some(t) = i.driver.modem() { let _ = writeln!(s, "interface: {}\n{}", i.name, t); }
        },
        P::NetWlan => {
            // full wireless status per interface (the SIOCGWLAN ioctl only
            // carries 240 bytes, too few for a real scan list)
            let all: Vec<(u32, String)> = n.ifs.iter().filter(|i| i.kind == iface::IfKind::Wlan).map(|i| (i.index, i.name.clone())).collect();
            for (idx, name) in all {
                let _ = writeln!(s, "interface: {}", name);
                s.push_str(&wlan::status(n, idx));
                s.push('\n');
            }
        }
        _ => {}
    })
}

/// lsof (and Steam with it) knows the tables by the names of these columns,
/// which are not the same in both.
fn table_head(v6: bool) -> &'static str {
    if v6 { "  sl  local_address                         remote_address                        " } else { "  sl  local_address rem_address   " }
}
