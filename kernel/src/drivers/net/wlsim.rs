//! wlsim — a simulated 802.11 radio with four built-in access points, in the
//! spirit of Linux's mac80211_hwsim and FreeBSD's wtap(4). It lets the whole
//! wireless path (scan, auth, SAE, assoc, 4-way and group handshakes,
//! CCMP, DHCP, ARP, ICMP) be exercised on machines or VMs without a radio.
//!
//! Enable with the kernel command line option `wlansim`. The radio appears
//! as `wlan0` with these networks:
//!   "FreeTNU-WPA2"  channel 6,  WPA2-PSK/CCMP, passphrase "freetnu-wifi"
//!   "FreeTNU-Open"  channel 11, open
//!   "FreeTNU-WPA3"  channel 1,  WPA3 only (hash to element, protected management
//!                   frames, wants a token first; forges deauthentications)
//!   "FreeTNU-Mixed" channel 3,  WPA2 and WPA3 (hunting and pecking)
//! Each AP is a tiny router at 192.168.77.1 (78, 79, 80) that serves DHCP,
//! answers ARP and ping, and echoes UDP on port 7.
//!
//! With the option `wlaneap` there is a fifth, "FreeTNU-EAP" (channel 9, net
//! 81), like that of a company: who comes in is for a server to say. The
//! access point and the server talk over the interface `ap0` (Port, below).
//!
//! With `wlanowe` there are networks without a password that encrypt
//! nevertheless: "FreeTNU-OWE" (channel 5, net 82) has only that, and
//! "FreeTNU-Cafe" (channel 7, net 83) is open and names its hidden twin, which
//! has it (net 84). `wlanowe=broken`: the twin sends no public key.
//!
//! With `wlanroam` there are two access points of "FreeTNU-Roam" (WPA2, net 85,
//! channels 2 and 10); the first gets weak 8 s after the station has joined it.
use crate::net::iface::NetDriver;
use crate::net::wlan::{self, crypto, sae::{owe, Sae}, Akm, WlanDriver};
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;

const PASSPHRASE: &str = "freetnu-wifi";

struct Ap {
    bssid: [u8; 6],
    ssid: &'static str,
    channel: u8,
    rsn: bool,
    /// offers SAE; `both`: and WPA2
    sae: bool,
    both: bool,
    /// asks a server (802.1X)
    eap: bool,
    owe: Owe,
    net: u8, // 192.168.<net>.0/24
    pmk: [u8; 32],
    gtk: [u8; 16],
    igtk: [u8; 16],
    ipn: u64,
    sta: Option<Sta>,
    seq: u16,
    last_beacon: u64,
    /// 1 and 2: of the network with two access points; when the first is weak
    roam: u8,
    weak_at: u64,
}

/// Enhanced Open: `Twin` is hidden, `Names` is the open network that says so.
#[derive(Clone, Copy, PartialEq)]
enum Owe { No, Yes, Twin, Names }
const ROAM: [u8; 6] = [0x02, 0x7e, 0x57, 0xa0, 0x02, 0];
const TWIN: ([u8; 6], &str) = ([0x02, 0x7e, 0x57, 0xa0, 0x01, 0x07], "_owe.FreeTNU-Cafe");

#[derive(Clone)]
struct Sta {
    mac: [u8; 6],
    state: u8, // 1 authenticated, 2 associated (handshake running), 3 keys installed
    anonce: [u8; 32],
    replay: u64,
    ptk: Option<[u8; 48]>,
    pn: u64,
    resend_at: u64,
    tries: u32,
    /// it said it speaks 802.11n: it gets aggregated frames
    ht: bool,
    akm: Akm,
    sae: Option<Sae>,
    /// when to try what the protection of management frames is for, 0: done
    forge_at: u64,
}

pub struct WlSim {
    mac: [u8; 6],
    channel: u8,
    aps: Vec<Ap>,
    rx: VecDeque<Vec<u8>>,
}

/// `ap0`, the cable between the access point and what decides for it: a
/// program with a packet socket (tests/progs/eapap.c). Frames of 802.1X go both
/// ways as they are. CONTROL: "A" (a station came), "K" and a key (let it in),
/// "R" (do not).
struct Port;
const CONTROL: [u8; 2] = [0x88, 0xb5];
static TO_SERVER: spin::Mutex<VecDeque<Vec<u8>>> = spin::Mutex::new(VecDeque::new());
static FROM_SERVER: spin::Mutex<VecDeque<Vec<u8>>> = spin::Mutex::new(VecDeque::new());
impl NetDriver for Port {
    fn transmit(&mut self, f: &[u8]) -> bool { if f.len() > 14 && (f[12..14] == [0x88, 0x8e] || f[12..14] == CONTROL) { let mut q = FROM_SERVER.lock(); if q.len() < 64 { q.push_back(f.to_vec()); } } true }
    fn receive(&mut self) -> Option<Vec<u8>> { TO_SERVER.lock().pop_front() }
    fn describe(&self) -> String { String::from("the server's side of the simulated access point FreeTNU-EAP") }
}
fn to_server(to: &[u8; 6], from: &[u8; 6], ty: [u8; 2], d: &[u8]) {
    let mut f = to.to_vec(); f.extend_from_slice(from); f.extend_from_slice(&ty); f.extend_from_slice(d);
    let mut q = TO_SERVER.lock();
    if q.len() < 64 { q.push_back(f); }
}

const RSN_IE: [u8; 22] = [0x30, 20, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 2, 0, 0];
const TOKEN: &[u8] = b"wlsim-token-0123";
/// 802.11n and WMM, as the WPA2 access point announces them.
fn ht_ies(channel: u8) -> Vec<u8> {
    let mut b = Vec::with_capacity(80);
    // HT capabilities: 20 MHz, short guard interval, one stream (MCS 0-7)
    b.extend_from_slice(&[45, 26, 0x20, 0x00, 0x17, 0xff]); b.extend_from_slice(&[0; 22]);
    // HT operation: the primary channel, no 40 MHz, nothing required
    b.extend_from_slice(&[61, 22, channel]); b.extend_from_slice(&[0; 21]);
    // WMM parameters: AIFSN, contention window, burst for each category
    b.extend_from_slice(&[221, 24, 0x00, 0x50, 0xf2, 2, 1, 1, 0, 0]);
    b.extend_from_slice(&[0x03, 0xa4, 0, 0, 0x27, 0xa4, 0, 0, 0x42, 0x43, 0x5e, 0, 0x62, 0x32, 0x2f, 0]);
    b
}
const LLC: [u8; 6] = [0xAA, 0xAA, 0x03, 0, 0, 0];

const EAP_BSSID: [u8; 6] = [0x02, 0x7e, 0x57, 0xa0, 0x00, 0x09];

/// `ap0`, once the radio is there.
fn attach_port() {
    if crate::cmdline_arg("wlaneap").is_none() { return; }
    crate::net::with(|n| {
        if n.ifs.iter().any(|i| i.name == "ap0") { return; }
        let idx = n.attach(crate::net::iface::Ifnet::new("ap0", EAP_BSSID, 1500, 0, alloc::boxed::Box::new(Port)));
        if crate::net::up_at_once() { n.set_up(idx, true); }
    });
    crate::net::sysfs::sync();
}

pub fn attach() -> (WlSim, [u8; 6]) {
    let mut r = [0u8; 48];
    crate::fs::file::random_bytes(&mut r);
    let mac = [0x02, 0x7e, 0x57, r[0], r[1], r[2]];
    let mut pmk = [0u8; 32];
    crypto::pbkdf2_sha1(PASSPHRASE.as_bytes(), b"FreeTNU-WPA2", 4096, &mut pmk);
    let mut mixed = [0u8; 32];
    crypto::pbkdf2_sha1(PASSPHRASE.as_bytes(), b"FreeTNU-Mixed", 4096, &mut mixed);
    let (mut gtk, mut igtk) = ([0u8; 16], [0u8; 16]);
    gtk.copy_from_slice(&r[16..32]); igtk.copy_from_slice(&r[32..48]);
    let mut aps = alloc::vec![
        Ap { bssid: [0x02, 0x7e, 0x57, 0xa0, 0x00, 0x06], ssid: "FreeTNU-WPA2", channel: 6, rsn: true, sae: false, both: false, eap: false, owe: Owe::No, net: 77, pmk, gtk, igtk, ipn: 0, sta: None, seq: 0, last_beacon: 0, roam: 0, weak_at: 0 },
        Ap { bssid: [0x02, 0x7e, 0x57, 0xa0, 0x00, 0x0b], ssid: "FreeTNU-Open", channel: 11, rsn: false, sae: false, both: false, eap: false, owe: Owe::No, net: 78, pmk: [0; 32], gtk: [0; 16], igtk, ipn: 0, sta: None, seq: 0, last_beacon: 0, roam: 0, weak_at: 0 },
        Ap { bssid: [0x02, 0x7e, 0x57, 0xa0, 0x00, 0x01], ssid: "FreeTNU-WPA3", channel: 1, rsn: true, sae: true, both: false, eap: false, owe: Owe::No, net: 79, pmk: [0; 32], gtk, igtk, ipn: 0, sta: None, seq: 0, last_beacon: 0, roam: 0, weak_at: 0 },
        Ap { bssid: [0x02, 0x7e, 0x57, 0xa0, 0x00, 0x03], ssid: "FreeTNU-Mixed", channel: 3, rsn: true, sae: true, both: true, eap: false, owe: Owe::No, net: 80, pmk: mixed, gtk, igtk, ipn: 0, sta: None, seq: 0, last_beacon: 0, roam: 0, weak_at: 0 },
    ];
    if crate::cmdline_arg("wlaneap").is_some() {
        aps.push(Ap { bssid: EAP_BSSID, ssid: "FreeTNU-EAP", channel: 9, rsn: true, sae: false, both: false, eap: true, owe: Owe::No, net: 81, pmk: [0; 32], gtk, igtk, ipn: 0, sta: None, seq: 0, last_beacon: 0, roam: 0, weak_at: 0 });
    }
    if crate::cmdline_arg("wlanowe").is_some() {
        for (bssid, ssid, channel, net, owe) in [([0x02, 0x7e, 0x57, 0xa0, 0x00, 0x05], "FreeTNU-OWE", 5, 82, Owe::Yes), ([0x02, 0x7e, 0x57, 0xa0, 0x00, 0x07], "FreeTNU-Cafe", 7, 83, Owe::Names), (TWIN.0, TWIN.1, 7, 84, Owe::Twin)] {
            aps.push(Ap { bssid, ssid, channel, rsn: owe != Owe::Names, sae: false, both: false, eap: false, owe, net, pmk: [0; 32], gtk, igtk, ipn: 0, sta: None, seq: 0, last_beacon: 0, roam: 0, weak_at: 0 });
        }
    }
    if crate::cmdline_arg("wlanroam").is_some() {
        let mut roam = [0u8; 32];
        crypto::pbkdf2_sha1(PASSPHRASE.as_bytes(), b"FreeTNU-Roam", 4096, &mut roam);
        for (i, channel) in [(1u8, 2), (2, 10)] {
            aps.push(Ap { bssid: [ROAM[0], ROAM[1], ROAM[2], ROAM[3], ROAM[4], i], ssid: "FreeTNU-Roam", channel, rsn: true, sae: false, both: false, eap: false, owe: Owe::No, net: 85, pmk: roam, gtk, igtk, ipn: 0, sta: None, seq: 0, last_beacon: 0, roam: i, weak_at: 0 });
        }
    }
    (WlSim { mac, channel: 1, aps, rx: VecDeque::new() }, mac)
}

fn hdr(fc: u16, a1: &[u8; 6], a2: &[u8; 6], a3: &[u8; 6], seq: &mut u16) -> Vec<u8> {
    let mut f = Vec::with_capacity(96);
    f.extend_from_slice(&fc.to_le_bytes());
    f.extend_from_slice(&[0, 0]);
    f.extend_from_slice(a1); f.extend_from_slice(a2); f.extend_from_slice(a3);
    *seq = seq.wrapping_add(1) & 0x0fff;
    f.extend_from_slice(&(*seq << 4).to_le_bytes());
    f
}

fn csum(data: &[u8]) -> u16 {
    let mut s: u32 = 0;
    for c in data.chunks(2) { s += (c[0] as u32) << 8 | if c.len() > 1 { c[1] as u32 } else { 0 }; }
    while s >> 16 != 0 { s = (s & 0xffff) + (s >> 16); }
    !(s as u16)
}

fn ipv4(src: [u8; 4], dst: [u8; 4], proto: u8, payload: &[u8]) -> Vec<u8> {
    let mut p = Vec::with_capacity(20 + payload.len());
    p.extend_from_slice(&[0x45, 0]);
    p.extend_from_slice(&((20 + payload.len()) as u16).to_be_bytes());
    p.extend_from_slice(&[0, 0, 0x40, 0, 64, proto, 0, 0]);
    p.extend_from_slice(&src); p.extend_from_slice(&dst);
    let c = csum(&p);
    p[10..12].copy_from_slice(&c.to_be_bytes());
    p.extend_from_slice(payload);
    p
}

fn udp(src: [u8; 4], dst: [u8; 4], sport: u16, dport: u16, data: &[u8]) -> Vec<u8> {
    let mut u = Vec::with_capacity(8 + data.len());
    u.extend_from_slice(&sport.to_be_bytes()); u.extend_from_slice(&dport.to_be_bytes());
    u.extend_from_slice(&((8 + data.len()) as u16).to_be_bytes()); u.extend_from_slice(&[0, 0]);
    u.extend_from_slice(data);
    let mut ph = Vec::new();
    ph.extend_from_slice(&src); ph.extend_from_slice(&dst); ph.extend_from_slice(&[0, 17]);
    ph.extend_from_slice(&(u.len() as u16).to_be_bytes()); ph.extend_from_slice(&u);
    let c = csum(&ph);
    u[6..8].copy_from_slice(&(if c == 0 { 0xffff } else { c }).to_be_bytes());
    ipv4(src, dst, 17, &u)
}

impl Ap {
    fn ip(&self) -> [u8; 4] { [192, 168, self.net, 1] }
    fn lease(&self) -> [u8; 4] { [192, 168, self.net, 100] }

    /// Who the machines behind it are: the same behind both of one network.
    fn gateway(&self) -> [u8; 6] { if self.roam != 0 { ROAM } else { self.bssid } }
    fn dbm(&self) -> i32 { match self.roam { 0 => -48, 1 if self.weak_at != 0 && crate::net::now_ms() > self.weak_at => -84, 1 => -42, _ => -52 } }
    fn has_owe(&self) -> bool { matches!(self.owe, Owe::Yes | Owe::Twin) }

    /// The RSN element, and RSNX where hash to element is known.
    fn ie(&self) -> Vec<u8> {
        if self.has_owe() { return alloc::vec![0x30, 26, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 18, 0xc0, 0, 0, 0, 0x00, 0x0f, 0xac, 6]; }
        // 802.1X, also with SHA-256; protected management frames if one likes
        if self.eap { return alloc::vec![0x30, 24, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4, 2, 0, 0x00, 0x0f, 0xac, 1, 0x00, 0x0f, 0xac, 5, 0, 0]; }
        if !self.sae { return RSN_IE.to_vec(); }
        let mut v = alloc::vec![0x30, 0, 1, 0, 0x00, 0x0f, 0xac, 4, 1, 0, 0x00, 0x0f, 0xac, 4];
        if self.both { v.extend_from_slice(&[2, 0, 0x00, 0x0f, 0xac, 2, 0x00, 0x0f, 0xac, 8, 0x80, 0]); } else { v.extend_from_slice(&[1, 0, 0x00, 0x0f, 0xac, 8, 0xc0, 0]); }
        v.extend_from_slice(&[0, 0, 0x00, 0x0f, 0xac, 6]);
        v[1] = v.len() as u8 - 2;
        if !self.both { v.extend_from_slice(&[244, 1, 0x20]); }
        v
    }

    /// Authentication with SAE. The answer's body.
    fn sae_auth(&mut self, sta: &[u8; 6], b: &[u8]) -> Option<Vec<u8>> {
        let (seq, status, rest) = (b[2], b[4], &b[6..]);
        if seq == 1 {
            let h2e = status == 126;
            if h2e == self.both { return None; } // hunting and pecking there, hash to element here
            if h2e && !rest.ends_with(TOKEN) { let mut r = alloc::vec![3, 0, 1, 0, 76, 0, 19, 0, 255, TOKEN.len() as u8 + 1, 93]; r.extend_from_slice(TOKEN); return Some(r); }
            let mut s = Sae::new(PASSPHRASE.as_bytes(), self.ssid.as_bytes(), h2e, &self.bssid, sta, |r| { crate::fs::file::random_bytes(r); })?;
            if let Err(e) = s.committed(rest) { crate::klog!("wlsim: {}: SAE commit refused: {:?}", self.ssid, e); return None; }
            let mut r = alloc::vec![3, 0, 1, 0, status, 0];
            r.extend_from_slice(&s.commit());
            self.sta = Some(Sta { mac: *sta, state: 0, anonce: [0; 32], replay: 0, ptk: None, pn: 1, resend_at: 0, tries: 0, ht: false, akm: Akm::Sae, sae: Some(s), forge_at: 0 });
            return Some(r);
        }
        let ssid = self.ssid;
        let st = self.sta.as_mut().filter(|s| s.mac == *sta)?;
        let s = st.sae.as_mut()?;
        if !s.confirmed(rest) { crate::klog!("wlsim: {}: SAE confirm refused (wrong passphrase)", ssid); return Some(alloc::vec![3, 0, 2, 0, 15, 0]); }
        st.state = 1;
        let mut r = alloc::vec![3, 0, 2, 0, 0, 0];
        r.extend_from_slice(&s.confirm());
        Some(r)
    }

    /// Frames of an attacker, who has no key, and a question of our own.
    fn forge(&mut self, out: &mut VecDeque<Vec<u8>>) {
        let (bssid, ssid) = (self.bssid, self.ssid);
        let Some(s) = self.sta.as_mut() else { return };
        s.forge_at = 0;
        let (mac, pn, tk) = (s.mac, s.pn, s.ptk.unwrap()[32..48].try_into().unwrap());
        s.pn += 1;
        let mut f = hdr(0x00C0, &mac, &bssid, &bssid, &mut self.seq); f.extend_from_slice(&[7, 0]); out.push_back(f);
        let mut f = hdr(0x00C0, &[0xff; 6], &bssid, &bssid, &mut self.seq); f.extend_from_slice(&[3, 0]); out.push_back(f);
        self.ipn += 1;
        let mut f = hdr(0x00C0, &[0xff; 6], &bssid, &bssid, &mut self.seq); f.extend_from_slice(&[3, 0, 76, 16, 4, 0, self.ipn as u8, 0, 0, 0, 0, 0, 1, 2, 3, 4, 5, 6, 7, 8]); out.push_back(f);
        let mut f = hdr(0x00D0, &mac, &bssid, &bssid, &mut self.seq); wlan::seal(&mut f, &tk, pn, &bssid, &[8, 0, 0x34, 0x12]); out.push_back(f);
        crate::klog!("wlsim: {}: three forged deauthentications and an SA query sent", ssid);
    }

    fn mgmt_body(&self, probe: bool) -> Vec<u8> {
        let mut b = Vec::with_capacity(64);
        let ts = crate::net::now_ms() * 1000;
        b.extend_from_slice(&ts.to_le_bytes());
        b.extend_from_slice(&100u16.to_le_bytes());
        let cap: u16 = 0x0001 | if self.rsn { 0x0010 } else { 0 } | 0x0400;
        b.extend_from_slice(&cap.to_le_bytes());
        let ssid = if self.owe == Owe::Twin && !probe { "" } else { self.ssid };
        b.push(0); b.push(ssid.len() as u8); b.extend_from_slice(ssid.as_bytes());
        b.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24]);
        b.extend_from_slice(&[3, 1, self.channel]);
        if self.rsn { b.extend_from_slice(&self.ie()); b.extend_from_slice(&ht_ies(self.channel)); }
        if self.owe == Owe::Names {
            b.extend_from_slice(&[0xdd, 11 + TWIN.1.len() as u8, 0x50, 0x6f, 0x9a, 0x1c]); b.extend_from_slice(&TWIN.0);
            b.push(TWIN.1.len() as u8); b.extend_from_slice(TWIN.1.as_bytes());
        }
        b
    }

    fn eapol_frame(&mut self, sta: &[u8; 6], body: &[u8], encrypt_tk: Option<([u8; 16], u64)>) -> Vec<u8> {
        let mut payload = LLC.to_vec();
        payload.extend_from_slice(&0x888eu16.to_be_bytes());
        payload.extend_from_slice(body);
        self.data_frame(sta, &self.bssid.clone(), payload, encrypt_tk)
    }

    /// FromDS data frame to the station (LLC payload already built).
    fn data_frame(&mut self, sta: &[u8; 6], src: &[u8; 6], payload: Vec<u8>, key: Option<([u8; 16], u64)>) -> Vec<u8> {
        let bssid = self.bssid;
        let eapol = payload.len() >= 8 && payload[6..8] == [0x88, 0x8e];
        let mut f = hdr(0x0208, sta, &bssid, src, &mut self.seq);
        // like a Wi-Fi 4 or later AP: every other encrypted data frame goes out as a
        // QoS frame (TID 5) carrying a one-subframe A-MSDU
        let amsdu = key.is_some() && !eapol && self.sta.as_ref().is_some_and(|s| s.ht) && self.seq & 1 == 1;
        let mut payload = payload;
        if amsdu {
            f[0] = 0x88; // QoS data
            f.extend_from_slice(&[0x80 | 5, 0]); // A-MSDU present, TID 5
            let mut a = Vec::with_capacity(payload.len() + 16);
            a.extend_from_slice(sta); a.extend_from_slice(src);
            a.extend_from_slice(&(payload.len() as u16).to_be_bytes());
            a.extend_from_slice(&payload);
            payload = a;
        }
        let hl = f.len();
        match key {
            Some((tk, pn)) => {
                f[1] |= 0x40;
                f.extend_from_slice(&[pn as u8, (pn >> 8) as u8, 0, 0x20, (pn >> 16) as u8, (pn >> 24) as u8, (pn >> 32) as u8, (pn >> 40) as u8]);
                let (nonce, aad) = wlan::ccmp_nonce_aad(&f, hl, amsdu, if amsdu { 5 } else { 0 }, &bssid, pn);
                f.extend_from_slice(&crypto::ccm_encrypt(&tk, &nonce, &aad, &payload));
            }
            None => f.extend_from_slice(&payload),
        }
        f
    }

    fn eapol_key(&self, akm: Akm, info: u16, replay: u64, nonce: &[u8; 32], kd: &[u8], kck: Option<&[u8]>) -> Vec<u8> {
        let mut m = Vec::with_capacity(99 + kd.len());
        m.extend_from_slice(&[2, 3]);
        m.extend_from_slice(&((95 + kd.len()) as u16).to_be_bytes());
        m.push(2);
        m.extend_from_slice(&(info | akm.version()).to_be_bytes());
        m.extend_from_slice(&16u16.to_be_bytes());
        m.extend_from_slice(&replay.to_be_bytes());
        m.extend_from_slice(nonce);
        m.extend_from_slice(&[0; 16 + 8 + 8 + 16]);
        m.extend_from_slice(&(kd.len() as u16).to_be_bytes());
        m.extend_from_slice(kd);
        if let Some(k) = kck {
            let mic = akm.mic(k, &m);
            m[81..97].copy_from_slice(&mic);
        }
        m
    }

    fn msg1(&mut self, out: &mut VecDeque<Vec<u8>>) {
        let Some(mut s) = self.sta.clone() else { return };
        s.replay += 1;
        let m = self.eapol_key(s.akm, 0x0088, s.replay, &s.anonce, &[], None);
        s.resend_at = crate::net::now_ms() + 1000;
        let mac = s.mac;
        self.sta = Some(s);
        let f = self.eapol_frame(&mac, &m, None);
        out.push_back(f);
    }

    fn handle_eapol(&mut self, p: &[u8], out: &mut VecDeque<Vec<u8>>) {
        let Some(mut s) = self.sta.clone() else { return };
        if self.eap && p.len() >= 4 && p[1] != 3 { to_server(&self.bssid, &s.mac, [0x88, 0x8e], p); return; }
        if p.len() < 99 { return; }
        let info = u16::from_be_bytes([p[5], p[6]]);
        let replay = u64::from_be_bytes(p[9..17].try_into().unwrap());
        if replay != s.replay || info & 0x0100 == 0 { return; }
        let snonce: [u8; 32] = p[17..49].try_into().unwrap();
        let akm = s.akm;
        let pmk = s.sae.as_ref().map_or(self.pmk, |s| s.pmk());
        let ptk = match s.ptk { Some(k) if s.state == 3 || info & 0x0200 != 0 => k, _ => wlan::derive_ptk(akm, &pmk, &self.bssid, &s.mac, &s.anonce, &snonce) };
        let mut z = p.to_vec();
        for b in &mut z[81..97] { *b = 0; }
        if akm.mic(&ptk[..16], &z)[..] != p[81..97] { crate::klog!("wlsim: {}: bad EAPOL MIC from station (wrong passphrase)", self.ssid); return; }
        if info & 0x0200 == 0 {
            // message 2/4 → send 3/4 with the RSN IE and the wrapped GTK
            s.ptk = Some(ptk);
            s.replay += 1;
            let mut kd = self.ie();
            kd.extend_from_slice(&[0xdd, 22, 0x00, 0x0f, 0xac, 0x01, 0x01, 0x00]);
            kd.extend_from_slice(&self.gtk);
            if self.sae || self.has_owe() { kd.extend_from_slice(&[0xdd, 28, 0x00, 0x0f, 0xac, 0x09, 4, 0]); kd.extend_from_slice(&self.ipn.to_le_bytes()[..6]); kd.extend_from_slice(&self.igtk); }
            if kd.len() % 8 != 0 { kd.push(0xdd); while kd.len() % 8 != 0 { kd.push(0); } }
            let mut kek = [0u8; 16];
            kek.copy_from_slice(&ptk[16..32]);
            let wrapped = crypto::aes_wrap(&kek, &kd);
            let m = self.eapol_key(akm, 0x13C8, s.replay, &s.anonce, &wrapped, Some(&ptk[..16]));
            s.resend_at = crate::net::now_ms() + 1000;
            let mac = s.mac;
            self.sta = Some(s);
            let f = self.eapol_frame(&mac, &m, None);
            out.push_back(f);
        } else {
            // message 4/4: keys installed on both sides
            s.state = 3;
            s.resend_at = 0;
            crate::klog!("wlsim: {}: station {} completed the {} 4-way handshake", self.ssid, crate::net::addr::fmt_mac(&s.mac), akm.name());
            if akm == Akm::Sae && !self.both { s.forge_at = crate::net::now_ms() + 2000; }
            self.sta = Some(s);
        }
    }

    /// An IPv4/ARP packet (Ethernet type + payload) sent by the station.
    fn handle_l3(&mut self, sta: [u8; 6], etype: u16, p: &[u8]) -> Option<(u16, Vec<u8>)> {
        let me = self.ip();
        match etype {
            0x0806 if p.len() >= 28 && p[7] == 1 && p[24..28] == me => {
                let mut r = p[..28].to_vec();
                r[7] = 2;
                r[8..14].copy_from_slice(&self.gateway()); r[14..18].copy_from_slice(&me);
                r[18..24].copy_from_slice(&sta); r[24..28].copy_from_slice(&p[14..18]);
                Some((0x0806, r))
            }
            0x0800 if p.len() >= 20 => {
                let hl = ((p[0] & 15) as usize) * 4;
                let total = (u16::from_be_bytes([p[2], p[3]]) as usize).min(p.len());
                if total < hl { return None; }
                let src: [u8; 4] = p[12..16].try_into().unwrap();
                let dst: [u8; 4] = p[16..20].try_into().unwrap();
                let body = &p[hl..total];
                match p[9] {
                    1 if dst == me && body.len() >= 8 && body[0] == 8 => {
                        let mut r = body.to_vec();
                        r[0] = 0; r[2] = 0; r[3] = 0;
                        let c = csum(&r);
                        r[2..4].copy_from_slice(&c.to_be_bytes());
                        Some((0x0800, ipv4(me, src, 1, &r)))
                    }
                    17 if body.len() >= 8 => {
                        let sport = u16::from_be_bytes([body[0], body[1]]);
                        let dport = u16::from_be_bytes([body[2], body[3]]);
                        let data = &body[8..];
                        if dport == 67 { return self.dhcp(sta, data).map(|r| (0x0800, r)); }
                        if dport == 7 && dst == me { return Some((0x0800, udp(me, src, 7, sport, data))); }
                        None
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    fn dhcp(&self, sta: [u8; 6], d: &[u8]) -> Option<Vec<u8>> {
        if d.len() < 240 || d[0] != 1 || d[236..240] != [99, 130, 83, 99] { return None; }
        let mut kind = 0;
        let mut p = 240;
        while p + 1 < d.len() && d[p] != 255 {
            if d[p] == 0 { p += 1; continue; }
            let l = d[p + 1] as usize;
            if d[p] == 53 && l >= 1 && p + 2 < d.len() { kind = d[p + 2]; }
            p += 2 + l;
        }
        let reply = match kind { 1 => 2, 3 => 5, _ => return None };
        let mut r = alloc::vec![0u8; 240];
        r[0] = 2; r[1] = 1; r[2] = 6;
        r[4..8].copy_from_slice(&d[4..8]);          // xid
        r[10..12].copy_from_slice(&d[10..12]);      // flags
        r[16..20].copy_from_slice(&self.lease());   // yiaddr
        r[20..24].copy_from_slice(&self.ip());      // siaddr
        r[28..34].copy_from_slice(&sta);            // chaddr
        r[236..240].copy_from_slice(&[99, 130, 83, 99]);
        let me = self.ip();
        r.extend_from_slice(&[53, 1, reply]);
        r.extend_from_slice(&[54, 4]); r.extend_from_slice(&me);
        r.extend_from_slice(&[51, 4, 0, 0, 0x0e, 0x10]);
        r.extend_from_slice(&[1, 4, 255, 255, 255, 0]);
        r.extend_from_slice(&[3, 4]); r.extend_from_slice(&me);
        r.extend_from_slice(&[6, 4]); r.extend_from_slice(&me);
        r.extend_from_slice(&[15, 7]); r.extend_from_slice(b"wlansim");
        r.push(255);
        Some(udp(me, [255, 255, 255, 255], 67, 68, &r))
    }
}

impl WlSim {
    fn ap_on_channel(&mut self, bssid: Option<&[u8; 6]>) -> Option<usize> {
        let ch = self.channel;
        self.aps.iter().position(|a| a.channel == ch && bssid.map(|b| *b == a.bssid).unwrap_or(true))
    }

    fn handle(&mut self, f: &[u8]) {
        if f.len() < 24 { return; }
        let fc = u16::from_le_bytes([f[0], f[1]]);
        let (ftype, sub) = ((fc >> 2) & 3, (fc >> 4) & 0xf);
        let a1: [u8; 6] = f[4..10].try_into().unwrap();
        let a2: [u8; 6] = f[10..16].try_into().unwrap();
        let a3: [u8; 6] = f[16..22].try_into().unwrap();
        let now = crate::net::now_ms();
        let mut out = VecDeque::new();
        match (ftype, sub) {
            (0, 4) => { // probe request: every AP on this channel answers
                let ch = self.channel;
                for ap in self.aps.iter_mut().filter(|a| a.channel == ch) {
                    let mut ssid = "";
                    for (id, d) in wlan::ies(&f[24..]) { if id == 0 { ssid = core::str::from_utf8(d).unwrap_or(""); } }
                    if !ssid.is_empty() && ssid != ap.ssid || ssid.is_empty() && ap.owe == Owe::Twin { continue; }
                    let bssid = ap.bssid;
                    let mut r = hdr(0x0050, &a2, &bssid, &bssid, &mut ap.seq);
                    r.extend_from_slice(&ap.mgmt_body(true));
                    out.push_back(r);
                }
            }
            (0, 11) => { // authentication
                if let Some(k) = self.ap_on_channel(Some(&a1)) {
                    let ap = &mut self.aps[k];
                    if f.len() < 30 { return; }
                    if ap.sae && f[24] == 3 {
                        if let Some(b) = ap.sae_auth(&a2, &f[24..]) {
                            let bssid = ap.bssid;
                            let mut r = hdr(0x00B0, &a2, &bssid, &bssid, &mut ap.seq);
                            r.extend_from_slice(&b);
                            self.rx.push_back(r);
                        }
                        return;
                    }
                    if f[24] != 0 || ap.sae && !ap.both { return; }
                    ap.sta = Some(Sta { mac: a2, state: 1, anonce: [0; 32], replay: 0, ptk: None, pn: 1, resend_at: 0, tries: 0, ht: false, akm: Akm::Psk, sae: None, forge_at: 0 });
                    let bssid = ap.bssid;
                    let mut r = hdr(0x00B0, &a2, &bssid, &bssid, &mut ap.seq);
                    r.extend_from_slice(&[0, 0, 2, 0, 0, 0]);
                    out.push_back(r);
                }
            }
            (0, 0) | (0, 2) => { // (re)association request
                if let Some(k) = self.ap_on_channel(Some(&a1)) {
                    let ap = &mut self.aps[k];
                    if ap.sta.as_ref().map(|s| s.mac != a2 || s.state == 0).unwrap_or(true) { return; }
                    if ap.roam != 0 && ap.weak_at == 0 { ap.weak_at = crate::net::now_ms() + 8000; }
                    let bssid = ap.bssid;
                    let mut r = hdr(if sub == 0 { 0x0010 } else { 0x0030 }, &a2, &bssid, &bssid, &mut ap.seq);
                    r.extend_from_slice(&[0x01, 0x04, 0, 0, 0x01, 0xc0]); // cap, status 0, AID 1
                    r.extend_from_slice(&[1, 8, 0x82, 0x84, 0x8b, 0x96, 0x0c, 0x12, 0x18, 0x24]);
                    let ht = ap.rsn && wlan::ies(f.get(if sub == 0 { 28 } else { 34 }..).unwrap_or(&[])).iter().any(|(id, _)| *id == 45);
                    if ht { r.extend_from_slice(&ht_ies(ap.channel)); }
                    if let Some(s) = ap.sta.as_mut() { s.ht = ht; }
                    if ap.has_owe() {
                        let theirs = wlan::ies(f.get(if sub == 0 { 28 } else { 34 }..).unwrap_or(&[])).iter().find(|(id, d)| *id == 255 && d.len() == 35 && d[..3] == [32, 19, 0]).map(|(_, d)| <[u8; 32]>::try_from(&d[3..]).unwrap());
                        let (secret, ours) = owe::new();
                        let Some(k) = theirs.and_then(|t| owe::key(&secret, &t, &ours, true)) else { crate::klog!("wlsim: {}: no public key in the association request", ap.ssid); return };
                        ap.pmk = k;
                        if let Some(s) = ap.sta.as_mut() { s.akm = Akm::Owe; }
                        if !(ap.owe == Owe::Twin && crate::cmdline_arg("wlanowe") == Some("broken")) { r.extend_from_slice(&[255, 35, 32, 19, 0]); r.extend_from_slice(&ours); }
                    }
                    out.push_back(r);
                    crate::klog!("wlsim: {}: station {} associated", ap.ssid, crate::net::addr::fmt_mac(&a2));
                    if ap.rsn {
                        let mut an = [0u8; 32];
                        crate::fs::file::random_bytes(&mut an);
                        let eap = ap.eap;
                        // the last of the suites that it chose
                        let sha256 = wlan::ies(f.get(if sub == 0 { 28 } else { 34 }..).unwrap_or(&[])).iter().any(|(id, d)| *id == 0x30 && d.get(14..18) == Some(&[0x00, 0x0f, 0xac, 5]));
                        if let Some(s) = ap.sta.as_mut() { s.state = 2; s.anonce = an; s.replay = 0; s.ptk = None; s.tries = 0; if eap { s.akm = if sha256 { Akm::Eap256 } else { Akm::Eap }; s.resend_at = 0; } }
                        if eap { to_server(&bssid, &a2, CONTROL, b"A"); } else { ap.msg1(&mut out); }
                    } else if let Some(s) = ap.sta.as_mut() { s.state = 3; }
                }
            }
            (0, 10) | (0, 12) | (0, 13) => { // disassoc / deauth / action from the station
                let Some(ap) = self.aps.iter_mut().find(|a| a.bssid == a1) else { return };
                let Some(s) = ap.sta.as_mut().filter(|s| s.mac == a2) else { return };
                let sealed = matches!(s.akm, Akm::Sae | Akm::Owe) && s.state == 3;
                let body = if fc & 0x4000 != 0 && s.ptk.is_some() && f.len() > 40 {
                    let c = &f[24..32];
                    let pn = c[0] as u64 | (c[1] as u64) << 8 | (c[4] as u64) << 16 | (c[5] as u64) << 24;
                    let (nonce, aad) = wlan::ccmp_nonce_aad(f, 24, false, 0, &a2, pn);
                    let Some(p) = crypto::ccm_decrypt(s.ptk.unwrap()[32..48].try_into().unwrap(), &nonce, &aad, &f[32..]) else { crate::klog!("wlsim: {}: management frame cannot be decrypted", ap.ssid); return };
                    p
                } else if sealed { crate::klog!("wlsim: {}: unprotected management frame from the station", ap.ssid); return } else { f[24..].to_vec() };
                if sub != 13 { crate::klog!("wlsim: {}: the station leaves{}", ap.ssid, if sealed { ", protected" } else { "" }); ap.sta = None; return; }
                if body.len() < 4 || body[0] != 8 { return; }
                if body[1] == 1 { crate::klog!("wlsim: {}: the station answered the SA query {:02x}{:02x}", ap.ssid, body[3], body[2]); return; }
                let (tk, pn, bssid) = (s.ptk.unwrap()[32..48].try_into().unwrap(), s.pn, ap.bssid);
                s.pn += 1;
                let mut r = hdr(0x00D0, &a2, &bssid, &bssid, &mut ap.seq);
                wlan::seal(&mut r, &tk, pn, &bssid, &[8, 1, body[2], body[3]]);
                crate::klog!("wlsim: {}: the station asked whether it is still known: yes", ap.ssid);
                out.push_back(r);
            }
            (2, _) if fc & 0x0300 == 0x0100 => { // ToDS data
                let Some(k) = self.aps.iter().position(|a| a.bssid == a1) else { return };
                if self.aps[k].channel != self.channel { crate::klog!("wlsim: {}: data on channel {}", self.aps[k].ssid, self.channel); return; }
                let ap = &mut self.aps[k];
                let Some(sta) = ap.sta.clone() else { return };
                if sta.mac != a2 { return; }
                let qos = sub & 8 != 0;
                let hl = if qos { 26 } else { 24 };
                if sub & 4 != 0 || f.len() < hl + 8 { return; }
                let payload = if fc & 0x4000 != 0 {
                    let Some(ptk) = sta.ptk.filter(|_| sta.state == 3) else { return };
                    let c = &f[hl..hl + 8];
                    let pn = c[0] as u64 | (c[1] as u64) << 8 | (c[4] as u64) << 16 | (c[5] as u64) << 24 | (c[6] as u64) << 32 | (c[7] as u64) << 40;
                    let mut tk = [0u8; 16];
                    tk.copy_from_slice(&ptk[32..48]);
                    let (nonce, aad) = wlan::ccmp_nonce_aad(f, hl, qos, if qos { f[24] & 15 } else { 0 }, &a2, pn);
                    match crypto::ccm_decrypt(&tk, &nonce, &aad, &f[hl + 8..]) { Some(p) => p, None => { crate::klog!("wlsim: CCMP decrypt failed"); return; } }
                } else { f[hl..].to_vec() };
                if payload.len() < 8 || payload[..6] != LLC { return; }
                let etype = u16::from_be_bytes([payload[6], payload[7]]);
                if etype == 0x888e { ap.handle_eapol(&payload[8..], &mut out); }
                else {
                    if ap.rsn && fc & 0x4000 == 0 { return; } // plaintext data on a WPA2 network
                    if let Some((et, reply)) = ap.handle_l3(a2, etype, &payload[8..]) {
                        let mut llc = LLC.to_vec();
                        llc.extend_from_slice(&et.to_be_bytes());
                        llc.extend_from_slice(&reply);
                        let key = if ap.rsn {
                            let s = ap.sta.as_mut().unwrap();
                            let pn = s.pn; s.pn += 1;
                            let mut tk = [0u8; 16];
                            tk.copy_from_slice(&s.ptk.unwrap()[32..48]);
                            Some((tk, pn))
                        } else { None };
                        let from = ap.gateway();
                        let r = ap.data_frame(&a2, &from, llc, key);
                        out.push_back(r);
                    }
                }
                let _ = a3;
            }
            _ => {}
        }
        let _ = now;
        self.rx.extend(out);
    }

    fn tick(&mut self) {
        let now = crate::net::now_ms();
        let ch = self.channel;
        let mut out = VecDeque::new();
        if let Some(ap) = self.aps.iter_mut().find(|a| a.eap) {
            while let Some(f) = FROM_SERVER.lock().pop_front() {
                let Some(mac) = ap.sta.as_ref().map(|s| s.mac) else { continue };
                if f[12..14] != CONTROL { let e = ap.eapol_frame(&mac, &f[14..], None); out.push_back(e); }
                else if f[14] == b'K' && f.len() >= 47 { ap.pmk.copy_from_slice(&f[15..47]); ap.msg1(&mut out); }
                else if f[14] == b'R' {
                    let bssid = ap.bssid;
                    let mut d = hdr(0x00C0, &mac, &bssid, &bssid, &mut ap.seq); d.extend_from_slice(&[23, 0]); out.push_back(d);
                    ap.sta = None;
                    crate::klog!("wlsim: {}: the server refuses the station", ap.ssid);
                }
            }
        }
        for ap in self.aps.iter_mut() {
            if ap.channel == ch && now >= ap.last_beacon + 102 {
                ap.last_beacon = now;
                let bssid = ap.bssid;
                let mut b = hdr(0x0080, &[0xff; 6], &bssid, &bssid, &mut ap.seq);
                b.extend_from_slice(&ap.mgmt_body(false));
                out.push_back(b);
            }
            if ap.sta.as_ref().is_some_and(|s| s.forge_at != 0 && now >= s.forge_at) { ap.forge(&mut out); }
            // retransmit a lost handshake message
            let resend = ap.sta.as_ref().map(|s| s.state == 2 && s.resend_at != 0 && now >= s.resend_at).unwrap_or(false);
            if resend {
                let s = ap.sta.as_mut().unwrap();
                s.tries += 1;
                if s.tries > 4 { crate::klog!("wlsim: {}: handshake timed out", ap.ssid); ap.sta = None; continue; }
                if s.ptk.is_none() { ap.msg1(&mut out); } else { s.resend_at = 0; }
            }
        }
        if self.rx.len() < 64 { self.rx.extend(out); }
    }
}

impl NetDriver for WlSim {
    fn transmit(&mut self, frame: &[u8]) -> bool { self.handle(frame); true }
    fn receive(&mut self) -> Option<Vec<u8>> {
        if self.rx.is_empty() { self.tick(); }
        self.rx.pop_front()
    }
    fn describe(&self) -> String { String::from("wlsim simulated 802.11 radio (test APs FreeTNU-WPA2, -WPA3, -Mixed, -Open)") }
    fn wlan(&mut self) -> Option<&mut dyn WlanDriver> { Some(self) }
    fn speed_mbps(&self) -> u32 { 54 }
}

impl WlanDriver for WlSim {
    fn tx80211(&mut self, frame: &[u8]) -> bool { self.handle(frame); true }
    fn set_channel(&mut self, ch: u8) -> bool { self.channel = ch; true }
    fn channels(&self) -> Vec<u8> { (1..=13).collect() }
    fn last_rssi(&self) -> i8 { if self.channel == 6 { -48 } else { -63 } }
}

// ---- the radio of compat/bsd/freetnu/if_wlsim.c ----

static AIR: spin::Mutex<Option<WlSim>> = spin::Mutex::new(None);

/// Is it asked for (`wlansim`; `wlansim=rust` is this file's own station)?
#[no_mangle]
pub extern "C" fn freetnu_wlsim_probe(mac: *mut u8) -> i32 {
    // (wlansim=linux: for the simulated card of compat/bsd/linuxwlan, an image)
    let taken = AIR.lock().is_some();
    if taken || !crate::cmdline_arg("wlansim").is_some_and(|v| v != "rust" && (v != "linux" || crate::kmod::starting())) { return 0; }
    let (sim, m) = attach();
    unsafe { core::ptr::copy_nonoverlapping(m.as_ptr(), mac, 6); }
    *AIR.lock() = Some(sim);
    attach_port();
    1
}
#[no_mangle]
pub extern "C" fn freetnu_wlsim_tx(p: *const u8, len: usize) {
    if let Some(a) = AIR.lock().as_mut() { a.handle(unsafe { core::slice::from_raw_parts(p, len) }); }
}
/// The next frame in the air, 0: none.
#[no_mangle]
pub extern "C" fn freetnu_wlsim_rx(p: *mut u8, max: usize, dbm: *mut i32) -> usize {
    let mut air = AIR.lock();
    let Some(a) = air.as_mut() else { return 0 };
    let Some(f) = a.receive() else { return 0 };
    let n = f.len().min(max);
    let from = a.aps.iter().find(|a| f.len() >= 16 && f[10..16] == a.bssid);
    unsafe { *dbm = from.map(|a| a.dbm()).unwrap_or(-48); core::ptr::copy_nonoverlapping(f.as_ptr(), p, n); }
    n
}
#[no_mangle]
pub extern "C" fn freetnu_wlsim_channel(ch: i32) { if let Some(a) = AIR.lock().as_mut() { a.channel = ch as u8; } }
