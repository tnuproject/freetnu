//! Network interfaces (`struct ifnet`) and the driver interface.
use super::addr::{self, IpAddr};
use super::NetState;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

pub const IFF_UP: u32 = 0x1;
pub const IFF_BROADCAST: u32 = 0x2;
pub const IFF_LOOPBACK: u32 = 0x8;
pub const IFF_RUNNING: u32 = 0x40;
pub const IFF_PROMISC: u32 = 0x100;
pub const IFF_MULTICAST: u32 = 0x1000;
pub const IFF_LOWER_UP: u32 = 0x10000;

/// What a NIC driver provides to the stack.
pub trait NetDriver: Send {
    /// Queue one complete link-layer frame for transmission.
    fn transmit(&mut self, frame: &[u8]) -> bool;
    /// Pull one received frame, if any.
    fn receive(&mut self) -> Option<Vec<u8>>;
    fn link_up(&self) -> bool { true }
    fn poll_link(&mut self) {}
    /// The PCI function the device is, if it is one.
    fn pci(&self) -> Option<(u8, u8, u8)> { None }
    fn describe(&self) -> String { String::new() }
    /// 802.11 drivers: access the wlan state.
    fn wlan(&mut self) -> Option<&mut dyn super::wlan::WlanDriver> { None }
    /// Wireless drivers that bring their own 802.11 stack: frames are
    /// Ethernet both ways, and this is how a network is joined.
    fn station(&mut self) -> Option<&mut dyn super::wlan::Station> { None }
    /// A modem of the mobile network: how it is, as `key: value` lines, and
    /// what it needs to connect (APN, PIN).
    fn modem(&self) -> Option<String> { None }
    fn modem_set(&mut self, _key: &str, _value: &str) -> i64 { -95 }
    fn speed_mbps(&self) -> u32 { 1000 }
    fn set_up(&mut self, _up: bool) {}
    /// The machine goes to sleep: the device is stopped (its firmware too, if
    /// it has any: that keeps the whole platform awake otherwise).
    fn suspend(&mut self) {}
    /// Awake again: it may have forgotten everything.
    fn resume(&mut self) {}
    fn set_promisc(&mut self, _on: bool) {}
    /// Can it have this MTU? (The driver then uses it.)
    fn set_mtu(&mut self, _mtu: usize) -> bool { true }
    /// An interface without a device (virt.rs): its kind.
    fn virt(&self) -> Option<&'static str> { None }
    /// Its other end is no more: it goes too.
    fn gone(&self) -> bool { false }
    /// The number of the interface at the other end.
    fn peer(&self) -> u32 { 0 }
    /// What it is made of (IFLA_INFO_DATA).
    fn made_of(&self) -> Option<Vec<u8>> { None }
    /// The address it uses, for one that shares a cable with others.
    fn address(&mut self, _mac: [u8; 6]) {}
    /// A card is to have another address than its own. False: this one cannot.
    fn set_address(&mut self, _mac: [u8; 6]) -> bool { false }
    /// What its driver is called (`ethtool -i`), if not like the interface.
    fn driver(&self) -> Option<String> { None }
    /// Where a VXLAN sends what is for whom.
    fn far(&self) -> Option<&spin::Mutex<super::virt::Far>> { None }
    fn set_index(&mut self, _index: u32) {}
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum IfKind { Loopback, Ether, Wlan, /// IP packets as they are (/dev/net/tun)
    Tun }

#[derive(Default, Clone, Copy)]
pub struct IfStats { pub ipackets: u64, pub opackets: u64, pub ibytes: u64, pub obytes: u64, pub ierrors: u64, pub oerrors: u64, pub idrops: u64, pub odrops: u64 }

#[derive(Clone, Copy)]
pub struct Addr4 { pub addr: [u8; 4], pub prefix: u8, pub broadcast: [u8; 4] }

pub const IN6_IFF_AUTOCONF: u32 = 0x40;
pub const IN6_IFF_TENTATIVE: u32 = 0x02;

#[derive(Clone, Copy)]
pub struct Addr6 { pub addr: [u8; 16], pub prefix: u8, pub flags: u32, pub valid_until: u64 }

pub struct Ifnet {
    pub index: u32,
    pub name: String,
    pub mac: [u8; 6],
    /// The one it came with.
    pub own: [u8; 6],
    pub mtu: usize,
    pub flags: u32,
    pub kind: IfKind,
    pub v4: Vec<Addr4>,
    pub v6: Vec<Addr6>,
    pub driver: Box<dyn NetDriver>,
    pub stats: IfStats,
    pub rs_sent: u32,
    pub rs_next: u64,
    pub wlan: Option<alloc::boxed::Box<super::wlan::Vap>>,
    /// The bridge it is a port of, or 0.
    pub master: u32,
    pub bridge: Option<Box<super::virt::Bridge>>,
    pub conf: super::conf::Conf,
    /// Without a link since (ms); 0: what came with it is forgotten.
    pub no_link: Option<u64>,
}

impl Ifnet {
    pub fn new(name: &str, mac: [u8; 6], mtu: usize, flags: u32, driver: Box<dyn NetDriver>) -> Ifnet {
        let kind = if flags & IFF_LOOPBACK != 0 { IfKind::Loopback } else { IfKind::Ether };
        Ifnet { index: 0, name: String::from(name), mac, own: mac, mtu, flags, kind, v4: Vec::new(), v6: Vec::new(), driver, stats: IfStats::default(), rs_sent: 0, rs_next: 0, wlan: None, master: 0, bridge: None, conf: Default::default(), no_link: None }
    }

    /// Do programs see it? A wireless card that does not know its own address yet is only starting. With
    /// `net=down` somebody else looks after the network, and takes the address he sees first for the card's:
    /// for him it comes once that is known, as with Linux.
    pub fn shown(&self) -> bool { self.wlan.is_none() || self.own != [0; 6] || super::up_at_once() }

    pub fn primary4(&self) -> Option<[u8; 4]> { self.v4.first().map(|a| a.addr) }

    /// Source address selection for IPv6 (RFC 6724, simplified): same
    /// scope as the destination, non-tentative.
    pub fn source6(&self, dst: &[u8; 16]) -> Option<[u8; 16]> {
        let ll_dst = dst[0] == 0xfe && dst[1] & 0xc0 == 0x80 || (dst[0] == 0xff && dst[1] & 0x0f == 2);
        let mut best = None;
        for a in &self.v6 {
            if a.flags & IN6_IFF_TENTATIVE != 0 { continue; }
            let ll = a.addr[0] == 0xfe && a.addr[1] & 0xc0 == 0x80;
            if ll == ll_dst { return Some(a.addr); }
            if best.is_none() { best = Some(a.addr); }
        }
        best
    }

    pub fn has_addr(&self, a: &IpAddr) -> bool {
        match a {
            IpAddr::V4(v) => self.v4.iter().any(|x| x.addr == *v),
            IpAddr::V6(v) => self.v6.iter().any(|x| x.addr == *v),
        }
    }
}

/// lo
pub struct Loopback;
impl NetDriver for Loopback {
    fn transmit(&mut self, _frame: &[u8]) -> bool { true } // handled by the stack's loop queue
    fn receive(&mut self) -> Option<Vec<u8>> { None }
    fn describe(&self) -> String { String::from("software loopback") }
}

impl NetState {
    pub fn attach(&mut self, mut ifp: Ifnet) -> u32 {
        // (one that comes from another network keeps its number if it can; the
        // number of one that is gone is not given again)
        let idx = if ifp.index != 0 && self.ifp(ifp.index).is_none() { ifp.index } else { self.last_index + 1 };
        self.last_index = self.last_index.max(idx);
        ifp.index = idx;
        ifp.driver.set_index(idx);
        ifp.conf = self.conf_default;
        if ifp.kind != IfKind::Loopback && ifp.kind != IfKind::Tun { ifp.flags |= IFF_BROADCAST | IFF_MULTICAST; }
        self.ifs.push(ifp);
        idx
    }

    /// Pick a BSD-style unit name: em0, em1, vtnet0, re0 ...
    pub fn unit_name(&self, prefix: &str) -> String {
        for u in 0.. {
            let n = alloc::format!("{}{}", prefix, u);
            if !self.ifs.iter().any(|i| i.name == n) { return n; }
        }
        unreachable!()
    }

    pub fn set_up(&mut self, idx: u32, up: bool) {
        let Some(i) = self.ifp_mut(idx) else { return };
        let was = i.flags & IFF_UP != 0;
        if up != was { i.driver.set_up(up); }
        if up { i.flags |= IFF_UP | IFF_RUNNING; } else { i.flags &= !(IFF_UP | IFF_RUNNING); }
        // the loopback has its address as soon as it is up
        if up && !was && i.kind == IfKind::Loopback {
            let (no4, no6) = (i.v4.is_empty(), i.v6.is_empty());
            if no4 { self.add_addr4(idx, [127, 0, 0, 1], 8); }
            if no6 && !self.ifp(idx).is_some_and(|i| i.no_v6()) { self.add_addr6(idx, addr::LOOPBACK6, 128, 0); }
            return;
        }
        if up && !was { self.begin_v6(idx); }
        if up && !was { if let Some((ip, true)) = self.ifp(idx).and_then(|i| Some((i.primary4()?, i.arp_notify()))) { super::ether::announce(self, idx, ip); } }
        if !up {
            self.routes.v4.retain(|r| r.ifindex != idx);
            self.routes.v6.retain(|r| r.ifindex != idx);
            self.arp.entries.retain(|e| e.ifindex != idx);
        }
    }

    /// Once a tick: a link that has been away for three seconds has taken its
    /// IPv6 router and the addresses from it along; when it is back the
    /// router is asked again, as it may be another network. (A short pause is
    /// none: connections live on. The addresses of DHCP are the client's.)
    pub fn watch_link(&mut self, at: usize) {
        let i = &mut self.ifs[at];
        if matches!(i.kind, IfKind::Loopback | IfKind::Tun) || i.driver.virt().is_some() { return; }
        if i.driver.link_up() {
            if i.no_link.take() == Some(0) && i.flags & IFF_UP != 0 { i.rs_sent = 0; i.rs_next = super::now_ms() + 50; }
            return;
        }
        let now = super::now_ms();
        match i.no_link {
            None => i.no_link = Some(now.max(1)),
            Some(t) if t != 0 && now > t + 3000 => {
                i.no_link = Some(0);
                let idx = i.index;
                i.v6.retain(|a| a.flags & IN6_IFF_AUTOCONF == 0);
                self.routes.v6.retain(|r| r.ifindex != idx || r.gateway.is_none());
            }
            _ => {}
        }
    }

    /// IPv6 link-local address + router solicitation (SLAAC)
    pub fn begin_v6(&mut self, idx: u32) {
        let Some(i) = self.ifp_mut(idx) else { return };
        if matches!(i.kind, IfKind::Loopback | IfKind::Tun) || i.master != 0 || i.no_v6() { return; }
        let ll = addr::link_local(&i.mac);
        if !i.v6.iter().any(|a| a.addr == ll) { i.v6.push(super::iface::Addr6 { addr: ll, prefix: 64, flags: 0, valid_until: 0 }); }
        i.rs_sent = 0; i.rs_next = super::now_ms() + 50;
        self.routes.add6([0xfe, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0], 64, None, idx, 256);
    }

    /// The interface's own address, where it was not known at first (or has
    /// changed): the IPv6 link-local address is made from it.
    pub fn set_mac(&mut self, idx: u32, mac: [u8; 6]) -> bool {
        let Some(i) = self.ifp_mut(idx) else { return false };
        if i.mac == mac { return false; }
        let (old, new) = (addr::link_local(&i.mac), addr::link_local(&mac));
        i.mac = mac;
        let first = i.own == [0; 6];
        if first { i.own = mac; }
        i.driver.address(mac);
        if first && i.driver.virt().is_none() { crate::klog!("{}: ether {}", i.name, addr::fmt_mac(&mac)); }
        for a in i.v6.iter_mut().filter(|a| a.addr == old) { a.addr = new; }
        if i.flags & IFF_UP != 0 { i.rs_sent = 0; i.rs_next = super::now_ms() + 50; }
        true
    }

    pub fn add_addr4(&mut self, idx: u32, a: [u8; 4], prefix: u8) {
        let Some(i) = self.ifp_mut(idx) else { return };
        let m = u32::from_be_bytes(addr::mask4(prefix));
        let bcast = (u32::from_be_bytes(a) | !m).to_be_bytes();
        i.v4.retain(|x| x.addr != a);
        i.v4.push(Addr4 { addr: a, prefix, broadcast: bcast });
        let net = (u32::from_be_bytes(a) & m).to_be_bytes();
        self.routes.del4(net, prefix, idx);
        self.routes.add4(net, prefix, None, idx, 0);
    }

    pub fn del_addr4(&mut self, idx: u32, a: [u8; 4]) {
        let Some(i) = self.ifp_mut(idx) else { return };
        let old: Vec<Addr4> = i.v4.iter().filter(|x| x.addr == a || a == [0; 4]).cloned().collect();
        i.v4.retain(|x| !(x.addr == a || a == [0; 4]));
        for o in old {
            let net = (u32::from_be_bytes(o.addr) & u32::from_be_bytes(addr::mask4(o.prefix))).to_be_bytes();
            self.routes.del4(net, o.prefix, idx);
        }
        if a == [0; 4] { self.routes.v4.retain(|r| r.ifindex != idx || r.gateway.is_some() && false); }
    }

    pub fn add_addr6(&mut self, idx: u32, a: [u8; 16], prefix: u8, flags: u32) {
        let Some(i) = self.ifp_mut(idx) else { return };
        if i.v6.iter().any(|x| x.addr == a) { return; }
        i.v6.push(Addr6 { addr: a, prefix, flags, valid_until: 0 });
        if prefix < 128 {
            let mut net = a;
            for b in 0..16 { let bits = (prefix as i32 - b as i32 * 8).clamp(0, 8); net[b] &= if bits == 8 { 0xff } else { !(0xffu8 >> bits) }; }
            self.routes.add6(net, prefix, None, idx, 256);
        } else {
            self.routes.add6(a, 128, None, idx, 0);
        }
    }

    pub fn del_addr6(&mut self, idx: u32, a: [u8; 16]) {
        if let Some(i) = self.ifp_mut(idx) { i.v6.retain(|x| x.addr != a); }
    }

    /// What the operator of a mobile network gave a modem: an address, and
    /// everything goes through it when there is nothing better (a cable, a
    /// wireless network). None: it has taken all back.
    pub fn modem_addr(&mut self, idx: u32, a: Option<IpAddr>, prefix: u8) {
        const METRIC: u32 = 700;
        match a {
            Some(IpAddr::V4(a)) => { self.del_addr4(idx, [0; 4]); self.add_addr4(idx, a, prefix.min(32)); self.routes.add4([0; 4], 0, None, idx, METRIC); }
            Some(IpAddr::V6(a)) => {
                if let Some(i) = self.ifp_mut(idx) { i.v6.clear(); }
                self.routes.v6.retain(|r| r.ifindex != idx);
                self.add_addr6(idx, a, prefix.min(128), 0);
                self.routes.add6([0; 16], 0, None, idx, METRIC + 1024);
            }
            None => {
                self.del_addr4(idx, [0; 4]);
                if let Some(i) = self.ifp_mut(idx) { i.v6.clear(); }
                self.routes.v6.retain(|r| r.ifindex != idx);
            }
        }
    }

    /// Is `a` one of our addresses (any interface)?
    pub fn is_local(&self, a: &IpAddr) -> bool {
        self.ifs.iter().any(|i| i.has_addr(a))
    }

    pub fn is_bcast4(&self, idx: u32, a: &[u8; 4]) -> bool {
        *a == [255; 4] || self.ifp(idx).map(|i| i.v4.iter().any(|x| x.broadcast == *a)).unwrap_or(false)
    }

    /// Hand a link-layer frame to the driver.
    pub fn if_output(&mut self, idx: u32, frame: &[u8]) -> bool { self.if_output_of(idx, frame, 0) }
    /// The same, sent by the packet socket `id`.
    pub fn if_output_of(&mut self, idx: u32, frame: &[u8], id: usize) -> bool {
        if !self.raws.is_empty() && self.ifp(idx).is_some_and(|i| i.flags & IFF_UP != 0 && matches!(i.kind, IfKind::Ether | IfKind::Wlan)) { super::socket::packet_output(self, idx, frame, id); }
        let Some(i) = self.ifp_mut(idx) else { return false };
        if i.flags & IFF_UP == 0 { i.stats.odrops += 1; return false; }
        if i.bridge.is_some() {
            i.stats.opackets += 1; i.stats.obytes += frame.len() as u64;
            return self.bridged(idx, 0, frame);
        }
        let ok = if i.kind == IfKind::Wlan && i.driver.station().is_none() {
            super::wlan::from_ether(i, frame)
        } else {
            i.driver.transmit(frame)
        };
        if ok { i.stats.opackets += 1; i.stats.obytes += frame.len() as u64; } else { i.stats.oerrors += 1; }
        ok
    }
}
