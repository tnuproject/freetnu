//! Generic netlink with the one family that programs look for: nl80211,
//! through which `iw`, wpa_supplicant and status bars see wireless cards.
//!
//! To them this kernel is a card that does all of 802.11 itself, as many
//! have it in their firmware: a program says which network (CONNECT) and with
//! which key; scanning, association, handshake and roaming happen here. Only
//! 802.1X, where a company's server asks for a name and a password or a
//! certificate, is the program's work: wpa_supplicant talks to the server
//! with frames of its own (a packet socket) and brings the key (SET_PMK).
use super::iface::{Ifnet, IFF_UP};
use super::netlink::{attr, attr32, find, find32, msg};
use super::wlan::{self, Akm, State};
use super::NetState;
use alloc::string::String;
use alloc::vec::Vec;

const FAMILY: u16 = 0x1c;
const CTRL: u16 = 0x10;

// commands
const GET_WIPHY: u8 = 1;
const NEW_WIPHY: u8 = 3;
const GET_INTERFACE: u8 = 5;
const SET_INTERFACE: u8 = 6;
const NEW_INTERFACE: u8 = 7;
const DEL_KEY: u8 = 12;
const GET_STATION: u8 = 17;
const SET_STATION: u8 = 18;
const NEW_STATION: u8 = 19;
const REQ_SET_REG: u8 = 27;
const GET_REG: u8 = 31;
const GET_SCAN: u8 = 32;
const TRIGGER_SCAN: u8 = 33;
const NEW_SCAN_RESULTS: u8 = 34;
const SCAN_ABORTED: u8 = 35;
const CONNECT: u8 = 46;
const ROAM: u8 = 47;
const DISCONNECT: u8 = 48;
const GET_SURVEY: u8 = 50;
const SET_PMKSA: u8 = 52;
const FLUSH_PMKSA: u8 = 54;
const REGISTER_FRAME: u8 = 58;
const SET_POWER_SAVE: u8 = 61;
const GET_POWER_SAVE: u8 = 62;
const GET_PROTOCOL_FEATURES: u8 = 95;
const ABORT_SCAN: u8 = 114;
const SET_PMK: u8 = 123;
const DEL_PMK: u8 = 124;
const PORT_AUTHORIZED: u8 = 125;
/// (what it is, does it take the right to change the network)
const COMMANDS: [(u8, bool); 21] = [(GET_WIPHY, false), (GET_INTERFACE, false), (SET_INTERFACE, true), (DEL_KEY, true), (GET_STATION, false), (SET_STATION, true), (REQ_SET_REG, true), (GET_REG, false),
    (GET_SCAN, false), (TRIGGER_SCAN, true), (CONNECT, true), (DISCONNECT, true), (GET_SURVEY, false), (SET_PMKSA, true), (FLUSH_PMKSA, true), (REGISTER_FRAME, true), (SET_POWER_SAVE, true), (GET_POWER_SAVE, false),
    (GET_PROTOCOL_FEATURES, false), (SET_PMK, true), (DEL_PMK, true)];

// attributes
const A_WIPHY: u16 = 1;
const A_WIPHY_NAME: u16 = 2;
const A_IFINDEX: u16 = 3;
const A_IFNAME: u16 = 4;
const A_IFTYPE: u16 = 5;
const A_MAC: u16 = 6;
const A_STA_INFO: u16 = 21;
const A_BANDS: u16 = 22;
const A_IFTYPES: u16 = 32;
const A_ALPHA2: u16 = 33;
const A_REG_RULES: u16 = 34;
const A_FREQ: u16 = 38;
const A_MAX_SSIDS: u16 = 43;
const A_SCAN_FREQS: u16 = 44;
const A_SCAN_SSIDS: u16 = 45;
const A_GENERATION: u16 = 46;
const A_BSS: u16 = 47;
const A_COMMANDS: u16 = 50;
const A_SSID: u16 = 52;
const A_REASON: u16 = 54;
const A_MAX_SCAN_IE: u16 = 56;
const A_CIPHERS: u16 = 57;
const A_TIMED_OUT: u16 = 65;
const A_PRIVACY: u16 = 70;
const A_BY_AP: u16 = 71;
const A_STATUS: u16 = 72;
const A_AKMS: u16 = 76;
const A_PS_STATE: u16 = 93;
const A_ROAM_SUPPORT: u16 = 131;
const A_FEATURES: u16 = 143;
const A_WDEV: u16 = 153;
const A_WIDTH: u16 = 159;
const A_CENTER: u16 = 160;
const A_PROTOCOL: u16 = 173;
const A_EXT_FEATURES: u16 = 217;
const A_PMK: u16 = 254;
const A_SAE_PASSWORD: u16 = 277;

/// 00-0F-AC, the suites of IEEE 802.11.
const SUITE: u32 = 0x000f_ac00;

// groups
const G_CONFIG: u32 = 2;
const G_SCAN: u32 = 3;
const G_REG: u32 = 4;
const G_MLME: u32 = 5;
const G_VENDOR: u32 = 6;

const EINVAL: i64 = -22;
const ENODEV: i64 = -19;
const ENOENT: i64 = -2;
const EPERM: i64 = -1;
const EBUSY: i64 = -16;
const EOPNOTSUPP: i64 = -95;
const ENOTCONN: i64 = -107;
const ENETDOWN: i64 = -100;

/// What programs know of a wireless interface (Vap::nl).
#[derive(Default)]
pub struct Seen {
    /// asked for by CONNECT: a network that is lost is left, the program decides
    ours: bool,
    /// until when CONNECT waits for the network, 0: it does not
    until: u64,
    /// the access point they know of, and whether the keys are there
    at: Option<[u8; 6]>,
    open: bool,
    assocs: u32,
    /// a scan they asked for: when, and what `Vap::scans` was
    scan: Option<(u64, u32)>,
}

impl Seen {
    /// Another network, or none, is wanted from now on.
    pub fn joined(&mut self, ours: bool) { self.ours = ours; self.until = if ours { super::now_ms() + 12_000 } else { 0 }; }
}

fn nest(v: &mut Vec<u8>, ty: u16, f: impl FnOnce(&mut Vec<u8>)) { let mut b = Vec::new(); f(&mut b); attr(v, ty, &b); } // (as Linux: without the mark of a nest)
fn attr64(v: &mut Vec<u8>, ty: u16, x: u64) { attr(v, ty, &x.to_le_bytes()); }
fn text(v: &mut Vec<u8>, ty: u16, s: &str) { let mut b = Vec::from(s.as_bytes()); b.push(0); attr(v, ty, &b); }
fn list(d: &[u8], ty: u16) -> Vec<u32> { find(d, ty).unwrap_or(&[]).chunks_exact(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect() }
/// struct genlmsghdr
fn head(cmd: u8) -> Vec<u8> { alloc::vec![cmd, 1, 0, 0] }

fn mhz(b: &wlan::Bss) -> u32 { if b.freq != 0 { b.freq as u32 } else { of_channel(b.channel) } }
fn of_channel(c: u8) -> u32 { match c { 0 => 0, 14 => 2484, 1..=13 => 2407 + 5 * c as u32, _ => 5000 + 5 * c as u32 } }

fn channels(i: &mut Ifnet) -> Vec<(u16, bool)> {
    let mut v = if let Some(s) = i.driver.station() { s.channels() } else { i.driver.wlan().map(|w| w.channels()).unwrap_or_default().into_iter().map(|c| (of_channel(c) as u16, false)).collect() };
    v.sort_unstable();
    v.dedup_by_key(|c| c.0);
    v
}

fn wiphy(i: &mut Ifnet) -> Vec<u8> {
    let chans = channels(i);
    let own = i.driver.station().is_some();
    let wpa3 = i.wlan.as_ref().is_some_and(|v| !v.old);
    let mut b = head(NEW_WIPHY);
    attr32(&mut b, A_WIPHY, i.index);
    text(&mut b, A_WIPHY_NAME, &alloc::format!("phy{}", i.index));
    attr32(&mut b, A_GENERATION, 1);
    attr(&mut b, A_MAX_SSIDS, &[4]);
    attr(&mut b, A_MAX_SCAN_IE, &512u16.to_le_bytes());
    let mut ciphers = Vec::new();
    for c in [4u32, 2, 6].iter().take(if wpa3 { 3 } else { 2 }) { ciphers.extend_from_slice(&(SUITE | c).to_le_bytes()); }
    attr(&mut b, A_CIPHERS, &ciphers);
    nest(&mut b, A_IFTYPES, |b| attr(b, 2, &[]));
    nest(&mut b, A_BANDS, |b| for (band, from, to) in [(0u16, 2400, 2500), (1, 4900, 5925), (3, 5926, 7200)] {
        let in_it: Vec<_> = chans.iter().filter(|c| (from..=to).contains(&c.0)).collect();
        if in_it.is_empty() { continue; }
        nest(b, band, |b| {
            nest(b, 1, |b| for (k, c) in in_it.iter().enumerate() { nest(b, k as u16, |b| { attr32(b, 1, c.0 as u32); if c.1 { attr(b, 3, &[]); } attr32(b, 6, 2000); }); });
            let rates: &[u32] = if band == 0 { &[10, 20, 55, 110, 60, 90, 120, 180, 240, 360, 480, 540] } else { &[60, 90, 120, 180, 240, 360, 480, 540] };
            nest(b, 2, |b| for (k, r) in rates.iter().enumerate() { nest(b, k as u16, |b| attr32(b, 1, *r)); });
        });
    });
    nest(&mut b, A_COMMANDS, |b| for (k, c) in [SET_INTERFACE, TRIGGER_SCAN, CONNECT, DISCONNECT, SET_PMKSA, FLUSH_PMKSA, REGISTER_FRAME, SET_POWER_SAVE, SET_PMK].iter().enumerate() { attr32(b, k as u16 + 1, *c as u32); });
    attr32(&mut b, A_FEATURES, 0);
    attr(&mut b, A_ROAM_SUPPORT, &[]);
    // the four-way handshake is done here, with a password, SAE and (OpenBSD's
    // net80211 only) with the key that comes from 802.1X
    let mut ext = [0u8; 8];
    for f in [Some(15), own.then_some(16), wpa3.then_some(38)].into_iter().flatten() { ext[f / 8] |= 1 << (f % 8); }
    attr(&mut b, A_EXT_FEATURES, &ext);
    b
}

fn interface(i: &Ifnet) -> Vec<u8> {
    let mut b = head(NEW_INTERFACE);
    attr32(&mut b, A_IFINDEX, i.index);
    text(&mut b, A_IFNAME, &i.name);
    attr32(&mut b, A_WIPHY, i.index);
    attr32(&mut b, A_IFTYPE, 2);
    attr64(&mut b, A_WDEV, (i.index as u64) << 32 | 1);
    attr(&mut b, A_MAC, &i.mac);
    attr32(&mut b, A_GENERATION, 1);
    if let Some(at) = i.wlan.as_ref().filter(|v| there(v)).and_then(|v| v.bss.as_ref()) {
        attr(&mut b, A_SSID, at.ssid.as_bytes());
        attr32(&mut b, A_FREQ, mhz(at));
        attr32(&mut b, A_WIDTH, 1);
        attr32(&mut b, A_CENTER, mhz(at));
    }
    b
}

/// Associated, with the keys or before them.
fn there(v: &wlan::Vap) -> bool { matches!(v.state, State::Handshake | State::Run) }

fn station(i: &Ifnet) -> Option<Vec<u8>> {
    let v = i.wlan.as_ref().filter(|v| there(v))?;
    let mut b = head(NEW_STATION);
    attr32(&mut b, A_IFINDEX, i.index);
    attr(&mut b, A_MAC, &v.bss.as_ref()?.bssid);
    attr32(&mut b, A_GENERATION, 1);
    let rate = i.driver.speed_mbps() * 10;
    let st = &i.stats;
    nest(&mut b, A_STA_INFO, |b| {
        attr32(b, 1, 0);
        attr32(b, 2, st.ibytes as u32); attr32(b, 3, st.obytes as u32);
        attr64(b, 23, st.ibytes); attr64(b, 24, st.obytes);
        attr32(b, 9, st.ipackets as u32); attr32(b, 10, st.opackets as u32); attr32(b, 12, st.oerrors as u32);
        attr(b, 7, &[v.rssi as u8]); attr(b, 13, &[v.rssi as u8]);
        for k in [8, 14] { nest(b, k, |b| { attr32(b, 5, rate); if rate < 65536 { attr(b, 1, &(rate as u16).to_le_bytes()); } }); }
        // authorized, WME, authenticated, associated
        let set = if v.state == State::Run { 0xaa } else { 0xa8u32 };
        let mut f = 0xaau32.to_le_bytes().to_vec(); f.extend_from_slice(&set.to_le_bytes());
        attr(b, 17, &f);
    });
    Some(b)
}

fn results(i: &Ifnet) -> Vec<Vec<u8>> {
    let Some(v) = i.wlan.as_ref() else { return Vec::new() };
    let now = super::now_ms();
    let here = v.bss.as_ref().filter(|_| there(v)).map(|b| b.bssid);
    v.scan.iter().chain(v.bss.iter().filter(|b| there(v) && !v.scan.iter().any(|s| s.bssid == b.bssid))).map(|s| {
        let mut b = head(NEW_SCAN_RESULTS);
        attr32(&mut b, A_GENERATION, v.scans);
        attr32(&mut b, A_IFINDEX, i.index);
        attr64(&mut b, A_WDEV, (i.index as u64) << 32 | 1);
        nest(&mut b, A_BSS, |b| {
            attr(b, 1, &s.bssid);
            attr32(b, 2, mhz(s));
            attr64(b, 3, 0);
            attr(b, 4, &s.beacon_int.to_le_bytes());
            attr(b, 5, &if s.cap != 0 { s.cap } else { 1 | (s.privacy as u16) << 4 }.to_le_bytes());
            // the elements that are kept of a beacon
            let mut ie = alloc::vec![0u8, s.ssid.len().min(32) as u8];
            ie.extend_from_slice(&s.ssid.as_bytes()[..s.ssid.len().min(32)]);
            if s.channel != 0 && s.channel <= 14 { ie.extend_from_slice(&[3, 1, s.channel]); }
            for (id, d) in [(0x30, &s.ie), (244, &s.rsnx)] { if !d.is_empty() && d.len() < 256 { ie.extend_from_slice(&[id, d.len() as u8]); ie.extend_from_slice(d); } }
            attr(b, 6, &ie);
            attr32(b, 7, (s.rssi as i32 * 100) as u32);
            attr32(b, 10, now.saturating_sub(s.seen).min(u32::MAX as u64) as u32);
            if here == Some(s.bssid) { attr32(b, 9, 1); }
        });
        b
    }).collect()
}

/// The controller: which families there are.
fn control(dump: bool, m: &[u8], out: &mut Vec<(u16, Vec<u8>)>) -> Result<(), i64> {
    let a = m.get(4..).ok_or(EINVAL)?;
    if m[0] != 3 { return Err(EOPNOTSUPP); }
    let name = find(a, 2).map(|n| String::from_utf8_lossy(n).trim_end_matches('\0').into());
    let id = find(a, 1).and_then(|v| v.get(..2)).map(|v| u16::from_le_bytes([v[0], v[1]]));
    let mut any = false;
    for (n, i, top) in [("nlctrl", CTRL, 10u32), ("nl80211", FAMILY, 320)] {
        if !dump && !(name == Some(String::from(n)) || name.is_none() && id == Some(i)) { continue; }
        any = true;
        let mut b = alloc::vec![1u8, 2, 0, 0];
        attr(&mut b, 1, &i.to_le_bytes());
        text(&mut b, 2, n);
        attr32(&mut b, 3, if i == CTRL { 2 } else { 1 });
        attr32(&mut b, 4, 0);
        attr32(&mut b, 5, top);
        if i == FAMILY {
            // 1: needs a right; 2 and 4: one answer, many
            nest(&mut b, 6, |b| for (k, (c, right)) in COMMANDS.iter().enumerate() { nest(b, k as u16 + 1, |b| { attr32(b, 1, *c as u32); attr32(b, 2, 8 | if *right { 1 | 2 } else { 6 }); }); });
            nest(&mut b, 7, |b| for (k, (s, g)) in [("config", G_CONFIG), ("scan", G_SCAN), ("regulatory", G_REG), ("mlme", G_MLME), ("vendor", G_VENDOR)].iter().enumerate() { nest(b, k as u16 + 1, |b| { text(b, 1, s); attr32(b, 2, *g); }); });
        }
        out.push((CTRL, b));
    }
    if any { Ok(()) } else { Err(ENOENT) }
}

/// One request. `out`: the answers, each with its message type.
pub fn request(n: &mut NetState, ty: u16, dump: bool, m: &[u8], admin: bool, out: &mut Vec<(u16, Vec<u8>)>) -> Result<(), i64> {
    if m.len() < 4 { return Err(EINVAL); }
    if ty == CTRL { return control(dump, m, out); }
    if ty != FAMILY { return Err(ENOENT); }
    let (cmd, a) = (m[0], &m[4..]);
    if !admin && !COMMANDS.iter().any(|c| c.0 == cmd && !c.1) { return Err(if COMMANDS.iter().any(|c| c.0 == cmd) { EPERM } else { EOPNOTSUPP }); }
    // the interface, by its number, that of the card, or both in one
    let which = find32(a, A_IFINDEX).or(find32(a, A_WIPHY)).or(find(a, A_WDEV).and_then(|w| w.get(4..8)).map(|w| u32::from_le_bytes([w[0], w[1], w[2], w[3]])));
    let of = |i: &&mut Ifnet| i.wlan.is_some() && i.shown() && which.is_none_or(|w| w == i.index);
    let mut say = |b| out.push((FAMILY, b));
    match cmd {
        GET_PROTOCOL_FEATURES => { let mut b = head(cmd); attr32(&mut b, A_PROTOCOL, 0); say(b); return Ok(()); }
        GET_REG => {
            // the world: every card has the limits of its own country in itself
            let mut b = head(cmd);
            attr(&mut b, A_ALPHA2, b"00\0");
            nest(&mut b, A_REG_RULES, |b| for (k, (from, to, flags)) in [(2402u32, 2482u32, 0u32), (5170, 5250, 0), (5250, 5330, 1 << 4), (5490, 5730, 1 << 4), (5735, 5835, 0)].iter().enumerate() {
                nest(b, k as u16, |b| { attr32(b, 1, *flags); attr32(b, 2, from * 1000); attr32(b, 3, to * 1000); attr32(b, 4, 80_000); attr32(b, 5, 0); attr32(b, 6, 2000); });
            });
            say(b);
            return Ok(());
        }
        REQ_SET_REG => return Ok(()),
        GET_WIPHY | GET_INTERFACE | GET_STATION | GET_SCAN if dump => {
            for i in n.ifs.iter_mut().filter(of) {
                match cmd { GET_WIPHY => say(wiphy(i)), GET_INTERFACE => say(interface(i)), GET_STATION => { if let Some(b) = station(i) { say(b); } } _ => results(i).into_iter().for_each(&mut say) }
            }
            return Ok(());
        }
        GET_SURVEY if dump => return Ok(()),
        _ => {}
    }
    if which.is_none() { return Err(EINVAL); }
    let i = n.ifs.iter_mut().find(of).ok_or(ENODEV)?;
    let idx = i.index;
    let v = i.wlan.as_mut().ok_or(ENODEV)?;
    let done = |r: i64| if r < 0 { Err(r) } else { Ok(()) };
    match cmd {
        GET_WIPHY => say(wiphy(i)),
        GET_INTERFACE => say(interface(i)),
        GET_STATION => {
            if find(a, A_MAC).is_some_and(|m| v.bss.as_ref().is_none_or(|b| b.bssid[..] != *m)) { return Err(ENOENT); }
            say(station(i).ok_or(ENOENT)?);
        }
        SET_INTERFACE => return if find32(a, A_IFTYPE).unwrap_or(2) == 2 { Ok(()) } else { Err(EOPNOTSUPP) },
        GET_POWER_SAVE => { let mut b = head(cmd); attr32(&mut b, A_PS_STATE, 0); say(b); }
        // what the kernel does by itself, or does not need to be told
        DEL_KEY | SET_STATION | SET_PMKSA..=FLUSH_PMKSA | REGISTER_FRAME | SET_POWER_SAVE | DEL_PMK | ABORT_SCAN => {}
        TRIGGER_SCAN => {
            if v.nl.scan.is_some() { return Err(EBUSY); }
            if i.flags & IFF_UP == 0 { return Err(ENETDOWN); }
            v.nl.scan = Some((super::now_ms(), v.scans));
            let r = wlan::scan(n, idx);
            if r < 0 { if let Some(v) = n.ifp_mut(idx).and_then(|i| i.wlan.as_mut()) { v.nl.scan = None; } return Err(r); }
            let mut b = event(TRIGGER_SCAN, idx);
            for k in [A_SCAN_SSIDS, A_SCAN_FREQS] { if let Some(x) = find(a, k) { attr(&mut b, k, x); } }
            tell(n, &[(G_SCAN, b)]);
        }
        CONNECT => {
            if i.flags & IFF_UP == 0 { return Err(ENETDOWN); }
            let ssid = find(a, A_SSID).filter(|s| (1..=32).contains(&s.len())).ok_or(EINVAL)?;
            let ssid = core::str::from_utf8(ssid).map_err(|_| EINVAL)?;
            let akms = list(a, A_AKMS);
            let has = |s: &[u32]| akms.iter().any(|k| k & !0xff == SUITE && s.contains(&(k & 0xff)));
            let key = find(a, A_PMK).and_then(|k| <[u8; 32]>::try_from(k).ok());
            let r = if has(&[1, 5]) { wlan::join_with(n, idx, ssid, None, None, true) }
                else if let Some(p) = find(a, A_SAE_PASSWORD).filter(|_| has(&[8])) { wlan::join(n, idx, ssid, Some(core::str::from_utf8(p).map_err(|_| EINVAL)?)) }
                else if has(&[2, 6]) && key.is_some() { wlan::join_with(n, idx, ssid, None, key, false) }
                else if akms.is_empty() && find(a, A_PRIVACY).is_none() { wlan::join(n, idx, ssid, None) }
                else { EOPNOTSUPP };
            if r >= 0 { if let Some(v) = n.ifp_mut(idx).and_then(|i| i.wlan.as_mut()) { v.nl.joined(true); v.nl.at = None; v.nl.open = false; } }
            return done(r);
        }
        SET_PMK => {
            let to: [u8; 6] = find(a, A_MAC).ok_or(EINVAL)?.try_into().map_err(|_| EINVAL)?;
            let key: [u8; 32] = find(a, A_PMK).ok_or(EINVAL)?.try_into().map_err(|_| EINVAL)?;
            if !there(v) || v.bss.as_ref().is_none_or(|b| b.bssid != to) { return Err(ENOTCONN); }
            return done(wlan::set_pmk(n, idx, &to, &key));
        }
        DISCONNECT => { wlan::disconnect(n, idx); }
        _ => return Err(EOPNOTSUPP),
    }
    Ok(())
}

fn event(cmd: u8, idx: u32) -> Vec<u8> {
    let mut b = head(cmd);
    attr32(&mut b, A_WIPHY, idx);
    attr32(&mut b, A_IFINDEX, idx);
    attr64(&mut b, A_WDEV, (idx as u64) << 32 | 1);
    b
}

fn tell(n: &mut NetState, news: &[(u32, Vec<u8>)]) -> bool {
    let mut any = false;
    for s in n.sockets.values_mut().filter(|s| s.domain == super::socket::Domain::Netlink && s.proto == super::netlink::GENERIC && s.nl_groups != 0) {
        for (g, b) in news { if s.nl_groups & 1 << (g - 1) != 0 && s.nl_reply.len() < super::netlink::QUEUE_MAX { s.nl_reply.push_back(msg(FAMILY, 0, 0, 0, b)); any = true; } }
    }
    any
}

/// After wlan::periodic: tell the listeners what is different.
pub fn notify(n: &mut NetState) -> bool {
    let now = super::now_ms();
    let mut news = Vec::new();
    let mut leave = Vec::new();
    for i in n.ifs.iter_mut() {
        let idx = i.index;
        let Some(v) = i.wlan.as_mut() else { continue };
        if let Some((from, count)) = v.nl.scan {
            // (one that was under way may have ended first: two then, or time)
            let over = v.scans != count && now > from + 1000 || now > from + 15_000;
            if over { v.nl.scan = None; news.push((G_SCAN, event(if v.scans != count { NEW_SCAN_RESULTS } else { SCAN_ABORTED }, idx))); }
        }
        // (right after CONNECT the driver may still say where it was)
        let old = v.nl.until > now + 11_800 || v.bss.as_ref().is_some_and(|b| v.nl.ours && b.ssid != v.ssid);
        let mut at = v.bss.as_ref().filter(|_| there(v) && !old).map(|b| b.bssid);
        // put out and let in again between two looks: a server that says no
        // must not be asked for ever, the program decides
        if at == v.nl.at && at.is_some() && v.assocs != v.nl.assocs && v.nl.ours { at = None; }
        v.nl.assocs = v.assocs;
        let open = at.is_some() && v.state == State::Run;
        if at != v.nl.at {
            match at {
                Some(m) => {
                    v.nl.until = 0;
                    let mut b = event(if v.nl.at.is_some() { ROAM } else { CONNECT }, idx);
                    attr(&mut b, A_MAC, &m);
                    if v.nl.at.is_none() { attr(&mut b, A_STATUS, &0u16.to_le_bytes()); }
                    news.push((G_MLME, b));
                }
                None => {
                    let mut b = event(DISCONNECT, idx);
                    attr(&mut b, A_REASON, &3u16.to_le_bytes());
                    if v.nl.ours { attr(&mut b, A_BY_AP, &[]); leave.push(idx); }
                    news.push((G_MLME, b));
                }
            }
            v.nl.at = at;
            v.nl.open = false;
        }
        if open != v.nl.open {
            v.nl.open = open;
            if let Some(m) = at.filter(|_| open && v.akm != Akm::Open) { let mut b = event(PORT_AUTHORIZED, idx); attr(&mut b, A_MAC, &m); news.push((G_MLME, b)); }
        }
        if v.nl.until != 0 && now > v.nl.until {
            // the network is not there, or does not answer
            let mut b = event(CONNECT, idx);
            attr(&mut b, A_STATUS, &1u16.to_le_bytes());
            attr(&mut b, A_TIMED_OUT, &[]);
            news.push((G_MLME, b));
            v.nl.until = 0;
            leave.push(idx);
        }
    }
    for idx in leave { wlan::disconnect(n, idx); }
    !news.is_empty() && tell(n, &news)
}
