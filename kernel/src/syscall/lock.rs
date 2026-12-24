//! flock and the locks of fcntl; fs/locks.rs keeps them.
use super::*;
use crate::fs::file::{self, O_ACCMODE, O_PATH, O_RDONLY, O_WRONLY};
use crate::fs::locks::{self, Lock, Owner};
use crate::fs::vfs::Kind;
use alloc::sync::Arc;

fn key(f: &FileRef) -> Option<usize> { file::node_of(f).map(|n| Arc::as_ptr(&n) as usize) }
/// The address of the open file: what OpenFile::drop sees.
fn id(f: &FileRef) -> usize { &*f.lock() as *const file::OpenFile as usize }

fn take(tf: &mut TrapFrame, file: usize, l: Lock, wait: bool) -> i64 {
    match locks::lock(file, l) {
        Ok(()) => 0,
        Err(_) if !wait => EAGAIN,
        Err(x) if matches!(l.owner, Owner::Process(_)) && locks::deadlock(&x) => -35,
        Err(x) => { proc::block_current(tf, locks::wait(&x)); 0 }
    }
}

pub fn sys_flock(tf: &mut TrapFrame, fd: u64, op: u32) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if f.lock().flags & O_PATH != 0 { return EBADF; }
    let Some(file) = key(&f) else { return 0 };
    let l = Lock { owner: Owner::File(id(&f)), flock: true, excl: op & 3 == 2, start: 0, end: u64::MAX };
    match op & !4 {
        1 | 2 => take(tf, file, l, op & 4 == 0),
        8 => { locks::unlock(file, &l); 0 }
        _ => EINVAL,
    }
}

/// F_GETLK, F_SETLK, F_SETLKW (5, 6, 7) and their F_OFD_ forms (36, 37, 38).
pub fn fcntl(tf: &mut TrapFrame, f: &FileRef, cmd: u32, arg: u64) -> i64 {
    let mut b: [u8; 32] = match get(arg) { Ok(b) => b, Err(e) => return e };
    let short = |b: &[u8; 32], o: usize| i16::from_le_bytes([b[o], b[o + 1]]);
    let long = |b: &[u8; 32], o: usize| i64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let ofd = cmd >= 36;
    let (kind, whence, start, len) = (short(&b, 0), short(&b, 2), long(&b, 8), long(&b, 16));
    if ofd && i32::from_le_bytes([b[24], b[25], b[26], b[27]]) != 0 { return EINVAL; }
    let node = file::node_of(f);
    let size = node.as_ref().map_or(0, |n| match &n.inner.lock().kind { Kind::File(d) => d.len() as i64, Kind::Shm(o) => o.size() as i64, _ => 0 });
    let base = match whence { 0 => 0, 1 => f.lock().offset as i64, 2 => size, _ => return EINVAL };
    let Some(from) = base.checked_add(start) else { return -75 };
    // a negative length is what comes before
    let (from, to) = if len > 0 { (from, from.saturating_add(len) as u64) } else if len == 0 { (from, u64::MAX) } else { (from.saturating_add(len), from.max(0) as u64) };
    if from < 0 { return EINVAL; }
    let owner = if ofd { Owner::File(id(f)) } else { Owner::Process(proc::with_current(|p| p.tgid)) };
    let l = Lock { owner, flock: false, excl: kind == 1, start: from as u64, end: to };
    let file = node.map(|n| Arc::as_ptr(&n) as usize);
    let acc = f.lock().flags & (O_ACCMODE | O_PATH);
    if acc & O_PATH != 0 { return EBADF; }
    if matches!(cmd, 5 | 36) {
        if kind != 0 && kind != 1 { return EINVAL; }
        match file.and_then(|k| locks::conflict(k, &l)) {
            None => b[0..2].copy_from_slice(&2i16.to_le_bytes()),
            Some(x) => {
                b[0..2].copy_from_slice(&(x.excl as i16).to_le_bytes());
                b[2..4].fill(0);
                b[8..16].copy_from_slice(&x.start.to_le_bytes());
                b[16..24].copy_from_slice(&(if x.end == u64::MAX { 0 } else { x.end - x.start }).to_le_bytes());
                b[24..28].copy_from_slice(&match x.owner { Owner::Process(p) => proc::ns::show(p) as i32, _ => -1 }.to_le_bytes());
            }
        }
        return match put(arg, b) { Ok(()) => 0, Err(e) => e };
    }
    match kind {
        0 if acc == O_WRONLY => return EBADF,
        1 if acc == O_RDONLY => return EBADF,
        0 | 1 | 2 => {}
        _ => return EINVAL,
    }
    let Some(file) = file else { return 0 };
    if kind == 2 { locks::unlock(file, &l); return 0; }
    take(tf, file, l, matches!(cmd, 7 | 38))
}
