//! ls, cat, mkdir, rmdir, rm, touch, chmod, chown, chgrp, du, df, date and
//! base64: what POSIX asks of them and what scripts written for GNU expect.
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use tnu::sys::Stat;
use tnu::{env, eprint, eprintln, fs, print, println, sys, term, time, users, util};

/// Options checked against what the command knows: an unknown one is an error,
/// not a silent no-op.
pub struct Args { got: Vec<(char, String)>, pub rest: Vec<String> }

impl Args {
    /// `short`: letters, `x:` takes a value. `long`: names and the letter each
    /// stands for (`name?` has an optional value, given only as --name=value).
    pub fn parse(cmd: &str, usage: &str, a: &[String], short: &str, long: &[(&str, char)]) -> Result<Args, i32> {
        let mut o = Args { got: Vec::new(), rest: Vec::new() };
        let takes = |c: char| short.find(c).is_some_and(|i| short[i + c.len_utf8()..].starts_with(':'));
        let bad = |m: String| -> i32 { eprintln!("{}: {}\nusage: {} {}", cmd, m, cmd, usage); if matches!(cmd, "ls" | "diff" | "cmp") { 2 } else { 1 } };
        let mut i = 1;
        while i < a.len() {
            let w = &a[i]; i += 1;
            if w == "--" { o.rest.extend_from_slice(&a[i..]); break; }
            if let Some(l) = w.strip_prefix("--") {
                let (n, v) = l.split_once('=').map(|(n, v)| (n, Some(v))).unwrap_or((l, None));
                if n == "help" { println!("usage: {} {}\nSee man {}.", cmd, usage, cmd); tnu::io::flush(); return Err(0); }
                if n == "version" { println!("{} (FreeTNU) {}", cmd, env!("CARGO_PKG_VERSION")); return Err(0); }
                let mut hits: Vec<&(&str, char)> = long.iter().filter(|x| x.0.trim_end_matches('?') == n).collect();
                if hits.is_empty() { hits = long.iter().filter(|x| x.0.starts_with(n)).collect(); }
                if hits.is_empty() || hits.iter().any(|h| h.1 != hits[0].1) { return Err(bad(format!("unknown option --{}", n))); }
                let c = hits[0].1;
                if takes(c) && !hits[0].0.ends_with('?') {
                    let v = match v { Some(v) => v.to_string(), None if i < a.len() => { i += 1; a[i - 1].clone() } None => return Err(bad(format!("--{} needs a value", n))) };
                    o.got.push((c, v));
                } else { o.got.push((c, v.unwrap_or("").to_string())); }
                continue;
            }
            if w.len() < 2 || !w.starts_with('-') { o.rest.push(w.clone()); continue; }
            let cs: Vec<char> = w[1..].chars().collect();
            let mut j = 0;
            while j < cs.len() {
                let c = cs[j]; j += 1;
                if c == ':' || !short.contains(c) { return Err(bad(format!("unknown option -{}", c))); }
                if takes(c) {
                    let v = if j < cs.len() { cs[j..].iter().collect() } else if i < a.len() { i += 1; a[i - 1].clone() } else { return Err(bad(format!("-{} needs a value", c))) };
                    o.got.push((c, v)); break;
                }
                o.got.push((c, String::new()));
            }
        }
        Ok(o)
    }
    pub fn has(&self, c: char) -> bool { self.got.iter().any(|g| g.0 == c) }
    pub fn val(&self, c: char) -> Option<&str> { self.got.iter().rev().find(|g| g.0 == c).map(|g| g.1.as_str()) }
    pub fn all(&self, c: char) -> impl Iterator<Item = &str> { self.got.iter().filter(move |g| g.0 == c).map(|g| g.1.as_str()) }
    /// Which of these was given last
    pub fn last(&self, of: &str) -> Option<char> { self.got.iter().rev().find(|g| of.contains(g.0)).map(|g| g.0) }
}
macro_rules! args { ($($x:tt)*) => { match Args::parse($($x)*) { Ok(o) => o, Err(c) => return c } } }

fn umask() -> u32 { let m = sys::umask(0o022); sys::umask(m); m }
fn sc(n: u64, a: u64, b: u64, c: u64) -> i64 { unsafe { sys::syscall3(n, a, b, c) } }
fn major(d: u64) -> u64 { (d >> 8 & 0xfff) | (d >> 32 & !0xfff) }
fn minor(d: u64) -> u64 { (d & 0xff) | (d >> 12 & !0xff) }
fn ask(q: &str) -> bool { eprint!("{}", q); tnu::io::flush(); tnu::io::read_line_stdin().is_some_and(|l| l.trim_start().to_lowercase().starts_with(['y', 's'])) }

// ---------------------------------------------------------------- ls

/// Columns a name takes: wide East Asian characters and emoji take two.
fn width(s: &str) -> usize {
    s.chars().map(|c| { let c = c as u32; if (0x300..0x370).contains(&c) || (0x200b..0x2010).contains(&c) || (0xfe00..0xfe10).contains(&c) { 0 } else if (0x1100..0x1160).contains(&c) || (0x2e80..0xa4d0).contains(&c) || (0xac00..0xd7a4).contains(&c) || (0xf900..0xfb00).contains(&c) || (0xfe30..0xfe70).contains(&c) || (0xff00..0xff61).contains(&c) || (0x1f300..0x1faff).contains(&c) || (0x20000..0x3fffe).contains(&c) { 2 } else { 1 } }).sum()
}

struct Ent { name: String, path: String, s: Stat }

fn c_locale() -> bool { ["LC_ALL", "LC_COLLATE", "LANG"].iter().find_map(|v| env::var(v).filter(|x| !x.is_empty())).is_some_and(|v| v == "C" || v == "POSIX") }

/// 1.9 before 1.10
fn natural(a: &str, b: &str) -> core::cmp::Ordering {
    let (mut x, mut y) = (a.as_bytes(), b.as_bytes());
    loop {
        match (x.first(), y.first()) {
            (None, None) => return a.cmp(b), (None, _) => return core::cmp::Ordering::Less, (_, None) => return core::cmp::Ordering::Greater,
            (Some(p), Some(q)) if p.is_ascii_digit() && q.is_ascii_digit() => {
                let run = |s: &[u8]| s.iter().take_while(|c| c.is_ascii_digit()).count();
                let (n, m) = (run(x), run(y));
                let t = |s: &[u8]| -> Vec<u8> { s.iter().skip_while(|c| **c == b'0').copied().collect() };
                let (u, v) = (t(&x[..n]), t(&y[..m]));
                let o = u.len().cmp(&v.len()).then_with(|| u.cmp(&v)); if o.is_ne() { return o; }
                x = &x[n..]; y = &y[m..];
            }
            (Some(p), Some(q)) => { if p != q { return p.cmp(q); } x = &x[1..]; y = &y[1..]; }
        }
    }
}

fn paint(e: &Ent, color: bool, mark: Option<char>, quote: &dyn Fn(&str) -> String) -> (String, usize) {
    let t = e.s.mode & sys::S_IFMT;
    let exec = e.s.mode & 0o111 != 0;
    let suffix = match mark {
        None => "", Some('p') => if t == sys::S_IFDIR { "/" } else { "" },
        _ => match t { sys::S_IFDIR => "/", sys::S_IFLNK => "@", sys::S_IFIFO => "|", 0o140000 => "=", sys::S_IFREG if exec => "*", _ => "" },
    };
    let n = quote(&e.name);
    let w = width(&n) + suffix.len();
    if !color { return (format!("{}{}", n, suffix), w); }
    let ends = |l: &[&str]| l.iter().any(|x| e.name.ends_with(x));
    let c = match t {
        sys::S_IFDIR => if e.s.mode & 0o1002 == 0o1002 { "30;42" } else if e.s.mode & 0o002 != 0 { "34;42" } else { "1;34" },
        sys::S_IFLNK => if sys::stat(&e.path).is_err() { "1;31" } else { "1;36" },
        sys::S_IFCHR | 0o060000 => "1;33", sys::S_IFIFO => "33", 0o140000 => "1;35",
        _ if e.s.mode & 0o4000 != 0 => "37;41", _ if e.s.mode & 0o2000 != 0 => "30;43", _ if exec => "1;32",
        _ if ends(&[".tpkg", ".tar", ".gz", ".tgz", ".xz", ".zst", ".bz2", ".zip", ".deb", ".rpm", ".7z"]) => "1;31",
        _ if ends(&[".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg", ".mp4", ".mkv", ".webm"]) => "1;35", _ if ends(&[".mp3", ".flac", ".ogg", ".wav", ".opus"]) => "36", _ => "",
    };
    (if c.is_empty() { format!("{}{}", n, suffix) } else { format!("\x1b[{}m{}\x1b[0m{}", c, n, suffix) }, w)
}

fn sizes(o: &Args, v: u64) -> String {
    let h = |b: f64| { let mut v = v as f64; let mut i = 0; let u = ["", "K", "M", "G", "T", "P", "E"]; while v >= b && i < 6 { v /= b; i += 1; } if i == 0 { format!("{}", v as u64) } else { let r = libm_ceil(v * 10.0) / 10.0; if r < 10.0 { format!("{:.1}{}", r, u[i]) } else { format!("{:.0}{}", libm_ceil(v), u[i]) } } };
    if o.has('h') { h(1024.0) } else if o.has('\x01') { h(1000.0) } else { v.to_string() }
}
fn libm_ceil(v: f64) -> f64 { let t = v as u64 as f64; if v > t { t + 1.0 } else { t } }

pub fn ls(a: &[String]) -> i32 {
    let o = args!("ls", "[-1AaBbCcdFfGgHhiklLmNnopQqRrSstUuvXx] [-I pattern] [-w columns] [--color[=when]] [--time-style=style] [--group-directories-first] [file ...]", a, "1AaBbCcdFfGgHhiklLmNnopQqRrSstUuvXxI:w:T:\x01\x02:\x03:\x04\x05:\x06:\x07:\x08:",
        &[("all", 'a'), ("almost-all", 'A'), ("ignore-backups", 'B'), ("escape", 'b'), ("directory", 'd'), ("classify?", 'F'), ("file-type", 'F'), ("no-group", 'G'), ("human-readable", 'h'), ("si", '\x01'), ("inode", 'i'), ("kibibytes", 'k'), ("dereference", 'L'), ("dereference-command-line", 'H'), ("literal", 'N'), ("numeric-uid-gid", 'n'), ("indicator-style", '\x08'), ("quote-name", 'Q'), ("hide-control-chars", 'q'), ("show-control-chars", 'N'), ("recursive", 'R'), ("reverse", 'r'), ("size", 's'), ("ignore", 'I'), ("hide", 'I'), ("width", 'w'), ("tabsize", 'T'),
          ("color?", '\x02'), ("time-style", '\x03'), ("full-time", '\x04'), ("sort", '\x05'), ("time", '\x06'), ("group-directories-first", '\x07'), ("quoting-style", 'T'), ("block-size", 'T')]);
    let tty = tnu::io::is_tty(1);
    let color = match o.val('\x02') { Some("never" | "none" | "no") => false, Some("" | "always" | "yes" | "force") => true, _ => tty && env::var("NO_COLOR").is_none_or(|v| v.is_empty()) && env::var("TERM").is_none_or(|t| t != "dumb") };
    let long = o.has('\x04') || o.last("lCx1m").is_some_and(|c| c == 'l') || (o.last("lCx1m").is_none_or(|c| c == '1') && o.has('l')) || o.last("gonC").is_some_and(|c| c != 'C');
    let style = o.last("Cx1ml");
    let one = style == Some('1') || (style.is_none() && !tty);
    let mark = match o.val('\x08') { Some("slash") => Some('p'), Some("none") => None, Some(_) => Some('F'), None => if o.has('F') && !matches!(o.val('F'), Some("never")) && (o.val('F') != Some("auto") || tty) { Some('F') } else if o.has('p') { Some('p') } else { None } };
    let when = match o.val('\x06') { Some("atime" | "access" | "use") => 'u', Some("ctime" | "status") => 'c', Some(_) => 'm', None => o.last("uc").unwrap_or('m') };
    let sort = match o.val('\x05') { Some("none") => 'U', Some("size") => 'S', Some("time") => 't', Some("version") => 'v', Some("extension") => 'X', Some("name") => 'n', _ => o.last("UfSvXt").map(|c| if c == 'f' { 'U' } else { c }).unwrap_or(if !long && (o.has('u') || o.has('c')) { 't' } else { 'n' }) };
    let all = o.has('a') || o.has('f');
    let stamp = |s: &Stat| match when { 'u' => (s.atime, s.atime_ns), 'c' => (s.ctime, s.ctime_ns), _ => (s.mtime, s.mtime_ns) };
    let quote = |n: &str| -> String {
        if o.has('Q') { return format!("\"{}\"", n.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")); }
        if o.has('b') { return n.replace('\\', "\\\\").replace(' ', "\\ ").replace('\n', "\\n").replace('\t', "\\t"); }
        if (tty && !o.has('N')) || o.has('q') { n.chars().map(|c| if c.is_control() { '?' } else { c }).collect() } else { n.to_string() }
    };
    let cl = c_locale();
    let (mut unames, mut gnames): (BTreeMap<u32, String>, BTreeMap<u32, String>) = (BTreeMap::new(), BTreeMap::new());
    let now = time::now();
    let mut st = 0;
    let mut out = |v: &mut Vec<Ent>, listing: bool| {
        match sort { 'U' => {} 't' => v.sort_by(|x, y| stamp(&y.s).cmp(&stamp(&x.s)).then_with(|| x.name.cmp(&y.name))), 'S' => v.sort_by(|x, y| y.s.size.cmp(&x.s.size).then_with(|| x.name.cmp(&y.name))), 'v' => v.sort_by(|x, y| natural(&x.name, &y.name)),
            'X' => { let ext = |n: &str| n.rfind('.').filter(|i| *i > 0).map(|i| n[i..].to_string()).unwrap_or_default(); v.sort_by(|x, y| ext(&x.name).cmp(&ext(&y.name)).then_with(|| x.name.cmp(&y.name))) }
            _ if cl => v.sort_by(|x, y| x.name.cmp(&y.name)),
            _ => v.sort_by_cached_key(|x| (x.name.trim_start_matches('.').to_lowercase(), x.name.clone())) }
        if o.has('r') && sort != 'U' { v.reverse(); }
        if o.has('\x07') { v.sort_by_key(|e| !(e.s.is_dir() || (e.s.is_link() && fs::is_dir(&e.path)))); }
        let blocks = |s: &Stat| if o.has('h') { sizes(&o, s.blocks as u64 * 512) } else { (s.blocks as u64).div_ceil(2).to_string() };
        if listing && (long || o.has('s')) { let t: u64 = v.iter().map(|e| e.s.blocks as u64).sum(); println!("total {}", if o.has('h') { sizes(&o, t * 512) } else { t.div_ceil(2).to_string() }); }
        let wi = if o.has('i') { v.iter().map(|e| e.s.ino.to_string().len()).max().unwrap_or(1) } else { 0 };
        let wb = if o.has('s') { v.iter().map(|e| blocks(&e.s).len()).max().unwrap_or(1) } else { 0 };
        let lead = |e: &Ent| { let mut l = String::new(); if wi > 0 { l.push_str(&format!("{:>wi$} ", e.s.ino)); } if wb > 0 { l.push_str(&format!("{:>wb$} ", blocks(&e.s))); } l };
        if long {
            let rows: Vec<(String, String, String, String)> = v.iter().map(|e| {
                let u = if o.has('n') { e.s.uid.to_string() } else { unames.entry(e.s.uid).or_insert_with(|| users::name_of(e.s.uid)).clone() };
                let g = if o.has('n') { e.s.gid.to_string() } else { gnames.entry(e.s.gid).or_insert_with(|| users::group_name(e.s.gid)).clone() };
                let dev = matches!(e.s.mode & sys::S_IFMT, sys::S_IFCHR | 0o060000);
                (e.s.nlink.to_string(), u, g, if dev { format!("{}, {}", major(e.s.rdev), minor(e.s.rdev)) } else { sizes(&o, e.s.size) })
            }).collect();
            let w = |f: &dyn Fn(&(String, String, String, String)) -> usize| rows.iter().map(f).max().unwrap_or(0);
            let (wl, wu, wg, ws) = (w(&|r| r.0.len()), w(&|r| r.1.len()), w(&|r| r.2.len()), w(&|r| r.3.len()));
            for (e, r) in v.iter().zip(&rows) {
                let (t, ns) = stamp(&e.s);
                let ts = if o.has('\x04') { "full-iso" } else { o.val('\x03').unwrap_or("locale") };
                let recent = t <= now + 60 && now.saturating_sub(t) < 15778476;
                let date = time::strftime(match ts { "full-iso" => "%Y-%m-%d %H:%M:%S.%N %z", "long-iso" => "%Y-%m-%d %H:%M", "iso" => if recent { "%m-%d %H:%M" } else { "%Y-%m-%d " }, x if x.starts_with('+') => &x[1..], _ => if recent { "%b %e %H:%M" } else { "%b %e  %Y" } }, t as i64, ns as u32, false);
                let mut l = format!("{}{} {:>wl$} ", lead(e), util::mode_string(e.s.mode), r.0);
                if !o.has('g') { l.push_str(&format!("{:<wu$} ", r.1)); }
                if !o.has('o') && !o.has('G') { l.push_str(&format!("{:<wg$} ", r.2)); }
                l.push_str(&format!("{:>ws$} {} {}", r.3, date, paint(e, color, if e.s.is_link() { None } else { mark }, &quote).0));
                if e.s.is_link() { if let Ok(t) = sys::readlink(&e.path) { l.push_str(&format!(" -> {}", quote(&t))); } }
                println!("{}", l);
            }
            return;
        }
        let cells: Vec<(String, usize)> = v.iter().map(|e| { let l = lead(e); let (t, w) = paint(e, color, mark, &quote); (format!("{}{}", l, t), w + l.len()) }).collect();
        if one { for c in cells { println!("{}", c.0); } return; }
        let cols = o.val('w').and_then(|w| w.parse().ok()).or_else(|| env::var("COLUMNS").and_then(|c| c.parse().ok()).filter(|_| !tty)).unwrap_or(if tty { term::size().0 } else { 80 }).max(1);
        if style == Some('m') {
            let mut at = 0; for (i, (c, w)) in cells.iter().enumerate() { let end = i + 1 == cells.len(); if at > 0 && at + w + 2 > cols { println!(); at = 0; } print!("{}{}", c, if end { "" } else { ", " }); at += w + 2; }
            if !cells.is_empty() { println!(); } return;
        }
        if cells.is_empty() { return; }
        let across = style == Some('x');
        let n = cells.len();
        // the fewest rows whose columns, each as wide as its widest name, fit
        let (mut rows, mut ws) = (n, vec![0]);
        for r in 1..=n {
            let per = n.div_ceil(r); let mut w = vec![0usize; per];
            for (i, c) in cells.iter().enumerate() { let k = if across { i % per } else { i / r }; w[k] = w[k].max(c.1); }
            if w.iter().sum::<usize>() + 2 * (per - 1) <= cols || r == n { rows = r; ws = w; break; }
        }
        let per = ws.len();
        for r in 0..rows {
            let mut l = String::new();
            for k in 0..per {
                let Some(c) = cells.get(if across { r * per + k } else { k * rows + r }) else { break };
                l.push_str(&c.0);
                let more = cells.get(if across { r * per + k + 1 } else { (k + 1) * rows + r }).is_some() && k + 1 < per;
                if more { for _ in c.1..ws[k] + 2 { l.push(' '); } }
            }
            println!("{}", l);
        }
    };
    let get = |p: &str, follow: bool| if follow { sys::stat(p).or_else(|_| sys::lstat(p)) } else { sys::lstat(p) };
    let here = [String::from(".")];
    let (mut files, mut dirs): (Vec<Ent>, Vec<Ent>) = (Vec::new(), Vec::new());
    for p in if o.rest.is_empty() { &here[..] } else { &o.rest } {
        match get(p, o.has('L') || o.has('H') || (!long && !o.has('d') && mark != Some('F'))) {
            Ok(s) => { let e = Ent { name: p.clone(), path: p.clone(), s }; let d = s.is_dir() || (s.is_link() && !long && fs::is_dir(p)); if d && !o.has('d') { dirs.push(e) } else { files.push(e) } }
            Err(e) => { eprintln!("ls: cannot access '{}': {}", p, sys::strerror(e)); st = 2; }
        }
    }
    let heads = o.rest.len() > 1 || o.has('R');
    let mut first = files.is_empty();
    if !files.is_empty() { out(&mut files, false); }
    if sort != 'U' { dirs.sort_by(|x, y| x.name.cmp(&y.name)); if o.has('r') { dirs.reverse(); } }
    dirs.reverse();
    while let Some(d) = dirs.pop() {
        if heads { if !first { println!(); } println!("{}:", quote(&d.path)); }
        first = false;
        let es = match fs::read_dir(&d.path) { Ok(v) => v, Err(e) => { tnu::io::flush(); eprintln!("ls: cannot open directory '{}': {}", d.path, sys::strerror(e)); st = st.max(if o.rest.contains(&d.path) { 2 } else { 1 }); continue; } };
        let mut v: Vec<Ent> = Vec::new();
        if all && !(o.has('A') && o.last("aA") == Some('A')) { for n in [".", ".."] { let p = fs::join(&d.path, n); v.push(Ent { name: n.to_string(), s: sys::stat(&p).unwrap_or_default(), path: p }); } }
        for e in es {
            if e.name.starts_with('.') && !all && !o.has('A') { continue; }
            if (o.has('B') && e.name.ends_with('~')) || o.all('I').any(|p| util::glob_match(p, &e.name)) { continue; }
            let p = fs::join(&d.path, &e.name);
            match get(&p, o.has('L')) { Ok(s) => v.push(Ent { name: e.name, path: p, s }), Err(-2) => {} Err(x) => { eprintln!("ls: cannot access '{}': {}", p, sys::strerror(x)); st = st.max(1); } }
        }
        out(&mut v, true);
        if o.has('R') { for e in v.into_iter().rev() { if e.s.is_dir() && e.name != "." && e.name != ".." { dirs.push(e); } } }
    }
    st
}

// ---------------------------------------------------------------- cat

pub fn cat(a: &[String]) -> i32 {
    let o = args!("cat", "[-AbeEnstTuv] [file ...]", a, "AbeEnstTuv", &[("show-all", 'A'), ("number-nonblank", 'b'), ("show-ends", 'E'), ("number", 'n'), ("squeeze-blank", 's'), ("show-tabs", 'T'), ("show-nonprinting", 'v')]);
    let h = |c: &str| c.chars().any(|c| o.has(c));
    let (num, nonblank, ends, tabs, vis, squeeze) = (o.has('n'), o.has('b'), h("AeE"), h("AtT"), h("Aetv"), o.has('s'));
    let plain = !(num || nonblank || ends || tabs || vis || squeeze);
    let mut st = 0; let (mut n, mut bol, mut blank) = (1u64, true, 0);
    let dash = [String::from("-")];
    let me = sys::fstat(1).ok().filter(|s| s.is_file());
    let mut buf = vec![0u8; 128 << 10];
    tnu::io::flush();
    for f in if o.rest.is_empty() { &dash[..] } else { &o.rest } {
        let fd = if f == "-" { 0 } else { let r = sys::open(f, sys::O_RDONLY, 0); if r < 0 { st = crate::err("cat", f, r); continue; } r as i32 };
        if let (Some(m), Ok(s)) = (&me, sys::fstat(fd)) { if (m.dev, m.ino) == (s.dev, s.ino) && s.size > 0 { eprintln!("cat: {}: input file is output file", f); st = 1; if fd > 0 { sys::close(fd); } continue; } }
        loop {
            let k = sys::read(fd, &mut buf);
            if k == -4 { continue; }
            if k < 0 { st = crate::err("cat", f, k); }
            if k <= 0 { break; }
            let d = &buf[..k as usize];
            if plain { if !tnu::io::write_all(1, d) { return 1; } continue; }
            let mut t = Vec::with_capacity(d.len() * 2);
            for &b in d {
                if bol && b == b'\n' { blank += 1; if squeeze && blank > 1 { continue; } } else if bol { blank = 0; }
                if bol && ((num && !nonblank) || (nonblank && b != b'\n')) { t.extend_from_slice(format!("{:6}\t", n).as_bytes()); n += 1; }
                bol = b == b'\n';
                match b {
                    b'\n' => { if ends { t.push(b'$'); } t.push(b); }
                    b'\t' if !tabs => t.push(b), b'\t' => t.extend_from_slice(b"^I"),
                    _ if !vis => t.push(b),
                    _ => { let mut c = b; if c >= 128 { t.extend_from_slice(b"M-"); c -= 128; } if c < 32 { t.extend_from_slice(&[b'^', c + 64]); } else if c == 127 { t.extend_from_slice(b"^?"); } else { t.push(c); } }
                }
            }
            if !tnu::io::write_all(1, &t) { return 1; }
        }
        if fd != 0 { sys::close(fd); }
    }
    st
}

// ---------------------------------------------------------------- directories, removal

/// A mode in octal or as chmod(1) writes it, applied to `old`.
pub fn mode_of(spec: &str, old: u32, dir: bool, mask: u32) -> Option<u32> {
    if spec.bytes().all(|b| (b'0'..=b'7').contains(&b)) && !spec.is_empty() {
        let m = u32::from_str_radix(spec, 8).ok().filter(|m| *m <= 0o7777)?;
        // set-group-ID directories stay so unless told in five digits
        return Some(if dir && spec.len() < 5 { m | old & 0o6000 } else { m });
    }
    let mut m = old & 0o7777;
    for cl in spec.split(',') {
        let c: Vec<char> = cl.chars().collect();
        let mut i = 0; let mut who = 0;
        while i < c.len() { who |= match c[i] { 'u' => 0o4700, 'g' => 0o2070, 'o' => 0o1007, 'a' => 0o7777, _ => break }; i += 1; }
        let implicit = who == 0; if implicit { who = 0o7777; }
        if i == c.len() { return None; }
        while i < c.len() {
            let op = c[i]; if !"+-=".contains(op) { return None; } i += 1;
            let mut b = 0;
            if i < c.len() && "ugo".contains(c[i]) { let v = match c[i] { 'u' => m >> 6, 'g' => m >> 3, _ => m } & 7; b = v << 6 | v << 3 | v; i += 1; }
            else { while i < c.len() && !"+-=".contains(c[i]) { b |= match c[i] { 'r' => 0o444, 'w' => 0o222, 'x' => 0o111, 'X' => if dir || m & 0o111 != 0 { 0o111 } else { 0 }, 's' => 0o6000, 't' => 0o1000, _ => return None }; i += 1; } }
            let mut b = b & who; if implicit { b &= !(mask & 0o777); }
            m = match op { '+' => m | b, '-' => m & !b, _ => { let clear = if dir { who & 0o1777 } else { who }; (m & !clear) | b } };
        }
    }
    Some(m)
}

pub fn mkdir(a: &[String]) -> i32 {
    let o = args!("mkdir", "[-pv] [-m mode] directory ...", a, "pvm:Z", &[("parents", 'p'), ("verbose", 'v'), ("mode", 'm')]);
    if o.rest.is_empty() { eprintln!("mkdir: no directory given"); return 1; }
    let mask = umask();
    let mode = match o.val('m') { Some(m) => match mode_of(m, 0o777, true, mask) { Some(m) => Some(m), None => { eprintln!("mkdir: invalid mode '{}'", m); return 1; } }, None => None };
    let mut st = 0;
    for p in &o.rest {
        let say = |p: &str| if o.has('v') { println!("mkdir: created directory '{}'", p); };
        if o.has('p') {
            let t = p.trim_end_matches('/');
            // every parent in turn; those made here can be entered and written
            for (i, _) in t.match_indices('/').filter(|(i, _)| *i > 0) {
                if !fs::exists(&t[..i]) && sys::mkdir(&t[..i], 0o777) == 0 { if mask & 0o300 != 0 { sys::chmod(&t[..i], 0o777 & !mask | 0o300); } say(&t[..i]); }
            }
            if fs::is_dir(p) { continue; }
        }
        let r = sys::mkdir(p, mode.map(|m| m & 0o777).unwrap_or(0o777));
        if r < 0 { if r == -17 && o.has('p') && fs::is_dir(p) { continue; } st = crate::err("mkdir", &format!("cannot create directory '{}'", p), r); continue; }
        if let Some(m) = mode { sys::chmod(p, m); }
        say(p);
    }
    st
}

pub fn rmdir(a: &[String]) -> i32 {
    let o = args!("rmdir", "[-pv] [--ignore-fail-on-non-empty] directory ...", a, "pv\x01", &[("parents", 'p'), ("verbose", 'v'), ("ignore-fail-on-non-empty", '\x01')]);
    if o.rest.is_empty() { eprintln!("rmdir: no directory given"); return 1; }
    let mut st = 0;
    for p in &o.rest {
        let mut q = p.trim_end_matches('/').to_string(); if q.is_empty() { q = p.clone(); }
        loop {
            if o.has('v') { println!("rmdir: removing directory, '{}'", q); }
            let r = sys::rmdir(&q);
            if r < 0 { if !(o.has('\x01') && r == -39) { st = crate::err("rmdir", &format!("failed to remove '{}'", q), r); } break; }
            let up = fs::dirname(&q);
            if !o.has('p') || !q.contains('/') || up == "/" || up == "." { break; }
            q = up;
        }
    }
    st
}

struct Rm { rec: bool, dir: bool, force: bool, each: bool, verbose: bool, dev: Option<u64>, tty: bool, st: i32 }
impl Rm {
    fn fail(&mut self, p: &str, e: i64) -> bool { if !(self.force && e == -2) { crate::err("rm", &format!("cannot remove '{}'", p), e); self.st = 1; } false }
    /// True when `p` is gone.
    fn go(&mut self, p: &str) -> bool {
        let s = match sys::lstat(p) { Ok(s) => s, Err(e) => return self.fail(p, e) };
        let locked = !s.is_link() && !self.force && self.tty && !sys::access(p, 2);
        let what = match s.mode & sys::S_IFMT { sys::S_IFDIR => "directory", sys::S_IFLNK => "symbolic link", sys::S_IFREG if s.size == 0 => "regular empty file", sys::S_IFREG => "regular file", _ => "special file" };
        if s.is_dir() {
            if !self.rec && !self.dir { return self.fail(p, -21); }
            if self.dev.is_some_and(|d| d != s.dev) { eprintln!("rm: skipping '{}': it is on another file system", p); self.st = 1; return false; }
            let es = match fs::read_dir(p) { Ok(v) => v, Err(e) => { if sys::rmdir(p) == 0 { return true; } return self.fail(p, e) } };
            if !es.is_empty() {
                if !self.rec { return self.fail(p, -39); }
                if (self.each || locked) && !ask(&format!("rm: descend into directory '{}'? ", p)) { return false; }
                let mut all = true;
                for e in es { all &= self.go(&fs::join(p, &e.name)); }
                if !all { return false; }
            }
            if self.each && !ask(&format!("rm: remove directory '{}'? ", p)) { return false; }
            let r = sys::rmdir(p); if r < 0 { return self.fail(p, r); }
            if self.verbose { println!("removed directory '{}'", p); }
            return true;
        }
        if (self.each || locked) && !ask(&format!("rm: remove {}{} '{}'? ", if locked { "write-protected " } else { "" }, what, p)) { return false; }
        let r = sys::unlink(p); if r < 0 { return self.fail(p, r); }
        if self.verbose { println!("removed '{}'", p); }
        true
    }
}

pub fn rm(a: &[String]) -> i32 {
    let o = args!("rm", "[-dfIiRrv] [--one-file-system] [--no-preserve-root] file ...", a, "dfIiRrv\x01\x02\x03\x04:", &[("dir", 'd'), ("force", 'f'), ("interactive?", '\x04'), ("recursive", 'r'), ("verbose", 'v'), ("one-file-system", '\x01'), ("preserve-root?", '\x02'), ("no-preserve-root", '\x03')]);
    let force = o.last("fiI\x04") == Some('f');
    if o.rest.is_empty() { if force { return 0; } eprintln!("rm: no file given"); return 1; }
    let rec = o.has('r') || o.has('R');
    let (each, once) = match o.last("fiI\x04") { Some('i') => (true, false), Some('I') => (false, true), Some('\x04') => match o.val('\x04') { Some("never" | "no" | "none") => (false, false), Some("once") => (false, true), _ => (true, false) }, _ => (false, false) };
    if once && (rec || o.rest.len() > 3) && !ask(&format!("rm: remove {} argument{}{}? ", o.rest.len(), if o.rest.len() == 1 { "" } else { "s" }, if rec { " recursively" } else { "" })) { return 0; }
    let root = sys::stat("/").ok();
    let mut r = Rm { rec, dir: o.has('d'), force, each, verbose: o.has('v'), dev: None, tty: tnu::io::is_tty(0), st: 0 };
    for p in &o.rest {
        let t = p.trim_end_matches('/'); let last = t.rsplit('/').next().unwrap_or(t);
        if last == "." || last == ".." { eprintln!("rm: refusing to remove '.' or '..': skipping '{}'", p); r.st = 1; continue; }
        let s = sys::lstat(p).ok();
        if let (Some(s), Some(q)) = (&s, &root) { if rec && !o.has('\x03') && (s.dev, s.ino) == (q.dev, q.ino) { eprintln!("rm: refusing to remove '/' (to go back to an earlier system, use tnusnap)"); r.st = 1; continue; } }
        r.dev = if o.has('\x01') { s.map(|s| s.dev) } else { None };
        // "link/" would name the directory behind the link
        r.go(if t.is_empty() { p } else if s.is_some_and(|s| s.is_dir()) { t } else { p });
    }
    r.st
}

// ---------------------------------------------------------------- times, modes, owners

/// [[CC]YY]MMDDhhmm[.ss] of touch -t and of date's own argument order aside
fn touch_time(s: &str, utc: bool) -> Option<i64> {
    let (d, sec) = s.split_once('.').unwrap_or((s, "0"));
    if !d.bytes().all(|b| b.is_ascii_digit()) { return None; }
    let y = match d.len() { 8 => time::localtime(time::now()).0.year, 10 => { let y: i64 = d[..2].parse().ok()?; y + if y < 69 { 2000 } else { 1900 } } 12 => d[..4].parse().ok()?, _ => return None };
    let r = &d[d.len() - 8..]; let n = |i: usize| r[i..i + 2].parse::<i64>().unwrap_or(99);
    let (mo, da, h, mi, sec) = (n(0), n(2), n(4), n(6), sec.parse::<i64>().ok()?);
    if !(1..=12).contains(&mo) || !(1..=31).contains(&da) || h > 23 || mi > 59 || sec > 60 { return None; }
    let t = time::days_from_civil(y, mo as u32, da as u32) * 86400 + h * 3600 + mi * 60 + sec;
    Some(if utc { t } else { time::from_local(t) })
}

pub fn touch(a: &[String]) -> i32 {
    let o = args!("touch", "[-achm] [-d date] [-r file] [-t [[CC]YY]MMDDhhmm[.SS]] file ...", a, "achmfd:r:t:\x01:", &[("no-create", 'c'), ("date", 'd'), ("no-dereference", 'h'), ("reference", 'r'), ("time", '\x01')]);
    if o.rest.is_empty() { eprintln!("touch: no file given"); return 1; }
    const NOW: (u64, u64) = (0, (1 << 30) - 1);
    const OMIT: (u64, u64) = (0, (1 << 30) - 2);
    let (mut at, mut mt) = (NOW, NOW);
    let base = match o.val('r') { Some(r) => match sys::stat(r) { Ok(s) => { at = (s.atime, s.atime_ns); mt = (s.mtime, s.mtime_ns); (s.mtime as i64, s.mtime_ns as u32) } Err(e) => return crate::err("touch", r, e) }, None => { let n = sys::clock_realtime(); (n.0 as i64, n.1 as u32) } };
    if let Some(d) = o.val('d') { match time::parse_when(d, base, false) { Some((t, n)) => { at = (t.max(0) as u64, n as u64); mt = at; } None => { eprintln!("touch: '{}' is not a date", d); return 1; } } }
    if let Some(t) = o.val('t') { match touch_time(t, false) { Some(t) => { at = (t.max(0) as u64, 0); mt = at; } None => { eprintln!("touch: '{}' is not a time ([[CC]YY]MMDDhhmm[.SS])", t); return 1; } } }
    let (oa, om) = match o.val('\x01') { Some("access" | "atime" | "use") => (true, false), Some("modify" | "mtime") => (false, true), _ => (o.has('a'), o.has('m')) };
    if oa && !om { mt = OMIT; } if om && !oa { at = OMIT; }
    let mut st = 0;
    for p in &o.rest {
        if p == "-" { continue; }
        let mut r = sys::utimens(p, at, mt, o.has('h'));
        if r == -2 {
            if o.has('c') || o.has('h') { continue; }
            let fd = sys::open(p, sys::O_WRONLY | sys::O_CREAT, 0o666);
            if fd < 0 { st = crate::err("touch", &format!("cannot touch '{}'", p), fd); continue; }
            sys::close(fd as i32);
            r = if at == NOW && mt == NOW { 0 } else { sys::utimens(p, at, mt, false) };
        }
        if r < 0 { st = crate::err("touch", &format!("cannot touch '{}'", p), r); }
    }
    st
}

/// `p` and, with `rec`, everything below, never through links found there.
fn walk(cmd: &str, p: &str, rec: bool, quiet: bool, st: &mut i32, f: &mut dyn FnMut(&str, &Stat, bool) -> bool) { walk_links(cmd, p, rec, 'P', quiet, st, f) }

/// `links`: P follows none, H those that were named, L all of them.
fn walk_links(cmd: &str, p: &str, rec: bool, links: char, quiet: bool, st: &mut i32, f: &mut dyn FnMut(&str, &Stat, bool) -> bool) {
    struct W<'a> { cmd: &'a str, links: char, quiet: bool, up: Vec<(u64, u64)> }
    fn below(w: &mut W, p: &str, s: Stat, top: bool, rec: bool, st: &mut i32, f: &mut dyn FnMut(&str, &Stat, bool) -> bool) {
        if !f(p, &s, top) { *st = 1; }
        // a link may lead back to where we came from
        if !rec || !s.is_dir() || w.up.contains(&(s.dev, s.ino)) { return; }
        w.up.push((s.dev, s.ino));
        match fs::read_dir(p) {
            Ok(v) => for e in v { let q = fs::join(p, &e.name); if let Ok(s) = if w.links == 'L' { sys::stat(&q).or_else(|_| sys::lstat(&q)) } else { sys::lstat(&q) } { below(w, &q, s, false, rec, st, f); } },
            Err(e) => { if !w.quiet { crate::err(w.cmd, p, e); } *st = 1; }
        }
        w.up.pop();
    }
    let s = if rec && links == 'P' { sys::lstat(p) } else { sys::stat(p).or_else(|_| sys::lstat(p)) };
    match s { Ok(s) => below(&mut W { cmd, links, quiet, up: Vec::new() }, p, s, true, rec, st, f), Err(e) => { if !quiet { crate::err(cmd, &format!("cannot access '{}'", p), e); } *st = 1; } }
}

pub fn chmod(a: &[String]) -> i32 {
    // -x, -w+x... are modes, not options
    let mut v = a.to_vec(); let mut spec = None;
    if let Some(i) = v.iter().skip(1).position(|w| w.len() > 1 && w.starts_with('-') && w[1..].chars().all(|c| "rwxXstugo,+-=".contains(c)) && w.as_bytes()[1] != b'-') { spec = Some(v.remove(i + 1)); }
    let o = args!("chmod", "[-cfRv] mode file ...\n       chmod [-cfRv] --reference=file file ...", &v, "cfRv\x01:", &[("changes", 'c'), ("silent", 'f'), ("quiet", 'f'), ("recursive", 'R'), ("verbose", 'v'), ("reference", '\x01')]);
    let mut files = o.rest.clone();
    if let Some(r) = o.val('\x01') { match sys::stat(r) { Ok(s) => spec = Some(format!("{:05o}", s.mode & 0o7777)), Err(e) => return crate::err("chmod", r, e) } }
    if spec.is_none() && !files.is_empty() { spec = Some(files.remove(0)); }
    let Some(spec) = spec.filter(|_| !files.is_empty()) else { eprintln!("chmod: a mode and a file are needed"); return 1 };
    let mask = umask();
    if mode_of(&spec, 0, false, mask).is_none() { eprintln!("chmod: invalid mode '{}'", spec); return 1; }
    let mut st = 0;
    for p in &files {
        walk("chmod", p, o.has('R'), o.has('f'), &mut st, &mut |p, s, top| {
            // the mode of a link means nothing; a link named by hand is followed
            let s = if s.is_link() { if !top { return true; } match sys::stat(p) { Ok(s) => s, Err(e) => { if !o.has('f') { crate::err("chmod", p, e); } return false; } } } else { *s };
            let (old, new) = (s.mode & 0o7777, mode_of(&spec, s.mode, s.is_dir(), mask).unwrap_or(0));
            let r = sys::chmod(p, new);
            if r < 0 { if !o.has('f') { crate::err("chmod", &format!("cannot change '{}'", p), r); } return false; }
            if o.has('v') || (o.has('c') && old != new) { println!("mode of '{}' {} {:04o} ({})", p, if old == new { "kept as".to_string() } else { format!("changed from {:04o} to", old) }, new, &util::mode_string(new)[1..]); }
            true
        });
    }
    st
}

pub fn chown(a: &[String]) -> i32 {
    let grp = fs::basename(&a[0]) == "chgrp";
    let cmd = if grp { "chgrp" } else { "chown" };
    let o = args!(cmd, if grp { "[-cfhRv] [-H | -L | -P] group file ..." } else { "[-cfhRv] [-H | -L | -P] [--from=user:group] user[:group] file ..." }, a, "cfhRvHLP\x01:\x02:\x03", &[("changes", 'c'), ("silent", 'f'), ("quiet", 'f'), ("no-dereference", 'h'), ("dereference", '\x03'), ("recursive", 'R'), ("verbose", 'v'), ("reference", '\x01'), ("from", '\x02')]);
    let parse = |w: &str| -> Result<(u32, u32), String> {
        let (u, g) = if grp { ("", Some(w)) } else { match w.split_once(':') { Some((u, g)) => (u, Some(g)), None => (w, None) } };
        let uid = if u.is_empty() { u32::MAX } else { users::by_name(u).map(|x| x.uid).or_else(|| u.parse().ok()).ok_or(format!("no user '{}'", u))? };
        let gid = match g { None => u32::MAX, Some("") => if u.is_empty() { u32::MAX } else { users::by_uid(uid).map(|x| x.gid).ok_or(format!("user '{}' has no login group", u))? }, Some(g) => users::gid_by_name(g).or_else(|| g.parse().ok()).ok_or(format!("no group '{}'", g))? };
        Ok((uid, gid))
    };
    let mut files = o.rest.clone();
    let (uid, gid) = match o.val('\x01') { Some(r) => match sys::stat(r) { Ok(s) => (if grp { u32::MAX } else { s.uid }, s.gid), Err(e) => return crate::err(cmd, r, e) }, None => { if files.is_empty() { eprintln!("{}: no {} given", cmd, if grp { "group" } else { "owner" }); return 1; } match parse(&files.remove(0)) { Ok(x) => x, Err(m) => { eprintln!("{}: {}", cmd, m); return 1; } } } };
    let from = match o.val('\x02').map(parse) { None => (u32::MAX, u32::MAX), Some(Ok(x)) => x, Some(Err(m)) => { eprintln!("{}: {}", cmd, m); return 1; } };
    if files.is_empty() { eprintln!("{}: no file given", cmd); return 1; }
    let mut st = 0;
    for p in &files {
        walk_links(cmd, p, o.has('R'), if o.has('R') { o.last("HLP").unwrap_or('P') } else { 'P' }, o.has('f'), &mut st, &mut |p, s, top| {
            if (from.0 != u32::MAX && from.0 != s.uid) || (from.1 != u32::MAX && from.1 != s.gid) { return true; }
            // below a directory a link itself changes hands, not what it names
            let deref = o.has('\x03') || match o.last("HLP") { Some('L') => true, Some('H') => top, _ => false };
            let r = if o.has('h') || (o.has('R') && !deref) { sys::lchown(p, uid, gid) } else { sys::chown(p, uid, gid) };
            if r < 0 { if !o.has('f') { crate::err(cmd, &format!("cannot change '{}'", p), r); } return false; }
            let same = (uid == u32::MAX || uid == s.uid) && (gid == u32::MAX || gid == s.gid);
            if o.has('v') || (o.has('c') && !same) { println!("ownership of '{}' {} {}:{}", p, if same { "kept as" } else { "changed to" }, users::name_of(if uid == u32::MAX { s.uid } else { uid }), users::group_name(if gid == u32::MAX { s.gid } else { gid })); }
            true
        });
    }
    st
}

// ---------------------------------------------------------------- du, df

/// The unit of -k, -m, -B and --block-size
fn unit(o: &Args) -> Option<u64> {
    match o.last("kmBb")? { 'k' => Some(1024), 'm' => Some(1 << 20), 'b' => Some(1), _ => {
        let v = o.val('B')?; let n = v.trim_end_matches(|c: char| c.is_ascii_alphabetic()); let u = &v[n.len()..];
        let base: u64 = if u.len() == 2 && u.ends_with('B') { 1000 } else { 1024 };
        let e = match u.chars().next() { None => 0, Some('K' | 'k') => 1, Some('M') => 2, Some('G') => 3, Some('T') => 4, _ => return None };
        Some((if n.is_empty() { 1 } else { n.parse().ok()? }) * base.pow(e))
    } }
}

struct Du<'a> { o: &'a Args, out: Vec<String>, seen: BTreeSet<(u64, u64)>, max: usize, unit: u64, dev: u64, st: i32, floor: i64, bytes: bool }
impl Du<'_> {
    fn show(&self, v: u64, p: &str) {
        if self.floor > 0 && (v as i64) < self.floor || self.floor < 0 && v as i64 > -self.floor { return; }
        let s = if self.o.has('h') || self.o.has('\x01') { sizes(self.o, v) } else { v.div_ceil(self.unit).to_string() };
        print!("{}\t{}{}", s, p, if self.o.has('0') { '\0' } else { '\n' });
    }
    fn go(&mut self, p: &str, depth: usize) -> u64 {
        let follow = self.o.has('L') || (depth == 0 && (self.o.has('D') || self.o.has('H')));
        let s = match if follow { sys::stat(p) } else { sys::lstat(p) } { Ok(s) => s, Err(e) => { crate::err("du", &format!("cannot access '{}'", p), e); self.st = 1; return 0; } };
        if depth > 0 && self.o.has('x') && s.dev != self.dev { return 0; }
        if depth == 0 { self.dev = s.dev; }
        let name = p.rsplit('/').next().unwrap_or(p);
        if depth > 0 && self.out.iter().any(|x| util::glob_match(x, name) || util::glob_match(x, p)) { return 0; }
        // a file with several names is counted once
        if (s.nlink > 1 || follow) && !self.o.has('l') && !self.seen.insert((s.dev, s.ino)) { return 0; }
        let mut t = if self.bytes { if s.is_dir() && !self.o.has('b') { 0 } else { s.size } } else { s.blocks as u64 * 512 };
        let (mut own, dir) = (t, s.is_dir());
        if dir { match fs::read_dir(p) {
            Ok(v) => for e in v { let q = fs::join(p, &e.name); let n = self.go(&q, depth + 1); t += n; if !e.is_dir() { own += n; } },
            Err(e) => { crate::err("du", &format!("cannot read directory '{}'", p), e); self.st = 1; }
        } }
        if depth == 0 || (depth <= self.max && (dir || self.o.has('a'))) { self.show(if self.o.has('S') { own } else { t }, p); }
        t
    }
}

pub fn du(a: &[String]) -> i32 {
    let o = args!("du", "[-0abcDhHklLmsSx] [-B size] [-d depth] [-t size] [--si] [--apparent-size] [--exclude=pattern] [file ...]", a, "0abcDhHklLmsSxB:d:t:X:\x01\x02\x03:", &[("null", '0'), ("all", 'a'), ("bytes", 'b'), ("total", 'c'), ("dereference-args", 'D'), ("human-readable", 'h'), ("si", '\x01'), ("count-links", 'l'), ("dereference", 'L'), ("summarize", 's'), ("separate-dirs", 'S'), ("one-file-system", 'x'), ("block-size", 'B'), ("max-depth", 'd'), ("threshold", 't'), ("apparent-size", '\x02'), ("exclude", '\x03'), ("exclude-from", 'X')]);
    let mut out = Vec::new();
    for f in o.all('X') { match fs::read_to_string(f) { Ok(t) => out.extend(t.lines().filter(|l| !l.is_empty()).map(String::from)), Err(e) => return crate::err("du", f, e) } }
    out.extend(o.all('\x03').map(String::from));
    let max = if o.has('s') { 0 } else { match o.val('d') { Some(d) => match d.parse() { Ok(n) => n, Err(_) => { eprintln!("du: invalid depth '{}'", d); return 1; } }, None => usize::MAX } };
    let floor = o.val('t').and_then(|t| { let n = t.trim_end_matches(|c: char| c.is_ascii_alphabetic()); Some(n.parse::<i64>().ok()? * match &t[n.len()..] { "K" | "k" => 1 << 10, "M" => 1 << 20, "G" => 1 << 30, _ => 1 }) }).unwrap_or(0);
    let mut d = Du { o: &o, out, seen: BTreeSet::new(), max, unit: unit(&o).unwrap_or(1024), dev: 0, st: 0, floor, bytes: o.has('b') || o.has('\x02') };
    let here = [String::from(".")];
    let mut t = 0;
    for p in if o.rest.is_empty() { &here[..] } else { &o.rest } { t += d.go(p, 0); }
    if o.has('c') { d.show(t, "total"); }
    d.st
}

pub fn df(a: &[String]) -> i32 {
    let o = args!("df", "[-ahHiklmPT] [-B size] [-t type] [-x type] [--total] [file ...]", a, "ahHiklmPTB:t:x:\x01\x02\x03:", &[("all", 'a'), ("human-readable", 'h'), ("si", '\x01'), ("inodes", 'i'), ("local", 'l'), ("portability", 'P'), ("print-type", 'T'), ("block-size", 'B'), ("type", 't'), ("exclude-type", 'x'), ("total", '\x02'), ("output?", '\x03'), ("sync", 'k'), ("no-sync", 'k')]);
    let si = o.has('H') || o.has('\x01');
    let hum = |v: u64| -> String { let b: u64 = if si { 1000 } else { 1024 }; let (mut x, mut i) = (v as f64, 0); while x >= b as f64 && i < 6 { x /= b as f64; i += 1; } if i == 0 { return v.to_string(); } let r = libm_ceil(x * 10.0) / 10.0; if r < 10.0 { format!("{:.1}{}", r, ["", "K", "M", "G", "T", "P", "E"][i]) } else { format!("{:.0}{}", libm_ceil(x), ["", "K", "M", "G", "T", "P", "E"][i]) } };
    let u = unit(&o).unwrap_or(1024);
    let size = |v: u64| if o.has('h') || si { hum(v) } else { v.div_ceil(u).to_string() };
    let m = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let mounts: Vec<Vec<String>> = m.lines().map(|l| l.split_whitespace().map(|w| w.replace("\\040", " ")).collect()).filter(|v: &Vec<String>| v.len() > 2).collect();
    let mut want: Vec<&Vec<String>> = Vec::new(); let mut st = 0;
    if o.rest.is_empty() {
        for x in &mounts {
            // what is mounted over cannot be reached
            want.retain(|w| w[1] != x[1]);
            want.push(x);
        }
    } else {
        for p in &o.rest {
            let abs = match crate::misc::resolve_as(p, 1) { Ok(a) if fs::exists(&a) => a, Ok(_) => { st = crate::err("df", p, -2); continue } Err(e) => { st = crate::err("df", p, e); continue } };
            let hit = mounts.iter().rev().find(|x| x[0] == abs && abs.starts_with("/dev/")).or_else(|| mounts.iter().filter(|x| x[1] == "/" || abs == x[1] || abs.starts_with(&format!("{}/", x[1]))).max_by_key(|x| x[1].len()));
            match hit { Some(h) => want.push(h), None => { eprintln!("df: {}: no file system holds it", p); st = 1; } }
        }
    }
    let ino = o.has('i');
    let (c1, c2) = if ino { ("Inodes".to_string(), "IFree") } else if o.has('h') || si { ("Size".to_string(), "Avail") } else if u == 1024 { (if o.has('P') { "1024-blocks" } else { "1K-blocks" }.to_string(), "Available") } else { (format!("{}-blocks", hum(u)), "Available") };
    let mut rows = vec![vec!["Filesystem".to_string(), "Type".into(), c1, if ino { "IUsed" } else { "Used" }.into(), c2.into(), if ino { "IUse%" } else if o.has('P') { "Capacity" } else { "Use%" }.into(), "Mounted on".into()]];
    let f = |v: u64| if ino && !o.has('h') { v.to_string() } else { size(v) };
    let mut sum = [0u64; 3]; let mut seen = BTreeSet::new();
    let pct = |used: u64, av: u64| if used + av == 0 { "-".to_string() } else { format!("{}%", (used * 100).div_ceil(used + av)) };
    for x in want {
        if o.has('t') && !o.all('t').any(|t| t == x[2]) || o.all('x').any(|t| t == x[2]) { continue; }
        let mut b = [0u64; 16]; let c = sys::cstr(&x[1]);
        let r = sc(137, c.as_ptr() as u64, b.as_mut_ptr() as u64, 0);
        if r < 0 { if !o.rest.is_empty() { st = crate::err("df", &x[1], r); } continue; }
        let bs = if b[9] > 0 { b[9] } else { b[1] };
        let (t, free, av) = if ino { (b[5], b[6], b[6]) } else { (b[2] * bs, b[3] * bs, b[4] * bs) };
        if o.rest.is_empty() && !o.has('a') && (b[2] == 0 || (x[0].starts_with("/dev/") && !seen.insert(x[0].clone()))) { continue; }
        let used = t.saturating_sub(free); sum[0] += t; sum[1] += used; sum[2] += av;
        rows.push(vec![x[0].clone(), x[2].clone(), f(t), f(used), f(av), pct(used, av), x[1].clone()]);
    }
    if o.has('\x02') { rows.push(vec!["total".into(), "-".into(), f(sum[0]), f(sum[1]), f(sum[2]), pct(sum[1], sum[2]), "-".into()]); }
    let mut cols: Vec<usize> = (0..7).filter(|c| *c != 1 || o.has('T')).collect();
    if let Some(l) = o.val('\x03') { cols = if l.is_empty() { (0..7).collect() } else { l.split(',').filter_map(|n| ["source", "fstype", "size", "used", "avail", "pcent", "target"].iter().position(|x| *x == n)).collect() }; }
    let w: Vec<usize> = (0..7).map(|c| rows.iter().map(|r| r[c].len()).max().unwrap_or(0)).collect();
    if rows.len() > 1 { for r in &rows { let l: Vec<String> = cols.iter().map(|c| if (2..6).contains(c) { format!("{:>w$}", r[*c], w = w[*c]) } else { format!("{:<w$}", r[*c], w = w[*c]) }).collect(); println!("{}", l.join(" ").trim_end()); } }
    else if st == 0 { eprintln!("df: no file systems to show"); st = 1; }
    st
}

// ---------------------------------------------------------------- date

pub fn date(a: &[String]) -> i32 {
    let o = args!("date", "[-uR] [-I[unit]] [-d date | -f file | -r file] [+format]\n       date -s date", &a.iter().map(|w| if w.starts_with("-I") && w.len() > 2 { format!("--iso-8601={}", &w[2..]) } else { w.clone() }).collect::<Vec<_>>(), "ud:f:r:s:RI\x01:", &[("utc", 'u'), ("universal", 'u'), ("date", 'd'), ("file", 'f'), ("reference", 'r'), ("set", 's'), ("rfc-email", 'R'), ("rfc-2822", 'R'), ("iso-8601?", 'I'), ("rfc-3339", '\x01')]);
    let utc = o.has('u') || env::var("TZ").is_some_and(|t| t == "UTC0" || t == "UTC");
    let n = sys::clock_realtime(); let now = (n.0 as i64, n.1 as u32);
    let mut fmt = "%a %b %e %H:%M:%S %Z %Y".to_string();
    if o.has('R') { fmt = "%a, %d %b %Y %H:%M:%S %z".into(); }
    let iso = |u: &str, sep: &str| match u { "hours" => format!("%Y-%m-%d{}%H%:z", sep), "minutes" => format!("%Y-%m-%d{}%H:%M%:z", sep), "seconds" => format!("%Y-%m-%d{}%H:%M:%S%:z", sep), "ns" => format!("%Y-%m-%d{}%H:%M:%S.%N%:z", sep), _ => "%Y-%m-%d".into() };
    if let Some(u) = o.val('I') { fmt = iso(u, "T"); }
    if let Some(u) = o.val('\x01') { fmt = iso(u, " "); }
    let mut set = o.val('s').map(|s| s.to_string());
    for r in &o.rest { if let Some(f) = r.strip_prefix('+') { fmt = f.to_string(); } else if r.len() >= 8 && r.bytes().all(|b| b.is_ascii_digit() || b == b'.') {
        // MMDDhhmm[[CC]YY][.ss]
        let (d, s) = r.split_once('.').unwrap_or((r, "00")); set = if d.len() < 8 { None } else { touch_time(&format!("{}{}.{}", &d[8..], &d[..8], s), utc) }.map(|t| format!("@{}", t)); if set.is_none() { eprintln!("date: '{}' is not a time", r); return 1; }
    } else { eprintln!("date: '{}' is not a format (+...) nor a time", r); return 1; } }
    if let Some(s) = set {
        let Some((t, ns)) = time::parse_when(&s, now, utc) else { eprintln!("date: '{}' is not a date", s); return 1 };
        let r = sys::settimeofday(t, ns as i64 / 1000);
        println!("{}", time::strftime(&fmt, t, ns, utc));
        return if r < 0 { crate::err("date", "cannot set the clock", r) } else { 0 };
    }
    if let Some(f) = o.val('r') { match sys::stat(f) { Ok(s) => { println!("{}", time::strftime(&fmt, s.mtime as i64, s.mtime_ns as u32, utc)); return 0; } Err(e) => return crate::err("date", f, e) } }
    let whens: Vec<String> = match o.val('f') { Some("-") => String::from_utf8_lossy(&tnu::io::Reader::new(0).read_all()).lines().map(String::from).collect(), Some(f) => match fs::read_to_string(f) { Ok(t) => t.lines().map(String::from).collect(), Err(e) => return crate::err("date", f, e) }, None => vec![o.val('d').unwrap_or("now").to_string()] };
    let mut st = 0;
    for w in whens { match time::parse_when(&w, now, utc) { Some((t, ns)) => println!("{}", time::strftime(&fmt, t, ns, utc)), None => { eprintln!("date: '{}' is not a date", w); st = 1; } } }
    st
}

// ---------------------------------------------------------------- base64

pub fn base64(a: &[String]) -> i32 {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let o = args!("base64", "[-di] [-w columns] [file]", a, "dDiw:", &[("decode", 'd'), ("ignore-garbage", 'i'), ("wrap", 'w')]);
    let wrap: usize = match o.val('w').unwrap_or("76").parse() { Ok(n) => n, Err(_) => { eprintln!("base64: invalid width"); return 1; } };
    let mut st = 0;
    crate::for_inputs("base64", &o.rest, |_, d| {
        let mut out = Vec::new();
        if o.has('d') || o.has('D') {
            let (mut acc, mut n, mut end) = (0u32, 0, 0);
            for &c in d.iter().filter(|c| !matches!(c, b'\n' | b'\r')) {
                if c == b'=' { end += 1; continue; }
                match T.iter().position(|&t| t == c) { Some(v) if end == 0 => { acc = acc << 6 | v as u32; n += 1; if n == 4 { out.extend_from_slice(&acc.to_be_bytes()[1..]); acc = 0; n = 0; } } _ if o.has('i') => {} _ => { st = 1; break; } }
            }
            match n { 2 => out.push((acc >> 4) as u8), 3 => out.extend_from_slice(&[(acc >> 10) as u8, (acc >> 2) as u8]), 1 => st = 1, _ => {} }
        } else {
            let mut col = 0;
            for ch in d.chunks(3) {
                let v = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
                for k in 0..4 { out.push(if k <= ch.len() { T[(v >> (18 - 6 * k) & 63) as usize] } else { b'=' }); col += 1; if col == wrap { out.push(b'\n'); col = 0; } }
            }
            if col > 0 && wrap > 0 { out.push(b'\n'); }
        }
        tnu::io::flush(); tnu::io::write_all(1, &out);
        if st != 0 { eprintln!("base64: invalid input"); }
    }).max(st)
}
