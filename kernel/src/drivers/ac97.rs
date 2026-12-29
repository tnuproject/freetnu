//! AC'97: the sound of boards from before High Definition Audio (until about 2005), and
//! of some virtual machines. Controllers with Intel's registers: Intel's own (ICH to
//! ICH7), AMD's (768, 8111) and NVIDIA's (nForce).
//!
//! The controller plays a list of 32 pieces of memory and stops at the last valid one.
//! The buffer is four pieces, eight times over, and the last valid one is always the
//! one before that which plays: so it goes round and round.
use super::cards;
use super::pci::{self, PciDevice};
use super::sound::{Back, Ring, RING};
use crate::arch::cpu::{inb, inl, inw, outb, outl, outw};
use crate::arch::pit;
use crate::mm::{phys_to_virt, shm::ShmObj};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use spin::Mutex;

/// `mix`: the registers of the codec; `bus`: those of the controller.
#[derive(Clone, Copy)]
struct Chip { pci: PciDevice, mix: u16, bus: u16 }
static CHIPS: Mutex<Vec<Chip>> = Mutex::new(Vec::new());

// a stream, from where its registers begin
const LIST: u16 = 0x00; const NOW: u16 = 0x04; const LAST: u16 = 0x05; const STATUS: u16 = 0x06; const LEFT: u16 = 0x08; const CONTROL: u16 = 0x0B;
const BOX: [u16; 2] = [0x10, 0x00];
const GLOBAL: u16 = 0x2C; const STATE: u16 = 0x30; const TURN: u16 = 0x34;

fn known(d: &PciDevice) -> bool {
    d.class == 4 && d.subclass == 1 && match d.vendor {
        0x8086 => matches!(d.device, 0x2415 | 0x2425 | 0x2445 | 0x2485 | 0x24C5 | 0x24D5 | 0x25A6 | 0x266E | 0x27DE | 0x2698 | 0x7195),
        0x1022 => matches!(d.device, 0x7445 | 0x746D),
        0x10DE => matches!(d.device, 0x01B1 | 0x003A | 0x006B | 0x0059 | 0x008A | 0x00DA | 0x00EA | 0x026B),
        _ => false,
    }
}

fn until(ms: u64, f: impl Fn() -> bool) -> bool {
    let end = pit::uptime_us() + ms * 1000;
    loop { if f() { return true; } if pit::uptime_us() > end { return false; } core::hint::spin_loop(); }
}

impl Chip {
    /// The codec is asked one thing at a time; reading this register takes the turn.
    fn turn(&self) { until(5, || unsafe { inb(self.bus + TURN) } & 1 == 0); }
    fn rd(&self, r: u16) -> u16 { self.turn(); unsafe { inw(self.mix + r) } }
    fn wr(&self, r: u16, v: u16) { self.turn(); unsafe { outw(self.mix + r, v) } }

    /// The link and the codec, from the beginning.
    fn start(&self) -> Result<(), &'static str> {
        let d = &self.pci;
        // its I/O ports and access to memory; from ICH4 on the ports have to be allowed
        let cmd = pci::read32(d.bus, d.dev, d.func, 4);
        pci::write32(d.bus, d.dev, d.func, 4, cmd & 0xFFFF | 5);
        if d.vendor == 0x8086 && d.device >= 0x24C0 && d.device != 0x7195 { let v = pci::read32(d.bus, d.dev, d.func, 0x40); pci::write32(d.bus, d.dev, d.func, 0x40, v | 1 << 8); }
        unsafe {
            for b in BOX { outb(self.bus + b + CONTROL, 0); outb(self.bus + b + CONTROL, 2); }
            // out of the reset, or awake if it has been: two channels, 16 bits, no interrupts
            let g = inl(self.bus + GLOBAL);
            outl(self.bus + GLOBAL, if g & 2 == 0 { 2 } else { 2 | 4 });
            until(1000, || inl(self.bus + GLOBAL) & 4 == 0);
            if !until(1000, || inl(self.bus + STATE) & 0x100 != 0) { return Err("no codec answers"); }
        }
        self.wr(0x00, 0);
        if !until(500, || self.rd(0x26) & 0xF == 0xF) { crate::klog!("sound: AC'97: the codec is not ready ({:#x}), trying all the same", self.rd(0x26)); }
        if self.rd(0x7C) == 0xFFFF { return Err("the codec cannot be read"); }
        // amplifiers on, all outputs and the samples at 0 dB, nothing of the inputs beside them
        self.wr(0x26, 0);
        for (r, v) in [(0x02, 0), (0x04, 0), (0x06, 0), (0x18, 0x0808), (0x0A, 0x8000), (0x0C, 0x8008), (0x10, 0x8808), (0x12, 0x8808), (0x16, 0x8808)] { self.wr(r, v); }
        // recording: the microphone, 20 dB louder, but not to the loudspeakers
        for (r, v) in [(0x0E, 0x8048), (0x1A, 0), (0x1C, 0)] { self.wr(r, v); }
        // 48000 Hz, also where it could be something else
        if self.rd(0x28) & 1 != 0 { let v = self.rd(0x2A); self.wr(0x2A, v | 1); self.wr(0x2C, 48000); self.wr(0x32, 48000); }
        Ok(())
    }
}

/// `began`: the first piece has been taken from the list.
struct Dev { chip: Chip, ring: [Ring; 2], part: [usize; 2], began: [AtomicBool; 2] }
impl Dev {
    fn port(&self, c: usize, r: u16) -> u16 { self.chip.bus + BOX[c] + r }
    fn reset(&self, c: usize) {
        unsafe {
            outb(self.port(c, CONTROL), 0);
            until(5, || inw(self.port(c, STATUS)) & 1 != 0);
            outb(self.port(c, CONTROL), 2);
            until(5, || inb(self.port(c, CONTROL)) & 2 == 0);
        }
    }
}

impl Back for Dev {
    fn rate(&self, _c: usize) -> u64 { 48000 }
    fn has(&self, _c: usize) -> bool { true }
    fn title(&self) -> (String, &'static str) { (String::from("AC'97 Analog"), "AC97") }
    fn run(&self, c: usize, on: bool) { unsafe { outb(self.port(c, CONTROL), on as u8) } }
    fn at(&self, c: usize) -> usize {
        let part = self.part[c];
        if part == 0 { return 0; }
        unsafe {
            // which piece, and how many samples of it are left: until both belong together
            let (mut i, mut left) = (0, 0);
            for _ in 0..10 {
                i = inb(self.port(c, NOW)) & 31;
                left = inw(self.port(c, LEFT)) as usize * 2;
                if inb(self.port(c, NOW)) & 31 == i && inw(self.port(c, LEFT)) as usize * 2 <= left { break; }
            }
            // (until the first piece has come nothing is left of it either)
            if !self.began[c].load(Relaxed) { if left == 0 { return 0; } self.began[c].store(true, Relaxed); }
            outb(self.port(c, LAST), (i + 31) & 31);
            ((i as usize % 4 * part) + part.saturating_sub(left)) % (4 * part)
        }
    }
    fn ready(&mut self, c: usize, bytes: usize) -> bool {
        self.reset(c);
        let r = &self.ring[c];
        let part = bytes.min(RING) / 4;
        self.part[c] = part;
        self.began[c].store(false, Relaxed);
        let list = phys_to_virt(r.list) as *mut u32;
        // (the pages of the ring are in a row; the length counts samples)
        for i in 0..32 { unsafe { core::ptr::write_volatile(list.add(2 * i), (r.pages[0] as usize + i % 4 * part) as u32); core::ptr::write_volatile(list.add(2 * i + 1), part as u32 / 2); } }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        unsafe { outl(self.port(c, LIST), r.list as u32); outb(self.port(c, LAST), 31); outw(self.port(c, STATUS), 0x1C); }
        true
    }
    fn release(&mut self, c: usize) { self.reset(c); }
    fn page(&self, c: usize, page: usize) -> *mut u8 { phys_to_virt(self.ring[c].pages[page]) }
    fn ring(&self, c: usize) -> Option<Arc<ShmObj>> { Some(self.ring[c].obj.clone()) }
}

pub fn init() {
    let all: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| known(d)).copied().collect();
    for d in all {
        let bar = |o: u8| { let v = pci::read32(d.bus, d.dev, d.func, o); (v & 1 != 0).then_some((v & 0xFFFC) as u16).filter(|p| *p != 0) };
        let (Some(mix), Some(bus)) = (bar(0x10), bar(0x14)) else { crate::klog!("sound: AC'97 {:04x}:{:04x}: no I/O ports", d.vendor, d.device); continue };
        let chip = Chip { pci: d, mix, bus };
        if let Err(e) = chip.start() { crate::klog!("sound: AC'97 {:04x}:{:04x}: {}", d.vendor, d.device, e); continue; }
        let (Some(a), Some(b)) = (Ring::new(true), Ring::new(true)) else { crate::klog!("sound: AC'97: out of memory"); return };
        let codec = (chip.rd(0x7C) as u32) << 16 | chip.rd(0x7E) as u32;
        let long = format!("AC'97 [{:04x}:{:04x}] at {:02x}:{:02x}.{}, codec {:08x}", d.vendor, d.device, d.bus, d.dev, d.func, codec);
        let about = cards::About { id: String::from("AC97"), driver: "AC97", name: String::from("AC'97 Analog"), long, dir: super::gfxsysfs::pci_dir(&d) };
        CHIPS.lock().push(chip);
        cards::add(about, Box::new(Dev { chip, ring: [a, b], part: [0; 2], began: [const { AtomicBool::new(false) }; 2] }));
    }
}

/// After a sleep. (Streams have been stopped before it: programs start them again.)
pub fn resume() { for c in CHIPS.lock().iter() { if let Err(e) = c.start() { crate::klog!("sound: AC'97 after the sleep: {}", e); } } }
