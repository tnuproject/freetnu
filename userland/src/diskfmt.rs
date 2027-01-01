//! Disk formatting helpers for sysinstall: GPT partition tables and a
//! FAT32 image builder (for the EFI System Partition).
use crate::sys;
use alloc::string::String;
use alloc::vec;
use alloc::vec::Vec;

/// Files and FAT regions are read and written in pieces of this size: the
/// recovery image of the desktop is close to 1 GB and must not be in memory twice.
const PIECE: usize = 4 << 20;

pub const GUID_BIOS_BOOT: &str = "21686148-6449-6e6f-744e-656564454649";
pub const GUID_ESP: &str = "c12a7328-f81f-11d2-ba4b-00a0c93ec93b";
/// FreeTNU root image partition type.
pub const GUID_FREETNU_ROOT: &str = "3e1f4b52-9a8d-4c07-b0e9-46524545544e";

pub fn crc32(d: &[u8]) -> u32 {
    let mut c: u32 = 0xFFFF_FFFF;
    for &b in d {
        c ^= b as u32;
        for _ in 0..8 { c = if c & 1 != 0 { (c >> 1) ^ 0xEDB8_8320 } else { c >> 1 }; }
    }
    !c
}

pub fn guid_parse(s: &str) -> [u8; 16] {
    let h: Vec<u8> = s.bytes().filter(|c| c.is_ascii_hexdigit()).collect();
    let mut raw = [0u8; 16];
    for i in 0..16 { raw[i] = u8::from_str_radix(core::str::from_utf8(&h[i * 2..i * 2 + 2]).unwrap_or("0"), 16).unwrap_or(0); }
    // mixed endian: first three fields little endian
    [raw[3], raw[2], raw[1], raw[0], raw[5], raw[4], raw[7], raw[6], raw[8], raw[9], raw[10], raw[11], raw[12], raw[13], raw[14], raw[15]]
}

pub fn guid_fmt(g: &[u8; 16]) -> String {
    alloc::format!("{:02x}{:02x}{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}-{:02x}{:02x}{:02x}{:02x}{:02x}{:02x}",
        g[3], g[2], g[1], g[0], g[5], g[4], g[7], g[6], g[8], g[9], g[10], g[11], g[12], g[13], g[14], g[15])
}

pub fn random_guid() -> [u8; 16] {
    let mut g = [0u8; 16];
    let fd = sys::open("/dev/urandom", 0, 0);
    if fd >= 0 { sys::read(fd as i32, &mut g); sys::close(fd as i32); }
    g[7] = (g[7] & 0x0F) | 0x40; // version 4 (byte 7 = high byte of field 3)
    g[8] = (g[8] & 0x3F) | 0x80;
    g
}

pub struct Part { pub name: String, pub type_guid: &'static str, pub start: u64, pub sectors: u64, pub guid: [u8; 16] }

pub fn pwrite(fd: i32, off: u64, data: &[u8]) -> Result<(), String> {
    if sys::lseek(fd, off as i64, 0) < 0 { return Err(String::from("seek failed")); }
    let mut done = 0;
    while done < data.len() {
        let n = sys::write(fd, &data[done..]);
        if n <= 0 { return Err(alloc::format!("write failed at {} ({})", off + done as u64, sys::strerror(n))); }
        done += n as usize;
    }
    Ok(())
}

/// Write a protective MBR + primary and backup GPT.
pub fn write_gpt(fd: i32, ss: u64, total: u64, parts: &[Part], disk_guid: [u8; 16]) -> Result<(), String> {
    let n_ent = 128u64;
    let ent_sectors = (n_ent * 128 + ss - 1) / ss;
    let last = total - 1;
    let first_usable = 2 + ent_sectors;
    let last_usable = last - 1 - ent_sectors;
    // entries
    let mut ents = vec![0u8; (ent_sectors * ss) as usize];
    for (i, p) in parts.iter().enumerate() {
        let e = &mut ents[i * 128..(i + 1) * 128];
        e[0..16].copy_from_slice(&guid_parse(p.type_guid));
        e[16..32].copy_from_slice(&p.guid);
        e[32..40].copy_from_slice(&p.start.to_le_bytes());
        e[40..48].copy_from_slice(&(p.start + p.sectors - 1).to_le_bytes());
        for (k, u) in p.name.encode_utf16().take(36).enumerate() { e[56 + k * 2..58 + k * 2].copy_from_slice(&u.to_le_bytes()); }
    }
    let ents_crc = crc32(&ents[..(n_ent * 128) as usize]);
    let hdr = |my: u64, alt: u64, ent_lba: u64| {
        let mut h = vec![0u8; ss as usize];
        h[0..8].copy_from_slice(b"EFI PART");
        h[8..12].copy_from_slice(&0x0001_0000u32.to_le_bytes());
        h[12..16].copy_from_slice(&92u32.to_le_bytes());
        h[24..32].copy_from_slice(&my.to_le_bytes());
        h[32..40].copy_from_slice(&alt.to_le_bytes());
        h[40..48].copy_from_slice(&first_usable.to_le_bytes());
        h[48..56].copy_from_slice(&last_usable.to_le_bytes());
        h[56..72].copy_from_slice(&disk_guid);
        h[72..80].copy_from_slice(&ent_lba.to_le_bytes());
        h[80..84].copy_from_slice(&(n_ent as u32).to_le_bytes());
        h[84..88].copy_from_slice(&128u32.to_le_bytes());
        h[88..92].copy_from_slice(&ents_crc.to_le_bytes());
        let c = crc32(&h[..92]);
        h[16..20].copy_from_slice(&c.to_le_bytes());
        h
    };
    let mut mbr = vec![0u8; ss as usize];
    let e = &mut mbr[446..462];
    e[1] = 0; e[2] = 2; e[3] = 0; e[4] = 0xEE; e[5] = 0xFF; e[6] = 0xFF; e[7] = 0xFF;
    e[8..12].copy_from_slice(&1u32.to_le_bytes());
    e[12..16].copy_from_slice(&((total - 1).min(0xFFFF_FFFF) as u32).to_le_bytes());
    mbr[510] = 0x55; mbr[511] = 0xAA;
    // wipe the old backup GPT area first, then write everything
    pwrite(fd, 0, &mbr)?;
    pwrite(fd, ss, &hdr(1, last, 2))?;
    pwrite(fd, 2 * ss, &ents)?;
    pwrite(fd, (last - ent_sectors) * ss, &ents)?;
    pwrite(fd, last * ss, &hdr(last, 1, last - ent_sectors))?;
    Ok(())
}

// ------------------------------------------------------------------ FAT32

pub enum FatNode {
    Dir(Vec<(String, FatNode)>),
    File(Vec<u8>),
    /// a file of this system and its size, copied when the tree is written
    Copy(String, u32),
}

impl FatNode {
    pub fn dir() -> FatNode { FatNode::Dir(Vec::new()) }
    /// Insert a file at a slash separated path, creating directories.
    pub fn add(&mut self, path: &str, data: Vec<u8>) { self.put(path, FatNode::File(data)); }
    /// The same for a file that stays where it is until the tree is written.
    pub fn add_copy(&mut self, path: &str, from: &str) -> Result<(), String> {
        let size = sys::stat(from).map_err(|e| alloc::format!("{}: {}", from, sys::strerror(e)))?.size;
        let size = u32::try_from(size).map_err(|_| alloc::format!("{}: too large for a FAT file system", from))?;
        self.put(path, FatNode::Copy(String::from(from), size));
        Ok(())
    }
    /// Every file with its path.
    pub fn files(&self) -> Vec<(String, &FatNode)> {
        let mut out = Vec::new();
        let mut todo = vec![(String::new(), self)];
        while let Some((p, n)) = todo.pop() {
            match n { FatNode::Dir(v) => todo.extend(v.iter().map(|(k, c)| (alloc::format!("{}/{}", p, k), c))), f => out.push((p, f)) }
        }
        out
    }
    fn put(&mut self, path: &str, node: FatNode) {
        let comps: Vec<&str> = path.split('/').filter(|c| !c.is_empty()).collect();
        let mut cur = self;
        for (i, c) in comps.iter().enumerate() {
            let last = i + 1 == comps.len();
            let FatNode::Dir(v) = cur else { return };
            let pos = match v.iter().position(|(n, _)| n.eq_ignore_ascii_case(c)) {
                Some(p) => p,
                None => { v.push((String::from(*c), if last { FatNode::File(Vec::new()) } else { FatNode::dir() })); v.len() - 1 }
            };
            if last { v[pos].1 = node; return; }
            cur = &mut v[pos].1;
        }
    }
}

struct Fat { ss: u64, spc: u64, fat: Vec<u32>, next: u32, writes: Vec<(u32, FatNode)>, date: u16, time: u16 }

impl Fat {
    fn csize(&self) -> usize { (self.ss * self.spc) as usize }
    fn alloc(&mut self, bytes: usize) -> u32 {
        let n = ((bytes + self.csize() - 1) / self.csize()).max(1) as u32;
        let first = self.next;
        for i in 0..n {
            let c = first + i;
            // past the end: write_fat32 reports "files do not fit" after the layout
            if let Some(e) = self.fat.get_mut(c as usize) { *e = if i + 1 == n { 0x0FFF_FFFF } else { c + 1 }; }
        }
        self.next += n;
        first
    }
}

fn short_name(name: &str, idx: usize) -> [u8; 11] {
    let mut s = [b' '; 11];
    let up: String = name.chars().map(|c| c.to_ascii_uppercase()).collect();
    let (base, ext) = match up.rfind('.') { Some(p) if p > 0 => (&up[..p], &up[p + 1..]), _ => (&up[..], "") };
    let clean = |x: &str| -> Vec<u8> { x.bytes().filter(|b| b.is_ascii_alphanumeric() || b"_-~".contains(b)).collect() };
    let b = clean(base); let e = clean(ext);
    let fits = b.len() <= 8 && e.len() <= 3 && b.len() == base.len() && e.len() == ext.len();
    if fits {
        s[..b.len()].copy_from_slice(&b);
    } else {
        let tail = alloc::format!("~{}", idx + 1);
        let keep = (8 - tail.len()).min(b.len());
        s[..keep].copy_from_slice(&b[..keep]);
        s[keep..keep + tail.len()].copy_from_slice(tail.as_bytes());
    }
    let ek = e.len().min(3);
    s[8..8 + ek].copy_from_slice(&e[..ek]);
    s
}

fn lfn_sum(s: &[u8; 11]) -> u8 { let mut c: u8 = 0; for &b in s { c = (c >> 1 | c << 7).wrapping_add(b); } c }

fn dirent(out: &mut Vec<u8>, sn: &[u8; 11], attr: u8, cl: u32, size: u32, date: u16, time: u16) {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(sn);
    e[11] = attr;
    e[14..16].copy_from_slice(&time.to_le_bytes()); e[16..18].copy_from_slice(&date.to_le_bytes());
    e[18..20].copy_from_slice(&date.to_le_bytes());
    e[20..22].copy_from_slice(&((cl >> 16) as u16).to_le_bytes());
    e[22..24].copy_from_slice(&time.to_le_bytes()); e[24..26].copy_from_slice(&date.to_le_bytes());
    e[26..28].copy_from_slice(&(cl as u16).to_le_bytes());
    e[28..32].copy_from_slice(&size.to_le_bytes());
    out.extend_from_slice(&e);
}

fn lfn(out: &mut Vec<u8>, name: &str, sn: &[u8; 11]) {
    let u: Vec<u16> = name.encode_utf16().collect();
    let n = (u.len() + 12) / 13;
    let sum = lfn_sum(sn);
    for k in (0..n).rev() {
        let mut e = [0xFFu8; 32];
        e[0] = (k + 1) as u8 | if k + 1 == n { 0x40 } else { 0 };
        e[11] = 0x0F; e[12] = 0; e[13] = sum; e[26] = 0; e[27] = 0;
        let offs = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
        for (j, &o) in offs.iter().enumerate() {
            let i = k * 13 + j;
            let v: u16 = if i < u.len() { u[i] } else if i == u.len() { 0 } else { 0xFFFF };
            e[o..o + 2].copy_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&e);
    }
}

/// Lay out a directory: returns its first cluster.
fn layout(f: &mut Fat, items: &mut Vec<(String, FatNode)>, me: u32, parent: u32) -> u32 {
    // size of the directory: '.', '..', and per entry LFN + short
    let mut bytes = if me == 2 { 0 } else { 64 };
    for (n, _) in items.iter() { bytes += 32 * (1 + (n.encode_utf16().count() + 12) / 13); }
    let dir_cl = if me == 0 { f.alloc(bytes + 32) } else { me };
    let mut out = Vec::new();
    if dir_cl != 2 {
        let mut dot = [b' '; 11]; dot[0] = b'.';
        dirent(&mut out, &dot, 0x10, dir_cl, 0, f.date, f.time);
        let mut dd = [b' '; 11]; dd[0] = b'.'; dd[1] = b'.';
        dirent(&mut out, &dd, 0x10, if parent == 2 { 0 } else { parent }, 0, f.date, f.time);
    }
    let mut used: Vec<[u8; 11]> = Vec::new();
    for (i, (name, node)) in items.iter_mut().enumerate() {
        let mut sn = short_name(name, i);
        let mut k = i;
        while used.contains(&sn) { k += 1; sn = short_name(&alloc::format!("{}x", name), k); }
        used.push(sn);
        lfn(&mut out, name, &sn);
        match node {
            FatNode::Dir(v) => {
                let c = layout(f, v, 0, dir_cl);
                dirent(&mut out, &sn, 0x10, c, 0, f.date, f.time);
            }
            FatNode::File(d) => {
                let len = d.len();
                let c = if len == 0 { 0 } else { f.alloc(len) };
                if c != 0 { f.writes.push((c, FatNode::File(core::mem::take(d)))); }
                dirent(&mut out, &sn, 0x20, c, len as u32, f.date, f.time);
            }
            FatNode::Copy(from, len) => {
                let c = if *len == 0 { 0 } else { f.alloc(*len as usize) };
                if c != 0 { f.writes.push((c, FatNode::Copy(core::mem::take(from), *len))); }
                dirent(&mut out, &sn, 0x20, c, *len, f.date, f.time);
            }
        }
    }
    let cs = f.csize();
    let mut have = 1usize; let mut tail = dir_cl;
    while f.fat[tail as usize] != 0x0FFF_FFFF { tail = f.fat[tail as usize]; have += 1; }
    let want = (out.len() + 32 + cs - 1) / cs; // room for an end marker
    if want > have { let extra = f.alloc((want - have) * cs); f.fat[tail as usize] = extra; have = want; }
    out.resize(have * cs, 0);
    f.writes.push((dir_cl, FatNode::File(out)));
    dir_cl
}

/// Format the partition at byte offset `part_off` (sectors of `ss`) as FAT32 and write the tree.
/// The boot sector goes last, after a flush: until every file is there, no
/// firmware takes the partition for something to boot from.
pub fn write_fat32(fd: i32, part_off: u64, part_lba: u64, sectors: u64, ss: u64, label: &str, mut root: FatNode, now: u64) -> Result<(), String> {
    // clusters as everywhere: small ones on a small partition (FAT32 needs
    // 65525 of them), large ones where the table would get long
    let bytes = sectors * ss;
    let cluster = match bytes >> 20 { 0..=259 => 512, 260..=8191 => 4096, 8192..=16383 => 8192, 16384..=32767 => 16384, _ => 32768 };
    let spc = (cluster / ss).max(1);
    let reserved: u64 = 32;
    if sectors < 65600 * spc || bytes > 2 << 40 { return Err(String::from("FAT32 needs 33 MiB at least, and holds 2 TiB at the most")); }
    let mut fatsz: u64 = 1;
    let mut clusters = 0;
    for _ in 0..8 {
        clusters = (sectors - reserved - 2 * fatsz) / spc;
        fatsz = ((clusters + 2) * 4 + ss - 1) / ss;
    }
    if clusters < 65525 { return Err(String::from("ESP too small for FAT32")); }
    // DOS date/time
    let days = now / 86400;
    let (y, m, d) = civil(days as i64);
    let date = (((y - 1980).max(0) as u16) << 9) | ((m as u16) << 5) | d as u16;
    let secs = now % 86400;
    let time = (((secs / 3600) as u16) << 11) | ((((secs / 60) % 60) as u16) << 5) | ((secs % 60) / 2) as u16;
    let mut f = Fat { ss, spc, fat: vec![0u32; (clusters + 2) as usize], next: 3, writes: Vec::new(), date, time };
    f.fat[0] = 0x0FFF_FFF8; f.fat[1] = 0x0FFF_FFFF; f.fat[2] = 0x0FFF_FFFF;
    let FatNode::Dir(ref mut items) = root else { return Err(String::from("root must be a directory")) };
    layout(&mut f, items, 2, 2);
    if f.next as u64 >= clusters + 2 { return Err(String::from("files do not fit in the ESP")); }
    let data_start = reserved + 2 * fatsz;
    // boot sector
    let mut bs = vec![0u8; ss as usize];
    bs[0] = 0xEB; bs[1] = 0x58; bs[2] = 0x90;
    bs[3..11].copy_from_slice(b"FREETNU ");
    bs[11..13].copy_from_slice(&(ss as u16).to_le_bytes());
    bs[13] = spc as u8;
    bs[14..16].copy_from_slice(&(reserved as u16).to_le_bytes());
    bs[16] = 2;
    bs[21] = 0xF8;
    bs[24..26].copy_from_slice(&63u16.to_le_bytes());
    bs[26..28].copy_from_slice(&255u16.to_le_bytes());
    bs[28..32].copy_from_slice(&(part_lba as u32).to_le_bytes());
    bs[32..36].copy_from_slice(&(sectors as u32).to_le_bytes());
    bs[36..40].copy_from_slice(&(fatsz as u32).to_le_bytes());
    bs[44..48].copy_from_slice(&2u32.to_le_bytes());
    bs[48..50].copy_from_slice(&1u16.to_le_bytes());
    bs[50..52].copy_from_slice(&6u16.to_le_bytes());
    bs[64] = 0x80; bs[66] = 0x29;
    bs[67..71].copy_from_slice(&(now as u32 ^ 0x5EED_F00D).to_le_bytes());
    let mut lab = [b' '; 11];
    for (i, b) in label.bytes().take(11).enumerate() { lab[i] = b.to_ascii_uppercase(); }
    bs[71..82].copy_from_slice(&lab);
    bs[82..90].copy_from_slice(b"FAT32   ");
    bs[510] = 0x55; bs[511] = 0xAA;
    let mut fsi = vec![0u8; ss as usize];
    fsi[0..4].copy_from_slice(&0x4161_5252u32.to_le_bytes());
    fsi[484..488].copy_from_slice(&0x6141_7272u32.to_le_bytes());
    fsi[488..492].copy_from_slice(&((clusters + 2 - f.next as u64) as u32).to_le_bytes());
    fsi[492..496].copy_from_slice(&f.next.to_le_bytes());
    fsi[508..512].copy_from_slice(&0xAA55_0000u32.to_le_bytes());
    let mut res = vec![0u8; (reserved * ss) as usize];
    res[..ss as usize].copy_from_slice(&bs);
    res[ss as usize..2 * ss as usize].copy_from_slice(&fsi);
    res[(6 * ss) as usize..(7 * ss) as usize].copy_from_slice(&bs);
    res[(7 * ss) as usize..(8 * ss) as usize].copy_from_slice(&fsi);
    let mut fatb = vec![0u8; (fatsz * ss) as usize];
    for (i, v) in f.fat.iter().enumerate() { fatb[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes()); }
    pwrite(fd, part_off + reserved * ss, &fatb)?;
    pwrite(fd, part_off + (reserved + fatsz) * ss, &fatb)?;
    let cs = f.csize() as u64;
    let at = |c: u32| part_off + (data_start + (c as u64 - 2) * spc) * ss;
    for (c, node) in f.writes.iter() {
        let (src, len) = match node { FatNode::Copy(from, len) => (Some(crate::fs::File::open(from).map_err(|e| alloc::format!("{}: {}", from, sys::strerror(e)))?), *len as usize), FatNode::File(d) => (None, d.len()), FatNode::Dir(_) => continue };
        let mut off = 0usize;
        for (start, run) in runs(&f.fat, *c) {
            // whole clusters of one run, at most PIECE at a time
            let mut k = 0u64;
            while k < run as u64 && off < len {
                let n = (((run as u64 - k) * cs) as usize).min(PIECE).min(len - off);
                let mut chunk = match (&src, node) {
                    (Some(s), _) => pread(s.fd, off as u64, n)?,
                    (None, FatNode::File(d)) => d[off..off + n].to_vec(),
                    _ => return Err(String::from("no data")),
                };
                chunk.resize(chunk.len().div_ceil(ss as usize) * ss as usize, 0);
                pwrite(fd, at(start) + k * cs, &chunk)?;
                off += n;
                k += (n as u64).div_ceil(cs);
            }
        }
    }
    flush(fd)?;
    pwrite(fd, part_off, &res)?;
    flush(fd)
}

/// Everything written so far is on the medium.
pub fn flush(fd: i32) -> Result<(), String> {
    let r = sys::ioctl(fd, 0x1261, 0); // BLKFLSBUF
    if r < 0 { Err(alloc::format!("flushing the disk failed ({})", sys::strerror(r))) } else { Ok(()) }
}

/// The clusters of a chain as (first, count) runs.
fn runs(fat: &[u32], first: u32) -> Vec<(u32, u32)> {
    let mut v: Vec<(u32, u32)> = Vec::new();
    let (mut c, mut seen) = (first, 0usize);
    while (2..0x0FFF_FFF8).contains(&c) && (c as usize) < fat.len() && seen < fat.len() {
        match v.last_mut() { Some((s, n)) if *s + *n == c => *n += 1, _ => v.push((c, 1)) }
        c = fat[c as usize];
        seen += 1;
    }
    v
}

fn civil(z: i64) -> (i64, u32, u32) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = (z - era * 146097) as u64;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe as i64 + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

// ------------------------------------------------------------------ readers (tnu-update)

pub fn pread(fd: i32, off: u64, len: usize) -> Result<Vec<u8>, String> {
    if sys::lseek(fd, off as i64, 0) < 0 { return Err(String::from("seek failed")); }
    let mut buf = vec![0u8; len];
    let mut done = 0;
    while done < len {
        let n = sys::read(fd, &mut buf[done..]);
        if n <= 0 { return Err(alloc::format!("read failed at {} ({})", off + done as u64, sys::strerror(n))); }
        done += n as usize;
    }
    Ok(buf)
}

/// The entries of a GPT: (name, first LBA, sector count, GUID).
pub fn gpt_partitions(fd: i32, ss: u64) -> Result<Vec<(String, u64, u64, String)>, String> {
    let h = pread(fd, ss, ss as usize)?;
    if &h[0..8] != b"EFI PART" { return Err(String::from("no GPT on this disk")); }
    let rd = |o: usize| u64::from_le_bytes(h[o..o + 8].try_into().unwrap());
    let ent_lba = rd(72);
    let n = u32::from_le_bytes(h[80..84].try_into().unwrap()) as usize;
    let esz = u32::from_le_bytes(h[84..88].try_into().unwrap()) as usize;
    if esz < 128 || n > 1024 { return Err(String::from("unsupported GPT layout")); }
    let ents = pread(fd, ent_lba * ss, ((n * esz) as u64).div_ceil(ss) as usize * ss as usize)?;
    let mut v = Vec::new();
    for i in 0..n {
        let e = &ents[i * esz..(i + 1) * esz];
        if e[0..16].iter().all(|&b| b == 0) { continue; }
        let first = u64::from_le_bytes(e[32..40].try_into().unwrap());
        let last = u64::from_le_bytes(e[40..48].try_into().unwrap());
        let name: Vec<u16> = e[56..128].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&u| u != 0).collect();
        v.push((String::from_utf16_lossy(&name), first, last + 1 - first, guid_fmt(e[16..32].try_into().unwrap())));
    }
    Ok(v)
}

/// Do both copies of the partition table say exactly this?
pub fn verify_gpt(fd: i32, ss: u64, total: u64, parts: &[Part]) -> Result<(), String> {
    let mbr = pread(fd, 0, ss as usize)?;
    if mbr[510] != 0x55 || mbr[511] != 0xAA || mbr[450] != 0xEE { return Err(String::from("no protective MBR")); }
    for (what, lba) in [("primary", 1), ("backup", total - 1)] {
        let bad = |why: &str| Err(alloc::format!("{} partition table: {}", what, why));
        let mut h = pread(fd, lba * ss, ss as usize)?;
        if &h[..8] != b"EFI PART" { return bad("missing"); }
        let u32at = |h: &[u8], o: usize| u32::from_le_bytes(h[o..o + 4].try_into().unwrap());
        let u64at = |h: &[u8], o: usize| u64::from_le_bytes(h[o..o + 8].try_into().unwrap());
        let crc = u32at(&h, 16);
        h[16..20].fill(0);
        if crc32(&h[..92]) != crc { return bad("wrong checksum"); }
        if u64at(&h, 24) != lba { return bad("at the wrong place"); }
        let (n, esz) = (u32at(&h, 80) as usize, u32at(&h, 84) as usize);
        if esz != 128 || n != 128 { return bad("unexpected layout"); }
        let ents = pread(fd, u64at(&h, 72) * ss, n * esz)?;
        if crc32(&ents) != u32at(&h, 88) { return bad("wrong checksum of the entries"); }
        for (i, e) in ents.chunks(esz).enumerate() {
            let same = match parts.get(i) {
                Some(p) => e[..16] == guid_parse(p.type_guid) && e[16..32] == p.guid && u64at(e, 32) == p.start && u64at(e, 40) == p.start + p.sectors - 1,
                None => e[..16].iter().all(|&b| b == 0),
            };
            if !same { return bad(&alloc::format!("entry {} is not what was written", i + 1)); }
        }
    }
    Ok(())
}

/// An existing FAT32 file system, read only.
struct FatFs { fd: i32, off: u64, ss: u64, spc: u64, data: u64, fat: Vec<u32>, root: u32 }
struct FatEntry { name: String, dir: bool, cluster: u32, size: usize }

impl FatFs {
    fn open(fd: i32, off: u64) -> Result<FatFs, String> {
        let bs = pread(fd, off, 512)?;
        if &bs[82..87] != b"FAT32" || bs[510] != 0x55 || bs[511] != 0xAA { return Err(String::from("not a FAT32 file system")); }
        let ss = u16::from_le_bytes([bs[11], bs[12]]) as u64;
        let spc = bs[13] as u64;
        let reserved = u16::from_le_bytes([bs[14], bs[15]]) as u64;
        let nfats = bs[16] as u64;
        let fatsz = u32::from_le_bytes(bs[36..40].try_into().unwrap()) as u64;
        if ss == 0 || spc == 0 { return Err(String::from("bad FAT32 boot sector")); }
        let fatb = pread(fd, off + reserved * ss, (fatsz * ss) as usize)?;
        let fat = fatb.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]]) & 0x0FFF_FFFF).collect();
        Ok(FatFs { fd, off, ss, spc, data: reserved + nfats * fatsz, fat, root: u32::from_le_bytes(bs[44..48].try_into().unwrap()) })
    }

    /// Hand the first `limit` bytes of a chain to `sink`, piece by piece.
    fn each(&self, first: u32, limit: usize, sink: &mut dyn FnMut(&[u8]) -> Result<(), String>) -> Result<(), String> {
        let cs = (self.ss * self.spc) as usize;
        let mut left = limit;
        for (start, n) in runs(&self.fat, first) {
            let mut len = n as usize * cs;
            let mut at = self.off + (self.data + (start as u64 - 2) * self.spc) * self.ss;
            while len > 0 && left > 0 {
                let k = len.min(PIECE).min(left.min(len).div_ceil(cs) * cs);
                let d = pread(self.fd, at, k)?;
                sink(&d[..k.min(left)])?;
                left -= k.min(left);
                len -= k;
                at += k as u64;
            }
        }
        if limit != usize::MAX && left > 0 { return Err(String::from("truncated file")); }
        Ok(())
    }

    fn bytes(&self, first: u32, limit: usize) -> Result<Vec<u8>, String> {
        let mut v = Vec::new();
        self.each(first, limit, &mut |d| { v.extend_from_slice(d); Ok(()) })?;
        Ok(v)
    }

    fn dir(&self, first: u32) -> Result<Vec<FatEntry>, String> {
        let mut items = Vec::new();
        let mut lfn: Vec<(u8, Vec<u16>)> = Vec::new();
        for e in self.bytes(first, usize::MAX)?.chunks(32) {
            if e.len() < 32 || e[0] == 0 { break; }
            if e[0] == 0xE5 { lfn.clear(); continue; }
            if e[11] == 0x0F {
                let offs = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
                lfn.push((e[0] & 0x1F, offs.iter().map(|&o| u16::from_le_bytes([e[o], e[o + 1]])).collect()));
                continue;
            }
            if e[11] & 0x08 != 0 || e[0] == b'.' { lfn.clear(); continue; }
            let name = if !lfn.is_empty() {
                lfn.sort_by_key(|(k, _)| *k);
                let u: Vec<u16> = lfn.iter().flat_map(|(_, v)| v.iter().copied()).take_while(|&c| c != 0 && c != 0xFFFF).collect();
                String::from_utf16_lossy(&u)
            } else {
                let base = core::str::from_utf8(&e[0..8]).unwrap_or("").trim_end().to_ascii_lowercase();
                let ext = core::str::from_utf8(&e[8..11]).unwrap_or("").trim_end().to_ascii_lowercase();
                if ext.is_empty() { base } else { alloc::format!("{}.{}", base, ext) }
            };
            lfn.clear();
            items.push(FatEntry { name, dir: e[11] & 0x10 != 0,
                cluster: ((u16::from_le_bytes([e[20], e[21]]) as u32) << 16) | u16::from_le_bytes([e[26], e[27]]) as u32,
                size: u32::from_le_bytes([e[28], e[29], e[30], e[31]]) as usize });
        }
        Ok(items)
    }

    fn tree(&self, dir: u32, depth: usize) -> Result<FatNode, String> {
        if depth > 16 { return Err(String::from("directory tree too deep")); }
        let mut items = Vec::new();
        for e in self.dir(dir)? {
            let node = if e.dir { self.tree(e.cluster, depth + 1)? }
                else if e.size == 0 { FatNode::File(Vec::new()) }
                else { FatNode::File(self.bytes(e.cluster, e.size).map_err(|x| alloc::format!("{}: {}", e.name, x))?) };
            items.push((e.name, node));
        }
        Ok(FatNode::Dir(items))
    }
}

/// Read a whole FAT32 file system (small, like an ESP) into a tree, so it
/// can be changed and written back with `write_fat32`.
pub fn read_fat32(fd: i32, part_off: u64) -> Result<FatNode, String> {
    let f = FatFs::open(fd, part_off)?;
    f.tree(f.root, 0)
}

/// Is there a file with this path?
pub fn has_file(fd: i32, part_off: u64, path: &str) -> bool {
    let Ok(f) = FatFs::open(fd, part_off) else { return false };
    let (mut dir, mut file) = (f.root, false);
    for c in path.split('/').filter(|c| !c.is_empty()) {
        let Some(e) = f.dir(dir).ok().and_then(|l| l.into_iter().find(|e| e.name.eq_ignore_ascii_case(c))) else { return false };
        dir = e.cluster; file = !e.dir;
    }
    file
}

/// Is every file of `tree` in the file system at `part_off`, byte for byte?
pub fn verify_fat32(fd: i32, part_off: u64, tree: &FatNode) -> Result<(), String> {
    let f = FatFs::open(fd, part_off)?;
    for (path, node) in tree.files() {
        let bad = |why: &str| alloc::format!("{}: {}", path, why);
        let mut dir = f.root;
        let mut hit = None;
        for c in path.split('/').filter(|c| !c.is_empty()) {
            let e = f.dir(dir)?.into_iter().find(|e| e.name.eq_ignore_ascii_case(c)).ok_or_else(|| bad("missing"))?;
            dir = e.cluster;
            hit = Some(e);
        }
        let Some(e) = hit.filter(|e| !e.dir) else { return Err(bad("not a file")) };
        let (src, len) = match node {
            FatNode::Copy(from, len) => (Some(crate::fs::File::open(from).map_err(|x| alloc::format!("{}: {}", from, sys::strerror(x)))?), *len as usize),
            FatNode::File(d) => (None, d.len()),
            FatNode::Dir(_) => continue,
        };
        if e.size != len { return Err(bad("wrong size")); }
        if len == 0 { continue; }
        let mut off = 0usize;
        f.each(e.cluster, len, &mut |d| {
            let same = match (&src, node) { (Some(s), _) => pread(s.fd, off as u64, d.len())? == d, (None, FatNode::File(x)) => &x[off..off + d.len()] == d, _ => false };
            off += d.len();
            if same { Ok(()) } else { Err(String::from("differs from the original")) }
        }).map_err(|x| bad(&x))?;
    }
    Ok(())
}

impl FatNode {
    /// Look up a file by slash separated path (case-insensitive, like FAT).
    pub fn get(&self, path: &str) -> Option<&Vec<u8>> {
        let mut cur = self;
        for c in path.split('/').filter(|c| !c.is_empty()) {
            let FatNode::Dir(v) = cur else { return None };
            cur = &v.iter().find(|(n, _)| n.eq_ignore_ascii_case(c))?.1;
        }
        match cur { FatNode::File(d) => Some(d), _ => None }
    }
}
