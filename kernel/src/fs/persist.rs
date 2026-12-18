//! Persistent root for installed systems ("TNU root image").
//!
//! The live VFS is RAM based. On an installed machine the root partition
//! holds two image slots (A/B) with a tar snapshot of the whole tree plus a
//! doubly-written header. At boot the newest valid slot is unpacked into the
//! VFS; `sync(2)`, the autosync service and shutdown write the tree to the
//! *other* slot and then flip the header, so a power loss never leaves the
//! system without a bootable root.
use super::vfs::{self, Kind, Node};
use crate::drivers::block;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

const MAGIC: &[u8; 8] = b"FTNUROOT";
const SLOT0: u64 = 1 << 20;
/// Excluded from images: virtual or volatile trees.
const VOLATILE: &[&str] = &["/proc", "/dev", "/sys", "/tmp", "/run", "/mnt", "/media", "/boot/freetnu", "/boot/initrd.tar", "/var/tmp", "/var/cache/tpkg/tmp"];

pub static ROOTDEV: Mutex<Option<usize>> = Mutex::new(None);
pub static GEN: AtomicU64 = AtomicU64::new(1);
static SAVED_GEN: AtomicU64 = AtomicU64::new(0);
static SYNC_LOCK: Mutex<()> = Mutex::new(());

/// Kernel image and boot module, readable as /boot/freetnu and /boot/initrd.tar.
pub static BOOT_FILES: Mutex<[(u64, u64); 2]> = Mutex::new([(0, 0); 2]);

pub fn boot_file(i: u8) -> &'static [u8] {
    let (a, s) = BOOT_FILES.lock()[i as usize & 1];
    if a == 0 { return &[]; }
    unsafe { core::slice::from_raw_parts(a as *const u8, s as usize) }
}

#[inline] pub fn touch() { GEN.fetch_add(1, Ordering::Relaxed); }

fn fnv(d: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in d { h ^= b as u64; h = h.wrapping_mul(0x100_0000_01b3); }
    h
}

#[derive(Clone, Copy, Default)]
struct Header { active: u32, gen: u64, cap: u64, len: [u64; 2], sum: [u64; 2] }

impl Header {
    fn encode(&self) -> [u8; 512] {
        let mut b = [0u8; 512];
        b[0..8].copy_from_slice(MAGIC);
        b[8..12].copy_from_slice(&1u32.to_le_bytes());
        b[12..16].copy_from_slice(&self.active.to_le_bytes());
        b[16..24].copy_from_slice(&self.gen.to_le_bytes());
        b[24..32].copy_from_slice(&self.cap.to_le_bytes());
        b[32..40].copy_from_slice(&self.len[0].to_le_bytes());
        b[40..48].copy_from_slice(&self.len[1].to_le_bytes());
        b[48..56].copy_from_slice(&self.sum[0].to_le_bytes());
        b[56..64].copy_from_slice(&self.sum[1].to_le_bytes());
        let s = fnv(&b[..64]);
        b[64..72].copy_from_slice(&s.to_le_bytes());
        b
    }
    fn decode(b: &[u8]) -> Option<Header> {
        if &b[0..8] != MAGIC || fnv(&b[..64]) != u64::from_le_bytes(b[64..72].try_into().ok()?) { return None; }
        let q = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        Some(Header { active: u32::from_le_bytes(b[12..16].try_into().ok()?) & 1, gen: q(16), cap: q(24), len: [q(32), q(40)], sum: [q(48), q(56)] })
    }
    fn slot_off(&self, s: u32) -> u64 { SLOT0 + s as u64 * self.cap }
}

fn read_header(dev: usize) -> Option<Header> {
    let mut a = [0u8; 512];
    let mut b = [0u8; 512];
    let ha = if block::read(dev, 0, &mut a) == 512 { Header::decode(&a) } else { None };
    let hb = if block::read(dev, 4096, &mut b) == 512 { Header::decode(&b) } else { None };
    match (ha, hb) { (Some(x), Some(y)) => Some(if y.gen > x.gen { y } else { x }), (x, y) => x.or(y) }
}

fn write_header(dev: usize, h: &Header) -> bool {
    let e = h.encode();
    let ok1 = block::write(dev, 0, &e) == 512 && block::flush(dev);
    let ok2 = block::write(dev, 4096, &e) == 512 && block::flush(dev);
    ok1 || ok2
}

// ------------------------------------------------------------ tar writer

fn octal(dst: &mut [u8], v: u64) {
    let n = dst.len() - 1;
    let mut v = v;
    for i in (0..n).rev() { dst[i] = b'0' + (v & 7) as u8; v >>= 3; }
    dst[n] = 0;
}

fn header(out: &mut Vec<u8>, name: &str, typ: u8, mode: u32, uid: u32, gid: u32, size: u64, mtime: u64, link: &str) {
    if name.len() > 99 { long(out, b'L', name); }
    if link.len() > 99 { long(out, b'K', link); }
    let mut h = [0u8; 512];
    let nb = name.as_bytes();
    h[..nb.len().min(99)].copy_from_slice(&nb[..nb.len().min(99)]);
    octal(&mut h[100..108], (mode & 0o7777) as u64);
    octal(&mut h[108..116], uid as u64);
    octal(&mut h[116..124], gid as u64);
    octal(&mut h[124..136], size);
    octal(&mut h[136..148], mtime);
    h[156] = typ;
    let lb = link.as_bytes();
    h[157..157 + lb.len().min(99)].copy_from_slice(&lb[..lb.len().min(99)]);
    h[257..263].copy_from_slice(b"ustar\0");
    h[263..265].copy_from_slice(b"00");
    for b in &mut h[148..156] { *b = b' '; }
    let sum: u32 = h.iter().map(|&b| b as u32).sum();
    octal(&mut h[148..155], sum as u64);
    h[155] = b' ';
    out.extend_from_slice(&h);
}

fn long(out: &mut Vec<u8>, typ: u8, s: &str) {
    let d = s.as_bytes();
    header(out, "././@LongLink", typ, 0o644, 0, 0, d.len() as u64 + 1, 0, "");
    out.extend_from_slice(d);
    out.push(0);
    pad(out);
}

fn pad(out: &mut Vec<u8>) { while out.len() % 512 != 0 { out.push(0); } }

fn excluded(path: &str, skip: &[String]) -> bool {
    let m = |p: &str| path == p || (path.starts_with(p) && path.as_bytes().get(p.len()) == Some(&b'/'));
    VOLATILE.iter().any(|p| m(p)) || skip.iter().any(|p| m(p))
}

/// Serialize `src` (a directory) as the tar root. `skip` are absolute paths
/// (in the source tree) left out entirely.
fn walk(out: &mut Vec<u8>, node: &Arc<Node>, src_path: &str, tar_path: &str, skip: &[String], links: &mut BTreeMap<u64, String>, apply_volatile: bool) {
    let children: Vec<(String, Arc<Node>)> = match &node.inner.lock().kind {
        Kind::Dir(m) => m.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
        _ => return,
    };
    for (name, child) in children {
        let sp = if src_path == "/" { alloc::format!("/{}", name) } else { alloc::format!("{}/{}", src_path, name) };
        let tp = if tar_path.is_empty() { name.clone() } else { alloc::format!("{}/{}", tar_path, name) };
        if apply_volatile && excluded(&sp, skip) {
            // keep the (empty) mount point directories
            if child.is_dir() && VOLATILE.contains(&sp.as_str()) { let g = child.inner.lock(); header(out, &alloc::format!("{}/", tp), b'5', g.mode, g.uid, g.gid, 0, g.mtime, ""); }
            continue;
        }
        if !apply_volatile && skip.iter().any(|p| *p == sp) { continue; }
        let g = child.inner.lock();
        match &g.kind {
            Kind::Dir(_) => {
                header(out, &alloc::format!("{}/", tp), b'5', g.mode, g.uid, g.gid, 0, g.mtime, "");
                drop(g);
                walk(out, &child, &sp, &tp, skip, links, apply_volatile);
            }
            Kind::File(d) => {
                if g.nlink > 1 {
                    if let Some(first) = links.get(&child.ino) { header(out, &tp, b'1', g.mode, g.uid, g.gid, 0, g.mtime, first); continue; }
                    links.insert(child.ino, tp.clone());
                }
                header(out, &tp, b'0', g.mode, g.uid, g.gid, d.len() as u64, g.mtime, "");
                out.extend_from_slice(d);
                pad(out);
            }
            Kind::Symlink(t) => header(out, &tp, b'2', 0o777, g.uid, g.gid, 0, g.mtime, t),
            _ => {} // devices, proc files and sockets are recreated at boot
        }
    }
}

/// Build an image of the running system. Entries under `overlay` (a directory
/// such as /mnt/target) are appended afterwards and win over the live files;
/// its `.whiteout` file lists live paths to leave out.
pub fn build_image(overlay: Option<&str>) -> Vec<u8> {
    let mut skip: Vec<String> = Vec::new();
    let ov = overlay.and_then(|p| vfs::lookup(p, true).ok().map(|n| (String::from(p), n)));
    if let Some((p, _)) = &ov {
        if let Some(d) = vfs::read_file(&alloc::format!("{}/.whiteout", p)) {
            for l in String::from_utf8_lossy(&d).lines() { let l = l.trim(); if l.starts_with('/') { skip.push(String::from(l.trim_end_matches('/'))); } }
        }
    }
    let mut out = Vec::with_capacity(32 << 20);
    let mut links = BTreeMap::new();
    walk(&mut out, &vfs::root(), "/", "", &skip, &mut links, true);
    if let Some((p, n)) = &ov {
        let mut links = BTreeMap::new();
        let ovskip = vec![alloc::format!("{}/.whiteout", p)];
        walk(&mut out, n, p, "", &ovskip, &mut links, false);
    }
    out.extend_from_slice(&[0u8; 1024]);
    out
}

fn write_slot(dev: usize, h: &mut Header, slot: u32, img: &[u8]) -> Result<(), i64> {
    if img.len() as u64 > h.cap { crate::klog!("persist: image ({} MiB) larger than the slot ({} MiB)", img.len() >> 20, h.cap >> 20); return Err(-28); }
    let off = h.slot_off(slot);
    let r = block::write(dev, off, img);
    if r != img.len() as i64 { return Err(if r < 0 { r } else { -5 }); }
    if !block::flush(dev) { return Err(-5); }
    h.len[slot as usize] = img.len() as u64;
    h.sum[slot as usize] = fnv(img);
    Ok(())
}

/// Format `dev` as a root partition and write the current system (+overlay).
pub fn install(dev: usize, overlay: Option<&str>) -> i64 {
    let _l = SYNC_LOCK.lock();
    let size = block::size(dev);
    if size < 256 << 20 { return -28; }
    let cap = ((size - SLOT0) / 2) & !((1 << 20) - 1);
    let mut h = Header { active: 0, gen: 1, cap, len: [0; 2], sum: [0; 2] };
    let img = build_image(overlay);
    crate::klog!("persist: writing root image ({} KiB) to /dev/{}", img.len() / 1024, block::name(dev));
    if let Err(e) = write_slot(dev, &mut h, 0, &img) { return e; }
    if !write_header(dev, &h) { return -5; }
    0
}

/// Load the root image from `dev` into the VFS.
pub fn load(dev: usize) -> Result<super::initrd::Stats, &'static str> {
    let h = read_header(dev).ok_or("no FreeTNU root image header")?;
    for slot in [h.active, h.active ^ 1] {
        let len = h.len[slot as usize];
        if len == 0 || len > h.cap { continue; }
        let mut img = vec![0u8; len as usize];
        if block::read(dev, h.slot_off(slot), &mut img) != len as i64 { continue; }
        if fnv(&img) != h.sum[slot as usize] { crate::klog!("persist: slot {} is damaged, trying the other one", if slot == 0 { 'A' } else { 'B' }); continue; }
        let st = super::initrd::load(&img);
        crate::klog!("persist: root image slot {} generation {} ({} KiB)", if slot == 0 { 'A' } else { 'B' }, h.gen, len / 1024);
        *ROOTDEV.lock() = Some(dev);
        SAVED_GEN.store(GEN.load(Ordering::Relaxed), Ordering::Relaxed);
        return Ok(st);
    }
    Err("no valid image slot")
}

/// Write the running system back to disk (if booted from a disk root).
pub fn sync(force: bool) -> i64 {
    let Some(dev) = *ROOTDEV.lock() else { block::flush_all(); return 0 };
    let Some(_l) = SYNC_LOCK.try_lock() else { return 0 };
    let g = GEN.load(Ordering::Relaxed);
    if !force && g == SAVED_GEN.load(Ordering::Relaxed) { return 0; }
    let Some(mut h) = read_header(dev) else { return -5 };
    let img = build_image(None);
    let slot = h.active ^ 1;
    if let Err(e) = write_slot(dev, &mut h, slot, &img) { crate::klog!("persist: sync failed ({})", e); return e; }
    h.active = slot;
    h.gen += 1;
    if !write_header(dev, &h) { return -5; }
    SAVED_GEN.store(g, Ordering::Relaxed);
    0
}

pub fn status() -> String {
    match *ROOTDEV.lock() {
        Some(d) => match read_header(d) {
            Some(h) => alloc::format!("device=/dev/{}\nactive={}\ngeneration={}\nslot_size={}\nslot_a={}\nslot_b={}\ndirty={}\n", block::name(d),
                if h.active == 0 { 'A' } else { 'B' }, h.gen, h.cap, h.len[0], h.len[1], GEN.load(Ordering::Relaxed) != SAVED_GEN.load(Ordering::Relaxed)),
            None => String::from("device=error\n"),
        },
        None => String::from("device=none\n"),
    }
}
