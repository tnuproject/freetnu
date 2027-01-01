//! Secondary volumes mounted with mount(2), e.g. USB sticks, SD cards,
//! external disks, the EFI system partition. ext2, ext3 and ext4 have the
//! same engine as the installed root (fs::diskroot); FAT12/16/32 with long
//! file names and exFAT are here. Files of 1 MiB or more are read through the
//! page cache (only the pages in use are in memory).
//!
//! A FAT volume, too, is presented through VFS nodes filled lazily: a
//! directory's entries or a file's data are read the first time they are
//! needed. Changes are made in memory and written
//! back by sync(2), umount and the periodic flush. FAT writes reuse a
//! file's cluster chain and only rewrite it from the first changed cluster.
use super::diskfs::DiskFs;
use super::diskroot::{self, Disk};
use super::ext2;
use super::mount::Volume;
use super::ntfs;
use super::reader::{ReadOnly, Reader, Source};
use super::{btrfs, iso9660, squashfs, udf, xfs};
use super::vfs::{Kind, Node, CLEAN};
use crate::drivers::block;
use crate::drivers::rtc::{civil_from_days, days_from_civil};
use alloc::boxed::Box;
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::{Arc, Weak};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU16, Ordering};
use spin::Mutex;

type R<T> = Result<T, &'static str>;

pub struct Opts { pub ro: bool, pub uid: u32, pub gid: u32, pub fmask: u32, pub dmask: u32, /** Btrfs: the subvolume (a path or a number) */ pub sub: String }

impl Opts {
    /// mount(2) data: "ro,uid=1000,gid=100,umask=022,fmask=..,dmask=.."
    pub fn parse(flags: u64, data: &str) -> Opts {
        let mut o = Opts { ro: flags & 1 != 0, uid: 0, gid: 0, fmask: 0, dmask: 0, sub: String::new() };
        for kv in data.split(',').map(|s| s.trim()).filter(|s| !s.is_empty()) {
            let (k, v) = kv.split_once('=').unwrap_or((kv, ""));
            let num = |s: &str| u32::from_str_radix(s, 8).unwrap_or(0) & 0o777;
            match k {
                "ro" => o.ro = true,
                "rw" => o.ro = false,
                "uid" => o.uid = v.parse().unwrap_or(0),
                "gid" => o.gid = v.parse().unwrap_or(0),
                "umask" => { o.fmask = num(v); o.dmask = num(v); }
                "fmask" => o.fmask = num(v),
                "dmask" => o.dmask = num(v),
                "subvol" => o.sub = format!("/{}", v.trim_matches('/')),
                "subvolid" => o.sub = v.to_string(),
                _ => {}
            }
        }
        o
    }
}

enum Backend { Fat(Fat), Disk(Arc<Disk>) }

struct Vol {
    id: u16,
    dev: usize,
    target: String,
    opts: Opts,
    root: Arc<Node>,
    be: Backend,
    /// FAT: start clusters of the entries read from disk or written since,
    /// so the chains of deleted files can be freed at the next sync
    seen: BTreeSet<u32>,
    /// an I/O error stopped writing (device removed): reported once
    broken: bool,
    fstype: &'static str,
    /// Btrfs: the other disks it is on
    more: Vec<usize>,
    /// what its mounts hold: gone with the last of them
    held: Weak<Volume>,
}

static VOLS: Mutex<Vec<Vol>> = Mutex::new(Vec::new());
static NEXT_ID: AtomicU16 = AtomicU16::new(1);

impl Vol { fn on(&self, dev: usize) -> bool { self.dev == dev || self.more.contains(&dev) } }

/// The disks, for the file systems that are only read.
struct Disks;
impl Source for Disks {
    fn read(&self, dev: usize, off: u64, buf: &mut [u8]) -> bool { block::read(dev, off, buf) == buf.len() as i64 }
    fn all(&self) -> Vec<usize> { let b = block::BLKS.lock(); (0..b.len()).filter(|i| b[*i].count != 0).collect() }
    fn say(&self, text: &str) { crate::klog!("mount: {}", text); }
    fn size(&self, dev: usize) -> u64 { block::size(dev) }
}

/// Is there the file system of a disc? What Unix wrote on one that has both is
/// in ISO 9660, what Windows wrote in UDF.
fn disc(dev: usize) -> Option<&'static str> {
    let mut b = [0u8; 2048];
    let first = block::cd::session(dev);
    let iso = block::read(dev, (first + 16) * 2048, &mut b) == 2048 && iso9660::probe(&b);
    if !udf::probe(&Disks, dev) { return iso.then_some("iso9660"); }
    if iso && iso9660::Iso::mount(Box::new(Disks), dev, first).is_ok_and(|f| f.rock_ridge()) { return Some("iso9660"); }
    if udf::Udf::mount(Box::new(Disks), dev).is_ok() { Some("udf") } else { iso.then_some("iso9660") }
}
/// Does this system start from it? Then its kernel is there.
fn own_image(dev: usize) -> bool {
    let Ok(mut f) = iso9660::Iso::mount(Box::new(Disks), dev, 0) else { return false };
    let mut at = f.root();
    for name in ["boot", "freetnu"] { match f.read_dir(at).ok().and_then(|l| l.into_iter().find(|e| e.0 == name)) { Some(e) => at = e.1, None => return false } }
    true
}
/// Where a file lies on a device: its byte, the byte there, how many.
pub type Pieces = Vec<(u64, u64, u64)>;
pub fn read_pieces(dev: usize, at: &Pieces, off: u64, buf: &mut [u8]) -> bool {
    let mut done = 0;
    while done < buf.len() {
        let pos = off + done as u64;
        let Some(p) = at.get(at.partition_point(|p| p.0 + p.2 <= pos)).filter(|p| p.0 <= pos) else { return false };
        let k = ((p.2 - (pos - p.0)) as usize).min(buf.len() - done);
        if block::read(dev, p.1 + pos - p.0, &mut buf[done..done + k]) != k as i64 { return false; }
        done += k;
    }
    true
}
/// A file with a file system in it: the image of a disc on a stick that starts several.
struct Within { dev: usize, at: Pieces }
impl Source for Within {
    fn read(&self, _: usize, off: u64, buf: &mut [u8]) -> bool { read_pieces(self.dev, &self.at, off, buf) }
    fn all(&self) -> Vec<usize> { Vec::new() }
    fn say(&self, _: &str) {}
    fn size(&self, _: usize) -> u64 { self.at.last().map_or(0, |p| p.0 + p.2) }
}
fn in_iso(src: Box<dyn Source>, dev: usize, path: &str, size: u64) -> Option<Pieces> {
    let mut f = iso9660::Iso::mount(src, dev, 0).ok()?;
    let mut at = f.root();
    for name in path.split('/').filter(|n| !n.is_empty()) { at = f.read_dir(at).ok()?.into_iter().find(|e| e.0.eq_ignore_ascii_case(name))?.1; }
    if f.meta(at).ok()?.size != size { return None; }
    let mut from = 0;
    Some(f.where_is(at, 0, size as usize)?.into_iter().map(|(_, to, n)| { let p = (from, to, n as u64); from += n as u64; p }).collect())
}
/// Look for the file `path` of `size` bytes without mounting anything: on a
/// disc or the image of one, on a FAT volume its files were copied to, or in
/// an image (`*.iso`) that lies on such a volume. Returns also what to call it.
pub fn find_file(dev: usize, path: &str, size: u64) -> Option<(String, Pieces)> {
    let mut head = vec![0u8; 4096];
    if block::read(dev, 0, &mut head) < 2048 { return None; }
    if let Some(at) = in_iso(Box::new(Disks), dev, path, size) { return Some((block::name(dev), at)); }
    if !fat_like(&head) || ntfs::probe(&head) { return None; }
    let mut f = Fat::open(dev, &head).ok()?;
    let list = |f: &mut Fat, clus: u32| -> Vec<Ent> {
        let Ok(d) = f.read_dir_bytes(clus) else { return Vec::new() };
        let cs = f.cs;
        match f.ex.as_mut() { Some(x) => parse_exdir(&d, cs, &mut x.contig), None => parse_dir(&d) }
    };
    let whole = |f: &mut Fat, e: &Ent| -> Option<Pieces> {
        let at: Pieces = f.where_is(e.clus, 0, e.size as usize).into_iter().map(|(at, off, k)| (at as u64, off, k as u64)).collect();
        (at.last().map_or(0, |p| p.0 + p.2) == e.size).then_some(at)
    };
    let root = f.root_clus;
    let (mut at, mut names) = (root, path.split('/').filter(|n| !n.is_empty()).peekable());
    while let Some(n) = names.next() {
        let Some(e) = list(&mut f, at).into_iter().find(|e| e.name.eq_ignore_ascii_case(n)) else { break };
        if names.peek().is_some() { if e.attr & 0x10 == 0 { break; } at = e.clus; }
        else if e.size == size { return whole(&mut f, &e).map(|p| (block::name(dev), p)); }
    }
    // (in the volume itself and in its folders)
    let mut dirs = vec![root];
    let mut first = true;
    while let Some(d) = dirs.pop() {
        for e in list(&mut f, d) {
            if e.attr & 0x10 != 0 { if first && !e.name.starts_with('.') { dirs.push(e.clus); } continue; }
            if e.size < size || !e.name.to_ascii_lowercase().ends_with(".iso") { continue; }
            let Some(at) = whole(&mut f, &e) else { continue };
            let Some(p) = in_iso(Box::new(Within { dev, at: at.clone() }), dev, path, size) else { continue };
            // the places in the image, as places on the device
            let mut out = Pieces::new();
            for (from, to, n) in p {
                let mut done = 0;
                while done < n {
                    let q = at.get(at.partition_point(|q| q.0 + q.2 <= to + done))?;
                    let k = (q.2 - (to + done - q.0)).min(n - done);
                    out.push((from + done, q.1 + to + done - q.0, k));
                    done += k;
                }
            }
            return Some((format!("{} ({})", block::name(dev), e.name), out));
        }
        first = false;
    }
    None
}
/// Does it begin like a FAT volume? (Behind it may be what a disk held before.)
fn fat_like(head: &[u8]) -> bool { head[510] == 0x55 && head[511] == 0xAA && (&head[3..11] == b"EXFAT   " || &head[82..87] == b"FAT32" || &head[54..57] == b"FAT") }

fn le16(b: &[u8], o: usize) -> u16 { u16::from_le_bytes([b[o], b[o + 1]]) }
fn le32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]) }

// ------------------------------------------------------------ public interface

/// Probe `dev` and build the root node of a volume. `fstype` "" or "auto"
/// detects the filesystem. Returns the root node, the type mounted and what
/// keeps it mounted. A device that is mounted already (perhaps in another
/// namespace) is shown again, with the options it has.
pub fn mount(dev: usize, target: &str, fstype: &str, opts: Opts) -> Result<(Arc<Node>, &'static str, Arc<Volume>), i64> {
    let want_fat = matches!(fstype, "vfat" | "msdos" | "fat" | "fat32" | "fat16" | "fat12" | "exfat");
    let want_ext = matches!(fstype, "ext2" | "ext3" | "ext4");
    let want_ntfs = matches!(fstype, "ntfs" | "ntfs3" | "ntfs-3g");
    let want_xfs = fstype == "xfs";
    let want_btrfs = fstype == "btrfs";
    let want_disc = matches!(fstype, "iso9660" | "udf");
    let want_squash = fstype == "squashfs";
    if !(want_squash || want_disc || want_fat || want_ext || want_ntfs || want_xfs || want_btrfs || fstype.is_empty() || fstype == "auto" || fstype == "none") { return Err(-19); }
    if crate::mm::swap::uses_all(dev) || block::dm::holds(dev) { return Err(-16); }
    if let Some(v) = VOLS.lock().iter().find(|v| v.on(dev) && v.opts.sub == opts.sub) {
        let (fat, ntfs, xfs, btrfs) = (matches!(v.be, Backend::Fat(_)), v.fstype == "ntfs", v.fstype == "xfs", v.fstype == "btrfs");
        let ro = opts.ro || matches!(&v.be, Backend::Disk(d) if d.read_only());
        // as another type, or read-only and writable at once: EBUSY
        let held = v.held.upgrade().filter(|_| !((want_disc || want_squash) && fstype != v.fstype || want_fat && !fat || want_ext && !v.fstype.starts_with("ext") || want_ntfs && !ntfs || want_xfs && !xfs || want_btrfs && !btrfs) && v.opts.ro == ro).ok_or(-16i64)?;
        return Ok((v.root.clone(), v.fstype, held));
    }
    // a write-protected disk mounts read-only or not at all (EACCES, as mount(2) on Linux)
    if !opts.ro && block::read_only(dev) { return Err(-13); }
    let mut head = vec![0u8; 4096];
    if block::read(dev, 0, &mut head) < 2048 { return Err(-5); }
    let is_ext = le16(&head, 1024 + 56) == 0xEF53;
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let fail = |e| { crate::klog!("mount: {}: {}", block::name(dev), e); -22i64 };
    let is_ntfs = ntfs::probe(&head);
    let any = !(want_squash || want_disc || want_fat || want_ext || want_ntfs || want_xfs || want_btrfs);
    let mut more = Vec::new();
    // (only read here)
    let reader: Option<Box<dyn Reader>> = if want_squash || any && squashfs::probe(&head) { Some(Box::new(squashfs::Squash::mount(Box::new(Disks), dev).map_err(fail)?)) }
        else if want_xfs || any && xfs::probe(&head) { Some(Box::new(xfs::Xfs::mount(Box::new(Disks), dev).map_err(fail)?)) }
        else if want_btrfs || any && !is_ext && !is_ntfs && btrfs::probe(&Disks, dev) { let f = btrfs::Btrfs::mount(Box::new(Disks), dev, &opts.sub).map_err(fail)?; more = f.disks(); Some(Box::new(f)) }
        else if let Some(t) = if want_disc { Some(fstype) } else if any && !is_ext && !is_ntfs && !fat_like(&head) { disc(dev) } else { None } {
            if t == "udf" { Some(Box::new(udf::Udf::mount(Box::new(Disks), dev).map_err(fail)?)) } else { Some(Box::new(iso9660::Iso::mount(Box::new(Disks), dev, block::cd::session(dev)).map_err(fail)?)) }
        } else { None };
    let (be, name, ro, root, label) = if let Some(r) = reader {
        let name = r.name();
        let (d, root) = diskroot::open(id, Box::new(ReadOnly::new(dev, r))).map_err(fail)?;
        (Backend::Disk(d), name, true, root, String::from(if opts.ro { "" } else { "it can only be read" }))
    } else if want_ext || want_ntfs || (!want_fat && (is_ext || is_ntfs)) {
        let fs: Box<dyn DiskFs> = if want_ntfs || !want_ext && is_ntfs {
            Box::new(ntfs::Ntfs::mount(dev, ntfs::Owner { uid: opts.uid, gid: opts.gid, fmask: opts.fmask, dmask: opts.dmask }).map_err(fail)?)
        } else { Box::new(ext2::Fs::mount(dev).map_err(fail)?) };
        let (name, only) = (fs.name(), fs.read_only());
        let (d, root) = diskroot::open(id, fs).map_err(fail)?;
        (Backend::Disk(d), name, opts.ro || only, root, String::from(if only && !opts.ro { "it cannot be written" } else { "" }))
    } else {
        let f = Fat::open(dev, &head).map_err(fail)?;
        let root = Node::new_dir(0o777 & !opts.dmask, opts.uid, opts.gid);
        {
            let mut g = root.inner.lock();
            g.vol = id;
            g.loaded = false;
            g.saved_ver = g.ver;
            g.dirty_from = CLEAN;
            g.disk = f.root_clus;
        }
        let (name, label) = (if f.is_ex() { "exfat" } else { "vfat" }, f.describe());
        (Backend::Fat(f), name, opts.ro, root, label)
    };
    let opts = Opts { ro, ..opts };
    crate::klog!("mount: {} on {} type {} ({}{})", block::name(dev), target, name, if ro { "ro" } else { "rw" }, if label.is_empty() { String::new() } else { format!(", {}", label) });
    let held = Volume::new(id);
    BLOCKS[id as usize % 64].store(match &be { Backend::Fat(f) => f.cs as u32, Backend::Disk(d) => d.space().bs as u32 }, core::sync::atomic::Ordering::Relaxed);
    VOLS.lock().push(Vol { id, dev, target: target.to_string(), opts, root: root.clone(), be, seen: BTreeSet::new(), broken: false, fstype: name, more, held: Arc::downgrade(&held) });
    Ok((root, name, held))
}

/// Is a file system of the device in use?
pub fn in_use(dev: usize) -> bool { VOLS.lock().iter().any(|v| v.on(dev)) || diskroot::on_device(dev) }

/// The last mount of a volume is gone: write back and forget it.
pub fn umount(vol: u16) {
    let mut vols = VOLS.lock();
    let Some(i) = vols.iter().position(|v| v.id == vol) else { return };
    let mut v = vols.remove(i);
    drop(vols);
    super::notify::unmounted(|n| n.inner.lock().vol == vol);
    if let Err(e) = sync_vol(&mut v) { crate::klog!("\x1b[31mumount: {}: {}\x1b[0m", v.target, e); }
    if let Backend::Disk(d) = &v.be { d.close(); }
    super::room::forget(vol);
    block::flush(v.dev);
    block::loops::idle(v.dev);
}

/// A USB disk was plugged in: mount a FAT or ext volume on /media/<label>.
pub fn automount(dev: usize) {
    let mut head = vec![0u8; 2048];
    if block::read(dev, 0, &mut head) < 2048 { return; }
    let text = |b: &[u8]| String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).trim().to_string();
    let label = if ntfs::probe(&head) { String::new() } else if xfs::probe(&head) { text(&head[108..120]) } else if btrfs::probe(&Disks, dev) {
        // (one of several disks: whoever wants it mounts it when all are there)
        match btrfs::alone(&Disks, dev) { Some(l) => l, None => return }
    } else if le16(&head, 1024 + 56) == 0xEF53 {
        let l = &head[1024 + 120..1024 + 136];
        String::from_utf8_lossy(&l[..l.iter().position(|&c| c == 0).unwrap_or(16)]).trim().to_string()
    } else if &head[3..11] == b"EXFAT   " {
        String::new() // named after the volume label once mounted (below)
    } else if let Some(t) = if fat_like(&head) { None } else { disc(dev) } {
        // (the system's own image is not a disc somebody put in)
        if t == "iso9660" && (!block::name(dev).starts_with("sr") || own_image(dev)) { return; }
        if t == "udf" { udf::Udf::mount(Box::new(Disks), dev).map_or(String::new(), |f| f.label().to_string()) } else { iso9660::Iso::mount(Box::new(Disks), dev, block::cd::session(dev)).map_or(String::new(), |f| f.label().to_string()) }
    } else if le16(&head, 11).is_power_of_two() && le16(&head, 11) >= 512 && head[13] != 0 {
        let off = if le16(&head, 22) == 0 { 71 } else { 43 };
        let l = core::str::from_utf8(&head[off..off + 11]).unwrap_or("").trim().to_string();
        if l == "NO NAME" { String::new() } else { l }
    } else { return };
    let base: String = if label.is_empty() { block::name(dev) } else { label.chars().map(|c| if c == '/' || c.is_control() { '_' } else { c }).collect() };
    let mut target = format!("/media/{}", base);
    let mut k = 1;
    while super::vfs::is_mountpoint(&target) { k += 1; target = format!("/media/{}_{}", base, k); }
    if super::vfs::mkdir_p(&target, 0o755, 0, 0).is_err() { return; }
    let source = format!("/dev/{}", block::name(dev));
    let opts = Opts { ro: block::read_only(dev), uid: 0, gid: 0, fmask: 0, dmask: 0, sub: String::new() };
    match mount(dev, &target, "", opts) {
        Ok((root, name, held)) => {
            // (not mounted: dropping it ends the volume)
            let mnt = super::mount::Mnt::volume(root, held, name, &source, super::mount::NOSUID | super::mount::NODEV);
            if super::vfs::mount_node(&target, mnt).is_ok() {
                crate::klog!("disk: {} mounted on {} (safely remove with: umount {})", source, target, target);
            }
        }
        Err(_) => { let _ = super::vfs::unlink(&target, true); }
    }
}

/// The table of a FAT volume, which can be many megabytes long: the others use the kernel meanwhile.
fn table(dev: usize, at: u64, into: &mut [u8]) -> bool {
    let n = into.len();
    if crate::arch::smp::may_leave() && block::read_unlocked(dev, &[(0, at, n)], &mut || (), &mut |o, b| into[o..o + b.len()].copy_from_slice(b)) { return true; }
    block::read(dev, at, into) == n as i64
}

/// The disk behind these block devices is gone: detach their volumes
/// (unsaved changes are lost, as on any system) and remove automount points.
pub fn device_gone(devs: &[usize]) {
    let gone: Vec<u16> = {
        // (of several disks: the others may have all there is)
        let gone = |v: &Vol| devs.contains(&v.dev);
        let mut vols = VOLS.lock();
        let ids = vols.iter().filter(|v| gone(v)).map(|v| v.id).collect();
        for v in vols.iter().filter(|v| gone(v)) { if let Backend::Disk(d) = &v.be { d.close(); } }
        vols.retain(|v| !gone(v));
        ids
    };
    // every mount of them, the last one first (namespaces keep theirs, empty)
    let targets: Vec<String> = super::vfs::MOUNTS.lock().iter().rev().filter(|m| m.mnt.vol().is_some_and(|v| gone.contains(&v))).map(|m| m.target.clone()).collect();
    for t in targets {
        let _ = super::vfs::umount(&t);
        crate::klog!("disk: {} detached (device removed)", t);
        if t.starts_with("/media/") { let _ = super::vfs::unlink(&t, true); }
    }
}

/// Write back one volume: a mount of it is gone, and its user may pull the
/// disk out now, whoever else still has it mounted.
pub fn flush(vol: u16) -> i64 {
    let mut vols = VOLS.lock();
    let Some(v) = vols.iter_mut().find(|v| v.id == vol) else { return 0 };
    let r = write_back(v);
    settle(v);
    r
}

/// Nothing is left in the journal: any system reads the disk as it is.
fn settle(v: &Vol) {
    if v.broken || v.opts.ro { return; }
    if let Backend::Disk(d) = &v.be { if !d.read_only() { d.settle(); } }
}

fn write_back(v: &mut Vol) -> i64 {
    if v.broken { return -5; }
    if v.opts.ro { return 0; }
    match sync_vol(v) {
        Ok(true) => { block::flush(v.dev); 0 }
        Ok(false) => 0,
        // (room can be made: it is tried again)
        Err("no space left") => -28,
        Err(e) => { v.broken = true; crate::klog!("\x1b[31m{}: cannot write the volume ({}); further changes stay in memory\x1b[0m", v.target, e); -5 }
    }
}

/// sync(2), for whoever may sleep: what changed goes to the disks in pieces,
/// and is waited for while others use the kernel.
pub fn sync_gently() {
    let t0 = crate::arch::pit::uptime_ms();
    // (somebody may be adding all the time: the rest at once, then)
    while crate::arch::pit::uptime_ms() - t0 < 10_000 && (super::diskroot::fed() || super::diskroot::piece(None)) { block::nap(); super::diskroot::relieve(); }
    let l: Vec<(u16, Arc<super::diskroot::Disk>)> = VOLS.lock().iter().filter(|v| !v.broken && !v.opts.ro).filter_map(|v| match &v.be { Backend::Disk(d) if d.dirty() => Some((v.id, d.clone())), _ => None }).collect();
    for (id, d) in l {
        if d.write(super::diskroot::What::All) != 0 { continue; } // (`write_back` tries again, and tells)
        if let Some(n) = d.under_way() { while super::diskroot::landed(id, n).is_none() { block::nap(); } }
    }
    // FAT: the contents of files first, a little at a time
    let l: Vec<(u16, usize)> = VOLS.lock().iter().filter(|v| !v.broken && !v.opts.ro && matches!(v.be, Backend::Fat(_))).map(|v| (v.id, v.dev)).collect();
    for (id, dev) in l { contents(id, dev); }
    block::rest();
    sync_all();
    block::rest();
}

/// fsync of a file on such a disk.
pub fn flush_gently(vol: u16) -> i64 {
    // (a name of its own: in the head of the `if let` the lock would be held to its end)
    let dev = VOLS.lock().iter().find(|v| v.id == vol && !v.broken && !v.opts.ro && matches!(v.be, Backend::Fat(_))).map(|v| v.dev);
    if let Some(dev) = dev { contents(vol, dev); block::rest(); }
    flush(vol)
}

/// Write what is new in the files of a FAT volume, in pieces, with others at
/// the kernel in between. The directories come afterwards.
fn contents(vol: u16, dev: usize) {
    const STEP: usize = 512 << 10;
    let root = match VOLS.lock().iter().find(|v| v.id == vol) { Some(v) => v.root.clone(), None => return };
    let (mut todo, mut files) = (vec![root], Vec::new());
    while let Some(n) = todo.pop() {
        let (dir, new) = { let g = n.inner.lock(); (matches!(g.kind, Kind::Dir(_)) && g.loaded, matches!(g.kind, Kind::File(_)) && g.vol == vol && g.loaded && g.dirty_from != CLEAN) };
        if dir { todo.extend(super::vfs::entries(&n).into_iter().map(|e| e.1)); } else if new { files.push(n); }
    }
    let mut some = 0;
    for n in files {
        loop {
            while block::busy(dev) { block::nap(); }
            let mut vols = VOLS.lock();
            let Some(v) = vols.iter_mut().find(|v| v.id == vol && !v.broken && !v.opts.ro) else { return };
            let Backend::Fat(f) = &mut v.be else { return };
            let mut g = n.inner.lock();
            // (gone meanwhile, or written by somebody else)
            if g.vol != vol || !g.loaded || g.nlink == 0 || g.dirty_from == CLEAN { break; }
            let (disk, from) = (g.disk, if g.disk == 0 { 0 } else { g.dirty_from.min(g.disk_size as usize) });
            let Kind::File(data) = &g.kind else { break };
            let len = data.len();
            let step = STEP.max(f.cs);
            let to = (from / step + 1) * step;
            // (what goes wrong is told by the sync that comes)
            let Ok(start) = f.write_some(disk, data, from, to.min(len)) else { return };
            g.disk = start;
            g.disk_size = if to >= len { len as u64 } else { g.disk_size.max(to as u64) };
            g.dirty_from = if to >= len { CLEAN } else { to };
            for c in f.emptied.drain(..) { v.seen.remove(&c); }
            if start != 0 { v.seen.insert(start); }
            drop(g); drop(vols);
            some += to.min(len) - from.min(len);
            if some >= STEP { some = 0; block::nap(); }
            if to >= len { break; }
        }
    }
}

/// The same at once: for the kernel itself.
pub fn sync_all() {
    let Some(mut vols) = VOLS.try_lock() else { return };
    for v in vols.iter_mut() { write_back(v); }
}

/// MS_REMOUNT of a volume.
pub fn remount(vol: u16, ro: bool) -> Result<(), i64> {
    let mut vols = VOLS.lock();
    let Some(v) = vols.iter_mut().find(|v| v.id == vol) else { return Err(-22) };
    if v.opts.ro == ro { return Ok(()); }
    if !ro { if matches!(&v.be, Backend::Disk(d) if d.read_only()) || block::read_only(v.dev) { return Err(-30); } }
    else if let Err(e) = sync_vol(v) { crate::klog!("\x1b[31mremount: {}: {}\x1b[0m", v.target, e); return Err(-5); }
    if ro { settle(v); }
    v.opts.ro = ro;
    Ok(())
}

/// Options of a volume for /proc/mounts: read-only, and what is special to
/// its type.
pub fn mount_opts(vol: u16) -> (bool, String) {
    match VOLS.lock().iter().find(|v| v.id == vol) {
        Some(v) if matches!(v.be, Backend::Fat(_)) || v.fstype == "ntfs" => (v.opts.ro, format!(",uid={},gid={},fmask={:04o},dmask={:04o}", v.opts.uid, v.opts.gid, v.opts.fmask, v.opts.dmask)),
        Some(v) if v.fstype == "btrfs" && !v.opts.sub.is_empty() => (v.opts.ro, format!(",{}={}", if v.opts.sub.starts_with('/') { "subvol" } else { "subvolid" }, v.opts.sub)),
        Some(v) => (v.opts.ro, String::new()),
        None => (true, String::new()), // its disk was removed
    }
}

/// Is `vol` mounted read-only (or gone)?
pub fn read_only(vol: u16) -> bool {
    if vol == super::overlay::OVERLAY || super::fuse::is(vol) { return false; } // (its mount says so)
    VOLS.lock().iter().find(|v| v.id == vol).map(|v| v.opts.ro).unwrap_or(true)
}

/// FAT volumes hold only files and directories.
pub fn allows(vol: u16, kind: &Kind) -> bool {
    match kind {
        Kind::File(_) | Kind::Dir(_) => true,
        _ => !VOLS.lock().iter().any(|v| v.id == vol && matches!(v.be, Backend::Fat(_))),
    }
}

/// statfs: (magic, block size, blocks, free blocks, files, free files)
pub fn statfs(vol: u16) -> Option<(i64, u64, u64, u64, u64, u64)> {
    let vols = VOLS.lock();
    let v = vols.iter().find(|v| v.id == vol)?;
    match &v.be {
        Backend::Fat(f) => Some((if f.is_ex() { 0x2011_BAB0 } else { 0x4d44 }, f.cs as u64, f.clusters as u64, f.free as u64, 0, 0)),
        Backend::Disk(d) => { let x = d.space(); Some((d.magic(), x.bs, x.blocks, x.free, x.inodes, x.free_inodes)) }
    }
}

static BLOCKS: [core::sync::atomic::AtomicU32; 64] = [const { core::sync::atomic::AtomicU32::new(4096) }; 64];
/// The size that suits reads and writes best (st_blksize).
pub fn block_size(vol: u16) -> i64 {
    if vol >= super::overlay::OVERLAY || super::fuse::is(vol) { return 4096; }
    BLOCKS[vol as usize % 64].load(core::sync::atomic::Ordering::Relaxed).max(512) as i64
}

/// The largest file it can hold.
pub fn largest(vol: u16) -> u64 {
    if VOLS.lock().iter().any(|v| v.id == vol && matches!(&v.be, Backend::Fat(f) if !f.is_ex())) { u32::MAX as u64 } else { i64::MAX as u64 }
}

// ------------------------------------------------------------ loading

pub fn load(node: &Node) {
    let (vol, disk, is_dir, size) = {
        let g = node.inner.lock();
        if g.loaded { return; }
        (g.vol, g.disk, matches!(g.kind, Kind::Dir(_)), g.disk_size)
    };
    let mut vols = VOLS.lock();
    let Some(v) = vols.iter_mut().find(|v| v.id == vol) else { drop(vols); node.inner.lock().loaded = true; return };
    let (uid, gid, fmode, dmode) = (v.opts.uid, v.opts.gid, 0o666 & !v.opts.fmask, 0o777 & !v.opts.dmask);
    if is_dir {
        let mut map = BTreeMap::new();
        let res: R<()> = match &mut v.be {
            Backend::Fat(f) => (|| {
                let data = f.read_dir_bytes(disk)?;
                let cs = f.cs;
                let ents = match f.ex.as_mut() { Some(x) => parse_exdir(&data, cs, &mut x.contig), None => parse_dir(&data) };
                for e in ents {
                    let n = if e.attr & 0x10 != 0 { Node::new_dir(dmode, uid, gid) } else { Node::new(Kind::File(Vec::new()), if e.attr & 1 != 0 { fmode & !0o222 } else { fmode }, uid, gid) };
                    {
                        let mut g = n.inner.lock();
                        g.vol = vol;
                        g.disk = e.clus;
                        g.disk_size = if e.attr & 0x10 != 0 { 0 } else { e.size };
                        g.loaded = e.attr & 0x10 == 0 && e.size == 0;
                        g.t = super::vfs::Times::secs(e.mtime);
                        g.dirty_from = CLEAN;
                        g.saved_ver = g.ver;
                    }
                    if e.clus != 0 { v.seen.insert(e.clus); }
                    map.insert(e.name, n);
                }
                Ok(())
            })(),
            Backend::Disk(_) => Ok(()),
        };
        drop(vols);
        if let Err(e) = res { crate::klog!("\x1b[31mvolume: cannot read a directory: {}\x1b[0m", e); }
        let mut g = node.inner.lock();
        if let Kind::Dir(m) = &mut g.kind { for (k, n) in map { m.entry(k).or_insert(n); } }
        g.loaded = true;
    } else if size >= 1 << 20 {
        drop(vols);
        let obj = Arc::new(crate::mm::shm::ShmObj::paged(page_in, (vol as u64) << 40 | disk as u64, size).placed(place));
        crate::fs::diskroot::register(&obj);
        let mut g = node.inner.lock();
        g.kind = Kind::Shm(obj);
        g.loaded = true;
        g.dirty_from = CLEAN;
    } else {
        let res = match &mut v.be {
            Backend::Fat(f) => f.read_chain(disk, size as usize),
            Backend::Disk(_) => Err("not a FAT volume"),
        };
        drop(vols);
        let mut g = node.inner.lock();
        match res {
            Ok(d) => { if let Kind::File(f) = &mut g.kind { *f = d; } g.loaded = true; g.dirty_from = CLEAN; }
            Err(e) => crate::klog!("\x1b[31mvolume: cannot read a file: {}\x1b[0m", e),
        }
    }
}

/// Pager of large files on volumes: key = volume << 40 | inode or first cluster.
fn page_in(key: u64, idx: u64, buf: &mut [u8]) -> bool {
    let vol = (key >> 40) as u16;
    let d = (key & 0xff_ffff_ffff) as u32;
    let mut vols = VOLS.lock();
    let Some(v) = vols.iter_mut().find(|v| v.id == vol) else { return false };
    let r = match &mut v.be {
        Backend::Fat(f) => f.read_pages(d, idx, buf),
        Backend::Disk(_) => Err("not a FAT volume"),
    };
    if let Err(e) = r { crate::klog!("\x1b[31mvolume: read error on /dev/{}: {}\x1b[0m", block::name(v.dev), e); }
    r.is_ok()
}

/// Where its pages are on the disk.
fn place(key: u64, idx: u64, n: usize) -> Option<(usize, Vec<(usize, u64, usize)>)> {
    let mut vols = VOLS.lock();
    let v = vols.iter_mut().find(|v| v.id == (key >> 40) as u16)?;
    let Backend::Fat(f) = &mut v.be else { return None };
    Some((v.dev, f.where_is((key & 0xff_ffff_ffff) as u32, idx, n * 4096)))
}

/// A large file on a FAT volume is about to change: those are written whole,
/// so its pages become plain file data again. False when memory is short.
pub fn unpage(g: &mut super::vfs::Inner) -> bool {
    if g.vol == 0 || g.on_disk { return true; }
    let Kind::Shm(o) = &g.kind else { return true };
    if !o.is_paged() { return true; }
    let size = o.size() as usize;
    let d = o.to_vec();
    if d.len() != size { return false; }
    g.kind = Kind::File(d);
    g.dirty_from = CLEAN;
    true
}

// ------------------------------------------------------------ FAT

struct Fat {
    dev: usize,
    cs: usize,
    bps: usize,
    fat_start: u64,
    fat_bytes: usize,
    nfats: usize,
    root_start: u64,
    root_bytes: usize,
    data_start: u64,
    clusters: u32,
    bits: u8,
    /// FAT32 root directory cluster (0 on FAT12/16: fixed root region)
    root_clus: u32,
    fsinfo: u64,
    raw: Vec<u8>,
    dirty: BTreeSet<usize>,
    next_free: u32,
    free: u32,
    label: String,
    /// Cluster chain of the file read last (page cache reads).
    chain_cache: Option<(u32, Vec<u32>)>,
    /// First clusters of files that became empty: free already, and maybe
    /// somebody else's by now. `Vol::seen` must forget them.
    emptied: Vec<u32>,
    /// exFAT: allocation bitmap, up-case table, contiguous files
    ex: Option<alloc::boxed::Box<ExFat>>,
}

/// exFAT specifics. Clusters are allocated in the bitmap (the FAT only
/// links the clusters of fragmented files); files marked NoFatChain are one
/// contiguous run whose FAT entries mean nothing. FreeTNU writes every file
/// it changes with a FAT chain.
struct ExFat {
    bitmap: Vec<u8>,
    bitmap_clus: u32,
    bitmap_dirty: BTreeSet<usize>,
    upcase: Vec<u16>,
    /// NoFatChain files and directories: first cluster -> cluster count
    contig: BTreeMap<u32, u32>,
    /// the root directory's bitmap, up-case, label and GUID entries
    root_special: Vec<[u8; 32]>,
}

const EOC: u32 = 0x0FFF_FFFF;

impl Fat {
    fn open(dev: usize, b: &[u8]) -> R<Fat> {
        if &b[3..11] == b"EXFAT   " { return Fat::open_exfat(dev, b); }
        if ntfs::probe(b) { return Err("it is NTFS"); }
        let bps = le16(b, 11) as usize;
        let spc = b[13] as usize;
        let reserved = le16(b, 14) as u64;
        let nfats = b[16] as usize;
        let root_ent = le16(b, 17) as usize;
        let tot = if le16(b, 19) != 0 { le16(b, 19) as u64 } else { le32(b, 32) as u64 };
        let fatsz = if le16(b, 22) != 0 { le16(b, 22) as u64 } else { le32(b, 36) as u64 };
        if !matches!(bps, 512 | 1024 | 2048 | 4096) || spc == 0 || !spc.is_power_of_two() || nfats == 0 || reserved == 0 || fatsz == 0 || tot == 0 {
            return Err("not a FAT filesystem");
        }
        let root_secs = ((root_ent * 32 + bps - 1) / bps) as u64;
        let data_sec = reserved + nfats as u64 * fatsz + root_secs;
        if data_sec >= tot { return Err("damaged FAT boot sector"); }
        let clusters = ((tot - data_sec) / spc as u64) as u32;
        let bits = if clusters < 4085 { 12 } else if clusters < 65525 { 16 } else { 32 };
        let bps64 = bps as u64;
        let fat_bytes = (fatsz * bps64) as usize;
        let need = match bits { 12 => (clusters as usize + 2) * 3 / 2 + 2, 16 => (clusters as usize + 2) * 2, _ => (clusters as usize + 2) * 4 };
        if need > fat_bytes + 2 { return Err("damaged FAT (table too small)"); }
        let mut raw = Vec::new();
        if raw.try_reserve_exact(fat_bytes).is_err() { return Err("out of memory for the FAT"); }
        raw.resize(fat_bytes, 0);
        if !table(dev, reserved * bps64, &mut raw) { return Err("cannot read the FAT"); }
        let lab_off = if bits == 32 { 71 } else { 43 };
        let label = core::str::from_utf8(&b[lab_off..lab_off + 11]).unwrap_or("").trim().to_string();
        let mut f = Fat {
            dev, cs: spc * bps, bps, fat_start: reserved * bps64, fat_bytes, nfats,
            root_start: (reserved + nfats as u64 * fatsz) * bps64, root_bytes: root_secs as usize * bps,
            data_start: data_sec * bps64, clusters, bits,
            root_clus: if bits == 32 { le32(b, 44) } else { 0 },
            fsinfo: if bits == 32 && le16(b, 48) != 0 && le16(b, 48) != 0xFFFF { le16(b, 48) as u64 * bps64 } else { 0 },
            raw, dirty: BTreeSet::new(), next_free: 2, free: 0,
            label: if label == "NO NAME" { String::new() } else { label },
            chain_cache: None, emptied: Vec::new(), ex: None,
        };
        f.free = (2..clusters + 2).filter(|&c| f.get(c) == 0).count() as u32;
        Ok(f)
    }

    fn open_exfat(dev: usize, b: &[u8]) -> R<Fat> {
        let bps_shift = b[108] as u32;
        let spc_shift = b[109] as u32;
        if !(9..=12).contains(&bps_shift) || bps_shift + spc_shift > 25 { return Err("damaged exFAT boot sector"); }
        let bps = 1usize << bps_shift;
        let cs = bps << spc_shift;
        let fat_off = le32(b, 80) as u64 * bps as u64;
        let fat_len = le32(b, 84) as u64 * bps as u64;
        let heap = le32(b, 88) as u64 * bps as u64;
        let clusters = le32(b, 92);
        let root = le32(b, 96);
        let nfats = b[110].max(1) as usize;
        let fat_bytes = ((clusters as u64 + 2) * 4).min(fat_len) as usize;
        if clusters == 0 || root < 2 || fat_bytes < (clusters as usize + 2) * 4 { return Err("damaged exFAT boot sector"); }
        let mut raw = Vec::new();
        if raw.try_reserve_exact(fat_bytes).is_err() { return Err("out of memory for the FAT"); }
        raw.resize(fat_bytes, 0);
        if !table(dev, fat_off, &mut raw) { return Err("cannot read the FAT"); }
        let mut f = Fat {
            dev, cs, bps, fat_start: fat_off, fat_bytes, nfats: 1.min(nfats), root_start: 0, root_bytes: 0,
            data_start: heap, clusters, bits: 32, root_clus: root, fsinfo: 0, raw, dirty: BTreeSet::new(),
            next_free: 2, free: 0, label: String::new(), chain_cache: None, emptied: Vec::new(),
            ex: Some(alloc::boxed::Box::new(ExFat { bitmap: Vec::new(), bitmap_clus: 0, bitmap_dirty: BTreeSet::new(), upcase: Vec::new(), contig: BTreeMap::new(), root_special: Vec::new() })),
        };
        // the root directory: bitmap (0x81), up-case table (0x82), label (0x83)
        let rootd = f.read_dir_bytes(root)?;
        let (mut bm, mut up) = (None, None);
        let mut special = Vec::new();
        for e in rootd.chunks_exact(32) {
            if e[0] == 0 { break; }
            match e[0] {
                0x81 if e[1] & 1 == 0 => bm = Some((le32(e, 20), u64::from_le_bytes(e[24..32].try_into().unwrap()))),
                0x82 => up = Some((le32(e, 20), u64::from_le_bytes(e[24..32].try_into().unwrap()))),
                0x83 => {
                    let n = (e[1] as usize).min(11);
                    let u: Vec<u16> = (0..n).map(|i| le16(e, 2 + i * 2)).collect();
                    f.label = char::decode_utf16(u).map(|r| r.unwrap_or('?')).collect();
                }
                _ => {}
            }
            if matches!(e[0], 0x81 | 0x82 | 0x83 | 0xA0) { let mut x = [0u8; 32]; x.copy_from_slice(e); special.push(x); }
        }
        let (bm_clus, bm_len) = bm.ok_or("exFAT without an allocation bitmap")?;
        let bm_need = (clusters as usize + 7) / 8;
        if (bm_len as usize) < bm_need { return Err("damaged exFAT allocation bitmap"); }
        let bm_clusters = ((bm_len as usize + cs - 1) / cs) as u32;
        // bitmap and up-case table are contiguous (their FAT entries may be unset)
        let read_run = |f: &Fat, c: u32, len: usize| -> R<Vec<u8>> {
            let mut d = vec![0u8; ((len + cs - 1) / cs).max(1) * cs];
            if block::read(f.dev, f.off(c), &mut d) != d.len() as i64 { return Err("I/O error"); }
            d.truncate(len);
            Ok(d)
        };
        let bitmap = read_run(&f, bm_clus, bm_need)?;
        let mut upcase: Vec<u16> = (0..=0xFFFFu32).map(|c| c as u16).collect();
        if let Some((uc, ul)) = up {
            let t = read_run(&f, uc, (ul as usize).min(256 * 1024))?;
            let mut i = 0usize;
            let mut c = 0usize;
            while i + 1 < t.len() && c < 0x10000 {
                let v = le16(&t, i);
                i += 2;
                if v == 0xFFFF && i + 1 < t.len() { c += le16(&t, i) as usize; i += 2; continue; }
                upcase[c] = v;
                c += 1;
            }
        }
        {
            let ex = f.ex.as_mut().unwrap();
            ex.bitmap = bitmap;
            ex.bitmap_clus = bm_clus;
            ex.upcase = upcase;
            ex.root_special = special;
            ex.contig.insert(bm_clus, bm_clusters);
        }
        f.free = (0..clusters).filter(|&i| f.ex.as_ref().unwrap().bitmap[i as usize / 8] & (1 << (i % 8)) == 0).count() as u32;
        Ok(f)
    }

    fn is_ex(&self) -> bool { self.ex.is_some() }

    fn bit(&self, c: u32) -> bool {
        let i = (c - 2) as usize;
        self.ex.as_ref().map_or(false, |e| e.bitmap[i / 8] & (1 << (i % 8)) != 0)
    }

    fn set_bit(&mut self, c: u32, on: bool) {
        let bps = self.bps;
        let Some(e) = self.ex.as_mut() else { return };
        let i = (c - 2) as usize;
        let was = e.bitmap[i / 8] & (1 << (i % 8)) != 0;
        if was == on { return; }
        if on { e.bitmap[i / 8] |= 1 << (i % 8); } else { e.bitmap[i / 8] &= !(1 << (i % 8)); }
        e.bitmap_dirty.insert(i / 8 / bps);
        if on { self.free = self.free.saturating_sub(1); } else { self.free += 1; }
    }

    fn describe(&self) -> String {
        let cl = if self.cs >= 1024 { format!("{} KiB", self.cs / 1024) } else { format!("{} B", self.cs) };
        let kind = if self.is_ex() { String::from("exFAT") } else { format!("FAT{}", self.bits) };
        let mut s = format!("{}, {} clusters, {} MiB free", kind, cl, self.free as u64 * self.cs as u64 >> 20);
        if !self.label.is_empty() { s.push_str(&format!(", label '{}'", self.label)); }
        s
    }

    fn get(&self, n: u32) -> u32 {
        let n = n as usize;
        let v = match self.bits {
            12 => { let o = n * 3 / 2; let w = le16(&self.raw, o) as u32; if n & 1 != 0 { w >> 4 } else { w & 0xFFF } }
            16 => le16(&self.raw, n * 2) as u32,
            _ if self.ex.is_some() => { let v = le32(&self.raw, n * 4); return if v >= 0xFFFF_FFF7 { EOC } else { v }; }
            _ => le32(&self.raw, n * 4) & 0x0FFF_FFFF,
        };
        let eoc_min = match self.bits { 12 => 0xFF8, 16 => 0xFFF8, _ => 0x0FFF_FFF8 };
        if v >= eoc_min { EOC } else { v }
    }

    fn set(&mut self, n: u32, val: u32) {
        self.chain_cache = None;
        let old = self.get(n);
        let n = n as usize;
        match self.bits {
            12 => {
                let o = n * 3 / 2;
                let v = val.min(0xFFF) as u16;
                let w = le16(&self.raw, o);
                let w = if n & 1 != 0 { (w & 0x000F) | (v << 4) } else { (w & 0xF000) | v };
                self.raw[o..o + 2].copy_from_slice(&w.to_le_bytes());
                self.dirty.insert(o / self.bps);
                self.dirty.insert((o + 1) / self.bps);
            }
            16 => { self.raw[n * 2..n * 2 + 2].copy_from_slice(&(val.min(0xFFFF) as u16).to_le_bytes()); self.dirty.insert(n * 2 / self.bps); }
            _ if self.ex.is_some() => {
                let v = if val == EOC { 0xFFFF_FFFF } else { val };
                self.raw[n * 4..n * 4 + 4].copy_from_slice(&v.to_le_bytes());
                self.dirty.insert(n * 4 / self.bps);
                return; // free space is counted in the bitmap
            }
            _ => {
                let keep = le32(&self.raw, n * 4) & 0xF000_0000;
                self.raw[n * 4..n * 4 + 4].copy_from_slice(&(keep | (val & 0x0FFF_FFFF)).to_le_bytes());
                self.dirty.insert(n * 4 / self.bps);
            }
        }
        if old == 0 && val != 0 { self.free = self.free.saturating_sub(1); }
        if old != 0 && val == 0 { self.free += 1; }
    }

    fn valid(&self, c: u32) -> bool { c >= 2 && c < self.clusters + 2 }

    fn chain(&self, start: u32) -> Vec<u32> {
        if let Some(&n) = self.ex.as_ref().and_then(|e| e.contig.get(&start)) {
            return (start..start + n).filter(|&c| self.valid(c)).collect();
        }
        let mut v = Vec::new();
        let mut c = start;
        while self.valid(c) && v.len() <= self.clusters as usize {
            v.push(c);
            c = self.get(c);
        }
        v
    }

    fn alloc(&mut self) -> R<u32> {
        let total = self.clusters;
        if self.is_ex() {
            for i in 0..total {
                let c = 2 + (self.next_free - 2 + i) % total;
                if !self.bit(c) { self.set_bit(c, true); self.set(c, EOC); self.next_free = c; return Ok(c); }
            }
            return Err("no space left on the volume");
        }
        for i in 0..total {
            let c = 2 + (self.next_free - 2 + i) % total;
            if self.get(c) == 0 { self.set(c, EOC); self.next_free = c; return Ok(c); }
        }
        Err("no space left on the volume")
    }

    fn free_chain(&mut self, start: u32) {
        let ch = self.chain(start);
        if let Some(e) = self.ex.as_mut() { e.contig.remove(&start); }
        for c in ch { self.set(c, 0); self.set_bit(c, false); }
    }

    fn off(&self, c: u32) -> u64 { self.data_start + (c as u64 - 2) * self.cs as u64 }

    /// Runs of consecutive clusters: (first, count)
    fn runs(ch: &[u32]) -> Vec<(u32, usize)> {
        let mut r: Vec<(u32, usize)> = Vec::new();
        for &c in ch {
            match r.last_mut() { Some((s, n)) if *s + *n as u32 == c && *n < 256 => *n += 1, _ => r.push((c, 1)) }
        }
        r
    }

    /// Pages `idx..` of the file starting at cluster `start` (page cache).
    fn read_pages(&mut self, start: u32, idx: u64, buf: &mut [u8]) -> R<()> {
        buf.fill(0);
        for (at, off, k) in self.where_is(start, idx, buf.len()) {
            if block::read(self.dev, off, &mut buf[at..at + k]) != k as i64 { return Err("I/O error"); }
        }
        Ok(())
    }
    /// The places of `len` bytes from page `idx` on: (byte of these, byte of
    /// the device, how many), neighbouring clusters together.
    fn where_is(&mut self, start: u32, idx: u64, len: usize) -> Vec<(usize, u64, usize)> {
        let mut out = Vec::new();
        if self.chain_cache.as_ref().map_or(true, |c| c.0 != start) { self.chain_cache = Some((start, self.chain(start))); }
        let ch = &self.chain_cache.as_ref().unwrap().1;
        let mut pos = 0usize;
        let mut off = idx * 4096;
        while pos < len {
            let ci = (off / self.cs as u64) as usize;
            let Some(&c) = ch.get(ci) else { break };
            let within = (off % self.cs as u64) as usize;
            // consecutive clusters in one read
            let mut n = 1;
            while ci + n < ch.len() && ch[ci + n] == c + n as u32 && n * self.cs - within < len - pos { n += 1; }
            let k = (n * self.cs - within).min(len - pos);
            out.push((pos, self.off(c) + within as u64, k));
            pos += k;
            off += k as u64;
        }
        out
    }

    fn read_chain(&self, start: u32, len: usize) -> R<Vec<u8>> {
        let mut d = Vec::new();
        if d.try_reserve_exact(len).is_err() { return Err("out of memory"); }
        d.resize(len, 0);
        if len == 0 { return Ok(d); }
        let ch = self.chain(start);
        let mut pos = 0usize;
        for (c, n) in Fat::runs(&ch) {
            if pos >= len { break; }
            let want = (n * self.cs).min(len - pos);
            if block::read(self.dev, self.off(c), &mut d[pos..pos + want]) != want as i64 { return Err("I/O error"); }
            pos += want;
        }
        if pos < len { return Err("cluster chain shorter than the file"); }
        Ok(d)
    }

    /// A directory's raw entries (cluster 0 = FAT12/16 root region)
    fn read_dir_bytes(&self, clus: u32) -> R<Vec<u8>> {
        if clus == 0 {
            let mut d = vec![0u8; self.root_bytes];
            if block::read(self.dev, self.root_start, &mut d) != self.root_bytes as i64 { return Err("I/O error"); }
            return Ok(d);
        }
        let n = self.chain(clus).len().min(65536 * 32 / self.cs + 1);
        self.read_chain(clus, n * self.cs)
    }

    /// Write `data` as the contents of the chain starting at `start` (0 = new),
    /// rewriting from byte `from`. Returns the (possibly new) start cluster.
    fn write_chain(&mut self, start: u32, data: &[u8], from: usize) -> R<u32> { self.write_some(start, data, from, data.len()) }
    /// As `write_chain`, but only up to byte `to`; the clusters of the rest are taken.
    fn write_some(&mut self, start: u32, data: &[u8], from: usize, to: usize) -> R<u32> {
        let need = (data.len() + self.cs - 1) / self.cs;
        let mut ch = if start != 0 { self.chain(start) } else { Vec::new() };
        if need == 0 { if start != 0 { self.free_chain(start); self.emptied.push(start); } return Ok(0); }
        // exFAT: a contiguous (NoFatChain) file gets a real FAT chain
        if start != 0 && self.ex.as_mut().map_or(false, |e| e.contig.remove(&start).is_some()) {
            for w in ch.windows(2) { self.set(w[0], w[1]); }
            if let Some(&l) = ch.last() { self.set(l, EOC); }
        }
        let old_len = ch.len();
        if ch.len() > need {
            for &c in &ch[need..] { self.set(c, 0); self.set_bit(c, false); }
            ch.truncate(need);
            let last = ch[need - 1];
            self.set(last, EOC);
        }
        while ch.len() < need {
            let c = self.alloc()?;
            if let Some(&l) = ch.last() { self.set(l, c); }
            ch.push(c);
        }
        // clusters before `from` are unchanged unless they are new
        let (first, end) = ((from / self.cs).min(old_len).min(need), to.div_ceil(self.cs).min(need));
        let mut buf = Vec::new();
        let mut idx = first;
        for (c, n) in Fat::runs(&ch[first..end.max(first)]) {
            let s = idx * self.cs;
            let e = ((idx + n) * self.cs).min(data.len());
            buf.clear();
            buf.extend_from_slice(&data[s..e]);
            buf.resize(n * self.cs, 0);
            if block::write(self.dev, self.off(c), &buf) != buf.len() as i64 { return Err("I/O error"); }
            idx += n;
        }
        Ok(ch[0])
    }

    fn flush_fat(&mut self) -> R<()> {
        if let Some(e) = self.ex.as_mut() {
            let secs: Vec<usize> = core::mem::take(&mut e.bitmap_dirty).into_iter().collect();
            let (bc, bps) = (e.bitmap_clus, self.bps);
            let base = self.data_start + (bc as u64 - 2) * self.cs as u64;
            for sct in secs {
                let e = self.ex.as_ref().unwrap();
                let o = sct * bps;
                if o >= e.bitmap.len() { continue; }
                let end = (o + bps).min(e.bitmap.len());
                if block::write(self.dev, base + o as u64, &e.bitmap[o..end]) != (end - o) as i64 { return Err("I/O error writing the allocation bitmap"); }
            }
        }
        let secs: Vec<usize> = core::mem::take(&mut self.dirty).into_iter().collect();
        for s in secs {
            let o = s * self.bps;
            if o >= self.fat_bytes { continue; }
            let e = (o + self.bps).min(self.fat_bytes);
            for k in 0..self.nfats {
                let at = self.fat_start + (k * self.fat_bytes + o) as u64;
                if block::write(self.dev, at, &self.raw[o..e]) != (e - o) as i64 { return Err("I/O error writing the FAT"); }
            }
        }
        if self.fsinfo != 0 {
            let mut fi = [0u8; 512];
            if block::read(self.dev, self.fsinfo, &mut fi) == 512 && le32(&fi, 0) == 0x4161_5252 && le32(&fi, 484) == 0x6141_7272 {
                fi[488..492].copy_from_slice(&self.free.to_le_bytes());
                fi[492..496].copy_from_slice(&self.next_free.to_le_bytes());
                let _ = block::write(self.dev, self.fsinfo, &fi);
            }
        }
        Ok(())
    }
}

// ------------------------------------------------------------ FAT directories

struct Ent { name: String, attr: u8, clus: u32, size: u64, mtime: u64 }

fn fat_time_to_unix(t: u16, d: u16) -> u64 {
    if d == 0 { return 315_532_800; } // 1980-01-01
    let (y, m, day) = (1980 + (d >> 9) as i64, ((d >> 5) & 15).clamp(1, 12) as i64, (d & 31).max(1) as i64);
    let days = days_from_civil(y, m, day);
    (days * 86400 + ((t >> 11) as i64) * 3600 + (((t >> 5) & 63) as i64) * 60 + ((t & 31) as i64) * 2).max(0) as u64
}

fn unix_to_fat(ts: u64) -> (u16, u16) {
    let ts = ts.max(315_532_800);
    let days = (ts / 86400) as i64;
    let secs = ts % 86400;
    let (y, m, d) = civil_from_days(days);
    let y = (y - 1980).clamp(0, 127) as u16;
    let time = ((secs / 3600) as u16) << 11 | (((secs / 60) % 60) as u16) << 5 | ((secs % 60) / 2) as u16;
    (time, y << 9 | (m as u16) << 5 | d as u16)
}

fn sfn_checksum(n: &[u8]) -> u8 {
    let mut s = 0u8;
    for &c in &n[..11] { s = (if s & 1 != 0 { 0x80u8 } else { 0 }).wrapping_add(s >> 1).wrapping_add(c); }
    s
}

fn parse_dir(d: &[u8]) -> Vec<Ent> {
    let mut out = Vec::new();
    let mut lfn: Vec<u16> = Vec::new();
    let mut lfn_parts: Vec<Option<[u16; 13]>> = Vec::new();
    let mut lfn_sum = 0u8;
    for e in d.chunks_exact(32) {
        if e[0] == 0 { break; }
        if e[0] == 0xE5 { lfn_parts.clear(); continue; }
        let attr = e[11];
        if attr & 0x3F == 0x0F {
            let seq = (e[0] & 0x1F) as usize;
            if e[0] & 0x40 != 0 { lfn_parts = vec![None; seq]; lfn_sum = e[13]; }
            if seq >= 1 && seq <= lfn_parts.len() && e[13] == lfn_sum {
                let mut p = [0u16; 13];
                let offs = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
                for (i, &o) in offs.iter().enumerate() { p[i] = le16(e, o); }
                lfn_parts[seq - 1] = Some(p);
            }
            continue;
        }
        if attr & 0x08 != 0 { lfn_parts.clear(); continue; } // volume label
        let mut name = String::new();
        if !lfn_parts.is_empty() && lfn_parts.iter().all(|p| p.is_some()) && sfn_checksum(e) == lfn_sum {
            lfn.clear();
            for p in lfn_parts.iter().flatten() { for &c in p.iter() { if c == 0 || c == 0xFFFF { break; } lfn.push(c); } }
            name = char::decode_utf16(lfn.iter().copied()).map(|r| r.unwrap_or('\u{FFFD}')).collect();
        }
        lfn_parts.clear();
        if name.is_empty() {
            let mut base: Vec<u8> = e[0..8].to_vec();
            if base[0] == 0x05 { base[0] = 0xE5; }
            let lower = |v: &[u8], on: bool| -> String { v.iter().map(|&c| { let ch = c as char; if on { ch.to_ascii_lowercase() } else { ch } }).collect::<String>().trim_end().to_string() };
            let b = lower(&base, e[12] & 0x08 != 0);
            let x = lower(&e[8..11], e[12] & 0x10 != 0);
            name = if x.is_empty() { b } else { format!("{}.{}", b, x) };
        }
        if name == "." || name == ".." || name.is_empty() || name.contains('/') { continue; }
        let clus = (le16(e, 20) as u32) << 16 | le16(e, 26) as u32;
        out.push(Ent { name, attr, clus, size: le32(e, 28) as u64, mtime: fat_time_to_unix(le16(e, 22), le16(e, 24)) });
    }
    out
}

const SFN_OK: &[u8] = b"$%'-_@~`!(){}^#&";

/// The 8.3 name for `name` if it can be stored without a long name:
/// (11-byte name, NT lower-case flags)
fn as_short(name: &str) -> Option<([u8; 11], u8)> {
    if name.starts_with('.') || !name.is_ascii() { return None; }
    let (b, x) = match name.rfind('.') { Some(i) => (&name[..i], &name[i + 1..]), None => (name, "") };
    if b.is_empty() || b.len() > 8 || x.len() > 3 || (name.contains('.') && x.is_empty()) { return None; }
    let mut flags = 0u8;
    for (part, bit) in [(b, 0x08u8), (x, 0x10)] {
        if !part.bytes().all(|c| c.is_ascii_alphanumeric() || SFN_OK.contains(&c)) { return None; }
        let up = part.bytes().any(|c| c.is_ascii_uppercase());
        let lo = part.bytes().any(|c| c.is_ascii_lowercase());
        if up && lo { return None; }
        if lo { flags |= bit; }
    }
    let mut n = [b' '; 11];
    for (i, c) in b.bytes().enumerate() { n[i] = c.to_ascii_uppercase(); }
    for (i, c) in x.bytes().enumerate() { n[8 + i] = c.to_ascii_uppercase(); }
    if n[0] == 0xE5 { n[0] = 0x05; }
    Some((n, flags))
}

/// A unique "BASIS~N.EXT" for a long name
fn make_short(name: &str, used: &BTreeSet<[u8; 11]>) -> [u8; 11] {
    let clean = |s: &str| -> Vec<u8> {
        s.chars().filter(|&c| c != ' ' && c != '.').map(|c| {
            let c = c.to_ascii_uppercase();
            if c.is_ascii_alphanumeric() || (c.is_ascii() && SFN_OK.contains(&(c as u8))) { c as u8 } else { b'_' }
        }).collect()
    };
    let trimmed = name.trim_start_matches('.');
    let (b, x) = match trimmed.rfind('.') { Some(i) => (&trimmed[..i], &trimmed[i + 1..]), None => (trimmed, "") };
    let base = clean(b);
    let ext = clean(x);
    let mut n = [b' '; 11];
    for (i, &c) in ext.iter().take(3).enumerate() { n[8 + i] = c; }
    for k in 1..1_000_000u32 {
        let tail = format!("~{}", k);
        let keep = (8 - tail.len()).min(base.len()).max(if base.is_empty() { 0 } else { 1 });
        for i in 0..8 { n[i] = b' '; }
        let mut i = 0;
        for &c in base.iter().take(keep) { n[i] = c; i += 1; }
        if base.is_empty() { n[0] = b'_'; i = 1; }
        for c in tail.bytes() { if i < 8 { n[i] = c; i += 1; } }
        if !used.contains(&n) { return n; }
    }
    n
}

fn dir_entry(name11: &[u8; 11], nt: u8, attr: u8, clus: u32, size: u32, mtime: u64) -> [u8; 32] {
    let mut e = [0u8; 32];
    e[..11].copy_from_slice(name11);
    e[11] = attr;
    e[12] = nt;
    let (t, d) = unix_to_fat(mtime);
    e[14..16].copy_from_slice(&t.to_le_bytes());
    e[16..18].copy_from_slice(&d.to_le_bytes());
    e[18..20].copy_from_slice(&d.to_le_bytes());
    e[20..22].copy_from_slice(&((clus >> 16) as u16).to_le_bytes());
    e[22..24].copy_from_slice(&t.to_le_bytes());
    e[24..26].copy_from_slice(&d.to_le_bytes());
    e[26..28].copy_from_slice(&(clus as u16).to_le_bytes());
    e[28..32].copy_from_slice(&size.to_le_bytes());
    e
}

/// Encode a directory: `.`/`..` (not in the root), then every entry with
/// long-name slots where needed. Entries: (name, is_dir, cluster, size, mtime, read-only)
fn build_dir(entries: &[(String, bool, u32, u32, u64, bool)], dot: Option<(u32, u32, u64)>) -> Vec<u8> {
    let mut out = Vec::new();
    if let Some((me, parent, mt)) = dot {
        out.extend_from_slice(&dir_entry(b".          ", 0, 0x10, me, 0, mt));
        out.extend_from_slice(&dir_entry(b"..         ", 0, 0x10, parent, 0, mt));
    }
    let mut used: BTreeSet<[u8; 11]> = BTreeSet::new();
    for (name, _, _, _, _, _) in entries { if let Some((n, _)) = as_short(name) { used.insert(n); } }
    for &(ref name, is_dir, clus, size, mtime, ro) in entries {
        let attr = if is_dir { 0x10 } else { 0x20 } | if ro { 1 } else { 0 };
        let (n11, nt) = match as_short(name) {
            Some(s) => s,
            None => {
                let s = make_short(name, &used);
                used.insert(s);
                let sum = sfn_checksum(&s);
                let mut u: Vec<u16> = name.encode_utf16().take(255).collect();
                let slots = (u.len() + 12) / 13;
                if u.len() % 13 != 0 { u.push(0); }
                while u.len() < slots * 13 { u.push(0xFFFF); }
                for seq in (1..=slots).rev() {
                    let mut e = [0u8; 32];
                    e[0] = seq as u8 | if seq == slots { 0x40 } else { 0 };
                    e[11] = 0x0F;
                    e[13] = sum;
                    let offs = [1, 3, 5, 7, 9, 14, 16, 18, 20, 22, 24, 28, 30];
                    for (i, &o) in offs.iter().enumerate() { e[o..o + 2].copy_from_slice(&u[(seq - 1) * 13 + i].to_le_bytes()); }
                    out.extend_from_slice(&e);
                }
                (s, 0)
            }
        };
        out.extend_from_slice(&dir_entry(&n11, nt, attr, clus, if is_dir { 0 } else { size }, mtime));
    }
    out
}

// ------------------------------------------------------------ exFAT directories

/// exFAT directory entry sets: File (0x85), Stream extension (0xC0), names
/// (0xC1). Contiguous entries are recorded in `contig`.
fn parse_exdir(d: &[u8], cs: usize, contig: &mut BTreeMap<u32, u32>) -> Vec<Ent> {
    let mut out = Vec::new();
    let ents: Vec<&[u8]> = d.chunks_exact(32).collect();
    let mut i = 0;
    while i < ents.len() {
        let e = ents[i];
        if e[0] == 0 { break; }
        if e[0] != 0x85 { i += 1; continue; }
        let sec = e[1] as usize;
        if sec < 2 || i + sec >= ents.len() { i += 1; continue; }
        let st = ents[i + 1];
        if st[0] != 0xC0 { i += 1; continue; }
        let attr16 = le16(e, 4);
        let nlen = st[3] as usize;
        let mut u: Vec<u16> = Vec::new();
        for k in 0..sec - 1 {
            let ne = ents[i + 2 + k];
            if ne[0] != 0xC1 { break; }
            for j in 0..15 { if u.len() < nlen { u.push(le16(ne, 2 + j * 2)); } }
        }
        i += 1 + sec;
        let name: String = char::decode_utf16(u.iter().copied()).map(|r| r.unwrap_or('\u{FFFD}')).collect();
        if name.is_empty() || name == "." || name == ".." || name.contains('/') { continue; }
        let clus = le32(st, 20);
        let size = u64::from_le_bytes(st[24..32].try_into().unwrap());
        if st[1] & 2 != 0 && clus >= 2 && size > 0 { contig.insert(clus, ((size + cs as u64 - 1) / cs as u64) as u32); }
        let ts = le32(e, 12);
        let mtime = fat_time_to_unix(ts as u16, (ts >> 16) as u16);
        let attr = (attr16 & 0x3F) as u8;
        out.push(Ent { name, attr, clus, size: if attr & 0x10 != 0 { 0 } else { size }, mtime });
    }
    out
}

fn ex_name_hash(name: &[u16], up: &[u16]) -> u16 {
    let mut h: u16 = 0;
    for &c in name {
        let c = up.get(c as usize).copied().unwrap_or(c);
        for b in [c as u8, (c >> 8) as u8] { h = (if h & 1 != 0 { 0x8000u16 } else { 0 }).wrapping_add(h >> 1).wrapping_add(b as u16); }
    }
    h
}

/// An exFAT directory: `special` entries first (root), then one entry set
/// per child: (name, is_dir, first cluster, length in bytes, mtime, read-only).
fn build_exdir(entries: &[(String, bool, u32, u64, u64, bool)], special: &[[u8; 32]], up: &[u16], contig: &BTreeMap<u32, u32>) -> Vec<u8> {
    let mut out = Vec::new();
    for e in special { out.extend_from_slice(e); }
    for &(ref name, is_dir, clus, len, mtime, ro) in entries {
        let u: Vec<u16> = name.encode_utf16().take(255).collect();
        let nn = (u.len() + 14) / 15;
        let mut set = vec![0u8; 32 * (2 + nn)];
        let (t, d) = unix_to_fat(mtime);
        let ts = (d as u32) << 16 | t as u32;
        set[0] = 0x85;
        set[1] = (1 + nn) as u8;
        let attr: u16 = if is_dir { 0x10 } else { 0x20 } | if ro { 1 } else { 0 };
        set[4..6].copy_from_slice(&attr.to_le_bytes());
        for o in [8, 12, 16] { set[o..o + 4].copy_from_slice(&ts.to_le_bytes()); }
        let s = &mut set[32..64];
        s[0] = 0xC0;
        // allocation possible; NoFatChain for contiguous files left as they were
        s[1] = if clus != 0 && contig.contains_key(&clus) { 0x03 } else { 0x01 };
        s[3] = u.len() as u8;
        s[4..6].copy_from_slice(&ex_name_hash(&u, up).to_le_bytes());
        s[8..16].copy_from_slice(&len.to_le_bytes()); // valid data length
        s[20..24].copy_from_slice(&(if len == 0 { 0 } else { clus }).to_le_bytes());
        s[24..32].copy_from_slice(&len.to_le_bytes());
        for k in 0..nn {
            let n = &mut set[64 + k * 32..96 + k * 32];
            n[0] = 0xC1;
            for j in 0..15 { if let Some(&c) = u.get(k * 15 + j) { n[2 + j * 2..4 + j * 2].copy_from_slice(&c.to_le_bytes()); } }
        }
        let mut sum: u16 = 0;
        for (i, &b) in set.iter().enumerate() {
            if i == 2 || i == 3 { continue; }
            sum = (if sum & 1 != 0 { 0x8000u16 } else { 0 }).wrapping_add(sum >> 1).wrapping_add(b as u16);
        }
        set[2..4].copy_from_slice(&sum.to_le_bytes());
        out.extend_from_slice(&set);
    }
    out
}

// ------------------------------------------------------------ FAT write-back

/// Returns whether anything was written.
fn sync_vol(v: &mut Vol) -> R<bool> {
    if v.opts.ro { return Ok(false); }
    let f = match &mut v.be {
        Backend::Disk(d) => { if !d.dirty() { return Ok(false); } return match d.sync() { 0 => Ok(true), -28 => Err("no space left"), _ => Err("write error") } }
        Backend::Fat(f) => f,
    };
    // 1. free the chains of entries that are gone (before allocating anything)
    let mut live = BTreeSet::new();
    collect_live(&v.root, v.id, &mut live);
    let gone: Vec<u32> = v.seen.difference(&live).copied().collect();
    let mut wrote = !gone.is_empty();
    for c in gone { f.free_chain(c); v.seen.remove(&c); }
    // 2. write changed files and directories
    let mut seen = BTreeSet::new();
    let root = v.root.clone();
    let root_clus = f.root_clus;
    let r = sync_tree(f, &root, v.id, &mut seen);
    if root_clus == 0 { seen.remove(&0); }
    // (one that is free now would be freed again by the next sync, out of the
    // middle of the file that has it by then; it may also begin another one)
    for c in f.emptied.drain(..) { v.seen.remove(&c); }
    v.seen.extend(seen);
    wrote |= r?;
    if !f.dirty.is_empty() { wrote = true; }
    f.flush_fat()?;
    Ok(wrote)
}

fn collect_live(root: &Arc<Node>, vol: u16, live: &mut BTreeSet<u32>) {
    let mut todo = vec![root.clone()];
    while let Some(n) = todo.pop() {
        let loaded = {
            let g = n.inner.lock();
            if g.vol == vol && g.disk != 0 { live.insert(g.disk); }
            g.loaded
        };
        if loaded { todo.extend(super::vfs::entries(&n).into_iter().map(|e| e.1)); }
    }
}

/// A directory being written: what is in it comes first.
struct Open {
    node: Arc<Node>,
    kids: Vec<(String, Arc<Node>)>,
    next: usize,
    /// its cluster and its parent's (0 = root)
    me: u32,
    parent: u32,
    is_root: bool,
    /// its own entry must be rewritten
    changed: bool,
    /// its contents must be
    any: bool,
    mtime: u64,
}

enum Synced { Done(bool), Open(Open) }

/// Write what changed below `root`; returns whether anything did.
fn sync_tree(f: &mut Fat, root: &Arc<Node>, vol: u16, seen: &mut BTreeSet<u32>) -> R<bool> {
    let mut open = Vec::new();
    let mut last = sync_node(f, root, vol, 0, true, seen)?;
    loop {
        match last {
            Synced::Open(d) => open.push(d),
            Synced::Done(changed) => match open.last_mut() { Some(d) => d.any |= changed, None => return Ok(changed) },
        }
        let Some(d) = open.last_mut() else { return Ok(false) };
        last = if let Some((_, k)) = d.kids.get(d.next) {
            d.next += 1;
            sync_node(f, k, vol, if d.is_root { 0 } else { d.me }, false, seen)?
        } else {
            let changed = sync_dir(f, d, vol)?;
            open.pop();
            Synced::Done(changed)
        };
    }
}

/// Write `n` if it changed; returns whether its entry in the parent must be
/// rewritten, or for a directory what is left to do. `parent`: the parent
/// directory's cluster (0 = root).
fn sync_node(f: &mut Fat, n: &Arc<Node>, vol: u16, parent: u32, is_root: bool, seen: &mut BTreeSet<u32>) -> R<Synced> {
    let kids = super::vfs::entries(n); // (empty for a file)
    let mut g = n.inner.lock();
    if g.vol != vol { return Ok(Synced::Done(false)); }
    let changed = g.ver != g.saved_ver;
    match &g.kind {
        Kind::File(data) => {
            if changed && g.loaded {
                let from = if g.disk == 0 { 0 } else { g.dirty_from.min(g.disk_size as usize) };
                let len = data.len();
                let start = f.write_chain(g.disk, data, from)?;
                g.disk = start;
                g.disk_size = len as u64;
                g.dirty_from = CLEAN;
            }
            if g.disk != 0 { seen.insert(g.disk); }
            g.saved_ver = g.ver;
            Ok(Synced::Done(changed))
        }
        Kind::Dir(_) => {
            let mut fresh = false;
            if g.disk == 0 && !is_root {
                g.disk = f.alloc()?;
                fresh = true;
            }
            let me = g.disk;
            seen.insert(me);
            if !g.loaded && !fresh { g.saved_ver = g.ver; return Ok(Synced::Done(changed)); }
            Ok(Synced::Open(Open { node: n.clone(), kids, next: 0, me, parent, is_root, changed: changed || fresh, any: changed || fresh, mtime: g.t.m_secs() }))
        }
        _ => { g.saved_ver = g.ver; Ok(Synced::Done(false)) }
    }
}

/// Write a directory whose contents are written. Returns whether its entry
/// in the parent must be rewritten.
fn sync_dir(f: &mut Fat, d: &Open, vol: u16) -> R<bool> {
    let Open { kids, me, parent, is_root, any, mtime, .. } = d;
    let (me, parent, is_root, any, mtime) = (*me, *parent, *is_root, *any, *mtime);
    if any {
        let mut ents = Vec::new();
        for (name, k) in kids {
            let kg = k.inner.lock();
            if kg.vol != vol { continue; }
            let is_dir = matches!(kg.kind, Kind::Dir(_));
            // exFAT records a directory's length too (whole clusters)
            let size = if !is_dir { kg.disk_size } else if f.is_ex() && kg.disk != 0 { (f.chain(kg.disk).len() * f.cs) as u64 } else { 0 };
            if !f.is_ex() && size > u32::MAX as u64 { return Err("file too large for FAT (4 GiB limit)"); }
            ents.push((name.clone(), is_dir, kg.disk, size, kg.t.m_secs(), kg.mode & 0o222 == 0));
        }
        let bytes = match f.ex.as_ref() {
            Some(x) => build_exdir(&ents, if is_root { &x.root_special } else { &[] }, &x.upcase, &x.contig),
            None => {
                let e32: Vec<(String, bool, u32, u32, u64, bool)> = ents.iter().map(|(n, d, c, sz, m, r)| (n.clone(), *d, *c, *sz as u32, *m, *r)).collect();
                build_dir(&e32, if is_root { None } else { Some((me, parent, mtime)) })
            }
        };
        if is_root && f.root_clus == 0 {
            if bytes.len() > f.root_bytes { return Err("the root directory is full (FAT12/16 limit)"); }
            let mut d = bytes;
            d.resize(f.root_bytes, 0);
            if block::write(f.dev, f.root_start, &d) != d.len() as i64 { return Err("I/O error"); }
        } else {
            // directories always end on a cluster boundary, zero-filled
            let mut d = bytes;
            let cl = ((d.len() + f.cs - 1) / f.cs).max(1) * f.cs;
            d.resize(cl, 0);
            let start = f.write_chain(me, &d, 0)?;
            let _ = start;
        }
    }
    let mut g = d.node.inner.lock();
    g.saved_ver = g.ver;
    Ok(d.changed)
}
