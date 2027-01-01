//! One directory for programs and one for libraries: /bin, /sbin and /usr/sbin
//! are /usr/bin, /lib, /lib64 and /usr/lib64 are /usr/lib, as in the
//! distributions the packages come from. FreeTNU before 0.8 had them apart:
//! bootd brings such a system together at its first start.
use crate::prelude::*;
use crate::{collections::BTreeSet, fs, sys};

const MERGED: [(&str, &str); 6] = [("/usr/sbin", "/usr/bin"), ("/sbin", "/usr/bin"), ("/bin", "/usr/bin"), ("/usr/lib64", "/usr/lib"), ("/lib64", "/usr/lib"), ("/lib", "/usr/lib")];

/// Where a file is now that had `path` before.
pub fn place(path: &str) -> String {
    for (from, to) in MERGED { if let Some(r) = path.strip_prefix(from) { if r.is_empty() || r.starts_with('/') { return format!("{}{}", to, r); } } }
    String::from(path)
}
/// Is this system one of those already?
pub fn done() -> bool { MERGED.iter().all(|(d, _)| sys::lstat(d).is_ok_and(|s| s.is_link())) }

/// The path a link in `path` with the text `link` leads to, without looking.
fn target(path: &str, link: &str) -> String {
    let full = if link.starts_with('/') { String::from(link) } else { format!("{}/{}", fs::dirname(path), link) };
    let mut v: Vec<&str> = Vec::new();
    for c in full.split('/') { match c { "" | "." => {} ".." => { v.pop(); } c => v.push(c) } }
    format!("/{}", v.join("/"))
}

/// A package's symbolic link `path` -> `link` at its new place; None: it would
/// lead to itself.
pub fn link(path: &str, link: &str) -> Option<(String, String)> {
    let (at, to) = (place(path), place(&target(path, link)));
    if at == to { return None; }
    // (a relative one is counted from the old place)
    let text = if at == path || link.starts_with('/') { String::from(link) } else { to };
    Some((at, text))
}

struct Merge { owned: BTreeSet<String> }
impl Merge {
    /// Everything of `from` into `to`. What the new system has already is kept;
    /// a file of a package goes before one of the base system.
    fn dir(&self, from: &str, to: &str) {
        let _ = fs::mkdir_p(to, 0o755);
        for e in fs::read_dir(from).unwrap_or_default() {
            if e.name == "." || e.name == ".." { continue; }
            let (src, dst) = (format!("{}/{}", from, e.name), format!("{}/{}", to, e.name));
            let Ok(s) = sys::lstat(&src) else { continue };
            let there = sys::lstat(&dst);
            if s.is_dir() {
                match there { Err(_) => { if sys::rename(&src, &dst) < 0 { self.dir(&src, &dst); sys::rmdir(&src); } } Ok(d) if d.is_dir() => { self.dir(&src, &dst); sys::rmdir(&src); } Ok(_) => { let _ = fs::remove_all(&src); } }
                continue;
            }
            if s.is_link() {
                let Some((at, text)) = sys::readlink(&src).ok().and_then(|l| link(&src, &l)) else { sys::unlink(&src); continue };
                if there.is_err() || self.first(&src, &dst) { self.aside(&dst); sys::symlink(&text, &at); }
                sys::unlink(&src);
                continue;
            }
            // (/usr/bin/ls was a link to /bin/ls)
            let back = there.as_ref().is_ok_and(|d| d.is_link()) && sys::readlink(&dst).is_ok_and(|l| target(&dst, &l) == src);
            if there.is_err() || back { sys::rename(&src, &dst); }
            else if self.first(&src, &dst) { self.aside(&dst); sys::rename(&src, &dst); }
            else { sys::unlink(&src); }
        }
    }
    fn first(&self, src: &str, dst: &str) -> bool { self.owned.contains(src) && !self.owned.contains(dst) }
    fn aside(&self, dst: &str) {
        if sys::lstat(dst).is_err() { return; }
        let kept = format!("{}{}", crate::setup::REPLACED, dst);
        let _ = fs::mkdir_p(&fs::dirname(&kept), 0o755);
        if sys::lstat(&kept).is_ok() || sys::rename(dst, &kept) < 0 { sys::unlink(dst); }
    }
}

/// What the packages had before the first directory moved, until all is done.
const WERE: &str = "/var/tpkg/merging";

/// The version of the running kernel. Most programs are told 100.8.0-freetnu,
/// because some take a number below 2.6 for too old; or None.
pub fn kernel() -> Option<String> {
    let r = fs::read_to_string("/proc/sys/kernel/osrelease").ok()?;
    let r = r.trim();
    if let Some(v) = r.strip_prefix("freetnu-") { return Some(String::from(v)); }
    let (a, b) = r.strip_suffix("-freetnu")?.split_once('.')?;
    Some(format!("{}.{}", a.parse::<u32>().ok()?.checked_sub(100)?, b))
}

/// Bring the directories together. Can stop anywhere and be done again: what
/// belonged to a package is written down first, and the lists of the packages
/// are changed last (until then the old names lead to the same files).
pub fn run() -> bool {
    // (the kernel of 0.7 counts the names of a file wrong when they move: if
    // the update was stopped before the new one was written, it is finished first)
    if !done() && !fs::exists(WERE) && kernel().is_some_and(|k| k.starts_with("0.7.")) { return false; }
    if done() && !fs::exists(WERE) { return false; }
    let db = "/var/tpkg/installed";
    let lists: Vec<(String, String)> = fs::read_dir(db).unwrap_or_default().into_iter().filter(|p| !p.name.starts_with('.')).map(|p| format!("{}/{}/files", db, p.name))
        .filter_map(|p| fs::read_to_string(&p).ok().map(|t| (p, t))).collect();
    let _ = fs::mkdir_p("/var/tpkg", 0o755);
    if !fs::exists(WERE) { let all: String = lists.iter().map(|(_, t)| t.as_str()).collect(); let _ = crate::bootd::put(WERE, all.as_bytes(), 0o644); sys::sync(); }
    let m = Merge { owned: fs::read_to_string(WERE).unwrap_or_default().lines().map(String::from).collect() };
    let mut all = true;
    for (from, to) in MERGED {
        if sys::lstat(from).is_ok_and(|s| s.is_link()) { continue; }
        let kept = format!("{}{}", crate::setup::REPLACED, from);
        if fs::is_dir(&kept) { Merge { owned: BTreeSet::new() }.dir(&kept, &format!("{}{}", crate::setup::REPLACED, to)); sys::rmdir(&kept); }
        m.dir(from, to);
        sys::rmdir(from);
        let text = if from.starts_with("/usr/") { &to[5..] } else { &to[1..] };
        if sys::symlink(text, from) < 0 && !sys::lstat(from).is_ok_and(|s| s.is_link()) { all = false; }
    }
    if all {
        for (p, t) in &lists {
            let mut seen = BTreeSet::new();
            let new: String = t.lines().map(place).filter(|l| seen.insert(l.clone())).map(|l| l + "\n").collect();
            if new != *t { let _ = crate::bootd::put(p, new.as_bytes(), 0o644); }
        }
        crate::setup::repositories();
        sys::sync();
        sys::unlink(WERE);
    }
    sys::sync();
    all
}
