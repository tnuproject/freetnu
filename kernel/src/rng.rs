//! The random number generator behind getrandom(2), /dev/random and
//! /dev/urandom: keys for ssh and TLS come from here.
//!
//! ChaCha20 with fast key erasure (as in OpenBSD's arc4random and Linux since
//! 5.17): each request takes one block from the generator's key, half of which
//! becomes the next key and half the key of this request. What was handed out
//! cannot be computed again from the state left in memory, and nobody can go
//! from output to state.
//!
//! Entropy: RDRAND, the time stamp counter's jitter while the first request
//! seeds the generator, the time of every timer tick and interrupt, and what
//! `add_entropy` gets from virtio-rng and from writes to /dev/random. All of
//! it is stirred in, none of it is trusted alone.
use crate::arch::cpu::{rdrand, rdtsc};
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use spin::Mutex;

struct State { key: [u32; 8], seeded: bool, requests: u64 }
static STATE: Mutex<State> = Mutex::new(State { key: [0; 8], seeded: false, requests: 0 });

/// Interrupt times, collected without a lock and stirred in by the next request.
static TIMES: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];
static NEXT: AtomicUsize = AtomicUsize::new(0);

/// One ChaCha20 block (RFC 8439).
fn block(key: &[u32; 8], counter: u32, nonce: [u32; 3]) -> [u32; 16] {
    let mut s = [0u32; 16];
    s[..4].copy_from_slice(&[0x6170_7865, 0x3320_646e, 0x7962_2d32, 0x6b20_6574]);
    s[4..12].copy_from_slice(key);
    s[12] = counter;
    s[13..].copy_from_slice(&nonce);
    let start = s;
    let quarter = |s: &mut [u32; 16], a: usize, b: usize, c: usize, d: usize| {
        s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(16);
        s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(12);
        s[a] = s[a].wrapping_add(s[b]); s[d] = (s[d] ^ s[a]).rotate_left(8);
        s[c] = s[c].wrapping_add(s[d]); s[b] = (s[b] ^ s[c]).rotate_left(7);
    };
    for _ in 0..10 {
        quarter(&mut s, 0, 4, 8, 12); quarter(&mut s, 1, 5, 9, 13); quarter(&mut s, 2, 6, 10, 14); quarter(&mut s, 3, 7, 11, 15);
        quarter(&mut s, 0, 5, 10, 15); quarter(&mut s, 1, 6, 11, 12); quarter(&mut s, 2, 7, 8, 13); quarter(&mut s, 3, 4, 9, 14);
    }
    for i in 0..16 { s[i] = s[i].wrapping_add(start[i]); }
    s
}

impl State {
    /// Stir words into the key. The key goes through a block each time: input
    /// chosen by somebody who does not know the key tells them nothing.
    fn absorb(&mut self, words: &[u32]) {
        for c in words.chunks(8) {
            for (k, w) in self.key.iter_mut().zip(c) { *k ^= *w; }
            let b = block(&self.key, 0, [0x7374_6972, c.len() as u32, 0]);
            self.key.copy_from_slice(&b[..8]);
        }
    }
    fn absorb64(&mut self, v: u64) { self.absorb(&[v as u32, (v >> 32) as u32]); }

    fn seed(&mut self) {
        // how long a block takes varies with caches, interrupts and frequency
        for _ in 0..512 { self.absorb64(rdtsc()); }
        let mut hw = 0;
        for _ in 0..64 {
            if hw == 8 { break; }
            if let Some(r) = rdrand() { self.absorb64(r); hw += 1; }
        }
        self.absorb64(self as *const _ as u64); // KASLR
        self.seeded = true;
        crate::klog!("random: ChaCha20 generator seeded ({})", if hw == 8 { "RDRAND, timing" } else { "timing only: this CPU has no RDRAND" });
    }

    /// The key of one request.
    fn request(&mut self) -> [u32; 8] {
        if !self.seeded { self.seed(); }
        for t in &TIMES { let v = t.load(Ordering::Relaxed); self.absorb64(v); }
        if let Some(r) = rdrand() { self.absorb64(r); }
        self.requests = self.requests.wrapping_add(1);
        let t = rdtsc();
        let b = block(&self.key, 1, [self.requests as u32, t as u32, (t >> 32) as u32]);
        let mut k = [0u32; 8];
        self.key.copy_from_slice(&b[..8]);
        k.copy_from_slice(&b[8..]);
        k
    }
}

pub fn random_bytes(buf: &mut [u8]) {
    // the lock is held for the key only: requests may be large
    let key = STATE.lock().request();
    for (i, chunk) in buf.chunks_mut(64).enumerate() {
        let b = block(&key, i as u32, [0; 3]);
        for (d, w) in chunk.chunks_mut(4).zip(b) { d.copy_from_slice(&w.to_le_bytes()[..d.len()]); }
    }
}

/// Stir bytes in (virtio-rng, writes to /dev/random). False when the generator
/// is in use right now: the caller (the timer tick) keeps them and tries again.
pub fn add_entropy(data: &[u8]) -> bool {
    let Some(mut s) = STATE.try_lock() else { return false };
    for c in data.chunks(32) {
        let mut w = [0u32; 8];
        for (w, b) in w.iter_mut().zip(c.chunks(4)) { let mut x = [0u8; 4]; x[..b.len()].copy_from_slice(b); *w = u32::from_le_bytes(x); }
        s.absorb(&w);
    }
    true
}

/// The time of an interrupt. Called from the handlers: no lock, no loop.
#[inline]
pub fn interrupt() {
    let t = &TIMES[NEXT.fetch_add(1, Ordering::Relaxed) & 3];
    t.store(t.load(Ordering::Relaxed).rotate_left(7).wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ rdtsc(), Ordering::Relaxed);
}

/// RFC 8439, 2.3.2.
pub fn selftest() -> bool {
    let mut key = [0u32; 8];
    for (i, k) in key.iter_mut().enumerate() { let b = 4 * i as u32; *k = b | (b + 1) << 8 | (b + 2) << 16 | (b + 3) << 24; }
    let b = block(&key, 1, [0x0900_0000, 0x4a00_0000, 0]);
    b[0] == 0xe4e7_f110 && b[1] == 0x1559_3bd1 && b[15] == 0x4e3c_50a2
}
