//! bootctl — control the bootd service manager.
//!
//! Exit status: 0 done, 1 the operation failed, 2 usage, 3 the unit is not
//! running (status, is-active), 4 there is no such unit.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{bootd, fs, sys};

tnu::entry!(main);

fn usage(code: i32) -> i32 {
    let t = "Usage: bootctl <command> [service]\n
  list                      list all services
  status [service]          show service status
  start|stop|restart <service>...
  reload <service>...       re-read the configuration (SIGHUP)
  enable|disable [--now] <service>...
                            start at boot or not; --now: also start or stop it
  logs <service> [-f] [-n N]
                            show what a service printed (-f: follow)
  reset-failed [service]    forget the failures counted against the restart limit
  is-active|is-enabled <service>
  poweroff|reboot|halt\n";
    if code == 0 { print!("{}", t) } else { eprint!("{}", t) }
    code
}

fn power(cmd: &str) -> i32 {
    // no answer comes back: bootd is busy stopping everything, us included
    let r = if fs::is_dir(bootd::REQUESTS) { bootd::post(cmd).map(|_| ()) }
        else { fs::append("/run/bootd/control", format!("{}\n", cmd).as_bytes()).map_err(|e| format!("cannot reach bootd: {}", sys::strerror(e))) };
    match r { Ok(()) => 0, Err(e) => { eprintln!("bootctl: {}: {}", cmd, if sys::geteuid() != 0 { "Permission denied (are you root?)" } else { &e }); 1 } }
}

fn send(cmd: &str, unit: &str) -> i32 {
    // in a chroot, or a system that is being built, there is no bootd to ask:
    // what lasts across reboots is in files
    if matches!(cmd, "enable" | "disable") && !fs::exists("/run/bootd") {
        let Some(n) = bootd::find_unit("", unit) else { return not_found(unit) };
        return match bootd::set_enabled("", &n, cmd == "enable") { Ok(()) => 0, Err(e) => { eprintln!("bootctl: /etc/bootd: {}", sys::strerror(e)); 1 } };
    }
    match bootd::request(&format!("{} {}", cmd, unit)) {
        Ok(m) => { if !m.is_empty() { println!("{}", m); } 0 }
        Err((c, m)) => { eprintln!("bootctl: {}: {}", cmd, m); c }
    }
}

/// bootd's table, plus the units installed since boot that it never touched.
fn table() -> Vec<Vec<String>> {
    let st = fs::read_to_string("/run/bootd/status").unwrap_or_default();
    let mut v: Vec<Vec<String>> = st.lines().map(|l| l.split('\t').map(String::from).collect::<Vec<_>>()).filter(|f| f.len() >= 7).collect();
    // bootd forgets the units of removed packages a little later
    let mut names = bootd::unit_names("");
    names.extend(tnu::units::names(""));
    v.retain(|f| f[2] != "0" || names.contains(&f[0]));
    for n in names {
        let en = if bootd::is_enabled("", &n) { "enabled" } else { "disabled" };
        if let Some(f) = v.iter_mut().find(|f| f[0] == n) { f[5] = String::from(en); continue; }
        let d = bootd::unit_key("", &n, "Description").unwrap_or_else(|| n.clone());
        v.push([n.as_str(), "inactive", "0", "0", "0", en, d.as_str()].iter().map(|s| s.to_string()).collect());
    }
    v.sort_by(|a, b| a[0].cmp(&b[0]));
    v
}

fn color(state: &str) -> &'static str {
    match state { "running" => "\x1b[32m", "failed" => "\x1b[31m", "exited" => "\x1b[36m", "stopping" | "restarting" => "\x1b[33m", _ => "\x1b[90m" }
}

fn list() -> i32 {
    println!("\x1b[1m{:<22} {:<10} {:>6} {:<9} {}\x1b[0m", "UNIT", "STATE", "PID", "ENABLED", "DESCRIPTION");
    for f in table() { println!("{:<22} {}{:<10}\x1b[0m {:>6} {:<9} {}", f[0], color(&f[1]), f[1], if f[2] == "0" { "-" } else { &f[2] }, f[5], f[6]); }
    0
}

fn not_found(n: &str) -> i32 { eprintln!("bootctl: unit {} not found (bootctl list shows the installed ones)", n); 4 }

fn status(n: &str) -> i32 {
    let Some(f) = table().into_iter().find(|f| f[0] == n || bootd::short(&f[0]) == n) else { return not_found(n) };
    println!("\x1b[1m● {}.service\x1b[0m - {}", f[0], f[6]);
    let own = format!("{}/{}.service", bootd::UNITS, f[0]);
    println!("     Loaded: {}; {}", if fs::exists(&own) { own } else { tnu::units::find("", &f[0], "service").unwrap_or(own) }, f[5]);
    println!("     Active: {}{}\x1b[0m{}", color(&f[1]), f[1], if f[2] != "0" { format!(" (pid {})", f[2]) } else { String::new() });
    println!("  Last exit: {}   Restarts: {}", f[4], f[3]);
    let log = format!("{}/{}.log", bootd::LOGS, f[0]);
    let last = tail(&log, 5);
    if !last.is_empty() { println!("        Log: {}", log); for l in last { println!("             {}", l); } }
    if f[1] == "running" { 0 } else { 3 }
}

/// The last `n` lines, continued in the rotated file when the current one is short.
fn tail(log: &str, n: usize) -> Vec<String> {
    let read = |p: &str| -> Vec<String> {
        let fd = sys::open(p, sys::O_RDONLY, 0);
        if fd < 0 { return Vec::new(); }
        let size = sys::fstat(fd as i32).map(|s| s.size).unwrap_or(0);
        // enough for the lines asked for, without reading a whole 4 MiB log for 20 of them
        let want = (n as u64 * 256).clamp(64 << 10, 64 << 20);
        let from = size.saturating_sub(want);
        sys::lseek(fd as i32, from as i64, 0);
        let d = fs::File { fd: fd as i32 }.read_all();
        let t = String::from_utf8_lossy(&d).into_owned();
        let mut v: Vec<String> = t.lines().map(String::from).collect();
        if from > 0 && !v.is_empty() { v.remove(0); } // cut in the middle
        v
    };
    let mut v = read(log);
    if v.len() < n { let mut old = read(&format!("{}.1", log)); old.append(&mut v); v = old; }
    v.split_off(v.len().saturating_sub(n))
}

fn logs(a: &[String]) -> i32 {
    let (mut n, mut follow, mut unit) = (50usize, false, None);
    let mut i = 0;
    while i < a.len() {
        match a[i].as_str() {
            "-f" | "--follow" => follow = true,
            "-n" => { i += 1; match a.get(i).and_then(|v| v.parse().ok()) { Some(v) => n = v, None => { eprintln!("bootctl: logs: -n needs a number"); return 2; } } }
            x if x.starts_with("-n") && x[2..].parse::<usize>().is_ok() => n = x[2..].parse().unwrap_or(50),
            x if x.starts_with('-') || unit.is_some() => { eprintln!("bootctl: logs: unexpected argument '{}'", x); return 2; }
            x => unit = Some(x.strip_suffix(".service").unwrap_or(x).to_string()),
        }
        i += 1;
    }
    let Some(unit) = unit else { eprintln!("bootctl: logs needs a service name"); return 2 };
    // "bootd" is the service manager's own log
    let name = if unit == "bootd" { unit } else { match bootd::find_unit("", &unit) { Some(u) => u, None => return not_found(&unit) } };
    let log = format!("{}/{}.log", bootd::LOGS, name);
    match sys::open(&log, sys::O_RDONLY, 0) {
        -13 => { eprintln!("bootctl: {}: Permission denied (are you root?)", log); return 1; }
        r if r < 0 => { if !follow { println!("{} has not printed anything yet", bootd::short(&name)); return 0; } }
        fd => { sys::close(fd as i32); }
    }
    let mut pos = sys::stat(&log).map(|s| s.size).unwrap_or(0);
    for l in tail(&log, n) { println!("{}", l); }
    tnu::io::flush();
    while follow {
        sys::sleep_ms(500);
        let size = sys::stat(&log).map(|s| s.size).unwrap_or(0);
        if size < pos { pos = 0; } // rotated: bootd emptied the file
        if size == pos { continue; }
        let fd = sys::open(&log, sys::O_RDONLY, 0);
        if fd < 0 { continue; }
        sys::lseek(fd as i32, pos as i64, 0);
        let d = fs::File { fd: fd as i32 }.read_all();
        pos += d.len() as u64;
        if !tnu::io::write_all(1, &d) { return 0; }
    }
    0
}

fn main() -> i32 {
    let args = tnu::env::args();
    let name = fs::basename(&args[0]).to_string();
    // poweroff / reboot / halt symlinks
    // systemctl, as the instructions of most programs say it: the same words here
    let args: Vec<String> = if name != "systemctl" { args } else {
        if args.get(1).map(String::as_str) == Some("daemon-reload") { return 0; } // bootd reads a unit again whenever it starts it
        if args.iter().any(|a| a == "--user") { eprintln!("systemctl: FreeTNU has no services of users, only bootd's (bootctl list)"); return 1; }
        let quiet = args.iter().any(|a| a == "-q" || a == "--quiet");
        let v: Vec<String> = args.into_iter().filter(|a| !matches!(a.as_str(), "-q" | "--quiet" | "--no-pager" | "--system" | "-l" | "--full" | "--no-block" | "-f" | "--force"))
            .map(|a| match a.as_str() { "list-units" | "list-unit-files" => String::from("list"), "reload-or-restart" | "try-restart" | "force-reload" => String::from("restart"), _ => a }).collect();
        if quiet { let null = sys::open("/dev/null", sys::O_WRONLY, 0); if null >= 0 { sys::dup2(null as i32, 1); } }
        v
    };
    if matches!(name.as_str(), "poweroff" | "reboot" | "halt" | "shutdown") {
        let cmd = if name == "shutdown" { if args.iter().any(|a| a == "-r") { "reboot" } else { "poweroff" } } else { name.as_str() };
        return power(cmd);
    }
    let Some(cmd) = args.get(1) else { return usage(0) };
    let now = args[2..].iter().any(|a| a == "--now");
    let units: Vec<String> = args[2..].iter().filter(|a| *a != "--now").map(|a| a.strip_suffix(".service").unwrap_or(a).to_string()).collect();
    if cmd != "logs" { if let Some(o) = units.iter().find(|u| u.starts_with('-')) { eprintln!("bootctl: unknown option '{}'", o); return 2; } }
    if now && !matches!(cmd.as_str(), "enable" | "disable") { eprintln!("bootctl: --now goes with enable and disable"); return 2; }
    match cmd.as_str() {
        "list" => list(),
        "status" => if units.is_empty() { list() } else { units.iter().map(|u| status(u)).max().unwrap_or(0) },
        "logs" => logs(&args[2..]),
        "start" | "stop" | "restart" | "reload" | "enable" | "disable" => {
            if units.is_empty() { eprintln!("bootctl: {} needs a service name", cmd); return 2; }
            let mut st = 0;
            for u in &units {
                let mut r = send(cmd, u);
                if r == 0 && now { r = send(if cmd == "enable" { "start" } else { "stop" }, u); }
                st = st.max(r);
            }
            st
        }
        "reset-failed" => if units.is_empty() { send(cmd, "") } else { units.iter().map(|u| send(cmd, u)).max().unwrap_or(0) },
        "is-active" | "is-enabled" => {
            let Some(n) = units.first() else { eprintln!("bootctl: {} needs a service name", cmd); return 2 };
            let Some(f) = table().into_iter().find(|f| f[0] == *n || bootd::short(&f[0]) == n) else { return not_found(n) };
            let (word, ok) = if cmd == "is-active" { (&f[1], f[1] == "running") } else { (&f[5], f[5] == "enabled") };
            println!("{}", word);
            if ok { 0 } else { 3 }
        }
        "poweroff" | "reboot" | "halt" => power(cmd),
        "-h" | "--help" | "help" => usage(0),
        _ => { eprintln!("bootctl: unknown command '{}'", cmd); usage(2) }
    }
}
