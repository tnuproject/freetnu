//! tnu-update — FreeTNU over-the-air system updater.
//!
//! An update bundle (.tnuup) is a ustar archive:
//!   UPDATE/manifest      Version, Codename, Released, Notes
//!   UPDATE/post-update   optional script run after the overlay is applied
//!   system/...           files overlaid onto / (os-release, configs, binaries)
//! Every update is preceded by an automatic snapshot, so it can be rolled back.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{env, fs, snap, sys, tar, time, util};

tnu::entry!(main);

const INCOMING: &str = "/var/tnu-update/incoming";
const HISTORY: &str = "/var/tnu-update/history";

fn os_field(k: &str) -> String {
    fs::read_to_string("/etc/os-release").unwrap_or_default().lines()
        .find_map(|l| l.strip_prefix(&format!("{}=", k)).map(|v| v.trim_matches('"').to_string())).unwrap_or_default()
}
fn conf(k: &str) -> String {
    fs::read_to_string("/etc/tnu-update.conf").unwrap_or_default().lines()
        .find_map(|l| l.strip_prefix(&format!("{}=", k)).map(|v| v.trim().to_string())).unwrap_or_default()
}
fn vercmp(a: &str, b: &str) -> core::cmp::Ordering {
    let p = |s: &str| s.split('.').map(|x| x.parse::<u64>().unwrap_or(0)).collect::<Vec<_>>();
    p(a).cmp(&p(b))
}

struct Bundle { path: String, version: String, codename: String, notes: String, released: String, data: Vec<u8> }

fn read_bundle(path: &str) -> Result<Bundle, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {}", path, sys::strerror(e)))?;
    if let Ok(sum) = fs::read_to_string(&format!("{}.sha256", path)) {
        let want = sum.split_whitespace().next().unwrap_or("");
        if tnu::sha256::hex(&data) != want { return Err(format!("{}: SHA-256 verification FAILED", path)); }
    }
    let entries = tar::read(&data);
    let m = entries.iter().find(|e| e.path == "UPDATE/manifest").ok_or("not an update bundle (missing UPDATE/manifest)")?;
    let text = String::from_utf8_lossy(&m.data).into_owned();
    let get = |k: &str| text.lines().find_map(|l| l.strip_prefix(&format!("{}:", k)).map(|v| v.trim().to_string())).unwrap_or_default();
    Ok(Bundle { path: path.to_string(), version: get("Version"), codename: get("Codename"), notes: get("Notes"), released: get("Released"), data })
}

fn candidates() -> Vec<Bundle> {
    let mut v: Vec<Bundle> = fs::read_dir(INCOMING).unwrap_or_default().into_iter()
        .filter(|e| e.name.ends_with(".tnuup")).filter_map(|e| read_bundle(&fs::join(INCOMING, &e.name)).ok()).collect();
    v.sort_by(|a, b| vercmp(&a.version, &b.version));
    v
}

fn check(boot: bool) -> i32 {
    let cur = os_field("VERSION_ID");
    if !boot { println!("Current system: {} {} (channel: {})", os_field("NAME"), cur, conf("Channel")); }
    let server = conf("Server");
    if !boot && !server.is_empty() { println!("Update server: {} — \x1b[33mskipped\x1b[0m (network stack not available yet)", server); }
    let newer: Vec<Bundle> = candidates().into_iter().filter(|b| vercmp(&b.version, &cur) == core::cmp::Ordering::Greater).collect();
    match newer.last() {
        Some(b) => {
            println!("\x1b[1;32mUpdate available:\x1b[0m FreeTNU {} \"{}\" ({}) — run 'sudo tnu-update apply'", b.version, b.codename, b.released);
            if !boot && !b.notes.is_empty() { println!("  {}", b.notes); }
        }
        None => if !boot { println!("System is up to date."); },
    }
    0
}

fn apply(path: Option<&String>, yes: bool) -> i32 {
    if sys::geteuid() != 0 { eprintln!("tnu-update: must be run as root"); return 1; }
    let cur = os_field("VERSION_ID");
    let b = match path {
        Some(p) => match read_bundle(p) { Ok(b) => b, Err(e) => { eprintln!("tnu-update: {}", e); return 1; } },
        None => match candidates().into_iter().filter(|b| vercmp(&b.version, &cur) == core::cmp::Ordering::Greater).last() { Some(b) => b, None => { println!("System is up to date."); return 0; } },
    };
    println!("\x1b[1mFreeTNU system update\x1b[0m  {} → {} \"{}\"", cur, b.version, b.codename);
    if !b.notes.is_empty() { println!("Release notes: {}", b.notes); }
    if !yes {
        print!("Apply this update? [Y/n] "); tnu::io::flush();
        let a = tnu::io::read_line_stdin().unwrap_or_default();
        if !a.trim().is_empty() && !a.trim().eq_ignore_ascii_case("y") { println!("Aborted."); return 1; }
    }
    print!("[1/4] Creating safety snapshot ");
    let s = match snap::create(&format!("pre-update-{}", b.version), "pre-update", &format!("before update {} -> {}", cur, b.version), |_| { print!("."); tnu::io::flush(); }) {
        Ok(s) => { println!(" #{}", s.id); s }
        Err(e) => { println!(); eprintln!("tnu-update: snapshot failed: {} — aborting", e); return 1; }
    };
    println!("[2/4] Applying system overlay from {}", fs::basename(&b.path));
    let entries = tar::read(&b.data);
    let mut n = 0;
    for e in &entries {
        let Some(rel) = e.path.strip_prefix("system/") else { continue };
        if rel.is_empty() { continue; }
        let dest = format!("/{}", rel.trim_end_matches('/'));
        if e.kind == b'5' { let _ = fs::mkdir_p(&dest, e.mode & 0o7777); continue; }
        let _ = fs::mkdir_p(&fs::dirname(&dest), 0o755);
        if fs::write_mode(&dest, &e.data, e.mode & 0o7777).is_err() {
            eprintln!("tnu-update: failed writing {} — rolling back to snapshot #{}", dest, s.id);
            let _ = snap::rollback(s.id, |_| {});
            return 1;
        }
        sys::chmod(&dest, e.mode & 0o7777);
        n += 1;
    }
    println!("      {} files updated", n);
    println!("[3/4] Running post-update hooks");
    if let Some(p) = entries.iter().find(|e| e.path == "UPDATE/post-update") {
        let _ = fs::write_mode("/tmp/post-update", &p.data, 0o755);
        tnu::process::run(&["/bin/tsh", "/tmp/post-update"]);
        sys::unlink("/tmp/post-update");
    }
    println!("[4/4] Upgrading packages");
    tnu::process::run(&["tpkg", "update"]);
    tnu::process::run(&["tpkg", "upgrade", "-y"]);
    let _ = fs::mkdir_p("/var/tnu-update", 0o755);
    let _ = fs::append(HISTORY, format!("{}\t{}\t{}\t{}\n", time::now(), cur, b.version, s.id).as_bytes());
    println!("\n\x1b[1;32mUpdate to FreeTNU {} complete.\x1b[0m Roll back any time with: sudo tnu-update rollback", b.version);
    0
}

fn main() -> i32 {
    let a = env::args();
    let yes = a.iter().any(|x| x == "-y" || x == "--yes");
    let args: Vec<String> = a.iter().skip(1).filter(|x| !x.starts_with('-')).cloned().collect();
    match args.first().map(|s| s.as_str()) {
        Some("check") | None => check(a.iter().any(|x| x == "--boot")),
        Some("apply") | Some("install") => apply(args.get(1), yes),
        Some("rollback") => {
            if sys::geteuid() != 0 { eprintln!("tnu-update: must be run as root"); return 1; }
            let Some(s) = snap::list().into_iter().filter(|s| s.kind == "pre-update").last() else { eprintln!("tnu-update: no pre-update snapshot found"); return 1 };
            println!("Rolling back to snapshot #{} ({})", s.id, s.desc);
            match snap::rollback(s.id, |t| println!("  restoring {}", t)) { Ok(()) => { println!("Rollback complete: now running FreeTNU {}", os_field("VERSION_ID")); 0 } Err(e) => { eprintln!("tnu-update: {}", e); 1 } }
        }
        Some("status") => {
            println!("System:   {} {} ({})", os_field("NAME"), os_field("VERSION"), os_field("VERSION_ID"));
            println!("Channel:  {}", conf("Channel"));
            println!("Server:   {}", conf("Server"));
            println!("Bundles:  {} in {}", candidates().len(), INCOMING);
            println!("Snapshots: {} ({} pre-update)", snap::list().len(), snap::list().iter().filter(|s| s.kind == "pre-update").count());
            0
        }
        Some("history") => {
            for l in fs::read_to_string(HISTORY).unwrap_or_default().lines() {
                let f: Vec<&str> = l.split('\t').collect();
                if f.len() == 4 { println!("{}  {} → {}  (snapshot #{})", time::format_iso(f[0].parse().unwrap_or(0)), f[1], f[2], f[3]); }
            }
            0
        }
        Some(x) => { eprintln!("Usage: tnu-update [check|apply [bundle]|rollback|status|history] [-y]\nunknown command '{}'", x); let _ = util::human_size(0); 1 }
    }
}
