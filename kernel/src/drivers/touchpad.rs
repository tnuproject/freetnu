//! I2C HID touchpads (and other HID-over-I2C pointers) on the Intel LPSS
//! I2C controllers (Synopsys DesignWare), as found in most laptops since
//! Skylake.
//!
//! - the device comes from the ACPI namespace (PNP0C50 / ACPI0C50): its _CRS
//!   gives the I2C address, speed and controller; _DSM gives the HID
//!   descriptor register; the controller's FMCN/SSCN methods give bus timings
//! - Windows Precision Touchpads are switched to multitouch mode (Input Mode
//!   feature = 3) and reported as a Linux multitouch device (type B slots,
//!   /dev/input/event3) so libinput does tapping, scrolling, gestures and
//!   palm rejection exactly as on Linux
//! - other HID pointers (or a touchpad that refuses the switch) are read as a
//!   mouse and feed /dev/input/event1
//!
//! A thread owns the pad: a transfer takes a millisecond, which it spends
//! asleep. It reads when the pad raises its interrupt, if ACPI gives that as a
//! number (Interrupt in _CRS). A line of the GPIO controller (GpioInt) is not
//! driven, and a line that never fires is not trusted: then the input register
//! is read by the clock, every 8 ms while a finger is down and every 25 ms
//! otherwise. Precision Touchpad reports carry a scan time, so a report read
//! twice is recognised and dropped.
//!
//! A pad that does not answer is tried again for a minute, on a slower bus
//! too, and then those that the firmware calls absent.
//!
//! Diagnostics: /proc/driver/touchpad
use super::aml::{self, buf, int};
use super::input::{self, MT_SLOTS};
use super::pci::{self, PciDevice};
use super::aml::{Object, WrappedObject};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicU8, Ordering};
use spin::Mutex;

/// Wait without holding anybody up.
fn pause(ms: u64) {
    if crate::kthread::can_sleep() { crate::kthread::ksleep(&PAUSE as *const _ as usize, ms.max(1), false); } else { crate::drivers::net::spin_ms(ms); }
}
static PAUSE: u8 = 0;

// ------------------------------------------------------------------ DesignWare I2C

const IC_CON: usize = 0x00; const IC_TAR: usize = 0x04; const IC_DATA_CMD: usize = 0x10;
const IC_SS_SCL_HCNT: usize = 0x14; const IC_SS_SCL_LCNT: usize = 0x18; const IC_FS_SCL_HCNT: usize = 0x1C; const IC_FS_SCL_LCNT: usize = 0x20;
const IC_INTR_MASK: usize = 0x30; const IC_RAW_INTR_STAT: usize = 0x34; const IC_RX_TL: usize = 0x38; const IC_TX_TL: usize = 0x3C;
const IC_CLR_INTR: usize = 0x40; const IC_CLR_TX_ABRT: usize = 0x54; const IC_CLR_STOP_DET: usize = 0x60; const IC_ENABLE: usize = 0x6C;
const IC_STATUS: usize = 0x70; const IC_TXFLR: usize = 0x74; const IC_RXFLR: usize = 0x78; const IC_SDA_HOLD: usize = 0x7C;
const IC_TX_ABRT_SOURCE: usize = 0x80; const IC_ENABLE_STATUS: usize = 0x9C; const IC_COMP_PARAM_1: usize = 0xF4; const IC_COMP_TYPE: usize = 0xFC;
const LPSS_RESETS: usize = 0x204;

struct Dw { base: usize, tx_depth: usize, rx_depth: usize, addr: u16 }

impl Dw {
    fn r(&self, o: usize) -> u32 { unsafe { core::ptr::read_volatile((self.base + o) as *const u32) } }
    fn w(&self, o: usize, v: u32) { unsafe { core::ptr::write_volatile((self.base + o) as *mut u32, v) } }

    fn enable(&self, on: bool) -> bool {
        self.w(IC_ENABLE, on as u32);
        let end = crate::arch::pit::uptime_us() + 25_000;
        while (self.r(IC_ENABLE_STATUS) & 1 != 0) != on {
            if crate::arch::pit::uptime_us() > end { return false; }
            core::hint::spin_loop();
        }
        true
    }

    /// Program the controller for one target. `fast`: 400 kHz timings, else 100 kHz.
    fn setup(&self, fast: bool, ss: Option<(u32, u32, u32)>, fs: Option<(u32, u32, u32)>) -> bool {
        if !self.enable(false) { return false; }
        self.w(IC_CON, 1 | if fast { 2 << 1 } else { 1 << 1 } | 0x20 | 0x40);
        self.w(IC_TAR, self.addr as u32 & 0x3FF);
        // the firmware's timings when it gives them; else counts for a 216 MHz input
        // clock (the fastest LPSS clock: on a slower one the bus only runs slower)
        let (sh, sl, shold) = ss.unwrap_or((864, 1015, 65));
        let (fh, fl, fhold) = fs.unwrap_or((240, 400, 65));
        self.w(IC_SS_SCL_HCNT, sh); self.w(IC_SS_SCL_LCNT, sl);
        self.w(IC_FS_SCL_HCNT, fh); self.w(IC_FS_SCL_LCNT, fl);
        let hold = if fast { fhold } else { shold };
        if hold != 0 { self.w(IC_SDA_HOLD, hold); }
        self.w(IC_RX_TL, 0); self.w(IC_TX_TL, 0); self.w(IC_INTR_MASK, 0);
        self.r(IC_CLR_INTR);
        self.enable(true)
    }

    /// Write `wr`, then (repeated start) read `rd.len()` bytes; one STOP at the end.
    fn xfer(&self, wr: &[u8], rd: &mut [u8]) -> Result<(), String> {
        self.r(IC_CLR_INTR);
        let total = wr.len() + rd.len();
        if total == 0 { return Ok(()); }
        let (mut sent, mut got) = (0usize, 0usize);
        let end = crate::arch::pit::uptime_us() + 40_000 + total as u64 * 100;
        while got < rd.len() || sent < total {
            let raw = self.r(IC_RAW_INTR_STAT);
            if raw & (1 << 6) != 0 {
                let src = self.r(IC_TX_ABRT_SOURCE);
                self.r(IC_CLR_TX_ABRT);
                return Err(format!("abort (source {:#x}{})", src, if src & 0xF != 0 { ": no ACK" } else { "" }));
            }
            // fill the TX FIFO, never asking for more bytes than the RX FIFO can hold
            while sent < total {
                let txflr = self.r(IC_TXFLR) as usize;
                if txflr >= self.tx_depth { break; }
                let last = sent == total - 1;
                let cmd = if sent < wr.len() {
                    wr[sent] as u32
                } else {
                    let ri = sent - wr.len();
                    if ri - got.min(ri) >= self.rx_depth.saturating_sub(txflr + 1).max(1) { break; }
                    0x100 | if ri == 0 && !wr.is_empty() { 0x400 } else { 0 }
                };
                self.w(IC_DATA_CMD, cmd | if last { 0x200 } else { 0 });
                sent += 1;
            }
            while got < rd.len() && self.r(IC_RXFLR) > 0 {
                rd[got] = self.r(IC_DATA_CMD) as u8;
                got += 1;
            }
            if crate::arch::pit::uptime_us() > end { return Err(format!("timeout ({}/{} sent, {}/{} read)", sent, total, got, rd.len())); }
            // all of it is in the controller's hands and will fit there: sleep
            // (it would let go of the bus if it had to wait for more to send)
            if sent == total && rd.len() <= self.rx_depth && crate::kthread::can_sleep() { pause(1); }
        }
        // wait for the STOP
        while self.r(IC_RAW_INTR_STAT) & (1 << 9) == 0 {
            if self.r(IC_RAW_INTR_STAT) & (1 << 6) != 0 { self.r(IC_CLR_TX_ABRT); return Err(String::from("abort after the data")); }
            if crate::arch::pit::uptime_us() > end { break; }
        }
        self.r(IC_CLR_STOP_DET);
        let _ = self.r(IC_STATUS);
        Ok(())
    }
}

// ------------------------------------------------------------------ HID report descriptors

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Kind { Input, Output, Feature }

#[derive(Clone)]
pub(super) struct Field {
    pub(super) kind: Kind, pub(super) rid: u8, bit: usize, size: usize, count: usize, pub(super) page: u16, pub(super) usage: u16,
    pub(super) lmin: i32, pub(super) lmax: i32, pmin: i32, pmax: i32, exp: i32, unit: u32, pub(super) variable: bool, pub(super) relative: bool,
    /// innermost application/logical collection (page, usage), and the finger index (PTP)
    pub(super) top: (u16, u16), finger: Option<usize>, in_finger: bool,
}

fn sext(v: u32, bytes: usize) -> i32 {
    match bytes { 1 => v as u8 as i8 as i32, 2 => v as u16 as i16 as i32, _ => v as i32 }
}

pub(super) fn parse_descriptor(d: &[u8]) -> Vec<Field> {
    let mut out = Vec::new();
    // globals
    let (mut page, mut lmin, mut lmax, mut pmin, mut pmax, mut exp, mut unit, mut size, mut count, mut rid) = (0u16, 0i32, 0i32, 0i32, 0i32, 0i32, 0u32, 0usize, 0usize, 0u8);
    let mut stack: Vec<(u16, i32, i32, i32, i32, i32, u32, usize, usize, u8)> = Vec::new();
    // locals
    let mut usages: Vec<(u16, u16)> = Vec::new();
    let (mut umin, mut umax): (Option<u32>, Option<u32>) = (None, None);
    let mut colls: Vec<(u16, u16)> = Vec::new();
    let mut tops: Vec<(u16, u16)> = Vec::new();
    let mut finger_n: Vec<usize> = alloc::vec![0; 256];
    let mut finger_stack: Vec<Option<usize>> = Vec::new();
    let mut offsets: Vec<[usize; 3]> = alloc::vec![[0; 3]; 256];
    let mut i = 0;
    while i < d.len() {
        let b = d[i];
        if b == 0xFE { // long item
            if i + 2 >= d.len() { break; }
            i += 3 + d[i + 1] as usize;
            continue;
        }
        let sz = match b & 3 { 3 => 4, n => n as usize };
        if i + 1 + sz > d.len() { break; }
        let mut v = 0u32;
        for k in 0..sz { v |= (d[i + 1 + k] as u32) << (8 * k); }
        let (typ, tag) = ((b >> 2) & 3, b >> 4);
        i += 1 + sz;
        match typ {
            0 => { // main
                match tag {
                    0x8 | 0x9 | 0xB => {
                        let kind = match tag { 0x8 => Kind::Input, 0x9 => Kind::Output, _ => Kind::Feature };
                        let ki = kind as usize;
                        let constant = v & 1 != 0;
                        let variable = v & 2 != 0;
                        let relative = v & 4 != 0;
                        let base = offsets[rid as usize][ki];
                        // the usage list: explicit usages, else the range
                        let mut list = usages.clone();
                        if list.is_empty() {
                            if let (Some(a), Some(z)) = (umin, umax) {
                                let mut u = a;
                                while u <= z && list.len() < 4096 {
                                    let p = if u > 0xFFFF { (u >> 16) as u16 } else { page };
                                    list.push((p, u as u16));
                                    u += 1;
                                }
                            }
                        }
                        let in_finger = finger_stack.iter().any(|f| f.is_some());
                        let finger = finger_stack.iter().rev().flatten().next().copied();
                        if !constant {
                            let n = if variable { count } else { 1 };
                            for k in 0..n {
                                let (p, u) = if variable { list.get(k).or(list.last()).copied().unwrap_or((page, 0)) } else { list.first().copied().unwrap_or((page, 0)) };
                                out.push(Field { kind, rid, bit: base + k * size, size, count: if variable { 1 } else { count }, page: p, usage: u,
                                    lmin, lmax, pmin, pmax, exp, unit, variable, relative, top: tops.last().copied().unwrap_or((0, 0)), finger, in_finger });
                            }
                        }
                        offsets[rid as usize][ki] = base + size * count;
                    }
                    0xA => { // collection
                        let u = usages.first().copied().unwrap_or((page, 0));
                        colls.push(u);
                        let is_app = v == 1;
                        if is_app || tops.is_empty() { tops.push(u); } else { tops.push(*tops.last().unwrap()); }
                        if u == (0x0D, 0x22) { // finger
                            let n = finger_n[rid as usize];
                            finger_n[rid as usize] += 1;
                            finger_stack.push(Some(n));
                        } else { finger_stack.push(None); }
                    }
                    0xC => { colls.pop(); tops.pop(); finger_stack.pop(); }
                    _ => {}
                }
                usages.clear(); umin = None; umax = None;
            }
            1 => match tag { // global
                0x0 => page = v as u16,
                0x1 => lmin = sext(v, sz),
                0x2 => lmax = if lmin < 0 { sext(v, sz) } else { v as i32 },
                0x3 => pmin = sext(v, sz),
                0x4 => pmax = if pmin < 0 { sext(v, sz) } else { v as i32 },
                0x5 => exp = { let e = v as i32 & 0xF; if e > 7 { e - 16 } else { e } },
                0x6 => unit = v,
                0x7 => size = v as usize,
                0x8 => { rid = v as u8; }
                0x9 => count = v as usize,
                0xA => stack.push((page, lmin, lmax, pmin, pmax, exp, unit, size, count, rid)),
                0xB => if let Some(t) = stack.pop() { (page, lmin, lmax, pmin, pmax, exp, unit, size, count, rid) = t; },
                _ => {}
            },
            2 => match tag { // local
                0x0 => usages.push(if sz == 4 { ((v >> 16) as u16, v as u16) } else { (page, v as u16) }),
                0x1 => umin = Some(if sz == 4 { v } else { (page as u32) << 16 | v }),
                0x2 => umax = Some(if sz == 4 { v } else { (page as u32) << 16 | v }),
                _ => {}
            },
            _ => {}
        }
    }
    // a usage range given with 1-2 byte values carries the page in the high half: normalise
    for f in out.iter_mut() { let _ = f; }
    out
}

fn get_bits(r: &[u8], bit: usize, size: usize) -> u32 {
    let mut v = 0u32;
    for k in 0..size.min(32) {
        let b = bit + k;
        if b / 8 < r.len() && r[b / 8] & (1 << (b % 8)) != 0 { v |= 1 << k; }
    }
    v
}

fn set_bits(r: &mut [u8], bit: usize, size: usize, v: u32) {
    for k in 0..size.min(32) {
        let b = bit + k;
        if b / 8 >= r.len() { break; }
        if v & (1 << k) != 0 { r[b / 8] |= 1 << (b % 8) } else { r[b / 8] &= !(1 << (b % 8)) }
    }
}

pub(super) fn value(f: &Field, r: &[u8]) -> i32 {
    let v = get_bits(r, f.bit, f.size);
    if f.lmin < 0 && f.size < 32 && v & (1 << (f.size - 1)) != 0 { (v | !((1u32 << f.size) - 1)) as i32 } else { v as i32 }
}

/// The usages a report says are on: a bit that is set, or a list of numbers.
pub(super) fn usages(f: &Field, r: &[u8]) -> Vec<i32> {
    if f.variable { return if value(f, r) != 0 { alloc::vec![f.usage as i32] } else { Vec::new() }; }
    (0..f.count.min(64)).map(|i| get_bits(r, f.bit + i * f.size, f.size) as i32).filter(|v| *v != 0 && *v >= f.lmin && *v <= f.lmax).map(|v| f.usage as i32 + v - f.lmin).collect()
}

// ------------------------------------------------------------------ the device

struct Pad {
    dw: Dw, path: String, hid: String,
    input_reg: u16, cmd_reg: u16, data_reg: u16, max_input: usize, vid: u16, pid: u16,
    irq: Option<(u32, bool, bool)>,
    fields: Vec<Field>,
    /// Precision Touchpad input report id, fingers per report
    ptp: Option<(u8, usize)>,
    mode_ok: bool,
    last_scan: Option<i32>, last_raw: Vec<u8>,
    /// hybrid reporting: contacts gathered so far in this frame, and how many are expected
    pending: Vec<(u32, i32, i32, bool)>, expect: usize,
    /// contact id -> slot, tracking ids
    slot_of: [Option<u32>; MT_SLOTS], track: [i32; MT_SLOTS], next_track: i32,
    reports: u64, dups: u64, errors: u64, failing: u32, last_err: String,
}

static ACTIVE: AtomicBool = AtomicBool::new(false);
static TOUCHING_UNTIL: AtomicU64 = AtomicU64::new(0);
static LOG: Mutex<String> = Mutex::new(String::new());

fn note(s: &str) {
    crate::klog!("touchpad: {}", s);
    let mut l = LOG.lock();
    if l.len() < 8192 { l.push_str(s); l.push('\n'); }
}

/// The I2cSerialBus descriptor of a _CRS: (address, speed in Hz, controller path)
fn i2c_resource(crs: &[u8]) -> Option<(u16, u32, String)> {
    let mut i = 0;
    while i < crs.len() {
        let tag = crs[i];
        if tag & 0x80 == 0 {
            if (tag >> 3) & 0xF == 0xF { break; }
            i += 1 + (tag & 7) as usize;
            continue;
        }
        if i + 3 > crs.len() { break; }
        let len = u16::from_le_bytes([crs[i + 1], crs[i + 2]]) as usize;
        let d = &crs[i..(i + 3 + len).min(crs.len())];
        if tag == 0x8E && d.len() >= 18 && d[5] == 1 {
            let tlen = u16::from_le_bytes([d[10], d[11]]) as usize;
            let speed = u32::from_le_bytes([d[12], d[13], d[14], d[15]]);
            let addr = u16::from_le_bytes([d[16], d[17]]);
            let src_at = 12 + tlen;
            let src = if src_at < d.len() {
                let s = &d[src_at..];
                let n = s.iter().position(|c| *c == 0).unwrap_or(s.len());
                String::from_utf8_lossy(&s[..n]).into_owned()
            } else { String::new() };
            return Some((addr, speed, src));
        }
        i += 3 + len;
    }
    None
}

/// The interrupt of a _CRS: (number, level, active low).
fn irq_resource(crs: &[u8]) -> Option<(u32, bool, bool)> {
    let mut i = 0;
    while i + 3 <= crs.len() {
        if crs[i] & 0x80 == 0 { if (crs[i] >> 3) & 0xF == 0xF { break; } i += 1 + (crs[i] & 7) as usize; continue; }
        if crs[i] == 0x89 && i + 9 <= crs.len() && crs[i + 4] > 0 {
            return Some((u32::from_le_bytes([crs[i + 5], crs[i + 6], crs[i + 7], crs[i + 8]]), crs[i + 3] & 2 == 0, crs[i + 3] & 4 != 0));
        }
        i += 3 + u16::from_le_bytes([crs[i + 1], crs[i + 2]]) as usize;
    }
    None
}

/// Power for an ACPI device: the power resources of its D0, then _PS0.
fn power_on(path: &str) { super::pcipower::acpi_on(path, false, &mut |s| note(&s)); }

/// The first memory range of a _CRS (32-bit, fixed or not).
fn memory_resource(crs: &[u8]) -> Option<u64> {
    let mut i = 0;
    while i + 3 <= crs.len() {
        if crs[i] & 0x80 == 0 { if (crs[i] >> 3) & 0xF == 0xF { break; } i += 1 + (crs[i] & 7) as usize; continue; }
        if matches!(crs[i], 0x85 | 0x86) && i + 8 <= crs.len() { return Some(u32::from_le_bytes([crs[i + 4], crs[i + 5], crs[i + 6], crs[i + 7]]) as u64); }
        i += 3 + u16::from_le_bytes([crs[i + 1], crs[i + 2]]) as usize;
    }
    None
}

/// \..._DSM(3cdff6f7-4267-4555-ad05-b30a3d8938de, 1, 1): the HID descriptor register
fn hid_desc_reg(path: &str) -> Option<u16> {
    let guid = [0xf7, 0xf6, 0xdf, 0x3c, 0x67, 0x42, 0x55, 0x45, 0xad, 0x05, 0xb3, 0x0a, 0x3d, 0x89, 0x38, 0xde];
    let pkg = WrappedObject::new(Object::Package(Vec::new()));
    match &*aml::eval_opt(&format!("{}._DSM", path), alloc::vec![buf(&guid), int(1), int(1), pkg]).ok()?? {
        Object::Integer(v) => Some(*v as u16),
        Object::Buffer(b) if !b.is_empty() => Some(b[0] as u16 | (*b.get(1).unwrap_or(&0) as u16) << 8),
        _ => None,
    }
}

fn timing(path: &str, name: &str) -> Option<(u32, u32, u32)> {
    let o = aml::eval_opt(&format!("{}.{}", path, name), Vec::new()).ok()??;
    let Object::Package(p) = &*o else { return None };
    let n: Vec<u32> = p.iter().filter_map(|x| match &**x { Object::Integer(v) => Some(*v as u32), _ => None }).collect();
    if n.len() >= 2 { Some((n[0], n[1], n.get(2).copied().unwrap_or(0))) } else { None }
}

fn controller(path: &str) -> Option<PciDevice> {
    let adr = aml::eval_int(&format!("{}._ADR", path))?;
    let (dev, func) = ((adr >> 16) as u8, (adr & 0xFFFF) as u8);
    pci::DEVICES.lock().iter().find(|d| d.bus == 0 && d.dev == dev && d.func == func).copied()
}

impl Pad {
    fn write(&self, data: &[u8]) -> Result<(), String> { self.dw.xfer(data, &mut []) }

    fn read_reg(&self, reg: u16, n: usize) -> Result<Vec<u8>, String> {
        let mut v = alloc::vec![0u8; n];
        self.dw.xfer(&reg.to_le_bytes(), &mut v)?;
        Ok(v)
    }

    fn command(&self, opcode: u8, low: u8, extra: &[u8]) -> Result<(), String> {
        let mut c = Vec::from(self.cmd_reg.to_le_bytes());
        c.push(low);
        c.push(opcode);
        c.extend_from_slice(extra);
        self.write(&c)
    }

    /// SET_REPORT(feature, id, data)
    fn set_feature(&self, rid: u8, data: &[u8]) -> Result<(), String> {
        let mut c = Vec::from(self.cmd_reg.to_le_bytes());
        if rid < 15 { c.push(0x30 | rid); c.push(0x03); } else { c.push(0x3F); c.push(0x03); c.push(rid); }
        c.extend_from_slice(&self.data_reg.to_le_bytes());
        let len = (2 + 1 + data.len()) as u16;
        c.extend_from_slice(&len.to_le_bytes());
        c.push(rid);
        c.extend_from_slice(data);
        self.write(&c)
    }

    /// GET_REPORT(feature, id)
    fn get_feature(&self, rid: u8, n: usize) -> Result<Vec<u8>, String> {
        let mut c = Vec::from(self.cmd_reg.to_le_bytes());
        if rid < 15 { c.push(0x30 | rid); c.push(0x02); } else { c.push(0x3F); c.push(0x02); c.push(rid); }
        c.extend_from_slice(&self.data_reg.to_le_bytes());
        let mut v = alloc::vec![0u8; n + 3];
        self.dw.xfer(&c, &mut v)?;
        Ok(v)
    }

    /// What Windows reads before it switches the pad over: the contact count
    /// limit, the pad type and the certification blob. Some pads stay in
    /// mouse mode, or silent, until the last one has been fetched.
    fn read_ptp_features(&self) {
        for (page, usage) in [(0x0D, 0x55), (0x0D, 0x59), (0xFF00, 0xC5)] {
            let Some(rid) = self.fields.iter().find(|f| f.kind == Kind::Feature && f.page == page && f.usage == usage).map(|f| f.rid) else { continue };
            let n = self.report_bytes(Kind::Feature, rid);
            if let Err(e) = self.get_feature(rid, n) { note(&format!("feature report {}: {}", rid, e)); }
        }
    }

    fn report_bytes(&self, kind: Kind, rid: u8) -> usize {
        self.fields.iter().filter(|f| f.kind == kind && f.rid == rid).map(|f| f.bit + f.size).max().unwrap_or(0).div_ceil(8)
    }

    /// Switch a Precision Touchpad to multitouch reports (Input Mode = 3, surface and button reporting on)
    fn set_ptp_mode(&self) -> Result<(), String> {
        let f = self.fields.iter().find(|f| f.kind == Kind::Feature && f.page == 0x0D && f.usage == 0x52)
            .ok_or_else(|| String::from("no Input Mode feature"))?.clone();
        let mut data = alloc::vec![0u8; self.report_bytes(Kind::Feature, f.rid)];
        set_bits(&mut data, f.bit, f.size, 3);
        self.set_feature(f.rid, &data)?;
        // the selective reporting feature (surface and button switches), if it has its own report
        let sw: Vec<Field> = self.fields.iter().filter(|x| x.kind == Kind::Feature && x.page == 0x0D && (x.usage == 0x57 || x.usage == 0x58)).cloned().collect();
        if let Some(first) = sw.first() {
            let mut d = alloc::vec![0u8; self.report_bytes(Kind::Feature, first.rid)];
            for x in sw.iter().filter(|x| x.rid == first.rid) { set_bits(&mut d, x.bit, x.size, 1); }
            let _ = self.set_feature(first.rid, &d);
        }
        Ok(())
    }
}

static CHAN: u8 = 0;
/// The pad's line is up: interrupt number of the held back line, plus one.
static PENDING: AtomicBool = AtomicBool::new(false);
static IRQS: AtomicU32 = AtomicU32::new(0);
static READS: AtomicU32 = AtomicU32::new(0);

/// The line is up and stays up until the pad was read: hold it back.
fn interrupt(gsi: usize) {
    super::irq::gsi_mask(gsi as u32, true);
    IRQS.fetch_add(1, Ordering::Relaxed);
    PENDING.store(true, Ordering::Release);
    crate::kthread::kwakeup(&CHAN as *const _ as usize);
}

/// Called once the ACPI namespace is loaded.
pub fn init() {
    if super::laptop::hid_i2c_devices().is_empty() { return; }
    crate::kthread::spawn("touchpad", || if let Some(p) = find() { serve(p) });
}

/// Find, wake and set up the touchpad.
fn find() -> Option<Pad> {
    let mut said: Vec<String> = Vec::new();
    for round in 0..14 {
        if round > 0 { pause(500 << round.min(4)); }
        for (path, hid, there) in super::laptop::hid_i2c_devices() {
            // what the firmware calls absent may be a mistake of its (or ours)
            if !there && round < 2 { continue; }
            match setup(&path, &hid, round % 2 == 1) {
                Ok(p) => return Some(p),
                Err(e) => {
                    let e = format!("{} ({}): {}", path, hid, e);
                    if !said.contains(&e) { note(&e); said.push(e); }
                }
            }
        }
    }
    note("no touchpad answers");
    None
}

/// The life of the thread: wait for the pad, read it, hand on what it says.
fn serve(mut p: Pad) -> ! {
    let mut line = p.irq.and_then(|(n, level, low)| {
        let v = super::irq::establish_gsi(n, level, low, "touchpad", super::irq::Handler::Rust(interrupt), n as usize);
        if v.is_none() { note(&format!("interrupt {} cannot be routed", n)); }
        v.map(|_| n)
    });
    if line.is_none() { note("reading by the clock"); }
    ACTIVE.store(true, Ordering::Release);
    let (mut nothing, mut quiet_since) = (0, crate::arch::pit::uptime_ms());
    loop {
        if NIGHT.load(Ordering::Acquire) == TO_SLEEP { night(&mut p, line); quiet_since = crate::arch::pit::uptime_ms(); }
        let now = crate::arch::pit::uptime_ms();
        if now < TOUCHING_UNTIL.load(Ordering::Relaxed) { quiet_since = now; }
        let ms = if p.failing > 2 { 100 << p.failing.min(6) }
            else if line.is_some() && IRQS.load(Ordering::Relaxed) > 0 { 2000 }
            else if now < TOUCHING_UNTIL.load(Ordering::Relaxed) { 8 }
            else if now - quiet_since > 10_000 { 40 } else { 25 };
        if !PENDING.load(Ordering::Acquire) { crate::kthread::ksleep(&CHAN as *const _ as usize, ms, false); }
        let raised = PENDING.swap(false, Ordering::AcqRel);
        let got = p.read();
        READS.fetch_add(1, Ordering::Relaxed);
        if raised {
            // a line that is up with nothing to read behind it is somebody else's, or broken
            nothing = if got { 0 } else { nothing + 1 };
            let n = line.unwrap_or(0);
            if nothing < 200 { super::irq::gsi_mask(n, false); } else {
                note(&format!("interrupt {} says nothing: reading by the clock", n));
                line = None;
            }
        }
        let mut t = COUNTS.lock();
        *t = (p.reports, p.dups, p.errors);
        if p.last_err != *LAST_ERR.lock() { *LAST_ERR.lock() = p.last_err.clone(); }
    }
}

static COUNTS: Mutex<(u64, u64, u64)> = Mutex::new((0, 0, 0));
static LAST_ERR: Mutex<String> = Mutex::new(String::new());
static ABOUT: Mutex<String> = Mutex::new(String::new());

fn setup(path: &str, hid: &str, slow: bool) -> Result<Pad, String> {
    let crs = match aml::eval_opt(&format!("{}._CRS", path), Vec::new())?.as_deref() {
        Some(Object::Buffer(b)) => b.clone(),
        _ => return Err(String::from("no _CRS")),
    };
    let (addr, speed, ctrl) = i2c_resource(&crs).ok_or_else(|| String::from("no I2cSerialBus in _CRS"))?;
    let ctrl = if ctrl.starts_with('\\') { ctrl } else { format!("\\{}", ctrl) };
    note(&format!("{} ({}): I2C address {:#x}, {} kHz, on {}", path, hid, addr, speed / 1000, ctrl));
    // power: ACPI's and, on PCI, D0
    power_on(&ctrl);
    let (phys, lpss) = match controller(&ctrl) {
        Some(p) => {
            note(&format!("controller {:02x}:{:02x}.{} [{:04x}:{:04x}]", p.bus, p.dev, p.func, p.vendor, p.device));
            // (going to D0 clears the BAR of some of them: put it back)
            let (lo, hi) = (pci::read32(p.bus, p.dev, p.func, 0x10), pci::read32(p.bus, p.dev, p.func, 0x14));
            if super::gpu::power_state(&p).unwrap_or(0) != 0 { super::gpu::set_power(&p, 0); pause(10); }
            if pci::read32(p.bus, p.dev, p.func, 0x10) & !0xF != lo & !0xF {
                pci::write32(p.bus, p.dev, p.func, 0x10, lo);
                if lo & 0x6 == 0x4 { pci::write32(p.bus, p.dev, p.func, 0x14, hi); }
            }
            let cmd = pci::read32(p.bus, p.dev, p.func, 0x04) & 0xFFFF;
            pci::write32(p.bus, p.dev, p.func, 0x04, cmd | 0x6);
            ((lo & !0xF) as u64 | if lo & 0x6 == 0x4 { (hi as u64) << 32 } else { 0 }, p.vendor == 0x8086)
        }
        // AMD's, and Intel's when the firmware hides them from PCI: the
        // registers are in the controller's own _CRS
        None => {
            let crs = match aml::eval_opt(&format!("{}._CRS", ctrl), Vec::new())?.as_deref() { Some(Object::Buffer(b)) => b.clone(), _ => return Err(format!("controller {} is not on PCI and has no _CRS", ctrl)) };
            let phys = memory_resource(&crs).ok_or_else(|| format!("controller {} has no registers in its _CRS", ctrl))?;
            note(&format!("controller {} at {:#x}", ctrl, phys));
            (phys, false)
        }
    };
    if phys == 0 { return Err(String::from("the firmware gave the controller no address")); }
    crate::mm::paging::map_phys(phys, 0x1000, true);
    let base = crate::mm::phys_to_virt(phys) as usize;
    // through reset (function and DMA): the firmware may have left it halfway
    // through something
    if lpss { for v in [0, 7] { unsafe { core::ptr::write_volatile((base + LPSS_RESETS) as *mut u32, v); } pause(2); } }
    let mut dw = Dw { base, tx_depth: 32, rx_depth: 32, addr };
    let comp = dw.r(IC_COMP_TYPE);
    if comp != 0x4457_0140 { return Err(format!("not a DesignWare I2C controller (component type {:#x})", comp)); }
    let p1 = dw.r(IC_COMP_PARAM_1);
    dw.tx_depth = (((p1 >> 16) & 0xFF) + 1) as usize;
    dw.rx_depth = (((p1 >> 8) & 0xFF) + 1) as usize;
    let (ss, fs) = (timing(&ctrl, "SSCN"), timing(&ctrl, "FMCN"));
    let fast = speed >= 400_000 && !slow;
    note(&format!("FIFO {}/{}, timings SS {:?} FS {:?} ({})", dw.tx_depth, dw.rx_depth, ss, fs, if fast { "400 kHz" } else { "100 kHz" }));
    if !dw.setup(fast, ss, fs) { return Err(String::from("controller does not enable")); }
    power_on(path);
    let desc_reg = hid_desc_reg(path).unwrap_or(1);
    let mut pad = Pad { dw, path: String::from(path), hid: String::from(hid), input_reg: 0, cmd_reg: 0, data_reg: 0, max_input: 0, vid: 0, pid: 0,
        irq: irq_resource(&crs), fields: Vec::new(), ptp: None, mode_ok: false, last_scan: None, last_raw: Vec::new(), pending: Vec::new(), expect: 0,
        slot_of: [None; MT_SLOTS], track: [-1; MT_SLOTS], next_track: 1, reports: 0, dups: 0, errors: 0, failing: 0, last_err: String::new() };
    // the first address byte may only wake the device up
    let mut d = Err(String::new());
    for wait in [0, 1, 10, 50, 100, 200] {
        if wait > 0 { pause(wait); }
        d = pad.read_reg(desc_reg, 30);
        if d.as_ref().is_ok_and(|d| d[0] == 30 && d[1] == 0) { break; }
    }
    let d = d.map_err(|e| format!("HID descriptor at {:#x}: {}", desc_reg, e))?;
    let w = |o: usize| u16::from_le_bytes([d[o], d[o + 1]]);
    if w(0) != 30 || w(2) != 0x0100 { return Err(format!("bad HID descriptor at {:#x}: {:02x?}", desc_reg, &d[..8])); }
    let (rd_len, rd_reg) = (w(4) as usize, w(6));
    pad.input_reg = w(8); pad.max_input = (w(10) as usize).clamp(4, 512); pad.cmd_reg = w(16); pad.data_reg = w(18);
    pad.vid = w(20); pad.pid = w(22);
    note(&format!("HID device {:04x}:{:04x}, report descriptor {} bytes, input up to {} bytes", pad.vid, pad.pid, rd_len, pad.max_input));
    // power on, reset, drain the reset response
    let _ = pad.command(0x08, 0x00, &[]);
    pause(60);
    pad.command(0x01, 0x00, &[]).map_err(|e| format!("reset: {}", e))?;
    pause(100);
    let mut junk = alloc::vec![0u8; pad.max_input];
    let _ = pad.dw.xfer(&[], &mut junk);
    // some go back to sleep with the reset, and some need more time for it
    let mut rdesc = Err(String::new());
    for wait in [1, 20, 100, 300, 500] {
        // (Linux spares ELAN's this command: some of them stop at it)
        if pad.vid != 0x04F3 || wait == 300 { let _ = pad.command(0x08, 0x00, &[]); }
        rdesc = pad.read_reg(rd_reg, rd_len.min(4096));
        if rdesc.as_ref().is_ok_and(|d| d.iter().any(|b| *b != 0) && d.iter().any(|b| *b != 0xFF)) { break; }
        pause(wait);
    }
    let rdesc = rdesc.map_err(|e| format!("report descriptor: {}", e))?;
    pad.fields = parse_descriptor(&rdesc);
    if !pad.fields.iter().any(|f| f.kind == Kind::Input && (f.top == (0x0D, 0x05) || f.top.0 == 1 && matches!(f.top.1, 1 | 2))) {
        return Err(format!("{:04x}:{:04x} is no pointer (its first use is {:04x}:{:04x})", pad.vid, pad.pid, pad.fields.first().map_or(0, |f| f.top.0), pad.fields.first().map_or(0, |f| f.top.1)));
    }
    // a Precision Touchpad: an input report with fingers inside a touch pad collection
    let ptp_rid = pad.fields.iter().find(|f| f.kind == Kind::Input && f.top == (0x0D, 0x05) && f.in_finger && f.page == 0x01 && f.usage == 0x30).map(|f| f.rid);
    if let Some(rid) = ptp_rid {
        let fingers = pad.fields.iter().filter(|f| f.kind == Kind::Input && f.rid == rid && f.page == 0x0D && f.usage == 0x42).count().max(1);
        pad.ptp = Some((rid, fingers));
        pad.read_ptp_features();
        match pad.set_ptp_mode().or_else(|_| { pause(20); pad.set_ptp_mode() }).or_else(|_| { pause(300); pad.set_ptp_mode() }) {
            Ok(()) => { pad.mode_ok = true; note(&format!("Precision Touchpad: report {}, {} fingers per report, multitouch mode on", rid, fingers)); }
            Err(e) => note(&format!("Precision Touchpad, but the mode switch failed ({}): using mouse reports", e)),
        }
        let x = pad.fields.iter().find(|f| f.rid == rid && f.in_finger && f.page == 1 && f.usage == 0x30).cloned().unwrap();
        let y = pad.fields.iter().find(|f| f.rid == rid && f.in_finger && f.page == 1 && f.usage == 0x31).cloned().unwrap_or(x.clone());
        let res = |f: &Field| -> i32 {
            // physical size in mm from the unit (cm or inch) and exponent
            let span = (f.pmax - f.pmin) as i64;
            if span <= 0 { return 0; }
            let mut mm = span as f64 * if f.unit & 0xF == 3 { 25.4 } else { 10.0 };
            let mut e = f.exp;
            while e < 0 { mm /= 10.0; e += 1; }
            while e > 0 { mm *= 10.0; e -= 1; }
            if mm < 10.0 { return 0; }
            ((f.lmax - f.lmin) as f64 / mm) as i32
        };
        let (rx, ry) = (res(&x), res(&y));
        let clickpad = !pad.fields.iter().any(|f| f.kind == Kind::Input && f.rid == rid && f.page == 9 && f.usage == 2);
        *input::PAD.lock() = Some(input::PadInfo {
            max_x: x.lmax, max_y: y.lmax, res_x: if rx > 0 { rx } else { (x.lmax / 100).max(1) }, res_y: if ry > 0 { ry } else { (y.lmax / 65).max(1) },
            clickpad, name: format!("{} {:04X}:{:04X} Touchpad", hid, pad.vid, pad.pid), vid: pad.vid, pid: pad.pid,
        });
        note(&format!("axes {}x{} ({}x{} units/mm), {}", x.lmax, y.lmax, rx, ry, if clickpad { "clickpad" } else { "separate buttons" }));
        if pad.mode_ok && NIGHT.load(Ordering::Relaxed) == AWAKE { input::register(input::TOUCHPAD); }
    } else {
        note("not a Precision Touchpad: read as a mouse");
    }
    *ABOUT.lock() = pad.about();
    Ok(pad)
}

// ------------------------------------------------------------------ reports

fn handle(p: &mut Pad, r: &[u8]) {
    let uses_ids = p.fields.iter().any(|f| f.rid != 0);
    let (rid, data) = if uses_ids { (r[0], &r[1..]) } else { (0, r) };
    if let Some((prid, _)) = p.ptp {
        if p.mode_ok && rid == prid {
            ptp_report(p, rid, data);
            return;
        }
    }
    pointer_report(&p.fields, rid, data);
}

/// Pointer fields of an input report (I2C and USB HID): relative or absolute
/// X/Y, wheel, AC pan, buttons.
pub(super) fn pointer_report(fields: &[Field], rid: u8, data: &[u8]) {
    let (mut dx, mut dy, mut wheel, mut hwheel, mut btn, mut any) = (0, 0, 0, 0, 0u8, false);
    let (mut ax, mut ay) = (None, None);
    for f in fields.iter().filter(|f| f.kind == Kind::Input && f.rid == rid && f.variable && f.top.0 != 0x0D) {
        let v = value(f, data);
        match (f.page, f.usage) {
            (1, 0x30) if f.relative => { dx = v; any = true; }
            (1, 0x31) if f.relative => { dy = v; any = true; }
            (1, 0x30) => { ax = Some(scale_abs(f, v)); any = true; }
            (1, 0x31) => { ay = Some(scale_abs(f, v)); any = true; }
            (1, 0x38) => { wheel = v; any = true; }
            (0x0C, 0x238) => { hwheel = v; any = true; }
            (9, b @ 1..=5) => { if v != 0 { btn |= 1 << (b - 1); } any = true; }
            _ => {}
        }
    }
    if !any { return; }
    if let (Some(x), Some(y)) = (ax, ay) { input::tablet(x, y, wheel, hwheel, btn); } else { input::mouse_hv(dx, dy, wheel, hwheel, btn); }
}

/// An absolute axis on 0..=ABS_MAX, whatever range the device has.
fn scale_abs(f: &Field, v: i32) -> i32 {
    let span = (f.lmax as i64 - f.lmin as i64).max(1);
    ((v as i64 - f.lmin as i64).clamp(0, span) * input::ABS_MAX as i64 / span) as i32
}

fn ptp_report(p: &mut Pad, rid: u8, data: &[u8]) {
    let fields: Vec<Field> = p.fields.iter().filter(|f| f.kind == Kind::Input && f.rid == rid).cloned().collect();
    let scan = fields.iter().find(|f| f.page == 0x0D && f.usage == 0x56).map(|f| value(f, data));
    let count = fields.iter().find(|f| f.page == 0x0D && f.usage == 0x54 && !f.in_finger).map(|f| value(f, data) as usize);
    // the same report read twice (polling without the interrupt line)
    if scan.is_some() && scan == p.last_scan && data == &p.last_raw[..] { p.dups += 1; return; }
    p.last_scan = scan;
    p.last_raw = Vec::from(data);
    let button = fields.iter().any(|f| f.page == 9 && f.usage == 1 && value(f, data) != 0);
    let fingers_here = p.ptp.map_or(1, |x| x.1);
    let mut contacts: Vec<(u32, i32, i32, bool)> = Vec::new();
    for n in 0..fingers_here {
        let get = |u: u16, page: u16| fields.iter().find(|f| f.finger == Some(n) && f.page == page && f.usage == u).map(|f| value(f, data));
        let Some(x) = get(0x30, 1) else { continue };
        let y = get(0x31, 1).unwrap_or(0);
        let tip = get(0x42, 0x0D).unwrap_or(1) != 0;
        let conf = get(0x47, 0x0D).unwrap_or(1) != 0;
        let id = get(0x51, 0x0D).unwrap_or(n as i32) as u32;
        contacts.push((id, x, y, tip && conf));
    }
    // hybrid mode: the first report of a frame has the count, later ones 0
    match count {
        Some(c) if c > 0 => {
            p.pending.clear();
            p.expect = c;
        }
        _ => {}
    }
    let take = p.expect.saturating_sub(p.pending.len()).min(contacts.len());
    p.pending.extend(contacts.into_iter().take(if p.expect == 0 { 0 } else { take }));
    if p.expect > 0 && p.pending.len() < p.expect { return; }
    let frame = core::mem::take(&mut p.pending);
    p.expect = 0;
    // contact ids to slots
    let mut out: [Option<(i32, i32, i32)>; MT_SLOTS] = [None; MT_SLOTS];
    let mut seen = [false; MT_SLOTS];
    for (id, x, y, down) in frame.iter().copied() {
        if !down { continue; }
        let slot = match p.slot_of.iter().position(|s| *s == Some(id)) {
            Some(s) => s,
            None => match p.slot_of.iter().position(|s| s.is_none()) {
                Some(s) => { p.slot_of[s] = Some(id); p.track[s] = p.next_track; p.next_track = (p.next_track + 1) & 0xFFFF; s }
                None => continue,
            },
        };
        seen[slot] = true;
        out[slot] = Some((p.track[slot], x, y));
    }
    for s in 0..MT_SLOTS { if !seen[s] { p.slot_of[s] = None; p.track[s] = -1; } }
    let n = seen.iter().filter(|x| **x).count();
    if n > 0 { TOUCHING_UNTIL.store(crate::arch::pit::uptime_ms() + 500, Ordering::Relaxed); }
    p.reports += 1;
    input::touch_frame(&out, button, n);
}

impl Pad {
    /// Read the input register once. False: it had nothing to say.
    fn read(&mut self) -> bool {
        let mut b = alloc::vec![0u8; self.max_input];
        match self.dw.xfer(&[], &mut b) {
            Ok(()) => {
                self.failing = 0;
                let len = u16::from_le_bytes([b[0], b[1]]) as usize;
                if len <= 2 || len > self.max_input { return false; }
                handle(self, &b[2..len]);
                true
            }
            Err(e) => {
                // A pad nobody touches may be asleep and not answer at all: that is
                // cheap to ask again. A bus that hangs is not.
                self.errors += 1;
                if e.starts_with("timeout") {
                    self.failing += 1;
                    if self.failing == 3 { self.dw.enable(false); self.dw.enable(true); }
                }
                self.last_err = e;
                false
            }
        }
    }

    /// For /proc/driver/touchpad: what it is, and what its reports are made of.
    fn about(&self) -> String {
        let mut s = String::new();
        let _ = writeln!(s, "device: {} ({}) {:04x}:{:04x}, I2C address {:#x}", self.path, self.hid, self.vid, self.pid, self.dw.addr);
        let _ = writeln!(s, "mode: {}", if self.mode_ok { "multitouch (/dev/input/event3)" } else { "mouse (/dev/input/event1)" });
        s.push('\n');
        let _ = writeln!(s, "report fields:");
        for f in self.fields.iter().take(80) {
            let _ = writeln!(s, "  {:?} id {} bit {} size {} usage {:04x}:{:04x} logical {}..{} physical {}..{} exp {} unit {:#x}{}{}",
                match f.kind { Kind::Input => "in ", Kind::Output => "out", Kind::Feature => "feat" }, f.rid, f.bit, f.size, f.page, f.usage,
                f.lmin, f.lmax, f.pmin, f.pmax, f.exp, f.unit, if f.relative { " rel" } else { "" },
                f.finger.map_or(String::new(), |n| format!(" finger {}", n)));
        }
        s
    }
}

pub fn report() -> String {
    let mut s = LOG.lock().clone();
    let about = ABOUT.lock();
    if let Some((head, fields)) = about.split_once("\n\n") {
        let (frames, dups, errors) = *COUNTS.lock();
        let last = LAST_ERR.lock();
        let _ = writeln!(s, "{}\nnow: {}, {} interrupts, {} reads, {} frames, {} repeated reads dropped, {} errors{}\n{}", head,
            if ACTIVE.load(Ordering::Relaxed) { "working" } else { "off" }, IRQS.load(Ordering::Relaxed), READS.load(Ordering::Relaxed), frames, dups, errors,
            if last.is_empty() { String::new() } else { format!(" (last: {})", last) }, fields);
    } else if s.is_empty() {
        s.push_str("no HID-over-I2C device found (the ACPI namespace must be loaded: see /sys/firmware/acpi/aml)\n");
    }
    s
}

// the thread of the touchpad puts it to sleep and wakes it: nobody else talks
// to it, and never in the middle of something
const AWAKE: u8 = 0; const TO_SLEEP: u8 = 1; const ASLEEP: u8 = 2; const TO_WAKE: u8 = 3;
static NIGHT: AtomicU8 = AtomicU8::new(AWAKE);

/// The touchpad goes to sleep, before the threads of the kernel stop.
pub fn suspend() {
    if !ACTIVE.load(Ordering::Acquire) { return; }
    NIGHT.store(TO_SLEEP, Ordering::Release);
    crate::kthread::kwakeup(&CHAN as *const _ as usize);
    let t = crate::arch::pit::uptime_ms();
    while NIGHT.load(Ordering::Acquire) != ASLEEP && crate::arch::pit::uptime_ms() - t < 1000 { pause(5); }
}
/// Both may have forgotten everything: they are set up from the start.
pub fn resume() {
    if NIGHT.load(Ordering::Acquire) == AWAKE { return; }
    NIGHT.store(TO_WAKE, Ordering::Release);
    crate::kthread::kwakeup(&CHAN as *const _ as usize);
}
/// In the thread: the pad sleeps until the machine is back.
fn night(p: &mut Pad, line: Option<u32>) {
    if let Some(n) = line { super::irq::gsi_mask(n, true); }
    let _ = p.command(0x08, 0x01, &[]); // SET_POWER, sleep
    let _ = aml::eval_opt(&format!("{}._PS3", p.path), Vec::new());
    p.dw.enable(false);
    NIGHT.store(ASLEEP, Ordering::Release);
    while NIGHT.load(Ordering::Acquire) != TO_WAKE { crate::kthread::ksleep(&CHAN as *const _ as usize, 1000, false); }
    LOG.lock().clear();
    for round in 0..5 {
        match setup(&p.path, &p.hid, round % 2 == 1) {
            Ok(n) => { *p = n; break; }
            Err(e) => { note(&format!("after the sleep: {}", e)); pause(200 << round); }
        }
    }
    PENDING.store(false, Ordering::Release);
    NIGHT.store(AWAKE, Ordering::Release);
    if let Some(n) = line { super::irq::gsi_mask(n, false); }
}
