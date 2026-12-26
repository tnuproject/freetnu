//! Block device layer: whole disks from the AHCI (SATA SSD/HDD), NVMe, SDHCI
//! (eMMC and SD cards), USB and VirtIO (virtio-blk, virtio-scsi) drivers plus
//! their GPT/MBR partitions, exposed as /dev/sdX[N], /dev/nvmeXnY[pN],
//! /dev/mmcblkX[pN] and /dev/vdX[N].
//! Reads are polled, those of file contents without the kernel lock
//! (`read_unlocked`); writes and flushes go on in the background, and what the
//! disk has no room for waits in a line of its own (`DiskEntry::line`). Mapped
//! devices (dm.rs) are put together from these.
pub mod aes;
pub mod ahci;
mod ask;
pub mod dm;
mod kdf;
pub mod luks;
pub mod mmc;
pub mod nvme;
pub mod sysfs;

use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use alloc::format;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use spin::Mutex;

pub trait Disk: Send {
    fn sector_size(&self) -> usize;
    fn sectors(&self) -> u64;
    /// Largest transfer per command, in bytes (multiple of the sector size).
    fn max_xfer(&self) -> usize { 64 * 1024 }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> bool;
    /// Read `bytes` (at most `max_xfer`) and hand them to `sink`, piece by
    /// piece with their place. Called without the kernel lock: no heap, no
    /// log, and whoever waits calls `smp::serve`. False: read them with `read`
    /// (it cannot be done so, or something went wrong and should be told).
    fn fetch(&mut self, _lba: u64, _bytes: usize, _sink: &mut dyn FnMut(usize, &[u8])) -> bool { false }
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool;
    fn flush(&mut self) -> bool { true }
    /// Begin a write or a flush and go on; how it ends is learned later, from
    /// `failed`. A flush covers every write begun before it, and a command
    /// waits for the ones before that concern the same sectors.
    fn begin_write(&mut self, lba: u64, buf: &[u8]) -> bool { self.write(lba, buf) }
    fn begin_flush(&mut self) -> bool { self.flush() }
    /// Could a write begin now without waiting for another? None: this driver
    /// waits for each one, there is nothing to put off.
    fn room(&mut self) -> Option<bool> { None }
    /// Look once: are writes, is a flush under way?
    fn poll(&mut self) -> (bool, bool) { (false, false) }
    /// Wait for all of it.
    fn finish(&mut self) {}
    /// Did something fail that was begun, since the last time this was asked?
    fn failed(&mut self) -> bool { false }
    /// The machine is going to sleep: caches are written, the disk stops.
    fn suspend(&mut self) { self.flush(); }
    /// It is awake; `lost`: the controller has forgotten everything.
    fn resume(&mut self, _lost: bool) {}
    /// The device takes no writes (a write-protected or read-only disk).
    fn read_only(&self) -> bool { false }
    fn model(&self) -> String;
    /// The serial number the disk reports; empty when it has none.
    fn serial(&self) -> String { String::new() }
    fn kind(&self) -> &'static str;
}

pub struct BlockDev {
    pub name: String,
    pub disk: usize,
    /// first sector and length (sectors) of the region; whole disk = 0..sectors
    pub start: u64,
    pub count: u64,
    pub part: u32,
    pub major: u32,
    pub minor: u32,
    pub label: String,
    pub uuid: String,
    pub type_guid: String,
}

pub struct DiskEntry {
    pub dev: Box<dyn Disk>, pub name: String, pub major: u32, pub minor_base: u32,
    /// Writes are counted: so many were begun, and the first `safe` of them
    /// are on the disk for good. The flush under way is for the first
    /// `flushing`. Of the first `lost` one failed.
    wrote: u64, safe: u64, flushing: Option<u64>, lost: u64,
    /// Writes the disk had no room for yet, in order, and their bytes. The
    /// kernel would stand still if whoever writes waited for a slow disk; so
    /// they are copied, and the thread "disk" hands them over.
    line: VecDeque<Late>, bytes: usize,
    /// A flush is wanted for this many writes: no others begin before it does.
    want: u64,
}
/// Writes number `first` to `last`, of sectors that follow each other.
struct Late { lba: u64, data: Vec<u8>, first: u64, last: u64 }

/// Bytes that may wait at a disk, and how many keep it busy: more is not
/// written ahead of time, or whoever needs a file saved would wait for all of
/// it.
const LINE: usize = 16 << 20;
const FED: usize = 1 << 20;

impl DiskEntry {
    /// Take note of what has ended. Are writes under way?
    fn look(&mut self) -> bool {
        let (writes, flush) = self.dev.poll();
        if self.dev.failed() { self.lost = self.wrote; }
        if !flush { if let Some(n) = self.flushing.take() { if n > self.lost { self.safe = self.safe.max(n); } } }
        if self.line.is_empty() && self.want == 0 { return writes; }
        self.pump();
        !self.line.is_empty() || self.dev.poll().0
    }
    /// So many writes were handed to the disk.
    fn begun(&self) -> u64 { self.line.front().map_or(self.wrote, |x| x.first - 1) }
    /// Hand over what the disk has room for, and begin the flush that is
    /// wanted once the writes before it have ended.
    fn pump(&mut self) {
        loop {
            if self.want != 0 && self.begun() >= self.want {
                if self.flushing.is_some() || self.dev.poll().0 { return; }
                self.want = 0;
                self.flushing = Some(self.begun());
                if !self.dev.begin_flush() { self.flushing = None; self.lost = self.wrote; }
            }
            if self.line.is_empty() || self.dev.room() == Some(false) { return; }
            self.next();
        }
    }
    /// The first in the line begins; it waits if it has to.
    fn next(&mut self) {
        let Some(x) = self.line.pop_front() else { return };
        self.bytes -= x.data.len();
        if !self.dev.begin_write(x.lba, &x.data) { self.lost = self.wrote; }
    }
    /// One more write, of at most `max_xfer`.
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool {
        self.wrote += 1;
        if !self.line.is_empty() { self.pump(); }
        let Some(room) = self.dev.room() else { return self.dev.begin_write(lba, buf) };
        if room && self.line.is_empty() && self.want == 0 { return self.dev.begin_write(lba, buf); }
        let ss = self.dev.sector_size();
        if lba + (buf.len() / ss) as u64 > self.dev.sectors() || self.dev.read_only() { return false; }
        let most = if crate::mm::pmm::short() { FED } else { LINE };
        while self.bytes + buf.len() > most && !self.line.is_empty() { self.next(); }
        self.bytes += buf.len();
        let max = self.dev.max_xfer();
        match self.line.back_mut() {
            Some(x) if x.lba + (x.data.len() / ss) as u64 == lba && x.data.len() + buf.len() <= max => { x.data.extend_from_slice(buf); x.last = self.wrote; }
            _ => {
                let mut data = Vec::with_capacity(if buf.len() < max && buf.len() >= max / 8 { max } else { buf.len() });
                data.extend_from_slice(buf);
                self.line.push_back(Late { lba, data, first: self.wrote, last: self.wrote });
            }
        }
        true
    }
    /// Is something in the line for these sectors? The last such.
    fn waits(&self, lba: u64, sectors: u64) -> Option<usize> {
        let ss = self.dev.sector_size();
        self.line.iter().rposition(|x| x.lba < lba + sectors && lba < x.lba + (x.data.len() / ss) as u64)
    }
    /// All of the line begins.
    fn drain(&mut self) { while !self.line.is_empty() { self.next(); } }
    /// Are the first `n` writes safe? None: not yet.
    fn landed(&mut self, n: u64) -> Option<bool> {
        if self.safe >= n { return Some(true); }
        if self.lost >= n {
            // (said once: whoever tries again gets another chance)
            if self.lost == self.wrote { self.wrote += 1; }
            return Some(false);
        }
        None
    }
}

/// A disk: what never changes, and the rest under a lock of its own, so that a
/// slow one holds up nobody who works with another.
pub struct Slot { ss: AtomicUsize, pub sectors: u64, pub ro: bool, pub e: Mutex<DiskEntry> }
static DISKS: Mutex<Vec<Arc<Slot>>> = Mutex::new(Vec::new());
impl Slot { pub fn ss(&self) -> usize { self.ss.load(Ordering::Relaxed) } }
pub fn disk(d: usize) -> Arc<Slot> { DISKS.lock()[d].clone() }
pub fn disks() -> Vec<Arc<Slot>> { DISKS.lock().clone() }
/// Is some disk being read or written at this moment?
pub fn at_work() -> bool { BLKS.is_locked() || DISKS.try_lock().is_none_or(|l| l.iter().any(|d| d.e.is_locked())) }
pub static BLKS: Mutex<Vec<BlockDev>> = Mutex::new(Vec::new());

/// Probe all controllers; returns the number of disks.
pub fn init() -> usize {
    if crate::cmdline_arg("nodisk").is_some() { crate::klog!("block: disk drivers disabled by 'nodisk'"); return 0; }
    ahci::probe();
    nvme::probe();
    mmc::probe();
    crate::drivers::virtio::probe_disks();
    let n = DISKS.lock().len();
    for i in 0..n { scan_partitions(i); }
    n
}

pub fn suspend() { for d in disks() { let mut d = d.e.lock(); d.drain(); d.dev.suspend(); } }
pub fn resume(lost: bool) { for d in disks() { d.e.lock().dev.resume(lost); } }

/// How a disk is named and numbered, as Linux does it: sdX (major 8, 16
/// minors a disk), nvmeXn1 (major 259, 64 minors here), mmcblkX (major 179, 64
/// minors here) and, for virtio-blk,
/// vdX (16 minors a disk). Linux gives virtio-blk whatever dynamic major is
/// free, most often 254 or 252; FreeTNU always uses 254.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Naming { Sd, Nvme, Vd, /// eMMC and SD cards
    Mmc, /// a mapped device, by its number
    Dm(u32) }

pub fn register(dev: Box<dyn Disk>, nvme: bool) { register_as(dev, if nvme { Naming::Nvme } else { Naming::Sd }); }

/// Returns the index of the block device.
pub fn register_as(dev: Box<dyn Disk>, naming: Naming) -> usize {
    let mut disks = DISKS.lock();
    // the lowest name not held by a disk that is still present (a removed
    // USB disk's letter is reused, as on Linux)
    let live: Vec<String> = { let blks = BLKS.lock(); blks.iter().filter(|b| b.part == 0 && b.count != 0).map(|b| b.name.clone()).collect() };
    // sda..sdz, sdaa..sdzz (the same letters after "vd")
    let letters = |p: &str, k: usize| { let mut s = String::from(p); if k >= 26 { s.push((b'a' + ((k / 26 - 1) % 26) as u8) as char); } s.push((b'a' + (k % 26) as u8) as char); s };
    let unit = |k: usize| match naming { Naming::Nvme => format!("nvme{}n1", k), Naming::Mmc => format!("mmcblk{}", k), Naming::Sd => letters("sd", k), Naming::Vd => letters("vd", k), Naming::Dm(_) => format!("dm-{}", k) };
    let k = if let Naming::Dm(k) = naming { k as usize } else { (0..).find(|&k| !live.contains(&unit(k))).unwrap_or(0) };
    let name = unit(k);
    let (major, minor_base) = match naming { Naming::Nvme => (259, k as u32 * 64), Naming::Mmc => (179, k as u32 * 64), Naming::Sd => (8, k as u32 * 16), Naming::Vd => (254, k as u32 * 16), Naming::Dm(k) => (dm::MAJOR, k) };
    let sz = dev.sectors() * dev.sector_size() as u64;
    if !matches!(naming, Naming::Dm(_)) { crate::klog!("{}: {} {} [{} sectors of {} bytes, {}]", name, dev.kind(), dev.model(), dev.sectors(), dev.sector_size(), human(sz)); }
    let idx = disks.len();
    let sectors = dev.sectors();
    let (ss, ro) = (dev.sector_size(), dev.read_only());
    disks.push(Arc::new(Slot { ss: AtomicUsize::new(ss), sectors, ro, e: Mutex::new(DiskEntry { dev, name: name.clone(), major, minor_base, wrote: 1, safe: 0, flushing: None, lost: 0, line: VecDeque::new(), bytes: 0, want: 0 }) }));
    drop(disks);
    let b = add_blk(BlockDev { name, disk: idx, start: 0, count: sectors, part: 0, major, minor: minor_base, label: String::new(), uuid: String::new(), type_guid: String::new() });
    sysfs::disk(idx);
    b
}

/// The node of a mapped device comes and goes with it; its number stays.
fn present(b: usize, there: bool) {
    let path = format!("/dev/{}", name(b));
    let _ = crate::fs::vfs::unlink(&path, false);
    if there { let _ = crate::fs::vfs::create(&path, crate::fs::vfs::Kind::Dev(crate::fs::vfs::Device::Blk(b as u16)), 0o660, 0, 6); }
    show(b);
}
/// Only for mapped devices: their table decides.
fn resize(b: usize, sectors: u64, ss: usize) {
    let mut g = BLKS.lock();
    if let Some(x) = g.get_mut(b) { x.count = sectors; disk(x.disk).ss.store(ss, Ordering::Relaxed); }
}
/// Write its entry in /sys/block anew.
fn show(b: usize) { let d = BLKS.lock().get(b).map(|x| x.disk); if let Some(d) = d { sysfs::disk(d); } }

/// Does the disk behind it turn (BLKROTATIONAL)?
pub fn rotates(b: usize) -> bool { !dm::is(b) && info(b).is_some_and(|i| disk(i.disk).e.lock().dev.model().contains(" rpm)")) }

/// The block device with this number.
/// The disk that `b` is a part of.
pub fn whole(b: usize) -> usize { let l = BLKS.lock(); let Some(d) = l.get(b).map(|x| x.disk) else { return b }; if dm::is(b) { return b; } l.iter().position(|x| x.disk == d && x.part == 0).unwrap_or(b) }

pub fn by_number(major: u32, minor: u32) -> Option<usize> { BLKS.lock().iter().position(|b| b.major == major && b.minor == minor && b.count != 0) }

/// A disk went away (USB unplug): drop its device nodes; I/O to it fails.
pub fn remove_disk(d: usize) {
    let mut blks = BLKS.lock();
    for b in blks.iter_mut().filter(|b| b.disk == d && b.count != 0) {
        let _ = crate::fs::vfs::unlink(&format!("/dev/{}", b.name), false);
        b.count = 0;
    }
    drop(blks);
    sysfs::disk(d);
    if let Some(e) = disks().get(d) {
        let mut e = e.e.lock();
        if !e.line.is_empty() { e.line.clear(); e.bytes = 0; e.lost = e.wrote; }
        e.want = 0;
        crate::klog!("{}: removed", e.name);
    }
}

/// Partition nodes (block indices) of disk `d`, or the whole disk when it has none.
pub fn volumes_of(d: usize) -> Vec<usize> {
    let blks = BLKS.lock();
    let parts: Vec<usize> = blks.iter().enumerate().filter(|(_, b)| b.disk == d && b.part != 0 && b.count != 0).map(|(i, _)| i).collect();
    if !parts.is_empty() { return parts; }
    blks.iter().enumerate().filter(|(_, b)| b.disk == d && b.part == 0 && b.count != 0).map(|(i, _)| i).collect()
}

/// Block indices (whole disk and partitions) of disk `d`, present or not.
pub fn blocks_of(d: usize) -> Vec<usize> {
    BLKS.lock().iter().enumerate().filter(|(_, b)| b.disk == d).map(|(i, _)| i).collect()
}

fn human(b: u64) -> String {
    if b >= 1 << 40 { format!("{}.{} TiB", b >> 40, ((b >> 30) & 1023) * 10 / 1024) }
    else if b >= 1 << 30 { format!("{}.{} GiB", b >> 30, ((b >> 20) & 1023) * 10 / 1024) }
    else { format!("{} MiB", b >> 20) }
}

fn add_blk(b: BlockDev) -> usize {
    let path = format!("/dev/{}", b.name);
    let mut blks = BLKS.lock();
    let idx = blks.len();
    blks.push(b);
    drop(blks);
    let _ = crate::fs::vfs::unlink(&path, false);
    let _ = crate::fs::vfs::create(&path, crate::fs::vfs::Kind::Dev(crate::fs::vfs::Device::Blk(idx as u16)), 0o660, 0, 6);
    idx
}

fn guid_str(g: &[u8]) -> String {
    format!("{:08x}-{:04x}-{:04x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        u32::from_le_bytes([g[0], g[1], g[2], g[3]]), u16::from_le_bytes([g[4], g[5]]), u16::from_le_bytes([g[6], g[7]]),
        g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15])
}

/// (Re)read the partition table of disk `d` (BLKRRPART).
pub fn scan_partitions(d: usize) {
    // drop the old partition nodes
    {
        let mut blks = BLKS.lock();
        for b in blks.iter_mut().filter(|b| b.disk == d && b.part != 0 && b.count != 0) {
            let _ = crate::fs::vfs::unlink(&format!("/dev/{}", b.name), false);
            b.count = 0;
        }
    }
    let (dname, major, minor_base, ss, total) = {
        let d = disk(d);
        let e = d.e.lock();
        (e.name.clone(), e.major, e.minor_base, d.ss(), d.sectors)
    };
    let sep = if dname.as_bytes().last().map_or(false, |c| c.is_ascii_digit()) { "p" } else { "" };
    let mut sec = vec![0u8; ss];
    if !disk_read(d, 0, &mut sec) { sysfs::disk(d); return; }
    let mut parts: Vec<(u64, u64, String, String, String)> = Vec::new();
    let mbr_ok = sec[510] == 0x55 && sec[511] == 0xAA;
    let gpt = mbr_ok && (0..4).any(|i| sec[446 + i * 16 + 4] == 0xEE);
    if gpt {
        let mut h = vec![0u8; ss];
        if disk_read(d, 1, &mut h) && &h[0..8] == b"EFI PART" {
            let ent_lba = u64::from_le_bytes(h[72..80].try_into().unwrap());
            let n = u32::from_le_bytes(h[80..84].try_into().unwrap()).min(256) as usize;
            let esz = u32::from_le_bytes(h[84..88].try_into().unwrap()) as usize;
            if esz >= 128 && esz <= 1024 {
                let bytes = n * esz;
                let mut ents = vec![0u8; (bytes + ss - 1) / ss * ss];
                if disk_read(d, ent_lba, &mut ents) {
                    for i in 0..n {
                        let e = &ents[i * esz..(i + 1) * esz];
                        if e[0..16].iter().all(|&b| b == 0) { parts.push((0, 0, String::new(), String::new(), String::new())); continue; }
                        let first = u64::from_le_bytes(e[32..40].try_into().unwrap());
                        let last = u64::from_le_bytes(e[40..48].try_into().unwrap());
                        let name: String = char::decode_utf16(e[56..128].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0))
                            .filter_map(|r| r.ok()).collect();
                        parts.push((first, last.saturating_sub(first) + 1, name, guid_str(&e[16..32]), guid_str(&e[0..16])));
                    }
                }
            }
        }
    } else if mbr_ok {
        let mut extended = None;
        for i in 0..4 {
            let e = &sec[446 + i * 16..446 + i * 16 + 16];
            let typ = e[4];
            let start = u32::from_le_bytes(e[8..12].try_into().unwrap()) as u64;
            let cnt = u32::from_le_bytes(e[12..16].try_into().unwrap()) as u64;
            if matches!(typ, 0x05 | 0x0F | 0x85) && cnt != 0 && extended.is_none() { extended = Some(start); }
            if typ == 0 || cnt == 0 || matches!(typ, 0x05 | 0x0F | 0x85) { parts.push((0, 0, String::new(), String::new(), String::new())); continue; }
            parts.push((start, cnt, String::new(), String::new(), format!("mbr:{:02x}", typ)));
        }
        // the logical ones, from number 5 on: a chain of tables in the
        // extended partition, each with one partition and the next table
        let mut at = extended;
        while let (Some(base), Some(here)) = (extended, at.take()) {
            if parts.len() >= 63 || !disk_read(d, here, &mut sec) || sec[510] != 0x55 || sec[511] != 0xAA { break; }
            let f = |i: usize| (sec[446 + i * 16 + 4], u32::from_le_bytes(sec[454 + i * 16..458 + i * 16].try_into().unwrap()) as u64, u32::from_le_bytes(sec[458 + i * 16..462 + i * 16].try_into().unwrap()) as u64);
            let ((typ, start, cnt), (link, next, _)) = (f(0), f(1));
            if typ != 0 && cnt != 0 { parts.push((here + start, cnt, String::new(), String::new(), format!("mbr:{:02x}", typ))); }
            // (forwards only, so that it ends)
            if matches!(link, 0x05 | 0x0F | 0x85) && base + next > here { at = Some(base + next); }
        }
    }
    while parts.last().map_or(false, |p| p.1 == 0) { parts.pop(); }
    let mut found = 0;
    for (i, (start, cnt, label, uuid, ty)) in parts.into_iter().enumerate() {
        if cnt == 0 || start >= total { continue; }
        let cnt = cnt.min(total - start);
        let num = i as u32 + 1;
        let max_parts = if matches!(major, 179 | 259) { 63 } else { 15 };
        if num > max_parts { break; }
        add_blk(BlockDev { name: format!("{}{}{}", dname, sep, num), disk: d, start, count: cnt, part: num, major, minor: minor_base + num, label, uuid, type_guid: ty });
        found += 1;
    }
    sysfs::disk(d);
    if found > 0 { crate::klog!("{}: {} partition(s) ({})", dname, found, if gpt { "GPT" } else { "MBR" }); }
}

fn disk_read(d: usize, lba: u64, buf: &mut [u8]) -> bool {
    let d = disk(d);
    let e = &mut d.e.lock();
    let ss = d.ss();
    let mx = e.dev.max_xfer().max(ss);
    // (what waits to be written there goes first; the rest waits for the read)
    if let Some(k) = e.waits(lba, (buf.len() / ss) as u64) { for _ in 0..=k { e.next(); } }
    let mut done = 0;
    while done < buf.len() {
        let n = (buf.len() - done).min(mx);
        if !e.dev.read(lba + (done / ss) as u64, &mut buf[done..done + n]) { return false; }
        done += n;
    }
    true
}

fn disk_write(d: usize, lba: u64, buf: &[u8]) -> bool {
    let d = disk(d);
    let e = &mut d.e.lock();
    let ss = d.ss();
    let mx = e.dev.max_xfer().max(ss);
    let mut done = 0;
    while done < buf.len() {
        let n = (buf.len() - done).min(mx);
        if !e.write(lba + (done / ss) as u64, &buf[done..done + n]) { return false; }
        done += n;
    }
    if !e.line.is_empty() { WAITING.store(true, Ordering::Relaxed); crate::kthread::kwakeup(&WAITING as *const _ as usize); }
    true
}

/// Something is in the line of a disk.
static WAITING: AtomicBool = AtomicBool::new(false);

/// The threads: one that looks for new cards, and one that hands disks what
/// waits for them.
pub fn start() {
    mmc::watch();
    crate::kthread::spawn("disk", || loop {
        let me = &WAITING as *const _ as usize;
        if !WAITING.swap(false, Ordering::Relaxed) { crate::kthread::ksleep(me, 0, false); }
        // A fast disk is ready again within microseconds: a thread that
        // slept after each write would hold it up. A slow one is left alone.
        let mut since = crate::arch::pit::uptime_us();
        loop {
            let (mut more, mut moved) = (false, false);
            for d in disks() {
                // (somebody is reading from it)
                let Some(mut d) = d.e.try_lock() else { more = true; continue };
                if d.line.is_empty() && d.want == 0 { continue; }
                let n = d.line.len();
                d.look();
                moved |= d.line.len() != n;
                more |= !d.line.is_empty() || d.want != 0;
            }
            if !more { break; }
            let now = crate::arch::pit::uptime_us();
            if moved { since = now; }
            if now - since < 300 { crate::arch::smp::away(20); } else { crate::kthread::ksleep(me, 1, false); }
        }
    });
}

pub struct Info { pub disk: usize, pub start: u64, pub count: u64, pub ss: usize }

pub fn info(b: usize) -> Option<Info> {
    let blks = BLKS.lock();
    let x = blks.get(b)?;
    if x.count == 0 { return None; }
    let ss = disk(x.disk).ss();
    Some(Info { disk: x.disk, start: x.start, count: x.count, ss })
}

pub fn size(b: usize) -> u64 { info(b).map(|i| i.count * i.ss as u64).unwrap_or(0) }

/// Does the disk behind `b` refuse writes (BLKROGET)?
pub fn read_only(b: usize) -> bool { if dm::is(b) { return dm::read_only(b); } info(b).map_or(false, |i| disk(i.disk).ro) }

/// Byte-granular read; returns bytes read or -errno.
pub fn read(b: usize, off: u64, buf: &mut [u8]) -> i64 {
    if dm::is(b) { return dm::read(b, off, buf); }
    let Some(i) = info(b) else { return -6 };
    let total = i.count * i.ss as u64;
    if off >= total { return 0; }
    let len = (buf.len() as u64).min(total - off) as usize;
    let ss = i.ss as u64;
    let chunk = 256 * 1024usize;
    let mut done = 0usize;
    crate::cgroup::io(b, false, len as u64);
    while done < len {
        let pos = off + done as u64;
        let lba = pos / ss;
        let skip = (pos % ss) as usize;
        let want = (len - done).min(chunk);
        let nsec = ((skip + want) as u64 + ss - 1) / ss;
        if skip == 0 && want % i.ss == 0 {
            if !disk_read(i.disk, i.start + lba, &mut buf[done..done + want]) { return if done > 0 { done as i64 } else { -5 }; }
        } else {
            let mut tmp = vec![0u8; (nsec * ss) as usize];
            if !disk_read(i.disk, i.start + lba, &mut tmp) { return if done > 0 { done as i64 } else { -5 }; }
            buf[done..done + want].copy_from_slice(&tmp[skip..skip + want]);
        }
        done += want;
    }
    len as i64
}

/// Read pieces of a device, (byte of the request, byte of the device, length)
/// each, while the other processors use the kernel (smp::unlocked: the caller
/// holds nothing). `before` runs first, `sink` gets the data. False: some of it
/// could not be had like this.
pub fn read_unlocked(b: usize, runs: &[(usize, u64, usize)], before: &mut dyn FnMut(), sink: &mut dyn FnMut(usize, &[u8])) -> bool {
    if dm::is(b) { return dm::read_unlocked(b, runs, before, sink); }
    let Some(i) = info(b) else { return false };
    let ss = i.ss as u64;
    if runs.iter().any(|r| r.1 % ss != 0 || r.2 as u64 % ss != 0 || r.1 + r.2 as u64 > i.count * ss) { return false; }
    let d = disk(i.disk);
    crate::cgroup::io(b, false, runs.iter().map(|r| r.2 as u64).sum());
    crate::arch::smp::unlocked(|| {
        before();
        // (for each piece anew: somebody with the kernel lock may wait for it)
        let hold = || loop {
            if let Some(e) = d.e.try_lock() { break e; }
            crate::arch::smp::serve();
            core::hint::spin_loop();
        };
        for &(at, off, len) in runs {
            let mut done = 0;
            while done < len {
                let mut e = hold();
                let n = (len - done).min(e.dev.max_xfer().max(i.ss));
                let lba = i.start + (off + done as u64) / ss;
                if e.waits(lba, n as u64 / ss).is_some() { return false; }
                if !e.dev.fetch(lba, n, &mut |o, b| sink(at + done + o, b)) { return false; }
                done += n;
            }
        }
        true
    })
}

/// Byte-granular write (read-modify-write at the edges).
pub fn write(b: usize, off: u64, data: &[u8]) -> i64 {
    if dm::is(b) { return dm::write(b, off, data); }
    let Some(i) = info(b) else { return -6 };
    if disk(i.disk).ro { return -1; } // EPERM, as Linux answers a write to a read-only disk
    let total = i.count * i.ss as u64;
    if off >= total { return -28; }
    let len = (data.len() as u64).min(total - off) as usize;
    let ss = i.ss as u64;
    let chunk = 256 * 1024usize;
    let mut done = 0usize;
    while done < len {
        let pos = off + done as u64;
        let lba = pos / ss;
        let skip = (pos % ss) as usize;
        let want = (len - done).min(chunk);
        if skip == 0 && want % i.ss == 0 {
            if !disk_write(i.disk, i.start + lba, &data[done..done + want]) { return if done > 0 { done as i64 } else { -5 }; }
        } else {
            let nsec = ((skip + want) as u64 + ss - 1) / ss;
            let mut tmp = vec![0u8; (nsec * ss) as usize];
            // only the first and last sectors need reading
            let first_ok = disk_read(i.disk, i.start + lba, &mut tmp[..i.ss]);
            let last = (nsec - 1) as usize * i.ss;
            let last_ok = nsec == 1 || disk_read(i.disk, i.start + lba + nsec - 1, &mut tmp[last..]);
            if !first_ok || !last_ok { return if done > 0 { done as i64 } else { -5 }; }
            tmp[skip..skip + want].copy_from_slice(&data[done..done + want]);
            if !disk_write(i.disk, i.start + lba, &tmp) { return if done > 0 { done as i64 } else { -5 }; }
        }
        done += want;
    }
    len as i64
}

pub fn flush(b: usize) -> bool {
    if dm::is(b) { return dm::flush(b); }
    let Some(i) = info(b) else { return false };
    let d = disk(i.disk);
    let e = &mut d.e.lock();
    let n = e.wrote;
    flush_disk(e, n)
}

/// What was written before `ticket` is safe when this returns true.
pub fn flush_to(b: usize, ticket: u64) -> bool { if dm::is(b) { return dm::flush_to(b, ticket); } info(b).is_some_and(|i| flush_disk(&mut disk(i.disk).e.lock(), ticket)) }

fn flush_disk(e: &mut DiskEntry, n: u64) -> bool {
    loop {
        e.look();
        if let Some(r) = e.landed(n) { return r; }
        if e.flushing.is_none() {
            while e.begun() < n { e.next(); }
            e.want = n;
        }
        e.dev.finish();
    }
}

pub fn flush_all() { for d in disks() { let mut d = d.e.lock(); let n = d.wrote; flush_disk(&mut d, n); } }

/// What was written to this disk until now, for `landed`.
pub fn ticket(b: usize) -> u64 { if dm::is(b) { return dm::ticket(b); } info(b).map_or(0, |i| disk(i.disk).e.lock().wrote) }

/// Is it there for good? None: not yet, ask again (this never waits long, and
/// begins the flush that is needed).
pub fn landed(b: usize, ticket: u64) -> Option<bool> {
    if dm::is(b) { return dm::landed(b, ticket); }
    let Some(i) = info(b) else { return Some(false) };
    let d = disk(i.disk);
    let r = d.e.try_lock().and_then(|mut e| safe(&mut e, ticket));
    r
}
fn safe(e: &mut DiskEntry, ticket: u64) -> Option<bool> {
    e.look();
    if let Some(r) = e.landed(ticket) { return Some(r); }
    // (one under way may be for less; the next one is for all that ask)
    if e.flushing.is_none_or(|n| n < ticket) { e.want = e.want.max(ticket); e.look(); e.look(); return e.landed(ticket); }
    None
}

/// For whoever may sleep: everything written until now is safe on every disk
/// when this returns.
pub fn rest() {
    let l: Vec<(Arc<Slot>, u64)> = disks().into_iter().filter_map(|d| { let n = { let e = d.e.lock(); (e.safe.max(e.lost) < e.wrote).then_some(e.wrote) }; n.map(|n| (d, n)) }).collect();
    for (d, n) in l { while d.e.try_lock().is_none_or(|mut e| safe(&mut e, n).is_none()) { nap(); } }
}
/// `flush`, for whoever may sleep.
pub fn settle(b: usize) -> bool {
    if !crate::kthread::can_sleep() { return flush(b); }
    let n = ticket(b);
    loop { if let Some(r) = landed(b, n) { return r; } nap(); }
}
/// A millisecond for the others.
pub fn nap() { static ME: u8 = 0; crate::kthread::ksleep(&ME as *const u8 as usize, 1, false); }

/// Has the disk enough to do with what was written?
pub fn busy(b: usize) -> bool { if dm::is(b) { return dm::busy(b); } info(b).is_some_and(|i| disk(i.disk).e.try_lock().is_none_or(|mut e| e.look() && e.bytes >= FED)) }

pub fn rdev(b: usize) -> u64 {
    let blks = BLKS.lock();
    blks.get(b).map(|x| ((x.major as u64) << 8) | x.minor as u64).unwrap_or(0)
}

pub fn rescan(b: usize) -> i64 {
    if dm::is(b) { return -22; } // (as Linux: kpartx is for these)
    let Some(d) = BLKS.lock().get(b).filter(|x| x.part == 0).map(|x| x.disk) else { return -22 };
    scan_partitions(d);
    0
}

/// Find a partition by "PARTLABEL=x", "PARTUUID=x" or "/dev/name".
pub fn find(spec: &str) -> Option<usize> {
    let blks = BLKS.lock();
    let pos = if let Some(l) = spec.strip_prefix("PARTLABEL=") { blks.iter().position(|b| b.count != 0 && b.part != 0 && b.label == l) }
        else if let Some(u) = spec.strip_prefix("PARTUUID=") { blks.iter().position(|b| b.count != 0 && b.part != 0 && b.uuid.eq_ignore_ascii_case(u)) }
        else { let n = spec.trim_start_matches("/dev/"); blks.iter().position(|b| b.count != 0 && b.name == n) };
    pos
}

pub fn name(b: usize) -> String { BLKS.lock().get(b).map(|x| x.name.clone()).unwrap_or_default() }

/// /proc/partitions
pub fn proc_partitions() -> String {
    let mut s = String::from("major minor  #blocks  name\n\n");
    let blks = BLKS.lock();
    let disks = disks();
    for b in blks.iter().filter(|b| b.count != 0) {
        let ss = disks[b.disk].ss() as u64;
        s.push_str(&format!("{:5} {:5} {:10} {}\n", b.major, b.minor, b.count * ss / 1024, b.name));
    }
    s
}

/// Text a disk reports about itself, safe in a tab separated line.
pub fn ident(b: impl Iterator<Item = char>) -> String {
    let s: String = b.map(|c| if c.is_control() { ' ' } else { c }).collect();
    String::from(s.trim())
}

/// One line per device for sysinstall and tnu-udisksd: name, bytes, sector
/// size, kind, model (or partition label), partition UUID and type, serial
/// number (whole disks only)
pub fn describe_all() -> String {
    let mut s = String::new();
    let blks = BLKS.lock();
    let disks = disks();
    for b in blks.iter().filter(|b| b.count != 0) {
        let e = disks[b.disk].e.lock();
        let ss = disks[b.disk].ss() as u64;
        s.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\n", b.name, b.count * ss, ss, if b.part == 0 { e.dev.kind() } else { "part" },
            if b.part == 0 { e.dev.model() } else { b.label.clone() }, b.uuid, b.type_guid,
            if b.part == 0 { e.dev.serial() } else { String::new() }));
    }
    s
}
