//! virtio-net (FreeBSD's if_vtnet): the paravirtual network card, on the
//! modern and the legacy transport. Polled from the stack's timer tick like
//! the other cards. No checksum or segmentation offload is negotiated, so
//! every frame in either direction is a complete Ethernet frame with its
//! checksums in place, behind an all-zero virtio_net_hdr.
use super::{addr, Device, Seg, Virtq, F_ANY_LAYOUT, F_VERSION_1};
use crate::drivers::net::Dma;
use crate::drivers::pci::PciDevice;
use crate::net::iface::NetDriver;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

// feature bits (5.1.3)
const F_MTU: u64 = 1 << 3;
const F_MAC: u64 = 1 << 5;
const F_MRG_RXBUF: u64 = 1 << 15;
const F_STATUS: u64 = 1 << 16;
const F_SPEED_DUPLEX: u64 = 1 << 63;
const WANT: u64 = F_MTU | F_MAC | F_MRG_RXBUF | F_STATUS | F_SPEED_DUPLEX | F_ANY_LAYOUT;

/// Buffers of half a page each.
const BUF: usize = 2048;
/// Receive buffers kept with the device, transmit buffers in flight.
const NBUF: usize = 256;
/// The largest frame handed to the stack when the device spreads one over
/// several buffers: a 9000-byte jumbo frame. A single buffer's worth (the
/// normal case) always passes.
const FRAME_MAX: usize = 9018;

pub struct VirtioNet {
    dev: Device,
    rx: Virtq,
    tx: Virtq,
    rxbuf: Vec<Dma>,
    txbuf: Vec<Dma>,
    txfree: Vec<u32>,
    /// virtio_net_hdr is 12 bytes with num_buffers (1.x, or mergeable
    /// buffers), else 10
    hdr: usize,
    /// receive buffer size given to the device
    rxlen: usize,
    /// legacy device without ANY_LAYOUT: the header has its own descriptor
    split: bool,
    mrg: bool,
    link: bool,
    link_checked: u64,
    speed: u32,
    /// receive buffers went back to the device since the last kick
    posted: bool,
    rx_bad: u64,
}

pub fn attach(d: &PciDevice) -> Option<([u8; 6], Box<dyn NetDriver>, usize)> {
    match setup(d) {
        Ok(r) => Some(r),
        Err(e) => { crate::klog!("vtnet {}: {}", addr(d), e); None }
    }
}

/// What `setup` works out before the device goes live.
struct Plan { mac: [u8; 6], mtu: usize, speed: u32, mrg: bool, hdr: usize, split: bool, rxlen: usize, rx: Virtq, tx: Virtq, rxbuf: Vec<Dma>, txbuf: Vec<Dma> }

/// Configuration, queues and buffers, after the features are settled.
fn plan(dev: &mut Device) -> Result<Plan, &'static str> {
    let short = "the device configuration is too short";
    let mut mac = [0u8; 6];
    if dev.has(F_MAC) {
        if !dev.cfg_read(0, &mut mac) { return Err(short); }
    } else {
        // no address from the host: a locally administered one of our own
        crate::fs::file::random_bytes(&mut mac);
        mac[0] = (mac[0] & 0xFE) | 0x02;
    }
    // the host's MTU (a cloud's overlay network is often below 1500); our
    // buffers are sized for 1500 at most
    let mtu = if dev.has(F_MTU) { (dev.cfg16(10).ok_or(short)? as usize).clamp(68, 1500) } else { 1500 };
    let speed = if dev.has(F_SPEED_DUPLEX) { dev.cfg32(12).filter(|s| (1..=1_000_000).contains(s)) } else { None }.unwrap_or(10_000);
    let mrg = dev.has(F_MRG_RXBUF);
    let hdr = if mrg || dev.has(F_VERSION_1) { 12 } else { 10 };
    let split = !dev.modern() && !dev.has(F_ANY_LAYOUT);
    // one buffer must take a whole frame unless the device may merge
    // several; `vtnet_rxbuf=N` on the kernel command line shrinks them, to
    // exercise that path
    let rxlen = match crate::cmdline_arg("vtnet_rxbuf").and_then(|v| v.parse::<usize>().ok()) { Some(n) if mrg => n.clamp(64, BUF), _ => BUF };
    let rx = dev.queue(0, NBUF as u16)?;
    let tx = dev.queue(1, NBUF as u16)?;
    let per = if split { 2 } else { 1 };
    let mut rxbuf = Vec::new();
    for _ in 0..(rx.size() as usize / per).min(NBUF) { rxbuf.push(Dma::new(BUF).ok_or("out of memory")?); }
    let mut txbuf = Vec::new();
    for _ in 0..(tx.size() as usize / per).min(NBUF) { txbuf.push(Dma::new(BUF).ok_or("out of memory")?); }
    if rxbuf.is_empty() || txbuf.is_empty() { return Err("the queues are too small"); }
    Ok(Plan { mac, mtu, speed, mrg, hdr, split, rxlen, rx, tx, rxbuf, txbuf })
}

fn setup(d: &PciDevice) -> Result<([u8; 6], Box<dyn NetDriver>, usize), &'static str> {
    let mut dev = Device::open(d)?;
    dev.negotiate(WANT, 0)?;
    let p = match plan(&mut dev) { Ok(p) => p, Err(e) => { dev.fail(); return Err(e); } };
    let (mac, mtu) = (p.mac, p.mtu);
    let txfree = (0..p.txbuf.len() as u32).rev().collect();
    let mut n = VirtioNet { dev, rx: p.rx, tx: p.tx, rxbuf: p.rxbuf, txbuf: p.txbuf, txfree, hdr: p.hdr, rxlen: p.rxlen, split: p.split, mrg: p.mrg,
        link: true, link_checked: 0, speed: p.speed, posted: false, rx_bad: 0 };
    // buffers may be queued before DRIVER_OK, the first kick only after it (3.1.1)
    for i in 0..n.rxbuf.len() { n.post_rx(i as u32); }
    n.dev.driver_ok();
    n.rx.kick();
    n.posted = false;
    n.read_link();
    crate::klog!("vtnet {}: {}, queues of {}/{}{}{}{}", addr(d), n.dev.transport(), n.rx.size(), n.tx.size(), if n.mrg { ", mergeable receive buffers" } else { "" },
        if n.split { ", header in its own descriptor" } else { "" },
        if mtu != 1500 { alloc::format!(", MTU {}", mtu) } else { String::new() } + &if n.rxlen != BUF { alloc::format!(", receive buffers of {} bytes", n.rxlen) } else { String::new() });
    Ok((mac, Box::new(n), mtu))
}

impl VirtioNet {
    /// Give receive buffer `i` (back) to the device.
    fn post_rx(&mut self, i: u32) {
        let phys = self.rxbuf[i as usize].phys;
        let ok = if self.split {
            self.rx.add(&[Seg::inp(phys, self.hdr), Seg::inp(phys + self.hdr as u64, self.rxlen - self.hdr)], i)
        } else {
            self.rx.add(&[Seg::inp(phys, self.rxlen)], i)
        };
        self.posted = true;
        // cannot fail while the queue works: there are never more buffers than descriptors
        if ok.is_none() && !self.rx.broken() { crate::klog!("vtnet {}: a receive buffer did not fit the queue", addr(&self.dev.pci)); }
    }

    /// The link bit of the configuration; without VIRTIO_NET_F_STATUS the
    /// link is always up (5.1.4.2).
    fn read_link(&mut self) {
        if self.dev.has(F_STATUS) { if let Some(s) = self.dev.cfg16(6) { self.link = s & 1 != 0; } }
    }

    /// One frame from the used ring; Err when what the device returned is
    /// not a frame (the buffers go back to it either way).
    fn frame(&mut self) -> Option<Result<Vec<u8>, ()>> {
        let (i, len) = self.rx.pop()?;
        let len = len as usize;
        if len < self.hdr || self.rx.overclaimed() { self.post_rx(i); return Some(Err(())); }
        let b = &self.rxbuf[i as usize];
        let more = if self.mrg { u16::from_le_bytes([b.slice(10, 2)[0], b.slice(10, 2)[1]]) as usize } else { 1 };
        let mut f = b.slice(self.hdr, len - self.hdr).to_vec();
        self.post_rx(i);
        let mut ok = more >= 1;
        // the rest of a frame the device spread over several buffers: no
        // header in those, and they are all in the used ring already (5.1.6.4)
        for _ in 1..more {
            let Some((i, len)) = self.rx.pop() else { ok = false; break };
            let len = len as usize;
            if len == 0 || self.rx.overclaimed() || f.len() + len > FRAME_MAX { ok = false; } else if ok { f.extend_from_slice(self.rxbuf[i as usize].slice(0, len)); }
            self.post_rx(i);
        }
        Some(if ok { Ok(f) } else { Err(()) })
    }
}

impl NetDriver for VirtioNet {
    fn resume(&mut self) {
        let r = self.dev.restart().and_then(|_| self.dev.negotiate(WANT, 0)).and_then(|_| self.dev.program(&mut self.rx)).and_then(|_| self.dev.program(&mut self.tx));
        if let Err(e) = r { crate::klog!("vtnet {}: {}", addr(&self.dev.pci), e); self.dev.fail(); return; }
        self.txfree = (0..self.txbuf.len() as u32).rev().collect();
        for i in 0..self.rxbuf.len() { self.post_rx(i as u32); }
        self.dev.driver_ok();
        self.rx.kick();
        self.posted = false;
        self.read_link();
    }
    fn pci(&self) -> Option<(u8, u8, u8)> { Some((self.dev.pci.bus, self.dev.pci.dev, self.dev.pci.func)) }
    fn transmit(&mut self, frame: &[u8]) -> bool {
        while let Some((i, _)) = self.tx.pop() { self.txfree.push(i); }
        if frame.is_empty() || self.hdr + frame.len() > BUF { return false; }
        let Some(i) = self.txfree.pop() else { return false };
        let (hdr, phys) = (self.hdr, self.txbuf[i as usize].phys);
        let s = self.txbuf[i as usize].slice_mut(0, hdr + frame.len());
        // no offload: flags 0, GSO none; num_buffers is 0 on transmit
        s[..hdr].fill(0);
        s[hdr..].copy_from_slice(frame);
        let ok = if self.split {
            self.tx.add(&[Seg::out(phys, hdr), Seg::out(phys + hdr as u64, frame.len())], i)
        } else {
            self.tx.add(&[Seg::out(phys, hdr + frame.len())], i)
        };
        if ok.is_none() { self.txfree.push(i); return false; }
        self.tx.kick();
        true
    }
    fn receive(&mut self) -> Option<Vec<u8>> {
        let mut got = None;
        // skip what is not a frame, but never loop on a device that returns only that
        for _ in 0..32 {
            match self.frame() {
                Some(Ok(f)) => { got = Some(f); break; }
                Some(Err(())) => {
                    if self.rx_bad == 0 { crate::klog!("vtnet {}: the host sent something that is not a frame (dropped; counted from now on)", addr(&self.dev.pci)); }
                    self.rx_bad += 1;
                }
                None => break,
            }
        }
        if self.posted { self.posted = false; self.rx.kick(); }
        got
    }
    fn link_up(&self) -> bool { self.link }
    fn poll_link(&mut self) {
        // called every tick; a configuration read leaves the guest, so ten a second
        let now = crate::arch::pit::uptime_ms();
        if now.wrapping_sub(self.link_checked) < 100 { return; }
        self.link_checked = now;
        let was = self.link;
        self.read_link();
        if self.link != was { crate::klog!("vtnet {}: link {}", addr(&self.dev.pci), if self.link { "up" } else { "down" }); }
    }
    fn speed_mbps(&self) -> u32 { self.speed }
    fn describe(&self) -> String { String::from("VirtIO Networking Adapter") }
}
