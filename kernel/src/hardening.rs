//! Kernel hardening: stack canaries, SMAP and the W^X audit.
//!
//! * Stack canaries: the kernel is built with `-Z stack-protector=strong`;
//!   functions with arrays or address-taken locals check a random guard
//!   word on return and stop the machine if it was overwritten.
//! * SMAP (Supervisor Mode Access Prevention): the kernel can only touch
//!   user memory inside a system call (RFLAGS.AC is set by the system call
//!   dispatcher and cleared on every trap entry) or in an explicit
//!   `user_access` section (signal frames, clear_child_tid). Any other
//!   access faults. By default the fault is logged (with the place) and the
//!   access allowed once more; `smap=strict` makes it a kernel panic,
//!   `nosmap` turns SMAP off.
//! * W^X: after boot, the kernel half of the page tables is checked for
//!   pages that are both writable and executable; such pages are made
//!   non-executable and reported.
use crate::arch::cpu;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

#[no_mangle]
pub static mut __stack_chk_guard: u64 = 0x595e_9fbd_94fd_a766;

#[no_mangle]
pub extern "C" fn __stack_chk_fail() -> ! {
    panic!("stack smashing detected: a kernel stack canary was overwritten");
}

/// Pick a random canary. Called first thing in kmain, which never returns
/// (no function that already saved the old guard returns after this).
#[inline(always)]
pub fn seed_canary() {
    let r = cpu::rdrand().unwrap_or_else(|| {
        let t = unsafe { core::arch::x86_64::_rdtsc() };
        t.wrapping_mul(0x9E37_79B9_7F4A_7C15).rotate_left(29) ^ 0xD6E8_FEB8_6659_FD93
    });
    // a zero byte first stops string overflows from copying the guard
    unsafe { core::ptr::write_volatile(&raw mut __stack_chk_guard, r & !0xff); }
}

// ---------------------------------------------------------------- SMAP

/// Read by the trap entry stub: execute CLAC (the instruction is #UD on
/// CPUs without SMAP, so it is skipped unless this is set).
#[no_mangle]
pub static SMAP_ON: AtomicBool = AtomicBool::new(false);
static STRICT: AtomicBool = AtomicBool::new(false);
static VIOLATIONS: AtomicU32 = AtomicU32::new(0);

pub fn smap_supported() -> bool { cpu::cpuid(7, 0).ebx & (1 << 20) != 0 }

/// Turn SMAP on for this CPU (BSP: decides; APs copy CR4 from the BSP).
pub fn enable_smap() -> bool {
    if crate::cmdline_arg("nosmap").is_some() || !smap_supported() { return false; }
    STRICT.store(crate::cmdline_arg("smap").map_or(false, |v| v == "strict"), Ordering::Relaxed);
    unsafe { cpu::write_cr4(cpu::read_cr4() | 1 << 21); }
    SMAP_ON.store(true, Ordering::SeqCst);
    true
}

pub fn smap_on() -> bool { SMAP_ON.load(Ordering::Relaxed) }

#[inline(always)]
pub fn stac() { if smap_on() { unsafe { core::arch::asm!("stac", options(nomem, nostack)); } } }
#[inline(always)]
pub fn clac() { if smap_on() { unsafe { core::arch::asm!("clac", options(nomem, nostack)); } } }

/// Run `f` with access to user memory allowed (restores the previous state).
pub fn user_access<R>(f: impl FnOnce() -> R) -> R {
    if !smap_on() { return f(); }
    let flags: u64;
    unsafe { core::arch::asm!("pushfq", "pop {}", out(reg) flags, options(nomem)); }
    stac();
    let r = f();
    if flags & (1 << 18) == 0 { clac(); }
    r
}

/// A kernel-mode page fault: was it SMAP refusing a user address? Then log
/// it and (unless strict) let the access through by returning with AC set.
pub fn smap_fault(tf: &mut crate::arch::idt::TrapFrame, addr: u64) -> bool {
    if !smap_on() || tf.from_user() || addr >= 0x0000_8000_0000_0000 { return false; }
    // present page, supervisor access, AC was clear
    if tf.error & 1 == 0 || tf.error & 4 != 0 || tf.rflags & (1 << 18) != 0 { return false; }
    let n = VIOLATIONS.fetch_add(1, Ordering::Relaxed);
    if n < 16 {
        crate::klog!("SMAP: kernel {} user address {:#x} at rip={:#x} outside a system call (pid {})",
            if tf.error & 2 != 0 { "wrote" } else { "read" }, addr, tf.rip, crate::proc::current_pid());
        let mut rbp = tf.rbp;
        for _ in 0..6 {
            if rbp < 0xffff_8000_0000_0000 || rbp & 7 != 0 { break; }
            let ret = unsafe { *((rbp + 8) as *const u64) };
            crate::klog!("SMAP:   called from {:#x}", ret);
            rbp = unsafe { *(rbp as *const u64) };
        }
    }
    if STRICT.load(Ordering::Relaxed) { return false; }
    tf.rflags |= 1 << 18;
    true
}

pub fn smap_violations() -> u32 { VIOLATIONS.load(Ordering::Relaxed) }

// ---------------------------------------------------------------- W^X

/// Check the kernel half of the kernel page tables for writable+executable
/// mappings and make them non-executable. Returns (fixed pages, text pages).
pub fn wx_audit() -> (u64, u64) {
    use crate::mm::phys_to_virt;
    const P: u64 = 1;
    const W: u64 = 2;
    const PS: u64 = 1 << 7;
    const NX: u64 = 1 << 63;
    const ADDR: u64 = 0x000f_ffff_ffff_f000;
    if unsafe { cpu::rdmsr(0xC000_0080) } & (1 << 11) == 0 { return (0, 0); } // no NX
    let pml4 = crate::mm::paging::kernel_pml4();
    let t4 = phys_to_virt(pml4) as *mut u64;
    let (mut fixed, mut text) = (0u64, 0u64);
    let mut check = |e: &mut u64, pages: u64, va: u64| {
        if *e & NX == 0 {
            if *e & W != 0 {
                if fixed == 0 { crate::klog!("W^X: first writable+executable kernel page at {:#x}", va); }
                *e |= NX;
                fixed += pages;
            } else { text += pages; }
        }
    };
    for i4 in 256..512u64 {
        let e4 = unsafe { &mut *t4.add(i4 as usize) };
        if *e4 & P == 0 || *e4 & NX != 0 { continue; }
        let va4 = 0xffff_0000_0000_0000 | i4 << 39;
        let t3 = phys_to_virt(*e4 & ADDR) as *mut u64;
        for i3 in 0..512u64 {
            let e3 = unsafe { &mut *t3.add(i3 as usize) };
            if *e3 & P == 0 || *e3 & NX != 0 { continue; }
            let va3 = va4 | i3 << 30;
            if *e3 & PS != 0 { check(e3, 512 * 512, va3); continue; }
            let t2 = phys_to_virt(*e3 & ADDR) as *mut u64;
            for i2 in 0..512u64 {
                let e2 = unsafe { &mut *t2.add(i2 as usize) };
                if *e2 & P == 0 || *e2 & NX != 0 { continue; }
                let va2 = va3 | i2 << 21;
                if *e2 & PS != 0 { check(e2, 512, va2); continue; }
                let t1 = phys_to_virt(*e2 & ADDR) as *mut u64;
                for i1 in 0..512u64 {
                    let e1 = unsafe { &mut *t1.add(i1 as usize) };
                    if *e1 & P == 0 { continue; }
                    check(e1, 1, va2 | i1 << 12);
                }
            }
        }
    }
    if fixed != 0 { unsafe { cpu::write_cr3(cpu::read_cr3()); } }
    (fixed, text)
}
