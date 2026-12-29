//! Sound: Intel High Definition Audio controllers and codecs, with the Linux
//! ALSA device interface on top (/dev/snd/controlC0, /dev/snd/pcmC0D0p), so
//! alsa-lib (aplay, Firefox, PipeWire, PulseAudio) plays sound unmodified.
//!
//! - controller: PCI class 04:03 (HDA), and Intel's audio DSPs (04:01, 04:80)
//!   driven in HDA mode (speakers and headphones)
//! - codec: a generic parser routes every output pin (speaker, headphone,
//!   line out) to a DAC through the mixers/selectors in between, unmutes the
//!   path, turns external amplifiers on (EAPD) and mutes the speakers while
//!   headphones are plugged in
//! - playback: 16-bit stereo at 48 kHz (44.1 kHz on codecs without 48),
//!   through a 256 KiB DMA ring (read/write or mmap access); alsa-lib's plug
//!   layer converts other formats and rates
//! - capture (/dev/snd/pcmC0D0c): the first input stream, from an ADC routed
//!   to the internal microphone, else the headset/mic jack, else line in;
//!   mic bias on, input amplifiers at 0 dB. Digital microphones wired to
//!   Intel's audio DSP instead of the codec come from sof.rs; they are used
//!   unless a headset microphone is plugged in
//!
//! Diagnostics: /proc/asound/cards, /proc/driver/sound
use super::pci::{self, PciDevice};
use super::pcipower;
use crate::mm::{phys_to_virt, pmm, shm::ShmObj};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, Ordering};
use spin::Mutex;

// ------------------------------------------------------------------ controller

const GCAP: usize = 0x00; const GCTL: usize = 0x08; const STATESTS: usize = 0x0E; const INTCTL: usize = 0x20; const SSYNC: usize = 0x38;
const CORBLBASE: usize = 0x40; const CORBUBASE: usize = 0x44; const CORBWP: usize = 0x48; const CORBRP: usize = 0x4A; const CORBCTL: usize = 0x4C; const CORBSIZE: usize = 0x4E;
const RIRBLBASE: usize = 0x50; const RIRBUBASE: usize = 0x54; const RIRBWP: usize = 0x58; const RINTCNT: usize = 0x5A; const RIRBCTL: usize = 0x5C; const RIRBSTS: usize = 0x5D; const RIRBSIZE: usize = 0x5E;
const ICOI: usize = 0x60; const ICII: usize = 0x64; const ICIS: usize = 0x68;
// stream descriptor registers (from the descriptor base)
const SD_CTL: usize = 0x00; const SD_STS: usize = 0x03; const SD_LPIB: usize = 0x04; const SD_CBL: usize = 0x08; const SD_LVI: usize = 0x0C;
const SD_FMT: usize = 0x12; const SD_BDPL: usize = 0x18; const SD_BDPU: usize = 0x1C;

pub const RING_PAGES: usize = 64;
pub const RING: usize = RING_PAGES * 4096;
const TAG: u32 = 1;
const TAG_IN: u32 = 2;

pub struct Hda {
    pub base: usize, pub pci: PciDevice,
    corb: u64, rirb: u64, rirb_rp: u16, immediate: bool,
    codec: u8, out_sd: usize, in_sd: usize,
    /// set up and in use: commands do not wait long any more
    up: bool,
    /// capture: the ADC and its input pin (adc 0 = no capture path)
    adc: u16, in_pin: u16, in_kind: &'static str,
    /// the microphones behind Intel's DSP, and whether capture uses them now
    /// digital microphones, and whether they are what is recorded now
    mics: Option<Mutex<Box<dyn Mics + Send>>>, dmic: bool,
    cbdl: u64, cring: alloc::sync::Arc<ShmObj>, cring_phys: Vec<u64>,
    /// the configured output paths: (pin, is headphone, path nodes from the pin to the DAC)
    outs: Vec<(u16, bool, Vec<u16>)>, dacs: Vec<u16>, hp_pins: Vec<u16>, spk_pins: Vec<u16>,
    fmt: u16, rate: u32,
    bdl: u64, ring: alloc::sync::Arc<ShmObj>, ring_phys: Vec<u64>,
    vendor: u32, pub log: String, hp_in: bool,
    /// line outs, which fall silent like loudspeakers when headphones are there
    line_pins: Vec<u16>,
    /// the widgets of the codec, and what its amplifiers for inputs and outputs can do
    kinds: Vec<(u16, u32, u32)>, caps: (u32, u32),
    /// output streams the controller has
    pub outputs: usize,
    /// it reaches the memory below 4 GiB only, as far as one knows
    pub low: bool,
    /// codecs of displays (HDMI, DisplayPort) on the same link: address, vendor and device
    pub displays: Vec<(u8, u32)>,
}

/// A page that a controller can reach.
fn page_for(low: bool) -> Option<u64> {
    if !low { return pmm::alloc_zeroed(); }
    let p = pmm::low_alloc(1, 1)?;
    unsafe { core::ptr::write_bytes(phys_to_virt(p), 0, 4096); }
    Some(p)
}

/// The sound of a stream: a ring that programs map, and the list of its pages for the controller.
pub struct Ring { pub obj: alloc::sync::Arc<ShmObj>, pub pages: Vec<u64>, pub list: u64 }
impl Ring {
    pub fn new(low: bool) -> Option<Ring> {
        let obj = alloc::sync::Arc::new(if low { ShmObj::fixed(pmm::low_alloc(RING_PAGES, 1)?, RING_PAGES) } else { ShmObj::new(RING as u64) });
        let mut pages = Vec::new();
        for i in 0..RING_PAGES { pages.push(obj.frame(i)?); }
        Some(Ring { obj, pages, list: page_for(low)? })
    }
}

/// One stream of a controller: `sd` is where its registers begin.
#[derive(Clone, Copy)]
pub struct Stream { pub base: usize, pub sd: usize, pub tag: u8 }
impl Stream {
    fn r8(&self, o: usize) -> u8 { unsafe { crate::arch::cpu::mmio_read((self.base + self.sd + o) as *const u8) } }
    fn w8(&self, o: usize, v: u8) { unsafe { crate::arch::cpu::mmio_write((self.base + self.sd + o) as *mut u8, v) } }
    fn w16(&self, o: usize, v: u16) { unsafe { crate::arch::cpu::mmio_write((self.base + self.sd + o) as *mut u16, v) } }
    fn w32(&self, o: usize, v: u32) { unsafe { crate::arch::cpu::mmio_write((self.base + self.sd + o) as *mut u32, v) } }
    fn until(&self, bit: u8, on: bool) {
        let end = crate::arch::pit::uptime_us() + 10_000;
        while (self.r8(SD_CTL) & bit != 0) != on && crate::arch::pit::uptime_us() < end { core::hint::spin_loop(); }
    }
    fn reset(&self) {
        self.w8(SD_CTL, self.r8(SD_CTL) & !2);
        self.until(2, false);
        self.w8(SD_CTL, self.r8(SD_CTL) | 1);
        self.until(1, true);
        crate::drivers::net::spin_ms(1);
        self.w8(SD_CTL, self.r8(SD_CTL) & !1);
        self.until(1, false);
        self.w8(SD_STS, 0x1C);
    }

    /// Program it for a cyclic buffer of `bytes` (a multiple of 128) at the
    /// start of the ring: one descriptor per page, at least two.
    pub fn setup(&self, pages: &[u64], list: u64, bytes: usize, fmt: u16) {
        self.reset();
        let mut ents: Vec<(u64, u32)> = Vec::new();
        let mut off = 0;
        while off < bytes {
            let n = (4096 - off % 4096).min(bytes - off);
            ents.push((pages[off / 4096] + (off % 4096) as u64, n as u32));
            off += n;
        }
        if ents.len() == 1 {
            let (a, n) = ents[0];
            let half = (n / 2) & !127;
            ents = alloc::vec![(a, half), (a + half as u64, n - half)];
        }
        let bdl = phys_to_virt(list) as *mut u32;
        for (i, (a, n)) in ents.iter().enumerate() {
            unsafe {
                core::ptr::write_volatile(bdl.add(i * 4), *a as u32);
                core::ptr::write_volatile(bdl.add(i * 4 + 1), (*a >> 32) as u32);
                core::ptr::write_volatile(bdl.add(i * 4 + 2), *n);
                core::ptr::write_volatile(bdl.add(i * 4 + 3), 0);
            }
        }
        self.w32(SD_BDPL, list as u32);
        self.w32(SD_BDPU, (list >> 32) as u32);
        self.w32(SD_CBL, bytes as u32);
        self.w16(SD_LVI, (ents.len() - 1) as u16);
        self.w16(SD_FMT, fmt);
        // stream tag in bits 23:20 of SD_CTL
        self.w8(SD_CTL + 2, (self.r8(SD_CTL + 2) & 0x0F) | self.tag << 4);
        unsafe { crate::arch::cpu::mmio_write((self.base + SSYNC) as *mut u32, 0u32); }
    }
    /// For good: the controller lets go of the ring.
    pub fn stop(&self) { self.run(false); self.reset(); }
    pub fn run(&self, on: bool) { let v = self.r8(SD_CTL); self.w8(SD_CTL, if on { v | 2 } else { v & !2 }); }
    pub fn at(&self) -> usize { unsafe { crate::arch::cpu::mmio_read((self.base + self.sd + SD_LPIB) as *const u32) as usize } }
}

/// A command for a codec
fn word(codec: u8, nid: u16, verb: u32, payload: u32) -> u32 {
    (codec as u32) << 28 | (nid as u32 & 0x7F) << 20 | if verb > 0xF { (verb & 0xFFF) << 8 | (payload & 0xFF) } else { (verb & 0xF) << 16 | (payload & 0xFFFF) }
}

impl Hda {
    fn r8(&self, o: usize) -> u8 { unsafe { crate::arch::cpu::mmio_read((self.base + o) as *const u8) } }
    fn r16(&self, o: usize) -> u16 { unsafe { crate::arch::cpu::mmio_read((self.base + o) as *const u16) } }
    fn r32(&self, o: usize) -> u32 { unsafe { crate::arch::cpu::mmio_read((self.base + o) as *const u32) } }
    fn w8(&self, o: usize, v: u8) { unsafe { crate::arch::cpu::mmio_write((self.base + o) as *mut u8, v) } }
    fn w16(&self, o: usize, v: u16) { unsafe { crate::arch::cpu::mmio_write((self.base + o) as *mut u16, v) } }
    fn w32(&self, o: usize, v: u32) { unsafe { crate::arch::cpu::mmio_write((self.base + o) as *mut u32, v) } }

    fn wait(&self, f: impl Fn(&Hda) -> bool, us: u64) -> bool {
        let end = crate::arch::pit::uptime_us() + us;
        loop {
            if f(self) { return true; }
            if crate::arch::pit::uptime_us() > end { return false; }
            core::hint::spin_loop();
        }
    }

    /// Reset the link and see who is on it. `slow`: more time for everything.
    fn reset(&mut self, slow: u64) -> Option<u16> {
        // stop the command rings, then cycle CRST
        self.w8(CORBCTL, 0); self.w8(RIRBCTL, 0);
        self.wait(|h| h.r8(CORBCTL) & 2 == 0 && h.r8(RIRBCTL) & 2 == 0, 10_000);
        self.w16(STATESTS, 0x7FFF);
        self.w32(GCTL, self.r32(GCTL) & !1);
        if !self.wait(|h| h.r32(GCTL) & 1 == 0, 100_000) { return None; }
        crate::drivers::net::spin_ms(1 + slow);
        self.w32(GCTL, self.r32(GCTL) | 1);
        if !self.wait(|h| h.r32(GCTL) & 1 != 0, 100_000) { return None; }
        // codecs need 521 us after reset to request an address; some take longer
        crate::drivers::net::spin_ms(2 + slow);
        self.wait(|h| h.r16(STATESTS) & 0x7FFF != 0, 20_000 * (1 + slow));
        crate::drivers::net::spin_ms(1); // (the others, when the first is there)
        self.w32(INTCTL, 0);
        let codecs = self.r16(STATESTS) & 0x7FFF;
        self.w16(STATESTS, codecs);
        self.immediate = !self.rings();
        if self.immediate { let _ = writeln!(self.log, "command rings do not start: immediate commands"); }
        Some(codecs)
    }

    fn rings(&mut self) -> bool {
        if self.corb == 0 {
            let (Some(corb), Some(rirb)) = (page_for(self.low), page_for(self.low)) else { return false };
            self.corb = corb; self.rirb = rirb;
        }
        let (corb, rirb) = (self.corb, self.rirb);
        self.w8(CORBCTL, 0); self.w8(RIRBCTL, 0);
        self.wait(|h| h.r8(CORBCTL) & 2 == 0 && h.r8(RIRBCTL) & 2 == 0, 10_000);
        self.w8(RIRBSTS, 5);
        self.w32(CORBLBASE, corb as u32); self.w32(CORBUBASE, (corb >> 32) as u32);
        let cs = self.r8(CORBSIZE);
        self.w8(CORBSIZE, (cs & !3) | if cs & 0x40 != 0 { 2 } else if cs & 0x20 != 0 { 1 } else { 0 });
        // CORB read pointer reset (the bit reads back set on most controllers)
        self.w16(CORBRP, 0x8000);
        self.wait(|h| h.r16(CORBRP) & 0x8000 != 0, 1_000);
        self.w16(CORBRP, 0);
        self.wait(|h| h.r16(CORBRP) & 0x8000 == 0, 1_000);
        self.w16(CORBWP, 0);
        self.w32(RIRBLBASE, rirb as u32); self.w32(RIRBUBASE, (rirb >> 32) as u32);
        let rs = self.r8(RIRBSIZE);
        self.w8(RIRBSIZE, (rs & !3) | if rs & 0x40 != 0 { 2 } else if rs & 0x20 != 0 { 1 } else { 0 });
        self.w16(RIRBWP, 0x8000);
        self.w16(RINTCNT, 1);
        self.rirb_rp = 0;
        self.w8(CORBCTL, 2);
        // DMA on + response interrupt status (the controller stops after RINTCNT
        // responses until RIRBSTS is cleared; INTCTL stays 0, so no IRQ is raised)
        self.w8(RIRBCTL, 3);
        self.wait(|h| h.r8(CORBCTL) & 2 != 0 && h.r8(RIRBCTL) & 2 != 0, 10_000)
    }

    /// Send one verb and wait for its response.
    fn cmd(&mut self, nid: u16, verb: u32, payload: u32) -> Option<u32> {
        let v = word(self.codec, nid, verb, payload);
        for again in 0..3 {
            if self.immediate { break; }
            let wp = (self.r16(CORBWP) as usize + 1) % 256;
            unsafe { core::ptr::write_volatile((phys_to_virt(self.corb) as *mut u32).add(wp), v); }
            self.w16(CORBWP, wp as u16);
            let end = crate::arch::pit::uptime_us() + if self.up { 50_000 } else { 200_000 };
            loop {
                let hw = self.r16(RIRBWP) & 0xFF;
                while self.rirb_rp != hw {
                    self.rirb_rp = (self.rirb_rp + 1) % 256;
                    let e = unsafe { core::ptr::read_volatile((phys_to_virt(self.rirb) as *const u64).add(self.rirb_rp as usize)) };
                    self.w8(RIRBSTS, 5);
                    // (skip what nobody asked for, and what another codec says too late)
                    if (e >> 32) & 0x1F == self.codec as u64 { return Some(e as u32); }
                }
                if crate::arch::pit::uptime_us() > end { break; }
                core::hint::spin_loop();
            }
            // no answer: start the rings again, then without them
            if self.log.len() < 4096 { let _ = writeln!(self.log, "codec {}: no answer to {:08x}", self.codec, v); }
            if self.up && again > 0 { return None; }
            if again == 2 || !self.rings() { self.immediate = true; }
        }
        self.at_once(v)
    }

    fn at_once(&mut self, v: u32) -> Option<u32> {
        if !self.wait(|h| h.r16(ICIS) & 1 == 0, 10_000) { return None; }
        self.w16(ICIS, 2);
        self.w32(ICOI, v);
        self.w16(ICIS, 1);
        if !self.wait(|h| h.r16(ICIS) & 3 == 2, 20_000) { return None; }
        Some(self.r32(ICII))
    }

    /// `cmd` for the codec of a display. It may be without power, for the graphics
    /// card switches it: no answer is no fault then, and the command rings, which the
    /// loudspeakers need too, stay as they are.
    pub fn ask(&mut self, codec: u8, nid: u16, verb: u32, payload: u32) -> Option<u32> {
        let v = word(codec, nid, verb, payload);
        if self.immediate { return self.at_once(v); }
        self.rirb_rp = self.r16(RIRBWP) & 0xFF;
        self.w8(RIRBSTS, 5);
        let wp = (self.r16(CORBWP) as usize + 1) % 256;
        unsafe { core::ptr::write_volatile((phys_to_virt(self.corb) as *mut u32).add(wp), v); }
        self.w16(CORBWP, wp as u16);
        let end = crate::arch::pit::uptime_us() + 5_000;
        loop {
            let hw = self.r16(RIRBWP) & 0xFF;
            while self.rirb_rp != hw {
                self.rirb_rp = (self.rirb_rp + 1) % 256;
                let e = unsafe { core::ptr::read_volatile((phys_to_virt(self.rirb) as *const u64).add(self.rirb_rp as usize)) };
                self.w8(RIRBSTS, 5);
                if (e >> 32) & 0x1F == codec as u64 { return Some(e as u32); }
            }
            if crate::arch::pit::uptime_us() > end { return None; }
            core::hint::spin_loop();
        }
    }

    /// Up again after a sleep, for one that has the codecs of displays only. Which are
    /// there may be known only now.
    pub fn link_up(&mut self) -> bool {
        power_up(&self.pci);
        let Some(all) = (0..4u64).find_map(|t| self.reset(t * t * 5).filter(|c| *c != 0)) else { return false };
        for c in (0..15u8).filter(|c| all >> c & 1 != 0) {
            let vid = self.ask(c, 0, 0xF00, 0).unwrap_or(0);
            if for_display(vid) && !self.displays.contains(&(c, vid)) { self.displays.push((c, vid)); }
        }
        true
    }
    /// The link runs (its registers are gone while the device has no power).
    pub fn linked(&self) -> bool { let g = self.r32(GCTL); g != u32::MAX && g & 1 != 0 }
    /// Output stream `k` of the controller.
    pub fn output(&self, k: usize) -> Stream { Stream { base: self.base, sd: self.out_sd + 0x20 * k, tag: k as u8 + 1 } }
    /// Haswell and Broadwell: the clock of the link is that of the display engine by n, times m.
    pub fn divide(&self, m: u16, n: u16) { self.w16(0x100C, m); self.w16(0x1010, n); }
    pub fn link_down(&mut self) {
        self.w8(CORBCTL, 0); self.w8(RIRBCTL, 0);
        self.w32(GCTL, self.r32(GCTL) & !1);
        super::gpu::set_power(&self.pci, 3);
    }

    fn param(&mut self, nid: u16, p: u32) -> u32 { self.cmd(nid, 0xF00, p).unwrap_or(0) }
}

// ------------------------------------------------------------------ codec

fn conns(h: &mut Hda, nid: u16) -> Vec<u16> { connections(|verb, p| h.cmd(nid, verb, p).unwrap_or(0)) }

/// What a widget can take its sound from. `ask`: a verb for it.
pub fn connections(mut ask: impl FnMut(u32, u32) -> u32) -> Vec<u16> {
    let l = ask(0xF00, 0x0E);
    let long = l & 0x80 != 0;
    let n = (l & 0x7F) as usize;
    let mut out: Vec<u16> = Vec::new();
    let per = if long { 2 } else { 4 };
    let mut i = 0;
    while i < n {
        let r = ask(0xF02, i as u32);
        for k in 0..per {
            if i + k >= n { break; }
            let e = if long { (r >> (16 * k)) & 0xFFFF } else { (r >> (8 * k)) & 0xFF };
            let (range, id) = if long { (e & 0x8000 != 0, (e & 0x7FFF) as u16) } else { (e & 0x80 != 0, (e & 0x7F) as u16) };
            if range {
                if let Some(&prev) = out.last() { for x in prev + 1..=id { out.push(x); } }
            } else { out.push(id); }
        }
        i += per;
    }
    out
}

/// 0 dB on an amplifier (its offset), unmuted
fn amp(h: &mut Hda, nid: u16, out: bool, index: u32, afg_cap: u32) {
    let caps = h.param(nid, 0x09);
    let cap = if caps & 8 != 0 { h.param(nid, if out { 0x12 } else { 0x0D }) } else { afg_cap };
    let gain = cap & 0x7F;
    let v = if out { 0x8000 } else { 0x4000 } | 0x3000 | (index & 0xF) << 8 | gain;
    let _ = h.cmd(nid, 0x3, v);
}

fn mute_pin(h: &mut Hda, pin: u16, hp: bool, on: bool) {
    let ctl = if on { 0x40 | if hp { 0x80 } else { 0 } } else { 0 };
    let _ = h.cmd(pin, 0x707, ctl);
}

fn setup_codec(h: &mut Hda) -> Result<(), String> {
    let vid = h.param(0, 0x00);
    h.vendor = vid;
    let sub = h.param(0, 0x04);
    let (start, n) = ((sub >> 16) & 0xFF, sub & 0xFF);
    let mut afg = None;
    for fg in start..start + n { if h.param(fg as u16, 0x05) & 0xFF == 1 { afg = Some(fg as u16); } }
    let afg = afg.ok_or_else(|| format!("codec {:08x}: no audio function group", vid))?;
    // D0, and wait until it is there (converters and pins follow the group)
    let _ = h.cmd(afg, 0x705, 0);
    for _ in 0..50 {
        crate::drivers::net::spin_ms(10);
        if h.cmd(afg, 0xF05, 0).unwrap_or(0) & 0xF0 == 0 { break; }
    }
    let afg_out_cap = h.param(afg, 0x12);
    let afg_in_cap = h.param(afg, 0x0D);
    let ws = h.param(afg, 0x04);
    let (wstart, wn) = ((ws >> 16) & 0xFF, ws & 0xFF);
    let mut kinds: Vec<(u16, u32, u32)> = Vec::new();
    for nid in wstart..wstart + wn {
        let caps = h.param(nid as u16, 0x09);
        kinds.push((nid as u16, (caps >> 20) & 0xF, caps));
    }
    let kind_of = |n: u16| kinds.iter().find(|k| k.0 == n).map(|k| k.1);
    // output pins: speakers first, then headphones, then line outs
    let mut pins: Vec<(u16, u32, bool)> = Vec::new();
    let mut spare: Vec<(u16, u32, bool)> = Vec::new();
    for &(nid, kind, _) in &kinds {
        if kind != 4 { continue; }
        let cfg = h.cmd(nid, 0xF1C, 0).unwrap_or(0);
        let conn = (cfg >> 30) & 3;
        let dev = (cfg >> 20) & 0xF;
        let pcap = h.param(nid, 0x0C);
        if pcap & 0x10 == 0 { continue; }
        if conn == 1 || dev > 2 {
            // not an output, says the firmware. (Digital ones never are.)
            if kinds.iter().any(|k| k.0 == nid && k.2 & 0x200 == 0) { spare.push((nid, if pcap & 0x10000 != 0 { 1 } else { 0 }, false)); }
            continue;
        }
        pins.push((nid, dev, pcap & 0x4 != 0));
    }
    if pins.is_empty() && !spare.is_empty() {
        // the firmware left the table of pins empty: all that can be outputs
        let _ = writeln!(h.log, "no output pin is set up by the firmware: trying {} of them", spare.len());
        pins = spare;
    }
    pins.sort_by_key(|p| match p.1 { 1 => 0, 2 => 1, _ => 2 });
    // the 16-bit 48 kHz (or 44.1 kHz) format
    let rates = h.param(afg, 0x0A);
    let (rate, fmt) = if rates & (1 << 6) != 0 || rates == 0 { (48000, 0x0011) } else { (44100, 0x4011) };
    h.rate = rate; h.fmt = fmt;
    for (pin, dev, presence) in pins {
        // breadth-first search from the pin to a DAC
        let mut prev: Vec<(u16, u16)> = alloc::vec![(pin, 0)];
        let mut queue = alloc::vec![pin];
        let mut dac = None;
        while let Some(x) = queue.first().copied() {
            queue.remove(0);
            if kind_of(x) == Some(0) { dac = Some(x); break; }
            if prev.len() > 64 { break; }
            for c in conns(h, x) {
                if prev.iter().any(|p| p.0 == c) { continue; }
                match kind_of(c) { Some(0) if kinds.iter().any(|k| k.0 == c && k.2 & 0x200 != 0) => {} Some(0) | Some(2) | Some(3) => { prev.push((c, x)); queue.push(c); } _ => {} }
            }
        }
        let Some(dac) = dac else { let _ = writeln!(h.log, "pin {:#x}: no path to a DAC", pin); continue };
        let mut path = alloc::vec![dac];
        let mut cur = dac;
        while cur != pin {
            let Some(&(_, p)) = prev.iter().find(|q| q.0 == cur) else { break };
            path.push(p);
            cur = p;
        }
        path.reverse(); // pin ... dac
        for (i, &nid) in path.iter().enumerate() {
            let caps = kinds.iter().find(|k| k.0 == nid).map(|k| k.2).unwrap_or(0);
            if caps & (1 << 10) != 0 { let _ = h.cmd(nid, 0x705, 0); }
            if let Some(&next) = path.get(i + 1) {
                let list = conns(h, nid);
                let idx = list.iter().position(|c| *c == next).unwrap_or(0) as u32;
                let kind = kind_of(nid).unwrap_or(0);
                if (kind == 3 || kind == 4) && list.len() > 1 { let _ = h.cmd(nid, 0x701, idx); }
                if (kind == 2 || kind == 3) && caps & 2 != 0 {
                    // this input open, the others (loops from the microphones) shut
                    if kind == 2 { for i in 0..list.len().min(16) as u32 { if i != idx { let _ = h.cmd(nid, 0x3, 0x7080 | i << 8); } } }
                    amp(h, nid, false, idx, afg_in_cap);
                }
            }
            if caps & 4 != 0 { amp(h, nid, true, 0, afg_out_cap); }
        }
        let hp = dev == 2;
        mute_pin(h, pin, hp, true);
        let pcap = h.param(pin, 0x0C);
        if pcap & (1 << 16) != 0 { let _ = h.cmd(pin, 0x70C, 2); } // EAPD
        if !h.dacs.contains(&dac) { h.dacs.push(dac); }
        if hp && presence { h.hp_pins.push(pin); } else if dev == 1 { h.spk_pins.push(pin); } else if dev == 0 { h.line_pins.push(pin); }
        let _ = writeln!(h.log, "{} pin {:#x} -> DAC {:#x} via {:x?}", match dev { 1 => "speaker", 2 => "headphone", _ => "line out" }, pin, dac, path);
        h.outs.push((pin, hp, path));
    }
    if h.dacs.is_empty() { return Err(format!("codec {:08x}: no output path", vid)); }
    for d in h.dacs.clone() {
        let _ = h.cmd(d, 0x706, TAG << 4);
        let _ = h.cmd(d, 0x2, h.fmt as u32);
    }
    (h.kinds, h.caps) = (kinds, (afg_in_cap, afg_out_cap));
    setup_capture(h);
    Ok(())
}

/// The inputs of the codec, the one to record from first: a microphone that is
/// plugged in, then what is plugged into line in, then the internal microphone,
/// then jacks of which one cannot tell. (pin, rank)
fn inputs(h: &mut Hda) -> Vec<(u16, u32)> {
    let mut pins: Vec<(u16, u32)> = Vec::new();
    for (nid, kind, _) in h.kinds.clone() {
        if kind != 4 { continue; }
        let cfg = h.cmd(nid, 0xF1C, 0).unwrap_or(0);
        let (conn, dev, loc) = ((cfg >> 30) & 3, (cfg >> 20) & 0xF, (cfg >> 24) & 0x3F);
        let pcap = h.param(nid, 0x0C);
        if conn == 1 || pcap & 0x20 == 0 { continue; }
        let internal = conn == 2 || loc & 0x30 == 0x10;
        // (bit 8 of the configuration: the jack cannot tell, whatever the pin says)
        let there = !internal && pcap & 4 != 0 && cfg & 0x100 == 0 && h.cmd(nid, 0xF09, 0).unwrap_or(0) & 0x8000_0000 != 0;
        pins.push((nid, match (dev, internal) { (0xA, false) if there => 0, (0x8, _) if there => 1, (0xA, true) => 2, (0xA, false) => 3, (0x8, _) => 4, _ => continue }));
    }
    pins.sort_by_key(|p| p.1);
    pins
}

/// Capture: a path from an ADC through selectors and mixers to the best input
/// that has one, mic bias on.
fn setup_capture(h: &mut Hda) {
    let kinds = h.kinds.clone();
    let (afg_in_cap, afg_out_cap) = h.caps;
    let kind_of = |n: u16| kinds.iter().find(|k| k.0 == n).map(|k| k.1);
    let pins = inputs(h);
    // (it may have recorded from another one before)
    if h.adc != 0 { let a = h.adc; let _ = h.cmd(a, 0x706, 0); }
    let adcs: Vec<u16> = kinds.iter().filter(|k| k.1 == 1).map(|k| k.0).collect();
    for &(pin, rank) in &pins {
        for &adc in &adcs {
            // breadth-first from the ADC along its connection lists to the pin
            let mut prev: Vec<(u16, u16)> = alloc::vec![(adc, 0)];
            let mut queue = alloc::vec![adc];
            let mut found = false;
            while let Some(x) = queue.first().copied() {
                queue.remove(0);
                if x == pin { found = true; break; }
                if prev.len() > 64 { break; }
                for c in conns(h, x) {
                    if prev.iter().any(|p| p.0 == c) { continue; }
                    match kind_of(c) { Some(2) | Some(3) | Some(4) => { prev.push((c, x)); queue.push(c); } _ => {} }
                }
            }
            if !found { continue; }
            let mut path = alloc::vec![pin];
            let mut cur = pin;
            while cur != adc { let Some(&(_, p)) = prev.iter().find(|q| q.0 == cur) else { break }; path.push(p); cur = p; }
            path.reverse(); // adc ... pin
            for (i, &nid) in path.iter().enumerate() {
                let caps = kinds.iter().find(|k| k.0 == nid).map(|k| k.2).unwrap_or(0);
                if caps & (1 << 10) != 0 { let _ = h.cmd(nid, 0x705, 0); }
                if let Some(&next) = path.get(i + 1) {
                    let list = conns(h, nid);
                    let idx = list.iter().position(|c| *c == next).unwrap_or(0) as u32;
                    let kind = kind_of(nid).unwrap_or(0);
                    if (kind == 1 || kind == 3) && list.len() > 1 { let _ = h.cmd(nid, 0x701, idx); }
                    if caps & 2 != 0 { amp(h, nid, false, idx, afg_in_cap); }
                }
                if nid != adc && caps & 4 != 0 { amp(h, nid, true, 0, afg_out_cap); }
            }
            // the pin: input enabled, mic bias 80% where it has one
            let pcap = h.param(pin, 0x0C);
            let mic = matches!(rank, 0 | 2 | 3);
            let vref = if mic && pcap & (1 << 10) != 0 { 4 } else if mic && pcap & (1 << 9) != 0 { 2 } else { 0 };
            let _ = h.cmd(pin, 0x707, 0x20 | vref);
            if h.param(pin, 0x09) & 2 != 0 { amp(h, pin, false, 0, afg_in_cap); }
            let _ = h.cmd(adc, 0x706, TAG_IN << 4);
            let _ = h.cmd(adc, 0x2, h.fmt as u32);
            h.adc = adc; h.in_pin = pin;
            h.in_kind = match rank { 2 => "internal microphone", 0 | 3 => "microphone jack", _ => "line in" };
            let _ = writeln!(h.log, "capture: {} pin {:#x} -> ADC {:#x} via {:x?}", h.in_kind, pin, adc, path);
            return;
        }
    }
    let _ = writeln!(h.log, "capture: no input path ({} input pins, {} ADCs)", pins.len(), adcs.len());
}

/// Headphones in: loudspeakers off, the built-in ones and those at the line outs
/// of a desktop computer (checked a few times a second while playing)
fn jack_check(h: &mut Hda) {
    if h.hp_pins.is_empty() || h.spk_pins.is_empty() && h.line_pins.is_empty() { return; }
    let mut present = false;
    for p in h.hp_pins.clone() { if h.cmd(p, 0xF09, 0).unwrap_or(0) & 0x8000_0000 != 0 { present = true; } }
    if present == h.hp_in { return; }
    h.hp_in = present;
    for p in h.spk_pins.iter().chain(&h.line_pins).copied().collect::<Vec<_>>() { mute_pin(h, p, false, !present); }
}

// ------------------------------------------------------------------ stream

impl Hda {
    /// the playback (c = 0) or capture (c = 1) stream
    fn stream(&self, c: usize) -> Stream { Stream { base: self.base, sd: if c == 1 { self.in_sd } else { self.out_sd }, tag: if c == 1 { TAG_IN } else { TAG } as u8 } }
    fn rphys(&self, c: usize) -> &Vec<u64> { if c == 1 { &self.cring_phys } else { &self.ring_phys } }
    fn stream_setup(&self, c: usize, bytes: usize) { self.stream(c).setup(self.rphys(c), if c == 1 { self.cbdl } else { self.bdl }, bytes, self.fmt); }

    fn has_capture(&self) -> bool { self.adc != 0 || self.mics.is_some() }
    fn capture_kind(&self) -> &'static str { if self.dmic || (self.adc == 0 && self.mics.is_some()) { "digital microphones" } else if self.adc != 0 { self.in_kind } else { "none" } }

    /// Choose the source of a recording and program it: the digital
    /// microphones, unless there is a microphone in the headset jack (or the
    /// DSP does not work and the codec has some input).
    fn capture_setup(&mut self, bytes: usize) -> bool {
        self.dmic = false;
        // (something may have been plugged in since the last recording)
        if self.adc != 0 && inputs(self).first().is_some_and(|p| p.0 != self.in_pin) { setup_capture(self); }
        let jack = self.adc != 0 && self.in_kind == "microphone jack" && { let p = self.in_pin; self.cmd(p, 0xF09, 0).unwrap_or(0) & 0x8000_0000 != 0 };
        if !jack { if let Some(s) = &self.mics { if s.lock().prepare() { self.dmic = true; return true; } } }
        if self.adc == 0 { return false; }
        self.stream_setup(1, bytes);
        true
    }

    fn run(&self, c: usize, on: bool) {
        if c == 1 && self.dmic {
            if let Some(s) = &self.mics { if on { s.lock().start() } else { s.lock().stop(100_000) } }
            return;
        }
        self.stream(c).run(on);
    }

    fn lpib(&self, c: usize) -> usize { self.stream(c).at() }
}

/// Digital microphones that are not at the codec but have a way of their own to the
/// memory: Intel's (sof.rs) and AMD's (acp.rs). The first card's recordings have them.
pub trait Mics {
    /// Ready to start. False: they do not work now.
    fn prepare(&mut self) -> bool;
    fn start(&mut self);
    /// `us`: how long it may take
    fn stop(&mut self, us: u64);
    /// Nobody records any more.
    fn release(&mut self) {}
    /// The computer sleeps: it is all to be done again afterwards.
    fn forget(&mut self);
    /// Running, but nothing has come for half a second
    fn stalled(&self) -> bool;
    /// Forget what was recorded up to now.
    fn skip(&mut self);
    /// Hand every new frame to `out`, as two 16-bit samples.
    fn pull(&mut self, out: &mut dyn FnMut(u64, u32)) -> u64;
    /// for /proc/driver/sound
    fn says(&self) -> String;
}

/// Microphones found after the card (the firmware's tables are read later). False: there
/// is no card, or it has some already.
pub fn microphones(m: Box<dyn Mics + Send>) -> bool {
    let done = first(|h| {
        if h.mics.is_some() { return false; }
        if !h.has_capture() {
            let Some(r) = Ring::new(h.low) else { return false };
            (h.cring, h.cring_phys, h.cbdl) = (r.obj, r.pages, r.list);
        }
        h.mics = Some(Mutex::new(m));
        true
    }) == Some(true);
    // (the files of a recording may not have been there)
    if done { files(); crate::proc::event(); }
    done
}

/// What the ALSA side needs of a sound card: this one's or a USB device's
/// (super::uaudio). `c`: 0 playback, 1 capture. The sound lies in a ring of
/// `RING` bytes, 16-bit stereo.
pub trait Back {
    fn rate(&self, c: usize) -> u64;
    fn has(&self, c: usize) -> bool;
    /// the card's name, and what its streams are called
    fn title(&self) -> (String, &'static str);
    fn run(&self, c: usize, on: bool);
    /// where the hardware is in the ring, in bytes
    fn at(&self, c: usize) -> usize;
    /// Get ready for a cyclic buffer of `bytes`.
    fn ready(&mut self, c: usize, bytes: usize) -> bool;
    /// Nobody uses it any more.
    fn release(&mut self, _c: usize) {}
    fn page(&self, c: usize, page: usize) -> *mut u8;
    /// frames taken out of the ring and not heard yet
    fn lag(&self, _c: usize) -> u64 { 0 }
    /// digital microphones, which bring their sound another way
    fn dsp(&self) -> Option<&Mutex<Box<dyn Mics + Send>>> { None }
    fn look(&mut self) {}
    /// What programs map, for a card in cards.rs.
    fn ring(&self, _c: usize) -> Option<alloc::sync::Arc<ShmObj>> { None }

    /// Copy out of the capture buffer from byte `off`, wrapping at `size`
    fn ring_read(&self, off: usize, size: usize, out: &mut [u8]) {
        let mut done = 0;
        while done < out.len() {
            let pos = (off + done) % size;
            let (page, in_page) = (pos / 4096, pos % 4096);
            let n = (4096 - in_page).min(out.len() - done).min(size - pos);
            unsafe { core::ptr::copy_nonoverlapping(self.page(1, page).add(in_page), out[done..].as_mut_ptr(), n); }
            done += n;
        }
    }
    /// Copy into the buffer at byte `off`, wrapping at `size` bytes
    fn ring_write(&self, off: usize, size: usize, data: &[u8]) {
        let mut done = 0;
        while done < data.len() {
            let pos = (off + done) % size;
            let (page, in_page) = (pos / 4096, pos % 4096);
            let n = (4096 - in_page).min(data.len() - done).min(size - pos);
            unsafe { core::ptr::copy_nonoverlapping(data[done..].as_ptr(), self.page(0, page).add(in_page), n); }
            done += n;
        }
    }
    fn ring_zero(&self, from: usize, len: usize, size: usize) {
        let mut done = 0;
        let len = len.min(size);
        while done < len {
            let pos = (from + done) % size;
            let (page, in_page) = (pos / 4096, pos % 4096);
            let n = (4096 - in_page).min(len - done).min(size - pos);
            unsafe { core::ptr::write_bytes(self.page(0, page).add(in_page), 0, n); }
            done += n;
        }
    }
}

impl Back for Hda {
    fn rate(&self, _c: usize) -> u64 { self.rate as u64 }
    fn has(&self, c: usize) -> bool { c == 0 || self.has_capture() }
    fn title(&self) -> (String, &'static str) { (name_of(self), "HDA Generic") }
    fn run(&self, c: usize, on: bool) { Hda::run(self, c, on) }
    fn at(&self, c: usize) -> usize { self.lpib(c) }
    fn ready(&mut self, c: usize, bytes: usize) -> bool { if c == 1 { self.capture_setup(bytes) } else { self.stream_setup(c, bytes); true } }
    fn page(&self, c: usize, page: usize) -> *mut u8 { phys_to_virt(self.rphys(c)[page]) }
    fn dsp(&self) -> Option<&Mutex<Box<dyn Mics + Send>>> { if self.dmic { self.mics.as_ref() } else { None } }
    fn release(&mut self, c: usize) { if c == 1 && self.dmic { if let Some(m) = &self.mics { m.lock().release(); } } }
    fn look(&mut self) { jack_check(self) }
}

// ------------------------------------------------------------------ PCM state (ALSA)

const ST_OPEN: i32 = 0; const ST_SETUP: i32 = 1; const ST_PREPARED: i32 = 2; const ST_RUNNING: i32 = 3; const ST_XRUN: i32 = 4;
const ST_DRAINING: i32 = 5; const ST_PAUSED: i32 = 6;

/// Pointers as in Linux: frame counters modulo `boundary` (a multiple of the
/// buffer size), so they match what alsa-lib computes with.
pub struct Pcm {
    /// 0 playback, 1 capture
    c: usize, card: u8,
    state: i32, owner: usize,
    buffer: u64, period: u64, boundary: u64, avail_min: u64, start_th: u64, stop_th: u64,
    hw: u64, appl: u64, last_lpib: usize, trigger_us: u64, jack_at: u64, mmap: bool,
    /// the open files using the substream (several only with O_APPEND, as dmix opens it)
    users: Vec<usize>,
    trace: [(u8, i16); 24], tn: usize,
}

static HDA: Mutex<Option<Hda>> = Mutex::new(None);
pub const fn pcm_new(card: u8, c: usize) -> Pcm { Pcm { c, card, state: ST_OPEN, owner: 0, buffer: 0, period: 0, boundary: 1, avail_min: 1, start_th: 1, stop_th: 0,
    hw: 0, appl: 0, last_lpib: 0, trigger_us: 0, jack_at: 0, mmap: false, users: Vec::new(), trace: [(0, 0); 24], tn: 0 } }
static PCM: Mutex<Pcm> = Mutex::new(pcm_new(0, 0));
static CAP: Mutex<Pcm> = Mutex::new(pcm_new(0, 1));
/// the substream of a sound device (1 playback, 3 capture)
fn pcm_of(dev: u8) -> &'static Mutex<Pcm> { if dev == 3 { &CAP } else { &PCM } }
static PRESENT: AtomicBool = AtomicBool::new(false);
/// snd.debug=1: every ioctl on the kernel log
static DEBUG: AtomicBool = AtomicBool::new(false);

const FRAME: u64 = 4; // 16-bit stereo

/// frames the application may write (playback) or read (capture)
fn avail(p: &Pcm) -> u64 {
    if p.c == 1 { return (p.hw + p.boundary - p.appl) % p.boundary; }
    let a = (p.hw + p.buffer + p.boundary - p.appl) % p.boundary;
    // more than a buffer behind: an underrun the stop threshold let run on
    if a > p.buffer && p.boundary - a < p.buffer { 0 } else { a }
}
/// More waits unread than the buffer holds: an overrun, or a program that has
/// set its own pointer somewhere.
fn overrun(p: &Pcm) -> bool { p.c == 1 && avail(p) > p.buffer }
/// frames queued for the hardware
fn queued(p: &Pcm) -> u64 { if p.c == 1 { avail(p) } else { p.buffer.saturating_sub(avail(p)) } }

/// Advance the hardware pointer from the DMA position; silence what was played.
pub fn update(h: &dyn Back, p: &mut Pcm) {
    if p.state != ST_RUNNING && p.state != ST_DRAINING { return; }
    if let Some(s) = h.dsp().filter(|_| p.c == 1) {
        let (hw, buffer) = (p.hw, p.buffer);
        let frames = s.lock().pull(&mut |i, v| {
            let at = (((hw + i) % buffer) * FRAME) as usize;
            unsafe { core::ptr::write_volatile(h.page(1, at / 4096).add(at % 4096) as *mut u32, v); }
        });
        p.hw = (p.hw + frames) % p.boundary;
        // (the application prepares the stream again, which restarts the DSP)
        if frames == 0 && s.lock().stalled() { stop(h, p, ST_XRUN); return; }
        if frames > 0 && avail(p) >= p.stop_th.min(p.buffer) && p.stop_th < p.boundary { stop(h, p, ST_XRUN); }
        return;
    }
    let size = (p.buffer * FRAME) as usize;
    let l = h.at(p.c) % size;
    let delta = (l + size - p.last_lpib) % size;
    if delta == 0 { return; }
    if p.c == 1 {
        // captured frames: overrun when more than the stop threshold wait unread
        p.last_lpib = l;
        let frames = delta as u64 / FRAME;
        p.hw = (p.hw + frames) % p.boundary;
        if avail(p) >= p.stop_th.min(p.buffer) && p.stop_th < p.boundary { stop(h, p, ST_XRUN); }
        return;
    }
    let before = queued(p);
    h.ring_zero(p.last_lpib, delta, size);
    p.last_lpib = l;
    let frames = delta as u64 / FRAME;
    let periods = (p.hw % p.period.max(1) + frames) / p.period.max(1);
    p.hw = (p.hw + frames) % p.boundary;
    if p.card == 0 { timer_periods(periods); }
    if frames >= before {
        // everything written has been played
        if p.state == ST_DRAINING { stop(h, p, ST_SETUP); return; }
    }
    let av = (p.hw + p.buffer + p.boundary - p.appl) % p.boundary;
    if p.state == ST_RUNNING && av >= p.stop_th && p.stop_th < p.boundary { stop(h, p, ST_XRUN); }
}

/// Timer tick: keep the pointers moving and the played part silent.
/// After a failure (guard.rs): no sound from the computer's own chip any more, and
/// nobody waits for what was locked.
pub fn free() {
    PRESENT.store(false, Ordering::Release);
    unsafe { HDA.force_unlock(); PCM.force_unlock(); CAP.force_unlock(); REPORT.force_unlock(); }
    super::uaudio::let_go();
    super::cards::let_go();
}

/// After the failure of a program (guard.rs).
pub fn let_go() {
    use crate::guard::unlock;
    unlock(&HDA); unlock(&PCM); unlock(&CAP); unlock(&TIMERS);
    for c in &CTLS { unlock(c); }
}

pub fn tick() {
    super::uaudio::tick();
    super::cards::tick();
    if !PRESENT.load(Ordering::Relaxed) { return; }
    let Some(h) = HDA.try_lock() else { return };
    let Some(h) = h.as_ref() else { return };
    if let Some(mut p) = PCM.try_lock() { update(h, &mut p); }
    if let Some(mut p) = CAP.try_lock() { update(h, &mut p); }
}

impl Pcm {
    pub fn in_use(&self) -> bool { self.state != ST_OPEN }
    /// For /proc/driver/sound
    pub fn says(&self) -> String { format!("state {} hw {} appl {} buffer {} period {}", self.state, self.hw, self.appl, self.buffer, self.period) }
    pub fn used_by(&self, key: usize) -> bool { self.users.contains(&key) }
}
/// Before the computer sleeps: as after an underrun, which programs know how to go on from.
pub fn halt(h: &dyn Back, p: &mut Pcm) { if p.state == ST_RUNNING { stop(h, p, ST_XRUN); } else if p.state == ST_PREPARED { p.state = ST_XRUN; } }

/// The device is gone.
pub fn unplugged(p: &mut Pcm) { p.state = ST_XRUN; p.users.clear(); }

fn start(h: &dyn Back, p: &mut Pcm) {
    // (from the beginning; what the hardware says before it runs may be where the last
    // stream has ended)
    p.last_lpib = 0;
    p.trigger_us = crate::time::now_us();
    h.run(p.c, true);
    p.state = ST_RUNNING;
}

fn stop(h: &dyn Back, p: &mut Pcm, state: i32) {
    h.run(p.c, false);
    p.state = state;
    if p.c == 0 && p.card == 0 { timer_pcm_stop(); }
}

// ------------------------------------------------------------------ hw_params refinement

#[derive(Clone, Copy, PartialEq)]
struct Iv { min: u64, max: u64 }

const P_SAMPLE_BITS: usize = 8; const P_FRAME_BITS: usize = 9; const P_CHANNELS: usize = 10; const P_RATE: usize = 11;
const P_PERIOD_TIME: usize = 12; const P_PERIOD_SIZE: usize = 13; const P_PERIOD_BYTES: usize = 14; const P_PERIODS: usize = 15;
const P_BUFFER_TIME: usize = 16; const P_BUFFER_SIZE: usize = 17; const P_BUFFER_BYTES: usize = 18; const P_TICK_TIME: usize = 19;

fn iv_off(i: usize) -> usize { 260 + 12 * (i - 8) }

fn get_iv(b: &[u8], i: usize) -> (Iv, u32) {
    let o = iv_off(i);
    let r = |k: usize| u32::from_le_bytes([b[o + k], b[o + k + 1], b[o + k + 2], b[o + k + 3]]);
    let (mut min, mut max, fl) = (r(0) as u64, r(4) as u64, r(8));
    // open bounds of integer parameters, made closed (times are real numbers:
    // (21333, 21334) is a non-empty interval of microseconds)
    let time = matches!(i, P_PERIOD_TIME | P_BUFFER_TIME | P_TICK_TIME);
    if fl & 1 != 0 && !time { min += 1; }
    if fl & 2 != 0 && max > 0 && !time { max -= 1; }
    (Iv { min, max }, fl)
}

fn put_iv(b: &mut [u8], i: usize, v: Iv, integer: bool) {
    let o = iv_off(i);
    b[o..o + 4].copy_from_slice(&(v.min.min(u32::MAX as u64) as u32).to_le_bytes());
    b[o + 4..o + 8].copy_from_slice(&(v.max.min(u32::MAX as u64) as u32).to_le_bytes());
    let fl: u32 = if integer { 4 } else { 0 } | if v.min > v.max { 8 } else { 0 };
    b[o + 8..o + 12].copy_from_slice(&fl.to_le_bytes());
}

/// a time interval (µs) for `frames`: (21333, 21334) for 1024 frames at 48 kHz
fn put_time(b: &mut [u8], i: usize, t: Iv, frames: Iv, rate: u64) {
    let (lo, lo_open) = (frames.min * 1_000_000 / rate, frames.min * 1_000_000 % rate != 0);
    let (hi, hi_open) = ((frames.max.saturating_mul(1_000_000)).div_ceil(rate), frames.max.saturating_mul(1_000_000) % rate != 0);
    let (min, omin) = if t.min <= lo { (lo, lo_open) } else { (t.min, false) };
    let (max, omax) = if t.max >= hi { (hi, hi_open) } else { (t.max, false) };
    let o = iv_off(i);
    b[o..o + 4].copy_from_slice(&(min.min(u32::MAX as u64) as u32).to_le_bytes());
    b[o + 4..o + 8].copy_from_slice(&(max.min(u32::MAX as u64) as u32).to_le_bytes());
    let empty = min > max || (min == max && (omin || omax));
    let fl: u32 = omin as u32 | (omax as u32) << 1 | if empty { 8 } else { 0 };
    b[o + 8..o + 12].copy_from_slice(&fl.to_le_bytes());
}

fn isect(a: Iv, b: Iv) -> Iv { Iv { min: a.min.max(b.min), max: a.max.min(b.max) } }
fn mul(a: Iv, b: Iv) -> Iv { Iv { min: a.min.saturating_mul(b.min), max: a.max.saturating_mul(b.max) } }
/// x = a / b for whole numbers with a = x * b exactly (periods, frames, bytes)
fn idiv(a: Iv, b: Iv) -> Iv { Iv { min: if b.max == 0 || b.max >= u64::MAX >> 1 { 0 } else { a.min.div_ceil(b.max) }, max: if b.min == 0 { u64::MAX >> 1 } else { a.max / b.min } } }
#[allow(dead_code)]
fn div(a: Iv, b: Iv) -> Iv { Iv { min: if b.max == 0 { 0 } else { a.min / b.max }, max: if b.min == 0 { u64::MAX >> 1 } else { a.max.div_ceil(b.min) } } }
/// frames -> microseconds at `rate`, and back
fn f2t(a: Iv, rate: u64) -> Iv { Iv { min: a.min * 1_000_000 / rate, max: (a.max.saturating_mul(1_000_000)).div_ceil(rate) } }
fn t2f(a: Iv, rate: u64) -> Iv { Iv { min: a.min * rate / 1_000_000, max: (a.max.saturating_mul(rate)).div_ceil(1_000_000) } }
/// the multiples of `s` inside
fn step(a: Iv, s: u64) -> Iv { Iv { min: a.min.div_ceil(s) * s, max: a.max / s * s } }

const ACCESS_MMAP_INTERLEAVED: u32 = 1 << 0;
const ACCESS_RW_INTERLEAVED: u32 = 1 << 3;

/// Refine a struct snd_pcm_hw_params in place against what the hardware can do.
fn refine(b: &mut [u8], rate: u64) -> i64 {
    if b.len() < 544 { return -22; }
    // masks: access (interleaved, mmap or read/write), format (S16_LE), subformat (standard)
    for (k, allowed) in [(0usize, ACCESS_MMAP_INTERLEAVED | ACCESS_RW_INTERLEAVED), (1, 1 << 2), (2, 1)] {
        let o = 4 + 32 * k;
        let m = u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
        let rest_zero = b[o + 4..o + 32].iter().all(|x| *x == 0);
        let all = m == u32::MAX || (m == 0 && rest_zero);
        let nm = if all { allowed } else { m & allowed };
        if nm == 0 { return -22; }
        b[o..o + 4].copy_from_slice(&nm.to_le_bytes());
        for x in &mut b[o + 4..o + 32] { *x = 0; }
    }
    let max_frames = (RING as u64) / FRAME;
    let mut v = [Iv { min: 0, max: u64::MAX >> 1 }; 20];
    for i in 8..20 { v[i] = get_iv(b, i).0; }
    let fix = |x: u64| Iv { min: x, max: x };
    v[P_SAMPLE_BITS] = isect(v[P_SAMPLE_BITS], fix(16));
    v[P_FRAME_BITS] = isect(v[P_FRAME_BITS], fix(32));
    v[P_CHANNELS] = isect(v[P_CHANNELS], fix(2));
    v[P_RATE] = isect(v[P_RATE], fix(rate));
    v[P_PERIOD_SIZE] = isect(v[P_PERIOD_SIZE], Iv { min: 32, max: max_frames / 2 });
    v[P_PERIODS] = isect(v[P_PERIODS], Iv { min: 2, max: 1024 });
    v[P_BUFFER_SIZE] = isect(v[P_BUFFER_SIZE], Iv { min: 64, max: max_frames });
    v[P_TICK_TIME] = Iv { min: 0, max: 0 };
    for _ in 0..16 {
        let old = v;
        // DMA buffers and periods in multiples of 128 bytes (32 frames), as Linux's HDA driver
        v[P_PERIOD_SIZE] = step(v[P_PERIOD_SIZE], 32);
        v[P_BUFFER_SIZE] = step(v[P_BUFFER_SIZE], 32);
        v[P_PERIOD_SIZE] = isect(v[P_PERIOD_SIZE], idiv(v[P_PERIOD_BYTES], fix(FRAME)));
        v[P_PERIOD_BYTES] = isect(v[P_PERIOD_BYTES], mul(v[P_PERIOD_SIZE], fix(FRAME)));
        v[P_BUFFER_SIZE] = isect(v[P_BUFFER_SIZE], idiv(v[P_BUFFER_BYTES], fix(FRAME)));
        v[P_BUFFER_BYTES] = isect(v[P_BUFFER_BYTES], mul(v[P_BUFFER_SIZE], fix(FRAME)));
        v[P_PERIOD_SIZE] = isect(v[P_PERIOD_SIZE], t2f(v[P_PERIOD_TIME], rate));
        v[P_PERIOD_TIME] = isect(v[P_PERIOD_TIME], f2t(v[P_PERIOD_SIZE], rate));
        v[P_BUFFER_SIZE] = isect(v[P_BUFFER_SIZE], t2f(v[P_BUFFER_TIME], rate));
        v[P_BUFFER_TIME] = isect(v[P_BUFFER_TIME], f2t(v[P_BUFFER_SIZE], rate));
        v[P_BUFFER_SIZE] = isect(v[P_BUFFER_SIZE], mul(v[P_PERIOD_SIZE], v[P_PERIODS]));
        v[P_PERIOD_SIZE] = isect(v[P_PERIOD_SIZE], idiv(v[P_BUFFER_SIZE], v[P_PERIODS]));
        v[P_PERIODS] = isect(v[P_PERIODS], idiv(v[P_BUFFER_SIZE], v[P_PERIOD_SIZE]));
        // a fixed buffer and period must divide evenly
        if v[P_BUFFER_SIZE].min == v[P_BUFFER_SIZE].max && v[P_PERIOD_SIZE].min == v[P_PERIOD_SIZE].max && v[P_PERIOD_SIZE].min > 0
            && v[P_BUFFER_SIZE].min % v[P_PERIOD_SIZE].min != 0 { return -22; }
        if v == old { break; }
    }
    for i in 8..20 {
        if v[i].min > v[i].max { return -22; }
        match i {
            // times are real numbers: open bounds where frames do not give whole microseconds
            P_PERIOD_TIME => put_time(b, i, v[i], v[P_PERIOD_SIZE], rate),
            P_BUFFER_TIME => put_time(b, i, v[i], v[P_BUFFER_SIZE], rate),
            _ => put_iv(b, i, v[i], i != P_TICK_TIME),
        }
    }
    // rmask, cmask, info, msbits, rate_num/den, fifo_size
    b[512..516].copy_from_slice(&0u32.to_le_bytes());
    b[516..520].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
    // MMAP, MMAP_VALID, INTERLEAVED, BLOCK_TRANSFER, PAUSE
    let info: u32 = 0x1 | 0x2 | 0x100 | 0x10000 | 0x80000;
    b[520..524].copy_from_slice(&info.to_le_bytes());
    b[524..528].copy_from_slice(&16u32.to_le_bytes());
    b[528..532].copy_from_slice(&(rate as u32).to_le_bytes());
    b[532..536].copy_from_slice(&1u32.to_le_bytes());
    b[536..544].copy_from_slice(&0u64.to_le_bytes());
    0
}

/// HW_PARAMS: refine, then pick one value for every parameter (as the kernel's
/// snd_pcm_hw_params_choose: the smallest, buffer sizes the largest).
fn choose(b: &mut [u8], rate: u64) -> i64 {
    let r = refine(b, rate);
    if r < 0 { return r; }
    // access: read/write when allowed (the first set bit otherwise)
    let m = u32::from_le_bytes([b[4], b[5], b[6], b[7]]);
    let a = if m & ACCESS_RW_INTERLEAVED != 0 && m & ACCESS_MMAP_INTERLEAVED == 0 { ACCESS_RW_INTERLEAVED }
        else if m & ACCESS_MMAP_INTERLEAVED != 0 { ACCESS_MMAP_INTERLEAVED } else { ACCESS_RW_INTERLEAVED };
    b[4..8].copy_from_slice(&a.to_le_bytes());
    for (i, last) in [(P_CHANNELS, false), (P_RATE, false), (P_PERIOD_SIZE, false), (P_PERIODS, false), (P_BUFFER_SIZE, true)] {
        let (v, _) = get_iv(b, i);
        let x = if last { v.max } else { v.min };
        put_iv(b, i, Iv { min: x, max: x }, true);
        let r = refine(b, rate);
        if r < 0 { return r; }
    }
    let (ps, _) = get_iv(b, P_PERIOD_SIZE);
    let (bs, _) = get_iv(b, P_BUFFER_SIZE);
    if ps.min == 0 || bs.min < ps.min * 2 || ps.min != ps.max || bs.min != bs.max { return -22; }
    0
}

// ------------------------------------------------------------------ ioctls

fn rd_u64(b: &[u8], o: usize) -> u64 { if o + 8 <= b.len() { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) } else { 0 } }
fn rd_u32(b: &[u8], o: usize) -> u32 { if o + 4 <= b.len() { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) } else { 0 } }
fn wr_u64(b: &mut [u8], o: usize, v: u64) { if o + 8 <= b.len() { b[o..o + 8].copy_from_slice(&v.to_le_bytes()); } }
pub fn wr_u32(b: &mut [u8], o: usize, v: u32) { if o + 4 <= b.len() { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); } }
pub fn wr_str(b: &mut [u8], o: usize, n: usize, s: &str) { for (i, c) in s.bytes().take(n - 1).enumerate() { if o + i < b.len() { b[o + i] = c; } } }

fn timespec(b: &mut [u8], o: usize, us: u64) { wr_u64(b, o, us / 1_000_000); wr_u64(b, o + 8, (us % 1_000_000) * 1000); }

pub fn pcm_info(b: &mut [u8], card: u8, stream: u32, id: &str, name: &str) {
    for x in b.iter_mut() { *x = 0; }
    wr_u32(b, 0, 0); wr_u32(b, 4, 0); wr_u32(b, 8, stream); wr_u32(b, 12, number(card) as u32);
    wr_str(b, 16, 64, id);
    wr_str(b, 80, 80, name);
    wr_str(b, 160, 32, "subdevice #0");
    wr_u32(b, 200, 1); wr_u32(b, 204, 1);
}

fn name_of(h: &Hda) -> String {
    format!("HDA {}", if h.pci.vendor == 0x8086 { "Intel PCH" } else if h.pci.vendor == 0x1022 { "ATI/AMD" } else { "Generic" })
}

/// (never with HDA locked)
fn has_capture() -> bool { HDA.lock().as_ref().map_or(false, |h| h.has_capture()) }

/// (never with HDA locked)
fn card_name() -> String { HDA.lock().as_ref().map_or(String::from("HDA"), name_of) }

/// The number of a USB card for the outside: without a built-in one the first
/// of them is card 0, which programs use when nobody says otherwise.
pub fn number(card: u8) -> u8 { if PRESENT.load(Ordering::Relaxed) { card } else { card.saturating_sub(1) } }
pub fn minor(dev: u8) -> u32 {
    if dev == 2 { return 33; }
    number(dev >> 4) as u32 * 32 + match dev & 15 { 0 => 0, 1 => 16, _ => 24 }
}

pub enum Ioctl { Done(i64), Block(u64) }

/// Sound on its way between a program's memory and the ring. The memory is
/// touched while nothing is locked, for that may wait for a disk: a write that
/// finds room asks for so many bytes with `want` and is called again with them.
#[derive(Default)]
pub struct Data { bytes: Vec<u8>, want: usize }

/// The size of the structure that a request works with, as far as it is used
/// here; a program that says less gets no answer. (PAUSE has no structure.)
fn least(magic: u64, nr: u32) -> usize {
    match (magic, nr) {
        (0x55, 0x01) => 376, (0x55, 0x10) => 24, (0x55, 0x11 | 0x17 | 0x18) => 272, (0x55, 0x12 | 0x13) => 1224,
        (0x55, 0x14 | 0x15 | 0x19) => 64, (0x55, 0x1a..=0x1c) => 8, (0x55, 0x31) => 288, (0x55, 0x00 | 0x16 | 0x30) => 4,
        (0x41, 0x00) => 4, (0x41, 0x01) => 288, (0x41, 0x10 | 0x11) => 544, (0x41, 0x13) => 72, (0x41, 0x20 | 0x24) => 80, (0x41, 0x21 | 0x46 | 0x49) => 8,
        (0x41, 0x23) => 88, (0x41, 0x32 | 0x50 | 0x51) => 24,
        (0x54, 0x00 | 0x02 | 0xa4) => 4, (0x54, 0x01 | 0x10) => 20, (0x54, 0x11) => 168, (0x54, 0x12) => 20, (0x54, 0x14) => 32,
        _ => 0,
    }
}

/// /dev/snd/controlC0
fn control(key: usize, nr: u32, b: &mut [u8], arg: u64) -> i64 {
    if let Some(r) = control_elems(0, key, nr, b, arg) { return r; }
    match nr {
        0x00 => { wr_u32(b, 0, 0x0002_0008); 0 } // PVERSION
        0x01 => { // CARD_INFO
            for x in b.iter_mut() { *x = 0; }
            let name = card_name();
            let (vendor, codec) = { let g = HDA.lock(); g.as_ref().map(|h| (h.pci, h.vendor)).map_or((None, 0), |(p, v)| (Some(p), v)) };
            wr_str(b, 8, 16, "PCH");
            wr_str(b, 24, 16, "HDA-Intel");
            wr_str(b, 40, 32, &name);
            wr_str(b, 72, 80, &format!("{} at {:02x}:{:02x}.{}", name, vendor.map_or(0, |p| p.bus), vendor.map_or(0, |p| p.dev), vendor.map_or(0, |p| p.func)));
            wr_str(b, 168, 80, &format!("Codec {:04x}:{:04x}", codec >> 16, codec & 0xFFFF));
            wr_str(b, 248, 128, &format!("HDA:{:08x}", codec));
            0
        }
        0x30 => { // PCM_NEXT_DEVICE
            let cur = rd_u32(b, 0) as i32;
            wr_u32(b, 0, if cur < 0 { 0 } else { u32::MAX });
            0
        }
        0x31 => { // PCM_INFO: device 0, playback and (when the codec has a path) capture
            let stream = rd_u32(b, 8);
            let dev = rd_u32(b, 0);
            if dev != 0 || stream > 1 || (stream == 1 && !has_capture()) { return -2; }
            let name = card_name();
            pcm_info(b, 0, stream, "HDA Generic", &format!("{} Analog", name));
            0
        }
        0x32 => 0, // PCM_PREFER_SUBDEVICE
        0xd0 | 0xd1 => 0, // POWER, POWER_STATE
        0x40..=0x42 => -2, // rawmidi
        _ => -25,
    }
}

/// /dev/snd/pcmC0D0p. `key` identifies the open file, `nonblock` its O_NONBLOCK.
fn pcm(dev: u8, key: usize, nr: u32, b: &mut [u8], data: &mut Data, nonblock: bool, append: bool) -> Ioctl {
    let mut hg = HDA.lock();
    let Some(h) = hg.as_mut() else { return Ioctl::Done(-19) };
    crate::guard::test("snd-request");
    pcm_on(h, &mut pcm_of(dev).lock(), key, nr, b, data, nonblock, append)
}

pub fn pcm_on(h: &mut dyn Back, p: &mut Pcm, key: usize, nr: u32, b: &mut [u8], data: &mut Data, nonblock: bool, append: bool) -> Ioctl {
    use Ioctl::Done;
    let c = p.c;
    if !h.has(c) { return Done(-19); }
    update(h, p);
    let now = crate::arch::pit::uptime_us();
    if now > p.jack_at { p.jack_at = now + 300_000; h.look(); }
    let rate = h.rate(c);
    // one user at a time, or any number that all opened with O_APPEND
    if !matches!(nr, 0x00..=0x04 | 0x10) && !p.users.contains(&key) {
        // (as Linux: an O_APPEND open joins the substream already in use)
        if !p.users.is_empty() && !append { return Done(-16); }
        p.users.push(key);
    }
    let configured = p.state != ST_OPEN && p.buffer > 0;
    match nr {
        0x00 => { wr_u32(b, 0, 0x0002_0010); Done(0) } // PVERSION
        0x01 => { let (name, id) = h.title(); pcm_info(b, p.card, c as u32, id, &if p.card == 0 { format!("{} Analog", name) } else { name }); Done(0) }
        0x02 | 0x03 | 0x04 => Done(0), // TSTAMP, TTSTAMP, USER_PVERSION
        0x10 => Done(refine(b, rate)),
        0x11 => { // HW_PARAMS
            let r = choose(b, rate);
            if r < 0 { return Done(r); }
            if p.state == ST_RUNNING || p.state == ST_PAUSED || p.state == ST_DRAINING { stop(h, p, ST_SETUP); }
            p.period = get_iv(b, P_PERIOD_SIZE).0.min;
            p.buffer = get_iv(b, P_BUFFER_SIZE).0.min;
            p.mmap = rd_u32(b, 4) & ACCESS_MMAP_INTERLEAVED != 0;
            p.boundary = { let mut x = p.buffer; while x * 2 <= (i64::MAX as u64) / 2 - p.buffer { x *= 2; } x };
            p.avail_min = p.period; p.start_th = 1; p.stop_th = p.buffer;
            p.hw = 0; p.appl = 0;
            p.owner = key;
            p.state = ST_SETUP;
            Done(0)
        }
        0x12 => { // HW_FREE
            if p.users.len() > 1 { return Done(0); }
            if p.state == ST_RUNNING || p.state == ST_DRAINING || p.state == ST_PAUSED { stop(h, p, ST_OPEN); }
            p.state = ST_OPEN;
            p.owner = 0;
            h.release(c);
            Done(0)
        }
        0x13 => { // SW_PARAMS
            if !configured { return Done(-77); }
            let bnd = rd_u64(b, 64);
            // (pointers are added up, so it has to stay far below what fits)
            if bnd > i64::MAX as u64 / 2 { return Done(-22); }
            p.avail_min = rd_u64(b, 16).max(1);
            p.start_th = rd_u64(b, 32);
            p.stop_th = rd_u64(b, 40);
            if bnd >= p.buffer && bnd % p.buffer == 0 {
                p.hw %= bnd; p.appl %= bnd; p.boundary = bnd;
            } else { wr_u64(b, 64, p.boundary); }
            Done(0)
        }
        0x20 | 0x24 => { // STATUS, STATUS_EXT
            let n = b.len();
            for x in &mut b[..n.min(152)] { *x = 0; }
            wr_u32(b, 0, p.state as u32);
            timespec(b, 8, p.trigger_us);
            timespec(b, 24, crate::time::now_us());
            wr_u64(b, 40, p.appl); wr_u64(b, 48, p.hw);
            wr_u64(b, 56, queued(p) + if p.state == ST_RUNNING || p.state == ST_DRAINING { h.lag(c) } else { 0 });
            wr_u64(b, 64, avail(p)); wr_u64(b, 72, avail(p));
            Done(0)
        }
        0x21 => { // DELAY
            if p.state == ST_XRUN { return Done(-32); }
            wr_u64(b, 0, queued(p) + if p.state == ST_RUNNING || p.state == ST_DRAINING { h.lag(c) } else { 0 });
            Done(0)
        }
        0x22 => Done(if p.state == ST_XRUN { -32 } else { 0 }), // HWSYNC
        0x23 => { // SYNC_PTR { flags, status @8 (state, hw_ptr @16, tstamp @24), control @72 (appl_ptr, avail_min @80) }
            let flags = rd_u32(b, 0);
            if flags & 2 == 0 && configured {
                // the application moved appl_ptr itself (mmap)
                let a = rd_u64(b, 72) % p.boundary;
                p.appl = a;
                if p.state == ST_RUNNING || p.state == ST_DRAINING {
                    let av = (p.hw + p.buffer + p.boundary - p.appl) % p.boundary;
                    if av >= p.stop_th && p.stop_th < p.boundary { stop(h, p, ST_XRUN); }
                }
                if overrun(p) && p.stop_th < p.boundary && matches!(p.state, ST_PREPARED | ST_RUNNING | ST_PAUSED) { stop(h, p, ST_XRUN); }
            }
            if flags & 4 == 0 { let am = rd_u64(b, 80); if am > 0 { p.avail_min = am; } }
            wr_u32(b, 8, p.state as u32);
            wr_u64(b, 16, p.hw);
            timespec(b, 24, crate::time::now_us());
            wr_u64(b, 72, p.appl);
            wr_u64(b, 80, p.avail_min);
            Done(0)
        }
        0x32 => { // CHANNEL_INFO { channel, pad, offset(u64), first(u32 bits), step(u32 bits) }
            let ch = rd_u32(b, 0) as u64;
            wr_u64(b, 8, 0); wr_u32(b, 16, (ch * 16) as u32); wr_u32(b, 20, 32);
            Done(0)
        }
        0x40 => { // PREPARE
            if !configured { return Done(-77); }
            if p.state == ST_RUNNING || p.state == ST_DRAINING || p.state == ST_PAUSED { h.run(c, false); }
            if !h.ready(c, (p.buffer * FRAME) as usize) { p.state = ST_SETUP; return Done(-5); }
            if c == 0 { h.ring_zero(0, (p.buffer * FRAME) as usize, RING); }
            p.hw = 0; p.appl = 0; p.last_lpib = 0;
            p.state = ST_PREPARED;
            Done(0)
        }
        0x41 => { p.appl = p.hw; Done(0) } // RESET
        0x42 => { // START
            if p.state != ST_PREPARED { return Done(-77); }
            // with nothing queued only a stream that never stops may start (dmix, PipeWire)
            if c == 0 && queued(p) == 0 && p.stop_th < p.boundary { return Done(-32); }
            start(h, p);
            Done(0)
        }
        0x43 => { // DROP
            if p.state != ST_OPEN { stop(h, p, ST_SETUP); }
            Done(0)
        }
        0x44 => { // DRAIN
            if c == 1 { if p.state != ST_OPEN { stop(h, p, ST_SETUP); } return Done(0); }
            match p.state {
                ST_PREPARED if queued(p) > 0 => { start(h, p); p.state = ST_DRAINING; }
                ST_PREPARED | ST_SETUP | ST_XRUN => { p.state = ST_SETUP; return Done(0); }
                ST_RUNNING => { p.state = ST_DRAINING; }
                ST_PAUSED => { p.last_lpib = h.at(c) % (p.buffer * FRAME) as usize; h.run(c, true); p.state = ST_DRAINING; }
                ST_DRAINING => {}
                _ => return Done(-77),
            }
            if nonblock { return Done(-11); }
            Ioctl::Block(crate::proc::soon(10))
        }
        0x45 => { // PAUSE
            let push = rd_u32(b, 0) != 0;
            match (push, p.state) {
                (true, ST_RUNNING) => { if c == 0 || h.dsp().is_none() { h.run(c, false); } p.state = ST_PAUSED; }
                (false, ST_PAUSED) if c == 1 && h.dsp().is_some() => {
                    // (the digital microphones never stopped: drop what they heard)
                    if let Some(s) = h.dsp() { s.lock().skip(); }
                    p.state = ST_RUNNING;
                }
                (false, ST_PAUSED) => { p.last_lpib = h.at(c) % (p.buffer * FRAME) as usize; h.run(c, true); p.state = ST_RUNNING; }
                _ => return Done(-77),
            }
            Done(0)
        }
        0x46 => { // REWIND
            let n = rd_u64(b, 0).min(queued(p));
            p.appl = (p.appl + p.boundary - n) % p.boundary;
            wr_u64(b, 0, n);
            Done(0)
        }
        0x49 => { // FORWARD
            let n = rd_u64(b, 0).min(avail(p));
            p.appl = (p.appl + n) % p.boundary;
            wr_u64(b, 0, n);
            Done(0)
        }
        0x47 => Done(-38), // RESUME: not supported (as many drivers)
        0x48 => { if p.state == ST_RUNNING { stop(h, p, ST_XRUN); } Done(0) } // XRUN
        0x51 if c == 1 => { // READI_FRAMES { result, buf, frames }
            match p.state {
                ST_XRUN => return Done(-32),
                ST_PREPARED => {
                    // as Linux: a read on a prepared capture stream starts it
                    start(h, p);
                }
                ST_RUNNING | ST_PAUSED => {}
                _ => return Done(-77),
            }
            if overrun(p) && p.stop_th < p.boundary { stop(h, p, ST_XRUN); return Done(-32); }
            let frames = rd_u64(b, 16);
            let n = frames.min(avail(p)).min(p.buffer);
            if n == 0 {
                if frames == 0 { wr_u64(b, 0, 0); return Done(0); }
                if nonblock { return Done(-11); }
                return Ioctl::Block(crate::proc::soon(5));
            }
            data.bytes = alloc::vec![0u8; (n * FRAME) as usize];
            let size = (p.buffer * FRAME) as usize;
            h.ring_read(((p.appl % p.buffer) * FRAME) as usize, size, &mut data.bytes);
            p.appl = (p.appl + n) % p.boundary;
            wr_u64(b, 0, n);
            Done(0)
        }
        0x50 if c == 0 => { // WRITEI_FRAMES { result, buf, frames }
            match p.state {
                ST_XRUN => return Done(-32),
                ST_PREPARED | ST_RUNNING | ST_PAUSED => {}
                _ => return Done(-77),
            }
            let frames = rd_u64(b, 16);
            let n = frames.min(avail(p)).min(p.buffer);
            if n == 0 {
                if frames == 0 { wr_u64(b, 0, 0); return Done(0); }
                if nonblock { return Done(-11); }
                return Ioctl::Block(0);
            }
            if data.bytes.is_empty() { data.want = (n * FRAME) as usize; return Done(0); }
            // (another thread may have written in the meantime)
            let n = n.min(data.bytes.len() as u64 / FRAME);
            let size = (p.buffer * FRAME) as usize;
            h.ring_write(((p.appl % p.buffer) * FRAME) as usize, size, &data.bytes[..(n * FRAME) as usize]);
            p.appl = (p.appl + n) % p.boundary;
            wr_u64(b, 0, n);
            if p.state == ST_PREPARED && queued(p) >= p.start_th.max(1).min(p.buffer) { start(h, p); }
            Done(0)
        }
        0x60 | 0x61 => Done(-22), // LINK, UNLINK
        _ => Done(-25),
    }
}

/// ioctl on a sound device: 0 control, 1 playback PCM, 2 timer
pub fn ioctl(dev: u8, key: usize, req: u64, arg: u64, nonblock: bool, append: bool) -> Ioctl {
    let card = dev >> 4;
    if card == 0 && dev != 2 && !PRESENT.load(Ordering::Relaxed) { return Ioctl::Done(-19); }
    let magic = (req >> 8) & 0xFF;
    let nr = (req & 0xFF) as u32;
    let size = ((req >> 16) & 0x3FFF) as usize;
    // (PAUSE is declared with a pointer but takes its argument by value)
    if size < least(magic, nr) { return Ioctl::Done(-22); }
    let mut b = if magic == 0x41 && nr == 0x45 { (arg as u32).to_le_bytes().to_vec() } else if size > 0 { match crate::syscall::uslice(arg, size) { Ok(s) => s.to_vec(), Err(e) => return Ioctl::Done(e) } } else { Vec::new() };
    if DEBUG.load(Ordering::Relaxed) { crate::klog!("sound: ioctl dev {} {:#x} size {}", dev, req, size); }
    let mut data = Data::default();
    let r = loop {
        let r = match (dev, magic) {
            (16.., 0x55) if dev & 15 == 0 && super::cards::is(card) => Ioctl::Done(super::cards::control(card, key, nr, &mut b, arg)),
            (16.., 0x41) if dev & 15 != 0 && super::cards::is(card) => super::cards::pcm(card, dev & 15, key, nr, &mut b, &mut data, nonblock, append),
            (16.., 0x55) if dev & 15 == 0 => Ioctl::Done(super::uaudio::control(card, key, nr, &mut b, arg)),
            (16.., 0x41) if dev & 15 != 0 => super::uaudio::pcm(card, dev & 15, key, nr, &mut b, &mut data, nonblock, append),
            (0, 0x55) => Ioctl::Done(control(key, nr, &mut b, arg)),
            (1 | 3, 0x41) => pcm(dev, key, nr, &mut b, &mut data, nonblock, append),
            (2, 0x54) => Ioctl::Done(timer_ioctl(key, nr, &mut b)),
            _ => Ioctl::Done(-25),
        };
        if data.want == 0 { break r; }
        data = match crate::syscall::uslice(rd_u64(&b, 8), data.want) { Ok(s) => Data { bytes: s.to_vec(), want: 0 }, Err(e) => return Ioctl::Done(e) };
    };
    if magic == 0x41 && nr == 0x51 && !data.bytes.is_empty() { if let Err(e) = crate::syscall::put_bytes(rd_u64(&b, 8), &data.bytes) { return Ioctl::Done(e); } }
    if DEBUG.load(Ordering::Relaxed) { crate::klog!("sound: -> {}", match r { Ioctl::Done(v) => v, Ioctl::Block(_) => 1000 }); }
    if dev == 1 || dev == 3 {
        // the last ioctls, for /proc/driver/sound (blocked ones as 1000)
        let mut p = pcm_of(dev).lock();
        let v = match r { Ioctl::Done(v) => v as i16, Ioctl::Block(_) => 1000 };
        let i = p.tn % 24;
        if !(p.tn > 0 && p.trace[(p.tn - 1) % 24] == (nr as u8, v) && v == 1000) { p.trace[i] = (nr as u8, v); p.tn += 1; }
    }
    if let Ioctl::Done(v) = r {
        // like Linux, results go back also through some _IOW structs (xferi.result, frame counts)
        let back = req & (2 << 30) != 0 || (matches!(dev & 15, 1 | 3) && matches!(nr, 0x46 | 0x49 | 0x50 | 0x51 | 0x52 | 0x53));
        if v >= 0 && size > 0 && back {
            if let Err(e) = crate::syscall::put_bytes(arg, &b) { return Ioctl::Done(e); }
        }
    }
    r
}

pub fn poll(dev: u8, key: usize) -> u16 {
    if dev & 15 == 0 { return control_poll(dev >> 4, key); }
    if dev == 2 { return timer_poll(key); }
    if dev >= 16 { return super::cards::poll(dev >> 4, dev & 15).unwrap_or_else(|| super::uaudio::poll(dev >> 4, dev & 15)); }
    let (Some(h), Some(mut p)) = (HDA.try_lock(), pcm_of(dev).try_lock()) else { return 0 };
    if let Some(h) = h.as_ref() { update(h, &mut p); }
    ready(&p)
}

pub fn ready(p: &Pcm) -> u16 {
    const POLLIN: u16 = 1; const POLLOUT: u16 = 4; const POLLERR: u16 = 8;
    let ready = if p.c == 1 { POLLIN } else { POLLOUT };
    match p.state {
        ST_XRUN | ST_OPEN | ST_SETUP => ready | POLLERR,
        ST_DRAINING => 0,
        // a prepared capture stream is started by the first read
        ST_PREPARED if p.c == 1 => 0,
        _ => if avail(p) >= p.avail_min { ready } else { 0 },
    }
}

pub fn close(dev: u8, key: usize) {
    if dev == 2 { TIMERS.lock().remove(&key); return; }
    if dev & 15 == 0 { ctls(dev >> 4).lock().subs.remove(&key); return; }
    if dev >= 16 { if !super::cards::close(dev >> 4, dev & 15, key) { super::uaudio::close(dev >> 4, dev & 15, key); } return; }
    if dev != 1 && dev != 3 { return; }
    let mut hg = HDA.lock();
    let mut p = pcm_of(dev).lock();
    if left(&mut p, key) {
        if let Some(h) = hg.as_mut() { h.run(p.c, false); Back::release(h, p.c); }
        let play = p.c == 0;
        drop(p);
        if play { timer_pcm_stop(); }
    }
}

/// One user less; true: that was the last, the hardware can stop.
pub fn left(p: &mut Pcm, key: usize) -> bool {
    p.users.retain(|k| *k != key);
    if !p.users.is_empty() || p.state == ST_OPEN { return false; }
    p.state = ST_OPEN;
    p.owner = 0;
    true
}

/// mmap of the PCM: the DMA buffer (offset 0). The status and control pages
/// (0x80000000, 0x81000000) are not offered: alsa-lib then uses SYNC_PTR.
/// Only for a file that uses the stream: the ring holds what others play and record.
pub fn mmap_obj(dev: u8, key: usize, off: u64) -> Option<alloc::sync::Arc<ShmObj>> {
    if dev >= 16 { return if off != 0 { None } else if super::cards::is(dev >> 4) { super::cards::ring(dev >> 4, dev & 15, key) } else { super::uaudio::ring(dev >> 4, dev & 15, key) }; }
    if (dev != 1 && dev != 3) || off != 0 || !pcm_of(dev).lock().used_by(key) { return None; }
    HDA.lock().as_ref().map(|h| if dev == 3 { h.cring.clone() } else { h.ring.clone() })
}



// ------------------------------------------------------------------ control elements
//
// The codec's amplifiers are fixed at 0 dB; volume comes from user-space
// controls: alsa-lib's softvol ("Master", "PCM") adds them with ELEM_ADD and
// alsamixer/amixer drive them. Elements live until removed or reboot.

struct Elem { id: [u8; 64], typ: i32, access: u32, count: u32, min: i64, max: i64, step: i64, items: Vec<u8>, nitems: u32,
    vals: Vec<i64>, bytes: Vec<u8>, tlv: Vec<u8>, owner: i32 }

struct Ctls { elems: Vec<Elem>, next: u32, subs: alloc::collections::BTreeMap<usize, alloc::collections::VecDeque<[u8; 72]>> }

pub const MAX_CARDS: usize = 8;
static CTLS: [Mutex<Ctls>; MAX_CARDS] = [const { Mutex::new(Ctls { elems: Vec::new(), next: 1, subs: alloc::collections::BTreeMap::new() }) }; MAX_CARDS];
fn ctls(card: u8) -> &'static Mutex<Ctls> { &CTLS[card as usize % MAX_CARDS] }
/// The card is gone, and what programs added to it.
pub fn forget_controls(card: u8) { let mut c = ctls(card).lock(); c.elems.clear(); }

/// Which numbers are taken (bit 0: the built-in card's, always).
static NUMBERS: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
/// A number for a card beside the built-in one.
pub fn take_number() -> Option<u8> {
    (1..MAX_CARDS as u8).find(|n| NUMBERS.fetch_or(1 << n, Ordering::AcqRel) & 1 << n == 0)
}
pub fn give_number(n: u8) { NUMBERS.fetch_and(!(1 << n), Ordering::AcqRel); }

const T_BOOLEAN: i32 = 1; const T_INTEGER: i32 = 2; const T_ENUMERATED: i32 = 3; const T_BYTES: i32 = 4; const T_INTEGER64: i32 = 6;
const EV_VALUE: u32 = 1; const EV_INFO: u32 = 2; const EV_ADD: u32 = 4; const EV_REMOVE: u32 = !0;

/// (iface, device, subdevice, name, index) of an id: what identifies an element besides numid
fn id_key(id: &[u8]) -> (u32, u32, u32, &[u8], u32) {
    let name = &id[16..60];
    let end = name.iter().position(|c| *c == 0).unwrap_or(44);
    (rd_u32(id, 4), rd_u32(id, 8), rd_u32(id, 12), &name[..end], rd_u32(id, 60))
}

fn find(c: &Ctls, id: &[u8]) -> Option<usize> {
    let numid = rd_u32(id, 0);
    if numid != 0 { return c.elems.iter().position(|e| rd_u32(&e.id, 0) == numid); }
    let k = id_key(id);
    c.elems.iter().position(|e| id_key(&e.id) == k)
}

fn notify(c: &mut Ctls, mask: u32, id: &[u8; 64]) {
    for q in c.subs.values_mut() {
        if q.len() >= 64 { continue; }
        let mut ev = [0u8; 72];
        ev[0..4].copy_from_slice(&0u32.to_le_bytes()); // SNDRV_CTL_EVENT_ELEM
        ev[4..8].copy_from_slice(&mask.to_le_bytes());
        ev[8..72].copy_from_slice(id);
        q.push_back(ev);
    }
    crate::proc::tell(crate::proc::thing::SOUND);
}

fn elem_info(e: &Elem, b: &mut [u8]) {
    // the name of the item asked for (enumerated.item)
    let want = rd_u32(b, 84);
    for x in &mut b[64..] { *x = 0; }
    b[0..64].copy_from_slice(&e.id);
    wr_u32(b, 64, e.typ as u32); wr_u32(b, 68, e.access); wr_u32(b, 72, e.count); wr_u32(b, 76, e.owner as u32);
    match e.typ {
        T_INTEGER | T_INTEGER64 => { wr_u64(b, 80, e.min as u64); wr_u64(b, 88, e.max as u64); wr_u64(b, 96, e.step as u64); }
        T_ENUMERATED => {
            let want = want.min(e.nitems.saturating_sub(1));
            wr_u32(b, 80, e.nitems);
            wr_u32(b, 84, want);
            let name = e.items.split(|c| *c == 0).nth(want as usize).unwrap_or(&[]);
            for (i, c) in name.iter().take(63).enumerate() { b[88 + i] = *c; }
        }
        _ => {}
    }
}

/// (`ioctl` has seen to it that `b` holds the whole structure)
pub fn control_elems(card: u8, key: usize, nr: u32, b: &mut [u8], arg: u64) -> Option<i64> {
    // what lies elsewhere in the program's memory is read before anything is
    // locked and written after it: touching it may wait for a disk
    let given = match nr {
        0x17 | 0x18 if rd_u32(b, 64) as i32 == T_ENUMERATED => (rd_u64(b, 152), rd_u32(b, 160) as usize, 64 * 1024),
        0x1b | 0x1c => (arg.wrapping_add(8), rd_u32(b, 4) as usize, 4096),
        _ => (0, 0, 0),
    };
    if given.1 > given.2 { return Some(-22); }
    let mut given = match crate::syscall::uslice(given.0, given.1) { Ok(s) => s.to_vec(), Err(e) => return Some(e) };
    let mut c = ctls(card).lock();
    Some(match nr {
        0x10 => { // ELEM_LIST { offset, space, used, count, pids }
            let (off, space, ptr) = (rd_u32(b, 0) as usize, rd_u32(b, 4) as usize, rd_u64(b, 16));
            let n = c.elems.len();
            let ids: Vec<u8> = c.elems.iter().skip(off).take(space).flat_map(|e| e.id).collect();
            drop(c);
            if let Err(e) = crate::syscall::put_bytes(ptr, &ids) { return Some(e); }
            wr_u32(b, 8, ids.len() as u32 / 64); wr_u32(b, 12, n as u32);
            0
        }
        0x11 => { // ELEM_INFO
            let Some(i) = find(&c, &b[..64]) else { return Some(-2) };
            elem_info(&c.elems[i], b);
            0
        }
        0x12 | 0x13 => { // ELEM_READ, ELEM_WRITE (values at 72)
            let Some(i) = find(&c, &b[..64]) else { return Some(-2) };
            let write = nr == 0x13;
            let e = &mut c.elems[i];
            if write && e.access & 2 == 0 { return Some(-1); }
            b[0..64].copy_from_slice(&e.id);
            let mut changed = false;
            for k in 0..e.count as usize {
                match e.typ {
                    T_BOOLEAN | T_INTEGER | T_INTEGER64 => {
                        if write {
                            let v = rd_u64(b, 72 + 8 * k) as i64;
                            let v = if e.typ == T_BOOLEAN { (v != 0) as i64 } else { v };
                            if e.typ != T_BOOLEAN && (v < e.min || v > e.max) { return Some(-22); }
                            if e.vals[k] != v { e.vals[k] = v; changed = true; }
                        } else { wr_u64(b, 72 + 8 * k, e.vals[k] as u64); }
                    }
                    T_ENUMERATED => {
                        if write {
                            let v = rd_u32(b, 72 + 4 * k) as i64;
                            if v >= e.nitems as i64 { return Some(-22); }
                            if e.vals[k] != v { e.vals[k] = v; changed = true; }
                        } else { wr_u32(b, 72 + 4 * k, e.vals[k] as u32); }
                    }
                    T_BYTES => {
                        if write { if e.bytes[k] != b[72 + k] { e.bytes[k] = b[72 + k]; changed = true; } } else { b[72 + k] = e.bytes[k]; }
                    }
                    _ => {}
                }
            }
            if write {
                let id = c.elems[i].id;
                if changed { notify(&mut c, EV_VALUE, &id); }
                return Some(0);
            }
            0
        }
        0x14 | 0x15 => 0, // ELEM_LOCK, ELEM_UNLOCK
        0x16 => { // SUBSCRIBE_EVENTS (int *): 1 on, 0 off, -1 query
            let v = rd_u32(b, 0) as i32;
            if v < 0 { wr_u32(b, 0, c.subs.contains_key(&key) as u32); }
            else if v > 0 { c.subs.entry(key).or_default(); } else { c.subs.remove(&key); }
            0
        }
        0x17 | 0x18 => { // ELEM_ADD, ELEM_REPLACE (snd_ctl_elem_info)
            let typ = rd_u32(b, 64) as i32;
            let count = rd_u32(b, 72);
            let max_count = match typ { T_BYTES => 512, T_ENUMERATED => 128, T_BOOLEAN | T_INTEGER | T_INTEGER64 => 128, _ => return Some(-22) };
            if count == 0 || count > max_count { return Some(-22); }
            let existing = find(&c, &b[..64]);
            if nr == 0x17 && existing.is_some() { return Some(-16); }
            if nr == 0x18 { if let Some(i) = existing { let id = c.elems[i].id; c.elems.remove(i); notify(&mut c, EV_REMOVE, &id); } }
            if c.elems.len() >= 256 { return Some(-12); }
            let (min, max, step) = (rd_u64(b, 80) as i64, rd_u64(b, 88) as i64, rd_u64(b, 96) as i64);
            let (mut items, mut nitems) = (Vec::new(), 0);
            if typ == T_ENUMERATED {
                nitems = rd_u32(b, 80);
                if nitems == 0 { return Some(-22); }
                items = core::mem::take(&mut given);
            }
            if (typ == T_INTEGER || typ == T_INTEGER64) && min > max { return Some(-22); }
            let mut id = [0u8; 64];
            id.copy_from_slice(&b[..64]);
            let numid = c.next;
            c.next += 1;
            id[0..4].copy_from_slice(&numid.to_le_bytes());
            // READWRITE as asked, plus USER; TLV read/write when asked
            let access = (rd_u32(b, 68) & (3 | (3 << 4) | (1 << 28))) | (1 << 29) | if rd_u32(b, 68) & 3 == 0 { 3 } else { 0 };
            let owner = crate::proc::with_current(|p| p.tgid as i32);
            let vals = alloc::vec![if typ == T_INTEGER || typ == T_INTEGER64 { min } else { 0 }; count as usize];
            let e = Elem { id, typ, access, count, min, max, step, items, nitems, vals, bytes: alloc::vec![0; count as usize], tlv: Vec::new(), owner };
            elem_info(&e, b);
            c.elems.push(e);
            notify(&mut c, EV_ADD, &id);
            0
        }
        0x19 => { // ELEM_REMOVE (snd_ctl_elem_id)
            let Some(i) = find(&c, &b[..64]) else { return Some(-2) };
            if c.elems[i].access & (1 << 29) == 0 { return Some(-1); }
            let id = c.elems[i].id;
            c.elems.remove(i);
            notify(&mut c, EV_REMOVE, &id);
            0
        }
        0x1a | 0x1b | 0x1c => { // TLV_READ, TLV_WRITE, TLV_COMMAND { numid, length, tlv[] }
            let (numid, len) = (rd_u32(b, 0), rd_u32(b, 4) as usize);
            let Some(i) = c.elems.iter().position(|e| rd_u32(&e.id, 0) == numid) else { return Some(-2) };
            if nr == 0x1a {
                let t = c.elems[i].tlv.clone();
                drop(c);
                if t.is_empty() { return Some(-6); }
                if len < t.len() { return Some(-12); }
                if let Err(e) = crate::syscall::put_bytes(arg.wrapping_add(8), &t) { return Some(e); }
            } else {
                let changed = c.elems[i].tlv != given;
                c.elems[i].tlv = given;
                let id = c.elems[i].id;
                if changed { notify(&mut c, EV_INFO, &id); }
            }
            0
        }
        _ => return None,
    })
}

/// read() on the control device: queued events (struct snd_ctl_event, 72 bytes)
pub fn control_read(card: u8, key: usize, f: &crate::fs::file::FileRef, buf: &mut [u8], nonblock: bool) -> crate::fs::file::Io {
    use crate::fs::file::Io;
    let mut c = ctls(card).lock();
    let Some(q) = c.subs.get_mut(&key) else { return Io::Done(-9) };
    if buf.len() < 72 { return Io::Done(-22); }
    let mut n = 0;
    while n + 72 <= buf.len() {
        let Some(ev) = q.pop_front() else { break };
        buf[n..n + 72].copy_from_slice(&ev);
        n += 72;
    }
    if n > 0 { return Io::Done(n as i64); }
    if nonblock { return Io::Done(-11); }
    drop(c);
    Io::Block(crate::proc::Block::Files(alloc::vec![(f.clone(), 1)], 0))
}

fn control_poll(card: u8, key: usize) -> u16 {
    let Some(c) = ctls(card).try_lock() else { return 0 };
    match c.subs.get(&key) { Some(q) if !q.is_empty() => 1, _ => 0 }
}

// ------------------------------------------------------------------ ALSA timer (/dev/snd/timer)
//
// dmix and dsnoop wake their clients through the PCM-class timer of the card's
// PCM: one tick per period the hardware plays.

struct Timer { pcm: bool, tread: bool, running: bool, filter: u32, ticks: u32, queue: alloc::collections::VecDeque<(i32, u64, u32)>, lost: u32, pending: u32 }

static TIMERS: Mutex<alloc::collections::BTreeMap<usize, Timer>> = Mutex::new(alloc::collections::BTreeMap::new());

const TEV_TICK: i32 = 1; const TEV_START: i32 = 2; const TEV_STOP: i32 = 3; const TEV_PAUSE: i32 = 5;

fn timer_push(t: &mut Timer, ev: i32, val: u32) {
    if t.tread && ev != TEV_TICK && t.filter & (1 << ev) == 0 { return; }
    if t.queue.len() >= 128 { t.lost += 1; return; }
    let now = crate::time::now_us();
    if !t.tread {
        if ev != TEV_TICK { return; }
        // the classic interface: merge ticks into one record
        if let Some(last) = t.queue.back_mut() { last.2 += val; return; }
    }
    t.queue.push_back((ev, now, val));
}

/// the PCM played `periods` more periods: a tick for every running PCM timer
fn timer_periods(periods: u64) {
    if periods == 0 { return; }
    let Some(mut ts) = TIMERS.try_lock() else { return };
    for t in ts.values_mut() {
        if !(t.pcm && t.running) { continue; }
        t.pending += periods as u32;
        let every = t.ticks.max(1);
        if t.pending >= every {
            let n = t.pending / every;
            t.pending %= every;
            timer_push(t, TEV_TICK, n * every);
        }
    }
}

/// the PCM stopped (drop, xrun, drain end): running timers report it
fn timer_pcm_stop() {
    let Some(mut ts) = TIMERS.try_lock() else { return };
    for t in ts.values_mut() { if t.pcm && t.running { timer_push(t, TEV_STOP, 0); } }
}

fn timer_ioctl(key: usize, nr: u32, b: &mut [u8]) -> i64 {
    let mut ts = TIMERS.lock();
    let t = ts.entry(key).or_insert(Timer { pcm: false, tread: false, running: false, filter: 0, ticks: 1, queue: Default::default(), lost: 0, pending: 0 });
    match nr {
        0x00 => { wr_u32(b, 0, 0x0002_0007); 0 } // PVERSION
        0x01 => { // NEXT_DEVICE { dev_class, dev_sclass, card, device, subdevice }
            let class = rd_u32(b, 0) as i32;
            if class < 0 && PRESENT.load(Ordering::Relaxed) {
                // the only timer: PCM 0 of card 0
                for (i, v) in [3i32, 0, 0, 0, 0].iter().enumerate() { wr_u32(b, i * 4, *v as u32); }
            } else { wr_u32(b, 0, u32::MAX); }
            0
        }
        0x02 | 0xa4 => { t.tread = rd_u32(b, 0) != 0; 0 } // TREAD (old and 64-bit time: the same layout on x86_64)
        0x10 => { // SELECT { snd_timer_id }
            let (class, card, dev) = (rd_u32(b, 0) as i32, rd_u32(b, 8) as i32, rd_u32(b, 12) as i32);
            if class != 3 || card != 0 || dev != 0 || !PRESENT.load(Ordering::Relaxed) { return -2; }
            t.pcm = true;
            0
        }
        0x11 => { // INFO
            if !t.pcm { return -77; }
            for x in b.iter_mut() { *x = 0; }
            wr_u32(b, 0, 0); wr_u32(b, 4, 0);
            wr_str(b, 8, 64, "PCM playback 0-0");
            wr_str(b, 72, 80, "PCM playback 0-0");
            let (period, rate) = { let p = PCM.lock(); (p.period.max(1), 48000u64) };
            wr_u64(b, 160, period * 1_000_000_000 / rate);
            0
        }
        0x12 => { // PARAMS { flags, ticks, queue_size, reserved0, filter }
            if !t.pcm { return -77; }
            t.ticks = rd_u32(b, 4).max(1);
            t.filter = rd_u32(b, 16);
            0
        }
        0x14 => { // STATUS
            if !t.pcm { return -77; }
            for x in b.iter_mut() { *x = 0; }
            timespec(b, 0, crate::time::now_us());
            let period = PCM.lock().period.max(1);
            wr_u32(b, 16, (period * 1_000_000_000 / 48000) as u32);
            wr_u32(b, 20, t.lost);
            wr_u32(b, 28, t.queue.len() as u32);
            0
        }
        0xa0 | 0xa2 => { if !t.pcm { return -77; } t.running = true; timer_push(t, TEV_START, 0); 0 } // START, CONTINUE
        0xa1 => { if t.running { t.running = false; timer_push(t, TEV_STOP, 0); } t.pending = 0; 0 } // STOP
        0xa3 => { if t.running { t.running = false; timer_push(t, TEV_PAUSE, 0); } 0 } // PAUSE
        0x03 | 0x04 | 0x05 => -22, // global info/params/status: not for PCM timers
        _ => -25,
    }
}

/// read(): struct snd_timer_read { resolution, ticks } or, with TREAD,
/// struct snd_timer_tread { event, tstamp, val } (32 bytes)
pub fn timer_read(key: usize, f: &crate::fs::file::FileRef, buf: &mut [u8], nonblock: bool) -> crate::fs::file::Io {
    use crate::fs::file::Io;
    let mut ts = TIMERS.lock();
    let Some(t) = ts.get_mut(&key) else { return if nonblock { Io::Done(-11) } else { Io::Done(-77) } };
    let rec = if t.tread { 32 } else { 8 };
    if buf.len() < rec { return Io::Done(-22); }
    let mut n = 0;
    while n + rec <= buf.len() {
        let Some((ev, us, val)) = t.queue.pop_front() else { break };
        if t.tread {
            let mut r = [0u8; 32];
            r[0..4].copy_from_slice(&ev.to_le_bytes());
            r[8..16].copy_from_slice(&(us / 1_000_000).to_le_bytes());
            r[16..24].copy_from_slice(&((us % 1_000_000) * 1000).to_le_bytes());
            r[24..28].copy_from_slice(&val.to_le_bytes());
            buf[n..n + 32].copy_from_slice(&r);
        } else {
            let res = { (PCM.lock().period.max(1) * 1_000_000_000 / 48000) as u32 };
            buf[n..n + 4].copy_from_slice(&res.to_le_bytes());
            buf[n + 4..n + 8].copy_from_slice(&val.to_le_bytes());
        }
        n += rec;
    }
    if n > 0 { return Io::Done(n as i64); }
    if nonblock { return Io::Done(-11); }
    drop(ts);
    Io::Block(crate::proc::Block::Files(alloc::vec![(f.clone(), 1)], 0))
}

fn timer_poll(key: usize) -> u16 {
    let Some(ts) = TIMERS.try_lock() else { return 0 };
    match ts.get(&key) { Some(t) if !t.queue.is_empty() => 1, _ => 0 }
}

// ------------------------------------------------------------------ probe

/// Intel's controllers since 2015 have clock gating bits at 0x48
fn clock_bits(d: &PciDevice) -> bool {
    d.vendor == 0x8086 && !matches!(d.device >> 8, 0x1c | 0x1d | 0x1e | 0x8c | 0x8d | 0x9c | 0x24..=0x29 | 0x3a | 0x3b | 0x0a | 0x0c | 0x0d | 0x0f | 0x16 | 0x22 | 0x08 | 0x81)
}

fn at(d: &PciDevice) -> pcipower::At { (d.bus, d.dev, d.func) }

/// The controller in D0 and allowed to read memory. Returns the state it was in.
fn power_up(d: &PciDevice) -> u32 {
    let rd = |o: u8| pci::read32(d.bus, d.dev, d.func, o);
    let wr = |o: u8, v: u32| pci::write32(d.bus, d.dev, d.func, o, v);
    // awake first: on the way from D3 to D0 the registers written before may be lost
    let bars: Vec<u32> = (0..6u8).map(|i| rd(0x10 + 4 * i)).collect();
    let was = super::gpu::power_state(d).unwrap_or(0);
    if was != 0 {
        super::gpu::set_power(d, 0);
        for (i, v) in bars.iter().enumerate() { let o = 0x10 + 4 * i as u8; if rd(o) != *v { wr(o, *v); } }
    }
    wr(0x04, rd(0x04) & 0xFFFF | 0x6);
    if d.vendor == 0x8086 {
        // TCSEL = TC0; snooped DMA (Intel PCH: DEVC NOSNOOP off)
        wr(0x44, rd(0x44) & !7);
        wr(0x78, rd(0x78) & !(1 << 11));
    } else {
        // Others read past the caches of the processor, where the sound still is, until
        // they are told otherwise: AMD's chipsets (and ATI's before them), NVIDIA's
        match (d.vendor, d.bus) {
            (0x1022, _) | (0x1002, 0) => wr(0x40, rd(0x40) & !(7 << 16) | 2 << 16),
            (0x10DE, _) => { wr(0x4C, rd(0x4C) | 0x0F_01_01); }
            _ => {}
        }
        // the sound of a graphics card: may not mark its reads as not to be snooped
        if let Some(c) = pcipower::cap(at(d), 0x10) { wr(c + 8, rd(c + 8) & 0xFFFF & !(1 << 11)); }
    }
    was as u32
}

/// A codec of Intel, NVIDIA or ATI/AMD: those are in graphics cards.
fn for_display(vid: u32) -> bool { matches!(vid >> 16, 0x8086 | 0x10DE | 0x1002) }

/// Reset the link and set up the codec that has the speakers.
fn bring_up(h: &mut Hda) -> Result<(), String> {
    let d = h.pci;
    let rd = |o: u8| pci::read32(d.bus, d.dev, d.func, o);
    let wr = |o: u8, v: u32| pci::write32(d.bus, d.dev, d.func, o, v);
    let gcap = h.r16(GCAP);
    let (iss, oss) = (((gcap >> 8) & 0xF) as usize, ((gcap >> 12) & 0xF) as usize);
    // the link must keep its clock while the codecs report (Linux does the same)
    let gate = clock_bits(&d).then(|| rd(0x48));
    if let Some(v) = gate { wr(0x48, v & !(1 << 6)); }
    let mut last = String::new();
    let (mut codecs, mut bad) = (0u16, 0u16);
    'tries: for t in 0..5u64 {
        let Some(c) = h.reset(t * t * 5) else { last = String::from("controller does not leave reset"); continue };
        codecs = c;
        let _ = writeln!(h.log, "GCAP {:#x}: {} in, {} out streams, codecs {:#x}", gcap, iss, oss, codecs);
        if codecs == 0 { last = String::from("no codec answers the reset"); continue; }
        for c in 0..15u8 {
            if codecs & !bad & (1 << c) == 0 { continue; }
            h.codec = c;
            let vid = h.param(0, 0);
            if vid == 0 || vid == u32::MAX {
                // a codec that does not talk upsets the link: start over without it
                let _ = writeln!(h.log, "codec {}: no identity ({:08x})", c, vid);
                last = format!("codec {} does not answer", c);
                if t > 1 { bad |= 1 << c; }
                continue 'tries;
            }
            // HDMI/DisplayPort codecs (Intel 8086:28xx, NVIDIA, AMD/ATI): not for the speakers
            if for_display(vid) {
                let _ = writeln!(h.log, "codec {} [{:08x}]: HDMI/DisplayPort", c, vid);
                if !h.displays.contains(&(c, vid)) { h.displays.push((c, vid)); }
                continue;
            }
            match setup_codec(h) {
                Ok(()) => {
                    let _ = writeln!(h.log, "codec {} [{:08x}]: {} outputs, {} Hz", c, vid, h.outs.len(), h.rate);
                    last.clear();
                    // (that of the displays may come after it: Intel's has address 2)
                    for k in (c + 1..15).filter(|k| codecs & !bad & (1 << k) != 0) {
                        let vid = h.ask(k, 0, 0xF00, 0).unwrap_or(0);
                        if !for_display(vid) { continue; }
                        let _ = writeln!(h.log, "codec {} [{:08x}]: HDMI/DisplayPort", k, vid);
                        if !h.displays.contains(&(k, vid)) { h.displays.push((k, vid)); }
                    }
                    break;
                }
                Err(e) => { let _ = writeln!(h.log, "codec {}: {}", c, e); last = e; h.outs.clear(); h.dacs.clear(); h.hp_pins.clear(); h.spk_pins.clear(); h.line_pins.clear(); h.adc = 0; }
            }
        }
        if !h.dacs.is_empty() || last.is_empty() { break; }
        // (what answers for a display is all there is on a graphics card)
        if !h.displays.is_empty() && t > 1 { break; }
    }
    if let Some(v) = gate { wr(0x48, v); }
    h.up = true;
    // (Intel's for the displays has no power before there is a picture: hdmi.rs looks again)
    if h.dacs.is_empty() && (!h.displays.is_empty() || codecs == 0 && d.vendor == 0x8086 && d.bus == 0) { if !last.is_empty() { let _ = writeln!(h.log, "{}", last); } return Ok(()); }
    if h.dacs.is_empty() { return Err(if last.is_empty() { format!("no analog codec (codecs {:#x})", codecs) } else { last }); }
    Ok(())
}

fn probe(d: PciDevice, log: &mut String) -> Result<Hda, String> {
    let rd = |o: u8| pci::read32(d.bus, d.dev, d.func, o);
    let was = power_up(&d);
    let bar0 = rd(0x10);
    if bar0 & 1 != 0 { return Err(String::from("its registers are in I/O space")); }
    let mut phys = (bar0 & !0xF) as u64;
    if bar0 & 0x6 == 0x4 { phys |= (rd(0x14) as u64) << 32; }
    let _ = writeln!(log, "{:02x}:{:02x}.{} [{:04x}:{:04x}] class {:02x}{:02x}, D{}, registers at {:#x}", d.bus, d.dev, d.func, d.vendor, d.device, d.class, d.subclass, was, phys);
    if phys == 0 { return Err(String::from("no MMIO BAR")); }
    crate::mm::paging::map_phys(phys, 0x4000, true);
    let mut h = Hda { base: phys_to_virt(phys) as usize, pci: d, corb: 0, rirb: 0, rirb_rp: 0, immediate: false, codec: 0, up: false, out_sd: 0, in_sd: 0x80, adc: 0, in_pin: 0, in_kind: "", mics: None, dmic: false,
        line_pins: Vec::new(), kinds: Vec::new(), caps: (0, 0), outputs: 0, low: false, displays: Vec::new(),
        cbdl: 0, cring: alloc::sync::Arc::new(ShmObj::new(RING as u64)), cring_phys: Vec::new(),
        outs: Vec::new(), dacs: Vec::new(), hp_pins: Vec::new(), spk_pins: Vec::new(), fmt: 0x11, rate: 48000, bdl: 0, ring: alloc::sync::Arc::new(ShmObj::new(RING as u64)), ring_phys: Vec::new(),
        vendor: 0, log: String::new(), hp_in: false };
    let gcap = h.r16(GCAP);
    if gcap == 0xFFFF { return Err(String::from("the controller does not answer")); }
    let (mut iss, mut oss) = (((gcap >> 8) & 0xF) as usize, ((gcap >> 12) & 0xF) as usize);
    // ATI's first graphics cards with sound do not say what they have: one output
    if gcap == 0 && d.vendor == 0x1002 { (iss, oss) = (0, 1); }
    if oss == 0 { return Err(format!("no output streams (GCAP {:#x})", gcap)); }
    h.out_sd = 0x80 + 0x20 * iss;
    h.outputs = oss;
    // (bit 0: 64-bit addresses. Some chipsets say so and cannot: believed are the
    // makers whose controllers have been seen with a lot of memory)
    h.low = gcap & 1 == 0 || !matches!(d.vendor, 0x8086 | 0x1022);
    if let Err(e) = bring_up(&mut h) { log.push_str(&h.log); return Err(e); }
    if h.dacs.is_empty() { return Ok(h); }
    let r = Ring::new(h.low).ok_or("out of memory")?;
    (h.ring, h.ring_phys, h.bdl) = (r.obj, r.pages, r.list);
    if iss == 0 && h.adc != 0 { let _ = writeln!(h.log, "capture: the controller has no input stream"); h.adc = 0; }
    { let mut l = String::new(); h.mics = super::sof::Sof::detect(h.base, d, iss, oss, &mut l).map(|s| Mutex::new(Box::new(s) as Box<dyn Mics + Send>)); h.log.push_str(&l); }
    if h.has_capture() {
        let r = Ring::new(h.low).ok_or("out of memory")?;
        (h.cring, h.cring_phys, h.cbdl) = (r.obj, r.pages, r.list);
    }
    jack_check(&mut h);
    Ok(h)
}

/// The machine goes to sleep: streams stop as in an overrun (programs start
/// them again), the codec and the controller go off.
pub fn suspend() {
    super::uaudio::suspend();
    super::cards::suspend();
    super::hdmi::suspend();
    let mut g = HDA.lock();
    let Some(h) = g.as_mut() else { return };
    for m in [&PCM, &CAP] {
        let mut p = m.lock();
        if p.state == ST_RUNNING { stop(h, &mut p, ST_XRUN); } else if p.state == ST_PREPARED { p.state = ST_XRUN; }
    }
    for p in h.spk_pins.iter().chain(&h.line_pins).copied().collect::<Vec<_>>() { mute_pin(h, p, false, false); }
    if let Some(s) = &h.mics { s.lock().forget(); }
    h.w8(CORBCTL, 0); h.w8(RIRBCTL, 0);
    h.w32(GCTL, h.r32(GCTL) & !1);
    super::gpu::set_power(&h.pci, 3);
}

pub fn resume() {
    if let Some(h) = HDA.lock().as_mut() { again(h); }
    super::ac97::resume();
    super::hdmi::resume();
    crate::proc::event();
}

/// The controller and its codec from the beginning.
fn again(h: &mut Hda) {
    power_up(&h.pci);
    h.log.clear();
    (h.outs, h.dacs, h.hp_pins, h.spk_pins, h.line_pins, h.hp_in, h.adc) = (Vec::new(), Vec::new(), Vec::new(), Vec::new(), Vec::new(), false, 0);
    if let Err(e) = bring_up(h) { crate::klog!("sound: started again: {}", e); }
    jack_check(h);
}

/// Start the link of the first controller again, for a codec that had no power the last
/// time. False: not now, something is played or recorded.
pub fn relink() -> bool {
    let mut g = HDA.lock();
    let Some(h) = g.as_mut().filter(|h| h.pci.vendor == 0x8086) else { return true };
    if PCM.lock().in_use() || CAP.lock().in_use() { return false; }
    crate::klog!("sound: a display is there, but not its codec: starting the link again");
    if let Some(s) = &h.mics { s.lock().forget(); }
    again(h);
    true
}

pub fn init() {
    DEBUG.store(crate::cmdline_arg("snd.debug") == Some("1"), Ordering::Relaxed);
    let devs: Vec<PciDevice> = pci::DEVICES.lock().iter()
        // (Intel's with a signal processor call themselves 80 or 01. The AC'97
        // chips before them are 01 too: those have their registers in I/O space)
        .filter(|d| d.class == 0x04 && (d.subclass == 0x03 || (d.vendor == 0x8086 && (d.subclass == 0x01 || d.subclass == 0x80) && pci::read32(d.bus, d.dev, d.func, 0x10) & 1 == 0)))
        .copied().collect();
    let mut log = String::new();
    // (there also when nothing is found: it says why)
    let _ = crate::fs::vfs::mkdir_p("/proc/driver", 0o555, 0, 0);
    let _ = crate::fs::vfs::create("/proc/driver/sound", crate::fs::vfs::Kind::Dev(crate::fs::vfs::Device::Attr(397)), 0o444, 0, 0);
    for d in devs {
        match probe(d, &mut log) {
            Ok(h) if h.dacs.is_empty() || PRESENT.load(Ordering::Relaxed) => {
                let _ = write!(log, "{}", h.log);
                crate::klog!("sound: {:04x}:{:04x}: {}", d.vendor, d.device, if !h.dacs.is_empty() { "a second sound chip, not used" } else if h.displays.is_empty() { "nobody on its link yet" } else { "for displays (HDMI, DisplayPort)" });
                super::hdmi::controller(h);
            }
            Ok(h) => {
                crate::klog!("sound: {:04x}:{:04x} codec {:08x}, {} output(s), {} Hz, capture: {}", d.vendor, d.device, h.vendor, h.outs.len(), h.rate, h.capture_kind());
                let _ = write!(log, "{}", h.log);
                *HDA.lock() = Some(h);
                PRESENT.store(true, Ordering::Release);
                files();
            }
            Err(e) => {
                crate::klog!("sound: {:02x}:{:02x}.{} [{:04x}:{:04x}]: {}", d.bus, d.dev, d.func, d.vendor, d.device, e);
                let _ = writeln!(log, "{:02x}:{:02x}.{} [{:04x}:{:04x}]: {}", d.bus, d.dev, d.func, d.vendor, d.device, e);
            }
        }
    }
    *REPORT.lock() = log;
    super::ac97::init();
    super::hdmi::init();
}

/// Work with the first card's controller, which has the codec of Intel's displays too.
pub fn first<R>(f: impl FnOnce(&mut Hda) -> R) -> Option<R> { HDA.lock().as_mut().map(f) }

static REPORT: Mutex<String> = Mutex::new(String::new());

pub fn report() -> String {
    let mut s = REPORT.lock().clone();
    if let Some(h) = HDA.lock().as_ref() {
        let c = CAP.lock();
        if let Some(d) = &h.mics { s.push_str(&d.lock().says()); }
        if h.has_capture() {
            let _ = writeln!(s, "capture ({}): state {} hw {} appl {} buffer {} lpib {}", h.capture_kind(), c.state, c.hw, c.appl, c.buffer, h.lpib(1));
        }
        drop(c);
        let p = PCM.lock();
        let _ = writeln!(s, "state {} hw {} appl {} buffer {} period {} avail_min {} start {} stop {} {} lpib {} headphones {}", p.state, p.hw, p.appl, p.buffer, p.period,
            p.avail_min, p.start_th, p.stop_th, if p.mmap { "mmap" } else { "rw" }, h.lpib(0), if h.hp_in { "in" } else { "out" });
        let n = p.tn.min(24);
        let _ = write!(s, "ioctls:");
        for k in 0..n { let (nr, v) = p.trace[(p.tn - n + k) % 24]; let _ = write!(s, " {:02x}={}", nr, v); }
        let _ = writeln!(s);
    }
    s.push_str(&super::cards::report());
    s.push_str(&super::hdmi::report());
    s.push_str(&super::uaudio::report());
    if s.is_empty() { s.push_str("no sound hardware found\n"); }
    s
}

pub fn cards() -> String {
    let mut s = String::new();
    if PRESENT.load(Ordering::Relaxed) { let n = card_name(); s = format!(" 0 [PCH            ]: HDA-Intel - {}\n                      {}\n", n, n); }
    s.push_str(&super::cards::list());
    s.push_str(&super::uaudio::cards());
    if s.is_empty() { s.push_str("--- no soundcards ---\n"); }
    s
}

/// /dev/snd and the sysfs that libudev(-zero) and PipeWire look at
fn files() {
    use crate::fs::vfs::{self, Device, Kind};
    let file = |p: &str, t: &str| { let _ = vfs::create(p, Kind::File(Vec::from(t.as_bytes())), 0o444, 0, 0); };
    let link = |p: &str, t: &str| { let _ = vfs::create(p, Kind::Symlink(String::from(t)), 0o777, 0, 0); };
    let _ = vfs::mkdir_p("/dev/snd", 0o755, 0, 0);
    // group audio and nobody else: there is a microphone behind it
    let _ = vfs::create("/dev/snd/controlC0", Kind::Dev(Device::Snd(0)), 0o660, 0, 18);
    let _ = vfs::create("/dev/snd/pcmC0D0p", Kind::Dev(Device::Snd(1)), 0o660, 0, 18);
    let _ = vfs::create("/dev/snd/timer", Kind::Dev(Device::Snd(2)), 0o660, 0, 18);
    let h = HDA.lock();
    let Some(h) = h.as_ref() else { return };
    if h.has_capture() { let _ = vfs::create("/dev/snd/pcmC0D0c", Kind::Dev(Device::Snd(3)), 0o660, 0, 18); }
    let card = format!("/sys/devices/pci0000:00/0000:{:02x}:{:02x}.{}/sound/card0", h.pci.bus, h.pci.dev, h.pci.func);
    let _ = vfs::mkdir_p("/sys/class/sound", 0o755, 0, 0);
    let _ = vfs::mkdir_p("/sys/dev/char", 0o755, 0, 0);
    let _ = vfs::mkdir_p(&card, 0o755, 0, 0);
    file(&format!("{}/number", card), "0\n");
    file(&format!("{}/id", card), "PCH\n");
    // (the properties udev's rules would add: there is no udev database here)
    file(&format!("{}/uevent", card), &format!("SOUND_INITIALIZED=1\nSOUND_FORM_FACTOR=internal\nID_BUS=pci\nID_PATH=pci-0000:{:02x}:{:02x}.{}\n", h.pci.bus, h.pci.dev, h.pci.func));
    link(&format!("{}/subsystem", card), "../../../../../class/sound");
    link("/sys/class/sound/card0", &format!("../../devices/pci0000:00/0000:{:02x}:{:02x}.{}/sound/card0", h.pci.bus, h.pci.dev, h.pci.func));
    // libudev-zero lists what is in /sys/dev/char and nothing else. The card
    // has no device node, but it is what PipeWire looks for.
    link("/sys/dev/char/116:card0", &format!("../../devices/pci0000:00/0000:{:02x}:{:02x}.{}/sound/card0", h.pci.bus, h.pci.dev, h.pci.func));
    let nodes: &[(&str, u32)] = if h.has_capture() { &[("controlC0", 0), ("pcmC0D0p", 16), ("pcmC0D0c", 24)] } else { &[("controlC0", 0), ("pcmC0D0p", 16)] };
    for &(name, minor) in nodes {
        let d = format!("{}/{}", card, name);
        let _ = vfs::mkdir_p(&d, 0o755, 0, 0);
        file(&format!("{}/dev", d), &format!("116:{}\n", minor));
        file(&format!("{}/uevent", d), &format!("MAJOR=116\nMINOR={}\nDEVNAME=snd/{}\n", minor, name));
        link(&format!("{}/subsystem", d), "../../../../../../class/sound");
        link(&format!("{}/device", d), "..");
        link(&format!("/sys/class/sound/{}", name), &format!("../../devices/pci0000:00/0000:{:02x}:{:02x}.{}/sound/card0/{}", h.pci.bus, h.pci.dev, h.pci.func, name));
        link(&format!("/sys/dev/char/116:{}", minor), &format!("../../devices/pci0000:00/0000:{:02x}:{:02x}.{}/sound/card0/{}", h.pci.bus, h.pci.dev, h.pci.func, name));
    }
    let _ = vfs::mkdir_p("/proc/asound", 0o555, 0, 0);
    let _ = vfs::create("/proc/asound/cards", Kind::Dev(Device::Attr(396)), 0o444, 0, 0);
}

/// /dev/snd/…CnD0… of a card beside the built-in one, and what PipeWire's search
/// for cards reads. `dir`: its device in /sys; `props`: what udev's rules would add;
/// `has`: playback, capture. Returns what `retract` takes away again.
pub fn publish(n: u8, dir: &str, id: &str, props: &str, has: [bool; 2]) -> Vec<String> {
    use crate::fs::vfs::{self, Device, Kind};
    let file = |p: &str, t: &str| { let _ = vfs::unlink(p, false); let _ = vfs::create(p, Kind::File(Vec::from(t.as_bytes())), 0o444, 0, 0); };
    let mut links = Vec::new();
    let mut link = |p: String, t: &str| { let _ = vfs::unlink(&p, false); let _ = vfs::create(&p, Kind::Symlink(String::from(t)), 0o777, 0, 0); links.push(p); };
    let k = number(n);
    let card = format!("{}/sound/card{}", dir, k);
    for p in ["/dev/snd", "/sys/class/sound", "/sys/dev/char", "/proc/asound", card.as_str()] { let _ = vfs::mkdir_p(p, 0o755, 0, 0); }
    if vfs::lookup("/proc/asound/cards", true).is_err() { let _ = vfs::create("/proc/asound/cards", Kind::Dev(Device::Attr(396)), 0o444, 0, 0); }
    file(&format!("{}/number", card), &format!("{}\n", k));
    file(&format!("{}/id", card), &format!("{}\n", id));
    file(&format!("{}/uevent", card), props);
    link(format!("{}/subsystem", card), "/sys/class/sound");
    link(format!("{}/device", card), "../..");
    link(format!("/sys/class/sound/card{}", k), &card);
    // (there is no device node of a card, but libudev-zero lists what is here)
    link(format!("/sys/dev/char/116:card{}", k), &card);
    let (mut news, mut nodes) = (Vec::new(), Vec::new());
    for (name, dev, there) in [(format!("controlC{}", k), 0u8, true), (format!("pcmC{}D0p", k), 1, has[0]), (format!("pcmC{}D0c", k), 3, has[1])] {
        if !there { continue; }
        let (dev, at) = (n << 4 | dev, format!("{}/{}", card, name));
        let minor = minor(dev);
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
        let _ = vfs::create(&node, Kind::Dev(Device::Snd(dev)), 0o660, 0, 18);
        nodes.push(node);
        news.push((at, u));
    }
    let _ = vfs::mkdir_p(&format!("/proc/asound/card{}", k), 0o555, 0, 0);
    file(&format!("/proc/asound/card{}/id", k), &format!("{}\n", id));
    links.append(&mut nodes);
    links.push(format!("/proc/asound/card{}", k));
    // first what the card consists of, then the card
    for (at, u) in &news { crate::net::uevent("add", at, "sound", u); }
    crate::net::uevent("add", &card, "sound", props);
    crate::net::uevent("change", &card, "sound", props);
    links
}

/// The card is gone: its files too, and its number is free.
pub fn retract(n: u8, dir: &str, links: &[String]) {
    forget_controls(n);
    let card = format!("{}/sound/card{}", dir, number(n));
    for l in links.iter().rev() { super::usbsysfs::rmtree(l); }
    super::usbsysfs::rmtree(&card);
    crate::net::uevent("remove", &card, "sound", "");
    give_number(n);
}
