//! Profiles, server roles and desktop applications (docs/design/editions-contract.md):
//! the data files in /usr/share/freetnu, the state of this system in
//! /etc/freetnu/profile, and applying a new selection. Used by tnu-setup and
//! sysinstall; tools/build_rootfs.py reads the same files.
//!
//! Order of an application: everything that can fail without consequences comes
//! first (names, conflicts, disk space, network, download and checksum of every
//! package); then packages are unpacked, dependencies first; only then services
//! and settings change. A run that fails leaves a working system, and running it
//! again continues where it stopped.
use crate::collections::{BTreeMap, BTreeSet};
use crate::{bootd, fs, process, sys, util};
use crate::{eprintln, print, println};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

pub const DATA: &str = "/usr/share/freetnu";
pub const STATE: &str = "/etc/freetnu/profile";
pub const QUEUE: &str = "/etc/freetnu/firstboot";
/// what older installers wrote (`mirror`, `src`)
pub const OLD_QUEUE: &str = "/etc/firstboot-fetch";
pub const LIVE: &str = "/etc/freetnu/live";

/// The user of the live system: a distribution made with maketnu names its own
/// in a line `user=NAME` of that file.
pub fn live_user() -> String {
    fs::read_to_string(LIVE).unwrap_or_default().lines().find_map(|l| l.strip_prefix("user=").map(|u| String::from(u.trim()))).filter(|u| !u.is_empty() && !u.contains('/')).unwrap_or_else(|| String::from("liveuser"))
}

/// The name of the system: FreeTNU, or that of a distribution made from it
pub fn system_name() -> String {
    fs::read_to_string("/etc/os-release").unwrap_or_default().lines().find_map(|l| l.strip_prefix("NAME=").map(|n| String::from(n.trim_matches('"')))).filter(|n| !n.is_empty()).unwrap_or_else(|| String::from("FreeTNU"))
}
const SYSCTL: &str = "/etc/sysctl.d/10-profile.conf";
/// packages tnu-setup itself installed, one file per profile, role or application
const RECORDS: &str = "/var/lib/freetnu/setup";
const LOCK: &str = "/run/tnu-setup.lock";
const TPKG_PROGRESS: &str = "/run/tpkg.progress";

// ------------------------------------------------------------ data files

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind { Profile, Role, App }
impl Kind {
    pub fn dir(self) -> &'static str { match self { Kind::Profile => "profiles", Kind::Role => "roles", Kind::App => "apps" } }
    pub fn word(self) -> &'static str { match self { Kind::Profile => "profile", Kind::Role => "role", Kind::App => "app" } }
}

#[derive(Clone, Default, Debug)]
pub struct Item {
    pub id: String,
    pub name: String,
    pub description: String,
    pub packages: Vec<String>,
    pub services: Vec<String>,
    pub ports: Vec<String>,
    /// other roles that cannot run at the same time (both want port 80)
    pub conflicts: Vec<String>,
    pub default: bool,
    /// preinstalled on the edition's ISO
    pub base: bool,
    /// MiB to download, approximate
    pub size: u64,
    pub order: u32,
    /// what to do next, shown after the setup
    pub hint: String,
    pub variant_id: String,
    pub variant: String,
    pub sysctl: Vec<String>,
}

pub fn parse_item(id: &str, text: &str) -> Item {
    let mut it = Item { id: String::from(id), name: String::from(id), order: 100, ..Item::default() };
    let words = |v: &str| -> Vec<String> { v.split_whitespace().map(String::from).collect() };
    for l in text.lines() {
        let l = l.trim();
        if l.is_empty() || l.starts_with('#') { continue; }
        // a comment at the end of a line starts with " #"
        let l = l.find(" #").map(|i| l[..i].trim_end()).unwrap_or(l);
        let Some((k, v)) = l.split_once('=') else { continue };
        let v = v.trim();
        match k.trim() {
            "name" => it.name = String::from(v),
            "description" => it.description = String::from(v),
            // repeatable: long package lists stay readable
            "packages" => it.packages.extend(words(v)),
            "services" => it.services.extend(words(v)),
            "ports" => it.ports.extend(words(v)),
            "conflicts" => it.conflicts.extend(words(v)),
            "default" => it.default = v == "yes",
            "base" => it.base = v == "yes",
            "size" => it.size = v.parse().unwrap_or(0),
            "order" => it.order = v.parse().unwrap_or(100),
            "hint" => it.hint = String::from(v),
            "variant_id" => it.variant_id = String::from(v),
            "variant" => it.variant = String::from(v),
            "sysctl" => it.sysctl.push(String::from(v)),
            _ => {} // newer data files with an older program
        }
    }
    it
}

/// Every profile, role or application, in menu order.
pub fn items(kind: Kind) -> Vec<Item> {
    let dir = format!("{}/{}", DATA, kind.dir());
    let ext = format!(".{}", kind.word());
    let mut v: Vec<Item> = fs::read_dir(&dir).unwrap_or_default().iter()
        .filter_map(|e| Some(parse_item(e.name.strip_suffix(ext.as_str())?, &fs::read_to_string(&fs::join(&dir, &e.name)).ok()?))).collect();
    v.sort_by(|a, b| (a.order, &a.id).cmp(&(b.order, &b.id)));
    v
}

/// The profile meant by `name` (the edition is called kde-desktop too).
pub fn profile_id(name: &str) -> &str { if name == "kde-desktop" { "desktop" } else { name } }

// ------------------------------------------------------------ state of the system

#[derive(Clone, Default, PartialEq, Debug)]
pub struct State {
    pub profile: String,
    pub roles: Vec<String>,
    pub apps: Vec<String>,
    /// preinstalled applications the administrator removed: setting the
    /// desktop up again does not bring them back
    pub removed: Vec<String>,
}

impl State {
    /// `root`: "" for the running system, or a tree such as sysinstall's overlay.
    pub fn read(root: &str) -> Option<State> {
        let t = fs::read_to_string(&format!("{}{}", root, STATE)).ok()?;
        let mut s = State { profile: String::from("minimal"), ..State::default() };
        for (k, v) in t.lines().filter_map(|l| l.trim().split_once('=')) {
            let list = || -> Vec<String> { v.split_whitespace().map(String::from).collect() };
            match k.trim() { "PROFILE" => s.profile = String::from(profile_id(v.trim())), "ROLES" => s.roles = list(), "APPS" => s.apps = list(), "REMOVED" => s.removed = list(), _ => {} }
        }
        Some(s)
    }

    pub fn write(&self, root: &str) -> Result<(), String> {
        let p = format!("{}{}", root, STATE);
        let _ = fs::mkdir_p(&fs::dirname(&p), 0o755);
        let mut t = format!("# written by tnu-setup: change it with `sudo tnu-setup`\nPROFILE={}\nROLES={}\nAPPS={}\n", self.profile, self.roles.join(" "), self.apps.join(" "));
        if !self.removed.is_empty() { t.push_str(&format!("REMOVED={}\n", self.removed.join(" "))); }
        bootd::put(&p, t.as_bytes(), 0o644).map_err(|e| format!("{}: {}", p, sys::strerror(e)))
    }

    /// The recorded state, or what an installation from before tnu-setup looks like.
    pub fn current() -> State {
        if let Some(s) = State::read("") { return s; }
        let pk = Pkgs::load();
        let has = |it: &Item| !it.packages.is_empty() && it.packages.iter().all(|p| pk.installed.contains_key(p));
        let on = |it: &Item| has(it) && it.services.iter().all(|s| bootd::find_unit("", s).map(|u| bootd::is_enabled("", &u)).unwrap_or(false));
        let roles: Vec<String> = items(Kind::Role).iter().filter(|r| !r.services.is_empty() && on(r)).map(|r| r.id.clone()).collect();
        let profile = if pk.installed.contains_key("sddm") { "desktop" } else if !roles.is_empty() { "server" } else { "minimal" };
        let apps = if profile == "desktop" { items(Kind::App).iter().filter(|a| has(a)).map(|a| a.id.clone()).collect() } else { Vec::new() };
        State { profile: String::from(profile), roles, apps, removed: Vec::new() }
    }

    /// The items this state consists of.
    pub fn parts(&self) -> Vec<(Kind, Item)> {
        let mut v: Vec<(Kind, Item)> = items(Kind::Profile).into_iter().filter(|p| p.id == self.profile).map(|p| (Kind::Profile, p)).collect();
        v.extend(items(Kind::Role).into_iter().filter(|r| self.roles.contains(&r.id)).map(|r| (Kind::Role, r)));
        v.extend(items(Kind::App).into_iter().filter(|a| self.apps.contains(&a.id)).map(|a| (Kind::App, a)));
        v
    }
}

/// Work for the first boot of an installed system, as lines of /etc/freetnu/firstboot.
/// The installer calls this on its overlay; tnu-setup firstboot does the work.
pub fn write_queue(root: &str, lines: &[String]) -> Result<(), String> {
    let p = format!("{}{}", root, QUEUE);
    if lines.is_empty() { sys::unlink(&p); return Ok(()); }
    let _ = fs::mkdir_p(&fs::dirname(&p), 0o755);
    bootd::put(&p, (lines.join("\n") + "\n").as_bytes(), 0o644).map_err(|e| format!("{}: {}", p, sys::strerror(e)))
}

pub fn read_queue() -> Vec<String> {
    let mut v: Vec<String> = Vec::new();
    for f in [QUEUE, OLD_QUEUE] {
        for l in fs::read_to_string(f).unwrap_or_default().lines() {
            let l = l.split_whitespace().collect::<Vec<_>>().join(" ");
            if !l.is_empty() && !l.starts_with('#') && !v.contains(&l) { v.push(l); }
        }
    }
    v
}

// ------------------------------------------------------------ packages

pub struct Pkg { pub depends: Vec<String>, pub version: String, pub size: u64, pub disk: u64, pub repo: String }
/// tpkg's lists: what the repositories offer and what is installed.
pub struct Pkgs { pub avail: BTreeMap<String, Pkg>, pub installed: BTreeMap<String, Vec<String>>, files: Vec<String> }

fn dep_names(v: &str) -> Vec<String> { v.split(',').filter_map(|d| d.split_whitespace().next()).map(String::from).collect() }

impl Pkgs {
    pub fn load() -> Pkgs {
        // repositories read from this machine need no network
        let (mut files, mut repos) = (Vec::new(), Vec::new());
        let mut text = fs::read_to_string("/etc/tpkg/sources.list").unwrap_or_default();
        for e in fs::read_dir("/etc/tpkg/sources.list.d").unwrap_or_default() {
            if e.name.ends_with(".list") { text.push('\n'); text.push_str(&fs::read_to_string(&format!("/etc/tpkg/sources.list.d/{}", e.name)).unwrap_or_default()); }
        }
        for l in text.lines() {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() < 3 || f[0] != "repo" { continue; }
            repos.push(String::from(f[1]));
            if f[2].starts_with("file://") { files.push(String::from(f[1])); }
        }
        let mut avail: BTreeMap<String, Pkg> = BTreeMap::new();
        for e in fs::read_dir("/var/tpkg/lists").unwrap_or_default() {
            let Some(repo) = e.name.strip_suffix(".Packages").filter(|r| repos.iter().any(|x| x == r)) else { continue };
            for block in fs::read_to_string(&format!("/var/tpkg/lists/{}", e.name)).unwrap_or_default().split("\n\n") {
                let mut name = "";
                let mut p = Pkg { depends: Vec::new(), version: String::new(), size: 0, disk: 0, repo: String::from(repo) };
                for (k, v) in block.lines().filter_map(|l| l.split_once(": ")) {
                    match k { "Package" => name = v.trim(), "Version" => p.version = String::from(v.trim()), "Depends" => p.depends = dep_names(v),
                        "Size" => p.size = v.trim().parse().unwrap_or(0), "Installed-Size" => p.disk = v.trim().parse::<u64>().unwrap_or(0) << 10, _ => {} }
                }
                // the newest version wins, as in tpkg
                if name.is_empty() || avail.get(name).map(|o| util::vercmp(&o.version, &p.version) != core::cmp::Ordering::Less).unwrap_or(false) { continue; }
                avail.insert(String::from(name), p);
            }
        }
        let mut installed = BTreeMap::new();
        for e in fs::read_dir("/var/tpkg/installed").unwrap_or_default() {
            let Ok(m) = fs::read_to_string(&format!("/var/tpkg/installed/{}/manifest", e.name)) else { continue };
            let deps = m.lines().find_map(|l| l.strip_prefix("Depends:")).map(dep_names).unwrap_or_default();
            installed.insert(e.name, deps);
        }
        Pkgs { avail, installed, files }
    }

    pub fn has_all(&self, names: &[String]) -> bool { names.iter().all(|n| self.installed.contains_key(n)) }

    /// `names` and their dependencies that are not installed yet; or the
    /// first name no repository has.
    pub fn missing(&self, names: &[String]) -> Result<Vec<String>, String> {
        let mut out: BTreeSet<String> = BTreeSet::new();
        let mut todo: Vec<String> = names.to_vec();
        while let Some(n) = todo.pop() {
            if self.installed.contains_key(&n) || out.contains(&n) { continue; }
            let p = self.avail.get(&n).ok_or_else(|| n.clone())?;
            todo.extend(p.depends.iter().cloned());
            out.insert(n);
        }
        Ok(out.into_iter().collect())
    }

    /// Installed packages that `names` need, themselves included.
    fn needs(&self, names: &[String]) -> BTreeSet<String> {
        let mut out = BTreeSet::new();
        let mut todo: Vec<String> = names.to_vec();
        while let Some(n) = todo.pop() {
            let Some(d) = self.installed.get(&n) else { continue };
            if out.insert(n) { todo.extend(d.iter().cloned()); }
        }
        out
    }

    /// Which packages go away with `gone`, while `keep` stays complete.
    /// Never removed: what an installed package outside the set depends on, and
    /// packages that replaced a file of the base system (dash's /bin/sh):
    /// removing those would leave a hole.
    fn removable(&self, gone: &[(Kind, Item)], keep: &[(Kind, Item)]) -> Vec<String> {
        let mut cand: BTreeSet<String> = BTreeSet::new();
        for (k, it) in gone {
            match fs::read_to_string(&record(*k, &it.id)) {
                Ok(t) => { cand.extend(t.lines().map(String::from)); }
                Err(_) => cand.extend(self.needs(&it.packages)), // came with the ISO
            }
        }
        let mut kept: Vec<String> = keep.iter().flat_map(|(_, i)| i.packages.iter().cloned()).collect();
        for p in items(Kind::Profile).into_iter().filter(|p| p.id == "minimal") { kept.extend(p.packages); }
        let kept = self.needs(&kept);
        let base: BTreeSet<String> = fs::read_to_string(&format!("{}/base-files", DATA)).unwrap_or_default().lines().map(String::from).collect();
        cand.retain(|n| self.installed.contains_key(n) && !kept.contains(n)
            && !fs::read_to_string(&format!("/var/tpkg/installed/{}/files", n)).unwrap_or_default().lines().any(|f| base.contains(f) && sys::lstat(&format!("{}{}", REPLACED, f)).is_err()));
        loop {
            let used: Vec<String> = cand.iter().filter(|c| self.installed.iter().any(|(n, d)| !cand.contains(n) && d.contains(c))).cloned().collect();
            if used.is_empty() { break; }
            for u in used { cand.remove(&u); }
        }
        cand.into_iter().collect()
    }
}

fn record(k: Kind, id: &str) -> String { format!("{}/{}-{}", RECORDS, k.word(), id) }

// ------------------------------------------------------------ applying a selection

/// Why a selection could not be applied.
pub enum Fail {
    /// worth trying again as it is (network)
    Later(String),
    No(String),
    /// the user answered no
    Cancelled,
}
impl Fail { pub fn text(&self) -> String { match self { Fail::Later(s) | Fail::No(s) => s.clone(), Fail::Cancelled => String::from("cancelled, nothing was changed") } } }

#[derive(Clone, Copy, Default)]
pub struct Opts<'a> {
    pub yes: bool,
    /// remove the packages of what is dropped (profiles and roles; applications always)
    pub purge: bool,
    /// applications asked for by name: they must exist. Others (preinstalled
    /// ones a repository does not carry yet) are left out with a message
    pub wanted: &'a [String],
    /// called with a short text while packages are fetched and unpacked
    pub progress: Option<&'a dyn Fn(&str)>,
    /// tpkg's own output goes to this file instead of the terminal
    pub log: Option<&'a str>,
}

/// The new state and what it takes to get there.
struct Plan { names: Vec<String>, missing: Vec<String>, download: u64, disk: u64, remote: bool, start: Vec<String>, stop: Vec<String>, open: Vec<String>, close: Vec<String>, remove: Vec<String> }

struct Lock;
impl Lock {
    fn take() -> Result<Lock, String> {
        for _ in 0..2 {
            let fd = sys::open(LOCK, sys::O_WRONLY | sys::O_CREAT | sys::O_EXCL, 0o644);
            if fd >= 0 { crate::io::write_all(fd as i32, format!("{}\n", sys::getpid()).as_bytes()); sys::close(fd as i32); return Ok(Lock); }
            let pid = fs::read_to_string(LOCK).unwrap_or_default().trim().parse::<i32>().unwrap_or(0);
            if pid > 0 && fs::exists(&format!("/proc/{}", pid)) { return Err(format!("another setup is running (pid {}); its log may be /var/log/firstboot.log", pid)); }
            sys::unlink(LOCK); // left by a run that was killed
        }
        Err(format!("{}: cannot create the lock file", LOCK))
    }
}
impl Drop for Lock { fn drop(&mut self) { sys::unlink(LOCK); } }

/// An interface that is up and has an address, loopback and link-local aside.
pub fn has_network() -> bool {
    crate::net::interfaces().iter().any(|n| crate::net::ifinfo(n).filter(|i| i.flags & 1 != 0).and_then(|i| i.addr).is_some_and(|a| a != [0; 4] && a[0] != 127 && !(a[0] == 169 && a[1] == 254)))
        || fs::read_to_string("/proc/net/if_inet6").unwrap_or_default().lines().any(|l| (l.starts_with('2') || l.starts_with('3') || l.starts_with("fd"))
            && l.split_whitespace().last().and_then(crate::net::ifinfo).is_some_and(|i| i.flags & 1 != 0))
}

fn uniq(v: impl Iterator<Item = String>) -> Vec<String> { let mut o: Vec<String> = Vec::new(); for x in v { if !o.contains(&x) { o.push(x); } } o }

/// Roles that cannot be on together, unknown names.
pub fn check(new: &State) -> Result<(), String> {
    let known = |k: Kind, ids: &[String]| -> Result<(), String> {
        let all = items(k);
        match ids.iter().find(|id| !all.iter().any(|i| i.id == **id)) { Some(id) => Err(format!("there is no {} '{}' (see: tnu-setup list {})", k.word(), id, k.dir())), None => Ok(()) }
    };
    known(Kind::Profile, core::slice::from_ref(&new.profile))?;
    known(Kind::Role, &new.roles)?;
    known(Kind::App, &new.apps)?;
    let roles: Vec<Item> = items(Kind::Role).into_iter().filter(|r| new.roles.contains(&r.id)).collect();
    for r in &roles {
        if let Some(o) = roles.iter().find(|o| r.conflicts.contains(&o.id)) { return Err(format!("the roles '{}' and '{}' cannot be used together: both answer on the same port", r.id, o.id)); }
    }
    Ok(())
}

fn plan(cur: &State, new: &State, pk: &Pkgs, purge: bool) -> Result<Plan, String> {
    let (old, want) = (cur.parts(), new.parts());
    let names = uniq(want.iter().flat_map(|(_, i)| i.packages.iter().cloned()).filter(|p| !pk.installed.contains_key(p)));
    let missing = pk.missing(&names).map_err(|n| format!("no repository has the package {}", n))?;
    let sum = |f: &dyn Fn(&Pkg) -> u64| missing.iter().filter_map(|n| pk.avail.get(n)).map(f).sum::<u64>();
    let services = |v: &[(Kind, Item)]| uniq(v.iter().flat_map(|(_, i)| i.services.iter().cloned()));
    let ports = |v: &[(Kind, Item)]| uniq(v.iter().flat_map(|(_, i)| i.ports.iter().cloned()));
    let start = services(&want);
    let open = ports(&want);
    // the reverse order: the display manager goes before the buses it uses
    let stop: Vec<String> = services(&old).into_iter().rev().filter(|s| !start.contains(s)).collect();
    let gone: Vec<(Kind, Item)> = old.into_iter().filter(|(k, i)| !want.iter().any(|(wk, w)| wk == k && w.id == i.id)).collect();
    let close = ports(&gone).into_iter().filter(|p| !open.contains(p)).collect();
    let mut drop: Vec<(Kind, Item)> = gone.into_iter().filter(|(k, _)| purge || *k == Kind::App).collect();
    if purge {
        // and what was switched off earlier without --purge
        for k in [Kind::Profile, Kind::Role] {
            for i in items(k) {
                if fs::exists(&record(k, &i.id)) && !want.iter().chain(&drop).any(|(wk, w)| *wk == k && w.id == i.id) { drop.push((k, i)); }
            }
        }
    }
    let remove = if drop.is_empty() { Vec::new() } else { pk.removable(&drop, &want) };
    Ok(Plan { download: sum(&|p| p.size), disk: sum(&|p| p.disk), remote: missing.iter().any(|n| pk.avail.get(n).map(|p| !pk.files.contains(&p.repo)).unwrap_or(false)),
        names, missing, start, stop, open, close, remove })
}

/// tpkg, with its progress file turned into short texts.
fn tpkg(args: &[&str], names: &[String], o: &Opts) -> i32 {
    let mut argv = vec!["tpkg"];
    argv.extend_from_slice(args);
    argv.extend(names.iter().map(|s| s.as_str()));
    let Some(say) = o.progress else { return process::run(&argv) };
    let Some(bin) = process::find_in_path("tpkg") else { return 127 };
    let mut env = crate::env::vars();
    env.push(format!("TPKG_PROGRESS={}", TPKG_PROGRESS));
    let Ok(pid) = (match o.log { Some(l) => process::spawn_logged(&bin, &argv, &env, l, true), None => process::spawn(&bin, &argv, &env) }) else { return 126 };
    let mut last = String::new();
    let mut st = 0;
    loop {
        let r = sys::wait4(pid, &mut st, process::WNOHANG);
        if r != 0 { break; }
        if let Ok(t) = fs::read_to_string(TPKG_PROGRESS) { let t = t.trim().to_string(); if !t.is_empty() && t != last { say(&t); last = t; } }
        sys::sleep_ms(500);
    }
    sys::unlink(TPKG_PROGRESS);
    process::exit_code(st)
}

/// One package by name (`pkg NAME` of the first boot).
pub fn package(name: &str, o: &Opts) -> Result<(), Fail> {
    let names = [String::from(name)];
    let stale = tpkg(&["update"], &[], o) != 0;
    if let Err(n) = Pkgs::load().missing(&names) {
        let e = format!("no repository has the package {}", n);
        return Err(if stale { Fail::Later(e) } else { Fail::No(e) });
    }
    if tpkg(&["install", "-y", "-q", "--download-only"], &names, o) != 0 { return Err(Fail::Later(format!("downloading {} failed", name))); }
    if tpkg(&["install", "-y", "-q"], &names, o) != 0 { return Err(Fail::No(format!("installing {} failed", name))); }
    Ok(())
}

/// Refresh tpkg's package lists.
pub fn update(o: &Opts) -> bool { tpkg(&["update"], &[], o) == 0 }

/// Get and unpack the packages of `new` without changing services or settings:
/// the installer completes its live system before it copies it. Later: nothing
/// was unpacked; No: some packages may be.
pub fn unpack(new: &State, extra: &[String], pk: &Pkgs, o: &Opts) -> Result<(), Fail> {
    let _lock = Lock::take().map_err(Fail::Later)?;
    let names = uniq(new.parts().iter().flat_map(|(_, i)| i.packages.iter().cloned()).chain(extra.iter().cloned()).filter(|p| !pk.installed.contains_key(p)));
    if names.is_empty() { return Ok(()); }
    if tpkg(&["install", "-y", "-q", "--download-only"], &names, o) != 0 { return Err(Fail::Later(String::from("the download failed"))); }
    records(new, pk);
    if tpkg(&["install", "-y", "-q"], &names, o) != 0 { return Err(Fail::No(String::from("installing the packages failed"))); }
    Ok(())
}

/// Which packages come with which part, for a later --purge.
fn records(new: &State, pk: &Pkgs) {
    let _ = fs::mkdir_p(RECORDS, 0o755);
    for (k, it) in new.parts() {
        let Ok(m) = pk.missing(&it.packages) else { continue };
        if m.is_empty() { continue; }
        let f = record(k, &it.id);
        let had = fs::read_to_string(&f).unwrap_or_default();
        let v = uniq(had.lines().map(String::from).chain(m));
        let _ = fs::write(&f, (v.join("\n") + "\n").as_bytes());
    }
}

fn free_bytes() -> u64 { sys::statfs("/var/tpkg").map(|(bs, _, free)| bs * free).unwrap_or(u64::MAX) }

fn list_or<'a>(v: &'a [String], none: &'a str) -> String { if v.is_empty() { String::from(none) } else { v.join(" ") } }

/// Bring the system from its current state to `new`. Ok carries the warnings:
/// things that did not work but do not undo the rest (a service that fails to start).
pub fn apply(new: &State, o: &Opts) -> Result<Vec<String>, Fail> {
    if sys::geteuid() != 0 { return Err(Fail::No(String::from("this needs root (try: sudo tnu-setup ...)"))); }
    check(new).map_err(Fail::No)?;
    let _lock = Lock::take().map_err(Fail::Later)?;
    let cur = State::current();
    let mut new = new.clone();
    let mut pk = Pkgs::load();
    let all: Vec<String> = new.parts().iter().flat_map(|(_, i)| i.packages.iter().cloned()).collect();
    let mut stale = false; // the lists could not be refreshed
    if !pk.has_all(&all) {
        println!("Reading the package lists...");
        stale = tpkg(&["update"], &[], o) != 0;
        pk = Pkgs::load();
    }
    let mut warnings = Vec::new();
    // applications nobody asked for by name may be missing from the repository
    for a in items(Kind::App) {
        if !new.apps.contains(&a.id) || o.wanted.contains(&a.id) { continue; }
        if let Err(p) = pk.missing(&a.packages) {
            println!("Left out: {} (no repository has the package {})", a.name, p);
            new.apps.retain(|x| *x != a.id);
        }
    }
    let p = match plan(&cur, &new, &pk, o.purge) {
        Ok(p) => p,
        Err(e) if stale => return Err(Fail::Later(if has_network() { format!("{}, and the package lists could not be updated", e) } else { format!("{}, and there is no network to update the lists (try: dhclient, or wifi menu)", e) })),
        Err(e) => return Err(Fail::No(e)),
    };

    // ---- the plan, in words
    println!("\n\x1b[1mProfile\x1b[0m       {}{}", new.profile, if cur.profile != new.profile { format!(" (now: {})", cur.profile) } else { String::new() });
    println!("\x1b[1mRoles\x1b[0m         {}", list_or(&new.roles, "none"));
    if !new.apps.is_empty() { println!("\x1b[1mApplications\x1b[0m  {}", new.apps.join(" ")); }
    if !p.missing.is_empty() { println!("\x1b[1mInstall\x1b[0m       {} packages, {} to download, {} on disk", p.missing.len(), util::human_size(p.download), util::human_size(p.disk)); }
    if !p.remove.is_empty() { println!("\x1b[1mRemove\x1b[0m        {}", p.remove.join(" ")); }
    let running = |s: &String| bootd::state(s).map(|(st, _)| st == "running").unwrap_or(false);
    let fresh: Vec<String> = p.start.iter().filter(|s| !running(s)).cloned().collect();
    if !fresh.is_empty() { println!("\x1b[1mStart\x1b[0m         {}", fresh.join(" ")); }
    if !p.stop.is_empty() { println!("\x1b[1mStop\x1b[0m          {}", p.stop.join(" ")); }
    if !p.open.is_empty() { println!("\x1b[1mPorts\x1b[0m         {}", p.open.join(" ")); }
    if fs::exists(LIVE) { println!("\x1b[33mThis is the live system: the changes are kept in memory and lost at power-off.\x1b[0m"); }
    if p.stop.iter().any(|s| s == "sshd") && crate::env::var("SSH_CONNECTION").is_some() { println!("\x1b[1;31mYou are connected over SSH: after this, new connections are refused.\x1b[0m"); }

    // ---- can it work?
    if !p.missing.is_empty() {
        if p.remote && !has_network() { return Err(Fail::Later(String::from("no network connection, nothing was changed (try: dhclient, or wifi menu)"))); }
        // downloads and unpacked files are on the disk at the same time
        let (need, free) = (p.download + p.disk + (64 << 20), free_bytes());
        if need > free { return Err(Fail::No(format!("not enough free space: {} needed, {} free; nothing was changed", util::human_size(need), util::human_size(free)))); }
    }
    if !o.yes {
        print!("\nContinue? [Y/n] "); crate::io::flush();
        let a = crate::io::read_line_stdin().map(|l| l.trim().to_lowercase());
        // no terminal to answer: do not guess
        if !matches!(a.as_deref(), Some("" | "y" | "yes" | "s" | "si")) { return Err(Fail::Cancelled); }
    }

    // ---- packages: all of them are here and verified before the first is unpacked
    if !p.missing.is_empty() {
        println!("\nDownloading {} packages...", p.missing.len());
        if tpkg(&["install", "-y", "-q", "--download-only"], &p.names, o) != 0 {
            return Err(Fail::Later(String::from("the download failed, nothing was changed; run the same command again to continue (packages already downloaded are kept)")));
        }
        records(&new, &pk);
        println!("\nInstalling...");
        if tpkg(&["install", "-y", "-q"], &p.names, o) != 0 {
            return Err(Fail::No(String::from("installing the packages failed (see above); the services were not changed. Run the same command again to continue")));
        }
    }

    // ---- settings and services
    if let Some(say) = o.progress { say("configuring"); }
    new.write("").map_err(Fail::No)?;
    let parts = new.parts();
    if let Some((_, prof)) = parts.first().filter(|(k, _)| *k == Kind::Profile) {
        sysctl(prof, &mut warnings);
        set_variant("", prof);
    }
    for (k, it) in &cur.parts() { if !parts.iter().any(|(pk, p)| pk == k && p.id == it.id) { script(*k, it, "remove", &mut warnings); } }
    // a service whose data could not be prepared is not started
    let mut unready: Vec<String> = Vec::new();
    for (k, it) in &parts { if !script(*k, it, "add", &mut warnings) { unready.extend(it.services.iter().cloned()); } }
    for port in &p.close { firewall(false, port, &mut warnings); }
    for port in &p.open { firewall(true, port, &mut warnings); }
    if !p.stop.is_empty() || !p.start.is_empty() { println!(); }
    // enable state first: should the session die with its display manager,
    // the next boot is right anyway
    for (list, on) in [(&p.stop, false), (&p.start, true)] {
        for s in list {
            if bootd::find_unit("", s).is_none() { if on { warnings.push(format!("the service {} is not installed", s)); } continue; }
            if let Err((_, e)) = bootd::request(&format!("{} {}", if on { "enable" } else { "disable" }, s)) { warnings.push(format!("{}: {}", s, e)); }
        }
    }
    // The services of a role stop first, the next one may want their port; those
    // of the profile last: this may run in a session of the display manager.
    let last: Vec<String> = cur.parts().into_iter().filter(|(k, _)| *k == Kind::Profile).flat_map(|(_, i)| i.services).collect();
    let stop = |late: bool, warnings: &mut Vec<String>| for s in p.stop.iter().filter(|s| last.contains(s) == late && bootd::find_unit("", s).is_some()) {
        print!("Stopping {}... ", s); crate::io::flush();
        match bootd::request(&format!("stop {}", s)) { Ok(_) => println!("\x1b[32mok\x1b[0m"), Err((_, e)) => { println!("\x1b[31mfailed\x1b[0m"); warnings.push(e); } }
    };
    stop(false, &mut warnings);
    let mut started: Vec<String> = Vec::new();
    for s in p.start.iter().filter(|s| bootd::find_unit("", s).is_some()) {
        if running(s) || unready.contains(s) { continue; }
        print!("Starting {}... ", s); crate::io::flush();
        match bootd::request(&format!("start {}", s)) { Ok(_) => { started.push(s.clone()); println!("\x1b[32mok\x1b[0m") }, Err((_, e)) => { println!("\x1b[31mfailed\x1b[0m"); warnings.push(e); } }
    }
    // "started" only says that the program runs: one that gives up over its
    // settings or its data does so within a few seconds
    let fresh: Vec<&String> = p.start.iter().filter(|s| started.contains(*s)).collect();
    if !fresh.is_empty() {
        sys::sleep_ms(4000);
        for s in fresh { if !running(s) && !bootd::state(s).is_some_and(|(st, c)| st == "exited" && c == 0) { warnings.push(format!("{} started and stopped again; see: bootctl logs {}", s, s)); } }
    }
    stop(true, &mut warnings);
    if !p.remove.is_empty() {
        if tpkg(&["remove", "-y"], &p.remove, o) != 0 { warnings.push(String::from("some packages could not be removed (see above)")); }
        for (k, it) in cur.parts().into_iter().filter(|(k, _)| o.purge || *k == Kind::App) {
            if !parts.iter().any(|(pk, p)| *pk == k && p.id == it.id) { sys::unlink(&record(k, &it.id)); }
        }
        if o.purge {
            for k in [Kind::Profile, Kind::Role] { for i in items(k) { if !parts.iter().any(|(pk, p)| *pk == k && p.id == i.id) { sys::unlink(&record(k, &i.id)); } } }
        }
    }
    sys::sync();
    // what the administrator does next, for what is new
    let hints: Vec<&Item> = parts.iter().filter(|(k, i)| !i.hint.is_empty() && !cur.parts().iter().any(|(ck, c)| ck == k && c.id == i.id)).map(|(_, i)| i).collect();
    if !hints.is_empty() { println!(); for h in hints { println!("\x1b[1m{}\x1b[0m: {}", h.name, h.hint); } }
    Ok(warnings)
}

/// Kernel settings of the profile for the next boots.
pub fn write_sysctl(root: &str, p: &Item) -> Result<(), String> {
    let f = format!("{}{}", root, SYSCTL);
    if p.sysctl.is_empty() { sys::unlink(&f); return Ok(()); }
    let _ = fs::mkdir_p(&fs::dirname(&f), 0o755);
    let t = format!("# profile {}: written by tnu-setup, replaced when the profile changes\n# (your own settings: /etc/sysctl.conf or another file in this directory)\n{}\n", p.id, p.sysctl.join("\n"));
    bootd::put(&f, t.as_bytes(), 0o644).map_err(|e| format!("{}: {}", f, sys::strerror(e)))
}

/// Kernel settings of the profile: the file for the next boots, and at once
/// where this kernel has them.
fn sysctl(p: &Item, warnings: &mut Vec<String>) {
    if let Err(e) = write_sysctl("", p) { warnings.push(e); return; }
    for (k, v) in p.sysctl.iter().filter_map(|l| l.split_once('=')) {
        let path = format!("/proc/sys/{}", k.trim().replace('.', "/"));
        // a setting this kernel does not know is not an error: the file is for newer ones too
        if !fs::exists(&path) { continue; }
        let fd = sys::open(&path, sys::O_WRONLY, 0);
        let r = if fd < 0 { fd } else { let r = sys::write(fd as i32, v.trim().as_bytes()); sys::close(fd as i32); r };
        if r < 0 { warnings.push(format!("{}: {}", path, sys::strerror(r))); }
    }
}

/// os-release says which edition this is (fastfetch, support requests).
pub fn set_variant(root: &str, p: &Item) {
    if p.variant_id.is_empty() { return; }
    let f = format!("{}/etc/os-release", root);
    let Ok(t) = fs::read_to_string(&f) else { return };
    let mut n: String = t.lines().filter(|l| !l.starts_with("VARIANT=") && !l.starts_with("VARIANT_ID=")).map(|l| format!("{}\n", l)).collect();
    n.push_str(&format!("VARIANT=\"{}\"\nVARIANT_ID={}\n", p.variant, p.variant_id));
    if n != t { let _ = bootd::put(&f, n.as_bytes(), 0o644); }
}

/// ROLES/NAME.setup: configuration a package does not bring (safe to run again).
fn script(k: Kind, it: &Item, verb: &str, warnings: &mut Vec<String>) -> bool {
    let f = format!("{}/{}/{}.setup", DATA, k.dir(), it.id);
    if !fs::exists(&f) { return true; }
    let c = process::run(&["/bin/tsh", &f, verb]);
    if c != 0 { warnings.push(format!("configuring {} failed (exit {})", it.name, c)); }
    c == 0
}

/// Open or close a port with tnufw; without it there is no filter to open.
fn firewall(open: bool, port: &str, warnings: &mut Vec<String>) {
    if process::find_in_path("tnufw").is_none() { return; }
    // "80/tcp" is the rule `allow in tcp 80`
    let (n, proto) = port.split_once('/').unwrap_or((port, "tcp"));
    let rule = format!("allow in {} {}", proto, n);
    let has = fs::read_to_string("/etc/tnufw.conf").unwrap_or_default().lines().any(|l| l.split_whitespace().collect::<Vec<_>>().join(" ") == rule);
    if has == open { return; }
    let c = if open { process::run(&["tnufw", "allow", port]) } else { process::run(&["tnufw", "delete", "allow", port]) };
    if c != 0 { warnings.push(format!("the firewall did not {} port {} (tnufw exit {})", if open { "open" } else { "close" }, port, c)); }
}

/// Print the warnings; the exit status of a command that got this far.
pub fn report(warnings: &[String]) -> i32 {
    for w in warnings { eprintln!("\x1b[1;33mwarning:\x1b[0m {}", w); }
    if warnings.is_empty() { println!("\n\x1b[1;32mDone.\x1b[0m"); 0 } else { println!("\nDone, with {} warning(s).", warnings.len()); 1 }
}

/// What /etc held as shipped: `sha256  path` per file (tools/build_rootfs.py)
/// There when the accounts of an older version have got the groups of the sound card and the camera.
pub const DEVICE_GROUPS_DONE: &str = "/var/lib/freetnu/device-groups";
pub const ETC_SUMS: &str = "/usr/share/freetnu/etc.sums";

/// Files of /etc that an installed system has in another form than the live
/// one: sysinstall writes them, and an update must bring them in the same form.
/// Files of the base system that packages have replaced (tpkg).
pub const REPLACED: &str = "/var/tpkg/base";

pub const INSTALLED_FORMS: [&str; 5] = ["etc/issue", "etc/motd", "etc/os-release", "etc/bootd/tmpfiles.conf", "etc/tpkg/sources.list"];

/// The form on an installed system of the live system's file `path` (no leading /).
pub fn installed_form(path: &str, live: &str) -> Option<String> {
    let keep = |f: &dyn Fn(&str) -> bool| -> String { live.lines().filter(|l| f(l)).map(|l| format!("{}\n", l)).collect() };
    Some(match path {
        "etc/issue" => format!("\x1b[1;36m{}\x1b[0m \\r — \\s \\m (\\l)\n\n", system_name()),
        "etc/motd" => keep(&|l| !l.contains("sysinstall")).replace(" — live system", "").replace(" - live system", ""),
        "etc/os-release" => keep(&|l| l != "BUILD_ID=live"),
        "etc/bootd/tmpfiles.conf" => { let home = format!("/home/{}", live_user()); keep(&|l| !l.split_whitespace().any(|w| w == home)) }
        "etc/tpkg/sources.list" => live.lines().map(|l| if l.contains("live medium") { "# Local repository: a mirror made with 'tpkg mirror' (offline installs).\n".into() } else { format!("{}\n", l) }).collect(),
        _ => return None,
    })
}

/// The packages of 0.8 are in another part of the same repository (glibc, where
/// those for 0.7 are in "stable"). An update leaves the list of repositories
/// alone, which may have others in it: only this word is exchanged, when bootd
/// has brought the directories together and the new packages can be used.
pub fn repositories() {
    let dir = "/etc/tpkg/sources.list.d";
    let mut all = vec![String::from("/etc/tpkg/sources.list")];
    for e in fs::read_dir(dir).unwrap_or_default() { if e.name.ends_with(".list") { all.push(fs::join(dir, &e.name)); } }
    for p in all {
        let Ok(old) = fs::read_to_string(&p) else { continue };
        let new: String = old.lines().map(|l| format!("{}\n", repository(l).unwrap_or_else(|| l.to_string()))).collect();
        if new.trim_end() != old.trim_end() { let _ = crate::bootd::put(&p, new.as_bytes(), 0o644); }
    }
}

/// A line of the list of repositories that names ours as it was before 0.8:
/// what it is now.
pub fn repository(l: &str) -> Option<String> {
    let f: Vec<&str> = l.split_whitespace().collect();
    if f.len() < 3 || f[0] != "repo" || f[2].trim_end_matches('/') != "https://github.com/tnuproject/universev2" { return None; }
    let rest = match f.get(3) { Some(&"stable") => &f[4..], Some(s) if !s.starts_with('[') => return None, _ => &f[3..] };
    Some(format!("repo {} {} glibc{}{}", f[1], f[2], if rest.is_empty() { "" } else { " " }, rest.join(" ")))
}

/// The list of shipped files (etc.sums) with the installed forms' checksums.
pub fn installed_sums(sums: &str, live: impl Fn(&str) -> Option<String>) -> String {
    sums.lines().map(|l| match l.split_once("  ") {
        Some((_, p)) if INSTALLED_FORMS.contains(&p) => match live(p).and_then(|t| installed_form(p, &t)) {
            Some(t) => format!("{}  {}\n", crate::sha256::hex(t.as_bytes()), p),
            None => format!("{}\n", l),
        },
        _ => format!("{}\n", l),
    }).collect()
}
