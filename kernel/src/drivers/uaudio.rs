//! USB audio (Audio Class 1.0 and 2.0): headsets, microphones, speakers,
//! converters. Each is an ALSA card of its own beside the built-in one.
//!
//! Programs see what `sound` offers them everywhere: 16-bit stereo in a ring.
//! What the device takes or gives (one channel, 24 bits, eight channels) is
//! converted when a packet is filled or arrives. Between two sounds the
//! stream goes on with silence for a while, so that the next starts at once
//! and the end of the last is heard.
//!
//! A device with a clock of its own says through a second endpoint how fast
//! it plays; the packets follow it.
use super::sound::{self, Back, Ioctl, Pcm, RING, RING_PAGES};
use super::xhci::{self, Side, Way};
use crate::arch::pit;
use crate::mm::{phys_to_virt, shm::ShmObj};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicU64, Ordering};
use spin::Mutex;

/// A setting of a streaming interface that this driver can use.
#[derive(Clone)]
struct Alt {
    iface: u8, alt: u8, ep: u8, attr: u8, mps: u32, burst: u8, int: u8,
    channels: u8, bytes: u8, bits: u8,
    /// lowest and highest of each range
    rates: Vec<(u32, u32)>,
    /// the endpoint takes the rate itself (class 1)
    rate_ctl: bool,
    /// the terminal it belongs to
    link: u8,
    /// endpoint that tells the speed: address, packet, bInterval
    feedback: Option<(u8, u32, u8)>,
}

/// Terminals and units of the control interface
struct Unit { id: u8, kind: u8, term: u16, src: Vec<u8>, clock: u8, ctl: Vec<u32> }

/// One direction of a card
#[derive(Clone)]
struct Line { a: Alt, rate: u32, clock: Option<u8> }

struct Dev {
    uid: u32, name: String, maker: String, id: String, ids: (u16, u16), ac: u8,
    line: [Option<Line>; 2],
    ring: [Option<(Arc<ShmObj>, Vec<u64>)>; 2],
    speed: u32,
    /// the interface's directory in /sys, and the links that lead to it
    dir: String, links: Vec<String>,
}
struct Card { n: u8, dev: Dev, pcm: [Pcm; 2] }

/// What the interrupts work with: the side of a running stream that faces the
/// device. Apart from the cards, which stay locked while the device is asked
/// something.
struct Flow {
    uid: u32, ep: u8, fb: u8, c: usize,
    pages: Vec<u64>, size: usize, pos: usize, run: bool,
    channels: usize, bytes: usize,
    /// frames in a service interval and what is left of the last, 32.32
    step: u64, rest: u64,
    /// microframes or frames in a service interval; frames in one of them, 16.16
    each: u64, nominal: u64, shift: Option<i8>,
    /// intervals on their way
    ahead: u64,
    /// when to end it, once nobody uses it (0: in use)
    until: u64,
    packets: u64, told: u64,
}

static CARDS: Mutex<Vec<Card>> = Mutex::new(Vec::new());
static FLOWS: Mutex<Vec<Flow>> = Mutex::new(Vec::new());
/// the next moment `service` has a stream to end
static LATER: AtomicU64 = AtomicU64::new(u64::MAX);

fn u16at(d: &[u8], i: usize) -> u16 { d.get(i..i + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) }
fn u32at(d: &[u8], i: usize) -> u32 { d.get(i..i + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
fn u24at(d: &[u8], i: usize) -> u32 { d.get(i..i + 3).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], 0])) }

fn each(d: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut i = 0;
    core::iter::from_fn(move || {
        let l = *d.get(i)? as usize;
        if l < 2 || i + l > d.len() { return None; }
        i += l;
        Some(&d[i - l..i])
    })
}

/// Is there an interface that carries sound?
pub fn is_audio(cfg: &[u8]) -> bool { each(cfg).any(|d| d.len() >= 9 && d[1] == 4 && d[5] == 1 && d[6] == 2 && d[7] <= 0x20) }

pub fn interfaces(cfg: &[u8]) -> Vec<u8> {
    let mut v: Vec<u8> = each(cfg).filter(|d| d.len() >= 9 && d[1] == 4 && d[5] == 1 && d[6] <= 2).map(|d| d[2]).collect();
    v.sort_unstable(); v.dedup();
    v
}

// ------------------------------------------------------------ what it can do

const RATES: [u32; 9] = [48000, 44100, 96000, 88200, 32000, 24000, 22050, 16000, 8000];

struct Parsed { ac: u8, two: bool, units: Vec<Unit>, alts: Vec<Alt> }

fn parse(cfg: &[u8]) -> Parsed {
    let mut p = Parsed { ac: 0, two: false, units: Vec::new(), alts: Vec::new() };
    let mut sub = 0u8;
    // the setting being read, and whether its format is one of ours
    let mut cur: Option<(Alt, bool, bool)> = None;
    let mut ss = false;
    let done = |cur: &mut Option<(Alt, bool, bool)>, alts: &mut Vec<Alt>| if let Some((a, tag, form)) = cur.take() { if tag && form && a.ep != 0 && a.channels > 0 { alts.push(a); } };
    for d in each(cfg) {
        match d[1] {
            4 if d.len() >= 9 => {
                done(&mut cur, &mut p.alts);
                sub = if d[5] == 1 { d[6] } else { 0 };
                if sub == 1 { p.ac = d[2]; p.two = d[7] == 0x20; }
                if sub == 2 && d[4] > 0 { cur = Some((Alt { iface: d[2], alt: d[3], ep: 0, attr: 0, mps: 0, burst: 0, int: 1, channels: 0, bytes: 0, bits: 0, rates: Vec::new(), rate_ctl: false, link: 0, feedback: None }, false, false)); }
                if sub == 2 { p.two = d[7] == 0x20; }
            }
            0x24 if sub == 1 && d.len() >= 4 => {
                let b = |i: usize| d.get(i).copied().unwrap_or(0);
                let mut u = Unit { id: b(3), kind: d[2], term: 0, src: Vec::new(), clock: 0, ctl: Vec::new() };
                let list = |from: usize, n: usize| -> Vec<u8> { d.get(from..(from + n).min(d.len())).unwrap_or(&[]).to_vec() };
                match (d[2], p.two) {
                    (2, two) => { u.term = u16at(d, 4); if two { u.clock = b(7); } }
                    (3, two) => { u.term = u16at(d, 4); u.src = list(7, 1); if two { u.clock = b(8); } }
                    (4, _) | (5, _) | (0x0B, true) => u.src = list(5, b(4) as usize),
                    (6, false) => {
                        u.src = list(4, 1);
                        let n = b(5) as usize;
                        if n > 0 { for c in d.get(6..d.len().max(7) - 1).unwrap_or(&[]).chunks_exact(n) { u.ctl.push((c[0] & 1) as u32 | (c[0] as u32 & 2) << 1); } }
                    }
                    // (two bits each: 3 means it can be set)
                    (6, true) => { u.src = list(4, 1); for c in d.get(5..d.len().max(6) - 1).unwrap_or(&[]).chunks_exact(4) { u.ctl.push((c[0] & 3 == 3) as u32 | ((c[0] >> 2 & 3 == 3) as u32) << 2); } }
                    (0x0A, true) => {}
                    (0x0C, true) => u.src = list(4, 1),
                    // processing and extension units: their inputs are what matters
                    (7 | 8, false) | (8 | 9, true) => u.src = list(7, b(6) as usize),
                    _ => continue,
                }
                p.units.push(u);
            }
            0x24 if sub == 2 && d.len() >= 4 => {
                let Some((a, tag, form)) = cur.as_mut() else { continue };
                match (d[2], p.two) {
                    (1, false) if d.len() >= 7 => { a.link = d[3]; *tag = u16at(d, 5) == 1; }
                    (1, true) if d.len() >= 11 => { a.link = d[3]; *tag = d[5] == 1 && d[6] & 1 != 0; a.channels = d[10]; }
                    (2, false) if d.len() >= 8 && d[3] == 1 => {
                        (a.channels, a.bytes, a.bits) = (d[4], d[5], d[6]);
                        if d[7] == 0 { a.rates.push((u24at(d, 8), u24at(d, 11))); } else { for k in 0..d[7] as usize { let r = u24at(d, 8 + 3 * k); a.rates.push((r, r)); } }
                        *form = (2..=4).contains(&a.bytes);
                    }
                    (2, true) if d.len() >= 6 && d[3] == 1 => { (a.bytes, a.bits) = (d[4], d[5]); *form = (2..=4).contains(&a.bytes); }
                    _ => {}
                }
            }
            5 if d.len() >= 7 && d[3] & 3 == 1 => {
                let Some((a, ..)) = cur.as_mut() else { continue };
                let m = u16at(d, 4) as u32;
                let (mps, burst) = (m & 0x7FF, (m >> 11 & 3) as u8);
                // the second endpoint of a playing one, or marked as such
                if a.ep != 0 || d[3] >> 4 & 3 == 1 { if d[2] & 0x80 != 0 && a.ep & 0x80 == 0 { a.feedback = Some((d[2], mps, d[6])); } ss = false; continue; }
                (a.ep, a.attr, a.mps, a.burst, a.int) = (d[2], d[3], mps, burst, d[6].max(1));
                ss = true;
            }
            0x30 if ss && d.len() >= 6 => if let Some((a, ..)) = cur.as_mut() { a.burst = d[2]; },
            0x25 if d.len() >= 4 && d[2] == 1 => if let Some((a, ..)) = cur.as_mut() { if !p.two && a.feedback.is_none() { a.rate_ctl = d[3] & 1 != 0; } },
            _ => {}
        }
    }
    done(&mut cur, &mut p.alts);
    p
}

/// Service intervals in a second
fn intervals(speed: u32, int: u8) -> u32 { (if speed >= 3 { 8000 } else { 1000 }) >> (int.clamp(1, 8) - 1) }

/// The clock behind a terminal of a class 2 device, through selectors.
fn clock_of(uid: u32, p: &Parsed, term: u8) -> Option<u8> {
    let mut id = p.units.iter().find(|u| u.id == term && matches!(u.kind, 2 | 3))?.clock;
    for _ in 0..4 {
        let u = p.units.iter().find(|u| u.id == id && u.kind >= 0x0A)?;
        match u.kind {
            0x0A => return Some(id),
            0x0B => {
                let mut b = [1u8];
                let _ = xhci::control(uid, [0xA1, 1, 0, 1, p.ac, id, 1, 0], &mut b);
                id = *u.src.get(b[0].max(1) as usize - 1).or(u.src.first())?;
            }
            _ => id = *u.src.first()?,
        }
    }
    None
}

fn clock_rate(uid: u32, ac: u8, clock: u8) -> u32 {
    let mut b = [0u8; 4];
    if matches!(xhci::control(uid, [0xA1, 1, 0, 1, ac, clock, 4, 0], &mut b), Ok(4)) { u32at(&b, 0) } else { 0 }
}

fn clock_ranges(uid: u32, ac: u8, clock: u8) -> Vec<(u32, u32)> {
    let mut v = Vec::new();
    let mut b = [0u8; 2 + 12 * 32];
    let l = b.len() as u16;
    if let Ok(n) = xhci::control(uid, [0xA1, 2, 0, 1, ac, clock, l as u8, (l >> 8) as u8], &mut b) {
        for k in 0..(u16at(&b, 0) as usize).min(n.saturating_sub(2) / 12) { v.push((u32at(&b, 2 + 12 * k), u32at(&b, 6 + 12 * k))); }
    }
    if v.is_empty() { let r = clock_rate(uid, ac, clock); if r != 0 { v.push((r, r)); } }
    v
}

/// The best setting of a direction: 48 kHz, two channels, no more bits than
/// there are to fill.
fn choose(uid: u32, speed: u32, p: &Parsed, c: usize) -> Option<Line> {
    let mut best: Option<(u32, Line)> = None;
    for a in p.alts.iter().filter(|a| (a.ep >> 7) as usize == c) {
        let clock = if p.two { clock_of(uid, p, a.link) } else { None };
        let mut a = a.clone();
        if let Some(k) = clock { a.rates = clock_ranges(uid, p.ac, k); }
        let fits = |r: u32| { let frames = r.div_ceil(intervals(speed, a.int)); frames * a.channels as u32 * a.bytes as u32 <= a.mps * (a.burst as u32 + 1) };
        let Some((k, &rate)) = RATES.iter().enumerate().find(|(_, r)| a.rates.iter().any(|x| x.0 <= **r && **r <= x.1) && fits(**r)) else { continue };
        let score = k as u32 * 100 + match (c, a.channels) { (0, 2) | (1, 1 | 2) => 0, (_, n) => 10 + n as u32 } + (a.bytes as u32 - 2);
        if best.as_ref().map_or(true, |b| score < b.0) { best = Some((score, Line { a, rate, clock })); }
    }
    best.map(|b| b.1)
}

/// The volume and mute controls on the way of a direction: not muted, and as
/// the card's own: 0 dB, where programs set the volume themselves. A
/// microphone keeps its level, unless that is none at all.
fn open_up(uid: u32, p: &Parsed, c: usize, link: u8) {
    let mut way: Vec<u8> = Vec::new();
    // from the end of the way back to its beginning
    fn walk(p: &Parsed, id: u8, to: Option<u8>, way: &mut Vec<u8>, depth: u8) -> bool {
        if depth > 12 { return false; }
        let Some(u) = p.units.iter().find(|u| u.id == id && u.kind < 0x0A) else { return false };
        let there = match to { Some(t) => id == t, None => u.kind == 2 };
        let mut on = there;
        if !there { for &s in &u.src { on |= walk(p, s, to, way, depth + 1); } }
        if on && !way.contains(&id) { way.push(id); }
        on
    }
    if c == 0 {
        for o in p.units.iter().filter(|u| u.kind == 3 && u.term >> 8 != 1) { walk(p, o.id, Some(link), &mut way, 0); }
    } else { walk(p, link, None, &mut way, 0); }
    let (get, set) = (0xA1u8, 0x21u8);
    for u in p.units.iter().filter(|u| u.kind == 6 && way.contains(&u.id)) {
        for (ch, k) in u.ctl.iter().enumerate() {
            let ch = ch as u8;
            if k & 1 != 0 { let _ = xhci::control(uid, [set, 1, ch, 1, p.ac, u.id, 1, 0], &mut [0]); }
            if k & 4 == 0 { continue; }
            // lowest, highest: 1/256 dB
            let (lo, hi) = if p.two {
                let mut b = [0u8; 8];
                if !matches!(xhci::control(uid, [get, 2, ch, 2, p.ac, u.id, 8, 0], &mut b), Ok(8)) { continue; }
                (u16at(&b, 2) as i16, u16at(&b, 4) as i16)
            } else {
                let (mut l, mut h) = ([0u8; 2], [0u8; 2]);
                if xhci::control(uid, [get, 0x82, ch, 2, p.ac, u.id, 2, 0], &mut l).is_err() || xhci::control(uid, [get, 0x83, ch, 2, p.ac, u.id, 2, 0], &mut h).is_err() { continue; }
                (i16::from_le_bytes(l), i16::from_le_bytes(h))
            };
            if lo >= hi { continue; }
            let mut now = [0u8; 2];
            let known = xhci::control(uid, [get, if p.two { 1 } else { 0x81 }, ch, 2, p.ac, u.id, 2, 0], &mut now).is_ok();
            let now = i16::from_le_bytes(now);
            let want = if c == 0 { 0i16.clamp(lo.max(-32767), hi) } else if known && now > lo { continue } else { ((lo.max(-32767) as i32 + hi as i32) / 2) as i16 };
            if !known || now != want { let _ = xhci::control(uid, [set, 1, ch, 2, p.ac, u.id, 2, 0], &mut want.to_le_bytes()); }
        }
    }
}

// ------------------------------------------------------------ the stream

/// How long transfers reach ahead, and how often they are looked after, in milliseconds
const AHEAD_MS: u32 = 32;
const EVERY_MS: u32 = 4;

fn flow<R>(uid: u32, c: usize, f: impl FnOnce(&mut Flow) -> R) -> Option<R> { FLOWS.lock().iter_mut().find(|x| x.uid == uid && x.c == c).map(f) }

impl Dev {
    fn open(&self, c: usize) -> Result<(), i64> {
        let l = self.line[c].as_ref().ok_or(-19i64)?;
        let a = &l.a;
        let uid = self.uid;
        let alt = |n: u8| xhci::control(uid, [0x01, 11, n, 0, a.iface, 0, 0, 0], &mut []);
        if let Some(k) = l.clock {
            alt(0)?;
            if clock_rate(uid, self.ac, k) != l.rate {
                xhci::control(uid, [0x21, 1, 0, 1, self.ac, k, 4, 0], &mut l.rate.to_le_bytes())?;
                // (it says so when the clock runs evenly)
                for _ in 0..20 {
                    let mut ok = [1u8];
                    if xhci::control(uid, [0xA1, 1, 0, 2, self.ac, k, 1, 0], &mut ok).is_err() || ok[0] != 0 { break; }
                    super::net::spin_ms(1);
                }
            }
        }
        alt(a.alt)?;
        if a.rate_ctl { let _ = xhci::control(uid, [0x22, 1, 0, 1, a.ep, 0, 3, 0], &mut l.rate.to_le_bytes()[..3]); }
        let per = intervals(self.speed, a.int);
        let base = if self.speed >= 3 { 8000 } else { 1000 };
        let count = (AHEAD_MS * per / 1000).clamp(8, 240) as usize;
        let every = (EVERY_MS * per / 1000).max(1) as usize;
        let nominal = ((l.rate as u64) << 16) / base as u64;
        let each = (base / per) as u64;
        FLOWS.lock().push(Flow { uid, ep: a.ep, fb: a.feedback.map_or(0, |f| f.0), c, pages: self.ring[c].as_ref().map(|r| r.1.clone()).unwrap_or_default(), size: RING, pos: 0, run: false,
            channels: a.channels as usize, bytes: a.bytes as usize, step: ((l.rate as u64) << 32) / per as u64, rest: 0, each, nominal, shift: None, ahead: count as u64, until: 0, packets: 0, told: 0 });
        let way = Way { ep: a.ep, iso: true, mps: a.mps, burst: a.burst, int: a.int, size: (a.mps * (a.burst as u32 + 1)) as usize, count, every };
        let r = xhci::stream_start(uid, &way, if c == 0 { Side::Out(fill) } else { Side::In(record) });
        if let Err(e) = r { self.close(c); return Err(e); }
        if let Some((ep, mps, int)) = a.feedback {
            // (without it the clock of the computer has to do)
            let _ = xhci::stream_start(uid, &Way { ep, iso: true, mps: mps.max(3), burst: 0, int: int.max(1), size: mps.max(3) as usize, count: 16, every: 4 }, Side::In(told));
        }
        Ok(())
    }

    fn close(&self, c: usize) {
        FLOWS.lock().retain(|f| !(f.uid == self.uid && f.c == c));
        let Some(l) = &self.line[c] else { return };
        xhci::stream_stop(self.uid, l.a.ep);
        if let Some(f) = l.a.feedback { xhci::stream_stop(self.uid, f.0); }
        let _ = xhci::control(self.uid, [0x01, 11, 0, 0, l.a.iface, 0, 0, 0], &mut []);
    }
}

impl Back for Dev {
    fn rate(&self, c: usize) -> u64 { self.line[c].as_ref().map_or(48000, |l| l.rate as u64) }
    fn has(&self, c: usize) -> bool { self.line[c].is_some() }
    fn title(&self) -> (String, &'static str) { (self.name.clone(), "USB Audio") }
    fn run(&self, c: usize, on: bool) { flow(self.uid, c, |f| f.run = on); }
    fn at(&self, c: usize) -> usize { flow(self.uid, c, |f| f.pos).unwrap_or(0) }
    fn ready(&mut self, c: usize, bytes: usize) -> bool {
        if flow(self.uid, c, |_| ()).is_none() { if let Err(e) = self.open(c) { crate::klog!("usb audio: {}: does not start ({})", self.name, e); return false; } }
        flow(self.uid, c, |f| { f.run = false; f.size = bytes; f.pos = 0; f.until = 0; }).is_some()
    }
    fn release(&mut self, c: usize) {
        let at = pit::uptime_ms() + 3000;
        if flow(self.uid, c, |f| { f.run = false; f.until = at; }).is_some() { LATER.fetch_min(at, Ordering::Relaxed); }
    }
    fn page(&self, c: usize, page: usize) -> *mut u8 { phys_to_virt(self.ring[c].as_ref().unwrap().1[page]) }
    fn lag(&self, c: usize) -> u64 { if c == 1 { 0 } else { flow(self.uid, c, |f| (f.step * f.ahead) >> 32).unwrap_or(0) } }
}

/// What the device is to play next.
fn fill(uid: u32, ep: u8, out: &mut [u8]) -> usize {
    let Some(mut g) = FLOWS.try_lock() else { return 0 };
    let Some(f) = g.iter_mut().find(|f| f.uid == uid && f.ep == ep) else { return 0 };
    let whole = f.channels * f.bytes;
    f.rest += f.step;
    let n = ((f.rest >> 32) as usize).min(out.len() / whole);
    f.rest &= 0xFFFF_FFFF;
    f.packets += 1;
    let out = &mut out[..n * whole];
    if !f.run || f.size < 4 { out.fill(0); return out.len(); }
    if (f.channels, f.bytes) == (2, 2) {
        let mut done = 0;
        while done < out.len() {
            let n = (4096 - f.pos % 4096).min(f.size - f.pos).min(out.len() - done);
            unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(f.pages[f.pos / 4096]).add(f.pos % 4096), out[done..].as_mut_ptr(), n); }
            f.pos = (f.pos + n) % f.size;
            done += n;
        }
        return out.len();
    }
    out.fill(0);
    for frame in out.chunks_exact_mut(whole) {
        let v = unsafe { core::ptr::read_volatile(phys_to_virt(f.pages[f.pos / 4096]).add(f.pos % 4096) as *const u32) };
        f.pos = (f.pos + 4) % f.size;
        let (l, r) = (v as i16, (v >> 16) as i16);
        // the bits lie at the top of a sample
        let mut put = |ch: usize, s: i16| { let o = ch * f.bytes + f.bytes - 2; frame[o..o + 2].copy_from_slice(&s.to_le_bytes()); };
        if f.channels == 1 { put(0, ((l as i32 + r as i32) / 2) as i16); } else { put(0, l); put(1, r); }
    }
    out.len()
}

/// What it heard.
fn record(uid: u32, ep: u8, d: &[u8]) {
    let Some(mut g) = FLOWS.try_lock() else { return };
    let Some(f) = g.iter_mut().find(|f| f.uid == uid && f.ep == ep) else { return };
    f.packets += 1;
    if !f.run || f.size < 4 { return; }
    for frame in d.chunks_exact(f.channels * f.bytes) {
        let get = |ch: usize| { let o = ch * f.bytes + f.bytes - 2; u16::from_le_bytes([frame[o], frame[o + 1]]) as u32 };
        let v = get(0) | get(if f.channels > 1 { 1 } else { 0 }) << 16;
        unsafe { core::ptr::write_volatile(phys_to_virt(f.pages[f.pos / 4096]).add(f.pos % 4096) as *mut u32, v); }
        f.pos = (f.pos + 4) % f.size;
    }
}

/// How fast it plays: samples in a frame or microframe. Devices differ in
/// where they put the point, so the first answer is brought near what it must be.
fn told(uid: u32, ep: u8, d: &[u8]) {
    let v = match d.len() { 0..=2 => return, 3 => u24at(d, 0), _ => u32at(d, 0) & 0x0FFF_FFFF } as u64;
    if v == 0 { return; }
    let Some(mut g) = FLOWS.try_lock() else { return };
    let Some(f) = g.iter_mut().find(|f| f.uid == uid && f.fb == ep) else { return };
    let moved = |k: i8| if k >= 0 { v << k } else { v >> -k };
    let k = f.shift.unwrap_or_else(|| {
        let mut k = 0i8;
        while k < 16 && moved(k) < f.nominal - f.nominal / 4 { k += 1; }
        while k > -16 && moved(k) > f.nominal + f.nominal / 2 { k -= 1; }
        k
    });
    let x = moved(k);
    if x < f.nominal - f.nominal / 8 || x > f.nominal + f.nominal / 8 { f.shift = None; return; }
    f.shift = Some(k);
    f.told = x;
    f.step = (x * f.each) << 16;
}

// ------------------------------------------------------------ cards

fn found(uid: u32, bus: u8, num: u8, desc: &[u8]) {
    use crate::fs::vfs;
    let cfg = &desc[18.min(desc.len())..];
    let p = parse(cfg);
    let speed = xhci::speed(uid);
    let line = [choose(uid, speed, &p, 0), choose(uid, speed, &p, 1)];
    let usb = super::usbsysfs::dir_of(bus, num);
    let read = |f: &str| usb.as_ref().and_then(|d| vfs::read_file(&format!("{}/{}", d, f))).map(|b| String::from(String::from_utf8_lossy(&b).trim())).unwrap_or_default();
    let (maker, mut name) = (read("manufacturer"), read("product"));
    if name.is_empty() { name = format!("USB Device {:04x}:{:04x}", u16at(desc, 8), u16at(desc, 10)); }
    if line.iter().all(|l| l.is_none()) { crate::klog!("usb audio: {}: no format this driver knows", name); return; }
    for c in 0..2 { if let Some(l) = &line[c] { open_up(uid, &p, c, l.a.link); } }
    let mut ring = [None, None];
    for c in 0..2 {
        if line[c].is_none() { continue; }
        let o = Arc::new(ShmObj::new(RING as u64));
        let f: Vec<u64> = (0..RING_PAGES).filter_map(|i| o.frame(i)).collect();
        if f.len() < RING_PAGES { crate::klog!("usb audio: {}: out of memory", name); return; }
        ring[c] = Some((o, f));
    }
    let mut g = CARDS.lock();
    let Some(n) = (1..sound::MAX_CARDS as u8).find(|n| !g.iter().any(|c| c.n == *n)) else { crate::klog!("usb audio: {}: too many sound cards", name); return };
    // ALSA's short name: letters and digits of the last word, one of a kind
    let mut id: String = name.split_whitespace().last().unwrap_or("").chars().filter(|c| c.is_ascii_alphanumeric()).take(13).collect();
    if id.is_empty() || id.starts_with(|c: char| c.is_ascii_digit()) { id = String::from("Device"); }
    if id == "PCH" || g.iter().any(|c| c.dev.id == id) { let _ = write!(id, "_{}", n); }
    let ac = format!("{}:{}.{}", usb.as_ref().and_then(|d| d.rsplit('/').next()).unwrap_or("usb"), cfg.get(5).unwrap_or(&1), p.ac);
    let dir = format!("{}/{}", usb.unwrap_or(format!("/sys/devices/virtual/usb/{}-{}", bus, num)), ac);
    let mut what = String::new();
    for c in 0..2 { if let Some(l) = &line[c] { let _ = write!(what, "{}{} {} Hz, {} channel{}, {} bits", if what.is_empty() { "" } else { "; " }, ["plays", "records"][c], l.rate, l.a.channels, if l.a.channels == 1 { "" } else { "s" }, l.a.bits); } }
    crate::klog!("usb audio: {} is card {} ({}): {}", name, sound::number(n), id, what);
    let mut dev = Dev { uid, name, maker, id, ids: (u16at(desc, 8), u16at(desc, 10)), ac: p.ac, line, ring, speed, dir, links: Vec::new() };
    files(n, &mut dev);
    g.push(Card { n, dev, pcm: [sound::pcm_new(n, 0), sound::pcm_new(n, 1)] });
}

/// /dev/snd/…CnD0… and what PipeWire's search for cards reads
fn files(n: u8, d: &mut Dev) {
    use crate::fs::vfs::{self, Device, Kind};
    let file = |p: &str, t: &str| { let _ = vfs::unlink(p, false); let _ = vfs::create(p, Kind::File(Vec::from(t.as_bytes())), 0o444, 0, 0); };
    let mut links = Vec::new();
    let mut link = |p: String, t: &str| { let _ = vfs::unlink(&p, false); let _ = vfs::create(&p, Kind::Symlink(String::from(t)), 0o777, 0, 0); links.push(p); };
    let k = sound::number(n);
    let card = format!("{}/sound/card{}", d.dir, k);
    for p in ["/dev/snd", "/sys/class/sound", "/sys/dev/char", "/proc/asound", card.as_str()] { let _ = vfs::mkdir_p(p, 0o755, 0, 0); }
    if vfs::lookup("/proc/asound/cards", true).is_err() { let _ = vfs::create("/proc/asound/cards", Kind::Dev(Device::Attr(396)), 0o444, 0, 0); }
    file(&format!("{}/number", card), &format!("{}\n", k));
    file(&format!("{}/id", card), &format!("{}\n", d.id));
    let word = |s: &str| -> String { s.chars().map(|c| if c.is_ascii_alphanumeric() || "-_.".contains(c) { c } else { '_' }).collect() };
    let serial = format!("{}_{}", word(if d.maker.is_empty() { "USB" } else { &d.maker }), word(&d.name));
    let ue = format!("SOUND_INITIALIZED=1\nID_BUS=usb\nID_VENDOR_ID={:04x}\nID_MODEL_ID={:04x}\nID_VENDOR={}\nID_MODEL={}\nID_SERIAL={}\nID_ID=usb-{}-{:02}\nID_PATH={}\n{}",
        d.ids.0, d.ids.1, word(&d.maker), word(&d.name), serial, serial, d.ac, d.dir.rsplit('/').next().unwrap_or(""),
        if d.line[0].is_some() && d.line[1].is_some() { "SOUND_FORM_FACTOR=headset\n" } else if d.line[1].is_some() { "SOUND_FORM_FACTOR=microphone\n" } else { "" });
    file(&format!("{}/uevent", card), &ue);
    link(format!("{}/subsystem", card), "/sys/class/sound");
    link(format!("{}/device", card), "../..");
    link(format!("/sys/class/sound/card{}", k), &card);
    // (there is no device node of a card, but libudev-zero lists what is here)
    link(format!("/sys/dev/char/116:card{}", k), &card);
    let (mut news, mut nodes) = (Vec::new(), Vec::new());
    for (name, dev, there) in [(format!("controlC{}", k), 0u8, true), (format!("pcmC{}D0p", k), 1, d.line[0].is_some()), (format!("pcmC{}D0c", k), 3, d.line[1].is_some())] {
        if !there { continue; }
        let (dev, at) = (n << 4 | dev, format!("{}/{}", card, name));
        let minor = sound::minor(dev);
        let _ = vfs::mkdir_p(&at, 0o755, 0, 0);
        let u = format!("MAJOR=116\nMINOR={}\nDEVNAME=snd/{}\n", minor, name);
        file(&format!("{}/dev", at), &format!("116:{}\n", minor));
        file(&format!("{}/uevent", at), &u);
        link(format!("{}/subsystem", at), "/sys/class/sound");
        link(format!("{}/device", at), "..");
        link(format!("/sys/class/sound/{}", name), &at);
        link(format!("/sys/dev/char/116:{}", minor), &at);
        let node = format!("/dev/snd/{}", name);
        let _ = vfs::unlink(&node, false);
        let _ = vfs::create(&node, Kind::Dev(Device::Snd(dev)), 0o666, 0, 18);
        nodes.push(node);
        news.push((at, u));
    }
    let _ = vfs::mkdir_p(&format!("/proc/asound/card{}", k), 0o555, 0, 0);
    file(&format!("/proc/asound/card{}/id", k), &format!("{}\n", d.id));
    file(&format!("/proc/asound/card{}/usbid", k), &format!("{:04x}:{:04x}\n", d.ids.0, d.ids.1));
    links.append(&mut nodes);
    links.push(format!("/proc/asound/card{}", k));
    // first what the card consists of, then the card
    for (at, u) in &news { crate::net::uevent("add", at, "sound", u); }
    crate::net::uevent("add", &card, "sound", &ue);
    crate::net::uevent("change", &card, "sound", &ue);
    d.links = links;
}

/// Devices plugged in or out, and streams nobody wants any more (from a system call).
pub fn service() {
    if pit::uptime_ms() >= LATER.load(Ordering::Relaxed) {
        LATER.store(u64::MAX, Ordering::Relaxed);
        let now = pit::uptime_ms();
        let over: Vec<(u32, usize)> = { let g = FLOWS.lock(); for f in g.iter().filter(|f| f.until > now) { LATER.fetch_min(f.until, Ordering::Relaxed); } g.iter().filter(|f| f.until != 0 && f.until <= now).map(|f| (f.uid, f.c)).collect() };
        if let Some(g) = CARDS.try_lock() { for (uid, c) in over { if let Some(x) = g.iter().find(|x| x.dev.uid == uid) { x.dev.close(c); } } }
    }
    for (uid, bus, num, desc) in xhci::audio_news() {
        if let Some(d) = desc { found(uid, bus, num, &d); crate::proc::event(); continue; }
        FLOWS.lock().retain(|f| f.uid != uid);
        let Some(mut c) = ({ let mut g = CARDS.lock(); let k = g.iter().position(|c| c.dev.uid == uid); k.map(|k| g.remove(k)) }) else { continue };
        for p in &mut c.pcm { sound::unplugged(p); }
        sound::forget_controls(c.n);
        let k = sound::number(c.n);
        let card = format!("{}/sound/card{}", c.dev.dir, k);
        for l in c.dev.links.iter().rev() { super::usbsysfs::rmtree(l); }
        super::usbsysfs::rmtree(&format!("{}/sound", c.dev.dir));
        crate::net::uevent("remove", &card, "sound", "");
        crate::klog!("usb audio: {} (card {}) is gone", c.dev.name, k);
        crate::proc::event();
    }
}

/// The computer goes to sleep.
pub fn suspend() {
    for c in CARDS.lock().iter_mut() { for i in 0..2 { if c.pcm[i].in_use() { sound::halt(&c.dev, &mut c.pcm[i]); } if flow(c.dev.uid, i, |_| ()).is_some() { c.dev.close(i); } } }
}

/// Timer tick: the pointers follow the streams, and what was played falls silent.
pub fn tick() {
    let Some(mut g) = CARDS.try_lock() else { return };
    for c in g.iter_mut() { for p in &mut c.pcm { sound::update(&c.dev, p); } }
}

fn with<R>(n: u8, f: impl FnOnce(&mut Card) -> R) -> Option<R> { CARDS.lock().iter_mut().find(|c| c.n == n).map(f) }
fn way(sub: u8) -> usize { if sub == 3 { 1 } else { 0 } }

pub fn pcm(n: u8, sub: u8, key: usize, nr: u32, b: &mut [u8], nonblock: bool, append: bool) -> Ioctl {
    with(n, |c| sound::pcm_on(&mut c.dev, &mut c.pcm[way(sub)], key, nr, b, nonblock, append)).unwrap_or(Ioctl::Done(-19))
}

pub fn poll(n: u8, sub: u8) -> u16 {
    let Some(mut g) = CARDS.try_lock() else { return 0 };
    // (unplugged: error and hang-up)
    let Some(c) = g.iter_mut().find(|c| c.n == n) else { return 0x18 };
    let p = &mut c.pcm[way(sub)];
    sound::update(&c.dev, p);
    sound::ready(p)
}

pub fn close(n: u8, sub: u8, key: usize) {
    with(n, |c| if sound::left(&mut c.pcm[way(sub)], key) { c.dev.run(way(sub), false); c.dev.release(way(sub)); });
}

pub fn ring(n: u8, sub: u8) -> Option<Arc<ShmObj>> { with(n, |c| c.dev.ring[way(sub)].as_ref().map(|r| r.0.clone())).flatten() }

/// /dev/snd/controlCn
pub fn control(n: u8, key: usize, nr: u32, b: &mut [u8], arg: u64) -> i64 {
    if let Some(r) = sound::control_elems(n, key, nr, b, arg) { return r; }
    with(n, |c| match nr {
        0x00 => { sound::wr_u32(b, 0, 0x0002_0008); 0 }
        0x01 => {
            b.fill(0);
            sound::wr_u32(b, 0, sound::number(n) as u32);
            sound::wr_str(b, 8, 16, &c.dev.id);
            sound::wr_str(b, 24, 16, "USB-Audio");
            sound::wr_str(b, 40, 32, &c.dev.name);
            sound::wr_str(b, 72, 80, &c.dev.long());
            sound::wr_str(b, 168, 80, "USB Mixer");
            sound::wr_str(b, 248, 128, &format!("USB{:04x}:{:04x}", c.dev.ids.0, c.dev.ids.1));
            0
        }
        0x30 => { let cur = i32::from_le_bytes([b[0], b[1], b[2], b[3]]); sound::wr_u32(b, 0, if cur < 0 { 0 } else { u32::MAX }); 0 }
        0x31 => {
            let (dev, stream) = (u32at(b, 0), u32at(b, 8));
            if dev != 0 || stream > 1 || c.dev.line[stream as usize].is_none() { return -2; }
            let name = c.dev.name.clone();
            sound::pcm_info(b, n, stream, "USB Audio", &name);
            0
        }
        0x32 | 0xd0 | 0xd1 => 0,
        0x40..=0x42 => -2,
        _ => -25,
    }).unwrap_or(-19)
}

impl Dev {
    fn long(&self) -> String {
        let at = self.dir.rsplit('/').nth(1).unwrap_or("usb");
        format!("{}{}{} at usb-{}, {} speed", self.maker, if self.maker.is_empty() { "" } else { " " }, self.name, at, match self.speed { 1 => "full", 2 => "low", 3 => "high", _ => "super" })
    }
}

/// For /proc/asound/cards
pub fn cards() -> String {
    let mut s = String::new();
    for c in CARDS.lock().iter() { let _ = write!(s, "{:2} [{:<15}]: USB-Audio - {}\n                      {}\n", sound::number(c.n), c.dev.id, c.dev.name, c.dev.long()); }
    s
}

/// For /proc/driver/sound
pub fn report() -> String {
    let mut s = String::new();
    for c in CARDS.lock().iter() {
        let _ = writeln!(s, "card {}: {} [{:04x}:{:04x}]", sound::number(c.n), c.dev.long(), c.dev.ids.0, c.dev.ids.1);
        for (i, l) in c.dev.line.iter().enumerate() {
            let Some(l) = l else { continue };
            let a = &l.a;
            let _ = write!(s, "  {}: interface {} setting {}, endpoint {:02x} ({}), {} Hz, {} channels, {} bits in {} bytes, packets of {}{}", ["plays", "records"][i], a.iface, a.alt, a.ep,
                ["no synchronisation", "own clock", "adapts", "computer's clock"][(a.attr >> 2 & 3) as usize], l.rate, a.channels, a.bits, a.bytes, a.mps * (a.burst as u32 + 1), if a.feedback.is_some() { ", tells its speed" } else { "" });
            match flow(c.dev.uid, i, |f| (f.run, f.packets, f.told, f.nominal)) {
                Some((run, n, told, nominal)) => { let _ = write!(s, "; {}, {} packets", if run { "running" } else { "silent" }, n); if told != 0 { let _ = write!(s, ", speed {} of {}", told, nominal); } }
                None => s.push_str("; off"),
            }
            s.push('\n');
        }
    }
    s
}
