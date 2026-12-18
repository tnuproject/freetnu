use core::sync::atomic::{AtomicU64, Ordering};
static BOOT_UNIX: AtomicU64 = AtomicU64::new(0);
pub fn init() { BOOT_UNIX.store(crate::drivers::rtc::unix_time(), Ordering::Relaxed); }
pub fn boot_time() -> u64 { BOOT_UNIX.load(Ordering::Relaxed) }
/// Seconds since the epoch.
pub fn now() -> u64 { boot_time() + crate::arch::pit::uptime_us() / 1_000_000 }
pub fn now_us() -> u64 { boot_time() * 1_000_000 + crate::arch::pit::uptime_us() }
