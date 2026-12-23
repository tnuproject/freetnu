//! Power management: CPU frequency scaling and suspend-to-idle.
//!
//! CPU frequency (cpufreq, Linux's intel_pstate interface):
//! * Intel HWP (Speed Shift, CPUID.06h:EAX[7]): the CPU picks its own
//!   frequency between a minimum and a maximum performance level, steered by
//!   an energy/performance preference (EPP). Profiles: `performance`
//!   (EPP 0), `balance_performance` (default, 0x80), `balance_power` (0xC0),
//!   `power` (0xFF, maximum capped at the guaranteed level).
//! * Elsewhere (older Intel CPUs without HWP, AMD, virtual machines): no
//!   cpufreq directory; the firmware's default P-state control stays.
//! Every CPU applies a change at its next timer tick.
//!
//! Files: /sys/devices/system/cpu/cpufreq/policy0/{scaling_driver,
//! scaling_governor, scaling_available_governors,
//! energy_performance_preference, energy_performance_available_preferences,
//! cpuinfo_min_freq, cpuinfo_max_freq, scaling_min_freq, scaling_max_freq,
//! scaling_cur_freq, base_frequency, affected_cpus, related_cpus},
//! /sys/devices/system/cpu/intel_pstate/{status, no_turbo}.
//!
//! Suspend-to-idle (`echo freeze > /sys/power/state`, or `mem`, which is
//! s2idle here): every task is frozen, the panel backlight goes off, the
//! application processors sleep without a tick and the boot CPU halts
//! between ticks until a key, a mouse or touchpad event, the power button or
//! opening the lid wakes the machine up. Devices are not put into D3 and
//! the platform does not enter S0ix, so this saves less power than Linux's
//! s2idle; S3 (suspend to RAM) is not implemented.
use crate::fs::vfs::{self, Device, Kind};
use alloc::format;
use alloc::string::String;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering::Relaxed};

const A_STATE: u16 = 1000;
const A_MEM_SLEEP: u16 = 1001;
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

#[derive(Clone, Copy, PartialEq)]
enum Kind2 { None, Hwp, Eist }

static MODE: AtomicU8 = AtomicU8::new(0); // 0 none, 1 HWP, 2 EIST
static HAS_EPP: AtomicBool = AtomicBool::new(false);
static HAS_APERF: AtomicBool = AtomicBool::new(false);
/// performance levels (HWP) or ratios (EIST): lowest, guaranteed/base, highest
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

fn mode() -> Kind2 { match MODE.load(Relaxed) { 1 => Kind2::Hwp, 2 => Kind2::Eist, _ => Kind2::None } }

const EPPS: [(&str, u8); 4] = [("performance", 0), ("balance_performance", 0x80), ("balance_power", 0xC0), ("power", 0xFF)];

/// Detect the frequency control of the boot CPU (call once, on the BSP).
pub fn init() {
    use crate::arch::cpu::{cpuid, rdmsr};
    let mut vb = [0u8; 12];
    let intel = crate::arch::cpu::vendor(&mut vb) == "GenuineIntel";
    let leaf6 = if cpuid(0, 0).eax >= 6 { cpuid(6, 0).eax } else { 0 };
    HAS_APERF.store(cpuid(0, 0).eax >= 6 && cpuid(6, 0).ecx & 1 != 0, Relaxed);
    if crate::cmdline_arg("nocpufreq").is_some() || !intel {
        crate::klog!("cpufreq: {}", if intel { "off (nocpufreq)" } else { "no supported frequency control (not Intel)" });
    } else if leaf6 & (1 << 7) != 0 {
        unsafe { crate::arch::cpu::wrmsr(0x770, 1); } // IA32_PM_ENABLE: hand control to HWP
        let cap = unsafe { rdmsr(0x771) };
        HIGHEST.store((cap & 0xff) as u32, Relaxed);
        BASE.store(((cap >> 8) & 0xff) as u32, Relaxed);
        LOWEST.store(((cap >> 24) & 0xff) as u32, Relaxed);
        HAS_EPP.store(leaf6 & (1 << 10) != 0, Relaxed);
        MODE.store(1, Relaxed);
        crate::klog!("cpufreq: Intel HWP (Speed Shift), {}-{} MHz (base {} MHz){}", LOWEST.load(Relaxed) * 100, HIGHEST.load(Relaxed) * 100,
            BASE.load(Relaxed) * 100, if HAS_EPP.load(Relaxed) { ", energy/performance preference" } else { "" });
    } else {
        crate::klog!("cpufreq: no Intel HWP on this CPU: frequency left to the firmware");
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
    if APPLIED[id].swap(e, Relaxed) == e { return; }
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
            Kind2::Eist => {
                let ratio = if epp >= 0xC0 { lo } else { top };
                crate::arch::cpu::wrmsr(0x199, ratio << 8);
            }
            Kind2::None => {}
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
    if mode() == Kind2::None { return; }
    let d = "/sys/devices/system/cpu/cpufreq/policy0";
    let _ = vfs::mkdir_p(d, 0o755, 0, 0);
    for (n, id, m) in [("scaling_driver", A_DRIVER, 0o444), ("scaling_governor", A_GOV, 0o644), ("scaling_available_governors", A_GOVS, 0o444),
        ("cpuinfo_min_freq", A_MIN, 0o444), ("cpuinfo_max_freq", A_MAX, 0o444), ("scaling_min_freq", A_SMIN, 0o444),
        ("scaling_max_freq", A_SMAX, 0o444), ("scaling_cur_freq", A_CUR, 0o444), ("base_frequency", A_BASE, 0o444),
        ("affected_cpus", A_CPUS, 0o444), ("related_cpus", A_CPUS, 0o444)] {
        file(&format!("{}/{}", d, n), id, m);
    }
    if mode() == Kind2::Hwp && HAS_EPP.load(Relaxed) {
        file(&format!("{}/energy_performance_preference", d), A_EPP, 0o644);
        file(&format!("{}/energy_performance_available_preferences", d), A_EPPS, 0o444);
    }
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

fn khz(level: u32) -> u64 { level as u64 * 100_000 }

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
        A_MEM_SLEEP => String::from("[s2idle]\n"),
        A_DRIVER => String::from(if mode() == Kind2::Hwp { "intel_pstate\n" } else { "acpi-cpufreq\n" }),
        A_GOV => String::from(if epp >= 0xC0 || (mode() == Kind2::Hwp && epp != 0) { "powersave\n" } else { "performance\n" }),
        A_GOVS => String::from("performance powersave\n"),
        A_EPP => format!("{}\n", EPPS.iter().find(|e| e.1 == epp).map(|e| e.0).unwrap_or("default")),
        A_EPPS => String::from("default performance balance_performance balance_power power\n"),
        A_MIN => format!("{}\n", khz(lo)),
        A_MAX => format!("{}\n", khz(hi)),
        A_SMIN => format!("{}\n", khz(if mode() == Kind2::Hwp && epp == 0 { base } else { lo })),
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
        _ => String::new(),
    }
}

pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    let v = core::str::from_utf8(data).unwrap_or("").trim();
    match id {
        A_STATE => match v {
            "freeze" | "mem" => { suspend(); data.len() as i64 }
            _ => -22,
        },
        A_MEM_SLEEP => if v == "s2idle" { data.len() as i64 } else { -22 },
        A_GOV => {
            match v {
                "performance" => EPP.store(0, Relaxed),
                // HWP: powersave = the CPU's own balanced choice, as intel_pstate
                "powersave" => EPP.store(if mode() == Kind2::Hwp { 0x80 } else { 0xFF }, Relaxed),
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
        A_NOTURBO => {
            NO_TURBO.store(v == "1", Relaxed);
            EPOCH.fetch_add(1, Relaxed);
            cpu_tick();
            data.len() as i64
        }
        _ => -1,
    }
}

// ---------------------------------------------------------------- s2idle

static FROZEN: AtomicBool = AtomicBool::new(false);
static WAKE_BASE: AtomicU64 = AtomicU64::new(0);
static SINCE: AtomicU64 = AtomicU64::new(0);

pub fn frozen() -> bool { FROZEN.load(Relaxed) }

fn suspend() {
    if FROZEN.swap(true, Relaxed) { return; }
    crate::klog!("PM: suspend entry (s2idle)");
    crate::fs::volume::sync_all();
    WAKE_BASE.store(crate::drivers::input::events(), Relaxed);
    SINCE.store(crate::arch::pit::uptime_ms(), Relaxed);
    let _ = crate::drivers::acpi::take_power_button();
    let _ = crate::drivers::gpu::attr_write(3, b"4"); // bl_power: panel off
}

/// Boot CPU timer tick while frozen: look for a wake-up event.
pub fn tick() {
    if !frozen() { return; }
    crate::drivers::laptop::poll();
    // ignore the first half second (the key release that started it)
    if crate::arch::pit::uptime_ms() - SINCE.load(Relaxed) < 500 { WAKE_BASE.store(crate::drivers::input::events(), Relaxed); return; }
    let input = crate::drivers::input::events() != WAKE_BASE.load(Relaxed) && !crate::drivers::input::lid_closed();
    let button = crate::drivers::acpi::take_power_button();
    if !input && !button { return; }
    FROZEN.store(false, Relaxed);
    crate::proc::runq::mark_all();
    let _ = crate::drivers::gpu::attr_write(3, b"0");
    crate::klog!("PM: resume from s2idle after {} s ({})", (crate::arch::pit::uptime_ms() - SINCE.load(Relaxed)) / 1000,
        if button { "power button" } else { "input" });
    crate::arch::smp::kick_idle();
}
