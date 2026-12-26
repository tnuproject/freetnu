//! wifi — FreeTNU wireless connection manager.
//!
//!   wifi                         status of the wireless interface
//!   wifi scan                    list networks in range
//!   wifi connect <ssid> [pass]   join a network (asks for the passphrase if
//!                                needed), get an address with DHCP, save it
//!   wifi disconnect              leave the current network
//!   wifi saved | forget <ssid>   saved networks (/etc/wlan.conf, mode 0600)
//!   wifi auto [on|off]           join the best saved network (used at boot)
//!   wifi menu                    interactive picker
//!   wifi radio on|off            switch the radio
//!   wifi hw [vid:pid]            wireless hardware and its BSD driver
//!
//! Also installed as `wlanctl` (status|scan|join|leave|auto) for scripts.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{fs, net, process, sys, term};
tnu::entry!(main);

const CONF: &str = "/etc/wlan.conf";
const SIOCSWLANSCAN: u64 = 0x89F0;
const SIOCSWLANJOIN: u64 = 0x89F1;
const SIOCGWLAN: u64 = 0x89F2;
const SIOCSWLANLEAVE: u64 = 0x89F3;

struct Net { bssid: String, ch: u32, rssi: i32, sec: String, ssid: String }

struct Status { driver: String, state: String, ssid: String, bssid: String, channel: String, security: String, signal: String, scan: Vec<Net>, rx: String, refused: u32, /* why the card cannot do WPA3 */ wpa3: String }

fn main() -> i32 {
    let args = tnu::env::args();
    let prog = args.first().map(|s| s.rsplit('/').next().unwrap_or("").to_string()).unwrap_or_default();
    let mut a: Vec<String> = args.into_iter().skip(1).collect();
    let mut dev = String::new();
    if let Some(p) = a.iter().position(|x| x == "-i") {
        if p + 1 < a.len() { dev = a.remove(p + 1); }
        a.remove(p);
    }
    let quiet = if let Some(p) = a.iter().position(|x| x == "-q") { a.remove(p); true } else { false };
    if dev.is_empty() { dev = default_if().unwrap_or_default(); }
    let cmd = a.first().cloned().unwrap_or_else(|| String::from("status"));
    let rest: Vec<String> = a.iter().skip(1).cloned().collect();
    let legacy = prog == "wlanctl";
    let need_if = !matches!(cmd.as_str(), "hw" | "hardware" | "help" | "-h" | "--help" | "saved" | "list" | "forget");
    if need_if && dev.is_empty() {
        eprintln!("wifi: no wireless interface.");
        eprintln!("      Run 'wifi hw' to see whether your adapter is recognized and which BSD driver it needs.");
        return 1;
    }
    match cmd.as_str() {
        "status" => status(&dev),
        "scan" if rest.first().map(|s| s.as_str()) == Some("--raw") => scan_raw(&dev),
        "scan" => scan(&dev, legacy),
        "connect" | "join" => {
            let w: Vec<&String> = rest.iter().filter(|x| *x != "--no-save").collect();
            let save = !rest.iter().any(|x| x == "--no-save");
            match (w.first().copied(), w.get(1).copied()) {
                // for other programs: the command line of a process is no place for a secret
                (Some(ssid), Some(o)) if o == "--stdin" => { let pass = tnu::io::read_line_stdin().unwrap_or_default(); connect(&dev, ssid, Some(pass.as_str()), save, !legacy) }
                (Some(ssid), pass) => connect(&dev, ssid, pass.map(|s| s.as_str()), save, !legacy),
                (None, _) => { eprintln!("usage: wifi connect <ssid> [passphrase | --stdin] [--no-save]"); 2 }
            }
        },
        "disconnect" | "leave" | "down" => { let r = net::text_ioctl(SIOCSWLANLEAVE, &dev, &[]); drop_addr(&dev); report(r.map(|_| ()), "disconnected") }
        "saved" | "list" => saved(),
        "forget" => match rest.first() { Some(s) => forget(s), None => { eprintln!("usage: wifi forget <ssid>"); 2 } },
        "auto" => match rest.first().map(|s| s.as_str()) {
            Some("on") | Some("off") => set_auto(rest[0] == "on"),
            _ => auto(&dev, quiet),
        },
        "menu" => menu(&dev),
        "radio" => radio(&dev, rest.first().map(|s| s.as_str())),
        "hw" | "hardware" => hw(rest.first().map(|s| s.as_str())),
        "help" | "-h" | "--help" => { help(); 0 }
        _ => { help(); 2 }
    }
}

fn help() {
    println!("usage: wifi [-i dev] <command>");
    println!("  status                      current connection (default)");
    println!("  scan                        networks in range");
    println!("  connect <ssid> [pass]       join (asks for the passphrase if needed), DHCP, save");
    println!("  disconnect                  leave the network");
    println!("  saved | forget <ssid>       saved networks");
    println!("  auto [on|off]               join the best saved network / enable at boot");
    println!("  menu                        interactive picker");
    println!("  radio on|off                switch the radio");
    println!("  hw [vendor:device]          wireless hardware and the BSD driver for it");
}

fn default_if() -> Option<String> {
    let ifs = net::interfaces();
    ifs.iter().find(|n| n.starts_with("wlan")).cloned()
        .or_else(|| ifs.into_iter().find(|n| net::text_ioctl(SIOCGWLAN, n, &[]).map(|t| t.contains("state:")).unwrap_or(false)))
}

fn report(r: Result<(), i64>, ok: &str) -> i32 {
    match r {
        Ok(()) => { println!("{}", ok); 0 }
        Err(e) => { eprintln!("wifi: {}{}", sys::strerror(e), if e == -1 { " (run as root: sudo wifi ...)" } else { "" }); 1 }
    }
}

fn get(dev: &str) -> Result<Status, i64> {
    // the whole status (with every scanned network) is in /proc/net/wlan; the
    // ioctl reply is cut at 240 bytes and stays as the fallback
    let t = match fs::read_to_string("/proc/net/wlan").ok().and_then(|all| {
        let head = format!("interface: {}\n", dev);
        let start = all.find(&head)? + head.len();
        let rest = &all[start..];
        Some(rest[..rest.find("\ninterface: ").map_or(rest.len(), |e| e + 1)].to_string())
    }) {
        Some(t) => { net::text_ioctl(SIOCGWLAN, dev, b"scan")?; t } // the ioctl still reports a missing device
        None => net::text_ioctl(SIOCGWLAN, dev, b"scan")?,
    };
    let mut s = Status { rx: String::new(), driver: String::new(), state: String::new(), ssid: String::new(), bssid: String::new(), channel: String::new(), security: String::new(), signal: String::new(), scan: Vec::new(), refused: 0, wpa3: String::new() };
    let mut in_scan = false;
    for l in t.lines() {
        if in_scan {
            // "  02:7e:57:a0:00:06  ch   6   -48 dBm  WPA2       FreeTNU-WPA2"
            let w: Vec<&str> = l.split_whitespace().collect();
            if w.len() >= 6 && w[1] == "ch" {
                let pos = l.find(w[5]).map(|p| p + w[5].len()).unwrap_or(l.len());
                let name = l[pos..].trim().to_string();
                s.scan.push(Net { bssid: w[0].into(), ch: w[2].parse().unwrap_or(0), rssi: w[3].parse().unwrap_or(-100), sec: w[5].into(), ssid: name });
            }
            continue;
        }
        if l.starts_with("scan results") { in_scan = true; continue; }
        if let Some((k, v)) = l.split_once(": ") {
            let v = v.trim().to_string();
            match k { "driver" => s.driver = v, "state" => s.state = v, "ssid" => s.ssid = v, "bssid" => s.bssid = v, "channel" => s.channel = v, "security" => s.security = v, "signal" => s.signal = v, "rx" => s.rx = v, "refused" => s.refused = v.parse().unwrap_or(0), "wpa3" => s.wpa3 = v, _ => {} }
        }
    }
    s.scan.sort_by(|a, b| b.rssi.cmp(&a.rssi));
    Ok(s)
}

fn bars(rssi: i32) -> &'static str {
    if rssi >= -55 { "▂▄▆█" } else if rssi >= -67 { "▂▄▆_" } else if rssi >= -75 { "▂▄__" } else { "▂___" }
}

fn connected(s: &Status) -> bool { s.state.eq_ignore_ascii_case("run") }

fn status(dev: &str) -> i32 {
    wait_ready(dev);
    let s = match get(dev) { Ok(s) => s, Err(e) => { eprintln!("wifi: {}: {}", dev, sys::strerror(e)); return 1; } };
    let up = net::ifinfo(dev).map(|i| i.flags & 1 != 0).unwrap_or(false);
    println!("\x1b[1m{}\x1b[0m  radio {}", dev, if up { "on" } else { "\x1b[33moff\x1b[0m" });
    if !s.driver.is_empty() { println!("  driver {}", s.driver); }
    if driver_hint(&s) { return 0; }
    if connected(&s) {
        let rssi: i32 = s.signal.split_whitespace().next().and_then(|x| x.parse().ok()).unwrap_or(-100);
        println!("  \x1b[32mconnected\x1b[0m to \x1b[1m{}\x1b[0m  {} {}", s.ssid, bars(rssi), s.signal);
        println!("  bssid {}  channel {}  security {}", s.bssid, s.channel, s.security);
        if !s.rx.is_empty() { println!("  rx {}", s.rx); }
        if let Some(i) = net::ifinfo(dev) {
            match i.addr.filter(|a| *a != [0; 4]) {
                Some(a) => println!("  inet {}.{}.{}.{}  netmask {}.{}.{}.{}", a[0], a[1], a[2], a[3], i.mask[0], i.mask[1], i.mask[2], i.mask[3]),
                None => println!("  no IPv4 address yet (run: dhclient {})", dev),
            }
        }
    } else {
        let st = match s.state.to_ascii_lowercase().as_str() { "scan" => "searching", "auth" => "authenticating", "assoc" => "associating", "handshake" => "handshake", _ => "not connected" };
        println!("  {}{}", st, if s.ssid.is_empty() { String::new() } else { format!(" ({})", s.ssid) });
        println!("  'wifi scan' lists networks, 'wifi connect <ssid>' joins one");
    }
    0
}

fn fw_present() -> bool { fs::read_dir("/lib/firmware/iwx").map_or(false, |d| !d.is_empty()) }

/// The adapter is loading its firmware (right after boot): wait for it
/// instead of reporting it as missing.
fn wait_ready(dev: &str) {
    let mut waited = 0;
    while waited < 15_000 {
        let Ok(s) = get(dev) else { return };
        if !(s.driver.contains(", starting") || (s.driver.contains("waiting for iwx-firmware") && fw_present())) { return; }
        sys::sleep_ms(500);
        waited += 500;
    }
}

/// Explains why a radio cannot work yet (missing firmware, driver stopped).
fn driver_hint(s: &Status) -> bool {
    if s.driver.contains("waiting for iwx-firmware") && fw_present() {
        // the firmware is installed: the adapter has not managed to start it
        println!("  \x1b[33mthe Intel adapter has not started yet\x1b[0m (details: dmesg | grep -i iwx)");
        return true;
    }
    if s.driver.contains("waiting for iwx-firmware") {
        println!("  \x1b[33mthe Intel firmware is not installed:\x1b[0m connect a network cable, then run");
        println!("    sudo tpkg install iwx-firmware");
        println!("  the adapter starts by itself a few seconds later");
        return true;
    }
    if s.driver.contains("firmware is not installed") {
        println!("  \x1b[33mthe adapter's firmware is not installed:\x1b[0m connect a network cable, then run");
        println!("    sudo tpkg install wifi-firmware iwx-firmware bsd-firmware");
        println!("  and restart the computer");
        return true;
    }
    if s.driver.contains(", stopped: ") {
        println!("  \x1b[33mthe adapter is stopped\x1b[0m; it is retried automatically (details: dmesg | grep -i firmware)");
        return true;
    }
    false
}

fn do_scan(dev: &str) -> Result<Status, i64> { scan_until(dev, |_| false) }

/// Scan until it is over, or until `enough` was seen.
fn scan_until(dev: &str, enough: impl Fn(&Status) -> bool) -> Result<Status, i64> {
    net::text_ioctl(SIOCSWLANSCAN, dev, &[])?;
    // softmac radios hop 2.4 + 5 GHz in ~2.5 s; firmware scans (iwx) with
    // passive 5 GHz channels can take longer: wait until the scan is over
    sys::sleep_ms(2600);
    let mut s = get(dev)?;
    let mut waited = 2600;
    while s.state.eq_ignore_ascii_case("scan") && s.ssid.is_empty() && waited < 10_000 && !enough(&s) {
        sys::sleep_ms(400);
        waited += 400;
        s = get(dev)?;
    }
    Ok(s)
}

/// A scan request failed: ENETDOWN means the radio is not ready yet
/// (firmware missing or stopped), so explain why instead of waiting.
fn scan_error(dev: &str, e: i64) {
    if e == -100 || e == 100 {
        match get(dev) {
            Ok(st) if driver_hint(&st) => {}
            _ => eprintln!("wifi: {} is not ready yet (details: dmesg | grep -i wlan)", dev),
        }
    } else { eprintln!("wifi: {}", sys::strerror(e)); }
}

fn scan(dev: &str, legacy: bool) -> i32 {
    if !legacy { println!("Scanning on {}...", dev); }
    wait_ready(dev);
    let s = match do_scan(dev) { Ok(s) => s, Err(e) => { scan_error(dev, e); return 1; } };
    if s.scan.is_empty() {
        if !driver_hint(&s) { println!("No networks found."); }
        return 0;
    }
    let known = saved_networks();
    println!("  {:<32} {:>4}  {:<6} {:>4}  {:<5} {}", "SSID", "SIG", "", "CH", "SEC", "");
    for n in &s.scan {
        let mut tags = Vec::new();
        if connected(&s) && n.bssid == s.bssid { tags.push("\x1b[32mconnected\x1b[0m"); }
        if known.iter().any(|(k, _)| *k == n.ssid) { tags.push("saved"); }
        let name = if n.ssid.is_empty() { String::from("(hidden)") } else { n.ssid.clone() };
        println!("  {:<32} {:>4}  {} {:>4}  {:<5} {}", name, n.rssi, bars(n.rssi), n.ch, n.sec, tags.join(" "));
    }
    0
}

/// `wifi scan --raw`: one network per line, "SSID<TAB>RSSI<TAB>SECURITY"
/// (for sysinstall and scripts).
fn scan_raw(dev: &str) -> i32 {
    wait_ready(dev);
    match do_scan(dev) {
        Ok(s) => { for n in &s.scan { if !n.ssid.is_empty() { println!("{}\t{}\t{}", n.ssid, n.rssi, n.sec); } } 0 }
        Err(_) => 1,
    }
}

fn read_secret(prompt: &str) -> Option<String> {
    print!("{}", prompt);
    tnu::io::flush();
    let old = term::get_mode();
    term::set_mode(term::MODE_CANON | term::MODE_ISIG);
    let r = tnu::io::read_line_stdin();
    term::set_mode(old);
    println!();
    r.map(|s| s.trim_end_matches(['\n', '\r']).to_string())
}

/// One wifi command at a time per adapter: at boot 'wifi auto' (saved
/// network) may still be scanning or joining when the user runs 'wifi connect';
/// both joining at once, the loser's 'leave' dropped the winner's link in the
/// middle of DHCP.
struct Lock(String);
impl Drop for Lock { fn drop(&mut self) { sys::unlink(&self.0); } }
fn lock(dev: &str) -> Lock {
    let path = format!("/run/wifi-{}.lock", dev);
    let mut told = false;
    for _ in 0..400 {
        let fd = sys::open(&path, sys::O_CREAT | sys::O_EXCL | 1, 0o644);
        if fd >= 0 {
            let _ = sys::write(fd as i32, format!("{}\n", sys::getpid()).as_bytes());
            sys::close(fd as i32);
            return Lock(path);
        }
        let owner = fs::read_to_string(&path).ok().and_then(|t| t.trim().parse::<i32>().ok()).unwrap_or(0);
        let alive = owner > 0 && owner != sys::getpid() && fs::read_to_string(&format!("/proc/{}/cmdline", owner)).map_or(false, |c| c.contains("wifi"));
        if !alive { sys::unlink(&path); continue; }
        if !told { println!("Waiting for another wifi command (pid {}) to finish...", owner); told = true; }
        sys::sleep_ms(300);
    }
    Lock(path) // 2 minutes: take it over
}

fn connect(dev: &str, ssid: &str, pass: Option<&str>, save: bool, dhcp: bool) -> i32 {
    let _l = lock(dev);
    connect_locked(dev, ssid, pass, save, dhcp)
}

fn connect_locked(dev: &str, ssid: &str, pass: Option<&str>, save: bool, dhcp: bool) -> i32 {
    wait_ready(dev); // first use: the adapter is still loading its firmware
    // already there (e.g. joined at boot by 'wifi auto' while we waited): keep the link
    if let Ok(s) = get(dev) {
        if connected(&s) && s.ssid == ssid && pass.is_none() {
            println!("\x1b[32mConnected\x1b[0m to '{}'.", ssid);
            let has_addr = net::ifinfo(dev).and_then(|i| i.addr).map_or(false, |a| a != [0; 4]);
            if dhcp && !has_addr {
                if process::run(&["/sbin/dhclient", "-b", dev]) != 0 { eprintln!("wifi: DHCP failed; configure an address with: ifconfig {} <addr>/<prefix>", dev); return 1; }
            }
            return 0;
        }
    }
    let mut pass = pass.map(String::from).or_else(|| saved_networks().into_iter().find(|(k, _)| k == ssid).map(|(_, p)| p).filter(|p| !p.is_empty()));
    if pass.is_none() {
        // ask only if the network is protected (or unknown: scan first)
        let s = get(dev).ok().filter(|s| s.scan.iter().any(|n| n.ssid == ssid)).or_else(|| do_scan(dev).ok());
        let sec = s.as_ref().and_then(|s| s.scan.iter().find(|n| n.ssid == ssid).map(|n| n.sec.clone()));
        match sec.as_deref() {
            None => { eprintln!("wifi: '{}' is not in range (try 'wifi scan')", ssid); return 1; }
            Some("open") => {}
            Some("WEP") => { eprintln!("wifi: '{}' uses WEP, which is insecure and not supported", ssid); return 1; }
            Some(_) => {
                pass = if tnu::io::is_tty(0) {
                    read_secret(&format!("Passphrase for '{}': ", ssid))
                } else {
                    // scripts: `printf 'secret\n' | wifi connect <ssid>`
                    tnu::io::read_line_stdin().map(|s| s.trim_end_matches(['\n', '\r']).to_string()).filter(|s| !s.is_empty())
                };
                if pass.is_none() { eprintln!("wifi: '{}' needs a passphrase", ssid); return 1; }
            }
        }
    }
    let pass = pass.unwrap_or_default();
    if let Ok(s) = get(dev) {
        let mut l = s.scan.iter().filter(|n| n.ssid == ssid).peekable();
        if !s.wpa3.is_empty() && l.peek().is_some() && l.all(|n| n.sec == "WPA3") {
            eprintln!("wifi: '{}' only takes WPA3, which the driver of this card cannot do yet (a network set to WPA2/WPA3 works)", ssid);
            return 1;
        }
    }
    if !pass.is_empty() && (pass.len() < 8 || pass.len() > 64) { eprintln!("wifi: a passphrase is 8-63 characters (or 64 hex digits)"); return 1; }
    let mut d = Vec::new();
    d.extend_from_slice(ssid.as_bytes()); d.push(0); d.extend_from_slice(pass.as_bytes()); d.push(0);
    drop_addr(dev); // the old network's lease is not valid on the new one
    if let Err(e) = net::text_ioctl(SIOCSWLANJOIN, dev, &d) { return report(Err(e), ""); }
    print!("Connecting to '{}'", ssid);
    tnu::io::flush();
    let mut ok = false;
    let mut last = String::new();
    let (mut shaking, mut broke, mut now_in) = (0, 0, String::new());
    // a full scan of both bands, authentication, association and the
    // handshake take well over 16 s on some adapters
    for _ in 0..90 {
        sys::sleep_ms(400);
        print!("."); tnu::io::flush();
        if let Ok(s) = get(dev) {
            if connected(&s) { ok = true; break; }
            // the kernel has it from the network itself (once SAE has compared it, or twice without)
            if s.refused >= 2 { last = String::from("refused"); break; }
            let st = s.state.to_ascii_lowercase();
            // remember the furthest step: after a few timeouts the state falls back to scan
            let rank = |x: &str| match x { "auth" => 1, "assoc" => 2, "handshake" => 3, _ => 0 };
            // a handshake takes well under a second: one that does not end, or
            // that broke off twice, will not come to an end with this passphrase
            if st == "handshake" { shaking += 1; } else if now_in == "handshake" { broke += 1; }
            now_in = st.clone();
            if rank(&st) >= rank(&last) { last = st; }
            if shaking >= 22 || broke >= 2 { last = String::from("handshake"); break; }
        }
    }
    println!();
    if !ok {
        let why = match last.as_str() {
            "scan" => "network not found: out of range, or on a channel this adapter does not scan",
            "refused" => "wrong passphrase",
            "handshake" => "the handshake failed: wrong passphrase?",
            "auth" => "the access point did not answer the authentication",
            "assoc" => "the access point did not answer the association",
            _ => if pass.is_empty() { "no answer from the access point" } else { "wrong passphrase or no answer" },
        };
        eprintln!("wifi: could not connect to '{}' ({})", ssid, why);
        let _ = net::text_ioctl(SIOCSWLANLEAVE, dev, &[]);
        return 1;
    }
    println!("\x1b[32mConnected\x1b[0m to '{}'.", ssid);
    if save { save_network(ssid, &pass); }
    if dhcp {
        let r = process::run(&["/sbin/dhclient", "-b", dev]);
        if r != 0 { eprintln!("wifi: DHCP failed; configure an address with: ifconfig {} <addr>/<prefix>", dev); return 1; }
    }
    0
}

fn drop_addr(dev: &str) {
    if let Some(a) = net::ifinfo(dev).and_then(|i| i.addr).filter(|a| *a != [0; 4]) { let _ = net::del_addr(dev, a); }
}

// ---------------------------------------------------------------- saved networks

/// /etc/wlan.conf: `network<TAB>ssid<TAB>passphrase` (the old `network ssid pass` form is read too)
fn saved_networks() -> Vec<(String, String)> {
    let mut v = Vec::new();
    for l in fs::read_to_string(CONF).unwrap_or_default().lines() {
        if let Some(r) = l.strip_prefix("network\t") {
            let (s, p) = r.split_once('\t').unwrap_or((r, ""));
            v.push((s.to_string(), p.to_string()));
        } else if let Some(r) = l.strip_prefix("network ") {
            let (s, p) = r.split_once(' ').unwrap_or((r, ""));
            v.push((s.to_string(), p.to_string()));
        }
    }
    v
}

fn write_conf(nets: &[(String, String)], auto: bool) {
    let mut s = String::from("# FreeTNU saved wireless networks (managed by 'wifi'). Format: network<TAB>ssid<TAB>passphrase\n");
    if !auto { s.push_str("autoconnect off\n"); }
    for (k, p) in nets { s.push_str(&format!("network\t{}\t{}\n", k, p)); }
    if fs::write_mode(CONF, s.as_bytes(), 0o600).is_err() { eprintln!("wifi: cannot write {} (run as root to save networks)", CONF); }
}

fn auto_enabled() -> bool { !fs::read_to_string(CONF).unwrap_or_default().lines().any(|l| l.trim() == "autoconnect off") }

fn save_network(ssid: &str, pass: &str) {
    let mut n: Vec<(String, String)> = saved_networks().into_iter().filter(|(k, _)| k != ssid).collect();
    n.insert(0, (ssid.to_string(), pass.to_string()));
    write_conf(&n, auto_enabled());
}

fn saved() -> i32 {
    let n = saved_networks();
    if n.is_empty() { println!("No saved networks."); return 0; }
    println!("Saved networks (autoconnect {}):", if auto_enabled() { "on" } else { "off" });
    for (k, p) in n { println!("  {:<32} {}", k, if p.is_empty() { "open" } else { "passphrase" }); }
    0
}

fn forget(ssid: &str) -> i32 {
    let n = saved_networks();
    if !n.iter().any(|(k, _)| k == ssid) { eprintln!("wifi: '{}' is not saved", ssid); return 1; }
    let n: Vec<(String, String)> = n.into_iter().filter(|(k, _)| k != ssid).collect();
    write_conf(&n, auto_enabled());
    println!("Forgot '{}'.", ssid);
    0
}

fn set_auto(on: bool) -> i32 {
    write_conf(&saved_networks(), on);
    println!("Autoconnect at boot {}.", if on { "enabled" } else { "disabled" });
    0
}

fn auto(dev: &str, quiet: bool) -> i32 {
    if !auto_enabled() { return 0; }
    let known = saved_networks();
    if known.is_empty() { if !quiet { println!("wifi: no saved networks"); } return 1; }
    let _l = lock(dev);
    if get(dev).map(|s| connected(&s)).unwrap_or(false) { return 0; } // the user got there first
    wait_ready(dev);
    net::set_flags(dev, 1, 0);
    // at boot the first scan can come back empty (radio still settling, a
    // missed probe response): try a few times before falling back
    let mut seen: Vec<(String, String)> = Vec::new();
    for attempt in 1..=3 {
        // the network used last is worth a moment more than any other
        let begun = sys::clock_monotonic_ms();
        let there = |s: &Status, k: &str| s.scan.iter().any(|n| n.ssid == k);
        match scan_until(dev, |s| there(s, &known[0].0) || sys::clock_monotonic_ms() > begun + 3000 && known.iter().any(|(k, _)| there(s, k))) {
            Ok(s) => {
                seen.extend(known.iter().filter(|(k, _)| there(&s, k)).cloned());
                if !seen.is_empty() { break; }
                log(&format!("auto: scan {} found {} networks, none saved", attempt, s.scan.len()));
            }
            Err(e) => log(&format!("auto: scan {} failed: {}", attempt, sys::strerror(e))),
        }
        sys::sleep_ms(2000);
    }
    // visible saved networks first, the last used one before the others (the
    // order of the file), then the rest (hidden SSIDs or a scan that missed
    // them): the join probes for the SSID itself
    for (k, _) in &known { if !seen.iter().any(|(s, _)| s == k) { seen.push((k.clone(), String::new())); } }
    for (k, _) in seen.iter().take(3) {
        let p = known.iter().find(|(n, _)| n == k).map(|(_, p)| p.clone()).unwrap_or_default();
        if !quiet { println!("Joining saved network '{}'", k); }
        // (an address too: -q is only about what is printed)
        let r = connect_locked(dev, k, Some(&p), false, true);
        log(&format!("auto: join '{}' -> {}", k, if r == 0 { "connected" } else { "failed" }));
        if r == 0 { return 0; }
    }
    if !quiet { println!("wifi: no saved network in range"); }
    1
}

/// Autoconnect runs at boot with -q: keep a trace for 'cat /var/log/wifi.log'.
fn log(msg: &str) {
    let line = format!("[{}] {}\n", sys::clock_monotonic_ms() / 1000, msg);
    let fd = sys::open("/var/log/wifi.log", sys::O_CREAT | 1 | 0o2000, 0o644); // O_WRONLY | O_APPEND
    if fd >= 0 { let _ = sys::write(fd as i32, line.as_bytes()); sys::close(fd as i32); }
}

fn menu(dev: &str) -> i32 {
    loop {
        println!("\x1b[1mFreeTNU WiFi\x1b[0m — {}", dev);
        let s = match do_scan(dev) { Ok(s) => s, Err(e) => { scan_error(dev, e); return 1; } };
        if connected(&s) { println!("  connected to \x1b[32m{}\x1b[0m", s.ssid); }
        for (i, n) in s.scan.iter().enumerate() {
            println!("  {:>2}) {:<32} {} {:<5}", i + 1, if n.ssid.is_empty() { "(hidden)" } else { &n.ssid }, bars(n.rssi), n.sec);
        }
        print!("Number to connect, h = hidden network, d = disconnect, r = rescan, q = quit: ");
        tnu::io::flush();
        let Some(l) = tnu::io::read_line_stdin() else { return 0 };
        let l = l.trim();
        match l {
            "q" | "" => return 0,
            "r" => continue,
            "d" => { let _ = net::text_ioctl(SIOCSWLANLEAVE, dev, &[]); println!("Disconnected."); }
            "h" => {
                print!("SSID: "); tnu::io::flush();
                let Some(ssid) = tnu::io::read_line_stdin() else { return 0 };
                let p = read_secret("Passphrase (empty for an open network): ").unwrap_or_default();
                return connect(dev, ssid.trim(), Some(&p), true, true);
            }
            n => match n.parse::<usize>().ok().and_then(|k| s.scan.get(k.wrapping_sub(1))) {
                Some(net) => { let ssid = net.ssid.clone(); return connect(dev, &ssid, None, true, true); }
                None => println!("?"),
            },
        }
    }
}

fn radio(dev: &str, what: Option<&str>) -> i32 {
    match what {
        Some("on") => { let r = net::set_flags(dev, 1, 0); report(if r < 0 { Err(r) } else { Ok(()) }, "radio on") }
        Some("off") => {
            let _ = net::text_ioctl(SIOCSWLANLEAVE, dev, &[]);
            let r = net::set_flags(dev, 0, 1);
            report(if r < 0 { Err(r) } else { Ok(()) }, "radio off")
        }
        _ => { eprintln!("usage: wifi radio on|off"); 2 }
    }
}

// ---------------------------------------------------------------- hardware

fn hw(lookup: Option<&str>) -> i32 {
    let db = fs::read_to_string("/usr/share/misc/wlandevs").unwrap_or_default();
    if let Some(id) = lookup {
        let id = id.to_ascii_lowercase();
        let hits: Vec<&str> = db.lines().filter(|l| !l.starts_with('#') && l.split('\t').nth(1) == Some(id.as_str())).collect();
        if hits.is_empty() { println!("{}: not supported by any FreeBSD/OpenBSD/NetBSD driver", id); return 1; }
        for h in hits { let f: Vec<&str> = h.split('\t').collect(); println!("{} {}  driver {} ({})  {}", f[0], f[1], f[2], f[3], f.get(4).unwrap_or(&"")); }
        return 0;
    }
    let total = db.lines().filter(|l| !l.starts_with('#')).count();
    let found = fs::read_to_string("/proc/wlandevs").unwrap_or_default();
    let mut any = false;
    for l in found.lines().filter(|l| !l.starts_with('#')) {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 8 { continue; }
        any = true;
        println!("\x1b[1m{}\x1b[0m", f[7]);
        println!("  {} {} at {}", f[0], f[1], f[2]);
        println!("  BSD driver: {} ({})   firmware: {}", f[3], f[4], f[6]);
        println!("  status: {}", if f[5] == "native" { "\x1b[32msupported natively\x1b[0m" } else { "\x1b[33mrecognized; native driver port pending\x1b[0m (use a supported USB adapter or the wlansim test radio meanwhile)" });
    }
    for i in net::interfaces() {
        if net::text_ioctl(SIOCGWLAN, &i, &[]).map(|t| t.contains("state:")).unwrap_or(false) { any = true; println!("\x1b[1m{}\x1b[0m: active wireless interface", i); }
    }
    if !any { println!("No wireless hardware detected."); }
    println!("\nDevice database: {} PCI/USB IDs from the FreeBSD, OpenBSD and NetBSD drivers (wifi hw <vendor:device> to look one up).", total);
    0
}
