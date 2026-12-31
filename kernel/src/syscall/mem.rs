//! Memory management system calls: mmap family and brk.
use super::*;
use crate::fs::file::FileKind;
use crate::fs::vfs::{Device, Kind};
use crate::mm::paging::{user_range, Backing, Vma, PROT_EXEC, PROT_READ, PROT_WRITE};

const MAP_SHARED: u64 = 1;
const MAP_GROWSDOWN: u64 = 0x100;
const MAP_FIXED: u64 = 0x10;
const MAP_ANON: u64 = 0x20;
const MAP_POPULATE: u64 = 0x8000;
const MAP_32BIT: u64 = 0x40;
const MAP_FIXED_NOREPLACE: u64 = 0x100000;
const MAP_NORESERVE: u64 = 0x4000;
const MAP_LOCKED: u64 = 0x2000;

pub fn dispatch(_tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i64 {
    match n {
        9 => sys_mmap(a, b, c as u32, d, e as i64, f),
        10 => sys_mprotect(a, b, c as u32),
        11 => sys_munmap(a, b),
        12 => sys_brk(a),
        25 => sys_mremap(a, b, c, d, e),
        26 => sys_msync(a, b, c as u32 as u64),
        28 => sys_madvise(a, b, c as i32),
        149..=152 => sys_mlock(n, a, b, 0),
        27 => { // mincore: ENOMEM for any page outside a mapping (Mesa and
            // others use it to tell pointers from small integers)
            if a & 0xfff != 0 { return EINVAL; }
            let Some(len) = page_len(b).filter(|l| user_range(a, *l)) else { return ENOMEM };
            let sp = match space() { Ok(s) => s, Err(e) => return e };
            in_pieces(a, a + len, 65536, |from, to| {
                if !covered(&sp, from, to) { return Err(ENOMEM); }
                let mut v = alloc::vec![0u8; ((to - from) >> 12) as usize];
                for (i, x) in v.iter_mut().enumerate() { *x = resident(&sp, from + i as u64 * 4096) as u8; }
                put_bytes(c.wrapping_add((from - a) >> 12), &v)
            })
        }
        _ => ENOSYS,
    }
}

/// Is the page in memory: in the program's tables, or in those of its file?
fn resident(sp: &crate::mm::paging::AddressSpace, at: u64) -> bool {
    if sp.page_info(at, false) >> 63 != 0 { return true; }
    match sp.find_vma(at) {
        Some(Vma { start, backing: Backing::Shm { obj, offset, .. }, .. }) => { let i = (offset + at - start) >> 12; obj.present(i, i).0 != 0 }
        Some(Vma { backing: Backing::File { .. } | Backing::Phys { .. }, .. }) => true,
        _ => false,
    }
}

/// [start, end) in pieces of `pages` pages: the others get their turn in
/// between, and a program that is to end does. `one` leaves nothing locked.
fn in_pieces(start: u64, end: u64, pages: u64, mut one: impl FnMut(u64, u64) -> Result<(), i64>) -> i64 {
    let mut at = start;
    while at < end {
        let to = (at + pages * 0x1000).min(end);
        if let Err(e) = one(at, to) { return e; }
        at = to;
        if at < end {
            crate::cgroup::charge();
            if ending() { return EINTR; }
            crate::arch::smp::breathe();
        }
    }
    0
}

/// Mappings one program can have (vm.max_map_count), as distributions of Linux
/// set it today: what the kernel keeps of each is memory too.
fn too_many(sp: &crate::mm::paging::AddressSpace) -> bool { sp.vmas.lock().len() as i64 > crate::sysctl::knobs::MAX_MAPS.get() }

/// What all programs together may count on (vm.overcommit_memory 2), in bytes.
pub fn commit_limit() -> u64 {
    use crate::sysctl::knobs::{OVERCOMMIT_KBYTES, OVERCOMMIT_RATIO};
    let k = OVERCOMMIT_KBYTES.get() as u64;
    let ram = crate::mm::pmm::stats().0 * 4096;
    (if k != 0 { k.saturating_mul(1024) } else { ram / 100 * OVERCOMMIT_RATIO.get() as u64 }) + crate::mm::swap::stats().0 * 4096
}
/// Is it memory that has to come from somewhere when it is written?
fn counts(m: &Vma) -> bool { m.prot & PROT_WRITE != 0 && !matches!(m.backing, Backing::Phys { .. } | Backing::Shm { shared: true, .. } | Backing::Dev { .. }) }
/// What they count on now.
pub fn committed() -> u64 {
    let mut seen = Vec::new();
    for p in proc::PROCS.lock().values() { if let Some(s) = &p.space { if !seen.iter().any(|x| alloc::sync::Arc::ptr_eq(x, s)) { seen.push(s.clone()); } } }
    seen.iter().map(|s| s.vmas.lock().iter().filter(|m| counts(m)).map(|m| m.end - m.start).sum::<u64>()).sum()
}
/// May `more` bytes be promised (vm.overcommit_memory)?
pub fn promised(more: u64) -> bool {
    match crate::sysctl::knobs::OVERCOMMIT.get() {
        1 => true,
        // never what could not be there with nothing else
        0 => more <= (crate::mm::pmm::stats().0 + crate::mm::swap::stats().0) * 4096,
        _ => committed().saturating_add(more) <= commit_limit(),
    }
}

fn space() -> Result<alloc::sync::Arc<crate::mm::paging::AddressSpace>, i64> { proc::current_space().ok_or(ENOMEM) }

pub(super) fn sys_mmap(addr: u64, len: u64, prot: u32, flags: u64, fd: i64, off: u64) -> i64 {
    if off & 0xfff != 0 { return EINVAL; }
    if flags & MAP_ANON == 0 { if let Err(e) = get_fd(fd as u64) { return e; } }
    if len == 0 { return EINVAL; }
    // shared, private, shared and every flag has to be known, private and may
    // be forgotten (MAP_DROPPABLE: it need not be)
    // (every flag there is, LEGACY_MAP_MASK and MAP_FIXED_NOREPLACE)
    const KNOWN: u64 = 0xfc17_f9f3;
    let flags = match flags & 15 { 1 | 2 => flags, 8 => flags & !15 | 2, 3 => if flags & !KNOWN != 0 { return EOPNOTSUPP } else { flags }, _ => return EINVAL };
    if flags & MAP_GROWSDOWN != 0 && flags & (MAP_ANON | MAP_SHARED) != MAP_ANON { return EINVAL; }
    let len = match len.checked_add(0xfff) { Some(l) => l & !0xfff, None => return ENOMEM };
    if len > 0x0000_4000_0000_0000 { return ENOMEM; }
    // (no offset in the mapping may go round, and none of a file be negative)
    if off.checked_add(len).is_none_or(|e| flags & MAP_ANON == 0 && e > i64::MAX as u64) { return -75; } // EOVERFLOW
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    if too_many(&sp) { return ENOMEM; }
    let prot = prot & (PROT_READ | PROT_WRITE | PROT_EXEC);
    // the name tells mprotect what the mapping may not become: writable if
    // it shares a file opened for reading, executable on a noexec mount
    let mut name = if flags & MAP_ANON != 0 { "anon" } else { "file" };
    let backing = if flags & MAP_ANON != 0 {
        if flags & MAP_SHARED != 0 {
            // shared anonymous memory stays shared with children after fork
            Backing::Shm { obj: alloc::sync::Arc::new(crate::mm::shm::ShmObj::new(len)), offset: 0, shared: true }
        } else { Backing::Anon }
    } else {
        let f = match get_fd(fd as u64) { Ok(f) => f, Err(e) => return e };
        // reading is always needed; writing where the file itself would change
        if !crate::fs::file::may(&f, false) { return EACCES; }
        let writes = f.lock().flags & 3 == 2;
        if flags & MAP_SHARED != 0 && prot & PROT_WRITE != 0 && !writes { return EACCES; }
        let told = crate::fs::fuse::of(&f);
        if let Some(n) = &told {
            // (nobody would tell the program what is written into it)
            if flags & MAP_SHARED != 0 && prot & PROT_WRITE != 0 { return -19; }
            let r = crate::fs::fuse::fill(n);
            if r < 0 { return r; }
        }
        let g = f.lock();
        let nx = g.mount_flags() & crate::fs::mount::NOEXEC != 0;
        if nx && prot & PROT_EXEC != 0 { return EPERM; }
        let read_only = if nx { "shared-ro-nx" } else { "shared-ro" };
        name = if flags & MAP_SHARED != 0 && (!writes || told.is_some()) { read_only } else if nx { "file-nx" } else { "file" };
        match &g.kind {
            FileKind::Node(node) => {
                let k = match &node.inner.lock().kind { Kind::File(_) => 0, Kind::Dev(Device::Fb) => 1, Kind::Dev(Device::Zero) => 2, Kind::Dir(_) => 3, Kind::Shm(_) => 5, Kind::Dev(Device::Snd(_)) => 7, Kind::Dev(Device::Video(_)) => 8, _ => 4 };
                // these have no private copy: what is written is written there
                if matches!(k, 1 | 7 | 8) && !writes { if prot & PROT_WRITE != 0 { return EACCES; } name = read_only; }
                // shared writable mappings of volume files: plain data (volumes write whole files)
                if k == 5 && flags & MAP_SHARED != 0 && prot & PROT_WRITE != 0 && !crate::fs::volume::unpage(&mut node.inner.lock()) { return ENOMEM; }
                let k = if k == 5 && matches!(node.inner.lock().kind, Kind::File(_)) { 0 } else { k };
                // a RAM file mapped shared becomes a shared memory object, so
                // every process mapping it sees the same pages
                let big = |g: &crate::fs::vfs::Inner| matches!(&g.kind, Kind::File(d) if d.len() as u64 >= crate::fs::diskroot::PAGED_MIN);
                if k == 0 && (flags & MAP_SHARED != 0 || { let g = node.inner.lock(); !g.on_disk && g.vol == 0 && big(&g) }) {
                    let mut ng = node.inner.lock();
                    if !ng.on_disk {
                        let obj = match &ng.kind { Kind::File(d) => crate::mm::shm::ShmObj::from_bytes(d), _ => None };
                        match obj { Some(o) => ng.kind = Kind::Shm(alloc::sync::Arc::new(o)), None => return ENOMEM }
                    } else if ng.loaded {
                        // a file on a disk: shared pages are the
                        // page cache, written back by sync/msync
                        crate::fs::diskroot::make_paged(&mut ng);
                    }
                }
                let k = if k == 0 && matches!(node.inner.lock().kind, Kind::Shm(_)) { 5 } else { k };
                let id = if matches!(k, 0 | 5) { super::fs::stat_node(node).id() } else { (0, 0) };
                match k {
                    0 => {
                        crate::mm::paging::name_map(node, &g.path, id);
                        Backing::File { node: node.clone(), offset: off }
                    }
                    5 => {
                        let Kind::Shm(o) = &node.inner.lock().kind else { return EINVAL };
                        if flags & MAP_SHARED != 0 && o.sealed(crate::mm::shm::SEAL_WRITE | crate::mm::shm::SEAL_FUTURE_WRITE) {
                            if prot & PROT_WRITE != 0 { return EPERM; }
                            name = read_only; // and mprotect may not make it so
                        }
                        crate::mm::paging::name_map(o, &g.path, id);
                        Backing::Shm { obj: o.clone(), offset: off, shared: flags & MAP_SHARED != 0 }
                    }
                    1 => match crate::drivers::fbdev::info() {
                        Some(i) => {
                            let (base, end) = crate::drivers::fbdev::pages(&i);
                            if off + len > end - base { return EINVAL; }
                            if prot & PROT_WRITE != 0 {
                                crate::drivers::console::claim_display(crate::proc::with_current(|p| p.tgid));
                            }
                            Backing::Phys { base: base + off, end }
                        }
                        None => return ENODEV,
                    },
                    2 => Backing::Anon,
                    // sound: the PCM's DMA buffer
                    7 => {
                        let d = match node.inner.lock().kind { Kind::Dev(Device::Snd(d)) => d, _ => 0 };
                        match crate::drivers::sound::mmap_obj(d, crate::drivers::drm::key_of(&g), off) {
                            Some(obj) => Backing::Shm { obj, offset: 0, shared: true },
                            None => return -6,
                        }
                    }
                    8 => {
                        let n = match node.inner.lock().kind { Kind::Dev(Device::Video(n)) => n, _ => 0 };
                        match crate::drivers::uvc::mmap_obj(n, crate::drivers::drm::key_of(&g), off) { Some(obj) => Backing::Shm { obj, offset: 0, shared: true }, None => return EINVAL }
                    }
                    _ => return -19,
                }
            }
            FileKind::Snapshot(_) => return -19,
            // the ring of a packet socket
            FileKind::Socket(s) => {
                if off != 0 || flags & MAP_SHARED == 0 { return EINVAL; }
                match crate::net::socket::ring(s, len) { Some(obj) => Backing::Shm { obj, offset: 0, shared: true }, None => return EINVAL }
            }
            FileKind::Dev(d) => {
                if prot & PROT_WRITE != 0 && !writes { return EACCES; }
                name = if !writes { read_only } else if nx { "dev-nx" } else { "dev" };
                match d.mmap(off, len, prot, flags & MAP_SHARED != 0) { Ok(b) => b, Err(e) => return e }
            }
            _ => return -19,
        }
    };
    if prot & PROT_WRITE != 0 && matches!(backing, Backing::Anon | Backing::File { .. } | Backing::Shm { shared: false, .. }) && (flags & MAP_NORESERVE == 0 || crate::sysctl::knobs::OVERCOMMIT.get() == 2) && !promised(len) { return ENOMEM; }
    let lock = flags & MAP_LOCKED != 0 || sp.lock_new.load(core::sync::atomic::Ordering::Relaxed);
    if lock {
        let (most, free) = may_lock();
        if !free && most == 0 && flags & MAP_LOCKED != 0 { return EPERM; }
        if !free && sp.locked_bytes(0, u64::MAX) + len > most { return EAGAIN; }
    }
    let fixed = flags & (MAP_FIXED | MAP_FIXED_NOREPLACE) != 0;
    let start = if fixed {
        if addr & 0xfff != 0 || addr < 0x1000 || !user_range(addr, len) { return EINVAL; }
        if flags & MAP_FIXED_NOREPLACE != 0 && !sp.range_free(addr, addr + len) { return EEXIST; }
        if sp.is_sealed(addr, addr + len) { return EPERM; }
        sp.munmap(addr, addr + len);
        addr
    } else if let Some(a) = addr.checked_add(0xfff).map(|a| a & !0xfff).filter(|&a| addr >= 0x10000 && user_range(a, len) && sp.range_free(a, a + len)
        && (!sp.compat.load(core::sync::atomic::Ordering::Relaxed) || a + len <= 0x1_0000_0000)) {
        a // the wish is granted where there is room
    } else if flags & MAP_32BIT != 0 {
        // MAP_32BIT: the first 2 GiB (Wine and JITs)
        match sp.find_free_in(len, 0x1000_0000, 0x8000_0000) { Some(a) => a, None => return ENOMEM }
    } else {
        match sp.find_free(len) { Some(a) => a, None => return ENOMEM }
    };
    let merge = if sp.merge_new.load(core::sync::atomic::Ordering::Relaxed) && matches!(backing, Backing::Anon) { crate::mm::ksm::MERGE } else { 0 };
    sp.add_vma(Vma { start, end: start + len, prot, backing, name, marks: if flags & MAP_GROWSDOWN != 0 { crate::mm::paging::GROWS } else { 0 } | merge });
    if lock { sp.lock(start, start + len, true); }
    if (lock || flags & MAP_POPULATE != 0) && prot != 0 {
        let mut p = start;
        while p < start + if lock { len } else { len.min(64 << 20) } { if !sp.fault(p, prot & PROT_WRITE != 0) && lock { break; } p += 0x1000; }
    }
    start as i64
}

/// A length rounded up to pages; None if that overflows.
fn page_len(len: u64) -> Option<u64> { len.checked_add(0xfff).map(|l| l & !0xfff) }

pub(super) fn sys_munmap(addr: u64, len: u64) -> i64 {
    if addr & 0xfff != 0 || len == 0 { return EINVAL; }
    let Some(len) = page_len(len) else { return EINVAL };
    // the page tables hold the kernel's half too
    if !user_range(addr, len) { return EINVAL; }
    let s = match space() { Ok(s) => s, Err(e) => return e };
    if s.is_sealed(addr, addr + len) { return EPERM; }
    // (one with a hole in it is two)
    if too_many(&s) && s.find_vma(addr).is_some_and(|m| m.start < addr && m.end > addr + len) { return ENOMEM; }
    // (hundreds of megabytes take long: others get their turn in between)
    let step = (len / 256).max(16 << 20) & !0xfff;
    let mut at = addr;
    while at < addr + len {
        let to = (at + step).min(addr + len);
        s.munmap(at, to);
        at = to;
        if at < addr + len { crate::arch::smp::breathe(); }
    }
    0
}

fn sys_msync(addr: u64, len: u64, flags: u64) -> i64 {
    if addr & 0xfff != 0 || flags & !7 != 0 || flags & 5 == 5 { return EINVAL; }
    let Some(len) = page_len(len) else { return ENOMEM };
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    // MS_INVALIDATE: not of what has to stay
    if flags & 2 != 0 && sp.locked_bytes(addr, addr.saturating_add(len)) != 0 { return EBUSY; }
    if !covered(&sp, addr, addr.saturating_add(len)) { return ENOMEM; }
    if flags & 4 == 0 { return 0; }
    // MS_SYNC: on the disk when this returns
    let files: Vec<_> = sp.vmas.lock().over(addr, addr + len).filter_map(|m| match &m.backing { Backing::Shm { obj, shared: true, .. } if obj.is_paged() => Some(obj.clone()), _ => None }).collect();
    for o in files { let r = crate::fs::diskroot::sync_object(&o); if r < 0 { return r; } }
    0
}

/// Is every page of [start, end) in some mapping?
pub(super) fn covered(sp: &crate::mm::paging::AddressSpace, start: u64, end: u64) -> bool {
    let v = sp.vmas.lock();
    let mut at = start;
    for m in v.over(start, end) {
        if m.start > at { break; }
        at = m.end;
    }
    at >= end
}

/// What may still be locked: RLIMIT_MEMLOCK, and whether it does not count.
fn may_lock() -> (u64, bool) { proc::with_current(|p| (p.limits[8].0, p.capable(CAP_IPC_LOCK))) }
const CAP_IPC_LOCK: u32 = 14;

/// Bring [from, to) into memory, as far as it can be had.
fn populate(sp: &crate::mm::paging::AddressSpace, from: u64, to: u64) {
    let parts: Vec<(u64, u64, bool)> = sp.vmas.lock().over(from, to).filter(|m| m.prot & 7 != 0).map(|m| (m.start.max(from), m.end.min(to), m.prot & PROT_WRITE != 0 && !matches!(m.backing, Backing::Shm { shared: true, .. }))).collect();
    for (a, b, w) in parts { in_pieces(a, b, 256, |a, b| { for p in (a..b).step_by(0x1000) { if !sp.fault(p, w) { return Err(-14); } } Ok(()) }); }
}

/// mlock, munlock, mlockall, munlockall, mlock2: what does not go to swap.
pub fn sys_mlock(n: u64, a: u64, len: u64, flags: u32) -> i64 {
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    let (most, free) = may_lock();
    match n {
        151 => { // MCL_CURRENT 1, MCL_FUTURE 2, MCL_ONFAULT 4
            let f = a as u32;
            if f == 0 || f & !7 != 0 || f == 4 { return EINVAL; }
            if !free && most == 0 { return EPERM; }
            let all: Vec<(u64, u64)> = sp.vmas.lock().iter().map(|m| (m.start, m.end)).collect();
            if f & 1 != 0 && !free && all.iter().map(|r| r.1 - r.0).sum::<u64>() > most { return ENOMEM; }
            sp.lock_new.store(f & 2 != 0, core::sync::atomic::Ordering::Relaxed);
            if f & 1 != 0 {
                for r in &all { sp.lock(r.0, r.1, true); }
                if f & 4 == 0 { for r in all { populate(&sp, r.0, r.1); } }
            }
            0
        }
        152 => { sp.lock_new.store(false, core::sync::atomic::Ordering::Relaxed); sp.locked.lock().clear(); 0 }
        _ => {
            if n == 149 && !free && most == 0 { return EPERM; }
            let from = a & !0xfff;
            let Some(to) = page_len(len.saturating_add(a & 0xfff)).and_then(|l| from.checked_add(l)) else { return EINVAL };
            if from == to { return 0; }
            if n == 149 && !free && sp.locked_bytes(0, u64::MAX) - sp.locked_bytes(from, to) + (to - from) > most { return ENOMEM; }
            if !user_range(from, to - from) || !covered(&sp, from, to) { return ENOMEM; }
            sp.lock(from, to, n == 149);
            if n == 149 && flags & 1 == 0 { populate(&sp, from, to); } // MLOCK_ONFAULT
            0
        }
    }
}

fn sys_madvise(addr: u64, len: u64, advice: i32) -> i64 { match space() { Ok(sp) => advise(&sp, addr, len, advice), Err(e) => e } }

/// madvise in address space `sp`.
pub(super) fn advise(sp: &alloc::sync::Arc<crate::mm::paging::AddressSpace>, addr: u64, len: u64, advice: i32) -> i64 {
    match advice {
        // normal, random, sequential, willneed; free, remove, dontfork,
        // dofork, (un)mergeable, (no)hugepage, dontdump, dodump; cold,
        // pageout, populate, dontneed of locked pages; guards are not there
        0..=4 | 8..=25 | 102 | 103 => {}
        // broken memory, for tests
        100 | 101 => if !super::capable(crate::proc::cred::CAP_SYS_ADMIN) { return super::EPERM; }
        _ => return EINVAL,
    }
    if addr & 0xfff != 0 { return EINVAL; }
    let Some(len) = page_len(len) else { return EINVAL };
    if len == 0 { return 0; }
    if !user_range(addr, len) { return ENOMEM; }
    let end = addr + len;
    // (what is mapped is done even if there are gaps)
    let gaps = !covered(sp, addr, end);
    // what is sealed and cannot be written is not emptied either
    if matches!(advice, 4 | 8 | 9) && sp.is_sealed(addr, end) && sp.vmas.lock().over(addr, end).any(|m| m.prot & PROT_WRITE == 0 && matches!(m.backing, Backing::Anon)) { return EPERM; }
    use crate::mm::paging::{NODUMP, NOFORK, WIPE};
    if matches!(advice, 4 | 8 | 9) && sp.locked_bytes(addr, end) != 0 { return EINVAL; }
    match advice {
        10 => sp.vmas.lock().mark(addr, end, NOFORK, 0),
        11 => sp.vmas.lock().mark(addr, end, 0, NOFORK),
        12 => { sp.vmas.lock().mark(addr, end, crate::mm::ksm::MERGE, 0); sp.merges.store(true, core::sync::atomic::Ordering::Relaxed); }
        13 => { sp.vmas.lock().mark(addr, end, 0, crate::mm::ksm::MERGE); crate::mm::ksm::part(sp, addr, end); }
        // guard pages: nothing is there, and nobody may touch them
        102 => {
            if sp.vmas.lock().over(addr, end).any(|m| matches!(m.backing, Backing::Phys { .. } | Backing::Dev { .. })) { return EINVAL; }
            sp.unmap_pages(addr, end - addr);
            sp.traps.lock().set(addr, end, crate::mm::paging::Trap::Guard);
            sp.trapped.store(true, core::sync::atomic::Ordering::Relaxed);
        }
        103 => sp.traps.lock().cut(addr, end, |t| t == crate::mm::paging::Trap::Guard),
        100 => {
            sp.unmap_pages(addr, end - addr);
            sp.traps.lock().set(addr, end, crate::mm::paging::Trap::Broken);
            sp.trapped.store(true, core::sync::atomic::Ordering::Relaxed);
        }
        // (its pages move elsewhere: they are as good as before)
        101 => {}
        16 => sp.vmas.lock().mark(addr, end, NODUMP, 0),
        17 => sp.vmas.lock().mark(addr, end, 0, NODUMP),
        18 => {
            let mut v = sp.vmas.lock();
            if v.over(addr, end).any(|m| !matches!(m.backing, Backing::Anon)) { return EINVAL; }
            v.mark(addr, end, WIPE, 0);
        }
        19 => sp.vmas.lock().mark(addr, end, 0, WIPE),
        // the next access finds zeros, or the file again; FREE may keep the
        // content for a while but need not
        4 | 8 | 24 => {
            let anon_only = advice == 8;
            let parts: Vec<(u64, u64)> = {
                let v = sp.vmas.lock();
                if anon_only && v.over(addr, end).any(|m| !matches!(m.backing, Backing::Anon)) { return EINVAL; }
                v.over(addr, end).filter(|m| !matches!(m.backing, Backing::Phys { .. } | Backing::Dev { .. })).map(|m| (m.start.max(addr), m.end.min(end))).collect()
            };
            for (s, e) in parts { sp.unmap_pages(s, e - s); }
        }
        // a hole in the shared memory itself
        9 => {
            let parts: Vec<_> = {
                let v = sp.vmas.lock();
                let mut out = Vec::new();
                for m in v.over(addr, end) {
                    let Backing::Shm { obj, offset, shared: true } = &m.backing else { return EINVAL };
                    if m.prot & PROT_WRITE == 0 { return EACCES; }
                    let s = m.start.max(addr);
                    out.push((obj.clone(), offset + s - m.start, m.end.min(end) - s));
                }
                out
            };
            for (o, off, n) in parts { if !o.zero(off, n) { return -5; } }
        }
        22 | 23 => {
            return in_pieces(addr, end, 512, |from, to| {
                for p in (from..to).step_by(0x1000) { if !sp.fault(p, advice == 23) { return Err(if sp.find_vma(p).is_some() { -14 } else { ENOMEM }); } }
                Ok(())
            });
        }
        _ => {}
    }
    if gaps { ENOMEM } else { 0 }
}

fn sys_mprotect(addr: u64, len: u64, prot: u32) -> i64 {
    if addr & 0xfff != 0 { return EINVAL; }
    if len == 0 { return 0; }
    let Some(len) = page_len(len) else { return ENOMEM };
    if !user_range(addr, len) { return ENOMEM; }
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    if sp.is_sealed(addr, addr + len) { return EPERM; }
    if too_many(&sp) { return ENOMEM; }
    if prot & (PROT_WRITE | PROT_EXEC) != 0 && sp.vmas.lock().over(addr, addr + len).any(|m| prot & PROT_WRITE != 0 && m.name.starts_with("shared-ro") || prot & PROT_EXEC != 0 && m.name.ends_with("-nx")) { return EACCES; }
    // memory that becomes the program's own has to be there (vm.overcommit_memory)
    if prot & PROT_WRITE != 0 && crate::sysctl::knobs::OVERCOMMIT.get() != 1 {
        let more: u64 = sp.vmas.lock().over(addr, addr + len).filter(|m| m.prot & PROT_WRITE == 0 && matches!(m.backing, Backing::Anon | Backing::File { .. } | Backing::Shm { shared: false, .. })).map(|m| m.end.min(addr + len) - m.start.max(addr)).sum();
        if more != 0 && !promised(more) { return ENOMEM; }
    }
    // grow the heap VMA's tail case: mprotect on unmapped memory is ENOMEM
    if sp.mprotect(addr, addr + len, prot & 7) { 0 } else { ENOMEM }
}

fn sys_mremap(old: u64, old_len: u64, new_len: u64, flags: u64, new_addr: u64) -> i64 {
    if old & 0xfff != 0 || new_len == 0 { return EINVAL; }
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    let (Some(old_len), Some(new_len)) = (page_len(old_len), page_len(new_len)) else { return EINVAL };
    if !user_range(old, old_len) || !user_range(0, new_len) { return EINVAL; }
    if flags & 2 != 0 && (new_addr & 0xfff != 0 || new_addr < 0x1000 || !user_range(new_addr, new_len)) { return EINVAL; }
    if sp.is_sealed(old, old + old_len.max(1)) || flags & 2 != 0 && sp.is_sealed(new_addr, new_addr + new_len) { return EPERM; }
    if too_many(&sp) { return ENOMEM; }
    let Some(vma) = sp.find_vma(old) else { return -14 };
    // MAYMOVE, FIXED, DONTUNMAP: the last two only with the first, and the
    // last one only at the same size
    if flags & !7 != 0 || flags & 6 != 0 && flags & 1 == 0 || flags & 4 != 0 && old_len != new_len { return EINVAL; }
    let stays = flags & 4 != 0;
    if flags & 2 != 0 && new_addr < old + old_len && new_addr + new_len > old { return EINVAL; }
    let mut old_len = old_len;
    if new_len <= old_len {
        if new_len < old_len { sp.munmap(old + new_len, old + old_len); }
        if flags & 6 == 0 { return old as i64; }
        old_len = new_len;
    }
    // one mapping only, and the whole of what is to move
    if old_len == 0 || vma.end < old + old_len { return -14; }
    let mut nv = vma.tail(old);
    if new_len > old_len {
        if counts(&vma) && !promised(new_len - old_len) { return ENOMEM; }
        match &nv.backing {
            // a device gave these pages and no more
            Backing::Phys { .. } | Backing::Dev { .. } => return -14,
            Backing::File { offset, .. } | Backing::Shm { offset, .. } if offset.checked_add(new_len).is_none_or(|e| e > i64::MAX as u64) => return EINVAL,
            _ => {}
        }
    }
    // try to grow in place
    if flags & 6 == 0 && vma.end == old + old_len && user_range(old, new_len) && sp.range_free(old + old_len, old + new_len) {
        sp.grow_vma(vma.start, old + new_len);
        return old as i64;
    }
    if flags & 1 == 0 { return ENOMEM; } // MREMAP_MAYMOVE
    let dst = if flags & 2 != 0 { sp.munmap(new_addr, new_addr + new_len); new_addr } else {
        match sp.find_free(new_len) { Some(a) => a, None => return ENOMEM }
    };
    nv.start = dst; nv.end = dst + new_len;
    sp.add_vma(nv);
    if !sp.move_pages(old, dst, old_len) { sp.munmap(dst, dst + new_len); return ENOMEM; }
    // (DONTUNMAP: the old place is there, and empty)
    if !stays { sp.munmap(old, old + old_len); }
    dst as i64
}

fn sys_brk(addr: u64) -> i64 {
    use core::sync::atomic::Ordering::Relaxed;
    let Ok(sp) = space() else { return 0 };
    let (start, cur) = (sp.brk[0].load(Relaxed), sp.brk[1].load(Relaxed));
    if addr < start || addr > start + (1 << 36) || !user_range(addr, 0x1000) || sp.compat.load(Relaxed) && addr > 0xffff_0000 { return cur as i64; }
    let (old_end, new_end) = (cur.next_multiple_of(0x1000), addr.next_multiple_of(0x1000));
    if new_end > old_end {
        if !sp.range_free(old_end, new_end) || !promised(new_end - old_end) || new_end - start > proc::with_current(|p| p.limits[2].0) { return cur as i64; }
        let mut v = sp.vmas.lock();
        match v.ending_at(old_end).filter(|m| m.name == "heap" && m.prot == PROT_READ | PROT_WRITE).map(|m| m.start) {
            Some(h) => v.grow(h, new_end),
            None => { drop(v); sp.add_vma(Vma { start: old_end, end: new_end, prot: PROT_READ | PROT_WRITE, backing: Backing::Anon, name: "heap", marks: 0 }); }
        }
    } else if new_end < old_end { if sp.is_sealed(new_end, old_end) { return cur as i64; } sp.munmap(new_end, old_end); }
    sp.brk[1].store(addr, Relaxed);
    addr as i64
}
