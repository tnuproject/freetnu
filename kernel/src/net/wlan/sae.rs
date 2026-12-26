//! SAE, the handshake of WPA3-Personal (IEEE 802.11-2020, 12.4), with group 19
//! (NIST P-256), which every access point must have. Both ways from the
//! passphrase to a point of the curve: hunting and pecking, and hash to
//! element (H2E).
//!
//! Nothing here branches on, or looks up by, a value that depends on the
//! passphrase: the arithmetic selects with masks, and hunting and pecking
//! always takes its 40 rounds (the attacks called Dragonblood read the
//! passphrase from the time this takes).
use super::crypto::{hmac_sha256, kdf_sha256};
use alloc::vec::Vec;

type Fe = [u64; 4];

/// Numbers modulo an odd prime over 2^255, in Montgomery form (a * 2^256).
struct Field { m: Fe, inv: u64, r2: Fe }

const P: Field = Field { m: [0xffffffffffffffff, 0x00000000ffffffff, 0, 0xffffffff00000001], inv: 1, r2: [3, 0xfffffffbffffffff, 0xfffffffffffffffe, 0x00000004fffffffd] };
/// The order of the curve.
const N: Field = Field { m: [0xf3b9cac2fc632551, 0xbce6faada7179e84, 0xffffffffffffffff, 0xffffffff00000000], inv: 0xccd1c8aaee00bc4f, r2: [0x83244c95be79eea2, 0x4699799c49bd6fa6, 0x2845b2392b6bec59, 0x66e12d94f3d95620] };
// in Montgomery form, modulo P: the curve is y^2 = x^3 - 3x + B
const B: Fe = [0xd89cdf6229c4bddf, 0xacf005cd78843090, 0xe5a220abf7212ed6, 0xdc30061d04874834];
const ONE: Fe = [1, 0xffffffff00000000, 0xffffffffffffffff, 0x00000000fffffffe];
const A: Fe = [0xfffffffffffffffc, 0x00000003ffffffff, 0, 0xfffffffc00000004];
/// Z of the simplified SWU map (-10), B / (Z * A) and -B / A.
const Z: Fe = [0xfffffffffffffff5, 0x0000000affffffff, 0, 0xfffffff50000000b];
const B_ZA: Fe = [0x5c8dc32df0535ba9, 0xc17f77a98c8cf08d, 0x7696788e43f892a0, 0x9868003399c03e24];
const MB_A: Fe = [0x9d899fcb6341949f, 0x8efaac9a7d816585, 0xa1e0b58ea7b5ba47, 0xf410020901826d67];
const ZERO: Fe = [0; 4];

fn add4(a: &Fe, b: &Fe) -> (Fe, u64) {
    let (mut r, mut c) = (ZERO, 0u128);
    for i in 0..4 { c += a[i] as u128 + b[i] as u128; r[i] = c as u64; c >>= 64; }
    (r, c as u64)
}
fn sub4(a: &Fe, b: &Fe) -> (Fe, u64) {
    let (mut r, mut w) = (ZERO, 0u64);
    for i in 0..4 { let t = (a[i] as u128).wrapping_sub(b[i] as u128).wrapping_sub(w as u128); r[i] = t as u64; w = (t >> 64) as u64 & 1; }
    (r, w)
}
/// All ones for 1, zero for 0.
fn mask(bit: u64) -> u64 { core::hint::black_box(0u64.wrapping_sub(bit & 1)) }
fn sel(m: u64, yes: &Fe, no: &Fe) -> Fe { let mut r = ZERO; for i in 0..4 { r[i] = yes[i] & m | no[i] & !m; } r }
/// Mask: is it zero?
fn is_zero(a: &Fe) -> u64 { let v = a[0] | a[1] | a[2] | a[3]; mask(((v | v.wrapping_neg()) >> 63) ^ 1) }
fn same(a: &Fe, b: &Fe) -> u64 { is_zero(&[a[0] ^ b[0], a[1] ^ b[1], a[2] ^ b[2], a[3] ^ b[3]]) }

impl Field {
    /// t + hi * 2^256, less than 2m → less than m.
    fn reduce(&self, t: &Fe, hi: u64) -> Fe { let (d, w) = sub4(t, &self.m); sel(mask(w & (hi ^ 1)), t, &d) }
    fn add(&self, a: &Fe, b: &Fe) -> Fe { let (s, c) = add4(a, b); self.reduce(&s, c) }
    fn sub(&self, a: &Fe, b: &Fe) -> Fe { let (d, w) = sub4(a, b); add4(&d, &sel(mask(w), &self.m, &ZERO)).0 }
    fn neg(&self, a: &Fe) -> Fe { self.sub(&ZERO, a) }
    fn mul(&self, a: &Fe, b: &Fe) -> Fe {
        let mut t = [0u64; 6];
        for i in 0..4 {
            let mut c = 0u128;
            for j in 0..4 { c += t[j] as u128 + a[j] as u128 * b[i] as u128; t[j] = c as u64; c >>= 64; }
            c += t[4] as u128; t[4] = c as u64; t[5] = (c >> 64) as u64;
            let q = t[0].wrapping_mul(self.inv);
            let mut c = (t[0] as u128 + q as u128 * self.m[0] as u128) >> 64;
            for j in 1..4 { c += t[j] as u128 + q as u128 * self.m[j] as u128; t[j - 1] = c as u64; c >>= 64; }
            c += t[4] as u128; t[3] = c as u64; t[4] = t[5].wrapping_add((c >> 64) as u64);
        }
        self.reduce(&[t[0], t[1], t[2], t[3]], t[4])
    }
    fn sqr(&self, a: &Fe) -> Fe { self.mul(a, a) }
    /// `e` is no secret. `one`: 1 in Montgomery form.
    fn pow(&self, a: &Fe, e: &Fe) -> Fe {
        let mut r = self.enter(&[1, 0, 0, 0]);
        for i in (0..256).rev() { r = self.sqr(&r); if e[i / 64] >> (i % 64) & 1 == 1 { r = self.mul(&r, a); } }
        r
    }
    fn enter(&self, a: &Fe) -> Fe { self.mul(a, &self.r2) }
    fn leave(&self, a: &Fe) -> Fe { self.mul(a, &[1, 0, 0, 0]) }
    /// 1/a, and 0 for 0.
    fn invert(&self, a: &Fe) -> Fe { self.pow(a, &sub4(&self.m, &[2, 0, 0, 0]).0) }
}

fn load(b: &[u8]) -> Fe { let mut r = ZERO; for i in 0..4 { r[3 - i] = u64::from_be_bytes(b[i * 8..i * 8 + 8].try_into().unwrap()); } r }
fn store(a: &Fe) -> [u8; 32] { let mut b = [0; 32]; for i in 0..4 { b[i * 8..i * 8 + 8].copy_from_slice(&a[3 - i].to_be_bytes()); } b }

/// The square root modulo P if there is one: (root, mask).
fn sqrt(a: &Fe) -> (Fe, u64) {
    // P = 3 mod 4: a^((P+1)/4)
    let r = P.pow(a, &[0, 0x40000000, 0x4000000000000000, 0x3fffffffc0000000]);
    let ok = same(&P.sqr(&r), a);
    (r, ok)
}
/// x^3 - 3x + B
fn curve(x: &Fe) -> Fe { P.add(&P.mul(&P.add(&P.sqr(x), &A), x), &B) }

/// A point in projective coordinates; (0:1:0) is the one at infinity.
#[derive(Clone, Copy)]
struct Point { x: Fe, y: Fe, z: Fe }

impl Point {
    const INFINITY: Point = Point { x: ZERO, y: ONE, z: ZERO };
    /// Renes, Costello, Batina 2015, algorithm 4: one formula for every pair
    /// of points, equal and opposite ones too.
    fn add(&self, o: &Point) -> Point {
        let (mut t0, mut t1, mut t2) = (P.mul(&self.x, &o.x), P.mul(&self.y, &o.y), P.mul(&self.z, &o.z));
        let t3 = P.sub(&P.mul(&P.add(&self.x, &self.y), &P.add(&o.x, &o.y)), &P.add(&t0, &t1));
        let t4 = P.sub(&P.mul(&P.add(&self.y, &self.z), &P.add(&o.y, &o.z)), &P.add(&t1, &t2));
        let mut y = P.sub(&P.mul(&P.add(&self.x, &self.z), &P.add(&o.x, &o.z)), &P.add(&t0, &t2));
        let mut x = P.sub(&y, &P.mul(&B, &t2));
        x = P.add(&x, &P.add(&x, &x));
        let mut z = P.sub(&t1, &x);
        x = P.add(&t1, &x);
        y = P.mul(&B, &y);
        t2 = P.add(&t2, &P.add(&t2, &t2));
        y = P.sub(&P.sub(&y, &t2), &t0);
        y = P.add(&y, &P.add(&y, &y));
        t0 = P.sub(&P.add(&t0, &P.add(&t0, &t0)), &t2);
        t1 = P.mul(&t4, &y);
        let u = P.mul(&t0, &y);
        y = P.add(&P.mul(&x, &z), &u);
        x = P.sub(&P.mul(&t3, &x), &t1);
        z = P.add(&P.mul(&t4, &z), &P.mul(&t3, &t0));
        Point { x, y, z }
    }
    fn neg(&self) -> Point { Point { x: self.x, y: P.neg(&self.y), z: self.z } }
    fn pick(m: u64, yes: &Point, no: &Point) -> Point { Point { x: sel(m, &yes.x, &no.x), y: sel(m, &yes.y, &no.y), z: sel(m, &yes.z, &no.z) } }
    /// k: a plain number.
    fn mul(&self, k: &Fe) -> Point {
        let mut r = Point::INFINITY;
        for i in (0..256).rev() {
            r = r.add(&r);
            let t = r.add(self);
            r = Point::pick(mask(k[i / 64] >> (i % 64)), &t, &r);
        }
        r
    }
    /// x and y, big endian; `None` at infinity.
    fn bytes(&self) -> Option<[u8; 64]> {
        if is_zero(&self.z) != 0 { return None; }
        let i = P.invert(&self.z);
        let mut b = [0; 64];
        b[..32].copy_from_slice(&store(&P.leave(&P.mul(&self.x, &i))));
        b[32..].copy_from_slice(&store(&P.leave(&P.mul(&self.y, &i))));
        Some(b)
    }
    /// A point that came over the air: only if it is on the curve.
    fn parse(b: &[u8]) -> Option<Point> {
        let (x, y) = (load(&b[..32]), load(&b[32..64]));
        if sub4(&x, &P.m).1 == 0 || sub4(&y, &P.m).1 == 0 { return None; }
        let (x, y) = (P.enter(&x), P.enter(&y));
        (same(&P.sqr(&y), &curve(&x)) != 0).then_some(Point { x, y, z: ONE })
    }
}

/// The two addresses, the higher one first.
fn both(a: &[u8; 6], b: &[u8; 6]) -> [u8; 12] {
    let (h, l) = if a > b { (a, b) } else { (b, a) };
    let mut r = [0; 12]; r[..6].copy_from_slice(h); r[6..].copy_from_slice(l); r
}

/// 12.4.4.2.2: the first number made from the passphrase, the addresses and a
/// counter that is the x of a point.
fn hunt(pass: &[u8], a: &[u8; 6], b: &[u8; 6]) -> Option<Point> {
    let key = both(a, b);
    let (mut x, mut odd, mut found) = (ZERO, 0u64, 0u64);
    for n in 1..=40u8 {
        let seed = hmac_sha256(&key, &[pass, &[n]]);
        let mut v = [0; 32];
        kdf_sha256(&seed, b"SAE Hunting and Pecking", &store(&P.m), &mut v);
        let v = load(&v);
        let small = mask(sub4(&v, &P.m).1);
        let m = P.enter(&sel(small, &v, &ZERO));
        let ok = sqrt(&curve(&m)).1 & small & !found;
        x = sel(ok, &m, &x);
        odd = (seed[31] as u64 & 1) & ok | odd & !ok;
        found |= ok;
    }
    if found == 0 { return None; } // (once in 2^40 passphrases)
    let y = sqrt(&curve(&x)).0;
    let flip = mask(P.leave(&y)[0] ^ odd);
    Some(Point { x, y: sel(flip, &P.neg(&y), &y), z: ONE })
}

/// 12.4.4.2.3: the simplified SWU map, 48 bytes → a point.
fn swu(b: &[u8; 48]) -> Point {
    // 384 bits modulo P: high * 2^256 + low
    let mut h = [0; 32]; h[16..].copy_from_slice(&b[..16]);
    let u = P.add(&P.enter(&P.enter(&load(&h))), &P.enter(&P.reduce(&load(&b[16..]), 0)));
    let zu = P.mul(&Z, &P.sqr(&u));
    let m = P.add(&P.sqr(&zu), &zu);
    let x1 = sel(is_zero(&m), &B_ZA, &P.mul(&MB_A, &P.add(&ONE, &P.invert(&m))));
    let x2 = P.mul(&zu, &x1);
    let ((y1, ok), (y2, _)) = (sqrt(&curve(&x1)), sqrt(&curve(&x2)));
    let (x, y) = (sel(ok, &x1, &x2), sel(ok, &y1, &y2));
    let flip = mask(P.leave(&u)[0] ^ P.leave(&y)[0]);
    Point { x, y: sel(flip, &P.neg(&y), &y), z: ONE }
}

/// 12.4.4.2.3: what hash to element makes of a passphrase for one network.
fn secret(pass: &[u8], id: &[u8], ssid: &[u8]) -> Point {
    let seed = hmac_sha256(ssid, &[pass, id]);
    let half = |label: &[u8]| {
        // HKDF-Expand to 48 bytes
        let (t1, mut v) = (hmac_sha256(&seed, &[label, &[1]]), [0; 48]);
        let t2 = hmac_sha256(&seed, &[&t1, label, &[2]]);
        v[..32].copy_from_slice(&t1); v[32..].copy_from_slice(&t2[..16]);
        swu(&v)
    };
    half(b"SAE Hash to Element u1 P1").add(&half(b"SAE Hash to Element u2 P2"))
}

/// The same for OpenBSD's net80211, which goes on from there.
pub fn pt(pass: &[u8], ssid: &[u8]) -> Option<[u8; 64]> { if trusted() { secret(pass, b"", ssid).bytes() } else { None } }

/// And the older way for it (compat/bsd/freetnu/if_wlan.c). 0: done.
#[no_mangle]
pub extern "C" fn freetnu_sae_hunt(pass: *const u8, len: usize, own: *const u8, peer: *const u8, out: *mut u8) -> i32 {
    if len == 0 || !trusted() { return -1; }
    let (pass, own, peer) = unsafe { (core::slice::from_raw_parts(pass, len), &*(own as *const [u8; 6]), &*(peer as *const [u8; 6])) };
    let Some(p) = hunt(pass, own, peer).and_then(|p| p.bytes()) else { return -1 };
    unsafe { core::ptr::copy_nonoverlapping(p.as_ptr(), out, 64); }
    0
}

/// 12.4.4.3.3: hash to element.
fn hash(pass: &[u8], id: &[u8], ssid: &[u8], a: &[u8; 6], b: &[u8; 6]) -> Option<Point> {
    let pt = secret(pass, id, ssid);
    // val = H(0, addresses) mod (order - 1) + 1
    let v = load(&hmac_sha256(&[0; 32], &[&both(a, b)]));
    let less = sub4(&N.m, &[1, 0, 0, 0]).0;
    let (d, w) = sub4(&v, &less);
    let v = add4(&sel(mask(w), &v, &d), &[1, 0, 0, 0]).0;
    let p = pt.mul(&v);
    (is_zero(&p.z) == 0).then_some(p)
}

/// One handshake, of either side.
#[derive(Clone)]
pub struct Sae {
    pub h2e: bool,
    pwe: Point,
    rand: Fe,
    scalar: [u8; 32],
    element: [u8; 64],
    peer: Option<([u8; 32], [u8; 64])>,
    kck: [u8; 32],
    pmk: [u8; 32],
    pmkid: [u8; 16],
    /// how many confirms were sent
    sent: u16,
    /// what a busy access point wants to see again
    pub token: Vec<u8>,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Fault { Short, Group, Scalar, Element, Reflected }

const GROUP: [u8; 2] = [19, 0];

impl Sae {
    pub fn new(pass: &[u8], ssid: &[u8], h2e: bool, own: &[u8; 6], peer: &[u8; 6], fill: fn(&mut [u8])) -> Option<Sae> {
        let pwe = if h2e { hash(pass, b"", ssid, own, peer)? } else { hunt(pass, own, peer)? };
        for _ in 0..64 {
            let mut r = [0; 64];
            fill(&mut r);
            if let Some(s) = Sae::with(pwe, h2e, load(&r[..32]), load(&r[32..])) { return Some(s); }
        }
        None
    }
    /// With these random numbers, if they may be used.
    fn with(pwe: Point, h2e: bool, rand: Fe, veil: Fe) -> Option<Sae> {
        let usable = |v: &Fe| sub4(v, &N.m).1 == 1 && (v[1] | v[2] | v[3] != 0 || v[0] > 1);
        if !usable(&rand) || !usable(&veil) { return None; }
        let scalar = N.add(&rand, &veil);
        if !usable(&scalar) { return None; }
        let element = pwe.mul(&veil).neg().bytes()?;
        Some(Sae { h2e, pwe, rand, scalar: store(&scalar), element, peer: None, kck: [0; 32], pmk: [0; 32], pmkid: [0; 16], sent: 0, token: Vec::new() })
    }

    /// The commit message: what follows algorithm, sequence number and status.
    pub fn commit(&self) -> Vec<u8> {
        let mut v = Vec::with_capacity(100 + self.token.len());
        v.extend_from_slice(&GROUP);
        if !self.h2e { v.extend_from_slice(&self.token); }
        v.extend_from_slice(&self.scalar); v.extend_from_slice(&self.element);
        if self.h2e && !self.token.is_empty() { v.extend_from_slice(&[255, self.token.len() as u8 + 1, 93]); v.extend_from_slice(&self.token); }
        v
    }

    /// The other side's commit message: both keys come out of it.
    pub fn committed(&mut self, b: &[u8]) -> Result<(), Fault> {
        if b.len() < 98 { return Err(if b.len() >= 2 && b[..2] != GROUP { Fault::Group } else { Fault::Short }); }
        if b[..2] != GROUP { return Err(Fault::Group); }
        let (sb, eb): ([u8; 32], [u8; 64]) = (b[2..34].try_into().unwrap(), b[34..98].try_into().unwrap());
        if self.peer == Some((sb, eb)) { return Ok(()); }
        let s = load(&sb);
        if sub4(&s, &N.m).1 == 0 || s[1] | s[2] | s[3] == 0 && s[0] < 2 { return Err(Fault::Scalar); }
        if sb == self.scalar || eb == self.element { return Err(Fault::Reflected); }
        let e = Point::parse(&eb).ok_or(Fault::Element)?;
        let k = self.pwe.mul(&s).add(&e).mul(&self.rand).bytes().ok_or(Fault::Element)?;
        let seed = hmac_sha256(&[0; 32], &[&k[..32]]);
        let sum = store(&N.add(&s, &load(&self.scalar)));
        let mut keys = [0; 64];
        kdf_sha256(&seed, b"SAE KCK and PMK", &sum, &mut keys);
        self.kck.copy_from_slice(&keys[..32]); self.pmk.copy_from_slice(&keys[32..]); self.pmkid.copy_from_slice(&sum[..16]);
        self.peer = Some((sb, eb));
        Ok(())
    }
    pub fn has_keys(&self) -> bool { self.peer.is_some() }
    pub fn pmk(&self) -> [u8; 32] { self.pmk }

    fn tag(&self, n: [u8; 2], own: bool) -> [u8; 32] {
        let (ps, pe) = self.peer.unwrap_or(([0; 32], [0; 64]));
        if own { hmac_sha256(&self.kck, &[&n, &self.scalar, &self.element, &ps, &pe]) } else { hmac_sha256(&self.kck, &[&n, &ps, &pe, &self.scalar, &self.element]) }
    }
    /// The confirm message, only with keys.
    pub fn confirm(&mut self) -> Vec<u8> {
        self.sent = self.sent.saturating_add(1);
        let n = self.sent.to_le_bytes();
        let mut v = n.to_vec();
        v.extend_from_slice(&self.tag(n, true));
        v
    }
    /// Does the other side know the passphrase?
    pub fn confirmed(&self, b: &[u8]) -> bool {
        if b.len() < 34 || self.peer.is_none() { return false; }
        self.tag([b[0], b[1]], false).iter().zip(&b[2..34]).fold(0, |d, (x, y)| d | x ^ y) == 0
    }
}

/// Does the arithmetic give what the standard says? Looked at once, before the
/// first network that needs it.
pub fn trusted() -> bool {
    use core::sync::atomic::{AtomicU8, Ordering::Relaxed};
    static SEEN: AtomicU8 = AtomicU8::new(0);
    if SEEN.load(Relaxed) == 0 {
        let ok = selftest();
        if !ok { crate::klog!("net: WARNING: the self-test of WPA3 (SAE) FAILED: it is not used"); }
        SEEN.store(if ok { 1 } else { 2 }, Relaxed);
    }
    SEEN.load(Relaxed) == 1
}

/// The vectors of IEEE 802.11-2020, annex J.10, as hostapd's tests have them.
pub fn selftest() -> bool {
    fn hex<const L: usize>(s: &str) -> [u8; L] { let mut r = [0; L]; for i in 0..L { r[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap_or(0); } r }
    let peer: [u8; 98] = hex("1300591b96f3397fb945100848e7b550543b6720d88337ee93fc49fd6df7e08b5223e71b9bb048d3873f20556953a96c91536fd8ee6ca9b4a68a148b056a909be03e83ae208f60f8ef5537858074db06687032399862999b511e0a1552a5fea317c2");
    let own: [u8; 98] = hex("13002e2c0f0db52440ad146d967114ce005ce1eab0aa2c2e5c2871b774f6c2575c65d5ad9e00829707aa36ba8b859738fc961d08243505f47c035376d7ac4bc8d7b95083bf43827d0fc31ed778dd3671fd21a46d1091d64b6f9a1e1272621325dbe1");
    let one = || -> Option<bool> {
        let pwe = hunt(b"mekmitasdigoat", &hex("4d3f2fffe387"), &hex("a5d8aa958e3c"))?;
        let mut s = Sae::with(pwe, false, load(&hex::<32>("992465fd3daa3c60aa6565b7f62a2a7f2e12dd12f198faf4fbed89d7ff1ace94")), load(&hex::<32>("9507a90f777a044d6a0830b91ea3d5dd70bece44e1acffb86983b5e1bf9fb322")))?;
        let same = s.commit() == own;
        s.committed(&peer).ok()?;
        Some(same && s.kck == hex::<32>("1e733f6d9bd53256287304338831b09a39406d121017073a5c30db36f36cb81a") && s.pmk == hex::<32>("4e4dfab1a2dd8ac1a91790f953faaa452ae5c6873ab75b63605ba663f8a7fe59") && s.pmkid == hex::<16>("8747a600eea3f9f22475df58ca1e5498"))
    };
    let two = || -> Option<bool> {
        let p = hash(b"mekmitasdigoat", b"psk4internet", b"byteme", &hex("00095b66ec1e"), &hex("000b6bd90246"))?;
        Some(p.bytes()? == hex::<64>("c93049b9e64000f848201649e999f2b5c22dea69b5632c9df4d633b8aa1f6c1e73634e94b53d82e7383a8d258199d9dc1a5ee8269d060382ccbf33e614ff59a0"))
    };
    one() == Some(true) && two() == Some(true)
}
