//! FreeTNU coreutils — multi-call binary. Each utility is reached through a
//! hard link named after it (/bin/ls, /bin/cat, ...), or `coreutils <cmd>`.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::io::Reader;
use tnu::{env, fs, process, sys, term, time, users, util};

extern crate alloc;

mod awk;
mod copy;
mod extra;
mod files;
mod compare;
mod mount;
mod swap;
mod tar;
mod find;
mod misc;
mod sed;
mod text;
use misc::*;
use text::*;

tnu::entry!(main);

type Util = fn(&[String]) -> i32;

const UTILS: &[(&str, Util)] = &[
    ("arch", arch), ("base64", files::base64), ("basename", basename), ("cal", cal), ("cat", files::cat), ("chmod", files::chmod),
    ("chown", files::chown), ("clear", clear), ("cmp", compare::cmp), ("cp", copy::cp), ("cut", cut), ("date", files::date), ("dd", dd), ("df", files::df),
    ("diff", compare::diff), ("dirname", dirname), ("dmesg", dmesg), ("du", files::du), ("echo", echo), ("env", envcmd),
    ("expr", expr), ("false", |_| 1), ("fetch", fetch), ("file", compare::file), ("find", find::main), ("free", free), ("grep", grep),
    ("groups", groups), ("head", head), ("hexdump", compare::hexdump), ("hd", compare::hexdump), ("hostname", hostname), ("id", id), ("kill", kill),
    ("killall", killall), ("less", more), ("ln", copy::ln), ("loadkeys", loadkeys), ("kbdmap", kbdmap), ("tzsetup", tzsetup), ("getfattr", getfattr), ("setfattr", setfattr), ("getfacl", getfacl), ("setfacl", setfacl), ("logname", whoami), ("ls", files::ls),
    ("lsblk", lsblk), ("pgrep", pgrep), ("pkill", pgrep), ("egrep", grep), ("lspci", lspci), ("mkdir", files::mkdir), ("mktemp", mktemp), ("more", more), ("mount", mount::mount), ("mkswap", swap::mkswap), ("swapon", swap::swapon), ("cryptdisks", swap::cryptdisks), ("swapoff", swap::swapoff),
    ("mv", copy::mv), ("nl", compare::nl), ("nproc", extra::nproc), ("printenv", printenv), ("printf", printf),
    ("ps", ps), ("pwd", |_| { println!("{}", sys::getcwd()); 0 }), ("readlink", readlink), ("realpath", realpath),
    ("reset", |_| { print!("\x1bc"); term::cooked(); 0 }), ("rev", rev), ("rm", files::rm), ("rmdir", files::rmdir), ("seq", seq),
    ("sha256sum", sums), ("sha1sum", sums), ("sha512sum", sums), ("md5sum", sums), ("cksum", cksum), ("od", od),
    ("sed", sed::main), ("awk", awk::main), ("fgrep", grep), ("paste", paste), ("comm", comm), ("fold", fold), ("tac", tac), ("expand", expand), ("unexpand", expand), ("strings", strings), ("split", split),
    ("timeout", timeout), ("nohup", nohup), ("nologin", |_| { println!("This account is not available."); 1 }), ("nice", nice), ("install", install), ("truncate", truncate), ("mkfifo", mkfifo), ("getconf", getconf), ("sleep", sleep), ("sort", sort), ("stat", extra::stat), ("stty", stty), ("sysctl", sysctl), ("sync", |_| { tnu::sys::sync(); 0 }), ("ktrace", ktrace),
    ("tail", tail), ("tar", tar::tar), ("tee", tee), ("test", test), ("[", test), ("top", top), ("touch", files::touch),
    ("tr", tr), ("true", |_| 0), ("tty", |_| { match sys::readlink("/proc/self/fd/0") { Ok(p) if p.starts_with("/dev/") => { println!("{}", if p == "/dev/console" { "/dev/tty1" } else { &p }); 0 } _ => { println!("not a tty"); 1 } } }), ("umount", mount::umount),
    ("uname", uname), ("uniq", uniq), ("uptime", uptime), ("users", whoami), ("watch", watch), ("wc", wc),
    ("which", which), ("who", who), ("whoami", whoami), ("xargs", xargs), ("xxd", compare::xxd), ("yes", yes),
    ("gzip", extra::gzip), ("gunzip", extra::gzip), ("zcat", extra::gzip), ("setsid", extra::setsid), ("flock", extra::flock), ("chroot", extra::chroot), ("pidof", extra::pidof), ("renice", extra::renice), ("taskset", extra::taskset), ("ionice", extra::ionice), ("chrt", extra::ionice), ("stdbuf", extra::ionice), ("getent", extra::getent), ("getopt", extra::getopt), ("chgrp", files::chown), ("mknod", extra::mknod), ("link", extra::link), ("unlink", extra::unlink), ("mountpoint", extra::mountpoint), ("findmnt", extra::findmnt), ("shuf", extra::shuf), ("fmt", extra::fmt), ("join", extra::join), ("column", extra::column), ("factor", extra::factor), ("numfmt", extra::numfmt), ("tsort", extra::tsort), ("base32", extra::base32), ("dir", extra::dir), ("vdir", extra::dir), ("lscpu", extra::lscpu), ("lsmod", extra::lsmod), ("blkid", extra::blkid), ("vmstat", extra::vmstat), ("logger", extra::logger), ("hwclock", extra::hwclock), ("chvt", extra::chvt), ("locale", extra::locale), ("tput", extra::tput), ("wget", extra::wget), ("ip", extra::ip), ("ss", extra::ss),
    ("man", tnu::man::man), ("apropos", tnu::man::apropos), ("whatis", tnu::man::whatis),
];

fn main() -> i32 {
    let mut args = env::args();
    let mut name = fs::basename(&args[0]).to_string();
    if name == "coreutils" {
        if args.len() < 2 || args[1] == "--list" || args[1] == "--help" {
            println!("FreeTNU coreutils 0.1.0 — multi-call binary\n\nUtilities:");
            let names: Vec<&str> = UTILS.iter().map(|u| u.0).collect();
            for chunk in names.chunks(10) { println!("  {}", chunk.join(" ")); }
            return 0;
        }
        args.remove(0);
        name = args[0].clone();
    }
    match UTILS.iter().find(|u| u.0 == name) {
        Some((_, f)) => f(&args),
        None => { eprintln!("coreutils: {}: unknown utility", name); 127 }
    }
}

// --------------------------------------------------------------- helpers

struct Opts { flags: Vec<char>, long: Vec<String>, rest: Vec<String>, vals: Vec<(char, String)> }

/// Parse short flags (clustered), `--long`, and flags that take a value.
fn opts(args: &[String], with_val: &str) -> Opts {
    let mut o = Opts { flags: Vec::new(), long: Vec::new(), rest: Vec::new(), vals: Vec::new() };
    let mut i = 1;
    let mut done = false;
    while i < args.len() {
        let a = &args[i];
        if done || a == "-" || !a.starts_with('-') || (a.len() > 1 && a[1..].chars().next().map_or(false, |c| c.is_ascii_digit()) && with_val.contains('#')) {
            o.rest.push(a.clone());
        } else if a == "--" { done = true; }
        else if let Some(l) = a.strip_prefix("--") { o.long.push(l.to_string()); }
        else {
            let cs: Vec<char> = a[1..].chars().collect();
            let mut j = 0;
            while j < cs.len() {
                let c = cs[j];
                if with_val.contains(c) {
                    let v: String = if j + 1 < cs.len() { cs[j + 1..].iter().collect() } else { i += 1; args.get(i).cloned().unwrap_or_default() };
                    o.vals.push((c, v));
                    break;
                }
                o.flags.push(c);
                j += 1;
            }
        }
        i += 1;
    }
    o
}
impl Opts {
    fn has(&self, c: char) -> bool { self.flags.contains(&c) }
    fn val(&self, c: char) -> Option<&str> { self.vals.iter().rev().find(|v| v.0 == c).map(|v| v.1.as_str()) }
    fn lng(&self, s: &str) -> bool { self.long.iter().any(|l| l == s) }
}

// ------------------------------------------------------------ sysctl

const SYSCTL_USAGE: &str = "Usage: sysctl [-neqw] KEY[=VALUE]...   show or set kernel settings
       sysctl [-ne] -a                  show all of them
       sysctl [-eq] -p [FILE]...        apply FILE (default /etc/sysctl.conf)
       sysctl [-eq] --system            apply /etc/sysctl.d/*.conf, then /etc/sysctl.conf

  -n  values only    -e  ignore unknown keys    -q  do not print what is set";

struct Sysctl { bare: bool, skip: bool, quiet: bool }

impl Sysctl {
    /// "net.core.somaxconn" (or net/core/somaxconn) below /proc/sys. Names
    /// come from configuration files: they must not lead out of there.
    fn path(key: &str) -> Option<String> {
        let k = match key.find(|c| c == '.' || c == '/') { Some(i) if key.as_bytes()[i] == b'/' => key.to_string(), _ => key.replace('.', "/") };
        if k.is_empty() || k.split('/').any(|c| c.is_empty() || c == "." || c == "..") { return None; }
        Some(format!("/proc/sys/{}", k))
    }

    fn missing(&self, key: &str) -> i32 {
        if self.skip { return 0; }
        eprintln!("sysctl: {}: no such setting", key);
        1
    }

    fn show(&self, key: &str) -> i32 {
        let Some(p) = Self::path(key).filter(|p| fs::exists(p)) else { return self.missing(key) };
        if fs::is_dir(&p) { return self.walk(&p); }
        match fs::read_to_string(&p) {
            Ok(v) => { self.print(&p, &v); 0 }
            Err(e) => err("sysctl", key, e),
        }
    }

    fn print(&self, path: &str, v: &str) {
        let key = path["/proc/sys/".len()..].replace('/', ".");
        for l in v.trim_end().split('\n') { if self.bare { println!("{}", l); } else { println!("{} = {}", key, l); } }
    }

    fn walk(&self, dir: &str) -> i32 {
        let mut names = match fs::read_dir(dir) { Ok(v) => v, Err(e) => return err("sysctl", dir, e) };
        names.sort_by(|a, b| a.name.cmp(&b.name));
        let mut rc = 0;
        for e in names {
            let p = fs::join(dir, &e.name);
            if fs::is_dir(&p) { rc |= self.walk(&p); continue; }
            match fs::read_to_string(&p) { Ok(v) => self.print(&p, &v), Err(x) => rc |= err("sysctl", &p, x) }
        }
        rc
    }

    fn set(&self, key: &str, val: &str) -> i32 {
        let Some(p) = Self::path(key).filter(|p| fs::exists(p) && !fs::is_dir(p)) else { return self.missing(key) };
        let fd = sys::open(&p, sys::O_WRONLY, 0);
        if fd < 0 { return err("sysctl", key, fd); }
        // one write: the kernel takes the value whole or refuses it
        let r = sys::write(fd as i32, format!("{}\n", val).as_bytes());
        sys::close(fd as i32);
        if r < 0 { eprintln!("sysctl: {} = {}: {}", key, val, sys::strerror(r)); return 1; }
        if !self.quiet { if self.bare { println!("{}", val); } else { println!("{} = {}", key.replace('/', "."), val); } }
        0
    }

    /// `key = value` lines, comments with # or ;. A leading '-' means the
    /// setting may fail. A bad line does not keep the others from working.
    fn apply(&self, file: &str) -> i32 {
        let text = match input(Some(&file.to_string())) { Ok(t) => t, Err(e) => return err("sysctl", file, e) };
        let mut rc = 0;
        for (i, l) in String::from_utf8_lossy(&text).lines().enumerate() {
            let l = l.trim();
            if l.is_empty() || l.starts_with('#') || l.starts_with(';') { continue; }
            let (l, may_fail) = match l.strip_prefix('-') { Some(r) => (r.trim_start(), true), None => (l, false) };
            let Some((k, v)) = l.split_once('=') else { eprintln!("sysctl: {}: line {}: expected key = value", file, i + 1); rc = 1; continue };
            let r = self.set(k.trim(), v.trim());
            if !may_fail { rc |= r; }
        }
        rc
    }
}

fn sysctl(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.long.iter().any(|l| l == "help") || o.flags.contains(&'h') { println!("{}", SYSCTL_USAGE); return 0; }
    if o.long.iter().any(|l| l != "system") || o.flags.iter().any(|f| !"aenpqw".contains(*f)) || (a.len() < 2) { eprintln!("{}", SYSCTL_USAGE); return 2; }
    let has = |c: char| o.flags.contains(&c);
    let s = Sysctl { bare: has('n'), skip: has('e'), quiet: has('q') };
    let mut rc = 0;
    if !o.long.is_empty() {
        let mut files: Vec<String> = fs::read_dir("/etc/sysctl.d").unwrap_or_default().into_iter().map(|e| e.name).filter(|n| n.ends_with(".conf") && !n.starts_with('.')).map(|n| format!("/etc/sysctl.d/{}", n)).collect();
        files.sort();
        if fs::exists("/etc/sysctl.conf") { files.push("/etc/sysctl.conf".to_string()); }
        for f in files {
            if !s.quiet { println!("* Applying {} ...", f); }
            rc |= s.apply(&f);
        }
    } else if has('p') {
        let files = if o.rest.is_empty() { vec!["/etc/sysctl.conf".to_string()] } else { o.rest.clone() };
        for f in files { rc |= s.apply(&f); }
    } else if has('a') { rc = s.walk("/proc/sys"); }
    else {
        for r in &o.rest {
            rc |= match r.split_once('=') {
                Some((k, v)) => s.set(k.trim(), v.trim()),
                None if has('w') => { eprintln!("sysctl: {}: expected KEY=VALUE", r); 1 }
                None => s.show(r),
            };
        }
    }
    rc
}

fn err(cmd: &str, what: &str, e: i64) -> i32 { eprintln!("{}: {}: {}", cmd, what, sys::strerror(e)); 1 }

/// Read all bytes of a file or stdin ("-" or none).
fn input(path: Option<&String>) -> Result<Vec<u8>, i64> {
    match path.map(|s| s.as_str()) {
        None | Some("-") => Ok(Reader::new(0).read_all()),
        Some(p) => { if fs::is_dir(p) { return Err(-21); } fs::read(p) }
    }
}
fn lines_of(data: &[u8]) -> Vec<String> { String::from_utf8_lossy(data).lines().map(String::from).collect() }
fn for_inputs(cmd: &str, files: &[String], mut f: impl FnMut(&str, Vec<u8>)) -> i32 {
    let mut st = 0;
    if files.is_empty() { match input(None) { Ok(d) => f("-", d), Err(e) => st = err(cmd, "-", e) } }
    for p in files { match input(Some(p)) { Ok(d) => f(p, d), Err(e) => st = err(cmd, p, e) } }
    st
}

// ----------------------------------------------------------------- files

// ------------------------------------------------------------------ text

fn echo(a: &[String]) -> i32 {
    let mut nl = true; let mut esc = false; let mut i = 1;
    while i < a.len() && (a[i] == "-n" || a[i] == "-e" || a[i] == "-ne" || a[i] == "-en") { if a[i].contains('n') { nl = false; } if a[i].contains('e') { esc = true; } i += 1; }
    let s = a[i..].join(" ");
    print!("{}", if esc { unescape(&s) } else { s });
    if nl { println!(); }
    0
}

fn unescape(s: &str) -> String {
    let mut o = String::new(); let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' { o.push(c); continue; }
        match it.next() { Some('n') => o.push('\n'), Some('t') => o.push('\t'), Some('e') => o.push('\x1b'), Some('\\') => o.push('\\'), Some('r') => o.push('\r'), Some('a') => o.push('\x07'), Some(x) => { o.push('\\'); o.push(x); } None => o.push('\\') }
    }
    o
}

fn printf(a: &[String]) -> i32 {
    if a.len() < 2 { eprintln!("printf: missing operand"); return 2; }
    let (s, errs) = tnu::posix::printf(&a[1], &a[2..]);
    print!("{}", s);
    for e in &errs { eprintln!("printf: {}", e); }
    !errs.is_empty() as i32
}

/// pgrep / pkill [-SIGNAL] [-x] [-f] [-l] [-u USER] PATTERN: processes by name (or command line)
fn pgrep(a: &[String]) -> i32 {
    let kill = fs::basename(&a[0]) == "pkill";
    let mut sig = 15;
    let mut args: Vec<String> = Vec::new();
    for x in a.iter() {
        // -9, -USR1, -SIGHUP (small letters are options)
        if kill && x.len() > 1 && x.starts_with('-') && !x[1..].contains(|c: char| c.is_ascii_lowercase()) {
            if let Some(n) = tnu::posix::signal_number(&x[1..]) { sig = n; continue; }
        }
        args.push(x.clone());
    }
    let o = opts(&args, "u");
    let (exact, full, long) = (o.has('x'), o.has('f'), o.has('l'));
    let Some(pat) = o.rest.first() else { eprintln!("Usage: {} [-xfl] [-u USER] PATTERN", if kill { "pkill [-SIGNAL]" } else { "pgrep" }); return 2 };
    let re = match tnu::regex::Regex::new(pat, true, false) { Ok(r) => r, Err(e) => { eprintln!("pgrep: {}", e); return 2; } };
    let uid: Option<u32> = o.val('u').map(|u| u.parse().ok().or_else(|| tnu::users::by_name(u).map(|x| x.uid)).unwrap_or(u32::MAX));
    let me = sys::getpid() as u32;
    let mut found = false;
    for e in fs::read_dir("/proc").unwrap_or_default() {
        let Ok(pid) = e.name.parse::<u32>() else { continue };
        if pid == me { continue; }
        let status = fs::read_to_string(&format!("/proc/{}/status", pid)).unwrap_or_default();
        let name = status.lines().find_map(|l| l.strip_prefix("Name:")).map(|v| v.trim().to_string()).unwrap_or_default();
        if let Some(u) = uid {
            let pu = status.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse::<u32>().ok());
            if pu != Some(u) { continue; }
        }
        let cmd = if full { fs::read_to_string(&format!("/proc/{}/cmdline", pid)).unwrap_or_default().replace('\0', " ").trim().to_string() } else { name.clone() };
        let hit = if exact { re.full_match(&cmd) } else { re.is_match(&cmd) };
        if !hit { continue; }
        found = true;
        if kill { sys::kill(pid as i32, sig); } else if long { println!("{} {}", pid, cmd); } else { println!("{}", pid); }
    }
    if found { 0 } else { 1 }
}

fn rev(a: &[String]) -> i32 { let o = opts(a, ""); for_inputs("rev", &o.rest, |_, d| for l in String::from_utf8_lossy(&d).lines() { println!("{}", l.chars().rev().collect::<String>()); }) }

/// The SHA-256 of a file ("-" = standard input), streamed in 1 MiB blocks
fn sha256_file(f: &str, buf: &mut [u8]) -> Result<String, i64> {
    let fd = if f == "-" { 0 } else { let r = sys::open(f, sys::O_RDONLY, 0); if r < 0 { return Err(r); } r as i32 };
    let mut h = tnu::sha256::Sha256::new();
    let mut res = Ok(());
    loop { let k = sys::read(fd, buf); if k < 0 { res = Err(k); break; } if k == 0 { break; } h.update(&buf[..k as usize]); }
    if fd != 0 { sys::close(fd); }
    res.map(|_| tnu::sha256::to_hex(&h.finish()))
}

/// sha256sum [-c] [FILE...]
/// dd if=FILE of=FILE bs=N count=N skip=N seek=N [conv=notrunc,fsync] [status=none|progress]
/// (writing an ISO to a USB stick: dd if=freetnu.iso of=/dev/sdb bs=4M status=progress)
fn dd(a: &[String]) -> i32 {
    let (mut inf, mut outf, mut bs, mut count, mut skip, mut seek, mut notrunc, mut quiet) = (String::from("-"), String::from("-"), 512u64, u64::MAX, 0u64, 0u64, false, false);
    let (mut progress, mut fsync) = (false, false);
    let num = |v: &str| -> u64 {
        let v = v.trim_end_matches('B').trim_end_matches("i");
        let (n, m) = match v.chars().last() { Some('K') | Some('k') => (&v[..v.len() - 1], 1024), Some('M') | Some('m') => (&v[..v.len() - 1], 1 << 20), Some('G') | Some('g') => (&v[..v.len() - 1], 1 << 30), _ => (v, 1) };
        n.parse::<u64>().unwrap_or(0) * m
    };
    for x in &a[1..] {
        let Some((k, v)) = x.split_once('=') else { eprintln!("dd: bad operand {}", x); return 1 };
        match k {
            "if" => inf = v.into(), "of" => outf = v.into(), "bs" => bs = num(v).max(1), "count" => count = num(v),
            "skip" => skip = num(v), "seek" => seek = num(v),
            "conv" => { notrunc = v.contains("notrunc"); fsync = v.contains("fsync") || v.contains("fdatasync"); }
            "status" => { quiet = v == "none"; progress = v == "progress"; }
            "iflag" | "oflag" => { if v.contains("sync") || v.contains("direct") { fsync = true; } }
            _ => { eprintln!("dd: unknown operand {}", k); return 1; }
        }
    }
    let ifd = if inf == "-" { 0 } else { let r = sys::open(&inf, sys::O_RDONLY, 0); if r < 0 { return err("dd", &inf, r); } r as i32 };
    let ofd = if outf == "-" { 1 } else {
        let r = sys::open(&outf, sys::O_WRONLY | sys::O_CREAT | if notrunc || seek > 0 { 0 } else { sys::O_TRUNC }, 0o644);
        if r < 0 { return err("dd", &outf, r); } r as i32
    };
    if skip > 0 { sys::lseek(ifd, (skip * bs) as i64, 0); }
    if seek > 0 { sys::lseek(ofd, (seek * bs) as i64, 0); }
    let mut buf = vec![0u8; bs as usize];
    let (mut full, mut part, mut bytes) = (0u64, 0u64, 0u64);
    let t0 = sys::clock_monotonic_ms();
    let mut last = t0;
    let mut rerr = 0i64;
    while full + part < count && rerr == 0 {
        let mut got = 0usize;
        while got < buf.len() {
            let k = sys::read(ifd, &mut buf[got..]);
            // a read error is not the end of the input: what was read is
            // still written, then dd fails
            if k < 0 { rerr = k; }
            if k <= 0 { break; }
            got += k as usize;
            if inf == "-" { break; }
        }
        if got == 0 { break; }
        if !tnu::io::write_all(ofd, &buf[..got]) { eprintln!("\ndd: error writing {}: no space left or I/O error", outf); return 1; }
        bytes += got as u64;
        if got == buf.len() { full += 1; } else { part += 1; }
        if progress {
            let now = sys::clock_monotonic_ms();
            if now - last >= 1000 { last = now; let ms = (now - t0).max(1); eprint!("\r{} bytes ({}) copied, {} s, {} MB/s   ", bytes, tnu::util::human_size(bytes), ms / 1000, bytes / 1000 / ms); }
        }
    }
    if progress { eprintln!(); }
    // a disk or USB stick: everything on the medium before dd returns
    let blk = sys::fstat(ofd).map(|st| st.mode & 0o170000 == 0o060000).unwrap_or(false);
    if ofd != 1 && (fsync || blk) { sys::fsync(ofd); }
    if ofd != 1 { sys::close(ofd); }
    if !quiet {
        let ms = (sys::clock_monotonic_ms() - t0).max(1);
        eprintln!("{}+{} records in\n{}+{} records out\n{} bytes copied, {}.{:03} s, {} MB/s", full, part, full, part, bytes, ms / 1000, ms % 1000, bytes / 1000 / ms);
    }
    if rerr < 0 { return err("dd", &format!("error reading {}", inf), rerr); }
    0
}

fn more(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut all = Vec::new();
    let st = for_inputs("more", &o.rest, |_, d| all.extend(lines_of(&d)));
    if !tnu::io::is_tty(1) { for l in all { println!("{}", l); } return st; }
    let (_, rows) = term::size();
    let page = rows.saturating_sub(1).max(1);
    // reading keys from the terminal even when stdin is a pipe
    let tty = sys::open("/dev/tty", sys::O_RDONLY, 0) as i32;
    let saved = sys::dup(0) as i32; sys::dup2(tty, 0);
    let old = term::raw();
    let mut keys = term::Keys::new();
    let mut top = 0usize;
    loop {
        print!("\x1b[2J\x1b[H");
        for l in all.iter().skip(top).take(page) { println!("{}", l); }
        let pct = ((top + page).min(all.len()) * 100) / all.len().max(1);
        print!("\x1b[7m-- More -- ({}%)  [space/b/j/k/q]\x1b[0m", pct); tnu::io::flush();
        if top + page >= all.len() && all.len() <= page { break; }
        match keys.next() {
            term::Key::Char('q') | term::Key::Ctrl(b'c') | term::Key::Eof => break,
            term::Key::Char(' ') | term::Key::PageDown => { if top + page < all.len() { top += page; } else { break; } }
            term::Key::Char('b') | term::Key::PageUp => top = top.saturating_sub(page),
            term::Key::Char('j') | term::Key::Down | term::Key::Enter => { if top + page < all.len() { top += 1; } }
            term::Key::Char('k') | term::Key::Up => top = top.saturating_sub(1),
            term::Key::Char('g') | term::Key::Home => top = 0,
            term::Key::Char('G') | term::Key::End => top = all.len().saturating_sub(page),
            _ => {}
        }
    }
    println!();
    term::set_mode(old);
    sys::dup2(saved, 0); sys::close(saved); sys::close(tty);
    st
}

// -------------------------------------------------------------- system

fn uname(a: &[String]) -> i32 {
    let o = opts(a, "");
    let u = sys::uname();
    let all = o.has('a');
    let mut parts = Vec::new();
    if all || o.has('s') || o.flags.is_empty() { parts.push(u.sysname.clone()); }
    if all || o.has('n') { parts.push(u.nodename.clone()); }
    if all || o.has('r') { parts.push(u.release.clone()); }
    if all || o.has('v') { parts.push(u.version.clone()); }
    if all || o.has('m') || o.has('p') { parts.push(u.machine.clone()); }
    if all || o.has('o') { parts.push(String::from("FreeTNU")); }
    println!("{}", parts.join(" "));
    0
}

fn arch(_: &[String]) -> i32 { println!("{}", sys::uname().machine); 0 }

fn hostname(a: &[String]) -> i32 {
    let name = sys::uname().nodename;
    match a.get(1) {
        // the parts of a name such as box.example.org; without a domain in it
        // the full name is what /etc/hosts says
        Some(o) if o == "-s" || o == "--short" => { println!("{}", name.split('.').next().unwrap_or("")); 0 }
        Some(o) if o == "-f" || o == "--fqdn" || o == "-d" || o == "--domain" => {
            let full = if name.contains('.') { name } else {
                let hosts = fs::read_to_string("/etc/hosts").unwrap_or_default();
                hosts.lines().filter_map(|l| l.split('#').next()).map(|l| l.split_whitespace().skip(1).collect::<Vec<_>>())
                    .find(|v| v.contains(&name.as_str()) && v[0].starts_with(&format!("{}.", name))).map(|v| v[0].to_string()).unwrap_or_else(|| name.clone())
            };
            if o.contains('d') && o != "--fqdn" { if let Some((_, d)) = full.split_once('.') { println!("{}", d); } } else { println!("{}", full); }
            0
        }
        Some(o) if o.starts_with('-') => { eprintln!("usage: hostname [NAME | -s | -f | -d]"); 2 }
        Some(h) => { let r = sys::sethostname(h); if r < 0 { return err("hostname", "cannot set hostname", r); } let _ = fs::write("/etc/hostname", format!("{}\n", h).as_bytes()); 0 }
        None => { println!("{}", sys::uname().nodename); 0 }
    }
}

fn whoami(_: &[String]) -> i32 { println!("{}", users::name_of(sys::geteuid())); 0 }

fn id(a: &[String]) -> i32 {
    let (mut what, mut name, mut real, mut who) = (' ', false, false, None);
    for x in &a[1..] {
        match x.strip_prefix('-') {
            Some(o) if !o.is_empty() && o != "-" => for c in o.chars() {
                match c {
                    'u' | 'g' | 'G' if what == ' ' || what == c => what = c,
                    'n' => name = true, 'r' => real = true, 'a' => {}
                    _ => { eprintln!("usage: id [-u | -g | -G] [-nr] [USER]"); return 1; }
                }
            },
            _ => who = Some(x.clone()),
        }
    }
    let me = who.is_none();
    let u = match who {
        Some(n) => match users::by_name(&n).or_else(|| users::by_uid(n.parse().ok()?)) { Some(u) => u, None => { eprintln!("id: '{}': no such user", n); return 1; } },
        None => {
            let uid = if real { sys::getuid() } else { sys::geteuid() };
            let mut u = users::by_uid(uid).unwrap_or(users::User { name: format!("{}", uid), uid, gid: 0, gecos: String::new(), home: String::new(), shell: String::new() });
            u.gid = if real { sys::getgid() } else { sys::getegid() };
            u
        }
    };
    // the groups this process has; for another user, those of the files
    let mut gs: Vec<u32> = vec![u.gid];
    let more: Vec<u32> = if me { sys::getgroups() } else { users::groups_of(&u.name).iter().filter_map(|g| users::gid_by_name(g)).collect() };
    for g in more { if !gs.contains(&g) { gs.push(g); } }
    let show = |n: u32, s: String| if name { s } else { format!("{}", n) };
    match what {
        'u' => println!("{}", show(u.uid, u.name.clone())),
        'g' => println!("{}", show(u.gid, users::group_name(u.gid))),
        'G' => println!("{}", gs.iter().map(|&g| show(g, users::group_name(g))).collect::<Vec<_>>().join(" ")),
        _ => println!("uid={}({}) gid={}({}) groups={}", u.uid, u.name, u.gid, users::group_name(u.gid), gs.iter().map(|&g| format!("{}({})", g, users::group_name(g))).collect::<Vec<_>>().join(",")),
    }
    0
}

fn groups(a: &[String]) -> i32 {
    let name = a.get(1).cloned().unwrap_or_else(|| users::name_of(sys::geteuid()));
    let mut gs = vec![users::by_name(&name).map(|u| users::group_name(u.gid)).unwrap_or_default()];
    gs.extend(users::groups_of(&name));
    println!("{}", gs.join(" "));
    0
}

fn who(_: &[String]) -> i32 { println!("{:<10} tty0         {}", users::name_of(sys::getuid()), time::format_iso(sys::sysinfo().boot_time)); 0 }

/// tzsetup [ZONE]: set the system time zone (FreeBSD's tzsetup(8)); without
/// an argument, pick region, country and zone from menus (zone.tab).
fn tzsetup(a: &[String]) -> i32 {
    let set = |z: &str| -> i32 {
        match time::set_zone("", z) {
            Ok(()) => { println!("Time zone set to {} ({})", z, time::format_date(time::now())); 0 }
            Err(-2) => { eprintln!("tzsetup: {}: no such zone in {}", z, time::ZONEINFO); 1 }
            Err(e) => { eprintln!("tzsetup: {}", sys::strerror(e)); 1 }
        }
    };
    match a.get(1).map(|s| s.as_str()) {
        Some("-l") => { for (z, cc, c) in time::zones() { println!("{:<32} {}  {}", z, cc, c); } return 0; }
        Some("-p") => { println!("{}", time::zone_name()); return 0; }
        Some(z) => return set(z),
        None => {}
    }
    let mut t = tnu::tui::Tui::new("Time zone");
    let r = tnu::tui::zone_menu(&mut t, &time::zone_name());
    t.end();
    match r { Some(z) => set(&z), None => 1 }
}


fn cal(_: &[String]) -> i32 {
    let tm = time::localtime(time::now()).0;
    let names = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    let title = format!("{} {}", names[tm.month as usize - 1], tm.year);
    println!("{:^20}", title);
    println!("Su Mo Tu We Th Fr Sa");
    let first_wday = (tm.wday as i64 - (tm.day as i64 - 1)).rem_euclid(7) as usize;
    let leap = (tm.year % 4 == 0 && tm.year % 100 != 0) || tm.year % 400 == 0;
    let days = [31, if leap { 29 } else { 28 }, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][tm.month as usize - 1];
    let mut line = String::new();
    for _ in 0..first_wday { line.push_str("   "); }
    for d in 1..=days {
        if d == tm.day as usize && tnu::io::is_tty(1) { line.push_str(&format!("\x1b[7m{:2}\x1b[0m ", d)); } else { line.push_str(&format!("{:2} ", d)); }
        if (first_wday + d) % 7 == 0 { println!("{}", line.trim_end()); line.clear(); }
    }
    if !line.is_empty() { println!("{}", line.trim_end()); }
    0
}

/// ktrace NAME: log every syscall of processes whose name starts with NAME
/// to the kernel log (see dmesg). `ktrace off` stops tracing.
fn ktrace(a: &[String]) -> i32 {
    let Some(n) = a.get(1) else { eprintln!("usage: ktrace <command-name>|off"); return 2 };
    let c = if n == "off" { None } else { Some(tnu::sys::cstr(n)) };
    let r = unsafe { tnu::sys::syscall3(509, c.as_ref().map(|v| v.as_ptr() as u64).unwrap_or(0), 0, 0) };
    if r < 0 { eprintln!("ktrace: {}", tnu::sys::strerror(r)); return 1; }
    0
}

fn uptime(a: &[String]) -> i32 {
    let si = sys::sysinfo();
    if a.get(1).map(|s| s.as_str()) == Some("-p") { println!("up {}", time::format_duration(si.uptime_ms)); return 0; }
    let tm = time::localtime(time::now()).0;
    let load = fs::read_to_string("/proc/loadavg").unwrap_or_default();
    let mut l = load.split_whitespace();
    let mut next = || l.next().unwrap_or("0.00");
    // (someone at each terminal with a shell; there is no login record)
    let users = 1;
    println!(" {:02}:{:02}:{:02} up {},  {} user{},  {} processes,  load average: {}, {}, {}", tm.hour, tm.min, tm.sec, time::format_duration(si.uptime_ms), users, if users == 1 { "" } else { "s" }, si.procs, next(), next(), next());
    0
}

fn free(a: &[String]) -> i32 {
    let o = opts(a, "");
    let si = sys::sysinfo();
    let (t, f) = (si.total_kb, si.free_kb);
    let info = fs::read_to_string("/proc/meminfo").unwrap_or_default();
    let of = |k: &str| info.lines().find_map(|l| l.strip_prefix(k)).and_then(|l| l.split_whitespace().next()).and_then(|x| x.parse::<u64>().ok()).unwrap_or(0);
    let (st, sf) = (of("SwapTotal:"), of("SwapFree:"));
    let fmt = |kb: u64| if o.has('h') { util::human_size(kb * 1024) } else if o.has('m') { format!("{}", kb / 1024) } else { format!("{}", kb) };
    println!("{:>15} {:>12} {:>12} {:>12} {:>12}", "total", "used", "free", "shared", "available");
    println!("{:<6}{:>9} {:>12} {:>12} {:>12} {:>12}", "Mem:", fmt(t), fmt(t - f), fmt(f), fmt(0), fmt(of("MemAvailable:").min(t)));
    println!("{:<6}{:>9} {:>12} {:>12}", "Swap:", fmt(st), fmt(st - sf), fmt(sf));
    0
}

fn ps(a: &[String]) -> i32 {
    let o = opts(a, "");
    // (BSD's way has no dash: ax, aux, auxww)
    let full = o.has('e') || o.has('a') || o.has('A') || o.has('f') || a.get(1).map_or(false, |x| !x.starts_with('-') && x.contains(['a', 'x', 'e']));
    let me = sys::geteuid();
    println!("\x1b[1m{:>5} {:>5} {:<9} {:>1} {:>8} {:>8} {}\x1b[0m", "PID", "PPID", "USER", "S", "TIME", "RSS", "COMMAND");
    for p in sys::proclist() {
        if !full && p.uid != me { continue; }
        let t = p.cpu_ms / 1000;
        println!("{:>5} {:>5} {:<9} {:>1} {:>5}:{:02} {:>7}K {}", p.pid, p.ppid, users::name_of(p.uid), p.state as char, t / 60, t % 60, p.mem_kb, p.name());
    }
    0
}

fn top(_: &[String]) -> i32 {
    let old = term::raw();
    print!("\x1b[?25l");
    let tty = sys::open("/dev/tty", sys::O_RDONLY | sys::O_NONBLOCK, 0) as i32;
    loop {
        let si = sys::sysinfo();
        let mut out = String::from("\x1b[H\x1b[2J");
        let u = sys::uname();
        out.push_str(&format!("\x1b[1mtop\x1b[0m - {} up {}, {} tasks — {} {}\n", time::format_iso(time::now()), time::format_duration(si.uptime_ms), si.procs, u.sysname, u.release));
        out.push_str(&format!("MiB Mem: {:>8} total, {:>8} free, {:>8} used   kernel heap {} / {} MiB\n\n", si.total_kb / 1024, si.free_kb / 1024, (si.total_kb - si.free_kb) / 1024, si.heap_used >> 20, si.heap_total >> 20));
        out.push_str(&format!("\x1b[7m{:>5} {:<9} {:>1} {:>9} {:>8}  {:<20}\x1b[0m\n", "PID", "USER", "S", "TIME+", "RES", "COMMAND"));
        let mut ps = sys::proclist(); ps.sort_by(|a, b| b.cpu_ms.cmp(&a.cpu_ms));
        for p in ps.iter().take(30) { out.push_str(&format!("{:>5} {:<9} {:>1} {:>6}.{:02} {:>7}K  {:<20}\n", p.pid, users::name_of(p.uid), p.state as char, p.cpu_ms / 1000, (p.cpu_ms / 10) % 100, p.mem_kb, p.name())); }
        out.push_str("\n\x1b[90mq to quit\x1b[0m");
        print!("{}", out); tnu::io::flush();
        let mut quit = false;
        for _ in 0..10 { let mut b = [0u8; 8]; if sys::read(tty, &mut b) > 0 && (b[0] == b'q' || b[0] == 3) { quit = true; break; } sys::sleep_ms(100); }
        if quit { break; }
    }
    sys::close(tty);
    print!("\x1b[?25h\x1b[2J\x1b[H"); tnu::io::flush();
    term::set_mode(old);
    0
}

fn watch(a: &[String]) -> i32 {
    let o = opts(a, "n");
    let n: u64 = o.val('n').and_then(|v| v.parse().ok()).unwrap_or(2);
    if o.rest.is_empty() { eprintln!("Usage: watch [-n SECS] COMMAND"); return 1; }
    let cmd = o.rest.join(" ");
    loop {
        print!("\x1b[2J\x1b[HEvery {}s: {}\t{}\n\n", n, cmd, time::format_date(time::now()));
        process::run(&["tsh", "-c", &cmd]);
        sys::sleep_ms(n * 1000);
    }
}

fn kill(a: &[String]) -> i32 {
    let o = opts(a, "s#");
    let mut sig = o.val('s').map(|s| match s.trim_start_matches("SIG") { "KILL" => 9, "TERM" => 15, "INT" => 2, "HUP" => 1, x => x.parse().unwrap_or(15) }).unwrap_or(15);
    let mut st = 0;
    if o.has('l') { println!(" 1) SIGHUP  2) SIGINT  9) SIGKILL 15) SIGTERM"); return 0; }
    for p in &o.rest {
        if let Some(s) = p.strip_prefix('-') { sig = s.parse().unwrap_or(match s { "KILL" => 9, "INT" => 2, _ => 15 }); continue; }
        let Ok(pid) = p.parse::<i32>() else { eprintln!("kill: {}: arguments must be process IDs", p); st = 1; continue };
        let r = sys::kill(pid, sig);
        if r < 0 { st = err("kill", &format!("({})", pid), r); }
    }
    st
}

fn killall(a: &[String]) -> i32 {
    let mut st = 1;
    for name in &a[1..] { for p in sys::proclist() { if p.name() == name && sys::kill(p.pid as i32, 15) == 0 { st = 0; } } }
    if st != 0 { eprintln!("killall: no process found"); }
    st
}

/// dmesg [-cCDETw] [-n LEVEL] [--nocolor]
fn dmesg(a: &[String]) -> i32 {
    let has = |c: char, l: &str| a[1..].iter().any(|x| x == l || !x.starts_with("--") && x.starts_with('-') && x[1..].contains(c));
    let ctl = if has('D', "--console-off") { Some(6) } else if has('E', "--console-on") { Some(7) }
        else { a.iter().position(|x| x == "-n" || x == "--console-level").and_then(|i| a.get(i + 1)).and_then(|l| l.parse::<i64>().ok()).map(|l| if l > 1 { 7 } else { 6 }) };
    if let Some(c) = ctl {
        if sys::klogctl(c, 0) < 0 { eprintln!("dmesg: operation not permitted (run as root)"); return 1; }
        return 0;
    }
    if let Some(x) = a[1..].iter().find(|x| x.starts_with('-') && !matches!(&x[..], "--nocolor" | "--clear" | "--read-clear" | "--ctime" | "--follow" | "-n") && (x.starts_with("--") || x[1..].chars().any(|c| !"cCTwx".contains(c)))) {
        eprintln!("dmesg: unknown option {}\nusage: dmesg [-cCDETw] [-n level] [--nocolor]", x); return 1;
    }
    let (clear, only, human, follow) = (has('c', "--read-clear"), has('C', "--clear"), has('T', "--ctime"), has('w', "--follow"));
    let color = tnu::io::is_tty(1) && !a.iter().any(|x| x == "--nocolor");
    let boot = { let (s, ns) = sys::clock_realtime(); s as i64 * 1000 + ns as i64 / 1_000_000 - sys::clock_monotonic_ms() as i64 };
    // from "[   12.345678]" to a line as asked for
    let show = |stamp: &str, text: &str| {
        let t = if human { let (s, us) = stamp.trim().split_once('.').unwrap_or(("0", "0")); let ms = boot + s.parse::<i64>().unwrap_or(0) * 1000 + us.parse::<i64>().unwrap_or(0) / 1000; tnu::time::strftime("%a %b %e %H:%M:%S %Y", ms / 1000, 0, false) } else { String::from(stamp) };
        if color { println!("\x1b[32m[{}]\x1b[0m {}", t, text); } else { println!("[{}] {}", t, text); }
    };
    if follow {
        let fd = sys::open("/dev/kmsg", 0, 0);
        if fd < 0 { eprintln!("dmesg: /dev/kmsg: {}", sys::strerror(fd)); return 1; }
        sys::lseek(fd as i32, 0, 3);
        let mut b = alloc::vec![0u8; 16384];
        loop {
            let n = sys::read(fd as i32, &mut b);
            if n == -4 { continue; }
            if n <= 0 { return (n < 0) as i32; }
            let m = String::from_utf8_lossy(&b[..n as usize]);
            let Some((head, text)) = m.split_once(';') else { continue };
            let us = head.split(',').nth(2).and_then(|u| u.parse::<u64>().ok()).unwrap_or(0);
            show(&format!("{:5}.{:06}", us / 1_000_000, us % 1_000_000), text.trim_end());
            tnu::io::flush();
        }
    }
    let d = if only { Vec::new() } else { sys::dmesg() };
    if (clear || only) && sys::klogctl(5, 0) < 0 { eprintln!("dmesg: operation not permitted (run as root)"); return 1; }
    let s = String::from_utf8_lossy(&d);
    for l in s.lines() {
        match l.strip_prefix("\x1b[32m[").and_then(|l| l.split_once("]\x1b[0m ")) {
            Some((t, text)) if color => show(t, text),
            Some((t, text)) => show(t, &plain(text)),
            None if color => println!("{}", l),
            None => println!("{}", plain(l)),
        }
    }
    0
}
/// Without the escape sequences.
fn plain(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    let mut esc = false;
    for c in s.chars() { if esc { esc = !c.is_ascii_alphabetic(); } else if c == '\x1b' { esc = true; } else { o.push(c); } }
    o
}

fn lspci(_: &[String]) -> i32 { let s = fs::read_to_string("/proc/pci").unwrap_or_default(); for l in s.lines() { let f: Vec<&str> = l.splitn(4, ' ').collect(); if f.len() == 4 { println!("{} {}: [{}] class {}", f[0], f[3], f[1], f[2]); } } 0 }
fn lsblk(a: &[String]) -> i32 {
    // lsblk [-f] [-b] [DEVICE...]: disks, partitions, filesystems and where they are mounted
    let o = opts(a, "");
    let bytes = o.flags.contains(&'b');
    let root = fs::read_to_string("/proc/rootimage").unwrap_or_default();
    let rootdev = root.lines().find_map(|l| l.strip_prefix("device=/dev/")).unwrap_or("").to_string();
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let mp_of = |name: &str| -> String {
        if name == rootdev { return String::from("/"); }
        let dev = format!("/dev/{}", name);
        mounts.lines().filter_map(|l| { let f: Vec<&str> = l.split_whitespace().collect(); if f.len() > 1 && f[0] == dev { Some(f[1]) } else { None } })
            .collect::<Vec<&str>>().join(",")
    };
    let size = |n: u64| if bytes { format!("{}", n) } else { util::human_size(n) };
    let list = sys::block_devices();
    println!("\x1b[1m{:<12} {:>8} {:>2} {:<5} {:<7} {:<24} {}\x1b[0m", "NAME", "SIZE", "RM", "TYPE", "FSTYPE", "LABEL/MODEL", "MOUNTPOINTS");
    if list.is_empty() { println!("{:<12} {:>8} {:>2} {:<5} {:<7} {:<24} {}", "ram0", size(sys::sysinfo().total_kb * 1024), 0, "ram", "tmpfs", "", "/"); return 0; }
    let rows: Vec<Vec<String>> = list.lines().map(|l| l.split('\t').map(String::from).collect::<Vec<String>>()).filter(|f| f.len() >= 5).collect();
    let mut usb_disks: Vec<String> = Vec::new();
    for f in &rows { if f[3] == "USB" { usb_disks.push(f[0].clone()); } }
    for (k, f) in rows.iter().enumerate() {
        if !o.rest.is_empty() && !o.rest.iter().any(|d| { let d = d.trim_start_matches("/dev/"); f[0].starts_with(d) }) { continue; }
        let part = f[3] == "part";
        let last = part && rows.get(k + 1).map(|n| n[3] != "part").unwrap_or(true);
        let name = if part { format!("{}{}", if last { "└─" } else { "├─" }, f[0]) } else { f[0].clone() };
        let rm = usb_disks.iter().any(|d| f[0].starts_with(d.as_str()));
        let fst = if sys::geteuid() == 0 { fstype(&format!("/dev/{}", f[0])) } else { String::new() };
        let label = if part { f[4].clone() } else { format!("{} {}", f[3], f[4]).trim().to_string() };
        println!("{:<12} {:>8} {:>2} {:<5} {:<7} {:<24} {}", name, size(f[1].parse().unwrap_or(0)), rm as u8, if part { "part" } else if f[3] == "dm" {
            let id = fs::read_to_string(&format!("/sys/block/{}/dm/uuid", f[0])).unwrap_or_default();
            if id.starts_with("CRYPT-") { "crypt" } else if id.starts_with("LVM-") { "lvm" } else { "dm" }
        } else { "disk" }, fst, label, mp_of(&f[0]));
    }
    0
}

/// The filesystem on a block device, from its superblock (as blkid does)
fn fstype(dev: &str) -> String {
    let fd = sys::open(dev, sys::O_RDONLY, 0);
    if fd < 0 { return String::new(); }
    let mut b = vec![0u8; 4096];
    let n = sys::read(fd as i32, &mut b);
    let mut iso = vec![0u8; 8];
    sys::lseek(fd as i32, 0x8001, 0);
    let ni = sys::read(fd as i32, &mut iso);
    sys::close(fd as i32);
    if n < 2048 { return String::new(); }
    let le16 = |o: usize| u16::from_le_bytes([b[o], b[o + 1]]);
    let le32 = |o: usize| u32::from_le_bytes([b[o], b[o + 1], b[o + 2], b[o + 3]]);
    if le16(1024 + 56) == 0xEF53 {
        let (compat, incompat) = (le32(1024 + 92), le32(1024 + 96));
        return String::from(if incompat & 0x2c0 != 0 { "ext4" } else if compat & 4 != 0 { "ext3" } else { "ext2" });
    }
    if &b[3..11] == b"NTFS    " { return String::from("ntfs"); }
    if &b[3..11] == b"EXFAT   " { return String::from("exfat"); }
    if &b[82..87] == b"FAT32" || &b[54..59] == b"FAT16" || &b[54..59] == b"FAT12" { return String::from("vfat"); }
    if &b[4086..4096] == b"SWAPSPACE2" { return String::from("swap"); }
    if &b[..6] == b"LUKS\xba\xbe" { return String::from("crypto_LUKS"); }
    if &b[512..520] == b"LABELONE" { return String::from("LVM2_member"); }
    if &b[0..4] == b"FTRI" || &b[0..8] == b"FREETNU\0" { return String::from("tnuroot"); }
    if ni == 8 && &iso[..5] == b"CD001" { return String::from("iso9660"); }
    if le16(510) == 0xAA55 && &b[512..520] == b"EFI PART" { return String::new(); }
    String::new()
}
fn loadkeys(a: &[String]) -> i32 {
    match a.get(1).map(|s| s.as_str()) {
        None => { println!("current keymap: {}\n(loadkeys -l lists the {} keymaps in {})", sys::get_keymap(), tnu::kbd::index("en").len(), tnu::kbd::DIR); 0 }
        Some("-l") | Some("--list") => {
            for (n, d) in tnu::kbd::index(&lang()) { println!("{:<14} {}", n, d); }
            0
        }
        Some(k) => set_keymap(k),
    }
}

fn lang() -> String {
    let l = tnu::env::var("LANG").unwrap_or_default();
    String::from(l.get(..2).unwrap_or("en"))
}

fn set_keymap(k: &str) -> i32 {
    let k = k.trim_end_matches(".kbd");
    if let Err(e) = tnu::kbd::load(k) { eprintln!("loadkeys: {} (see loadkeys -l)", e); return 1; }
    if sys::getuid() == 0 { let _ = fs::write("/etc/vconsole.conf", format!("KEYMAP={}\n", k).as_bytes()); }
    println!("Loaded keymap {}", k);
    0
}

/// kbdmap: pick the console keymap from a menu (FreeBSD's kbdmap(1)).
fn kbdmap(a: &[String]) -> i32 {
    if let Some(k) = a.get(1) { if k != "-r" { return set_keymap(k); } }
    let items = tnu::kbd::index(&lang());
    if items.is_empty() { eprintln!("kbdmap: no keymaps in {}", tnu::kbd::DIR); return 1; }
    let cur = sys::get_keymap();
    let start = items.iter().position(|(n, _)| *n == cur).unwrap_or(0);
    let mut t = tnu::tui::Tui::new("Keyboard");
    t.background("Up/Down move  Tab switch  Enter select  Esc back");
    let r = t.menu("Keyboard", "Choose your keyboard layout:", &items, start);
    t.end();
    match r { Some(i) => set_keymap(&items[i].0), None => 1 }
}

fn stty(a: &[String]) -> i32 {
    match a.get(1).map(|s| s.as_str()) {
        Some("raw") => term::set_mode(0), Some("sane") | Some("cooked") => term::cooked(),
        Some("-echo") => term::set_mode(term::get_mode() & !term::MODE_ECHO), Some("echo") => term::set_mode(term::get_mode() | term::MODE_ECHO),
        // a serial line cannot say how large the terminal at its other end is
        Some("rows" | "cols" | "columns") => {
            let (mut c, mut r) = term::size();
            for w in a[1..].chunks(2) {
                let n = w.get(1).and_then(|n| n.parse::<u16>().ok()).filter(|n| *n > 0);
                match (w[0].as_str(), n) { ("rows", Some(n)) => r = n as usize, ("cols" | "columns", Some(n)) => c = n as usize, _ => { eprintln!("usage: stty rows N cols N"); return 1; } }
            }
            let ws = [r as u16, c as u16, 0, 0];
            let e = sys::ioctl(0, 0x5414, ws.as_ptr() as u64);
            if e < 0 { return err("stty", "cannot set the size", e); }
        }
        Some("size") => { let (c, r) = term::size(); println!("{} {}", r, c); }
        _ => { let m = term::get_mode(); let (c, r) = term::size(); println!("rows {}; columns {}; {}icanon {}echo {}isig", r, c, if m & 1 != 0 { "" } else { "-" }, if m & 2 != 0 { "" } else { "-" }, if m & 4 != 0 { "" } else { "-" }); }
    }
    0
}

fn clear(_: &[String]) -> i32 { print!("\x1b[2J\x1b[H"); 0 }

fn printenv(a: &[String]) -> i32 {
    if a.len() > 1 { let mut st = 0; for k in &a[1..] { match env::var(k) { Some(v) => println!("{}", v), None => st = 1 } } return st; }
    for v in env::vars() { println!("{}", v); }
    0
}

fn which(a: &[String]) -> i32 {
    let mut st = 0;
    for c in &a[1..] { match process::find_in_path(c) { Some(p) => println!("{}", p), None => st = 1 } }
    st
}

fn yes(a: &[String]) -> i32 { let s = if a.len() > 1 { a[1..].join(" ") } else { String::from("y") }; loop { println!("{}", s); } }

fn test(a: &[String]) -> i32 { tnu::posix::test(fs::basename(&a[0]), &a[1..]) }

fn fetch(_: &[String]) -> i32 {
    let u = sys::uname();
    let si = sys::sysinfo();
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let pretty = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|s| s.trim_matches('"').to_string()).unwrap_or(String::from("FreeTNU"));
    let cpu = fs::read_to_string("/proc/cpuinfo").unwrap_or_default().lines().find_map(|l| l.strip_prefix("model name\t: ").map(String::from)).unwrap_or_default();
    let user = users::name_of(sys::geteuid());
    let pkgs = fs::read_dir("/var/tpkg/installed").map(|v| v.len()).unwrap_or(0);
    let apps = fs::read_dir("/apps").map(|v| v.into_iter().filter(|e| !e.name.starts_with('.')).count()).unwrap_or(0);
    let (c, r) = term::size();
    // the same picture as fastfetch's (/etc/xdg/fastfetch/config.jsonc): $1 to $6 change the colour
    const LOGO: &str = include_str!("../../../../rootfs/usr/share/freetnu/logo.txt");
    let mut color = "0";
    let logo: Vec<String> = LOGO.lines().map(|l| {
        let mut line = format!("\x1b[{}m", color);
        let mut n = 0;
        let mut it = l.chars();
        while let Some(ch) = it.next() {
            if ch != '$' { line.push(ch); n += 1; continue; }
            color = match it.next() { Some('1') => "1;38;2;125;207;255", Some('2') => "1;38;2;111;148;248", Some('3') => "1;38;2;180;142;245", Some('4') => "1;38;2;43;131;189", Some('5') => "1;38;2;44;77;180", _ => "1;38;2;122;81;189" };
            line.push_str(&format!("\x1b[{}m", color));
        }
        line.push_str("\x1b[0m");
        while n < 36 { line.push(' '); n += 1; }
        line
    }).collect();
    let blank = " ".repeat(36);
    let release = u.release.as_str();
    let shell = env::var("SHELL").map(|s| fs::basename(&s).to_string()).unwrap_or(String::from("tsh"));
    let terminal = if env::var("KONSOLE_VERSION").is_some() { String::from("konsole") } else { env::var("TERM").unwrap_or(String::from("console")) };
    let info = [
        format!("\x1b[1;96m{}\x1b[0m@\x1b[1;96m{}\x1b[0m", user, u.nodename), String::from("-----------------"),
        format!("\x1b[1;96mOS\x1b[0m: {} {}", pretty, u.machine), format!("\x1b[1;96mKernel\x1b[0m: {} {}", u.sysname, release),
        format!("\x1b[1;96mUptime\x1b[0m: {}", time::format_duration(si.uptime_ms)), format!("\x1b[1;96mPackages\x1b[0m: {} (tpkg), {} apps", pkgs, apps),
        format!("\x1b[1;96mShell\x1b[0m: {}", shell), format!("\x1b[1;96mTerminal\x1b[0m: {} {}x{}", terminal, c, r),
        format!("\x1b[1;96mCPU\x1b[0m: {} ({} cores)", cpu, tnu::util::ncpus()), format!("\x1b[1;96mMemory\x1b[0m: {} MiB / {} MiB", (si.total_kb - si.free_kb) / 1024, si.total_kb / 1024),
    ];
    let mut info: Vec<String> = info.into_iter().collect();
    info.push(String::new());
    info.push((0..8).map(|i| format!("\x1b[4{}m   ", i)).collect::<String>() + "\x1b[0m");
    println!();
    for i in 0..logo.len().max(info.len()) { println!("{} {}", logo.get(i).unwrap_or(&blank), info.get(i).cloned().unwrap_or_default()); }
    println!();
    0
}


// ------------------------------------------------------------ extended attributes and ACLs

fn xattr_value(v: &[u8]) -> String {
    if !v.is_empty() && v.iter().all(|&c| c >= 0x20 && c < 0x7f || c == 0 && false) { format!("\"{}\"", String::from_utf8_lossy(v)) }
    else { let mut s = String::from("0x"); for b in v { s.push_str(&format!("{:02x}", b)); } s }
}

/// getfattr [-d] [-h] [-n NAME] FILE...
fn getfattr(a: &[String]) -> i32 {
    let mut name: Option<String> = None;
    let mut nofollow = false;
    let mut files = Vec::new();
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "-n" => { i += 1; name = a.get(i).cloned(); }
            "-d" | "--dump" => {}
            "-h" | "--no-dereference" => nofollow = true,
            f => files.push(f.to_string()),
        }
        i += 1;
    }
    if files.is_empty() { eprintln!("usage: getfattr [-d] [-h] [-n name] file..."); return 2; }
    let mut st = 0;
    for f in &files {
        let names = match &name { Some(n) => vec![n.clone()], None => match sys::listxattr(f, nofollow) {
            Ok(l) => l.into_iter().filter(|n| n.starts_with("user.")).collect(),
            Err(e) => { eprintln!("getfattr: {}: {}", f, sys::strerror(e)); st = 1; continue; }
        } };
        if names.is_empty() { continue; }
        println!("# file: {}", f.trim_start_matches('/'));
        for n in names {
            match sys::getxattr(f, &n, nofollow) {
                Ok(v) => println!("{}={}", n, xattr_value(&v)),
                Err(e) => { eprintln!("{}: {}: {}", f, n, sys::strerror(e)); st = 1; }
            }
        }
        println!();
    }
    st
}

/// setfattr -n NAME [-v VALUE] FILE... | setfattr -x NAME FILE...
fn setfattr(a: &[String]) -> i32 {
    let (mut name, mut value, mut remove, mut nofollow) = (None::<String>, None::<String>, None::<String>, false);
    let mut files = Vec::new();
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "-n" => { i += 1; name = a.get(i).cloned(); }
            "-v" => { i += 1; value = a.get(i).cloned(); }
            "-x" => { i += 1; remove = a.get(i).cloned(); }
            "-h" => nofollow = true,
            f => files.push(f.to_string()),
        }
        i += 1;
    }
    if files.is_empty() || (name.is_none() && remove.is_none()) { eprintln!("usage: setfattr {{-n name [-v value] | -x name}} file..."); return 2; }
    let raw = |v: &str| -> Vec<u8> {
        if let Some(h) = v.strip_prefix("0x") { (0..h.len() / 2).filter_map(|k| u8::from_str_radix(&h[2 * k..2 * k + 2], 16).ok()).collect() }
        else { v.trim_matches('"').as_bytes().to_vec() }
    };
    let mut st = 0;
    for f in &files {
        let r = match (&remove, &name) {
            (Some(n), _) => sys::removexattr(f, n, nofollow),
            (None, Some(n)) => sys::setxattr(f, n, &raw(value.as_deref().unwrap_or("")), 0, nofollow),
            _ => 0,
        };
        if r < 0 { eprintln!("setfattr: {}: {}", f, sys::strerror(r)); st = 1; }
    }
    st
}

const ACL_TAGS: [(u16, &str); 6] = [(1, "user"), (2, "user"), (4, "group"), (8, "group"), (0x10, "mask"), (0x20, "other")];

fn acl_parse_bin(v: &[u8]) -> Vec<(u16, u16, u32)> {
    if v.len() < 4 { return Vec::new(); }
    v[4..].chunks_exact(8).map(|e| (u16::from_le_bytes([e[0], e[1]]), u16::from_le_bytes([e[2], e[3]]), u32::from_le_bytes([e[4], e[5], e[6], e[7]]))).collect()
}

fn acl_bin(entries: &[(u16, u16, u32)]) -> Vec<u8> {
    let mut e = entries.to_vec();
    e.sort_by_key(|x| (x.0, x.2));
    let mut v = 2u32.to_le_bytes().to_vec();
    for (t, p, id) in e {
        v.extend_from_slice(&t.to_le_bytes());
        v.extend_from_slice(&p.to_le_bytes());
        let id = if t == 2 || t == 8 { id } else { u32::MAX };
        v.extend_from_slice(&id.to_le_bytes());
    }
    v
}

fn perm_str(p: u16) -> String {
    format!("{}{}{}", if p & 4 != 0 { 'r' } else { '-' }, if p & 2 != 0 { 'w' } else { '-' }, if p & 1 != 0 { 'x' } else { '-' })
}

/// The ACL of a file, or the one its mode bits stand for.
fn acl_of(f: &str, default: bool) -> Option<Vec<(u16, u16, u32)>> {
    let name = if default { "system.posix_acl_default" } else { "system.posix_acl_access" };
    if let Ok(v) = sys::getxattr(f, name, false) { return Some(acl_parse_bin(&v)); }
    if default { return None; }
    let m = sys::stat(f).ok()?.mode as u16;
    Some(vec![(1, (m >> 6) & 7, 0), (4, (m >> 3) & 7, 0), (0x20, m & 7, 0)])
}

/// getfacl FILE...
fn getfacl(a: &[String]) -> i32 {
    let mut st = 0;
    for f in a.iter().skip(1).filter(|x| !x.starts_with('-')) {
        let s = match sys::stat(f) { Ok(s) => s, Err(e) => { eprintln!("getfacl: {}: {}", f, sys::strerror(e)); st = 1; continue; } };
        println!("# file: {}", f.trim_start_matches('/'));
        println!("# owner: {}", tnu::users::name_of(s.uid));
        println!("# group: {}", tnu::users::group_name(s.gid));
        for (def, prefix) in [(false, ""), (true, "default:")] {
            let Some(acl) = acl_of(f, def) else { continue };
            let mask = acl.iter().find(|e| e.0 == 0x10).map(|e| e.1);
            for (t, p, id) in &acl {
                let tag = ACL_TAGS.iter().find(|x| x.0 == *t).map_or("?", |x| x.1);
                let q = match t { 2 => tnu::users::name_of(*id), 8 => tnu::users::group_name(*id), _ => String::new() };
                let eff = match (t, mask) { (2 | 4 | 8, Some(m)) if p & !m != 0 => format!("\t#effective:{}", perm_str(p & m)), _ => String::new() };
                println!("{}{}:{}:{}{}", prefix, tag, q, perm_str(*p), eff);
            }
        }
        println!();
    }
    st
}

fn id_of(kind: &str, q: &str) -> Option<u32> {
    if let Ok(n) = q.parse() { return Some(n); }
    if kind == "u" || kind == "user" { return tnu::users::by_name(q).map(|u| u.uid); }
    let g = tnu::fs::read_to_string("/etc/group").ok()?;
    g.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f.len() >= 3 && f[0] == q).and_then(|f| f[2].parse().ok())
}

/// setfacl [-d] {-m ENTRIES | -x ENTRIES | -b | -k} FILE...
/// ENTRIES: u:NAME:rwx,g:NAME:r-x,u::rw-,g::r--,m::rwx,o::---
fn setfacl(a: &[String]) -> i32 {
    let (mut default, mut ops) = (false, Vec::new());
    let mut files = Vec::new();
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "-d" => default = true,
            "-m" | "-x" => { let o = a[i].clone(); i += 1; ops.push((o, a.get(i).cloned().unwrap_or_default())); }
            "-b" | "-k" => ops.push((a[i].clone(), String::new())),
            f => files.push(f.to_string()),
        }
        i += 1;
    }
    if files.is_empty() || ops.is_empty() { eprintln!("usage: setfacl [-d] {{-m acl | -x acl | -b | -k}} file..."); return 2; }
    let mut st = 0;
    for f in &files {
        let mut is_default = default;
        let mut acl = acl_of(f, is_default).unwrap_or_default();
        let mut bad = false;
        for (op, spec) in &ops {
            match op.as_str() {
                "-b" => { acl = acl_of(f, false).unwrap_or_default().into_iter().filter(|e| matches!(e.0, 1 | 4 | 0x20)).collect(); let _ = sys::removexattr(f, "system.posix_acl_default", false); }
                "-k" => { is_default = true; acl.clear(); }
                _ => for ent in spec.split(',').filter(|e| !e.is_empty()) {
                    let mut ent = ent.trim();
                    if let Some(r) = ent.strip_prefix("d:").or_else(|| ent.strip_prefix("default:")) {
                        if !is_default { is_default = true; acl = acl_of(f, true).unwrap_or_else(|| acl_of(f, false).unwrap_or_default()); }
                        ent = r;
                    }
                    let p: Vec<&str> = ent.splitn(3, ':').collect();
                    let (kind, q) = (p[0], p.get(1).copied().unwrap_or(""));
                    let tag = match (kind, q.is_empty()) {
                        ("u" | "user", true) => 1, ("u" | "user", false) => 2, ("g" | "group", true) => 4, ("g" | "group", false) => 8,
                        ("m" | "mask", _) => 0x10, ("o" | "other", _) => 0x20, _ => { eprintln!("setfacl: {}: bad entry", ent); bad = true; break; }
                    };
                    let id = if tag == 2 || tag == 8 { match id_of(kind, q) { Some(n) => n, None => { eprintln!("setfacl: {}: unknown user or group", q); bad = true; break; } } } else { 0 };
                    acl.retain(|e| !(e.0 == tag && (e.2 == id || !(tag == 2 || tag == 8))));
                    if op == "-m" {
                        let ps = p.get(2).copied().unwrap_or("");
                        let perm = ps.chars().fold(0u16, |v, c| v | match c { 'r' => 4, 'w' => 2, 'x' | 'X' => 1, _ => 0 });
                        acl.push((tag, perm, id));
                    }
                }
            }
        }
        if bad { st = 1; continue; }
        if is_default && acl.is_empty() {
            let _ = sys::removexattr(f, "system.posix_acl_default", false);
            continue;
        }
        // named entries need a mask: the union of the group-class permissions
        let named = acl.iter().any(|e| e.0 == 2 || e.0 == 8);
        if named && !acl.iter().any(|e| e.0 == 0x10) {
            let m = acl.iter().filter(|e| matches!(e.0, 2 | 4 | 8)).fold(0, |v, e| v | e.1);
            acl.push((0x10, m, 0));
        }
        if is_default {
            // a default ACL needs the three base entries too
            let base = acl_of(f, false).unwrap_or_default();
            for t in [1u16, 4, 0x20] { if !acl.iter().any(|e| e.0 == t) { if let Some(b) = base.iter().find(|e| e.0 == t) { acl.push(*b); } } }
        }
        let name = if is_default { "system.posix_acl_default" } else { "system.posix_acl_access" };
        let r = sys::setxattr(f, name, &acl_bin(&acl), 0, false);
        if r < 0 { eprintln!("setfacl: {}: {}", f, sys::strerror(r)); st = 1; }
    }
    st
}
