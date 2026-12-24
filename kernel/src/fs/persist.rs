//! Root persistence entry points and the FreeTNU 0.2 root image format.
//!
//! Installed systems now keep / on an ext3 filesystem (fs::ext2 and
//! fs::diskroot); `sync`, `status` and `install` here delegate to it, and
//! `build_image` produces the tar stream the installer copies onto it.
//!
//! The rest of this file reads the old format so 0.2 installations can be
//! loaded and converted at boot. In that format the root partition
//! holds two image slots (A/B) with a tar snapshot of the whole tree plus a
//! doubly-written header. At boot the newest valid slot is unpacked into the
//! VFS; `sync(2)`, the autosync service and shutdown write the tree to the
//! *other* slot and then flip the header, so a power loss never leaves the
//! system without a bootable root.
//!
//! Between those full images, every change is appended to a journal region
//! at the end of the partition within seconds (and at once on sync/fsync):
//! each record holds the files, directories and links changed since the
//! previous record (only the changed tail of a growing file) plus the paths
//! deleted, and is tied to the generation of the image it applies to. At
//! boot the image is unpacked and the valid records are replayed in order;
//! a torn record ends the replay. When the journal is half full the next
//! save writes a full image, which starts a new, empty journal.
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
/// The unpacked root image live files read from: the boot module itself, or
/// the buffer a gzip-compressed module was unpacked into.
pub static IMAGE: Mutex<(u64, u64)> = Mutex::new((0, 0));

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
struct Header { active: u32, gen: u64, cap: u64, len: [u64; 2], sum: [u64; 2], log_off: u64, log_cap: u64 }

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
        // version 2: journal region (older kernels ignore these bytes)
        if self.log_cap != 0 {
            b[8..12].copy_from_slice(&2u32.to_le_bytes());
            let s = fnv(&b[..64]);
            b[64..72].copy_from_slice(&s.to_le_bytes());
            b[72..80].copy_from_slice(&self.log_off.to_le_bytes());
            b[80..88].copy_from_slice(&self.log_cap.to_le_bytes());
            let s2 = fnv(&b[..88]);
            b[88..96].copy_from_slice(&s2.to_le_bytes());
        }
        b
    }
    fn decode(b: &[u8]) -> Option<Header> {
        if &b[0..8] != MAGIC || fnv(&b[..64]) != u64::from_le_bytes(b[64..72].try_into().ok()?) { return None; }
        let q = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
        let (log_off, log_cap) = if fnv(&b[..88]) == q(88) && q(80) != 0 { (q(72), q(80)) } else { (0, 0) };
        Some(Header { active: u32::from_le_bytes(b[12..16].try_into().ok()?) & 1, gen: q(16), cap: q(24), len: [q(32), q(40)], sum: [q(48), q(56)], log_off, log_cap })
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

/// What an image keeps; devices, proc files and sockets are recreated at boot.
fn kept(k: &Kind) -> bool {
    match k {
        Kind::Dir(_) | Kind::File(_) | Kind::Symlink(_) | Kind::Shm(_) => true,
        Kind::Dev(_) | Kind::Proc(_) | Kind::Socket(_) | Kind::Fifo(_) => false,
    }
}

/// Serialize `src` (a directory) as the tar root. `skip` are absolute paths
/// (in the source tree) left out entirely.
fn walk(out: &mut Vec<u8>, node: &Arc<Node>, src_path: &str, tar_path: &str, skip: &[String], links: &mut BTreeMap<u64, String>, apply_volatile: bool,
        rec: &mut Option<&mut Saved>) {
    let list = |n: &Arc<Node>| { vfs::ensure_dir(n); vfs::entries(n).into_iter() };
    // the paths of the innermost directory (without a slash at the end), and
    // how long they are for the ones it is in
    let (mut src, mut tar) = (String::from(src_path.trim_end_matches('/')), String::from(tar_path));
    let mut dirs = vec![(list(node), src.len(), tar.len())];
    while let Some((children, sl, tl)) = dirs.last_mut() {
        src.truncate(*sl);
        tar.truncate(*tl);
        let Some((name, child)) = children.next() else { dirs.pop(); continue };
        src.push('/'); src.push_str(&name);
        if !tar.is_empty() { tar.push('/'); }
        tar.push_str(&name);
        let (sp, tp) = (src.as_str(), tar.as_str());
        if apply_volatile && excluded(sp, skip) {
            // keep the (empty) mount point directories
            if child.is_dir() && VOLATILE.contains(&sp) { let g = child.inner.lock(); header(out, &alloc::format!("{}/", tp), b'5', g.mode, g.uid, g.gid, 0, g.mtime, ""); }
            continue;
        }
        if !apply_volatile && skip.iter().any(|p| p == sp) { continue; }
        // live-system files still in the boot image are copied from there directly
        if !child.is_dir() && vfs::image_data(&child.inner.lock()).is_none() { vfs::ensure(&child); }
        let g = child.inner.lock();
        if let Some(r) = rec.as_mut() {
            if kept(&g.kind) { r.note(sp, &child, &g); }
        }
        match &g.kind {
            Kind::Dir(_) => {
                header(out, &alloc::format!("{}/", tp), b'5', g.mode, g.uid, g.gid, 0, g.mtime, "");
                drop(g);
                dirs.push((list(&child), src.len(), tar.len()));
            }
            Kind::File(_) | Kind::Shm(_) => {
                if g.nlink > 1 {
                    if let Some(first) = links.get(&child.ino) { header(out, tp, b'1', g.mode, g.uid, g.gid, 0, g.mtime, first); continue; }
                    links.insert(child.ino, String::from(tp));
                }
                // a file some program has mapped shared lives in shared pages
                let shared;
                let data: &[u8] = match (&g.kind, vfs::image_data(&g)) {
                    (Kind::Shm(o), _) => { shared = o.to_vec(); &shared }
                    (_, Some(img)) if !g.loaded => img,
                    (Kind::File(d), _) => d,
                    _ => unreachable!(),
                };
                if matches!(g.kind, Kind::File(_)) && !g.loaded && g.img != 0 && IMAGE_REFS.load(Ordering::Relaxed) && !data.is_empty() {
                    // installer: a reference into the boot image instead of a copy
                    // (the desktop root is 2.4 GB: copying it all into one buffer
                    // needs that much contiguous kernel heap, twice while growing)
                    header(out, tp, b'I', g.mode, g.uid, g.gid, 16, g.mtime, "");
                    out.extend_from_slice(&(g.img - 1).to_le_bytes());
                    out.extend_from_slice(&g.disk_size.to_le_bytes());
                    pad(out);
                    continue;
                }
                header(out, tp, b'0', g.mode, g.uid, g.gid, data.len() as u64, g.mtime, "");
                out.extend_from_slice(data);
                pad(out);
            }
            Kind::Symlink(t) => header(out, tp, b'2', 0o777, g.uid, g.gid, 0, g.mtime, t),
            // not `_`: a new kind of node must not be left out in silence
            Kind::Dev(_) | Kind::Proc(_) | Kind::Socket(_) | Kind::Fifo(_) => {}
        }
    }
}

/// Build an image of the running system. Entries under `overlay` (a directory
/// such as /mnt/target) are appended afterwards and win over the live files;
/// its `.whiteout` file lists live paths to leave out.
pub fn build_image(overlay: Option<&str>) -> Vec<u8> { build_image_rec(overlay, None) }

/// Typeflag 'I' entries: files still in the boot image are given as
/// (offset, length) into persist::IMAGE (only for diskroot::populate).
static IMAGE_REFS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn build_image_refs(overlay: Option<&str>) -> Vec<u8> {
    IMAGE_REFS.store(true, Ordering::Relaxed);
    let v = build_image_rec(overlay, None);
    IMAGE_REFS.store(false, Ordering::Relaxed);
    v
}

/// The bytes an 'I' entry refers to.
pub fn image_ref(body: &[u8]) -> Option<&'static [u8]> {
    if body.len() < 16 { return None; }
    let off = u64::from_le_bytes(body[0..8].try_into().ok()?);
    let len = u64::from_le_bytes(body[8..16].try_into().ok()?);
    let (base, size) = *IMAGE.lock();
    if base == 0 || off.checked_add(len)? > size { return None; }
    Some(unsafe { core::slice::from_raw_parts((base + off) as *const u8, len as usize) })
}

fn build_image_rec(overlay: Option<&str>, mut rec: Option<&mut Saved>) -> Vec<u8> {
    let mut skip: Vec<String> = Vec::new();
    let ov = overlay.and_then(|p| vfs::lookup(p, true).ok().map(|n| (String::from(p), n)));
    if let Some((p, _)) = &ov {
        if let Some(d) = vfs::read_file(&alloc::format!("{}/.whiteout", p)) {
            for l in String::from_utf8_lossy(&d).lines() { let l = l.trim(); if l.starts_with('/') { skip.push(String::from(l.trim_end_matches('/'))); } }
        }
    }
    let mut out = Vec::with_capacity(32 << 20);
    let mut links = BTreeMap::new();
    walk(&mut out, &vfs::root(), "/", "", &skip, &mut links, true, &mut rec);
    if let Some((p, n)) = &ov {
        let mut links = BTreeMap::new();
        let ovskip = vec![alloc::format!("{}/.whiteout", p)];
        walk(&mut out, n, p, "", &ovskip, &mut links, false, &mut None);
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
    super::diskroot::install(dev, overlay)
}

/// The pre-ext3 format: the system as a tar image in A/B slots. Kept to read
/// partitions installed by FreeTNU 0.2 (they are converted at boot).
fn install_image(dev: usize, overlay: Option<&str>) -> i64 {
    let _l = SYNC_LOCK.lock();
    let size = block::size(dev);
    if size < 256 << 20 { return -28; }
    let (cap, log_off, log_cap) = layout(size);
    let mut h = Header { active: 0, gen: 1, cap, len: [0; 2], sum: [0; 2], log_off, log_cap };
    let img = build_image(overlay);
    crate::klog!("persist: writing root image ({} KiB) to /dev/{}", img.len() / 1024, block::name(dev));
    if let Err(e) = write_slot(dev, &mut h, 0, &img) { return e; }
    if !write_header(dev, &h) { return -5; }
    0
}

/// Write the RAM tree back as an old-format image (a failed conversion).
pub fn restore_image(dev: usize) -> i64 { install_image(dev, None) }

/// Load the root image from `dev` into the VFS.
pub fn load(dev: usize) -> Result<super::initrd::Stats, &'static str> {
    let h = read_header(dev).ok_or("no FreeTNU root image header")?;
    for slot in [h.active, h.active ^ 1] {
        let len = h.len[slot as usize];
        if len == 0 || len > h.cap { continue; }
        let mut img = vec![0u8; len as usize];
        if block::read(dev, h.slot_off(slot), &mut img) != len as i64 { continue; }
        if fnv(&img) != h.sum[slot as usize] { crate::klog!("persist: slot {} is damaged, trying the other one", if slot == 0 { 'A' } else { 'B' }); continue; }
        let st = super::initrd::load(&img, None);
        drop(img);
        crate::klog!("persist: root image slot {} generation {} ({} KiB)", if slot == 0 { 'A' } else { 'B' }, h.gen, len / 1024);
        // the journal belongs to the active image only
        let j = if h.log_cap != 0 && slot == h.active { Some(replay(dev, &h)) } else { None };
        *ROOTDEV.lock() = Some(dev);
        let mut saved = Saved::default();
        vfs_scan(&mut saved);
        saved.mark_clean();
        *JOURNAL.lock() = j.map(|(off, seq)| Journal { prev: saved.map, off, seq });
        SAVED_GEN.store(GEN.load(Ordering::Relaxed), Ordering::Relaxed);
        return Ok(st);
    }
    Err("no valid image slot")
}

/// Save the running system (if booted from a disk root). `full` writes a
/// complete image; otherwise the changes go to the journal (a full image is
/// written when the journal is missing or half full).
pub fn sync(full: bool) -> i64 {
    super::volume::sync_all();
    if super::diskroot::mounted() {
        if !full && !super::diskroot::dirty() { super::diskroot::trim(); return 0; }
        return super::diskroot::sync();
    }
    let Some(dev) = *ROOTDEV.lock() else { block::flush_all(); return 0 };
    let _l = SYNC_LOCK.lock();
    let g = GEN.load(Ordering::Relaxed);
    if !full && g == SAVED_GEN.load(Ordering::Relaxed) { return 0; }
    if !full {
        match commit(dev, g) {
            Some(r) => return r,
            None => {} // no journal or not enough room: write a full image
        }
    }
    full_image(dev, g)
}

fn full_image(dev: usize, g: u64) -> i64 {
    let Some(old) = read_header(dev) else { return -5 };
    let mut h = old;
    let slot = old.active ^ 1;
    if h.log_cap == 0 {
        // upgrade a version 1 partition: make room for the journal, unless the
        // live slot would overlap the new layout
        let (cap, log_off, log_cap) = layout(block::size(dev));
        let live_end = old.slot_off(old.active) + old.len[old.active as usize];
        let target = SLOT0 + slot as u64 * cap;
        let live_start = old.slot_off(old.active);
        if live_end <= target || live_start >= target + cap {
            h = Header { active: old.active, gen: old.gen, cap, len: [0; 2], sum: [0; 2], log_off, log_cap };
            crate::klog!("persist: adding a {} MiB journal to the root partition", log_cap >> 20);
        }
    }
    let mut saved = Saved::default();
    let img = build_image_rec(None, Some(&mut saved));
    if let Err(e) = write_slot(dev, &mut h, slot, &img) { crate::klog!("persist: sync failed ({})", e); return e; }
    drop(img);
    h.active = slot;
    h.gen += 1;
    if !write_header(dev, &h) { return -5; }
    saved.mark_clean();
    *JOURNAL.lock() = if h.log_cap != 0 { Some(Journal { prev: saved.map, off: 0, seq: 1 }) } else { None };
    SAVED_GEN.store(g, Ordering::Relaxed);
    0
}

pub fn status() -> String {
    if super::diskroot::mounted() { return super::diskroot::status(); }
    match *ROOTDEV.lock() {
        Some(d) => match read_header(d) {
            Some(h) => {
                let (used, recs) = JOURNAL.lock().as_ref().map(|j| (j.off, j.seq - 1)).unwrap_or((0, 0));
                alloc::format!("device=/dev/{}\nactive={}\ngeneration={}\nslot_size={}\nslot_a={}\nslot_b={}\njournal_size={}\njournal_used={}\njournal_records={}\ndirty={}\n",
                    block::name(d), if h.active == 0 { 'A' } else { 'B' }, h.gen, h.cap, h.len[0], h.len[1], h.log_cap, used, recs,
                    GEN.load(Ordering::Relaxed) != SAVED_GEN.load(Ordering::Relaxed))
            }
            None => String::from("device=error\n"),
        },
        None => String::from("device=none\n"),
    }
}

// ------------------------------------------------------------ journal

const JMAGIC: &[u8; 8] = b"FTNUJRN1";
const JBLK: u64 = 4096;

/// Partition layout: (slot size, journal offset, journal size).
fn layout(size: u64) -> (u64, u64, u64) {
    const MIB: u64 = 1 << 20;
    let log_cap = (size / 16).clamp(16 * MIB, 512 * MIB) & !(MIB - 1);
    let cap = (size.saturating_sub(SLOT0 + log_cap) / 2) & !(MIB - 1);
    (cap, SLOT0 + 2 * cap, log_cap)
}

/// What is on disk: path -> (inode, change version).
#[derive(Default)]
struct Saved { map: BTreeMap<String, (u64, u64)>, nodes: Vec<(Arc<Node>, u64)> }

impl Saved {
    fn note(&mut self, path: &str, n: &Arc<Node>, g: &vfs::Inner) {
        self.map.insert(String::from(path), (n.ino, g.ver));
        if g.dirty_from != vfs::CLEAN { self.nodes.push((n.clone(), g.ver)); }
    }
    /// The saved nodes are clean unless they changed again meanwhile.
    fn mark_clean(&mut self) {
        for (n, ver) in self.nodes.drain(..) {
            let mut g = n.inner.lock();
            if g.ver == ver { g.dirty_from = vfs::CLEAN; }
        }
    }
}

struct Journal { prev: BTreeMap<String, (u64, u64)>, off: u64, seq: u64 }
static JOURNAL: Mutex<Option<Journal>> = Mutex::new(None);

/// Visit every persistent node (same rules as the image) in pre-order.
fn visit(root: &Arc<Node>, f: &mut dyn FnMut(&str, &Arc<Node>)) {
    let mut path = String::new();
    let mut dirs = vec![(vfs::entries(root).into_iter(), 0)];
    while let Some((children, len)) = dirs.last_mut() {
        path.truncate(*len);
        let Some((name, child)) = children.next() else { dirs.pop(); continue };
        path.push('/'); path.push_str(&name);
        if excluded(&path, &[]) { continue; }
        let is_dir = {
            let g = child.inner.lock();
            if !kept(&g.kind) { continue; }
            matches!(g.kind, Kind::Dir(_))
        };
        f(&path, &child);
        if is_dir { dirs.push((vfs::entries(&child).into_iter(), path.len())); }
    }
}

fn vfs_scan(saved: &mut Saved) {
    let mut f = |p: &str, n: &Arc<Node>| { let g = n.inner.lock(); saved.note(p, n, &g); };
    visit(&vfs::root(), &mut f);
}

// record operations
const OP_DEL: u8 = 1;
const OP_DIR: u8 = 2;
const OP_FILE: u8 = 3;
const OP_PATCH: u8 = 4;
const OP_SYMLINK: u8 = 5;
const OP_LINK: u8 = 6;

fn put_str(o: &mut Vec<u8>, s: &str) { o.extend_from_slice(&(s.len() as u32).to_le_bytes()); o.extend_from_slice(s.as_bytes()); }
fn put_meta(o: &mut Vec<u8>, g: &vfs::Inner) {
    o.extend_from_slice(&g.mode.to_le_bytes());
    o.extend_from_slice(&g.uid.to_le_bytes());
    o.extend_from_slice(&g.gid.to_le_bytes());
    o.extend_from_slice(&g.mtime.to_le_bytes());
}

/// Append the changes since the last save to the journal. None: a full
/// image is needed instead.
fn commit(dev: usize, g: u64) -> Option<i64> {
    let h = read_header(dev)?;
    if h.log_cap == 0 { return None; }
    let mut jl = JOURNAL.lock();
    let j = jl.as_mut()?;
    // pass 1: the current tree
    let mut cur: Vec<(String, Arc<Node>)> = Vec::new();
    visit(&vfs::root(), &mut |p, n| cur.push((String::from(p), n.clone())));
    let in_cur: BTreeMap<&str, u64> = cur.iter().map(|(p, n)| (p.as_str(), n.ino)).collect();
    // a hard-linked file is written once, at a path already on disk if possible
    let mut anchor: BTreeMap<u64, &str> = BTreeMap::new();
    for (p, n) in &cur {
        if j.prev.get(p.as_str()).map(|e| e.0) == Some(n.ino) { anchor.entry(n.ino).or_insert(p.as_str()); }
    }
    for (p, n) in &cur { anchor.entry(n.ino).or_insert(p.as_str()); }

    let mut body = Vec::new();
    let mut links = Vec::new();
    let mut map = BTreeMap::new();
    let mut nodes = Vec::new();
    let mut patched: BTreeMap<u64, ()> = BTreeMap::new();
    // deletions (topmost path only)
    for (p, _) in j.prev.iter() {
        if in_cur.contains_key(p.as_str()) { continue; }
        let parent = &p[..p.rfind('/').unwrap_or(0)];
        if !parent.is_empty() && j.prev.contains_key(parent) && !in_cur.contains_key(parent) { continue; }
        body.push(OP_DEL);
        put_str(&mut body, p);
    }
    for (p, n) in &cur {
        let gi = n.inner.lock();
        map.insert(p.clone(), (n.ino, gi.ver));
        let same_node = j.prev.get(p.as_str()).map(|e| e.0) == Some(n.ino);
        let changed = j.prev.get(p.as_str()).map(|e| e.1) != Some(gi.ver);
        if same_node && !changed { continue; }
        if gi.dirty_from != vfs::CLEAN || changed { nodes.push((n.clone(), gi.ver)); }
        match &gi.kind {
            Kind::Dir(_) => {
                body.push(OP_DIR); put_str(&mut body, p); put_meta(&mut body, &gi);
            }
            Kind::Symlink(t) => {
                body.push(OP_SYMLINK); put_str(&mut body, p); put_meta(&mut body, &gi); put_str(&mut body, t);
            }
            Kind::File(_) | Kind::Shm(_) => {
                let shared;
                // writes through a mapping leave no mark: such a file is saved whole
                let (d, dirty_from): (&[u8], usize) = match &gi.kind {
                    Kind::File(d) => (d, gi.dirty_from),
                    Kind::Shm(o) => { shared = o.to_vec(); (&shared, 0) }
                    _ => unreachable!(),
                };
                let a = anchor.get(&n.ino).copied().unwrap_or(p.as_str());
                if same_node {
                    // changed in place: only the dirty tail (once per inode)
                    if patched.insert(n.ino, ()).is_some() { continue; }
                    let from = dirty_from.min(d.len());
                    body.push(OP_PATCH); put_str(&mut body, p); put_meta(&mut body, &gi);
                    body.extend_from_slice(&(d.len() as u64).to_le_bytes());
                    body.extend_from_slice(&(from as u64).to_le_bytes());
                    body.extend_from_slice(&((d.len() - from) as u64).to_le_bytes());
                    body.extend_from_slice(&d[from..]);
                } else if a != p.as_str() {
                    links.push((p.clone(), String::from(a)));
                } else {
                    patched.insert(n.ino, ());
                    body.push(OP_FILE); put_str(&mut body, p); put_meta(&mut body, &gi);
                    body.extend_from_slice(&(d.len() as u64).to_le_bytes());
                    body.extend_from_slice(d);
                }
            }
            Kind::Dev(_) | Kind::Proc(_) | Kind::Socket(_) | Kind::Fifo(_) => {}
        }
    }
    for (p, a) in &links { body.push(OP_LINK); put_str(&mut body, p); put_str(&mut body, a); }
    if body.is_empty() {
        let mut s = Saved { map, nodes };
        s.mark_clean();
        j.prev = s.map;
        SAVED_GEN.store(g, Ordering::Relaxed);
        return Some(0);
    }
    // header + body, padded to whole blocks
    let mut rec = vec![0u8; 64];
    rec[0..8].copy_from_slice(JMAGIC);
    rec[8..16].copy_from_slice(&h.gen.to_le_bytes());
    rec[16..24].copy_from_slice(&j.seq.to_le_bytes());
    rec[24..32].copy_from_slice(&(body.len() as u64).to_le_bytes());
    rec[32..40].copy_from_slice(&fnv(&body).to_le_bytes());
    let hs = fnv(&rec[..40]);
    rec[40..48].copy_from_slice(&hs.to_le_bytes());
    rec.extend_from_slice(&body);
    drop(body);
    let len = (rec.len() as u64).div_ceil(JBLK) * JBLK;
    rec.resize(len as usize, 0);
    if j.off + len > h.log_cap / 2 { return None; }
    let r = block::write(dev, h.log_off + j.off, &rec);
    if r != len as i64 || !block::flush(dev) { crate::klog!("persist: journal write failed ({})", r); return Some(-5); }
    j.off += len;
    j.seq += 1;
    let mut s = Saved { map, nodes };
    s.mark_clean();
    j.prev = s.map;
    SAVED_GEN.store(g, Ordering::Relaxed);
    Some(0)
}

// ------------------------------------------------------------ replay

struct Rd<'a> { d: &'a [u8], p: usize }
impl<'a> Rd<'a> {
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { if self.p + n > self.d.len() { return None; } let s = &self.d[self.p..self.p + n]; self.p += n; Some(s) }
    fn u32(&mut self) -> Option<u32> { Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn u64(&mut self) -> Option<u64> { Some(u64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
    fn str(&mut self) -> Option<String> { let n = self.u32()? as usize; Some(String::from(core::str::from_utf8(self.take(n)?).ok()?)) }
    fn meta(&mut self) -> Option<(u32, u32, u32, u64)> { Some((self.u32()?, self.u32()?, self.u32()?, self.u64()?)) }
}

/// Remove `path` and everything below it.
fn remove_tree(path: &str) {
    let (parent, name) = vfs::split_parent(path);
    if name.is_empty() { return; }
    if let Ok(dir) = vfs::lookup(&parent, false) {
        if let Kind::Dir(m) = &mut dir.inner.lock().kind {
            if let Some(n) = m.remove(&name) { let mut g = n.inner.lock(); g.nlink = g.nlink.saturating_sub(1); }
        }
    }
}

fn parent_dirs(path: &str) {
    let (parent, _) = vfs::split_parent(path);
    if vfs::lookup(&parent, true).is_err() { let _ = vfs::mkdir_p(&parent, 0o755, 0, 0); }
}

fn set_meta(n: &Arc<Node>, (mode, uid, gid, mtime): (u32, u32, u32, u64)) {
    let mut g = n.inner.lock();
    g.mode = mode; g.uid = uid; g.gid = gid; g.mtime = mtime;
}

fn apply(body: &[u8]) -> Option<()> {
    let mut r = Rd { d: body, p: 0 };
    while r.p < body.len() {
        let op = r.take(1)?[0];
        let path = r.str()?;
        if !path.starts_with('/') || path.split('/').any(|c| c == "..") { return None; }
        match op {
            OP_DEL => remove_tree(&path),
            OP_DIR => {
                let m = r.meta()?;
                let n = match vfs::lookup(&path, false) {
                    Ok(n) if n.is_dir() => n,
                    _ => { remove_tree(&path); parent_dirs(&path); vfs::create(&path, Kind::Dir(BTreeMap::new()), m.0, m.1, m.2).ok()? }
                };
                set_meta(&n, m);
            }
            OP_FILE => {
                let m = r.meta()?;
                let len = r.u64()? as usize;
                let data = r.take(len)?;
                remove_tree(&path);
                parent_dirs(&path);
                let n = vfs::create(&path, Kind::File(Vec::from(data)), m.0, m.1, m.2).ok()?;
                set_meta(&n, m);
            }
            OP_PATCH => {
                let m = r.meta()?;
                let (total, off, n) = (r.u64()? as usize, r.u64()? as usize, r.u64()? as usize);
                let data = r.take(n)?;
                if off + n > total { return None; }
                let node = match vfs::lookup(&path, false) {
                    Ok(x) if matches!(x.inner.lock().kind, Kind::File(_)) => x,
                    _ => { remove_tree(&path); parent_dirs(&path); vfs::create(&path, Kind::File(Vec::new()), m.0, m.1, m.2).ok()? }
                };
                if let Kind::File(d) = &mut node.inner.lock().kind {
                    d.resize(total, 0);
                    d[off..off + n].copy_from_slice(data);
                }
                set_meta(&node, m);
            }
            OP_SYMLINK => {
                let m = r.meta()?;
                let t = r.str()?;
                remove_tree(&path);
                parent_dirs(&path);
                let n = vfs::create(&path, Kind::Symlink(t), 0o777, m.1, m.2).ok()?;
                set_meta(&n, (0o777, m.1, m.2, m.3));
            }
            OP_LINK => {
                let target = r.str()?;
                remove_tree(&path);
                parent_dirs(&path);
                if let Ok(t) = vfs::lookup(&target, false) { let _ = vfs::link(&path, t); }
            }
            _ => return None,
        }
    }
    Some(())
}

/// Replay the journal of the active image; returns (end offset, next sequence).
fn replay(dev: usize, h: &Header) -> (u64, u64) {
    let (mut off, mut seq) = (0u64, 1u64);
    let mut hdr = [0u8; 64];
    while off + JBLK <= h.log_cap {
        if block::read(dev, h.log_off + off, &mut hdr) != 64 { break; }
        let q = |o: usize| u64::from_le_bytes(hdr[o..o + 8].try_into().unwrap());
        if &hdr[0..8] != JMAGIC || fnv(&hdr[..40]) != q(40) || q(8) != h.gen || q(16) != seq { break; }
        let blen = q(24);
        let len = (64 + blen).div_ceil(JBLK) * JBLK;
        if off + len > h.log_cap { break; }
        let mut rec = vec![0u8; (64 + blen) as usize];
        if block::read(dev, h.log_off + off, &mut rec) != rec.len() as i64 { break; }
        let body = &rec[64..];
        if fnv(body) != q(32) { crate::klog!("persist: journal record {} is incomplete (power loss while saving), stopping there", seq); break; }
        if apply(body).is_none() { crate::klog!("persist: journal record {} is malformed, stopping there", seq); break; }
        off += len;
        seq += 1;
    }
    if seq > 1 { crate::klog!("persist: replayed {} journal record(s) ({} KiB)", seq - 1, off / 1024); }
    (off, seq)
}
