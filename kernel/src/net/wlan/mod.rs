//! IEEE 802.11 framework, modelled on FreeBSD's net80211: a per-interface
//! "vap" with the station state machine (SCAN → AUTH → ASSOC → RUN),
//! active scanning, open-system authentication, association with an RSN
//! IE, an in-kernel WPA2-PSK supplicant (4-way and group-key handshakes)
//! and CCMP encryption done in software. Drivers are "softmac": they move
//! raw 802.11 frames and tune channels; everything else lives here.
//! Ethernet frames from the stack are converted to 802.11 data frames
//! (LLC/SNAP) on output and back on input, so the rest of the network
//! stack sees an Ethernet-like interface (IFT_IEEE80211 in BSD).
pub mod crypto;

use super::iface::Ifnet;
use super::NetState;
use alloc::string::String;
use alloc::vec::Vec;

/// What a softmac 802.11 driver provides (besides NetDriver::receive which
/// returns raw 802.11 frames).
pub trait WlanDriver {
    fn tx80211(&mut self, frame: &[u8]) -> bool;
    fn set_channel(&mut self, ch: u8) -> bool;
    fn channels(&self) -> Vec<u8> { (1..=13).chain([36, 40, 44, 48, 149, 153, 157, 161]).collect() }
    fn last_rssi(&self) -> i8 { -60 }
    /// Channel the last received frame arrived on (0 = unknown).
    fn last_channel(&self) -> u8 { 0 }
    /// Firmware-driven scan (FullMAC-style radios such as iwx). `None`
    /// means the driver is softmac and the stack hops channels itself;
    /// `Some(started)` otherwise. Results arrive as beacons/probe responses.
    fn hw_scan(&mut self, _ssid: &str) -> Option<bool> { None }
    fn scanning(&self) -> bool { false }
    /// Prepare the radio for authenticating with `bssid` (channel, contexts).
    fn join_bss(&mut self, _bssid: &[u8; 6], _channel: u8, _beacon_int: u16) -> bool { true }
    /// Association succeeded with association id `aid`.
    fn assoc_done(&mut self, _aid: u16) {}
    /// The station left the BSS (deauth, timeout, disconnect).
    fn leave_bss(&mut self) {}
    /// True once after the radio was reset (firmware crash, rfkill): the
    /// association is gone and the stack must reconnect.
    fn lost(&mut self) -> bool { false }
    /// False while the radio cannot scan (firmware missing or stopped).
    fn ready(&self) -> bool { true }
}

/// An interface whose driver does the 802.11 work itself, handshake and
/// encryption included (OpenBSD's net80211: drivers/net/bsd.rs). `Vap` then
/// only mirrors what it reports.
pub trait Station {
    fn state(&self) -> (State, Option<Bss>);
    /// Networks in range.
    fn nodes(&self) -> Vec<Bss>;
    fn join(&mut self, ssid: &str, psk: Option<&[u8; 32]>);
    fn leave(&mut self);
    /// Counters that are not zero, for `wifi status`.
    fn counters(&self) -> String;
    /// Start a scan: 0 or a negative error number.
    fn scan(&mut self) -> i64;
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { Init, Scan, Auth, Assoc, Handshake, Run }

impl Bss {
    fn security(&self) -> &'static str { if self.rsn { "WPA2" } else if !self.other.is_empty() { self.other } else if self.privacy { "WEP" } else { "open" } }
}

#[derive(Clone)]
pub struct Bss { pub bssid: [u8; 6], pub ssid: String, pub channel: u8, pub rssi: i8, pub rsn: bool, /* "WPA", "WPA3": protected in a way that cannot be joined */ pub other: &'static str, pub privacy: bool, pub seen: u64, pub beacon_int: u16 }

pub struct Vap {
    pub state: State,
    pub ssid: String,
    pub psk: Option<[u8; 32]>,
    pub bss: Option<Bss>,
    pub scan: Vec<Bss>,
    pub scan_ch: usize,
    pub scan_next: u64,
    pub timeout: u64,
    pub tries: u32,
    pub seq: u16,
    pub aid: u16,
    pub anonce: [u8; 32],
    pub snonce: [u8; 32],
    /// the SNonce before the last one: message 3 may answer an earlier message 2
    pub prev_snonce: [u8; 32],
    pub ptk: Option<[u8; 48]>,
    pub gtk: Option<(u8, [u8; 16])>,
    pub pn: u64,
    pub replay: u64,
    /// receive replay counters, one per TID (802.11 9.4.2.4) plus one for
    /// non-QoS frames, and one for group-addressed frames
    pub rx_pn: [u64; 17],
    pub rx_gpn: u64,
    pub rx: RxStats,
    pub rssi: i8,
    pub want_scan: bool,
    /// of a `Station`, as text
    pub counters: String,
}

/// Why received data frames were kept or dropped (shown by `wifi status`).
#[derive(Default, Clone, Copy)]
pub struct RxStats { pub data: u64, pub ok: u64, pub no_key: u64, pub keyid: u64, pub decrypt: u64, pub replay: u64, pub clear: u64, pub llc: u64, pub amsdu: u64 }

impl Vap {
    pub fn new() -> Vap {
        Vap { state: State::Init, ssid: String::new(), psk: None, bss: None, scan: Vec::new(), scan_ch: 0, scan_next: 0, timeout: 0, tries: 0,
            seq: 0, aid: 0, anonce: [0; 32], snonce: [0; 32], prev_snonce: [0; 32], ptk: None, gtk: None, pn: 1, replay: 0, rx_pn: [0; 17], rx_gpn: 0, rx: RxStats::default(), rssi: -100, want_scan: false, counters: String::new() }
    }
    fn tk(&self) -> Option<[u8; 16]> { self.ptk.map(|p| { let mut k = [0u8; 16]; k.copy_from_slice(&p[32..48]); k }) }
}

const RSN_IE: [u8; 22] = [0x30, 20, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 2, 0, 0];
const RATES: [u8; 10] = [1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24];
const XRATES: [u8; 6] = [50, 4, 0x30, 0x48, 0x60, 0x6c];
const RATES5: [u8; 10] = [1, 8, 0x8c, 0x12, 0x98, 0x24, 0xb0, 0x48, 0x60, 0x6c];
const LLC: [u8; 6] = [0xAA, 0xAA, 0x03, 0, 0, 0];

fn hdr(fc: u16, a1: &[u8; 6], a2: &[u8; 6], a3: &[u8; 6], seq: &mut u16) -> Vec<u8> {
    let mut f = Vec::with_capacity(64);
    f.extend_from_slice(&fc.to_le_bytes());
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(a1); f.extend_from_slice(a2); f.extend_from_slice(a3);
    *seq = seq.wrapping_add(1) & 0x0fff;
    f.extend_from_slice(&(*seq << 4).to_le_bytes());
    f
}

fn tx(i: &mut Ifnet, f: &[u8]) -> bool { i.driver.wlan().map(|w| w.tx80211(f)).unwrap_or(false) }

pub(crate) fn ies(body: &[u8]) -> Vec<(u8, &[u8])> {
    let mut v = Vec::new();
    let mut p = 0;
    while p + 2 <= body.len() {
        let (id, l) = (body[p], body[p + 1] as usize);
        if p + 2 + l > body.len() { break; }
        v.push((id, &body[p + 2..p + 2 + l]));
        p += 2 + l;
    }
    v
}

fn send_probe(i: &mut Ifnet, ssid: &str) {
    let mac = i.mac;
    let vap = i.wlan.as_mut().unwrap();
    let mut f = hdr(0x0040, &[0xff; 6], &mac, &[0xff; 6], &mut vap.seq);
    f.push(0); f.push(ssid.len() as u8); f.extend_from_slice(ssid.as_bytes());
    f.extend_from_slice(&RATES); f.extend_from_slice(&XRATES);
    tx(i, &f);
}

fn send_auth(i: &mut Ifnet) {
    let mac = i.mac;
    let vap = i.wlan.as_mut().unwrap();
    let Some(b) = vap.bss.clone() else { return };
    let mut f = hdr(0x00B0, &b.bssid, &mac, &b.bssid, &mut vap.seq);
    f.extend_from_slice(&[0, 0, 1, 0, 0, 0]); // open system, seq 1, status 0
    tx(i, &f);
}

fn send_assoc(i: &mut Ifnet) {
    let mac = i.mac;
    let vap = i.wlan.as_mut().unwrap();
    let Some(b) = vap.bss.clone() else { return };
    let mut f = hdr(0x0000, &b.bssid, &mac, &b.bssid, &mut vap.seq);
    let cap: u16 = 0x0001 | if b.privacy { 0x0010 } else { 0 } | 0x0400;
    f.extend_from_slice(&cap.to_le_bytes());
    f.extend_from_slice(&10u16.to_le_bytes());
    f.push(0); f.push(b.ssid.len() as u8); f.extend_from_slice(b.ssid.as_bytes());
    if b.channel > 14 { f.extend_from_slice(&RATES5); } else { f.extend_from_slice(&RATES); f.extend_from_slice(&XRATES); }
    if b.rsn { f.extend_from_slice(&RSN_IE); }
    tx(i, &f);
}

fn send_deauth(i: &mut Ifnet) {
    let mac = i.mac;
    let vap = i.wlan.as_mut().unwrap();
    let Some(b) = vap.bss.clone() else { return };
    let mut f = hdr(0x00C0, &b.bssid, &mac, &b.bssid, &mut vap.seq);
    f.extend_from_slice(&3u16.to_le_bytes()); // leaving
    tx(i, &f);
}

/// User request: join `ssid`, optionally with a WPA2 passphrase.
pub fn join(n: &mut NetState, idx: u32, ssid: &str, pass: Option<&str>) -> i64 {
    let Some(i) = n.ifp_mut(idx) else { return -19 };
    if i.wlan.is_none() { return -95; }
    let own = i.driver.station().is_some();
    if !own && i.wlan.as_ref().unwrap().state == State::Run { send_deauth(i); }
    if let Some(w) = i.driver.wlan() { w.leave_bss(); }
    let psk = pass.map(|p| {
        let mut k = [0u8; 32];
        if p.len() == 64 && p.bytes().all(|c| c.is_ascii_hexdigit()) {
            for j in 0..32 { k[j] = u8::from_str_radix(&p[j * 2..j * 2 + 2], 16).unwrap_or(0); }
        } else { crypto::pbkdf2_sha1(p.as_bytes(), ssid.as_bytes(), 4096, &mut k); }
        k
    });
    if let Some(s) = i.driver.station() { s.join(ssid, psk.as_ref()); }
    let v = i.wlan.as_mut().unwrap();
    v.ssid = String::from(ssid);
    v.psk = psk;
    v.ptk = None; v.gtk = None; v.bss = None;
    v.state = State::Scan; v.scan_ch = 0; v.scan_next = 0; v.tries = 0;
    if own { link_change(n, idx, false); }
    0
}

pub fn scan(n: &mut NetState, idx: u32) -> i64 {
    let Some(i) = n.ifp_mut(idx) else { return -19 };
    if let Some(s) = i.driver.station() { return s.scan(); }
    if !i.driver.wlan().map_or(true, |w| w.ready()) { return -100; } // ENETDOWN: say why at once
    let Some(v) = i.wlan.as_mut() else { return -95 };
    if v.state == State::Run || v.state == State::Handshake { v.want_scan = true; return 0; }
    v.state = State::Scan; v.scan_ch = 0; v.scan_next = 0;
    0
}

pub fn disconnect(n: &mut NetState, idx: u32) {
    let Some(i) = n.ifp_mut(idx) else { return };
    if let Some(s) = i.driver.station() { s.leave(); } else if i.wlan.as_ref().map(|v| v.state == State::Run).unwrap_or(false) { send_deauth(i); }
    if let Some(w) = i.driver.wlan() { w.leave_bss(); }
    if let Some(v) = i.wlan.as_mut() { v.state = State::Init; v.bss = None; v.ptk = None; v.gtk = None; v.ssid.clear(); }
}

/// 10 Hz state machine driver: scanning dwell, auth/assoc timeouts.
pub fn periodic(n: &mut NetState) {
    let now = super::now_ms();
    let mut down = Vec::new();
    let mut changed = Vec::new();
    for k in 0..n.ifs.len() {
        let i = &mut n.ifs[k];
        if i.wlan.is_none() { continue; }
        if let Some(s) = i.driver.station() {
            // mirror the driver's own station; the list of networks once a second
            let (state, bss) = s.state();
            let v = i.wlan.as_mut().unwrap();
            let nodes = if now >= v.scan_next { v.scan_next = now + 1000; Some((s.nodes(), s.counters())) } else { None };
            if (state == State::Run) != (v.state == State::Run) { changed.push((i.index, state == State::Run)); }
            v.state = state;
            if let Some(b) = &bss { v.rssi = b.rssi; }
            v.bss = bss;
            let nodes = nodes.map(|(l, c)| { v.counters = c; l });
            for mut b in nodes.into_iter().flatten() {
                b.seen = now;
                match v.scan.iter_mut().find(|x| x.bssid == b.bssid) { Some(x) => *x = b, None => v.scan.push(b) }
            }
            v.scan.retain(|b| now.saturating_sub(b.seen) < 60_000);
            continue;
        }
        if i.driver.wlan().map_or(false, |w| w.lost()) {
            let v = i.wlan.as_mut().unwrap();
            if v.state != State::Init {
                crate::klog!("{}: radio was reset, reconnecting", i.name);
                v.state = State::Scan; v.scan_ch = 0; v.scan_next = now + 500; v.ptk = None; v.gtk = None;
                down.push(i.index);
            }
        }
        let Some(v) = i.wlan.as_mut() else { continue };
        match v.state {
            State::Scan if now >= v.scan_next => {
                const HW: usize = usize::MAX;
                if v.scan_ch == 0 {
                    let ssid = v.ssid.clone();
                    match i.driver.wlan().and_then(|w| w.hw_scan(&ssid)) {
                        Some(true) => { let v = i.wlan.as_mut().unwrap(); v.scan_ch = HW; v.scan_next = now + 100; continue; }
                        Some(false) => { i.wlan.as_mut().unwrap().scan_next = now + 3000; continue; }
                        None => {}
                    }
                }
                let hw_busy = i.wlan.as_ref().unwrap().scan_ch == HW && i.driver.wlan().map_or(false, |w| w.scanning());
                if hw_busy { i.wlan.as_mut().unwrap().scan_next = now + 100; continue; }
                let chans = if i.wlan.as_ref().unwrap().scan_ch == HW { Vec::new() } else { i.driver.wlan().map(|w| w.channels()).unwrap_or_default() };
                let v = i.wlan.as_mut().unwrap();
                if v.scan_ch < chans.len() {
                    let ch = chans[v.scan_ch];
                    v.scan_ch += 1;
                    v.scan_next = now + 120;
                    let ssid = v.ssid.clone();
                    if let Some(w) = i.driver.wlan() { w.set_channel(ch); }
                    send_probe(i, &ssid);
                } else {
                    // scan done: choose the strongest matching BSS
                    v.scan.retain(|b| now.saturating_sub(b.seen) < 60_000);
                    let best = v.scan.iter().filter(|b| !v.ssid.is_empty() && b.ssid == v.ssid).max_by_key(|b| b.rssi).cloned();
                    match best {
                        Some(b) => {
                            let (ch, bssid, bi) = (b.channel, b.bssid, b.beacon_int);
                            v.bss = Some(b);
                            v.state = State::Auth; v.timeout = now + 300; v.tries = 0;
                            let ok = i.driver.wlan().map_or(false, |w| { w.set_channel(ch); w.join_bss(&bssid, ch, bi) });
                            if ok { send_auth(i); } else { let v = i.wlan.as_mut().unwrap(); v.state = State::Scan; v.scan_ch = 0; v.scan_next = now + 2000; }
                        }
                        None => { v.state = if v.ssid.is_empty() { State::Init } else { State::Scan }; v.scan_ch = 0; v.scan_next = now + 2000; }
                    }
                }
            }
            State::Auth | State::Assoc | State::Handshake if now >= v.timeout => {
                v.tries += 1;
                if v.tries > 4 {
                    v.state = State::Scan; v.scan_ch = 0; v.scan_next = now;
                    crate::klog!("{}: association timed out, rescanning", i.name);
                    if let Some(w) = i.driver.wlan() { w.leave_bss(); }
                    continue;
                }
                v.timeout = now + 400;
                match v.state { State::Auth => send_auth(i), State::Assoc => send_assoc(i), _ => {} }
            }
            _ => {}
        }
    }
    for idx in down { link_change(n, idx, false); }
    for (idx, up) in changed { link_change(n, idx, up); }
}

fn parse_bss(body: &[u8], bssid: [u8; 6], rssi: i8, now: u64) -> Option<Bss> {
    if body.len() < 12 { return None; }
    let cap = u16::from_le_bytes([body[10], body[11]]);
    let mut b = Bss { bssid, ssid: String::new(), channel: 0, rssi, rsn: false, other: "", privacy: cap & 0x10 != 0, seen: now, beacon_int: u16::from_le_bytes([body[8], body[9]]) };
    for (id, d) in ies(&body[12..]) {
        match id {
            0 => b.ssid = String::from_utf8_lossy(d).into_owned(),
            3 if !d.is_empty() => b.channel = d[0],
            61 if !d.is_empty() && b.channel == 0 => b.channel = d[0], // HT operation: primary channel
            0x30 => b.rsn = true,
            _ => {}
        }
    }
    Some(b)
}

/// Raw 802.11 frame from the driver → Ethernet frame for the stack (data)
/// or handled here (management, EAPOL).
pub fn to_ether(n: &mut NetState, idx: u32, f: &[u8]) -> Vec<Vec<u8>> {
    let mut link = None;
    let mut out = Vec::new();
    if let Some(i) = n.ifp_mut(idx) { to_ether_inner(i, f, &mut link, &mut out); }
    if let Some(up) = link { link_change(n, idx, up); }
    out
}

fn to_ether_inner(i: &mut Ifnet, f: &[u8], link: &mut Option<bool>, out: &mut Vec<Vec<u8>>) -> Option<()> {
    if f.len() < 24 { return None; }
    let now = super::now_ms();
    let fc = u16::from_le_bytes([f[0], f[1]]);
    let ftype = (fc >> 2) & 3;
    let sub = (fc >> 4) & 0xf;
    let a1: [u8; 6] = f[4..10].try_into().unwrap();
    let a2: [u8; 6] = f[10..16].try_into().unwrap();
    let a3: [u8; 6] = f[16..22].try_into().unwrap();
    let mac = i.mac;
    let rssi = i.driver.wlan().map(|w| w.last_rssi()).unwrap_or(-60);
    let rx_ch = i.driver.wlan().map(|w| w.last_channel()).unwrap_or(0);
    let v = i.wlan.as_mut()?;
    match ftype {
        0 => {
            let body = &f[24..];
            match sub {
                5 | 8 => { // probe response / beacon
                    if let Some(mut b) = parse_bss(body, a3, rssi, now) {
                        if b.channel == 0 { b.channel = rx_ch; }
                        if v.bss.as_ref().map(|x| x.bssid == b.bssid).unwrap_or(false) { v.rssi = rssi; }
                        if let Some(e) = v.scan.iter_mut().find(|x| x.bssid == b.bssid) { *e = b; } else if v.scan.len() < 64 { v.scan.push(b); }
                    }
                }
                11 if v.state == State::Auth && a1 == mac && body.len() >= 6 => { // authentication
                    let status = u16::from_le_bytes([body[4], body[5]]);
                    if status == 0 { v.state = State::Assoc; v.timeout = now + 400; v.tries = 0; send_assoc(i); }
                    else {
                        crate::klog!("{}: authentication rejected (status {})", i.name, status); v.state = State::Scan; v.scan_ch = 0; v.scan_next = now + 1000;
                        if let Some(w) = i.driver.wlan() { w.leave_bss(); }
                    }
                }
                1 | 3 if v.state == State::Assoc && a1 == mac && body.len() >= 6 => { // (re)association response
                    let status = u16::from_le_bytes([body[2], body[3]]);
                    if status != 0 {
                        crate::klog!("{}: association rejected (status {})", i.name, status); v.state = State::Scan; v.scan_ch = 0; v.scan_next = now + 1000;
                        if let Some(w) = i.driver.wlan() { w.leave_bss(); }
                        return None;
                    }
                    v.aid = u16::from_le_bytes([body[4], body[5]]) & 0x3fff;
                    let aid = v.aid;
                    if let Some(w) = i.driver.wlan() { w.assoc_done(aid); }
                    let v = i.wlan.as_mut()?;
                    let b = v.bss.clone().unwrap();
                    // a new association is a new handshake: the AP restarts its
                    // replay counter, and old nonces and keys mean nothing now
                    v.replay = 0; v.ptk = None; v.gtk = None; v.rx_pn = [0; 17]; v.rx_gpn = 0;
                    v.snonce = [0; 32]; v.prev_snonce = [0; 32]; v.anonce = [0; 32];
                    if b.rsn && v.psk.is_some() { v.state = State::Handshake; v.timeout = now + 3000; v.tries = 0; }
                    else { v.state = State::Run; }
                    crate::klog!("{}: associated with {} \"{}\" channel {}{}", i.name, super::addr::fmt_mac(&b.bssid), b.ssid, b.channel, if b.rsn { ", starting WPA2 handshake" } else { "" });
                    if v.state == State::Run { *link = Some(true); }
                }
                10 | 12 if a2 == v.bss.as_ref().map(|b| b.bssid).unwrap_or([0; 6]) => { // disassoc / deauth
                    let reason = if body.len() >= 2 { u16::from_le_bytes([body[0], body[1]]) } else { 0 };
                    crate::klog!("{}: {} by AP (reason {}), reconnecting", i.name, if sub == 12 { "deauthenticated" } else { "disassociated" }, reason);
                    v.state = State::Scan; v.scan_ch = 0; v.scan_next = now + 500; v.ptk = None; v.gtk = None;
                    *link = Some(false);
                    if let Some(w) = i.driver.wlan() { w.leave_bss(); }
                }
                _ => {}
            }
            None
        }
        2 => {
            if fc & 0x0300 != 0x0200 { return None; } // only FromDS frames in station mode
            let bssid = v.bss.as_ref()?.bssid;
            if a2 != bssid { return None; }
            let qos = sub & 8 != 0;
            let hl = if qos { 26 } else { 24 };
            if f.len() < hl + 8 || sub & 4 != 0 { return None; } // null data
            v.rx.data += 1;
            let tid = if qos { (f[24] & 0x0f) as usize } else { 16 };
            let amsdu = qos && f[24] & 0x80 != 0;
            let mut payload: Vec<u8>;
            if fc & 0x4000 != 0 {
                // CCMP
                let ccmp = &f[hl..hl + 8];
                let keyid = ccmp[3] >> 6;
                let pn = ccmp[0] as u64 | (ccmp[1] as u64) << 8 | (ccmp[4] as u64) << 16 | (ccmp[5] as u64) << 24 | (ccmp[6] as u64) << 32 | (ccmp[7] as u64) << 40;
                let group = a1[0] & 1 != 0;
                let key = if group {
                    match v.gtk { Some((k, key)) if k == keyid => key, Some(_) => { v.rx.keyid += 1; return None; } None => { v.rx.no_key += 1; return None; } }
                } else {
                    match v.tk() { Some(k) => k, None => { v.rx.no_key += 1; return None; } }
                };
                let prio = if qos { f[24] & 0x0f } else { 0 };
                let (nonce, aad) = ccmp_nonce_aad(f, hl, qos, prio, &a2, pn);
                payload = match crypto::ccm_decrypt(&key, &nonce, &aad, &f[hl + 8..]) { Some(p) => p, None => { v.rx.decrypt += 1; return None; } };
                let last = if group { &mut v.rx_gpn } else { &mut v.rx_pn[tid] };
                if *last != 0 && pn <= *last { v.rx.replay += 1; return None; }
                *last = pn;
            } else {
                if v.ptk.is_some() && v.state == State::Run {
                    // only EAPOL may travel in the clear once keys are set
                    if !(f.len() >= hl + 8 && f[hl + 6] == 0x88 && f[hl + 7] == 0x8e) { v.rx.clear += 1; return None; }
                }
                payload = f[hl..].to_vec();
            }
            if amsdu {
                // A-MSDU: subframes of DA, SA, length, then an LLC/SNAP MSDU, each padded to 4 bytes
                v.rx.amsdu += 1;
                let mut o = 0;
                while o + 14 <= payload.len() {
                    let len = u16::from_be_bytes([payload[o + 12], payload[o + 13]]) as usize;
                    let body = o + 14;
                    if body + len > payload.len() || len < 8 { break; }
                    let msdu = &payload[body..body + len];
                    if msdu[..6] == LLC && u16::from_be_bytes([msdu[6], msdu[7]]) != super::ether::ETHERTYPE_PAE {
                        let mut e = Vec::with_capacity(len + 6);
                        e.extend_from_slice(&payload[o..o + 12]); // DA, SA
                        e.extend_from_slice(&msdu[6..]);
                        out.push(e);
                        v.rx.ok += 1;
                    } else { v.rx.llc += 1; }
                    o = (body + len + 3) & !3;
                }
                return None;
            }
            if payload.len() < 8 || payload[..6] != LLC { v.rx.llc += 1; return None; }
            let etype = u16::from_be_bytes([payload[6], payload[7]]);
            if etype == super::ether::ETHERTYPE_PAE {
                let eapol = payload.split_off(8);
                eapol_input(i, &eapol);
                if i.wlan.as_ref().map(|v| v.state == State::Run).unwrap_or(false) && !i.wlan.as_ref().unwrap().want_scan {
                    // handshake just finished
                }
                let became_run = i.wlan.as_ref().map(|v| v.state == State::Run && v.timeout != 0).unwrap_or(false);
                if became_run { i.wlan.as_mut().unwrap().timeout = 0; *link = Some(true); }
                return None;
            }
            let mut e = Vec::with_capacity(payload.len() + 6);
            e.extend_from_slice(&a1);
            e.extend_from_slice(&a3);
            e.extend_from_slice(&payload[6..]);
            i.wlan.as_mut()?.rx.ok += 1;
            out.push(e);
            None
        }
        _ => None,
    }
}

fn link_change(n: &mut NetState, idx: u32, up: bool) {
    if let Some(i) = n.ifp_mut(idx) {
        if up { i.flags |= super::iface::IFF_LOWER_UP; i.rs_sent = 0; i.rs_next = super::now_ms() + 50; } else { i.flags &= !super::iface::IFF_LOWER_UP; }
    }
}

pub(crate) fn ccmp_nonce_aad(f: &[u8], hl: usize, qos: bool, prio: u8, a2: &[u8; 6], pn: u64) -> ([u8; 13], Vec<u8>) {
    let mut nonce = [0u8; 13];
    nonce[0] = prio;
    nonce[1..7].copy_from_slice(a2);
    for k in 0..6 { nonce[7 + k] = (pn >> (8 * (5 - k))) as u8; }
    let fc = u16::from_le_bytes([f[0], f[1]]);
    let fcm = (fc & !(0x0070 | 0x0800 | 0x1000 | 0x2000)) | 0x4000;
    let mut aad = Vec::with_capacity(24);
    aad.extend_from_slice(&fcm.to_le_bytes());
    aad.extend_from_slice(&f[4..22]);
    let sc = u16::from_le_bytes([f[22], f[23]]) & 0x000f;
    aad.extend_from_slice(&sc.to_le_bytes());
    if qos { aad.push(f[24] & 0x0f); aad.push(0); }
    let _ = hl;
    (nonce, aad)
}

/// Ethernet frame from the stack → encrypted 802.11 data frame.
pub fn from_ether(i: &mut Ifnet, e: &[u8]) -> bool {
    if e.len() < 14 { return false; }
    let mac = i.mac;
    let Some(v) = i.wlan.as_mut() else { return false };
    let etype = u16::from_be_bytes([e[12], e[13]]);
    if v.state != State::Run && !(v.state == State::Handshake && etype == super::ether::ETHERTYPE_PAE) { return false; }
    let Some(bssid) = v.bss.as_ref().map(|b| b.bssid) else { return false };
    let dst: [u8; 6] = e[0..6].try_into().unwrap();
    let mut f = hdr(0x0108, &bssid, &mac, &dst, &mut v.seq); // data, ToDS
    let mut payload = Vec::with_capacity(e.len() + 8);
    payload.extend_from_slice(&LLC);
    payload.extend_from_slice(&e[12..]);
    let encrypt = v.ptk.is_some() && !(etype == super::ether::ETHERTYPE_PAE && v.state == State::Handshake);
    if encrypt {
        f[1] |= 0x40;
        let pn = v.pn;
        v.pn += 1;
        let tk = v.tk().unwrap();
        f.extend_from_slice(&[pn as u8, (pn >> 8) as u8, 0, 0x20, (pn >> 16) as u8, (pn >> 24) as u8, (pn >> 32) as u8, (pn >> 40) as u8]);
        let (nonce, aad) = ccmp_nonce_aad(&f, 24, false, 0, &mac, pn);
        f.extend_from_slice(&crypto::ccm_encrypt(&tk, &nonce, &aad, &payload));
    } else {
        f.extend_from_slice(&payload);
    }
    tx(i, &f)
}

// ------------------------------------------------------------ WPA2 supplicant

fn eapol_input(i: &mut Ifnet, p: &[u8]) {
    if p.len() < 99 || p[1] != 3 { return; }
    let mac = i.mac;
    let v = i.wlan.as_mut().unwrap();
    let Some(psk) = v.psk else { return };
    let Some(bssid) = v.bss.as_ref().map(|b| b.bssid) else { return };
    let info = u16::from_be_bytes([p[5], p[6]]);
    let replay = u64::from_be_bytes(p[9..17].try_into().unwrap());
    let nonce: [u8; 32] = p[17..49].try_into().unwrap();
    let kd_len = u16::from_be_bytes([p[97], p[98]]) as usize;
    if p.len() < 99 + kd_len { return; }
    let key_data = &p[99..99 + kd_len];
    let pairwise = info & 0x0008 != 0;
    let has_mic = info & 0x0100 != 0;
    let ack = info & 0x0080 != 0;
    if !ack { return; }
    if v.replay != 0 && replay < v.replay { return; }
    if has_mic {
        let mut z = p.to_vec();
        for b in &mut z[81..97] { *b = 0; }
        let ok = |ptk: &[u8; 48]| crypto::hmac_sha1(&ptk[..16], &[&z])[..16] == p[81..97];
        if let Some(ptk) = v.ptk {
            if !ok(&ptk) { crate::klog!("{}: WPA2: bad MIC on a group key message", i.name); return; }
        } else if pairwise {
            // message 3 answers one of our messages 2: try the current SNonce,
            // then the one before (the AP resent message 1 while ours was in flight)
            let cur = v.snonce;
            let prev = v.prev_snonce;
            if ok(&derive_ptk(&psk, &bssid, &mac, &nonce, &cur)) {
            } else if prev != [0; 32] && ok(&derive_ptk(&psk, &bssid, &mac, &nonce, &prev)) {
                v.snonce = prev;
            } else {
                crate::klog!("{}: WPA2: bad MIC in message 3/4 (wrong passphrase?)", i.name);
                return;
            }
        } else { return; }
    }
    v.replay = replay;
    if pairwise && !has_mic {
        // message 1/4
        // a resent message 1 (same ANonce) gets the same SNonce, as in
        // wpa_supplicant: the AP may already hold our first message 2
        if v.snonce == [0; 32] || v.anonce != nonce {
            let mut r = [0u8; 32];
            crate::fs::file::random_bytes(&mut r);
            v.prev_snonce = v.snonce;
            v.snonce = r;
        }
        v.anonce = nonce;
        v.ptk = None;
        let ptk = derive_ptk(&psk, &bssid, &mac, &v.anonce, &v.snonce);
        let msg = eapol_key(0x010A, replay, &v.snonce, &RSN_IE, &ptk);
        // keep PTK pending until message 3 confirms it
        v.timeout = super::now_ms() + 3000;
        send_eapol(i, &bssid, &msg);
        let v = i.wlan.as_mut().unwrap();
        v.anonce = nonce;
        let _ = ptk;
    } else if pairwise && has_mic {
        // message 3/4
        let ptk = derive_ptk(&psk, &bssid, &mac, &v.anonce, &v.snonce);
        if info & 0x1000 != 0 {
            let mut kek = [0u8; 16];
            kek.copy_from_slice(&ptk[16..32]);
            if let Some(kd) = crypto::aes_unwrap(&kek, key_data) { if let Some(g) = find_gtk(&kd) { v.gtk = Some(g); } }
        }
        let msg = eapol_key(0x030A, replay, &[0; 32], &[], &ptk);
        send_eapol(i, &bssid, &msg);
        let v = i.wlan.as_mut().unwrap();
        v.ptk = Some(ptk);
        v.pn = 1;
        v.rx_pn = [0; 17];
        v.rx_gpn = 0;
        v.state = State::Run;
        v.timeout = 1; // signals "handshake completed" to to_ether
        crate::klog!("{}: WPA2 handshake complete, CCMP keys installed", i.name);
    } else if !pairwise && has_mic && info & 0x1000 != 0 {
        // group key handshake 1/2
        let Some(ptk) = v.ptk else { return };
        let mut kek = [0u8; 16];
        kek.copy_from_slice(&ptk[16..32]);
        if let Some(kd) = crypto::aes_unwrap(&kek, key_data) { if let Some(g) = find_gtk(&kd) { v.gtk = Some(g); } }
        let msg = eapol_key(0x0302, replay, &[0; 32], &[], &ptk);
        send_eapol(i, &bssid, &msg);
    }
}

pub(crate) fn derive_ptk(pmk: &[u8; 32], aa: &[u8; 6], spa: &[u8; 6], anonce: &[u8; 32], snonce: &[u8; 32]) -> [u8; 48] {
    let mut data = Vec::with_capacity(76);
    let (a, b) = if aa < spa { (aa, spa) } else { (spa, aa) };
    data.extend_from_slice(a); data.extend_from_slice(b);
    let (x, y) = if anonce < snonce { (anonce, snonce) } else { (snonce, anonce) };
    data.extend_from_slice(x); data.extend_from_slice(y);
    let mut ptk = [0u8; 48];
    crypto::prf(pmk, b"Pairwise key expansion", &data, &mut ptk);
    ptk
}

fn find_gtk(kd: &[u8]) -> Option<(u8, [u8; 16])> {
    for (id, d) in ies(kd) {
        if id == 0xdd && d.len() >= 6 + 16 && d[..4] == [0x00, 0x0f, 0xac, 0x01] {
            let keyid = d[4] & 3;
            let mut k = [0u8; 16];
            k.copy_from_slice(&d[6..22]);
            return Some((keyid, k));
        }
    }
    None
}

fn eapol_key(info: u16, replay: u64, nonce: &[u8; 32], kd: &[u8], ptk: &[u8; 48]) -> Vec<u8> {
    let mut m = Vec::with_capacity(99 + kd.len());
    m.extend_from_slice(&[2, 3]);
    m.extend_from_slice(&((95 + kd.len()) as u16).to_be_bytes());
    m.push(2); // RSN key descriptor
    m.extend_from_slice(&info.to_be_bytes());
    m.extend_from_slice(&0u16.to_be_bytes());
    m.extend_from_slice(&replay.to_be_bytes());
    m.extend_from_slice(nonce);
    m.extend_from_slice(&[0; 16 + 8 + 8]); // IV, RSC, reserved
    m.extend_from_slice(&[0; 16]); // MIC
    m.extend_from_slice(&(kd.len() as u16).to_be_bytes());
    m.extend_from_slice(kd);
    let mic = crypto::hmac_sha1(&ptk[..16], &[&m]);
    m[81..97].copy_from_slice(&mic[..16]);
    m
}

fn send_eapol(i: &mut Ifnet, bssid: &[u8; 6], body: &[u8]) {
    let mut e = Vec::with_capacity(body.len() + 14);
    e.extend_from_slice(bssid);
    e.extend_from_slice(&i.mac);
    e.extend_from_slice(&super::ether::ETHERTYPE_PAE.to_be_bytes());
    e.extend_from_slice(body);
    from_ether(i, &e);
}

// ------------------------------------------------------------ reporting

/// (link quality 0-70, signal level dBm) for /proc/net/wireless.
pub fn quality(i: &Ifnet) -> (i32, i32) {
    match i.wlan.as_ref() {
        Some(v) if v.state == State::Run => { let l = v.rssi as i32; ((l + 110).clamp(0, 70), l) }
        _ => (0, -256),
    }
}

/// Human readable status, used by the SIOCGWLAN ioctl (`wlanctl status`).
pub fn status(n: &NetState, idx: u32) -> String {
    use core::fmt::Write;
    let mut s = String::new();
    let Some(i) = n.ifp(idx) else { return s };
    let Some(v) = i.wlan.as_ref() else { return s };
    let _ = writeln!(s, "driver: {}", i.driver.describe());
    let _ = writeln!(s, "state: {:?}", v.state);
    if let Some(b) = &v.bss { let _ = writeln!(s, "ssid: {}\nbssid: {}\nchannel: {}\nsecurity: {}\nsignal: {} dBm", b.ssid, super::addr::fmt_mac(&b.bssid), b.channel, if b.rsn { "WPA2-PSK (CCMP)" } else if b.privacy { "WEP (unsupported)" } else { "open" }, v.rssi); }
    let r = &v.rx;
    if r.data != 0 { let _ = writeln!(s, "rx: {} data frames, {} delivered; dropped: {} no key, {} wrong key id, {} decrypt failed, {} replayed, {} unencrypted, {} not LLC; {} A-MSDU",
        r.data, r.ok, r.no_key, r.keyid, r.decrypt, r.replay, r.clear, r.llc, r.amsdu); }
    if !v.counters.is_empty() { let _ = writeln!(s, "counters: {}", v.counters); }
    let _ = writeln!(s, "scan results:");
    for b in &v.scan { let _ = writeln!(s, "  {}  ch {:>3}  {:>4} dBm  {:<10} {}", super::addr::fmt_mac(&b.bssid), b.channel, b.rssi, b.security(), b.ssid); }
    s
}
