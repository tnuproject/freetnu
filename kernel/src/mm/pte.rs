//! One entry of a page table.
//!
//! The kernel speaks of pages with the flags in `paging` (P, W, U, NX, ...),
//! which are those of x86_64: there an entry holds just that. A processor of
//! another make has bits of its own for the same things; `get` and `set`
//! translate, and nothing outside this file knows the difference.
//!
//! An entry that is not present holds whatever the kernel put into it (a place
//! in swap, a link of the heap's lists), on every processor.
use core::ops::{BitAnd, BitAndAssign, BitOrAssign};
use core::sync::atomic::{AtomicU64, Ordering::{AcqRel, Relaxed}};

#[repr(transparent)]
#[derive(Clone, Copy)]
pub struct Pte(u64);

pub type Table = [Pte; 512];

#[cfg(target_arch = "x86_64")]
impl Pte {
    // An entry that is not there holds its address turned around: processors up
    // to 2018 look the address up in their cache before they see that the page
    // is not there, and a program could read what is at it (L1TF). Turned
    // around it is where no memory is.
    #[inline(always)] pub fn get(self) -> u64 { if self.0 & 1 != 0 || self.0 == 0 { self.0 } else { self.0 ^ super::paging::ADDR } }
    #[inline(always)] pub fn set(&mut self, v: u64) { self.0 = if v & 1 != 0 || v == 0 { v } else { v ^ super::paging::ADDR }; }
    /// The page counts as not used until the processor says otherwise.
    #[inline(always)] pub fn unused(&mut self) { self.0 &= !super::paging::A; }
}

impl Pte {
    /// Written if it is empty; false: it is not. (Also by those without the
    /// kernel lock, swift/page.rs.)
    #[cfg(target_arch = "x86_64")]
    #[inline(always)]
    pub fn fill(&mut self, v: u64) -> bool { unsafe { AtomicU64::from_ptr(&mut self.0) }.compare_exchange(0, v, AcqRel, Relaxed).is_ok() }
}

#[cfg(target_arch = "aarch64")]
mod arm {
    use super::Pte;
    use super::super::paging::{A, ADDR, COW, DEV, NOFREE, NX, P, PCD, PS, PWT, SHM, U, W};
    use core::arch::asm;

    // the processor's bits
    const VALID: u64 = 1;
    const PAGE: u64 = 1 << 1;     // a page or a table; without it a large block
    const USER: u64 = 1 << 6;
    const READ_ONLY: u64 = 1 << 7;
    const SHARED: u64 = 3 << 8;   // among all processors
    const USED: u64 = 1 << 10;    // else the first access is a fault
    const OWN: u64 = 1 << 11;     // of one address space, not global
    const PXN: u64 = 1 << 53;     // the kernel does not run it
    const UXN: u64 = 1 << 54;     // programs do not
    const FRAME: u64 = 0x0000_ffff_ffff_f000;
    // bits it leaves to us. (59 and up are not free in the entry of a table:
    // these are only ever set for pages)
    const MOVES: [(u64, u64); 5] = [(NOFREE, 1 << 55), (COW, 1 << 56), (1 << 10, 1 << 57), (SHM, 1 << 59), (DEV, 1 << 60)];

    /// Places in MAIR_EL1 (arch/aarch64/cpu.rs): ordinary memory, registers
    /// of devices, memory that gathers writes.
    const KINDS: [u64; 3] = [0 << 2, 1 << 2, 2 << 2];

    impl Pte {
        pub fn get(self) -> u64 {
            let h = self.0;
            if h & VALID == 0 { return h; }
            let mut v = P | h & FRAME;
            if h & PAGE == 0 { v |= PS; }
            if h & READ_ONLY == 0 { v |= W; }
            if h & USER != 0 { v |= U; if h & UXN != 0 { v |= NX; } } else if h & PXN != 0 { v |= NX; }
            if h & USED != 0 { v |= A; }
            match h & (7 << 2) { k if k == KINDS[1] => v |= PCD | PWT, k if k == KINDS[2] => v |= PWT, _ => {} }
            for (s, a) in MOVES { if h & a != 0 { v |= s; } }
            v
        }

        fn made(v: u64) -> u64 {
            let mut h = VALID | v & FRAME | SHARED | USED;
            if v & PS == 0 { h |= PAGE; }
            if v & W == 0 { h |= READ_ONLY; }
            if v & U != 0 { h |= USER | OWN | PXN; if v & NX != 0 { h |= UXN; } } else { h |= UXN; if v & NX != 0 { h |= PXN; } }
            h |= if v & PCD != 0 { KINDS[1] } else if v & PWT != 0 { KINDS[2] } else { KINDS[0] };
            for (s, a) in MOVES { if v & s != 0 { h |= a; } }
            h
        }

        pub fn set(&mut self, v: u64) {
            debug_assert!(v & ADDR & !FRAME == 0);
            let new = if v & P == 0 { v & !VALID } else { Self::made(v) };
            let old = self.0;
            // a program is about to run what was written through another address
            if v & (P | U | NX | PCD) == P | U && (old & VALID == 0 || old & (FRAME | UXN) != new & (FRAME | UXN)) { crate::arch::cpu::sync_code(v & FRAME); }
            unsafe {
                // Another frame at once is not allowed: in between the entry
                // has to be seen empty by everybody. (Not quite: into an empty
                // one another processor would put a page, `fill`)
                if old & new & VALID != 0 && (old ^ new) & (FRAME | 7 << 2 | PAGE) != 0 {
                    core::ptr::write_volatile(&mut self.0, 1 << 10);
                    crate::arch::cpu::flush_everywhere();
                }
                core::ptr::write_volatile(&mut self.0, new);
                asm!("dsb ishst", "isb", options(nostack, preserves_flags));
            }
        }

        pub fn fill(&mut self, v: u64) -> bool {
            // (what is to be run was written through another address)
            if v & (U | NX | PCD) == U { crate::arch::cpu::sync_code(v & FRAME); }
            let ok = unsafe { super::AtomicU64::from_ptr(&mut self.0) }.compare_exchange(0, Self::made(v), super::AcqRel, super::Relaxed).is_ok();
            unsafe { asm!("dsb ishst", "isb", options(nostack, preserves_flags)); }
            ok
        }

        pub fn unused(&mut self) { if self.0 & VALID != 0 { unsafe { super::AtomicU64::from_ptr(&mut self.0) }.fetch_and(!USED, super::Relaxed); } }
        /// The processor asks before the first access to a page marked `unused`.
        pub fn used(&mut self) -> bool {
            // (without the kernel lock: it may be about to change)
            let v = unsafe { core::ptr::read_volatile(&self.0) };
            if v & (VALID | USED) != VALID || unsafe { super::AtomicU64::from_ptr(&mut self.0) }.compare_exchange(v, v | USED, super::AcqRel, super::Relaxed).is_err() { return false; }
            unsafe { asm!("dsb ishst", "isb", options(nostack, preserves_flags)); }
            true
        }
    }
}

impl BitAnd<u64> for Pte { type Output = u64; #[inline(always)] fn bitand(self, m: u64) -> u64 { self.get() & m } }
impl BitAnd<u64> for &Pte { type Output = u64; #[inline(always)] fn bitand(self, m: u64) -> u64 { self.get() & m } }
impl BitOrAssign<u64> for Pte { #[inline(always)] fn bitor_assign(&mut self, m: u64) { let v = self.get() | m; self.set(v); } }
impl BitAndAssign<u64> for Pte { #[inline(always)] fn bitand_assign(&mut self, m: u64) { let v = self.get() & m; self.set(v); } }
impl PartialEq<u64> for Pte { #[inline(always)] fn eq(&self, v: &u64) -> bool { self.get() == *v } }
