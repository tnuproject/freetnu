pub mod pmm;
pub mod paging;
pub mod pte;
pub mod heap;
pub mod shm;
pub mod devmap;
pub mod contig;
pub mod kva;
pub mod vmas;
pub mod swap;
pub mod ksm;
pub mod ranges;

use core::sync::atomic::{AtomicU64, Ordering};

static HHDM_OFFSET: AtomicU64 = AtomicU64::new(0);

pub fn set_hhdm(off: u64) { HHDM_OFFSET.store(off, Ordering::Relaxed); }
#[inline] pub fn hhdm() -> u64 { HHDM_OFFSET.load(Ordering::Relaxed) }
#[inline] pub fn phys_to_virt(p: u64) -> *mut u8 { (p + hhdm()) as *mut u8 }

pub const PAGE_SIZE: u64 = 4096;
#[inline] pub fn align_up(v: u64, a: u64) -> u64 { (v + a - 1) & !(a - 1) }
#[inline] pub fn align_down(v: u64, a: u64) -> u64 { v & !(a - 1) }

/// Is somebody in the middle of changing what memory is whose? (guard.rs)
pub fn locked() -> bool { heap::in_use() || pmm::in_use() || kva::in_use() }
