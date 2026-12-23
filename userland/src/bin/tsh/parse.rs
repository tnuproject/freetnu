//! The shell's grammar (POSIX.1-2017 XCU 2, and what scripts written for bash
//! use most: [[ ]], (( )), <<<, &>, $'...', ${v/a/b}, ${v:1:2}, function).
//! Words are kept as segments; quoting is resolved here, expansion happens
//! when the command runs.
use alloc::rc::Rc;
use core::cell::RefCell;
use tnu::collections::BTreeMap;
use tnu::prelude::*;

pub type Word = Vec<Seg>;

/// The bool of each: inside quotes (no field splitting, no patterns).
#[derive(Clone, Debug)]
pub enum Seg {
    Lit(String, bool),
    Param { name: String, op: Op, arg: Word, arg2: Word, q: bool },
    Cmd(Rc<List>, bool),
    Arith(Word, bool),
    Tilde(String),
}

/// ${name op arg}; the bool of the first four: with a colon (empty counts as unset).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Op { None, Len, Default(bool), Assign(bool), Error(bool), Alt(bool), Suffix(bool), Prefix(bool), Replace(char), Substr, Upper(bool), Lower(bool), Bad }

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rop { In, Out, Append, Clobber, ReadWrite, DupIn, DupOut, Both, BothAppend, Here, HereStr }

#[derive(Clone, Debug)]
pub struct Redir { pub fd: i32, pub op: Rop, pub word: Rc<RefCell<Word>> }

#[derive(Clone, Debug)]
pub enum Cmd {
    Simple { assigns: Vec<(String, bool, Word)>, words: Vec<Word>, redirs: Vec<Redir>, line: u32 },
    If(Vec<(List, List)>, Option<List>),
    For { var: String, items: Option<Vec<Word>>, body: List },
    ForArith(Word, Word, Word, List),
    While { cond: List, body: List, until: bool },
    /// arms: patterns, body, falls through (;&)
    Case(Word, Vec<(Vec<Word>, List, bool)>),
    Group(List),
    Subshell(List),
    Func(String, Rc<Cmd>),
    Arith(Word),
    Test(Vec<TestTok>),
    Redirected(Box<Cmd>, Vec<Redir>),
}

#[derive(Clone, Debug)]
pub enum TestTok { Op(String), Word(Word) }

#[derive(Clone, Debug)]
pub struct Pipeline { pub cmds: Vec<Cmd>, pub negate: bool, pub time: bool }

/// The bool of `rest`: && (true) or ||.
#[derive(Clone, Debug)]
pub struct AndOr { pub first: Pipeline, pub rest: Vec<(bool, Pipeline)>, pub background: bool, pub text: String }

pub type List = Vec<AndOr>;

#[derive(Debug)]
pub enum PErr { Incomplete, Bad(String) }
type R<T> = Result<T, PErr>;

#[derive(Clone, Copy, PartialEq)]
enum End { Word, Brace(bool), Slash, Colon, Text }

const OPS: [&str; 24] = ["&>>", "<<<", "<<-", "&&", "||", ";;", ";&", "&>", "<<", "<>", "<&", ">&", ">>", ">|", "|&", "&", "|", ";", "<", ">", "(", ")", "\n", ""];
const RESERVED: [&str; 16] = ["if", "then", "elif", "else", "fi", "for", "while", "until", "do", "done", "case", "esac", "{", "}", "!", "in"];

pub fn is_name(s: &str) -> bool { !s.is_empty() && !s.as_bytes()[0].is_ascii_digit() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') }

pub struct Parser {
    c: Vec<char>, i: usize,
    line: u32,
    /// here-documents whose text begins on the next line: end mark, <<-, quoted
    docs: Vec<(String, bool, bool, Rc<RefCell<Word>>)>,
    pub aliases: Rc<BTreeMap<String, String>>,
    depth: u32,
}

impl Parser {
    pub fn new(src: &str) -> Parser { Parser { c: src.chars().collect(), i: 0, line: 1, docs: Vec::new(), aliases: Rc::new(BTreeMap::new()), depth: 0 } }

    /// The next complete command line; None at the end.
    pub fn next(&mut self) -> R<Option<List>> {
        self.newlines()?;
        if self.i >= self.c.len() { return Ok(None); }
        let mut l = Vec::new();
        loop {
            let ao = self.and_or()?;
            let (sep, bg) = match self.op() { "&" => (true, true), ";" => (true, false), _ => (false, false) };
            l.push(AndOr { background: bg, ..ao });
            if sep { self.i += 1; }
            match self.op() {
                "\n" => { self.newline()?; break; }
                "" if self.i >= self.c.len() => { self.here()?; break; }
                _ if sep => {}
                _ => return Err(self.unexpected()),
            }
        }
        Ok(Some(l))
    }

    // -------- characters

    fn at(&self, k: usize) -> char { self.c.get(self.i + k).copied().unwrap_or('\0') }
    fn blank(&mut self) {
        loop {
            match self.at(0) {
                ' ' | '\t' | '\r' if self.i < self.c.len() => self.i += 1,
                '\\' if self.at(1) == '\n' => { self.i += 2; self.line += 1; }
                '#' => while self.i < self.c.len() && self.at(0) != '\n' { self.i += 1; },
                _ => break,
            }
        }
    }
    /// The operator here (after blanks), "" for a word or the end.
    fn op(&mut self) -> &'static str {
        self.blank();
        for o in OPS { if o.chars().enumerate().all(|(k, c)| self.at(k) == c) { return o; } }
        ""
    }
    fn unexpected(&mut self) -> PErr {
        let o = self.op();
        if self.i >= self.c.len() { return PErr::Incomplete; }
        let t: String = match o { "\n" => String::from("newline"), "" => self.c[self.i..].iter().take_while(|c| !c.is_whitespace() && !";|&()<>".contains(**c)).collect(), o => String::from(o) };
        PErr::Bad(format!("line {}: syntax error near '{}'", self.line, t))
    }
    fn newline(&mut self) -> R<()> { self.i += 1; self.line += 1; self.here() }
    fn newlines(&mut self) -> R<()> { while self.op() == "\n" { self.newline()?; } Ok(()) }

    /// Read the here-documents announced on the line that just ended.
    fn here(&mut self) -> R<()> {
        for (end, tabs, quoted, into) in core::mem::take(&mut self.docs) {
            let mut text = String::new();
            loop {
                if self.i >= self.c.len() { return Err(PErr::Incomplete); }
                let mut l: String = self.c[self.i..].iter().take_while(|c| **c != '\n').collect();
                self.i = (self.i + l.chars().count() + 1).min(self.c.len());
                self.line += 1;
                if tabs { l = String::from(l.trim_start_matches('\t')); }
                if l == end { break; }
                text.push_str(&l);
                text.push('\n');
            }
            *into.borrow_mut() = if quoted { vec![Seg::Lit(text, true)] } else { let mut p = Parser::new(&text); p.line = self.line; p.segs(End::Text, true)? };
        }
        Ok(())
    }

    /// An unquoted word here, without moving.
    fn plain(&mut self) -> Option<String> {
        self.blank();
        let s: String = self.c[self.i..].iter().take_while(|c| !c.is_whitespace() && !";|&()<>".contains(**c)).collect();
        if s.is_empty() || s.contains(|c| "\"'\\$`".contains(c)) { None } else { Some(s) }
    }
    fn kw(&mut self, k: &str) -> bool { self.plain().is_some_and(|p| p == k) }
    fn take_kw(&mut self, k: &str) -> bool { if self.kw(k) { self.i += k.len(); true } else { false } }
    fn expect(&mut self, k: &str) -> R<()> { self.newlines()?; if self.take_kw(k) { Ok(()) } else { Err(self.unexpected()) } }

    // -------- words

    fn word(&mut self) -> R<Option<Word>> {
        if self.op() != "" || self.i >= self.c.len() { return Ok(None); }
        Ok(Some(self.segs(End::Word, false)?))
    }
    fn need_word(&mut self) -> R<Word> { match self.word()? { Some(w) => Ok(w), None => Err(self.unexpected()) } }

    /// Segments up to `end`, which is not consumed. `q`: as in double quotes.
    fn segs(&mut self, end: End, q: bool) -> R<Word> {
        self.depth += 1;
        if self.depth > 200 { return Err(PErr::Bad(String::from("nested too deeply"))); }
        let mut v: Word = Vec::new();
        let mut lit = String::new();
        let text = end == End::Text;
        fn flush(lit: &mut String, v: &mut Word, q: bool) { if !lit.is_empty() { v.push(Seg::Lit(core::mem::take(lit), q)); } }
        if self.at(0) == '~' && !q && matches!(end, End::Word | End::Brace(_)) {
            let name: String = self.c[self.i + 1..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_' || **c == '-').collect();
            let after = self.at(1 + name.len());
            if after == '\0' || after == '/' || after == '}' || after.is_whitespace() || ";|&)".contains(after) { self.i += 1 + name.len(); v.push(Seg::Tilde(name)); }
        }
        loop {
            if self.i >= self.c.len() { if matches!(end, End::Word | End::Text) { break; } return Err(PErr::Incomplete); }
            let c = self.at(0);
            match end {
                End::Word if c.is_whitespace() || ";|&()<>".contains(c) => break,
                End::Brace(_) | End::Slash | End::Colon if c == '}' => break,
                End::Slash if c == '/' => break,
                End::Colon if c == ':' => break,
                _ => {}
            }
            match c {
                '\\' if q => {
                    let n = self.at(1);
                    if n == '\n' { self.i += 2; self.line += 1; }
                    else if "$`\\".contains(n) || (n == '"' && !text) || (n == '}' && matches!(end, End::Brace(_))) { lit.push(n); self.i += 2; }
                    else { lit.push('\\'); self.i += 1; }
                }
                '\\' => {
                    let n = self.at(1);
                    if self.i + 1 >= self.c.len() { return Err(PErr::Incomplete); }
                    self.i += 2;
                    if n == '\n' { self.line += 1; } else { flush(&mut lit, &mut v, q); v.push(Seg::Lit(n.to_string(), true)); }
                }
                '\'' if !q => { flush(&mut lit, &mut v, q); self.i += 1; let s = self.until('\'')?; v.push(Seg::Lit(s, true)); }
                '"' if !text => {
                    flush(&mut lit, &mut v, q);
                    self.i += 1;
                    v.extend(self.dquote()?);
                }
                '`' => { flush(&mut lit, &mut v, q); v.push(self.backquote(q)?); }
                '$' => { flush(&mut lit, &mut v, q); let s = self.dollar(q)?; v.extend(s); }
                c => { if c == '\n' { self.line += 1; } lit.push(c); self.i += 1; }
            }
        }
        flush(&mut lit, &mut v, q);
        self.depth -= 1;
        Ok(v)
    }

    fn until(&mut self, e: char) -> R<String> {
        let mut s = String::new();
        loop {
            if self.i >= self.c.len() { return Err(PErr::Incomplete); }
            let c = self.at(0);
            self.i += 1;
            if c == '\n' { self.line += 1; }
            if c == e { return Ok(s); }
            s.push(c);
        }
    }

    /// The rest of a double-quoted string.
    fn dquote(&mut self) -> R<Word> {
        let mut v: Word = Vec::new();
        let mut s = String::new();
        loop {
            if self.i >= self.c.len() { return Err(PErr::Incomplete); }
            match self.at(0) {
                '"' => { self.i += 1; break; }
                '\\' if self.at(1) == '\n' => { self.i += 2; self.line += 1; }
                '\\' if "\"\\$`".contains(self.at(1)) => { s.push(self.at(1)); self.i += 2; }
                '$' => { if !s.is_empty() { v.push(Seg::Lit(core::mem::take(&mut s), true)); } v.extend(self.dollar(true)?); }
                '`' => { if !s.is_empty() { v.push(Seg::Lit(core::mem::take(&mut s), true)); } v.push(self.backquote(true)?); }
                c => { if c == '\n' { self.line += 1; } s.push(c); self.i += 1; }
            }
        }
        if !s.is_empty() || v.is_empty() { v.push(Seg::Lit(s, true)); }
        Ok(v)
    }

    fn backquote(&mut self, q: bool) -> R<Seg> {
        self.i += 1;
        let mut s = String::new();
        loop {
            if self.i >= self.c.len() { return Err(PErr::Incomplete); }
            match self.at(0) {
                '`' => { self.i += 1; break; }
                '\\' if "`\\$".contains(self.at(1)) || (q && self.at(1) == '"') => { s.push(self.at(1)); self.i += 2; }
                c => { s.push(c); self.i += 1; }
            }
        }
        let mut p = Parser::new(&s);
        p.aliases = self.aliases.clone();
        p.depth = self.depth;
        let l = p.clist(&[])?;
        if p.i < p.c.len() { return Err(p.unexpected()); }
        Ok(Seg::Cmd(Rc::new(l), q))
    }

    /// The text of $((...)) or ((...)) from its first character, if this is
    /// arithmetic and not a subshell in a substitution.
    fn arith_text(&mut self) -> Option<String> {
        let (mut d, mut k) = (0, self.i);
        while k < self.c.len() {
            match self.c[k] {
                '(' => d += 1,
                ')' if d > 0 => d -= 1,
                ')' => {
                    if self.c.get(k + 1) != Some(&')') { return None; }
                    let s = self.c[self.i..k].iter().collect();
                    self.i = k + 2;
                    return Some(s);
                }
                _ => {}
            }
            k += 1;
        }
        None
    }

    fn dollar(&mut self, q: bool) -> R<Word> {
        self.i += 1;
        let simple = |name: String| vec![Seg::Param { name, op: Op::None, arg: vec![], arg2: vec![], q }];
        match self.at(0) {
            '(' => {
                if self.at(1) == '(' {
                    let back = self.i;
                    self.i += 2;
                    if let Some(t) = self.arith_text() { return Ok(vec![Seg::Arith(Parser::new(&t).segs(End::Text, true)?, q)]); }
                    self.i = back;
                }
                self.i += 1;
                let docs = core::mem::take(&mut self.docs);
                self.depth += 1;
                if self.depth > 200 { return Err(PErr::Bad(String::from("nested too deeply"))); }
                let l = self.clist(&[])?;
                self.depth -= 1;
                if self.op() != ")" { return Err(self.unexpected()); }
                self.i += 1;
                self.docs = docs;
                Ok(vec![Seg::Cmd(Rc::new(l), q)])
            }
            '{' => { self.i += 1; self.param(q).map(|s| vec![s]) }
            '\'' if !q => { self.i += 1; self.ansi().map(|s| vec![Seg::Lit(s, true)]) }
            '"' if !q => { self.i += 1; self.dquote() }
            c if "?$#!@*-".contains(c) && self.i < self.c.len() => { self.i += 1; Ok(simple(c.to_string())) }
            c if c.is_ascii_digit() => { self.i += 1; Ok(simple(c.to_string())) }
            c if c.is_ascii_alphabetic() || c == '_' => { let n = self.name(); Ok(simple(n)) }
            _ => Ok(vec![Seg::Lit(String::from("$"), q)]),
        }
    }

    fn name(&mut self) -> String {
        let s: String = self.c[self.i..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == '_').collect();
        self.i += s.len();
        s
    }

    /// $'...'
    fn ansi(&mut self) -> R<String> {
        let mut s = String::new();
        loop {
            if self.i >= self.c.len() { return Err(PErr::Incomplete); }
            match self.at(0) {
                '\'' => { self.i += 1; break; }
                '\\' => { if !"'\"?".contains(self.at(1)) { s.push('\\'); } s.push(self.at(1)); self.i += 2; }
                c => { s.push(c); self.i += 1; }
            }
        }
        Ok(tnu::posix::unescape(&s, false).0)
    }

    /// After "${".
    fn param(&mut self, q: bool) -> R<Seg> {
        let mk = |name: String, op: Op, arg: Word, arg2: Word| Seg::Param { name, op, arg, arg2, q };
        if self.at(0) == '#' && self.at(1) != '}' && !(":-=?+%#".contains(self.at(1)) && self.at(2) != '}') {
            self.i += 1;
            let n = self.param_name();
            if self.at(0) != '}' || n.is_empty() { self.skip_brace()?; return Ok(mk(n, Op::Bad, vec![], vec![])); }
            self.i += 1;
            return Ok(mk(n, Op::Len, vec![], vec![]));
        }
        let name = self.param_name();
        if self.i >= self.c.len() { return Err(PErr::Incomplete); }
        let colon = self.at(0) == ':' && "-=?+".contains(self.at(1));
        if colon { self.i += 1; }
        let c = self.at(0);
        let twice = self.at(1) == c;
        let op = match c {
            '}' => Op::None,
            '-' => Op::Default(colon), '=' => Op::Assign(colon), '?' => Op::Error(colon), '+' => Op::Alt(colon),
            '%' => Op::Suffix(twice), '#' => Op::Prefix(twice),
            '/' => Op::Replace(if twice { '/' } else if self.at(1) == '#' { '#' } else if self.at(1) == '%' { '%' } else { ' ' }),
            ':' => Op::Substr, '^' => Op::Upper(twice), ',' => Op::Lower(twice),
            _ => Op::Bad,
        };
        if name.is_empty() || op == Op::Bad { self.skip_brace()?; return Ok(mk(name, Op::Bad, vec![], vec![])); }
        let (mut arg, mut arg2) = (vec![], vec![]);
        match op {
            Op::None => {}
            Op::Default(_) | Op::Assign(_) | Op::Error(_) | Op::Alt(_) => { self.i += 1; arg = self.segs(End::Brace(q), q)?; }
            Op::Suffix(t) | Op::Prefix(t) | Op::Upper(t) | Op::Lower(t) => { self.i += 1 + t as usize; arg = self.segs(End::Brace(false), false)?; }
            Op::Replace(k) => {
                self.i += 1 + (k != ' ') as usize;
                arg = self.segs(End::Slash, false)?;
                if self.at(0) == '/' { self.i += 1; arg2 = self.segs(End::Brace(false), false)?; }
            }
            _ => { self.i += 1; arg = self.segs(End::Colon, true)?; if self.at(0) == ':' { self.i += 1; arg2 = self.segs(End::Brace(true), true)?; } else { arg2 = vec![]; } }
        }
        if self.at(0) != '}' { return Err(PErr::Incomplete); }
        self.i += 1;
        Ok(mk(name, op, arg, arg2))
    }
    fn param_name(&mut self) -> String {
        let c = self.at(0);
        if c.is_ascii_digit() { let s: String = self.c[self.i..].iter().take_while(|c| c.is_ascii_digit()).collect(); self.i += s.len(); return s; }
        if c.is_ascii_alphabetic() || c == '_' { return self.name(); }
        if "?$#!@*-".contains(c) && self.i < self.c.len() { self.i += 1; return c.to_string(); }
        String::new()
    }
    fn skip_brace(&mut self) -> R<()> { while self.i < self.c.len() && self.at(0) != '}' { self.i += 1; } if self.i >= self.c.len() { return Err(PErr::Incomplete); } self.i += 1; Ok(()) }

    // -------- commands

    fn list_end(&mut self, stops: &[&str]) -> bool {
        match self.op() { ")" | ";;" | ";&" => return true, "" => {} _ => return false }
        self.i >= self.c.len() || self.plain().is_some_and(|p| stops.contains(&p.as_str()))
    }

    /// Commands up to one of the words `stops`, `)`, `;;` or the end.
    fn clist(&mut self, stops: &[&str]) -> R<List> {
        let mut l = Vec::new();
        loop {
            self.newlines()?;
            if self.list_end(stops) { return Ok(l); }
            let mut ao = self.and_or()?;
            let sep = self.op();
            if sep == "&" { ao.background = true; }
            l.push(ao);
            match sep {
                "&" | ";" => self.i += 1,
                "\n" => {}
                _ if self.list_end(stops) => return Ok(l),
                _ => return Err(self.unexpected()),
            }
        }
    }

    fn and_or(&mut self) -> R<AndOr> {
        self.blank();
        let from = self.i;
        let first = self.pipeline()?;
        let mut rest = Vec::new();
        loop {
            let and = match self.op() { "&&" => true, "||" => false, _ => break };
            self.i += 2;
            self.newlines()?;
            rest.push((and, self.pipeline()?));
        }
        let text: String = self.c[from.min(self.i)..self.i].iter().collect();
        Ok(AndOr { first, rest, background: false, text: String::from(text.trim()) })
    }

    fn pipeline(&mut self) -> R<Pipeline> {
        let time = self.take_kw("time");
        let mut negate = false;
        while self.take_kw("!") { negate = !negate; }
        if time && (matches!(self.op(), "\n" | ";") || self.i >= self.c.len()) { return Ok(Pipeline { cmds: vec![], negate, time }); }
        let mut cmds = vec![self.command()?];
        loop {
            match self.op() {
                "|" => self.i += 1,
                "|&" => {
                    self.i += 2;
                    let c = cmds.pop().unwrap();
                    cmds.push(Cmd::Redirected(Box::new(c), vec![Redir { fd: 2, op: Rop::DupOut, word: Rc::new(RefCell::new(vec![Seg::Lit(String::from("1"), true)])) }]));
                }
                _ => break,
            }
            self.newlines()?;
            cmds.push(self.command()?);
        }
        Ok(Pipeline { cmds, negate, time })
    }

    fn redir(&mut self) -> R<Option<Redir>> {
        self.blank();
        let digits = self.c[self.i..].iter().take_while(|c| c.is_ascii_digit()).count();
        let fd = if digits > 0 && digits < 5 && matches!(self.at(digits), '<' | '>') {
            let s: String = self.c[self.i..self.i + digits].iter().collect();
            self.i += digits;
            s.parse().ok()
        } else { None };
        let o = self.op();
        let (op, def) = match o {
            "<" => (Rop::In, 0), ">" => (Rop::Out, 1), ">>" => (Rop::Append, 1), ">|" => (Rop::Clobber, 1), "<>" => (Rop::ReadWrite, 0),
            "<&" => (Rop::DupIn, 0), ">&" => (Rop::DupOut, 1), "&>" => (Rop::Both, 1), "&>>" => (Rop::BothAppend, 1),
            "<<" | "<<-" => (Rop::Here, 0), "<<<" => (Rop::HereStr, 0),
            _ => return Ok(None),
        };
        self.i += o.len();
        let w = self.need_word()?;
        // >&file is &>file
        let op = match (op, fd, w.first()) { (Rop::DupOut, None, Some(Seg::Lit(s, _))) if w.len() == 1 && s != "-" && !s.bytes().all(|b| b.is_ascii_digit()) => Rop::Both, _ => op };
        let word = Rc::new(RefCell::new(w));
        if op == Rop::Here {
            let (mut end, mut quoted) = (String::new(), false);
            for s in word.borrow().iter() { match s { Seg::Lit(t, q) => { end.push_str(t); quoted |= q; } Seg::Param { name, .. } => { end.push('$'); end.push_str(name); } _ => return Err(PErr::Bad(String::from("here-document: bad end mark"))) } }
            self.docs.push((end, o == "<<-", quoted, word.clone()));
        }
        Ok(Some(Redir { fd: fd.unwrap_or(def), op, word }))
    }

    fn body(&mut self) -> R<List> {
        self.newlines()?;
        if self.op() == ";" { self.i += 1; self.newlines()?; }
        self.expect("do")?;
        let l = self.clist(&["done"])?;
        self.expect("done")?;
        Ok(l)
    }

    fn command(&mut self) -> R<Cmd> {
        self.depth += 1;
        if self.depth > 200 { return Err(PErr::Bad(String::from("nested too deeply"))); }
        let r = self.command_();
        self.depth -= 1;
        r
    }

    fn command_(&mut self) -> R<Cmd> {
        self.expand_alias();
        let c = match self.compound()? { Some(c) => c, None => return self.simple() };
        if let Cmd::Func(..) = c { return Ok(c); }
        let mut r = Vec::new();
        while let Some(x) = self.redir()? { r.push(x); }
        Ok(if r.is_empty() { c } else { Cmd::Redirected(Box::new(c), r) })
    }

    fn compound(&mut self) -> R<Option<Cmd>> {
        if self.op() == "(" {
            if self.at(1) == '(' {
                let back = self.i;
                self.i += 2;
                if let Some(t) = self.arith_text() { return Ok(Some(Cmd::Arith(Parser::new(&t).segs(End::Text, true)?))); }
                self.i = back;
            }
            self.i += 1;
            let l = self.clist(&[])?;
            if self.op() != ")" { return Err(self.unexpected()); }
            self.i += 1;
            return Ok(Some(Cmd::Subshell(l)));
        }
        let Some(k) = self.plain() else { return Ok(None) };
        Ok(Some(match k.as_str() {
            "if" => {
                self.i += 2;
                let mut arms = Vec::new();
                let mut els = None;
                loop {
                    let c = self.clist(&["then"])?; self.expect("then")?;
                    arms.push((c, self.clist(&["elif", "else", "fi"])?));
                    if self.take_kw("elif") { continue; }
                    if self.take_kw("else") { els = Some(self.clist(&["fi"])?); }
                    self.expect("fi")?;
                    break;
                }
                Cmd::If(arms, els)
            }
            "while" | "until" => { self.i += 5; let cond = self.clist(&["do"])?; Cmd::While { cond, body: self.body()?, until: k == "until" } }
            "for" => {
                self.i += 3;
                self.blank();
                if self.at(0) == '(' && self.at(1) == '(' {
                    self.i += 2;
                    let t = self.arith_text().ok_or(PErr::Incomplete)?;
                    let mut p = t.splitn(3, ';').map(|s| Parser::new(s).segs(End::Text, true));
                    let mut n = || p.next().unwrap_or(Ok(vec![]));
                    let (a, b, c) = (n()?, n()?, n()?);
                    return Ok(Some(Cmd::ForArith(a, b, c, self.body()?)));
                }
                let var = match self.plain() { Some(v) if is_name(&v) => v, _ => return Err(self.unexpected()) };
                self.i += var.len();
                self.newlines()?;
                let mut items = None;
                if self.take_kw("in") { let mut v = Vec::new(); while let Some(w) = self.word()? { v.push(w); } items = Some(v); }
                Cmd::For { var, items, body: self.body()? }
            }
            "case" => {
                self.i += 4;
                let w = self.need_word()?;
                self.expect("in")?;
                let mut arms = Vec::new();
                loop {
                    self.newlines()?;
                    if self.take_kw("esac") { break; }
                    if self.op() == "(" { self.i += 1; }
                    let mut pats = vec![self.need_word()?];
                    while self.op() == "|" { self.i += 1; pats.push(self.need_word()?); }
                    if self.op() != ")" { return Err(self.unexpected()); }
                    self.i += 1;
                    let l = self.clist(&["esac"])?;
                    let fall = match self.op() { ";;" => { self.i += 2; false } ";&" => { self.i += 2; true } _ => { arms.push((pats, l, false)); self.expect("esac")?; break; } };
                    arms.push((pats, l, fall));
                }
                Cmd::Case(w, arms)
            }
            "{" => { self.i += 1; let l = self.clist(&["}"])?; self.expect("}")?; Cmd::Group(l) }
            "[[" => {
                self.i += 2;
                let mut v = Vec::new();
                loop {
                    self.newlines()?;
                    if self.take_kw("]]") { break; }
                    match self.op() {
                        o @ ("&&" | "||" | "(" | ")" | "<" | ">") => {
                            // =~ takes a regular expression, parentheses and all
                            self.i += o.len();
                            v.push(TestTok::Op(String::from(o)));
                        }
                        "" if self.i < self.c.len() => {
                            if self.kw("=~") {
                                self.i += 2;
                                v.push(TestTok::Op(String::from("=~")));
                                self.blank();
                                let mut w: Word = Vec::new();
                                while self.i < self.c.len() && !self.at(0).is_whitespace() {
                                    if "()|<>&;".contains(self.at(0)) { w.push(Seg::Lit(self.at(0).to_string(), false)); self.i += 1; } else { w.extend(self.segs(End::Word, false)?); }
                                }
                                v.push(TestTok::Word(w));
                                continue;
                            }
                            let w = self.need_word()?;
                            v.push(TestTok::Word(w));
                        }
                        _ => return Err(self.unexpected()),
                    }
                }
                Cmd::Test(v)
            }
            "function" => {
                self.i += 8;
                let n = self.plain().ok_or(PErr::Incomplete)?;
                self.i += n.chars().count();
                if self.op() == "(" { self.i += 1; if self.op() != ")" { return Err(self.unexpected()); } self.i += 1; }
                self.newlines()?;
                Cmd::Func(n, Rc::new(self.command()?))
            }
            "then" | "elif" | "else" | "fi" | "do" | "done" | "esac" | "}" | "]]" => return Err(self.unexpected()),
            _ => {
                let back = self.i;
                self.i += k.chars().count();
                if self.op() == "(" {
                    self.i += 1;
                    if self.op() == ")" {
                        self.i += 1;
                        self.newlines()?;
                        return Ok(Some(Cmd::Func(k, Rc::new(self.command()?))));
                    }
                    return Err(self.unexpected());
                }
                self.i = back;
                return Ok(None);
            }
        }))
    }

    /// Replace the word here by its alias (and again, but none twice).
    fn expand_alias(&mut self) {
        if self.aliases.is_empty() { return; }
        let al = self.aliases.clone();
        let mut seen: Vec<String> = Vec::new();
        while let Some(p) = self.plain() {
            if seen.contains(&p) || RESERVED.contains(&p.as_str()) { break; }
            let Some(v) = al.get(&p) else { break };
            self.c.splice(self.i..self.i + p.chars().count(), v.chars());
            seen.push(p);
        }
    }

    fn simple(&mut self) -> R<Cmd> {
        let (mut assigns, mut words, mut redirs) = (Vec::new(), Vec::new(), Vec::new());
        self.blank();
        let line = self.line;
        loop {
            if let Some(r) = self.redir()? { redirs.push(r); continue; }
            let Some(mut w) = self.word()? else { break };
            // name=value or name+=value, before the command or after export & co.
            let decl = matches!(words.first().map(|w: &Word| w.as_slice()), Some([Seg::Lit(s, false)]) if ["export", "readonly", "local", "declare", "typeset"].contains(&s.as_str()));
            if words.is_empty() || decl {
                if let Some(Seg::Lit(s, false)) = w.first() {
                    if let Some(eq) = s.find('=') {
                        let (n, add) = match s[..eq].strip_suffix('+') { Some(n) => (n, true), None => (&s[..eq], false) };
                        if is_name(n) {
                            let (n, val) = (String::from(n), String::from(&s[eq + 1..]));
                            if words.is_empty() {
                                w[0] = Seg::Lit(val, false);
                                tildes(&mut w);
                                assigns.push((n, add, w));
                            } else {
                                // the value is one word whatever it holds
                                w[0] = Seg::Lit(val, false);
                                tildes(&mut w);
                                w.insert(0, Seg::Lit(format!("{}{}=", n, if add { "+" } else { "" }), true));
                                for s in &mut w { match s { Seg::Lit(_, q) | Seg::Param { q, .. } | Seg::Cmd(_, q) | Seg::Arith(_, q) => *q = true, _ => {} } }
                                words.push(w);
                            }
                            continue;
                        }
                    }
                }
            }
            words.push(w);
        }
        if words.is_empty() && assigns.is_empty() && redirs.is_empty() { return Err(self.unexpected()); }
        Ok(Cmd::Simple { assigns, words, redirs, line })
    }
}

/// ~ at the start of an assigned value and after each colon.
fn tildes(w: &mut Word) {
    let mut out: Word = Vec::new();
    for (k, s) in core::mem::take(w).into_iter().enumerate() {
        let Seg::Lit(t, false) = &s else { out.push(s); continue };
        if !t.contains('~') { out.push(s); continue; }
        let mut first = k == 0;
        for (n, part) in t.split(':').enumerate() {
            if n > 0 { out.push(Seg::Lit(String::from(":"), false)); first = true; }
            if first && part.starts_with('~') {
                let end = part.find('/').unwrap_or(part.len());
                out.push(Seg::Tilde(String::from(&part[1..end])));
                out.push(Seg::Lit(String::from(&part[end..]), false));
            } else { out.push(Seg::Lit(String::from(part), false)); }
            first = false;
        }
    }
    *w = out;
}
