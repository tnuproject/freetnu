//! Encrypted partitions (LUKS, versions 1 and 2), as far as the kernel itself
//! needs them: to ask for the passphrase and open the partition with the
//! system on it before anything is mounted, and to make such a partition for
//! the installer. Everything else is cryptsetup's work; what it writes is
//! read here and the other way round.
//!
//! What is opened is a mapped device (`dm`) like those that cryptsetup makes.
use super::kdf::{self, wipe, Hash};
use super::dm;
use crate::drivers::splash;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

type R<T> = Result<T, &'static str>;
const MAGIC: &[u8] = b"LUKS\xba\xbe";
const SECOND: &[u8] = b"SKUL\xba\xbe";

/// Forgets its bytes when it is dropped.
pub struct Secret(pub Vec<u8>);
impl Drop for Secret { fn drop(&mut self) { wipe(&mut self.0); } }

pub fn probe(b: usize) -> bool { let mut h = [0u8; 512]; super::read(b, 0, &mut h) == 512 && &h[..6] == MAGIC }

fn read(b: usize, at: u64, len: usize) -> R<Vec<u8>> {
    let mut v = vec![0u8; len];
    if super::read(b, at, &mut v) == len as i64 { Ok(v) } else { Err("the header cannot be read") }
}
fn b16(b: &[u8], o: usize) -> u32 { u16::from_be_bytes([b[o], b[o + 1]]) as u32 }
fn b32(b: &[u8], o: usize) -> u32 { u32::from_be_bytes(b[o..o + 4].try_into().unwrap()) }
fn b64(b: &[u8], o: usize) -> u64 { u64::from_be_bytes(b[o..o + 8].try_into().unwrap()) }
fn text(b: &[u8]) -> String { String::from_utf8_lossy(&b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())]).into_owned() }

// ------------------------------------------------------------------ JSON

enum J { Str(String), Arr(Vec<J>), Obj(Vec<(String, J)>), Other(String) }

impl J {
    fn parse(s: &[u8]) -> Option<J> { let mut at = 0; J::value(s, &mut at, 0) }
    fn blank(s: &[u8], at: &mut usize) { while s.get(*at).is_some_and(|c| c.is_ascii_whitespace()) { *at += 1; } }
    fn string(s: &[u8], at: &mut usize) -> Option<String> {
        let mut o = Vec::new();
        *at += 1;
        loop {
            match *s.get(*at)? {
                b'"' => { *at += 1; return String::from_utf8(o).ok(); }
                b'\\' => {
                    *at += 1;
                    match *s.get(*at)? {
                        b'n' => o.push(b'\n'), b't' => o.push(b'\t'), b'r' => o.push(b'\r'), b'b' => o.push(8), b'f' => o.push(12),
                        b'u' => {
                            let n = u32::from_str_radix(core::str::from_utf8(s.get(*at + 1..*at + 5)?).ok()?, 16).ok()?;
                            o.extend_from_slice(char::from_u32(n).unwrap_or('?').encode_utf8(&mut [0; 4]).as_bytes());
                            *at += 4;
                        }
                        c => o.push(c),
                    }
                }
                c => o.push(c),
            }
            *at += 1;
        }
    }
    fn value(s: &[u8], at: &mut usize, deep: u32) -> Option<J> {
        if deep > 16 { return None; }
        J::blank(s, at);
        match *s.get(*at)? {
            b'"' => J::string(s, at).map(J::Str),
            open @ (b'{' | b'[') => {
                let (mut o, mut a) = (Vec::new(), Vec::new());
                *at += 1;
                loop {
                    J::blank(s, at);
                    match *s.get(*at)? {
                        b'}' | b']' => { *at += 1; return Some(if open == b'{' { J::Obj(o) } else { J::Arr(a) }); }
                        b',' => { *at += 1; }
                        b'"' if open == b'{' => {
                            let k = J::string(s, at)?;
                            J::blank(s, at);
                            if *s.get(*at)? != b':' { return None; }
                            *at += 1;
                            o.push((k, J::value(s, at, deep + 1)?));
                        }
                        _ if open == b'{' => return None,
                        _ => a.push(J::value(s, at, deep + 1)?),
                    }
                }
            }
            _ => {
                let from = *at;
                while s.get(*at).is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'+' | b'.')) { *at += 1; }
                if from == *at { None } else { Some(J::Other(String::from_utf8_lossy(&s[from..*at]).into_owned())) }
            }
        }
    }
    fn get(&self, k: &str) -> Option<&J> { match self { J::Obj(o) => o.iter().find(|e| e.0 == k).map(|e| &e.1), _ => None } }
    fn at(&self, path: &[&str]) -> Option<&J> { path.iter().try_fold(self, |j, k| j.get(k)) }
    fn str(&self, k: &str) -> Option<&str> { match self.get(k)? { J::Str(s) => Some(s), _ => None } }
    /// A number; LUKS writes large ones as strings.
    fn num(&self, k: &str) -> Option<u64> { match self.get(k)? { J::Str(s) | J::Other(s) => s.parse().ok(), _ => None } }
    fn entries(&self) -> &[(String, J)] { match self { J::Obj(o) => o, _ => &[] } }
    fn has(&self, s: &str) -> bool { match self { J::Arr(a) => a.iter().any(|x| matches!(x, J::Str(t) if t == s)), _ => false } }
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
fn from64(s: &str) -> Option<Vec<u8>> {
    let (mut o, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in s.bytes().filter(|c| *c != b'=') {
        acc = acc << 6 | DIGITS.iter().position(|d| *d == c)? as u32;
        bits += 6;
        if bits >= 8 { bits -= 8; o.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(o)
}
fn to64(b: &[u8]) -> String {
    let mut s = String::new();
    for c in b.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 { s.push(if i <= c.len() { DIGITS[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' }); }
    }
    s
}

// ------------------------------------------------- the pieces of a header

enum Kdf { Pbkdf2(Hash, u32), Argon2 { id: bool, passes: u32, memory: u32, lanes: u32 } }

/// One way to the key: a passphrase that opens the copy of it in `at`.
struct Slot { name: String, kdf: Kdf, salt: Vec<u8>, /// bytes from the start of the partition
    at: u64, stripes: usize, split: Hash, cipher: String, /// of the area's own key
    size: usize }

/// How to tell that a key is the right one.
struct Digest { hash: Hash, rounds: u32, salt: Vec<u8>, value: Vec<u8>, slots: Vec<String> }

struct Header { version: u32, uuid: String, slots: Vec<Slot>, digests: Vec<Digest>, key: usize, cipher: String,
    /// where the data begin and end, in bytes (end 0: that of the partition)
    from: u64, len: u64, unit: usize, tweak: u64 }

fn hash_named(s: &str) -> R<Hash> { Hash::named(s).ok_or("it uses a hash function that is not supported") }

fn first(b: usize) -> R<Header> {
    let h = read(b, 0, 1024)?;
    let hash = hash_named(&text(&h[72..104]))?;
    let cipher = format!("{}-{}", text(&h[8..40]), text(&h[40..72]));
    let key = b32(&h, 108) as usize;
    if !(16..=64).contains(&key) { return Err("its header is damaged"); }
    let mut slots = Vec::new();
    for i in 0..8 {
        let o = 208 + i * 48;
        if b32(&h, o) != 0x00AC_71F3 { continue; }
        slots.push(Slot { name: i.to_string(), kdf: Kdf::Pbkdf2(hash, b32(&h, o + 4)), salt: h[o + 8..o + 40].to_vec(), at: b32(&h, o + 40) as u64 * 512, stripes: b32(&h, o + 44) as usize, split: hash, cipher: cipher.clone(), size: key });
    }
    let all = slots.iter().map(|s| s.name.clone()).collect();
    Ok(Header { version: 1, uuid: text(&h[168..208]), slots, digests: vec![Digest { hash, rounds: b32(&h, 164), salt: h[132..164].to_vec(), value: h[112..132].to_vec(), slots: all }],
        key, cipher, from: b32(&h, 104) as u64 * 512, len: 0, unit: 512, tweak: 0 })
}

/// The header of version 2 is there twice; the newer one that is whole counts.
fn second(b: usize) -> R<Header> {
    let look = |at: u64, magic: &[u8]| -> Option<(u64, Vec<u8>)> {
        let h = read(b, at, 4096).ok()?;
        let size = b64(&h, 8);
        if &h[..6] != magic || b16(&h, 6) != 2 || !(16384..=4 << 20).contains(&size) || !size.is_power_of_two() || b64(&h, 256) != at { return None; }
        let mut all = read(b, at, size as usize).ok()?;
        let sum = all[448..512].to_vec();
        all[448..512].fill(0);
        let hash = Hash::named(&text(&h[72..104]))?;
        if kdf::hash(hash, &all)[..] != sum[..hash.size()] { return None; }
        Some((b64(&h, 16), all))
    };
    let mut best = look(0, MAGIC);
    let size = best.as_ref().map(|(_, h)| b64(h, 8));
    for k in 14..=22 {
        if size.is_some_and(|s| s != 1 << k) { continue; }
        if let Some(x) = look(1 << k, SECOND) { if best.as_ref().is_none_or(|b| x.0 > b.0) { best = Some(x); } break; }
    }
    let (_, h) = best.ok_or("both copies of its header are damaged")?;
    let bad = "its header has something in it that is not supported";
    let j = J::parse(&h[4096..]).ok_or(bad)?;
    if j.at(&["config", "requirements", "mandatory"]).is_some_and(|m| !matches!(m, J::Arr(a) if a.is_empty())) { return Err(bad); }
    let segs = j.get("segments").ok_or(bad)?.entries();
    let [(seg, s)] = segs else { return Err(bad) };
    if s.str("type") != Some("crypt") || s.get("integrity").is_some() { return Err(bad); }
    let mut slots = Vec::new();
    for (name, k) in j.get("keyslots").ok_or(bad)?.entries() {
        // (a slot of another kind does not keep the others from working)
        let one = || -> Option<Slot> {
            let (kd, area, af) = (k.get("kdf")?, k.get("area")?, k.get("af")?);
            if k.str("type")? != "luks2" || area.str("type")? != "raw" || af.str("type")? != "luks1" { return None; }
            let kdf = match kd.str("type")? {
                "pbkdf2" => Kdf::Pbkdf2(Hash::named(kd.str("hash")?)?, kd.num("iterations")? as u32),
                t @ ("argon2i" | "argon2id") => Kdf::Argon2 { id: t == "argon2id", passes: kd.num("time")? as u32, memory: kd.num("memory")? as u32, lanes: kd.num("cpus")? as u32 },
                _ => return None,
            };
            Some(Slot { name: name.clone(), kdf, salt: from64(kd.str("salt")?)?, at: area.num("offset")?, stripes: af.num("stripes")? as usize, split: Hash::named(af.str("hash")?)?,
                cipher: area.str("encryption")?.into(), size: area.num("key_size")? as usize })
        };
        // priority 0: only when it is asked for by name
        if k.num("priority") == Some(0) { continue; }
        if let Some(s) = one() { slots.push(s); }
    }
    let mut digests = Vec::new();
    let mut key = 0;
    for (_, d) in j.get("digests").ok_or(bad)?.entries() {
        if d.str("type") != Some("pbkdf2") || !d.get("segments").is_some_and(|x| x.has(seg)) { continue; }
        let one = || Some(Digest { hash: Hash::named(d.str("hash")?)?, rounds: d.num("iterations")? as u32, salt: from64(d.str("salt")?)?, value: from64(d.str("digest")?)?, slots: slots.iter().filter(|s| d.get("keyslots").is_some_and(|k| k.has(&s.name))).map(|s| s.name.clone()).collect() });
        let one = one().ok_or(bad)?;
        for n in &one.slots { key = j.at(&["keyslots", n]).and_then(|k| k.num("key_size")).unwrap_or(0) as usize; }
        digests.push(one);
    }
    if !(16..=64).contains(&key) { return Err(bad); }
    let len = if s.str("size") == Some("dynamic") { 0 } else { s.num("size").ok_or(bad)? };
    Ok(Header { version: 2, uuid: text(&h[168..208]), slots, digests, key, cipher: s.str("encryption").ok_or(bad)?.into(), from: s.num("offset").ok_or(bad)?, len,
        unit: s.num("sector_size").ok_or(bad)? as usize, tweak: s.num("iv_tweak").ok_or(bad)? })
}

fn header(b: usize) -> R<Header> {
    let h = read(b, 0, 512)?;
    let h = match b16(&h, 6) { 1 => first(b), 2 => second(b), _ => Err("it is of a version of LUKS that is not known") }?;
    if h.slots.is_empty() { return Err("it has no passphrase that could open it"); }
    Ok(h)
}

/// The key is written as many blocks of which all are needed to get it back
/// (so that destroying a part of them destroys it).
fn spread(h: Hash, d: &mut [u8]) {
    for (i, c) in d.chunks_mut(h.size()).enumerate() {
        let mut m = (i as u32).to_be_bytes().to_vec();
        m.extend_from_slice(c);
        let n = c.len();
        c.copy_from_slice(&kdf::hash(h, &m)[..n]);
        wipe(&mut m);
    }
}
fn merge(h: Hash, s: &[u8], key: usize) -> Secret {
    let mut d = Secret(vec![0u8; key]);
    let n = s.len() / key;
    for (i, c) in s.chunks_exact(key).enumerate() {
        for k in 0..key { d.0[k] ^= c[k]; }
        if i + 1 < n { spread(h, &mut d.0); }
    }
    d
}
fn split(h: Hash, key: &[u8], stripes: usize) -> Secret {
    let mut s = Secret(vec![0u8; key.len() * stripes]);
    let last = key.len() * (stripes - 1);
    crate::rng::random_bytes(&mut s.0[..last]);
    let mut d = Secret(vec![0u8; key.len()]);
    for c in s.0[..last].chunks_exact(key.len()) { for k in 0..key.len() { d.0[k] ^= c[k]; } spread(h, &mut d.0); }
    for k in 0..key.len() { s.0[last + k] = d.0[k] ^ key[k]; }
    s
}

/// Memory for Argon2, given back empty.
struct Room { at: u64, pages: u64 }
impl Room {
    fn new(blocks: usize) -> R<Room> {
        let pages = blocks.div_ceil(4) as u64;
        // (some has to remain for everybody else)
        if crate::mm::pmm::stats().1 < pages + 4096 { return Err("there is not enough free memory to check a passphrase"); }
        crate::mm::paging::vmap_alloc(pages).map(|at| Room { at, pages }).ok_or("there is not enough free memory to check a passphrase")
    }
    fn blocks(&mut self, n: usize) -> &mut [kdf::Block] { assert!(n as u64 <= self.pages * 4); unsafe { core::slice::from_raw_parts_mut(self.at as *mut kdf::Block, n) } }
}
impl Drop for Room {
    fn drop(&mut self) {
        unsafe { core::ptr::write_bytes(self.at as *mut u8, 0, self.pages as usize * 4096); }
        crate::mm::paging::vmap_free(self.at, self.pages);
    }
}

fn derive(k: &Kdf, pass: &[u8], salt: &[u8], size: usize, rest: &mut dyn FnMut()) -> R<Secret> {
    let mut o = Secret(vec![0u8; size]);
    match *k {
        Kdf::Pbkdf2(h, n) => kdf::pbkdf2(h, pass, salt, n, &mut o.0, rest),
        Kdf::Argon2 { id, passes, memory, lanes } => {
            if lanes == 0 || lanes > 64 || memory < 8 * lanes || memory > 4 << 20 || passes == 0 { return Err("its header is damaged"); }
            let n = kdf::blocks(memory, lanes);
            let mut room = Room::new(n)?;
            kdf::argon2(id, pass, salt, passes, memory, lanes, room.blocks(n), &mut o.0, rest);
        }
    }
    Ok(o)
}

fn right(h: &Header, slot: &str, key: &[u8], rest: &mut dyn FnMut()) -> bool {
    h.digests.iter().filter(|d| d.slots.iter().any(|s| s == slot)).any(|d| {
        let mut o = vec![0u8; d.value.len()];
        kdf::pbkdf2(d.hash, key, &d.salt, d.rounds, &mut o, rest);
        !o.is_empty() && o == d.value
    })
}

/// The key of the partition, if `pass` opens one of the slots.
fn key(b: usize, h: &Header, pass: &[u8], rest: &mut dyn FnMut()) -> R<Option<Secret>> {
    let mut why = None;
    for s in &h.slots {
        if s.stripes == 0 || s.stripes > 1 << 16 { continue; }
        let k = match derive(&s.kdf, pass, &s.salt, s.size, rest) { Ok(k) => k, Err(e) => { why = Some(e); continue; } };
        let mut area = Secret(vec![0u8; (h.key * s.stripes).next_multiple_of(512)]);
        if super::read(b, s.at, &mut area.0) != area.0.len() as i64 { why = Some("a part of its header cannot be read"); continue; }
        if dm::crypt(&s.cipher, &k.0, &mut area.0, true).is_err() { why = Some("it is encrypted in a way that is not supported"); continue; }
        let key = merge(s.split, &area.0[..h.key * s.stripes], h.key);
        if right(h, &s.name, &key.0, rest) { return Ok(Some(key)); }
    }
    match why { Some(e) => Err(e), None => Ok(None) }
}

/// The decrypted partition as a mapped device `name`.
fn map(b: usize, h: &Header, key: &Secret, name: &str) -> R<usize> {
    let all = super::size(b);
    let len = if h.len > 0 { h.len } else { all.saturating_sub(h.from) } / h.unit as u64 * h.unit as u64;
    if len == 0 || h.from + len > all { return Err("the partition is smaller than its header says"); }
    let hex = Secret(key.0.iter().flat_map(|x| format!("{:02x}", x).into_bytes()).collect());
    let mut p = format!("{} {} {} {} {}", h.cipher, core::str::from_utf8(&hex.0).unwrap_or(""), h.tweak, dm::number(b), h.from / 512);
    if h.unit > 512 { p.push_str(&format!(" 1 sector_size:{}", h.unit)); }
    let id: String = h.uuid.chars().filter(|c| *c != '-').collect();
    let r = dm::map(name, &format!("CRYPT-LUKS{}-{}-{}", h.version, id, name), len / 512, "crypt", &p);
    wipe(unsafe { p.as_bytes_mut() });
    r.map_err(|_| "it is encrypted in a way that is not supported")
}

// -------------------------------------------------- at the start: the root

/// The partition for the system is `b`; if it is encrypted, ask until the
/// passphrase is right, and return what it holds.
pub fn open_root(b: usize) -> usize {
    if !probe(b) { return b; }
    crate::proc::sse_on();
    let name = super::name(b);
    let h = match header(b) { Ok(h) => h, Err(e) => { crate::klog!("\x1b[31mluks: /dev/{} cannot be opened: {}\x1b[0m", name, e); return b; } };
    crate::klog!("luks: /dev/{} is encrypted (LUKS{}, {})", name, h.version, h.cipher);
    let mut ask = super::ask::Ask::new(&name);
    loop {
        let pass = ask.line();
        let r = key(b, &h, &pass.0, &mut splash::tick);
        drop(pass);
        match r {
            Ok(Some(k)) => match map(b, &h, &k, "root") {
                Ok(d) => { ask.done(); crate::klog!("luks: /dev/{} opened as /dev/{}", name, super::name(d)); return d; }
                Err(e) => ask.no(e),
            },
            Ok(None) => ask.no("This is not the passphrase."),
            Err(e) => ask.no(e),
        }
    }
}

// ------------------------------------------------------- for the installer

const HEAD: usize = 16384;
/// Where the data begin.
const DATA: u64 = 16 << 20;

/// Make an encrypted partition of `b`, with one passphrase, and open it as
/// `name`. What was on it is lost.
pub fn format(b: usize, pass: &[u8], name: &str) -> R<usize> {
    // (others work meanwhile)
    let mut rest = || crate::arch::smp::breathe();
    let rest = &mut rest;
    if super::size(b) < 2 * DATA { return Err("the partition is too small"); }
    let unit = if super::size(b) % 4096 == 0 { 4096 } else { 512 };
    let mut key = Secret(vec![0u8; 64]);
    let (mut salt, mut salt2, mut id) = ([0u8; 32], [0u8; 32], [0u8; 16]);
    for r in [&mut key.0[..], &mut salt, &mut salt2, &mut id] { crate::rng::random_bytes(r); }
    id[6] = id[6] & 15 | 0x40;
    id[8] = id[8] & 63 | 0x80;
    let mut uuid: String = id.iter().map(|x| format!("{:02x}", x)).collect();
    for i in [20, 16, 12, 8] { uuid.insert(i, '-'); }
    // as much work as this computer does in a second and a half, with at most
    // a quarter of the memory that is free (at the start more is)
    // (as many KiB as there are free pages of 4 KiB)
    let memory = (crate::mm::pmm::stats().1.clamp(32 << 10, 256 << 10) / 1024 * 1024) as u32;
    let t = crate::arch::pit::uptime_ms();
    drop(derive(&Kdf::Argon2 { id: true, passes: 1, memory, lanes: 1 }, b"", &salt, 64, rest)?);
    let one = (crate::arch::pit::uptime_ms() - t).max(1);
    let passes = (1500 / one).clamp(4, 64) as u32;
    let t = crate::arch::pit::uptime_ms();
    let mut none = [0u8; 32];
    kdf::pbkdf2(Hash::Sha256, &key.0, &salt2, 20_000, &mut none, rest);
    let rounds = (20_000 * 125 / (crate::arch::pit::uptime_ms() - t).max(1)).clamp(1000, 1_000_000) as u32;
    let mut digest = [0u8; 32];
    kdf::pbkdf2(Hash::Sha256, &key.0, &salt2, rounds, &mut digest, rest);

    let area = 64 * 4000usize;
    let mut copy = split(Hash::Sha256, &key.0, 4000);
    let k = derive(&Kdf::Argon2 { id: true, passes, memory, lanes: 1 }, pass, &salt, 64, rest)?;
    dm::crypt("aes-xts-plain64", &k.0, &mut copy.0, false).map_err(|_| "encryption failed")?;
    let json = format!("{{\"keyslots\":{{\"0\":{{\"type\":\"luks2\",\"key_size\":64,\"af\":{{\"type\":\"luks1\",\"stripes\":4000,\"hash\":\"sha256\"}},\"area\":{{\"type\":\"raw\",\"offset\":\"{}\",\"size\":\"{}\",\"encryption\":\"aes-xts-plain64\",\"key_size\":64}},\"kdf\":{{\"type\":\"argon2id\",\"time\":{},\"memory\":{},\"cpus\":1,\"salt\":\"{}\"}}}}}},\"tokens\":{{}},\"segments\":{{\"0\":{{\"type\":\"crypt\",\"offset\":\"{}\",\"size\":\"dynamic\",\"iv_tweak\":\"0\",\"encryption\":\"aes-xts-plain64\",\"sector_size\":{}}}}},\"digests\":{{\"0\":{{\"type\":\"pbkdf2\",\"keyslots\":[\"0\"],\"segments\":[\"0\"],\"hash\":\"sha256\",\"iterations\":{},\"salt\":\"{}\",\"digest\":\"{}\"}}}},\"config\":{{\"json_size\":\"{}\",\"keyslots_size\":\"{}\"}}}}",
        2 * HEAD, area.next_multiple_of(4096), passes, memory, to64(&salt), DATA, unit, rounds, to64(&salt2), to64(&digest), HEAD - 4096, DATA as usize - 2 * HEAD);
    let head = |second: bool| {
        let mut h = vec![0u8; HEAD];
        h[..6].copy_from_slice(if second { SECOND } else { MAGIC });
        h[7] = 2;
        h[8..16].copy_from_slice(&(HEAD as u64).to_be_bytes());
        h[23] = 1;
        h[72..78].copy_from_slice(b"sha256");
        crate::rng::random_bytes(&mut h[104..168]);
        h[168..168 + uuid.len()].copy_from_slice(uuid.as_bytes());
        if second { h[256..264].copy_from_slice(&(HEAD as u64).to_be_bytes()); }
        h[4096..4096 + json.len()].copy_from_slice(json.as_bytes());
        let sum = kdf::hash(Hash::Sha256, &h);
        h[448..480].copy_from_slice(&sum);
        h
    };
    let put = |at: u64, d: &[u8]| if super::write(b, at, d) == d.len() as i64 { Ok(()) } else { Err("the partition cannot be written") };
    // old copies of a header further on must not be found; nor what begins
    // where the data will
    let zero = vec![0u8; 1 << 20];
    for m in 0..DATA >> 20 { put(m << 20, &zero)?; }
    put(2 * HEAD as u64, &copy.0)?;
    put(HEAD as u64, &head(true))?;
    put(0, &head(false))?;
    if !super::flush(b) { return Err("the partition cannot be written"); }
    // as it will be at the next start
    let h = header(b)?;
    let k = self::key(b, &h, pass, rest)?.ok_or("the check of what was written failed")?;
    map(b, &h, &k, name)
}
