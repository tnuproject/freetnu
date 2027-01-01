//! CMOS real time clock -> UNIX time. (Where there is none: the firmware's.)
use crate::arch::cpu::{inb, outb};
use core::sync::atomic::{AtomicI64, AtomicU64, AtomicU8, Ordering::Relaxed};

/// How far the clock is ahead of UTC, in seconds: Windows keeps it in local
/// time (`time::zone`).
pub static AHEAD: AtomicI64 = AtomicI64::new(0);

fn read(reg: u8) -> u8 { unsafe { outb(0x70, reg); inb(0x71) } }
fn updating() -> bool { read(0x0A) & 0x80 != 0 }

fn raw() -> [u8; 6] {
    let mut guard = 0;
    while updating() && guard < 1_000_000 { guard += 1; }
    [read(0), read(2), read(4), read(7), read(8), read(9)]
}

pub fn unix_time() -> u64 {
    if !cfg!(target_arch = "x86_64") { return super::efi::time().map_or(0, |t| (t as i64 - AHEAD.load(Relaxed)).max(0) as u64); }
    // read until two passes agree: an update may land between the registers
    let mut r = raw();
    for _ in 0..5 { let r2 = raw(); if r2 == r { break; } r = r2; }
    let [mut s, mut m, mut h, mut d, mut mo, mut y] = r;
    let b = read(0x0B);
    let bcd = |v: u8| (v & 0x0F) + (v >> 4) * 10;
    if b & 0x04 == 0 {
        s = bcd(s); m = bcd(m); d = bcd(d); mo = bcd(mo); y = bcd(y);
        h = bcd(h & 0x7F) | (h & 0x80);
    }
    if b & 0x02 == 0 && h & 0x80 != 0 { h = ((h & 0x7F) + 12) % 24; }
    let year = 2000 + y as i64;
    let t = days_from_civil(year, mo as i64, d as i64) * 86400 + h as i64 * 3600 + m as i64 * 60 + s as i64;
    (t - AHEAD.load(Relaxed)).max(0) as u64
}

/// The CMOS register with the alarm's day of the month (FADT; 0: none).
pub static ALARM_DAY: AtomicU8 = AtomicU8::new(0);
static ALARM: AtomicU64 = AtomicU64::new(0);
/// When the alarm goes off (UNIX time; 0: not set).
pub fn alarm() -> u64 { ALARM.load(Relaxed) }

/// Set the clock's alarm, which can wake the machine up; 0 turns it off.
/// False: too far away for this clock.
pub fn set_alarm(t: u64) -> bool {
    if !cfg!(target_arch = "x86_64") { return t == 0; }
    let day_reg = ALARM_DAY.load(Relaxed);
    let b = read(0x0B) & !0x20;
    unsafe { outb(0x70, 0x0B); outb(0x71, b); }
    let _ = read(0x0C); // clears what is pending
    ALARM.store(0, Relaxed);
    if t == 0 { return true; }
    let now = unix_time();
    if t <= now || t - now >= if day_reg == 0 { 86400 } else { 28 * 86400 } { return false; }
    let enc = |v: u8| if b & 0x04 == 0 { (v / 10) << 4 | v % 10 } else { v };
    let there = t.saturating_add_signed(AHEAD.load(Relaxed));
    let (secs, h24) = (there % 86400, (there % 86400 / 3600) as u8);
    let h = if b & 0x02 != 0 { enc(h24) } else { enc(if h24 % 12 == 0 { 12 } else { h24 % 12 }) | if h24 >= 12 { 0x80 } else { 0 } };
    unsafe {
        for (r, v) in [(1, enc((secs % 60) as u8)), (3, enc((secs / 60 % 60) as u8)), (5, h)] { outb(0x70, r); outb(0x71, v); }
        if day_reg != 0 {
            let d = enc(civil_from_days((there / 86400) as i64).2 as u8);
            let old = read(day_reg);
            outb(0x70, day_reg); outb(0x71, old & 0xC0 | d);
        }
        outb(0x70, 0x0B); outb(0x71, b | 0x20);
    }
    ALARM.store(t, Relaxed);
    true
}

/// Write UNIX time (UTC) to the CMOS clock, in the format it already uses.
pub fn set_unix_time(t: u64) {
    let t = t.saturating_add_signed(AHEAD.load(Relaxed));
    if !cfg!(target_arch = "x86_64") { return super::efi::set_time(t); }
    let days = (t / 86400) as i64;
    let secs = t % 86400;
    let (y, mo, d) = civil_from_days(days);
    if !(2000..2100).contains(&y) { return; }
    let b = read(0x0B);
    let enc = |v: u8| if b & 0x04 == 0 { (v / 10) << 4 | v % 10 } else { v };
    let h24 = (secs / 3600) as u8;
    let h = if b & 0x02 != 0 { enc(h24) } else {
        let (h12, pm) = match h24 { 0 => (12, false), 1..=11 => (h24, false), 12 => (12, true), _ => (h24 - 12, true) };
        enc(h12) | if pm { 0x80 } else { 0 }
    };
    let vals = [(0u8, enc((secs % 60) as u8)), (2, enc(((secs / 60) % 60) as u8)), (4, h), (7, enc(d as u8)), (8, enc(mo as u8)), (9, enc((y - 2000) as u8))];
    unsafe {
        outb(0x70, 0x0B); outb(0x71, b | 0x80); // SET: stop updates while writing
        for (reg, v) in vals { outb(0x70, reg); outb(0x71, v); }
        outb(0x70, 0x0B); outb(0x71, b & !0x80);
    }
}

pub fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

// ------------------------------------------------------------------ /dev/rtc0

/// What programs ask the clock itself through: the time in it, its alarm, and
/// (with "updates" on) a word at the beginning of each second.
struct Clock { ticks: core::sync::atomic::AtomicBool, last: AtomicU64, wanted: AtomicU64 }
/// `struct rtc_time`: seconds, minutes, hours, day, month from 0, year from
/// 1900, day of the week, of the year, summer time.
type Fields = [i32; 9];
fn fields(t: u64) -> Fields {
    let (days, s) = ((t / 86400) as i64, (t % 86400) as i32);
    let (y, m, d) = civil_from_days(days);
    [s % 60, s / 60 % 60, s / 3600, d as i32, m as i32 - 1, y as i32 - 1900, ((days + 4) % 7) as i32, (days - days_from_civil(y, 1, 1)) as i32, 0]
}
fn time_of(f: &Fields) -> Option<u64> {
    let [s, mi, h, d, m, y, ..] = *f;
    if !(0..60).contains(&s) || !(0..60).contains(&mi) || !(0..24).contains(&h) || !(0..12).contains(&m) || !(70..1100).contains(&y) || d < 1 { return None; }
    let (y, m) = (y as i64 + 1900, m as i64 + 1);
    let days = days_from_civil(y, m, d as i64);
    if civil_from_days(days) != (y, m, d as i64) { return None; }
    Some((days * 86400 + h as i64 * 3600 + mi as i64 * 60 + s as i64) as u64)
}
/// The clock as it is, without what is known of its zone.
fn there() -> u64 { unix_time().saturating_add_signed(AHEAD.load(Relaxed)) }

impl crate::fs::devfile::DevFile for Clock {
    fn label(&self) -> alloc::string::String { "/dev/rtc0".into() }
    fn read(&self, buf: &mut [u8]) -> i64 {
        if buf.len() < 4 { return -22; }
        let (now, last) = (unix_time(), self.last.load(Relaxed));
        if !self.ticks.load(Relaxed) || now <= last { return -11; }
        self.last.store(now, Relaxed);
        // how often, and why: an update
        let v = (now - last).min(0xFF_FFFF) << 8 | 0x90;
        let n = buf.len().min(8);
        buf[..n].copy_from_slice(&v.to_ne_bytes()[..n]);
        n as i64
    }
    fn poll(&self) -> u16 { if self.ticks.load(Relaxed) && unix_time() > self.last.load(Relaxed) { 1 } else { 0 } }
    fn edge(&self) -> u64 { if self.ticks.load(Relaxed) { unix_time() } else { 0 } }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        use crate::proc::cred::{capable, CAP_SYS_TIME};
        use crate::syscall::{get, put};
        let one = || -> Result<(), i64> {
            match req as u32 {
                // RTC_RD_TIME, RTC_SET_TIME
                0x8024_7009 => put(arg, fields(there())),
                0x4024_700A => {
                    if !capable(CAP_SYS_TIME) { return Err(-13); }
                    let t = time_of(&get::<Fields>(arg)?).ok_or(-22i64)?;
                    set_unix_time(t.saturating_add_signed(-AHEAD.load(Relaxed)));
                    Ok(())
                }
                // RTC_UIE_ON, RTC_UIE_OFF
                0x7003 => { self.last.store(unix_time(), Relaxed); self.ticks.store(true, Relaxed); Ok(()) }
                0x7004 => { self.ticks.store(false, Relaxed); Ok(()) }
                // RTC_AIE_ON, RTC_AIE_OFF, RTC_ALM_SET, RTC_ALM_READ
                0x7001 => if set_alarm(self.wanted.load(Relaxed)) { Ok(()) } else { Err(-22) },
                0x7002 => { set_alarm(0); Ok(()) }
                0x4024_7007 => {
                    // only the time of day counts: the next time it is so late
                    let f = get::<Fields>(arg)?;
                    let now = there();
                    let s = (f[2].clamp(0, 23) * 3600 + f[1].clamp(0, 59) * 60 + f[0].clamp(0, 59)) as u64;
                    let t = now - now % 86400 + s;
                    self.wanted.store((if t <= now { t + 86400 } else { t }).saturating_add_signed(-AHEAD.load(Relaxed)), Relaxed);
                    Ok(())
                }
                0x8024_7008 => put(arg, fields(alarm().max(self.wanted.load(Relaxed)).saturating_add_signed(AHEAD.load(Relaxed)))),
                // RTC_WKALM_SET, RTC_WKALM_RD: on, gone off, two bytes of nothing, the time
                0x4028_700F => {
                    let on = get::<u8>(arg)?;
                    let t = time_of(&get::<Fields>(arg + 4)?).ok_or(-22i64)?.saturating_add_signed(-AHEAD.load(Relaxed));
                    self.wanted.store(t, Relaxed);
                    if set_alarm(if on != 0 { t } else { 0 }) { Ok(()) } else { Err(-22) }
                }
                0x8028_7010 => { let a = alarm(); put(arg, [(a > unix_time()) as u8, 0, 0, 0])?; put(arg + 4, fields(a.saturating_add_signed(AHEAD.load(Relaxed)))) }
                // RTC_VL_READ: its battery has held
                0x8004_7013 => put(arg, 0u32),
                _ => Err(-25),
            }
        };
        match one() { Ok(()) => 0, Err(e) => e }
    }
}
pub fn open(flags: u32) -> i64 {
    use core::sync::atomic::AtomicBool;
    crate::fs::devfile::install(alloc::sync::Arc::new(Clock { ticks: AtomicBool::new(false), last: AtomicU64::new(0), wanted: AtomicU64::new(0) }), flags)
}
