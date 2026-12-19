use core::sync::atomic::{AtomicU64, Ordering};
/// Wall-clock time at uptime 0, in microseconds since the epoch.
static BOOT_US: AtomicU64 = AtomicU64::new(0);
pub fn init() { BOOT_US.store(crate::drivers::rtc::unix_time() * 1_000_000, Ordering::Relaxed); }
pub fn boot_time() -> u64 { BOOT_US.load(Ordering::Relaxed) / 1_000_000 }
/// Seconds since the epoch.
pub fn now() -> u64 { now_us() / 1_000_000 }
pub fn now_us() -> u64 { BOOT_US.load(Ordering::Relaxed) + crate::arch::pit::uptime_us() }
/// settimeofday / clock_settime: move the wall clock and keep the CMOS clock
/// in step, so the next boot starts from the right time.
pub fn set_us(t: u64) {
    BOOT_US.store(t.saturating_sub(crate::arch::pit::uptime_us()), Ordering::Relaxed);
    crate::drivers::rtc::set_unix_time(t / 1_000_000);
    crate::klog!("time: clock set to epoch {} (CMOS clock now reads {})", t / 1_000_000, crate::drivers::rtc::unix_time());
}
