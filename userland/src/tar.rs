//! Minimal ustar reader/writer (the container format of .tpkg packages).
use crate::inflate::Source;
use alloc::string::String;
use alloc::vec::Vec;

pub struct Entry { pub path: String, pub mode: u32, pub kind: u8, pub data: Vec<u8>, pub link: String, pub uid: u32, pub gid: u32, pub mtime: u64, /** security.capability */ pub caps: Vec<u8> }

fn octal(f: &[u8]) -> u64 {
    if !f.is_empty() && f[0] & 0x80 != 0 { // GNU base-256
        let mut v: u64 = (f[0] & 0x7f) as u64; for &c in &f[1..] { v = (v << 8) | c as u64; } return v;
    }
    let mut v = 0; for &c in f { if (b'0'..=b'7').contains(&c) { v = v * 8 + (c - b'0') as u64 } else if c == 0 { break; } } v
}
fn cstr(f: &[u8]) -> String { let n = f.iter().position(|&c| c == 0).unwrap_or(f.len()); String::from_utf8_lossy(&f[..n]).into_owned() }

fn pax(body: &[u8], path: &mut Option<String>, link: &mut Option<String>, caps: &mut Vec<u8>) {
    let mut i = 0;
    while i < body.len() {
        let Some(sp) = body[i..].iter().position(|&c| c == b' ') else { break };
        let len: usize = core::str::from_utf8(&body[i..i + sp]).ok().and_then(|x| x.parse().ok()).unwrap_or(0);
        if len == 0 || i + len > body.len() { break; }
        let rec = &body[i + sp + 1..i + len - 1];
        if let Some(eq) = rec.iter().position(|&c| c == b'=') {
            let (k, v) = (&rec[..eq], String::from_utf8_lossy(&rec[eq + 1..]).into_owned());
            if k == b"SCHILY.xattr.security.capability" { *caps = rec[eq + 1..].to_vec(); }
            if k == b"path" { *path = Some(v); } else if k == b"linkpath" { *link = Some(v); }
        }
        i += len;
    }
}

/// An archive that is read from its start to its end, without keeping it.
pub struct Stream<'a> { src: &'a mut dyn Source, /** of the body that comes next */ left: u64, pad: u64, over: bool }
impl<'a> Stream<'a> {
    pub fn new(src: &'a mut dyn Source) -> Stream<'a> { Stream { src, left: 0, pad: 0, over: false } }
    fn all(&mut self, b: &mut [u8]) -> Result<usize, &'static str> { let mut n = 0; while n < b.len() { let k = self.src.read(&mut b[n..])?; if k == 0 { break; } n += k; } Ok(n) }
    /// A piece of the body of the entry that `next` gave; 0: that was all.
    pub fn body(&mut self, b: &mut [u8]) -> Result<usize, &'static str> { let n = (b.len() as u64).min(self.left) as usize; if n == 0 { return Ok(0); } let k = self.src.read(&mut b[..n])?; if k == 0 { return Err("the archive ends in the middle of a file"); } self.left -= k as u64; Ok(k) }
    /// All of it, for small files.
    pub fn whole(&mut self) -> Result<Vec<u8>, &'static str> { let mut v = Vec::new(); if v.try_reserve_exact(self.left as usize).is_err() { return Err("not enough memory"); } let mut b = alloc::vec![0u8; self.left.min(1 << 16) as usize]; loop { let n = self.body(&mut b)?; if n == 0 { return Ok(v); } v.extend_from_slice(&b[..n]); } }
    /// The next entry, without its data; what was not read of the last one is
    /// passed over.
    pub fn next(&mut self) -> Result<Option<(Entry, u64)>, &'static str> {
        let (mut long_name, mut long_link): (Option<String>, Option<String>) = (None, None);
        let mut caps = Vec::new(); let mut skip = alloc::vec::Vec::new();
        loop {
            if self.over { return Ok(None); }
            while self.left + self.pad > 0 { if skip.is_empty() { skip = alloc::vec![0u8; 1 << 16]; } let n = (self.left + self.pad).min(skip.len() as u64) as usize; let k = self.src.read(&mut skip[..n])?; if k == 0 { if self.left > 0 { return Err("the archive ends in the middle of a file"); } break; } let l = self.left.min(k as u64); self.left -= l; self.pad -= (k as u64 - l).min(self.pad); }
            self.left = 0; self.pad = 0;
            let mut h = [0u8; 512];
            if self.all(&mut h)? < 512 || h.iter().all(|&b| b == 0) { self.over = true; return Ok(None); }
            let size = octal(&h[124..136]); self.left = size; self.pad = (512 - size % 512) % 512;
            let kind = if h[156] == 0 { b'0' } else { h[156] };
            if matches!(kind, b'L' | b'K' | b'x') { if size > 1 << 20 { return Err("damaged archive"); } let b = self.whole()?; match kind { b'L' => long_name = Some(cstr(&b)), b'K' => long_link = Some(cstr(&b)), _ => pax(&b, &mut long_name, &mut long_link, &mut caps) } continue; }
            if kind == b'g' { continue; }
            let path = match long_name.take() { Some(p) => p, None => {
                let mut p = String::new();
                if &h[257..262] == b"ustar" { let pre = cstr(&h[345..500]); if !pre.is_empty() { p.push_str(&pre); p.push('/'); } }
                p.push_str(&cstr(&h[0..100])); p
            } };
            let path = String::from(path.trim_start_matches("./"));
            let link = long_link.take().unwrap_or_else(|| cstr(&h[157..257]));
            let caps = core::mem::take(&mut caps);
            if path.is_empty() { continue; }
            return Ok(Some((Entry { caps, path, mode: octal(&h[100..108]) as u32, kind, data: Vec::new(), link, uid: octal(&h[108..116]) as u32, gid: octal(&h[116..124]) as u32, mtime: octal(&h[136..148]) }, size)));
        }
    }
}

/// Visit the entries of an archive in memory without collecting them.
pub fn each(mut data: &[u8], mut f: impl FnMut(Entry)) {
    let mut s = Stream::new(&mut data);
    while let Ok(Some((mut e, _))) = s.next() { let Ok(d) = s.whole() else { break }; e.data = d; f(e); }
}

pub fn read(data: &[u8]) -> Vec<Entry> { let mut v = Vec::new(); each(data, |e| v.push(e)); v }

fn field(h: &mut [u8], v: u64, width: usize) { let s = alloc::format!("{:0w$o}", v, w = width - 1); h[..width - 1].copy_from_slice(s.as_bytes()); }

pub fn write_entry(out: &mut Vec<u8>, path: &str, mode: u32, kind: u8, data: &[u8]) {
    let mut h = [0u8; 512];
    let pb = path.as_bytes();
    if pb.len() > 100 {
        let split = path[..pb.len().min(155)].rfind('/').unwrap_or(0);
        h[345..345 + split].copy_from_slice(&pb[..split]);
        let rest = &pb[split + 1..];
        h[..rest.len().min(100)].copy_from_slice(&rest[..rest.len().min(100)]);
    } else { h[..pb.len()].copy_from_slice(pb); }
    field(&mut h[100..108], mode as u64, 8);
    field(&mut h[108..116], 0, 8);
    field(&mut h[116..124], 0, 8);
    field(&mut h[124..136], data.len() as u64, 12);
    field(&mut h[136..148], crate::time::now(), 12);
    h[156] = kind;
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    for b in &mut h[148..156] { *b = b' '; }
    let sum: u32 = h.iter().map(|&b| b as u32).sum();
    let s = alloc::format!("{:06o}\0 ", sum);
    h[148..156].copy_from_slice(s.as_bytes());
    out.extend_from_slice(&h);
    out.extend_from_slice(data);
    while out.len() % 512 != 0 { out.push(0); }
}

pub fn finish(out: &mut Vec<u8>) { out.extend_from_slice(&[0u8; 1024]); }
