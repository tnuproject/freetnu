//! sndtest: play a test tone on a sound card (the first one) through the ALSA kernel
//! interface directly (no alsa-lib): checks the sound driver and the speakers.
//!   sndtest [seconds] [frequency] [card]
//!   sndtest -r [seconds] [card]     listen, and say what each side has heard
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::sys;
tnu::entry!(main);

const HW_PARAMS_SIZE: usize = 608;

fn ior(nr: u64, size: usize) -> u64 { (2u64 << 30) | ((size as u64) << 16) | (0x41 << 8) | nr }
fn iow(nr: u64, size: usize) -> u64 { (1u64 << 30) | ((size as u64) << 16) | (0x41 << 8) | nr }
fn iowr(nr: u64, size: usize) -> u64 { (3u64 << 30) | ((size as u64) << 16) | (0x41 << 8) | nr }
fn io(nr: u64) -> u64 { (0x41 << 8) | nr }

fn set_iv(b: &mut [u8], i: usize, min: u32, max: u32) {
    let o = 260 + 12 * (i - 8);
    b[o..o + 4].copy_from_slice(&min.to_le_bytes());
    b[o + 4..o + 8].copy_from_slice(&max.to_le_bytes());
    b[o + 8..o + 12].copy_from_slice(&0u32.to_le_bytes());
}
fn get_iv(b: &[u8], i: usize) -> (u32, u32) {
    let o = 260 + 12 * (i - 8);
    (u32::from_le_bytes(b[o..o + 4].try_into().unwrap()), u32::from_le_bytes(b[o + 4..o + 8].try_into().unwrap()))
}

/// sin(2*pi*t) for t in [0, 1), Bhaskara's approximation (no libm here)
fn sine(t: f64) -> f64 {
    let pi = core::f64::consts::PI;
    let (x, sign) = if t < 0.5 { (t * 2.0 * pi, 1.0) } else { ((t - 0.5) * 2.0 * pi, -1.0) };
    sign * 16.0 * x * (pi - x) / (5.0 * pi * pi - 4.0 * x * (pi - x))
}

/// One side of a recording: how loud, and how often it swings.
#[derive(Default)]
struct Ear { peak: i32, up: bool, first: u64, last: u64, waves: u64 }
impl Ear {
    fn hear(&mut self, at: u64, s: i32) {
        self.peak = self.peak.max(s.abs());
        let t = (self.peak / 4).max(8);
        if self.up { if s < -t { self.up = false; } return; }
        if s > t { self.up = true; if self.waves == 0 { self.first = at; } self.last = at; self.waves += 1; }
    }
    fn hz(&self, rate: u32) -> u64 { let t = self.last - self.first; if t == 0 { 0 } else { ((self.waves - 1) * rate as u64 + t / 2) / t } }
}

fn record(fd: i32, rate: u32, period: u32, secs: u32) -> i32 {
    let mut ears = [Ear::default(), Ear::default()];
    let mut chunk = vec![0u8; period as usize * 4];
    let (mut at, total) = (0u64, rate as u64 * secs as u64);
    while at < total {
        let mut x = [0u64; 3];
        x[1] = chunk.as_mut_ptr() as u64;
        x[2] = period as u64;
        let r = sys::ioctl(fd, ior(0x51, 24), x.as_mut_ptr() as u64);
        if r == -32 { eprintln!("sndtest: overrun, restarting"); sys::ioctl(fd, io(0x40), 0); continue; }
        if r < 0 { eprintln!("sndtest: READI failed ({})", r); return 1; }
        for i in 0..x[0] as usize {
            // (a microphone settles for a moment)
            if at + i as u64 >= rate as u64 / 4 { for c in 0..2 { ears[c].hear(at + i as u64, i16::from_le_bytes([chunk[i * 4 + c * 2], chunk[i * 4 + c * 2 + 1]]) as i32); } }
        }
        at += x[0];
    }
    for (name, e) in ["left", "right"].iter().zip(&ears) {
        if e.peak == 0 { println!("sndtest: {}: silence", name); } else { println!("sndtest: {}: {} % of the loudest, {} Hz", name, (e.peak * 100 + 16384) / 32768, e.hz(rate)); }
    }
    0
}

fn main() -> i32 {
    let mut a = tnu::env::args();
    let listen = a.get(1).is_some_and(|s| s == "-r");
    // (the same places as for a tone, whose frequency there is not)
    if listen { a.remove(1); a.insert(2.min(a.len()), String::from("0")); }
    let secs: u32 = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(2);
    let freq: f64 = a.get(2).and_then(|s| s.parse::<u32>().ok()).unwrap_or(440) as f64;
    let card: u32 = a.get(3).and_then(|s| s.parse().ok()).unwrap_or(0);
    let dev = format!("/dev/snd/pcmC{}D0{}", card, if listen { "c" } else { "p" });
    let fd = sys::open(&dev, sys::O_RDWR, 0) as i32;
    if fd < 0 { eprintln!("sndtest: {}: no sound card (cat /proc/driver/sound)", dev); return 1; }
    let mut p = vec![0u8; HW_PARAMS_SIZE];
    // everything allowed: masks all ones, intervals 0..max
    for k in 0..3 { for x in &mut p[4 + 32 * k..4 + 32 * (k + 1)] { *x = 0xFF; } }
    for i in 8..20 { set_iv(&mut p, i, 0, u32::MAX); }
    let r = sys::ioctl(fd, iowr(0x10, HW_PARAMS_SIZE), p.as_mut_ptr() as u64);
    if r < 0 { eprintln!("sndtest: HW_REFINE failed ({})", r); return 1; }
    let rate = get_iv(&p, 11).0;
    // 50 ms periods, 4 periods
    set_iv(&mut p, 13, rate / 20, rate / 20);
    set_iv(&mut p, 15, 4, 4);
    let r = sys::ioctl(fd, iowr(0x11, HW_PARAMS_SIZE), p.as_mut_ptr() as u64);
    if r < 0 { eprintln!("sndtest: HW_PARAMS failed ({})", r); return 1; }
    let (period, buffer) = (get_iv(&p, 13).0, get_iv(&p, 17).0);
    println!("sndtest: {} Hz, 16-bit stereo, period {} frames, buffer {} frames", rate, period, buffer);
    if sys::ioctl(fd, io(0x40), 0) < 0 { eprintln!("sndtest: PREPARE failed"); return 1; }
    if listen { let r = record(fd, rate, period, secs); sys::close(fd); return r; }
    let total = rate as u64 * secs as u64;
    let mut done = 0u64;
    let mut chunk = vec![0u8; period as usize * 4];
    while done < total {
        let n = (total - done).min(period as u64) as usize;
        for i in 0..n {
            let t = ((done + i as u64) as f64 * freq / rate as f64) % 1.0;
            let s = (sine(t) * 8000.0) as i16;
            chunk[i * 4..i * 4 + 2].copy_from_slice(&s.to_le_bytes());
            chunk[i * 4 + 2..i * 4 + 4].copy_from_slice(&s.to_le_bytes());
        }
        let mut off = 0usize;
        while off < n {
            // struct snd_xferi { result, buf, frames }
            let mut x = [0u64; 3];
            x[1] = chunk[off * 4..].as_ptr() as u64;
            x[2] = (n - off) as u64;
            let r = sys::ioctl(fd, iow(0x50, 24), x.as_mut_ptr() as u64);
            if r == -32 { eprintln!("sndtest: underrun, restarting"); sys::ioctl(fd, io(0x40), 0); continue; }
            if r < 0 { eprintln!("sndtest: WRITEI failed ({})", r); return 1; }
            off += x[0] as usize;
        }
        done += n as u64;
    }
    sys::ioctl(fd, io(0x44), 0); // DRAIN
    println!("sndtest: played {} s at {} Hz", secs, freq as u32);
    sys::close(fd);
    0
}
