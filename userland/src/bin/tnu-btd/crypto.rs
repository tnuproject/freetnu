//! The Security Manager's functions (Bluetooth Core, Vol 3 Part H, 2.2) on
//! AES-128. Everything here is most significant byte first; the air is not.
use tnu::prelude::*;

fn xt(a: u8) -> u8 { (a << 1) ^ if a & 0x80 != 0 { 0x1b } else { 0 } }
fn mul(mut a: u8, mut b: u8) -> u8 { let mut r = 0; while b != 0 { if b & 1 != 0 { r ^= a; } a = xt(a); b >>= 1; } r }
/// The S-box, computed: the inverse (a^254), then the affine step.
fn sbox(a: u8) -> u8 {
    let (mut r, mut p, mut e) = (1u8, a, 254u8);
    while e != 0 { if e & 1 != 0 { r = mul(r, p); } p = mul(p, p); e >>= 1; }
    if a == 0 { r = 0; }
    r ^ r.rotate_left(1) ^ r.rotate_left(2) ^ r.rotate_left(3) ^ r.rotate_left(4) ^ 0x63
}

pub type B16 = [u8; 16];

pub fn aes(key: &B16, d: &B16) -> B16 {
    let mut t = [0u8; 256];
    for (i, x) in t.iter_mut().enumerate() { *x = sbox(i as u8); }
    let (mut k, mut s, mut rc) = (*key, *d, 1u8);
    for i in 0..16 { s[i] ^= k[i]; }
    for round in 1..=10 {
        let c = s;
        for i in 0..16 { s[i] = t[c[(i + 4 * (i % 4)) % 16] as usize]; }
        if round != 10 {
            for c in s.chunks_mut(4) {
                let (a, all) = ([c[0], c[1], c[2], c[3]], c[0] ^ c[1] ^ c[2] ^ c[3]);
                for i in 0..4 { c[i] = a[i] ^ all ^ xt(a[i] ^ a[(i + 1) % 4]); }
            }
        }
        for i in 0..4 { k[i] ^= t[k[12 + (i + 1) % 4] as usize]; }
        k[0] ^= rc;
        rc = xt(rc);
        for i in 4..16 { k[i] ^= k[i - 4]; }
        for i in 0..16 { s[i] ^= k[i]; }
    }
    s
}

fn dbl(a: &B16) -> B16 {
    let v = u128::from_be_bytes(*a);
    ((v << 1) ^ if v >> 127 != 0 { 0x87 } else { 0 }).to_be_bytes()
}
fn xor(a: &B16, b: &B16) -> B16 { let mut r = *a; for i in 0..16 { r[i] ^= b[i]; } r }

pub fn cmac(key: &B16, parts: &[&[u8]]) -> B16 {
    let m: Vec<u8> = parts.concat();
    let k1 = dbl(&aes(key, &[0; 16]));
    let n = m.len().div_ceil(16).max(1);
    let mut x = [0u8; 16];
    for i in 0..n {
        let b = &m[(i * 16).min(m.len())..((i + 1) * 16).min(m.len())];
        let mut l = [0u8; 16];
        l[..b.len()].copy_from_slice(b);
        if i == n - 1 { if b.len() == 16 { l = xor(&l, &k1); } else { l[b.len()] = 0x80; l = xor(&l, &dbl(&k1)); } }
        x = aes(key, &xor(&x, &l));
    }
    x
}

pub fn rev<const N: usize>(a: &[u8]) -> [u8; N] { let mut r = [0u8; N]; for i in 0..N { r[i] = a[N - 1 - i]; } r }

/// LE legacy pairing: the confirm value and the short term key
pub fn c1(k: &B16, r: &B16, preq: &[u8; 7], pres: &[u8; 7], iat: u8, ia: &[u8; 6], rat: u8, ra: &[u8; 6]) -> B16 {
    let mut p1 = [0u8; 16];
    p1[..7].copy_from_slice(&rev::<7>(pres)); p1[7..14].copy_from_slice(&rev::<7>(preq)); p1[14] = rat; p1[15] = iat;
    let mut p2 = [0u8; 16];
    p2[4..10].copy_from_slice(&rev::<6>(ia)); p2[10..].copy_from_slice(&rev::<6>(ra));
    aes(k, &xor(&aes(k, &xor(r, &p1)), &p2))
}
pub fn s1(k: &B16, r1: &B16, r2: &B16) -> B16 {
    let mut r = [0u8; 16];
    r[..8].copy_from_slice(&r1[8..]); r[8..].copy_from_slice(&r2[8..]);
    aes(k, &r)
}

/// LE Secure Connections
pub fn f4(u: &[u8; 32], v: &[u8; 32], x: &B16, z: u8) -> B16 { cmac(x, &[u, v, &[z]]) }
pub fn f5(w: &[u8; 32], n1: &B16, n2: &B16, a1: &[u8; 7], a2: &[u8; 7]) -> (B16, B16) {
    const SALT: B16 = [0x6C, 0x88, 0x83, 0x91, 0xAA, 0xF5, 0xA5, 0x38, 0x60, 0x37, 0x0B, 0xDB, 0x5A, 0x60, 0x83, 0xBE];
    let t = cmac(&SALT, &[w]);
    let f = |c: u8| cmac(&t, &[&[c], b"btle", n1, n2, a1, a2, &[1, 0]]);
    (f(0), f(1))
}
pub fn f6(w: &B16, n1: &B16, n2: &B16, r: &B16, io: &[u8; 3], a1: &[u8; 7], a2: &[u8; 7]) -> B16 { cmac(w, &[n1, n2, r, io, a1, a2]) }
pub fn g2(u: &[u8; 32], v: &[u8; 32], x: &B16, y: &B16) -> u32 { let c = cmac(x, &[u, v, y]); u32::from_be_bytes([c[12], c[13], c[14], c[15]]) % 1_000_000 }

/// Is this resolvable private address (least significant byte first) made with `irk`?
pub fn resolves(irk: &B16, addr: &[u8; 6]) -> bool {
    if addr[5] >> 6 != 1 { return false; }
    let mut p = [0u8; 16];
    p[13..].copy_from_slice(&rev::<3>(&addr[3..]));
    aes(irk, &p)[13..] == rev::<3>(&addr[..3])
}

/// The specification's own examples (Vol 3 Part H, Appendix D; RFC 4493).
pub fn selftest() -> bool {
    fn h<const N: usize>(s: &str) -> [u8; N] { let mut r = [0u8; N]; for i in 0..N { r[i] = u8::from_str_radix(&s[i * 2..i * 2 + 2], 16).unwrap_or(0); } r }
    let u = h::<32>("20b003d2f297be2c5e2c83a7e9f9a5b9eff49111acf4fddbcc0301480e359de6");
    let v = h::<32>("55188b3d32f6bb9a900afcfbeed4e72a59cb9ac2f19d7cfb6b4fdd49f47fc5fd");
    let x = h::<16>("d5cb8454d177733effffb2ec712baeab");
    let y = h::<16>("a6e8e7cc25a75f6e216583f7ff3dc4cf");
    let w = h::<32>("ec0234a357c8ad05341010a60a397d9b99796b13b4f866f1868d34f373bfa698");
    let (a1, a2) = (h::<7>("0056123737bfce"), h::<7>("00a713702dcfc1"));
    let (mk, ltk) = f5(&w, &x, &y, &a1, &a2);
    cmac(&h("2b7e151628aed2a6abf7158809cf4f3c"), &[]) == h("bb1d6929e95937287fa37d129b756746")
        && c1(&[0; 16], &h("5783D52156AD6F0E6388274EC6702EE0"), &rev(&h::<7>("07071000000101")), &rev(&h::<7>("05000800000302")), 1, &rev(&h::<6>("A1A2A3A4A5A6")), 0, &rev(&h::<6>("B1B2B3B4B5B6"))) == h("1e1e3fef878988ead2a74dc5bef13b86")
        && s1(&[0; 16], &h("000F0E0D0C0B0A091122334455667788"), &h("010203040506070899AABBCCDDEEFF00")) == h("9a1fe1f0e8b0f49b5b4216ae796da062")
        && f4(&u, &v, &x, 0) == h("f2c916f107a9bd1cf1eda1bea974872d")
        && ltk == h("6986791169d7cd23980522b594750a38") && mk == h("2965f176a1084a02fd3f6a20ce636e20")
        && f6(&mk, &x, &y, &h("12a3343bb453bb5408da42d20c2d0fc8"), &h("010102"), &a1, &a2) == h("e3c473989cd0e8c5d26c0b09da958f61")
        && g2(&u, &v, &x, &y) == 0x2f9ed5ba % 1_000_000
}
