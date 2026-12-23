//! awk: the POSIX language, plus gensub, strftime, systime, tolower on
//! characters, length of arrays, nextfile, delete of whole arrays, and
//! regular expressions as record separators.
use alloc::rc::Rc;
use core::cell::RefCell;
use tnu::collections::BTreeMap;
use tnu::io::Reader;
use tnu::posix::float;
use tnu::prelude::*;
use tnu::regex::Regex;
use tnu::{env, fs, process, sys};

type R<T> = Result<T, String>;

// -------------------------------------------------------------------- lexer

#[derive(Clone, Debug, PartialEq)]
enum T { Num(f64), Str(String), Re(String), Name(String), /// a name with ( right after it
    Call(String), Key(&'static str), Fn(&'static str), Op(&'static str), Nl, Eof }

const KEYS: [&str; 20] = ["BEGIN", "END", "function", "func", "if", "else", "while", "for", "do", "break", "continue", "next", "nextfile", "exit", "return", "delete", "in", "getline", "print", "printf"];
const FNS: [&str; 24] = ["length", "substr", "index", "split", "sub", "gsub", "match", "sprintf", "sin", "cos", "atan2", "exp", "log", "sqrt", "int", "rand", "srand", "tolower", "toupper", "system", "close", "fflush", "gensub", "systime"];
const OPS: [&str; 43] = ["**=", "**", "&&", "||", "==", "!=", "<=", ">=", "++", "--", "+=", "-=", "*=", "/=", "%=", "^=", ">>", "!~", "{", "}", "(", ")", "[", "]", ";", ",", "+", "-", "*", "/", "%", "^", "!", ">", "<", "|", "?", ":", "~", "$", "=", "|&", "\n"];

fn lex(src: &str) -> R<Vec<(T, u32)>> {
    let c: Vec<char> = src.chars().collect();
    let (mut v, mut i, mut line): (Vec<(T, u32)>, usize, u32) = (Vec::new(), 0, 1);
    while i < c.len() {
        let ch = c[i];
        if ch == ' ' || ch == '\t' || ch == '\r' { i += 1; continue; }
        if ch == '\\' && c.get(i + 1) == Some(&'\n') { i += 2; line += 1; continue; }
        if ch == '\\' && c.get(i + 1) == Some(&'\r') { i += 3; line += 1; continue; }
        if ch == '#' { while i < c.len() && c[i] != '\n' { i += 1; } continue; }
        if ch == '\n' { v.push((T::Nl, line)); i += 1; line += 1; continue; }
        if ch == '"' {
            i += 1;
            let mut s = String::new();
            loop {
                match c.get(i) { None | Some('\n') => return Err(format!("line {}: string without end", line)), Some('"') => { i += 1; break; } Some('\\') => { if c.get(i + 1) == Some(&'\n') { i += 2; line += 1; continue; } s.push('\\'); s.extend(c.get(i + 1)); i += 2; } Some(x) => { s.push(*x); i += 1; } }
            }
            v.push((T::Str(escapes(&s)), line));
            continue;
        }
        let regex_ok = !matches!(v.last(), Some((T::Num(_) | T::Str(_) | T::Name(_) | T::Fn(_) | T::Op(")" | "]" | "$" | "++" | "--"), _)));
        if ch == '/' && regex_ok {
            i += 1;
            let (mut s, mut class) = (String::new(), false);
            loop {
                match c.get(i) {
                    None | Some('\n') => return Err(format!("line {}: regular expression without end", line)),
                    Some('/') if !class => { i += 1; break; }
                    Some('\\') => { if c.get(i + 1) == Some(&'/') { s.push('/'); } else { s.push('\\'); s.extend(c.get(i + 1)); } i += 2; }
                    Some(x) => { if *x == '[' && !class { class = true; s.push('['); i += 1; if c.get(i) == Some(&'^') { s.push('^'); i += 1; } if c.get(i) == Some(&']') { s.push(']'); i += 1; } continue; } if *x == ']' { class = false; } s.push(*x); i += 1; }
                }
            }
            v.push((T::Re(s), line));
            continue;
        }
        if ch.is_ascii_digit() || (ch == '.' && c.get(i + 1).is_some_and(|d| d.is_ascii_digit())) {
            let (n, len) = number(&c[i..], true);
            v.push((T::Num(n), line));
            i += len;
            continue;
        }
        if ch.is_ascii_alphabetic() || ch == '_' {
            let s: String = c[i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_').collect();
            i += s.len();
            let t = if let Some(k) = KEYS.iter().find(|k| **k == s) { T::Key(if *k == "func" { "function" } else { k }) }
                else if let Some(f) = FNS.iter().chain(&["strftime"]).find(|f| **f == s) { T::Fn(f) }
                else if c.get(i) == Some(&'(') { T::Call(s) } else { T::Name(s) };
            v.push((t, line));
            continue;
        }
        let Some(o) = OPS.iter().find(|o| o.chars().enumerate().all(|(k, x)| c.get(i + k) == Some(&x))) else { return Err(format!("line {}: unexpected '{}'", line, ch)) };
        i += o.len();
        v.push((T::Op(match *o { "**" => "^", "**=" => "^=", o => o }), line));
    }
    v.push((T::Nl, line));
    v.push((T::Eof, line));
    Ok(v)
}

fn escapes(s: &str) -> String {
    let c: Vec<char> = s.chars().collect();
    let (mut o, mut i) = (String::new(), 0);
    while i < c.len() {
        if c[i] != '\\' || i + 1 >= c.len() { o.push(c[i]); i += 1; continue; }
        i += 1;
        match c[i] {
            'n' => o.push('\n'), 't' => o.push('\t'), 'r' => o.push('\r'), '\\' => o.push('\\'), '"' => o.push('"'), '/' => o.push('/'), 'a' => o.push('\x07'), 'b' => o.push('\x08'), 'f' => o.push('\x0c'), 'v' => o.push('\x0b'),
            '0'..='7' => { let mut n = 0; let mut k = 0; while k < 3 && i < c.len() && c[i].is_digit(8) { n = n * 8 + c[i].to_digit(8).unwrap(); i += 1; k += 1; } o.push(char::from(n as u8)); continue; }
            x => { o.push('\\'); o.push(x); }
        }
        i += 1;
    }
    o
}

/// The number text begins with (0 if none) and its length.
fn number(c: &[char], hex: bool) -> (f64, usize) {
    let mut i = 0;
    if matches!(c.first(), Some('+' | '-')) { i = 1; }
    if hex && c.get(i) == Some(&'0') && matches!(c.get(i + 1), Some('x' | 'X')) && c.get(i + 2).is_some_and(|c| c.is_ascii_hexdigit()) {
        let mut n = 0.0;
        i += 2;
        while let Some(d) = c.get(i).and_then(|c| c.to_digit(16)) { n = n * 16.0 + d as f64; i += 1; }
        return (n, i);
    }
    let from = i;
    while c.get(i).is_some_and(|c| c.is_ascii_digit()) { i += 1; }
    let mut digits = i - from;
    if c.get(i) == Some(&'.') { let d = i + 1; let mut k = d; while c.get(k).is_some_and(|c| c.is_ascii_digit()) { k += 1; } if k > d || digits > 0 { digits += k - d; i = k; } }
    if digits == 0 { return (0.0, 0); }
    if matches!(c.get(i), Some('e' | 'E')) { let mut k = i + 1; if matches!(c.get(k), Some('+' | '-')) { k += 1; } if c.get(k).is_some_and(|c| c.is_ascii_digit()) { while c.get(k).is_some_and(|c| c.is_ascii_digit()) { k += 1; } i = k; } }
    // whole numbers of a few digits: the usual case, without the general parser
    if i - from < 16 && c[from..i].iter().all(|c| c.is_ascii_digit()) { let n = c[from..i].iter().fold(0u64, |n, c| n * 10 + (*c as u64 - 48)) as f64; return (if c[0] == '-' { -n } else { n }, i); }
    let s: String = c[..i].iter().collect();
    (s.parse().unwrap_or(0.0), i)
}

// ------------------------------------------------------------------- parser

#[derive(Clone, Copy, Debug)]
enum Var { Global(usize), Local(usize) }
enum E {
    Num(f64), Str(Rc<str>), Re(Rc<Regex>), Var(Var), Field(Box<E>), Index(Var, Vec<E>),
    Bin(&'static str, Box<E>, Box<E>), Cat(Box<E>, Box<E>), And(Box<E>, Box<E>), Or(Box<E>, Box<E>), Not(Box<E>), Neg(Box<E>), Plus(Box<E>),
    Cond(Box<E>, Box<E>, Box<E>), Match(Box<E>, Box<E>, bool), In(Vec<E>, Var),
    Set(Box<E>, &'static str, Box<E>), Inc(Box<E>, f64, bool), Call(usize, Vec<E>), Fn(&'static str, Vec<E>), Group(Box<E>),
    /// getline [var], from: ' ' the input, '<' a file, '|' a command
    Getline(char, Option<Box<E>>, Option<Box<E>>),
}
enum S { Expr(E), Print(Vec<E>, Option<(&'static str, E)>, bool), If(E, Vec<S>, Vec<S>), While(E, Vec<S>), Do(Vec<S>, E), For(Vec<S>, Option<E>, Vec<S>, Vec<S>), ForIn(Var, Var, Vec<S>), Next, NextFile, Exit(Option<E>), Return(Option<E>), Break, Continue, Delete(Var, Vec<E>), Block(Vec<S>) }
enum Pat { Begin, End, All, One(E), Range(E, E) }
struct Func { name: String, params: usize, body: Rc<Vec<S>>, known: bool }

struct P { t: Vec<(T, u32)>, i: usize, globals: BTreeMap<String, usize>, funcs: Vec<Func>, locals: Vec<String>, no_in: bool, no_gt: bool, depth: u32 }

const SPECIAL: [&str; 17] = ["NR", "NF", "FNR", "FS", "OFS", "ORS", "RS", "FILENAME", "SUBSEP", "RSTART", "RLENGTH", "CONVFMT", "OFMT", "ENVIRON", "ARGC", "ARGV", "RT"];
const NR: usize = 0; const NF: usize = 1; const FNR: usize = 2; const FS: usize = 3; const OFS: usize = 4; const ORS: usize = 5; const RS: usize = 6; const FILENAME: usize = 7; const SUBSEP: usize = 8; const RSTART: usize = 9; const RLENGTH: usize = 10; const CONVFMT: usize = 11; const OFMT: usize = 12; const ENVIRON: usize = 13; const ARGC: usize = 14; const ARGV: usize = 15; const RT: usize = 16;

impl P {
    fn peek(&self) -> &T { &self.t[self.i.min(self.t.len() - 1)].0 }
    fn is(&self, o: &str) -> bool { matches!(self.peek(), T::Op(x) if *x == o) }
    fn key(&self, k: &str) -> bool { matches!(self.peek(), T::Key(x) if *x == k) }
    fn eat(&mut self, o: &str) -> bool { let r = self.is(o); if r { self.i += 1; } r }
    fn eat_key(&mut self, k: &str) -> bool { let r = self.key(k); if r { self.i += 1; } r }
    fn need(&mut self, o: &str) -> R<()> { if self.eat(o) { Ok(()) } else { Err(self.bad()) } }
    fn bad(&self) -> String { let (t, l) = &self.t[self.i.min(self.t.len() - 1)]; format!("line {}: syntax error near {}", l, match t { T::Nl => String::from("the end of the line"), T::Eof => String::from("the end"), T::Op(o) => format!("'{}'", o), T::Key(o) | T::Fn(o) => format!("'{}'", o), T::Name(n) | T::Call(n) => format!("'{}'", n), T::Num(n) => format!("{}", n), T::Str(s) => format!("\"{}\"", s), T::Re(s) => format!("/{}/", s) }) }
    fn nl(&mut self) { while matches!(self.peek(), T::Nl) { self.i += 1; } }
    fn ends(&mut self) { while matches!(self.peek(), T::Nl) || self.is(";") { self.i += 1; } }
    fn var(&mut self, n: &str) -> Var {
        if let Some(p) = self.locals.iter().position(|l| l == n) { return Var::Local(p); }
        let k = self.globals.len();
        Var::Global(*self.globals.entry(n.to_string()).or_insert(k))
    }
    fn func(&mut self, n: &str) -> usize { match self.funcs.iter().position(|f| f.name == n) { Some(p) => p, None => { self.funcs.push(Func { name: n.to_string(), params: 0, body: Rc::default(), known: false }); self.funcs.len() - 1 } } }

    fn program(&mut self) -> R<Vec<(Pat, Option<Vec<S>>)>> {
        let mut v = Vec::new();
        loop {
            self.ends();
            if matches!(self.peek(), T::Eof) { break; }
            if self.eat_key("function") {
                let n = match self.peek() { T::Name(n) | T::Call(n) => n.clone(), _ => return Err(self.bad()) };
                self.i += 1;
                self.need("(")?;
                while !self.eat(")") { match self.peek().clone() { T::Name(p) => self.locals.push(p), _ => return Err(self.bad()) } self.i += 1; self.nl(); if !self.is(")") { self.need(",")?; self.nl(); } }
                let f = self.func(&n);
                if self.funcs[f].known { return Err(format!("function {} is there twice", n)); }
                self.funcs[f].known = true;
                self.funcs[f].params = self.locals.len();
                self.nl();
                let b = self.block()?;
                self.funcs[f].body = Rc::new(b);
                self.locals.clear();
                continue;
            }
            let p = if self.eat_key("BEGIN") { Pat::Begin } else if self.eat_key("END") { Pat::End } else if self.is("{") { Pat::All } else { let a = self.expr()?; if self.eat(",") { self.nl(); Pat::Range(a, self.expr()?) } else { Pat::One(a) } };
            let b = if self.is("{") { Some(self.block()?) } else if matches!(p, Pat::Begin | Pat::End) { return Err(self.bad()) } else { None };
            v.push((p, b));
        }
        if let Some(f) = self.funcs.iter().find(|f| !f.known) { return Err(format!("no function {}", f.name)); }
        Ok(v)
    }
    fn block(&mut self) -> R<Vec<S>> {
        self.need("{")?;
        let mut v = Vec::new();
        loop { self.ends(); if self.eat("}") { return Ok(v); } if matches!(self.peek(), T::Eof) { return Err(self.bad()); } v.push(self.stmt()?); }
    }
    fn body(&mut self) -> R<Vec<S>> { self.nl(); if self.eat(";") { return Ok(Vec::new()); } Ok(vec![self.stmt()?]) }
    fn done(&mut self) -> R<()> { if matches!(self.peek(), T::Nl) || self.is(";") { self.i += 1; Ok(()) } else if self.is("}") || matches!(self.peek(), T::Eof) { Ok(()) } else { Err(self.bad()) } }

    fn stmt(&mut self) -> R<S> {
        self.depth += 1;
        if self.depth > 150 { return Err(String::from("program nested too deeply")); }
        let r = self.stmt_();
        self.depth -= 1;
        r
    }
    fn stmt_(&mut self) -> R<S> {
        if self.is("{") { return Ok(S::Block(self.block()?)); }
        if self.eat_key("if") {
            self.need("(")?;
            let c = self.expr()?;
            self.need(")")?;
            let a = self.body()?;
            let back = self.i;
            self.ends();
            if self.eat_key("else") { return Ok(S::If(c, a, self.body()?)); }
            self.i = back;
            return Ok(S::If(c, a, Vec::new()));
        }
        if self.eat_key("while") { self.need("(")?; let c = self.expr()?; self.need(")")?; return Ok(S::While(c, self.body()?)); }
        if self.eat_key("do") {
            let b = self.body()?;
            self.ends();
            if !self.eat_key("while") { return Err(self.bad()); }
            self.need("(")?;
            let c = self.expr()?;
            self.need(")")?;
            self.done()?;
            return Ok(S::Do(b, c));
        }
        if self.eat_key("for") {
            self.need("(")?;
            if let (T::Name(v), T::Key("in"), T::Name(a), T::Op(")")) = (self.peek().clone(), &self.t[self.i + 1].0, self.t[self.i + 2].0.clone(), &self.t[self.i + 3].0) {
                self.i += 4;
                let (v, a) = (self.var(&v), self.var(&a));
                return Ok(S::ForIn(v, a, self.body()?));
            }
            let a = if self.is(";") { Vec::new() } else { vec![self.simple()?] };
            self.need(";")?; self.nl();
            let c = if self.is(";") { None } else { Some(self.expr()?) };
            self.need(";")?; self.nl();
            let s = if self.is(")") { Vec::new() } else { vec![self.simple()?] };
            self.need(")")?;
            return Ok(S::For(a, c, s, self.body()?));
        }
        let s = self.simple()?;
        self.done()?;
        Ok(s)
    }
    fn simple(&mut self) -> R<S> {
        let end = |p: &P| matches!(p.peek(), T::Nl | T::Eof) || p.is(";") || p.is("}");
        if let T::Key(k) = self.peek().clone() {
            match k {
                "next" => { self.i += 1; return Ok(S::Next); } "nextfile" => { self.i += 1; return Ok(S::NextFile); }
                "break" => { self.i += 1; return Ok(S::Break); } "continue" => { self.i += 1; return Ok(S::Continue); }
                "exit" | "return" => { self.i += 1; let e = if end(self) { None } else { Some(self.expr()?) }; return Ok(if k == "exit" { S::Exit(e) } else { S::Return(e) }); }
                "delete" => { self.i += 1; let T::Name(n) = self.peek().clone() else { return Err(self.bad()) }; self.i += 1; let a = self.var(&n); let mut k = Vec::new(); if self.eat("[") { k = self.args("]")?; } return Ok(S::Delete(a, k)); }
                "print" | "printf" => {
                    self.i += 1;
                    let mut a = Vec::new();
                    let old = core::mem::replace(&mut self.no_gt, true);
                    if !end(self) && !self.is(">") && !self.is("|") && !self.is(">>") {
                        // print (a, b) > "x": a list, unless something follows the )
                        let back = self.i;
                        let mut list = None;
                        if self.eat("(") { self.no_gt = false; if let Ok(v) = self.args(")") { if end(self) || self.is(">") || self.is("|") || self.is(">>") { list = Some(v); } } self.no_gt = true; }
                        match list { Some(v) => a = v, None => { self.i = back; loop { a.push(self.expr()?); if !self.eat(",") { break; } self.nl(); } } }
                    }
                    let to = match self.peek() { T::Op(o @ (">" | ">>" | "|" | "|&")) => { let o = *o; self.i += 1; Some((if o == "|&" { "|" } else { o }, self.cat(false)?)) } _ => None };
                    self.no_gt = old;
                    if k == "printf" && a.is_empty() { return Err(self.bad()); }
                    return Ok(S::Print(a, to, k == "printf"));
                }
                _ => {}
            }
        }
        Ok(S::Expr(self.expr()?))
    }
    fn args(&mut self, close: &str) -> R<Vec<E>> {
        let (a, b) = (core::mem::take(&mut self.no_in), core::mem::take(&mut self.no_gt));
        let mut v = Vec::new();
        self.nl();
        while !self.eat(close) { v.push(self.expr()?); self.nl(); if !self.is(close) { self.need(",")?; self.nl(); } }
        self.no_in = a;
        self.no_gt = b;
        Ok(v)
    }

    fn expr(&mut self) -> R<E> {
        self.depth += 1;
        if self.depth > 150 { return Err(String::from("expression nested too deeply")); }
        let r = self.ternary();
        self.depth -= 1;
        r
    }
    fn ternary(&mut self) -> R<E> {
        let c = self.or()?;
        if matches!(c, E::Var(_) | E::Field(_) | E::Index(..)) {
            if let T::Op(o @ ("=" | "+=" | "-=" | "*=" | "/=" | "%=" | "^=")) = self.peek().clone() { self.i += 1; self.nl(); return Ok(E::Set(Box::new(c), &o[..o.len() - 1], Box::new(self.expr()?))); }
        }
        if !self.eat("?") { return Ok(c); }
        self.nl();
        let a = self.expr()?;
        self.nl();
        self.need(":")?;
        self.nl();
        Ok(E::Cond(Box::new(c), Box::new(a), Box::new(self.expr()?)))
    }
    fn or(&mut self) -> R<E> { let mut a = self.and()?; while self.eat("||") { self.nl(); a = E::Or(Box::new(a), Box::new(self.and()?)); } Ok(a) }
    fn and(&mut self) -> R<E> { let mut a = self.isin()?; while self.eat("&&") { self.nl(); a = E::And(Box::new(a), Box::new(self.isin()?)); } Ok(a) }
    fn isin(&mut self) -> R<E> {
        let mut a = self.matching()?;
        while !self.no_in && self.key("in") { self.i += 1; let T::Name(n) = self.peek().clone() else { return Err(self.bad()) }; self.i += 1; a = E::In(vec![a], self.var(&n)); }
        Ok(a)
    }
    fn matching(&mut self) -> R<E> {
        let mut a = self.compare()?;
        loop { let not = if self.eat("~") { false } else if self.eat("!~") { true } else { return Ok(a) }; a = E::Match(Box::new(a), Box::new(self.compare()?), not); }
    }
    fn compare(&mut self) -> R<E> {
        let a = self.cat(false)?;
        if let T::Op(o @ ("<" | "<=" | "==" | "!=" | ">" | ">=")) = self.peek().clone() { if o == ">" && self.no_gt { return Ok(a); } self.i += 1; return Ok(E::Bin(o, Box::new(a), Box::new(self.cat(false)?))); }
        Ok(a)
    }
    /// `one`: the target of a redirection, where a string is not joined on.
    fn cat(&mut self, one: bool) -> R<E> {
        let mut a = self.sum()?;
        loop {
            if self.is("|") && matches!(self.t[self.i + 1].0, T::Key("getline")) { self.i += 2; let v = self.lvalue()?; a = E::Getline('|', v, Some(Box::new(a))); continue; }
            if one { return Ok(a); }
            match self.peek() {
                T::Num(_) | T::Str(_) | T::Name(_) | T::Call(_) | T::Fn(_) | T::Op("$" | "!" | "(" | "-" | "+" | "++" | "--") => {}
                _ => return Ok(a),
            }
            let b = self.sum()?;
            a = E::Cat(Box::new(a), Box::new(b));
        }
    }
    fn sum(&mut self) -> R<E> { let mut a = self.product()?; while let T::Op(o @ ("+" | "-")) = self.peek().clone() { self.i += 1; a = E::Bin(o, Box::new(a), Box::new(self.product()?)); } Ok(a) }
    fn product(&mut self) -> R<E> { let mut a = self.unary()?; while let T::Op(o @ ("*" | "/" | "%")) = self.peek().clone() { self.i += 1; a = E::Bin(o, Box::new(a), Box::new(self.unary()?)); } Ok(a) }
    fn unary(&mut self) -> R<E> {
        self.depth += 1;
        if self.depth > 150 { return Err(String::from("expression nested too deeply")); }
        let r = if self.eat("!") { E::Not(Box::new(self.unary()?)) } else if self.eat("-") { E::Neg(Box::new(self.unary()?)) } else if self.eat("+") { E::Plus(Box::new(self.unary()?)) } else {
            let a = self.postfix()?;
            if self.eat("^") { E::Bin("^", Box::new(a), Box::new(self.unary()?)) } else { a }
        };
        self.depth -= 1;
        Ok(r)
    }
    fn postfix(&mut self) -> R<E> {
        let a = self.primary()?;
        if matches!(a, E::Var(_) | E::Field(_) | E::Index(..)) { if self.eat("++") { return Ok(E::Inc(Box::new(a), 1.0, false)); } if self.eat("--") { return Ok(E::Inc(Box::new(a), -1.0, false)); } }
        Ok(a)
    }
    fn lvalue(&mut self) -> R<Option<Box<E>>> { Ok(match self.peek() { T::Name(_) | T::Op("$") => Some(Box::new(self.primary()?)), _ => None }) }
    fn primary(&mut self) -> R<E> {
        let t = self.peek().clone();
        self.i += 1;
        Ok(match t {
            T::Num(n) => E::Num(n), T::Str(s) => E::Str(s.into()), T::Re(s) => E::Re(Rc::new(Regex::new(&s, true, false).map_err(|e| format!("/{}/: {}", s, e))?)),
            T::Op("$") => { if self.eat("++") { return Ok(E::Field(Box::new(E::Inc(Box::new(self.primary()?), 1.0, true)))); } if self.eat("--") { return Ok(E::Field(Box::new(E::Inc(Box::new(self.primary()?), -1.0, true)))); } if self.eat("-") { return Ok(E::Field(Box::new(E::Neg(Box::new(self.primary()?))))); } E::Field(Box::new(self.primary()?)) }
            T::Op(o @ ("++" | "--")) => { let l = self.primary()?; if !matches!(l, E::Var(_) | E::Field(_) | E::Index(..)) { return Err(self.bad()); } E::Inc(Box::new(l), if o == "++" { 1.0 } else { -1.0 }, true) }
            T::Op("(") => {
                let mut v = self.args(")")?;
                if self.key("in") && v.len() > 1 { self.i += 1; let T::Name(n) = self.peek().clone() else { return Err(self.bad()) }; self.i += 1; return Ok(E::In(v, self.var(&n))); }
                if v.len() != 1 { return Err(self.bad()); }
                E::Group(Box::new(v.pop().unwrap()))
            }
            T::Name(n) => { let v = self.var(&n); if self.eat("[") { E::Index(v, self.args("]")?) } else { E::Var(v) } }
            T::Call(n) => { self.need("(")?; let a = self.args(")")?; E::Call(self.func(&n), a) }
            T::Fn(f) => { let a = if self.eat("(") { self.args(")")? } else if f == "length" { Vec::new() } else { return Err(self.bad()) }; E::Fn(f, a) }
            T::Key("getline") => { let v = self.lvalue()?; if self.eat("<") { E::Getline('<', v, Some(Box::new(self.postfix()?))) } else { E::Getline(' ', v, None) } }
            _ => { self.i -= 1; return Err(self.bad()); }
        })
    }
}

// ------------------------------------------------------------------ running

type Array = Rc<RefCell<BTreeMap<Rc<str>, V>>>;
/// `In`: text from outside, a number too if it looks like one.
#[derive(Clone)]
enum V { None, Num(f64), Str(Rc<str>), In(Rc<str>, Option<f64>), Arr(Array) }

enum Flow { Go, Break, Continue, Next, NextFile, Exit, Return(V) }

struct Input { r: Reader, fd: i32, pid: i32, buf: Vec<char>, eof: bool }
struct Out { fd: i32, pid: i32, buf: Vec<u8> }

struct Awk {
    funcs: Vec<Func>, g: Vec<V>, stack: Vec<V>, base: usize,
    rec: Rc<str>, fields: Vec<V>, split: bool, joined: bool,
    res: BTreeMap<String, Rc<Regex>>,
    ins: BTreeMap<String, Input>, outs: BTreeMap<String, Out>,
    main: Option<Input>, arg: usize, used: bool, code: i32, seed: u64, old_seed: f64, calls: u32,
}

fn looks_numeric(s: &str) -> Option<f64> { let c: Vec<char> = s.trim_matches(|c: char| c.is_ascii_whitespace()).chars().take(400).collect(); if c.is_empty() || !(c[0].is_ascii_digit() || "+-.".contains(c[0])) { return None; } let (n, l) = number(&c, false); if l == c.len() { Some(n) } else { None } }
fn input(s: &str) -> V { V::In(s.into(), looks_numeric(s)) }

impl Awk {
    fn num(&self, v: &V) -> f64 { match v { V::Num(n) => *n, V::In(_, Some(n)) => *n, V::Str(s) | V::In(s, _) => { let c: Vec<char> = s.trim_start_matches(|c: char| c.is_ascii_whitespace()).chars().take(400).collect(); number(&c, false).0 } _ => 0.0 } }
    fn fmt(&self, n: f64, f: usize) -> Rc<str> {
        if n == (n as i64) as f64 && n.abs() < 1e18 { return format!("{}", n as i64).into(); }
        let f = match &self.g[f] { V::Str(s) | V::In(s, _) => s.clone(), _ => "%.6g".into() };
        if &*f == "%.6g" { return if n < 0.0 { format!("-{}", float(-n, 'g', 6, false)) } else { float(n, 'g', 6, false) }.into(); }
        self.sprintf(&f, &[V::Num(n)]).into()
    }
    fn str(&self, v: &V) -> Rc<str> { match v { V::Num(n) => self.fmt(*n, CONVFMT), V::Str(s) | V::In(s, _) => s.clone(), _ => "".into() } }
    fn truth(&self, v: &V) -> bool { match v { V::Num(n) | V::In(_, Some(n)) => *n != 0.0, V::Str(s) | V::In(s, None) => !s.is_empty(), _ => false } }
    fn gs(&self, k: usize) -> Rc<str> { self.str(&self.g[k]) }

    fn re(&mut self, e: &E) -> R<Rc<Regex>> { if let E::Re(r) = e { return Ok(r.clone()); } let v = self.eval(e)?; let s = self.str(&v); self.dynamic(&s) }
    fn dynamic(&mut self, s: &str) -> R<Rc<Regex>> {
        if let Some(r) = self.res.get(s) { return Ok(r.clone()); }
        let r = Rc::new(Regex::new(s, true, false).map_err(|e| format!("/{}/: {}", s, e))?);
        if self.res.len() > 200 { self.res.clear(); }
        self.res.insert(s.to_string(), r.clone());
        Ok(r)
    }

    // -------- fields

    fn set_record(&mut self, s: Rc<str>) { self.rec = s; self.split = false; self.joined = true; }
    fn cut(&mut self) -> R<()> {
        if self.split { return Ok(()); }
        self.split = true;
        let fs = self.gs(FS);
        let s = self.rec.clone();
        let mut f = Vec::new();
        let para = self.gs(RS).is_empty();
        self.divide(&s, &fs, para, |v| f.push(input(v)))?;
        self.g[NF] = V::Num(f.len() as f64);
        self.fields = f;
        Ok(())
    }
    fn divide(&mut self, s: &str, fs: &str, para: bool, mut put: impl FnMut(&str)) -> R<()> {
        if s.is_empty() { return Ok(()); }
        if fs == " " { for w in s.split(|c: char| matches!(c, ' ' | '\t' | '\n')).filter(|w| !w.is_empty()) { put(w); } return Ok(()); }
        if fs.is_empty() { let mut b = [0; 4]; for c in s.chars() { put(c.encode_utf8(&mut b)); } return Ok(()); }
        let mut one = fs.chars();
        if let (Some(c), None) = (one.next(), one.next()) { if c != '\\' { for w in s.split(|x| x == c || (para && x == '\n')) { put(w); } return Ok(()); } }
        let r = self.dynamic(&if para { format!("({})|\n", fs) } else { fs.to_string() })?;
        let c: Vec<char> = s.chars().collect();
        let (mut pos, mut from) = (0, 0);
        while let Some((a, b)) = r.find_from(&c, from) { if a == b { from = b + 1; if from > c.len() { break; } continue; } put(&c[pos..a].iter().collect::<String>()); pos = b; from = b; }
        put(&c[pos..].iter().collect::<String>());
        Ok(())
    }
    fn join(&mut self) { if self.joined { return; } self.joined = true; let sep = self.gs(OFS); let v: Vec<Rc<str>> = self.fields.iter().map(|f| self.str(f)).collect(); let mut s = String::new(); for (i, f) in v.iter().enumerate() { if i > 0 { s.push_str(&sep); } s.push_str(f); } self.rec = s.into(); }
    fn field(&mut self, n: f64) -> R<V> {
        if n < 0.0 { return Err(format!("field ${}", n)); }
        if n < 1.0 { self.join(); return Ok(input(&self.rec)); }
        self.cut()?;
        Ok(self.fields.get(n as usize - 1).cloned().unwrap_or(V::None))
    }
    fn set_field(&mut self, n: f64, v: V) -> R<()> {
        if !(0.0..1e7).contains(&n) { return Err(format!("field ${}", n)); }
        let s = self.str(&v);
        if n < 1.0 { self.set_record(s); return Ok(()); }
        self.cut()?;
        let n = n as usize;
        while self.fields.len() < n { self.fields.push(V::None); }
        self.fields[n - 1] = match v { V::Num(_) => V::In(s.clone(), looks_numeric(&s)), v => v };
        self.g[NF] = V::Num(self.fields.len() as f64);
        self.joined = false;
        Ok(())
    }

    // -------- variables

    fn slot(&mut self, v: Var) -> &mut V { match v { Var::Global(k) => &mut self.g[k], Var::Local(k) => { let b = self.base; &mut self.stack[b + k] } } }
    fn array(&mut self, v: Var) -> R<Array> {
        let s = self.slot(v);
        match s { V::Arr(a) => Ok(a.clone()), V::None => { let a: Array = Default::default(); *s = V::Arr(a.clone()); Ok(a) } _ => Err(String::from("a plain variable is used as an array")) }
    }
    fn key(&mut self, k: &[E]) -> R<Rc<str>> {
        if let [e] = k { let v = self.eval(e)?; return Ok(self.str(&v)); }
        let sep = self.gs(SUBSEP);
        let mut s = String::new();
        for (i, e) in k.iter().enumerate() { if i > 0 { s.push_str(&sep); } let v = self.eval(e)?; s.push_str(&self.str(&v)); }
        Ok(s.into())
    }
    fn store(&mut self, l: &E, v: V) -> R<()> {
        match l {
            E::Var(x) => { if let Var::Global(NF) = x { self.cut()?; let n = self.num(&v).max(0.0) as usize; self.fields.resize(n.min(10_000_000), V::None); self.joined = false; self.g[NF] = V::Num(n as f64); return Ok(()); } if let V::Arr(_) = self.slot(*x) { return Err(String::from("an array is used as a plain variable")); } *self.slot(*x) = v; Ok(()) }
            E::Field(n) => { let n = self.eval(n)?; let n = self.num(&n); self.set_field(n, v) }
            E::Index(a, k) => { let k = self.key(k)?; self.array(*a)?.borrow_mut().insert(k, v); Ok(()) }
            E::Group(e) => self.store(e, v),
            _ => Err(String::from("this cannot be assigned to")),
        }
    }

    // -------- expressions

    fn eval(&mut self, e: &E) -> R<V> {
        Ok(match e {
            E::Num(n) => V::Num(*n), E::Str(s) => V::Str(s.clone()),
            E::Re(r) => { self.join(); let t: Vec<char> = self.rec.chars().collect(); V::Num(r.matches(&t) as u8 as f64) }
            E::Group(e) => self.eval(e)?,
            E::Var(v) => { if let Var::Global(NF) = v { self.cut()?; } match self.slot(*v).clone() { V::Arr(_) => return Err(String::from("an array is used as a plain variable")), v => v } }
            E::Field(n) => { let n = self.eval(n)?; let n = self.num(&n); self.field(n)? }
            E::Index(a, k) => { let k = self.key(k)?; let a = self.array(*a)?; let mut a = a.borrow_mut(); a.entry(k).or_insert(V::None).clone() }
            E::And(a, b) => { let x = self.eval(a)?; V::Num((self.truth(&x) && { let y = self.eval(b)?; self.truth(&y) }) as u8 as f64) }
            E::Or(a, b) => { let x = self.eval(a)?; V::Num((self.truth(&x) || { let y = self.eval(b)?; self.truth(&y) }) as u8 as f64) }
            E::Not(a) => { let x = self.eval(a)?; V::Num(!self.truth(&x) as u8 as f64) }
            E::Neg(a) => { let x = self.eval(a)?; V::Num(-self.num(&x)) } E::Plus(a) => { let x = self.eval(a)?; V::Num(self.num(&x)) }
            E::Cat(a, b) => { let x = self.eval(a)?; let x = self.str(&x); let y = self.eval(b)?; let y = self.str(&y); let mut s = String::with_capacity(x.len() + y.len()); s.push_str(&x); s.push_str(&y); V::Str(s.into()) }
            E::Cond(c, a, b) => { let c = self.eval(c)?; let t = self.truth(&c); self.eval(if t { a } else { b })? }
            E::Match(a, r, not) => { let x = self.eval(a)?; let r = self.re(r)?; let t: Vec<char> = self.str(&x).chars().collect(); V::Num((r.matches(&t) != *not) as u8 as f64) }
            E::In(k, a) => { let k = self.key(k)?; let a = self.array(*a)?; let r = a.borrow().contains_key(&k); V::Num(r as u8 as f64) }
            E::Bin(o, a, b) => {
                let (x, y) = (self.eval(a)?, self.eval(b)?);
                if matches!(*o, "+" | "-" | "*" | "/" | "%" | "^") { return Ok(V::Num(self.math(o, self.num(&x), self.num(&y))?)); }
                let n = |v: &V| match v { V::Num(n) | V::In(_, Some(n)) => Some(*n), V::None => Some(0.0), _ => None };
                let c = match (n(&x), n(&y)) { (Some(p), Some(q)) => p.partial_cmp(&q), _ => Some(self.str(&x).cmp(&self.str(&y))) };
                use core::cmp::Ordering::*;
                V::Num(match *o { "==" => c == Some(Equal), "!=" => c != Some(Equal), "<" => c == Some(Less), ">" => c == Some(Greater), "<=" => matches!(c, Some(Less | Equal)), _ => matches!(c, Some(Greater | Equal)) } as u8 as f64)
            }
            E::Set(l, o, r) => { let mut v = self.eval(r)?; if !o.is_empty() { let old = self.eval(l)?; v = V::Num(self.math(o, self.num(&old), self.num(&v))?); } self.store(l, v.clone())?; v }
            E::Inc(l, d, pre) => { let old = self.eval(l)?; let n = self.num(&old); self.store(l, V::Num(n + d))?; V::Num(if *pre { n + d } else { n }) }
            E::Call(f, a) => self.call(*f, a)?,
            E::Fn(f, a) => self.builtin(f, a)?,
            E::Getline(k, v, from) => {
                let from = match from { Some(e) => { let x = self.eval(e)?; self.str(&x).to_string() } None => String::new() };
                let got = if *k == ' ' { self.next_record()? } else {
                    if *k == '|' { self.flush(); }
                    if !self.ins.contains_key(&from) {
                        let i = if *k == '|' { let (r, pid) = shell(&from, false)?; Input { r: Reader::new(r), fd: r, pid, buf: Vec::new(), eof: false } } else { let fd = if from == "-" || from == "/dev/stdin" { 0 } else { sys::open(&from, sys::O_RDONLY, 0) }; if fd < 0 { return Ok(V::Num(-1.0)); } Input { r: Reader::new(fd as i32), fd: fd as i32, pid: 0, buf: Vec::new(), eof: false } };
                        self.ins.insert(from.clone(), i);
                    }
                    let mut i = self.ins.remove(&from).unwrap();
                    let r = self.record(&mut i);
                    self.ins.insert(from, i);
                    r?
                };
                let Some(s) = got else { return Ok(V::Num(0.0)) };
                if *k != '<' { for v in [NR, FNR] { if *k == '|' && v == FNR { continue; } self.g[v] = V::Num(self.num(&self.g[v]) + 1.0); } }
                match v { Some(l) => self.store(l, input(&s))?, None => self.set_record(s.into()) }
                V::Num(1.0)
            }
        })
    }
    fn math(&self, o: &str, a: f64, b: f64) -> R<f64> {
        Ok(match o { "+" => a + b, "-" => a - b, "*" => a * b, "/" => { if b == 0.0 { return Err(String::from("division by zero")); } a / b } "%" => { if b == 0.0 { return Err(String::from("division by zero")); } libm::fmod(a, b) } _ => libm::pow(a, b) })
    }

    fn call(&mut self, f: usize, a: &[E]) -> R<V> {
        if a.len() > self.funcs[f].params { return Err(format!("{}: too many arguments", self.funcs[f].name)); }
        if self.calls >= 1000 { return Err(format!("{}: too many calls inside each other", self.funcs[f].name)); }
        let mut v = Vec::new();
        for e in a {
            // a bare name may be an array, or become one in the function
            if let E::Var(x) = e { if !matches!(x, Var::Global(NF)) { let s = self.slot(*x).clone(); v.push(s); continue; } }
            v.push(self.eval(e)?);
        }
        let n = v.len();
        let old = self.base;
        let base = self.stack.len();
        self.stack.extend(v);
        self.stack.resize(base + self.funcs[f].params, V::None);
        self.base = base;
        self.calls += 1;
        let body = self.funcs[f].body.clone();
        let r = self.run(&body);
        self.calls -= 1;
        self.base = old;
        for (k, e) in a.iter().enumerate().take(n) { if let (E::Var(x), V::Arr(a)) = (e, self.stack[base + k].clone()) { let s = self.slot(*x); if let V::None = s { *s = V::Arr(a); } } }
        self.stack.truncate(base);
        match r? { Flow::Return(v) => Ok(v), Flow::Exit => Err(String::new()), _ => Ok(V::None) }
    }

    fn builtin(&mut self, f: &str, a: &[E]) -> R<V> {
        let few = |n: usize| if a.len() < n { Err(format!("{}: too few arguments", f)) } else { Ok(()) };
        macro_rules! n { ($i:expr) => {{ let v = self.eval(&a[$i])?; self.num(&v) }} }
        macro_rules! s { ($i:expr) => {{ let v = self.eval(&a[$i])?; self.str(&v) }} }
        Ok(match f {
            "length" => {
                if a.is_empty() { self.join(); return Ok(V::Num(self.rec.chars().count() as f64)); }
                if let E::Var(v) = &a[0] { if let V::Arr(x) = self.slot(*v).clone() { return Ok(V::Num(x.borrow().len() as f64)); } }
                V::Num(s!(0).chars().count() as f64)
            }
            "substr" => {
                few(2)?;
                let s = s!(0);
                let from = libm::rint(n!(1));
                let to = if a.len() > 2 { from + libm::rint(n!(2)) } else { f64::INFINITY };
                let from = from.max(1.0);
                if !(to > from) { return Ok(V::Str("".into())); }
                V::Str(s.chars().skip(from as usize - 1).take((to - from).min(1e15) as usize).collect::<String>().into())
            }
            "index" => { few(2)?; let (s, t) = (s!(0), s!(1)); V::Num(s.find(&*t).map_or(0, |b| s[..b].chars().count() + 1) as f64) }
            "split" => {
                few(2)?;
                let s = s!(0);
                let E::Var(v) = &a[1] else { return Err(String::from("split: array expected")) };
                let arr = self.array(*v)?;
                let mut out = Vec::new();
                match a.get(2) {
                    Some(E::Re(r)) => { let c: Vec<char> = s.chars().collect(); let (mut pos, mut from) = (0, 0); if !c.is_empty() { while let Some((x, y)) = r.find_from(&c, from) { if x == y { from = y + 1; if from > c.len() { break; } continue; } out.push(input(&c[pos..x].iter().collect::<String>())); pos = y; from = y; } out.push(input(&c[pos..].iter().collect::<String>())); } }
                    x => { let fs = match x { Some(e) => { let v = self.eval(e)?; self.str(&v) } None => self.gs(FS) }; self.divide(&s, &fs, false, |v| out.push(input(v)))?; }
                }
                let n = out.len();
                let mut m = arr.borrow_mut();
                m.clear();
                for (i, v) in out.into_iter().enumerate() { m.insert(format!("{}", i + 1).into(), v); }
                V::Num(n as f64)
            }
            "sub" | "gsub" | "gensub" => {
                few(2)?;
                let r = self.re(&a[0])?;
                let with: Vec<char> = s!(1).chars().collect();
                let field0 = E::Field(Box::new(E::Num(0.0)));
                let gen = f == "gensub";
                let (mut all, mut nth) = (f == "gsub", 1);
                if gen { few(3)?; let h = s!(2); if h.starts_with(|c| c == 'g' || c == 'G') { all = true; } else { nth = looks_numeric(&h).unwrap_or(1.0).max(1.0) as usize; } }
                let target = a.get(if gen { 3 } else { 2 }).unwrap_or(&field0);
                let t = self.eval(target)?;
                let t: Vec<char> = self.str(&t).chars().collect();
                let (mut o, mut pos, mut from, mut n, mut seen, mut ended) = (String::new(), 0, 0, 0, 0, usize::MAX);
                while let Some(m) = r.captures(&t, from) {
                    let (x, y) = m[0].unwrap();
                    if x == y && x == ended { from = y + 1; ended = usize::MAX; if from > t.len() { break; } continue; }
                    seen += 1;
                    if seen >= nth || all {
                        o.extend(&t[pos..x]);
                        let mut i = 0;
                        while i < with.len() {
                            match with[i] {
                                '\\' if i + 1 < with.len() && (with[i + 1] == '&' || with[i + 1] == '\\') => { o.push(with[i + 1]); i += 1; }
                                '\\' if gen && i + 1 < with.len() && with[i + 1].is_ascii_digit() => { if let Some(Some((p, q))) = m.get(with[i + 1] as usize - 48) { o.extend(&t[*p..*q]); } i += 1; }
                                '&' => o.extend(&t[x..y]),
                                c => o.push(c),
                            }
                            i += 1;
                        }
                        pos = y;
                        n += 1;
                        if !all { break; }
                    }
                    ended = y;
                    from = if y > x { y } else { y + 1 };
                    if from > t.len() { break; }
                }
                o.extend(&t[pos.min(t.len())..]);
                if gen { return Ok(V::Str(o.into())); }
                if n > 0 { self.store(target, V::Str(o.into()))?; }
                V::Num(n as f64)
            }
            "match" => {
                few(2)?;
                let t: Vec<char> = s!(0).chars().collect();
                let r = self.re(&a[1])?;
                let m = r.captures(&t, 0);
                let (st, len) = m.as_ref().and_then(|m| m[0]).map_or((0.0, -1.0), |(x, y)| (x as f64 + 1.0, (y - x) as f64));
                self.g[RSTART] = V::Num(st);
                self.g[RLENGTH] = V::Num(len);
                if let Some(E::Var(v)) = a.get(2) { let arr = self.array(*v)?; let mut arr = arr.borrow_mut(); arr.clear(); for (i, c) in m.unwrap_or_default().iter().enumerate() { if let Some((x, y)) = c { arr.insert(format!("{}", i).into(), input(&t[*x..*y].iter().collect::<String>())); } } }
                V::Num(st)
            }
            "sprintf" => { few(1)?; let mut v = Vec::new(); for e in a { v.push(self.eval(e)?); } let f = self.str(&v[0]); V::Str(self.sprintf(&f, &v[1..]).into()) }
            "sin" => { few(1)?; V::Num(libm::sin(n!(0))) } "cos" => { few(1)?; V::Num(libm::cos(n!(0))) } "atan2" => { few(2)?; V::Num(libm::atan2(n!(0), n!(1))) }
            "exp" => { few(1)?; V::Num(libm::exp(n!(0))) } "log" => { few(1)?; V::Num(libm::log(n!(0))) } "sqrt" => { few(1)?; V::Num(libm::sqrt(n!(0))) } "int" => { few(1)?; V::Num(libm::trunc(n!(0))) }
            "rand" => { self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407); let x = self.seed ^ (self.seed >> 33); V::Num((x >> 11) as f64 / (1u64 << 53) as f64) }
            "srand" => { let old = self.old_seed; self.old_seed = if a.is_empty() { tnu::time::now() as f64 } else { n!(0) }; self.seed = (self.old_seed as i64 as u64).wrapping_mul(0x9E3779B97F4A7C15) ^ 0x5DEECE66D; V::Num(old) }
            "tolower" => { few(1)?; V::Str(s!(0).to_lowercase().into()) } "toupper" => { few(1)?; V::Str(s!(0).to_uppercase().into()) }
            "systime" => V::Num(tnu::time::now() as f64),
            "strftime" => { let f = if a.is_empty() { "%a %b %e %H:%M:%S %Z %Y".into() } else { s!(0) }; let t = if a.len() > 1 { n!(1) as u64 } else { tnu::time::now() }; let r = process::output(&["date", "-d", &format!("@{}", t), &format!("+{}", f)]); V::Str(r.1.trim_end_matches('\n').into()) }
            "system" => { few(1)?; let c = s!(0); self.flush(); V::Num(process::run(&["/bin/sh", "-c", &c]) as f64) }
            "fflush" => { self.flush(); V::Num(0.0) }
            "close" => {
                few(1)?;
                let n = s!(0).to_string();
                let mut r = -1.0;
                if let Some(o) = self.outs.remove(&n) { r = finish_out(o) as f64; }
                if let Some(i) = self.ins.remove(&n) { if i.fd > 0 { sys::close(i.fd); } r = if i.pid > 0 { process::wait(i.pid) as f64 } else { 0.0 }; }
                V::Num(r)
            }
            _ => return Err(format!("{}: not supported", f)),
        })
    }

    fn sprintf(&self, f: &str, a: &[V]) -> String {
        let c: Vec<char> = f.chars().collect();
        let (mut o, mut i, mut k) = (String::new(), 0, 0);
        while i < c.len() {
            if c[i] != '%' { o.push(c[i]); i += 1; continue; }
            let from = i;
            i += 1;
            if c.get(i) == Some(&'%') { o.push('%'); i += 1; continue; }
            let mut spec = String::from("%");
            while i < c.len() && ("-+ #0.123456789*".contains(c[i])) { if c[i] == '*' { spec.push_str(&format!("{}", self.num(a.get(k).unwrap_or(&V::None)) as i64)); k += 1; } else { spec.push(c[i]); } i += 1; }
            while i < c.len() && "hlLqjzt".contains(c[i]) { i += 1; }
            let Some(conv) = c.get(i) else { o.extend(&c[from..]); break };
            i += 1;
            let v = a.get(k).unwrap_or(&V::None);
            k += 1;
            let arg = match conv {
                'd' | 'i' | 'o' | 'x' | 'X' | 'u' => { let n = self.num(v); if n.is_nan() || n.is_infinite() { spec.push('s'); o.push_str(&tnu::posix::printf(&spec, &[String::from(if n.is_nan() { "nan" } else if n > 0.0 { "inf" } else { "-inf" })]).0); continue; } format!("{}", libm::trunc(n) as i128 as i64) }
                'e' | 'E' | 'f' | 'F' | 'g' | 'G' => format!("{}", self.num(v)),
                'c' => match v { V::Num(n) | V::In(_, Some(n)) if !matches!(v, V::In(..)) => char::from_u32(*n as u32).unwrap_or('\0').to_string(), v => self.str(v).chars().take(1).collect() },
                's' => self.str(v).to_string(),
                _ => { o.extend(&c[from..i]); k -= 1; continue; }
            };
            spec.push(if *conv == 'i' { 'd' } else { *conv });
            o.push_str(&tnu::posix::printf(&spec, &[arg]).0);
        }
        o
    }

    // -------- input and output

    /// A record from `i`, as RS says.
    fn record(&mut self, i: &mut Input) -> R<Option<String>> {
        let rs = self.gs(RS);
        if &*rs == "\n" && i.buf.is_empty() { return Ok(i.r.read_line()); }
        // anything else: the rest of the file is held in memory
        if !i.eof { i.eof = true; let t = i.r.read_all(); i.buf.extend(String::from_utf8_lossy(&t).chars()); i.buf.reverse(); }
        let b = &mut i.buf; // reversed: the next character is the last
        if rs.is_empty() { while b.last() == Some(&'\n') { b.pop(); } }
        if b.is_empty() { return Ok(None); }
        let mut s = String::new();
        if rs.is_empty() {
            while let Some(c) = b.pop() { if c == '\n' && b.last() == Some(&'\n') { while b.last() == Some(&'\n') { b.pop(); } return Ok(Some(s)); } s.push(c); }
            if s.ends_with('\n') { s.pop(); }
            return Ok(Some(s));
        }
        let mut one = rs.chars();
        if let (Some(r), None) = (one.next(), one.next()) {
            while let Some(c) = b.pop() { if c == r { return Ok(Some(s)); } s.push(c); }
            return Ok(Some(s));
        }
        let r = self.dynamic(&rs)?;
        let t: Vec<char> = b.iter().rev().copied().collect();
        let (x, y) = r.find_chars(&t).filter(|m| m.1 > m.0).unwrap_or((t.len(), t.len()));
        self.g[RT] = V::Str(t[x..y].iter().collect::<String>().into());
        s.extend(&t[..x]);
        b.truncate(t.len() - y);
        if y == t.len() && x == y && s.ends_with('\n') { s.pop(); }
        Ok(Some(s))
    }
    fn next_record(&mut self) -> R<Option<String>> {
        loop {
            if let Some(mut i) = self.main.take() { let r = self.record(&mut i)?; if r.is_some() { self.main = Some(i); return Ok(r); } if i.fd > 0 { sys::close(i.fd); } }
            let argc = self.num(&self.g[ARGC]) as usize;
            self.arg += 1;
            let f = if self.arg >= argc { if self.used { return Ok(None); } String::from("-") } else {
                let V::Arr(a) = &self.g[ARGV] else { return Ok(None) };
                let Some(v) = a.borrow().get(&*format!("{}", self.arg)).cloned() else { continue };
                self.str(&v).to_string()
            };
            if f.is_empty() { continue; }
            if f != "-" { if let Some((k, v)) = f.split_once('=') { if k.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') && !k.starts_with(|c: char| c.is_ascii_digit()) && !k.is_empty() { self.preset(k, v); continue; } } }
            self.used = true;
            let fd = if f == "-" { 0 } else { sys::open(&f, sys::O_RDONLY, 0) };
            if fd < 0 || fs::is_dir(&f) { eprintln!("awk: {}: {}", f, if fd < 0 { sys::strerror(fd) } else { "is a directory" }); self.code = 2; continue; }
            self.g[FILENAME] = V::Str(if f == "-" { "" } else { &f }.into());
            self.g[FNR] = V::Num(0.0);
            self.main = Some(Input { r: Reader::new(fd as i32), fd: fd as i32, pid: 0, buf: Vec::new(), eof: false });
        }
    }
    /// A name=value argument; names the program does not know have no effect.
    fn preset(&mut self, k: &str, v: &str) { if let Some(p) = self.names(k) { self.g[p] = input(&escapes(v)); } }
    fn names(&self, k: &str) -> Option<usize> { let V::Arr(a) = &self.g[self.g.len() - 1] else { return None }; let r = a.borrow().get(k).map(|v| self.num(v) as usize); r }

    fn flush(&mut self) { tnu::io::flush(); for o in self.outs.values_mut() { tnu::io::write_all(o.fd, &o.buf); o.buf.clear(); } }
    fn put(&mut self, to: Option<(&str, String)>, s: &str) -> R<()> {
        let Some((k, name)) = to else { print!("{}", s); return Ok(()) };
        if name == "/dev/stdout" || (name == "-" && k != "|") { print!("{}", s); return Ok(()); }
        if !self.outs.contains_key(&name) {
            let o = if k == "|" { self.flush(); let (w, pid) = shell(&name, true)?; Out { fd: w, pid, buf: Vec::new() } } else if name == "/dev/stderr" { Out { fd: 2, pid: 0, buf: Vec::new() } } else {
                let fd = sys::open(&name, sys::O_WRONLY | sys::O_CREAT | sys::O_CLOEXEC | if k == ">" { sys::O_TRUNC } else { sys::O_APPEND }, 0o666);
                if fd < 0 { return Err(format!("{}: {}", name, sys::strerror(fd))); }
                Out { fd: fd as i32, pid: 0, buf: Vec::new() }
            };
            self.outs.insert(name.clone(), o);
        }
        let o = self.outs.get_mut(&name).unwrap();
        o.buf.extend_from_slice(s.as_bytes());
        if o.buf.len() > 32768 || o.fd == 2 { tnu::io::write_all(o.fd, &o.buf); o.buf.clear(); }
        Ok(())
    }

    // -------- statements

    fn run(&mut self, b: &[S]) -> R<Flow> { for s in b { match self.step(s)? { Flow::Go => {} f => return Ok(f) } } Ok(Flow::Go) }
    fn step(&mut self, s: &S) -> R<Flow> {
        macro_rules! round { ($b:expr) => { match self.run($b)? { Flow::Go | Flow::Continue => {} Flow::Break => break, f => return Ok(f) } } }
        macro_rules! test { ($c:expr) => {{ let v = self.eval($c)?; self.truth(&v) }} }
        match s {
            S::Expr(e) => { self.eval(e)?; }
            S::Block(b) => return self.run(b),
            S::If(c, a, b) => return if test!(c) { self.run(a) } else { self.run(b) },
            S::While(c, b) => while test!(c) { round!(b) },
            S::Do(b, c) => loop { round!(b); if !test!(c) { break; } },
            S::For(a, c, n, b) => { self.run(a)?; loop { if let Some(c) = c { if !test!(c) { break; } } round!(b); self.run(n)?; } }
            S::ForIn(v, a, b) => {
                let a = self.array(*a)?;
                let mut keys: Vec<Rc<str>> = a.borrow().keys().cloned().collect();
                // numbers in their order, as other awks mostly give them
                if keys.iter().all(|k| looks_numeric(k).is_some()) { keys.sort_by(|x, y| looks_numeric(x).partial_cmp(&looks_numeric(y)).unwrap_or(core::cmp::Ordering::Equal)); }
                for k in keys { if !a.borrow().contains_key(&k) { continue; } *self.slot(*v) = input(&k); round!(b) }
            }
            S::Next => return Ok(Flow::Next), S::NextFile => return Ok(Flow::NextFile), S::Break => return Ok(Flow::Break), S::Continue => return Ok(Flow::Continue),
            S::Exit(e) => { if let Some(e) = e { let v = self.eval(e)?; self.code = self.num(&v) as i32 & 0xff; } return Ok(Flow::Exit); }
            S::Return(e) => return Ok(Flow::Return(match e { Some(e) => self.eval(e)?, None => V::None })),
            S::Delete(a, k) => { let arr = self.array(*a)?; if k.is_empty() { arr.borrow_mut().clear(); } else { let k = self.key(k)?; arr.borrow_mut().remove(&k); } }
            S::Print(a, to, f) => {
                let mut s = String::new();
                if *f { let mut v = Vec::new(); for e in a { v.push(self.eval(e)?); } let f = self.str(&v[0]); s = self.sprintf(&f, &v[1..]); }
                else {
                    if a.is_empty() { self.join(); s.push_str(&self.rec); }
                    for (i, e) in a.iter().enumerate() { if i > 0 { s.push_str(&self.gs(OFS)); } let v = self.eval(e)?; s.push_str(&if let V::Num(n) = v { self.fmt(n, OFMT) } else { self.str(&v) }); }
                    s.push_str(&self.gs(ORS));
                }
                let to = match to { Some((k, e)) => { let v = self.eval(e)?; Some((*k, self.str(&v).to_string())) } None => None };
                self.put(to, &s)?;
            }
        }
        Ok(Flow::Go)
    }
}

/// `sh -c cmd` with a pipe to it (`write`) or from it.
fn shell(cmd: &str, write: bool) -> R<(i32, i32)> {
    let (r, w) = sys::pipe().map_err(|e| sys::strerror(e).to_string())?;
    let (ours, theirs) = if write { (w, r) } else { (r, w) };
    tnu::io::flush();
    let pid = sys::fork();
    if pid < 0 { return Err(String::from("cannot fork")); }
    if pid == 0 { let n = !write as i32; sys::dup2(theirs, n); if theirs != n { sys::close(theirs); } if ours != n { sys::close(ours); } sys::execve("/bin/sh", &["sh", "-c", cmd], &env::vars()); sys::exit(127); }
    sys::close(theirs);
    sys::fcntl(ours, 2, 1); // FD_CLOEXEC
    Ok((ours, pid as i32))
}
fn finish_out(o: Out) -> i32 { let ok = tnu::io::write_all(o.fd, &o.buf); if o.fd > 2 { sys::close(o.fd); } if o.pid > 0 { process::wait(o.pid) } else if ok { 0 } else { -1 } }

pub fn main(a: &[String]) -> i32 {
    let (mut fs_, mut pre, mut src, mut i) = (None, Vec::new(), None::<String>, 1);
    while i < a.len() && a[i].starts_with('-') && a[i].len() > 1 {
        let w = &a[i];
        if w == "--" { i += 1; break; }
        if w == "--version" || w == "-version" { println!("awk (FreeTNU) 1.0"); return 0; }
        let k = w.chars().nth(1).unwrap();
        if !"Fvf".contains(k) { eprintln!("awk: {}: no such option", w); return 2; }
        let v = if w.len() > 2 { w[2..].to_string() } else { i += 1; match a.get(i) { Some(v) => v.clone(), None => { eprintln!("awk: -{}: value expected", k); return 2; } } };
        match k {
            'F' => fs_ = Some(if v == "t" { String::from("\t") } else { escapes(&v) }), 'v' => pre.push(v),
            _ => match if v == "-" { Ok(String::from_utf8_lossy(&Reader::new(0).read_all()).into_owned()) } else { fs::read_to_string(&v) } { Ok(t) => { let s = src.get_or_insert_with(String::new); s.push_str(&t); s.push('\n'); } Err(e) => { eprintln!("awk: {}: {}", v, sys::strerror(e)); return 2; } },
        }
        i += 1;
    }
    let src = match src { Some(s) => s, None => match a.get(i) { Some(s) => { i += 1; s.clone() } None => { eprintln!("usage: awk [-F SEPARATOR] [-v NAME=VALUE] 'PROGRAM' | -f FILE [FILE...]"); return 2; } } };
    let toks = match lex(&src) { Ok(t) => t, Err(e) => { eprintln!("awk: {}", e); return 2; } };
    let mut p = P { t: toks, i: 0, globals: SPECIAL.iter().enumerate().map(|(i, n)| (n.to_string(), i)).collect(), funcs: Vec::new(), locals: Vec::new(), no_in: false, no_gt: false, depth: 0 };
    let rules = match p.program() { Ok(r) => r, Err(e) => { eprintln!("awk: {}", e); return 2; } };
    let arr = |v: Vec<(String, V)>| V::Arr(Rc::new(RefCell::new(v.into_iter().map(|(k, v)| (k.into(), v)).collect())));
    let mut g = vec![V::None; p.globals.len()];
    for (k, v) in [(FS, " "), (OFS, " "), (ORS, "\n"), (RS, "\n"), (SUBSEP, "\x1c"), (CONVFMT, "%.6g"), (OFMT, "%.6g")] { g[k] = V::Str(v.into()); }
    for k in [NR, NF, FNR, RSTART] { g[k] = V::Num(0.0); }
    g[RLENGTH] = V::Num(-1.0);
    g[ENVIRON] = arr(env::vars().iter().filter_map(|e| e.split_once('=').map(|(k, v)| (k.to_string(), input(v)))).collect());
    let mut argv = vec![(String::from("0"), V::Str("awk".into()))];
    for (n, x) in a[i.min(a.len())..].iter().enumerate() { argv.push((format!("{}", n + 1), input(x))); }
    g[ARGC] = V::Num(argv.len() as f64);
    g[ARGV] = arr(argv);
    // the last slot: the names, for name=value arguments
    g.push(arr(p.globals.iter().map(|(k, v)| (k.clone(), V::Num(*v as f64))).collect()));
    let mut w = Awk { funcs: p.funcs, g, stack: Vec::new(), base: 0, rec: "".into(), fields: Vec::new(), split: true, joined: true, res: BTreeMap::new(), ins: BTreeMap::new(), outs: BTreeMap::new(), main: None, arg: 0, used: false, code: 0, seed: 0x853c49e6748fea9b, old_seed: 0.0, calls: 0 };
    if let Some(f) = fs_ { w.g[FS] = V::Str(f.into()); }
    for v in pre { match v.split_once('=') { Some((k, v)) => w.preset(k, v), None => { eprintln!("awk: -v {}: name=value expected", v); return 2; } } }
    let r = whole(&mut w, &rules);
    if let Err(e) = r { if !e.is_empty() { w.flush(); eprintln!("awk: record {}: {}", w.num(&w.g[NR]), e); w.code = 2; } }
    tnu::io::flush();
    for (_, o) in core::mem::take(&mut w.outs) { finish_out(o); }
    for (_, i) in core::mem::take(&mut w.ins) { if i.fd > 0 { sys::close(i.fd); } if i.pid > 0 { process::wait(i.pid); } }
    w.code
}

fn whole(w: &mut Awk, rules: &[(Pat, Option<Vec<S>>)]) -> R<()> {
    // `exit` in a function comes back as an empty error
    fn go(w: &mut Awk, b: &[S]) -> R<Flow> { match w.run(b) { Err(e) if e.is_empty() => Ok(Flow::Exit), r => r } }
    let mut over = false;
    for (p, b) in rules { if let (Pat::Begin, Some(b)) = (p, b) { if let Flow::Exit = go(w, b)? { over = true; break; } } }
    let mut open = vec![false; rules.len()];
    if !over && rules.iter().any(|r| !matches!(r.0, Pat::Begin)) {
        'rec: while let Some(s) = w.next_record()? {
            for v in [NR, FNR] { w.g[v] = V::Num(w.num(&w.g[v]) + 1.0); }
            w.set_record(s.into());
            for (k, (p, b)) in rules.iter().enumerate() {
                let test = |w: &mut Awk, e: &E| -> R<bool> { let v = w.eval(e)?; Ok(w.truth(&v)) };
                let on = match p { Pat::Begin | Pat::End => false, Pat::All => true, Pat::One(e) => test(w, e)?, Pat::Range(a, z) => { let on = open[k] || test(w, a)?; if on { open[k] = !test(w, z)?; } on } };
                if !on { continue; }
                match b { None => { w.join(); let s = format!("{}{}", w.rec, w.gs(ORS)); w.put(None, &s)?; } Some(b) => match go(w, b)? { Flow::Next => continue 'rec, Flow::NextFile => { if let Some(i) = w.main.take() { if i.fd > 0 { sys::close(i.fd); } } continue 'rec; } Flow::Exit => break 'rec, _ => {} } }
            }
            if tnu::io::output_error().is_some() { return Ok(()); }
        }
    }
    for (p, b) in rules { if let (Pat::End, Some(b)) = (p, b) { if let Flow::Exit = go(w, b)? { break; } } }
    Ok(())
}
