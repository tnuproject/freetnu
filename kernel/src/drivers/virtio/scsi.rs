//! virtio-scsi: a paravirtual SCSI host adapter (Google Cloud, many
//! OpenStack clouds, `-device virtio-scsi-pci`). Disks only: the targets are
//! scanned once at boot and each direct-access logical unit becomes /dev/sdX.
//! One command at a time on the first request queue, through a bounce buffer;
//! writes and flushes go on while the kernel does something else. The control and event queues are not used: no task
//! management, and no hot-plug (VIRTIO_SCSI_F_HOTPLUG is not negotiated, so
//! the device sends no events).
use super::{addr, Device, RunError, Seg, Virtq, F_ANY_LAYOUT, F_INDIRECT_DESC, VENDOR};
use crate::drivers::block::{ident, register, Disk};
use crate::drivers::net::Dma;
use crate::drivers::pci::{self, PciDevice};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

/// Bounce buffer: what the block layer passes down in one call.
const XFER: usize = 256 * 1024;
const IO_MS: u64 = 30_000;
/// Short commands (INQUIRY and friends) at scan time.
const SCAN_MS: u64 = 5_000;
/// The response's place in the header page; the request is at 0.
const RESP_OFF: usize = 1024;
/// Logical units taken from one target.
const LUNS_MAX: usize = 64;
/// The first request queue; 0 is the control queue, 1 the event queue.
const REQUEST_QUEUE: u16 = 2;

// virtio_scsi_cmd_resp.response (5.6.6.1)
const R_OK: u8 = 0;
const R_BAD_TARGET: u8 = 3;
const R_RESET: u8 = 4;
const R_BUSY: u8 = 5;

// SCSI status
const GOOD: u8 = 0x00;
const CHECK_CONDITION: u8 = 0x02;
const BUSY: u8 = 0x08;
const TASK_SET_FULL: u8 = 0x28;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dir { None, In(usize), Out(usize) }

/// How a command failed.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Fail {
    /// Nothing answers at this target.
    NoTarget,
    /// The adapter's own verdict (virtio_scsi_cmd_resp.response).
    Adapter(u8),
    /// A SCSI status other than GOOD or CHECK CONDITION.
    Status(u8),
    /// CHECK CONDITION: sense key, additional sense code and qualifier.
    Sense(u8, u8, u8),
    /// Less data than asked for.
    Short,
    /// The adapter does not answer (any more).
    Dead,
}

impl core::fmt::Display for Fail {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match *self {
            Fail::NoTarget => write!(f, "no such target"),
            Fail::Adapter(r) => write!(f, "adapter response {}", r),
            Fail::Status(s) => write!(f, "SCSI status {:#04x}", s),
            Fail::Sense(k, a, q) => write!(f, "{} (sense {:x}/{:02x}/{:02x})", match k {
                2 => "not ready", 3 => "medium error", 4 => "hardware error", 5 => "illegal request", 7 => "write protected", 0xB => "aborted", _ => "check condition" }, k, a, q),
            Fail::Short => write!(f, "short transfer"),
            Fail::Dead => write!(f, "the adapter does not respond"),
        }
    }
}

struct Ctrl {
    dev: Device,
    vq: Virtq,
    hdr: Dma,
    buf: Dma,
    name: String,
    cdb_size: usize,
    sense_size: usize,
    tag: u64,
    dead: bool,
    /// The write or flush nobody waits for, and the units where one failed.
    going: Option<Going>,
    failed: Vec<(u16, u16)>,
}
#[derive(Clone, Copy)]
struct Going { target: u16, lun: u16, cdb: [u8; 16], len: usize, dir: Dir, lba: u64, since: u64 }

pub struct ScsiDisk { ctrl: Arc<Mutex<Ctrl>>, at: String, target: u16, lun: u16, sectors: u64, ss: usize, ro: bool, model: String, serial: String, max_xfer: usize, no_sync: bool }

pub fn probe() {
    let devs: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.vendor == VENDOR && matches!(d.device, 0x1004 | 0x1048)).cloned().collect();
    for d in devs { if let Err(e) = attach(&d) { crate::klog!("vtscsi {}: {}", addr(&d), e); } }
}

/// Features, queue, DRIVER_OK: the part of the handshake after the reset.
fn start(dev: &mut Device, vq: Option<&mut Virtq>) -> Result<Option<Virtq>, &'static str> {
    dev.negotiate(F_INDIRECT_DESC | F_ANY_LAYOUT, 0)?;
    let r = match vq {
        Some(vq) => dev.program(vq).map(|_| None),
        None => dev.queue(REQUEST_QUEUE, 256).map(Some),
    };
    match r { Ok(q) => { dev.driver_ok(); Ok(q) } Err(e) => { dev.fail(); Err(e) } }
}

fn attach(d: &PciDevice) -> Result<(), &'static str> {
    let mut dev = Device::open(d)?;
    let vq = start(&mut dev, None)?.ok_or("no request queue")?;
    let short = "the device configuration is too short";
    let cfg = |dev: &Device, off: u32| dev.cfg32(off).ok_or(short);
    let (max_sectors, sense_size, cdb_size) = (cfg(&dev, 8)?, cfg(&dev, 20)? as usize, cfg(&dev, 24)? as usize);
    let max_target = dev.cfg16(30).ok_or(short)?;
    let max_lun = cfg(&dev, 32)?;
    // the sizes are the device's (32 and 96 unless a driver changed them); 16
    // bytes of CDB is what READ(16) needs
    if !(16..=255).contains(&cdb_size) || sense_size > 1024 { dev.fail(); return Err("unusable CDB or sense size"); }
    // max_sectors (512-byte units) is the adapter's limit for one command
    let max_xfer = if max_sectors == 0 { XFER } else { ((max_sectors as usize).saturating_mul(512)).min(XFER) };
    if max_xfer < 4096 { dev.fail(); return Err("the adapter's transfer limit is below one page"); }
    let hdr = Dma::new(4096).ok_or("out of memory")?;
    let buf = Dma::new(XFER).ok_or("out of memory")?;
    crate::klog!("vtscsi {}: {}, queue of {}{}, targets 0-{}", addr(d), dev.transport(), vq.size(), if dev.has(F_INDIRECT_DESC) { ", indirect descriptors" } else { "" }, max_target);
    let ctrl = Arc::new(Mutex::new(Ctrl { dev, vq, hdr, buf, name: addr(d), cdb_size, sense_size, tag: 0, dead: false, going: None, failed: Vec::new() }));
    let mut found = 0;
    for target in 0..=max_target.min(255) {
        let luns = { let mut c = ctrl.lock(); if c.dead { break; } c.report_luns(target, max_lun) };
        for lun in luns {
            let disk = { let mut c = ctrl.lock(); c.identify(target, lun) };
            if let Some((sectors, ss, ro, model, serial, limit)) = disk {
                let max_xfer = (max_xfer.min(limit) / ss) * ss;
                register(Box::new(ScsiDisk { ctrl: ctrl.clone(), at: alloc::format!("vtscsi {} target {} lun {}", addr(d), target, lun), target, lun, sectors, ss, ro, model, serial, max_xfer, no_sync: false }), false);
                found += 1;
            }
        }
    }
    if found == 0 { crate::klog!("vtscsi {}: no disks", addr(d)); }
    Ok(())
}

impl Ctrl {
    /// Send one command and wait for its response: the SCSI status, the
    /// residual count and the sense triple.
    fn exec(&mut self, target: u16, lun: u16, cdb: &[u8], dir: Dir, ms: u64) -> Result<(u8, u32, (u8, u8, u8)), Fail> {
        if !self.hand_in(target, lun, cdb, dir) { return Err(Fail::Dead); }
        let since = crate::arch::pit::uptime_us();
        while !self.back(since, ms)? { crate::arch::smp::serve(); core::hint::spin_loop(); }
        self.verdict()
    }
    /// Is the command back? One that never comes back resets the adapter.
    fn back(&mut self, since: u64, ms: u64) -> Result<bool, Fail> {
        if self.vq.pop().is_some() { return Ok(true); }
        let why = if self.vq.broken() { RunError::Broken } else if crate::arch::pit::uptime_us() - since > ms * 1000 { RunError::Timeout } else { return Ok(false) };
        self.recover(why);
        Err(Fail::Dead)
    }
    /// Give the adapter one command.
    fn hand_in(&mut self, target: u16, lun: u16, cdb: &[u8], dir: Dir) -> bool {
        if self.dead { return false; }
        let (req_len, resp_len) = (19 + self.cdb_size, 12 + self.sense_size);
        self.tag += 1;
        let tag = self.tag;
        {
            let r = self.hdr.slice_mut(0, req_len);
            r.fill(0);
            // 5.6.6.1: 1, the target, then the logical unit in flat addressing
            r[0] = 1; r[1] = target as u8; r[2] = 0x40 | (lun >> 8) as u8; r[3] = lun as u8;
            r[8..16].copy_from_slice(&tag.to_le_bytes());
            r[19..19 + cdb.len()].copy_from_slice(cdb);
        }
        // a response the device does not fill in must not look like success
        self.hdr.slice_mut(RESP_OFF, resp_len).fill(0xFF);
        let mut segs = [Seg::out(self.hdr.phys, req_len); 3];
        let n = match dir {
            Dir::None => { segs[1] = Seg::inp(self.hdr.phys + RESP_OFF as u64, resp_len); 2 }
            Dir::Out(len) => { segs[1] = Seg::out(self.buf.phys, len); segs[2] = Seg::inp(self.hdr.phys + RESP_OFF as u64, resp_len); 3 }
            Dir::In(len) => { segs[1] = Seg::inp(self.hdr.phys + RESP_OFF as u64, resp_len); segs[2] = Seg::inp(self.buf.phys, len); 3 }
        };
        if self.vq.add(&segs[..n], 0).is_none() { self.recover(RunError::Rejected); return false; }
        self.vq.kick();
        true
    }
    /// What the response says.
    fn verdict(&self) -> Result<(u8, u32, (u8, u8, u8)), Fail> {
        let resp_len = 12 + self.sense_size;
        let r = self.hdr.slice(RESP_OFF, resp_len);
        let (sense_len, resid, status, response) = (u32::from_le_bytes([r[0], r[1], r[2], r[3]]) as usize, u32::from_le_bytes([r[4], r[5], r[6], r[7]]), r[10], r[11]);
        match response {
            R_OK => {}
            R_BAD_TARGET => return Err(Fail::NoTarget),
            x => return Err(Fail::Adapter(x)),
        }
        let s = &r[12..12 + sense_len.min(self.sense_size)];
        // fixed (70h/71h) or descriptor (72h/73h) sense data
        let sense = match s.first().map(|b| b & 0x7F) {
            Some(0x70) | Some(0x71) if s.len() >= 14 => (s[2] & 0xF, s[12], s[13]),
            Some(0x72) | Some(0x73) if s.len() >= 4 => (s[1] & 0xF, s[2], s[3]),
            _ => (0, 0, 0),
        };
        Ok((status, resid, sense))
    }

    /// `exec` with the retries SCSI expects: a unit attention (reported once
    /// after a reset) is taken and the command repeated, a busy or starting
    /// unit is given time. Returns the residual count.
    fn cmd(&mut self, target: u16, lun: u16, cdb: &[u8], dir: Dir, ms: u64) -> Result<u32, Fail> {
        self.settle();
        let mut last = Fail::Dead;
        for _ in 0..6 {
            let pause = match self.exec(target, lun, cdb, dir, ms) {
                Ok((GOOD, resid, _)) => return Ok(resid),
                Ok((CHECK_CONDITION, resid, (1, _, _))) => return Ok(resid), // recovered error: the command succeeded
                Ok((CHECK_CONDITION, _, (6, a, q))) => { last = Fail::Sense(6, a, q); 0 }
                Ok((CHECK_CONDITION, _, (2, 4, 1))) => { last = Fail::Sense(2, 4, 1); 500 } // becoming ready
                Ok((CHECK_CONDITION, _, (k, a, q))) => return Err(Fail::Sense(k, a, q)),
                Ok((s @ (BUSY | TASK_SET_FULL), _, _)) => { last = Fail::Status(s); 100 }
                Ok((s, _, _)) => return Err(Fail::Status(s)),
                Err(Fail::Adapter(r @ (R_BUSY | R_RESET))) => { last = Fail::Adapter(r); 100 }
                Err(e) => return Err(e),
            };
            if pause > 0 { crate::arch::pit::udelay(pause * 1000); }
        }
        Err(last)
    }

    /// Begin a write or a flush (what is written is in the buffer).
    fn begin(&mut self, target: u16, lun: u16, cdb: [u8; 16], len: usize, dir: Dir, lba: u64) -> bool {
        if !self.hand_in(target, lun, &cdb[..len], dir) { return false; }
        self.going = Some(Going { target, lun, cdb, len, dir, lba, since: crate::arch::pit::uptime_us() });
        true
    }
    /// Look at it. True: it is not at its end.
    fn look(&mut self) -> bool {
        let Some(g) = self.going else { return false };
        let r = match self.back(g.since, 2 * IO_MS) { Ok(false) => return true, Ok(true) => self.verdict(), Err(e) => Err(e) };
        self.going = None;
        let r = match r {
            Ok((GOOD, 0, _)) => return false,
            Err(Fail::Dead) => Err(Fail::Dead),
            // busy, a unit attention: again, with patience (the buffer still holds what is to be written)
            _ => self.cmd(g.target, g.lun, &g.cdb[..g.len], g.dir, 2 * IO_MS),
        };
        let r = match (r, g.dir) { (Ok(0), _) | (Ok(_), Dir::None) | (Err(Fail::Sense(5, _, _)), Dir::None) => return false, (Ok(_), _) => Fail::Short, (Err(e), _) => e };
        crate::klog!("vtscsi {} target {} lun {}: {} failed: {}", self.name, g.target, g.lun, if g.dir == Dir::None { String::from("flush") } else { alloc::format!("write at {}", g.lba) }, r);
        self.failed.push((g.target, g.lun));
        false
    }
    fn settle(&mut self) { while self.look() { crate::arch::smp::serve(); core::hint::spin_loop(); } }

    /// After a timeout or a ring fault: reset the adapter and shake hands
    /// again, so that it no longer holds our buffers.
    fn recover(&mut self, why: RunError) {
        crate::klog!("vtscsi {}: {}{}; resetting the adapter", self.name,
            match why { RunError::Timeout => "command timed out", RunError::Broken => "the device corrupted its queue", RunError::Rejected => "command did not fit the queue" },
            if self.dev.needs_reset() { " (the device asks for a reset)" } else { "" });
        self.again();
    }

    fn again(&mut self) {
        if let Err(e) = self.dev.restart().and_then(|_| start(&mut self.dev, Some(&mut self.vq))) {
            self.dead = true;
            self.dev.fail();
            crate::klog!("vtscsi {}: reset failed ({}); I/O is stopped", self.name, e);
        }
    }

    /// The logical units of a target: REPORT LUNS, or the first eight
    /// numbers when the target does not know that command.
    fn report_luns(&mut self, target: u16, max_lun: u32) -> Vec<u16> {
        const LEN: usize = 8 + LUNS_MAX * 8;
        let mut cdb = [0u8; 12];
        cdb[0] = 0xA0;
        cdb[6..10].copy_from_slice(&(LEN as u32).to_be_bytes());
        self.buf.slice_mut(0, LEN).fill(0);
        match self.cmd(target, 0, &cdb, Dir::In(LEN), SCAN_MS) {
            Ok(_) => {
                let b = self.buf.slice(0, LEN);
                let n = (u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize / 8).min(LUNS_MAX);
                let mut v: Vec<u16> = Vec::new();
                for e in b[8..8 + n * 8].chunks(8) {
                    // single level: peripheral (00b) or flat (01b) addressing, nothing below
                    let lun = match e[0] >> 6 { 0 if e[0] == 0 => e[1] as u16, 1 => ((e[0] & 0x3F) as u16) << 8 | e[1] as u16, _ => continue };
                    if e[2..].iter().any(|x| *x != 0) || lun as u32 > max_lun.min(0x3FFF) || v.contains(&lun) { continue; }
                    v.push(lun);
                }
                v
            }
            Err(Fail::NoTarget) | Err(Fail::Dead) => Vec::new(),
            Err(_) => (0..=max_lun.min(7) as u16).collect(),
        }
    }

    /// INQUIRY and capacity of one logical unit; None when it is not a disk
    /// we can use. Gives blocks, block size, read-only, model, serial number
    /// and the unit's own transfer limit in bytes.
    fn identify(&mut self, target: u16, lun: u16) -> Option<(u64, usize, bool, String, String, usize)> {
        let at = alloc::format!("vtscsi {} target {} lun {}", self.name, target, lun);
        self.buf.slice_mut(0, 96).fill(0);
        if self.cmd(target, lun, &[0x12, 0, 0, 0, 96, 0], Dir::In(96), SCAN_MS).is_err() { return None; }
        let b = self.buf.slice(0, 96);
        // peripheral qualifier 0 (connected) and device type 0 (direct access)
        if b[0] >> 5 != 0 { return None; }
        if b[0] & 0x1F != 0 {
            if b[0] & 0x1F == 5 { crate::klog!("{}: CD/DVD drive (not supported)", at); }
            return None;
        }
        let model = ident(b[8..16].iter().map(|c| *c as char)) + " " + &ident(b[16..32].iter().map(|c| *c as char));
        let model = String::from(model.trim());
        // clears the unit attention every unit raises after a reset
        if let Err(e) = self.cmd(target, lun, &[0; 6], Dir::None, SCAN_MS) { crate::klog!("{}: not ready: {}", at, e); return None; }
        self.buf.slice_mut(0, 32).fill(0);
        if let Err(e) = self.cmd(target, lun, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], Dir::In(8), SCAN_MS) { crate::klog!("{}: READ CAPACITY failed: {}", at, e); return None; }
        let b = self.buf.slice(0, 8);
        let (mut last, mut ss) = (u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as u64, u32::from_be_bytes([b[4], b[5], b[6], b[7]]) as usize);
        if last == 0xFFFF_FFFF {
            // more than 2^32 blocks: READ CAPACITY(16)
            let mut cdb = [0u8; 16];
            cdb[0] = 0x9E; cdb[1] = 0x10; cdb[13] = 32;
            if let Err(e) = self.cmd(target, lun, &cdb, Dir::In(32), SCAN_MS) { crate::klog!("{}: READ CAPACITY(16) failed: {}", at, e); return None; }
            let b = self.buf.slice(0, 32);
            last = u64::from_be_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
            ss = u32::from_be_bytes([b[8], b[9], b[10], b[11]]) as usize;
        }
        if !ss.is_power_of_two() || !(512..=4096).contains(&ss) || last == u64::MAX || (last + 1).checked_mul(ss as u64).is_none() {
            crate::klog!("{}: unsupported geometry ({} blocks of {} bytes)", at, last.wrapping_add(1), ss);
            return None;
        }
        // MODE SENSE(6), all pages: bit 7 of the device specific byte is write protect
        self.buf.slice_mut(0, 192).fill(0);
        let ro = self.cmd(target, lun, &[0x1A, 0, 0x3F, 0, 192, 0], Dir::In(192), SCAN_MS).is_ok() && self.buf.slice(0, 4)[2] & 0x80 != 0;
        // vital product data: unit serial number (80h), block limits (B0h)
        self.buf.slice_mut(0, 255).fill(0);
        let serial = if self.cmd(target, lun, &[0x12, 1, 0x80, 0, 255, 0], Dir::In(255), SCAN_MS).is_ok() && self.buf.slice(0, 4)[1] == 0x80 {
            let b = self.buf.slice(0, 255);
            ident(b[4..4 + (b[3] as usize).min(251)].iter().take_while(|c| **c != 0).map(|c| *c as char))
        } else { String::new() };
        self.buf.slice_mut(0, 64).fill(0);
        let limit = if self.cmd(target, lun, &[0x12, 1, 0xB0, 0, 64, 0], Dir::In(64), SCAN_MS).is_ok() && self.buf.slice(0, 4)[1] == 0xB0 {
            let b = self.buf.slice(0, 64);
            match u32::from_be_bytes([b[8], b[9], b[10], b[11]]) as usize { 0 => usize::MAX, n => n.saturating_mul(ss) }
        } else { usize::MAX };
        if limit < ss { crate::klog!("{}: unusable transfer limit", at); return None; }
        Some((last + 1, ss, ro, model, serial, limit))
    }
}

impl ScsiDisk {
    /// Read into `inp` or write `out`, `n` blocks; the bounce buffer is
    /// filled and emptied under the adapter's lock, which the disks share.
    fn rw(&mut self, lba: u64, n: usize, out: Option<&[u8]>, inp: Option<&mut [u8]>) -> bool {
        let bytes = n * self.ss;
        let (cdb, len) = Self::cdb(lba, n, out.is_some());
        let mut c = self.ctrl.lock();
        c.settle();
        if let Some(o) = out { c.buf.slice_mut(0, bytes).copy_from_slice(&o[..bytes]); }
        let r = match c.cmd(self.target, self.lun, &cdb[..len], if out.is_some() { Dir::Out(bytes) } else { Dir::In(bytes) }, IO_MS) {
            Ok(0) => Ok(()),
            Ok(_) => Err(Fail::Short),
            Err(e) => Err(e),
        };
        match (r, inp) {
            (Ok(()), Some(i)) => { i[..bytes].copy_from_slice(c.buf.slice(0, bytes)); true }
            (Ok(()), None) => true,
            (Err(e), _) => { crate::klog!("{}: {} of {} blocks at {} failed: {}", self.at, if out.is_some() { "write" } else { "read" }, n, lba, e); false }
        }
    }
    fn cdb(lba: u64, n: usize, write: bool) -> ([u8; 16], usize) {
        // the 10-byte commands reach 2 TiB of 512-byte blocks; beyond, 16 bytes
        let mut cdb = [0u8; 16];
        let len = if lba + n as u64 <= 1 << 32 && n <= 0xFFFF {
            cdb[0] = if write { 0x2A } else { 0x28 };
            cdb[2..6].copy_from_slice(&(lba as u32).to_be_bytes());
            cdb[7..9].copy_from_slice(&(n as u16).to_be_bytes());
            10
        } else {
            cdb[0] = if write { 0x8A } else { 0x88 };
            cdb[2..10].copy_from_slice(&lba.to_be_bytes());
            cdb[10..14].copy_from_slice(&(n as u32).to_be_bytes());
            16
        };
        (cdb, len)
    }
    fn fits(&self, lba: u64, bytes: usize) -> bool { let n = bytes / self.ss; n > 0 && n * self.ss <= self.max_xfer && lba.checked_add(n as u64).is_some_and(|e| e <= self.sectors) }
}

impl Disk for ScsiDisk {
    // (one adapter for several disks: once more does no harm)
    fn resume(&mut self, lost: bool) { let mut c = self.ctrl.lock(); if lost && !c.dead { c.again(); } }
    fn sector_size(&self) -> usize { self.ss }
    fn sectors(&self) -> u64 { self.sectors }
    fn max_xfer(&self) -> usize { self.max_xfer }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let n = buf.len() / self.ss;
        if n == 0 || n * self.ss > self.max_xfer || lba.checked_add(n as u64).map_or(true, |e| e > self.sectors) { return false; }
        self.rw(lba, n, None, Some(buf))
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool {
        let n = buf.len() / self.ss;
        if self.ro || n == 0 || n * self.ss > self.max_xfer || lba.checked_add(n as u64).map_or(true, |e| e > self.sectors) { return false; }
        self.rw(lba, n, Some(buf), None)
    }
    fn fetch(&mut self, lba: u64, bytes: usize, sink: &mut dyn FnMut(usize, &[u8])) -> bool {
        if !self.fits(lba, bytes) { return false; }
        let (cdb, len) = Self::cdb(lba, bytes / self.ss, false);
        // (another disk of the adapter may be at work: `read` waits for it)
        let Some(mut c) = self.ctrl.try_lock() else { return false };
        if c.going.is_some() || !c.vq.roomy() || !c.hand_in(self.target, self.lun, &cdb[..len], Dir::In(bytes)) { return false; }
        c.going = Some(Going { target: self.target, lun: self.lun, cdb, len, dir: Dir::In(bytes), lba, since: crate::arch::pit::uptime_us() });
        let since = crate::arch::pit::uptime_us();
        while c.vq.pop().is_none() {
            if c.vq.broken() || crate::arch::pit::uptime_us() - since > IO_MS * 1000 { return false; }
            crate::arch::smp::serve();
            core::hint::spin_loop();
        }
        c.going = None;
        if !matches!(c.verdict(), Ok((GOOD, 0, _))) { return false; }
        sink(0, c.buf.slice(0, bytes));
        true
    }
    fn begin_write(&mut self, lba: u64, buf: &[u8]) -> bool {
        if self.ro || !self.fits(lba, buf.len()) { return false; }
        let bytes = buf.len() / self.ss * self.ss;
        let (cdb, len) = Self::cdb(lba, buf.len() / self.ss, true);
        let mut c = self.ctrl.lock();
        c.settle();
        c.buf.slice_mut(0, bytes).copy_from_slice(&buf[..bytes]);
        c.begin(self.target, self.lun, cdb, len, Dir::Out(bytes), lba)
    }
    fn begin_flush(&mut self) -> bool {
        let mut c = self.ctrl.lock();
        if self.ro || self.no_sync { return !c.dead; }
        c.settle();
        let mut cdb = [0u8; 16];
        cdb[0] = 0x35;
        c.begin(self.target, self.lun, cdb, 10, Dir::None, 0)
    }
    fn poll(&mut self) -> (bool, bool) {
        let mut c = self.ctrl.lock();
        c.look();
        let g = c.going.filter(|g| (g.target, g.lun) == (self.target, self.lun));
        (g.is_some_and(|g| g.dir != Dir::None), g.is_some_and(|g| g.dir == Dir::None))
    }
    fn room(&mut self) -> Option<bool> { Some(!self.ctrl.lock().look()) }
    fn finish(&mut self) { self.ctrl.lock().settle(); }
    fn failed(&mut self) -> bool {
        let mut c = self.ctrl.lock();
        let n = c.failed.len();
        c.failed.retain(|f| *f != (self.target, self.lun));
        c.failed.len() != n
    }
    fn flush(&mut self) -> bool {
        if self.ro || self.no_sync { return !self.ctrl.lock().dead; }
        // SYNCHRONIZE CACHE(10), the whole unit
        let r = self.ctrl.lock().cmd(self.target, self.lun, &[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], Dir::None, 2 * IO_MS);
        match r {
            Ok(_) => true,
            // illegal request: a unit without a cache has nothing to synchronize
            Err(Fail::Sense(5, _, _)) => { self.no_sync = true; true }
            Err(e) => { crate::klog!("{}: flush failed: {}", self.at, e); false }
        }
    }
    fn read_only(&self) -> bool { self.ro }
    fn model(&self) -> String { self.model.clone() }
    fn serial(&self) -> String { self.serial.clone() }
    fn kind(&self) -> &'static str { "SCSI" }
}
