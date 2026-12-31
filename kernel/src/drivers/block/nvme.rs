//! NVMe driver: admin queue + one I/O queue pair per controller, polled
//! completions, PRP lists over a contiguous bounce buffer. Every wait is
//! bounded so a misbehaving drive can never hang the boot.
use super::{register, Disk};
use crate::arch::pit;
use crate::drivers::net::{bar, enable, map_mmio, Dma};
use crate::drivers::pci::{self, PciDevice};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use core::ptr::{read_volatile, write_volatile};
use spin::Mutex;

const QD: u16 = 64;
const XFER: usize = 128 * 1024;

#[inline] fn r32(a: u64) -> u32 { unsafe { crate::arch::cpu::mmio_read(a as *const u32) } }
#[inline] fn w32(a: u64, v: u32) { unsafe { crate::arch::cpu::mmio_write(a as *mut u32, v) } }
#[inline] fn r64(a: u64) -> u64 { r32(a) as u64 | (r32(a + 4) as u64) << 32 }
#[inline] fn w64(a: u64, v: u64) { w32(a, v as u32); w32(a + 4, (v >> 32) as u32); }

fn wait(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let start = pit::uptime_us();
    while pit::uptime_us() - start < ms * 1000 { if f() { return true; } crate::arch::smp::serve(); core::hint::spin_loop(); }
    f()
}

struct Queue { sq: Dma, cq: Dma, tail: u16, head: u16, phase: u32, sq_db: u64, cq_db: u64, cid: u16 }

impl Queue {
    fn new(mmio: u64, qid: u64, dstrd: u64) -> Option<Queue> {
        Some(Queue { sq: Dma::new(QD as usize * 64)?, cq: Dma::new(QD as usize * 16)?, tail: 0, head: 0, phase: 1,
            sq_db: mmio + 0x1000 + (2 * qid) * (4 << dstrd), cq_db: mmio + 0x1000 + (2 * qid + 1) * (4 << dstrd), cid: 0 })
    }
    /// As new: the controller was reset.
    fn clear(&mut self) {
        let (s, c) = (self.sq.len, self.cq.len);
        self.sq.slice_mut(0, s).fill(0);
        self.cq.slice_mut(0, c).fill(0);
        (self.tail, self.head, self.phase, self.cid) = (0, 0, 1, 0);
    }
    /// Give the drive a command; `next` tells when it has ended.
    fn push(&mut self, mut cmd: [u32; 16], cid: u16) {
        cmd[0] = (cmd[0] & 0xFFFF) | (cid as u32) << 16;
        unsafe {
            let e = self.sq.at::<u32>(self.tail as usize * 64);
            for i in 0..16 { write_volatile(e.add(i), cmd[i]); }
        }
        self.tail = (self.tail + 1) % QD;
        crate::arch::cpu::dma_mb();
        w32(self.sq_db, self.tail as u32);
    }
    /// The next command that has ended, and its status (0: well).
    fn next(&mut self) -> Option<(u16, u16)> {
        let dw3 = unsafe { read_volatile(self.cq.at::<u32>(self.head as usize * 16).add(3)) };
        if (dw3 >> 16) & 1 != self.phase { return None; }
        crate::arch::cpu::dma_mb();
        self.head = (self.head + 1) % QD;
        if self.head == 0 { self.phase ^= 1; }
        w32(self.cq_db, self.head as u32);
        Some((dw3 as u16, ((dw3 >> 17) & 0x7FF) as u16))
    }
    /// Submit and poll for the completion; returns the status field (0 = success) and dword 0.
    fn submit(&mut self, mut cmd: [u32; 16], ms: u64) -> Option<(u16, u32)> {
        self.cid = self.cid.wrapping_add(1);
        let cid = self.cid;
        cmd[0] = (cmd[0] & 0xFFFF) | (cid as u32) << 16;
        unsafe {
            let e = self.sq.at::<u32>(self.tail as usize * 64);
            for i in 0..16 { write_volatile(e.add(i), cmd[i]); }
        }
        self.tail = (self.tail + 1) % QD;
        crate::arch::cpu::dma_mb();
        w32(self.sq_db, self.tail as u32);
        let start = pit::uptime_us();
        loop {
            let c = self.cq.at::<u32>(self.head as usize * 16);
            let dw3 = unsafe { read_volatile(c.add(3)) };
            if (dw3 >> 16) & 1 == self.phase {
                crate::arch::cpu::dma_mb();
                let dw0 = unsafe { read_volatile(c) };
                self.head = (self.head + 1) % QD;
                if self.head == 0 { self.phase ^= 1; }
                w32(self.cq_db, self.head as u32);
                if dw3 as u16 != cid { continue; } // stale completion
                return Some((((dw3 >> 17) & 0x7FF) as u16, dw0));
            }
            if pit::uptime_us() - start > ms * 1000 { return None; }
            core::hint::spin_loop();
        }
    }
}

/// Commands under way at the same time: one read, and writes and flushes.
const LANES: usize = 5;
struct Lane { buf: Dma, prp: Dma, cid: u16, busy: bool, later: bool, status: u16, op: u8, nsid: u32, lba: u64, n: u64, at: u64 }

pub struct Ctrl { admin: Queue, io: Queue, buf: Dma, lanes: alloc::vec::Vec<Lane>, turn: u64, failed: bool, /// a write that failed and has not been told yet
    bad: Option<(u8, u64, u64, u32)>, max_xfer: usize, mmio: u64, to_ms: u64, pci: PciDevice, off: bool }
unsafe impl Send for Ctrl {}

pub struct NvmeNs { ctrl: Arc<Mutex<Ctrl>>, nsid: u32, trim: bool, sectors: u64, ss: usize, model: String, serial: String }

pub fn probe() {
    let devs: alloc::vec::Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 0x01 && d.subclass == 0x08 && d.prog_if == 0x02).cloned().collect();
    for d in devs { crate::guard::run("NVMe drive", || unsafe { attach(&d) }); }
}

/// Reset the controller and start it with the admin queue.
fn enable_ctrl(d: &PciDevice, mmio: u64, to_ms: u64, admin: &Queue) -> bool {
    w32(mmio + 0x14, r32(mmio + 0x14) & !1);
    if !wait(|| r32(mmio + 0x1C) & 1 == 0, to_ms) { crate::klog!("nvme {:02x}:{:02x}.{}: reset timed out", d.bus, d.dev, d.func); return false; }
    w32(mmio + 0x24, ((QD as u32 - 1) << 16) | (QD as u32 - 1));
    w64(mmio + 0x28, admin.sq.phys);
    w64(mmio + 0x30, admin.cq.phys);
    w32(mmio + 0x0C, 0xFFFF_FFFF); // mask interrupts
    w32(mmio + 0x14, 1 | (6 << 16) | (4 << 20));
    if !wait(|| r32(mmio + 0x1C) & 3 != 0, to_ms) || r32(mmio + 0x1C) & 2 != 0 {
        crate::klog!("nvme {:02x}:{:02x}.{}: controller failed to become ready (CSTS {:#x})", d.bus, d.dev, d.func, r32(mmio + 0x1C)); return false;
    }
    true
}

fn io_queues(admin: &mut Queue, io: &Queue) -> bool {
    let mut c = [0u32; 16];
    c[0] = 0x05; c[6] = io.cq.phys as u32; c[7] = (io.cq.phys >> 32) as u32; c[10] = ((QD as u32 - 1) << 16) | 1; c[11] = 1;
    if !matches!(admin.submit(c, 2000), Some((0, _))) { crate::klog!("nvme: create I/O CQ failed"); return false; }
    let mut c = [0u32; 16];
    c[0] = 0x01; c[6] = io.sq.phys as u32; c[7] = (io.sq.phys >> 32) as u32; c[10] = ((QD as u32 - 1) << 16) | 1; c[11] = (1 << 16) | 1;
    if !matches!(admin.submit(c, 2000), Some((0, _))) { crate::klog!("nvme: create I/O SQ failed"); return false; }
    true
}

impl Ctrl {
    /// An orderly shutdown (CC.SHN), then D3.
    fn stop(&mut self) {
        if self.off { return; }
        self.off = true;
        self.finish();
        let m = self.mmio;
        w32(m + 0x14, r32(m + 0x14) & !(3 << 14) | 1 << 14);
        if !wait(|| r32(m + 0x1C) >> 2 & 3 == 2, 5000) { crate::klog!("nvme: no answer to the shutdown"); }
        crate::drivers::gpu::set_power(&self.pci, 3);
    }
    fn start(&mut self) {
        if !self.off { return; }
        self.off = false;
        if crate::drivers::gpu::power_state(&self.pci).unwrap_or(0) != 0 { crate::drivers::gpu::set_power(&self.pci, 0); }
        enable(&self.pci);
        self.admin.clear();
        self.io.clear();
        if !enable_ctrl(&self.pci, self.mmio, self.to_ms, &self.admin) || !io_queues(&mut self.admin, &self.io) { crate::klog!("nvme: the drive does not come back"); }
    }
}

unsafe fn attach(d: &PciDevice) {
    enable(d);
    let (base, io) = bar(d, 0);
    if io || base == 0 { return; }
    let mmio = map_mmio(base, 0x4000);
    let cap = r64(mmio);
    let dstrd = (cap >> 32) & 0xF;
    let to_ms = (((cap >> 24) & 0xFF) * 500).clamp(500, 10_000);
    let vs = r32(mmio + 8);
    if (cap >> 48) & 0xF != 0 { crate::klog!("nvme: controller does not support 4 KiB pages"); return; }
    let Some(mut admin) = Queue::new(mmio, 0, dstrd) else { return };
    if !enable_ctrl(d, mmio, to_ms, &admin) { return; }
    let Some(buf) = Dma::new(XFER) else { return };
    let mut lanes = alloc::vec::Vec::new();
    for _ in 0..LANES {
        let (Some(buf), Some(prp)) = (Dma::new(XFER), Dma::new(4096)) else { return };
        lanes.push(Lane { buf, prp, cid: 0, busy: false, later: false, status: 0, op: 0, nsid: 0, lba: 0, n: 0, at: 0 });
    }
    // identify controller
    let mut c = [0u32; 16];
    c[0] = 0x06; c[6] = buf.phys as u32; c[7] = (buf.phys >> 32) as u32; c[10] = 1;
    match admin.submit(c, 2000) { Some((0, _)) => {} r => { crate::klog!("nvme: identify failed ({:?})", r.map(|x| x.0)); return; } }
    let id = buf.slice(0, 4096);
    let model = String::from(core::str::from_utf8(&id[24..64]).unwrap_or("NVMe").trim());
    let serial = super::ident(id[4..24].iter().map(|b| *b as char));
    let mdts = id[77];
    let trim = id[520] & 4 != 0;
    let nn = u32::from_le_bytes(id[516..520].try_into().unwrap());
    let max_xfer = if mdts == 0 { XFER } else { (4096usize << mdts).min(XFER) };
    crate::klog!("nvme {:02x}:{:02x}.{}: {} (NVMe {}.{}), {} namespace(s)", d.bus, d.dev, d.func, model, vs >> 16, (vs >> 8) & 0xFF, nn);
    // I/O queues (qid 1)
    let Some(io) = Queue::new(mmio, 1, dstrd) else { return };
    if !io_queues(&mut admin, &io) { return; }
    let ctrl = Arc::new(Mutex::new(Ctrl { admin, io, buf, lanes, turn: 0, failed: false, bad: None, max_xfer, mmio, to_ms, pci: *d, off: false }));
    for nsid in 1..=nn.min(8) {
        let mut g = ctrl.lock();
        let mut c = [0u32; 16];
        c[0] = 0x06; c[1] = nsid; c[6] = g.buf.phys as u32; c[7] = (g.buf.phys >> 32) as u32; c[10] = 0;
        if !matches!(g.admin.submit(c, 2000), Some((0, _))) { continue; }
        let ns = g.buf.slice(0, 4096);
        let nsze = u64::from_le_bytes(ns[0..8].try_into().unwrap());
        if nsze == 0 { continue; }
        let fmt = (ns[26] & 0xF) as usize;
        let lbads = ns[128 + fmt * 4 + 2];
        let ms = u16::from_le_bytes([ns[128 + fmt * 4], ns[128 + fmt * 4 + 1]]);
        if !(9..=12).contains(&lbads) || ms != 0 { crate::klog!("nvme: namespace {} uses an unsupported LBA format", nsid); continue; }
        drop(g);
        register(Box::new(NvmeNs { ctrl: ctrl.clone(), nsid, sectors: nsze, trim, ss: 1 << lbads, model: model.clone(), serial: serial.clone() }), true);
    }
}

impl Ctrl {
    /// Take every completion there is.
    fn reap(&mut self) {
        while let Some((cid, status)) = self.io.next() {
            let Some(l) = self.lanes.get_mut((cid & 7) as usize) else { continue };
            if l.busy && l.cid == cid { l.busy = false; l.status = status; if l.later { self.report((cid & 7) as usize); } }
        }
    }
    /// A command nobody waited for has ended.
    fn report(&mut self, k: usize) {
        let l = &mut self.lanes[k];
        l.later = false;
        if l.status == 0 { return; }
        // (told by `failed`: here the kernel may be somebody else's)
        self.bad = Some((l.op, l.lba, l.n, l.status as u32));
        self.failed = true;
    }
    fn wait(&mut self, k: usize) {
        let start = pit::uptime_us();
        loop {
            self.reap();
            if !self.lanes[k].busy { return; }
            if pit::uptime_us() - start > 8_000_000 { break; }
            crate::arch::smp::serve();
            core::hint::spin_loop();
        }
        let l = &mut self.lanes[k];
        (l.busy, l.status) = (false, 0xFFFF);
        if l.later { self.report(k); }
    }
    /// Commands for the same sectors: one after the other.
    fn clear_of(&mut self, nsid: u32, lba: u64, n: u64) {
        for k in 0..LANES {
            let l = &self.lanes[k];
            if l.busy && l.op != 0 && l.nsid == nsid && l.lba < lba + n && lba < l.lba + l.n { self.wait(k); }
        }
    }
    /// A lane for a write or a flush (the first one is for reads).
    fn lane(&mut self) -> usize {
        self.reap();
        if let Some(k) = (1..LANES).find(|&k| !self.lanes[k].busy) { return k; }
        let k = (1..LANES).min_by_key(|&k| self.lanes[k].at).unwrap();
        self.wait(k);
        k
    }
    fn send(&mut self, k: usize, nsid: u32, op: u8, lba: u64, n: usize, bytes: usize, later: bool) {
        self.turn += 1;
        let l = &mut self.lanes[k];
        let mut c = [0u32; 16];
        c[0] = op as u32;
        c[1] = nsid;
        if n > 0 {
            let pages = (bytes + 4095) / 4096;
            let phys = l.buf.phys;
            let prp2 = if pages <= 1 { 0 } else if pages == 2 { phys + 4096 } else {
                let p = l.prp.at::<u64>(0);
                for i in 1..pages { unsafe { write_volatile(p.add(i - 1), phys + 4096 * i as u64); } }
                l.prp.phys
            };
            c[6] = phys as u32; c[7] = (phys >> 32) as u32;
            c[8] = prp2 as u32; c[9] = (prp2 >> 32) as u32;
            c[10] = lba as u32; c[11] = (lba >> 32) as u32;
            c[12] = (n as u32 - 1) & 0xFFFF;
        }
        l.cid = (l.cid.wrapping_add(8) & !7) | k as u16;
        (l.busy, l.later, l.op, l.nsid, l.lba, l.n, l.at) = (true, later, op, nsid, lba, n as u64, self.turn);
        let cid = l.cid;
        self.io.push(c, cid);
    }
    /// DATASET MANAGEMENT, "deallocate", for one range.
    fn deallocate(&mut self, nsid: u32, lba: u64, n: u64) -> bool {
        self.clear_of(nsid, lba, n);
        let k = self.lane();
        self.turn += 1;
        let l = &mut self.lanes[k];
        let r = l.buf.slice_mut(0, 16);
        r[..4].fill(0);
        r[4..8].copy_from_slice(&(n as u32).to_le_bytes());
        r[8..].copy_from_slice(&lba.to_le_bytes());
        let mut c = [0u32; 16];
        (c[0], c[1], c[6], c[7], c[10], c[11]) = (9, nsid, l.buf.phys as u32, (l.buf.phys >> 32) as u32, 0, 4);
        l.cid = (l.cid.wrapping_add(8) & !7) | k as u16;
        (l.busy, l.later, l.op, l.nsid, l.lba, l.n, l.at) = (true, false, 9, nsid, lba, n, self.turn);
        let cid = l.cid;
        self.io.push(c, cid);
        self.wait(k);
        self.lanes[k].status == 0
    }
    fn finish(&mut self) { for k in 1..LANES { if self.lanes[k].busy { self.wait(k); } } }
}

impl Disk for NvmeNs {
    fn suspend(&mut self) { if !self.ctrl.lock().off { self.flush(); } self.ctrl.lock().stop(); }
    fn resume(&mut self, _lost: bool) { self.ctrl.lock().start(); }
    fn sector_size(&self) -> usize { self.ss }
    fn sectors(&self) -> u64 { self.sectors }
    fn max_xfer(&self) -> usize { self.ctrl.lock().max_xfer }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let n = buf.len() / self.ss;
        if n == 0 || lba + n as u64 > self.sectors { return false; }
        let mut g = self.ctrl.lock();
        g.clear_of(self.nsid, lba, n as u64);
        g.send(0, self.nsid, 2, lba, n, n * self.ss, false);
        g.wait(0);
        let l = &g.lanes[0];
        if l.status != 0 { crate::klog!("nvme: read lba {} x{} failed (status {:#x})", lba, n, l.status); return false; }
        buf[..n * self.ss].copy_from_slice(l.buf.slice(0, n * self.ss));
        true
    }
    fn fetch(&mut self, lba: u64, bytes: usize, sink: &mut dyn FnMut(usize, &[u8])) -> bool {
        let n = (bytes / self.ss) as u64;
        if n == 0 || lba + n > self.sectors { return false; }
        let mut g = self.ctrl.lock();
        if g.off { return false; }
        g.reap();
        // (a write to these sectors is under way: `read` waits for it)
        if g.lanes.iter().any(|l| l.busy && l.op != 0 && l.nsid == self.nsid && l.lba < lba + n && lba < l.lba + l.n) { return false; }
        g.send(0, self.nsid, 2, lba, n as usize, bytes, false);
        g.wait(0);
        let l = &g.lanes[0];
        if l.status != 0 { return false; }
        sink(0, l.buf.slice(0, bytes));
        true
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool {
        if !self.begin_write(lba, buf) { return false; }
        self.finish();
        !self.failed()
    }
    fn begin_write(&mut self, lba: u64, buf: &[u8]) -> bool {
        let n = buf.len() / self.ss;
        if n == 0 || lba + n as u64 > self.sectors { return false; }
        let mut g = self.ctrl.lock();
        g.clear_of(self.nsid, lba, n as u64);
        let k = g.lane();
        g.lanes[k].buf.slice_mut(0, n * self.ss).copy_from_slice(&buf[..n * self.ss]);
        g.send(k, self.nsid, 1, lba, n, n * self.ss, true);
        true
    }
    fn discard_max(&self) -> u64 { if self.trim { 1 << 31 } else { 0 } }
    fn discard(&mut self, lba: u64, n: u64) -> bool { self.trim && n > 0 && lba + n <= self.sectors && self.ctrl.lock().deallocate(self.nsid, lba, n) }
    fn flush(&mut self) -> bool { self.begin_flush(); self.finish(); !self.failed() }
    fn begin_flush(&mut self) -> bool {
        let mut g = self.ctrl.lock();
        g.finish(); // (a flush is only for the writes that have ended)
        let k = g.lane();
        g.send(k, self.nsid, 0, 0, 0, 0, true);
        true
    }
    fn poll(&mut self) -> (bool, bool) {
        let mut g = self.ctrl.lock();
        g.reap();
        let now = |op: u8| g.lanes[1..].iter().any(|l| l.busy && l.op == op);
        (now(1), now(0))
    }
    fn room(&mut self) -> Option<bool> { let mut g = self.ctrl.lock(); g.reap(); Some(g.lanes[1..].iter().any(|l| !l.busy)) }
    fn finish(&mut self) { self.ctrl.lock().finish(); }
    fn failed(&mut self) -> bool {
        let mut g = self.ctrl.lock();
        if let Some((op, lba, n, status)) = g.bad.take() { crate::klog!("nvme: {} lba {} x{} failed (status {:#x})", if op == 0 { "flush" } else { "write" }, lba, n, status); }
        core::mem::take(&mut g.failed)
    }
    fn model(&self) -> String { self.model.clone() }
    fn serial(&self) -> String { self.serial.clone() }
    fn kind(&self) -> &'static str { "NVMe" }
}
