//! FreeTNU coreutils — multi-call binary. Each utility is reached through a
//! hard link named after it (/bin/ls, /bin/cat, ...), or `coreutils <cmd>`.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::io::Reader;
use tnu::{env, fs, process, sys, term, time, users, util};

tnu::entry!(main);

type Util = fn(&[String]) -> i32;

const UTILS: &[(&str, Util)] = &[
    ("arch", arch), ("base64", base64), ("basename", basename), ("cal", cal), ("cat", cat), ("chmod", chmod),
    ("chown", chown), ("clear", clear), ("cmp", cmp), ("cp", cp), ("cut", cut), ("date", date), ("dd", dd), ("df", df),
    ("diff", diff), ("dirname", dirname), ("dmesg", dmesg), ("du", du), ("echo", echo), ("env", envcmd),
    ("expr", expr), ("false", |_| 1), ("fetch", fetch), ("file", file), ("find", find), ("free", free), ("grep", grep),
    ("groups", groups), ("head", head), ("hexdump", xxd), ("hostname", hostname), ("id", id), ("kill", kill),
    ("killall", killall), ("less", more), ("ln", ln), ("loadkeys", loadkeys), ("kbdmap", kbdmap), ("tzsetup", tzsetup), ("getfattr", getfattr), ("setfattr", setfattr), ("getfacl", getfacl), ("setfacl", setfacl), ("logname", whoami), ("ls", ls),
    ("lsblk", lsblk), ("pgrep", pgrep), ("pkill", pgrep), ("egrep", grep), ("lspci", lspci), ("mkdir", mkdir), ("mktemp", mktemp), ("more", more), ("mount", mount),
    ("mv", mv), ("nl", nl), ("nproc", |_| { println!("{}", tnu::util::ncpus()); 0 }), ("printenv", printenv), ("printf", printf),
    ("ps", ps), ("pwd", |_| { println!("{}", sys::getcwd()); 0 }), ("readlink", readlink), ("realpath", realpath),
    ("reset", |_| { print!("\x1bc"); term::cooked(); 0 }), ("rev", rev), ("rm", rm), ("rmdir", rmdir), ("seq", seq),
    ("sha256sum", sha256sum), ("sleep", sleep), ("sort", sort), ("stat", stat), ("stty", stty), ("sysctl", sysctl), ("sync", |_| { tnu::sys::sync(); 0 }), ("ktrace", ktrace),
    ("tail", tail), ("tar", tar), ("tee", tee), ("test", test), ("[", test), ("top", top), ("touch", touch),
    ("tr", tr), ("true", |_| 0), ("tty", |_| { match sys::readlink("/proc/self/fd/0") { Ok(p) if p.starts_with("/dev/") => { println!("{}", if p == "/dev/console" { "/dev/tty1" } else { &p }); 0 } _ => { println!("not a tty"); 1 } } }), ("umount", umount),
    ("uname", uname), ("uniq", uniq), ("uptime", uptime), ("users", whoami), ("watch", watch), ("wc", wc),
    ("which", which), ("who", who), ("whoami", whoami), ("xargs", xargs), ("xxd", xxd), ("yes", yes),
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

fn ls(a: &[String]) -> i32 {
    let o = opts(a, "");
    let long = o.has('l'); let all = o.has('a') || o.has('A'); let human = o.has('h'); let one = o.has('1');
    let rec = o.has('R'); let dir_only = o.has('d'); let sort_t = o.has('t'); let sort_s = o.has('S'); let rev = o.has('r'); let classify = o.has('F');
    let color = tnu::io::is_tty(1) && !o.lng("color=never");
    let targets = if o.rest.is_empty() { vec![String::from(".")] } else { o.rest.clone() };
    let mut st = 0;
    let multi = targets.len() > 1 || rec;
    let (cols, _) = term::size();
    fn paint(name: &str, s: &sys::Stat, color: bool, classify: bool) -> String {
        let suffix = if classify { if s.is_dir() { "/" } else if s.is_link() { "@" } else if s.mode & 0o111 != 0 && s.is_file() { "*" } else { "" } } else { "" };
        if !color { return format!("{}{}", name, suffix); }
        let c = if s.is_dir() { "\x1b[1;34m" } else if s.is_link() { "\x1b[1;36m" } else if s.mode & sys::S_IFMT == sys::S_IFCHR { "\x1b[1;33m" }
            else if s.mode & 0o111 != 0 { "\x1b[1;32m" } else if name.ends_with(".tpkg") || name.ends_with(".tar") { "\x1b[1;31m" } else { "" };
        if c.is_empty() { format!("{}{}", name, suffix) } else { format!("{}{}\x1b[0m{}", c, name, suffix) }
    }
    let mut queue: Vec<String> = targets;
    let mut first = true;
    while !queue.is_empty() {
        let t = queue.remove(0);
        let Ok(tst) = sys::lstat(&t) else { st = err("ls", &format!("cannot access '{}'", t), -2); continue };
        let mut entries: Vec<(String, String, sys::Stat)> = Vec::new();
        let is_listing = tst.is_dir() && !dir_only || (sys::stat(&t).map(|s| s.is_dir()).unwrap_or(false) && !dir_only && !long);
        if is_listing {
            let Ok(es) = fs::read_dir(&t) else { st = err("ls", &t, -13); continue };
            if all && o.has('a') { entries.push((String::from("."), t.clone(), sys::stat(&t).unwrap_or_default())); entries.push((String::from(".."), fs::join(&t, ".."), sys::stat(&fs::join(&t, "..")).unwrap_or_default())); }
            for e in es { if !all && e.name.starts_with('.') { continue; } let p = fs::join(&t, &e.name); let s = sys::lstat(&p).unwrap_or_default(); entries.push((e.name, p, s)); }
        } else { entries.push((t.clone(), t.clone(), tst)); }
        entries.sort_by(|x, y| if sort_t { y.2.mtime.cmp(&x.2.mtime) } else if sort_s { y.2.size.cmp(&x.2.size) } else { x.0.to_lowercase().cmp(&y.0.to_lowercase()) });
        if rev { entries.reverse(); }
        if multi && is_listing { if !first { println!(); } println!("{}:", t); }
        first = false;
        if long {
            if is_listing { let total: u64 = entries.iter().map(|e| (e.2.size + 1023) / 1024).sum(); println!("total {}", total); }
            let wl = entries.iter().map(|e| format!("{}", e.2.nlink).len()).max().unwrap_or(1);
            let ws = entries.iter().map(|e| if human { util::human_size(e.2.size).len() } else { format!("{}", e.2.size).len() }).max().unwrap_or(1);
            for (name, path, s) in &entries {
                let size = if human { util::human_size(s.size) } else { format!("{}", s.size) };
                let mut line = format!("{} {:>wl$} {:<8} {:<8} {:>ws$} {} {}", util::mode_string(s.mode), s.nlink, users::name_of(s.uid), users::group_name(s.gid), size, time::format_short(s.mtime), paint(name, s, color, classify), wl = wl, ws = ws);
                if s.is_link() { if let Ok(t) = sys::readlink(path) { line.push_str(&format!(" -> {}", t)); } }
                println!("{}", line);
            }
        } else if one || !tnu::io::is_tty(1) {
            for (name, _, s) in &entries { println!("{}", paint(name, s, color, classify)); }
        } else {
            let w = entries.iter().map(|e| e.0.chars().count() + if classify { 1 } else { 0 }).max().unwrap_or(1) + 2;
            let per = (cols / w).max(1);
            let rows = (entries.len() + per - 1) / per;
            for r in 0..rows {
                let mut line = String::new();
                for c in 0..per {
                    let idx = c * rows + r;
                    if let Some((name, _, s)) = entries.get(idx) {
                        let pad = w - name.chars().count() - if classify && paint(name, s, false, true).len() > name.len() { 1 } else { 0 };
                        line.push_str(&paint(name, s, color, classify));
                        if c + 1 < per { for _ in 0..pad { line.push(' '); } }
                    }
                }
                println!("{}", line.trim_end());
            }
        }
        if rec { for (name, path, s) in &entries { if s.is_dir() && name != "." && name != ".." && is_listing { queue.push(path.clone()); } } }
    }
    st
}

fn cat(a: &[String]) -> i32 {
    let o = opts(a, "");
    let number = o.has('n');
    let mut n = 1;
    let files = if o.rest.is_empty() { vec![String::from("-")] } else { o.rest.clone() };
    let mut st = 0;
    for f in &files {
        let fd = if f == "-" { 0 } else { if fs::is_dir(f) { st = err("cat", f, -21); continue; } let r = sys::open(f, sys::O_RDONLY, 0); if r < 0 { st = err("cat", f, r); continue; } r as i32 };
        if number {
            let mut rd = Reader::new(fd);
            while let Some(l) = rd.read_line() { println!("{:6}\t{}", n, l); n += 1; }
        } else {
            tnu::io::flush();
            let mut buf = vec![0u8; 16384];
            loop { let k = sys::read(fd, &mut buf); if k <= 0 { break; } if !tnu::io::write_all(1, &buf[..k as usize]) { break; } }
        }
        if fd != 0 { sys::close(fd); }
    }
    st
}

fn mkdir(a: &[String]) -> i32 {
    let o = opts(a, "m");
    let mode = o.val('m').and_then(|m| u32::from_str_radix(m, 8).ok()).unwrap_or(0o755);
    let mut st = 0;
    if o.rest.is_empty() { eprintln!("mkdir: missing operand"); return 1; }
    for p in &o.rest {
        let r = if o.has('p') { fs::mkdir_p(p, mode).err().unwrap_or(0) } else { sys::mkdir(p, mode).min(0) };
        if r < 0 { st = err("mkdir", &format!("cannot create directory '{}'", p), r); } else if o.has('v') { println!("mkdir: created directory '{}'", p); }
    }
    st
}

fn rmdir(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut st = 0;
    for p in &o.rest { let r = sys::rmdir(p); if r < 0 { st = err("rmdir", &format!("failed to remove '{}'", p), r); } }
    st
}

fn rm(a: &[String]) -> i32 {
    let o = opts(a, "");
    let (rec, force, verbose) = (o.has('r') || o.has('R'), o.has('f'), o.has('v'));
    let mut st = 0;
    if o.rest.is_empty() && !force { eprintln!("rm: missing operand"); return 1; }
    for p in &o.rest {
        if p == "/" || p == "/*" { eprintln!("rm: refusing to remove '/' (use tnusnap rollback instead)"); st = 1; continue; }
        let Ok(s) = sys::lstat(p) else { if !force { st = err("rm", &format!("cannot remove '{}'", p), -2); } continue };
        let r = if s.is_dir() { if !rec { eprintln!("rm: cannot remove '{}': Is a directory", p); st = 1; continue; } fs::remove_all(p).err().unwrap_or(0) } else { sys::unlink(p).min(0) };
        if r < 0 { if !force { st = err("rm", &format!("cannot remove '{}'", p), r); } } else if verbose { println!("removed '{}'", p); }
    }
    st
}

fn cp(a: &[String]) -> i32 {
    let o = opts(a, "");
    let rec = o.has('r') || o.has('R') || o.has('a');
    if o.rest.len() < 2 { eprintln!("cp: missing destination file operand"); return 1; }
    let (srcs, dst) = o.rest.split_at(o.rest.len() - 1);
    let dst = &dst[0];
    let dst_dir = fs::is_dir(dst);
    if srcs.len() > 1 && !dst_dir { eprintln!("cp: target '{}' is not a directory", dst); return 1; }
    let mut st = 0;
    for s in srcs {
        let target = if dst_dir { fs::join(dst, fs::basename(s)) } else { dst.clone() };
        if o.has('n') && fs::exists(&target) { continue; }
        let r = if fs::is_dir(s) { if !rec { eprintln!("cp: -r not specified; omitting directory '{}'", s); st = 1; continue; } fs::copy_tree(s, &target) } else { fs::copy_file(s, &target) };
        match r { Err(e) => st = err("cp", s, e), Ok(()) => if o.has('v') { println!("'{}' -> '{}'", s, target); } }
    }
    st
}

fn mv(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.rest.len() < 2 { eprintln!("mv: missing destination file operand"); return 1; }
    let (srcs, dst) = o.rest.split_at(o.rest.len() - 1);
    let dst = &dst[0];
    let dst_dir = fs::is_dir(dst);
    let mut st = 0;
    for s in srcs {
        let target = if dst_dir { fs::join(dst, fs::basename(s)) } else { dst.clone() };
        let r = sys::rename(s, &target);
        if r < 0 { st = err("mv", &format!("cannot move '{}' to '{}'", s, target), r); } else if o.has('v') { println!("renamed '{}' -> '{}'", s, target); }
    }
    st
}

fn ln(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.rest.is_empty() { eprintln!("ln: missing file operand"); return 1; }
    let target = &o.rest[0];
    let link = o.rest.get(1).cloned().unwrap_or_else(|| fs::basename(target).to_string());
    let link = if fs::is_dir(&link) { fs::join(&link, fs::basename(target)) } else { link };
    if o.has('f') { sys::unlink(&link); }
    let r = if o.has('s') { sys::symlink(target, &link) } else { sys::link(target, &link) };
    if r < 0 { return err("ln", &format!("failed to create link '{}'", link), r); }
    0
}

fn touch(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut st = 0;
    for p in &o.rest {
        let fd = sys::open(p, sys::O_WRONLY | sys::O_CREAT, 0o644);
        if fd < 0 { st = err("touch", p, fd); continue; }
        sys::write(fd as i32, &[]);
        sys::close(fd as i32);
    }
    st
}

fn chmod(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.rest.len() < 2 { eprintln!("chmod: missing operand"); return 1; }
    let spec = &o.rest[0];
    let mut st = 0;
    for p in &o.rest[1..] {
        let Ok(s) = sys::stat(p) else { st = err("chmod", p, -2); continue };
        let mut mode = s.mode & 0o7777;
        if let Ok(m) = u32::from_str_radix(spec, 8) { mode = m; }
        else {
            for clause in spec.split(',') {
                let who_end = clause.find(|c| "+-=".contains(c)).unwrap_or(0);
                let who = &clause[..who_end]; let op = clause[who_end..].chars().next().unwrap_or('+'); let perms = &clause[who_end + 1..];
                let mut bits = 0;
                for c in perms.chars() { bits |= match c { 'r' => 0o444, 'w' => 0o222, 'x' => 0o111, 's' => 0o4000, 't' => 0o1000, _ => 0 }; }
                let mut mask = 0;
                if who.is_empty() || who.contains('a') { mask = 0o7777; }
                if who.contains('u') { mask |= 0o4700; } if who.contains('g') { mask |= 0o2070; } if who.contains('o') { mask |= 0o1007; }
                let b = bits & mask;
                match op { '+' => mode |= b, '-' => mode &= !b, _ => mode = (mode & !mask) | b }
            }
        }
        let r = sys::chmod(p, mode);
        if r < 0 { st = err("chmod", p, r); }
    }
    st
}

fn chown(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.rest.len() < 2 { eprintln!("chown: missing operand"); return 1; }
    let (u, g) = match o.rest[0].split_once(':') { Some((u, g)) => (u, Some(g)), None => (o.rest[0].as_str(), None) };
    // u32::MAX leaves the id as it is: only for a part that was not given
    let uid = if u.is_empty() { u32::MAX } else {
        match u.parse().ok().or_else(|| users::by_name(u).map(|x| x.uid)) { Some(n) => n, None => { eprintln!("chown: invalid user: '{}'", u); return 1; } }
    };
    let gid = match g {
        None => u32::MAX,
        // `user:` means the user's own group
        Some("") => if u.is_empty() { u32::MAX } else { users::by_uid(uid).map(|x| x.gid).unwrap_or(u32::MAX) },
        Some(g) => match g.parse().ok().or_else(|| users::gid_by_name(g)) { Some(n) => n, None => { eprintln!("chown: invalid group: '{}'", g); return 1; } },
    };
    let mut st = 0;
    fn walk(p: &str, uid: u32, gid: u32, rec: bool) -> i64 {
        let r = sys::chown(p, uid, gid);
        if rec && fs::is_dir(p) { if let Ok(es) = fs::read_dir(p) { for e in es { walk(&fs::join(p, &e.name), uid, gid, rec); } } }
        r
    }
    for p in &o.rest[1..] { let r = walk(p, uid, gid, o.has('R')); if r < 0 { st = err("chown", p, r); } }
    st
}

fn stat(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut st = 0;
    for p in &o.rest {
        match sys::lstat(p) {
            Ok(s) => {
                let kind = if s.is_dir() { "directory" } else if s.is_link() { "symbolic link" } else if s.mode & sys::S_IFMT == sys::S_IFCHR { "character special file" } else { "regular file" };
                println!("  File: {}", p);
                println!("  Size: {:<12} Links: {:<6} Type: {}", s.size, s.nlink, kind);
                println!(" Inode: {:<12} Device: tnuramfs", s.ino);
                println!("Access: ({:04o}/{})  Uid: ({:>5}/{:>8})   Gid: ({:>5}/{:>8})", s.mode & 0o7777, util::mode_string(s.mode), s.uid, users::name_of(s.uid), s.gid, users::group_name(s.gid));
                println!("Modify: {}", time::format_iso(s.mtime));
            }
            Err(e) => st = err("stat", p, e),
        }
    }
    st
}

fn du(a: &[String]) -> i32 {
    let o = opts(a, "d");
    let human = o.has('h'); let summary = o.has('s');
    fn size(p: &str, depth: usize, max: usize, human: bool, summary: bool) -> u64 {
        let Ok(s) = sys::lstat(p) else { return 0 };
        let mut t = s.size;
        if s.is_dir() {
            if let Ok(es) = fs::read_dir(p) { for e in es { t += size(&fs::join(p, &e.name), depth + 1, max, human, summary); } }
            if !summary && depth <= max { println!("{}\t{}", if human { util::human_size(t) } else { format!("{}", (t + 1023) / 1024) }, p); }
        }
        t
    }
    let max = o.val('d').and_then(|d| d.parse().ok()).unwrap_or(usize::MAX);
    let targets = if o.rest.is_empty() { vec![String::from(".")] } else { o.rest.clone() };
    for t in &targets { let s = size(t, 0, max, human, summary); if summary || !fs::is_dir(t) { println!("{}\t{}", if human { util::human_size(s) } else { format!("{}", (s + 1023) / 1024) }, t); } }
    0
}

fn df(a: &[String]) -> i32 {
    let o = opts(a, "");
    let si = sys::sysinfo();
    let total = si.total_kb * 1024; let used = si.fs_bytes;
    let f = |v: u64| if o.has('h') { util::human_size(v) } else { format!("{}", v / 1024) };
    println!("{:<14} {:>10} {:>10} {:>10} {:>5} {}", "Filesystem", if o.has('h') { "Size" } else { "1K-blocks" }, "Used", "Avail", "Use%", "Mounted on");
    let root = fs::read_to_string("/proc/rootimage").unwrap_or_default();
    let field = |k: &str| root.lines().find_map(|l| l.strip_prefix(k)).and_then(|v| v.parse::<u64>().ok()).unwrap_or(0);
    if root.lines().any(|l| l == "fs=ext3") {
        let bs = field("block_size=");
        let (t, fr) = (field("blocks=") * bs, field("free_blocks=") * bs);
        let dev = root.lines().find_map(|l| l.strip_prefix("device=")).unwrap_or("/dev/root");
        println!("{:<14} {:>10} {:>10} {:>10} {:>4}% {}", dev, f(t), f(t - fr), f(fr), (t - fr) * 100 / t.max(1), "/");
        println!("{:<14} {:>10} {:>10} {:>10} {:>4}% {}", "tmpfs", f(total), f(0), f(total), 0, "/tmp");
    } else {
        println!("{:<14} {:>10} {:>10} {:>10} {:>4}% {}", "tnuramfs", f(total), f(used), f(total.saturating_sub(used)), used * 100 / total.max(1), "/");
    }
    println!("{:<14} {:>10} {:>10} {:>10} {:>4}% {}", "devfs", f(0), f(0), f(0), 0, "/dev");
    println!("{:<14} {:>10} {:>10} {:>10} {:>4}% {}", "proc", f(0), f(0), f(0), 0, "/proc");
    // mounted volumes (USB sticks, other disks)
    for l in fs::read_to_string("/proc/mounts").unwrap_or_default().lines() {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() < 3 || !w[0].starts_with("/dev/") || w[1] == "/" { continue; }
        if let Ok((bs, blocks, free)) = sys::statfs(w[1]) {
            let (t, fr) = (blocks * bs, free * bs);
            println!("{:<14} {:>10} {:>10} {:>10} {:>4}% {}", w[0], f(t), f(t - fr.min(t)), f(fr), (t - fr.min(t)) * 100 / t.max(1), w[1]);
        }
    }
    0
}

fn find(a: &[String]) -> i32 {
    let mut roots = Vec::new(); let mut i = 1;
    while i < a.len() && !a[i].starts_with('-') { roots.push(a[i].clone()); i += 1; }
    if roots.is_empty() { roots.push(String::from(".")); }
    let (mut name, mut kind, mut maxd, mut iname) = (None, None, usize::MAX, false);
    while i < a.len() {
        match a[i].as_str() {
            "-name" => { name = a.get(i + 1).cloned(); i += 1; }
            "-iname" => { name = a.get(i + 1).map(|s| s.to_lowercase()); iname = true; i += 1; }
            "-type" => { kind = a.get(i + 1).cloned(); i += 1; }
            "-maxdepth" => { maxd = a.get(i + 1).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX); i += 1; }
            "-print" => {}
            x => { eprintln!("find: unknown predicate '{}'", x); return 1; }
        }
        i += 1;
    }
    fn walk(p: &str, d: usize, name: &Option<String>, iname: bool, kind: &Option<String>, maxd: usize) {
        let Ok(s) = sys::lstat(p) else { return };
        let base = fs::basename(p);
        let nm = name.as_ref().map_or(true, |n| util::glob_match(n, &if iname { base.to_lowercase() } else { base.to_string() }));
        let km = kind.as_ref().map_or(true, |k| match k.as_str() { "d" => s.is_dir(), "f" => s.is_file(), "l" => s.is_link(), _ => true });
        if nm && km { println!("{}", p); }
        if s.is_dir() && d < maxd { if let Ok(mut es) = fs::read_dir(p) { es.sort_by(|a, b| a.name.cmp(&b.name)); for e in es { walk(&fs::join(p, &e.name), d + 1, name, iname, kind, maxd); } } }
    }
    for r in &roots { walk(r.trim_end_matches('/').is_empty().then(|| "/").unwrap_or(r.trim_end_matches('/')), 0, &name, iname, &kind, maxd); }
    0
}

fn readlink(a: &[String]) -> i32 {
    let o = opts(a, "");
    if o.has('f') { return realpath(a); }
    let mut st = 0;
    for p in &o.rest { match sys::readlink(p) { Ok(t) => println!("{}", t), Err(_) => st = 1 } }
    st
}

fn realpath(a: &[String]) -> i32 {
    let o = opts(a, "");
    let cwd = sys::getcwd();
    for p in &o.rest {
        let mut parts: Vec<String> = Vec::new();
        let full = if p.starts_with('/') { p.clone() } else { format!("{}/{}", cwd, p) };
        for c in full.split('/') { match c { "" | "." => {} ".." => { parts.pop(); } x => parts.push(x.to_string()) } }
        println!("/{}", parts.join("/"));
    }
    0
}

fn mktemp(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut b = [0u8; 6];
    if let Ok(f) = fs::File::open("/dev/urandom") { sys::read(f.fd, &mut b); }
    let sfx: String = b.iter().map(|x| (b'a' + x % 26) as char).collect();
    let p = format!("/tmp/tmp.{}", sfx);
    let r = if o.has('d') { sys::mkdir(&p, 0o700) } else { sys::open(&p, sys::O_CREAT | sys::O_WRONLY | sys::O_EXCL, 0o600) };
    if r < 0 { return err("mktemp", &p, r); }
    if !o.has('d') { sys::close(r as i32); }
    println!("{}", p);
    0
}

fn file(a: &[String]) -> i32 {
    for p in &a[1..] {
        let Ok(s) = sys::lstat(p) else { println!("{}: cannot open", p); continue };
        let desc = if s.is_dir() { String::from("directory") } else if s.is_link() { format!("symbolic link to {}", sys::readlink(p).unwrap_or_default()) }
            else if s.mode & sys::S_IFMT == sys::S_IFCHR { String::from("character special") }
            else {
                let d = fs::read(p).unwrap_or_default();
                if d.is_empty() { String::from("empty") }
                else if d.starts_with(b"\x7fELF") { String::from("ELF 64-bit LSB executable, x86-64, statically linked, FreeTNU") }
                else if d.starts_with(b"#!") { format!("script, interpreter {}", String::from_utf8_lossy(&d[2..d.iter().position(|&c| c == b'\n').unwrap_or(d.len()).min(64)]).trim()) }
                else if d.len() > 262 && &d[257..262] == b"ustar" { if p.ends_with(".tpkg") { String::from("FreeTNU package (tpkg, ustar)") } else { String::from("POSIX tar archive") } }
                else if core::str::from_utf8(&d).is_ok() { String::from("UTF-8 text") }
                else { String::from("data") }
            };
        println!("{}: {}", p, desc);
    }
    0
}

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
    if a.len() < 2 { eprintln!("printf: missing operand"); return 1; }
    let fmt = unescape(&a[1]);
    let mut args = a[2..].iter();
    let mut out = String::new();
    loop {
        let mut it = fmt.chars().peekable();
        let mut consumed = false;
        while let Some(c) = it.next() {
            if c != '%' { out.push(c); continue; }
            let mut spec = String::new();
            while let Some(&n) = it.peek() { if "-0123456789.".contains(n) { spec.push(n); it.next(); } else { break; } }
            let conv = it.next().unwrap_or('%');
            let width: usize = spec.trim_start_matches('-').split('.').next().and_then(|w| w.parse().ok()).unwrap_or(0);
            let left = spec.starts_with('-'); let zero = spec.starts_with('0');
            let val = match conv {
                '%' => String::from("%"),
                's' => { consumed = true; args.next().cloned().unwrap_or_default() }
                'd' | 'i' => { consumed = true; format!("{}", args.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0)) }
                'x' => { consumed = true; format!("{:x}", args.next().and_then(|s| s.parse::<i64>().ok()).unwrap_or(0)) }
                'c' => { consumed = true; args.next().and_then(|s| s.chars().next()).map(String::from).unwrap_or_default() }
                _ => format!("%{}", conv),
            };
            let pad = width.saturating_sub(val.chars().count());
            if left { out.push_str(&val); for _ in 0..pad { out.push(' '); } }
            else { for _ in 0..pad { out.push(if zero { '0' } else { ' ' }); } out.push_str(&val); }
        }
        if !consumed || args.len() == 0 { break; }
    }
    print!("{}", out);
    0
}

fn head(a: &[String]) -> i32 {
    let o = opts(a, "nc#");
    let mut n: usize = o.val('n').and_then(|v| v.parse().ok()).unwrap_or(10);
    for r in &o.rest { if let Some(x) = r.strip_prefix('-').and_then(|x| x.parse().ok()) { n = x; } }
    let files: Vec<String> = o.rest.iter().filter(|r| !(r.starts_with('-') && r.len() > 1)).cloned().collect();
    let multi = files.len() > 1;
    let files = if files.is_empty() { vec![String::from("-")] } else { files };
    let mut st = 0;
    for f in &files {
        let fd = if f == "-" { 0 } else { let r = sys::open(f, sys::O_RDONLY, 0); if r < 0 { st = err("head", f, r); continue; } r as i32 };
        if multi { println!("==> {} <==", f); }
        if let Some(c) = o.val('c').and_then(|v| v.parse::<usize>().ok()) {
            let mut buf = vec![0u8; c]; let mut got = 0;
            while got < c { let k = sys::read(fd, &mut buf[got..]); if k <= 0 { break; } got += k as usize; }
            tnu::io::flush(); tnu::io::write_all(1, &buf[..got]);
        } else {
            let mut rd = Reader::new(fd);
            for _ in 0..n { match rd.read_line() { Some(l) => println!("{}", l), None => break } }
        }
        if fd != 0 { sys::close(fd); }
    }
    st
}

fn tail(a: &[String]) -> i32 {
    let o = opts(a, "n#");
    let mut n: usize = o.val('n').and_then(|v| v.trim_start_matches('+').parse().ok()).unwrap_or(10);
    for r in &o.rest { if let Some(x) = r.strip_prefix('-').and_then(|x| x.parse().ok()) { n = x; } }
    let files: Vec<String> = o.rest.iter().filter(|r| !(r.starts_with('-') && r.len() > 1)).cloned().collect();
    let st = for_inputs("tail", &files, |_, d| {
        let ls = lines_of(&d);
        for l in &ls[ls.len().saturating_sub(n)..] { println!("{}", l); }
    });
    if o.has('f') {
        if let Some(f) = files.last() {
            let mut size = sys::stat(f).map(|s| s.size).unwrap_or(0);
            loop {
                sys::sleep_ms(500);
                let ns = sys::stat(f).map(|s| s.size).unwrap_or(0);
                if ns > size { if let Ok(d) = fs::read(f) { tnu::io::flush(); tnu::io::write_all(1, &d[size as usize..]); } size = ns; }
            }
        }
    }
    st
}

fn wc(a: &[String]) -> i32 {
    let o = opts(a, "");
    let (l, w, c) = (o.has('l'), o.has('w'), o.has('c') || o.has('m'));
    let all = !l && !w && !c;
    let mut tot = (0, 0, 0);
    let n = o.rest.len();
    let st = for_inputs("wc", &o.rest, |name, d| {
        let s = String::from_utf8_lossy(&d);
        let (nl, nw, nc) = (d.iter().filter(|&&b| b == b'\n').count(), s.split_whitespace().count(), d.len());
        tot = (tot.0 + nl, tot.1 + nw, tot.2 + nc);
        let mut out = String::new();
        if l || all { out.push_str(&format!("{:>7} ", nl)); } if w || all { out.push_str(&format!("{:>7} ", nw)); } if c || all { out.push_str(&format!("{:>7} ", nc)); }
        println!("{}{}", out, if name == "-" { "" } else { name });
    });
    if n > 1 { println!("{:>7} {:>7} {:>7} total", tot.0, tot.1, tot.2); }
    st
}

fn grep(a: &[String]) -> i32 {
    let o = opts(a, "e");
    let (ic, inv, num, cnt, list, rec, quiet, word) = (o.has('i'), o.has('v'), o.has('n'), o.has('c'), o.has('l'), o.has('r') || o.has('R'), o.has('q'), o.has('w'));
    let (fixed, xline, only) = (o.has('F'), o.has('x'), o.has('o'));
    let ext = o.has('E') || fs::basename(&a[0]) == "egrep";
    let mut rest = o.rest.clone();
    let pat = match o.val('e') { Some(p) => p.to_string(), None => { if rest.is_empty() { eprintln!("Usage: grep [-EFivnclrqwxo] PATTERN [FILE...]"); return 2; } rest.remove(0) } };
    let color = tnu::io::is_tty(1);
    // -F: fixed strings; otherwise a POSIX basic (or, with -E, extended) regex
    let src = if fixed { pat.chars().map(|c| if "\\.[]*+?{}()|^$".contains(c) { format!("\\{}", c) } else { c.to_string() }).collect::<String>() } else { pat.clone() };
    let fixed_ext = fixed || ext;
    let src = if word { if fixed_ext { format!("\\b({})\\b", src) } else { format!("\\b\\({}\\)\\b", src) } } else { src };
    let re = match tnu::regex::Regex::new(&src, fixed_ext, ic) { Ok(r) => r, Err(e) => { eprintln!("grep: {}: {}", pat, e); return 2; } };
    let matches = |line: &str| -> bool { (if xline { re.full_match(line) } else { re.is_match(line) }) != inv };
    let mut files = Vec::new();
    fn collect(p: &str, out: &mut Vec<String>) { if fs::is_dir(p) { if let Ok(es) = fs::read_dir(p) { for e in es { collect(&fs::join(p, &e.name), out); } } } else { out.push(p.to_string()); } }
    for r in &rest { if rec { collect(r, &mut files); } else { files.push(r.clone()); } }
    if rec && rest.is_empty() { collect(".", &mut files); }
    let multi = files.len() > 1;
    let mut found = false;
    let st = for_inputs("grep", &files, |name, d| {
        let mut c = 0;
        for (i, line) in String::from_utf8_lossy(&d).lines().enumerate() {
            if !matches(line) { continue; }
            found = true; c += 1;
            if quiet || cnt || list { continue; }
            let mut out = String::new();
            if multi { out.push_str(&if color { format!("\x1b[35m{}\x1b[36m:\x1b[0m", name) } else { format!("{}:", name) }); }
            if num { out.push_str(&if color { format!("\x1b[32m{}\x1b[36m:\x1b[0m", i + 1) } else { format!("{}:", i + 1) }); }
            // matches, highlighted on a terminal (-o: only the matches, one per line)
            let ch: Vec<char> = line.chars().collect();
            let mut spans = Vec::new();
            if !inv && (color || only) && !xline {
                let mut pos = 0;
                while pos <= ch.len() {
                    match re.find_chars(&ch[pos..]) {
                        Some((s0, e0)) => { spans.push((pos + s0, pos + e0)); pos += if e0 > s0 { e0 } else { s0 + 1 }; }
                        None => break,
                    }
                }
            }
            if only {
                for (s0, e0) in spans.iter().filter(|(s0, e0)| e0 > s0) {
                    let m: String = ch[*s0..*e0].iter().collect();
                    println!("{}{}", out, if color { format!("\x1b[1;31m{}\x1b[0m", m) } else { m });
                }
                continue;
            }
            if color && !spans.is_empty() {
                let mut pos = 0;
                for (s0, e0) in spans.iter().filter(|(s0, e0)| e0 > s0) {
                    out.extend(ch[pos..*s0].iter());
                    out.push_str("\x1b[1;31m"); out.extend(ch[*s0..*e0].iter()); out.push_str("\x1b[0m");
                    pos = *e0;
                }
                out.extend(ch[pos..].iter());
            } else { out.push_str(line); }
            println!("{}", out);
        }
        if cnt { if multi { println!("{}:{}", name, c); } else { println!("{}", c); } }
        if list && c > 0 { println!("{}", name); }
    });
    if st != 0 { 2 } else if found { 0 } else { 1 }
}

/// pgrep / pkill [-SIGNAL] [-x] [-f] [-l] [-u USER] PATTERN: processes by name (or command line)
fn pgrep(a: &[String]) -> i32 {
    let kill = fs::basename(&a[0]) == "pkill";
    let mut sig = 15;
    let mut args: Vec<String> = Vec::new();
    for x in a.iter() {
        if kill && x.len() > 1 && x.starts_with('-') && x[1..].chars().all(|c| c.is_ascii_digit()) { sig = x[1..].parse().unwrap_or(15); continue; }
        if kill && x.len() > 1 && x.starts_with('-') && x[1..].chars().all(|c| c.is_ascii_uppercase()) {
            sig = match x[1..].trim_start_matches("SIG") { "HUP" => 1, "INT" => 2, "QUIT" => 3, "KILL" => 9, "USR1" => 10, "USR2" => 12, "TERM" => 15, "CONT" => 18, "STOP" => 19, _ => 15 };
            continue;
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

fn sort(a: &[String]) -> i32 {
    let o = opts(a, "kt");
    let mut all = Vec::new();
    let st = for_inputs("sort", &o.rest, |_, d| all.extend(lines_of(&d)));
    let key = o.val('k').and_then(|k| k.split(',').next().and_then(|x| x.parse::<usize>().ok()));
    let sep = o.val('t').and_then(|t| t.chars().next());
    let field = |l: &String| -> String { match key { Some(k) => { let f: Vec<&str> = match sep { Some(c) => l.split(c).collect(), None => l.split_whitespace().collect() }; f.get(k - 1).map(|s| s.to_string()).unwrap_or_default() } None => l.clone() } };
    if o.has('n') { all.sort_by(|x, y| { let p = |s: String| s.trim().split(|c: char| !c.is_ascii_digit() && c != '-' && c != '.').next().and_then(|n| n.parse::<f64>().ok()).unwrap_or(0.0); p(field(x)).partial_cmp(&p(field(y))).unwrap_or(core::cmp::Ordering::Equal) }); }
    else if o.has('f') { all.sort_by(|x, y| field(x).to_lowercase().cmp(&field(y).to_lowercase())); }
    else { all.sort_by(|x, y| field(x).cmp(&field(y))); }
    if o.has('r') { all.reverse(); }
    if o.has('u') { all.dedup(); }
    for l in all { println!("{}", l); }
    st
}

fn uniq(a: &[String]) -> i32 {
    let o = opts(a, "");
    let mut lines = Vec::new();
    let st = for_inputs("uniq", &o.rest[..o.rest.len().min(1)], |_, d| lines = lines_of(&d));
    let mut i = 0;
    while i < lines.len() {
        let mut j = i + 1;
        while j < lines.len() && (lines[j] == lines[i] || (o.has('i') && lines[j].to_lowercase() == lines[i].to_lowercase())) { j += 1; }
        let n = j - i;
        if (!o.has('d') || n > 1) && (!o.has('u') || n == 1) { if o.has('c') { println!("{:>7} {}", n, lines[i]); } else { println!("{}", lines[i]); } }
        i = j;
    }
    st
}

fn cut(a: &[String]) -> i32 {
    let o = opts(a, "dfc");
    let delim = o.val('d').and_then(|d| d.chars().next()).unwrap_or('\t');
    let parse = |s: &str| -> Vec<(usize, usize)> { s.split(',').filter_map(|r| { let (x, y) = match r.split_once('-') { Some((x, y)) => (x.parse().unwrap_or(1), y.parse().unwrap_or(usize::MAX)), None => { let v = r.parse().ok()?; (v, v) } }; Some((x, y)) }).collect() };
    let in_r = |i: usize, rs: &[(usize, usize)]| rs.iter().any(|&(x, y)| i >= x && i <= y);
    for_inputs("cut", &o.rest, |_, d| {
        for l in String::from_utf8_lossy(&d).lines() {
            if let Some(f) = o.val('f') {
                let rs = parse(f);
                if !l.contains(delim) { if !o.has('s') { println!("{}", l); } continue; }
                let parts: Vec<&str> = l.split(delim).enumerate().filter(|(i, _)| in_r(i + 1, &rs)).map(|(_, p)| p).collect();
                println!("{}", parts.join(&delim.to_string()));
            } else if let Some(c) = o.val('c') {
                let rs = parse(c);
                println!("{}", l.chars().enumerate().filter(|(i, _)| in_r(i + 1, &rs)).map(|(_, c)| c).collect::<String>());
            }
        }
    })
}

fn tr(a: &[String]) -> i32 {
    let o = opts(a, "");
    let expand = |s: &str| -> Vec<char> {
        let s = match s { "[:upper:]" => String::from("A-Z"), "[:lower:]" => String::from("a-z"), "[:digit:]" => String::from("0-9"), "[:space:]" => String::from(" \t\n"), x => unescape(x) };
        let c: Vec<char> = s.chars().collect(); let mut out = Vec::new(); let mut i = 0;
        while i < c.len() { if i + 2 < c.len() && c[i + 1] == '-' { for x in c[i]..=c[i + 2] { out.push(x); } i += 3; } else { out.push(c[i]); i += 1; } }
        out
    };
    let Some(s1) = o.rest.first() else { eprintln!("tr: missing operand"); return 1 };
    let set1 = expand(s1); let set2 = o.rest.get(1).map(|s| expand(s)).unwrap_or_default();
    let d = Reader::new(0).read_all();
    let mut out = String::new(); let mut last: Option<char> = None;
    for ch in String::from_utf8_lossy(&d).chars() {
        let inset = set1.contains(&ch);
        if o.has('d') { if inset { continue; } out.push(ch); continue; }
        let c = if inset && !set2.is_empty() { let i = set1.iter().position(|&x| x == ch).unwrap(); set2[i.min(set2.len() - 1)] } else { ch };
        if o.has('s') && inset && last == Some(c) { continue; }
        out.push(c); last = Some(c);
    }
    print!("{}", out);
    0
}

fn tee(a: &[String]) -> i32 {
    let o = opts(a, "");
    let files: Vec<fs::File> = o.rest.iter().filter_map(|p| if o.has('a') { fs::File::append(p).ok() } else { fs::File::create(p, 0o644).ok() }).collect();
    let mut buf = [0u8; 4096];
    loop { let n = sys::read(0, &mut buf); if n <= 0 { break; } let d = &buf[..n as usize]; tnu::io::write_all(1, d); for f in &files { f.write(d); } }
    0
}

fn nl(a: &[String]) -> i32 { let o = opts(a, ""); let mut n = 1; for_inputs("nl", &o.rest, |_, d| for l in String::from_utf8_lossy(&d).lines() { if l.trim().is_empty() { println!(); } else { println!("{:6}\t{}", n, l); n += 1; } }) }
fn rev(a: &[String]) -> i32 { let o = opts(a, ""); for_inputs("rev", &o.rest, |_, d| for l in String::from_utf8_lossy(&d).lines() { println!("{}", l.chars().rev().collect::<String>()); }) }

fn diff(a: &[String]) -> i32 {
    if a.len() < 3 { eprintln!("diff: missing operand"); return 2; }
    let (x, y) = match (fs::read(&a[1]), fs::read(&a[2])) { (Ok(x), Ok(y)) => (lines_of(&x), lines_of(&y)), _ => { eprintln!("diff: cannot read input"); return 2; } };
    // LCS-based line diff
    let (n, m) = (x.len(), y.len());
    if n * m > 4_000_000 { eprintln!("diff: files too large"); return 2; }
    let mut t = vec![vec![0u16; m + 1]; n + 1];
    for i in (0..n).rev() { for j in (0..m).rev() { t[i][j] = if x[i] == y[j] { t[i + 1][j + 1] + 1 } else { t[i + 1][j].max(t[i][j + 1]) }; } }
    let (mut i, mut j, mut changed) = (0, 0, false);
    let color = tnu::io::is_tty(1);
    while i < n || j < m {
        if i < n && j < m && x[i] == y[j] { i += 1; j += 1; }
        else if j < m && (i == n || t[i][j + 1] >= t[i + 1][j]) { println!("{}+ {}{}", if color { "\x1b[32m" } else { "" }, y[j], if color { "\x1b[0m" } else { "" }); j += 1; changed = true; }
        else { println!("{}- {}{}", if color { "\x1b[31m" } else { "" }, x[i], if color { "\x1b[0m" } else { "" }); i += 1; changed = true; }
    }
    changed as i32
}

fn cmp(a: &[String]) -> i32 {
    if a.len() < 3 { eprintln!("cmp: missing operand"); return 2; }
    let (x, y) = match (fs::read(&a[1]), fs::read(&a[2])) { (Ok(x), Ok(y)) => (x, y), _ => return 2 };
    for (i, (p, q)) in x.iter().zip(y.iter()).enumerate() { if p != q { println!("{} {} differ: byte {}", a[1], a[2], i + 1); return 1; } }
    if x.len() != y.len() { println!("cmp: EOF on {}", if x.len() < y.len() { &a[1] } else { &a[2] }); return 1; }
    0
}

fn xxd(a: &[String]) -> i32 {
    let o = opts(a, "");
    for_inputs("xxd", &o.rest, |_, d| {
        for (i, ch) in d.chunks(16).enumerate() {
            let mut hex = String::new();
            for (j, b) in ch.iter().enumerate() { hex.push_str(&format!("{:02x}", b)); if j % 2 == 1 { hex.push(' '); } }
            let asc: String = ch.iter().map(|&b| if (0x20..0x7f).contains(&b) { b as char } else { '.' }).collect();
            println!("{:08x}: {:<40} {}", i * 16, hex, asc);
        }
    })
}

fn base64(a: &[String]) -> i32 {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let o = opts(a, "");
    for_inputs("base64", &o.rest, |_, d| {
        if o.has('d') {
            let mut out = Vec::new(); let mut acc = 0u32; let mut bits = 0;
            for &c in d.iter() { let v = match T.iter().position(|&t| t == c) { Some(v) => v as u32, None => continue }; acc = (acc << 6) | v; bits += 6; if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); } }
            tnu::io::flush(); tnu::io::write_all(1, &out);
        } else {
            let mut s = String::new();
            for ch in d.chunks(3) {
                let n = (ch[0] as u32) << 16 | (*ch.get(1).unwrap_or(&0) as u32) << 8 | *ch.get(2).unwrap_or(&0) as u32;
                for k in 0..4 { if k <= ch.len() { s.push(T[((n >> (18 - 6 * k)) & 63) as usize] as char); } else { s.push('='); } }
            }
            for line in s.as_bytes().chunks(76) { println!("{}", core::str::from_utf8(line).unwrap()); }
        }
    })
}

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
fn sha256sum(a: &[String]) -> i32 {
    let o = opts(a, "");
    let files = if o.rest.is_empty() { vec![String::from("-")] } else { o.rest.clone() };
    let mut st = 0;
    let mut buf = vec![0u8; 1 << 20];
    if o.has('c') {
        // check mode: lines "HASH  FILE" (or "HASH *FILE")
        let (mut failed, mut n) = (0, 0);
        for list in &files {
            let text = if list == "-" { String::from_utf8_lossy(&tnu::io::Reader::new(0).read_all()).into_owned() } else { match fs::read_to_string(list) { Ok(t) => t, Err(e) => { st = err("sha256sum", list, e); continue; } } };
            for l in text.lines() {
                let Some((want, name)) = l.split_once(' ') else { continue };
                let name = name.trim_start_matches(' ').trim_start_matches('*');
                if want.len() != 64 || name.is_empty() { continue; }
                n += 1;
                match sha256_file(name, &mut buf) {
                    Ok(h) if h.eq_ignore_ascii_case(want) => println!("{}: OK", name),
                    Ok(_) => { println!("{}: FAILED", name); failed += 1; }
                    Err(e) => { println!("{}: FAILED open or read ({})", name, sys::strerror(e)); failed += 1; }
                }
            }
        }
        if n == 0 { eprintln!("sha256sum: no properly formatted checksum lines found"); return 1; }
        if failed > 0 { eprintln!("sha256sum: WARNING: {} computed checksum{} did NOT match", failed, if failed == 1 { "" } else { "s" }); return 1; }
        return st;
    }
    for f in &files {
        match sha256_file(f, &mut buf) {
            Ok(h) => println!("{}  {}", h, f),
            Err(e) => st = err("sha256sum", f, e),
        }
    }
    st
}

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

fn tar(a: &[String]) -> i32 {
    if a.len() < 2 { eprintln!("Usage: tar -c|-x|-t [-v] -f ARCHIVE [FILES...]"); return 1; }
    let o = opts(&[vec![String::new()], vec![format!("-{}", a[1].trim_start_matches('-'))], a[2..].to_vec()].concat(), "fC");
    let Some(arch) = o.val('f') else { eprintln!("tar: -f ARCHIVE required"); return 1 };
    let verbose = o.has('v');
    if o.has('c') {
        let mut out = Vec::new();
        fn add(out: &mut Vec<u8>, p: &str, v: bool) {
            let Ok(s) = sys::lstat(p) else { return };
            let name = p.trim_start_matches('/');
            if v { println!("{}", name); }
            if s.is_dir() {
                tnu::tar::write_entry(out, &format!("{}/", name), s.mode & 0o7777, b'5', &[]);
                if let Ok(es) = fs::read_dir(p) { for e in es { add(out, &fs::join(p, &e.name), v); } }
            } else if s.is_link() {
                tnu::tar::write_entry(out, name, 0o777, b'2', &[]);
            } else { tnu::tar::write_entry(out, name, s.mode & 0o7777, b'0', &fs::read(p).unwrap_or_default()); }
        }
        for p in &o.rest { add(&mut out, p, verbose); }
        tnu::tar::finish(&mut out);
        if let Err(e) = fs::write(arch, &out) { return err("tar", arch, e); }
        return 0;
    }
    let data = match fs::read(arch) { Ok(d) => d, Err(e) => return err("tar", arch, e) };
    let dest = o.val('C').unwrap_or(".").to_string();
    for e in tnu::tar::read(&data) {
        if o.has('t') { if verbose { println!("{} {:>8} {}", util::mode_string(e.mode | if e.kind == b'5' { sys::S_IFDIR } else { sys::S_IFREG }), e.data.len(), e.path); } else { println!("{}", e.path); } continue; }
        if o.has('x') {
            let p = fs::join(&dest, e.path.trim_start_matches('/'));
            if verbose { println!("{}", e.path); }
            match e.kind { b'5' => { let _ = fs::mkdir_p(&p, 0o755); } b'2' => { sys::symlink(&e.link, &p); } _ => { let _ = fs::mkdir_p(&fs::dirname(&p), 0o755); let _ = fs::write_mode(&p, &e.data, e.mode); sys::chmod(&p, e.mode); } }
        }
    }
    0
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
    let u = match a.get(1) { Some(n) => match users::by_name(n) { Some(u) => u, None => { eprintln!("id: '{}': no such user", n); return 1; } }, None => users::by_uid(sys::geteuid()).unwrap_or(users::User { name: format!("{}", sys::geteuid()), uid: sys::geteuid(), gid: sys::getgid(), gecos: String::new(), home: String::new(), shell: String::new() }) };
    let gs = users::groups_of(&u.name);
    print!("uid={}({}) gid={}({})", u.uid, u.name, u.gid, users::group_name(u.gid));
    if !gs.is_empty() { print!(" groups={}", gs.join(",")); }
    println!();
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

fn date(a: &[String]) -> i32 {
    let o = opts(a, "d");
    let t = o.val('d').and_then(|d| d.trim_start_matches('@').parse().ok()).unwrap_or_else(time::now);
    let utc = o.has('u');
    let (tm, off, abbr) = if utc { (time::gmtime(t), 0, String::from("UTC")) } else { time::localtime(t) };
    if let Some(f) = o.rest.iter().find(|r| r.starts_with('+')) {
        let mut out = String::new(); let mut it = f[1..].chars();
        while let Some(c) = it.next() {
            if c != '%' { out.push(c); continue; }
            match it.next() {
                Some('Y') => out.push_str(&format!("{}", tm.year)), Some('m') => out.push_str(&format!("{:02}", tm.month)), Some('d') => out.push_str(&format!("{:02}", tm.day)),
                Some('H') => out.push_str(&format!("{:02}", tm.hour)), Some('M') => out.push_str(&format!("{:02}", tm.min)), Some('S') => out.push_str(&format!("{:02}", tm.sec)),
                Some('s') => out.push_str(&format!("{}", t)), Some('a') => out.push_str(time::WDAYS[tm.wday as usize]), Some('b') => out.push_str(time::MONTHS[tm.month as usize - 1]),
                Some('F') => out.push_str(&format!("{}-{:02}-{:02}", tm.year, tm.month, tm.day)), Some('T') => out.push_str(&format!("{:02}:{:02}:{:02}", tm.hour, tm.min, tm.sec)),
                Some('Z') => out.push_str(&abbr),
                Some('z') => { let m = off.abs() / 60; out.push_str(&format!("{}{:02}{:02}", if off < 0 { '-' } else { '+' }, m / 60, m % 60)); }
                Some('y') => out.push_str(&format!("{:02}", tm.year % 100)), Some('e') => out.push_str(&format!("{:2}", tm.day)),
                Some('A') => out.push_str(["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"][tm.wday as usize]),
                Some('B') => out.push_str(["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"][tm.month as usize - 1]),
                Some('R') => out.push_str(&format!("{:02}:{:02}", tm.hour, tm.min)), Some('n') => out.push('\n'), Some('t') => out.push('\t'),
                Some('%') => out.push('%'), Some(x) => { out.push('%'); out.push(x); } None => {}
            }
        }
        println!("{}", out);
    } else {
        println!("{} {} {:2} {:02}:{:02}:{:02} {} {}", time::WDAYS[tm.wday as usize], time::MONTHS[tm.month as usize - 1], tm.day, tm.hour, tm.min, tm.sec, abbr, tm.year);
    }
    0
}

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

fn sleep(a: &[String]) -> i32 {
    let Some(s) = a.get(1) else { eprintln!("sleep: missing operand"); return 1 };
    let (num, mul) = if let Some(x) = s.strip_suffix('m') { (x, 60_000.0) } else if let Some(x) = s.strip_suffix('h') { (x, 3_600_000.0) } else { (s.trim_end_matches('s'), 1000.0) };
    let v: f64 = num.parse().unwrap_or(0.0);
    sys::sleep_ms((v * mul) as u64);
    0
}

fn uptime(a: &[String]) -> i32 {
    let si = sys::sysinfo();
    if a.get(1).map(|s| s.as_str()) == Some("-p") { println!("up {}", time::format_duration(si.uptime_ms)); return 0; }
    let tm = time::localtime(time::now()).0;
    println!(" {:02}:{:02}:{:02} up {},  1 user,  {} processes,  load average: 0.00, 0.00, 0.00", tm.hour, tm.min, tm.sec, time::format_duration(si.uptime_ms), si.procs);
    0
}

fn free(a: &[String]) -> i32 {
    let o = opts(a, "");
    let si = sys::sysinfo();
    let (t, f) = (si.total_kb, si.free_kb);
    let fmt = |kb: u64| if o.has('h') { util::human_size(kb * 1024) } else if o.has('m') { format!("{}", kb / 1024) } else { format!("{}", kb) };
    println!("{:>15} {:>12} {:>12} {:>12} {:>12}", "total", "used", "free", "shared", "available");
    println!("{:<6}{:>9} {:>12} {:>12} {:>12} {:>12}", "Mem:", fmt(t), fmt(t - f), fmt(f), fmt(0), fmt(f));
    println!("{:<6}{:>9} {:>12} {:>12}", "Swap:", fmt(0), fmt(0), fmt(0));
    0
}

fn ps(a: &[String]) -> i32 {
    let o = opts(a, "");
    let full = o.has('e') || o.has('a') || o.has('f') || a.get(1).map_or(false, |x| x.contains("aux"));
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

fn dmesg(a: &[String]) -> i32 {
    // -D / -E: kernel messages off / on the console, -n LEVEL like Linux
    let ctl = if a.iter().any(|x| x == "-D") { Some(6) } else if a.iter().any(|x| x == "-E") { Some(7) }
        else { a.iter().position(|x| x == "-n").and_then(|i| a.get(i + 1)).and_then(|l| l.parse::<i64>().ok()).map(|l| if l > 1 { 7 } else { 6 }) };
    if let Some(c) = ctl {
        if sys::klogctl(c, 0) < 0 { eprintln!("dmesg: operation not permitted (run as root)"); return 1; }
        return 0;
    }
    let d = sys::dmesg();
    let s = String::from_utf8_lossy(&d);
    let nocolor = !tnu::io::is_tty(1) || a.iter().any(|x| x == "--nocolor");
    for l in s.lines() { if nocolor { let mut o = String::new(); let mut esc = false; for c in l.chars() { if esc { if c.is_ascii_alphabetic() { esc = false; } continue; } if c == '\x1b' { esc = true; continue; } o.push(c); } println!("{}", o); } else { println!("{}", l); } }
    0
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
        println!("{:<12} {:>8} {:>2} {:<5} {:<7} {:<24} {}", name, size(f[1].parse().unwrap_or(0)), rm as u8, if part { "part" } else { "disk" }, fst, label, mp_of(&f[0]));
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
    if &b[0..4] == b"FTRI" || &b[0..8] == b"FREETNU\0" { return String::from("tnuroot"); }
    if ni == 8 && &iso[..5] == b"CD001" { return String::from("iso9660"); }
    if le16(510) == 0xAA55 && &b[512..520] == b"EFI PART" { return String::new(); }
    String::new()
}
/// mount [-t type] [-o options] [-r|-w] <device> <directory>
/// FAT (vfat) volumes are read-write, ext2/ext3 read-only; with no type the
/// filesystem is detected.
fn mount(a: &[String]) -> i32 {
    let (mut ty, mut opts, mut pos) = (String::new(), String::new(), Vec::new());
    let mut i = 1;
    while i < a.len() {
        match a[i].as_str() {
            "-t" => { i += 1; ty = a.get(i).cloned().unwrap_or_default(); }
            "-o" => { i += 1; if !opts.is_empty() { opts.push(','); } opts.push_str(a.get(i).map(|s| s.as_str()).unwrap_or("")); }
            "-r" => { if !opts.is_empty() { opts.push(','); } opts.push_str("ro"); }
            "-w" => { if !opts.is_empty() { opts.push(','); } opts.push_str("rw"); }
            "-h" | "--help" => { println!("usage: mount [-t vfat|ext2|ext3] [-o ro,uid=N,gid=N,umask=NNN] <device> <directory>\n       mount            (list mounted filesystems)"); return 0; }
            s if s.starts_with('-') => {}
            s => pos.push(s.to_string()),
        }
        i += 1;
    }
    if pos.is_empty() { print!("{}", fs::read_to_string("/proc/mounts").unwrap_or_default()); return 0; }
    if pos.len() != 2 { eprintln!("mount: usage: mount [-t type] [-o options] <device> <directory>"); return 1; }
    if ty == "auto" { ty.clear(); }
    let ro = opts.split(',').any(|o| o == "ro");
    let mut r = sys::mount_data(&pos[0], &pos[1], &ty, if ro { sys::MS_RDONLY } else { 0 }, &opts);
    // a write-protected disk (EACCES): read-only instead, as mount(8) does
    if r == -13 && !ro {
        r = sys::mount_data(&pos[0], &pos[1], &ty, sys::MS_RDONLY, &opts);
        if r >= 0 { eprintln!("mount: {} is write-protected, mounted read-only", pos[0]); }
    }
    if r < 0 {
        let why = match r { -15 => "not a block device".to_string(), -16 => "already mounted".to_string(), -19 => "unknown filesystem type".to_string(),
            -22 => "wrong fs type, bad superblock, or unsupported filesystem (see dmesg)".to_string(), _ => sys::strerror(r).to_string() };
        eprintln!("mount: {} on {}: {}", pos[0], pos[1], why);
        return 32;
    }
    0
}

/// umount <directory|device>
fn umount(a: &[String]) -> i32 {
    let mut st = 0;
    let targets: Vec<&String> = a[1..].iter().filter(|s| !s.starts_with('-')).collect();
    if targets.is_empty() { eprintln!("umount: usage: umount <directory|device>"); return 1; }
    let mounts = fs::read_to_string("/proc/mounts").unwrap_or_default();
    for t in targets {
        // a device: its (last) mount point
        let dir = mounts.lines().rev().filter_map(|l| { let mut w = l.split_whitespace(); Some((w.next()?, w.next()?)) })
            .find(|(src, _)| *src == t.as_str()).map(|(_, d)| d.to_string()).unwrap_or_else(|| t.trim_end_matches('/').to_string());
        let r = sys::umount(if dir.is_empty() { "/" } else { &dir });
        if r < 0 { eprintln!("umount: {}: {}", t, if r == -22 { "not mounted" } else { sys::strerror(r) }); st = 32; }
    }
    st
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

fn envcmd(a: &[String]) -> i32 {
    let mut i = 1; let mut vars = env::vars();
    if a.get(1).map(|s| s.as_str()) == Some("-i") { vars.clear(); i = 2; }
    while i < a.len() && a[i].contains('=') { let k = a[i].split('=').next().unwrap().to_string(); vars.retain(|v| !v.starts_with(&format!("{}=", k))); vars.push(a[i].clone()); i += 1; }
    if i >= a.len() { for v in vars { println!("{}", v); } return 0; }
    let Some(p) = process::find_in_path(&a[i]) else { eprintln!("env: '{}': No such file or directory", a[i]); return 127 };
    let args: Vec<&str> = a[i..].iter().map(|s| s.as_str()).collect();
    tnu::io::flush();
    let r = sys::execve(&p, &args, &vars);
    err("env", &a[i], r)
}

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

fn basename(a: &[String]) -> i32 { let Some(p) = a.get(1) else { return 1 }; let mut b = fs::basename(p).to_string(); if let Some(s) = a.get(2) { if let Some(x) = b.strip_suffix(s.as_str()) { b = x.to_string(); } } println!("{}", b); 0 }
fn dirname(a: &[String]) -> i32 { let Some(p) = a.get(1) else { return 1 }; println!("{}", fs::dirname(p)); 0 }

fn seq(a: &[String]) -> i32 {
    let n: Vec<i64> = a[1..].iter().filter_map(|s| s.parse().ok()).collect();
    let (s, step, e) = match n.len() { 1 => (1, 1, n[0]), 2 => (n[0], 1, n[1]), 3 => (n[0], n[1], n[2]), _ => { eprintln!("seq: missing operand"); return 1; } };
    if step == 0 { return 1; }
    let mut i = s;
    while (step > 0 && i <= e) || (step < 0 && i >= e) { println!("{}", i); i += step; }
    0
}

fn yes(a: &[String]) -> i32 { let s = if a.len() > 1 { a[1..].join(" ") } else { String::from("y") }; loop { println!("{}", s); } }

fn xargs(a: &[String]) -> i32 {
    let input = String::from_utf8_lossy(&Reader::new(0).read_all()).into_owned();
    let mut cmd: Vec<String> = if a.len() > 1 { a[1..].to_vec() } else { vec![String::from("echo")] };
    cmd.extend(input.split_whitespace().map(String::from));
    let args: Vec<&str> = cmd.iter().map(|s| s.as_str()).collect();
    process::run(&args)
}

fn expr(a: &[String]) -> i32 {
    if a.len() == 4 {
        let (x, op, y) = (&a[1], a[2].as_str(), &a[3]);
        if let (Ok(p), Ok(q)) = (x.parse::<i64>(), y.parse::<i64>()) {
            let r = match op { "+" => p + q, "-" => p - q, "*" => p * q, "/" => if q == 0 { eprintln!("expr: division by zero"); return 2 } else { p / q }, "%" => if q == 0 { return 2 } else { p % q },
                "<" => (p < q) as i64, ">" => (p > q) as i64, "=" | "==" => (p == q) as i64, "!=" => (p != q) as i64, "<=" => (p <= q) as i64, ">=" => (p >= q) as i64, _ => { eprintln!("expr: syntax error"); return 2; } };
            println!("{}", r); return (r == 0) as i32;
        }
        let r = match op { "=" => (x == y) as i64, "!=" => (x != y) as i64, _ => { eprintln!("expr: non-integer argument"); return 2; } };
        println!("{}", r); return (r == 0) as i32;
    }
    if a.len() == 3 && a[1] == "length" { println!("{}", a[2].chars().count()); return 0; }
    if a.len() == 2 { println!("{}", a[1]); return 0; }
    eprintln!("expr: syntax error"); 2
}

fn test(a: &[String]) -> i32 {
    let mut v: Vec<&str> = a[1..].iter().map(|s| s.as_str()).collect();
    if fs::basename(&a[0]) == "[" { if v.last() != Some(&"]") { eprintln!("[: missing ']'"); return 2; } v.pop(); }
    fn eval(v: &[&str]) -> bool {
        if let Some(i) = v.iter().position(|&x| x == "-o") { return eval(&v[..i]) || eval(&v[i + 1..]); }
        if let Some(i) = v.iter().position(|&x| x == "-a") { return eval(&v[..i]) && eval(&v[i + 1..]); }
        match v.len() {
            0 => false,
            1 => !v[0].is_empty(),
            2 if v[0] == "!" => !eval(&v[1..]),
            2 => match v[0] {
                "-n" => !v[1].is_empty(), "-z" => v[1].is_empty(),
                "-e" => fs::exists(v[1]), "-f" => sys::stat(v[1]).map(|s| s.is_file()).unwrap_or(false), "-d" => fs::is_dir(v[1]),
                "-L" | "-h" => sys::lstat(v[1]).map(|s| s.is_link()).unwrap_or(false), "-s" => sys::stat(v[1]).map(|s| s.size > 0).unwrap_or(false),
                "-x" => sys::stat(v[1]).map(|s| s.mode & 0o111 != 0).unwrap_or(false), "-r" | "-w" => fs::exists(v[1]),
                _ => false,
            },
            3 if v[0] == "!" => !eval(&v[1..]),
            3 => {
                let (x, op, y) = (v[0], v[1], v[2]);
                let (p, q) = (x.parse::<i64>().unwrap_or(0), y.parse::<i64>().unwrap_or(0));
                match op { "=" | "==" => x == y, "!=" => x != y, "-eq" => p == q, "-ne" => p != q, "-lt" => p < q, "-le" => p <= q, "-gt" => p > q, "-ge" => p >= q, _ => false }
            }
            _ => false,
        }
    }
    if eval(&v) { 0 } else { 1 }
}

fn fetch(_: &[String]) -> i32 {
    let u = sys::uname();
    let si = sys::sysinfo();
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let pretty = os.lines().find_map(|l| l.strip_prefix("PRETTY_NAME=")).map(|s| s.trim_matches('"').to_string()).unwrap_or(String::from("FreeTNU"));
    let cpu = fs::read_to_string("/proc/cpuinfo").unwrap_or_default().lines().find_map(|l| l.strip_prefix("model name\t: ").map(String::from)).unwrap_or_default();
    let user = users::name_of(sys::geteuid());
    let pkgs = fs::read_dir("/var/tpkg/installed").map(|v| v.len()).unwrap_or(0);
    let apps = fs::read_dir("/Applications").map(|v| v.into_iter().filter(|e| !e.name.starts_with('.')).count()).unwrap_or(0);
    let (c, r) = term::size();
    // a 3D "T": top and right faces drawn with / and |
    const T: [&str; 12] = [
        "      ____________________  ", "     /                   /| ", "    /                   / | ",
        "   /___________________/ /  ", "   |                   |/   ", "   |_______     _______|    ",
        "           |   |  |         ", "           |   |  |         ", "           |   |  |         ",
        "           |   |  |         ", "           |   | /          ", "           |___|/           ",
    ];
    const SHADE: [&str; 12] = ["96", "96", "96", "96", "36", "36", "94", "94", "94", "34", "35", "35"];
    let logo: Vec<String> = T.iter().zip(SHADE.iter()).map(|(l, c)| format!("\x1b[1;{}m{}\x1b[0m", c, l)).collect();
    let blank = " ".repeat(T[0].len());
    let info = [
        format!("\x1b[1;96m{}\x1b[0m@\x1b[1;96m{}\x1b[0m", user, u.nodename), String::from("-----------------"),
        format!("\x1b[1;96mOS\x1b[0m: {} {}", pretty, u.machine), format!("\x1b[1;96mKernel\x1b[0m: {} {}", u.sysname, u.release),
        format!("\x1b[1;96mUptime\x1b[0m: {}", time::format_duration(si.uptime_ms)), format!("\x1b[1;96mPackages\x1b[0m: {} (tpkg), {} apps", pkgs, apps),
        format!("\x1b[1;96mShell\x1b[0m: tsh 0.1.0"), format!("\x1b[1;96mTerminal\x1b[0m: fbcon {}x{}", c, r),
        format!("\x1b[1;96mCPU\x1b[0m: {} ({} cores)", cpu, tnu::util::ncpus()), format!("\x1b[1;96mMemory\x1b[0m: {} MiB / {} MiB", (si.total_kb - si.free_kb) / 1024, si.total_kb / 1024),
    ];
    println!();
    for i in 0..logo.len().max(info.len()) { println!("{} {}", logo.get(i).cloned().unwrap_or_else(|| blank.clone()), info.get(i).cloned().unwrap_or_default()); }
    let mut colors = format!("{} ", blank);
    for i in 0..8 { colors.push_str(&format!("\x1b[4{}m   ", i)); }
    println!("{}\x1b[0m\n", colors);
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
