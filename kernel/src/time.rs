use core::sync::atomic::{AtomicI64, AtomicU64, Ordering};
/// Wall-clock time at uptime 0, in microseconds since the epoch.
static BOOT_US: AtomicU64 = AtomicU64::new(0);
pub fn init() { BOOT_US.store(crate::drivers::rtc::unix_time() * 1_000_000, Ordering::Relaxed); crate::vdso::update(); }
/// The CMOS clock counts whole seconds: read at any moment it is up to one
/// behind, and a time server would set the clock back or forth by that much
/// while programs run. When its next second begins is seen here, soon after the
/// start; the clock only moves forward.
pub fn refine() {
    crate::kthread::spawn("rtc", || {
        static ME: u8 = 0;
        let was = BOOT_US.load(Ordering::Relaxed);
        let first = crate::drivers::rtc::unix_time();
        for _ in 0..600 {
            crate::kthread::ksleep(&ME as *const u8 as usize, 2, false);
            let t = crate::drivers::rtc::unix_time();
            if t == first { continue; }
            let late = (t * 1_000_000).saturating_sub(now_us());
            if t == first + 1 && late < 1_000_000 && BOOT_US.load(Ordering::Relaxed) == was { shift_us(late as i64); }
            return;
        }
    });
}
pub fn boot_time() -> u64 { BOOT_US.load(Ordering::Relaxed) / 1_000_000 }
/// Seconds since the epoch.
pub fn now() -> u64 { now_us() / 1_000_000 }
pub fn now_us() -> u64 { now_ns() / 1000 }
pub fn now_ns() -> u64 {
    let up = crate::arch::pit::uptime_ns();
    let f = FREQ.load(Ordering::Relaxed);
    let t = BOOT_US.load(Ordering::Relaxed) * 1000 + up;
    if f == 0 { return t; }
    let d = up.saturating_sub(FREQ_AT.load(Ordering::Relaxed) * 1000) as i128 * drift(f) as i128 >> 40;
    t.saturating_add_signed(d as i64)
}
/// `FREQ` as a fraction with 40 bits (programs count in the same way: vdso.rs).
fn drift(f: i64) -> i64 { ((f as i128) << 40).div_euclid(1_000_000 << 16) as i64 }
/// The wall clock at uptime 0 in ns, how much faster it runs, and since when.
pub fn scale() -> (u64, i64, u64) { (BOOT_US.load(Ordering::Relaxed) * 1000, drift(FREQ.load(Ordering::Relaxed)), FREQ_AT.load(Ordering::Relaxed) * 1000) }
/// How much faster the wall clock runs than the processor's counter (ppm,
/// 16 bits of fraction), and since when (uptime).
static FREQ: AtomicI64 = AtomicI64::new(0);
static FREQ_AT: AtomicU64 = AtomicU64::new(0);
/// The clock's drift, as an NTP daemon measured it.
pub fn set_freq(f: i64) {
    let (t, up) = (now_us(), crate::arch::pit::uptime_us());
    BOOT_US.store(t.saturating_sub(up), Ordering::Relaxed);
    FREQ_AT.store(up, Ordering::Relaxed);
    FREQ.store(f, Ordering::Relaxed);
    crate::vdso::update();
}
/// Correct the wall clock by a little (NTP).
pub fn shift_us(d: i64) { BOOT_US.store(BOOT_US.load(Ordering::Relaxed).saturating_add_signed(d), Ordering::Relaxed); crate::vdso::update(); }
/// settimeofday / clock_settime: move the wall clock and keep the CMOS clock
/// in step, so the next boot starts from the right time.
pub fn set_us(t: u64) {
    BOOT_US.store(t.saturating_sub(crate::arch::pit::uptime_us()), Ordering::Relaxed);
    FREQ_AT.store(crate::arch::pit::uptime_us(), Ordering::Relaxed);
    crate::vdso::update();
    crate::drivers::rtc::set_unix_time(t / 1_000_000);
    crate::klog!("time: clock set to epoch {} (CMOS clock now reads {})", t / 1_000_000, crate::drivers::rtc::unix_time());
}

/// Time spent suspended (CLOCK_BOOTTIME counts it, CLOCK_MONOTONIC does not).
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
pub fn slept_us() -> u64 { SLEPT_US.load(Ordering::Relaxed) }
/// The machine was off for `us` while the uptime stood still.
pub fn slept(us: u64) {
    BOOT_US.fetch_add(us, Ordering::Relaxed);
    SLEPT_US.fetch_add(us, Ordering::Relaxed);
    crate::vdso::update();
}
