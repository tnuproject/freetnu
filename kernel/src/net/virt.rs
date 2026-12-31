//! Interfaces without a device: pairs of virtual cables between two networks
//! (`veth`), switches (`bridge`), `dummy`, /dev/net/tun, whose other end
//! is a program, and interfaces on top of another one (`vlan`, `macvlan`,
//! `vxlan`). Containers and VPNs are made of these.
//!
//! What is sent waits in the queue of the other end and is taken from there
//! with no other network locked: at the next system call, or at the next tick
//! (`service`, `poll`).
use super::iface::{Ifnet, NetDriver, IFF_UP};
use super::{NetNsRef, NetState};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::Relaxed};
use spin::Mutex;

/// Frames that may wait for one end; the rest is lost, as on a real cable.
const QUEUE: usize = 1024;

/// Something was put in a queue, or an interface went away.
pub static WORK: AtomicBool = AtomicBool::new(false);

pub struct End { q: Mutex<VecDeque<Vec<u8>>>, up: AtomicBool, gone: AtomicBool, index: AtomicU32 }

impl End {
    fn new() -> Arc<End> { Arc::new(End { q: Mutex::new(VecDeque::new()), up: AtomicBool::new(false), gone: AtomicBool::new(false), index: AtomicU32::new(0) }) }
    fn push(&self, f: &[u8]) -> bool {
        if !self.up.load(Relaxed) || self.gone.load(Relaxed) { return false; }
        let mut q = self.q.lock();
        if q.len() >= QUEUE { return false; }
        q.push_back(f.to_vec());
        WORK.store(true, Relaxed);
        true
    }
    fn close(&self) { self.gone.store(true, Relaxed); self.q.lock().clear(); WORK.store(true, Relaxed); }
}

/// One end of a cable; `kind` is what netlink calls it.
pub struct Cable { me: Arc<End>, other: Arc<End>, kind: &'static str }

pub fn veth() -> (Box<dyn NetDriver>, Box<dyn NetDriver>) {
    let (a, b) = (End::new(), End::new());
    (Box::new(Cable { me: a.clone(), other: b.clone(), kind: "veth" }), Box::new(Cable { me: b, other: a, kind: "veth" }))
}

impl NetDriver for Cable {
    fn transmit(&mut self, f: &[u8]) -> bool { self.other.push(f) }
    fn receive(&mut self) -> Option<Vec<u8>> { self.me.q.lock().pop_front() }
    fn link_up(&self) -> bool { self.other.up.load(Relaxed) && !self.other.gone.load(Relaxed) }
    fn describe(&self) -> String { String::from("virtual cable") }
    fn speed_mbps(&self) -> u32 { 10000 }
    fn set_up(&mut self, up: bool) { self.me.up.store(up, Relaxed); if !up { self.me.q.lock().clear(); } }
    fn virt(&self) -> Option<&'static str> { Some(self.kind) }
    fn gone(&self) -> bool { self.other.gone.load(Relaxed) }
    fn peer(&self) -> u32 { if self.kind == "veth" { self.other.index.load(Relaxed) } else { 0 } }
    fn set_index(&mut self, i: u32) { self.me.index.store(i, Relaxed); }
}
impl Drop for Cable { fn drop(&mut self) { self.me.close(); } }

/// `dummy` takes everything; a bridge's own work is in `NetState::bridged`.
pub struct Soft(pub &'static str);
impl NetDriver for Soft {
    fn transmit(&mut self, _: &[u8]) -> bool { true }
    fn receive(&mut self) -> Option<Vec<u8>> { None }
    fn virt(&self) -> Option<&'static str> { Some(self.0) }
}

/// A local address of its own.
pub fn random_mac() -> [u8; 6] {
    let mut m = [0u8; 6];
    crate::fs::file::random_bytes(&mut m);
    m[0] = m[0] & 0xfc | 2;
    m
}

// ------------------------------------------------------------- bridges

/// Which port an address was last seen at, and until when that is believed.
#[derive(Default)]
pub struct Bridge { seen: BTreeMap<[u8; 6], (u32, u64)> }
const AGE_MS: u64 = 300_000;
const SEEN_MAX: usize = 4096;

impl NetState {
    fn ports(&self, bridge: u32, but: u32) -> Vec<u32> {
        self.ifs.iter().filter(|i| i.master == bridge && i.index != but && i.flags & IFF_UP != 0).map(|i| i.index).collect()
    }

    /// A frame leaves through a bridge: `from` is the port it came in by (0:
    /// this host sent it).
    pub fn bridged(&mut self, bridge: u32, from: u32, f: &[u8]) -> bool {
        if f.len() < 14 { return false; }
        let dst: [u8; 6] = f[..6].try_into().unwrap();
        let now = super::now_ms();
        let at = if dst[0] & 1 != 0 { None } else { self.ifp(bridge).and_then(|i| i.bridge.as_ref()).and_then(|b| b.seen.get(&dst)).filter(|s| s.1 > now).map(|s| s.0) };
        match at {
            Some(p) if self.ifp(p).is_some_and(|i| i.master == bridge) => p != from && self.if_output(p, f),
            _ => { for p in self.ports(bridge, from) { self.if_output(p, f); } true }
        }
    }

    /// A frame came in by a port of a bridge.
    pub fn bridge_input(&mut self, bridge: u32, port: u32, f: &[u8]) {
        if f.len() < 14 { return; }
        let (dst, src): ([u8; 6], [u8; 6]) = (f[..6].try_into().unwrap(), f[6..12].try_into().unwrap());
        let until = super::now_ms() + AGE_MS;
        let Some(i) = self.ifp_mut(bridge) else { return };
        if i.flags & IFF_UP == 0 { return; }
        let own = i.mac;
        if let Some(b) = i.bridge.as_mut() {
            if src[0] & 1 == 0 && src != own {
                if b.seen.len() >= SEEN_MAX && !b.seen.contains_key(&src) { b.seen.clear(); }
                b.seen.insert(src, (port, until));
            }
        }
        let group = dst[0] & 1 != 0;
        if group || dst != own { self.bridged(bridge, port, f); }
        if group || dst == own {
            if let Some(i) = self.ifp_mut(bridge) { i.stats.ipackets += 1; i.stats.ibytes += f.len() as u64; }
            super::ether::input(self, bridge, f);
            crate::proc::tell(crate::proc::thing::NET);
        }
    }

    /// Take what waits at the virtual interfaces; those whose other end is
    /// gone go too.
    pub fn pump(&mut self) {
        let list: Vec<u32> = self.ifs.iter().filter(|i| i.driver.virt().is_some()).map(|i| i.index).collect();
        self.carry_uppers();
        for idx in list {
            for _ in 0..QUEUE {
                let Some(i) = self.ifp_mut(idx) else { break };
                let Some(f) = i.driver.receive() else { break };
                i.stats.ipackets += 1; i.stats.ibytes += f.len() as u64;
                if i.flags & IFF_UP != 0 { self.input(idx, &f); }
            }
        }
        while let Some(i) = self.ifs.iter().find(|i| i.driver.gone()).map(|i| i.index) { self.remove(i); }
        self.drain_loopback();
    }

    pub fn remove(&mut self, idx: u32) -> Option<Ifnet> {
        self.set_up(idx, false);
        for i in self.ifs.iter_mut() { if i.master == idx { i.master = 0; } }
        self.uppers.retain(|u| u.link != idx);
        let at = self.ifs.iter().position(|i| i.index == idx)?;
        WORK.store(true, Relaxed);
        Some(self.ifs.remove(at))
    }

    /// Make a virtual interface of its own network, or bring in one from another.
    pub fn plug(&mut self, mut i: Ifnet) -> u32 {
        if self.ifs.iter().any(|x| x.name == i.name) { i.name = self.unit_name("dev"); }
        self.attach(i)
    }
}

/// Interfaces on their way to another network, once this one is unlocked.
pub fn deliver(list: Vec<(NetNsRef, Ifnet, bool)>) {
    for (ns, i, up) in list { super::with_in(&ns, |n| { let idx = n.plug(i); if up { n.set_up(idx, true); } }); }
}

/// With no lock held: carry what was sent, from network to network, until
/// nothing is left (or it is time for something else).
pub fn service() {
    if !WORK.load(Relaxed) { return; }
    for _ in 0..16 {
        if !WORK.swap(false, Relaxed) { break; }
        super::with(|n| n.pump());
        for s in super::spaces() { super::with_in(&Some(s), |n| n.pump()); }
    }
    super::sysfs::sync_if_changed();
    crate::proc::event();
}

// ------------------------------------------------------------ on top of another

/// An interface on top of another one (`link`, 0: whichever leads there), as
/// the network of the lower one sees it. The upper one is one end of a cable
/// and may be in another network; the other end is here.
pub struct Upper { pub link: u32, on: On, near: Arc<End>, far: Arc<End>, mac: Mutex<[u8; 6]> }
pub enum On {
    /// 802.1Q: a number of 12 bits, and which kind of tag
    Vlan(u16, [u8; 2]),
    /// addresses of their own on the same cable; true: they reach each other
    Macvlan(bool, u32),
    /// RFC 7348: Ethernet in UDP
    Vxlan(Mutex<Far>),
}
/// Where the machines of a VXLAN are.
pub struct Far {
    pub vni: u32, pub port: u16, pub local: super::addr::IpAddr, pub ttl: u8, pub learn: bool,
    /// whom to ask about addresses nobody knows, and groups
    pub all: Vec<super::addr::IpAddr>,
    /// who is where, until when (0: always)
    pub at: BTreeMap<[u8; 6], (super::addr::IpAddr, u64)>,
}
impl Drop for Upper { fn drop(&mut self) { self.near.close(); } }

/// Its driver.
struct Stacked { cable: Cable, up: Arc<Upper> }
impl NetDriver for Stacked {
    fn transmit(&mut self, f: &[u8]) -> bool { self.cable.transmit(f) }
    fn receive(&mut self) -> Option<Vec<u8>> { self.cable.receive() }
    fn link_up(&self) -> bool { self.cable.link_up() }
    fn describe(&self) -> String { String::from("on top of another interface") }
    fn speed_mbps(&self) -> u32 { 10000 }
    fn set_up(&mut self, up: bool) { self.cable.set_up(up) }
    fn virt(&self) -> Option<&'static str> { Some(self.cable.kind) }
    fn gone(&self) -> bool { self.cable.gone() }
    fn peer(&self) -> u32 { self.up.link }
    fn address(&mut self, mac: [u8; 6]) { *self.up.mac.lock() = mac; }
    fn far(&self) -> Option<&Mutex<Far>> { if let On::Vxlan(f) = &self.up.on { Some(f) } else { None } }
    fn made_of(&self) -> Option<Vec<u8>> {
        use super::{addr::IpAddr, netlink::attr};
        let mut d = Vec::new();
        match &self.up.on {
            On::Vlan(id, tag) => { attr(&mut d, 1, &id.to_le_bytes()); attr(&mut d, 5, tag); attr(&mut d, 2, &[1, 0, 0, 0, 0xff, 0xff, 0xff, 0xff]); }
            On::Macvlan(_, mode) => attr(&mut d, 1, &mode.to_le_bytes()),
            On::Vxlan(f) => {
                let f = f.lock();
                attr(&mut d, 1, &f.vni.to_le_bytes());
                if let Some(a) = f.all.first() { match a { IpAddr::V4(a) => attr(&mut d, 2, a), IpAddr::V6(a) => attr(&mut d, 16, a) } }
                if self.up.link != 0 { attr(&mut d, 3, &self.up.link.to_le_bytes()); }
                if !f.local.is_unspecified() { match &f.local { IpAddr::V4(a) => attr(&mut d, 4, a), IpAddr::V6(a) => attr(&mut d, 17, a) } }
                attr(&mut d, 5, &[f.ttl]); attr(&mut d, 7, &[f.learn as u8]); attr(&mut d, 15, &f.port.to_be_bytes());
            }
        }
        Some(d)
    }
}

impl NetState {
    /// Put an interface on top of `link`; it still has to be attached.
    pub fn stack(&mut self, name: &str, link: u32, kind: &'static str, on: On) -> Result<Ifnet, i64> {
        let (mac, mtu) = match self.ifp(link) { Some(i) => (i.mac, i.mtu), None if link == 0 => ([0; 6], 1500), None => return Err(-19) };
        if self.ifp(link).is_some_and(|i| matches!(i.kind, super::iface::IfKind::Loopback | super::iface::IfKind::Tun)) { return Err(-22); }
        let same = |u: &Upper| match (&u.on, &on) {
            (On::Vlan(a, t), On::Vlan(b, s)) => u.link == link && (a, t) == (b, s),
            (On::Vxlan(a), On::Vxlan(b)) => { let (a, b) = (a.lock(), b.lock()); (a.vni, a.port) == (b.vni, b.port) }
            _ => false,
        };
        if self.uppers.iter().any(|u| same(u)) { return Err(-17); }
        let (mac, mtu) = match on { On::Vlan(..) => (mac, mtu), On::Macvlan(..) => (random_mac(), mtu), On::Vxlan(_) => (random_mac(), mtu - 50) };
        if let (On::Macvlan(..), Some(i)) = (&on, self.ifp_mut(link)) { i.driver.set_promisc(true); }
        if let On::Vxlan(f) = &on {
            // tell the switches that the group is wanted here (IGMPv2, MLD is not spoken)
            let g = f.lock().all.first().copied();
            if let Some(super::addr::IpAddr::V4(g)) = g.filter(|g| g.is_multicast()) {
                let mut m = [0x16, 0, 0, 0, g[0], g[1], g[2], g[3]];
                let c = super::checksum(&m); m[2..4].copy_from_slice(&c.to_be_bytes());
                let _ = super::ip::output(self, None, g, 2, &m, super::ip::OutOpts { ttl: 1, ifindex: link, ..Default::default() });
            }
        }
        let (near, far) = (End::new(), End::new());
        let up = Arc::new(Upper { link, on, near: near.clone(), far: far.clone(), mac: Mutex::new(mac) });
        self.uppers.push(up.clone());
        self.carry_uppers();
        Ok(Ifnet::new(name, mac, mtu, 0, Box::new(Stacked { cable: Cable { me: far, other: near, kind }, up })))
    }

    /// What the upper interfaces send goes out by the lower ones.
    fn carry_uppers(&mut self) {
        // (one whose interface was taken away)
        self.uppers.retain(|u| !u.far.gone.load(Relaxed));
        for k in 0..self.uppers.len() {
            let u = self.uppers[k].clone();
            u.near.up.store(u.link == 0 || self.ifp(u.link).is_some_and(super::sysfs::running), Relaxed);
            for _ in 0..QUEUE {
                let Some(f) = u.near.q.lock().pop_front() else { break };
                if f.len() >= 14 { self.send_over(&u, &f); }
            }
        }
    }

    fn send_over(&mut self, u: &Arc<Upper>, f: &[u8]) {
        let dst: [u8; 6] = f[..6].try_into().unwrap();
        match &u.on {
            On::Vlan(id, tag) => {
                let mut t = Vec::with_capacity(f.len() + 4);
                t.extend_from_slice(&f[..12]);
                t.extend_from_slice(tag);
                t.extend_from_slice(&id.to_be_bytes());
                t.extend_from_slice(&f[12..]);
                self.if_output(u.link, &t);
            }
            On::Macvlan(friends, _) => {
                if *friends {
                    for o in self.uppers.iter().filter(|o| o.link == u.link && !Arc::ptr_eq(o, u) && matches!(o.on, On::Macvlan(true, _))) {
                        if dst[0] & 1 != 0 { o.far.push(f); } else if *o.mac.lock() == dst { o.far.push(f); return; }
                    }
                }
                self.if_output(u.link, f);
            }
            On::Vxlan(far) => {
                let (to, src, port, ttl, d) = {
                    let g = far.lock();
                    let known = g.at.get(&dst).filter(|x| x.1 == 0 || x.1 > super::now_ms()).map(|x| x.0);
                    let mut d = Vec::with_capacity(8 + f.len());
                    d.extend_from_slice(&[8, 0, 0, 0]);
                    d.extend_from_slice(&(g.vni << 8).to_be_bytes());
                    d.extend_from_slice(f);
                    (match known { Some(a) => alloc::vec![a], None => g.all.clone() }, g.local, g.port, g.ttl, d)
                };
                // (the port tells routers which packets belong together)
                let mix = f[..12].iter().fold(0u16, |a, b| a.rotate_left(5) ^ *b as u16);
                for ip in to {
                    let from = super::addr::SockAddr { ip: if src.is_unspecified() && ip.is_v6() { super::addr::IpAddr::V6([0; 16]) } else { src }, port: 0xc000 | mix & 0x3fff };
                    let _ = super::udp::output(self, &from, &super::addr::SockAddr { ip, port }, &d, (if ttl == 0 && !ip.is_multicast() { 64 } else { ttl }, 0, false), if ip.is_multicast() { u.link } else { 0 });
                }
            }
        }
    }

    /// A frame came in by `idx`: is it for an interface on top of it alone?
    pub fn for_upper(&mut self, idx: u32, f: &[u8]) -> bool {
        if f.len() < 14 { return false; }
        if f.len() >= 18 && matches!(f[12..14], [0x81, 0] | [0x88, 0xa8]) {
            let id = u16::from_be_bytes([f[14], f[15]]) & 0xfff;
            let mut t = Vec::with_capacity(f.len() - 4);
            t.extend_from_slice(&f[..12]);
            t.extend_from_slice(&f[16..]);
            // (number 0: no VLAN, only a priority)
            if id == 0 { self.input(idx, &t); return true; }
            let u = self.uppers.iter().find(|u| u.link == idx && matches!(u.on, On::Vlan(i, tag) if i == id && tag[..] == f[12..14]));
            return u.is_some_and(|u| { u.far.push(&t); true });
        }
        for u in self.uppers.iter().filter(|u| u.link == idx && matches!(u.on, On::Macvlan(..))) {
            if f[0] & 1 != 0 { u.far.push(f); } else if u.mac.lock()[..] == f[..6] { u.far.push(f); return true; }
        }
        false
    }

    /// A datagram for `port`: is it one of a VXLAN?
    pub fn vxlan_input(&mut self, port: u16, src: &super::addr::IpAddr, d: &[u8]) -> bool {
        let mut mine = false;
        for u in &self.uppers {
            let On::Vxlan(far) = &u.on else { continue };
            let mut g = far.lock();
            if g.port != port { continue; }
            mine = true;
            if d.len() < 8 + 14 || d[0] & 8 == 0 || u32::from_be_bytes([d[4], d[5], d[6], d[7]]) >> 8 != g.vni { continue; }
            let who: [u8; 6] = d[14..20].try_into().unwrap();
            if g.learn && who[0] & 1 == 0 && g.at.get(&who).is_none_or(|x| x.1 != 0) {
                if g.at.len() >= SEEN_MAX { g.at.retain(|_, x| x.1 == 0); }
                g.at.insert(who, (src.unmap(), super::now_ms() + AGE_MS));
            }
            u.far.push(&d[8..]);
            break;
        }
        mine
    }

    /// `bridge fdb`: who is where, on a VXLAN or behind a port of a bridge.
    pub fn fdb(&mut self, idx: u32, mac: [u8; 6], ip: Option<super::addr::IpAddr>, add: bool, more: bool) -> Result<(), i64> {
        let i = self.ifp_mut(idx).ok_or(-19i64)?;
        let master = i.master;
        if let Some(f) = i.driver.far() {
            let mut f = f.lock();
            let ip = ip.map(|a| a.unmap());
            if mac == [0; 6] {
                let Some(ip) = ip else { return Err(-22) };
                let had = f.all.contains(&ip);
                if add && !had { if !more && f.all.len() == 1 && f.all[0].is_multicast() { f.all.clear(); } f.all.push(ip); }
                if !add { f.all.retain(|a| *a != ip); }
                return if add == had { Err(if add { -17 } else { -2 }) } else { Ok(()) };
            }
            if !add { return f.at.remove(&mac).map(|_| ()).ok_or(-2); }
            f.at.insert(mac, (ip.ok_or(-22i64)?, 0));
            return Ok(());
        }
        // (a port's own address is known without this)
        let b = if master != 0 { master } else { idx };
        let Some(b) = self.ifp_mut(b).and_then(|i| i.bridge.as_mut()) else { return Err(-95) };
        if add { b.seen.insert(mac, (idx, u64::MAX)); Ok(()) } else { b.seen.remove(&mac).map(|_| ()).ok_or(-2) }
    }
    /// All of it: (interface, its bridge, address, where, for good).
    pub fn fdb_all(&self) -> Vec<(u32, u32, [u8; 6], Option<super::addr::IpAddr>, bool)> {
        let mut v = Vec::new();
        for i in &self.ifs {
            if let Some(f) = i.driver.far() { let f = f.lock(); v.extend(f.all.iter().map(|a| (i.index, 0, [0; 6], Some(*a), true))); v.extend(f.at.iter().map(|(m, x)| (i.index, 0, *m, Some(x.0), x.1 == 0))); }
            if let Some(b) = &i.bridge { v.extend(b.seen.iter().map(|(m, x)| (x.0, i.index, *m, None, x.1 == u64::MAX))); }
            if i.master != 0 { v.push((i.index, i.master, i.mac, None, true)); }
        }
        v
    }
}

// ------------------------------------------------------------ /dev/net/tun

const TUNSETIFF: u32 = 0x4004_54ca;
const TUNGETIFF: u32 = 0x8004_54d2;
const TUNGETFEATURES: u32 = 0x8004_54cf;
const IFF_TUN: u16 = 1;
const IFF_TAP: u16 = 2;
const IFF_NO_PI: u16 = 0x1000;

struct Tun { on: Mutex<Option<(Arc<End>, Arc<End>, u16, String)>> }

pub fn open(flags: u32) -> i64 { crate::fs::devfile::install(Arc::new(Tun { on: Mutex::new(None) }), flags) }

impl Tun {
    fn attach(&self, name: &str, fl: u16) -> i64 {
        let tap = match fl & 3 { IFF_TUN => false, IFF_TAP => true, _ => return -22 };
        if fl & !(3 | IFF_NO_PI | 0x8000 | 0x2000) != 0 { return -22; } // no virtio headers, no several queues
        if self.on.lock().is_some() { return -22; }
        if !crate::syscall::net_admin() { return -1; }
        let (user, stack) = (End::new(), End::new());
        user.up.store(true, Relaxed);
        let made = super::with_mine(|n| {
            let name = if name.is_empty() { n.unit_name(if tap { "tap" } else { "tun" }) } else if let Some(p) = name.strip_suffix("%d") { n.unit_name(p) } else { String::from(name) };
            if n.ifs.iter().any(|i| i.name == name) { return Err(-16); }
            let mut i = Ifnet::new(&name, if tap { random_mac() } else { [0; 6] }, 1500, 0, Box::new(Cable { me: stack.clone(), other: user.clone(), kind: "tun" }));
            if !tap { i.kind = super::iface::IfKind::Tun; }
            n.attach(i);
            Ok(name)
        });
        match made { Ok(name) => { *self.on.lock() = Some((user, stack, fl, name)); super::sysfs::sync(); 0 } Err(e) => e }
    }
}

impl Drop for Tun { fn drop(&mut self) { if let Some((user, ..)) = self.on.lock().take() { user.close(); } } }

impl crate::fs::devfile::DevFile for Tun {
    fn label(&self) -> String { String::from("/dev/net/tun") }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let g = self.on.lock();
        let Some((user, _, fl, _)) = g.as_ref() else { return -77 };
        let Some(f) = user.q.lock().pop_front() else { return -11 };
        let head = if fl & IFF_NO_PI != 0 { 0 } else { 4 };
        if buf.len() < head { return -22; }
        if head != 0 {
            let ty = if fl & 3 == IFF_TAP { [f[12], f[13]] } else if f[0] >> 4 == 6 { [0x86, 0xdd] } else { [8, 0] };
            buf[..4].copy_from_slice(&[0, 0, ty[0], ty[1]]);
        }
        let n = f.len().min(buf.len() - head);
        buf[head..head + n].copy_from_slice(&f[..n]);
        (head + n) as i64
    }
    fn write(&self, d: &[u8]) -> i64 {
        let g = self.on.lock();
        let Some((_, stack, fl, _)) = g.as_ref() else { return -77 };
        let f = if fl & IFF_NO_PI != 0 { d } else { d.get(4..).unwrap_or(&[]) };
        if f.len() < if fl & 3 == IFF_TAP { 14 } else { 20 } || f.len() > 65535 { return -22; }
        if !stack.up.load(Relaxed) { return -5; }
        stack.push(f);
        d.len() as i64
    }
    fn poll(&self) -> u16 {
        match self.on.lock().as_ref() { Some((user, stack, ..)) => (if user.q.lock().is_empty() { 0 } else { 1 }) | if stack.up.load(Relaxed) { 4 } else { 0 }, None => 8 }
    }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        use crate::syscall::put_bytes;
        let put = |b: &[u8]| match put_bytes(arg, b) { Ok(_) => 0, Err(e) => e };
        match req as u32 {
            TUNSETIFF => {
                let Ok(mut b) = crate::syscall::uslice(arg, 40).map(|b| b.to_vec()) else { return -14 };
                let end = b[..16].iter().position(|c| *c == 0).unwrap_or(15);
                let name = String::from_utf8_lossy(&b[..end]).into_owned();
                if name.contains(|c: char| c == '/' || c.is_whitespace()) { return -22; }
                let r = self.attach(&name, u16::from_le_bytes([b[16], b[17]]));
                if r != 0 { return r; }
                if let Some(x) = self.on.lock().as_ref() { b[..16].fill(0); let k = x.3.len().min(15); b[..k].copy_from_slice(&x.3.as_bytes()[..k]); }
                put(&b)
            }
            TUNGETIFF => {
                let mut b = [0u8; 40];
                match self.on.lock().as_ref() { Some(x) => { let k = x.3.len().min(15); b[..k].copy_from_slice(&x.3.as_bytes()[..k]); b[16..18].copy_from_slice(&x.2.to_le_bytes()); } None => return -77 }
                put(&b)
            }
            TUNGETFEATURES => put(&((IFF_TUN | IFF_TAP | IFF_NO_PI) as u32).to_le_bytes()),
            // no offloads: only 0 is taken
            0x4004_54d0 => if arg == 0 { 0 } else { -22 },
            // debugging, owner, group, sound of silence
            0x4004_54c9 | 0x4004_54cc | 0x4004_54ce => 0,
            0x4004_54cb => if arg == 0 { 0 } else { -95 },
            _ => -25,
        }
    }
}
