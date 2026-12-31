//! Client side of bootd (PID 1): unit files, enable state and requests.
//!
//! A request is a file in /run/bootd/requests (`command unit`), renamed into
//! place so bootd never reads half of one; the answer is the file of the same
//! name in /run/bootd/replies: the exit code on the first line, then a message.
use crate::{fs, sys};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const UNITS: &str = "/etc/bootd/services";
pub const REQUESTS: &str = "/run/bootd/requests";
pub const REPLIES: &str = "/run/bootd/replies";
pub const LOGS: &str = "/var/log/bootd";

/// `65-nginx` -> `nginx`: the number only orders the boot
pub fn short(name: &str) -> &str {
    name.split_once('-').filter(|(p, _)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())).map(|(_, r)| r).unwrap_or(name)
}

/// Names of the installed units (without `.service`), in boot order.
pub fn unit_names(root: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(&format!("{}{}", root, UNITS)).unwrap_or_default().into_iter()
        .filter_map(|e| e.name.strip_suffix(".service").map(String::from)).collect();
    v.sort();
    v
}

/// The unit called `arg`: its file name or the name without the number.
pub fn find_unit(root: &str, arg: &str) -> Option<String> {
    let arg = arg.strip_suffix(".service").unwrap_or(arg);
    if arg.is_empty() || arg.contains('/') { return None; }
    let names = unit_names(root);
    names.iter().find(|n| *n == arg).or_else(|| names.iter().find(|n| short(n) == arg)).cloned()
        // a service of a package, by systemd's unit of it (nginx.service)
        .or_else(|| crate::units::find(root, arg, "service").map(|_| arg.to_string()))
}

/// What a unit file says, bootd's own or systemd's in its words.
pub fn unit_text(root: &str, name: &str) -> Option<String> {
    fs::read_to_string(&format!("{}{}/{}.service", root, UNITS, name)).ok().or_else(|| crate::units::native(root, name))
}

/// The services of packages somebody wants at the start.
pub fn wanted(root: &str) -> Vec<String> {
    let own = unit_names(root);
    let mut v: Vec<String> = fs::read_dir(&format!("{}/etc/bootd/enabled", root)).unwrap_or_default().into_iter().map(|e| e.name)
        .filter(|n| !own.iter().any(|o| o == n || short(o) == n) && crate::units::find(root, n, "service").is_some()).collect();
    v.sort();
    v
}

/// One `Key=value` of a unit file.
pub fn unit_key(root: &str, name: &str, key: &str) -> Option<String> {
    let text = unit_text(root, name)?;
    text.lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim() == key).last().map(|(_, v)| v.trim().to_string())
}

/// Started at boot? The markers bootctl writes win over the unit's Enabled=.
pub fn is_enabled(root: &str, name: &str) -> bool {
    let mark = |d: &str| [name, short(name)].iter().any(|n| fs::exists(&format!("{}/etc/bootd/{}/{}", root, d, n)));
    if mark("disabled") { return false; }
    mark("enabled") || !matches!(unit_key(root, name, "Enabled").as_deref(), Some("no") | Some("false"))
}

/// Write the enable state; works on any root (the installer's overlay too).
pub fn set_enabled(root: &str, name: &str, on: bool) -> Result<(), i64> {
    for d in ["enabled", "disabled"] {
        fs::mkdir_p(&format!("{}/etc/bootd/{}", root, d), 0o755)?;
        for n in [name, short(name)] { sys::unlink(&format!("{}/etc/bootd/{}/{}", root, d, n)); }
    }
    fs::write(&format!("{}/etc/bootd/{}/{}", root, if on { "enabled" } else { "disabled" }, short(name)), b"")
}

/// Write `data` so that a reader sees the old file or the whole new one.
pub fn put(path: &str, data: &[u8], mode: u32) -> Result<(), i64> {
    let tmp = format!("{}/.{}.tmp", fs::dirname(path), fs::basename(path));
    fs::write_mode(&tmp, data, mode)?;
    sys::chmod(&tmp, mode);
    let r = sys::rename(&tmp, path);
    if r < 0 { sys::unlink(&tmp); return Err(r); }
    Ok(())
}

/// Post a request; the id names its reply.
pub fn post(cmd: &str) -> Result<String, String> {
    let id = format!("{}-{}", sys::getpid(), sys::clock_monotonic_ms());
    put(&format!("{}/{}", REQUESTS, id), format!("{}\n", cmd).as_bytes(), 0o600)
        .map_err(|e| if e == -13 { String::from("Permission denied (are you root?)") } else { format!("cannot reach bootd: {}", sys::strerror(e)) })?;
    Ok(id)
}

/// Send a request and wait for its result: bootd's message, or (exit code,
/// reason). bootd bounds every operation itself, so this ends too.
pub fn request(cmd: &str) -> Result<String, (i32, String)> {
    if !fs::is_dir(REQUESTS) {
        // a bootd from before the requests directory is still running (an
        // update was installed and the system not yet restarted)
        return fs::append("/run/bootd/control", format!("{}\n", cmd).as_bytes()).map(|_| String::new())
            .map_err(|e| (1, format!("cannot reach bootd: {}", sys::strerror(e))));
    }
    let id = post(cmd).map_err(|e| (1, e))?;
    let reply = format!("{}/{}", REPLIES, id);
    let t0 = sys::clock_monotonic_ms();
    loop {
        if let Ok(t) = fs::read_to_string(&reply) {
            sys::unlink(&reply);
            let (code, msg) = t.split_once('\n').unwrap_or((t.as_str(), ""));
            let msg = msg.trim_end().to_string();
            return match code.trim().parse::<i32>() { Ok(0) => Ok(msg), Ok(c) => Err((c, msg)), Err(_) => Err((1, String::from("invalid reply from bootd"))) };
        }
        // not even taken after 15 s: bootd is stuck or shutting down
        let waited = sys::clock_monotonic_ms() - t0;
        if waited > 15_000 && fs::exists(&format!("{}/{}", REQUESTS, id)) {
            sys::unlink(&format!("{}/{}", REQUESTS, id));
            return Err((1, String::from("bootd does not answer")));
        }
        if waited > 1_900_000 { return Err((1, String::from("bootd did not finish the operation"))); }
        sys::sleep_ms(50);
    }
}

/// (state, pid) of a unit as bootd last reported it.
pub fn state(name: &str) -> Option<(String, i32)> {
    fs::read_to_string("/run/bootd/status").ok()?.lines().map(|l| l.split('\t').collect::<Vec<&str>>())
        .find(|f| f.len() >= 7 && (f[0] == name || short(f[0]) == name)).map(|f| (f[1].to_string(), f[2].parse().unwrap_or(0)))
}
