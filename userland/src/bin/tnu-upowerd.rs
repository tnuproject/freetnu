//! tnu-upowerd: the UPower D-Bus service (org.freedesktop.UPower), backed by
//! the kernel's ACPI power supplies (/sys/class/power_supply/*) and lid
//! (/proc/acpi/button/lid/*/state). Plasma's battery applet, PowerDevil and
//! anything else using UPower see the laptop's batteries and AC adapter.
//!
//! It also answers the power-profiles-daemon API (net.hadess.PowerProfiles
//! and org.freedesktop.UPower.PowerProfiles): the Power-saver / Balanced /
//! Performance switch in Plasma's battery applet. Profiles map onto the
//! kernel's cpufreq (energy/performance preference and turbo); without a
//! frequency driver only Power-saver and Balanced are offered, as the
//! upstream daemon's placeholder driver does. Applications can hold a
//! profile (HoldProfile / ReleaseProfile) while they run.
#![no_std]
#![no_main]

use tnu::prelude::*;
use tnu::collections::BTreeMap;
use tnu::dbus::{self, asv, o, s, Bus, Msg, Val};
use tnu::{fs, sys};

tnu::entry!(main);

fn names(dir: &str) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir).unwrap_or_default().into_iter().map(|e| e.name).filter(|n| !n.starts_with('.')).collect();
    v.sort();
    v
}

const UP: &str = "/org/freedesktop/UPower";
const I_UP: &str = "org.freedesktop.UPower";
const I_DEV: &str = "org.freedesktop.UPower.Device";
const DISPLAY: &str = "/org/freedesktop/UPower/devices/DisplayDevice";

struct Ppd {
    /// the profile the user chose
    chosen: String,
    /// holds: (cookie, profile, reason, application, sender)
    holds: Vec<(u32, String, String, String, String)>,
    next: u32,
    cpufreq: bool,
}

const PPD_PATHS: [(&str, &str); 2] = [("/net/hadess/PowerProfiles", "net.hadess.PowerProfiles"), ("/org/freedesktop/UPower/PowerProfiles", "org.freedesktop.UPower.PowerProfiles")];
const POLICY: &str = "/sys/devices/system/cpu/cpufreq/policy0";
const PPD_STATE: &str = "/var/lib/power-profiles-daemon/state";

impl Ppd {
    fn new() -> Ppd {
        let cpufreq = fs::read_to_string(&format!("{}/energy_performance_preference", POLICY)).is_ok();
        let saved = fs::read_to_string(PPD_STATE).unwrap_or_default().trim().to_string();
        let mut p = Ppd { chosen: String::from("balanced"), holds: Vec::new(), next: 1, cpufreq };
        if p.offered().contains(&saved.as_str()) { p.chosen = saved; }
        p.apply();
        p
    }
    fn offered(&self) -> Vec<&'static str> {
        if self.cpufreq { vec!["power-saver", "balanced", "performance"] } else { vec!["power-saver", "balanced"] }
    }
    /// The profile in force: a hold wins (power-saver before performance).
    fn active(&self) -> String {
        if self.holds.iter().any(|h| h.1 == "power-saver") { return String::from("power-saver"); }
        if self.holds.iter().any(|h| h.1 == "performance") { return String::from("performance"); }
        self.chosen.clone()
    }
    fn apply(&self) {
        if !self.cpufreq { return; }
        let (epp, turbo) = match self.active().as_str() {
            "power-saver" => ("power", "1"),
            "performance" => ("performance", "0"),
            _ => ("balance_performance", "0"),
        };
        let gov = if self.active() == "performance" { "performance" } else { "powersave" };
        let _ = fs::write(&format!("{}/scaling_governor", POLICY), gov.as_bytes());
        let _ = fs::write(&format!("{}/energy_performance_preference", POLICY), epp.as_bytes());
        let _ = fs::write("/sys/devices/system/cpu/intel_pstate/no_turbo", turbo.as_bytes());
    }
    fn props(&self) -> Vec<(&'static str, Val)> {
        let drv = if self.cpufreq { "intel_pstate" } else { "placeholder" };
        let profiles: Vec<Val> = self.offered().into_iter().map(|p| {
            let mut v = vec![("Profile", s(p)), ("Driver", s(drv))];
            if self.cpufreq { v.push(("CpuDriver", s(drv))); } else { v.push(("PlatformDriver", s(drv))); }
            asv(v)
        }).collect();
        let holds: Vec<Val> = self.holds.iter().map(|h| asv(vec![("ApplicationId", s(&h.3)), ("Profile", s(&h.1)), ("Reason", s(&h.2))])).collect();
        vec![("ActiveProfile", s(&self.active())), ("PerformanceInhibited", s("")), ("PerformanceDegraded", s("")),
            ("Profiles", Val::A("a{sv}".into(), profiles)), ("Actions", Val::A("s".into(), Vec::new())),
            ("ActiveProfileHolds", Val::A("a{sv}".into(), holds)), ("Version", s("0.23")), ("BatteryAware", Val::B(false))]
    }
}

fn ppd_iface(path: &str) -> Option<&'static str> { PPD_PATHS.iter().find(|p| p.0 == path).map(|p| p.1) }

fn ppd_changed(bus: &mut Bus, ppd: &Ppd) {
    for (path, iface) in PPD_PATHS {
        let p: Vec<(&str, Val)> = ppd.props().into_iter().filter(|(k, _)| matches!(*k, "ActiveProfile" | "ActiveProfileHolds")).collect();
        bus.props_changed(path, iface, p);
    }
}

/// power-profiles-daemon calls; true if handled.
fn ppd_handle(bus: &mut Bus, ppd: &mut Ppd, m: &Msg) -> bool {
    let Some(iface) = ppd_iface(&m.path) else { return false };
    let a = m.args();
    let arg_s = |i: usize| a.get(i).and_then(|x| x.str()).unwrap_or("").to_string();
    match (m.iface.as_str(), m.member.as_str()) {
        ("org.freedesktop.DBus.Introspectable", "Introspect") | ("", "Introspect") => {
            let mut x = String::from("<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n<node>\n");
            x.push_str(" <interface name=\"org.freedesktop.DBus.Properties\"/>\n <interface name=\"org.freedesktop.DBus.Introspectable\"/>\n");
            x.push_str(&format!(" <interface name=\"{}\">\n", iface));
            x.push_str("  <method name=\"HoldProfile\"><arg name=\"profile\" type=\"s\" direction=\"in\"/><arg name=\"reason\" type=\"s\" direction=\"in\"/><arg name=\"application_id\" type=\"s\" direction=\"in\"/><arg name=\"cookie\" type=\"u\" direction=\"out\"/></method>\n");
            x.push_str("  <method name=\"ReleaseProfile\"><arg name=\"cookie\" type=\"u\" direction=\"in\"/></method>\n");
            x.push_str("  <signal name=\"ProfileReleased\"><arg name=\"cookie\" type=\"u\"/></signal>\n");
            for (n, v) in ppd.props() {
                let acc = if n == "ActiveProfile" { "readwrite" } else { "read" };
                x.push_str(&format!("  <property name=\"{}\" type=\"{}\" access=\"{}\"/>\n", n, v.sig(), acc));
            }
            x.push_str(" </interface>\n</node>\n");
            bus.reply(m, &[s(&x)]);
        }
        ("org.freedesktop.DBus.Properties", "Get") => {
            let n = arg_s(1);
            match ppd.props().into_iter().find(|(k, _)| *k == n) {
                Some((_, x)) => bus.reply(m, &[dbus::v(x)]),
                None => bus.error(m, "org.freedesktop.DBus.Error.UnknownProperty", &format!("no property {}", n)),
            }
        }
        ("org.freedesktop.DBus.Properties", "GetAll") => bus.reply(m, &[asv(ppd.props())]),
        ("org.freedesktop.DBus.Properties", "Set") => {
            let (n, val) = (arg_s(1), arg_s(2));
            if n != "ActiveProfile" {
                bus.error(m, "org.freedesktop.DBus.Error.PropertyReadOnly", &format!("{} is read-only", n));
            } else if !ppd.offered().contains(&val.as_str()) {
                bus.error(m, "org.freedesktop.DBus.Error.InvalidArgs", &format!("unknown profile {}", val));
            } else {
                // choosing a profile by hand drops the holds, as upstream
                let released: Vec<u32> = ppd.holds.drain(..).map(|h| h.0).collect();
                ppd.chosen = val.clone();
                let _ = fs::mkdir_p("/var/lib/power-profiles-daemon", 0o755);
                let _ = fs::write(PPD_STATE, val.as_bytes());
                ppd.apply();
                bus.reply(m, &[]);
                for c in released { for (path, i) in PPD_PATHS { bus.signal(path, i, "ProfileReleased", &[Val::U(c)]); } }
                sys::klog(&format!("power-profiles: {}", val));
                ppd_changed(bus, ppd);
            }
        }
        (_, "HoldProfile") => {
            let prof = arg_s(0);
            if prof != "power-saver" && !(prof == "performance" && ppd.cpufreq) {
                bus.error(m, "org.freedesktop.DBus.Error.InvalidArgs", "only power-saver and performance can be held");
            } else {
                let c = ppd.next; ppd.next += 1;
                ppd.holds.push((c, prof, arg_s(1), arg_s(2), m.sender.clone()));
                ppd.apply();
                bus.reply(m, &[Val::U(c)]);
                ppd_changed(bus, ppd);
            }
        }
        (_, "ReleaseProfile") => {
            let c = a.first().and_then(|x| x.u32()).unwrap_or(0);
            let n = ppd.holds.len();
            ppd.holds.retain(|h| h.0 != c);
            if ppd.holds.len() == n {
                bus.error(m, "org.freedesktop.DBus.Error.InvalidArgs", "no such hold");
            } else {
                ppd.apply();
                bus.reply(m, &[]);
                for (path, i) in PPD_PATHS { bus.signal(path, i, "ProfileReleased", &[Val::U(c)]); }
                ppd_changed(bus, ppd);
            }
        }
        ("org.freedesktop.DBus.Peer", "Ping") => bus.reply(m, &[]),
        _ => { if !m.no_reply() { bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("no method {}.{}", m.iface, m.member)); } }
    }
    true
}

#[derive(Clone, Default)]
struct Supply {
    name: String, battery: bool, online: bool, present: bool,
    /// Wh, W, V
    energy: f64, full: f64, design: f64, rate: f64, volt: f64,
    percent: f64, state: u32, cycles: i32, vendor: String, model: String, serial: String,
}

fn uevent(name: &str) -> BTreeMap<String, String> {
    let mut m = BTreeMap::new();
    let t = fs::read_to_string(&format!("/sys/class/power_supply/{}/uevent", name)).unwrap_or_default();
    for l in t.lines() {
        if let Some((k, v)) = l.split_once('=') { m.insert(k.trim_start_matches("POWER_SUPPLY_").to_string(), v.to_string()); }
    }
    m
}

fn read_supplies() -> Vec<Supply> {
    let mut out = Vec::new();
    for n in names("/sys/class/power_supply") {
        let u = uevent(&n);
        let num = |k: &str| u.get(k).and_then(|v| v.trim().parse::<f64>().ok());
        let typ = u.get("TYPE").map(|x| x.as_str()).unwrap_or("");
        let mut x = Supply { name: n.clone(), ..Default::default() };
        if typ == "Mains" || typ == "USB" {
            x.online = num("ONLINE").unwrap_or(0.0) != 0.0;
            x.present = true;
        } else if typ == "Battery" {
            x.battery = true;
            x.present = num("PRESENT").unwrap_or(1.0) != 0.0;
            x.volt = num("VOLTAGE_NOW").unwrap_or(0.0) / 1e6;
            let vdesign = num("VOLTAGE_MIN_DESIGN").map(|v| v / 1e6).filter(|v| *v > 0.0).unwrap_or(if x.volt > 0.0 { x.volt } else { 11.1 });
            if let Some(e) = num("ENERGY_NOW") {
                x.energy = e / 1e6;
                x.full = num("ENERGY_FULL").unwrap_or(0.0) / 1e6;
                x.design = num("ENERGY_FULL_DESIGN").unwrap_or(0.0) / 1e6;
                x.rate = num("POWER_NOW").unwrap_or(0.0) / 1e6;
            } else {
                // mAh: to Wh with the design voltage
                x.energy = num("CHARGE_NOW").unwrap_or(0.0) / 1e6 * vdesign;
                x.full = num("CHARGE_FULL").unwrap_or(0.0) / 1e6 * vdesign;
                x.design = num("CHARGE_FULL_DESIGN").unwrap_or(0.0) / 1e6 * vdesign;
                x.rate = num("CURRENT_NOW").unwrap_or(0.0) / 1e6 * if x.volt > 0.0 { x.volt } else { vdesign };
            }
            x.percent = num("CAPACITY").unwrap_or(if x.full > 0.0 { x.energy * 100.0 / x.full } else { 0.0 }).clamp(0.0, 100.0);
            // UPower states: 1 charging, 2 discharging, 3 empty, 4 fully charged, 5 pending charge
            x.state = match u.get("STATUS").map(|x| x.as_str()) {
                Some("Charging") => 1, Some("Discharging") => 2, Some("Full") => 4, Some("Not charging") => 5,
                _ => if x.percent >= 99.0 { 4 } else { 0 },
            };
            x.cycles = num("CYCLE_COUNT").map(|c| c as i32).unwrap_or(-1);
            x.vendor = u.get("MANUFACTURER").cloned().unwrap_or_default();
            x.model = u.get("MODEL_NAME").cloned().unwrap_or_default();
            x.serial = u.get("SERIAL_NUMBER").cloned().unwrap_or_default();
        } else { continue; }
        out.push(x);
    }
    out
}

fn lid() -> Option<bool> {
    for d in names("/proc/acpi/button/lid") {
        if let Ok(t) = fs::read_to_string(&format!("/proc/acpi/button/lid/{}/state", d)) { return Some(t.contains("closed")); }
    }
    None
}

fn path_of(x: &Supply) -> String {
    format!("/org/freedesktop/UPower/devices/{}_{}", if x.battery { "battery" } else { "line_power" }, x.name.replace(|c: char| !c.is_ascii_alphanumeric(), "_"))
}

fn icon(percent: f64, state: u32, battery: bool) -> String {
    if !battery { return String::from("ac-adapter-symbolic"); }
    let level = if percent < 10.0 { "caution" } else if percent < 30.0 { "low" } else if percent < 60.0 { "good" } else { "full" };
    match state {
        1 => format!("battery-{}-charging-symbolic", level),
        4 => String::from("battery-full-charged-symbolic"),
        _ => format!("battery-{}-symbolic", level),
    }
}

fn dev_props(x: &Supply, now: u64) -> Vec<(&'static str, Val)> {
    let (tte, ttf) = if x.rate > 0.05 {
        (if x.state == 2 { (x.energy / x.rate * 3600.0) as i64 } else { 0 }, if x.state == 1 { ((x.full - x.energy).max(0.0) / x.rate * 3600.0) as i64 } else { 0 })
    } else { (0, 0) };
    let warning = if !x.battery || x.state != 2 { 1 } else if x.percent <= 5.0 { 4 } else if x.percent <= 10.0 { 3 } else { 1 };
    vec![
        ("NativePath", s(&x.name)), ("Vendor", s(&x.vendor)), ("Model", s(&x.model)), ("Serial", s(&x.serial)),
        ("UpdateTime", Val::T(now)), ("Type", Val::U(if x.battery { 2 } else { 1 })), ("PowerSupply", Val::B(true)),
        ("HasHistory", Val::B(false)), ("HasStatistics", Val::B(false)), ("Online", Val::B(x.online)),
        ("Energy", Val::D(x.energy)), ("EnergyEmpty", Val::D(0.0)), ("EnergyFull", Val::D(x.full)), ("EnergyFullDesign", Val::D(x.design)),
        ("EnergyRate", Val::D(x.rate)), ("Voltage", Val::D(x.volt)), ("ChargeCycles", Val::I(x.cycles)), ("Luminosity", Val::D(0.0)),
        ("TimeToEmpty", Val::X(tte)), ("TimeToFull", Val::X(ttf)), ("Percentage", Val::D(if x.battery { x.percent } else { 0.0 })),
        ("Temperature", Val::D(0.0)), ("IsPresent", Val::B(x.present)), ("State", Val::U(x.state)), ("IsRechargeable", Val::B(x.battery)),
        ("Capacity", Val::D(if x.design > 0.0 { (x.full * 100.0 / x.design).min(100.0) } else { 100.0 })), ("Technology", Val::U(if x.battery { 1 } else { 0 })),
        ("WarningLevel", Val::U(warning)), ("BatteryLevel", Val::U(1)), ("IconName", s(&icon(x.percent, x.state, x.battery))),
        ("ChargeStartThreshold", Val::U(0)), ("ChargeEndThreshold", Val::U(100)), ("ChargeThresholdEnabled", Val::B(false)),
        ("ChargeThresholdSupported", Val::B(false)),
    ]
}

/// The composite "display device": all batteries together, as UPower does
fn display(sup: &[Supply]) -> Supply {
    let bats: Vec<&Supply> = sup.iter().filter(|x| x.battery && x.present).collect();
    let mut d = Supply { name: String::from("DisplayDevice"), battery: !bats.is_empty(), present: !bats.is_empty(), ..Default::default() };
    if bats.is_empty() { return d; }
    for b in &bats { d.energy += b.energy; d.full += b.full; d.design += b.design; d.rate += b.rate; }
    d.percent = if d.full > 0.0 { (d.energy * 100.0 / d.full).min(100.0) } else { bats[0].percent };
    d.state = if bats.iter().any(|b| b.state == 1) { 1 } else if bats.iter().any(|b| b.state == 2) { 2 } else if bats.iter().all(|b| b.state == 4) { 4 } else { bats[0].state };
    d.volt = bats[0].volt;
    d
}

struct St { sup: Vec<Supply>, lid: Option<bool> }

fn on_battery(st: &St) -> bool {
    let ac = st.sup.iter().filter(|x| !x.battery).collect::<Vec<_>>();
    if !ac.is_empty() { return !ac.iter().any(|x| x.online); }
    st.sup.iter().any(|x| x.battery && x.state == 2)
}

fn mgr_props(st: &St) -> Vec<(&'static str, Val)> {
    vec![("DaemonVersion", s("1.90.4")), ("OnBattery", Val::B(on_battery(st))),
        ("LidIsClosed", Val::B(st.lid.unwrap_or(false))), ("LidIsPresent", Val::B(st.lid.is_some()))]
}

fn props(st: &St, path: &str) -> Option<Vec<(&'static str, Val)>> {
    let now = sys::clock_realtime().0;
    if path == UP { return Some(mgr_props(st)); }
    if path == DISPLAY { return Some(dev_props(&display(&st.sup), now)); }
    st.sup.iter().find(|x| path_of(x) == path).map(|x| dev_props(x, now))
}

fn introspect(st: &St, path: &str) -> String {
    let mut x = String::from("<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n<node>\n");
    x.push_str(" <interface name=\"org.freedesktop.DBus.Properties\"/>\n <interface name=\"org.freedesktop.DBus.Introspectable\"/>\n");
    if let Some(p) = props(st, path) {
        let iface = if path == UP { I_UP } else { I_DEV };
        x.push_str(&format!(" <interface name=\"{}\">\n", iface));
        if path == UP {
            x.push_str("  <method name=\"EnumerateDevices\"><arg type=\"ao\" direction=\"out\"/></method>\n");
            x.push_str("  <method name=\"GetDisplayDevice\"><arg type=\"o\" direction=\"out\"/></method>\n");
            x.push_str("  <method name=\"GetCriticalAction\"><arg type=\"s\" direction=\"out\"/></method>\n");
            x.push_str("  <signal name=\"DeviceAdded\"><arg type=\"o\"/></signal>\n  <signal name=\"DeviceRemoved\"><arg type=\"o\"/></signal>\n");
        } else {
            x.push_str("  <method name=\"Refresh\"/>\n");
        }
        for (n, v) in p { x.push_str(&format!("  <property name=\"{}\" type=\"{}\" access=\"read\"/>\n", n, v.sig())); }
        x.push_str(" </interface>\n");
    }
    if path == "/" || path == "/org" || path == "/org/freedesktop" {
        let next = match path { "/" => "org", "/org" => "freedesktop", _ => "UPower" };
        x.push_str(&format!(" <node name=\"{}\"/>\n", next));
    } else if path == UP {
        x.push_str(" <node name=\"devices\"/>\n");
    } else if path == "/org/freedesktop/UPower/devices" {
        x.push_str(" <node name=\"DisplayDevice\"/>\n");
        for d in &st.sup { x.push_str(&format!(" <node name=\"{}\"/>\n", path_of(d).rsplit('/').next().unwrap_or(""))); }
    }
    x.push_str("</node>\n");
    x
}

fn handle(bus: &mut Bus, st: &mut St, m: &Msg) {
    let a = m.args();
    let arg_s = |i: usize| a.get(i).and_then(|x| x.str()).unwrap_or("").to_string();
    match (m.iface.as_str(), m.member.as_str()) {
        ("org.freedesktop.DBus.Peer", "Ping") => bus.reply(m, &[]),
        ("org.freedesktop.DBus.Introspectable", "Introspect") | ("", "Introspect") => bus.reply(m, &[s(&introspect(st, &m.path))]),
        ("org.freedesktop.DBus.Properties", "Get") => {
            let n = arg_s(1);
            match props(st, &m.path).and_then(|p| p.into_iter().find(|(k, _)| *k == n)) {
                Some((_, x)) => bus.reply(m, &[dbus::v(x)]),
                None => bus.error(m, "org.freedesktop.DBus.Error.UnknownProperty", &format!("no property {}", n)),
            }
        }
        ("org.freedesktop.DBus.Properties", "GetAll") => {
            let p = props(st, &m.path).unwrap_or_default();
            bus.reply(m, &[asv(p)])
        }
        (_, "EnumerateDevices") => {
            let paths: Vec<String> = st.sup.iter().map(path_of).collect();
            bus.reply(m, &[dbus::ao(&paths)])
        }
        (_, "GetDisplayDevice") => bus.reply(m, &[o(DISPLAY)]),
        (_, "GetCriticalAction") => bus.reply(m, &[s("PowerOff")]),
        (_, "Refresh") => { st.sup = read_supplies(); bus.reply(m, &[]) }
        (_, "GetHistory") => bus.reply(m, &[Val::A("(udu)".into(), Vec::new())]),
        (_, "GetStatistics") => bus.reply(m, &[Val::A("(dd)".into(), Vec::new())]),
        _ => { if !m.no_reply() { bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("no method {}.{}", m.iface, m.member)); } }
    }
}

type Cache = BTreeMap<String, BTreeMap<String, String>>;

/// Emit PropertiesChanged for what changed since the last call.
fn publish(bus: &mut Bus, st: &St, cache: &mut Cache) {
    let mut paths: Vec<String> = vec![String::from(UP), String::from(DISPLAY)];
    paths.extend(st.sup.iter().map(path_of));
    for p in paths {
        let Some(list) = props(st, &p) else { continue };
        let old = cache.entry(p.clone()).or_default();
        let mut changed = Vec::new();
        for (k, v) in list {
            if k == "UpdateTime" { continue; }
            let key = format!("{:?}", DebugVal(&v));
            if old.get(k) != Some(&key) { old.insert(String::from(k), key); changed.push((k, v)); }
        }
        if !changed.is_empty() {
            let iface = if p == UP { I_UP } else { I_DEV };
            bus.props_changed(&p, iface, changed);
        }
    }
}

struct DebugVal<'a>(&'a Val);
impl core::fmt::Debug for DebugVal<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match self.0 {
            Val::B(b) => write!(f, "{}", b), Val::U(u) => write!(f, "{}", u), Val::I(i) => write!(f, "{}", i), Val::X(x) => write!(f, "{}", x),
            Val::T(t) => write!(f, "{}", t), Val::D(d) => write!(f, "{:.2}", d), Val::S(s) | Val::O(s) => write!(f, "{}", s), _ => write!(f, "?"),
        }
    }
}

fn main() -> i32 {
    let mut bus = None;
    for _ in 0..150 {
        match Bus::connect(dbus::SYSTEM_BUS) { Ok(b) => { bus = Some(b); break; } Err(_) => sys::sleep_ms(200) }
    }
    let Some(mut bus) = bus else { eprintln!("tnu-upowerd: cannot connect to the system bus"); return 1; };
    if !bus.own(I_UP) { eprintln!("tnu-upowerd: cannot own org.freedesktop.UPower"); return 1; }
    let mut ppd = Ppd::new();
    for (_, name) in PPD_PATHS { if !bus.own(name) { eprintln!("tnu-upowerd: cannot own {}", name); } }
    // holders that leave the bus lose their hold
    bus.add_match("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged'");
    let mut st = St { sup: read_supplies(), lid: lid() };
    let mut cache: Cache = BTreeMap::new();
    publish(&mut bus, &st, &mut cache);
    sys::klog(&format!("tnu-upowerd: providing org.freedesktop.UPower ({} power supplies{})", st.sup.len(), if st.lid.is_some() { ", lid" } else { "" }));
    let mut known: Vec<String> = st.sup.iter().map(path_of).collect();
    let mut last = sys::clock_monotonic_ms();
    loop {
        let now = sys::clock_monotonic_ms();
        let wait = (last + 2000).saturating_sub(now).min(2000) as i32;
        match bus.recv(wait) {
            Err(()) => { eprintln!("tnu-upowerd: the system bus went away"); return 1; }
            Ok(Some(m)) => {
                if m.kind == dbus::CALL {
                    if !ppd_handle(&mut bus, &mut ppd, &m) { handle(&mut bus, &mut st, &m); }
                } else if m.member == "NameOwnerChanged" {
                    let a = m.args();
                    let gone = a.first().and_then(|x| x.str()).unwrap_or("").to_string();
                    let new_owner = a.get(2).and_then(|x| x.str()).unwrap_or("");
                    if new_owner.is_empty() && ppd.holds.iter().any(|h| h.4 == gone) {
                        let rel: Vec<u32> = ppd.holds.iter().filter(|h| h.4 == gone).map(|h| h.0).collect();
                        ppd.holds.retain(|h| h.4 != gone);
                        ppd.apply();
                        for c in rel { for (path, i) in PPD_PATHS { bus.signal(path, i, "ProfileReleased", &[Val::U(c)]); } }
                        ppd_changed(&mut bus, &ppd);
                    }
                }
                continue;
            }
            Ok(None) => {}
        }
        last = sys::clock_monotonic_ms();
        st.sup = read_supplies();
        st.lid = lid();
        let now_paths: Vec<String> = st.sup.iter().map(path_of).collect();
        for p in now_paths.iter().filter(|p| !known.contains(p)) { bus.signal(UP, I_UP, "DeviceAdded", &[o(p)]); }
        for p in known.iter().filter(|p| !now_paths.contains(p)) { bus.signal(UP, I_UP, "DeviceRemoved", &[o(p)]); }
        known = now_paths;
        publish(&mut bus, &st, &mut cache);
    }
}
