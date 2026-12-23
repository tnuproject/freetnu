//! tnu-setup — turns a FreeTNU system into a desktop or a server, adds and
//! removes server roles and applications (docs/editions.md). The work is done
//! by tnu::setup; this file is the command line, the text UI and the job that
//! finishes an installation on its first boot.
//!
//! Exit status: 0 ok, 1 failure, 2 usage.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::setup::{self, Fail, Kind, Opts, Pkgs, State};
use tnu::tui::{Check, Tui};
use tnu::{bootd, fs, sys};

tnu::entry!(main);

const LOG: &str = "/var/log/firstboot.log";
const NOTE: &str = "/run/motd.d/10-firstboot";

fn usage(code: i32) -> i32 {
    let t = "Usage: tnu-setup [command]

  (no command)                      text menus
  status                            what this system is set up as
  list [profiles|roles|apps] [--tsv]
  desktop [--apps a,b] [-y]         KDE Plasma desktop with its applications
  server [--roles a,b] [-y]         server; --roles sets the complete list of roles
  minimal [--purge] [-y]            stop and disable what the profile and roles started
  role add|remove NAME... [--purge] [-y]
  app add|remove NAME... [-y]
  firstboot                         finish what the installer left to do (run by bootd)

  -y, --yes   do not ask          --purge   also remove the packages
";
    if code == 0 { print!("{}", t) } else { eprint!("{}", t) }
    code
}

fn bad(msg: &str) -> i32 { eprintln!("tnu-setup: {}\nTry 'tnu-setup --help'.", msg); 2 }

struct Args { words: Vec<String>, yes: bool, purge: bool, tsv: bool, roles: Option<Vec<String>>, apps: Option<Vec<String>> }

fn parse() -> Result<Args, String> {
    let split = |v: &str| -> Vec<String> { v.split(|c| c == ',' || c == ' ').filter(|s| !s.is_empty()).map(String::from).collect() };
    let mut a = Args { words: Vec::new(), yes: false, purge: false, tsv: false, roles: None, apps: None };
    let mut it = tnu::env::args().into_iter().skip(1);
    while let Some(x) = it.next() {
        let (k, v) = match x.split_once('=') { Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())), _ => (x.clone(), None) };
        match k.as_str() {
            "-y" | "--yes" => a.yes = true,
            "--purge" => a.purge = true,
            "--tsv" => a.tsv = true,
            "--roles" | "--apps" => {
                let v = v.or_else(|| it.next()).ok_or_else(|| format!("{} needs a list (a,b,c)", k))?;
                if k == "--roles" { a.roles = Some(split(&v)); } else { a.apps = Some(split(&v)); }
            }
            "-h" | "--help" => a.words = vec![String::from("help")],
            _ if k.starts_with('-') => return Err(format!("unknown option '{}'", x)),
            _ => a.words.push(x),
        }
    }
    Ok(a)
}

/// Apply and report: the exit status of the command.
fn go(new: &State, o: &Opts) -> i32 {
    match setup::apply(new, o) {
        Ok(w) => setup::report(&w),
        Err(Fail::Cancelled) => { println!("Cancelled, nothing was changed."); 1 }
        Err(e) => { eprintln!("\ntnu-setup: {}", e.text()); 1 }
    }
}

fn add(list: &mut Vec<String>, ids: impl IntoIterator<Item = String>) { for i in ids { if !list.contains(&i) { list.push(i); } } }

/// The state after `tnu-setup PROFILE [--roles] [--apps]`.
fn profile_state(cur: &State, profile: &str, roles: Option<&[String]>, apps: &[String]) -> State {
    let mut n = cur.clone();
    n.profile = String::from(profile);
    match profile {
        "minimal" => n.roles = Vec::new(),
        "server" => n.roles = match roles {
            Some(r) => r.to_vec(),
            None if !cur.roles.is_empty() => cur.roles.clone(),
            None => setup::items(Kind::Role).into_iter().filter(|r| r.default).map(|r| r.id).collect(),
        },
        "desktop" => {
            n.removed.retain(|r| !apps.contains(r));
            let removed = n.removed.clone();
            add(&mut n.apps, setup::items(Kind::App).into_iter().filter(|a| a.base && !removed.contains(&a.id)).map(|a| a.id));
            add(&mut n.apps, apps.iter().cloned());
        }
        _ => {}
    }
    n
}

fn main() -> i32 {
    let a = match parse() { Ok(a) => a, Err(e) => return bad(&e) };
    let w: Vec<&str> = a.words.iter().map(|s| s.as_str()).collect();
    let names: Vec<String> = a.words.iter().skip(2).flat_map(|s| s.split(',')).filter(|s| !s.is_empty()).map(String::from).collect();
    let o = Opts { yes: a.yes, purge: a.purge, wanted: &[], ..Opts::default() };
    if a.roles.is_some() && w.first() != Some(&"server") { return bad("--roles goes with 'server'"); }
    if a.apps.is_some() && !matches!(w.first(), Some(&"desktop" | &"kde-desktop")) { return bad("--apps goes with 'desktop'"); }
    if a.purge && !matches!(w.first(), Some(&"minimal" | &"role" | &"server" | &"desktop" | &"kde-desktop")) { return bad("--purge does not go with this command"); }
    match w.as_slice() {
        [] => menus(),
        ["help"] => usage(0),
        ["status"] => status(),
        ["list"] => { for k in [Kind::Profile, Kind::Role, Kind::App] { if !a.tsv { println!("\x1b[1m{}\x1b[0m", k.dir()); } list(k, a.tsv); if !a.tsv { println!(); } } 0 }
        ["list", k] => {
            let k = match *k { "profiles" => Kind::Profile, "roles" => Kind::Role, "apps" => Kind::App, x => return bad(&format!("list: '{}' is not profiles, roles or apps", x)) };
            list(k, a.tsv);
            0
        }
        [p @ ("desktop" | "kde-desktop" | "server" | "minimal")] => {
            let apps = a.apps.clone().unwrap_or_default();
            let n = profile_state(&State::current(), setup::profile_id(p), a.roles.as_deref(), &apps);
            go(&n, &Opts { wanted: &apps, ..o })
        }
        ["role", verb @ ("add" | "remove"), _, ..] => {
            let mut n = State::current();
            if *verb == "add" { add(&mut n.roles, names); }
            else {
                if let Some(x) = names.iter().find(|x| !n.roles.contains(x)) { eprintln!("tnu-setup: the role '{}' is not set up here (see: tnu-setup status)", x); return 1; }
                n.roles.retain(|r| !names.contains(r));
            }
            go(&n, &o)
        }
        ["app", verb @ ("add" | "remove"), _, ..] => {
            let mut n = State::current();
            if *verb == "add" { n.removed.retain(|r| !names.contains(r)); add(&mut n.apps, names.iter().cloned()); }
            else {
                if let Some(x) = names.iter().find(|x| !n.apps.contains(x)) { eprintln!("tnu-setup: the application '{}' is not set up here (see: tnu-setup status)", x); return 1; }
                n.apps.retain(|r| !names.contains(r));
                add(&mut n.removed, names.iter().filter(|x| setup::items(Kind::App).iter().any(|a| a.base && a.id == **x)).cloned());
            }
            go(&n, &Opts { wanted: &names, ..o })
        }
        ["role" | "app", ..] => bad(&format!("{} add|remove NAME", w[0])),
        ["firstboot"] => firstboot(),
        [x, ..] => bad(&format!("unknown command '{}'", x)),
    }
}

fn yn(b: bool) -> &'static str { if b { "yes" } else { "no" } }

fn list(kind: Kind, tsv: bool) {
    let pk = Pkgs::load();
    let st = State::current();
    for i in setup::items(kind) {
        let inst = pk.has_all(&i.packages);
        if tsv {
            println!("{}\t{}\t{}\t{}\t{}\t{}\t{}", i.id, i.name, i.description, yn(i.default || i.base), yn(inst), i.size, i.packages.join(" "));
            continue;
        }
        let on = match kind { Kind::Profile => st.profile == i.id, Kind::Role => st.roles.contains(&i.id), Kind::App => st.apps.contains(&i.id) };
        let mark = if on { "\x1b[32m*\x1b[0m" } else { " " };
        let note = match pk.missing(&i.packages) { Err(p) => format!("  \x1b[33m[not in the repository: {}]\x1b[0m", p), Ok(_) if inst && !on => String::from("  \x1b[36m[packages installed]\x1b[0m"), Ok(_) => String::new() };
        println!("{} \x1b[1m{:<14}\x1b[0m {}{}\n                 {}", mark, i.id, i.name, note, i.description);
    }
}

fn status() -> i32 {
    let st = State::current();
    let name = |k: Kind, id: &str| setup::items(k).into_iter().find(|i| i.id == id).map(|i| i.name).unwrap_or_else(|| String::from(id));
    println!("Profile       {}{}", name(Kind::Profile, &st.profile), if fs::exists(setup::LIVE) { " (live system)" } else { "" });
    println!("Roles         {}", if st.roles.is_empty() { "none" } else { "" });
    for r in setup::items(Kind::Role).into_iter().filter(|r| st.roles.contains(&r.id)) {
        let sv: Vec<String> = r.services.iter().map(|s| {
            let state = bootd::state(s).map(|(s, _)| s).unwrap_or_else(|| String::from("not started"));
            format!("{} \x1b[{}m{}\x1b[0m", s, if state == "running" { "32" } else { "31" }, state)
        }).collect();
        println!("  {:<12}{}{}", r.id, sv.join(", "), if r.ports.is_empty() { String::new() } else { format!("  ports {}", r.ports.join(" ")) });
    }
    if !st.apps.is_empty() { println!("Applications  {}", st.apps.join(" ")); }
    let q = setup::read_queue();
    if !q.is_empty() { println!("Still to do   {} (log: {})", q.join(", "), LOG); }
    0
}

// ------------------------------------------------------------ text menus

fn role_checks(on: &[String], pk: &Pkgs) -> (Vec<String>, Vec<Check>) { checks(Kind::Role, on, pk) }

fn checks(kind: Kind, on: &[String], pk: &Pkgs) -> (Vec<String>, Vec<Check>) {
    setup::items(kind).into_iter().map(|i| {
        let note = if pk.has_all(&i.packages) { String::from("installed") } else { format!("{} MB", i.size.max(1)) };
        let mut c = Check::new(&i.name, &note, &format!("{}.{}", i.description.trim_end_matches('.'), if i.ports.is_empty() { String::new() } else { format!(" Ports: {}.", i.ports.join(", ")) }), on.contains(&i.id));
        // not even when it belongs to the profile: it comes along once it is there
        if let Err(p) = pk.missing(&i.packages) { c.on = false; c.note = String::from("not available"); c.locked = Some(format!("the package {} is not in the repository yet", p)); }
        (i.id, c)
    }).unzip()
}

/// Let the user edit the roles; asks again while two of them exclude each other.
fn pick_roles(t: &mut Tui, st: &State, start: &[String], pk: &Pkgs) -> Option<Vec<String>> {
    let (ids, mut c) = role_checks(start, pk);
    loop {
        t.background("Up/Down move  Space choose  Enter confirm  Esc back");
        if !t.checklist("Server roles", "What should this computer do? Services of roles you deselect are stopped; their data stays.", &mut c) { return None; }
        let roles: Vec<String> = ids.iter().zip(&c).filter(|(_, c)| c.on).map(|(i, _)| i.clone()).collect();
        match setup::check(&State { roles: roles.clone(), ..st.clone() }) { Ok(()) => return Some(roles), Err(e) => { t.message("Roles", &e, &["OK"]); } }
    }
}

fn menus() -> i32 {
    if sys::geteuid() != 0 { eprintln!("tnu-setup: must be run as root (try: sudo tnu-setup; without root: tnu-setup status, tnu-setup list)"); return 1; }
    if !tnu::io::is_tty(0) || !tnu::io::is_tty(1) { return bad("the menus need a terminal"); }
    let pk = Pkgs::load();
    let cur = State::current();
    let mut t = Tui::new("FreeTNU setup");
    let mut sel = 0;
    let new = loop {
        t.background("Up/Down move  Tab switch  Enter select  Esc back");
        let here = |p: &str| if cur.profile == p { " (now)" } else { "" };
        let menu: Vec<(String, String)> = [
            ("Desktop", format!("KDE Plasma with its applications{}", here("desktop"))),
            ("Server", format!("web, databases, files, backup...{}", here("server"))),
            ("Minimal", format!("text console only: stops what the others started{}", here("minimal"))),
            ("Roles", format!("add or remove server roles ({} active)", cur.roles.len())),
            ("Applications", format!("add or remove desktop applications ({} chosen)", cur.apps.len())),
            ("Exit", String::new()),
        ].iter().map(|(a, b)| (a.to_string(), b.clone())).collect();
        let Some(i) = t.menu("Setup", "Choose what to make of this system. Nothing is changed before you confirm.", &menu, sel) else { t.end(); return 0 };
        sel = i;
        let picked = match i {
            0 => {
                let n = profile_state(&cur, "desktop", None, &[]);
                pick_apps(&mut t, &n, &pk)
            }
            1 => {
                let n = profile_state(&cur, "server", None, &[]);
                pick_roles(&mut t, &n, &n.roles, &pk).map(|roles| State { roles, ..n })
            }
            2 => Some(profile_state(&cur, "minimal", None, &[])),
            3 => pick_roles(&mut t, &cur, &cur.roles, &pk).map(|roles| State { roles, ..cur.clone() }),
            4 => pick_apps(&mut t, &cur, &pk),
            _ => { t.end(); return 0; }
        };
        if let Some(n) = picked { break n; }
    };
    t.end();
    // the plan, the question and the package manager's output as plain text
    let base: Vec<String> = setup::items(Kind::App).into_iter().filter(|a| a.base).map(|a| a.id).collect();
    let wanted: Vec<String> = new.apps.iter().filter(|a| !base.contains(a)).cloned().collect();
    go(&new, &Opts { wanted: &wanted, ..Opts::default() })
}

fn pick_apps(t: &mut Tui, st: &State, pk: &Pkgs) -> Option<State> {
    let (ids, mut c) = checks(Kind::App, &st.apps, pk);
    t.background("Up/Down move  Space choose  Enter confirm  Esc back");
    if !t.checklist("Applications", "Choose the desktop applications. The packages of those you deselect are removed.", &mut c) { return None; }
    let apps: Vec<String> = ids.iter().zip(&c).filter(|(_, c)| c.on).map(|(i, _)| i.clone()).collect();
    let mut n = st.clone();
    let base: Vec<String> = setup::items(Kind::App).into_iter().filter(|a| a.base).map(|a| a.id).collect();
    n.removed.retain(|r| !apps.contains(r));
    add(&mut n.removed, ids.iter().zip(&c).filter(|(i, c)| !c.on && c.locked.is_none() && base.contains(i) && st.apps.contains(i)).map(|(i, _)| i.clone()));
    n.apps = apps;
    Some(n)
}

// ------------------------------------------------------------ first boot

fn log(msg: &str) { println!("{} == {}", tnu::time::format_iso(tnu::time::now()), msg); tnu::io::flush(); }

/// One line for the login screen and the message of the day.
fn note(msg: &str) {
    let _ = fs::mkdir_p("/run/motd.d", 0o755);
    let _ = bootd::put(NOTE, format!("\x1b[1;33m*\x1b[0m {}\n", msg).as_bytes(), 0o644);
}

/// Do the work the installer queued. Every line is removed when it is done, so
/// a reboot or a power cut continues with the rest.
fn firstboot() -> i32 {
    // the edition in os-release comes back as "minimal" with every system update
    if let Some(st) = State::read("") { if let Some(p) = setup::items(Kind::Profile).iter().find(|p| p.id == st.profile) { if sys::geteuid() == 0 { setup::set_variant("", p); } } }
    let mut queue = setup::read_queue();
    if queue.is_empty() { sys::unlink(NOTE); return 0; }
    if sys::geteuid() != 0 { eprintln!("tnu-setup: firstboot must be run as root"); return 1; }
    if !tnu::io::is_tty(1) {
        // under bootd: everything, tpkg's output included, goes to the log
        let fd = sys::open(LOG, sys::O_WRONLY | sys::O_CREAT | sys::O_APPEND, 0o644);
        if fd >= 0 { sys::dup2(fd as i32, 1); sys::dup2(fd as i32, 2); if fd > 2 { sys::close(fd as i32); } }
    }
    // the profile first: the rest builds on it
    queue.sort_by_key(|l| if l.starts_with("profile ") { 0 } else { 1 });
    if let Err(e) = setup::write_queue("", &queue) { log(&e); return 1; }
    sys::unlink(setup::OLD_QUEUE);
    let total = queue.len();
    log(&format!("to do: {}", queue.join(", ")));
    let mut failed: Vec<String> = Vec::new();
    let (mut wait, mut tries) = (10u64, 0);
    while let Some(line) = queue.iter().find(|l| !failed.contains(l)).cloned() {
        let title = title(&line);
        let head = format!("Setting up this system: {} ({} of {})", title, total - queue.len() + failed.len() + 1, total);
        note(&format!("{}...", head));
        log(&line);
        match job(&line, &|s| note(&format!("{}: {}", head, s))) {
            Ok(w) => {
                for x in &w { log(&format!("warning: {}", x)); }
                queue.retain(|l| *l != line);
                if let Err(e) = setup::write_queue("", &queue) { log(&e); return 1; }
                log(&format!("{}: done", line));
                (wait, tries) = (10, 0);
            }
            // with a working network it is something else (a full disk, a broken
            // mirror): not for ever, the next boot tries again
            Err(Fail::Later(e)) if tries >= 12 => { log(&format!("{} failed: {}", line, e)); failed.push(line); (wait, tries) = (10, 0); }
            Err(Fail::Later(e)) => {
                if setup::has_network() { tries += 1; }
                log(&format!("{}; trying again in {} s", e, wait));
                note(&format!("{}: {}", head, if setup::has_network() { "waiting to try again" } else { "waiting for the network" }));
                // a network that comes up ends the pause
                let had = setup::has_network();
                let end = sys::clock_monotonic_ms() + wait * 1000;
                while sys::clock_monotonic_ms() < end { sys::sleep_ms(2000); if !had && setup::has_network() { sys::sleep_ms(3000); break; } }
                wait = (wait * 2).min(300);
            }
            Err(e) => { log(&format!("{} failed: {}", line, e.text())); failed.push(line); }
        }
    }
    if failed.is_empty() { log("everything is done"); sys::unlink(NOTE); return 0; }
    note(&format!("Setup incomplete: {} (see {}; to retry: sudo tnu-setup firstboot)", failed.iter().map(|l| title(l)).collect::<Vec<_>>().join(", "), LOG));
    1
}

fn title(line: &str) -> String {
    let (k, v) = line.split_once(' ').unwrap_or((line, ""));
    let name = |k: Kind| setup::items(k).into_iter().find(|i| i.id == setup::profile_id(v)).map(|i| i.name).unwrap_or_else(|| String::from(v));
    match k { "profile" => name(Kind::Profile), "role" => name(Kind::Role), "app" => name(Kind::App), "pkg" => format!("package {}", v), "mirror" => String::from("offline repository"), "src" => String::from("FreeTNU sources"), _ => String::from(line) }
}

fn job(line: &str, say: &dyn Fn(&str)) -> Result<Vec<String>, Fail> {
    let (k, v) = line.split_once(' ').unwrap_or((line, ""));
    let mut st = State::current();
    let wanted = [String::from(v)];
    let o = Opts { yes: true, purge: false, wanted: &wanted, progress: Some(say), log: None };
    match k {
        // the roles were chosen in the installer and have lines of their own
        "profile" => setup::apply(&profile_state(&st, setup::profile_id(v), if st.roles.is_empty() { Some(&[]) } else { None }, &[]), &o),
        "role" => { add(&mut st.roles, wanted.iter().cloned()); setup::apply(&st, &o) }
        "app" => { st.removed.retain(|r| r != v); add(&mut st.apps, wanted.iter().cloned()); setup::apply(&st, &o) }
        "pkg" => {
            if Pkgs::load().has_all(&wanted) { return Ok(Vec::new()); }
            setup::package(v, &o).map(|_| Vec::new())
        }
        "mirror" | "src" => {
            let args: &[&str] = if k == "mirror" { &["tpkg", "mirror", "/var/tpkg/repo"] } else { &["tpkg", "src", "/usr/src/freetnu"] };
            if !setup::has_network() { return Err(Fail::Later(String::from("no network connection"))); }
            say("downloading");
            if tnu::process::run(args) == 0 { Ok(Vec::new()) } else { Err(Fail::Later(format!("{} did not finish", args[..2].join(" ")))) }
        }
        _ => Err(Fail::No(format!("unknown job '{}'", line))),
    }
}
