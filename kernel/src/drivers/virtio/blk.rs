//! virtio-blk: the paravirtual disk of KVM/QEMU and most clouds (/dev/vdX,
//! Linux's names). One request at a time through a bounce buffer, polled.
//! A request that the device never answers ends in a reset and a fresh
//! handshake: the device then no longer holds our buffers, and later I/O
//! can work again.
use super::{addr, Device, RunError, Seg, Virtq, F_ANY_LAYOUT, F_INDIRECT_DESC, VENDOR};
use crate::drivers::block::{ident, register_as, Disk, Naming};
use crate::drivers::net::Dma;
use crate::drivers::pci::{self, PciDevice};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

// feature bits (5.2.3)
const F_SIZE_MAX: u64 = 1 << 1;
const F_SEG_MAX: u64 = 1 << 2;
const F_RO: u64 = 1 << 5;
const F_BLK_SIZE: u64 = 1 << 6;
const F_FLUSH: u64 = 1 << 9;
const F_TOPOLOGY: u64 = 1 << 10;
const F_DISCARD: u64 = 1 << 13;
/// Write-zeroes, multiqueue and the cache mode switch are left out:
/// nothing above this driver would use them.
const WANT: u64 = F_SIZE_MAX | F_SEG_MAX | F_RO | F_BLK_SIZE | F_FLUSH | F_TOPOLOGY | F_INDIRECT_DESC | F_ANY_LAYOUT | F_DISCARD;

const T_IN: u32 = 0;
const T_OUT: u32 = 1;
const T_FLUSH: u32 = 4;
const T_GET_ID: u32 = 8;
const T_DISCARD: u32 = 11;

const S_OK: u8 = 0;
const S_UNSUPP: u8 = 2;

/// Bounce buffer: what the block layer passes down in one call.
const XFER: usize = 256 * 1024;
/// A host can be slow (a cold image, a busy storage back end), but not this slow.
const TIMEOUT_MS: u64 = 30_000;
/// The status byte's place in the header page, clear of the 16-byte header.
const STATUS_OFF: usize = 64;

pub struct VirtioBlk {
    dev: Device,
    vq: Virtq,
    hdr: Dma,
    buf: Dma,
    name: String,
    sectors: u64,
    ss: usize,
    ro: bool,
    flush: bool,
    /// how many blocks can be given back at a time
    trim: u64,
    serial: String,
    /// largest data buffer of one descriptor, and of one request
    seg: usize,
    max_xfer: usize,
    dead: bool,
    /// The write (block, blocks) or flush (no blocks) nobody waits for, since when.
    going: Option<(u64, usize, u64)>,
    failed: bool,
}

pub fn probe() {
    let devs: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.vendor == VENDOR && matches!(d.device, 0x1001 | 0x1042)).cloned().collect();
    for d in devs {
        match attach(&d) {
            Ok(disk) => { register_as(Box::new(disk), Naming::Vd); }
            Err(e) => crate::klog!("vtblk {}: {}", addr(&d), e),
        }
    }
}

/// Features, queue, DRIVER_OK: the part of the handshake after the reset.
fn start(dev: &mut Device, vq: Option<&mut Virtq>) -> Result<Option<Virtq>, &'static str> {
    dev.negotiate(WANT, 0)?;
    let r = match vq {
        Some(vq) => dev.program(vq).map(|_| None),
        None => dev.queue(0, 256).map(Some),
    };
    match r { Ok(q) => { dev.driver_ok(); Ok(q) } Err(e) => { dev.fail(); Err(e) } }
}

fn attach(d: &PciDevice) -> Result<VirtioBlk, &'static str> {
    let mut dev = Device::open(d)?;
    let vq = start(&mut dev, None)?.ok_or("no request queue")?;
    let hdr = Dma::new(4096).ok_or("out of memory")?;
    let buf = Dma::new(XFER).ok_or("out of memory")?;
    let mut b = VirtioBlk { dev, vq, hdr, buf, name: addr(d), sectors: 0, ss: 512, ro: false, flush: false, trim: 0, serial: String::new(), seg: XFER, max_xfer: XFER, dead: false, going: None, failed: false };
    if let Err(e) = b.configure() { b.dev.fail(); return Err(e); }
    b.serial = b.get_id();
    crate::klog!("vtblk {}: {}, queue of {}{}{}{}{}", b.name, b.dev.transport(), b.vq.size(), if b.dev.has(F_INDIRECT_DESC) { ", indirect descriptors" } else { "" },
        if b.ro { ", read-only" } else { "" }, if b.flush { ", write cache" } else { "" },
        if b.seg < XFER { alloc::format!(", requests of {} KiB in buffers of {} bytes", b.max_xfer >> 10, b.seg) } else { String::new() });
    Ok(b)
}

impl VirtioBlk {
    /// Read the geometry and the limits for the negotiated features.
    fn configure(&mut self) -> Result<(), &'static str> {
        let short = "the device configuration is too short";
        // capacity is always in 512-byte units (5.2.4)
        let cap = self.dev.cfg64(0).ok_or(short)?;
        self.ss = if self.dev.has(F_BLK_SIZE) { self.dev.cfg32(20).ok_or(short)? as usize } else { 512 };
        if !self.ss.is_power_of_two() || !(512..=4096).contains(&self.ss) { return Err("unsupported logical block size"); }
        let per = (self.ss / 512) as u64;
        self.sectors = cap / per;
        if self.sectors == 0 || cap > u64::MAX / 512 { return Err("the device reports no usable capacity"); }
        self.ro = self.dev.has(F_RO);
        self.flush = self.dev.has(F_FLUSH);
        self.trim = if self.dev.has(F_DISCARD) && !self.ro { self.dev.cfg32(36).unwrap_or(0) as u64 / per } else { 0 };
        // a data buffer may be at most size_max bytes, a request at most
        // seg_max of them, and the whole chain (header and status too) must
        // fit the queue
        self.seg = XFER;
        if self.dev.has(F_SIZE_MAX) {
            let m = self.dev.cfg32(8).ok_or(short)? as usize;
            if m < self.ss { return Err("the device's largest segment is smaller than a block"); }
            self.seg = (m.min(XFER) / self.ss) * self.ss;
        }
        // `vtblk_seg=N` on the kernel command line caps a data buffer at N
        // bytes, as a device with a small SIZE_MAX would: every request
        // then is a long chain (a test aid; QEMU never sets SIZE_MAX)
        if let Some(n) = crate::cmdline_arg("vtblk_seg").and_then(|v| v.parse::<usize>().ok()) { self.seg = self.seg.min((n / self.ss).max(1) * self.ss); }
        let mut segs = self.vq.max_chain().saturating_sub(2);
        if self.dev.has(F_SEG_MAX) { segs = segs.min(self.dev.cfg32(12).ok_or(short)? as usize); }
        if segs == 0 { return Err("the queue has no room for a data buffer"); }
        self.max_xfer = self.seg.saturating_mul(segs).min(XFER);
        if self.dev.has(F_TOPOLOGY) {
            if let Some(exp) = self.dev.cfg8(24).filter(|e| *e > 0 && *e < 16) {
                crate::klog!("vtblk {}: physical blocks of {} bytes", self.name, self.ss << exp);
            }
        }
        Ok(())
    }

    /// After a timeout or a ring fault. The request that failed stays failed.
    fn recover(&mut self, why: RunError) {
        crate::klog!("vtblk {}: {}{}; resetting the device", self.name,
            match why { RunError::Timeout => "request timed out", RunError::Broken => "the device corrupted its queue", RunError::Rejected => "request did not fit the queue" },
            if self.dev.needs_reset() { " (the device asks for a reset)" } else { "" });
        self.again();
    }

    /// Reset, shake hands again.
    fn again(&mut self) {
        let (ss, sectors, ro) = (self.ss, self.sectors, self.ro);
        let r = self.dev.restart().and_then(|_| start(&mut self.dev, Some(&mut self.vq))).and_then(|_| self.configure());
        match r {
            // a disk that changed shape under mounted filesystems is not the disk we knew
            Ok(()) if (self.ss, self.sectors) != (ss, sectors) || self.ro != ro => { self.dead = true; crate::klog!("vtblk {}: the disk changed size or mode across the reset; I/O is stopped", self.name); }
            Ok(()) => {}
            Err(e) => { self.dead = true; self.dev.fail(); crate::klog!("vtblk {}: reset failed ({}); I/O is stopped", self.name, e); }
        }
    }

    /// One request: header, `len` bytes of the bounce buffer, status byte.
    /// Returns the device's status.
    fn request(&mut self, typ: u32, sector: u64, len: usize, to_device: bool) -> Option<u8> {
        self.wait();
        if self.dead { return None; }
        let segs = self.compose(typ, sector, len, to_device);
        match self.vq.run(&segs, TIMEOUT_MS) {
            Ok(_) => Some(self.status()),
            Err(e) => { self.recover(e); None }
        }
    }
    fn status(&self) -> u8 { unsafe { core::ptr::read_volatile(self.hdr.at::<u8>(STATUS_OFF)) } }
    fn head(&mut self, typ: u32, sector: u64) {
        unsafe {
            *self.hdr.at::<u32>(0) = typ;
            *self.hdr.at::<u32>(4) = 0;
            *self.hdr.at::<u64>(8) = sector;
            *self.hdr.at::<u8>(STATUS_OFF) = 0xFF; // anything but a status the device could mean
        }
    }
    fn compose(&mut self, typ: u32, sector: u64, len: usize, to_device: bool) -> Vec<Seg> {
        self.head(typ, sector);
        let mut segs: Vec<Seg> = Vec::with_capacity(len / self.seg + 3);
        segs.push(Seg::out(self.hdr.phys, 16));
        let mut done = 0;
        while done < len {
            let n = (len - done).min(self.seg);
            segs.push(Seg { addr: self.buf.phys + done as u64, len: n as u32, write: !to_device });
            done += n;
        }
        segs.push(Seg::inp(self.hdr.phys + STATUS_OFF as u64, 1));
        segs
    }
    /// Begin a write of `n` blocks of the buffer, or with 0 a flush.
    fn begin(&mut self, lba: u64, n: usize) -> bool {
        let segs = self.compose(if n > 0 { T_OUT } else { T_FLUSH }, lba * (self.ss / 512) as u64, n * self.ss, true);
        if self.vq.add(&segs, 0).is_none() { return false; }
        self.vq.kick();
        self.going = Some((lba, n, crate::arch::pit::uptime_us()));
        true
    }
    /// Look at it. True: it is not at its end.
    fn look(&mut self) -> bool {
        let Some((lba, n, since)) = self.going else { return false };
        let what = if n > 0 { "write" } else { "flush" };
        if self.vq.pop().is_some() {
            let s = self.status();
            if s != S_OK { self.failed = true; crate::klog!("vtblk {}: {} of {} blocks at {} failed (status {})", self.name, what, n, lba, s); }
        } else if self.vq.broken() || crate::arch::pit::uptime_us() - since > TIMEOUT_MS * 1000 {
            self.failed = true;
            self.going = None;
            self.recover(if self.vq.broken() { RunError::Broken } else { RunError::Timeout });
        } else { return true; }
        self.going = None;
        false
    }
    fn wait(&mut self) { while self.look() { crate::arch::smp::serve(); core::hint::spin_loop(); } }

    /// VIRTIO_BLK_T_GET_ID: up to 20 bytes, not necessarily terminated.
    fn get_id(&mut self) -> String {
        self.buf.slice_mut(0, 20).fill(0);
        match self.request(T_GET_ID, 0, 20, false) {
            Some(S_OK) => { let id = self.buf.slice(0, 20); ident(id[..id.iter().position(|&c| c == 0).unwrap_or(20)].iter().map(|b| *b as char)) }
            _ => String::new(),
        }
    }

    fn rw(&mut self, lba: u64, n: usize, write: bool) -> bool {
        let sector = lba * (self.ss / 512) as u64;
        match self.request(if write { T_OUT } else { T_IN }, sector, n * self.ss, write) {
            Some(S_OK) => true,
            Some(s) => {
                crate::klog!("vtblk {}: {} of {} blocks at {} failed ({})", self.name, if write { "write" } else { "read" }, n, lba,
                    match s { 1 => "I/O error", S_UNSUPP => "unsupported request", _ => "no status from the device" });
                false
            }
            None => false,
        }
    }
}

impl Disk for VirtioBlk {
    fn resume(&mut self, lost: bool) { if lost && !self.dead { self.again(); } }
    fn sector_size(&self) -> usize { self.ss }
    fn sectors(&self) -> u64 { self.sectors }
    fn max_xfer(&self) -> usize { self.max_xfer }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let n = buf.len() / self.ss;
        if n == 0 || n * self.ss > self.max_xfer || lba.checked_add(n as u64).map_or(true, |e| e > self.sectors) { return false; }
        self.wait();
        if !self.rw(lba, n, false) { return false; }
        buf[..n * self.ss].copy_from_slice(self.buf.slice(0, n * self.ss));
        true
    }
    fn fetch(&mut self, lba: u64, bytes: usize, sink: &mut dyn FnMut(usize, &[u8])) -> bool {
        let n = bytes / self.ss;
        if self.dead || self.going.is_some() || n == 0 || bytes > self.seg.min(self.max_xfer) || lba.checked_add(n as u64).map_or(true, |e| e > self.sectors) { return false; }
        self.head(T_IN, lba * (self.ss / 512) as u64);
        let segs = [Seg::out(self.hdr.phys, 16), Seg::inp(self.buf.phys, bytes), Seg::inp(self.hdr.phys + STATUS_OFF as u64, 1)];
        if self.vq.add(&segs, 0).is_none() { return false; }
        self.vq.kick();
        self.going = Some((lba, n, crate::arch::pit::uptime_us()));
        // (what goes wrong is told by the read that follows)
        while self.vq.pop().is_none() {
            if self.vq.broken() || crate::arch::pit::uptime_us() - self.going.unwrap().2 > TIMEOUT_MS * 1000 { return false; }
            crate::arch::smp::serve();
            core::hint::spin_loop();
        }
        self.going = None;
        if self.status() != S_OK { return false; }
        sink(0, self.buf.slice(0, bytes));
        true
    }
    fn begin_write(&mut self, lba: u64, buf: &[u8]) -> bool {
        self.wait();
        let n = buf.len() / self.ss;
        if self.dead || self.ro || n == 0 || n * self.ss > self.max_xfer || lba.checked_add(n as u64).map_or(true, |e| e > self.sectors) { return false; }
        self.buf.slice_mut(0, n * self.ss).copy_from_slice(&buf[..n * self.ss]);
        self.begin(lba, n)
    }
    fn begin_flush(&mut self) -> bool {
        self.wait();
        if !self.flush || self.ro || self.dead { return !self.dead; }
        self.begin(0, 0)
    }
    fn poll(&mut self) -> (bool, bool) { if !self.look() { return (false, false); } let write = self.going.is_some_and(|g| g.1 > 0); (write, !write) }
    fn room(&mut self) -> Option<bool> { Some(!self.look()) }
    fn finish(&mut self) { self.wait(); }
    fn failed(&mut self) -> bool { core::mem::take(&mut self.failed) }
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool {
        self.wait();
        let n = buf.len() / self.ss;
        if self.ro || n == 0 || n * self.ss > self.max_xfer || lba.checked_add(n as u64).map_or(true, |e| e > self.sectors) { return false; }
        self.buf.slice_mut(0, n * self.ss).copy_from_slice(&buf[..n * self.ss]);
        self.rw(lba, n, true)
    }
    fn discard_max(&self) -> u64 { self.trim }
    fn discard(&mut self, lba: u64, n: u64) -> bool {
        if n == 0 || n > self.trim || lba + n > self.sectors { return false; }
        self.wait();
        let per = (self.ss / 512) as u64;
        let b = self.buf.slice_mut(0, 16);
        b[..8].copy_from_slice(&(lba * per).to_le_bytes());
        b[8..12].copy_from_slice(&((n * per) as u32).to_le_bytes());
        b[12..].fill(0);
        self.request(T_DISCARD, 0, 16, true) == Some(S_OK)
    }
    fn flush(&mut self) -> bool {
        // without the feature the device has no volatile cache to flush
        if !self.flush || self.ro { return !self.dead; }
        match self.request(T_FLUSH, 0, 0, false) {
            Some(S_OK) => true,
            Some(_) => { crate::klog!("vtblk {}: flush failed", self.name); false }
            None => false,
        }
    }
    fn read_only(&self) -> bool { self.ro }
    fn model(&self) -> String { String::from("Block Device") }
    fn serial(&self) -> String { self.serial.clone() }
    fn kind(&self) -> &'static str { "VirtIO" }
}
