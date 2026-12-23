//! tnu-updated: system updates for the desktop, as the D-Bus service
//! org.freetnu.Update1 (object /org/freetnu/Update1). System Settings'
//! "System Update" page uses it (universev2, recipe kcm-freetnu-update).
//!
//! The work is tnu-update's: this service runs it and publishes how far it is.
//! Methods: Check(), Apply(), Reboot(). Properties: State (idle, checking,
//! available, uptodate, installing, done, failed), CurrentVersion,
//! CurrentName, Edition, NewVersion, Codename, Released, Notes, Size (bytes),
//! Progress (0-100), Message, LastCheck (Unix time).
//!
//! Check is for everybody. Apply and Reboot are for administrators (root and
//! the group wheel) without another password: only an update signed with
//! FreeTNU's key can be installed this way.
#![no_std]
#![no_main]
use tnu::dbus::{self, asv, s, Bus, Msg, Val};
use tnu::prelude::*;
use tnu::{env, fs, process, sys, users};

tnu::entry!(main);

const PATH: &str = "/org/freetnu/Update1";
const IFACE: &str = "org.freetnu.Update1";
const TOOL: &str = "/usr/sbin/tnu-update";
const LOG: &str = "/var/log/tnu-update.log";
const OUT: &str = "/run/tnu-updated.out";

#[derive(Clone, Default, PartialEq)]
struct St { state: String, current: String, name: String, edition: String, version: String, codename: String, released: String, notes: String, bundle: String, size: u64, pct: u32, msg: String, last: u64 }

struct Job { pid: i32, check: bool }

fn props(t: &St) -> Vec<(&'static str, Val)> {
    vec![("State", s(&t.state)), ("CurrentVersion", s(&t.current)), ("CurrentName", s(&t.name)), ("Edition", s(&t.edition)), ("NewVersion", s(&t.version)),
        ("Codename", s(&t.codename)), ("Released", s(&t.released)), ("Notes", s(&t.notes)), ("Size", Val::T(t.size)), ("Progress", Val::U(t.pct)), ("Message", s(&t.msg)), ("LastCheck", Val::T(t.last))]
}

fn introspect(path: &str) -> String {
    if path != PATH { return String::from("<node><node name=\"org/freetnu/Update1\"/></node>"); }
    let p: String = props(&St::default()).iter().map(|(n, v)| format!("<property name=\"{}\" type=\"{}\" access=\"read\"/>", n, v.sig())).collect();
    format!("<node><interface name=\"{}\"><method name=\"Check\"/><method name=\"Apply\"/><method name=\"Reboot\"/>{}</interface>\
        <interface name=\"org.freedesktop.DBus.Properties\"><method name=\"Get\"><arg type=\"s\" direction=\"in\"/><arg type=\"s\" direction=\"in\"/><arg type=\"v\" direction=\"out\"/></method>\
        <method name=\"GetAll\"><arg type=\"s\" direction=\"in\"/><arg type=\"a{{sv}}\" direction=\"out\"/></method>\
        <signal name=\"PropertiesChanged\"><arg type=\"s\"/><arg type=\"a{{sv}}\"/><arg type=\"as\"/></signal></interface></node>", IFACE, p)
}

fn admin(uid: Option<u32>) -> bool {
    match uid { Some(0) => true, Some(u) => users::by_uid(u).is_some_and(|x| users::groups_of(&x.name).iter().any(|g| g == "wheel")), None => false }
}

fn start(args: &[&str], out: &str) -> Option<i32> {
    sys::unlink(out);
    let mut argv = vec!["tnu-update"];
    argv.extend(args);
    process::spawn_logged(TOOL, &argv, &env::vars(), out, true).ok()
}

/// What the running tnu-update has said so far.
fn watch(t: &mut St) {
    let text = fs::read_to_string(LOG).unwrap_or_default();
    if let Some((p, m)) = text.lines().filter_map(|l| l.trim().strip_prefix("@progress ")).last().and_then(|l| l.split_once(' ')) {
        t.pct = p.parse().unwrap_or(t.pct);
        t.msg = String::from(m);
    }
    // the download is the first half: how much of the file is there
    if t.pct == 2 && t.size > 0 && !t.bundle.is_empty() {
        if let Ok(st) = sys::stat(&format!("/var/tnu-update/incoming/{}.part", t.bundle)) { t.pct = 2 + (st.size as u64 * 46 / t.size).min(46) as u32; }
    }
}

fn finished(t: &mut St, check: bool, code: i32) {
    if check {
        let text = fs::read_to_string(OUT).unwrap_or_default();
        let get = |k: &str| text.lines().find_map(|l| l.split_once('=').filter(|x| x.0 == k)).map(|x| String::from(x.1)).unwrap_or_default();
        (t.current, t.name, t.edition) = (get("current"), get("name"), get("variant"));
        (t.version, t.codename, t.released, t.notes, t.bundle, t.size) = (get("version"), get("codename"), get("released"), get("notes"), get("bundle"), get("size").parse().unwrap_or(0));
        t.msg = get("error");
        t.last = tnu::time::now();
        t.state = String::from(if code != 0 { "failed" } else if t.version.is_empty() { "uptodate" } else { "available" });
        sys::unlink(OUT);
    } else if code == 0 && t.pct == 100 {
        (t.state, t.msg) = (String::from("done"), String::new());
    } else {
        let log = fs::read_to_string(LOG).unwrap_or_default();
        t.msg = log.lines().rev().find(|l| l.starts_with("tnu-update:")).map(|l| String::from(l.trim_start_matches("tnu-update: "))).unwrap_or_else(|| format!("the update did not finish (see {})", LOG));
        t.state = String::from("failed");
    }
}

fn handle(bus: &mut Bus, t: &mut St, job: &mut Option<Job>, m: &Msg) {
    let a = m.args();
    let arg = |i: usize| a.get(i).and_then(|x| x.str()).unwrap_or("").to_string();
    match (m.iface.as_str(), m.member.as_str()) {
        ("org.freedesktop.DBus.Peer", "Ping") => bus.reply(m, &[]),
        (_, "Introspect") => bus.reply(m, &[s(&introspect(&m.path))]),
        ("org.freedesktop.DBus.Properties", "GetAll") => bus.reply(m, &[asv(if arg(0) == IFACE { props(t) } else { Vec::new() })]),
        ("org.freedesktop.DBus.Properties", "Get") => match props(t).into_iter().find(|p| p.0 == arg(1)) {
            Some((_, v)) => bus.reply(m, &[dbus::v(v)]),
            None => bus.error(m, "org.freedesktop.DBus.Error.UnknownProperty", "no such property"),
        },
        (IFACE | "", "Check") => {
            if job.is_none() {
                match start(&["check", "--porcelain"], OUT) { Some(pid) => { *job = Some(Job { pid, check: true }); t.state = String::from("checking"); } None => return bus.error(m, "org.freetnu.Update1.Error.Failed", "cannot start tnu-update") }
            }
            bus.reply(m, &[]);
        }
        (IFACE | "", "Apply" | "Reboot") => {
            let uid = bus.uid_of(&m.sender);
            if !admin(uid) { return bus.error(m, "org.freedesktop.DBus.Error.AccessDenied", "only administrators (the group wheel) can update the system"); }
            if job.is_some() { return bus.error(m, "org.freetnu.Update1.Error.Busy", "a check or an update is running"); }
            if m.member == "Reboot" {
                bus.reply(m, &[]);
                sys::sync();
                process::run(&["/usr/bin/bootctl", "reboot"]);
                return;
            }
            sys::klog(&format!("tnu-updated: update to {} asked for by user {}", t.version, uid.unwrap_or(0)));
            match start(&["apply", "-y", "--progress"], LOG) {
                Some(pid) => { *job = Some(Job { pid, check: false }); (t.state, t.pct, t.msg) = (String::from("installing"), 0, String::new()); bus.reply(m, &[]); }
                None => bus.error(m, "org.freetnu.Update1.Error.Failed", "cannot start tnu-update"),
            }
        }
        _ => if !m.no_reply() { bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("no method {}.{}", m.iface, m.member)); },
    }
}

fn main() -> i32 {
    let mut bus = None;
    for _ in 0..150 {
        match Bus::connect(dbus::SYSTEM_BUS) { Ok(b) => { bus = Some(b); break; } Err(_) => sys::sleep_ms(200) }
    }
    let Some(mut bus) = bus else { eprintln!("tnu-updated: cannot connect to the system bus"); return 1 };
    if !bus.own(IFACE) { eprintln!("tnu-updated: cannot own {}", IFACE); return 1; }
    let mut t = St { state: String::from("idle"), ..Default::default() };
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let get = |k: &str| os.lines().find_map(|l| l.split_once('=').filter(|x| x.0 == k)).map(|x| String::from(x.1.trim_matches('"'))).unwrap_or_default();
    (t.current, t.name, t.edition) = (get("VERSION_ID"), get("PRETTY_NAME"), get("VARIANT_ID"));
    let mut job: Option<Job> = None;
    loop {
        let was = t.clone();
        match bus.recv(if job.is_some() { 300 } else { 60_000 }) {
            Err(()) => { eprintln!("tnu-updated: the system bus went away"); return 1; }
            Ok(Some(m)) => if m.kind == dbus::CALL { handle(&mut bus, &mut t, &mut job, &m); },
            Ok(None) => {}
        }
        if let Some(j) = &job {
            if !j.check { watch(&mut t); }
            let mut st = 0;
            let r = sys::wait4(j.pid, &mut st, 1); // WNOHANG
            if r != 0 { let check = j.check; job = None; finished(&mut t, check, if r < 0 { 1 } else { process::exit_code(st) }); }
        }
        if t != was {
            let old = props(&was);
            let changed = props(&t).into_iter().zip(old).filter(|(n, o)| format!("{:?}", n.1) != format!("{:?}", o.1)).map(|(n, _)| n).collect();
            bus.props_changed(PATH, IFACE, changed);
        }
    }
}
