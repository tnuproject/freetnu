//! 8253/8254 PIT used as the system tick and to calibrate the TSC.
use super::cpu::{inb, outb, rdtsc};
use core::sync::atomic::{AtomicU64, Ordering};

pub const HZ: u64 = 1000;
static TICKS: AtomicU64 = AtomicU64::new(0);
/// cycles per millisecond, and nanoseconds per cycle (32 bits of fraction)
static TSC_KHZ: AtomicU64 = AtomicU64::new(0);
static NS_PER: AtomicU64 = AtomicU64::new(0);
/// The latest time anybody was told.
static LAST: AtomicU64 = AtomicU64::new(0);
static TSC_BOOT: AtomicU64 = AtomicU64::new(0);

pub fn init() {
    let divisor = (1_193_182 / HZ) as u16;
    unsafe {
        outb(0x43, 0x36);
        outb(0x40, divisor as u8);
        outb(0x40, (divisor >> 8) as u8);
    }
}

static TSC_SOURCE: spin::Mutex<&'static str> = spin::Mutex::new("default");
pub fn tsc_source() -> &'static str { *TSC_SOURCE.lock() }

/// Calibrate the TSC. Order: CPUID leaf 15h (exact, Intel), the PIT
/// channel 2 one-shot (bounded: some modern chipsets gate the 8254 clock and
/// the old unbounded wait could stall the boot for a minute), CPUID 16h,
/// then a safe default. Works before IRQs are enabled.
pub fn calibrate_tsc() {
    use super::cpu::cpuid;
    let set = |khz: u64, src: &'static str| { set_khz(khz); *TSC_SOURCE.lock() = src; };
    let max = cpuid(0, 0).eax;
    if max >= 0x15 {
        let r = cpuid(0x15, 0);
        if r.eax != 0 && r.ebx != 0 && r.ecx != 0 {
            let hz = r.ecx as u64 * r.ebx as u64 / r.eax as u64;
            if (200_000_000..20_000_000_000).contains(&hz) { set(hz / 1000, "CPUID.15h"); return; }
        }
    }
    if let Some(khz) = pit_measure() { set(khz, "PIT"); return; }
    if max >= 0x16 {
        let base = (cpuid(0x16, 0).eax & 0xffff) as u64;
        if (200..20_000).contains(&base) { set(base * 1000, "CPUID.16h"); return; }
    }
    set(2_000_000, "assumed 2 GHz");
}

fn pit_measure() -> Option<u64> {
    unsafe {
        let count: u16 = 11932; // 10 ms
        let p61 = inb(0x61);
        outb(0x61, (p61 & !0x02) | 0x01); // gate on, speaker off
        outb(0x43, 0xB0); // ch2, lobyte/hibyte, mode 0
        outb(0x42, count as u8);
        outb(0x42, (count >> 8) as u8);
        let g = inb(0x61);
        outb(0x61, g & !1);
        outb(0x61, g | 1);
        let start = rdtsc();
        let mut ok = false;
        // bounded by TSC cycles (~0.3-1 s on any real CPU) instead of port reads
        while rdtsc() - start < 3_000_000_000 {
            if inb(0x61) & 0x20 != 0 { ok = true; break; }
        }
        let end = rdtsc();
        outb(0x61, p61);
        if !ok { return None; }
        let khz = (end - start) / 10;
        if (200_000..20_000_000).contains(&khz) { Some(khz) } else { None }
    }
}

fn set_khz(khz: u64) {
    let khz = khz.max(1);
    TSC_KHZ.store(khz, Ordering::Relaxed);
    NS_PER.store((1_000_000u64 << 32) / khz, Ordering::Relaxed);
    crate::vdso::update();
}

pub fn set_boot_tsc() { LAST.store(0, Ordering::Relaxed); TSC_BOOT.store(rdtsc(), Ordering::Relaxed); crate::vdso::update(); }
/// The counter at uptime 0, and nanoseconds per cycle (32 bits of fraction).
pub fn tsc_scale() -> (u64, u64) { (TSC_BOOT.load(Ordering::Relaxed), NS_PER.load(Ordering::Relaxed)) }

/// After suspend to RAM the counter starts anywhere: the uptime goes on from `us`.
pub fn set_uptime_us(us: u64) {
    let cycles = (us as u128 * tsc_khz() as u128 / 1000) as u64;
    TSC_BOOT.store(rdtsc().wrapping_sub(cycles), Ordering::Relaxed);
    // (somebody may have looked at the clock before it was set)
    LAST.store(us * 1000, Ordering::Relaxed);
    crate::vdso::update();
}

pub fn tick() { TICKS.fetch_add(crate::drivers::power::step(), Ordering::Relaxed); }
pub fn ticks() -> u64 { TICKS.load(Ordering::Relaxed) }
pub fn tsc_khz() -> u64 { TSC_KHZ.load(Ordering::Relaxed) }
pub fn tsc_mhz() -> u64 { tsc_khz() / 1000 }

/// Nanoseconds since boot, TSC based (falls back to the tick counter). Never
/// less than what somebody was told before, on whatever processor: the
/// counters agree to within some 100 ns only (arch::tsc).
pub fn uptime_rough() -> u64 {
    if tsc_khz() <= 1000 { return ticks() * (1_000_000_000 / HZ); }
    let cycles = (super::tsc::now().wrapping_sub(TSC_BOOT.load(Ordering::Relaxed)) as i64).max(0);
    ((cycles as u128 * NS_PER.load(Ordering::Relaxed) as u128) >> 32) as u64
}
pub fn uptime_ns() -> u64 {
    let per = NS_PER.load(Ordering::Relaxed);
    if tsc_khz() <= 1000 { return ticks() * (1_000_000_000 / HZ); }
    let cycles = (super::tsc::now().wrapping_sub(TSC_BOOT.load(Ordering::Relaxed)) as i64).max(0);
    let t = ((cycles as u128 * per as u128) >> 32) as u64;
    if super::tsc::test_apart() { return t; }
    t.max(LAST.fetch_max(t, Ordering::Relaxed))
}
/// Microseconds since boot.
pub fn uptime_us() -> u64 { uptime_ns() / 1000 }
pub fn uptime_ms() -> u64 { uptime_us() / 1000 }

/// Busy-wait (usable with interrupts off).
pub fn udelay(us: u64) {
    let start = uptime_us();
    while uptime_us() - start < us { core::hint::spin_loop(); }
}

/// Re-measure the TSC against the CMOS RTC (one full second between two
/// second-register changes). For machines without a counting PIT when CPUID
/// leaf 15h does not give the crystal frequency. Takes up to ~2 s.
pub fn calibrate_tsc_rtc() -> bool {
    let sec = || unsafe {
        // wait until no update is in progress, then read the seconds register
        let mut guard = 0u32;
        loop { outb(0x70, 0x0A); if inb(0x71) & 0x80 == 0 || guard > 1_000_000 { break; } guard += 1; }
        outb(0x70, 0x00); inb(0x71)
    };
    // bound every wait by TSC cycles at a generous 6 GHz (never longer than ~3 s)
    let limit = 6_000_000_000u64 * 3 / 2;
    let wait_change = |from: u8| -> Option<u64> {
        let start = rdtsc();
        while rdtsc() - start < limit { if sec() != from { return Some(rdtsc()); } }
        None
    };
    let s0 = sec();
    let Some(t1) = wait_change(s0) else { return false };
    let s1 = sec();
    let Some(t2) = wait_change(s1) else { return false };
    let khz = (t2 - t1) / 1000;
    if !(200_000..20_000_000).contains(&khz) { return false; }
    set_khz(khz);
    *TSC_SOURCE.lock() = "CMOS RTC";
    true
}
