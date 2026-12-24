//! CMOS real time clock -> UNIX time.
use crate::arch::cpu::{inb, outb};
use core::sync::atomic::{AtomicU64, AtomicU8, Ordering::Relaxed};

fn read(reg: u8) -> u8 { unsafe { outb(0x70, reg); inb(0x71) } }
fn updating() -> bool { read(0x0A) & 0x80 != 0 }

fn raw() -> [u8; 6] {
    let mut guard = 0;
    while updating() && guard < 1_000_000 { guard += 1; }
    [read(0), read(2), read(4), read(7), read(8), read(9)]
}

pub fn unix_time() -> u64 {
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
    days_from_civil(year, mo as i64, d as i64) as u64 * 86400 + h as u64 * 3600 + m as u64 * 60 + s as u64
}

/// The CMOS register with the alarm's day of the month (FADT; 0: none).
pub static ALARM_DAY: AtomicU8 = AtomicU8::new(0);
static ALARM: AtomicU64 = AtomicU64::new(0);
/// When the alarm goes off (UNIX time; 0: not set).
pub fn alarm() -> u64 { ALARM.load(Relaxed) }

/// Set the clock's alarm, which can wake the machine up; 0 turns it off.
/// False: too far away for this clock.
pub fn set_alarm(t: u64) -> bool {
    let day_reg = ALARM_DAY.load(Relaxed);
    let b = read(0x0B) & !0x20;
    unsafe { outb(0x70, 0x0B); outb(0x71, b); }
    let _ = read(0x0C); // clears what is pending
    ALARM.store(0, Relaxed);
    if t == 0 { return true; }
    let now = unix_time();
    if t <= now || t - now >= if day_reg == 0 { 86400 } else { 28 * 86400 } { return false; }
    let enc = |v: u8| if b & 0x04 == 0 { (v / 10) << 4 | v % 10 } else { v };
    let (secs, h24) = (t % 86400, (t % 86400 / 3600) as u8);
    let h = if b & 0x02 != 0 { enc(h24) } else { enc(if h24 % 12 == 0 { 12 } else { h24 % 12 }) | if h24 >= 12 { 0x80 } else { 0 } };
    unsafe {
        for (r, v) in [(1, enc((secs % 60) as u8)), (3, enc((secs / 60 % 60) as u8)), (5, h)] { outb(0x70, r); outb(0x71, v); }
        if day_reg != 0 {
            let d = enc(civil_from_days((t / 86400) as i64).2 as u8);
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
