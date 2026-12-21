//! ustar initramfs loader: unpacks the boot module into the root VFS.
use super::vfs::{self, Kind};
use alloc::string::String;
use alloc::vec::Vec;

fn octal(f: &[u8]) -> u64 {
    let mut v = 0u64;
    for &c in f {
        if c == 0 || c == b' ' { if v > 0 { break; } else { continue; } }
        if !(b'0'..=b'7').contains(&c) { break; }
        v = v * 8 + (c - b'0') as u64;
    }
    v
}

fn cstr(f: &[u8]) -> &str {
    let n = f.iter().position(|&c| c == 0).unwrap_or(f.len());
    core::str::from_utf8(&f[..n]).unwrap_or("")
}

pub struct Stats { pub files: usize, pub dirs: usize, pub links: usize, pub bytes: u64 }

/// `image_base`: Some(offset of `data` inside the boot module recorded in
/// persist::BOOT_FILES[1]) to reference file data there instead of copying
/// it; None for a temporary buffer.
pub fn load(data: &[u8], image_base: Option<u64>) -> Stats {
    let mut st = Stats { files: 0, dirs: 0, links: 0, bytes: 0 };
    let mut off = 0usize;
    let mut long_name: Option<String> = None;
    let mut long_link: Option<String> = None;
    while off + 512 <= data.len() {
        let h = &data[off..off + 512];
        if h.iter().all(|&b| b == 0) { break; }
        let size = octal(&h[124..136]) as usize;
        let typ = h[156];
        let mode = octal(&h[100..108]) as u32 & 0o7777;
        let uid = octal(&h[108..116]) as u32;
        let gid = octal(&h[116..124]) as u32;
        let mut name = String::new();
        if &h[257..262] == b"ustar" {
            let prefix = cstr(&h[345..500]);
            if !prefix.is_empty() { name.push_str(prefix); name.push('/'); }
        }
        name.push_str(cstr(&h[0..100]));
        if let Some(l) = long_name.take() { name = l; }
        let body = &data[(off + 512).min(data.len())..(off + 512 + size).min(data.len())];
        let path = vfs::normalize("/", &name);
        match typ {
            b'L' => { long_name = Some(String::from(cstr(body))); }
            b'K' => { long_link = Some(String::from(cstr(body))); }
            b'0' | 0 | b'7' => {
                if let Some(pos) = path.rfind('/') { let _ = vfs::mkdir_p(&path[..pos.max(1)], 0o755, 0, 0); }
                let _ = vfs::unlink(&path, false);
                // the data stays in the boot image until the file is opened
                let lazy = image_base.is_some() && size > 0 && body.len() == size;
                let kind = Kind::File(if lazy { Vec::new() } else { Vec::from(body) });
                if let Ok(n) = vfs::create(&path, kind, mode, uid, gid) {
                    if lazy {
                        let mut g = n.inner.lock();
                        g.loaded = false;
                        g.disk_size = size as u64;
                        g.img = (body.as_ptr() as u64 - data.as_ptr() as u64) + image_base.unwrap_or(0) + 1;
                    }
                    st.files += 1; st.bytes += size as u64;
                }
            }
            b'5' => {
                if path != "/" {
                    match vfs::lookup(&path, true) {
                        Ok(n) => { let mut g = n.inner.lock(); g.mode = mode; g.uid = uid; g.gid = gid; }
                        Err(_) => { let _ = vfs::mkdir_p(&path, mode, uid, gid); }
                    }
                    st.dirs += 1;
                }
            }
            b'1' => {
                let target = vfs::normalize("/", &long_link.take().unwrap_or_else(|| String::from(cstr(&h[157..257]))));
                if let Ok(node) = vfs::lookup(&target, false) {
                    if vfs::link(&path, node).is_ok() { st.links += 1; }
                }
            }
            b'2' => {
                let target = long_link.take().unwrap_or_else(|| String::from(cstr(&h[157..257])));
                if vfs::create(&path, Kind::Symlink(target), 0o777, uid, gid).is_ok() { st.links += 1; }
            }
            _ => {} // pax headers etc. are ignored
        }
        off += 512 + ((size + 511) & !511);
    }
    st
}
