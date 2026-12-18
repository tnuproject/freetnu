//! CMOS real time clock -> UNIX time.
use crate::arch::cpu::{inb, outb};

fn read(reg: u8) -> u8 { unsafe { outb(0x70, reg); inb(0x71) } }
fn updating() -> bool { read(0x0A) & 0x80 != 0 }

pub fn unix_time() -> u64 {
    let mut guard = 0;
    while updating() && guard < 1_000_000 { guard += 1; }
    let (mut s, mut m, mut h, mut d, mut mo, mut y) = (read(0), read(2), read(4), read(7), read(8), read(9));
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

fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}
