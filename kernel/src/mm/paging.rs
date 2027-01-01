//! 4-level paging: kernel half shared by every address space, per-process
//! lower half.
use super::{phys_to_virt, pmm, PAGE_SIZE};
use super::pte::{Pte, Table};
use spin::Mutex;
use crate::arch::cpu;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};

pub const P: u64 = 1;
pub const W: u64 = 2;
pub const U: u64 = 4;
pub const PWT: u64 = 8;
pub const PCD: u64 = 0x10;
/// The processor sets it when the page is used (mm::swap looks).
pub const A: u64 = 0x20;
pub const PS: u64 = 0x80;
pub const LARGE_PAT: u64 = 1 << 12;
pub const NX: u64 = 1 << 63;
pub const ADDR: u64 = 0x000f_ffff_ffff_f000;
pub const PAGE_2M: u64 = 2 << 20;
pub const PAGE_1G: u64 = 1 << 30;

/// Where the kernel's part of its table begins. A processor may have a
/// register for the kernel's half: then its table has room for that only.
pub const KERNEL_HALF: u64 = if cpu::ONE_TABLE { 256 } else { 0 };
/// The lowest address of the kernel's half.
pub const KERNEL_BASE: u64 = if cpu::ONE_TABLE { 0xffff_8000_0000_0000 } else { 0xffff_0000_0000_0000 };

pub static NX_ON: AtomicBool = AtomicBool::new(false);
static KERNEL_PML4: AtomicU64 = AtomicU64::new(0);

pub fn kernel_pml4() -> u64 { KERNEL_PML4.load(Ordering::Relaxed) }
pub fn nx() -> u64 { if NX_ON.load(Ordering::Relaxed) { NX } else { 0 } }
/// (G) The same in every address space: the kernel's pages, where programs
/// cannot get at them through what the processor remembers (arch gate.rs).
static GLOBAL: AtomicU64 = AtomicU64::new(0);
pub fn global() -> u64 { GLOBAL.load(Ordering::Relaxed) }
/// From now on; and the pages that are there.
#[cfg(target_arch = "x86_64")]
pub fn set_global() {
    const G: u64 = 1 << 8;
    GLOBAL.store(G, Ordering::SeqCst);
    fn down(t: u64, level: u32) {
        for e in table(t).iter_mut() {
            if *e & P == 0 { continue; }
            if level == 1 || level < 4 && *e & PS != 0 { *e |= G; } else { down(*e & ADDR, level - 1); }
        }
    }
    for i in KERNEL_HALF as usize..512 { let e = table(kernel_pml4())[i]; if e & P != 0 { down(e & ADDR, 3); } }
    cpu::flush_kernel();
}

#[inline] pub(super) fn table(phys: u64) -> &'static mut Table { unsafe { &mut *(phys_to_virt(phys) as *mut Table) } }

pub fn init() {
    let pml4 = cpu::kernel_table() & ADDR;
    KERNEL_PML4.store(pml4, Ordering::Relaxed);
    // Pre-populate every upper-half slot so later kernel mappings are visible
    // in all address spaces (they all share these PDPTs).
    let t = table(pml4);
    for i in KERNEL_HALF as usize..512 {
        if t[i] & P == 0 {
            let f = pmm::alloc_zeroed().expect("paging: out of memory");
            t[i].set(f | P | W);
        }
    }
}

/// Walk to the PTE for `virt`, creating intermediate tables when `create`.
/// Returns None if a huge page covers the address or tables are missing.
fn walk(pml4: u64, virt: u64, create: bool, user: bool) -> Option<&'static mut Pte> {
    let idx = [(virt >> 39) & 511, (virt >> 30) & 511, (virt >> 21) & 511];
    let mut t = table(pml4);
    for (at, &i) in idx.iter().enumerate() {
        let e = &mut t[i as usize];
        if *e & P == 0 {
            if !create { return None; }
            // (perhaps another thread makes the same one without the kernel
            // lock: then its is taken)
            let f = pmm::alloc_reserve_zeroed()?;
            if !e.fill(f | P | W | if user { U } else { 0 }) { pmm::free_reserve(f); }
            if at == 0 { crate::arch::gate::twin_sync(pml4, i as usize); }
        } else if *e & PS != 0 {
            return None;
        } else if user && *e & U == 0 {
            *e |= U;
            if at == 0 { crate::arch::gate::twin_sync(pml4, i as usize); }
        }
        t = table(*e & ADDR);
    }
    Some(&mut t[((virt >> 12) & 511) as usize])
}

/// The table entry of an address in the kernel's half (None: no table yet).
pub fn kernel_pte(virt: u64) -> Option<&'static mut Pte> { walk(kernel_pml4(), virt, false, false) }
pub fn kernel_pte_create(virt: u64) -> Option<&'static mut Pte> { walk(kernel_pml4(), virt, true, false) }

/// The next page after `v` that can have a table entry: whole absent tables
/// are stepped over. MariaDB reserves 8 TiB of address space and unmaps it again.
fn next_page(pml4: u64, v: u64) -> u64 {
    let mut t = table(pml4);
    for shift in [39, 30, 21] {
        let e = t[((v >> shift) & 511) as usize];
        if e & P == 0 || e & PS != 0 { return ((v >> shift) + 1) << shift; }
        t = table(e & ADDR);
    }
    v + PAGE_SIZE
}

fn is_mapped(pml4: u64, virt: u64) -> bool {
    let idx = [(virt >> 39) & 511, (virt >> 30) & 511, (virt >> 21) & 511, (virt >> 12) & 511];
    let mut t = table(pml4);
    for (lvl, &i) in idx.iter().enumerate() {
        let e = t[i as usize];
        if e & P == 0 { return false; }
        if lvl == 3 || e & PS != 0 { return true; }
        t = table(e & ADDR);
    }
    true
}

pub fn map(pml4: u64, virt: u64, phys: u64, flags: u64) -> bool {
    match walk(pml4, virt, true, flags & U != 0) {
        Some(pte) => {
            let old = pte.get();
            pte.set((phys & ADDR) | flags | P | if virt >= KERNEL_BASE { global() } else { 0 });
            unsafe { cpu::invlpg(virt); }
            // replacing a live mapping: other CPUs may still cache it
            if old & P != 0 && virt < 0x0000_8000_0000_0000 { crate::arch::smp::flush_tlb_others(pml4); }
            true
        }
        None => false,
    }
}

/// Can some process write to the object through a shared mapping?
pub fn who_maps(f: u64) -> alloc::string::String {
    use core::fmt::Write;
    let mut o = alloc::string::String::new();
    let procs = crate::proc::PROCS.lock();
    let mut seen = alloc::vec::Vec::new();
    for p in procs.values() {
        let Some(sp) = p.space.as_ref() else { continue };
        if seen.contains(&sp.pml4) { continue; }
        seen.push(sp.pml4);
        let l4 = table(sp.pml4);
        for i in 0..256usize { if l4[i] & P == 0 { continue; }
            if l4[i] & ADDR == f { let _ = writeln!(o, "l3 table of {} {}", p.pid, p.name); }
            let l3 = table(l4[i] & ADDR);
            for j in 0..512usize { if l3[j] & P == 0 || l3[j] & 128 != 0 { continue; }
                if l3[j] & ADDR == f { let _ = writeln!(o, "l2 table of {} {}", p.pid, p.name); }
                let l2 = table(l3[j] & ADDR);
                for k in 0..512usize { if l2[k] & P == 0 || l2[k] & 128 != 0 { continue; }
                    if l2[k] & ADDR == f { let _ = writeln!(o, "l1 table of {} {}", p.pid, p.name); }
                    let l1 = table(l2[k] & ADDR);
                    for l in 0..512usize { if l1[l] & ADDR == f && l1[l] != 0 {
                        let v = ((i as u64) << 39) | ((j as u64) << 30) | ((k as u64) << 21) | ((l as u64) << 12);
                        let m = sp.find_vma(v);
                        let _ = writeln!(o, "mapped by {} {} at {:#x} pte {:#x}: {} {}", p.pid, p.name, v, l1[l].get(), m.as_ref().map_or("no vma", |m| m.name), m.as_ref().map_or(alloc::string::String::new(), |m| alloc::format!("prot {} {:?} {}", m.prot, map_name(&m.backing), match &m.backing { Backing::Anon => "anon", Backing::File { .. } => "file", Backing::Shm { shared: true, .. } => "shared", Backing::Shm { .. } => "private", _ => "device" })));
                    } }
                }
            }
        }
    }
    if o.is_empty() { o.push_str("no program maps it\n"); }
    o
}

pub fn mapped_writable(o: &alloc::sync::Arc<super::shm::ShmObj>) -> bool {
    let spaces: alloc::vec::Vec<_> = crate::proc::PROCS.lock().values().filter_map(|p| p.space.clone()).collect();
    spaces.iter().any(|s| s.vmas.lock().iter().any(|m| !m.name.starts_with("shared-ro") && matches!(&m.backing, Backing::Shm { obj, shared: true, .. } if alloc::sync::Arc::ptr_eq(obj, o))))
}

/// The table entry of a user page, if its tables exist (mm::devmap).
pub fn pte_of(pml4: u64, virt: u64) -> Option<&'static mut Pte> { walk(pml4, virt, false, false) }

pub fn translate(pml4: u64, virt: u64) -> Option<u64> {
    let l4 = table(pml4)[((virt >> 39) & 511) as usize];
    if l4 & P == 0 { return None; }
    let l3 = table(l4 & ADDR)[((virt >> 30) & 511) as usize];
    if l3 & P == 0 { return None; }
    if l3 & PS != 0 { return Some((l3 & ADDR & !(PAGE_1G - 1)) | (virt & (PAGE_1G - 1))); }
    let l2 = table(l3 & ADDR)[((virt >> 21) & 511) as usize];
    if l2 & P == 0 { return None; }
    if l2 & PS != 0 { return Some((l2 & ADDR & !(PAGE_2M - 1)) | (virt & (PAGE_2M - 1))); }
    let l1 = table(l2 & ADDR)[((virt >> 12) & 511) as usize];
    if l1 & P == 0 { return None; }
    Some((l1 & ADDR) | (virt & 0xfff))
}

/// Does the processor support 1 GiB pages (PDPE1GB)?
pub fn has_1g_pages() -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        static HAS: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(2);
        let v = HAS.load(Ordering::Relaxed);
        if v != 2 { return v != 0; }
        let max_ext = cpu::cpuid(0x8000_0000, 0).eax;
        let ok = max_ext >= 0x8000_0001 && (cpu::cpuid(0x8000_0001, 0).edx & (1 << 26)) != 0;
        HAS.store(ok as u8, Ordering::Relaxed);
        ok
    }
    #[cfg(not(target_arch = "x86_64"))]
    { true }
}

/// Cache bits for a 2 MiB or 1 GiB entry: bit 7 is PS there, so PAT moves to bit 12.
pub fn large_cache_bits(bits: u64) -> u64 {
    let mut out = bits & (PWT | PCD);
    #[cfg(target_arch = "x86_64")]
    if bits & PTE_PAT != 0 { out |= LARGE_PAT; }
    out
}

/// Map a contiguous physical range in the kernel's address space, using 1 GiB
/// and 2 MiB pages where alignment and existing page tables allow.
pub fn map_kernel_range(va: u64, pa: u64, len: u64, flags: u64, cache: u64) -> bool {
    if len == 0 { return true; }
    if (va | pa | len) & (PAGE_SIZE - 1) != 0 { return false; }
    let pml4 = kernel_pml4();
    let large_flags = flags | large_cache_bits(cache) | PS | P | global();
    let small_flags = flags | cache | P | global();
    let use_1g = has_1g_pages();
    let mut off = 0u64;
    let mut replaced = false;

    while off < len {
        let v = va + off;
        let p = pa + off;
        let rem = len - off;

        let l4 = &mut table(pml4)[((v >> 39) & 511) as usize];
        if *l4 & P == 0 {
            let Some(f) = pmm::alloc_reserve_zeroed() else { return false };
            l4.set(f | P | W);
        }
        let l3 = &mut table(*l4 & ADDR)[((v >> 30) & 511) as usize];
        if use_1g && rem >= PAGE_1G && ((v | p) & (PAGE_1G - 1)) == 0 && (*l3 & P == 0 || *l3 & PS != 0) {
            if *l3 & P != 0 { replaced = true; }
            l3.set((p & ADDR & !(PAGE_1G - 1)) | large_flags);
            off += PAGE_1G;
            continue;
        }
        if *l3 & P == 0 {
            let Some(f) = pmm::alloc_reserve_zeroed() else { return false };
            l3.set(f | P | W);
        } else if *l3 & PS != 0 {
            return false;
        }
        let l2 = &mut table(*l3 & ADDR)[((v >> 21) & 511) as usize];
        if rem >= PAGE_2M && ((v | p) & (PAGE_2M - 1)) == 0 && (*l2 & P == 0 || *l2 & PS != 0) {
            if *l2 & P != 0 { replaced = true; }
            l2.set((p & ADDR & !(PAGE_2M - 1)) | large_flags);
            off += PAGE_2M;
            continue;
        }
        if *l2 & P == 0 {
            let Some(f) = pmm::alloc_reserve_zeroed() else { return false };
            l2.set(f | P | W);
        } else if *l2 & PS != 0 {
            return false;
        }
        let l1 = &mut table(*l2 & ADDR)[((v >> 12) & 511) as usize];
        if *l1 & P != 0 { replaced = true; }
        l1.set((p & ADDR) | small_flags);
        off += PAGE_SIZE;
    }

    if replaced { crate::arch::smp::flush_tlb_kernel(); }
    true
}

/// Remove kernel mappings in [va, va + len), handling 1 GiB, 2 MiB, and 4 KiB pages.
/// Returns true if any entry was cleared.
pub fn unmap_kernel_range(va: u64, len: u64) -> bool {
    let pml4 = kernel_pml4();
    let mut v = super::align_down(va, PAGE_SIZE);
    let end = super::align_up(va.saturating_add(len), PAGE_SIZE);
    let mut any = false;

    while v < end {
        let l4 = table(pml4)[((v >> 39) & 511) as usize];
        if l4 & P == 0 { v = ((v >> 39) + 1) << 39; continue; }
        let l3 = &mut table(l4 & ADDR)[((v >> 30) & 511) as usize];
        if *l3 & P == 0 { v = ((v >> 30) + 1) << 30; continue; }
        if *l3 & PS != 0 {
            l3.set(0);
            any = true;
            v = ((v >> 30) + 1) << 30;
            continue;
        }
        let l2 = &mut table(*l3 & ADDR)[((v >> 21) & 511) as usize];
        if *l2 & P == 0 { v = ((v >> 21) + 1) << 21; continue; }
        if *l2 & PS != 0 {
            l2.set(0);
            any = true;
            v = ((v >> 21) + 1) << 21;
            continue;
        }
        let l1 = &mut table(*l2 & ADDR)[((v >> 12) & 511) as usize];
        if *l1 != 0 { l1.set(0); any = true; }
        v += PAGE_SIZE;
    }
    any
}

/// Make a physical range (MMIO, ACPI tables) reachable through the HHDM.
pub fn map_phys(phys: u64, len: u64, uncached: bool) {
    let pml4 = kernel_pml4();
    let start = super::align_down(phys, PAGE_SIZE);
    let end = super::align_up(phys + len, PAGE_SIZE);
    let mut p = start;
    while p < end {
        let v = p + super::hhdm();
        if !is_mapped(pml4, v) {
            map(pml4, v, p, W | nx() | if uncached { PCD | PWT } else { 0 });
        }
        p += PAGE_SIZE;
    }
}

/// End of what a program can map. The last page below the canonical limit is
/// left out, as on Linux: a SYSCALL at its very end would return to a
/// non-canonical address.
pub const USER_TOP: u64 = 0x0000_7fff_ffff_f000;
/// Is [start, start + len) inside the user half?
/// An address that a program gave, looked at already: it is no address of the
/// kernel either for a processor that reads on before the answer is there.
/// (But what a ring lent is: syscall::uring::lent_mem.)
#[inline(always)]
pub fn from_user(at: u64) -> u64 {
    if at >> 63 != 0 { crate::arch::spec::settle(); return at; }
    crate::arch::spec::within(at as usize, 1 << 47) as u64
}
pub fn user_range(start: u64, len: u64) -> bool { start.checked_add(len).map_or(false, |e| e <= USER_TOP) }

#[derive(Clone, Copy, PartialEq)]
pub enum Trap { Guard, Broken }
/// Was it memory that is broken (BUS_MCEERR_AR)?
pub fn take_broken() -> bool { core::mem::take(&mut crate::arch::smp::this().broken) }

/// A program touched memory and there was none left for it. Whoever sees this
/// with no locks held ends the largest program (proc::kill_largest): the next
/// system call (diskroot::relieve), or the page fault itself.
static OUT_OF_MEMORY: AtomicBool = AtomicBool::new(false);
/// The last fault that came to nothing was within a mapping, and there is
/// nothing behind it (the end of the file, the device's refusal): SIGBUS.
pub fn take_nothing() -> bool { core::mem::take(&mut crate::arch::smp::this().nothing) }
fn nothing() -> bool { let c = crate::arch::smp::this(); c.nothing = !c.wants; false }
pub fn take_out_of_memory() -> bool { OUT_OF_MEMORY.load(Ordering::Relaxed) && OUT_OF_MEMORY.swap(false, Ordering::Relaxed) }

/// A system call could not copy for want of memory (its answer would be
/// EFAULT): it has to be made again. Asked once, after the call.
static REFUSED: AtomicBool = AtomicBool::new(false);
pub fn take_refused() -> bool { REFUSED.load(Ordering::Relaxed) && REFUSED.swap(false, Ordering::Relaxed) }

/// The page being entered is for a program that faulted by itself: it can try
/// again until there is memory. (The kernel lock is held.)
static CAN_WAIT: AtomicBool = AtomicBool::new(false);
pub fn waiting<R>(f: impl FnOnce() -> R) -> R {
    CAN_WAIT.store(true, Ordering::Relaxed);
    let r = f();
    CAN_WAIT.store(false, Ordering::Relaxed);
    r
}

/// A frame for a page of a program; caches shrink when memory runs out. The
/// middle of a system call cannot wait for memory, and "bad address" is no
/// answer to a program whose address is good: that takes a page from the
/// kernel's reserve, down to half of it.
pub fn user_frame(zeroed: bool) -> Option<u64> {
    let f = pmm::alloc().or_else(|| { crate::fs::diskroot::reclaim(); pmm::alloc() })
        .or_else(|| super::swap::frame(CAN_WAIT.load(Ordering::Relaxed))).or_else(|| {
        OUT_OF_MEMORY.store(true, Ordering::Relaxed);
        if CAN_WAIT.load(Ordering::Relaxed) { None } else { pmm::alloc_half().or_else(|| { REFUSED.store(true, Ordering::Relaxed); None }) }
    })?;
    if zeroed { unsafe { core::ptr::write_bytes(phys_to_virt(f), 0, PAGE_SIZE as usize); } }
    crate::cgroup::page();
    Some(f)
}

/// The last-level entry of `virt`, if there is a table for it.
pub(super) fn entry(pml4: u64, virt: u64) -> Option<&'static mut Pte> { walk(pml4, virt, false, false) }

/// Is `virt` mapped user-accessible (and writable if `write`) in `pml4`?
pub fn user_ok(pml4: u64, virt: u64, write: bool) -> bool {
    if virt >= 0x0000_8000_0000_0000 { return false; }
    match walk(pml4, virt, false, false) {
        Some(pte) => *pte & (P | U) == (P | U) && (!write || *pte & W != 0),
        None => false,
    }
}

// ------------------------------------------------------------ address spaces

/// Software PTE bit: the frame is not owned by the address space (MMIO,
/// framebuffer) and must never be freed.
pub const NOFREE: u64 = 1 << 9;
/// Software bit: page shared copy-on-write (mapped read-only until written).
pub const COW: u64 = 1 << 11;
/// Not present: the page is in swap (mm::swap), its place is where the address was.
pub const SWP: u64 = 1 << 8;
/// Software bit: page of a shared memory object (MAP_SHARED): fork keeps it
/// shared and writable instead of copy-on-write.
pub const SHM: u64 = 1 << 52;
/// Software bit: a page a device pager entered (mm::devmap). The frame is the
/// device's (NOFREE is set too) and the mapping is listed under the frame, so
/// that the device can take it back.
pub const DEV: u64 = 1 << 53;

pub const PROT_READ: u32 = 1;
pub const PROT_WRITE: u32 = 2;
pub const PROT_EXEC: u32 = 4;

#[derive(Clone)]
pub enum Backing {
    Anon,
    /// Private file mapping: page contents come from the node at `offset`.
    File { node: alloc::sync::Arc<crate::fs::vfs::Node>, offset: u64 },
    /// Physical memory (framebuffer) up to `end`: never freed, write-combining.
    Phys { base: u64, end: u64 },
    /// Shared memory object at byte `offset`; `shared` is false for a
    /// MAP_PRIVATE mapping (pages are copied on fault).
    Shm { obj: alloc::sync::Arc<super::shm::ShmObj>, offset: u64, shared: bool },
    /// Memory of a device object (a GPU buffer) at byte `offset`: every page
    /// is asked from the object's pager when it is touched, and the pager may
    /// take it back at any time (mm::devmap).
    Dev { obj: alloc::sync::Arc<dyn super::devmap::DevPager>, offset: u64 },
}

/// Paths of mapped files (by node address), for crash reports and
/// /proc/<pid>/maps. The weak pointer keeps the address from being used again
/// while its name is here; the names of files that are gone are dropped when
/// there are twice as many as were left the last time.
static MAP_NAMES: spin::Mutex<(alloc::collections::BTreeMap<usize, (alloc::sync::Weak<dyn core::any::Any + Send + Sync>, alloc::string::String, (u64, u64))>, usize)> = spin::Mutex::new((alloc::collections::BTreeMap::new(), 0));
/// (`id`: device and inode number)
pub fn name_map<T: core::any::Any + Send + Sync>(node: &alloc::sync::Arc<T>, path: &str, id: (u64, u64)) {
    let mut g = MAP_NAMES.lock();
    let (names, left) = &mut *g;
    match names.get_mut(&(alloc::sync::Arc::as_ptr(node) as usize)) {
        Some(n) => { if n.1 != path { n.1 = path.into(); } n.2 = id; return; }
        None => { names.insert(alloc::sync::Arc::as_ptr(node) as usize, (alloc::sync::Arc::downgrade(node) as _, path.into(), id)); }
    }
    if names.len() > 1024.max(*left * 2) {
        names.retain(|_, n| n.0.strong_count() != 0);
        *left = names.len();
    }
}
pub fn map_name(b: &Backing) -> Option<alloc::string::String> { map_file(b).map(|f| f.0) }
/// The same with its device and inode number.
pub fn map_file(b: &Backing) -> Option<(alloc::string::String, (u64, u64))> {
    let key = match b { Backing::File { node, .. } => alloc::sync::Arc::as_ptr(node) as usize, Backing::Shm { obj, .. } => alloc::sync::Arc::as_ptr(obj) as usize, _ => return None };
    MAP_NAMES.lock().0.get(&key).map(|n| (n.1.clone(), n.2))
}

#[derive(Clone)]
pub struct Vma { pub start: u64, pub end: u64, pub prot: u32, pub backing: Backing, pub name: &'static str, /** NOFORK ... */ pub marks: u8 }
/// Not in a child (MADV_DONTFORK); empty in a child (WIPEONFORK); not in a
/// core dump (DONTDUMP); a stack that grows downwards (MAP_GROWSDOWN).
pub const NOFORK: u8 = 1;
pub const WIPE: u8 = 2;
pub const NODUMP: u8 = 4;
pub const GROWS: u8 = 8;
/// What such a stack keeps free below it.
pub const GUARD_GAP: u64 = 256 * PAGE_SIZE;

/// Pages of a mapping: in memory, anonymous, in swap; private clean and dirty,
/// shared clean and dirty; the bytes when users of a page share it out.
#[derive(Default)]
pub struct Usage { pub pages: u64, pub anon: u64, pub swapped: u64, pub kinds: [u64; 4], pub parts: u64 }

pub struct AddressSpace {
    pub pml4: u64,
    pub vmas: spin::Mutex<super::vmas::Vmas>,
    /// a 32-bit (i386) program: mappings stay below 4 GiB
    pub compat: core::sync::atomic::AtomicBool,
    /// new mappings go below this
    pub mmap_top: AtomicU64,
    /// the heap of brk(2): where it starts, where it ends. Of the address
    /// space, not of a task: every thread moves the same end
    pub brk: [AtomicU64; 2],
    /// ranges that stay in memory (mlock), in order; and does every new
    /// mapping (mlockall)?
    pub locked: spin::Mutex<alloc::vec::Vec<(u64, u64)>>,
    pub lock_new: core::sync::atomic::AtomicBool,
    /// the most pages that were in memory at once, and the largest it was
    rss_peak: AtomicU64,
    pub size_peak: AtomicU64,
    /// ranges whose mappings can be neither taken away nor changed (mseal)
    pub sealed: spin::Mutex<alloc::vec::Vec<(u64, u64)>>,
    /// how large a stack that grows may get (RLIMIT_STACK)
    pub stack_max: AtomicU64,
    /// what of membarrier it registered for
    pub barriers: AtomicU32,
    /// has mappings whose pages may be merged; every new one is such (ksm.rs)
    pub merges: core::sync::atomic::AtomicBool,
    pub merge_new: core::sync::atomic::AtomicBool,
    /// where the pages of parts of it are to be (mbind)
    pub nodes: spin::Mutex<super::ranges::Ranges<crate::syscall::numa::Policy>>,
    /// pages nobody may touch: guards (madvise), and those whose memory is said to be broken
    pub traps: spin::Mutex<super::ranges::Ranges<Trap>>,
    pub trapped: core::sync::atomic::AtomicBool,
    /// the LDT (modify_ldt): fixed size, so its address never changes
    /// while a CPU has it loaded
    pub ldt: spin::Mutex<Option<Ldt>>,
    /// Resident (present, non-NOFREE) user pages, maintained O(1) on PTE transitions.
    rss_pages: AtomicU64,
    /// Swapped-out (non-present, SWP) user pages, maintained O(1) on PTE transitions.
    swap_pages: AtomicU64,
}

#[inline]
fn is_rss(e: u64) -> bool { e & P != 0 && e & NOFREE == 0 }
#[inline]
fn is_swp(e: u64) -> bool { e & P == 0 && e & SWP != 0 }

pub fn prot_flags(prot: u32) -> u64 {
    let mut f = U;
    if prot & PROT_WRITE != 0 { f |= W; }
    if prot & PROT_EXEC == 0 { f |= nx(); }
    f
}

pub const MMAP_TOP: u64 = 0x0000_7f00_0000_0000;
pub const MMAP_BOTTOM: u64 = 0x0000_1000_0000_0000;
/// 32-bit programs: mmap below the dynamic loader and the stack
pub const MMAP_TOP32: u64 = 0xf7e0_0000;
pub const MMAP_BOTTOM32: u64 = 0x1000_0000;

/// Descriptors of a program's own (modify_ldt). The processor looks at them
/// while the program runs.
pub struct Ldt(alloc::boxed::Box<[u64]>);
impl Ldt {
    pub fn new(from: Option<&[u64]>) -> Option<Ldt> {
        let n = crate::arch::gdt::LDT_ENTRIES;
        let mut t = alloc::vec::Vec::new();
        t.try_reserve_exact(n).ok()?;
        match from { Some(f) => t.extend_from_slice(f), None => t.resize(n, 0u64) }
        let t = Ldt(t.into_boxed_slice());
        #[cfg(target_arch = "x86_64")] crate::arch::gate::show(t.0.as_ptr() as u64, n as u64 * 8);
        Some(t)
    }
}
impl Drop for Ldt { fn drop(&mut self) { #[cfg(target_arch = "x86_64")] crate::arch::gate::hide(self.0.as_ptr() as u64, self.0.len() as u64 * 8); } }
impl core::ops::Deref for Ldt { type Target = [u64]; fn deref(&self) -> &[u64] { &self.0 } }
impl core::ops::DerefMut for Ldt { fn deref_mut(&mut self) -> &mut [u64] { &mut self.0 } }

impl AddressSpace {
    pub fn new() -> Option<Self> {
        let f = pmm::alloc_zeroed()?;
        if cpu::ONE_TABLE {
            let k = table(kernel_pml4());
            table(f)[256..512].copy_from_slice(&k[256..512]);
        }
        // (a top table that had this page before is not meant any more)
        cpu::changed(f);
        if !crate::arch::gate::twin_new(f) { pmm::free(f); return None; }
        Some(Self {
            pml4: f,
            vmas: spin::Mutex::new(super::vmas::Vmas::new()),
            compat: core::sync::atomic::AtomicBool::new(false),
            mmap_top: AtomicU64::new(MMAP_TOP),
            brk: [AtomicU64::new(0), AtomicU64::new(0)],
            locked: spin::Mutex::new(alloc::vec::Vec::new()),
            lock_new: core::sync::atomic::AtomicBool::new(false),
            rss_peak: AtomicU64::new(0),
            size_peak: AtomicU64::new(0),
            sealed: spin::Mutex::new(alloc::vec::Vec::new()), stack_max: AtomicU64::new(8 << 20), barriers: AtomicU32::new(0), merges: Default::default(), merge_new: Default::default(), nodes: Default::default(), traps: Default::default(), trapped: Default::default(),
            ldt: spin::Mutex::new(None),
            rss_pages: AtomicU64::new(0),
            swap_pages: AtomicU64::new(0),
        })
    }

    /// Update resident / swap page counters for a user-space PTE transition `old -> new`.
    #[inline]
    pub(super) fn account_pte(&self, old: u64, new: u64) {
        let was_rss = is_rss(old);
        let now_rss = is_rss(new);
        if !was_rss && now_rss {
            let n = self.rss_pages.fetch_add(1, Ordering::Relaxed) + 1;
            if n > self.rss_peak.load(Ordering::Relaxed) { self.rss_peak.store(n, Ordering::Relaxed); }
        } else if was_rss && !now_rss {
            let _ = self.rss_pages.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| Some(v.saturating_sub(1)));
        }
        let was_swp = is_swp(old);
        let now_swp = is_swp(new);
        if !was_swp && now_swp {
            self.swap_pages.fetch_add(1, Ordering::Relaxed);
        } else if was_swp && !now_swp {
            let _ = self.swap_pages.try_update(Ordering::Relaxed, Ordering::Relaxed, |v| Some(v.saturating_sub(1)));
        }
    }

    /// Write a user-space PTE and keep `rss_pages` / `swap_pages` in sync.
    #[inline]
    pub(super) fn set_pte(&self, pte: &mut Pte, new: u64) {
        let old = pte.get();
        pte.set(new);
        self.account_pte(old, new);
    }

    /// Map a single user page at `virt` to `phys` with `flags | P`, keeping
    /// `rss_pages` / `swap_pages` in sync.
    pub(super) fn map_page(&self, virt: u64, phys: u64, flags: u64) -> bool {
        match walk(self.pml4, virt, true, flags & U != 0) {
            Some(pte) => {
                let old = pte.get();
                self.set_pte(pte, (phys & ADDR) | flags | P);
                unsafe { cpu::invlpg(virt); }
                // replacing a live mapping: other CPUs may still cache it
                if old & P != 0 && virt < 0x0000_8000_0000_0000 { crate::arch::smp::flush_tlb_others(self.pml4); }
                true
            }
            None => false,
        }
    }

    /// The page `f` for a place that had none, with `flags | P`. If it has one
    /// now, from another thread without the kernel lock (swift/page.rs), that
    /// one is the page, and `f` goes back. None: there is no table for it, or
    /// (`now`: without the kernel lock) somebody is changing the entry.
    pub fn fill(&self, virt: u64, f: u64, flags: u64, now: bool) -> Option<()> {
        let new = (f & ADDR) | flags | P;
        match walk(self.pml4, virt, true, true) {
            Some(e) => {
                if e.fill(new) { self.account_pte(0, new); }
                else if !now && *e & (P | SWP) == 0 { self.set_pte(e, new); }
                else { if flags & NOFREE == 0 { pmm::free(f & ADDR); } if *e & P == 0 { return None; } }
                Some(())
            }
            None => { if flags & NOFREE == 0 { pmm::free(f & ADDR); } None }
        }
    }
    /// Which of the `n` pages from `from` on (in one table) have no entry, as
    /// bits; None: there is no table yet, and no memory for one.
    pub fn empty(&self, from: u64, n: usize) -> Option<u32> {
        let e = walk(self.pml4, from, true, true)? as *const Pte;
        Some((0..n).fold(0, |b, i| b | ((unsafe { (*e.add(i)).get() } == 0) as u32) << i))
    }

    /// Map fresh zeroed user pages covering [virt, virt+len) right away.
    pub fn map_user(&self, virt: u64, len: u64, flags: u64) -> bool {
        let start = super::align_down(virt, PAGE_SIZE);
        let end = super::align_up(virt + len, PAGE_SIZE);
        let mut v = start;
        while v < end {
            if translate(self.pml4, v).is_none() {
                let Some(f) = pmm::alloc_zeroed() else { return false };
                if !self.map_page(v, f, flags | U) { pmm::free(f); return false; }
                crate::cgroup::page();
            } else if let Some(pte) = walk(self.pml4, v, false, true) {
                // widen permissions if segments share a page
                if flags & W != 0 { *pte |= W; }
                if flags & NX == 0 { *pte &= !NX; }
            }
            v += PAGE_SIZE;
        }
        true
    }

    /// Free the frames of [virt, virt+len) (page tables are kept).
    pub fn unmap_pages(&self, virt: u64, len: u64) {
        let mut v = super::align_down(virt, PAGE_SIZE);
        let end = super::align_up(virt + len, PAGE_SIZE);
        let mut frames = alloc::vec::Vec::new();
        let mut dev = false;
        while v < end {
            if let Some(pte) = walk(self.pml4, v, false, false) {
                if *pte & (P | (1 << 10)) != 0 {
                    if *pte & NOFREE == 0 && *pte & ADDR != 0 { frames.push(*pte & ADDR); }
                    if *pte & DEV != 0 { super::devmap::forget(self.pml4, v, *pte & ADDR); dev = true; }
                    self.set_pte(pte, 0);
                    unsafe { cpu::invlpg(v); }
                } else if *pte & SWP != 0 {
                    super::swap::free(pte.get());
                    self.set_pte(pte, 0);
                }
            }
            v = next_page(self.pml4, v);
        }
        // threads on other CPUs must forget the pages before they are reused
        if !frames.is_empty() || dev { crate::arch::smp::flush_tlb_others(self.pml4); }
        for f in frames { pmm::free(f); }
    }

    /// The pages of [from, from + len) appear at `to` instead (mremap). The
    /// range at `to` has none yet. False if there is no memory for its tables;
    /// then nothing has moved.
    pub fn move_pages(&self, from: u64, to: u64, len: u64) -> bool {
        let mut gone = alloc::vec::Vec::new();
        let used = |v: u64| walk(self.pml4, v, false, false).is_some_and(|e| *e & (P | (1 << 10) | SWP) != 0);
        let mut v = from;
        while v < from + len {
            if used(v) && walk(self.pml4, to + (v - from), true, true).is_none() { return false; }
            v = next_page(self.pml4, v);
        }
        let mut v = from;
        while v < from + len {
            if used(v) {
                if let Some(e) = walk(self.pml4, v, false, false) {
                    let old = e.get();
                    self.set_pte(e, 0);
                    unsafe { cpu::invlpg(v); }
                    // device pages: the pager enters them again at the new place
                    if old & DEV != 0 { super::devmap::forget(self.pml4, v, old & ADDR); }
                    else if let Some(n) = walk(self.pml4, to + (v - from), false, false) {
                        // (somebody was there already: nobody told him that he may)
                        let was = n.get();
                        self.set_pte(n, old);
                        if was & (P | NOFREE) == P { gone.push(was & ADDR); }
                    }
                }
            }
            v = next_page(self.pml4, v);
        }
        self.nodes.lock().shift(from, len, to);
        if self.trapped.load(Ordering::Relaxed) { self.traps.lock().shift(from, len, to); }
        crate::arch::smp::flush_tlb_others(self.pml4);
        for f in gone { pmm::free(f); }
        true
    }

    pub fn unmap_user(&self, virt: u64, len: u64) { self.unmap_pages(virt, len); }

    // ---------------------------------------------------------------- VMAs

    pub fn add_vma(&self, vma: Vma) { self.vmas.lock().add(vma); }

    /// The mapping that begins at `start` ends at `end` now.
    pub fn grow_vma(&self, start: u64, end: u64) { self.vmas.lock().grow(start, end); }

    /// Take [start, end) out of the mappings (splitting as needed) and free
    /// the pages.
    pub fn munmap(&self, start: u64, end: u64) {
        self.vmas.lock().cut(start, end);
        if !self.locked.lock().is_empty() { self.lock(start, end, false); }
        self.nodes.lock().cut(start, end, |_| true);
        if self.trapped.load(Ordering::Relaxed) { self.traps.lock().cut(start, end, |_| true); }
        self.unmap_pages(start, end - start);
    }

    /// False if parts of it are not mapped (the rest is done all the same).
    pub fn mprotect(&self, start: u64, end: u64, prot: u32) -> bool {
        let covered = self.vmas.lock().protect(start, end, prot);
        let flags = prot_flags(prot);
        let mut a = start;
        while a < end {
            if let Some(pte) = walk(self.pml4, a, false, false) {
                if *pte & DEV != 0 {
                    // the pager enters it again, with the new protection
                    super::devmap::forget(self.pml4, a, *pte & ADDR);
                    self.set_pte(pte, 0);
                    unsafe { cpu::invlpg(a); }
                } else if *pte & P != 0 {
                    let keep = *pte & (ADDR | NOFREE | PCD | PWT | (1 << 7) | COW | SHM);
                    let mut nv = if prot == 0 { (keep & !P) | (1 << 10) } else { keep | flags | P };
                    if nv & COW != 0 { nv &= !W; } // write access still goes through the COW fault
                    self.set_pte(pte, nv);
                    unsafe { cpu::invlpg(a); }
                } else if *pte & (1 << 10) != 0 && prot != 0 {
                    let mut nv = (*pte & (ADDR | NOFREE | PCD | PWT | (1 << 7) | COW | SHM)) | flags | P;
                    if nv & COW != 0 { nv &= !W; }
                    self.set_pte(pte, nv);
                    unsafe { cpu::invlpg(a); }
                }
            }
            a = next_page(self.pml4, a);
        }
        crate::arch::smp::flush_tlb_others(self.pml4);
        covered
    }

    pub fn find_vma(&self, addr: u64) -> Option<Vma> { self.vmas.lock().at(addr).cloned() }

    /// Find a free gap of `len` bytes, top-down below MMAP_TOP.
    pub fn find_free(&self, len: u64) -> Option<u64> {
        if self.compat.load(core::sync::atomic::Ordering::Relaxed) { return self.find_free_in(len, MMAP_BOTTOM32, MMAP_TOP32); }
        self.find_free_in(len, MMAP_BOTTOM, self.mmap_top.load(core::sync::atomic::Ordering::Relaxed))
    }

    /// A free gap of `len` bytes in [bottom, top), top-down.
    pub fn find_free_in(&self, len: u64, bottom: u64, top: u64) -> Option<u64> { self.vmas.lock().room(len, bottom, top) }

    pub fn range_free(&self, start: u64, end: u64) -> bool { self.vmas.lock().over(start, end).next().is_none() }

    /// Demand paging: populate the page containing `addr` if a VMA allows
    /// the access. Returns false for a genuine fault (SIGSEGV).
    pub fn fault(&self, addr: u64, write: bool) -> bool {
        let page = addr & !0xfff;
        crate::arch::smp::this().nothing = false;
        let Some(m) = self.find_vma(addr).or_else(|| self.stretch(page)) else { return false };
        if m.prot == 0 || (write && m.prot & PROT_WRITE == 0) { return false; }
        if self.trapped.load(Ordering::Relaxed) {
            match self.traps.lock().at(page) { Some(Trap::Guard) => return false, Some(Trap::Broken) => { nothing(); crate::arch::smp::this().broken = true; return false; } None => {} }
        }
        if let Backing::Dev { obj, .. } = &m.backing {
            // the pager alone decides what is mapped and how: a page it
            // mapped read-only stays so until it says otherwise
            let ok = |w: bool| user_ok(self.pml4, page, w);
            if ok(write) { return true; }
            return match obj.fault(self, &m, addr, write) {
                super::devmap::Fault::Done => ok(write),
                super::devmap::Fault::Retry => true,
                super::devmap::Fault::Bus => nothing(),
                super::devmap::Fault::Oom => false,
            };
        }
        if let Some(pte) = walk(self.pml4, page, false, false) {
            if *pte & P != 0 {
                // present but not writable: permissions were widened later
                if write && *pte & W == 0 && m.prot & PROT_WRITE != 0 {
                    if *pte & COW != 0 {
                        let old = *pte & ADDR;
                        if pmm::is_shared(old) {
                            let Some(f) = user_frame(false) else { return false };
                            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(old), phys_to_virt(f), PAGE_SIZE as usize); }
                            pte.set(f | (*pte & !ADDR & !COW) | W);
                            unsafe { cpu::invlpg(page); }
                            // other threads may still read the old frame
                            crate::arch::smp::flush_tlb_others(self.pml4);
                            pmm::free(old); // drops our reference to the shared frame
                        } else {
                            pte.set((*pte & !COW) | W); // last user: take it over
                        }
                    } else {
                        *pte |= W;
                    }
                    unsafe { cpu::invlpg(page); }
                    return true;
                }
                return *pte & U != 0 && (!write || *pte & W != 0);
            }
        }
        let flags = prot_flags(m.prot);
        if let Some(pte) = walk(self.pml4, page, false, false) {
            if *pte & (P | SWP) == SWP {
                // (a fault of the program itself holds nothing: swap::bring)
                let c = crate::arch::smp::this();
                if c.lazy && crate::arch::smp::may_leave() { c.wants = true; return false; }
                let Some(f) = user_frame(false) else { return false };
                // (making room for it can have moved nothing here: it was away already)
                let e = pte.get();
                if !super::swap::read(e, f) { pmm::free(f); return false; }
                self.set_pte(pte, f | flags | P);
                super::swap::free(e);
                return true;
            }
        }
        match &m.backing {
            Backing::Phys { base, end } => {
                let phys = base + (page - m.start);
                // (whatever was done to the mapping: what lies behind belongs to others)
                if phys >= *end { return false; }
                // (the picture of a virtual display is ordinary memory)
                self.map_page(page, phys, flags | NOFREE | if crate::drivers::virtio::gpu::owns(phys) { 0 } else { wc_bits() })
            }
            Backing::Anon => {
                let Some(f) = user_frame(true) else { return false };
                self.fill(page, f, flags, false).is_some() && { if write { self.ahead(&m, page, flags); } true }
            }
            Backing::File { node, offset } => {
                if matches!(&node.inner.lock().kind, crate::fs::vfs::Kind::File(d) if offset + (page - m.start) >= (d.len() as u64).max(1)) { return nothing(); }
                let Some(f) = user_frame(true) else { return false };
                let foff = offset + (page - m.start);
                {
                    let g = node.inner.lock();
                    match &g.kind {
                        crate::fs::vfs::Kind::File(d) => {
                            let s = (foff as usize).min(d.len());
                            let e = (foff as usize).saturating_add(PAGE_SIZE as usize).min(d.len());
                            unsafe { core::ptr::copy_nonoverlapping(d[s..e].as_ptr(), phys_to_virt(f), e - s); }
                        }
                        // the file became a page-cache object after it was mapped
                        crate::fs::vfs::Kind::Shm(o) => {
                            let o = o.clone();
                            drop(g);
                            o.read(foff, unsafe { core::slice::from_raw_parts_mut(phys_to_virt(f), PAGE_SIZE as usize) });
                            if crate::arch::smp::this().wants { pmm::free(f); return false; }
                        }
                        _ => {}
                    }
                }
                self.fill(page, f, flags, false).is_some()
            }
            Backing::Shm { obj, offset, shared } => {
                let idx = ((offset + (page - m.start)) / PAGE_SIZE) as usize;
                if *shared {
                    let Some(f) = obj.map_frame(idx, m.prot & 2 != 0) else { return if obj.ends(idx) { nothing() } else { false } };
                    // (a page of a file that can be written counts as changed)
                    self.fill(page, f, flags | SHM, false).is_some() && { if m.prot & 2 == 0 || !obj.is_paged() { self.around(&m, page, idx, obj, flags | SHM); } true }
                } else if let (false, Some(f)) = (write, obj.map_frame(idx, false)) {
                    // private, only read so far: the object's own page, so what
                    // others write to it is seen (Wine relies on it); the first
                    // write makes the copy
                    self.fill(page, f, (flags & !W) | COW, false).is_some() && { self.around(&m, page, idx, obj, (flags & !W) | COW); true }
                } else {
                    if obj.ends(idx) { return nothing(); }
                    let Some(f) = user_frame(true) else { return false };
                    if !obj.copy_page(idx, f) { pmm::free(f); return false; }
                    self.fill(page, f, flags, false).is_some()
                }
            }
            Backing::Dev { .. } => false, // handled above
        }
    }

    /// Below a mapping that grows downwards (MAP_GROWSDOWN): it does, if there
    /// is room and it may be so large.
    fn stretch(&self, page: u64) -> Option<Vma> {
        let mut v = self.vmas.lock();
        let next = v.iter_from(page).next()?.clone();
        if next.marks & GROWS == 0 || next.end - page > self.stack_max.load(Ordering::Relaxed) { return None; }
        if v.before(page).is_some_and(|m| m.marks & GROWS == 0 && m.prot != 0 && page < m.end + GUARD_GAP) { return None; }
        v.lower(next.start, page);
        v.at(page).cloned()
    }

    /// A page of a file was mapped: its neighbours that are in memory too, so
    /// that a program does not fault for each of them.
    fn around(&self, m: &Vma, page: u64, idx: usize, obj: &super::shm::ShmObj, flags: u64) {
        const N: usize = 16;
        let from = (page & !(N as u64 * PAGE_SIZE - 1)).max(m.start);
        let to = ((page & !(N as u64 * PAGE_SIZE - 1)) + N as u64 * PAGE_SIZE).min(m.end);
        let n = ((to - from) / PAGE_SIZE) as usize;
        // (all of them have their entries in one table)
        let Some(pte) = walk(self.pml4, from, false, false) else { return };
        let ptes = unsafe { core::slice::from_raw_parts_mut(pte as *mut Pte, n) };
        if ptes.iter().filter(|p| **p == 0).count() == 0 { return; }
        let mut near = [0u64; N];
        obj.near(idx as u64 - (page - from) / PAGE_SIZE, &mut near[..n]);
        for (p, &f) in ptes.iter_mut().zip(&near[..n]) {
            if f == 0 { continue; }
            let new = (f & ADDR) | flags | P;
            if p.fill(new) { self.account_pte(0, new); } else { pmm::free(f); }
        }
    }

    /// Fresh memory is written from the bottom upwards: when the pages before
    /// this one are there, the next ones will be wanted as well.
    pub fn ahead(&self, m: &Vma, page: u64, flags: u64) {
        let there = |back: u64| page >= m.start + back * PAGE_SIZE && walk(self.pml4, page - back * PAGE_SIZE, false, false).is_some_and(|p| *p & P != 0);
        let n: u64 = if !there(1) { return } else if there(8) && there(4) { 16 } else { 4 };
        if pmm::short() { return; }
        let to = (page + n * PAGE_SIZE).min(m.end).min((page | 0x1f_ffff) + 1);
        let mut v = page + PAGE_SIZE;
        while v < to {
            let Some(p) = walk(self.pml4, v, false, false) else { return };
            if *p != 0 { return; }
            let Some(f) = pmm::alloc_zeroed() else { return };
            if !p.fill(f | flags | P) { return pmm::free(f); }
            self.account_pte(0, f | flags | P);
            crate::cgroup::page();
            v += PAGE_SIZE;
        }
    }

    /// The frame behind a user address, if the program itself may access it
    /// so: these copies go through the kernel's own mapping, and the address
    /// is the program's (its stack pointer at a signal). Not kernel memory,
    /// not a read-only page, not a page still shared copy-on-write.
    pub fn user_page(&self, v: u64, write: bool) -> Option<u64> {
        if !self.bring_in(v, write) { return None; }
        let e = walk(self.pml4, v, false, false)?.get();
        let p = e & ADDR | v & 0xfff;
        // (the memory of a device is there only if somebody mapped it so)
        if e & (DEV | NOFREE) != 0 && !is_mapped(kernel_pml4(), phys_to_virt(p) as u64) { return None; }
        Some(p)
    }

    /// Make the page at `v` accessible for the kernel. A program would touch
    /// it again when a device's pager says so (devmap::Fault::Retry); here it
    /// is asked again, and at some point it is enough.
    pub fn bring_in(&self, v: u64, write: bool) -> bool {
        for _ in 0..100 {
            if user_ok(self.pml4, v, write) { return true; }
            if !self.fault(v, write) { return false; }
            // (a driver does not wait for a busy buffer while there is a signal)
            if !user_ok(self.pml4, v, write) && crate::kthread::signal_pending() { crate::kthread::ksleep(v as usize, 1, false); }
        }
        user_ok(self.pml4, v, write)
    }

    /// `user_page` for one who holds locks: nothing is fetched and nobody is
    /// asked, and the memory of a device is not for this.
    pub fn page_there(&self, v: u64, write: bool) -> Option<u64> {
        if !user_ok(self.pml4, v, write) { return None; }
        let e = walk(self.pml4, v, false, false)?.get();
        if e & (DEV | NOFREE) != 0 { None } else { translate(self.pml4, v) }
    }

    /// Copy bytes into this address space (works whether or not it is active).
    pub fn write(&self, virt: u64, data: &[u8]) -> bool {
        if !user_range(virt, data.len() as u64) { return false; }
        let mut off = 0usize;
        while off < data.len() {
            let v = virt + off as u64;
            let Some(p) = self.user_page(v, true) else { return false };
            let n = ((PAGE_SIZE - (v & 0xfff)) as usize).min(data.len() - off);
            unsafe { core::ptr::copy_nonoverlapping(data.as_ptr().add(off), phys_to_virt(p), n); }
            off += n;
        }
        true
    }

    /// Copy bytes out of this address space.
    pub fn read(&self, virt: u64, out: &mut [u8]) -> bool {
        if !user_range(virt, out.len() as u64) { return false; }
        let mut off = 0usize;
        while off < out.len() {
            let v = virt + off as u64;
            let Some(p) = self.user_page(v, false) else { return false };
            let n = ((PAGE_SIZE - (v & 0xfff)) as usize).min(out.len() - off);
            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(p), out.as_mut_ptr().add(off), n); }
            off += n;
        }
        true
    }

    /// Deep copy of the user half (fork). Device mappings are shared.
    pub fn clone_user(&self) -> Option<AddressSpace> {
        let new = AddressSpace::new()?;
        new.mmap_top.store(self.mmap_top.load(Ordering::Relaxed), Ordering::Relaxed);
        for i in 0..2 { new.brk[i].store(self.brk[i].load(Ordering::Relaxed), Ordering::Relaxed); }
        new.compat.store(self.compat.load(core::sync::atomic::Ordering::Relaxed), core::sync::atomic::Ordering::Relaxed);
        *new.vmas.lock() = self.vmas.lock().clone();
        *new.ldt.lock() = match self.ldt.lock().as_ref() { Some(t) => Some(Ldt::new(Some(t))?), None => None };
        *new.sealed.lock() = self.sealed.lock().clone();
        let l4 = table(self.pml4);
        let (mut rss, mut swp) = (0u64, 0u64);
        for i in 0..256 {
            if l4[i] & P == 0 { continue; }
            let l3 = table(l4[i] & ADDR);
            for j in 0..512 {
                if l3[j] & P == 0 { continue; }
                let l2 = table(l3[j] & ADDR);
                for k in 0..512 {
                    if l2[k] & P == 0 { continue; }
                    let l1 = table(l2[k] & ADDR);
                    let mut to: Option<*mut Pte> = None;
                    for l in 0..512 {
                        let e = l1[l].get();
                        if e & (P | (1 << 10) | SWP) == 0 { continue; }
                        // device pages: the child asks the pager itself
                        if e & DEV != 0 { continue; }
                        // (the child's table is found once for its 512 entries)
                        let first = match to { Some(t) => t, None => {
                            let t = walk(new.pml4, ((i as u64) << 39) | ((j as u64) << 30) | ((k as u64) << 21), true, true)? as *mut Pte;
                            to = Some(t);
                            t
                        } };
                        let pte = unsafe { &mut *first.add(l) };
                        if e & (P | SWP) == SWP { pte.set(e); swp += 1; super::swap::share(e); continue; }
                        if e & NOFREE != 0 { pte.set(e); continue; }
                        if e & SHM != 0 { pte.set(e); if e & P != 0 { rss += 1; } pmm::share(e & ADDR); continue; }
                        // copy-on-write: both sides map the frame read-only
                        let shared = (e & !W) | COW;
                        l1[l].set(shared);
                        pte.set(shared);
                        if shared & P != 0 { rss += 1; }
                        pmm::share(e & ADDR);
                    }
                }
            }
        }
        new.rss_pages.store(rss, Ordering::Relaxed);
        new.swap_pages.store(swp, Ordering::Relaxed);
        new.stack_max.store(self.stack_max.load(Ordering::Relaxed), Ordering::Relaxed);
        new.barriers.store(self.barriers.load(Ordering::Relaxed), Ordering::Relaxed);
        for (a, b) in [(&new.merges, &self.merges), (&new.merge_new, &self.merge_new)] { a.store(b.load(Ordering::Relaxed), Ordering::Relaxed); }
        *new.nodes.lock() = self.nodes.lock().clone();
        if self.trapped.load(Ordering::Relaxed) { *new.traps.lock() = self.traps.lock().clone(); new.trapped.store(true, Ordering::Relaxed); }
        // what a child does not get, or gets empty
        let less: alloc::vec::Vec<(u64, u64, u8)> = new.vmas.lock().iter().filter(|m| m.marks & (NOFORK | WIPE) != 0).map(|m| (m.start, m.end, m.marks)).collect();
        for (s, e, marks) in less { new.unmap_pages(s, e - s); if marks & NOFORK != 0 { new.vmas.lock().cut(s, e); } }
        // the parent's PTEs lost their write bit: flush its TLB
        if cpu::loaded() == self.pml4 { cpu::flush_space(); }
        crate::arch::smp::flush_tlb_others(self.pml4);
        Some(new)
    }

    /// Every last-level table entry that is not empty.
    fn each(&self, mut f: impl FnMut(&mut Pte) -> bool) -> bool {
        let l4 = table(self.pml4);
        for i in 0..256 {
            if l4[i] & P == 0 { continue; }
            for l3 in table(l4[i] & ADDR).iter().filter(|e| **e & P != 0) {
                for l2 in table(l3 & ADDR).iter().filter(|e| **e & P != 0) {
                    for e in table(l2 & ADDR).iter_mut() { if *e != 0 && !f(e) { return false; } }
                }
            }
        }
        true
    }
    /// Pages in memory and in swap (O(1) counters maintained on every PTE transition).
    pub fn pages(&self) -> (u64, u64) {
        (self.rss_pages.load(Ordering::Relaxed), self.swap_pages.load(Ordering::Relaxed))
    }
    /// Bytes in memory, a page with several users in parts, and in swap.
    pub fn charged(&self) -> (u64, u64) {
        let (mut n, mut away) = (0, 0);
        self.each(|e| { if *e & P != 0 { if *e & NOFREE == 0 && !pmm::is_data(*e & ADDR) { n += 4096 / (1 + pmm::sharers(*e & ADDR) as u64); } } else if *e & SWP != 0 { away += 4096; } true });
        (n, away)
    }
    /// What of `start..end` is in memory and in swap, for /proc/PID/smaps.
    pub fn usage(&self, start: u64, end: u64) -> Usage {
        let mut u = Usage::default();
        let mut va = start;
        while va < end {
            // (an empty table is passed at once: reservations are large)
            let mut t = table(self.pml4);
            let mut shift = 39;
            while shift > 12 {
                let e = t[(va >> shift & 511) as usize];
                if e & P == 0 { break; }
                t = table(e & ADDR);
                shift -= 9;
            }
            if shift > 12 { va = (va >> shift) + 1 << shift; continue; }
            let e = t[(va >> 12 & 511) as usize];
            va += 4096;
            if e & P == 0 { u.swapped += (e & SWP != 0) as u64; continue; }
            if e & NOFREE != 0 { continue; }
            let others = pmm::sharers(e & ADDR) as u64;
            let data = pmm::is_data(e & ADDR);
            u.pages += 1;
            u.parts += 4096 / (1 + others);
            u.anon += !data as u64;
            u.kinds[(others != 0) as usize * 2 + !data as usize] += 1;
        }
        u
    }
    /// A page as /proc/PID/pagemap tells of it: in memory or in swap, of a file
    /// or shared, only here; and the frame for who may know.
    pub fn page_info(&self, va: u64, frames: bool) -> u64 {
        if va >= USER_TOP { return 0; }
        let mut e = match walk(self.pml4, va, false, false) { Some(e) => e.get(), None => return 0 };
        if e & P == 0 { return if e & SWP != 0 { 1 << 62 } else { 0 }; }
        let alone = e & NOFREE == 0 && pmm::sharers(e & ADDR) == 0;
        let of_file = e & SHM != 0 || e & NOFREE == 0 && pmm::is_data(e & ADDR);
        e = if frames { (e & ADDR) >> 12 } else { 0 };
        1 << 63 | 1 << 55 | (of_file as u64) << 61 | (alone as u64) << 56 | e
    }
    /// The frames of shared files that were written to since they were last
    /// stored (/proc/kpageflags).
    pub fn written(&self) -> alloc::collections::BTreeSet<u64> {
        let v: alloc::vec::Vec<_> = self.vmas.lock().iter().filter_map(|m| if let Backing::Shm { obj, shared: true, .. } = &m.backing { Some(obj.clone()) } else { None }).collect();
        v.iter().flat_map(|o| o.dirty_frames()).map(|f| f >> 12).collect()
    }
    /// Resident set size in pages.
    pub fn rss(&self) -> u64 { self.rss_pages.load(Ordering::Relaxed) }
    /// The most there were.
    pub fn rss_peak(&self) -> u64 { self.rss_peak.load(Ordering::Relaxed).max(self.rss()) }

    /// [from, to) stays in memory from now on, or no longer has to.
    pub fn lock(&self, from: u64, to: u64, on: bool) {
        let mut l = self.locked.lock();
        let mut v: alloc::vec::Vec<(u64, u64)> = l.iter().flat_map(|r| [(r.0, r.1.min(from)), (r.0.max(to), r.1)]).filter(|r| r.0 < r.1).collect();
        if on { v.push((from, to)); }
        // (touching neighbours become one, or many small locks would add up)
        v.sort_unstable();
        l.clear();
        for r in v { match l.last_mut() { Some(p) if p.1 >= r.0 => p.1 = p.1.max(r.1), _ => l.push(r) } }
    }
    pub fn locked_bytes(&self, from: u64, to: u64) -> u64 { self.locked.lock().iter().map(|r| r.1.min(to).saturating_sub(r.0.max(from))).sum() }

    /// Is part of [from, to) sealed?
    pub fn is_sealed(&self, from: u64, to: u64) -> bool { self.sealed.lock().iter().any(|r| r.0 < to && r.1 > from) }
    /// Must the page at `va` stay in memory?
    pub fn is_locked(&self, va: u64) -> bool { self.locked.lock().iter().any(|r| va >= r.0 && va < r.1) }

    /// The entry of a page, where there is a table for it.
    pub fn pte(&self, va: u64) -> Option<&'static mut Pte> { walk(self.pml4, va, false, false) }
    /// Processors forget what they know of this space.
    pub fn flush(&self) {
        if cpu::loaded() == self.pml4 { cpu::flush_space(); }
        crate::arch::smp::flush_tlb_others(self.pml4);
    }

    /// Pages in swap that `which` names come back (swapoff), from address
    /// `from` on and at most `max` of them: where to go on, if there may be
    /// more. Err: no memory, or the disk does not give them.
    pub fn bring_back(&self, from: u64, max: usize, which: impl Fn(u64) -> bool) -> Result<Option<u64>, ()> {
        let (mut a, mut n) = (from, 0);
        while a < 0x0000_8000_0000_0000 {
            if let Some(e) = walk(self.pml4, a, false, false).filter(|e| **e & (P | SWP) == SWP && which(e.get())) {
                if n == max { return Ok(Some(a)); }
                let f = pmm::alloc().or_else(|| { crate::fs::diskroot::reclaim(); pmm::alloc() })
                    .or_else(|| super::swap::frame(true)).ok_or(())?;
                if !super::swap::read(e.get(), f) { pmm::free(f); return Err(()); }
                super::swap::free(e.get());
                // as the program may use it now: a page that is there gets no
                // more than write access from a fault
                let prot = self.find_vma(a).map_or(0, |m| m.prot);
                self.set_pte(e, if prot == 0 { f | U | nx() | 1 << 10 } else { f | prot_flags(prot) | P });
                n += 1;
            }
            a = next_page(self.pml4, a);
        }
        Ok(None)
    }

    pub fn activate(&self) {
        cpu::load_space(self.pml4);
    }
}

impl Drop for AddressSpace {
    fn drop(&mut self) {
        crate::syscall::aio::drop_space(self.pml4);
        let mut some = 2048;
        if tear_down(self.pml4, &mut some) { return; }
        // Several gigabytes are more than a million pages. All of them here,
        // often with the process table locked, would stop the whole system for
        // as long as that takes: a thread gives the rest back bit by bit.
        let mut g = GRAVES.lock();
        // (nobody uses these page tables any more: the last entry of the
        // kernel's half holds the next one that waits)
        table(self.pml4)[511].set(*g); *g = self.pml4;
        WAITING.store(true, Ordering::Release);
    }
}

/// Page tables of programs that have ended and still hold memory.
static GRAVES: Mutex<u64> = Mutex::new(0);
static WAITING: AtomicBool = AtomicBool::new(false);
/// Is there memory that only has to be given back? Then nothing has to end
/// for want of it.
pub fn graves() -> bool { WAITING.load(Ordering::Acquire) }
/// Give back about `some` pages of those: true if there is more.
pub fn bury(mut some: u32) -> bool {
    while some > 0 {
        let pml4 = { let mut g = GRAVES.lock(); if *g == 0 { WAITING.store(false, Ordering::Release); return false; } let p = *g; *g = table(p)[511].get(); p };
        if !tear_down(pml4, &mut some) { let mut g = GRAVES.lock(); table(pml4)[511].set(*g); *g = pml4; }
    }
    true
}
/// The thread that does it while nobody is in need.
pub fn undertaker() {
    let chan = &GRAVES as *const _ as usize;
    loop { if bury(1024) { crate::kthread::yield_now(); } else { crate::kthread::ksleep(chan, 0, false); } }
}
/// At the end of a system call, with no locks held.
#[inline]
pub fn call_undertaker() { if graves() { crate::kthread::kwakeup(&GRAVES as *const _ as usize); } }

/// Free what is mapped below these page tables, and then themselves; false
/// when `some` pages were not enough. It goes on from there: what has been
/// given back is no longer in the tables.
fn tear_down(pml4: u64, some: &mut u32) -> bool {
    let l4 = table(pml4);
    for i in 0..256 {
        if l4[i] & P == 0 { continue; }
        let l3p = l4[i] & ADDR;
        let l3 = table(l3p);
        for j in 0..512 {
            if l3[j] & P == 0 { continue; }
            let l2p = l3[j] & ADDR;
            let l2 = table(l2p);
            for k in 0..512 {
                if l2[k] & P == 0 { continue; }
                if *some == 0 { return false; }
                let l1p = l2[k] & ADDR;
                let l1 = table(l1p);
                let mut n = 1;
                for l in 0..512 {
                    let e = l1[l].get();
                    if e == 0 { continue; }
                    n += 1;
                    if e & DEV != 0 {
                        let virt = ((i as u64) << 39) | ((j as u64) << 30) | ((k as u64) << 21) | ((l as u64) << 12);
                        super::devmap::forget(pml4, virt, e & ADDR);
                    }
                    if e & (P | (1 << 10)) != 0 { if e & NOFREE == 0 && e & ADDR != 0 { pmm::free(e & ADDR); } }
                    else if e & SWP != 0 { super::swap::free(e); }
                }
                l2[k].set(0);
                pmm::free(l1p);
                *some = some.saturating_sub(n);
            }
            l3[j].set(0);
            pmm::free(l2p);
        }
        l4[i].set(0);
        pmm::free(l3p);
    }
    crate::arch::gate::twin_drop(pml4);
    pmm::free(pml4);
    true
}

/// PTE cache bits selecting the write-combining PAT entry (set up on first use).
static WC_BITS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(u64::MAX);
const PTE_PWT: u64 = 1 << 3; const PTE_PCD: u64 = 1 << 4; const PTE_PAT: u64 = 1 << 7;

pub fn wc_bits() -> u64 {
    let b = WC_BITS.load(Ordering::Relaxed);
    if b != u64::MAX { return b; }
    let has_pat = cpu::cpuid(1, 0).edx & (1 << 16) != 0;
    let bits = if !has_pat { PCD | PWT } else {
        unsafe {
            let mut pat = cpu::rdmsr(0x277);
            // reuse an existing WC entry (Limine programs one), else turn entry 7 into WC
            let idx = (0..8).find(|i| (pat >> (i * 8)) & 7 == 1).unwrap_or_else(|| {
                pat = (pat & !(0xff << 56)) | (1u64 << 56);
                cpu::wrmsr(0x277, pat);
                7
            });
            (if idx & 1 != 0 { PTE_PWT } else { 0 }) | (if idx & 2 != 0 { PTE_PCD } else { 0 }) | (if idx & 4 != 0 { PTE_PAT } else { 0 })
        }
    };
    WC_BITS.store(bits, Ordering::Relaxed);
    bits
}

/// PTE cache bits for uncached access: the PAT entry that the processor's
/// reset value and Limine both leave uncacheable.
pub fn uc_bits() -> u64 { PCD | PWT }

const WC_WINDOW: u64 = 0xffff_e000_0000_0000;
static WC_NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(WC_WINDOW);

/// Map a physical range (framebuffer) write-combining in a dedicated kernel window.
pub fn map_wc(phys: u64, len: u64) -> u64 {
    let pml4 = kernel_pml4();
    let bits = wc_bits();
    let start = super::align_down(phys, PAGE_SIZE);
    let end = super::align_up(phys + len, PAGE_SIZE);
    let base = WC_NEXT.fetch_add(super::align_up(end - start, 0x20_0000) + 0x20_0000, Ordering::Relaxed);
    let mut p = start;
    while p < end {
        map(pml4, base + (p - start), p, W | nx() | bits);
        p += PAGE_SIZE;
    }
    base + (phys - start)
}

const VMAP_WINDOW: u64 = 0xffff_d000_0000_0000;
static VMAP_NEXT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(VMAP_WINDOW);

/// Gives back what `vmap_alloc` gave; the addresses are not used again.
pub fn vmap_free(base: u64, pages: u64) {
    let pml4 = kernel_pml4();
    let frames: alloc::vec::Vec<u64> = (0..pages).filter_map(|i| translate(pml4, base + i * PAGE_SIZE)).map(|p| p & ADDR).collect();
    super::kva::unmap(base, pages * PAGE_SIZE);
    for f in frames { super::pmm::free(f); }
}

/// `pages` frames, not necessarily contiguous, mapped one after the other in a
/// kernel window (for a large boot-time buffer such as the unpacked initramfs).
pub fn vmap_alloc(pages: u64) -> Option<u64> {
    let pml4 = kernel_pml4();
    let base = VMAP_NEXT.fetch_add(super::align_up(pages * PAGE_SIZE, 0x20_0000) + 0x20_0000, Ordering::Relaxed);
    for i in 0..pages {
        let Some(f) = super::pmm::alloc() else {
            for j in 0..i { if let Some(ph) = translate(pml4, base + j * PAGE_SIZE) { super::pmm::free(ph & ADDR); } }
            return None;
        };
        if !map(pml4, base + i * PAGE_SIZE, f, W | nx()) { return None; }
    }
    Some(base)
}

/// A page that was marked as unused is used again (a processor that sets the
/// mark itself never asks). False: that was not it.
#[cfg(target_arch = "aarch64")]
pub fn touched(virt: u64) -> bool { walk(cpu::loaded(), virt, false, false).is_some_and(|e| e.used()) }
