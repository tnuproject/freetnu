//! tnu-update — FreeTNU over-the-air system updater.
//!
//! An update bundle (.tnuup) is a gzip-compressed ustar archive:
//!   UPDATE/manifest      Version, Codename, Released, Notes
//!   UPDATE/post-update   optional script run after the overlay is applied
//!   system/...           files overlaid onto / (binaries, libraries, system configs)
//!   system/usr/lib/freetnu/kernel-VERSION   optional new kernel (written to the ESP of
//!                        installed systems; boot/freetnu in the bundles before 0.8)
//!
//! Online updates come from the server in /etc/tnu-update.conf, by default the
//! GitHub releases of FreeTNU: `<Server>/<Channel>.manifest` names the newest
//! bundle and its SHA-256 (`<Channel>-aarch64.manifest` for 64-bit ARM), and `<Channel>.manifest.sig` is an Ed25519 signature
//! of the manifest, checked against /etc/tnu-update/keys/*.pub. Downloaded
//! bundles are never applied unless the signature and the checksum match.
//! `Mirror=URL` names a place that may have a copy of the bundle (not of the
//! manifest): it is asked first, and the server when it has none or a wrong one.
//! Every update is preceded by an automatic snapshot, so it can be rolled back.
//!
//! A system made from FreeTNU (astraOS) has two of these programs, which are
//! one file: `tnu-update` brings FreeTNU, the base, up to date there and leaves
//! what the system has made of it alone (the list DERIVED); under the name of
//! the system, `astra-update`, it updates the system, with settings, keys and
//! bundles of its own (/etc/astra-update.conf, /var/astra-update).
#![no_std]
#![no_main]
use tnu::prelude::*;
extern crate alloc;
use alloc::collections::BTreeSet;
use tnu::{diskfmt, env, fs, process, snap, sys, tar, time, util};

tnu::entry!(main);

/// Written when a system is made from FreeTNU: `tool NAME`, the program that
/// updates that system, and one line for each file of FreeTNU: `= PATH` for one
/// that it has as it is, `- PATH` for one that it has changed or left out.
const DERIVED: &str = "/usr/share/freetnu/derived";
/// There: what FreeTNU says in its own /etc/os-release.
const BASE: &str = "/usr/share/freetnu/base-release";
const FREETNU: &str = "tnu-update";
/// The snapshot of an update that left the kernel alone, because a newer one was
/// here: going back to it leaves the kernel alone too.
const KEPT: &str = "/var/lib/freetnu/kernel-kept";

/// The name this program was started with.
fn me() -> String {
    let n = env::args().first().map(|a| fs::basename(a).to_string()).unwrap_or_default();
    if n.ends_with("-update") { n } else { String::from(FREETNU) }
}
fn usage() -> String { format!("Usage: {} [check|download|apply [bundle]|rollback|status|history] [-y]", me()) }
fn incoming() -> String { format!("/var/{}/incoming", me()) }
fn history() -> String { format!("/var/{}/history", me()) }
fn keys() -> String { format!("/etc/{}/keys", me()) }
/// Is this a system made from FreeTNU, and are we asked about FreeTNU?
fn base() -> bool { me() == FREETNU && fs::exists(DERIVED) }
/// The program that updates the system made from FreeTNU.
fn tool() -> String { fs::read_to_string(DERIVED).unwrap_or_default().lines().find_map(|l| l.strip_prefix("tool ").map(String::from)).unwrap_or_default() }
/// The files of FreeTNU in such a list that the system has as they are (`=`),
/// or does not (`-`).
fn listed(list: &str, sign: &str) -> BTreeSet<String> { list.lines().filter_map(|l| l.strip_prefix(sign)?.strip_prefix(' ').map(String::from)).collect() }

fn os_field(k: &str) -> String { release_field(&fs::read_to_string(if base() { BASE } else { "/etc/os-release" }).unwrap_or_default(), k) }
fn release_field(text: &str, k: &str) -> String {
    text.lines()
        .find_map(|l| l.strip_prefix(&format!("{}=", k)).map(|v| v.trim_matches('"').to_string())).unwrap_or_default()
}
/// What is updated: the system, or FreeTNU below it.
fn os() -> String { let n = os_field("NAME"); if n.is_empty() { String::from("FreeTNU") } else { n } }
fn quoted(codename: &str) -> String { if codename.is_empty() { String::new() } else { format!(" \"{}\"", codename) } }
fn conf(k: &str) -> String {
    fs::read_to_string(&format!("/etc/{}.conf", me())).unwrap_or_default().lines()
        .find_map(|l| l.strip_prefix(&format!("{}=", k)).map(|v| v.trim().to_string())).unwrap_or_default()
}
fn field(text: &str, k: &str) -> String {
    text.lines().find_map(|l| l.strip_prefix(&format!("{}:", k)).map(|v| v.trim().to_string())).unwrap_or_default()
}
fn vercmp(a: &str, b: &str) -> core::cmp::Ordering {
    let p = |s: &str| s.split(['.', '-']).map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    p(a).cmp(&p(b))
}
/// The edition this system is (kde-desktop, server, minimal).
fn variant() -> String { os_field("VARIANT_ID") }
/// The edition and version the last update (or the installation) was for.
const EDITION: &str = "/usr/share/freetnu/ota-edition";

/// Is what the server has news for this system? Also when the version is the
/// same, but the files of this edition never came: an update made for every
/// edition, or a system that has become a desktop since.
fn wanted(r: &Remote) -> bool {
    if newer(&r.version) { return true; }
    let have = fs::read_to_string(EDITION).unwrap_or_default();
    !r.variant.is_empty() && r.variant == variant() && r.version == os_field("VERSION_ID") && !have.starts_with(&format!("{} ", r.variant))
}

/// For the desktop's settings (tnu-updated): lines `@progress PCT TEXT`.
fn step(pct: u32, text: &str) { if env::args().iter().any(|a| a == "--progress") { println!("@progress {} {}", pct, text); tnu::io::flush(); } }

fn newer(v: &str) -> bool { match vercmp(v, &os_field("VERSION_ID")) { core::cmp::Ordering::Greater => true, core::cmp::Ordering::Equal => unfinished(), _ => false } }
/// The files of this version are here, but the computer runs the kernel of an
/// older one and no update to it has come to its end: it was stopped half way
/// (no memory, no current). It is done again.
fn unfinished() -> bool {
    if me() != FREETNU || fs::exists(DERIVED) || live() { return false; }
    // (its kernel could not be written)
    if !kernel_files().is_empty() { return true; }
    let cur = os_field("VERSION_ID");
    tnu::merge::kernel().is_some_and(|k| vercmp(&k, &cur) == core::cmp::Ordering::Less) && !fs::read_to_string(&history()).unwrap_or_default().lines().any(|l| l.split('\t').nth(2) == Some(&cur))
}

// ------------------------------------------------------------------ signatures

/// Name of the key in /etc/tnu-update/keys that signed `data`, if any.
fn verify_sig(data: &[u8], sig_hex: &str) -> Option<String> {
    let sig = tnu::sign::hex_decode(sig_hex.split_whitespace().next().unwrap_or(""))?;
    for e in fs::read_dir(&keys()).unwrap_or_default() {
        if !e.name.ends_with(".pub") { continue; }
        let Ok(k) = fs::read_to_string(&fs::join(&keys(), &e.name)) else { continue };
        let Some(kb) = tnu::sign::hex_decode(k.lines().find(|l| !l.starts_with('#') && !l.trim().is_empty()).unwrap_or("")) else { continue };
        let Ok(kb): Result<[u8; 32], _> = kb.try_into() else { continue };
        if tnu::sign::verify(&kb, data, &sig) { return Some(e.name.clone()); }
    }
    None
}

// ------------------------------------------------------------------ bundles

struct Bundle { path: String, version: String, codename: String, notes: String, released: String, signed_by: Option<String>, data: Vec<u8> }

fn read_bundle(path: &str) -> Result<Bundle, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {}", path, sys::strerror(e)))?;
    if let Ok(sum) = fs::read_to_string(&format!("{}.sha256", path)) {
        let want = sum.split_whitespace().next().unwrap_or("");
        if tnu::sha256::hex(&data) != want { return Err(format!("{}: SHA-256 verification FAILED", path)); }
    }
    // a downloaded bundle keeps its signed manifest next to it: both must match
    let mut signed_by = None;
    if let Ok(man) = fs::read(&format!("{}.manifest", path)) {
        let sig = fs::read_to_string(&format!("{}.manifest.sig", path)).unwrap_or_default();
        let Some(k) = verify_sig(&man, &sig) else { return Err(format!("{}: signature verification FAILED (unknown key or tampered manifest)", path)) };
        let want = field(&String::from_utf8_lossy(&man), "SHA256");
        if tnu::sha256::hex(&data) != want { return Err(format!("{}: SHA-256 does not match the signed manifest", path)); }
        signed_by = Some(k);
    }
    // bundles are gzip-compressed ustar archives (plain ustar is accepted too)
    let data = if tnu::inflate::is_gzip(&data) { tnu::inflate::gunzip(&data).map_err(|e| format!("{}: {}", path, e))? } else { data };
    let entries = tar::read(&data);
    let m = entries.iter().find(|e| e.path == "UPDATE/manifest").ok_or("not an update bundle (missing UPDATE/manifest)")?;
    let text = String::from_utf8_lossy(&m.data).into_owned();
    let arch = Some(field(&text, "Architecture")).filter(|a| !a.is_empty()).unwrap_or(String::from("x86_64"));
    if arch != sys::MACHINE { return Err(format!("{}: this update is for {}, this computer is {}", path, arch, sys::MACHINE)); }
    Ok(Bundle { path: path.to_string(), version: field(&text, "Version"), codename: field(&text, "Codename"), notes: field(&text, "Notes"),
        released: field(&text, "Released"), signed_by, data })
}

/// `VERSION` of SYSTEM-VERSION[-EDITION].tnuup, whatever the system is called
fn name_version(n: &str) -> Option<&str> {
    n.strip_suffix(".tnuup")?.split_once('-')?.1.split('-').next().filter(|v| v.starts_with(|c: char| c.is_ascii_digit()))
}

/// Remove the bundles downloaded for this version and older ones.
fn clean_incoming() {
    for e in fs::read_dir(&incoming()).unwrap_or_default() {
        let f = fs::join(&incoming(), &e.name);
        // (those with a manifest came from the server; others were put there by hand)
        if e.name.ends_with(".tnuup.part") { sys::unlink(&f); }
        if name_version(&e.name).is_none_or(newer) || !fs::exists(&format!("{}.manifest", f)) { continue; }
        for x in ["", ".manifest", ".manifest.sig", ".sha256"] { sys::unlink(&format!("{}{}", f, x)); }
    }
}

fn candidates() -> Vec<Bundle> {
    let mut v: Vec<Bundle> = fs::read_dir(&incoming()).unwrap_or_default().into_iter()
        // (reading one takes a while: not those that cannot be newer, by their name)
        .filter(|e| e.name.ends_with(".tnuup") && name_version(&e.name).is_none_or(newer))
        .filter_map(|e| read_bundle(&fs::join(&incoming(), &e.name)).ok()).collect();
    v.sort_by(|a, b| vercmp(&a.version, &b.version));
    v
}

// ------------------------------------------------------------------ online

fn curl(url: &str, out: &str, quiet: bool) -> Result<(), String> {
    let Some(curl) = tnu::process::find_in_path("curl") else { return Err(String::from("curl is not installed (tpkg install curl)")) };
    let mut args = vec!["curl", if quiet { "-fsL" } else { "-fsSL" }, "--retry", "2", "--connect-timeout", "10", "-A", "tnu-update/0.2 (FreeTNU)", "-o", out, url];
    if !quiet && url.ends_with(".tnuup") && !env::args().iter().any(|a| a == "--progress") { args[1] = "-fL"; args.insert(2, "--progress-bar"); }
    let code = match tnu::process::spawn(&curl, &args, &env::vars()) {
        Ok(pid) => tnu::process::wait(pid),
        Err(e) => return Err(format!("cannot start curl: {}", sys::strerror(e))),
    };
    match code {
        0 => Ok(()),
        22 => Err(format!("{}: not found on the server", url)),
        6 => Err(String::from("could not resolve the update server (is the network up?)")),
        7 | 28 => Err(String::from("could not connect to the update server")),
        c => Err(format!("{}: download failed (curl exit {})", url, c)),
    }
}

/// The notes stand on one line of the manifest, with `\n` where a new one begins.
fn lines(s: &str) -> String { s.replace("\\n", "\n  ") }

struct Remote { manifest: Vec<u8>, sig: String, version: String, codename: String, released: String, notes: String, bundle: String, size: u64, variant: String }

/// Fetch and verify `<Server>/<Channel>.manifest`.
fn remote(quiet: bool) -> Result<Remote, String> {
    let server = conf("Server");
    if server.is_empty() { return Err(String::from("no Server= in the settings of the updates")); }
    let mut ch = { let c = conf("Channel"); if c.is_empty() { String::from("stable") } else { c } };
    if sys::MACHINE != "x86_64" { ch = format!("{}-{}", ch, sys::MACHINE); }
    let tmp = fs::temp_file("tnu-update", 0o600).map_err(|e| format!("/tmp: {}", sys::strerror(e)))?;
    let base = server.trim_end_matches('/');
    // the bundle for this edition; a server without one has the bundle of the
    // base system, which every edition can use
    let mut name = format!("{}-{}", ch, variant());
    if variant().is_empty() || variant() == "minimal" || curl(&format!("{}/{}.manifest", base, name), &tmp, true).is_err() {
        name = ch;
        curl(&format!("{}/{}.manifest", base, name), &tmp, quiet)?;
    }
    let manifest = fs::read(&tmp).unwrap_or_default();
    let r = curl(&format!("{}/{}.manifest.sig", base, name), &tmp, quiet);
    let sig = fs::read_to_string(&tmp).unwrap_or_default();
    sys::unlink(&tmp);
    r.map_err(|_| String::from("the server has no signature for this manifest: refusing it"))?;
    if verify_sig(&manifest, &sig).is_none() { return Err(String::from("manifest signature verification FAILED: refusing the update")); }
    let t = String::from_utf8_lossy(&manifest).into_owned();
    let bundle = field(&t, "Bundle");
    if bundle.is_empty() || bundle.contains('/') || !bundle.ends_with(".tnuup") { return Err(String::from("malformed manifest")); }
    Ok(Remote { version: field(&t, "Version"), codename: field(&t, "Codename"), released: field(&t, "Released"), notes: field(&t, "Notes"),
        variant: field(&t, "Variant"),
        size: field(&t, "Size").parse().unwrap_or(0), bundle, manifest, sig })
}

/// Download the bundle the remote manifest names into INCOMING; returns its path.
fn download(r: &Remote) -> Result<String, String> {
    let _ = fs::mkdir_p(&incoming(), 0o755);
    let dest = fs::join(&incoming(), &r.bundle);
    if read_bundle(&dest).map(|b| b.signed_by.is_some()).unwrap_or(false) { return Ok(dest); }
    println!("Downloading {} ({})", r.bundle, util::human_size(r.size));
    let part = format!("{}.part", dest);
    let sum = field(&String::from_utf8_lossy(&r.manifest), "SHA256");
    let good = || match fs::read(&part) {
        Ok(d) if tnu::sha256::hex(&d) == sum => Ok(()),
        Ok(_) => { sys::unlink(&part); Err(String::from("downloaded bundle does not match the signed checksum: discarded")) }
        Err(e) => Err(format!("{}: {}", part, sys::strerror(e))),
    };
    let at = |base: &str| format!("{}/{}", base.trim_end_matches('/'), r.bundle);
    let mirror = conf("Mirror");
    let copied = !mirror.is_empty() && match curl(&at(&mirror), &part, true).and_then(|_| good()) {
        Ok(()) => true,
        Err(e) => { println!("Not from the mirror ({}): from the server", e); false }
    };
    if !copied { curl(&at(&conf("Server")), &part, false)?; good()?; }
    let _ = fs::write(&format!("{}.manifest", dest), &r.manifest);
    let _ = fs::write(&format!("{}.manifest.sig", dest), r.sig.as_bytes());
    sys::unlink(&format!("{}.sha256", dest));
    if sys::rename(&part, &dest) < 0 { return Err(String::from("cannot store the bundle")); }
    Ok(dest)
}

// ------------------------------------------------------------------ boot files on the ESP

/// The disk holding the persistent root and its ESP: (disk device, sector size, ESP first LBA, ESP sectors).
fn find_esp() -> Option<(String, u64, u64, u64)> {
    let st = sys::persist_status();
    let root = st.lines().find_map(|l| l.strip_prefix("device=/dev/"))?;
    // (an encrypted system is on a mapped device)
    let root = fs::block_below(root).into_iter().next()?;
    let devs = sys::block_devices();
    let (disk, ss) = devs.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|f| f.len() >= 4 && f[3] != "part" && root.starts_with(f[0]))
        .max_by_key(|f| f[0].len()).map(|f| (f[0].to_string(), f[2].parse::<u64>().unwrap_or(512)))?;
    let dev = format!("/dev/{}", disk);
    let fd = sys::open(&dev, sys::O_RDONLY, 0);
    if fd < 0 { return None; }
    // another system on this disk has one too: ours is the one in fstab, or
    // the one with the name the installer gives it and our kernel on it
    let tab = fs::read_to_string("/etc/fstab").unwrap_or_default();
    let ours = tab.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|w| w.len() > 1 && w[1] == "/boot/efi").and_then(|w| w[0].strip_prefix("PARTUUID=").map(|u| u.trim_matches('"').to_string()));
    let mut l = diskfmt::gpt_partitions(fd as i32, ss).unwrap_or_default();
    if let Some(u) = ours { l.retain(|p| p.3.eq_ignore_ascii_case(&u)); } else { l.retain(|p| p.0 == "ESP"); }
    if l.len() > 1 { l.retain(|p| diskfmt::has_file(fd as i32, p.1 * ss, "boot/freetnu")); }
    sys::close(fd as i32);
    let (_, start, len, _) = l.into_iter().next()?;
    Some((dev, ss, start, len))
}

/// The ESP as a directory, for `f`. Only what changes is written, and no more
/// of it is in memory than that: the live system beside the kernel is over a
/// GiB on a desktop. (Until 0.7 all of it was read, and the partition made anew.)
fn with_esp(f: impl FnOnce(&str) -> Result<(), String>) -> Result<bool, String> {
    let Some((disk, ss, start, _)) = find_esp() else { return Ok(false) };
    let disk = fs::basename(&disk).to_string();
    let first = format!("{}", start * ss / 512);
    let part = fs::read_dir(&format!("/sys/block/{}", disk)).unwrap_or_default().into_iter().map(|e| e.name)
        .find(|n| n.starts_with(&disk) && fs::read_to_string(&format!("/sys/block/{}/{}/start", disk, n)).is_ok_and(|t| t.trim() == first))
        .ok_or_else(|| format!("the partition at sector {} of /dev/{} is not known", start, disk))?;
    let dev = format!("/dev/{}", part);
    let here = fs::read_to_string("/proc/mounts").unwrap_or_default().lines().map(|l| l.split(' ').collect::<Vec<_>>())
        .find(|w| w.len() > 3 && w[0] == dev && w[3].split(',').any(|o| o == "rw")).map(|w| w[1].replace("\\040", " "));
    if let Some(d) = here { let r = f(&d); sys::sync(); return r.map(|_| true); }
    let d = "/run/tnu-update.esp";
    let _ = fs::mkdir_p(d, 0o700);
    let m = sys::mount(&dev, d, "vfat", 2 | 4 | 8);
    if m < 0 { sys::rmdir(d); return Err(format!("{} cannot be mounted: {}", dev, sys::strerror(m))); }
    let r = f(d);
    sys::sync();
    let u = sys::umount_idle(d);
    sys::rmdir(d);
    r?;
    if u < 0 { return Err(format!("{}: {}", dev, sys::strerror(u))); }
    Ok(true)
}

/// Write a file, down to the disk, and see that it can be read again.
fn put(path: &str, data: &[u8]) -> Result<(), String> {
    let bad = |e: i64| format!("{}: {}", fs::basename(path), sys::strerror(e));
    let w = fs::File::create(path, 0o644).and_then(|f| if !f.write(data) { Err(-28) } else if sys::fsync(f.fd) < 0 { Err(-5) } else { Ok(()) });
    let r = match w.and_then(|_| fs::read(path)) { Err(e) => Err(bad(e)), Ok(d) if d != data => Err(format!("{}: what was written is not what is read", fs::basename(path))), Ok(_) => return Ok(()) };
    sys::unlink(path);
    r
}

/// The same beside the file it replaces, which then gives it its name.
fn replace(path: &str, data: &[u8]) -> Result<(), String> {
    let new = format!("{}.new", path);
    put(&new, data)?;
    let r = sys::rename(&new, path);
    if r < 0 { sys::unlink(&new); return Err(format!("{}: {}", fs::basename(path), sys::strerror(r))); }
    Ok(())
}

/// Add a boot entry for the previous kernel (once) to a limine.conf.
fn add_previous_entry(conf: &str) -> String {
    if conf.contains("boot():/boot/freetnu.old") { return conf.to_string(); }
    let cmdline = conf.split("\n/").nth(1).and_then(|e| e.lines().find_map(|l| l.trim().strip_prefix("cmdline:"))).unwrap_or(" init=/sbin/bootd").trim();
    let name = release_field(&fs::read_to_string("/etc/os-release").unwrap_or_default(), "NAME");
    format!("{}\n/{} (previous kernel)\n    protocol: limine\n    path: boot():/boot/freetnu.old\n    cmdline: {}\n", conf.trim_end(), if name.is_empty() { "FreeTNU" } else { &name }, cmdline)
}

/// Is the root in memory (booted from the image) and not on a disk?
fn live() -> bool {
    fs::read_to_string("/proc/mounts").unwrap_or_default().lines().filter(|l| l.split_whitespace().nth(1) == Some("/")).last().is_none_or(|l| !l.starts_with("/dev/"))
}

/// The bundle brings its kernel as a file of the system, with its version in the
/// name, and the new system puts it where it is started from: `migrate` runs
/// this also when the program that applies the update is an old one.
const KERNELS: &str = "/usr/lib/freetnu/kernel-";

fn kernel_files() -> Vec<(String, String)> {
    let (dir, name) = (fs::dirname(KERNELS), fs::basename(KERNELS).to_string());
    fs::read_dir(&dir).unwrap_or_default().into_iter().filter_map(|e| e.name.strip_prefix(&name).map(|v| (v.to_string(), fs::join(&dir, &e.name)))).collect()
}

/// None: there was no new kernel.
fn new_kernel() -> Option<Result<bool, String>> {
    let l = kernel_files();
    let (_, path) = l.iter().max_by(|a, b| vercmp(&a.0, &b.0))?;
    let r = fs::read(path).map_err(|e| format!("{}: {}", path, sys::strerror(e))).and_then(|k| update_boot(&k));
    if r.is_ok() { for (_, p) in &l { sys::unlink(p); } }
    Some(r)
}

fn update_boot(kernel: &[u8]) -> Result<bool, String> {
    with_esp(|d| {
        let now = format!("{}/boot/freetnu", d);
        let (old, new) = (format!("{}.old", now), format!("{}.new", now));
        if fs::read(&now).is_ok_and(|k| k == kernel) { return Ok(()); }
        sys::unlink(&new);
        // (the one before the previous goes only if there is no room for three)
        let room = sys::statfs(d).map_or(0, |(size, _, free)| size * free);
        if fs::exists(&now) && room < kernel.len() as u64 + (1 << 20) { sys::unlink(&old); }
        put(&new, kernel)?;
        if fs::exists(&now) {
            for c in ["boot/limine/limine.conf", "EFI/BOOT/limine.conf"] {
                let c = format!("{}/{}", d, c);
                if let Ok(text) = fs::read_to_string(&c) { let n = add_previous_entry(&text); if n != text { replace(&c, n.as_bytes())?; } }
            }
            sys::unlink(&old);
            let r = sys::rename(&now, &old);
            if r < 0 { return Err(format!("the old kernel: {}", sys::strerror(r))); }
        }
        let r = sys::rename(&new, &now);
        if r < 0 { sys::rename(&old, &now); return Err(format!("the new kernel: {}", sys::strerror(r))); }
        Ok(())
    })
}

/// Put the previous kernel back (used by rollback).
fn restore_boot() -> Result<bool, String> {
    with_esp(|d| {
        let now = format!("{}/boot/freetnu", d);
        let old = fs::read(&format!("{}.old", now)).map_err(|_| String::from("no previous kernel on the ESP"))?;
        replace(&now, &old)
    })
}

// ------------------------------------------------------------------ commands

/// The boot check leaves a note that login shows (it never prints on the console).
fn notice(text: &str) {
    let _ = fs::mkdir_p("/run/motd.d", 0o755);
    let _ = fs::write("/run/motd.d/50-update", format!("{}\n", text).as_bytes());
}

fn check(boot: bool) -> i32 {
    let cur = os_field("VERSION_ID");
    if !boot { println!("Current system: {} {} (channel: {})", os_field("NAME"), cur, conf("Channel")); }
    if let Some(b) = candidates().into_iter().filter(|b| newer(&b.version)).last() {
        if boot { notice(&format!("  * {} {} is available: sudo {} apply", os(), b.version, me())); return 0; }
        println!("\x1b[1;32mUpdate available:\x1b[0m {} {}{} ({}) — run 'sudo {} apply'", os(), b.version, quoted(&b.codename), b.released, me());
        if !boot && !b.notes.is_empty() { println!("  {}", lines(&b.notes)); }
        return 0;
    }
    match remote(true) {
        Ok(r) if wanted(&r) => {
            if boot { notice(&format!("  * {} {} is available ({}): sudo {} apply", os(), r.version, util::human_size(r.size), me())); return 0; }
            println!("\x1b[1;32mUpdate available:\x1b[0m {} {}{} ({}, {}) — run 'sudo {} apply'", os(), r.version, quoted(&r.codename), r.released, util::human_size(r.size), me());
            if !boot && !r.notes.is_empty() { println!("  {}", lines(&r.notes)); }
        }
        Ok(_) => if !boot { println!("System is up to date."); },
        Err(e) => if !boot { println!("System is up to date with the local bundles. Online check: \x1b[33m{}\x1b[0m", e); },
    }
    0
}

/// Unlink `p` unless it is a directory.
fn clear(p: &str) { if sys::lstat(p).map(|s| !s.is_dir()).unwrap_or(false) { sys::unlink(p); } }

/// The packages of this system's edition, from its profile.
fn profile_packages() -> Vec<String> {
    let v = variant();
    for e in fs::read_dir("/usr/share/freetnu/profiles").unwrap_or_default() {
        let t = fs::read_to_string(&format!("/usr/share/freetnu/profiles/{}", e.name)).unwrap_or_default();
        if v.is_empty() || !t.lines().any(|l| l.strip_prefix("variant_id=") == Some(&v)) { continue; }
        return t.lines().filter_map(|l| l.strip_prefix("packages=")).flat_map(|l| l.split_whitespace()).map(String::from).collect();
    }
    Vec::new()
}

/// Install what this release added to the edition. What was in it before and
/// is gone was removed by the administrator, and stays so.
fn new_packages() {
    // (what is in the system that is made from us is its own affair)
    if base() { return; }
    let list = format!("/var/{}/edition-packages", me());
    let seen = fs::read_to_string(&list).unwrap_or_default();
    let all = profile_packages();
    let add: Vec<&str> = all.iter().map(|s| s.as_str()).filter(|p| !seen.lines().any(|l| l == *p) && !fs::exists(&format!("/var/tpkg/installed/{}", p))).collect();
    if !add.is_empty() {
        println!("      new in this edition: {}", add.join(", "));
        let mut args = vec!["tpkg", "install", "-y"];
        args.extend(&add);
        if tnu::process::run(&args) != 0 { println!("      some could not be installed; {} tries again next time", me()); return; }
    }
    if !all.is_empty() { let _ = fs::write(&list, (all.join("\n") + "\n").as_bytes()); }
}

/// `SHA256  PATH` of the files of /etc as this version shipped them: what is
/// different on the disk was changed by the administrator and stays.
use tnu::setup::ETC_SUMS;

fn sum_of(sums: &str, path: &str) -> Option<String> { sums.lines().find_map(|l| l.split_once("  ").filter(|(_, p)| *p == path).map(|(h, _)| h.to_string())) }

/// The list of the shipped files of /etc after an update that left the files in
/// `skip` alone: for those, and for what the bundle does not know, the old line.
fn joined_sums(old: &str, new: &str, skip: &BTreeSet<String>) -> String {
    let path = |l: &str| l.split_once("  ").map(|(_, p)| p.to_string()).unwrap_or_default();
    let took: Vec<&str> = new.lines().filter(|l| !skip.contains(&path(l))).collect();
    let have: BTreeSet<String> = took.iter().map(|l| path(l)).collect();
    took.into_iter().chain(old.lines().filter(|l| !have.contains(&path(l)))).map(|l| format!("{}\n", l)).collect()
}

/// Put the files of the bundle in their places, but not those in `skip`.
fn apply_overlay(entries: &[tar::Entry], skip: &BTreeSet<String>) -> Result<usize, String> {
    let mut n = 0;
    let old = fs::read_to_string(ETC_SUMS).unwrap_or_default();
    let mut kept: Vec<String> = Vec::new();
    // a package installed here may have replaced a file of the base system
    // (GNU tar, iproute2...): tpkg updates that one
    let mut owned = BTreeSet::new();
    for p in fs::read_dir("/var/tpkg/installed").unwrap_or_default() {
        for l in fs::read_to_string(&format!("/var/tpkg/installed/{}/files", p.name)).unwrap_or_default().lines() { owned.insert(l.trim_start_matches('/').to_string()); }
    }
    for e in entries {
        let Some(rel) = e.path.strip_prefix("system/") else { continue };
        let rel = rel.trim_end_matches('/');
        if rel.is_empty() || rel.split('/').any(|c| c == "..") || e.kind != b'5' && skip.contains(rel) { continue; }
        // a package has replaced this file: the new version waits with the
        // old one, for when the package goes
        let aside = e.kind != b'5' && owned.contains(rel);
        let dest = if aside { format!("{}/{}", tnu::setup::REPLACED, rel) } else { format!("/{}", rel) };
        if aside && sys::lstat(&dest).is_err() { continue; }
        let _ = fs::mkdir_p(&fs::dirname(&dest), 0o755);
        let mode = e.mode & 0o7777;
        match e.kind {
            b'5' => { let _ = fs::mkdir_p(&dest, mode); }
            b'2' => { clear(&dest); if sys::symlink(&e.link, &dest) < 0 { return Err(format!("symlink {}", dest)); } n += 1; }
            b'1' => {
                let t = e.link.trim_start_matches("./").trim_start_matches("system/");
                let target = if owned.contains(t) { format!("{}/{}", tnu::setup::REPLACED, t) } else { format!("/{}", t) };
                clear(&dest);
                if sys::link(&target, &dest) < 0 { return Err(format!("link {} -> {}", dest, target)); }
                n += 1;
            }
            b'0' | b'7' => {
                // the bundle has the live system's files
                let text = |x: &tar::Entry| String::from_utf8_lossy(&x.data).into_owned();
                let form = if dest == ETC_SUMS {
                    let new = tnu::setup::installed_sums(&text(e), |p| entries.iter().find(|x| x.path.strip_prefix("system/") == Some(p)).map(text));
                    Some(if skip.is_empty() { new } else { joined_sums(&old, &new, skip) })
                } else { tnu::setup::installed_form(rel, &text(e)) };
                let data: &[u8] = form.as_ref().map_or(&e.data[..], |t| t.as_bytes());
                if rel.starts_with("etc/") {
                    if let Ok(now) = fs::read(&dest) {
                        let have = tnu::sha256::hex(&now);
                        let new = tnu::sha256::hex(data);
                        // (versions before 0.5.1 have no list)
                        let shipped = sum_of(&old, rel);
                        if rel != "etc/os-release" && shipped.as_ref().is_some_and(|s| have != *s && have != new) {
                            if shipped != Some(new) { let _ = fs::write_mode(&format!("{}.new", dest), data, mode); kept.push(dest.clone()); }
                            continue;
                        }
                    }
                }
                // write next to the file, then rename: running programs keep their old copy
                let tmp = format!("{}.tnuup-new", dest);
                if fs::write_mode(&tmp, data, mode).is_err() { sys::unlink(&tmp); return Err(format!("write {}", dest)); }
                sys::chmod(&tmp, mode);
                clear(&dest);
                if sys::rename(&tmp, &dest) < 0 { return Err(format!("rename {}", dest)); }
                n += 1;
            }
            _ => {}
        }
    }
    for k in &kept { println!("      {} was changed on this system and stays; the new version is {}.new", k, k); }
    Ok(n)
}

/// Everybody could open the sound card and the camera before 0.7; since then
/// it takes the groups audio and video. Whoever has an account keeps both
/// (once: what the administrator takes away later stays away).
fn device_groups() {
    use tnu::setup::DEVICE_GROUPS_DONE as DONE;
    if fs::exists(DONE) { return; }
    let groups = tnu::users::DEVICE_GROUPS.join(",");
    for u in tnu::users::all().iter().filter(|u| (1000..60000).contains(&u.uid)) {
        if process::run(&["usermod", "-aG", &groups, &u.name]) != 0 { eprintln!("tnu-update: {} is not in the groups {}", u.name, groups); }
    }
    let _ = fs::mkdir_p("/var/lib/freetnu", 0o755);
    let _ = fs::write(DONE, b"");
}

/// What a system installed by a version before 0.5.1 needs besides new files.
/// The hook of every update runs this from the new system, because the program
/// that applies the update is the old one.
fn migrate() -> i32 {
    if sys::geteuid() != 0 { eprintln!("{}: must be run as root", me()); return 1; }
    if live() { for (_, p) in kernel_files() { sys::unlink(&p); } return 0; }
    // (a system made from FreeTNU may have a newer kernel than this one)
    let runs = tnu::merge::kernel().unwrap_or_default();
    for (v, p) in kernel_files() { if vercmp(&v, &runs) == core::cmp::Ordering::Less { sys::unlink(&p); } }
    match new_kernel() {
        None => {}
        Some(Ok(_)) => println!("      new kernel written to the EFI system partition (previous one kept as a boot entry): restart the computer to use it"),
        Some(Err(e)) => { eprintln!("{}: could not write the kernel: {}. The computer goes on with the one it has; 'sudo {} apply' tries again", me(), e, me()); return 1; }
    }
    device_groups();
    // the old program wrote the live system's texts here: how to know it
    let file = |p: &str| fs::read_to_string(&format!("/{}", p)).ok();
    if !file("etc/issue").is_some_and(|t| t.contains("sysinstall")) { return 0; }
    // every account had 0 as the day of its last password change: "change it now"
    let day = tnu::users::today().to_string();
    let shadow: String = file("etc/shadow").unwrap_or_default().lines().map(|l| {
        let mut f: Vec<&str> = l.split(':').collect();
        if f.len() > 2 && f[2] == "0" { f[2] = &day; }
        format!("{}\n", f.join(":"))
    }).collect();
    if !shadow.is_empty() {
        if let Err(e) = tnu::bootd::put("/etc/shadow", shadow.as_bytes(), 0o600) { eprintln!("{}: /etc/shadow: {}", me(), sys::strerror(e)); return 1; }
    }
    // replaced by 70-firstboot
    for p in ["/etc/bootd/services/70-firstboot-fetch.service", "/etc/bootd/scripts/firstboot-fetch.sh"] { sys::unlink(p); }
    let sums = fs::read_to_string(ETC_SUMS).unwrap_or_default();
    let _ = fs::write(ETC_SUMS, tnu::setup::installed_sums(&sums, file).as_bytes());
    for p in ["etc/motd", "etc/os-release", "etc/issue"] {
        if let Some(n) = file(p).and_then(|t| tnu::setup::installed_form(p, &t)) { let _ = tnu::bootd::put(&format!("/{}", p), n.as_bytes(), 0o644); }
    }
    0
}

/// A system made from FreeTNU had one program for its updates before, which was
/// this one: what it has kept goes to the new one.
fn move_in() {
    let (from, to) = (format!("/var/{}", FREETNU), format!("/var/{}", me()));
    // (only the old one has written this list: below a system FreeTNU has none)
    if me() == FREETNU || !fs::exists(&format!("{}/edition-packages", from)) { return; }
    let _ = fs::mkdir_p(&to, 0o755);
    for f in ["history", "edition-packages"] { if !fs::exists(&format!("{}/{}", to, f)) { sys::rename(&format!("{}/{}", from, f), &format!("{}/{}", to, f)); } }
}

/// The version before knows nothing of two programs: it gets its settings and
/// its keys back where it looks for them.
fn move_out() {
    if let Ok(c) = fs::read(&format!("/etc/{}.conf", me())) { let _ = fs::write(&format!("/etc/{}.conf", FREETNU), &c); }
    for e in fs::read_dir(&keys()).unwrap_or_default() {
        if let Ok(k) = fs::read(&fs::join(&keys(), &e.name)) { let _ = fs::write(&format!("/etc/{}/keys/{}", FREETNU, e.name), &k); }
    }
    for f in ["history", "edition-packages"] { sys::rename(&format!("/var/{}/{}", me(), f), &format!("/var/{}/{}", FREETNU, f)); }
    let _ = fs::remove_all(&format!("/var/{}", me()));
    for f in [DERIVED, BASE] { sys::unlink(f); }
}

fn apply(path: Option<&String>, yes: bool) -> i32 {
    if sys::geteuid() != 0 { eprintln!("{}: must be run as root", me()); return 1; }
    move_in();
    if live() && !env::args().iter().any(|x| x == "--live") {
        eprintln!("{}: this is the live system, which starts afresh at every boot: install {} to update it, or download the new image", me(), os());
        return 1;
    }
    let cur = os_field("VERSION_ID");
    let mut b = match path {
        Some(p) => match read_bundle(p) { Ok(b) => b, Err(e) => { eprintln!("{}: {}", me(), e); return 1; } },
        None => match candidates().into_iter().filter(|b| newer(&b.version)).last() {
            Some(b) => b,
            None => match remote(false) {
                Ok(r) if wanted(&r) => match { step(2, "Downloading the update"); download(&r) }.and_then(|p| read_bundle(&p)) {
                    Ok(b) => b,
                    Err(e) => { eprintln!("{}: {}", me(), e); return 1; }
                },
                Ok(_) => { println!("System is up to date."); return 0; }
                Err(e) => { println!("System is up to date with the local bundles (online check: {}).", e); return 0; }
            },
        },
    };
    let entries = tar::read(&b.data);
    b.data = Vec::new(); // (once in memory is enough)
    let inside = |p: &str| entries.iter().find(|e| e.path.strip_prefix("system") == Some(p)).map(|e| String::from_utf8_lossy(&e.data).into_owned());
    // on a system made from FreeTNU a bundle is for the one or for the other
    let derived = fs::exists(DERIVED);
    if let (true, Some(r)) = (derived, inside("/etc/os-release")) {
        let of = release_field(&r, "NAME");
        if of != os() { eprintln!("{}: {} is an update of {}{}", me(), b.path, of, if of == "FreeTNU" { format!(": sudo {} apply", FREETNU) } else if base() { format!(": sudo {} apply", tool()) } else { String::new() }); return 1; }
    }
    // FreeTNU leaves alone what the system has made of it. The system leaves
    // FreeTNU alone when a newer one than its own is here already (unless this
    // is a step back: then all of it goes back)
    let list = inside(DERIVED);
    // (which FreeTNU is in it stands beside its files, or among them)
    let below = entries.iter().find(|e| e.path == "UPDATE/base-release").map(|e| String::from_utf8_lossy(&e.data).into_owned()).or_else(|| inside(BASE));
    let mut skip = BTreeSet::new();
    let mut ahead = false;
    // (before 0.8 it was not among the files of the system)
    let kernel = entries.iter().find(|e| e.path == "boot/freetnu" || e.path.strip_prefix("system").is_some_and(|p| p.starts_with(KERNELS)));
    if base() { skip = listed(&fs::read_to_string(DERIVED).unwrap_or_default(), "-"); }
    else if let (true, Some(l), Some(r)) = (derived, &list, &below) {
        let have = release_field(&fs::read_to_string(BASE).unwrap_or_default(), "VERSION_ID");
        ahead = vercmp(&release_field(r, "VERSION_ID"), &have) == core::cmp::Ordering::Less && vercmp(&b.version, &cur) != core::cmp::Ordering::Less;
        if ahead { skip = listed(l, "="); if let Some(k) = &kernel { skip.insert(k.path.trim_start_matches("system/").to_string()); } skip.insert(BASE.trim_start_matches('/').to_string()); println!("FreeTNU {} stays: it is newer than the one in this update", have); }
    }
    println!("\x1b[1m{} system update\x1b[0m  {} → {}{}", os(), cur, b.version, quoted(&b.codename));
    match &b.signed_by { Some(k) => println!("Signed by:     {}", k), None => println!("Signed by:     \x1b[33mnot signed\x1b[0m (local bundle)") }
    if !b.notes.is_empty() { println!("Release notes:\n  {}", lines(&b.notes)); }
    if !yes {
        print!("Apply this update? [Y/n] "); tnu::io::flush();
        let a = tnu::io::read_line_stdin().unwrap_or_default();
        if !a.trim().is_empty() && !a.trim().eq_ignore_ascii_case("y") { println!("Aborted."); return 1; }
    }
    step(50, "Taking a snapshot of the system");
    print!("[1/5] Creating safety snapshot ");
    let s = match snap::create(&format!("pre-update-{}", b.version), "pre-update", &format!("before update {}{} -> {}", if base() { "FreeTNU " } else { "" }, cur, b.version), |_| { print!("."); tnu::io::flush(); }) {
        Ok(s) => { println!(" #{}", s.id); s }
        Err(e) => { println!(); eprintln!("{}: snapshot failed: {} — aborting", me(), e); return 1; }
    };
    step(60, "Installing the new system files");
    println!("[2/5] Applying system overlay from {}", fs::basename(&b.path));
    // a bundle for every edition carries the base system's os-release
    let edition: Vec<String> = fs::read_to_string("/etc/os-release").unwrap_or_default().lines().filter(|l| l.starts_with("VARIANT")).map(String::from).collect();
    match apply_overlay(&entries, &skip) {
        Ok(n) => println!("      {} files updated", n),
        Err(e) => {
            eprintln!("{}: failed: {} — rolling back to snapshot #{}", me(), e, s.id);
            let _ = snap::rollback(s.id, |_| {});
            return 1;
        }
    }
    if !edition.is_empty() {
        let t = fs::read_to_string("/etc/os-release").unwrap_or_default();
        let mut n: String = t.lines().filter(|l| !l.starts_with("VARIANT")).map(|l| format!("{}\n", l)).collect();
        for l in &edition { n.push_str(l); n.push('\n'); }
        if n != t { let _ = tnu::bootd::put("/etc/os-release", n.as_bytes(), 0o644); }
    }
    step(75, "Installing the new kernel");
    println!("[3/5] Updating the kernel");
    let written = match &kernel {
        None => { println!("      no new kernel in this bundle"); Ok(false) }
        Some(_) if ahead => { println!("      the newer one stays"); let _ = fs::mkdir_p(&fs::dirname(KEPT), 0o755); let _ = fs::write(KEPT, format!("{}\n", s.id).as_bytes()); Ok(false) }
        Some(k) if k.path == "boot/freetnu" => update_boot(&k.data),
        Some(_) => new_kernel().unwrap_or(Ok(false)),
    };
    match written {
        Ok(true) => println!("      new kernel written to the EFI system partition (previous one kept as a boot entry)"),
        Ok(false) => {}
        Err(e) => {
            eprintln!("{}: could not write the kernel: {} — rolling back to snapshot #{}", me(), e, s.id);
            let _ = snap::rollback(s.id, |_| {});
            return 1;
        }
    }
    println!("[4/5] Running post-update hooks");
    if let Some(p) = entries.iter().find(|e| e.path == "UPDATE/post-update") {
        if let Err(e) = fs::run_script("post-update", &p.data) { eprintln!("{}: the hook did not run: {}", me(), sys::strerror(e)); }
    }
    if base() {
        let text: String = inside("/etc/os-release").unwrap_or_default().lines().filter(|l| !l.starts_with("VARIANT") && !l.starts_with("BUILD_ID=live")).map(|l| format!("{}\n", l)).collect();
        if !text.is_empty() { let _ = tnu::bootd::put(BASE, text.as_bytes(), 0o644); }
    }
    else if let (false, true, Some(r)) = (ahead, derived, &below) { let _ = tnu::bootd::put(BASE, r.as_bytes(), 0o644); }
    step(80, "Updating the packages");
    println!("[5/5] Upgrading packages");
    tnu::process::run(&["tpkg", "update"]);
    tnu::process::run(&["tpkg", "upgrade", "-y"]);
    let _ = fs::mkdir_p(&fs::dirname(&history()), 0o755);
    new_packages();
    let _ = fs::append(&history(), format!("{}\t{}\t{}\t{}\n", time::now(), cur, b.version, s.id).as_bytes());
    clean_incoming();
    if derived && !base() && list.is_none() { move_out(); }
    sys::sync();
    step(100, "Finished");
    let reboot = !ahead && kernel.is_some();
    println!("\n\x1b[1;32mUpdate to {} {} complete.\x1b[0m{} Roll back any time with: sudo {} rollback", os(), b.version,
        if reboot { " Reboot to start the new kernel." } else { "" }, me());
    0
}

fn main() -> i32 {
    let a = env::args();
    // nothing happens by mistake: not on a question, not on a word that is not known
    if a.iter().skip(1).any(|x| x == "-h" || x == "--help" || x == "help") { println!("{}", usage()); return 0; }
    if let Some(x) = a.iter().skip(1).find(|x| x.starts_with('-') && !["-y", "--yes", "--porcelain", "--boot", "--progress", "--force", "--live", "--last"].contains(&x.as_str())) { eprintln!("{}\nunknown option '{}'", usage(), x); return 1; }
    let yes = a.iter().any(|x| x == "-y" || x == "--yes");
    let args: Vec<String> = a.iter().skip(1).filter(|x| !x.starts_with('-')).cloned().collect();
    match args.first().map(|s| s.as_str()) {
        // for programs: key=value lines
        Some("check") if a.iter().any(|x| x == "--porcelain") => {
            println!("current={}\nname={}\nvariant={}\nchannel={}", os_field("VERSION_ID"), os_field("PRETTY_NAME"), variant(), conf("Channel"));
            if let Some(b) = candidates().into_iter().filter(|b| newer(&b.version)).last() {
                println!("version={}\ncodename={}\nreleased={}\nnotes={}\nsize=0", b.version, b.codename, b.released, b.notes);
                return 0;
            }
            match remote(true) {
                Ok(r) if wanted(&r) => println!("version={}\ncodename={}\nreleased={}\nnotes={}\nsize={}\nbundle={}", r.version, r.codename, r.released, r.notes, r.size, r.bundle),
                Ok(_) => {}
                Err(e) => { println!("error={}", e); return 1; }
            }
            0
        }
        Some("check") | None => check(a.iter().any(|x| x == "--boot")),
        Some("apply") | Some("install") | Some("upgrade") => apply(args.get(1), yes),
        Some("download") | Some("fetch") => {
            if sys::geteuid() != 0 { eprintln!("{}: must be run as root", me()); return 1; }
            match remote(false) {
                Ok(r) if wanted(&r) || a.iter().any(|x| x == "--force") => match download(&r) {
                    Ok(p) => { println!("Saved {} (signature and checksum verified). Apply with: sudo {} apply", p, me()); 0 }
                    Err(e) => { eprintln!("{}: {}", me(), e); 1 }
                },
                Ok(r) => { println!("System is up to date (server has {}).", r.version); 0 }
                Err(e) => { eprintln!("{}: {}", me(), e); 1 }
            }
        }
        Some("migrate") => migrate(),       // for the hook of an update
        Some("rollback") => {
            if sys::geteuid() != 0 { eprintln!("{}: must be run as root", me()); return 1; }
            let Some(s) = snap::list().into_iter().filter(|s| s.kind == "pre-update").last() else { eprintln!("{}: no pre-update snapshot found", me()); return 1 };
            // only the last update can be undone (there is one previous kernel),
            // and on a system made from FreeTNU it may have been one of the other
            let of_base = s.desc.starts_with("before update FreeTNU ");
            if fs::exists(DERIVED) && of_base != base() && !a.iter().any(|x| x == "--last") {
                eprintln!("{}: the last update was not one of {}: sudo {} rollback undoes it", me(), os(), if of_base { String::from(FREETNU) } else { tool() });
                return 1;
            }
            println!("Rolling back to snapshot #{} ({})", s.id, s.desc);
            if let Err(e) = snap::rollback(s.id, |t| println!("  restoring {}", t)) { eprintln!("{}: {}", me(), e); return 1; }
            let kept = fs::read_to_string(KEPT).is_ok_and(|k| k.trim() == format!("{}", s.id));
            match if kept { Err(String::from("the update had not changed it")) } else { restore_boot() } {
                Ok(true) => println!("  previous kernel restored on the EFI system partition (reboot to use it)"),
                Ok(false) => {}
                Err(e) => println!("  kernel left as is: {}", e),
            }
            sys::sync();
            println!("Rollback complete: now running {} {}{}", os(), os_field("VERSION_ID"), if fs::exists(DERIVED) && !base() { format!(" on FreeTNU {}", release_field(&fs::read_to_string(BASE).unwrap_or_default(), "VERSION_ID")) } else { String::new() });
            0
        }
        Some("status") => {
            println!("System:    {} {} ({}, build {})", os_field("NAME"), os_field("VERSION"), os_field("VERSION_ID"), os_field("BUILD_ID"));
            println!("Channel:   {}", conf("Channel"));
            println!("Server:    {}", conf("Server"));
            if !conf("Mirror").is_empty() { println!("Mirror:    {}", conf("Mirror")); }
            println!("Keys:      {}", fs::read_dir(&keys()).unwrap_or_default().iter().filter(|e| e.name.ends_with(".pub")).map(|e| e.name.clone()).collect::<Vec<_>>().join(", "));
            println!("Bundles:   {} in {}", candidates().len(), incoming());
            println!("Boot disk: {}", find_esp().map(|(d, _, s, _)| format!("{} (ESP at sector {})", d, s)).unwrap_or_else(|| String::from("none (live system)")));
            println!("Snapshots: {} ({} pre-update)", snap::list().len(), snap::list().iter().filter(|s| s.kind == "pre-update").count());
            0
        }
        Some("history") => {
            for l in fs::read_to_string(&history()).unwrap_or_default().lines() {
                let f: Vec<&str> = l.split('\t').collect();
                if f.len() == 4 { println!("{}  {} → {}  (snapshot #{})", time::format_iso(f[0].parse().unwrap_or(0)), f[1], f[2], f[3]); }
            }
            0
        }
        Some(x) => { eprintln!("{}\nunknown command '{}'", usage(), x); 1 }
    }
}
