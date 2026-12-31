//! The clock: the system counter, whose rate the firmware says.
use super::cpu::{rdtsc, sysreg};
use core::sync::atomic::{AtomicU64, Ordering};

pub const HZ: u64 = 1000;
static TICKS: AtomicU64 = AtomicU64::new(0);
static BOOT: AtomicU64 = AtomicU64::new(0);
static HZ_OF: AtomicU64 = AtomicU64::new(0);
/// Nanoseconds per count, 32 bits of fraction.
static NS_PER: AtomicU64 = AtomicU64::new(0);

pub fn init() {}
pub fn tsc_source() -> &'static str { "CNTFRQ_EL0" }
pub fn calibrate_tsc() {
    let f = sysreg!(read "cntfrq_el0") & 0xffff_ffff;
    let f = if f < 1_000_000 { 24_000_000 } else { f };
    HZ_OF.store(f, Ordering::Relaxed);
    NS_PER.store(((1_000_000_000u128 << 32) / f as u128) as u64, Ordering::Relaxed);
}
pub fn calibrate_tsc_rtc() -> bool { false }
pub fn set_boot_tsc() { if HZ_OF.load(Ordering::Relaxed) == 0 { calibrate_tsc(); } BOOT.store(rdtsc(), Ordering::Relaxed); crate::vdso::update(); }
pub fn tsc_scale() -> (u64, u64) { (BOOT.load(Ordering::Relaxed), NS_PER.load(Ordering::Relaxed)) }
pub fn set_uptime_us(us: u64) {
    BOOT.store(rdtsc().wrapping_sub((us as u128 * HZ_OF.load(Ordering::Relaxed) as u128 / 1_000_000) as u64), Ordering::Relaxed);
    crate::vdso::update();
}
pub fn tick() { TICKS.fetch_add(crate::drivers::power::step(), Ordering::Relaxed); }
pub fn ticks() -> u64 { TICKS.load(Ordering::Relaxed) }
pub fn tsc_khz() -> u64 { HZ_OF.load(Ordering::Relaxed) / 1000 }
pub fn tsc_mhz() -> u64 { tsc_khz() / 1000 }
pub fn uptime_ns() -> u64 {
    let n = rdtsc().wrapping_sub(BOOT.load(Ordering::Relaxed));
    ((n as u128 * NS_PER.load(Ordering::Relaxed) as u128) >> 32) as u64
}
pub fn uptime_rough() -> u64 { uptime_ns() }
pub fn uptime_us() -> u64 { uptime_ns() / 1000 }
pub fn uptime_ms() -> u64 { uptime_us() / 1000 }
pub fn udelay(us: u64) { let t = uptime_us(); while uptime_us() - t < us { core::hint::spin_loop(); } }
