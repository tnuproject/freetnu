use crate::drivers::rtc::AHEAD;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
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
        // (as the clock says it: what it is ahead of UTC may be told meanwhile)
        let there = |t: u64| t.wrapping_add_signed(AHEAD.load(Ordering::Relaxed));
        let start = || BOOT_US.load(Ordering::Relaxed).wrapping_add_signed(AHEAD.load(Ordering::Relaxed) * 1_000_000);
        let was = start();
        let first = there(crate::drivers::rtc::unix_time());
        for _ in 0..600 {
            crate::kthread::ksleep(&ME as *const u8 as usize, 2, false);
            let t = crate::drivers::rtc::unix_time();
            if there(t) == first { continue; }
            let late = (t * 1_000_000).saturating_sub(now_us());
            if there(t) == first + 1 && late < 1_000_000 && start() == was { shift_us(late as i64); }
            return;
        }
    });
}
pub fn boot_time() -> u64 { BOOT_US.load(Ordering::Relaxed) / 1_000_000 }
/// Seconds since the epoch.
pub fn now() -> u64 { now_us() / 1_000_000 }
pub fn now_us() -> u64 { now_ns() / 1000 }
/// The same without asking what others were told: it may be a little behind.
pub fn rough_ns() -> u64 { BOOT_US.load(Ordering::Relaxed) * 1000 + crate::arch::pit::uptime_rough() }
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
pub fn shift_us(d: i64) {
    BOOT_US.store(BOOT_US.load(Ordering::Relaxed).saturating_add_signed(d), Ordering::Relaxed);
    crate::vdso::update();
    moved(d * 1000, false, false);
}
/// The wall clock was moved by `d` ns (`set`: to another time, not by a
/// correction; `slept`: the machine did not count so many): who waits for a
/// time of it wakes up sooner or later.
fn moved(d: i64, set: bool, slept: bool) {
    if d == 0 { return; }
    crate::proc::clock_moved(d, slept);
    crate::fs::anonfd::clock_moved(d, set, slept);
    crate::proc::timers::changed();
}
/// settimeofday / clock_settime: move the wall clock and keep the CMOS clock
/// in step, so the next boot starts from the right time.
pub fn set_us(t: u64) {
    KNOWN.store(true, Ordering::Relaxed);
    let was = now_us();
    BOOT_US.store(t.saturating_sub(crate::arch::pit::uptime_us()), Ordering::Relaxed);
    FREQ_AT.store(crate::arch::pit::uptime_us(), Ordering::Relaxed);
    crate::vdso::update();
    moved((t as i64 - was as i64).saturating_mul(1000), true, false);
    crate::drivers::rtc::set_unix_time(t / 1_000_000);
    crate::klog!("time: clock set to epoch {} (CMOS clock now reads {})", t / 1_000_000, crate::drivers::rtc::unix_time());
}

/// The time is known from elsewhere than the CMOS clock as it was read at the start.
static KNOWN: AtomicBool = AtomicBool::new(false);
/// settimeofday with a zone and no time: the CMOS clock is so many seconds
/// ahead of UTC. The first time this corrects what was read from it at the
/// start; later on the clock itself is set anew.
pub fn zone(ahead: i64) {
    let was = AHEAD.swap(ahead, Ordering::Relaxed);
    if !KNOWN.swap(true, Ordering::Relaxed) { shift_us((was - ahead) * 1_000_000); }
    else if was != ahead { crate::drivers::rtc::set_unix_time(now()); }
    crate::klog!("time: the CMOS clock is {} minutes ahead of UTC", ahead / 60);
}

/// Time spent suspended (CLOCK_BOOTTIME counts it, CLOCK_MONOTONIC does not).
static SLEPT_US: AtomicU64 = AtomicU64::new(0);
pub fn slept_us() -> u64 { SLEPT_US.load(Ordering::Relaxed) }
/// The machine was off for `us` while the uptime stood still.
pub fn slept(us: u64) {
    BOOT_US.fetch_add(us, Ordering::Relaxed);
    SLEPT_US.fetch_add(us, Ordering::Relaxed);
    crate::vdso::update();
    moved(us as i64 * 1000, true, true);
}
