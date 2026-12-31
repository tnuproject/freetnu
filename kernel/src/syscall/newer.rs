//! Calls that came to Linux late, or that few programs make: clone3, the
//! memory of other processes, seals on mappings, attributes by descriptor.
use super::*;
use crate::fs::vfs::{Kind, Node};
use crate::mm::paging::Backing;
use crate::proc::cred;
use alloc::sync::Arc;

pub fn dispatch(tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> Option<i64> {
    Some(match n {
        136 => ustat(a, b),
        139 => sysfs(a as i32, b, c),
        216 => remap_file_pages(a, b, c, d),
        219 => EINTR, // restart_syscall: nothing was interrupted that goes on
        256 => migrate_pages(a as u32, b, c, d),
        175 | 313 => no_module(n == 313, a),
        176 => delete_module(a),
        279 => move_pages(a as u32, b, c, d, e, f as u32),
        // memory protection keys: no processor's are used, so there is none to
        // give, and only the key "none" can be asked for
        329 => if d as i32 == -1 { super::mem::dispatch(tf, 10, a, b, c, 0, 0, 0) } else { EINVAL },
        330 => if a != 0 || b & !3 != 0 { EINVAL } else { ENOSPC },
        331 => EINVAL,
        435 => clone3(tf, a, b),
        440 => process_madvise(a, b, c, d as i32, e as u32),
        444 => crate::landlock::sys_create_ruleset(a, b, c as u32),
        445 => crate::landlock::sys_add_rule(a, b as u32, c, d as u32),
        446 => crate::landlock::sys_restrict_self(a as i32, b as u32),
        448 => process_mrelease(a, b as u32),
        459 => lsm_get(a as u32, b, c, d as u32),
        460 => if a == 0 || d != 0 { EINVAL } else { -95 },
        461 => lsm_list(a, b, c as u32),
        450 => if a & 0xfff != 0 || d != 0 || c != 0 { EINVAL } else { 0 }, // set_mempolicy_home_node: one node
        451 => cachestat(a, b, c, d as u32),
        457 => super::mount::sys_statmount(a, b, c, d),
        458 => super::mount::sys_listmount(a, b, c, d),
        462 => mseal(a, b, c),
        463 => match words::<2>(e, f, 16) { Ok([val, rest]) => xattr_at(a as i64, b, c as u32, true, |n| super::fs::xattr_set(n, d, val, rest & 0xffff_ffff, rest >> 32)), Err(e) => e },
        464 => match words::<2>(e, f, 16) { Ok([_, rest]) if rest >> 32 != 0 => EINVAL, Ok([val, size]) => xattr_at(a as i64, b, c as u32, false, |n| super::fs::xattr_get(n, d, val, size)), Err(e) => e },
        465 => xattr_at(a as i64, b, c as u32, false, |n| super::fs::xattr_list(n, d, e)),
        466 => xattr_at(a as i64, b, c as u32, true, |n| super::fs::xattr_remove(n, d)),
        _ => return None,
    })
}

/// The first `N` words of a structure that grows with the versions: at least
/// `min` bytes, and what this kernel does not know must be zero.
fn words<const N: usize>(ptr: u64, size: u64, min: u64) -> Result<[u64; N], i64> {
    if size < min { return Err(EINVAL); }
    if size > 4096 { return Err(E2BIG); }
    let s = uslice(ptr, size as usize)?;
    if s.iter().skip(N * 8).any(|&x| x != 0) { return Err(E2BIG); }
    let mut out = [0u64; N];
    for (o, w) in out.iter_mut().zip(s.chunks_exact(8)) { *o = u64::from_le_bytes(w.try_into().unwrap()); }
    Ok(out)
}

// ------------------------------------------------------------ clone3

fn clone3(tf: &mut TrapFrame, args: u64, size: u64) -> i64 {
    const PIDFD: u64 = 0x1000;
    const DETACHED: u64 = 0x40_0000;
    const CLEAR_SIGHAND: u64 = 1 << 32;
    const INTO_CGROUP: u64 = 1 << 33;
    let [flags, pidfd, child, parent, sig, stack, stack_size, tls, set_tid, set_tids, group] = match words::<11>(args, size, 64) { Ok(w) => w, Err(e) => return e };
    if flags & !(0xffff_ffff | CLEAR_SIGHAND | INTO_CGROUP) != 0 || flags & (0x7f | DETACHED) != 0 || sig > 64 { return EINVAL; }
    if flags & CLEAR_SIGHAND != 0 && flags & proc::CLONE_SIGHAND != 0 { return EINVAL; }
    if flags & proc::CLONE_SIGHAND != 0 && flags & proc::CLONE_VM == 0 { return EINVAL; }
    if flags & (proc::CLONE_THREAD | proc::CLONE_PARENT) != 0 && sig != 0 { return EINVAL; }
    if (stack == 0) != (stack_size == 0) || stack != 0 && !crate::mm::paging::user_range(stack, stack_size) { return EINVAL; }
    // numbers of the caller's choice (for programs that bring others back)
    if set_tids > 32 || (set_tid == 0) != (set_tids == 0) { return EINVAL; }
    if set_tids != 0 { return if capable(CAP_SYS_ADMIN) { EINVAL } else { EPERM }; }
    if flags & PIDFD != 0 { if let Err(e) = check(pidfd, 4, true) { return e; } }
    let into = if flags & INTO_CGROUP != 0 {
        if group > i32::MAX as u64 { return EINVAL; }
        let node = match get_fd_path(group) { Ok(f) => crate::fs::file::node_of(&f), Err(e) => return e };
        match node.as_ref().and_then(crate::cgroup::group_of) { Some(id) => Some(id), None => return EBADF }
    } else { None };
    if let Some(id) = into { let r = crate::cgroup::may_enter(id); if r < 0 { return r; } }
    let r = super::process::clone_with(tf, flags & 0xffff_ff00 & !PIDFD | if flags & proc::ns::NEWTIME_USER != 0 { proc::ns::NEWTIME } else { 0 } | sig, if stack != 0 { stack + stack_size } else { 0 }, parent, child, tls, if flags & PIDFD != 0 { pidfd } else { 0 });
    if r > 0 && (into.is_some() || flags & CLEAR_SIGHAND != 0) {
        let mut procs = proc::PROCS.lock();
        if let Some(p) = procs.get_mut(&(r as u32)) {
            if let Some(id) = into { p.cgroup = id; }
            if flags & CLEAR_SIGHAND != 0 { p.sig.forget_handlers(); }
        }
    }
    if r > 0 { if let Some(id) = into { proc::runq::mark(r as u32); crate::cgroup::entered(id); } }
    r
}

// ------------------------------------------------------------ memory

/// The address space of the process behind a pidfd (or of the caller).
fn space_of(pid: u32) -> Result<Arc<crate::mm::paging::AddressSpace>, i64> { proc::PROCS.lock().get(&pid).and_then(|p| p.space.clone()).ok_or(ESRCH) }

fn process_madvise(fd: u64, iov: u64, n: u64, advice: i32, flags: u32) -> i64 {
    if flags != 0 || n > 1024 { return EINVAL; }
    let pid = match super::pidfd::alive(fd) { Ok(p) => p, Err(e) => return e };
    let own = pid == proc::with_current(|p| p.tgid);
    // what changes no content may be said about others: cold, pageout,
    // willneed, collapse
    if !own && !matches!(advice, 3 | 20 | 21 | 25) { return EINVAL; }
    if !own { if let Err(e) = super::pidfd::may_look(pid) { return e; } if !capable(cred::CAP_SYS_NICE) { return EPERM; } }
    let sp = match space_of(pid) { Ok(s) => s, Err(e) => return e };
    let mut done = 0i64;
    for i in 0..n {
        let [at, len]: [u64; 2] = match get(iov + i * 16) { Ok(v) => v, Err(e) => return if done > 0 { done } else { e } };
        let r = super::mem::advise(&sp, at, len, advice);
        if r < 0 { return if done > 0 { done } else { r }; }
        done += len as i64;
    }
    done
}

/// Take the memory of a process that is ending already.
fn process_mrelease(fd: u64, flags: u32) -> i64 {
    if flags != 0 { return EINVAL; }
    let pid = match super::pidfd::alive(fd) { Ok(p) => p, Err(e) => return e };
    let procs = proc::PROCS.lock();
    match procs.get(&pid) {
        None => ESRCH,
        Some(p) if matches!(p.state, State::Zombie(_)) || p.space.is_none() => ESRCH,
        // (it gives it back by itself, as soon as it is on no processor)
        Some(p) if p.kill.is_some() || p.sig.pending & 1 << 8 != 0 => 0,
        _ => EINVAL,
    }
}

/// How much of a file is in memory.
fn cachestat(fd: u64, range: u64, out: u64, flags: u32) -> i64 {
    let f = match get_fd(fd) { Ok(f) => f, Err(e) => return e };
    let [off, len]: [u64; 2] = match get(range) { Ok(r) => r, Err(e) => return e };
    if flags != 0 { return EINVAL; }
    // (what is no file has nothing in memory)
    let Some(node) = crate::fs::file::node_of(&f) else { return put(out, [0u64; 5]).err().unwrap_or(0) };
    let g = node.inner.lock();
    let mut st = [0u64; 5]; // in memory, changed, on its way to the disk, evicted, evicted lately
    let (from, to) = (off / 4096, if len == 0 { u64::MAX } else { off.saturating_add(len - 1) / 4096 });
    match &g.kind {
        Kind::Shm(o) => { let (a, b) = o.present(from, to); st[0] = a; st[1] = b; }
        Kind::File(d) if g.loaded || !g.on_disk => { let pages = (d.len() as u64).div_ceil(4096); st[0] = pages.min(to.saturating_add(1)).saturating_sub(from); }
        _ => {}
    }
    drop(g);
    match put(out, st) { Ok(()) => 0, Err(e) => e }
}

/// From now on nobody can take these mappings away or change their rights.
fn mseal(addr: u64, len: u64, flags: u64) -> i64 {
    if flags != 0 || addr & 0xfff != 0 { return EINVAL; }
    let Some(len) = len.checked_add(0xfff).map(|l| l & !0xfff) else { return EINVAL };
    let Some(end) = addr.checked_add(len) else { return EINVAL };
    if len == 0 { return 0; }
    let Some(sp) = proc::current_space() else { return ENOMEM };
    if !super::mem::covered(&sp, addr, end) { return ENOMEM; }
    let mut s = sp.sealed.lock();
    let (mut a, mut b) = (addr, end);
    s.retain(|r| { let apart = r.1 < a || r.0 > b; if !apart { a = a.min(r.0); b = b.max(r.1); } apart });
    s.push((a, b));
    0
}

/// The old way to show another part of a shared file at an address: a mapping
/// of that part.
fn remap_file_pages(addr: u64, len: u64, prot: u64, page: u64) -> i64 {
    let (addr, len) = (addr & !0xfff, len & !0xfff);
    if prot != 0 || len == 0 || page.checked_add(len / 4096).is_none() { return EINVAL; }
    let Some(sp) = proc::current_space() else { return ENOMEM };
    if !crate::mm::paging::user_range(addr, len) || sp.is_sealed(addr, addr + len) { return EINVAL; }
    let Some(m) = sp.find_vma(addr) else { return EINVAL };
    let Backing::Shm { obj, shared: true, .. } = &m.backing else { return EINVAL };
    // (it may be in pieces since the last time: all of them of this file)
    let mut at = m.end;
    while at < addr + len {
        match sp.find_vma(at) { Some(n) if n.prot == m.prot && matches!(&n.backing, Backing::Shm { obj: o, shared: true, .. } if Arc::ptr_eq(o, obj)) => at = n.end, _ => return EINVAL }
    }
    let Some(offset) = page.checked_mul(4096) else { return EINVAL };
    let new = crate::mm::paging::Vma { start: addr, end: addr + len, prot: m.prot, backing: Backing::Shm { obj: obj.clone(), offset, shared: true }, name: m.name, marks: 0 };
    sp.munmap(addr, addr + len);
    sp.add_vma(new);
    0
}

/// Which task's memory the calls about nodes may look at.
fn other(pid: u32) -> Result<Arc<crate::mm::paging::AddressSpace>, i64> {
    let me = proc::current_pid();
    let pid = if pid == 0 { me } else { pid };
    if pid != me { super::pidfd::may_look(pid)?; }
    space_of(pid)
}

fn migrate_pages(pid: u32, most: u64, old: u64, new: u64) -> i64 {
    if let Err(e) = other(pid) { return e; }
    super::numa::migrate(most, old, new)
}

fn move_pages(pid: u32, n: u64, pages: u64, nodes: u64, status: u64, flags: u32) -> i64 {
    if flags & !6 != 0 { return EINVAL; }
    if flags & 4 != 0 && !capable(cred::CAP_SYS_NICE) { return EPERM; }
    if n > 1 << 24 { return E2BIG; }
    let sp = match other(pid) { Ok(s) => s, Err(e) => return e };
    for i in 0..n {
        let at: u64 = match get(pages + i * 8) { Ok(v) => v, Err(e) => return e };
        if nodes != 0 { match get::<i32>(nodes + i * 4) { Ok(0) => {} Ok(_) => return ENODEV, Err(e) => return e } }
        let s: i32 = if sp.find_vma(at).is_none() { EFAULT as i32 } else if crate::mm::paging::user_ok(sp.pml4, at & !0xfff, false) { 0 } else { ENOENT as i32 };
        if let Err(e) = put(status + i * 4, s) { return e; }
        if i & 1023 == 1023 { if ending() { return EINTR; } crate::arch::smp::breathe(); }
    }
    0
}

// ------------------------------------------------------------ files

/// *xattrat: a path from a directory, or with AT_EMPTY_PATH the descriptor.
fn xattr_at(dir: i64, path: u64, flags: u32, write: bool, f: impl FnOnce(Arc<Node>) -> i64) -> i64 {
    if flags as u64 & !(AT_SYMLINK_NOFOLLOW | AT_EMPTY_PATH) != 0 { return EINVAL; }
    let at = super::mount::at_or_fd(dir as i32 as i64, path, flags as u64 & AT_EMPTY_PATH != 0, flags as u64 & AT_SYMLINK_NOFOLLOW == 0);
    match at.and_then(|mut at| if write { at.node_w(false) } else { at.node() }) { Ok(n) => f(n), Err(e) => e }
}

/// Free blocks and inodes of the filesystem with this device number.
fn ustat(dev: u64, out: u64) -> i64 {
    let Some((blocks, inodes)) = super::fs::space_of_dev(dev) else { return EINVAL };
    let mut b = [0u8; 32];
    b[0..4].copy_from_slice(&(blocks.min(i32::MAX as u64) as i32).to_le_bytes());
    b[8..16].copy_from_slice(&inodes.to_le_bytes());
    match put_bytes(out, &b) { Ok(()) => 0, Err(e) => e }
}

/// The filesystems the kernel knows, by number.
fn sysfs(what: i32, a: u64, b: u64) -> i64 {
    let names = crate::fs::procfs::filesystems();
    let all = names.lines().filter_map(|l| l.split('\t').nth(1));
    match what {
        1 => match ustr(a) { Ok(s) => all.clone().position(|n| n == s).map_or(EINVAL, |i| i as i64), Err(e) => e },
        2 => match all.clone().nth(a as usize) { Some(n) => { let mut v = n.as_bytes().to_vec(); v.push(0); match put_bytes(b, &v) { Ok(()) => 0, Err(e) => e } } None => EINVAL },
        3 => all.count() as i64,
        _ => EINVAL,
    }
}

/// init_module, finit_module: a module of Linux is no driver here, and the
/// kernel fetches its own by itself.
fn no_module(file: bool, a: u64) -> i64 {
    if !crate::proc::cred::capable(crate::proc::cred::CAP_SYS_MODULE) { return EPERM; }
    if file { if let Err(e) = super::get_fd(a) { return e; } }
    -8
}

/// delete_module: drivers stay once they are there.
fn delete_module(name: u64) -> i64 {
    if !crate::proc::cred::capable(crate::proc::cred::CAP_SYS_MODULE) { return EPERM; }
    match super::ustr(name) { Ok(s) if crate::kmod::loaded(&s) => -16, Ok(_) | Err(-36) => -2, Err(e) => e }
}

/// The security modules by their numbers (LSM_ID_*): capabilities, Landlock.
const LSMS: [u64; 2] = [100, 110];
fn lsm_list(ids: u64, size: u64, flags: u32) -> i64 {
    if flags != 0 { return EINVAL; }
    let have = match super::get::<u32>(size) { Ok(s) => s as usize, Err(e) => return e };
    let all = core::mem::size_of_val(&LSMS);
    if let Err(e) = super::put(size, all as u32) { return e; }
    if have < all { return -7; }
    match super::put(ids, LSMS) { Ok(()) => LSMS.len() as i64, Err(e) => e }
}
/// (neither has a name for a process, as SELinux or AppArmor)
fn lsm_get(attr: u32, ctx: u64, size: u64, flags: u32) -> i64 {
    if attr == 0 || size == 0 { return EINVAL; }
    if let Err(e) = super::get::<u32>(size) { return e; }
    if flags != 0 {
        if ctx == 0 || flags != 1 { return EINVAL; }
        match super::get::<u64>(ctx) { Ok(0) => return EINVAL, Ok(_) => {} Err(e) => return e }
    }
    match super::put(size, 0u32) { Ok(()) => -95, Err(e) => e }
}
