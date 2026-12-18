//! Realtek RTL8111/8168/8169/8101 Gigabit Ethernet (if_re), the most common
//! onboard NIC on desktop boards.
use super::{bar, barrier, enable, map_mmio, r16, r32, r8, spin_ms, w16, w32, w8, Dma};
use crate::drivers::pci::PciDevice;
use crate::net::iface::NetDriver;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

const N: usize = 256;
const OWN: u32 = 1 << 31; const EOR: u32 = 1 << 30; const FS: u32 = 1 << 29; const LS: u32 = 1 << 28;

pub struct R8169 { mmio: u64, rx: Dma, tx: Dma, rxbuf: Vec<Dma>, txbuf: Vec<Dma>, rx_cur: usize, tx_cur: usize, link: bool, ver: u32 }

pub fn attach(d: &PciDevice) -> Option<([u8; 6], Box<dyn NetDriver>)> {
    enable(d);
    // MMIO BAR: BAR2 on 8168/8111, BAR1 on 8169
    let (mut base, mut io) = bar(d, 2);
    if io || base == 0 { let b = bar(d, 1); base = b.0; io = b.1; }
    if io || base == 0 { return None; }
    let m = map_mmio(base, 0x1000);
    let ver;
    unsafe {
        ver = r32(m + 0x40) & 0x7CF0_0000;
        w8(m + 0x37, 0x10); // reset
        for _ in 0..100_000 { if r8(m + 0x37) & 0x10 == 0 { break; } }
    }
    spin_ms(1);
    let mut mac = [0u8; 6];
    for i in 0..6 { mac[i] = unsafe { r8(m + i as u64) }; }
    let rx = Dma::new(N * 16)?;
    let tx = Dma::new(N * 16)?;
    let mut rxbuf = Vec::new();
    let mut txbuf = Vec::new();
    for i in 0..N {
        let b = Dma::new(2048)?;
        unsafe {
            *rx.at::<u32>(i * 16) = OWN | if i == N - 1 { EOR } else { 0 } | 2047;
            *rx.at::<u32>(i * 16 + 4) = 0;
            *rx.at::<u64>(i * 16 + 8) = b.phys;
        }
        rxbuf.push(b);
        let t = Dma::new(2048)?;
        unsafe { *tx.at::<u32>(i * 16) = if i == N - 1 { EOR } else { 0 }; *tx.at::<u64>(i * 16 + 8) = t.phys; }
        txbuf.push(t);
    }
    unsafe {
        w8(m + 0x50, 0xC0); // unlock config registers
        w16(m + 0xE0, r16(m + 0xE0) | (1 << 3) | (1 << 5)); // PCI DAC + RX checksum offload off-path
        w16(m + 0xDA, 0x1FFF); // RxMaxSize
        w8(m + 0xEC, 0x3B); // MaxTxPacketSize
        w32(m + 0x20, tx.phys as u32); w32(m + 0x24, (tx.phys >> 32) as u32);
        w32(m + 0xE4, rx.phys as u32); w32(m + 0xE8, (rx.phys >> 32) as u32);
        w8(m + 0x37, 0x0C); // RE | TE
        w32(m + 0x40, 0x0300_0700); // TxConfig: IFG, unlimited DMA burst
        w32(m + 0x44, 0x0000_E70E); // RxConfig: no threshold, unlimited burst, AB|AM|APM
        w32(m + 0x08, 0xFFFF_FFFF); w32(m + 0x0C, 0xFFFF_FFFF); // MAR: all multicast
        w16(m + 0x3C, 0); // IMR: polled
        w8(m + 0x50, 0x00);
    }
    Some((mac, Box::new(R8169 { mmio: m, rx, tx, rxbuf, txbuf, rx_cur: 0, tx_cur: 0, link: false, ver })))
}

impl NetDriver for R8169 {
    fn transmit(&mut self, frame: &[u8]) -> bool {
        if frame.len() > 1518 { return false; }
        let i = self.tx_cur;
        let o = unsafe { core::ptr::read_volatile(self.tx.at::<u32>(i * 16)) };
        if o & OWN != 0 { return false; }
        let len = frame.len().max(60);
        let b = self.txbuf[i].slice_mut(0, len);
        b[..frame.len()].copy_from_slice(frame);
        for x in &mut b[frame.len()..] { *x = 0; }
        unsafe {
            *self.tx.at::<u32>(i * 16 + 4) = 0;
            barrier();
            core::ptr::write_volatile(self.tx.at::<u32>(i * 16), OWN | FS | LS | if i == N - 1 { EOR } else { 0 } | len as u32);
            barrier();
            w8(self.mmio + 0x38, 0x40); // TPPoll: normal priority queue
        }
        self.tx_cur = (i + 1) % N;
        true
    }
    fn receive(&mut self) -> Option<Vec<u8>> {
        loop {
            let i = self.rx_cur;
            let o = unsafe { core::ptr::read_volatile(self.rx.at::<u32>(i * 16)) };
            if o & OWN != 0 { return None; }
            barrier();
            let len = (o & 0x3FFF) as usize;
            let good = o & FS != 0 && o & LS != 0 && o & (1 << 21) == 0 && len > 4 && len <= 2048;
            let pkt = if good { Some(self.rxbuf[i].slice(0, len - 4).to_vec()) } else { None };
            unsafe { core::ptr::write_volatile(self.rx.at::<u32>(i * 16), OWN | if i == N - 1 { EOR } else { 0 } | 2047); }
            self.rx_cur = (i + 1) % N;
            if pkt.is_some() { return pkt; }
        }
    }
    fn link_up(&self) -> bool { unsafe { r8(self.mmio + 0x6C) & 2 != 0 } }
    fn poll_link(&mut self) {
        let l = self.link_up();
        if l != self.link { self.link = l; crate::klog!("re: link {}", if l { "up" } else { "down" }); }
    }
    fn speed_mbps(&self) -> u32 { let s = unsafe { r8(self.mmio + 0x6C) }; if s & 0x10 != 0 { 1000 } else if s & 8 != 0 { 100 } else { 10 } }
    fn describe(&self) -> String { alloc::format!("RealTek 8168/8111 PCIe Gigabit Ethernet (hwver {:08x})", self.ver) }
}
