//! For file systems that are only read here (Btrfs, XFS, ISO 9660, UDF): what one has to know
//! (`Reader`), and the face the rest of the kernel sees (`ReadOnly`, a
//! `DiskFs`). Files are called by whatever the format uses, a tree and a
//! 64-bit number; the numbers of 32 bits the kernel works with are given out
//! here, for as long as the volume is mounted.
use super::diskfs::{DiskFs, Space, R};
use super::ext2::Meta;
use alloc::boxed::Box;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;

/// The tree (Btrfs: the subvolume; else 0) and the number in it.
pub type Id = (u64, u64);

/// Where the bytes come from.
pub trait Source: Send {
    fn read(&self, dev: usize, off: u64, buf: &mut [u8]) -> bool;
    /// Every disk and partition there is, for file systems on more than one.
    fn all(&self) -> Vec<usize>;
    fn say(&self, text: &str);
    fn size(&self, dev: usize) -> u64;
}

pub trait Reader: Send {
    fn name(&self) -> &'static str;
    fn magic(&self) -> i64;
    fn root(&self) -> Id;
    fn meta(&mut self, id: Id) -> R<Meta>;
    /// Without "." and "..".
    fn read_dir(&mut self, id: Id) -> R<Vec<(String, Id, u8)>>;
    fn parent(&mut self, id: Id) -> R<Id>;
    fn read_link(&mut self, id: Id) -> R<String>;
    /// Zeros behind the end.
    fn read_at(&mut self, id: Id, off: u64, buf: &mut [u8]) -> R<()>;
    fn where_is(&mut self, _id: Id, _off: u64, _len: usize) -> Option<Vec<(usize, u64, usize)>> { None }
    /// major << 20 | minor
    fn read_dev(&mut self, id: Id) -> R<u32>;
    fn read_xattrs(&mut self, id: Id) -> R<Vec<(String, Vec<u8>)>>;
    fn space(&mut self) -> Space;
    fn describe(&self) -> String;
}

/// Numbers from here on are places in `far`.
const FAR: u32 = 1 << 31;

pub struct ReadOnly { fs: Box<dyn Reader>, dev: usize, main: u64, far: Vec<Id>, known: BTreeMap<Id, u32> }

const RO: &str = "this file system can only be read";

impl ReadOnly {
    pub fn new(dev: usize, fs: Box<dyn Reader>) -> ReadOnly { let r = fs.root();
        let mut s = ReadOnly { fs, dev, main: r.0, far: Vec::new(), known: BTreeMap::new() };
        if r.1 >= FAR as u64 { s.number(r); }
        s
    }

    fn id(&self, ino: u32) -> R<Id> { if ino < FAR { Ok((self.main, ino as u64)) } else { self.far.get((ino - FAR) as usize).copied().ok_or("no such file number") } }

    fn number(&mut self, id: Id) -> u32 {
        if id.0 == self.main && id.1 < FAR as u64 { return id.1 as u32; }
        let far = &mut self.far;
        *self.known.entry(id).or_insert_with(|| { far.push(id); FAR + (far.len() - 1) as u32 })
    }
}

impl DiskFs for ReadOnly {
    fn dev(&self) -> usize { self.dev }
    fn name(&self) -> &'static str { self.fs.name() }
    fn magic(&self) -> i64 { self.fs.magic() }
    fn read_only(&self) -> bool { true }
    // (its number is a small one in both formats, or gets one at once)
    fn root(&self) -> u32 { let r = self.fs.root(); if r.1 < FAR as u64 { r.1 as u32 } else { FAR } }
    fn meta(&mut self, ino: u32) -> R<Meta> { let id = self.id(ino)?; self.fs.meta(id) }
    fn read_dir(&mut self, ino: u32) -> R<Vec<(String, u32, u8)>> {
        let id = self.id(ino)?;
        Ok(self.fs.read_dir(id)?.into_iter().map(|(n, i, t)| (n, self.number(i), t)).collect())
    }
    fn parent(&mut self, ino: u32) -> R<u32> { let id = self.id(ino)?; let p = self.fs.parent(id)?; Ok(self.number(p)) }
    fn read_link(&mut self, ino: u32) -> R<String> { let id = self.id(ino)?; self.fs.read_link(id) }
    fn read_file(&mut self, ino: u32) -> R<Vec<u8>> {
        let id = self.id(ino)?;
        let size = self.fs.meta(id)?.size as usize;
        let mut v = Vec::new();
        v.try_reserve_exact(size).map_err(|_| "out of memory")?;
        v.resize(size, 0);
        self.fs.read_at(id, 0, &mut v)?;
        Ok(v)
    }
    fn read_pages(&mut self, ino: u32, idx: u64, buf: &mut [u8]) -> R<()> { let id = self.id(ino)?; self.fs.read_at(id, idx * 4096, buf) }
    fn where_is(&mut self, ino: u32, idx: u64, n: usize) -> Option<Vec<(usize, u64, usize)>> { let id = self.id(ino).ok()?; self.fs.where_is(id, idx * 4096, n * 4096) }
    fn special(&self) -> bool { true }
    fn read_dev(&mut self, ino: u32) -> R<u32> { let id = self.id(ino)?; self.fs.read_dev(id) }
    fn read_xattrs(&mut self, ino: u32) -> R<Vec<(String, Vec<u8>)>> { let id = self.id(ino)?; self.fs.read_xattrs(id) }
    fn space(&mut self) -> Space { self.fs.space() }
    fn describe(&self) -> String { self.fs.describe() }
    fn pending(&self) -> usize { 0 }
    fn commit(&mut self) -> R<()> { Ok(()) }
    fn alloc_inode(&mut self, _: u16, _: u32) -> R<u32> { Err(RO) }
    fn free_inode(&mut self, _: u32) -> R<()> { Err(RO) }
    fn set_meta(&mut self, _: u32, _: u16, _: u32, _: u32, _: super::vfs::Times, _: u16) -> R<()> { Err(RO) }
    fn write_file(&mut self, _: u32, _: &[u8], _: usize) -> R<()> { Err(RO) }
    fn write_pages(&mut self, _: u32, _: &[(u64, &[u8])], _: u64) -> R<()> { Err(RO) }
    fn write_link(&mut self, _: u32, _: &str) -> R<()> { Err(RO) }
    fn write_dir(&mut self, _: u32, _: u32, _: &[(String, u32, u8)]) -> R<()> { Err(RO) }
    fn write_xattrs(&mut self, _: u32, _: &[(String, Vec<u8>)]) -> R<()> { Err(RO) }
}

/// CRC-32C as both formats use it.
pub fn crc32c(data: &[u8]) -> u32 { !crc32c_on(!0, data) }
/// The sum in gzip files.
pub fn crc32(data: &[u8]) -> u32 { static T: [[u32; 256]; 8] = crc_table(0xEDB8_8320); !crc_on(&T, !0, data) }

const fn crc_table(poly: u32) -> [[u32; 256]; 8] {
    let mut t = [[0u32; 256]; 8];
    let mut i = 0;
    while i < 256 {
        let (mut c, mut k) = (i as u32, 0);
        while k < 8 { c = if c & 1 != 0 { c >> 1 ^ poly } else { c >> 1 }; k += 1; }
        t[0][i] = c;
        i += 1;
    }
    let mut n = 1;
    while n < 8 {
        let mut i = 0;
        while i < 256 { let c = t[n - 1][i]; t[n][i] = c >> 8 ^ t[0][(c & 0xff) as usize]; i += 1; }
        n += 1;
    }
    t
}
pub fn crc32c_on(c: u32, data: &[u8]) -> u32 { static T: [[u32; 256]; 8] = crc_table(0x82F6_3B78); crc_on(&T, c, data) }

#[allow(non_snake_case)]
fn crc_on(T: &[[u32; 256]; 8], mut c: u32, data: &[u8]) -> u32 {
    let mut w = data.chunks_exact(8);
    for b in &mut w {
        let a = c ^ u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
        c = T[7][(a & 255) as usize] ^ T[6][(a >> 8 & 255) as usize] ^ T[5][(a >> 16 & 255) as usize] ^ T[4][(a >> 24) as usize]
            ^ T[3][b[4] as usize] ^ T[2][b[5] as usize] ^ T[1][b[6] as usize] ^ T[0][b[7] as usize];
    }
    for &b in w.remainder() { c = c >> 8 ^ T[0][((c ^ b as u32) & 255) as usize]; }
    c
}

/// XXH64 with seed 0.
pub fn xxh64(data: &[u8]) -> u64 {
    const P: [u64; 5] = [0x9E37_79B1_85EB_CA87, 0xC2B2_AE3D_27D4_EB4F, 0x1656_67B1_9E37_79F9, 0x85EB_CA77_C2B2_AE63, 0x27D4_EB2F_1656_67C5];
    let le = |b: &[u8]| u64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]);
    let round = |a: u64, x: u64| a.wrapping_add(x.wrapping_mul(P[1])).rotate_left(31).wrapping_mul(P[0]);
    let mut rest = data;
    let mut h = if data.len() >= 32 {
        let mut v = [P[0].wrapping_add(P[1]), P[1], 0, 0u64.wrapping_sub(P[0])];
        let mut w = data.chunks_exact(32);
        for b in &mut w { for i in 0..4 { v[i] = round(v[i], le(&b[i * 8..])); } }
        rest = w.remainder();
        let mut h = v[0].rotate_left(1).wrapping_add(v[1].rotate_left(7)).wrapping_add(v[2].rotate_left(12)).wrapping_add(v[3].rotate_left(18));
        for x in v { h = (h ^ round(0, x)).wrapping_mul(P[0]).wrapping_add(P[3]); }
        h
    } else { P[4] };
    h = h.wrapping_add(data.len() as u64);
    while rest.len() >= 8 { h = (h ^ round(0, le(rest))).rotate_left(27).wrapping_mul(P[0]).wrapping_add(P[3]); rest = &rest[8..]; }
    if rest.len() >= 4 { h = (h ^ (u32::from_le_bytes([rest[0], rest[1], rest[2], rest[3]]) as u64).wrapping_mul(P[0])).rotate_left(23).wrapping_mul(P[1]).wrapping_add(P[2]); rest = &rest[4..]; }
    for &b in rest { h = (h ^ (b as u64).wrapping_mul(P[4])).rotate_left(11).wrapping_mul(P[0]); }
    h = (h ^ h >> 33).wrapping_mul(P[1]);
    h = (h ^ h >> 29).wrapping_mul(P[2]);
    h ^ h >> 32
}
