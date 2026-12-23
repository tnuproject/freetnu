//! What the shell and the separate programs share: test, printf, backslash
//! escapes, signal names.
use crate::{fs, sys};
use alloc::{format, string::{String, ToString}, vec::Vec};

pub const SIGNALS: [&str; 32] = ["EXIT", "HUP", "INT", "QUIT", "ILL", "TRAP", "ABRT", "BUS", "FPE", "KILL", "USR1", "SEGV", "USR2", "PIPE", "ALRM", "TERM",
    "STKFLT", "CHLD", "CONT", "STOP", "TSTP", "TTIN", "TTOU", "URG", "XCPU", "XFSZ", "VTALRM", "PROF", "WINCH", "IO", "PWR", "SYS"];

/// "9", "KILL" or "SIGKILL".
pub fn signal_number(s: &str) -> Option<i32> {
    if let Ok(n) = s.parse::<i32>() { return if (0..=64).contains(&n) { Some(n) } else { None }; }
    let u = s.to_uppercase();
    SIGNALS.iter().position(|n| *n == u.strip_prefix("SIG").unwrap_or(&u)).map(|n| n as i32)
}

/// Backslash escapes of echo -e and printf. `octal0`: \0nnn (echo, %b) as well
/// as \nnn. The bool: a \c was found, output ends there.
pub fn unescape(s: &str, octal0: bool) -> (String, bool) {
    let c: Vec<char> = s.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    let num = |i: &mut usize, radix: u32, max: usize| {
        let (mut v, mut n) = (0u32, 0);
        while n < max { match c.get(*i).and_then(|c| c.to_digit(radix)) { Some(d) => { v = v * radix + d; *i += 1; n += 1; } None => break } }
        if n > 0 { Some(v) } else { None }
    };
    while i < c.len() {
        if c[i] != '\\' || i + 1 == c.len() { o.push(c[i]); i += 1; continue; }
        i += 2;
        match c[i - 1] {
            'a' => o.push('\x07'), 'b' => o.push('\x08'), 'e' | 'E' => o.push('\x1b'), 'f' => o.push('\x0c'), 'n' => o.push('\n'), 'r' => o.push('\r'), 't' => o.push('\t'), 'v' => o.push('\x0b'),
            '\\' => o.push('\\'), 'c' => return (o, true),
            d @ '0'..='7' => { if !(octal0 && d == '0') { i -= 1; } o.push(crate::io::raw(num(&mut i, 8, 3).unwrap_or(0) as u8)); }
            'x' => match num(&mut i, 16, 2) { Some(v) => o.push(crate::io::raw(v as u8)), None => o.push_str("\\x") },
            'u' => o.push(num(&mut i, 16, 4).and_then(char::from_u32).unwrap_or('\u{fffd}')),
            'U' => o.push(num(&mut i, 16, 8).and_then(char::from_u32).unwrap_or('\u{fffd}')),
            x => { o.push('\\'); o.push(x); }
        }
    }
    (o, false)
}

fn number(s: &str, bad: &mut bool) -> i64 {
    let t = s.trim();
    if let Some(c) = t.strip_prefix('\'').or(t.strip_prefix('"')) { return c.chars().next().map_or(0, |c| c as i64); }
    let (neg, d) = match t.strip_prefix('-') { Some(d) => (true, d), None => (false, t.strip_prefix('+').unwrap_or(t)) };
    let (radix, d) = if let Some(h) = d.strip_prefix("0x").or(d.strip_prefix("0X")) { (16, h) } else if d.len() > 1 && d.starts_with('0') { (8, &d[1..]) } else { (10, d) };
    let good: String = d.chars().take_while(|c| c.is_digit(radix)).collect();
    if (good.len() != d.len() || good.is_empty()) && !t.is_empty() { *bad = true; }
    let v = u64::from_str_radix(&good, radix).unwrap_or(0) as i64;
    if neg { v.wrapping_neg() } else { v }
}

/// printf FORMAT ARGS: the text, and what was wrong with the arguments.
pub fn printf(format: &str, args: &[String]) -> (String, Vec<String>) {
    let f: Vec<char> = format.chars().collect();
    let mut errs = Vec::new();
    let mut out = String::new();
    let mut a = args.iter();
    loop {
        let before = a.len();
        let mut i = 0;
        while i < f.len() {
            if f[i] == '\\' {
                // one escape at a time, so that "\0451" reads three digits only
                let mut e = i + 2;
                if f.get(i + 1).is_some_and(|c| "01234567xuU".contains(*c)) { let max = match f[i + 1] { 'x' => 4, 'u' => 6, 'U' => 10, _ => 4 }; while e < f.len() && e < i + max && f[e].is_ascii_hexdigit() { e += 1; } }
                let (t, stop) = unescape(&f[i..e.min(f.len())].iter().collect::<String>(), false);
                out.push_str(&t);
                if stop { return (out, errs); }
                i = e;
                continue;
            }
            if f[i] != '%' { out.push(f[i]); i += 1; continue; }
            i += 1;
            if f.get(i) == Some(&'%') { out.push('%'); i += 1; continue; }
            let (mut left, mut zero, mut plus, mut space, mut alt) = (false, false, false, false, false);
            while let Some(c) = f.get(i) { match c { '-' => left = true, '0' => zero = true, '+' => plus = true, ' ' => space = true, '#' => alt = true, _ => break } i += 1; }
            let mut bad = false;
            let mut size = |i: &mut usize, a: &mut core::slice::Iter<String>| -> Option<i64> {
                if f.get(*i) == Some(&'*') { *i += 1; return Some(a.next().map_or(0, |s| number(s, &mut bad))); }
                let d: String = f[*i..].iter().take_while(|c| c.is_ascii_digit()).collect();
                *i += d.len();
                d.parse().ok()
            };
            let mut width = size(&mut i, &mut a).unwrap_or(0);
            if width < 0 { left = true; width = -width; }
            let prec = if f.get(i) == Some(&'.') { i += 1; Some(size(&mut i, &mut a).unwrap_or(0).max(0) as usize) } else { None };
            while f.get(i).is_some_and(|c| "hlLjzt".contains(*c)) { i += 1; }
            let Some(conv) = f.get(i).copied() else { errs.push(String::from("missing conversion")); return (out, errs) };
            i += 1;
            let arg = a.next();
            let (mut sign, mut numeric) = (String::new(), true);
            let mut body: String;
            let mut stop = false;
            match conv {
                's' => { numeric = false; body = arg.cloned().unwrap_or_default(); if let Some(p) = prec { body = body.chars().take(p).collect(); } }
                'b' => { numeric = false; let r = unescape(arg.map_or("", |s| s), true); body = r.0; stop = r.1; }
                'c' => { numeric = false; body = arg.and_then(|s| s.chars().next()).map(String::from).unwrap_or_default(); }
                'q' => { numeric = false; body = quote(arg.map_or("", |s| s)); }
                'd' | 'i' | 'u' | 'x' | 'X' | 'o' => {
                    let v = arg.map_or(0, |s| number(s, &mut bad));
                    if bad { errs.push(format!("{}: not a number", arg.unwrap())); }
                    body = match conv { 'd' | 'i' => format!("{}", v.unsigned_abs()), 'u' => format!("{}", v as u64), 'x' => format!("{:x}", v), 'X' => format!("{:X}", v), _ => format!("{:o}", v) };
                    if matches!(conv, 'd' | 'i') { if v < 0 { sign.push('-'); } else if plus { sign.push('+'); } else if space { sign.push(' '); } }
                    if alt && v != 0 { match conv { 'x' => sign.push_str("0x"), 'X' => sign.push_str("0X"), 'o' => body.insert(0, '0'), _ => {} } }
                    if let Some(p) = prec { while body.len() < p { body.insert(0, '0'); } zero = false; }
                }
                'f' | 'F' | 'e' | 'E' | 'g' | 'G' => {
                    let t = arg.map_or("0", |s| s.trim());
                    let v: f64 = if t.is_empty() { 0.0 } else { t.parse().unwrap_or_else(|_| { let mut b = false; let n = number(t, &mut b); if b { errs.push(format!("{}: not a number", t)); } n as f64 }) };
                    if v.is_sign_negative() { sign.push('-'); } else if plus { sign.push('+'); } else if space { sign.push(' '); }
                    body = float(if v.is_sign_negative() { -v } else { v }, conv, prec.unwrap_or(6), alt);
                }
                c => { errs.push(format!("%{}: no such conversion", c)); return (out, errs); }
            }
            let pad = (width as usize).saturating_sub(sign.chars().count() + body.chars().count());
            if left { out.push_str(&sign); out.push_str(&body); out.extend(core::iter::repeat(' ').take(pad)); }
            else if zero && numeric { out.push_str(&sign); out.extend(core::iter::repeat('0').take(pad)); out.push_str(&body); }
            else { out.extend(core::iter::repeat(' ').take(pad)); out.push_str(&sign); out.push_str(&body); }
            if stop { return (out, errs); }
        }
        if a.len() == 0 || a.len() == before { return (out, errs); }
    }
}

/// C's %f, %e and %g of a number that is not negative.
pub fn float(v: f64, conv: char, prec: usize, alt: bool) -> String {
    if v.is_nan() { return String::from("nan"); }
    if v.is_infinite() { return String::from("inf"); }
    let exp = |p: usize| -> (String, i32) { let s = format!("{:.*e}", p, v); let (m, e) = s.split_once('e').unwrap(); (m.to_string(), e.parse().unwrap_or(0)) };
    let show = |m: &str, e: i32| format!("{}e{}{:02}", m, if e < 0 { '-' } else { '+' }, e.abs());
    let s = match conv.to_ascii_lowercase() {
        'f' => format!("{:.*}", prec, v),
        'e' => { let (m, e) = exp(prec); show(&m, e) }
        _ => {
            let p = prec.max(1);
            let (m, e) = exp(p - 1);
            let trim = |s: String| if alt || !s.contains('.') { s } else { s.trim_end_matches('0').trim_end_matches('.').to_string() };
            if e < -4 || e >= p as i32 { show(&trim(m), e) } else { trim(format!("{:.*}", (p as i32 - 1 - e).max(0) as usize, v)) }
        }
    };
    if conv.is_ascii_uppercase() { s.to_uppercase() } else { s }
}

/// Text the shell reads back as one word.
pub fn quote(s: &str) -> String {
    if !s.is_empty() && s.chars().all(|c| c.is_alphanumeric() || "_-./:=@%+,".contains(c)) { return s.to_string(); }
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn is_unary(op: &str) -> bool { op.len() == 2 && op.starts_with('-') && "bcdefghknprstuwxzLNOGS".contains(&op[1..]) }
pub fn is_binary(op: &str) -> bool { matches!(op, "=" | "==" | "!=" | "<" | ">" | "-eq" | "-ne" | "-lt" | "-le" | "-gt" | "-ge" | "-nt" | "-ot" | "-ef") }

pub fn unary(op: &str, x: &str) -> bool {
    let kind = |k: u32| sys::stat(x).is_ok_and(|s| s.mode & sys::S_IFMT == k);
    let bit = |b: u32| sys::stat(x).is_ok_and(|s| s.mode & b != 0);
    match &op[1..] {
        "n" => !x.is_empty(), "z" => x.is_empty(),
        "e" => fs::exists(x), "f" => kind(sys::S_IFREG), "d" => kind(sys::S_IFDIR), "b" => kind(0o060000), "c" => kind(sys::S_IFCHR), "p" => kind(sys::S_IFIFO), "S" => kind(0o140000),
        "L" | "h" => sys::lstat(x).is_ok_and(|s| s.is_link()), "s" => sys::stat(x).is_ok_and(|s| s.size > 0),
        "r" => sys::access(x, 4), "w" => sys::access(x, 2), "x" => sys::access(x, 1),
        "u" => bit(0o4000), "g" => bit(0o2000), "k" => bit(0o1000),
        "O" => sys::stat(x).is_ok_and(|s| s.uid == sys::geteuid()), "G" => sys::stat(x).is_ok_and(|s| s.gid == sys::getegid()),
        "N" => sys::stat(x).is_ok_and(|s| s.mtime > s.atime),
        "t" => x.parse().is_ok_and(crate::io::is_tty),
        _ => false,
    }
}

pub fn binary(x: &str, op: &str, y: &str) -> Result<bool, String> {
    let int = |s: &str| s.trim().parse::<i64>().map_err(|_| format!("{}: not a whole number", s));
    let time = |p: &str| sys::stat(p).ok().map(|s| (s.mtime, s.mtime_ns));
    Ok(match op {
        "=" | "==" => x == y, "!=" => x != y, "<" => x < y, ">" => x > y,
        "-eq" => int(x)? == int(y)?, "-ne" => int(x)? != int(y)?, "-lt" => int(x)? < int(y)?, "-le" => int(x)? <= int(y)?, "-gt" => int(x)? > int(y)?, "-ge" => int(x)? >= int(y)?,
        "-nt" => time(x) > time(y), "-ot" => time(x) < time(y),
        "-ef" => match (sys::stat(x), sys::stat(y)) { (Ok(a), Ok(b)) => (a.dev, a.ino) == (b.dev, b.ino), _ => false },
        _ => return Err(format!("{}: no such operator", op)),
    })
}

/// test ARGS: 0 true, 1 false, 2 an error (reported).
pub fn test(name: &str, args: &[String]) -> i32 {
    let mut v: Vec<&str> = args.iter().map(|s| s.as_str()).collect();
    if name == "[" && v.pop() != Some("]") { crate::eprintln!("[: missing ]"); return 2; }
    let mut i = 0;
    let r = if v.is_empty() { Ok(false) } else { or(&v, &mut i, 0).and_then(|r| if i < v.len() { Err(format!("{}: unexpected", v[i])) } else { Ok(r) }) };
    match r { Ok(b) => !b as i32, Err(e) => { crate::eprintln!("{}: {}", name, e); 2 } }
}
fn or(v: &[&str], i: &mut usize, d: u32) -> Result<bool, String> { let mut r = and(v, i, d)?; while v.get(*i) == Some(&"-o") { *i += 1; let x = and(v, i, d)?; r |= x; } Ok(r) }
fn and(v: &[&str], i: &mut usize, d: u32) -> Result<bool, String> { let mut r = term(v, i, d)?; while v.get(*i) == Some(&"-a") { *i += 1; let x = term(v, i, d)?; r &= x; } Ok(r) }
fn term(v: &[&str], i: &mut usize, d: u32) -> Result<bool, String> {
    if d > 100 { return Err(String::from("nested too deeply")); }
    let left = v.len() - (*i).min(v.len());
    if left == 0 { return Err(String::from("argument expected")); }
    let x = v[*i];
    // an operator in the middle decides, whatever the first word looks like
    if left >= 3 && is_binary(v[*i + 1]) { *i += 3; return binary(x, v[*i - 2], v[*i - 1]); }
    if x == "!" && left > 1 { *i += 1; return Ok(!term(v, i, d + 1)?); }
    if x == "(" && left > 2 { *i += 1; let r = or(v, i, d + 1)?; if v.get(*i) != Some(&")") { return Err(String::from("missing )")); } *i += 1; return Ok(r); }
    if left >= 2 && is_unary(x) { *i += 2; return Ok(unary(x, v[*i - 1])); }
    *i += 1;
    Ok(!x.is_empty())
}
