//! Sound for displays, at HDMI and DisplayPort.
//!
//! Three parties take part. The driver of the graphics card (compat/gfx.rs) knows which
//! displays there are, and mixes the sound into the picture's signal. A codec on a High
//! Definition Audio link takes the sound to it: Intel's sits beside the codec of the
//! loudspeakers, other graphics cards bring a controller of their own as their second
//! function. And the display says in its EDID whether it can play anything at all.
//!
//! So a card appears when all three are there, and is gone when the display is. A display
//! that only goes dark stays: programs would lose what they play to every time the
//! screen saver comes. The codec may lose its power then, and forgets everything; a
//! thread looks once in a while and sets it up again.
//!
//! Sound goes out as everywhere here: 16 bits, stereo, 48000 Hz, which every display takes.
use super::cards;
use super::pci::{self, PciDevice};
use super::sound::{self, Back, Hda, Ring, Stream, RING};
use crate::arch::pit::uptime_ms;
use crate::mm::{phys_to_virt, shm::ShmObj};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering::*};
use spin::Mutex;

// ------------------------------------------------------------------ displays

/// A display with loudspeakers: where it is plugged in, what it calls itself.
#[derive(Clone, PartialEq)]
struct Screen { port: String, title: String, on: bool }
/// What the graphics driver told last, and of which card.
static SCREENS: Mutex<Option<(PciDevice, Vec<Screen>)>> = Mutex::new(None);
static NEWS: AtomicBool = AtomicBool::new(false);

/// Does it play sound, and its name.
fn edid(e: &[u8]) -> (bool, String) {
    let mut title = String::new();
    if e.len() < 128 { return (false, title); }
    for d in e[54..126].chunks(18) {
        if d[..5] == [0, 0, 0, 0xFC, 0] { title = d[5..].iter().take_while(|c| **c != b'\n' && **c != 0).filter(|c| (0x20..0x7F).contains(*c)).map(|c| *c as char).collect::<String>().trim().into(); }
    }
    let mut plays = false;
    for x in e[128..].chunks_exact(128).filter(|x| x[0] == 2) {
        // "basic audio", or a list of formats
        plays |= x[1] >= 2 && x[3] & 0x40 != 0;
        let (mut i, end) = (4, (x[2] as usize).min(127));
        while i < end { plays |= x[i] >> 5 == 1 && x[i] & 0x1F >= 3; i += 1 + (x[i] & 0x1F) as usize; }
    }
    (plays, title)
}

/// The outputs of a graphics card: (name, a display is there, it is used, its EDID).
pub fn screens<'a>(gpu: PciDevice, list: impl Iterator<Item = (&'a str, bool, bool, &'a [u8])>) {
    let found: Vec<Screen> = list.filter(|x| x.1).filter_map(|(port, _, on, e)| { let (plays, title) = edid(e); plays.then(|| Screen { port: port.into(), title, on }) }).collect();
    *SCREENS.lock() = Some((gpu, found));
    kick();
}

/// Something has changed: look soon.
pub fn kick() { MISSED.store(0, Relaxed); NEWS.store(true, Release); crate::kthread::kwakeup(&NEWS as *const _ as usize); }

// ------------------------------------------------------------------ codecs

/// The controller that has the codec.
#[derive(Clone, Copy, PartialEq)]
enum Host { First, Own(usize) }

/// Controllers that have nothing but displays.
static OWN: Mutex<Vec<Hda>> = Mutex::new(Vec::new());

fn at<R>(host: Host, f: impl FnOnce(&mut Hda) -> R) -> Option<R> {
    match host { Host::First => sound::first(f), Host::Own(i) => OWN.lock().get_mut(i).map(f) }
}

#[derive(Clone)]
struct Pin { nid: u16, amp: bool, from: Vec<u16> }

struct Codec {
    host: Host, addr: u8, vid: u32, fg: u16,
    /// what makes a signal of the samples, and the sockets
    makers: Vec<u16>, pins: Vec<Pin>,
    /// a display has been there since
    since: u64,
    said: &'static str,
}
static CODECS: Mutex<Vec<Codec>> = Mutex::new(Vec::new());

/// A sound card made of a display. `pins`: where it is; all of them if the codec does not say.
struct Out {
    key: u32, card: u8, host: Host, codec: u8, maker: u16, pins: Vec<u16>, blind: bool, lit: bool, dark: u8,
    dp: bool, stream: Stream, name: String, busy: bool,
}
static OUTS: Mutex<Vec<Out>> = Mutex::new(Vec::new());
/// Rings that wait for the next display (memory below 4 GiB is not given back). A
/// program may have one mapped still.
static SPARE: Mutex<Vec<(bool, Ring)>> = Mutex::new(Vec::new());
/// How many looks have found no codec for the display that is there now; DONE: the
/// links have been started again for it.
static MISSED: AtomicU32 = AtomicU32::new(0);
const DONE: u32 = 100;

pub fn let_go() { use crate::guard::unlock; unlock(&SCREENS); unlock(&OWN); unlock(&CODECS); unlock(&OUTS); unlock(&SPARE); }

const INTEL: u32 = 0x8086; const NVIDIA: u32 = 0x10DE; const AMD: u32 = 0x1002;

impl Codec {
    fn maker(&self) -> u32 { self.vid >> 16 }
    /// Intel's since Haswell: they say nothing of the display but that it is there
    fn newer(&self) -> bool { self.maker() == INTEL && self.vid & 0xFFFF >= 0x2807 && self.vid & 0xFFF0 != 0x2880 }
    fn has(&self, o: &Out) -> bool { o.host == self.host && o.codec == self.addr }
    fn has_eld(&self) -> bool { self.maker() == NVIDIA || self.maker() == INTEL && !self.newer() }

    /// Intel's newer ones show one socket until they are told to show all, and that there
    /// may be more than one display at a socket. They forget it without power.
    fn unhide(&self, h: &mut Hda) {
        if !self.newer() { return; }
        let v = if self.vid & 0xFFFF >= 0x280C { 2 } else { 8 };
        if let Some(x) = h.ask(self.addr, v, 0xF81, 0) { if x & 3 != 3 { h.ask(self.addr, v, 0x781, x & 0xFF | 3); } }
    }

    /// Is an output still as `program` left it? The power may have been gone and come back
    /// between two looks (another resolution is enough).
    fn kept(&self, h: &mut Hda, o: &Out) -> bool {
        h.ask(self.addr, o.maker, 0xF06, 0) == Some(if o.busy { (o.stream.tag as u32) << 4 } else { 0 }) && h.ask(self.addr, o.pins[0], 0xF07, 0).is_some_and(|x| x & 0x40 != 0)
    }

    /// Its widgets, once it has power.
    fn read(&mut self, h: &mut Hda) -> bool {
        let c = self.addr;
        let Some(sub) = h.ask(c, 0, 0xF00, 4) else { return false };
        let Some(fg) = (0..sub & 0xFF).map(|i| (sub >> 16 & 0xFF) as u16 + i as u16).find(|n| h.ask(c, *n, 0xF00, 5).unwrap_or(0) & 0xFF == 1) else { return false };
        wake(h, c, fg);
        self.unhide(h);
        let Some(sub) = h.ask(c, fg, 0xF00, 4) else { return false };
        let (mut makers, mut pins) = (Vec::new(), Vec::new());
        for nid in (0..sub & 0xFF).map(|i| (sub >> 16 & 0xFF) as u16 + i as u16) {
            let Some(cap) = h.ask(c, nid, 0xF00, 9) else { return false };
            match cap >> 20 & 0xF {
                0 if cap & 0x200 != 0 => makers.push(nid),
                4 if cap & 0x200 != 0 => {
                    let can = h.ask(c, nid, 0xF00, 0x0C).unwrap_or(0);
                    let cfg = h.ask(c, nid, 0xF1C, 0).unwrap_or(0);
                    if can & (1 << 7 | 1 << 24) == 0 || cfg >> 30 == 1 && !self.newer() { continue; }
                    pins.push(Pin { nid, amp: cap & 4 != 0, from: sound::connections(|v, p| h.ask(c, nid, v, p).unwrap_or(0)) });
                }
                _ => {}
            }
        }
        if makers.is_empty() || pins.is_empty() { return false; }
        // (some do not say what a socket can be connected to: everything, in order)
        for p in &mut pins { if p.from.is_empty() || self.newer() { p.from = makers.clone(); } }
        self.fg = fg; self.makers = makers; self.pins = pins;
        true
    }

    /// What the display said to the graphics card, if the codec passes it on: (it is a
    /// DisplayPort, its name)
    fn eld(&self, h: &mut Hda, pin: u16) -> Option<(bool, String)> {
        let n = h.ask(self.addr, pin, 0xF2E, 8)? & 0xFF;
        let mut b = Vec::new();
        for i in 0..n { let x = h.ask(self.addr, pin, 0xF2F, i)?; if x >> 31 == 0 { return None; } b.push(x as u8); }
        if b.len() < 20 { return None; }
        let name = b[20..].iter().take((b[4] & 0x1F) as usize).filter(|c| (0x20..0x7F).contains(*c)).map(|c| *c as char).collect::<String>();
        Some((b[5] >> 2 & 3 == 1, name.trim().into()))
    }
}

/// Full power for a widget, and wait until it has it.
fn wake(h: &mut Hda, c: u8, nid: u16) {
    if h.ask(c, nid, 0xF05, 0).is_some_and(|s| s >> 4 & 0xF == 0) { return; }
    h.ask(c, nid, 0x705, 0);
    for _ in 0..10 { if h.ask(c, nid, 0xF05, 0).is_none_or(|s| s >> 4 & 0xF == 0) { break; } super::net::spin_ms(1); }
}

/// The whole way from the stream to the display. `used`: the converters that are taken.
fn program(h: &mut Hda, c: &Codec, o: &Out, used: &[u16]) {
    let a = c.addr;
    for n in [c.fg, o.maker] { wake(h, a, n); }
    // 48000 Hz, 16 bits, two channels; samples, not something packed
    h.ask(a, o.maker, 0x2, 0x0011);
    h.ask(a, o.maker, 0x70D, 1);
    h.ask(a, o.maker, 0x70E, 0);
    h.ask(a, o.maker, 0x72D, 1);
    for p in &c.pins {
        if c.newer() { h.ask(a, p.nid, 0x735, 0); }
        if !o.pins.contains(&p.nid) {
            // nobody else shall hear it
            let Some(i) = h.ask(a, p.nid, 0xF01, 0) else { continue };
            if p.from.get(i as usize & 0xFF) != Some(&o.maker) || p.from.len() < 2 { continue; }
            if let Some(k) = p.from.iter().position(|m| *m != o.maker && !used.contains(m)) { h.ask(a, p.nid, 0x701, k as u32); }
            continue;
        }
        wake(h, a, p.nid);
        if let Some(k) = p.from.iter().position(|m| *m == o.maker) { if p.from.len() > 1 { h.ask(a, p.nid, 0x701, k as u32); } }
        if p.amp { h.ask(a, p.nid, 0x3, 0xB000); }
        if c.maker() == AMD {
            // (front left and right, no change of the level; the rest the graphics driver does)
            h.ask(a, p.nid, 0x771, 0); h.ask(a, p.nid, 0x772, 0);
        } else {
            for s in [0x00, 0x11, 0xF2, 0xF3, 0xF4, 0xF5, 0xF6, 0xF7] { h.ask(a, p.nid, 0x734, s); }
            // what is told to the display beside the sound: two channels
            let info: &[u8] = if o.dp { &[0x84, 0x1B, 0x44, 1, 0, 0, 0, 0] } else { &[0x84, 0x01, 0x0A, 0x70, 1, 0, 0, 0, 0] };
            h.ask(a, p.nid, 0x730, 0); h.ask(a, p.nid, 0x732, 0);
            h.ask(a, p.nid, 0x730, 0);
            for b in info { h.ask(a, p.nid, 0x731, *b as u32); }
            h.ask(a, p.nid, 0x730, 0); h.ask(a, p.nid, 0x732, 0xC0);
        }
        h.ask(a, p.nid, 0x707, 0x40);
    }
    h.ask(a, o.maker, 0x706, if o.busy { (o.stream.tag as u32) << 4 } else { 0 });
}

/// What the ALSA side sees of an `Out`.
struct Face { key: u32, stream: Stream, ring: Option<(bool, Ring)>, name: String }
impl Drop for Face { fn drop(&mut self) { self.stream.stop(); if let Some(r) = self.ring.take() { SPARE.lock().push(r); } } }
impl Face { fn the(&self) -> &Ring { &self.ring.as_ref().unwrap().1 } }

/// The converters of a codec that displays have.
fn used(outs: &[Out], c: &Codec) -> Vec<u16> { outs.iter().filter(|o| c.has(o)).map(|o| o.maker).collect() }

impl Back for Face {
    fn rate(&self, _c: usize) -> u64 { 48000 }
    fn has(&self, c: usize) -> bool { c == 0 }
    fn title(&self) -> (String, &'static str) { (self.name.clone(), "HDMI") }
    fn run(&self, _c: usize, on: bool) { self.stream.run(on) }
    fn at(&self, _c: usize) -> usize { self.stream.at() }
    fn ready(&mut self, _c: usize, bytes: usize) -> bool {
        // (the codec may be without power just now: the stream runs all the same, and is
        // heard when the display is back)
        self.stream.setup(&self.the().pages, self.the().list, bytes.min(RING), 0x0011);
        busy(self.key, true);
        true
    }
    fn release(&mut self, _c: usize) { busy(self.key, false) }
    fn page(&self, _c: usize, page: usize) -> *mut u8 { phys_to_virt(self.the().pages[page]) }
    fn ring(&self, c: usize) -> Option<Arc<ShmObj>> { (c == 0).then(|| self.the().obj.clone()) }
}

fn busy(key: u32, on: bool) {
    let (codecs, mut outs) = (CODECS.lock(), OUTS.lock());
    let Some(i) = outs.iter().position(|o| o.key == key) else { return };
    outs[i].busy = on;
    let Some(c) = codecs.iter().find(|c| c.has(&outs[i])) else { return };
    if !outs[i].lit { return; }
    let used = used(&outs, c);
    at(c.host, |h| if on { program(h, c, &outs[i], &used) } else { h.ask(c.addr, outs[i].maker, 0x706, 0); });
}

// ------------------------------------------------------------------ who is there

/// The graphics card that feeds the displays of a codec, and its driver. (Without a
/// driver of its own the picture is the firmware's, which sends no sound.)
fn gpu_of(ctl: &PciDevice, vid: u32) -> Option<(PciDevice, &'static str)> {
    let all: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 3).copied().collect();
    let d = all.iter().find(|d| ctl.bus != 0 && (d.bus, d.dev) == (ctl.bus, ctl.dev)).or_else(|| all.iter().find(|d| ctl.bus == 0 && d.vendor as u32 == vid >> 16))
        // (for a test, any will do)
        .or_else(|| all.iter().find(|_| any()))?;
    super::gpu::bound_driver(d).map(|n| (*d, n))
}
fn any() -> bool { matches!(crate::cmdline_arg("snd.display"), Some("any" | "sockets")) }
/// (for a test: as many displays as the sockets say, whatever the graphics driver says)
fn sockets() -> bool { crate::cmdline_arg("snd.display") == Some("sockets") }

/// Haswell and Broadwell have a controller for displays whose clock is made from that of
/// the display engine: it has to know how.
fn clock(h: &mut Hda, gpu: &PciDevice) {
    if h.pci.vendor != 0x8086 || !matches!(h.pci.device, 0x0A0C | 0x0C0C | 0x0D0C | 0x160C) { return; }
    let bar = (pci::read32(gpu.bus, gpu.dev, gpu.func, 0x10) & !0xF) as u64 | (pci::read32(gpu.bus, gpu.dev, gpu.func, 0x14) as u64) << 32;
    if bar == 0 { return; }
    let rd = |o: u64| { crate::mm::paging::map_phys(bar + (o & !0xFFF), 0x1000, true); unsafe { crate::arch::cpu::mmio_read(phys_to_virt(bar + o) as *const u32) } };
    let (pll, fuse) = (rd(0x13_0040), rd(0x4_2014));
    if pll == u32::MAX { return; }
    let khz = match (pll >> 26 & 3, h.pci.device) {
        _ if pll & 1 << 21 != 0 => 800_000,
        _ if fuse & 1 << 24 != 0 => 450_000,
        (0, _) => 450_000,
        (1, 0x160C) => 540_000,
        (2, 0x160C) => 337_500,
        (_, 0x160C) => 675_000,
        (_, 0x0A0C) => 337_500,
        _ => 540_000,
    };
    let (m, n) = match khz { 337_500 => (16, 225), 540_000 => (4, 90), 675_000 => (8, 225), 800_000 => (3, 100), _ => (4, 75) };
    h.divide(m, n);
}

/// The controller works, or does again: a graphics card that slept has forgotten it.
fn alive(host: Host) -> bool {
    match host {
        Host::First => true,
        Host::Own(_) => at(host, |h| super::gpu::power_state(&h.pci).unwrap_or(0) == 0 && (h.linked() || h.link_up())).unwrap_or(false),
    }
}

/// Codecs that have shown up since the last look.
fn meet(codecs: &mut Vec<Codec>) {
    let mut all: Vec<(Host, Vec<(u8, u32)>)> = alloc::vec![(Host::First, sound::first(|h| h.displays.clone()).unwrap_or_default())];
    all.extend(OWN.lock().iter().enumerate().map(|(i, h)| (Host::Own(i), h.displays.clone())));
    for (host, list) in all {
        for (addr, vid) in list {
            if !codecs.iter().any(|c| c.host == host && c.addr == addr) { codecs.push(Codec { host, addr, vid, fg: 0, makers: Vec::new(), pins: Vec::new(), since: 0, said: "" }); }
        }
    }
}

/// One look at everything. What it says: look again soon, for something is there.
fn look() -> bool {
    let mut codecs = CODECS.lock();
    meet(&mut codecs);
    let known = SCREENS.lock().clone();
    let now = uptime_ms();
    let mut more = false;
    let (mut gone, mut fresh) = (Vec::new(), Vec::new());
    for c in codecs.iter_mut() {
        let host = c.host;
        let Some(ctl) = at(host, |h| h.pci) else { continue };
        let gpu = gpu_of(&ctl, c.vid);
        // what is plugged in, as far as the graphics driver says
        let want: Option<Vec<Screen>> = match (&gpu, &known) {
            (None, _) => Some(Vec::new()),
            _ if sockets() => None,
            (Some((g, _)), Some((k, list))) if (g.bus, g.dev) == (k.bus, k.dev) => Some(list.clone()),
            (Some((_, n)), _) if n.starts_with("nvidia") || any() => None,
            _ => Some(Vec::new()),
        };
        let mut outs = OUTS.lock();
        if want.as_ref().is_some_and(|w| w.is_empty()) {
            c.since = 0;
            c.said = if gpu.is_none() { "no driver for the graphics card" } else { "no display with loudspeakers" };
            gone.extend(outs.iter().filter(|o| c.has(o)).map(|o| o.key));
            continue;
        }
        more = true;
        if c.since == 0 { c.since = now; }
        if !alive(host) { c.said = "asleep"; for o in outs.iter_mut().filter(|o| c.has(o)) { o.lit = false; } continue; }
        if c.pins.is_empty() {
            let ok = at(host, |h| { if let Some((g, _)) = &gpu { clock(h, g); } c.read(h) }).unwrap_or(false);
            if !ok { c.said = "does not answer"; continue; }
            crate::klog!("sound: codec {} [{:08x}] of the displays: {} outputs, {} at a time", c.addr, c.vid, c.pins.len(), c.makers.len());
        }
        // which sockets have a display behind them
        let eld = c.has_eld() && want.is_none();
        let there: Option<Vec<(u16, bool)>> = at(host, |h| { c.unhide(h); c.pins.iter().map(|p| {
            if c.newer() { h.ask(c.addr, p.nid, 0x735, 0); }
            let s = h.ask(c.addr, p.nid, 0xF09, 0)?;
            Some((p.nid, s >> 31 != 0 && (!eld || s >> 30 & 1 != 0)))
        }).collect() }).flatten();
        let Some(there) = there else { c.said = "without power"; for o in outs.iter_mut().filter(|o| c.has(o)) { o.lit = false; } continue };
        let there: Vec<u16> = there.into_iter().filter(|x| x.1).map(|x| x.0).collect();
        let lit = |o: &Out| o.blind || o.pins.iter().any(|p| there.contains(p));
        c.said = if there.is_empty() { "says that no display is there" } else { "in use" };
        // more cards than displays: one was unplugged, first of all one that is dark
        let limit = want.as_ref().map_or(c.makers.len(), |w| w.len().min(c.makers.len()));
        let mut mine: Vec<(bool, u32)> = outs.iter().filter(|o| c.has(o)).map(|o| (lit(o), o.key)).collect();
        mine.sort();
        while mine.len() > limit { gone.push(mine.remove(0).1); }
        let mut free: Vec<u16> = there.iter().filter(|p| !outs.iter().any(|o| c.has(o) && !o.blind && o.pins.contains(p))).copied().collect();
        let used = used(&outs, c);
        for o in outs.iter_mut().filter(|o| mine.iter().any(|m| m.1 == o.key)) {
            let mut on = lit(o);
            // (plugged in somewhere else now, or the codec says at last where it is)
            if (!on || o.blind) && mine.len() >= limit && !free.is_empty() { o.pins = alloc::vec![free.remove(0)]; o.blind = false; o.lit = false; on = true; }
            if on && o.lit { o.lit = at(host, |h| c.kept(h, o)).unwrap_or(true); }
            if on && !o.lit { at(host, |h| { if let Some((g, _)) = &gpu { clock(h, g); } program(h, c, o, &used) }); }
            // (without the word of the graphics driver only the socket says that it was unplugged)
            o.dark = if on { 0 } else { o.dark.saturating_add(1) };
            if want.is_none() && o.dark > 3 { gone.push(o.key); }
            o.lit = on;
        }
        // New ones. If no socket says anything although the picture is on: at all of them.
        let blind = mine.is_empty() && there.is_empty() && now - c.since > 8000 && want.as_ref().is_some_and(|w| w.iter().any(|s| s.on));
        let mut sets: Vec<Vec<u16>> = if blind { alloc::vec![c.pins.iter().map(|p| p.nid).collect()] } else { free.iter().map(|p| alloc::vec![*p]).collect() };
        sets.truncate(limit.saturating_sub(mine.len()));
        for pins in sets { match new(c, &ctl, &mut outs, pins, blind, want.as_deref()) { Some(x) => fresh.push(x), None => break } }
    }
    // Intel's codec has power only while a display that plays is on. If it had none when
    // the link was started, the link has to be started once more to find it.
    let on = any() || known.is_some_and(|(g, l)| g.vendor == 0x8086 && l.iter().any(|s| s.on) && super::gpu::bound_driver(&g).is_some());
    let missed = MISSED.load(Relaxed);
    if on && missed < DONE && !codecs.iter().any(|c| c.maker() == INTEL && !c.pins.is_empty()) {
        more = true;
        MISSED.store(missed + 1, Relaxed);
        // (as soon as nothing is played)
        if missed >= 8 && sound::relink() {
            for h in OWN.lock().iter_mut().filter(|h| h.pci.vendor == 0x8086 && h.pci.bus == 0) { if super::gpu::power_state(&h.pci) == Some(0) { h.link_up(); } }
            MISSED.store(if any() { 0 } else { DONE }, Relaxed);
        }
    }
    drop(codecs);
    // (nothing is locked here: programs ask the cards, and those what is above)
    for k in gone {
        let card = { let mut g = OUTS.lock(); let i = g.iter().position(|o| o.key == k); i.map(|i| g.remove(i).card) };
        if let Some(n) = card { cards::remove(n); }
    }
    for (about, face) in fresh {
        let key = face.key;
        let n = cards::add(about, Box::new(face));
        let mut g = OUTS.lock();
        match n { Some(n) => if let Some(o) = g.iter_mut().find(|o| o.key == key) { o.card = n; }, None => g.retain(|o| o.key != key) }
    }
    more
}

/// A display with loudspeakers becomes a sound card.
fn new(c: &Codec, ctl: &PciDevice, outs: &mut Vec<Out>, pins: Vec<u16>, blind: bool, want: Option<&[Screen]>) -> Option<(cards::About, Face)> {
    static KEY: AtomicU32 = AtomicU32::new(1);
    // a converter that one of the sockets can have, and nobody uses
    let mut taken = used(outs, c);
    let maker = *c.makers.iter().find(|m| !taken.contains(m) && c.pins.iter().any(|p| pins.contains(&p.nid) && p.from.contains(m)))?;
    taken.push(maker);
    let tags: Vec<usize> = outs.iter().filter(|o| o.host == c.host).map(|o| o.stream.tag as usize - 1).collect();
    let Some((stream, low)) = at(c.host, |h| {
        // The first is for the loudspeakers, the second loads the firmware of Intel's
        // signal processor: beside them from the end.
        let k = if c.host == Host::First { (2..h.outputs).rev().find(|k| !tags.contains(k)) } else { (0..h.outputs).find(|k| !tags.contains(k)) };
        k.map(|k| (h.output(k), h.low))
    }).flatten() else { crate::klog!("sound: no stream left for a display"); return None };
    let spare = { let mut g = SPARE.lock(); let k = g.iter().position(|r| r.0 == low && Arc::strong_count(&r.1.obj) == 1); k.map(|k| g.remove(k).1) };
    let Some(ring) = spare.or_else(|| Ring::new(low)) else { crate::klog!("sound: out of memory for a display"); return None };
    // what it is called: by the codec, or by the graphics driver (in the order of the sockets)
    let told = if c.has_eld() { at(c.host, |h| c.eld(h, pins[0])).flatten() } else { None };
    let nth = taken.len() - 1;
    let screen = want.and_then(|w| w.iter().find(|s| told.as_ref().is_some_and(|t| !t.1.is_empty() && t.1 == s.title)).or_else(|| w.get(nth)));
    let dp = told.as_ref().map_or(screen.is_some_and(|s| s.port.starts_with("DP") || s.port.starts_with("eDP")), |t| t.0);
    let title = told.map(|t| t.1).filter(|t| !t.is_empty()).or_else(|| screen.map(|s| s.title.clone())).unwrap_or_default();
    let kind = if dp { "DisplayPort" } else { "HDMI" };
    let name = if title.is_empty() { format!("Display ({})", kind) } else { format!("{} ({})", title, kind) };
    let key = KEY.fetch_add(1, Relaxed);
    let o = Out { key, card: 0, host: c.host, codec: c.addr, maker, pins, blind, lit: true, dark: 0, dp, stream, name: name.clone(), busy: false };
    at(c.host, |h| program(h, c, &o, &taken));
    outs.push(o);
    let long = format!("{} at {:02x}:{:02x}.{}{}", name, ctl.bus, ctl.dev, ctl.func, screen.map_or(String::new(), |s| format!(", {}", s.port)));
    let about = cards::About { id: String::from("HDMI"), driver: "HDMI", name: name.clone(), long, dir: super::gfxsysfs::pci_dir(ctl) };
    Some((about, Face { key, stream, ring: Some((low, ring)), name }))
}

// ------------------------------------------------------------------ start, sleep, report

/// A controller without loudspeakers (from sound::init).
pub fn controller(h: Hda) { OWN.lock().push(h); }

pub fn init() {
    if crate::cmdline_arg("snd.display") == Some("off") { return; }
    crate::kthread::spawn("displaysound", || {
        // often after something has changed, for a new picture takes a moment
        let mut soon = 0;
        loop {
            if NEWS.swap(false, AcqRel) { soon = 12; }
            let Some(more) = crate::guard::run("display sound", look) else { let_go(); cards::let_go(); sound::let_go(); return };
            soon = if more { soon - (soon > 0) as i32 } else { 0 };
            if !NEWS.load(Acquire) { crate::kthread::ksleep(&NEWS as *const _ as usize, if soon > 0 { 250 } else if more { 1000 } else { 0 }, false); }
        }
    });
}

/// The computer goes to sleep.
pub fn suspend() {
    for o in OUTS.lock().iter_mut() { o.lit = false; }
    for h in OWN.lock().iter_mut() { if super::gpu::power_state(&h.pci) == Some(0) { h.link_down(); } }
}

/// The displays come back on their own time; the graphics card is awake already.
pub fn resume() {
    for h in OWN.lock().iter_mut() {
        let vid = h.displays.first().map_or((h.pci.vendor as u32) << 16, |d| d.1);
        if gpu_of(&h.pci, vid).is_some_and(|g| super::gpu::power_state(&g.0) == Some(0)) { h.link_up(); }
    }
    kick();
}

/// For /proc/driver/sound
pub fn report() -> String {
    let mut s = String::new();
    if let Some((g, l)) = &*SCREENS.lock() {
        let _ = write!(s, "displays with loudspeakers at {:02x}:{:02x}.{}:", g.bus, g.dev, g.func);
        for x in l { let _ = write!(s, " {} ({}{})", x.port, x.title, if x.on { "" } else { ", off" }); }
        s.push_str(if l.is_empty() { " none\n" } else { "\n" });
    }
    let Some(codecs) = CODECS.try_lock() else { return s };
    for c in codecs.iter() {
        let _ = write!(s, "display codec {} [{:08x}] of {}: {}", c.addr, c.vid, match c.host { Host::First => String::from("the first controller"), Host::Own(i) => format!("controller {}", i + 2) }, c.said);
        if !c.pins.is_empty() { let _ = write!(s, "; outputs"); for p in &c.pins { let _ = write!(s, " {:#x}", p.nid); } let _ = write!(s, ", converters"); for m in &c.makers { let _ = write!(s, " {:#x}", m); } }
        s.push('\n');
    }
    for o in OUTS.lock().iter() { let _ = writeln!(s, "  {}: card {}, converter {:#x} to {:x?}{}, stream {}, {}{}", o.name, sound::number(o.card), o.maker, o.pins, if o.blind { " (the codec does not say where)" } else { "" }, o.stream.tag, if o.lit { "on" } else { "dark" }, if o.busy { ", in use" } else { "" }); }
    s
}
