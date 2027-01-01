//! UEFI runtime services: ResetSystem for reboot and poweroff (used after
//! ACPI, as Linux does on EFI machines), and the variables of the firmware,
//! among them the list of what the computer can start (/sys/firmware/efi/efivars,
//! as Linux has it: four bytes with the attributes, then the value).
//!
//! The firmware keeps physical addressing (SetVirtualAddressMap is never
//! called), so a call runs on a page table of its own that identity-maps the
//! low 4 GiB and what the firmware's memory map says it needs, and shares the
//! kernel half. Memory that belongs to the kernel by now can only be read
//! there: some firmware goes on using what it had while the computer started.
//! A call that goes wrong is given up (guard.rs), and the firmware is not asked
//! for anything again until the next start.
use crate::fs::vfs::{self, Device, Kind, Node};
use crate::mm::{phys_to_virt, pmm};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use spin::Mutex;

pub const RESET_COLD: u32 = 0;
pub const RESET_SHUTDOWN: u32 = 2;

static SYSTAB: AtomicU64 = AtomicU64::new(0);

pub fn init() -> bool {
    let Some(r) = crate::limine::EFI_SYSTEM_TABLE.response() else { return false };
    let mut st = r.address;
    if st == 0 { return false; }
    if st >= crate::mm::hhdm() { st -= crate::mm::hhdm(); }
    crate::mm::paging::map_phys(st, 128, false);
    // "IBI SYST" signature
    let sig = unsafe { core::ptr::read_unaligned(phys_to_virt(st) as *const u64) };
    if sig != 0x5453_5953_2049_4249 { return false; }
    // (the memory the maps are in is given back later)
    if let Some(m) = crate::limine::EFI_MEMMAP.response() {
        let (mut p, n, each) = (m.memmap, m.memmap_size, m.desc_size);
        if p >= crate::mm::hhdm() { p -= crate::mm::hhdm(); }
        // The bootloader lets the firmware choose the place, and with some it is
        // in memory that the direct map leaves out (HP Spectre 13-af0xx).
        let count = if p != 0 && (40..=4096).contains(&each) { (n / each).min(8192) } else { 0 };
        if count > 0 { crate::mm::paging::map_phys(p, count * each, false); }
        let mut v = Vec::new();
        for i in 0..count {
            let d = |o: u64| unsafe { core::ptr::read_unaligned(phys_to_virt(p + i * each + o) as *const u64) };
            let (at, pages) = (d(8), d(24));
            // (nothing that ends beyond what a processor can address)
            if at >= 1 << 52 || pages > 1 << 40 { continue; }
            v.push(Part { at, len: pages << 12, kind: d(0) as u32, runtime: d(32) >> 63 != 0 });
        }
        *PARTS.lock() = v;
    }
    if let Some(m) = crate::limine::MEMMAP.response() {
        use crate::limine::*;
        let mut v: Vec<(u64, u64)> = Vec::new();
        for e in m.entries().filter(|e| matches!(e.kind, MEMMAP_USABLE | MEMMAP_BOOTLOADER_RECLAIMABLE | MEMMAP_KERNEL_AND_MODULES)) {
            match v.last_mut() { Some(l) if l.1 == e.base => l.1 = e.base + e.length, _ => v.push((e.base, e.base + e.length)) }
        }
        *OURS.lock() = v;
    }
    // (only now can the firmware be asked for something)
    SYSTAB.store(st, Relaxed);
    true
}

pub fn available() -> bool { SYSTAB.load(Relaxed) != 0 }

fn table(phys: u64) -> &'static mut [u64; 512] { unsafe { &mut *(phys_to_virt(phys) as *mut [u64; 512]) } }

/// A line of the firmware's memory map. (Kind 11: registers of a device.)
#[allow(dead_code)]
struct Part { at: u64, len: u64, kind: u32, runtime: bool }
static PARTS: Mutex<Vec<Part>> = Mutex::new(Vec::new());
/// Memory that is the kernel's (from, to).
static OURS: Mutex<Vec<(u64, u64)>> = Mutex::new(Vec::new());
/// The page table for its calls, and the runtime table.
static CALLS: Mutex<(u64, u64)> = Mutex::new((0, 0));
/// In the middle of a call; a call has failed.
static INSIDE: AtomicBool = AtomicBool::new(false);
static BROKEN: AtomicBool = AtomicBool::new(false);
pub fn inside() -> bool { INSIDE.load(Relaxed) }

/// Identity-map the 2 MiB around `addr` (lower half only), what is the kernel's
/// read-only. False: it is there already, or cannot be.
#[cfg(target_arch = "x86_64")]
fn map_2m(pml4: u64, addr: u64) -> bool {
    const P: u64 = 1; const W: u64 = 2; const PS: u64 = 0x80; const A: u64 = 0x000f_ffff_ffff_f000;
    let (i4, i3, i2) = ((addr >> 39) & 511, (addr >> 30) & 511, (addr >> 21) & 511);
    if i4 >= 256 { return false; }
    let mut t = pml4;
    for i in [i4, i3] {
        let e = &mut table(t)[i as usize];
        if *e & P == 0 { let Some(n) = pmm::alloc_zeroed() else { return false }; *e = n | P | W; }
        t = *e & A;
    }
    let e = &mut table(t)[i2 as usize];
    if *e & P != 0 { return false; }
    let from = addr & !0x1f_ffff;
    let Some(ours) = OURS.try_lock() else { return false };
    let mine = |a: u64, n: u64| ours.iter().any(|o| o.0 < a + n && a < o.1);
    if !mine(from, 2 << 20) { *e = from | P | W | PS; return true; }
    if ours.iter().any(|o| o.0 <= from && from + (2 << 20) <= o.1) { *e = from | P | PS; return true; }
    let Some(n) = pmm::alloc_zeroed() else { return false };
    for (i, x) in table(n).iter_mut().enumerate() { let a = from + i as u64 * 4096; *x = a | P | if mine(a, 4096) { 0 } else { W }; }
    *e = n | P | W;
    true
}

/// The firmware touched `addr`, which is not mapped for it. True: now it is. Not if it
/// wants to write to memory that is the kernel's, or if its own map knows of nothing there.
pub fn fault(addr: u64, write: bool) -> bool {
    #[cfg(target_arch = "x86_64")]
    {
        let known = PARTS.try_lock().is_some_and(|p| p.iter().any(|p| (p.at..p.at + p.len).contains(&addr)));
        let ours = OURS.try_lock().is_none_or(|o| o.iter().any(|o| (o.0..o.1).contains(&addr)));
        let Some(c) = CALLS.try_lock().map(|c| *c) else { return false };
        if known && !(write && ours) && c.0 != 0 && map_2m(c.0, addr) { LATE.store(addr, Relaxed); return true; }
    }
    let _ = (addr, write);
    false
}
/// The last address that had to be mapped in the middle of a call.
static LATE: AtomicU64 = AtomicU64::new(0);

/// The page table and the runtime table, made for the first call.
fn prepare(st: u64) -> Option<(u64, u64)> {
    let mut c = CALLS.try_lock()?;
    if c.0 != 0 { return Some(*c); }
    let rt: u64 = unsafe { core::ptr::read_unaligned(phys_to_virt(st + 88) as *const u64) };
    if rt == 0 { return None; }
    crate::mm::paging::map_phys(rt, 136, false);
    let pml4 = pmm::alloc_zeroed()?;
    if crate::arch::cpu::ONE_TABLE { table(pml4)[256..].copy_from_slice(&table(crate::mm::paging::kernel_pml4())[256..]); }
    // (there a page is only what the firmware says: to guess wrong what is
    // memory and what a device does harm)
    #[cfg(not(target_arch = "x86_64"))]
    for p in PARTS.lock().iter().filter(|p| p.runtime && p.len <= 1 << 30) {
        for a in (p.at..p.at + p.len).step_by(4096) { if !crate::mm::paging::map(pml4, a, a, 2 | if p.kind == 11 { 0x18 | crate::mm::paging::NX } else { 0 }) { return None; } }
    }
    // a PC's firmware: the low 4 GiB, and what else it named
    #[cfg(target_arch = "x86_64")]
    {
        for a in (0..4u64 << 30).step_by(2 << 20) { map_2m(pml4, a); }
        let more: Vec<(u64, u64)> = PARTS.lock().iter().filter(|p| p.runtime && p.at + p.len > 4 << 30 && p.len <= 1 << 34).map(|p| (p.at & !0x1f_ffff, p.at + p.len)).chain([(st, st + 1), (rt, rt + 1)]).collect();
        for (from, to) in more { for a in (from..to).step_by(2 << 20) { map_2m(pml4, a); } }
    }
    *c = (pml4, rt);
    Some(*c)
}

/// Runs `f` on the firmware's page table; it gets the address of the function
/// at `at` in the table of runtime services. Nobody else asks for anything
/// that every processor has to answer meanwhile: the kernel's lock is held.
fn call<T>(at: u64, f: impl FnOnce(u64) -> T) -> Option<T> {
    let st = SYSTAB.load(Relaxed);
    if st == 0 || BROKEN.load(Relaxed) || INSIDE.load(Relaxed) { return None; }
    let (pml4, rt) = prepare(st)?;
    let g: u64 = unsafe { core::ptr::read_unaligned(phys_to_virt(rt + at) as *const u64) };
    if g == 0 { return None; }
    let mut fpu = crate::proc::Fpu::zeroed();
    let on = crate::arch::cpu::irq_save();
    crate::proc::fxsave_current(&mut fpu);
    crate::proc::for_firmware();
    let old = crate::arch::cpu::read_cr3();
    INSIDE.store(true, Relaxed);
    let r = crate::guard::run("firmware", || { unsafe { crate::arch::cpu::write_cr3(pml4); } f(g) });
    unsafe { crate::arch::cpu::write_cr3(old); }
    crate::arch::cpu::flush_kernel(); // (the firmware's own low addresses)
    INSIDE.store(false, Relaxed);
    crate::proc::fxrstor_current(&fpu);
    crate::arch::cpu::irq_restore(on);
    if r.is_none() { BROKEN.store(true, Relaxed); crate::klog!("efi: the firmware is not asked for anything any more"); }
    match LATE.swap(0, Relaxed) { 0 => {} a => crate::klog!("efi: the firmware needed {:#x} too, which its map does not say", a) }
    r
}

/// Call RT->ResetSystem. Returns only if the firmware call failed.
pub fn reset_system(kind: u32) {
    call(104, |f| { let reset: extern "efiapi" fn(u32, u64, u64, *const u8) = unsafe { core::mem::transmute(f) }; reset(kind, 0, 0, core::ptr::null()) });
}

/// The firmware's clock (UTC, or whatever it was set to), for a computer
/// without the PC's.
pub fn time() -> Option<u64> {
    let mut t = [0u8; 16];
    let e = call(24, |f| { let f: extern "efiapi" fn(*mut u8, *mut u8) -> u64 = unsafe { core::mem::transmute(f) }; f(t.as_mut_ptr(), core::ptr::null_mut()) })?;
    if e != 0 || !(1..=12).contains(&t[2]) || !(1..=31).contains(&t[3]) { return None; }
    let days = super::rtc::days_from_civil(u16::from_le_bytes([t[0], t[1]]) as i64, t[2] as i64, t[3] as i64);
    u64::try_from(days * 86400 + t[4] as i64 * 3600 + t[5] as i64 * 60 + t[6] as i64).ok()
}
pub fn set_time(at: u64) {
    let (y, m, d) = super::rtc::civil_from_days((at / 86400) as i64);
    let s = at % 86400;
    // (a time zone of 0x7ff: not said)
    let t: [u8; 16] = [y as u8, (y >> 8) as u8, m as u8, d as u8, (s / 3600) as u8, (s / 60 % 60) as u8, (s % 60) as u8, 0, 0, 0, 0, 0, 0xff, 0x07, 0, 0];
    call(32, |f| { let f: extern "efiapi" fn(*const u8) -> u64 = unsafe { core::mem::transmute(f) }; f(t.as_ptr()) });
}

// ------------------------------------------------------------ variables

const DIR: &str = "/sys/firmware/efi/efivars";
pub const MAGIC: i64 = 0xde5e_81e4;
const NOT_FOUND: u64 = 1 << 63 | 14;
const NO_ANSWER: u64 = 1 << 63 | 7;
const TOO_SMALL: u64 = 1 << 63 | 5;

type Guid = [u8; 16];
struct Var { name: Vec<u16>, guid: Guid, node: Arc<Node> }
/// The files, by number (Device::Efi); None: deleted.
static VARS: Mutex<Vec<Option<Var>>> = Mutex::new(Vec::new());
static TOP: Mutex<Option<Arc<Node>>> = Mutex::new(None);

fn errno(e: u64) -> i64 {
    match e & !(1 << 63) { 2 => -22, 3 => -38, 5 => -28, 8 => -30, 9 => -28, 14 => -2, 15 | 26 => -13, _ => -5 }
}

fn spelled(name: &[u16], g: &Guid) -> String {
    let h = |r: &[usize]| r.iter().map(|i| format!("{:02x}", g[*i])).collect::<String>();
    format!("{}-{}-{}-{}-{}-{}", String::from_utf16_lossy(name), h(&[3, 2, 1, 0]), h(&[5, 4]), h(&[7, 6]), h(&[8, 9]), h(&[10, 11, 12, 13, 14, 15]))
}
fn parsed(file: &str) -> Option<(Vec<u16>, Guid)> {
    let at = file.len().checked_sub(37)?;
    if !file.is_ascii() || at == 0 || file.as_bytes()[at] != b'-' { return None; }
    let u = &file[at + 1..];
    if [8, 13, 18, 23].iter().any(|i| u.as_bytes()[*i] != b'-') { return None; }
    let hex: String = u.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 { return None; }
    let mut b = [0u8; 16];
    for i in 0..16 { b[i] = u8::from_str_radix(hex.get(i * 2..i * 2 + 2)?, 16).ok()?; }
    let g = [b[3], b[2], b[1], b[0], b[5], b[4], b[7], b[6], b[8], b[9], b[10], b[11], b[12], b[13], b[14], b[15]];
    Some((file[..at].encode_utf16().collect(), g))
}

fn next(name: &mut Vec<u16>, guid: &mut Guid) -> Result<(), u64> {
    // name: with its zero, and room
    let mut size = 0u64;
    let mut e = NOT_FOUND;
    for _ in 0..3 {
        size = (name.len() * 2) as u64;
        e = call(80, |f| { let f: extern "efiapi" fn(*mut u64, *mut u16, *mut Guid) -> u64 = unsafe { core::mem::transmute(f) }; f(&mut size, name.as_mut_ptr(), guid) }).unwrap_or(NO_ANSWER);
        if e != TOO_SMALL || size > 65536 { break; }
        name.resize((size as usize).div_ceil(2) + 1, 0);
    }
    if e == 0 { Ok(()) } else { Err(e) }
}

/// Attributes and value.
fn get(name: &[u16], guid: &Guid) -> Result<(u32, Vec<u8>), u64> {
    let mut n = name.to_vec();
    n.push(0);
    let (mut v, mut attr) = (vec![0u8; 1024], 0u32);
    for _ in 0..3 {
        let mut size = v.len() as u64;
        let e = call(72, |f| { let f: extern "efiapi" fn(*const u16, *const Guid, *mut u32, *mut u64, *mut u8) -> u64 = unsafe { core::mem::transmute(f) }; f(n.as_ptr(), guid, &mut attr, &mut size, v.as_mut_ptr()) }).unwrap_or(NO_ANSWER);
        if e == TOO_SMALL && size <= 1 << 20 { v.resize(size as usize, 0); continue; }
        if e != 0 { return Err(e); }
        v.truncate(size as usize);
        return Ok((attr, v));
    }
    Err(TOO_SMALL)
}

/// An empty value deletes it.
fn set(name: &[u16], guid: &Guid, attr: u32, v: &[u8]) -> Result<(), u64> {
    let mut n = name.to_vec();
    n.push(0);
    // (what a program wrote is in its memory, which the firmware does not see)
    let v = v.to_vec();
    let e = call(88, |f| { let f: extern "efiapi" fn(*const u16, *const Guid, u32, u64, *const u8) -> u64 = unsafe { core::mem::transmute(f) }; f(n.as_ptr(), guid, attr, v.len() as u64, v.as_ptr()) }).unwrap_or(1 << 63 | 3);
    if e == 0 { Ok(()) } else { Err(e) }
}

fn file(name: Vec<u16>, guid: Guid, mode: u32) -> Arc<Node> {
    let mut l = VARS.lock();
    let at = l.iter().position(|v| v.is_none()).unwrap_or(l.len());
    let node = Node::new(Kind::Dev(Device::Efi(at as u16)), mode, 0, 0);
    let v = Some(Var { name, guid, node: node.clone() });
    if at == l.len() { l.push(v); } else { l[at] = v; }
    node
}

/// The directory of the variables. What is in it is asked when somebody looks: that
/// is a few hundred calls of code nobody here has seen, for a list only installers read.
pub fn init_files() {
    if !available() || vfs::mkdir_p(DIR, 0o755, 0, 0).is_err() { return; }
    let Ok(top) = vfs::lookup(DIR, true) else { return };
    { let mut g = top.inner.lock(); (g.vol, g.loaded) = (UNREAD, false); }
    *TOP.lock() = Some(top);
}
/// The volume of a directory that nobody has looked into (vfs::ensure_dir).
pub const UNREAD: u16 = u16::MAX - 4;
pub fn fill(dir: &Node) {
    { let mut g = dir.inner.lock(); if g.loaded { return; } (g.vol, g.loaded) = (0, true); }
    let (mut name, mut guid) = (vec![0u16; 512], [0u8; 16]);
    let mut all = Vec::new();
    // (some firmware never ends)
    while all.len() < 2000 {
        match next(&mut name, &mut guid) {
            Ok(()) => { let n: Vec<u16> = name.iter().copied().take_while(|c| *c != 0).collect(); if all.contains(&(n.clone(), guid)) { break; } all.push((n, guid)); }
            Err(_) => break,
        }
    }
    if all.is_empty() { crate::klog!("efi: the firmware does not tell its variables"); return; }
    crate::klog!("efi: {} variables in {}", all.len(), DIR);
    for (n, g) in all { let s = spelled(&n, &g); if !s.contains('/') { let f = file(n, g, 0o644); if let Kind::Dir(m) = &mut dir.inner.lock().kind { m.insert(s, f); } } }
}

/// The kernel's own variables (laststop.rs).
const OWN: Guid = [0x3e, 0x51, 0x9c, 0x72, 0x08, 0xd4, 0x6b, 0x4f, 0x9a, 0x17, 0xe2, 0x5d, 0x40, 0xb8, 0x63, 0xc1];
pub fn own(name: &str) -> Option<Vec<u8>> { get(&name.encode_utf16().collect::<Vec<u16>>(), &OWN).ok().map(|v| v.1) }
/// Kept while the computer is off; an empty value deletes it. Not where little room is
/// left: some computers do not start any more when theirs is full.
pub fn set_own(name: &str, v: &[u8]) -> bool {
    let n: Vec<u16> = name.encode_utf16().collect();
    if v.is_empty() { return set(&n, &OWN, 7, v).is_ok(); }
    let (mut most, mut left, mut each) = (0u64, 0u64, 0u64);
    let Some(rt) = CALLS.try_lock().map(|c| c.1).filter(|r| *r != 0) else { return false };
    // (asked for since UEFI 2.0)
    if unsafe { core::ptr::read_unaligned(phys_to_virt(rt + 8) as *const u32) } < 2 << 16 { return false; }
    let e = call(128, |f| { let f: extern "efiapi" fn(u32, *mut u64, *mut u64, *mut u64) -> u64 = unsafe { core::mem::transmute(f) }; f(7, &mut most, &mut left, &mut each) });
    e == Some(0) && left >= 8192 + v.len() as u64 && set(&n, &OWN, 7, v).is_ok()
}
pub fn dir() -> Option<Arc<Node>> { TOP.lock().clone() }
fn ours(dir: &Arc<Node>) -> bool { TOP.lock().as_ref().is_some_and(|t| Arc::ptr_eq(t, dir)) }

fn var(id: u16) -> Option<(Vec<u16>, Guid)> { VARS.lock().get(id as usize)?.as_ref().map(|v| (v.name.clone(), v.guid)) }

pub fn read(id: u16) -> Result<Vec<u8>, i64> {
    let (n, g) = var(id).ok_or(-2i64)?;
    match get(&n, &g) {
        Ok((a, v)) => { let mut b = a.to_le_bytes().to_vec(); b.extend(v); Ok(b) }
        // (made, not written yet)
        Err(NOT_FOUND) => Ok(Vec::new()),
        Err(e) => Err(errno(e)),
    }
}

pub fn write(id: u16, data: &[u8]) -> i64 {
    let Some((n, g)) = var(id) else { return -2 };
    if data.len() < 4 || data.len() > 1 << 20 { return -22; }
    let attr = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
    match set(&n, &g, attr, &data[4..]) { Ok(()) => data.len() as i64, Err(e) => errno(e) }
}

/// Is `name` to be made in the directory of the variables? None: another one.
pub fn make(dir: &Arc<Node>, name: &str, kind: &Kind) -> Option<Result<Arc<Node>, i64>> {
    if !ours(dir) { return None; }
    if !matches!(kind, Kind::File(_)) { return Some(Err(-1)); }
    vfs::ensure_dir(dir);
    let Some((n, g)) = parsed(name) else { return Some(Err(-22)) };
    let mut d = dir.inner.lock();
    let Kind::Dir(m) = &mut d.kind else { return Some(Err(-20)) };
    if m.contains_key(name) { return Some(Err(-17)); }
    let f = file(n, g, 0o644);
    m.insert(name.to_string(), f.clone());
    Some(Ok(f))
}

pub fn remove(dir: &Arc<Node>, name: &str, want_dir: bool) -> Option<Result<(), i64>> {
    if !ours(dir) { return None; }
    if want_dir { return Some(Err(-20)); }
    let node = match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None };
    let Some(node) = node else { return Some(Err(-2)) };
    let Some(id) = VARS.lock().iter().position(|v| v.as_ref().is_some_and(|v| Arc::ptr_eq(&v.node, &node))) else { return Some(Err(-1)) };
    if let Some((n, g)) = var(id as u16) {
        // (with the attributes it has, or some firmware refuses)
        match get(&n, &g).and_then(|(a, _)| set(&n, &g, a, &[])) { Ok(()) | Err(NOT_FOUND) => {} Err(e) => return Some(Err(errno(e))) }
    }
    VARS.lock()[id] = None;
    node.inner.lock().nlink = 0;
    if let Kind::Dir(m) = &mut dir.inner.lock().kind { m.remove(name); }
    Some(Ok(()))
}
/// (Nothing is renamed there.)
pub fn holds(dir: &Arc<Node>) -> bool { ours(dir) }
