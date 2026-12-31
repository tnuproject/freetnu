//! NTFS 3.x, as Windows makes it: read and written.
//!
//! Everything in NTFS is a file, and a file is a record of the master file
//! table ($MFT) with attributes: names, times, data, an index of names for a
//! directory. What does not fit into the record lies in clusters, and a
//! record that is too small gets others to help (`File`, `load`, `store`).
//!
//! Directories are rewritten whole when they change (`write_dir`), as a
//! balanced tree; the names a file has are written into its record at the
//! same time, and its size and times into the directories (`copies`), where
//! Windows shows them from.
//!
//! Windows writes its changes to a journal ($LogFile) first. It is empty when
//! the disk was put away properly; else the disk is read-only here, as it is
//! when Windows is only asleep on it ("fast startup"). FreeTNU empties the
//! journal and keeps its own in the same place: all changes since the last
//! sync reach the disk, or none. The volume is marked "dirty" meanwhile, so
//! that Windows checks a disk FreeTNU did not finish writing. Windows' first
//! start of the disk overwrites the beginning of the journal, and with that
//! ours no longer counts.
//!
//! Read, not written: compressed files (they become plain ones when they
//! change). Not read: encrypted files, and the ones of "CompactOS".
//! Streams are extended attributes (`user.NAME`). Owners and permissions are
//! those of the mount; a new file has the security descriptor of the
//! directory it is made in.
use super::diskfs::{DiskFs, Space, R};
use super::ext2::{Meta, FT_DIR, FT_REG, FT_SYMLINK, S_IFDIR, S_IFLNK, S_IFMT, S_IFREG};
use super::vfs::Times;
use crate::drivers::block;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

const STANDARD: u32 = 0x10; const LIST: u32 = 0x20; const NAME: u32 = 0x30; const OBJECT_ID: u32 = 0x40; const SECURITY: u32 = 0x50;
const VOLUME_NAME: u32 = 0x60; const VOLUME_INFO: u32 = 0x70; const DATA: u32 = 0x80; const INDEX_ROOT: u32 = 0x90; const INDEX: u32 = 0xA0;
const BITMAP: u32 = 0xB0; const REPARSE: u32 = 0xC0;
const COMPRESSED: u16 = 1; const ENCRYPTED: u16 = 0x4000; const SPARSE: u16 = 0x8000;
// file attributes
const A_READONLY: u32 = 1; const A_ARCHIVE: u32 = 0x20; const A_SPARSE: u32 = 0x200; const A_REPARSE: u32 = 0x400; const A_COMPRESSED: u32 = 0x800;
const A_DIR: u32 = 0x1000_0000;
const TAG_LINK: u32 = 0xA000_000C; const TAG_MOUNT: u32 = 0xA000_0003; const TAG_WSL: u32 = 0xA000_001D;
const ROOT: u32 = 5; const VOLUME: u32 = 3; const EXTEND: u32 = 11;
/// The first record that is not the file system's own.
const FIRST: u32 = 24;
const HOLE: u64 = u64::MAX;
const I30: [u16; 4] = [0x24, 0x49, 0x33, 0x30];
/// Attributes of a record begin here: after the header and three check words
/// (more for larger records).
const HEAD: usize = 0x30;
const FULL: &str = "no space left on the filesystem";
/// Seconds from 1601 to 1970.
const EPOCH: u64 = 11_644_473_600;

fn le16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }
fn le32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
fn le64(b: &[u8], o: usize) -> u64 { le32(b, o) as u64 | (le32(b, o + 4) as u64) << 32 }
fn put16(b: &mut [u8], o: usize, v: u16) { b[o..o + 2].copy_from_slice(&v.to_le_bytes()) }
fn put32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()) }
fn put64(b: &mut [u8], o: usize, v: u64) { b[o..o + 8].copy_from_slice(&v.to_le_bytes()) }
fn up8(n: usize) -> usize { (n + 7) & !7 }
fn utf16(b: &[u8]) -> Vec<u16> { b.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).collect() }
fn bytes16(s: &[u16]) -> Vec<u8> { s.iter().flat_map(|c| c.to_le_bytes()).collect() }
fn text(s: &[u16]) -> String { char::decode_utf16(s.iter().copied()).map(|c| c.unwrap_or('\u{FFFD}')).collect() }
/// Windows' clock: tenths of microseconds since 1601.
fn nt_time(secs: u64) -> u64 { (secs + EPOCH) * 10_000_000 }
fn unix_time(t: u64) -> i64 { (t as i64 - EPOCH as i64 * 10_000_000).saturating_mul(100) }
fn nt_ns(t: i64) -> u64 { (t.div_euclid(100) + EPOCH as i64 * 10_000_000).max(0) as u64 }

/// A piece of what lies in clusters: `len` clusters from `lcn` on (HOLE: zeros).
#[derive(Clone, Copy, PartialEq, Debug)]
struct Run { vcn: u64, lcn: u64, len: u64 }

#[derive(Clone)]
enum Body {
    /// in the record
    In(Vec<u8>),
    /// in clusters; what is behind `init` counts as zeros
    Out { runs: Vec<Run>, size: u64, init: u64, unit: u8 },
}

#[derive(Clone)]
struct Attr { typ: u32, name: Vec<u16>, flags: u16, indexed: bool, body: Body }

impl Attr {
    fn new(typ: u32, name: &[u16], v: Vec<u8>) -> Attr { Attr { typ, name: name.to_vec(), flags: 0, indexed: typ == NAME, body: Body::In(v) } }
    fn size(&self) -> u64 { match &self.body { Body::In(v) => v.len() as u64, Body::Out { size, .. } => *size } }
    fn value(&self) -> &[u8] { match &self.body { Body::In(v) => v, _ => &[] } }
    fn runs(&self) -> &[Run] { match &self.body { Body::Out { runs, .. } => runs, _ => &[] } }
}

/// A file: all its attributes, wherever they are.
#[derive(Clone)]
struct File {
    seq: u16,
    /// 1 in use, 2 directory, 8 index of another kind
    flags: u16,
    lsn: u64,
    attrs: Vec<Attr>,
    /// records that help
    more: Vec<u32>,
    /// clusters of the list of attributes
    list: Vec<Run>,
}

impl File {
    fn find(&self, typ: u32, name: &[u16]) -> Option<usize> { self.attrs.iter().position(|a| a.typ == typ && a.name == name) }
    fn get(&self, typ: u32, name: &[u16]) -> Option<&Attr> { self.find(typ, name).map(|i| &self.attrs[i]) }
    fn std(&self) -> &[u8] { self.get(STANDARD, &[]).map_or(&[], |a| a.value()) }
    fn std_mut(&mut self) -> Option<&mut Vec<u8>> { let i = self.find(STANDARD, &[])?; match &mut self.attrs[i].body { Body::In(v) if v.len() >= 48 => Some(v), _ => None } }
    fn is_dir(&self) -> bool { self.flags & 2 != 0 }
    fn tag(&self) -> u32 { self.get(REPARSE, &[]).map_or(0, |a| le32(a.value(), 0)) }
    fn mark(&mut self, set: u32, clear: u32) { if let Some(s) = self.std_mut() { let v = (le32(s, 32) | set) & !clear; put32(s, 32, v); } }
    /// Names other than the short ones that Windows gives for DOS.
    fn names(&self) -> usize { self.attrs.iter().filter(|a| a.typ == NAME && a.value().get(65) != Some(&2)).count() }
}

/// An entry of an index: as it is in a node, without what is below it.
#[derive(Clone)]
struct Entry { raw: Vec<u8> }

impl Entry {
    fn child(&self) -> u64 { le64(&self.raw, 0) }
    fn ino(&self) -> u32 { self.child() as u32 }
    fn key(&self) -> &[u8] { let n = le16(&self.raw, 10) as usize; self.raw.get(16..16 + n).unwrap_or(&[]) }
    fn name(&self) -> Vec<u16> { name_of(self.key()) }
    fn space(&self) -> u8 { self.key().get(65).copied().unwrap_or(0) }
    fn new(child: u64, key: &[u8]) -> Entry {
        let mut raw = vec![0u8; up8(16 + key.len())];
        put64(&mut raw, 0, child);
        let n = raw.len() as u16;
        put16(&mut raw, 8, n);
        put16(&mut raw, 10, key.len() as u16);
        raw[16..16 + key.len()].copy_from_slice(key);
        Entry { raw }
    }
}

/// The name in a $FILE_NAME.
fn name_of(k: &[u8]) -> Vec<u16> { let n = k.get(64).copied().unwrap_or(0) as usize; utf16(k.get(66..66 + n * 2).unwrap_or(&[])) }

#[derive(Clone, Copy)]
pub struct Owner { pub uid: u32, pub gid: u32, pub fmask: u32, pub dmask: u32 }

pub struct Ntfs {
    dev: usize,
    /// bytes in a cluster, a record, an index block
    cs: u64,
    rs: usize,
    clusters: u64,
    ro: bool,
    own: Owner,
    label: String,
    serial: u64,
    upcase: Vec<u16>,
    /// $MFT and the clusters of $Bitmap, $MFTMirr and $LogFile
    mft: File,
    bitmap: Vec<Run>,
    mirror: Vec<Run>,
    log: Vec<Run>,
    log_size: u64,
    /// Metadata as it will be on the disk, in blocks of `bs`.
    bs: usize,
    cache: BTreeMap<u64, Box<[u8]>>,
    dirty: BTreeSet<u64>,
    /// Clusters that are free after the next commit.
    frees: Vec<(u64, u64)>,
    free: Option<u64>,
    free_recs: Option<u64>,
    next: u64,
    next_rec: u32,
    /// no large piece was found since the last commit
    pieces: bool,
    /// Files whose size and times the directories have to be told.
    copies: BTreeSet<u32>,
    /// $Extend\$Reparse and $Extend\$ObjId, once looked up
    extend: Option<(u32, u32)>,
    /// The last unit of a compressed file.
    unit: Option<(u32, u64, Vec<u8>)>,
    log_ready: bool,
}

/// Is there one on the disk?
pub fn probe(head: &[u8]) -> bool { head.len() >= 512 && &head[3..11] == b"NTFS    " }

/// Undo the check words of a record: the last two bytes of each sector.
fn unfix(b: &mut [u8]) -> R<()> {
    let (o, n) = (le16(b, 4) as usize, le16(b, 6) as usize);
    if n == 0 || o + n * 2 > 512 || (n - 1) * 512 > b.len() { return Err("a damaged record"); }
    let w = [b[o], b[o + 1]];
    for i in 1..n {
        let e = i * 512 - 2;
        if b[e..e + 2] != w { return Err("a record that was not written whole"); }
        let v = [b[o + i * 2], b[o + i * 2 + 1]];
        b[e..e + 2].copy_from_slice(&v);
    }
    Ok(())
}

fn fix(b: &mut [u8]) {
    let (o, n) = (le16(b, 4) as usize, le16(b, 6) as usize);
    let mut w = le16(b, o).wrapping_add(1);
    if w == 0 || w == 0xFFFF { w = 1; }
    put16(b, o, w);
    for i in 1..n {
        let e = i * 512 - 2;
        let v = [b[e], b[e + 1]];
        b[o + i * 2..o + i * 2 + 2].copy_from_slice(&v);
        put16(b, e, w);
    }
}

/// Where clusters are, as NTFS packs it.
fn unpack(b: &[u8], mut vcn: u64, out: &mut Vec<Run>) -> R<()> {
    let (mut o, mut lcn) = (0usize, 0i64);
    while o < b.len() && b[o] != 0 {
        let (l, p) = ((b[o] & 15) as usize, (b[o] >> 4) as usize);
        if l == 0 || l > 8 || p > 8 || o + 1 + l + p > b.len() { return Err("a damaged list of clusters"); }
        let num = |x: &[u8], signed: bool| { let mut v = if signed && x.last().is_some_and(|c| c & 0x80 != 0) { -1i64 } else { 0 }; for c in x.iter().rev() { v = v << 8 | *c as i64; } v };
        let len = num(&b[o + 1..o + 1 + l], false) as u64;
        if len == 0 || len >> 40 != 0 { return Err("a damaged list of clusters"); }
        let at = if p == 0 { HOLE } else { lcn = lcn.wrapping_add(num(&b[o + 1 + l..o + 1 + l + p], true)); if lcn < 0 { return Err("a damaged list of clusters"); } lcn as u64 };
        push_run(out, Run { vcn, lcn: at, len });
        vcn += len;
        o += 1 + l + p;
    }
    Ok(())
}

fn push_run(out: &mut Vec<Run>, r: Run) {
    if r.len == 0 { return; }
    if let Some(l) = out.last_mut() {
        if l.vcn + l.len == r.vcn && (l.lcn == HOLE && r.lcn == HOLE || l.lcn != HOLE && r.lcn != HOLE && l.lcn + l.len == r.lcn) { l.len += r.len; return; }
    }
    out.push(r);
}

/// ... packed again, up to `room` bytes. Returns how many runs went in.
fn pack(runs: &[Run], room: usize) -> (Vec<u8>, usize) {
    let mut out = Vec::new();
    let mut lcn = 0i64;
    let small = |v: i64| { let mut n = 1; while n < 8 && (v >> (n * 8 - 1) != 0 && v >> (n * 8 - 1) != -1) { n += 1; } n };
    for (i, r) in runs.iter().enumerate() {
        let l = small(r.len as i64);
        let d = if r.lcn == HOLE { 0 } else { r.lcn as i64 - lcn };
        let p = if r.lcn == HOLE { 0 } else { small(d) };
        if out.len() + 1 + l + p + 1 > room { out.push(0); return (out, i); }
        out.push((p << 4 | l) as u8);
        out.extend_from_slice(&r.len.to_le_bytes()[..l]);
        out.extend_from_slice(&d.to_le_bytes()[..p]);
        if r.lcn != HOLE { lcn = r.lcn as i64; }
    }
    out.push(0);
    (out, runs.len())
}

fn end_of(runs: &[Run]) -> u64 { runs.last().map_or(0, |r| r.vcn + r.len) }
fn run_at(runs: &[Run], vcn: u64) -> Option<Run> {
    let i = runs.partition_point(|r| r.vcn + r.len <= vcn);
    let r = runs.get(i)?;
    if r.vcn > vcn { return None; }
    let d = vcn - r.vcn;
    Some(Run { vcn, lcn: if r.lcn == HOLE { HOLE } else { r.lcn + d }, len: r.len - d })
}

/// Windows' LZNT1: pieces of 4 KiB, each packed or not.
fn lznt1(src: &[u8], dst: &mut [u8]) {
    let (mut s, mut base) = (0usize, 0usize);
    while s + 2 <= src.len() && base < dst.len() {
        let h = le16(src, s) as usize;
        if h == 0 { break; }
        s += 2;
        let end = (s + (h & 0xFFF) + 1).min(src.len());
        let stop = (base + 4096).min(dst.len());
        if h & 0x8000 == 0 {
            let n = (end - s).min(stop - base);
            dst[base..base + n].copy_from_slice(&src[s..s + n]);
        } else {
            let mut d = base;
            let mut p = s;
            while p < end && d < stop {
                let f = src[p];
                p += 1;
                for b in 0..8 {
                    if p >= end || d >= stop { break; }
                    if f >> b & 1 == 0 { dst[d] = src[p]; d += 1; p += 1; continue; }
                    if p + 2 > end { break; }
                    let t = le16(src, p) as usize;
                    p += 2;
                    // how far back, and how many: the further on, the more bits for the first
                    let mut bits = 4;
                    while d - base > 1 << bits { bits += 1; }
                    let (back, len) = ((t >> (16 - bits)) + 1, (t & ((1 << (16 - bits)) - 1)) + 3);
                    if back > d - base { return; }
                    for _ in 0..len { if d >= stop { break; } dst[d] = dst[d - back]; d += 1; }
                }
            }
        }
        s = end;
        base += 4096;
    }
}

impl Ntfs {
    // ------------------------------------------------------------ mount

    pub fn mount(dev: usize, own: Owner) -> R<Ntfs> {
        let mut b = vec![0u8; 512];
        if block::read(dev, 0, &mut b) != 512 { return Err("cannot read the boot sector"); }
        if !probe(&b) { return Err("not an NTFS file system"); }
        let bps = le16(&b, 11) as u64;
        let spc = if b[13] > 0x80 { 1u64 << (256 - b[13] as u32).min(31) } else { b[13] as u64 };
        let cs = bps * spc;
        if !(256..=4096).contains(&bps) || !cs.is_power_of_two() || !(512..=2 << 20).contains(&cs) { return Err("a damaged boot sector"); }
        let size = |v: u8| if (v as i8) < 0 { 1u64 << (-(v as i8) as u32).min(31) } else { v as u64 * cs };
        let rs = size(b[0x40]) as usize;
        if !(512..=4096).contains(&rs) || !rs.is_power_of_two() { return Err("a damaged boot sector"); }
        let clusters = le64(&b, 0x28) / spc;
        if clusters * cs > block::size(dev) { return Err("it is larger than the disk"); }
        let empty = File { seq: 0, flags: 0, lsn: 0, attrs: Vec::new(), more: Vec::new(), list: Vec::new() };
        let mut fs = Ntfs { dev, cs, rs, clusters, ro: true, own, label: String::new(), serial: le64(&b, 0x48), upcase: Vec::new(), mft: empty.clone(),
            bitmap: Vec::new(), mirror: Vec::new(), log: Vec::new(), log_size: 0, bs: cs.min(4096) as usize, cache: BTreeMap::new(), dirty: BTreeSet::new(),
            frees: Vec::new(), free: None, free_recs: None, next: 0, next_rec: FIRST, pieces: false, copies: BTreeSet::new(), extend: None, unit: None, log_ready: false };
        // the table is a file in itself: its first piece finds the others
        let lcn = le64(&b, 0x30);
        fs.mft.attrs.push(Attr { typ: DATA, name: Vec::new(), flags: 0, indexed: false, body: Body::Out { runs: vec![Run { vcn: 0, lcn, len: (16 * rs as u64).div_ceil(cs) }], size: 16 * rs as u64, init: 16 * rs as u64, unit: 0 } });
        fs.mirror = vec![Run { vcn: 0, lcn: le64(&b, 0x38), len: (4 * rs as u64).div_ceil(cs) }];
        fs.heal()?;
        let rec = fs.record(0)?;
        let mut first = empty;
        fs.parse(&rec, 0, &mut first)?;
        if let Some(i) = first.find(DATA, &[]) { if !first.attrs[i].runs().is_empty() { fs.mft = first; } }
        fs.mft = fs.load(0)?;
        if fs.mft.get(DATA, &[]).map_or(0, |a| a.runs().len()) == 0 { return Err("no file table"); }
        if fs.replay()? { fs.cache.clear(); fs.mft = fs.load(0)?; }
        let vol = fs.load(VOLUME)?;
        let info = vol.get(VOLUME_INFO, &[]).map(|a| a.value().to_vec()).unwrap_or_default();
        if let Some(n) = vol.get(VOLUME_NAME, &[]) { fs.label = text(&utf16(n.value())); }
        fs.bitmap = fs.load(6)?.get(DATA, &[]).map(|a| a.runs().to_vec()).unwrap_or_default();
        fs.mirror = fs.load(1)?.get(DATA, &[]).map(|a| a.runs().to_vec()).unwrap_or_default();
        let log = fs.load(2)?;
        if let Some(a) = log.get(DATA, &[]) { (fs.log, fs.log_size) = (a.runs().to_vec(), a.size()); }
        let up = fs.load(10)?;
        let mut raw = vec![0u8; 131_072];
        if let Some(a) = up.get(DATA, &[]) { if a.size() == 131_072 { fs.read_attr(10, a, 0, &mut raw)?; fs.upcase = utf16(&raw); } }
        if fs.upcase.len() != 65536 { return Err("no table of capital letters"); }
        // what speaks against writing
        let why = if block::read_only(dev) { Some("") }
            else if info.get(8) != Some(&3) { Some("written by an old version of Windows") }
            else if le16(&info, 10) & 1 != 0 { Some("not put away properly: let Windows check it (chkdsk)") }
            else if !fs.log_clean()? { Some("Windows has not finished with it: shut it down there (without \"fast startup\")") }
            else if fs.asleep()? { Some("Windows sleeps on it") }
            else if fs.mft.get(BITMAP, &[]).is_none_or(|a| a.runs().is_empty()) || fs.bitmap.is_empty() { Some("damaged") }
            else { None };
        if let Some(w) = why { if !w.is_empty() { crate::klog!("ntfs: {}: read-only: {}", block::name(dev), w); } }
        fs.ro = why.is_some();
        fs.next = fs.mft.get(DATA, &[]).map_or(0, |a| end_of(a.runs())).max(lcn) + clusters / 16;
        Ok(fs)
    }

    /// The first four records have a copy. They are written one after the
    /// other, so that one of them is always whole.
    fn heal(&mut self) -> R<()> {
        let (main, copy) = (self.mft_runs().to_vec(), self.mirror.clone());
        for n in 0..4 {
            let at = n * self.rs as u64;
            let (mut a, mut b) = (vec![0u8; self.rs], vec![0u8; self.rs]);
            self.meta_read(&main, at, &mut a)?;
            if self.meta_read(&copy, at, &mut b).is_err() { return Ok(()); }
            let whole = |r: &[u8]| &r[..4] == b"FILE" && unfix(&mut r.to_vec()).is_ok();
            if whole(&a) || !whole(&b) { continue; }
            crate::klog!("ntfs: {}: record {} from its copy", block::name(self.dev), n);
            self.meta_write(&main, at, &b)?;
        }
        if !block::read_only(self.dev) && !self.dirty.is_empty() {
            for x in core::mem::take(&mut self.dirty) { self.wr(x * self.bs as u64, &self.cache[&x])?; }
            self.flush()?;
        }
        self.dirty.clear();
        Ok(())
    }

    /// Did Windows finish with its journal?
    fn log_clean(&mut self) -> R<bool> {
        if self.log_size < 1 << 16 || self.log.iter().any(|r| r.lcn == HOLE) { return Ok(false); }
        let mut b = vec![0u8; 8192];
        self.read_runs(&self.log.clone(), 0, &mut b)?;
        if b.iter().all(|x| *x == 0xFF) { return Ok(true); }
        let mut best = None;
        for at in [0, 4096] {
            let p = &b[at..at + 4096];
            if &p[..4] != b"RSTR" { continue; }
            let a = le16(p, 0x18) as usize;
            if a + 48 > 4096 { continue; }
            let (lsn, using, flags) = (le64(p, a), le16(p, a + 12), le16(p, a + 14));
            if best.is_none_or(|(l, _)| lsn > l) { best = Some((lsn, using == 0xFFFF || flags & 2 != 0)); }
        }
        Ok(best.is_some_and(|x| x.1))
    }

    fn asleep(&mut self) -> R<bool> {
        let Some(e) = self.lookup(ROOT, "hiberfil.sys")? else { return Ok(false) };
        let f = self.load(e.ino())?;
        let Some(a) = f.get(DATA, &[]) else { return Ok(false) };
        if a.size() < 4096 { return Ok(false); }
        let mut b = vec![0u8; self.bs];
        self.read_attr(e.ino(), a, 0, &mut b)?;
        Ok(matches!(&b[..4], b"hibr" | b"HIBR"))
    }

    // ------------------------------------------------------------ blocks

    fn rd(&self, off: u64, buf: &mut [u8]) -> R<()> { if off + buf.len() as u64 <= self.clusters * self.cs && block::read(self.dev, off, buf) == buf.len() as i64 { Ok(()) } else { Err("read error") } }
    fn wr(&self, off: u64, buf: &[u8]) -> R<()> { if off + buf.len() as u64 <= self.clusters * self.cs && block::write(self.dev, off, buf) == buf.len() as i64 { Ok(()) } else { Err("write error") } }
    fn flush(&self) -> R<()> { if block::flush(self.dev) { Ok(()) } else { Err("write error (flush)") } }

    fn blk(&mut self, b: u64) -> R<&mut Box<[u8]>> {
        if !self.cache.contains_key(&b) {
            let mut d = vec![0u8; self.bs].into_boxed_slice();
            self.rd(b * self.bs as u64, &mut d)?;
            self.cache.insert(b, d);
        }
        Ok(self.cache.get_mut(&b).unwrap())
    }

    /// The byte of the disk where byte `off` of a file is, and how many follow.
    fn place(&self, runs: &[Run], off: u64) -> R<(u64, u64)> {
        let r = run_at(runs, off / self.cs).ok_or("outside of the file")?;
        if r.lcn == HOLE || r.lcn >= self.clusters { return Err("outside of the disk"); }
        let d = off % self.cs;
        Ok((r.lcn * self.cs + d, r.len * self.cs - d))
    }

    /// Metadata in clusters, read and written through the cache.
    fn meta_read(&mut self, runs: &[Run], off: u64, buf: &mut [u8]) -> R<()> {
        let mut n = 0;
        while n < buf.len() {
            let (at, left) = self.place(runs, off + n as u64)?;
            let o = (at % self.bs as u64) as usize;
            let k = (self.bs - o).min(buf.len() - n).min(left as usize);
            let b = at / self.bs as u64;
            buf[n..n + k].copy_from_slice(&self.blk(b)?[o..o + k]);
            n += k;
        }
        Ok(())
    }

    fn meta_write(&mut self, runs: &[Run], off: u64, buf: &[u8]) -> R<()> {
        let mut n = 0;
        while n < buf.len() {
            let (at, left) = self.place(runs, off + n as u64)?;
            let o = (at % self.bs as u64) as usize;
            let k = (self.bs - o).min(buf.len() - n).min(left as usize);
            let b = at / self.bs as u64;
            if k == self.bs { self.cache.insert(b, buf[n..n + k].into()); self.dirty.insert(b); }
            else if self.blk(b)?[o..o + k] != buf[n..n + k] { self.blk(b)?[o..o + k].copy_from_slice(&buf[n..n + k]); self.dirty.insert(b); }
            n += k;
        }
        Ok(())
    }

    fn read_runs(&mut self, runs: &[Run], off: u64, buf: &mut [u8]) -> R<()> { self.meta_read(runs, off, buf) }

    /// Data that goes to the disk at once: metadata that was there is history.
    fn write_data(&mut self, at: u64, buf: &[u8]) -> R<()> {
        let (a, b) = (at / self.bs as u64, (at + buf.len() as u64).div_ceil(self.bs as u64));
        if !self.cache.is_empty() {
            let old: Vec<u64> = self.cache.range(a..b).map(|x| *x.0).collect();
            for o in old { self.cache.remove(&o); self.dirty.remove(&o); }
        }
        self.wr(at, buf)
    }

    // ------------------------------------------------------------ records

    fn mft_runs(&self) -> &[Run] { self.mft.get(DATA, &[]).map_or(&[], |a| a.runs()) }
    fn records(&self) -> u64 { self.mft.get(DATA, &[]).map_or(0, |a| a.size()) / self.rs as u64 }

    fn raw_record(&mut self, n: u32) -> R<Vec<u8>> {
        if n as u64 >= self.records() { return Err("no such record"); }
        let mut b = vec![0u8; self.rs];
        let runs = self.mft_runs().to_vec();
        self.meta_read(&runs, n as u64 * self.rs as u64, &mut b)?;
        if &b[..4] != b"FILE" { return Err("a damaged record"); }
        unfix(&mut b)?;
        Ok(b)
    }

    fn record(&mut self, n: u32) -> R<Vec<u8>> {
        let b = self.raw_record(n)?;
        if le16(&b, 0x16) & 1 == 0 { return Err("a record that is not in use"); }
        Ok(b)
    }

    fn put_record(&mut self, n: u32, mut b: Vec<u8>) -> R<()> {
        // (the check word goes on from the old one)
        let runs = self.mft_runs().to_vec();
        let off = n as u64 * self.rs as u64;
        let mut old = vec![0u8; self.rs];
        self.meta_read(&runs, off, &mut old)?;
        if &old[..4] == b"FILE" { let o = le16(&old, 4) as usize; if o + 2 <= 512 { let w = le16(&old, o); let at = le16(&b, 4) as usize; put16(&mut b, at, w); } }
        fix(&mut b);
        self.meta_write(&runs, off, &b)?;
        if off + self.rs as u64 <= (4 * self.rs as u64).max(self.cs) && !self.mirror.is_empty() {
            let m = self.mirror.clone();
            if (off + self.rs as u64).div_ceil(self.cs) <= end_of(&m) { self.meta_write(&m, off, &b)?; }
        }
        Ok(())
    }

    /// Attributes in record `b` (number `n`) are added to `f`.
    fn parse(&mut self, b: &[u8], n: u32, f: &mut File) -> R<()> {
        let mut o = le16(b, 0x14) as usize;
        let end = (le32(b, 0x18) as usize).min(b.len());
        while o + 8 <= end {
            let (typ, len) = (le32(b, o), le32(b, o + 4) as usize);
            if typ == u32::MAX { break; }
            if len < 24 || len % 8 != 0 || o + len > end { return Err("a damaged attribute"); }
            let a = &b[o..o + len];
            let nl = a[9] as usize * 2;
            let no = le16(a, 10) as usize;
            let name = if nl == 0 { Vec::new() } else { utf16(a.get(no..no + nl).ok_or("a damaged attribute")?) };
            let flags = le16(a, 12);
            if a[8] == 0 {
                let (vl, vo) = (le32(a, 16) as usize, le16(a, 20) as usize);
                let v = a.get(vo..vo + vl).ok_or("a damaged attribute")?.to_vec();
                f.attrs.push(Attr { typ, name, flags, indexed: a[22] & 1 != 0, body: Body::In(v) });
            } else {
                if len < 64 { return Err("a damaged attribute"); }
                let low = le64(a, 16);
                let mut got = Vec::new();
                unpack(a.get(le16(a, 32) as usize..).ok_or("a damaged attribute")?, low, &mut got)?;
                if low == 0 {
                    f.attrs.push(Attr { typ, name, flags, indexed: false, body: Body::Out { runs: got, size: le64(a, 48), init: le64(a, 56).min(le64(a, 48)), unit: a[34] } });
                } else {
                    let i = f.find(typ, &name).ok_or("a piece of an attribute without a beginning")?;
                    let Body::Out { runs, .. } = &mut f.attrs[i].body else { return Err("a damaged attribute") };
                    if end_of(runs) != low { return Err("a piece of an attribute is missing"); }
                    for r in got { push_run(runs, r); }
                }
            }
            o += len;
        }
        let _ = n;
        Ok(())
    }

    fn load(&mut self, n: u32) -> R<File> {
        let b = self.record(n)?;
        if le64(&b, 0x20) != 0 { return Err("a record of another file"); }
        let mut f = File { seq: le16(&b, 0x10), flags: le16(&b, 0x16), lsn: le64(&b, 8), attrs: Vec::new(), more: Vec::new(), list: Vec::new() };
        self.parse(&b, n, &mut f)?;
        let Some(i) = f.find(LIST, &[]) else { return Ok(f) };
        let l = f.attrs.remove(i);
        let list = match l.body {
            Body::In(v) => v,
            Body::Out { runs, size, .. } => {
                if size > 1 << 20 { return Err("a damaged list of attributes"); }
                let mut v = vec![0u8; size as usize];
                self.meta_read(&runs, 0, &mut v)?;
                f.list = runs;
                v
            }
        };
        // in the order of the list: the pieces of an attribute follow each other
        let mut want: Vec<(u32, u32, Vec<u16>, u64)> = Vec::new();
        let mut o = 0;
        while o + 26 <= list.len() {
            let len = le16(&list, o + 4) as usize;
            if len < 26 || o + len > list.len() { return Err("a damaged list of attributes"); }
            let (nl, no) = (list[o + 6] as usize * 2, list[o + 7] as usize);
            let r = le64(&list, o + 16) as u32;
            if r != n {
                if !f.more.contains(&r) { f.more.push(r); }
                want.push((r, le32(&list, o), utf16(list.get(o + no..o + no + nl).unwrap_or(&[])), le64(&list, o + 8)));
            }
            o += len;
        }
        let mut parts: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        for r in &f.more { let b = self.record(*r)?; if le64(&b, 0x20) as u32 != n { return Err("a record of another file"); } parts.insert(*r, b); }
        // beginnings first
        want.sort_by_key(|w| (w.3, w.1));
        let mut done: BTreeSet<(u32, usize)> = BTreeSet::new();
        for (r, typ, name, low) in want {
            let b = &parts[&r];
            // (one attribute as a record of its own)
            let mut o = le16(b, 0x14) as usize;
            let mut found = false;
            while o + 24 <= self.rs && le32(b, o) != u32::MAX {
                let len = le32(b, o + 4) as usize;
                if len < 24 || o + len > self.rs { return Err("a damaged attribute"); }
                let a = &b[o..o + len];
                let nm = if a[9] == 0 { Vec::new() } else { let no = le16(a, 10) as usize; utf16(a.get(no..no + a[9] as usize * 2).unwrap_or(&[])) };
                if le32(a, 0) == typ && nm == name && (a[8] == 0 && low == 0 || a[8] != 0 && le64(a, 16) == low) && done.insert((r, o)) {
                    let mut one = vec![0u8; 0x38];
                    put16(&mut one, 0x14, 0x38);
                    put32(&mut one, 0x18, (0x38 + len) as u32);
                    one.extend_from_slice(a);
                    self.parse(&one, r, &mut f)?;
                    found = true;
                    break;
                }
                o += len;
            }
            if !found { return Err("an attribute is missing"); }
        }
        Ok(f)
    }

    /// An attribute as it is in a record; of one in clusters the runs
    /// `part`, beginning at cluster `low`.
    fn encode(&self, a: &Attr, id: u16, part: &[Run], low: u64, room: usize) -> (Vec<u8>, usize) {
        let nl = a.name.len() * 2;
        match &a.body {
            Body::In(v) => {
                let vo = up8(24 + nl);
                let mut b = vec![0u8; up8(vo + v.len())];
                put32(&mut b, 0, a.typ);
                let n = b.len() as u32;
                put32(&mut b, 4, n);
                b[9] = a.name.len() as u8;
                put16(&mut b, 10, 24);
                put16(&mut b, 12, a.flags);
                put16(&mut b, 14, id);
                put32(&mut b, 16, v.len() as u32);
                put16(&mut b, 20, vo as u16);
                b[22] = a.indexed as u8;
                b[24..24 + nl].copy_from_slice(&bytes16(&a.name));
                b[vo..vo + v.len()].copy_from_slice(v);
                (b, 0)
            }
            Body::Out { runs, size, init, unit } => {
                let odd = a.flags & (COMPRESSED | SPARSE) != 0;
                let no = if odd { 72 } else { 64 };
                let ro = up8(no + nl);
                let (p, n) = pack(part, room.saturating_sub(ro + 8));
                let mut b = vec![0u8; up8(ro + p.len())];
                put32(&mut b, 0, a.typ);
                let len = b.len() as u32;
                put32(&mut b, 4, len);
                b[8] = 1;
                b[9] = a.name.len() as u8;
                put16(&mut b, 10, no as u16);
                put16(&mut b, 12, a.flags);
                put16(&mut b, 14, id);
                put64(&mut b, 16, low);
                put64(&mut b, 24, end_of(&part[..n]).max(low).wrapping_sub(1));
                put16(&mut b, 32, ro as u16);
                b[34] = *unit;
                if low == 0 {
                    put64(&mut b, 40, end_of(runs) * self.cs);
                    put64(&mut b, 48, *size);
                    put64(&mut b, 56, *init);
                    if odd { put64(&mut b, 64, runs.iter().filter(|r| r.lcn != HOLE).map(|r| r.len).sum::<u64>() * self.cs); }
                }
                b[no..no + nl].copy_from_slice(&bytes16(&a.name));
                b[ro..ro + p.len()].copy_from_slice(&p);
                (b, n)
            }
        }
    }

    fn first_attr(&self) -> usize { up8(HEAD + 2 * (self.rs / 512 + 1)) }
    /// Bytes for attributes in a record.
    fn room(&self) -> usize { self.rs - self.first_attr() - 8 }

    fn compose(&self, n: u32, f: &File, base: u64, seq: u16, links: u16, attrs: &[Vec<u8>]) -> Vec<u8> {
        let mut b = vec![0u8; self.rs];
        b[..4].copy_from_slice(b"FILE");
        put16(&mut b, 4, HEAD as u16);
        put16(&mut b, 6, (self.rs / 512 + 1) as u16);
        put64(&mut b, 8, if base == 0 { f.lsn } else { 0 });
        put16(&mut b, 0x10, seq);
        put16(&mut b, 0x12, links);
        put16(&mut b, 0x14, self.first_attr() as u16);
        put16(&mut b, 0x16, if base == 0 { f.flags } else { 1 });
        put32(&mut b, 0x1C, self.rs as u32);
        put64(&mut b, 0x20, base);
        put16(&mut b, 0x28, attrs.len() as u16);
        put32(&mut b, 0x2C, n);
        let mut o = self.first_attr();
        for a in attrs { b[o..o + a.len()].copy_from_slice(a); o += a.len(); }
        put32(&mut b, o, u32::MAX);
        put32(&mut b, 0x18, (o + 8) as u32);
        b
    }

    /// Write a file's attributes, into as many records as they need.
    fn store(&mut self, n: u32, f: &mut File) -> R<()> {
        let up = core::mem::take(&mut self.upcase);
        f.attrs.sort_by(|a, b| a.typ.cmp(&b.typ).then_with(|| collate(&up, &a.name, &b.name)));
        self.upcase = up;
        let links = f.attrs.iter().filter(|a| a.typ == NAME).count() as u16;
        let old_list = core::mem::take(&mut f.list);
        self.release(&old_list);
        let room = self.room();
        loop {
            let mut one: Vec<Vec<u8>> = Vec::new();
            let mut whole = true;
            for (i, a) in f.attrs.iter().enumerate() {
                let (b, k) = self.encode(a, i as u16, a.runs(), 0, usize::MAX / 2);
                whole &= k == a.runs().len();
                one.push(b);
            }
            if whole && one.iter().map(|b| b.len()).sum::<usize>() <= room {
                let more = core::mem::take(&mut f.more);
                for r in more { self.drop_record(r)?; }
                let b = self.compose(n, f, 0, f.seq, links, &one);
                if n == 0 { self.mft = f.clone(); }
                return self.put_record(n, b);
            }
            // data in the record makes room first
            let big = f.attrs.iter().enumerate().filter(|(_, a)| a.typ == DATA && a.value().len() > 64).max_by_key(|(_, a)| a.value().len()).map(|x| x.0);
            let Some(i) = big else { break };
            self.move_out(&mut f.attrs[i])?;
            // (it takes another space now, which directories show)
            self.copies.insert(n);
        }
        if n == 0 { return Err("the file table is in too many pieces to grow (no space left)"); }
        // in several records, with a list of what is where
        let me = n as u64 | (f.seq as u64) << 48;
        let mut parts: Vec<(usize, u64, Vec<u8>)> = Vec::new();
        for (i, a) in f.attrs.iter().enumerate() {
            let (mut runs, mut low) = (a.runs(), 0);
            loop {
                let (b, k) = self.encode(a, 0, runs, low, room - if low == 0 { room / 3 } else { 0 });
                if b.len() > room { return Err("an attribute that is too long"); }
                parts.push((i, low, b));
                runs = &runs[k..];
                if runs.is_empty() { break; }
                if k == 0 { return Err("an attribute that is too long"); }
                low = runs[0].vcn;
            }
        }
        let entry = |a: &Attr| up8(26 + a.name.len() * 2);
        let list_len: usize = parts.iter().map(|p| entry(&f.attrs[p.0])).sum();
        // the list is in the record while it is small
        let inside = list_len + 24 <= room / 2;
        let mut left = room - if inside { up8(24 + list_len) } else { 72 + 24 };
        let mut recs: Vec<(u32, u16, Vec<Vec<u8>>, usize)> = vec![(n, f.seq, Vec::new(), 0)];
        let mut at: Vec<(usize, u16)> = Vec::new();
        let old = core::mem::take(&mut f.more);
        let mut spare = old.into_iter();
        for (i, _, b) in &mut parts {
            // what describes the file stays with it
            let first = f.attrs[*i].typ == STANDARD;
            let k = if first || b.len() <= left && recs.len() == 1 { left = left.checked_sub(b.len()).ok_or("an attribute that is too long")?; 0 }
                else if let Some(k) = (1..recs.len()).find(|k| recs[*k].3 + b.len() <= room) { k }
                else {
                    let r = match spare.next() { Some(r) => r, None => self.new_record()? };
                    let seq = le16(&self.raw_record(r)?, 0x10);
                    recs.push((r, seq, Vec::new(), 0));
                    recs.len() - 1
                };
            let id = recs[k].2.len() as u16 + (k == 0) as u16;
            put16(b, 14, id);
            recs[k].3 += b.len();
            recs[k].2.push(b.clone());
            at.push((k, id));
        }
        for r in spare { self.drop_record(r)?; }
        let mut list = Vec::with_capacity(list_len);
        for ((i, low, _), (k, id)) in parts.iter().zip(&at) {
            let a = &f.attrs[*i];
            let mut e = vec![0u8; entry(a)];
            put32(&mut e, 0, a.typ);
            let l = e.len() as u16;
            put16(&mut e, 4, l);
            e[6] = a.name.len() as u8;
            e[7] = 26;
            put64(&mut e, 8, *low);
            put64(&mut e, 16, recs[*k].0 as u64 | (recs[*k].1 as u64) << 48);
            put16(&mut e, 24, *id);
            e[26..26 + a.name.len() * 2].copy_from_slice(&bytes16(&a.name));
            list.extend_from_slice(&e);
        }
        let mut l = Attr::new(LIST, &[], list);
        if !inside {
            let v = l.value().to_vec();
            let runs = self.take_clusters(0, (v.len() as u64).div_ceil(self.cs), self.next)?;
            self.meta_fill(&runs, &v)?;
            f.list = runs.clone();
            l.body = Body::Out { runs, size: v.len() as u64, init: v.len() as u64, unit: 0 };
        }
        // (the list has id 0; it comes after the description of the file)
        let (lb, _) = self.encode(&l, 0, l.runs(), 0, usize::MAX / 2);
        let pos = recs[0].2.iter().take_while(|b| le32(b, 0) < LIST).count();
        recs[0].2.insert(pos, lb);
        for (k, (r, seq, attrs, _)) in recs.iter().enumerate() {
            let b = if k == 0 { self.compose(n, f, 0, *seq, links, attrs) } else { f.more.push(*r); self.compose(*r, f, me, *seq, 0, attrs) };
            self.put_record(*r, b)?;
        }
        Ok(())
    }

    /// Metadata of any length into clusters, zeros behind it.
    fn meta_fill(&mut self, runs: &[Run], v: &[u8]) -> R<()> {
        let mut b = v.to_vec();
        b.resize((end_of(runs) * self.cs) as usize, 0);
        self.meta_write(runs, 0, &b)
    }

    /// Data that is in the record moves to clusters.
    fn move_out(&mut self, a: &mut Attr) -> R<()> {
        let Body::In(v) = &a.body else { return Ok(()) };
        let v = v.clone();
        let runs = self.take_clusters(0, (v.len() as u64).div_ceil(self.cs), self.next)?;
        let len = v.len() as u64;
        let mut b = v;
        b.resize((end_of(&runs) * self.cs) as usize, 0);
        for r in &runs { let o = (r.vcn * self.cs) as usize; self.write_data(r.lcn * self.cs, &b[o..o + (r.len * self.cs) as usize])?; }
        a.body = Body::Out { runs, size: len, init: len, unit: 0 };
        Ok(())
    }

    // ------------------------------------------------------------ free records

    fn rec_bit(&mut self, n: u32, on: bool) -> R<()> {
        let runs = self.mft.get(BITMAP, &[]).map(|a| a.runs().to_vec()).unwrap_or_default();
        let mut b = [0u8];
        self.meta_read(&runs, n as u64 / 8, &mut b)?;
        let m = 1 << (n % 8);
        b[0] = if on { b[0] | m } else { b[0] & !m };
        self.meta_write(&runs, n as u64 / 8, &b)
    }

    /// A free record: in use from now on, without attributes.
    fn new_record(&mut self) -> R<u32> {
        let runs = self.mft.get(BITMAP, &[]).map(|a| a.runs().to_vec()).unwrap_or_default();
        for round in 0..2 {
            let end = self.records().min(u32::MAX as u64) as u32;
            let mut n = if round == 0 { self.next_rec.max(FIRST) } else { FIRST };
            let mut b = vec![0u8; 512];
            while n < end {
                let at = n as u64 / 8 / 512 * 512;
                let have = (self.mft.get(BITMAP, &[]).map_or(0, |a| a.size()) - at.min(self.mft.get(BITMAP, &[]).map_or(0, |a| a.size()))).min(512) as usize;
                if have == 0 { break; }
                self.meta_read(&runs, at, &mut b[..have])?;
                let last = ((at + have as u64) * 8).min(end as u64) as u32;
                while n < last {
                    let o = (n as u64 / 8 - at) as usize;
                    if b[o] == 0xFF { n = (n / 8 + 1) * 8; continue; }
                    if b[o] >> (n % 8) & 1 == 0 { return self.use_record(n); }
                    n += 1;
                }
                n = n.max(last);
                if have < 512 { break; }
            }
        }
        self.grow_table()?;
        self.new_record()
    }

    fn use_record(&mut self, n: u32) -> R<u32> {
        let seq = match self.raw_record(n) { Ok(b) => le16(&b, 0x10).max(1), Err(_) => 1 };
        self.rec_bit(n, true)?;
        self.next_rec = n + 1;
        if let Some(x) = &mut self.free_recs { *x = x.saturating_sub(1); }
        let f = File { seq, flags: 1, lsn: 0, attrs: Vec::new(), more: Vec::new(), list: Vec::new() };
        let b = self.compose(n, &f, 0, seq, 0, &[]);
        self.put_record(n, b)?;
        Ok(n)
    }

    fn drop_record(&mut self, n: u32) -> R<()> {
        let mut b = self.raw_record(n)?;
        let seq = match le16(&b, 0x10).wrapping_add(1) { 0 => 1, s => s };
        put16(&mut b, 0x10, seq);
        let fl = le16(&b, 0x16) & !1;
        put16(&mut b, 0x16, fl);
        self.rec_bit(n, false)?;
        self.next_rec = self.next_rec.min(n);
        if let Some(x) = &mut self.free_recs { *x += 1; }
        self.put_record(n, b)
    }

    /// More room in the file table: 64 records.
    fn grow_table(&mut self) -> R<()> {
        let mut f = self.mft.clone();
        let have = self.records();
        let add = (64 * self.rs as u64).div_ceil(self.cs).max(1);
        let (d, m) = (f.find(DATA, &[]).ok_or("no file table")?, f.find(BITMAP, &[]).ok_or("no file table")?);
        let mut runs = f.attrs[d].runs().to_vec();
        let end = end_of(&runs);
        let goal = runs.last().map_or(0, |r| r.lcn + r.len);
        let new = self.take_clusters(end, add, goal)?;
        for r in &new { push_run(&mut runs, *r); }
        let size = end_of(&runs) * self.cs / self.rs as u64 * self.rs as u64;
        let total = size / self.rs as u64;
        f.attrs[d].body = Body::Out { runs, size, init: size, unit: 0 };
        // a bit for each
        let mut bits = f.attrs[m].runs().to_vec();
        let old = f.attrs[m].size();
        let bytes = up8(total.div_ceil(8) as usize) as u64;
        if bytes > old {
            if bytes > end_of(&bits) * self.cs {
                let more = self.take_clusters(end_of(&bits), 1, bits.last().map_or(0, |r| r.lcn + r.len))?;
                for r in more { push_run(&mut bits, r); }
            }
            self.meta_write(&bits, old, &vec![0u8; (bytes - old) as usize])?;
            f.attrs[m].body = Body::Out { runs: bits, size: bytes, init: bytes, unit: 0 };
        }
        self.store(0, &mut f)?;
        let e = File { seq: 1, flags: 0, lsn: 0, attrs: Vec::new(), more: Vec::new(), list: Vec::new() };
        let all = self.mft_runs().to_vec();
        for n in have..total {
            let mut b = self.compose(n as u32, &e, 0, 1, 0, &[]);
            fix(&mut b);
            self.meta_write(&all, n * self.rs as u64, &b)?;
        }
        if let Some(x) = &mut self.free_recs { *x += total - have; }
        Ok(())
    }

    // ------------------------------------------------------------ free clusters

    /// `n` clusters in as few pieces as there are, near `goal`, for the
    /// file's clusters from `vcn` on.
    fn take_clusters(&mut self, vcn: u64, n: u64, goal: u64) -> R<Vec<Run>> {
        let mut out = Vec::new();
        let (mut vcn, mut left, mut goal) = (vcn, n, if goal >= self.clusters { 0 } else { goal });
        while left > 0 {
            let got = match self.find_free(left, goal) {
                Ok(Some(x)) => x,
                r => {
                    // give back what was taken
                    for x in &out { let Run { lcn, len, .. } = *x; self.set_bits(lcn, len, false)?; }
                    return Err(r.err().unwrap_or(FULL));
                }
            };
            self.set_bits(got.0, got.1, true)?;
            push_run(&mut out, Run { vcn, lcn: got.0, len: got.1 });
            (vcn, left, goal) = (vcn + got.1, left - got.1, got.0 + got.1);
        }
        self.next = goal;
        Ok(out)
    }

    fn find_free(&mut self, want: u64, goal: u64) -> R<Option<(u64, u64)>> {
        let good = if self.pieces { 1 } else { want.min(256) };
        for need in [good, 1] {
            // from the goal to the end, then the rest
            for (from, to) in [(goal, self.clusters), (0, goal)] {
                let mut start = None;
                let mut c = from;
                let runs = core::mem::take(&mut self.bitmap);
                let mut b = vec![0u8; self.bs];
                let mut res = Ok(None);
                'scan: while c < to {
                    let at = c / 8 / self.bs as u64;
                    if let Err(e) = self.meta_read(&runs, at * self.bs as u64, &mut b) { res = Err(e); break; }
                    let last = ((at + 1) * self.bs as u64 * 8).min(to);
                    while c < last {
                        let o = (c / 8 - at * self.bs as u64) as usize;
                        if start.is_none() && c % 8 == 0 && b[o] == 0xFF { c += 8; continue; }
                        if b[o] >> (c % 8) & 1 == 0 {
                            let s = *start.get_or_insert(c);
                            c += 1;
                            if c - s >= want { res = Ok(Some((s, want))); break 'scan; }
                        } else {
                            if let Some(s) = start.take() { if c - s >= need { res = Ok(Some((s, c - s))); break 'scan; } }
                            c += 1;
                        }
                    }
                }
                self.bitmap = runs;
                if let (Ok(None), Some(s)) = (&res, start) { if to > s && to - s >= need { return Ok(Some((s, (to - s).min(want)))); } }
                if !matches!(res, Ok(None)) { return res; }
            }
            if need == 1 { break; }
            self.pieces = true;
        }
        Ok(None)
    }

    fn set_bits(&mut self, lcn: u64, len: u64, on: bool) -> R<()> {
        let runs = core::mem::take(&mut self.bitmap);
        let r = (|| {
            let (mut c, end) = (lcn, lcn + len);
            while c < end {
                let byte = c / 8;
                if c % 8 == 0 && end - c >= 8 {
                    // whole bytes
                    let n = ((end - c) / 8).min(self.bs as u64 - byte % self.bs as u64);
                    self.meta_write(&runs, byte, &vec![if on { 0xFF } else { 0 }; n as usize])?;
                    c += n * 8;
                    continue;
                }
                let mut b = [0u8];
                self.meta_read(&runs, byte, &mut b)?;
                while c < end && c / 8 == byte { if on { b[0] |= 1 << (c % 8); } else { b[0] &= !(1 << (c % 8)); } c += 1; }
                self.meta_write(&runs, byte, &b)?;
            }
            Ok(())
        })();
        self.bitmap = runs;
        if let Some(f) = &mut self.free { *f = if on { f.saturating_sub(len) } else { *f + len }; }
        r
    }

    /// These clusters are free once it is on the disk that nobody has them.
    fn release(&mut self, runs: &[Run]) { for r in runs { if r.lcn != HOLE { self.frees.push((r.lcn, r.len)); } } }

    /// Free clusters, counted once.
    fn count_free(&mut self) -> u64 {
        if let Some(f) = self.free { return f; }
        let runs = self.bitmap.clone();
        let mut n = 0u64;
        let mut b = vec![0u8; 1 << 16];
        let bytes = self.clusters.div_ceil(8);
        let mut at = 0u64;
        while at < bytes {
            let Ok((off, left)) = self.place(&runs, at) else { break };
            let k = (b.len() as u64).min(left).min((bytes - at).next_multiple_of(self.bs as u64)) as usize;
            if self.rd(off, &mut b[..k]).is_err() { break; }
            // (changes that are not on the disk yet)
            for (bl, d) in self.cache.range(off / self.bs as u64..(off + k as u64).div_ceil(self.bs as u64)) { let o = (bl * self.bs as u64 - off) as usize; b[o..o + self.bs].copy_from_slice(d); }
            let k = k.min((bytes - at) as usize);
            n += b[..k].iter().map(|x| x.count_zeros() as u64).sum::<u64>();
            at += k as u64;
        }
        self.free = Some(n);
        n
    }

    // ------------------------------------------------------------ data

    /// Data of an attribute from `off` on (whole blocks).
    fn read_attr(&mut self, ino: u32, a: &Attr, off: u64, buf: &mut [u8]) -> R<()> {
        buf.fill(0);
        let (runs, size, init, unit) = match &a.body {
            Body::In(v) => { let o = (off as usize).min(v.len()); let n = (v.len() - o).min(buf.len()); buf[..n].copy_from_slice(&v[o..o + n]); return Ok(()); }
            Body::Out { runs, size, init, unit } => (runs, *size, *init, *unit),
        };
        if a.flags & ENCRYPTED != 0 { return Err("encrypted by Windows"); }
        if a.flags & COMPRESSED != 0 && unit != 0 {
            let us = self.cs << unit;
            let mut n = 0usize;
            while n < buf.len() && off + (n as u64) < size.min(init) {
                let (u, o) = ((off + n as u64) / us, ((off + n as u64) % us) as usize);
                if self.unit.as_ref().is_none_or(|x| x.0 != ino || x.1 != u) { let d = self.read_unit(runs, u, us as usize)?; self.unit = Some((ino, u, d)); }
                let d = &self.unit.as_ref().unwrap().2;
                let k = (us as usize - o).min(buf.len() - n);
                buf[n..n + k].copy_from_slice(&d[o..o + k]);
                n += k;
            }
        } else {
            let end = init.next_multiple_of(self.bs as u64);
            let mut n = 0usize;
            while n < buf.len() && off + (n as u64) < end {
                let p = off + n as u64;
                let Some(r) = run_at(runs, p / self.cs) else { break };
                let k = (r.len * self.cs - p % self.cs).min(end - p).min((buf.len() - n) as u64) as usize;
                if r.lcn != HOLE { self.rd(r.lcn * self.cs + p % self.cs, &mut buf[n..n + k])?; }
                n += k;
            }
        }
        // what was never written
        if init < off + buf.len() as u64 { let from = init.saturating_sub(off) as usize; buf[from..].fill(0); }
        Ok(())
    }

    fn read_unit(&mut self, runs: &[Run], u: u64, us: usize) -> R<Vec<u8>> {
        let n = us as u64 / self.cs;
        let mut raw = Vec::new();
        let mut c = u * n;
        while c < (u + 1) * n {
            let Some(r) = run_at(runs, c).filter(|r| r.lcn != HOLE) else { break };
            let k = r.len.min((u + 1) * n - c);
            let at = raw.len();
            raw.resize(at + (k * self.cs) as usize, 0);
            self.rd(r.lcn * self.cs, &mut raw[at..])?;
            c += k;
        }
        if raw.len() == us { return Ok(raw); }
        let mut d = vec![0u8; us];
        lznt1(&raw, &mut d);
        Ok(d)
    }

    /// Room in the record for the value of attribute `i`.
    fn room_for(&self, f: &File, i: usize) -> usize {
        let others: usize = f.attrs.iter().enumerate().filter(|(k, _)| *k != i).map(|(_, a)| self.encode(a, 0, a.runs(), 0, usize::MAX / 2).0.len()).sum();
        // (a name can still come)
        let spare = if f.names() == 0 { 104 } else { 0 };
        (self.room().saturating_sub(others + spare + up8(24 + f.attrs[i].name.len() * 2))) & !7
    }

    /// Where data of `f` is written: attribute of the stream, made if missing.
    fn stream(&mut self, f: &mut File, name: &[u16]) -> usize {
        if let Some(i) = f.find(DATA, name) { return i; }
        f.attrs.push(Attr::new(DATA, name, Vec::new()));
        f.attrs.len() - 1
    }

    /// The whole of a stream.
    fn write_stream(&mut self, f: &mut File, i: usize, data: &[u8], from: usize) -> R<()> {
        if f.attrs[i].flags & ENCRYPTED != 0 { return Err("encrypted by Windows"); }
        if data.len() <= self.room_for(f, i) {
            let old = f.attrs[i].runs().to_vec();
            self.release(&old);
            f.attrs[i].flags = 0;
            f.attrs[i].body = Body::In(data.to_vec());
            return Ok(());
        }
        let (mut runs, had) = match &f.attrs[i].body {
            Body::Out { runs, init, .. } if f.attrs[i].flags & COMPRESSED == 0 => (runs.clone(), *init),
            Body::Out { runs, .. } => { let r = runs.clone(); self.release(&r); (Vec::new(), 0) }
            _ => (Vec::new(), 0),
        };
        f.attrs[i].flags &= !COMPRESSED;
        let len = data.len() as u64;
        let need = len.div_ceil(self.cs);
        let from = (from as u64).min(had) / self.cs * self.cs;
        self.cut(&mut runs, need);
        let r = self.fill(&mut runs, from / self.cs, need).and_then(|_| self.put(&runs, from, &data[from as usize..]));
        f.attrs[i].body = Body::Out { runs, size: len, init: len, unit: if f.attrs[i].flags & SPARSE != 0 { 4 } else { 0 } };
        r
    }

    /// `d` at byte `off` (of a block) of a file, whose clusters are there.
    fn put(&mut self, runs: &[Run], off: u64, d: &[u8]) -> R<()> {
        let mut n = 0usize;
        while n < d.len() {
            let (at, left) = self.place(runs, off + n as u64)?;
            let k = (d.len() - n).min(left.min(1 << 20) as usize);
            if k % self.bs == 0 { self.write_data(at, &d[n..n + k])?; } else {
                let whole = k / self.bs * self.bs;
                if whole > 0 { self.write_data(at, &d[n..n + whole])?; }
                let mut b = vec![0u8; self.bs];
                b[..k - whole].copy_from_slice(&d[n + whole..n + k]);
                self.write_data(at + whole as u64, &b)?;
            }
            n += k;
        }
        Ok(())
    }

    /// Only the first `keep` clusters stay.
    fn cut(&mut self, runs: &mut Vec<Run>, keep: u64) {
        let mut gone = Vec::new();
        while let Some(l) = runs.last_mut() {
            if l.vcn + l.len <= keep { break; }
            if l.vcn >= keep { gone.push(*l); runs.pop(); continue; }
            let k = keep - l.vcn;
            gone.push(Run { vcn: keep, lcn: if l.lcn == HOLE { HOLE } else { l.lcn + k }, len: l.len - k });
            l.len = k;
            break;
        }
        self.release(&gone);
    }

    /// Clusters `from`..`to` exist. Returns those that are new.
    fn fill(&mut self, runs: &mut Vec<Run>, from: u64, to: u64) -> R<Vec<Run>> {
        let mut new = Vec::new();
        if end_of(runs) < from { let e = end_of(runs); push_run(runs, Run { vcn: e, lcn: HOLE, len: from - e }); }
        let mut c = from;
        while c < to {
            match run_at(runs, c) {
                Some(r) if r.lcn != HOLE => c += r.len,
                r => {
                    let n = r.map_or(to - c, |r| r.len.min(to - c));
                    let goal = if c > 0 { run_at(runs, c - 1).filter(|r| r.lcn != HOLE).map(|r| r.lcn + 1) } else { None };
                    let got = self.take_clusters(c, n, goal.unwrap_or(self.next))?;
                    if r.is_none() { for x in &got { push_run(runs, *x); } } else {
                        let mut out = Vec::with_capacity(runs.len() + 2);
                        for x in runs.iter() {
                            if x.vcn <= c && c < x.vcn + x.len {
                                push_run(&mut out, Run { vcn: x.vcn, lcn: HOLE, len: c - x.vcn });
                                for g in &got { push_run(&mut out, *g); }
                                push_run(&mut out, Run { vcn: c + n, lcn: HOLE, len: x.vcn + x.len - c - n });
                            } else { push_run(&mut out, *x); }
                        }
                        *runs = out;
                    }
                    new.extend(got);
                    c += n;
                }
            }
        }
        Ok(new)
    }

    /// A compressed file becomes a plain one.
    fn expand(&mut self, ino: u32, f: &mut File, i: usize) -> R<()> {
        let old = f.attrs[i].clone();
        let size = old.size();
        let mut runs = Vec::new();
        let mut at = 0u64;
        let mut b = vec![0u8; 1 << 20];
        while at < size {
            let n = (size - at).min(b.len() as u64);
            let k = n.next_multiple_of(self.bs as u64) as usize;
            self.read_attr(ino, &old, at, &mut b[..k])?;
            let to = (at + n).div_ceil(self.cs);
            self.fill(&mut runs, at / self.cs, to)?;
            self.put(&runs, at, &b[..k])?;
            at += n;
        }
        self.release(old.runs());
        f.attrs[i].flags &= !(COMPRESSED | SPARSE);
        f.attrs[i].body = Body::Out { runs, size, init: size, unit: 0 };
        self.unit = None;
        Ok(())
    }

    // ------------------------------------------------------------ indexes

    /// Entries of a node: (entry, what is below it, is it the end).
    fn node(b: &[u8], mut o: usize, end: usize) -> R<Vec<(Entry, Option<u64>, bool)>> {
        let mut out = Vec::new();
        while o + 16 <= end.min(b.len()) {
            let len = le16(b, o + 8) as usize;
            let fl = le16(b, o + 12);
            if len < 16 || o + len > b.len() { return Err("a damaged directory"); }
            let below = if fl & 1 != 0 { if len < 24 { return Err("a damaged directory"); } Some(le64(b, o + len - 8)) } else { None };
            let mut raw = b[o..o + len - if fl & 1 != 0 { 8 } else { 0 }].to_vec();
            let n = raw.len() as u16;
            put16(&mut raw, 8, n);
            put16(&mut raw, 12, 0);
            out.push((Entry { raw }, below, fl & 2 != 0));
            if fl & 2 != 0 { return Ok(out); }
            o += len;
        }
        Err("a damaged directory")
    }

    /// The size of an index block, and of what its numbers count.
    fn index_sizes(&self, f: &File, name: &[u16]) -> R<(usize, u64)> {
        let r = f.get(INDEX_ROOT, name).ok_or("no index")?.value();
        let ibs = le32(r, 8) as usize;
        if !(512..=65536).contains(&ibs) || !ibs.is_power_of_two() { return Err("a damaged directory"); }
        Ok((ibs, if ibs as u64 >= self.cs { self.cs } else { 512 }))
    }

    fn index_block(&mut self, f: &File, name: &[u16], vcn: u64) -> R<Vec<u8>> {
        let (ibs, unit) = self.index_sizes(f, name)?;
        let a = f.get(INDEX, name).ok_or("a damaged directory")?;
        let mut b = vec![0u8; ibs];
        if (vcn * unit).saturating_add(ibs as u64) > a.size() { return Err("a damaged directory"); }
        self.meta_read(a.runs(), vcn * unit, &mut b)?;
        if &b[..4] != b"INDX" { return Err("a damaged directory"); }
        unfix(&mut b)?;
        Ok(b)
    }

    /// All entries of an index, in order.
    fn entries(&mut self, f: &File, name: &[u16]) -> R<Vec<Entry>> {
        let r = f.get(INDEX_ROOT, name).ok_or("no index")?.value().to_vec();
        let mut out = Vec::new();
        let start = 16 + le32(&r, 16) as usize;
        let mut open = vec![Self::node(&r, start, 16 + le32(&r, 20) as usize)?.into_iter()];
        let mut blocks = 0u64;
        // (an entry comes after what is below it)
        let mut wait: Vec<(Entry, bool)> = Vec::new();
        while let Some(l) = open.last_mut() {
            let Some((e, below, last)) = l.next() else {
                open.pop();
                if let Some((e, last)) = wait.pop() { if !last { out.push(e); } }
                continue;
            };
            let Some(v) = below else { if !last { out.push(e); } continue };
            blocks += 1;
            if open.len() > 20 || blocks > 1 << 22 { return Err("a damaged directory"); }
            let b = self.index_block(f, name, v)?;
            wait.push((e, last));
            open.push(Self::node(&b, 0x18 + le32(&b, 0x18) as usize, 0x18 + le32(&b, 0x1C) as usize)?.into_iter());
        }
        Ok(out)
    }

    /// Make the index of `ents` (in order).
    fn build(&mut self, f: &mut File, name: &[u16], ents: Vec<Entry>) -> R<()> {
        let (ibs, unit) = self.index_sizes(f, name)?;
        let ri = f.find(INDEX_ROOT, name).ok_or("no index")?;
        let mut root = f.attrs[ri].value()[..16].to_vec();
        let old = f.find(INDEX, name).map(|i| f.attrs[i].runs().to_vec()).unwrap_or_default();
        let old_bits = f.find(BITMAP, name).map(|i| f.attrs[i].runs().to_vec()).unwrap_or_default();
        let others: usize = f.attrs.iter().filter(|a| !(a.name == name && matches!(a.typ, INDEX_ROOT | INDEX | BITMAP))).map(|a| self.encode(a, 0, a.runs(), 0, usize::MAX / 2).0.len()).sum();
        let spare = if f.names() == 0 && f.flags & 8 == 0 { 104 } else { 0 };
        let room = self.room().saturating_sub(others + spare + up8(24 + name.len() * 2) + 32);
        // items: an entry, and the block below it; the last one is the end
        struct Node { items: Vec<(Entry, Option<u64>)>, end: Option<u64> }
        let mut blocks: Vec<Node> = Vec::new();
        let mut items: Vec<(Entry, Option<u64>)> = ents.into_iter().map(|e| (e, None)).collect();
        let mut end: Option<u64> = None;
        let size = |i: &(Entry, Option<u64>)| i.0.raw.len() + if i.1.is_some() { 8 } else { 0 };
        let head = up8(0x28 + 2 * (ibs / 512 + 1)) - 0x18;
        let cap = ibs - 0x18 - head - 24;
        let per = (ibs as u64 / unit).max(1);
        let small = |blocks: usize| if blocks == 0 { room } else { room.saturating_sub(up8(72 + name.len() * 2) + 40 + up8(24 + name.len() * 2) + if blocks > 512 { 72 } else { up8(blocks.div_ceil(8)) }).min(room) };
        while items.iter().map(size).sum::<usize>() + 24 > small(blocks.len()) && !(items.is_empty()) {
            // one level: filled blocks, and between them the entries that go up
            let mut up: Vec<(Entry, Option<u64>)> = Vec::new();
            let mut cur: Vec<(Entry, Option<u64>)> = Vec::new();
            let mut used = 0;
            let mut left = items.into_iter().peekable();
            while let Some(it) = left.next() {
                let n = size(&it);
                if n > cap { return Err("a name that is too long"); }
                if used + n <= cap * 9 / 10 || cur.is_empty() || (left.peek().is_none() && used + n <= cap) { used += n; cur.push(it); continue; }
                // `it` goes up; when nothing would follow it, the one before does
                let (sep, first) = if left.peek().is_none() { match cur.pop() { Some(p) => (p, Some(it)), None => (it, None) } } else { (it, None) };
                let num = blocks.len() as u64 * per;
                blocks.push(Node { items: core::mem::take(&mut cur), end: sep.1 });
                up.push((sep.0, Some(num)));
                used = 0;
                if let Some(x) = first { used += size(&x); cur.push(x); }
            }
            let num = blocks.len() as u64 * per;
            blocks.push(Node { items: cur, end });
            (items, end) = (up, Some(num));
        }
        let put = |b: &mut Vec<u8>, items: &[(Entry, Option<u64>)], end: Option<u64>| {
            for (e, below) in items {
                let at = b.len();
                b.extend_from_slice(&e.raw);
                if let Some(v) = below { b.extend_from_slice(&v.to_le_bytes()); let n = (b.len() - at) as u16; put16(b, at + 8, n); put16(b, at + 12, 1); }
            }
            let at = b.len();
            b.extend_from_slice(&[0; 16]);
            put16(b, at + 12, 2);
            if let Some(v) = end { b.extend_from_slice(&v.to_le_bytes()); put16(b, at + 12, 3); }
            let n = (b.len() - at) as u16;
            put16(b, at + 8, n);
        };
        root.extend_from_slice(&[0; 16]);
        put(&mut root, &items, end);
        let len = (root.len() - 16) as u32;
        put32(&mut root, 16, 16); put32(&mut root, 20, len); put32(&mut root, 24, len);
        root[28] = !blocks.is_empty() as u8;
        f.attrs[ri].body = Body::In(root);
        f.attrs.retain(|a| !(a.name == name && matches!(a.typ, INDEX | BITMAP)));
        self.release(&old_bits);
        let mut runs = old;
        let bytes = blocks.len() as u64 * ibs as u64;
        self.cut(&mut runs, bytes.div_ceil(self.cs));
        if blocks.is_empty() { return Ok(()); }
        self.fill(&mut runs, 0, bytes.div_ceil(self.cs))?;
        for (i, n) in blocks.iter().enumerate() {
            let mut b = vec![0u8; 0x18 + head];
            b[..4].copy_from_slice(b"INDX");
            put16(&mut b, 4, 0x28);
            put16(&mut b, 6, (ibs / 512 + 1) as u16);
            put64(&mut b, 16, i as u64 * per);
            put(&mut b, &n.items, n.end);
            put32(&mut b, 0x18, head as u32);
            let len = (b.len() - 0x18) as u32;
            put32(&mut b, 0x1C, len);
            put32(&mut b, 0x20, (ibs - 0x18) as u32);
            b[0x24] = n.end.is_some() as u8;
            if b.len() > ibs { return Err("a directory block that is too full"); }
            b.resize(ibs, 0);
            fix(&mut b);
            self.meta_write(&runs, i as u64 * ibs as u64, &b)?;
        }
        // (clusters larger than a block: nothing old behind the last one)
        let tail = end_of(&runs) * self.cs - bytes;
        if tail > 0 { self.meta_write(&runs, bytes, &vec![0u8; tail as usize])?; }
        f.attrs.push(Attr { typ: INDEX, name: name.to_vec(), flags: 0, indexed: false, body: Body::Out { runs, size: bytes, init: bytes, unit: 0 } });
        let mut bits = vec![0u8; up8(blocks.len().div_ceil(8))];
        for i in 0..blocks.len() { bits[i / 8] |= 1 << (i % 8); }
        let mut a = Attr::new(BITMAP, name, bits);
        if blocks.len() > 512 {
            let v = a.value().to_vec();
            let r = self.take_clusters(0, (v.len() as u64).div_ceil(self.cs), self.next)?;
            self.meta_fill(&r, &v)?;
            a.body = Body::Out { runs: r, size: v.len() as u64, init: v.len() as u64, unit: 0 };
        }
        f.attrs.push(a);
        Ok(())
    }

    /// The entry called `name` in a directory.
    fn lookup(&mut self, dir: u32, name: &str) -> R<Option<Entry>> {
        let f = self.load(dir)?;
        Ok(self.entries(&f, &I30)?.into_iter().find(|e| text(&e.name()).eq_ignore_ascii_case(name)))
    }

    /// A file's entry in a directory gets its size and times.
    fn tell(&mut self, child: u64, key: &[u8]) -> R<()> {
        let dir = le64(key, 0) as u32;
        let mut f = self.load(dir)?;
        let name = name_of(key);
        let up = core::mem::take(&mut self.upcase);
        let r = (|| {
            let ri = f.find(INDEX_ROOT, &I30).ok_or("no index")?;
            let mut at: Option<u64> = None;
            for _ in 0..20 {
                let (mut b, base) = match at { None => (f.attrs[ri].value().to_vec(), 16), Some(v) => (self.index_block(&f, &I30, v)?, 0x18) };
                let mut o = base + le32(&b, base) as usize;
                let end = (base + le32(&b, base + 4) as usize).min(b.len());
                loop {
                    if o + 16 > end { return Err("a damaged directory"); }
                    let (len, fl) = (le16(&b, o + 8) as usize, le16(&b, o + 12));
                    if len < 16 || o + len > b.len() { return Err("a damaged directory"); }
                    let c = if fl & 2 != 0 { core::cmp::Ordering::Less } else { collate(&up, &name, &name_of(&b[o + 16..o + len])) };
                    if c == core::cmp::Ordering::Greater { o += len; continue; }
                    if c == core::cmp::Ordering::Less {
                        if fl & 1 == 0 { return Ok(()); } // not there
                        at = Some(le64(&b, o + len - 8));
                        break;
                    }
                    if le64(&b, o) != child || b[o + 24..o + 80] == key[8..64] { return Ok(()); }
                    b[o + 24..o + 80].copy_from_slice(&key[8..64]);
                    match at {
                        None => { f.attrs[ri].body = Body::In(b); }
                        Some(v) => {
                            fix(&mut b);
                            let (_, unit) = self.index_sizes(&f, &I30)?;
                            let runs = f.get(INDEX, &I30).map(|a| a.runs().to_vec()).unwrap_or_default();
                            self.meta_write(&runs, v * unit, &b)?;
                            return Ok(());
                        }
                    }
                    return Err("store");
                }
            }
            Err("a damaged directory")
        })();
        self.upcase = up;
        match r { Err("store") => self.store(dir, &mut f), r => r }
    }

    /// $Extend\$Reparse and $Extend\$ObjId.
    fn extend(&mut self) -> R<(u32, u32)> {
        if let Some(x) = self.extend { return Ok(x); }
        let f = self.load(EXTEND)?;
        let l = self.entries(&f, &I30)?;
        let get = |n: &str| l.iter().find(|e| text(&e.name()) == n).map_or(0, |e| e.ino());
        let x = (get("$Reparse"), get("$ObjId"));
        self.extend = Some(x);
        Ok(x)
    }

    /// The index of all files that lead elsewhere learns of one, or forgets it.
    fn note_reparse(&mut self, tag: u32, child: u64, on: bool) -> R<()> {
        let (r, _) = self.extend()?;
        if r == 0 { return Ok(()); }
        let name = [0x24u16, 0x52]; // $R
        let mut f = self.load(r)?;
        let mut l = self.entries(&f, &name)?;
        let mut key = tag.to_le_bytes().to_vec();
        key.extend_from_slice(&child.to_le_bytes());
        l.retain(|e| e.key() != key);
        if on { l.push(Entry::new(0, &key)); }
        l.sort_by(|a, b| numbers(a.key(), b.key()));
        self.build(&mut f, &name, l)?;
        self.store(r, &mut f)
    }

    /// ... and that of the marks that shortcuts find files by.
    fn forget_object(&mut self, id: &[u8]) -> R<()> {
        let (_, o) = self.extend()?;
        if o == 0 { return Ok(()); }
        let name = [0x24u16, 0x4F]; // $O
        let mut f = self.load(o)?;
        let mut l = self.entries(&f, &name)?;
        let n = l.len();
        l.retain(|e| e.key() != id);
        if l.len() == n { return Ok(()); }
        self.build(&mut f, &name, l)?;
        self.store(o, &mut f)
    }

    // ------------------------------------------------------------ names and times

    /// What a directory says of a file ($FILE_NAME), for the name `name`.
    fn key_of(&self, f: &File, parent: u64, name: &[u16], space: u8) -> Vec<u8> {
        let mut k = vec![0u8; 66 + name.len() * 2];
        put64(&mut k, 0, parent);
        let s = f.std();
        if s.len() >= 36 { k[8..40].copy_from_slice(&s[..32]); put32(&mut k, 56, le32(s, 32) & !A_DIR | if f.is_dir() { A_DIR } else { 0 }); }
        if let Some(a) = f.get(DATA, &[]) {
            let alloc = match &a.body {
                Body::In(v) => up8(v.len()) as u64,
                Body::Out { runs, .. } => (if a.flags & (SPARSE | COMPRESSED) != 0 { runs.iter().filter(|r| r.lcn != HOLE).map(|r| r.len).sum() } else { end_of(runs) }) * self.cs,
            };
            put64(&mut k, 40, alloc);
            put64(&mut k, 48, a.size());
        }
        put32(&mut k, 60, f.tag());
        k[64] = name.len() as u8;
        k[65] = space;
        k[66..].copy_from_slice(&bytes16(name));
        k
    }

    fn reference(&mut self, ino: u32) -> R<u64> { let b = self.raw_record(ino)?; Ok(ino as u64 | (le16(&b, 0x10) as u64) << 48) }

    // ------------------------------------------------------------ the journal

    /// Where ours is in Windows' journal: behind what Windows looks at first.
    const OURS: u64 = 1 << 16;

    /// Changes that a power failure cut off are made now. True: there were some.
    fn replay(&mut self) -> R<bool> {
        let log = self.load(2)?;
        let Some(a) = log.get(DATA, &[]) else { return Ok(false) };
        let (runs, size) = (a.runs().to_vec(), a.size());
        if size < Self::OURS * 2 || block::read_only(self.dev) { return Ok(false); }
        let mut top = vec![0u8; 8192];
        self.read_runs(&runs, 0, &mut top)?;
        let mut h = vec![0u8; self.bs];
        self.read_runs(&runs, Self::OURS, &mut h)?;
        if &h[..8] != b"FreeTNU\0" { return Ok(false); }
        // (Windows has used the disk since)
        if top.iter().any(|x| *x != 0xFF) { return Ok(false); }
        let (whole, count, sum) = (le32(&h, 8) == 2, le32(&h, 12) as u64, le32(&h, 16));
        let mut more = Vec::new();
        for i in 0..(le32(&h, 24) as usize).min((self.bs - 32) / 16) { more.push((le64(&h, 32 + i * 16), le64(&h, 40 + i * 16))); }
        let (runs, size) = self.log_with(&runs, size, &more);
        if whole && le32(&h, 20) == self.bs as u32 && Self::log_need(count, self.bs as u64) <= size {
            let ll = (count * 8).next_multiple_of(self.bs as u64);
            let mut list = vec![0u8; ll as usize];
            self.log_read(&runs, Self::OURS + self.bs as u64, &mut list)?;
            let mut c = check(!0, &list);
            let base = Self::OURS + self.bs as u64 + ll;
            let mut b = vec![0u8; self.bs];
            for i in 0..count { self.log_read(&runs, base + i * self.bs as u64, &mut b)?; c = check(c, &b); }
            if c == sum {
                for i in 0..count { self.log_read(&runs, base + i * self.bs as u64, &mut b)?; self.wr(le64(&list, i as usize * 8) * self.bs as u64, &b)?; }
                self.flush()?;
                crate::klog!("ntfs: {}: {} blocks from the journal", block::name(self.dev), count);
            }
        }
        self.cache.clear();
        self.mark_dirty(false)?;
        self.flush()?;
        self.log_write(&runs, Self::OURS, &vec![0xFF; self.bs])?;
        self.flush()?;
        Ok(true)
    }

    /// The journal and what it has besides, one after the other.
    fn log_with(&self, log: &[Run], size: u64, more: &[(u64, u64)]) -> (Vec<Run>, u64) {
        if more.is_empty() { return (log.to_vec(), size); }
        let mut end = size / self.cs;
        let mut runs: Vec<Run> = log.iter().filter(|r| r.vcn < end).map(|r| Run { len: r.len.min(end - r.vcn), ..*r }).collect();
        for (lcn, len) in more { runs.push(Run { vcn: end, lcn: *lcn, len: *len }); end += len; }
        (runs, end * self.cs)
    }
    /// How long a journal with `n` blocks is.
    fn log_need(n: u64, bs: u64) -> u64 { Self::OURS + bs + (n * 8).next_multiple_of(bs) + n * bs }

    /// Free clusters for a journal of `n` blocks that is too large for the place
    /// Windows gave it. They stay free: nobody else asks before the commit is over.
    fn log_space(&mut self, n: u64) -> R<Vec<(u64, u64)>> {
        let (cs, bs, max) = (self.cs, self.bs as u64, (self.bs - 32) / 16);
        // (setting and clearing their bits changes blocks of the bitmap, too)
        let need = Self::log_need(n + 2 * max as u64, bs).saturating_sub(self.log_size / cs * cs).div_ceil(cs);
        let (next, pieces) = (self.next, self.pieces);
        let mut out: Vec<(u64, u64)> = Vec::new();
        let (mut left, mut goal) = (need, next.min(self.clusters - 1));
        while left > 0 && out.len() < max {
            let Some((lcn, len)) = self.find_free(left, goal)? else { break };
            self.set_bits(lcn, len, true)?;
            out.push((lcn, len));
            left -= len; goal = (lcn + len) % self.clusters;
        }
        for (lcn, len) in &out {
            self.set_bits(*lcn, *len, false)?;
            let l: Vec<u64> = self.cache.range(lcn * cs / bs..((lcn + len) * cs).div_ceil(bs)).map(|x| *x.0).collect();
            for x in l { self.cache.remove(&x); }
        }
        (self.next, self.pieces) = (next, pieces);
        Ok(if left > 0 { Vec::new() } else { out })
    }

    fn log_read(&self, runs: &[Run], off: u64, b: &mut [u8]) -> R<()> {
        let mut n = 0;
        while n < b.len() { let (at, left) = self.place(runs, off + n as u64)?; let k = (b.len() - n).min(left as usize); self.rd(at, &mut b[n..n + k])?; n += k; }
        Ok(())
    }
    fn log_write(&self, runs: &[Run], off: u64, b: &[u8]) -> R<()> {
        let mut n = 0;
        while n < b.len() { let (at, left) = self.place(runs, off + n as u64)?; let k = (b.len() - n).min(left as usize); self.wr(at, &b[n..n + k])?; n += k; }
        Ok(())
    }

    /// The mark that makes Windows check the disk, at once.
    fn mark_dirty(&mut self, on: bool) -> R<()> {
        // (from the disk: what waits in the cache is not to be seen yet)
        let runs = self.mft_runs().to_vec();
        let (at, _) = self.place(&runs, VOLUME as u64 * self.rs as u64)?;
        let base = at / self.bs as u64 * self.bs as u64;
        let n = ((at - base) as usize + self.rs).next_multiple_of(self.bs);
        let mut b = vec![0u8; n];
        self.log_read(&runs, VOLUME as u64 * self.rs as u64 - (at - base), &mut b)?;
        let r = &mut b[(at - base) as usize..(at - base) as usize + self.rs];
        unfix(r)?;
        let mut o = le16(r, 0x14) as usize;
        while o + 24 <= r.len() && le32(r, o) != u32::MAX {
            let len = le32(r, o + 4) as usize;
            if len < 24 { break; }
            if le32(r, o) == VOLUME_INFO {
                let v = o + le16(r, o + 20) as usize + 10;
                let f = if on { le16(r, v) | 1 } else { le16(r, v) & !1 };
                put16(r, v, f);
            }
            o += len;
        }
        fix(r);
        let rec = r.to_vec();
        self.log_write(&runs, VOLUME as u64 * self.rs as u64 - (at - base), &b)?;
        // the copy of the first records
        let m = self.mirror.clone();
        if (4 * self.rs as u64).div_ceil(self.cs) <= end_of(&m) {
            let (at, _) = self.place(&m, VOLUME as u64 * self.rs as u64)?;
            let base = at / self.bs as u64 * self.bs as u64;
            let mut c = vec![0u8; n];
            self.log_read(&m, VOLUME as u64 * self.rs as u64 - (at - base), &mut c)?;
            c[(at - base) as usize..(at - base) as usize + self.rs].copy_from_slice(&rec);
            self.flush()?;
            self.log_write(&m, VOLUME as u64 * self.rs as u64 - (at - base), &c)?;
        }
        for r in [&runs, &m] {
            if let Ok((at, _)) = self.place(r, VOLUME as u64 * self.rs as u64) { for b in at / self.bs as u64..(at + self.rs as u64).div_ceil(self.bs as u64) { if !self.dirty.contains(&b) { self.cache.remove(&b); } } }
        }
        Ok(())
    }

    fn commit_all(&mut self) -> R<()> {
        if self.ro { return Ok(()); }
        // (telling a directory can move the data of another file out of its record: look again)
        for _ in 0..4 {
            for ino in core::mem::take(&mut self.copies) {
                let Ok(f) = self.load(ino) else { continue };
                let me = ino as u64 | (f.seq as u64) << 48;
                let names: Vec<Vec<u8>> = f.attrs.iter().filter(|a| a.typ == NAME).map(|a| a.value().to_vec()).collect();
                for k in names { let new = self.key_of(&f, le64(&k, 0), &name_of(&k), k[65]); if let Err(e) = self.tell(me, &new) { if e.contains("space") { return Err(e); } } }
            }
            if self.copies.is_empty() { break; }
        }
        // is the journal large enough? (what gets free now is still in use on the disk)
        let bits = self.bs as u64 * 8;
        let most = self.dirty.len() as u64 + self.frees.iter().map(|x| x.1 / bits + 2).sum::<u64>().min(self.clusters / bits + 1);
        let more = if Self::log_need(most, self.bs as u64) > self.log_size { self.log_space(most)? } else { Vec::new() };
        for (lcn, len) in core::mem::take(&mut self.frees) { self.set_bits(lcn, len, false)?; }
        self.pieces = false;
        if self.dirty.is_empty() { return Ok(()); }
        let runs = self.log.clone();
        if !self.log_ready {
            // Windows' journal has nothing in it, and shall say so
            let mut b = vec![0u8; 8192];
            self.log_read(&runs, 0, &mut b)?;
            if b.iter().any(|x| *x != 0xFF) {
                let ff = vec![0xFFu8; 1 << 18];
                let mut at = 0;
                while at < self.log_size { let n = (self.log_size - at).min(ff.len() as u64) / self.bs as u64 * self.bs as u64; if n == 0 { break; } self.log_write(&runs, at, &ff[..n as usize])?; at += n; }
                self.flush()?;
            }
            for r in &runs { let (a, b) = (r.lcn * self.cs / self.bs as u64, (r.lcn + r.len) * self.cs / self.bs as u64); let l: Vec<u64> = self.cache.range(a..b).map(|x| *x.0).collect(); for x in l { self.cache.remove(&x); } }
            self.log_ready = true;
        }
        let list: Vec<u64> = self.dirty.iter().copied().collect();
        let bs = self.bs as u64;
        let ll = (list.len() as u64 * 8).next_multiple_of(bs);
        let (runs, size) = self.log_with(&runs, self.log_size, &more);
        // (on a full disk it can happen that it does not)
        let fits = Self::log_need(list.len() as u64, bs) <= size;
        let mut h = vec![0u8; self.bs];
        h[..8].copy_from_slice(b"FreeTNU\0");
        put32(&mut h, 8, 1);
        put32(&mut h, 12, list.len() as u32);
        put32(&mut h, 20, self.bs as u32);
        put32(&mut h, 24, more.len() as u32);
        for (i, (lcn, len)) in more.iter().enumerate() { put64(&mut h, 32 + i * 16, *lcn); put64(&mut h, 40 + i * 16, *len); }
        self.log_write(&runs, Self::OURS, &h)?;
        // (never the mark alone: without a journal it is Windows' business)
        self.flush()?;
        self.mark_dirty(true)?;
        if fits {
            let mut b: Vec<u8> = list.iter().flat_map(|x| x.to_le_bytes()).collect();
            b.resize(ll as usize, 0);
            let mut c = check(!0, &b);
            self.log_write(&runs, Self::OURS + bs, &b)?;
            let mut at = Self::OURS + bs + ll;
            for part in list.chunks(64) {
                b.clear();
                for x in part { b.extend_from_slice(&self.cache[x]); }
                // (the mark is on the disk, not in the cache: it is to stay until the end)
                c = check(c, &b);
                self.log_write(&runs, at, &b)?;
                at += b.len() as u64;
            }
            self.flush()?;
            put32(&mut h, 8, 2);
            put32(&mut h, 16, c);
            self.log_write(&runs, Self::OURS, &h)?;
        }
        self.flush()?;
        // in place; the mark of the volume goes away with the last blocks
        let marked = |fs: &Self, r: &[Run]| fs.place(r, VOLUME as u64 * fs.rs as u64).map(|(at, _)| at / bs..(at + fs.rs as u64).div_ceil(bs)).unwrap_or(0..0);
        let (m1, m2) = (marked(self, self.mft_runs()), marked(self, &self.mirror));
        let (list, last): (Vec<u64>, Vec<u64>) = list.into_iter().partition(|b| !m1.contains(b) && !m2.contains(b));
        let mut i = 0;
        let mut b: Vec<u8> = Vec::new();
        while i < list.len() {
            let mut k = 1;
            while i + k < list.len() && k < 256 && list[i + k] == list[i] + k as u64 { k += 1; }
            b.clear();
            for x in &list[i..i + k] { b.extend_from_slice(&self.cache[x]); }
            self.wr(list[i] * bs, &b)?;
            i += k;
        }
        // the first records, one copy after the other
        let (copy, main): (Vec<u64>, Vec<u64>) = last.into_iter().partition(|b| m2.contains(b));
        for l in [copy, main] { if !l.is_empty() { self.flush()?; for x in l { self.wr(x * bs, &self.cache[&x])?; } } }
        self.dirty.clear();
        self.flush()?;
        self.mark_dirty(false)?;
        self.flush()?;
        self.log_write(&runs, Self::OURS, &vec![0xFF; self.bs])?;
        const MAX: usize = 4096;
        if self.cache.len() > MAX { let l: Vec<u64> = self.cache.keys().copied().take(self.cache.len() - MAX / 2).collect(); for x in l { self.cache.remove(&x); } }
        Ok(())
    }

    fn change(&self) -> R<()> { if self.ro { Err("read-only filesystem") } else { Ok(()) } }
}

/// A checksum of our journal.
fn check(mut h: u32, d: &[u8]) -> u32 {
    for c in d.chunks(4) { let mut w = [0u8; 4]; w[..c.len()].copy_from_slice(c); h = (h ^ u32::from_le_bytes(w)).wrapping_mul(0x0100_0193).rotate_left(5); }
    h
}

/// Windows' order of names: as if in capitals, and then as they are.
fn collate(up: &[u16], a: &[u16], b: &[u16]) -> core::cmp::Ordering {
    let u = |c: &u16| up.get(*c as usize).copied().unwrap_or(*c);
    a.iter().map(u).cmp(b.iter().map(u)).then_with(|| a.cmp(b))
}

/// The order of keys that are numbers.
fn numbers(a: &[u8], b: &[u8]) -> core::cmp::Ordering { a.chunks(4).map(|c| le32(c, 0)).cmp(b.chunks(4).map(|c| le32(c, 0))) }

impl DiskFs for Ntfs {
    fn dev(&self) -> usize { self.dev }
    fn name(&self) -> &'static str { "ntfs" }
    fn magic(&self) -> i64 { 0x5346_544e }
    fn read_only(&self) -> bool { self.ro }
    fn root(&self) -> u32 { ROOT }

    fn meta(&mut self, ino: u32) -> R<Meta> {
        let f = self.load(ino)?;
        let s = f.std();
        let ro = le32(s, 32) & A_READONLY != 0;
        let mode = match f.tag() {
            TAG_LINK | TAG_WSL | TAG_MOUNT => S_IFLNK | 0o777,
            _ if f.is_dir() => S_IFDIR | (0o777 & !self.own.dmask) as u16,
            _ => S_IFREG | (0o777 & !self.own.fmask) as u16 & if ro { !0o222 } else { !0 },
        };
        let size = if mode & S_IFMT == S_IFREG { f.get(DATA, &[]).map_or(0, |a| a.size()) } else { 0 };
        let links = if f.is_dir() { 2 } else { f.names().clamp(1, 65000) as u16 };
        Ok(Meta { mode, uid: self.own.uid, gid: self.own.gid, size, t: Times { b: unix_time(le64(s, 0)), m: unix_time(le64(s, 8)), c: unix_time(le64(s, 16)), a: unix_time(le64(s, 24)) }, links, xattr: f.attrs.iter().any(|a| a.typ == DATA && !a.name.is_empty()), fl: 0 })
    }

    fn read_dir(&mut self, ino: u32) -> R<Vec<(String, u32, u8)>> {
        let f = self.load(ino)?;
        Ok(self.entries(&f, &I30)?.iter().filter(|e| e.ino() >= FIRST && e.space() != 2).map(|e| {
            let k = e.key();
            let link = le32(k, 56) & A_REPARSE != 0 && matches!(le32(k, 60), TAG_LINK | TAG_MOUNT | TAG_WSL);
            (text(&e.name()), e.ino(), if link { FT_SYMLINK } else if le32(k, 56) & A_DIR != 0 { FT_DIR } else { FT_REG })
        }).collect())
    }

    fn read_link(&mut self, ino: u32) -> R<String> {
        let f = self.load(ino)?;
        let v = f.get(REPARSE, &[]).ok_or("not a link")?.value();
        if f.tag() == TAG_WSL { return Ok(String::from_utf8_lossy(v.get(12..).unwrap_or(&[])).into_owned()); }
        let base = if f.tag() == TAG_LINK { 20 } else { 16 };
        let take = |o: usize| { let (at, n) = (base + le16(v, o) as usize, le16(v, o + 2) as usize); text(&utf16(v.get(at..at + n).unwrap_or(&[]))) };
        // what is shown, if it says more than nothing
        let shown = take(12);
        let t = if shown.is_empty() { take(8) } else { shown };
        Ok(t.trim_start_matches("\\??\\").replace('\\', "/"))
    }

    fn read_file(&mut self, ino: u32) -> R<Vec<u8>> {
        let f = self.load(ino)?;
        let Some(a) = f.get(DATA, &[]) else { return Ok(Vec::new()) };
        let size = a.size() as usize;
        let mut v = Vec::new();
        v.try_reserve_exact(size.next_multiple_of(self.bs)).map_err(|_| "out of memory")?;
        v.resize(size.next_multiple_of(self.bs), 0);
        self.read_attr(ino, a, 0, &mut v)?;
        v.truncate(size);
        Ok(v)
    }

    fn read_pages(&mut self, ino: u32, idx: u64, buf: &mut [u8]) -> R<()> {
        let f = self.load(ino)?;
        let Some(a) = f.get(DATA, &[]) else { buf.fill(0); return Ok(()) };
        self.read_attr(ino, a, idx * 4096, buf)?;
        let left = a.size().saturating_sub(idx * 4096);
        if left < buf.len() as u64 { buf[left as usize..].fill(0); }
        Ok(())
    }

    fn alloc_inode(&mut self, mode: u16, parent: u32) -> R<u32> {
        self.change()?;
        let p = self.load(parent)?;
        let sec = if p.std().len() >= 72 { le32(p.std(), 52) } else { 0 };
        let n = self.new_record()?;
        let seq = le16(&self.raw_record(n)?, 0x10);
        let dir = mode & S_IFMT == S_IFDIR;
        let now = nt_time(crate::time::now());
        let mut s = vec![0u8; if sec != 0 { 72 } else { 48 }];
        for o in [0, 8, 16, 24] { put64(&mut s, o, now); }
        put32(&mut s, 32, if dir { 0 } else { A_ARCHIVE });
        if sec != 0 { put32(&mut s, 52, sec); }
        let mut f = File { seq, flags: if dir { 3 } else { 1 }, lsn: 0, attrs: vec![Attr::new(STANDARD, &[], s)], more: Vec::new(), list: Vec::new() };
        if sec == 0 {
            // everybody may do everything, as nobody has said otherwise
            let mut d = vec![1u8, 0, 4, 0x80, 0x14, 0, 0, 0, 0x24, 0, 0, 0, 0, 0, 0, 0, 0x34, 0, 0, 0];
            for _ in 0..2 { d.extend_from_slice(&[1, 2, 0, 0, 0, 0, 0, 5, 0x20, 0, 0, 0, 0x20, 2, 0, 0]); }
            d.extend_from_slice(&[2, 0, 0x1C, 0, 1, 0, 0, 0, 0, 3, 0x14, 0, 0xFF, 1, 0x1F, 0, 1, 1, 0, 0, 0, 0, 0, 1, 0, 0, 0, 0]);
            f.attrs.push(Attr::new(SECURITY, &[], d));
        }
        if dir {
            let ibs = 4096u32.max(512);
            let mut r = vec![0u8; 48];
            put32(&mut r, 0, NAME); put32(&mut r, 4, 1); put32(&mut r, 8, ibs);
            r[12] = if ibs as u64 >= self.cs { (ibs as u64 / self.cs) as u8 } else { (ibs / 512) as u8 };
            put32(&mut r, 16, 16); put32(&mut r, 20, 32); put32(&mut r, 24, 32);
            put16(&mut r, 40, 16); put16(&mut r, 44, 2);
            f.attrs.push(Attr::new(INDEX_ROOT, &I30, r));
        } else { f.attrs.push(Attr::new(DATA, &[], Vec::new())); }
        self.store(n, &mut f)?;
        Ok(n)
    }

    fn free_inode(&mut self, ino: u32) -> R<()> {
        self.change()?;
        if ino < FIRST { return Err("a file of the file system"); }
        let mut f = self.load(ino)?;
        let me = ino as u64 | (f.seq as u64) << 48;
        if f.tag() != 0 { self.note_reparse(f.tag(), me, false)?; }
        if let Some(a) = f.get(OBJECT_ID, &[]) { let id = a.value().get(..16).unwrap_or(&[]).to_vec(); self.forget_object(&id)?; }
        for a in &f.attrs { self.release(a.runs()); }
        let l = core::mem::take(&mut f.list);
        self.release(&l);
        for r in core::mem::take(&mut f.more) { self.drop_record(r)?; }
        self.copies.remove(&ino);
        if self.unit.as_ref().is_some_and(|u| u.0 == ino) { self.unit = None; }
        // without attributes
        let b = self.compose(ino, &f, 0, f.seq, 0, &[]);
        self.put_record(ino, b)?;
        self.drop_record(ino)
    }

    fn set_meta(&mut self, ino: u32, mode: u16, _uid: u32, _gid: u32, t: Times, _links: u16) -> R<()> {
        self.change()?;
        let mut f = self.load(ino)?;
        let ro = mode & S_IFMT == S_IFREG && mode & 0o222 == 0;
        f.mark(if ro { A_READONLY } else { 0 }, if ro { 0 } else { A_READONLY });
        if let Some(s) = f.std_mut() {
            put64(s, 8, nt_ns(t.m));
            put64(s, 16, nt_ns(t.c));
            put64(s, 24, nt_ns(t.a));
        }
        self.copies.insert(ino);
        self.store(ino, &mut f)
    }

    fn write_file(&mut self, ino: u32, data: &[u8], from: usize) -> R<()> {
        self.change()?;
        let mut f = self.load(ino)?;
        let i = self.stream(&mut f, &[]);
        self.write_stream(&mut f, i, data, from)?;
        f.mark(A_ARCHIVE, A_COMPRESSED | if f.attrs[i].flags & SPARSE == 0 { A_SPARSE } else { 0 });
        self.unit = None;
        self.copies.insert(ino);
        self.store(ino, &mut f)
    }

    fn write_pages(&mut self, ino: u32, pages: &[(u64, &[u8])], size: u64) -> R<()> {
        self.change()?;
        let mut f = self.load(ino)?;
        let i = self.stream(&mut f, &[]);
        if f.attrs[i].flags & ENCRYPTED != 0 { return Err("encrypted by Windows"); }
        if let Body::In(v) = &f.attrs[i].body {
            if size <= 4096 {
                let mut d = v.clone();
                d.resize(size as usize, 0);
                for (k, p) in pages { let at = (k * 4096) as usize; if at < d.len() { let n = (d.len() - at).min(p.len()); d[at..at + n].copy_from_slice(&p[..n]); } }
                return self.write_file(ino, &d, 0);
            }
            if v.is_empty() { f.attrs[i].body = Body::Out { runs: Vec::new(), size: 0, init: 0, unit: 0 }; } else { let mut a = f.attrs[i].clone(); self.move_out(&mut a)?; f.attrs[i] = a; }
        }
        if f.attrs[i].flags & COMPRESSED != 0 { self.expand(ino, &mut f, i)?; }
        let Body::Out { runs, init, .. } = f.attrs[i].body.clone() else { return Err("a damaged file") };
        let mut runs = runs;
        let mut init = init.min(size);
        let need = size.div_ceil(self.cs);
        self.cut(&mut runs, need);
        // pages in order, those that follow each other together
        let mut order: Vec<&(u64, &[u8])> = pages.iter().filter(|p| p.0 * 4096 < size).collect();
        order.sort_by_key(|p| p.0);
        let mut k = 0;
        while k < order.len() {
            let mut n = 1;
            while k + n < order.len() && n < 256 && order[k + n].0 == order[k].0 + n as u64 { n += 1; }
            let (at, end) = (order[k].0 * 4096, ((order[k].0 + n as u64) * 4096).min(size.next_multiple_of(4096)));
            // what was never written before it is zeros on the disk now
            if init < at {
                let from = init / self.bs as u64 * self.bs as u64;
                let mut b = vec![0u8; self.bs];
                let mut p = from;
                while p < at {
                    let r = run_at(&runs, p / self.cs);
                    let Some(r) = r.filter(|r| r.lcn != HOLE) else { p = (p / self.cs + r.map_or(1, |r| r.len)).saturating_mul(self.cs); continue };
                    let disk = r.lcn * self.cs + p % self.cs;
                    if p < init { self.rd(disk, &mut b)?; b[(init - p) as usize..].fill(0); } else { b.fill(0); }
                    self.write_data(disk, &b)?;
                    p += self.bs as u64;
                }
            }
            let new = self.fill(&mut runs, at / self.cs, end.div_ceil(self.cs).min(need.max(1)))?;
            // clusters larger than a page: the rest of new ones
            for r in new {
                for p in (r.vcn * self.cs..(r.vcn + r.len) * self.cs).step_by(self.bs) {
                    if p >= at && p < end { continue; }
                    let (disk, _) = self.place(&runs, p)?;
                    self.write_data(disk, &vec![0u8; self.bs])?;
                }
            }
            let mut b = Vec::with_capacity(n * 4096);
            for p in &order[k..k + n] { b.extend_from_slice(p.1); b.resize((b.len()).next_multiple_of(4096), 0); }
            let last = (end_of(&runs) * self.cs - at).min(b.len() as u64) as usize;
            self.put(&runs, at, &b[..last])?;
            init = init.max(end.min(size));
            k += n;
        }
        if end_of(&runs) < need { let e = end_of(&runs); push_run(&mut runs, Run { vcn: e, lcn: HOLE, len: need - e }); }
        if runs.iter().any(|r| r.lcn == HOLE) { f.attrs[i].flags |= SPARSE; f.mark(A_SPARSE, 0); }
        // (holes are zeros, written or not)
        while init < size { let Some(r) = run_at(&runs, init.div_ceil(self.cs)).filter(|r| r.lcn == HOLE && init % self.cs == 0) else { break }; init = ((r.vcn + r.len) * self.cs).min(size); }
        let unit = if f.attrs[i].flags & SPARSE != 0 { 4 } else { 0 };
        f.attrs[i].body = Body::Out { runs, size, init, unit };
        f.mark(A_ARCHIVE, A_COMPRESSED);
        self.unit = None;
        self.copies.insert(ino);
        self.store(ino, &mut f)
    }

    fn write_link(&mut self, ino: u32, target: &str) -> R<()> {
        self.change()?;
        let mut f = self.load(ino)?;
        let me = ino as u64 | (f.seq as u64) << 48;
        if f.tag() != 0 { self.note_reparse(f.tag(), me, false)?; }
        let (tag, body) = if target.starts_with('/') {
            // a place in this system: the kind of link that Linux makes on Windows
            let mut b = vec![2u8, 0, 0, 0];
            b.extend_from_slice(target.as_bytes());
            (TAG_WSL, b)
        } else {
            let t = bytes16(&target.replace('/', "\\").encode_utf16().collect::<Vec<u16>>());
            let mut b = vec![0u8; 12];
            put16(&mut b, 0, t.len() as u16); put16(&mut b, 2, t.len() as u16);
            put16(&mut b, 4, 0); put16(&mut b, 6, t.len() as u16);
            put32(&mut b, 8, 1); // relative
            b.extend_from_slice(&t); b.extend_from_slice(&t);
            (TAG_LINK, b)
        };
        let mut v = vec![0u8; 8];
        put32(&mut v, 0, tag); put16(&mut v, 4, body.len() as u16);
        v.extend_from_slice(&body);
        f.attrs.retain(|a| a.typ != REPARSE);
        f.attrs.push(Attr::new(REPARSE, &[], v));
        f.mark(A_REPARSE, 0);
        self.copies.insert(ino);
        self.store(ino, &mut f)?;
        self.note_reparse(tag, me, true)
    }

    /// (a directory's own names say where it is: write_dir does not ask)
    fn parent(&mut self, ino: u32) -> R<u32> { Ok(ino) }

    fn write_dir(&mut self, ino: u32, _parent: u32, entries: &[(String, u32, u8)]) -> R<()> {
        self.change()?;
        let mut f = self.load(ino)?;
        let me = ino as u64 | (f.seq as u64) << 48;
        let want: BTreeMap<&str, u32> = entries.iter().map(|e| (e.0.as_str(), e.1)).collect();
        let old = self.entries(&f, &I30)?;
        let mut keep: Vec<Entry> = Vec::with_capacity(entries.len() + 8);
        let mut have: BTreeSet<String> = BTreeSet::new();
        let mut long: BTreeSet<u32> = BTreeSet::new();
        let (mut short, mut gone): (Vec<Entry>, Vec<Entry>) = (Vec::new(), Vec::new());
        for e in old {
            if e.ino() < FIRST { keep.push(e); continue; }
            if e.space() == 2 { short.push(e); continue; }
            let n = text(&e.name());
            if want.get(n.as_str()) == Some(&e.ino()) && !have.contains(&n) { have.insert(n); if e.space() == 1 { long.insert(e.ino()); } keep.push(e); } else { gone.push(e); }
        }
        // the short name goes with the long one
        for e in short { if long.contains(&e.ino()) { keep.push(e); } else { gone.push(e); } }
        for e in gone {
            // (its record may be free already)
            if self.reference(e.ino()).ok() != Some(e.child()) { continue; }
            let Ok(mut c) = self.load(e.ino()) else { continue };
            let n = c.attrs.len();
            let (name, space) = (e.name(), e.space());
            c.attrs.retain(|a| !(a.typ == NAME && le64(a.value(), 0) == me && a.value().get(65) == Some(&space) && name_of(a.value()) == name));
            if c.attrs.len() != n { self.store(e.ino(), &mut c)?; }
        }
        for (n, c) in &want {
            if have.contains(*n) { continue; }
            let name: Vec<u16> = n.encode_utf16().collect();
            if name.len() > 255 { return Err("a name that is too long"); }
            let mut cf = self.load(*c)?;
            let key = self.key_of(&cf, me, &name, 0);
            cf.attrs.push(Attr::new(NAME, &[], key.clone()));
            self.store(*c, &mut cf)?;
            keep.push(Entry::new(*c as u64 | (cf.seq as u64) << 48, &key));
        }
        let up = core::mem::take(&mut self.upcase);
        keep.sort_by_cached_key(|e| { let n = e.name(); (n.iter().map(|c| up[*c as usize]).collect::<Vec<u16>>(), n) });
        self.upcase = up;
        self.build(&mut f, &I30, keep)?;
        self.store(ino, &mut f)
    }

    fn read_xattrs(&mut self, ino: u32) -> R<Vec<(String, Vec<u8>)>> {
        let f = self.load(ino)?;
        let mut out = Vec::new();
        for a in f.attrs.iter().filter(|a| a.typ == DATA && !a.name.is_empty() && a.size() <= 65536 && a.flags & ENCRYPTED == 0) {
            let mut v = vec![0u8; (a.size() as usize).next_multiple_of(self.bs)];
            self.read_attr(u32::MAX, a, 0, &mut v)?;
            self.unit = None;
            v.truncate(a.size() as usize);
            out.push((alloc::format!("user.{}", text(&a.name)), v));
        }
        Ok(out)
    }

    fn write_xattrs(&mut self, ino: u32, list: &[(String, Vec<u8>)]) -> R<()> {
        self.change()?;
        let mut f = self.load(ino)?;
        let mut gone = Vec::new();
        f.attrs.retain(|a| {
            // (streams too large for an attribute were never shown)
            let ours = a.typ == DATA && !a.name.is_empty() && a.size() <= 65536 && a.flags & ENCRYPTED == 0;
            if ours && !list.iter().any(|x| x.0.strip_prefix("user.") == Some(text(&a.name).as_str())) { gone.extend_from_slice(a.runs()); return false; }
            true
        });
        self.release(&gone);
        for (n, v) in list {
            let Some(n) = n.strip_prefix("user.") else { continue };
            let name: Vec<u16> = n.encode_utf16().collect();
            if name.is_empty() || name.len() > 255 { return Err("a name that is too long"); }
            let i = self.stream(&mut f, &name);
            self.write_stream(&mut f, i, v, 0)?;
        }
        self.store(ino, &mut f)
    }

    fn commit(&mut self) -> R<()> { self.commit_all() }
    fn pending(&self) -> usize { self.dirty.len() * self.bs }

    fn space(&mut self) -> Space {
        let free = self.count_free();
        Space { bs: self.cs, blocks: self.clusters, free, inodes: self.records() + free * self.cs / self.rs as u64, free_inodes: free * self.cs / self.rs as u64 }
    }

    fn describe(&self) -> String {
        alloc::format!("fs=ntfs\nuuid={:016X}\nlabel={}\nblock_size={}\nblocks={}\n", self.serial, self.label, self.cs, self.clusters)
    }
}
