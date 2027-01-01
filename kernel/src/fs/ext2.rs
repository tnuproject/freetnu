//! ext2, ext3 and ext4: FreeTNU's root filesystem and the disks of others.
//!
//! What `mkfs.ext4` makes by default is read and written: extent-mapped and
//! block-mapped files, 64-bit group descriptors, flexible block groups,
//! meta block groups, checksums of all metadata (crc32c; crc16 of the
//! descriptors in older ones), a journal (JBD2), hashed directories (rebuilt
//! whenever the directory is rewritten; half-MD4, TEA and legacy hashes, one
//! or two index levels), small files and directories kept in the inode
//! (written back to blocks when they change), extended attributes (in the
//! inode and in an attribute block; POSIX ACLs in ext4's compact format),
//! large files, and the lists of deleted files that were still open when the
//! power failed. Linux, e2fsck, debugfs and dumpe2fs read and check it.
//!
//! What FreeTNU itself makes (`mkfs`) is a plainer one: 4 KiB blocks,
//! 256-byte inodes, extents, crc16 descriptors, a journal.
//!
//! Filesystems with features FreeTNU cannot update consistently (clusters
//! of blocks, quotas, encryption, case folding, multi-mount protection,
//! attributes in inodes of their own) are mounted read-only.
//!
//! Consistency follows ext3's "ordered" mode, with copy-on-write for file
//! data: changed data blocks are written to newly allocated blocks first, then every metadata block changed since the last commit
//! (inode tables, bitmaps, group descriptors, superblock, directory and
//! indirect blocks) goes to the journal as one transaction with a commit
//! block, and is then written to its home location. Blocks freed by a
//! transaction are not reused before it commits. A crash at any point leaves
//! either the old or the new metadata after journal replay at mount.
//!
//! This module only knows the disk format; `fs::diskroot` maps it to VFS
//! nodes.
use super::vfs::{ns_of, Times};
use crate::drivers::block;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

mod grow;

pub type R<T> = Result<T, &'static str>;

pub const ROOT_INO: u32 = 2;
const JOURNAL_INO: u32 = 8;
const LPF_INO: u32 = 11;
const EXT_MAGIC: u16 = 0xEF53;
/// A commit whose blocks are in the journal, on the way to the disk.
struct Half {
    /// The commit block is written too.
    sealed: bool,
    /// What the disk has to have for good before it goes on.
    ticket: u64,
    first: u32,
    /// Where the commit block goes.
    pos: u32,
    /// The journal was empty.
    fresh: bool,
    /// What `home` said before, should it fail.
    undo: Vec<(u32, Option<u32>)>,
    /// Blocks it gives back: nobody may have them before it has ended.
    freed: BTreeSet<u32>,
}

/// Blocks waiting to go home before that begins (the tests set 0).
pub static MOVE_FROM: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(1000);
/// Some file system has something to do for `tend`.
pub static TEND: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// In `Fs::home`: the copy in the journal has its first word blanked.
const ESCAPED: u32 = 1 << 31;
const J_MAGIC: u32 = 0xC03B_3998;

pub const S_IFMT: u16 = 0o170000;
pub const S_IFDIR: u16 = 0o040000;
pub const S_IFREG: u16 = 0o100000;
pub const S_IFLNK: u16 = 0o120000;

pub const FT_UNKNOWN: u8 = 0;
pub const FT_REG: u8 = 1;
pub const FT_DIR: u8 = 2;
pub const FT_SYMLINK: u8 = 7;
pub const FT_CHR: u8 = 3;
pub const FT_BLK: u8 = 4;
pub const FT_FIFO: u8 = 5;
pub const FT_SOCK: u8 = 6;

const COMPAT_HAS_JOURNAL: u32 = 0x4;
const COMPAT_SPARSE_SUPER2: u32 = 0x200;
const COMPAT_ORPHAN_FILE: u32 = 0x1000;
const INCOMPAT_META_BG: u32 = 0x10;
const INCOMPAT_EA_INODE: u32 = 0x400;
const INCOMPAT_INLINE_DATA: u32 = 0x8000;
const RO_METADATA_CSUM: u32 = 0x400;
const RO_ORPHAN_PRESENT: u32 = 0x10000;
const COMPAT_EXT_ATTR: u32 = 0x8;
const COMPAT_DIR_INDEX: u32 = 0x20;
const INCOMPAT_FILETYPE: u32 = 0x2;
const INCOMPAT_RECOVER: u32 = 0x4;
const INCOMPAT_EXTENTS: u32 = 0x40;
const INCOMPAT_64BIT: u32 = 0x80;
const INCOMPAT_MMP: u32 = 0x100;
const INCOMPAT_FLEX_BG: u32 = 0x200;
const INCOMPAT_CSUM_SEED: u32 = 0x2000;
const INCOMPAT_LARGEDIR: u32 = 0x4000;
const INCOMPAT_ENCRYPT: u32 = 0x10000;
const INCOMPAT_CASEFOLD: u32 = 0x20000;
const RO_SPARSE_SUPER: u32 = 0x1;
const RO_LARGE_FILE: u32 = 0x2;
const RO_HUGE_FILE: u32 = 0x8;
const RO_GDT_CSUM: u32 = 0x10;
const RO_DIR_NLINK: u32 = 0x20;
const RO_EXTRA_ISIZE: u32 = 0x40;
/// Features FreeTNU reads (any other incompatible feature: no mount).
const INCOMPAT_READ: u32 = INCOMPAT_FILETYPE | INCOMPAT_RECOVER | INCOMPAT_EXTENTS | INCOMPAT_64BIT | INCOMPAT_MMP
    | INCOMPAT_FLEX_BG | INCOMPAT_CSUM_SEED | INCOMPAT_LARGEDIR | INCOMPAT_ENCRYPT | INCOMPAT_CASEFOLD | INCOMPAT_META_BG
    | INCOMPAT_EA_INODE | INCOMPAT_INLINE_DATA;
/// Features FreeTNU also writes (any other feature: read-only mount).
const INCOMPAT_WRITE: u32 = INCOMPAT_FILETYPE | INCOMPAT_RECOVER | INCOMPAT_EXTENTS | INCOMPAT_64BIT | INCOMPAT_FLEX_BG
    | INCOMPAT_CSUM_SEED | INCOMPAT_LARGEDIR | INCOMPAT_META_BG | INCOMPAT_INLINE_DATA;
const RO_WRITE: u32 = RO_SPARSE_SUPER | RO_LARGE_FILE | RO_HUGE_FILE | RO_GDT_CSUM | RO_DIR_NLINK | RO_EXTRA_ISIZE
    | RO_METADATA_CSUM | RO_ORPHAN_PRESENT;
const EXT_MAGIC_TREE: u16 = 0xF30A;
const XATTR_MAGIC: u32 = 0xEA02_0000;
const PAGE: usize = 4096;
const BG_INODE_UNINIT: u16 = 1;
const BG_BLOCK_UNINIT: u16 = 2;
const INDEX_FL: u32 = 0x1000;
const EXTENTS_FL: u32 = 0x80000;
const HUGE_FILE_FL: u32 = 0x40000;
const INLINE_FL: u32 = 0x1000_0000;
const ORPHAN_MAGIC: u32 = 0x0b10_ca04;

#[inline] fn le16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
#[inline] fn le32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
#[inline] fn put16(b: &mut [u8], o: usize, v: u16) { b[o..o + 2].copy_from_slice(&v.to_le_bytes()) }
#[inline] fn put32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()) }
#[inline] fn be32(b: &[u8], o: usize) -> u32 { u32::from_be_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }
#[inline] fn putbe32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_be_bytes()) }

/// CRC16 (poly 0x8005, reflected), as used for ext4 group descriptor checksums.
fn crc16(mut crc: u16, data: &[u8]) -> u16 {
    for &b in data {
        crc ^= b as u16;
        for _ in 0..8 { crc = if crc & 1 != 0 { (crc >> 1) ^ 0xA001 } else { crc >> 1 }; }
    }
    crc
}

/// CRC-32C (Castagnoli), as ext4 uses it: no inversion at either end.
fn crc32c(mut crc: u32, data: &[u8]) -> u32 {
    const fn table() -> [[u32; 256]; 8] {
        let mut t = [[0u32; 256]; 8];
        let mut i = 0;
        while i < 256 {
            let mut c = i as u32;
            let mut k = 0;
            while k < 8 { c = if c & 1 != 0 { c >> 1 ^ 0x82F6_3B78 } else { c >> 1 }; k += 1; }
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
    static T: [[u32; 256]; 8] = table();
    let mut it = data.chunks_exact(8);
    for w in &mut it {
        let a = crc ^ le32(w, 0);
        crc = T[7][(a & 0xff) as usize] ^ T[6][(a >> 8 & 0xff) as usize] ^ T[5][(a >> 16 & 0xff) as usize] ^ T[4][(a >> 24) as usize]
            ^ T[3][w[4] as usize] ^ T[2][w[5] as usize] ^ T[1][w[6] as usize] ^ T[0][w[7] as usize];
    }
    for &b in it.remainder() { crc = crc >> 8 ^ T[0][((crc ^ b as u32) & 0xff) as usize]; }
    crc
}

const BAD_SUPER: &str = "the superblock's checksum is wrong (run e2fsck)";

fn sparse_group(g: u32) -> bool {
    if g <= 1 { return true; }
    for p in [3u32, 5, 7] {
        let mut x = p;
        while x < g { x = x.saturating_mul(p); }
        if x == g { return true; }
    }
    false
}

/// An inode as stored on disk (raw bytes, so fields we do not use survive).
#[derive(Clone)]
pub struct Inode { pub raw: Vec<u8> }

impl Inode {
    fn new(size: usize) -> Inode { Inode { raw: vec![0u8; size] } }
    pub fn mode(&self) -> u16 { le16(&self.raw, 0) }
    pub fn set_mode(&mut self, m: u16) { put16(&mut self.raw, 0, m) }
    pub fn uid(&self) -> u32 { le16(&self.raw, 2) as u32 | (le16(&self.raw, 120) as u32) << 16 }
    pub fn gid(&self) -> u32 { le16(&self.raw, 24) as u32 | (le16(&self.raw, 122) as u32) << 16 }
    pub fn set_owner(&mut self, uid: u32, gid: u32) {
        put16(&mut self.raw, 2, uid as u16); put16(&mut self.raw, 120, (uid >> 16) as u16);
        put16(&mut self.raw, 24, gid as u16); put16(&mut self.raw, 122, (gid >> 16) as u16);
    }
    pub fn size(&self) -> u64 {
        let lo = le32(&self.raw, 4) as u64;
        if self.mode() & S_IFMT == S_IFREG { lo | (le32(&self.raw, 108) as u64) << 32 } else { lo }
    }
    fn set_size(&mut self, s: u64) {
        put32(&mut self.raw, 4, s as u32);
        let hi = if self.mode() & S_IFMT == S_IFREG { (s >> 32) as u32 } else { 0 };
        put32(&mut self.raw, 108, hi);
    }
    /// The higher part of a time (and its nanoseconds) at `o`, if this inode is
    /// large enough for one.
    fn has_extra(&self, o: usize) -> bool { self.raw.len() > 128 && 128 + le16(&self.raw, 128) as usize >= o + 4 }
    pub fn mtime(&self) -> u64 {
        self.time(16, 136).div_euclid(1_000_000_000).max(0) as u64
    }
    fn time(&self, at: usize, extra: usize) -> i64 {
        let x = if self.has_extra(extra) { le32(&self.raw, extra) } else { 0 };
        ns_of(le32(&self.raw, at) as i32 as i64 + (((x & 3) as i64) << 32), (x >> 2) as i64)
    }
    fn set_time(&mut self, at: usize, extra: usize, t: i64) {
        let (s, ns) = (t.div_euclid(1_000_000_000), t.rem_euclid(1_000_000_000) as u32);
        put32(&mut self.raw, at, s as u32);
        if self.has_extra(extra) { put32(&mut self.raw, extra, ((s - s as i32 as i64) >> 32) as u32 & 3 | ns << 2); }
    }
    pub fn times(&self) -> Times {
        let c = self.time(12, 132);
        Times { m: self.time(16, 136), a: self.time(8, 140), c, b: if self.has_extra(144) && le32(&self.raw, 144) != 0 { self.time(144, 148) } else { 0 } }
    }
    pub fn set_times(&mut self, t: u32) { put32(&mut self.raw, 8, t); put32(&mut self.raw, 12, t); put32(&mut self.raw, 16, t); }
    pub fn links(&self) -> u16 { le16(&self.raw, 26) }
    pub fn set_links(&mut self, n: u16) { put16(&mut self.raw, 26, n) }
    /// Space it takes, in sectors.
    fn blocks512(&self) -> u64 { le32(&self.raw, 28) as u64 | (le16(&self.raw, 116) as u64) << 32 }
    fn set_blocks512(&mut self, v: u64) { put32(&mut self.raw, 28, v as u32); put16(&mut self.raw, 116, (v >> 32) as u16); }
    fn add_blocks512(&mut self, d: i64) { let v = (self.blocks512() as i64 + d).max(0) as u64; self.set_blocks512(v) }
    fn flags(&self) -> u32 { le32(&self.raw, 32) }
    fn set_flags(&mut self, f: u32) { put32(&mut self.raw, 32, f) }
    fn block(&self, i: usize) -> u32 { le32(&self.raw, 40 + 4 * i) }
    fn set_block(&mut self, i: usize, v: u32) { put32(&mut self.raw, 40 + 4 * i, v) }
}

#[derive(Clone, Copy, Default)]
struct Gd { bb: u32, ib: u32, it: u32, free_b: u32, free_i: u32, dirs: u32, flags: u16, unused: u32, /** checksums of the two bitmaps */ bbc: u32, ibc: u32 }

struct Journal { map: Vec<u32>, maxlen: u32, first: u32, seq: u32, /** where the next transaction goes; 0: the journal is empty */ head: u32 }

pub struct Meta { pub mode: u16, pub uid: u32, pub gid: u32, pub size: u64, pub t: Times, pub links: u16, pub xattr: bool, /** chattr */ pub fl: u32 }

pub struct Fs {
    pub dev: usize,
    pub bs: usize,
    pub blocks: u32,
    first_data: u32,
    bpg: u32,
    ipg: u32,
    isz: usize,
    pub groups: u32,
    gdt_blocks: u32,
    gd: Vec<Gd>,
    gd_dirty: bool,
    pub free_blocks: u64,
    pub free_inodes: u32,
    pub inodes: u32,
    first_ino: u32,
    sb: Vec<u8>,
    sb_dirty: bool,
    /// the descriptors have a checksum (and groups may be uninitialised)
    csum: bool,
    /// all metadata has one: crc32c, started with this
    seed: Option<u32>,
    /// bitmaps changed since the last commit, by group
    touched: BTreeSet<u32>,
    /// the superblock was read half written: the journal has to have a copy
    torn: bool,
    filetype: bool,
    uuid: [u8; 16],
    cache: BTreeMap<u32, Vec<u8>>,
    /// How many are reading metadata from the disk without this file system
    /// (`missing`), and what was changed meanwhile: that they may not bring.
    out: u32,
    stale: BTreeSet<u32>,
    /// `get` reads nothing: the block is written down (`way`).
    stay: bool,
    need: u32,
    dirty: BTreeSet<u32>,
    /// Blocks whose committed content is in the journal and not yet in its
    /// place, and where in the journal the last copy is (`settle`).
    home: BTreeMap<u32, u32>,
    /// A block of these was given back: it may become a file's data, which a
    /// replay must not write over. The journal is emptied after this commit.
    settle_now: bool,
    /// Of `home`: written to their places already. When all are, the journal
    /// can begin anew (`tend`, a little at a time).
    moved: BTreeSet<u32>,
    moving: bool,
    tail: Option<u64>,
    last_commit: u64,
    pending_free: Vec<u32>,
    /// The commit under way; commits are counted: begun, ended, and the last
    /// one that failed.
    half: Option<Half>,
    begun: u64,
    done: u64,
    failed: u64,
    /// Files whose size or place on the disk has changed since the last commit
    /// began.
    fresh: BTreeSet<u32>,
    /// Files without a name that programs still have open, as the list through
    /// the inodes has them.
    listed: Vec<u32>,
    journal: Option<Journal>,
    last_dir_group: u32,
    pub label: String,
    /// Mounted read-only (features FreeTNU cannot write).
    pub ro: bool,
    /// Group descriptor size (32, or 64 with the 64bit feature).
    desc: usize,
    /// New files and directories are extent-mapped.
    extents: bool,
    /// Last page read through `read_pages` (read-ahead).
    pub last_read: (u32, u64),
}

/// One extent: `len` blocks from logical block `l` at physical block `p`
/// (`un`: allocated but unwritten, reads as zeroes).
#[derive(Clone, Copy)]
struct Ext { l: u32, len: u32, p: u32, un: bool }

fn is_ext(i: &Inode) -> bool { i.flags() & EXTENTS_FL != 0 }

/// An empty extent tree root in the inode.
fn ext_root_init(i: &mut Inode) {
    for b in &mut i.raw[40..100] { *b = 0; }
    put16(&mut i.raw, 40, EXT_MAGIC_TREE);
    put16(&mut i.raw, 44, 4);
    let f = i.flags() | EXTENTS_FL;
    i.set_flags(f);
}

impl Fs {
    // ------------------------------------------------------------ raw I/O

    fn rd(&self, blk: u32, buf: &mut [u8]) -> R<()> {
        if block::read(self.dev, blk as u64 * self.bs as u64, buf) != buf.len() as i64 { return Err("read error"); }
        // (what is newer than its place on the disk)
        for b in self.home.range(blk..blk.saturating_add((buf.len() / self.bs) as u32)).map(|h| *h.0) {
            let at = (b - blk) as usize * self.bs;
            if let Some(c) = self.cache.get(&b) { buf[at..at + self.bs].copy_from_slice(c); }
        }
        Ok(())
    }
    fn wr(&self, blk: u32, buf: &[u8]) -> R<()> {
        if block::write(self.dev, blk as u64 * self.bs as u64, buf) == buf.len() as i64 { Ok(()) } else { Err("write error") }
    }
    fn flush(&self) -> R<()> { if block::flush(self.dev) { Ok(()) } else { Err("flush error") } }

    /// Write (blk, data) pairs, merging runs of consecutive blocks.
    fn write_runs(&self, list: &[(u32, &[u8])]) -> R<()> {
        let mut i = 0;
        while i < list.len() {
            let mut j = i + 1;
            while j < list.len() && list[j].0 == list[j - 1].0 + 1 && j - i < 64 { j += 1; }
            if j - i == 1 { self.wr(list[i].0, list[i].1)?; } else {
                let mut buf = Vec::with_capacity((j - i) * self.bs);
                for k in i..j { buf.extend_from_slice(list[k].1); }
                self.wr(list[i].0, &buf)?;
            }
            i = j;
        }
        Ok(())
    }

    // ------------------------------------------------------------ metadata cache

    fn get(&mut self, blk: u32) -> R<&Vec<u8>> {
        if !self.cache.contains_key(&blk) {
            if blk >= self.blocks { return Err("block number out of range"); }
            if self.stay { self.need = blk; return Err("not read yet"); }
            let mut b = vec![0u8; self.bs];
            self.rd(blk, &mut b)?;
            self.cache.insert(blk, b);
        }
        Ok(self.cache.get(&blk).unwrap())
    }
    fn get_mut(&mut self, blk: u32) -> R<&mut Vec<u8>> {
        self.get(blk)?;
        self.touch(blk);
        self.dirty.insert(blk);
        Ok(self.cache.get_mut(&blk).unwrap())
    }
    fn set_new(&mut self, blk: u32) -> &mut Vec<u8> {
        self.touch(blk);
        self.dirty.insert(blk);
        let bs = self.bs;
        let e = self.cache.entry(blk).or_insert_with(|| vec![0u8; bs]);
        e.fill(0);
        e
    }

    fn touch(&mut self, b: u32) { if self.out > 0 { self.stale.insert(b); } }

    /// What of the metadata of `ino` is not in memory yet, up to 256 blocks:
    /// the inode, the way to its data and, of a directory, that too and the
    /// inodes of all that is in it. They are read without this file system and
    /// handed in with `have`; then there may be more. Empty: all is there.
    pub fn missing(&mut self, ino: u32) -> Vec<u32> {
        const MOST: usize = 256;
        let mut want: Vec<u32> = Vec::new();
        let away = |s: &Self, b: u32| b < s.blocks && !s.cache.contains_key(&b);
        let Ok((b, _)) = self.inode_loc(ino) else { return want };
        if away(self, b) { want.push(b); return self.go_out(want); }
        let Ok(i) = self.read_inode(ino) else { return want };
        if Self::is_inline(&i) { return want; }
        let dir = i.mode() & S_IFMT == S_IFDIR;
        if i.mode() & S_IFMT == S_IFLNK && !is_ext(&i) && i.size() < 60 || !dir && i.size() > 1 << 20 { return want; }
        for l in 0..i.size().div_ceil(self.bs as u64).min(1 << 20) as u32 {
            match self.way(&i, l) { Ok(p) => if p != 0 { if dir && away(self, p) { want.push(p); } }, Err(b) => { if away(self, b) { want.push(b); } break; } }
            if want.len() >= MOST { break; }
        }
        if !want.is_empty() || !dir { return self.go_out(want); }
        let Ok(list) = self.read_dir(ino) else { return want };
        let mut at: Vec<u32> = list.iter().filter_map(|e| self.inode_loc(e.1).ok()).map(|l| l.0).collect();
        at.sort_unstable();
        at.dedup();
        for b in at {
            if want.len() >= MOST { break; }
            if !away(self, b) { continue; }
            // (what lies between two of them is inodes too: it costs nothing more)
            if let Some(&l) = want.last() { if b - l <= 8 && self.gd.iter().any(|g| g.it <= l && b < g.it + (self.ipg as usize * self.isz).div_ceil(self.bs) as u32) { for k in l + 1..b { if away(self, k) { want.push(k); } } } }
            want.push(b);
        }
        if want.is_empty() {
            for (_, n, ft) in &list {
                if *ft != FT_SYMLINK || want.len() >= MOST { continue; }
                let Ok(i) = self.read_inode(*n) else { continue };
                if i.size() < 60 || Self::is_inline(&i) || !is_ext(&i) && self.data_blocks(&i) == 0 { continue; }
                let b = match self.way(&i, 0) { Ok(b) | Err(b) => b };
                if b != 0 && away(self, b) { want.push(b); }
            }
        }
        self.go_out(want)
    }
    fn go_out(&mut self, want: Vec<u32>) -> Vec<u32> { if !want.is_empty() { self.out += 1; } want }
    /// They come back: (block, what is in it). Nothing: they could not be read.
    pub fn have(&mut self, got: Vec<(u32, Vec<u8>)>) {
        for (b, d) in got { if !self.stale.contains(&b) { self.cache.entry(b).or_insert(d); } }
        self.out -= 1;
        if self.out == 0 { self.stale.clear(); }
    }
    /// `bmap` that does not read: the block it would need first.
    fn way(&mut self, i: &Inode, l: u32) -> Result<u32, u32> {
        self.stay = true;
        let r = self.bmap(i, l);
        self.stay = false;
        match r { Ok(b) => Ok(b), Err(_) => Err(core::mem::replace(&mut self.need, u32::MAX)) }
    }

    /// Drop clean cached blocks when the cache grows large.
    fn trim_cache(&mut self) {
        const MAX: usize = 4096;
        if self.cache.len() <= MAX { return; }
        let clean: Vec<u32> = self.cache.keys().copied().filter(|b| !self.dirty.contains(b) && !self.home.contains_key(b)).collect();
        let drop = self.cache.len() - MAX / 2;
        for b in clean.into_iter().take(drop) { self.cache.remove(&b); }
    }

    // ------------------------------------------------------------ mount

    pub fn mount(dev: usize) -> R<Fs> {
        let mut sb = vec![0u8; 1024];
        if block::read(dev, 1024, &mut sb) != 1024 { return Err("cannot read the superblock"); }
        if le16(&sb, 56) != EXT_MAGIC { return Err("not an ext2/ext3 filesystem"); }
        let log = le32(&sb, 24);
        if log > 2 { return Err("block size larger than 4 KiB"); }
        let bs = 1024usize << log;
        let rev = le32(&sb, 76);
        let incompat = le32(&sb, 96);
        let ro = le32(&sb, 100);
        if incompat & !INCOMPAT_READ != 0 {
            return Err("unsupported ext4 features (a journal device, or compression)");
        }
        let own_journal = le32(&sb, 92) & COMPAT_HAS_JOURNAL == 0 || le32(&sb, 224) == JOURNAL_INO;
        let read_only = incompat & !INCOMPAT_WRITE != 0 || ro & !RO_WRITE != 0 || !own_journal || block::read_only(dev);
        if incompat & INCOMPAT_64BIT != 0 && le32(&sb, 0x150) != 0 { return Err("filesystem larger than 16 TiB"); }
        let desc = if incompat & INCOMPAT_64BIT != 0 { (le16(&sb, 254) as usize).max(32) } else { 32 };
        if desc != 32 && desc != 64 { return Err("bad group descriptor size"); }
        let blocks = le32(&sb, 4);
        let first_data = le32(&sb, 20);
        let bpg = le32(&sb, 32);
        let ipg = le32(&sb, 40);
        if bpg == 0 || ipg == 0 || bpg as usize > bs * 8 || ipg as usize > bs * 8 { return Err("corrupt superblock"); }
        let isz = if rev >= 1 { le16(&sb, 88) as usize } else { 128 };
        if isz < 128 || isz > bs || isz & (isz - 1) != 0 { return Err("bad inode size"); }
        if blocks <= first_data { return Err("corrupt superblock"); }
        let groups = (blocks - first_data).div_ceil(bpg);
        let all_csum = ro & RO_METADATA_CSUM != 0;
        let sealed = |sb: &[u8]| crc32c(!0, &sb[..0x3FC]) == le32(sb, 0x3FC);
        let mut torn = false;
        if all_csum && !sealed(&sb) {
            // Power failed while it was written, on a disk that writes less of
            // it at once: either only the mark is of another time, or the
            // journal has a good copy.
            let marked = incompat & INCOMPAT_RECOVER != 0;
            put32(&mut sb, 96, incompat ^ INCOMPAT_RECOVER);
            if !sealed(&sb) {
                if !marked { return Err(BAD_SUPER); }
                torn = true;
            }
            put32(&mut sb, 96, incompat | INCOMPAT_RECOVER);
        }
        let gdt_blocks = (groups as usize * desc + bs - 1) / bs;
        let mut uuid = [0u8; 16];
        uuid.copy_from_slice(&sb[104..120]);
        let label = {
            let v = &sb[120..136];
            let n = v.iter().position(|&c| c == 0).unwrap_or(16);
            String::from_utf8_lossy(&v[..n]).into_owned()
        };
        let mut fs = Fs {
            dev, bs, blocks, first_data, bpg, ipg, isz, groups, gdt_blocks: gdt_blocks as u32, gd: Vec::new(), gd_dirty: false,
            free_blocks: le32(&sb, 12) as u64, free_inodes: le32(&sb, 16), inodes: le32(&sb, 0),
            first_ino: if rev >= 1 { le32(&sb, 84) } else { 11 }, sb, sb_dirty: false,
            csum: all_csum || ro & RO_GDT_CSUM != 0,
            seed: all_csum.then(|| if incompat & INCOMPAT_CSUM_SEED != 0 { 0 } else { crc32c(!0, &uuid) }), touched: BTreeSet::new(), torn, filetype: incompat & INCOMPAT_FILETYPE != 0, uuid,
            cache: BTreeMap::new(), out: 0, stale: BTreeSet::new(), stay: false, need: u32::MAX, dirty: BTreeSet::new(), home: BTreeMap::new(), moved: BTreeSet::new(), moving: false, tail: None, settle_now: false, last_commit: 0, pending_free: Vec::new(), half: None, begun: 0, done: 0, failed: 0, fresh: BTreeSet::new(), listed: Vec::new(), journal: None, last_dir_group: 0, label,
            ro: read_only, desc, extents: incompat & INCOMPAT_EXTENTS != 0, last_read: (0, 0),
        };
        if fs.seed.is_some() && incompat & INCOMPAT_CSUM_SEED != 0 { fs.seed = Some(le32(&fs.sb, 0x270)); }
        fs.read_gdt()?;
        if le32(&fs.sb, 92) & COMPAT_HAS_JOURNAL != 0 && le32(&fs.sb, 224) == JOURNAL_INO {
            if !fs.ro {
                fs.load_journal()?;
            } else if incompat & INCOMPAT_RECOVER != 0 {
                crate::klog!("ext4: {}: the journal needs recovery (not done on a read-only mount): recently changed files may look old", block::name(dev));
            }
        }
        // free counts from the descriptors (the superblock copy may lag)
        fs.free_blocks = fs.gd.iter().map(|g| g.free_b as u64).sum();
        fs.free_inodes = fs.gd.iter().map(|g| g.free_i).sum();
        if !fs.ro {
            if let Err(e) = fs.finish_deletes() {
                crate::klog!("ext4: {}: files deleted while open: {} (run e2fsck)", block::name(dev), e);
                fs.ro = true;
            }
        }
        if !fs.ro {
            let mc = le16(&fs.sb, 52);
            put16(&mut fs.sb, 52, mc.wrapping_add(1));
            put32(&mut fs.sb, 44, crate::time::now() as u32);
            fs.sb_dirty = true;
        }
        Ok(fs)
    }

    /// Does group `g` begin with a copy of the superblock?
    fn has_super(&self, g: u32) -> bool {
        if le32(&self.sb, 92) & COMPAT_SPARSE_SUPER2 != 0 { return g == 0 || g == le32(&self.sb, 0x24C) || g == le32(&self.sb, 0x250); }
        le32(&self.sb, 100) & RO_SPARSE_SUPER == 0 || sparse_group(g)
    }
    /// From this block of descriptors on they lie in the groups they
    /// describe (meta block groups).
    fn first_meta(&self) -> u32 { if le32(&self.sb, 96) & INCOMPAT_META_BG != 0 { le32(&self.sb, 0x104) } else { u32::MAX } }
    fn group_start(&self, g: u32) -> u32 { self.first_data + g * self.bpg }

    /// Where block `n` of the group descriptor table is.
    fn gdt_loc(&self, n: u32) -> u32 {
        if n < self.first_meta() { return self.first_data + 1 + n; }
        let g = n * (self.bs / self.desc) as u32;
        self.group_start(g) + self.has_super(g) as u32
    }

    /// Blocks at the start of group `g` for the superblock and descriptors.
    fn base_meta(&self, g: u32) -> u32 {
        let per = (self.bs / self.desc) as u32;
        let sup = self.has_super(g) as u32;
        if g / per < self.first_meta() {
            if sup == 0 { return 0; }
            return 1 + self.gdt_blocks.min(self.first_meta()) + le16(&self.sb, 206) as u32;
        }
        sup + matches!(g % per, 0 | 1) as u32 + (g % per == per - 1) as u32
    }

    /// Read the group descriptor table.
    fn read_gdt(&mut self) -> R<()> {
        let ds = self.desc;
        let mut blk = vec![0u8; self.bs];
        let per = self.bs / ds;
        self.gd.clear();
        for g in 0..self.groups as usize {
            if g % per == 0 { self.rd(self.gdt_loc((g / per) as u32), &mut blk)?; }
            let d = &blk[g % per * ds..(g % per + 1) * ds];
            if ds >= 64 && (le32(d, 0x20) | le32(d, 0x24) | le32(d, 0x28)) != 0 { return Err("group metadata past 16 TiB"); }
            let hi = |o: usize| if ds >= 64 { (le16(d, o) as u32) << 16 } else { 0 };
            let gd = Gd { bb: le32(d, 0), ib: le32(d, 4), it: le32(d, 8), free_b: le16(d, 12) as u32 | hi(0x2C), free_i: le16(d, 14) as u32 | hi(0x2E),
                dirs: le16(d, 16) as u32 | hi(0x30), flags: le16(d, 18), unused: le16(d, 28) as u32 | hi(0x32),
                bbc: le16(d, 0x18) as u32 | hi(0x38), ibc: le16(d, 0x1A) as u32 | hi(0x3A) };
            if gd.bb >= self.blocks || gd.ib >= self.blocks || gd.it >= self.blocks { return Err("corrupt group descriptor"); }
            if self.csum && self.gd_csum(g as u32, d) != le16(d, 30) { return Err("a group descriptor's checksum is wrong (run e2fsck)"); }
            self.gd.push(gd);
        }
        Ok(())
    }

    /// The checksum of a descriptor.
    fn gd_csum(&self, g: u32, d: &[u8]) -> u16 {
        if let Some(seed) = self.seed {
            let c = crc32c(crc32c(seed, &g.to_le_bytes()), &d[..30]);
            return crc32c(crc32c(c, &[0, 0]), &d[32..]) as u16;
        }
        let c = crc16(crc16(crc16(0xffff, &self.uuid), &g.to_le_bytes()), &d[..30]);
        crc16(c, &d[32..])
    }

    // ------------------------------------------------------------ checksums

    /// What the checksums of everything that belongs to an inode start with.
    fn inode_seed(&self, ino: u32, i: &Inode) -> Option<u32> {
        self.seed.map(|s| crc32c(crc32c(s, &ino.to_le_bytes()), &i.raw[100..104]))
    }

    /// Bytes of a directory block for entries: the last 12 may hold a checksum.
    fn dir_room(&self) -> usize { if self.seed.is_some() { self.bs - 12 } else { self.bs } }

    /// Put its checksum into a directory block (`nodes`: an htree's index
    /// block, whose entries begin at `at`).
    fn seal_dir(&self, seed: Option<u32>, blk: &mut [u8], at: Option<usize>) {
        let Some(seed) = seed else { return };
        match at {
            None => {
                let t = self.bs - 12;
                blk[t..].fill(0);
                put16(blk, t + 4, 12);
                blk[t + 7] = 0xDE;
                let c = crc32c(seed, &blk[..t]);
                put32(blk, t + 8, c);
            }
            Some(at) => {
                let (limit, count) = (le16(blk, at) as usize, le16(blk, at + 2) as usize);
                let t = at + limit * 8;
                put32(blk, t, 0);
                let c = crc32c(crc32c(crc32c(seed, &blk[..at + count * 8]), &[0; 4]), &[0; 4]);
                put32(blk, t + 4, c);
            }
        }
    }

    /// ... and into a block of an extent tree.
    fn seal_ext(&mut self, seed: Option<u32>, b: u32) {
        let (Some(seed), Some(blk)) = (seed, self.cache.get_mut(&b)) else { return };
        let t = 12 + 12 * le16(blk, 4) as usize;
        let c = crc32c(seed, &blk[..t]);
        put32(blk, t, c);
    }

    fn seal_super(&mut self) {
        if self.seed.is_some() { let c = crc32c(!0, &self.sb[..0x3FC]); put32(&mut self.sb, 0x3FC, c); }
    }

    // ------------------------------------------------------------ inodes

    fn inode_loc(&self, ino: u32) -> R<(u32, usize)> {
        if ino == 0 || ino > self.inodes { return Err("inode number out of range"); }
        let g = (ino - 1) / self.ipg;
        let idx = ((ino - 1) % self.ipg) as usize;
        let byte = idx * self.isz;
        Ok((self.gd[g as usize].it + (byte / self.bs) as u32, byte % self.bs))
    }

    pub fn read_inode(&mut self, ino: u32) -> R<Inode> {
        let (b, o) = self.inode_loc(ino)?;
        let isz = self.isz;
        let mut i = Inode { raw: self.get(b)?[o..o + isz].to_vec() };
        if i.flags() & HUGE_FILE_FL != 0 {
            // its space is counted in blocks: in sectors from here on
            let n = i.blocks512() * (self.bs / 512) as u64;
            i.set_blocks512(n);
            let f = i.flags() & !HUGE_FILE_FL;
            i.set_flags(f);
        }
        Ok(i)
    }

    pub fn write_inode(&mut self, ino: u32, i: &Inode) -> R<()> {
        let (b, o) = self.inode_loc(ino)?;
        let isz = self.isz;
        let mut raw = i.raw[..isz].to_vec();
        if let Some(seed) = self.inode_seed(ino, i) {
            let hi = isz > 128 && le16(&raw, 128) >= 4;
            put16(&mut raw, 124, 0);
            if hi { put16(&mut raw, 130, 0); }
            let c = crc32c(seed, &raw);
            put16(&mut raw, 124, c as u16);
            if hi { put16(&mut raw, 130, (c >> 16) as u16); }
        }
        let old = &mut self.get_mut(b)?[o..o + isz];
        // (kind, size, links, blocks and flags, the map; not the times)
        let shape = [0..2, 4..8, 26..36, 40..100, 108..112, 116..118];
        let new = shape.into_iter().any(|r| old[r.clone()] != raw[r]);
        old.copy_from_slice(&raw);
        if new { self.fresh.insert(ino); }
        Ok(())
    }

    // ------------------------------------------------------------ data in the inode

    fn is_inline(i: &Inode) -> bool { i.flags() & INLINE_FL != 0 }

    /// The attribute "system.data", which holds what does not fit into the
    /// 60 bytes of the block map: where it is in the inode.
    fn inline_rest(&self, i: &Inode) -> Option<(usize, usize)> {
        let b = self.ibody(i)?;
        if le32(&i.raw, b) != XATTR_MAGIC { return None; }
        let mut o = b + 4;
        while o + 16 <= self.isz && le32(&i.raw, o) != 0 {
            let nl = i.raw[o] as usize;
            if i.raw[o + 1] == 7 && nl == 4 && o + 20 <= self.isz && &i.raw[o + 16..o + 20] == b"data" {
                let (at, len) = (b + 4 + le16(&i.raw, o + 2) as usize, le32(&i.raw, o + 8) as usize);
                return (at + len <= self.isz).then_some((at, len));
            }
            o += (16 + nl + 3) & !3;
        }
        None
    }

    fn inline_data(&self, i: &Inode) -> Vec<u8> {
        let mut d = i.raw[40..100].to_vec();
        if let Some((at, len)) = self.inline_rest(i) { d.extend_from_slice(&i.raw[at..at + len]); }
        d.resize(i.size() as usize, 0);
        d
    }

    /// The inode shall keep its data in blocks from now on (none yet).
    fn uninline(&mut self, ino: u32, i: &mut Inode) -> R<()> {
        if !Self::is_inline(i) { return Ok(()); }
        let keep = self.read_xattrs(ino)?;
        i.raw[40..100].fill(0);
        let f = i.flags() & !INLINE_FL;
        i.set_flags(f);
        if self.extents { ext_root_init(i); }
        i.set_size(0);
        if let Some(b) = self.ibody(i) { let isz = self.isz; i.raw[b..isz].fill(0); }
        self.write_inode(ino, i)?;
        if !keep.is_empty() { self.write_xattrs(ino, &keep)?; *i = self.read_inode(ino)?; }
        Ok(())
    }

    pub fn meta(&mut self, ino: u32) -> R<Meta> {
        let i = self.read_inode(ino)?;
        let xattr = Self::file_acl(&i) != 0 || self.ibody(&i).map_or(false, |b| le32(&i.raw, b) == XATTR_MAGIC);
        Ok(Meta { mode: i.mode(), uid: i.uid(), gid: i.gid(), size: i.size(), t: i.times(), links: i.links(), xattr, fl: i.flags() & super::vfs::FL_USER })
    }

    // ------------------------------------------------------------ block maps

    fn per(&self) -> u32 { (self.bs / 4) as u32 }

    /// Physical block of logical block `l` (0 = hole).
    fn bmap(&mut self, ino: &Inode, l: u32) -> R<u32> {
        if is_ext(ino) { return self.ext_bmap(ino, l); }
        let per = self.per();
        if l < 12 { return Ok(ino.block(l as usize)); }
        let mut l = l - 12;
        let (slot, depth) = if l < per { (12, 1) } else {
            l -= per;
            if (l as u64) < per as u64 * per as u64 { (13, 2) } else { l -= per * per; (14, 3) }
        };
        let mut b = ino.block(slot);
        for d in (0..depth).rev() {
            if b == 0 { return Ok(0); }
            let idx = ((l as u64 / (per as u64).pow(d)) % per as u64) as usize;
            b = le32(self.get(b)?, idx * 4);
        }
        Ok(b)
    }

    pub fn extents(&mut self, ino: u32) -> R<Vec<crate::mm::swap::Extent>> {
        let i = self.read_inode(ino)?;
        let k = (4096 / self.bs) as u32;
        if k == 0 { return Err("blocks larger than a page"); }
        let mut out: Vec<crate::mm::swap::Extent> = Vec::new();
        // (blocks nobody has written yet are as good as others)
        let list = if is_ext(&i) { self.ext_list(&i)?.0 } else { Vec::new() };
        let mut near = 0;
        let mut whole = |me: &mut Self, l: u32| -> R<u32> {
            if list.is_empty() { return me.bmap(&i, l); }
            while near < list.len() && list[near].l + list[near].len <= l { near += 1; }
            Ok(list.get(near).filter(|e| e.l <= l).map_or(0, |e| e.p + (l - e.l)))
        };
        for p in 0..(i.size() / 4096).min(u32::MAX as u64 / k as u64) as u32 {
            let b = whole(self, p * k)?;
            if b == 0 { return Err("the file has holes"); }
            for j in 1..k { if whole(self, p * k + j)? != b + j { return Err("the file is in too many pieces"); } }
            let at = b as u64 * self.bs as u64;
            match out.last_mut() {
                Some(x) if x.at + x.pages as u64 * 4096 == at => x.pages += 1,
                _ => out.push(crate::mm::swap::Extent { first: p, at, pages: 1 }),
            }
        }
        Ok(out)
    }

    /// Like bmap, allocating the data block and any missing indirect blocks.
    fn bmap_alloc(&mut self, ino: &mut Inode, l: u32, goal: u32) -> R<u32> {
        let per = self.per();
        let unit = (self.bs / 512) as i64;
        if l < 12 {
            let b = ino.block(l as usize);
            if b != 0 { return Ok(b); }
            let n = self.alloc_block(goal)?;
            ino.set_block(l as usize, n);
            ino.add_blocks512(unit);
            return Ok(n);
        }
        let mut l = l - 12;
        let (slot, depth) = if l < per { (12, 1) } else {
            l -= per;
            if (l as u64) < per as u64 * per as u64 { (13, 2) } else { l -= per * per; (14, 3) }
        };
        let mut b = ino.block(slot);
        if b == 0 {
            b = self.alloc_block(goal)?;
            self.set_new(b);
            ino.set_block(slot, b);
            ino.add_blocks512(unit);
        }
        for d in (0..depth).rev() {
            let idx = ((l as u64 / (per as u64).pow(d)) % per as u64) as usize;
            let mut next = le32(self.get(b)?, idx * 4);
            if next == 0 {
                next = self.alloc_block(goal)?;
                if d > 0 { self.set_new(next); }
                ino.add_blocks512(unit);
                put32(self.get_mut(b)?, idx * 4, next);
            }
            b = next;
        }
        Ok(b)
    }

    fn free_tree(&mut self, b: u32, level: u32, ino: &mut Inode) -> R<()> {
        if b == 0 { return Ok(()); }
        if level > 0 {
            let n = self.bs / 4; let ents: Vec<u32> = { let blk = self.get(b)?; (0..n).map(|i| le32(blk, i * 4)).collect() };
            for e in ents { if e != 0 { self.free_tree(e, level - 1, ino)?; } }
        }
        self.free_block(b);
        ino.add_blocks512(-((self.bs / 512) as i64));
        Ok(())
    }

    fn trunc_ind(&mut self, b: u32, level: u32, keep: u64, ino: &mut Inode) -> R<()> {
        let per = self.per() as u64;
        let child = per.pow(level - 1);
        for idx in 0..per as usize {
            let start = idx as u64 * child;
            let e = le32(self.get(b)?, idx * 4);
            if e == 0 { continue; }
            if keep <= start {
                self.free_tree(e, level - 1, ino)?;
                put32(self.get_mut(b)?, idx * 4, 0);
            } else if keep < start + child && level > 1 {
                self.trunc_ind(e, level - 1, keep - start, ino)?;
            }
        }
        Ok(())
    }

    /// Free every block of `ino` from logical block `keep` on.
    fn truncate(&mut self, num: u32, ino: &mut Inode, keep: u32) -> R<()> {
        if Self::is_inline(ino) { return Ok(()); }
        if is_ext(ino) {
            let (mut exts, tree) = self.ext_list(ino)?;
            let goal = exts.first().map_or(0, |e| e.p);
            self.ext_cut(ino, &mut exts, keep);
            return self.ext_store(num, ino, exts, &tree, goal);
        }
        for i in 0..12 {
            if i as u32 >= keep && ino.block(i) != 0 {
                self.free_block(ino.block(i));
                ino.add_blocks512(-((self.bs / 512) as i64));
                ino.set_block(i, 0);
            }
        }
        let per = self.per() as u64;
        let mut base = 12u64;
        for (slot, level) in [(12usize, 1u32), (13, 2), (14, 3)] {
            let span = per.pow(level);
            let b = ino.block(slot);
            if b != 0 {
                if keep as u64 <= base {
                    self.free_tree(b, level, ino)?;
                    ino.set_block(slot, 0);
                } else if (keep as u64) < base + span {
                    self.trunc_ind(b, level, keep as u64 - base, ino)?;
                }
            }
            base += span;
        }
        Ok(())
    }

    // ------------------------------------------------------------ extents

    /// Physical block of logical block `l` of an extent-mapped inode.
    fn ext_bmap(&mut self, ino: &Inode, l: u32) -> R<u32> {
        let mut at: Option<u32> = None; // None: the root in the inode
        for _ in 0..6 {
            let step = {
                let node: &[u8] = match at { None => &ino.raw[40..100], Some(b) => &self.get(b)?[..] };
                if le16(node, 0) != EXT_MAGIC_TREE { return Err("corrupt extent tree"); }
                let n = le16(node, 2) as usize;
                if 12 + n * 12 > node.len() { return Err("corrupt extent tree"); }
                if le16(node, 6) == 0 {
                    let mut hit = 0u64;
                    for k in 0..n {
                        let o = 12 + 12 * k;
                        let eb = le32(node, o);
                        let mut len = le16(node, o + 4) as u32;
                        let un = len > 32768;
                        if un { len -= 32768; }
                        if l >= eb && l < eb + len {
                            if !un { hit = ((le16(node, o + 6) as u64) << 32 | le32(node, o + 8) as u64) + (l - eb) as u64; }
                            break;
                        }
                    }
                    Err(hit)
                } else {
                    let mut pick = None;
                    for k in 0..n {
                        let o = 12 + 12 * k;
                        if le32(node, o) <= l { pick = Some(o); } else { break; }
                    }
                    match pick {
                        Some(o) => Ok((le16(node, o + 8) as u64) << 32 | le32(node, o + 4) as u64),
                        None => Err(0),
                    }
                }
            };
            match step {
                Err(p) => {
                    if p >= self.blocks as u64 { return Err("extent past the end of the filesystem"); }
                    return Ok(p as u32);
                }
                Ok(b) => {
                    if b >= self.blocks as u64 { return Err("corrupt extent index"); }
                    at = Some(b as u32);
                }
            }
        }
        Err("extent tree too deep")
    }

    /// Every extent of `ino` (sorted) and the tree blocks holding them.
    fn ext_list(&mut self, ino: &Inode) -> R<(Vec<Ext>, Vec<u32>)> {
        let mut out = Vec::new();
        let mut tree = Vec::new();
        let root = ino.raw[40..100].to_vec();
        self.ext_walk(&root, &mut out, &mut tree, 0)?;
        out.sort_by_key(|e| e.l);
        Ok((out, tree))
    }

    fn ext_walk(&mut self, node: &[u8], out: &mut Vec<Ext>, tree: &mut Vec<u32>, lvl: u32) -> R<()> {
        if lvl > 5 || le16(node, 0) != EXT_MAGIC_TREE { return Err("corrupt extent tree"); }
        let n = le16(node, 2) as usize;
        if 12 + n * 12 > node.len() { return Err("corrupt extent tree"); }
        let depth = le16(node, 6);
        for k in 0..n {
            let o = 12 + 12 * k;
            if depth == 0 {
                let mut len = le16(node, o + 4) as u32;
                let un = len > 32768;
                if un { len -= 32768; }
                let p = (le16(node, o + 6) as u64) << 32 | le32(node, o + 8) as u64;
                if p + len as u64 > self.blocks as u64 { return Err("extent past the end of the filesystem"); }
                if len > 0 { out.push(Ext { l: le32(node, o), len, p: p as u32, un }); }
            } else {
                let b = (le16(node, o + 8) as u64) << 32 | le32(node, o + 4) as u64;
                if b >= self.blocks as u64 { return Err("corrupt extent index"); }
                tree.push(b as u32);
                let child = self.get(b as u32)?.clone();
                self.ext_walk(&child, out, tree, lvl + 1)?;
            }
        }
        Ok(())
    }

    /// Drop (and free) every block from logical block `keep` on.
    fn ext_cut(&mut self, ino: &mut Inode, exts: &mut Vec<Ext>, keep: u32) {
        let unit = (self.bs / 512) as i64;
        let mut out = Vec::with_capacity(exts.len());
        for e in exts.drain(..) {
            if e.l + e.len <= keep { out.push(e); continue; }
            let start = keep.saturating_sub(e.l);
            for k in start..e.len { self.free_block(e.p + k); }
            ino.add_blocks512(-(unit * (e.len - start) as i64));
            if start > 0 { out.push(Ext { len: start, ..e }); }
        }
        *exts = out;
    }

    /// Write `exts` as the inode's extent tree (the old tree blocks are
    /// freed and a new tree is built: depth 0 up to 4 extents, then leaf and
    /// index blocks of (block size - 12) / 12 entries).
    fn ext_store(&mut self, num: u32, ino: &mut Inode, exts: Vec<Ext>, old_tree: &[u32], goal: u32) -> R<()> {
        let seed = self.inode_seed(num, ino);
        let unit = (self.bs / 512) as i64;
        for &b in old_tree { self.free_block(b); ino.add_blocks512(-unit); }
        let mut m: Vec<Ext> = Vec::with_capacity(exts.len());
        for e in exts {
            if let Some(last) = m.last_mut() {
                let max = if e.un { 32767 } else { 32768 };
                if last.un == e.un && last.l + last.len == e.l && last.p + last.len == e.p && last.len + e.len <= max {
                    last.len += e.len;
                    continue;
                }
            }
            if e.len > 32768 {
                // longer than one extent can describe
                let mut e = e;
                while e.len > 0 {
                    let k = e.len.min(if e.un { 32767 } else { 32768 });
                    m.push(Ext { len: k, ..e });
                    e.l += k; e.p += k; e.len -= k;
                }
                continue;
            }
            m.push(e);
        }
        let leaf_entry = |d: &mut [u8], o: usize, e: &Ext| {
            put32(d, o, e.l);
            put16(d, o + 4, if e.un { e.len as u16 + 32768 } else { e.len as u16 });
            put16(d, o + 6, 0);
            put32(d, o + 8, e.p);
        };
        let header = |d: &mut [u8], n: usize, max: usize, depth: u16| {
            put16(d, 0, EXT_MAGIC_TREE); put16(d, 2, n as u16); put16(d, 4, max as u16); put16(d, 6, depth); put32(d, 8, 0);
        };
        let flags = ino.flags() | EXTENTS_FL;
        ino.set_flags(flags);
        if m.len() <= 4 {
            let r = &mut ino.raw[40..100];
            r.fill(0);
            header(r, m.len(), 4, 0);
            for (k, e) in m.iter().enumerate() { leaf_entry(r, 12 + 12 * k, e); }
            return Ok(());
        }
        let per = (self.bs - 12) / 12;
        let mut goal = goal;
        // (first logical block, tree block) of each node of the level built last
        let mut items: Vec<(u32, u32)> = Vec::new();
        for chunk in m.chunks(per) {
            let b = self.alloc_block(goal)?;
            goal = b + 1;
            ino.add_blocks512(unit);
            let d = self.set_new(b);
            header(d, chunk.len(), per, 0);
            for (k, e) in chunk.iter().enumerate() { leaf_entry(d, 12 + 12 * k, e); }
            self.seal_ext(seed, b);
            items.push((chunk[0].l, b));
        }
        let mut depth = 1u16;
        while items.len() > 4 {
            let mut up = Vec::new();
            for chunk in items.chunks(per) {
                let b = self.alloc_block(goal)?;
                goal = b + 1;
                ino.add_blocks512(unit);
                let d = self.set_new(b);
                header(d, chunk.len(), per, depth);
                for (k, &(l, c)) in chunk.iter().enumerate() { put32(d, 12 + 12 * k, l); put32(d, 16 + 12 * k, c); }
                self.seal_ext(seed, b);
                up.push((chunk[0].0, b));
            }
            items = up;
            depth += 1;
        }
        let r = &mut ino.raw[40..100];
        r.fill(0);
        header(r, items.len(), 4, depth);
        for (k, &(l, c)) in items.iter().enumerate() { put32(r, 12 + 12 * k, l); put32(r, 16 + 12 * k, c); }
        Ok(())
    }

    /// Physical blocks for the logical blocks `ls` (sorted), allocating
    /// holes (near `goal`) and turning unwritten extents into written ones.
    fn map_alloc(&mut self, num: u32, ino: &mut Inode, ls: &[u32], goal: u32) -> R<Vec<u32>> {
        let mut goal = goal;
        let mut out = Vec::with_capacity(ls.len());
        if !is_ext(ino) {
            for &l in ls { let p = self.bmap_alloc(ino, l, goal)?; goal = p + 1; out.push(p); }
            return Ok(out);
        }
        let unit = (self.bs / 512) as i64;
        let (mut exts, tree) = self.ext_list(ino)?;
        let mut changed = false;
        let mut at = 0;
        while let Some(&l) = ls.get(at) {
            let k = exts.partition_point(|e| e.l + e.len <= l);
            if k < exts.len() && exts[k].l <= l {
                let e = exts[k];
                let off = l - e.l;
                let p = e.p + off;
                if e.un && off == 0 && k > 0 && !exts[k - 1].un && exts[k - 1].l + exts[k - 1].len == l && exts[k - 1].p + exts[k - 1].len == p && exts[k - 1].len < 32768 {
                    // (one after the other: what is written grows)
                    exts[k - 1].len += 1;
                    if e.len == 1 { exts.remove(k); } else { exts[k] = Ext { l: l + 1, len: e.len - 1, p: p + 1, un: true }; }
                    changed = true;
                } else if e.un {
                    let mut rep = Vec::with_capacity(3);
                    if off > 0 { rep.push(Ext { len: off, ..e }); }
                    rep.push(Ext { l, len: 1, p, un: false });
                    if off + 1 < e.len { rep.push(Ext { l: l + 1, len: e.len - off - 1, p: p + 1, un: true }); }
                    exts.splice(k..k + 1, rep);
                    changed = true;
                }
                goal = p + 1;
                out.push(p);
            } else {
                // (as many as follow, in one go)
                let most = exts.get(k).map_or(u32::MAX, |e| e.l - l);
                let mut want = 1;
                while want < most && ls.get(at + want as usize) == Some(&(l + want)) { want += 1; }
                let (p, n) = self.alloc_run(goal, want)?;
                ino.add_blocks512(unit * n as i64);
                goal = p + n;
                // extend the previous extent when the block follows it
                if k > 0 && !exts[k - 1].un && exts[k - 1].l + exts[k - 1].len == l && exts[k - 1].p + exts[k - 1].len == p && exts[k - 1].len + n <= 32768 {
                    exts[k - 1].len += n;
                } else {
                    exts.insert(k, Ext { l, len: n, p, un: false });
                }
                changed = true;
                out.extend(p..p + n);
                at += n as usize - 1;
            }
            at += 1;
        }
        if changed { self.fresh.insert(num); self.ext_store(num, ino, exts, &tree, goal)?; }
        Ok(out)
    }

    // ------------------------------------------------------------ allocation

    fn group_blocks(&self, g: u32) -> u32 {
        let start = self.first_data + g * self.bpg;
        (self.blocks - start).min(self.bpg)
    }

    /// Block bitmap of group `g`, built in memory for BLOCK_UNINIT groups.
    fn block_bitmap(&mut self, g: u32) -> R<u32> {
        let gd = self.gd[g as usize];
        if self.csum && gd.flags & BG_BLOCK_UNINIT != 0 {
            let base = self.first_data + g * self.bpg;
            let mut used: Vec<u32> = (0..self.base_meta(g)).collect();
            for b in [gd.bb, gd.ib] { if b >= base && b < base + self.bpg { used.push(b - base); } }
            let itb = (self.ipg as usize * self.isz / self.bs) as u32;
            for i in 0..itb { let b = gd.it + i; if b >= base && b < base + self.bpg { used.push(b - base); } }
            let nb = self.group_blocks(g);
            let bs = self.bs;
            let bm = self.set_new(gd.bb);
            for u in used { bm[(u / 8) as usize] |= 1 << (u % 8); }
            for i in nb as usize..bs * 8 { bm[i / 8] |= 1 << (i % 8); }
            self.gd[g as usize].flags &= !BG_BLOCK_UNINIT;
            self.gd_dirty = true;
        }
        self.touched.insert(g);
        Ok(gd.bb)
    }

    fn alloc_block(&mut self, goal: u32) -> R<u32> { Ok(self.alloc_run(goal, 1)?.0) }

    /// Up to `want` blocks that follow each other: the first and how many.
    fn alloc_run(&mut self, goal: u32, want: u32) -> R<(u32, u32)> {
        let goal = goal.clamp(self.first_data, self.blocks - 1);
        let g0 = (goal - self.first_data) / self.bpg;
        for k in 0..self.groups {
            let g = (g0 + k) % self.groups;
            if self.gd[g as usize].free_b == 0 { continue; }
            let bmb = self.block_bitmap(g)?;
            let nb = self.group_blocks(g) as usize;
            let start = if k == 0 { ((goal - self.first_data) % self.bpg) as usize } else { 0 };
            let found = {
                let bm = self.get(bmb)?;
                let scan = |from: usize, to: usize| -> Option<usize> {
                    let mut i = from;
                    while i < to {
                        if i % 8 == 0 && i + 8 <= to && bm[i / 8] == 0xff { i += 8; continue; }
                        if bm[i / 8] & (1 << (i % 8)) == 0 { return Some(i); }
                        i += 1;
                    }
                    None
                };
                scan(start, nb).or_else(|| scan(0, start.min(nb)))
            };
            let Some(bit) = found else { continue };
            // (after a power failure they may belong to a file again)
            let b = self.first_data + g * self.bpg + bit as u32;
            let mut want = want.min(32768).min((nb - bit) as u32);
            if let Some(h) = &self.half {
                if h.freed.contains(&b) { self.finish()?; }
                else if let Some(f) = h.freed.range(b..b + want).next() { want = f - b; }
            }
            let bm = self.get_mut(bmb)?;
            let mut n = 0;
            while n < want && bm[(bit + n as usize) / 8] & 1 << ((bit + n as usize) % 8) == 0 {
                bm[(bit + n as usize) / 8] |= 1 << ((bit + n as usize) % 8);
                n += 1;
            }
            let gd = &mut self.gd[g as usize];
            gd.free_b -= n;
            gd.flags &= !BG_BLOCK_UNINIT;
            self.gd_dirty = true;
            self.free_blocks -= n as u64;
            // a block reused for data must not be rewritten from a stale cached copy
            for b in b..b + n { self.touch(b); if !self.dirty.contains(&b) { self.cache.remove(&b); } }
            return Ok((b, n));
        }
        Err("no space left on the filesystem")
    }

    /// Freed blocks become reusable only after the transaction commits.
    fn free_block(&mut self, b: u32) {
        if b >= self.first_data && b < self.blocks { self.pending_free.push(b); }
    }

    /// The bitmaps learn what was given back. (Deleting one large file gives
    /// back hundreds of thousands of blocks: a bitmap is looked up once for
    /// all that follow each other in its group, not once for each.)
    fn apply_frees(&mut self) -> R<()> {
        let list = core::mem::take(&mut self.pending_free);
        let (first, bpg) = (self.first_data, self.bpg);
        for part in list.chunk_by(|a, b| (a - first) / bpg == (b - first) / bpg) {
            let g = (part[0] - first) / bpg;
            let bmb = self.block_bitmap(g)?;
            let bm = self.get_mut(bmb)?;
            let mut n = 0;
            for b in part {
                let bit = ((b - first) % bpg) as usize;
                if bm[bit / 8] & 1 << (bit % 8) != 0 {
                    bm[bit / 8] &= !(1 << (bit % 8));
                    n += 1;
                }
            }
            // was one of them metadata that the journal holds?
            let (from, bm) = (first + g * bpg, &self.cache[&bmb]);
            let free = |b: u32| bm[((b - from) / 8) as usize] & 1 << ((b - from) % 8) == 0;
            let to = from.saturating_add(bpg);
            let held = self.home.range(from..to).any(|h| free(*h.0)) || self.dirty.range(from..to).any(|b| free(*b));
            self.settle_now |= held;
            if n > 0 {
                self.gd[g as usize].free_b += n;
                self.free_blocks += n as u64;
                self.gd_dirty = true;
            }
        }
        Ok(())
    }

    /// Runs of free blocks in group `g`, for TRIM. What is free here is free on
    /// the disk as well: after a power failure no file has it again.
    pub fn unused(&mut self, g: u32, least: u64) -> R<Option<Vec<(u64, u64)>>> {
        if self.ro { return Err("read-only filesystem"); }
        if g >= self.groups { return Ok(None); }
        if self.half.is_some() { self.finish()?; }
        let mut out = Vec::new();
        if self.gd[g as usize].free_b == 0 { return Ok(Some(out)); }
        let bmb = self.block_bitmap(g)?;
        let (nb, bs, start) = (self.group_blocks(g) as usize, self.bs as u64, self.first_data as u64 + g as u64 * self.bpg as u64);
        let bm = self.get(bmb)?;
        let mut i = 0;
        while i < nb {
            if bm[i / 8] & 1 << (i % 8) != 0 { i += 1; continue; }
            let from = i;
            while i < nb && bm[i / 8] & 1 << (i % 8) == 0 { i += 1; }
            if (i - from) as u64 * bs >= least { out.push(((start + from as u64) * bs, (i - from) as u64 * bs)); }
        }
        Ok(Some(out))
    }

    fn inode_bitmap(&mut self, g: u32) -> R<u32> {
        let gd = self.gd[g as usize];
        if self.csum && gd.flags & BG_INODE_UNINIT != 0 && !self.dirty.contains(&gd.ib) {
            let (ipg, bs) = (self.ipg as usize, self.bs);
            let bm = self.set_new(gd.ib);
            for i in ipg..bs * 8 { bm[i / 8] |= 1 << (i % 8); }
        }
        self.touched.insert(g);
        Ok(gd.ib)
    }

    /// Allocate an inode (directories spread over groups, files near their
    /// parent) and initialise it with `mode`.
    pub fn alloc_inode(&mut self, mode: u16, parent: u32) -> R<u32> {
        if self.ro { return Err("read-only filesystem"); }
        let dir = mode & S_IFMT == S_IFDIR;
        let pg = if parent == 0 { 0 } else { (parent - 1) / self.ipg };
        let start = if dir { (self.last_dir_group + 1) % self.groups } else { pg };
        for k in 0..self.groups {
            let g = (start + k) % self.groups;
            let gd = self.gd[g as usize];
            if gd.free_i == 0 || (dir && gd.free_b < 16 && k + 1 < self.groups) { continue; }
            let ibm = self.inode_bitmap(g)?;
            let first = if g == 0 { self.first_ino.saturating_sub(1) as usize } else { 0 };
            let ipg = self.ipg as usize;
            let found = { let bm = self.get(ibm)?; (first..ipg).find(|&i| bm[i / 8] & (1 << (i % 8)) == 0) };
            let Some(i) = found else { continue };
            self.get_mut(ibm)?[i / 8] |= 1 << (i % 8);
            let ino = g * self.ipg + i as u32 + 1;
            {
                let gd = &mut self.gd[g as usize];
                gd.free_i -= 1;
                if dir { gd.dirs += 1; }
                gd.flags &= !BG_INODE_UNINIT;
            }
            if self.csum {
                // inodes past the high-water mark were never initialised
                let hw = (self.ipg - self.gd[g as usize].unused) as usize;
                if i + 1 > hw {
                    for k in hw..i { let n = g * self.ipg + k as u32 + 1; self.write_inode(n, &Inode::new(self.isz))?; }
                    self.gd[g as usize].unused = self.ipg - (i as u32 + 1);
                }
            }
            self.gd_dirty = true;
            self.free_inodes -= 1;
            if dir { self.last_dir_group = g; }
            let mut n = Inode::new(self.isz);
            n.set_mode(mode);
            n.set_times(crate::time::now() as u32);
            if self.isz > 128 { put16(&mut n.raw, 128, 32); }
            if self.extents && matches!(mode & S_IFMT, S_IFREG | S_IFDIR) { ext_root_init(&mut n); }
            self.write_inode(ino, &n)?;
            return Ok(ino);
        }
        Err("no free inodes left on the filesystem")
    }

    /// Delete an inode and all its blocks.
    pub fn free_inode(&mut self, ino: u32) -> R<()> {
        if ino < self.first_ino && ino != ROOT_INO { return Err("refusing to free a reserved inode"); }
        let mut i = self.read_inode(ino)?;
        let dir = i.mode() & S_IFMT == S_IFDIR;
        if self.ro { return Err("read-only filesystem"); }
        if self.listed.contains(&ino) { let rest: Vec<u32> = self.listed.iter().copied().filter(|i| *i != ino).collect(); self.deleted(&rest)?; }
        // (the target of a short link, or a device's number: no blocks)
        let bare = i.mode() & S_IFMT == S_IFLNK && self.data_blocks(&i) == 0 || !matches!(i.mode() & S_IFMT, S_IFLNK | S_IFREG | S_IFDIR);
        if !bare { self.truncate(ino, &mut i, 0)?; }
        self.drop_xattr_block(&mut i)?;
        let mut z = Inode::new(self.isz);
        put32(&mut z.raw, 20, crate::time::now() as u32);
        self.write_inode(ino, &z)?;
        let g = (ino - 1) / self.ipg;
        let bit = ((ino - 1) % self.ipg) as usize;
        let ibm = self.inode_bitmap(g)?;
        let bm = self.get_mut(ibm)?;
        if bm[bit / 8] & (1 << (bit % 8)) != 0 {
            bm[bit / 8] &= !(1 << (bit % 8));
            let gd = &mut self.gd[g as usize];
            gd.free_i += 1;
            if dir { gd.dirs = gd.dirs.saturating_sub(1); }
            self.free_inodes += 1;
            self.gd_dirty = true;
        }
        Ok(())
    }

    pub fn set_fl(&mut self, ino: u32, fl: u32) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let mut i = self.read_inode(ino)?;
        i.set_flags(i.flags() & !super::vfs::FL_USER | fl & super::vfs::FL_USER);
        self.write_inode(ino, &i)
    }

    /// The pieces a file lies in, from byte `at` to `end`.
    pub fn places(&mut self, ino: u32, at: u64, end: u64, max: usize) -> R<Vec<(u64, u64, u64, u32)>> {
        let i = self.read_inode(ino)?;
        let bs = self.bs as u64;
        let mut out: Vec<(u64, u64, u64, u32)> = Vec::new();
        for l in at / bs..end.min(i.size()).div_ceil(bs) {
            let b = self.bmap(&i, l as u32)? as u64 * bs;
            if b == 0 { continue; }
            match out.last_mut() {
                Some(x) if x.0 + x.2 == l * bs && x.1 + x.2 == b => x.2 += bs,
                _ => { if out.len() == max { break; } out.push((l * bs, b, bs, 0)); }
            }
        }
        Ok(out)
    }

    pub fn set_meta(&mut self, ino: u32, mode: u16, uid: u32, gid: u32, t: Times, links: u16) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let mut i = self.read_inode(ino)?;
        i.set_mode(mode);
        i.set_owner(uid, gid);
        i.set_time(8, 140, t.a);
        i.set_time(12, 132, t.c);
        i.set_time(16, 136, t.m);
        if i.has_extra(144) && le32(&i.raw, 144) == 0 { i.set_time(144, 148, if t.b > 0 { t.b } else { t.c }); }
        // more subdirectories than the field can count: 1 stands for that
        i.set_links(if mode & S_IFMT == S_IFDIR && links >= 65000 { 1 } else { links });
        self.write_inode(ino, &i)
    }

    pub fn takes(&mut self, ino: u32) -> Option<u64> { self.read_inode(ino).ok().map(|i| i.blocks512()) }

    /// Room for the bytes [from, to): where nothing is yet, blocks that read as
    /// zeros. (A file of the old kind has no such blocks: they are written.)
    pub fn reserve(&mut self, num: u32, from: u64, to: u64) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let mut i = self.read_inode(num)?;
        self.uninline(num, &mut i)?;
        let bs = self.bs as u64;
        let (first, end) = ((from / bs) as u32, to.div_ceil(bs).min(u32::MAX as u64) as u32);
        let mut goal = match first { 0 => 0, l => self.bmap(&i, l - 1)? + 1 };
        if goal <= 1 { goal = self.goal_for(num); }
        if !is_ext(&i) {
            let none = vec![0u8; self.bs];
            for l in first..end { if self.bmap(&i, l)? == 0 { let b = self.bmap_alloc(&mut i, l, goal)?; self.wr(b, &none)?; goal = b + 1; } }
            return self.write_inode(num, &i);
        }
        if i.raw[40..42] != EXT_MAGIC_TREE.to_le_bytes() { ext_root_init(&mut i); }
        let unit = (self.bs / 512) as i64;
        let (exts, tree) = self.ext_list(&i)?;
        let mut out: Vec<Ext> = Vec::with_capacity(exts.len() + 8);
        let (mut l, mut old) = (first, exts.into_iter().peekable());
        while l < end {
            // (what is there already, up to the next gap)
            if let Some(e) = old.next_if(|e| e.l <= l) { l = l.max(e.l + e.len); out.push(e); continue; }
            let most = old.peek().map_or(end, |e| e.l.min(end)) - l;
            let (p, n) = self.alloc_run(goal, most.min(32767))?;
            i.add_blocks512(unit * n as i64);
            goal = p + n;
            match out.last_mut() {
                Some(e) if e.un && e.l + e.len == l && e.p + e.len == p && e.len + n <= 32767 => e.len += n,
                _ => out.push(Ext { l, len: n, p, un: true }),
            }
            l += n;
        }
        out.extend(old);
        self.ext_store(num, &mut i, out, &tree, goal)?;
        self.write_inode(num, &i)
    }

    /// Holes where the blocks `ls` (in order) of a file with extents were.
    fn punch(&mut self, num: u32, ino: &mut Inode, ls: &[u32]) -> R<()> {
        self.fresh.insert(num);
        let mut runs: Vec<(u32, u32)> = Vec::new();
        for &l in ls { match runs.last_mut() { Some(r) if r.1 == l => r.1 += 1, _ => runs.push((l, l + 1)) } }
        let (exts, tree) = self.ext_list(ino)?;
        let mut out: Vec<Ext> = Vec::with_capacity(exts.len() + runs.len());
        let mut freed = 0i64;
        for e in exts {
            let (mut l, end) = (e.l, e.l + e.len);
            let first = runs.partition_point(|r| r.1 <= l);
            for &(a, b) in runs[first..].iter().take_while(|r| r.0 < end) {
                let (a, b) = (a.max(l), b.min(end));
                if a > l { out.push(Ext { l, len: a - l, p: e.p + (l - e.l), un: e.un }); }
                for k in a..b { self.free_block(e.p + (k - e.l)); }
                freed += (b - a) as i64;
                l = b;
            }
            if l < end { out.push(Ext { l, len: end - l, p: e.p + (l - e.l), un: e.un }); }
        }
        if freed == 0 { return Ok(()); }
        ino.add_blocks512(-freed * (self.bs / 512) as i64);
        let goal = self.goal_for(num);
        self.ext_store(num, ino, out, &tree, goal)
    }

    fn goal_for(&self, ino: u32) -> u32 {
        let g = (ino - 1) / self.ipg;
        let gd = self.gd[g as usize];
        // (with flexible groups the tables of many are together in the first)
        if gd.it < self.group_start(g) || gd.it - self.group_start(g) >= self.bpg { return self.group_start(g); }
        gd.it + (self.ipg as usize * self.isz / self.bs) as u32
    }

    // ------------------------------------------------------------ files

    pub fn read_file(&mut self, ino: u32) -> R<Vec<u8>> {
        let i = self.read_inode(ino)?;
        if Self::is_inline(&i) { return Ok(self.inline_data(&i)); }
        let size = i.size() as usize;
        let nb = (size + self.bs - 1) / self.bs;
        let mut out: Vec<u8> = Vec::new();
        if out.try_reserve_exact(nb * self.bs).is_err() { return Err("out of memory"); }
        out.resize(nb * self.bs, 0);
        let mut l = 0;
        while l < nb {
            let p = self.bmap(&i, l as u32)?;
            if p == 0 { l += 1; continue; }
            let mut n = 1;
            while l + n < nb && n < 64 && self.bmap(&i, (l + n) as u32)? == p + n as u32 { n += 1; }
            let bs = self.bs;
            self.rd(p, &mut out[l * bs..(l + n) * bs])?;
            l += n;
        }
        out.truncate(size);
        Ok(out)
    }

    /// Store `data` as the content of `ino`; bytes before `from` are known to
    /// be on disk already. Data blocks are written directly (ordered mode).
    pub fn write_file(&mut self, ino: u32, data: &[u8], from: usize) -> R<()> { self.write_from(ino, data.len(), from, |r| Ok(data[r].into())) }

    /// The same with data that `get` brings a piece at a time.
    pub fn write_from<'a>(&mut self, ino: u32, len: usize, from: usize, get: impl Fn(core::ops::Range<usize>) -> R<alloc::borrow::Cow<'a, [u8]>>) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let mut i = self.read_inode(ino)?;
        self.uninline(ino, &mut i)?; // (then nothing is on disk, and all is written)
        let bs = self.bs;
        let old_nb = ((i.size() as usize) + bs - 1) / bs;
        let nb = (len + bs - 1) / bs;
        let first = (from / bs).min(old_nb).min(nb);
        // Copy on write: changed blocks go to newly allocated blocks and the
        // old ones are released at commit, so the previous metadata still
        // describes intact data if power fails before the commit.
        if first < old_nb { self.truncate(ino, &mut i, first as u32)?; }
        let mut goal = if first > 0 { self.bmap(&i, first as u32 - 1)? + 1 } else { 0 };
        if goal <= 1 { goal = self.goal_for(ino); }
        if is_ext(&i) && i.raw[40..42] != EXT_MAGIC_TREE.to_le_bytes() { ext_root_init(&mut i); }
        let ls: Vec<u32> = (first as u32..nb as u32).collect();
        let ps = self.map_alloc(ino, &mut i, &ls, goal)?;
        let list: Vec<(u32, usize)> = ps.into_iter().zip(first..nb).collect();
        // runs of consecutive blocks in one write each
        let mut k = 0;
        while k < list.len() {
            let mut j = k + 1;
            while j < list.len() && list[j].0 == list[j - 1].0 + 1 && j - k < 64 { j += 1; }
            let (l0, l1) = (list[k].1, list[j - 1].1 + 1);
            let (s, e) = (l0 * bs, (l1 * bs).min(len));
            if e - s == (l1 - l0) * bs { self.wr(list[k].0, &get(s..e)?)?; } else {
                let mut buf = vec![0u8; (l1 - l0) * bs];
                buf[..e - s].copy_from_slice(&get(s..e)?);
                self.wr(list[k].0, &buf)?;
            }
            k = j;
        }
        i.set_size(len as u64);
        if len > 0x7fff_ffff && le32(&self.sb, 100) & RO_LARGE_FILE == 0 {
            let v = le32(&self.sb, 100) | RO_LARGE_FILE; put32(&mut self.sb, 100, v); self.sb_dirty = true;
        }
        self.write_inode(ino, &i)
    }

    pub fn read_link(&mut self, ino: u32) -> R<String> {
        let i = self.read_inode(ino)?;
        let size = i.size() as usize;
        let bytes = if self.data_blocks(&i) == 0 && size < 60 && !is_ext(&i) && !Self::is_inline(&i) { i.raw[40..40 + size].to_vec() } else {
            // (one that was read before: `missing`. It is data, and does not stay)
            let b = if Self::is_inline(&i) || size > self.bs { 0 } else { self.bmap(&i, 0)? };
            let mut d = if !self.dirty.contains(&b) && !self.home.contains_key(&b) && self.cache.contains_key(&b) { self.cache.remove(&b).unwrap_or_default() } else { self.read_file(ino)? };
            d.truncate(size);
            d
        };
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// The number of a device, major << 20 | minor: a short form where it fits,
    /// as Linux keeps it.
    pub fn read_dev(&mut self, ino: u32) -> R<u32> {
        let i = self.read_inode(ino)?;
        let (a, b) = (le32(&i.raw, 40), le32(&i.raw, 44));
        Ok(if a != 0 { (a >> 8 & 0xFF) << 20 | a & 0xFF } else { (b >> 8 & 0xFFF) << 20 | b & 0xFF | (b >> 12 & 0xFFF00) })
    }

    pub fn write_dev(&mut self, ino: u32, dev: u32) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let mut i = self.read_inode(ino)?;
        let (major, minor) = (dev >> 20, dev & 0xF_FFFF);
        for b in &mut i.raw[40..100] { *b = 0; }
        if major < 256 && minor < 256 { put32(&mut i.raw, 40, major << 8 | minor); } else { put32(&mut i.raw, 44, minor & 0xFF | major << 8 | (minor & 0xFFF00) << 12); }
        self.write_inode(ino, &i)
    }

    pub fn write_link(&mut self, ino: u32, target: &str) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let t = target.as_bytes();
        if t.len() < 60 {
            let mut i = self.read_inode(ino)?;
            self.uninline(ino, &mut i)?;
            if self.data_blocks(&i) != 0 || is_ext(&i) { self.truncate(ino, &mut i, 0)?; }
            for b in &mut i.raw[40..100] { *b = 0; }
            let f = i.flags() & !EXTENTS_FL;
            i.set_flags(f);
            i.raw[40..40 + t.len()].copy_from_slice(t);
            i.set_size(t.len() as u64);
            self.write_inode(ino, &i)
        } else {
            let mut i = self.read_inode(ino)?;
            if self.data_blocks(&i) == 0 && !is_ext(&i) {
                for b in &mut i.raw[40..100] { *b = 0; }
                if self.extents { ext_root_init(&mut i); }
                self.write_inode(ino, &i)?;
            }
            self.write_file(ino, t, 0)
        }
    }

    // ------------------------------------------------------------ page cache I/O

    /// Read pages `idx..` of file `ino` into `buf` (a multiple of 4 KiB):
    /// holes and bytes past the end read as zeroes; runs of consecutive
    /// blocks are read with one request.
    pub fn read_pages(&mut self, ino: u32, idx: u64, buf: &mut [u8]) -> R<()> {
        let i = self.read_inode(ino)?;
        let size = i.size();
        let bs = self.bs;
        buf.fill(0);
        if Self::is_inline(&i) {
            let d = self.inline_data(&i);
            let from = (idx as usize * PAGE).min(d.len());
            let n = (d.len() - from).min(buf.len());
            buf[..n].copy_from_slice(&d[from..from + n]);
            return Ok(());
        }
        let first = idx * PAGE as u64 / bs as u64;
        let n = (buf.len() / bs) as u64;
        let nb = ((size + bs as u64 - 1) / bs as u64).saturating_sub(first).min(n) as usize;
        let mut k = 0;
        while k < nb {
            let p = self.bmap(&i, (first + k as u64) as u32)?;
            if p == 0 { k += 1; continue; }
            let mut r = 1;
            while k + r < nb && r < 64 && self.bmap(&i, (first + (k + r) as u64) as u32)? == p + r as u32 { r += 1; }
            self.rd(p, &mut buf[k * bs..(k + r) * bs])?;
            k += r;
        }
        let start = idx * PAGE as u64;
        if size < start + buf.len() as u64 {
            let valid = size.saturating_sub(start) as usize;
            buf[valid..].fill(0);
        }
        self.last_read = (ino, idx + (buf.len() / PAGE) as u64);
        Ok(())
    }

    /// Where `n` pages from `idx` on are (DiskFs::place): as `read_pages` finds them.
    pub fn place(&mut self, ino: u32, idx: u64, n: usize) -> Option<Vec<(usize, u64, usize)>> {
        let i = self.read_inode(ino).ok()?;
        if Self::is_inline(&i) { return None; }
        let bs = self.bs;
        let first = idx * PAGE as u64 / bs as u64;
        let nb = ((i.size() + bs as u64 - 1) / bs as u64).saturating_sub(first).min((n * PAGE / bs) as u64) as usize;
        let mut out: Vec<(usize, u64, usize)> = Vec::new();
        for k in 0..nb {
            let p = self.bmap(&i, (first + k as u64) as u32).ok()?;
            if p == 0 { continue; }
            if p >= self.blocks || self.home.contains_key(&p) { return None; }
            let off = p as u64 * bs as u64;
            match out.last_mut() {
                Some(r) if r.0 + r.2 == k * bs && r.1 + r.2 as u64 == off => r.2 += bs,
                _ => out.push((k * bs, off, bs)),
            }
        }
        self.last_read = (ino, idx + n as u64);
        Some(out)
    }

    /// Write the pages `pages` (index, 4 KiB of data) of file `ino` in place
    /// and set its size (shrinking frees the blocks past the end). Data
    /// blocks are written directly (ordered mode); the block map or extent
    /// tree and the inode go into the next transaction.
    /// A page without data is a hole.
    /// New contents for parts of a file the last commit knows already: nothing
    /// but these pages has to get to the disk for them to be found again.
    /// False: it is not like that, and nothing is written.
    pub fn overwrite(&mut self, ino: u32, pages: &[(u64, &[u8])], size: u64) -> R<bool> {
        if self.ro || self.half.is_some() || self.fresh.contains(&ino) || self.failed != 0 && self.failed == self.done { return Ok(false); }
        let i = self.read_inode(ino)?;
        if i.size() != size || Self::is_inline(&i) { return Ok(false); }
        let per = PAGE / self.bs;
        if per == 0 { return Ok(false); }
        let nb = size.div_ceil(self.bs as u64);
        let exts = if is_ext(&i) { self.ext_list(&i)?.0 } else { Vec::new() };
        let mut to: Vec<(u32, &[u8])> = Vec::with_capacity(pages.len() * per);
        for &(idx, data) in pages {
            if data.is_empty() { return Ok(false); }
            for k in 0..per {
                let l = idx * per as u64 + k as u64;
                if l >= nb { break; }
                let l = l as u32;
                let p = if !is_ext(&i) { self.bmap(&i, l)? } else {
                    exts.get(exts.partition_point(|e| e.l + e.len <= l)).filter(|e| e.l <= l && !e.un).map_or(0, |e| e.p + (l - e.l))
                };
                if p == 0 { return Ok(false); }
                to.push((p, &data[k * self.bs..(k + 1) * self.bs]));
            }
        }
        self.write_runs(&to)?;
        Ok(true)
    }

    pub fn write_pages(&mut self, ino: u32, pages: &[(u64, &[u8])], size: u64) -> R<()> {
        static NOTHING: [u8; 65536] = [0; 65536];
        if self.ro { return Err("read-only filesystem"); }
        let mut i = self.read_inode(ino)?;
        if Self::is_inline(&i) {
            let old = self.read_file(ino)?;
            self.write_file(ino, &old, 0)?;
            i = self.read_inode(ino)?;
        }
        let bs = self.bs;
        let per = PAGE / bs;
        let nb = (size + bs as u64 - 1) / bs as u64;
        if nb > u32::MAX as u64 { return Err("file too large"); }
        let old_nb = (i.size() + bs as u64 - 1) / bs as u64;
        if nb < old_nb { self.truncate(ino, &mut i, nb as u32)?; }
        let mut ls: Vec<u32> = Vec::with_capacity(pages.len() * per);
        let mut src: Vec<&[u8]> = Vec::with_capacity(pages.len() * per);
        let mut holes: Vec<u32> = Vec::new();
        for &(idx, data) in pages {
            for k in 0..per {
                let l = idx * per as u64 + k as u64;
                if l >= nb { break; }
                if data.is_empty() {
                    // (in a file of the old kind the place stays, with zeros)
                    if is_ext(&i) { holes.push(l as u32); } else if self.bmap(&i, l as u32)? != 0 { ls.push(l as u32); src.push(&NOTHING[..bs]); }
                    continue;
                }
                ls.push(l as u32);
                src.push(&data[k * bs..(k + 1) * bs]);
            }
        }
        if !holes.is_empty() { self.punch(ino, &mut i, &holes)?; }
        let goal = match ls.first() {
            Some(&l) if l > 0 => match self.bmap(&i, l - 1)? { 0 => self.goal_for(ino), p => p + 1 },
            _ => self.goal_for(ino),
        };
        let ps = self.map_alloc(ino, &mut i, &ls, goal)?;
        // runs of consecutive blocks in one write each
        let mut buf: Vec<u8> = Vec::new();
        let mut k = 0;
        while k < ps.len() {
            let mut j = k + 1;
            while j < ps.len() && ps[j] == ps[j - 1] + 1 && j - k < 64 { j += 1; }
            if j - k == 1 { self.wr(ps[k], src[k])?; } else {
                buf.clear();
                for s in &src[k..j] { buf.extend_from_slice(s); }
                self.wr(ps[k], &buf)?;
            }
            k = j;
        }
        i.set_size(size);
        if size > 0x7fff_ffff && le32(&self.sb, 100) & RO_LARGE_FILE == 0 {
            let v = le32(&self.sb, 100) | RO_LARGE_FILE; put32(&mut self.sb, 100, v); self.sb_dirty = true;
        }
        put32(&mut i.raw, 16, crate::time::now() as u32);
        self.write_inode(ino, &i)
    }

    // ------------------------------------------------------------ extended attributes

    fn file_acl(i: &Inode) -> u32 { le32(&i.raw, 104) }

    /// Blocks holding file data (i_blocks without the attribute block).
    fn data_blocks(&self, i: &Inode) -> u64 {
        let ea = if Self::file_acl(i) != 0 { (self.bs / 512) as u64 } else { 0 };
        i.blocks512().saturating_sub(ea)
    }

    /// Offset of the in-inode attribute area (after i_extra_isize).
    fn ibody(&self, i: &Inode) -> Option<usize> {
        if self.isz <= 128 { return None; }
        let extra = le16(&i.raw, 128) as usize;
        let base = 128 + extra;
        if extra < 4 || extra & 3 != 0 || base + 8 > self.isz { return None; }
        Some(base)
    }

    fn parse_xattrs(area: &[u8], first: usize, rel: usize, out: &mut Vec<(String, Vec<u8>)>) {
        let mut o = first;
        while o + 16 <= area.len() {
            if le32(area, o) == 0 { break; }
            let nl = area[o] as usize;
            let idx = area[o + 1];
            let voff = le16(area, o + 2) as usize;
            let inum = le32(area, o + 4);
            let vsz = le32(area, o + 8) as usize;
            if o + 16 + nl > area.len() { break; }
            let name = &area[o + 16..o + 16 + nl];
            if inum == 0 && rel + voff + vsz <= area.len() && !(idx == 7 && name == b"data") {
                let v = &area[rel + voff..rel + voff + vsz];
                if let Some(full) = xattr_name(idx, name) {
                    let v = if idx == 2 || idx == 3 { acl_from_disk(v) } else { Some(v.to_vec()) };
                    if let Some(v) = v { out.push((full, v)); }
                }
            }
            o += (16 + nl + 3) & !3;
        }
    }

    /// Every extended attribute of `ino` ("user.x", "security.selinux",
    /// "system.posix_acl_access" in the Linux xattr format...).
    pub fn read_xattrs(&mut self, ino: u32) -> R<Vec<(String, Vec<u8>)>> {
        let i = self.read_inode(ino)?;
        let mut out = Vec::new();
        if let Some(b) = self.ibody(&i) {
            if le32(&i.raw, b) == XATTR_MAGIC {
                let area = &i.raw[..self.isz];
                Self::parse_xattrs(area, b + 4, b + 4, &mut out);
            }
        }
        let blk = Self::file_acl(&i);
        if blk != 0 && blk < self.blocks {
            let d = self.get(blk)?.clone();
            if le32(&d, 0) == XATTR_MAGIC { Self::parse_xattrs(&d, 32, 0, &mut out); }
        }
        Ok(out)
    }

    /// Lay out entries in `area`: entries from `first` (value offsets
    /// counted from `rel`), values packed from the end. None if they do not
    /// fit.
    fn pack_xattrs(area: &mut [u8], first: usize, rel: usize, items: &[(u8, Vec<u8>, Vec<u8>)]) -> bool {
        let mut o = first;
        let mut vend = area.len();
        for (idx, name, val) in items {
            let es = (16 + name.len() + 3) & !3;
            let vs = (val.len() + 3) & !3;
            if o + es + 4 > vend.saturating_sub(vs) { return false; }
            vend -= vs;
            area[vend..vend + vs].fill(0);
            area[vend..vend + val.len()].copy_from_slice(val);
            area[o] = name.len() as u8;
            area[o + 1] = *idx;
            put16(area, o + 2, (vend - rel) as u16);
            put32(area, o + 4, 0);
            put32(area, o + 8, val.len() as u32);
            put32(area, o + 12, xattr_hash(name, val));
            area[o + 16..o + 16 + name.len()].copy_from_slice(name);
            for b in &mut area[o + 16 + name.len()..o + es] { *b = 0; }
            o += es;
        }
        put32(area, o, 0);
        true
    }

    fn seal_xattr(&mut self, b: u32) {
        let (Some(seed), Some(blk)) = (self.seed, self.cache.get_mut(&b)) else { return };
        put32(blk, 16, 0);
        let c = crc32c(crc32c(seed, &(b as u64).to_le_bytes()), blk);
        put32(blk, 16, c);
    }

    /// Release the attribute block of `i` (shared blocks lose a reference).
    fn drop_xattr_block(&mut self, i: &mut Inode) -> R<()> {
        let blk = Self::file_acl(i);
        if blk == 0 || blk >= self.blocks { return Ok(()); }
        let refs = le32(self.get(blk)?, 4);
        if refs > 1 {
            put32(self.get_mut(blk)?, 4, refs - 1);
            self.seal_xattr(blk);
        } else {
            self.free_block(blk);
        }
        put32(&mut i.raw, 104, 0);
        put16(&mut i.raw, 118, 0);
        i.add_blocks512(-((self.bs / 512) as i64));
        Ok(())
    }

    /// Replace every extended attribute of `ino` with `list`: in the inode
    /// while they fit, the rest in one attribute block.
    pub fn write_xattrs(&mut self, ino: u32, list: &[(String, Vec<u8>)]) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let mut items: Vec<(u8, Vec<u8>, Vec<u8>)> = Vec::new();
        for (n, v) in list {
            let Some((idx, short)) = xattr_split(n) else { continue };
            let v = if idx == 2 || idx == 3 { match acl_to_disk(v) { Some(d) => d, None => return Err("invalid ACL") } } else { v.clone() };
            if short.len() > 255 || v.len() > self.bs - 64 { return Err("attribute too large"); }
            items.push((idx, Vec::from(short.as_bytes()), v));
        }
        items.sort_by(|a, b| (a.0, a.1.len(), &a.1).cmp(&(b.0, b.1.len(), &b.1)));
        let mut i = self.read_inode(ino)?;
        if Self::is_inline(&i) {
            // (its data is among the attributes)
            if i.mode() & S_IFMT == S_IFDIR { return Err("attributes of a directory kept in its inode"); }
            let d = self.inline_data(&i);
            self.write_file(ino, &d, 0)?;
            i = self.read_inode(ino)?;
        }
        if !items.is_empty() && le32(&self.sb, 92) & COMPAT_EXT_ATTR == 0 {
            let v = le32(&self.sb, 92) | COMPAT_EXT_ATTR; put32(&mut self.sb, 92, v); self.sb_dirty = true;
        }
        // in-inode area (give old inodes one if the extra fields are unused)
        if self.isz > 128 && le16(&i.raw, 128) == 0 && i.raw[128..160.min(self.isz)].iter().all(|&b| b == 0) {
            put16(&mut i.raw, 128, 32);
        }
        let mut rest = items.clone();
        if let Some(b) = self.ibody(&i) {
            let isz = self.isz;
            let mut fit = 0;
            while fit <= items.len() {
                let mut area = i.raw[..isz].to_vec();
                if !Self::pack_xattrs(&mut area[b + 4..], 0, 0, &items[..fit]) { break; }
                fit += 1;
            }
            let fit = fit.saturating_sub(1).min(items.len());
            let area = &mut i.raw[b..isz];
            area.fill(0);
            if fit > 0 {
                put32(area, 0, XATTR_MAGIC);
                Self::pack_xattrs(&mut area[4..], 0, 0, &items[..fit]);
            }
            rest = items[fit..].to_vec();
        }
        let old = Self::file_acl(&i);
        if rest.is_empty() {
            self.drop_xattr_block(&mut i)?;
        } else {
            let bs = self.bs;
            let mut blk = vec![0u8; bs];
            put32(&mut blk, 0, XATTR_MAGIC);
            put32(&mut blk, 4, 1);
            put32(&mut blk, 8, 1);
            if !Self::pack_xattrs(&mut blk, 32, 0, &rest) { return Err("extended attributes do not fit"); }
            // block hash over the entry hashes
            let mut h = 0u32;
            let mut o = 32;
            while o + 16 <= bs && le32(&blk, o) != 0 {
                h = (h << 16) ^ (h >> 16) ^ le32(&blk, o + 12);
                o += (16 + blk[o] as usize + 3) & !3;
            }
            put32(&mut blk, 12, h);
            let reuse = old != 0 && old < self.blocks && le32(self.get(old)?, 4) <= 1;
            let target = if reuse { old } else {
                if old != 0 { self.drop_xattr_block(&mut i)?; }
                let g = self.goal_for(ino);
                let b = self.alloc_block(g)?;
                i.add_blocks512((bs / 512) as i64);
                put32(&mut i.raw, 104, b);
                put16(&mut i.raw, 118, 0);
                b
            };
            self.set_new(target).copy_from_slice(&blk);
            self.seal_xattr(target);
        }
        self.write_inode(ino, &i)
    }

    // ------------------------------------------------------------ directories

    pub fn read_dir(&mut self, ino: u32) -> R<Vec<(String, u32, u8)>> {
        let i = self.read_inode(ino)?;
        if i.mode() & S_IFMT != S_IFDIR { return Err("not a directory"); }
        let mut out = Vec::new();
        let filetype = self.filetype;
        let mut take = |blk: &[u8]| {
            let mut off = 0;
            while off + 8 <= blk.len() {
                let ino = le32(blk, off);
                let rec = le16(blk, off + 4) as usize;
                let nl = blk[off + 6] as usize;
                if rec < 8 || off + rec > blk.len() || 8 + nl > rec { break; }
                if ino != 0 {
                    let name = &blk[off + 8..off + 8 + nl];
                    if name != b"." && name != b".." {
                        let ft = if filetype { blk[off + 7] } else { FT_UNKNOWN };
                        out.push((String::from_utf8_lossy(name).into_owned(), ino, ft));
                    }
                }
                off += rec;
            }
        };
        if Self::is_inline(&i) {
            // the parent, then entries; more entries in the attribute
            take(&i.raw[44..100]);
            if let Some((at, len)) = self.inline_rest(&i) { take(&i.raw[at..at + len]); }
        } else {
            let nb = (i.size() as usize + self.bs - 1) / self.bs;
            for l in 0..nb {
                let p = self.bmap(&i, l as u32)?;
                if p != 0 { take(self.get(p)?); }
            }
        }
        for e in out.iter_mut() {
            if e.2 == FT_UNKNOWN || e.2 > 7 {
                e.2 = match self.read_inode(e.1)?.mode() & S_IFMT { S_IFDIR => FT_DIR, S_IFLNK => FT_SYMLINK, S_IFREG => FT_REG, 0o020000 => FT_CHR, 0o060000 => FT_BLK, 0o010000 => FT_FIFO, 0o140000 => FT_SOCK, _ => FT_UNKNOWN };
            }
        }
        Ok(out)
    }

    /// The directory that ".." of directory `ino` names.
    pub fn parent(&mut self, ino: u32) -> R<u32> {
        let i = self.read_inode(ino)?;
        let p = if Self::is_inline(&i) { i.block(0) } else {
            let b = self.bmap(&i, 0)?;
            if b == 0 { return Err("directory has a hole"); }
            let d = self.get(b)?;
            // "." is 12 bytes, and ".." comes after it, in every format
            if &d[8..9] != b"." || &d[20..22] != b".." { return Err("directory without \"..\""); }
            le32(d, 12)
        };
        if p == 0 { Err("directory without \"..\"") } else { Ok(p) }
    }

    /// Directory `ino` has moved into `parent`, and nothing in it has changed.
    pub fn set_parent(&mut self, ino: u32, parent: u32) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        // (one that cannot be read stays as it is: no reason to write nothing at all)
        if !self.parent(ino).is_ok_and(|p| p != parent) { return Ok(()); }
        let mut i = self.read_inode(ino)?;
        if Self::is_inline(&i) { i.set_block(0, parent); return self.write_inode(ino, &i); }
        let b = self.bmap(&i, 0)?;
        let seed = self.inode_seed(ino, &i);
        // (the first block of a hashed tree has its checksum elsewhere)
        let at = if i.flags() & INDEX_FL != 0 { Some(32) } else { None };
        let mut d = self.get(b)?.clone();
        put32(&mut d, 12, parent);
        self.seal_dir(seed, &mut d, at);
        self.get_mut(b)?.copy_from_slice(&d);
        Ok(())
    }

    /// Rewrite directory `ino` with `entries` (plus "." and "..").
    pub fn write_dir(&mut self, ino: u32, parent: u32, entries: &[(String, u32, u8)]) -> R<()> {
        if self.ro { return Err("read-only filesystem"); }
        let bs = self.bs;
        let room = self.dir_room();
        let mut i = self.read_inode(ino)?;
        self.uninline(ino, &mut i)?;
        let seed = self.inode_seed(ino, &i);
        let mut blocks: Vec<Vec<u8>> = Vec::new();
        let mut cur = vec![0u8; bs];
        let mut off = 0usize;
        let mut last = 0usize;
        let ft = self.filetype;
        let push = |name: &[u8], e_ino: u32, t: u8, blocks: &mut Vec<Vec<u8>>, cur: &mut Vec<u8>, off: &mut usize, last: &mut usize| {
            let need = (8 + name.len() + 3) & !3;
            if *off + need > room {
                let lo = *last;
                put16(cur, lo + 4, (room - lo) as u16);
                blocks.push(core::mem::replace(cur, vec![0u8; bs]));
                *off = 0;
            }
            put32(cur, *off, e_ino);
            put16(cur, *off + 4, need as u16);
            cur[*off + 6] = name.len() as u8;
            cur[*off + 7] = if ft { t } else { 0 };
            cur[*off + 8..*off + 8 + name.len()].copy_from_slice(name);
            *last = *off;
            *off += need;
        };
        push(b".", ino, FT_DIR, &mut blocks, &mut cur, &mut off, &mut last);
        push(b"..", parent, FT_DIR, &mut blocks, &mut cur, &mut off, &mut last);
        for (n, e, t) in entries {
            let nb = n.as_bytes();
            if nb.is_empty() || nb.len() > 255 { continue; }
            push(nb, *e, *t, &mut blocks, &mut cur, &mut off, &mut last);
        }
        put16(&mut cur, last + 4, (room - last) as u16);
        blocks.push(cur);
        // more than one block on a dir_index filesystem: a hashed tree
        let mut indexed = false;
        if blocks.len() > 1 && le32(&self.sb, 92) & COMPAT_DIR_INDEX != 0 {
            if let Some(b) = self.build_htree(ino, parent, entries, seed) { blocks = b; indexed = true; }
        }
        if !indexed { for b in blocks.iter_mut() { self.seal_dir(seed, b, None); } }
        let old_nb = (i.size() as usize + bs - 1) / bs;
        let goal = self.goal_for(ino);
        let ls: Vec<u32> = (0..blocks.len() as u32).collect();
        let ps = self.map_alloc(ino, &mut i, &ls, goal)?;
        for (p, content) in ps.into_iter().zip(blocks.iter()) {
            self.set_new(p).copy_from_slice(content);
        }
        if old_nb > blocks.len() { self.truncate(ino, &mut i, blocks.len() as u32)?; }
        i.set_size((blocks.len() * bs) as u64);
        i.set_flags(if indexed { i.flags() | INDEX_FL } else { i.flags() & !INDEX_FL });
        self.write_inode(ino, &i)
    }

    /// The directory hash of `name` (ext4 dirhash: hash with the low bit clear).
    pub fn dirhash(&self, name: &[u8]) -> u32 {
        let ver = self.sb[0xFC];
        let unsigned = le32(&self.sb, 0x160) & 0x2 != 0;
        let mut seed = [0u32; 4];
        for k in 0..4 { seed[k] = le32(&self.sb, 0xEC + k * 4); }
        dx_hash(name, ver, unsigned, &seed)
    }

    /// Directory blocks of an htree: the dx_root, index nodes when there
    /// are more leaves than the root holds, then the leaves (entries sorted
    /// by hash; equal hashes never straddle two leaves). None if the
    /// directory is too large for two index levels.
    fn build_htree(&self, ino: u32, parent: u32, entries: &[(String, u32, u8)], seed: Option<u32>) -> Option<Vec<Vec<u8>>> {
        let bs = self.bs;
        let room = self.dir_room();
        let ft = self.filetype;
        let mut ents: Vec<(u32, &[u8], u32, u8)> = entries.iter()
            .filter(|(n, _, _)| !n.is_empty() && n.len() <= 255)
            .map(|(n, e, t)| (self.dirhash(n.as_bytes()), n.as_bytes(), *e, *t)).collect();
        ents.sort_by(|a, b| a.0.cmp(&b.0).then(a.1.cmp(b.1)));
        // leaves: fill to ~3/4 so later growth does not split at once (and
        // never split a run of equal hashes)
        let mut leaves: Vec<(u32, Vec<u8>)> = Vec::new();
        let mut i = 0;
        while i < ents.len() {
            let start_hash = ents[i].0;
            let mut blk = vec![0u8; bs];
            let (mut off, mut last) = (0usize, 0usize);
            while i < ents.len() {
                // the whole run of this hash must fit
                let h = ents[i].0;
                let mut j = i;
                let mut need_run = 0;
                while j < ents.len() && ents[j].0 == h { need_run += (8 + ents[j].1.len() + 3) & !3; j += 1; }
                if off != 0 && (off + need_run > room || off > bs * 3 / 4) { break; }
                if need_run > room { return None; }
                for k in i..j {
                    let (_, name, e, t) = ents[k];
                    let need = (8 + name.len() + 3) & !3;
                    put32(&mut blk, off, e);
                    put16(&mut blk, off + 4, need as u16);
                    blk[off + 6] = name.len() as u8;
                    blk[off + 7] = if ft { t } else { 0 };
                    blk[off + 8..off + 8 + name.len()].copy_from_slice(name);
                    last = off;
                    off += need;
                }
                i = j;
            }
            put16(&mut blk, last + 4, (room - last) as u16);
            leaves.push((start_hash, blk));
        }
        if leaves.is_empty() { let mut b = vec![0u8; bs]; put16(&mut b, 4, room as u16); leaves.push((0, b)); }
        // (a checksum takes the place of the last entry)
        let tail = seed.is_some() as usize;
        let root_limit = (bs - 32) / 8 - tail;
        let node_limit = (bs - 8) / 8 - tail;
        let n = leaves.len();
        let levels = if n <= root_limit { 0 } else if n <= root_limit * node_limit { 1 } else { return None };
        let nodes = if levels == 0 { 0 } else { (n + node_limit - 1) / node_limit };
        // logical blocks: 0 root, 1..=nodes index nodes, then the leaves
        let first_leaf = 1 + nodes as u32;
        let mut root = vec![0u8; bs];
        put32(&mut root, 0, ino);
        put16(&mut root, 4, 12);
        root[6] = 1; root[7] = if ft { FT_DIR } else { 0 }; root[8] = b'.';
        put32(&mut root, 12, parent);
        put16(&mut root, 16, (bs - 12) as u16);
        root[18] = 2; root[19] = if ft { FT_DIR } else { 0 }; root[20] = b'.'; root[21] = b'.';
        root[28] = self.sb[0xFC]; // hash version (signedness comes from s_flags)
        root[29] = 8; // info length
        root[30] = levels as u8;
        // entries: (count, limit) + block of entry 0, then (hash, block) pairs
        let fill = |b: &mut [u8], at: usize, limit: usize, list: &[(u32, u32)]| {
            put16(b, at, limit as u16);
            put16(b, at + 2, list.len() as u16);
            put32(b, at + 4, list[0].1);
            for (k, &(h, blk)) in list.iter().enumerate().skip(1) {
                put32(b, at + k * 8, h);
                put32(b, at + k * 8 + 4, blk);
            }
        };
        let leaf_list: Vec<(u32, u32)> = leaves.iter().enumerate().map(|(k, l)| (l.0, first_leaf + k as u32)).collect();
        let mut out = Vec::new();
        if levels == 0 {
            fill(&mut root, 32, root_limit, &leaf_list);
            self.seal_dir(seed, &mut root, Some(32));
            out.push(root);
        } else {
            let chunks: Vec<&[(u32, u32)]> = leaf_list.chunks(node_limit).collect();
            let top: Vec<(u32, u32)> = chunks.iter().enumerate().map(|(k, c)| (c[0].0, 1 + k as u32)).collect();
            fill(&mut root, 32, root_limit, &top);
            self.seal_dir(seed, &mut root, Some(32));
            out.push(root);
            for c in &chunks {
                let mut nb = vec![0u8; bs];
                put16(&mut nb, 4, bs as u16); // empty fake entry covering the block
                fill(&mut nb, 8, node_limit, c);
                self.seal_dir(seed, &mut nb, Some(8));
                out.push(nb);
            }
        }
        for (_, mut l) in leaves { self.seal_dir(seed, &mut l, None); out.push(l); }
        Some(out)
    }

    // ------------------------------------------------------------ journal

    fn load_journal(&mut self) -> R<()> {
        let ji = self.read_inode(JOURNAL_INO)?;
        let n = (ji.size() / self.bs as u64) as u32;
        if n < 64 { return Err("journal too small"); }
        let mut map = Vec::with_capacity(n as usize);
        for l in 0..n { let p = self.bmap(&ji, l)?; if p == 0 { return Err("journal has holes"); } map.push(p); }
        let mut jsb = vec![0u8; self.bs];
        self.rd(map[0], &mut jsb)?;
        if be32(&jsb, 0) != J_MAGIC || !matches!(be32(&jsb, 4), 3 | 4) { return Err("bad journal superblock"); }
        // (the end of it may be set aside for fast commits)
        let maxlen = be32(&jsb, 16).min(n) - if be32(&jsb, 4) == 4 && be32(&jsb, 36) & 0x20 != 0 { match be32(&jsb, 84) { 0 => 256, n => n } } else { 0 }.min(n / 2);
        let first = be32(&jsb, 20);
        let seq = be32(&jsb, 24);
        let start = be32(&jsb, 28);
        if first == 0 || first >= maxlen { return Err("bad journal geometry"); }
        let incompat = if be32(&jsb, 4) == 4 { be32(&jsb, 40) } else { 0 };
        if start != 0 && incompat & !0x1F != 0 {
            crate::klog!("ext4: {}: the journal has to be replayed by the system that wrote it: read-only until then", block::name(self.dev));
            self.ro = true;
            return Ok(());
        }
        self.journal = Some(Journal { map, maxlen, first, seq, head: 0 });
        if self.torn && start == 0 { return Err(BAD_SUPER); }
        if start != 0 {
            crate::klog!("ext4: replaying the journal");
            let next = self.recover(start, seq, incompat)?;
            self.journal.as_mut().unwrap().seq = next;
        }
        if start != 0 || le32(&self.sb, 96) & INCOMPAT_RECOVER != 0 {
            let v = le32(&self.sb, 96) & !INCOMPAT_RECOVER;
            put32(&mut self.sb, 96, v);
            self.sb_dirty = true;
            self.write_jsb(0)?;
            self.flush()?;
            // persist the cleared flag at once so a later crash does not replay twice
            self.write_super_direct()?;
        }
        // An empty journal can change its format: FreeTNU writes the plain
        // one (32-bit block numbers, no checksums).
        if incompat & !1 != 0 || (be32(&jsb, 4) == 4 && be32(&jsb, 36) != 0) {
            let p = self.jblk(0);
            self.rd(p, &mut jsb)?;
            putbe32(&mut jsb, 36, 0);
            putbe32(&mut jsb, 40, incompat & 1);
            jsb[80] = 0;
            putbe32(&mut jsb, 252, 0);
            self.wr(p, &jsb)?;
            self.flush()?;
        }
        Ok(())
    }

    /// Files that were deleted (or cut) while a program had them open when the
    /// power failed: finish that. A list through the inodes, and the file of
    /// newer filesystems.
    fn finish_deletes(&mut self) -> R<()> {
        let mut n = 0;
        let mut at = le32(&self.sb, 0xE8);
        while at != 0 {
            if n > self.inodes { return Err("their list has no end"); }
            let i = self.read_inode(at)?;
            let next = le32(&i.raw, 20);
            self.finish_delete(at)?;
            (at, n) = (next, n + 1);
        }
        if n > 0 { put32(&mut self.sb, 0xE8, 0); self.sb_dirty = true; }
        if le32(&self.sb, 100) & RO_ORPHAN_PRESENT != 0 {
            let of = le32(&self.sb, 0x280);
            if le32(&self.sb, 92) & COMPAT_ORPHAN_FILE == 0 || of == 0 { return Err("their file is missing"); }
            let oi = self.read_inode(of)?;
            let seed = self.inode_seed(of, &oi);
            for l in 0..(oi.size() / self.bs as u64) as u32 {
                let b = self.bmap(&oi, l)?;
                if b == 0 { continue; }
                let t = self.bs - 8;
                let list: Vec<u32> = { let blk = self.get(b)?; if le32(blk, t) != ORPHAN_MAGIC { return Err("their file is damaged"); } (0..t / 4).map(|k| le32(blk, k * 4)).filter(|x| *x != 0).collect() };
                if list.is_empty() { continue; }
                for ino in list { self.finish_delete(ino)?; n += 1; }
                let blk = self.get_mut(b)?;
                blk[..t].fill(0);
                if let Some(s) = seed { let c = crc32c(crc32c(s, &(b as u64).to_le_bytes()), &blk[..t]); put32(blk, t + 4, c); }
            }
            let v = le32(&self.sb, 100) & !RO_ORPHAN_PRESENT;
            put32(&mut self.sb, 100, v);
            self.sb_dirty = true;
        }
        if n > 0 { crate::klog!("ext4: {}: {} files deleted while open are gone now", block::name(self.dev), n); self.commit()?; }
        Ok(())
    }

    /// These have no name any more, and are in use: if the power fails, the next
    /// mount (here or on Linux) has to find them. The list goes from the
    /// superblock through the inodes.
    pub fn deleted(&mut self, open: &[u32]) -> R<()> {
        if self.ro || (open.is_empty() && self.listed.is_empty()) { return Ok(()); }
        let want: BTreeSet<u32> = open.iter().copied().collect();
        let was: BTreeSet<u32> = self.listed.iter().copied().collect();
        if want == was { return Ok(()); }
        let mut next = BTreeMap::new();
        for (k, i) in self.listed.iter().enumerate() { next.insert(*i, self.listed.get(k + 1).copied().unwrap_or(0)); }
        let list: Vec<u32> = want.difference(&was).copied().chain(self.listed.iter().copied().filter(|i| want.contains(i))).collect();
        for (k, &i) in list.iter().enumerate() {
            let n = list.get(k + 1).copied().unwrap_or(0);
            if next.get(&i) == Some(&n) { continue; }
            let mut x = self.read_inode(i)?;
            x.set_links(0);
            put32(&mut x.raw, 20, n);
            self.write_inode(i, &x)?;
        }
        put32(&mut self.sb, 0xE8, list.first().copied().unwrap_or(0));
        self.sb_dirty = true;
        self.listed = list;
        Ok(())
    }

    fn finish_delete(&mut self, ino: u32) -> R<()> {
        let mut i = self.read_inode(ino)?;
        if i.mode() == 0 { return Ok(()); }
        if i.links() == 0 { return self.free_inode(ino); }
        let keep = i.size().div_ceil(self.bs as u64) as u32;
        self.truncate(ino, &mut i, keep)?;
        put32(&mut i.raw, 20, 0);
        self.write_inode(ino, &i)
    }

    fn jblk(&self, pos: u32) -> u32 { self.journal.as_ref().unwrap().map[pos as usize] }

    fn write_jsb(&mut self, start: u32) -> R<()> {
        let j = self.journal.as_ref().unwrap();
        let p = j.map[0];
        let seq = j.seq;
        let mut b = vec![0u8; self.bs];
        self.rd(p, &mut b)?;
        putbe32(&mut b, 24, seq);
        putbe32(&mut b, 28, start);
        self.wr(p, &b)
    }

    /// Replay committed transactions from `start` (two passes, honouring
    /// revoke records). Returns the next sequence number.
    fn recover(&mut self, start: u32, seq0: u32, incompat: u32) -> R<u32> {
        let (first, maxlen) = { let j = self.journal.as_ref().unwrap(); (j.first, j.maxlen) };
        let b64 = incompat & 0x2 != 0;
        let csum3 = incompat & 0x10 != 0;
        let csum2 = incompat & 0x8 != 0;
        let tag_bytes = if csum3 { 16 } else { let t = if csum2 { 14 } else { 12 }; if b64 { t } else { t - 4 } };
        let next = |p: u32| if p + 1 >= maxlen { first } else { p + 1 };
        let mut pos = start;
        let mut seq = seq0;
        let mut replay: Vec<(u32, u32, u32, bool)> = Vec::new(); // (seq, target, log pos, escaped)
        let mut revoked: BTreeMap<u32, u32> = BTreeMap::new();
        let mut pending: Vec<(u32, u32, u32, bool)> = Vec::new();
        let mut pending_rev: Vec<u32> = Vec::new();
        let mut buf = vec![0u8; self.bs];
        let mut steps = 0u32;
        loop {
            steps += 1;
            if steps > maxlen * 2 { break; }
            self.rd(self.jblk(pos), &mut buf)?;
            if be32(&buf, 0) != J_MAGIC || be32(&buf, 8) != seq { break; }
            match be32(&buf, 4) {
                1 => {
                    // descriptor: tags follow the 12-byte header
                    let mut o = 12;
                    let mut p = pos;
                    let end = if csum2 || csum3 { self.bs - 4 } else { self.bs };
                    loop {
                        if o + tag_bytes > end { break; }
                        let target = be32(&buf, o);
                        let flags = if csum3 { be32(&buf, o + 4) } else { u16::from_be_bytes([buf[o + 6], buf[o + 7]]) as u32 };
                        p = next(p);
                        pending.push((seq, target, p, flags & 1 != 0));
                        o += tag_bytes;
                        if flags & 2 == 0 { o += 16; }
                        if flags & 8 != 0 { break; }
                    }
                    pos = next(p);
                }
                2 => {
                    replay.append(&mut pending);
                    for r in pending_rev.drain(..) { let e = revoked.entry(r).or_insert(seq); if *e < seq { *e = seq; } }
                    seq = seq.wrapping_add(1);
                    pos = next(pos);
                }
                5 => {
                    let count = (be32(&buf, 12) as usize).min(self.bs);
                    let w = if b64 { 8 } else { 4 };
                    let mut o = 16;
                    while o + w <= count { pending_rev.push(if b64 { be32(&buf, o + 4) } else { be32(&buf, o) }); o += w; }
                    pos = next(pos);
                }
                _ => break,
            }
        }
        let mut n = 0;
        for (s, target, p, esc) in &replay {
            if let Some(rs) = revoked.get(target) { if *rs >= *s { continue; } }
            if *target >= self.blocks { continue; }
            self.rd(self.jblk(*p), &mut buf)?;
            if *esc { putbe32(&mut buf, 0, J_MAGIC); }
            self.wr(*target, &buf)?;
            self.cache.remove(target);
            n += 1;
        }
        self.flush()?;
        crate::klog!("ext4: journal replayed ({} blocks, {} transactions)", n, seq.wrapping_sub(seq0));
        // the replay may have changed the superblock and descriptors
        let mut sb = vec![0u8; 1024];
        if block::read(self.dev, 1024, &mut sb) == 1024 && le16(&sb, 56) == EXT_MAGIC { self.sb = sb; }
        if self.seed.is_some() && crc32c(!0, &self.sb[..0x3FC]) != le32(&self.sb, 0x3FC) { return Err(BAD_SUPER); }
        self.gd_dirty = false;
        self.read_gdt()?;
        Ok(seq)
    }

    /// Fold a group's numbers into its descriptor (what else is in it stays).
    fn encode_gd(&self, g: usize, d: &mut [u8]) {
        let x = self.gd[g];
        put32(d, 0, x.bb); put32(d, 4, x.ib); put32(d, 8, x.it);
        put16(d, 12, x.free_b as u16); put16(d, 14, x.free_i as u16); put16(d, 16, x.dirs as u16);
        put16(d, 18, x.flags);
        if self.csum { put16(d, 28, x.unused as u16); }
        if self.seed.is_some() { put16(d, 0x18, x.bbc as u16); put16(d, 0x1A, x.ibc as u16); }
        if d.len() >= 64 {
            for (o, v) in [(0x2C, x.free_b), (0x2E, x.free_i), (0x30, x.dirs), (0x32, x.unused), (0x38, x.bbc), (0x3A, x.ibc)] { put16(d, o, (v >> 16) as u16); }
        }
        if self.csum { let c = self.gd_csum(g as u32, d); put16(d, 30, c); }
    }

    fn sb_loc(&self) -> (u32, usize) { ((1024 / self.bs) as u32, 1024 % self.bs) }

    /// Fold the descriptors and the superblock into the dirty block set.
    fn stage_super(&mut self) -> R<()> {
        for g in core::mem::take(&mut self.touched) {
            let Some(seed) = self.seed else { break };
            let x = self.gd[g as usize];
            if self.dirty.contains(&x.bb) { self.gd[g as usize].bbc = crc32c(seed, &self.cache[&x.bb][..self.bpg as usize / 8]); self.gd_dirty = true; }
            if self.dirty.contains(&x.ib) { self.gd[g as usize].ibc = crc32c(seed, &self.cache[&x.ib][..self.ipg as usize / 8]); self.gd_dirty = true; }
        }
        if self.gd_dirty {
            let per = self.bs / self.desc;
            for n in 0..self.gdt_blocks {
                let at = self.gdt_loc(n);
                let mut blk = self.get(at)?.clone();
                for k in 0..per {
                    let g = n as usize * per + k;
                    if g >= self.groups as usize { break; }
                    self.encode_gd(g, &mut blk[k * self.desc..(k + 1) * self.desc]);
                }
                if self.cache[&at] != blk { *self.get_mut(at)? = blk; }
            }
            self.gd_dirty = false;
            self.sb_dirty = true;
        }
        if self.sb_dirty || !self.dirty.is_empty() {
            put32(&mut self.sb, 12, self.free_blocks.min(u32::MAX as u64) as u32);
            put32(&mut self.sb, 16, self.free_inodes);
            put32(&mut self.sb, 48, crate::time::now() as u32);
            self.seal_super();
            let (b, o) = self.sb_loc();
            let mut sb = self.sb.clone();
            // (while this copy is on the disk the journal still counts)
            if self.journal.is_some() {
                let v = le32(&sb, 96) | INCOMPAT_RECOVER;
                put32(&mut sb, 96, v);
                if self.seed.is_some() { let c = crc32c(!0, &sb[..0x3FC]); put32(&mut sb, 0x3FC, c); }
            }
            self.get_mut(b)?[o..o + 1024].copy_from_slice(&sb);
            self.sb_dirty = false;
        }
        Ok(())
    }

    fn write_super_direct(&mut self) -> R<()> {
        self.seal_super();
        let (b, o) = self.sb_loc();
        let mut blk = self.get(b)?.clone();
        blk[o..o + 1024].copy_from_slice(&self.sb);
        self.cache.insert(b, blk.clone());
        self.wr(b, &blk)?;
        self.flush()
    }

    /// Mark the filesystem on the disk as one whose journal has to be
    /// replayed, or no longer. (Linux throws the journal away of one that is
    /// not marked: the mark stays until the journal is empty.)
    fn set_recover(&mut self, on: bool) -> R<()> {
        let (b, o) = self.sb_loc();
        let mut blk = vec![0u8; self.bs];
        self.rd(b, &mut blk)?;
        if le16(&blk, o + 56) != EXT_MAGIC { return Err("the superblock is gone"); }
        let was = le32(&blk, o + 96);
        let v = if on { was | INCOMPAT_RECOVER } else { was & !INCOMPAT_RECOVER };
        put32(&mut blk, o + 96, v);
        if self.seed.is_some() { let c = crc32c(!0, &blk[o..o + 0x3FC]); put32(&mut blk, o + 0x3FC, c); }
        if v != was { self.wr(b, &blk)?; }
        if !on && !self.dirty.contains(&b) { if let Some(c) = self.cache.get_mut(&b) { *c = blk; } }
        Ok(())
    }

    /// What the journal holds goes to its place, and the journal is empty.
    /// (At the end, when it is full, and when nothing has happened for a while.)
    pub fn settle(&mut self) -> R<()> {
        self.finish()?;
        self.settle_now = false;
        if self.ro || self.journal.as_ref().is_none_or(|j| j.head == 0) { return Ok(()); }
        let rest: Vec<u32> = self.home.keys().copied().filter(|b| !self.moved.contains(b)).collect();
        self.go_home(&rest)?;
        self.flush()?;
        self.empty_journal()
    }

    /// Committed blocks go to their places.
    fn go_home(&mut self, list: &[u32]) -> R<()> {
        // changed again since the last commit: what was committed is in the journal
        let mut old: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
        for b in list {
            let Some(pos) = self.home.get(b) else { continue };
            if !self.dirty.contains(b) && self.cache.contains_key(b) { continue; }
            let mut c = vec![0u8; self.bs];
            self.rd(self.jblk(pos & !ESCAPED), &mut c)?;
            if pos & ESCAPED != 0 { putbe32(&mut c, 0, J_MAGIC); }
            old.insert(*b, c);
        }
        let list: Vec<(u32, &[u8])> = list.iter().map(|b| (*b, old.get(b).or_else(|| self.cache.get(b)).map_or(&[][..], |v| v.as_slice()))).collect();
        self.write_runs(&list)
    }

    /// Everything is in its place, for certain: the journal begins anew.
    fn empty_journal(&mut self) -> R<()> {
        self.moving = false;
        self.tail = None;
        self.write_jsb(0)?;
        self.flush()?;
        self.home.clear();
        self.moved.clear();
        self.journal.as_mut().unwrap().head = 0;
        // (the superblock may wait in memory for the next commit: only the mark on the disk changes)
        self.set_recover(false)
    }

    /// A few committed blocks go to their places, if the disk has nothing else
    /// to do; when the last one is there, the journal is emptied. A commit may
    /// come in between: what it changes has to go home once more. (Written too
    /// early is no harm: the journal has the same, and it is on the disk.)
    /// Returns whether there is more to do.
    pub fn tend(&mut self) -> R<bool> {
        if !self.moving || self.ro || self.journal.as_ref().is_none_or(|j| j.head == 0) { self.moving = false; return Ok(false); }
        if self.half.is_some() { return Ok(true); }
        if let Some(t) = self.tail {
            match block::landed(self.dev, t) {
                None => return Ok(true),
                Some(ok) => {
                    self.tail = None;
                    if !ok { self.moved.clear(); self.moving = false; return Err("write error"); }
                    if self.moved.len() == self.home.len() { self.empty_journal()?; return Ok(false); }
                }
            }
        }
        if block::busy(self.dev) { return Ok(true); }
        let list: Vec<u32> = self.home.keys().copied().filter(|b| !self.moved.contains(b)).take(24).collect();
        self.go_home(&list)?;
        self.moved.extend(list);
        if self.moved.len() == self.home.len() { self.tail = Some(block::ticket(self.dev)); }
        Ok(true)
    }
    fn start_moving(&mut self) { self.moving = true; TEND.store(true, core::sync::atomic::Ordering::Relaxed); }

    /// Nothing changes at the moment: a good time to empty the journal.
    pub fn idle(&mut self) -> R<()> {
        if self.half.is_some() || self.home.is_empty() || crate::time::now().saturating_sub(self.last_commit) < 5 { return Ok(()); }
        self.start_moving();
        Ok(())
    }

    /// Commit every pending metadata change as one journal transaction. It is
    /// added to the ones before; that takes two flushes of the disk's cache.
    pub fn commit(&mut self) -> R<()> { self.begin()?; self.finish() }

    /// Begin a commit; `step` goes on with it. Its number is `self.begun`.
    pub fn begin(&mut self) -> R<()> {
        if self.ro { return Ok(()); }
        self.finish()?;
        let freed: BTreeSet<u32> = if self.journal.is_some() { self.pending_free.iter().copied().collect() } else { BTreeSet::new() };
        self.apply_frees()?;
        self.stage_super()?;
        if self.dirty.is_empty() { return if self.settle_now { self.settle() } else { Ok(()) }; }
        let list: Vec<u32> = self.dirty.iter().copied().collect();
        let bs = self.bs;
        let per_desc = (bs - 12 - 16) / 8;
        let ndesc = (list.len() + per_desc - 1) / per_desc;
        let need = (ndesc + list.len() + 1) as u32;
        // (kept free of wrapping around: what does not fit begins anew)
        if self.journal.as_ref().is_some_and(|j| j.head != 0 && j.head + need > j.maxlen) { let s = self.settle_now; self.settle()?; self.settle_now = s; }
        let fits = self.journal.as_ref().map_or(false, |j| need + j.first < j.maxlen);
        if fits {
            let (first, seq, fresh) = { let j = self.journal.as_ref().unwrap(); (if j.head == 0 { j.first } else { j.head }, j.seq, j.head == 0) };
            // 1. the filesystem needs recovery from here on; the journal says
            //    where to begin only when what it holds is on the disk
            if fresh { self.set_recover(true)?; }
            // 2. descriptors and block copies, written in runs of at most 64
            //    blocks so a large transaction needs little memory
            let mut pos = first;
            let mut run: Vec<u8> = Vec::with_capacity(64 * bs);
            let mut run_start = self.jblk(pos);
            let mut held: Vec<(u32, u32)> = Vec::with_capacity(list.len());
            for chunk in list.chunks(per_desc) {
                let mut d = vec![0u8; bs];
                putbe32(&mut d, 0, J_MAGIC); putbe32(&mut d, 4, 1); putbe32(&mut d, 8, seq);
                let mut o = 12;
                for (k, &b) in chunk.iter().enumerate() {
                    let mut flags: u16 = 0;
                    if self.cache.get(&b).map_or(false, |v| be32(v, 0) == J_MAGIC) { flags |= 1; }
                    if k > 0 { flags |= 2; }
                    if k + 1 == chunk.len() { flags |= 8; }
                    putbe32(&mut d, o, b);
                    d[o + 6..o + 8].copy_from_slice(&flags.to_be_bytes());
                    o += 8;
                    if k == 0 { d[o..o + 16].copy_from_slice(&self.uuid); o += 16; }
                }
                let blocks = core::iter::once(None).chain(chunk.iter().map(Some));
                for item in blocks {
                    let jb = self.jblk(pos);
                    if run.len() == 64 * bs || (!run.is_empty() && jb != run_start + (run.len() / bs) as u32) {
                        self.wr(run_start, &run)?;
                        run.clear();
                    }
                    if run.is_empty() { run_start = jb; }
                    match item {
                        None => run.extend_from_slice(&d),
                        Some(b) => {
                            let at = run.len();
                            held.push((*b, pos));
                            match self.cache.get(b) { Some(v) => run.extend_from_slice(v), None => run.resize(at + bs, 0) }
                            if be32(&run, at) == J_MAGIC { putbe32(&mut run, at, 0); held.last_mut().unwrap().1 |= ESCAPED; }
                        }
                    }
                    pos += 1;
                }
            }
            if !run.is_empty() { self.wr(run_start, &run)?; }
            drop(run);
            let undo = held.iter().map(|&(b, p)| (b, self.home.insert(b, p))).collect();
            for (b, _) in &held { self.moved.remove(b); }
            self.tail = None;
            self.dirty.clear();
            self.fresh.clear();
            self.half = Some(Half { sealed: false, ticket: block::ticket(self.dev), first, pos, fresh, undo, freed });
            self.begun += 1;
            return Ok(());
        } else {
            if self.journal.is_some() { crate::klog!("ext4: transaction of {} blocks exceeds the journal, writing in place", list.len()); }
            let home: Vec<(u32, &[u8])> = list.iter().map(|b| (*b, self.cache.get(b).map(|v| v.as_slice()).unwrap_or(&[]))).collect();
            self.write_runs(&home)?;
            if self.journal.is_some() { self.set_recover(false)?; }
            self.flush()?;
        }
        self.dirty.clear();
        self.fresh.clear();
        self.trim_cache();
        Ok(())
    }

    /// The commit under way, to its end.
    pub fn finish(&mut self) -> R<()> {
        while let Some(h) = &self.half { let ok = block::flush_to(self.dev, h.ticket); self.go_on(ok)?; }
        Ok(())
    }

    /// Go on with the commit under way if the disk is ready: has the one with
    /// this number ended? This does not wait.
    pub fn step(&mut self, number: u64) -> Option<R<()>> {
        while let Some(h) = &self.half {
            if self.done >= number { break; }
            let Some(ok) = block::landed(self.dev, h.ticket) else { return None };
            let _ = self.go_on(ok);
        }
        Some(if self.failed >= number && number != 0 { Err("the disk did not take it") } else { Ok(()) })
    }

    /// What was written last is on the disk, or it is not.
    fn go_on(&mut self, ok: bool) -> R<()> {
        let Some(mut h) = self.half.take() else { return Ok(()) };
        let r = if !ok { Err("write error") } else if !h.sealed { self.seal(&h) } else { Ok(()) };
        if let Err(e) = r {
            crate::klog!("\x1b[31m{}: commit failed: {}\x1b[0m", block::name(self.dev), e);
            for (b, old) in h.undo {
                self.dirty.insert(b);
                match old { Some(p) => { self.home.insert(b, p); } None => { self.home.remove(&b); } }
            }
            self.done = self.begun;
            self.failed = self.begun;
            return Err(e);
        }
        if !h.sealed {
            h.sealed = true;
            h.ticket = block::ticket(self.dev);
            self.half = Some(h);
            return Ok(());
        }
        let j = self.journal.as_mut().unwrap();
        j.seq = j.seq.wrapping_add(1);
        j.head = h.pos + 1;
        let (full, early) = (j.head > j.maxlen / 4 * 3, j.head > j.maxlen / 4);
        self.last_commit = crate::time::now();
        self.done = self.begun;
        if self.settle_now || full || self.home.len() > 5000 { self.settle()?; } else if early || self.home.len() > MOVE_FROM.load(core::sync::atomic::Ordering::Relaxed) { self.start_moving(); }
        self.trim_cache();
        Ok(())
    }

    /// Where to begin, and the commit block.
    fn seal(&mut self, h: &Half) -> R<()> {
        if h.fresh { self.write_jsb(h.first)?; }
        let mut c = vec![0u8; self.bs];
        putbe32(&mut c, 0, J_MAGIC); putbe32(&mut c, 4, 2); putbe32(&mut c, 8, self.journal.as_ref().unwrap().seq);
        c[48..56].copy_from_slice(&(crate::time::now()).to_be_bytes());
        self.wr(self.jblk(h.pos), &c)
    }

    /// The commit begun last, and whether it is under way.
    pub fn last(&self) -> (u64, bool) { (self.begun, self.half.is_some()) }

    /// What people call it: by what it has.
    pub fn kind(&self) -> &'static str {
        if le32(&self.sb, 96) & INCOMPAT_EXTENTS != 0 { "ext4" } else if le32(&self.sb, 92) & COMPAT_HAS_JOURNAL != 0 { "ext3" } else { "ext2" }
    }

    pub fn uuid_string(&self) -> String {
        let u = &self.uuid;
        alloc::format!("{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
            u[0], u[1], u[2], u[3], u[4], u[5], u[6], u[7], u[8], u[9], u[10], u[11], u[12], u[13], u[14], u[15])
    }

    /// Bytes of metadata waiting for the next commit.
    pub fn pending_bytes(&self) -> usize { self.dirty.len() * self.bs }

    pub fn journal_blocks(&self) -> u32 { self.journal.as_ref().map_or(0, |j| j.maxlen) }
}

// ------------------------------------------------------------ mkfs

/// Create an empty ext3 filesystem on block device `dev`.
pub fn mkfs(dev: usize, label: &str) -> R<()> {
    let bs = 4096usize;
    let total = block::size(dev) / bs as u64;
    if total < 16384 { return Err("partition smaller than 64 MiB"); }
    let mut blocks = total.min(0xFFFF_F000) as u32;
    let bpg = 32768u32;
    let isz = 256usize;
    let mut groups = (blocks + bpg - 1) / bpg;
    // inode ratio: one per 16 KiB
    fn ipg_for(blocks: u32, groups: u32, bs: usize) -> u32 {
        let want = (blocks as u64 * bs as u64 / 16384) / groups as u64;
        ((want as u32 + 15) & !15).clamp(32, (bs * 8) as u32)
    }
    fn gdt_blocks(groups: u32, bs: usize) -> u32 { ((groups as usize * 32 + bs - 1) / bs) as u32 }
    let mut ipg = ipg_for(blocks, groups, bs);
    // a tiny last group would only hold metadata: drop it
    let last = blocks - (groups - 1) * bpg;
    let overhead = (if sparse_group(groups - 1) { 1 + gdt_blocks(groups, bs) } else { 0 }) + 2 + (ipg as usize * isz / bs) as u32;
    if groups > 1 && last < overhead + 256 {
        blocks -= last;
        groups -= 1;
        ipg = ipg_for(blocks, groups, bs);
    }
    let gdtb = gdt_blocks(groups, bs);
    let itb = (ipg as usize * isz / bs) as u32;
    let mut uuid = [0u8; 16];
    crate::fs::file::random_bytes(&mut uuid);
    uuid[6] = (uuid[6] & 0x0f) | 0x40;
    uuid[8] = (uuid[8] & 0x3f) | 0x80;
    let now = crate::time::now() as u32;

    let mut gd = Vec::with_capacity(groups as usize);
    let mut free_total = 0u64;
    for g in 0..groups {
        let base = g * bpg;
        let off = base + if sparse_group(g) { 1 + gdtb } else { 0 };
        let nb = (blocks - base).min(bpg);
        let used = off - base + 2 + itb;
        let x = Gd { bb: off, ib: off + 1, it: off + 2, free_b: nb - used, free_i: ipg, dirs: 0, flags: BG_INODE_UNINIT, unused: ipg, bbc: 0, ibc: 0 };
        free_total += x.free_b as u64;
        gd.push(x);
    }
    // bitmaps, written directly (one block each per group)
    let mut bm = vec![0u8; bs];
    for g in 0..groups {
        let x = gd[g as usize];
        let base = g * bpg;
        let nb = (blocks - base).min(bpg) as usize;
        bm.fill(0);
        for i in 0..(x.it + itb - base) as usize { bm[i / 8] |= 1 << (i % 8); }
        for i in nb..bs * 8 { bm[i / 8] |= 1 << (i % 8); }
        if block::write(dev, x.bb as u64 * bs as u64, &bm) != bs as i64 { return Err("write error"); }
        bm.fill(0);
        for i in ipg as usize..bs * 8 { bm[i / 8] |= 1 << (i % 8); }
        if block::write(dev, x.ib as u64 * bs as u64, &bm) != bs as i64 { return Err("write error"); }
    }
    // zero the first inode table block of group 0 (reserved inodes 1..11)
    let z = vec![0u8; bs];
    for k in 0..((11 * isz + bs - 1) / bs) as u32 {
        if block::write(dev, (gd[0].it + k) as u64 * bs as u64, &z) != bs as i64 { return Err("write error"); }
    }

    let mut sb = vec![0u8; 1024];
    let inodes = ipg * groups;
    put32(&mut sb, 0, inodes);
    put32(&mut sb, 4, blocks);
    put32(&mut sb, 8, blocks / 50);
    put32(&mut sb, 20, 0);
    put32(&mut sb, 24, 2);
    put32(&mut sb, 28, 2);
    put32(&mut sb, 32, bpg);
    put32(&mut sb, 36, bpg);
    put32(&mut sb, 40, ipg);
    put32(&mut sb, 48, now);
    put16(&mut sb, 54, 0xffff);
    put16(&mut sb, 56, EXT_MAGIC);
    put16(&mut sb, 58, 1);
    put16(&mut sb, 60, 1);
    put32(&mut sb, 64, now);
    put32(&mut sb, 76, 1);
    put32(&mut sb, 84, 11);
    put16(&mut sb, 88, isz as u16);
    put32(&mut sb, 92, COMPAT_HAS_JOURNAL | COMPAT_EXT_ATTR | COMPAT_DIR_INDEX);
    // htree directories: half-MD4 with a seed derived from the UUID
    for k in 0..4 { put32(&mut sb, 0xEC + k * 4, le32(&uuid, (k * 4) % 16) ^ 0x5bd1_e995u32.wrapping_mul(k as u32 + 1)); }
    sb[0xFC] = 1;
    put32(&mut sb, 96, INCOMPAT_FILETYPE | INCOMPAT_EXTENTS);
    put32(&mut sb, 100, RO_SPARSE_SUPER | RO_LARGE_FILE | RO_GDT_CSUM);
    sb[104..120].copy_from_slice(&uuid);
    let lb = label.as_bytes();
    sb[120..120 + lb.len().min(16)].copy_from_slice(&lb[..lb.len().min(16)]);
    put32(&mut sb, 224, JOURNAL_INO);
    let mut seed = [0u8; 16];
    crate::fs::file::random_bytes(&mut seed);
    sb[236..252].copy_from_slice(&seed);
    sb[252] = 1;
    put32(&mut sb, 264, now);
    put16(&mut sb, 348, 32);
    put16(&mut sb, 350, 32);
    put32(&mut sb, 352, 2); // unsigned directory hash

    let mut fs = Fs {
        dev, bs, blocks, first_data: 0, bpg, ipg, isz, groups, gdt_blocks: gdtb, gd, gd_dirty: true,
        free_blocks: free_total, free_inodes: inodes, inodes, first_ino: 11, sb, sb_dirty: true, csum: true, seed: None, touched: BTreeSet::new(), torn: false, filetype: true, uuid,
        cache: BTreeMap::new(), out: 0, stale: BTreeSet::new(), stay: false, need: u32::MAX, dirty: BTreeSet::new(), home: BTreeMap::new(), moved: BTreeSet::new(), moving: false, tail: None, settle_now: false, last_commit: 0, pending_free: Vec::new(), half: None, begun: 0, done: 0, failed: 0, fresh: BTreeSet::new(), listed: Vec::new(), journal: None, last_dir_group: 0, label: String::from(label),
        ro: false, desc: 32, extents: true, last_read: (0, 0),
    };
    // reserved inodes 1..=11 are in use
    {
        let ib = fs.gd[0].ib;
        let b = fs.get_mut(ib)?;
        for i in 0..11 { b[i / 8] |= 1 << (i % 8); }
        let g0 = &mut fs.gd[0];
        g0.free_i -= 11;
        g0.flags &= !BG_INODE_UNINIT;
        g0.unused = ipg - 11;
        g0.dirs = 2;
        fs.free_inodes -= 11;
    }
    // root directory and lost+found
    let mut root = Inode::new(isz);
    root.set_mode(S_IFDIR | 0o755);
    root.set_times(now);
    root.set_links(3);
    put16(&mut root.raw, 128, 32);
    fs.write_inode(ROOT_INO, &root)?;
    let mut lpf = Inode::new(isz);
    lpf.set_mode(S_IFDIR | 0o700);
    lpf.set_times(now);
    lpf.set_links(2);
    put16(&mut lpf.raw, 128, 32);
    fs.write_inode(LPF_INO, &lpf)?;
    fs.write_dir(ROOT_INO, ROOT_INO, &[(String::from("lost+found"), LPF_INO, FT_DIR)])?;
    fs.write_dir(LPF_INO, ROOT_INO, &[])?;
    // journal: contiguous blocks after the metadata of group 0
    let jblocks: u32 = if blocks >= 1 << 20 { 32768 } else if blocks >= 1 << 18 { 16384 } else { 4096 };
    let mut ji = Inode::new(isz);
    ji.set_mode(S_IFREG | 0o600);
    ji.set_times(now);
    ji.set_links(1);
    put16(&mut ji.raw, 128, 32);
    let mut goal = fs.gd[0].it + itb + 64;
    let mut jmap = Vec::with_capacity(jblocks as usize);
    for l in 0..jblocks { let p = fs.bmap_alloc(&mut ji, l, goal)?; goal = p + 1; jmap.push(p); }
    ji.set_size(jblocks as u64 * bs as u64);
    fs.write_inode(JOURNAL_INO, &ji)?;
    // backup of the journal inode's block map (s_jnl_blocks), as mke2fs does
    fs.sb[253] = 1;
    for k in 0..15 { put32(&mut fs.sb, 268 + 4 * k, ji.block(k)); }
    put32(&mut fs.sb, 268 + 60, le32(&ji.raw, 108));
    put32(&mut fs.sb, 268 + 64, le32(&ji.raw, 4));
    // journal superblock (version 2), other journal blocks need no init
    let mut j = vec![0u8; bs];
    putbe32(&mut j, 0, J_MAGIC); putbe32(&mut j, 4, 4); putbe32(&mut j, 8, 0);
    putbe32(&mut j, 12, bs as u32); putbe32(&mut j, 16, jblocks); putbe32(&mut j, 20, 1);
    putbe32(&mut j, 24, 1); putbe32(&mut j, 28, 0);
    j[48..64].copy_from_slice(&uuid);
    putbe32(&mut j, 64, 1);
    if block::write(dev, jmap[0] as u64 * bs as u64, &j) != bs as i64 { return Err("write error"); }
    // write everything in place: block 0 also wipes any older boot-area header
    fs.get_mut(0)?.fill(0);
    fs.commit()?;
    // backup superblocks and descriptor tables
    let gdt: Vec<u8> = { let mut v = Vec::new(); for b in 0..gdtb { v.extend_from_slice(fs.get(1 + b)?); } v };
    for g in 1..groups {
        if !sparse_group(g) { continue; }
        let mut blk = vec![0u8; bs];
        blk[..1024].copy_from_slice(&fs.sb);
        put16(&mut blk, 90, g as u16);
        let base = (g * bpg) as u64 * bs as u64;
        if block::write(dev, base, &blk) != bs as i64 { return Err("write error"); }
        if block::write(dev, base + bs as u64, &gdt) != gdt.len() as i64 { return Err("write error"); }
    }
    // wipe the legacy FreeTNU root header copy at 4 KiB if the GDT did not cover it
    if !block::flush(dev) { return Err("flush error"); }
    crate::klog!("ext3: created on /dev/{}: {} MiB, {} groups, {} inodes, {} MiB journal",
        block::name(dev), blocks as u64 * bs as u64 >> 20, groups, inodes, jblocks as u64 * bs as u64 >> 20);
    Ok(())
}

/// Quick probe: does `dev` hold an ext2/3 superblock?
pub fn probe(dev: usize) -> bool {
    let mut sb = [0u8; 512];
    block::read(dev, 1024, &mut sb) == 512 && le16(&sb, 56) == EXT_MAGIC
}

// ------------------------------------------------------------ xattr names and ACLs

/// "user.foo" -> (1, "foo"), the ACLs -> (2|3, ""), ...
fn xattr_split(name: &str) -> Option<(u8, &str)> {
    match name {
        "system.posix_acl_access" => return Some((2, "")),
        "system.posix_acl_default" => return Some((3, "")),
        _ => {}
    }
    for (p, i) in [("user.", 1u8), ("trusted.", 4), ("security.", 6), ("system.", 7)] {
        if let Some(r) = name.strip_prefix(p) { if !r.is_empty() { return Some((i, r)); } }
    }
    None
}

fn xattr_name(idx: u8, name: &[u8]) -> Option<String> {
    let n = core::str::from_utf8(name).ok()?;
    Some(match idx {
        1 => alloc::format!("user.{}", n),
        2 => String::from("system.posix_acl_access"),
        3 => String::from("system.posix_acl_default"),
        4 => alloc::format!("trusted.{}", n),
        6 => alloc::format!("security.{}", n),
        7 => alloc::format!("system.{}", n),
        _ => return None,
    })
}

/// ext4_xattr_hash_entry
fn xattr_hash(name: &[u8], val: &[u8]) -> u32 {
    let mut h = 0u32;
    for &c in name { h = (h << 5) ^ (h >> 27) ^ c as u32; }
    for w in val.chunks(4) {
        let mut b = [0u8; 4];
        b[..w.len()].copy_from_slice(w);
        h = (h << 16) ^ (h >> 16) ^ u32::from_le_bytes(b);
    }
    h
}

const ACL_USER_OBJ: u16 = 1;
const ACL_USER: u16 = 2;
const ACL_GROUP_OBJ: u16 = 4;
const ACL_GROUP: u16 = 8;
const ACL_MASK: u16 = 0x10;
const ACL_OTHER: u16 = 0x20;

/// Linux xattr ACL (version 2, 8-byte entries) -> ext4 on-disk ACL
/// (version 1, 4-byte entries for the owner/group/mask/other tags).
fn acl_to_disk(v: &[u8]) -> Option<Vec<u8>> {
    if v.len() < 4 || (v.len() - 4) % 8 != 0 || le32(v, 0) != 2 { return None; }
    let mut out = Vec::from(1u32.to_le_bytes());
    for e in v[4..].chunks(8) {
        let tag = le16(e, 0);
        out.extend_from_slice(&e[0..4]);
        match tag {
            ACL_USER | ACL_GROUP => out.extend_from_slice(&e[4..8]),
            ACL_USER_OBJ | ACL_GROUP_OBJ | ACL_MASK | ACL_OTHER => {}
            _ => return None,
        }
    }
    Some(out)
}

fn acl_from_disk(v: &[u8]) -> Option<Vec<u8>> {
    if v.len() < 4 || le32(v, 0) != 1 { return None; }
    let mut out = Vec::from(2u32.to_le_bytes());
    let mut o = 4;
    while o + 4 <= v.len() {
        let tag = le16(v, o);
        out.extend_from_slice(&v[o..o + 4]);
        match tag {
            ACL_USER | ACL_GROUP => {
                if o + 8 > v.len() { return None; }
                out.extend_from_slice(&v[o + 4..o + 8]);
                o += 8;
            }
            _ => { out.extend_from_slice(&u32::MAX.to_le_bytes()); o += 4; }
        }
    }
    Some(out)
}

// ------------------------------------------------------------ htree hashes

fn str2hashbuf(msg: &[u8], unsigned: bool, num: usize) -> [u32; 8] {
    let mut buf = [0u32; 8];
    let len = msg.len();
    let mut pad = (len as u32) | ((len as u32) << 8);
    pad |= pad << 16;
    let mut val = pad;
    let n = len.min(num * 4);
    let mut bi = 0;
    let mut num = num as i32;
    for i in 0..n {
        let c = if unsigned { msg[i] as u32 } else { msg[i] as i8 as i32 as u32 };
        val = c.wrapping_add(val << 8);
        if i % 4 == 3 { buf[bi] = val; bi += 1; val = pad; num -= 1; }
    }
    num -= 1;
    if num >= 0 { buf[bi] = val; bi += 1; }
    while num > 0 { num -= 1; if bi < 8 { buf[bi] = pad; bi += 1; } }
    buf
}

fn half_md4(buf: &mut [u32; 4], inp: &[u32; 8]) {
    let (mut a, mut b, mut c, mut d) = (buf[0], buf[1], buf[2], buf[3]);
    let f = |x: u32, y: u32, z: u32| z ^ (x & (y ^ z));
    let g = |x: u32, y: u32, z: u32| (x & y).wrapping_add((x ^ y) & z);
    let h = |x: u32, y: u32, z: u32| x ^ y ^ z;
    const K2: u32 = 0o13240474631;
    const K3: u32 = 0o15666365641;
    macro_rules! r { ($f:expr, $a:ident, $b:ident, $c:ident, $d:ident, $x:expr, $s:expr) => { $a = $a.wrapping_add($f($b, $c, $d)).wrapping_add($x).rotate_left($s); } }
    r!(f, a, b, c, d, inp[0], 3); r!(f, d, a, b, c, inp[1], 7); r!(f, c, d, a, b, inp[2], 11); r!(f, b, c, d, a, inp[3], 19);
    r!(f, a, b, c, d, inp[4], 3); r!(f, d, a, b, c, inp[5], 7); r!(f, c, d, a, b, inp[6], 11); r!(f, b, c, d, a, inp[7], 19);
    r!(g, a, b, c, d, inp[1].wrapping_add(K2), 3); r!(g, d, a, b, c, inp[3].wrapping_add(K2), 5); r!(g, c, d, a, b, inp[5].wrapping_add(K2), 9); r!(g, b, c, d, a, inp[7].wrapping_add(K2), 13);
    r!(g, a, b, c, d, inp[0].wrapping_add(K2), 3); r!(g, d, a, b, c, inp[2].wrapping_add(K2), 5); r!(g, c, d, a, b, inp[4].wrapping_add(K2), 9); r!(g, b, c, d, a, inp[6].wrapping_add(K2), 13);
    r!(h, a, b, c, d, inp[3].wrapping_add(K3), 3); r!(h, d, a, b, c, inp[7].wrapping_add(K3), 9); r!(h, c, d, a, b, inp[2].wrapping_add(K3), 11); r!(h, b, c, d, a, inp[6].wrapping_add(K3), 15);
    r!(h, a, b, c, d, inp[1].wrapping_add(K3), 3); r!(h, d, a, b, c, inp[5].wrapping_add(K3), 9); r!(h, c, d, a, b, inp[0].wrapping_add(K3), 11); r!(h, b, c, d, a, inp[4].wrapping_add(K3), 15);
    buf[0] = buf[0].wrapping_add(a); buf[1] = buf[1].wrapping_add(b); buf[2] = buf[2].wrapping_add(c); buf[3] = buf[3].wrapping_add(d);
}

fn tea(buf: &mut [u32; 4], inp: &[u32; 8]) {
    let (mut b0, mut b1) = (buf[0], buf[1]);
    let (a, b, c, d) = (inp[0], inp[1], inp[2], inp[3]);
    let mut sum: u32 = 0;
    for _ in 0..16 {
        sum = sum.wrapping_add(0x9E37_79B9);
        b0 = b0.wrapping_add(((b1 << 4).wrapping_add(a)) ^ (b1.wrapping_add(sum)) ^ ((b1 >> 5).wrapping_add(b)));
        b1 = b1.wrapping_add(((b0 << 4).wrapping_add(c)) ^ (b0.wrapping_add(sum)) ^ ((b0 >> 5).wrapping_add(d)));
    }
    buf[0] = buf[0].wrapping_add(b0);
    buf[1] = buf[1].wrapping_add(b1);
}

/// ext4's dirhash (major hash only). `ver`: 0 legacy, 1 half-MD4, 2 TEA.
pub fn dx_hash(name: &[u8], ver: u8, unsigned: bool, seed: &[u32; 4]) -> u32 {
    let mut buf = [0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476];
    if seed.iter().any(|&x| x != 0) { buf = *seed; }
    let hash = match ver {
        1 => {
            let mut p = name;
            loop {
                let inp = str2hashbuf(p, unsigned, 8);
                half_md4(&mut buf, &inp);
                if p.len() <= 32 { break; }
                p = &p[32..];
            }
            buf[1]
        }
        2 => {
            let mut p = name;
            loop {
                let inp = str2hashbuf(p, unsigned, 4);
                tea(&mut buf, &inp);
                if p.len() <= 16 { break; }
                p = &p[16..];
            }
            buf[0]
        }
        _ => {
            let (mut h0, mut h1) = (0x12a3_fe2du32, 0x37ab_e8f9u32);
            for &c in name {
                let v = if unsigned { c as u32 } else { c as i8 as i32 as u32 };
                let mut h = h1.wrapping_add(h0 ^ v.wrapping_mul(7_152_373));
                if h & 0x8000_0000 != 0 { h = h.wrapping_sub(0x7fff_ffff); }
                h1 = h0;
                h0 = h;
            }
            h0 << 1
        }
    };
    let h = hash & !1;
    if h == 0x7fff_ffff << 1 { (0x7fff_ffff - 1) << 1 } else { h }
}
