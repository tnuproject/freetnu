//! login — console login (getty + login in one).
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{fs, sys, term, users};

tnu::entry!(main);

/// The terminal this login runs on ("tty2"; the console is tty1).
fn tty_name() -> String {
    match sys::readlink("/proc/self/fd/0") {
        Ok(p) if p.starts_with("/dev/tty") && p.len() > 8 => String::from(p.trim_start_matches("/dev/")),
        Ok(p) if p.starts_with("/dev/pts/") => String::from(p.trim_start_matches("/dev/")),
        _ => String::from("tty1"),
    }
}

fn issue() {
    let u = sys::uname();
    let text = fs::read_to_string("/etc/issue").unwrap_or_else(|_| String::from("FreeTNU \\r (\\l)\n"));
    let text = text.replace("\\n", &u.nodename).replace("\\r", &u.release).replace("\\m", &u.machine)
        .replace("\\s", &u.sysname).replace("\\l", &tty_name());
    print!("{}", text);
    pending();
}

/// Work the installer left for the first boot (tnu-setup firstboot): one line,
/// so nobody wonders why the desktop is not there yet.
fn pending() {
    if let Ok(t) = fs::read_to_string("/run/motd.d/10-firstboot") { print!("{}", t); }
    else if fs::read_to_string("/etc/freetnu/firstboot").map(|t| !t.trim().is_empty()).unwrap_or(false) { println!("\x1b[1;33m*\x1b[0m Setting up this system: starting"); }
}

fn main() -> i32 {
    term::cooked();
    println!();
    issue();
    loop {
        let host = sys::uname().nodename;
        print!("{} login: ", host);
        tnu::io::flush();
        let Some(name) = tnu::io::read_line_stdin() else { sys::sleep_ms(500); continue };
        let name = name.trim().to_string();
        if name.is_empty() { pending(); continue; }
        let user = users::by_name(&name);
        let ok = match &user {
            Some(_) if !users::has_password(&name) => true,
            _ => { let pw = users::read_password("Password: "); users::check_password(&name, &pw) && user.is_some() }
        };
        if !ok {
            sys::sleep_ms(1500);
            println!("\nLogin incorrect");
            continue;
        }
        let u = user.unwrap();
        if let Some(why) = users::refused(&name) { println!("\n{}", why); sys::sleep_ms(1500); continue; }
        if users::must_change(&name) {
            println!("The password must be changed now.");
            let p = users::read_password("New password: ");
            if p.is_empty() || p != users::read_password("Retype new password: ") || users::check_password(&name, &p) || users::set_password(&name, &p).is_err() { println!("The password was not changed."); continue; }
        }
        let (_, nsec) = sys::clock_realtime();
        let _ = nsec;
        let last = format!("/var/log/lastlog.{}", u.name);
        if let Ok(prev) = fs::read_to_string(&last) { println!("Last login: {}", prev.trim()); }
        let _ = fs::write(&last, format!("{} on {}", tnu::time::format_date(tnu::time::now()), tty_name()).as_bytes());
        if let Ok(m) = fs::read_to_string("/etc/motd") { print!("{}", m); }
        // notes left by services (update available, ...)
        let mut notes: Vec<String> = fs::read_dir("/run/motd.d").unwrap_or_default().into_iter().map(|e| e.name).collect();
        notes.sort();
        for n in notes { if let Ok(t) = fs::read_to_string(&format!("/run/motd.d/{}", n)) { print!("{}", t); } }
        tnu::io::flush();
        users::switch_to(&u);
        if sys::chdir(&u.home) < 0 { sys::chdir("/"); }
        let path = "PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin:/Applications/.bin";
        let env = vec![
            format!("HOME={}", u.home), format!("USER={}", u.name), format!("LOGNAME={}", u.name),
            format!("SHELL={}", u.shell), String::from(path), String::from(if fs::exists("/etc/terminfo/f/freetnu") || fs::exists("/usr/share/terminfo/f/freetnu") { "TERM=freetnu" } else { "TERM=linux" }), format!("LANG={}", tnu::env::system_lang()),
        ];
        let argv0 = format!("-{}", fs::basename(&u.shell));
        let r = sys::execve(&u.shell, &[&argv0], &env);
        eprintln!("login: cannot execute {}: {}", u.shell, sys::strerror(r));
        return 1;
    }
}
