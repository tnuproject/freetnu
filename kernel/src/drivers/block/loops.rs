//! /dev/loopN: a file (or a part of a disk) as a block device, for images that
//! are mounted, driven with the ioctls of Linux: losetup, mount -o loop,
//! programs that carry their files in an image.
//!
//! Like mapped devices (dm.rs) they have an entry in the list of disks for name,
//! size and node, and what is read or written goes straight from `block::read` to
//! `read` here: the file below may have to wait for its own disk, and no entry
//! of the list may stay locked meanwhile.
use super::{BLKS, Disk, Naming};
use crate::fs::file::{self, FileKind, FileRef};
use crate::fs::vfs::{Device, Kind, Node};
use crate::syscall::{get_fd, put_bytes, uslice};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

pub const MAJOR: u32 = 7;
const MOST: u32 = 256;
const RO: u32 = 1; const AUTOCLEAR: u32 = 4; const PARTSCAN: u32 = 8; const DIRECT: u32 = 16;
const EPERM: i64 = -1; const ENXIO: i64 = -6; const EBADF: i64 = -9; const EBUSY: i64 = -16; const EEXIST: i64 = -17; const ENODEV: i64 = -19; const EINVAL: i64 = -22; const ENOTTY: i64 = -25;

/// What is below: held open as long as the device has it.
#[derive(Clone)]
struct Below { file: FileRef, node: Arc<Node>, blk: Option<usize>, offset: u64, limit: u64, flags: u32, ss: usize, name: [u8; 64], crypt: [u8; 64], init: [u64; 2] }

struct Loop { n: u32, blk: usize, disk: usize, below: Option<Arc<Below>>, openers: u32, gone: bool }
static LOOPS: Mutex<Vec<Loop>> = Mutex::new(Vec::new());
/// Some of them have something below (else nobody has to look here).
static USED: AtomicBool = AtomicBool::new(false);

/// What the list of disks shows.
struct Face;
impl Disk for Face {
    fn sector_size(&self) -> usize { 512 }
    fn sectors(&self) -> u64 { 0 }
    fn read(&mut self, _: u64, _: &mut [u8]) -> bool { false }
    fn write(&mut self, _: u64, _: &[u8]) -> bool { false }
    fn model(&self) -> String { String::new() }
    fn kind(&self) -> &'static str { "loop" }
}

/// The first eight, as Linux has them from the start.
pub fn init() { for n in 0..8 { add(n); } }

pub fn add(n: u32) -> i64 {
    if n >= MOST { return EINVAL; }
    let old = LOOPS.lock().iter_mut().find(|l| l.n == n).map(|l| (l.blk, core::mem::take(&mut l.gone)));
    match old {
        Some((_, false)) => EEXIST,
        Some((b, true)) => { super::present(b, true); n as i64 }
        None => {
            let blk = super::register_as(Box::new(Face), Naming::Loop(n));
            let disk = BLKS.lock()[blk].disk;
            LOOPS.lock().push(Loop { n, blk, disk, below: None, openers: 0, gone: false });
            super::present(blk, true);
            n as i64
        }
    }
}

/// Is `b` one of them, or a partition of one?
pub fn is(b: usize) -> bool { let d = BLKS.lock().get(b).map(|x| x.disk); d.is_some_and(|d| of_disk(d)) }
pub fn of_disk(d: usize) -> bool { LOOPS.lock().iter().any(|l| l.disk == d) }
fn disk_of(b: usize) -> Option<usize> { BLKS.lock().get(b).map(|x| x.disk) }
/// Is there a device of this number, with or without something below?
pub fn there(b: usize) -> bool { LOOPS.lock().iter().any(|l| l.blk == b && !l.gone) }

/// What is below `b`, where it begins there, and its size, in bytes.
fn place(b: usize) -> Option<(Arc<Below>, u64, u64)> {
    let (d, start, count) = { let l = BLKS.lock(); let x = l.get(b)?; (x.disk, x.start, x.count) };
    let f = LOOPS.lock().iter().find(|l| l.disk == d)?.below.clone()?;
    let ss = f.ss as u64;
    Some((f, start * ss, count * ss))
}

fn size_below(f: &Below) -> u64 {
    let all = match f.blk { Some(b) => super::size(b), None => f.node.size() as u64 };
    let left = all.saturating_sub(f.offset);
    if f.limit != 0 { left.min(f.limit) } else { left }
}

// ------------------------------------------------------------------ data

/// The file at `off`, for itself: several may read at the same time.
fn at(f: &Below, off: u64) -> FileRef {
    let g = file::new_file(FileKind::Node(f.node.clone()), 2, "");
    g.lock().offset = off;
    g
}

pub fn read(b: usize, off: u64, buf: &mut [u8]) -> i64 {
    let Some((f, start, size)) = place(b) else { return ENXIO };
    if off >= size { return 0; }
    let len = (buf.len() as u64).min(size - off) as usize;
    let from = f.offset + start + off;
    if let Some(d) = f.blk { return super::read(d, from, &mut buf[..len]); }
    let g = at(&f, from);
    let mut done = 0;
    while done < len {
        match file::read(&g, &mut buf[done..len]) {
            file::Io::Done(n) if n > 0 => done += n as usize,
            // (the file has become shorter: zeros)
            file::Io::Done(0) => { buf[done..len].fill(0); break; }
            _ => return -5,
        }
    }
    len as i64
}

pub fn write(b: usize, off: u64, data: &[u8]) -> i64 {
    let Some((f, start, size)) = place(b) else { return ENXIO };
    if f.flags & RO != 0 { return EPERM; }
    if off >= size { return -28; }
    let len = (data.len() as u64).min(size - off) as usize;
    let from = f.offset + start + off;
    if let Some(d) = f.blk { return super::write(d, from, &data[..len]); }
    let g = at(&f, from);
    let mut done = 0;
    while done < len {
        match file::write(&g, &data[done..len]) { file::Io::Done(n) if n > 0 => done += n as usize, _ => return -5 }
    }
    len as i64
}

/// Can the file below have holes?
pub fn discards(b: usize) -> bool { place(b).is_some_and(|(f, _, _)| f.flags & RO == 0 && match f.blk { Some(d) => super::discard_max(d) != 0, None => crate::syscall::fs::holey(&f.node) }) }
pub fn discard(b: usize, off: u64, len: u64) -> i64 {
    let Some((f, start, _)) = place(b) else { return ENXIO };
    let from = f.offset + start + off;
    match f.blk { Some(d) => super::discard(d, from, len), None => crate::syscall::fs::punch(&f.node, from, len) }
}

pub fn flush(b: usize) -> bool {
    let Some((f, _, _)) = place(b) else { return true };
    if f.flags & RO != 0 { return true; }
    match f.blk { Some(d) => super::flush(d), None => crate::fs::diskroot::sync_node(&f.node) == 0 }
}
pub fn read_only(b: usize) -> bool { place(b).is_some_and(|(f, _, _)| f.flags & RO != 0) }

// ------------------------------------------------------------------ who uses it

/// An open file of it more, or one less.
pub fn opened(b: usize) { if let Some(l) = LOOPS.lock().iter_mut().find(|l| l.blk == b) { l.openers += 1; } }
pub fn closed(b: usize) {
    let last = { let mut g = LOOPS.lock(); let Some(l) = g.iter_mut().find(|l| l.blk == b) else { return }; l.openers = l.openers.saturating_sub(1); l.openers == 0 };
    if last { idle(b); }
}
/// Nobody has it open, or a file system on it is no longer mounted: with
/// "autoclear" it lets go of the file.
pub fn idle(b: usize) {
    if !USED.load(Ordering::Relaxed) { return; }
    let d = BLKS.lock().get(b).map(|x| x.disk);
    let whole = LOOPS.lock().iter().find(|l| Some(l.disk) == d && l.openers == 0 && l.below.as_ref().is_some_and(|f| f.flags & AUTOCLEAR != 0)).map(|l| l.blk);
    let Some(w) = whole else { return };
    if !super::claimed(w) { detach(w); }
}

fn attach(b: usize, f: Below) -> i64 {
    let n = size_below(&f) / f.ss as u64;
    let (ss, scan) = (f.ss, f.flags & PARTSCAN != 0);
    { let mut g = LOOPS.lock(); let Some(l) = g.iter_mut().find(|l| l.blk == b) else { return ENXIO }; if l.below.is_some() { return EBUSY; } l.below = Some(Arc::new(f)); }
    USED.store(true, Ordering::Relaxed);
    super::resize(b, n, ss);
    super::show(b);
    if scan { super::rescan(b); }
    0
}

fn detach(b: usize) {
    let (old, d) = { let mut g = LOOPS.lock(); let Some(l) = g.iter_mut().find(|l| l.blk == b) else { return }; (l.below.take(), l.disk) };
    super::set_partitions(d, Vec::new(), true);
    super::resize(b, 0, 512);
    let any = LOOPS.lock().iter().any(|l| l.below.is_some());
    USED.store(any, Ordering::Relaxed);
    super::show(b);
    drop(old); // (may close the file: nothing is locked)
}

// ------------------------------------------------------------------ ioctls

/// The file of descriptor `fd` as something to put below `b`.
fn below(b: usize, fd: u64, dev: &FileRef) -> Result<Below, i64> {
    let file = get_fd(fd).map_err(|_| EBADF)?;
    if !file::may(&file, false) { return Err(EBADF); }
    let node = file::node_of(&file).ok_or(EINVAL)?;
    let blk = match &node.inner.lock().kind { Kind::File(_) | Kind::Shm(_) => None, Kind::Dev(Device::Blk(x)) => Some(*x as usize), _ => return Err(EINVAL) };
    // (never on itself)
    let mut x = blk;
    for _ in 0..MOST { match x { Some(y) if y == b || disk_of(y) == disk_of(b) => return Err(EBADF), Some(y) => x = place(y).and_then(|p| p.0.blk), None => break } }
    let ro = !file::may(&file, true) || !file::may(dev, true) || blk.is_some_and(super::read_only);
    let mut name = [0u8; 64];
    let path = file.lock().path.clone();
    let n = path.len().min(63);
    name[..n].copy_from_slice(&path.as_bytes()[..n]);
    let ss = blk.and_then(super::info).map_or(512, |i| i.ss);
    Ok(Below { file, node, blk, offset: 0, limit: 0, flags: if ro { RO } else { 0 }, ss, name, crypt: [0; 64], init: [0; 2] })
}

fn w64(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }
fn w32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }

/// Take over a struct loop_info64.
fn status(f: &mut Below, i: &[u8], configure: bool) -> i64 {
    let (offset, limit, crypt, keys, flags) = (w64(i, 24), w64(i, 32), w32(i, 44), w32(i, 48), w32(i, 52));
    if keys > 32 || crypt != 0 || offset > i64::MAX as u64 || limit > i64::MAX as u64 { return EINVAL; }
    f.offset = offset; f.limit = limit;
    // what may be set, and what may be taken back
    let (set, clear) = if configure { (RO | AUTOCLEAR | PARTSCAN | DIRECT, 0) } else { (AUTOCLEAR | PARTSCAN, AUTOCLEAR) };
    f.flags = f.flags & !clear | flags & set;
    if i[56] != 0 || !configure { f.name.copy_from_slice(&i[56..120]); f.name[63] = 0; }
    f.crypt.copy_from_slice(&i[120..184]); f.crypt[63] = 0;
    f.init = [w64(i, 216), w64(i, 224)];
    0
}

fn tell(n: u32, f: &Below) -> [u8; 232] {
    let s = crate::syscall::fs::numbers(&f.node);
    let mut o = [0u8; 232];
    for (k, v) in [s.0, s.1, s.2, f.offset, f.limit].into_iter().enumerate() { o[k * 8..k * 8 + 8].copy_from_slice(&v.to_le_bytes()); }
    for (k, v) in [n, 0, 0, f.flags].into_iter().enumerate() { o[40 + k * 4..44 + k * 4].copy_from_slice(&v.to_le_bytes()); }
    o[56..120].copy_from_slice(&f.name); o[120..184].copy_from_slice(&f.crypt);
    o[216..224].copy_from_slice(&f.init[0].to_le_bytes()); o[224..232].copy_from_slice(&f.init[1].to_le_bytes());
    o
}

/// Change what is said about the file below; what was written goes to it first.
fn change(b: usize, f: impl FnOnce(&mut Below) -> i64) -> i64 {
    super::flush(b);
    let Some((mut x, d)) = LOOPS.lock().iter().find(|l| l.blk == b).and_then(|l| l.below.as_deref().cloned().map(|x| (x, l.disk))) else { return ENXIO };
    let scan = x.flags & PARTSCAN;
    let r = f(&mut x);
    if r != 0 { return r; }
    let (n, ss, now) = (size_below(&x) / x.ss as u64, x.ss, x.flags & PARTSCAN);
    if let Some(l) = LOOPS.lock().iter_mut().find(|l| l.blk == b) { l.below = Some(Arc::new(x)); }
    super::resize(b, n, ss);
    super::show(b);
    if now != 0 && scan == 0 { super::read_partitions(d, false); }
    0
}

/// `dev`: the open file of the device. None: not one of these requests.
pub fn ioctl(b: usize, dev: &FileRef, req: u32, arg: u64) -> Option<i64> {
    if req >> 8 != 0x4C { return None; }
    let (n, d, openers) = { let g = LOOPS.lock(); let Some(l) = g.iter().find(|l| l.blk == b) else { return Some(ENOTTY) }; (l.n, l.disk, l.openers) };
    let now = || place(b).map(|p| p.0);
    let _ = d;
    let block = |s: u64| s == 0 || matches!(s, 512 | 1024 | 2048 | 4096);
    Some(match req {
        0x4C00 => if now().is_some() { EBUSY } else { match below(b, arg, dev) { Ok(f) => attach(b, f), Err(e) => e } }, // LOOP_SET_FD
        0x4C0A => { // LOOP_CONFIGURE { fd, block size, loop_info64, reserved[8] }
            let c = match uslice(arg, 304) { Ok(s) => s.to_vec(), Err(e) => return Some(e) };
            if now().is_some() { return Some(EBUSY); }
            let mut f = match below(b, w32(&c, 0) as u64, dev) { Ok(f) => f, Err(e) => return Some(e) };
            if !block(w32(&c, 4) as u64) || w32(&c, 8 + 52) & !(RO | AUTOCLEAR | PARTSCAN | DIRECT) != 0 { return Some(EINVAL); }
            if w32(&c, 4) != 0 { f.ss = w32(&c, 4) as usize; }
            let r = status(&mut f, &c[8..240], true);
            if r != 0 { r } else { attach(b, f) }
        }
        0x4C01 => { // LOOP_CLR_FD: at once, or when the others have closed it
            if now().is_none() { return Some(ENXIO); }
            if openers > 1 || super::claimed(b) { change(b, |f| { f.flags |= AUTOCLEAR; 0 }) } else { super::flush(b); detach(b); 0 }
        }
        0x4C04 => match uslice(arg, 232) { Ok(i) => { let i = i.to_vec(); change(b, |f| status(f, &i, false)) } Err(e) => e }, // LOOP_SET_STATUS64
        0x4C05 => match now() { Some(f) => match put_bytes(arg, &tell(n, &f)) { Ok(()) => 0, Err(e) => e }, None => ENXIO }, // LOOP_GET_STATUS64
        0x4C02 => match uslice(arg, 168) { // LOOP_SET_STATUS, with the numbers of old
            Ok(i) => {
                let mut o = [0u8; 232];
                o[24..28].copy_from_slice(&i[32..36]);
                for (to, from, len) in [(44, 36, 4), (48, 40, 4), (52, 44, 4), (56, 48, 64), (184, 112, 32), (216, 144, 16)] { o[to..to + len].copy_from_slice(&i[from..from + len]); }
                change(b, |f| status(f, &o, false))
            }
            Err(e) => e,
        },
        0x4C03 => match now() { // LOOP_GET_STATUS
            Some(f) => {
                let i = tell(n, &f);
                if f.offset > i32::MAX as u64 { return Some(-75); }
                let mut o = [0u8; 168];
                for (to, from, len) in [(0, 40, 4), (8, 0, 8), (16, 8, 8), (24, 16, 8), (32, 24, 4), (36, 44, 4), (40, 48, 4), (44, 52, 4), (48, 56, 64), (144, 216, 16)] { o[to..to + len].copy_from_slice(&i[from..from + len]); }
                match put_bytes(arg, &o) { Ok(()) => 0, Err(e) => e }
            }
            None => ENXIO,
        },
        0x4C06 => { // LOOP_CHANGE_FD: another file of the same size, below one that is only read
            let Some(old) = now() else { return Some(ENXIO) };
            if old.flags & RO == 0 { return Some(EINVAL); }
            match below(b, arg, dev) {
                Ok(f) => { let f = Below { offset: old.offset, limit: old.limit, flags: old.flags, ss: old.ss, ..f }; if size_below(&f) != size_below(&old) { EINVAL } else { change(b, |x| { *x = f; 0 }) } }
                Err(e) => e,
            }
        }
        0x4C07 => change(b, |_| 0), // LOOP_SET_CAPACITY: the file has another size
        0x4C08 => change(b, |f| { f.flags = f.flags & !DIRECT | if arg != 0 { DIRECT } else { 0 }; 0 }), // LOOP_SET_DIRECT_IO
        0x4C09 => if !block(arg) || arg == 0 { if now().is_none() { ENXIO } else { EINVAL } } else { change(b, |f| { f.ss = arg as usize; 0 }) }, // LOOP_SET_BLOCK_SIZE
        _ => ENOTTY,
    })
}

/// /dev/loop-control
pub fn control(req: u32, arg: u64) -> i64 {
    match req {
        0x4C80 => if (arg as i32) < 0 { control(0x4C82, 0) } else { add(arg as u32) }, // LOOP_CTL_ADD
        0x4C81 => { // LOOP_CTL_REMOVE
            if (arg as i32) < 0 { return EINVAL; }
            let b = { let mut g = LOOPS.lock(); let Some(l) = g.iter_mut().find(|l| l.n == arg as u32 && !l.gone) else { return ENODEV }; if l.below.is_some() || l.openers > 0 { return EBUSY; } l.gone = true; l.blk };
            super::present(b, false);
            arg as i64
        }
        0x4C82 => { // LOOP_CTL_GET_FREE
            let free = LOOPS.lock().iter().filter(|l| l.below.is_none() && !l.gone).map(|l| l.n).min();
            match free { Some(n) => n as i64, None => { let n = (0..).find(|n| !LOOPS.lock().iter().any(|l| l.n == *n && !l.gone)).unwrap(); add(n) } }
        }
        _ => ENOTTY,
    }
}

/// For /sys/block/loopN/loop: the file, where it begins, how much of it, flags.
pub fn shown(b: usize) -> Option<(String, u64, u64, u32)> {
    let f = LOOPS.lock().iter().find(|l| l.blk == b)?.below.clone()?;
    let path = f.file.lock().path.clone();
    Some((path, f.offset, f.limit, f.flags))
}
