//! Realtek RTL8139 Fast Ethernet (if_rl).
use super::{bar, enable, spin_ms, Dma};
use crate::arch::cpu::{inb, inl, inw, outb, outl, outw};
use crate::drivers::pci::PciDevice;
use crate::net::iface::NetDriver;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

const RXLEN: usize = 8192;

pub struct Rtl8139 { io: u16, rx: Dma, tx: Vec<Dma>, tx_cur: usize, rx_off: usize }

pub fn attach(d: &PciDevice) -> Option<([u8; 6], Box<dyn NetDriver>)> {
    enable(d);
    let (base, isio) = bar(d, 0);
    if !isio { return None; }
    let io = base as u16;
    unsafe {
        outb(io + 0x52, 0); // power on
        outb(io + 0x37, 0x10); // reset
        for _ in 0..100_000 { if inb(io + 0x37) & 0x10 == 0 { break; } }
    }
    spin_ms(1);
    let rx = Dma::new(RXLEN + 16 + 1536)?;
    let mut tx = Vec::new();
    for _ in 0..4 { tx.push(Dma::new(2048)?); }
    let mut mac = [0u8; 6];
    unsafe {
        for i in 0..6 { mac[i] = inb(io + i as u16); }
        outl(io + 0x30, rx.phys as u32);
        outw(io + 0x3C, 0); // IMR: polled
        outl(io + 0x44, 0x2 | 0x4 | 0x8 | 0x80 | (7 << 8)); // APM AM AB WRAP, unlimited DMA burst, 8K ring
        outl(io + 0x40, 0x0300_0700);
        outl(io + 0x08, 0xFFFF_FFFF); outl(io + 0x0C, 0xFFFF_FFFF); // MAR: all multicast
        outb(io + 0x37, 0x0C); // RE | TE
    }
    Some((mac, Box::new(Rtl8139 { io, rx, tx, tx_cur: 0, rx_off: 0 })))
}

impl NetDriver for Rtl8139 {
    fn transmit(&mut self, frame: &[u8]) -> bool {
        if frame.len() > 1792 { return false; }
        let i = self.tx_cur;
        let tsd = self.io + 0x10 + i as u16 * 4;
        let st = unsafe { inl(tsd) };
        if st & (1 << 13) == 0 && st & 0x1FFF != 0 { return false; } // still owned by the NIC
        let len = frame.len().max(60);
        let b = self.tx[i].slice_mut(0, len);
        b[..frame.len()].copy_from_slice(frame);
        for x in &mut b[frame.len()..] { *x = 0; }
        unsafe {
            outl(self.io + 0x20 + i as u16 * 4, self.tx[i].phys as u32);
            outl(tsd, len as u32);
        }
        self.tx_cur = (i + 1) % 4;
        true
    }
    fn receive(&mut self) -> Option<Vec<u8>> {
        if unsafe { inb(self.io + 0x37) } & 1 != 0 { return None; } // BUFE
        let off = self.rx_off;
        let hdr = self.rx.slice(off, 4);
        let status = u16::from_le_bytes([hdr[0], hdr[1]]);
        let len = u16::from_le_bytes([hdr[2], hdr[3]]) as usize;
        let ok = status & 1 != 0 && len >= 18 && len <= 1600;
        let pkt = if ok { Some(self.rx.slice(off + 4, len - 4).to_vec()) } else { None };
        if !ok && len > 1600 {
            // ring corrupted: reset receiver
            unsafe { outb(self.io + 0x37, 0x04); outb(self.io + 0x37, 0x0C); }
            self.rx_off = 0;
            return None;
        }
        self.rx_off = (off + len + 4 + 3) & !3;
        if self.rx_off >= RXLEN { self.rx_off -= RXLEN; }
        unsafe { outw(self.io + 0x38, (self.rx_off as u16).wrapping_sub(16)); }
        pkt
    }
    fn link_up(&self) -> bool { unsafe { inb(self.io + 0x58) & 4 == 0 } }
    fn speed_mbps(&self) -> u32 { if unsafe { inb(self.io + 0x58) } & 8 != 0 { 10 } else { 100 } }
    fn describe(&self) -> String { String::from("RealTek 8139 10/100BaseTX") }
}
