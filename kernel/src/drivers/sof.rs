//! Digital microphones behind Intel's audio DSP (cAVS 1.8 to 2.5: Cannon Lake
//! to Raptor Lake).
//!
//! On most laptops since 2018 the microphones of the lid are not wired to the
//! HD Audio codec: they are PDM microphones connected to a DSP inside the
//! sound controller, which needs a firmware to give their samples. This module
//! loads the Sound Open Firmware (package `sof-firmware`) and asks it for the
//! smallest pipeline there is:
//!
//!   DMIC interface -> buffer -> host DMA -> our ring -> 16-bit samples
//!
//! The microphones are quiet and have a DC offset, so the conversion from the
//! DSP's 32-bit samples removes the offset and adds 20 dB.
//!
//! Written from the interface headers of the Sound Open Firmware project
//! (BSD-3-Clause, (c) Intel Corporation: src/include/ipc/*.h, IPC version 3)
//! and Intel's description of the HD Audio extended capabilities.
//!
//! How many microphones there are comes from the ACPI table NHLT;
//! `snd.dmic=N` on the kernel command line overrides it (0: never use them).
use super::pci::{self, PciDevice};
use super::sound::Mics;
use crate::mm::{phys_to_virt, pmm};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

// HD Audio registers used here (offsets from BAR 0)
const LLCH: usize = 0x14;
const SD_STS: usize = 0x03; const SD_LPIB: usize = 0x04; const SD_CBL: usize = 0x08; const SD_LVI: usize = 0x0C;
const SD_FMT: usize = 0x12; const SD_BDPL: usize = 0x18; const SD_BDPU: usize = 0x1C;
const EM2: usize = 0x1030; const EM2_L1SEN: u32 = 1 << 13;
const LTRP: usize = 0x1048;
const DPIB: usize = 0x1084; // + 0x20 * stream
// extended capabilities
const CAP_PP: u32 = 3; const CAP_SPIB: u32 = 4;
const PPCTL: usize = 4; const GPROCEN: u32 = 1 << 30;
// PCI configuration
const PGCTL: u8 = 0x44; const PGCTL_ADSPPGD: u32 = 1 << 2;
const CGCTL: u8 = 0x48; const CGCTL_ADSPDCGE: u32 = 1 << 1; const CGCTL_MISCBDCGE: u32 = 1 << 6;
// DSP registers (offsets from BAR 4)
const ADSPCS: usize = 0x04; // core reset (0), stall (8), power request (16), power state (24)
const HIPCTDR: usize = 0xC0; const HIPCTDA: usize = 0xC4; const HIPCTDD: usize = 0xC8; // DSP -> host
const HIPCIDR: usize = 0xD0; const HIPCIDA: usize = 0xD4; // host -> DSP
const HIPCCTL: usize = 0xE8;
const BUSY: u32 = 1 << 31; const DONE: u32 = 1 << 31;
const ROM_STATUS: usize = 0x80000; const ROM_ERROR: usize = 0x80004;
const ST_INIT_DONE: u32 = 1; const ST_FW_ENTERED: u32 = 5;
fn window(id: u32) -> usize { 0x80000 + id as usize * 0x20000 }

// messages (IPC version 3)
const FW_READY: u32 = 0x7000_0000;
const PIPE_NEW: u32 = 0x3010_0000; const PIPE_COMPLETE: u32 = 0x3013_0000;
const COMP_NEW: u32 = 0x3001_0000; const COMP_CONNECT: u32 = 0x3003_0000; const BUFFER_NEW: u32 = 0x3020_0000;
const DAI_CONFIG: u32 = 0x8001_0000;
const PCM_PARAMS: u32 = 0x6001_0000; const PCM_FREE: u32 = 0x6003_0000; const TRIG_START: u32 = 0x6004_0000; const TRIG_STOP: u32 = 0x6005_0000;
const COMP_HOST: u32 = 1; const COMP_DAI: u32 = 2; const COMP_BUFFER: u32 = 12;
const CAPTURE: u32 = 1; const S32_LE: u32 = 2; const DAI_DMIC: u32 = 2;
// the identifiers of our objects in the DSP
const ID_HOST: u32 = 1; const ID_BUF: u32 = 2; const ID_DAI: u32 = 3; const ID_PIPE: u32 = 4;

/// the ring the DSP writes: 8192 frames of two 32-bit samples (170 ms)
const PAGES: usize = 16;
const RING: usize = PAGES * 4096;

struct Chip { ids: &'static [u16], fw: &'static str, cores: u32, iccmax: bool }
const CHIPS: &[Chip] = &[
    Chip { ids: &[0x9DC8], fw: "cnl", cores: 0xF, iccmax: false },
    Chip { ids: &[0xA348], fw: "cfl", cores: 0xF, iccmax: false },
    Chip { ids: &[0x02C8, 0x06C8, 0xA3F0], fw: "cml", cores: 0xF, iccmax: false },
    Chip { ids: &[0x34C8, 0x38C8, 0x3DC8], fw: "icl", cores: 0xF, iccmax: true },
    Chip { ids: &[0x4DC8], fw: "jsl", cores: 0x3, iccmax: true },
    Chip { ids: &[0x4B55, 0x4B58], fw: "ehl", cores: 1, iccmax: true },
    Chip { ids: &[0xA0C8], fw: "tgl", cores: 1, iccmax: true },
    Chip { ids: &[0x43C8], fw: "tgl-h", cores: 1, iccmax: true },
    Chip { ids: &[0x7AD0], fw: "adl-s", cores: 1, iccmax: true },
    Chip { ids: &[0x7A50], fw: "rpl-s", cores: 1, iccmax: true },
    Chip { ids: &[0x51C8, 0x51C9, 0x51CC, 0x51CD, 0x490D], fw: "adl", cores: 1, iccmax: true },
    Chip { ids: &[0x54C8], fw: "adl-n", cores: 1, iccmax: true },
    Chip { ids: &[0x51CA, 0x51CB, 0x51CE, 0x51CF], fw: "rpl", cores: 1, iccmax: true },
];

pub struct Sof {
    hda: usize, dsp: usize, pp: usize, spib: usize, pci: PciDevice,
    /// stream numbers: input `rx` for the microphones, output `tx` for the firmware
    iss: usize, rx: usize, tx: usize,
    fw: &'static str, cores: u32, iccmax: bool,
    pub mics: u32,
    up: bool, booted: bool, built: bool, params: bool, running: bool,
    /// host -> DSP and DSP -> host mailboxes
    down: usize, upbox: usize,
    bdl: u64, ring: Vec<u64>,
    /// read position in the ring (bytes), DC estimate of each channel
    rd: usize, dc: [i64; 2],
    /// when the last sample arrived
    moved: u64,
    pub version: String, pub log: String,
    /// after an error: when to try again
    retry_at: u64, failures: u32,
}

/// a message under construction
struct Msg(Vec<u8>);
impl Msg {
    fn new(cmd: u32) -> Msg { let mut m = Msg(Vec::with_capacity(224)); m.w(0).w(cmd); m }
    fn w(&mut self, v: u32) -> &mut Msg { self.0.extend_from_slice(&v.to_le_bytes()); self }
    fn h(&mut self, v: u16) -> &mut Msg { self.0.extend_from_slice(&v.to_le_bytes()); self }
    fn z(&mut self, bytes: usize) -> &mut Msg { let n = self.0.len() + bytes; self.0.resize(n, 0); self }
    /// struct sof_ipc_comp after its header
    fn comp(cmd: u32, id: u32, kind: u32) -> Msg { let mut m = Msg::new(cmd); m.w(id).w(kind).w(1).w(0).w(0); m }
    /// struct sof_ipc_comp_config
    fn config(&mut self, sink: u32, source: u32) -> &mut Msg { self.w(36).w(0).w(sink).w(source).w(0).w(S32_LE).w(0).z(8) }
    fn done(&mut self) -> &[u8] { let n = self.0.len() as u32; self.0[..4].copy_from_slice(&n.to_le_bytes()); &self.0 }
}

fn now() -> u64 { crate::arch::pit::uptime_us() }
fn le32(b: &[u8], o: usize) -> u32 { b.get(o..o + 4).map_or(0, |s| u32::from_le_bytes([s[0], s[1], s[2], s[3]])) }
fn le16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]])) }

/// Microphones listed by the ACPI table NHLT (0: none, or no table)
fn nhlt_mics() -> u32 {
    let mut n = 0;
    while let Some(p) = super::acpi::table(n) {
        n += 1;
        let head = unsafe { core::slice::from_raw_parts(p, 36) };
        if &head[..4] != b"NHLT" { continue; }
        let len = (le32(head, 4) as usize).min(1 << 20);
        if len < 37 { continue; }
        return nhlt_parse(unsafe { core::slice::from_raw_parts(p, len) });
    }
    0
}

fn nhlt_parse(t: &[u8]) -> u32 {
    let mut o = 37;
    let mut best = 0;
    for _ in 0..t[36] {
        let len = le32(t, o) as usize;
        if len < 23 || o + len > t.len() { break; }
        let e = &t[o..o + len];
        o += len;
        // link type 2: PDM; direction 1: capture
        if e[4] != 2 || e[17] != 1 { continue; }
        let caps = le32(e, 19) as usize;
        let Some(c) = e.get(23..23 + caps) else { continue };
        let mut mics = 0;
        if caps >= 3 && c[1] == 1 {
            mics = match c[2] & 0xF { 0xA | 0xB => 2, 0xC..=0xE => 4, 0xF => c.get(3).map_or(0, |v| *v as u32), _ => 0 };
        }
        if mics == 0 {
            // no array description: the channels of the widest format
            let mut f = 23 + caps;
            let count = e.get(f).copied().unwrap_or(0);
            f += 1;
            for _ in 0..count {
                if f + 44 > e.len() { break; }
                mics = mics.max(le16(e, f + 2) as u32);
                f += 44 + le32(e, f + 40) as usize;
            }
        }
        best = best.max(mics.min(8));
    }
    best
}

impl Sof {
    fn r(&self, o: usize) -> u32 { unsafe { core::ptr::read_volatile((self.dsp + o) as *const u32) } }
    fn w(&self, o: usize, v: u32) { unsafe { core::ptr::write_volatile((self.dsp + o) as *mut u32, v) } }
    fn h32(&self, o: usize) -> u32 { unsafe { crate::arch::cpu::mmio_read((self.hda + o) as *const u32) } }
    fn hw32(&self, o: usize, v: u32) { unsafe { crate::arch::cpu::mmio_write((self.hda + o) as *mut u32, v) } }
    fn h8(&self, o: usize) -> u8 { unsafe { crate::arch::cpu::mmio_read((self.hda + o) as *const u8) } }
    fn hw8(&self, o: usize, v: u8) { unsafe { crate::arch::cpu::mmio_write((self.hda + o) as *mut u8, v) } }
    fn hw16(&self, o: usize, v: u16) { unsafe { crate::arch::cpu::mmio_write((self.hda + o) as *mut u16, v) } }

    fn wait(&self, us: u64, f: impl Fn(&Sof) -> bool) -> bool {
        let end = now() + us;
        loop {
            if f(self) { return true; }
            if now() > end { return f(self); }
            core::hint::spin_loop();
        }
    }

    /// Is there a DSP we know, with microphones? (No firmware is needed yet:
    /// it is loaded when the microphone is first used.)
    pub fn detect(hda: usize, d: PciDevice, iss: usize, oss: usize, log: &mut String) -> Option<Sof> {
        if d.vendor != 0x8086 { return None; }
        let chip = CHIPS.iter().find(|c| c.ids.contains(&d.device));
        let mics = match crate::cmdline_arg("snd.dmic").and_then(|v| v.parse::<u32>().ok()) { Some(n) => n, None => nhlt_mics() };
        let Some(chip) = chip else {
            if mics > 0 { let _ = writeln!(log, "digital microphones: {}, behind a DSP without a driver here ({:04x})", mics, d.device); }
            return None;
        };
        if mics == 0 { let _ = writeln!(log, "digital microphones: none"); return None; }
        let (mut pp, mut spib) = (0, 0);
        let mut o = unsafe { core::ptr::read_volatile((hda + LLCH) as *const u16) } as usize;
        for _ in 0..10 {
            if o == 0 || o >= 0x3FF0 { break; }
            let c = unsafe { core::ptr::read_volatile((hda + o) as *const u32) };
            if c == u32::MAX { break; }
            match (c >> 16) & 0xFFF { CAP_PP => pp = hda + o, CAP_SPIB => spib = hda + o, _ => {} }
            o = (c & 0xFFFF) as usize;
        }
        let lo = pci::read32(d.bus, d.dev, d.func, 0x20);
        let mut phys = (lo & !0xF) as u64;
        if lo & 6 == 4 { phys |= (pci::read32(d.bus, d.dev, d.func, 0x24) as u64) << 32; }
        if pp == 0 || spib == 0 || phys == 0 || iss < 3 || oss < 2 {
            let _ = writeln!(log, "digital microphones: {}, but the DSP is off in the firmware setup (capabilities {}/{}, BAR {:#x})", mics, pp != 0, spib != 0, phys);
            return None;
        }
        crate::mm::paging::map_phys(phys, 0x10_0000, true);
        let _ = writeln!(log, "digital microphones: {}, DSP firmware sof-{}.ri", mics, chip.fw);
        Some(Sof { hda, dsp: phys_to_virt(phys) as usize, pp, spib, pci: d, iss, rx: 2, tx: 1, fw: chip.fw, cores: chip.cores, iccmax: chip.iccmax, mics,
            up: false, booted: false, built: false, params: false, running: false, down: window(1), upbox: window(0) + 0x1000,
            bdl: 0, ring: Vec::new(), rd: 0, dc: [0; 2], moved: 0, version: String::new(), log: String::new(), retry_at: 0, failures: 0 })
    }

    fn cfg(&self, reg: u8, clear: u32, set: u32) {
        let d = &self.pci;
        pci::write32(d.bus, d.dev, d.func, reg, pci::read32(d.bus, d.dev, d.func, reg) & !clear | set);
    }

    /// the audio DSP may (true) or may not lose its clocks and power when idle
    fn gating(&self, on: bool) {
        if on {
            self.cfg(CGCTL, 0, CGCTL_ADSPDCGE | CGCTL_MISCBDCGE); self.cfg(PGCTL, PGCTL_ADSPPGD, 0);
        } else {
            self.cfg(CGCTL, CGCTL_ADSPDCGE | CGCTL_MISCBDCGE, 0); self.cfg(PGCTL, 0, PGCTL_ADSPPGD);
            self.hw32(EM2, self.h32(EM2) & !EM2_L1SEN);
        }
    }

    // ---- streams: `n` counts the input streams first, then the output ones

    fn sd(&self, n: usize) -> usize { 0x80 + 0x20 * n }
    fn decouple(&self, n: usize, on: bool) {
        let p = (self.pp + PPCTL) as *mut u32;
        unsafe { let v = core::ptr::read_volatile(p); core::ptr::write_volatile(p, if on { v | GPROCEN | 1 << n } else { v & !(1 << n) }); }
    }
    fn sd_run(&self, n: usize, on: bool) -> bool {
        let o = self.sd(n);
        let v = self.h8(o);
        self.hw8(o, if on { v | 2 } else { v & !2 });
        self.wait(10_000, |s| (s.h8(o) & 2 != 0) == on)
    }
    fn sd_setup(&self, n: usize, pages: &[u64], bytes: usize, fmt: u16, tag: u8) -> bool {
        let o = self.sd(n);
        self.decouple(n, true);
        self.sd_run(n, false);
        self.hw8(o + SD_STS, 0x1C);
        self.hw8(o, self.h8(o) | 1);
        if !self.wait(10_000, |s| s.h8(o) & 1 != 0) { return false; }
        self.hw8(o, self.h8(o) & !1);
        crate::drivers::net::spin_ms(1);
        if !self.wait(10_000, |s| s.h8(o) & 1 == 0) { return false; }
        self.hw8(o + SD_STS, 0x1C);
        let bdl = phys_to_virt(self.bdl) as *mut u32;
        let count = bytes.div_ceil(4096);
        for i in 0..count {
            let len = (bytes - i * 4096).min(4096);
            for (k, v) in [pages[i] as u32, (pages[i] >> 32) as u32, len as u32, 0].into_iter().enumerate() {
                unsafe { core::ptr::write_volatile(bdl.add(i * 4 + k), v); }
            }
        }
        self.hw8(o + 2, (self.h8(o + 2) & 0x0F) | tag << 4);
        self.hw32(o + SD_CBL, bytes as u32);
        self.hw16(o + SD_FMT, fmt);
        self.hw16(o + SD_LVI, (count - 1) as u16);
        self.hw32(o + SD_BDPL, self.bdl as u32);
        self.hw32(o + SD_BDPU, (self.bdl >> 32) as u32);
        true
    }
    fn sd_clear(&self, n: usize) {
        let o = self.sd(n);
        self.sd_run(n, false);
        self.hw32(o + SD_BDPL, 0); self.hw32(o + SD_BDPU, 0);
        self.decouple(n, false);
    }

    // ---- the DSP

    fn cs(&self, clear: u32, set: u32) { self.w(ADSPCS, self.r(ADSPCS) & !clear | set); }
    fn power_down(&self, cores: u32) {
        self.cs(0, cores << 8);
        self.cs(0, cores);
        self.wait(50_000, |s| s.r(ADSPCS) & cores == cores);
        self.cs(cores << 16, 0);
        self.wait(50_000, |s| s.r(ADSPCS) & cores << 24 == 0);
    }

    fn status(&self) -> String { format!("ROM status {:#x}, error {:#x}, cores {:#x}", self.r(ROM_STATUS), self.r(ROM_ERROR), self.r(ADSPCS)) }

    /// Power the first core up and let its ROM take the firmware
    fn start_rom(&self) -> Result<(), String> {
        let all = self.cores;
        self.cs(0, all << 16);
        if !self.wait(50_000, |s| s.r(ADSPCS) & all << 24 == all << 24) { return Err(format!("the DSP does not power up ({})", self.status())); }
        // "purge the firmware, load the new one through this output stream"
        self.w(HIPCIDR, BUSY | 0x0100_0000 | 0x4000 | (self.tx as u32) << 9);
        self.cs(1, 0);
        self.wait(50_000, |s| s.r(ADSPCS) & 1 == 0);
        self.cs(1 << 8, 0);
        if !self.wait(500_000, |s| s.r(HIPCIDA) & DONE != 0) { return Err(format!("the DSP's ROM does not answer ({})", self.status())); }
        self.w(HIPCIDA, self.r(HIPCIDA) | DONE);
        if all & !1 != 0 { self.power_down(all & !1); }
        if !self.wait(300_000, |s| s.r(ROM_STATUS) & 0xFF_FFFF == ST_INIT_DONE) { return Err(format!("the DSP's ROM is not ready ({})", self.status())); }
        Ok(())
    }

    fn boot(&mut self) -> Result<(), String> {
        let name = format!("intel/sof/sof-{}.ri", self.fw);
        let file = super::firmware::load(&name).map_err(|_| format!("{} is missing: install the package sof-firmware", name))?;
        super::firmware::release(&name);
        // the "extended manifest" before the image: version, mailboxes
        let mut image = &file[..];
        if le32(&file, 0) == 0x6E61_4D58 {
            let (full, mut o) = (le32(&file, 4) as usize, le32(&file, 8) as usize);
            if full >= file.len() { return Err(format!("{} is damaged", name)); }
            while o + 8 <= full {
                let (kind, len) = (le32(&file, o), le32(&file, o + 4) as usize);
                if len < 8 || o + len > full { break; }
                let e = &file[o..o + len];
                match kind {
                    0 => self.version = format!("{}.{}.{} (interface {}.{})", le16(e, 12), le16(e, 14), le16(e, 16), le32(e, 48) >> 24, le32(e, 48) >> 12 & 0xFFF),
                    1 => for i in 0..(le32(e, 20) as usize).min(16) {
                        let q = 24 + i * 24;
                        let at = window(le32(e, q + 8).min(3)) + (le32(e, q + 20) as usize & 0x1FFFF);
                        match le32(e, q + 4) { 0 => self.down = at, 1 => self.upbox = at, _ => {} }
                    },
                    _ => {}
                }
                o += len;
            }
            image = &file[full..];
        }
        if image.len() < 4096 || image.len() > 1 << 20 { return Err(format!("{} has an impossible size", name)); }
        if self.bdl == 0 { self.bdl = pmm::alloc_zeroed().ok_or("out of memory")?; }
        while self.ring.len() < PAGES { self.ring.push(pmm::alloc_zeroed().ok_or("out of memory")?); }
        let mut pages: Vec<u64> = Vec::new();
        for part in image.chunks(4096) {
            let Some(p) = pmm::alloc_zeroed() else { for p in pages { pmm::free(p); } return Err(String::from("out of memory")); };
            unsafe { core::ptr::copy_nonoverlapping(part.as_ptr(), phys_to_virt(p), part.len()); }
            pages.push(p);
        }
        self.gating(false);
        let mut res = Ok(());
        for _ in 0..2 {
            res = self.boot_once(&pages, image.len());
            if res.is_ok() { break; }
            self.power_down(self.cores);
        }
        self.gating(true);
        for p in pages { pmm::free(p); }
        res?;
        self.up = true; self.booted = true; self.built = false; self.params = false; self.running = false;
        Ok(())
    }

    fn boot_once(&self, pages: &[u64], bytes: usize) -> Result<(), String> {
        let n = self.iss + self.tx;
        let bit = 1u32 << n;
        self.power_down(self.cores);
        // (a DSP that crashed leaves its last message behind)
        self.ack();
        self.w(HIPCIDA, self.r(HIPCIDA) | DONE);
        self.w(HIPCCTL, 0);
        if !self.sd_setup(n, pages, bytes, 0x40, self.tx as u8 + 1) { return Err(String::from("the firmware stream does not reset")); }
        // tell the controller how much of the buffer is valid
        let spib = |o: usize, clear: u32, v: u32| unsafe { let p = (self.spib + o) as *mut u32; core::ptr::write_volatile(p, core::ptr::read_volatile(p) & clear | v) };
        spib(4, !0, bit);
        spib(8 + 8 * n, 0, bytes as u32);
        // Tiger Lake and later want the memory path awake while the firmware
        // starts: a dummy input stream and a longer latency guard band
        let guard = self.h8(LTRP);
        if self.iccmax {
            self.decouple(self.rx, true);
            self.hw8(LTRP, guard & !0x3F | 95 & 0x3F);
            self.sd_run(self.rx, true);
        }
        let r = self.start_rom().and_then(|_| {
            self.sd_run(n, true);
            // (bit 31: the ROM halted)
            let up = |s: &Sof| s.r(ROM_STATUS) & 0xFF_FFFF == ST_FW_ENTERED || s.r(HIPCTDR) & BUSY != 0;
            self.wait(1_000_000, |s| up(s) || s.r(ROM_STATUS) & 1 << 31 != 0);
            if !up(self) { return Err(format!("the firmware does not start ({})", self.status())); }
            if !self.wait(1_000_000, |s| s.r(HIPCTDR) & BUSY != 0) { return Err(format!("the firmware is silent ({})", self.status())); }
            let cmd = self.r(self.upbox + 4);
            self.ack();
            if cmd != FW_READY { return Err(format!("the firmware's first message is {:#x}", cmd)); }
            Ok(())
        });
        if self.iccmax { self.sd_clear(self.rx); self.hw8(LTRP, guard); }
        self.sd_clear(n);
        spib(4, !bit, 0);
        spib(8 + 8 * n, 0, 0);
        r
    }

    /// Take a message of the DSP (positions, traces: nothing we need)
    fn ack(&self) {
        self.w(HIPCTDR, self.r(HIPCTDR) | BUSY);
        self.w(HIPCTDA, self.r(HIPCTDA) | DONE);
    }

    /// Send a message and wait for the answer
    fn send(&mut self, what: &str, m: &mut Msg, us: u64) -> Result<(), String> {
        let b = m.done();
        for (i, c) in b.chunks(4).enumerate() { self.w(self.down + i * 4, le32(c, 0)); }
        self.w(HIPCIDR, BUSY);
        let end = now() + us;
        loop {
            let t = self.r(HIPCTDR);
            if t & BUSY != 0 {
                if t & 0x7FFF_F000 == 0x0DEA_D000 {
                    self.up = false;
                    return Err(format!("the firmware crashed at \"{}\" ({:#x}, {:#x})", what, t, self.r(HIPCTDD)));
                }
                self.ack();
            }
            if self.r(HIPCIDA) & DONE != 0 { break; }
            if now() > end { self.up = false; return Err(format!("no answer to \"{}\" ({})", what, self.status())); }
            core::hint::spin_loop();
        }
        let err = self.r(self.down + 8) as i32;
        self.w(HIPCIDA, self.r(HIPCIDA) | DONE);
        if err < 0 { return Err(format!("\"{}\" refused with error {}", what, err)); }
        Ok(())
    }

    fn build(&mut self) -> Result<(), String> {
        const T: u64 = 500_000;
        // a pipeline run every millisecond by the DSP's timer
        let mut m = Msg::new(PIPE_NEW);
        m.w(ID_PIPE).w(1).w(ID_DAI).w(0).w(1000).w(0).w(0).w(0).w(0).w(1);
        self.send("new pipeline", &mut m, T)?;
        let mut m = Msg::comp(COMP_NEW, ID_HOST, COMP_HOST);
        m.config(0, 2).w(CAPTURE).w(0).w(0);
        self.send("host component", &mut m, T)?;
        // two periods of 48 frames; memory: RAM, DMA, cached, high performance
        let mut m = Msg::comp(BUFFER_NEW, ID_BUF, COMP_BUFFER);
        m.w(2 * 48 * 8).w(1 | 1 << 5 | 1 << 6 | 1 << 4).w(0).w(0);
        self.send("buffer", &mut m, T)?;
        let mut m = Msg::comp(COMP_NEW, ID_DAI, COMP_DAI);
        m.config(2, 0).w(CAPTURE).w(0).w(DAI_DMIC).w(0);
        self.send("microphone component", &mut m, T)?;
        // microphone clock 2.4 to 4.8 MHz, 48 kHz, 32 bits; the two
        // microphones of the first PDM controller; 200 ms of fade-in
        let mut m = Msg::new(DAI_CONFIG);
        m.w(DAI_DMIC).w(0).w(0).z(32);
        m.w(0).w(1).w(2_400_000).w(4_800_000).w(48000).w(0).h(32).h(0).h(40).h(60).w(1).w(400).w(0).w(200).z(20);
        m.w(0).h(0).h(1).h(1).h(0).h(0).h(0).h(0).z(6);
        for id in 1..4 { m.w(0).h(id).z(18); }
        self.send("microphone setup", &mut m, T)?;
        for (a, b) in [(ID_DAI, ID_BUF), (ID_BUF, ID_HOST)] { self.send("connection", Msg::new(COMP_CONNECT).w(a).w(b), T)?; }
        self.send("pipeline complete", Msg::new(PIPE_COMPLETE).w(ID_PIPE), T)?;
        self.built = true;
        Ok(())
    }

    /// Where the DMA is, a little behind so that its data has arrived
    fn pos(&self) -> usize {
        let d = self.h32(DPIB + 0x20 * self.rx) as usize;
        let d = if d != 0 { d } else { self.h32(self.sd(self.rx) + SD_LPIB) as usize };
        d % RING & !63
    }

    fn try_prepare(&mut self) -> Result<(), String> {
        const T: u64 = 500_000;
        if !self.up { self.boot()?; }
        if !self.built { self.build()?; }
        self.stop(T);
        if self.params { self.params = false; self.send("free", Msg::new(PCM_FREE).w(ID_HOST), T)?; }
        self.hw32(EM2, self.h32(EM2) & !EM2_L1SEN);
        let ring = core::mem::take(&mut self.ring);
        // 48 kHz, two channels of 32 bits
        let ok = self.sd_setup(self.rx, &ring, RING, 0x41, self.rx as u8 + 1);
        self.ring = ring;
        if !ok { return Err(String::from("the input stream does not reset")); }
        let mut m = Msg::new(PCM_PARAMS);
        m.w(ID_HOST).w(0).z(8);
        m.w(84).w(28).w(0).w(PAGES as u32).w(RING as u32).z(12);
        m.w(CAPTURE).w(S32_LE).w(0).w(48000);
        m.h(self.rx as u16 + 1).h(2).h(4).h(4).w(4096).h(1).z(2).h(0).z(2);
        for c in 0..8 { m.h(c); }
        self.send("stream parameters", &mut m, T)?;
        self.params = true;
        self.rd = 0; self.dc = [0; 2];
        Ok(())
    }

}

/// A sample of a microphone without its DC offset (what is below 30 Hz) and `times` as
/// loud, in 16 bits. `dc`: the offset so far.
pub fn level(dc: &mut i64, s: i32, times: i64) -> u16 {
    let x = (s as i64) << 8;
    *dc += (x - *dc) >> 8;
    (((x - *dc) * times) >> 24).clamp(-32768, 32767) as i16 as u16
}

impl Mics for Sof {
    /// (this boots the DSP the first time)
    fn prepare(&mut self) -> bool {
        // do not try a broken DSP again at every click of a mixer
        if now() < self.retry_at { return false; }
        let (was, t) = (self.up, now());
        let mut r = self.try_prepare();
        // a DSP that ran and then died is started again, once
        if r.is_err() && self.booted { self.power_down(self.cores); self.up = false; self.booted = false; r = self.try_prepare(); }
        match r {
            Ok(()) => {
                self.retry_at = 0; self.failures = 0;
                if !was {
                    crate::klog!("sound: digital microphones ready, firmware {} in {} ms", self.version, (now() - t) / 1000);
                    self.log = format!("DSP firmware {}: running\n", self.version);
                }
                true
            }
            Err(e) => {
                crate::klog!("sound: digital microphones: {}", e);
                self.log = format!("DSP: {}\n", e);
                self.up = false; self.booted = false;
                // the package may be installed meanwhile; hardware that fails
                // costs time at every attempt, so it gets fewer and fewer
                if e.contains("is missing") { self.retry_at = now() + 3_000_000; } else {
                    self.failures += 1;
                    self.retry_at = now() + (10_000_000 << self.failures.min(8));
                }
                false
            }
        }
    }

    fn start(&mut self) {
        if !self.up || self.running { return; }
        self.sd_run(self.rx, true);
        self.running = true;
        self.moved = now();
        if let Err(e) = self.send("start", Msg::new(TRIG_START).w(ID_HOST), 100_000) { crate::klog!("sound: digital microphones: {}", e); }
    }

    /// (also from the timer: the answer normally takes microseconds)
    fn stop(&mut self, us: u64) {
        if !self.running { return; }
        self.running = false;
        if self.up { if let Err(e) = self.send("stop", Msg::new(TRIG_STOP).w(ID_HOST), us) { crate::klog!("sound: digital microphones: {}", e); } }
        self.sd_run(self.rx, false);
        self.hw32(EM2, self.h32(EM2) | EM2_L1SEN);
    }

    /// The DSP lost its state (the machine slept)
    fn forget(&mut self) { self.up = false; self.booted = false; self.running = false; self.retry_at = 0; }

    /// Running, but nothing has arrived for half a second: the DSP died
    fn stalled(&self) -> bool { self.running && now() > self.moved + 500_000 }

    fn skip(&mut self) { self.rd = self.pos(); self.moved = now(); }

    /// Hand every new frame to `out`, as two 16-bit samples
    fn pull(&mut self, out: &mut dyn FnMut(u64, u32)) -> u64 {
        let end = self.pos();
        let mut n = 0;
        while self.rd != end {
            let p = unsafe { phys_to_virt(self.ring[self.rd / 4096]).add(self.rd % 4096) as *const [i32; 2] };
            let s = unsafe { core::ptr::read_volatile(p) };
            let mut f = [0u16; 2];
            for c in 0..2 {
                f[c] = level(&mut self.dc[c], s[c], 10);
            }
            if self.mics == 1 { f[1] = f[0]; }
            out(n, f[0] as u32 | (f[1] as u32) << 16);
            n += 1;
            self.rd = (self.rd + 8) % RING;
        }
        if n > 0 { self.moved = now(); }
        n
    }
    fn says(&self) -> String { self.log.clone() }
}
