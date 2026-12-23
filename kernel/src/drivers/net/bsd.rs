//! Network cards run by OpenBSD's drivers (kernel/compat/bsd), as interfaces
//! of this kernel's stack. The C half is compat/bsd/freetnu/if_freetnu.c.
//!
//! Received frames come from the C side's softnet thread and go straight
//! into the stack; the poll of the timer tick finds nothing here.
use crate::net::{self, iface::{Ifnet, NetDriver}};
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

extern "C" {
    fn freetnu_if_transmit(fi: usize, frame: *const u8, len: usize) -> c_int;
    fn freetnu_if_request(fi: usize, what: c_int, value: c_long);
    fn freetnu_if_state(fi: usize, what: c_int) -> c_int;
    fn freetnu_if_describe(fi: usize, buf: *mut u8, len: usize) -> c_int;
    fn freetnu_if_location(fi: usize) -> c_int;
}

/// `fi`: a struct freetnu_if, which the C side never frees.
struct Bsd { fi: usize, name: String, link: bool }

impl NetDriver for Bsd {
    fn transmit(&mut self, frame: &[u8]) -> bool { unsafe { freetnu_if_transmit(self.fi, frame.as_ptr(), frame.len()) == 0 } }
    fn receive(&mut self) -> Option<Vec<u8>> { None }
    fn link_up(&self) -> bool { unsafe { freetnu_if_state(self.fi, LINK) == 1 } }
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
        let n = unsafe { freetnu_if_describe(self.fi, b.as_mut_ptr(), b.len()) }.clamp(0, 79) as usize;
        let id = if at < 0 { String::new() } else { let id = crate::drivers::pci::read32((at >> 16) as u8, (at >> 8) as u8, at as u8, 0); alloc::format!(" {:04x}:{:04x} at {:02x}:{:02x}.{}", id & 0xffff, id >> 16, at >> 16, (at >> 8) & 255, at & 255) };
        alloc::format!("OpenBSD {}{}{}{}", self.name.trim_end_matches(|c: char| c.is_ascii_digit()), id, if n > 0 { ", " } else { "" }, String::from_utf8_lossy(&b[..n]))
    }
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
pub extern "C" fn freetnu_net_attach(fi: usize, name: *const c_char, mac: *const u8, mtu: u32) -> u32 {
    let mac: [u8; 6] = unsafe { core::ptr::read_unaligned(mac as *const [u8; 6]) };
    let own = String::from(crate::compat::bsd::cstr(name));
    let drv = Bsd { fi, name: own.clone(), link: false };
    let mut idx = 0;
    net::with(|n| {
        // a driver in Rust may have the name already (one em(4) of each)
        let name = if n.ifs.iter().any(|i| i.name == own) { n.unit_name(own.trim_end_matches(|c: char| c.is_ascii_digit())) } else { own.clone() };
        idx = n.attach(Ifnet::new(&name, mac, mtu as usize, 0, Box::new(drv)));
        n.set_up(idx, true);
        crate::klog!("{}: ether {}", name, net::addr::fmt_mac(&mac));
    });
    idx
}

#[no_mangle]
pub extern "C" fn freetnu_net_detach(idx: u32) {
    net::with(|n| { n.set_up(idx, false); n.ifs.retain(|i| i.index != idx); });
}

/// One received frame.
#[no_mangle]
pub extern "C" fn freetnu_net_input(idx: u32, p: *const u8, len: usize) {
    let f = unsafe { core::slice::from_raw_parts(p, len) };
    net::with(|n| {
        let Some(i) = n.ifs.iter_mut().find(|i| i.index == idx) else { return };
        i.stats.ipackets += 1;
        i.stats.ibytes += len as u64;
        if i.flags & net::iface::IFF_UP != 0 { n.input(idx, f); }
    });
}

/// The frames of one interrupt are in: what the stack sent to itself, and
/// whoever waits for a socket.
#[no_mangle]
pub extern "C" fn freetnu_net_poll() {
    net::with(|n| n.drain_loopback());
    crate::proc::event();
}
