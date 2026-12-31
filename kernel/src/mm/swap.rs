//! Swap: private pages of programs that nobody has used for a while go to a
//! partition or a file when memory is short, and come back at the next access.
//!
//! A page that is away has a page table entry without P and with `SWP`; where
//! its address was is the area and the page in it. After a fork both sides
//! have the entry: every use of a page is counted (`Area::map`).
//!
//! After a fork two programs have the same page until one writes. Such a page
//! goes when all who have it are found at the same address (`holders`), at once.
//!
//! What is chosen goes by the processor's "accessed" bit: pages that have it
//! lose it, pages that have not go (a clock hand over all programs). Pages
//! with other users (page cache, shared memory, memory a device works with) stay. A system call may hold the address of a page of
//! its own program, so only a page fault or the beginning of a system call
//! takes pages of the current one (`own`).
use super::pte::Pte;
use super::paging::{table, AddressSpace, A, ADDR, COW, DEV, NOFREE, P, PS, SHM, SWP};
use super::{phys_to_virt, pmm, PAGE_SIZE};
use crate::drivers::block;
use crate::fs::vfs::{Device, Kind, Node};
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};
use spin::Mutex;

/// Consecutive pages from `first` on lie on the device from byte `at` on.
pub struct Extent { pub first: u32, pub at: u64, pub pages: u32 }

struct Area { dev: usize, path: String, node: Option<Arc<Node>>, prio: i32, pages: u32, map: Vec<u16>, next: u32, used: u32, ext: Vec<Extent>, closing: bool }

const MAX_AREAS: usize = 32;
static AREAS: Mutex<Vec<Option<Area>>> = Mutex::new(Vec::new());
/// How many there are, those that are being given up too (`TOTAL` is without).
static COUNT: AtomicU64 = AtomicU64::new(0);
static TOTAL: AtomicU64 = AtomicU64::new(0);
static USED: AtomicU64 = AtomicU64::new(0);
/// Pages written at once.
pub const BATCH: usize = 64;
static BUFFER: Mutex<Vec<u8>> = Mutex::new(Vec::new());
/// Where the hand stands: a page table and an address.
static HAND: Mutex<(u64, u64)> = Mutex::new((0, 0));

pub fn stats() -> (u64, u64) { (TOTAL.load(Relaxed), USED.load(Relaxed)) }
fn split(e: u64) -> (usize, u32) { let n = (e & ADDR) >> 12; ((n >> 32) as usize, n as u32) }

impl Area {
    fn place(&self, page: u32) -> Option<(u64, u32)> {
        let x = &self.ext[self.ext.partition_point(|x| x.first <= page).checked_sub(1)?];
        let k = page - x.first;
        (k < x.pages).then(|| (x.at + k as u64 * PAGE_SIZE, x.pages - k))
    }
    /// Up to `n` free pages that lie together on the disk.
    fn take(&mut self, n: usize) -> Option<(u32, usize)> {
        if self.closing || self.used + 1 >= self.pages { return None; }
        for (from, to) in [(self.next.max(1), self.pages), (1, self.next.min(self.pages))] {
            let mut p = from;
            while p < to {
                if self.map[p as usize] != 0 { p += 1; continue; }
                let Some((_, left)) = self.place(p) else { p += 1; continue };
                let mut k = 1;
                while k < n && k < left as usize && p + (k as u32) < to && self.map[p as usize + k] == 0 { k += 1; }
                self.next = p + k as u32;
                return Some((p, k));
            }
        }
        None
    }
}

/// One more page table has the entry `e`.
pub fn share(e: u64) {
    let (a, p) = split(e);
    if let Some(Some(a)) = AREAS.lock().get_mut(a) { a.map[p as usize] = a.map[p as usize].saturating_add(1); }
}

/// One less.
pub fn free(e: u64) {
    let (a, p) = split(e);
    if let Some(Some(a)) = AREAS.lock().get_mut(a) {
        let n = &mut a.map[p as usize];
        // (a count that was full is not known any more: the page stays taken)
        if *n == 0 || *n == u16::MAX { return; }
        *n -= 1;
        if *n == 0 { a.used -= 1; USED.fetch_sub(1, Relaxed); }
    }
}

/// The page of entry `e` is read into the frame `f`.
pub fn read(e: u64, f: u64) -> bool {
    let (a, p) = split(e);
    let Some((dev, at)) = AREAS.lock().get(a).and_then(|a| a.as_ref()).and_then(|a| Some((a.dev, a.place(p)?.0))) else { return false };
    let ok = block::read(dev, at, unsafe { core::slice::from_raw_parts_mut(phys_to_virt(f), PAGE_SIZE as usize) }) == PAGE_SIZE as i64;
    if !ok { crate::klog!("\x1b[31mswap: cannot read a page back from {}\x1b[0m", block::name(dev)); }
    ok
}

/// The page at `addr` of `space` comes back, with up to seven around it that
/// went together, while the other processors use the kernel: the caller holds
/// nothing. False: it is not away.
pub fn bring(space: &AddressSpace, m: &super::paging::Vma, addr: u64) -> bool {
    use super::paging::{entry, prot_flags};
    let away = |a: u64| entry(space.pml4, a).map(|p| unsafe { p.get() }).filter(|e| *e & (P | SWP) == SWP);
    let Some(first) = away(addr) else { return false };
    let (area, slot) = split(first);
    let near = addr & !0x7fff;
    let mut list: Vec<(u64, u64, u64)> = Vec::new(); // address, entry, frame
    // (none: the fault itself sees to it)
    let Some(f) = pmm::alloc().or_else(|| frame(true)) else { return false };
    crate::cgroup::page();
    list.push((addr, first, f));
    for a in (near..near + 0x8000).step_by(PAGE_SIZE as usize) {
        if a == addr || a < m.start || a >= m.end || pmm::short() { continue; }
        let Some(e) = away(a) else { continue };
        if split(e).0 != area || split(e).1.abs_diff(slot) > 16 { continue; }
        let Some(f) = pmm::alloc() else { break };
        crate::cgroup::page();
        list.push((a, e, f));
    }
    // their places stay theirs until they are here (nobody else writes there)
    for x in &list { share(x.1); }
    let mut runs: Vec<(usize, u64, usize)> = Vec::new();
    let dev = { let g = AREAS.lock(); g.get(area).and_then(|a| a.as_ref()).map(|a| { for (k, x) in list.iter().enumerate() { if let Some((at, _)) = a.place(split(x.1).1) { runs.push((k * PAGE_SIZE as usize, at, PAGE_SIZE as usize)); } } a.dev }) };
    runs.sort_unstable_by_key(|r| r.1);
    let ok = dev.is_some_and(|dev| runs.len() == list.len() && {
        let list = &list[..];
        block::read_unlocked(dev, &runs, &mut || (), &mut |at, d| {
            let mut done = 0;
            while done < d.len() {
                let (k, o) = ((at + done) / PAGE_SIZE as usize, (at + done) % PAGE_SIZE as usize);
                let n = (PAGE_SIZE as usize - o).min(d.len() - done);
                unsafe { core::ptr::copy_nonoverlapping(d.as_ptr().add(done), phys_to_virt(list[k].2).add(o), n); }
                done += n;
            }
        })
    });
    for (a, e, f) in list {
        let prot = space.find_vma(a).map(|m| m.prot);
        match (prot, entry(space.pml4, a)) {
            (Some(prot), Some(p)) if ok && unsafe { p.get() } == e => { space.set_pte(p, f | prot_flags(prot) | P); free(e); }
            _ => pmm::free(f),
        }
        free(e);
    }
    true
}

/// A page to write: its entry, and those of the others who have it, with whose
/// they are.
struct Out { pte: *mut Pte, more: Vec<(*mut Pte, usize)> }

/// The pages of `list` go out. How many did.
fn write(sp: &AddressSpace, all: &[Arc<AddressSpace>], list: &[Out]) -> usize {
    let mut done = 0;
    while done < list.len() {
        let (dev, at, first) = {
            let mut g = AREAS.lock();
            let mut order: Vec<usize> = (0..g.len()).filter(|i| g[*i].is_some()).collect();
            order.sort_by_key(|i| -g[*i].as_ref().map_or(0, |a| a.prio));
            let Some((i, (p, n))) = order.into_iter().find_map(|i| Some((i, g[i].as_mut()?.take((list.len() - done).min(BATCH))?))) else { return done };
            let Some(a) = g[i].as_mut() else { return done };
            for k in 0..n { a.map[p as usize + k] = 1 + list[done + k].more.len() as u16; }
            a.used += n as u32;
            USED.fetch_add(n as u64, Relaxed);
            let Some((at, _)) = a.place(p) else { return done };
            (a.dev, at, ((i as u64) << 32 | p as u64, n))
        };
        let (slot, n) = first;
        // nobody can change the pages any more; then they are written
        let old: Vec<u64> = list[done..done + n].iter().enumerate().map(|(k, p)| {
            let o = unsafe { (*p.pte).get() };
            let swp = (slot + k as u64) << 12 | SWP;
            unsafe {
                sp.set_pte(&mut *p.pte, swp);
                for &(m_pte, idx) in &p.more {
                    all[idx].set_pte(&mut *m_pte, swp);
                }
            }
            o
        }).collect();
        sp.flush();
        let mut others: Vec<usize> = list[done..done + n].iter().flat_map(|p| p.more.iter().map(|m| m.1)).collect();
        others.sort_unstable();
        others.dedup();
        for i in others { all[i].flush(); }
        let mut b = BUFFER.lock();
        for (k, o) in old.iter().enumerate() { unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(o & ADDR), b.as_mut_ptr().add(k * PAGE_SIZE as usize), PAGE_SIZE as usize); } }
        let len = n * PAGE_SIZE as usize;
        let ok = block::write(dev, at, &b[..len]) == len as i64;
        drop(b);
        if !ok {
            crate::klog!("\x1b[31mswap: cannot write to {}\x1b[0m", block::name(dev));
            for (k, o) in old.iter().enumerate() {
                let p = &list[done + k];
                unsafe {
                    free((*p.pte).get());
                    sp.set_pte(&mut *p.pte, *o);
                    for &(m_pte, idx) in &p.more {
                        free((*m_pte).get());
                        all[idx].set_pte(&mut *m_pte, *o);
                    }
                }
            }
            return done;
        }
        for (k, o) in old.into_iter().enumerate() { for _ in 0..=list[done + k].more.len() { pmm::free(o & ADDR); } }
        done += n;
    }
    done
}

/// Everybody who has the frame of `e` besides `sp`, if all are found at `at`
/// and nobody used it lately. `last`: where the one before was found.
fn holders(e: u64, at: u64, me: usize, all: &[Arc<AddressSpace>], skip: Option<usize>, last: &mut usize) -> Option<Vec<(*mut Pte, usize)>> {
    let n = pmm::sharers(e & ADDR) as usize;
    if n >= all.len() || n > 1000 { return None; }
    let mut v = Vec::with_capacity(n);
    let mut used = false;
    for i in 0..all.len() {
        let i = (*last + i) % all.len();
        if v.len() == n { break; }
        if i == me || Some(i) == skip { continue; }
        let Some(o) = super::paging::entry(all[i].pml4, at) else { continue };
        if *o & P == 0 || *o & ADDR != e & ADDR { continue; }
        if *o & (NOFREE | SHM | DEV) != 0 || all[i].is_locked(at) { return None; }
        if *o & A != 0 { o.unused(); used = true; }
        if v.is_empty() { *last = i; }
        v.push((o as *mut Pte, i));
    }
    (v.len() == n && !used).then_some(v)
}

/// Look at the pages of `sp` from `*va` on, until `want` are out or it ends.
fn scan(all: &[Arc<AddressSpace>], me: usize, skip: Option<usize>, va: &mut u64, want: usize) -> usize {
    let sp = &*all[me];
    let locked = sp.locked.lock().clone();
    let l4 = table(sp.pml4);
    let mut out = 0;
    let mut cleared = false;
    let mut list: Vec<Out> = Vec::with_capacity(BATCH);
    let mut last = me;
    'all: while *va < super::paging::USER_TOP {
        let e = l4[(*va >> 39) as usize & 511];
        if e & P == 0 { *va = ((*va >> 39) + 1) << 39; continue; }
        let e = table(e & ADDR)[(*va >> 30) as usize & 511];
        if e & P == 0 { *va = ((*va >> 30) + 1) << 30; continue; }
        let e = table(e & ADDR)[(*va >> 21) as usize & 511];
        if e & P == 0 || e & PS != 0 { *va = ((*va >> 21) + 1) << 21; continue; }
        let l1 = table(e & ADDR);
        // (pages of files have the cache as a user: soon given up)
        let mut misses = 0;
        loop {
            let e = &mut l1[(*va >> 12) as usize & 511];
            let at = *va;
            *va += PAGE_SIZE;
            if *e & P != 0 && *e & (NOFREE | SHM | DEV) == 0 && !locked.iter().any(|r| at >= r.0 && at < r.1) {
                if *e & A != 0 { e.unused(); cleared = true; }
                else if !pmm::is_shared(*e & ADDR) { list.push(Out { pte: e, more: Vec::new() }); }
                else if *e & COW != 0 && misses < 32 {
                    match holders(e.get(), at, me, all, skip, &mut last) { Some(more) => list.push(Out { pte: e, more }), None => misses += 1 }
                }
            }
            if list.len() == BATCH || out + list.len() >= want {
                let n = write(sp, all, &list);
                out += n;
                if n < list.len() || out >= want { list.clear(); break 'all; }
                list.clear();
            }
            if *va & 0x1f_ffff == 0 { break; }
        }
    }
    if !list.is_empty() { out += write(sp, all, &list); }
    if cleared { sp.flush(); }
    out
}

/// A frame, after as many pages went out as it takes (what the kernel took of
/// its reserve comes first), one write at a time.
pub fn frame(own: bool) -> Option<u64> {
    for _ in 0..32 {
        let n = make_room(BATCH, own);
        if let Some(f) = pmm::alloc() { return Some(f); }
        if n == 0 { break; }
    }
    None
}

/// Memory is short: `want` pages of programs go out. How many did.
pub fn make_room(want: usize, own: bool) -> usize {
    use core::sync::atomic::AtomicBool;
    static AT_WORK: AtomicBool = AtomicBool::new(false);
    if AT_WORK.swap(true, Relaxed) { return 0; }
    let n = room(want, own);
    AT_WORK.store(false, Relaxed);
    n
}

fn room(want: usize, own: bool) -> usize {
    static NOT_BEFORE: AtomicU64 = AtomicU64::new(0);
    let (total, used) = stats();
    // (a disk at work means that this is the middle of reading or writing one)
    if total == 0 || used + 1 >= total || block::in_use_here() || BUFFER.is_locked() || AREAS.is_locked() { return 0; }
    let now = crate::arch::pit::uptime_us();
    if now < NOT_BEFORE.load(Relaxed) { return 0; }
    let mine = crate::arch::cpu::read_cr3() & ADDR;
    let spaces: Vec<Arc<AddressSpace>> = {
        let Some(procs) = crate::swift::patient(&crate::proc::PROCS) else { return 0 };
        let mut v: Vec<Arc<AddressSpace>> = procs.values().filter(|p| p.pid == p.tgid).filter_map(|p| p.space.clone()).collect();
        v.sort_by_key(|s| s.pml4);
        v.dedup_by_key(|s| s.pml4);
        v
    };
    if spaces.is_empty() { return 0; }
    let me = if own { None } else { spaces.iter().position(|s| s.pml4 == mine) };
    let Some(mut hand) = HAND.try_lock() else { return 0 };
    let mut i = spaces.partition_point(|s| s.pml4 < hand.0);
    let mut va = if spaces.get(i).is_some_and(|s| s.pml4 == hand.0) { hand.1 } else { 0 };
    let mut out = 0;
    // twice around: the first time may only take the bits away
    for _ in 0..2 * spaces.len() + 1 {
        i %= spaces.len();
        let s = &spaces[i];
        if own || s.pml4 != mine { out += scan(&spaces, i, me, &mut va, want - out); }
        if out >= want { *hand = (s.pml4, va); break; }
        i += 1;
        va = 0;
    }
    if out < want / 4 { NOT_BEFORE.store(crate::arch::pit::uptime_us() + 100_000, Relaxed); }
    out
}

// ------------------------------------------------------------ swapon, swapoff

const EPERM: i64 = -1; const EINTR: i64 = -4; const EBUSY: i64 = -16; const EINVAL: i64 = -22; const ENOMEM: i64 = -12;

pub fn on(node: &Arc<Node>, path: &str, flags: u32) -> i64 {
    // PRIO_MASK, PREFER, DISCARD, DISCARD_ONCE, DISCARD_PAGES
    if flags & !0x7ffff != 0 { return EINVAL; }
    if !crate::proc::cred::capable(21) { return EPERM; }
    let blk = match &node.inner.lock().kind { Kind::Dev(Device::Blk(b)) => Some(*b as usize), Kind::File(_) | Kind::Shm(_) => None, _ => return EINVAL };
    let (dev, all) = match blk {
        Some(b) => {
            if crate::fs::volume::in_use(b) { return EBUSY; }
            (b, vec![Extent { first: 0, at: 0, pages: (block::size(b) / PAGE_SIZE).min(u32::MAX as u64) as u32 }])
        }
        None => match crate::fs::diskroot::extents(node) {
            Ok(x) => x,
            Err(e) => { crate::klog!("swap: {}: {}", path, e); return EINVAL; }
        },
    };
    if AREAS.lock().iter().flatten().any(|a| a.dev == dev && (blk.is_some() || a.node.as_ref().is_none_or(|n| Arc::ptr_eq(n, node)))) { return EBUSY; }
    let mut h = vec![0u8; PAGE_SIZE as usize];
    let Some(first) = all.first() else { return EINVAL };
    if block::read(dev, first.at, &mut h) != PAGE_SIZE as i64 { return -5; }
    let w = |o: usize| u32::from_le_bytes([h[o], h[o + 1], h[o + 2], h[o + 3]]);
    let have: u32 = all.iter().map(|x| x.pages).sum();
    if &h[4086..] != b"SWAPSPACE2" || w(1024) != 1 || w(1032) > 637 { return EINVAL; }
    let pages = w(1028).saturating_add(1).min(have);
    if pages < 10 || block::read_only(dev) { return EINVAL; }
    let mut map = Vec::new();
    if map.try_reserve_exact(pages as usize).is_err() { return ENOMEM; }
    map.resize(pages as usize, 0u16);
    map[0] = u16::MAX;
    let bad = (0..w(1032) as usize).map(|i| w(1536 + i * 4)).filter(|b| *b < pages && *b != 0).collect::<Vec<_>>();
    let mut lost = 1;
    for b in bad { if map[b as usize] == 0 { map[b as usize] = u16::MAX; lost += 1; } }
    { let mut b = BUFFER.lock(); if b.is_empty() { b.resize(BATCH * PAGE_SIZE as usize, 0); } }
    // SWAP_FLAG_DISCARD, unless only pages given up one by one are meant: the
    // disk may forget all but the header
    if flags & 0x10000 != 0 && (flags & 0x40000 == 0 || flags & 0x20000 != 0) && block::discard_max(dev) > 0 {
        for x in &all { let skip = (x.first == 0) as u64; block::discard(dev, x.at + skip * PAGE_SIZE, (x.pages as u64 - skip) * PAGE_SIZE); }
    }
    let mut g = AREAS.lock();
    let i = match g.iter().position(|a| a.is_none()) { Some(i) => i, None if g.len() < MAX_AREAS => { g.push(None); g.len() - 1 } None => return EPERM };
    // without a wish of its own every area comes after those before it
    let prio = if flags & 0x8000 != 0 { (flags & 0x7fff) as i32 } else { g.iter().flatten().map(|a| a.prio).min().unwrap_or(-1).min(-1) - 1 };
    g[i] = Some(Area { dev, path: String::from(path), node: blk.is_none().then(|| node.clone()), prio, pages, map, next: 1, used: lost - 1, ext: all, closing: false });
    TOTAL.fetch_add((pages - lost) as u64, Relaxed);
    COUNT.fetch_add(1, Relaxed);
    crate::klog!("swap: {} MiB on {}", (pages - lost) / 256, path);
    0
}

pub fn off(node: &Arc<Node>) -> i64 {
    if !crate::proc::cred::capable(21) { return EPERM; }
    let blk = match &node.inner.lock().kind { Kind::Dev(Device::Blk(b)) => Some(*b as usize), _ => None };
    let (i, free_there) = {
        let mut g = AREAS.lock();
        let Some(i) = g.iter().position(|a| a.as_ref().is_some_and(|a| match (blk, &a.node) { (Some(b), None) => a.dev == b, (None, Some(n)) => Arc::ptr_eq(n, node), _ => false })) else { return EINVAL };
        let Some(a) = g[i].as_mut() else { return EINVAL };
        if a.closing { return EBUSY; }
        a.closing = true;
        (i, a.map.iter().filter(|n| **n == 0).count() as u64)
    };
    let held = AREAS.lock()[i].as_ref().map_or(0, |a| a.pages as u64 - a.map.iter().filter(|n| **n == u16::MAX).count() as u64);
    TOTAL.fetch_sub(held, Relaxed);
    let undo = || { if let Some(a) = AREAS.lock()[i].as_mut() { a.closing = false; } TOTAL.fetch_add(held, Relaxed); };
    // more than there is room for? (the rest may go to another area)
    let (total, used) = stats();
    if (held - free_there) > pmm::available() + total.saturating_sub(used) { undo(); return ENOMEM; }
    // piece by piece, others go on meanwhile; and once more for those that a
    // fork took along
    for _ in 0..8 {
        let mut spaces: Vec<Arc<AddressSpace>> = crate::proc::PROCS.lock().values().filter_map(|p| p.space.clone()).collect();
        spaces.sort_by_key(|s| s.pml4);
        spaces.dedup_by_key(|s| s.pml4);
        for s in spaces {
            let mut at = 0;
            loop {
                match s.bring_back(at, 64, |e| split(e).0 == i) {
                    Err(()) => { undo(); return ENOMEM; }
                    Ok(None) => break,
                    Ok(Some(next)) => at = next,
                }
                crate::arch::smp::breathe();
                if crate::proc::with_current(|p| p.kill.is_some()) { undo(); return EINTR; }
            }
        }
        if !AREAS.lock()[i].as_ref().is_some_and(|a| a.map.iter().any(|n| *n != 0 && *n != u16::MAX)) { break; }
    }
    let mut g = AREAS.lock();
    if g[i].as_ref().is_some_and(|a| a.map.iter().any(|n| *n != 0 && *n != u16::MAX)) { drop(g); undo(); return EBUSY; }
    if let Some(a) = g[i].take() { COUNT.fetch_sub(1, Relaxed); crate::klog!("swap: {} is off", a.path); }
    0
}

/// Is all of `dev` a swap area?
pub fn uses_all(dev: usize) -> bool { AREAS.lock().iter().flatten().any(|a| a.dev == dev && a.node.is_none()) }
/// Is this file swapped to? Nobody else may change it.
pub fn is_area(node: &Arc<Node>) -> bool { COUNT.load(Relaxed) != 0 && AREAS.lock().iter().flatten().any(|a| a.node.as_ref().is_some_and(|n| Arc::ptr_eq(n, node))) }

/// Is a file of this file system swapped to?
pub fn on_volume(vol: u16) -> bool { vol != 0 && AREAS.lock().iter().flatten().any(|a| a.node.as_ref().is_some_and(|n| n.inner.lock().vol == vol)) }

/// /proc/swaps
pub fn report() -> String {
    let mut s = String::from("Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority\n");
    for a in AREAS.lock().iter().flatten() {
        let bad = a.map.iter().filter(|n| **n == u16::MAX).count() as u64;
        let _ = writeln!(s, "{:<40}{}\t{}\t\t{}\t\t{}", a.path, if a.node.is_some() { "file\t" } else { "partition" }, (a.pages as u64 - bad) * 4, (a.used as u64 + 1).saturating_sub(bad) * 4, a.prio);
    }
    s
}
