//! The device mapper: block devices put together from others, driven through
//! /dev/mapper/control as on Linux, so that cryptsetup and LVM's tools work.
//! Targets: linear, striped, crypt, zero, error.
//!
//! A mapped device has an entry in the list of disks like any other, for its
//! name, size and node; what is read and written goes from `block::read` and
//! `write` to `read` and `write` here, and on to the devices below. (Not
//! through the `Disk` of the entry: the list of disks is locked then.)
use super::aes::{self, Aes};
use super::{Disk, Naming};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

pub const MAJOR: u32 = 253;
const VERSION: [u32; 3] = [4, 48, 0];
type R<T> = Result<T, i64>;
const EINVAL: i64 = -22;
const ENXIO: i64 = -6;
const EIO: i64 = -5;

struct Crypt {
    dev: usize,
    start: u64,
    data: Aes,
    /// XTS: the key of the tweak; CBC with ESSIV: the one that makes the IVs.
    second: Option<Aes>,
    xts: bool,
    iv_offset: u64,
    /// Bytes encrypted as one (512 to 4096); do IVs count these or 512 bytes?
    unit: usize,
    large_iv: bool,
}

enum Kind { Linear(usize, u64), Striped(u64, Vec<(usize, u64)>), Crypt(Box<Crypt>), Zero, Error }

/// `start`, `len`: in sectors of 512 bytes, as everything here.
struct Target { start: u64, len: u64, kind: Kind, name: &'static str, params: String }

impl Drop for Target {
    // (a key may be in it)
    fn drop(&mut self) { for b in unsafe { self.params.as_bytes_mut() } { unsafe { core::ptr::write_volatile(b, b' '); } } }
}

struct Table { targets: Vec<Target>, ro: bool }

impl Table {
    fn size(&self) -> u64 { self.targets.last().map_or(0, |t| t.start + t.len) }
    /// The devices it is on, each once.
    fn below(&self) -> Vec<usize> {
        let mut v = Vec::new();
        for t in &self.targets {
            match &t.kind { Kind::Linear(d, _) => v.push(*d), Kind::Striped(_, l) => v.extend(l.iter().map(|x| x.0)), Kind::Crypt(c) => v.push(c.dev), _ => {} }
        }
        v.sort(); v.dedup();
        v
    }
    fn sector(&self) -> usize {
        let mut s = 512;
        for t in &self.targets { if let Kind::Crypt(c) = &t.kind { s = s.max(c.unit); } }
        self.below().iter().filter_map(|&d| super::info(d)).map(|i| i.ss).fold(s, usize::max)
    }
}

struct Dev { minor: u32, name: String, uuid: String, live: Option<Arc<Table>>, next: Option<Table>, suspended: bool, event: u32, blk: usize }

static DEVS: Mutex<Vec<Dev>> = Mutex::new(Vec::new());
/// Entries in the list of disks, by minor number: they stay for the next one.
static BLKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static SECTORS: Mutex<Vec<Arc<(AtomicU64, AtomicUsize)>>> = Mutex::new(Vec::new());

/// What the list of disks shows.
struct Face(Arc<(AtomicU64, AtomicUsize)>);
impl Disk for Face {
    fn sector_size(&self) -> usize { self.0.1.load(Ordering::Relaxed) }
    fn sectors(&self) -> u64 { self.0.0.load(Ordering::Relaxed) }
    fn read(&mut self, _: u64, _: &mut [u8]) -> bool { false }
    fn write(&mut self, _: u64, _: &[u8]) -> bool { false }
    fn model(&self) -> String { String::from("mapped device") }
    fn kind(&self) -> &'static str { "dm" }
}

/// The table behind block device `b`, if it is a mapped one.
fn live(b: usize) -> Option<Option<Arc<Table>>> {
    if !BLKS.lock().contains(&b) { return None; }
    Some(DEVS.lock().iter().find(|d| d.blk == b).and_then(|d| d.live.clone()))
}
/// Is `b` a mapped device?
pub fn is(b: usize) -> bool { BLKS.lock().contains(&b) }

// ------------------------------------------------------------------ data

pub fn read(b: usize, off: u64, buf: &mut [u8]) -> i64 {
    let Some(Some(t)) = live(b) else { return ENXIO };
    let end = t.size() * 512;
    if off >= end { return 0; }
    let len = (buf.len() as u64).min(end - off) as usize;
    each(&t, off, len, |g, at, r| {
        let buf = &mut buf[r];
        let ok = |n: i64, want: usize| if n == want as i64 { Ok(()) } else { Err(EIO) };
        match &g.kind {
            Kind::Zero => { buf.fill(0); Ok(()) }
            Kind::Error => Err(EIO),
            Kind::Linear(d, s) => ok(super::read(*d, s * 512 + at, buf), buf.len()),
            Kind::Striped(..) => striped(&g.kind, at, buf.len(), |d, o, r| { let l = r.len(); ok(super::read(d, o, &mut buf[r]), l) }),
            Kind::Crypt(c) => {
                let u = c.unit as u64;
                let (from, to) = (at / u * u, (at + buf.len() as u64).div_ceil(u) * u);
                if from == at && to == at + buf.len() as u64 {
                    ok(super::read(c.dev, c.start * 512 + at, buf), buf.len())?;
                    c.run(at, buf, true);
                    return Ok(());
                }
                let mut tmp = vec![0u8; (to - from) as usize];
                ok(super::read(c.dev, c.start * 512 + from, &mut tmp), tmp.len())?;
                c.run(from, &mut tmp, true);
                let o = (at - from) as usize;
                buf.copy_from_slice(&tmp[o..o + buf.len()]);
                Ok(())
            }
        }
    }).map_or_else(|e| e, |_| len as i64)
}

/// As `block::read_unlocked`, for devices with one target on one other: an
/// encrypted disk decrypts here, while the others use the kernel.
pub fn read_unlocked(b: usize, runs: &[(usize, u64, usize)], before: &mut dyn FnMut(), sink: &mut dyn FnMut(usize, &[u8])) -> bool {
    let Some(Some(t)) = live(b) else { return false };
    let [g] = &t.targets[..] else { return false };
    if runs.iter().any(|r| r.1 + r.2 as u64 > g.len * 512) { return false; }
    let on = |start: u64| runs.iter().map(|r| (r.0, r.1 + start * 512, r.2)).collect::<Vec<_>>();
    match &g.kind {
        Kind::Linear(d, s) => super::read_unlocked(*d, &on(*s), before, sink),
        Kind::Crypt(c) => {
            let u = c.unit;
            if runs.iter().any(|r| r.1 % u as u64 != 0 || r.2 % u != 0) { return false; }
            // (no memory can be had while the kernel is left)
            let mut buf = vec![0u8; 64 << 10];
            // the run we are in, what of it has gone on, and what waits in
            // `buf` for the rest of its unit
            let (mut run, mut gone, mut have, mut bad) = (0, 0, 0, false);
            let ok = super::read_unlocked(c.dev, &on(c.start), before, &mut |mut at, mut d| {
                while !d.is_empty() && !bad {
                    let Some(&(to, off, len)) = runs.get(run) else { bad = true; return };
                    if at != to + gone + have { bad = true; return; }
                    let n = d.len().min(buf.len() - have).min(len - gone - have);
                    buf[have..have + n].copy_from_slice(&d[..n]);
                    (at, d, have) = (at + n, &d[n..], have + n);
                    let whole = have / u * u;
                    if whole > 0 {
                        c.run(off + gone as u64, &mut buf[..whole], true);
                        sink(to + gone, &buf[..whole]);
                        buf.copy_within(whole..have, 0);
                        gone += whole;
                        have -= whole;
                    }
                    if gone == len { (run, gone) = (run + 1, 0); }
                }
            });
            ok && !bad && run == runs.len()
        }
        _ => false,
    }
}

pub fn write(b: usize, off: u64, data: &[u8]) -> i64 {
    let Some(Some(t)) = live(b) else { return ENXIO };
    if t.ro { return -1; }
    let end = t.size() * 512;
    if off >= end { return -28; }
    let len = (data.len() as u64).min(end - off) as usize;
    each(&t, off, len, |g, at, r| {
        let data = &data[r];
        let ok = |n: i64, want: usize| if n == want as i64 { Ok(()) } else { Err(EIO) };
        match &g.kind {
            Kind::Zero => Ok(()),
            Kind::Error => Err(EIO),
            Kind::Linear(d, s) => ok(super::write(*d, s * 512 + at, data), data.len()),
            Kind::Striped(..) => striped(&g.kind, at, data.len(), |d, o, r| { let l = r.len(); ok(super::write(d, o, &data[r]), l) }),
            Kind::Crypt(c) => {
                let u = c.unit as u64;
                let end = at + data.len() as u64;
                let mut pos = at;
                while pos < end {
                    let from = pos / u * u;
                    let to = (from + (64 << 10)).min(end.div_ceil(u) * u);
                    let mut tmp = vec![0u8; (to - from) as usize];
                    let (a, z) = (pos, to.min(end));
                    if a != from || z != to {
                        // parts of the first or the last unit stay
                        ok(super::read(c.dev, c.start * 512 + from, &mut tmp), tmp.len())?;
                        c.run(from, &mut tmp, true);
                    }
                    tmp[(a - from) as usize..(z - from) as usize].copy_from_slice(&data[(a - at) as usize..(z - at) as usize]);
                    c.run(from, &mut tmp, false);
                    ok(super::write(c.dev, c.start * 512 + from, &tmp), tmp.len())?;
                    pos = z;
                }
                Ok(())
            }
        }
    }).map_or_else(|e| e, |_| len as i64)
}

/// The targets of a range: each gets where it begins in it, and the bytes.
fn each(t: &Table, off: u64, len: usize, mut f: impl FnMut(&Target, u64, core::ops::Range<usize>) -> R<()>) -> R<()> {
    let mut done = 0;
    while done < len {
        let pos = off + done as u64;
        let k = t.targets.partition_point(|g| (g.start + g.len) * 512 <= pos);
        let g = t.targets.get(k).ok_or(EIO)?;
        let at = pos - g.start * 512;
        let n = ((g.len * 512 - at) as usize).min(len - done);
        f(g, at, done..done + n)?;
        done += n;
    }
    Ok(())
}

fn striped(k: &Kind, at: u64, len: usize, mut f: impl FnMut(usize, u64, core::ops::Range<usize>) -> R<()>) -> R<()> {
    let Kind::Striped(chunk, devs) = k else { return Err(EIO) };
    let chunk = chunk * 512;
    let mut done = 0;
    while done < len {
        let pos = at + done as u64;
        let (c, o) = (pos / chunk, pos % chunk);
        let n = ((chunk - o) as usize).min(len - done);
        let (d, s) = devs[(c % devs.len() as u64) as usize];
        f(d, s * 512 + c / devs.len() as u64 * chunk + o, done..done + n)?;
        done += n;
    }
    Ok(())
}

impl Crypt {
    /// `at`: byte offset in the target, at the beginning of a unit.
    fn run(&self, at: u64, data: &mut [u8], dec: bool) {
        for (i, s) in data.chunks_exact_mut(self.unit).enumerate() {
            let sector = at / 512 + (i * self.unit / 512) as u64;
            let n = self.iv_offset.wrapping_add(if self.large_iv { sector / (self.unit / 512) as u64 } else { sector });
            let mut iv = [0u8; 16];
            iv[..8].copy_from_slice(&n.to_le_bytes());
            if let Some(k) = &self.second { k.block(&mut iv, false); }
            if self.xts { aes::xts(&self.data, iv, s, dec); } else { aes::cbc(&self.data, iv, s, dec); }
        }
    }
}

// ------------------------------------------------- what is safe on the disk

/// One device below: its tickets are ours. More: a flush at once.
fn single(t: &Table) -> Option<usize> { let v = t.below(); if v.len() == 1 { Some(v[0]) } else { None } }

pub fn flush(b: usize) -> bool {
    let Some(Some(t)) = live(b) else { return false };
    let mut ok = true;
    for d in t.below() { ok &= super::flush(d); }
    ok
}
pub fn ticket(b: usize) -> u64 { live(b).flatten().and_then(|t| single(&t)).map_or(0, super::ticket) }
pub fn landed(b: usize, n: u64) -> Option<bool> {
    let Some(Some(t)) = live(b) else { return Some(false) };
    match single(&t) { Some(d) => super::landed(d, n), None => Some(flush(b)) }
}
pub fn flush_to(b: usize, n: u64) -> bool {
    let Some(Some(t)) = live(b) else { return false };
    match single(&t) { Some(d) => super::flush_to(d, n), None => flush(b) }
}
pub fn busy(b: usize) -> bool { live(b).flatten().is_some_and(|t| t.below().into_iter().any(super::busy)) }
pub fn read_only(b: usize) -> bool { live(b).flatten().is_some_and(|t| t.ro || t.below().into_iter().any(super::read_only)) }

/// Is `b` part of a mapped device? (Then nothing else may have it.)
pub fn holds(b: usize) -> bool { DEVS.lock().iter().any(|d| d.live.as_ref().is_some_and(|t| t.below().contains(&b)) || d.next.as_ref().is_some_and(|t| t.below().contains(&b))) }

/// For /sys and tools: name and uuid of the mapped device `minor`.
pub fn names(minor: u32) -> Option<(String, String, bool)> { DEVS.lock().iter().find(|d| d.minor == minor).map(|d| (d.name.clone(), d.uuid.clone(), d.suspended)) }

// ---------------------------------------------------------------- tables

/// "major:minor" or a path.
fn device(s: &str) -> R<usize> {
    if let Some((a, b)) = s.split_once(':') {
        if let (Ok(a), Ok(b)) = (a.parse::<u32>(), b.parse::<u32>()) { return super::by_number(a, b).ok_or(ENXIO); }
    }
    match crate::fs::vfs::lookup(s, true)?.inner.lock().kind { crate::fs::vfs::Kind::Dev(crate::fs::vfs::Device::Blk(b)) => Ok(b as usize), _ => Err(-15) }
}
pub fn number(b: usize) -> String { let r = super::rdev(b); format!("{}:{}", r >> 8, r & 0xff) }
fn num(s: Option<&str>) -> R<u64> { s.and_then(|s| s.parse().ok()).ok_or(EINVAL) }

/// `what` is `len` sectors from `start` on: is there so much?
fn fits(b: usize, start: u64, len: u64) -> R<()> {
    let have = super::size(b) / 512;
    if start.checked_add(len).is_none_or(|e| e > have) { crate::klog!("dm: {} is too small ({} sectors)", super::name(b), have); return Err(EINVAL); }
    Ok(())
}

/// The key of the data and that of the tweak or the IVs; whether it is XTS.
fn keys(cipher: &str, raw: &[u8]) -> Option<(Aes, Option<Aes>, bool)> {
    let hw = core::arch::x86_64::__cpuid(1).ecx & 1 << 25 != 0;
    Some(match cipher {
        "aes-xts-plain64" | "aes-xts-plain" | "capi:xts(aes)-plain64" if matches!(raw.len(), 32 | 64) => {
            let (a, b) = raw.split_at(raw.len() / 2);
            (Aes::new(a, hw)?, Some(Aes::new(b, hw)?), true)
        }
        "aes-cbc-essiv:sha256" => (Aes::new(raw, hw)?, Some(Aes::new(&aes::sha256(raw), hw)?), false),
        "aes-cbc-plain64" | "aes-cbc-plain" => (Aes::new(raw, hw)?, None, false),
        _ => return None,
    })
}
/// Encrypt or decrypt what is no device: sectors of 512 bytes from number 0 on.
pub fn crypt(cipher: &str, key: &[u8], data: &mut [u8], dec: bool) -> R<()> {
    let (d, second, xts) = keys(cipher, key).ok_or(-2i64)?;
    Crypt { dev: 0, start: 0, data: d, second, xts, iv_offset: 0, unit: 512, large_iv: false }.run(0, data, dec);
    Ok(())
}

fn target(name: &str, params: &str, start: u64, len: u64) -> R<Target> {
    let mut w = params.split_ascii_whitespace();
    let (name, kind, shown) = match name {
        "linear" => {
            let (d, s) = (device(w.next().ok_or(EINVAL)?)?, num(w.next())?);
            fits(d, s, len)?;
            ("linear", Kind::Linear(d, s), format!("{} {}", number(d), s))
        }
        "striped" => {
            let (n, chunk) = (num(w.next())?, num(w.next())?);
            if n == 0 || n > 128 || chunk == 0 || len % n != 0 || len / n % chunk != 0 { return Err(EINVAL); }
            let mut l = Vec::new();
            for _ in 0..n { let (d, s) = (device(w.next().ok_or(EINVAL)?)?, num(w.next())?); fits(d, s, len / n)?; l.push((d, s)); }
            let mut t = format!("{} {}", n, chunk);
            for (d, s) in &l { t.push_str(&format!(" {} {}", number(*d), s)); }
            ("striped", Kind::Striped(chunk, l), t)
        }
        "zero" => ("zero", Kind::Zero, String::new()),
        "error" => ("error", Kind::Error, String::new()),
        "crypt" => {
            let (cipher, key, iv_offset) = (w.next().ok_or(EINVAL)?, w.next().ok_or(EINVAL)?, num(w.next())?);
            let (dev, s) = (device(w.next().ok_or(EINVAL)?)?, num(w.next())?);
            fits(dev, s, len)?;
            let (mut unit, mut large_iv, mut opts) = (512usize, false, String::new());
            let n = if let Some(n) = w.next() { n.parse::<usize>().map_err(|_| EINVAL)? } else { 0 };
            for _ in 0..n {
                let o = w.next().ok_or(EINVAL)?;
                if let Some(v) = o.strip_prefix("sector_size:") {
                    unit = v.parse().map_err(|_| EINVAL)?;
                    if !matches!(unit, 512 | 1024 | 2048 | 4096) { return Err(EINVAL); }
                } else { match o {
                    "iv_large_sectors" => large_iv = true,
                    // (about how Linux spreads the work, and about TRIM: nothing to do)
                    "allow_discards" | "same_cpu_crypt" | "submit_from_crypt_cpus" | "no_read_workqueue" | "no_write_workqueue" | "high_priority" => {}
                    _ => { crate::klog!("dm: crypt: option {} is not known", o); return Err(EINVAL); }
                } }
                opts.push(' '); opts.push_str(o);
            }
            if len % (unit as u64 / 512) != 0 { return Err(EINVAL); }
            let mut raw = unhex(key)?;
            let made = keys(cipher, &raw);
            wipe(&mut raw);
            let Some((data, second, xts)) = made else { crate::klog!("dm: crypt: {} with this key is not supported", cipher); return Err(-2) };
            let shown = format!("{} {} {} {} {}{}", cipher, key, iv_offset, number(dev), s, if n > 0 { format!(" {}{}", n, opts) } else { String::new() });
            ("crypt", Kind::Crypt(Box::new(Crypt { dev, start: s, data, second, xts, iv_offset, unit, large_iv })), shown)
        }
        _ => { crate::klog!("dm: there is no target {}", name); return Err(EINVAL) }
    };
    Ok(Target { start, len, kind, name, params: shown })
}

fn wipe(b: &mut [u8]) { for x in b { unsafe { core::ptr::write_volatile(x, 0); } } }
fn unhex(s: &str) -> R<Vec<u8>> {
    let s = if s == "-" { "" } else { s };
    if s.len() % 2 != 0 { return Err(EINVAL); }
    let d = |c: u8| (c as char).to_digit(16).ok_or(EINVAL);
    s.as_bytes().chunks_exact(2).map(|c| Ok((d(c[0])? << 4 | d(c[1])?) as u8)).collect()
}

// --------------------------------------------------------------- control

const HEAD: usize = 312;
const F_READONLY: u32 = 1; const F_SUSPEND: u32 = 2; const F_PERSISTENT: u32 = 8; const F_TABLE: u32 = 16;
const F_ACTIVE: u32 = 32; const F_INACTIVE: u32 = 64; const F_FULL: u32 = 256; const F_QUERY_INACTIVE: u32 = 4096;
const F_NEW_UUID: u32 = 1 << 14; const F_DATA_OUT: u32 = 1 << 16;

fn g32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn g64(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }
fn p32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
fn p64(b: &mut [u8], o: usize, v: u64) { b[o..o + 8].copy_from_slice(&v.to_le_bytes()); }
fn text(b: &[u8]) -> R<String> {
    let n = b.iter().position(|&c| c == 0).ok_or(EINVAL)?;
    core::str::from_utf8(&b[..n]).map(String::from).map_err(|_| EINVAL)
}
fn dev_number(minor: u32) -> u64 { (minor as u64 & 0xff) | (MAJOR as u64) << 8 | (minor as u64 & !0xff) << 12 }
fn minor_of(dev: u64) -> Option<u32> { if (dev >> 8 & 0xfff) as u32 != MAJOR { return None; } Some((dev & 0xff | dev >> 12 & 0xfff00) as u32) }

/// An ioctl on /dev/mapper/control. (The whole argument is copied in, and what
/// is not zero of the answer out.)
pub fn ioctl(req: u32, arg: u64) -> i64 {
    if (req >> 8) & 0xff != 0xfd { return -25; }
    match control(req & 0xff, arg) { Ok(()) => 0, Err(e) => e }
}

fn control(cmd: u32, arg: u64) -> R<()> {
    let mut h = [0u8; HEAD];
    h.copy_from_slice(crate::syscall::uslice(arg, HEAD)?);
    if g32(&h, 0) != VERSION[0] || g32(&h, 4) > VERSION[1] && cmd != 0 { return Err(EINVAL); }
    for i in 0..3 { p32(&mut h, i * 4, VERSION[i]); }
    let size = g32(&h, 12) as usize;
    if cmd == 0 { return crate::syscall::put_bytes(arg, &h); }
    if size < HEAD || size > 16 << 20 { return Err(EINVAL); }
    let mut start = g32(&h, 16) as usize;
    let mut buf = Vec::new();
    buf.try_reserve_exact(size).map_err(|_| -12i64)?;
    buf.extend_from_slice(crate::syscall::uslice(arg, size)?);
    buf[..HEAD].copy_from_slice(&h);
    let mut flags = g32(&h, 28) & !(F_FULL | F_DATA_OUT);
    // the answer behind the header; None: only the header goes back
    let out: Option<Vec<u8>> = match cmd {
        1 => { let l: Vec<u32> = DEVS.lock().iter().map(|d| d.minor).collect(); for m in l { let _ = remove(m); } None }
        2 => Some(list()),
        3 => { let m = create(&buf, flags)?; show(&mut buf, m, &mut flags)?; None }
        4 => { let m = find(&buf)?; remove(m)?; flags &= !(F_ACTIVE | F_INACTIVE); None }
        5 => {
            let m = find(&buf)?;
            if start < HEAD || start >= size { return Err(EINVAL); }
            let new = text(&buf[start..])?;
            rename(m, new, flags & F_NEW_UUID != 0)?;
            show(&mut buf, m, &mut flags)?;
            None
        }
        6 => { let m = find(&buf)?; suspend(m, flags & F_SUSPEND != 0)?; show(&mut buf, m, &mut flags)?; None }
        7 | 16 => { let m = find(&buf)?; show(&mut buf, m, &mut flags)?; None }
        8 => { let m = find(&buf)?; show(&mut buf, m, &mut flags)?; Some(status(m, flags)?) }
        9 => {
            let m = find(&buf)?;
            let t = parse(&buf, start, g32(&h, 20), flags & F_READONLY != 0);
            wipe(&mut buf[start.min(size)..]);
            let t = t?;
            // (never on itself)
            let mine = DEVS.lock().iter().find(|d| d.minor == m).map(|d| d.blk);
            if mine.is_some_and(|b| over(&t, b)) { return Err(-40); }
            DEVS.lock().iter_mut().find(|d| d.minor == m).ok_or(ENXIO)?.next = Some(t);
            show(&mut buf, m, &mut flags)?;
            None
        }
        10 => { let m = find(&buf)?; if let Some(d) = DEVS.lock().iter_mut().find(|d| d.minor == m) { d.next = None; } show(&mut buf, m, &mut flags)?; None }
        11 => {
            let m = find(&buf)?;
            show(&mut buf, m, &mut flags)?;
            let g = DEVS.lock();
            let d = g.iter().find(|d| d.minor == m).ok_or(ENXIO)?;
            let l = if flags & F_QUERY_INACTIVE != 0 { d.next.as_ref() } else { d.live.as_deref() }.map(|t| t.below()).unwrap_or_default();
            drop(g);
            let mut o = vec![0u8; 8 + l.len() * 8];
            p32(&mut o, 0, l.len() as u32);
            for (i, b) in l.iter().enumerate() { let r = super::rdev(*b); p64(&mut o, 8 + i * 8, (r & 0xff) | (r >> 8) << 8); }
            Some(o)
        }
        12 => { let m = find(&buf)?; show(&mut buf, m, &mut flags)?; Some(status(m, flags)?) }
        13 | 17 => {
            let want = if cmd == 17 { text(&buf[48..176])? } else { String::new() };
            let mut o = Vec::new();
            let all = [("crypt", [1, 24, 0]), ("striped", [1, 6, 0]), ("linear", [1, 4, 0]), ("zero", [1, 2, 0]), ("error", [1, 6, 0])];
            let l: Vec<_> = all.iter().filter(|t| cmd == 13 || t.0 == want).collect();
            if l.is_empty() { return Err(EINVAL); }
            for (i, (n, v)) in l.iter().enumerate() {
                let len = (16 + n.len() + 1 + 7) & !7;
                let mut e = vec![0u8; len];
                if i + 1 < l.len() { p32(&mut e, 0, len as u32); }
                for k in 0..3 { p32(&mut e, 4 + k * 4, v[k]); }
                e[16..16 + n.len()].copy_from_slice(n.as_bytes());
                o.extend(e);
            }
            Some(o)
        }
        14 => return Err(EINVAL), // (no target here takes messages)
        _ => return Err(-25),
    };
    let mut end = HEAD;
    if let Some(o) = out {
        start = HEAD;
        if start + o.len() > size { flags |= F_FULL; } else {
            buf[start..start + o.len()].copy_from_slice(&o);
            end = start + o.len();
            flags |= F_DATA_OUT;
        }
        p32(&mut buf, 16, start as u32);
        p32(&mut buf, 12, end as u32);
    }
    p32(&mut buf, 28, flags);
    let r = crate::syscall::put_bytes(arg, &buf[..end]);
    wipe(&mut buf);
    r
}

/// Is block device `b` somewhere below this table?
fn over(t: &Table, b: usize) -> bool { t.below().into_iter().any(|d| d == b || live(d).flatten().is_some_and(|t| over(&t, b))) }

/// The device that the header names: by uuid, name or number.
fn find(h: &[u8]) -> R<u32> {
    let (name, uuid, dev) = (text(&h[48..176])?, text(&h[176..305])?, g64(h, 40));
    let g = DEVS.lock();
    let d = if !uuid.is_empty() { g.iter().find(|d| d.uuid == uuid) } else if !name.is_empty() { g.iter().find(|d| d.name == name) } else { minor_of(dev).and_then(|m| g.iter().find(|d| d.minor == m)) };
    d.map(|d| d.minor).ok_or(ENXIO)
}

/// Mounted, used for swap, or below another one?
fn used(b: usize) -> i32 { crate::fs::volume::in_use(b) as i32 + crate::mm::swap::uses_all(b) as i32 + holds(b) as i32 }

fn show(h: &mut [u8], minor: u32, flags: &mut u32) -> R<()> {
    let (blk, name, uuid, live, next, suspended, event, ro) = {
        let g = DEVS.lock();
        let d = g.iter().find(|d| d.minor == minor).ok_or(ENXIO)?;
        let t = if *flags & F_QUERY_INACTIVE != 0 { d.next.as_ref() } else { d.live.as_deref() };
        (d.blk, d.name.clone(), d.uuid.clone(), d.live.is_some(), d.next.is_some(), d.suspended, d.event, t.map(|t| (t.targets.len(), t.ro)))
    };
    *flags &= !(F_SUSPEND | F_ACTIVE | F_INACTIVE | F_READONLY);
    if suspended { *flags |= F_SUSPEND; }
    if live { *flags |= F_ACTIVE; }
    if next { *flags |= F_INACTIVE; }
    if ro.is_some_and(|r| r.1) { *flags |= F_READONLY; }
    p32(h, 20, ro.map_or(0, |r| r.0 as u32));
    p32(h, 24, used(blk) as u32);
    p32(h, 32, event);
    p64(h, 40, dev_number(minor));
    h[48..305].fill(0);
    h[48..48 + name.len()].copy_from_slice(name.as_bytes());
    h[176..176 + uuid.len()].copy_from_slice(uuid.as_bytes());
    Ok(())
}

fn create(h: &[u8], flags: u32) -> R<u32> {
    let (name, uuid) = (text(&h[48..176])?, text(&h[176..305])?);
    if name.is_empty() || name.contains('/') { return Err(EINVAL); }
    let minor = {
        let g = DEVS.lock();
        if g.iter().any(|d| d.name == name || !uuid.is_empty() && d.uuid == uuid) { return Err(-16); }
        let free = |m: u32| !g.iter().any(|d| d.minor == m);
        if flags & F_PERSISTENT != 0 { let m = minor_of(g64(h, 40)).unwrap_or((g64(h, 40) & 0xff) as u32); if !free(m) { return Err(-16); } m } else { (0..).find(|&m| free(m)).unwrap() }
    };
    if minor > 255 { return Err(-28); }
    // an entry in the list of disks for every number up to this one
    loop {
        let k = SECTORS.lock().len();
        if k > minor as usize { break; }
        let s = Arc::new((AtomicU64::new(0), AtomicUsize::new(512)));
        SECTORS.lock().push(s.clone());
        let blk = super::register_as(Box::new(Face(s)), Naming::Dm(k as u32));
        BLKS.lock().push(blk);
    }
    let blk = BLKS.lock()[minor as usize];
    DEVS.lock().push(Dev { minor, name, uuid, live: None, next: None, suspended: false, event: 0, blk });
    super::present(blk, true);
    Ok(minor)
}

/// A device with one target of `len` sectors, for the kernel itself.
pub fn map(name: &str, uuid: &str, len: u64, kind: &str, params: &str) -> R<usize> {
    if name.len() > 127 || uuid.len() > 128 { return Err(EINVAL); }
    let t = Table { targets: vec![target(kind, params, 0, len)?], ro: false };
    let mut h = [0u8; HEAD];
    h[48..48 + name.len()].copy_from_slice(name.as_bytes());
    h[176..176 + uuid.len()].copy_from_slice(uuid.as_bytes());
    let m = create(&h, 0)?;
    if let Some(d) = DEVS.lock().iter_mut().find(|d| d.minor == m) { d.next = Some(t); }
    suspend(m, false)?;
    let blk = DEVS.lock().iter().find(|d| d.minor == m).map(|d| d.blk).ok_or(ENXIO)?;
    let _ = crate::fs::vfs::create(&format!("/dev/mapper/{}", name), crate::fs::vfs::Kind::Symlink(format!("../{}", super::name(blk))), 0o777, 0, 0);
    Ok(blk)
}
/// The name in /dev/mapper of block device `b`.
pub fn title(b: usize) -> Option<String> { DEVS.lock().iter().find(|d| d.blk == b).map(|d| d.name.clone()) }

fn remove(minor: u32) -> R<()> {
    let blk = DEVS.lock().iter().find(|d| d.minor == minor).map(|d| d.blk).ok_or(ENXIO)?;
    if used(blk) > 0 { return Err(-16); }
    flush(blk);
    // (dropped outside the lock)
    let d = { let mut g = DEVS.lock(); let k = g.iter().position(|d| d.minor == minor).ok_or(ENXIO)?; g.remove(k) };
    if let Some(t) = &d.live { for b in t.below() { super::sysfs::hold(b, &format!("dm-{}", minor), false); } }
    resize(minor, 0, 512);
    super::present(blk, false);
    // (the link that `map` made; dmsetup and cryptsetup look after theirs)
    let link = format!("/dev/mapper/{}", d.name);
    if crate::fs::vfs::lookup(&link, false).is_ok_and(|n| matches!(n.inner.lock().kind, crate::fs::vfs::Kind::Symlink(_))) { let _ = crate::fs::vfs::unlink(&link, false); }
    drop(d);
    Ok(())
}

fn rename(minor: u32, new: String, uuid: bool) -> R<()> {
    let mut g = DEVS.lock();
    if new.is_empty() || new.len() > if uuid { 128 } else { 127 } || !uuid && new.contains('/') { return Err(EINVAL); }
    if g.iter().any(|d| if uuid { d.uuid == new } else { d.name == new }) { return Err(-16); }
    let d = g.iter_mut().find(|d| d.minor == minor).ok_or(ENXIO)?;
    if uuid { if !d.uuid.is_empty() { return Err(EINVAL); } d.uuid = new; } else { d.name = new; }
    let blk = d.blk;
    drop(g);
    super::show(blk);
    links(minor, true);
    Ok(())
}

fn resize(minor: u32, sectors: u64, ss: usize) {
    let (s, blk) = (SECTORS.lock()[minor as usize].clone(), BLKS.lock()[minor as usize]);
    s.0.store(sectors * 512 / ss as u64, Ordering::Relaxed);
    s.1.store(ss, Ordering::Relaxed);
    super::resize(blk, sectors * 512 / ss as u64, ss);
}

/// Say in /sys what it is on.
fn links(minor: u32, on: bool) {
    let t = DEVS.lock().iter().find(|d| d.minor == minor).and_then(|d| d.live.clone());
    if let Some(t) = t { for b in t.below() { super::sysfs::hold(b, &format!("dm-{}", minor), on); } }
}

/// Suspend: what was written is on its way. Resume: the table loaded last
/// takes over.
fn suspend(minor: u32, stop: bool) -> R<()> {
    let blk = DEVS.lock().iter().find(|d| d.minor == minor).map(|d| d.blk).ok_or(ENXIO)?;
    if stop {
        flush(blk);
        if let Some(d) = DEVS.lock().iter_mut().find(|d| d.minor == minor) { d.suspended = true; }
        super::show(blk);
        links(minor, true);
        return Ok(());
    }
    let (size, old) = {
        let mut g = DEVS.lock();
        let d = g.iter_mut().find(|d| d.minor == minor).ok_or(ENXIO)?;
        d.suspended = false;
        let old = d.next.take().and_then(|t| d.live.replace(Arc::new(t)));
        (d.live.clone(), old)
    };
    if let Some(t) = &old { for b in t.below() { super::sysfs::hold(b, &format!("dm-{}", minor), false); } }
    drop(old);
    if let Some(t) = size { let ss = t.sector(); resize(minor, t.size(), ss); }
    super::show(blk);
    links(minor, true);
    Ok(())
}

fn parse(b: &[u8], start: usize, count: u32, ro: bool) -> R<Table> {
    let mut at = start;
    let mut t = Table { targets: Vec::new(), ro };
    if count == 0 { return Err(EINVAL); }
    for _ in 0..count {
        if at < HEAD || at + 40 > b.len() { return Err(EINVAL); }
        let (first, len, next) = (g64(b, at), g64(b, at + 8), g32(b, at + 20) as usize);
        let kind = text(&b[at + 24..at + 40])?;
        let params = text(&b[at + 40..])?;
        // one after the other, without holes
        if first != t.size() || len == 0 || first.checked_add(len).is_none_or(|e| e > 1 << 52) { return Err(EINVAL); }
        let g = target(&kind, &params, first, len);
        let mut p = params.into_bytes(); wipe(&mut p);
        t.targets.push(g?);
        at = at.checked_add(next).ok_or(EINVAL)?;
    }
    Ok(t)
}

fn status(minor: u32, flags: u32) -> R<Vec<u8>> {
    let g = DEVS.lock();
    let d = g.iter().find(|d| d.minor == minor).ok_or(ENXIO)?;
    let t = if flags & F_QUERY_INACTIVE != 0 { d.next.as_ref() } else { d.live.as_deref() };
    let mut o: Vec<u8> = Vec::new();
    for g in t.iter().flat_map(|t| &t.targets) {
        let at = o.len();
        let p: String = if flags & F_TABLE != 0 { g.params.clone() } else { match &g.kind { Kind::Striped(_, l) => format!("{} {} 1 {}", l.len(), l.iter().map(|x| number(x.0)).collect::<Vec<_>>().join(" "), "A".repeat(l.len())), _ => String::new() } };
        let mut e = vec![0u8; (40 + p.len() + 1 + 7) & !7];
        p64(&mut e, 0, g.start); p64(&mut e, 8, g.len);
        let next = (at + e.len()) as u32;
        p32(&mut e, 20, next);
        e[24..24 + g.name.len()].copy_from_slice(g.name.as_bytes());
        e[40..40 + p.len()].copy_from_slice(p.as_bytes());
        o.extend(e);
    }
    Ok(o)
}

fn list() -> Vec<u8> {
    let g = DEVS.lock();
    if g.is_empty() { return vec![0u8; 16]; }
    let mut o: Vec<u8> = Vec::new();
    for (i, d) in g.iter().enumerate() {
        let name = (12 + d.name.len() + 1 + 7) & !7;
        let mut e = vec![0u8; (name + 8 + d.uuid.len() + 1 + 7) & !7];
        p64(&mut e, 0, dev_number(d.minor));
        if i + 1 < g.len() { let n = e.len() as u32; p32(&mut e, 8, n); }
        e[12..12 + d.name.len()].copy_from_slice(d.name.as_bytes());
        p32(&mut e, name, d.event);
        p32(&mut e, name + 4, if d.uuid.is_empty() { 2 } else { 1 });
        e[name + 8..name + 8 + d.uuid.len()].copy_from_slice(d.uuid.as_bytes());
        o.extend(e);
    }
    o
}

/// Lines for /proc/partitions' readers and `tnu-report`.
pub fn describe() -> String {
    DEVS.lock().iter().map(|d| format!("dm-{} {} {}{}\n", d.minor, d.name, d.live.as_ref().map_or("no table".to_string(), |t| t.targets.iter().map(|t| t.name).collect::<Vec<_>>().join("+")), if d.suspended { " suspended" } else { "" })).collect()
}
