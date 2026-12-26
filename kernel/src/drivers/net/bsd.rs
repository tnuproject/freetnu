//! Network cards run by OpenBSD's drivers (kernel/compat/bsd), as interfaces
//! of this kernel's stack. The C half is compat/bsd/freetnu/if_freetnu.c.
//!
//! Received frames come from the C side's softnet thread and go straight
//! into the stack; the poll of the timer tick finds nothing here.
use crate::net::{self, iface::{IfKind, Ifnet, NetDriver}, wlan::{Akm, Bss, Rsn, Seen, State, Station, Vap}};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ffi::{c_char, c_int, c_long};

const UP: c_int = 0;
const PROMISC: c_int = 1;
const MTU: c_int = 2;
const LINK: c_int = 3;
const MBPS: c_int = 4;
const HARDMTU: c_int = 5;
const ERROR: c_int = 7;

extern "C" {
    fn freetnu_if_transmit(fi: usize, frame: *const u8, len: usize) -> c_int;
    fn freetnu_if_request(fi: usize, what: c_int, value: c_long);
    fn freetnu_if_state(fi: usize, what: c_int) -> c_int;
    fn freetnu_if_describe(fi: usize, buf: *mut u8, len: usize) -> c_int;
    fn freetnu_if_location(fi: usize) -> c_int;
    // compat/bsd/freetnu/if_wlan.c
    fn freetnu_wlan_state(fi: usize, n: *mut Node) -> c_int;
    fn freetnu_wlan_nodes(fi: usize, n: *mut Node, max: c_int) -> c_int;
    fn freetnu_wlan_join(fi: usize, ssid: *const u8, len: usize, psk: *const u8, pt: *const u8, pass: *const u8, plen: usize);
    fn freetnu_wlan_leave(fi: usize);
    fn freetnu_wlan_count(fi: usize, i: c_int, name: *mut *const c_char, v: *mut u32) -> c_int;
    fn freetnu_wlan_scan(fi: usize) -> c_int;
}

/// `fi`: a struct freetnu_if, which the C side never frees.
struct Bsd { fi: usize, name: String, link: bool, wlan: bool }

/// struct freetnu_wlan_node
#[repr(C)]
#[derive(Clone, Copy)]
struct Node { bssid: [u8; 6], ssid_len: u8, ssid: [u8; 32], channel: u8, dbm: i8, rsn: u8, privacy: u8, akm: u8, refused: u8, mfp: u8, intval: u16 }
const NO_NODE: Node = Node { bssid: [0; 6], ssid_len: 0, ssid: [0; 32], channel: 0, dbm: 0, rsn: 0, privacy: 0, akm: 0, refused: 0, mfp: 0, intval: 0 };

impl Node {
    fn bss(&self) -> Bss {
        let ssid = String::from_utf8_lossy(&self.ssid[..(self.ssid_len as usize).min(32)]).into_owned();
        let has = |bit: u8| self.rsn & bit != 0;
        let other = if has(2 | 4) { "" } else if has(8) { "WPA2-EAP" } else if has(16) { "other" } else if has(1) { "WPA" } else { "" };
        let sec = Rsn { psk: has(2), sae: has(4), eap: has(8), ..Rsn::default() };
        Bss { bssid: self.bssid, ssid, channel: self.channel, rssi: self.dbm, rsn: has(2 | 4), other, privacy: self.privacy != 0, seen: net::now_ms(), beacon_int: self.intval, sec, ie: Vec::new(), rsnx: Vec::new() }
    }
}

impl Station for Bsd {
    fn state(&self) -> Seen {
        let mut n = NO_NODE;
        let st = match unsafe { freetnu_wlan_state(self.fi, &mut n) } { 1 => State::Scan, 2 => State::Auth, 3 => State::Assoc, 4 => State::Run, 5 => State::Handshake, _ => State::Init };
        let akm = match n.akm { 4 => Akm::Sae, 6 => Akm::Psk256, 2 => Akm::Psk, _ => Akm::Open };
        Seen { state: st, bss: if n.intval != 0 { Some(n.bss()) } else { None }, akm, refused: n.refused as u32, wpa3: n.mfp != 0 }
    }
    fn nodes(&self) -> Vec<Bss> {
        let mut v = alloc::vec![NO_NODE; 128];
        let k = unsafe { freetnu_wlan_nodes(self.fi, v.as_mut_ptr(), v.len() as c_int) };
        v[..k.clamp(0, 128) as usize].iter().map(|n| n.bss()).collect()
    }
    fn join(&mut self, ssid: &str, psk: Option<&[u8; 32]>, pass: Option<&str>) {
        let null = core::ptr::null();
        let pass = pass.unwrap_or("");
        let pt = if pass.is_empty() { None } else { net::wlan::sae::pt(pass.as_bytes(), ssid.as_bytes()) };
        unsafe { freetnu_wlan_join(self.fi, ssid.as_ptr(), ssid.len(), psk.map_or(null, |p| p.as_ptr()), pt.as_ref().map_or(null, |p| p.as_ptr()), pass.as_ptr(), pass.len()) }
    }
    fn leave(&mut self) { unsafe { freetnu_wlan_leave(self.fi) } }
    fn counters(&self) -> String {
        let mut s = String::new();
        let (mut i, mut name, mut v) = (0, core::ptr::null(), 0u32);
        while unsafe { freetnu_wlan_count(self.fi, i, &mut name, &mut v) } == 0 {
            if v != 0 { s.push_str(&alloc::format!("{}{} {}", if s.is_empty() { "" } else { ", " }, crate::compat::bsd::cstr(name), v)); }
            i += 1;
        }
        s
    }
    fn scan(&mut self) -> i64 { -(unsafe { freetnu_wlan_scan(self.fi) } as i64) }
}

impl NetDriver for Bsd {
    fn transmit(&mut self, frame: &[u8]) -> bool { unsafe { freetnu_if_transmit(self.fi, frame.as_ptr(), frame.len()) == 0 } }
    fn receive(&mut self) -> Option<Vec<u8>> { None }
    fn link_up(&self) -> bool { unsafe { freetnu_if_state(self.fi, LINK) == 1 } }
    fn station(&mut self) -> Option<&mut dyn Station> { if self.wlan { Some(self) } else { None } }
    fn poll_link(&mut self) {
        let l = self.link_up();
        if l != self.link {
            self.link = l;
            if l { crate::klog!("{}: link up, {} Mbit/s", self.name, self.speed_mbps()); } else { crate::klog!("{}: link down", self.name); }
        }
    }
    fn speed_mbps(&self) -> u32 { unsafe { freetnu_if_state(self.fi, MBPS).max(0) as u32 } }
    fn describe(&self) -> String {
        let at = unsafe { freetnu_if_location(self.fi) };
        let mut b = [0u8; 80];
        let error = unsafe { freetnu_if_state(self.fi, ERROR) };
        let stopped = if self.wlan && error > 0 { alloc::format!(", stopped: {}", if error == 2 { String::from("its firmware is not installed") } else { alloc::format!("error {}", error) }) } else { String::new() };
        let n = unsafe { freetnu_if_describe(self.fi, b.as_mut_ptr(), b.len()) }.clamp(0, 79) as usize;
        let id = if at < 0 { String::new() } else { let id = crate::drivers::pci::read32((at >> 16) as u8, (at >> 8) as u8, at as u8, 0); alloc::format!(" {:04x}:{:04x} at {:02x}:{:02x}.{}", id & 0xffff, id >> 16, at >> 16, (at >> 8) & 255, at & 255) };
        alloc::format!("OpenBSD {}{}{}{}{}", self.name.trim_end_matches(|c: char| c.is_ascii_digit()), id, if n > 0 { ", " } else { "" }, String::from_utf8_lossy(&b[..n]), stopped)
    }
    fn pci(&self) -> Option<(u8, u8, u8)> { let at = unsafe { freetnu_if_location(self.fi) }; (at >= 0).then_some(((at >> 16) as u8, (at >> 8) as u8, at as u8)) }
    fn set_up(&mut self, up: bool) { unsafe { freetnu_if_request(self.fi, UP, up as c_long) } }
    fn set_promisc(&mut self, on: bool) { unsafe { freetnu_if_request(self.fi, PROMISC, on as c_long) } }
    fn set_mtu(&mut self, mtu: usize) -> bool {
        // OpenBSD's hard MTU counts the Ethernet header in some drivers: what
        // the driver refuses is logged, and the interface keeps its value
        if mtu as i64 > unsafe { freetnu_if_state(self.fi, HARDMTU) } as i64 { return false; }
        unsafe { freetnu_if_request(self.fi, MTU, mtu as c_long) }
        true
    }
}

/// ether_ifattach(): returns the interface's number in the stack.
#[no_mangle]
pub extern "C" fn freetnu_net_attach(fi: usize, name: *const c_char, mac: *const u8, mtu: u32, wlan: c_int) -> u32 {
    let mac: [u8; 6] = unsafe { core::ptr::read_unaligned(mac as *const [u8; 6]) };
    let own = String::from(crate::compat::bsd::cstr(name));
    let drv = Bsd { fi, name: own.clone(), link: false, wlan: wlan != 0 };
    let mut idx = 0;
    net::with(|n| {
        // a driver in Rust may have the name already (one em(4) of each)
        // every wireless interface is wlanN, as programs look for it
        let name = if wlan != 0 { n.unit_name("wlan") } else if n.ifs.iter().any(|i| i.name == own) { n.unit_name(own.trim_end_matches(|c: char| c.is_ascii_digit())) } else { own.clone() };
        let mut ifp = Ifnet::new(&name, mac, mtu as usize, 0, Box::new(drv));
        if wlan != 0 { ifp.kind = IfKind::Wlan; ifp.wlan = Some(Box::new(Vap::new())); }
        idx = n.attach(ifp);
        n.set_up(idx, true);
        crate::klog!("{}: {}ether {}", name, if wlan != 0 { alloc::format!("{}, wireless, ", own) } else { String::new() }, if mac == [0; 6] { String::from("address not known yet") } else { net::addr::fmt_mac(&mac) });
    });
    net::sysfs::sync();
    idx
}

/// if_setlladdr(): the driver learnt its address after it was attached.
#[no_mangle]
pub extern "C" fn freetnu_net_lladdr(idx: u32, mac: *const u8) {
    let mac: [u8; 6] = unsafe { core::ptr::read_unaligned(mac as *const [u8; 6]) };
    let changed = net::with(|n| n.set_mac(idx, mac));
    if changed { net::sysfs::sync(); }
}

#[no_mangle]
pub extern "C" fn freetnu_net_detach(idx: u32) {
    net::with(|n| { n.set_up(idx, false); n.ifs.retain(|i| i.index != idx); });
    net::sysfs::sync();
}

/// One received frame.
#[no_mangle]
pub extern "C" fn freetnu_net_input(idx: u32, p: *const u8, len: usize) {
    let f = unsafe { core::slice::from_raw_parts(p, len) };
    net::with(|n| {
        let Some(i) = n.ifs.iter_mut().find(|i| i.index == idx) else { return };
        i.stats.ipackets += 1;
        i.stats.ibytes += len as u64;
        if i.flags & net::iface::IFF_UP != 0 { net::ether::input(n, idx, f); }
    });
    crate::proc::tell(crate::proc::thing::NET);
}

/// The frames of one interrupt are in: what the stack sent to itself, and
/// whoever waits for a socket.
#[no_mangle]
pub extern "C" fn freetnu_net_poll() {
    net::with(|n| n.drain_loopback());
    crate::proc::device_event();
}
