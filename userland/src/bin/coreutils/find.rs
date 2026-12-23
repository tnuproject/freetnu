//! find: walk directories and test what is there.
use tnu::prelude::*;
use tnu::sys::Stat;
use tnu::{fs, process, sys, time, users, util};

enum E {
    And(Vec<E>), Or(Vec<E>), Not(Box<E>), True, False,
    Name(String, bool), Path(String, bool), Regex(tnu::regex::Regex), Type(String), Num(char, char, u64), Size(char, u64, u64), Perm(char, u32), User(u32), Group(u32), NoUser, NoGroup,
    Newer(u64, u64), Empty, Links(String), Access(u32), Inum(u64), Same(u64, u64),
    Print(char), Printf(String), Ls, Prune, Quit, Delete, Exec { argv: Vec<String>, plus: bool, dir: bool, ask: bool, slot: usize },
}

struct Find { min: usize, max: usize, depth: bool, xdev: bool, follow: char, now: u64, st: i32, quit: bool, batches: Vec<Vec<String>> }

struct P<'a> { a: &'a [String], i: usize, f: Find, acts: bool }

impl P<'_> {
    fn arg(&mut self, n: &str) -> Result<String, String> { self.i += 1; let v = self.a.get(self.i).cloned().ok_or(format!("{}: value expected", n))?; self.i += 1; Ok(v) }
    fn or(&mut self) -> Result<E, String> {
        let mut v = vec![self.and()?];
        while matches!(self.a.get(self.i).map(|s| s.as_str()), Some("-o" | "-or")) { self.i += 1; v.push(self.and()?); }
        Ok(if v.len() == 1 { v.pop().unwrap() } else { E::Or(v) })
    }
    fn and(&mut self) -> Result<E, String> {
        let mut v = Vec::new();
        while let Some(w) = self.a.get(self.i) { if matches!(w.as_str(), "-o" | "-or" | ")") { break; } if matches!(w.as_str(), "-a" | "-and") { self.i += 1; } v.push(self.term()?); }
        if v.is_empty() { return Err(String::from("expression expected")); }
        Ok(E::And(v))
    }
    fn num(&mut self, n: &str) -> Result<(char, u64), String> {
        let v = self.arg(n)?;
        let (s, d) = match v.chars().next() { Some(c @ ('+' | '-')) => (c, &v[1..]), _ => ('=', v.as_str()) };
        Ok((s, d.parse().map_err(|_| format!("{}: {}: not a number", n, v))?))
    }
    fn term(&mut self) -> Result<E, String> {
        let w = self.a.get(self.i).cloned().ok_or("expression expected")?;
        let n = w.as_str();
        Ok(match n {
            "!" | "-not" => { self.i += 1; E::Not(Box::new(self.term()?)) }
            "(" => { self.i += 1; let e = self.or()?; if self.a.get(self.i).map(|s| s.as_str()) != Some(")") { return Err(String::from("')' expected")); } self.i += 1; e }
            "-name" => E::Name(self.arg(n)?, false), "-iname" => E::Name(self.arg(n)?.to_lowercase(), true),
            "-path" | "-wholename" => E::Path(self.arg(n)?, false), "-ipath" => E::Path(self.arg(n)?.to_lowercase(), true),
            "-regex" | "-iregex" => E::Regex(tnu::regex::Regex::new(&self.arg(n)?, true, n == "-iregex")?),
            "-type" | "-xtype" => E::Type(self.arg(n)?),
            "-maxdepth" => { self.f.max = self.arg(n)?.parse().map_err(|_| "-maxdepth: not a number")?; E::True }
            "-mindepth" => { self.f.min = self.arg(n)?.parse().map_err(|_| "-mindepth: not a number")?; E::True }
            "-mtime" | "-atime" | "-ctime" => { let (s, v) = self.num(n)?; E::Num(n.as_bytes()[1] as char, s, v) }
            "-mmin" | "-amin" | "-cmin" => { let (s, v) = self.num(n)?; E::Num(n.as_bytes()[1].to_ascii_uppercase() as char, s, v) }
            "-size" => {
                let v = self.arg(n)?;
                let (s, d) = match v.chars().next() { Some(c @ ('+' | '-')) => (c, &v[1..]), _ => ('=', v.as_str()) };
                let (d, u) = match d.chars().last() { Some('c') => (&d[..d.len() - 1], 1), Some('w') => (&d[..d.len() - 1], 2), Some('k') => (&d[..d.len() - 1], 1024), Some('M') => (&d[..d.len() - 1], 1 << 20), Some('G') => (&d[..d.len() - 1], 1 << 30), Some('b') => (&d[..d.len() - 1], 512), _ => (d, 512) };
                E::Size(s, d.parse().map_err(|_| format!("-size: {}: not a size", v))?, u)
            }
            "-perm" => { let v = self.arg(n)?; let (s, d) = match v.chars().next() { Some(c @ ('-' | '/' | '+')) => (c, &v[1..]), _ => ('=', v.as_str()) }; E::Perm(s, u32::from_str_radix(d, 8).map_err(|_| format!("-perm: {}: not an octal mode", v))?) }
            "-user" | "-uid" => { let v = self.arg(n)?; E::User(v.parse().ok().or(users::by_name(&v).map(|u| u.uid)).ok_or(format!("{}: no such user", v))?) }
            "-group" | "-gid" => { let v = self.arg(n)?; E::Group(v.parse().ok().or_else(|| fs::read_to_string("/etc/group").ok()?.lines().find_map(|l| { let mut f = l.split(':'); if f.next() == Some(&v) { f.nth(1)?.parse().ok() } else { None } })).ok_or(format!("{}: no such group", v))?) }
            "-nouser" => { self.i += 1; E::NoUser } "-nogroup" => { self.i += 1; E::NoGroup }
            "-newer" | "-anewer" | "-cnewer" => { let v = self.arg(n)?; let s = sys::stat(&v).map_err(|e| format!("{}: {}", v, sys::strerror(e)))?; E::Newer(s.mtime, s.mtime_ns) }
            "-samefile" => { let v = self.arg(n)?; let s = sys::stat(&v).map_err(|e| format!("{}: {}", v, sys::strerror(e)))?; E::Same(s.dev, s.ino) }
            "-links" => E::Links(self.arg(n)?), "-inum" => E::Inum(self.num(n)?.1),
            "-empty" => { self.i += 1; E::Empty }
            "-readable" => { self.i += 1; E::Access(4) } "-writable" => { self.i += 1; E::Access(2) } "-executable" => { self.i += 1; E::Access(1) }
            "-true" => { self.i += 1; E::True } "-false" => { self.i += 1; E::False }
            "-depth" | "-d" => { self.f.depth = true; self.i += 1; E::True }
            "-xdev" | "-mount" => { self.f.xdev = true; self.i += 1; E::True }
            "-follow" => { self.f.follow = 'L'; self.i += 1; E::True }
            "-daystart" | "-noleaf" | "-warn" | "-nowarn" | "-ignore_readdir_race" => { self.i += 1; E::True }
            "-prune" => { self.i += 1; E::Prune } "-quit" => { self.i += 1; E::Quit }
            "-print" => { self.i += 1; self.acts = true; E::Print('\n') } "-print0" => { self.i += 1; self.acts = true; E::Print('\0') }
            "-printf" => { self.acts = true; E::Printf(self.arg(n)?) } "-ls" => { self.i += 1; self.acts = true; E::Ls }
            "-delete" => { self.i += 1; self.acts = true; self.f.depth = true; E::Delete }
            "-exec" | "-execdir" | "-ok" | "-okdir" => {
                self.acts = true;
                self.i += 1;
                let mut argv = Vec::new();
                let mut plus = false;
                loop {
                    let Some(w) = self.a.get(self.i) else { return Err(format!("{}: ';' expected", n)) };
                    self.i += 1;
                    if w == ";" { break; }
                    if w == "+" && argv.last().is_some_and(|l| l == "{}") { plus = true; argv.pop(); break; }
                    argv.push(w.clone());
                }
                if argv.is_empty() { return Err(format!("{}: command expected", n)); }
                self.f.batches.push(Vec::new());
                E::Exec { argv, plus, dir: n.ends_with("dir"), ask: n.starts_with("-ok"), slot: self.f.batches.len() - 1 }
            }
            w => return Err(format!("{}: unknown", w)),
        })
    }
}

fn run(argv: &[String]) -> i32 {
    tnu::io::flush();
    let Some(p) = process::find_in_path(&argv[0]) else { eprintln!("find: {}: command not found", argv[0]); return 127 };
    match process::spawn(&p, &process::args_of(argv), &tnu::env::vars()) { Ok(pid) => process::wait(pid), Err(e) => { eprintln!("find: {}: {}", argv[0], sys::strerror(e)); 126 } }
}

impl Find {
    fn eval(&mut self, e: &E, p: &str, d: usize, s: &Stat, prune: &mut bool) -> bool {
        let cmp = |c: char, a: u64, b: u64| match c { '+' => a > b, '-' => a < b, _ => a == b };
        match e {
            E::And(v) => v.iter().all(|x| self.eval(x, p, d, s, prune) && !self.quit),
            E::Or(v) => v.iter().any(|x| self.eval(x, p, d, s, prune)),
            E::Not(x) => !self.eval(x, p, d, s, prune),
            E::True => true, E::False => false,
            E::Name(n, ic) => { let b = fs::basename(p); util::glob_match(n, &if *ic { b.to_lowercase() } else { b.to_string() }) }
            E::Path(n, ic) => util::glob_match(n, &if *ic { p.to_lowercase() } else { p.to_string() }),
            E::Regex(r) => r.full_match(p),
            E::Type(t) => { let k = match s.mode & sys::S_IFMT { sys::S_IFDIR => 'd', sys::S_IFREG => 'f', sys::S_IFLNK => 'l', sys::S_IFCHR => 'c', 0o060000 => 'b', sys::S_IFIFO => 'p', _ => 's' }; t.contains(k) }
            E::Num(k, c, n) => { let t = match k.to_ascii_lowercase() { 'm' => s.mtime, 'a' => s.atime, _ => s.ctime }; let age = self.now.saturating_sub(t); cmp(*c, age / if k.is_ascii_uppercase() { 60 } else { 86400 }, *n) }
            E::Size(c, n, u) => cmp(*c, s.size.div_ceil(*u), *n),
            E::Perm(c, m) => match c { '-' => s.mode & m == *m, '=' => s.mode & 0o7777 == *m, _ => *m == 0 || s.mode & m != 0 },
            E::User(u) => s.uid == *u, E::Group(g) => s.gid == *g,
            E::NoUser => users::by_uid(s.uid).is_none(),
            E::NoGroup => !fs::read_to_string("/etc/group").unwrap_or_default().lines().any(|l| l.split(':').nth(2).and_then(|g| g.parse().ok()) == Some(s.gid)),
            E::Newer(t, ns) => (s.mtime, s.mtime_ns) > (*t, *ns),
            E::Empty => if s.is_dir() { fs::read_dir(p).is_ok_and(|v| v.is_empty()) } else { s.is_file() && s.size == 0 },
            E::Links(n) => { let (c, n) = match n.strip_prefix('+') { Some(n) => ('+', n), None => match n.strip_prefix('-') { Some(n) => ('-', n), None => ('=', n.as_str()) } }; cmp(c, s.nlink, n.parse().unwrap_or(0)) }
            E::Access(m) => sys::access(p, *m), E::Inum(n) => s.ino == *n, E::Same(dv, i) => (s.dev, s.ino) == (*dv, *i),
            E::Print(c) => { print!("{}{}", p, c); true }
            E::Ls => { println!("{:9} {:6} {} {:3} {:8} {:8} {:10} {} {}", s.ino, s.blocks / 2, util::mode_string(s.mode), s.nlink, users::name_of(s.uid), s.gid, s.size, time::format_date(s.mtime), p); true }
            E::Printf(f) => { print!("{}", self.format(f, p, d, s)); true }
            E::Prune => { *prune = true; true }
            E::Quit => { self.quit = true; true }
            E::Delete => { if p == "." { return true; } let r = if s.is_dir() { sys::rmdir(p) } else { sys::unlink(p) }; if r < 0 { eprintln!("find: {}: {}", p, sys::strerror(r)); self.st = 1; } r >= 0 }
            E::Exec { argv, plus, dir, ask, slot } => {
                if *plus && !dir {
                    self.batches[*slot].push(p.to_string());
                    if self.batches[*slot].len() >= 500 { self.batch(argv, *slot); }
                    return true;
                }
                let name = if *dir { format!("./{}", fs::basename(p)) } else { p.to_string() };
                let mut v: Vec<String> = argv.iter().map(|a| a.replace("{}", &name)).collect();
                if *plus { v.push(name); }
                if *ask { tnu::io::flush(); eprint!("< {} > ? ", v.join(" ")); if !tnu::io::read_line_stdin().unwrap_or_default().to_lowercase().starts_with('y') { return false; } }
                let back = sys::getcwd();
                if *dir { sys::chdir(&fs::dirname(p)); }
                let r = run(&v);
                if *dir { sys::chdir(&back); }
                r == 0
            }
        }
    }
    fn batch(&mut self, argv: &[String], slot: usize) { let v = core::mem::take(&mut self.batches[slot]); if v.is_empty() { return; } let mut a = argv.to_vec(); a.extend(v); if run(&a) != 0 { self.st = 1; } }
    fn finish(&mut self, e: &E) { match e { E::And(v) | E::Or(v) => for x in v { self.finish(x); }, E::Not(x) => self.finish(x), E::Exec { argv, plus: true, slot, .. } => self.batch(argv, *slot), _ => {} } }

    fn format(&self, f: &str, p: &str, d: usize, s: &Stat) -> String {
        let f = tnu::posix::unescape(f, false).0;
        let (mut o, mut it) = (String::new(), f.chars());
        while let Some(c) = it.next() {
            if c != '%' { o.push(c); continue; }
            let mut width = String::new();
            let mut k = it.next().unwrap_or('%');
            while k == '-' || k.is_ascii_digit() { width.push(k); k = it.next().unwrap_or('%'); }
            let v = match k {
                'p' => p.to_string(), 'f' => fs::basename(p).to_string(), 'h' => if p.contains('/') { fs::dirname(p) } else { String::from(".") }, 's' => format!("{}", s.size), 'm' => format!("{:o}", s.mode & 0o7777), 'M' => util::mode_string(s.mode),
                'u' => users::name_of(s.uid), 'U' => format!("{}", s.uid), 'g' | 'G' => format!("{}", s.gid), 'd' => format!("{}", d), 'i' => format!("{}", s.ino), 'n' => format!("{}", s.nlink), 'k' => format!("{}", s.blocks / 2), 'b' => format!("{}", s.blocks), 'D' => format!("{}", s.dev),
                'l' => if s.is_link() { sys::readlink(p).unwrap_or_default() } else { String::new() },
                'y' => match s.mode & sys::S_IFMT { sys::S_IFDIR => "d", sys::S_IFLNK => "l", sys::S_IFCHR => "c", 0o060000 => "b", sys::S_IFIFO => "p", 0o140000 => "s", _ => "f" }.to_string(),
                'P' => p.splitn(d.max(1) + 1, '/').last().filter(|_| d > 0).unwrap_or("").to_string(),
                'T' | 'A' | 'C' => { let (t, ns) = match k { 'T' => (s.mtime, s.mtime_ns), 'A' => (s.atime, s.atime_ns), _ => (s.ctime, s.ctime_ns) }; it.next(); format!("{}.{:09}0", t, ns) }
                't' => time::format_date(s.mtime), '%' => String::from("%"), k => format!("%{}", k),
            };
            let (left, w) = match width.strip_prefix('-') { Some(w) => (true, w), None => (false, width.as_str()) };
            let w = w.parse().unwrap_or(0);
            o.push_str(&if left { format!("{:<w$}", v) } else { format!("{:>w$}", v) });
        }
        o
    }

    fn walk(&mut self, root: &str, e: &E) {
        // an explicit stack: directories may be nested deeper than ours is
        enum W { Visit(String, usize), After(String, usize, Stat) }
        let mut todo = vec![W::Visit(root.to_string(), 0)];
        let mut dev = None;
        while let Some(w) = todo.pop() {
            if self.quit { return; }
            let mut prune = false;
            match w {
                W::After(p, d, s) => { if d >= self.min { self.eval(e, &p, d, &s, &mut prune); } }
                W::Visit(p, d) => {
                    let s = if self.follow == 'L' || (self.follow == 'H' && d == 0) { sys::stat(&p).or_else(|_| sys::lstat(&p)) } else { sys::lstat(&p) };
                    let s = match s { Ok(s) => s, Err(x) => { eprintln!("find: {}: {}", p, sys::strerror(x)); self.st = 1; continue; } };
                    let same = *dev.get_or_insert(s.dev) == s.dev;
                    if !self.depth && d >= self.min { self.eval(e, &p, d, &s, &mut prune); }
                    let into = s.is_dir() && d < self.max && !prune && (same || !self.xdev) && !self.quit;
                    if self.depth { todo.push(W::After(p.clone(), d, s)); }
                    if !into { continue; }
                    match fs::read_dir(&p) {
                        Ok(mut es) => { es.sort_by(|a, b| b.name.cmp(&a.name)); for x in es { todo.push(W::Visit(if p.ends_with('/') { format!("{}{}", p, x.name) } else { format!("{}/{}", p, x.name) }, d + 1)); } }
                        Err(x) => { eprintln!("find: {}: {}", p, sys::strerror(x)); self.st = 1; }
                    }
                }
            }
        }
    }
}

pub fn main(a: &[String]) -> i32 {
    let mut i = 1;
    let mut follow = 'P';
    while i < a.len() && matches!(a[i].as_str(), "-L" | "-H" | "-P") { follow = a[i].chars().nth(1).unwrap(); i += 1; }
    let mut roots = Vec::new();
    while i < a.len() && !a[i].starts_with('-') && a[i] != "(" && a[i] != "!" { roots.push(a[i].clone()); i += 1; }
    if roots.is_empty() { roots.push(String::from(".")); }
    let f = Find { min: 0, max: usize::MAX, depth: false, xdev: false, follow, now: time::now(), st: 0, quit: false, batches: Vec::new() };
    let mut p = P { a, i, f, acts: false };
    let e = if i == a.len() { Ok(E::True) } else { p.or().and_then(|e| if p.i < a.len() { Err(format!("{}: unexpected", a[p.i])) } else { Ok(e) }) };
    let e = match e { Ok(e) => e, Err(m) => { eprintln!("find: {}", m); return 1; } };
    let e = if p.acts { e } else { E::And(vec![e, E::Print('\n')]) };
    for r in &roots { p.f.walk(r, &e); }
    p.f.finish(&e);
    p.f.st
}
