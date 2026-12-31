//! VirtIO 1.x core for the paravirtual devices of KVM/QEMU and the clouds:
//! both PCI transports behind one interface (the modern one, found through
//! vendor capabilities, and the legacy I/O port interface of transitional
//! devices) and split virtqueues. Like the other drivers everything is
//! polled: interrupts stay off, every wait is bounded.
//!
//! The host is not trusted with kernel memory: whatever it returns (used
//! ring entries, lengths, configuration fields) is checked before use, and
//! the chain links are kept in our own memory, not read back from the ring.
pub mod blk;
pub mod gpu;
pub mod net;
pub mod rng;
pub mod scsi;

use crate::arch::cpu::{inb, inl, inw, outb, outl, outw};
use crate::arch::pit;
use crate::drivers::net::{bar, barrier, map_mmio, Dma};
use crate::drivers::pci::{self, PciDevice};
use alloc::vec;
use alloc::vec::Vec;
use core::ptr::{read_volatile, write_volatile};

pub const VENDOR: u16 = 0x1af4;

// device status bits (2.1)
const ACKNOWLEDGE: u8 = 1;
const DRIVER: u8 = 2;
const DRIVER_OK: u8 = 4;
const FEATURES_OK: u8 = 8;
const NEEDS_RESET: u8 = 64;
const FAILED: u8 = 128;

// feature bits that belong to the transport and the ring (6)
/// Legacy only: header and data need not be in separate descriptors.
pub const F_ANY_LAYOUT: u64 = 1 << 27;
pub const F_INDIRECT_DESC: u64 = 1 << 28;
pub const F_VERSION_1: u64 = 1 << 32;
/// Addresses go through the platform's DMA translation. FreeTNU never turns
/// an IOMMU on, so bus addresses are physical addresses and this is free to
/// accept; a device that requires it refuses a driver that does not.
pub const F_ACCESS_PLATFORM: u64 = 1 << 33;
/// The device wants real memory barriers, not only compiler ones: that is
/// what `barrier()` gives.
pub const F_ORDER_PLATFORM: u64 = 1 << 36;

const DESC_NEXT: u16 = 1;
const DESC_WRITE: u16 = 2;
const DESC_INDIRECT: u16 = 4;
/// avail.flags: the driver polls, the device need not interrupt
const AVAIL_NO_INTERRUPT: u16 = 1;
/// used.flags: the device is busy with the queue anyway, no kick needed
const USED_NO_NOTIFY: u16 = 1;

/// Largest queue we set up on a modern device (which lets the driver choose).
const QUEUE_MAX: u16 = 256;
/// The most that is mapped of one capability's window.
const REGION_MAX: u32 = 1 << 20;
/// Entries of the indirect table: one 4 KiB page.
const INDIRECT_MAX: usize = 256;

/// A window of a BAR: memory mapped or I/O ports. Accesses outside it (or,
/// in memory, not aligned to their size) read as zero and write nothing.
#[derive(Clone, Copy)]
enum Region { Mem { base: u64, len: u32 }, Io { base: u16, len: u32 } }

impl Region {
    fn len(&self) -> u32 { match *self { Region::Mem { len, .. } | Region::Io { len, .. } => len } }
    fn within(&self, off: u32, n: u32) -> bool { off.checked_add(n).map_or(false, |e| e <= self.len()) }
    /// May a register of `n` bytes at `off` be accessed?
    fn ok(&self, off: u32, n: u32) -> bool {
        let aligned = match *self { Region::Mem { base, .. } => (base + off as u64) % n as u64 == 0, Region::Io { .. } => true };
        aligned && self.within(off, n)
    }
    fn r8(&self, off: u32) -> u8 {
        if !self.ok(off, 1) { return 0; }
        unsafe { match *self { Region::Mem { base, .. } => crate::arch::cpu::mmio_read((base + off as u64) as *const u8), Region::Io { base, .. } => inb(base + off as u16) } }
    }
    fn r16(&self, off: u32) -> u16 {
        if !self.ok(off, 2) { return 0; }
        unsafe { match *self { Region::Mem { base, .. } => crate::arch::cpu::mmio_read((base + off as u64) as *const u16), Region::Io { base, .. } => inw(base + off as u16) } }
    }
    fn r32(&self, off: u32) -> u32 {
        if !self.ok(off, 4) { return 0; }
        unsafe { match *self { Region::Mem { base, .. } => crate::arch::cpu::mmio_read((base + off as u64) as *const u32), Region::Io { base, .. } => inl(base + off as u16) } }
    }
    fn w8(&self, off: u32, v: u8) {
        if !self.ok(off, 1) { return; }
        unsafe { match *self { Region::Mem { base, .. } => crate::arch::cpu::mmio_write((base + off as u64) as *mut u8, v), Region::Io { base, .. } => outb(base + off as u16, v) } }
    }
    fn w16(&self, off: u32, v: u16) {
        if !self.ok(off, 2) { return; }
        unsafe { match *self { Region::Mem { base, .. } => crate::arch::cpu::mmio_write((base + off as u64) as *mut u16, v), Region::Io { base, .. } => outw(base + off as u16, v) } }
    }
    fn w32(&self, off: u32, v: u32) {
        if !self.ok(off, 4) { return; }
        unsafe { match *self { Region::Mem { base, .. } => crate::arch::cpu::mmio_write((base + off as u64) as *mut u32, v), Region::Io { base, .. } => outl(base + off as u16, v) } }
    }
    /// 64-bit fields are written as two halves, low first (4.1.3.1).
    fn w64(&self, off: u32, v: u64) { self.w32(off, v as u32); self.w32(off + 4, (v >> 32) as u32); }
}

// offsets in the modern common configuration (4.1.4.3)
const C_DFSELECT: u32 = 0;
const C_DF: u32 = 4;
const C_GFSELECT: u32 = 8;
const C_GF: u32 = 12;
const C_MSIX: u32 = 16;
const C_STATUS: u32 = 20;
const C_GENERATION: u32 = 21;
const C_Q_SELECT: u32 = 22;
const C_Q_SIZE: u32 = 24;
const C_Q_MSIX: u32 = 26;
const C_Q_ENABLE: u32 = 28;
const C_Q_NOFF: u32 = 30;
const C_Q_DESC: u32 = 32;
const C_Q_DRIVER: u32 = 40;
const C_Q_DEVICE: u32 = 48;
const C_LEN: u32 = 56;

// registers of the legacy interface (4.1.4.10), without MSI-X
const L_DF: u16 = 0;
const L_GF: u16 = 4;
const L_Q_PFN: u16 = 8;
const L_Q_SIZE: u16 = 12;
const L_Q_SELECT: u16 = 14;
const L_Q_NOTIFY: u16 = 16;
const L_STATUS: u16 = 18;
const L_CONFIG: u16 = 20;

#[derive(Clone, Copy)]
enum Transport {
    Legacy { io: u16 },
    Modern { common: Region, notify: Region, mult: u32, cfg: Option<Region> },
}

/// Where a queue's "buffers available" notification goes.
#[derive(Clone, Copy)]
enum Notify { Port(u16), Reg(Region, u32) }

/// One VirtIO PCI function after reset, with ACKNOWLEDGE and DRIVER set.
pub struct Device {
    pub pci: PciDevice,
    t: Transport,
    /// What was negotiated.
    pub features: u64,
}

fn pci8(d: &PciDevice, off: u8) -> u8 { (pci::read32(d.bus, d.dev, d.func, off & !3) >> ((off & 3) * 8)) as u8 }

/// The first usable capability of each kind (4.1.4): the device lists them
/// in its order of preference.
fn modern_caps(d: &PciDevice) -> Option<Transport> {
    if pci::read32(d.bus, d.dev, d.func, 0x04) & (1 << 20) == 0 { return None; }
    let (mut common, mut notify, mut cfg) = (None, None, None);
    let mut p = pci8(d, 0x34) & 0xFC;
    for _ in 0..48 {
        if p < 0x40 { break; }
        let next = pci8(d, p + 1) & 0xFC;
        // vendor specific, long enough for struct virtio_pci_cap
        if pci8(d, p) == 0x09 && pci8(d, p + 2) >= 16 && p <= 0xFC - 20 {
            let (kind, b) = (pci8(d, p + 3), pci8(d, p + 4));
            let off = pci::read32(d.bus, d.dev, d.func, p + 8);
            let len = pci::read32(d.bus, d.dev, d.func, p + 12);
            let region = || -> Option<Region> {
                if b > 5 || len == 0 { return None; }
                // no structure of the specification comes near this; a
                // device that claims gigabytes does not get them mapped
                let len = len.min(REGION_MAX);
                let (base, io) = bar(d, b);
                let start = base.checked_add(off as u64)?;
                start.checked_add(len as u64)?;
                if io {
                    if base == 0 || start + len as u64 > 0x1_0000 { return None; }
                    Some(Region::Io { base: start as u16, len })
                } else {
                    if base == 0 { return None; }
                    Some(Region::Mem { base: map_mmio(start, len as u64), len })
                }
            };
            match kind {
                1 if common.is_none() && len >= C_LEN => common = region(),
                2 if notify.is_none() && pci8(d, p + 2) >= 20 => notify = region().map(|r| (r, pci::read32(d.bus, d.dev, d.func, p + 16))),
                4 if cfg.is_none() => cfg = region(),
                _ => {} // ISR (we poll), PCI configuration access, shared memory, vendor data
            }
        }
        p = next;
    }
    let (notify, mult) = notify?;
    Some(Transport::Modern { common: common?, notify, mult, cfg })
}

fn wait(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let start = pit::uptime_us();
    while pit::uptime_us() - start < ms * 1000 { if f() { return true; } core::hint::spin_loop(); }
    f()
}

/// I/O, memory, bus master; INTx off: nothing here waits for an interrupt.
fn enable(d: &PciDevice) {
    let cmd = pci::read32(d.bus, d.dev, d.func, 0x04);
    pci::write32(d.bus, d.dev, d.func, 0x04, (cmd & 0xFFFF) | 0x7 | (1 << 10));
    // MSI-X off as well: enabled, it would move the legacy device configuration
    if let Some(c) = crate::drivers::irq::find_cap(d, 0x11) {
        let v = pci::read32(d.bus, d.dev, d.func, c);
        if v & (1 << 31) != 0 { pci::write32(d.bus, d.dev, d.func, c, v & !(1 << 31)); }
    }
}

impl Device {
    /// Find the transport, reset the device and announce a driver.
    pub fn open(d: &PciDevice) -> Result<Device, &'static str> {
        enable(d);
        let t = match modern_caps(d) {
            Some(t) => t,
            None => {
                let (base, io) = bar(d, 0);
                // 0x1040 and up are modern only; a legacy interface is an I/O BAR 0
                // (with room for its registers and 256 bytes of configuration)
                if d.device >= 0x1040 || !io || base == 0 || base > 0xFE00 { return Err("no usable VirtIO interface (neither the 1.x capabilities nor a legacy I/O BAR)"); }
                Transport::Legacy { io: base as u16 }
            }
        };
        let mut dev = Device { pci: *d, t, features: 0 };
        dev.reset()?;
        dev.set_status(ACKNOWLEDGE);
        dev.set_status(ACKNOWLEDGE | DRIVER);
        Ok(dev)
    }

    pub fn modern(&self) -> bool { matches!(self.t, Transport::Modern { .. }) }
    pub fn transport(&self) -> &'static str { if self.modern() { "VirtIO 1.x" } else { "legacy VirtIO" } }

    pub fn status(&self) -> u8 {
        match self.t { Transport::Legacy { io } => unsafe { inb(io + L_STATUS) }, Transport::Modern { common, .. } => common.r8(C_STATUS) }
    }
    fn set_status(&self, s: u8) {
        match self.t { Transport::Legacy { io } => unsafe { outb(io + L_STATUS, s) }, Transport::Modern { common, .. } => common.w8(C_STATUS, s) }
    }
    /// The device gave up and wants to be reset (2.1.2).
    pub fn needs_reset(&self) -> bool { self.status() & NEEDS_RESET != 0 }

    /// Writing 0 resets; a 1.x device is done when the status reads 0 again.
    pub fn reset(&mut self) -> Result<(), &'static str> {
        self.set_status(0);
        self.features = 0;
        if self.modern() && !wait(|| self.status() == 0, 1000) { return Err("the device does not come out of reset"); }
        Ok(())
    }

    /// Re-run the start of the handshake after a `reset`.
    pub fn restart(&mut self) -> Result<(), &'static str> {
        self.reset()?;
        self.set_status(ACKNOWLEDGE);
        self.set_status(ACKNOWLEDGE | DRIVER);
        Ok(())
    }

    /// Tell the device we give up on it (3.1.1).
    pub fn fail(&mut self) { let s = self.status(); self.set_status(s | FAILED); }

    pub fn device_features(&self) -> u64 {
        match self.t {
            Transport::Legacy { io } => unsafe { inl(io + L_DF) as u64 },
            Transport::Modern { common, .. } => {
                common.w32(C_DFSELECT, 0);
                let lo = common.r32(C_DF) as u64;
                common.w32(C_DFSELECT, 1);
                lo | (common.r32(C_DF) as u64) << 32
            }
        }
    }

    /// Accept the offered features among `want` (plus what the transport
    /// itself needs); `need` must all be there. On a 1.x device this ends
    /// with the FEATURES_OK check; on failure the device is marked FAILED.
    pub fn negotiate(&mut self, want: u64, need: u64) -> Result<(), &'static str> {
        let offered = self.device_features();
        let r = (|| {
            let accept = match self.t {
                Transport::Legacy { .. } => offered & want & 0xFFFF_FFFF,
                Transport::Modern { .. } => {
                    if offered & F_VERSION_1 == 0 { return Err("the device does not offer VIRTIO_F_VERSION_1"); }
                    offered & (want | F_VERSION_1 | F_ACCESS_PLATFORM | F_ORDER_PLATFORM)
                }
            };
            if accept & need != need { return Err("the device lacks a feature this driver needs"); }
            match self.t {
                Transport::Legacy { io } => unsafe { outl(io + L_GF, accept as u32) },
                Transport::Modern { common, .. } => {
                    common.w32(C_GFSELECT, 0);
                    common.w32(C_GF, accept as u32);
                    common.w32(C_GFSELECT, 1);
                    common.w32(C_GF, (accept >> 32) as u32);
                    self.set_status(ACKNOWLEDGE | DRIVER | FEATURES_OK);
                    // the device clears the bit again when it cannot work with this set
                    if self.status() & FEATURES_OK == 0 { return Err("the device refused the negotiated features"); }
                }
            }
            Ok(accept)
        })();
        match r { Ok(f) => { self.features = f; Ok(()) } Err(e) => { self.fail(); Err(e) } }
    }

    pub fn has(&self, f: u64) -> bool { self.features & f != 0 }

    /// DRIVER_OK: the device is live; queues may be kicked from here on.
    pub fn driver_ok(&mut self) {
        let s = self.status();
        self.set_status(s | DRIVER_OK);
    }

    /// Read device specific configuration; false when it is not all there.
    /// A 1.x device may change it under us: the generation counter tells.
    pub fn cfg_read(&self, off: u32, buf: &mut [u8]) -> bool {
        match self.t {
            Transport::Legacy { io } => {
                if off as usize + buf.len() > 256 { return false; }
                for (i, b) in buf.iter_mut().enumerate() { *b = unsafe { inb(io + L_CONFIG + off as u16 + i as u16) }; }
                true
            }
            Transport::Modern { common, cfg, .. } => {
                let Some(cfg) = cfg else { return false };
                if !cfg.within(off, buf.len() as u32) { return false; }
                for _ in 0..16 {
                    let gen = common.r8(C_GENERATION);
                    for (i, b) in buf.iter_mut().enumerate() { *b = cfg.r8(off + i as u32); }
                    if common.r8(C_GENERATION) == gen { return true; }
                }
                false
            }
        }
    }
    pub fn cfg8(&self, off: u32) -> Option<u8> { let mut b = [0u8; 1]; self.cfg_read(off, &mut b).then(|| b[0]) }
    pub fn cfg16(&self, off: u32) -> Option<u16> { let mut b = [0u8; 2]; self.cfg_read(off, &mut b).then(|| u16::from_le_bytes(b)) }
    pub fn cfg32(&self, off: u32) -> Option<u32> { let mut b = [0u8; 4]; self.cfg_read(off, &mut b).then(|| u32::from_le_bytes(b)) }
    pub fn cfg64(&self, off: u32) -> Option<u64> { let mut b = [0u8; 8]; self.cfg_read(off, &mut b).then(|| u64::from_le_bytes(b)) }

    /// Set up queue `index` with at most `max` entries.
    pub fn queue(&mut self, index: u16, max: u16) -> Result<Virtq, &'static str> {
        let size = match self.t {
            Transport::Legacy { io } => unsafe {
                outw(io + L_Q_SELECT, index);
                inw(io + L_Q_SIZE) // the device's size is the size
            },
            Transport::Modern { common, .. } => {
                common.w16(C_Q_SELECT, index);
                let dev_max = common.r16(C_Q_SIZE);
                let cap = max.min(QUEUE_MAX).max(2);
                // the largest power of two within both limits
                if dev_max == 0 { 0 } else { 1 << (15 - dev_max.min(cap).leading_zeros() as u16) }
            }
        };
        if size == 0 { return Err("the device does not have this queue"); }
        if !size.is_power_of_two() || size > 32768 { return Err("the device reports an invalid queue size"); }
        let mut vq = Virtq::new(index, size).ok_or("out of memory for a virtqueue")?;
        if self.has(F_INDIRECT_DESC) { vq.ind = Some(Dma::new(INDIRECT_MAX * 16).ok_or("out of memory for a virtqueue")?); }
        self.program(&mut vq)?;
        Ok(vq)
    }

    /// Hand the queue's memory to the device (again, after a reset).
    pub fn program(&mut self, vq: &mut Virtq) -> Result<(), &'static str> {
        vq.clear();
        match self.t {
            Transport::Legacy { io } => unsafe {
                // the legacy interface takes a 32-bit page number
                if vq.mem.phys >> 12 > u32::MAX as u64 { return Err("virtqueue memory is beyond what the legacy interface can address"); }
                outw(io + L_Q_SELECT, vq.index);
                if inw(io + L_Q_SIZE) != vq.size { return Err("the device changed its queue size"); }
                outl(io + L_Q_PFN, (vq.mem.phys >> 12) as u32);
                vq.notify = Notify::Port(io + L_Q_NOTIFY);
            },
            Transport::Modern { common, notify, mult, .. } => {
                common.w16(C_MSIX, 0xFFFF);
                common.w16(C_Q_SELECT, vq.index);
                if common.r16(C_Q_SIZE) < vq.size { return Err("the device changed its queue size"); }
                common.w16(C_Q_SIZE, vq.size);
                common.w16(C_Q_MSIX, 0xFFFF);
                common.w64(C_Q_DESC, vq.mem.phys);
                common.w64(C_Q_DRIVER, vq.mem.phys + vq.avail as u64);
                common.w64(C_Q_DEVICE, vq.mem.phys + vq.used as u64);
                // 4.1.4.4: the notify window must hold this queue's 16-bit register
                let off = (common.r16(C_Q_NOFF) as u64) * mult as u64;
                if off + 2 > notify.len() as u64 { return Err("the queue's notify address is outside the notify capability"); }
                vq.notify = Notify::Reg(notify, off as u32);
                common.w16(C_Q_ENABLE, 1);
                if common.r16(C_Q_ENABLE) != 1 { return Err("the device did not enable the queue"); }
            }
        }
        Ok(())
    }
}

/// One buffer of a request: bus address, length, and whether the device
/// writes it. Device-readable buffers come first in a chain (2.7.4.2).
#[derive(Clone, Copy)]
pub struct Seg { pub addr: u64, pub len: u32, pub write: bool }

impl Seg {
    pub fn out(addr: u64, len: usize) -> Seg { Seg { addr, len: len as u32, write: false } }
    pub fn inp(addr: u64, len: usize) -> Seg { Seg { addr, len: len as u32, write: true } }
}

/// What we remember about a chain the device holds.
#[derive(Clone, Copy)]
struct Live { token: u32, ndesc: u16, wlen: u32, indirect: bool }

/// A split virtqueue (2.7).
pub struct Virtq {
    index: u16,
    size: u16,
    /// descriptor table, available ring, (page aligned) used ring: the
    /// layout the legacy interface prescribes, used for both
    mem: Dma,
    avail: usize,
    used: usize,
    free: Vec<u16>,
    /// chain links, kept here: the descriptor table is memory the device can write
    next: Vec<u16>,
    live: Vec<Option<Live>>,
    in_flight: u16,
    avail_idx: u16,
    last_used: u16,
    /// one indirect table, for one request at a time (the disks)
    ind: Option<Dma>,
    ind_busy: bool,
    notify: Notify,
    broken: bool,
    overclaimed: bool,
}

/// Why a request that was waited for did not complete.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RunError {
    /// No room in the ring, or the queue is broken: nothing was submitted.
    Rejected,
    /// The device still holds the buffers: reset it before reusing them.
    Timeout,
    /// The device returned nonsense; the queue is unusable until a reset.
    Broken,
}

impl Virtq {
    fn new(index: u16, size: u16) -> Option<Virtq> {
        let n = size as usize;
        let avail = n * 16;
        let used = (avail + 6 + 2 * n + 4095) & !4095;
        let mem = Dma::new(used + 6 + 8 * n)?;
        Some(Virtq { index, size, mem, avail, used, free: Vec::new(), next: vec![0; n], live: vec![None; n], in_flight: 0, avail_idx: 0, last_used: 0,
            ind: None, ind_busy: false, notify: Notify::Port(0), broken: false, overclaimed: false })
    }

    /// Back to the state of a fresh queue (the device was reset).
    fn clear(&mut self) {
        let len = self.mem.len;
        self.mem.slice_mut(0, len).fill(0);
        self.free = (0..self.size).rev().collect();
        for l in self.live.iter_mut() { *l = None; }
        self.in_flight = 0;
        self.avail_idx = 0;
        self.last_used = 0;
        self.ind_busy = false;
        self.broken = false;
        unsafe { write_volatile(self.mem.at::<u16>(self.avail), AVAIL_NO_INTERRUPT); }
    }

    pub fn size(&self) -> u16 { self.size }
    pub fn broken(&self) -> bool { self.broken }
    /// Descriptors a request may use: the free ones, or more through the
    /// indirect table.
    pub fn max_chain(&self) -> usize {
        if self.ind.is_some() { INDIRECT_MAX.min(self.size as usize) } else { self.size as usize }
    }

    fn set_desc(&self, table: &Dma, i: usize, s: &Seg, next: Option<u16>) {
        let o = i * 16;
        unsafe {
            write_volatile(table.at::<u64>(o), s.addr);
            write_volatile(table.at::<u32>(o + 8), s.len);
            write_volatile(table.at::<u16>(o + 12), if s.write { DESC_WRITE } else { 0 } | if next.is_some() { DESC_NEXT } else { 0 });
            write_volatile(table.at::<u16>(o + 14), next.unwrap_or(0));
        }
    }

    /// Offer a chain of buffers to the device; `token` comes back from
    /// `pop`. None when the ring is full (or the chain malformed): nothing
    /// was added. The device is not told until `kick`.
    pub fn add(&mut self, segs: &[Seg], token: u32) -> Option<u16> {
        if self.broken || segs.is_empty() || segs.len() > self.max_chain() { return None; }
        // readable buffers first, none empty
        let first_w = segs.iter().position(|s| s.write).unwrap_or(segs.len());
        if segs[first_w..].iter().any(|s| !s.write) || segs.iter().any(|s| s.len == 0) { return None; }
        let wlen = segs[first_w..].iter().fold(0u64, |a, s| a + s.len as u64).min(u32::MAX as u64) as u32;
        let indirect = segs.len() > 1 && !self.ind_busy && self.ind.is_some() && segs.len() <= INDIRECT_MAX.min(self.size as usize);
        let need = if indirect { 1 } else { segs.len() };
        if self.free.len() < need { return None; }
        let head = *self.free.last()?;
        if indirect {
            self.free.pop();
            let t = self.ind.as_ref()?;
            for (i, s) in segs.iter().enumerate() { self.set_desc(t, i, s, if i + 1 < segs.len() { Some(i as u16 + 1) } else { None }); }
            let o = head as usize * 16;
            unsafe {
                write_volatile(self.mem.at::<u64>(o), t.phys);
                write_volatile(self.mem.at::<u32>(o + 8), segs.len() as u32 * 16);
                write_volatile(self.mem.at::<u16>(o + 12), DESC_INDIRECT);
                write_volatile(self.mem.at::<u16>(o + 14), 0);
            }
            self.ind_busy = true;
        } else {
            // (no heap: `Disk::fetch`)
            for (k, s) in segs.iter().enumerate() {
                let id = self.free.pop()?;
                let nx = (k + 1 < need).then(|| self.free.last().copied()).flatten();
                self.set_desc(&self.mem, id as usize, s, nx);
                self.next[id as usize] = nx.unwrap_or(0);
            }
        }
        self.live[head as usize] = Some(Live { token, ndesc: need as u16, wlen, indirect });
        self.in_flight += 1;
        let slot = (self.avail_idx % self.size) as usize;
        unsafe { write_volatile(self.mem.at::<u16>(self.avail + 4 + slot * 2), head); }
        // the entry must be visible before the index that publishes it (2.7.13.3)
        barrier();
        self.avail_idx = self.avail_idx.wrapping_add(1);
        unsafe { write_volatile(self.mem.at::<u16>(self.avail + 2), self.avail_idx); }
        Some(head)
    }

    /// Tell the device there are new buffers, unless it said it is looking
    /// anyway. The barrier orders our index write before reading its flag.
    pub fn kick(&mut self) {
        if self.broken { return; }
        barrier();
        if unsafe { read_volatile(self.mem.at::<u16>(self.used)) } & USED_NO_NOTIFY != 0 { return; }
        match self.notify {
            Notify::Port(p) => unsafe { outw(p, self.index) },
            Notify::Reg(r, off) => r.w16(off, self.index),
        }
    }

    fn fault(&mut self, what: &str) {
        if !self.broken { crate::klog!("virtio: queue {}: {}; the queue is stopped", self.index, what); }
        self.broken = true;
    }

    /// Take one completed chain: its token and the number of bytes the
    /// device wrote. Every field read from the ring is checked: an id that
    /// is not a chain we handed out breaks the queue; the length is never
    /// more than the chain's writable buffers hold (`overclaimed` tells
    /// when it was cut: QEMU's virtio-scsi counts the data of a write too).
    pub fn pop(&mut self) -> Option<(u32, u32)> {
        if self.broken { return None; }
        let idx = unsafe { read_volatile(self.mem.at::<u16>(self.used + 2)) };
        let ahead = idx.wrapping_sub(self.last_used);
        if ahead == 0 { return None; }
        if ahead > self.in_flight { self.fault("the device returned more buffers than it was given"); return None; }
        barrier();
        let slot = (self.last_used % self.size) as usize;
        let id = unsafe { read_volatile(self.mem.at::<u32>(self.used + 4 + slot * 8)) };
        let len = unsafe { read_volatile(self.mem.at::<u32>(self.used + 4 + slot * 8 + 4)) };
        self.last_used = self.last_used.wrapping_add(1);
        let l = match self.live.get_mut(id as usize).and_then(|l| l.take()) {
            Some(l) => l,
            None => { self.fault("the device returned a buffer it was not given"); return None; }
        };
        let mut d = id as u16;
        for _ in 0..l.ndesc { self.free.push(d); d = self.next[d as usize]; }
        if l.indirect { self.ind_busy = false; }
        self.in_flight -= 1;
        self.overclaimed = len > l.wlen;
        Some((l.token, len.min(l.wlen)))
    }

    /// Buffers it could still take, without the indirect table.
    pub fn room(&self) -> usize { self.free.len() }

    /// Is nothing under way?
    pub fn roomy(&self) -> bool { self.in_flight == 0 && !self.broken }

    /// Did the device claim more bytes for the chain last popped than its
    /// writable buffers hold?
    pub fn overclaimed(&self) -> bool { self.overclaimed }

    /// Submit one request and poll until the device returns it; gives the
    /// number of bytes written. For queues with one request at a time.
    pub fn run(&mut self, segs: &[Seg], ms: u64) -> Result<u32, RunError> {
        if self.broken { return Err(RunError::Broken); }
        const TOKEN: u32 = 0x5159_4e43;
        if self.add(segs, TOKEN).is_none() { return Err(RunError::Rejected); }
        self.kick();
        let start = pit::uptime_us();
        loop {
            match self.pop() {
                Some((TOKEN, len)) => return Ok(len),
                Some(_) => {}
                None if self.broken => return Err(RunError::Broken),
                None => {}
            }
            if pit::uptime_us() - start > ms * 1000 { return Err(RunError::Timeout); }
            core::hint::spin_loop();
        }
    }
}

/// "00:03.0", for the log.
pub fn addr(d: &PciDevice) -> alloc::string::String { alloc::format!("{:02x}:{:02x}.{}", d.bus, d.dev, d.func) }

/// Disks and controllers (the block layer calls this).
pub fn probe_disks() {
    blk::probe();
    scsi::probe();
}

/// Devices that are neither disks nor network cards.
pub fn init() {
    rng::probe();
}

/// Timer tick.
pub fn tick() {
    rng::tick();
    gpu::tick();
}

/// Disks and network cards have ways of their own (block::, NetDriver).
pub fn suspend() {}
pub fn resume() { gpu::resume(); rng::resume(); }
