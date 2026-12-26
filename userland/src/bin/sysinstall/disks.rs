//! The disks of this computer, what is on them, and which of them can be erased.
use tnu::prelude::*;
use tnu::{diskfmt, fs, setup, sys, util};

pub struct Disk {
    pub dev: String,
    pub bytes: u64,
    pub ss: u64,
    pub kind: String,
    pub model: String,
    pub serial: String,
    /// why it cannot be used
    pub reason: Option<String>,
    /// what is mounted from it: device and directory
    pub mounts: Vec<(String, String)>,
    pub parts: Vec<String>,
}

pub const MIN: u64 = 2 << 30;
pub const MIN_DESKTOP: u64 = 8 << 30;
/// The volume name of the ISO (tools/mkiso.sh).
const LIVE_LABEL: &[u8] = b"FREETNU_LIVE";

/// The file system at the start of a device, from its signature.
fn signature(fd: i32) -> &'static str {
    let at = |off: u64, n: usize| -> Vec<u8> {
        // whole sectors: some drives have 4096 byte ones
        let a = off & !4095;
        let len = ((off + n as u64 - a) as usize).div_ceil(4096) * 4096;
        diskfmt::pread(fd, a, len).map(|d| d[(off - a) as usize..(off - a) as usize + n].to_vec()).unwrap_or_default()
    };
    let is = |off: u64, sig: &[u8]| at(off, sig.len()) == sig;
    if is(3, b"NTFS    ") { return "NTFS"; }
    if is(3, b"EXFAT   ") { return "exFAT"; }
    if is(82, b"FAT32") { return "FAT32"; }
    if is(54, b"FAT1") { return "FAT"; }
    if is(0, b"LUKS\xba\xbe") { return "encrypted (LUKS)"; }
    if is(3, b"-FVE-FS-") { return "encrypted (BitLocker)"; }
    if is(0, b"XFSB") { return "XFS"; }
    if is(32, b"NXSB") { return "APFS"; }
    if is(512, b"LABELONE") { return "LVM"; }
    if is(4086, b"SWAPSPACE2") { return "swap"; }
    if is(0x10040, b"_BHRfS_M") { return "Btrfs"; }
    if is(0x8001, b"CD001") { return "ISO 9660"; }
    if is(0, b"FTNUROOT") { return "FreeTNU 0.2"; }
    let sb = at(1024, 100);
    if sb.len() == 100 && sb[56..58] == [0x53, 0xEF] { return if sb[96] & 0x40 != 0 { "ext4" } else if sb[92] & 4 != 0 { "ext3" } else { "ext2" }; }
    ""
}

/// What a tab separated line or a comma separated list can hold.
fn plain(s: &str) -> String { s.chars().map(|c| if c == ',' || c == '\t' || c.is_control() { ' ' } else { c }).collect::<String>().trim().to_string() }

/// A name from /proc/mounts: blanks are written in octal there.
fn unescape(s: &str) -> String { s.replace("\\040", " ").replace("\\011", "\t").replace("\\012", "\n").replace("\\134", "\\") }

pub fn all(desktop: bool) -> Vec<Disk> {
    let text = sys::block_devices();
    let rows: Vec<Vec<&str>> = text.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|f| f.len() >= 5).collect();
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let root = sys::persist_status().lines().find_map(|l| l.strip_prefix("device=/dev/").map(String::from)).unwrap_or_default();
    let root: Vec<String> = fs::block_below(&root).into_iter().map(|d| format!("/dev/{}", d)).collect();
    // encrypted and logical volumes that are open, with what they are on
    let mapped: Vec<(String, Vec<String>)> = rows.iter().filter(|f| f[3] == "dm").map(|f| {
        let title = fs::read_to_string(&format!("/sys/block/{}/dm/name", f[0])).unwrap_or_default();
        (format!("/dev/mapper/{}", title.trim()), fs::block_below(f[0]).into_iter().map(|d| format!("/dev/{}", d)).collect())
    }).collect();
    // /dev/sda, /dev/sda1, /dev/nvme0n1p2
    let of = |disk: &str, dev: &str| dev.strip_prefix("/dev/").and_then(|d| d.strip_prefix(disk)).is_some_and(|r| r.is_empty() || r.trim_start_matches('p').bytes().all(|c| c.is_ascii_digit()));
    let live = fs::exists(setup::LIVE);
    let mut v = Vec::new();
    for f in rows.iter().filter(|f| f[3] != "part" && f[3] != "dm") {
        let dev = format!("/dev/{}", f[0]);
        let bytes: u64 = f[1].parse().unwrap_or(0);
        let mut parts = Vec::new();
        let (mut medium, mut readonly) = (false, false);
        let open = |d: &str| { let r = sys::open(d, sys::O_RDONLY | sys::O_CLOEXEC, 0); if r < 0 { None } else { Some(r as i32) } };
        if let Some(fd) = open(&dev) {
            let mut ro = 0i32;
            readonly = sys::ioctl(fd, 0x125E, &mut ro as *mut i32 as u64) >= 0 && ro != 0; // BLKROGET
            medium = diskfmt::pread(fd, 32768, 4096).is_ok_and(|s| &s[1..6] == b"CD001" && s[40..72].starts_with(LIVE_LABEL));
            let whole = signature(fd);
            if medium { parts.push(String::from("FreeTNU live medium")); }
            else if !whole.is_empty() && !rows.iter().any(|p| p[3] == "part" && of(f[0], &format!("/dev/{}", p[0]))) { parts.push(format!("whole disk {}", whole)); }
            sys::close(fd);
        }
        for p in rows.iter().filter(|p| p[3] == "part" && !medium && of(f[0], &format!("/dev/{}", p[0]))) {
            let d = format!("/dev/{}", p[0]);
            let fsys = open(&d).map(|fd| { let s = signature(fd); sys::close(fd); s }).unwrap_or("");
            let label = plain(p[4]);
            let mut t = String::from(p[0]);
            for x in [label.as_str(), fsys] { if !x.is_empty() { t.push(' '); t.push_str(x); } }
            parts.push(format!("{} {}", t, util::human_size(p[1].parse().unwrap_or(0))));
        }
        let mounts: Vec<(String, String)> = mounts.lines().filter_map(|l| { let mut w = l.split_whitespace(); Some((String::from(w.next()?), unescape(w.next()?))) }).filter(|(s, _)| of(f[0], s)).collect();
        let open_on = mapped.iter().find(|(_, on)| on.iter().any(|d| of(f[0], d)));
        let reason = if root.iter().any(|r| of(f[0], r)) { Some(String::from("FreeTNU is running from this disk")) }
            else if live && medium { Some(String::from("The live system is running from this disk")) }
            else if let Some((_, at)) = mounts.first() { Some(plain(&format!("This disk is in use: it is mounted on {}", at))) }
            else if let Some((n, _)) = open_on { Some(plain(&format!("This disk is in use: {} is open", n))) }
            else if readonly { Some(String::from("This disk is read-only")) }
            else if bytes < MIN { Some(String::from("Too small: FreeTNU needs at least 2 GiB")) }
            else if desktop && bytes < MIN_DESKTOP { Some(String::from("Too small: the desktop needs at least 8 GiB")) }
            else { None };
        let serial = f.get(7).map(|s| plain(s)).filter(|s| !s.is_empty()).unwrap_or_else(|| String::from("-"));
        v.push(Disk { dev, bytes, ss: f[2].parse().unwrap_or(512), kind: plain(f[3]), model: plain(f[4]), serial, reason, mounts, parts });
    }
    v
}

pub fn find(dev: &str, desktop: bool) -> Result<Disk, String> {
    let d = all(desktop).into_iter().find(|d| d.dev == dev).ok_or_else(|| format!("{}: no such disk (see: sysinstall --list)", dev))?;
    match &d.reason { Some(r) => Err(format!("{}: {}", dev, r)), None => Ok(d) }
}

pub fn list(tsv: bool, desktop: bool) {
    for d in all(desktop) {
        if tsv { println!("{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}", d.dev, d.bytes, d.ss, d.kind, d.model, if d.reason.is_none() { "yes" } else { "no" }, d.reason.as_deref().unwrap_or(""), d.parts.join(","), d.serial); continue; }
        println!("{}\t{}\t{}\t{}{}", d.dev, util::human_size(d.bytes), d.kind, d.model, d.reason.as_ref().map(|r| format!("  ({})", r)).unwrap_or_default());
        for p in &d.parts { println!("\t{}", p); }
    }
}
