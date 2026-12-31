//! Files by a handle instead of a name: name_to_handle_at, open_by_handle_at,
//! and the records of fanotify.
use super::file;
use super::mount;
use super::vfs::Node;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use spin::Mutex;

/// Those a handle was given out of, where they were then, and on which device
/// (0: not known).
static KNOWN: Mutex<BTreeMap<u64, (Weak<Node>, String, u64)>> = Mutex::new(BTreeMap::new());

/// The type and the bytes: the number of the file (that of the kernel, which
/// no other file ever gets), and for a cgroup the one that user space knows.
pub fn of(n: &Arc<Node>) -> (i32, Vec<u8>) { name(n, "", 0) }
fn name(n: &Arc<Node>, path: &str, dev: u64) -> (i32, Vec<u8>) {
    let id = if crate::cgroup::holds(n) { n.number(&n.inner.lock()) } else { n.ino };
    let mut k = KNOWN.lock();
    if k.len() > 4096 { k.retain(|_, x| x.0.strong_count() > 0); }
    let e = k.entry(id).or_insert_with(|| (Arc::downgrade(n), String::new(), 0));
    if !path.is_empty() { e.1 = String::from(path); }
    if dev != 0 { e.2 = dev; }
    (if crate::cgroup::holds(n) { 0xfe } else { 1 }, id.to_le_bytes().to_vec())
}

/// f_fsid of statfs: which filesystem.
pub fn fsid(n: &Node) -> [u32; 2] { let d = crate::syscall::fs::dev_of(n); [d as u32 ^ 0x4672_6565, (d >> 32) as u32 ^ 0x544e_5521] }

const EINVAL: i64 = -22; const EPERM: i64 = -1; const ESTALE: i64 = -116; const EOVERFLOW: i64 = -75;

/// struct file_handle { u32 handle_bytes; int handle_type; u8 f_handle[]; }
pub fn sys_name(dfd: i64, path: u64, handle: u64, mnt_id: u64, flags: u32) -> i64 {
    use crate::syscall::{get, resolve_at, put, put_bytes, ustr};
    if flags & !(0x400 | 0x1000 | 0x200 | 1 | 2) != 0 { return EINVAL; }
    // (a handle that can lead back to its directory is one of a name)
    if flags & 2 != 0 && flags & 0x1200 != 0 { return EINVAL; }
    let size = match get::<u32>(handle) { Ok(s) => s, Err(e) => return e };
    if size > 128 { return EINVAL; }
    let s = match ustr(path) { Ok(s) => s, Err(e) => return e };
    if s.is_empty() && flags & 0x1000 == 0 { return -2; }
    let (n, mnt, p) = if s.is_empty() && dfd != -100 {
        let f = match crate::syscall::get_fd_path(dfd as u64) { Ok(f) => f, Err(e) => return e };
        let Some(n) = file::node_of(&f) else { return -95 };
        let g = f.lock();
        (n, g.mount().cloned(), g.path.clone())
    } else {
        let at = match resolve_at(dfd, if s.is_empty() { "." } else { &s }, flags & 0x400 != 0) { Ok(a) => a, Err(e) => return e };
        match at.node() { Ok(n) => (n, at.mnt().cloned(), at.path.clone()), Err(e) => return e }
    };
    let m = mnt.unwrap_or_else(|| mount::global_root().mnt);
    let mnt = m.id;
    let r = if flags & 1 != 0 { put(mnt_id, mnt) } else { put(mnt_id, mnt as i32) };
    if let Err(e) = r { return e; }
    let (t, h) = name(&n, &p, m.dev());
    if let Err(e) = put(handle, h.len() as u32) { return e; }
    if (size as usize) < h.len() { return EOVERFLOW; }
    match put(handle + 4, t).and_then(|_| put_bytes(handle + 8, &h)) { Ok(_) => 0, Err(e) => e }
}

pub fn sys_open(mfd: i64, handle: u64, flags: u32) -> i64 {
    use crate::syscall::{get, uslice};
    if !crate::proc::cred::capable(crate::proc::cred::CAP_DAC_READ_SEARCH) { return EPERM; }
    let (size, t) = match get::<[u32; 2]>(handle) { Ok(h) => (h[0], h[1] as i32), Err(e) => return e };
    if size == 0 || size > 128 || t < 0 { return EINVAL; }
    let h = match uslice(handle + 8, size as usize) { Ok(h) => h.to_vec(), Err(e) => return e };
    let mut of_fs = None;
    let mnt = if mfd == -100 { None } else {
        let f = match crate::syscall::get_fd_path(mfd as u64) { Ok(f) => f, Err(e) => return e };
        let m = f.lock().mount().cloned();
        of_fs = file::node_of(&f).map(|_| m.as_ref().map_or_else(|| mount::global_root().mnt.dev(), |m| m.dev()));
        m
    };
    let t = t & 0xffff;
    if !matches!(t, 1 | 0xfe) || size != 8 { return ESTALE; }
    let id = u64::from_le_bytes(h[..8].try_into().unwrap());
    let Some((n, path, dev)) = KNOWN.lock().get(&id).and_then(|(w, p, d)| Some((w.upgrade()?, p.clone(), *d))) else { return ESTALE };
    // (the descriptor says on which filesystem it is)
    if dev != 0 && of_fs.is_some_and(|d| d != dev) { return ESTALE; }
    // (gone from its last directory, and nobody has it open)
    if n.inner.lock().nlink == 0 && n.open[1].load(core::sync::atomic::Ordering::Relaxed) == 0 { return ESTALE; }
    crate::syscall::fs::open_found(n, mnt, path, flags)
}
