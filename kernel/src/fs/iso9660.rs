//! ISO 9660, the file system of CDs and of images of them: read only. The
//! names, owners, modes and links of Rock Ridge (what Unix systems write), the
//! long names of Joliet (what Windows writes), or the short ones.
//!
//! A directory is known by the first block it has, a file by the place of its
//! entry: `Id` (0, block) and (1, byte).
use super::diskfs::{Space, R};
use super::ext2::{Meta, S_IFDIR, S_IFLNK, S_IFMT, S_IFREG};
use super::reader::{Id, Reader, Source};
use super::vfs::Times;
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;
use core::cell::RefCell;

const BAD: &str = "damaged (ISO 9660)";
const SEC: u64 = 2048;
/// Larger directories are not read (it would be a damaged length).
const DIR_MAX: u64 = 64 << 20;

fn le32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
fn le16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }

/// Is this a volume descriptor (the 17th sector of the session)?
pub fn probe(sector: &[u8]) -> bool { sector.len() >= 6 && &sector[1..6] == b"CD001" }

/// Seconds since 1970 of the seven bytes of an entry, or None.
fn short_time(b: &[u8]) -> Option<u64> {
    if b.len() < 7 || !(1..=12).contains(&b[1]) || b[2] == 0 { return None; }
    let t = days(1900 + b[0] as i64, b[1] as i64, b[2] as i64) * 86400 + b[3] as i64 * 3600 + b[4] as i64 * 60 + b[5] as i64 - b[6] as i8 as i64 * 900;
    Some(t.max(0) as u64)
}
/// The same, written in digits (17 bytes).
fn long_time(b: &[u8]) -> Option<u64> {
    if b.len() < 17 || !b[..14].iter().all(|c| c.is_ascii_digit()) { return None; }
    let n = |a: usize, e: usize| b[a..e].iter().fold(0i64, |v, c| v * 10 + (c - b'0') as i64);
    if !(1..=12).contains(&n(4, 6)) || n(6, 8) == 0 { return None; }
    Some((days(n(0, 4), n(4, 6), n(6, 8)) * 86400 + n(8, 10) * 3600 + n(10, 12) * 60 + n(12, 14) - b[16] as i8 as i64 * 900).max(0) as u64)
}
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719_468
}

/// What Rock Ridge says about an entry.
#[derive(Default)]
struct Rock { name: Option<Vec<u8>>, /** type and rights, owner, group, links */ mode: Option<(u16, u32, u32, u32)>, link: Vec<u8>, dev: u32, time: Option<u64>, /** a directory that was moved: where it is, and where it came from */ child: Option<u32>, up: Option<u32>, moved: bool }

struct Entry { at: u64, block: u32, size: u64, dir: bool, name: Vec<u8>, time: u64, /** the file goes on in the next entry */ more: bool, rock: Rock }

pub struct Iso {
    src: Box<dyn Source>, dev: usize, bs: u64, blocks: u64, root: u32,
    joliet: bool,
    /// Rock Ridge is there: what comes before it in each entry
    rock: Option<usize>,
    label: String,
    /// the file asked for last, and its pieces (first byte, block, bytes)
    last: Option<(u64, Vec<(u64, u32, u64)>, u64)>,
    /// sectors with entries, those read last (a drive takes its time for each)
    near: RefCell<VecDeque<(u64, Vec<u8>)>>,
}
const NEAR: usize = 128;

impl Iso {
    /// `first`: the sector the last session of the disc begins with.
    pub fn mount(src: Box<dyn Source>, dev: usize, first: u64) -> R<Iso> {
        let (mut main, mut wide) = (None, None);
        for i in 16..48 {
            let mut b = vec![0u8; SEC as usize];
            if !src.read(dev, (first + i) * SEC, &mut b) || !probe(&b) { break; }
            match b[0] {
                1 if main.is_none() => main = Some(b),
                2 if wide.is_none() && matches!(&b[88..91], b"%/@" | b"%/C" | b"%/E") => wide = Some(b),
                255 => break,
                _ => {}
            }
        }
        let main = main.ok_or("no ISO 9660 volume")?;
        let text = |b: &[u8]| String::from(String::from_utf8_lossy(b).trim_matches(|c: char| c == ' ' || c == '\0'));
        let mut f = Iso { src, dev, bs: le16(&main, 128) as u64, blocks: le32(&main, 80) as u64, root: le32(&main, 156 + 2), joliet: false, rock: None, label: text(&main[40..72]), last: None, near: RefCell::new(VecDeque::new()) };
        if !matches!(f.bs, 512 | 1024 | 2048) || f.root == 0 { return Err(BAD); }
        // the first entry of the root says whether Rock Ridge is there ("SP")
        let mut b = vec![0u8; SEC as usize];
        if !f.src.read(dev, f.root as u64 * f.bs, &mut b) { return Err("cannot be read"); }
        let n = b[0] as usize;
        let s = b.get(34..n.max(34)).unwrap_or(&[]);
        // (some leave 15 bytes free for others before it)
        for skip in [0usize, 14] { if s.len() >= skip + 7 && &s[skip..skip + 2] == b"SP" && s[skip + 4..skip + 6] == [0xBE, 0xEF] { f.rock = Some(s[skip + 6] as usize); } }
        if f.rock.is_some() {
            // (SP alone can come from others: somebody must give names or modes)
            let l = f.scan(f.root)?;
            if !l.iter().any(|e| e.rock.name.is_some() || e.rock.mode.is_some()) { f.rock = None; }
        }
        if let (None, Some(w)) = (f.rock, wide) {
            f.joliet = true;
            f.root = le32(&w, 156 + 2);
            let l = utf16(&w[40..72]);
            if !l.trim().is_empty() { f.label = String::from(l.trim_matches(|c: char| c == ' ' || c == '\0')); }
        }
        Ok(f)
    }
    pub fn label(&self) -> &str { &self.label }
    pub fn rock_ridge(&self) -> bool { self.rock.is_some() }

    fn read(&self, off: u64, n: usize) -> R<Vec<u8>> {
        let mut b = Vec::new();
        b.try_reserve_exact(n).map_err(|_| "out of memory")?;
        b.resize(n, 0);
        if self.src.read(self.dev, off, &mut b) { Ok(b) } else { Err("cannot be read") }
    }

    fn keep(&self, sector: u64, b: &[u8]) {
        let mut l = self.near.borrow_mut();
        if l.iter().any(|x| x.0 == sector) { return; }
        if l.len() >= NEAR { l.pop_front(); }
        l.push_back((sector, b.to_vec()));
    }
    /// From here to the end of the sector.
    fn rest(&self, at: u64) -> R<Vec<u8>> {
        let (s, o) = (at / SEC, (at % SEC) as usize);
        if let Some(x) = self.near.borrow().iter().rev().find(|x| x.0 == s) { return Ok(x.1[o..].to_vec()); }
        let b = self.read(s * SEC, SEC as usize)?;
        self.keep(s, &b);
        Ok(b[o..].to_vec())
    }

    /// The entry at the beginning of `b`, which lies at `at` on the disc.
    fn entry(&self, b: &[u8], at: u64) -> R<Entry> {
        let n = b[0] as usize;
        if n < 34 || n > b.len() || 33 + b[32] as usize > n { return Err(BAD); }
        let nl = b[32] as usize;
        let mut e = Entry { at, block: le32(b, 2).wrapping_add(b[1] as u32), size: le32(b, 10) as u64, dir: b[25] & 2 != 0, more: b[25] & 0x80 != 0, name: b[33..33 + nl].to_vec(), time: short_time(&b[18..25]).unwrap_or(0), rock: Rock::default() };
        if let Some(skip) = self.rock {
            let from = 33 + nl + (nl + 1) % 2 + if at / self.bs == self.root as u64 && at % self.bs == 0 { 0 } else { skip };
            if from < n { self.extras(&b[from..n], &mut e.rock)?; }
        }
        if let Some(t) = e.rock.time { e.time = t; }
        Ok(e)
    }

    /// The fields behind an entry, and where they go on.
    fn extras(&self, first: &[u8], r: &mut Rock) -> R<()> {
        let mut b = first.to_vec();
        for _ in 0..32 {
            let (mut o, mut next) = (0, None);
            while o + 4 <= b.len() {
                let n = b[o + 2] as usize;
                if n < 4 || o + n > b.len() { break; }
                let d = &b[o + 4..o + n];
                match &b[o..o + 2] {
                    b"CE" if d.len() >= 24 => next = Some((le32(d, 0) as u64 * self.bs + le32(d, 8) as u64, (le32(d, 16) as usize).min(4096))),
                    b"ST" => break,
                    b"NM" if !d.is_empty() && d[0] & 6 == 0 => r.name.get_or_insert_with(Vec::new).extend_from_slice(&d[1..]),
                    b"PX" if d.len() >= 32 => r.mode = Some((le32(d, 0) as u16, le32(d, 16), le32(d, 24), le32(d, 8))),
                    b"PN" if d.len() >= 16 => { let (hi, lo) = (le32(d, 0), le32(d, 8)); r.dev = if hi == 0 { (lo >> 8 & 0xFFF) << 20 | lo & 0xFF | lo >> 12 & 0xFFF00 } else { hi << 20 | lo & 0xF_FFFF }; }
                    b"SL" if !d.is_empty() => link(&d[1..], &mut r.link),
                    b"CL" if d.len() >= 4 => r.child = Some(le32(d, 0)),
                    b"PL" if d.len() >= 4 => r.up = Some(le32(d, 0)),
                    b"RE" => r.moved = true,
                    b"TF" if !d.is_empty() => {
                        // made, changed, read, ...: those that are there, one after the other
                        let w = if d[0] & 0x80 != 0 { 17 } else { 7 };
                        let at = |k: u8| if d[0] & 1 << k == 0 { None } else { let i = 1 + (d[0] & ((1 << k) - 1)).count_ones() as usize * w; d.get(i..i + w).and_then(|t| if w == 17 { long_time(t) } else { short_time(t) }) };
                        if let Some(t) = at(1).or_else(|| at(0)) { r.time = Some(t); }
                    }
                    _ => {}
                }
                o += n;
            }
            let Some((at, n)) = next else { break };
            b = self.read(at, n)?;
        }
        Ok(())
    }

    /// Every entry of a directory; the first two are itself and the one above.
    fn scan(&self, block: u32) -> R<Vec<Entry>> {
        let head = self.rest(block as u64 * self.bs)?;
        let size = le32(&head, 10) as u64;
        if head.len() < 34 || head[0] < 34 || head[25] & 2 == 0 || size > DIR_MAX { return Err(BAD); }
        let base = block as u64 * self.bs;
        let b = if size <= head.len() as u64 { head[..size as usize].to_vec() } else { self.read(base, size as usize)? };
        if base % SEC == 0 && size <= NEAR as u64 / 2 * SEC { for (i, x) in b.chunks_exact(SEC as usize).enumerate() { self.keep(base / SEC + i as u64, x); } }
        let (mut v, mut o) = (Vec::new(), 0usize);
        while o < b.len() {
            // (none goes over the end of a sector)
            if b[o] == 0 { o = (o / SEC as usize + 1) * SEC as usize; continue; }
            let e = self.entry(&b[o..], base + o as u64)?;
            o += b[o] as usize;
            v.push(e);
        }
        if v.len() < 2 { return Err(BAD); }
        Ok(v)
    }

    fn name_of(&self, e: &Entry) -> String {
        if let Some(n) = &e.rock.name { return String::from_utf8_lossy(n).into_owned(); }
        if self.joliet { let n = utf16(&e.name); return String::from(n.strip_suffix(";1").unwrap_or(&n)); }
        let n = String::from_utf8_lossy(&e.name).to_ascii_lowercase();
        let n = n.split(';').next().unwrap_or("");
        String::from(n.strip_suffix('.').unwrap_or(n))
    }

    /// The entry an `Id` stands for: a directory's own, or the file's.
    fn find(&self, id: Id) -> R<Entry> {
        let at = if id.0 == 0 { id.1 * self.bs } else { id.1 };
        self.entry(&self.rest(at)?, at)
    }

    /// The pieces of a file and its length: more than one from 4 GiB on.
    fn pieces(&mut self, id: Id) -> R<(&[(u64, u32, u64)], u64)> {
        if self.last.as_ref().is_none_or(|l| l.0 != id.1) {
            let (mut v, mut size, mut at) = (Vec::new(), 0u64, id.1);
            loop {
                let e = self.find((1, at))?;
                v.push((size, e.block, e.size));
                size += e.size;
                if !e.more || v.len() > 4096 { break; }
                at += self.rest(at)?[0] as u64;
                if self.rest(at)?[0] == 0 { at = at.next_multiple_of(SEC); }
            }
            self.last = Some((id.1, v, size));
        }
        let l = self.last.as_ref().ok_or(BAD)?;
        Ok((&l.1, l.2))
    }
}

/// The parts of a link's target, as Rock Ridge keeps them.
fn link(mut d: &[u8], to: &mut Vec<u8>) {
    // (a trailing 0 says that the last part goes on)
    let mut going = to.last() == Some(&0);
    if going { to.pop(); }
    while d.len() >= 2 && d.len() >= 2 + d[1] as usize {
        let (flags, part) = (d[0], &d[2..2 + d[1] as usize]);
        if !going && !to.is_empty() && to.last() != Some(&b'/') { to.push(b'/'); }
        match flags & 0xE { 2 => to.push(b'.'), 4 => to.extend_from_slice(b".."), 8 => { to.clear(); to.push(b'/'); } _ => to.extend_from_slice(part) }
        going = flags & 1 != 0;
        d = &d[2 + part.len()..];
    }
    if going { to.push(0); }
}

fn utf16(b: &[u8]) -> String { char::decode_utf16(b.chunks_exact(2).map(|c| u16::from_be_bytes([c[0], c[1]]))).map(|c| c.unwrap_or('_')).collect() }

impl Reader for Iso {
    fn name(&self) -> &'static str { "iso9660" }
    fn magic(&self) -> i64 { 0x9660 }
    fn root(&self) -> Id { (0, self.root as u64) }

    fn meta(&mut self, id: Id) -> R<Meta> {
        let e = self.find(id)?;
        let (mode, uid, gid, links) = e.rock.mode.unwrap_or((if e.dir { S_IFDIR | 0o555 } else { S_IFREG | 0o444 }, 0, 0, if e.dir { 2 } else { 1 }));
        // (what is a directory is decided by the entry, whatever the mode says)
        let mode = if e.dir { mode & !S_IFMT | S_IFDIR } else if mode & S_IFMT == S_IFDIR { mode & !S_IFMT | S_IFREG } else { mode };
        let size = match mode & S_IFMT { S_IFREG => self.pieces(id)?.1, S_IFLNK => e.rock.link.len() as u64, _ => 0 };
        Ok(Meta { mode, uid, gid, size, t: Times::secs(e.time), links: links.clamp(1, 65000) as u16, xattr: false, fl: 0 })
    }

    fn read_dir(&mut self, id: Id) -> R<Vec<(String, Id, u8)>> {
        let l = self.scan(id.1 as u32)?;
        let mut v: Vec<(String, Id, u8)> = Vec::with_capacity(l.len());
        let mut going = false;
        for e in &l[2..] {
            // (the further pieces of a large file; what was moved elsewhere because it was too deep)
            let first = !core::mem::replace(&mut going, e.more);
            if !first || e.rock.moved { continue; }
            let n = self.name_of(e);
            if n.is_empty() || n == "." || n == ".." || n.contains('/') || n.contains('\0') { continue; }
            let (to, t) = match e.rock.child {
                Some(b) => ((0, b as u64), 2),
                None if e.dir => ((0, e.block as u64), 2),
                None => ((1, e.at), match e.rock.mode.map_or(S_IFREG, |m| m.0) & S_IFMT { 0x1000 => 5, 0x2000 => 3, 0x6000 => 4, 0xA000 => 7, 0xC000 => 6, _ => 1 }),
            };
            v.push((n, to, t));
        }
        Ok(v)
    }

    fn parent(&mut self, id: Id) -> R<Id> {
        let l = self.scan(id.1 as u32)?;
        Ok((0, l[1].rock.up.unwrap_or(l[1].block) as u64))
    }

    fn read_link(&mut self, id: Id) -> R<String> {
        let mut t = self.find(id)?.rock.link;
        if t.last() == Some(&0) { t.pop(); }
        if t.is_empty() { Err("not a link") } else { Ok(String::from_utf8_lossy(&t).into_owned()) }
    }

    fn read_at(&mut self, id: Id, off: u64, buf: &mut [u8]) -> R<()> {
        let bs = self.bs;
        let (p, size) = self.pieces(id)?;
        let left = size.saturating_sub(off).min(buf.len() as u64) as usize;
        let p = p.to_vec();
        buf[left..].fill(0);
        for (from, block, n) in p {
            let (a, e) = (off.max(from), (off + left as u64).min(from + n));
            if a >= e { continue; }
            if !self.src.read(self.dev, block as u64 * bs + a - from, &mut buf[(a - off) as usize..(e - off) as usize]) { return Err("cannot be read"); }
        }
        Ok(())
    }

    fn where_is(&mut self, id: Id, off: u64, len: usize) -> Option<Vec<(usize, u64, usize)>> {
        let (bs, dev, end) = (self.bs, self.dev, off + len as u64);
        let (p, size) = self.pieces(id).ok()?;
        // (what is behind the end is not zeros on the disc)
        if size < end { return None; }
        Some(p.iter().filter_map(|&(from, block, n)| { let (a, e) = (off.max(from), end.min(from + n)); (a < e).then(|| (dev, block as u64 * bs + a - from, (e - a) as usize)) }).collect())
    }

    fn read_dev(&mut self, id: Id) -> R<u32> { Ok(self.find(id)?.rock.dev) }
    fn read_xattrs(&mut self, _: Id) -> R<Vec<(String, Vec<u8>)>> { Ok(Vec::new()) }
    fn space(&mut self) -> Space { Space { bs: self.bs, blocks: self.blocks, free: 0, inodes: 0, free_inodes: 0 } }
    fn describe(&self) -> String { format!("ISO 9660{}, label \"{}\"", if self.rock.is_some() { " with Rock Ridge" } else if self.joliet { " with Joliet" } else { "" }, self.label) }
}
