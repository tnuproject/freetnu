//! Commands on lines of text.
use crate::files::Args;
use super::{err, for_inputs, lines_of, opts};
use core::cmp::Ordering;
use tnu::io::Reader;
use tnu::prelude::*;
use tnu::{fs, process, sys};

fn bad(name: &str, m: &str) -> i32 { eprintln!("{}: {}", name, m); 2 }

// --------------------------------------------------------------------- sort

struct Key { from: (usize, usize), to: Option<(usize, usize)>, f: String }

pub fn sort(a: &[String]) -> i32 {
    let o = opts(a, "ktoTS");
    let global: String = o.flags.iter().collect();
    let sep = o.val('t').map(|t| if t == "\\t" { '\t' } else { t.chars().next().unwrap_or('\t') });
    let mut keys = Vec::new();
    for (_, k) in o.vals.iter().filter(|v| v.0 == 'k') {
        let pos = |s: &str| -> Option<((usize, usize), String)> { let n: String = s.chars().take_while(|c| c.is_ascii_digit() || *c == '.').collect(); let (f, c) = n.split_once('.').unwrap_or((&n, "")); Some(((f.parse().ok()?, c.parse().unwrap_or(0)), s[n.len()..].to_string())) };
        let (x, y) = match k.split_once(',') { Some((x, y)) => (pos(x), Some(pos(y))), None => (pos(k), None) };
        let Some((from, f1)) = x.filter(|x| x.0 .0 > 0) else { return bad("sort", &format!("-k {}: not a key", k)) };
        let (to, f2) = match y { None => (None, String::new()), Some(Some((t, f))) => (Some(t), f), Some(None) => return bad("sort", &format!("-k {}: not a key", k)) };
        let f = f1 + &f2;
        keys.push(Key { from, to, f: if f.is_empty() { global.clone() } else { f } });
    }
    if keys.is_empty() { keys.push(Key { from: (1, 0), to: None, f: global.clone() }); }
    let whole = o.val('k').is_none();
    let zero = o.has('z');
    let mut all: Vec<String> = Vec::new();
    let st = for_inputs("sort", &o.rest, |_, d| if zero { all.extend(String::from_utf8_lossy(&d).split_terminator('\0').map(String::from)) } else { all.extend(lines_of(&d)) });
    if st != 0 { return 2; }
    // the part of the line each key looks at
    let part = |l: &str, k: &Key| -> String {
        if whole { return l.to_string(); }
        let c: Vec<char> = l.chars().collect();
        // where each field begins and ends (blanks before a field are part of it)
        let mut f = Vec::new();
        let mut i = 0;
        if let Some(s) = sep { loop { let e = c[i..].iter().position(|x| *x == s).map_or(c.len(), |p| i + p); f.push((i, e)); if e == c.len() { break; } i = e + 1; } }
        else { while i < c.len() { let s = i; while i < c.len() && c[i].is_whitespace() { i += 1; } while i < c.len() && !c[i].is_whitespace() { i += 1; } f.push((s, i)); } }
        let skip = |mut p: usize, e: usize| { if k.f.contains('b') || sep.is_none() && k.f.contains('n') { while p < e && c[p].is_whitespace() { p += 1; } } p };
        let Some((s, e)) = f.get(k.from.0 - 1).copied() else { return String::new() };
        let s = (skip(s, e) + k.from.1.saturating_sub(1)).min(c.len());
        let e = match k.to { None => c.len(), Some((n, 0)) => f.get(n.max(1) - 1).map_or(c.len(), |x| x.1), Some((n, ch)) => f.get(n.max(1) - 1).map_or(c.len(), |x| (skip(x.0, x.1) + ch).min(c.len())) };
        c[s..e.max(s)].iter().collect()
    };
    let number = |s: &str| -> f64 { let t = s.trim_start(); let n = t.char_indices().take_while(|(i, c)| c.is_ascii_digit() || *c == '.' || (*i == 0 && *c == '-')).count(); t[..n].parse().unwrap_or(0.0) };
    let human = |s: &str| -> f64 { let n = number(s); let u = s.trim_start().trim_start_matches(|c: char| c.is_ascii_digit() || c == '.' || c == '-').chars().next().and_then(|c| "KMGTPE".find(c.to_ascii_uppercase())).map_or(0, |p| p + 1); (0..u).fold(n, |n, _| n * 1024.0) };
    let cmp1 = |x: &str, y: &str, f: &str| -> Ordering {
        let r = if f.contains('n') { number(x).partial_cmp(&number(y)).unwrap_or(Ordering::Equal) }
            else if f.contains('h') { human(x).partial_cmp(&human(y)).unwrap_or(Ordering::Equal) }
            else if f.contains('g') { let p = |s: &str| s.trim().parse::<f64>().unwrap_or(f64::NEG_INFINITY); p(x).partial_cmp(&p(y)).unwrap_or(Ordering::Equal) }
            else if f.contains('V') { tnu::util::vercmp(x, y) }
            else {
                let n = |s: &str| -> String { let mut s = s.to_string(); if f.contains('b') { s = s.trim_start().to_string(); } if f.contains('d') { s.retain(|c| c.is_alphanumeric() || c.is_whitespace()); } if f.contains('f') { s = s.to_uppercase(); } s };
                if f.contains(|c| c == 'f' || c == 'd' || c == 'b') { n(x).cmp(&n(y)) } else { x.cmp(y) }
            };
        if f.contains('r') { r.reverse() } else { r }
    };
    let mut v: Vec<(Vec<String>, String)> = all.into_iter().map(|l| (if whole { Vec::new() } else { keys.iter().map(|k| part(&l, k)).collect() }, l)).collect();
    let by_keys = |x: &(Vec<String>, String), y: &(Vec<String>, String)| -> Ordering { if whole { return cmp1(&x.1, &y.1, &global); } for (i, k) in keys.iter().enumerate() { let r = cmp1(&x.0[i], &y.0[i], &k.f); if r != Ordering::Equal { return r; } } Ordering::Equal };
    let stable = o.has('s') || o.has('u');
    let full = |x: &(Vec<String>, String), y: &(Vec<String>, String)| by_keys(x, y).then_with(|| if stable { Ordering::Equal } else { let r = x.1.cmp(&y.1); if global.contains('r') { r.reverse() } else { r } });
    if o.has('c') || o.has('C') { for w in v.windows(2) { let r = by_keys(&w[0], &w[1]); if r == Ordering::Greater || (r == Ordering::Equal && o.has('u')) { if o.has('c') { eprintln!("sort: out of order: {}", w[1].1); } return 1; } } return 0; }
    v.sort_by(full);
    if o.has('u') { v.dedup_by(|b, a| by_keys(a, b) == Ordering::Equal); }
    let end = if zero { '\0' } else { '\n' };
    if let Some(f) = o.val('o') { let s: String = v.iter().map(|l| format!("{}{}", l.1, end)).collect(); return match fs::write(f, s.as_bytes()) { Ok(()) => 0, Err(e) => err("sort", f, e) }; }
    for l in v { print!("{}{}", l.1, end); }
    0
}

pub fn uniq(a: &[String]) -> i32 {
    let o = opts(a, "fsw");
    let n = |c| o.val(c).and_then(|v| v.parse::<usize>().ok());
    let (f, s, w) = (n('f').unwrap_or(0), n('s').unwrap_or(0), n('w').unwrap_or(usize::MAX));
    let key = |l: &str| -> String { let mut r = l; for _ in 0..f { r = r.trim_start(); r = &r[r.find(char::is_whitespace).unwrap_or(r.len())..]; } let k: String = r.chars().skip(s).take(w).collect(); if o.has('i') { k.to_lowercase() } else { k } };
    let mut out = String::new();
    let (mut cur, mut count): (Option<(String, String)>, usize) = (None, 0);
    let mut put = |c: &Option<(String, String)>, n: usize| if let Some((l, _)) = c { if (!o.has('d') || n > 1) && (!o.has('u') || n == 1) { if o.has('c') { out.push_str(&format!("{:7} ", n)); } out.push_str(l); out.push('\n'); if out.len() > 8192 && o.rest.len() < 2 { print!("{}", out); out.clear(); } } };
    let st = for_inputs("uniq", &o.rest[..o.rest.len().min(1)], |_, d| for l in lines_of(&d) { let k = key(&l); if cur.as_ref().is_some_and(|c| c.1 == k) { count += 1; } else { put(&cur, count); cur = Some((l, k)); count = 1; } });
    put(&cur, count);
    if let Some(f) = o.rest.get(1) { if let Err(e) = fs::write(f, out.as_bytes()) { return err("uniq", f, e); } } else { print!("{}", out); }
    st
}

pub fn cut(a: &[String]) -> i32 {
    let o = opts(a, "dfcb");
    let delim = o.val('d').and_then(|d| d.chars().next()).unwrap_or('\t');
    let out = o.long.iter().find_map(|l| l.strip_prefix("output-delimiter=")).map_or(delim.to_string(), String::from);
    let Some((kind, list)) = ['f', 'c', 'b'].iter().find_map(|k| o.val(*k).map(|v| (*k, v))) else { return bad("cut", "one of -b, -c, -f is needed") };
    let mut rs = Vec::new();
    for r in list.split(|c| c == ',' || c == ' ') {
        let p = |s: &str, d: usize| if s.is_empty() { Some(d) } else { s.parse::<usize>().ok().filter(|n| *n > 0) };
        let (x, y) = match r.split_once('-') { Some((x, y)) if r != "-" => (p(x, 1), p(y, usize::MAX)), _ => { let n = p(r, 0); (n, n) } };
        match (x, y) { (Some(x), Some(y)) if x > 0 && x <= y => rs.push((x, y)), _ => return bad("cut", &format!("{}: not a list", list)) }
    }
    let not = o.lng("complement");
    let on = |i: usize| rs.iter().any(|(x, y)| i >= *x && i <= *y) != not;
    for_inputs("cut", &o.rest, |_, d| for l in d.strip_suffix(b"\n").unwrap_or(&d).split(|c| *c == b'\n') {
        if d.is_empty() { break; }
        let t = String::from_utf8_lossy(l);
        if kind == 'f' {
            if !t.contains(delim) { if !o.has('s') { println!("{}", t); } continue; }
            let v: Vec<&str> = t.split(delim).enumerate().filter(|(i, _)| on(i + 1)).map(|(_, p)| p).collect();
            println!("{}", v.join(&out));
        } else if kind == 'c' { println!("{}", t.chars().enumerate().filter(|(i, _)| on(i + 1)).map(|(_, c)| c).collect::<String>()); }
        else { let b: Vec<u8> = l.iter().enumerate().filter(|(i, _)| on(i + 1)).map(|(_, c)| *c).collect(); println!("{}", String::from_utf8_lossy(&b)); }
    })
}

pub fn tr(a: &[String]) -> i32 {
    let o = opts(a, "");
    // the characters of a set; [c*n] is given as is, [c*] fills up
    let set = |s: &str, len: usize| -> Result<Vec<char>, String> {
        let c: Vec<char> = { let r: Vec<char> = s.chars().collect(); let (mut v, mut i) = (Vec::new(), 0); while i < r.len() { if r[i] == '\\' && i + 1 < r.len() { let mut e = i + 2; if r[i + 1].is_digit(8) { while e < r.len() && e < i + 4 && r[e].is_digit(8) { e += 1; } } let t: String = r[i..e].iter().collect(); let u = tnu::posix::unescape(&t, false).0; v.extend(if u == t { r[i + 1..e].to_vec() } else { u.chars().collect() }); i = e; } else { v.push(r[i]); i += 1; } } v };
        let (mut v, mut i, mut fill) = (Vec::new(), 0, None);
        while i < c.len() {
            if c[i] == '[' && c.get(i + 1) == Some(&':') { if let Some(e) = c[i + 2..].windows(2).position(|w| w == [':', ']']) {
                let n: String = c[i + 2..i + 2 + e].iter().collect();
                let f: fn(&char) -> bool = match n.as_str() { "alpha" => |c| c.is_ascii_alphabetic(), "digit" => |c| c.is_ascii_digit(), "alnum" => |c| c.is_ascii_alphanumeric(), "upper" => |c| c.is_ascii_uppercase(), "lower" => |c| c.is_ascii_lowercase(), "space" => |c| c.is_ascii_whitespace() || *c == '\x0b', "blank" => |c| matches!(c, ' ' | '\t'), "punct" => |c| c.is_ascii_punctuation(), "cntrl" => |c| c.is_ascii_control(), "xdigit" => |c| c.is_ascii_hexdigit(), "print" => |c| c.is_ascii_graphic() || *c == ' ', "graph" => |c| c.is_ascii_graphic(), _ => return Err(format!("[:{}:]: no such class", n)) };
                v.extend((0u8..128).map(char::from).filter(f));
                i += e + 4;
                continue;
            } }
            if c[i] == '[' && c.get(i + 2) == Some(&'*') { if let Some(e) = c[i + 3..].iter().position(|x| *x == ']') { let n: String = c[i + 3..i + 3 + e].iter().collect(); if n.is_empty() || n == "0" { fill = Some((v.len(), c[i + 1])); } else if let Ok(n) = n.parse::<usize>() { v.extend(core::iter::repeat(c[i + 1]).take(n.min(65536))); } i += e + 4; continue; } }
            if c.get(i + 1) == Some(&'-') && i + 2 < c.len() { if c[i + 2] < c[i] { return Err(String::from("range in the wrong order")); } v.extend(c[i]..=c[i + 2]); i += 3; continue; }
            v.push(c[i]);
            i += 1;
        }
        if let Some((p, ch)) = fill { while v.len() < len { v.insert(p, ch); } }
        Ok(v)
    };
    let (del, squeeze, comp) = (o.has('d'), o.has('s'), o.has('c') || o.has('C'));
    let Some(s1) = o.rest.first() else { return bad("tr", "missing operand") };
    let s1 = match set(s1, 0) { Ok(s) => s, Err(e) => return bad("tr", &e) };
    let s2 = match o.rest.get(1).map(|s| set(s, s1.len())) { None => None, Some(Ok(s)) => Some(s), Some(Err(e)) => return bad("tr", &e) };
    if s2.is_none() && !del && !squeeze { return bad("tr", "two sets are needed"); }
    if s2.as_ref().is_some_and(|s| s.is_empty()) { return bad("tr", "the second set is empty"); }
    let inside = |c: char| s1.contains(&c) != comp;
    let last_set = s2.as_ref().unwrap_or(&s1);
    let mut last = None;
    let mut b = vec![0u8; 65536];
    let mut keep = 0; // the beginning of a character cut in two
    loop {
        let n = sys::read(0, &mut b[keep..]);
        let end = n <= 0;
        let have = keep + n.max(0) as usize;
        let good = if end { have } else { match core::str::from_utf8(&b[..have]) { Ok(_) => have, Err(e) if e.error_len().is_none() => e.valid_up_to(), Err(_) => have } };
        let mut out = String::with_capacity(good);
        for ch in String::from_utf8_lossy(&b[..good]).chars() {
            let hit = inside(ch);
            if del { if hit { continue; } if !squeeze { out.push(ch); continue; } }
            let c = match &s2 { Some(s) if hit && !del => if comp { *s.last().unwrap() } else { let i = s1.iter().rposition(|x| *x == ch).unwrap(); s[i.min(s.len() - 1)] }, _ => ch };
            if squeeze && last == Some(c) && (if s2.is_some() { last_set.contains(&c) } else { hit }) { continue; }
            out.push(c);
            last = Some(c);
        }
        print!("{}", out);
        b.copy_within(good..have, 0);
        keep = have - good;
        if end || tnu::io::output_error().is_some() { return 0; }
    }
}

pub fn wc(a: &[String]) -> i32 {
    let o = match Args::parse("wc", "[-clLmw] [file ...]", a, "lwmcL", &[("lines", 'l'), ("words", 'w'), ("chars", 'm'), ("bytes", 'c'), ("max-line-length", 'L')]) { Ok(o) => o, Err(c) => return c };
    let mut on = ['l', 'w', 'm', 'c', 'L'].map(|c| o.has(c));
    if !on.contains(&true) { on = [true, true, false, true, false]; }
    let one = on.iter().filter(|x| **x).count() == 1;
    let show = |v: [u64; 5], name: &str, w: usize| { let s: Vec<String> = v.iter().zip(on).filter(|x| x.1).map(|x| format!("{:>w$}", x.0)).collect(); println!("{}{}{}", s.join(" "), if name.is_empty() { "" } else { " " }, name) };
    let mut tot = [0u64; 5];
    let mut rows = Vec::new();
    let mut st = 0;
    let dash = [String::from("-")];
    let mut b = vec![0u8; 256 << 10];
    for f in if o.rest.is_empty() { &dash[..] } else { &o.rest } {
        let fd = if f == "-" { 0 } else { let r = sys::open(f, sys::O_RDONLY, 0); if r < 0 { st = err("wc", f, r); continue; } r as i32 };
        let mut v = [0u64; 5]; let (mut word, mut col) = (false, 0u64);
        // the size of a file is known without reading it
        let size = if on == [false, false, false, true, false] { sys::fstat(fd).ok().filter(|s| s.is_file() && s.size > 0) } else { None };
        if let Some(s) = size { v[3] = s.size.saturating_sub(sys::lseek(fd, 0, 1).max(0) as u64); } else {
            loop {
                let k = sys::read(fd, &mut b);
                if k == -4 { continue; }
                if k < 0 { st = err("wc", f, k); }
                if k <= 0 { break; }
                let d = &b[..k as usize]; v[3] += k as u64;
                if !on[1] && !on[2] && !on[4] { v[0] += d.iter().filter(|c| **c == b'\n').count() as u64; continue; }
                for &c in d {
                    if c == b'\n' { v[0] += 1; v[4] = v[4].max(col); col = 0; } else if c & 0xc0 != 0x80 { col += 1; }
                    if c & 0xc0 != 0x80 { v[2] += 1; }
                    let sp = matches!(c, b' ' | 9..=13); if !sp && !word { v[1] += 1; } word = !sp;
                }
            }
            v[4] = v[4].max(col);
        }
        if fd != 0 { sys::close(fd); }
        for i in 0..4 { tot[i] += v[i]; }
        tot[4] = tot[4].max(v[4]);
        rows.push((v, if o.rest.is_empty() { String::new() } else { f.clone() }));
    }
    let w = if one && rows.len() < 2 { 1 } else { rows.iter().map(|r| r.0[3]).sum::<u64>().to_string().len().max(if o.rest.is_empty() { 7 } else { 1 }) };
    for (v, n) in &rows { show(*v, n, w); }
    if o.rest.len() > 1 { show(tot, "total", w); }
    st
}

/// head -5 means head -n 5.
fn old_count(a: &[String]) -> Vec<String> { a.iter().enumerate().flat_map(|(i, s)| if i == 1 && s.len() > 1 && s.starts_with('-') && s[1..].bytes().all(|c| c.is_ascii_digit()) { vec![String::from("-n"), s[1..].to_string()] } else { vec![s.clone()] }).collect() }
fn count(s: &str) -> Option<i64> { let (d, m) = match s.chars().last()? { 'k' | 'K' => (&s[..s.len() - 1], 1024), 'M' => (&s[..s.len() - 1], 1 << 20), 'G' => (&s[..s.len() - 1], 1 << 30), 'b' => (&s[..s.len() - 1], 512), _ => (s, 1) }; Some(d.parse::<i64>().ok()? * m) }

pub fn head(a: &[String]) -> i32 {
    let o = match Args::parse("head", "[-qv] [-n lines | -c bytes] [file ...]", &old_count(a), "n:c:qv", &[("lines", 'n'), ("bytes", 'c'), ("quiet", 'q'), ("silent", 'q'), ("verbose", 'v')]) { Ok(o) => o, Err(c) => return c };
    let bytes = o.val('c').is_some();
    let v = o.val('c').or(o.val('n')).unwrap_or("10");
    let Some(n) = count(v) else { return bad("head", &format!("{}: not a number", v)) };
    let files = if o.rest.is_empty() { vec![String::from("-")] } else { o.rest.clone() };
    let titles = (files.len() > 1 || o.has('v')) && !o.has('q');
    let mut st = 0;
    for (k, f) in files.iter().enumerate() {
        let fd = if f == "-" { 0 } else { sys::open(f, sys::O_RDONLY, 0) };
        if fd < 0 { st = err("head", f, fd); continue; }
        let fd = fd as i32;
        if titles { println!("{}==> {} <==", if k > 0 { "\n" } else { "" }, if f == "-" { "standard input" } else { f }); }
        tnu::io::flush();
        if n < 0 {
            let d = Reader::new(fd).read_all();
            let e = if bytes { d.len().saturating_sub(-n as usize) } else { let mut e = d.len(); let mut left = -n; if e > 0 && d[e - 1] == b'\n' { e -= 1; } else if e > 0 { } while left > 0 { match d[..e].iter().rposition(|c| *c == b'\n') { Some(p) => e = p, None => { e = 0; left = 0; } } left -= 1; } if e > 0 { e + 1 } else { 0 } };
            tnu::io::write_all(1, &d[..e.min(d.len())]);
        } else {
            let mut left = n as usize;
            let mut b = [0u8; 8192];
            while left > 0 {
                let r = sys::read(fd, &mut b[..if bytes { left.min(8192) } else { 8192 }]);
                if r < 0 { st = err("head", f, r); }
                if r <= 0 { break; }
                let mut e = r as usize;
                if bytes { left -= e; } else { for (i, c) in b[..e].iter().enumerate() { if *c == b'\n' { left -= 1; if left == 0 { e = i + 1; break; } } } if left == 0 { sys::lseek(fd, e as i64 - r, 1); } }
                if !tnu::io::write_all(1, &b[..e]) { return 1; }
            }
        }
        if fd != 0 { sys::close(fd); }
    }
    st
}

/// Where the last `n` lines (or bytes) of `d` begin; None if it holds fewer.
fn last_of(d: &[u8], n: usize, bytes: bool) -> Option<usize> {
    if bytes { return d.len().checked_sub(n); }
    if n == 0 { return Some(d.len()); }
    let e = if d.last() == Some(&b'\n') { d.len() - 1 } else { d.len() };
    d[..e].iter().enumerate().rev().filter(|c| *c.1 == b'\n').nth(n - 1).map(|c| c.0 + 1)
}

/// The end of a file to standard output: read from its end when it can be, and
/// never held whole.
fn tail_of(fd: i32, n: usize, bytes: bool, from_start: bool) -> bool {
    let mut b = vec![0u8; 256 << 10];
    let copy = |b: &mut [u8]| loop { let k = sys::read(fd, b); if k == -4 { continue; } if k <= 0 { return true; } if !tnu::io::write_all(1, &b[..k as usize]) { return false; } };
    if from_start {
        let mut left = n.max(1) - 1;
        while left > 0 {
            let k = sys::read(fd, &mut b); if k == -4 { continue; } if k <= 0 { return true; }
            let d = &b[..k as usize];
            let at = if bytes { let t = left.min(d.len()); left -= t; t } else { let mut e = d.len(); for (i, c) in d.iter().enumerate() { if *c == b'\n' { left -= 1; if left == 0 { e = i + 1; break; } } } e };
            if left == 0 && !tnu::io::write_all(1, &d[at..]) { return false; }
        }
        return copy(&mut b);
    }
    let here = sys::lseek(fd, 0, 1);
    let size = if here >= 0 && sys::fstat(fd).is_ok_and(|s| s.is_file() && s.size > 0) { sys::lseek(fd, 0, 2) } else { -1 };
    // (a file of the kernel's may have a size but no end to go to: read it through)
    if size <= 0 && here >= 0 { sys::lseek(fd, here, 0); }
    if size > 0 {
        // back in growing steps until enough lines are there
        let (mut step, mut d) = (if bytes { n as i64 } else { 64 << 10 }, Vec::new());
        loop {
            let from = (size - step).max(here); d.clear(); sys::lseek(fd, from, 0);
            while (d.len() as i64) < size - from { let k = sys::read(fd, &mut b); if k <= 0 { break; } d.extend_from_slice(&b[..k as usize]); }
            match last_of(&d, n, bytes) { Some(s) => return tnu::io::write_all(1, &d[s..]), None if from <= here => return tnu::io::write_all(1, &d), None => step *= 8 }
        }
    }
    let mut d: Vec<u8> = Vec::new(); let mut limit = 4 << 20;
    loop {
        let k = sys::read(fd, &mut b); if k == -4 { continue; } if k <= 0 { break; }
        d.extend_from_slice(&b[..k as usize]);
        if d.len() > limit { if let Some(s) = last_of(&d, n + 1, bytes) { d.drain(..s); } limit = (d.len() * 2).max(4 << 20); }
    }
    tnu::io::write_all(1, &d[last_of(&d, n, bytes).unwrap_or(0)..])
}

pub fn tail(a: &[String]) -> i32 {
    let o = match Args::parse("tail", "[-fFqv] [-n [+]lines | -c [+]bytes] [-s seconds] [--pid=pid] [file ...]", &old_count(a), "n:c:s:fFqv\x01:\x02", &[("lines", 'n'), ("bytes", 'c'), ("sleep-interval", 's'), ("follow?", 'f'), ("quiet", 'q'), ("silent", 'q'), ("verbose", 'v'), ("pid", '\x01'), ("retry", '\x02')]) { Ok(o) => o, Err(c) => return c };
    let byname = o.has('F') || o.val('f') == Some("name");
    let pause = (o.val('s').and_then(|s| s.parse::<f64>().ok()).unwrap_or(0.3).max(0.01) * 1000.0) as u64;
    let pid = o.val('\x01').and_then(|p| p.parse::<i32>().ok());
    let bytes = o.val('c').is_some();
    let v = o.val('c').or(o.val('n')).unwrap_or("10");
    let from_start = v.starts_with('+');
    let Some(n) = count(v.trim_start_matches(|c| c == '+' || c == '-')).map(|n| n.max(0) as usize) else { return bad("tail", &format!("{}: not a number", v)) };
    let files = if o.rest.is_empty() { vec![String::from("-")] } else { o.rest.clone() };
    let titles = (files.len() > 1 || o.has('v')) && !o.has('q');
    let mut st = 0;
    for (k, f) in files.iter().enumerate() {
        let fd = if f == "-" { 0 } else { sys::open(f, sys::O_RDONLY, 0) };
        if fd < 0 { st = err("tail", f, fd); continue; }
        if titles { println!("{}==> {} <==", if k > 0 { "\n" } else { "" }, if f == "-" { "standard input" } else { f }); }
        tnu::io::flush();
        if !tail_of(fd as i32, n, bytes, from_start) { return 1; }
        if fd > 0 { sys::close(fd as i32); }
    }
    if !(o.has('f') || o.has('F')) { return st; }
    // follow: what is added; from the start again when the file is a new or shorter one
    let mut at: Vec<(u64, u64)> = files.iter().map(|f| sys::stat(f).map_or((0, 0), |s| (s.ino, s.size))).collect();
    let mut shown = files.len() - 1;
    loop {
        sys::sleep_ms(pause as _);
        if pid.is_some_and(|p| sys::kill(p, 0) == -3) { return st; }
        for (k, f) in files.iter().enumerate() {
            let Ok(s) = sys::stat(f) else { continue };
            if s.ino != at[k].0 && byname || s.size < at[k].1 { at[k] = (s.ino, 0); }
            if s.size <= at[k].1 { continue; }
            let Ok(h) = fs::File::open(f) else { continue };
            sys::lseek(h.fd, at[k].1 as i64, 0);
            let d = h.read_all();
            if titles && shown != k { print!("\n==> {} <==\n", f); shown = k; }
            tnu::io::flush();
            if !tnu::io::write_all(1, &d) { return 1; }
            at[k].1 += d.len() as u64;
        }
    }
}

pub fn tee(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.has('i') { sys::signal(2, sys::Sig::Ignore); }
    let mut st = 0;
    let mut files = vec![(1, String::from("standard output"))];
    for p in &o.rest { let fd = sys::open(p, sys::O_WRONLY | sys::O_CREAT | if o.has('a') { sys::O_APPEND } else { sys::O_TRUNC }, 0o666); if fd < 0 { st = err("tee", p, fd); } else { files.push((fd as i32, p.clone())); } }
    let mut b = [0u8; 65536];
    loop {
        let n = sys::read(0, &mut b);
        if n <= 0 { return st; }
        files.retain(|(fd, p)| { let ok = tnu::io::write_all(*fd, &b[..n as usize]); if !ok { eprintln!("tee: {}: write error", p); st = 1; } ok });
        if files.is_empty() { return st; }
    }
}

pub fn paste(a: &[String]) -> i32 {
    let o = opts(a, "d");
    let d: Vec<char> = tnu::posix::unescape(o.val('d').unwrap_or("\t"), true).0.chars().collect();
    let sep = |i: usize| if d.is_empty() { String::new() } else { let c = d[i % d.len()]; if c == '\0' { String::new() } else { c.to_string() } };
    let mut v = Vec::new();
    let st = for_inputs("paste", &o.rest, |_, d| v.push(lines_of(&d)));
    if o.has('s') { for f in &v { let mut s = String::new(); for (i, l) in f.iter().enumerate() { if i > 0 { s.push_str(&sep(i - 1)); } s.push_str(l); } println!("{}", s); } return st; }
    if o.rest.len() > 1 && o.rest.iter().all(|f| f == "-") { let k = v.len(); let all: Vec<String> = v.concat(); v = (0..k).map(|i| all.iter().skip(i).step_by(k).cloned().collect()).collect(); }
    for r in 0..v.iter().map(|f| f.len()).max().unwrap_or(0) { let mut s = String::new(); for (i, f) in v.iter().enumerate() { if i > 0 { s.push_str(&sep(i - 1)); } s.push_str(f.get(r).map_or("", |l| l)); } println!("{}", s); }
    st
}

pub fn comm(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.rest.len() != 2 { return bad("comm", "two files are needed"); }
    let mut v = Vec::new();
    if for_inputs("comm", &o.rest, |_, d| v.push(lines_of(&d))) != 0 { return 1; }
    let (hide, tab) = ([o.has('1'), o.has('2'), o.has('3')], |n: usize| "\t".repeat(n));
    let (mut i, mut j) = (0, 0);
    while i < v[0].len() || j < v[1].len() {
        let c = match (v[0].get(i), v[1].get(j)) { (Some(x), Some(y)) => x.cmp(y), (Some(_), None) => Ordering::Less, _ => Ordering::Greater };
        let (k, l) = match c { Ordering::Less => { i += 1; (0, &v[0][i - 1]) } Ordering::Greater => { j += 1; (1, &v[1][j - 1]) } _ => { i += 1; j += 1; (2, &v[0][i - 1]) } };
        if !hide[k] { println!("{}{}", tab((0..k).filter(|c| !hide[*c]).count()), l); }
    }
    0
}

pub fn fold(a: &[String]) -> i32 {
    let o = opts(&old_count(a).iter().map(|s| if s == "-n" { String::from("-w") } else { s.clone() }).collect::<Vec<_>>(), "w");
    let w = o.val('w').and_then(|v| v.parse::<usize>().ok()).unwrap_or(80).max(1);
    for_inputs("fold", &o.rest, |_, d| for l in lines_of(&d) {
        let mut c: Vec<char> = l.chars().collect();
        while c.len() > w { let cut = if o.has('s') { c[..w].iter().rposition(|c| c.is_whitespace()).map_or(w, |p| p + 1) } else { w }; println!("{}", c.drain(..cut).collect::<String>()); }
        println!("{}", c.iter().collect::<String>());
    })
}

pub fn tac(a: &[String]) -> i32 { let o = opts(a, ""); for_inputs("tac", &o.rest, |_, d| for l in lines_of(&d).iter().rev() { println!("{}", l); }) }

pub fn expand(a: &[String]) -> i32 {
    let back = a[0].ends_with("unexpand");
    let o = opts(a, "t");
    let t = o.val('t').and_then(|v| v.parse::<usize>().ok()).unwrap_or(8).max(1);
    for_inputs(&a[0], &o.rest, |_, d| for l in lines_of(&d) {
        let mut s = String::new();
        if back {
            let all = o.has('a') || o.val('t').is_some();
            let (mut col, mut sp, mut lead) = (0, 0, true);
            for c in l.chars() {
                if c == ' ' && (lead || all) { sp += 1; col += 1; if col % t == 0 { s.push(if sp > 1 || lead { '\t' } else { ' ' }); sp = 0; } continue; }
                if c == '\t' { s.push('\t'); col = (col / t + 1) * t; sp = 0; continue; }
                s.push_str(&" ".repeat(sp)); sp = 0; lead = false; s.push(c); col += 1;
            }
            s.push_str(&" ".repeat(sp));
        } else { let mut col = 0; for c in l.chars() { if c == '\t' { let n = t - col % t; s.push_str(&" ".repeat(n)); col += n; } else { s.push(c); col += 1; } } }
        println!("{}", s);
    })
}

pub fn strings(a: &[String]) -> i32 {
    let o = opts(&old_count(a), "nt");
    let min = o.val('n').and_then(|v| v.parse::<usize>().ok()).unwrap_or(4).max(1);
    for_inputs("strings", &o.rest, |_, d| { let mut s = 0; for i in 0..=d.len() { if i < d.len() && (d[i] == b'\t' || (0x20..0x7f).contains(&d[i])) { continue; } if i - s >= min { let t = String::from_utf8_lossy(&d[s..i]); match o.val('t') { Some("x") => println!("{:7x} {}", s, t), Some("d") => println!("{:7} {}", s, t), _ => println!("{}", t) } } s = i + 1; } })
}

pub fn split(a: &[String]) -> i32 {
    let o = opts(a, "lba");
    let len = o.val('a').and_then(|v| v.parse::<usize>().ok()).unwrap_or(2).clamp(1, 8);
    let by = match (o.val('b'), o.val('l')) { (Some(b), _) => (true, count(b)), (_, Some(l)) => (false, count(l)), _ => (false, Some(1000)) };
    let Some(n) = by.1.filter(|n| *n > 0) else { return bad("split", "bad size") };
    let prefix = o.rest.get(1).map_or("x", |s| s);
    let mut st = 0;
    let r = for_inputs("split", &o.rest[..o.rest.len().min(1)], |_, d| {
        let (mut pos, mut k) = (0, 0usize);
        while pos < d.len() && st == 0 {
            let e = if by.0 { (pos + n as usize).min(d.len()) } else { d[pos..].iter().enumerate().filter(|c| *c.1 == b'\n').nth(n as usize - 1).map_or(d.len(), |c| pos + c.0 + 1) };
            let (mut s, mut x) = (String::new(), k);
            for _ in 0..len { if o.has('d') { s.insert(0, char::from(b'0' + (x % 10) as u8)); x /= 10; } else { s.insert(0, char::from(b'a' + (x % 26) as u8)); x /= 26; } }
            if x > 0 { st = bad("split", "too many pieces"); break; }
            let f = format!("{}{}", prefix, s);
            if let Err(e) = fs::write(&f, &d[pos..e]) { st = err("split", &f, e); }
            pos = e;
            k += 1;
        }
    });
    st.max(r)
}

// --------------------------------------------------------------------- grep

/// Is `p` in `b`?
fn has(b: &[u8], p: &[u8]) -> bool {
    let Some((&first, rest)) = p.split_first() else { return true };
    let mut at = 0;
    while let Some(i) = b[at..].iter().position(|&c| c == first) {
        at += i + 1;
        if b[at..].starts_with(rest) { return true; }
    }
    false
}

pub fn grep(a: &[String]) -> i32 {
    // options that take a value and may be written with = or apart
    let mut args = vec![a[0].clone()];
    let mut incl = Vec::new();
    let mut excl = Vec::new();
    let mut color = false;
    for s in &a[1..] { if let Some(p) = s.strip_prefix("--include=") { incl.push(p.to_string()); } else if let Some(p) = s.strip_prefix("--exclude=") { excl.push(p.to_string()); } else if let Some(c) = s.strip_prefix("--color") { color = c != "=never" && (c == "=always" || tnu::io::is_tty(1)); } else { args.push(match s.as_str() { "--ignore-case" => "-i", "--invert-match" => "-v", "--count" => "-c", "--quiet" | "--silent" => "-q", "--line-number" => "-n", "--recursive" => "-r", "--files-with-matches" => "-l", "--only-matching" => "-o", "--fixed-strings" => "-F", "--extended-regexp" => "-E", "--word-regexp" => "-w", "--line-regexp" => "-x", "--no-messages" => "-s", "--no-filename" => "-h", "--with-filename" => "-H", "--text" => "-a", "--max-count" => "-m", s => s }.to_string()); } }
    let o = opts(&args, "efmABC");
    let mut rest = o.rest.clone();
    let mut pats: Vec<String> = Vec::new();
    for (k, v) in &o.vals { match k { 'e' => pats.extend(v.split('\n').map(String::from)), 'f' => match fs::read_to_string(v) { Ok(t) => pats.extend(t.lines().map(String::from)), Err(e) => return err("grep", v, e).max(2) }, _ => {} } }
    if o.val('e').is_none() && o.val('f').is_none() { if rest.is_empty() { eprintln!("usage: grep [-EFPivnclLrqwxohHsm] [-A N] [-B N] [-C N] PATTERN [FILE...]"); return 2; } pats.extend(rest.remove(0).split('\n').map(String::from)); }
    let base = fs::basename(&a[0]);
    let (ere, fixed) = (o.has('E') || o.has('P') || base == "egrep", o.has('F') || base == "fgrep");
    let mut res = Vec::new();
    for p in &pats {
        let s = if fixed { p.chars().map(|c| if "\\.[]*+?{}()|^$".contains(c) { format!("\\{}", c) } else { c.to_string() }).collect::<String>() } else { p.clone() };
        let e = ere || fixed;
        let s = match (o.has('x'), o.has('w'), e) { (true, _, true) => format!("^({})$", s), (true, _, _) => format!("^\\({}\\)$", s), (_, true, true) => format!("\\b({})\\b", s), (_, true, _) => format!("\\b\\({}\\)\\b", s), _ => s };
        match tnu::regex::Regex::new(&s, e, o.has('i') || o.has('y')) { Ok(r) => res.push(r), Err(e) => { eprintln!("grep: {}: {}", p, e); return 2; } }
    }
    // only plain text to look for: no need for the regular expressions
    let plain = !o.has('i') && !o.has('y') && !o.has('x') && !o.has('w') && pats.iter().all(|p| !p.is_empty() && (fixed || !p.contains(|c| "\\.[]*+?{}()|^$".contains(c))));
    let rec = o.has('r') || o.has('R');
    let (inv, quiet, only) = (o.has('v'), o.has('q'), o.has('o'));
    let max = o.val('m').and_then(|v| v.parse::<usize>().ok()).unwrap_or(usize::MAX);
    let ctx = |k| o.val(k).or(o.val('C')).and_then(|v| v.parse::<usize>().ok()).unwrap_or(0);
    let (after, before) = (ctx('A'), ctx('B'));
    let mut files = Vec::new();
    fn collect(p: &str, top: bool, incl: &[String], excl: &[String], out: &mut Vec<String>) {
        if sys::lstat(p).is_ok_and(|s| s.is_dir()) || top && fs::is_dir(p) { if let Ok(mut es) = fs::read_dir(p) { es.sort_by(|a, b| a.name.cmp(&b.name)); for e in es { collect(&if p == "." && top { e.name.clone() } else { fs::join(p, &e.name) }, false, incl, excl, out); } } return; }
        let b = fs::basename(p);
        if !top && !sys::lstat(p).is_ok_and(|s| s.is_file()) { return; }
        if (incl.is_empty() || incl.iter().any(|g| tnu::util::glob_match(g, b))) && !excl.iter().any(|g| tnu::util::glob_match(g, b)) { out.push(p.to_string()); }
    }
    if rec { if rest.is_empty() { rest.push(String::from(".")); } for r in &rest { collect(r, true, &incl, &excl, &mut files); } } else { files = rest; }
    let names = (files.len() > 1 || rec || o.has('H')) && !o.has('h');
    let (mut found, mut st) = (false, 0);
    if files.is_empty() && !rec { files.push(String::from("-")); }
    for f in &files {
        let fd = if f == "-" { 0 } else { sys::open(f, sys::O_RDONLY, 0) };
        if fd < 0 || (fd > 0 && fs::is_dir(f)) { if !o.has('s') { eprintln!("grep: {}: {}", f, if fd < 0 { sys::strerror(fd) } else { "is a directory" }); } if fd > 0 { sys::close(fd as i32); } else { st = 2; } continue; }
        let name = if f == "-" { "(standard input)" } else { f };
        if plain && !inv && (quiet || o.has('l')) && max > 0 {
            // is it there at all? (also in a disk that is one long line)
            let keep = pats.iter().map(|p| p.len()).max().unwrap_or(1) - 1;
            let (mut buf, mut have, mut hit) = (vec![0u8; keep + (256 << 10)], 0, false);
            loop {
                let k = sys::read(fd as i32, &mut buf[have..]);
                if k <= 0 { break; }
                have += k as usize;
                if pats.iter().any(|p| has(&buf[..have], p.as_bytes())) { hit = true; break; }
                let k = have.min(keep);
                buf.copy_within(have - k..have, 0);
                have = k;
            }
            if fd > 0 { sys::close(fd as i32); }
            if hit { if quiet { return 0; } found = true; if o.has('l') { println!("{}", name); } }
            continue;
        }
        let mut r = Reader::new(fd as i32);
        let (mut n, mut c, mut left) = (0usize, 0usize, 0usize);
        let mut last = 0; // the last line shown
        let mut kept: Vec<(usize, String)> = Vec::new();
        let head = |n: usize, mark: char| { let mut s = String::new(); let paint = |c: &str, t: &str| if color { format!("\x1b[{}m{}\x1b[0m", c, t) } else { t.to_string() }; let m = mark.to_string(); if names { s.push_str(&paint("35", name)); s.push_str(&paint("36", &m)); } if o.has('n') { s.push_str(&paint("32", &format!("{}", n))); s.push_str(&paint("36", &m)); } s };
        while let Some(line) = r.read_line() {
            n += 1;
            let mut hit = plain && pats.iter().any(|p| has(line.as_bytes(), p.as_bytes()));
            // (a line that is not shown need not be taken apart)
            let ch: Vec<char> = if plain && !hit && !inv { Vec::new() } else { line.chars().collect() };
            if !plain { hit = res.iter().any(|r| r.matches(&ch)); }
            let hit = hit != inv;
            if !hit {
                if left > 0 { left -= 1; println!("{}{}", head(n, '-'), line); last = n; } else if before > 0 { if kept.len() == before { kept.remove(0); } kept.push((n, line)); }
                continue;
            }
            found = true;
            c += 1;
            if quiet { return 0; }
            if o.has('l') || o.has('L') { break; }
            if !o.has('c') {
                if line.contains('\0') && !o.has('a') { println!("grep: {}: binary file matches", name); break; }
                if (after > 0 || before > 0) && last > 0 && kept.first().map_or(n, |k| k.0) > last + 1 { println!("--"); }
                for (k, l) in kept.drain(..) { println!("{}{}", head(k, '-'), l); }
                let mut spans = Vec::new();
                if (color || only) && !inv { let mut pos = 0; while pos <= ch.len() { let Some((s, e)) = res.iter().filter_map(|r| r.find_from(&ch, pos)).min_by_key(|m| (m.0, usize::MAX - m.1)) else { break }; if e > s { spans.push((s, e)); pos = e; } else { pos = s + 1; } } }
                if only { for (s, e) in spans { let t: String = ch[s..e].iter().collect(); println!("{}{}", head(n, ':'), if color { format!("\x1b[1;31m{}\x1b[0m", t) } else { t }); } }
                else {
                    let mut s = head(n, ':');
                    let mut pos = 0;
                    for (x, y) in spans { s.extend(&ch[pos..x]); s.push_str("\x1b[1;31m"); s.extend(&ch[x..y]); s.push_str("\x1b[0m"); pos = y; }
                    s.extend(&ch[pos..]);
                    println!("{}", s);
                }
                last = n;
                left = after;
            }
            if c >= max { break; }
        }
        if o.has('c') { println!("{}{}", if names { format!("{}:", name) } else { String::new() }, c); }
        if (o.has('l') && c > 0) || (o.has('L') && c == 0) { println!("{}", name); }
        if fd > 0 { sys::close(fd as i32); }
        if tnu::io::output_error().is_some() { return 2; }
    }
    if st != 0 { st } else { !found as i32 }
}

// -------------------------------------------------------------------- xargs

pub fn xargs(a: &[String]) -> i32 {
    let (mut zero, mut quiet_empty, mut trace, mut delim, mut repl, mut max, mut par, mut file, mut lines, mut i) = (false, false, false, None, None::<String>, usize::MAX, 1usize, None, 0usize, 1);
    while i < a.len() && a[i].starts_with('-') && a[i].len() > 1 {
        let w = a[i].clone();
        i += 1;
        if w == "--" { break; }
        match w.as_str() { "--null" => { zero = true; continue; } "--no-run-if-empty" => { quiet_empty = true; continue; } _ => {} }
        let k = w.chars().nth(1).unwrap();
        match k {
            '0' => zero = true, 'r' => quiet_empty = true, 't' => trace = true, 'x' | 'p' => {}
            'n' | 'I' | 'P' | 'd' | 'a' | 'L' | 's' | 'E' => {
                let v = if w.len() > 2 { w[2..].to_string() } else { i += 1; a.get(i - 1).cloned().unwrap_or_default() };
                let n = v.parse::<usize>();
                match k { 'n' => max = n.unwrap_or(1).max(1), 'P' => par = n.map_or(1, |n| if n == 0 { 64 } else { n }), 'I' => repl = Some(v), 'd' => delim = tnu::posix::unescape(&v, true).0.chars().next(), 'a' => file = Some(v), 'L' => lines = n.unwrap_or(1), _ => {} }
            }
            _ => return bad("xargs", &format!("{}: no such option", w)).max(1),
        }
        if "0rtx".contains(k) && w.len() > 2 { for c in w[2..].chars() { match c { '0' => zero = true, 'r' => quiet_empty = true, 't' => trace = true, _ => {} } } }
    }
    let cmd: Vec<String> = if i < a.len() { a[i..].to_vec() } else { vec![String::from("echo")] };
    let text = match &file { Some(f) => match fs::read(f) { Ok(b) => b, Err(e) => return err("xargs", f, e) }, None => Reader::new(0).read_all() };
    let text = String::from_utf8_lossy(&text).into_owned();
    let mut items: Vec<String> = Vec::new();
    if zero || delim.is_some() { let d = if zero { '\0' } else { delim.unwrap() }; items.extend(text.strip_suffix(d).unwrap_or(&text).split(d).map(String::from)); if text.is_empty() { items.clear(); } }
    else if repl.is_some() || lines > 0 { items.extend(text.lines().map(|l| l.trim_start().to_string()).filter(|l| !l.is_empty())); }
    else {
        let (mut cur, mut any, mut q) = (String::new(), false, None);
        let mut it = text.chars();
        while let Some(c) = it.next() {
            match (q, c) { (Some(e), c) if c == e => q = None, (Some(_), '\n') => return bad("xargs", "a quote is not closed").min(1), (Some(_), c) => cur.push(c), (None, '\'' | '"') => { q = Some(c); any = true; } (None, '\\') => { cur.extend(it.next()); any = true; } (None, c) if c.is_ascii_whitespace() => { if any { items.push(core::mem::take(&mut cur)); any = false; } } (None, c) => { cur.push(c); any = true; } }
        }
        if q.is_some() { return bad("xargs", "a quote is not closed").min(1); }
        if any { items.push(cur); }
    }
    let mut runs: Vec<Vec<String>> = Vec::new();
    if let Some(r) = &repl { for it in &items { runs.push(cmd.iter().map(|c| c.replace(r.as_str(), it)).collect()); } }
    else {
        let fixed: usize = cmd.iter().map(|c| c.len() + 9).sum();
        let (mut cur, mut size) = (Vec::new(), fixed);
        let max = if lines > 0 { lines } else { max };
        for it in items { if cur.len() >= max || (!cur.is_empty() && size + it.len() + 9 > 100_000) { runs.push(cmd.iter().cloned().chain(core::mem::take(&mut cur)).collect()); size = fixed; } size += it.len() + 9; if lines > 0 { cur.push(it); } else { cur.push(it); } }
        if !cur.is_empty() || (runs.is_empty() && !quiet_empty) { runs.push(cmd.iter().cloned().chain(cur).collect()); }
        if lines > 0 { for r in &mut runs { let k = cmd.len(); let tail: Vec<String> = r.drain(k..).flat_map(|l| l.split_ascii_whitespace().map(String::from).collect::<Vec<_>>()).collect(); r.extend(tail); } }
    }
    let Some(path) = process::find_in_path(&cmd[0]) else { eprintln!("xargs: {}: command not found", cmd[0]); return 127 };
    let env = tnu::env::vars();
    let (mut live, mut st, mut stop): (Vec<i32>, i32, bool) = (Vec::new(), 0, false);
    let reap = |live: &mut Vec<i32>, st: &mut i32| { let c = process::wait(live.remove(0)); if c == 255 { *st = 124; return true; } if c > 128 { *st = 125; return true; } if c == 126 || c == 127 { *st = c; return true; } if c != 0 { *st = 123; } false };
    if file.is_none() { let n = sys::open("/dev/null", sys::O_RDONLY, 0); if n > 0 { sys::dup2(n as i32, 0); sys::close(n as i32); } }
    for r in runs {
        if live.len() >= par { stop = reap(&mut live, &mut st); }
        if stop { break; }
        if trace { eprintln!("{}", r.join(" ")); }
        match process::spawn(&path, &process::args_of(&r), &env) { Ok(p) => live.push(p), Err(e) => { eprintln!("xargs: {}", sys::strerror(e)); return 126; } }
    }
    while !live.is_empty() { reap(&mut live, &mut st); }
    st
}

// --------------------------------------------------------------------- expr

struct Ex<'a> { a: &'a [String], i: usize, depth: u32 }
impl Ex<'_> {
    fn eat(&mut self, ops: &[&'static str]) -> Option<&'static str> { let w = self.a.get(self.i)?; let r = ops.iter().find(|o| *o == w).copied(); if r.is_some() { self.i += 1; } r }
    fn level(&mut self, k: usize) -> Result<String, String> {
        const L: [&[&str]; 6] = [&["|"], &["&"], &["=", "==", "!=", "<", "<=", ">", ">="], &["+", "-"], &["*", "/", "%"], &[":"]];
        if k == 6 { return self.atom(); }
        let mut x = self.level(k + 1)?;
        while let Some(o) = self.eat(L[k]) {
            let y = self.level(k + 1)?;
            let null = |s: &str| s.is_empty() || s.parse::<i64>() == Ok(0);
            let (p, q) = (x.parse::<i64>(), y.parse::<i64>());
            x = match o {
                "|" => if !null(&x) { x } else if !null(&y) { y } else { String::from("0") }, "&" => if null(&x) || null(&y) { String::from("0") } else { x },
                ":" => matched(&x, &y)?,
                "=" | "==" | "!=" | "<" | "<=" | ">" | ">=" => { let c = match (p, q) { (Ok(p), Ok(q)) => p.cmp(&q), _ => x.cmp(&y) }; format!("{}", match o { "=" | "==" => c.is_eq(), "!=" => c.is_ne(), "<" => c.is_lt(), "<=" => c.is_le(), ">" => c.is_gt(), _ => c.is_ge() } as i32) }
                o => { let (Ok(p), Ok(q)) = (p, q) else { return Err(String::from("not a whole number")) }; if q == 0 && (o == "/" || o == "%") { return Err(String::from("division by zero")); } format!("{}", match o { "+" => p.checked_add(q), "-" => p.checked_sub(q), "*" => p.checked_mul(q), "/" => p.checked_div(q), _ => p.checked_rem(q) }.ok_or("number too big")?) }
            };
        }
        Ok(x)
    }
    fn next(&mut self) -> Result<String, String> { self.i += 1; self.a.get(self.i - 1).cloned().ok_or(String::from("syntax error")) }
    fn atom(&mut self) -> Result<String, String> {
        self.depth += 1;
        if self.depth > 100 { return Err(String::from("nested too deeply")); }
        let w = self.next()?;
        let r = match w.as_str() {
            "(" => { let r = self.level(0)?; if self.eat(&[")"]).is_none() { return Err(String::from("syntax error")); } r }
            "+" if self.i < self.a.len() => self.next()?,
            "length" if self.i < self.a.len() => format!("{}", self.atom()?.chars().count()),
            "match" if self.a.len() > self.i + 1 => { let (s, p) = (self.atom()?, self.atom()?); matched(&s, &p)? }
            "index" if self.a.len() > self.i + 1 => { let (s, p) = (self.atom()?, self.atom()?); format!("{}", s.chars().position(|c| p.contains(c)).map_or(0, |x| x + 1)) }
            "substr" if self.a.len() > self.i + 2 => { let (s, p, n) = (self.atom()?, self.atom()?, self.atom()?); let (p, n) = (p.parse::<usize>().unwrap_or(0), n.parse::<usize>().unwrap_or(0)); if p == 0 { String::new() } else { s.chars().skip(p - 1).take(n).collect() } }
            _ => w,
        };
        self.depth -= 1;
        Ok(r)
    }
}
fn matched(s: &str, p: &str) -> Result<String, String> {
    let r = tnu::regex::Regex::new(p.strip_prefix('^').unwrap_or(p), false, false)?;
    let c: Vec<char> = s.chars().collect();
    let m = r.captures(&c, 0).filter(|m| m[0].unwrap().0 == 0);
    Ok(if r.groups() > 0 { m.and_then(|m| m[1]).map_or(String::new(), |(a, b)| c[a..b].iter().collect()) } else { format!("{}", m.map_or(0, |m| m[0].unwrap().1)) })
}
pub fn expr(a: &[String]) -> i32 {
    let v = if a.get(1).is_some_and(|s| s == "--") { &a[2..] } else { &a[1..] };
    let mut e = Ex { a: v, i: 0, depth: 0 };
    match e.level(0).and_then(|r| if e.i < v.len() { Err(String::from("syntax error")) } else { Ok(r) }) { Ok(r) => { println!("{}", r); (r.is_empty() || r.parse::<i64>() == Ok(0)) as i32 } Err(m) => bad("expr", &m) }
}
