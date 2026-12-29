//! Temperatures: of the processor (Intel's and AMD's), of what the firmware measures
//! (ACPI thermal zones), and of NVMe drives.
//!
//! They are where Linux has them, in thousandths of a degree Celsius:
//! /sys/class/hwmon/hwmonN/{name, tempM_input, tempM_label, tempM_crit}, which is what
//! lm-sensors reads, and /sys/class/thermal/thermal_zoneN/{type, temp}. A sensor is asked
//! when somebody reads the file. Nothing is done about the heat: the processor slows down
//! by itself, and switches the computer off before it takes harm.
use super::aml;
use super::pci;
use crate::arch::cpu::{cpuid, rdmsr_try};
use crate::arch::pit::uptime_ms;
use crate::fs::vfs::{self, Device, Kind};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

type Ask = Arc<dyn Fn() -> Option<i32> + Send + Sync>;
/// `rest`: so long the last answer is good enough, in ms.
struct Sensor { ask: Ask, rest: u64, at: u64, last: Option<i32> }
static ALL: Mutex<Vec<Sensor>> = Mutex::new(Vec::new());
/// How many directories there are of each kind.
static DIRS: Mutex<(usize, usize)> = Mutex::new((0, 0));

pub const FIRST_ID: u16 = 2200;
pub const LAST_ID: u16 = 2299;

/// (nothing is locked while the sensor is asked: the firmware may take its time)
pub fn attr_read(id: u16) -> String {
    let i = (id - FIRST_ID) as usize;
    let now = uptime_ms();
    let Some((ask, fresh, last)) = ALL.lock().get(i).map(|s| (s.ask.clone(), s.at != 0 && now - s.at < s.rest, s.last)) else { return String::new() };
    let t = if fresh { last } else { ask().or(last) };
    if !fresh { if let Some(s) = ALL.lock().get_mut(i) { s.at = now.max(1); s.last = t; } }
    t.map_or(String::new(), |t| format!("{}\n", t))
}

/// One sensor of a chip: what it is called, where it gets dangerous, and `kind`, what
/// it is called among the thermal zones.
struct New { label: String, crit: Option<i32>, kind: Option<String>, rest: u64, ask: Ask }

/// A chip with its sensors.
fn add(chip: &str, list: Vec<New>) {
    let file = |p: String, t: &str| { let _ = vfs::create(&p, Kind::File(format!("{}\n", t).into_bytes()), 0o444, 0, 0); };
    let dir = |class: &str, name: String| -> String {
        let d = format!("/sys/devices/virtual/{}/{}", class, name);
        for p in [d.as_str(), &format!("/sys/class/{}", class)] { let _ = vfs::mkdir_p(p, 0o755, 0, 0); }
        let _ = vfs::create(&format!("/sys/class/{}/{}", class, name), Kind::Symlink(d.clone()), 0o777, 0, 0);
        let _ = vfs::create(&format!("{}/subsystem", d), Kind::Symlink(format!("/sys/class/{}", class)), 0o777, 0, 0);
        d
    };
    let mut n = DIRS.lock();
    let hw = dir("hwmon", format!("hwmon{}", n.0));
    n.0 += 1;
    file(format!("{}/name", hw), chip);
    for (k, s) in list.into_iter().enumerate() {
        let id = { let mut a = ALL.lock(); if a.len() > (LAST_ID - FIRST_ID) as usize { return; } a.push(Sensor { ask: s.ask, rest: s.rest, at: 0, last: None }); FIRST_ID + a.len() as u16 - 1 };
        let temp = |p: String| { let _ = vfs::create(&p, Kind::Dev(Device::Attr(id)), 0o444, 0, 0); };
        temp(format!("{}/temp{}_input", hw, k + 1));
        file(format!("{}/temp{}_label", hw, k + 1), &s.label);
        if let Some(c) = s.crit { file(format!("{}/temp{}_crit", hw, k + 1), &format!("{}", c)); }
        let Some(kind) = s.kind else { continue };
        let z = dir("thermal", format!("thermal_zone{}", n.1));
        n.1 += 1;
        temp(format!("{}/temp", z));
        file(format!("{}/type", z), &kind);
        if let Some(c) = s.crit { file(format!("{}/trip_point_0_temp", z), &format!("{}", c)); file(format!("{}/trip_point_0_type", z), "critical"); }
    }
}

// ------------------------------------------------------------------ processors

/// Intel's sensors count down from the temperature at which the processor slows down.
fn intel(status: u64, top: i32) -> i32 { (top - (status >> 16 & 0x7F) as i32) * 1000 }

/// AMD's, in eighths of a degree. Some count from -49.
fn amd(v: u32, zen: bool) -> i32 { (v >> 21) as i32 * 125 - if v >> 16 & 3 == 3 || zen && v & 1 << 19 != 0 { 49_000 } else { 0 } }

/// The first Ryzens tell the fans more than they have, so that they start early.
fn more(brand: &str) -> i32 {
    let is = |l: &[&str]| l.iter().any(|x| brand.contains(x));
    if is(&["Threadripper 19", "Threadripper 29"]) { 27_000 } else if is(&["1600X", "1700X", "1800X"]) { 20_000 } else if is(&["2700X"]) { 10_000 } else { 0 }
}

/// A register behind two in the configuration space of the host bridge. (The firmware's
/// programs use the same two: not in the middle of one.)
fn behind(index: u8, at: u32) -> Option<u32> {
    if aml::busy() { return None; }
    pci::write32(0, 0, 0, index, at);
    Some(pci::read32(0, 0, 0, index + 4)).filter(|v| *v != 0 && *v != u32::MAX)
}

/// How the processor is asked: the chip's name, the label, where it gets dangerous.
fn processor() -> Option<(&'static str, &'static str, Option<i32>, Ask)> {
    let mut b = [0u8; 12];
    let maker = String::from(crate::arch::cpu::vendor(&mut b));
    let v = cpuid(1, 0).eax;
    let family = if v >> 8 & 15 == 15 { 15 + (v >> 20 & 255) } else { v >> 8 & 15 };
    let model = v >> 4 & 15 | (v >> 16 & 15) << 4;
    match maker.as_str() {
        "GenuineIntel" => {
            let has = if cpuid(0, 0).eax >= 6 { cpuid(6, 0).eax } else { 0 };
            if has & 1 == 0 { return None; }
            let top = rdmsr_try(0x1A2).map(|v| (v >> 16 & 0xFF) as i32).filter(|t| *t != 0).unwrap_or(100);
            // of the whole processor, or (before Sandy Bridge) of the core that runs this
            let (r, label) = if has & 1 << 6 != 0 { (0x1B1, "Package id 0") } else { (0x19C, "Core") };
            rdmsr_try(r)?;
            Some(("coretemp", label, Some(top * 1000), Arc::new(move || rdmsr_try(r).map(|v| intel(v, top)))))
        }
        "AuthenticAMD" | "HygonGenuine" if pci::read32(0, 0, 0, 0) & 0xFFFF == 0x1022 => {
            let mut b = [0u8; 48];
            let less = more(crate::arch::cpu::brand_string(&mut b));
            let ask: Ask = match family {
                0x17.. => Arc::new(move || behind(0x60, 0x0005_9800).map(|v| amd(v, true) - less)),
                0x15 if (0x60..0x80).contains(&model) => Arc::new(|| behind(0xB8, 0xD820_0CA4).map(|v| amd(v, false))),
                0x10..=0x16 => {
                    // (the first of family 10h, and those of sockets F and AM2+, tell nonsense: erratum 319)
                    let socket = cpuid(0x8000_0001, 0).ebx >> 28;
                    if family == 0x10 && (socket == 0 || socket == 1 && (model < 4 || model == 4 && v & 15 <= 2)) { return None; }
                    if pci::read32(0, 0x18, 3, 0) & 0xFFFF != 0x1022 { return None; }
                    Arc::new(|| Some(amd(pci::read32(0, 0x18, 3, 0xA4) & !(3 << 16), false)))
                }
                _ => return None,
            };
            Some(("k10temp", if less == 0 { "Tctl" } else { "Tdie" }, None, ask))
        }
        _ => None,
    }
}

/// Is that a temperature? (Zones without a sensor say 0 K, or a thousand degrees.)
fn likely(t: i32) -> bool { (-40_000..=150_000).contains(&t) && t != 0 }

// ------------------------------------------------------------------ start

/// The processor and the drives (from the start of the kernel).
pub fn init() {
    if crate::cmdline_arg("sensors") == Some("off") { return; }
    if let Some((chip, label, crit, ask)) = processor() {
        match ask() {
            Some(t) if likely(t) => {
                crate::klog!("sensors: processor ({}): {}.{} degrees", chip, t / 1000, t.abs() % 1000 / 100);
                let kind = if chip == "coretemp" { "x86_pkg_temp" } else { "k10temp" };
                add(chip, alloc::vec![New { label: String::from(label), crit, kind: Some(String::from(kind)), rest: 0, ask }]);
            }
            t => crate::klog!("sensors: {} says nothing of use ({:?})", chip, t),
        }
    }
    for (name, ask) in super::block::nvme::sensors() {
        let t = ask();
        crate::klog!("sensors: {}: {}", name, t.map_or(String::from("no temperature"), |t| format!("{} degrees", t / 1000)));
        // (a drive is woken by it: not too often)
        if t.is_some_and(likely) { add("nvme", alloc::vec![New { label: String::from("Composite"), crit: None, kind: None, rest: 10_000, ask }]); }
    }
}

/// What the firmware measures (when its tables have been read).
pub fn zones() {
    if crate::cmdline_arg("sensors") == Some("off") { return; }
    // in tenths of a kelvin
    let read = |p: &str| aml::eval_int(p).map(|v| (v.min(100_000) as i32 - 2732) * 100);
    let mut list = Vec::new();
    for z in aml::zone_paths() {
        let p = format!("{}._TMP", z);
        if !aml::exists(&p) { continue; }
        let Some(t) = read(&p).filter(|t| likely(*t)) else { crate::klog!("sensors: {} has no temperature", z); continue };
        crate::klog!("sensors: {}: {}.{} degrees", z, t / 1000, t.abs() % 1000 / 100);
        let c = format!("{}._CRT", z);
        let crit = if aml::exists(&c) { read(&c).filter(|t| likely(*t)) } else { None };
        let short = String::from(z.rsplit('.').next().unwrap_or("").trim_start_matches('\\').trim_end_matches('_'));
        list.push(New { label: short, crit, kind: Some(String::from("acpitz")), rest: 2000, ask: Arc::new(move || read(&p).filter(|t| likely(*t))) });
    }
    if !list.is_empty() { add("acpitz", list); }
}
