//! Digital microphones of laptops with AMD's processors (Ryzen 4000 and later).
//!
//! They are not wired to the HD Audio codec but to a device of their own, the audio
//! coprocessor. No firmware is needed for them: one of its blocks makes samples of the
//! microphones' bit stream and writes them to memory, 32 bits, two channels, 48000 Hz.
//! It sees that memory through a small page table in the device.
//!
//! The recordings of the first sound card take them, unless something is plugged into
//! the headset jack (sound.rs), as with Intel's (sof.rs).
//!
//! Whether there are any the firmware says, or it does not (many laptops do not): then
//! we listen for a moment. An open line gives the same number again and again, and a
//! microphone never does. `snd.dmic=0`: never use them; `snd.dmic=2`: there are some.
//!
//! Register addresses and the order of things are from the drivers of Linux.
use super::aml::{self, Object};
use super::pci::{self, PciDevice};
use super::sof::level;
use super::sound::Mics;
use crate::arch::pit::uptime_us as now;
use crate::mm::{phys_to_virt, pmm};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;

// the same in all of them
const RESET: usize = 0x1000; const CONTROL: usize = 0x1004;
const PAGE_SIZE: usize = 0xC00; const PAGE_TABLE: usize = 0xC04; const PAGING: usize = 0xC40;
const ENABLE: usize = 0x2C04; const DMA: usize = 0x2C08; const RING_AT: usize = 0x2C0C; const RING_SIZE: usize = 0x2C10;
const COUNT_HIGH: usize = 0x2C18; const COUNT_LOW: usize = 0x2C1C; const WATERMARK: usize = 0x2C20; const FLUSH: usize = 0x2C24;
const CHANNELS: usize = 0x2C28; const DECIMATION: usize = 0x2C2C; const MISC: usize = 0x2C5C; const CLOCK: usize = 0x2C60;
const SRAM: usize = 0x10000;
/// where the device sees the first page of its table
const WINDOW: u32 = 0x400_0000;

/// What the generations do not have in common. `power`: control and state; `irq`: on, which, pending.
#[derive(Clone, Copy)]
struct Kind { power: (usize, usize), parts: u32, mux: Option<usize>, doze: Option<usize>, irq: [usize; 3], table: u32, pins: Option<usize> }

fn kind(rev: u8) -> Option<Kind> {
    let new = Kind { power: (0x1024, 0x1028), parts: 1, mux: None, doze: Some(0x1014), irq: [0x1A00, 0x1A04, 0x1A0C], table: 0x0380_0000, pins: Some(0x1440) };
    Some(match rev {
        // Renoir, Lucienne, Cezanne, Barcelo
        0x01 => Kind { power: (0x141C, 0x1420), parts: 1, mux: Some(0x1424), doze: None, irq: [0x1800, 0x1804, 0x1808], table: 0x0205_0000, pins: None },
        // Rembrandt, Raphael
        0x60 | 0x62 | 0x6F => Kind { mux: Some(0x102C), doze: None, ..new },
        // Phoenix, Hawk Point
        0x63 => new,
        // Strix and what comes after it
        0x70..=0x72 => Kind { parts: 0x1F, ..new },
        _ => return None,
    })
}

const PAGES: usize = 8;
const RING: usize = PAGES * 4096;

pub struct Acp {
    pci: PciDevice, rev: u8, base: usize, kind: Kind, ring: Vec<u64>,
    awake: bool, running: bool, moved: u64,
    /// the device's own count of bytes when it started, and those we have taken since
    from: u64, taken: u64,
    dc: [i64; 2],
    /// the last sample of each channel, and for how many it has been the same
    last: [i32; 2], still: [u32; 2],
    said: &'static str,
}

impl Acp {
    fn r(&self, o: usize) -> u32 { unsafe { crate::arch::cpu::mmio_read((self.base + o) as *const u32) } }
    fn w(&self, o: usize, v: u32) { unsafe { crate::arch::cpu::mmio_write((self.base + o) as *mut u32, v) } }
    fn until(&self, ms: u64, f: impl Fn(&Acp) -> bool) -> bool {
        let end = now() + ms * 1000;
        loop { if f(self) { return true; } if now() > end { return false; } core::hint::spin_loop(); }
    }

    fn reset(&self) -> bool {
        self.w(RESET, 1);
        let begun = self.until(5, |a| a.r(RESET) & 0x0001_0001 != 0);
        self.w(RESET, 0);
        begun && self.until(5, |a| a.r(RESET) == 0)
    }

    /// Power and clocks, and the ring in its page table: from whatever it was before.
    fn wake(&mut self) -> Result<(), &'static str> {
        let d = &self.pci;
        if super::gpu::power_state(d).unwrap_or(0) != 0 { super::gpu::set_power(d, 0); }
        let c = pci::read32(d.bus, d.dev, d.func, 4);
        pci::write32(d.bus, d.dev, d.func, 4, c & 0xFFFF | 6);
        let k = self.kind;
        let st = self.r(k.power.1);
        if st == !0 { return Err("the device does not answer"); }
        if st != 0 {
            // (1: it is coming up by itself)
            if st & 3 != 1 || k.parts != 1 { self.w(k.power.0, k.parts); }
            if !self.until(20, |a| a.r(k.power.1) == 0) { return Err("it gets no power"); }
        }
        self.w(CONTROL, 1);
        if !self.reset() { return Err("it does not reset"); }
        if let Some(m) = k.mux { self.w(m, 3); }
        if let Some(z) = k.doze { self.w(z, 0); }
        // no interrupts: the timer looks at the count
        self.w(k.irq[1], 0); self.w(k.irq[0], 0); self.w(k.irq[2], !0);
        self.w(PAGE_TABLE, k.table | 1 << 31);
        self.w(PAGE_SIZE, 2);
        for (i, p) in self.ring.iter().enumerate() {
            unsafe { core::ptr::write_bytes(phys_to_virt(*p), 0, 4096); }
            self.w(SRAM + 8 * i, *p as u32);
            self.w(SRAM + 8 * i + 4, (*p >> 32) as u32 | 1 << 31);
        }
        self.w(RING_AT, WINDOW);
        self.w(RING_SIZE, RING as u32);
        self.w(WATERMARK, RING as u32 / 4);
        self.w(PAGING, 1);
        self.awake = true;
        Ok(())
    }

    fn doze(&mut self) {
        if !self.awake { return; }
        self.awake = false;
        self.reset();
        if let Some(m) = self.kind.mux { self.w(m, 0); }
        if self.kind.parts == 1 { self.w(CONTROL, 0); }
        if let Some(z) = self.kind.doze { self.w(z, 1); }
    }

    fn count(&self) -> u64 {
        loop {
            let (h, l) = (self.r(COUNT_HIGH), self.r(COUNT_LOW));
            if h == self.r(COUNT_HIGH) { return if h == !0 { self.from + self.taken } else { (h as u64) << 32 | l as u64 }; }
        }
    }
    /// Bytes that have come since the start.
    fn come(&mut self) -> u64 {
        let n = self.count();
        // (some begin again at zero)
        if n < self.from { self.from = 0; }
        (n - self.from) & !7
    }

    fn go(&mut self) -> bool {
        self.w(CLOCK, 7);
        self.w(MISC, self.r(MISC) | 3 << 3);
        self.w(CHANNELS, 0);
        self.w(DECIMATION, 2);
        (self.from, self.taken) = (self.count(), 0);
        self.w(ENABLE, 1);
        self.w(DMA, 1);
        (self.running, self.moved) = (true, now());
        self.until(20, |a| a.r(DMA) & 2 != 0)
    }

    fn halt(&mut self, us: u64) {
        if !self.running { return; }
        self.running = false;
        if self.r(DMA) & 1 != 0 { self.w(DMA, 2); self.until(us.div_ceil(1000).min(20), |a| a.r(DMA) & 2 == 0); }
        self.w(ENABLE, 0);
        self.w(FLUSH, 1);
    }

    fn sample(&self, at: u64) -> [i32; 2] {
        let at = at as usize % RING;
        unsafe { core::ptr::read_volatile(phys_to_virt(self.ring[at / 4096]).add(at % 4096) as *const [i32; 2]) }
    }

    /// Is anybody there? None: the device does not work.
    fn listen(&mut self) -> Result<bool, &'static str> {
        self.wake()?;
        if !self.go() { self.halt(20_000); self.doze(); return Err("it does not start"); }
        // (the filters need a while until an open line is one number)
        for _ in 0..30 { aml::host::sleep(10); if self.come() >= 8 * 12_000 { break; } }
        let n = self.come();
        let mut heard = false;
        if n >= 8 * 4000 {
            for c in 0..2 {
                let (mut low, mut high) = (i32::MAX, i32::MIN);
                for i in 1..=2000 { let x = self.sample(n - 8 * i)[c]; low = low.min(x); high = high.max(x); }
                // (-114 dB; the quietest room with the best microphone has thirty times that)
                heard |= high as i64 - low as i64 > 4096;
            }
        }
        self.halt(20_000);
        self.doze();
        if n < 8 * 4000 { return Err("no samples come"); }
        Ok(heard)
    }
}

impl Mics for Acp {
    fn prepare(&mut self) -> bool {
        self.halt(20_000);
        self.dc = [0; 2]; self.last = [0; 2]; self.still = [0; 2];
        match self.wake() { Ok(()) => true, Err(e) => { if self.said != e { crate::klog!("sound: digital microphones: {}", e); } self.said = e; self.awake = false; false } }
    }
    fn start(&mut self) { if self.awake && !self.running && !self.go() { crate::klog!("sound: digital microphones do not start"); } }
    fn stop(&mut self, us: u64) { self.halt(us); }
    fn release(&mut self) { self.halt(20_000); self.doze(); }
    fn forget(&mut self) { self.running = false; self.awake = false; }
    fn stalled(&self) -> bool { self.running && now() > self.moved + 500_000 }
    fn skip(&mut self) { self.taken = self.come(); self.moved = now(); }

    fn pull(&mut self, out: &mut dyn FnMut(u64, u32)) -> u64 {
        if !self.running { return 0; }
        let end = self.come();
        // too late: what is left is half a ring
        if end - self.taken > RING as u64 - 512 { self.taken = end - RING as u64 / 2; }
        let mut n = 0;
        while self.taken < end {
            let s = self.sample(self.taken);
            let mut f = [0u16; 2];
            for c in 0..2 {
                self.still[c] = if s[c] == self.last[c] { self.still[c].saturating_add(1) } else { 0 };
                self.last[c] = s[c];
                f[c] = level(&mut self.dc[c], s[c], 4);
            }
            // one microphone: on both sides
            for c in 0..2 { if self.still[c] > 480 && self.still[1 - c] < 480 { f[c] = f[1 - c]; } }
            out(n, f[0] as u32 | (f[1] as u32) << 16);
            n += 1;
            self.taken += 8;
        }
        if n > 0 { self.moved = now(); }
        n
    }
    fn says(&self) -> String { format!("microphones at AMD's audio coprocessor {:02x}:{:02x}.{}, revision {:#x}: {}\n", self.pci.bus, self.pci.dev, self.pci.func, self.rev, self.said) }
}

/// A number among the properties (_DSD) of an ACPI device.
fn property(path: &str, name: &str) -> Option<u64> {
    let all = aml::eval_opt(&format!("{}._DSD", path), Vec::new()).ok()??;
    let Object::Package(all) = &*all else { return None };
    for list in all { if let Object::Package(list) = &**list { for p in list { if let Object::Package(p) = &**p { if let [k, v] = &p[..] {
        if let (Object::String(k), Object::Integer(v)) = (&**k, &**v) { if k == name { return Some(*v); } }
    } } } } }
    None
}

/// Does the firmware say that there are microphones?
fn told(d: &PciDevice, rev: u8) -> bool {
    let Some(path) = super::pcipower::acpi_path((d.bus, d.dev, d.func)) else { return false };
    let all = aml::device_paths();
    let below = |up: &str, adr: u64| all.iter().filter(|p| p.rsplit_once('.').is_some_and(|x| x.0 == up) && aml::eval_int(&format!("{}._ADR", p)) == Some(adr)).cloned().collect::<Vec<String>>();
    // (some firmware has several devices for one address, and only one of them knows)
    let here = below(path.rsplit_once('.').map_or("", |x| x.0), (d.dev as u64) << 16 | d.func as u64);
    here.iter().any(|path| {
        let wov = aml::eval_int(&format!("{}._WOV", path));
        if rev == 1 { return wov.is_some_and(|v| v != 0); }
        wov != Some(0) && (property(path, "AcpDmicConnected") == Some(1) || below(path, 2).iter().any(|p| property(p, "acp-audio-device-type") == Some(2)))
    })
}

/// Once the tables of the firmware are there (aml.rs).
pub fn init() {
    let want = crate::cmdline_arg("snd.dmic").and_then(|v| v.parse::<u32>().ok());
    if want == Some(0) || crate::cmdline_arg("snd") == Some("off") { return; }
    let Some(d) = pci::DEVICES.lock().iter().find(|d| (d.vendor, d.device) == (0x1022, 0x15E2)).copied() else { return };
    let rev = pci::read32(d.bus, d.dev, d.func, 8) as u8;
    let Some(kind) = kind(rev) else { crate::klog!("sound: AMD's audio coprocessor, revision {:#x}: not known", rev); return };
    let bar = (pci::read32(d.bus, d.dev, d.func, 0x10) & !0xF) as u64 | if pci::read32(d.bus, d.dev, d.func, 0x10) & 6 == 4 { (pci::read32(d.bus, d.dev, d.func, 0x14) as u64) << 32 } else { 0 };
    if bar == 0 { return; }
    crate::mm::paging::map_phys(bar, 0x11000, true);
    let mut ring = Vec::new();
    for _ in 0..PAGES { let Some(p) = pmm::alloc_zeroed() else { return }; ring.push(p); }
    let mut a = Acp { pci: d, rev, base: phys_to_virt(bar) as usize, kind, ring, awake: false, running: false, moved: 0, from: 0, taken: 0, dc: [0; 2], last: [0; 2], still: [0; 2], said: "" };
    // (some of its pins may be used for something else than microphones: another kind of
    // link to an amplifier)
    let other = match kind.pins {
        Some(p) => match a.wake() { Ok(()) => { let v = a.r(p); a.doze(); matches!(v, 0..=3 | 9 | 15) || rev == 0x62 && (10..=14).contains(&v) } Err(_) => false },
        None => false,
    };
    let there = if want.is_some() { Ok("said by snd.dmic") } else if other { Err("its pins are used for something else") } else if told(&d, rev) { Ok("said by the firmware") } else {
        match a.listen() { Ok(true) => Ok("heard"), Ok(false) => Err("silence, so there are none (snd.dmic=2: use them all the same)"), Err(e) => Err(e) }
    };
    match there {
        Ok(why) => {
            a.said = why;
            crate::klog!("sound: digital microphones at AMD's audio coprocessor, revision {:#x} ({})", rev, why);
            if !super::sound::microphones(Box::new(a)) { crate::klog!("sound: no card that could have the digital microphones"); }
        }
        Err(e) => { crate::klog!("sound: AMD's audio coprocessor, revision {:#x}: {}", rev, e); for p in &a.ring { pmm::free(*p); } }
    }
}
