//! UDF, the file system of DVDs and Blu-ray discs, of what Windows writes on
//! discs and of its installation images: read only, versions 1.02 to 2.60.
//!
//! `Id` is (part of the disc, block of the file's entry).
use super::diskfs::{Space, R};
use super::ext2::{Meta, S_IFDIR, S_IFLNK, S_IFREG};
use super::reader::{Id, Reader, Source};
use super::vfs::Times;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const BAD: &str = "damaged (UDF)";
const DIR_MAX: u64 = 64 << 20;

fn le16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }
fn le32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
fn le64(b: &[u8], o: usize) -> u64 { le32(b, o) as u64 | (le32(b, o + 4) as u64) << 32 }

/// Is it written so? The mark lies behind ISO 9660's descriptors, or where they would be.
pub fn probe(src: &dyn Source, dev: usize) -> bool {
    let mut b = [0u8; 2048];
    for i in 16..32u64 {
        if !src.read(dev, i * 2048, &mut b) { return false; }
        if b[1..4] == *b"NSR" { return true; }
        if ![b"CD001", b"BEA01", b"BOOT2"].iter().any(|m| b[1..6] == **m) { return false; }
    }
    false
}

/// A descriptor: of this kind, and whole?
fn sound(b: &[u8], tag: u16) -> bool {
    if b.len() < 16 || le16(b, 0) != tag { return false; }
    (0..16).filter(|i| *i != 4).fold(0u8, |s, i| s.wrapping_add(b[i])) == b[4]
}

/// How the blocks of a part of the disc are found.
enum Part {
    /// from this block on
    Plain(u64, u64),
    /// a file with blocks has them (version 2.50: names and entries lie apart from the data)
    Meta(Arc<Vec<Ext>>),
    /// a table says where each one is now (discs written once, bit by bit)
    Table(Vec<u32>, usize),
}

/// A piece of a file: its first byte, its length, and where it is (None: zeros).
#[derive(Clone, Copy)]
struct Ext { off: u64, len: u64, at: Option<(u16, u32)> }

struct File { kind: u8, mode: u16, uid: u32, gid: u32, links: u16, size: u64, time: u64, /** the data themselves, or where they are */ body: Result<Vec<u8>, Arc<Vec<Ext>>> }

pub struct Udf {
    src: Box<dyn Source>, dev: usize, bs: u64, parts: Vec<Part>, root: (u16, u32), label: String, version: u16, blocks: u64,
    near: VecDeque<(Id, Arc<File>)>,
}

impl Udf {
    pub fn mount(src: Box<dyn Source>, dev: usize) -> R<Udf> {
        // the anchor: block 256 (of 2048 bytes on discs, of the disk's own elsewhere)
        let mut found = None;
        for bs in [2048u64, 512, 1024, 4096] {
            let mut b = vec![0u8; bs as usize];
            if src.read(dev, 256 * bs, &mut b) && sound(&b, 2) && le32(&b, 12) == 256 { found = Some((bs, b)); break; }
        }
        let (bs, a) = found.ok_or("no UDF volume")?;
        let mut f = Udf { src, dev, bs, parts: Vec::new(), root: (0, 0), label: String::new(), version: 0, blocks: 0, near: VecDeque::new() };
        // the descriptors, and the same once more
        let mut last = Err(BAD);
        for o in [16, 24] {
            last = f.volume(le32(&a, o + 4) as u64, le32(&a, o) as u64 / bs);
            if last.is_ok() { break; }
        }
        last?;
        Ok(f)
    }
    pub fn label(&self) -> &str { &self.label }

    fn read(&self, at: u64, n: usize) -> R<Vec<u8>> {
        let mut b = Vec::new();
        b.try_reserve_exact(n).map_err(|_| "out of memory")?;
        b.resize(n, 0);
        if self.src.read(self.dev, at, &mut b) { Ok(b) } else { Err("cannot be read") }
    }

    fn volume(&mut self, mut at: u64, blocks: u64) -> R<()> {
        let mut logical: Option<Vec<u8>> = None;
        let mut plain: Vec<(u16, u64, u64)> = Vec::new();
        let (mut i, mut end) = (0, blocks.min(4096));
        while i < end {
            let b = self.read((at + i) * self.bs, self.bs as usize)?;
            i += 1;
            match le16(&b, 0) {
                // (elsewhere it goes on)
                3 if sound(&b, 3) && le32(&b, 20) != 0 => { at = le32(&b, 24) as u64; end = (le32(&b, 20) as u64 / self.bs).min(4096); i = 0; if at == 0 { break; } }
                5 if sound(&b, 5) => { plain.retain(|p| p.0 != le16(&b, 22)); plain.push((le16(&b, 22), le32(&b, 188) as u64, le32(&b, 192) as u64)); }
                6 if sound(&b, 6) => if logical.as_ref().is_none_or(|l| le32(l, 16) <= le32(&b, 16)) { logical = Some(b); },
                8 | 0 => break,
                _ => {}
            }
        }
        let l = logical.ok_or(BAD)?;
        if le32(&l, 212) as u64 != self.bs { return Err("blocks of another size (UDF)"); }
        self.label = text(&l[84..212]);
        self.version = le16(&l, 216 + 24);
        self.blocks = plain.iter().map(|p| p.2).sum();
        let base = |n: u16| plain.iter().find(|p| p.0 == n).map(|p| (p.1, p.2)).ok_or(BAD);
        self.parts.clear();
        let (n, mut o) = (le32(&l, 268) as usize, 440usize);
        for _ in 0..n.min(16) {
            let len = l.get(o + 1).copied().ok_or(BAD)? as usize;
            let m = l.get(o..o + len).ok_or(BAD)?;
            let of = |f: &Udf, n: u16| -> R<usize> { let (s, _) = base(n)?; f.parts.iter().position(|p| matches!(p, Part::Plain(a, _) if *a == s)).ok_or(BAD) };
            let p = match m[0] {
                1 if len >= 6 => { let (a, b) = base(le16(m, 4))?; Part::Plain(a, b) }
                2 if len >= 64 && m[5..].starts_with(b"*UDF Metadata Partition") => {
                    let at = of(self, le16(m, 38))?;
                    let e = self.file((at as u64, le32(m, 40) as u64)).or_else(|_| self.file((at as u64, le32(m, 44) as u64)))?;
                    match &e.body { Err(l) => Part::Meta(l.clone()), Ok(_) => return Err(BAD) }
                }
                2 if len >= 64 && m[5..].starts_with(b"*UDF Virtual Partition") => {
                    let at = of(self, le16(m, 38))?;
                    let Part::Plain(start, _) = self.parts[at] else { return Err(BAD) };
                    // its table is the file whose entry was written last
                    let size = (self.src.size(self.dev) / self.bs).max(start + 1);
                    let mut t = None;
                    for back in 1..64u64 {
                        let Some(b) = size.checked_sub(back).filter(|b| *b > start) else { break };
                        if let Ok(f) = self.file((at as u64, b - start)) { if matches!(f.kind, 0 | 248) { t = Some(f); break; } }
                    }
                    let t = t.ok_or("its table is not there (UDF)")?;
                    let b = self.all(&t)?;
                    let (from, to) = if t.kind == 248 { (le16(&b, 0) as usize, b.len()) } else { (0, b.len().saturating_sub(36)) };
                    Part::Table(b.get(from..to).ok_or(BAD)?.chunks_exact(4).map(|c| le32(c, 0)).collect(), at)
                }
                // (rewritable discs: what was put elsewhere because of a fault is not looked for)
                2 if len >= 64 && m[5..].starts_with(b"*UDF Sparable Partition") => { let (a, b) = base(le16(m, 38))?; Part::Plain(a, b) }
                _ => return Err("a kind of partition that is not known (UDF)"),
            };
            self.parts.push(p);
            o += len;
        }
        // the set of files, and its root
        let (block, part) = (le32(&l, 248 + 4), le16(&l, 248 + 8));
        let b = self.block((part, block))?;
        if !sound(&b, 256) { return Err(BAD); }
        self.root = (le16(&b, 400 + 8), le32(&b, 400 + 4));
        Ok(())
    }

    /// Where a block is on the disc, and how many follow it there.
    fn place(&self, at: (u16, u32)) -> R<(u64, u64)> {
        match self.parts.get(at.0 as usize).ok_or(BAD)? {
            Part::Plain(s, n) => if (at.1 as u64) < *n { Ok((s + at.1 as u64, n - at.1 as u64)) } else { Err(BAD) },
            Part::Meta(l) => {
                let off = at.1 as u64 * self.bs;
                let e = l.iter().find(|e| e.off <= off && off < e.off + e.len).ok_or(BAD)?;
                let (p, b) = e.at.ok_or(BAD)?;
                let k = (off - e.off) / self.bs;
                let (d, n) = self.place((p, b + k as u32))?;
                Ok((d, n.min(e.len.div_ceil(self.bs) - k)))
            }
            Part::Table(t, p) => { let b = *t.get(at.1 as usize).ok_or(BAD)?; Ok((self.place((*p as u16, b))?.0, 1)) }
        }
    }
    fn block(&self, at: (u16, u32)) -> R<Vec<u8>> { self.read(self.place(at)?.0 * self.bs, self.bs as usize) }

    /// The entry of a file.
    fn file(&mut self, id: Id) -> R<Arc<File>> {
        if let Some(f) = self.near.iter().find(|f| f.0 == id) { return Ok(f.1.clone()); }
        let part = id.0 as u16;
        let mut b = self.block((part, id.1 as u32))?;
        // (a place that says where the entry is now)
        for _ in 0..8 { if sound(&b, 259) { b = self.block((le16(&b, 36 + 8), le32(&b, 36 + 4)))?; } else { break; } }
        let big = sound(&b, 266);
        if !big && !sound(&b, 261) { return Err(BAD); }
        let (ea, ad) = if big { (le32(&b, 208), le32(&b, 212)) } else { (le32(&b, 168), le32(&b, 172)) };
        let from = (if big { 216 } else { 176 }) + ea as usize;
        let desc = b.get(from..from + ad as usize).ok_or(BAD)?.to_vec();
        let (size, how) = (le64(&b, 56), le16(&b, 34) & 7);
        let kind = b[27];
        // five bits for each of owner, group, others: x w r, then two we do not have
        let p = le32(&b, 44);
        let flags = le16(&b, 34);
        let mut mode = ((p >> 10 & 7) << 6 | (p >> 5 & 7) << 3 | p & 7) as u16 | (flags & 0x40) << 5 | (flags & 0x80) << 3 | (flags & 0x100) << 1;
        // (many write no rights at all: then everybody reads)
        if mode & 0o444 == 0 { mode |= if kind == 4 { 0o555 } else { 0o444 }; }
        mode |= match kind { 4 => S_IFDIR, 12 => S_IFLNK, 6 => 0x6000, 7 => 0x2000, 9 => 0x1000, 10 => 0xC000, _ => S_IFREG };
        let id32 = |o: usize| { let v = le32(&b, o); if v == !0 { 0 } else { v } };
        let body = if how == 3 { Ok(desc) } else { Err(Arc::new(self.extents(desc, how, part)?)) };
        let f = Arc::new(File { kind, mode, uid: id32(36), gid: id32(40), links: le16(&b, 48).max(1), size, time: time(&b[if big { 92 } else { 84 }..]), body });
        if self.near.len() >= 256 { self.near.pop_front(); }
        self.near.push_back((id, f.clone()));
        Ok(f)
    }

    fn extents(&self, mut d: Vec<u8>, how: u16, part: u16) -> R<Vec<Ext>> {
        let w = match how { 0 => 8, 1 => 16, _ => return Err(BAD) };
        let (mut v, mut off, mut o, mut hops) = (Vec::new(), 0u64, 0usize, 0);
        while o + w <= d.len() {
            let (l, b, p) = (le32(&d, o), le32(&d, o + 4), if how == 0 { part } else { le16(&d, o + 8) });
            o += w;
            let len = (l & 0x3FFF_FFFF) as u64;
            if len == 0 { break; }
            if l >> 30 == 3 {
                // the list goes on there
                hops += 1;
                if hops > 100_000 { return Err(BAD); }
                let b = self.block((p, b))?;
                if !sound(&b, 258) { return Err(BAD); }
                d = b.get(24..24 + le32(&b, 20) as usize).ok_or(BAD)?.to_vec();
                o = 0;
                continue;
            }
            v.push(Ext { off, len, at: (l >> 30 == 0).then_some((p, b)) });
            off += len;
        }
        Ok(v)
    }

    /// The pieces on the disc of `len` bytes from `off` on; None: zeros.
    fn pieces(&self, l: &[Ext], off: u64, len: u64) -> R<Vec<(Option<u64>, usize)>> {
        let (mut v, mut at, end) = (Vec::new(), off, off + len);
        let mut i = l.partition_point(|e| e.off + e.len <= off);
        while at < end {
            let Some(e) = l.get(i) else { v.push((None, (end - at) as usize)); break };
            let n = (e.off + e.len - at).min(end - at);
            let Some((p, b)) = e.at else { v.push((None, n as usize)); at += n; i += 1; continue };
            let (k, skip) = ((at - e.off) / self.bs, (at - e.off) % self.bs);
            let (d, run) = self.place((p, b + k as u32))?;
            let n = n.min(run * self.bs - skip);
            v.push((Some(d * self.bs + skip), n as usize));
            at += n;
            if at >= e.off + e.len { i += 1; }
        }
        Ok(v)
    }

    fn part_of(&self, f: &File, off: u64, buf: &mut [u8]) -> R<()> {
        let left = f.size.saturating_sub(off).min(buf.len() as u64) as usize;
        buf[left..].fill(0);
        let buf = &mut buf[..left];
        match &f.body {
            Ok(b) => { buf.copy_from_slice(b.get(off as usize..off as usize + left).ok_or(BAD)?); Ok(()) }
            Err(l) => {
                let mut o = 0;
                for (at, n) in self.pieces(l, off, left as u64)? {
                    match at { Some(a) => if !self.src.read(self.dev, a, &mut buf[o..o + n]) { return Err("cannot be read"); }, None => buf[o..o + n].fill(0) }
                    o += n;
                }
                Ok(())
            }
        }
    }
    fn all(&self, f: &File) -> R<Vec<u8>> {
        if f.size > DIR_MAX { return Err(BAD); }
        let mut b = vec![0u8; f.size as usize];
        self.part_of(f, 0, &mut b)?;
        Ok(b)
    }

    /// The names of a directory: what each one is (bit 1: a directory, 3: the one above), and where.
    fn names(&mut self, id: Id) -> R<Vec<(u8, String, Id)>> {
        let f = self.file(id)?;
        if f.kind != 4 { return Err("not a directory"); }
        let b = self.all(&f)?;
        let (mut v, mut o) = (Vec::new(), 0usize);
        while o + 38 <= b.len() {
            if !sound(&b[o..], 257) { return Err(BAD); }
            let (n, extra) = (b[o + 19] as usize, le16(&b, o + 36) as usize);
            let name = b.get(o + 38 + extra..o + 38 + extra + n).ok_or(BAD)?;
            // (4: taken away)
            if b[o + 18] & 4 == 0 { v.push((b[o + 18], dchars(name), (le16(&b, o + 20 + 8) as u64, le32(&b, o + 20 + 4) as u64))); }
            o += (38 + extra + n + 3) & !3;
        }
        Ok(v)
    }
}

/// A name: its first byte says how wide the characters are.
fn dchars(b: &[u8]) -> String {
    match b.first() {
        Some(16) | Some(255) => char::decode_utf16(b[1..].chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('_')).collect(),
        Some(_) => b[1..].iter().map(|c| *c as char).collect(),
        None => String::new(),
    }
}
/// A text in a field: its last byte says how long it is.
fn text(b: &[u8]) -> String {
    let n = (*b.last().unwrap_or(&0) as usize).min(b.len() - 1);
    String::from(dchars(&b[..n]).trim())
}
/// Seconds since 1970 of a time (12 bytes), whose zone is in minutes.
fn time(b: &[u8]) -> u64 {
    if b.len() < 12 || !(1..=12).contains(&b[4]) || b[5] == 0 { return 0; }
    let z = (le16(b, 0) & 0xFFF) as i64;
    let z = if z == 0x801 { 0 } else if z >= 0x800 { z - 0x1000 } else { z };
    let (y, m, d) = (le16(b, 2) as i16 as i64, b[4] as i64, b[5] as i64);
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719_468;
    (days * 86400 + b[6] as i64 * 3600 + b[7] as i64 * 60 + b[8] as i64 - z * 60).max(0) as u64
}

impl Reader for Udf {
    fn name(&self) -> &'static str { "udf" }
    fn magic(&self) -> i64 { 0x1501_3346 }
    fn root(&self) -> Id { (self.root.0 as u64, self.root.1 as u64) }

    fn meta(&mut self, id: Id) -> R<Meta> {
        let f = self.file(id)?;
        let size = match f.kind { 4 => 0, 12 => self.read_link(id)?.len() as u64, 6 | 7 | 9 | 10 => 0, _ => f.size };
        Ok(Meta { mode: f.mode, uid: f.uid, gid: f.gid, size, t: Times::secs(f.time), links: f.links, xattr: false, fl: 0 })
    }

    fn read_dir(&mut self, id: Id) -> R<Vec<(String, Id, u8)>> {
        let mut v = Vec::new();
        for (flags, n, to) in self.names(id)? {
            if flags & 8 != 0 || n.is_empty() || n == "." || n == ".." || n.contains('/') || n.contains('\0') { continue; }
            let t = if flags & 2 != 0 { 2 } else { match self.file(to).map(|f| f.kind) { Ok(12) => 7, Ok(6) => 4, Ok(7) => 3, Ok(9) => 5, Ok(10) => 6, _ => 1 } };
            v.push((n, to, t));
        }
        Ok(v)
    }

    fn parent(&mut self, id: Id) -> R<Id> { self.names(id)?.iter().find(|n| n.0 & 8 != 0).map(|n| n.2).ok_or(BAD) }

    fn read_link(&mut self, id: Id) -> R<String> {
        let f = self.file(id)?;
        if f.kind != 12 || f.size > 8192 { return Err("not a link"); }
        let b = self.all(&f)?;
        let (mut t, mut o) = (String::new(), 0usize);
        while o + 4 <= b.len() {
            let n = b[o + 1] as usize;
            let part = b.get(o + 4..o + 4 + n).ok_or(BAD)?;
            if !t.is_empty() && !t.ends_with('/') { t.push('/'); }
            match b[o] { 1 | 2 => { t.clear(); t.push('/'); } 3 => t.push_str(".."), 4 => t.push('.'), 5 => t.push_str(&dchars(part)), _ => {} }
            o += 4 + n;
        }
        Ok(t)
    }

    fn read_at(&mut self, id: Id, off: u64, buf: &mut [u8]) -> R<()> { let f = self.file(id)?; self.part_of(&f, off, buf) }

    fn where_is(&mut self, id: Id, off: u64, len: usize) -> Option<Vec<(usize, u64, usize)>> {
        let f = self.file(id).ok()?;
        // (what is behind the end is not zeros on the disc)
        if f.size < off + len as u64 { return None; }
        let Err(l) = &f.body else { return None };
        self.pieces(l, off, len as u64).ok()?.into_iter().map(|(a, n)| Some((self.dev, a?, n))).collect()
    }

    // (it is in an extended attribute, which nobody writes)
    fn read_dev(&mut self, _: Id) -> R<u32> { Ok(0) }
    fn read_xattrs(&mut self, _: Id) -> R<Vec<(String, Vec<u8>)>> { Ok(Vec::new()) }
    fn space(&mut self) -> Space { Space { bs: self.bs, blocks: self.blocks, free: 0, inodes: 0, free_inodes: 0 } }
    fn describe(&self) -> String { format!("UDF {:x}.{:02x}, label \"{}\"", self.version >> 8, self.version & 0xFF, self.label) }
}
