//! Date/time formatting (UTC).
use alloc::string::String;

pub struct Tm { pub year: i64, pub month: u32, pub day: u32, pub hour: u32, pub min: u32, pub sec: u32, pub wday: u32 }

pub fn gmtime(t: u64) -> Tm {
    let days = (t / 86400) as i64;
    let rem = t % 86400;
    let z = days + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    Tm { year: if m <= 2 { y + 1 } else { y }, month: m, day: d, hour: (rem / 3600) as u32, min: ((rem / 60) % 60) as u32, sec: (rem % 60) as u32, wday: ((days + 4).rem_euclid(7)) as u32 }
}

pub const WDAYS: [&str; 7] = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
pub const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn now() -> u64 { crate::sys::clock_realtime().0 }

pub fn format_date(t: u64) -> String {
    let tm = gmtime(t);
    alloc::format!("{} {} {:2} {:02}:{:02}:{:02} UTC {}", WDAYS[tm.wday as usize], MONTHS[tm.month as usize - 1], tm.day, tm.hour, tm.min, tm.sec, tm.year)
}
pub fn format_short(t: u64) -> String {
    let tm = gmtime(t);
    alloc::format!("{} {:2} {:02}:{:02}", MONTHS[tm.month as usize - 1], tm.day, tm.hour, tm.min)
}
pub fn format_iso(t: u64) -> String {
    let tm = gmtime(t);
    alloc::format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", tm.year, tm.month, tm.day, tm.hour, tm.min, tm.sec)
}
pub fn format_duration(ms: u64) -> String {
    let s = ms / 1000;
    let (d, h, m) = (s / 86400, (s / 3600) % 24, (s / 60) % 60);
    if d > 0 { alloc::format!("{} days, {:2}:{:02}", d, h, m) } else if h > 0 { alloc::format!("{:2}:{:02}", h, m) } else { alloc::format!("{} min", m) }
}
