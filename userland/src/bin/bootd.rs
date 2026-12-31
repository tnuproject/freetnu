//! bootd — FreeTNU init (PID 1) and service manager.
//!
//! Units live in /etc/bootd/services/*.service (INI-like). bootd starts them
//! in lexical order, supervises them (Restart=always|on-failure|no), reaps
//! orphans, keeps their logs small and serves the requests of `bootctl`
//! (tnu::bootd). Nothing in the main loop waits for a process: a daemon that
//! ignores SIGTERM must not stop init from doing its other work.
//!
//! The services of packages have units of systemd, which bootd starts too
//! (tnu::units); they come after its own.
//!
//! Unit keys: Description, Exec, Type=simple|oneshot, Restart, User, Enabled,
//! Foreground, Tty, TimeoutStart (oneshot, default 300 s), TimeoutStop
//! (default 10 s, then SIGKILL), ReloadSignal (default HUP), LogMax (4M).
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{bootd as proto, fs, sys, term};
use tnu::process::{exit_code, WNOHANG};

tnu::entry!(main);

#[derive(Clone, Copy, PartialEq)]
enum Restart { No, Always, OnFailure }
#[derive(Clone, Copy, PartialEq)]
enum Kind { Simple, Oneshot }
#[derive(Clone, Copy, PartialEq)]
enum St { Inactive, Running, Exited, Failed, Stopped, Stopping, Waiting }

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
    timeout_start: u64,
    timeout_stop: u64,
    stop_sig: i32,
    reload_sig: i32,
    log_max: u64,
    /// quick failures in a row; more than FAIL_LIMIT and bootd gives up
    fails: u32,
    /// Waiting: when to start again. Stopping: when to send SIGKILL
    due: u64,
    killed: bool,
}

/// A bootctl request that is answered once the unit gets there.
#[derive(Clone, Copy, PartialEq)]
enum Goal { Up, Down, Cycle }
struct Wait { id: String, unit: String, goal: Goal, since: u64 }

const FAIL_LIMIT: u32 = 5;
/// a service that fails within this time after its start counts as failing quickly
const QUICK_MS: u64 = 10_000;
/// a started daemon still running after this long is reported as started
const SETTLE_MS: u64 = 1000;
const KEEP_LOGS: usize = 3;

const OK: &str = "\x1b[1;32m  OK  \x1b[0m";
const FAIL: &str = "\x1b[1;31mFAILED\x1b[0m";
const INFO: &str = "\x1b[1;36m INFO \x1b[0m";

/// How far the start is, for the line below the picture (option `splash`).
fn far(percent: usize) { let _ = fs::write("/proc/sys/kernel/splash", format!("{}", percent).as_bytes()); }
/// (behind the picture nobody sees the console: whoever asks for the messages of the kernel gets these too)
fn status(tag: &str, msg: &str) {
    println!("[{}] {}", tag, msg);
    use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
    static BEHIND: AtomicU8 = AtomicU8::new(2);
    if BEHIND.load(Relaxed) == 2 { BEHIND.store(fs::read_to_string("/proc/cmdline").is_ok_and(|c| c.split_whitespace().any(|w| w == "splash")) as u8, Relaxed); }
    if BEHIND.load(Relaxed) == 1 { let _ = fs::write("/dev/kmsg", format!("bootd: {}\n", msg).as_bytes()); }
}

/// Why a service failed, as far as the last line of its log tells.
fn last_words(u: &Unit) -> String {
    let log = fs::read(&format!("/var/log/bootd/{}.log", u.name)).unwrap_or_default();
    let log = String::from_utf8_lossy(&log[log.len().saturating_sub(2000)..]).into_owned();
    let l: String = log.lines().rev().map(str::trim).find(|l| !l.is_empty()).unwrap_or("").chars().filter(|c| !c.is_control()).take(200).collect();
    if l.is_empty() { format!(" (exit {}).", u.exit_code) } else { format!(": {}\r\n         more: bootctl logs {}", l, proto::short(&u.name)) }
}

fn load_keymap(k: &str) {
    match tnu::kbd::load(k) {
        Ok(()) => status(OK, &format!("Loaded keymap {}.", k)),
        Err(e) => status(FAIL, &format!("Keymap {}: {}.", k, e)),
    }
}

fn load_unit(name: &str) -> Option<Unit> {
    let mut text = proto::unit_text("", name)?;
    // settings of the administrator (and of FreeTNU for the units of packages):
    // an update of the package replaces the unit, not this
    if let Ok(t) = fs::read_to_string(&format!("/etc/bootd/override/{}", proto::short(name))) { text.push('\n'); text.push_str(&t); }
    let mut u = parse_unit(name, &text);
    u.enabled = proto::is_enabled("", name);
    Some(u)
}

/// A service of a package, behind those it needs (docker: containerd), which are
/// started with it.
fn pull(units: &mut Vec<Unit>, name: &str, deep: u32) {
    if deep > 8 || units.iter().any(|u| u.name == name) { return; }
    let Some(mut u) = load_unit(name) else { return };
    if deep > 0 { u.enabled = true; }
    for n in tnu::units::read("", name, "service").map(|u| u.needs()).unwrap_or_default() { if n != name { pull(units, &n, deep + 1); } }
    if !units.iter().any(|u| u.name == name) { units.push(u); }
}

/// "90", "90s", "5m" in milliseconds
fn duration(v: &str) -> Option<u64> {
    let (n, k) = match v.strip_suffix('m') { Some(n) => (n, 60_000), None => (v.strip_suffix('s').unwrap_or(v), 1000) };
    n.trim().parse::<u64>().ok().filter(|n| *n > 0 && *n <= 86_400).map(|n| n * k)
}

/// "512K", "4M", plain bytes
fn bytes(v: &str) -> Option<u64> {
    let (n, k) = if let Some(n) = v.strip_suffix('K') { (n, 1 << 10) } else if let Some(n) = v.strip_suffix('M') { (n, 1 << 20) } else { (v, 1) };
    n.trim().parse::<u64>().ok().filter(|n| *n <= 1 << 20 || k == 1).map(|n| (n * k).max(4096))
}

fn signal(v: &str) -> Option<i32> {
    Some(match v.trim_start_matches("SIG") { "HUP" => 1, "INT" => 2, "QUIT" => 3, "USR1" => 10, "USR2" => 12, "TERM" => 15, "WINCH" => 28, x => x.parse().ok().filter(|n| (1..=64).contains(n))? })
}

fn parse_unit(name: &str, text: &str) -> Unit {
    let mut u = Unit { name: String::from(name), desc: String::from(name), exec: Vec::new(), kind: Kind::Simple, restart: Restart::No,
        user: 0, group: 0, enabled: true, foreground: false, tty: None, pid: 0, state: St::Inactive, restarts: 0, last_start: 0, exit_code: 0,
        timeout_start: 300_000, timeout_stop: 10_000, stop_sig: 15, reload_sig: 1, log_max: 4 << 20, fails: 0, due: 0, killed: false };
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
            "TimeoutStart" => if let Some(d) = duration(v) { u.timeout_start = d },
            "TimeoutStop" => if let Some(d) = duration(v) { u.timeout_stop = d },
            "StopSignal" => if let Some(n) = signal(v) { u.stop_sig = n },
            "ReloadSignal" => if let Some(n) = signal(v) { u.reload_sig = n },
            "LogMax" => if let Some(n) = bytes(v) { u.log_max = n },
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
            // w PATH - - - WORDS...: write them there
            "w" => { let _ = fs::write(f[1], f[5..].join(" ").as_bytes()); }
            _ => {}
        }
    }
}

fn chown_r(p: &str, uid: u32, gid: u32) {
    sys::chown(p, uid, gid);
    if fs::is_dir(p) { if let Ok(es) = fs::read_dir(p) { for e in es { chown_r(&fs::join(p, &e.name), uid, gid); } } }
}

/// Start (or start again) a unit. The unit file is read again first: a package
/// upgrade or an edit takes effect at the next start, without a reload command.
fn start(u: &mut Unit) {
    if let Some(n) = load_unit(&u.name) {
        *u = Unit { restarts: u.restarts, fails: u.fails, ..n };
    }
    if u.exec.is_empty() { u.state = St::Failed; u.exit_code = 127; return; }
    let env = vec![
        String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin:/apps/.bin"),
        String::from("TERM=freetnu"), String::from("HOME=/root"), String::from("LANG=C.UTF-8"),
    ];
    tnu::io::flush();
    let pid = sys::fork();
    if pid == 0 {
        sys::unblock_signals();
        if let Some(t) = &u.tty {
            // a login on another virtual terminal: new session, the VT becomes
            // its controlling terminal and stdin/stdout/stderr
            sys::setsid();
            let fd = sys::open(t, sys::O_RDWR, 0);
            if fd < 0 { sys::exit(1); }
            for i in 0..3 { sys::dup2(fd as i32, i); }
            if fd > 2 { sys::close(fd as i32); }
            term::set_foreground(sys::getpid());
        } else if u.foreground {
            // the login on the console: a session of its own too, with the
            // console as its controlling terminal (/dev/tty: pagers, sudo)
            sys::setsid();
            sys::ioctl(0, 0x540E, 0); // TIOCSCTTY
            term::set_foreground(sys::getpid());
        } else {
            sys::setpgid(0, 0);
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
        if u.user != 0 { let g = if u.group != 0 { u.group } else { u.user }; sys::setgroups(&[g]); sys::setgid(g); sys::setuid(u.user); }
        let argv: Vec<&str> = u.exec.iter().map(|s| s.as_str()).collect();
        let r = sys::execve(argv[0], &argv, &env);
        eprintln!("bootd: {}: exec {}: {}", u.name, argv[0], sys::strerror(r));
        sys::exit(127);
    }
    if pid < 0 { u.state = St::Failed; u.exit_code = 126; return; }
    u.pid = pid as i32;
    u.state = St::Running;
    u.last_start = sys::clock_monotonic_ms();
}

fn write_status(units: &[Unit]) {
    let mut s = String::new();
    for u in units {
        let st = match u.state { St::Inactive => "inactive", St::Running => "running", St::Exited => "exited", St::Failed => "failed", St::Stopped => "stopped", St::Stopping => "stopping", St::Waiting => "restarting" };
        s.push_str(&format!("{}\t{}\t{}\t{}\t{}\t{}\t{}\n", u.name, st, u.pid, u.restarts, u.exit_code, if u.enabled { "enabled" } else { "disabled" }, u.desc));
    }
    let _ = proto::put("/run/bootd/status", s.as_bytes(), 0o644);
}

/// Something the administrator should find later: the console belongs to the
/// login prompt by now, so it goes to bootd's own log and to dmesg.
fn note(msg: &str) {
    let _ = fs::append("/var/log/bootd/bootd.log", format!("{} {}\n", tnu::time::format_date(tnu::time::now()), msg).as_bytes());
    sys::klog(&format!("bootd: {}", msg));
}

/// Ask a unit to stop; reap() and timers() see it through.
fn stop(u: &mut Unit) {
    if u.pid <= 0 { if matches!(u.state, St::Waiting | St::Running) { u.state = St::Stopped; } u.due = 0; return; }
    if u.state == St::Stopping { return; }
    u.state = St::Stopping;
    u.killed = false;
    u.due = sys::clock_monotonic_ms() + u.timeout_stop;
    // the whole process group: a start script and what it runs
    if sys::kill(-u.pid, u.stop_sig) < 0 { sys::kill(u.pid, u.stop_sig); }
}

/// The main process of a unit is gone.
fn exited(u: &mut Unit, code: i32) {
    let pid = u.pid;
    let ran = sys::clock_monotonic_ms() - u.last_start;
    u.pid = 0;
    u.exit_code = code;
    // workers of a crashed or stopped master would keep its ports busy. After a
    // clean exit they are the point (dhclient -q goes to the background), and
    // the background jobs of a login session belong to the user
    if !u.foreground && (code != 0 || u.state == St::Stopping) { sys::kill(-pid, 9); }
    if u.state == St::Stopping { u.state = St::Stopped; u.due = 0; return; }
    u.state = if code == 0 { St::Exited } else { St::Failed };
    let again = match u.restart { Restart::Always => true, Restart::OnFailure => code != 0, Restart::No => false };
    if !again { return; }
    let quick = ran < 1000 || (code != 0 && ran < QUICK_MS);
    u.fails = if quick { u.fails + 1 } else { 0 };
    u.restarts += 1;
    if u.foreground {
        // the way into the system: never given up, only slowed down
        if u.tty.is_none() { term::cooked(); }
        if !quick || u.fails < 3 { start(u); return; }
        u.due = sys::clock_monotonic_ms() + 2000;
    } else {
        if u.fails > FAIL_LIMIT {
            note(&format!("{}: failed {} times in a row (exit {}), giving up; see: bootctl logs {}", u.name, u.fails, code, proto::short(&u.name)));
            return;
        }
        // 0.2 s, 0.4 s ... 6.4 s: gives a missing dependency time to appear
        u.due = sys::clock_monotonic_ms() + (100 << u.fails.min(6));
    }
    u.state = St::Waiting;
}

/// What `tpkg upgrade` has written down for the next start (22-tpkg-rebase).
const REBASE: &str = "/var/tpkg/rebase";

/// Deadlines: restarts that are due, stops and oneshot jobs that take too long.
fn timers(units: &mut [Unit]) -> bool {
    let now = sys::clock_monotonic_ms();
    let mut changed = false;
    for u in units.iter_mut() {
        match u.state {
            St::Waiting if now >= u.due => { u.due = 0; start(u); changed = true; }
            St::Stopping if now >= u.due && !u.killed => {
                note(&format!("{}: still running {} s after the stop signal, killed", u.name, u.timeout_stop / 1000));
                sys::kill(-u.pid, 9); sys::kill(u.pid, 9);
                u.killed = true;
            }
            St::Running if u.kind == Kind::Oneshot && now - u.last_start > u.timeout_start && !u.killed => {
                note(&format!("{}: not finished after {} s, killed", u.name, u.timeout_start / 1000));
                sys::kill(-u.pid, 9); sys::kill(u.pid, 9);
                u.killed = true;
            }
            _ => {}
        }
    }
    changed
}

const KERNEL_LOG: &str = "/var/log/kernel.log";

/// The logs of the last starts: kernel.log.1 is the previous one's.
fn keep_kernel_logs() {
    for i in (1..KEEP_LOGS).rev() { sys::rename(&format!("{}.{}", KERNEL_LOG, i), &format!("{}.{}", KERNEL_LOG, i + 1)); }
    sys::rename(KERNEL_LOG, &format!("{}.1", KERNEL_LOG));
}

/// What the kernel said since the last time goes to the disk at once: after a
/// machine stood still and was switched off, this is all there is to look at.
fn save_kernel_log(size: &mut usize) {
    if *size > 4 << 20 || sys::klogctl(9, 0) <= 0 { return; }
    let new = sys::klog_new();
    if new.is_empty() { return; }
    // (without the colours)
    let (mut text, mut esc) = (Vec::with_capacity(new.len()), false);
    for c in new { if esc { esc = !c.is_ascii_alphabetic(); } else if c == 0x1b { esc = true; } else { text.push(c); } }
    let fd = sys::open(KERNEL_LOG, sys::O_WRONLY | sys::O_CREAT | sys::O_APPEND, 0o640) as i32;
    if fd < 0 { return; }
    sys::write(fd, &text);
    sys::fsync(fd);
    sys::close(fd);
    *size += text.len();
}

/// Logs that grew past LogMax: NAME.log -> NAME.log.1 ... .3. The daemon keeps
/// its descriptor (opened O_APPEND), so the file is copied and then emptied.
fn rotate_logs(units: &[Unit]) {
    for (name, max) in units.iter().filter(|u| !u.foreground).map(|u| (u.name.as_str(), u.log_max)).chain([("bootd", 1 << 20)]) {
        let log = format!("{}/{}.log", proto::LOGS, name);
        if sys::stat(&log).map(|s| s.size <= max).unwrap_or(true) { continue; }
        for i in (1..KEEP_LOGS).rev() { sys::rename(&format!("{}.{}", log, i), &format!("{}.{}", log, i + 1)); }
        if fs::copy_file(&log, &format!("{}.1", log)).is_err() { sys::unlink(&format!("{}.1", log)); }
        // emptied even when the copy failed: a full disk is the worse problem
        let fd = sys::open(&log, sys::O_WRONLY | sys::O_TRUNC, 0);
        if fd >= 0 { sys::close(fd as i32); }
    }
}

fn reply(id: &str, code: i32, msg: &str) {
    if id.is_empty() { return; } // came through the old control file
    let _ = proto::put(&format!("{}/{}", proto::REPLIES, id), format!("{}\n{}\n", code, msg).as_bytes(), 0o600);
}

/// Answer the requests whose unit has arrived (or has failed to).
fn answer(units: &mut [Unit], waits: &mut Vec<Wait>) {
    let now = sys::clock_monotonic_ms();
    waits.retain_mut(|w| {
        let Some(u) = units.iter_mut().find(|u| u.name == w.unit) else { reply(&w.id, 1, "the unit is gone"); return false };
        let name = proto::short(&u.name);
        match (w.goal, u.state) {
            (Goal::Down | Goal::Cycle, St::Stopping) => {
                // SIGKILL cannot be ignored, but a process inside a stuck device call dies late
                if !u.killed || now < u.due + 5000 { return true; }
                reply(&w.id, 1, &format!("{} (pid {}) does not die, not even after SIGKILL", name, u.pid));
                false
            }
            (Goal::Down, _) => { reply(&w.id, 0, ""); false }
            (Goal::Cycle, _) => { start(u); w.goal = Goal::Up; w.since = now; true }
            (Goal::Up, St::Running) => {
                if u.kind == Kind::Oneshot || now - u.last_start < SETTLE_MS { return true; }
                reply(&w.id, 0, "");
                false
            }
            (Goal::Up, St::Exited) => { reply(&w.id, 0, ""); false }
            (Goal::Up, St::Stopping | St::Stopped) => { reply(&w.id, 1, &format!("{} was stopped while starting", name)); false }
            (Goal::Up, st) => {
                let why = match u.exit_code { 126 => String::from("cannot create a process"), 127 => String::from("its program cannot be executed"),
                    _ if u.killed => format!("not finished after {} s", u.timeout_start / 1000), c => format!("exit code {}", c) };
                reply(&w.id, 1, &format!("{} failed to start ({}){}; see: bootctl logs {}", name, why, if st == St::Waiting { ", retrying" } else { "" }, name));
                false
            }
        }
    });
}

/// One line from bootctl: `command [unit]`.
fn command(units: &mut Vec<Unit>, waits: &mut Vec<Wait>, id: &str, line: &str) {
    let mut it = line.split_whitespace();
    let (Some(cmd), arg) = (it.next(), it.next()) else { return reply(id, 2, "empty request") };
    match cmd {
        "poweroff" => shutdown(units, sys::REBOOT_POWEROFF),
        "reboot" => shutdown(units, sys::REBOOT_RESTART),
        "halt" => shutdown(units, sys::REBOOT_HALT),
        "reset-failed" if arg.is_none() => {
            for u in units.iter_mut() { u.fails = 0; if u.state == St::Failed { u.state = St::Inactive; } }
            return reply(id, 0, "");
        }
        "start" | "stop" | "restart" | "enable" | "disable" | "reload" | "reset-failed" => {}
        _ => return reply(id, 2, &format!("unknown command '{}'", cmd)),
    }
    let Some(arg) = arg else { return reply(id, 2, &format!("{} needs a unit name", cmd)) };
    // "nginx" names 65-nginx.service too; a unit whose package was removed can
    // still be running and must be stoppable
    let known = units.iter().find(|u| u.name == arg || proto::short(&u.name) == arg).map(|u| u.name.clone());
    let file = proto::find_unit("", arg);
    let Some(name) = file.clone().or(known.filter(|_| matches!(cmd, "stop" | "disable"))) else {
        return reply(id, 4, &format!("unit {} not found (bootctl list shows the installed ones)", arg));
    };
    if !units.iter().any(|u| u.name == name) {
        // installed after boot (tpkg install nginx ...)
        if load_unit(&name).is_none() { return reply(id, 1, &format!("{}: cannot read the unit file", name)); }
        let had = units.len();
        pull(units, &name, 0);
        // what it needs runs before it
        if matches!(cmd, "start" | "restart") { for u in units[had..].iter_mut().filter(|u| u.name != name) { start(u); } }
        units.sort_by(|a, b| a.name.cmp(&b.name));
    }
    let Some(u) = units.iter_mut().find(|u| u.name == name) else { return };
    let mut wait = |goal| waits.push(Wait { id: String::from(id), unit: name.clone(), goal, since: sys::clock_monotonic_ms() });
    match cmd {
        "enable" | "disable" => {
            // lasts across reboots
            let on = cmd == "enable";
            match proto::set_enabled("", &name, on) {
                Ok(()) => { u.enabled = on; reply(id, 0, ""); }
                Err(e) => reply(id, 1, &format!("/etc/bootd: {}", sys::strerror(e))),
            }
        }
        "reset-failed" => { u.fails = 0; if u.state == St::Failed { u.state = St::Inactive; } reply(id, 0, ""); }
        "reload" => {
            if u.state != St::Running || u.pid <= 0 { return reply(id, 1, &format!("{} is not running", arg)); }
            let r = sys::kill(u.pid, u.reload_sig);
            if r < 0 { reply(id, 1, &format!("{}: {}", arg, sys::strerror(r))) } else { reply(id, 0, "") }
        }
        "stop" => { stop(u); wait(Goal::Down); }
        "restart" => { u.fails = 0; stop(u); wait(Goal::Cycle); }
        _ => {
            // an explicit start clears the count of failures
            u.fails = 0;
            match u.state {
                St::Running => {}
                St::Stopping => return wait(Goal::Cycle),
                _ => { u.due = 0; start(u); }
            }
            wait(Goal::Up);
        }
    }
}

/// What was random at the last start goes into the kernel's generator, and
/// something new takes its place: also in a virtual machine or on a board
/// whose processor has no generator, nobody can compute what comes out.
fn seed() {
    const FILE: &str = "/var/lib/random-seed";
    let old = fs::read(FILE).unwrap_or_default();
    if !old.is_empty() { let _ = fs::write("/dev/random", &old); }
    let mut new = [0u8; 256];
    let Ok(r) = fs::File::open("/dev/urandom") else { return };
    if sys::read(r.fd, &mut new) != new.len() as i64 { return; }
    let _ = fs::write_mode(&format!("{}.new", FILE), &new, 0o600);
    sys::rename(&format!("{}.new", FILE), FILE);
}

fn shutdown(units: &mut [Unit], cmd: u64) -> ! {
    let what = match cmd { sys::REBOOT_RESTART => "Reboot", sys::REBOOT_POWEROFF => "Power-Off", _ => "Halt" };
    println!();
    // each service gets its own time to finish (a database flushes its files),
    // but all of them together 30 s, or what the slowest one may take: shutdown
    // must never hang
    let end = sys::clock_monotonic_ms() + units.iter().filter(|u| u.pid > 0 && !u.foreground).map(|u| u.timeout_stop).max().unwrap_or(0).max(30_000);
    for u in units.iter_mut().rev() {
        if u.pid <= 0 { continue; }
        let mut st = 0;
        // shells ignore SIGTERM at a prompt: login sessions are not waited for long
        let limit = if u.foreground { 1500 } else { u.timeout_stop };
        let until = (sys::clock_monotonic_ms() + limit).min(end.max(sys::clock_monotonic_ms() + 1000));
        if sys::kill(-u.pid, u.stop_sig) < 0 { sys::kill(u.pid, u.stop_sig); }
        let mut gone = false;
        while !gone && sys::clock_monotonic_ms() < until { gone = sys::wait4(u.pid, &mut st, WNOHANG) != 0; if !gone { sys::sleep_ms(20); } }
        if !gone { sys::kill(-u.pid, 9); sys::kill(u.pid, 9); for _ in 0..20 { if sys::wait4(u.pid, &mut st, WNOHANG) != 0 { break; } sys::sleep_ms(50); } }
        u.pid = 0;
        u.state = St::Stopped;
        status(if gone || u.foreground { OK } else { FAIL }, &format!("{} {}.", if gone || u.foreground { "Stopped" } else { "Killed" }, u.desc));
    }
    // what is left: sessions, daemons that left their group
    let mut st = 0;
    if sys::kill(-1, 15) == 0 {
        for _ in 0..20 { while sys::wait4(-1, &mut st, WNOHANG) > 0 {} if sys::kill(-1, 0) < 0 { break; } sys::sleep_ms(50); }
        sys::kill(-1, 9);
    }
    status(OK, "Stopped all remaining processes.");
    seed();
    sys::sync();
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
    println!("\n\x1b[1mbootd 0.2.0\x1b[0m running in system mode. Welcome to \x1b[1;96m{}\x1b[0m!\n", pretty);

    if tnu::merge::run() { status(OK, "Brought /bin, /sbin and /usr/sbin together in /usr/bin."); }
    tmpfiles();
    for d in [proto::REQUESTS, proto::REPLIES] { let _ = fs::mkdir_p(d, 0o700); }
    status(OK, "Created volatile files and directories.");
    seed();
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
    if tnu::time::clock_is_local() && tnu::time::tell_clock(true) == 0 { status(OK, "The hardware clock is in local time."); }
    // encrypted disks and LVM's volumes, for the file systems that follow
    if fs::exists("/sbin/vgchange") || fs::read_to_string("/etc/crypttab").is_ok_and(|t| t.lines().any(|l| !l.trim().is_empty() && !l.starts_with('#'))) {
        if tnu::process::run(&["/bin/cryptdisks", "-b", "start"]) == 0 { status(OK, "Opened the volumes of LVM and /etc/crypttab."); } else { status(FAIL, "Opening the volumes of LVM and /etc/crypttab (see above; cryptdisks start tries again)."); }
    }
    // disks of the administrator's own; one that fails does not stop the boot
    let tab = fs::read_to_string("/etc/fstab").unwrap_or_default();
    if tab.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).any(|w| w.len() > 2 && !w[0].starts_with('#') && w[1].starts_with('/') && w[1] != "/" && !w.get(3).is_some_and(|o| o.split(',').any(|x| x == "noauto"))) {
        if tnu::process::run(&["/bin/mount", "-a"]) == 0 { status(OK, "Mounted the file systems of /etc/fstab."); } else { status(FAIL, "Mounting the file systems of /etc/fstab (see above; mount -a tries again)."); }
    }
    if tab.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).any(|w| w.len() > 2 && !w[0].starts_with('#') && w[2] == "swap" && !w.get(3).is_some_and(|o| o.split(',').any(|x| x == "noauto"))) {
        if tnu::process::run(&["/bin/swapon", "-a"]) == 0 { status(OK, "Swap space is in use."); } else { status(FAIL, "Swap space (see above; swapon -a tries again)."); }
    }
    if tnu::apps::migrate() { status(OK, "Moved /Applications to /apps (the old name is a link now)."); }
    status(OK, "Reached target Local File Systems.");

    keep_kernel_logs();
    let (mut logged, mut next_log) = (0, 0);
    save_kernel_log(&mut logged);

    let mut units: Vec<Unit> = Vec::new();
    for n in proto::unit_names("") { if let Some(u) = load_unit(&n) { units.push(u); } }
    for n in proto::wanted("") { pull(&mut units, &n, 0); }
    rotate_logs(&units);
    status(INFO, &format!("Loaded {} service units.", units.len()));

    let (all, mut done) = (units.iter().filter(|u| u.enabled && !u.foreground).count().max(1), 0);
    let mut at = 0;
    let mut moving = fs::exists(REBASE);
    while at < units.len() {
        // (the packages have changed places: other units are there now)
        if moving && !fs::exists(REBASE) {
            moving = false;
            units.truncate(at);
            for n in proto::unit_names("") { if !units.iter().any(|u| u.name == n) { if let Some(u) = load_unit(&n) { units.push(u); } } }
            for n in proto::wanted("") { pull(&mut units, &n, 0); }
            if at >= units.len() { break; }
        }
        let u = &mut units[at];
        at += 1;
        if !u.enabled || u.foreground { continue; }
        far(50 + 46 * done / all.max(done));
        done += 1;
        if u.kind == Kind::Oneshot {
            start(u);
            if u.pid > 0 {
                // later units may rely on this one, so the boot waits, but not for ever
                let mut st = 0;
                while sys::wait4(u.pid, &mut st, WNOHANG) == 0 {
                    if sys::clock_monotonic_ms() - u.last_start > u.timeout_start { sys::kill(-u.pid, 9); sys::kill(u.pid, 9); }
                    sys::sleep_ms(5);
                }
                u.exit_code = exit_code(st);
                u.state = if u.exit_code == 0 { St::Exited } else { St::Failed };
                u.pid = 0;
            }
            if u.state == St::Exited { status(OK, &format!("Finished {}.", u.desc)); } else { status(FAIL, &format!("Failed to start {}{}", u.desc, last_words(u))); }
        } else {
            start(u);
            status(if u.state == St::Running { OK } else { FAIL }, &format!("Started {}.", u.desc));
        }
    }
    far(98);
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

    // sysinstall and older tools append bare commands to this file (no answer)
    let ctl = "/run/bootd/control";
    let mut waits: Vec<Wait> = Vec::new();
    let mut next_rotate = 0;
    // nothing is asked for in turns: children that end, requests and the old
    // control file wake the loop (0x80 moved here, 8 written and closed)
    let (chld, news) = (sys::signal_fd(1 << 16), sys::inotify());
    let events = news >= 0 && chld >= 0 && sys::inotify_watch(news as i32, proto::REQUESTS, 0x88) >= 0 && sys::inotify_watch(news as i32, "/run/bootd", 0x88) >= 0;
    loop {
        for fd in [chld, news] { if fd >= 0 { let mut b = [0u8; 4096]; while sys::read(fd as i32, &mut b) > 0 {} } }
        let mut changed = false;
        // reap children (services and orphans)
        loop {
            let mut st = 0;
            let pid = sys::wait4(-1, &mut st, WNOHANG);
            if pid <= 0 { break; }
            if let Some(u) = units.iter_mut().find(|u| u.pid == pid as i32) { exited(u, exit_code(st)); changed = true; }
        }
        changed |= timers(&mut units);
        let mut reqs: Vec<String> = fs::read_dir(proto::REQUESTS).unwrap_or_default().into_iter().map(|e| e.name).filter(|n| !n.starts_with('.')).collect();
        reqs.sort();
        for id in &reqs {
            let p = format!("{}/{}", proto::REQUESTS, id);
            let line = fs::read_to_string(&p).unwrap_or_default();
            sys::unlink(&p);
            command(&mut units, &mut waits, id, line.trim());
            changed = true;
        }
        if let Ok(cmds) = fs::read_to_string(ctl) {
            if !cmds.is_empty() {
                let _ = fs::write(ctl, b"");
                for line in cmds.lines() { command(&mut units, &mut waits, "", line); }
                changed = true;
            }
        }
        // the status first: who gets an answer may look at it at once
        if !waits.is_empty() { changed = true; }
        if changed { write_status(&units); }
        answer(&mut units, &mut waits);
        let now = sys::clock_monotonic_ms();
        if now >= next_log { next_log = now + 5000; save_kernel_log(&mut logged); }
        if now >= next_rotate {
            next_rotate = now + 60_000;
            rotate_logs(&units);
            // answers nobody fetched (bootctl was interrupted)
            for e in fs::read_dir(proto::REPLIES).unwrap_or_default() {
                let p = format!("{}/{}", proto::REPLIES, e.name);
                if sys::stat(&p).map(|s| s.mtime + 60 < tnu::time::now()).unwrap_or(false) { sys::unlink(&p); }
            }
            units.retain(|u| u.pid > 0 || fs::exists(&format!("{}/{}.service", proto::UNITS, u.name)));
        }
        if !events || !waits.is_empty() { sys::sleep_ms(if waits.is_empty() { 200 } else { 50 }); continue; }
        let due = units.iter().filter_map(|u| match u.state {
            St::Waiting => Some(u.due),
            St::Stopping if !u.killed => Some(u.due),
            St::Running if u.kind == Kind::Oneshot && !u.killed => Some(u.last_start + u.timeout_start + 1),
            _ => None,
        }).min().unwrap_or(next_rotate).min(next_rotate).min(next_log);
        let mut p = [chld, news].map(|fd| sys::PollFd { fd: fd as i32, events: 1, revents: 0 });
        sys::poll(&mut p, due.saturating_sub(sys::clock_monotonic_ms()).clamp(1, 60_000) as i32);
    }
}
