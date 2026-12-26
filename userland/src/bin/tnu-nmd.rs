//! tnu-nmd — the NetworkManager D-Bus API (org.freedesktop.NetworkManager)
//! on top of FreeTNU's own network stack.
//!
//! KDE Plasma's network applet (plasma-nm), System Settings and other desktop
//! programs talk to NetworkManager. The real NetworkManager needs Linux
//! netlink, nl80211 and wpa_supplicant; FreeTNU's kernel does the 802.11
//! station work itself (scan, join, WPA2) and `wifi` drives it. tnu-nmd
//! publishes the interfaces, access points, saved networks (/etc/wlan.conf,
//! the file `wifi` uses) and connection state the way NetworkManager does, and
//! turns the applet's requests into `wifi connect`, `wifi disconnect` and scans.
//!
//! Objects (as NetworkManager 1.50):
//!   /org/freedesktop/NetworkManager                    Manager
//!   /org/freedesktop/NetworkManager/Settings           Settings
//!   /org/freedesktop/NetworkManager/Settings/<n>       Settings.Connection
//!   /org/freedesktop/NetworkManager/Devices/<n>        Device (+ Device.Wireless / Device.Wired)
//!   /org/freedesktop/NetworkManager/AccessPoint/<n>    AccessPoint
//!   /org/freedesktop/NetworkManager/ActiveConnection/<n>  Connection.Active
//!   /org/freedesktop/NetworkManager/IP4Config/<n>      IP4Config
//!   /org/freedesktop/NetworkManager/AgentManager       AgentManager (secret agents)
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::collections::BTreeMap;
use tnu::dbus::{self, as_, asasv, asv, ay, o, s, Bus, Msg, Val};
use tnu::{fs, net, process, sha256, sys, users};

tnu::entry!(main);

const NM: &str = "/org/freedesktop/NetworkManager";
const SETTINGS: &str = "/org/freedesktop/NetworkManager/Settings";
const AGENTS: &str = "/org/freedesktop/NetworkManager/AgentManager";
const I_NM: &str = "org.freedesktop.NetworkManager";
const I_SET: &str = "org.freedesktop.NetworkManager.Settings";
const I_CONN: &str = "org.freedesktop.NetworkManager.Settings.Connection";
const I_DEV: &str = "org.freedesktop.NetworkManager.Device";
const I_WIFI: &str = "org.freedesktop.NetworkManager.Device.Wireless";
const I_WIRED: &str = "org.freedesktop.NetworkManager.Device.Wired";
const I_AP: &str = "org.freedesktop.NetworkManager.AccessPoint";
const I_ACT: &str = "org.freedesktop.NetworkManager.Connection.Active";
const I_IP4: &str = "org.freedesktop.NetworkManager.IP4Config";
const I_AGENTS: &str = "org.freedesktop.NetworkManager.AgentManager";
const CONF: &str = "/etc/wlan.conf";
const WIFI: &str = "/usr/bin/wifi";
const JOBLOG: &str = "/run/tnu-nmd-connect.log";

// NetworkManager enums
const DEV_UNAVAILABLE: u32 = 20; const DEV_DISCONNECTED: u32 = 30; const DEV_PREPARE: u32 = 40;
const DEV_CONFIG: u32 = 50; const DEV_NEED_AUTH: u32 = 60; const DEV_IP_CONFIG: u32 = 70;
const DEV_ACTIVATED: u32 = 100; const DEV_FAILED: u32 = 120;
const AC_ACTIVATING: u32 = 1; const AC_ACTIVATED: u32 = 2; const AC_DEACTIVATED: u32 = 4;
// device state reasons
const R_NONE: u32 = 0; const R_USER: u32 = 39; const R_NO_SECRETS: u32 = 7; const R_SUPPLICANT_FAILED: u32 = 9;
const R_SSID_NOT_FOUND: u32 = 53; const R_DHCP_FAILED: u32 = 17; const R_CARRIER: u32 = 40;

#[derive(Clone)]
struct Ap { id: u32, bssid: String, ssid: String, ch: u32, rssi: i32, sec: String, seen: u64 }

#[derive(Clone)]
struct Conn { id: u32, ssid: String, psk: String, uuid: String, wired: Option<String>, saved: bool, stamp: u64 }

struct Dev {
    n: u32, name: String, wifi: bool, driver: String, state: u32, reason: u32,
    kstate: String, ssid: String, bssid: String, aps: Vec<u32>, last_scan: i64,
    addr: Option<([u8; 4], u8)>, gw: Option<[u8; 4]>, up: bool, carrier: bool, mac: [u8; 6], mtu: u32, active: u32,
    /// a scan we asked for (ms): LastScan moves when it is over
    scan_req: u64,
    /// show FAILED until then (ms), so clients see why an attempt ended
    hold: u64,
}

struct Active { id: u32, conn: u32, dev: u32, ap: u32, state: u32,
    /// refreshes since it was deactivated: it is dropped once clients have seen that
    dead: u8 }

struct Job { pid: i32, dev: u32, name: String, conn: u32, new_profile: bool, asked: bool }

/// A secret request sent to a Plasma agent, waiting for its answer.
struct Ask { serial: u32, dev: u32, conn: u32, new_profile: bool }

struct St {
    devs: Vec<Dev>, aps: Vec<Ap>, conns: Vec<Conn>, acts: Vec<Active>,
    next_ap: u32, next_conn: u32, next_act: u32,
    job: Option<Job>, ask: Option<Ask>, agents: Vec<String>,
    wifi_on: bool, scan_until: u64,
}

fn p_dev(n: u32) -> String { format!("{}/Devices/{}", NM, n) }
fn p_ap(n: u32) -> String { format!("{}/AccessPoint/{}", NM, n) }
fn p_conn(n: u32) -> String { format!("{}/{}", SETTINGS, n) }
fn p_act(n: u32) -> String { format!("{}/ActiveConnection/{}", NM, n) }
fn p_ip4(n: u32) -> String { format!("{}/IP4Config/{}", NM, n) }
fn id_of(path: &str, prefix: &str) -> Option<u32> { path.strip_prefix(prefix)?.strip_prefix('/')?.parse().ok() }

fn uuid_for(key: &str) -> String {
    let h = sha256::digest(format!("freetnu-nm:{}", key).as_bytes());
    let x = sha256::hex(&h[..16]);
    format!("{}-{}-4{}-a{}-{}", &x[..8], &x[8..12], &x[13..16], &x[17..20], &x[20..32])
}

fn ip_s(a: [u8; 4]) -> String { format!("{}.{}.{}.{}", a[0], a[1], a[2], a[3]) }
fn mac_s(m: [u8; 6]) -> String { format!("{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}", m[0], m[1], m[2], m[3], m[4], m[5]) }
fn freq(ch: u32) -> u32 { if ch == 14 { 2484 } else if ch < 14 { 2407 + 5 * ch } else { 5000 + 5 * ch } }
fn strength(rssi: i32) -> u8 { ((rssi + 100) * 2).clamp(0, 100) as u8 }
fn now_s() -> u64 { sys::clock_realtime().0 }

// ------------------------------------------------------------------ saved networks (/etc/wlan.conf)

fn read_conf() -> (Vec<(String, String)>, bool) {
    let t = fs::read_to_string(CONF).unwrap_or_default();
    let mut v = Vec::new();
    for l in t.lines() {
        if let Some(r) = l.strip_prefix("network\t") {
            let (a, b) = r.split_once('\t').unwrap_or((r, ""));
            v.push((a.to_string(), b.to_string()));
        } else if let Some(r) = l.strip_prefix("network ") {
            let (a, b) = r.split_once(' ').unwrap_or((r, ""));
            v.push((a.to_string(), b.to_string()));
        }
    }
    (v, !t.lines().any(|l| l.trim() == "autoconnect off"))
}

fn write_conf(st: &St) {
    let (_, auto) = read_conf();
    let mut t = String::from("# FreeTNU saved wireless networks (managed by 'wifi'). Format: network<TAB>ssid<TAB>passphrase\n");
    if !auto { t.push_str("autoconnect off\n"); }
    let mut v: Vec<&Conn> = st.conns.iter().filter(|c| c.wired.is_none() && c.saved).collect();
    v.sort_by(|a, b| b.stamp.cmp(&a.stamp));
    for c in v { t.push_str(&format!("network\t{}\t{}\n", c.ssid, c.psk)); }
    let _ = fs::write_mode(CONF, t.as_bytes(), 0o600);
}

/// Reload the saved networks: `wifi` (or the user) may have changed the file.
fn load_conf(st: &mut St) {
    let (v, _) = read_conf();
    let n = v.len() as u64;
    for (i, (ssid, psk)) in v.iter().enumerate() {
        let stamp = 1_000 + n - i as u64; // first line = most recently used
        match st.conns.iter_mut().find(|c| c.wired.is_none() && &c.ssid == ssid) {
            Some(c) => { c.psk = psk.clone(); c.saved = true; if c.stamp < 1_000_000 { c.stamp = stamp; } }
            None => {
                st.next_conn += 1;
                st.conns.push(Conn { id: st.next_conn, ssid: ssid.clone(), psk: psk.clone(), uuid: uuid_for(ssid), wired: None, saved: true, stamp });
            }
        }
    }
    // removed from the file (wifi forget): drop, unless it is in use
    let in_use: Vec<u32> = st.acts.iter().map(|a| a.conn).collect();
    st.conns.retain(|c| c.wired.is_some() || v.iter().any(|(k, _)| *k == c.ssid) || in_use.contains(&c.id) || !c.saved);
}

// ------------------------------------------------------------------ reading the system

struct WlanStatus { driver: String, state: String, ssid: String, bssid: String, ch: u32, rssi: i32, sec: String, scan: Vec<(String, u32, i32, String, String)> }

fn wlan_status(all: &str, dev: &str) -> Option<WlanStatus> {
    let head = format!("interface: {}\n", dev);
    let start = all.find(&head)? + head.len();
    let rest = &all[start..];
    let t = &rest[..rest.find("\ninterface: ").map_or(rest.len(), |e| e + 1)];
    let mut w = WlanStatus { driver: String::new(), state: String::new(), ssid: String::new(), bssid: String::new(), ch: 0, rssi: -100, sec: String::new(), scan: Vec::new() };
    let mut in_scan = false;
    for l in t.lines() {
        if in_scan {
            let f: Vec<&str> = l.split_whitespace().collect();
            if f.len() >= 6 && f[1] == "ch" {
                let pos = l.find(f[5]).map(|p| p + f[5].len()).unwrap_or(l.len());
                w.scan.push((f[0].to_string(), f[2].parse().unwrap_or(0), f[3].parse().unwrap_or(-100), f[5].to_string(), l[pos..].trim().to_string()));
            }
            continue;
        }
        if l.starts_with("scan results") { in_scan = true; continue; }
        if let Some((k, x)) = l.split_once(": ") {
            let x = x.trim();
            match k {
                "driver" => w.driver = x.split_whitespace().next().unwrap_or("").to_string(),
                "state" => w.state = x.to_string(),
                "ssid" => w.ssid = x.to_string(),
                "bssid" => w.bssid = x.to_string(),
                "channel" => w.ch = x.split_whitespace().next().and_then(|c| c.parse().ok()).unwrap_or(0),
                "signal" => w.rssi = x.split_whitespace().next().and_then(|c| c.parse().ok()).unwrap_or(-100),
                "security" => w.sec = x.split_whitespace().next().unwrap_or("").to_string(),
                _ => {}
            }
        }
    }
    Some(w)
}

fn default_gw(dev: &str) -> Option<[u8; 4]> {
    // /proc/net/route: Iface Destination Gateway Flags ... (hex, little endian)
    for l in fs::read_to_string("/proc/net/route").unwrap_or_default().lines().skip(1) {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() >= 3 && f[0] == dev && f[1] == "00000000" {
            let g = u32::from_str_radix(f[2], 16).ok()?;
            if g != 0 { return Some(g.to_le_bytes()); }
        }
    }
    None
}

fn sec_flags(sec: &str) -> (u32, u32, u32) {
    // (Flags, WpaFlags, RsnFlags)
    match sec {
        "open" | "" => (0, 0, 0),
        "WEP" => (1, 0, 0),
        "WPA" => (1, 0x2 | 0x20 | 0x100, 0),
        "WPA3" => (1, 0, 0x8 | 0x80 | 0x400),              // SAE, CCMP
        "WPA2/WPA3" => (1, 0, 0x8 | 0x80 | 0x100 | 0x400), // both
        "WPA2-EAP" | "other" => (1, 0, 0x8 | 0x80 | 0x200),  // 802.1X
        "OWE" => (0, 0, 0x8 | 0x80 | 0x800),
        _ => (1, 0, 0x8 | 0x80 | 0x100), // WPA2-PSK, CCMP
    }
}

/// Refresh everything from the kernel; returns true when a device's state changed.
fn refresh(st: &mut St) {
    // connections deactivated in the previous round have been announced: drop them
    st.acts.retain(|a| a.state != AC_DEACTIVATED || a.dead == 0);
    for a in st.acts.iter_mut().filter(|a| a.state == AC_DEACTIVATED) { a.dead += 1; }
    let wl = fs::read_to_string("/proc/net/wlan").unwrap_or_default();
    // every interface but the loopback (IFF_LOOPBACK)
    let names: Vec<String> = net::interfaces().into_iter().filter(|n| net::ifinfo(n).map_or(false, |i| i.flags & 0x8 == 0)).collect();
    for name in &names {
        if st.devs.iter().any(|d| &d.name == name) { continue; }
        let n = st.devs.iter().map(|d| d.n).max().unwrap_or(0) + 1;
        let wifi = wl.contains(&format!("interface: {}\n", name));
        st.devs.push(Dev {
            n, name: name.clone(), wifi, driver: String::new(), state: DEV_UNAVAILABLE, reason: R_NONE, kstate: String::new(),
            ssid: String::new(), bssid: String::new(), aps: Vec::new(), last_scan: -1, addr: None, gw: None, up: false, carrier: false,
            mac: [0; 6], mtu: 1500, active: 0, hold: 0, scan_req: 0,
        });
        if !wifi {
            // one automatic profile per wired interface, like NetworkManager's "Wired connection 1"
            st.next_conn += 1;
            st.conns.push(Conn { id: st.next_conn, ssid: String::new(), psk: String::new(), uuid: uuid_for(name), wired: Some(name.clone()), saved: true, stamp: 1 });
        }
    }
    st.devs.retain(|d| names.contains(&d.name));
    let now = sys::clock_monotonic_ms();
    for di in 0..st.devs.len() {
        let info = net::ifinfo(&st.devs[di].name);
        {
            let d = &mut st.devs[di];
            if let Some(i) = &info {
                d.up = i.flags & 1 != 0;
                d.carrier = i.flags & 0x40 != 0;
                d.mac = i.mac; d.mtu = i.mtu;
                d.addr = i.addr.filter(|a| *a != [0; 4]).map(|a| (a, u32::from_be_bytes(i.mask).count_ones() as u8));
            }
            d.gw = default_gw(&d.name);
        }
        if st.devs[di].wifi {
            let Some(w) = wlan_status(&wl, &st.devs[di].name) else { continue };
            // access points: the scan list, plus the one we are on
            let mut seen: Vec<(String, u32, i32, String, String)> = w.scan.clone();
            if !w.bssid.is_empty() && !seen.iter().any(|x| x.0.eq_ignore_ascii_case(&w.bssid)) {
                seen.push((w.bssid.clone(), w.ch, w.rssi, if w.sec.is_empty() { "WPA2".into() } else { w.sec.clone() }, w.ssid.clone()));
            }
            let mut ids = Vec::new();
            for (bssid, ch, rssi, sec, ssid) in seen {
                // ("WPA2-PSK (CCMP)": of the network we are on, if the last scan missed it)
                let sec = if sec.starts_with("WPA2-PSK") { String::from("WPA2") } else if sec.starts_with("WPA3-") { String::from("WPA3") } else { sec };
                match st.aps.iter_mut().find(|a| a.bssid.eq_ignore_ascii_case(&bssid)) {
                    Some(a) => { a.ch = ch; a.rssi = rssi; a.sec = sec; if !ssid.is_empty() { a.ssid = ssid; } a.seen = now; ids.push(a.id); }
                    None => { st.next_ap += 1; st.aps.push(Ap { id: st.next_ap, bssid, ssid, ch, rssi, sec, seen: now }); ids.push(st.next_ap); }
                }
            }
            let d = &mut st.devs[di];
            if ids != d.aps { d.last_scan = now as i64; }
            if d.scan_req != 0 && (now > d.scan_req + 2_600 && !w.state.eq_ignore_ascii_case("scan") || now > d.scan_req + 10_000) {
                d.last_scan = now as i64;
                d.scan_req = 0;
            }
            d.aps = ids;
            d.driver = w.driver; d.kstate = w.state.to_ascii_lowercase(); d.ssid = w.ssid; d.bssid = w.bssid;
        } else {
            st.devs[di].driver = String::from("freetnu");
        }
    }
    // forget access points no device lists any more
    let listed: Vec<u32> = st.devs.iter().flat_map(|d| d.aps.iter().copied()).collect();
    st.aps.retain(|a| listed.contains(&a.id));
    load_conf(st);

    // device and active connection states
    for di in 0..st.devs.len() {
        let (n, wifi) = (st.devs[di].n, st.devs[di].wifi);
        let jobbing = st.job.as_ref().map_or(false, |j| j.dev == n) || st.ask.as_ref().map_or(false, |a| a.dev == n);
        let d = &st.devs[di];
        let linked = if wifi { d.kstate == "run" } else { d.carrier };
        let state = if !d.up && !jobbing { DEV_UNAVAILABLE }
            else if jobbing {
                if st.ask.is_some() { DEV_NEED_AUTH }
                else if linked { DEV_IP_CONFIG }
                else if matches!(d.kstate.as_str(), "auth" | "assoc" | "handshake") { DEV_CONFIG }
                else { DEV_PREPARE }
            }
            else if linked && d.addr.is_some() { DEV_ACTIVATED }
            else if linked { DEV_IP_CONFIG }
            else if !wifi && !d.carrier { DEV_UNAVAILABLE }
            else if now < d.hold { DEV_FAILED }
            else { DEV_DISCONNECTED };
        // the connection in use
        let conn = if let Some(j) = st.job.as_ref().filter(|j| j.dev == n) { Some(j.conn) }
            else if let Some(a) = st.ask.as_ref().filter(|a| a.dev == n) { Some(a.conn) }
            else if state == DEV_ACTIVATED || state == DEV_IP_CONFIG {
                if wifi {
                    let ssid = d.ssid.clone();
                    match st.conns.iter().find(|c| c.wired.is_none() && c.ssid == ssid) {
                        Some(c) => Some(c.id),
                        None => {
                            // joined outside tnu-nmd without saving (wifi connect --no-save)
                            st.next_conn += 1;
                            st.conns.push(Conn { id: st.next_conn, ssid: ssid.clone(), psk: String::new(), uuid: uuid_for(&ssid), wired: None, saved: false, stamp: now_s() });
                            Some(st.next_conn)
                        }
                    }
                } else {
                    let name = d.name.clone();
                    st.conns.iter().find(|c| c.wired.as_deref() == Some(name.as_str())).map(|c| c.id)
                }
            } else { None };
        let ap = if wifi {
            let d = &st.devs[di];
            st.aps.iter().find(|a| !d.bssid.is_empty() && a.bssid.eq_ignore_ascii_case(&d.bssid)).map_or(0, |a| a.id)
        } else { 0 };
        match conn {
            Some(c) => {
                let ast = if state == DEV_ACTIVATED { AC_ACTIVATED } else { AC_ACTIVATING };
                let live = st.acts.iter().position(|a| a.dev == n && a.state != AC_DEACTIVATED);
                match live {
                    Some(i) if st.acts[i].conn == c => { let a = &mut st.acts[i]; a.state = ast; if ap != 0 { a.ap = ap; } }
                    other => {
                        // another connection took over the device
                        if let Some(i) = other { st.acts[i].state = AC_DEACTIVATED; }
                        st.next_act += 1;
                        st.acts.push(Active { id: st.next_act, conn: c, dev: n, ap, state: ast, dead: 0 });
                    }
                }
            }
            None => { for a in st.acts.iter_mut().filter(|a| a.dev == n) { a.state = AC_DEACTIVATED; } }
        }
        let act = st.acts.iter().find(|a| a.dev == n && a.state != AC_DEACTIVATED).map_or(0, |a| a.id);
        let d = &mut st.devs[di];
        d.active = act;
        if d.state != state {
            if state != DEV_FAILED && d.state != DEV_FAILED && state != DEV_DISCONNECTED { d.reason = R_NONE; }
            d.state = state;
        }
    }
}

// ------------------------------------------------------------------ properties

/// "Wired connection N", numbered over the wired interfaces like NetworkManager
fn wired_name(st: &St, dev: &str) -> String {
    let n = st.devs.iter().filter(|d| !d.wifi).position(|d| d.name == dev).unwrap_or(0) + 1;
    format!("Wired connection {}", n)
}

fn conn_settings(st: &St, c: &Conn, secrets: bool) -> Val {
    let mut g: Vec<(&str, Vec<(&str, Val)>)> = Vec::new();
    match &c.wired {
        Some(dev) => {
            g.push(("connection", vec![("id", s(&wired_name(st, dev))), ("uuid", s(&c.uuid)), ("type", s("802-3-ethernet")),
                ("interface-name", s(dev)), ("autoconnect", Val::B(true))]));
            g.push(("802-3-ethernet", vec![]));
        }
        None => {
            g.push(("connection", vec![("id", s(&c.ssid)), ("uuid", s(&c.uuid)), ("type", s("802-11-wireless")),
                ("autoconnect", Val::B(true)), ("permissions", Val::A("s".into(), vec![]))]));
            let mut w = vec![("ssid", ay(c.ssid.as_bytes())), ("mode", s("infrastructure"))];
            let secured = !c.psk.is_empty() || st.aps.iter().any(|a| a.ssid == c.ssid && a.sec != "open");
            if secured { w.push(("security", s("802-11-wireless-security"))); }
            g.push(("802-11-wireless", w));
            if secured {
                // (a network with both is one with WPA2 for who asks: the kernel takes the better one)
                let sae = { let mut l = st.aps.iter().filter(|a| a.ssid == c.ssid).peekable(); l.peek().is_some() && l.all(|a| a.sec == "WPA3") };
                let mut sec = vec![("key-mgmt", s(if sae { "sae" } else { "wpa-psk" })), ("auth-alg", s("open")), ("psk-flags", Val::U(0))];
                if secrets && !c.psk.is_empty() { sec.push(("psk", s(&c.psk))); }
                g.push(("802-11-wireless-security", sec));
            }
        }
    }
    // when it was last used, if this is known (a small number only sorts them)
    if c.stamp >= 1_000_000 { g[0].1.push(("timestamp", Val::T(c.stamp))); }
    g.push(("ipv4", vec![("method", s("auto"))]));
    g.push(("ipv6", vec![("method", s("ignore"))]));
    asasv(g)
}

fn objects(st: &St) -> Vec<(String, Vec<&'static str>)> {
    let mut v = vec![(String::from(NM), vec![I_NM]), (String::from(SETTINGS), vec![I_SET]), (String::from(AGENTS), vec![I_AGENTS])];
    for c in &st.conns { v.push((p_conn(c.id), vec![I_CONN])); }
    for d in &st.devs {
        v.push((p_dev(d.n), vec![I_DEV, if d.wifi { I_WIFI } else { I_WIRED }]));
        v.push((p_ip4(d.n), vec![I_IP4]));
    }
    for a in &st.aps { v.push((p_ap(a.id), vec![I_AP])); }
    for a in &st.acts { v.push((p_act(a.id), vec![I_ACT])); }
    v
}

fn nm_state(st: &St) -> u32 {
    if st.devs.iter().any(|d| d.state == DEV_ACTIVATED) {
        if st.devs.iter().any(|d| d.state == DEV_ACTIVATED && d.gw.is_some()) { 70 } else { 50 }
    } else if st.devs.iter().any(|d| (DEV_PREPARE..=DEV_IP_CONFIG).contains(&d.state)) { 40 } else { 20 }
}

fn primary(st: &St) -> Option<&Active> {
    let d = st.devs.iter().filter(|d| d.state == DEV_ACTIVATED).max_by_key(|d| (d.gw.is_some(), !d.wifi))?;
    st.acts.iter().find(|a| a.id == d.active)
}

fn props(st: &St, path: &str, iface: &str) -> Vec<(&'static str, Val)> {
    let root = |p: Option<String>| o(&p.unwrap_or_else(|| String::from("/")));
    match iface {
        I_NM if path == NM => {
            let devs: Vec<String> = st.devs.iter().map(|d| p_dev(d.n)).collect();
            let acts: Vec<String> = st.acts.iter().filter(|a| a.state != AC_DEACTIVATED).map(|a| p_act(a.id)).collect();
            let prim = primary(st);
            let activating = st.acts.iter().find(|a| a.state == AC_ACTIVATING).map(|a| p_act(a.id));
            let state = nm_state(st);
            let hw = st.devs.iter().any(|d| d.wifi);
            vec![
                ("Devices", dbus::ao(&devs)), ("AllDevices", dbus::ao(&devs)), ("Checkpoints", dbus::ao(&[])),
                ("NetworkingEnabled", Val::B(true)), ("WirelessEnabled", Val::B(st.wifi_on)), ("WirelessHardwareEnabled", Val::B(hw)),
                ("WwanEnabled", Val::B(false)), ("WwanHardwareEnabled", Val::B(false)), ("WimaxEnabled", Val::B(false)), ("WimaxHardwareEnabled", Val::B(false)),
                ("RadioFlags", Val::U(if hw { 1 } else { 0 })),
                ("ActiveConnections", dbus::ao(&acts)), ("PrimaryConnection", root(prim.map(|a| p_act(a.id)))),
                ("PrimaryConnectionType", s(prim.map_or("", |a| if st.devs.iter().any(|d| d.n == a.dev && d.wifi) { "802-11-wireless" } else { "802-3-ethernet" }))),
                ("Metered", Val::U(4)), ("ActivatingConnection", root(activating)), ("Startup", Val::B(false)),
                ("Version", s("1.50.2")), ("VersionInfo", Val::A("u".into(), vec![Val::U(0x013202), Val::U(0)])),
                ("Capabilities", Val::A("u".into(), vec![])), ("State", Val::U(state)),
                ("Connectivity", Val::U(if state == 70 { 4 } else if state >= 50 { 3 } else { 1 })),
                ("ConnectivityCheckAvailable", Val::B(false)), ("ConnectivityCheckEnabled", Val::B(false)), ("ConnectivityCheckUri", s("")),
                ("GlobalDnsConfiguration", asv(vec![])),
            ]
        }
        I_SET if path == SETTINGS => {
            let c: Vec<String> = st.conns.iter().map(|c| p_conn(c.id)).collect();
            let host = fs::read_to_string("/etc/hostname").unwrap_or_default();
            vec![("Connections", dbus::ao(&c)), ("Hostname", s(host.trim())), ("CanModify", Val::B(true)), ("VersionId", Val::T(1))]
        }
        I_AGENTS => vec![],
        I_CONN => {
            let Some(c) = id_of(path, SETTINGS).and_then(|i| st.conns.iter().find(|c| c.id == i)) else { return vec![] };
            vec![("Unsaved", Val::B(!c.saved)), ("Flags", Val::U(if c.saved { 0 } else { 1 })),
                 ("Filename", s(if c.wired.is_none() && c.saved { CONF } else { "" }))]
        }
        I_DEV | I_WIFI | I_WIRED => {
            let Some(d) = id_of(path, &format!("{}/Devices", NM)).and_then(|i| st.devs.iter().find(|d| d.n == i)) else { return vec![] };
            if iface == I_DEV {
                let avail: Vec<String> = st.conns.iter().filter(|c| match &c.wired {
                    Some(w) => *w == d.name,
                    None => d.wifi && d.aps.iter().any(|a| st.aps.iter().any(|x| x.id == *a && x.ssid == c.ssid)),
                }).map(|c| p_conn(c.id)).collect();
                let ip = d.addr.map_or(0, |(a, _)| u32::from_le_bytes(a));
                vec![
                    ("Udi", s(&format!("/sys/class/net/{}", d.name))), ("Path", s("")), ("Interface", s(&d.name)), ("IpInterface", s(if d.state >= DEV_IP_CONFIG && d.state <= DEV_ACTIVATED { &d.name } else { "" })),
                    ("Driver", s(&d.driver)), ("DriverVersion", s("")), ("FirmwareVersion", s("")), ("Capabilities", Val::U(1 | 2)),
                    ("Ip4Address", Val::U(ip)), ("State", Val::U(d.state)), ("StateReason", Val::R(vec![Val::U(d.state), Val::U(d.reason)])),
                    ("ActiveConnection", root((d.active != 0).then(|| p_act(d.active)))),
                    ("Ip4Config", root((d.state == DEV_ACTIVATED).then(|| p_ip4(d.n)))), ("Dhcp4Config", o("/")), ("Ip6Config", o("/")), ("Dhcp6Config", o("/")),
                    ("Managed", Val::B(true)), ("Autoconnect", Val::B(true)), ("FirmwareMissing", Val::B(d.wifi && d.driver.is_empty())), ("NmPluginMissing", Val::B(false)),
                    ("DeviceType", Val::U(if d.wifi { 2 } else { 1 })), ("AvailableConnections", dbus::ao(&avail)), ("PhysicalPortId", s("")),
                    ("Mtu", Val::U(d.mtu)), ("Metered", Val::U(0)), ("LldpNeighbors", Val::A("a{sv}".into(), vec![])), ("Real", Val::B(true)),
                    ("Ip4Connectivity", Val::U(if d.state == DEV_ACTIVATED { if d.gw.is_some() { 4 } else { 3 } } else { 1 })), ("Ip6Connectivity", Val::U(1)),
                    ("InterfaceFlags", Val::U(if d.up { 1 } else { 0 } | if d.carrier { 0x10000 } else { 0 })), ("HwAddress", s(&mac_s(d.mac))),
                    ("Ports", dbus::ao(&[])),
                ]
            } else if iface == I_WIFI {
                let aps: Vec<String> = d.aps.iter().map(|a| p_ap(*a)).collect();
                let cur = st.aps.iter().find(|a| !d.bssid.is_empty() && a.bssid.eq_ignore_ascii_case(&d.bssid) && d.kstate == "run");
                vec![
                    ("HwAddress", s(&mac_s(d.mac))), ("PermHwAddress", s(&mac_s(d.mac))), ("Mode", Val::U(2)),
                    ("Bitrate", Val::U(if cur.is_some() { 144_000 } else { 0 })), ("AccessPoints", dbus::ao(&aps)),
                    ("ActiveAccessPoint", root(cur.map(|a| p_ap(a.id)))),
                    // WEP, WPA, RSN, TKIP, CCMP, AP mode no, ADHOC no, 2.4 GHz, 5 GHz
                    ("WirelessCapabilities", Val::U(0x1 | 0x2 | 0x4 | 0x8 | 0x10 | 0x20 | 0x200 | 0x400)),
                    ("LastScan", Val::X(d.last_scan)),
                ]
            } else {
                vec![("HwAddress", s(&mac_s(d.mac))), ("PermHwAddress", s(&mac_s(d.mac))), ("Speed", Val::U(if d.carrier { 1000 } else { 0 })),
                     ("S390Subchannels", Val::A("s".into(), vec![])), ("Carrier", Val::B(d.carrier))]
            }
        }
        I_AP => {
            let Some(a) = id_of(path, &format!("{}/AccessPoint", NM)).and_then(|i| st.aps.iter().find(|a| a.id == i)) else { return vec![] };
            let (f, w, r) = sec_flags(&a.sec);
            let age = (sys::clock_monotonic_ms().saturating_sub(a.seen) / 1000) as i32;
            let up = (sys::clock_monotonic_ms() / 1000) as i32;
            vec![
                ("Flags", Val::U(f)), ("WpaFlags", Val::U(w)), ("RsnFlags", Val::U(r)), ("Ssid", ay(a.ssid.as_bytes())),
                ("Frequency", Val::U(freq(a.ch))), ("HwAddress", s(&a.bssid.to_ascii_uppercase())), ("Mode", Val::U(2)),
                ("MaxBitrate", Val::U(if a.ch > 14 { 866_000 } else { 144_000 })), ("Bandwidth", Val::U(20)),
                ("Strength", Val::Y(strength(a.rssi))), ("LastSeen", Val::I(up - age)),
            ]
        }
        I_ACT => {
            let Some(a) = id_of(path, &format!("{}/ActiveConnection", NM)).and_then(|i| st.acts.iter().find(|a| a.id == i)) else { return vec![] };
            let c = st.conns.iter().find(|c| c.id == a.conn);
            let d = st.devs.iter().find(|d| d.n == a.dev);
            let wifi = d.map_or(false, |d| d.wifi);
            let id = match c { Some(c) if c.wired.is_none() => c.ssid.clone(), Some(c) => wired_name(st, c.wired.as_deref().unwrap_or("")), None => String::new() };
            let is_primary = primary(st).map_or(false, |p| p.id == a.id);
            vec![
                ("Connection", o(&p_conn(a.conn))), ("SpecificObject", root((a.ap != 0).then(|| p_ap(a.ap)))),
                ("Id", s(&id)), ("Uuid", s(c.map_or("", |c| c.uuid.as_str()))),
                ("Type", s(if wifi { "802-11-wireless" } else { "802-3-ethernet" })), ("Devices", dbus::ao(&[p_dev(a.dev)])),
                ("State", Val::U(a.state)), ("StateFlags", Val::U(if a.state == AC_ACTIVATED { 0x1 | 0x4 | 0x10 } else { 0 })),
                ("Default", Val::B(is_primary)), ("Default6", Val::B(false)),
                ("Ip4Config", root((a.state == AC_ACTIVATED).then(|| p_ip4(a.dev)))), ("Dhcp4Config", o("/")),
                ("Ip6Config", o("/")), ("Dhcp6Config", o("/")), ("Vpn", Val::B(false)), ("Master", o("/")), ("Controller", o("/")),
            ]
        }
        I_IP4 => {
            let Some(d) = id_of(path, &format!("{}/IP4Config", NM)).and_then(|i| st.devs.iter().find(|d| d.n == i)) else { return vec![] };
            let dns: Vec<[u8; 4]> = fs::read_to_string("/etc/resolv.conf").unwrap_or_default().lines()
                .filter_map(|l| l.strip_prefix("nameserver")).filter_map(|x| net::parse4(x.trim())).collect();
            let mut addr = Vec::new();
            let mut old = Vec::new();
            if let Some((a, p)) = d.addr {
                addr.push(asv(vec![("address", s(&ip_s(a))), ("prefix", Val::U(p as u32))]));
                old.push(Val::A("u".into(), vec![Val::U(u32::from_le_bytes(a)), Val::U(p as u32), Val::U(d.gw.map_or(0, u32::from_le_bytes))]));
            }
            let mut routes = Vec::new();
            if let Some(g) = d.gw { routes.push(asv(vec![("dest", s("0.0.0.0")), ("prefix", Val::U(0)), ("next-hop", s(&ip_s(g))), ("metric", Val::U(100))])); }
            vec![
                ("AddressData", Val::A("a{sv}".into(), addr)), ("Addresses", Val::A("au".into(), old)),
                ("Gateway", s(&d.gw.map(ip_s).unwrap_or_default())),
                ("RouteData", Val::A("a{sv}".into(), routes)), ("Routes", Val::A("au".into(), vec![])),
                ("NameserverData", Val::A("a{sv}".into(), dns.iter().map(|a| asv(vec![("address", s(&ip_s(*a)))])).collect())),
                ("Nameservers", Val::A("u".into(), dns.iter().map(|a| Val::U(u32::from_le_bytes(*a))).collect())),
                ("Domains", as_(&[])), ("Searches", as_(&[])), ("DnsOptions", as_(&[])), ("DnsPriority", Val::I(100)),
                ("WinsServerData", as_(&[])), ("WinsServers", Val::A("u".into(), vec![])),
            ]
        }
        _ => vec![],
    }
}

// ------------------------------------------------------------------ change signals

type Cache = BTreeMap<String, Vec<(&'static str, Val)>>;

/// Compare every object's properties with what clients last saw and send
/// PropertiesChanged, the add/remove signals and the StateChanged signals.
fn publish(bus: &mut Bus, st: &St, cache: &mut Cache) {
    let objs = objects(st);
    let mut fresh: Cache = BTreeMap::new();
    for (p, ifs) in &objs { for i in ifs { fresh.insert(format!("{}|{}", p, i), props(st, p, i)); } }
    // removals first
    let gone: Vec<String> = cache.keys().filter(|k| !fresh.contains_key(*k)).cloned().collect();
    for k in &gone {
        let (p, i) = k.split_once('|').unwrap();
        match i {
            I_AP => { for d in st.devs.iter().filter(|d| d.wifi) { bus.signal(&p_dev(d.n), I_WIFI, "AccessPointRemoved", &[o(p)]); } }
            I_CONN => bus.signal(p, I_CONN, "Removed", &[]),
            I_DEV => bus.signal(NM, I_NM, "DeviceRemoved", &[o(p)]),
            _ => {}
        }
        if i == I_CONN { bus.signal(SETTINGS, I_SET, "ConnectionRemoved", &[o(p)]); }
        bus.signal("/org/freedesktop", "org.freedesktop.DBus.ObjectManager", "InterfacesRemoved", &[o(p), as_(&[i])]);
        cache.remove(k);
    }
    for (k, now) in fresh {
        let (p, i) = k.split_once('|').unwrap();
        match cache.get(&k) {
            None => {
                bus.signal("/org/freedesktop", "org.freedesktop.DBus.ObjectManager", "InterfacesAdded",
                    &[o(p), Val::A("{sa{sv}}".into(), vec![Val::E(Box::new(s(i)), Box::new(asv(now.clone())))])]);
                match i {
                    I_AP => { if let Some(d) = st.devs.iter().find(|d| d.aps.iter().any(|a| p_ap(*a) == p)) { bus.signal(&p_dev(d.n), I_WIFI, "AccessPointAdded", &[o(p)]); } }
                    I_CONN => bus.signal(SETTINGS, I_SET, "NewConnection", &[o(p)]),
                    I_DEV => bus.signal(NM, I_NM, "DeviceAdded", &[o(p)]),
                    _ => {}
                }
            }
            Some(old) => {
                let changed: Vec<(&str, Val)> = now.iter().filter(|(n, x)| !old.iter().any(|(m, y)| m == n && y == x)).map(|(n, x)| (*n, x.clone())).collect();
                if changed.is_empty() { continue; }
                let st_old = old.iter().find(|(n, _)| *n == "State").map(|(_, x)| x.u32().unwrap_or(0));
                let st_new = changed.iter().find(|(n, _)| *n == "State").and_then(|(_, x)| x.u32());
                bus.props_changed(p, i, changed);
                if let (Some(a), Some(b)) = (st_old, st_new) {
                    match i {
                        I_DEV => {
                            let r = id_of(p, &format!("{}/Devices", NM)).and_then(|n| st.devs.iter().find(|d| d.n == n)).map_or(0, |d| d.reason);
                            bus.signal(p, I_DEV, "StateChanged", &[Val::U(b), Val::U(a), Val::U(r)]);
                        }
                        I_ACT => bus.signal(p, I_ACT, "StateChanged", &[Val::U(b), Val::U(0)]),
                        I_NM => bus.signal(NM, I_NM, "StateChanged", &[Val::U(b)]),
                        _ => {}
                    }
                }
            }
        }
        cache.insert(k, now);
    }
}

// ------------------------------------------------------------------ actions

fn kill_job(st: &mut St) {
    if let Some(j) = st.job.take() {
        sys::kill(j.pid, 9);
        let mut status = 0;
        sys::wait4(j.pid, &mut status, 0);
        // the killed `wifi` leaves its lock behind
        sys::unlink(&format!("/run/wifi-{}.lock", j.name));
    }
    st.ask = None;
}

fn stop_dhcp(dev: &str) {
    if let Ok(p) = fs::read_to_string(&format!("/run/dhclient-{}.pid", dev)) {
        if let Ok(pid) = p.trim().parse::<i32>() { if pid > 1 { sys::kill(pid, 15); } }
    }
}

/// Run `wifi -i <dev> connect <ssid>` in the background (the passphrase is in /etc/wlan.conf).
fn start_job(st: &mut St, dev: u32, conn: u32, new_profile: bool, asked: bool) -> bool {
    kill_job(st);
    let Some(d) = st.devs.iter().find(|d| d.n == dev) else { return false };
    let name = d.name.clone();
    if let Some(d) = st.devs.iter_mut().find(|d| d.n == dev) { d.hold = 0; d.reason = R_NONE; }
    let Some(c) = st.conns.iter_mut().find(|c| c.id == conn) else { return false };
    c.stamp = now_s();
    let ssid = c.ssid.clone();
    if c.wired.is_some() {
        // wired: (re)run DHCP
        stop_dhcp(&name);
        let _ = net::set_flags(&name, 1, 0);
        // a fixed address (/etc/network.conf) is set again instead
        if fs::read_to_string("/etc/network.conf").unwrap_or_default().lines().any(|l| l.starts_with(&format!("static {} ", name))) {
            return spawn_job(st, &["/bin/tsh", "/etc/bootd/scripts/network.sh"], dev, conn, new_profile, asked);
        }
        return spawn_job(st, &["/sbin/dhclient", "-b", &name], dev, conn, new_profile, asked);
    }
    write_conf(st);
    if !st.wifi_on { st.wifi_on = true; }
    let _ = net::set_flags(&name, 1, 0);
    stop_dhcp(&name);
    spawn_job(st, &[WIFI, "-i", &name, "connect", &ssid], dev, conn, new_profile, asked)
}

fn spawn_job(st: &mut St, argv: &[&str], dev: u32, conn: u32, new_profile: bool, asked: bool) -> bool {
    let pid = sys::fork();
    if pid == 0 {
        let null = sys::open("/dev/null", sys::O_RDWR, 0);
        let log = sys::open(JOBLOG, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o600);
        if null >= 0 { sys::dup2(null as i32, 0); }
        if log >= 0 { sys::dup2(log as i32, 1); sys::dup2(log as i32, 2); }
        sys::execve(argv[0], argv, &[String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin")]);
        sys::exit(127);
    }
    if pid < 0 { return false; }
    let name = st.devs.iter().find(|d| d.n == dev).map(|d| d.name.clone()).unwrap_or_default();
    st.job = Some(Job { pid: pid as i32, dev, name, conn, new_profile, asked });
    sys::klog(&format!("tnu-nmd: activating {} ({})", argv.last().unwrap_or(&""), pid));
    true
}

/// Ask the registered secret agent (Plasma's password dialog) for a passphrase.
fn ask_secret(bus: &mut Bus, st: &mut St, dev: u32, conn: u32, new_profile: bool, again: bool) -> bool {
    let Some(agent) = st.agents.last().cloned() else { return false };
    let Some(c) = st.conns.iter().find(|c| c.id == conn).cloned() else { return false };
    let settings = conn_settings(st, &c, false);
    // flags: ALLOW_INTERACTION (1) | REQUEST_NEW (2) after a failure
    let flags = 1 | if again { 2 } else { 0 };
    let serial = bus.call(&agent, "/org/freedesktop/NetworkManager/SecretAgent", "org.freedesktop.NetworkManager.SecretAgent", "GetSecrets",
        &[settings, o(&p_conn(conn)), s("802-11-wireless-security"), as_(&["psk"]), Val::U(flags)]);
    st.ask = Some(Ask { serial, dev, conn, new_profile });
    true
}

/// A background connect finished.
fn job_done(bus: &mut Bus, st: &mut St, code: i32) {
    let Some(j) = st.job.take() else { return };
    let log = fs::read_to_string(JOBLOG).unwrap_or_default();
    let _ = sys::unlink(JOBLOG);
    if code == 0 { sys::klog("tnu-nmd: connected"); return; }
    let reason = if log.contains("passphrase") { R_NO_SECRETS }
        else if log.contains("not found") || log.contains("not in range") { R_SSID_NOT_FOUND }
        else if log.contains("DHCP") { R_DHCP_FAILED }
        else if log.contains("handshake") { R_SUPPLICANT_FAILED }
        else { R_CARRIER };
    let why = log.lines().filter(|l| l.starts_with("wifi:")).last().unwrap_or("").to_string();
    sys::klog(&format!("tnu-nmd: activation failed: {}", why));
    let wifi = st.devs.iter().any(|d| d.n == j.dev && d.wifi);
    if wifi && reason == R_NO_SECRETS && !j.asked && ask_secret(bus, st, j.dev, j.conn, j.new_profile, true) { return; }
    if let Some(d) = st.devs.iter_mut().find(|d| d.n == j.dev) { d.reason = reason; d.hold = sys::clock_monotonic_ms() + 3000; }
    for a in st.acts.iter_mut().filter(|a| a.dev == j.dev) { a.state = AC_DEACTIVATED; }
    if wifi && j.new_profile && reason == R_NO_SECRETS {
        // a network added from the applet with a wrong passphrase is not kept
        st.conns.retain(|c| c.id != j.conn);
        write_conf(st);
    }
}

fn disconnect(st: &mut St, dev: u32) {
    if st.job.as_ref().map_or(false, |j| j.dev == dev) || st.ask.as_ref().map_or(false, |a| a.dev == dev) { kill_job(st); }
    let Some(d) = st.devs.iter_mut().find(|d| d.n == dev) else { return };
    d.reason = R_USER;
    let name = d.name.clone();
    stop_dhcp(&name);
    if d.wifi {
        let _ = net::text_ioctl(0x89F3, &name, &[]); // SIOCSWLANLEAVE
    }
    if let Some(a) = net::ifinfo(&name).and_then(|i| i.addr).filter(|a| *a != [0; 4]) { let _ = net::del_addr(&name, a); }
    for a in st.acts.iter_mut().filter(|a| a.dev == dev) { a.state = AC_DEACTIVATED; }
}

fn set_wifi(st: &mut St, on: bool) {
    st.wifi_on = on;
    let wifis: Vec<u32> = st.devs.iter().filter(|d| d.wifi).map(|d| d.n).collect();
    for n in wifis {
        if !on { disconnect(st, n); }
        if let Some(d) = st.devs.iter().find(|d| d.n == n) { let _ = net::set_flags(&d.name, if on { 1 } else { 0 }, if on { 0 } else { 1 }); }
    }
}

fn scan(st: &mut St, dev: u32) {
    if let Some(d) = st.devs.iter().find(|d| d.n == dev && d.wifi) {
        // a scan while joining would abort the join
        if st.job.as_ref().map_or(false, |j| j.dev == dev) { return; }
        let name = d.name.clone();
        // (at boot it is `wifi auto` that joins)
        if fs::exists(&format!("/run/wifi-{}.lock", name)) { return; }
        let _ = net::text_ioctl(0x89F0, &name, &[]); // SIOCSWLANSCAN
        let now = sys::clock_monotonic_ms();
        st.scan_until = now + 6000;
        if let Some(d) = st.devs.iter_mut().find(|d| d.n == dev) { d.scan_req = now; }
    }
}

/// Settings from AddConnection/AddAndActivateConnection/Update: (ssid, psk, wired)
fn parse_settings(x: &Val, st: &St, ap: Option<&str>) -> Option<(String, Option<String>, bool)> {
    let ctype = x.get("connection").and_then(|c| c.get("type")).and_then(|t| t.str()).unwrap_or("802-11-wireless").to_string();
    if ctype == "802-3-ethernet" { return Some((String::new(), None, true)); }
    if ctype != "802-11-wireless" { return None; }
    let mut ssid = x.get("802-11-wireless").and_then(|w| w.get("ssid")).and_then(|b| b.bytes()).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default();
    if ssid.is_empty() {
        if let Some(a) = ap.and_then(|p| id_of(p, &format!("{}/AccessPoint", NM))).and_then(|i| st.aps.iter().find(|a| a.id == i)) { ssid = a.ssid.clone(); }
    }
    if ssid.is_empty() { return None; }
    let psk = x.get("802-11-wireless-security").and_then(|w| w.get("psk")).and_then(|p| p.str()).map(String::from);
    Some((ssid, psk, false))
}

fn add_conn(st: &mut St, ssid: &str, psk: Option<String>, uuid: Option<&str>, saved: bool) -> (u32, bool) {
    if let Some(c) = st.conns.iter_mut().find(|c| c.wired.is_none() && c.ssid == ssid) {
        if let Some(p) = psk { c.psk = p; }
        if saved { c.saved = true; }
        return (c.id, false);
    }
    st.next_conn += 1;
    st.conns.push(Conn { id: st.next_conn, ssid: ssid.to_string(), psk: psk.unwrap_or_default(), uuid: uuid.map(String::from).unwrap_or_else(|| uuid_for(ssid)), wired: None, saved, stamp: now_s() });
    (st.next_conn, true)
}

fn needs_psk(st: &St, c: &Conn) -> bool {
    c.wired.is_none() && c.psk.is_empty() && st.aps.iter().any(|a| a.ssid == c.ssid && a.sec != "open")
}

// ------------------------------------------------------------------ requests

fn privileged(bus: &mut Bus, m: &Msg) -> bool {
    match bus.uid_of(&m.sender) {
        Some(0) => true,
        Some(u) => {
            let pw = fs::read_to_string("/etc/passwd").unwrap_or_default();
            let name = pw.lines().find_map(|l| { let f: Vec<&str> = l.split(':').collect(); (f.len() > 2 && f[2].parse() == Ok(u)).then(|| f[0].to_string()) });
            name.map_or(false, |n| users::groups_of(&n).iter().any(|g| g == "wheel" || g == "sudo" || g == "netdev"))
        }
        None => false,
    }
}

fn introspect(st: &St, path: &str) -> String {
    let mut x = String::from("<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n<node>\n");
    x.push_str(" <interface name=\"org.freedesktop.DBus.Properties\"/>\n <interface name=\"org.freedesktop.DBus.Introspectable\"/>\n");
    let objs = objects(st);
    if let Some((_, ifs)) = objs.iter().find(|(p, _)| p == path) {
        for i in ifs {
            x.push_str(&format!(" <interface name=\"{}\">\n", i));
            for (n, v) in props(st, path, i) { x.push_str(&format!("  <property name=\"{}\" type=\"{}\" access=\"read\"/>\n", n, v.sig())); }
            x.push_str(" </interface>\n");
        }
    }
    // child nodes
    let pre = if path == "/" { String::from("/") } else { format!("{}/", path) };
    let mut kids: Vec<String> = Vec::new();
    for (p, _) in &objs {
        if let Some(r) = p.strip_prefix(&pre) {
            let k = r.split('/').next().unwrap_or("").to_string();
            if !k.is_empty() && !kids.contains(&k) { kids.push(k); }
        }
    }
    for k in kids { x.push_str(&format!(" <node name=\"{}\"/>\n", k)); }
    x.push_str("</node>\n");
    x
}

fn handle(bus: &mut Bus, st: &mut St, cache: &mut Cache, m: &Msg) {
    let a = m.args();
    let arg_s = |i: usize| a.get(i).and_then(|x| x.str()).unwrap_or("").to_string();
    let no_object = |bus: &mut Bus| bus.error(m, "org.freedesktop.DBus.Error.UnknownObject", &format!("no object {}", m.path));
    let denied = |bus: &mut Bus| bus.error(m, "org.freedesktop.NetworkManager.PermissionDenied", "not authorized: you must be root or in the wheel group");
    match (m.iface.as_str(), m.member.as_str()) {
        ("org.freedesktop.DBus.Peer", "Ping") => return bus.reply(m, &[]),
        ("org.freedesktop.DBus.Introspectable", "Introspect") | ("", "Introspect") => return bus.reply(m, &[s(&introspect(st, &m.path))]),
        ("org.freedesktop.DBus.ObjectManager", "GetManagedObjects") => {
            let items = objects(st).into_iter().filter(|(p, _)| p.starts_with(NM)).map(|(p, ifs)| {
                let ifv = ifs.iter().map(|i| Val::E(Box::new(s(i)), Box::new(asv(props(st, &p, i))))).collect();
                Val::E(Box::new(o(&p)), Box::new(Val::A("{sa{sv}}".into(), ifv)))
            }).collect();
            return bus.reply(m, &[Val::A("{oa{sa{sv}}}".into(), items)]);
        }
        ("org.freedesktop.DBus.Properties", "Get") => {
            let (i, n) = (arg_s(0), arg_s(1));
            match props(st, &m.path, &i).into_iter().find(|(k, _)| *k == n) {
                Some((_, x)) => bus.reply(m, &[dbus::v(x)]),
                None => bus.error(m, "org.freedesktop.DBus.Error.UnknownProperty", &format!("no property {}.{}", i, n)),
            }
            return;
        }
        ("org.freedesktop.DBus.Properties", "GetAll") => return bus.reply(m, &[asv(props(st, &m.path, &arg_s(0)))]),
        ("org.freedesktop.DBus.Properties", "Set") => {
            let (i, n) = (arg_s(0), arg_s(1));
            let x = a.get(2).cloned().unwrap_or(Val::B(false));
            match (i.as_str(), n.as_str()) {
                (I_NM, "WirelessEnabled") => {
                    if !privileged(bus, m) { return denied(bus); }
                    set_wifi(st, x.bool().unwrap_or(true));
                    bus.reply(m, &[]);
                }
                (I_DEV, "Managed") | (I_DEV, "Autoconnect") | (I_NM, "WwanEnabled") | (I_NM, "ConnectivityCheckEnabled") => bus.reply(m, &[]),
                _ => bus.error(m, "org.freedesktop.DBus.Error.PropertyReadOnly", &format!("{} is read-only", n)),
            }
            return;
        }
        _ => {}
    }
    let path = m.path.clone();
    match (m.iface.as_str(), m.member.as_str()) {
        // ---- manager
        (I_NM, "GetDevices") | (I_NM, "GetAllDevices") => { let d: Vec<String> = st.devs.iter().map(|d| p_dev(d.n)).collect(); bus.reply(m, &[dbus::ao(&d)]); }
        (I_NM, "GetDeviceByIpIface") => match st.devs.iter().find(|d| d.name == arg_s(0)) {
            Some(d) => bus.reply(m, &[o(&p_dev(d.n))]),
            None => bus.error(m, "org.freedesktop.NetworkManager.UnknownDevice", "no such interface"),
        },
        (I_NM, "GetPermissions") => {
            let yes = if privileged(bus, m) { "yes" } else { "auth" };
            let names = ["enable-disable-network", "enable-disable-wifi", "enable-disable-wwan", "enable-disable-wimax", "sleep-wake",
                "network-control", "wifi.share.protected", "wifi.share.open", "settings.modify.system", "settings.modify.own",
                "settings.modify.hostname", "settings.modify.global-dns", "reload", "checkpoint-rollback", "enable-disable-statistics",
                "enable-disable-connectivity-check", "wifi.scan"];
            let v = names.iter().map(|n| Val::E(Box::new(s(&format!("org.freedesktop.NetworkManager.{}", n))), Box::new(s(if *n == "wifi.scan" { "yes" } else { yes })))).collect();
            bus.reply(m, &[Val::A("{ss}".into(), v)]);
        }
        (I_NM, "state") => bus.reply(m, &[Val::U(nm_state(st))]),
        (I_NM, "CheckConnectivity") => { let s_ = nm_state(st); bus.reply(m, &[Val::U(if s_ == 70 { 4 } else if s_ >= 50 { 3 } else { 1 })]); }
        (I_NM, "Enable") | (I_NM, "Sleep") | (I_NM, "Reload") | (I_NM, "SetLogging") => bus.reply(m, &[]),
        (I_NM, "GetLogging") => bus.reply(m, &[s("INFO"), s("PLATFORM,WIFI,DHCP4")]),
        (I_NM, "ActivateConnection") => {
            if !privileged(bus, m) { return denied(bus); }
            let (cp, dp) = (arg_s(0), arg_s(1));
            let Some(cid) = id_of(&cp, SETTINGS).filter(|i| st.conns.iter().any(|c| c.id == *i)) else {
                return bus.error(m, "org.freedesktop.NetworkManager.UnknownConnection", "no such connection");
            };
            let c = st.conns.iter().find(|c| c.id == cid).cloned().unwrap();
            let dev = id_of(&dp, &format!("{}/Devices", NM)).or_else(|| st.devs.iter().find(|d| match &c.wired { Some(w) => *w == d.name, None => d.wifi }).map(|d| d.n));
            let Some(dev) = dev else { return bus.error(m, "org.freedesktop.NetworkManager.UnknownDevice", "no device for this connection") };
            if needs_psk(st, &c) {
                if !ask_secret(bus, st, dev, cid, false, false) { return bus.error(m, "org.freedesktop.NetworkManager.AgentManager.NoSecrets", "this network needs a passphrase"); }
            } else if !start_job(st, dev, cid, false, false) {
                return bus.error(m, "org.freedesktop.NetworkManager.Failed", "cannot start the connection");
            }
            refresh(st);
            publish(bus, st, cache);
            let act = st.acts.iter().find(|a| a.dev == dev && a.state != AC_DEACTIVATED).map(|a| p_act(a.id)).unwrap_or_else(|| String::from("/"));
            bus.reply(m, &[o(&act)]);
        }
        (I_NM, "AddAndActivateConnection") | (I_NM, "AddAndActivateConnection2") => {
            if !privileged(bus, m) { return denied(bus); }
            let settings = a.first().cloned().unwrap_or(Val::A("{sa{sv}}".into(), vec![]));
            let (dp, ap) = (arg_s(1), arg_s(2));
            let Some((ssid, psk, wired)) = parse_settings(&settings, st, Some(&ap)) else {
                return bus.error(m, "org.freedesktop.NetworkManager.Settings.Connection.InvalidSetting", "unsupported connection type");
            };
            let dev = id_of(&dp, &format!("{}/Devices", NM)).or_else(|| st.devs.iter().find(|d| d.wifi != wired).map(|d| d.n));
            let Some(dev) = dev else { return bus.error(m, "org.freedesktop.NetworkManager.UnknownDevice", "no device") };
            let (cid, new) = if wired {
                let name = st.devs.iter().find(|d| d.n == dev).map(|d| d.name.clone()).unwrap_or_default();
                (st.conns.iter().find(|c| c.wired.as_deref() == Some(name.as_str())).map_or(0, |c| c.id), false)
            } else {
                let uuid = settings.get("connection").and_then(|c| c.get("uuid")).and_then(|u| u.str()).map(String::from);
                add_conn(st, &ssid, psk, uuid.as_deref(), true)
            };
            let c = st.conns.iter().find(|c| c.id == cid).cloned();
            let ok = match &c {
                Some(c) if needs_psk(st, c) => ask_secret(bus, st, dev, cid, new, false),
                Some(_) => start_job(st, dev, cid, new, false),
                None => false,
            };
            if !ok { return bus.error(m, "org.freedesktop.NetworkManager.Failed", "cannot start the connection (a passphrase is needed)"); }
            refresh(st);
            publish(bus, st, cache);
            let act = st.acts.iter().find(|a| a.dev == dev && a.state != AC_DEACTIVATED).map(|a| p_act(a.id)).unwrap_or_else(|| String::from("/"));
            if m.member == "AddAndActivateConnection2" { bus.reply(m, &[o(&p_conn(cid)), o(&act), asv(vec![])]); } else { bus.reply(m, &[o(&p_conn(cid)), o(&act)]); }
        }
        (I_NM, "DeactivateConnection") => {
            if !privileged(bus, m) { return denied(bus); }
            match id_of(&arg_s(0), &format!("{}/ActiveConnection", NM)).and_then(|i| st.acts.iter().find(|a| a.id == i)).map(|a| a.dev) {
                Some(dev) => { disconnect(st, dev); bus.reply(m, &[]); }
                None => bus.error(m, "org.freedesktop.NetworkManager.ConnectionNotActive", "the connection is not active"),
            }
        }
        (I_NM, n) if n.starts_with("Checkpoint") => bus.error(m, "org.freedesktop.NetworkManager.Failed", "checkpoints are not supported"),
        // ---- settings
        (I_SET, "ListConnections") => { let c: Vec<String> = st.conns.iter().map(|c| p_conn(c.id)).collect(); bus.reply(m, &[dbus::ao(&c)]); }
        (I_SET, "GetConnectionByUuid") => match st.conns.iter().find(|c| c.uuid == arg_s(0)) {
            Some(c) => bus.reply(m, &[o(&p_conn(c.id))]),
            None => bus.error(m, "org.freedesktop.NetworkManager.Settings.InvalidConnection", "no connection with that UUID"),
        },
        (I_SET, "AddConnection") | (I_SET, "AddConnectionUnsaved") | (I_SET, "AddConnection2") => {
            if !privileged(bus, m) { return denied(bus); }
            let settings = a.first().cloned().unwrap_or(Val::A("{sa{sv}}".into(), vec![]));
            match parse_settings(&settings, st, None) {
                Some((ssid, psk, false)) => {
                    let uuid = settings.get("connection").and_then(|c| c.get("uuid")).and_then(|u| u.str()).map(String::from);
                    let (cid, _) = add_conn(st, &ssid, psk, uuid.as_deref(), m.member != "AddConnectionUnsaved");
                    write_conf(st);
                    publish(bus, st, cache);
                    if m.member == "AddConnection2" { bus.reply(m, &[o(&p_conn(cid)), asv(vec![])]); } else { bus.reply(m, &[o(&p_conn(cid))]); }
                }
                _ => bus.error(m, "org.freedesktop.NetworkManager.Settings.Connection.InvalidSetting", "only Wi-Fi networks can be added"),
            }
        }
        (I_SET, "LoadConnections") => bus.reply(m, &[Val::B(true), as_(&[])]),
        (I_SET, "ReloadConnections") => { load_conf(st); bus.reply(m, &[Val::B(true)]); }
        (I_SET, "SaveHostname") => {
            if !privileged(bus, m) { return denied(bus); }
            let h = arg_s(0);
            let _ = fs::write("/etc/hostname", format!("{}\n", h).as_bytes());
            sys::sethostname(&h);
            bus.reply(m, &[]);
        }
        // ---- one connection
        (I_CONN, member) => {
            let Some(cid) = id_of(&path, SETTINGS).filter(|i| st.conns.iter().any(|c| c.id == *i)) else { return no_object(bus) };
            match member {
                "GetSettings" => { let c = st.conns.iter().find(|c| c.id == cid).cloned().unwrap(); bus.reply(m, &[conn_settings(st, &c, false)]); }
                "GetSecrets" => {
                    if !privileged(bus, m) { return denied(bus); }
                    let c = st.conns.iter().find(|c| c.id == cid).cloned().unwrap();
                    let full = conn_settings(st, &c, true);
                    let want = arg_s(0);
                    let only = Val::A("{sa{sv}}".into(), full.items().iter().filter(|e| matches!(e, Val::E(k, _) if k.str() == Some(want.as_str()))).cloned().collect());
                    bus.reply(m, &[only]);
                }
                "Update" | "UpdateUnsaved" | "Update2" => {
                    if !privileged(bus, m) { return denied(bus); }
                    let settings = a.first().cloned().unwrap_or(Val::A("{sa{sv}}".into(), vec![]));
                    if let Some((ssid, psk, false)) = parse_settings(&settings, st, None) {
                        if let Some(c) = st.conns.iter_mut().find(|c| c.id == cid) {
                            c.ssid = ssid;
                            if let Some(p) = psk { c.psk = p; }
                            if member != "UpdateUnsaved" { c.saved = true; }
                        }
                        write_conf(st);
                    }
                    if member == "Update2" { bus.reply(m, &[asv(vec![])]); } else { bus.reply(m, &[]); }
                }
                "Delete" => {
                    if !privileged(bus, m) { return denied(bus); }
                    if st.conns.iter().find(|c| c.id == cid).map_or(false, |c| c.wired.is_some()) {
                        return bus.error(m, "org.freedesktop.NetworkManager.Settings.Connection.Failed", "the wired connection cannot be deleted");
                    }
                    let devs: Vec<u32> = st.acts.iter().filter(|a| a.conn == cid && a.state != AC_DEACTIVATED).map(|a| a.dev).collect();
                    for d in devs { disconnect(st, d); }
                    st.acts.retain(|a| a.conn != cid);
                    st.conns.retain(|c| c.id != cid);
                    write_conf(st);
                    bus.reply(m, &[]);
                }
                "ClearSecrets" => {
                    if !privileged(bus, m) { return denied(bus); }
                    if let Some(c) = st.conns.iter_mut().find(|c| c.id == cid) { c.psk.clear(); }
                    write_conf(st);
                    bus.reply(m, &[]);
                }
                "Save" => { if let Some(c) = st.conns.iter_mut().find(|c| c.id == cid) { c.saved = true; } write_conf(st); bus.reply(m, &[]); }
                _ => bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("{} is not implemented", member)),
            }
        }
        // ---- devices
        (I_DEV, member) | (I_WIFI, member) | (I_WIRED, member) => {
            let Some(dev) = id_of(&path, &format!("{}/Devices", NM)).filter(|i| st.devs.iter().any(|d| d.n == *i)) else { return no_object(bus) };
            match member {
                "Disconnect" => { if !privileged(bus, m) { return denied(bus); } disconnect(st, dev); bus.reply(m, &[]); }
                "GetAccessPoints" | "GetAllAccessPoints" => {
                    let aps: Vec<String> = st.devs.iter().find(|d| d.n == dev).map(|d| d.aps.iter().map(|a| p_ap(*a)).collect()).unwrap_or_default();
                    bus.reply(m, &[dbus::ao(&aps)]);
                }
                "RequestScan" => { scan(st, dev); bus.reply(m, &[]); }
                "Reapply" => bus.reply(m, &[]),
                "GetAppliedConnection" => {
                    let c = st.acts.iter().find(|a| a.dev == dev && a.state != AC_DEACTIVATED).and_then(|a| st.conns.iter().find(|c| c.id == a.conn)).cloned();
                    match c {
                        Some(c) => bus.reply(m, &[conn_settings(st, &c, false), Val::T(1)]),
                        None => bus.error(m, "org.freedesktop.NetworkManager.Device.NotActive", "the device is not active"),
                    }
                }
                "Delete" => bus.error(m, "org.freedesktop.NetworkManager.Device.NotSoftware", "hardware devices cannot be deleted"),
                _ => bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("{} is not implemented", member)),
            }
        }
        // ---- secret agents (Plasma's password dialogs)
        (I_AGENTS, "Register") | (I_AGENTS, "RegisterWithCapabilities") => {
            if !st.agents.contains(&m.sender) { st.agents.push(m.sender.clone()); }
            bus.reply(m, &[]);
        }
        (I_AGENTS, "Unregister") => { st.agents.retain(|x| *x != m.sender); bus.reply(m, &[]); }
        _ => {
            if objects(st).iter().any(|(p, _)| *p == path) {
                bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("{}.{} is not implemented", m.iface, m.member));
            } else { no_object(bus); }
        }
    }
}

/// The agent answered a GetSecrets request.
fn secret_reply(bus: &mut Bus, st: &mut St, m: &Msg) {
    let Some(ask) = st.ask.take() else { return };
    let psk = if m.kind == dbus::RETURN {
        m.args().first().and_then(|x| x.get("802-11-wireless-security")).and_then(|w| w.get("psk")).and_then(|p| p.str()).map(String::from)
    } else { None };
    match psk.filter(|p| p.len() >= 8) {
        Some(p) => {
            if let Some(c) = st.conns.iter_mut().find(|c| c.id == ask.conn) { c.psk = p; c.saved = true; }
            start_job(st, ask.dev, ask.conn, ask.new_profile, true);
        }
        None => {
            // cancelled: the attempt fails
            if let Some(d) = st.devs.iter_mut().find(|d| d.n == ask.dev) { d.reason = R_NO_SECRETS; d.hold = sys::clock_monotonic_ms() + 3000; }
            for a in st.acts.iter_mut().filter(|a| a.dev == ask.dev) { a.state = AC_DEACTIVATED; }
            if ask.new_profile { st.conns.retain(|c| c.id != ask.conn); write_conf(st); }
        }
    }
    let _ = bus;
}

fn main() -> i32 {
    if !fs::exists(dbus::SYSTEM_BUS) && !fs::exists("/usr/bin/dbus-daemon") { eprintln!("tnu-nmd: D-Bus is not installed"); return 0; }
    let mut bus = None;
    for _ in 0..150 {
        match Bus::connect(dbus::SYSTEM_BUS) { Ok(b) => { bus = Some(b); break; } Err(_) => sys::sleep_ms(200) }
    }
    let Some(mut bus) = bus else { eprintln!("tnu-nmd: cannot connect to the system bus"); return 1; };
    if !bus.own(I_NM) { eprintln!("tnu-nmd: cannot own org.freedesktop.NetworkManager (bus policy missing, or NetworkManager is running)"); return 1; }
    bus.add_match("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged'");
    let mut st = St { devs: Vec::new(), aps: Vec::new(), conns: Vec::new(), acts: Vec::new(), next_ap: 0, next_conn: 0, next_act: 0,
        job: None, ask: None, agents: Vec::new(), wifi_on: true, scan_until: 0 };
    refresh(&mut st);
    let wifis: Vec<u32> = st.devs.iter().filter(|d| d.wifi && d.up).map(|d| d.n).collect();
    for n in wifis { scan(&mut st, n); }
    st.wifi_on = st.devs.iter().filter(|d| d.wifi).all(|d| d.up) || !st.devs.iter().any(|d| d.wifi);
    let mut cache: Cache = BTreeMap::new();
    publish(&mut bus, &st, &mut cache);
    sys::klog(&format!("tnu-nmd: providing org.freedesktop.NetworkManager ({} devices)", st.devs.len()));
    let mut last = 0u64;
    let mut bg_scan = sys::clock_monotonic_ms() + 30_000;
    loop {
        let now = sys::clock_monotonic_ms();
        // faster updates while connecting or scanning
        let busy = st.job.is_some() || now < st.scan_until;
        let period = if busy { 500 } else { 2000 };
        let wait = (last + period).saturating_sub(now).min(period) as i32;
        match bus.recv(wait) {
            Err(()) => { eprintln!("tnu-nmd: the system bus went away"); return 1; }
            Ok(Some(m)) => {
                if m.kind == dbus::SIGNAL && m.member == "NameOwnerChanged" {
                    let a = m.args();
                    let (name, new) = (a.first().and_then(|x| x.str()).unwrap_or(""), a.get(2).and_then(|x| x.str()).unwrap_or(""));
                    if new.is_empty() { st.agents.retain(|x| x != name); }
                    continue;
                }
                if (m.kind == dbus::RETURN || m.kind == dbus::ERROR) && st.ask.as_ref().map_or(false, |a| a.serial == m.reply_to) {
                    secret_reply(&mut bus, &mut st, &m);
                } else if m.kind == dbus::CALL {
                    handle(&mut bus, &mut st, &mut cache, &m);
                } else { continue; }
                refresh(&mut st);
                publish(&mut bus, &st, &mut cache);
            }
            Ok(None) => {}
        }
        if sys::clock_monotonic_ms() >= last + period {
            last = sys::clock_monotonic_ms();
            if let Some(j) = &st.job {
                let mut status = 0;
                if sys::wait4(j.pid, &mut status, process::WNOHANG) == j.pid as i64 { job_done(&mut bus, &mut st, process::exit_code(status)); }
            }
            // not connected: look for networks every 30 s, as NetworkManager does
            if last >= bg_scan {
                bg_scan = last + 30_000;
                let idle: Vec<u32> = st.devs.iter().filter(|d| d.wifi && d.up && d.state == DEV_DISCONNECTED).map(|d| d.n).collect();
                if st.job.is_none() && st.ask.is_none() { for n in idle { scan(&mut st, n); } }
            }
            refresh(&mut st);
            publish(&mut bus, &st, &mut cache);
        }
    }
}
