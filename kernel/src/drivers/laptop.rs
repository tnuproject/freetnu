//! Laptop platform support on top of the ACPI namespace (drivers/aml.rs):
//!
//!   batteries (PNP0C0A)   /sys/class/power_supply/BAT<n>/  (as Linux: uevent,
//!                         status, capacity, energy_* or charge_*, ...)
//!   AC adapter (ACPI0003) /sys/class/power_supply/AC<n>/online
//!   lid (PNP0C0D)         SW_LID on /dev/input/event2, /proc/acpi/button/lid/LID/state
//!   power/sleep buttons   KEY_POWER / KEY_SLEEP on /dev/input/event2
//!   ACPI video (_BCM)     brightness hotkeys (Notify 0x86/0x87) step the panel backlight
//!   ASUS WMI (ATK)        Fn hotkeys (brightness, keyboard light, touchpad, airplane,
//!                         mic mute, ...) and the keyboard backlight:
//!                         /sys/class/leds/asus::kbd_backlight/brightness (0-3)
//!   EC events             _Qxx queries are polled (SCI_EVT), no interrupt needed
//!
//! Everything here runs from `poll()` (system call entry, a few times a second
//! at most), never from an interrupt.
use super::aml::{self, buf, int};
use super::input;
use super::aml::Object;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

#[derive(Default)]
struct Found {
    batteries: Vec<String>,
    ac: Vec<String>,
    lid: Option<String>,
    buttons: Vec<(String, u16)>,
    atk: Option<String>,
    video: Vec<String>,
    hid_i2c: Vec<(String, String, bool)>,
    kbd_light: bool,
    /// ASUS device of the power profiles and its numbers for them
    profile: Option<(u32, [u32; 3])>,
    /// battery units: true = mWh (energy_*), false = mAh (charge_*)
    mwh: Vec<bool>,
}

static FOUND: Mutex<Option<Found>> = Mutex::new(None);
static ACTIVE: AtomicBool = AtomicBool::new(false);
static LAST_POLL: AtomicU64 = AtomicU64::new(0);
static LAST_LID: AtomicU64 = AtomicU64::new(0);
static BUSY: AtomicBool = AtomicBool::new(false);

// attribute ids (vfs Device::Attr): 380.. AC, 390.. LEDs and buttons, 400.. batteries
const A_AC: u16 = 380; const A_KBD: u16 = 390; const A_KBD_MAX: u16 = 391; const A_LID: u16 = 392;
const A_CHARGE: u16 = 900; const A_PROFILE: u16 = 901;
const A_BAT: u16 = 400; const BAT_FIELDS: u16 = 20;
const BAT_NAMES: [&str; 17] = ["uevent", "type", "present", "status", "capacity", "*_now", "*_full", "*_full_design", "#_now",
    "voltage_now", "voltage_min_design", "technology", "model_name", "manufacturer", "serial_number", "cycle_count", "capacity_level"];

fn id_matches(hid: &str, cid: &str, want: &str) -> bool { hid == want || cid.split(',').any(|c| c == want) }

fn short(path: &str) -> &str { path.rsplit('.').next().unwrap_or(path).trim_end_matches('_') }

// ------------------------------------------------------------------ probe

pub fn probe() {
    let mut f = Found::default();
    for (path, hid, cid, sta) in aml::devices() {
        let present = sta.map_or(true, |s| s & 1 != 0 || s & 8 != 0);
        if id_matches(&hid, &cid, "PNP0C0A") { f.batteries.push(path.clone()); }
        else if id_matches(&hid, &cid, "ACPI0003") { f.ac.push(path.clone()); }
        else if id_matches(&hid, &cid, "PNP0C0D") && present { f.lid.get_or_insert(path.clone()); }
        else if id_matches(&hid, &cid, "PNP0C0C") && present { f.buttons.push((path.clone(), input::KEY_POWER)); }
        else if id_matches(&hid, &cid, "PNP0C0E") && present { f.buttons.push((path.clone(), input::KEY_SLEEP)); }
        else if id_matches(&hid, &cid, "PNP0C14") && present {
            let uid = match aml::eval_opt(&format!("{}._UID", path), Vec::new()).ok().flatten().as_deref() {
                Some(Object::String(s)) => s.clone(), Some(Object::Integer(v)) => format!("{}", v), _ => String::new(),
            };
            if uid == "ATK" && aml::exists(&format!("{}.WMNB", path)) { f.atk = Some(path.clone()); }
        } else if id_matches(&hid, &cid, "PNP0C50") || id_matches(&hid, &cid, "ACPI0C50") {
            f.hid_i2c.push((path.clone(), hid.clone(), present));
        }
        if aml::exists(&format!("{}._BCM", path)) { f.video.push(path.clone()); }
    }
    let mut log = String::new();
    let _ = write!(log, "laptop: {} batteries, {} AC, lid {}, {} buttons, {} video outputs",
        f.batteries.len(), f.ac.len(), f.lid.as_deref().unwrap_or("none"), f.buttons.len(), f.video.len());
    if let Some(a) = &f.atk { let _ = write!(log, ", ASUS WMI {}", a); }
    for (p, h, there) in &f.hid_i2c { let _ = write!(log, ", HID-over-I2C {} ({}{})", p, h, if *there { "" } else { ", not there" }); }
    crate::klog!("{}", log);

    use crate::fs::vfs::{self, Device, Kind};
    let file = |p: &str, id: u16, mode: u32| { let _ = vfs::create(p, Kind::Dev(Device::Attr(id)), mode, 0, 0); };
    let _ = vfs::mkdir_p("/sys/class/power_supply", 0o755, 0, 0);
    for (i, b) in f.batteries.iter().enumerate() {
        let mwh = match bif(b) { Some(info) => info.mwh, None => true };
        f.mwh.push(mwh);
        let dir = format!("/sys/class/power_supply/{}", if f.batteries.len() == 1 { String::from("BAT0") } else { format!("BAT{}", i) });
        let _ = vfs::mkdir_p(&dir, 0o755, 0, 0);
        for (k, n) in BAT_NAMES.iter().enumerate() {
            let n = n.replace('*', if mwh { "energy" } else { "charge" }).replace('#', if mwh { "power" } else { "current" });
            file(&format!("{}/{}", dir, n), A_BAT + i as u16 * BAT_FIELDS + k as u16, 0o444);
        }
    }
    for (i, _) in f.ac.iter().enumerate() {
        let dir = format!("/sys/class/power_supply/{}", if i == 0 { String::from("AC") } else { format!("AC{}", i) });
        let _ = vfs::mkdir_p(&dir, 0o755, 0, 0);
        file(&format!("{}/uevent", dir), A_AC + i as u16 * 3, 0o444);
        file(&format!("{}/type", dir), A_AC + i as u16 * 3 + 1, 0o444);
        file(&format!("{}/online", dir), A_AC + i as u16 * 3 + 2, 0o444);
    }
    if let Some(l) = &f.lid {
        let dir = format!("/proc/acpi/button/lid/{}", short(l));
        let _ = vfs::mkdir_p(&dir, 0o555, 0, 0);
        file(&format!("{}/state", dir), A_LID, 0o444);
    }
    if let Some(a) = f.atk.clone() {
        // how far the battery is charged: a battery that is always full ages
        if dsts(&a, WMI_CHARGE).is_some() && !f.batteries.is_empty() {
            file("/sys/class/power_supply/BAT0/charge_control_end_threshold", A_CHARGE, 0o644);
            crate::klog!("laptop: the battery can stop charging early");
        }
        // quiet, balanced or fast: fans and power limits together
        for (id, order) in WMI_PROFILES {
            let Some(v) = dsts(&a, id) else { continue };
            f.profile = Some((id, order));
            PROFILE.store(order.iter().position(|x| *x == v & 0xFF).unwrap_or(1) as u32, Ordering::Relaxed);
            let _ = vfs::mkdir_p("/sys/firmware/acpi", 0o755, 0, 0);
            file("/sys/firmware/acpi/platform_profile", A_PROFILE, 0o644);
            file("/sys/firmware/acpi/platform_profile_choices", A_PROFILE + 1, 0o444);
            crate::klog!("laptop: ASUS power profiles");
            break;
        }
        // enable the hotkeys (sets the firmware's "OS driver present" flag)
        let _ = wmnb(&a, 0x5449_4E49, 0, 0); // INIT
        let _ = wmnb(&a, 0x5346_554E, 0, 0); // SFUN (supported functions; some firmware wants it called)
        if let Some(v) = wmnb(&a, 0x5354_5344, 0x0005_0021, 0) { // DSTS keyboard backlight
            if v & 0x10000 != 0 && v != 0xFFFF_FFFE {
                f.kbd_light = true;
                let dir = "/sys/class/leds/asus::kbd_backlight";
                let _ = vfs::mkdir_p(dir, 0o755, 0, 0);
                file(&format!("{}/brightness", dir), A_KBD, 0o664);
                file(&format!("{}/max_brightness", dir), A_KBD_MAX, 0o444);
                crate::klog!("laptop: ASUS keyboard backlight (level {})", v & 0xFF);
            }
        }
    }
    if f.lid.is_some() || !f.buttons.is_empty() || f.atk.is_some() || !f.video.is_empty() || super::acpi::power_button() {
        input::register(input::BUTTONS);
        if let Some(l) = &f.lid { if let Some(v) = aml::eval_int(&format!("{}._LID", l)) { input::switch(input::SW_LID, v == 0); } }
    }
    *FOUND.lock() = Some(f);
    ACTIVE.store(true, Ordering::Relaxed);
    mains_changed();
    let _ = vfs::mkdir_p("/proc/driver", 0o555, 0, 0);
    file("/proc/driver/touchpad", 395, 0o444);
    file("/proc/driver/usb", 394, 0o444);
    let _ = vfs::mkdir_p("/proc/bus/input", 0o555, 0, 0);
    file("/proc/bus/input/devices", 393, 0o444);
    super::touchpad::init();
    super::block::mmc::watch();
}

/// The HID-over-I2C devices of the namespace and whether the firmware says
/// that they are there (for the touchpad driver).
pub fn hid_i2c_devices() -> Vec<(String, String, bool)> {
    FOUND.lock().as_ref().map(|f| f.hid_i2c.clone()).unwrap_or_default()
}

// ------------------------------------------------------------------ ASUS WMI

/// \_SB.ATKD.WMNB(instance 0, method, {arg0, arg1}) -> integer
fn wmnb(atk: &str, method: u32, a0: u32, a1: u32) -> Option<u32> {
    let mut b = [0u8; 8];
    b[0..4].copy_from_slice(&a0.to_le_bytes());
    b[4..8].copy_from_slice(&a1.to_le_bytes());
    match &*aml::eval(&format!("{}.WMNB", atk), alloc::vec![int(0), int(method as u64), buf(&b)]).ok()? {
        Object::Integer(v) => Some(*v as u32),
        Object::Buffer(b) if b.len() >= 4 => Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]])),
        _ => None,
    }
}

const WMI_CHARGE: u32 = 0x0012_0057;
/// The switch between quiet, balanced and fast, and its numbers for the
/// three: gaming models and most others, then Vivobooks of some years.
const WMI_PROFILES: [(u32, [u32; 3]); 2] = [(0x0012_0075, [2, 0, 1]), (0x0011_0019, [1, 0, 2])];
const PROFILE_NAMES: [&str; 3] = ["quiet", "balanced", "performance"];
static PROFILE: AtomicU32 = AtomicU32::new(1);
static CHARGE: AtomicU32 = AtomicU32::new(100);

/// State of an ASUS device, if the computer has it.
fn dsts(atk: &str, id: u32) -> Option<u32> { wmnb(atk, 0x5354_5344, id, 0).filter(|v| v & 0x1_0000 != 0 && *v != 0xFFFF_FFFE) }
fn devs(atk: &str, id: u32, v: u32) -> bool { wmnb(atk, 0x5356_4544, id, v) == Some(1) }

/// Stop charging at `v` per cent. The firmware cannot be asked for it later.
fn charge_limit(v: u32) -> bool {
    let Some(atk) = FOUND.lock().as_ref().and_then(|f| f.atk.clone()) else { return false };
    let ok = devs(&atk, WMI_CHARGE, v);
    if ok { CHARGE.store(v, Ordering::Relaxed); supplies_changed(); }
    ok
}

fn profile_set(n: usize) -> bool {
    let Some((atk, (id, order))) = FOUND.lock().as_ref().and_then(|f| Some((f.atk.clone()?, f.profile?))) else { return false };
    let ok = devs(&atk, id, order[n]);
    if ok { PROFILE.store(n as u32, Ordering::Relaxed); }
    ok
}

fn kbd_light_get() -> Option<u32> {
    let atk = FOUND.lock().as_ref()?.atk.clone()?;
    wmnb(&atk, 0x5354_5344, 0x0005_0021, 0).map(|v| v & 0x7F)
}

fn kbd_light_set(v: u32) -> bool {
    let Some(atk) = FOUND.lock().as_ref().and_then(|f| f.atk.clone()) else { return false };
    wmnb(&atk, 0x5356_4544, 0x0005_0021, 0x80 | v.min(3)).is_some() // DEVS
}

/// ASUS hotkey codes (asus-nb-wmi keymap) to what we do with them.
fn asus_key(code: u32) {
    match code {
        0x11..=0x1F => { super::gpu::brightness_step(true); }
        0x20..=0x2E => { super::gpu::brightness_step(false); }
        0xC4 | 0xC5 | 0xC7 => {
            let cur = kbd_light_get().unwrap_or(0);
            let v = match code { 0xC4 => (cur + 1).min(3), 0xC5 => cur.saturating_sub(1), _ => if cur == 0 { 3 } else { 0 } };
            if kbd_light_set(v) { crate::net::uevent("change", "/sys/class/leds/asus::kbd_backlight", "leds", ""); }
        }
        _ => {
            let key = match code {
                0x30 => 115, 0x31 => 114, 0x32 => 113, 0x35 => 152, 0x40 => 165, 0x41 => 163, 0x43 => 166, 0x45 => 164,
                0x5D | 0x5E | 0x6D => input::KEY_WLAN, 0x60..=0x6A | 0x8B | 0xA0..=0xA7 => input::KEY_SWITCHVIDEOMODE,
                0x6B => input::KEY_TOUCHPAD_TOGGLE, 0x6C => input::KEY_SLEEP, 0x7C => input::KEY_MICMUTE,
                0x88 => input::KEY_RFKILL, 0x86 | 0x8A | 0x38 => input::KEY_PROG1, 0x82 | 0x85 => input::KEY_CAMERA_ACCESS_TOGGLE,
                0xB5 => 140,
                _ => { crate::klog!("laptop: ASUS hotkey {:#x} (not mapped)", code); return; }
            };
            input::button(key);
        }
    }
}

// ------------------------------------------------------------------ batteries

#[derive(Clone)]
struct Bif { mwh: bool, design: u64, full: u64, tech: u64, design_mv: u64, cycles: Option<u64>, model: String, serial: String, oem: String }

fn text(o: &Object) -> String {
    match o {
        Object::String(s) => s.trim_end_matches('\0').trim().to_string(),
        Object::Buffer(b) => String::from_utf8_lossy(b).trim_end_matches('\0').trim().to_string(),
        Object::Integer(v) => format!("{}", v),
        _ => String::new(),
    }
}

fn ints(o: &Object) -> Vec<Option<u64>> {
    match o {
        Object::Package(p) => p.iter().map(|x| match &**x { Object::Integer(v) => Some(*v), _ => None }).collect(),
        _ => Vec::new(),
    }
}

fn bif(path: &str) -> Option<Bif> {
    let unknown = |v: Option<u64>| v.filter(|v| *v != 0xFFFF_FFFF && *v != 0xFFFF_FFFF_FFFF_FFFF);
    if let Ok(Some(o)) = aml::eval_opt(&format!("{}._BIX", path), Vec::new()) {
        if let Object::Package(p) = &*o {
            if p.len() >= 20 {
                let n = ints(&o);
                return Some(Bif { mwh: n[1] == Some(0), design: unknown(n[2]).unwrap_or(0), full: unknown(n[3]).unwrap_or(0),
                    tech: n[4].unwrap_or(1), design_mv: unknown(n[5]).unwrap_or(0), cycles: unknown(n[8]),
                    model: text(&p[16]), serial: text(&p[17]), oem: text(&p[19]) });
            }
        }
    }
    let o = aml::eval_opt(&format!("{}._BIF", path), Vec::new()).ok().flatten()?;
    let Object::Package(p) = &*o else { return None };
    if p.len() < 13 { return None; }
    let n = ints(&o);
    Some(Bif { mwh: n[0] == Some(0), design: unknown(n[1]).unwrap_or(0), full: unknown(n[2]).unwrap_or(0), tech: n[3].unwrap_or(1),
        design_mv: unknown(n[4]).unwrap_or(0), cycles: None, model: text(&p[9]), serial: text(&p[10]), oem: text(&p[12]) })
}

struct Bst { state: u64, rate: Option<u64>, remaining: Option<u64>, mv: Option<u64> }

fn bst(path: &str) -> Option<Bst> {
    let o = aml::eval_opt(&format!("{}._BST", path), Vec::new()).ok().flatten()?;
    let n = ints(&o);
    if n.len() < 4 { return None; }
    let k = |v: Option<u64>| v.filter(|v| *v != 0xFFFF_FFFF);
    // a signed rate (some firmware reports discharge as negative 16-bit)
    let rate = k(n[1]).map(|r| if r & 0x8000 != 0 && r < 0x10000 { 0x10000 - r } else { r });
    Some(Bst { state: n[0].unwrap_or(0), rate, remaining: k(n[2]), mv: k(n[3]) })
}

fn present(path: &str) -> bool { aml::eval_int(&format!("{}._STA", path)).map_or(true, |s| s & 0x10 != 0) }

/// The values of a battery, by field index (see BAT_NAMES).
///
/// Asking the firmware takes many slow accesses to the embedded controller,
/// tens of milliseconds, and nothing else runs meanwhile; and who shows the
/// battery reads twenty files one after the other. So an answer is good for
/// two seconds, and until something changes the design data for a minute.
fn battery(i: usize) -> Vec<(String, String)> {
    let now = crate::arch::pit::uptime_ms();
    if let Some((t, v)) = VALUES.lock().get(&i) { if now < t + 2000 || aml::busy() { return v.clone(); } }
    let v = ask_battery(i);
    VALUES.lock().insert(i, (now, v.clone()));
    v
}
static VALUES: Mutex<alloc::collections::BTreeMap<usize, (u64, Vec<(String, String)>)>> = Mutex::new(alloc::collections::BTreeMap::new());
static DESIGN: Mutex<alloc::collections::BTreeMap<String, (u64, Bif)>> = Mutex::new(alloc::collections::BTreeMap::new());
static MAINS: Mutex<alloc::collections::BTreeMap<usize, (u64, Option<bool>)>> = Mutex::new(alloc::collections::BTreeMap::new());

fn design(path: &str) -> Option<Bif> {
    let now = crate::arch::pit::uptime_ms();
    if let Some((t, b)) = DESIGN.lock().get(path) { if now < t + 60_000 { return Some(b.clone()); } }
    let b = bif(path)?;
    DESIGN.lock().insert(path.into(), (now, b.clone()));
    Some(b)
}

fn ask_battery(i: usize) -> Vec<(String, String)> {
    let (path, mwh) = {
        let g = FOUND.lock();
        let Some(f) = g.as_ref() else { return Vec::new() };
        match f.batteries.get(i) { Some(p) => (p.clone(), f.mwh.get(i).copied().unwrap_or(true)), None => return Vec::new() }
    };
    let (e, p) = if mwh { ("ENERGY", "POWER") } else { ("CHARGE", "CURRENT") };
    let mut v: Vec<(String, String)> = Vec::new();
    let pres = present(&path);
    v.push(("TYPE".into(), "Battery".into()));
    v.push(("PRESENT".into(), if pres { "1" } else { "0" }.into()));
    if !pres { v.push(("STATUS".into(), "Unknown".into())); return v; }
    let info = design(&path);
    let st = bst(&path);
    let full = info.as_ref().map_or(0, |b| b.full);
    let status = match &st {
        Some(s) if s.state & 2 != 0 => "Charging",
        Some(s) if s.state & 1 != 0 => "Discharging",
        Some(s) if full > 0 && s.remaining.unwrap_or(0) * 100 >= full * 97 => "Full",
        Some(_) => "Not charging",
        None => "Unknown",
    };
    v.push(("STATUS".into(), status.into()));
    let cap = match (&st, full) { (Some(s), f) if f > 0 => s.remaining.map(|r| (r * 100 / f).min(100)), _ => None };
    if let Some(c) = cap { v.push(("CAPACITY".into(), format!("{}", c))); }
    if let Some(s) = &st {
        if let Some(r) = s.remaining { v.push((format!("{}_NOW", e), format!("{}", r * 1000))); }
        if let Some(r) = s.rate { v.push((format!("{}_NOW", p), format!("{}", r * 1000))); }
        if let Some(m) = s.mv { v.push(("VOLTAGE_NOW".into(), format!("{}", m * 1000))); }
    }
    if let Some(b) = &info {
        v.push((format!("{}_FULL", e), format!("{}", b.full * 1000)));
        v.push((format!("{}_FULL_DESIGN", e), format!("{}", b.design * 1000)));
        v.push(("VOLTAGE_MIN_DESIGN".into(), format!("{}", b.design_mv * 1000)));
        v.push(("TECHNOLOGY".into(), if b.tech == 0 { "Unknown" } else { "Li-ion" }.into()));
        v.push(("MODEL_NAME".into(), b.model.clone()));
        v.push(("MANUFACTURER".into(), b.oem.clone()));
        v.push(("SERIAL_NUMBER".into(), b.serial.clone()));
        if let Some(c) = b.cycles { v.push(("CYCLE_COUNT".into(), format!("{}", c))); }
    }
    let level = match (cap, status) {
        (_, "Full") => "Full",
        (Some(c), _) if c <= 5 => "Critical",
        (Some(c), _) if c <= 15 => "Low",
        (Some(_), _) => "Normal",
        _ => "Unknown",
    };
    v.push(("CAPACITY_LEVEL".into(), level.into()));
    v
}

/// Tell the drivers which clocks to prefer.
fn mains_changed() {
    let n = FOUND.lock().as_ref().map_or(0, |f| f.ac.len());
    if n > 0 { crate::compat::bsd::on_mains((0..n).any(|i| ac_online(i).unwrap_or(true))); }
}

/// Battery or mains changed: tell those who show it (UPower's clients).
fn supplies_changed() {
    let (b, a) = FOUND.lock().as_ref().map_or((0, 0), |f| (f.batteries.len(), f.ac.len()));
    for (n, first, step, name) in [(b, A_BAT, BAT_FIELDS, "BAT"), (a, A_AC, 3, "AC")] {
        for i in 0..n {
            let id = first + i as u16 * step;
            let name = if name == "AC" && i == 0 { String::from("AC") } else { format!("{}{}", name, i) };
            crate::net::uevent("change", &format!("/sys/class/power_supply/{}", name), "power_supply", &attr_read(id));
        }
    }
}

/// For graphics drivers: 1 the mains are connected, 2 there is a battery,
/// 4 the first is known.
pub fn power_source() -> i32 {
    let (b, a) = FOUND.lock().as_ref().map_or((0, 0), |f| (f.batteries.len(), f.ac.len()));
    let on = (0..a).filter_map(ac_online).collect::<Vec<_>>();
    on.contains(&true) as i32 | (b > 0) as i32 * 2 | !on.is_empty() as i32 * 4
}

fn ac_online(i: usize) -> Option<bool> {
    let path = FOUND.lock().as_ref()?.ac.get(i)?.clone();
    let now = crate::arch::pit::uptime_ms();
    if let Some((t, v)) = MAINS.lock().get(&i) { if now < t + 1000 || aml::busy() { return *v; } }
    let v = aml::eval_int(&format!("{}._PSR", path)).map(|v| v != 0);
    MAINS.lock().insert(i, (now, v));
    v
}

// ------------------------------------------------------------------ files

pub fn attr_read(id: u16) -> String {
    match id {
        A_KBD => kbd_light_get().map_or(String::new(), |v| format!("{}\n", v)),
        A_KBD_MAX => String::from("3\n"),
        A_CHARGE => format!("{}\n", CHARGE.load(Ordering::Relaxed)),
        A_PROFILE => format!("{}\n", PROFILE_NAMES[PROFILE.load(Ordering::Relaxed) as usize % 3]),
        id if id == A_PROFILE + 1 => format!("{}\n", PROFILE_NAMES.join(" ")),
        A_LID => {
            let l = FOUND.lock().as_ref().and_then(|f| f.lid.clone());
            let open = l.and_then(|l| aml::eval_int(&format!("{}._LID", l))).map_or(true, |v| v != 0);
            format!("state:      {}\n", if open { "open" } else { "closed" })
        }
        n if (A_AC..A_KBD).contains(&n) => {
            let (i, f) = (((n - A_AC) / 3) as usize, (n - A_AC) % 3);
            let on = ac_online(i).unwrap_or(false) as u8;
            let name = if i == 0 { String::from("AC") } else { format!("AC{}", i) };
            match f {
                0 => format!("POWER_SUPPLY_NAME={}\nPOWER_SUPPLY_TYPE=Mains\nPOWER_SUPPLY_ONLINE={}\n", name, on),
                1 => String::from("Mains\n"),
                _ => format!("{}\n", on),
            }
        }
        n if n >= A_BAT => {
            let (i, f) = (((n - A_BAT) / BAT_FIELDS) as usize, ((n - A_BAT) % BAT_FIELDS) as usize);
            let vals = battery(i);
            if f == 0 {
                let mut s = format!("POWER_SUPPLY_NAME=BAT{}\n", i);
                for (k, v) in &vals { let _ = writeln!(s, "POWER_SUPPLY_{}={}", k, v); }
                return s;
            }
            let key = BAT_NAMES[f].to_ascii_uppercase();
            let want: Vec<&str> = if key.starts_with('*') { alloc::vec!["ENERGY", "CHARGE"] } else if key.starts_with('#') { alloc::vec!["POWER", "CURRENT"] } else { alloc::vec![""] };
            for (k, v) in &vals {
                for w in &want {
                    let full = if w.is_empty() { key.clone() } else { format!("{}{}", w, &key[1..]) };
                    if *k == full { return format!("{}\n", v); }
                }
            }
            String::new()
        }
        _ => String::new(),
    }
}

pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    let s = core::str::from_utf8(data).unwrap_or("").trim();
    match id {
        A_KBD => {
            let Ok(v) = s.parse::<u32>() else { return -22 };
            if v > 3 { return -22; }
            if kbd_light_set(v) { data.len() as i64 } else { -5 }
        }
        A_CHARGE => {
            let Ok(v) = s.parse::<u32>() else { return -22 };
            if !(1..=100).contains(&v) { return -22; }
            if charge_limit(v) { data.len() as i64 } else { -5 }
        }
        A_PROFILE => {
            let Some(n) = PROFILE_NAMES.iter().position(|x| *x == s) else { return -22 };
            if profile_set(n) { data.len() as i64 } else { -5 }
        }
        _ => -13,
    }
}

// ------------------------------------------------------------------ events

fn handle_notify(path: &str, v: u64) {
    let (is_lid, button, is_atk, is_video, is_bat) = {
        let g = FOUND.lock();
        let Some(f) = g.as_ref() else { return };
        (f.lid.as_deref() == Some(path), f.buttons.iter().find(|(p, _)| p == path).map(|(_, k)| *k),
         f.atk.as_deref() == Some(path), f.video.iter().any(|p| p == path), f.batteries.iter().any(|p| p == path) || f.ac.iter().any(|p| p == path))
    };
    if is_lid {
        if let Some(l) = aml::eval_int(&format!("{}._LID", path)) {
            crate::klog!("laptop: lid {}", if l == 0 { "closed" } else { "open" });
            input::switch(input::SW_LID, l == 0);
        }
    } else if let Some(k) = button {
        if v == 0x80 || v == 0x02 { input::button(k); }
    } else if is_atk {
        // WMI event: the code comes from _WED
        let code = match aml::eval_opt(&format!("{}._WED", path), alloc::vec![int(v)]).ok().flatten().as_deref() {
            Some(Object::Integer(c)) => *c as u32,
            _ => v as u32,
        };
        asus_key(code);
    } else if is_video {
        match v {
            0x86 => { super::gpu::brightness_step(true); }
            0x87 => { super::gpu::brightness_step(false); }
            0x88 => { input::button(input::KEY_BRIGHTNESSDOWN); super::gpu::brightness_step(false); }
            0x80 | 0x81 | 0x82 | 0x83 => input::button(input::KEY_SWITCHVIDEOMODE),
            _ => {}
        }
    } else if is_bat {
        VALUES.lock().clear();
        DESIGN.lock().clear();
        MAINS.lock().clear();
        mains_changed();
        supplies_changed();
    } else {
        crate::klog!("laptop: Notify({}, {:#x})", path, v);
    }
}

/// System call entry hook: EC events, notifications, the lid.
/// An event came: the next `poll` asks the embedded controller and the lid,
/// however short ago it did.
pub fn ask_soon() { LAST_POLL.store(0, Ordering::Relaxed); LAST_LID.store(0, Ordering::Relaxed); }
pub fn poll() {
    if !ACTIVE.load(Ordering::Relaxed) { return; }
    let now = crate::arch::pit::uptime_ms();
    if now.saturating_sub(LAST_POLL.load(Ordering::Relaxed)) < 200 || aml::busy() { return; }
    if BUSY.swap(true, Ordering::Acquire) { return; }
    LAST_POLL.store(now, Ordering::Relaxed);
    // EC queries (_Qxx): hotkeys, lid, AC/battery changes on most laptops
    if let Some(ec) = aml::Ec::get() {
        let ec_path = aml::EC_PATH.lock().clone();
        for _ in 0..8 {
            match ec.query() {
                Some(q) if q != 0 && !ec_path.is_empty() => {
                    let m = format!("{}._Q{:02X}", ec_path, q);
                    if let Err(e) = aml::eval_opt(&m, Vec::new()) { crate::klog!("laptop: {}: {}", m, e); }
                }
                _ => break,
            }
        }
    }
    for (p, v) in aml::take_notifications() { handle_notify(&p, v); }
    // the lid, in case the firmware signals it through a path we do not follow
    if now.saturating_sub(LAST_LID.load(Ordering::Relaxed)) >= 1000 {
        LAST_LID.store(now, Ordering::Relaxed);
        let l = FOUND.lock().as_ref().and_then(|f| f.lid.clone());
        if let Some(l) = l { if let Some(v) = aml::eval_int(&format!("{}._LID", l)) { input::switch(input::SW_LID, v == 0); } }
    }
    BUSY.store(false, Ordering::Release);
}

/// What may wake the machine up: the lid and the buttons.
pub fn wake_devices() -> Vec<String> {
    let g = FOUND.lock();
    let Some(f) = g.as_ref() else { return Vec::new() };
    f.lid.iter().cloned().chain(f.buttons.iter().map(|b| b.0.clone())).collect()
}
/// The first element of a package, as an integer (`_PRW`: the event; it can
/// be a package of its own, {block device, number}, which we do not follow).
pub fn first_int(o: &Object) -> Option<u64> { ints(o).first().copied().flatten() }
/// The first byte of a buffer (the function mask of a `_DSM`).
pub fn first_byte(o: &Object) -> Option<u32> { match o { Object::Buffer(b) => b.first().map(|b| *b as u32 | (b_at(o, 1) as u32) << 8), Object::Integer(v) => Some(*v as u32), _ => None } }
fn b_at(o: &Object, i: usize) -> u8 { if let Object::Buffer(b) = o { b.get(i).copied().unwrap_or(0) } else { 0 } }
/// The device that knows about low power in S0 (PNP0D80).
pub fn low_power_device() -> Option<String> {
    static P: spin::Once<Option<String>> = spin::Once::new();
    if !aml::loaded() { return None; }
    P.call_once(|| aml::devices().into_iter().find(|(p, h, c, _)| id_matches(h, c, "PNP0D80") && aml::exists(&format!("{}._DSM", p))).map(|d| d.0)).clone()
}
