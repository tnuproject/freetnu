//! System snapshots, rollback and backups.
//!
//! On an installed system these map onto TNUFS copy-on-write subvolume
//! snapshots. On the live RAM filesystem they are emulated by copying the
//! tracked trees into /.snapshots/<id>/ (same interface, same metadata).
use crate::{fs, sys, time};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;

pub const SNAP_DIR: &str = "/.snapshots";
pub const TRACKED: [&str; 8] = ["/etc", "/home", "/root", "/Applications", "/var", "/usr", "/bin", "/sbin"];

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
    for t in TRACKED.iter() {
        if !fs::exists(t) { continue; }
        progress(t);
        fs::copy_tree(t, &format!("{}{}", base, t)).map_err(|e| format!("{}: {}", t, sys::strerror(e)))?;
        bytes += tree_size(t);
    }
    let date = time::now();
    let info = format!("name={}\ntype={}\ndate={}\ndescription={}\nbytes={}\nbackend=ramfs-copy\n", name, kind, date, desc, bytes);
    let _ = fs::write(&format!("{}/info", base), info.as_bytes());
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
    for t in TRACKED.iter() {
        let src = format!("{}{}", base, t);
        if !fs::exists(&src) { continue; }
        progress(t);
        let moved = format!("{}{}", trash, t);
        if fs::exists(t) { let r = sys::rename(t, &moved); if r < 0 { return Err(format!("{}: {}", t, sys::strerror(r))); } }
        if let Err(e) = fs::copy_tree(&src, t) {
            // put the old tree back if the restore failed
            let _ = fs::remove_all(t);
            sys::rename(&moved, t);
            return Err(format!("{}: {}", t, sys::strerror(e)));
        }
    }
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
    for t in TRACKED.iter() { if *t != "/bin" && *t != "/sbin" && *t != "/usr" { add(&mut out, t); } }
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
