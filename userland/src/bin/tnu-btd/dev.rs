//! What is known about each device, and what is kept of it on disk.
use crate::crypto::B16;
use crate::Reply;
use tnu::prelude::*;
use tnu::{fs, sys};

const DIR: &str = "/var/lib/tnu-btd";
const FILE: &str = "/var/lib/tnu-btd/devices";

/// Least significant byte first, as on the air
pub type Addr = [u8; 6];
pub const RANDOM: u8 = 1; pub const CLASSIC: u8 = 2;

pub fn show(a: &Addr) -> String { let v: Vec<String> = a.iter().rev().map(|b| format!("{:02X}", b)).collect(); v.join(":") }
pub fn parse(s: &str) -> Option<Addr> {
    let mut a = [0u8; 6];
    let p: Vec<&str> = s.split([':', '_']).collect();
    if p.len() != 6 { return None; }
    for (i, x) in p.iter().enumerate() { a[5 - i] = u8::from_str_radix(x, 16).ok().filter(|_| x.len() == 2)?; }
    Some(a)
}
pub fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{:02x}", x)).collect() }
pub fn unhex(s: &str) -> Vec<u8> { (0..s.len() / 2).filter_map(|i| u8::from_str_radix(s.get(i * 2..i * 2 + 2)?, 16).ok()).collect() }
pub fn uuid16(n: u16) -> String { format!("0000{:04x}-0000-1000-8000-00805f9b34fb", n) }

/// A HID over GATT device's handles: reports and their numbers, what to subscribe to
#[derive(Clone, Default, PartialEq)]
pub struct Hog { pub reports: Vec<(u16, u8)>, pub cccs: Vec<u16>, pub battery: u16 }

#[derive(Default)]
pub struct Dev {
    pub addr: Addr, pub kind: u8, pub name: String, pub class: u32, pub appearance: u16, pub rssi: Option<i16>, pub uuids: Vec<String>, pub seen: u64,
    pub bonded: bool, pub trusted: bool, pub blocked: bool,
    pub link_key: Option<(B16, u8)>, pub ltk: Option<(B16, u16, [u8; 8])>, pub irk: Option<B16>,
    /// the private address it uses now
    pub now: Option<Addr>,
    pub desc: Vec<u8>, pub ids: (u16, u16, u16), pub hog: Option<Hog>, pub battery: Option<u8>,
    /// where a headset takes the commands of the Hands-Free Profile (RFCOMM channel)
    pub hfp: u8,
    /// its services on RFCOMM, as it told them last
    pub chans: Vec<(String, u8)>,
    pub conn: Option<u16>, pub uhid: Option<i32>, pub resolved: bool,
    /// who waits for a pairing, a connection
    pub pairing: Option<Reply>, pub connecting: Option<Reply>, pub deadline: u64,
    /// its name has been asked for
    pub asked: bool, pub io: u8,
}

impl Dev {
    pub fn new(addr: Addr, kind: u8) -> Dev { Dev { addr, kind, ..Default::default() } }
    pub fn le(&self) -> bool { self.kind != CLASSIC }
    pub fn has(&self, u: u16) -> bool { let u = uuid16(u); self.uuids.iter().any(|x| *x == u) }
    pub fn add_uuid(&mut self, u: String) { if !self.uuids.contains(&u) { self.uuids.push(u); } }
    pub fn alias(&self) -> String { if self.name.is_empty() { show(&self.addr).replace(':', "-") } else { self.name.clone() } }
    pub fn input(&self) -> bool { self.has(0x1124) || self.has(0x1812) || self.class >> 8 & 0x1F == 5 }
    pub fn icon(&self) -> &'static str {
        if self.le() && self.appearance != 0 {
            return match self.appearance { 0x3C1 => "input-keyboard", 0x3C2 => "input-mouse", 0x3C3 | 0x3C4 => "input-gaming", 0x3C5 => "input-tablet", _ => match self.appearance >> 6 { 1 => "phone", 2 => "computer", 0x25 => "audio-headset", _ => "bluetooth" } };
        }
        match (self.class >> 8 & 0x1F, self.class >> 2 & 0x3F) {
            (1, _) => "computer", (2, _) => "phone", (3, _) => "network-wireless", (4, 1 | 2) => "audio-headset", (4, 6) => "audio-headphones", (4, _) => "audio-card",
            (5, m) => match (m >> 4, m & 0xF) { (2, 5) => "input-tablet", (1 | 3, _) => "input-keyboard", (2, _) => "input-mouse", _ => "input-gaming" },
            (6, m) if m & 0x20 != 0 => "printer", (6, _) => "camera-photo", _ => "bluetooth",
        }
    }
    /// the address to look for: resolvable private ones change
    pub fn is(&self, a: &Addr, kind: u8) -> bool {
        (self.addr == *a && (self.kind == CLASSIC) == (kind == CLASSIC)) || (kind != CLASSIC && self.le() && (self.now == Some(*a) || self.irk.is_some_and(|k| crate::crypto::resolves(&k, a))))
    }
}

pub fn load() -> (bool, Vec<Dev>) {
    let (mut on, mut v): (bool, Vec<Dev>) = (true, Vec::new());
    for l in fs::read_to_string(FILE).unwrap_or_default().lines() {
        let (k, x) = l.split_once(' ').unwrap_or((l, ""));
        if k == "power" { on = x != "off"; continue; }
        if k == "device" { if let Some((a, t)) = x.split_once(' ') { if let Some(a) = parse(a) { v.push(Dev { bonded: true, ..Dev::new(a, t.parse().unwrap_or(2)) }); } } continue; }
        let Some(d) = v.last_mut() else { continue };
        let w: Vec<&str> = x.split(' ').collect();
        let n = |i: usize| w.get(i).and_then(|t| u32::from_str_radix(t, 16).ok()).unwrap_or(0);
        let key = |i: usize| w.get(i).and_then(|t| <B16>::try_from(unhex(t)).ok());
        match k {
            "name" => d.name = x.to_string(), "class" => d.class = n(0), "appearance" => d.appearance = n(0) as u16,
            "trusted" => d.trusted = true, "blocked" => d.blocked = true,
            "uuid" => d.add_uuid(x.to_string()),
            "link-key" => d.link_key = key(0).map(|k| (k, n(1) as u8)),
            "ltk" => d.ltk = key(0).map(|k| (k, n(1) as u16, <[u8; 8]>::try_from(unhex(w.get(2).unwrap_or(&""))).unwrap_or([0; 8]))),
            "irk" => d.irk = key(0),
            "ids" => d.ids = (n(0) as u16, n(1) as u16, n(2) as u16),
            "descriptor" => d.desc = unhex(x),
            "hands-free" => d.hfp = n(0) as u8 & 31,
            "report" => d.hog.get_or_insert_with(Default::default).reports.push((n(0) as u16, n(1) as u8)),
            "notify" => d.hog.get_or_insert_with(Default::default).cccs.push(n(0) as u16),
            "battery" => d.hog.get_or_insert_with(Default::default).battery = n(0) as u16,
            _ => {}
        }
    }
    (on, v)
}

/// Where BlueZ keeps its devices: a system that is started with Linux now and
/// with this kernel then has one set of mice and headphones, not two.
const BLUEZ: &str = "/var/lib/bluetooth";
/// What was paired there since our own file was written is taken over.
pub fn come(v: &mut Vec<Dev>) -> usize {
    let (ours, mut n) = (sys::stat(FILE).map_or(0, |s| s.mtime), 0);
    for c in fs::read_dir(BLUEZ).unwrap_or_default().iter().filter(|c| parse(&c.name).is_some()) {
        for d in fs::read_dir(&format!("{}/{}", BLUEZ, c.name)).unwrap_or_default() {
            let (Some(a), f) = (parse(&d.name), format!("{}/{}/{}/info", BLUEZ, c.name, d.name)) else { continue };
            if sys::stat(&f).map_or(true, |s| s.mtime <= ours && ours != 0) { continue; }
            for x in of_bluez(a, &fs::read_to_string(&f).unwrap_or_default()) {
                v.retain(|o| !(o.addr == a && o.kind == x.kind));
                v.push(x);
                n += 1;
            }
        }
    }
    n
}
/// One of its files: the device, twice if it is paired with both kinds of radio.
fn of_bluez(a: Addr, t: &str) -> Vec<Dev> {
    let get = |part: &str, key: &str| { let mut on = false; t.lines().find_map(|l| { let l = l.trim(); if l.starts_with('[') { on = l[1..].trim_end_matches(']') == part; return None; } if !on { return None; } l.split_once('=').filter(|(k, _)| *k == key).map(|(_, v)| v.trim().to_string()) }) };
    let main = |k: &str| get("General", k).unwrap_or_default();
    let number = |s: String| { let h = s.trim_start_matches("0x"); u32::from_str_radix(h, if h.len() < s.len() { 16 } else { 10 }).unwrap_or(0) };
    // (the keys of LE lie there as they go to the controller, here as they are written in the specification)
    let key = |part: &str| get(part, "Key").and_then(|k| <B16>::try_from(unhex(&k)).ok());
    let turned = |mut k: B16| { k.reverse(); k };
    let whole = |kind: u8| {
        let mut d = Dev { name: main("Name"), class: number(main("Class")), appearance: number(main("Appearance")) as u16, bonded: true, trusted: main("Trusted") == "true", blocked: main("Blocked") == "true", ..Dev::new(a, kind) };
        for u in main("Services").split(';').filter(|u| u.len() == 36) { d.add_uuid(u.to_lowercase()); }
        let id = |k: &str| get("DeviceID", k).map_or(0, number) as u16;
        d.ids = (id("Vendor"), id("Product"), id("Version"));
        d
    };
    let mut v = Vec::new();
    if let Some(k) = key("LinkKey") { v.push(Dev { link_key: Some((k, get("LinkKey", "Type").map_or(4, number) as u8)), ..whole(CLASSIC) }); }
    if let Some(k) = key("LongTermKey") {
        let rand = get("LongTermKey", "Rand").and_then(|r| r.parse::<u64>().ok()).unwrap_or(0);
        v.push(Dev { ltk: Some((turned(k), get("LongTermKey", "EDiv").map_or(0, number) as u16, rand.to_le_bytes())), irk: key("IdentityResolvingKey").map(turned), ..whole(if main("AddressType") == "public" { 0 } else { RANDOM }) });
    }
    v
}

pub fn save(on: bool, devs: &[Dev]) {
    let mut s = format!("power {}\n", if on { "on" } else { "off" });
    for d in devs.iter().filter(|d| d.bonded) {
        s.push_str(&format!("device {} {}\n", show(&d.addr), d.kind));
        if !d.name.is_empty() { s.push_str(&format!("name {}\n", d.name.replace('\n', " "))); }
        s.push_str(&format!("class {:x}\nappearance {:x}\nids {:x} {:x} {:x}\n", d.class, d.appearance, d.ids.0, d.ids.1, d.ids.2));
        if d.trusted { s.push_str("trusted\n"); }
        if d.blocked { s.push_str("blocked\n"); }
        for u in &d.uuids { s.push_str(&format!("uuid {}\n", u)); }
        if let Some((k, t)) = &d.link_key { s.push_str(&format!("link-key {} {:x}\n", hex(k), t)); }
        if let Some((k, e, r)) = &d.ltk { s.push_str(&format!("ltk {} {:x} {}\n", hex(k), e, hex(r))); }
        if let Some(k) = &d.irk { s.push_str(&format!("irk {}\n", hex(k))); }
        if !d.desc.is_empty() { s.push_str(&format!("descriptor {}\n", hex(&d.desc))); }
        if d.hfp != 0 { s.push_str(&format!("hands-free {:x}\n", d.hfp)); }
        if let Some(h) = &d.hog {
            for (a, b) in &h.reports { s.push_str(&format!("report {:x} {:x}\n", a, b)); }
            for a in &h.cccs { s.push_str(&format!("notify {:x}\n", a)); }
            if h.battery != 0 { s.push_str(&format!("battery {:x}\n", h.battery)); }
        }
    }
    let _ = fs::mkdir_p(DIR, 0o700);
    let tmp = format!("{}.new", FILE);
    if fs::write_mode(&tmp, s.as_bytes(), 0o600).is_ok() { sys::rename(&tmp, FILE); }
}

/// What a device says of itself: advertising and extended inquiry data.
pub fn eir(d: &mut Dev, mut b: &[u8]) {
    while b.len() >= 2 && b[0] != 0 && b.len() > b[0] as usize {
        let (t, x) = (b[1], &b[2..1 + b[0] as usize]);
        match t {
            2 | 3 => for c in x.chunks_exact(2) { d.add_uuid(uuid16(u16::from_le_bytes([c[0], c[1]]))); },
            6 | 7 => for c in x.chunks_exact(16) { d.add_uuid(uuid128(c)); },
            8 if d.name.is_empty() => d.name = String::from_utf8_lossy(x).into_owned(),
            9 => d.name = String::from_utf8_lossy(x).trim_end_matches('\0').to_string(),
            0x0D if x.len() >= 3 => d.class = x[0] as u32 | (x[1] as u32) << 8 | (x[2] as u32) << 16,
            0x19 if x.len() >= 2 => d.appearance = u16::from_le_bytes([x[0], x[1]]),
            _ => {}
        }
        b = &b[1 + b[0] as usize..];
    }
}
/// 16 bytes, least significant first
pub fn uuid128(c: &[u8]) -> String {
    let h: String = c.iter().rev().map(|x| format!("{:02x}", x)).collect();
    if h.len() != 32 { return h; }
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
