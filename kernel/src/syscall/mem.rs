//! Memory management system calls: mmap family and brk.
use super::*;
use crate::fs::file::FileKind;
use crate::fs::vfs::{Device, Kind};
use crate::mm::paging::{user_range, Backing, Vma, PROT_EXEC, PROT_READ, PROT_WRITE};

const MAP_SHARED: u64 = 1;
const MAP_FIXED: u64 = 0x10;
const MAP_ANON: u64 = 0x20;
const MAP_POPULATE: u64 = 0x8000;
const MAP_32BIT: u64 = 0x40;
const MAP_FIXED_NOREPLACE: u64 = 0x100000;

pub fn dispatch(_tf: &mut TrapFrame, n: u64, a: u64, b: u64, c: u64, d: u64, e: u64, f: u64) -> i64 {
    match n {
        9 => sys_mmap(a, b, c as u32, d, e as i64, f),
        10 => sys_mprotect(a, b, c as u32),
        11 => sys_munmap(a, b),
        12 => sys_brk(a),
        25 => sys_mremap(a, b, c, d, e),
        26 => sys_msync(a, b, c as u32 as u64),
        28 => sys_madvise(a, b, c as i32),
        149..=152 => sys_mlock(n, a, b),
        27 => { // mincore: ENOMEM for any page outside a mapping (Mesa and
            // others use it to tell pointers from small integers), else resident
            if a & 0xfff != 0 { return EINVAL; }
            let pages = ((b + 0xfff) / 0x1000) as usize;
            let sp = match space() { Ok(s) => s, Err(e) => return e };
            let mapped = {
                let vmas = sp.vmas.lock();
                (0..pages as u64).all(|i| vmas.at(a + i * 0x1000).is_some())
            };
            if !mapped { return ENOMEM; }
            match uslice_mut(c, pages) { Ok(s) => { s.fill(1); 0 } Err(e) => e }
        }
        _ => ENOSYS,
    }
}

fn space() -> Result<alloc::sync::Arc<crate::mm::paging::AddressSpace>, i64> { proc::current_space().ok_or(ENOMEM) }

pub(super) fn sys_mmap(addr: u64, len: u64, prot: u32, flags: u64, fd: i64, off: u64) -> i64 {
    if len == 0 || off & 0xfff != 0 { return EINVAL; }
    let len = match len.checked_add(0xfff) { Some(l) => l & !0xfff, None => return ENOMEM };
    if len > 0x0000_4000_0000_0000 { return ENOMEM; }
    let sp = match space() { Ok(s) => s, Err(e) => return e };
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
        let g = f.lock();
        let nx = g.at.as_ref().is_some_and(|a| a.last().mnt.flags() & crate::fs::mount::NOEXEC != 0);
        if nx && prot & PROT_EXEC != 0 { return EPERM; }
        name = match (flags & MAP_SHARED != 0 && g.flags & 3 == 0, nx) { (true, false) => "shared-ro", (true, true) => "shared-ro-nx", (false, true) => "file-nx", _ => "file" };
        match &g.kind {
            FileKind::Node(node) => {
                let k = match &node.inner.lock().kind { Kind::File(_) => 0, Kind::Dev(Device::Fb) => 1, Kind::Dev(Device::Zero) => 2, Kind::Dir(_) => 3, Kind::Shm(_) => 5, Kind::Dev(Device::Dri) => 6, Kind::Dev(Device::Snd(_)) => 7, Kind::Dev(Device::Video(_)) => 8, _ => 4 };
                if (k == 0 || k == 5) && g.flags & 3 == 1 { return EACCES; }
                if (k == 0 || k == 5) && flags & MAP_SHARED != 0 && prot & PROT_WRITE != 0 && g.flags & 3 == 0 { return EACCES; }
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
                match k {
                    0 => {
                        crate::mm::paging::name_map(node, &g.path);
                        Backing::File { node: node.clone(), offset: off }
                    }
                    5 => {
                        let Kind::Shm(o) = &node.inner.lock().kind else { return EINVAL };
                        if flags & MAP_SHARED != 0 && o.sealed(crate::mm::shm::SEAL_WRITE | crate::mm::shm::SEAL_FUTURE_WRITE) {
                            if prot & PROT_WRITE != 0 { return EPERM; }
                            name = "shared-ro"; // and mprotect may not make it so
                        }
                        crate::mm::paging::name_map(o, &g.path);
                        Backing::Shm { obj: o.clone(), offset: off, shared: flags & MAP_SHARED != 0 }
                    }
                    1 => match crate::drivers::fbdev::info() {
                        Some(i) => {
                            if prot & PROT_WRITE != 0 && flags & MAP_SHARED != 0 {
                                crate::drivers::console::claim_display(crate::proc::with_current(|p| p.tgid));
                            }
                            Backing::Phys { base: i.phys + off }
                        }
                        None => return ENODEV,
                    },
                    2 => Backing::Anon,
                    // DRM dumb buffer: shared pages the scanout copies from
                    6 => match crate::drivers::drm::mmap_obj(off) {
                        Some(obj) => Backing::Shm { obj, offset: off & 0xffff_ffff, shared: true },
                        None => return EINVAL,
                    },
                    // sound: the PCM's DMA buffer
                    7 => {
                        let d = match node.inner.lock().kind { Kind::Dev(Device::Snd(d)) => d, _ => 0 };
                        match crate::drivers::sound::mmap_obj(d, off) {
                            Some(obj) => Backing::Shm { obj, offset: 0, shared: true },
                            None => return -6,
                        }
                    }
                    8 => {
                        let n = match node.inner.lock().kind { Kind::Dev(Device::Video(n)) => n, _ => 0 };
                        match crate::drivers::uvc::mmap_obj(n, off) { Some(obj) => Backing::Shm { obj, offset: 0, shared: true }, None => return EINVAL }
                    }
                    _ => return -19,
                }
            }
            FileKind::Snapshot(_) => return -19,
            FileKind::Dev(d) => {
                if g.flags & 3 == 0 && flags & MAP_SHARED != 0 && prot & PROT_WRITE != 0 { return EACCES; }
                name = "dev";
                match d.mmap(off, len, prot, flags & MAP_SHARED != 0) { Ok(b) => b, Err(e) => return e }
            }
            _ => return -19,
        }
    };
    let fixed = flags & (MAP_FIXED | MAP_FIXED_NOREPLACE) != 0;
    let start = if fixed {
        if addr & 0xfff != 0 || addr < 0x1000 || !user_range(addr, len) { return EINVAL; }
        if flags & MAP_FIXED_NOREPLACE != 0 && !sp.range_free(addr, addr + len) { return EEXIST; }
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
    sp.add_vma(Vma { start, end: start + len, prot, backing, name });
    if flags & MAP_POPULATE != 0 && prot != 0 {
        let mut p = start;
        while p < start + len.min(64 << 20) { sp.fault(p, prot & PROT_WRITE != 0); p += 0x1000; }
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
    if !covered(&sp, addr, addr.saturating_add(len)) { return ENOMEM; }
    if flags & 4 == 0 { return 0; }
    // MS_SYNC: on the disk when this returns
    let files: Vec<_> = sp.vmas.lock().over(addr, addr + len).filter_map(|m| match &m.backing { Backing::Shm { obj, shared: true, .. } if obj.is_paged() => Some(obj.clone()), _ => None }).collect();
    for o in files { let r = crate::fs::diskroot::sync_object(&o); if r < 0 { return r; } }
    0
}

/// Is every page of [start, end) in some mapping?
fn covered(sp: &crate::mm::paging::AddressSpace, start: u64, end: u64) -> bool {
    let v = sp.vmas.lock();
    let mut at = start;
    for m in v.over(start, end) {
        if m.start > at { break; }
        at = m.end;
    }
    at >= end
}

/// mlock, munlock, mlockall, munlockall: what does not go to swap.
pub fn sys_mlock(n: u64, a: u64, len: u64) -> i64 {
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    let mut l = sp.locked.lock();
    let (from, to) = (a & !0xfff, (a.saturating_add(len)).saturating_add(0xfff) & !0xfff);
    match n {
        151 => { l.clear(); l.push((0, u64::MAX)); }
        152 => l.clear(),
        _ if from >= to => {}
        _ => {
            let mut v: Vec<(u64, u64)> = l.iter().flat_map(|r| [(r.0, r.1.min(from)), (r.0.max(to), r.1)]).filter(|r| r.0 < r.1).collect();
            if n == 149 { v.push((from, to)); }
            // (touching neighbours become one, or many small locks would add up)
            v.sort_unstable();
            l.clear();
            for r in v { match l.last_mut() { Some(p) if p.1 >= r.0 => p.1 = p.1.max(r.1), _ => l.push(r) } }
        }
    }
    0
}

fn sys_madvise(addr: u64, len: u64, advice: i32) -> i64 {
    match advice {
        // normal, random, sequential, willneed; free, remove, dontfork,
        // dofork, (un)mergeable, (no)hugepage, dontdump, dodump; cold,
        // pageout, populate. WIPEONFORK is not among them: who asks (key
        // generators) must know that it does not happen
        0..=4 | 8..=17 | 20..=23 => {}
        _ => return EINVAL,
    }
    if addr & 0xfff != 0 { return EINVAL; }
    let Some(len) = page_len(len) else { return EINVAL };
    if len == 0 { return 0; }
    if !user_range(addr, len) { return ENOMEM; }
    let end = addr + len;
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    // (what is mapped is done even if there are gaps)
    let gaps = !covered(&sp, addr, end);
    match advice {
        // the next access finds zeros, or the file again; FREE may keep the
        // content for a while but need not
        4 | 8 => {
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
            let mut p = addr;
            while p < end { if !sp.fault(p, advice == 23) { return if sp.find_vma(p).is_some() { -14 } else { ENOMEM }; } p += 0x1000; }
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
    if prot & (PROT_WRITE | PROT_EXEC) != 0 && sp.vmas.lock().over(addr, addr + len).any(|m| (prot & PROT_WRITE != 0 && m.name.starts_with("shared-ro") || prot & PROT_EXEC != 0 && m.name.ends_with("-nx"))) { return EACCES; }
    // grow the heap VMA's tail case: mprotect on unmapped memory is ENOMEM
    if sp.mprotect(addr, addr + len, prot & 7) { 0 } else { ENOMEM }
}

fn sys_mremap(old: u64, old_len: u64, new_len: u64, flags: u64, new_addr: u64) -> i64 {
    if old & 0xfff != 0 || new_len == 0 { return EINVAL; }
    let sp = match space() { Ok(s) => s, Err(e) => return e };
    let (Some(old_len), Some(new_len)) = (page_len(old_len), page_len(new_len)) else { return EINVAL };
    if !user_range(old, old_len) || !user_range(0, new_len) { return EINVAL; }
    if flags & 2 != 0 && (new_addr & 0xfff != 0 || new_addr < 0x1000 || !user_range(new_addr, new_len)) { return EINVAL; }
    let Some(vma) = sp.find_vma(old) else { return -14 };
    if flags & !3 != 0 || flags & 3 == 2 { return EINVAL; } // (MREMAP_DONTUNMAP is not supported)
    if flags & 2 != 0 && new_addr < old + old_len && new_addr + new_len > old { return EINVAL; }
    let mut old_len = old_len;
    if new_len <= old_len {
        if new_len < old_len { sp.munmap(old + new_len, old + old_len); }
        if flags & 2 == 0 { return old as i64; }
        old_len = new_len;
    }
    // one mapping only, and the whole of what is to move
    if old_len == 0 || vma.end < old + old_len { return -14; }
    // try to grow in place
    if flags & 2 == 0 && vma.end == old + old_len && user_range(old, new_len) && sp.range_free(old + old_len, old + new_len) {
        sp.grow_vma(vma.start, old + new_len);
        return old as i64;
    }
    if flags & 1 == 0 { return ENOMEM; } // MREMAP_MAYMOVE
    let dst = if flags & 2 != 0 { sp.munmap(new_addr, new_addr + new_len); new_addr } else {
        match sp.find_free(new_len) { Some(a) => a, None => return ENOMEM }
    };
    let mut nv = vma.clone();
    if let Backing::File { offset, .. } | Backing::Shm { offset, .. } | Backing::Dev { offset, .. } = &mut nv.backing { *offset += old - vma.start; }
    nv.start = dst; nv.end = dst + new_len;
    sp.add_vma(nv);
    if !sp.move_pages(old, dst, old_len) { sp.munmap(dst, dst + new_len); return ENOMEM; }
    sp.munmap(old, old + old_len);
    dst as i64
}

fn sys_brk(addr: u64) -> i64 {
    use core::sync::atomic::Ordering::Relaxed;
    let Ok(sp) = space() else { return 0 };
    let (start, cur) = (sp.brk[0].load(Relaxed), sp.brk[1].load(Relaxed));
    if addr < start || addr > start + (1 << 36) || !user_range(addr, 0x1000) || sp.compat.load(Relaxed) && addr > 0xffff_0000 { return cur as i64; }
    let (old_end, new_end) = (cur.next_multiple_of(0x1000), addr.next_multiple_of(0x1000));
    if new_end > old_end {
        if !sp.range_free(old_end, new_end) { return cur as i64; }
        let mut v = sp.vmas.lock();
        match v.ending_at(old_end).filter(|m| m.name == "heap" && m.prot == PROT_READ | PROT_WRITE).map(|m| m.start) {
            Some(h) => v.grow(h, new_end),
            None => { drop(v); sp.add_vma(Vma { start: old_end, end: new_end, prot: PROT_READ | PROT_WRITE, backing: Backing::Anon, name: "heap" }); }
        }
    } else if new_end < old_end { sp.munmap(new_end, old_end); }
    sp.brk[1].store(addr, Relaxed);
    addr as i64
}
