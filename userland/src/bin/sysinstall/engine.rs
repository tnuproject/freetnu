//! The installation itself. Everything that can be wrong is found out before
//! the first write to the disk. The writes are in an order that never leaves a
//! disk that looks installed and is not: partition table, root file system,
//! and only then the boot files, whose boot sector comes last of all. At the
//! end everything is read back from the disk.
use core::cell::RefCell;
use tnu::prelude::*;
use tnu::diskfmt::{self, FatNode, Part};
use tnu::tui::Tui;
use tnu::{fs, net, process, sys, time, util};
use crate::config::{Config, PREVIEW};
use crate::disks::{self, Disk};
use crate::overlay;
use crate::system::{self, Target};

const WORK: &str = "/run/sysinstall";
const OVERLAY: &str = "/run/sysinstall/overlay";
const LIMINE: &str = "/usr/share/limine";
pub const LOG: &str = "/var/log/sysinstall.log";

#[derive(Clone, Copy)]
pub enum Out<'a> { Plain, Progress, Screen(&'a Tui) }

/// Where the progress goes.
pub struct Report<'a> { pub out: Out<'a>, log: RefCell<Vec<String>>, pct: RefCell<usize> }

impl<'a> Report<'a> {
    pub fn new(out: Out<'a>) -> Self { Report { out, log: RefCell::new(Vec::new()), pct: RefCell::new(0) } }
    pub fn step(&self, pct: usize, msg: &str) {
        self.log.borrow_mut().push(String::from(msg));
        *self.pct.borrow_mut() = pct;
        self.show(msg);
    }
    /// A detail of the current step: shown, not kept.
    pub fn detail(&self, msg: &str) { self.show(msg); }
    pub fn note(&self, msg: &str) {
        self.log.borrow_mut().push(format!("  {}", msg));
        if let Out::Plain = self.out { println!("       {}", msg); tnu::io::flush(); }
    }
    fn show(&self, msg: &str) {
        let pct = *self.pct.borrow();
        match self.out {
            Out::Screen(t) => t.progress("Installing", msg, pct, &self.log.borrow()),
            Out::Progress => println!("@progress {} {}", pct, msg),
            Out::Plain => println!("[{:>3}%] {}", pct, msg),
        }
        tnu::io::flush();
    }
    fn save(&self) { let _ = fs::write_mode(LOG, (self.log.borrow().join("\n") + "\n").as_bytes(), 0o600); }
}

/// What the result page tells.
#[derive(Default)]
pub struct Done { pub later: Option<String>, pub fingerprint: Option<String>, pub queue: Vec<String> }

struct Boot { tree: FatNode, bios: bool, recovery: bool }
struct Layout { parts: Vec<Part>, total: u64 }
impl Layout {
    fn part(&self, name: &str) -> &Part { self.parts.iter().find(|p| p.name == name).unwrap() }
}

/// Must the kernel get the keymap from the boot loader? (It has two of its own.)
fn early_keymap(c: &Config) -> bool { !c.passphrase.is_empty() && !matches!(c.keymap.as_str(), "us" | "it") }

fn err(what: &str, e: i64) -> String { format!("{}: {}", what, sys::strerror(e)) }

/// Boot files: named, found and readable before anything is written.
fn boot_files(c: &Config, d: &Disk) -> Result<Boot, String> {
    let mut tree = FatNode::dir();
    let mut size = 0;
    let mut add = |tree: &mut FatNode, to: &str, from: &str| -> Result<(), String> {
        let f = fs::File::open(from).map_err(|e| err(from, e))?;
        let mut b = [0u8; 512];
        if sys::read(f.fd, &mut b) <= 0 { return Err(format!("{}: cannot be read, the disk could not boot", from)); }
        size += sys::fstat(f.fd).map_err(|e| err(from, e))?.size;
        tree.add_copy(to, from)
    };
    add(&mut tree, "boot/freetnu", "/boot/freetnu")?;
    add(&mut tree, "EFI/BOOT/BOOTX64.EFI", &format!("{}/BOOTX64.EFI", LIMINE))?;
    // for the few 64-bit PCs whose firmware is 32-bit
    if fs::exists(&format!("{}/BOOTIA32.EFI", LIMINE)) { add(&mut tree, "EFI/BOOT/BOOTIA32.EFI", &format!("{}/BOOTIA32.EFI", LIMINE))?; }
    if c.bios {
        add(&mut tree, "boot/limine/limine-bios.sys", &format!("{}/limine-bios.sys", LIMINE)).map_err(|e| format!("{} (needed for BIOS; boot=uefi installs without it)", e))?;
        if !sys::stat(&format!("{}/limine", LIMINE)).is_ok_and(|s| s.is_file() && s.mode & 0o111 != 0) { return Err(format!("{}/limine is missing: the disk could not boot with a BIOS (boot=uefi installs without it)", LIMINE)); }
    }
    // the recovery entry boots the image of the live medium; not on small disks
    let initrd = sys::stat("/boot/initrd.tar").map(|s| s.size).unwrap_or(0);
    let recovery = initrd > 0 && initrd < u32::MAX as u64 && esp_mib(size + initrd) <= (d.bytes >> 20) / 8;
    if recovery { tree.add_copy("boot/initrd.tar", "/boot/initrd.tar")?; }
    // the passphrase is typed before the system can load a keymap
    if early_keymap(c) {
        let text = tnu::kbd::path_of(&c.keymap).and_then(|p| fs::read_to_string(&p).ok()).ok_or_else(|| format!("{}: this keymap cannot be read", c.keymap))?;
        tree.add("boot/keymap.tkm", tnu::kbd::compile(&c.keymap, &text)?);
    }
    Ok(Boot { tree, bios: c.bios, recovery })
}

/// An encrypted root partition while it is being filled.
const NEWROOT: &str = "newroot";

/// 300 MiB, or more when the recovery image is large (the desktop edition's is ~900 MiB).
fn esp_mib(bytes: u64) -> u64 { 300u64.max((bytes >> 20) * 11 / 10 + 96) }

fn layout(d: &Disk, b: &Boot) -> Result<Layout, String> {
    let ss = d.ss;
    let total = d.bytes / ss;
    let mib = (1u64 << 20) / ss;
    let files: u64 = b.tree.files().iter().map(|(_, n)| match n { FatNode::Copy(_, s) => *s as u64, _ => 0 }).sum();
    let mut parts = Vec::new();
    let mut next = mib; // 1 MiB alignment
    let mut add = |name: &str, guid: &'static str, sectors: u64| { parts.push(Part { name: String::from(name), type_guid: guid, start: next, sectors, guid: diskfmt::random_guid() }); next += sectors; next };
    if b.bios { add("BIOS boot", diskfmt::GUID_BIOS_BOOT, mib); }
    let at = add("ESP", diskfmt::GUID_ESP, esp_mib(files) * mib);
    let last = total - 2 - (128 * 128u64).div_ceil(ss);
    let root = (last + 1).saturating_sub(at) / mib * mib;
    add("FreeTNU", diskfmt::GUID_FREETNU_ROOT, root);
    // the copied tree, metadata and journal, and room to work in
    let need = sys::sysinfo().fs_bytes / 10 * 12 + (384 << 20);
    if root * ss < need { return Err(format!("{}: too small, {} are needed for this system", d.dev, util::human_size(need + (d.bytes - root * ss)))); }
    Ok(Layout { parts, total })
}

fn limine_conf(c: &Config, root: &str, recovery: bool) -> String {
    let entry = |title: &str, root: &str, more: &str, module: &str| format!("\n/{}\n    protocol: limine\n    path: boot():/boot/freetnu\n{}    cmdline: {}init=/sbin/bootd keymap={}{}\n", title, module, root, c.keymap, more);
    let mut t = String::from("timeout: 3\ninterface_branding: FreeTNU Boot Manager\ninterface_branding_colour: 6\nterm_background: 000000\nterm_foreground: c0caf5\n");
    let r = format!("root=PARTUUID={} ", root);
    let km = if early_keymap(c) { "    module_path: boot():/boot/keymap.tkm\n" } else { "" };
    t.push_str(&entry("FreeTNU", &r, " quiet", km));
    t.push_str(&entry("FreeTNU (verbose boot)", &r, "", km));
    t.push_str(&entry("FreeTNU (safe mode: no native USB, no ACPI platform drivers)", &r, " noxhci", km));
    // a GPU driver that leaves the screen black must not lock anybody out
    t.push_str(&entry("FreeTNU (safe graphics: no GPU driver)", &r, " gfx=safe", km));
    if recovery { t.push_str(&entry("FreeTNU recovery (original system image, changes are not saved)", "", "", "    module_path: boot():/boot/initrd.tar\n")); }
    t
}

/// The checks of `--check`, and of every installation before it starts.
pub fn check(c: &mut Config) -> Result<Target, String> {
    c.check()?;
    let t = system::target(c)?;
    if !c.preview() {
        let d = disks::find(&c.disk, t.want.profile == "desktop")?;
        layout(&d, &boot_files(c, &d)?)?;
    }
    Ok(t)
}

pub fn install(c: &mut Config, r: &Report, config_file: Option<&str>) -> Result<Done, String> {
    let _ = sys::unmap(NEWROOT);
    let res = run(c, r, config_file);
    if !c.passphrase.is_empty() { sys::sync(); let _ = sys::unmap(NEWROOT); }
    if let Err(e) = &res { r.note(&format!("error: {}", e)); }
    r.save();
    // password hashes and host keys
    let _ = fs::remove_all(WORK);
    res
}

fn run(c: &mut Config, r: &Report, config_file: Option<&str>) -> Result<Done, String> {
    r.step(1, "Checking the configuration");
    let t = check(c)?;
    let mut done = Done::default();
    if !c.preview() && !t.missing.is_empty() {
        r.step(3, "Downloading packages");
        done.later = system::complete(c, &t, &|s| r.detail(s))?;
        if let Some(w) = &done.later { r.note(w); }
    }
    r.step(20, "Preparing the system configuration");
    // again: packages may have arrived
    let t = system::target(c)?;
    done.queue = t.queue.clone();
    let _ = fs::remove_all(WORK);
    fs::mkdir_p(WORK, 0o700).map_err(|e| err(WORK, e))?;
    let ov = if c.preview() { PREVIEW } else { OVERLAY };
    done.fingerprint = overlay::build(c, &t, ov, config_file)?;
    if c.preview() { r.step(100, "Done (preview)"); return Ok(done); }

    // once more, with everything in place: the disk may have been unplugged or mounted meanwhile
    let d = disks::find(&c.disk, t.want.profile == "desktop")?;
    let mut b = boot_files(c, &d)?;
    let l = layout(&d, &b)?;
    let conf = limine_conf(c, &diskfmt::guid_fmt(&l.part("FreeTNU").guid), b.recovery);
    b.tree.add("boot/limine/limine.conf", conf.clone().into_bytes());
    b.tree.add("EFI/BOOT/limine.conf", conf.into_bytes());
    let fd = sys::open(&d.dev, sys::O_RDWR | sys::O_CLOEXEC, 0);
    if fd < 0 { return Err(err(&d.dev, fd)); }
    let fd = fd as i32;
    // from here on an interrupted installation is a broken disk
    for s in [1, 2, 13, 15] { sys::ignore(s); }
    let res = write(c, r, &d, &l, b, fd);
    if res.is_err() {
        // whatever was written must not start
        let _ = diskfmt::pwrite(fd, l.part("ESP").start * d.ss, &vec![0u8; d.ss as usize]);
        if let Ok(mut m) = diskfmt::pread(fd, 0, d.ss as usize) { m[..440].fill(0); let _ = diskfmt::pwrite(fd, 0, &m); }
        let _ = diskfmt::flush(fd);
    }
    sys::close(fd);
    res.map_err(|e| format!("{}. {} has been erased and does not boot; the installation can be started again", e.trim_end_matches('.'), d.dev))?;
    Ok(done)
}

fn write(c: &Config, r: &Report, d: &Disk, l: &Layout, b: Boot, fd: i32) -> Result<(), String> {
    let ss = d.ss;
    let (esp, root) = (l.part("ESP"), l.part("FreeTNU"));
    let root_id = diskfmt::guid_fmt(&root.guid);
    r.step(35, &format!("Creating GPT partition table on {} ({} {}, {} byte sectors)", d.dev, d.kind, util::human_size(d.bytes), ss));
    diskfmt::write_gpt(fd, ss, l.total, &l.parts, diskfmt::random_guid())?;
    // signatures of what was there before
    for p in &l.parts { diskfmt::pwrite(fd, p.start * ss, &vec![0u8; ((128 << 10).min(p.sectors * ss)) as usize])?; }
    diskfmt::flush(fd)?;
    let e = sys::ioctl(fd, 0x125F, 0); // BLKRRPART
    if e < 0 { return Err(format!("re-reading the partition table failed: {}", sys::strerror(e))); }

    let secret = Some(c.passphrase.as_str()).filter(|p| !p.is_empty());
    r.step(40, if secret.is_some() { "Encrypting the root partition and copying the system" } else { "Creating the root filesystem and copying the system" });
    let e = sys::persist_install(&format!("PARTUUID={}", root_id), Some(OVERLAY), secret);
    if e < 0 { return Err(format!("creating the root filesystem failed: {} (see: dmesg)", sys::strerror(e))); }
    r.step(75, "Flushing disk caches");
    diskfmt::flush(fd)?;
    superblock(c, fd, root, ss)?;

    r.step(78, "Formatting the EFI System Partition (FAT32) and installing Limine");
    // write_fat32 takes the tree apart: keep one to compare with
    let copy: Vec<(String, Result<(String, u32), Vec<u8>>)> = b.tree.files().into_iter().map(|(p, n)| (p, match n { FatNode::Copy(f, s) => Ok((f.clone(), *s)), FatNode::File(d) => Err(d.clone()), FatNode::Dir(_) => Err(Vec::new()) })).collect();
    let mut expect = FatNode::dir();
    for (p, n) in copy { match n { Ok((f, _)) => expect.add_copy(&p, &f)?, Err(d) => expect.add(&p, d) } }
    diskfmt::write_fat32(fd, esp.start * ss, esp.start, esp.sectors, ss, "ESP", b.tree, time::now())?;

    if b.bios {
        r.step(88, "Installing the Limine BIOS stages");
        let (code, out) = process::output_all(&[&format!("{}/limine", LIMINE), "bios-install", &d.dev, "1"]);
        if code != 0 { return Err(format!("installing the BIOS boot loader failed (limine: exit {}): {}", code, out.trim())); }
        diskfmt::flush(fd)?;
    }

    r.step(91, "Finishing the installation");
    verify(c, fd, d, l, &expect, b.bios).map_err(|e| format!("the check of the written disk failed: {}", e))?;
    r.step(100, &format!("Done: root on {} (PARTUUID {})", d.dev, root_id));
    Ok(())
}

/// A clean ext file system of the right size?
fn superblock(c: &Config, fd: i32, p: &Part, ss: u64) -> Result<(), String> {
    let s = if c.passphrase.is_empty() { diskfmt::pread(fd, p.start * ss, 4096)? } else {
        if &diskfmt::pread(fd, p.start * ss, 4096)?[..6] != b"LUKS\xba\xbe" { return Err(String::from("the root partition is not encrypted")); }
        let dev = format!("/dev/mapper/{}", NEWROOT);
        let f = fs::File::open(&dev).map_err(|e| err(&dev, e))?;
        diskfmt::pread(f.fd, 0, 4096)?
    };
    let s = &s[1024..2048];
    let w = |o: usize| u32::from_le_bytes(s[o..o + 4].try_into().unwrap());
    if s[56..58] != [0x53, 0xEF] { return Err(String::from("there is no file system on the root partition")); }
    let bytes = w(4) as u64 * (1024u64 << w(24).min(6));
    if bytes > p.sectors * ss || bytes < p.sectors * ss / 2 { return Err(String::from("the root file system has the wrong size")); }
    if s[58] & 1 == 0 || s[58] & 2 != 0 { return Err(String::from("the root file system is not marked clean")); }
    if w(96) & 4 != 0 { return Err(String::from("the journal of the root file system was not completed")); }
    Ok(())
}

/// Read everything back that the machine needs to start.
fn verify(c: &Config, fd: i32, d: &Disk, l: &Layout, esp: &FatNode, bios: bool) -> Result<(), String> {
    let ss = d.ss;
    diskfmt::verify_gpt(fd, ss, l.total, &l.parts)?;
    diskfmt::verify_fat32(fd, l.part("ESP").start * ss, esp).map_err(|e| format!("EFI System Partition: {}", e))?;
    if bios {
        let zero = |v: &[u8]| v.iter().all(|&b| b == 0);
        if zero(&diskfmt::pread(fd, 0, ss as usize)?[..440]) || zero(&diskfmt::pread(fd, l.part("BIOS boot").start * ss, 4096)?) { return Err(String::from("the BIOS boot loader is not on the disk")); }
    }
    let root = l.part("FreeTNU");
    superblock(c, fd, root, ss)?;
    contents(&diskfmt::guid_fmt(&root.guid), !c.passphrase.is_empty())
}

/// Mount the new root read-only and compare what was put there.
fn contents(uuid: &str, mapped: bool) -> Result<(), String> {
    let text = sys::block_devices();
    let dev = text.lines().map(|l| l.split('\t').collect::<Vec<_>>()).find(|f| f.len() > 5 && f[3] == "part" && f[5].eq_ignore_ascii_case(uuid)).map(|f| format!("/dev/{}", f[0]))
        .ok_or("the root partition is not in the partition table of the kernel")?;
    let dev = if mapped { format!("/dev/mapper/{}", NEWROOT) } else { dev };
    let at = format!("{}/root", WORK);
    fs::mkdir_p(&at, 0o700).map_err(|e| err(&at, e))?;
    let e = sys::mount_data(&dev, &at, "ext4", sys::MS_RDONLY, "ro");
    if e < 0 { return Err(format!("the root file system cannot be mounted: {}", sys::strerror(e))); }
    let res = same(OVERLAY, &at, "").and_then(|_| {
        for f in ["/sbin/bootd", "/bin/tsh", "/sbin/login"] { equal(f, &format!("{}{}", at, f))?; }
        let live = format!("{}{}", at, tnu::setup::LIVE);
        if fs::exists(&live) { return Err(String::from("the new system still has marks of the live system")); }
        Ok(())
    });
    let e = sys::umount(&at);
    res?;
    if e < 0 { return Err(err("unmounting the new root", e)); }
    Ok(())
}

fn equal(a: &str, b: &str) -> Result<(), String> {
    let x = fs::read(a).map_err(|e| err(a, e))?;
    if fs::read(b).ok().as_ref() == Some(&x) { Ok(()) } else { Err(format!("{} is not what was written", a)) }
}

fn same(ov: &str, root: &str, p: &str) -> Result<(), String> {
    for e in fs::read_dir(&format!("{}{}", ov, p)).map_err(|e| err(ov, e))? {
        let q = format!("{}/{}", p, e.name);
        if q == "/.whiteout" { continue; }
        let (a, b) = (format!("{}{}", ov, q), format!("{}{}", root, q));
        let x = sys::lstat(&a).map_err(|e| err(&a, e))?;
        let bad = || format!("{} is not what was written", q);
        let y = sys::lstat(&b).map_err(|_| bad())?;
        if (x.mode, x.uid, x.gid) != (y.mode, y.uid, y.gid) { return Err(bad()); }
        if x.is_dir() { same(ov, root, &q)?; }
        else if x.is_link() { if sys::readlink(&a).ok() != sys::readlink(&b).ok() { return Err(bad()); } }
        else if fs::read(&a).ok() != fs::read(&b).ok() { return Err(bad()); }
    }
    Ok(())
}

/// Addresses of this computer now, as interface and address.
pub fn addresses() -> Vec<(String, String)> {
    net::interfaces().into_iter().filter_map(|n| {
        let i = net::ifinfo(&n)?;
        let a = i.addr.filter(|a| *a != [0; 4] && a[0] != 127)?;
        Some((n, net::Ip::V4(a).to_string()))
    }).collect()
}
