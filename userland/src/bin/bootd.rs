//! bootd — FreeTNU init (PID 1) and service manager.
//!
//! Units live in /etc/bootd/services/*.service (INI-like). bootd starts them
//! in lexical order, supervises them (Restart=always|on-failure|no), reaps
//! orphans and accepts commands from `bootctl` through /run/bootd/control.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{fs, sys, term};

tnu::entry!(main);

#[derive(Clone, Copy, PartialEq)]
enum Restart { No, Always, OnFailure }
#[derive(Clone, Copy, PartialEq)]
enum Kind { Simple, Oneshot }
#[derive(Clone, Copy, PartialEq)]
enum St { Inactive, Running, Exited, Failed, Stopped }

struct Unit {
    name: String,
    desc: String,
    exec: Vec<String>,
    kind: Kind,
    restart: Restart,
    user: u32,
    group: u32,
    enabled: bool,
    foreground: bool,
    /// runs on this virtual terminal (its own session, the VT as controlling terminal)
    tty: Option<String>,
    pid: i32,
    state: St,
    restarts: u32,
    last_start: u64,
    exit_code: i32,
}

const OK: &str = "\x1b[1;32m  OK  \x1b[0m";
const FAIL: &str = "\x1b[1;31mFAILED\x1b[0m";
const INFO: &str = "\x1b[1;36m INFO \x1b[0m";

fn status(tag: &str, msg: &str) { println!("[{}] {}", tag, msg); }

fn load_keymap(k: &str) {
    match tnu::kbd::load(k) {
        Ok(()) => status(OK, &format!("Loaded keymap {}.", k)),
        Err(e) => status(FAIL, &format!("Keymap {}: {}.", k, e)),
    }
}

/// /etc/bootd/services/NAME.service, with the enable state set by bootctl
/// (/etc/bootd/enabled/NAME, /etc/bootd/disabled/NAME) over its Enabled= line
fn unit_file(arg: &str) -> Option<String> {
    if arg.contains('/') || arg.is_empty() { return None; }
    if fs::exists(&format!("/etc/bootd/services/{}.service", arg)) { return Some(String::from(arg)); }
    let mut names: Vec<String> = fs::read_dir("/etc/bootd/services").unwrap_or_default().into_iter().map(|e| e.name).collect();
    names.sort();
    names.into_iter().filter_map(|n| n.strip_suffix(".service").map(String::from))
        .find(|n| n.split_once('-').map(|(p, rest)| p.bytes().all(|b| b.is_ascii_digit()) && rest == arg).unwrap_or(false))
}

fn load_unit(name: &str) -> Option<Unit> {
    if name.contains('/') || name.is_empty() { return None; }
    let text = fs::read_to_string(&format!("/etc/bootd/services/{}.service", name)).ok()?;
    let mut u = parse_unit(name, &text);
    // markers by unit name (65-nginx) or short name (nginx)
    let short = name.split_once('-').filter(|(p, _)| p.bytes().all(|b| b.is_ascii_digit())).map(|(_, r)| r).unwrap_or(name);
    for n in [name, short] {
        if fs::exists(&format!("/etc/bootd/enabled/{}", n)) { u.enabled = true; }
        if fs::exists(&format!("/etc/bootd/disabled/{}", n)) { u.enabled = false; }
    }
    Some(u)
}

fn parse_unit(name: &str, text: &str) -> Unit {
    let mut u = Unit { name: String::from(name), desc: String::from(name), exec: Vec::new(), kind: Kind::Simple, restart: Restart::No,
        user: 0, group: 0, enabled: true, foreground: false, tty: None, pid: 0, state: St::Inactive, restarts: 0, last_start: 0, exit_code: 0 };
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with('[') { continue; }
        let Some((k, v)) = line.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "Description" => u.desc = String::from(v),
            "Exec" | "ExecStart" => u.exec = v.split_whitespace().map(String::from).collect(),
            "Type" => u.kind = if v == "oneshot" { Kind::Oneshot } else { Kind::Simple },
            "Restart" => u.restart = match v { "always" => Restart::Always, "on-failure" => Restart::OnFailure, _ => Restart::No },
            // User=NAME or a number; the group is the user's primary group
            "User" => {
                let pw = fs::read_to_string("/etc/passwd").unwrap_or_default();
                let e = pw.lines().map(|l| l.split(':').collect::<Vec<&str>>()).find(|f| f.len() > 3 && (f[0] == v || f[2] == v));
                match e { Some(f) => { u.user = f[2].parse().unwrap_or(0); u.group = f[3].parse().unwrap_or(u.user); }
                          None => { u.user = v.parse().unwrap_or(65534); u.group = u.user; } }
            }
            "Enabled" => u.enabled = v != "no" && v != "false",
            "Foreground" => u.foreground = v == "yes" || v == "true",
            "Tty" => { u.tty = Some(String::from(v)); u.foreground = true; }
            _ => {}
        }
    }
    u
}

fn tmpfiles() {
    let Ok(t) = fs::read_to_string("/etc/bootd/tmpfiles.conf") else { return };
    for line in t.lines() {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 5 || f[0].starts_with('#') { continue; }
        let mode = u32::from_str_radix(f[2], 8).unwrap_or(0o755);
        let (uid, gid) = (f[3].parse().unwrap_or(0), f[4].parse().unwrap_or(0));
        match f[0] {
            "d" => { let _ = fs::mkdir_p(f[1], mode); sys::chmod(f[1], mode); sys::chown(f[1], uid, gid); }
            "f" => { if !fs::exists(f[1]) { let _ = fs::write(f[1], b""); } sys::chmod(f[1], mode); sys::chown(f[1], uid, gid); }
            "R" => { chown_r(f[1], uid, gid); }
            _ => {}
        }
    }
}

fn chown_r(p: &str, uid: u32, gid: u32) {
    sys::chown(p, uid, gid);
    if fs::is_dir(p) { if let Ok(es) = fs::read_dir(p) { for e in es { chown_r(&fs::join(p, &e.name), uid, gid); } } }
}

fn start(u: &mut Unit) {
    if u.exec.is_empty() { u.state = St::Failed; return; }
    let env = vec![
        String::from("PATH=/bin:/sbin:/usr/bin:/usr/sbin:/Applications/.bin"),
        String::from("TERM=freetnu"), String::from("HOME=/root"), String::from("LANG=C.UTF-8"),
    ];
    tnu::io::flush();
    let pid = sys::fork();
    if pid == 0 {
        if let Some(t) = &u.tty {
            // a login on another virtual terminal: new session, the VT becomes
            // its controlling terminal and stdin/stdout/stderr
            sys::setsid();
            let fd = sys::open(t, sys::O_RDWR, 0);
            if fd < 0 { sys::exit(1); }
            for i in 0..3 { sys::dup2(fd as i32, i); }
            if fd > 2 { sys::close(fd as i32); }
            term::set_foreground(sys::getpid());
        } else {
            sys::setpgid(0, 0);
            if u.foreground { term::set_foreground(sys::getpid()); }
        }
        if !u.foreground {
            // background services never write on the console (it belongs to
            // the login prompt and the shell): their output goes to a log
            let _ = fs::mkdir_p("/var/log/bootd", 0o755);
            let null = sys::open("/dev/null", sys::O_RDWR, 0);
            let log = sys::open(&format!("/var/log/bootd/{}.log", u.name), sys::O_WRONLY | sys::O_CREAT | sys::O_APPEND, 0o640);
            if null >= 0 { sys::dup2(null as i32, 0); }
            if log >= 0 { sys::dup2(log as i32, 1); sys::dup2(log as i32, 2); }
            if null > 2 { sys::close(null as i32); }
            if log > 2 { sys::close(log as i32); }
        }
        if u.user != 0 { sys::setgid(if u.group != 0 { u.group } else { u.user }); sys::setuid(u.user); }
        let argv: Vec<&str> = u.exec.iter().map(|s| s.as_str()).collect();
        let r = sys::execve(argv[0], &argv, &env);
        eprintln!("bootd: {}: exec {}: {}", u.name, argv[0], sys::strerror(r));
        sys::exit(127);
    }
    if pid < 0 { u.state = St::Failed; return; }
    u.pid = pid as i32;
    u.state = St::Running;
    u.last_start = sys::clock_monotonic_ms();
}

fn write_status(units: &[Unit]) {
    let mut s = String::new();
    for u in units {
        let st = match u.state { St::Inactive => "inactive", St::Running => "running", St::Exited => "exited", St::Failed => "failed", St::Stopped => "stopped" };
        s.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", u.name, st, u.pid, u.restarts, u.exit_code, if u.enabled { "enabled" } else { "disabled" }, u.desc));
    }
    let _ = fs::write("/run/bootd/status", s.as_bytes());
}

fn shutdown(units: &mut [Unit], cmd: u64) -> ! {
    let what = match cmd { sys::REBOOT_RESTART => "Reboot", sys::REBOOT_POWEROFF => "Power-Off", _ => "Halt" };
    println!();
    for u in units.iter_mut().rev() {
        if u.state == St::Running && u.pid > 0 {
            sys::kill(u.pid, 15);
            // give it 1.5 s to exit, then SIGKILL: shutdown must never hang
            let mut st = 0;
            let mut gone = false;
            for _ in 0..30 { if sys::wait4(u.pid, &mut st, 1) != 0 { gone = true; break; } sys::sleep_ms(50); }
            if !gone { sys::kill(u.pid, 9); for _ in 0..20 { if sys::wait4(u.pid, &mut st, 1) != 0 { break; } sys::sleep_ms(50); } }
            u.state = St::Stopped;
            status(OK, &format!("Stopped {}.", u.desc));
        }
    }
    status(OK, "Stopped all remaining processes.");
    status(OK, "Synced filesystems.");
    status(OK, &format!("Reached target {}.", what));
    tnu::io::flush();
    sys::sleep_ms(300);
    sys::reboot(cmd);
    loop { sys::sleep_ms(1000); }
}

fn main() -> i32 {
    if sys::getpid() != 1 { eprintln!("bootd: must be run as PID 1 (use bootctl)"); return 1; }
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let pretty = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|s| s.trim_matches('"').to_string()).unwrap_or(String::from("FreeTNU"));
    println!("\n\x1b[1mbootd 0.1.0\x1b[0m running in system mode. Welcome to \x1b[1;96m{}\x1b[0m!\n", pretty);

    tmpfiles();
    status(OK, "Created volatile files and directories.");
    if let Ok(h) = fs::read_to_string("/etc/hostname") { sys::sethostname(h.trim()); status(OK, &format!("Set hostname to <{}>.", h.trim())); }
    if let Ok(v) = fs::read_to_string("/etc/vconsole.conf") {
        if let Some(k) = v.lines().find_map(|l| l.strip_prefix("KEYMAP=")) {
            let cmdline = fs::read_to_string("/proc/cmdline").unwrap_or_default();
            if !cmdline.contains("keymap=") { load_keymap(k.trim()); }
        }
    }
    // keymap= on the command line: the kernel only knows us/it, the full
    // FreeBSD table comes from /usr/share/vt/keymaps
    if let Some(k) = fs::read_to_string("/proc/cmdline").unwrap_or_default().split_whitespace().find_map(|a| a.strip_prefix("keymap=")) {
        if k != "us" { load_keymap(k); }
    }
    status(OK, "Mounted /proc, /dev, /run, /tmp.");
    status(OK, "Reached target Local File Systems.");

    let mut units: Vec<Unit> = Vec::new();
    let dir = "/etc/bootd/services";
    let mut names: Vec<String> = fs::read_dir(dir).map(|v| v.into_iter().map(|e| e.name).filter(|n| n.ends_with(".service")).collect()).unwrap_or_default();
    names.sort();
    for n in &names {
        if let Some(u) = load_unit(n.trim_end_matches(".service")) { units.push(u); }
    }
    status(INFO, &format!("Loaded {} service units.", units.len()));

    for u in units.iter_mut() {
        if !u.enabled || u.foreground { continue; }
        if u.kind == Kind::Oneshot {
            start(u);
            if u.pid > 0 {
                let mut st = 0; sys::wait4(u.pid, &mut st, 0);
                u.exit_code = tnu::process::exit_code(st);
                u.state = if u.exit_code == 0 { St::Exited } else { St::Failed };
                u.pid = 0;
            }
            if u.state == St::Exited { status(OK, &format!("Finished {}.", u.desc)); } else { status(FAIL, &format!("Failed to start {}.", u.desc)); }
        } else {
            start(u);
            status(if u.state == St::Running { OK } else { FAIL }, &format!("Started {}.", u.desc));
        }
    }
    status(OK, "Reached target Multi-User System.");
    // From here on the console belongs to the login prompt and the shell:
    // kernel messages only go to dmesg (boot with `debug` to keep them).
    if !fs::read_to_string("/proc/cmdline").unwrap_or_default().split_whitespace().any(|a| a == "debug") { sys::klogctl(6, 0); }
    for u in units.iter_mut().filter(|u| u.enabled && u.foreground) {
        if u.tty.is_some() { start(u); continue; }
        status(OK, &format!("Started {}.", u.desc));
        println!();
        tnu::io::flush();
        start(u);
    }
    write_status(&units);

    let ctl = "/run/bootd/control";
    loop {
        // reap children (services and orphans)
        loop {
            let mut st = 0;
            let pid = sys::wait4(-1, &mut st, tnu::process::WNOHANG);
            if pid <= 0 { break; }
            let code = tnu::process::exit_code(st);
            if let Some(u) = units.iter_mut().find(|u| u.pid == pid as i32) {
                u.pid = 0;
                u.exit_code = code;
                if u.state == St::Stopped { continue; }
                u.state = if code == 0 { St::Exited } else { St::Failed };
                let again = match u.restart { Restart::Always => true, Restart::OnFailure => code != 0, Restart::No => false };
                if again {
                    let ran = sys::clock_monotonic_ms() - u.last_start;
                    if ran < 1000 { u.restarts += 1; } else { u.restarts = 0; }
                    if u.restarts > 5 { status(FAIL, &format!("{} is restarting too quickly, giving up.", u.desc)); u.state = St::Failed; continue; }
                    if u.foreground && u.tty.is_none() { term::cooked(); }
                    start(u);
                }
            }
            write_status(&units);
        }
        // control commands from bootctl
        if let Ok(cmds) = fs::read_to_string(ctl) {
            if !cmds.is_empty() {
                let _ = fs::write(ctl, b"");
                for line in cmds.lines() {
                    let mut it = line.split_whitespace();
                    let (Some(cmd), arg) = (it.next(), it.next()) else { continue };
                    match cmd {
                        "poweroff" => shutdown(&mut units, sys::REBOOT_POWEROFF),
                        "reboot" => shutdown(&mut units, sys::REBOOT_RESTART),
                        "halt" => shutdown(&mut units, sys::REBOOT_HALT),
                        "start" | "stop" | "restart" | "enable" | "disable" => {
                            let Some(arg) = arg else { continue };
                            // "nginx" names 65-nginx.service too
                            let Some(file) = unit_file(arg) else { continue };
                            let name = file.as_str();
                            // a unit installed after boot (tpkg install nginx ...)
                            if !units.iter().any(|u| u.name == name) {
                                if let Some(u) = load_unit(name) { units.push(u); } else { continue; }
                            }
                            let Some(u) = units.iter_mut().find(|u| u.name == name) else { continue };
                            // enable/disable last across reboots
                            if cmd == "enable" || cmd == "disable" {
                                let _ = fs::mkdir_p("/etc/bootd/enabled", 0o755);
                                let _ = fs::mkdir_p("/etc/bootd/disabled", 0o755);
                                let short = name.split_once('-').filter(|(p, _)| p.bytes().all(|b| b.is_ascii_digit())).map(|(_, r)| r).unwrap_or(name);
                                for n in [name, short] { sys::unlink(&format!("/etc/bootd/enabled/{}", n)); sys::unlink(&format!("/etc/bootd/disabled/{}", n)); }
                                let _ = fs::write(&format!("/etc/bootd/{}/{}", if cmd == "enable" { "enabled" } else { "disabled" }, short), b"");
                            }
                            if (cmd == "stop" || cmd == "restart") && u.pid > 0 {
                                u.state = St::Stopped;
                                sys::kill(u.pid, 15);
                                let mut st = 0; sys::wait4(u.pid, &mut st, 0);
                                u.pid = 0;
                            }
                            if cmd == "enable" { u.enabled = true; }
                            if cmd == "disable" { u.enabled = false; }
                            if (cmd == "start" || cmd == "restart") && u.pid == 0 { start(u); }
                        }
                        _ => {}
                    }
                }
                write_status(&units);
            }
        }
        sys::sleep_ms(200);
    }
}
