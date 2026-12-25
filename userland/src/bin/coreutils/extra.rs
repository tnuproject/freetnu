//! The smaller tools scripts expect to find: stat, gzip, flock, getent,
//! getopt, setsid, chroot, shuf, fmt, join, column, ip, wget...
use crate::{err, opts};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use tnu::io::Reader;
use tnu::{env, eprintln, fs, net, print, println, process, sys, time, users, util};

fn sc(n: u64, a: u64, b: u64, c: u64) -> i64 { unsafe { sys::syscall3(n, a, b, c) } }

/// Lines of the files, or of standard input for none or `-`.
fn lines_of(cmd: &str, files: &[String], st: &mut i32) -> Vec<String> {
    let mut out = Vec::new();
    let one = [String::from("-")];
    for f in if files.is_empty() { &one[..] } else { files } {
        let d = if f == "-" { Reader::new(0).read_all() } else { match fs::read(f) { Ok(d) => d, Err(e) => { *st = err(cmd, f, e); continue } } };
        out.extend(String::from_utf8_lossy(&d).lines().map(String::from));
    }
    out
}

/// Runs a command in place of this program; returns only on failure.
fn exec(cmd: &str, argv: &[String]) -> i32 {
    let Some(p) = process::find_in_path(&argv[0]) else { eprintln!("{}: {}: command not found", cmd, argv[0]); return 127 };
    tnu::io::flush();
    let r = sys::execve(&p, &process::args_of(argv), &env::vars());
    eprintln!("{}: {}: {}", cmd, argv[0], sys::strerror(r));
    126
}

// ---------------------------------------------------------------- stat

fn kind(m: u32, size: u64) -> &'static str {
    match m & sys::S_IFMT {
        sys::S_IFDIR => "directory", sys::S_IFLNK => "symbolic link", sys::S_IFCHR => "character special file", 0o060000 => "block special file",
        sys::S_IFIFO => "fifo", 0o140000 => "socket", _ if size == 0 => "regular empty file", _ => "regular file",
    }
}
fn stamp(t: u64, ns: u64) -> String {
    let (tm, off, _) = time::localtime(t);
    format!("{:04}-{:02}-{:02} {:02}:{:02}:{:02}.{:09} {}{:02}{:02}", tm.year, tm.month, tm.day, tm.hour, tm.min, tm.sec, ns, if off < 0 { '-' } else { '+' }, off.abs() / 3600, off.abs() / 60 % 60)
}
fn dev_major(d: u64) -> u64 { (d >> 8 & 0xfff) | (d >> 32 & !0xfff) }
fn dev_minor(d: u64) -> u64 { (d & 0xff) | (d >> 12 & !0xff) }

/// `\n` and friends of --printf.
fn unescape(s: &str) -> String {
    let mut o = String::new(); let mut c = s.chars();
    while let Some(x) = c.next() { if x != '\\' { o.push(x); continue; } match c.next() { Some('n') => o.push('\n'), Some('t') => o.push('\t'), Some('0') => o.push('\0'), Some('\\') => o.push('\\'), Some(y) => { o.push('\\'); o.push(y) } None => o.push('\\') } }
    o
}

fn mount_of(p: &str) -> String {
    let abs = crate::misc::resolve_as(p, 1).unwrap_or_else(|_| p.to_string());
    let m = fs::read_to_string("/proc/mounts").unwrap_or_default();
    m.lines().filter_map(|l| l.split_whitespace().nth(1)).filter(|d| *d == "/" || abs == *d || abs.starts_with(&format!("{}/", d))).max_by_key(|d| d.len()).unwrap_or("/").to_string()
}

pub fn stat(a: &[String]) -> i32 {
    let o = opts(a, "c");
    let printf = o.long.iter().find_map(|l| l.strip_prefix("printf=")).map(unescape);
    let fmt = printf.clone().or_else(|| o.val('c').map(String::from)).or_else(|| o.long.iter().find_map(|l| l.strip_prefix("format=")).map(String::from));
    if o.rest.is_empty() { eprintln!("stat: missing operand"); return 1; }
    let fsys = o.has('f') || o.lng("file-system");
    let mut st = 0;
    for p in &o.rest {
        if fsys {
            let mut b = [0u64; 16];
            let c = sys::cstr(p);
            let r = sc(137, c.as_ptr() as u64, b.as_mut_ptr() as u64, 0);
            if r < 0 { st = err("stat", p, r); continue; }
            let name = match b[0] { 0xef53 => "ext2/ext3", 0x7366746e | 0x5346544e => "ntfs", 0x2011bab0 => "exfat", 0x01021997 => "v9fs", 0x63677270 => "cgroup2fs", 0x794c7630 => "overlayfs", 0x62656572 => "sysfs", 0x1cd1 => "devpts", 0x58465342 => "xfs", 0x73717368 => "squashfs", 0x01021994 => "tmpfs", 0x4d44 => "msdos", 0x9fa0 => "proc", 0x9660 => "isofs", _ => "unknown" };
            match &fmt {
                Some(f) => { let t = f.replace("%T", name).replace("%b", &b[2].to_string()).replace("%f", &b[3].to_string()).replace("%a", &b[4].to_string()).replace("%s", &b[1].to_string()).replace("%S", &b[1].to_string()).replace("%t", &format!("{:x}", b[0])).replace("%n", p); if printf.is_some() { print!("{}", t) } else { println!("{}", t) } }
                None => println!("  File: \"{}\"\n  Type: {}\nBlock size: {}\nBlocks: Total: {}  Free: {}  Available: {}\nInodes: Total: {}  Free: {}", p, name, b[1], b[2], b[3], b[4], b[5], b[6]),
            }
            continue;
        }
        let s = match if o.has('L') || o.lng("dereference") { sys::stat(p) } else { sys::lstat(p) } { Ok(s) => s, Err(e) => { st = err("stat", &format!("cannot stat '{}'", p), e); continue } };
        let quoted = if s.is_link() { format!("'{}' -> '{}'", p, sys::readlink(p).unwrap_or_default()) } else { format!("'{}'", p) };
        let Some(f) = &fmt else {
            println!("  File: {}", quoted.replace('\'', ""));
            println!("  Size: {:<15} Blocks: {:<10} IO Block: {:<6} {}", s.size, s.blocks, s.blksize, kind(s.mode, s.size));
            print!("Device: {},{}\tInode: {:<11} Links: {}", dev_major(s.dev), dev_minor(s.dev), s.ino, s.nlink);
            if matches!(s.mode & sys::S_IFMT, 0o020000 | 0o060000) { print!("     Device type: {},{}", dev_major(s.rdev), dev_minor(s.rdev)); }
            println!("\nAccess: ({:04o}/{})  Uid: ({:>5}/{:>8})   Gid: ({:>5}/{:>8})", s.mode & 0o7777, util::mode_string(s.mode), s.uid, users::name_of(s.uid), s.gid, users::group_name(s.gid));
            println!("Access: {}\nModify: {}\nChange: {}", stamp(s.atime, s.atime_ns), stamp(s.mtime, s.mtime_ns), stamp(s.ctime, s.ctime_ns));
            continue;
        };
        let mut out = String::new();
        let mut c = f.chars().peekable();
        while let Some(x) = c.next() {
            if x != '%' { out.push(x); continue; }
            let (mut left, mut zero, mut w) = (false, false, 0usize);
            while let Some(d) = c.peek().copied() { match d { '-' => left = true, '0' if w == 0 => zero = true, '0'..='9' => w = w * 10 + d as usize - 48, '#' | '+' | ' ' => {} _ => break } c.next(); }
            let v = match c.next().unwrap_or('%') {
                'a' => format!("{:o}", s.mode & 0o7777), 'A' => util::mode_string(s.mode), 'b' => s.blocks.to_string(), 'B' => String::from("512"),
                'd' => s.dev.to_string(), 'D' => format!("{:x}", s.dev), 'f' => format!("{:x}", s.mode), 'F' => kind(s.mode, s.size).to_string(),
                'g' => s.gid.to_string(), 'G' => users::group_name(s.gid), 'h' => s.nlink.to_string(), 'i' => s.ino.to_string(), 'm' => mount_of(p),
                'n' => p.clone(), 'N' => quoted.clone(), 'o' => s.blksize.to_string(), 's' => s.size.to_string(),
                't' => format!("{:x}", dev_major(s.rdev)), 'T' => format!("{:x}", dev_minor(s.rdev)), 'u' => s.uid.to_string(), 'U' => users::name_of(s.uid),
                'w' => String::from("-"), 'W' => String::from("0"),
                'x' => stamp(s.atime, s.atime_ns), 'X' => s.atime.to_string(), 'y' => stamp(s.mtime, s.mtime_ns), 'Y' => s.mtime.to_string(), 'z' => stamp(s.ctime, s.ctime_ns), 'Z' => s.ctime.to_string(),
                '%' => String::from("%"), y => format!("%{}", y),
            };
            if left { out.push_str(&format!("{:<w$}", v)) } else if zero { out.push_str(&format!("{}{}", "0".repeat(w.saturating_sub(v.len())), v)) } else { out.push_str(&format!("{:>w$}", v)) }
        }
        if printf.is_some() { print!("{}", out) } else { println!("{}", out) }
    }
    st
}

// ---------------------------------------------------------------- gzip

fn crc32(d: &[u8]) -> u32 {
    let mut t = [0u32; 256];
    for (i, e) in t.iter_mut().enumerate() { let mut c = i as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 }; } *e = c; }
    !d.iter().fold(!0u32, |c, b| t[(c as u8 ^ b) as usize] ^ (c >> 8))
}

fn member(d: &[u8], level: u8) -> Vec<u8> {
    // the extra field "TN": the length of this member, so that a reader finds
    // the next one, and the size of the whole, without unpacking
    let mut o = vec![0x1f, 0x8b, 8, 4, 0, 0, 0, 0, 0, 3, 8, 0, b'T', b'N', 4, 0, 0, 0, 0, 0];
    o.extend(miniz_oxide::deflate::compress_to_vec(d, level));
    o.extend(crc32(d).to_le_bytes()); o.extend((d.len() as u32).to_le_bytes());
    let n = o.len() as u32; o[16..20].copy_from_slice(&n.to_le_bytes());
    o
}

/// A gzip file of independent members of 4 MiB: memory stays small, every CPU
/// takes one at a time, and the standard says they decompress to the whole.
fn squeeze(src: i32, dst: i32, level: u8) -> bool {
    let mut buf = vec![0u8; 4 << 20];
    let mut jobs: alloc::collections::VecDeque<(i32, i32)> = Default::default();
    let cpus = util::ncpus().clamp(1, 32);
    // the oldest job's output, in full
    let finish = |(fd, pid): (i32, i32)| -> bool {
        let mut b = vec![0u8; 64 << 10]; let mut ok = true;
        loop { let k = sys::read(fd, &mut b); if k == -4 { continue; } if k <= 0 { break; } ok = ok && tnu::io::write_all(dst, &b[..k as usize]); }
        sys::close(fd);
        process::exit_code(process::wait(pid)) == 0 && ok
    };
    let (mut first, mut ok) = (true, true);
    tnu::io::flush();
    while ok {
        let mut n = 0;
        while n < buf.len() { let k = sys::read(src, &mut buf[n..]); if k == -4 { continue; } if k < 0 { ok = false; } if k <= 0 { break; } n += k as usize; }
        if n == 0 && !first { break; }
        let last = n < buf.len();
        if cpus == 1 || (first && last) { ok = ok && tnu::io::write_all(dst, &member(&buf[..n], level)); }
        else {
            if jobs.len() >= cpus { if let Some(j) = jobs.pop_front() { ok = finish(j) && ok; } }
            let Ok((r, w)) = sys::pipe() else { ok = false; break };
            let pid = sys::fork();
            if pid == 0 { sys::close(r); for j in &jobs { sys::close(j.0); } sys::exit(!tnu::io::write_all(w, &member(&buf[..n], level)) as i32); }
            sys::close(w);
            if pid < 0 { sys::close(r); ok = false; break; }
            jobs.push_back((r, pid as i32));
        }
        first = false;
        if last { break; }
    }
    while let Some(j) = jobs.pop_front() { ok = finish(j) && ok; }
    ok
}

/// Length of the header of the member at the start of `d`.
fn gz_header(d: &[u8]) -> Option<usize> {
    if d.len() < 18 || d[0] != 0x1f || d[1] != 0x8b || d[2] != 8 { return None; }
    let (f, mut i) = (d[3], 10);
    if f & 4 != 0 { i += 2 + u16::from_le_bytes([d[10], d[11]]) as usize; }
    for bit in [8, 16] { if f & bit != 0 { i += d.get(i..)?.iter().position(|b| *b == 0)? + 1; } }
    if f & 2 != 0 { i += 2; }
    (i < d.len()).then_some(i)
}

/// Input that is topped up as it is used
struct Feed { fd: i32, b: Vec<u8>, at: usize, eof: bool }
impl Feed {
    fn fill(&mut self) {
        if self.eof || self.b.len() - self.at >= 128 << 10 { return; }
        self.b.drain(..self.at); self.at = 0;
        let mut n = self.b.len(); self.b.resize(1 << 20, 0);
        while n < self.b.len() { let k = sys::read(self.fd, &mut self.b[n..]); if k == -4 { continue; } if k <= 0 { self.eof = true; break; } n += k as usize; if n >= 256 << 10 { break; } }
        self.b.truncate(n);
    }
}

fn expand(fd: i32, dst: i32) -> Result<(), &'static str> {
    use miniz_oxide::inflate::{core as ic, TINFLStatus as S};
    let mut f = Feed { fd, b: Vec::new(), at: 0, eof: false };
    let mut t = [0u32; 256];
    for (i, e) in t.iter_mut().enumerate() { let mut c = i as u32; for _ in 0..8 { c = if c & 1 != 0 { 0xedb88320 ^ (c >> 1) } else { c >> 1 }; } *e = c; }
    let mut win = vec![0u8; 1 << 16];
    let mut first = true;
    loop {
        f.fill();
        // zero bytes after the last member are padding (tapes, tar)
        if !first { while f.at < f.b.len() && f.b[f.at] == 0 { f.at += 1; if f.at == f.b.len() { f.fill(); } } if f.at == f.b.len() { return Ok(()); } f.fill(); }
        let Some(h) = gz_header(&f.b[f.at..]) else { return Err(if first { if f.b.is_empty() { "unexpected end of file" } else { "not in gzip format" } } else { "trailing garbage" }) };
        first = false;
        f.at += h;
        let mut r = alloc::boxed::Box::<ic::DecompressorOxide>::default();
        let (mut pos, mut size, mut crc) = (0usize, 0u32, !0u32);
        loop {
            f.fill();
            let (s, used, out) = ic::decompress(&mut r, &f.b[f.at..], &mut win, pos, if f.eof { 0 } else { ic::inflate_flags::TINFL_FLAG_HAS_MORE_INPUT });
            f.at += used;
            let piece = &win[pos..pos + out];
            for b in piece { crc = t[(crc as u8 ^ b) as usize] ^ (crc >> 8); }
            size = size.wrapping_add(out as u32);
            if dst >= 0 && !tnu::io::write_all(dst, piece) { return Err("write error"); }
            pos = (pos + out) & 0xffff;
            match s { S::Done => break, S::HasMoreOutput => {} S::NeedsMoreInput if !f.eof => {} S::NeedsMoreInput | S::FailedCannotMakeProgress => return Err("unexpected end of file"), _ => return Err("invalid compressed data") }
        }
        f.fill();
        let Some(e) = f.b.get(f.at..f.at + 8) else { return Err("unexpected end of file") };
        if e[..4] != (!crc).to_le_bytes() { return Err("invalid compressed data--crc error"); }
        if e[4..] != size.to_le_bytes() { return Err("invalid compressed data--length error"); }
        f.at += 8;
    }
}

pub fn gzip(a: &[String]) -> i32 {
    let name = fs::basename(&a[0]).to_string();
    let o = opts(a, "S");
    let out = name == "zcat" || o.has('c') || o.lng("stdout") || o.lng("to-stdout");
    let test = o.has('t') || o.lng("test");
    let dec = name != "gzip" || o.has('d') || o.lng("decompress") || o.lng("uncompress") || test;
    let (keep, force, quiet, list) = (o.has('k') || o.lng("keep"), o.has('f') || o.lng("force"), o.has('q'), o.has('l') || o.lng("list"));
    let level = if o.lng("best") { 9 } else if o.lng("fast") { 1 } else { o.flags.iter().rev().find_map(|c| c.to_digit(10)).unwrap_or(6) as u8 };
    let mut st = 0;
    let mut files = if o.rest.is_empty() { vec![String::from("-")] } else { o.rest.clone() };
    if o.has('r') || o.lng("recursive") {
        // directories stand for the files in them that can be done
        let mut todo = files; todo.reverse(); files = Vec::new();
        while let Some(p) = todo.pop() {
            if p == "-" || !fs::is_dir(&p) { files.push(p); continue; }
            match fs::read_dir(&p) {
                Ok(mut v) => { v.sort_by(|a, b| b.name.cmp(&a.name)); for e in v { let q = fs::join(&p, &e.name); if let Ok(s) = sys::lstat(&q) { if s.is_dir() || s.is_file() && (e.name.ends_with(".gz") == dec) { todo.push(q); } } } }
                Err(e) => { st = err(&name, &p, e); }
            }
        }
    }
    for f in &files {
        let std = f == "-";
        let mut path = f.clone();
        if dec && !std && !fs::exists(&path) && fs::exists(&format!("{}.gz", f)) { path.push_str(".gz"); }
        if !std && fs::is_dir(&path) { eprintln!("{}: {} is a directory -- ignored", name, f); st = 2; continue; }
        if list {
            let Ok(d) = fs::read(&path) else { st = err(&name, f, -2); continue };
            let n = d.len().checked_sub(4).map_or(0, |i| u32::from_le_bytes(d[i..].try_into().unwrap_or_default()));
            println!("{:>10} {:>12} {:>5.1}% {}", d.len(), n, if n == 0 { 0.0 } else { 100.0 - d.len() as f64 * 100.0 / n as f64 }, path.trim_end_matches(".gz"));
            continue;
        }
        let target = if std || out || test { None } else if dec {
            match path.strip_suffix(".gz").map(String::from).or_else(|| path.strip_suffix(".tgz").map(|x| format!("{}.tar", x))) { Some(t) => Some(t), None => { eprintln!("{}: {}: unknown suffix -- ignored", name, f); st = 2; continue } }
        } else if path.ends_with(".gz") && !force { eprintln!("{}: {} already has .gz suffix -- unchanged", name, f); st = 2; continue } else { Some(format!("{}.gz", path)) };
        if let Some(t) = &target { if fs::exists(t) && !force { eprintln!("{}: {} already exists (use -f to overwrite)", name, t); st = 2; continue; } }
        if !dec && target.is_none() && tnu::io::is_tty(1) && !force { eprintln!("{}: compressed data not written to a terminal. Use -f to force compression.", name); return 1; }
        let src = if std { 0 } else { sys::open(&path, sys::O_RDONLY, 0) as i32 };
        if src < 0 { st = err(&name, &path, src as i64); continue; }
        let dst = match &target { Some(t) => sys::open(t, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o600) as i32, None => if test { -1 } else { 1 } };
        if dst < 0 && !test { st = err(&name, target.as_deref().unwrap_or("-"), dst as i64); if !std { sys::close(src); } continue; }
        let r = if dec {
            expand(src, dst)
        } else if squeeze(src, dst, level) { Ok(()) } else { Err("read or write error") };
        if !std { sys::close(src); }
        if let Some(t) = &target {
            sys::close(dst);
            if r.is_ok() {
                if let Ok(s) = sys::stat(&path) { sys::chown(t, s.uid, s.gid); sys::chmod(t, s.mode & 0o7777); sys::utimens(t, (s.atime, s.atime_ns), (s.mtime, s.mtime_ns), true); }
                if !keep { sys::unlink(&path); }
                if o.has('v') { println!("{}:\t-- replaced with {}", path, t); }
            } else { sys::unlink(t); }
        }
        if let Err(e) = r { if !quiet { eprintln!("{}: {}: {}", name, if std { "stdin" } else { f }, e); } st = 1; }
    }
    st
}

// ---------------------------------------------------- processes and sessions

pub fn setsid(a: &[String]) -> i32 {
    let mut i = 1; let (mut wait, mut ctty, mut fork) = (false, false, false);
    while i < a.len() && a[i].starts_with('-') { for c in a[i].trim_start_matches('-').chars() { match c { 'w' => wait = true, 'c' => ctty = true, 'f' => fork = true, _ => {} } } i += 1; }
    if i >= a.len() { eprintln!("usage: setsid [-cfw] command [argument...]"); return 1; }
    // the leader of a group cannot start a session: a child can
    if fork || sys::getpid() as i64 == sc(121, 0, 0, 0) {
        let p = sys::fork();
        if p < 0 { return err("setsid", "fork", p); }
        if p > 0 { return if wait { process::exit_code(process::wait(p as i32)) } else { 0 }; }
    }
    sys::setsid();
    if ctty { sys::ioctl(0, 0x540E, 1); }
    exec("setsid", &a[i..])
}

pub fn flock(a: &[String]) -> i32 {
    let (mut op, mut nb, mut secs, mut code, mut i, mut sh) = (2u64, false, None::<f64>, 1, 1, None);
    while i < a.len() && a[i].starts_with('-') && a[i].len() > 1 {
        match a[i].as_str() {
            "-s" | "--shared" => op = 1, "-x" | "-e" | "--exclusive" => op = 2, "-u" | "--unlock" => op = 8, "-n" | "--nonblock" | "--nb" => nb = true,
            "-w" | "--timeout" | "--wait" => { i += 1; secs = a.get(i).and_then(|x| x.parse().ok()); }
            "-E" => { i += 1; code = a.get(i).and_then(|x| x.parse().ok()).unwrap_or(1); }
            "-c" => { i += 1; sh = a.get(i).cloned(); }
            _ => {}
        }
        i += 1;
    }
    let Some(f) = a.get(i) else { eprintln!("usage: flock [-nsux] [-w seconds] file|fd [command [argument...]] | flock file -c 'shell command'"); return 64 };
    let mut cmd = a[i + 1..].to_vec();
    if cmd.first().is_some_and(|c| c == "-c") { sh = cmd.get(1).cloned(); cmd.clear(); }
    if let Some(s) = sh { cmd = vec![String::from("/bin/sh"), String::from("-c"), s]; }
    let fd = match f.parse::<i32>() { Ok(n) if cmd.is_empty() => n, _ => { let r = sys::open(f, sys::O_RDONLY | sys::O_CREAT, 0o666); if r < 0 { return err("flock", f, r); } r as i32 } };
    let end = secs.map(|s| time::now() * 1000 + (s * 1000.0) as u64);
    let mut left = secs.map(|s| (s * 1000.0) as i64).unwrap_or(0);
    let _ = end;
    loop {
        let r = sc(73, fd as u64, op | if nb || secs.is_some() { 4 } else { 0 }, 0);
        if r >= 0 { break; }
        if r == -4 { continue; }
        if r != -11 || nb || left <= 0 { return code; }
        sys::sleep_ms(50); left -= 50;
    }
    if cmd.is_empty() { return 0; }
    match process::find_in_path(&cmd[0]) { None => { eprintln!("flock: {}: command not found", cmd[0]); 127 } Some(p) => match process::spawn(&p, &process::args_of(&cmd), &env::vars()) { Ok(pid) => process::exit_code(process::wait(pid)), Err(e) => err("flock", &cmd[0], e) } }
}

pub fn chroot(a: &[String]) -> i32 {
    let mut i = 1; let mut who = None;
    while i < a.len() && a[i].starts_with("--") { if let Some(u) = a[i].strip_prefix("--userspec=") { who = Some(u.to_string()); } i += 1; }
    let Some(d) = a.get(i) else { eprintln!("usage: chroot [--userspec=USER[:GROUP]] directory [command [argument...]]"); return 125 };
    let r = sys::chroot(d);
    if r < 0 { err("chroot", &format!("cannot change root directory to '{}'", d), r); return 125; }
    sys::chdir("/");
    if let Some(w) = who {
        let (u, g) = w.split_once(':').map(|(u, g)| (u, Some(g))).unwrap_or((&w, None));
        let user = users::by_name(u).or_else(|| u.parse().ok().and_then(users::by_uid));
        let Some(uid) = user.as_ref().map(|x| x.uid).or_else(|| u.parse().ok()) else { eprintln!("chroot: invalid user: {}", u); return 125 };
        let gid = g.and_then(|g| g.parse().ok().or_else(|| users::gid_by_name(g))).or(user.map(|x| x.gid)).unwrap_or(uid);
        sys::setgroups(&[gid]); sys::setgid(gid); sys::setuid(uid);
    }
    let cmd = if i + 1 < a.len() { a[i + 1..].to_vec() } else { vec![env::var("SHELL").filter(|s| fs::exists(s)).unwrap_or_else(|| String::from("/bin/sh")), String::from("-i")] };
    exec("chroot", &cmd)
}

pub fn pidof(a: &[String]) -> i32 {
    let o = opts(a, "o");
    let me = sys::getpid();
    let mut v: Vec<u32> = Vec::new();
    for e in fs::read_dir("/proc").unwrap_or_default() {
        let Ok(p) = e.name.parse::<u32>() else { continue };
        if p == me as u32 { continue; }
        let comm = fs::read_to_string(&format!("/proc/{}/comm", p)).unwrap_or_default();
        let cl = fs::read_to_string(&format!("/proc/{}/cmdline", p)).unwrap_or_default();
        let a0 = cl.split('\0').next().unwrap_or("");
        if o.rest.iter().any(|n| comm.trim_end() == n || a0 == n || (!a0.is_empty() && fs::basename(a0.trim_start_matches('-')) == n)) { v.push(p); }
    }
    v.sort_by(|a, b| b.cmp(a));
    if o.has('s') { v.truncate(1); }
    if v.is_empty() { return 1; }
    println!("{}", v.iter().map(|p| p.to_string()).collect::<Vec<_>>().join(" "));
    0
}

pub fn renice(a: &[String]) -> i32 {
    let mut i = 1; let mut n = None; let mut pids = Vec::new();
    while i < a.len() { match a[i].as_str() { "-n" => { i += 1; n = a.get(i).and_then(|x| x.parse::<i64>().ok()); } "-p" => {} x => match x.parse::<i64>() { Ok(v) if n.is_none() => n = Some(v), Ok(v) => pids.push(v), Err(_) => { eprintln!("renice: bad number '{}'", x); return 1; } } } i += 1; }
    let (Some(n), false) = (n, pids.is_empty()) else { eprintln!("usage: renice [-n] priority [-p] pid..."); return 1 };
    let mut st = 0;
    for p in pids { let r = sc(141, 0, p as u64, n as u64); if r < 0 { st = err("renice", &format!("failed to set priority for {}", p), r); } }
    st
}

/// taskset, ionice, chrt, stdbuf: `prefix` commands. Only taskset changes
/// something here; the others run the command as it is.
pub fn taskset(a: &[String]) -> i32 {
    let o_pid = a.iter().any(|x| x == "-p" || x == "-cp" || x == "-pc"); let list = a.iter().any(|x| x == "-c" || x == "-cp" || x == "-pc" || x == "--cpu-list");
    let rest: Vec<&String> = a[1..].iter().skip_while(|x| x.starts_with('-')).collect();
    let parse = |s: &str| -> Option<u64> {
        if !list { return u64::from_str_radix(s.trim_start_matches("0x"), 16).ok(); }
        let mut m = 0; for p in s.split(',') { let (a, b) = p.split_once('-').unwrap_or((p, p)); for i in a.parse::<u32>().ok()?..=b.parse::<u32>().ok()? { m |= 1u64.checked_shl(i)?; } } Some(m)
    };
    if o_pid {
        let Some(pid) = rest.last().and_then(|p| p.parse::<u64>().ok()) else { eprintln!("taskset: a process ID is needed"); return 1 };
        if rest.len() > 1 { let Some(m) = parse(rest[0]) else { eprintln!("taskset: bad mask '{}'", rest[0]); return 1 }; let b = m.to_le_bytes(); let r = sc(203, pid, 8, b.as_ptr() as u64); if r < 0 { return err("taskset", "failed to set the affinity", r); } }
        let mut b = [0u8; 128]; let r = sc(204, pid, 128, b.as_mut_ptr() as u64); if r < 0 { return err("taskset", "failed to get the affinity", r); }
        println!("pid {}'s current affinity mask: {:x}", pid, u64::from_le_bytes(b[..8].try_into().unwrap_or_default()));
        return 0;
    }
    if rest.len() < 2 { eprintln!("usage: taskset [-c] mask|list command... | taskset -p [mask] pid"); return 1; }
    let Some(m) = parse(rest[0]) else { eprintln!("taskset: bad mask '{}'", rest[0]); return 1 };
    let b = m.to_le_bytes(); let r = sc(203, 0, 8, b.as_ptr() as u64); if r < 0 { return err("taskset", "failed to set the affinity", r); }
    exec("taskset", &rest[1..].iter().map(|s| s.to_string()).collect::<Vec<_>>())
}

pub fn ionice(a: &[String]) -> i32 {
    let mut i = 1;
    while i < a.len() && a[i].starts_with('-') { if ["-c", "-n", "-p", "-o", "-i", "-e"].contains(&a[i].as_str()) { if a[i] == "-p" { println!("none: prio 0"); return 0; } i += 1; } i += 1; }
    if i >= a.len() { println!("none: prio 0"); return 0; }
    exec(fs::basename(&a[0]), &a[i..])
}

// ---------------------------------------------------------------- databases

pub fn getent(a: &[String]) -> i32 {
    let Some(db) = a.get(1) else { eprintln!("usage: getent passwd|group|shadow|hosts|ahosts|services|protocols|shells [key...]"); return 1 };
    let keys = &a[2..];
    if db == "hosts" || db == "ahosts" || db == "ahostsv4" || db == "ahostsv6" {
        if keys.is_empty() { for l in fs::read_to_string("/etc/hosts").unwrap_or_default().lines() { let l = l.split('#').next().unwrap_or("").trim(); if !l.is_empty() { let mut w = l.split_whitespace(); println!("{:<15} {}", w.next().unwrap_or(""), w.collect::<Vec<_>>().join(" ")); } } return 0; }
        let mut st = 0;
        for k in keys { match net::resolve(k) { Ok(v) if !v.is_empty() => for ip in if db == "hosts" { &v[..1] } else { &v[..] } { println!("{:<15} {}", ip.to_string(), k); }, _ => st = 2 } }
        return st;
    }
    let file = match db.as_str() { "passwd" | "group" | "shadow" | "services" | "protocols" | "shells" | "networks" | "gshadow" => format!("/etc/{}", db), _ => { eprintln!("Unknown database: {}", db); return 1 } };
    let t = match fs::read_to_string(&file) { Ok(t) => t, Err(e) => { err("getent", &file, e); return 2 } };
    let colon = ["passwd", "group", "shadow", "gshadow"].contains(&db.as_str());
    let all: Vec<&str> = t.lines().map(|l| if colon { l } else { l.split('#').next().unwrap_or("").trim_end() }).filter(|l| !l.is_empty()).collect();
    if keys.is_empty() { for l in all { println!("{}", l); } return 0; }
    let mut st = 0;
    for k in keys {
        let hit = all.iter().find(|l| {
            if colon { let f: Vec<&str> = l.split(':').collect(); f[0] == k || ((db == "passwd" || db == "group") && f.get(2) == Some(&k.as_str())) }
            else { let (n, p) = k.split_once('/').map(|(n, p)| (n, Some(p))).unwrap_or((k, None)); l.split_whitespace().enumerate().any(|(i, w)| if i == 1 { w == k || (p.is_none() && w.split('/').next() == Some(n)) } else { w == n }) && p.is_none_or(|p| l.contains(&format!("/{}", p))) }
        });
        match hit { Some(l) => println!("{}", l), None => st = 2 }
    }
    st
}

/// getopt(1), the enhanced one of util-linux: `getopt -o ab: -l long,arg: -- "$@"`.
pub fn getopt(a: &[String]) -> i32 {
    let (mut short, mut long, mut name, mut quiet, mut i) = (String::new(), Vec::<String>::new(), String::from("getopt"), false, 1);
    let mut plain = false;
    if a.get(1).is_some_and(|x| !x.starts_with('-')) { short = a[1].clone(); i = 2; plain = true; }
    while !plain && i < a.len() {
        let (k, v) = match a[i].split_once('=') { Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())), _ => (a[i].clone(), None) };
        let mut val = |i: &mut usize| v.clone().unwrap_or_else(|| { *i += 1; a.get(*i).cloned().unwrap_or_default() });
        match k.as_str() {
            "-T" | "--test" => return 4,
            "-o" | "--options" => short = val(&mut i), "-l" | "--long" | "--longoptions" => long.extend(val(&mut i).split(|c: char| c == ',' || c.is_whitespace()).filter(|x| !x.is_empty()).map(String::from)),
            "-n" | "--name" => name = val(&mut i), "-s" | "--shell" => { val(&mut i); } "-q" | "--quiet" => quiet = true, "-a" | "--alternative" | "-Q" | "-u" => {}
            "--" => { i += 1; break; }
            x if x.starts_with("-o") => short = x[2..].to_string(), x if x.starts_with("-l") => long.extend(x[2..].split(',').map(String::from)),
            _ => break,
        }
        i += 1;
    }
    let q = |s: &str| format!("'{}'", s.replace('\'', "'\\''"));
    let (stop, short) = match short.strip_prefix('+') { Some(s) => (true, s.to_string()), None => (env::var("POSIXLY_CORRECT").is_some(), short.trim_start_matches('-').to_string()) };
    // 0: no argument, 1: required, 2: optional
    let need = |s: &str, k: &str| -> Option<u8> { let r = s.strip_prefix(k)?; if r.starts_with("::") { Some(2) } else if r.starts_with(':') { Some(1) } else { Some(0) } };
    let (mut out, mut pos, mut st) = (String::new(), Vec::new(), 0);
    let mut bad = |m: String| { if !quiet { eprintln!("{}: {}", name, m); } st = 1; };
    while i < a.len() {
        let w = &a[i];
        if w == "--" { pos.extend_from_slice(&a[i + 1..]); break; }
        if let Some(l) = w.strip_prefix("--") {
            let (k, v) = match l.split_once('=') { Some((k, v)) => (k, Some(v.to_string())), None => (l, None) };
            let bare = |x: &String| x.trim_end_matches(':').to_string();
            let exact: Vec<&String> = long.iter().filter(|x| bare(x) == k).collect();
            let found = if exact.is_empty() { long.iter().filter(|x| x.starts_with(k)).collect() } else { exact };
            if found.len() != 1 { bad(format!("{} option '--{}'", if found.is_empty() { "unrecognized" } else { "ambiguous" }, k)); i += 1; continue; }
            let n = bare(found[0]);
            match need(found[0], &n).unwrap_or(0) {
                0 => if v.is_some() { bad(format!("option '--{}' doesn't allow an argument", n)); } else { out.push_str(&format!(" --{}", n)); },
                1 => { let v = v.or_else(|| { i += 1; a.get(i).cloned() }); match v { Some(v) => out.push_str(&format!(" --{} {}", n, q(&v))), None => bad(format!("option '--{}' requires an argument", n)) } }
                _ => out.push_str(&format!(" --{} {}", n, q(&v.unwrap_or_default()))),
            }
        } else if w.len() > 1 && w.starts_with('-') {
            let cs: Vec<char> = w[1..].chars().collect(); let mut j = 0;
            while j < cs.len() {
                let c = cs[j]; let rest: String = cs[j + 1..].iter().collect();
                let kind = if c == ':' { None } else { short.find(c).and_then(|p| need(&short[p..], &c.to_string())) };
                match kind {
                    None => bad(format!("invalid option -- '{}'", c)), Some(0) => out.push_str(&format!(" -{}", c)),
                    Some(1) => { let v = if rest.is_empty() { i += 1; a.get(i).cloned() } else { Some(rest) }; match v { Some(v) => out.push_str(&format!(" -{} {}", c, q(&v))), None => bad(format!("option requires an argument -- '{}'", c)) } break; }
                    Some(_) => { out.push_str(&format!(" -{} {}", c, q(&rest))); break; }
                }
                j += 1;
            }
        } else { if stop { pos.extend_from_slice(&a[i..]); break; } pos.push(w.clone()); }
        i += 1;
    }
    println!("{} --{}", out, pos.iter().map(|p| format!(" {}", if plain { p.clone() } else { q(p) })).collect::<String>());
    st
}

// ---------------------------------------------------------------- files


pub fn mknod(a: &[String]) -> i32 {
    let o = opts(a, "m");
    let mode = o.val('m').and_then(|m| u32::from_str_radix(m, 8).ok()).unwrap_or(0o666);
    let (Some(p), Some(t)) = (o.rest.first(), o.rest.get(1)) else { eprintln!("usage: mknod [-m mode] name b|c major minor | name p"); return 1 };
    let n = |i: usize| o.rest.get(i).and_then(|x| match x.strip_prefix("0x") { Some(h) => u64::from_str_radix(h, 16).ok(), None => x.parse().ok() });
    let (kind, dev) = match t.as_str() {
        "p" => (sys::S_IFIFO, 0),
        "b" | "c" | "u" => { let (Some(ma), Some(mi)) = (n(2), n(3)) else { eprintln!("mknod: major and minor device numbers are needed"); return 1 }; (if t == "b" { 0o060000 } else { sys::S_IFCHR }, (mi & 0xff) | (ma & 0xfff) << 8 | (mi & !0xff) << 12 | (ma & !0xfff) << 32) }
        _ => { eprintln!("mknod: invalid device type '{}'", t); return 1 }
    };
    let r = sys::mknod(p, kind | mode, dev);
    if r < 0 { return err("mknod", p, r); }
    if o.val('m').is_some() { sys::chmod(p, mode); }
    0
}

pub fn link(a: &[String]) -> i32 { if a.len() != 3 { eprintln!("usage: link file name"); return 1; } let r = sys::link(&a[1], &a[2]); if r < 0 { err("link", &format!("cannot create link '{}' to '{}'", a[2], a[1]), r) } else { 0 } }
pub fn unlink(a: &[String]) -> i32 { if a.len() != 2 { eprintln!("usage: unlink file"); return 1; } let r = sys::unlink(&a[1]); if r < 0 { err("unlink", &format!("cannot unlink '{}'", a[1]), r) } else { 0 } }

pub fn mountpoint(a: &[String]) -> i32 {
    let o = opts(a, "");
    let Some(p) = o.rest.first() else { eprintln!("usage: mountpoint [-qd] path"); return 1 };
    let r = match sys::stat(p) { Ok(s) if s.is_dir() => mount_of(p) == crate::misc::resolve_as(p, 0).unwrap_or_default(), _ => { if !o.has('q') { err("mountpoint", p, -2); } return 1 } };
    if o.has('d') { if let Ok(s) = sys::stat(p) { println!("{}:{}", dev_major(s.dev), dev_minor(s.dev)); } } else if !o.has('q') { println!("{} is {}a mountpoint", p, if r { "" } else { "not " }); }
    if r { 0 } else { 32 }
}

pub fn findmnt(a: &[String]) -> i32 {
    let o = opts(a, "otTSM");
    let cols: Vec<String> = o.val('o').unwrap_or("TARGET,SOURCE,FSTYPE,OPTIONS").split(',').map(|s| s.to_uppercase()).collect();
    let m = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let want = o.val('T').map(mount_of).or_else(|| o.val('M').map(String::from));
    let mut rows: Vec<Vec<String>> = Vec::new();
    for l in m.lines() {
        let f: Vec<&str> = l.split_whitespace().collect(); if f.len() < 4 { continue; }
        if want.as_ref().is_some_and(|w| w != f[1]) || o.val('t').is_some_and(|t| !t.split(',').any(|x| x == f[2])) || o.val('S').is_some_and(|s| s != f[0]) || o.rest.first().is_some_and(|r| r != f[0] && r.trim_end_matches('/') != f[1].trim_end_matches('/')) { continue; }
        rows.push(cols.iter().map(|c| match c.as_str() { "TARGET" => f[1], "SOURCE" => f[0], "FSTYPE" => f[2], "OPTIONS" => f[3], _ => "" }.to_string()).collect());
    }
    if rows.is_empty() { return 1; }
    if !(o.has('n') || o.lng("noheadings")) { rows.insert(0, cols); }
    table(&rows); 0
}

fn table(rows: &[Vec<String>]) {
    let n = rows.iter().map(|r| r.len()).max().unwrap_or(0);
    let w: Vec<usize> = (0..n).map(|i| rows.iter().filter_map(|r| r.get(i)).map(|s| s.chars().count()).max().unwrap_or(0)).collect();
    for r in rows { let mut l = String::new(); for (i, c) in r.iter().enumerate() { l.push_str(c); if i + 1 < r.len() { for _ in c.chars().count()..w[i] + 2 { l.push(' '); } } } println!("{}", l.trim_end()); }
}

// ---------------------------------------------------------------- text

fn random(n: u64) -> u64 { let mut b = [0u8; 8]; sc(318, b.as_mut_ptr() as u64, 8, 0); u64::from_le_bytes(b) % n.max(1) }

pub fn shuf(a: &[String]) -> i32 {
    let o = opts(a, "nio"); let mut st = 0;
    let mut v: Vec<String> = if o.has('e') || o.lng("echo") { o.rest.clone() } else if let Some((x, y)) = o.val('i').and_then(|r| r.split_once('-')) { let (Ok(x), Ok(y)) = (x.parse::<u64>(), y.parse::<u64>()) else { eprintln!("shuf: invalid input range"); return 1 }; (x..=y).map(|n| n.to_string()).collect() } else { lines_of("shuf", &o.rest, &mut st) };
    let max = o.val('n').and_then(|n| n.parse().ok()).unwrap_or(if o.has('r') { usize::MAX } else { v.len() });
    let mut out = String::new();
    if o.has('r') { if v.is_empty() { return 1; } for _ in 0..max { if let Some(e) = { println!("{}", v[random(v.len() as u64) as usize]); tnu::io::output_error() } { return if e == -32 { 0 } else { 1 }; } } return st; }
    for i in 0..max.min(v.len()) { let j = i + random((v.len() - i) as u64) as usize; v.swap(i, j); out.push_str(&v[i]); out.push('\n'); }
    match o.val('o') { Some(f) => if let Err(e) = fs::write(f, out.as_bytes()) { st = err("shuf", f, e); }, None => print!("{}", out) }
    st
}

pub fn fmt(a: &[String]) -> i32 {
    let o = opts(a, "w"); let mut st = 0;
    let w = o.val('w').and_then(|x| x.parse().ok()).or_else(|| o.flags.iter().collect::<String>().parse().ok()).unwrap_or(75usize);
    let (mut cur, mut ind) = (String::new(), String::new());
    let flush = |cur: &mut String| { if !cur.is_empty() { println!("{}", cur); cur.clear(); } };
    for l in lines_of("fmt", &o.rest, &mut st) {
        let i: String = l.chars().take_while(|c| c.is_whitespace()).collect();
        if l.trim().is_empty() { flush(&mut cur); println!(); continue; }
        if i != ind { flush(&mut cur); ind = i; }
        for x in l.split_whitespace() { if cur.is_empty() { cur = format!("{}{}", ind, x); } else if cur.chars().count() + 1 + x.chars().count() > w { flush(&mut cur); cur = format!("{}{}", ind, x); } else { cur.push(' '); cur.push_str(x); } }
        if o.has('s') { flush(&mut cur); }
    }
    flush(&mut cur);
    st
}

pub fn join(a: &[String]) -> i32 {
    let o = opts(a, "12tavoej"); let mut st = 0;
    if o.rest.len() != 2 { eprintln!("usage: join [-1 n] [-2 n] [-t c] [-a n] [-v n] [-o list] [-e text] file1 file2"); return 1; }
    let sep = o.val('t').and_then(|t| t.chars().next());
    let key = |c: char| o.val(c).or(o.val('j')).and_then(|n| n.parse::<usize>().ok()).unwrap_or(1).max(1) - 1;
    let split = |l: &String| -> Vec<String> { match sep { Some(c) => l.split(c).map(String::from).collect(), None => l.split_whitespace().map(String::from).collect() } };
    let (x, y) = (lines_of("join", &o.rest[..1], &mut st).iter().map(split).collect::<Vec<_>>(), lines_of("join", &o.rest[1..], &mut st).iter().map(split).collect::<Vec<_>>());
    let (k1, k2) = (key('1'), key('2'));
    let vals = |c: char| -> Vec<&str> { o.vals.iter().filter(|v| v.0 == c).map(|v| v.1.as_str()).collect() };
    let (only, also, empty) = (vals('v'), vals('a'), o.val('e').unwrap_or(""));
    let d = sep.unwrap_or(' ').to_string();
    let show = |a: Option<&Vec<String>>, b: Option<&Vec<String>>| {
        let get = |r: Option<&Vec<String>>, i: usize| r.and_then(|r| r.get(i)).cloned().unwrap_or_else(|| empty.to_string());
        let k = a.and_then(|r| r.get(k1)).or(b.and_then(|r| r.get(k2))).cloned().unwrap_or_default();
        let f: Vec<String> = match o.val('o').filter(|l| *l != "auto") {
            Some(l) => l.split([',', ' ']).filter(|x| !x.is_empty()).map(|c| match c.split_once('.') { Some((n, f)) => get(if n == "1" { a } else { b }, f.parse::<usize>().unwrap_or(1).max(1) - 1), None => k.clone() }).collect(),
            None => core::iter::once(k.clone()).chain(a.iter().flat_map(|r| r.iter().enumerate().filter(|(i, _)| *i != k1).map(|(_, v)| v.clone()))).chain(b.iter().flat_map(|r| r.iter().enumerate().filter(|(i, _)| *i != k2).map(|(_, v)| v.clone()))).collect(),
        };
        println!("{}", f.join(&d));
    };
    let mut idx: BTreeMap<String, Vec<usize>> = BTreeMap::new();
    for (i, r) in y.iter().enumerate() { idx.entry(r.get(k2).cloned().unwrap_or_default()).or_default().push(i); }
    let mut used = vec![false; y.len()];
    for r in &x {
        match idx.get(&r.get(k1).cloned().unwrap_or_default()) {
            Some(v) => for i in v { used[*i] = true; if only.is_empty() { show(Some(r), Some(&y[*i])); } },
            None => if only.contains(&"1") || also.contains(&"1") { show(Some(r), None); },
        }
    }
    if only.contains(&"2") || also.contains(&"2") { for (i, r) in y.iter().enumerate() { if !used[i] { show(None, Some(r)); } } }
    st
}

pub fn column(a: &[String]) -> i32 {
    let o = opts(a, "scoN"); let mut st = 0;
    let ls: Vec<String> = lines_of("column", &o.rest, &mut st).into_iter().filter(|l| !l.trim().is_empty()).collect();
    if o.has('t') || o.lng("table") {
        let mut rows: Vec<Vec<String>> = ls.iter().map(|l| match o.val('s') { Some(s) => l.split(|c| s.contains(c)).map(String::from).collect(), None => l.split_whitespace().map(String::from).collect() }).collect();
        if let Some(n) = o.val('N') { rows.insert(0, n.split(',').map(String::from).collect()); }
        table(&rows); return st;
    }
    let width = o.val('c').and_then(|c| c.parse().ok()).unwrap_or(80usize);
    let w = (ls.iter().map(|l| l.chars().count()).max().unwrap_or(0) / 8 + 1) * 8;
    let n = (width / w).max(1); let h = ls.len().div_ceil(n);
    for r in 0..h { let mut l = String::new(); for c in 0..n { if let Some(x) = ls.get(c * h + r) { l.push_str(&format!("{:<w$}", x)); } } println!("{}", l.trim_end()); }
    st
}

pub fn factor(a: &[String]) -> i32 {
    let mut st = 0;
    let v: Vec<String> = if a.len() > 1 { a[1..].to_vec() } else { lines_of("factor", &[], &mut st).iter().flat_map(|l| l.split_whitespace().map(String::from).collect::<Vec<_>>()).collect() };
    for x in v {
        let Ok(mut n) = x.parse::<u64>() else { eprintln!("factor: '{}' is not a valid positive integer", x); st = 1; continue };
        print!("{}:", n); let mut p = 2;
        while p <= n / p { while n % p == 0 { print!(" {}", p); n /= p; } p += if p == 2 { 1 } else { 2 }; }
        if n > 1 { print!(" {}", n); } println!();
    }
    st
}

pub fn numfmt(a: &[String]) -> i32 {
    let o = opts(a, "d"); let mut st = 0;
    let get = |k: &str| o.long.iter().find_map(|l| l.strip_prefix(k)).unwrap_or("none");
    let (from, to) = (get("from="), get("to="));
    let field = o.long.iter().find_map(|l| l.strip_prefix("field=")).and_then(|f| f.parse::<usize>().ok()).unwrap_or(1).max(1) - 1;
    let num = |s: &str| -> Option<f64> {
        let e = s.find(|c: char| !(c.is_ascii_digit() || c == '.' || c == '-')).unwrap_or(s.len());
        let v: f64 = s[..e].parse().ok()?; let u = &s[e..];
        if u.is_empty() { return Some(v); }
        let p = "KMGTPE".find(u.chars().next()?.to_ascii_uppercase())? as i32 + 1;
        let b = match from { "si" => 1000.0, "iec" | "iec-i" => 1024.0, "auto" => if u.ends_with('i') { 1024.0 } else { 1000.0 }, _ => return None };
        Some(v * libm::pow(b, p as f64))
    };
    let show = |v: f64| -> String {
        let b = match to { "si" => 1000.0, "iec" | "iec-i" => 1024.0, _ => return format!("{}", v) };
        let (mut x, mut i) = (v, 0); while libm::fabs(x) >= b && i < 6 { x /= b; i += 1; }
        if i == 0 { return format!("{}", x); }
        let u = ["", if to == "si" { "k" } else { "K" }, "M", "G", "T", "P", "E"][i];
        let r = if libm::fabs(x) < 10.0 { format!("{:.1}", libm::ceil(x * 10.0 - 1e-9) / 10.0) } else { format!("{:.0}", libm::ceil(x - 1e-9)) };
        format!("{}{}{}", r, u, if to == "iec-i" { "i" } else { "" })
    };
    let ls = if o.rest.is_empty() { lines_of("numfmt", &[], &mut st) } else { o.rest.clone() };
    for l in ls {
        let mut f: Vec<String> = l.split_whitespace().map(String::from).collect();
        if let Some(x) = f.get_mut(field) { match num(x) { Some(v) => *x = show(v), None => { eprintln!("numfmt: invalid number: '{}'", x); st = 2; } } }
        println!("{}", f.join(" "));
    }
    st
}

pub fn tsort(a: &[String]) -> i32 {
    let mut st = 0; let o = opts(a, "");
    let w: Vec<String> = lines_of("tsort", &o.rest, &mut st).iter().flat_map(|l| l.split_whitespace().map(String::from).collect::<Vec<_>>()).collect();
    let mut names: Vec<&String> = Vec::new(); let mut after: BTreeMap<&String, Vec<&String>> = BTreeMap::new(); let mut n: BTreeMap<&String, usize> = BTreeMap::new();
    for p in w.chunks(2) { for x in p { if !names.contains(&x) { names.push(x); } n.entry(x).or_default(); } if p.len() == 2 && p[0] != p[1] { after.entry(&p[0]).or_default().push(&p[1]); *n.entry(&p[1]).or_default() += 1; } }
    while !names.is_empty() {
        let i = names.iter().position(|x| n[x] == 0).unwrap_or_else(|| { eprintln!("tsort: input contains a loop"); st = 1; 0 });
        let x = names.remove(i); println!("{}", x);
        for y in after.get(x).cloned().unwrap_or_default() { if let Some(c) = n.get_mut(y) { *c = c.saturating_sub(1); } }
    }
    st
}

pub fn base32(a: &[String]) -> i32 {
    const T: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";
    let o = opts(a, "w");
    let d = match o.rest.first().filter(|f| *f != "-") { Some(f) => match fs::read(f) { Ok(d) => d, Err(e) => return err("base32", f, e) }, None => Reader::new(0).read_all() };
    if o.has('d') || o.lng("decode") {
        let (mut acc, mut n, mut out) = (0u32, 0, Vec::new());
        for c in d.iter().filter(|c| !c.is_ascii_whitespace() && **c != b'=') { let Some(v) = T.iter().position(|t| t == c) else { eprintln!("base32: invalid input"); return 1 }; acc = acc << 5 | v as u32; n += 5; if n >= 8 { n -= 8; out.push((acc >> n) as u8); acc &= (1 << n) - 1; } }
        tnu::io::write_all(1, &out); return 0;
    }
    let mut s = String::new();
    for c in d.chunks(5) { let mut b = [0u8; 8]; b[3..3 + c.len()].copy_from_slice(c); let v = u64::from_be_bytes(b); let k = (c.len() * 8).div_ceil(5); for i in 0..8 { s.push(if i < k { T[(v >> (35 - 5 * i) & 31) as usize] as char } else { '=' }); } }
    let w = o.val('w').and_then(|w| w.parse().ok()).unwrap_or(76usize);
    if w == 0 { print!("{}", s); } else { for l in s.as_bytes().chunks(w) { println!("{}", core::str::from_utf8(l).unwrap_or("")); } }
    0
}

pub fn dir(a: &[String]) -> i32 { let mut v = a.to_vec(); v.insert(1, String::from(if a[0].ends_with("vdir") { "-l" } else { "-C" })); crate::files::ls(&v) }

// ---------------------------------------------------------------- system

pub fn lscpu(_: &[String]) -> i32 {
    let t = fs::read_to_string("/proc/cpuinfo").unwrap_or_default();
    let get = |k: &str| t.lines().find_map(|l| l.split_once(':').filter(|(n, _)| n.trim() == k).map(|(_, v)| v.trim().to_string())).unwrap_or_else(|| String::from("-"));
    let n = util::ncpus(); let cores: usize = get("cpu cores").parse().unwrap_or(n); let sib: usize = get("siblings").parse().unwrap_or(n);
    let mut r = vec![("Architecture", String::from("x86_64")), ("CPU op-mode(s)", String::from("32-bit, 64-bit")), ("Byte Order", String::from("Little Endian")), ("CPU(s)", n.to_string()), ("On-line CPU(s) list", if n > 1 { format!("0-{}", n - 1) } else { String::from("0") }),
        ("Vendor ID", get("vendor_id")), ("Model name", get("model name")), ("CPU family", get("cpu family")), ("Model", get("model")), ("Stepping", get("stepping")), ("Thread(s) per core", (sib / cores.max(1)).max(1).to_string()), ("Core(s) per socket", cores.to_string()), ("Socket(s)", (n / sib.max(1)).max(1).to_string()), ("CPU MHz", get("cpu MHz"))];
    if get("cache size") != "-" { r.push(("L3 cache", get("cache size"))); }
    r.push(("Flags", get("flags")));
    for (k, v) in r { println!("{:<24}{}", format!("{}:", k), v); }
    0
}

/// The CPUs this process may use (taskset), or all with --all.
pub fn nproc(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut b = [0u8; 128];
    let n = if !o.lng("all") && sc(204, 0, 128, b.as_mut_ptr() as u64) > 0 { b.iter().map(|x| x.count_ones() as usize).sum() } else { util::ncpus() };
    let less = o.long.iter().find_map(|l| l.strip_prefix("ignore=")).and_then(|x| x.parse::<usize>().ok()).unwrap_or(0);
    println!("{}", n.saturating_sub(less).max(1)); 0
}

pub fn lsmod(_: &[String]) -> i32 {
    println!("{:<24}{:>10}  Used by", "Module", "Size");
    for l in fs::read_to_string("/proc/modules").unwrap_or_default().lines() { let f: Vec<&str> = l.split_whitespace().collect(); if f.len() > 1 { println!("{:<24}{:>10}  0", f[0], f[1]); } }
    0
}

/// What a device holds: LABEL, UUID, TYPE
pub fn probe(d: &str) -> Vec<(&'static str, String)> {
    let Ok(f) = fs::File::open(d) else { return Vec::new() };
    let mut b = vec![0u8; 36864]; let mut n = 0;
    while n < b.len() { let k = sys::read(f.fd, &mut b[n..]); if k <= 0 { break; } n += k as usize; }
    if n < 4096 { return Vec::new(); }
    let text = |s: &[u8]| String::from_utf8_lossy(s).trim_end_matches(['\0', ' ']).to_string();
    let mut tags: Vec<(&str, String)> = Vec::new();
    if b[0x438] == 0x53 && b[0x439] == 0xef {
        let l = text(&b[0x478..0x488]); if !l.is_empty() { tags.push(("LABEL", l)); }
        let u = &b[0x468..0x478]; let h: String = u.iter().map(|x| format!("{:02x}", x)).collect();
        tags.push(("UUID", format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])));
        let (c, i) = (u32::from_le_bytes(b[0x45c..0x460].try_into().unwrap_or_default()), u32::from_le_bytes(b[0x460..0x464].try_into().unwrap_or_default()));
        tags.push(("TYPE", String::from(if i & 0x40 != 0 { "ext4" } else if c & 4 != 0 { "ext3" } else { "ext2" })));
    } else if &b[0x52..0x57] == b"FAT32" || &b[0x36..0x39] == b"FAT" {
        let q = if &b[0x52..0x57] == b"FAT32" { 0x43 } else { 0x27 };
        let l = text(&b[q + 4..q + 15]); if !l.is_empty() && l != "NO NAME" { tags.push(("LABEL", l)); }
        tags.push(("UUID", format!("{:02X}{:02X}-{:02X}{:02X}", b[q + 3], b[q + 2], b[q + 1], b[q]))); tags.push(("TYPE", String::from("vfat")));
    } else if &b[3..7] == b"NTFS" { tags.push(("UUID", b[0x48..0x50].iter().rev().map(|x| format!("{:02X}", x)).collect())); tags.push(("TYPE", String::from("ntfs")));
    } else if n > 32774 && &b[0x8001..0x8006] == b"CD001" { tags.push(("LABEL", text(&b[0x8028..0x8048]))); tags.push(("TYPE", String::from("iso9660")));
    } else if &b[..4] == b"hsqs" { tags.push(("TYPE", String::from("squashfs"))); } else if &b[4086..4096] == b"SWAPSPACE2" {
        let l = text(&b[1052..1068]); if !l.is_empty() { tags.push(("LABEL", l)); }
        let h: String = b[1036..1052].iter().map(|x| format!("{:02x}", x)).collect();
        tags.push(("UUID", format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])));
        tags.push(("TYPE", String::from("swap"))); } else if &b[..6] == b"LUKS\xba\xbe" { tags.push(("UUID", text(&b[168..208]))); tags.push(("TYPE", String::from("crypto_LUKS")));
    } else if &b[512..520] == b"LABELONE" && &b[536..544] == b"LVM2 001" {
        let u = text(&b[544..576]);
        if u.len() == 32 && u.is_ascii() { tags.push(("UUID", format!("{}-{}-{}-{}-{}-{}-{}", &u[..6], &u[6..10], &u[10..14], &u[14..18], &u[18..22], &u[22..26], &u[26..]))); }
        tags.push(("TYPE", String::from("LVM2_member")));
    }
    tags
}

pub fn blkid(a: &[String]) -> i32 {
    let o = opts(a, "sotLU");
    let devs: Vec<String> = if o.rest.is_empty() { fs::read_to_string("/proc/partitions").unwrap_or_default().lines().filter_map(|l| l.split_whitespace().nth(3)).filter(|n| *n != "name").map(|n| format!("/dev/{}", n)).collect() } else { o.rest.clone() };
    let mut found = false;
    for d in devs {
        let tags = probe(&d);
        if tags.is_empty() { continue; }
        let find = |k: &str| tags.iter().find(|t| t.0 == k).map(|t| t.1.clone());
        if let Some(u) = o.val('U') { if find("UUID").as_deref() == Some(u) { println!("{}", d); return 0; } continue; }
        if let Some(l) = o.val('L') { if find("LABEL").as_deref() == Some(l) { println!("{}", d); return 0; } continue; }
        found = true;
        let only: Vec<&str> = o.vals.iter().filter(|v| v.0 == 's').map(|v| v.1.as_str()).collect();
        let tags: Vec<_> = tags.into_iter().filter(|t| only.is_empty() || only.contains(&t.0)).collect();
        match o.val('o') { Some("value") => for t in tags { println!("{}", t.1); }, Some("export") => { println!("DEVNAME={}", d); for t in tags { println!("{}={}", t.0, t.1); } } _ => println!("{}:{}", d, tags.iter().map(|t| format!(" {}=\"{}\"", t.0, t.1)).collect::<String>()) }
    }
    if found { 0 } else { 2 }
}

pub fn vmstat(a: &[String]) -> i32 {
    let (every, count) = (a.get(1).and_then(|x| x.parse::<u64>().ok()), a.get(2).and_then(|x| x.parse::<u64>().ok()));
    let cpu = || -> Vec<u64> { fs::read_to_string("/proc/stat").unwrap_or_default().lines().next().unwrap_or("").split_whitespace().skip(1).map(|x| x.parse().unwrap_or(0)).collect() };
    println!("procs -----------memory---------- ---cpu---\n r  b     free    cache     used us sy id wa");
    let mut last = vec![0; 10]; let mut n = 0;
    loop {
        let c = cpu(); let d: Vec<u64> = (0..5).map(|i| c.get(i).copied().unwrap_or(0).saturating_sub(last.get(i).copied().unwrap_or(0))).collect(); let t: u64 = d.iter().sum::<u64>().max(1); last = c;
        let m = fs::read_to_string("/proc/meminfo").unwrap_or_default(); let g = |k: &str| m.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
        let run = fs::read_to_string("/proc/loadavg").unwrap_or_default().split_whitespace().nth(3).and_then(|x| x.split('/').next()).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
        println!("{:2} {:2} {:8} {:8} {:8} {:2} {:2} {:2} {:2}", run, 0, g("MemFree:"), g("Cached:"), g("MemTotal:") - g("MemFree:"), (d[0] + d[1]) * 100 / t, d[2] * 100 / t, d[3] * 100 / t, d[4] * 100 / t);
        n += 1; let Some(e) = every else { return 0 }; if count.is_some_and(|c| n >= c) { return 0; }
        tnu::io::flush(); sys::sleep_ms(e * 1000);
    }
}

pub fn logger(a: &[String]) -> i32 {
    let o = opts(a, "tpf"); let mut st = 0;
    let tag = o.val('t').map(String::from).unwrap_or_else(|| users::name_of(sys::getuid()));
    let ls = if o.rest.is_empty() { lines_of("logger", &o.val('f').map(|f| vec![f.to_string()]).unwrap_or_default(), &mut st) } else { vec![o.rest.join(" ")] };
    for l in ls { sys::klog(&format!("{}: {}", tag, l)); if o.has('s') { eprintln!("{}: {}", tag, l); } }
    st
}

pub fn hwclock(_: &[String]) -> i32 { println!("{}", stamp(time::now(), 0)); 0 }
pub fn chvt(a: &[String]) -> i32 { let Some(n) = a.get(1).and_then(|x| x.parse::<u64>().ok()) else { eprintln!("usage: chvt number"); return 1 }; let f = sys::open("/dev/tty0", sys::O_RDWR, 0); let r = if f < 0 { f } else { sys::ioctl(f as i32, 0x5606, n) }; if r < 0 { err("chvt", &a[1], r) } else { 0 } }
pub fn locale(a: &[String]) -> i32 {
    if a.get(1).is_some_and(|x| x == "-a") { println!("C\nC.UTF-8\nPOSIX"); return 0; }
    if a.get(1).is_some_and(|x| x == "charmap") { println!("UTF-8"); return 0; }
    let l = env::var("LC_ALL").filter(|s| !s.is_empty()); let lang = env::var("LANG").unwrap_or_default();
    println!("LANG={}", lang);
    for k in ["CTYPE", "NUMERIC", "TIME", "COLLATE", "MONETARY", "MESSAGES"] { let n = format!("LC_{}", k); match (&l, env::var(&n).filter(|s| !s.is_empty())) { (None, Some(v)) => println!("{}={}", n, v), (Some(v), _) => println!("{}=\"{}\"", n, v), _ => println!("{}=\"{}\"", n, if lang.is_empty() { "C" } else { &lang }) } }
    println!("LC_ALL={}", l.unwrap_or_default()); 0
}

pub fn tput(a: &[String]) -> i32 {
    let n = a.get(2).cloned().unwrap_or_default();
    let ansi = |b: &str| { print!("\x1b[{}m", b); 0 };
    let size = || { let mut w = [0u16; 4]; for fd in [2, 1, 0] { if sys::ioctl(fd, 0x5413, w.as_mut_ptr() as u64) >= 0 && w[0] > 0 { return (w[0], w[1]); } } (24, 80) };
    match a.get(1).map(|s| s.as_str()).unwrap_or("") {
        "cols" => { println!("{}", size().1); 0 } "lines" => { println!("{}", size().0); 0 } "colors" => { println!("256"); 0 }
        "bold" => ansi("1"), "dim" => ansi("2"), "sitm" => ansi("3"), "smul" => ansi("4"), "rmul" => ansi("24"), "rev" | "smso" => ansi("7"), "rmso" => ansi("27"), "sgr0" => ansi("0"), "op" => ansi("39;49"),
        "setaf" => { let v: u32 = n.parse().unwrap_or(7); ansi(&if v < 8 { format!("3{}", v) } else { format!("38;5;{}", v) }) } "setab" => { let v: u32 = n.parse().unwrap_or(0); ansi(&if v < 8 { format!("4{}", v) } else { format!("48;5;{}", v) }) }
        "clear" => { print!("\x1b[H\x1b[2J"); 0 } "el" => { print!("\x1b[K"); 0 } "ed" => { print!("\x1b[J"); 0 } "civis" => { print!("\x1b[?25l"); 0 } "cnorm" => { print!("\x1b[?25h"); 0 } "smcup" => { print!("\x1b[?1049h"); 0 } "rmcup" => { print!("\x1b[?1049l"); 0 } "sc" => { print!("\x1b7"); 0 } "rc" => { print!("\x1b8"); 0 }
        "cup" => { print!("\x1b[{};{}H", n.parse::<u32>().unwrap_or(0) + 1, a.get(3).and_then(|x| x.parse::<u32>().ok()).unwrap_or(0) + 1); 0 } "cuu1" => { print!("\x1b[A"); 0 } "cr" => { print!("\r"); 0 } "init" | "reset" => { print!("\x1bc"); 0 }
        "" => { eprintln!("usage: tput capability [parameter...]"); 2 } x => { eprintln!("tput: unknown terminfo capability '{}'", x); 4 }
    }
}

// ---------------------------------------------------------------- network

/// wget in terms of curl(1), which the base system has.
pub fn wget(a: &[String]) -> i32 {
    let (mut c, mut urls, mut out, mut dir, mut i, mut quiet, mut cont) = (vec![String::from("curl"), String::from("-fL")], Vec::new(), None::<String>, None::<String>, 1, false, false);
    while i < a.len() {
        let (k, v) = match a[i].split_once('=') { Some((k, v)) if k.starts_with("--") => (k.to_string(), Some(v.to_string())), _ => (a[i].clone(), None) };
        let mut val = |i: &mut usize| v.clone().unwrap_or_else(|| { *i += 1; a.get(*i).cloned().unwrap_or_default() });
        let mut add = |o: &str, v: String| { c.push(o.to_string()); c.push(v); };
        match k.as_str() {
            "-O" | "--output-document" => out = Some(val(&mut i)), "-P" | "--directory-prefix" => dir = Some(val(&mut i)), "-q" | "--quiet" | "-nv" | "--no-verbose" => quiet = true, "-c" | "--continue" => cont = true,
            "-qO-" | "-O-" => { quiet |= k.starts_with("-q"); out = Some(String::from("-")); } "-qO" => { quiet = true; out = Some(val(&mut i)); }
            "-U" | "--user-agent" => add("-A", val(&mut i)), "--header" => add("-H", val(&mut i)), "--post-data" => add("--data-raw", val(&mut i)), "-T" | "--timeout" => add("--connect-timeout", val(&mut i)), "-t" | "--tries" => { let n = val(&mut i).parse::<u32>().unwrap_or(3); add("--retry", n.saturating_sub(1).to_string()) }
            "--no-check-certificate" => c.push(String::from("-k")), "-4" | "-6" => c.push(k.clone()), "-S" | "--server-response" => c.push(String::from("-v")),
            x if x.starts_with("-O") => out = Some(x[2..].to_string()), x if x.starts_with('-') && x.len() > 1 => {} x => urls.push(x.to_string()),
        }
        i += 1;
    }
    if urls.is_empty() { eprintln!("usage: wget [-cq] [-O file] [-P directory] [--header=line] url..."); return 1; }
    c.push(String::from(if quiet { "-sS" } else { "-#" }));
    if cont { c.push(String::from("-C")); c.push(String::from("-")); }
    if let Some(d) = &dir { let _ = fs::mkdir_p(d, 0o755); }
    let mut st = 0;
    for u in urls {
        let mut c = c.clone();
        let name = u.split(['?', '#']).next().unwrap_or("").split("://").last().unwrap_or("").split_once('/').map_or("", |(_, p)| p.rsplit('/').next().unwrap_or(""));
        let f = out.clone().unwrap_or_else(|| { let n = if name.is_empty() { "index.html" } else { name }; match &dir { Some(d) => fs::join(d, n), None => n.to_string() } });
        if !quiet && f != "-" { eprintln!("Saving to: '{}'", f); }
        if f != "-" { c.push(String::from("-o")); c.push(f); }
        c.push(u);
        let r = process::run(&process::args_of(&c)); if r != 0 { st = match r { 6 | 7 | 28 => 4, 22 => 8, 35 | 60 => 5, _ => 1 }; }
    }
    st
}

fn cidr(s: &str) -> Option<([u8; 4], u8)> { if s == "default" { return Some(([0; 4], 0)); } let (a, p) = s.split_once('/').map(|(a, p)| (a, p.parse().ok())).unwrap_or((s, Some(32))); Some((net::parse4(a)?, p.filter(|p| *p <= 32)?)) }

/// ip(8) for what scripts do most: address, link and route.
pub fn ip(a: &[String]) -> i32 {
    let v: Vec<&str> = a[1..].iter().map(|s| s.as_str()).skip_while(|s| s.starts_with('-') && !s.is_empty()).collect();
    let brief = a.iter().any(|x| x == "-br" || x == "-brief"); let v6 = a.iter().any(|x| x == "-6");
    let dev = v.iter().position(|x| *x == "dev").and_then(|i| v.get(i + 1)).copied();
    let after = |k: &str| v.iter().position(|x| *x == k).and_then(|i| v.get(i + 1)).copied();
    let fail = |r: i64| if r < 0 { eprintln!("RTNETLINK answers: {}", sys::strerror(r)); 2 } else { 0 };
    let is = |x: Option<&&str>, full: &str| x.is_some_and(|x| !x.is_empty() && full.starts_with(*x));
    let obj = v.first(); let verb = v.get(1).copied().unwrap_or("show");
    let show = "show".starts_with(verb) || "list".starts_with(verb) || verb == "dev";
    if is(obj, "address") || is(obj, "link") {
        let link = is(obj, "link");
        if show {
            let only = dev.or(v.get(2).copied().filter(|x| *x != "dev" && *x != "up"));
            let six = fs::read_to_string("/proc/net/if_inet6").unwrap_or_default();
            let mut any = false;
            for (n, name) in net::interfaces().iter().enumerate() {
                if only.is_some_and(|o| o != name) { continue; }
                let Some(x) = net::ifinfo(name) else { continue }; any = true;
                let mac = x.mac.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(":");
                let up = if x.flags & 1 == 0 { "DOWN" } else if x.flags & 8 != 0 { "UNKNOWN" } else if x.flags & 0x40 != 0 { "UP" } else { "NO-CARRIER" };
                let p4 = x.addr.map(|a| format!("{}.{}.{}.{}/{}", a[0], a[1], a[2], a[3], u32::from_be_bytes(x.mask).count_ones()));
                let p6: Vec<(String, &str)> = six.lines().filter_map(|l| { let f: Vec<&str> = l.split_whitespace().collect(); if f.len() < 6 || f[5] != name { return None; } let mut b = [0u8; 16]; for i in 0..16 { b[i] = u8::from_str_radix(f[0].get(i * 2..i * 2 + 2)?, 16).ok()?; } Some((format!("{}/{}", net::fmt6(&b), u8::from_str_radix(f[2], 16).ok()?), match f[3] { "20" => "link", "10" => "host", _ => "global" })) }).collect();
                if brief { let mut l = format!("{:<16} {:<14} ", name, up); if link { l.push_str(&mac); } else { l.push_str(&p4.into_iter().chain(p6.into_iter().map(|p| p.0)).collect::<Vec<_>>().join(" ")); } println!("{}", l); continue; }
                let fl: Vec<&str> = [(1, "UP"), (2, "BROADCAST"), (8, "LOOPBACK"), (0x40, "RUNNING"), (0x1000, "MULTICAST")].iter().filter(|f| x.flags & f.0 != 0).map(|f| f.1).collect();
                println!("{}: {}: <{}> mtu {} state {}", n + 1, name, fl.join(","), x.mtu, up);
                println!("    link/{} {} brd {}", if x.flags & 8 != 0 { "loopback" } else { "ether" }, mac, if x.flags & 8 != 0 { "00:00:00:00:00:00" } else { "ff:ff:ff:ff:ff:ff" });
                if link { continue; }
                if let (Some(p), false) = (p4, v6) { println!("    inet {}{} scope {} {}", p, if x.flags & 8 != 0 { String::new() } else { format!(" brd {}.{}.{}.{}", x.bcast[0], x.bcast[1], x.bcast[2], x.bcast[3]) }, if x.flags & 8 != 0 { "host" } else { "global" }, name); }
                for (p, s) in p6 { println!("    inet6 {} scope {}", p, s); }
            }
            if !any { if let Some(o) = only { eprintln!("Device \"{}\" does not exist.", o); return 1; } }
            return 0;
        }
        if link && verb == "set" {
            let Some(d) = dev.or(v.get(2).copied()) else { eprintln!("ip link set: a device is needed"); return 1 };
            let mut r = 0;
            if v.contains(&"up") { r = net::set_flags(d, 1, 0); } if v.contains(&"down") { r = net::set_flags(d, 0, 1); }
            if let Some(m) = after("mtu").and_then(|m| m.parse::<u32>().ok()) { let mut q = net::ifreq(d); q[16..20].copy_from_slice(&m.to_le_bytes()); r = net::ifioctl(0x8922, &mut q); }
            return fail(r);
        }
        if !link && ["add", "del", "delete", "replace", "flush"].contains(&verb) {
            let Some(d) = dev else { eprintln!("Not enough information: \"dev\" argument is required."); return 1 };
            if verb == "flush" { return fail(net::ifinfo(d).and_then(|i| i.addr).map(|x| net::del_addr(d, x)).unwrap_or(0)); }
            let Some((x, p)) = v.get(2).and_then(|x| cidr(x)) else { eprintln!("Error: an IPv4 prefix is expected (address/length)."); return 1 };
            return fail(if verb.starts_with("del") { net::del_addr(d, x) } else { net::set_addr(d, x, p) });
        }
    } else if is(obj, "route") {
        if show {
            for l in fs::read_to_string("/proc/net/route").unwrap_or_default().lines().skip(1) {
                let f: Vec<&str> = l.split_whitespace().collect(); if f.len() < 8 { continue; }
                let h = |s: &str| u32::from_str_radix(s, 16).unwrap_or(0).to_le_bytes(); let (d, g, m) = (h(f[1]), h(f[2]), u32::from_le_bytes(h(f[7])).count_ones());
                let mut s = if d == [0; 4] && m == 0 { String::from("default") } else { format!("{}.{}.{}.{}/{}", d[0], d[1], d[2], d[3], m) };
                if g != [0; 4] { s.push_str(&format!(" via {}.{}.{}.{}", g[0], g[1], g[2], g[3])); } s.push_str(&format!(" dev {}", f[0])); if f[6] != "0" { s.push_str(&format!(" metric {}", f[6])); }
                println!("{}", s);
            }
            return 0;
        }
        if ["add", "del", "delete", "replace"].contains(&verb) {
            let Some((d, p)) = v.get(2).and_then(|x| cidr(x)) else { eprintln!("Error: an IPv4 prefix or \"default\" is expected."); return 1 };
            let gw = after("via").and_then(net::parse4); let m = after("metric").and_then(|m| m.parse().ok()).unwrap_or(0);
            if verb == "replace" { net::route_change(false, d, p, None, None, m); }
            return fail(net::route_change(!verb.starts_with("del"), d, p, gw, dev, m));
        }
    } else if is(obj, "neighbour") || is(obj, "neighbor") {
        for l in fs::read_to_string("/proc/net/arp").unwrap_or_default().lines().skip(1) { let f: Vec<&str> = l.split_whitespace().collect(); if f.len() >= 6 { println!("{} dev {} lladdr {} REACHABLE", f[0], f[5], f[3]); } }
        return 0;
    }
    eprintln!("usage: ip [-br] [-6] address|link|route|neighbour [show]\n       ip address add|del ADDRESS/LENGTH dev NAME\n       ip link set NAME up|down|mtu N\n       ip route add|del PREFIX|default [via ADDRESS] [dev NAME] [metric N]");
    1
}

pub fn ss(a: &[String]) -> i32 { let mut v = a.to_vec(); v[0] = String::from("netstat"); if v.len() == 1 { v.push(String::from("-t")); } exec("ss", &v) }
