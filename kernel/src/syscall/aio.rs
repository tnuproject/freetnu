//! Linux's native asynchronous I/O (io_setup, io_submit, io_getevents), which
//! libaio uses: LVM, QEMU, databases. For files and disks only, as there. A
//! request is done when io_submit returns; its result waits to be collected.
use super::*;
use crate::fs::file::{self, FileKind};
use crate::proc::Block;
use alloc::collections::VecDeque;

struct Ctx { space: u64, id: u64, max: usize, done: VecDeque<[u64; 4]>, /// IOCB_CMD_POLL: waits for its file
    polls: Vec<Poll>, /// rung when something is done, and at the end: for those in io_getevents
    bell: FileRef }
struct Poll { data: u64, at: u64, f: FileRef, want: u16, tell: Option<FileRef> }
static ALL: Mutex<Vec<Ctx>> = Mutex::new(Vec::new());
fn ring(bell: &FileRef, on: bool) { if let FileKind::EventFd(c) = &bell.lock().kind { c.lock().count = on as u64; } if on { file::touched(bell); } }

/// The page tables tell address spaces apart.
fn mine() -> u64 { proc::current_space().map_or(0, |s| s.pml4) }

/// A process is gone, or its memory was replaced.
pub fn drop_space(pml4: u64) {
    let mut gone = Vec::new();
    { let mut g = ALL.lock(); while let Some(k) = g.iter().position(|c| c.space == pml4) { gone.push(g.swap_remove(k)); } }
    drop(gone);
}

/// io_cancel: only what waits for a file can still be cancelled; its result
/// comes like the others.
pub fn cancel(id: u64, at: u64, _out: u64) -> i64 {
    match get::<u32>(at.wrapping_add(8)) { Ok(0) => {} Ok(_) => return EINVAL, Err(e) => return e }
    let mut g = ALL.lock();
    let Some(c) = g.iter_mut().find(|c| c.space == mine() && c.id == id) else { return EINVAL };
    let Some(k) = c.polls.iter().position(|p| p.at == at) else { return EINVAL };
    let p = c.polls.swap_remove(k);
    c.done.push_back([p.data, p.at, -125i64 as u64, 0]); // ECANCELED
    let bell = c.bell.clone();
    drop(g);
    ring(&bell, true);
    -115 // EINPROGRESS
}

/// Look at the files somebody waits for; those that can be read or written are done.
fn look(id: u64) {
    let me = mine();
    let list: Vec<(u64, FileRef, u16)> = match ALL.lock().iter().find(|c| c.space == me && c.id == id) { Some(c) => c.polls.iter().map(|p| (p.at, p.f.clone(), p.want)).collect(), None => return };
    for (at, f, want) in list {
        let r = file::poll(&f) & (want | 0x18);
        if r == 0 { continue; }
        let mut g = ALL.lock();
        let Some(c) = g.iter_mut().find(|c| c.space == me && c.id == id) else { return };
        let Some(k) = c.polls.iter().position(|p| p.at == at) else { continue };
        let p = c.polls.swap_remove(k);
        c.done.push_back([p.data, p.at, r as u64, 0]);
        let bell = c.bell.clone();
        drop(g);
        told(p.tell);
        ring(&bell, true);
    }
}
/// (it is told in any case: a counter at its end shows that by POLLERR)
fn told(tell: Option<FileRef>) {
    if let Some(e) = tell { if let FileKind::EventFd(c) = &e.lock().kind { let mut c = c.lock(); c.count = c.count.saturating_add(1); c.writes += 1; } file::touched(&e); }
}

pub fn setup(nr: u64, out: u64) -> i64 {
    let old: u64 = match uslice(out, 8) { Ok(b) => u64::from_le_bytes(b.try_into().unwrap()), Err(e) => return e };
    if old != 0 || nr as u32 == 0 || nr as u32 > 0x80_0000 { return EINVAL; }
    let nr = nr as u32 as u64;
    if nr + ALL.lock().iter().map(|c| c.max as u64).sum::<u64>() > crate::sysctl::knobs::AIO_MAX.get().max(0) as u64 { return EAGAIN; }
    if ALL.lock().iter().filter(|c| c.space == mine()).count() >= 1024 { return EAGAIN; }
    // the number is an address: libaio looks there whether results can be read
    // without a system call (they cannot: the page is all zeros)
    let id = super::mem::sys_mmap(0, 4096, 1, 0x22, -1, 0);
    if id < 0 { return id; }
    let bell = file::new_file(FileKind::EventFd(alloc::sync::Arc::new(Mutex::new(file::EventFd { count: 0, semaphore: false, writes: 0 }))), file::O_RDWR, "anon_inode:[aio]");
    ALL.lock().push(Ctx { space: mine(), id: id as u64, max: nr as usize, done: VecDeque::new(), polls: Vec::new(), bell });
    match put_bytes(out, &id.to_le_bytes()) { Ok(()) => 0, Err(e) => { destroy(id as u64); e } }
}

pub fn destroy(id: u64) -> i64 {
    let mut g = ALL.lock();
    let Some(k) = g.iter().position(|c| c.space == mine() && c.id == id) else { return EINVAL };
    let gone = g.swap_remove(k);
    drop(g);
    // (who waits for results in another thread hears that there will be none)
    ring(&gone.bell, true);
    drop(gone); // (closes files)
    super::mem::sys_munmap(id, 4096);
    0
}

pub fn submit(tf: &mut TrapFrame, id: u64, n: i64, list: u64) -> i64 {
    if n < 0 { return EINVAL; }
    for i in 0..n {
        match one(tf, id, list.wrapping_add(i as u64 * 8), i > 0) { Ok(true) => {} Ok(false) => return i, Err(e) => return if i > 0 { i } else { e } }
    }
    n
}

/// False: it would have to wait, and is made again when it can go on.
fn one(tf: &mut TrapFrame, id: u64, at: u64, later: bool) -> Result<bool, i64> {
    { let g = ALL.lock(); let c = g.iter().find(|c| c.space == mine() && c.id == id).ok_or(EINVAL)?; if c.done.len() + c.polls.len() >= c.max { return Err(EAGAIN); } }
    let p = u64::from_le_bytes(uslice(at, 8)?.try_into().unwrap());
    let mut b = [0u8; 64];
    b.copy_from_slice(uslice(p, 64)?);
    let q = |o: usize| u64::from_le_bytes(b[o..o + 8].try_into().unwrap());
    let d = |o: usize| u32::from_le_bytes(b[o..o + 4].try_into().unwrap());
    let (data, op, fd, buf, len, off, flags, resfd) = (q(0), u16::from_le_bytes([b[16], b[17]]), d(20) as u64, q(24), q(32), q(40) as i64, d(56), d(60) as u64);
    let f = get_fd(fd)?;
    if !matches!(op, 0..=3 | 5 | 7 | 8) || q(48) != 0 || flags & !3 != 0 { return Err(EINVAL); }
    let write = matches!(op, 1..=3 | 8);
    if op != 5 && !file::may(&f, write) { return Err(EBADF); }
    // who is told when it is done: an event counter, looked for before
    // anything is read or written
    let tell = if flags & 1 != 0 { let e = get_fd(resfd)?; if !matches!(e.lock().kind, FileKind::EventFd(_)) { return Err(EINVAL); } Some(e) } else { None };
    // the kernel's mark, which io_cancel looks for
    put(p + 8, 0u32)?;
    let rw = d(12); // RWF_*
    if op == 5 {
        if len != 0 || off != 0 || buf > 0xffff { return Err(EINVAL); }
        if let Some(c) = ALL.lock().iter_mut().find(|c| c.space == mine() && c.id == id) { c.polls.push(Poll { data, at: p, f, want: buf as u16, tell }); }
        look(id);
        return Ok(true);
    }
    let places = matches!(f.lock().kind, FileKind::Node(_) | FileKind::Dev(_));
    if !places && op != 2 && op != 3 && rw & 8 == 0 {
        // a pipe, a socket: wait here until something can be done
        if f.lock().flags & file::O_NONBLOCK == 0 && file::poll(&f) & (if write { file::POLLOUT } else { file::POLLIN } | 0x18) == 0 {
            if !later { wait_on(tf, Block::Files(alloc::vec![(f, if write { file::POLLOUT } else { file::POLLIN })], 0)); }
            return Ok(false);
        }
    }
    let r = if op == 2 || op == 3 { super::fs::sys_fsync(tf, &f, op == 3) } else if !places || rw != 0 {
        // (what is no file never sleeps here: it was ready a moment ago)
        let (off, rw) = if places { (off, rw) } else { (-1, rw | 8) };
        super::fs::sys_prw2(tf, write, fd, (buf, len), op > 1, off, rw)
    } else if op < 2 { super::fs::sys_pread(tf, fd, buf, len, off, write) } else {
        if len > 1024 { return Err(EINVAL); }
        let v = uslice(buf, len as usize * 16)?.to_vec();
        let mut done = 0i64;
        for v in v.chunks_exact(16) {
            let (b, l) = (u64::from_le_bytes(v[..8].try_into().unwrap()), u64::from_le_bytes(v[8..].try_into().unwrap()));
            if l == 0 { continue; }
            let r = super::fs::sys_pread(tf, fd, b, l, off.saturating_add(done), write);
            if r < 0 { if done == 0 { done = r; } break; }
            done += r;
            if (r as u64) < l { break; }
        }
        done
    };
    let bell = ALL.lock().iter_mut().find(|c| c.space == mine() && c.id == id).map(|c| { c.done.push_back([data, p, r as u64, 0]); c.bell.clone() });
    if let Some(b) = bell { ring(&b, true); }
    told(tell);
    Ok(true)
}

pub fn getevents(tf: &mut TrapFrame, id: u64, min: i64, max: i64, out: u64, timeout: u64) -> i64 {
    if min < 0 || max < 0 || min > max { return EINVAL; }
    look(id);
    let ns = match timespec_ns(timeout) { Ok(ns) => ns, Err(e) => return e };
    let find = |g: &mut Vec<Ctx>| g.iter().position(|c| c.space == mine() && c.id == id);
    let there = { let mut g = ALL.lock(); let Some(k) = find(&mut g) else { return EINVAL }; g[k].done.len() as i64 };
    // fewer than asked for: until others submit, or a file is ready
    if there < min { if let Ok(dl) = wait_deadline(ns) {
        let mut g = ALL.lock();
        let Some(k) = find(&mut g) else { return EINVAL };
        if (g[k].done.len() as i64) < min {
            ring(&g[k].bell, false);
            let mut files: Vec<_> = g[k].polls.iter().map(|p| (p.f.clone(), p.want)).collect(); files.push((g[k].bell.clone(), file::POLLIN));
            drop(g);
            proc::block_current(tf, Block::Files(files, dl));
            return 0;
        }
    } }
    let l: Vec<[u64; 4]> = {
        let mut g = ALL.lock();
        let Some(k) = find(&mut g) else { return EINVAL };
        let n = g[k].done.len().min(max as usize); g[k].done.drain(..n).collect()
    };
    for (i, e) in l.iter().enumerate() {
        let mut b = [0u8; 32];
        for k in 0..4 { b[k * 8..k * 8 + 8].copy_from_slice(&e[k].to_le_bytes()); }
        if let Err(e) = put_bytes(out + i as u64 * 32, &b) { return e; }
    }
    l.len() as i64
}
