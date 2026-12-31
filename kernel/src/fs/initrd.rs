//! ustar initramfs loader: unpacks the boot module into the root VFS.
use super::image::{self, Part};
use super::vfs::{self, Kind};
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};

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

/// Where the contents of the files are.
#[derive(Clone, Copy, PartialEq)]
pub enum Bodies {
    /// in the data given, which goes away afterwards
    Copy,
    /// there too, and fs::image has the same bytes: they stay until a file is opened
    Lazy,
    /// only in fs::image: the data given is the index, the tar file without
    /// the contents of its files (tools/pgzip.py)
    Index,
}

pub fn load(data: &[u8], bodies: Bodies) -> Stats {
    let mut st = Stats { files: 0, dirs: 0, links: 0, bytes: 0 };
    // where we are in `data`, and in the tar file
    let (mut off, mut at) = (0usize, 0u64);
    let whole = image::size();
    let mut long_name: Option<String> = None;
    let mut long_link: Option<String> = None;
    // (what is put into a directory changes its time: those at the end)
    let mut dirs: Vec<(alloc::sync::Arc<vfs::Node>, vfs::Times)> = Vec::new();
    while off + 512 <= data.len() {
        let h = &data[off..off + 512];
        if h.iter().all(|&b| b == 0) { break; }
        let size = octal(&h[124..136]) as usize;
        if size > 1 << 40 { crate::klog!("\x1b[31minitramfs: no tar header at {:#x}\x1b[0m", at); break; }
        let typ = h[156];
        let mode = octal(&h[100..108]) as u32 & 0o7777;
        let uid = octal(&h[108..116]) as u32;
        let gid = octal(&h[116..124]) as u32;
        let when = octal(&h[136..148]);
        let when = (when != 0).then(|| vfs::Times::secs(when));
        let mut name = String::new();
        if &h[257..262] == b"ustar" {
            let prefix = cstr(&h[345..500]);
            if !prefix.is_empty() { name.push_str(prefix); name.push('/'); }
        }
        name.push_str(cstr(&h[0..100]));
        if let Some(l) = long_name.take() { name = l; }
        let here = bodies != Bodies::Index || matches!(typ, b'L' | b'K');
        let body = if here { &data[(off + 512).min(data.len())..(off + 512 + size).min(data.len())] } else { &[] };
        let path = vfs::normalize("/", &name);
        match typ {
            b'L' => { long_name = Some(String::from(cstr(body))); }
            b'K' => { long_link = Some(String::from(cstr(body))); }
            b'0' | 0 | b'7' => {
                if let Some(pos) = path.rfind('/') { let _ = vfs::mkdir_p(&path[..pos.max(1)], 0o755, 0, 0); }
                let _ = vfs::unlink(&path, false);
                // the data stays in the boot image until the file is opened
                let lazy = bodies != Bodies::Copy && size > 0 && at + 512 + size as u64 <= whole;
                let kind = Kind::File(if lazy { Vec::new() } else { Vec::from(body) });
                if let Ok(n) = vfs::create(&path, kind, mode, uid, gid) {
                    if let Some(t) = when { n.inner.lock().t = t; }
                    if lazy {
                        let mut g = n.inner.lock();
                        g.loaded = false;
                        g.disk_size = size as u64;
                        g.img = at + 512 + 1;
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
                    if let Some(x) = when.and_then(|t| Some((vfs::lookup(&path, true).ok()?, t))) { dirs.push(x); }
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
                if let Ok(n) = vfs::create(&path, Kind::Symlink(target), 0o777, uid, gid) { if let Some(t) = when { n.inner.lock().t = t; } st.links += 1; }
            }
            _ => {} // pax headers etc. are ignored
        }
        let padded = (size + 511) & !511;
        off += 512 + if here { padded } else { 0 };
        at += 512 + padded as u64;
    }
    for (n, t) in dirs { n.inner.lock().t = t; }
    st
}

/// What a packed module turned out to be.
pub enum Unpacked {
    /// a buffer with the tar file (address, length)
    Whole(u64, u64),
    /// it stays packed: its members, the length of the tar file, and the index
    /// (address, length, pages)
    Packed(Vec<Part>, u64, (u64, u64, u64)),
}

/// A gzip-compressed initramfs (initrd.tar.gz renamed initrd.tar).
///
/// A gzip file may be a row of members (pigz, FreeTNU's own gzip): they unpack
/// to one image. Is there an index among them (tools/pgzip.py), then only that
/// is unpacked here, and fs::image reads the rest when it is needed.
///
/// Each member has the sum of what is in it. What the firmware has read badly is
/// read again from the stick by our own drivers (fs::medium).
pub fn gunzip(gz: &'static [u8]) -> Result<Unpacked, String> {
    // members that say how long they are give the size without unpacking; else
    // the trailer has it, if this is a single member
    let plain = matches!(member(gz), Some((_, None, _)));
    let mut known = walk(gz.len(), &mut |at, b| { b.copy_from_slice(&gz[at..at + b.len()]); true });
    if let (Err(at), false) = (&known, plain) {
        crate::klog!("\x1b[33minitramfs: the image is damaged in memory at {:#x} of {:#x}: looking for it on the stick or disc\x1b[0m", at, gz.len());
        known = walk(gz.len(), &mut |at, b| super::medium::surely(at as u64, b));
        if let Err(at) = known { return Err(super::medium::compare(gz, at)); }
    }
    if let Ok((parts, size, index, n)) = known {
        if !index.is_empty() {
            let (a, n) = together(gz, index, n)?;
            return Ok(Unpacked::Packed(parts, size, (a, n, pages(n))));
        }
        if parts.len() > 1 { let (a, n) = together(gz, parts, size)?; return Ok(Unpacked::Whole(a, n)); }
    }
    if !plain { return Err(String::from("not a gzip file")); }
    alone(gz).map_err(String::from)
}
/// A single member, or several that do not say how long they are.
fn alone(gz: &[u8]) -> Result<Unpacked, &'static str> {
    let mut size = u32::from_le_bytes(gz[gz.len() - 4..].try_into().unwrap()) as u64;
    for pass in 0..2 {
        let pages = pages(size);
        let base = crate::mm::paging::vmap_alloc(pages).ok_or("not enough memory to unpack the root image")?;
        let out = unsafe { core::slice::from_raw_parts_mut(base as *mut u8, (pages * 4096) as usize) };
        match unpack(gz, Some(out)) {
            Ok(n) if n == size => return Ok(Unpacked::Whole(base, n)),
            r => {
                crate::mm::paging::vmap_free(base, pages);
                if pass > 0 { return Err(r.err().unwrap_or("the unpacked size changed")); }
                size = unpack(gz, None)?;
            }
        }
    }
    Err("corrupt gzip data")
}

fn pages(size: u64) -> u64 { (size + 4095) / 4096 + 1 }

/// Header of a gzip member: its length, that of the whole member when the
/// extra field "TN" (contents) or "TI" (index) gives it, and which it is.
fn member(d: &[u8]) -> Option<(usize, Option<usize>, bool)> {
    if d.len() < 18 || d[0] != 0x1f || d[1] != 0x8b || d[2] != 8 { return None; }
    let flg = d[3];
    let (mut p, mut all, mut index) = (10usize, None, false);
    if flg & 4 != 0 {
        let e = d.get(12..12 + u16::from_le_bytes([d[10], d[11]]) as usize)?;
        if e.len() == 8 && (&e[..4] == b"TN\x04\0" || &e[..4] == b"TI\x04\0") { index = e[1] == b'I'; all = Some(u32::from_le_bytes([e[4], e[5], e[6], e[7]]) as usize); }
        p = 12 + e.len();
    }
    for bit in [8, 16] { if flg & bit != 0 { p += d.get(p..)?.iter().position(|b| *b == 0)? + 1; } }
    if flg & 2 != 0 { p += 2; }
    if p + 8 >= d.len() { return None; }
    Some((p, all, index))
}

/// The members of the contents and of the index, each with their length. The
/// file is `size` bytes long and read with `get`: a little for each member.
/// Err: where it goes wrong.
fn walk(size: usize, get: &mut dyn FnMut(usize, &mut [u8]) -> bool) -> Result<(Vec<Part>, u64, Vec<Part>, u64), usize> {
    // the end of one member (sum, length) and the beginning of the next
    const END: usize = 8;
    let mut b = [0u8; END + 512];
    let (mut at, mut sum, mut lists) = (0, [0usize; 2], [Vec::new(), Vec::new()]);
    if !get(0, &mut b[END..END + size.min(512)]) { return Err(0); }
    while at < size && b[END] != 0 {
        let (head, n, index) = member(&b[END..END + (size - at).min(512)]).ok_or(at)?;
        let n = n.filter(|n| *n >= head + 8 && *n <= size - at).ok_or(at)?;
        let (from, k) = (at + n - END, index as usize);
        b.fill(0);
        if !get(from, &mut b[..(size - from).min(END + 512)]) { return Err(from); }
        let word = |i: usize| u32::from_le_bytes([b[i], b[i + 1], b[i + 2], b[i + 3]]);
        let (crc, len) = (word(0), word(4) as usize);
        // (no deflate packs more than 1032 to 1)
        if len > n * 1032 { return Err(from); }
        lists[k].push(Part { data: at + head, end: from, to: sum[k], len, crc });
        sum[k] += len;
        at += n;
    }
    // a few zeros at the end are padding; more: the rest was never written
    if size.saturating_sub(at) > 65536 { return Err(at); }
    let [parts, index] = lists;
    Ok((parts, sum[0] as u64, index, sum[1] as u64))
}

/// What the processors share while they unpack the members side by side.
struct Shared { gz: *const u8, out: *mut u8, parts: *const Part, states: *mut miniz_oxide::inflate::core::DecompressorOxide, bad: *const AtomicBool }
static SHARED: AtomicU64 = AtomicU64::new(0);
static NEXT: AtomicUsize = AtomicUsize::new(0);
static PARTS: AtomicUsize = AtomicUsize::new(0);

fn unpack_parts(cpu: usize) {
    loop {
        let i = NEXT.fetch_add(1, Ordering::SeqCst);
        if i >= PARTS.load(Ordering::SeqCst) { return; }
        // these stay until every processor that got a number is done
        let s = unsafe { &*(SHARED.load(Ordering::SeqCst) as *const Shared) };
        let (p, st) = unsafe { (&*s.parts.add(i), &mut *s.states.add(cpu)) };
        let (from, to) = unsafe { (core::slice::from_raw_parts(s.gz.add(p.data), p.end - p.data), core::slice::from_raw_parts_mut(s.out.add(p.to), p.len)) };
        if !p.unpack(from, to, st) { unsafe { (*s.bad.add(i)).store(true, Ordering::SeqCst); } }
    }
}

fn together(gz: &'static [u8], mut parts: Vec<Part>, size: u64) -> Result<(u64, u64), String> {
    let pages = pages(size);
    let base = crate::mm::paging::vmap_alloc(pages).ok_or_else(|| String::from("not enough memory to unpack the root image"))?;
    let mut states: Vec<_> = (0..crate::arch::smp::MAX_CPUS).map(|_| miniz_oxide::inflate::core::DecompressorOxide::new()).collect();
    let bad: Vec<AtomicBool> = parts.iter().map(|_| AtomicBool::new(false)).collect();
    let shared = Shared { gz: gz.as_ptr(), out: base as *mut u8, parts: parts.as_ptr(), states: states.as_mut_ptr(), bad: bad.as_ptr() };
    SHARED.store(&shared as *const Shared as u64, Ordering::SeqCst);
    NEXT.store(0, Ordering::SeqCst);
    PARTS.store(parts.len(), Ordering::SeqCst);
    crate::arch::smp::everybody(unpack_parts);
    PARTS.store(0, Ordering::SeqCst);
    let (all, wrong) = (parts.len(), bad.iter().filter(|b| b.load(Ordering::SeqCst)).count());
    for (i, p) in parts.iter_mut().enumerate().filter(|(i, _)| bad[*i].load(Ordering::SeqCst)) {
        let to = unsafe { core::slice::from_raw_parts_mut((base as *mut u8).add(p.to), p.len) };
        if let Err(e) = p.mend(i, gz, to, &mut states[0]) {
            crate::mm::paging::vmap_free(base, pages);
            return Err(alloc::format!("corrupt gzip data in {} of {} parts: {}", wrong, all, e));
        }
    }
    Ok((base, size))
}

/// Unpacks every member into `out`, or only measures them.
fn unpack(gz: &[u8], mut out: Option<&mut [u8]>) -> Result<u64, &'static str> {
    use miniz_oxide::inflate::core::{decompress, inflate_flags, DecompressorOxide};
    use miniz_oxide::inflate::TINFLStatus;
    let mut st = alloc::boxed::Box::new(DecompressorOxide::new());
    let mut win = if out.is_none() { alloc::vec![0u8; 65536] } else { Vec::new() };
    let (mut at, mut size) = (0usize, 0u64);
    // zeros after the last member are padding
    while at < gz.len() && gz[at] != 0 {
        at += member(&gz[at..]).ok_or("corrupt gzip header")?.0;
        st.init();
        let start = size;
        loop {
            let (s, used, n) = match &mut out {
                Some(o) => decompress(&mut st, &gz[at..], &mut o[size as usize..], 0, inflate_flags::TINFL_FLAG_USING_NON_WRAPPING_OUTPUT_BUF),
                None => decompress(&mut st, &gz[at..], &mut win, (size - start) as usize & 0xffff, 0),
            };
            at += used; size += n as u64;
            match s { TINFLStatus::Done => break, TINFLStatus::HasMoreOutput if out.is_none() => {} TINFLStatus::HasMoreOutput => return Err("unpacked image larger than its gzip size field"), _ => return Err("corrupt gzip data") }
        }
        let t = gz.get(at..at + 8).ok_or("truncated gzip file")?;
        if t[4..] != ((size - start) as u32).to_le_bytes() { return Err("unpacked size does not match the gzip trailer"); }
        at += 8;
    }
    Ok(size)
}
