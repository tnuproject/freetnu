//! Linux's native asynchronous I/O (io_setup, io_submit, io_getevents), which
//! libaio uses: LVM, QEMU, databases. For files and disks only, as there. A
//! request is done when io_submit returns; its result waits to be collected.
use super::*;
use crate::fs::file::FileKind;
use crate::proc::Block;
use alloc::collections::VecDeque;

struct Ctx { space: u64, id: u64, max: usize, done: VecDeque<[u64; 4]> }
static ALL: Mutex<Vec<Ctx>> = Mutex::new(Vec::new());

/// The page tables tell address spaces apart.
fn mine() -> u64 { proc::current_space().map_or(0, |s| s.pml4) }

/// A process is gone, or its memory was replaced.
pub fn drop_space(pml4: u64) { ALL.lock().retain(|c| c.space != pml4); }

pub fn setup(nr: u64, out: u64) -> i64 {
    let old: u64 = match uslice(out, 8) { Ok(b) => u64::from_le_bytes(b.try_into().unwrap()), Err(e) => return e };
    if old != 0 || nr == 0 || nr > 0x10000 { return EINVAL; }
    if ALL.lock().iter().filter(|c| c.space == mine()).count() >= 1024 { return EAGAIN; }
    // the number is an address: libaio looks there whether results can be read
    // without a system call (they cannot: the page is all zeros)
    let id = super::mem::sys_mmap(0, 4096, 1, 0x22, -1, 0);
    if id < 0 { return id; }
    ALL.lock().push(Ctx { space: mine(), id: id as u64, max: nr as usize, done: VecDeque::new() });
    match put_bytes(out, &id.to_le_bytes()) { Ok(()) => 0, Err(e) => { destroy(id as u64); e } }
}

pub fn destroy(id: u64) -> i64 {
    let mut g = ALL.lock();
    let Some(k) = g.iter().position(|c| c.space == mine() && c.id == id) else { return EINVAL };
    g.swap_remove(k);
    drop(g);
    super::mem::sys_munmap(id, 4096);
    0
}

pub fn submit(tf: &mut TrapFrame, id: u64, n: i64, list: u64) -> i64 {
    if n < 0 { return EINVAL; }
    for i in 0..n {
        match one(tf, id, list.wrapping_add(i as u64 * 8)) { Ok(()) => {} Err(e) => return if i > 0 { i } else { e } }
    }
    n
}

fn one(tf: &mut TrapFrame, id: u64, at: u64) -> Result<(), i64> {
    { let g = ALL.lock(); let c = g.iter().find(|c| c.space == mine() && c.id == id).ok_or(EINVAL)?; if c.done.len() >= c.max { return Err(EAGAIN); } }
    let p = u64::from_le_bytes(uslice(at, 8)?.try_into().unwrap());
    let mut b = [0u8; 64];
    b.copy_from_slice(uslice(p, 64)?);
    let q = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let d = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let (data, op, fd, buf, len, off, flags, resfd) = (q(0), u16::from_le_bytes([b[16], b[17]]), d(20) as u64, q(24), q(32), q(40) as i64, d(56), d(60) as u64);
    let f = get_fd(fd)?;
    if !matches!(op, 0 | 1 | 7 | 8) || !matches!(f.lock().kind, FileKind::Node(_) | FileKind::Dev(_)) { return Err(EINVAL); }
    let write = op == 1 || op == 8;
    let r = if op < 2 { super::fs::sys_pread(tf, fd, buf, len, off, write) } else {
        if len > 1024 { return Err(EINVAL); }
        let v = uslice(buf, len as usize * 16)?.to_vec();
        let mut done = 0i64;
        for v in v.chunks_exact(16) {
            let (b, l) = (u64::from_le_bytes(v[..8].try_into().unwrap()), u64::from_le_bytes(v[8..].try_into().unwrap()));
            if l == 0 { continue; }
            let r = super::fs::sys_pread(tf, fd, b, l, off + done, write);
            if r < 0 { if done == 0 { done = r; } break; }
            done += r;
            if (r as u64) < l { break; }
        }
        done
    };
    if let Some(c) = ALL.lock().iter_mut().find(|c| c.space == mine() && c.id == id) { c.done.push_back([data, p, r as u64, 0]); }
    if flags & 1 != 0 { if let Ok(e) = get_fd(resfd) { let _ = crate::fs::file::write(&e, &1u64.to_le_bytes()); } }
    Ok(())
}

pub fn getevents(tf: &mut TrapFrame, id: u64, min: i64, max: i64, out: u64, timeout: u64) -> i64 {
    if min < 0 || max < 0 || min > max { return EINVAL; }
    let l: Vec<[u64; 4]> = {
        let mut g = ALL.lock();
        let Some(c) = g.iter_mut().find(|c| c.space == mine() && c.id == id) else { return EINVAL };
        // (nothing is under way: waiting for more makes sense only when
        // another thread submits)
        if c.done.is_empty() { Vec::new() } else { let n = c.done.len().min(max as usize); c.done.drain(..n).collect() }
    };
    for (i, e) in l.iter().enumerate() {
        let mut b = [0u8; 32];
        for k in 0..4 { b[k * 8..k * 8 + 8].copy_from_slice(&e[k].to_le_bytes()); }
        if let Err(e) = put_bytes(out + i as u64 * 32, &b) { return e; }
    }
    if !l.is_empty() || min == 0 { return l.len() as i64; }
    if timeout != 0 {
        let t = match uslice(timeout, 16) { Ok(t) => t, Err(e) => return e };
        let ms = u64::from_le_bytes(t[..8].try_into().unwrap()).saturating_mul(1000).saturating_add(u64::from_le_bytes(t[8..].try_into().unwrap()) / 1_000_000);
        // (one sleep; what came meanwhile is found by the next call)
        let now = crate::arch::pit::uptime_ms();
        let since = proc::with_current(|p| p.saving);
        if since.0 != id as usize || since.1 == 0 { proc::with_current(|p| p.saving = (id as usize, now.max(1), 0)); }
        else if now >= since.1.saturating_add(ms) { proc::with_current(|p| p.saving = Default::default()); return 0; }
        if ms == 0 { proc::with_current(|p| p.saving = Default::default()); return 0; }
    }
    proc::block_current(tf, Block::Until(crate::arch::pit::uptime_ms() + 10));
    0
}
