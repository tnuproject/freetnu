//! Power management: CPU frequency scaling and suspend-to-idle.
//!
//! CPU frequency (cpufreq, Linux's intel_pstate interface):
//! * Intel HWP (Speed Shift, CPUID.06h:EAX[7]): the CPU picks its own
//!   frequency between a minimum and a maximum performance level, steered by
//!   an energy/performance preference (EPP). Profiles: `performance`
//!   (EPP 0), `balance_performance` (default, 0x80), `balance_power` (0xC0),
//!   `power` (0xFF, maximum capped at the guaranteed level).
//! * Older Intel processors and AMD: cpufreq.rs, with the same files.
//! * Virtual machines, and processors that are not known: no cpufreq
//!   directory; the firmware's P-state control stays.
//! Every CPU applies a change at its next timer tick.
//!
//! Files: /sys/devices/system/cpu/cpufreq/policy0/{scaling_driver,
//! scaling_governor, scaling_available_governors,
//! energy_performance_preference, energy_performance_available_preferences,
//! cpuinfo_min_freq, cpuinfo_max_freq, scaling_min_freq, scaling_max_freq,
//! scaling_cur_freq, base_frequency, affected_cpus, related_cpus},
//! /sys/devices/system/cpu/intel_pstate/{status, no_turbo} (Intel),
//! /sys/devices/system/cpu/cpufreq/boost (the others).
//!
//! Suspend: `echo mem > /sys/power/state` does what /sys/power/mem_sleep
//! says (`deep`: to RAM, S3; `s2idle`), `freeze` is always s2idle. The work
//! is in sleep.rs; here is what the rest of the kernel asks (may this task
//! run?) and the idle wait of s2idle: the processors are in their deepest
//! state, the boot processor looks every 200 ms for a key, the power button,
//! the lid or the clock's alarm (/sys/class/rtc/rtc0/wakealarm).
use crate::fs::vfs::{self, Device, Kind};
use super::cpufreq;
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};

const A_STATE: u16 = 1000;
const A_MEM_SLEEP: u16 = 1001;
const A_GOOD: u16 = 1002;
const A_BAD: u16 = 1003;
const A_ALARM: u16 = 1040;
const A_EPOCH: u16 = 1041;
const A_RTCNAME: u16 = 1042;
const A_DRIVER: u16 = 1010;
const A_GOV: u16 = 1011;
const A_GOVS: u16 = 1012;
const A_EPP: u16 = 1013;
const A_EPPS: u16 = 1014;
const A_MIN: u16 = 1015;
const A_MAX: u16 = 1016;
const A_SMIN: u16 = 1017;
const A_SMAX: u16 = 1018;
const A_CUR: u16 = 1019;
const A_BASE: u16 = 1020;
const A_CPUS: u16 = 1021;
const A_STATUS: u16 = 1030;
const A_NOTURBO: u16 = 1031;
const A_BOOST: u16 = 1032;

#[derive(Clone, Copy, PartialEq)]
enum Kind2 { None, Hwp, Own(cpufreq::Way) }

static MODE: spin::Once<Kind2> = spin::Once::new();
static HAS_EPP: AtomicBool = AtomicBool::new(false);
static HAS_APERF: AtomicBool = AtomicBool::new(false);
/// performance levels (HWP, CPPC), ratios or steps (cpufreq.rs): lowest, guaranteed/base, highest
static LOWEST: AtomicU32 = AtomicU32::new(0);
static BASE: AtomicU32 = AtomicU32::new(0);
static HIGHEST: AtomicU32 = AtomicU32::new(0);
/// the selected EPP (HWP) and whether turbo is off
static EPP: AtomicU8 = AtomicU8::new(0x80);
static NO_TURBO: AtomicBool = AtomicBool::new(false);
/// bumped on every change; each CPU re-applies when it sees a new value
static EPOCH: AtomicU32 = AtomicU32::new(1);
static APPLIED: [AtomicU32; crate::arch::smp::MAX_CPUS] = [const { AtomicU32::new(0) }; crate::arch::smp::MAX_CPUS];
/// APERF/MPERF of the last scaling_cur_freq read, per CPU
static LAST_AM: [(AtomicU64, AtomicU64); crate::arch::smp::MAX_CPUS] = [const { (AtomicU64::new(0), AtomicU64::new(0)) }; crate::arch::smp::MAX_CPUS];

fn mode() -> Kind2 { MODE.get().copied().unwrap_or(Kind2::None) }
/// Are there counters of the work done (APERF, MPERF)?
pub fn counts() -> bool { HAS_APERF.load(Relaxed) }

const EPPS: [(&str, u8); 4] = [("performance", 0), ("balance_performance", 0x80), ("balance_power", 0xC0), ("power", 0xFF)];

/// Detect the frequency control of the boot CPU (call once, on the BSP).
pub fn init() {
    use crate::arch::cpu::{cpuid, rdmsr};
    let mut vb = [0u8; 12];
    let maker = crate::arch::cpu::vendor(&mut vb);
    let (intel, amd) = (maker == "GenuineIntel", maker == "AuthenticAMD" || maker == "HygonGenuine");
    let leaf6 = if cpuid(0, 0).eax >= 6 { cpuid(6, 0).eax } else { 0 };
    HAS_APERF.store(cpuid(0, 0).eax >= 6 && cpuid(6, 0).ecx & 1 != 0, Relaxed);
    if crate::cmdline_arg("nocpufreq").is_some() {
        crate::klog!("cpufreq: off (nocpufreq)");
    } else if intel && leaf6 & (1 << 7) != 0 {
        unsafe { crate::arch::cpu::wrmsr(0x770, 1); } // IA32_PM_ENABLE: hand control to HWP
        let cap = unsafe { rdmsr(0x771) };
        HIGHEST.store((cap & 0xff) as u32, Relaxed);
        BASE.store(((cap >> 8) & 0xff) as u32, Relaxed);
        LOWEST.store(((cap >> 24) & 0xff) as u32, Relaxed);
        HAS_EPP.store(leaf6 & (1 << 10) != 0, Relaxed);
        MODE.call_once(|| Kind2::Hwp);
        crate::klog!("cpufreq: Intel HWP (Speed Shift), {}-{} MHz (base {} MHz){}", LOWEST.load(Relaxed) * 100, HIGHEST.load(Relaxed) * 100,
            BASE.load(Relaxed) * 100, if HAS_EPP.load(Relaxed) { ", energy/performance preference" } else { "" });
    } else {
        match cpufreq::find(intel, amd) {
            Ok(f) => {
                LOWEST.store(f.low, Relaxed); BASE.store(f.base, Relaxed); HIGHEST.store(f.high, Relaxed);
                MODE.call_once(|| Kind2::Own(f.way));
                crate::klog!("cpufreq: {}, {}-{} MHz (base {} MHz)", f.text, khz(f.low) / 1000, khz(f.high) / 1000, khz(f.base) / 1000);
            }
            Err(e) => crate::klog!("cpufreq: {}", e),
        }
    }
    publish();
    cpu_tick();
}

/// Each CPU's timer tick: apply a new frequency setting to this CPU.
pub fn cpu_tick() {
    let m = mode();
    if m == Kind2::None { return; }
    let id = crate::arch::smp::id();
    let e = EPOCH.load(Relaxed);
    let new = APPLIED[id].swap(e, Relaxed) != e;
    if let Kind2::Own(way) = m {
        cpufreq::tick(way, new, EPP.load(Relaxed), !NO_TURBO.load(Relaxed), (LOWEST.load(Relaxed), BASE.load(Relaxed), HIGHEST.load(Relaxed)));
        return;
    }
    if !new { return; }
    let (lo, base, hi) = (LOWEST.load(Relaxed) as u64, BASE.load(Relaxed) as u64, HIGHEST.load(Relaxed) as u64);
    let epp = EPP.load(Relaxed) as u64;
    let top = if NO_TURBO.load(Relaxed) || epp == 0xFF { base } else { hi };
    unsafe {
        match m {
            Kind2::Hwp => {
                crate::arch::cpu::wrmsr(0x770, 1);
                let min = if epp == 0 { base.min(top) } else { lo };
                let mut req = min | top << 8; // desired 0 = autonomous
                if HAS_EPP.load(Relaxed) { req |= epp << 24; }
                crate::arch::cpu::wrmsr(0x774, req);
            }
            _ => {}
        }
    }
}

fn file(p: &str, id: u16, mode: u32) {
    let _ = vfs::unlink(p, false);
    let _ = vfs::create(p, Kind::Dev(Device::Attr(id)), mode, 0, 0);
}

fn publish() {
    let _ = vfs::mkdir_p("/sys/power", 0o755, 0, 0);
    file("/sys/power/state", A_STATE, 0o644);
    file("/sys/power/mem_sleep", A_MEM_SLEEP, 0o644);
    let _ = vfs::mkdir_p("/sys/power/suspend_stats", 0o755, 0, 0);
    file("/sys/power/suspend_stats/success", A_GOOD, 0o444);
    file("/sys/power/suspend_stats/fail", A_BAD, 0o444);
    let _ = vfs::mkdir_p("/sys/class/rtc/rtc0", 0o755, 0, 0);
    file("/sys/class/rtc/rtc0/wakealarm", A_ALARM, 0o644);
    file("/sys/class/rtc/rtc0/since_epoch", A_EPOCH, 0o444);
    file("/sys/class/rtc/rtc0/name", A_RTCNAME, 0o444);
    let _ = vfs::create("/sys/class/rtc/rtc0/dev", vfs::Kind::File(b"249:0\n".to_vec()), 0o444, 0, 0);
    let _ = vfs::create("/sys/class/rtc/rtc0/uevent", vfs::Kind::File(b"MAJOR=249\nMINOR=0\nDEVNAME=rtc0\n".to_vec()), 0o644, 0, 0);
    if mode() == Kind2::None { return; }
    let d = "/sys/devices/system/cpu/cpufreq/policy0";
    let _ = vfs::mkdir_p(d, 0o755, 0, 0);
    for (n, id, m) in [("scaling_driver", A_DRIVER, 0o444), ("scaling_governor", A_GOV, 0o644), ("scaling_available_governors", A_GOVS, 0o444),
        ("cpuinfo_min_freq", A_MIN, 0o444), ("cpuinfo_max_freq", A_MAX, 0o444), ("scaling_min_freq", A_SMIN, 0o444),
        ("scaling_max_freq", A_SMAX, 0o444), ("scaling_cur_freq", A_CUR, 0o444), ("base_frequency", A_BASE, 0o444),
        ("affected_cpus", A_CPUS, 0o444), ("related_cpus", A_CPUS, 0o444)] {
        file(&format!("{}/{}", d, n), id, m);
    }
    if mode() != Kind2::Hwp || HAS_EPP.load(Relaxed) {
        file(&format!("{}/energy_performance_preference", d), A_EPP, 0o644);
        file(&format!("{}/energy_performance_available_preferences", d), A_EPPS, 0o444);
    }
    let mut vb = [0u8; 12];
    if crate::arch::cpu::vendor(&mut vb) != "GenuineIntel" { file("/sys/devices/system/cpu/cpufreq/boost", A_BOOST, 0o644); return; }
    let p = "/sys/devices/system/cpu/intel_pstate";
    let _ = vfs::mkdir_p(p, 0o755, 0, 0);
    file(&format!("{}/status", p), A_STATUS, 0o444);
    file(&format!("{}/no_turbo", p), A_NOTURBO, 0o644);
}

/// After the application processors are up: /sys/.../cpuN/cpufreq links.
pub fn publish_cpus(n: usize) {
    if mode() == Kind2::None { return; }
    for i in 0..n {
        let l = format!("/sys/devices/system/cpu/cpu{}/cpufreq", i);
        let _ = vfs::unlink(&l, false);
        let _ = vfs::create(&l, Kind::Symlink(String::from("../cpufreq/policy0")), 0o777, 0, 0);
    }
}

fn khz(level: u32) -> u64 { match mode() { Kind2::Own(w) => cpufreq::khz(w, level), _ => level as u64 * 100_000 } }

/// Current frequency of the calling CPU from APERF/MPERF since the last read.
fn cur_khz() -> u64 {
    if !HAS_APERF.load(Relaxed) { return khz(BASE.load(Relaxed)); }
    let id = crate::arch::smp::id();
    let (a, m) = unsafe { (crate::arch::cpu::rdmsr(0xE8), crate::arch::cpu::rdmsr(0xE7)) };
    let (pa, pm) = (LAST_AM[id].0.swap(a, Relaxed), LAST_AM[id].1.swap(m, Relaxed));
    let (da, dm) = (a.wrapping_sub(pa), m.wrapping_sub(pm));
    let base = crate::arch::pit::tsc_mhz() * 1000;
    if pa == 0 || dm == 0 { return base; }
    (base as u128 * da as u128 / dm as u128) as u64
}

pub fn attr_read(id: u16) -> String {
    let (lo, base, hi) = (LOWEST.load(Relaxed), BASE.load(Relaxed), HIGHEST.load(Relaxed));
    let epp = EPP.load(Relaxed);
    let top = if NO_TURBO.load(Relaxed) || epp == 0xFF { base } else { hi };
    match id {
        A_STATE => String::from("freeze mem\n"),
        A_MEM_SLEEP => String::from(if super::sleep::deep().is_err() { "[s2idle]\n" } else if to_ram() { "s2idle [deep]\n" } else { "[s2idle] deep\n" }),
        A_GOOD => format!("{}\n", super::sleep::GOOD.load(Relaxed)),
        A_BAD => format!("{}\n", super::sleep::BAD.load(Relaxed)),
        A_ALARM => match super::rtc::alarm() { a if a > super::rtc::unix_time() => format!("{}\n", a), _ => String::new() },
        A_EPOCH => format!("{}\n", super::rtc::unix_time()),
        A_RTCNAME => String::from("rtc_cmos rtc_cmos\n"),
        A_DRIVER => String::from(match mode() { Kind2::Hwp => "intel_pstate\n", Kind2::Own(cpufreq::Way::Cppc) => "amd-pstate-epp\n", Kind2::Own(cpufreq::Way::Steps) => "acpi-cpufreq\n", _ => "intel_cpufreq\n" }),
        A_GOV => String::from(if epp != 0 { "powersave\n" } else { "performance\n" }),
        A_GOVS => String::from("performance powersave\n"),
        A_EPP => format!("{}\n", EPPS.iter().find(|e| e.1 == epp).map(|e| e.0).unwrap_or("default")),
        A_EPPS => String::from("default performance balance_performance balance_power power\n"),
        A_MIN => format!("{}\n", khz(lo)),
        A_MAX => format!("{}\n", khz(hi)),
        A_SMIN => format!("{}\n", khz(if epp == 0 { base } else { lo })),
        A_SMAX => format!("{}\n", khz(top)),
        A_CUR => format!("{}\n", cur_khz()),
        A_BASE => format!("{}\n", khz(base)),
        A_CPUS => {
            let n = crate::arch::smp::count();
            let mut s: String = (0..n).map(|i| format!("{} ", i)).collect();
            s.pop();
            s.push('\n');
            s
        }
        A_STATUS => String::from(if mode() == Kind2::Hwp { "active\n" } else { "passive\n" }),
        A_NOTURBO => format!("{}\n", NO_TURBO.load(Relaxed) as u8),
        A_BOOST => format!("{}\n", !NO_TURBO.load(Relaxed) as u8),
        _ => String::new(),
    }
}

pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    let v = core::str::from_utf8(data).unwrap_or("").trim();
    match id {
        A_STATE => match v {
            "freeze" | "mem" => match super::sleep::request(v == "mem" && to_ram()) { 0 => data.len() as i64, e => e },
            _ => -22,
        },
        A_MEM_SLEEP => match v {
            "s2idle" => { MEM.store(1, Relaxed); data.len() as i64 }
            "deep" => match super::sleep::deep() {
                Ok(()) => { MEM.store(2, Relaxed); data.len() as i64 }
                Err(e) => { crate::klog!("PM: no suspend to RAM: {}", e); -22 }
            },
            _ => -22,
        },
        A_ALARM => {
            // seconds since the epoch, or from now with a plus sign
            let (rel, n) = match v.strip_prefix('+') { Some(n) => (true, n), None => (false, v) };
            let Ok(t) = n.trim_start_matches('=').parse::<u64>() else { return -22 };
            let t = if rel { super::rtc::unix_time() + t } else { t };
            if t != 0 && super::rtc::alarm() > super::rtc::unix_time() { return -16; }
            if super::rtc::set_alarm(t) { data.len() as i64 } else { -22 }
        }
        A_GOV => {
            match v {
                "performance" => EPP.store(0, Relaxed),
                // the balanced choice, as intel_pstate
                "powersave" => EPP.store(0x80, Relaxed),
                _ => return -22,
            }
            EPOCH.fetch_add(1, Relaxed);
            cpu_tick();
            data.len() as i64
        }
        A_EPP => {
            let e = if v == "default" { 0x80 } else if let Some(e) = EPPS.iter().find(|e| e.0 == v) { e.1 } else if let Ok(n) = v.parse::<u8>() { n } else { return -22 };
            EPP.store(e, Relaxed);
            EPOCH.fetch_add(1, Relaxed);
            cpu_tick();
            data.len() as i64
        }
        A_NOTURBO | A_BOOST => {
            NO_TURBO.store((v == "1") == (id == A_NOTURBO), Relaxed);
            EPOCH.fetch_add(1, Relaxed);
            cpu_tick();
            data.len() as i64
        }
        _ => -1,
    }
}

// ---------------------------------------------------------------- suspend

/// What `mem` means: 0 the firmware's preference, 1 s2idle, 2 deep.
static MEM: AtomicU8 = AtomicU8::new(0);
fn to_ram() -> bool {
    match MEM.load(Relaxed) { 1 => false, 2 => true, _ => !super::acpi::prefers_idle() && super::sleep::deep().is_ok() }
}

/// 0: everything runs; 1: programs stop where they enter user mode or sleep,
/// what is inside the kernel goes on, kernel threads run; 2: only `ONLY` runs.
static LEVEL: AtomicU8 = AtomicU8::new(0);
static ONLY: AtomicU32 = AtomicU32::new(0);

pub fn freeze(level: u8, only: u32) { ONLY.store(only, Relaxed); LEVEL.store(level, Relaxed); }
pub fn frozen() -> bool { LEVEL.load(Relaxed) != 0 }
/// For the scheduler: may this task run now?
pub fn may_run(p: &crate::proc::Process) -> bool {
    match LEVEL.load(Relaxed) { 0 => true, 1 => p.kthread || p.kctx, _ => p.pid == ONLY.load(Relaxed) }
}

/// The processors lost what they knew: apply the frequency settings again.
pub fn lost() { EPOCH.fetch_add(1, Relaxed); cpu_tick(); }

static WAITING: AtomicBool = AtomicBool::new(false);
static WAKE_BASE: AtomicU64 = AtomicU64::new(0);
static SINCE: AtomicU64 = AtomicU64::new(0);
static REASON: AtomicU8 = AtomicU8::new(0);
/// Between two looks for a reason to wake up. The keyboard, and what the
/// firmware reports with its interrupt (acpi::listen), do not wait for that.
/// Every look takes the processor out of its deepest state, and the platform
/// with it.
const LOOK_MS: u64 = 1000;
static NEXT: AtomicU64 = AtomicU64::new(0);
/// An event came in: the next tick is soon, and looks.
pub fn look_now() {
    NEXT.store(0, Relaxed);
    if waiting() { crate::proc::alarm::tick_every(1); }
}

/// s2idle: every device is asleep, the timer tick only calls `tick` below.
pub fn waiting() -> bool { WAITING.load(Relaxed) }
pub fn wakeup_chan() -> usize { &WAITING as *const _ as usize }
pub fn reason() -> &'static str { ["nothing", "key", "power button", "lid", "clock"][REASON.load(Relaxed) as usize] }

/// How often this sleep was interrupted to look around.
static LOOKS: AtomicU64 = AtomicU64::new(0);

pub fn wait_for_wakeup() {
    WAKE_BASE.store(super::input::events(), Relaxed);
    SINCE.store(crate::arch::pit::uptime_ms(), Relaxed);
    let _ = super::acpi::take_power_button();
    // (an alarm that rang while nobody slept is over: it would wake the machine at once)
    let a = super::rtc::alarm();
    if a != 0 && a <= super::rtc::unix_time() { super::rtc::set_alarm(0); }
    LOOKS.store(0, Relaxed);
    NEXT.store(0, Relaxed);
    WAITING.store(true, Relaxed);
    crate::proc::alarm::tick_every(LOOK_MS);
}

/// Boot CPU timer tick in s2idle: look for a wake-up event.
pub fn tick() {
    let now = crate::arch::pit::uptime_ms();
    let keys = super::input::events() != WAKE_BASE.load(Relaxed);
    if !keys && now < NEXT.load(Relaxed) { return; }
    NEXT.store(now + LOOK_MS - 1, Relaxed);
    LOOKS.fetch_add(1, Relaxed);
    crate::proc::alarm::tick_every(LOOK_MS);
    let shut = super::input::lid_closed();
    super::acpi::events_came();
    super::laptop::poll();
    let alarm = super::rtc::alarm();
    let why = if super::acpi::take_power_button() { 2 }
        else if shut && !super::input::lid_closed() { 3 }
        else if keys && !super::input::lid_closed() { 1 }
        else if alarm != 0 && alarm <= super::rtc::unix_time() { 4 }
        else { super::acpi::heard(); return };
    REASON.store(why, Relaxed);
    crate::proc::alarm::tick_every(1);
    WAITING.store(false, Relaxed);
    crate::kthread::kwakeup(wakeup_chan());
}

/// The deepest state of this processor (MWAIT), None: HLT will do.
fn deepest() -> Option<u32> {
    use crate::arch::cpu::cpuid;
    let c = cpuid(1, 0).ecx;
    if c & (1 << 3) == 0 || c & (1 << 31) != 0 || cpuid(0, 0).eax < 5 { return None; }
    let r = cpuid(5, 0);
    if r.ecx & 1 == 0 { return None; }
    let n = (1..8u32).rev().find(|n| r.edx >> (4 * n) & 15 != 0)?;
    let sub = if n == 7 { 0 } else { (r.edx >> (4 * n) & 15) - 1 };
    Some((n - 1) << 4 | sub)
}

// ------------------------------------------------------------------ idle

/// How long the idle times of a processor were lately, and when this one
/// began (µs).
struct Nap { usual: AtomicU32, since: AtomicU64 }
static NAPS: [Nap; crate::arch::smp::MAX_CPUS] = [const { Nap { usual: AtomicU32::new(0), since: AtomicU64::new(0) } }; crate::arch::smp::MAX_CPUS];

/// A state below HLT: how long a processor has to be idle to gain from it, how
/// long it takes to come back (both µs), and its number for MWAIT.
type Rest = (u32, i32, u32);
/// The states of this machine: the deeper, the more it saves (from C6 a core is without power, from
/// C8 on the parts of the chip around the cores too), and the longer it takes
/// to come back, C10 up to a millisecond. Only where the clock and the timer
/// of the processor go on in them (invariant TSC, ARAT). `cstate=1`: HLT only.
fn states() -> &'static [Rest] {
    use crate::arch::cpu::{cpuid, vendor};
    static S: spin::Once<alloc::vec::Vec<Rest>> = spin::Once::new();
    S.call_once(|| {
        let mut vb = [0u8; 12];
        let good = crate::cmdline_arg("cstate") != Some("1") && deepest().is_some() && vendor(&mut vb) == "GenuineIntel"
            && cpuid(6, 0).eax & 1 << 2 != 0 && cpuid(0x8000_0000, 0).eax >= 0x8000_0007 && cpuid(0x8000_0007, 0).edx & 1 << 8 != 0;
        if !good { return alloc::vec::Vec::new(); }
        let has = cpuid(5, 0).edx;
        RESTS.iter().filter(|s| has >> (4 * (s.2 >> 4) + 4) & 15 != 0).copied().collect()
    })
}
/// C6, C8, C10
const RESTS: [Rest; 3] = [(600, 100, 0x20), (5_000, 250, 0x40), (30_000, 1_000, 0x60)];
/// The deepest one that is worth it for an idle time of `usual` µs, if coming
/// back may take `most` µs.
fn choose(of: &[Rest], usual: u32, most: i32) -> Option<u32> { of.iter().rev().find(|s| usual >= s.0 && s.1 <= most).map(|s| s.2) }
/// (Only real processors have these states: at least the choice is looked at.)
pub fn self_test() -> bool {
    let c = |usual, most| choose(&RESTS, usual, most);
    cpufreq::self_test() && c(100, i32::MAX).is_none() && c(1_000, i32::MAX) == Some(0x20) && c(9_000, i32::MAX) == Some(0x40) && c(90_000, i32::MAX) == Some(0x60)
        && c(90_000, 150) == Some(0x20) && c(90_000, 300) == Some(0x40) && c(90_000, 20).is_none() && c(90_000, 0).is_none()
}

/// An idle time is over: what was it like?
pub fn nap_over() {
    let n = &NAPS[crate::arch::smp::id()];
    let t = n.since.swap(0, Relaxed);
    if t == 0 { return; }
    let us = crate::arch::pit::uptime_us().saturating_sub(t).min(1_000_000) as u32;
    let u = n.usual.load(Relaxed);
    // (short ones count at once, long ones have to be the rule)
    n.usual.store(if us < u { (us + u) / 2 } else { u + (us - u) / 8 }, Relaxed);
}

/// So long (in microseconds) an idle processor stays awake before it sleeps.
/// In a virtual machine to sleep means to leave it, and to wake up takes the
/// host as long as this.
fn watch() -> u32 {
    static W: spin::Once<u32> = spin::Once::new();
    *W.call_once(|| crate::cmdline_arg("idle.watch").and_then(|v| v.parse().ok()).unwrap_or(if crate::arch::cpu::cpuid(1, 0).ecx & 1 << 31 != 0 { 150 } else { 30 }))
}

/// A processor has nothing to do: wait for an interrupt. Interrupts are on
/// afterwards.
pub fn rest() {
    let id = crate::arch::smp::id();
    let n = &NAPS[id];
    let hint = if waiting() { deepest() } else {
        // (its timer is set for the next sleep that ends here: no longer than that)
        let sure = (crate::proc::alarm::next().saturating_sub(crate::arch::pit::uptime_ns()) / 1000).min(u32::MAX as u64) as u32;
        let usual = n.usual.load(Relaxed).min(sure).min(if id == 0 { STEP.load(Relaxed) * 1000 } else { u32::MAX });
        choose(states(), usual, super::latency::limit())
    };
    n.since.store(crate::arch::pit::uptime_us().max(1), Relaxed);
    // (only while its sleeps are that short as a rule: this costs energy)
    if n.usual.load(Relaxed) < watch() && !waiting() && crate::arch::smp::count() > 1 {
        if crate::arch::smp::watch(watch() as u64 * 1000) { return nap_over(); }
    }
    crate::arch::spec::before_sleep();
    match hint {
        Some(hint) => crate::arch::cpu::nap(n as *const Nap as *const u8, hint, true),
        None => crate::arch::cpu::sti_hlt(),
    }
    nap_over();
}

/// Milliseconds from one clock tick to the next: 1, or `SLOW` while the whole
/// system has been idle for a while. With a tick every millisecond the boot
/// processor never sleeps long enough for the chip around it to rest.
static STEP: AtomicU32 = AtomicU32::new(1);
static QUIET: AtomicU32 = AtomicU32::new(0);
const SLOW: u32 = 5;
pub fn step() -> u64 { STEP.load(Relaxed) as u64 }

/// Somebody has work: ticks as always. (Another processor asks the first.)
pub fn hurry() {
    if STEP.load(Relaxed) == 1 { return; }
    if crate::arch::smp::id() != 0 { crate::arch::lapic::send_ipi(crate::arch::smp::cpu(0).lapic_id, 0xF1); return; }
    STEP.store(1, Relaxed);
    QUIET.store(0, Relaxed);
    if !waiting() { crate::proc::alarm::tick_every(1); }
}

/// At the end of the boot processor's tick: how soon is the next one needed?
pub fn pace() {
    use crate::arch::{pit, smp};
    static CAN: spin::Once<bool> = spin::Once::new();
    // (a real serial port without an interrupt needs somebody to look often)
    let can = *CAN.call_once(|| crate::cmdline_arg("tick") != Some("1") && crate::arch::lapic::active()
        && (crate::arch::cpu::cpuid(1, 0).ecx & 1 << 31 != 0 || !super::serial::present()));
    if !can || waiting() { return; }
    let quiet = smp::cpu(0).current.load(Relaxed) == 0 && smp::tickless_cpus() + 1 >= smp::count();
    let step = STEP.load(Relaxed);
    if !quiet { hurry(); QUIET.store(0, Relaxed); return; }
    let q = (QUIET.load(Relaxed) + step).min(1000);
    QUIET.store(q, Relaxed);
    if q < 10 { return; }
    let now = pit::uptime_ms();
    let soon = crate::proc::next_due(now) <= now + SLOW as u64;
    if soon { if step != 1 { STEP.store(1, Relaxed); crate::proc::alarm::tick_every(1); } return; }
    // (what is done every ten ticks counts on seeing every tenth)
    if step == 1 && pit::ticks() % SLOW as u64 == 0 { STEP.store(SLOW, Relaxed); crate::proc::alarm::tick_every(SLOW as u64); }
}

/// An application processor while the machine sleeps: until it is started
/// again.
pub fn park() -> ! {
    static LINE: AtomicU64 = AtomicU64::new(0);
    crate::arch::cpu::cli();
    let hint = deepest();
    loop {
        match hint {
            Some(h) => crate::arch::cpu::nap(&raw const LINE as *const u8, h, false),
            None => crate::arch::cpu::hlt(),
        }
    }
}

/// Counters of the time the whole processor (C10) and the platform (S0ix)
/// were off: to tell from a laptop's log whether s2idle saves power there.
pub fn residency() -> (Option<u64>, Option<u64>) {
    use crate::arch::cpu::{cpuid, rdmsr, vendor};
    let (v, one) = (cpuid(1, 0).eax, cpuid(1, 0).ecx);
    let model = v >> 4 & 15 | (v >> 16 & 15) << 4;
    let mut vb = [0u8; 12];
    let known = vendor(&mut vb) == "GenuineIntel" && one & (1 << 31) == 0 && v >> 8 & 15 == 6
        && matches!(model, 0x7D | 0x7E | 0x8C | 0x8D | 0x8E | 0x9E | 0xA5 | 0xA6 | 0x97 | 0x9A | 0xB7 | 0xBA | 0xBF);
    let pc10 = known.then(|| unsafe { rdmsr(0x632) });
    // LPIT: the counter of the deepest platform state, in memory
    let mut s0 = None;
    for t in (0..).map_while(super::acpi::table) {
        unsafe {
            if core::slice::from_raw_parts(t, 4) != b"LPIT" { continue; }
            let len = core::ptr::read_unaligned(t.add(4) as *const u32) as usize;
            let mut o = 36;
            while o + 56 <= len {
                let at = t.add(o);
                let size = core::ptr::read_unaligned(at.add(4) as *const u32) as usize;
                let flags = core::ptr::read_unaligned(at.add(12) as *const u32);
                let addr = core::ptr::read_unaligned(at.add(40) as *const u64);
                if core::ptr::read_unaligned(at as *const u32) == 0 && flags & 1 == 0 && *at.add(36) == 0 && addr != 0 {
                    crate::mm::paging::map_phys(addr, 8, true);
                    s0 = Some(core::ptr::read_volatile(crate::mm::phys_to_virt(addr) as *const u32) as u64);
                }
                if size < 56 { break; }
                o += size;
            }
        }
        break;
    }
    (pc10, s0)
}

pub fn residency_report(before: &(Option<u64>, Option<u64>), us: u64) -> String {
    let now = residency();
    let mut s = format!(", {} looks", LOOKS.load(Relaxed));
    if let (Some(a), Some(b)) = (before.0, now.0) {
        s.push_str(&format!(", processor off (C10) {} %", b.wrapping_sub(a) / crate::arch::pit::tsc_mhz().max(1) * 100 / us.max(1)));
    }
    if let (Some(a), Some(b)) = (before.1, now.1) { s.push_str(&format!(", platform off (S0ix) counter {:+}", b as i64 - a as i64)); }
    s
}
