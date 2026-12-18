//! VirtIO network device (if_vtnet), legacy/transitional PCI interface.
use super::{bar, barrier, enable, Dma};
use crate::arch::cpu::{inb, inl, inw, outb, outl, outw};
use crate::drivers::pci::PciDevice;
use crate::net::iface::NetDriver;
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

const HDR: usize = 10;

struct Vq { mem: Dma, size: usize, avail_off: usize, used_off: usize, free: Vec<u16>, last_used: u16, avail_idx: u16 }

impl Vq {
    fn new(io: u16, idx: u16) -> Option<Vq> {
        unsafe { outw(io + 14, idx); }
        let size = unsafe { inw(io + 12) } as usize;
        if size == 0 { return None; }
        let avail_off = size * 16;
        let used_off = (avail_off + 6 + 2 * size + 4095) & !4095;
        let total = used_off + 6 + 8 * size;
        let mem = Dma::new(total)?;
        unsafe { outl(io + 8, (mem.phys >> 12) as u32); }
        Some(Vq { mem, size, avail_off, used_off, free: (0..size as u16).rev().collect(), last_used: 0, avail_idx: 0 })
    }
    fn set_desc(&mut self, i: u16, addr: u64, len: u32, flags: u16) {
        let o = i as usize * 16;
        unsafe {
            *self.mem.at::<u64>(o) = addr;
            *self.mem.at::<u32>(o + 8) = len;
            *self.mem.at::<u16>(o + 12) = flags;
            *self.mem.at::<u16>(o + 14) = 0;
        }
    }
    fn push(&mut self, head: u16) {
        let slot = self.avail_idx as usize % self.size;
        unsafe { *self.mem.at::<u16>(self.avail_off + 4 + slot * 2) = head; }
        barrier();
        self.avail_idx = self.avail_idx.wrapping_add(1);
        unsafe { core::ptr::write_volatile(self.mem.at::<u16>(self.avail_off + 2), self.avail_idx); }
        barrier();
    }
    fn pop_used(&mut self) -> Option<(u16, u32)> {
        let idx = unsafe { core::ptr::read_volatile(self.mem.at::<u16>(self.used_off + 2)) };
        if idx == self.last_used { return None; }
        barrier();
        let slot = self.last_used as usize % self.size;
        let id = unsafe { *self.mem.at::<u32>(self.used_off + 4 + slot * 8) } as u16;
        let len = unsafe { *self.mem.at::<u32>(self.used_off + 4 + slot * 8 + 4) };
        self.last_used = self.last_used.wrapping_add(1);
        Some((id, len))
    }
}

pub struct VirtioNet { io: u16, rx: Vq, tx: Vq, rxbuf: Vec<Dma>, txbuf: Vec<Dma> }

pub fn attach(d: &PciDevice) -> Option<([u8; 6], Box<dyn NetDriver>)> {
    enable(d);
    let (base, isio) = bar(d, 0);
    if !isio { crate::klog!("vtnet: modern-only device not supported (use disable-legacy=off)"); return None; }
    let io = base as u16;
    unsafe {
        outb(io + 18, 0); // reset
        outb(io + 18, 1); // ACKNOWLEDGE
        outb(io + 18, 1 | 2); // DRIVER
        let feat = inl(io);
        outl(io + 4, feat & ((1 << 5) | (1 << 16))); // MAC, STATUS
    }
    let mut rx = Vq::new(io, 0)?;
    let tx = Vq::new(io, 1)?;
    let mut mac = [0u8; 6];
    for i in 0..6 { mac[i] = unsafe { inb(io + 20 + i as u16) }; }
    let mut rxbuf = Vec::new();
    let n = rx.size.min(256);
    for i in 0..n {
        let b = Dma::new(2048)?;
        rx.set_desc(i as u16, b.phys, 2048, 2); // WRITE
        rxbuf.push(b);
    }
    rx.free.clear();
    for i in 0..n { rx.push(i as u16); }
    for i in n..rx.size { rx.free.push(i as u16); }
    let mut txbuf = Vec::new();
    for _ in 0..tx.size { txbuf.push(Dma::new(2048)?); }
    unsafe {
        outb(io + 18, 1 | 2 | 4); // DRIVER_OK
        outw(io + 16, 0);
    }
    Some((mac, Box::new(VirtioNet { io, rx, tx, rxbuf, txbuf })))
}

impl NetDriver for VirtioNet {
    fn transmit(&mut self, frame: &[u8]) -> bool {
        while let Some((id, _)) = self.tx.pop_used() { self.tx.free.push(id); }
        let Some(id) = self.tx.free.pop() else { return false };
        if frame.len() + HDR > 2048 { self.tx.free.push(id); return false; }
        let b = &mut self.txbuf[id as usize];
        let s = b.slice_mut(0, HDR + frame.len());
        for x in &mut s[..HDR] { *x = 0; }
        s[HDR..].copy_from_slice(frame);
        let phys = b.phys;
        self.tx.set_desc(id, phys, (HDR + frame.len()) as u32, 0);
        self.tx.push(id);
        unsafe { outw(self.io + 16, 1); }
        true
    }
    fn receive(&mut self) -> Option<Vec<u8>> {
        let (id, len) = self.rx.pop_used()?;
        let len = len as usize;
        let pkt = if len > HDR && (id as usize) < self.rxbuf.len() { Some(self.rxbuf[id as usize].slice(HDR, len - HDR).to_vec()) } else { None };
        self.rx.push(id);
        unsafe { outw(self.io + 16, 0); }
        pkt.or_else(|| self.receive())
    }
    fn link_up(&self) -> bool { unsafe { inw(self.io + 26) & 1 != 0 || true } }
    fn speed_mbps(&self) -> u32 { 10000 }
    fn describe(&self) -> String { String::from("VirtIO Networking Adapter") }
}
