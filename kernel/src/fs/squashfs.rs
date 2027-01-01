//! Squashfs 4, the packed file system of live systems and of packages that are
//! one file: read only. Packed with zstd, gzip, LZ4 or LZO.
//!
//! A file is known by its number; where that one lies is in a table of the
//! image, or was in the directory through which it was found.
use super::diskfs::{Space, R};
use super::ext2::{Meta, S_IFDIR, S_IFLNK, S_IFREG};
use super::reader::{Id, Reader, Source};
use super::vfs::Times;
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, VecDeque};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const BAD: &str = "damaged (squashfs)";
const S_IFIFO: u16 = 0o010000;
const S_IFCHR: u16 = 0o020000;
const S_IFBLK: u16 = 0o060000;
const S_IFSOCK: u16 = 0o140000;
/// The pieces that the tables, the numbers and the names are packed in.
const META: usize = 8192;
const NONE: u32 = u32::MAX;
const NOWHERE: u64 = u64::MAX;
/// Unpacked pieces that are kept: of the tables, and of the files (a whole one
/// has to be unpacked for every page in it).
const KEPT: usize = 256;
const KEPT_DATA: usize = 24;

fn le16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }
fn le32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
fn le64(b: &[u8], o: usize) -> u64 { le32(b, o) as u64 | (le32(b, o + 4) as u64) << 32 }

pub fn probe(head: &[u8]) -> bool { head.len() >= 96 && &head[..4] == b"hsqs" && le16(head, 28) == 4 }

/// What was used last, the newest at the end.
struct Near<T> { most: usize, v: VecDeque<(u64, T)> }
impl<T: Clone> Near<T> {
    fn get(&mut self, at: u64) -> Option<T> {
        let i = self.v.iter().rposition(|x| x.0 == at)?;
        if i + 1 != self.v.len() { let x = self.v.remove(i)?; self.v.push_back(x); }
        self.v.back().map(|x| x.1.clone())
    }
    fn put(&mut self, at: u64, t: T) { if self.v.len() >= self.most { self.v.pop_front(); } self.v.push_back((at, t)); }
}

#[derive(Clone)]
enum What { Dir { block: u32, at: u16, len: u32, up: u32 }, File { start: u64, size: u64, frag: u32, at: u32, /** where the sizes of its blocks are written */ list: (u64, usize) }, Link(Vec<u8>), Dev(u32), Other }
#[derive(Clone)]
struct Inode { mode: u16, uid: u32, gid: u32, time: u64, links: u32, xattr: u32, what: What }

pub struct Squash {
    src: Box<dyn Source>, dev: usize,
    bs: u64, how: u16, used: u64, count: u32, ids: Vec<u32>,
    root: u32,
    inodes: u64, dirs: u64, frags: Vec<u64>, export: Vec<u64>,
    /// the table of extended attributes: where they start, and its pieces
    xattrs: Option<(u64, u32, Vec<u64>)>,
    /// number -> place, where the image has no table of them
    places: BTreeMap<u32, u64>,
    near: Near<(Arc<Vec<u8>>, u64)>,
    data: Near<Arc<Vec<u8>>>,
    last: Option<(u32, Inode)>,
    /// sizes of the blocks of the file read last, and where each begins
    blocks: Option<(u32, Vec<(u64, u32)>)>,
    zstd: ruzstd::decoding::FrameDecoder,
}

/// A piece of LZ4, to the end of `out`.
fn lz4(s: &[u8], out: &mut Vec<u8>, max: usize) -> R<()> {
    const E: &str = "damaged data (LZ4)";
    let mut i = 0;
    let more = |i: &mut usize, n: usize| -> R<usize> {
        let mut n = n;
        if n == 15 { loop { let b = *s.get(*i).ok_or(E)?; *i += 1; n += b as usize; if b != 255 { break; } } }
        Ok(n)
    };
    while i < s.len() {
        let t = s[i];
        i += 1;
        let n = more(&mut i, (t >> 4) as usize)?;
        out.extend_from_slice(s.get(i..i + n).ok_or(E)?);
        i += n;
        if out.len() > max { return Err(E); }
        if i >= s.len() { break; }
        let far = le16(s, i) as usize;
        i += 2;
        let n = more(&mut i, (t & 15) as usize)? + 4;
        if far == 0 || far > out.len() || out.len() + n > max { return Err(E); }
        let from = out.len() - far;
        if far >= n { out.extend_from_within(from..from + n); } else { for k in 0..n { let b = out[from + k]; out.push(b); } }
    }
    Ok(())
}

impl Squash {
    pub fn mount(src: Box<dyn Source>, dev: usize) -> R<Squash> {
        let mut h = [0u8; 96];
        if !src.read(dev, 0, &mut h) { return Err("cannot be read"); }
        if !probe(&h) { return Err("not a squashfs of version 4"); }
        let (bs, how, used) = (le32(&h, 12) as u64, le16(&h, 20), le64(&h, 40));
        if !bs.is_power_of_two() || !(4096..=1 << 20).contains(&bs) || 1u64 << le16(&h, 22).min(63) != bs || used < 96 || used > src.size(dev) { return Err(BAD); }
        if !matches!(how, 1 | 3 | 5 | 6) { return Err(if how == 4 { "packed with xz, which is not known here" } else { "packed in a way not known here" }); }
        let mut s = Squash {
            src, dev, bs, how, used, count: le32(&h, 4), ids: Vec::new(), root: 0, inodes: le64(&h, 64), dirs: le64(&h, 72), frags: Vec::new(), export: Vec::new(), xattrs: None, places: BTreeMap::new(),
            near: Near { most: KEPT, v: VecDeque::new() }, data: Near { most: KEPT_DATA, v: VecDeque::new() }, last: None, blocks: None, zstd: ruzstd::decoding::FrameDecoder::new(),
        };
        let n = le16(&h, 26) as usize;
        for p in s.list(le64(&h, 48), n.div_ceil(META / 4))? { let b = s.piece(p)?.0; s.ids.extend(b.chunks_exact(4).map(|c| le32(c, 0))); }
        if s.ids.len() < n { return Err(BAD); }
        let frags = le32(&h, 16) as usize;
        if le64(&h, 80) != NOWHERE { s.frags = s.list(le64(&h, 80), frags.div_ceil(META / 16))?; }
        if le64(&h, 88) != NOWHERE { s.export = s.list(le64(&h, 88), (s.count as usize).div_ceil(META / 8))?; }
        let x = le64(&h, 56);
        if x != NOWHERE {
            let mut b = [0u8; 16];
            s.raw(x, &mut b)?;
            let n = le32(&b, 8);
            s.xattrs = Some((le64(&b, 0), n, s.list(x + 16, (n as usize).div_ceil(META / 16))?));
        }
        let at = le64(&h, 32);
        let (root, i) = s.inode_at(at)?;
        if !matches!(i.what, What::Dir { .. }) { return Err(BAD); }
        s.root = root;
        s.places.insert(root, at);
        Ok(s)
    }

    fn raw(&self, at: u64, b: &mut [u8]) -> R<()> {
        if at.checked_add(b.len() as u64).is_none_or(|e| e > self.used) { return Err(BAD); }
        if self.src.read(self.dev, at, b) { Ok(()) } else { Err("cannot be read") }
    }
    /// Where the pieces of a table lie.
    fn list(&self, at: u64, n: usize) -> R<Vec<u64>> {
        if n as u64 * 8 > self.used { return Err(BAD); }
        let mut b = vec![0u8; n * 8];
        self.raw(at, &mut b)?;
        Ok(b.chunks_exact(8).map(|c| le64(c, 0)).collect())
    }
    fn unpack(&mut self, b: &[u8], max: usize) -> R<Vec<u8>> {
        let mut v = Vec::new();
        v.try_reserve_exact(max).map_err(|_| "out of memory")?;
        match self.how {
            1 => v = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(b, max).map_err(|_| "damaged data (gzip)")?,
            3 => super::lzo::unpack(b, &mut v, max)?,
            5 => lz4(b, &mut v, max)?,
            _ => { v.resize(max, 0); let n = self.zstd.decode_all(b, &mut v).map_err(|_| "damaged data (zstd)")?; v.truncate(n); }
        }
        Ok(v)
    }
    /// A piece of the tables and what comes after it.
    fn piece(&mut self, at: u64) -> R<(Arc<Vec<u8>>, u64)> {
        if let Some(x) = self.near.get(at) { return Ok(x); }
        // (its length and, mostly, all of it at once)
        let mut b = vec![0u8; (self.used.saturating_sub(at)).min(META as u64 + 2) as usize];
        self.raw(at, &mut b)?;
        let h = le16(&b, 0);
        let n = (h & 0x7fff) as usize;
        let s = b.get(2..2 + n).ok_or(BAD)?;
        let v = if h & 0x8000 != 0 { s.to_vec() } else { self.unpack(s, META)? };
        let x = (Arc::new(v), at + 2 + n as u64);
        self.near.put(at, x.clone());
        Ok(x)
    }
    /// `n` bytes of a table from byte `off` of the piece at `at`; where it goes on.
    fn take(&mut self, mut at: u64, mut off: usize, n: usize) -> R<(Vec<u8>, (u64, usize))> {
        let mut v = Vec::new();
        v.try_reserve_exact(n).map_err(|_| BAD)?;
        loop {
            let (p, next) = self.piece(at)?;
            if off >= META { (at, off) = (next, off - META); continue; }
            let s = p.get(off..).ok_or(BAD)?;
            let k = s.len().min(n - v.len());
            v.extend_from_slice(&s[..k]);
            off += k;
            if v.len() == n { return Ok((v, (at, off))); }
            // (only the last one is shorter)
            if p.len() < META { return Err(BAD); }
            (at, off) = (next, 0);
        }
    }

    fn inode_at(&mut self, place: u64) -> R<(u32, Inode)> {
        let (h, next) = self.take(self.inodes + (place >> 16), (place & 0xffff) as usize, 16)?;
        let id = |s: &Self, i: u16| s.ids.get(i as usize).copied().ok_or(BAD);
        let (kind, mode) = (le16(&h, 0), le16(&h, 2) & 0o7777);
        let mut i = Inode { mode, uid: id(self, le16(&h, 4))?, gid: id(self, le16(&h, 6))?, time: le32(&h, 8) as u64, links: 1, xattr: NONE, what: What::Other };
        let mut get = |s: &mut Self, n: usize| s.take(next.0, next.1, n);
        let (t, what) = match kind {
            1 => { let b = get(self, 16)?.0; i.links = le32(&b, 4); (S_IFDIR, What::Dir { block: le32(&b, 0), at: le16(&b, 10), len: le16(&b, 8) as u32, up: le32(&b, 12) }) }
            8 => { let b = get(self, 24)?.0; i.links = le32(&b, 0); i.xattr = le32(&b, 20); (S_IFDIR, What::Dir { block: le32(&b, 8), at: le16(&b, 18), len: le32(&b, 4), up: le32(&b, 12) }) }
            2 => { let (b, list) = get(self, 16)?; (S_IFREG, What::File { start: le32(&b, 0) as u64, size: le32(&b, 12) as u64, frag: le32(&b, 4), at: le32(&b, 8), list }) }
            9 => { let (b, list) = get(self, 40)?; i.links = le32(&b, 24); i.xattr = le32(&b, 36); (S_IFREG, What::File { start: le64(&b, 0), size: le64(&b, 8), frag: le32(&b, 28), at: le32(&b, 32), list }) }
            3 | 10 => {
                let (b, p) = get(self, 8)?;
                i.links = le32(&b, 0);
                let n = le32(&b, 4) as usize;
                if n > 65536 { return Err(BAD); }
                let (t, p) = self.take(p.0, p.1, n)?;
                if kind == 10 { i.xattr = le32(&self.take(p.0, p.1, 4)?.0, 0); }
                (S_IFLNK, What::Link(t))
            }
            4 | 5 | 11 | 12 => {
                let b = get(self, if kind > 7 { 12 } else { 8 })?.0;
                i.links = le32(&b, 0);
                if kind > 7 { i.xattr = le32(&b, 8); }
                let d = le32(&b, 4);
                (if matches!(kind, 4 | 11) { S_IFBLK } else { S_IFCHR }, What::Dev((d >> 8 & 0xfff) << 20 | d & 0xff | d >> 12 & 0xfff00))
            }
            6 | 7 | 13 | 14 => {
                let b = get(self, if kind > 7 { 8 } else { 4 })?.0;
                i.links = le32(&b, 0);
                if kind > 7 { i.xattr = le32(&b, 4); }
                (if matches!(kind, 6 | 13) { S_IFIFO } else { S_IFSOCK }, What::Other)
            }
            _ => return Err(BAD),
        };
        i.mode |= t;
        i.what = what;
        Ok((le32(&h, 12), i))
    }

    fn inode(&mut self, id: Id) -> R<Inode> {
        let n = id.1 as u32;
        if let Some((k, i)) = &self.last { if *k == n { return Ok(i.clone()); } }
        let place = match self.places.get(&n) {
            Some(&p) => p,
            None => {
                let k = n.checked_sub(1).ok_or(BAD)? as usize;
                let at = *self.export.get(k / (META / 8)).ok_or("no such file number")?;
                le64(&self.piece(at)?.0, k % (META / 8) * 8)
            }
        };
        let (k, i) = self.inode_at(place)?;
        if k != n { return Err(BAD); }
        self.last = Some((n, i.clone()));
        Ok(i)
    }

    /// A packed piece of a file's contents; `size` as it is written in the lists.
    fn block(&mut self, at: u64, size: u32) -> R<Arc<Vec<u8>>> {
        if let Some(b) = self.data.get(at) { return Ok(b); }
        let n = (size & 0xff_ffff) as usize;
        if n as u64 > self.bs { return Err(BAD); }
        let mut b = Vec::new();
        b.try_reserve_exact(n).map_err(|_| "out of memory")?;
        b.resize(n, 0);
        self.raw(at, &mut b)?;
        let b = Arc::new(if size & 1 << 24 != 0 { b } else { self.unpack(&b, self.bs as usize)? });
        self.data.put(at, b.clone());
        Ok(b)
    }

    /// Where the blocks of a file begin, with their sizes.
    fn blocks(&mut self, n: u32, start: u64, size: u64, frag: u32, list: (u64, usize)) -> R<()> {
        if self.blocks.as_ref().is_some_and(|b| b.0 == n) { return Ok(()); }
        let k = if frag == NONE { size.div_ceil(self.bs) } else { size / self.bs } as usize;
        if k as u64 * 4 > self.used { return Err(BAD); }
        let b = self.take(list.0, list.1, k * 4)?.0;
        let mut at = start;
        self.blocks = Some((n, b.chunks_exact(4).map(|c| { let s = le32(c, 0); let x = (at, s); at += (s & 0xff_ffff) as u64; x }).collect()));
        Ok(())
    }
}

impl Reader for Squash {
    fn name(&self) -> &'static str { "squashfs" }
    fn magic(&self) -> i64 { 0x7371_7368 }
    fn root(&self) -> Id { (0, self.root as u64) }

    fn meta(&mut self, id: Id) -> R<Meta> {
        let i = self.inode(id)?;
        let size = match &i.what { What::File { size, .. } => *size, What::Link(t) => t.len() as u64, What::Dir { len, .. } => *len as u64, _ => 0 };
        Ok(Meta { mode: i.mode, uid: i.uid, gid: i.gid, size, t: Times::secs(i.time), links: i.links.clamp(1, 65000) as u16, xattr: i.xattr != NONE, fl: 0 })
    }

    fn read_dir(&mut self, id: Id) -> R<Vec<(String, Id, u8)>> {
        let What::Dir { block, at, len, .. } = self.inode(id)?.what else { return Err("not a directory") };
        // (three bytes more than there are, for "." and "..")
        let b = self.take(self.dirs + block as u64, at as usize, len.saturating_sub(3) as usize)?.0;
        let (mut v, mut o) = (Vec::new(), 0);
        while o + 12 <= b.len() {
            let (n, start, base) = (le32(&b, o) as usize + 1, le32(&b, o + 4) as u64, le32(&b, o + 8));
            o += 12;
            if n > 256 { return Err(BAD); }
            for _ in 0..n {
                let (off, d, t, k) = (le16(&b, o) as u64, le16(&b, o + 2) as i16, le16(&b, o + 4), le16(&b, o + 6) as usize + 1);
                let name = b.get(o + 8..o + 8 + k).ok_or(BAD)?;
                o += 8 + k;
                let ino = base.wrapping_add_signed(d as i32);
                if name.contains(&b'/') || name.contains(&0) || name == b"." || name == b".." { return Err(BAD); }
                if self.export.is_empty() { self.places.insert(ino, start << 16 | off); }
                v.push((String::from_utf8_lossy(name).into_owned(), (0, ino as u64), match t { 1 => 2, 2 => 1, 3 => 7, 4 => 4, 5 => 3, 6 => 5, 7 => 6, _ => 0 }));
            }
        }
        Ok(v)
    }

    fn parent(&mut self, id: Id) -> R<Id> {
        let What::Dir { up, .. } = self.inode(id)?.what else { return Err("not a directory") };
        Ok((0, if id.1 == self.root as u64 { self.root } else { up } as u64))
    }

    fn read_link(&mut self, id: Id) -> R<String> { if let What::Link(t) = self.inode(id)?.what { Ok(String::from_utf8_lossy(&t).into_owned()) } else { Err("not a link") } }

    fn read_at(&mut self, id: Id, off: u64, buf: &mut [u8]) -> R<()> {
        let What::File { start, size, frag, at, list } = self.inode(id)?.what else { return Err("not a file") };
        let left = size.saturating_sub(off).min(buf.len() as u64) as usize;
        buf[left..].fill(0);
        self.blocks(id.1 as u32, start, size, frag, list)?;
        let bs = self.bs;
        let mut done = 0;
        while done < left {
            let (k, from) = (((off + done as u64) / bs) as usize, ((off + done as u64) % bs) as usize);
            let n = (bs as usize - from).min(left - done);
            let to = &mut buf[done..done + n];
            let (b, from) = match self.blocks.as_ref().and_then(|b| b.1.get(k)).copied() {
                // (nothing but zeros)
                Some((_, s)) if s & 0xff_ffff == 0 => { to.fill(0); done += n; continue; }
                Some((p, s)) => (self.block(p, s)?, from),
                None => {
                    let t = *self.frags.get(frag as usize / (META / 16)).ok_or(BAD)?;
                    let e = self.piece(t)?.0;
                    let e = e.get(frag as usize % (META / 16) * 16..).filter(|e| e.len() >= 16).ok_or(BAD)?;
                    (self.block(le64(e, 0), le32(e, 8))?, from + at as usize)
                }
            };
            to.copy_from_slice(b.get(from..from + n).ok_or(BAD)?);
            done += n;
        }
        Ok(())
    }

    fn read_dev(&mut self, id: Id) -> R<u32> { Ok(if let What::Dev(d) = self.inode(id)?.what { d } else { 0 }) }

    fn read_xattrs(&mut self, id: Id) -> R<Vec<(String, Vec<u8>)>> {
        let x = self.inode(id)?.xattr;
        let Some((start, n, table)) = self.xattrs.as_ref().filter(|_| x != NONE) else { return Ok(Vec::new()) };
        let (start, at) = (*start, *table.get(x as usize / (META / 16)).filter(|_| x < *n).ok_or(BAD)?);
        let e = self.piece(at)?.0;
        let e = e.get(x as usize % (META / 16) * 16..).filter(|e| e.len() >= 16).ok_or(BAD)?;
        let (place, n) = (le64(e, 0), le32(e, 8));
        let mut p = (start + (place >> 16), (place & 0xffff) as usize);
        let mut v = Vec::new();
        for _ in 0..n.min(4096) {
            let (h, q) = self.take(p.0, p.1, 4)?;
            let (name, q) = self.take(q.0, q.1, le16(&h, 2) as usize)?;
            let (l, q) = self.take(q.0, q.1, 4)?;
            if le32(&l, 0) > 65536 { return Err(BAD); }
            let (mut d, q) = self.take(q.0, q.1, le32(&l, 0) as usize)?;
            p = q;
            let t = le16(&h, 0);
            // (one that several files have is written once, elsewhere)
            if t & 0x100 != 0 {
                let o = le64(&d, 0);
                let (l, q) = self.take(start + (o >> 16), (o & 0xffff) as usize, 4)?;
                if le32(&l, 0) > 65536 { return Err(BAD); }
                d = self.take(q.0, q.1, le32(&l, 0) as usize)?.0;
            }
            let Some(k) = ["user.", "trusted.", "security."].get((t & 0xff) as usize) else { continue };
            v.push((format!("{}{}", k, String::from_utf8_lossy(&name)), d));
        }
        Ok(v)
    }

    fn space(&mut self) -> Space { Space { bs: self.bs, blocks: self.used.div_ceil(self.bs), free: 0, inodes: self.count as u64, free_inodes: 0 } }
    fn describe(&self) -> String { format!("squashfs, {} KiB a block, packed with {}", self.bs >> 10, match self.how { 1 => "gzip", 3 => "LZO", 5 => "LZ4", _ => "zstd" }) }
}
