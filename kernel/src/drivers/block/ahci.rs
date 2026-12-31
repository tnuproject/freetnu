//! AHCI SATA driver (SSDs, hard disks; CD drives, for cd.rs). One command slot per port,
//! polled, with a 64 KiB bounce buffer; every wait is bounded.
use super::{register, Disk};
use crate::arch::pit;
use crate::drivers::net::{bar, enable, map_mmio, r32, w32, Dma};
use crate::drivers::pci::{self, PciDevice};
use crate::mm::pmm;
use alloc::boxed::Box;
use alloc::string::String;

const XFER: usize = 64 * 1024;
/// What ends a command in the interrupt status: the device says so, or the bus or the line has failed.
const FATAL: u32 = 0x7800_0000;

pub struct AhciPort {
    port: u64,     // port register base (virtual)
    hba: u64,      // (not to be had from `port`: old controllers do not begin on a page)
    cap: u32,
    clb: Dma,      // command list (32 headers)
    fis: Dma,      // received FIS
    tbl: Dma,      // command table for slot 0
    buf: Dma,      // bounce buffer
    sectors: u64,
    ss: usize,
    model: String,
    serial: String,
    lba48: bool,
    trim: bool,
    /// it takes packets; and wants to be told which way the data go
    cd: bool,
    way: bool,
    /// The slot is taken by a command that nobody waits for: its number, its
    /// first sector and since when.
    going: Option<(u8, u64, u64)>,
    failed: bool,
    /// a command that failed and has not been told yet
    bad: Option<(u8, u64, u32, u32, bool)>,
    /// the line has been reset since the device was last asked what it is; a reset is being done
    reset: bool,
    busy: bool,
    /// in a chipset's RAID mode (`Disk::raid`)
    raid: &'static str,
}


fn wait(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let start = pit::uptime_us();
    while pit::uptime_us() - start < ms * 1000 { if f() { return true; } crate::arch::smp::serve(); core::hint::spin_loop(); }
    f()
}

pub fn probe() {
    let devs: alloc::vec::Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 0x01 && (d.subclass == 0x06 || d.subclass == 0x04)).cloned().collect();
    for d in devs {
        // Chipsets in RAID mode (Intel's "RST", AMD's and NVIDIA's) are the same controller with
        // another class; the disks are there one by one (mod.rs: those of a RAID can only be read).
        if d.subclass == 0x04 {
            if !matches!(d.vendor, 0x8086 | 0x1002 | 0x1022 | 0x10DE) || super::super::vmd::is(&d) || !unsafe { answers(&d) } { continue; }
            crate::klog!("ahci: {:02x}:{:02x}.{} is in RAID mode ({:04x}:{:04x})", d.bus, d.dev, d.func, d.vendor, d.device);
        } else if d.prog_if != 1 && !unsafe { answers(&d) } {
            crate::klog!("ahci: {:02x}:{:02x}.{} is a SATA controller, but not AHCI ({:04x}:{:04x})", d.bus, d.dev, d.func, d.vendor, d.device);
            continue;
        }
        crate::guard::run("SATA controller", || unsafe { attach(&d) });
    }
}

/// Are there AHCI's registers behind the sixth base address?
unsafe fn answers(d: &PciDevice) -> bool {
    let (base, io) = bar(d, 5);
    if io || base == 0 { return false; }
    enable(d);
    let hba = map_mmio(base, 0x1100);
    let (cap, pi, vs) = (r32(hba), r32(hba + 0x0C), r32(hba + 0x10));
    cap != !0 && cap != 0 && pi != 0 && pi != !0 && matches!(vs >> 16, 0 | 1)
}

/// AHCI on, interrupts off (we poll). Some controllers take the first only after several times.
unsafe fn switch_on(hba: u64) -> bool {
    for _ in 0..5 {
        w32(hba + 0x04, (r32(hba + 0x04) | 1 << 31) & !2);
        if r32(hba + 0x04) & 1 << 31 != 0 { return true; }
        pit::udelay(10_000);
    }
    false
}

unsafe fn attach(d: &PciDevice) {
    enable(d);
    let (base, io) = bar(d, 5);
    if io || base == 0 { crate::klog!("ahci: {:02x}:{:02x}.{}: no ABAR", d.bus, d.dev, d.func); return; }
    let hba = map_mmio(base, 0x1100);
    // (its other registers count only after that)
    if !switch_on(hba) { crate::klog!("ahci: {:02x}:{:02x}.{} does not switch to AHCI (GHC {:#x})", d.bus, d.dev, d.func, r32(hba + 0x04)); return; }
    let (cap, vs) = (r32(hba), r32(hba + 0x10));
    // BIOS/OS handoff
    if vs >= 0x1_0200 && r32(hba + 0x24) & 1 != 0 {
        w32(hba + 0x28, r32(hba + 0x28) | 2);
        wait(|| r32(hba + 0x28) & 1 == 0, 50);
        if r32(hba + 0x28) & 0x10 != 0 { wait(|| r32(hba + 0x28) & 0x10 == 0, 800); }
    }
    let ports = (cap & 0x1F) + 1;
    // Old firmware leaves out which ports there are when it has not used the controller itself.
    let mut pi = r32(hba + 0x0C);
    if pi == 0 && vs < 0x1_0300 { pi = ((1u64 << ports) - 1) as u32; crate::klog!("ahci: the firmware names no ports: all {} are tried", ports); }
    crate::klog!("ahci {:02x}:{:02x}.{}: AHCI {}.{}, {} ports (mask {:#x}), {}", d.bus, d.dev, d.func, vs >> 16, (vs >> 8) & 0xff, ports, pi,
        if cap & (1 << 31) != 0 { "64-bit DMA" } else { "32-bit DMA" });
    // All at once: power, spin up, and a reset of the line where nothing answers.
    let mut found: alloc::vec::Vec<AhciPort> = (0..32u64).filter(|p| pi & 1 << p != 0).filter_map(|p| AhciPort::new(hba, hba + 0x100 + p * 0x80, cap)).collect();
    let silent: alloc::vec::Vec<u64> = found.iter().map(|p| p.port).filter(|&p| r32(p + 0x28) & 0xF != 3).collect();
    for &p in &silent { w32(p + 0x2C, r32(p + 0x2C) & !0xF | 1); }
    if !silent.is_empty() { pit::udelay(1500); }
    for &p in &silent { w32(p + 0x2C, r32(p + 0x2C) & !0xF); }
    // (a disk answers the reset within 10 ms, the line is up a little later; a port without one never is)
    wait(|| silent.iter().all(|&p| r32(p + 0x28) & 0xF == 3), if cap & 1 << 27 != 0 { 400 } else { 120 });
    // (seen, but not in agreement about the speed yet)
    wait(|| silent.iter().all(|&p| r32(p + 0x28) & 0xF != 1), 1000);
    for ap in &mut found { ap.reset = silent.contains(&ap.port); }
    for mut ap in found {
        if r32(ap.port + 0x28) & 0xF != 3 { ap.off(); continue; }
        if !ap.start() { ap.off(); continue; }
        ap.raid = if d.subclass != 0x04 { "" } else if d.vendor == 0x1022 { "AMD" } else { "?" };
        if ap.cd { super::cd::add(Box::new(ap)); } else { register(Box::new(ap), false); }
    }
}

impl AhciPort {
    /// The port `port`, stopped, with memory of its own, and with power for what is on it. The memory lies
    /// below 4 GiB: many of the older controllers reach no further, and some of those that say they do.
    unsafe fn new(hba: u64, port: u64, cap: u32) -> Option<AhciPort> {
        let mut ap = AhciPort { port, hba, cap, clb: Dma::low(1024)?, fis: Dma::low(256)?, tbl: Dma::low(256)?, buf: Dma::low(XFER)?, sectors: 0, ss: 512, model: String::new(), serial: String::new(), lba48: true, trim: false, cd: false, way: false, going: None, failed: false, bad: None, reset: false, busy: false, raid: "" };
        if !ap.stop() { crate::klog!("ahci: port {} does not stop (command {:#x})", ap.number(), r32(port + 0x18)); return None; }
        ap.memory();
        ap.power();
        Some(ap)
    }

    fn number(&self) -> u64 { (self.port - self.hba - 0x100) / 0x80 }

    /// Neither commands nor answers: the controller does not touch our memory.
    unsafe fn stop(&mut self) -> bool {
        let p = self.port;
        w32(p + 0x18, r32(p + 0x18) & !1);
        if !wait(|| r32(p + 0x18) & 1 << 15 == 0, 500) { return false; }
        w32(p + 0x18, r32(p + 0x18) & !(1 << 4));
        wait(|| r32(p + 0x18) & 1 << 14 == 0, 500)
    }

    /// Where our memory is; from now on it takes what the device says (without that
    /// it does not even learn what kind of device there is).
    unsafe fn memory(&mut self) {
        let p = self.port;
        w32(p + 0x00, self.clb.phys as u32); w32(p + 0x04, (self.clb.phys >> 32) as u32);
        w32(p + 0x08, self.fis.phys as u32); w32(p + 0x0C, (self.fis.phys >> 32) as u32);
        let hdr = self.clb.at::<u32>(0);
        *hdr.add(2) = self.tbl.phys as u32; *hdr.add(3) = (self.tbl.phys >> 32) as u32;
        crate::arch::cpu::dma_mb();
        w32(p + 0x14, 0);
        w32(p + 0x30, 0xFFFF_FFFF);
        w32(p + 0x10, 0xFFFF_FFFF);
        w32(p + 0x18, r32(p + 0x18) | 1 << 4);
    }

    /// Power, spin up, link active; and the line is not switched off.
    unsafe fn power(&mut self) {
        let p = self.port;
        w32(p + 0x18, r32(p + 0x18) & !(0xF << 28 | 1 << 24) | 2 | 4 | 1 << 28 | (self.cd as u32) << 24);
        if r32(p + 0x2C) & 0xF == 4 { w32(p + 0x2C, r32(p + 0x2C) & !0xF); }
    }

    /// The line anew: a device that hangs lets go of its command.
    unsafe fn line(&mut self, ms: u64) -> bool {
        let p = self.port;
        w32(p + 0x18, r32(p + 0x18) & !1);
        wait(|| r32(p + 0x18) & 1 << 15 == 0, 500);
        w32(p + 0x2C, r32(p + 0x2C) & !0xF | 1);
        pit::udelay(1500);
        w32(p + 0x2C, r32(p + 0x2C) & !0xF);
        self.reset = true;
        let up = wait(|| r32(p + 0x28) & 0xF == 3, ms);
        w32(p + 0x30, 0xFFFF_FFFF);
        w32(p + 0x10, 0xFFFF_FFFF);
        up
    }

    /// The device takes commands (a hard disk that has to spin up first needs seconds): begin.
    unsafe fn ready(&mut self, ms: u64) -> bool {
        let p = self.port;
        let free = || r32(p + 0x20) & 0x88 == 0;
        // nothing has been heard of it since the firmware let go of the port: it says so again after a reset
        let mute = || r32(p + 0x20) & 0xFF == 0x7F || r32(p + 0x24) == !0;
        if !self.reset && !wait(|| free() && !mute(), 50) && mute() { self.line(1000); }
        if !wait(free, ms) && r32(p + 0x28) & 0xF == 3 {
            // (some never say that they are ready: the controller can be told to forget it)
            if self.cap & 1 << 24 != 0 { w32(p + 0x18, r32(p + 0x18) | 8); wait(|| r32(p + 0x18) & 8 == 0, 500); }
        }
        w32(p + 0x30, 0xFFFF_FFFF);
        w32(p + 0x10, 0xFFFF_FFFF);
        if !free() || r32(p + 0x28) & 0xF != 3 { return false; }
        w32(p + 0x18, r32(p + 0x18) | 1);
        true
    }

    /// What is it? Asked again after a reset, if it does not answer.
    unsafe fn start(&mut self) -> bool {
        for round in 0..3 {
            if round > 0 && !self.line(2000) { break; }
            if !self.ready(if round == 0 { 10_000 } else { 5000 }) { continue; }
            match r32(self.port + 0x24) {
                0xC33C_0101 | 0x9669_0101 => return false, // SEMB, port multiplier
                0xEB14_0101 => self.cd = true,
                _ => {}
            }
            if self.cd && crate::cmdline_arg("nocd").is_some() { return false; }
            if self.learn() { return true; }
            // (a drive that takes packets says so when it is asked as a disk)
            if !self.cd && *self.fis.at::<[u8; 2]>(0x45) == [0x14, 0xEB] {
                self.cd = true;
                if crate::cmdline_arg("nocd").is_some() { return false; }
                if self.learn() { return true; }
            }
        }
        crate::klog!("ahci: port {}: there is something, but it does not answer (status {:#x}, task file {:#x}, signature {:#x})", self.number(), r32(self.port + 0x28), r32(self.port + 0x20), r32(self.port + 0x24));
        false
    }

    unsafe fn learn(&mut self) -> bool {
        let p = self.port;
        w32(p + 0x18, r32(p + 0x18) & !(1 << 24) | (self.cd as u32) << 24);
        if !self.cmd(if self.cd { 0xA1 } else { 0xEC }, 0, 0, 512, false) { return false; }
        let id: [u16; 256] = core::array::from_fn(|i| { let b = self.buf.slice(i * 2, 2); u16::from_le_bytes([b[0], b[1]]) });
        let w = |i: usize| id[i];
        // two characters per word, high byte first
        let chars = |r: core::ops::Range<usize>| r.flat_map(|i| { let v = w(i); [(v >> 8) as u8 as char, v as u8 as char] });
        self.model = String::from(chars(27..47).collect::<String>().trim());
        self.serial = super::ident(chars(10..20));
        // (behind a bridge from IDE the speed is forgotten in a reset)
        if self.reset && w(53) & 4 != 0 && w(88) & 0x7F != 0 { self.feature(3, 0x40 | (w(88) as u8 & 0x7F).ilog2()); }
        if self.cd { self.way = w(62) & 1 << 15 != 0; return true; }
        self.lba48 = w(83) & (1 << 10) != 0 && w(83) & 0xC000 == 0x4000;
        self.sectors = if self.lba48 { w(100) as u64 | (w(101) as u64) << 16 | (w(102) as u64) << 32 | (w(103) as u64) << 48 } else { w(60) as u64 | (w(61) as u64) << 16 };
        if w(106) & 0xC000 == 0x4000 && w(106) & (1 << 12) != 0 {
            let words = w(117) as usize | (w(118) as usize) << 16;
            if words >= 256 { self.ss = words * 2; }
        }
        if self.sectors == 0 { return false; }
        self.trim = w(169) & 1 != 0 && self.ss == 512 && self.lba48;
        if w(217) == 1 { self.model.push_str(" (SSD)"); } else if w(217) > 1 { self.model.push_str(&alloc::format!(" ({} rpm)", w(217))); }
        true
    }

    /// SET FEATURES; who does not know it goes on without.
    fn feature(&mut self, what: u8, value: u32) {
        self.finish();
        if self.issue_with(0xEF, what, 0, value, 0, false) { self.end(0xEF, 0, pit::uptime_us()); }
        self.bad = None;
    }

    /// Nothing on it (that we can use): the controller lets go of our memory, before it is given back.
    unsafe fn off(&mut self) {
        if !self.stop() { return; }
        for m in [&self.clb, &self.fis, &self.tbl, &self.buf] { pmm::low_free(m.phys, m.len / 4096); }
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

    fn issue(&mut self, op: u8, lba: u64, count: u32, bytes: usize, write: bool) -> bool { self.issue_with(op, 0, lba, count, bytes, write) }

    fn issue_with(&mut self, op: u8, feature: u8, lba: u64, count: u32, bytes: usize, write: bool) -> bool {
        unsafe {
            let p = self.port;
            if !wait(|| r32(p + 0x20) & 0x88 == 0, 2000) { return false; }
            let t = self.tbl.virt;
            core::ptr::write_bytes(t, 0, 0x90);
            let f = t;
            *f = 0x27; *f.add(1) = 0x80; *f.add(2) = op; *f.add(3) = feature;
            *f.add(4) = lba as u8; *f.add(5) = (lba >> 8) as u8; *f.add(6) = (lba >> 16) as u8;
            // (28-bit addresses have their last four bits here)
            *f.add(7) = 1 << 6 | if self.lba48 { 0 } else { (lba >> 24) as u8 & 0xF };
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
            crate::arch::cpu::dma_mb();
            w32(p + 0x10, 0xFFFF_FFFF);
            w32(p + 0x38, 1);
            true
        }
    }

    /// The command that is in the slot, a second time.
    unsafe fn once_more(&mut self) -> bool {
        let p = self.port;
        if r32(p + 0x18) & 1 == 0 || !wait(|| r32(p + 0x20) & 0x88 == 0, 2000) { return false; }
        *self.clb.at::<u32>(0).add(1) = 0;
        crate::arch::cpu::dma_mb();
        w32(p + 0x10, 0xFFFF_FFFF);
        w32(p + 0x38, 1);
        true
    }

    fn ended(&self) -> bool { unsafe { r32(self.port + 0x38) & 1 == 0 || r32(self.port + 0x10) & FATAL != 0 } }

    /// Wait for the command given at `since`: did it go well?
    fn end(&mut self, op: u8, lba: u64, since: u64) -> bool {
        unsafe {
            let p = self.port;
            let ok = wait(|| self.ended(), 8000u64.saturating_sub((pit::uptime_us() - since) / 1000));
            let tfd = r32(p + 0x20);
            if !ok || tfd & 1 != 0 || r32(p + 0x10) & FATAL != 0 {
                self.bad = Some((op, lba, tfd, r32(p + 0x10), ok));
                self.recover();
                return false;
            }
            true
        }
    }

    /// The controller has forgotten the port (suspend to RAM): everything
    /// `attach` did, with the memory it has.
    fn again(&mut self) {
        if core::mem::replace(&mut self.busy, true) { return; }
        let ok = unsafe {
            switch_on(self.hba);
            self.stop();
            self.memory();
            self.power();
            let p = self.port;
            if !wait(|| r32(p + 0x28) & 0xF == 3, 1000) { self.line(5000); }
            // (a hard disk takes its time to spin up)
            self.ready(15_000) && self.cmd(if self.cd { 0xA1 } else { 0xEC }, 0, 0, 512, false)
        };
        self.busy = false;
        if !ok { crate::klog!("ahci: {} does not come back", self.model); }
    }

    /// After a command that failed: ready for the next one.
    fn recover(&mut self) {
        unsafe {
            let p = self.port;
            w32(p + 0x18, r32(p + 0x18) & !1);
            wait(|| r32(p + 0x18) & (1 << 15) == 0, 500);
            w32(p + 0x30, 0xFFFF_FFFF);
            w32(p + 0x10, 0xFFFF_FFFF);
            // it still has the command, or the controller does: the line is reset
            if (r32(p + 0x20) & 0x88 != 0 || r32(p + 0x18) & 1 << 15 != 0) && !core::mem::replace(&mut self.busy, true) {
                if self.line(1000) { self.ready(5000); }
                self.busy = false;
                return;
            }
            w32(p + 0x18, r32(p + 0x18) | 1);
        }
    }
}

impl super::cd::Packet for AhciPort {
    fn packet(&mut self, cdb: &[u8; 12], into: &mut [u8], ms: u64) -> Result<usize, super::cd::Sense> {
        use super::cd::{sense, GONE, SILENT};
        unsafe {
            if r32(self.port + 0x28) & 0xF != 3 { return Err(GONE); }
            if self.raw(cdb, into.len(), ms) {
                let n = (*self.clb.at::<u32>(0).add(1) as usize).min(into.len());
                into[..n].copy_from_slice(self.buf.slice(0, n));
                return Ok(n);
            }
        }
        // (what was wrong; that was the question already: no answer)
        if cdb[0] == 3 || !unsafe { self.raw(&[3, 0, 0, 0, 18, 0, 0, 0, 0, 0, 0, 0], 18, 3000) } { return Err(SILENT); }
        Err(sense(self.buf.slice(0, 18)))
    }
    fn limit(&self) -> usize { XFER }
    fn resume(&mut self, lost: bool) { if lost { self.again(); } }
    fn bus(&self) -> &'static str { "SATA" }
}

impl AhciPort {
    /// A packet and its data (in the buffer). Nothing is said about a fault:
    /// a drive without a disc has one every time it is asked.
    unsafe fn raw(&mut self, cdb: &[u8; 12], bytes: usize, ms: u64) -> bool {
        let (p, t) = (self.port, self.tbl.virt);
        if bytes > XFER || !wait(|| r32(p + 0x20) & 0x88 == 0, 2000) { return false; }
        core::ptr::write_bytes(t, 0, 0x90);
        *t = 0x27; *t.add(1) = 0x80; *t.add(2) = 0xA0;
        // by DMA (from the drive), or none at all
        *t.add(3) = if bytes > 0 { 1 | (self.way as u8) << 2 } else { 0 };
        core::ptr::copy_nonoverlapping(cdb.as_ptr(), t.add(0x40), 12);
        let prd = t.add(0x80) as *mut u32;
        *prd = self.buf.phys as u32; *prd.add(1) = (self.buf.phys >> 32) as u32;
        // (an even number, and the drive may give less)
        *prd.add(3) = (bytes.next_multiple_of(2) as u32).wrapping_sub(1) & 0x3F_FFFF;
        let hdr = self.clb.at::<u32>(0);
        *hdr = 5 | 1 << 5 | ((bytes > 0) as u32) << 16;
        *hdr.add(1) = 0;
        crate::arch::cpu::dma_mb();
        w32(p + 0x10, 0xFFFF_FFFF);
        w32(p + 0x38, 1);
        let ok = wait(|| self.ended(), ms);
        if ok && r32(p + 0x20) & 1 == 0 && r32(p + 0x10) & FATAL == 0 { return true; }
        self.recover();
        false
    }
}

impl Disk for AhciPort {
    fn raid(&self) -> &'static str { self.raid }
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
        // (a second time: old disks and cables have their moments)
        if !self.cmd(op, lba, n as u32, n * self.ss, false) && !self.cmd(op, lba, n as u32, n * self.ss, false) { return false; }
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
    // DATA SET MANAGEMENT, TRIM: a sector of 64 ranges
    fn discard_max(&self) -> u64 { if self.trim { 64 * 0xffff } else { 0 } }
    fn discard(&mut self, lba: u64, n: u64) -> bool {
        if !self.trim || n == 0 || n > self.discard_max() || lba + n > self.sectors { return false; }
        self.finish();
        let list = self.buf.slice_mut(0, 512);
        for (i, e) in list.chunks_exact_mut(8).enumerate() {
            let from = i as u64 * 0xffff;
            let k = n.saturating_sub(from).min(0xffff);
            e.copy_from_slice(&if k == 0 { 0 } else { lba + from | k << 48 }.to_le_bytes());
        }
        let ok = self.issue_with(6, 1, 0, 1, 512, true) && self.end(6, lba, pit::uptime_us());
        self.tell();
        ok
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
    fn finish(&mut self) {
        let Some((op, lba, since)) = self.going.take() else { return };
        if self.end(op, lba, since) { return; }
        // (what is to be written is in the buffer still: once more)
        let again = op & 0xF0 != 0xE0 && unsafe { self.once_more() } && self.end(op, lba, pit::uptime_us());
        if !again { self.failed = true; }
    }
    fn failed(&mut self) -> bool { self.tell(); core::mem::take(&mut self.failed) }
    fn model(&self) -> String { self.model.clone() }
    fn serial(&self) -> String { self.serial.clone() }
    fn kind(&self) -> &'static str { "ATA" }
}
