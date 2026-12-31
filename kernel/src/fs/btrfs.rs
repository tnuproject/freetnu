//! Btrfs, read only.
//!
//! Everything is a tree: nodes of 16 KiB (mostly) with sorted keys (number,
//! type, offset). The tree of roots names the others: one for each subvolume,
//! one with the checksums of the data. Addresses are those of a space of its
//! own; the chunk tree says on which disks its pieces are, and in what
//! arrangement (RAID 0, 1, 10, 5 and 6, or twice on one disk).
//!
//! Every node and every block of data has a checksum. If one is wrong, or a
//! disk does not answer, the other copy is taken, or what is missing is worked
//! out from the rest (one disk's worth). A disk that is not there is no reason
//! not to mount the others, as nothing is written here.
//!
//! Not here: disks with zones, the new extent tree and the stripe tree (both
//! still experiments of Linux), and replaying the log that fsync(2) leaves
//! after a crash; the kernel's log says so when there is one.
use super::diskfs::{Space, R};
use super::ext2::{Meta, FT_DIR, S_IFDIR, S_IFLNK, S_IFMT, S_IFREG};
use super::lzo;
use super::reader::{crc32c, xxh64, Id, Reader, Source};
use super::vfs::{ns_of, Times};
use crate::drivers::block::kdf;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;

const BAD: &str = "damaged (Btrfs)";
const SUPER: u64 = 65536;
const INODE: u8 = 1; const INODE_REF: u8 = 12; const XATTR: u8 = 24; const DIR_ITEM: u8 = 84; const DIR_INDEX: u8 = 96; const EXTENT_DATA: u8 = 108;
const SUM: u8 = 128; const ROOT_ITEM: u8 = 132; const ROOT_BACKREF: u8 = 144; const ROOT_REF: u8 = 156; const CHUNK: u8 = 228;
const ROOTS: u64 = 1; const FS: u64 = 5; const ROOTS_DIR: u64 = 6; const SUMS: u64 = 7;
/// The directory at the top of every subvolume.
const TOP: u64 = 256;
/// Where a snapshot has a subvolume that did not come along: an empty directory.
const EMPTY: u64 = 2;

fn le16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }
fn le32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) }
fn le64(b: &[u8], o: usize) -> u64 { le32(b, o) as u64 | (le32(b, o + 4) as u64) << 32 }

pub fn probe(src: &dyn Source, dev: usize) -> bool { let mut b = [0u8; 512]; src.read(dev, SUPER, &mut b) && &b[64..72] == b"_BHRfS_M" }

/// Its name, if it is on this disk only.
pub fn alone(src: &dyn Source, dev: usize) -> Option<String> { let s = superblock(src, dev)?; (le64(&s, 136) == 1).then(|| { let l = &s[299..555]; String::from_utf8_lossy(&l[..l.iter().position(|b| *b == 0).unwrap_or(256)]).into_owned() }) }

type Key = (u64, u8, u64);
fn key(b: &[u8], o: usize) -> Key { (le64(b, o), b.get(o + 8).copied().unwrap_or(0), le64(b, o + 9)) }

/// A piece of the space of addresses.
struct Chunk { at: u64, len: u64, stripe: u64, kind: u64, sub: usize, on: Vec<(u64, u64)> }

type Node = Arc<Vec<u8>>;

pub struct Btrfs {
    src: Box<dyn Source>,
    /// number in the file system, device here
    devs: BTreeMap<u64, usize>,
    chunks: Vec<Chunk>,
    node: usize, sector: usize, sum: u16, total: u64, used: u64, uuid: [u8; 16], label: String,
    /// where the trees begin (address, level), as far as they were asked for
    roots: BTreeMap<u64, (u64, u8)>,
    top: u64, sums: Option<(u64, u8)>,
    nodes: Vec<(u64, u64, Node)>, clock: u64,
    /// unpacked data used last
    last: Vec<(u64, Arc<Vec<u8>>)>,
}

impl Btrfs {
    /// `sub`: "" for the default, a number, or "/" and the path of a subvolume.
    pub fn mount(src: Box<dyn Source>, dev: usize, sub: &str) -> R<Btrfs> {
        let sb = superblock(&*src, dev).ok_or("no Btrfs here, or its superblock is damaged")?;
        let inc = le64(&sb, 188);
        if inc & 0x1000 != 0 { return Err("Btrfs on disks with zones is not supported"); }
        if inc & !0x10FFF != 0 { return Err("made by a newer Btrfs, with features not known here"); }
        let (node, sector) = (le32(&sb, 148) as usize, le32(&sb, 144) as usize);
        if !(4096..=65536).contains(&node) || !node.is_power_of_two() || !(4096..=65536).contains(&sector) || !sector.is_power_of_two() { return Err(BAD); }
        let mut uuid = [0; 16];
        uuid.copy_from_slice(&sb[32..48]);
        let label = &sb[299..555];
        let label = String::from_utf8_lossy(&label[..label.iter().position(|b| *b == 0).unwrap_or(256)]).into_owned();
        let mut f = Btrfs { src, devs: BTreeMap::new(), chunks: Vec::new(), node, sector, sum: le16(&sb, 196), total: le64(&sb, 112), used: le64(&sb, 120), uuid, label, roots: BTreeMap::new(), top: FS, sums: None, nodes: Vec::new(), clock: 0, last: Vec::new() };
        // the other disks
        let many = le64(&sb, 136);
        f.devs.insert(le64(&sb, 201), dev);
        if many > 1 {
            for d in f.src.all() {
                if d == dev || !probe(&*f.src, d) { continue; }
                if let Some(o) = superblock(&*f.src, d) { if o[32..48] == uuid { f.devs.entry(le64(&o, 201)).or_insert(d); } }
            }
            if (f.devs.len() as u64) < many { let t = format!("btrfs: {} of {} disks are here; what is on the others is worked out from the copies, where there are any", f.devs.len(), many); f.src.say(&t); }
        }
        // the first chunks are in the superblock; they say where the others are
        let n = (le32(&sb, 160) as usize).min(2048);
        let (a, mut o) = (&sb[811..811 + n], 0);
        while o + 17 + 80 <= n { let k = key(a, o); let len = 48 + le16(a, o + 17 + 44) as usize * 32; f.chunk(k.2, a.get(o + 17..o + 17 + len).ok_or(BAD)?)?; o += 17 + len; }
        f.chunks.sort_by_key(|c| c.at);
        let mut all = Vec::new();
        f.scan((le64(&sb, 88), sb[199]), (TOP, CHUNK, 0), (TOP, CHUNK, u64::MAX), &mut |k, v| { all.push((k.2, v.to_vec())); true })?;
        f.chunks.clear();
        for (at, v) in all { f.chunk(at, &v)?; }
        f.chunks.sort_by_key(|c| c.at);
        f.roots.insert(ROOTS, (le64(&sb, 80), sb[198]));
        f.sums = f.tree(SUMS).ok();
        if le64(&sb, 96) != 0 { f.src.say("btrfs: the disk was not unmounted by the system that wrote it. The log of the last moments is not replayed: files that were saved just before can be older or missing (Linux completes them when it mounts the disk)"); }
        // which of the subvolumes
        if let Ok(n) = sub.parse::<u64>() { f.top = if n == 0 { FS } else { n }; } else if !sub.is_empty() {
            let mut at = (FS, TOP);
            for part in sub.split('/').filter(|p| !p.is_empty()) { at = f.read_dir(at)?.into_iter().find(|e| e.0 == part).ok_or("there is no such subvolume")?.1; }
            if at.1 != TOP { return Err("this is no subvolume"); }
            f.top = at.0;
        } else {
            let mut d = FS;
            let r = f.roots[&ROOTS];
            f.scan(r, (ROOTS_DIR, DIR_ITEM, 0), (ROOTS_DIR, DIR_ITEM, u64::MAX), &mut |_, v| { if v.get(30..30 + le16(v, 27) as usize) == Some(b"default") { d = le64(v, 0); } true })?;
            f.top = d;
        }
        f.tree(f.top).map_err(|_| "there is no such subvolume")?;
        Ok(f)
    }

    /// All disks it is on that are here.
    pub fn disks(&self) -> Vec<usize> { self.devs.values().copied().collect() }

    fn chunk(&mut self, at: u64, v: &[u8]) -> R<()> {
        let n = le16(v, 44) as usize;
        if v.len() < 48 + n * 32 || n == 0 { return Err(BAD); }
        let c = Chunk { at, len: le64(v, 0), stripe: le64(v, 16), kind: le64(v, 24), sub: le16(v, 46).max(1) as usize, on: (0..n).map(|i| (le64(v, 48 + i * 32), le64(v, 56 + i * 32))).collect() };
        if c.stripe == 0 || c.kind & 0x40 != 0 && n % c.sub != 0 || c.kind & 0x80 != 0 && n < 2 || c.kind & 0x100 != 0 && n < 3 { return Err(BAD); }
        self.chunks.push(c);
        Ok(())
    }

    /// Copy number `copy` of the bytes at an address (all in one stripe).
    /// None: there is no such copy; false: it could not be read.
    fn copy(&self, at: u64, copy: usize, buf: &mut [u8]) -> Option<bool> {
        let i = self.chunks.partition_point(|c| c.at <= at).checked_sub(1)?;
        let c = &self.chunks[i];
        let off = at - c.at;
        if off + buf.len() as u64 > c.len { return None; }
        let rd = |s: usize, at: u64, buf: &mut [u8]| { let (d, o) = c.on[s]; self.devs.get(&d).is_some_and(|d| self.src.read(*d, o + at, buf)) };
        let (nr, rest, n) = (off / c.stripe, off % c.stripe, c.on.len());
        match c.kind & 0x7F8 {
            // one after the other on the disks
            0x08 => (copy == 0).then(|| rd((nr % n as u64) as usize, nr / n as u64 * c.stripe + rest, buf)),
            0x40 => { let f = (n / c.sub) as u64; (copy < c.sub).then(|| rd((nr % f) as usize * c.sub + copy, nr / f * c.stripe + rest, buf)) }
            k @ (0x80 | 0x100) => {
                let data = n - if k == 0x80 { 1 } else { 2 };
                let row = nr / data as u64;
                let place = |i: usize| ((i as u64 + row) % n as u64) as usize;
                let (mine, at) = ((nr % data as u64) as usize, row * c.stripe + rest);
                match copy {
                    0 => Some(rd(place(mine), at, buf)),
                    // what all others and the parity make together
                    1 => {
                        let mut o = vec![0u8; buf.len()];
                        buf.fill(0);
                        for i in (0..=data).filter(|i| *i != mine) { if !rd(place(i), at, &mut o) { return Some(false); } for (a, b) in buf.iter_mut().zip(&o) { *a ^= b; } }
                        Some(true)
                    }
                    _ => None,
                }
            }
            _ => (copy < n).then(|| rd(copy, off, buf)),
        }
    }

    /// Bytes until the next disk's turn.
    fn run(&self, at: u64) -> R<u64> {
        let i = self.chunks.partition_point(|c| c.at <= at).checked_sub(1).ok_or(BAD)?;
        let c = &self.chunks[i];
        let off = at - c.at;
        if off >= c.len { return Err(BAD); }
        Ok(if c.kind & 0x1C8 != 0 { c.stripe - off % c.stripe } else { c.len - off })
    }

    fn sum_size(&self) -> usize { match self.sum { 0 => 4, 1 => 8, _ => 32 } }
    fn right(&self, data: &[u8], sum: &[u8]) -> bool { summed(self.sum, data, sum) }

    fn read_node(&mut self, at: u64) -> R<Node> {
        self.clock += 1;
        if let Some(n) = self.nodes.iter_mut().find(|n| n.0 == at) { n.1 = self.clock; return Ok(n.2.clone()); }
        let mut b = vec![0u8; self.node];
        let mut copy = 0;
        loop {
            // (a node can go over the end of a stripe in old file systems)
            let (mut done, mut ok) = (0, true);
            while done < b.len() {
                let n = (self.run(at + done as u64)? as usize).min(b.len() - done);
                match self.copy(at + done as u64, copy, &mut b[done..done + n]) { None => return Err("a node of a tree cannot be read (Btrfs)"), Some(r) => ok &= r }
                done += n;
            }
            if ok && self.right(&b[32..], &b[..32]) && le64(&b, 48) == at { break; }
            copy += 1;
        }
        if self.nodes.len() >= 256 { let i = (0..self.nodes.len()).min_by_key(|i| self.nodes[*i].1).unwrap_or(0); self.nodes.swap_remove(i); }
        let n = Arc::new(b);
        self.nodes.push((at, self.clock, n.clone()));
        Ok(n)
    }

    /// The items with keys from `min` to `max`, until `f` says false.
    fn scan(&mut self, root: (u64, u8), min: Key, max: Key, f: &mut dyn FnMut(Key, &[u8]) -> bool) -> R<()> {
        let mut path: Vec<(Node, usize)> = Vec::new();
        let (mut at, mut level) = (root.0, root.1);
        loop {
            let n = self.read_node(at)?;
            let count = le32(&n, 96) as usize;
            if n[100] != level || 101 + count * if level == 0 { 25 } else { 33 } > n.len() { return Err(BAD); }
            if level > 0 {
                // the last one that begins before what is looked for
                let i = (0..count).collect::<Vec<_>>().partition_point(|i| key(&n, 101 + i * 33) <= min).saturating_sub(1);
                if count == 0 { return Err(BAD); }
                at = le64(&n, 101 + i * 33 + 17);
                path.push((n, i));
                level -= 1;
                continue;
            }
            for i in first(&n, count, min)..count {
                let k = key(&n, 101 + i * 25);
                if k > max { return Ok(()); }
                let (o, l) = (101 + le32(&n, 101 + i * 25 + 17) as usize, le32(&n, 101 + i * 25 + 21) as usize);
                if !f(k, n.get(o..o + l).ok_or(BAD)?) { return Ok(()); }
            }
            // the next leaf: up until there is something to the right, and down again
            loop {
                let Some((n, i)) = path.pop() else { return Ok(()) };
                level += 1;
                let i = i + 1;
                if i >= le32(&n, 96) as usize { continue; }
                if key(&n, 101 + i * 33) > max { return Ok(()); }
                at = le64(&n, 101 + i * 33 + 17);
                path.push((n, i));
                level -= 1;
                break;
            }
        }
    }

    /// The last item that is not behind `k`, with the same number and type.
    fn before(&mut self, root: (u64, u8), k: Key) -> R<Option<u64>> {
        let (mut at, mut level) = root;
        let mut left: Option<(u64, u8)> = None;
        loop {
            let n = self.read_node(at)?;
            let count = le32(&n, 96) as usize;
            if n[100] != level || 101 + count * if level == 0 { 25 } else { 33 } > n.len() { return Err(BAD); }
            let w = if level == 0 { 25 } else { 33 };
            let (mut lo, mut hi) = (0, count);
            while lo < hi { let m = (lo + hi) / 2; if key(&n, 101 + m * w) <= k { lo = m + 1; } else { hi = m; } }
            if level == 0 {
                if lo > 0 { let g = key(&n, 101 + (lo - 1) * 25); return Ok((g.0 == k.0 && g.1 == k.1).then_some(g.2)); }
                // the last of the leaf to the left
                let Some((a, l)) = left.take() else { return Ok(None) };
                (at, level) = (a, l);
                loop { if level == 0 { break; } let n = self.read_node(at)?; let c = le32(&n, 96) as usize; if c == 0 { return Err(BAD); } at = le64(&n, 101 + (c - 1) * 33 + 17); level -= 1; }
                continue;
            }
            if lo == 0 { return Ok(None); }
            if lo > 1 { left = Some((le64(&n, 101 + (lo - 2) * 33 + 17), level - 1)); }
            at = le64(&n, 101 + (lo - 1) * 33 + 17);
            level -= 1;
        }
    }

    fn get(&mut self, tree: u64, k: Key) -> R<Option<Vec<u8>>> {
        let r = self.tree(tree)?;
        let mut v = None;
        self.scan(r, k, k, &mut |_, d| { v = Some(d.to_vec()); false })?;
        Ok(v)
    }

    fn tree(&mut self, n: u64) -> R<(u64, u8)> {
        if let Some(r) = self.roots.get(&n) { return Ok(*r); }
        let mut r = None;
        self.scan(self.roots[&ROOTS], (n, ROOT_ITEM, 0), (n, ROOT_ITEM, u64::MAX), &mut |_, v| { if v.len() >= 239 { r = Some((le64(v, 176), v[238])); } true })?;
        let r = r.ok_or("there is no such tree (Btrfs)")?;
        self.roots.insert(n, r);
        Ok(r)
    }

    fn inode(&mut self, id: Id) -> R<Vec<u8>> {
        if id.1 == EMPTY { let mut v = vec![0u8; 160]; v[40] = 1; v[52..56].copy_from_slice(&(S_IFDIR as u32 | 0o755).to_le_bytes()); return Ok(v); }
        self.get(id.0, (id.1, INODE, 0))?.filter(|v| v.len() >= 160).ok_or("no such file (Btrfs)")
    }

    /// Reads whole sectors at an address. Data have sums, if `sums`.
    fn data(&mut self, at: u64, buf: &mut [u8], sums: bool) -> R<()> {
        let (ss, w) = (self.sector, self.sum_size());
        let mut done = 0;
        while done < buf.len() {
            let a = at + done as u64;
            let n = (self.run(a)? as usize).min(buf.len() - done).min(1 << 20);
            let mut want: Vec<u8> = Vec::new();
            let mut have = vec![false; n.div_ceil(ss)];
            if let (true, Some(r)) = (sums, self.sums) {
                want.resize(have.len() * w, 0);
                let end = a + n as u64;
                let from = self.before(r, (SUM_OBJECT, SUM, a))?.unwrap_or(a);
                self.scan(r, (SUM_OBJECT, SUM, from), (SUM_OBJECT, SUM, end - 1), &mut |k, v| {
                    for (i, s) in v.chunks_exact(w).enumerate() { let x = k.2 + (i * ss) as u64; if x >= a && x < end { let j = ((x - a) as usize) / ss; have[j] = true; want[j * w..j * w + w].copy_from_slice(s); } }
                    true
                })?;
            }
            let b = &mut buf[done..done + n];
            let wrong = |f: &Btrfs, b: &[u8]| -> Vec<usize> { (0..have.len()).filter(|&j| have[j] && !f.right(&b[j * ss..((j + 1) * ss).min(b.len())], &want[j * w..j * w + w])).collect() };
            let mut left: Vec<usize> = match self.copy(a, 0, b) { None => return Err(BAD), Some(true) => wrong(self, b), Some(false) => (0..have.len()).collect() };
            // block by block from the other copies
            let mut copy = 1;
            while !left.is_empty() {
                let mut still = Vec::new();
                for j in left {
                    let (x, y) = (j * ss, ((j + 1) * ss).min(n));
                    match self.copy(a + x as u64, copy, &mut b[x..y]) { None => return Err("data that cannot be read or have a wrong checksum (Btrfs)"), Some(ok) => if !ok || have[j] && !self.right(&b[x..y], &want[j * w..j * w + w]) { still.push(j); } }
                }
                left = still;
                copy += 1;
            }
            done += n;
        }
        Ok(())
    }

    /// The unpacked data of an extent.
    fn unpacked(&mut self, at: u64, len: usize, how: u8, size: usize, sums: bool) -> R<Arc<Vec<u8>>> {
        if let Some(p) = self.last.iter().position(|l| l.0 == at) { let l = self.last.remove(p); let r = l.1.clone(); self.last.push(l); return Ok(r); }
        // (Linux makes no more than 128 KiB out of one)
        if len > 1 << 20 || size > 1 << 20 { return Err(BAD); }
        let mut b = vec![0u8; len];
        self.data(at, &mut b, sums)?;
        let v = Arc::new(unpack(&b, how, size, self.sector)?);
        if self.last.len() >= 8 { self.last.remove(0); }
        self.last.push((at, v.clone()));
        Ok(v)
    }

    fn xattrs(&mut self, id: Id, f: &mut dyn FnMut(&[u8], &[u8])) -> R<()> {
        if id.1 == EMPTY { return Ok(()); }
        let r = self.tree(id.0)?;
        self.scan(r, (id.1, XATTR, 0), (id.1, XATTR, u64::MAX), &mut |_, v| {
            let mut o = 0;
            while o + 30 <= v.len() { let (d, n) = (le16(v, o + 25) as usize, le16(v, o + 27) as usize); let Some(x) = v.get(o + 30..o + 30 + n + d) else { break }; f(&x[..n], &x[n..]); o += 30 + n + d; }
            true
        })
    }
}

const SUM_OBJECT: u64 = -10i64 as u64;

/// The place of the first key in a leaf that is not before `min`.
fn first(n: &[u8], count: usize, min: Key) -> usize {
    let (mut lo, mut hi) = (0, count);
    while lo < hi { let m = (lo + hi) / 2; if key(n, 101 + m * 25) < min { lo = m + 1; } else { hi = m; } }
    lo
}

fn summed(how: u16, data: &[u8], sum: &[u8]) -> bool {
    match how {
        0 => sum[..4] == crc32c(data).to_le_bytes(),
        1 => sum[..8] == xxh64(data).to_le_bytes(),
        2 => sum[..32] == kdf::hash(kdf::Hash::Sha256, data)[..],
        3 => sum[..32] == kdf::blake2b(data, 32)[..],
        _ => false,
    }
}

/// The newest of the superblocks that are whole.
fn superblock(src: &dyn Source, dev: usize) -> Option<Vec<u8>> {
    let mut best: Option<Vec<u8>> = None;
    for at in [SUPER, 64 << 20, 256 << 30] {
        let mut b = vec![0u8; 4096];
        if !src.read(dev, at, &mut b) || &b[64..72] != b"_BHRfS_M" || le64(&b, 48) != at || !summed(le16(&b, 196), &b[32..], &b[..32]) { continue; }
        if best.as_ref().is_none_or(|o| le64(&b, 72) > le64(o, 72)) { best = Some(b); }
    }
    best
}

fn unpack(b: &[u8], how: u8, size: usize, sector: usize) -> R<Vec<u8>> {
    let mut v: Vec<u8> = Vec::with_capacity(size);
    match how {
        1 => v = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(b, size).or_else(|e| if e.output.len() == size { Ok(e.output) } else { Err("damaged data (zlib)") })?,
        2 => {
            // pieces of a sector, each with its length before it, which is never cut by the end of a sector
            let all = (le32(b, 0) as usize).min(b.len());
            let mut o = 4;
            while o < all && v.len() < size {
                if sector - o % sector < 4 { o = o.next_multiple_of(sector); }
                let n = le32(b, o) as usize;
                let s = b.get(o + 4..o + 4 + n).ok_or("damaged data (LZO)")?;
                lzo::unpack(s, &mut v, sector)?;
                o += 4 + n;
            }
        }
        3 => {
            use ruzstd::decoding::{BlockDecodingStrategy, FrameDecoder};
            let mut d = FrameDecoder::new();
            let mut s = b;
            d.init(&mut s).map_err(|_| "damaged data (zstd)")?;
            d.decode_blocks(&mut s, BlockDecodingStrategy::All).map_err(|_| "damaged data (zstd)")?;
            v = d.collect().unwrap_or_default();
        }
        _ => return Err("packed in a way not known here (Btrfs)"),
    }
    // (what is missing at the end was zeros)
    v.resize(size, 0);
    Ok(v)
}

impl Reader for Btrfs {
    fn name(&self) -> &'static str { "btrfs" }
    fn magic(&self) -> i64 { 0x9123_683E }
    fn root(&self) -> Id { (self.top, TOP) }

    fn meta(&mut self, id: Id) -> R<Meta> {
        let v = self.inode(id)?;
        let mode = le32(&v, 52) as u16;
        let size = if matches!(mode & S_IFMT, S_IFREG | S_IFLNK) { le64(&v, 16) } else { 0 };
        let mut any = false;
        self.xattrs(id, &mut |_, _| any = true)?;
        Ok(Meta { mode, uid: le32(&v, 44), gid: le32(&v, 48), size, t: { let t = |o: usize| ns_of(le64(&v, o) as i64, le32(&v, o + 8) as i64); Times { a: t(112), c: t(124), m: t(136), b: t(148) } }, links: le32(&v, 40).clamp(1, 65000) as u16, xattr: any, fl: 0 })
    }

    fn read_dir(&mut self, id: Id) -> R<Vec<(String, Id, u8)>> {
        if id.1 == EMPTY { return Ok(Vec::new()); }
        let r = self.tree(id.0)?;
        let mut l = Vec::new();
        self.scan(r, (id.1, DIR_INDEX, 0), (id.1, DIR_INDEX, u64::MAX), &mut |_, v| {
            if let Some(n) = v.get(30..30 + le16(v, 27) as usize) { l.push((String::from_utf8_lossy(n).into_owned(), key(v, 0), v[29])); }
            true
        })?;
        let mut o = Vec::with_capacity(l.len());
        for (n, k, t) in l {
            let to = if k.1 != ROOT_ITEM { (id.0, k.0) } else {
                // another subvolume, if this is where it belongs
                let mut here = false;
                self.scan(self.roots[&ROOTS], (id.0, ROOT_REF, k.0), (id.0, ROOT_REF, k.0), &mut |_, v| { here = le64(v, 0) == id.1; false })?;
                if here { (k.0, TOP) } else { (id.0, EMPTY) }
            };
            o.push((n, to, if k.1 == ROOT_ITEM { FT_DIR } else { t }));
        }
        Ok(o)
    }

    fn parent(&mut self, id: Id) -> R<Id> {
        if id == self.root() || id.1 == EMPTY { return Ok(self.root()); }
        let mut p = None;
        if id.1 == TOP {
            self.scan(self.roots[&ROOTS], (id.0, ROOT_BACKREF, 0), (id.0, ROOT_BACKREF, u64::MAX), &mut |k, v| { p = Some((k.2, le64(v, 0))); false })?;
        } else {
            let r = self.tree(id.0)?;
            self.scan(r, (id.1, INODE_REF, 0), (id.1, INODE_REF, u64::MAX), &mut |k, _| { p = Some((id.0, k.2)); false })?;
        }
        p.ok_or(BAD)
    }

    fn read_link(&mut self, id: Id) -> R<String> {
        let v = self.get(id.0, (id.1, EXTENT_DATA, 0))?.ok_or("not a link")?;
        if v.get(20) != Some(&0) || v[16] != 0 { return Err(BAD); }
        Ok(String::from_utf8_lossy(&v[21..]).into_owned())
    }

    fn read_at(&mut self, id: Id, off: u64, buf: &mut [u8]) -> R<()> {
        let i = self.inode(id)?;
        let left = le64(&i, 16).saturating_sub(off).min(buf.len() as u64) as usize;
        buf.fill(0);
        if left == 0 { return Ok(()); }
        let (buf, end) = (&mut buf[..left], off + left as u64);
        let sums = le64(&i, 64) & 1 == 0;
        let r = self.tree(id.0)?;
        let from = self.before(r, (id.1, EXTENT_DATA, off))?.unwrap_or(off);
        let mut l = Vec::new();
        self.scan(r, (id.1, EXTENT_DATA, from), (id.1, EXTENT_DATA, end - 1), &mut |k, v| { l.push((k.2, v.to_vec())); true })?;
        for (at, v) in l {
            if v.len() < 21 || le16(&v, 17) != 0 { return Err(BAD); }
            let (size, how) = (le64(&v, 8) as usize, v[16]);
            if v[20] == 0 {
                // in the tree itself
                let d = if how == 0 { v[21..].to_vec() } else { if size > 1 << 20 { return Err(BAD); } unpack(&v[21..], how, size, self.sector)? };
                let (a, z) = (at.max(off), (at + d.len() as u64).min(end));
                if a < z { buf[(a - off) as usize..(z - off) as usize].copy_from_slice(&d[(a - at) as usize..(z - at) as usize]); }
                continue;
            }
            if v.len() < 53 { return Err(BAD); }
            let (disk, dlen, skip, n) = (le64(&v, 21), le64(&v, 29) as usize, le64(&v, 37), le64(&v, 45));
            let (a, z) = (at.max(off), (at + n).min(end));
            // (a hole, or reserved and never written)
            if a >= z || disk == 0 || v[20] == 2 { continue; }
            let out = &mut buf[(a - off) as usize..(z - off) as usize];
            let in_ = skip + (a - at);
            if how != 0 { let d = self.unpacked(disk, dlen, how, size, sums)?; let d = d.get(in_ as usize..in_ as usize + out.len()).ok_or(BAD)?; out.copy_from_slice(d); continue; }
            let ss = self.sector as u64;
            let (x, y) = ((disk + in_) / ss * ss, (disk + in_ + out.len() as u64).next_multiple_of(ss));
            if x == disk + in_ && y - x == out.len() as u64 { self.data(x, out, sums)?; } else {
                let mut t = vec![0u8; (y - x) as usize];
                self.data(x, &mut t, sums)?;
                let s = (disk + in_ - x) as usize;
                out.copy_from_slice(&t[s..s + out.len()]);
            }
        }
        Ok(())
    }

    fn read_dev(&mut self, id: Id) -> R<u32> { let d = le64(&self.inode(id)?, 56); Ok(((d >> 20) as u32) << 20 | (d & 0xF_FFFF) as u32) }

    fn read_xattrs(&mut self, id: Id) -> R<Vec<(String, Vec<u8>)>> {
        let mut v = Vec::new();
        self.xattrs(id, &mut |n, d| v.push((String::from_utf8_lossy(n).into_owned(), d.to_vec())))?;
        Ok(v)
    }

    fn space(&mut self) -> Space { let bs = self.sector as u64; Space { bs, blocks: self.total / bs, free: self.total.saturating_sub(self.used) / bs, inodes: 0, free_inodes: 0 } }

    fn describe(&self) -> String {
        let h: String = self.uuid.iter().map(|x| format!("{:02x}", x)).collect();
        format!("fs=btrfs\nuuid={}-{}-{}-{}-{}\nlabel={}\nblock_size={}\ndisks={}\nsubvolume={}\n", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..], self.label, self.sector, self.devs.len(), self.top)
    }
}
