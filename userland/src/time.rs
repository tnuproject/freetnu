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
