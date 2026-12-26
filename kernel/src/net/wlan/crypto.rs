//! Crypto needed by IEEE 802.11i (WPA2-PSK / CCMP): SHA-1, HMAC-SHA1,
//! PBKDF2, the 802.11 PRF, AES-128, AES key wrap (RFC 3394) and CCM.
use alloc::vec::Vec;

// ------------------------------------------------------------ SHA-1

pub fn sha1(data: &[u8]) -> [u8; 20] { sha1_parts(&[data]) }

pub fn sha1_parts(parts: &[&[u8]]) -> [u8; 20] {
    let mut h: [u32; 5] = [0x67452301, 0xEFCDAB89, 0x98BADCFE, 0x10325476, 0xC3D2E1F0];
    let total: usize = parts.iter().map(|p| p.len()).sum();
    let mut msg: Vec<u8> = Vec::with_capacity(total + 72);
    for p in parts { msg.extend_from_slice(p); }
    msg.push(0x80);
    while msg.len() % 64 != 56 { msg.push(0); }
    msg.extend_from_slice(&((total as u64) * 8).to_be_bytes());
    for chunk in msg.chunks(64) {
        let mut w = [0u32; 80];
        for i in 0..16 { w[i] = u32::from_be_bytes([chunk[i * 4], chunk[i * 4 + 1], chunk[i * 4 + 2], chunk[i * 4 + 3]]); }
        for i in 16..80 { w[i] = (w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1); }
        let (mut a, mut b, mut c, mut d, mut e) = (h[0], h[1], h[2], h[3], h[4]);
        for i in 0..80 {
            let (f, k) = match i {
                0..=19 => ((b & c) | (!b & d), 0x5A827999),
                20..=39 => (b ^ c ^ d, 0x6ED9EBA1),
                40..=59 => ((b & c) | (b & d) | (c & d), 0x8F1BBCDC),
                _ => (b ^ c ^ d, 0xCA62C1D6),
            };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(e).wrapping_add(k).wrapping_add(w[i]);
            e = d; d = c; c = b.rotate_left(30); b = a; a = t;
        }
        h[0] = h[0].wrapping_add(a); h[1] = h[1].wrapping_add(b); h[2] = h[2].wrapping_add(c); h[3] = h[3].wrapping_add(d); h[4] = h[4].wrapping_add(e);
    }
    let mut out = [0u8; 20];
    for i in 0..5 { out[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes()); }
    out
}

pub fn hmac_sha1(key: &[u8], parts: &[&[u8]]) -> [u8; 20] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..20].copy_from_slice(&sha1(key)); } else { k[..key.len()].copy_from_slice(key); }
    let mut ipad = [0u8; 64];
    let mut opad = [0u8; 64];
    for i in 0..64 { ipad[i] = k[i] ^ 0x36; opad[i] = k[i] ^ 0x5c; }
    let mut v: Vec<&[u8]> = alloc::vec![&ipad[..]];
    v.extend_from_slice(parts);
    let inner = sha1_parts(&v);
    sha1_parts(&[&opad, &inner])
}

/// PMK = PBKDF2-HMAC-SHA1(passphrase, ssid, 4096, 32)
pub fn pbkdf2_sha1(pass: &[u8], salt: &[u8], iter: u32, out: &mut [u8]) {
    for (bi, block) in out.chunks_mut(20).enumerate() {
        let idx = (bi as u32 + 1).to_be_bytes();
        let mut u = hmac_sha1(pass, &[salt, &idx]);
        let mut t = u;
        for _ in 1..iter {
            u = hmac_sha1(pass, &[&u]);
            for j in 0..20 { t[j] ^= u[j]; }
        }
        block.copy_from_slice(&t[..block.len()]);
    }
}

/// IEEE 802.11 PRF (HMAC-SHA1 based).
pub fn prf(key: &[u8], label: &[u8], data: &[u8], out: &mut [u8]) {
    for (i, block) in out.chunks_mut(20).enumerate() {
        let h = hmac_sha1(key, &[label, &[0], data, &[i as u8]]);
        block.copy_from_slice(&h[..block.len()]);
    }
}

// ------------------------------------------------------------ AES-128

const SBOX: [u8; 256] = {
    let mut s = [0u8; 256];
    let mut p: u8 = 1;
    let mut q: u8 = 1;
    loop {
        // multiply p by 3
        p = p ^ (p << 1) ^ if p & 0x80 != 0 { 0x1B } else { 0 };
        // divide q by 3
        q ^= q << 1; q ^= q << 2; q ^= q << 4;
        if q & 0x80 != 0 { q ^= 0x09; }
        let x = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4);
        s[p as usize] = x ^ 0x63;
        if p == 1 { break; }
    }
    s[0] = 0x63;
    s
};

const INV_SBOX: [u8; 256] = {
    let mut inv = [0u8; 256];
    let mut i = 0;
    while i < 256 { inv[SBOX[i] as usize] = i as u8; i += 1; }
    inv
};

#[inline] fn xtime(x: u8) -> u8 { (x << 1) ^ if x & 0x80 != 0 { 0x1B } else { 0 } }
fn gmul(mut a: u8, mut b: u8) -> u8 { let mut r = 0; while b != 0 { if b & 1 != 0 { r ^= a; } a = xtime(a); b >>= 1; } r }

pub struct Aes128 { rk: [[u8; 16]; 11] }

impl Aes128 {
    pub fn new(key: &[u8; 16]) -> Aes128 {
        let mut w = [[0u8; 4]; 44];
        for i in 0..4 { w[i].copy_from_slice(&key[i * 4..i * 4 + 4]); }
        let mut rcon = 1u8;
        for i in 4..44 {
            let mut t = w[i - 1];
            if i % 4 == 0 {
                t = [SBOX[t[1] as usize] ^ rcon, SBOX[t[2] as usize], SBOX[t[3] as usize], SBOX[t[0] as usize]];
                rcon = xtime(rcon);
            }
            for j in 0..4 { w[i][j] = w[i - 4][j] ^ t[j]; }
        }
        let mut rk = [[0u8; 16]; 11];
        for r in 0..11 { for c in 0..4 { rk[r][c * 4..c * 4 + 4].copy_from_slice(&w[r * 4 + c]); } }
        Aes128 { rk }
    }

    pub fn encrypt(&self, b: &mut [u8; 16]) {
        for i in 0..16 { b[i] ^= self.rk[0][i]; }
        for r in 1..11 {
            for x in b.iter_mut() { *x = SBOX[*x as usize]; }
            // shift rows (column-major state)
            let t = *b;
            for c in 0..4 { for rr in 0..4 { b[c * 4 + rr] = t[((c + rr) % 4) * 4 + rr]; } }
            if r != 10 {
                for c in 0..4 {
                    let a = [b[c * 4], b[c * 4 + 1], b[c * 4 + 2], b[c * 4 + 3]];
                    let all = a[0] ^ a[1] ^ a[2] ^ a[3];
                    for i in 0..4 { b[c * 4 + i] = a[i] ^ all ^ xtime(a[i] ^ a[(i + 1) % 4]); }
                }
            }
            for i in 0..16 { b[i] ^= self.rk[r][i]; }
        }
    }

    pub fn decrypt(&self, b: &mut [u8; 16]) {
        for i in 0..16 { b[i] ^= self.rk[10][i]; }
        for r in (0..10).rev() {
            let t = *b;
            for c in 0..4 { for rr in 0..4 { b[((c + rr) % 4) * 4 + rr] = t[c * 4 + rr]; } }
            for x in b.iter_mut() { *x = INV_SBOX[*x as usize]; }
            for i in 0..16 { b[i] ^= self.rk[r][i]; }
            if r != 0 {
                for c in 0..4 {
                    let a = [b[c * 4], b[c * 4 + 1], b[c * 4 + 2], b[c * 4 + 3]];
                    for i in 0..4 {
                        b[c * 4 + i] = gmul(a[i], 14) ^ gmul(a[(i + 1) % 4], 11) ^ gmul(a[(i + 2) % 4], 13) ^ gmul(a[(i + 3) % 4], 9);
                    }
                }
            }
        }
    }
}

/// RFC 3394 AES key wrap (used by the test access point's authenticator).
pub fn aes_wrap(kek: &[u8; 16], data: &[u8]) -> Vec<u8> {
    let n = data.len() / 8;
    let aes = Aes128::new(kek);
    let mut a = [0xA6u8; 8];
    let mut r: Vec<[u8; 8]> = (0..n).map(|i| { let mut x = [0u8; 8]; x.copy_from_slice(&data[i * 8..i * 8 + 8]); x }).collect();
    for j in 0..6 {
        for i in 0..n {
            let mut b = [0u8; 16];
            b[..8].copy_from_slice(&a);
            b[8..].copy_from_slice(&r[i]);
            aes.encrypt(&mut b);
            let t = (n * j + i + 1) as u64;
            a = (u64::from_be_bytes(b[..8].try_into().unwrap()) ^ t).to_be_bytes();
            r[i].copy_from_slice(&b[8..]);
        }
    }
    let mut out = a.to_vec();
    for x in r { out.extend_from_slice(&x); }
    out
}

/// RFC 3394 AES key unwrap.
pub fn aes_unwrap(kek: &[u8; 16], data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 24 || data.len() % 8 != 0 { return None; }
    let n = data.len() / 8 - 1;
    let aes = Aes128::new(kek);
    let mut a = [0u8; 8];
    a.copy_from_slice(&data[..8]);
    let mut r: Vec<[u8; 8]> = (0..n).map(|i| { let mut x = [0u8; 8]; x.copy_from_slice(&data[8 + i * 8..16 + i * 8]); x }).collect();
    for j in (0..6).rev() {
        for i in (0..n).rev() {
            let t = (n * j + i + 1) as u64;
            let mut b = [0u8; 16];
            let at = u64::from_be_bytes(a) ^ t;
            b[..8].copy_from_slice(&at.to_be_bytes());
            b[8..].copy_from_slice(&r[i]);
            aes.decrypt(&mut b);
            a.copy_from_slice(&b[..8]);
            r[i].copy_from_slice(&b[8..]);
        }
    }
    if a != [0xA6; 8] { return None; }
    Some(r.concat())
}

// ------------------------------------------------------------ CCM (M=8, L=2)

fn ccm_mac(aes: &Aes128, nonce: &[u8; 13], aad: &[u8], msg: &[u8]) -> [u8; 16] {
    let mut x = [0u8; 16];
    x[0] = 0x59;
    x[1..14].copy_from_slice(nonce);
    x[14..16].copy_from_slice(&(msg.len() as u16).to_be_bytes());
    aes.encrypt(&mut x);
    let mut a = Vec::with_capacity(aad.len() + 2);
    a.extend_from_slice(&(aad.len() as u16).to_be_bytes());
    a.extend_from_slice(aad);
    for chunk in a.chunks(16).chain(msg.chunks(16)) {
        for (i, b) in chunk.iter().enumerate() { x[i] ^= b; }
        aes.encrypt(&mut x);
    }
    x
}

fn ccm_ctr(aes: &Aes128, nonce: &[u8; 13], i: u16) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[0] = 0x01;
    a[1..14].copy_from_slice(nonce);
    a[14..16].copy_from_slice(&i.to_be_bytes());
    aes.encrypt(&mut a);
    a
}

pub fn ccm_encrypt(key: &[u8; 16], nonce: &[u8; 13], aad: &[u8], msg: &[u8]) -> Vec<u8> {
    let aes = Aes128::new(key);
    let t = ccm_mac(&aes, nonce, aad, msg);
    let mut out = Vec::with_capacity(msg.len() + 8);
    for (k, chunk) in msg.chunks(16).enumerate() {
        let s = ccm_ctr(&aes, nonce, k as u16 + 1);
        for (i, b) in chunk.iter().enumerate() { out.push(b ^ s[i]); }
    }
    let s0 = ccm_ctr(&aes, nonce, 0);
    for i in 0..8 { out.push(t[i] ^ s0[i]); }
    out
}

pub fn ccm_decrypt(key: &[u8; 16], nonce: &[u8; 13], aad: &[u8], data: &[u8]) -> Option<Vec<u8>> {
    if data.len() < 8 { return None; }
    let aes = Aes128::new(key);
    let (ct, mic) = data.split_at(data.len() - 8);
    let mut msg = Vec::with_capacity(ct.len());
    for (k, chunk) in ct.chunks(16).enumerate() {
        let s = ccm_ctr(&aes, nonce, k as u16 + 1);
        for (i, b) in chunk.iter().enumerate() { msg.push(b ^ s[i]); }
    }
    let t = ccm_mac(&aes, nonce, aad, &msg);
    let s0 = ccm_ctr(&aes, nonce, 0);
    let mut diff = 0u8;
    for i in 0..8 { diff |= (t[i] ^ s0[i]) ^ mic[i]; }
    if diff != 0 { return None; }
    Some(msg)
}

pub fn sha256_parts(parts: &[&[u8]]) -> [u8; 32] { crate::drivers::block::aes::sha256(&parts.concat()) }

pub fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> [u8; 32] {
    let mut k = [0u8; 64];
    if key.len() > 64 { k[..32].copy_from_slice(&sha256_parts(&[key])); } else { k[..key.len()].copy_from_slice(key); }
    let (mut i, mut o) = ([0x36u8; 64], [0x5cu8; 64]);
    for n in 0..64 { i[n] ^= k[n]; o[n] ^= k[n]; }
    sha256_parts(&[&o, &sha256_parts(&[&i, &parts.concat()])])
}

/// KDF-Hash-Length of 802.11-2020 12.7.1.7.2, with SHA-256.
pub fn kdf_sha256(key: &[u8], label: &[u8], context: &[u8], out: &mut [u8]) {
    let bits = (out.len() as u16 * 8).to_le_bytes();
    for (n, c) in out.chunks_mut(32).enumerate() { c.copy_from_slice(&hmac_sha256(key, &[&(n as u16 + 1).to_le_bytes(), label, context, &bits])[..c.len()]); }
}

/// AES-128-CMAC (RFC 4493).
pub fn cmac(key: &[u8; 16], parts: &[&[u8]]) -> [u8; 16] {
    let aes = Aes128::new(key);
    let twice = |b: [u8; 16]| { let v = u128::from_be_bytes(b); (v << 1 ^ if v >> 127 == 1 { 0x87 } else { 0 }).to_be_bytes() };
    let mut k = [0u8; 16];
    aes.encrypt(&mut k);
    k = twice(k);
    let mut m = parts.concat();
    if m.is_empty() || m.len() % 16 != 0 { k = twice(k); m.push(0x80); while m.len() % 16 != 0 { m.push(0); } }
    let last = m.len() - 16;
    for n in 0..16 { m[last + n] ^= k[n]; }
    let mut t = [0u8; 16];
    for c in m.chunks(16) { for n in 0..16 { t[n] ^= c[n]; } aes.encrypt(&mut t); }
    t
}

/// Known-answer self test (FIPS-197 and RFC 3394 vectors), run at boot.
pub fn selftest() -> bool {
    let key: [u8; 16] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15];
    let mut b: [u8; 16] = [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff];
    let aes = Aes128::new(&key);
    aes.encrypt(&mut b);
    let ok1 = b == [0x69, 0xc4, 0xe0, 0xd8, 0x6a, 0x7b, 0x04, 0x30, 0xd8, 0xcd, 0xb7, 0x80, 0x70, 0xb4, 0xc5, 0x5a];
    aes.decrypt(&mut b);
    let ok2 = b[0] == 0x00 && b[15] == 0xff;
    let wrapped = [0x1F, 0xA6, 0x8B, 0x0A, 0x81, 0x12, 0xB4, 0x47, 0xAE, 0xF3, 0x4B, 0xD8, 0xFB, 0x5A, 0x7B, 0x82, 0x9D, 0x3E, 0x86, 0x23, 0x71, 0xD2, 0xCF, 0xE5];
    let ok3 = aes_unwrap(&key, &wrapped).map(|k| k == [0x00, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 0x77, 0x88, 0x99, 0xaa, 0xbb, 0xcc, 0xdd, 0xee, 0xff]).unwrap_or(false);
    let ok4 = sha1(b"abc")[..4] == [0xa9, 0x99, 0x3e, 0x36];
    // RFC 4493 (examples 1 and 3), RFC 4231 (test case 2)
    let k = 0x2b7e151628aed2a6abf7158809cf4f3cu128.to_be_bytes();
    let m = [0x6bc1bee22e409f96e93d7e117393172au128, 0xae2d8a571e03ac9c9eb76fac45af8e51, 0x30c81c46a35ce411e5fbc1191a0a52ef].map(|v| v.to_be_bytes()).concat();
    let ok5 = u128::from_be_bytes(cmac(&k, &[])) == 0xbb1d6929e95937287fa37d129b756746 && u128::from_be_bytes(cmac(&k, &[&m[..7], &m[7..40]])) == 0xdfa66747de9ae63030ca32611497c827;
    let ok6 = hmac_sha256(b"Jefe", &[b"what do ya want ", b"for nothing?"])[..8] == [0x5b, 0xdc, 0xc1, 0x46, 0xbf, 0x60, 0x75, 0x4e];
    ok1 && ok2 && ok3 && ok4 && ok5 && ok6
}
