//! eMMC and SD cards behind an SD Host Controller (SDHCI, version 2 to 4):
//! the built-in storage of small laptops and tablets, and card readers on PCI.
//!
//! One command at a time through one buffer below 4 GiB, polled, with ADMA2
//! or SDMA. Writes and cache flushes go on in the background. An eMMC is
//! driven at HS200 (200 MB/s) where it, the controller and the wires allow it;
//! what does not work is tried again one step slower, and so is a transfer
//! that fails: every block has a checksum, so a bad one is noticed.
//! `mmc=hs`, `mmc=slow` and `mmc=off` on the command line choose less.
use super::{register_as, Disk, Naming};
use crate::arch::pit;
use crate::drivers::net::{bar, enable, map_mmio};
use crate::drivers::pci::{self, PciDevice};
use crate::mm::{phys_to_virt, pmm};
use alloc::boxed::Box;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::ptr::{read_volatile, write_volatile};
use spin::Mutex;

/// The largest transfer; the buffer is as large, and aligned to its size, so
/// that SDMA never meets one of its boundaries.
const XFER: usize = 256 * 1024;
const PIECE: usize = 32 * 1024;

// registers
const SDMA: u64 = 0x00; const BLKSZ: u64 = 0x04; const BLKCNT: u64 = 0x06; const ARG: u64 = 0x08; const MODE: u64 = 0x0C; const CMD: u64 = 0x0E;
const RESP: u64 = 0x10; const STATE: u64 = 0x24; const HC1: u64 = 0x28; const POWER: u64 = 0x29; const CLOCK: u64 = 0x2C; const TIMEOUT: u64 = 0x2E; const RESET: u64 = 0x2F;
const INT: u64 = 0x30; const ERR: u64 = 0x32; const INT_ON: u64 = 0x34; const SIG_ON: u64 = 0x38; const HC2: u64 = 0x3E; const CAPS: u64 = 0x40; const ADMA: u64 = 0x58; const VER: u64 = 0xFE;

/// What went wrong with a command.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Bad { /// nobody answered
    Silent, /// a checksum, or noise on the wires
    Noise, /// data did not come, or the card stayed busy
    Slow, /// the card says no: its status
    Card(u32), /// the controller itself
    Host(u16) }

/// The kinds of answers.
#[derive(Clone, Copy, PartialEq)]
enum R { No, R1, Busy, Long, Ocr }

/// How fast the wires go.
#[derive(Clone, Copy, PartialEq, PartialOrd, Debug)]
enum Speed { Slow, High, Hs200 }

#[derive(Clone, Copy, PartialEq)]
enum Op { Read, Write, Flush }
#[derive(Clone, Copy)]
struct Run { op: Op, lba: u64, n: usize, since: u64 }

struct Host {
    io: u64, pci: PciDevice, caps: u64, base: u32, intel: bool, adma: bool,
    buf: u64, mem: *mut u8, list: u64,
    /// the card
    mmc: bool, rca: u32, by_block: bool, cache: bool, speed: Speed, most: Speed, wide: bool,
    tuned: u64, retune: u64,
    run: Option<Run>, /// a write that failed while nobody could see to it
    late: Option<(Run, Bad)>, failed: bool, bad: Option<(Op, u64, usize, Bad)>, errors: u32, told: u32,
    /// the speeds that did not work, and why
    fell: [Option<Bad>; 3], off: bool, gone: bool,
}
unsafe impl Send for Host {}

/// What a card says of itself.
struct Card { sectors: u64, model: String, serial: String, ro: bool }

fn wait(ms: u64, mut f: impl FnMut() -> bool) -> bool {
    let t = pit::uptime_us();
    loop {
        if f() { return true; }
        if pit::uptime_us() - t > ms * 1000 { return f(); }
        crate::arch::smp::serve();
        core::hint::spin_loop();
    }
}
fn pause_us(us: u64) { let t = pit::uptime_us(); while pit::uptime_us() - t < us { core::hint::spin_loop(); } }

/// Bits `hi..=lo` of a long answer (the controller leaves out the last eight).
fn bits(r: &[u32; 4], hi: u32, lo: u32) -> u32 {
    let v = r[0] as u128 | (r[1] as u128) << 32 | (r[2] as u128) << 64 | (r[3] as u128) << 96;
    ((v >> (lo - 8)) & ((1u128 << (hi - lo + 1)) - 1)) as u32
}
fn letters(r: &[u32; 4], from: u32, n: u32) -> String { (0..n).map(|i| bits(r, from - i * 8, from - i * 8 - 7) as u8 as char).filter(|c| c.is_ascii_graphic()).collect() }

impl Host {
    #[inline] fn r8(&self, o: u64) -> u8 { unsafe { read_volatile((self.io + o) as *const u8) } }
    #[inline] fn r16(&self, o: u64) -> u16 { unsafe { read_volatile((self.io + o) as *const u16) } }
    #[inline] fn r32(&self, o: u64) -> u32 { unsafe { read_volatile((self.io + o) as *const u32) } }
    #[inline] fn w8(&self, o: u64, v: u8) { unsafe { write_volatile((self.io + o) as *mut u8, v) } }
    #[inline] fn w16(&self, o: u64, v: u16) { unsafe { write_volatile((self.io + o) as *mut u16, v) } }
    #[inline] fn w32(&self, o: u64, v: u32) { unsafe { write_volatile((self.io + o) as *mut u32, v) } }
    fn data(&self, n: usize) -> &[u8] { unsafe { core::slice::from_raw_parts(self.mem, n) } }
    fn data_mut(&mut self, n: usize) -> &mut [u8] { unsafe { core::slice::from_raw_parts_mut(self.mem, n) } }

    fn reset(&self, what: u8) -> bool { self.w8(RESET, what); wait(100, || self.r8(RESET) & what == 0) }

    /// The clock of the card, at most `hz`; 0 stops it.
    fn clock(&self, hz: u32) {
        self.w16(CLOCK, 0);
        if hz == 0 { return; }
        let d = if self.r16(VER) & 0xFF >= 2 { (0..=1023u32).find(|d| self.base / (2 * d).max(1) <= hz).unwrap_or(1023) }
            else { [0u32, 1, 2, 4, 8, 16, 32, 64, 128].into_iter().find(|d| self.base / (2 * d).max(1) <= hz).unwrap_or(128) };
        let v = ((d & 0xFF) << 8 | (d >> 8 & 3) << 6) as u16 | 1;
        self.w16(CLOCK, v);
        wait(150, || self.r16(CLOCK) & 2 != 0);
        self.w16(CLOCK, v | 4);
    }
    fn power(&self, on: bool) {
        self.w8(POWER, 0);
        if !on { return; }
        let v = if self.caps & 1 << 24 != 0 { 0xE } else if self.caps & 1 << 25 != 0 { 0xC } else { 0xA };
        self.w8(POWER, v);
        self.w8(POWER, v | 1);
        // (Intel's take it only after a while)
        for _ in 0..10 { if self.r8(POWER) & 1 != 0 { break; } pause_us(2000); self.w8(POWER, v | 1); }
        pause_us(10_000);
    }

    /// Give the card a command, with or without a transfer of `len` bytes in
    /// blocks of `size`, and take its answer. The transfer goes on.
    fn send(&mut self, idx: u8, arg: u32, r: R, data: Option<(bool, usize, usize)>) -> Result<[u32; 4], Bad> {
        let mut busy = 1;
        if data.is_some() || r == R::Busy { busy |= 2; }
        if idx == 12 { busy = 1; }
        if !wait(1000, || self.r32(STATE) & busy == 0) { return Err(Bad::Slow); }
        self.w32(INT, 0xFFFF_FFFF);
        let mut cmd = (idx as u16) << 8 | match r { R::No => 0, R::R1 => 0x1A, R::Busy => 0x1B, R::Long => 0x09, R::Ocr => 0x02 };
        if idx == 12 { cmd |= 0xC0; }
        let mut mode = 0u16;
        if let Some((write, len, size)) = data {
            cmd |= 0x20;
            let n = len / size;
            if self.adma {
                let mut at = 0;
                let mut e = phys_to_virt(self.list) as *mut u32;
                while at < len {
                    let l = (len - at).min(PIECE);
                    at += l;
                    unsafe {
                        write_volatile(e, (l as u32) << 16 | 0x21 | if at == len { 2 } else { 0 });
                        write_volatile(e.add(1), (self.buf + (at - l) as u64) as u32);
                        e = e.add(2);
                    }
                }
                self.w32(ADMA, self.list as u32);
                self.w32(ADMA + 4, 0);
            } else { self.w32(SDMA, self.buf as u32); }
            self.w8(HC1, self.r8(HC1) & !0x18 | if self.adma { 0x10 } else { 0 });
            self.w8(TIMEOUT, 0xE);
            self.w16(BLKSZ, size as u16 | 7 << 12);
            self.w16(BLKCNT, n as u16);
            mode = 1 | (!write as u16) << 4;
            if n > 1 { mode |= 1 << 1 | 1 << 2 | 1 << 5; } // (and stop by itself at the end)
        }
        core::sync::atomic::fence(core::sync::atomic::Ordering::SeqCst);
        self.w32(ARG, arg);
        self.w16(MODE, mode);
        self.w16(CMD, cmd);
        if !wait(1000, || self.r16(INT) & 0x8001 != 0) { self.reset(2); return Err(Bad::Silent); }
        if self.r16(INT) & 0x8000 != 0 { let e = self.r16(ERR); self.reset(2); if data.is_some() || r == R::Busy { self.reset(4); } return Err(bad(e)); }
        self.w16(INT, 1);
        let a = [self.r32(RESP), self.r32(RESP + 4), self.r32(RESP + 8), self.r32(RESP + 12)];
        // (what the last command left behind is in the status too, and the switch error is asked for)
        if matches!(r, R::R1 | R::Busy) && a[0] & 0xFDFF_A000 != 0 && !matches!(idx, 12 | 13 | 3) { return Err(Bad::Card(a[0])); }
        Ok(a)
    }
    /// Has the transfer ended? None: not yet.
    fn ended(&self) -> Option<Result<(), Bad>> {
        let i = self.r16(INT);
        if i & 0x8000 != 0 { return Some(Err(bad(self.r16(ERR)))); }
        if i & 2 == 0 { return None; }
        self.w16(INT, 2);
        Some(Ok(()))
    }
    fn end(&self, ms: u64) -> Result<(), Bad> {
        let mut r = None;
        wait(ms, || { r = self.ended(); r.is_some() });
        r.unwrap_or(Err(Bad::Slow))
    }
    /// A command after which the card is busy, to its end.
    fn busy(&mut self, idx: u8, arg: u32, ms: u64) -> Result<u32, Bad> { let a = self.send(idx, arg, R::Busy, None)?[0]; self.end(ms)?; Ok(a) }
    fn app(&mut self, idx: u8, arg: u32, r: R, data: Option<(bool, usize, usize)>) -> Result<[u32; 4], Bad> { self.send(55, self.rca << 16, R::R1, None)?; self.send(idx, arg, r, data) }
    fn ask(&mut self, idx: u8, arg: u32, len: usize, app: bool) -> Result<(), Bad> {
        self.data_mut(len).fill(0);
        let r = if app { self.app(idx, arg, R::R1, Some((false, len, len))) } else { self.send(idx, arg, R::R1, Some((false, len, len))) };
        r?;
        self.end(500)
    }
    /// The status of the card, once it is ready for data again.
    fn ready(&mut self, ms: u64) -> Result<u32, Bad> {
        let t = pit::uptime_us();
        loop {
            let s = self.send(13, self.rca << 16, R::R1, None)?[0];
            if s & 1 << 8 != 0 && s >> 9 & 15 == 4 { return Ok(s); }
            if pit::uptime_us() - t > ms * 1000 { return Err(Bad::Slow); }
            pause_us(50);
            crate::arch::smp::serve();
        }
    }
    /// Set one byte of what an eMMC is set to.
    fn switch(&mut self, at: u8, v: u8, ms: u64) -> Result<(), Bad> {
        self.busy(6, 3 << 24 | (at as u32) << 16 | (v as u32) << 8, ms)?;
        let s = self.ready(ms)?;
        if s & 1 << 7 != 0 { return Err(Bad::Card(s)); }
        Ok(())
    }

    /// From nothing to a card that takes commands, at the slowest speed.
    fn wake(&mut self) -> Result<[u32; 4], Bad> {
        self.run = None;
        self.late = None;
        if !self.reset(1) { return Err(Bad::Host(0xFFFF)); }
        self.w32(INT_ON, 0xFFFF_FFFF);
        self.w32(SIG_ON, 0);
        self.w8(HC1, 0);
        self.w16(HC2, 0);
        self.w8(TIMEOUT, 0xE);
        self.power(true);
        if self.intel { let p = self.r8(POWER); self.w8(POWER, p | 0x10); pause_us(9); self.w8(POWER, p & !0x10); pause_us(300); } // (the reset wire of an eMMC)
        self.clock(400_000);
        pause_us(2000);
        self.rca = 0;
        self.send(0, 0, R::No, None)?;
        pause_us(1000);
        // an SD card? It repeats what it is told, and an old one does not know the question
        let new = matches!(self.send(8, 0x1AA, R::R1, None), Ok(a) if a[0] & 0xFFF == 0x1AA);
        let t = pit::uptime_us();
        loop {
            match self.app(41, 0x00FF_8000 | if new { 1 << 30 } else { 0 }, R::Ocr, None) {
                Ok(a) if a[0] >> 31 != 0 => { (self.mmc, self.by_block) = (false, a[0] & 1 << 30 != 0); return self.send(2, 0, R::Long, None); }
                Ok(_) if pit::uptime_us() - t < 1_500_000 => pause_us(10_000),
                Ok(_) => return Err(Bad::Slow),
                Err(_) => break,
            }
        }
        // an eMMC
        self.send(0, 0, R::No, None)?;
        pause_us(1000);
        let t = pit::uptime_us();
        loop {
            let a = self.send(1, 0x40FF_8080, R::Ocr, None)?[0];
            if a >> 31 != 0 { (self.mmc, self.by_block) = (true, a & 3 << 29 == 2 << 29); return self.send(2, 0, R::Long, None); }
            if pit::uptime_us() - t > 1_500_000 { return Err(Bad::Slow); }
            pause_us(5000);
        }
    }

    /// Bring the card up, no faster than `most`.
    fn start(&mut self, most: Speed) -> Result<Card, Bad> {
        (self.speed, self.wide, self.cache) = (Speed::Slow, false, false);
        let cid = self.wake()?;
        if self.mmc { self.rca = 1; self.send(3, 1 << 16, R::R1, None)?; } else { self.rca = self.send(3, 0, R::R1, None)?[0] >> 16; }
        let csd = self.send(9, self.rca << 16, R::Long, None)?;
        self.busy(7, self.rca << 16, 500)?;
        if !self.by_block { self.send(16, 512, R::R1, None)?; }
        // (the size in bytes, of cards that count in them)
        let small = (bits(&csd, 73, 62) as u64 + 1) << (bits(&csd, 49, 47) + 2 + bits(&csd, 83, 80)) >> 9;
        let mut c = if self.mmc {
            Card { sectors: small, model: letters(&cid, 103, 6), serial: format!("{:08x}", bits(&cid, 47, 16)), ro: false }
        } else {
            let n = if bits(&csd, 127, 126) == 1 { (bits(&csd, 69, 48) as u64 + 1) * 1024 } else { small };
            // (the switch on the side of the card, and what is written in it)
            let ro = self.r32(STATE) & 1 << 19 == 0 || bits(&csd, 13, 12) != 0;
            Card { sectors: n, model: letters(&cid, 103, 5), serial: format!("{:08x}", bits(&cid, 55, 24)), ro }
        };
        if self.mmc { self.start_mmc(&mut c, most)?; } else { self.start_sd(most)?; }
        Ok(c)
    }

    fn start_mmc(&mut self, c: &mut Card, most: Speed) -> Result<(), Bad> {
        self.clock(25_000_000);
        self.ask(8, 0, 512, false)?;
        let mut e = [0u8; 512];
        e.copy_from_slice(self.data(512));
        let n = u32::from_le_bytes([e[212], e[213], e[214], e[215]]) as u64;
        if n > 0 && self.by_block { c.sectors = n; }
        if most > Speed::Slow {
            // as many wires as there are
            let eight = self.caps & 1 << 18 != 0;
            for (v, hc) in [(2u8, 0x20u8), (1, 0x02)] {
                if v == 2 && !eight || self.wide { continue; }
                if self.switch(183, v, 500).is_err() { continue; }
                self.w8(HC1, self.r8(HC1) & !0x22 | hc);
                self.wide = self.ask(8, 0, 512, false).is_ok() && self.data(512)[192..216] == e[192..216];
                if !self.wide { self.reset(6); self.w8(HC1, self.r8(HC1) & !0x22); let _ = self.switch(183, 0, 500); }
            }
            // (bit 4: HS200 at 1.8 V; the controller has it with SDR104)
            if most >= Speed::Hs200 && self.wide && e[196] & 0x10 != 0 && self.caps & 1 << 33 != 0 && self.caps & 1 << 26 != 0 {
                self.hs200()?;
            } else if e[196] & 3 != 0 {
                self.switch(185, 1, 500)?;
                self.w8(HC1, self.r8(HC1) | 4);
                self.clock(if e[196] & 2 != 0 { 52_000_000 } else { 26_000_000 });
                self.speed = Speed::High;
            }
            // the same must come out as before
            self.ask(8, 0, 512, false)?;
            if self.data(512)[192..216] != e[192..216] { return Err(Bad::Noise); }
        }
        // the memory of the card itself, in which writes wait (since 4.5)
        if e[192] >= 6 && u32::from_le_bytes([e[249], e[250], e[251], e[252]]) > 0 { self.cache = self.switch(33, 1, 500).is_ok(); }
        Ok(())
    }

    fn hs200(&mut self) -> Result<(), Bad> {
        self.w16(HC2, self.r16(HC2) | 8);
        pause_us(5000);
        self.busy(6, 3 << 24 | 185 << 16 | 2 << 8, 500)?;
        self.clock(0);
        self.w8(HC1, self.r8(HC1) | 4);
        self.w16(HC2, self.r16(HC2) & !7 | 3);
        self.clock(200_000_000);
        self.tune()?;
        let s = self.ready(500)?;
        if s & 1 << 7 != 0 { return Err(Bad::Card(s)); }
        self.speed = Speed::Hs200;
        Ok(())
    }
    /// The controller looks for the moment at which the wires are to be read,
    /// with a pattern that the card repeats.
    fn tune(&mut self) -> Result<(), Bad> {
        self.w16(HC2, self.r16(HC2) & !(1 << 7) | 1 << 6);
        let mut r = Err(Bad::Noise);
        for _ in 0..128 {
            if !wait(20, || self.r32(STATE) & 3 == 0) { break; }
            self.w32(INT, 0xFFFF_FFFF);
            self.w16(BLKSZ, if self.r8(HC1) & 0x20 != 0 { 128 } else { 64 } | 7 << 12);
            self.w16(BLKCNT, 1);
            self.w32(ARG, 0);
            self.w16(MODE, 1 << 4);
            self.w16(CMD, 21 << 8 | 0x3A);
            if !wait(50, || self.r16(INT) & 0x20 != 0 || self.r16(HC2) & 1 << 6 == 0) { break; }
            self.w32(INT, 0xFFFF_FFFF);
            let h = self.r16(HC2);
            if h & 1 << 6 == 0 { if h & 1 << 7 != 0 { r = Ok(()); } break; }
        }
        if r.is_err() { self.w16(HC2, self.r16(HC2) & !(3 << 6)); self.reset(6); }
        self.tuned = pit::uptime_us();
        r
    }

    fn start_sd(&mut self, most: Speed) -> Result<(), Bad> {
        self.clock(25_000_000);
        if most == Speed::Slow { return Ok(()); }
        self.ask(51, 0, 8, true)?;
        let scr = [self.data(8)[0], self.data(8)[1]];
        if scr[1] & 4 != 0 { self.app(6, 2, R::R1, None)?; self.w8(HC1, self.r8(HC1) | 2); self.wide = true; }
        if scr[0] & 15 >= 1 && self.caps & 1 << 21 != 0 && self.ask(6, 0x80FF_FFF1, 64, false).is_ok() && self.data(64)[16] & 15 == 1 {
            pause_us(100);
            self.w8(HC1, self.r8(HC1) | 4);
            self.clock(50_000_000);
            self.speed = Speed::High;
        }
        self.ask(51, 0, 8, true)?;
        if self.data(2) != scr { return Err(Bad::Noise); }
        Ok(())
    }

    /// Bring it up as fast as it goes: what fails is tried one step slower.
    fn climb(&mut self) -> Result<Card, Bad> {
        loop {
            match self.start(self.most) {
                Ok(c) => return Ok(c),
                Err(Bad::Silent) if self.speed == Speed::Slow && !self.wide && self.rca == 0 => return Err(Bad::Silent),
                Err(e) => { self.fell[self.most as usize] = Some(e); self.most = match self.most { Speed::Hs200 => Speed::High, Speed::High => Speed::Slow, Speed::Slow => return Err(e) }; }
            }
        }
    }

    // ---------------------------------------------------------- transfers
    fn begin(&mut self, op: Op, lba: u64, n: usize) -> Result<(), Bad> {
        if self.gone { return Err(Bad::Silent); }
        if self.speed == Speed::Hs200 && self.retune != 0 && pit::uptime_us() - self.tuned > self.retune { self.tune()?; }
        let r = match op {
            Op::Flush => self.send(6, 3 << 24 | 32 << 16 | 1 << 8, R::Busy, None),
            _ => { let w = op == Op::Write; self.send(match (w, n > 1) { (false, false) => 17, (false, true) => 18, (true, false) => 24, (true, true) => 25 }, if self.by_block { lba as u32 } else { (lba * 512) as u32 }, R::R1, Some((w, n * 512, 512))) }
        };
        r?;
        self.run = Some(Run { op, lba, n, since: pit::uptime_us() });
        Ok(())
    }
    /// Is it still under way? What failed is done again here.
    fn look(&mut self) -> bool {
        if self.glance() { return true; }
        if let Some((r, e)) = self.late.take() { if let Err(e) = self.again(r, e) { self.bad = Some((r.op, r.lba, r.n, e)); self.failed |= r.op != Op::Read; } }
        false
    }
    /// The same without repairing anything: that takes memory and the log,
    /// which are not for those who come without the kernel lock.
    fn glance(&mut self) -> bool {
        let Some(r) = self.run else { return false };
        let e = match self.ended() {
            None => { let most = if r.op == Op::Flush { 60_000_000 } else { 10_000_000 }; if pit::uptime_us() - r.since < most { return true; } Err(Bad::Slow) }
            Some(Ok(())) => self.after(r),
            Some(Err(e)) => Err(e),
        };
        self.run = None;
        if let Err(e) = e { self.late = Some((r, e)); }
        false
    }
    /// What the card says of a write, or of a cache that was emptied.
    fn after(&mut self, r: Run) -> Result<(), Bad> {
        if r.op == Op::Read { return Ok(()); }
        let s = self.ready(10_000)?;
        if s & 0xFDFF_A080 != 0 { return Err(Bad::Card(s)); }
        Ok(())
    }
    fn again(&mut self, r: Run, mut e: Bad) -> Result<(), Bad> {
        for k in 0..6 {
            if self.gone || self.removed() { self.gone = true; return Err(Bad::Silent); }
            self.errors += 1;
            // stop what is going on, and begin anew: tuned again, and after two
            // attempts from nothing and slower
            self.reset(6);
            let _ = self.send(12, 0, R::R1, None);
            self.reset(6);
            let mut ok = self.ready(1000).is_ok() && (self.speed != Speed::Hs200 || self.tune().is_ok());
            if !ok || k >= 2 {
                if k >= 2 { self.most = match self.most { Speed::Hs200 => Speed::High, _ => Speed::Slow }; }
                // (the buffer holds what is to be written)
                let keep = if r.op == Op::Write { self.keep() } else { true };
                ok = keep && self.climb().is_ok();
                if r.op == Op::Write { self.give_back(); }
            }
            if !ok { continue; }
            match self.begin(r.op, r.lba, r.n).and_then(|_| self.end(if r.op == Op::Flush { 60_000 } else { 10_000 })).and_then(|_| self.after(r)) { Ok(()) => { self.run = None; return Ok(()); } Err(x) => e = x }
            self.run = None;
        }
        Err(e)
    }
    /// Starting a card needs the first 512 bytes of the buffer: they are put
    /// aside in the last quarter of the page of descriptors.
    fn keep(&mut self) -> bool { unsafe { core::ptr::copy_nonoverlapping(self.mem, phys_to_virt(self.list).add(3072), 512); } true }
    fn give_back(&mut self) { unsafe { core::ptr::copy_nonoverlapping(phys_to_virt(self.list).add(3072), self.mem, 512); } }
    fn finish(&mut self) { while self.look() { crate::arch::smp::serve(); core::hint::spin_loop(); } }
    fn builtin(&self) -> bool { self.caps >> 30 & 3 == 1 || self.intel && EMMC.contains(&self.pci.device) }
    fn removed(&self) -> bool { !self.builtin() && self.r32(STATE) & 1 << 16 == 0 }

    /// Read into the buffer.
    fn read(&mut self, lba: u64, n: usize) -> bool {
        self.finish();
        let r = Run { op: Op::Read, lba, n, since: 0 };
        let mut e = self.begin(Op::Read, lba, n).and_then(|_| self.end(5000));
        self.run = None;
        if let Err(x) = e { e = self.again(r, x); }
        if let Err(x) = e { self.bad = Some((Op::Read, lba, n, x)); }
        e.is_ok()
    }
    fn stop(&mut self) {
        if self.off { return; }
        self.finish();
        if self.cache && self.begin(Op::Flush, 0, 0).is_ok() { self.finish(); }
        self.off = true;
        self.clock(0);
        self.power(false);
        crate::drivers::gpu::set_power(&self.pci, 3);
    }
    fn go(&mut self) {
        if !self.off { return; }
        self.off = false;
        if crate::drivers::gpu::power_state(&self.pci).unwrap_or(0) != 0 { crate::drivers::gpu::set_power(&self.pci, 0); }
        enable(&self.pci);
        if self.climb().is_err() { crate::klog!("mmc: the card does not come back"); self.gone = true; }
    }
    /// What happened since the last time, for the log.
    fn tell(&mut self) {
        for (i, what) in ["slow", "high speed", "HS200"].into_iter().enumerate() { if let Some(e) = self.fell[i].take() { crate::klog!("mmc: {} does not work here ({:x?})", what, e); } }
        if self.errors > self.told && (self.told == 0 || self.errors >= self.told * 2) { crate::klog!("mmc: {} transfer(s) had to be repeated", self.errors); self.told = self.errors; }
        if let Some((op, lba, n, e)) = self.bad.take() { crate::klog!("mmc: {} of block {} (+{}) failed: {:x?}", match op { Op::Read => "reading", Op::Write => "writing", Op::Flush => "emptying the cache" }, lba, n, e); }
    }
}

fn bad(e: u16) -> Bad { match e { _ if e & 0x000E != 0 || e & 0x0060 != 0 => Bad::Noise, _ if e & 1 != 0 => Bad::Silent, _ if e & 0x10 != 0 => Bad::Slow, _ if e & 0x100 != 0 => Bad::Noise, _ => Bad::Host(e) } }

pub struct MmcDisk { host: Arc<Mutex<Host>>, card: Card, mmc: bool }

impl Disk for MmcDisk {
    fn sector_size(&self) -> usize { 512 }
    fn sectors(&self) -> u64 { self.card.sectors }
    fn max_xfer(&self) -> usize { XFER }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> bool {
        let n = buf.len() / 512;
        if n == 0 || lba + n as u64 > self.card.sectors { return false; }
        let mut g = self.host.lock();
        let ok = g.read(lba, n);
        g.tell();
        if ok { buf[..n * 512].copy_from_slice(g.data(n * 512)); }
        ok
    }
    fn fetch(&mut self, lba: u64, bytes: usize, sink: &mut dyn FnMut(usize, &[u8])) -> bool {
        let n = bytes / 512;
        if n == 0 || lba + n as u64 > self.card.sectors { return false; }
        let mut g = self.host.lock();
        if g.off || g.gone { return false; }
        while g.glance() { crate::arch::smp::serve(); core::hint::spin_loop(); }
        if g.late.is_some() || g.bad.is_some() { return false; }
        // (what fails is left to `read`, which tries again)
        let e = g.begin(Op::Read, lba, n).and_then(|_| g.end(5000));
        g.run = None;
        if e.is_err() { g.errors += 1; g.reset(6); return false; }
        sink(0, g.data(bytes));
        true
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool { if !self.begin_write(lba, buf) { return false; } self.finish(); !self.failed() }
    fn begin_write(&mut self, lba: u64, buf: &[u8]) -> bool {
        let n = buf.len() / 512;
        if n == 0 || lba + n as u64 > self.card.sectors || self.card.ro { return false; }
        let mut g = self.host.lock();
        g.finish();
        g.data_mut(n * 512).copy_from_slice(&buf[..n * 512]);
        if let Err(e) = g.begin(Op::Write, lba, n) {
            let r = Run { op: Op::Write, lba, n, since: 0 };
            if let Err(e) = g.again(r, e) { g.bad = Some((Op::Write, lba, n, e)); g.failed = true; }
        }
        true
    }
    fn flush(&mut self) -> bool { self.begin_flush(); self.finish(); !self.failed() }
    fn begin_flush(&mut self) -> bool {
        let mut g = self.host.lock();
        g.finish();
        if !g.cache { return true; }
        if let Err(e) = g.begin(Op::Flush, 0, 0) {
            let r = Run { op: Op::Flush, lba: 0, n: 0, since: 0 };
            if let Err(e) = g.again(r, e) { g.bad = Some((Op::Flush, 0, 0, e)); g.failed = true; }
        }
        true
    }
    fn poll(&mut self) -> (bool, bool) { let mut g = self.host.lock(); let on = g.look(); let op = g.run.map(|r| r.op); (on && op == Some(Op::Write), on && op == Some(Op::Flush)) }
    fn room(&mut self) -> Option<bool> { Some(!self.host.lock().look()) }
    fn finish(&mut self) { self.host.lock().finish(); }
    fn failed(&mut self) -> bool { let mut g = self.host.lock(); g.tell(); core::mem::take(&mut g.failed) }
    fn suspend(&mut self) { self.host.lock().stop(); }
    fn resume(&mut self, _lost: bool) { self.host.lock().go(); }
    fn read_only(&self) -> bool { self.card.ro }
    fn model(&self) -> String { self.card.model.clone() }
    fn serial(&self) -> String { self.card.serial.clone() }
    fn kind(&self) -> &'static str { if self.mmc { "eMMC" } else { "SD" } }
}

/// Intel's controllers for a soldered eMMC (Bay Trail to Alder Lake-N): a card
/// is always there, whatever the wire that tells so says.
const EMMC: [u16; 17] = [0x0F14, 0x0F50, 0x2294, 0x5ACC, 0x1ACC, 0x0ACC, 0x31CC, 0x9D2B, 0x9DC4, 0x02C4, 0x34C4, 0x4B47, 0x4DC4, 0x51C4, 0x54C4, 0x7AC4, 0x4F47];

/// Card readers and the disk that is in each.
static SLOTS: Mutex<Vec<(Arc<Mutex<Host>>, Option<usize>)>> = Mutex::new(Vec::new());

pub fn probe() {
    let want = crate::cmdline_arg("mmc").unwrap_or("");
    if want == "off" { return; }
    let devs: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 0x08 && d.subclass == 0x05).cloned().collect();
    for d in devs {
        let Some(h) = attach(&d, match want { "slow" => Speed::Slow, "hs" => Speed::High, _ => Speed::Hs200 }) else { continue };
        let h = Arc::new(Mutex::new(h));
        let disk = if h.lock().removed() { crate::klog!("mmc {:02x}:{:02x}.{}: card reader, empty", d.bus, d.dev, d.func); None } else { insert(&h) };
        if !h.lock().builtin() { SLOTS.lock().push((h, disk)); }
    }
}

fn attach(d: &PciDevice, most: Speed) -> Option<Host> {
    if crate::drivers::gpu::power_state(d).unwrap_or(0) != 0 { crate::drivers::gpu::set_power(d, 0); }
    enable(d);
    let (base, io) = bar(d, 0);
    if io || base == 0 { crate::klog!("mmc {:02x}:{:02x}.{}: no registers", d.bus, d.dev, d.func); return None; }
    let io = map_mmio(base, 0x1000);
    let buf = pmm::take_run((XFER / 4096) as u64, (XFER / 4096) as u64, 0xFFFF_FFFF)?;
    let list = pmm::take_run(1, 1, 0xFFFF_FFFF)?;
    let mut h = Host { io, pci: *d, caps: 0, base: 0, intel: d.vendor == 0x8086, adma: false, buf, mem: phys_to_virt(buf), list, mmc: false, rca: 0, by_block: false, cache: false,
        speed: Speed::Slow, most, wide: false, tuned: 0, retune: 0, run: None, late: None, failed: false, bad: None, errors: 0, told: 0, fell: [None; 3], off: false, gone: false };
    h.caps = h.r32(CAPS) as u64 | (h.r32(CAPS + 4) as u64) << 32;
    let ver = h.r16(VER) & 0xFF;
    if h.caps as u32 == 0xFFFF_FFFF || h.caps as u32 == 0 { crate::klog!("mmc {:02x}:{:02x}.{}: the controller does not answer", d.bus, d.dev, d.func); return None; }
    let mhz = (h.caps >> 8 & if ver >= 2 { 0xFF } else { 0x3F }) as u32;
    h.base = if mhz == 0 { 200 } else { mhz } * 1_000_000;
    h.adma = h.caps & 1 << 19 != 0;
    if !h.adma && h.caps & 1 << 22 == 0 { crate::klog!("mmc {:02x}:{:02x}.{}: a controller without DMA", d.bus, d.dev, d.func); return None; }
    // how long the wires stay as they were tuned
    let n = h.caps >> 40 & 15;
    h.retune = if (1..=11).contains(&n) { (1u64 << (n - 1)) * 1_000_000 } else { 0 };
    crate::klog!("mmc {:02x}:{:02x}.{}: SD host controller {}.0 [{:04x}:{:04x}], {} MHz, {}", d.bus, d.dev, d.func, ver + 1, d.vendor, d.device, h.base / 1_000_000, if h.adma { "ADMA2" } else { "SDMA" });
    Some(h)
}

/// Start what is in a slot. Returns its disk.
fn insert(h: &Arc<Mutex<Host>>) -> Option<usize> {
    let mut g = h.lock();
    g.gone = false;
    let most = g.most;
    let card = match g.climb() {
        Ok(c) => c,
        Err(e) => { crate::klog!("mmc {:02x}:{:02x}.{}: no card that is understood ({:x?})", g.pci.bus, g.pci.dev, g.pci.func, e); g.clock(0); g.power(false); g.most = most; return None; }
    };
    if card.sectors == 0 { return None; }
    let mmc = g.mmc;
    g.tell();
    crate::klog!("mmc {:02x}:{:02x}.{}: {} {}, {} wires, {}{}", g.pci.bus, g.pci.dev, g.pci.func, if mmc { "eMMC" } else { "SD card" }, card.model, match g.r8(HC1) & 0x22 { 0 => 1, 2 => 4, _ => 8 },
        match g.speed { Speed::Hs200 => "HS200", Speed::High => "high speed", Speed::Slow => "slow" }, if g.cache { ", cache on" } else { "" });
    drop(g);
    let b = register_as(Box::new(MmcDisk { host: h.clone(), card, mmc }), Naming::Mmc);
    super::info(b).map(|i| i.disk)
}

fn nap(ms: u64) { static C: u8 = 0; crate::kthread::ksleep(&C as *const u8 as usize, ms, false); }

/// Card readers are looked at once a second: cards come and go.
pub fn watch() {
    if SLOTS.lock().is_empty() { return; }
    crate::kthread::spawn("mmc", || loop {
        nap(1000);
        let n = SLOTS.lock().len();
        for i in 0..n {
            let (h, disk) = { let g = SLOTS.lock(); (g[i].0.clone(), g[i].1) };
            let out = { let g = h.lock(); if g.off { continue; } g.removed() };
            match (disk, out) {
                (Some(d), true) => {
                    { let mut g = h.lock(); g.gone = true; g.w16(INT, 0xC0); }
                    crate::fs::volume::device_gone(&super::blocks_of(d));
                    super::remove_disk(d);
                    SLOTS.lock()[i].1 = None;
                }
                (None, false) => {
                    nap(250); // (until it is all the way in)
                    let d = insert(&h);
                    if let Some(d) = d {
                        super::scan_partitions(d);
                        if crate::cmdline_arg("noautomount").is_none() { for b in super::volumes_of(d) { crate::fs::volume::automount(b); } }
                    }
                    SLOTS.lock()[i].1 = d.or(Some(usize::MAX));
                }
                _ => {}
            }
        }
    });
}
