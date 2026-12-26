//! AHCI SATA driver (SSDs and hard disks). One command slot per port,
//! polled, with a 64 KiB bounce buffer; every wait is bounded.
use super::{register, Disk};
use crate::arch::pit;
use crate::drivers::net::{bar, enable, map_mmio, r32, w32, Dma};
use crate::drivers::pci::{self, PciDevice};
use alloc::boxed::Box;
use alloc::string::String;

const XFER: usize = 64 * 1024;

pub struct AhciPort {
    port: u64,     // port register base (virtual)
    hba: u64,
    clb: Dma,      // command list (32 headers)
    _fis: Dma,     // received FIS (kept alive for the HBA)
    tbl: Dma,      // command table for slot 0
    buf: Dma,      // bounce buffer
    sectors: u64,
    ss: usize,
    model: String,
    serial: String,
    lba48: bool,
    /// The slot is taken by a command that nobody waits for: its number, its
    /// first sector and since when.
    going: Option<(u8, u64, u64)>,
    failed: bool,
    /// a command that failed and has not been told yet
    bad: Option<(u8, u64, u32, u32, bool)>,
}

fn wait(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let start = pit::uptime_us();
    while pit::uptime_us() - start < ms * 1000 { if f() { return true; } crate::arch::smp::serve(); core::hint::spin_loop(); }
    f()
}

pub fn probe() {
    let devs: alloc::vec::Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 0x01 && (d.subclass == 0x06 || d.subclass == 0x04)).cloned().collect();
    for d in devs {
        if d.subclass == 0x04 || d.prog_if != 0x01 {
            crate::klog!("ahci: {:02x}:{:02x}.{} is in RAID/vendor mode ({:04x}:{:04x}); set SATA mode to AHCI in the firmware setup", d.bus, d.dev, d.func, d.vendor, d.device);
            if d.subclass == 0x04 { continue; }
        }
        unsafe { attach(&d); }
    }
}

unsafe fn attach(d: &PciDevice) {
    enable(d);
    let (base, io) = bar(d, 5);
    if io || base == 0 { crate::klog!("ahci: {:02x}:{:02x}.{}: no ABAR", d.bus, d.dev, d.func); return; }
    let hba = map_mmio(base, 0x1100);
    let cap = r32(hba);
    // BIOS/OS handoff
    if r32(hba + 0x24) & 1 != 0 {
        w32(hba + 0x28, r32(hba + 0x28) | 2);
        wait(|| r32(hba + 0x28) & 1 == 0, 50);
        if r32(hba + 0x28) & 0x10 != 0 { wait(|| r32(hba + 0x28) & 0x10 == 0, 800); }
    }
    w32(hba + 0x04, r32(hba + 0x04) | (1 << 31)); // GHC.AE
    w32(hba + 0x04, r32(hba + 0x04) & !2);        // no interrupts, we poll
    let pi = r32(hba + 0x0C);
    let vs = r32(hba + 0x10);
    crate::klog!("ahci {:02x}:{:02x}.{}: AHCI {}.{}, {} ports (mask {:#x}), {}", d.bus, d.dev, d.func, vs >> 16, (vs >> 8) & 0xff, (cap & 0x1f) + 1, pi,
        if cap & (1 << 31) != 0 { "64-bit DMA" } else { "32-bit DMA" });
    for p in 0..32u64 {
        if pi & (1 << p) == 0 { continue; }
        let port = hba + 0x100 + p * 0x80;
        if let Some(ap) = AhciPort::init(port, cap) { register(Box::new(ap), false); }
    }
}

impl AhciPort {
    unsafe fn init(port: u64, cap: u32) -> Option<AhciPort> {
        // spin up / power on if staggered spin-up is supported
        if cap & (1 << 27) != 0 { w32(port + 0x18, r32(port + 0x18) | 2 | 4); }
        let ssts = r32(port + 0x28);
        if ssts & 0xF != 3 {
            // device present but link not up: COMRESET once (bounded)
            if ssts & 0xF == 1 {
                w32(port + 0x2C, (r32(port + 0x2C) & !0xF) | 1);
                pit::udelay(2000);
                w32(port + 0x2C, r32(port + 0x2C) & !0xF);
                wait(|| r32(port + 0x28) & 0xF == 3, 100);
            }
            if r32(port + 0x28) & 0xF != 3 { return None; }
        }
        let sig = r32(port + 0x24);
        if sig == 0xEB14_0101 || sig == 0xC33C_0101 || sig == 0x9669_0101 { return None; } // ATAPI, SEMB, port multiplier
        // stop the command engine
        w32(port + 0x18, r32(port + 0x18) & !1);
        if !wait(|| r32(port + 0x18) & (1 << 15) == 0, 500) { return None; }
        w32(port + 0x18, r32(port + 0x18) & !(1 << 4));
        if !wait(|| r32(port + 0x18) & (1 << 14) == 0, 500) { return None; }
        let clb = Dma::new(1024)?;
        let fis = Dma::new(256)?;
        let tbl = Dma::new(256)?;
        let buf = Dma::new(XFER)?;
        if cap & (1 << 31) == 0 && (buf.phys >> 32 != 0 || clb.phys >> 32 != 0) { return None; }
        w32(port + 0x00, clb.phys as u32); w32(port + 0x04, (clb.phys >> 32) as u32);
        w32(port + 0x08, fis.phys as u32); w32(port + 0x0C, (fis.phys >> 32) as u32);
        let hdr = clb.at::<u32>(0);
        *hdr.add(2) = tbl.phys as u32; *hdr.add(3) = (tbl.phys >> 32) as u32;
        w32(port + 0x30, 0xFFFF_FFFF); // clear SERR
        w32(port + 0x10, 0xFFFF_FFFF); // clear IS
        w32(port + 0x14, 0);
        w32(port + 0x18, r32(port + 0x18) | (1 << 4));
        w32(port + 0x18, r32(port + 0x18) | 1);
        // wait for BSY/DRQ to clear
        wait(|| r32(port + 0x20) & 0x88 == 0, 1000);
        let mut ap = AhciPort { port, hba: port & !0xFFF, clb, _fis: fis, tbl, buf, sectors: 0, ss: 512, model: String::new(), serial: String::new(), lba48: true, going: None, failed: false, bad: None };
        if !ap.cmd(0xEC, 0, 0, 512, false) { return None; }
        let id = ap.buf.slice(0, 512);
        let w = |i: usize| u16::from_le_bytes([id[i * 2], id[i * 2 + 1]]);
        let mut model = String::new();
        for i in 27..47 { let v = w(i); model.push((v >> 8) as u8 as char); model.push(v as u8 as char); }
        ap.model = String::from(model.trim());
        // words 10-19, two characters per word, high byte first
        ap.serial = super::ident((10..20).flat_map(|i| { let v = w(i); [(v >> 8) as u8 as char, v as u8 as char] }));
        ap.lba48 = w(83) & (1 << 10) != 0;
        ap.sectors = if ap.lba48 { w(100) as u64 | (w(101) as u64) << 16 | (w(102) as u64) << 32 | (w(103) as u64) << 48 } else { w(60) as u64 | (w(61) as u64) << 16 };
        if w(106) & 0xC000 == 0x4000 && w(106) & (1 << 12) != 0 {
            let words = w(117) as usize | (w(118) as usize) << 16;
            if words >= 256 { ap.ss = words * 2; }
        }
        if ap.sectors == 0 { return None; }
        if w(217) == 1 { ap.model.push_str(" (SSD)"); } else if w(217) > 1 { ap.model.push_str(&alloc::format!(" ({} rpm)", w(217))); }
        Some(ap)
    }

    /// Issue one ATA command on slot 0 using the bounce buffer.
    fn cmd(&mut self, op: u8, lba: u64, count: u32, bytes: usize, write: bool) -> bool {
        self.finish();
        let ok = self.issue(op, lba, count, bytes, write) && self.end(op, lba, pit::uptime_us());
        self.tell();
        ok
    }

    fn tell(&mut self) {
        if let Some((op, lba, tfd, is, ended)) = self.bad.take() { crate::klog!("ahci: command {:#x} lba {} failed (tfd {:#x}, is {:#x}{})", op, lba, tfd, is, if ended { "" } else { ", timeout" }); }
    }

    fn issue(&mut self, op: u8, lba: u64, count: u32, bytes: usize, write: bool) -> bool {
        unsafe {
            let p = self.port;
            if !wait(|| r32(p + 0x20) & 0x88 == 0, 2000) { return false; }
            let t = self.tbl.virt;
            core::ptr::write_bytes(t, 0, 0x90);
            let f = t;
            *f = 0x27; *f.add(1) = 0x80; *f.add(2) = op;
            *f.add(4) = lba as u8; *f.add(5) = (lba >> 8) as u8; *f.add(6) = (lba >> 16) as u8;
            *f.add(7) = 1 << 6;
            *f.add(8) = (lba >> 24) as u8; *f.add(9) = (lba >> 32) as u8; *f.add(10) = (lba >> 40) as u8;
            *f.add(12) = count as u8; *f.add(13) = (count >> 8) as u8;
            let prd = t.add(0x80) as *mut u32;
            let prdtl = if bytes > 0 {
                *prd = self.buf.phys as u32; *prd.add(1) = (self.buf.phys >> 32) as u32;
                *prd.add(3) = (bytes as u32 - 1) & 0x3F_FFFF;
                1
            } else { 0 };
            let hdr = self.clb.at::<u32>(0);
            *hdr = 5 | if write { 1 << 6 } else { 0 } | (prdtl << 16);
            *hdr.add(1) = 0;
            core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
            w32(p + 0x10, 0xFFFF_FFFF);
            w32(p + 0x38, 1);
            true
        }
    }

    fn ended(&self) -> bool { unsafe { r32(self.port + 0x38) & 1 == 0 || r32(self.port + 0x10) & (1 << 30) != 0 } }

    /// Wait for the command given at `since`: did it go well?
    fn end(&mut self, op: u8, lba: u64, since: u64) -> bool {
        unsafe {
            let p = self.port;
            let ok = wait(|| self.ended(), 8000u64.saturating_sub((pit::uptime_us() - since) / 1000));
            let tfd = r32(p + 0x20);
            if !ok || tfd & 1 != 0 || r32(p + 0x10) & (1 << 30) != 0 {
                self.bad = Some((op, lba, tfd, r32(p + 0x10), ok));
                self.recover();
                return false;
            }
            true
        }
    }

    /// The controller has forgotten the port (suspend to RAM): everything
    /// `init` did, with the memory it has.
    fn again(&mut self) {
        unsafe {
            let (hba, port) = (self.hba, self.port);
            w32(hba + 0x04, (r32(hba + 0x04) | 1 << 31) & !2);
            w32(port + 0x18, r32(port + 0x18) & !(1 | 1 << 4));
            wait(|| r32(port + 0x18) & (1 << 15 | 1 << 14) == 0, 500);
            w32(port + 0x00, self.clb.phys as u32); w32(port + 0x04, (self.clb.phys >> 32) as u32);
            w32(port + 0x08, self._fis.phys as u32); w32(port + 0x0C, (self._fis.phys >> 32) as u32);
            // power, spin up, link active
            w32(port + 0x18, r32(port + 0x18) & !(0xF << 28) | 2 | 4 | 1 << 28 | 1 << 4);
            if !wait(|| r32(port + 0x28) & 0xF == 3, 1000) {
                w32(port + 0x2C, r32(port + 0x2C) & !0xF | 1);
                pit::udelay(2000);
                w32(port + 0x2C, r32(port + 0x2C) & !0xF);
                wait(|| r32(port + 0x28) & 0xF == 3, 5000);
            }
            w32(port + 0x30, 0xFFFF_FFFF);
            w32(port + 0x10, 0xFFFF_FFFF);
            w32(port + 0x14, 0);
            // (a hard disk takes its time to spin up)
            wait(|| r32(port + 0x20) & 0x88 == 0, 15_000);
            w32(port + 0x18, r32(port + 0x18) | 1);
        }
        if !self.cmd(0xEC, 0, 0, 512, false) { crate::klog!("ahci: {} does not come back", self.model); }
    }

    fn recover(&mut self) {
        unsafe {
            let p = self.port;
            w32(p + 0x18, r32(p + 0x18) & !1);
            wait(|| r32(p + 0x18) & (1 << 15) == 0, 500);
            w32(p + 0x30, 0xFFFF_FFFF);
            w32(p + 0x10, 0xFFFF_FFFF);
            w32(p + 0x18, r32(p + 0x18) | 1);
        }
    }
}

impl Disk for AhciPort {
    // FLUSH CACHE, STANDBY IMMEDIATE
    fn suspend(&mut self) { self.flush(); self.cmd(0xE0, 0, 0, 0, false); }
    fn resume(&mut self, lost: bool) { if lost { self.again(); } }
    fn sector_size(&self) -> usize { self.ss }
    fn sectors(&self) -> u64 { self.sectors }
    fn max_xfer(&self) -> usize { XFER }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let n = buf.len() / self.ss;
        if n == 0 || lba + n as u64 > self.sectors { return false; }
        let op = if self.lba48 { 0x25 } else { 0xC8 };
        if !self.cmd(op, lba, n as u32, n * self.ss, false) { return false; }
        buf[..n * self.ss].copy_from_slice(self.buf.slice(0, n * self.ss));
        true
    }
    fn fetch(&mut self, lba: u64, bytes: usize, sink: &mut dyn FnMut(usize, &[u8])) -> bool {
        let n = bytes / self.ss;
        if n == 0 || lba + n as u64 > self.sectors { return false; }
        let op = if self.lba48 { 0x25 } else { 0xC8 };
        self.finish();
        if !self.issue(op, lba, n as u32, bytes, false) || !self.end(op, lba, pit::uptime_us()) { return false; }
        sink(0, self.buf.slice(0, bytes));
        true
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool { self.begin_write(lba, buf) && { self.finish(); !self.failed() } }
    fn begin_write(&mut self, lba: u64, buf: &[u8]) -> bool {
        self.finish();
        let n = buf.len() / self.ss;
        if n == 0 || lba + n as u64 > self.sectors { return false; }
        self.buf.slice_mut(0, n * self.ss).copy_from_slice(&buf[..n * self.ss]);
        let op = if self.lba48 { 0x35 } else { 0xCA };
        if !self.issue(op, lba, n as u32, n * self.ss, true) { return false; }
        self.going = Some((op, lba, pit::uptime_us()));
        true
    }
    fn flush(&mut self) -> bool { self.begin_flush() && { self.finish(); !self.failed() } }
    fn begin_flush(&mut self) -> bool {
        self.finish();
        let op = if self.lba48 { 0xEA } else { 0xE7 };
        if !self.issue(op, 0, 0, 0, false) { return false; }
        self.going = Some((op, 0, pit::uptime_us()));
        true
    }
    fn poll(&mut self) -> (bool, bool) {
        if self.going.is_some_and(|g| self.ended() || pit::uptime_us() - g.2 > 8_000_000) { self.finish(); }
        self.going.map_or((false, false), |g| (g.0 & 0xF0 != 0xE0, g.0 & 0xF0 == 0xE0))
    }
    fn room(&mut self) -> Option<bool> { Some(self.poll() == (false, false)) }
    fn finish(&mut self) { if let Some((op, lba, since)) = self.going.take() { if !self.end(op, lba, since) { self.failed = true; } } }
    fn failed(&mut self) -> bool { self.tell(); core::mem::take(&mut self.failed) }
    fn model(&self) -> String { self.model.clone() }
    fn serial(&self) -> String { self.serial.clone() }
    fn kind(&self) -> &'static str { "ATA" }
}
