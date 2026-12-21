//! Intel PRO/1000 (if_em): 8254x and 8257x/I21x (e1000e) with legacy
//! descriptors. Covers QEMU's default NIC and many desktop boards.
use super::{bar, barrier, enable, map_mmio, r32, spin_ms, w32, Dma};
use crate::drivers::pci::PciDevice;
use crate::net::iface::NetDriver;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

const CTRL: u64 = 0x0; const STATUS: u64 = 0x8; const EERD: u64 = 0x14; const IMC: u64 = 0xD8; const IMS: u64 = 0xD0;
const RCTL: u64 = 0x100; const TCTL: u64 = 0x400; const TIPG: u64 = 0x410;
const RDBAL: u64 = 0x2800; const RDBAH: u64 = 0x2804; const RDLEN: u64 = 0x2808; const RDH: u64 = 0x2810; const RDT: u64 = 0x2818;
const TDBAL: u64 = 0x3800; const TDBAH: u64 = 0x3804; const TDLEN: u64 = 0x3808; const TDH: u64 = 0x3810; const TDT: u64 = 0x3818;
const MTA: u64 = 0x5200; const RAL: u64 = 0x5400; const RAH: u64 = 0x5404;
const N: usize = 256;
const BUF: usize = 2048;

pub fn supported(id: u16) -> bool {
    matches!(id, 0x100E | 0x100F | 0x1004 | 0x1010 | 0x1011 | 0x1012 | 0x1015 | 0x1017 | 0x101E | 0x1026 | 0x1027 | 0x1028 | 0x1075 | 0x1076 | 0x1079 | 0x107C
        | 0x105E | 0x105F | 0x10A4 | 0x10D3 | 0x10F6 | 0x150C | 0x1502 | 0x1503 | 0x153A | 0x153B | 0x155A | 0x1559 | 0x15A0 | 0x15A1 | 0x15A2 | 0x15A3
        | 0x156F | 0x1570 | 0x15B7 | 0x15B8 | 0x15B9 | 0x15D6 | 0x15D7 | 0x15D8 | 0x15E3 | 0x15BB | 0x15BC | 0x15BD | 0x15BE | 0x0D4E | 0x0D4F | 0x0D4C
        | 0x0D4D | 0x15FB | 0x15FC | 0x1A1E | 0x1A1F | 0x1533 | 0x1539 | 0x157B | 0x157C | 0x10C9 | 0x10E6 | 0x10E7 | 0x10E8 | 0x1521)
}

pub struct E1000 { mmio: u64, rx: Dma, tx: Dma, rxbuf: Vec<Dma>, txbuf: Vec<Dma>, rx_cur: usize, tx_cur: usize, id: u16, link: bool }

impl E1000 {
    fn r(&self, reg: u64) -> u32 { unsafe { r32(self.mmio + reg) } }
    fn w(&self, reg: u64, v: u32) { unsafe { w32(self.mmio + reg, v) } }
}

fn eeprom(mmio: u64, addr: u8, newstyle: bool) -> Option<u16> {
    unsafe {
        let (shift, done) = if newstyle { (2, 1 << 1) } else { (8, 1 << 4) };
        w32(mmio + EERD, 1 | (addr as u32) << shift);
        for _ in 0..100_000 {
            let v = r32(mmio + EERD);
            if v & done != 0 { return Some((v >> 16) as u16); }
        }
        None
    }
}

/// MSI handler: reading ICR acknowledges, then the stack takes the frames.
fn irq(mmio: usize) {
    let _ = unsafe { r32(mmio as u64 + 0xC0) };
    crate::net::poll();
}

pub fn attach(d: &PciDevice) -> Option<([u8; 6], Box<dyn NetDriver>)> {
    enable(d);
    let (base, io) = bar(d, 0);
    if io || base == 0 { return None; }
    let mmio = map_mmio(base, 0x20000);
    let newstyle = !matches!(d.device, 0x100E | 0x100F | 0x1004 | 0x1010..=0x1012 | 0x1015..=0x1017 | 0x101E | 0x1026..=0x1028 | 0x1075..=0x107C);
    unsafe {
        w32(mmio + IMC, 0xFFFF_FFFF);
        w32(mmio + CTRL, r32(mmio + CTRL) | (1 << 26)); // RST
        spin_ms(10);
        for _ in 0..100_000 { if r32(mmio + CTRL) & (1 << 26) == 0 { break; } }
        w32(mmio + IMC, 0xFFFF_FFFF);
        let ctrl = r32(mmio + CTRL);
        w32(mmio + CTRL, (ctrl | (1 << 6) | (1 << 5)) & !((1 << 3) | (1 << 31) | (1 << 7) | (1 << 30)));
    }
    let mut mac = [0u8; 6];
    unsafe {
        let lo = r32(mmio + RAL);
        let hi = r32(mmio + RAH);
        if lo != 0 && lo != 0xFFFF_FFFF {
            mac[..4].copy_from_slice(&lo.to_le_bytes());
            mac[4..].copy_from_slice(&(hi as u16).to_le_bytes());
        } else {
            for i in 0..3 {
                let w = eeprom(mmio, i, newstyle)?;
                mac[i as usize * 2] = w as u8; mac[i as usize * 2 + 1] = (w >> 8) as u8;
            }
            w32(mmio + RAL, u32::from_le_bytes([mac[0], mac[1], mac[2], mac[3]]));
            w32(mmio + RAH, u16::from_le_bytes([mac[4], mac[5]]) as u32 | (1 << 31));
        }
        for i in 0..128 { w32(mmio + MTA + i * 4, 0); }
    }
    let rx = Dma::new(N * 16)?;
    let tx = Dma::new(N * 16)?;
    let mut rxbuf = Vec::new();
    let mut txbuf = Vec::new();
    for i in 0..N {
        let b = if i % 2 == 0 { Dma::new(4096)? } else { let p = &rxbuf[i - 1] as &Dma; Dma { phys: p.phys + 2048, virt: unsafe { p.virt.add(2048) }, len: 2048 } };
        unsafe { *rx.at::<u64>(i * 16) = b.phys; }
        rxbuf.push(b);
    }
    for i in 0..N {
        let b = if i % 2 == 0 { Dma::new(4096)? } else { let p = &txbuf[i - 1] as &Dma; Dma { phys: p.phys + 2048, virt: unsafe { p.virt.add(2048) }, len: 2048 } };
        unsafe { *tx.at::<u64>(i * 16) = b.phys; *tx.at::<u8>(i * 16 + 12) = 1; } // DD: free
        txbuf.push(b);
    }
    let e = E1000 { mmio, rx, tx, rxbuf, txbuf, rx_cur: 0, tx_cur: 0, id: d.device, link: false };
    e.w(RDBAL, e.rx.phys as u32); e.w(RDBAH, (e.rx.phys >> 32) as u32); e.w(RDLEN, (N * 16) as u32);
    e.w(RDH, 0); e.w(RDT, (N - 1) as u32);
    // EN | UPE=0 | MPE (all multicast, for IPv6 ND) | BAM | BSIZE=2048 | SECRC
    e.w(RCTL, (1 << 1) | (1 << 4) | (1 << 15) | (1 << 26));
    e.w(TDBAL, e.tx.phys as u32); e.w(TDBAH, (e.tx.phys >> 32) as u32); e.w(TDLEN, (N * 16) as u32);
    e.w(TDH, 0); e.w(TDT, 0);
    e.w(TCTL, (1 << 1) | (1 << 3) | (0x10 << 4) | (0x40 << 12) | (1 << 24));
    e.w(TIPG, 0x0060_200A);
    let _ = BUF;
    // receive interrupts through MSI where the chip has it (82571 and later)
    if crate::drivers::irq::request_msi(d, "e1000", irq, mmio as usize).is_some() {
        e.w(0xC4, 1000);                       // ITR: at most ~4000 interrupts/s
        e.w(IMS, (1 << 2) | (1 << 6) | (1 << 7)); // LSC, RXO, RXT0
    }
    Some((mac, Box::new(e)))
}

impl NetDriver for E1000 {
    fn transmit(&mut self, frame: &[u8]) -> bool {
        if frame.len() > 1518 { return false; }
        let i = self.tx_cur;
        let st = unsafe { core::ptr::read_volatile(self.tx.at::<u8>(i * 16 + 12)) };
        if st & 1 == 0 { return false; } // ring full
        let len = frame.len().max(60);
        let b = self.txbuf[i].slice_mut(0, len);
        b[..frame.len()].copy_from_slice(frame);
        for x in &mut b[frame.len()..] { *x = 0; }
        unsafe {
            *self.tx.at::<u16>(i * 16 + 8) = len as u16;
            *self.tx.at::<u8>(i * 16 + 11) = 1 | 2 | 8; // EOP | IFCS | RS
            core::ptr::write_volatile(self.tx.at::<u8>(i * 16 + 12), 0);
        }
        barrier();
        self.tx_cur = (i + 1) % N;
        self.w(TDT, self.tx_cur as u32);
        true
    }
    fn receive(&mut self) -> Option<Vec<u8>> {
        loop {
            let i = self.rx_cur;
            let st = unsafe { core::ptr::read_volatile(self.rx.at::<u8>(i * 16 + 12)) };
            if st & 1 == 0 { return None; }
            barrier();
            let len = unsafe { *self.rx.at::<u16>(i * 16 + 8) } as usize;
            let err = unsafe { *self.rx.at::<u8>(i * 16 + 13) };
            let pkt = if st & 2 != 0 && err == 0 && len >= 14 && len <= 2048 { Some(self.rxbuf[i].slice(0, len).to_vec()) } else { None };
            unsafe { core::ptr::write_volatile(self.rx.at::<u8>(i * 16 + 12), 0); }
            self.w(RDT, i as u32);
            self.rx_cur = (i + 1) % N;
            if pkt.is_some() { return pkt; }
        }
    }
    fn link_up(&self) -> bool { self.r(STATUS) & 2 != 0 }
    fn poll_link(&mut self) {
        let l = self.link_up();
        if l != self.link { self.link = l; crate::klog!("em: link {}", if l { "up" } else { "down" }); }
    }
    fn speed_mbps(&self) -> u32 { match (self.r(STATUS) >> 6) & 3 { 0 => 10, 1 => 100, _ => 1000 } }
    fn describe(&self) -> String { alloc::format!("Intel(R) PRO/1000 Network Connection {:04x}", self.id) }
}
