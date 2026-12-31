//! XFS, read only: versions 4 and 5 of the format, as Linux makes them.
//!
//! The disk is divided into allocation groups; a file is an inode whose number
//! says where it is. Its data are extents (in the inode, or in a tree of
//! blocks), and so are the blocks of directories and of extended attributes.
//! All numbers are big-endian. Version 5 has checksums on its own blocks:
//! what does not fit is an error, not a guess.
//!
//! Changes go through a journal, which is not replayed here: a disk that was
//! not unmounted is shown as it is in its places, and the log says so.
use super::diskfs::{Space, R};
use super::ext2::{Meta, FT_BLK, FT_CHR, FT_DIR, FT_FIFO, FT_REG, FT_SOCK, FT_SYMLINK, FT_UNKNOWN, S_IFDIR, S_IFLNK, S_IFMT, S_IFREG};
use super::reader::{crc32c_on, Id, Reader, Source};
use super::vfs::{ns_of, Times};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const BAD: &str = "damaged (XFS)";
/// Directories have their names below this offset; the rest is for looking up.
const LEAF_AT: u64 = 1 << 35;

fn be16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_be_bytes([x[0], x[1]])) }
fn be32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_be_bytes([x[0], x[1], x[2], x[3]])) }
fn be64(b: &[u8], o: usize) -> u64 { (be32(b, o) as u64) << 32 | be32(b, o + 4) as u64 }

pub fn probe(head: &[u8]) -> bool { head.starts_with(b"XFSB") }

/// The checksum of a block, whose own place counts as zeros.
fn sound(b: &[u8], at: usize) -> bool {
    let c = crc32c_on(crc32c_on(crc32c_on(!0, &b[..at]), &[0; 4]), &b[at + 4..]);
    b[at..at + 4] == (!c).to_le_bytes()
}

/// Blocks of a file: first one, where (file system's number), how many;
/// reserved but never written ones read as zeros.
#[derive(Clone, Copy)]
struct Ext { off: u64, at: u64, len: u64, unwritten: bool }

impl Ext {
    fn parse(b: &[u8]) -> Ext {
        let (a, c) = (be64(b, 0), be64(b, 8));
        Ext { off: a >> 9 & ((1 << 54) - 1), at: (a & 511) << 43 | c >> 21, len: c & ((1 << 21) - 1), unwritten: a >> 63 != 0 }
    }
}

struct Inode { raw: Vec<u8>, head: usize }

impl Inode {
    fn mode(&self) -> u16 { be16(&self.raw, 2) }
    fn size(&self) -> u64 { be64(&self.raw, 56) }
    fn flags2(&self) -> u64 { if self.head == 176 { be64(&self.raw, 120) } else { 0 } }
    fn large(&self) -> bool { self.flags2() & 16 != 0 }
    fn fork(&self, attr: bool) -> &[u8] {
        let f = self.head + self.raw[82] as usize * 8;
        if attr { if f > self.head { self.raw.get(f..).unwrap_or(&[]) } else { &[] } } else { &self.raw[self.head..if f > self.head { f.min(self.raw.len()) } else { self.raw.len() }] }
    }
    fn format(&self, attr: bool) -> u8 { self.raw[if attr { 83 } else { 5 }] }
    fn count(&self, attr: bool) -> u64 {
        match (attr, self.large()) { (false, false) => be32(&self.raw, 76) as u64, (false, true) => be64(&self.raw, 24), (true, false) => be16(&self.raw, 80) as u64, (true, true) => be32(&self.raw, 76) as u64 }
    }
}

pub struct Xfs {
    src: Box<dyn Source>, dev: usize,
    bs: usize, blocks: u64, ag_blocks: u64, ag_log: u32, isize: usize, ino_log: u32, root: u64, dir_bs: usize,
    /// version 5; directories know the types of their files; numbers of 64 bits for time
    v5: bool, types: bool,
    logged: u64, uuid: [u8; 16], label: String,
    /// extents of the files used last
    maps: Vec<(u64, bool, Arc<Vec<Ext>>)>,
}

impl Xfs {
    pub fn mount(src: Box<dyn Source>, dev: usize) -> R<Xfs> {
        let mut b = vec![0u8; 512];
        if !src.read(dev, 0, &mut b) { return Err("cannot read the superblock"); }
        if !probe(&b) { return Err("no XFS here"); }
        let (bs, ver, sect, isize) = (be32(&b, 4) as usize, be16(&b, 100), be16(&b, 102) as usize, be16(&b, 104) as usize);
        let v5 = ver & 15 == 5;
        if !(4..=5).contains(&(ver & 15)) { return Err("a version of XFS from before 1998"); }
        if !(512..=65536).contains(&bs) || !bs.is_power_of_two() || !(256..=2048).contains(&isize) || !isize.is_power_of_two() || isize > bs || !(512..=32768).contains(&sect) || !sect.is_power_of_two() || b[192] > 7 { return Err(BAD); }
        if v5 {
            let mut s = vec![0u8; sect];
            if !src.read(dev, 0, &mut s) || !sound(&s, 224) { return Err("the superblock is damaged"); }
            if be32(&b, 216) & !0x1FF != 0 { return Err("made by a newer XFS, with features not known here"); }
        }
        let (ag_blocks, ag_log, inop) = (be32(&b, 84) as u64, b[124] as u32, b[123] as u32);
        if ag_blocks == 0 || ag_log > 31 || 1u64 << ag_log < ag_blocks || inop > 8 || be32(&b, 88) == 0 { return Err(BAD); }
        let types = if v5 { be32(&b, 216) & 1 != 0 } else { ver & 0x8000 != 0 && be32(&b, 200) & 0x200 != 0 };
        let mut uuid = [0; 16];
        uuid.copy_from_slice(&b[32..48]);
        let label = String::from_utf8_lossy(&b[108..120]).trim_end_matches(['\0', ' ']).into();
        let x = Xfs { src, dev, bs, blocks: be64(&b, 8), ag_blocks, ag_log, isize, ino_log: inop, root: be64(&b, 56), dir_bs: bs << b[192], v5, types, logged: be32(&b, 96) as u64, uuid, label, maps: Vec::new() };
        if x.unclean(be64(&b, 48)) == Some(true) { x.src.say("XFS: the disk was not unmounted by the system that wrote it. Its journal is not replayed: the last changes can be missing (Linux completes them when it mounts the disk)"); }
        Ok(x)
    }

    fn byte(&self, fsb: u64) -> R<u64> {
        let b = (fsb >> self.ag_log) * self.ag_blocks + (fsb & ((1 << self.ag_log) - 1));
        if b >= self.blocks { return Err(BAD); }
        Ok(b * self.bs as u64)
    }

    fn rd(&self, off: u64, buf: &mut [u8]) -> R<()> { if self.src.read(self.dev, off, buf) { Ok(()) } else { Err("read error") } }

    /// Is something in the journal that is not in its place? The end of the
    /// journal is where the number of the round changes; before it is the last
    /// record, which says that the disk was unmounted, or not. (None: the
    /// journal is on another disk or cannot be understood.)
    fn unclean(&self, start: u64) -> Option<bool> {
        if start == 0 { return None; }
        let (at, n) = (self.byte(start).ok()?, self.logged * (self.bs as u64 / 512));
        let sector = |i: u64| { let mut b = [0u8; 512]; self.src.read(self.dev, at + i * 512, &mut b).then_some(b) };
        let round = |b: &[u8; 512]| if be32(b, 0) == 0xFEED_BABE { be32(b, 4) } else { be32(b, 0) };
        let (first, last) = (round(&sector(0)?), round(&sector(n - 1)?));
        let mut end = n;
        if first != last {
            let (mut lo, mut hi) = (0, n - 1);
            while hi - lo > 1 { let m = (lo + hi) / 2; if round(&sector(m)?) == first { lo = m; } else { hi = m; } }
            end = hi;
        }
        // (records are 256 KiB long at most)
        for back in 1..=(1200u64.min(n)) {
            let i = (end + n - back) % n;
            let b = sector(i)?;
            if be32(&b, 0) != 0xFEED_BABE { continue; }
            // one operation: "unmounted"
            let size = be32(&b, 12) as u64;
            let heads = if be32(&b, 8) & 2 != 0 { (size.div_ceil(32768)).max(1) } else { 1 };
            let o = sector((i + heads) % n)?;
            return Some(!(be32(&b, 40) == 1 && o[9] & 0x20 != 0));
        }
        None
    }

    fn inode(&self, ino: u64) -> R<Inode> {
        let per = self.ino_log;
        let block = ino >> per;
        let at = self.byte(block)? + (ino & ((1 << per) - 1)) * self.isize as u64;
        let mut raw = vec![0u8; self.isize];
        self.rd(at, &mut raw)?;
        if &raw[..2] != b"IN" { return Err(BAD); }
        let v3 = raw[4] == 3;
        if v3 && (!sound(&raw, 100) || be64(&raw, 152) != ino) { return Err("an inode is damaged (XFS)"); }
        Ok(Inode { head: if v3 { 176 } else { 100 }, raw })
    }

    /// A block of the tree of a file's extents: its level, numbers and where the entries begin.
    fn tree_block(&self, at: u64, buf: &mut [u8]) -> R<(u16, usize, usize)> {
        self.rd(self.byte(at)?, buf)?;
        let head = match &buf[..4] { b"BMAP" => 24, b"BMA3" => 72, _ => return Err(BAD) };
        if head == 72 && !sound(buf, 64) { return Err("a block of an extent tree is damaged (XFS)"); }
        Ok((be16(buf, 4), be16(buf, 6) as usize, head))
    }

    fn extents(&mut self, ino: u64, i: &Inode, attr: bool) -> R<Arc<Vec<Ext>>> {
        if let Some(p) = self.maps.iter().position(|m| m.0 == ino && m.1 == attr) { let m = self.maps.remove(p); let r = m.2.clone(); self.maps.push(m); return Ok(r); }
        let f = i.fork(attr);
        let mut v: Vec<Ext> = Vec::new();
        match i.format(attr) {
            2 => { for k in 0..i.count(attr) as usize { v.push(Ext::parse(f.get(k * 16..k * 16 + 16).ok_or(BAD)?)); } }
            3 => {
                // down on the left side, then along the leaves
                let max = (f.len() - 4) / 16;
                let mut at = be64(f, 4 + max * 8);
                if be16(f, 2) == 0 { return Err(BAD); }
                let mut b = vec![0u8; self.bs];
                let mut level = be16(f, 0);
                loop {
                    let (l, n, head) = self.tree_block(at, &mut b)?;
                    if l + 1 != level || n == 0 { return Err(BAD); }
                    level = l;
                    if l == 0 { break; }
                    at = be64(&b, head + (self.bs - head) / 16 * 8);
                }
                let total = i.count(attr) as usize;
                v.try_reserve(total.min(1 << 24)).map_err(|_| "out of memory")?;
                loop {
                    let (l, n, head) = self.tree_block(at, &mut b)?;
                    if l != 0 || head + n * 16 > self.bs || v.len() + n > total { return Err(BAD); }
                    for k in 0..n { v.push(Ext::parse(&b[head + k * 16..])); }
                    at = be64(&b, 16);
                    if at == u64::MAX { break; }
                }
            }
            _ => return Err(BAD),
        }
        let v = Arc::new(v);
        if self.maps.len() >= 8 { self.maps.remove(0); }
        self.maps.push((ino, attr, v.clone()));
        Ok(v)
    }

    /// Bytes `off..` of what the extents describe; holes are zeros.
    fn read_map(&self, m: &[Ext], off: u64, buf: &mut [u8]) -> R<()> {
        let mut done = 0;
        for (at, disk, n) in self.pieces(m, off, buf.len())? {
            buf[done..at].fill(0);
            self.rd(disk, &mut buf[at..at + n])?;
            done = at + n;
        }
        buf[done..].fill(0);
        Ok(())
    }

    /// (byte of the request, byte of the disk, length)
    fn pieces(&self, m: &[Ext], off: u64, len: usize) -> R<Vec<(usize, u64, usize)>> {
        let (bs, end) = (self.bs as u64, off + len as u64);
        let mut v = Vec::new();
        for e in &m[m.partition_point(|e| (e.off + e.len) * bs <= off)..] {
            let (a, z) = ((e.off * bs).max(off), ((e.off + e.len) * bs).min(end));
            if e.off * bs >= end { break; }
            if e.unwritten || a >= z { continue; }
            v.push(((a - off) as usize, self.byte(e.at)? + (a - e.off * bs), (z - a) as usize));
        }
        Ok(v)
    }

    fn type_of(&self, ino: u64) -> u8 {
        match self.inode(ino).map(|i| i.mode() & S_IFMT) { Ok(S_IFREG) => FT_REG, Ok(S_IFDIR) => FT_DIR, Ok(S_IFLNK) => FT_SYMLINK, Ok(0o020000) => FT_CHR, Ok(0o060000) => FT_BLK, Ok(0o010000) => FT_FIFO, Ok(0o140000) => FT_SOCK, _ => FT_UNKNOWN }
    }

    /// Names, numbers and types, ".." too (without the types if the format has none).
    fn entries(&mut self, ino: u64) -> R<Vec<(Vec<u8>, u64, u8)>> {
        let i = self.inode(ino)?;
        if i.mode() & S_IFMT != S_IFDIR { return Err("not a directory"); }
        let t = self.types as usize;
        let mut v = Vec::new();
        if i.format(false) == 1 {
            let f = i.fork(false);
            let w = if *f.get(1).ok_or(BAD)? != 0 { 8 } else { 4 };
            let num = |o: usize| if w == 8 { be64(f, o) } else { be32(f, o) as u64 };
            v.push((b"..".to_vec(), num(2), FT_DIR));
            let mut o = 2 + w;
            for _ in 0..f[0] {
                let n = *f.get(o).ok_or(BAD)? as usize;
                let name = f.get(o + 3..o + 3 + n).ok_or(BAD)?;
                if o + 3 + n + t + w > f.len() { return Err(BAD); }
                v.push((name.to_vec(), num(o + 3 + n + t), if t == 1 { f[o + 3 + n] } else { FT_UNKNOWN }));
                o += 3 + n + t + w;
            }
            return Ok(v);
        }
        let m = self.extents(ino, &i, false)?;
        let mut b = vec![0u8; self.dir_bs];
        let mut last = u64::MAX;
        for e in m.iter() {
            let per = (self.dir_bs / self.bs) as u64;
            for k in e.off / per..(e.off + e.len).div_ceil(per) {
                if k == last || k * self.dir_bs as u64 >= LEAF_AT { continue; }
                last = k;
                self.read_map(&m, k * self.dir_bs as u64, &mut b)?;
                let (mut o, tail) = match &b[..4] { b"XD2B" => (16, true), b"XD2D" => (16, false), b"XDB3" => (64, true), b"XDD3" => (64, false), _ => return Err("a block of a directory is damaged (XFS)") };
                if o == 64 && !sound(&b, 4) { return Err("a block of a directory is damaged (XFS)"); }
                let end = if tail { self.dir_bs.checked_sub(8 + be32(&b, self.dir_bs - 8) as usize * 8).ok_or(BAD)? } else { self.dir_bs };
                while o + 12 <= end {
                    if be16(&b, o) == 0xFFFF { let n = be16(&b, o + 2) as usize; if n < 8 { return Err(BAD); } o += n; continue; }
                    let n = b[o + 8] as usize;
                    let len = (8 + 1 + n + t + 2).next_multiple_of(8);
                    if n == 0 || o + len > end { return Err(BAD); }
                    let name = &b[o + 9..o + 9 + n];
                    if name != b"." { v.push((name.to_vec(), be64(&b, o), if t == 1 { b[o + 9 + n] } else { FT_UNKNOWN })); }
                    o += len;
                }
            }
        }
        Ok(v)
    }

    fn time(&self, i: &Inode, o: usize) -> i64 {
        if i.flags2() & 8 != 0 { (be64(&i.raw, o) as i64).saturating_sub(1_000_000_000 << 31) } else { ns_of(be32(&i.raw, o) as i32 as i64, be32(&i.raw, o + 4) as i64) }
    }
}

impl Reader for Xfs {
    fn name(&self) -> &'static str { "xfs" }
    fn magic(&self) -> i64 { 0x5846_5342 }
    fn root(&self) -> Id { (0, self.root) }

    fn meta(&mut self, id: Id) -> R<Meta> {
        let i = self.inode(id.1)?;
        let links = if i.raw[4] == 1 { be16(&i.raw, 6) as u32 } else { be32(&i.raw, 16) };
        let size = if matches!(i.mode() & S_IFMT, S_IFREG | S_IFLNK) { i.size() } else { 0 };
        Ok(Meta { mode: i.mode(), uid: be32(&i.raw, 8), gid: be32(&i.raw, 12), size, t: Times { m: self.time(&i, 40), a: self.time(&i, 32), c: self.time(&i, 48), b: if i.raw.len() >= 176 && self.v5 { self.time(&i, 144) } else { 0 } }, links: links.min(65000) as u16, xattr: i.raw[82] != 0 && (i.format(true) == 1 || i.count(true) != 0), fl: 0 })
    }

    fn read_dir(&mut self, id: Id) -> R<Vec<(String, Id, u8)>> {
        let l = self.entries(id.1)?;
        Ok(l.into_iter().filter(|e| e.0 != b"..").map(|(n, i, t)| (String::from_utf8_lossy(&n).into_owned(), (0, i), if t == FT_UNKNOWN { self.type_of(i) } else { t })).collect())
    }

    fn parent(&mut self, id: Id) -> R<Id> { self.entries(id.1)?.iter().find(|e| e.0 == b"..").map(|e| (0, e.1)).ok_or(BAD) }

    fn read_link(&mut self, id: Id) -> R<String> {
        let i = self.inode(id.1)?;
        let n = i.size() as usize;
        if i.mode() & S_IFMT != S_IFLNK || n > 4096 { return Err("not a link"); }
        let mut t = Vec::new();
        if i.format(false) == 1 { t.extend_from_slice(i.fork(false).get(..n).ok_or(BAD)?); } else {
            let m = self.extents(id.1, &i, false)?;
            // (version 5: a head for each extent)
            for e in m.iter() {
                let mut b = vec![0u8; (e.len as usize).min(8192 / self.bs + 8) * self.bs];
                self.read_map(&m, e.off * self.bs as u64, &mut b)?;
                let head = if self.v5 { if &b[..4] != b"XSLM" || !sound(&b, 12) { return Err("a link is damaged (XFS)"); } 56 } else { 0 };
                let take = (n - t.len()).min(b.len() - head);
                t.extend_from_slice(&b[head..head + take]);
            }
            if t.len() < n { return Err(BAD); }
        }
        Ok(String::from_utf8_lossy(&t).into_owned())
    }

    fn read_at(&mut self, id: Id, off: u64, buf: &mut [u8]) -> R<()> {
        let i = self.inode(id.1)?;
        if be16(&i.raw, 90) & 1 != 0 { return Err("on the realtime device (XFS)"); }
        let left = i.size().saturating_sub(off).min(buf.len() as u64) as usize;
        buf[left..].fill(0);
        if left == 0 { return Ok(()); }
        let m = self.extents(id.1, &i, false)?;
        self.read_map(&m, off, &mut buf[..left])
    }

    fn where_is(&mut self, id: Id, off: u64, len: usize) -> Option<Vec<(usize, u64, usize)>> {
        let i = self.inode(id.1).ok()?;
        // (what is behind the end is not zeros on the disk)
        if be16(&i.raw, 90) & 1 != 0 || i.size() < off + len as u64 { return None; }
        let m = self.extents(id.1, &i, false).ok()?;
        self.pieces(&m, off, len).ok()
    }

    fn read_dev(&mut self, id: Id) -> R<u32> { let i = self.inode(id.1)?; let d = be32(i.fork(false), 0); Ok((d >> 18) << 20 | d & 0x3FFFF) }

    fn read_xattrs(&mut self, id: Id) -> R<Vec<(String, Vec<u8>)>> {
        let i = self.inode(id.1)?;
        let mut v = Vec::new();
        // (4: the parents of a file, 0x80: not complete)
        let full = |flags: u8, n: &[u8]| (flags & 0x88 == 0).then(|| format!("{}{}", if flags & 2 != 0 { "trusted." } else if flags & 4 != 0 { "security." } else { "user." }, String::from_utf8_lossy(n)));
        let f = i.fork(true);
        if f.is_empty() { return Ok(v); }
        if i.format(true) == 1 {
            let mut o = 4;
            for _ in 0..*f.get(2).ok_or(BAD)? {
                let h = f.get(o..o + 3).ok_or(BAD)?;
                let (n, l) = (h[0] as usize, h[1] as usize);
                let d = f.get(o + 3..o + 3 + n + l).ok_or(BAD)?;
                if let Some(name) = full(h[2], &d[..n]) { v.push((name, d[n..].to_vec())); }
                o += 3 + n + l;
            }
            return Ok(v);
        }
        if i.count(true) == 0 { return Ok(v); }
        let m = self.extents(id.1, &i, true)?;
        let mut b = vec![0u8; self.bs];
        let mut at = 0u32;
        for _ in 0..1 << 16 {
            self.read_map(&m, at as u64 * self.bs as u64, &mut b)?;
            let magic = be16(&b, 8);
            if matches!(magic, 0x3EBE | 0x3BEE) && !sound(&b, 12) { return Err("a block of attributes is damaged (XFS)"); }
            match magic {
                0xFEBE => { at = be32(&b, 16 + 4); continue; }
                0x3EBE => { at = be32(&b, 64 + 4); continue; }
                0xFBEE | 0x3BEE => {}
                _ => return Err("a block of attributes is damaged (XFS)"),
            }
            let (count, first) = if magic == 0xFBEE { (be16(&b, 12), 32) } else { (be16(&b, 56), 80) };
            for k in 0..count as usize {
                let e = b.get(first + k * 8..first + k * 8 + 8).ok_or(BAD)?;
                let (o, flags) = (be16(e, 4) as usize, e[6]);
                if flags & 1 != 0 {
                    let (l, n) = (be16(&b, o) as usize, *b.get(o + 2).ok_or(BAD)? as usize);
                    let d = b.get(o + 3..o + 3 + n + l).ok_or(BAD)?;
                    if let Some(name) = full(flags, &d[..n]) { v.push((name, d[n..].to_vec())); }
                } else {
                    let (block, l, n) = (be32(&b, o), be32(&b, o + 4) as usize, *b.get(o + 8).ok_or(BAD)? as usize);
                    let Some(name) = full(flags, b.get(o + 9..o + 9 + n).ok_or(BAD)?) else { continue };
                    if l > 65536 { return Err(BAD); }
                    let mut val = Vec::with_capacity(l);
                    let mut r = vec![0u8; self.bs];
                    let mut k = block as u64;
                    while val.len() < l {
                        self.read_map(&m, k * self.bs as u64, &mut r)?;
                        let head = if self.v5 { if &r[..4] != b"XARM" || !sound(&r, 12) { return Err("an attribute is damaged (XFS)"); } 56 } else { 0 };
                        let take = (l - val.len()).min(self.bs - head);
                        val.extend_from_slice(&r[head..head + take]);
                        k += 1;
                    }
                    v.push((name, val));
                }
            }
            at = be32(&b, 0);
            if at == 0 { return Ok(v); }
        }
        Err(BAD)
    }

    fn space(&mut self) -> Space {
        // (as they were when the disk was unmounted)
        let mut b = [0u8; 512];
        let _ = self.rd(0, &mut b);
        Space { bs: self.bs as u64, blocks: self.blocks - self.logged, free: be64(&b, 144), inodes: be64(&b, 128), free_inodes: be64(&b, 136) }
    }

    fn describe(&self) -> String {
        let h: String = self.uuid.iter().map(|x| format!("{:02x}", x)).collect();
        format!("fs=xfs\nuuid={}-{}-{}-{}-{}\nlabel={}\nblock_size={}\nblocks={}\n", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..], self.label, self.bs, self.blocks)
    }
}
