//! The clock without a system call. Every 64-bit program finds a small shared
//! library in its memory (AT_SYSINFO_EHDR, [vdso] in /proc/PID/maps), whose
//! functions read the processor's counter themselves; the page before it
//! ([vvar]) says how the counter becomes the time. Browsers, games and graphics
//! drivers ask for the time some hundred thousand times a second: that must not
//! cost the kernel lock.
//!
//! Where the counters of the processors cannot be made to agree (arch::tsc),
//! `MODE` is 0 and the functions make the system call.
use crate::mm::shm::ShmObj;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering::*};

/// The words of [vvar]. `SEQ` is odd while the others change.
const SEQ: usize = 0;
const MODE: usize = 1;
const TSC0: usize = 2;
const NS_PER: usize = 3; // ns per cycle, 32 bits of fraction
const WALL: usize = 4; // wall clock at uptime 0, in ns
const DRIFT: usize = 5; // how much faster the wall clock runs (40 bits of fraction)
const DRIFT_AT: usize = 6; // since when (uptime in ns)
const SLEPT: usize = 7; // CLOCK_BOOTTIME - CLOCK_MONOTONIC, in ns

/// Where the functions are in it (arch/*/vdso.rs, which count on it).
pub const CODE: usize = 0x800;

/// The shared library, one page: headers and tables, then the code.
fn image() -> Vec<u8> {
    use crate::arch::vdso::{code, functions, MACHINE, VERSION};
    let (code, fns) = (code(), functions());
    let len = code.len();
    let mut p = alloc::vec![0u8; 4096];
    p[CODE..CODE + len].copy_from_slice(code);
    // names
    let mut names: Vec<u8> = alloc::vec![0];
    let mut name = |s: &str| { let a = names.len() as u32; names.extend_from_slice(s.as_bytes()); names.push(0); a };
    let (soname, version) = (name("linux-vdso.so.1"), name(VERSION));
    let fnames = fns.map(|f| name(f.0));
    fn hash(s: &str) -> u32 { s.bytes().fold(0u32, |h, c| { let h = (h << 4).wrapping_add(c as u32); let g = h & 0xf000_0000; (h ^ g >> 24) & !g }) }
    let mut put = |at: usize, b: &[u8]| p[at..at + b.len()].copy_from_slice(b);
    let words = |w: &[u64]| -> Vec<u8> { w.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let halves = |w: &[u32]| -> Vec<u8> { w.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let (dynsym, versym, verdef, chain, dynamic, strtab) = (0x140, 0x1a0, 0x1b0, 0x210, 0x240, 0x340);
    // ELF header: 64-bit, little endian, a shared object
    put(0, &[0x7f, b'E', b'L', b'F', 2, 1, 1, 0]);
    put(16, &halves(&[3 | MACHINE << 16, 1]));
    put(24, &words(&[(CODE + fns[0].1) as u64, 64, 0]));
    put(52, &halves(&[64 | 56 << 16, 2 | 64 << 16, 0]));
    // PT_LOAD (read, execute) and PT_DYNAMIC (read)
    put(64, &words(&[1 | 5 << 32, 0, 0, 0, 4096, 4096, 4096]));
    put(120, &words(&[2 | 4 << 32, dynamic as u64, dynamic as u64, dynamic as u64, 0x100, 0x100, 8]));
    for (i, f) in fns.iter().enumerate() {
        // global function, in "section" 1
        put(dynsym + 24 * (i + 1), &words(&[fnames[i] as u64 | 0x12 << 32 | 1 << 48, (CODE + f.1) as u64, 32]));
        put(versym + 2 * (i + 1), &2u16.to_le_bytes());
    }
    // version 1 is the file itself, version 2 that of the functions
    put(verdef, &halves(&[1 | 1 << 16, 1 | 1 << 16, hash("linux-vdso.so.1"), 20, 28, soname, 0]));
    put(verdef + 28, &halves(&[1, 2 | 1 << 16, hash(VERSION), 20, 0, version, 0]));
    // one bucket with all of them
    put(chain, &halves(&[1, 4, 1, 0, 2, 3, 0]));
    put(strtab, &names);
    put(dynamic, &words(&[4, chain as u64, 5, strtab as u64, 6, dynsym as u64, 10, names.len() as u64, 11, 24, 14, soname as u64, 0x6fff_fffc, verdef as u64, 0x6fff_fffd, 2, 0x6fff_fff0, versym as u64, 0, 0]));
    assert!(strtab + names.len() <= CODE && CODE + len <= 4096);
    p
}

static PAGES: spin::Once<Arc<ShmObj>> = spin::Once::new();
/// Where the kernel writes [vvar].
static VARS: AtomicU64 = AtomicU64::new(0);

fn var(i: usize) -> Option<&'static AtomicU64> { let v = VARS.load(Relaxed); (v != 0).then(|| unsafe { &*((v + i as u64 * 8) as *const AtomicU64) }) }

/// [vvar] and [vdso], to be mapped one after the other, private and never
/// writable: a program that wants to change them gets a copy.
pub fn pages() -> &'static Arc<ShmObj> {
    PAGES.call_once(|| {
        let mut b = alloc::vec![0u8; 4096];
        b.extend_from_slice(&image());
        let o = Arc::new(ShmObj::from_bytes(&b).expect("vdso"));
        VARS.store(crate::mm::phys_to_virt(o.frame(0).expect("vdso")) as u64, Relaxed);
        update();
        o
    })
}

/// [vvar] of a task whose clocks are its own (a time namespace): there is
/// nothing in it, so the functions ask the kernel.
pub fn plain() -> &'static Arc<ShmObj> {
    static PLAIN: spin::Once<Arc<ShmObj>> = spin::Once::new();
    PLAIN.call_once(|| Arc::new(ShmObj::from_bytes(&alloc::vec![0u8; 4096]).expect("vdso")))
}

/// Give a program the page that suits its clocks.
pub fn suit(space: &crate::mm::paging::AddressSpace, own: bool) {
    let Some(mut m) = space.vmas.lock().iter().find(|m| m.name == "vvar").cloned() else { return };
    m.backing = crate::mm::paging::Backing::Shm { obj: if own { plain() } else { pages() }.clone(), offset: 0, shared: false };
    space.munmap(m.start, m.end);
    space.add_vma(m);
}

/// The clock was set, or goes on after a pause: tell the programs.
pub fn update() {
    let Some(seq) = var(SEQ) else { return };
    let n = seq.load(Relaxed);
    seq.store(n | 1, SeqCst);
    let set = |i: usize, v: u64| var(i).unwrap().store(v, SeqCst);
    let (tsc0, per) = crate::arch::pit::tsc_scale();
    let (wall, drift, at) = crate::time::scale();
    set(MODE, (crate::arch::tsc::plain() && crate::arch::pit::tsc_khz() > 1000 && crate::cmdline_arg("vdso") != Some("off")) as u64);
    set(TSC0, tsc0); set(NS_PER, per);
    set(WALL, wall); set(DRIFT, drift as u64); set(DRIFT_AT, at);
    set(SLEPT, crate::time::slept_us() * 1000);
    seq.store((n | 1) + 1, SeqCst);
}
