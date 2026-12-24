//! Paths, checksums, running commands.
use super::{err, for_inputs, opts};
use tnu::prelude::*;
use tnu::sys::{self, Sig};
use tnu::{env, fs, process};

/// The path without symbolic links, . and ..; the last name need not exist.
pub fn resolve(p: &str) -> Result<String, i64> { resolve_as(p, 1) }
/// `missing`: names that may be missing: 0 none, 1 the last, 2 any.
pub fn resolve_as(p: &str, missing: u8) -> Result<String, i64> {
    if p.is_empty() { return Err(-2); }
    let mut todo: Vec<String> = p.split('/').rev().map(String::from).collect();
    let mut done: Vec<String> = if p.starts_with('/') { Vec::new() } else { sys::getcwd().split('/').filter(|s| !s.is_empty()).map(String::from).collect() };
    let mut links = 0;
    while let Some(n) = todo.pop() {
        match n.as_str() { "" | "." => continue, ".." => { done.pop(); continue; } _ => {} }
        let full = format!("/{}{}{}", done.join("/"), if done.is_empty() { "" } else { "/" }, n);
        match sys::lstat(&full) {
            Ok(s) if s.is_link() => {
                links += 1;
                if links > 40 { return Err(-40); }
                let t = sys::readlink(&full)?;
                if t.starts_with('/') { done.clear(); }
                todo.extend(t.split('/').rev().map(String::from));
            }
            Ok(s) => { if !s.is_dir() && todo.iter().any(|x| !x.is_empty()) { return Err(-20); } done.push(n); }
            Err(e) => { if missing == 2 || (missing == 1 && todo.iter().all(|x| x.is_empty())) { done.push(n); } else { return Err(e); } }
        }
    }
    Ok(format!("/{}", done.join("/")))
}

pub fn realpath(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.rest.is_empty() { eprintln!("realpath: path expected"); return 1; }
    let how = if o.has('e') { 0 } else if o.has('m') { 2 } else { 1 };
    let mut st = 0;
    for p in &o.rest { match resolve_as(p, how) { Ok(r) => print!("{}{}", r, if o.has('z') { '\0' } else { '\n' }), Err(e) => { if !o.has('q') { err("realpath", p, e); } st = 1; } } }
    st
}
pub fn readlink(a: &[String]) -> i32 {
    let o = opts(a, "");
    let how = if o.has('f') { Some(1) } else if o.has('e') { Some(0) } else if o.has('m') { Some(2) } else { None };
    let mut st = 0;
    for p in &o.rest { match match how { Some(h) => resolve_as(p, h), None => sys::readlink(p) } { Ok(r) => print!("{}{}", r, if o.has('n') && o.rest.len() == 1 { "" } else if o.has('z') { "\0" } else { "\n" }), Err(e) => { if o.has('v') { err("readlink", p, e); } st = 1; } } }
    st
}

pub fn mktemp(a: &[String]) -> i32 {
    let o = opts(a, "p");
    let mut dir = o.val('p').map(String::from);
    for l in &o.long { if l == "tmpdir" { dir.get_or_insert(String::new()); } if let Some(d) = l.strip_prefix("tmpdir=") { dir = Some(d.to_string()); } }
    let suffix = o.long.iter().find_map(|l| l.strip_prefix("suffix=")).unwrap_or("").to_string();
    let tmp = env::var("TMPDIR").filter(|t| !t.is_empty()).unwrap_or(String::from("/tmp"));
    let t = match o.rest.first() { None => fs::join(dir.as_deref().filter(|d| !d.is_empty()).unwrap_or(&tmp), "tmp.XXXXXXXXXX"), Some(t) if dir.is_some() || o.has('t') => fs::join(dir.as_deref().filter(|d| !d.is_empty()).unwrap_or(&tmp), t), Some(t) => t.clone() } + &suffix;
    let Some(end) = t.rfind('X').map(|e| e + 1) else { eprintln!("mktemp: {}: at least XXX is needed", t); return 1 };
    let start = t[..end].rfind(|c| c != 'X').map_or(0, |p| p + t[p..].chars().next().unwrap().len_utf8());
    if end - start < 3 { eprintln!("mktemp: {}: at least XXX is needed", t); return 1; }
    let mut r = -17;
    for _ in 0..100 {
        let mut b = vec![0u8; end - start];
        match fs::File::open("/dev/urandom") { Ok(f) if sys::read(f.fd, &mut b) == b.len() as i64 => {} _ => { eprintln!("mktemp: no random numbers"); return 1; } }
        const C: &[u8] = b"abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";
        let p = format!("{}{}{}", &t[..start], b.iter().map(|x| C[*x as usize % C.len()] as char).collect::<String>(), &t[end..]);
        r = if o.has('u') { if sys::lstat(&p).is_ok() { -17 } else { 0 } } else if o.has('d') { sys::mkdir(&p, 0o700) } else { sys::open(&p, sys::O_CREAT | sys::O_RDWR | sys::O_EXCL, 0o600) };
        if r >= 0 { println!("{}", p); return 0; }
        if r != -17 { break; }
    }
    if o.has('q') { 1 } else { err("mktemp", &t, r) }
}

// ---------------------------------------------------------------- checksums

pub fn cksum(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut t = [0u32; 256];
    for (i, e) in t.iter_mut().enumerate() { let mut c = (i as u32) << 24; for _ in 0..8 { c = if c >> 31 != 0 { (c << 1) ^ 0x04C11DB7 } else { c << 1 }; } *e = c; }
    for_inputs("cksum", &o.rest, |n, d| {
        let mut c = 0u32;
        let mut add = |b: u8| c = (c << 8) ^ t[((c >> 24) as u8 ^ b) as usize];
        for b in &d { add(*b); }
        let mut l = d.len();
        while l > 0 { add(l as u8); l >>= 8; }
        println!("{} {}{}", !c, d.len(), if n == "-" && o.rest.is_empty() { String::new() } else { format!(" {}", n) });
    })
}

fn md5(d: &[u8]) -> Vec<u8> {
    const S: [[u32; 4]; 4] = [[7, 12, 17, 22], [5, 9, 14, 20], [4, 11, 16, 23], [6, 10, 15, 21]];
    let k: Vec<u32> = (0..64).map(|i| (libm::fabs(libm::sin(i as f64 + 1.0)) * 4294967296.0) as u32).collect();
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476];
    blocks(d, false, |m| {
        let w: Vec<u32> = m.chunks(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        let [mut a, mut b, mut c, mut e] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 { 0 => ((b & c) | (!b & e), i), 1 => ((e & b) | (!e & c), (5 * i + 1) % 16), 2 => (b ^ c ^ e, (3 * i + 5) % 16), _ => (c ^ (b | !e), 7 * i % 16) };
            let r = b.wrapping_add(a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(w[g]).rotate_left(S[i / 16][i % 4]));
            (a, e, c, b) = (e, c, b, r);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, e]) { *h = h.wrapping_add(v); }
    });
    h.iter().flat_map(|x| x.to_le_bytes()).collect()
}
fn sha1(d: &[u8]) -> Vec<u8> {
    let mut h = [0x67452301u32, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0];
    blocks(d, true, |m| {
        let mut w: Vec<u32> = m.chunks(4).map(|c| u32::from_be_bytes(c.try_into().unwrap())).collect();
        for i in 16..80 { w.push((w[i - 3] ^ w[i - 8] ^ w[i - 14] ^ w[i - 16]).rotate_left(1)); }
        let [mut a, mut b, mut c, mut e, mut g] = h;
        for i in 0..80 {
            let (f, k) = match i / 20 { 0 => ((b & c) | (!b & e), 0x5a827999), 1 => (b ^ c ^ e, 0x6ed9eba1), 2 => ((b & c) | (b & e) | (c & e), 0x8f1bbcdcu32), _ => (b ^ c ^ e, 0xca62c1d6) };
            let t = a.rotate_left(5).wrapping_add(f).wrapping_add(g).wrapping_add(k).wrapping_add(w[i]);
            (g, e, c, b, a) = (e, c, b.rotate_left(30), a, t);
        }
        for (h, v) in h.iter_mut().zip([a, b, c, e, g]) { *h = h.wrapping_add(v); }
    });
    h.iter().flat_map(|x| x.to_be_bytes()).collect()
}
fn blocks(d: &[u8], big: bool, mut f: impl FnMut(&[u8])) {
    let full = d.len() / 64 * 64;
    for m in d[..full].chunks(64) { f(m); }
    let mut t = d[full..].to_vec();
    t.push(0x80);
    while t.len() % 64 != 56 { t.push(0); }
    let n = d.len() as u64 * 8;
    t.extend(if big { n.to_be_bytes() } else { n.to_le_bytes() });
    for m in t.chunks(64) { f(m); }
}
/// md5sum, sha1sum, sha256sum, sha512sum, b2sum's place is empty.
pub fn sums(a: &[String]) -> i32 {
    let name = fs::basename(&a[0]).to_string();
    let hash = |d: &[u8]| -> String {
        use sha2::Digest;
        let v: Vec<u8> = match name.as_str() { "md5sum" => md5(d), "sha1sum" => sha1(d), "sha512sum" => sha2::Sha512::digest(d).to_vec(), _ => tnu::sha256::digest(d).to_vec() };
        v.iter().map(|b| format!("{:02x}", b)).collect()
    };
    let o = opts(a, "");
    if !(o.has('c') || o.lng("check")) { return for_inputs(&name, &o.rest, |n, d| println!("{}  {}", hash(&d), n)); }
    let quiet = o.lng("quiet") || o.lng("status");
    let (mut bad, mut seen) = (0, 0);
    let st = for_inputs(&name, &o.rest, |_, d| for l in String::from_utf8_lossy(&d).lines() {
        let Some((h, f)) = l.split_once(' ') else { continue };
        let f = f.strip_prefix(' ').or(f.strip_prefix('*')).unwrap_or(f);
        seen += 1;
        let r = match fs::read(f) { Ok(d) => if hash(&d).eq_ignore_ascii_case(h) { "OK" } else { "FAILED" }, Err(_) => "FAILED open or read" };
        if r != "OK" { bad += 1; }
        if !(quiet && r == "OK") && !o.lng("status") { println!("{}: {}", f, r); }
    });
    if seen == 0 { eprintln!("{}: no checksum lines found", name); return 1; }
    if bad > 0 { if !o.lng("status") { eprintln!("{}: {} of {} did not match", name, bad, seen); } return 1; }
    st
}

pub fn od(a: &[String]) -> i32 {
    let o = opts(a, "AtNjw");
    let n = |c| o.val(c).and_then(|v| match v.strip_prefix("0x") { Some(h) => usize::from_str_radix(h, 16).ok(), None => v.parse().ok() });
    let mut kinds: Vec<String> = o.vals.iter().filter(|v| v.0 == 't').map(|v| v.1.clone()).collect();
    for (f, t) in [('c', "c"), ('b', "o1"), ('x', "x2"), ('d', "u2"), ('o', "o2")] { if o.has(f) { kinds.push(t.to_string()); } }
    if kinds.is_empty() { kinds.push(String::from("o2")); }
    let w = n('w').unwrap_or(16).max(1);
    let mut all = Vec::new();
    let st = for_inputs("od", &o.rest, |_, d| all.extend(d));
    let skip = n('j').unwrap_or(0).min(all.len());
    let end = n('N').map_or(all.len(), |n| (skip + n).min(all.len()));
    let addr = |p: usize| match o.val('A').unwrap_or("o") { "n" => String::new(), "x" => format!("{:06x}", p), "d" => format!("{:07}", p), _ => format!("{:07o}", p) };
    let mut last: Option<&[u8]> = None;
    let mut star = false;
    for (i, c) in all[skip..end].chunks(w).enumerate() {
        if last == Some(c) && c.len() == w && !o.has('v') { if !star { println!("*"); star = true; } continue; }
        star = false;
        last = Some(c);
        for (k, t) in kinds.iter().enumerate() {
            let mut s = if k == 0 { addr(skip + i * w) } else { " ".repeat(addr(0).len()) };
            let kind = t.chars().next().unwrap_or('o');
            let size = match &t[1..].trim_end_matches('z') { &"" | &"I" => if kind == 'c' || kind == 'a' { 1 } else { 4 }, &"C" => 1, &"S" => 2, &"L" => 8, n => n.parse().unwrap_or(1) }.clamp(1, 8);
            for x in c.chunks(size) {
                let mut v = 0u64;
                for (j, b) in x.iter().enumerate() { v |= (*b as u64) << (8 * j); }
                s.push_str(&match kind {
                    'c' | 'a' => format!(" {:>3}", match v as u8 { 0 => String::from("\\0"), 7 => String::from("\\a"), 8 => String::from("\\b"), 9 => String::from("\\t"), 10 => String::from("\\n"), 11 => String::from("\\v"), 12 => String::from("\\f"), 13 => String::from("\\r"), b @ 32..=126 => char::from(b).to_string(), b => format!("{:03o}", b) }),
                    'x' => format!(" {:0w$x}", v, w = size * 2),
                    'u' => format!(" {:w$}", v, w = [0, 3, 5, 8, 10, 13, 15, 18, 20][size]),
                    'd' => { let sh = 64 - 8 * size as u32; format!(" {:w$}", ((v << sh) as i64) >> sh, w = [0, 4, 6, 8, 11, 13, 15, 18, 20][size]) }
                    _ => format!(" {:0w$o}", v, w = [0, 3, 6, 8, 11, 14, 16, 19, 22][size]),
                });
            }
            println!("{}", s);
        }
    }
    if o.val('A') != Some("n") { println!("{}", addr(end)); }
    st
}

// --------------------------------------------------------- running commands

fn exec(name: &str, v: &[String], env: &[String]) -> i32 {
    let Some(p) = process::find_in_path(&v[0]) else { eprintln!("{}: {}: command not found", name, v[0]); return 127 };
    tnu::io::flush();
    let r = sys::execve(&p, &process::args_of(v), env);
    err(name, &v[0], r);
    126
}
fn seconds(s: &str) -> Option<f64> { let (d, m) = match s.chars().last()? { 's' => (&s[..s.len() - 1], 1.0), 'm' => (&s[..s.len() - 1], 60.0), 'h' => (&s[..s.len() - 1], 3600.0), 'd' => (&s[..s.len() - 1], 86400.0), _ => (s, 1.0) }; d.parse::<f64>().ok().filter(|v| *v >= 0.0).map(|v| v * m) }

pub fn sleep(a: &[String]) -> i32 {
    let mut t = 0.0;
    if a.len() < 2 { eprintln!("sleep: time expected"); return 1; }
    for s in &a[1..] { match seconds(s) { Some(v) => t += v, None if s == "infinity" => t = 1e12, None => { eprintln!("sleep: {}: not a time", s); return 1; } } }
    sys::sleep_ms((t * 1000.0) as u64);
    0
}

pub fn timeout(a: &[String]) -> i32 {
    let (mut sig, mut kill, mut keep, mut fg, mut i) = (15, None, false, false, 1);
    while i < a.len() && a[i].starts_with('-') {
        let w = a[i].clone();
        i += 1;
        let mut val = |k: &str, l: &str| -> Option<String> { if let Some(v) = w.strip_prefix(l).and_then(|v| v.strip_prefix('=')) { return Some(v.to_string()); } let v = w.strip_prefix(k)?; if w.starts_with("--") { return None; } if v.is_empty() { i += 1; a.get(i - 1).cloned() } else { Some(v.to_string()) } };
        if let Some(v) = val("-s", "--signal") { match tnu::posix::signal_number(&v) { Some(s) => sig = s, None => { eprintln!("timeout: {}: no such signal", v); return 125; } } }
        else if let Some(v) = val("-k", "--kill-after") { kill = seconds(&v); }
        else { match w.as_str() { "--preserve-status" => keep = true, "--foreground" => fg = true, "-v" | "--verbose" => {} "--" => break, _ => { eprintln!("timeout: {}: no such option", w); return 125; } } }
    }
    let Some(t) = a.get(i).and_then(|s| seconds(s)) else { eprintln!("usage: timeout [-s SIGNAL] [-k TIME] TIME COMMAND [ARG...]"); return 125 };
    if i + 1 >= a.len() { eprintln!("timeout: command expected"); return 125; }
    let v = &a[i + 1..];
    if !fg { sys::setpgid(0, 0); }
    for s in [1, 2, 3, 15] { sys::signal(s, Sig::Catch); }
    let pid = sys::fork();
    if pid < 0 { return 125; }
    if pid == 0 { for s in [1, 2, 3, 15] { sys::signal(s, Sig::Default); } sys::exit(exec("timeout", v, &env::vars())); }
    let pid = pid as i32;
    let start = sys::clock_monotonic_ms();
    let mut end = if t > 0.0 { start + (t * 1000.0) as u64 } else { u64::MAX };
    let (mut late, mut st, mut nap) = (false, 0, 1);
    loop {
        let r = sys::wait4(pid, &mut st, process::WNOHANG);
        if r == pid as i64 || (r < 0 && r != -4) { break; }
        let c = sys::CAUGHT.swap(0, core::sync::atomic::Ordering::SeqCst);
        if c != 0 { sys::kill(pid, c.trailing_zeros() as i32); }
        if sys::clock_monotonic_ms() >= end {
            let s = if late { 9 } else { sig };
            sys::kill(pid, s);
            if !fg { sys::signal(s, Sig::Ignore); if s != 9 { sys::kill(0, s); } }
            if s != 9 { sys::kill(pid, 18); }
            late = true;
            end = match kill.take() { Some(k) => sys::clock_monotonic_ms() + (k * 1000.0) as u64, None => u64::MAX };
        }
        sys::sleep_ms(nap);
        nap = (nap * 2).min(50);
    }
    let c = process::exit_code(st);
    if late && !keep { if st & 0x7f == 9 { 137 } else { 124 } } else { c }
}

pub fn nohup(a: &[String]) -> i32 {
    if a.len() < 2 { eprintln!("usage: nohup COMMAND [ARG...]"); return 125; }
    sys::signal(1, Sig::Ignore);
    if tnu::io::is_tty(0) { let n = sys::open("/dev/null", sys::O_WRONLY, 0); if n >= 0 { sys::dup2(n as i32, 0); } }
    if tnu::io::is_tty(1) {
        let mut f = String::from("nohup.out");
        let mut fd = sys::open(&f, sys::O_WRONLY | sys::O_CREAT | sys::O_APPEND, 0o600);
        if fd < 0 { f = fs::join(&env::var("HOME").unwrap_or_default(), "nohup.out"); fd = sys::open(&f, sys::O_WRONLY | sys::O_CREAT | sys::O_APPEND, 0o600); }
        if fd < 0 { return err("nohup", &f, fd).max(125); }
        eprintln!("nohup: output goes to {}", f);
        sys::dup2(fd as i32, 1);
    }
    if tnu::io::is_tty(2) { sys::dup2(1, 2); }
    exec("nohup", &a[1..], &env::vars())
}

pub fn nice(a: &[String]) -> i32 {
    let (mut n, mut i) = (10, 1);
    let prio = |set: Option<i32>| unsafe { match set { Some(v) => sys::syscall3(141, 0, 0, v as i64 as u64), None => sys::syscall3(140, 0, 0, 0) } };
    if a.len() == 1 { let r = prio(None); println!("{}", if r > 0 { 20 - r } else { 0 }); return 0; }
    if a[1] == "-n" { n = a.get(2).and_then(|v| v.parse().ok()).unwrap_or(10); i = 3; } else if let Some(v) = a[1].strip_prefix("--adjustment=").or(a[1].strip_prefix("-n")).or(a[1].strip_prefix('-')) { n = v.parse().unwrap_or(10); i = 2; }
    if i >= a.len() { eprintln!("nice: command expected"); return 125; }
    let cur = prio(None);
    let r = prio(Some((if cur > 0 { 20 - cur as i32 } else { 0 } + n).clamp(-20, 19)));
    if r < 0 { err("nice", "priority", r); }
    exec("nice", &a[i..], &env::vars())
}

pub fn envcmd(a: &[String]) -> i32 {
    let (mut vars, mut i, mut zero) = (env::vars(), 1, false);
    let drop = |v: &mut Vec<String>, k: &str| v.retain(|e| e.split('=').next() != Some(k));
    while i < a.len() {
        match a[i].as_str() {
            "-i" | "-" | "--ignore-environment" => vars.clear(), "-0" | "--null" => zero = true,
            "-u" => { i += 1; if let Some(k) = a.get(i) { drop(&mut vars, k); } }
            "-C" => { i += 1; if let Some(d) = a.get(i) { let r = sys::chdir(d); if r < 0 { err("env", d, r); return 125; } } }
            "-S" => { let mut v = a[..i].to_vec(); v.extend(a.get(i + 1).map(|s| s.split_ascii_whitespace().map(String::from).collect::<Vec<_>>()).unwrap_or_default()); v.extend_from_slice(&a[(i + 2).min(a.len())..]); return envcmd(&v); }
            s if s.starts_with("-S") => { let mut v = a[..i].to_vec(); v.extend(s[2..].split_ascii_whitespace().map(String::from)); v.extend_from_slice(&a[i + 1..]); return envcmd(&v); }
            "--" => { i += 1; break; }
            s if s.starts_with("--unset=") => drop(&mut vars, &s[8..]),
            s if s.starts_with("-u") => drop(&mut vars, &s[2..]),
            s if s.starts_with('-') => { eprintln!("env: {}: no such option", s); return 125; }
            _ => break,
        }
        i += 1;
    }
    while i < a.len() && a[i].contains('=') { drop(&mut vars, a[i].split('=').next().unwrap()); if let Some(p) = a[i].strip_prefix("PATH=") { env::set_var("PATH", p); } vars.push(a[i].clone()); i += 1; }
    if i >= a.len() { for v in vars { print!("{}{}", v, if zero { '\0' } else { '\n' }); } return 0; }
    exec("env", &a[i..], &vars)
}

pub fn install(a: &[String]) -> i32 {
    let o = opts(a, "mogt");
    let mode = match u32::from_str_radix(o.val('m').unwrap_or("755"), 8) { Ok(m) => m, Err(_) => { eprintln!("install: {}: not an octal mode", o.val('m').unwrap()); return 1; } };
    let id = |v: Option<&str>, f: fn(&str) -> Option<u32>| v.map(|v| v.parse().ok().or_else(|| f(v)));
    let (u, g) = (id(o.val('o'), |n| tnu::users::by_name(n).map(|u| u.uid)), id(o.val('g'), tnu::users::gid_by_name));
    if u == Some(None) || g == Some(None) { eprintln!("install: no such user or group"); return 1; }
    let own = |p: &str| { sys::chmod(p, mode); if u.is_some() || g.is_some() { sys::chown(p, u.flatten().unwrap_or(u32::MAX), g.flatten().unwrap_or(u32::MAX)); } };
    let mut st = 0;
    if o.has('d') { for d in &o.rest { match fs::mkdir_p(d, 0o755) { Ok(()) => own(d), Err(e) => st = err("install", d, e) } } return st; }
    let mut src = o.rest.clone();
    let to = match o.val('t') { Some(t) => t.to_string(), None => { if src.len() < 2 { eprintln!("install: source and destination expected"); return 1; } src.pop().unwrap() } };
    if o.has('D') { let _ = fs::mkdir_p(&if o.val('t').is_some() { to.clone() } else { fs::dirname(&to) }, 0o755); }
    let dir = fs::is_dir(&to);
    if src.len() > 1 && !dir { eprintln!("install: {}: not a directory", to); return 1; }
    for s in &src {
        let t = if dir { fs::join(&to, fs::basename(s)) } else { to.clone() };
        // a new file, moved into place: a running program keeps the old one
        let tmp = format!("{}.{}", t, sys::getpid());
        if let Err(e) = fs::copy_file(s, &tmp) { sys::unlink(&tmp); st = err("install", s, e); continue; }
        own(&tmp);
        let r = sys::rename(&tmp, &t);
        if r < 0 { sys::unlink(&tmp); st = err("install", &t, r); } else if o.has('v') { println!("{} -> {}", s, t); }
    }
    st
}

pub fn truncate(a: &[String]) -> i32 {
    let o = opts(a, "sr");
    let size = |s: &str| -> Option<i64> { let (d, m) = match s.chars().last()? { 'K' | 'k' => (&s[..s.len() - 1], 1024), 'M' => (&s[..s.len() - 1], 1 << 20), 'G' => (&s[..s.len() - 1], 1 << 30), 'T' => (&s[..s.len() - 1], 1 << 40), _ => (s, 1) }; d.parse::<i64>().ok()?.checked_mul(m) };
    let (rel, n) = match (o.val('s'), o.val('r')) { (Some(s), _) => { let r = s.chars().next().filter(|c| "+-".contains(*c)); match size(s.trim_start_matches('+')) { Some(n) => (r.is_some(), n), None => { eprintln!("truncate: {}: not a size", s); return 1; } } } (_, Some(f)) => match sys::stat(f) { Ok(s) => (false, s.size as i64), Err(e) => return err("truncate", f, e) }, _ => { eprintln!("usage: truncate -s SIZE FILE..."); return 1; } };
    let mut st = 0;
    for f in &o.rest {
        let fd = sys::open(f, sys::O_WRONLY | if o.has('c') { 0 } else { sys::O_CREAT }, 0o666);
        if fd < 0 { if !(o.has('c') && fd == -2) { st = err("truncate", f, fd); } continue; }
        let old = sys::fstat(fd as i32).map_or(0, |s| s.size as i64);
        let r = unsafe { sys::syscall3(77, fd as u64, (if rel { old + n } else { n }).max(0) as u64, 0) };
        if r < 0 { st = err("truncate", f, r); }
        sys::close(fd as i32);
    }
    st
}
pub fn mkfifo(a: &[String]) -> i32 { let o = opts(a, "m"); let m = o.val('m').and_then(|m| u32::from_str_radix(m, 8).ok()).unwrap_or(0o666); let mut st = 0; for p in &o.rest { let c = sys::cstr(p); let r = unsafe { sys::syscall3(133, c.as_ptr() as u64, (sys::S_IFIFO | m) as u64, 0) }; if r < 0 { st = err("mkfifo", p, r); } } st }

pub fn seq(a: &[String]) -> i32 {
    let (mut sep, mut wide, mut fmt, mut i, mut v) = (String::from("\n"), false, None, 1, Vec::new());
    while i < a.len() { match a[i].as_str() { "-s" => { i += 1; sep = tnu::posix::unescape(a.get(i).map_or("", |s| s), true).0; } "-f" => { i += 1; fmt = a.get(i).cloned(); } "-w" => wide = true, s if s.starts_with("-s") => sep = s[2..].to_string(), s => v.push(s.to_string()) } i += 1; }
    let n: Vec<f64> = v.iter().filter_map(|s| s.parse().ok()).collect();
    if n.len() != v.len() { eprintln!("seq: not a number"); return 1; }
    let (s, d, e) = match n.len() { 1 => (1.0, 1.0, n[0]), 2 => (n[0], 1.0, n[1]), 3 => (n[0], n[1], n[2]), _ => { eprintln!("usage: seq [-w] [-s TEXT] [-f FORMAT] [FIRST [STEP]] LAST"); return 1; } };
    if d == 0.0 { eprintln!("seq: the step is 0"); return 1; }
    let prec = v[..v.len() - (v.len() > 1) as usize].iter().map(|s| s.split_once('.').map_or(0, |x| x.1.len())).max().unwrap_or(0);
    let count = libm::floor((e - s) / d + 1e-10);
    if count < 0.0 { return 0; }
    let w = if wide { format!("{:.*}", prec, s).len().max(format!("{:.*}", prec, e).len()) } else { 0 };
    let (mut k, mut first) = (0u64, true);
    while k as f64 <= count { let x = s + k as f64 * d; if !first { print!("{}", sep); } first = false; match &fmt { Some(f) => print!("{}", tnu::posix::printf(f, &[format!("{}", x)]).0), None => print!("{:0w$.*}", prec, x) } k += 1; if tnu::io::output_error().is_some() { return 1; } }
    println!();
    0
}

pub fn basename(a: &[String]) -> i32 {
    let o = opts(a, "s");
    let many = o.has('a') || o.val('s').is_some();
    if o.rest.is_empty() { eprintln!("basename: name expected"); return 1; }
    let suffix = o.val('s').map(String::from).or(if many { None } else { o.rest.get(1).cloned() }).unwrap_or_default();
    for p in if many { &o.rest[..] } else { &o.rest[..1] } { let b = fs::basename(p); println!("{}", b.strip_suffix(suffix.as_str()).filter(|x| !x.is_empty()).unwrap_or(b)); }
    0
}
pub fn dirname(a: &[String]) -> i32 { let o = opts(a, ""); if o.rest.is_empty() { eprintln!("dirname: name expected"); return 1; } for p in &o.rest { let t = p.trim_end_matches('/'); println!("{}", match t.rfind('/') { None => if t.is_empty() && !p.is_empty() { "/" } else { "." }, Some(i) => { let d = t[..i].trim_end_matches('/'); if d.is_empty() { "/" } else { d } } }); } 0 }
pub fn getconf(a: &[String]) -> i32 {
    let v = match a.get(1).map(|s| s.as_str()) { Some("PAGESIZE" | "PAGE_SIZE") => String::from("4096"), Some("_NPROCESSORS_ONLN" | "_NPROCESSORS_CONF" | "NPROCESSORS_ONLN") => format!("{}", tnu::util::ncpus()), Some("LONG_BIT") => String::from("64"), Some("ARG_MAX") => String::from("2097152"), Some("NAME_MAX") => String::from("255"), Some("PATH_MAX") => String::from("4096"), Some("PATH") => String::from("/bin:/usr/bin"), Some("CLK_TCK") => String::from("100"), Some("OPEN_MAX") => format!("{}", sys::rlimit(7, None).map_or(1024, |r| r[0])), Some(n) => { eprintln!("getconf: {}: no such name", n); return 1; } None => { eprintln!("usage: getconf NAME"); return 2; } };
    println!("{}", v);
    0
}
