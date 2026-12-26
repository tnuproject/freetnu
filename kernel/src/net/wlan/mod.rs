//! IEEE 802.11 framework, modelled on FreeBSD's net80211: a per-interface
//! "vap" with the station state machine (SCAN → AUTH → ASSOC → RUN),
//! active scanning, open-system authentication, association with an RSN
//! IE, an in-kernel supplicant for WPA2 and WPA3 with a passphrase (SAE, 4-way
//! and group-key handshakes, protected management frames) and CCMP
//! encryption done in software. Drivers are "softmac": they move
//! raw 802.11 frames and tune channels; everything else lives here.
//! Ethernet frames from the stack are converted to 802.11 data frames
//! (LLC/SNAP) on output and back on input, so the rest of the network
//! stack sees an Ethernet-like interface (IFT_IEEE80211 in BSD).
pub mod crypto;
pub mod sae;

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
    fn state(&self) -> Seen;
    /// Networks in range.
    fn nodes(&self) -> Vec<Bss>;
    /// `pass`: as it was typed, for WPA3 (none: only the key is known).
    fn join(&mut self, ssid: &str, psk: Option<&[u8; 32]>, pass: Option<&str>);
    fn leave(&mut self);
    /// Counters that are not zero, for `wifi status`.
    fn counters(&self) -> String;
    /// Start a scan: 0 or a negative error number.
    fn scan(&mut self) -> i64;
}

/// What a `Station` says of itself; `refused` as in `Vap`.
pub struct Seen { pub state: State, pub bss: Option<Bss>, pub akm: Akm, pub refused: u32, /* its card can do WPA3 */ pub wpa3: bool }

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum State { Init, Scan, Auth, Assoc, Handshake, Run }

impl Bss {
    fn security(&self) -> &'static str { if self.rsn && self.sec.sae { if self.sec.psk || self.sec.psk256 { "WPA2/WPA3" } else { "WPA3" } } else if self.rsn { "WPA2" } else if !self.other.is_empty() { self.other } else if self.privacy { "WEP" } else { "open" } }
}

#[derive(Clone)]
pub struct Bss { pub bssid: [u8; 6], pub ssid: String, pub channel: u8, pub rssi: i8, /* WPA2 or WPA3 with a passphrase */ pub rsn: bool, /* "WPA", "WPA2-EAP"...: protected in a way that cannot be joined */ pub other: &'static str, pub privacy: bool, pub seen: u64, pub beacon_int: u16, pub sec: Rsn, /* the elements RSN and RSNX as they came */ pub ie: Vec<u8>, pub rsnx: Vec<u8> }

/// What the RSN element of a network offers.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rsn { pub psk: bool, pub psk256: bool, pub sae: bool, /* 802.1X */ pub eap: bool, pub owe: bool, /* hash to element */ pub h2e: bool, /* protected management frames: possible, demanded */ pub mfp: bool, pub mfp_must: bool }

impl Rsn {
    /// `d`: the element without its header.
    fn parse(d: &[u8]) -> Rsn {
        let mut r = Rsn::default();
        let n = |at: usize| d.get(at..at + 2).map(|b| u16::from_le_bytes([b[0], b[1]]) as usize);
        let Some(pairs) = n(6) else { r.psk = true; return r };
        let at = 8 + pairs * 4;
        let Some(akms) = n(at) else { r.psk = true; return r };
        for a in d.get(at + 2..).unwrap_or(&[]).chunks_exact(4).take(akms) {
            match a { [0, 0x0f, 0xac, 1 | 5] => r.eap = true, [0, 0x0f, 0xac, 2] => r.psk = true, [0, 0x0f, 0xac, 6] => r.psk256 = true, [0, 0x0f, 0xac, 8] => r.sae = true, [0, 0x0f, 0xac, 18] => r.owe = true, _ => {} }
        }
        if let Some(c) = n(at + 2 + akms * 4) { r.mfp = c & 0x80 != 0; r.mfp_must = c & 0x40 != 0; }
        r
    }
}

/// How this station proves who it is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Akm { Open, Psk, Psk256, Sae }

impl Akm {
    /// The version in the key frames: which MIC they carry.
    pub(crate) fn version(self) -> u16 { match self { Akm::Sae => 0, Akm::Psk256 => 3, _ => 2 } }
    pub(crate) fn mic(self, kck: &[u8], m: &[u8]) -> [u8; 16] {
        if self.version() == 2 { crypto::hmac_sha1(kck, &[m])[..16].try_into().unwrap() } else { crypto::cmac(kck[..16].try_into().unwrap(), &[m]) }
    }
    pub(crate) fn name(self) -> &'static str { match self { Akm::Open => "open", Akm::Psk | Akm::Psk256 => "WPA2", Akm::Sae => "WPA3" } }
}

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
    /// the passphrase as it was typed, for SAE
    pub pass: Option<String>,
    pub akm: Akm,
    pub sae: Option<alloc::boxed::Box<sae::Sae>>,
    /// SAE did not work on a network that also has WPA2: that is tried then
    pub no_sae: bool,
    /// the RSN and RSNX elements of the association request
    pub own_ie: Vec<u8>,
    /// management frames are protected, once there are keys
    pub mfp: bool,
    pub igtk: Option<(u16, [u8; 16])>,
    pub rx_ipn: u64,
    pub rx_mpn: u64,
    /// asked the access point whether it still knows us: (number, when to ask again, times)
    pub query: Option<(u16, u64, u32)>,
    /// how often the network has turned the passphrase down since `join` (one
    /// that SAE has compared counts twice: there is no doubt about it)
    pub refused: u32,
    /// the card or its driver cannot do WPA3
    pub old: bool,
    /// of a `Station`, as text
    pub counters: String,
}

/// Why received data frames were kept or dropped (shown by `wifi status`).
#[derive(Default, Clone, Copy)]
pub struct RxStats { pub data: u64, pub ok: u64, pub no_key: u64, pub keyid: u64, pub decrypt: u64, pub replay: u64, pub clear: u64, pub llc: u64, pub amsdu: u64 }

impl Vap {
    pub fn new() -> Vap {
        Vap { state: State::Init, ssid: String::new(), psk: None, bss: None, scan: Vec::new(), scan_ch: 0, scan_next: 0, timeout: 0, tries: 0,
            seq: 0, aid: 0, anonce: [0; 32], snonce: [0; 32], prev_snonce: [0; 32], ptk: None, gtk: None, pn: 1, replay: 0, rx_pn: [0; 17], rx_gpn: 0, rx: RxStats::default(), rssi: -100, want_scan: false, pass: None, akm: Akm::Open, sae: None, no_sae: false, own_ie: Vec::new(), mfp: false, igtk: None, rx_ipn: 0, rx_mpn: 0, query: None, refused: 0, old: false, counters: String::new() }
    }
    fn pmk(&self) -> Option<[u8; 32]> { if self.akm == Akm::Sae { self.sae.as_ref().filter(|s| s.has_keys()).map(|s| s.pmk()) } else { self.psk } }
    /// Back to looking for the network.
    fn restart(&mut self, at: u64) {
        self.state = State::Scan; self.scan_ch = 0; self.scan_next = at;
        self.ptk = None; self.gtk = None; self.igtk = None; self.sae = None; self.query = None;
    }
    fn tk(&self) -> Option<[u8; 16]> { self.ptk.map(|p| { let mut k = [0u8; 16]; k.copy_from_slice(&p[32..48]); k }) }
}

const RSN_IE: [u8; 22] = [0x30, 20, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 2, 0, 0];
/// The RSN element (and RSNX) of the association request.
fn own_ie(akm: Akm, b: &Bss) -> Vec<u8> {
    let mut v = RSN_IE.to_vec();
    v[19] = match akm { Akm::Sae => 8, Akm::Psk256 => 6, _ => 2 };
    // WPA2 as ever, unless the network wants more
    if b.sec.mfp && (akm != Akm::Psk || b.sec.mfp_must) {
        v[20] = if akm == Akm::Sae && !b.sec.psk && !b.sec.psk256 { 0xc0 } else { 0x80 };
        v.extend_from_slice(&[0, 0, 0x00, 0x0f, 0xac, 6]); // no PMKID; BIP-CMAC-128
        v[1] += 6;
    }
    if akm == Akm::Sae && b.sec.h2e { v.extend_from_slice(&[244, 1, 0x20]); }
    v
}
/// An access point may take its time to calculate.
const SAE_WAIT: u64 = 1000;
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
    if vap.akm == Akm::Sae {
        if vap.sae.is_none() && sae::trusted() {
            let pass = vap.pass.clone().unwrap_or_default();
            vap.sae = sae::Sae::new(pass.as_bytes(), b.ssid.as_bytes(), b.sec.h2e, &mac, &b.bssid, |r| { crate::fs::file::random_bytes(r); }).map(alloc::boxed::Box::new);
        }
        let Some(s) = vap.sae.as_mut() else { return };
        if s.has_keys() { f.extend_from_slice(&[3, 0, 2, 0, 0, 0]); f.extend_from_slice(&s.confirm()); }
        else { f.extend_from_slice(&[3, 0, 1, 0, if s.h2e { 126 } else { 0 }, 0]); f.extend_from_slice(&s.commit()); }
    } else {
        f.extend_from_slice(&[0, 0, 1, 0, 0, 0]); // open system, seq 1, status 0
    }
    tx(i, &f);
}

/// SAE came to nothing. `wrong`: because of the passphrase.
fn sae_failed(i: &mut Ifnet, why: &str, wrong: bool) {
    let v = i.wlan.as_mut().unwrap();
    let mixed = v.bss.as_ref().is_some_and(|b| b.sec.psk || b.sec.psk256);
    if mixed && !wrong { v.no_sae = true; }
    if wrong { v.refused += 2; }
    crate::klog!("{}: WPA3: {}{}", i.name, why, if mixed && !wrong { ", trying WPA2" } else { "" });
    v.restart(super::now_ms() + 1000);
    if let Some(w) = i.driver.wlan() { w.leave_bss(); }
}

/// An authentication frame during SAE.
fn sae_input(i: &mut Ifnet, body: &[u8]) {
    let now = super::now_ms();
    let v = i.wlan.as_mut().unwrap();
    let n = |at: usize| u16::from_le_bytes([body[at], body[at + 1]]);
    let (alg, seq, status, rest) = (n(0), n(2), n(4), &body[6..]);
    let Some(s) = v.sae.as_mut() else { return };
    if alg != 3 { return; }
    match (seq, status) {
        (1, 76) if !s.has_keys() && rest.len() > 2 => {
            // busy: it wants its own token back before it calculates
            let t = if s.h2e && rest.len() > 5 && rest[2] == 255 && rest[4] == 93 { &rest[5..] } else { &rest[2..] };
            if t.len() > 250 || s.token == t { return; } // (the timer sends it again)
            s.token = t.to_vec();
            v.timeout = now + SAE_WAIT;
            send_auth(i);
        }
        (1, 0 | 126) => {
            if (status == 126) != s.h2e { return; }
            let again = s.has_keys();
            match s.committed(rest) {
                Ok(()) => { if !again { v.tries = 0; v.timeout = now + SAE_WAIT; send_auth(i); } }
                Err(sae::Fault::Reflected) => {}
                Err(e) => sae_failed(i, &alloc::format!("the access point's commit is not valid ({:?})", e), false),
            }
        }
        (2, 0) if s.has_keys() => {
            if s.confirmed(rest) { v.state = State::Assoc; v.timeout = now + 400; v.tries = 0; send_assoc(i); }
            else { sae_failed(i, "the access point has another passphrase (wrong passphrase?)", true); }
        }
        (2, 1 | 15) => sae_failed(i, "the access point refuses the passphrase (wrong passphrase?)", true),
        (1 | 2, s) if s != 0 && s != 126 => sae_failed(i, &alloc::format!("authentication rejected (status {})", s), false),
        _ => {}
    }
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
    if b.rsn {
        vap.own_ie = own_ie(vap.akm, &b);
        vap.mfp = b.sec.mfp && vap.own_ie[20] & 0x80 != 0;
        f.extend_from_slice(&vap.own_ie);
    } else { vap.mfp = false; }
    tx(i, &f);
}

fn send_deauth(i: &mut Ifnet) { send_robust(i, 0x00C0, &3u16.to_le_bytes()); } // leaving

/// A management frame that is encrypted where that was agreed.
fn send_robust(i: &mut Ifnet, fc: u16, body: &[u8]) {
    let mac = i.mac;
    let v = i.wlan.as_mut().unwrap();
    let Some(bssid) = v.bss.as_ref().map(|b| b.bssid) else { return };
    let mut f = hdr(fc, &bssid, &mac, &bssid, &mut v.seq);
    match v.tk().filter(|_| v.mfp) {
        Some(tk) => { let pn = v.pn; v.pn += 1; seal(&mut f, &tk, pn, &mac, body); }
        None => f.extend_from_slice(body),
    }
    tx(i, &f);
}

/// CCMP: `f` is the header (without QoS), the encrypted body is added.
pub(crate) fn seal(f: &mut Vec<u8>, tk: &[u8; 16], pn: u64, from: &[u8; 6], body: &[u8]) {
    f[1] |= 0x40;
    f.extend_from_slice(&[pn as u8, (pn >> 8) as u8, 0, 0x20, (pn >> 16) as u8, (pn >> 24) as u8, (pn >> 32) as u8, (pn >> 40) as u8]);
    let (nonce, aad) = ccmp_nonce_aad(f, 24, false, 0, from, pn);
    f.extend_from_slice(&crypto::ccm_encrypt(tk, &nonce, &aad, body));
}

/// The MIC of BIP over a group-addressed management frame, whose MIC field
/// (the last 8 bytes) counts as zero.
pub(crate) fn bip(key: &[u8; 16], f: &[u8]) -> [u8; 8] {
    let fc = u16::from_le_bytes([f[0], f[1]]) & !0x3800;
    crypto::cmac(key, &[&fc.to_le_bytes(), &f[4..22], &f[24..f.len() - 8], &[0; 8]])[..8].try_into().unwrap()
}

/// The body of a disassociation, deauthentication or action frame, and
/// whether it surely comes from the access point.
fn open_robust(v: &mut Vap, f: &[u8], group: bool) -> Option<(Vec<u8>, bool)> {
    let a2: [u8; 6] = f[10..16].try_into().unwrap();
    if f[1] & 0x40 != 0 {
        if group || f.len() < 24 + 8 + 8 { return None; }
        let c = &f[24..32];
        let pn = c[0] as u64 | (c[1] as u64) << 8 | (c[4] as u64) << 16 | (c[5] as u64) << 24 | (c[6] as u64) << 32 | (c[7] as u64) << 40;
        let (nonce, aad) = ccmp_nonce_aad(f, 24, false, 0, &a2, pn);
        let p = crypto::ccm_decrypt(&v.tk()?, &nonce, &aad, &f[32..])?;
        if pn <= v.rx_mpn { return None; }
        v.rx_mpn = pn;
        return Some((p, true));
    }
    if group && v.mfp && f.len() >= 24 + 18 && f[f.len() - 18..f.len() - 16] == [76, 16] {
        let m = &f[f.len() - 16..];
        let ipn = (0..6).fold(0, |n, k| n | (m[2 + k] as u64) << (8 * k));
        let (id, key) = v.igtk?;
        if id != u16::from_le_bytes([m[0], m[1]]) || ipn <= v.rx_ipn || bip(&key, f) != m[8..16] { return None; }
        v.rx_ipn = ipn;
        return Some((f[24..f.len() - 18].to_vec(), true));
    }
    Some((f[24..].to_vec(), false))
}

/// "Do you still know me?": a forged frame gets the same answer as before.
fn send_query(i: &mut Ifnet) {
    let Some((id, ..)) = i.wlan.as_ref().and_then(|v| v.query) else { return };
    let b = id.to_le_bytes();
    send_robust(i, 0x00D0, &[8, 0, b[0], b[1]]);
}

/// User request: join `ssid`, optionally with a passphrase.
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
    if let Some(s) = i.driver.station() { s.join(ssid, psk.as_ref(), pass.filter(|p| p.len() < 64)); }
    let v = i.wlan.as_mut().unwrap();
    v.ssid = String::from(ssid);
    v.psk = psk; v.pass = pass.map(String::from); v.no_sae = false;
    v.bss = None; v.tries = 0; v.refused = 0;
    v.restart(0);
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
    if let Some(v) = i.wlan.as_mut() { v.restart(0); v.state = State::Init; v.bss = None; v.pass = None; v.ssid.clear(); }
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
            let Seen { state, bss, akm, refused, wpa3 } = s.state();
            let v = i.wlan.as_mut().unwrap();
            let nodes = if now >= v.scan_next { v.scan_next = now + 1000; Some((s.nodes(), s.counters())) } else { None };
            if (state == State::Run) != (v.state == State::Run) { changed.push((i.index, state == State::Run)); }
            v.state = state; v.akm = akm; v.refused = refused; v.old = !wpa3;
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
                v.restart(now + 500);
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
                            v.akm = if !b.rsn || v.psk.is_none() { Akm::Open } else if b.sec.sae && !(v.no_sae && (b.sec.psk || b.sec.psk256)) { Akm::Sae } else if b.sec.psk256 && b.sec.mfp { Akm::Psk256 } else { Akm::Psk };
                            v.sae = None;
                            v.bss = Some(b);
                            v.state = State::Auth; v.timeout = now + if v.akm == Akm::Sae { SAE_WAIT } else { 300 }; v.tries = 0;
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
                    if v.state == State::Handshake { v.refused += 1; }
                    if v.state == State::Auth && v.akm == Akm::Sae { sae_failed(i, "no answer from the access point", false); continue; }
                    v.restart(now);
                    crate::klog!("{}: association timed out, rescanning", i.name);
                    if let Some(w) = i.driver.wlan() { w.leave_bss(); }
                    continue;
                }
                v.timeout = now + if v.state == State::Auth && v.akm == Akm::Sae { SAE_WAIT } else { 400 };
                match v.state { State::Auth => send_auth(i), State::Assoc => send_assoc(i), _ => {} }
            }
            State::Run if v.query.is_some_and(|q| now >= q.1) => {
                let (id, _, times) = v.query.unwrap();
                if times < 5 { v.query = Some((id, now + 200, times + 1)); send_query(i); }
                else {
                    crate::klog!("{}: the access point does not know us any more, reconnecting", i.name);
                    v.restart(now);
                    down.push(i.index);
                    if let Some(w) = i.driver.wlan() { w.leave_bss(); }
                }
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
    let mut b = Bss { bssid, ssid: String::new(), channel: 0, rssi, rsn: false, other: "", privacy: cap & 0x10 != 0, seen: now, beacon_int: u16::from_le_bytes([body[8], body[9]]), sec: Rsn::default(), ie: Vec::new(), rsnx: Vec::new() };
    for (id, d) in ies(&body[12..]) {
        match id {
            0 => b.ssid = String::from_utf8_lossy(d).into_owned(),
            3 if !d.is_empty() => b.channel = d[0],
            61 if !d.is_empty() && b.channel == 0 => b.channel = d[0], // HT operation: primary channel
            0x30 => { b.sec = Rsn::parse(d); b.ie = d.to_vec(); }
            244 => b.rsnx = d.to_vec(),
            _ => {}
        }
    }
    b.sec.h2e = b.rsnx.first().is_some_and(|x| x & 0x20 != 0);
    b.rsn = b.sec.psk || b.sec.psk256 || b.sec.sae;
    if !b.rsn && !b.ie.is_empty() { b.other = if b.sec.owe { "OWE" } else if b.sec.eap { "WPA2-EAP" } else { "WPA2-?" }; }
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
            let group = a1[0] & 1 != 0;
            // (only what is for us, or for everybody, from our access point)
            let ours = v.bss.as_ref().is_some_and(|b| b.bssid == a2) && (group || a1 == mac);
            let (clear, sure) = if matches!(sub, 10 | 12 | 13) { if !ours { return None; } open_robust(v, f, group)? } else { (Vec::new(), false) };
            let body = if matches!(sub, 10 | 12 | 13) { &clear[..] } else { &f[24..] };
            match sub {
                5 | 8 => { // probe response / beacon
                    if let Some(mut b) = parse_bss(body, a3, rssi, now) {
                        if b.channel == 0 { b.channel = rx_ch; }
                        if v.bss.as_ref().map(|x| x.bssid == b.bssid).unwrap_or(false) { v.rssi = rssi; }
                        if let Some(e) = v.scan.iter_mut().find(|x| x.bssid == b.bssid) { *e = b; } else if v.scan.len() < 64 { v.scan.push(b); }
                    }
                }
                11 if v.state == State::Auth && a1 == mac && body.len() >= 6 => { // authentication
                    if !ours { return None; }
                    if v.akm == Akm::Sae { sae_input(i, body); return None; }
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
                        crate::klog!("{}: association rejected (status {})", i.name, status); v.no_sae |= v.akm == Akm::Sae; v.state = State::Scan; v.scan_ch = 0; v.scan_next = now + 1000;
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
                    v.replay = 0; v.ptk = None; v.gtk = None; v.igtk = None; v.query = None; v.rx_pn = [0; 17]; v.rx_gpn = 0; v.rx_ipn = 0; v.rx_mpn = 0;
                    v.snonce = [0; 32]; v.prev_snonce = [0; 32]; v.anonce = [0; 32];
                    if b.rsn && v.psk.is_some() { v.state = State::Handshake; v.timeout = now + 3000; v.tries = 0; }
                    else { v.state = State::Run; }
                    crate::klog!("{}: associated with {} \"{}\" channel {}{}", i.name, super::addr::fmt_mac(&b.bssid), b.ssid, b.channel, if b.rsn { alloc::format!(", starting {} handshake", v.akm.name()) } else { String::new() });
                    if v.state == State::Run { *link = Some(true); }
                }
                13 if sure && body.len() >= 4 && body[0] == 8 => { // SA Query
                    if body[1] == 0 { let r = [8, 1, body[2], body[3]]; send_robust(i, 0x00D0, &r); }
                    else if v.query.is_some_and(|q| q.0.to_le_bytes() == body[2..4]) { v.query = None; }
                }
                10 | 12 => { // disassoc / deauth
                    let reason = if body.len() >= 2 { u16::from_le_bytes([body[0], body[1]]) } else { 0 };
                    if v.mfp && v.ptk.is_some() && !sure {
                        // anybody can send this. "Not authenticated, not associated":
                        // it may have been restarted, so ask
                        if !group && matches!(reason, 6 | 7) && v.query.is_none() {
                            let mut r = [0u8; 2]; crate::fs::file::random_bytes(&mut r);
                            v.query = Some((u16::from_le_bytes(r), now + 200, 1));
                            send_query(i);
                        }
                        return None;
                    }
                    crate::klog!("{}: {} by AP (reason {}), reconnecting", i.name, if sub == 12 { "deauthenticated" } else { "disassociated" }, reason);
                    // (an access point says nothing about a message 2 it cannot read, and gives up)
                    if v.state == State::Handshake { v.refused += 1; }
                    v.restart(now + 500);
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
    let mgmt = f[0] & 0x0c == 0;
    nonce[0] = prio | if mgmt { 0x10 } else { 0 };
    nonce[1..7].copy_from_slice(a2);
    for k in 0..6 { nonce[7 + k] = (pn >> (8 * (5 - k))) as u8; }
    let fc = u16::from_le_bytes([f[0], f[1]]);
    let fcm = fc & !(if mgmt { 0x3800 } else { 0x3870 }) | 0x4000;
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
    if v.akm != Akm::Open && v.ptk.is_none() && etype != super::ether::ETHERTYPE_PAE { return false; } // never in the clear
    let dst: [u8; 6] = e[0..6].try_into().unwrap();
    let mut f = hdr(0x0108, &bssid, &mac, &dst, &mut v.seq); // data, ToDS
    let mut payload = Vec::with_capacity(e.len() + 8);
    payload.extend_from_slice(&LLC);
    payload.extend_from_slice(&e[12..]);
    let encrypt = v.ptk.is_some() && !(etype == super::ether::ETHERTYPE_PAE && v.state == State::Handshake);
    if encrypt {
        let pn = v.pn;
        v.pn += 1;
        let tk = v.tk().unwrap();
        seal(&mut f, &tk, pn, &mac, &payload);
    } else {
        f.extend_from_slice(&payload);
    }
    tx(i, &f)
}

// ------------------------------------------------------------ the keys

fn eapol_input(i: &mut Ifnet, p: &[u8]) {
    if p.len() < 99 || p[1] != 3 { return; }
    let mac = i.mac;
    let v = i.wlan.as_mut().unwrap();
    let Some(psk) = v.pmk() else { return };
    let akm = v.akm;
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
        let ok = |ptk: &[u8; 48]| akm.mic(&ptk[..16], &z)[..] == p[81..97];
        if pairwise {
            // message 3 answers one of our messages 2: try the current SNonce,
            // then the one before (the AP resent message 1 while ours was in flight)
            let cur = v.snonce;
            let prev = v.prev_snonce;
            if ok(&derive_ptk(akm, &psk, &bssid, &mac, &nonce, &cur)) {
            } else if prev != [0; 32] && ok(&derive_ptk(akm, &psk, &bssid, &mac, &nonce, &prev)) {
                v.snonce = prev;
            } else {
                v.refused += 1;
                crate::klog!("{}: {}: bad MIC in message 3/4 (wrong passphrase?)", i.name, akm.name());
                return;
            }
        } else if !v.ptk.is_some_and(|k| ok(&k)) { crate::klog!("{}: {}: bad MIC on a group key message", i.name, akm.name()); return; }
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
        // (the keys in use stay until message 3: anybody can send a message 1)
        let ptk = derive_ptk(akm, &psk, &bssid, &mac, &v.anonce, &v.snonce);
        let msg = eapol_key(akm, 0x0108, replay, &v.snonce, &v.own_ie, &ptk);
        // keep PTK pending until message 3 confirms it
        if v.state != State::Run { v.timeout = super::now_ms() + 3000; }
        send_eapol(i, &bssid, &msg);
    } else if pairwise && has_mic {
        // message 3/4
        let ptk = derive_ptk(akm, &psk, &bssid, &mac, &nonce, &v.snonce);
        let Some(kd) = open_keys(&ptk, info, key_data) else { return };
        // the network's elements once more, now from somebody who has the key:
        // what the beacon said must be what the access point really offers
        let b = v.bss.as_ref().unwrap();
        let (mut rsn, mut rsnx) = (&[][..], &[][..]);
        for (id, d) in ies(&kd) { match id { 0x30 if rsn.is_empty() => rsn = d, 244 => rsnx = d, _ => {} } }
        let honest = if akm == Akm::Psk { !Rsn::parse(rsn).sae || b.sec.sae } else { rsn == b.ie && rsnx == b.rsnx };
        if !honest {
            crate::klog!("{}: {}: the access point's beacons say something else than the access point (forged?)", i.name, akm.name());
            send_deauth(i);
            i.wlan.as_mut().unwrap().restart(super::now_ms() + 2000);
            if let Some(w) = i.driver.wlan() { w.leave_bss(); }
            return;
        }
        let msg = eapol_key(akm, 0x0308, replay, &[0; 32], &[], &ptk);
        send_eapol(i, &bssid, &msg);
        let v = i.wlan.as_mut().unwrap();
        // message 3 comes again when message 4 was lost: the counters of a key
        // that is in use must go on (they are the nonces)
        if v.ptk != Some(ptk) { v.ptk = Some(ptk); v.pn = 1; v.rx_pn = [0; 17]; v.rx_mpn = 0; }
        take_keys(v, &kd, &p[65..73]);
        if v.state == State::Run { return; }
        v.state = State::Run;
        v.timeout = 1; // signals "handshake completed" to to_ether
        crate::klog!("{}: {} handshake complete, CCMP keys installed{}", i.name, akm.name(), if v.mfp { ", management frames protected" } else { "" });
    } else if !pairwise && has_mic {
        // group key handshake 1/2
        let Some(ptk) = v.ptk else { return };
        let Some(kd) = open_keys(&ptk, info, key_data) else { return };
        take_keys(v, &kd, &p[65..73]);
        let msg = eapol_key(akm, 0x0300, replay, &[0; 32], &[], &ptk);
        send_eapol(i, &bssid, &msg);
    }
}

/// The key data of a message, which is encrypted.
fn open_keys(ptk: &[u8; 48], info: u16, kd: &[u8]) -> Option<Vec<u8>> {
    if info & 0x1000 == 0 { return None; }
    crypto::aes_unwrap(ptk[16..32].try_into().unwrap(), kd)
}

/// The group keys in it. `rsc`: the last number the group key was used with.
/// A key that is known already keeps its counter: old frames stay old.
fn take_keys(v: &mut Vap, kd: &[u8], rsc: &[u8]) {
    let six = |b: &[u8]| (0..6).fold(0, |n, k| n | (b[k] as u64) << (8 * k));
    for (id, d) in ies(kd) {
        if id != 0xdd || d.len() < 4 || d[..3] != [0x00, 0x0f, 0xac] { continue; }
        match d[3] {
            1 if d.len() >= 22 => { let g = Some((d[4] & 3, d[6..22].try_into().unwrap())); if v.gtk != g { v.gtk = g; v.rx_gpn = six(rsc); } }
            9 if d.len() >= 28 => { let g = Some((u16::from_le_bytes([d[4], d[5]]), d[12..28].try_into().unwrap())); if v.igtk != g { v.igtk = g; v.rx_ipn = six(&d[6..12]); } }
            _ => {}
        }
    }
}

pub(crate) fn derive_ptk(akm: Akm, pmk: &[u8; 32], aa: &[u8; 6], spa: &[u8; 6], anonce: &[u8; 32], snonce: &[u8; 32]) -> [u8; 48] {
    let mut data = Vec::with_capacity(76);
    let (a, b) = if aa < spa { (aa, spa) } else { (spa, aa) };
    data.extend_from_slice(a); data.extend_from_slice(b);
    let (x, y) = if anonce < snonce { (anonce, snonce) } else { (snonce, anonce) };
    data.extend_from_slice(x); data.extend_from_slice(y);
    let mut ptk = [0u8; 48];
    if akm.version() == 2 { crypto::prf(pmk, b"Pairwise key expansion", &data, &mut ptk); } else { crypto::kdf_sha256(pmk, b"Pairwise key expansion", &data, &mut ptk); }
    ptk
}

fn eapol_key(akm: Akm, info: u16, replay: u64, nonce: &[u8; 32], kd: &[u8], ptk: &[u8; 48]) -> Vec<u8> {
    let mut m = Vec::with_capacity(99 + kd.len());
    m.extend_from_slice(&[2, 3]);
    m.extend_from_slice(&((95 + kd.len()) as u16).to_be_bytes());
    m.push(2); // RSN key descriptor
    m.extend_from_slice(&(info | akm.version()).to_be_bytes());
    m.extend_from_slice(&0u16.to_be_bytes());
    m.extend_from_slice(&replay.to_be_bytes());
    m.extend_from_slice(nonce);
    m.extend_from_slice(&[0; 16 + 8 + 8]); // IV, RSC, reserved
    m.extend_from_slice(&[0; 16]); // MIC
    m.extend_from_slice(&(kd.len() as u16).to_be_bytes());
    m.extend_from_slice(kd);
    let mic = akm.mic(&ptk[..16], &m);
    m[81..97].copy_from_slice(&mic);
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
    if v.refused != 0 && v.state != State::Run { let _ = writeln!(s, "refused: {}", v.refused); }
    if v.old { let _ = writeln!(s, "wpa3: not with this driver"); }
    if let Some(b) = &v.bss { let _ = writeln!(s, "ssid: {}\nbssid: {}\nchannel: {}\nsecurity: {}\nsignal: {} dBm", b.ssid, super::addr::fmt_mac(&b.bssid), b.channel, if b.rsn { match v.akm { Akm::Sae => "WPA3-SAE (CCMP)", Akm::Psk256 => "WPA2-PSK-SHA256 (CCMP)", _ => "WPA2-PSK (CCMP)" } } else if b.privacy { "WEP (unsupported)" } else { "open" }, v.rssi); }
    let r = &v.rx;
    if r.data != 0 { let _ = writeln!(s, "rx: {} data frames, {} delivered; dropped: {} no key, {} wrong key id, {} decrypt failed, {} replayed, {} unencrypted, {} not LLC; {} A-MSDU",
        r.data, r.ok, r.no_key, r.keyid, r.decrypt, r.replay, r.clear, r.llc, r.amsdu); }
    if !v.counters.is_empty() { let _ = writeln!(s, "counters: {}", v.counters); }
    let _ = writeln!(s, "scan results:");
    for b in &v.scan { let _ = writeln!(s, "  {}  ch {:>3}  {:>4} dBm  {:<10} {}", super::addr::fmt_mac(&b.bssid), b.channel, b.rssi, b.security(), b.ssid); }
    s
}
