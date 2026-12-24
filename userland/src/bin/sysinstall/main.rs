//! sysinstall — installs FreeTNU on a disk: from a configuration file (other
//! installers, unattended installations) or with its own text menus.
//! The format of the file: docs/install.md.
//!
//! Exit status: 0 ok, 1 failure, 2 usage.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{setup, sys};

mod config;
mod disks;
mod engine;
mod locale;
mod overlay;
mod system;
mod ui;

use config::Config;
use engine::{Out, Report};

tnu::entry!(main);

const USAGE: &str = "Usage: sysinstall                              text menus
       sysinstall --list [--tsv]               the disks and what is on them
       sysinstall --config FILE [--check] [--progress]

  --config FILE   install with the settings in FILE (key=value lines, see
                  docs/install.md); FILE must belong to root, mode 600
  --check         only check FILE: nothing is written, FILE is kept
  --progress      `@progress PERCENT MESSAGE` lines for other programs

  sysinstall --auto DISK --user NAME [--password PW] [--root-password PW]
             [--hostname H] [--keymap K] [--timezone Z] [--uefi-only]
             [--offline-repo] [--src]
                  the older form. Every user of the system can read passwords
                  given like this: use --config
";

fn usage(e: &str) -> i32 { eprintln!("sysinstall: {}\n\n{}", e, USAGE.trim_end()); 2 }

fn main() -> i32 {
    let args: Vec<String> = tnu::env::args().into_iter().skip(1).collect();
    if args.iter().any(|a| a == "-h" || a == "--help") { print!("{}", USAGE); return 0; }
    if args.iter().any(|a| a == "--auto") { return auto(&args); }
    let (mut list, mut tsv, mut check, mut progress, mut file) = (false, false, false, false, None);
    let mut it = args.iter();
    while let Some(a) = it.next() {
        match a.as_str() {
            "--list" => list = true,
            "--tsv" => tsv = true,
            "--check" => check = true,
            "--progress" => progress = true,
            "--config" => match it.next() { Some(f) => file = Some(f.clone()), None => return usage("--config needs a file") },
            x => match x.strip_prefix("--config=") { Some(f) => file = Some(String::from(f)), None => return usage(&format!("unknown option '{}'", x)) },
        }
    }
    if list && (file.is_some() || check || progress) { return usage("--list goes with --tsv only"); }
    if tsv && !list || file.is_none() && (check || progress) { return usage("--check and --progress go with --config, --tsv with --list"); }
    if sys::geteuid() != 0 { eprintln!("sysinstall: must be run as root (try: sudo sysinstall)"); return 1; }
    if list { disks::list(tsv, setup::State::current().profile == "desktop"); return 0; }
    if let Some(f) = file { return from_file(&f, check, progress); }
    if !tnu::io::is_tty(0) || !tnu::io::is_tty(1) { return usage("the menus need a terminal"); }
    ui::run()
}

fn from_file(file: &str, check: bool, progress: bool) -> i32 {
    // the program that reads our messages may die: that must not stop us half way
    if progress { sys::ignore(13); }
    let r = Report::new(if progress { Out::Progress } else { Out::Plain });
    let res = config::read(file, !check).and_then(|mut c| {
        if check { return engine::check(&mut c).map(|_| ()); }
        engine::install(&mut c, &r, Some(file)).map(|d| {
            if !progress { if let Some(f) = d.fingerprint { println!("SSH host key: {}", f); } }
        })
    });
    match res {
        Ok(()) if check => { if !progress { println!("sysinstall: the configuration is valid"); } 0 }
        Ok(()) => { println!("{}", if progress { "@progress 100 Installation complete" } else { "sysinstall: installation complete" }); 0 }
        Err(e) => fail(&e, progress),
    }
}

fn fail(e: &str, progress: bool) -> i32 {
    if progress { println!("@error {}", e.lines().map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("; ")); tnu::io::flush(); }
    else { eprintln!("sysinstall: {}", e); }
    1
}

/// The command line of the first versions, for scripts that use it.
fn auto(args: &[String]) -> i32 {
    let get = |k: &str| args.iter().position(|a| a == k).and_then(|j| args.get(j + 1)).cloned();
    let has = |k: &str| args.iter().any(|a| a == k);
    // every word must be known here too: a mistyped option must not erase a disk
    const VALUED: [&str; 7] = ["--auto", "--user", "--password", "--root-password", "--hostname", "--keymap", "--timezone"];
    let mut it = args.iter();
    while let Some(a) = it.next() {
        if VALUED.contains(&a.as_str()) { if it.next().is_none() { return usage(&format!("{} needs a value", a)); } }
        else if !["--uefi-only", "--offline-repo", "--src"].contains(&a.as_str()) { return usage(&format!("unknown option '{}'", a)); }
    }
    if sys::geteuid() != 0 { eprintln!("sysinstall: must be run as root (try: sudo sysinstall)"); return 1; }
    let Some(disk) = get("--auto").filter(|d| !d.starts_with("--")) else { return usage("--auto needs a disk (or 'preview')") };
    if get("--password").is_some() || get("--root-password").is_some() { eprintln!("sysinstall: warning: passwords on the command line are visible to every user; use --config FILE"); }
    let mut c = Config::new();
    c.disk = disk;
    c.user = get("--user").unwrap_or_else(|| String::from("user"));
    c.user_password = get("--password").unwrap_or_default();
    // as before: no password, no question
    c.no_password = c.user_password.is_empty();
    c.root_password = get("--root-password").unwrap_or_default();
    if let Some(v) = get("--hostname") { c.hostname = v; }
    if let Some(v) = get("--keymap") { c.keymap = v; }
    if let Some(v) = get("--timezone") { c.timezone = v; }
    c.bios = !has("--uefi-only");
    c.repo = has("--offline-repo");
    c.src = has("--src");
    // this form never had a firewall: scripts that use it expect open ports
    c.firewall = false;
    let r = Report::new(Out::Plain);
    match engine::install(&mut c, &r, None) { Ok(_) => { println!("sysinstall: installation complete"); 0 } Err(e) => fail(&e, false) }
}
