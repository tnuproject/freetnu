//! Settings of interfaces: /proc/sys/net/ipv4/conf/NAME and
//! /proc/sys/net/ipv6/conf/NAME. `default` is what new interfaces begin with;
//! `all` changes every one. Each network namespace has its own.
use super::iface::{IfKind, Ifnet, IFF_UP};
use super::NetState;
use alloc::string::String;
use alloc::vec::Vec;

/// (name, first value, least, most). A setting this network code has only one
/// way of doing can be written with that value alone.
pub const V4: [(&str, i32, i32, i32); 11] = [("forwarding", 0, 0, 1), ("rp_filter", 0, 0, 2), ("route_localnet", 0, 0, 1), ("arp_notify", 0, 0, 1),
    ("accept_redirects", 0, 0, 0), ("send_redirects", 0, 0, 0), ("accept_source_route", 0, 0, 0), ("proxy_arp", 0, 0, 0), ("secure_redirects", 0, 0, 0),
    // (a number for whoever wants to mark an interface; packets that claim to come from here)
    ("tag", 0, i32::MIN, i32::MAX), ("accept_local", 0, 0, 0)];
pub const V6: [(&str, i32, i32, i32); 7] = [("disable_ipv6", 0, 0, 1), ("accept_ra", 1, 0, 2), ("autoconf", 1, 0, 1), ("forwarding", 0, 0, 1),
    // (there is no test for duplicate addresses)
    ("accept_dad", 0, 0, 0), ("accept_redirects", 0, 0, 0), ("use_tempaddr", 0, 0, 0)];
const FORWARDING: usize = 0; const RP_FILTER: usize = 1; const LOCALNET: usize = 2; const ARP_NOTIFY: usize = 3;
const DISABLE: usize = 0; const ACCEPT_RA: usize = 1; const AUTOCONF: usize = 2; const FORWARDING6: usize = 3;

pub const ALL: u32 = 0xff_ffff;
pub const DEFAULT: u32 = 0xff_fffe;

#[derive(Clone, Copy)]
pub struct Conf { v4: [i32; V4.len()], v6: [i32; V6.len()] }
impl Default for Conf { fn default() -> Conf { Conf { v4: V4.map(|v| v.1), v6: V6.map(|v| v.1) } } }

impl Ifnet {
    pub fn forwards(&self) -> bool { self.conf.v4[FORWARDING] != 0 }
    pub fn no_v6(&self) -> bool { self.conf.v6[DISABLE] != 0 }
    /// Does it listen to routers?
    /// (a router does not, but for accept_ra 2)
    pub fn takes_ra(&self) -> bool { !self.no_v6() && self.conf.v6[ACCEPT_RA] > self.forwards6() as i32 }
    pub fn forwards6(&self) -> bool { self.conf.v6[FORWARDING6] != 0 }
    pub fn autoconf(&self) -> bool { self.conf.v6[AUTOCONF] != 0 }
    pub fn arp_notify(&self) -> bool { self.conf.v4[ARP_NOTIFY] != 0 }
}

/// Packets to 127.0.0.0/8 may use this interface.
pub fn localnet(n: &NetState, idx: u32) -> bool { n.conf_all.v4[LOCALNET] != 0 || n.ifp(idx).is_some_and(|i| i.conf.v4[LOCALNET] != 0) }

/// Does a packet from `src` come the way one to it would go (rp_filter 1), or
/// is there any way to it at all (2)?
pub fn plausible(n: &NetState, idx: u32, src: &[u8; 4]) -> bool {
    let want = n.conf_all.v4[RP_FILTER].max(n.ifp(idx).map_or(0, |i| i.conf.v4[RP_FILTER]));
    if want == 0 || *src == [0; 4] { return true; }
    match super::ip::route(n, src, 0) { Ok((out, _)) => want == 2 || out == idx, Err(_) => false }
}

/// net.ipv4.ip_forward is that of all.
pub fn set_forward(n: &mut NetState, on: bool) {
    n.nat.forward = on;
    n.conf_all.v4[FORWARDING] = on as i32;
    n.conf_default.v4[FORWARDING] = on as i32;
    for i in n.ifs.iter_mut() { i.conf.v4[FORWARDING] = on as i32; }
}

/// A number for one setting: 1 bit IPv6, 7 bits which, 24 bits the interface.
pub fn id(v6: bool, var: usize, index: u32) -> u32 { (v6 as u32) << 31 | (var as u32) << 24 | index }

/// The names in the directory `conf`.
pub fn names() -> Vec<String> { super::with_mine(|n| ["all", "default"].map(String::from).into_iter().chain(n.ifs.iter().map(|i| i.name.clone())).collect()) }
pub fn index(name: &str) -> Option<u32> { if super::busy() { return None; } match name { "all" => Some(ALL), "default" => Some(DEFAULT), _ => super::with_mine(|n| n.ifs.iter().find(|i| i.name == name).map(|i| i.index)) } }

pub fn read(id: u32) -> Option<i32> {
    let (v6, var, idx) = (id >> 31 != 0, (id >> 24 & 0x7f) as usize, id & 0xff_ffff);
    super::with_mine(|n| {
        let c = match idx { ALL => &n.conf_all, DEFAULT => &n.conf_default, i => &n.ifp(i)?.conf };
        if v6 { c.v6.get(var) } else { c.v4.get(var) }.map(|v| *v as i32)
    })
}

pub fn write(id: u32, text: &str) -> i64 {
    let (v6, var, idx) = (id >> 31 != 0, (id >> 24 & 0x7f) as usize, id & 0xff_ffff);
    let Ok(v) = text.trim_matches(|c: char| c.is_whitespace() || c == '\0').parse::<i32>() else { return -22 };
    let Some(&(_, _, least, most)) = (if v6 { V6.get(var) } else { V4.get(var) }) else { return -22 };
    if v < least || v > most { return -22; }
    super::with_mine(|n| {
        if !v6 {
            match idx {
                ALL if var == FORWARDING => set_forward(n, v != 0),
                ALL => n.conf_all.v4[var] = v,
                DEFAULT => n.conf_default.v4[var] = v,
                i => match n.ifp_mut(i) { Some(p) => p.conf.v4[var] = v, None => return -19 },
            }
            // (nothing is forwarded while no interface does)
            if var == FORWARDING { n.nat.forward = n.conf_all.v4[var] != 0 || n.ifs.iter().any(|i| i.forwards()); }
            return 0;
        }
        let which: Vec<u32> = match idx {
            ALL => { n.conf_all.v6[var] = v; if !matches!(var, DISABLE | FORWARDING6) { return 0; } n.conf_default.v6[var] = v; n.ifs.iter().map(|i| i.index).collect() }
            DEFAULT => { n.conf_default.v6[var] = v; return 0; }
            i => alloc::vec![i],
        };
        for i in which {
            let Some(p) = n.ifp_mut(i) else { return -19 };
            if core::mem::replace(&mut p.conf.v6[var], v) == v || var != DISABLE { continue; }
            if v != 0 { p.v6.clear(); n.routes.v6.retain(|r| r.ifindex != i); }
            else if p.flags & IFF_UP != 0 { if p.kind == IfKind::Loopback { n.add_addr6(i, super::addr::LOOPBACK6, 128, 0); } else { n.begin_v6(i); } }
        }
        0
    })
}
