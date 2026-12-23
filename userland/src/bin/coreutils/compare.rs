//! diff, cmp, file, nl, xxd and hexdump.
use crate::files::Args;
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use tnu::{eprintln, fs, print, println, sys, time, util};

macro_rules! args { ($($x:tt)*) => { match Args::parse($($x)*) { Ok(o) => o, Err(c) => return c } } }

// ---------------------------------------------------------------- diff

/// Runs of equal lines (a, b, length), ascending, from Myers' algorithm; where
/// two parts have next to nothing in common, from the lines unique to both.
fn matches(a: &[u32], b: &[u32], oa: usize, ob: usize, out: &mut Vec<(usize, usize, usize)>) {
    let pre = a.iter().zip(b).take_while(|(x, y)| x == y).count();
    if pre > 0 { out.push((oa, ob, pre)); }
    let (a, b, oa, ob) = (&a[pre..], &b[pre..], oa + pre, ob + pre);
    let suf = a.iter().rev().zip(b.iter().rev()).take_while(|(x, y)| x == y).count();
    let (a, b) = (&a[..a.len() - suf], &b[..b.len() - suf]);
    let tail = (oa + a.len(), ob + b.len(), suf);
    if !a.is_empty() && !b.is_empty() && !myers(a, b, oa, ob, out) {
        let mut n: BTreeMap<u32, (usize, usize, usize, usize)> = BTreeMap::new();
        for (i, x) in a.iter().enumerate() { let e = n.entry(*x).or_default(); e.0 += 1; e.1 = i; }
        for (i, x) in b.iter().enumerate() { let e = n.entry(*x).or_default(); e.2 += 1; e.3 = i; }
        let mut u: Vec<(usize, usize)> = n.values().filter(|e| e.0 == 1 && e.2 == 1).map(|e| (e.1, e.3)).collect();
        u.sort();
        // longest run of anchors in the same order on both sides
        let mut top: Vec<usize> = Vec::new(); let mut prev = vec![usize::MAX; u.len()];
        for i in 0..u.len() { let k = top.partition_point(|&t| u[t].1 < u[i].1); if k > 0 { prev[i] = top[k - 1]; } if k == top.len() { top.push(i); } else { top[k] = i; } }
        let mut c = top.last().copied().unwrap_or(usize::MAX); let mut chain = Vec::new();
        while c != usize::MAX { chain.push(u[c]); c = prev[c]; }
        let (mut i, mut j) = (0, 0);
        if !chain.is_empty() {
            for &(x, y) in chain.iter().rev() { if x < i || y < j { continue; } matches(&a[i..x], &b[j..y], oa + i, ob + j, out); out.push((oa + x, ob + y, 1)); i = x + 1; j = y + 1; }
            matches(&a[i..], &b[j..], oa + i, ob + j, out);
        }
    }
    if suf > 0 { out.push(tail); }
}

fn myers(a: &[u32], b: &[u32], oa: usize, ob: usize, out: &mut Vec<(usize, usize, usize)>) -> bool {
    const CAP: usize = 3000;
    let (n, m) = (a.len() as isize, b.len() as isize);
    let max = ((n + m) as usize).min(CAP) as isize;
    let mut v = vec![0i32; 2 * max as usize + 3];
    let at = |k: isize| (k + max + 1) as usize;
    let mut trace: Vec<Vec<i32>> = Vec::new();
    for d in 0..=max {
        for k in (-d..=d).step_by(2) {
            let mut x = if k == -d || (k != d && v[at(k - 1)] < v[at(k + 1)]) { v[at(k + 1)] } else { v[at(k - 1)] + 1 } as isize;
            while x < n && x - k < m && x - k >= 0 && a[x as usize] == b[(x - k) as usize] { x += 1; }
            v[at(k)] = x as i32;
            if x >= n && x - k >= m {
                let (mut x, mut y) = (n, m); let mut run = Vec::new();
                for d in (0..=d).rev() {
                    let k = x - y;
                    let (px, py) = if d == 0 { (0, 0) } else {
                        let t = &trace[d as usize - 1]; let g = |k: isize| { let i = k + d; if i < 1 || i as usize > t.len() { -1 } else { t[i as usize - 1] } };
                        let pk = if k == -d || (k != d && g(k - 1) < g(k + 1)) { k + 1 } else { k - 1 };
                        let px = g(pk) as isize; (px, px - pk)
                    };
                    // the snake follows one step right or down
                    let (sx, sy) = if d == 0 { (0, 0) } else if px - py == k + 1 { (px, py + 1) } else { (px + 1, py) };
                    if x > sx { run.push((oa + sx as usize, ob + sy as usize, (x - sx) as usize)); }
                    (x, y) = (px, py);
                }
                out.extend(run.into_iter().rev());
                return true;
            }
        }
        // v for k in -d..=d
        trace.push(v[at(-d)..=at(d)].to_vec());
    }
    false
}

struct Diff<'a> { o: &'a Args, ctx: usize, st: i32, color: bool }

/// The lines of a file and whether the last one ends
fn split(d: &[u8]) -> (Vec<&[u8]>, bool) {
    let mut v: Vec<&[u8]> = d.split(|b| *b == b'\n').collect();
    let whole = d.is_empty() || d.ends_with(b"\n");
    if whole { v.pop(); }
    (v, whole)
}

impl Diff<'_> {
    fn key(&self, l: &[u8], open: bool) -> Vec<u8> {
        let ws = |c: &u8| matches!(c, b' ' | b'\t' | b'\r' | 11 | 12);
        let mut k: Vec<u8> = if self.o.has('w') { l.iter().filter(|c| !ws(c)).copied().collect() }
            else if self.o.has('b') { let mut o = Vec::new(); for c in l { if ws(c) { if o.last() != Some(&b' ') { o.push(b' '); } } else { o.push(*c); } } if o.last() == Some(&b' ') { o.pop(); } o }
            else { let mut l = l; if self.o.has('\x01') && l.ends_with(b"\r") { l = &l[..l.len() - 1]; } l.to_vec() };
        if self.o.has('i') { k.make_ascii_lowercase(); }
        if open && !self.o.has('w') && !self.o.has('b') { k.push(b'\n'); }
        k
    }
    fn line(&self, mark: &str, l: &[u8], open: bool) {
        let c = if !self.color { "" } else { match mark.as_bytes().first() { Some(b'+' | b'>') => "\x1b[32m", Some(b'-' | b'<') => "\x1b[31m", Some(b'!') => "\x1b[33m", _ => "" } };
        // -T: a tab after the mark keeps the columns of the text
        let tab = self.o.has('T') && !l.is_empty();
        let mark = if tab { mark.trim_end_matches(' ') } else { mark };
        print!("{}{}{}", c, if tab && mark.is_empty() { "" } else { mark }, if tab { "\t" } else { "" }); tnu::io::flush();
        if self.o.has('t') {
            let (mut v, mut col) = (Vec::new(), 0);
            for &b in l { if b == b'\t' { let n = 8 - col % 8; v.resize(v.len() + n, b' '); col += n; } else { v.push(b); if b & 0xc0 != 0x80 { col += 1; } } }
            tnu::io::write_all(1, &v);
        } else { tnu::io::write_all(1, l); }
        println!("{}{}", if c.is_empty() { "" } else { "\x1b[0m" }, if open { "\n\\ No newline at end of file" } else { "" });
    }
    fn files(&mut self, p: &str, q: &str, cmdline: &str) {
        let get = |p: &str| -> Result<Vec<u8>, i64> { if p == "-" { Ok(tnu::io::Reader::new(0).read_all()) } else if self.o.has('N') && matches!(sys::stat(p), Err(-2)) || p == "/dev/null" { Ok(Vec::new()) } else { fs::read(p) } };
        let (x, y) = match (get(p), get(q)) { (Ok(x), Ok(y)) => (x, y), (Err(e), _) => { crate::err("diff", p, e); self.st = 2; return; } (_, Err(e)) => { crate::err("diff", q, e); self.st = 2; return; } };
        let same = || if self.o.has('s') { println!("Files {} and {} are identical", p, q); };
        if x == y { same(); return; }
        let bin = |d: &[u8]| d[..d.len().min(8192)].contains(&0);
        if !self.o.has('a') && (bin(&x) || bin(&y)) { println!("Binary files {} and {} differ", p, q); self.st = self.st.max(1); return; }
        let ((a, aw), (b, bw)) = (split(&x), split(&y));
        let mut ids: BTreeMap<Vec<u8>, u32> = BTreeMap::new();
        let mut num = |v: &[&[u8]], whole: bool| -> Vec<u32> { v.iter().enumerate().map(|(i, l)| { let n = ids.len() as u32; *ids.entry(self.key(l, !whole && i + 1 == v.len())).or_insert(n) }).collect() };
        let (na, nb) = (num(&a, aw), num(&b, bw));
        let mut eq = Vec::new(); matches(&na, &nb, 0, 0, &mut eq);
        eq.push((a.len(), b.len(), 0));
        // what lies between the equal runs: (a from, a to, b from, b to)
        let mut ch: Vec<(usize, usize, usize, usize)> = Vec::new(); let (mut i, mut j) = (0, 0);
        for (p, q, n) in eq { if p > i || q > j { ch.push((i, p, j, q)); } i = p + n; j = q + n; }
        if self.o.has('B') { let blank = |l: &[u8]| l.iter().all(|c| matches!(c, b' ' | b'\t' | b'\r')); ch.retain(|c| !(a[c.0..c.1].iter().all(|l| blank(l)) && b[c.2..c.3].iter().all(|l| blank(l)))); }
        if ch.is_empty() { same(); return; }
        self.st = self.st.max(1);
        if self.o.has('q') { println!("Files {} and {} differ", p, q); return; }
        if !cmdline.is_empty() { println!("{}", cmdline); }
        let (ao, bo) = (|i: usize| !aw && i + 1 == a.len(), |i: usize| !bw && i + 1 == b.len());
        let uni = self.o.last("ucUC").is_some_and(|c| c == 'u' || c == 'U');
        if !uni && !self.o.has('c') && !self.o.has('C') {
            for &(a0, a1, b0, b1) in &ch {
                let r = |s: usize, e: usize| if e <= s { s.to_string() } else if e - s == 1 { e.to_string() } else { format!("{},{}", s + 1, e) };
                println!("{}{}{}", r(a0, a1), if a1 == a0 { 'a' } else if b1 == b0 { 'd' } else { 'c' }, r(b0, b1));
                for i in a0..a1 { self.line("< ", a[i], ao(i)); }
                if a1 > a0 && b1 > b0 { println!("---"); }
                for i in b0..b1 { self.line("> ", b[i], bo(i)); }
            }
            return;
        }
        let labels: Vec<&str> = self.o.all('L').collect();
        let head = |f: &str, k: usize| labels.get(k).map(|s| s.to_string()).unwrap_or_else(|| { let (t, n) = if f == "-" { (time::now(), 0) } else { sys::stat(f).map(|s| (s.mtime, s.mtime_ns)).unwrap_or((0, 0)) }; format!("{}\t{}", f, time::strftime(if uni { "%Y-%m-%d %H:%M:%S.%N %z" } else { "%a %b %e %H:%M:%S %Y" }, t as i64, n as u32, false)) });
        println!("{} {}\n{} {}", if uni { "---" } else { "***" }, head(p, 0), if uni { "+++" } else { "---" }, head(q, 1));
        let mut k = 0;
        while k < ch.len() {
            let mut e = k; while e + 1 < ch.len() && ch[e + 1].0 - ch[e].1 <= 2 * self.ctx { e += 1; }
            let (s0, s1) = (ch[k].0.saturating_sub(self.ctx), (ch[e].1 + self.ctx).min(a.len()));
            let (t0, t1) = (ch[k].2.saturating_sub(self.ctx), (ch[e].3 + self.ctx).min(b.len()));
            let func = if self.o.has('p') { a[..s0].iter().rev().find(|l| l.first().is_some_and(|c| c.is_ascii_alphabetic() || *c == b'_' || *c == b'$')).map(|l| format!(" {}", String::from_utf8_lossy(&l[..l.len().min(40)]))).unwrap_or_default() } else { String::new() };
            if uni {
                let r = |s: usize, e: usize| if e - s == 1 { (s + 1).to_string() } else { format!("{},{}", if e == s { s } else { s + 1 }, e - s) };
                println!("{}@@ -{} +{} @@{}{}", if self.color { "\x1b[36m" } else { "" }, r(s0, s1), r(t0, t1), if self.color { "\x1b[0m" } else { "" }, func);
                let mut i = s0;
                for c in &ch[k..=e] { for x in i..c.0 { self.line(" ", a[x], ao(x)); } for x in c.0..c.1 { self.line("-", a[x], ao(x)); } for x in c.2..c.3 { self.line("+", b[x], bo(x)); } i = c.1; }
                for x in i..s1 { self.line(" ", a[x], ao(x)); }
            } else {
                let r = |s: usize, e: usize| if e - s <= 1 { e.to_string() } else { format!("{},{}", s + 1, e) };
                println!("***************{}\n*** {} ****", func, r(s0, s1));
                if ch[k..=e].iter().any(|c| c.1 > c.0) { let mut i = s0; for c in &ch[k..=e] { for x in i..c.0 { self.line("  ", a[x], ao(x)); } for x in c.0..c.1 { self.line(if c.3 > c.2 { "! " } else { "- " }, a[x], ao(x)); } i = c.1; } for x in i..s1 { self.line("  ", a[x], ao(x)); } }
                println!("--- {} ----", r(t0, t1));
                if ch[k..=e].iter().any(|c| c.3 > c.2) { let mut i = t0; for c in &ch[k..=e] { for x in i..c.2 { self.line("  ", b[x], bo(x)); } for x in c.2..c.3 { self.line(if c.1 > c.0 { "! " } else { "+ " }, b[x], bo(x)); } i = c.3; } for x in i..t1 { self.line("  ", b[x], bo(x)); } }
            }
            k = e + 1;
        }
    }
    fn dirs(&mut self, p: &str, q: &str, opts: &str) {
        let mut names: BTreeMap<String, u8> = BTreeMap::new();
        for (d, bit) in [(p, 1), (q, 2)] { match fs::read_dir(d) { Ok(v) => for e in v { if !self.o.all('x').any(|x| util::glob_match(x, &e.name)) { *names.entry(e.name).or_default() |= bit; } }, Err(-2) if self.o.has('N') => {} Err(e) => { crate::err("diff", d, e); self.st = 2; } } }
        for (n, w) in names {
            let (a, b) = (fs::join(p, &n), fs::join(q, &n));
            let (da, db) = (fs::is_dir(&a), fs::is_dir(&b));
            if w != 3 && !(self.o.has('N') && (self.o.has('r') || !(da || db))) { println!("Only in {}: {}", if w == 1 { p } else { q }, n); self.st = self.st.max(1); continue; }
            if (da || w == 2) && (db || w == 1) && (da || db) { if self.o.has('r') { self.dirs(&a, &b, opts); } else { println!("Common subdirectories: {} and {}", a, b); } }
            else if da != db { println!("File {} is a {} while file {} is a {}", a, if da { "directory" } else { "regular file" }, b, if db { "directory" } else { "regular file" }); self.st = self.st.max(1); }
            else { self.files(&a, &b, &format!("diff{} {} {}", opts, a, b)); }
        }
    }
}

pub fn diff(a: &[String]) -> i32 {
    // -5 is the old way to say -U5
    let v: Vec<String> = a.iter().enumerate().map(|(i, w)| if i > 0 && w.len() > 1 && w.starts_with('-') && w[1..].bytes().all(|b| b.is_ascii_digit()) { format!("-U{}", &w[1..]) } else { w.clone() }).collect();
    let o = args!("diff", "[-aBbciNpqrstTuw] [-C lines] [-L label] [-U lines] [-x pattern] [--color[=when]] file1 file2", &v, "aBbcdiNPpqrsTtuwC:L:U:x:\x01\x02:\x03", &[("text", 'a'), ("ignore-blank-lines", 'B'), ("ignore-space-change", 'b'), ("ignore-all-space", 'w'), ("ignore-case", 'i'), ("new-file", 'N'), ("show-c-function", 'p'), ("brief", 'q'), ("recursive", 'r'), ("report-identical-files", 's'), ("unified?", 'U'), ("context?", 'C'), ("label", 'L'), ("exclude", 'x'), ("strip-trailing-cr", '\x01'), ("color?", '\x02'), ("expand-tabs", 't'), ("initial-tab", 'T'), ("minimal", 'd'), ("normal", '\x03'), ("no-dereference", 'P')]);
    if o.rest.len() != 2 { eprintln!("diff: two files or directories are needed"); return 2; }
    let n = match o.last("UC").and_then(|c| o.val(c)) { Some("") | None => 3, Some(n) => match n.parse() { Ok(n) => n, Err(_) => { eprintln!("diff: invalid number of lines '{}'", n); return 2; } } };
    let color = match o.val('\x02') { Some("never") => false, Some("auto") => tnu::io::is_tty(1), Some(_) => true, None => false };
    let mut d = Diff { o: &o, ctx: n, st: 0, color };
    let (p, q) = (o.rest[0].clone(), o.rest[1].clone());
    let (dp, dq) = (fs::is_dir(&p), fs::is_dir(&q));
    let opts: String = a[1..].iter().filter(|w| w.starts_with('-') && w.len() > 1).map(|w| format!(" {}", w)).collect();
    if dp && dq { d.dirs(&p, &q, &opts); }
    else if dp { d.files(&fs::join(&p, fs::basename(&q)), &q, ""); } else if dq { d.files(&p, &fs::join(&q, fs::basename(&p)), ""); }
    else { d.files(&p, &q, ""); }
    d.st
}

// ---------------------------------------------------------------- cmp

pub fn cmp(a: &[String]) -> i32 {
    let o = args!("cmp", "[-bls] [-i skip[:skip]] [-n bytes] file1 [file2 [skip1 [skip2]]]", a, "blsi:n:", &[("print-bytes", 'b'), ("verbose", 'l'), ("quiet", 's'), ("silent", 's'), ("ignore-initial", 'i'), ("bytes", 'n')]);
    if o.rest.is_empty() { eprintln!("cmp: a file is needed"); return 2; }
    let num = |s: &str| -> u64 { let n = s.trim_end_matches(|c: char| c.is_ascii_alphabetic()); n.parse::<u64>().unwrap_or(0) * match &s[n.len()..] { "k" | "K" => 1 << 10, "M" => 1 << 20, "G" => 1 << 30, _ => 1 } };
    let second = o.rest.get(1).cloned().unwrap_or_else(|| "-".into());
    let mut skip = [o.rest.get(2).map(|s| num(s)).unwrap_or(0), o.rest.get(3).map(|s| num(s)).unwrap_or(0)];
    if let Some(i) = o.val('i') { let (x, y) = i.split_once(':').unwrap_or((i, i)); skip = [num(x), num(y)]; }
    let mut left = o.val('n').map(num).unwrap_or(u64::MAX);
    let mut fds = [0i32; 2];
    for (k, p) in [&o.rest[0], &second].iter().enumerate() {
        if *p != "-" { let r = sys::open(p, sys::O_RDONLY, 0); if r < 0 { if !o.has('s') { crate::err("cmp", p, r); } return 2; } fds[k] = r as i32; }
        let mut n = skip[k]; if n > 0 && sys::lseek(fds[k], n as i64, 1) < 0 { let mut b = [0u8; 4096]; while n > 0 { let r = sys::read(fds[k], &mut b[..n.min(4096) as usize]); if r <= 0 { break; } n -= r as u64; } }
    }
    let fill = |fd: i32, b: &mut [u8]| { let mut n = 0; while n < b.len() { let k = sys::read(fd, &mut b[n..]); if k == -4 { continue; } if k <= 0 { break; } n += k as usize; } n };
    let (mut x, mut y) = (vec![0u8; 128 << 10], vec![0u8; 128 << 10]);
    let (mut at, mut line, mut st) = (1u64, 1u64, 0);
    while left > 0 {
        let want = left.min(x.len() as u64) as usize;
        let (n, m) = (fill(fds[0], &mut x[..want]), fill(fds[1], &mut y[..want]));
        let k = n.min(m);
        if x[..k] != y[..k] {
            if o.has('s') { return 1; }
            for i in 0..k {
                if x[i] != y[i] {
                    st = 1;
                    if o.has('l') { println!("{:>7} {:>3o} {:>3o}", at + i as u64, x[i], y[i]); continue; }
                    println!("{} {} differ: byte {}, line {}{}", o.rest[0], second, at + i as u64, line, if o.has('b') { format!(" is {:3o} {} {:3o} {}", x[i], (x[i] as char).escape_default(), y[i], (y[i] as char).escape_default()) } else { String::new() });
                    return 1;
                }
                if x[i] == b'\n' { line += 1; }
            }
        } else { line += x[..k].iter().filter(|c| **c == b'\n').count() as u64; }
        at += k as u64; left -= k as u64;
        if n != m { if !o.has('s') { eprintln!("cmp: EOF on {} after byte {}, line {}", if n < m { &o.rest[0] } else { &second }, at - 1, line.saturating_sub(1)); } return 1; }
        if k < want { break; }
    }
    st
}

// ---------------------------------------------------------------- file

fn elf(d: &[u8]) -> (String, &'static str) {
    let le = d.get(5) != Some(&2);
    let n = |o: usize, w: usize| -> u64 { let b = d.get(o..o + w).unwrap_or(&[]); if le { b.iter().rev().fold(0, |v, c| v << 8 | *c as u64) } else { b.iter().fold(0, |v, c| v << 8 | *c as u64) } };
    let wide = d.get(4) == Some(&2);
    let machine = match n(18, 2) { 3 => "Intel 80386", 8 => "MIPS", 20 => "PowerPC", 21 => "64-bit PowerPC", 22 => "IBM S/390", 40 => "ARM", 62 => "x86-64", 183 => "ARM aarch64", 243 => "UCB RISC-V", 247 => "eBPF", 258 => "LoongArch", _ => "unknown arch" };
    let (off, size, count) = if wide { (n(32, 8), n(54, 2), n(56, 2)) } else { (n(28, 4), n(42, 2), n(44, 2)) };
    let (mut dynamic, mut interp) = (false, String::new());
    for i in 0..count.min(64) {
        let p = (off + i * size) as usize;
        match n(p, 4) { 2 => dynamic = true, 3 => { let (o, l) = if wide { (n(p + 8, 8), n(p + 32, 8)) } else { (n(p + 4, 4), n(p + 16, 4)) }; interp = d.get(o as usize..(o + l) as usize).map(|b| String::from_utf8_lossy(b).trim_end_matches('\0').to_string()).unwrap_or_default(); } _ => {} }
    }
    let (kind, mime) = match n(16, 2) { 1 => ("relocatable", "application/x-object"), 2 => ("executable", "application/x-executable"), 3 if !interp.is_empty() => ("pie executable", "application/x-pie-executable"), 3 => ("shared object", "application/x-sharedlib"), 4 => ("core file", "application/x-coredump"), _ => ("file", "application/x-elf") };
    let link = if n(16, 2) == 1 || n(16, 2) == 4 { String::new() } else if !interp.is_empty() { format!(", dynamically linked, interpreter {}", interp) } else if dynamic { ", dynamically linked".into() } else { ", statically linked".into() };
    (format!("ELF {}-bit {} {}, {}, version 1 ({}){}", if wide { 64 } else { 32 }, if le { "LSB" } else { "MSB" }, kind, machine, match d.get(7) { Some(0) => "SYSV", Some(3) => "GNU/Linux", Some(9) => "FreeBSD", _ => "other" }, link), mime)
}

/// Description and MIME type of a file's first bytes
fn magic(d: &[u8], name: &str) -> (String, &'static str) {
    let be = |o: usize, w: usize| d.get(o..o + w).unwrap_or(&[]).iter().fold(0u64, |v, c| v << 8 | *c as u64);
    let le = |o: usize, w: usize| d.get(o..o + w).unwrap_or(&[]).iter().rev().fold(0u64, |v, c| v << 8 | *c as u64);
    let at = |o: usize, m: &[u8]| d.get(o..o + m.len()) == Some(m);
    if d.is_empty() { return ("empty".into(), "inode/x-empty"); }
    if at(0, b"\x7fELF") { if at(8, b"AI") { return (format!("AppImage type {}, {}", d[10], elf(d).0), "application/vnd.appimage"); } return elf(d); }
    if at(257, b"ustar") { return if name.ends_with(".tpkg") { ("FreeTNU package".into(), "application/x-tpkg") } else { (if at(257, b"ustar  ") { "POSIX tar archive (GNU)" } else { "POSIX tar archive" }.into(), "application/x-tar") }; }
    if at(0, b"\x89PNG\r\n\x1a\n") { return (format!("PNG image data, {} x {}, {}-bit/{}, {}", be(16, 4), be(20, 4), d.get(24).unwrap_or(&0), match d.get(25) { Some(0) => "grayscale", Some(2) => "color RGB", Some(3) => "colormap", Some(4) => "gray+alpha", _ => "color RGBA" }, if d.get(28) == Some(&1) { "interlaced" } else { "non-interlaced" }), "image/png"); }
    if at(0, b"GIF8") { return (format!("GIF image data, version {}, {} x {}", String::from_utf8_lossy(&d[3..6.min(d.len())]), le(6, 2), le(8, 2)), "image/gif"); }
    if at(0, b"RIFF") { return match d.get(8..12) { Some(b"WEBP") => ("RIFF (little-endian) data, Web/P image".into(), "image/webp"), Some(b"WAVE") => ("RIFF (little-endian) data, WAVE audio".into(), "audio/x-wav"), Some(b"AVI ") => ("RIFF (little-endian) data, AVI".into(), "video/x-msvideo"), _ => ("RIFF (little-endian) data".into(), "application/octet-stream") }; }
    if at(4, b"ftyp") { return match d.get(8..12) { Some(b"avif") => ("ISO Media, AVIF Image".into(), "image/avif"), Some(b"heic" | b"heix" | b"mif1") => ("ISO Media, HEIF Image".into(), "image/heic"), Some(b"M4A ") => ("ISO Media, Apple iTunes audio".into(), "audio/x-m4a"), Some(b"qt  ") => ("ISO Media, Apple QuickTime movie".into(), "video/quicktime"), _ => ("ISO Media, MP4".into(), "video/mp4") }; }
    if at(0, b"MZ") { let p = le(60, 4) as usize; return if at(p, b"PE\0\0") { let plus = le(p + 24, 2) == 0x20b; let dll = le(p + 22, 2) & 0x2000 != 0; let sub = le(p + 92, 2);
        (format!("PE32{} executable ({}{}) {}, for MS Windows", if plus { "+" } else { "" }, if dll { "DLL) (" } else { "" }, match sub { 1 => "native", 2 => "GUI", 3 => "console", 10..=12 => "EFI application", _ => "unknown" }, match le(p + 4, 2) { 0x8664 => "x86-64", 0x14c => "Intel 80386", 0xaa64 => "Aarch64", _ => "unknown arch" }), "application/vnd.microsoft.portable-executable") } else { ("MS-DOS executable".into(), "application/x-dosexec") }; }
    if at(0x202, b"HdrS") { let v = le(0x20e, 2) as usize + 0x200; let s = d.get(v..).map(|s| String::from_utf8_lossy(&s[..s.iter().position(|c| *c == 0).unwrap_or(s.len()).min(120)]).into_owned()).unwrap_or_default(); return (format!("Linux kernel x86 boot executable bzImage, version {}", s), "application/x-linux-kernel"); }
    if at(32769, b"CD001") { return (format!("ISO 9660 CD-ROM filesystem data '{}'{}", String::from_utf8_lossy(d.get(32808..32840).unwrap_or(&[])).trim(), if at(510, b"\x55\xaa") { " (bootable)" } else { "" }), "application/x-iso9660-image"); }
    if at(1080, b"\x53\xef") { let l = d.get(1144..1160).unwrap_or(&[]); return (format!("Linux ext{} filesystem data, volume name \"{}\"", if le(1120, 4) & 0x40 != 0 { 4 } else if le(1116, 4) & 4 != 0 { 3 } else { 2 }, String::from_utf8_lossy(l).trim_end_matches('\0')), "application/octet-stream"); }
    const T: &[(usize, &[u8], &str, &str)] = &[
        (0, b"\xff\xd8\xff", "JPEG image data", "image/jpeg"), (0, b"BM", "PC bitmap", "image/bmp"), (0, b"II*\0", "TIFF image data, little-endian", "image/tiff"), (0, b"MM\0*", "TIFF image data, big-endian", "image/tiff"), (0, b"\0\0\x01\0", "MS Windows icon resource", "image/vnd.microsoft.icon"), (0, b"qoif", "QOI image data", "image/qoi"), (0, b"\xff\x0a", "JPEG XL codestream", "image/jxl"),
        (0, b"\x1f\x8b", "gzip compressed data", "application/gzip"), (0, b"BZh", "bzip2 compressed data", "application/x-bzip2"), (0, b"\xfd7zXZ\0", "XZ compressed data", "application/x-xz"), (0, b"\x28\xb5\x2f\xfd", "Zstandard compressed data", "application/zstd"), (0, b"\x04\x22\x4d\x18", "LZ4 compressed data", "application/x-lz4"), (0, b"7z\xbc\xaf\x27\x1c", "7-zip archive data", "application/x-7z-compressed"), (0, b"Rar!\x1a\x07", "RAR archive data", "application/x-rar"),
        (0, b"!<arch>\ndebian", "Debian binary package", "application/vnd.debian.binary-package"), (0, b"!<arch>\n", "current ar archive", "application/x-archive"), (0, b"\xed\xab\xee\xdb", "RPM", "application/x-rpm"), (0, b"070701", "ASCII cpio archive (SVR4 with no CRC)", "application/x-cpio"), (0, b"hsqs", "Squashfs filesystem, little endian", "application/vnd.squashfs"), (0, b"QFI\xfb", "QEMU QCOW2 Image", "application/x-qemu-disk"),
        (0, b"%PDF-", "PDF document", "application/pdf"), (0, b"%!PS", "PostScript document text", "application/postscript"), (0, b"\xd0\xcf\x11\xe0", "Composite Document File V2 Document", "application/x-ole-storage"), (0, b"{\\rtf", "Rich Text Format data", "text/rtf"), (0, b"SQLite format 3\0", "SQLite 3.x database", "application/vnd.sqlite3"),
        (0, b"OggS", "Ogg data", "application/ogg"), (0, b"fLaC", "FLAC audio bitstream data", "audio/flac"), (0, b"ID3", "Audio file with ID3 version 2", "audio/mpeg"), (0, b"\xff\xfb", "MPEG ADTS, layer III", "audio/mpeg"), (0, b"\x1a\x45\xdf\xa3", "Matroska or WebM data", "video/x-matroska"), (0, b"MThd", "Standard MIDI data", "audio/midi"),
        (0, b"\0asm", "WebAssembly (wasm) binary module", "application/wasm"), (0, b"\xca\xfe\xba\xbe", "compiled Java class data or Mach-O universal binary", "application/x-java-applet"), (0, b"\xcf\xfa\xed\xfe", "Mach-O 64-bit executable", "application/x-mach-binary"), (0, b"wOF2", "Web Open Font Format (Version 2)", "font/woff2"), (0, b"\0\x01\0\0\0", "TrueType Font data", "font/sfnt"), (0, b"OTTO", "OpenType font data", "application/vnd.ms-opentype"),
        (0, b"-----BEGIN CERTIFICATE", "PEM certificate", "application/x-pem-file"), (0, b"-----BEGIN OPENSSH PRIVATE", "OpenSSH private key", "text/plain"), (0, b"ssh-ed25519 ", "OpenSSH ED25519 public key", "text/plain"), (0, b"ssh-rsa ", "OpenSSH RSA public key", "text/plain"), (0, b"diff --git", "unified diff output, ASCII text", "text/x-diff"), (0, b"GIMP", "GIMP data", "application/octet-stream"),
        (510, b"\x55\xaa", "DOS/MBR boot sector", "application/octet-stream"),
    ];
    if at(0, b"PK\x03\x04") { let has = |m: &[u8]| d.windows(m.len()).take(8192).any(|w| w == m); return if at(30, b"mimetype") { let e = d[38..].iter().position(|c| *c == b'P' || *c < 32).unwrap_or(0); (format!("Zip data (MIME type \"{}\")", String::from_utf8_lossy(&d[38..38 + e])), "application/zip") } else if has(b"word/") { ("Microsoft Word 2007+".into(), "application/vnd.openxmlformats-officedocument.wordprocessingml.document") } else if has(b"xl/") { ("Microsoft Excel 2007+".into(), "application/vnd.openxmlformats-officedocument.spreadsheetml.sheet") } else if has(b"META-INF/") { ("Java archive data (JAR)".into(), "application/java-archive") } else { ("Zip archive data".into(), "application/zip") }; }
    if let Some(m) = T.iter().find(|m| at(m.0, m.1)) { return (m.2.to_string(), m.3); }
    // text: which kind, in what encoding
    let mut end = d.len(); while end > 0 && d.len() >= 65536 && d[end - 1] & 0xc0 == 0x80 { end -= 1; }
    let cut = core::str::from_utf8(d).map(|_| d.len()).unwrap_or_else(|e| if e.error_len().is_none() { e.valid_up_to() } else { 0 });
    let odd = |b: &u8| *b < 32 && !matches!(b, b'\n' | b'\r' | b'\t' | 12 | 8 | 27);
    if at(0, b"\xff\xfe") || at(0, b"\xfe\xff") { return ("Unicode text, UTF-16".into(), "text/plain"); }
    if cut == 0 { return if !d.iter().any(|b| odd(b) || (0x80..0xa0).contains(b)) { ("ISO-8859 text".into(), "text/plain") } else { ("data".into(), "application/octet-stream") }; }
    if d.iter().any(odd) { return ("data".into(), "application/octet-stream"); }
    let t = core::str::from_utf8(&d[..cut]).unwrap_or(""); let s = t.trim_start_matches('\u{feff}').trim_start(); let l = s[..s.char_indices().nth(400).map(|c| c.0).unwrap_or(s.len())].to_lowercase();
    let enc = if t.is_ascii() { "ASCII text" } else { "Unicode text, UTF-8 text" };
    let tail = if t.contains("\r\n") { ", with CRLF line terminators" } else if !t.contains('\n') { ", with no line terminators" } else { "" };
    if let Some(r) = s.strip_prefix("#!") {
        let i = r.lines().next().unwrap_or("").trim(); let b = i.split_whitespace().find(|w| !w.ends_with("/env") && !w.starts_with('-')).map(fs::basename).unwrap_or("");
        let (n, m) = match b.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.') { "sh" | "dash" | "tsh" | "ash" => ("POSIX shell script".to_string(), "text/x-shellscript"), "bash" => ("Bourne-Again shell script".into(), "text/x-shellscript"), "zsh" => ("Zsh script".into(), "text/x-shellscript"), "python" => ("Python script".into(), "text/x-script.python"), "perl" => ("Perl script text executable".into(), "text/x-perl"), "node" => ("Node.js script executable".into(), "application/javascript"), "ruby" => ("Ruby script".into(), "text/x-ruby"), _ => (format!("a {} script", i), "text/plain") };
        return (format!("{}, {} executable{}", n, enc, tail), m);
    }
    let kind = if l.starts_with("<?xml") { if l.contains("<svg") { ("SVG Scalable Vector Graphics image", "image/svg+xml") } else { ("XML 1.0 document", "text/xml") } } else if l.starts_with("<svg") { ("SVG Scalable Vector Graphics image", "image/svg+xml") } else if l.starts_with("<!doctype html") || l.starts_with("<html") { ("HTML document", "text/html") }
        else if (l.starts_with('{') || l.starts_with('[')) && (l.contains("\":") || l.contains("\" :")) { ("JSON text data", "application/json") } else if l.starts_with("[desktop entry]") { ("Desktop entry", "application/x-desktop") } else if l.contains("#include") { ("C source", "text/x-c") } else if l.starts_with("diff ") || l.starts_with("--- ") && l.contains("\n+++ ") { ("unified diff output", "text/x-diff") } else { return (format!("{}{}", enc, tail), "text/plain") };
    (format!("{}, {}{}", kind.0, enc, tail), kind.1)
}

/// The first part of what a compressed file holds
fn inside(d: &[u8], p: &str) -> Option<Vec<u8>> {
    let prog = if d.starts_with(&[0x1f, 0x8b]) { "gzip" } else if d.starts_with(b"BZh") { "bzip2" } else if d.starts_with(b"\xfd7zXZ") { "xz" } else if d.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) { "zstd" } else { return None };
    let exe = tnu::process::find_in_path(prog)?;
    let (r, w) = sys::pipe().ok()?;
    tnu::io::flush();
    let pid = sys::fork();
    if pid == 0 {
        let fd = sys::open(p, sys::O_RDONLY, 0); if fd < 0 { sys::exit(1); }
        sys::dup2(fd as i32, 0); sys::dup2(w, 1); sys::close(r); sys::close(w);
        sys::execve(&exe, &[prog, "-dc"], &tnu::env::vars()); sys::exit(127);
    }
    sys::close(w);
    let mut b = vec![0u8; 256 << 10]; let mut n = 0;
    while n < b.len() { let k = sys::read(r, &mut b[n..]); if k == -4 { continue; } if k <= 0 { break; } n += k as usize; }
    b.truncate(n); sys::close(r);
    if pid > 0 { tnu::process::wait(pid as i32); }
    if n == 0 { None } else { Some(b) }
}

pub fn file(a: &[String]) -> i32 {
    let o = args!("file", "[-0bhiLnNpsz] [-F separator] [-f list] [--mime-type] file ...", a, "0bhIiLNnpskzEF:f:\x01\x02", &[("brief", 'b'), ("no-dereference", 'h'), ("mime", 'i'), ("mime-type", '\x01'), ("mime-encoding", '\x02'), ("dereference", 'L'), ("no-pad", 'N'), ("separator", 'F'), ("files-from", 'f'), ("special-files", 's'), ("uncompress", 'z'), ("keep-going", 'k'), ("no-buffer", 'n'), ("preserve-date", 'p'), ("print0", '0')]);
    let mut files = o.rest.clone();
    if let Some(f) = o.val('f') { match if f == "-" { Ok(tnu::io::Reader::new(0).read_all()) } else { fs::read(f) } { Ok(d) => { let mut l = crate::lines_of(&d); l.append(&mut files); files = l; } Err(e) => return crate::err("file", f, e) } }
    if files.is_empty() { eprintln!("file: no file given"); return 1; }
    let w = files.iter().map(|f| f.chars().count()).max().unwrap_or(0) + 1;
    let sep = o.val('F').unwrap_or(":");
    let mut st = 0;
    for p in &files {
        let s = if p == "-" { { let mut s = sys::Stat::default(); s.mode = sys::S_IFREG; Ok(s) } } else if o.has('L') { sys::stat(p) } else { sys::lstat(p) };
        let (text, mime, enc) = match s {
            Err(e) => { if o.has('E') { st = 1; } (format!("cannot open `{}' ({})", p, sys::strerror(e)), "cannot open", "binary") }
            Ok(s) => {
                let x = |t: String, m: &'static str| (t, m, "binary");
                match s.mode & sys::S_IFMT {
                    sys::S_IFDIR => x(format!("{}{}directory", if s.mode & 0o1000 != 0 { "sticky, " } else { "" }, if s.mode & 0o2000 != 0 { "setgid, " } else { "" }), "inode/directory"),
                    sys::S_IFLNK => { let t = sys::readlink(p).unwrap_or_default(); if fs::exists(p) { x(format!("symbolic link to {}", t), "inode/symlink") } else { x(format!("broken symbolic link to {}", t), "inode/symlink") } }
                    sys::S_IFCHR => x(format!("character special ({}/{})", s.rdev >> 8 & 0xfff, s.rdev & 0xff | s.rdev >> 12 & !0xff), "inode/chardevice"),
                    0o060000 if !o.has('s') => x(format!("block special ({}/{})", s.rdev >> 8 & 0xfff, s.rdev & 0xff | s.rdev >> 12 & !0xff), "inode/blockdevice"),
                    sys::S_IFIFO => x("fifo (named pipe)".into(), "inode/fifo"), 0o140000 => x("socket".into(), "inode/socket"),
                    _ => {
                        let fd = if p == "-" { 0 } else { sys::open(p, sys::O_RDONLY, 0) as i32 };
                        if fd < 0 { x(format!("{}, no read permission", if s.size == 0 { "empty" } else { "regular file" }), "application/octet-stream") } else {
                            let mut d = vec![0u8; 256 << 10]; let mut n = 0; while n < d.len() { let k = sys::read(fd, &mut d[n..]); if k <= 0 { break; } n += k as usize; } d.truncate(n); if fd > 0 { sys::close(fd); }
                            if o.has('p') && p != "-" { sys::utimens(p, (s.atime, s.atime_ns), (s.mtime, s.mtime_ns), true); }
                            let (mut t, mut m) = magic(&d, p);
                            if o.has('z') && p != "-" { if let Some(d) = inside(&d, p) { let (u, n) = magic(&d, p); t = format!("{} ({})", u, t); m = n; } }
                            if s.mode & 0o4000 != 0 { t.insert_str(0, "setuid "); }
                            let enc = if m.starts_with("text/") || t.contains(" text") { if t.contains("ASCII") { "us-ascii" } else if t.contains("UTF-8") { "utf-8" } else if t.contains("UTF-16") { "utf-16le" } else { "iso-8859-1" } } else { "binary" };
                            (t, m, enc)
                        }
                    }
                }
            }
        };
        let what = if o.has('\x01') { mime.to_string() } else if o.has('\x02') { enc.to_string() } else if o.has('i') || o.has('I') { format!("{}; charset={}", mime, enc) } else { text };
        if o.has('b') { println!("{}", what); } else if o.has('0') { print!("{}\0{} {}\n", p, sep, what); } else { let h = format!("{}{}", p, sep); println!("{:<w$} {}", h, what, w = if o.has('N') { 0 } else { w }); }
        if o.has('n') { tnu::io::flush(); }
    }
    st
}

// ---------------------------------------------------------------- nl

pub fn nl(a: &[String]) -> i32 {
    let o = args!("nl", "[-p] [-b | -h | -f a|t|n|pREGEX] [-d delimiter] [-i step] [-l lines] [-n ln|rn|rz] [-s separator] [-v start] [-w width] [file ...]", a, "pb:i:n:s:v:w:h:f:l:d:", &[("body-numbering", 'b'), ("header-numbering", 'h'), ("footer-numbering", 'f'), ("section-delimiter", 'd'), ("join-blank-lines", 'l'), ("no-renumber", 'p'), ("line-increment", 'i'), ("number-format", 'n'), ("number-separator", 's'), ("starting-line-number", 'v'), ("number-width", 'w')]);
    let num = |c: char, d: i64| o.val(c).and_then(|v| v.parse().ok()).unwrap_or(d);
    let (first, step, w, sep) = (num('v', 1), num('i', 1), num('w', 6).max(1) as usize, o.val('s').unwrap_or("\t"));
    let join = num('l', 1).max(1);
    // a page: \:\:\: starts its header, \:\: its body, \: its footer
    let mark = match o.val('d').unwrap_or("\\:") { "" => String::from("\n"), d if d.chars().count() == 1 => format!("{}:", d), d => d.to_string() };
    let mut style = Vec::new();
    for (c, d) in [('h', "n"), ('b', "t"), ('f', "n")] {
        let v = o.val(c).unwrap_or(d);
        let re = match v.strip_prefix('p') { Some(r) => match tnu::regex::Regex::new(r, false, false) { Ok(r) => Some(r), Err(e) => { eprintln!("nl: {}", e); return 1; } }, None => { if !matches!(v, "a" | "t" | "n") { eprintln!("nl: invalid style '{}'", v); return 1; } None } };
        style.push((v.to_string(), re));
    }
    let (mut n, mut part, mut blank) = (first, 1, 0);
    crate::for_inputs("nl", &o.rest, |_, d| for l in String::from_utf8_lossy(&d).lines() {
        if let Some(p) = [3, 2, 1].into_iter().find(|k| l == mark.repeat(*k)) { part = 3 - p; if p == 3 && !o.has('p') { n = first; } blank = 0; println!(); continue; }
        blank = if l.is_empty() { blank + 1 } else { 0 };
        let (s, re) = &style[part];
        let hit = match re { Some(r) => r.is_match(l), None => (s == "a" && (blank == 0 || blank % join == 0)) || (s == "t" && !l.is_empty()) };
        if hit {
            let s = match o.val('n') { Some("ln") => format!("{:<w$}", n), Some("rz") => format!("{:0w$}", n), _ => format!("{:>w$}", n) };
            println!("{}{}{}", s, sep, l); n += step;
        } else { println!("{:w$}{}", "", l, w = w + sep.chars().count()); }
    })
}

// ---------------------------------------------------------------- xxd, hexdump

fn numeral(s: &str) -> Option<u64> { let (h, t) = s.strip_prefix("0x").map(|h| (16, h)).unwrap_or((10, s)); let n = t.trim_end_matches(['k', 'K', 'm', 'M']); Some(u64::from_str_radix(n, h).ok()? * match &t[n.len()..] { "k" | "K" => 1 << 10, "m" | "M" => 1 << 20, _ => 1 }) }
fn printable(b: u8) -> char { if (0x20..0x7f).contains(&b) { b as char } else { '.' } }

/// The part of the input that `-s` and `-n`/`-l` ask for
fn part(cmd: &str, f: Option<&String>, skip: u64, len: u64) -> Result<Vec<u8>, i32> {
    let fd = match f.map(|s| s.as_str()) { None | Some("-") => 0, Some(p) => { let r = sys::open(p, sys::O_RDONLY, 0); if r < 0 { return Err(crate::err(cmd, p, r)); } r as i32 } };
    let mut out = Vec::new(); let mut b = vec![0u8; 65536]; let mut drop = if skip > 0 && sys::lseek(fd, skip as i64, 0) >= 0 { 0 } else { skip };
    while (out.len() as u64) < len { let k = sys::read(fd, &mut b); if k == -4 { continue; } if k < 0 { return Err(crate::err(cmd, f.map(|s| s.as_str()).unwrap_or("-"), k)); } if k == 0 { break; } let s = drop.min(k as u64) as usize; drop -= s as u64; out.extend_from_slice(&b[s..k as usize]); }
    if out.len() as u64 > len { out.truncate(len as usize); }
    Ok(out)
}

pub fn xxd(a: &[String]) -> i32 {
    // xxd takes -ps and -len whole
    let v: Vec<String> = a.iter().map(|w| match w.as_str() { "-ps" | "-plain" | "-postscript" => "-p".into(), "-len" => "-l".into(), "-cols" => "-c".into(), "-seek" => "-s".into(), "-bits" => "-b".into(), "-include" => "-i".into(), "-revert" => "-r".into(), "-upper" => "-u".into(), _ => w.clone() }).collect();
    let o = args!("xxd", "[-biprue] [-c columns] [-g bytes] [-l length] [-s offset] [file [output]]", &v, "biprueEac:g:l:s:o:n:", &[]);
    let num = |c: char| o.val(c).and_then(numeral);
    let out = o.rest.get(1).filter(|f| *f != "-");
    if let Some(f) = out { let r = sys::open(f, sys::O_WRONLY | sys::O_CREAT | if o.has('r') { 0 } else { sys::O_TRUNC }, 0o666); if r < 0 { return crate::err("xxd", f, r); } sys::dup2(r as i32, 1); }
    let d = match part("xxd", o.rest.first(), if o.has('r') { 0 } else { num('s').unwrap_or(0) }, num('l').unwrap_or(u64::MAX)) { Ok(d) => d, Err(c) => return c };
    let hex = |b: u8| if o.has('u') { format!("{:02X}", b) } else { format!("{:02x}", b) };
    if o.has('r') {
        let mut res = Vec::new(); let val = |c: u8| (c as char).to_digit(16).map(|v| v as u8);
        if o.has('p') { let n: Vec<u8> = d.iter().filter_map(|c| val(*c)).collect(); for c in n.chunks_exact(2) { res.push(c[0] << 4 | c[1]); } }
        else { for l in String::from_utf8_lossy(&d).lines() {
            let Some((ad, r)) = l.split_once(':') else { continue }; let Ok(at) = usize::from_str_radix(ad.trim(), 16) else { continue };
            if at > 1 << 30 { eprintln!("xxd: offset {} is too far", ad); return 1; }
            if res.len() < at { res.resize(at, 0); } res.truncate(at.max(res.len()));
            let body = r.strip_prefix(' ').unwrap_or(r); let body = body.split("  ").next().unwrap_or("");
            let n: Vec<u8> = body.bytes().filter_map(val).collect();
            for (i, c) in n.chunks_exact(2).enumerate() { let b = c[0] << 4 | c[1]; if at + i < res.len() { res[at + i] = b; } else { res.push(b); } }
        } }
        tnu::io::flush(); tnu::io::write_all(1, &res); return 0;
    }
    if o.has('p') { let c = num('c').unwrap_or(30) as usize; if c == 0 { for b in &d { print!("{}", hex(*b)); } println!(); } else { for ch in d.chunks(c) { println!("{}", ch.iter().map(|b| hex(*b)).collect::<String>()); } } return 0; }
    if o.has('i') {
        let name: Option<String> = o.val('n').map(String::from).or(o.rest.first().map(|f| f.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect()));
        if let Some(n) = &name { println!("unsigned char {}[] = {{", n); }
        let c = num('c').unwrap_or(12).max(1) as usize; let k = d.len().div_ceil(c);
        for (i, ch) in d.chunks(c).enumerate() { println!("  {}{}", ch.iter().map(|b| format!("0x{}", hex(*b))).collect::<Vec<_>>().join(", "), if i + 1 < k { "," } else { "" }); }
        if let Some(n) = &name { println!("}};\nunsigned int {}_len = {};", n, d.len()); }
        return 0;
    }
    let bits = o.has('b'); let c = num('c').unwrap_or(if bits { 6 } else { 16 }).max(1) as usize; let g = num('g').unwrap_or(if bits { 1 } else if o.has('e') { 4 } else { 2 }) as usize;
    let base = num('s').unwrap_or(0) + num('o').unwrap_or(0);
    let cell = if bits { 8 } else { 2 }; let w = c * cell + if g > 0 { c.div_ceil(g) } else { 1 };
    for (i, ch) in d.chunks(c).enumerate() {
        let mut h = String::new();
        for gr in ch.chunks(if g == 0 { c } else { g }) { let mut v = gr.to_vec(); if o.has('e') { v.reverse(); for _ in v.len()..g { h.push_str("  "); } } for b in v { h.push_str(&if bits { format!("{:08b}", b) } else { hex(b) }); } h.push(' '); }
        println!("{:08x}: {:<w$} {}", base + (i * c) as u64, h, ch.iter().map(|b| printable(*b)).collect::<String>(), w = w);
    }
    0
}

pub fn hexdump(a: &[String]) -> i32 {
    let o = args!("hexdump", "[-bCcdovx] [-n length] [-s offset] [file ...]", a, "bCcdovxn:s:", &[("canonical", 'C'), ("no-squeezing", 'v'), ("length", 'n'), ("skip", 's')]);
    let num = |c: char| o.val(c).and_then(numeral);
    let (mut skip, len) = (num('s').unwrap_or(0), num('n').unwrap_or(u64::MAX));
    let mut d = Vec::new(); let base = skip;
    if o.rest.len() < 2 { d = match part("hexdump", o.rest.first(), skip, len) { Ok(d) => d, Err(c) => return c }; }
    else { for f in &o.rest { let mut p = match part("hexdump", Some(f), 0, u64::MAX) { Ok(d) => d, Err(c) => return c }; let k = skip.min(p.len() as u64); skip -= k; p.drain(..k as usize); d.append(&mut p); } if d.len() as u64 > len { d.truncate(len as usize); } }
    let canon = o.has('C') || fs::basename(&a[0]) == "hd";
    let mode = if canon { 'C' } else { o.last("bcdox").unwrap_or('h') };
    let (mut last, mut star): (&[u8], bool) = (&[], false); let wa = if canon { 8 } else { 7 };
    for (i, ch) in d.chunks(16).enumerate() {
        if !o.has('v') && ch == last { if !star { println!("*"); star = true; } continue; }
        last = ch; star = false;
        let mut l = format!("{:0wa$x}", base + i as u64 * 16);
        match mode {
            'C' => { let mut h = String::new(); for (k, b) in ch.iter().enumerate() { h.push_str(&format!("{}{:02x}", if k % 8 == 0 { "  " } else { " " }, b)); } l = format!("{}{:<50}  |{}|", l, h, ch.iter().map(|b| printable(*b)).collect::<String>()); }
            'b' => for b in ch { l.push_str(&format!(" {:03o}", b)); },
            'c' => for b in ch { l.push_str(&match b { 0 => "  \\0".into(), 7 => "  \\a".into(), 8 => "  \\b".into(), 9 => "  \\t".into(), 10 => "  \\n".into(), 13 => "  \\r".into(), 32..=126 => format!("   {}", *b as char), _ => format!(" {:03o}", b) }); },
            _ => for p in ch.chunks(2) { let v = p[0] as u16 | (*p.get(1).unwrap_or(&0) as u16) << 8; l.push_str(&match mode { 'd' => format!("   {:05}", v), 'o' => format!("  {:06o}", v), 'x' => format!("    {:04x}", v), _ => format!(" {:04x}", v) }); },
        }
        println!("{}", l);
    }
    if !d.is_empty() { println!("{:0wa$x}", base + d.len() as u64); }
    0
}
