//! AES for whole sectors: XTS (IEEE 1619) and CBC, with the processor's AES
//! instructions where it has them. Key lengths of 128, 192 and 256 bits.
use alloc::vec::Vec;

const fn xtime(a: u8) -> u8 { (a << 1) ^ (((a >> 7) & 1) * 0x1b) }
const fn mul(a: u8, b: u8) -> u8 {
    let (mut a, mut b, mut r) = (a, b, 0);
    while b != 0 { if b & 1 != 0 { r ^= a; } a = xtime(a); b >>= 1; }
    r
}
const fn sbox() -> [u8; 256] {
    // walk the field with a generator (3) and its inverse (0xf6) side by side
    let mut s = [0u8; 256];
    let (mut p, mut q) = (1u8, 1u8);
    loop {
        p = p ^ xtime(p);
        q ^= q << 1; q ^= q << 2; q ^= q << 4;
        if q & 0x80 != 0 { q ^= 0x09; }
        s[p as usize] = q ^ q.rotate_left(1) ^ q.rotate_left(2) ^ q.rotate_left(3) ^ q.rotate_left(4) ^ 0x63;
        if p == 1 { break; }
    }
    s[0] = 0x63;
    s
}
const SBOX: [u8; 256] = sbox();
const fn inverse() -> [u8; 256] { let mut r = [0u8; 256]; let mut i = 0; while i < 256 { r[SBOX[i] as usize] = i as u8; i += 1; } r }
const INV: [u8; 256] = inverse();
/// One column of a round, for the byte in row 0 (the others: turned).
const fn table(dec: bool) -> [u32; 256] {
    let mut t = [0u32; 256];
    let mut i = 0;
    while i < 256 {
        let s = if dec { INV[i] } else { SBOX[i] };
        t[i] = if dec { u32::from_le_bytes([mul(s, 14), mul(s, 9), mul(s, 13), mul(s, 11)]) } else { u32::from_le_bytes([mul(s, 2), s, s, mul(s, 3)]) };
        i += 1;
    }
    t
}
static TE: [u32; 256] = table(false);
static TD: [u32; 256] = table(true);

#[repr(C, align(16))]
struct Keys([[u8; 16]; 15]);

/// The round keys of one key, for both directions.
pub struct Aes { enc: Keys, dec: Keys, rounds: usize, ni: bool }

impl Drop for Aes {
    fn drop(&mut self) { for k in [&mut self.enc, &mut self.dec] { for b in k.0.iter_mut() { unsafe { core::ptr::write_volatile(b, [0; 16]); } } } }
}

/// Blocks worked on at the same time.
const N: usize = 4;
#[repr(C, align(16))]
struct Tweaks([[u8; 16]; 256]);

impl Aes {
    /// `ni`: use the processor's instructions (the caller knows it has them).
    pub fn new(key: &[u8], ni: bool) -> Option<Aes> {
        let nk = key.len() / 4;
        if !matches!(key.len(), 16 | 24 | 32) { return None; }
        let rounds = nk + 6;
        let mut w = [[0u8; 4]; 60];
        for i in 0..nk { w[i].copy_from_slice(&key[i * 4..i * 4 + 4]); }
        let mut rcon = 1;
        for i in nk..4 * (rounds + 1) {
            let mut t = w[i - 1];
            if i % nk == 0 { t.rotate_left(1); for b in &mut t { *b = SBOX[*b as usize]; } t[0] ^= rcon; rcon = xtime(rcon); }
            else if nk > 6 && i % nk == 4 { for b in &mut t { *b = SBOX[*b as usize]; } }
            for k in 0..4 { w[i][k] = w[i - nk][k] ^ t[k]; }
        }
        let (mut enc, mut dec) = (Keys([[0; 16]; 15]), Keys([[0; 16]; 15]));
        for r in 0..=rounds { for c in 0..4 { enc.0[r][c * 4..c * 4 + 4].copy_from_slice(&w[r * 4 + c]); } }
        // the equivalent inverse cipher: backwards, the inner ones mixed
        for r in 0..=rounds {
            dec.0[r] = enc.0[rounds - r];
            if r == 0 || r == rounds { continue; }
            for c in dec.0[r].chunks_exact_mut(4) {
                let a = [c[0], c[1], c[2], c[3]];
                for i in 0..4 { c[i] = mul(a[i], 14) ^ mul(a[(i + 1) & 3], 11) ^ mul(a[(i + 2) & 3], 13) ^ mul(a[(i + 3) & 3], 9); }
            }
        }
        for x in &mut w { unsafe { core::ptr::write_volatile(x, [0; 4]); } }
        Some(Aes { enc, dec, rounds, ni })
    }

    fn soft(&self, b: &mut [u8], dec: bool) {
        let (k, t, s, step) = if dec { (&self.dec, &TD, &INV, 3) } else { (&self.enc, &TE, &SBOX, 1) };
        let word = |k: &[u8; 16], c: usize| u32::from_le_bytes([k[c * 4], k[c * 4 + 1], k[c * 4 + 2], k[c * 4 + 3]]);
        let mut x = [0u32; 4];
        for c in 0..4 { x[c] = u32::from_le_bytes([b[c * 4], b[c * 4 + 1], b[c * 4 + 2], b[c * 4 + 3]]) ^ word(&k.0[0], c); }
        for r in 1..self.rounds {
            let mut y = [0u32; 4];
            for c in 0..4 {
                for i in 0..4 { y[c] ^= t[(x[(c + i * step) & 3] >> (8 * i)) as usize & 0xff].rotate_left(8 * i as u32); }
                y[c] ^= word(&k.0[r], c);
            }
            x = y;
        }
        for c in 0..4 {
            for i in 0..4 { b[c * 4 + i] = s[(x[(c + i * step) & 3] >> (8 * i)) as usize & 0xff] ^ k.0[self.rounds][c * 4 + i]; }
        }
    }

    /// Every block of `data` with its own of `tw` before and after.
    fn blocks(&self, data: &mut [u8], tw: &[[u8; 16]], dec: bool) {
        #[cfg(target_arch = "x86_64")]
        if self.ni {
            let whole = data.len() / 16 / N * N;
            if whole > 0 { unsafe { self.hard(data.as_mut_ptr(), tw.as_ptr() as *const u8, whole / N, dec); } }
            let rest = &mut data[whole * 16..];
            if !rest.is_empty() {
                let mut d = [0u8; 16 * N];
                let mut t = Tweaks([[0; 16]; 256]);
                d[..rest.len()].copy_from_slice(rest);
                t.0[..tw.len() - whole].copy_from_slice(&tw[whole..]);
                unsafe { self.hard(d.as_mut_ptr(), t.0.as_ptr() as *const u8, 1, dec); }
                let n = rest.len();
                rest.copy_from_slice(&d[..n]);
            }
            return;
        }
        for (b, t) in data.chunks_exact_mut(16).zip(tw) {
            for i in 0..16 { b[i] ^= t[i]; }
            self.soft(b, dec);
            for i in 0..16 { b[i] ^= t[i]; }
        }
    }

    /// `n` times four blocks. The registers hold a program's values: they are
    /// put back. (`tw` is on a 16 byte boundary.)
    #[cfg(target_arch = "x86_64")]
    unsafe fn hard(&self, data: *mut u8, tw: *const u8, n: usize, dec: bool) {
        let mut save = [0u8; 64];
        macro_rules! go { ($round:literal, $last:literal, $keys:expr) => {
            core::arch::asm!(
                "movups [{s}], xmm0", "movups [{s} + 16], xmm1", "movups [{s} + 32], xmm2", "movups [{s} + 48], xmm3",
                "2:",
                "movups xmm0, [{d}]", "movups xmm1, [{d} + 16]", "movups xmm2, [{d} + 32]", "movups xmm3, [{d} + 48]",
                "pxor xmm0, [{t}]", "pxor xmm1, [{t} + 16]", "pxor xmm2, [{t} + 32]", "pxor xmm3, [{t} + 48]",
                "pxor xmm0, [{k}]", "pxor xmm1, [{k}]", "pxor xmm2, [{k}]", "pxor xmm3, [{k}]",
                "mov {r}, 16",
                "3:",
                concat!($round, " xmm0, [{k} + {r}]"), concat!($round, " xmm1, [{k} + {r}]"), concat!($round, " xmm2, [{k} + {r}]"), concat!($round, " xmm3, [{k} + {r}]"),
                "add {r}, 16", "cmp {r}, {e}", "jne 3b",
                concat!($last, " xmm0, [{k} + {r}]"), concat!($last, " xmm1, [{k} + {r}]"), concat!($last, " xmm2, [{k} + {r}]"), concat!($last, " xmm3, [{k} + {r}]"),
                "pxor xmm0, [{t}]", "pxor xmm1, [{t} + 16]", "pxor xmm2, [{t} + 32]", "pxor xmm3, [{t} + 48]",
                "movups [{d}], xmm0", "movups [{d} + 16], xmm1", "movups [{d} + 32], xmm2", "movups [{d} + 48], xmm3",
                "add {d}, 64", "add {t}, 64", "dec {n}", "jnz 2b",
                "movups xmm0, [{s}]", "movups xmm1, [{s} + 16]", "movups xmm2, [{s} + 32]", "movups xmm3, [{s} + 48]",
                s = in(reg) save.as_mut_ptr(), d = inout(reg) data => _, t = inout(reg) tw => _, n = inout(reg) n => _,
                k = in(reg) $keys.0.as_ptr(), e = in(reg) self.rounds * 16, r = out(reg) _, options(nostack))
        } }
        if dec { go!("aesdec", "aesdeclast", self.dec) } else { go!("aesenc", "aesenclast", self.enc) }
    }

    /// One block, as in ECB.
    pub fn block(&self, b: &mut [u8; 16], dec: bool) { self.soft(b, dec); }
}

/// A sector (up to 4096 bytes) in XTS: `tweak` is the encrypted sector number.
pub fn xts(k: &Aes, mut tweak: [u8; 16], data: &mut [u8], dec: bool) {
    let mut t = Tweaks([[0; 16]; 256]);
    let n = data.len() / 16;
    for x in &mut t.0[..n] {
        *x = tweak;
        let v = u128::from_le_bytes(tweak);
        tweak = ((v << 1) ^ ((v >> 127) * 0x87)).to_le_bytes();
    }
    k.blocks(data, &t.0[..n], dec);
}

pub fn cbc(k: &Aes, iv: [u8; 16], data: &mut [u8], dec: bool) {
    let t = Tweaks([[0; 16]; 256]);
    if !dec {
        let mut last = iv;
        for b in data.chunks_exact_mut(16) {
            for i in 0..16 { b[i] ^= last[i]; }
            k.blocks(b, &t.0[..1], false);
            last.copy_from_slice(b);
        }
        return;
    }
    let old: Vec<u8> = data.to_vec();
    k.blocks(data, &t.0[..data.len() / 16], true);
    for (n, b) in data.chunks_exact_mut(16).enumerate() {
        for i in 0..16 { b[i] ^= if n == 0 { iv[i] } else { old[n * 16 - 16 + i] }; }
    }
}

/// SHA-256 (ESSIV makes its key with it).
pub fn sha256(data: &[u8]) -> [u8; 32] {
    // the first 32 bits of the fractional parts of the cube roots (k) and
    // square roots (h) of the first primes
    const fn root(p: u64, cube: bool) -> u32 {
        // the largest r with r^n <= p * 2^(32 n)
        let (mut lo, mut hi) = (0u128, 1u128 << 38);
        while lo + 1 < hi {
            let m = (lo + hi) / 2;
            let big = if cube { m * m > ((p as u128) << 96) / m } else { m * m > (p as u128) << 64 };
            if big { hi = m } else { lo = m }
        }
        lo as u32
    }
    const fn roots() -> ([u32; 64], [u32; 8]) {
        let (mut k, mut h) = ([0; 64], [0; 8]);
        let (mut n, mut p) = (0, 2u64);
        while n < 64 {
            let (mut d, mut prime) = (2, true);
            while d * d <= p { if p % d == 0 { prime = false; } d += 1; }
            if prime { k[n] = root(p, true); if n < 8 { h[n] = root(p, false); } n += 1; }
            p += 1;
        }
        (k, h)
    }
    const T: ([u32; 64], [u32; 8]) = roots();
    let mut h = T.1;
    let mut m = data.to_vec();
    m.push(0x80);
    while m.len() % 64 != 56 { m.push(0); }
    m.extend_from_slice(&(data.len() as u64 * 8).to_be_bytes());
    for c in m.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 { w[i] = u32::from_be_bytes([c[i * 4], c[i * 4 + 1], c[i * 4 + 2], c[i * 4 + 3]]); }
        for i in 16..64 {
            let (a, b) = (w[i - 15], w[i - 2]);
            w[i] = w[i - 16].wrapping_add(w[i - 7]).wrapping_add(a.rotate_right(7) ^ a.rotate_right(18) ^ a >> 3).wrapping_add(b.rotate_right(17) ^ b.rotate_right(19) ^ b >> 10);
        }
        let mut s = h;
        for i in 0..64 {
            let t1 = s[7].wrapping_add(s[4].rotate_right(6) ^ s[4].rotate_right(11) ^ s[4].rotate_right(25)).wrapping_add(s[4] & s[5] ^ !s[4] & s[6]).wrapping_add(T.0[i]).wrapping_add(w[i]);
            let t2 = (s[0].rotate_right(2) ^ s[0].rotate_right(13) ^ s[0].rotate_right(22)).wrapping_add(s[0] & s[1] ^ s[0] & s[2] ^ s[1] & s[2]);
            s = [t1.wrapping_add(t2), s[0], s[1], s[2], s[3].wrapping_add(t1), s[4], s[5], s[6]];
        }
        for i in 0..8 { h[i] = h[i].wrapping_add(s[i]); }
    }
    for b in &mut m { unsafe { core::ptr::write_volatile(b, 0); } }
    let mut o = [0u8; 32];
    for i in 0..8 { o[i * 4..i * 4 + 4].copy_from_slice(&h[i].to_be_bytes()); }
    o
}
