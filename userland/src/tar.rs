//! Minimal ustar reader/writer (the container format of .tpkg packages).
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

/// Visit entries without collecting them (large archives).
pub fn each(data: &[u8], mut f: impl FnMut(Entry)) {
    let mut off = 0;
    let (mut long_name, mut long_link): (Option<String>, Option<String>) = (None, None);
    let mut caps = Vec::new();
    while off + 512 <= data.len() {
        let h = &data[off..off + 512];
        if h.iter().all(|&b| b == 0) { break; }
        let size = octal(&h[124..136]) as usize;
        let body = &data[(off + 512).min(data.len())..(off + 512 + size).min(data.len())];
        let kind = if h[156] == 0 { b'0' } else { h[156] };
        off += 512 + ((size + 511) & !511);
        match kind {
            b'L' => { long_name = Some(cstr(body)); continue; }
            b'K' => { long_link = Some(cstr(body)); continue; }
            b'x' => { pax(body, &mut long_name, &mut long_link, &mut caps); continue; }
            b'g' => continue,
            _ => {}
        }
        let path = match long_name.take() { Some(p) => p, None => {
            let mut p = String::new();
            if &h[257..262] == b"ustar" { let pre = cstr(&h[345..500]); if !pre.is_empty() { p.push_str(&pre); p.push('/'); } }
            p.push_str(&cstr(&h[0..100])); p
        } };
        let path = String::from(path.trim_start_matches("./"));
        let link = long_link.take().unwrap_or_else(|| cstr(&h[157..257]));
        let caps = core::mem::take(&mut caps);
        if path.is_empty() { continue; }
        f(Entry { caps, path, mode: octal(&h[100..108]) as u32, kind, data: body.to_vec(), link, uid: octal(&h[108..116]) as u32, gid: octal(&h[116..124]) as u32, mtime: octal(&h[136..148]) });
    }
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
