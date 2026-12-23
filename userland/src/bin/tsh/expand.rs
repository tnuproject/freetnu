//! Word expansion: tilde, parameters, command substitution, arithmetic,
//! field splitting, pathnames. A failed expansion returns Err: the message is
//! out already and the shell has been told to stop (see Shell::fail).
use crate::parse::{is_name, Op, Seg, Word};
use crate::Shell;
use alloc::rc::Rc;
use tnu::prelude::*;
use tnu::{fs, sys};

/// Characters and whether each was quoted.
pub type Text = Vec<(char, bool)>;
pub type Res<T> = Result<T, ()>;

pub fn plain(t: &[(char, bool)]) -> String { t.iter().map(|c| c.0).collect() }

struct Fields { out: Vec<Text>, cur: Option<Text>, space: bool, split: bool, ifs: Vec<char> }

impl Fields {
    fn lit(&mut self, s: &str, q: bool) { let c = self.cur.get_or_insert_with(Vec::new); c.extend(s.chars().map(|c| (c, q))); }
    fn end(&mut self) { if let Some(c) = self.cur.take() { self.out.push(c); } }
    /// The result of an unquoted expansion: split at IFS.
    fn value(&mut self, s: &str) {
        if !self.split { if !s.is_empty() { self.lit(s, false); } return; }
        for c in s.chars() {
            if !self.ifs.contains(&c) { self.cur.get_or_insert_with(Vec::new).push((c, false)); self.space = false; }
            else if matches!(c, ' ' | '\t' | '\n') { if self.cur.is_some() { self.end(); self.space = true; } }
            else if self.cur.is_some() { self.end(); self.space = false; }
            else if self.space { self.space = false; }
            else { self.out.push(Vec::new()); }
        }
    }
}

impl Shell {
    fn fields(&mut self, w: &[Seg], split: bool) -> Res<Vec<Text>> {
        let ifs = self.var("IFS").unwrap_or_else(|| String::from(" \t\n")).chars().collect();
        let mut f = Fields { out: Vec::new(), cur: None, space: false, split, ifs };
        self.segs(w, &mut f, false)?;
        f.end();
        Ok(f.out)
    }

    /// `sub`: inside ${x-word}, where unquoted text is split as well.
    fn segs(&mut self, w: &[Seg], f: &mut Fields, sub: bool) -> Res<()> {
        for s in w {
            match s {
                Seg::Lit(t, q) => if sub && !q { f.value(t) } else { f.lit(t, *q) },
                Seg::Tilde(user) => {
                    let h = if user.is_empty() { self.var("HOME") } else { tnu::users::by_name(user).map(|u| u.home) };
                    f.lit(&h.unwrap_or_else(|| format!("~{}", user)), true);
                }
                Seg::Cmd(l, q) => { let v = self.substitute(l)?; if *q { f.lit(&v, true) } else { f.value(&v) } }
                Seg::Arith(t, q) => { let v = format!("{}", self.arith(t)?); if *q { f.lit(&v, true) } else { f.value(&v) } }
                Seg::Param { name, op, arg, arg2, q } => self.param(name, *op, arg, arg2, *q, f)?,
            }
        }
        Ok(())
    }

    /// Fields of a word, with pathnames expanded.
    pub fn expand(&mut self, w: &[Seg]) -> Res<Vec<String>> {
        let mut out = Vec::new();
        for f in self.fields(w, true)? {
            if !self.opts.noglob && f.iter().any(|(c, q)| !q && matches!(c, '*' | '?' | '[')) {
                let g = glob(&f);
                if !g.is_empty() { out.extend(g); continue; }
            }
            out.push(plain(&f));
        }
        Ok(out)
    }
    /// A word as one string (assignments, redirections, here-documents).
    pub fn text(&mut self, w: &[Seg]) -> Res<String> { Ok(plain(&self.pattern(w)?)) }
    /// The same, remembering what was quoted.
    pub fn pattern(&mut self, w: &[Seg]) -> Res<Text> { Ok(self.fields(w, false)?.concat()) }

    fn param(&mut self, name: &str, op: Op, arg: &Word, arg2: &Word, q: bool, f: &mut Fields) -> Res<()> {
        if op == Op::Bad { return self.fail(&format!("{}: bad substitution", name)); }
        let list = name == "@" || name == "*";
        let val = if list { if self.args.len() > 1 { Some(String::new()) } else { None } } else { self.lookup(name) };
        let empty = |colon: bool| match &val { None => true, Some(v) => colon && if list { self.args.len() == 2 && self.args[1].is_empty() } else { v.is_empty() } };
        match op {
            Op::Default(c) if empty(c) => { if q { f.lit("", true); } return self.segs(arg, f, !q); }
            Op::Assign(c) if empty(c) => {
                if !is_name(name) { return self.fail(&format!("{}: cannot assign", name)); }
                let v = self.text(arg)?;
                self.assign(name, &v)?;
                if q { f.lit(&v, true) } else { f.value(&v) }
                return Ok(());
            }
            Op::Error(c) if empty(c) => {
                let m = self.text(arg)?;
                return self.fail(&format!("{}: {}", name, if m.is_empty() { "parameter not set" } else { &m }));
            }
            Op::Alt(c) => { let e = empty(c); if q { f.lit("", true); } return if e { Ok(()) } else { self.segs(arg, f, !q) }; }
            _ => {}
        }
        if val.is_none() && !list && self.opts.nounset && !matches!(op, Op::Default(_) | Op::Assign(_)) { return self.fail(&format!("{}: parameter not set", name)); }
        if op == Op::Len {
            let n = if list { self.args.len() - 1 } else { val.map_or(0, |v| v.chars().count()) };
            let n = format!("{}", n);
            if q { f.lit(&n, true) } else { f.value(&n) }
            return Ok(());
        }
        let edit = self.editor(op, arg, arg2)?;
        if list {
            let mut items: Vec<String> = self.args.iter().skip(1).cloned().collect();
            if let Edit::Sub(a, b) = &edit {
                // ${@:2:3}: positions, not characters; 0 is the shell itself
                let all: Vec<String> = self.args.clone();
                let from = if *a < 0 { (all.len() as i64 + a).max(0) } else { *a } as usize;
                items = all.into_iter().skip(from).take(b.unwrap_or(i64::MAX).max(0) as usize).collect();
            } else { for i in &mut items { *i = edit.apply(i); } }
            if name == "*" && q || !f.split {
                let sep = if name == "@" { Some(' ') } else { match self.var("IFS") { None => Some(' '), Some(s) => s.chars().next() } };
                let mut s = String::new();
                for (k, i) in items.iter().enumerate() { if k > 0 { s.extend(sep); } s.push_str(i); }
                f.lit(&s, q);
                return Ok(());
            }
            for (k, i) in items.iter().enumerate() {
                if k > 0 { f.end(); }
                if q { f.lit(i, true) } else { f.value(i) }
            }
            return Ok(());
        }
        let v = edit.apply(&val.unwrap_or_default());
        if q { f.lit(&v, true) } else { f.value(&v) }
        Ok(())
    }

    fn editor(&mut self, op: Op, arg: &Word, arg2: &Word) -> Res<Edit> {
        Ok(match op {
            Op::Suffix(l) => Edit::Suffix(self.pattern(arg)?, l),
            Op::Prefix(l) => Edit::Prefix(self.pattern(arg)?, l),
            Op::Replace(k) => Edit::Replace(k, self.pattern(arg)?, self.text(arg2)?),
            Op::Substr => { let a = self.arith(arg)?; Edit::Sub(a, if arg2.is_empty() { None } else { Some(self.arith(arg2)?) }) }
            Op::Upper(all) => Edit::Case(true, all),
            Op::Lower(all) => Edit::Case(false, all),
            _ => Edit::None,
        })
    }

    pub fn arith(&mut self, w: &[Seg]) -> Res<i64> {
        let t = self.text(w)?;
        self.calc(&t, 0)
    }
    pub fn calc(&mut self, t: &str, depth: u32) -> Res<i64> {
        let c: Vec<char> = t.chars().collect();
        let mut a = Arith { c, i: 0, sh: self, live: true, depth };
        a.space();
        if a.i == a.c.len() { return Ok(0); }
        let r = a.comma().and_then(|v| if a.i < a.c.len() { Err(String::from("syntax error")) } else { Ok(v) });
        match r { Ok(v) => Ok(v), Err(e) if e.is_empty() => Err(()), Err(e) => self.fail(&format!("arithmetic: {}: '{}'", e, t.trim())) }
    }

    fn substitute(&mut self, l: &Rc<crate::parse::List>) -> Res<String> {
        let Ok((r, w)) = sys::pipe() else { return self.fail("cannot create a pipe") };
        let pid = self.fork();
        if pid == 0 {
            sys::close(r);
            if w != 1 { sys::dup2(w, 1); sys::close(w); }
            self.child_exit(|sh| sh.run_list(l));
        }
        sys::close(w);
        let out = tnu::io::Reader::new(r).read_all();
        sys::close(r);
        if pid < 0 { return self.fail("cannot fork"); }
        let st = self.wait_child(pid as i32);
        self.subst = Some(st);
        Ok(String::from_utf8_lossy(&out).replace('\0', "").trim_end_matches('\n').to_string())
    }
}

enum Edit { None, Suffix(Text, bool), Prefix(Text, bool), Replace(char, Text, String), Sub(i64, Option<i64>), Case(bool, bool) }

impl Edit {
    fn apply(&self, s: &str) -> String {
        let c: Vec<char> = s.chars().collect();
        let n = c.len();
        let str = |c: &[char]| -> String { c.iter().collect() };
        match self {
            Edit::None => s.to_string(),
            Edit::Prefix(p, longest) => {
                let hit = |k: &usize| matches(p, &c[..*k]);
                let k = if *longest { (0..=n).rev().find(hit) } else { (0..=n).find(hit) };
                str(&c[k.unwrap_or(0)..])
            }
            Edit::Suffix(p, longest) => {
                let hit = |k: &usize| matches(p, &c[*k..]);
                let k = if *longest { (0..=n).find(hit) } else { (0..=n).rev().find(hit) };
                str(&c[..k.unwrap_or(n)])
            }
            Edit::Replace(kind, p, with) => {
                if p.is_empty() { return s.to_string(); }
                let (mut o, mut i) = (String::new(), 0);
                while i <= n {
                    let hit = match kind {
                        '#' if i > 0 => None,
                        '%' => if matches(p, &c[i..]) { Some(n) } else { None },
                        _ => (i..=n).rev().find(|e| matches(p, &c[i..*e])),
                    };
                    match hit {
                        Some(e) if e > i => { o.push_str(with); i = e; if *kind != '/' { break; } }
                        _ => { if i < n { o.push(c[i]); } i += 1; }
                    }
                }
                if i < n { o.push_str(&str(&c[i..])); }
                o
            }
            Edit::Sub(a, b) => {
                let n = n as i64;
                let from = if *a < 0 { n + a } else { *a };
                if from < 0 || from > n { return String::new(); }
                let to = match b { None => n, Some(b) if *b < 0 => n + b, Some(b) => (from + b).min(n) };
                if to <= from { String::new() } else { str(&c[from as usize..to as usize]) }
            }
            Edit::Case(up, all) => c.iter().enumerate().map(|(i, c)| if i > 0 && !all { c.to_string() } else if *up { c.to_uppercase().collect() } else { c.to_lowercase().collect::<String>() }).collect(),
        }
    }
}

// ------------------------------------------------------------------ patterns

/// Does the whole of `t` match the pattern? Quoted characters stand for themselves.
pub fn matches(p: &[(char, bool)], t: &[char]) -> bool {
    // the last * and where it matched up to: no exponential backtracking
    let (mut i, mut j) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    loop {
        let step = match p.get(i) {
            Some(('*', false)) => { star = Some((i + 1, j)); i += 1; continue; }
            None if j == t.len() => return true,
            None => None,
            Some(_) if j >= t.len() => None,
            Some(('?', false)) => Some(i + 1),
            Some(('[', false)) => match bracket(p, i, t[j]) { Some((hit, next)) => if hit { Some(next) } else { None }, None => if t[j] == '[' { Some(i + 1) } else { None } },
            Some((c, _)) => if *c == t[j] { Some(i + 1) } else { None },
        };
        match (step, &mut star) {
            (Some(n), _) => { i = n; j += 1; }
            (None, Some((si, sj))) if *sj < t.len() => { *sj += 1; i = *si; j = *sj; }
            _ => return false,
        }
    }
}

/// The bracket expression at p[i] against `c`: matched, and what follows it.
fn bracket(p: &[(char, bool)], i: usize, c: char) -> Option<(bool, usize)> {
    let mut k = i + 1;
    let neg = matches!(p.get(k), Some(('!' | '^', false)));
    if neg { k += 1; }
    let (mut hit, first) = (false, k);
    loop {
        let (a, q) = *p.get(k)?;
        if a == ']' && !q && k > first { return Some((hit != neg, k + 1)); }
        if a == '[' && !q && p.get(k + 1).is_some_and(|x| x.0 == ':') {
            if let Some(e) = p[k + 2..].windows(2).position(|w| w[0].0 == ':' && w[1].0 == ']') {
                hit |= match plain(&p[k + 2..k + 2 + e]).as_str() {
                    "alpha" => c.is_alphabetic(), "digit" => c.is_ascii_digit(), "alnum" => c.is_alphanumeric(), "upper" => c.is_uppercase(), "lower" => c.is_lowercase(),
                    "space" => c.is_ascii_whitespace() || c == '\x0b', "blank" => c == ' ' || c == '\t', "punct" => c.is_ascii_punctuation(), "xdigit" => c.is_ascii_hexdigit(),
                    "cntrl" => c.is_control(), "print" => !c.is_control(), "graph" => !c.is_control() && c != ' ', _ => false,
                };
                k += e + 4;
                continue;
            }
        }
        if p.get(k + 1).is_some_and(|x| *x == ('-', false)) && p.get(k + 2).is_some_and(|x| *x != (']', false)) {
            hit |= a <= c && c <= p[k + 2].0;
            k += 3;
        } else { hit |= a == c; k += 1; }
    }
}

/// The existing files a pattern names, sorted; empty if none.
pub fn glob(p: &[(char, bool)]) -> Vec<String> {
    let mut cur = vec![String::new()];
    let parts: Vec<&[(char, bool)]> = p.split(|c| c.0 == '/').collect();
    for (k, part) in parts.iter().enumerate() {
        let last = k + 1 == parts.len();
        let mut next = Vec::new();
        for base in &cur {
            if !part.iter().any(|(c, q)| !q && matches!(c, '*' | '?' | '[')) {
                let n = format!("{}{}{}", base, plain(part), if last { "" } else { "/" });
                if n.is_empty() || sys::lstat(&n).is_ok() { next.push(n); }
                continue;
            }
            let Ok(es) = fs::read_dir(if base.is_empty() { "." } else { base }) else { continue };
            for e in es {
                if e.name.starts_with('.') && part[0].0 != '.' { continue; }
                if !matches(part, &e.name.chars().collect::<Vec<_>>()) { continue; }
                let n = format!("{}{}", base, e.name);
                if last { next.push(n); } else if fs::is_dir(&n) { next.push(n + "/"); }
            }
        }
        cur = next;
    }
    cur.sort();
    cur
}

// ---------------------------------------------------------------- arithmetic

type A<T> = Result<T, String>;

/// `live`: false in the branch of ?:, && or || that is not taken.
struct Arith<'a> { c: Vec<char>, i: usize, sh: &'a mut Shell, live: bool, depth: u32 }

const BIN: [(&str, u8); 19] = [("||", 1), ("&&", 2), ("==", 6), ("!=", 6), ("<=", 7), (">=", 7), ("<<", 8), (">>", 8), ("**", 11), ("|", 3), ("^", 4), ("&", 5), ("<", 7), (">", 7), ("+", 9), ("-", 9), ("*", 10), ("/", 10), ("%", 10)];

impl Arith<'_> {
    fn space(&mut self) { while self.i < self.c.len() && self.c[self.i].is_whitespace() { self.i += 1; } }
    fn at(&self, s: &str) -> bool { s.chars().enumerate().all(|(k, c)| self.c.get(self.i + k) == Some(&c)) }
    fn eat(&mut self, s: &str) -> bool { self.space(); if self.at(s) { self.i += s.len(); true } else { false } }
    fn name(&mut self) -> String {
        self.space();
        let s: String = self.c[self.i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_').collect();
        if is_name(&s) { self.i += s.len(); s } else { String::new() }
    }
    fn value(&mut self, n: &str) -> A<i64> {
        if !self.live { return Ok(0); }
        let Some(v) = self.sh.lookup(n) else {
            if self.sh.opts.nounset { let _: Res<()> = self.sh.fail(&format!("{}: parameter not set", n)); return Err(String::new()); }
            return Ok(0);
        };
        if v.trim().is_empty() { return Ok(0); }
        if self.depth > 50 { return Err(String::from("expression refers to itself")); }
        self.sh.calc(&v, self.depth + 1).map_err(|_| String::new())
    }
    fn set(&mut self, n: &str, v: i64) -> A<i64> { if self.live { self.sh.assign(n, &format!("{}", v)).map_err(|_| String::new())?; } Ok(v) }

    fn comma(&mut self) -> A<i64> { loop { let v = self.assign()?; if !self.eat(",") { self.space(); return Ok(v); } } }

    fn assign(&mut self) -> A<i64> {
        let back = self.i;
        let n = self.name();
        if !n.is_empty() {
            self.space();
            for o in ["<<=", ">>=", "+=", "-=", "*=", "/=", "%=", "&=", "|=", "^=", "="] {
                if !self.at(o) || self.at("==") { continue; }
                self.i += o.len();
                let r = self.assign()?;
                let v = if o == "=" { r } else { let l = self.value(&n)?; self.bin(&o[..o.len() - 1], l, r)? };
                return self.set(&n, v);
            }
        }
        self.i = back;
        self.ternary()
    }

    fn ternary(&mut self) -> A<i64> {
        let c = self.binary(1)?;
        if !self.eat("?") { return Ok(c); }
        let live = self.live;
        self.live = live && c != 0;
        let a = self.assign()?;
        if !self.eat(":") { return Err(String::from("':' expected")); }
        self.live = live && c == 0;
        let b = self.assign()?;
        self.live = live;
        Ok(if c != 0 { a } else { b })
    }

    fn binary(&mut self, min: u8) -> A<i64> {
        let mut l = self.unary()?;
        loop {
            self.space();
            let Some((o, p)) = BIN.iter().find(|(o, _)| self.at(o)).copied() else { return Ok(l) };
            let assigns = self.c.get(self.i + o.len()) == Some(&'=') && !matches!(o, "==" | "!=" | "<=" | ">=" | "<" | ">" | "&&" | "||");
            if p < min || assigns { return Ok(l); }
            self.i += o.len();
            let live = self.live;
            if o == "&&" { self.live = live && l != 0; }
            if o == "||" { self.live = live && l == 0; }
            let r = self.binary(if o == "**" { p } else { p + 1 })?;
            self.live = live;
            l = self.bin(o, l, r)?;
        }
    }

    fn bin(&self, o: &str, l: i64, r: i64) -> A<i64> {
        Ok(match o {
            "||" => (l != 0 || r != 0) as i64, "&&" => (l != 0 && r != 0) as i64,
            "|" => l | r, "^" => l ^ r, "&" => l & r,
            "==" => (l == r) as i64, "!=" => (l != r) as i64, "<" => (l < r) as i64, ">" => (l > r) as i64, "<=" => (l <= r) as i64, ">=" => (l >= r) as i64,
            "<<" => l.wrapping_shl(r as u32), ">>" => l.wrapping_shr(r as u32),
            "+" => l.wrapping_add(r), "-" => l.wrapping_sub(r), "*" => l.wrapping_mul(r),
            "/" | "%" if r == 0 => if self.live { return Err(String::from("division by zero")) } else { 0 },
            "/" => l.wrapping_div(r), "%" => l.wrapping_rem(r),
            _ if r < 0 => return Err(String::from("negative exponent")),
            _ => l.wrapping_pow(r.min(u32::MAX as i64) as u32),
        })
    }

    fn unary(&mut self) -> A<i64> {
        self.depth += 1;
        if self.depth > 200 { return Err(String::from("nested too deeply")); }
        let r = self.unary_();
        self.depth -= 1;
        r
    }
    fn unary_(&mut self) -> A<i64> {
        self.space();
        for (o, d) in [("++", 1), ("--", -1)] {
            if self.at(o) {
                let back = self.i;
                self.i += 2;
                let n = self.name();
                if !n.is_empty() { let v = self.value(&n)?.wrapping_add(d); return self.set(&n, v); }
                self.i = back;
            }
        }
        if self.eat("+") { return self.unary(); }
        if self.eat("-") { return Ok(self.unary()?.wrapping_neg()); }
        if self.eat("!") { return Ok((self.unary()? == 0) as i64); }
        if self.eat("~") { return Ok(!self.unary()?); }
        if self.eat("(") { let v = self.comma()?; return if self.eat(")") { Ok(v) } else { Err(String::from("')' expected")) }; }
        let n = self.name();
        if !n.is_empty() {
            for (o, d) in [("++", 1), ("--", -1)] { if self.eat(o) { let v = self.value(&n)?; self.set(&n, v.wrapping_add(d))?; return Ok(v); } }
            return self.value(&n);
        }
        let s: String = self.c[self.i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '#').collect();
        if s.is_empty() { return Err(String::from("syntax error")); }
        self.i += s.len();
        let (digits, base) = if let Some(h) = s.strip_prefix("0x").or(s.strip_prefix("0X")) { (h, 16) }
            else if let Some((b, d)) = s.split_once('#') { (d, b.parse().ok().filter(|b| (2..=36).contains(b)).ok_or(String::from("bad base"))?) }
            else if s.len() > 1 && s.starts_with('0') { (&s[1..], 8) } else { (s.as_str(), 10) };
        i64::from_str_radix(digits, base).map_err(|_| format!("bad number {}", s))
    }
}
