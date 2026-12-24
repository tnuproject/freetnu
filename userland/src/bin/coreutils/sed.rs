//! sed: the POSIX stream editor, with -E -i -s -z and the GNU additions in
//! common use (first~step, +N, ~N, 0,/re/, I and M flags, \U \L \E, e.g.).
use alloc::rc::Rc;
use tnu::prelude::*;
use tnu::io::Reader;
use tnu::regex::Regex;
use tnu::{fs, sys};

type Re = Option<Rc<Regex>>; // None: the last one used

enum Addr { Line(usize), Last, Re(Re), Step(usize, usize), Plus(usize), Multiple(usize) }
struct Cmd { a: Option<Addr>, b: Option<Addr>, not: bool, c: C, on: Option<usize>, /// range: the line it ends at, 0 while open
    done: bool }
enum C {
    Block(usize), End, Eq, Append(String), Insert(String), Change(String), Jump(String, usize), IfSub(String, usize), IfNot(String, usize), Label(String),
    Del, DelFirst, Get, GetAdd, Hold, HoldAdd, List(usize), Next, NextAdd, Print, PrintFirst, Quit(i32, bool), Read(String), Swap, Write(i32), Nop,
    Sub { re: Re, with: Vec<R>, all: bool, nth: usize, print: bool, to: Option<i32> },
    Tr(Vec<char>, Vec<char>),
}
enum R { Text(String), Group(usize), Case(char) }

struct P { c: Vec<char>, i: usize, ere: bool, cmds: Vec<Cmd>, blocks: Vec<usize>, files: Vec<(String, i32)> }

impl P {
    fn at(&self) -> char { self.c.get(self.i).copied().unwrap_or('\0') }
    fn blank(&mut self) { while self.i < self.c.len() && matches!(self.at(), ' ' | '\t') { self.i += 1; } }
    fn num(&mut self) -> Option<usize> { let s: String = self.c[self.i..].iter().take_while(|c| c.is_ascii_digit()).collect(); self.i += s.len(); s.parse().ok() }
    /// Text up to `d`, which is taken; \d is d, \n stays for the regex.
    fn until(&mut self, d: char, re: bool) -> Result<String, String> {
        let (mut s, mut class) = (String::new(), false);
        loop {
            if self.i >= self.c.len() { return Err(format!("missing '{}'", d)); }
            let c = self.at();
            self.i += 1;
            if c == '\\' && !class {
                let n = self.at();
                self.i += 1;
                if n == d { if re && ".*[]^$+?(){}|".contains(d) { s.push('\\'); } else if !re && d == '&' { s.push('\\'); } s.push(n); } else { s.push('\\'); s.push(n); }
                continue;
            }
            if re && c == '[' && !class { class = true; s.push(c); if self.at() == '^' { s.push('^'); self.i += 1; } if self.at() == ']' { s.push(']'); self.i += 1; } continue; }
            if c == ']' { class = false; }
            if c == d && !class { return Ok(s); }
            if c == d && class && !self.c[self.i..].iter().take_while(|c| **c != '\n').any(|c| *c == ']') { return Ok(s); }
            s.push(c);
        }
    }
    fn re(&self, s: &str, icase: bool) -> Result<Re, String> { if s.is_empty() { return Ok(None); } Ok(Some(Rc::new(Regex::new(s, self.ere, icase)?))) }

    fn addr(&mut self) -> Result<Option<Addr>, String> {
        Ok(Some(match self.at() {
            '$' => { self.i += 1; Addr::Last }
            c if c.is_ascii_digit() => { let n = self.num().unwrap_or(0); if self.at() == '~' { self.i += 1; Addr::Step(n, self.num().unwrap_or(0)) } else { Addr::Line(n) } }
            '/' | '\\' => {
                if self.at() == '\\' { self.i += 1; }
                let d = self.at();
                self.i += 1;
                let s = self.until(d, true)?;
                let mut ic = false;
                while matches!(self.at(), 'I' | 'M') { ic |= self.at() == 'I'; self.i += 1; }
                Addr::Re(self.re(&s, ic)?)
            }
            _ => return Ok(None),
        }))
    }
    /// The text of a, i, c: to the end of the line, \ continues it.
    fn text(&mut self) -> String {
        self.blank();
        if self.at() == '\\' { self.i += 1; self.blank(); if self.at() == '\n' { self.i += 1; } }
        let mut s = String::new();
        while self.i < self.c.len() {
            let c = self.at();
            self.i += 1;
            if c == '\\' && self.i < self.c.len() { s.push(self.at()); self.i += 1; continue; }
            if c == '\n' { break; }
            s.push(c);
        }
        s.push('\n');
        s
    }
    fn word(&mut self, all: bool) -> String { self.blank(); let s: String = self.c[self.i..].iter().take_while(|c| **c != '\n' && (all || !matches!(c, ';' | '}'))).collect(); self.i += s.chars().count(); s.trim_end().to_string() }
    fn file(&mut self) -> Result<i32, String> {
        let n = self.word(true);
        if n == "/dev/stdout" { return Ok(1); }
        if n == "/dev/stderr" { return Ok(2); }
        if let Some(f) = self.files.iter().find(|f| f.0 == n) { return Ok(f.1); }
        let fd = sys::open(&n, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o666);
        if fd < 0 { return Err(format!("{}: {}", n, sys::strerror(fd))); }
        self.files.push((n, fd as i32));
        Ok(fd as i32)
    }

    fn parse(&mut self) -> Result<(), String> {
        loop {
            while self.i < self.c.len() && (self.at().is_whitespace() || self.at() == ';') { self.i += 1; }
            if self.i >= self.c.len() { break; }
            let a = self.addr()?;
            self.blank();
            let mut b = None;
            if a.is_some() && self.at() == ',' {
                self.i += 1;
                self.blank();
                b = match self.at() { '+' => { self.i += 1; Some(Addr::Plus(self.num().unwrap_or(0))) } '~' => { self.i += 1; Some(Addr::Multiple(self.num().unwrap_or(0))) } _ => self.addr()? };
                if b.is_none() { return Err(String::from("address expected after ','")); }
            }
            self.blank();
            let mut not = false;
            while self.at() == '!' { not = true; self.i += 1; self.blank(); }
            let k = self.at();
            self.i += 1;
            let c = match k {
                '{' => { self.blocks.push(self.cmds.len()); C::Block(0) }
                '}' => { let Some(o) = self.blocks.pop() else { return Err(String::from("'}' without '{'")) }; let n = self.cmds.len(); self.cmds[o].c = C::Block(n); C::End }
                '#' => { while self.i < self.c.len() && self.at() != '\n' { self.i += 1; } continue; }
                '=' => C::Eq, 'd' => C::Del, 'D' => C::DelFirst, 'g' => C::Get, 'G' => C::GetAdd, 'h' => C::Hold, 'H' => C::HoldAdd, 'n' => C::Next, 'N' => C::NextAdd,
                'p' => C::Print, 'P' => C::PrintFirst, 'x' => C::Swap, 'z' => C::Nop,
                'l' => { self.blank(); C::List(self.num().unwrap_or(70)) }
                'q' | 'Q' => { self.blank(); C::Quit(self.num().unwrap_or(0) as i32, k == 'q') }
                'a' => C::Append(self.text()), 'i' => C::Insert(self.text()), 'c' => C::Change(self.text()),
                ':' => { let w: String = { self.blank(); self.c[self.i..].iter().take_while(|c| !c.is_whitespace() && **c != ';').collect() }; self.i += w.chars().count(); C::Label(w) }
                'b' => C::Jump(self.word(false), 0), 't' => C::IfSub(self.word(false), 0), 'T' => C::IfNot(self.word(false), 0),
                'r' => C::Read(self.word(true)), 'w' => C::Write(self.file()?),
                's' => self.sub()?,
                'y' => {
                    let d = self.at();
                    self.i += 1;
                    let un = |s: String| { let v: Vec<char> = s.chars().collect(); let (mut o, mut i) = (Vec::new(), 0); while i < v.len() { if v[i] == '\\' && i + 1 < v.len() { i += 1; o.push(match v[i] { 'n' => '\n', 't' => '\t', c => c }); } else { o.push(v[i]); } i += 1; } o };
                    let (x, y) = (un(self.until(d, false)?), un(self.until(d, false)?));
                    if x.len() != y.len() { return Err(String::from("y: the two lists differ in length")); }
                    C::Tr(x, y)
                }
                '\0' => return Err(String::from("missing command")),
                k => return Err(format!("unknown command '{}'", k)),
            };
            if !matches!(c, C::Block(_) | C::Append(_) | C::Insert(_) | C::Change(_)) {
                self.blank();
                if self.i < self.c.len() && !matches!(self.at(), ';' | '\n' | '}' | '#') { return Err(format!("extra characters after '{}'", k)); }
            }
            self.cmds.push(Cmd { a, b, not, c, on: None, done: false });
        }
        if !self.blocks.is_empty() { return Err(String::from("'{' without '}'")); }
        let labels: Vec<(String, usize)> = self.cmds.iter().enumerate().filter_map(|(i, c)| if let C::Label(l) = &c.c { Some((l.clone(), i)) } else { None }).collect();
        let end = self.cmds.len();
        for c in &mut self.cmds { if let C::Jump(l, to) | C::IfSub(l, to) | C::IfNot(l, to) = &mut c.c { *to = if l.is_empty() { end } else { labels.iter().find(|x| x.0 == *l).ok_or(format!("no label '{}'", l))?.1 }; } }
        Ok(())
    }

    fn sub(&mut self) -> Result<C, String> {
        let d = self.at();
        self.i += 1;
        if d == '\n' || d == '\\' || d == '\0' { return Err(String::from("s: bad delimiter")); }
        let re = self.until(d, true)?;
        let t: Vec<char> = self.until(d, false)?.chars().collect();
        let (mut with, mut lit, mut i) = (Vec::new(), String::new(), 0);
        while i < t.len() {
            let mut put = |r: R| { if !lit.is_empty() { with.push(R::Text(core::mem::take(&mut lit))); } with.push(r); };
            match t[i] {
                '&' => put(R::Group(0)),
                '\\' if i + 1 < t.len() => { i += 1; match t[i] { c if c.is_ascii_digit() => put(R::Group(c as usize - '0' as usize)), 'n' => lit.push('\n'), 't' => lit.push('\t'), 'r' => lit.push('\r'), 'a' => lit.push('\x07'), 'f' => lit.push('\x0c'), 'v' => lit.push('\x0b'), c @ ('U' | 'L' | 'E' | 'u' | 'l') => put(R::Case(c)), c => lit.push(c) } }
                c => lit.push(c),
            }
            i += 1;
        }
        if !lit.is_empty() { with.push(R::Text(lit)); }
        let (mut all, mut nth, mut print, mut to, mut ic) = (false, 0, false, None, false);
        loop {
            match self.at() {
                'g' => all = true, 'p' => print = true, 'i' | 'I' => ic = true, 'M' | 'm' => {}
                c if c.is_ascii_digit() => { nth = self.num().unwrap_or(0); if nth == 0 { return Err(String::from("s: match 0")); } continue; }
                'w' => { self.i += 1; to = Some(self.file()?); break; }
                _ => break,
            }
            self.i += 1;
        }
        let re = self.re(&re, ic)?;
        if let Some(r) = &re { for w in &with { if let R::Group(g) = w { if *g > r.groups() { return Err(format!("s: no group \\{}", g)); } } } }
        Ok(C::Sub { re, with, all, nth, print, to })
    }
}

/// The input files, one line ahead to know the last one.
struct In { files: Vec<String>, k: usize, r: Option<Reader>, ahead: Option<String>, st: i32, sep: bool, /// the file of `ahead` began with it
    fresh: bool, name: String, fd: i32 }
impl In {
    fn fill(&mut self) {
        loop {
            if self.r.is_none() {
                let Some(f) = self.files.get(self.k) else { self.ahead = None; return };
                self.k += 1;
                let fd = if f == "-" { 0 } else { sys::open(f, sys::O_RDONLY, 0) };
                if fd < 0 || fs::is_dir(f) { eprintln!("sed: {}: {}", f, if fd < 0 { sys::strerror(fd) } else { "is a directory" }); if fd > 0 { sys::close(fd as i32); } self.st = 2; continue; }
                self.name = f.clone();
                self.fd = fd as i32;
                self.r = Some(Reader::new(fd as i32));
                self.fresh = true;
            }
            self.ahead = self.r.as_mut().unwrap().read_line();
            if self.ahead.is_some() { return; }
            if self.fd > 0 { sys::close(self.fd); }
            self.r = None;
            if self.sep { return; }
        }
    }
}

fn hit(a: &Addr, n: usize, last: bool, s: &[char], re: &mut Re) -> bool {
    match a {
        Addr::Line(l) => *l == n,
        Addr::Last => last,
        Addr::Step(f, st) => if *st == 0 { n == *f } else { n >= *f && (n - f) % st == 0 },
        Addr::Re(r) => { if r.is_some() { *re = r.clone(); } re.as_ref().is_some_and(|r| r.matches(s)) }
        _ => false,
    }
}

pub fn main(a: &[String]) -> i32 {
    let (mut quiet, mut ere, mut inplace, mut sep) = (false, false, None::<String>, false);
    let (mut script, mut files) = (None::<String>, Vec::new());
    let mut i = 1;
    let add = |script: &mut Option<String>, s: &str| match script { Some(x) => { x.push('\n'); x.push_str(s); } None => *script = Some(s.to_string()) };
    while i < a.len() {
        let w = &a[i];
        if w == "--" { files.extend_from_slice(&a[i + 1..]); break; }
        if let Some(l) = w.strip_prefix("--") {
            match l.split_once('=').unwrap_or((l, "")) {
                ("quiet" | "silent", _) => quiet = true, ("regexp-extended", _) => ere = true, ("separate", _) => sep = true, ("in-place", s) => inplace = Some(s.to_string()), ("posix" | "unbuffered" | "sandbox", _) => {}
                ("expression", s) => add(&mut script, s), ("file", s) => match fs::read_to_string(s) { Ok(t) => add(&mut script, t.trim_end_matches('\n')), Err(e) => { eprintln!("sed: {}: {}", s, sys::strerror(e)); return 1; } },
                ("version", _) => { println!("sed (FreeTNU) 1.0"); return 0; }
                _ => { eprintln!("sed: {}: no such option", w); return 1; }
            }
        } else if w.len() > 1 && w.starts_with('-') {
            let c: Vec<char> = w[1..].chars().collect();
            let mut k = 0;
            while k < c.len() {
                let rest: String = c[k + 1..].iter().collect();
                match c[k] {
                    'n' => quiet = true, 'E' | 'r' => ere = true, 's' => sep = true, 'u' => {}
                    'i' => { inplace = Some(rest); break; }
                    o @ ('e' | 'f') => {
                        let v = if rest.is_empty() { i += 1; a.get(i).cloned().unwrap_or_default() } else { rest };
                        if o == 'e' { add(&mut script, &v); } else { match if v == "-" { Ok(String::from_utf8_lossy(&Reader::new(0).read_all()).into_owned()) } else { fs::read_to_string(&v) } { Ok(t) => add(&mut script, t.trim_end_matches('\n')), Err(e) => { eprintln!("sed: {}: {}", v, sys::strerror(e)); return 1; } } }
                        break;
                    }
                    o => { eprintln!("sed: -{}: no such option", o); return 1; }
                }
                k += 1;
            }
        } else { files.push(w.clone()); }
        i += 1;
    }
    let script = match script { Some(s) => s, None if !files.is_empty() => files.remove(0), None => { eprintln!("usage: sed [-nEsi] [-e SCRIPT] [-f FILE] [SCRIPT] [FILE...]"); return 1; } };
    if script.starts_with("#n\n") { quiet = true; }
    let mut p = P { c: script.chars().collect(), i: 0, ere, cmds: Vec::new(), blocks: Vec::new(), files: Vec::new() };
    if let Err(e) = p.parse() { eprintln!("sed: at character {}: {}", p.i.min(p.c.len()), e); return 1; }
    if files.is_empty() { files.push(String::from("-")); }
    let Some(suffix) = inplace else { return run(&mut p.cmds, files, quiet, sep) };
    // -i: each file on its own, written beside it and then put in its place
    let mut st = 0;
    for f in files {
        let s = match sys::stat(&f) { Ok(s) if s.is_file() => s, Ok(_) => { eprintln!("sed: {}: not a regular file", f); st = 4; continue; } Err(e) => { eprintln!("sed: {}: {}", f, sys::strerror(e)); st = 2; continue; } };
        let real = super::misc::resolve(&f).unwrap_or(f.clone());
        let tmp = format!("{}/.sed.{}", fs::dirname(&real), sys::getpid());
        let fd = sys::open(&tmp, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o600);
        if fd < 0 { eprintln!("sed: {}: {}", tmp, sys::strerror(fd)); return 4; }
        tnu::io::flush();
        let old = sys::dup(1) as i32;
        sys::dup2(fd as i32, 1);
        sys::close(fd as i32);
        for c in &mut p.cmds { c.on = None; c.done = false; }
        let r = run(&mut p.cmds, vec![f.clone()], quiet, false);
        tnu::io::flush();
        let bad = tnu::io::output_error();
        sys::dup2(old, 1);
        sys::close(old);
        if let Some(e) = bad { eprintln!("sed: {}: {}", f, sys::strerror(e)); sys::unlink(&tmp); return 4; }
        sys::chown(&tmp, s.uid, s.gid);
        sys::chmod(&tmp, s.mode & 0o7777);
        if !suffix.is_empty() { let b = if suffix.contains('*') { fs::join(&fs::dirname(&real), &suffix.replace('*', fs::basename(&real))) } else { real.clone() + &suffix }; sys::rename(&real, &b); }
        let e = sys::rename(&tmp, &real);
        if e < 0 { eprintln!("sed: {}: {}", f, sys::strerror(e)); sys::unlink(&tmp); return 4; }
        st = st.max(r);
    }
    st
}

fn run(cmds: &mut [Cmd], files: Vec<String>, quiet: bool, sep: bool) -> i32 {
    let mut inp = In { files, k: 0, r: None, ahead: None, st: 0, sep, fresh: false, name: String::new(), fd: -1 };
    let (mut space, mut hold): (Vec<char>, Vec<char>) = (Vec::new(), Vec::new());
    let (mut n, mut after, mut re): (usize, Vec<(bool, String)>, Re) = (0, Vec::new(), None);
    let show = |v: &[char]| { let mut s: String = v.iter().collect(); s.push('\n'); print!("{}", s); };
    fn flush_after(after: &mut Vec<(bool, String)>) { for (file, t) in after.drain(..) { if file { if let Ok(b) = fs::read(&t) { tnu::io::flush(); tnu::io::write_all(1, &b); } } else { print!("{}", t); } } }
    // the next line; None at the end
    fn take(inp: &mut In, n: &mut usize) -> Option<Vec<char>> {
        if inp.ahead.is_none() { if inp.sep { while inp.ahead.is_none() { if inp.r.is_none() && inp.k >= inp.files.len() { return None; } inp.fill(); } } else { return None; } }
        if inp.sep && inp.fresh { *n = 0; inp.fresh = false; }
        let l = inp.ahead.take()?;
        *n += 1;
        inp.fill();
        Some(l.chars().collect())
    }
    inp.fill();
    let mut again = false;
    'line: loop {
        if !again { match take(&mut inp, &mut n) { Some(l) => space = l, None => break } }
        again = false;
        let mut subbed = false;
        let mut k = 0;
        while k < cmds.len() {
            let last = inp.ahead.is_none();
            let c = &mut cmds[k];
            let mut ends = true; // for c: the last line of the range
            let on = match (&c.a, &c.b) {
                (None, _) => true,
                (Some(a), None) => hit(a, n, last, &space, &mut re),
                (Some(a), Some(b)) => {
                    let zero = matches!(a, Addr::Line(0)) && !c.done;
                    if zero { c.done = true; c.on = Some(0); }
                    if let Some(to) = c.on {
                        ends = if to > 0 { n >= to } else { hit(b, n, last, &space, &mut re) };
                        if ends { c.on = None; }
                        to == 0 || n <= to
                    } else if hit(a, n, last, &space, &mut re) {
                        let to = match b { Addr::Line(l) => *l, Addr::Plus(p) => n + p, Addr::Multiple(m) if *m > 0 => n.div_ceil(*m) * m, Addr::Multiple(_) => n, _ => 0 };
                        ends = matches!(b, Addr::Line(_) | Addr::Plus(_) | Addr::Multiple(_)) && to <= n || matches!(b, Addr::Last) && last;
                        if !ends { c.on = Some(to); }
                        true
                    } else { false }
                }
            } != c.not;
            if !on { if let C::Block(e) = c.c { k = e; } k += 1; continue; }
            match &c.c {
                C::Block(_) | C::End | C::Label(_) => {}
                C::Nop => space.clear(),
                C::Eq => println!("{}", n),
                C::Append(t) => after.push((false, t.clone())),
                C::Read(f) => after.push((true, f.clone())),
                C::Insert(t) => print!("{}", t),
                C::Change(t) => { if ends || c.not { print!("{}", t); } flush_after(&mut after); continue 'line; }
                C::Jump(_, to) => { k = *to; continue; }
                C::IfSub(_, to) => if core::mem::take(&mut subbed) { k = *to; continue; },
                C::IfNot(_, to) => if !core::mem::take(&mut subbed) { k = *to; continue; },
                C::Del => { flush_after(&mut after); continue 'line; }
                C::DelFirst => {
                    flush_after(&mut after);
                    if let Some(p) = space.iter().position(|c| *c == '\n') { space.drain(..=p); again = true; }
                    continue 'line;
                }
                C::Get => space = hold.clone(),
                C::GetAdd => { space.push('\n'); space.extend_from_slice(&hold); }
                C::Hold => hold = space.clone(),
                C::HoldAdd => { hold.push('\n'); hold.extend_from_slice(&space); }
                C::Swap => core::mem::swap(&mut space, &mut hold),
                C::List(w) => {
                    let (mut o, mut col) = (String::new(), 0);
                    for c in &space {
                        let t = match c { '\\' => String::from("\\\\"), '\n' => String::from("\\n"), '\t' => String::from("\\t"), '\r' => String::from("\\r"), '\x07' => String::from("\\a"), '\x08' => String::from("\\b"), '\x0c' => String::from("\\f"), '\x0b' => String::from("\\v"), c if c.is_ascii_graphic() || *c == ' ' => c.to_string(), c => { let mut b = [0; 4]; c.encode_utf8(&mut b).bytes().map(|b| format!("\\{:03o}", b)).collect() } };
                        if *w > 1 && col + t.len() > w - 1 { o.push_str("\\\n"); col = 0; }
                        col += t.len();
                        o.push_str(&t);
                    }
                    println!("{}$", o);
                }
                C::Next => { if inp.ahead.is_none() && !(inp.sep && inp.k < inp.files.len()) { if !quiet { show(&space); } flush_after(&mut after); return inp.st; } if !quiet { show(&space); } flush_after(&mut after); match take(&mut inp, &mut n) { Some(l) => space = l, None => return inp.st } }
                C::NextAdd => {
                    flush_after(&mut after);
                    match take(&mut inp, &mut n) { Some(l) => { space.push('\n'); space.extend(l); } None => { if !quiet { show(&space); } return inp.st; } }
                }
                C::Print => show(&space),
                C::PrintFirst => show(&space[..space.iter().position(|c| *c == '\n').unwrap_or(space.len())]),
                C::Quit(code, print) => { if *print { if !quiet { show(&space); } flush_after(&mut after); } return *code; }
                C::Write(fd) => write(*fd, &space),
                C::Tr(x, y) => for c in &mut space { if let Some(p) = x.iter().position(|x| x == c) { *c = y[p]; } },
                C::Sub { re: r, with, all, nth, print, to } => {
                    if r.is_some() { re = r.clone(); }
                    let Some(r) = re.clone() else { eprintln!("sed: no previous regular expression"); return 1 };
                    let (mut out, mut pos, mut count, mut did) = (Vec::new(), 0, 0, false);
                    let (mut from, mut ended) = (0, usize::MAX);
                    while let Some(m) = r.captures(&space, from) {
                        let (s, e) = m[0].unwrap();
                        // nothing matched right after a match: that is no match
                        if s == e && s == ended { from = e + 1; ended = usize::MAX; continue; }
                        count += 1;
                        if count >= (*nth).max(1) {
                            out.extend_from_slice(&space[pos..s]);
                            replace(with, &space, &m, &mut out);
                            pos = e;
                            did = true;
                            if !all { break; }
                        }
                        ended = e;
                        from = if e > s { e } else { e + 1 };
                    }
                    if did {
                        out.extend_from_slice(&space[pos..]);
                        space = out;
                        subbed = true;
                        if *print { show(&space); }
                        if let Some(fd) = to { write(*fd, &space); }
                    }
                }
            }
            k += 1;
        }
        if !quiet { show(&space); }
        flush_after(&mut after);
        if tnu::io::output_error().is_some() { return 4; }
    }
    inp.st
}

fn write(fd: i32, s: &[char]) { let mut t: String = s.iter().collect(); t.push('\n'); if fd == 1 { print!("{}", t); } else { tnu::io::write_all(fd, t.as_bytes()); } }

fn replace(with: &[R], s: &[char], m: &tnu::regex::Caps, out: &mut Vec<char>) {
    let (mut case, mut one) = ('E', ' ');
    let mut put = |c: char, case: char, one: &mut char| {
        let up = |c: char, u: bool| -> Vec<char> { if u { c.to_uppercase().collect() } else { c.to_lowercase().collect() } };
        match (core::mem::replace(one, ' '), case) { ('u', _) => out.extend(up(c, true)), ('l', _) => out.extend(up(c, false)), (_, 'U') => out.extend(up(c, true)), (_, 'L') => out.extend(up(c, false)), _ => out.push(c) }
    };
    for w in with {
        match w {
            R::Text(t) => for c in t.chars() { put(c, case, &mut one); },
            R::Group(g) => if let Some(Some((a, b))) = m.get(*g) { for c in &s[*a..*b] { put(*c, case, &mut one); } },
            R::Case(c @ ('u' | 'l')) => one = *c,
            R::Case(c) => case = *c,
        }
    }
}
