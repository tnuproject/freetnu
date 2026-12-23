//! Date/time: UTC calendar math, time zones (TZif files from
//! /usr/share/zoneinfo, /etc/localtime, the TZ variable with POSIX rules)
//! and formatting in local time.
use alloc::string::String;
use alloc::vec::Vec;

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
    let (tm, _, abbr) = localtime(t);
    alloc::format!("{} {} {:2} {:02}:{:02}:{:02} {} {}", WDAYS[tm.wday as usize], MONTHS[tm.month as usize - 1], tm.day, tm.hour, tm.min, tm.sec, abbr, tm.year)
}
pub fn format_short(t: u64) -> String {
    let tm = localtime(t).0;
    alloc::format!("{} {:2} {:02}:{:02}", MONTHS[tm.month as usize - 1], tm.day, tm.hour, tm.min)
}
pub fn format_iso(t: u64) -> String {
    let tm = localtime(t).0;
    alloc::format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}", tm.year, tm.month, tm.day, tm.hour, tm.min, tm.sec)
}
pub fn format_duration(ms: u64) -> String {
    let s = ms / 1000;
    let (d, h, m) = (s / 86400, (s / 3600) % 24, (s / 60) % 60);
    if d > 0 { alloc::format!("{} days, {:2}:{:02}", d, h, m) } else if h > 0 { alloc::format!("{:2}:{:02}", h, m) } else { alloc::format!("{} min", m) }
}

// ---- time zones ----

pub const ZONEINFO: &str = "/usr/share/zoneinfo";

/// A POSIX TZ rule ("CET-1CEST,M3.5.0,M10.5.0/3").
#[derive(Clone)]
struct Posix { std: String, std_off: i64, dst: Option<(String, i64, Rule, Rule)> }
#[derive(Clone, Copy)]
enum Rule { M(u32, u32, u32, i64), J(u32, i64), N(u32, i64) }

#[derive(Clone)]
struct Zone { trans: Vec<(i64, u8)>, types: Vec<(i64, bool, String)>, footer: Option<Posix> }

static CACHE: spin::Mutex<Option<(String, Option<Zone>)>> = spin::Mutex::new(None);

fn parse_name(s: &[u8], i: &mut usize) -> String {
    let st = *i;
    if s.get(*i) == Some(&b'<') {
        while *i < s.len() && s[*i] != b'>' { *i += 1; }
        *i += 1;
        return String::from_utf8_lossy(&s[st + 1..*i - 1]).into_owned();
    }
    while *i < s.len() && s[*i].is_ascii_alphabetic() { *i += 1; }
    String::from_utf8_lossy(&s[st..*i]).into_owned()
}

/// "[+-]hh[:mm[:ss]]" in seconds.
fn parse_hms(s: &[u8], i: &mut usize) -> Option<i64> {
    let mut sign = 1;
    if s.get(*i) == Some(&b'+') { *i += 1; } else if s.get(*i) == Some(&b'-') { sign = -1; *i += 1; }
    let mut parts = [0i64; 3];
    for (n, p) in parts.iter_mut().enumerate() {
        if n > 0 { if s.get(*i) != Some(&b':') { break; } *i += 1; }
        let st = *i;
        while *i < s.len() && s[*i].is_ascii_digit() { *p = *p * 10 + (s[*i] - b'0') as i64; *i += 1; }
        if *i == st { return None; }
    }
    Some(sign * (parts[0] * 3600 + parts[1] * 60 + parts[2]))
}

fn parse_num(s: &[u8], i: &mut usize) -> u32 {
    let mut v = 0;
    while *i < s.len() && s[*i].is_ascii_digit() { v = v * 10 + (s[*i] - b'0') as u32; *i += 1; }
    v
}

fn parse_rule(s: &[u8], i: &mut usize) -> Option<Rule> {
    let r = match s.get(*i)? {
        b'M' => { *i += 1; let m = parse_num(s, i); *i += 1; let w = parse_num(s, i); *i += 1; let d = parse_num(s, i); Rule::M(m, w, d, 7200) }
        b'J' => { *i += 1; Rule::J(parse_num(s, i), 7200) }
        _ => Rule::N(parse_num(s, i), 7200),
    };
    let t = if s.get(*i) == Some(&b'/') { *i += 1; parse_hms(s, i)? } else { 7200 };
    Some(match r { Rule::M(m, w, d, _) => Rule::M(m, w, d, t), Rule::J(n, _) => Rule::J(n, t), Rule::N(n, _) => Rule::N(n, t) })
}

fn parse_posix(tz: &str) -> Option<Posix> {
    let s = tz.as_bytes();
    let mut i = 0;
    let std = parse_name(s, &mut i);
    if std.len() < 3 { return None; }
    let std_off = -parse_hms(s, &mut i)?;
    if i >= s.len() { return Some(Posix { std, std_off, dst: None }); }
    let dst = parse_name(s, &mut i);
    if dst.len() < 3 { return Some(Posix { std, std_off, dst: None }); }
    let dst_off = if i < s.len() && s[i] != b',' { -parse_hms(s, &mut i)? } else { std_off + 3600 };
    // no rules: the US defaults
    let (a, b) = if s.get(i) == Some(&b',') {
        i += 1;
        let a = parse_rule(s, &mut i)?;
        if s.get(i) != Some(&b',') { return None; }
        i += 1;
        (a, parse_rule(s, &mut i)?)
    } else { (Rule::M(3, 2, 0, 7200), Rule::M(11, 1, 0, 7200)) };
    Some(Posix { std, std_off, dst: Some((dst, dst_off, a, b)) })
}

fn is_leap(y: i64) -> bool { (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 }

/// Days since 1970-01-01 of a civil date.
pub fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// UTC second at which a rule fires in year `y`, given the offset in force before it.
fn rule_time(r: Rule, y: i64, off: i64) -> i64 {
    let (day, t) = match r {
        Rule::M(m, w, d, t) => {
            let first = days_from_civil(y, m, 1);
            let wd = (first + 4).rem_euclid(7) as u32;
            let mut day = first + ((d + 7 - wd) % 7) as i64 + 7 * (w as i64 - 1);
            let mdays = [31, if is_leap(y) { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][m as usize - 1];
            while day >= first + mdays { day -= 7; }
            (day, t)
        }
        Rule::J(n, t) => {
            let mut d = n as i64 - 1;
            if is_leap(y) && n >= 60 { d += 1; }
            (days_from_civil(y, 1, 1) + d, t)
        }
        Rule::N(n, t) => (days_from_civil(y, 1, 1) + n as i64, t),
    };
    day * 86400 + t - off
}

fn posix_at(p: &Posix, t: i64) -> (i64, bool, String) {
    let Some((dname, doff, a, b)) = &p.dst else { return (p.std_off, false, p.std.clone()) };
    let y = gmtime(t.max(0) as u64).year;
    let start = rule_time(*a, y, p.std_off);
    let end = rule_time(*b, y, *doff);
    let in_dst = if start < end { t >= start && t < end } else { !(t >= end && t < start) };
    if in_dst { (*doff, true, dname.clone()) } else { (p.std_off, false, p.std.clone()) }
}

fn be32(b: &[u8], o: usize) -> Option<i64> { b.get(o..o + 4).map(|x| i32::from_be_bytes([x[0], x[1], x[2], x[3]]) as i64) }
fn be64(b: &[u8], o: usize) -> Option<i64> { b.get(o..o + 8).map(|x| i64::from_be_bytes([x[0], x[1], x[2], x[3], x[4], x[5], x[6], x[7]])) }

/// Parse a TZif file (versions 1-4).
fn parse_tzif(b: &[u8]) -> Option<Zone> {
    if b.len() < 44 || &b[..4] != b"TZif" { return None; }
    let counts = |o: usize| -> Option<[usize; 6]> {
        let mut c = [0usize; 6];
        for (k, v) in c.iter_mut().enumerate() { *v = be32(b, o + 20 + 4 * k)? as u32 as usize; }
        Some(c)
    };
    let c = counts(0)?;
    let v1len = c[3] * 5 + c[4] * 6 + c[5] + c[2] * 8 + c[1] + c[0];
    let (hdr, tsz) = if b[4] >= b'2' { (44 + v1len, 8) } else { (0, 4) };
    let c = counts(hdr)?;
    let (isut, isstd, leap, timecnt, typecnt, charcnt) = (c[0], c[1], c[2], c[3], c[4], c[5]);
    let mut o = hdr + 44;
    let mut trans = Vec::with_capacity(timecnt);
    let times = o;
    o += timecnt * tsz;
    for k in 0..timecnt {
        let t = if tsz == 8 { be64(b, times + 8 * k)? } else { be32(b, times + 4 * k)? };
        trans.push((t, *b.get(o + k)?));
    }
    o += timecnt;
    let types_at = o;
    o += typecnt * 6;
    let chars = b.get(o..o + charcnt)?;
    let mut types = Vec::with_capacity(typecnt);
    for k in 0..typecnt {
        let e = types_at + 6 * k;
        let off = be32(b, e)?;
        let dst = *b.get(e + 4)? != 0;
        let ai = *b.get(e + 5)? as usize;
        let end = chars.get(ai..).and_then(|r| r.iter().position(|&x| x == 0)).map(|p| ai + p).unwrap_or(charcnt);
        types.push((off, dst, String::from_utf8_lossy(chars.get(ai..end).unwrap_or(b"")).into_owned()));
    }
    o += charcnt + leap * (tsz + 4) + isstd + isut;
    let footer = if tsz == 8 && b.get(o) == Some(&b'\n') {
        let rest = &b[o + 1..];
        let n = rest.iter().position(|&x| x == b'\n').unwrap_or(rest.len());
        core::str::from_utf8(&rest[..n]).ok().and_then(parse_posix)
    } else { None };
    if types.is_empty() { return None; }
    Some(Zone { trans, types, footer })
}

/// The zone in effect: $TZ (a zone name, ":name" or a POSIX rule), else /etc/localtime.
fn zone_spec() -> String {
    match crate::env::var("TZ") {
        Some(t) if !t.is_empty() => t,
        _ => String::from(":/etc/localtime"),
    }
}

fn load_zone(spec: &str) -> Option<Zone> {
    let name = spec.trim_start_matches(':');
    let path = if name.starts_with('/') { String::from(name) } else { alloc::format!("{}/{}", ZONEINFO, name) };
    if !name.contains("..") {
        if let Ok(b) = crate::fs::read(&path) { if let Some(z) = parse_tzif(&b) { return Some(z); } }
    }
    if spec.starts_with(':') { return None; }
    parse_posix(spec).map(|p| Zone { trans: Vec::new(), types: Vec::new(), footer: Some(p) })
}

/// Offset from UTC (seconds), DST flag and abbreviation at UTC time `t`.
pub fn zone_at(t: i64) -> (i64, bool, String) {
    let spec = zone_spec();
    let mut c = CACHE.lock();
    if c.as_ref().map(|x| x.0 != spec).unwrap_or(true) { *c = Some((spec.clone(), load_zone(&spec))); }
    let Some(z) = c.as_ref().and_then(|x| x.1.as_ref()) else { return (0, false, String::from("UTC")) };
    if z.types.is_empty() { return z.footer.as_ref().map(|p| posix_at(p, t)).unwrap_or((0, false, String::from("UTC"))); }
    match z.trans.iter().rposition(|x| x.0 <= t) {
        Some(i) if i + 1 == z.trans.len() && z.footer.is_some() => posix_at(z.footer.as_ref().unwrap(), t),
        Some(i) => z.types.get(z.trans[i].1 as usize).cloned().unwrap_or((0, false, String::from("UTC"))),
        None => {
            // before the first transition: the first standard-time type
            let ty = z.types.iter().find(|x| !x.1).unwrap_or(&z.types[0]);
            ty.clone()
        }
    }
}

/// Local broken-down time, UTC offset and zone abbreviation.
pub fn localtime(t: u64) -> (Tm, i64, String) {
    let (off, _, abbr) = zone_at(t as i64);
    (gmtime((t as i64 + off).max(0) as u64), off, abbr)
}

/// The configured zone name ("Europe/Rome"), from /etc/localtime.
pub fn zone_name() -> String {
    if let Ok(l) = crate::sys::readlink("/etc/localtime") {
        if let Some(p) = l.find("zoneinfo/") { return String::from(&l[p + 9..]); }
    }
    if let Ok(t) = crate::fs::read_to_string("/etc/timezone") { if !t.trim().is_empty() { return String::from(t.trim()); } }
    String::from("UTC")
}

/// (zone, country code, comment) from zone.tab, sorted by zone name.
pub fn zones() -> Vec<(String, String, String)> {
    let text = crate::fs::read_to_string(&alloc::format!("{}/zone.tab", ZONEINFO)).unwrap_or_default();
    let mut v: Vec<(String, String, String)> = text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 3 { return None; }
        Some((String::from(f[2]), String::from(f[0]), String::from(*f.get(3).unwrap_or(&""))))
    }).collect();
    v.sort();
    v
}

/// Country names from iso3166.tab.
pub fn countries() -> Vec<(String, String)> {
    let text = crate::fs::read_to_string(&alloc::format!("{}/iso3166.tab", ZONEINFO)).unwrap_or_default();
    text.lines().filter(|l| !l.starts_with('#')).filter_map(|l| l.split_once('\t').map(|(a, b)| (String::from(a), String::from(b)))).collect()
}

/// Make `zone` the system time zone (/etc/localtime + /etc/timezone).
pub fn set_zone(root: &str, zone: &str) -> Result<(), i64> {
    if zone.contains("..") { return Err(-22); }
    let target = alloc::format!("{}/{}", ZONEINFO, zone);
    if !crate::fs::exists(&alloc::format!("{}{}", root, target)) && !crate::fs::exists(&target) && zone != "UTC" { return Err(-2); }
    let lt = alloc::format!("{}/etc/localtime", root);
    let _ = crate::sys::unlink(&lt);
    let r = crate::sys::symlink(&target, &lt);
    if r < 0 { return Err(r); }
    let _ = crate::fs::write(&alloc::format!("{}/etc/timezone", root), alloc::format!("{}\n", zone).as_bytes());
    *CACHE.lock() = None;
    Ok(())
}

// ---------------------------------------------------------------- date and time in words

pub const WDAYS_LONG: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
pub const MONTHS_LONG: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];

/// UTC seconds of a local wall clock time.
pub fn from_local(wall: i64) -> i64 {
    let t = wall - zone_at(wall).0;
    wall - zone_at(t).0
}

/// The number of the ISO week and its year.
fn iso_week(tm: &Tm, yday: i64) -> (i64, i64) {
    let wd = (tm.wday as i64 + 6) % 7;
    let leap = |y: i64| (y % 4 == 0 && y % 100 != 0) || y % 400 == 0;
    let long = |y: i64| { let j = (days_from_civil(y, 1, 1) + 4).rem_euclid(7); j == 4 || (leap(y) && j == 3) };
    let w = (yday - 1 - wd + 10) / 7;
    if w < 1 { (tm.year - 1, if long(tm.year - 1) { 53 } else { 52 }) } else if w == 53 && !long(tm.year) { (tm.year + 1, 1) } else { (tm.year, w) }
}

/// strftime(3), with GNU's flags (`%-d`, `%_H`, `%^a`), `%:z` and `%3N`.
pub fn strftime(f: &str, t: i64, ns: u32, utc: bool) -> String {
    use alloc::format;
    let (off, _, abbr) = if utc { (0, false, String::from("UTC")) } else { zone_at(t) };
    let tm = gmtime((t + off).max(0) as u64);
    let yday = days_from_civil(tm.year, tm.month, tm.day) - days_from_civil(tm.year, 1, 1) + 1;
    let h12 = if tm.hour % 12 == 0 { 12 } else { tm.hour % 12 };
    let mut o = String::new();
    let c: Vec<char> = f.chars().collect();
    let mut i = 0;
    while i < c.len() {
        if c[i] != '%' || i + 1 == c.len() { o.push(c[i]); i += 1; continue; }
        let start = i; i += 1;
        let (mut pad, mut upper, mut colons, mut width) = (None, false, 0, 0usize);
        while i < c.len() { match c[i] { '-' | '_' | '0' => pad = Some(c[i]), '^' | '#' => upper = true, _ => break } i += 1; }
        while i < c.len() && c[i].is_ascii_digit() { width = width * 10 + c[i] as usize - 48; i += 1; }
        while i < c.len() && c[i] == ':' { colons += 1; i += 1; }
        if i < c.len() && (c[i] == 'E' || c[i] == 'O') { i += 1; }
        let Some(&k) = c.get(i) else { o.extend(&c[start..]); break }; i += 1;
        let n = |v: i64, w: usize, d: char| { let w = if width > 0 { width } else { w }; match pad.unwrap_or(d) { '-' => format!("{}", v), '_' => format!("{:w$}", v), _ => format!("{:0w$}", v) } };
        let sub = |f: &str| strftime(f, t, ns, utc);
        let s = match k {
            'Y' => n(tm.year, 1, '0'), 'C' => n(tm.year / 100, 2, '0'), 'y' => n(tm.year % 100, 2, '0'), 'm' => n(tm.month as i64, 2, '0'), 'd' => n(tm.day as i64, 2, '0'), 'e' => n(tm.day as i64, 2, '_'),
            'H' => n(tm.hour as i64, 2, '0'), 'k' => n(tm.hour as i64, 2, '_'), 'I' => n(h12 as i64, 2, '0'), 'l' => n(h12 as i64, 2, '_'), 'M' => n(tm.min as i64, 2, '0'), 'S' => n(tm.sec as i64, 2, '0'),
            'j' => n(yday, 3, '0'), 'u' => n(if tm.wday == 0 { 7 } else { tm.wday as i64 }, 1, '0'), 'w' => n(tm.wday as i64, 1, '0'), 's' => n(t, 1, '0'),
            'U' => n((yday + 6 - tm.wday as i64) / 7, 2, '0'), 'W' => n((yday + 6 - (tm.wday as i64 + 6) % 7) / 7, 2, '0'),
            'V' => n(iso_week(&tm, yday).1, 2, '0'), 'G' => n(iso_week(&tm, yday).0, 1, '0'), 'g' => n(iso_week(&tm, yday).0 % 100, 2, '0'),
            'N' => { let s = format!("{:09}", ns); if width > 0 && width < 9 { String::from(&s[..width]) } else { s } }
            'a' => String::from(WDAYS[tm.wday as usize]), 'A' => String::from(WDAYS_LONG[tm.wday as usize]), 'b' | 'h' => String::from(MONTHS[tm.month as usize - 1]), 'B' => String::from(MONTHS_LONG[tm.month as usize - 1]),
            'p' => String::from(if tm.hour < 12 { "AM" } else { "PM" }), 'P' => String::from(if tm.hour < 12 { "am" } else { "pm" }),
            'F' => sub("%Y-%m-%d"), 'D' | 'x' => sub("%m/%d/%y"), 'T' | 'X' => sub("%H:%M:%S"), 'R' => sub("%H:%M"), 'r' => sub("%I:%M:%S %p"), 'c' => sub("%a %b %e %H:%M:%S %Y"),
            'Z' => abbr.clone(),
            'z' => { let (s, a) = (if off < 0 { '-' } else { '+' }, off.abs()); match colons { 0 => format!("{}{:02}{:02}", s, a / 3600, a / 60 % 60), 1 => format!("{}{:02}:{:02}", s, a / 3600, a / 60 % 60), _ => format!("{}{:02}:{:02}:{:02}", s, a / 3600, a / 60 % 60, a % 60) } }
            'n' => String::from("\n"), 't' => String::from("\t"), '%' => String::from("%"),
            _ => c[start..i].iter().collect(),
        };
        if upper { o.push_str(&s.to_uppercase()); } else { o.push_str(&s); }
    }
    o
}

/// A date as people write it: `2026-12-24 18:30`, `2026-12-24T18:30:00Z`,
/// `24 Dec 2026`, `12/24/2026`, `@1700000000`, `tomorrow 9:00`, `next friday`,
/// `3 days ago`, `+2 hours`. Returns seconds and nanoseconds.
pub fn parse_when(text: &str, now: (i64, u32), utc: bool) -> Option<(i64, u32)> {
    let low = text.trim().to_lowercase();
    let frac = |f: &str| -> Option<u32> { if f.is_empty() || !f.bytes().all(|b| b.is_ascii_digit()) { return None; } let mut s = String::from(f); s.truncate(9); while s.len() < 9 { s.push('0'); } s.parse().ok() };
    if let Some(r) = low.strip_prefix('@') { return match r.split_once('.') { Some((a, b)) => Some((a.parse().ok()?, frac(b)?)), None => Some((r.parse().ok()?, 0)) }; }
    let mut zone: Option<i64> = if utc { Some(0) } else { None };
    let off = |t: i64| if utc { 0 } else { zone_at(t).0 };
    let wall = now.0 + off(now.0);
    let day0 = wall.div_euclid(86400);
    let g = gmtime(wall.max(0) as u64);
    let (mut y, mut m, mut d) = (g.year, g.month as i64, g.day as i64);
    let (mut date, mut clock): (bool, Option<i64>) = (false, None);
    let mut ns = None;
    let (mut months, mut days, mut secs) = (0i64, 0i64, 0i64);
    let mut wday: Option<(i64, i64)> = None;
    let mut fresh = true; // nothing but relative parts so far
    // "2026-12-24t18:30:00z" and "18:30:00+01:00" become words of their own
    let mut words: Vec<String> = Vec::new();
    for w in low.replace(',', " ").split_whitespace() {
        let b = w.as_bytes();
        let mut w = String::from(w);
        if b.len() > 10 && b[4] == b'-' && b[7] == b'-' && b[10] == b't' { words.push(String::from(&w[..10])); w = String::from(&w[11..]); }
        if w.contains(':') && w.as_bytes()[0].is_ascii_digit() {
            if let Some(i) = w.find(|c: char| c == '+' || c == '-' || c.is_ascii_alphabetic()) { let z = String::from(&w[i..]); words.push(String::from(&w[..i])); words.push(z); continue; }
        }
        words.push(w);
    }
    let name = |w: &str, l: &[&str]| if w.len() < 3 { None } else { l.iter().position(|n| { let n = n.to_lowercase(); n == w || n[..3] == *w || (w == "sept" && n == "september") || (w == "tues" && n == "tuesday") || (w == "thurs" && n == "thursday") }) };
    let mut i = 0;
    while i < words.len() {
        let w = words[i].as_str(); i += 1;
        let num = |x: &str| x.parse::<i64>().ok().filter(|_| x.bytes().all(|b| b.is_ascii_digit()));
        match w {
            "now" | "today" | "at" | "of" | "and" => { if w == "today" { fresh = true; } continue; }
            "yesterday" => { days -= 1; continue; } "tomorrow" => { days += 1; continue; }
            "midnight" => { clock = Some(0); fresh = false; continue; } "noon" => { clock = Some(43200); fresh = false; continue; }
            "z" | "utc" | "gmt" => { zone = Some(0); continue; }
            "am" | "pm" => { let c = clock?; let h = c / 3600; if !(1..=12).contains(&h) { return None; } clock = Some(c - h * 3600 + (h % 12 + if w == "pm" { 12 } else { 0 }) * 3600); continue; }
            _ => {}
        }
        // +0100, -05:30: a zone, once there is a time
        if clock.is_some() && w.len() >= 3 && (w.starts_with('+') || w.starts_with('-')) && !words.get(i).is_some_and(|n| n.starts_with(|c: char| c.is_ascii_alphabetic()) && name(n, &MONTHS_LONG).is_none()) {
            let x: String = w[1..].chars().filter(|c| *c != ':').collect(); let v = num(&x)?;
            let s = if x.len() <= 2 { v * 3600 } else { v / 100 * 3600 + v % 100 * 60 };
            zone = Some(if w.starts_with('-') { -s } else { s }); continue;
        }
        if w.contains(':') {
            let p: Vec<&str> = w.split(':').collect(); if p.len() > 3 { return None; }
            let (s, f) = p.get(2).map(|s| s.split_once(['.', ',']).map(|(a, b)| (a, Some(b))).unwrap_or((*s, None))).unwrap_or(("0", None));
            let (h, mi, s) = (num(p[0])?, num(p[1])?, num(s)?); if h > 24 || mi > 59 || s > 60 { return None; }
            if let Some(f) = f { ns = Some(frac(f)?); }
            clock = Some(h * 3600 + mi * 60 + s); fresh = false; continue;
        }
        let p: Vec<&str> = w.split('-').collect();
        if p.len() == 3 && !w.starts_with('-') {
            let mon = num(p[1]).or_else(|| name(p[1], &MONTHS_LONG).map(|x| x as i64 + 1))?;
            if p[0].len() > 2 { y = num(p[0])?; d = num(p[2])?; } else { d = num(p[0])?; y = num(p[2])?; }
            m = mon; date = true; fresh = false; continue;
        }
        let p: Vec<&str> = w.split('/').collect();
        if p.len() == 2 || p.len() == 3 { if p[0].len() > 2 && p.len() == 3 { y = num(p[0])?; m = num(p[1])?; d = num(p[2])?; } else { m = num(p[0])?; d = num(p[1])?; if let Some(x) = p.get(2) { y = num(x)?; if x.len() < 3 { y += if y < 69 { 2000 } else { 1900 }; } } } date = true; fresh = false; continue; }
        if let Some(k) = name(w, &MONTHS_LONG) {
            m = k as i64 + 1; date = true; fresh = false;
            if let Some(v) = words.get(i).and_then(|x| num(x)) { if v > 31 { y = v; } else { d = v; } i += 1; if let Some(v) = words.get(i).and_then(|x| num(x)).filter(|v| *v > 31) { y = v; i += 1; } }
            continue;
        }
        if let Some(k) = name(w, &WDAYS_LONG) { wday = Some((k as i64, 0)); fresh = false; continue; }
        let (n, unit) = match w {
            "next" => (1, words.get(i)?.clone()), "last" => (-1, words.get(i)?.clone()), "this" => (0, words.get(i)?.clone()),
            _ => {
                let cut = w.find(|c: char| c.is_ascii_alphabetic()).unwrap_or(w.len());
                if cut == 0 { (1, String::from(w)) } else {
                    let v: i64 = w[..cut].strip_prefix('+').unwrap_or(&w[..cut]).parse().ok()?;
                    let signed = !w.as_bytes()[0].is_ascii_digit();
                    if cut < w.len() { (v, String::from(&w[cut..])) } else {
                        let nx = words.get(i).cloned().unwrap_or_default();
                        if !signed {
                            // 20261224 [1830], 24 december, a year after a day and month
                            if w.len() == 8 { y = v / 10000; m = v / 100 % 100; d = v % 100; date = true; fresh = false; continue; }
                            if name(&nx, &MONTHS_LONG).is_some() { d = v; let k = name(&nx, &MONTHS_LONG)?; m = k as i64 + 1; i += 1; date = true; fresh = false; if let Some(v) = words.get(i).and_then(|x| num(x)).filter(|v| *v > 31) { y = v; i += 1; } continue; }
                            if nx == "am" || nx == "pm" { clock = Some(v * 3600); fresh = false; continue; }
                            if w.len() == 4 && !nx.starts_with(|c: char| c.is_ascii_alphabetic()) { if date && clock.is_some() { y = v; } else { if v / 100 > 23 || v % 100 > 59 { return None; } clock = Some(v / 100 * 3600 + v % 100 * 60); } fresh = false; continue; }
                        }
                        i += 1; (v, nx)
                    }
                }
            }
        };
        if matches!(w, "next" | "last" | "this") { i += 1; if let Some(k) = name(&unit, &WDAYS_LONG) { wday = Some((k as i64, n)); fresh = false; continue; } }
        let n = if words.get(i).is_some_and(|x| x == "ago") { i += 1; -n } else { n };
        match unit.trim_end_matches('s') {
            "sec" | "second" | "" if unit != "" => secs += n, "min" | "minute" => secs += n * 60, "hour" => secs += n * 3600,
            "day" => days += n, "week" => days += n * 7, "fortnight" => days += n * 14, "month" => months += n, "year" => months += n * 12,
            _ => return None,
        }
    }
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) { return None; }
    let mm = y * 12 + m - 1 + months;
    let mut day = days_from_civil(mm.div_euclid(12), mm.rem_euclid(12) as u32 + 1, 1) + d - 1 + days;
    if date && months == 0 && days == 0 && d > 28 && gmtime(day.max(0) as u64 * 86400).day as i64 != d { return None; }
    if let Some((k, n)) = wday { if !date { let cur = (day0 + 4).rem_euclid(7); let ahead = (k - cur).rem_euclid(7); day = day0 + days + ahead + match n { 1 if ahead == 0 => 7, -1 => -7, _ => 0 }; } }
    // a date without a time is midnight; a purely relative one keeps the clock
    let c = clock.unwrap_or(if fresh { wall.rem_euclid(86400) } else { 0 });
    let w = day * 86400 + c;
    let t = match zone { Some(z) => w - z, None => from_local(w) } + secs;
    Some((t, ns.unwrap_or(if fresh { now.1 } else { 0 })))
}
