//! From a passphrase to a key: PBKDF2 with HMAC-SHA-256 or -512 (RFC 8018)
//! and Argon2i and Argon2id (RFC 9106) with BLAKE2b (RFC 7693). Only `luks`
//! uses it. This file needs nothing of the kernel: its tests run on any
//! machine (`rustc --test --edition 2021 kdf.rs`).
extern crate alloc;
use alloc::vec::Vec;

pub fn wipe(b: &mut [u8]) { for x in b { unsafe { core::ptr::write_volatile(x, 0); } } }

// ------------------------------------------------------------------ SHA-2

/// The first bits of the fractional parts of the square (`cube`: cube) roots
/// of the first primes are the constants of SHA-2.
const fn root(p: u128, cube: bool, bits: u32) -> u64 {
    // the largest r with r^n <= p * 2^(n * bits), found bit by bit; r has at
    // most 5 bits before the point, so products are taken in two halves
    let (mut r, mut b) = (0u128, bits + 5);
    loop {
        let t = r | 1 << b;
        let (hi, lo) = wide(t, t);
        let (hi, lo) = if cube { let (h, l) = wide(lo, t); (h + hi * t, l) } else { (hi, lo) };
        // p << (n * bits), as (hi, lo)
        let s = bits * if cube { 3 } else { 2 };
        let (ph, pl) = if s >= 128 { (p << (s - 128), 0) } else { (p >> (128 - s), p << s) };
        if hi < ph || hi == ph && lo <= pl { r = t; }
        if b == 0 { break; }
        b -= 1;
    }
    if bits == 64 { r as u64 } else { r as u64 & 0xffff_ffff }
}
/// a * b as (high, low) 128 bits.
const fn wide(a: u128, b: u128) -> (u128, u128) {
    const M: u128 = u64::MAX as u128;
    let (al, ah, bl, bh) = (a & M, a >> 64, b & M, b >> 64);
    let (ll, lh, hl) = (al * bl, al * bh, ah * bl);
    let mid = (ll >> 64) + (lh & M) + (hl & M);
    (ah * bh + (lh >> 64) + (hl >> 64) + (mid >> 64), ll & M | mid << 64)
}
const fn prime(n: usize) -> u128 {
    let (mut p, mut k) = (2u128, 0);
    loop {
        let (mut d, mut yes) = (2, true);
        while d * d <= p { if p % d == 0 { yes = false; } d += 1; }
        if yes { if k == n { return p; } k += 1; }
        p += 1;
    }
}
const fn table32() -> ([u32; 64], [u32; 8]) {
    let (mut k, mut h, mut i) = ([0; 64], [0; 8], 0);
    while i < 64 { k[i] = root(prime(i), true, 32) as u32; if i < 8 { h[i] = root(prime(i), false, 32) as u32; } i += 1; }
    (k, h)
}
const fn table64() -> ([u64; 80], [u64; 8]) {
    let (mut k, mut h, mut i) = ([0; 80], [0; 8], 0);
    while i < 80 { k[i] = root(prime(i), true, 64); if i < 8 { h[i] = root(prime(i), false, 64); } i += 1; }
    (k, h)
}
static T32: ([u32; 64], [u32; 8]) = table32();
static T64: ([u64; 80], [u64; 8]) = table64();

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hash { Sha256, Sha512 }

impl Hash {
    pub fn named(s: &str) -> Option<Hash> { match s { "sha256" => Some(Hash::Sha256), "sha512" => Some(Hash::Sha512), _ => None } }
    pub fn size(self) -> usize { match self { Hash::Sha256 => 32, _ => 64 } }
    fn block(self) -> usize { match self { Hash::Sha256 => 64, _ => 128 } }
}

/// The state of a hash; SHA-256 uses the low halves.
#[derive(Clone, Copy)]
struct Sha(Hash, [u64; 8]);

impl Sha {
    fn new(h: Hash) -> Sha { let mut s = [0; 8]; for i in 0..8 { s[i] = match h { Hash::Sha256 => T32.1[i] as u64, _ => T64.1[i] }; } Sha(h, s) }
    /// One block, as the words it is made of.
    fn words(&mut self, first: &[u64; 16]) {
        match self.0 {
            Hash::Sha256 => {
                let mut w = [0u32; 64];
                for i in 0..16 { w[i] = first[i] as u32; }
                for i in 16..64 {
                    let (a, b) = (w[i - 15], w[i - 2]);
                    w[i] = w[i - 16].wrapping_add(w[i - 7]).wrapping_add(a.rotate_right(7) ^ a.rotate_right(18) ^ a >> 3).wrapping_add(b.rotate_right(17) ^ b.rotate_right(19) ^ b >> 10);
                }
                let mut s = self.1.map(|x| x as u32);
                for i in 0..64 {
                    let t1 = s[7].wrapping_add(s[4].rotate_right(6) ^ s[4].rotate_right(11) ^ s[4].rotate_right(25)).wrapping_add(s[4] & s[5] ^ !s[4] & s[6]).wrapping_add(T32.0[i]).wrapping_add(w[i]);
                    let t2 = (s[0].rotate_right(2) ^ s[0].rotate_right(13) ^ s[0].rotate_right(22)).wrapping_add(s[0] & s[1] ^ s[0] & s[2] ^ s[1] & s[2]);
                    s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]];
                }
                for i in 0..8 { self.1[i] = (self.1[i] as u32).wrapping_add(s[i]) as u64; }
            }
            Hash::Sha512 => {
                let mut w = [0u64; 80];
                w[..16].copy_from_slice(first);
                for i in 16..80 {
                    let (a, b) = (w[i - 15], w[i - 2]);
                    w[i] = w[i - 16].wrapping_add(w[i - 7]).wrapping_add(a.rotate_right(1) ^ a.rotate_right(8) ^ a >> 7).wrapping_add(b.rotate_right(19) ^ b.rotate_right(61) ^ b >> 6);
                }
                let mut s = self.1;
                for i in 0..80 {
                    let t1 = s[7].wrapping_add(s[4].rotate_right(14) ^ s[4].rotate_right(18) ^ s[4].rotate_right(41)).wrapping_add(s[4] & s[5] ^ !s[4] & s[6]).wrapping_add(T64.0[i]).wrapping_add(w[i]);
                    let t2 = (s[0].rotate_right(28) ^ s[0].rotate_right(34) ^ s[0].rotate_right(39)).wrapping_add(s[0] & s[1] ^ s[0] & s[2] ^ s[1] & s[2]);
                    s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]];
                }
                for i in 0..8 { self.1[i] = self.1[i].wrapping_add(s[i]); }
            }
        }
    }
    fn bytes(&mut self, b: &[u8]) {
        let mut w = [0u64; 16];
        let k = self.0.block() / 16;
        for (w, c) in w.iter_mut().zip(b.chunks_exact(k)) { *w = c.iter().fold(0, |a, &x| a << 8 | x as u64); }
        self.words(&w);
        w = [0; 16];
        core::hint::black_box(&w);
    }
    fn out(&self) -> Vec<u8> {
        let k = self.0.size() / 8;
        self.1.iter().flat_map(|w| w.to_be_bytes()[8 - k..].to_vec()).collect()
    }
    /// The end of a message of which `done` bytes (whole blocks) are in already.
    fn finish(mut self, tail: &[u8], done: usize) -> Sha {
        let b = self.0.block();
        let mut m = tail.to_vec();
        m.push(0x80);
        while m.len() % b != b - b / 8 { m.push(0); }
        m.resize(m.len() + b / 8 - 8, 0);
        m.extend_from_slice(&((tail.len() + done) as u64 * 8).to_be_bytes());
        for c in m.chunks_exact(b) { self.bytes(c); }
        wipe(&mut m);
        self
    }
}

pub fn hash(h: Hash, data: &[u8]) -> Vec<u8> { Sha::new(h).finish(data, 0).out() }

/// PBKDF2 with HMAC. `rest`: called now and then.
pub fn pbkdf2(h: Hash, pass: &[u8], salt: &[u8], rounds: u32, out: &mut [u8], rest: &mut dyn FnMut()) {
    let b = h.block();
    let mut key = if pass.len() > b { hash(h, pass) } else { pass.to_vec() };
    key.resize(b, 0);
    let half = |x: u8, key: &[u8]| { let mut p: Vec<u8> = key.iter().map(|k| k ^ x).collect(); let mut s = Sha::new(h); s.bytes(&p); wipe(&mut p); s };
    let (inner, outer) = (half(0x36, &key), half(0x5c, &key));
    wipe(&mut key);
    // the second and later rounds hash one digest: one block each time, with
    // the same padding
    let n = h.size() / (b / 16);
    let mut pad = [0u64; 16];
    pad[n] = 1 << (b / 2 - 1);
    pad[15] = ((b + h.size()) * 8) as u64;
    let turn = |from: &Sha, d: &[u64; 8]| { let mut w = pad; w[..n].copy_from_slice(&d[..n]); let mut s = *from; s.words(&w); s.1 };
    for (i, o) in out.chunks_mut(h.size()).enumerate() {
        let mut m = salt.to_vec();
        m.extend_from_slice(&(i as u32 + 1).to_be_bytes());
        let mut blocks = inner;
        let whole = m.len() / b * b;
        for c in m[..whole].chunks_exact(b) { blocks.bytes(c); }
        let mut u = turn(&outer, &blocks.finish(&m[whole..], b + whole).1);
        let mut t = u;
        for r in 1..rounds {
            u = turn(&outer, &turn(&inner, &u));
            for k in 0..8 { t[k] ^= u[k]; }
            if r % 4096 == 0 { rest(); }
        }
        let all = Sha(h, t).out();
        o.copy_from_slice(&all[..o.len()]);
    }
}

// --------------------------------------------------------------- BLAKE2b

static SIGMA: [[u8; 16]; 10] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15], [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4], [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13], [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11], [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5], [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0]];

/// BLAKE2b without a key; `len` bytes of output.
fn blake2b(data: &[u8], len: usize) -> Vec<u8> {
    let iv = &T64.1;
    let mut h = *iv;
    h[0] ^= 0x0101_0000 ^ len as u64;
    let last = data.len().div_ceil(128).max(1) - 1;
    for i in 0..=last {
        let part = &data[i * 128..data.len().min(i * 128 + 128)];
        let mut b = [0u8; 128];
        b[..part.len()].copy_from_slice(part);
        let m: [u64; 16] = core::array::from_fn(|k| u64::from_le_bytes(b[k * 8..k * 8 + 8].try_into().unwrap()));
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&h);
        v[8..].copy_from_slice(iv);
        v[12] ^= (i * 128 + part.len()) as u64;
        if i == last { v[14] = !v[14]; }
        for r in 0..12 {
            let s = &SIGMA[r % 10];
            let mut g = |a: usize, b: usize, c: usize, d: usize, k: usize| {
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(m[s[k] as usize]); v[d] = (v[d] ^ v[a]).rotate_right(32);
                v[c] = v[c].wrapping_add(v[d]); v[b] = (v[b] ^ v[c]).rotate_right(24);
                v[a] = v[a].wrapping_add(v[b]).wrapping_add(m[s[k + 1] as usize]); v[d] = (v[d] ^ v[a]).rotate_right(16);
                v[c] = v[c].wrapping_add(v[d]); v[b] = (v[b] ^ v[c]).rotate_right(63);
            };
            for k in 0..4 { g(k, k + 4, k + 8, k + 12, k * 2); }
            for k in 0..4 { g(k, (k + 1) % 4 + 4, (k + 2) % 4 + 8, (k + 3) % 4 + 12, k * 2 + 8); }
        }
        for k in 0..8 { h[k] ^= v[k] ^ v[k + 8]; }
        wipe(&mut b);
    }
    h.iter().flat_map(|w| w.to_le_bytes()).take(len).collect()
}

/// The hash of variable length of Argon2 (H').
fn long(data: &[&[u8]], out: &mut [u8]) {
    let mut m = (out.len() as u32).to_le_bytes().to_vec();
    for d in data { m.extend_from_slice(d); }
    if out.len() <= 64 { out.copy_from_slice(&blake2b(&m, out.len())); wipe(&mut m); return; }
    let mut v = blake2b(&m, 64);
    wipe(&mut m);
    let mut at = 0;
    loop {
        out[at..at + 32].copy_from_slice(&v[..32]);
        at += 32;
        let left = out.len() - at;
        v = blake2b(&v, left.min(64));
        if left <= 64 { out[at..].copy_from_slice(&v); return; }
    }
}

// ---------------------------------------------------------------- Argon2

/// A block of 1 KiB.
pub type Block = [u64; 128];

#[inline(always)]
fn mix(v: &mut Block, i: [usize; 16]) {
    #[inline(always)]
    fn f(x: u64, y: u64) -> u64 { x.wrapping_add(y).wrapping_add(((x as u32 as u64) * (y as u32 as u64)) << 1) }
    let mut g = |a: usize, b: usize, c: usize, d: usize| {
        let (a, b, c, d) = (i[a], i[b], i[c], i[d]);
        v[a] = f(v[a], v[b]); v[d] = (v[d] ^ v[a]).rotate_right(32);
        v[c] = f(v[c], v[d]); v[b] = (v[b] ^ v[c]).rotate_right(24);
        v[a] = f(v[a], v[b]); v[d] = (v[d] ^ v[a]).rotate_right(16);
        v[c] = f(v[c], v[d]); v[b] = (v[b] ^ v[c]).rotate_right(63);
    };
    g(0, 4, 8, 12); g(1, 5, 9, 13); g(2, 6, 10, 14); g(3, 7, 11, 15);
    g(0, 5, 10, 15); g(1, 6, 11, 12); g(2, 7, 8, 13); g(3, 4, 9, 14);
}

/// `to` = G(a, b), over what was there with `xor`.
fn squeeze(a: &Block, b: &Block, to: &mut Block, xor: bool) {
    let mut r = [0u64; 128];
    for k in 0..128 { r[k] = a[k] ^ b[k]; }
    let mut z = r;
    for k in 0..8 { mix(&mut z, core::array::from_fn(|i| k * 16 + i)); }
    for k in 0..8 { mix(&mut z, core::array::from_fn(|i| k * 2 + i / 2 * 16 + i % 2)); }
    if xor { for k in 0..128 { to[k] ^= z[k] ^ r[k]; } } else { for k in 0..128 { to[k] = z[k] ^ r[k]; } }
}

/// How many blocks `argon2` needs for `memory` KiB in `lanes` lanes.
pub fn blocks(memory: u32, lanes: u32) -> usize { (memory / (4 * lanes) * 4 * lanes) as usize }

/// Argon2id (`id`) or Argon2i, version 1.3, one lane after the other. `m`:
/// `blocks(memory, lanes)` blocks to work in. `rest`: called now and then.
pub fn argon2(id: bool, pass: &[u8], salt: &[u8], passes: u32, memory: u32, lanes: u32, m: &mut [Block], out: &mut [u8], rest: &mut dyn FnMut()) {
    let kind = if id { 2u32 } else { 1 };
    let mut h = Vec::new();
    for v in [lanes, out.len() as u32, memory, passes, 0x13, kind, pass.len() as u32] { h.extend_from_slice(&v.to_le_bytes()); }
    h.extend_from_slice(pass);
    h.extend_from_slice(&(salt.len() as u32).to_le_bytes());
    h.extend_from_slice(salt);
    h.extend_from_slice(&[0; 8]);
    let mut h0 = blake2b(&h, 64);
    wipe(&mut h);
    let lanes = lanes as usize;
    let q = m.len() / lanes; // the length of a lane
    let seg = q / 4;
    let mut b = [0u8; 1024];
    for l in 0..lanes { for i in 0..2 {
        long(&[&h0, &(i as u32).to_le_bytes(), &(l as u32).to_le_bytes()], &mut b);
        for (w, c) in m[l * q + i].iter_mut().zip(b.chunks_exact(8)) { *w = u64::from_le_bytes(c.try_into().unwrap()); }
    } }
    wipe(&mut h0);
    wipe(&mut b);
    let zero = [0u64; 128];
    for pass in 0..passes as usize { for slice in 0..4 { for lane in 0..lanes {
        // where the other block comes from: from the data, or (against those
        // who watch the memory) from a counter
        let fixed = !id || pass == 0 && slice < 2;
        let mut count = zero;
        count[..6].copy_from_slice(&[pass as u64, lane as u64, slice as u64, m.len() as u64, passes as u64, kind as u64]);
        let mut from = zero;
        let first = if pass == 0 && slice == 0 { 2 } else { 0 };
        for i in first..seg {
            if fixed && (i % 128 == 0 || i == first) {
                count[6] += 1;
                let mut t = zero;
                squeeze(&zero, &count, &mut t, false);
                squeeze(&zero, &t, &mut from, false);
            }
            if i % 1024 == 0 { rest(); }
            let col = slice * seg + i;
            let cur = lane * q + col;
            let prev = if col == 0 { cur + q - 1 } else { cur - 1 };
            let r = if fixed { from[i % 128] } else { m[prev][0] };
            let (j1, j2) = (r & 0xffff_ffff, (r >> 32) as usize);
            let other = if pass == 0 && slice == 0 { lane } else { j2 % lanes };
            let same = other == lane;
            // the blocks there are to choose from: all that are ready, and
            // not the one before this one
            let ready = if pass == 0 { slice * seg } else { q - seg };
            let area = if same { ready + i - 1 } else { ready - (i == 0) as usize };
            let x = j1 * j1 >> 32;
            let back = area as u64 - 1 - (area as u64 * x >> 32);
            let start = if pass == 0 || slice == 3 { 0 } else { (slice + 1) * seg };
            let pick = other * q + (start + back as usize) % q;
            let (a, b) = (m[prev], m[pick]);
            squeeze(&a, &b, &mut m[cur], pass > 0);
        }
    } } }
    let mut last = m[q - 1];
    for l in 1..lanes { for k in 0..128 { last[k] ^= m[l * q + q - 1][k]; } }
    let mut b: Vec<u8> = last.iter().flat_map(|w| w.to_le_bytes()).collect();
    long(&[&b], out);
    wipe(&mut b);
}

#[cfg(test)]
mod tests {
    use super::*;
    fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{:02x}", x)).collect() }
    #[test]
    fn sha() {
        assert_eq!(hex(&hash(Hash::Sha256, b"abc")), "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad");
        assert_eq!(hex(&hash(Hash::Sha512, b"abc")), "ddaf35a193617abacc417349ae20413112e6fa4e89a97ea20a9eeee64b55d39a2192992a274fc1a836ba3c23a3feebbd454d4423643ce80e2a9ac94fa54ca49f");
        assert_eq!(hex(&blake2b(b"abc", 64)), "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923");
        for n in [55, 56, 63, 64, 111, 112, 127, 128, 200] { println!("{} {} {}", n, hex(&hash(Hash::Sha256, &vec![7; n])), hex(&hash(Hash::Sha512, &vec![7; n]))); }
    }
    #[test]
    fn derive() {
        for h in [Hash::Sha256, Hash::Sha512] { for (p, s, r, l) in [(3, 8, 1, 20), (70, 32, 1000, 64), (200, 60, 77, 100), (10, 200, 5, 130)] {
            let mut o = vec![0; l];
            pbkdf2(h, &vec![b'p'; p], &vec![b's'; s], r, &mut o, &mut || ());
            println!("pbkdf2 {:?} {} {} {} {} {}", h, p, s, r, l, hex(&o));
        } }
    }
    #[test]
    fn argon() {
        for (id, p, s, t, m, l, n) in [(true, 9, 16, 1, 64, 1, 32), (true, 9, 32, 3, 4097, 4, 64), (false, 5, 16, 4, 1000, 3, 32), (true, 40, 32, 4, 32768, 1, 64), (false, 40, 32, 2, 8200, 2, 100)] {
            let mut o = vec![0; n];
            argon2(id, &vec![b'p'; p], &vec![b's'; s], t, m, l, &mut vec![[0; 128]; blocks(m, l)], &mut o, &mut || ());
            println!("argon2 {} {} {} {} {} {} {} {}", id, p, s, t, m, l, n, hex(&o));
        }
    }
}
