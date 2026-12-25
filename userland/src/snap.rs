//! System snapshots, rollback and backups.
//!
//! A snapshot is a copy of the tracked trees in /.snapshots/<id>/. The ones
//! tpkg and tnu-update take before they change the system are different: they
//! hold the system only, never /home, /root or the data in /var (going back
//! must not lose what people wrote since), and the programs in them are hard
//! links, which take no space: updates put new files in place of the old ones
//! and never write into them. The last KEEP of each kind stay.
use crate::{fs, sys, time};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const SNAP_DIR: &str = "/.snapshots";
pub const TRACKED: [&str; 11] = ["/etc", "/home", "/root", "/apps", "/var", "/usr", "/lib", "/lib64", "/bin", "/sbin", "/System"];

/// Of an automatic snapshot: tree, and is it linked rather than copied
// (/lib holds the drivers, which only work with their kernel; /System is where
// systems made from FreeTNU keep their own programs)
const SYSTEM: [(&str, bool); 9] = [("/etc", false), ("/var/tpkg", false), ("/apps", true), ("/usr", true), ("/lib", true), ("/lib64", true), ("/bin", true), ("/sbin", true), ("/System", true)];
const KEEP: usize = 3;

/// Like `fs::copy_tree`, with hard links in place of copies. Returns the bytes
/// that had to be copied.
fn link_tree(from: &str, to: &str) -> Result<u64, i64> {
    let st = sys::lstat(from)?;
    if st.is_link() { if let Ok(t) = sys::readlink(from) { sys::symlink(&t, to); } return Ok(0); }
    if !st.is_dir() {
        if sys::link(from, to) >= 0 { return Ok(0); }
        fs::copy_file(from, to)?;
        return Ok(st.size);
    }
    fs::mkdir_p(to, st.mode & 0o7777)?;
    sys::chmod(to, st.mode & 0o7777);
    if sys::geteuid() == 0 { sys::chown(to, st.uid, st.gid); }
    let mut n = 0;
    for e in fs::read_dir(from)? { n += link_tree(&fs::join(from, &e.name), &fs::join(to, &e.name))?; }
    Ok(n)
}

#[derive(Clone, Debug)]
pub struct Snapshot { pub id: u32, pub name: String, pub kind: String, pub date: u64, pub desc: String, pub bytes: u64 }

fn tree_size(p: &str) -> u64 {
    let Ok(s) = sys::lstat(p) else { return 0 };
    if !s.is_dir() { return s.size; }
    fs::read_dir(p).map(|es| es.iter().map(|e| tree_size(&fs::join(p, &e.name))).sum()).unwrap_or(0)
}

pub fn list() -> Vec<Snapshot> {
    let mut v: Vec<Snapshot> = Vec::new();
    for e in fs::read_dir(SNAP_DIR).unwrap_or_default() {
        let Ok(id) = e.name.parse::<u32>() else { continue };
        let info = fs::read_to_string(&format!("{}/{}/info", SNAP_DIR, id)).unwrap_or_default();
        let get = |k: &str| info.lines().find_map(|l| l.strip_prefix(k).map(|s| s.trim().to_string())).unwrap_or_default();
        v.push(Snapshot { id, name: get("name="), kind: get("type="), date: get("date=").parse().unwrap_or(0), desc: get("description="), bytes: get("bytes=").parse().unwrap_or(0) });
    }
    v.sort_by_key(|s| s.id);
    v
}

/// Create a snapshot. `progress` is called with each tracked tree.
pub fn create(name: &str, kind: &str, desc: &str, mut progress: impl FnMut(&str)) -> Result<Snapshot, String> {
    if sys::geteuid() != 0 { return Err(String::from("snapshots require root privileges")); }
    let _ = fs::mkdir_p(SNAP_DIR, 0o700);
    let id = list().last().map(|s| s.id + 1).unwrap_or(1);
    let base = format!("{}/{}", SNAP_DIR, id);
    fs::mkdir_p(&base, 0o700).map_err(|e| String::from(sys::strerror(e)))?;
    let mut bytes = 0;
    let trees: Vec<(&str, bool)> = if kind == "manual" { TRACKED.iter().map(|t| (*t, false)).collect() } else { SYSTEM.to_vec() };
    for (t, link) in trees {
        if !fs::exists(t) { continue; }
        progress(t);
        let to = format!("{}{}", base, t);
        let _ = fs::mkdir_p(&fs::dirname(&to), 0o755);
        let r = if link { link_tree(t, &to) } else { fs::copy_tree(t, &to).map(|_| tree_size(t)) };
        match r {
            Ok(n) => bytes += n,
            // half a snapshot is none, and the disk may be full
            Err(e) => { let _ = fs::remove_all(&base); return Err(format!("{}: {}", t, sys::strerror(e))); }
        }
    }
    let date = time::now();
    let info = format!("name={}\ntype={}\ndate={}\ndescription={}\nbytes={}\nbackend=copy\n", name, kind, date, desc, bytes);
    let _ = fs::write(&format!("{}/info", base), info.as_bytes());
    if kind != "manual" {
        let old: Vec<u32> = list().iter().filter(|s| s.kind == kind).map(|s| s.id).collect();
        for i in &old[..old.len().saturating_sub(KEEP)] { let _ = delete(*i); }
    }
    Ok(Snapshot { id, name: name.to_string(), kind: kind.to_string(), date, desc: desc.to_string(), bytes })
}

pub fn delete(id: u32) -> Result<(), String> {
    let p = format!("{}/{}", SNAP_DIR, id);
    if !fs::exists(&p) { return Err(format!("snapshot {} does not exist", id)); }
    fs::remove_all(&p).map_err(|e| String::from(sys::strerror(e)))
}

/// Restore the tracked trees from snapshot `id`.
pub fn rollback(id: u32, mut progress: impl FnMut(&str)) -> Result<(), String> {
    if sys::geteuid() != 0 { return Err(String::from("rollback requires root privileges")); }
    let base = format!("{}/{}", SNAP_DIR, id);
    if !fs::exists(&format!("{}/info", base)) { return Err(format!("snapshot {} does not exist", id)); }
    let trash = format!("{}/.trash-{}", SNAP_DIR, time::now());
    let _ = fs::mkdir_p(&trash, 0o700);
    let auto = !list().iter().any(|s| s.id == id && s.kind == "manual");
    let trees: Vec<(&str, bool)> = if auto && !fs::exists(&format!("{}/home", base)) { SYSTEM.to_vec() } else { TRACKED.iter().map(|t| (*t, false)).collect() };
    // everything is made ready beside the system first: it can fail there (a
    // full disk) without harm, and what follows is over in a moment
    let ready = format!("{}/.ready-{}", SNAP_DIR, time::now());
    let mut swaps: Vec<&str> = Vec::new();
    for (t, link) in trees.iter() {
        // a snapshot of FreeTNU 0.5 or older: its system has the applications
        // in /Applications, and the next update moves them again
        let old = *t == crate::apps::DIR && sys::lstat(&format!("{}{}", base, t)).is_err() && sys::lstat(&format!("{}{}", base, crate::apps::OLD)).is_ok_and(|s| s.is_dir());
        let t = if old { crate::apps::OLD } else { *t };
        let (src, to) = (format!("{}{}", base, t), format!("{}{}", ready, t));
        if sys::lstat(&src).is_err() { continue; }
        progress(t);
        let _ = fs::mkdir_p(&fs::dirname(&to), 0o700);
        if let Err(e) = if *link { link_tree(&src, &to).map(|_| ()) } else { fs::copy_tree(&src, &to) } {
            let _ = fs::remove_all(&ready); let _ = fs::remove_all(&trash);
            return Err(format!("{}: {}", t, sys::strerror(e)));
        }
        swaps.push(t);
    }
    sys::sync();
    if swaps.contains(&crate::apps::OLD) {
        let _ = sys::unlink(crate::apps::OLD);
        sys::rename(crate::apps::DIR, &format!("{}{}", trash, crate::apps::DIR));
    }
    for (i, t) in swaps.iter().enumerate() {
        let (moved, to) = (format!("{}{}", trash, t), format!("{}{}", ready, t));
        let _ = fs::mkdir_p(&fs::dirname(&moved), 0o700);
        let there = sys::lstat(t).is_ok();
        let r = if there { sys::rename(t, &moved) } else { 0 };
        let r = if r < 0 { r } else { let q = sys::rename(&to, t); if q < 0 && there { sys::rename(&moved, t); } q };
        if r < 0 {
            // back to how it was
            for u in swaps[..i].iter().rev() { let _ = fs::remove_all(u); sys::rename(&format!("{}{}", trash, u), u); }
            let _ = fs::remove_all(&ready);
            return Err(format!("{}: {}", t, sys::strerror(r)));
        }
    }
    sys::sync();
    let _ = fs::remove_all(&ready);
    let _ = fs::remove_all(&trash);
    Ok(())
}

/// Write a full backup archive (ustar) of the tracked trees.
pub fn backup(dest: &str) -> Result<u64, String> {
    let mut out = Vec::new();
    fn add(out: &mut Vec<u8>, p: &str) {
        let Ok(s) = sys::lstat(p) else { return };
        let name = p.trim_start_matches('/');
        if s.is_dir() {
            crate::tar::write_entry(out, &format!("{}/", name), s.mode & 0o7777, b'5', &[]);
            for e in fs::read_dir(p).unwrap_or_default() { add(out, &fs::join(p, &e.name)); }
        } else if !s.is_link() {
            crate::tar::write_entry(out, name, s.mode & 0o7777, b'0', &fs::read(p).unwrap_or_default());
        }
    }
    for t in TRACKED.iter() { if !["/bin", "/sbin", "/usr", "/lib", "/lib64", "/System"].contains(t) { add(&mut out, t); } }
    crate::tar::finish(&mut out);
    fs::write(dest, &out).map_err(|e| String::from(sys::strerror(e)))?;
    Ok(out.len() as u64)
}

pub fn restore_backup(src: &str) -> Result<usize, String> {
    let data = fs::read(src).map_err(|e| String::from(sys::strerror(e)))?;
    let entries = crate::tar::read(&data);
    for e in &entries {
        let p = format!("/{}", e.path.trim_start_matches('/'));
        if e.kind == b'5' { let _ = fs::mkdir_p(&p, e.mode); } else { let _ = fs::mkdir_p(&fs::dirname(&p), 0o755); let _ = fs::write_mode(&p, &e.data, e.mode); }
    }
    Ok(entries.len())
}
