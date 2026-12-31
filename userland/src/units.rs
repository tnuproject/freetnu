//! Units of systemd: packages bring one for each of their services, and
//! FreeTNU starts these as they are. This reads them; /usr/libexec/unit-run
//! carries them out, bootd looks after what then runs.
use crate::{fs, sys, users};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

/// Who comes first wins: the administrator's own, then the packages'.
pub const DIRS: [&str; 4] = ["/etc/systemd/system", "/run/systemd/system", "/usr/local/lib/systemd/system", "/usr/lib/systemd/system"];
pub const RUN: &str = "/usr/libexec/unit-run";

/// What FreeTNU does itself, or what is of no use without systemd.
const OURS: &[&str] = &["dbus", "dbus-broker", "NetworkManager", "NetworkManager-dispatcher", "NetworkManager-wait-online", "wpa_supplicant", "bluetooth", "sddm", "upower", "polkit", "udisks2",
    "getty", "console-getty", "serial-getty", "autovt", "emergency", "rescue", "debug-shell", "seatd", "accounts-daemon", "power-profiles-daemon", "usbmuxd", "ModemManager"];

/// The file of `NAME.service` (or of its template, for NAME@INSTANCE).
pub fn find(root: &str, name: &str, kind: &str) -> Option<String> {
    if name.is_empty() || name.contains('/') { return None; }
    let own = |n: &str| DIRS.iter().map(|d| format!("{}{}/{}.{}", root, d, n, kind)).find(|p| fs::exists(p));
    own(name).or_else(|| name.split_once('@').filter(|(_, i)| !i.is_empty()).and_then(|(t, _)| own(&format!("{}@", t))))
        // (/dev/null: the administrator does not want it)
        .filter(|p| sys::readlink(p).map_or(true, |t| t != "/dev/null"))
}

/// All services there are files of, without templates, by name.
pub fn names(root: &str) -> Vec<String> {
    let mut v: Vec<String> = DIRS.iter().flat_map(|d| fs::read_dir(&format!("{}{}", root, d)).unwrap_or_default())
        .filter_map(|e| e.name.strip_suffix(".service").map(String::from))
        .filter(|n| !n.ends_with('@') && !n.starts_with("systemd-") && !OURS.contains(&n.as_str())).collect();
    v.sort(); v.dedup();
    v
}

pub struct Unit { pub name: String, keys: Vec<(String, String, String)> }

/// A unit with what the administrator adds to it (NAME.service.d/*.conf).
pub fn read(root: &str, name: &str, kind: &str) -> Option<Unit> {
    let name = name.strip_suffix(&format!(".{}", kind)).unwrap_or(name);
    let file = find(root, name, kind)?;
    let mut keys = Vec::new();
    parse(&fs::read_to_string(&file).ok()?, &mut keys);
    let mut more: Vec<(String, String)> = Vec::new();
    for d in DIRS {
        let d = format!("{}{}/{}.{}.d", root, d, name, kind);
        for e in fs::read_dir(&d).unwrap_or_default() { if e.name.ends_with(".conf") && !more.iter().any(|(n, _)| *n == e.name) { more.push((e.name.clone(), format!("{}/{}", d, e.name))); } }
    }
    more.sort();
    for (_, p) in more { parse(&fs::read_to_string(&p).unwrap_or_default(), &mut keys); }
    Some(Unit { name: name.to_string(), keys })
}

fn parse(text: &str, keys: &mut Vec<(String, String, String)>) {
    let mut section = String::new();
    let mut whole = String::new();
    for l in text.lines() {
        let l = l.trim();
        if whole.is_empty() && (l.is_empty() || l.starts_with('#') || l.starts_with(';')) { continue; }
        if !whole.is_empty() && (l.starts_with('#') || l.starts_with(';')) { continue; } // a remark between two parts of a line
        if let Some(p) = l.strip_suffix('\\') { whole.push_str(p.trim_end()); whole.push(' '); continue; }
        whole.push_str(l);
        let l = core::mem::take(&mut whole);
        if let Some(s) = l.strip_prefix('[').and_then(|s| s.strip_suffix(']')) { section = s.to_string(); continue; }
        let Some((k, v)) = l.split_once('=') else { continue };
        let (k, v) = (k.trim(), v.trim());
        // nothing behind the sign: what was said before does not count
        if v.is_empty() { keys.retain(|x| !(x.0 == section && x.1 == k)); continue; }
        keys.push((section.clone(), k.to_string(), v.to_string()));
    }
}

impl Unit {
    /// Every value of a key, in order; %-letters are replaced.
    pub fn all(&self, section: &str, key: &str) -> Vec<String> { self.keys.iter().filter(|k| k.0 == section && k.1 == key).map(|k| self.fill(&k.2)).collect() }
    /// Those of a key that counts only once.
    pub fn one(&self, section: &str, key: &str) -> Option<String> { self.all(section, key).pop() }
    /// Those of a list: words of all its lines.
    pub fn words(&self, section: &str, key: &str) -> Vec<String> { self.all(section, key).iter().flat_map(|v| split(v)).collect() }
    pub fn yes(&self, section: &str, key: &str) -> bool { self.one(section, key).is_some_and(|v| matches!(v.as_str(), "yes" | "true" | "on" | "1")) }
    pub fn has(&self, section: &str, key: &str) -> bool { self.keys.iter().any(|k| k.0 == section && k.1 == key) }

    fn fill(&self, v: &str) -> String {
        if !v.contains('%') { return v.to_string(); }
        let (prefix, inst) = self.name.split_once('@').unwrap_or((&self.name, ""));
        let user = self.keys.iter().rev().find(|k| k.0 == "Service" && k.1 == "User").map(|k| k.2.clone()).filter(|u| !u.contains('%'));
        let mut out = String::new();
        let mut it = v.chars();
        while let Some(c) = it.next() {
            if c != '%' { out.push(c); continue; }
            match it.next() {
                Some('n') => out.push_str(&format!("{}.service", self.name)), Some('N') => out.push_str(&self.name),
                Some('p') | Some('P') => out.push_str(prefix), Some('i') => out.push_str(inst), Some('I') => out.push_str(&inst.replace('-', "/")),
                Some('t') => out.push_str("/run"), Some('S') => out.push_str("/var/lib"), Some('C') => out.push_str("/var/cache"), Some('L') => out.push_str("/var/log"), Some('E') => out.push_str("/etc"),
                Some('T') => out.push_str("/tmp"), Some('V') => out.push_str("/var/tmp"),
                Some('H') | Some('l') => out.push_str(fs::read_to_string("/proc/sys/kernel/hostname").unwrap_or_default().trim()),
                Some('m') => out.push_str(fs::read_to_string("/etc/machine-id").unwrap_or_default().trim()),
                Some('u') => out.push_str(user.as_deref().unwrap_or("root")),
                Some('h') => out.push_str(&user.as_deref().and_then(users::by_name).map_or(String::from("/root"), |u| u.home)),
                Some('%') => out.push('%'), Some(x) => { out.push('%'); out.push(x); } None => out.push('%'),
            }
        }
        out
    }

    /// The services that must run for this one, among those started this way.
    pub fn needs(&self) -> Vec<String> { self.others(false) }
    /// What has to be done once before it starts (keys for sshd).
    pub fn before(&self) -> Vec<String> { self.others(true) }
    fn others(&self, once: bool) -> Vec<String> {
        ["Requires", "Wants", "BindsTo"].iter().flat_map(|k| self.words("Unit", k)).filter_map(|n| n.strip_suffix(".service").map(String::from))
            .filter(|n| !n.starts_with("systemd-") && !OURS.contains(&n.as_str()) && read("", n, "service").is_some_and(|u| (u.kind() == "oneshot") == once)).collect()
    }
    /// A signal that has the service read its settings again, if that is all ExecReload does.
    fn reload(&self) -> Option<String> {
        let v = self.all("Service", "ExecReload");
        if v.len() != 1 || !v[0].contains("MAINPID") || !v[0].contains("kill") { return None; }
        let w = split(&v[0]);
        for (i, x) in w.iter().enumerate() {
            if let Some(s) = x.strip_prefix("--signal=") { return Some(s.trim_start_matches("SIG").to_string()); }
            if x == "-s" { return w.get(i + 1).map(|s| s.trim_start_matches("SIG").to_string()); }
            if let Some(s) = x.strip_prefix('-').filter(|s| s.starts_with(|c: char| c.is_ascii_uppercase() || c.is_ascii_digit())) { return Some(s.trim_start_matches("SIG").to_string()); }
        }
        Some(String::from("TERM"))
    }
    /// Does somebody have to stay and look after it? (Otherwise unit-run turns
    /// into the service itself.)
    pub fn attended(&self) -> bool {
        self.kind() == "forking" || ["ExecStop", "ExecStopPost", "ExecStartPost"].iter().any(|k| self.has("Service", k)) || (self.has("Service", "ExecReload") && self.reload().is_none())
    }
    pub fn kind(&self) -> String { self.one("Service", "Type").unwrap_or_else(|| String::from(if self.has("Service", "ExecStart") { "simple" } else { "oneshot" })) }
}

/// The unit as bootd's own files say it.
pub fn native(root: &str, name: &str) -> Option<String> {
    let u = read(root, name, "service")?;
    let mut s = format!("[Service]\nExec={} {}\nType={}\n", RUN, name, if u.kind() == "oneshot" { "oneshot" } else { "simple" });
    if let Some(d) = u.one("Unit", "Description") { s.push_str(&format!("Description={}\n", d)); }
    s.push_str(match u.one("Service", "Restart").as_deref() { Some("always") => "Restart=always\n", Some("on-failure" | "on-abnormal" | "on-abort" | "on-watchdog") => "Restart=on-failure\n", _ => "Restart=no\n" });
    for (theirs, ours) in [("TimeoutStartSec", "TimeoutStart"), ("TimeoutStopSec", "TimeoutStop"), ("TimeoutSec", "TimeoutStop")] {
        if let Some(t) = u.one("Service", theirs).and_then(|v| seconds(&v)) { s.push_str(&format!("{}={}\n", ours, t.min(86_400))); }
    }
    if !u.attended() {
        if let Some(k) = u.one("Service", "KillSignal") { s.push_str(&format!("StopSignal={}\n", k)); }
        if let Some(k) = u.reload() { s.push_str(&format!("ReloadSignal={}\n", k)); }
    }
    s.push_str("Enabled=no\n");
    Some(s)
}

/// "90", "1min 30s", "2h"; None: no limit
pub fn seconds(v: &str) -> Option<u64> {
    let (mut sum, mut n, mut unit) = (0u64, String::new(), String::new());
    let mut add = |n: &mut String, unit: &mut String| -> Option<()> {
        if n.is_empty() { return Some(()); }
        let x: u64 = n.parse().ok()?;
        sum += match unit.as_str() { "" | "s" | "sec" | "second" | "seconds" => x, "m" | "min" | "minute" | "minutes" => x * 60, "h" | "hr" | "hour" | "hours" => x * 3600, "d" | "day" | "days" => x * 86400, "ms" | "msec" => x / 1000, _ => return None };
        n.clear(); unit.clear(); Some(())
    };
    for c in v.chars() {
        if c.is_ascii_digit() { if !unit.is_empty() { add(&mut n, &mut unit)?; } n.push(c); } else if c.is_ascii_alphabetic() { unit.push(c); } else if c != ' ' { return None; }
    }
    if n.is_empty() { return None; }
    add(&mut n, &mut unit)?;
    Some(sum).filter(|s| *s > 0)
}

/// The words of a line, with systemd's quotes and escapes.
pub fn split(v: &str) -> Vec<String> {
    let (mut out, mut cur, mut quote, mut any) = (Vec::new(), String::new(), None, false);
    let mut it = v.chars().peekable();
    while let Some(c) = it.next() {
        match (quote, c) {
            (None, ' ' | '\t') => if any { out.push(core::mem::take(&mut cur)); any = false; },
            (None, '"' | '\'') if !any => { quote = Some(c); any = true; }
            (Some(q), c) if c == q => quote = None,
            (_, '\\') => { any = true; match it.next() { Some('n') => cur.push('\n'), Some('t') => cur.push('\t'), Some('s') => cur.push(' '),
                Some('x') => { let h: String = (0..2).filter_map(|_| it.next()).collect(); cur.push(u8::from_str_radix(&h, 16).unwrap_or(b'?') as char); }
                Some(c) => cur.push(c), None => {} } }
            (_, c) => { cur.push(c); any = true; }
        }
    }
    if any { out.push(cur); }
    out
}
