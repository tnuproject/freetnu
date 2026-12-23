//! tsh — the FreeTNU shell. Bash-like syntax: pipelines, redirections,
//! && || ; &, variables, $(...), globbing, if/elif/else, for, while,
//! functions, aliases, history and tab completion.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::term::{Key, Keys};
use tnu::{env, fs, process, sys, term, util};
use tnu::collections::BTreeMap;

tnu::entry!(main);

// ===================================================================== lexer

#[derive(Clone, Debug, PartialEq)]
enum Seg { Lit(String, bool), Var(String, bool), Sub(String, bool), Tilde(String) }

#[derive(Clone, Debug, PartialEq)]
enum Tok { Word(Vec<Seg>), Op(&'static str), Newline }

impl Tok {
    fn plain(&self) -> Option<String> {
        if let Tok::Word(segs) = self {
            if segs.len() == 1 { if let Seg::Lit(s, false) = &segs[0] { return Some(s.clone()); } }
        }
        None
    }
}

enum LexErr { Incomplete, Bad(String) }

const OPS: [&str; 14] = ["&&", "||", ">>", "2>&1", "&>", "2>", ";;", "|", "&", ";", ">", "<", "(", ")"];

fn lex(src: &str) -> Result<Vec<Tok>, LexErr> {
    let c: Vec<char> = src.chars().collect();
    let mut i = 0;
    let mut out = Vec::new();
    while i < c.len() {
        let ch = c[i];
        if ch == ' ' || ch == '\t' { i += 1; continue; }
        if ch == '\\' && i + 1 < c.len() && c[i + 1] == '\n' { i += 2; continue; }
        if ch == '\n' { out.push(Tok::Newline); i += 1; continue; }
        if ch == '#' { while i < c.len() && c[i] != '\n' { i += 1; } continue; }
        // operators (2>&1 must not swallow words like "2>file" incorrectly)
        let mut matched = None;
        for op in OPS.iter() {
            let oc: Vec<char> = op.chars().collect();
            if c[i..].starts_with(&oc) {
                if op.starts_with('2') && i > 0 && !c[i - 1].is_whitespace() { continue; }
                matched = Some(*op); break;
            }
        }
        if let Some(op) = matched { out.push(Tok::Op(op)); i += op.chars().count(); continue; }
        // word
        let mut segs: Vec<Seg> = Vec::new();
        let mut lit = String::new();
        let flush = |lit: &mut String, segs: &mut Vec<Seg>, q: bool| { if !lit.is_empty() { segs.push(Seg::Lit(core::mem::take(lit), q)); } };
        if ch == '~' {
            let mut j = i + 1; let mut name = String::new();
            while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_' || c[j] == '-') { name.push(c[j]); j += 1; }
            if j >= c.len() || c[j] == '/' || c[j].is_whitespace() { segs.push(Seg::Tilde(name)); i = j; }
        }
        while i < c.len() {
            let ch = c[i];
            if ch.is_whitespace() || "|&;<>()".contains(ch) { break; }
            match ch {
                '\\' => { i += 1; if i < c.len() { flush(&mut lit, &mut segs, false); segs.push(Seg::Lit(c[i].to_string(), true)); i += 1; } }
                '\'' => {
                    flush(&mut lit, &mut segs, false);
                    i += 1; let mut s = String::new();
                    while i < c.len() && c[i] != '\'' { s.push(c[i]); i += 1; }
                    if i >= c.len() { return Err(LexErr::Incomplete); }
                    i += 1; segs.push(Seg::Lit(s, true));
                }
                '"' => {
                    flush(&mut lit, &mut segs, false);
                    i += 1; let mut s = String::new();
                    loop {
                        if i >= c.len() { return Err(LexErr::Incomplete); }
                        match c[i] {
                            '"' => { i += 1; break; }
                            '\\' if i + 1 < c.len() && "\"\\$`\n".contains(c[i + 1]) => { if c[i + 1] != '\n' { s.push(c[i + 1]); } i += 2; }
                            '$' => {
                                if !s.is_empty() { segs.push(Seg::Lit(core::mem::take(&mut s), true)); }
                                let (seg, ni) = lex_dollar(&c, i, true)?; segs.push(seg); i = ni;
                            }
                            x => { s.push(x); i += 1; }
                        }
                    }
                    segs.push(Seg::Lit(s, true));
                }
                '$' => { flush(&mut lit, &mut segs, false); let (seg, ni) = lex_dollar(&c, i, false)?; segs.push(seg); i = ni; }
                _ => { lit.push(ch); i += 1; }
            }
        }
        flush(&mut lit, &mut segs, false);
        if segs.is_empty() { return Err(LexErr::Bad(format!("syntax error near '{}'", c[i]))); }
        out.push(Tok::Word(segs));
    }
    Ok(out)
}

fn lex_dollar(c: &[char], i: usize, q: bool) -> Result<(Seg, usize), LexErr> {
    let mut j = i + 1;
    if j >= c.len() { return Ok((Seg::Lit(String::from("$"), q), j)); }
    if c[j] == '(' {
        let mut depth = 1; j += 1; let mut s = String::new();
        while j < c.len() { if c[j] == '(' { depth += 1; } if c[j] == ')' { depth -= 1; if depth == 0 { break; } } s.push(c[j]); j += 1; }
        if j >= c.len() { return Err(LexErr::Incomplete); }
        return Ok((Seg::Sub(s, q), j + 1));
    }
    if c[j] == '{' {
        j += 1; let mut s = String::new();
        while j < c.len() && c[j] != '}' { s.push(c[j]); j += 1; }
        if j >= c.len() { return Err(LexErr::Incomplete); }
        return Ok((Seg::Var(s, q), j + 1));
    }
    if "?$#!0@*".contains(c[j]) || c[j].is_ascii_digit() { return Ok((Seg::Var(c[j].to_string(), q), j + 1)); }
    let mut s = String::new();
    while j < c.len() && (c[j].is_alphanumeric() || c[j] == '_') { s.push(c[j]); j += 1; }
    if s.is_empty() { return Ok((Seg::Lit(String::from("$"), q), j)); }
    Ok((Seg::Var(s, q), j))
}

// ==================================================================== parser

#[derive(Clone, Debug)]
enum Redir { Out(Vec<Seg>, bool), In(Vec<Seg>), Err(Vec<Seg>), ErrToOut, Both(Vec<Seg>) }

#[derive(Clone, Debug)]
enum Cmd {
    Simple { assigns: Vec<(String, Vec<Seg>)>, words: Vec<Vec<Seg>>, redirs: Vec<Redir> },
    If { conds: Vec<(List, List)>, els: Option<List> },
    For { var: String, items: Option<Vec<Vec<Seg>>>, body: List },
    While { cond: List, body: List, until: bool },
    Group(List, Vec<Redir>),
    Subshell(List),
    Func(String, List),
}

#[derive(Clone, Debug)]
struct Pipeline { cmds: Vec<Cmd>, negate: bool }

#[derive(Clone, Debug)]
struct AndOr { first: Pipeline, rest: Vec<(bool, Pipeline)>, background: bool } // bool: true = &&

type List = Vec<AndOr>;

struct Parser { t: Vec<Tok>, p: usize }

enum PErr { Incomplete, Bad(String) }

impl Parser {
    fn peek(&self) -> Option<&Tok> { self.t.get(self.p) }
    fn is_kw(&self, kw: &str) -> bool { self.peek().and_then(|t| t.plain()).map_or(false, |s| s == kw) }
    fn is_op(&self, op: &str) -> bool { matches!(self.peek(), Some(Tok::Op(o)) if *o == op) }
    fn skip_nl(&mut self) { while matches!(self.peek(), Some(Tok::Newline)) || self.is_op(";") { self.p += 1; } }
    fn expect_kw(&mut self, kw: &str) -> Result<(), PErr> {
        self.skip_nl();
        if self.peek().is_none() { return Err(PErr::Incomplete); }
        if self.is_kw(kw) { self.p += 1; Ok(()) } else { Err(PErr::Bad(format!("syntax error: expected '{}'", kw))) }
    }

    fn list(&mut self, stops: &[&str]) -> Result<List, PErr> {
        let mut l = Vec::new();
        loop {
            self.skip_nl();
            match self.peek() {
                None => break,
                Some(Tok::Op(")")) => break,
                Some(t) => { if let Some(w) = t.plain() { if stops.contains(&w.as_str()) { break; } } }
            }
            if self.is_op("}") { break; }
            let mut ao = self.and_or()?;
            if self.is_op("&") { ao.background = true; self.p += 1; }
            else if self.is_op(";") { self.p += 1; }
            l.push(ao);
        }
        Ok(l)
    }

    fn and_or(&mut self) -> Result<AndOr, PErr> {
        let first = self.pipeline()?;
        let mut rest = Vec::new();
        loop {
            let and = if self.is_op("&&") { true } else if self.is_op("||") { false } else { break };
            self.p += 1;
            while matches!(self.peek(), Some(Tok::Newline)) { self.p += 1; }
            if self.peek().is_none() { return Err(PErr::Incomplete); }
            rest.push((and, self.pipeline()?));
        }
        Ok(AndOr { first, rest, background: false })
    }

    fn pipeline(&mut self) -> Result<Pipeline, PErr> {
        let negate = if self.is_kw("!") { self.p += 1; true } else { false };
        let mut cmds = vec![self.command()?];
        while self.is_op("|") {
            self.p += 1;
            while matches!(self.peek(), Some(Tok::Newline)) { self.p += 1; }
            if self.peek().is_none() { return Err(PErr::Incomplete); }
            cmds.push(self.command()?);
        }
        Ok(Pipeline { cmds, negate })
    }

    fn redirs(&mut self, out: &mut Vec<Redir>) -> Result<bool, PErr> {
        let op = match self.peek() { Some(Tok::Op(o)) => *o, _ => return Ok(false) };
        if !matches!(op, ">" | ">>" | "<" | "2>" | "2>&1" | "&>") { return Ok(false); }
        self.p += 1;
        if op == "2>&1" { out.push(Redir::ErrToOut); return Ok(true); }
        let target = match self.peek() { Some(Tok::Word(w)) => w.clone(), None => return Err(PErr::Incomplete), _ => return Err(PErr::Bad(String::from("syntax error near redirection"))) };
        self.p += 1;
        out.push(match op { ">" => Redir::Out(target, false), ">>" => Redir::Out(target, true), "<" => Redir::In(target), "2>" => Redir::Err(target), _ => Redir::Both(target) });
        Ok(true)
    }

    fn command(&mut self) -> Result<Cmd, PErr> {
        if self.peek().is_none() { return Err(PErr::Incomplete); }
        if self.is_kw("if") {
            self.p += 1;
            let mut conds = Vec::new();
            let c = self.list(&["then"])?; self.expect_kw("then")?;
            let b = self.list(&["elif", "else", "fi"])?;
            conds.push((c, b));
            let mut els = None;
            loop {
                self.skip_nl();
                if self.peek().is_none() { return Err(PErr::Incomplete); }
                if self.is_kw("elif") { self.p += 1; let c = self.list(&["then"])?; self.expect_kw("then")?; let b = self.list(&["elif", "else", "fi"])?; conds.push((c, b)); }
                else if self.is_kw("else") { self.p += 1; els = Some(self.list(&["fi"])?); }
                else { self.expect_kw("fi")?; break; }
            }
            return Ok(Cmd::If { conds, els });
        }
        if self.is_kw("for") {
            self.p += 1;
            let var = self.peek().and_then(|t| t.plain()).ok_or(PErr::Incomplete)?; self.p += 1;
            let mut items = None;
            if self.is_kw("in") {
                self.p += 1;
                let mut v = Vec::new();
                while let Some(Tok::Word(w)) = self.peek() { v.push(w.clone()); self.p += 1; }
                items = Some(v);
            }
            self.expect_kw("do")?;
            let body = self.list(&["done"])?; self.expect_kw("done")?;
            return Ok(Cmd::For { var, items, body });
        }
        if self.is_kw("while") || self.is_kw("until") {
            let until = self.is_kw("until"); self.p += 1;
            let cond = self.list(&["do"])?; self.expect_kw("do")?;
            let body = self.list(&["done"])?; self.expect_kw("done")?;
            return Ok(Cmd::While { cond, body, until });
        }
        if self.is_kw("{") {
            self.p += 1;
            let body = self.list(&["}"])?;
            self.expect_kw("}")?;
            let mut r = Vec::new(); while self.redirs(&mut r)? {}
            return Ok(Cmd::Group(body, r));
        }
        if self.is_op("(") {
            self.p += 1;
            let body = self.list(&[])?;
            if self.peek().is_none() { return Err(PErr::Incomplete); }
            if !self.is_op(")") { return Err(PErr::Bad(String::from("syntax error: expected ')'"))); }
            self.p += 1;
            return Ok(Cmd::Subshell(body));
        }
        // function definition: name() { ... }
        if let (Some(name), Some(Tok::Op("(")), Some(Tok::Op(")"))) = (self.peek().and_then(|t| t.plain()), self.t.get(self.p + 1), self.t.get(self.p + 2)) {
            self.p += 3;
            self.skip_nl();
            let body = match self.command()? { Cmd::Group(b, _) => b, other => vec![AndOr { first: Pipeline { cmds: vec![other], negate: false }, rest: vec![], background: false }] };
            return Ok(Cmd::Func(name, body));
        }
        let mut assigns = Vec::new();
        let mut words = Vec::new();
        let mut redirs = Vec::new();
        loop {
            if self.redirs(&mut redirs)? { continue; }
            match self.peek() {
                Some(Tok::Word(w)) => {
                    let w = w.clone();
                    if words.is_empty() {
                        if let Some(Seg::Lit(s, false)) = w.first() {
                            if let Some(eq) = s.find('=') {
                                let name = &s[..eq];
                                if !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_') {
                                    let mut val = w.clone();
                                    val[0] = Seg::Lit(String::from(&s[eq + 1..]), false);
                                    assigns.push((String::from(name), val));
                                    self.p += 1;
                                    continue;
                                }
                            }
                        }
                    }
                    words.push(w); self.p += 1;
                }
                _ => break,
            }
        }
        if words.is_empty() && assigns.is_empty() && redirs.is_empty() {
            return match self.peek() { None => Err(PErr::Incomplete), Some(t) => Err(PErr::Bad(format!("syntax error near unexpected token '{}'", match t { Tok::Op(o) => o, _ => "newline" }))) };
        }
        Ok(Cmd::Simple { assigns, words, redirs })
    }
}

fn parse(src: &str) -> Result<List, PErr> {
    let toks = match lex(src) { Ok(t) => t, Err(LexErr::Incomplete) => return Err(PErr::Incomplete), Err(LexErr::Bad(s)) => return Err(PErr::Bad(s)) };
    let mut p = Parser { t: toks, p: 0 };
    let l = p.list(&[])?;
    if p.p < p.t.len() {
        return Err(match &p.t[p.p] { Tok::Op(o) => PErr::Bad(format!("syntax error near unexpected token '{}'", o)), Tok::Word(_) => PErr::Bad(format!("syntax error near unexpected token '{}'", p.t[p.p].plain().unwrap_or_default())), _ => PErr::Bad(String::from("syntax error")) });
    }
    Ok(l)
}

// ================================================================= shell state

struct Shell {
    vars: BTreeMap<String, String>,
    exported: Vec<String>,
    aliases: BTreeMap<String, String>,
    funcs: BTreeMap<String, List>,
    positional: Vec<String>,
    last: i32,
    history: Vec<String>,
    interactive: bool,
    pgid: i32,
    exit_req: Option<i32>,
    loop_ctl: Option<bool>, // Some(true)=break, Some(false)=continue
}

const BUILTINS: [&str; 27] = ["cd", "pwd", "export", "unset", "exit", "logout", "alias", "unalias", "history", "source", ".", "type", "echo",
    "true", "false", "read", "set", "help", "jobs", "break", "continue", "return", "shift", "eval", "exec", "umask", "test"];

impl Shell {
    fn get(&self, k: &str) -> String {
        match k {
            "?" => return format!("{}", self.last),
            "$" => return format!("{}", sys::getpid()),
            "#" => return format!("{}", self.positional.len().saturating_sub(1)),
            "@" | "*" => return self.positional.iter().skip(1).cloned().collect::<Vec<_>>().join(" "),
            "RANDOM" => { let mut b = [0u8; 2]; if let Ok(f) = fs::File::open("/dev/urandom") { sys::read(f.fd, &mut b); } return format!("{}", u16::from_le_bytes(b) % 32768); }
            "PWD" => return sys::getcwd(),
            "UID" => return format!("{}", sys::getuid()),
            _ => {}
        }
        if let Ok(n) = k.parse::<usize>() { return self.positional.get(n).cloned().unwrap_or_default(); }
        // ${VAR:-default}
        if let Some((name, def)) = k.split_once(":-") { let v = self.get(name); return if v.is_empty() { def.to_string() } else { v }; }
        if let Some(name) = k.strip_prefix('#') { return format!("{}", self.get(name).chars().count()); }
        self.vars.get(k).cloned().unwrap_or_default()
    }
    fn set(&mut self, k: &str, v: &str) {
        self.vars.insert(k.to_string(), v.to_string());
        if self.exported.iter().any(|e| e == k) { env::set_var(k, v); }
    }
    fn export(&mut self, k: &str) {
        if !self.exported.iter().any(|e| e == k) { self.exported.push(k.to_string()); }
        let v = self.vars.get(k).cloned().unwrap_or_default();
        env::set_var(k, &v);
    }
    fn envp(&self) -> Vec<String> { self.exported.iter().map(|k| format!("{}={}", k, self.vars.get(k).cloned().unwrap_or_default())).collect() }

    // -------------------------------------------------------------- expansion
    fn command_subst(&mut self, src: &str) -> String {
        let Ok((r, w)) = sys::pipe() else { return String::new() };
        tnu::io::flush();
        let pid = sys::fork();
        if pid == 0 {
            sys::close(r); sys::dup2(w, 1); sys::close(w);
            self.interactive = false;
            let code = self.run_str(src);
            tnu::io::flush();
            sys::exit(code);
        }
        sys::close(w);
        let out = tnu::io::Reader::new(r).read_all();
        sys::close(r);
        let mut st = 0; sys::wait4(pid as i32, &mut st, 0);
        self.last = process::exit_code(st);
        String::from_utf8_lossy(&out).trim_end_matches('\n').to_string()
    }

    /// Expand a word into fields (word splitting + globbing on unquoted parts).
    fn expand(&mut self, w: &[Seg]) -> Vec<String> {
        let mut fields: Vec<String> = vec![String::new()];
        let mut glob = false;
        let mut any_quoted = false;
        for s in w {
            match s {
                Seg::Lit(t, q) => { if !q && (t.contains('*') || t.contains('?') || t.contains('[')) { glob = true; } if *q { any_quoted = true; } fields.last_mut().unwrap().push_str(t); }
                Seg::Tilde(user) => {
                    let home = if user.is_empty() { self.get("HOME") } else { tnu::users::by_name(user).map(|u| u.home).unwrap_or(format!("~{}", user)) };
                    fields.last_mut().unwrap().push_str(&home);
                }
                Seg::Var(n, q) | Seg::Sub(n, q) => {
                    let v = if let Seg::Var(..) = s { self.get(n) } else { self.command_subst(n) };
                    if *q { any_quoted = true; fields.last_mut().unwrap().push_str(&v); }
                    else {
                        let mut parts = v.split_whitespace();
                        if let Some(p) = parts.next() { fields.last_mut().unwrap().push_str(p); }
                        for p in parts { fields.push(p.to_string()); }
                    }
                }
            }
        }
        if fields.len() == 1 && fields[0].is_empty() && !any_quoted { return Vec::new(); }
        if glob {
            let mut out = Vec::new();
            for f in fields { let g = glob_expand(&f); if g.is_empty() { out.push(f); } else { out.extend(g); } }
            return out;
        }
        fields
    }
    fn expand_one(&mut self, w: &[Seg]) -> String { self.expand(w).join(" ") }

    // -------------------------------------------------------------- execution
    fn run_str(&mut self, src: &str) -> i32 {
        match parse(src) {
            Ok(l) => self.run_list(&l),
            Err(PErr::Incomplete) => { eprintln!("tsh: syntax error: unexpected end of input"); 2 }
            Err(PErr::Bad(e)) => { eprintln!("tsh: {}", e); 2 }
        }
    }

    fn run_list(&mut self, l: &List) -> i32 {
        for ao in l {
            if self.exit_req.is_some() || self.loop_ctl.is_some() { break; }
            if ao.background {
                tnu::io::flush();
                let pid = sys::fork();
                if pid == 0 { sys::setpgid(0, 0); self.interactive = false; let c = self.run_andor(ao); tnu::io::flush(); sys::exit(c); }
                if self.interactive { println!("[bg] {}", pid); }
                self.set("!", &format!("{}", pid));
                self.last = 0;
                continue;
            }
            self.last = self.run_andor(ao);
        }
        self.last
    }

    fn run_andor(&mut self, ao: &AndOr) -> i32 {
        let mut st = self.run_pipeline(&ao.first);
        for (and, p) in &ao.rest {
            if self.exit_req.is_some() { break; }
            if (*and && st == 0) || (!*and && st != 0) { st = self.run_pipeline(p); }
        }
        st
    }

    fn run_pipeline(&mut self, p: &Pipeline) -> i32 {
        let st = if p.cmds.len() == 1 { self.run_cmd(&p.cmds[0], true) } else { self.run_multi(&p.cmds) };
        self.last = if p.negate { (st == 0) as i32 } else { st };
        self.last
    }

    fn run_multi(&mut self, cmds: &[Cmd]) -> i32 {
        let mut pids = Vec::new();
        let mut prev_r: i32 = -1;
        let mut pgid = 0;
        tnu::io::flush();
        for (i, c) in cmds.iter().enumerate() {
            let last = i + 1 == cmds.len();
            let (r, w) = if last { (-1, -1) } else { match sys::pipe() { Ok(x) => x, Err(_) => { eprintln!("tsh: pipe failed"); return 1; } } };
            let pid = sys::fork();
            if pid == 0 {
                sys::setpgid(0, if pgid == 0 { 0 } else { pgid });
                if prev_r >= 0 { sys::dup2(prev_r, 0); sys::close(prev_r); }
                if w >= 0 { sys::dup2(w, 1); sys::close(w); sys::close(r); }
                self.interactive = false;
                let code = self.run_cmd(c, false);
                tnu::io::flush();
                sys::exit(code);
            }
            if pgid == 0 { pgid = pid as i32; }
            sys::setpgid(pid as i32, pgid);
            pids.push(pid as i32);
            if prev_r >= 0 { sys::close(prev_r); }
            if w >= 0 { sys::close(w); }
            prev_r = r;
        }
        if self.interactive { term::set_foreground(pgid); }
        let mut code = 0;
        for (i, pid) in pids.iter().enumerate() { let c = process::wait(*pid); if i + 1 == pids.len() { code = c; } }
        if self.interactive { term::set_foreground(self.pgid); term::cooked(); }
        code
    }

    fn apply_redirs(&mut self, redirs: &[Redir]) -> Result<Vec<(i32, i32)>, i32> {
        // returns saved (fd, backup) pairs for in-process restore
        let mut saved = Vec::new();
        for r in redirs {
            let (fd, target) = match r {
                Redir::Out(w, app) => {
                    let p = self.expand_one(w);
                    let flags = sys::O_WRONLY | sys::O_CREAT | if *app { sys::O_APPEND } else { sys::O_TRUNC };
                    (1, sys::open(&p, flags, 0o644)).into_named(p)
                }
                Redir::Both(w) => { let p = self.expand_one(w); (1, sys::open(&p, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o644)).into_named(p) }
                Redir::Err(w) => { let p = self.expand_one(w); (2, sys::open(&p, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o644)).into_named(p) }
                Redir::In(w) => { let p = self.expand_one(w); (0, sys::open(&p, sys::O_RDONLY, 0)).into_named(p) }
                Redir::ErrToOut => { tnu::io::flush(); saved.push((2, sys::dup(2) as i32)); sys::dup2(1, 2); continue; }
            };
            let (fd, opened, name) = (fd, target.0, target.1);
            if opened < 0 { eprintln!("tsh: {}: {}", name, sys::strerror(opened)); return Err(1); }
            tnu::io::flush();
            saved.push((fd, sys::dup(fd) as i32));
            sys::dup2(opened as i32, fd);
            if matches!(r, Redir::Both(_)) { saved.push((2, sys::dup(2) as i32)); sys::dup2(opened as i32, 2); }
            sys::close(opened as i32);
        }
        Ok(saved)
    }

    fn restore(&self, saved: Vec<(i32, i32)>) {
        tnu::io::flush();
        for (fd, b) in saved.into_iter().rev() { if b >= 0 { sys::dup2(b, fd); sys::close(b); } }
    }

    fn run_cmd(&mut self, c: &Cmd, fork_external: bool) -> i32 {
        match c {
            Cmd::If { conds, els } => {
                for (cond, body) in conds { if self.run_list(cond) == 0 { return self.run_list(body); } }
                if let Some(e) = els { return self.run_list(e); }
                0
            }
            Cmd::For { var, items, body } => {
                let list: Vec<String> = match items { Some(ws) => { let mut v = Vec::new(); for w in ws { v.extend(self.expand(w)); } v } None => self.positional.iter().skip(1).cloned().collect() };
                let mut st = 0;
                for it in list {
                    self.set(var, &it);
                    st = self.run_list(body);
                    if let Some(brk) = self.loop_ctl.take() { if brk { break; } }
                    if self.exit_req.is_some() { break; }
                }
                st
            }
            Cmd::While { cond, body, until } => {
                let mut st = 0;
                loop {
                    let c = self.run_list(cond);
                    if (c == 0) == *until { break; }
                    st = self.run_list(body);
                    if let Some(brk) = self.loop_ctl.take() { if brk { break; } }
                    if self.exit_req.is_some() { break; }
                }
                st
            }
            Cmd::Group(body, redirs) => {
                let saved = match self.apply_redirs(redirs) { Ok(s) => s, Err(e) => return e };
                let st = self.run_list(body);
                self.restore(saved);
                st
            }
            Cmd::Subshell(body) => {
                tnu::io::flush();
                let pid = sys::fork();
                if pid == 0 { self.interactive = false; let c = self.run_list(body); tnu::io::flush(); sys::exit(c); }
                process::wait(pid as i32)
            }
            Cmd::Func(name, body) => { self.funcs.insert(name.clone(), body.clone()); 0 }
            Cmd::Simple { assigns, words, redirs } => self.run_simple(assigns, words, redirs, fork_external),
        }
    }

    fn run_simple(&mut self, assigns: &[(String, Vec<Seg>)], words: &[Vec<Seg>], redirs: &[Redir], fork_external: bool) -> i32 {
        let mut argv: Vec<String> = Vec::new();
        for w in words { argv.extend(self.expand(w)); }
        // alias expansion (first word, one level)
        if let Some(first) = argv.first() {
            if let Some(a) = self.aliases.get(first).cloned() {
                let mut rest: Vec<String> = argv.drain(1..).collect();
                argv = a.split_whitespace().map(String::from).collect();
                argv.append(&mut rest);
            }
        }
        let vals: Vec<(String, String)> = assigns.iter().map(|(k, v)| { let x = self.expand_one(v); (k.clone(), x) }).collect();
        if argv.is_empty() {
            for (k, v) in vals { self.set(&k, &v); }
            if !redirs.is_empty() { if let Ok(s) = self.apply_redirs(redirs) { self.restore(s); } }
            return 0;
        }
        let name = argv[0].clone();
        if let Some(body) = self.funcs.get(&name).cloned() {
            let saved = match self.apply_redirs(redirs) { Ok(s) => s, Err(e) => return e };
            let old = core::mem::replace(&mut self.positional, argv.clone());
            let st = self.run_list(&body);
            self.positional = old;
            self.restore(saved);
            return st;
        }
        if BUILTINS.contains(&name.as_str()) && name != "test" {
            let saved = match self.apply_redirs(redirs) { Ok(s) => s, Err(e) => return e };
            let st = self.builtin(&argv);
            self.restore(saved);
            return st;
        }
        let Some(path) = process::find_in_path(&name) else {
            eprintln!("tsh: {}: command not found", name);
            return 127;
        };
        let mut envp = self.envp();
        for (k, v) in &vals { envp.retain(|e| !e.starts_with(&format!("{}=", k))); envp.push(format!("{}={}", k, v)); }
        let args: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        if !fork_external {
            if self.apply_redirs(redirs).is_err() { return 1; }
            tnu::io::flush();
            let r = sys::execve(&path, &args, &envp);
            eprintln!("tsh: {}: {}", name, sys::strerror(r));
            return 126;
        }
        tnu::io::flush();
        let pid = sys::fork();
        if pid == 0 {
            sys::setpgid(0, 0);
            if self.interactive { term::set_foreground(sys::getpid()); }
            if self.apply_redirs(redirs).is_err() { sys::exit(1); }
            tnu::io::flush();
            let r = sys::execve(&path, &args, &envp);
            eprintln!("tsh: {}: {}", name, sys::strerror(r));
            sys::exit(126);
        }
        if pid < 0 { eprintln!("tsh: fork: {}", sys::strerror(pid)); return 1; }
        sys::setpgid(pid as i32, pid as i32);
        if self.interactive { term::set_foreground(pid as i32); }
        let mut st = 0;
        sys::wait4(pid as i32, &mut st, 0);
        if self.interactive { term::set_foreground(self.pgid); term::cooked(); }
        let code = process::exit_code(st);
        if st & 0x7f == 2 && self.interactive { println!(); }
        code
    }

    // --------------------------------------------------------------- builtins
    fn builtin(&mut self, a: &[String]) -> i32 {
        match a[0].as_str() {
            "cd" => {
                let target = match a.get(1).map(|s| s.as_str()) {
                    None => self.get("HOME"),
                    Some("-") => { let o = self.get("OLDPWD"); println!("{}", o); o }
                    Some(p) => p.to_string(),
                };
                let old = sys::getcwd();
                let r = sys::chdir(&target);
                if r < 0 { eprintln!("tsh: cd: {}: {}", target, sys::strerror(r)); return 1; }
                self.set("OLDPWD", &old);
                let pwd = sys::getcwd();
                self.set("PWD", &pwd);
                0
            }
            "pwd" => { println!("{}", sys::getcwd()); 0 }
            "export" => {
                if a.len() == 1 { for k in self.exported.clone() { println!("export {}=\"{}\"", k, self.get(&k)); } return 0; }
                for kv in &a[1..] {
                    if let Some((k, v)) = kv.split_once('=') { self.set(k, v); self.export(k); } else { self.export(kv); }
                }
                0
            }
            "unset" => { for k in &a[1..] { self.vars.remove(k); self.funcs.remove(k); self.exported.retain(|e| e != k); env::remove_var(k); } 0 }
            "exit" | "logout" => { let c = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(self.last); self.exit_req = Some(c); c }
            "return" => { self.loop_ctl = Some(true); a.get(1).and_then(|s| s.parse().ok()).unwrap_or(self.last) }
            "break" => { self.loop_ctl = Some(true); 0 }
            "continue" => { self.loop_ctl = Some(false); 0 }
            "shift" => { let n = a.get(1).and_then(|s| s.parse().ok()).unwrap_or(1usize); for _ in 0..n { if self.positional.len() > 1 { self.positional.remove(1); } } 0 }
            "alias" => {
                if a.len() == 1 { for (k, v) in &self.aliases { println!("alias {}='{}'", k, v); } return 0; }
                for kv in &a[1..] {
                    match kv.split_once('=') {
                        Some((k, v)) => { self.aliases.insert(k.to_string(), v.to_string()); }
                        None => match self.aliases.get(kv) { Some(v) => println!("alias {}='{}'", kv, v), None => { eprintln!("tsh: alias: {}: not found", kv); return 1; } },
                    }
                }
                0
            }
            "unalias" => { for k in &a[1..] { self.aliases.remove(k); } 0 }
            "history" => {
                if a.get(1).map(|s| s.as_str()) == Some("-c") { self.history.clear(); return 0; }
                for (i, h) in self.history.iter().enumerate() { println!("{:5}  {}", i + 1, h); }
                0
            }
            "source" | "." => {
                let Some(f) = a.get(1) else { eprintln!("tsh: source: filename argument required"); return 2 };
                match fs::read_to_string(f) {
                    Ok(s) => { let old = core::mem::replace(&mut self.positional, a[1..].to_vec()); let st = self.run_str(&s); self.positional = old; st }
                    Err(e) => { eprintln!("tsh: {}: {}", f, sys::strerror(e)); 1 }
                }
            }
            "eval" => { let s = a[1..].join(" "); self.run_str(&s) }
            "exec" => {
                if a.len() < 2 { return 0; }
                let Some(p) = process::find_in_path(&a[1]) else { eprintln!("tsh: exec: {}: not found", a[1]); return 127 };
                let args: Vec<&str> = a[1..].iter().map(|s| s.as_str()).collect();
                tnu::io::flush();
                let r = sys::execve(&p, &args, &self.envp());
                eprintln!("tsh: exec: {}", sys::strerror(r)); 126
            }
            "type" => {
                let mut st = 0;
                for n in &a[1..] {
                    if let Some(v) = self.aliases.get(n) { println!("{} is aliased to '{}'", n, v); }
                    else if self.funcs.contains_key(n) { println!("{} is a function", n); }
                    else if BUILTINS.contains(&n.as_str()) { println!("{} is a shell builtin", n); }
                    else if let Some(p) = process::find_in_path(n) { println!("{} is {}", n, p); }
                    else { println!("tsh: type: {}: not found", n); st = 1; }
                }
                st
            }
            "echo" => {
                let mut nl = true; let mut esc = false; let mut i = 1;
                while i < a.len() && a[i].starts_with('-') && a[i].len() > 1 && a[i][1..].chars().all(|c| "neE".contains(c)) {
                    for c in a[i][1..].chars() { match c { 'n' => nl = false, 'e' => esc = true, _ => esc = false } } i += 1;
                }
                let s = a[i..].join(" ");
                print!("{}", if esc { unescape(&s) } else { s });
                if nl { println!(); }
                tnu::io::flush();
                match tnu::io::output_error() { Some(e) => { eprintln!("tsh: echo: write error: {}", sys::strerror(e)); 1 } None => 0 }
            }
            "true" => 0,
            "false" => 1,
            "read" => {
                let mut names: Vec<&String> = Vec::new(); let mut prompt = String::new(); let mut i = 1;
                while i < a.len() { if a[i] == "-p" && i + 1 < a.len() { prompt = a[i + 1].clone(); i += 2; continue; } if a[i] == "-r" { i += 1; continue; } names.push(&a[i]); i += 1; }
                if !prompt.is_empty() { print!("{}", prompt); tnu::io::flush(); }
                let Some(line) = tnu::io::read_line_stdin() else { return 1 };
                if names.is_empty() { self.set("REPLY", &line); return 0; }
                let mut parts = line.split_whitespace();
                for (j, n) in names.iter().enumerate() {
                    let v = if j + 1 == names.len() { parts.clone().collect::<Vec<_>>().join(" ") } else { parts.next().unwrap_or("").to_string() };
                    let n = (*n).clone(); self.set(&n, &v);
                }
                0
            }
            "set" => { for (k, v) in &self.vars { println!("{}={}", k, v); } 0 }
            "umask" => { println!("0022"); 0 }
            "jobs" => { println!("tsh: job control: background jobs run detached (use ps)"); 0 }
            "help" => {
                println!("\x1b[1mtsh\x1b[0m, the FreeTNU shell — bash-like syntax.\n");
                println!("Builtins: {}", BUILTINS.join(" "));
                println!("Syntax:   cmd1 | cmd2, cmd > f, >> f, < f, 2> f, 2>&1, &> f, a && b, a || b, cmd &");
                println!("          VAR=value, $VAR, ${{VAR:-def}}, $(cmd), ~, *, ?, [a-z], 'single', \"double\"");
                println!("          if ..; then ..; elif ..; else ..; fi   for x in ..; do ..; done   while ..; do ..; done");
                println!("          name() {{ ...; }}   ( subshell )   {{ group; }}");
                println!("Keys:     ←/→ Home/End ^A ^E ^U ^K ^W ^L ^C ^D, ↑/↓ history, Tab completion");
                println!("Manual:   man tsh (this shell), man intro (the system), man -k WORD (search the manual)");
                0
            }
            _ => 127,
        }
    }
}

trait Named { fn into_named(self, n: String) -> (i32, (i64, String)); }
impl Named for (i32, i64) { fn into_named(self, n: String) -> (i32, (i64, String)) { (self.0, (self.1, n)) } }

fn unescape(s: &str) -> String {
    let mut o = String::new(); let mut it = s.chars();
    while let Some(c) = it.next() {
        if c != '\\' { o.push(c); continue; }
        match it.next() { Some('n') => o.push('\n'), Some('t') => o.push('\t'), Some('e') => o.push('\x1b'), Some('\\') => o.push('\\'), Some('a') => o.push('\x07'), Some('r') => o.push('\r'), Some('0') => o.push('\0'), Some(x) => { o.push('\\'); o.push(x); } None => o.push('\\') }
    }
    o
}

fn glob_expand(pat: &str) -> Vec<String> {
    let abs = pat.starts_with('/');
    let parts: Vec<&str> = pat.split('/').filter(|p| !p.is_empty()).collect();
    let mut cur: Vec<String> = vec![if abs { String::from("/") } else { String::new() }];
    for (i, part) in parts.iter().enumerate() {
        let last = i + 1 == parts.len();
        let mut next = Vec::new();
        for base in &cur {
            let dir = if base.is_empty() { String::from(".") } else { base.clone() };
            if part.contains('*') || part.contains('?') || part.contains('[') {
                if let Ok(mut es) = fs::read_dir(&dir) {
                    es.sort_by(|a, b| a.name.cmp(&b.name));
                    for e in es {
                        if e.name.starts_with('.') && !part.starts_with('.') { continue; }
                        if util::glob_match(part, &e.name) && (last || e.is_dir()) { next.push(join_glob(base, &e.name)); }
                    }
                }
            } else { let p = join_glob(base, part); if last || fs::exists(&p) { next.push(p); } }
        }
        cur = next;
    }
    cur.retain(|p| fs::exists(p));
    cur
}
fn join_glob(base: &str, n: &str) -> String { if base.is_empty() { n.to_string() } else if base.ends_with('/') { format!("{}{}", base, n) } else { format!("{}/{}", base, n) } }

// ============================================================== line editor

fn prompt(sh: &Shell) -> String {
    let ps1 = sh.vars.get("PS1").cloned().unwrap_or_else(|| String::from("\\[\\e[1;32m\\]\\u@\\h\\[\\e[0m\\]:\\[\\e[1;34m\\]\\w\\[\\e[0m\\]\\$ "));
    let user = sh.get("USER");
    let host = sys::uname().nodename;
    let mut cwd = sys::getcwd();
    let home = sh.get("HOME");
    if !home.is_empty() && home != "/" && cwd.starts_with(&home) { cwd = format!("~{}", &cwd[home.len()..]); }
    let mut o = String::new(); let mut it = ps1.chars();
    while let Some(c) = it.next() {
        if c != '\\' { o.push(c); continue; }
        match it.next() {
            Some('u') => o.push_str(&user), Some('h') => o.push_str(host.split('.').next().unwrap_or("")), Some('H') => o.push_str(&host), Some('w') => o.push_str(&cwd),
            Some('W') => o.push_str(fs::basename(&cwd)), Some('$') => o.push(if sys::geteuid() == 0 { '#' } else { '$' }),
            Some('e') => o.push('\x1b'), Some('n') => o.push('\n'), Some('[') | Some(']') => {},
            Some('t') => { let t = tnu::time::localtime(tnu::time::now()).0; o.push_str(&format!("{:02}:{:02}:{:02}", t.hour, t.min, t.sec)); }
            Some('?') => o.push_str(&format!("{}", sh.last)),
            Some(x) => { o.push('\\'); o.push(x); } None => {}
        }
    }
    o
}

fn visible_len(s: &str) -> usize {
    let mut n = 0; let mut esc = false;
    for c in s.chars() { if esc { if c.is_ascii_alphabetic() { esc = false; } continue; } if c == '\x1b' { esc = true; continue; } if c == '\n' { n = 0; continue; } n += 1; }
    n
}

fn complete(sh: &Shell, line: &[char], cur: usize) -> (usize, Vec<String>) {
    let before: String = line[..cur].iter().collect();
    let start = before.rfind(|c: char| c.is_whitespace() || "|;&<>".contains(c)).map(|i| i + 1).unwrap_or(0);
    let word = &before[start..];
    let first = before[..start].trim().is_empty() || before[..start].trim_end().ends_with(|c: char| "|;&".contains(c));
    let mut cands: Vec<String> = Vec::new();
    if first && !word.contains('/') {
        for b in BUILTINS.iter() { if b.starts_with(word) { cands.push(b.to_string()); } }
        for k in sh.aliases.keys() { if k.starts_with(word) { cands.push(k.clone()); } }
        for k in sh.funcs.keys() { if k.starts_with(word) { cands.push(k.clone()); } }
        for dir in sh.get("PATH").split(':') {
            if let Ok(es) = fs::read_dir(dir) { for e in es { if e.name.starts_with(word) { cands.push(e.name); } } }
        }
    } else {
        let (dir, prefix) = match word.rfind('/') { Some(i) => (&word[..=i], &word[i + 1..]), None => ("", word) };
        let real = if dir.is_empty() { String::from(".") } else if let Some(r) = dir.strip_prefix("~/") { format!("{}/{}", sh.get("HOME"), r) } else { dir.to_string() };
        if let Ok(es) = fs::read_dir(&real) {
            for e in es {
                if !e.name.starts_with(prefix) || (e.name.starts_with('.') && !prefix.starts_with('.')) { continue; }
                let full = fs::join(&real, &e.name);
                let isd = fs::is_dir(&full);
                cands.push(format!("{}{}{}", dir, e.name, if isd { "/" } else { "" }));
            }
        }
    }
    cands.sort(); cands.dedup();
    (start, cands)
}

fn read_line(sh: &mut Shell, keys: &mut Keys, ps: &str) -> Option<String> {
    let old = term::raw();
    let (cols, _) = term::size();
    let mut line: Vec<char> = Vec::new();
    let mut cur = 0usize;
    let mut hidx = sh.history.len();
    let mut saved = String::new();
    let plen = visible_len(ps);
    let mut last_row = 0usize;
    // Redraw without ever blanking the line first: write the prompt and the
    // text over the old ones, then clear what is left after them. Clearing
    // first made the prompt flicker on every key.
    fn redraw(line: &[char], cur: usize, ps: &str, plen: usize, cols: usize, last_row: &mut usize) {
        let cols = cols.max(1);
        let s: String = line.iter().collect();
        let mut o = String::from("\x1b[?25l");
        if *last_row > 0 { o.push_str(&format!("\x1b[{}A", *last_row)); }
        o.push('\r');
        o.push_str(ps); o.push_str(&s);
        o.push_str("\x1b[J");
        let end = plen + line.len();
        let pos = plen + cur;
        let end_row = if end > 0 && end % cols == 0 { end / cols - 1 } else { end / cols };
        let (pr, pc) = (pos / cols, pos % cols);
        let pr = pr.min(end_row);
        if end_row > pr { o.push_str(&format!("\x1b[{}A", end_row - pr)); }
        o.push('\r');
        if pc > 0 { o.push_str(&format!("\x1b[{}C", pc)); }
        o.push_str("\x1b[?25h");
        *last_row = pr;
        print!("{}", o); tnu::io::flush();
    }
    // Cursor movement only: no text is rewritten.
    fn move_cursor(from: usize, to: usize, plen: usize, cols: usize, len: usize, last_row: &mut usize) {
        let cols = cols.max(1);
        let end = plen + len;
        let end_row = if end > 0 && end % cols == 0 { end / cols - 1 } else { end / cols };
        let _ = from;
        let fr = *last_row;
        let (tr, tc) = (((plen + to) / cols).min(end_row), (plen + to) % cols);
        let mut o = String::new();
        if tr < fr { o.push_str(&format!("\x1b[{}A", fr - tr)); }
        if tr > fr { o.push_str(&format!("\x1b[{}B", tr - fr)); }
        o.push('\r');
        if tc > 0 { o.push_str(&format!("\x1b[{}C", tc)); }
        *last_row = tr;
        print!("{}", o); tnu::io::flush();
    }
    print!("{}", ps); tnu::io::flush();
    let result;
    loop {
        let k = keys.next();
        match k {
            Key::Eof => { result = None; break; }
            Key::Enter => { let s: String = line.iter().collect(); cur = line.len(); redraw(&line, cur, ps, plen, cols, &mut last_row); println!(); result = Some(s); break; }
            Key::Ctrl(b'd') => { if line.is_empty() { println!(); result = None; break; } if cur < line.len() { line.remove(cur); } }
            Key::Ctrl(b'c') => {
                // one write: "^C", newline and the new prompt together
                let e = plen + line.len();
                let end_row = if e > 0 && e % cols.max(1) == 0 { e / cols.max(1) - 1 } else { e / cols.max(1) };
                let down = end_row.saturating_sub(last_row);
                let mv = if down > 0 { format!("\x1b[{}B", down) } else { String::new() };
                let col = e % cols.max(1);
                let right = if col > 0 { format!("\x1b[{}C", col) } else { String::new() };
                print!("{}\r{}^C\r\n{}", mv, right, ps);
                tnu::io::flush();
                line.clear(); cur = 0; sh.last = 130; last_row = 0;
                continue;
            }
            Key::Char(c) => {
                line.insert(cur, c); cur += 1;
                // fast path: typing at the end of a line that does not wrap
                if cur == line.len() && (plen + cur) % cols.max(1) != 0 && (plen + cur) / cols.max(1) == last_row {
                    print!("{}", c); tnu::io::flush(); continue;
                }
            }
            Key::Backspace => { if cur > 0 { cur -= 1; line.remove(cur); } }
            Key::Delete => { if cur < line.len() { line.remove(cur); } }
            Key::Left | Key::Ctrl(b'b') | Key::Right | Key::Ctrl(b'f') | Key::Home | Key::Ctrl(b'a') | Key::End | Key::Ctrl(b'e') => {
                let to = match k {
                    Key::Left | Key::Ctrl(b'b') => cur.saturating_sub(1),
                    Key::Right | Key::Ctrl(b'f') => (cur + 1).min(line.len()),
                    Key::Home | Key::Ctrl(b'a') => 0,
                    _ => line.len(),
                };
                if to != cur { move_cursor(cur, to, plen, cols, line.len(), &mut last_row); cur = to; }
                continue;
            }
            Key::Ctrl(b'u') => { line.drain(..cur); cur = 0; }
            Key::Ctrl(b'k') => { line.truncate(cur); }
            Key::Ctrl(b'w') => { let mut i = cur; while i > 0 && line[i - 1] == ' ' { i -= 1; } while i > 0 && line[i - 1] != ' ' { i -= 1; } line.drain(i..cur); cur = i; }
            Key::Ctrl(b'l') => { print!("\x1b[2J\x1b[H"); last_row = 0; }
            Key::Up => { if hidx > 0 { if hidx == sh.history.len() { saved = line.iter().collect(); } hidx -= 1; line = sh.history[hidx].chars().collect(); cur = line.len(); } }
            Key::Down => { if hidx < sh.history.len() { hidx += 1; line = if hidx == sh.history.len() { saved.chars().collect() } else { sh.history[hidx].chars().collect() }; cur = line.len(); } }
            Key::Tab => {
                let (start, cands) = complete(sh, &line, cur);
                if cands.len() == 1 {
                    let mut rep: Vec<char> = cands[0].chars().collect();
                    if !cands[0].ends_with('/') { rep.push(' '); }
                    line.splice(start..cur, rep.iter().cloned());
                    cur = start + rep.len();
                } else if cands.len() > 1 {
                    // longest common prefix
                    let mut lcp: Vec<char> = cands[0].chars().collect();
                    for c in &cands[1..] { let cc: Vec<char> = c.chars().collect(); let n = lcp.iter().zip(cc.iter()).take_while(|(a, b)| a == b).count(); lcp.truncate(n); }
                    if lcp.len() > cur - start { line.splice(start..cur, lcp.iter().cloned()); cur = start + lcp.len(); }
                    else {
                        println!();
                        let w = cands.iter().map(|c| c.chars().count()).max().unwrap_or(1) + 2;
                        let per = (cols / w).max(1);
                        for (i, c) in cands.iter().take(200).enumerate() { print!("{:<w$}", fs::basename(c).to_string() + if c.ends_with('/') { "/" } else { "" }, w = w); if (i + 1) % per == 0 { println!(); } }
                        if cands.len() % per != 0 { println!(); }
                        last_row = 0;
                        redraw(&line, cur, ps, plen, cols, &mut last_row);
                        continue;
                    }
                }
            }
            _ => continue,
        }
        redraw(&line, cur, ps, plen, cols, &mut last_row);
    }
    term::set_mode(old);
    result
}

// ===================================================================== main

fn main() -> i32 {
    let args = env::args();
    let login = args.first().map_or(false, |a| a.starts_with('-'));
    let mut sh = Shell {
        vars: BTreeMap::new(), exported: Vec::new(), aliases: BTreeMap::new(), funcs: BTreeMap::new(),
        positional: args.clone(), last: 0, history: Vec::new(), interactive: false, pgid: sys::getpgid(), exit_req: None, loop_ctl: None,
    };
    for kv in env::vars() { if let Some((k, v)) = kv.split_once('=') { sh.vars.insert(k.to_string(), v.to_string()); sh.exported.push(k.to_string()); } }
    if !sh.vars.contains_key("PATH") { sh.set("PATH", "/bin:/sbin:/usr/bin:/usr/sbin:/Applications/.bin"); sh.export("PATH"); }
    if !sh.vars.contains_key("HOME") { let h = tnu::users::by_uid(sys::getuid()).map(|u| u.home).unwrap_or(String::from("/")); sh.set("HOME", &h); sh.export("HOME"); }
    if !sh.vars.contains_key("USER") { let u = tnu::users::name_of(sys::getuid()); sh.set("USER", &u); sh.export("USER"); }
    sh.set("SHELL", "/bin/tsh"); sh.export("SHELL");
    sh.set("TSH_VERSION", "0.1.0");

    // tsh -c "command" / tsh script.sh
    let mut i = 1;
    while i < args.len() {
        if args[i] == "-c" {
            let cmd = args.get(i + 1).cloned().unwrap_or_default();
            sh.positional = args[i + 1..].to_vec();
            let c = sh.run_str(&cmd);
            tnu::io::flush();
            return sh.exit_req.unwrap_or(c);
        } else if !args[i].starts_with('-') {
            match fs::read_to_string(&args[i]) {
                Ok(src) => { sh.positional = args[i..].to_vec(); let c = sh.run_str(&src); tnu::io::flush(); return sh.exit_req.unwrap_or(c); }
                Err(e) => { eprintln!("tsh: {}: {}", args[i], sys::strerror(e)); return 127; }
            }
        }
        i += 1;
    }

    sh.interactive = tnu::io::is_tty(0);
    if !sh.interactive {
        let src = String::from_utf8_lossy(&tnu::io::Reader::new(0).read_all()).into_owned();
        let c = sh.run_str(&src);
        return sh.exit_req.unwrap_or(c);
    }
    sys::setpgid(0, 0);
    sh.pgid = sys::getpgid();
    term::set_foreground(sh.pgid);

    if login || true {
        if let Ok(s) = fs::read_to_string("/etc/profile") { sh.run_str(&s); }
    }
    let home = sh.get("HOME");
    let rc = fs::join(&home, ".tshrc");
    if let Ok(s) = fs::read_to_string(&rc) { sh.run_str(&s); }
    let histfile = fs::join(&home, ".tsh_history");
    if let Ok(h) = fs::read_to_string(&histfile) { sh.history = h.lines().map(String::from).collect(); }

    let mut keys = Keys::new();
    loop {
        if let Some(c) = sh.exit_req { save_history(&sh, &histfile); return c; }
        term::cooked();
        let ps = prompt(&sh);
        let Some(mut line) = read_line(&mut sh, &mut keys, &ps) else { println!("logout"); save_history(&sh, &histfile); return sh.last; };
        // continuation lines for incomplete input
        loop {
            match parse(&line) {
                Err(PErr::Incomplete) => {
                    let ps2 = sh.vars.get("PS2").cloned().unwrap_or(String::from("> "));
                    match read_line(&mut sh, &mut keys, &ps2) { Some(more) => { line.push('\n'); line.push_str(&more); } None => break }
                }
                _ => break,
            }
        }
        let t = line.trim();
        if t.is_empty() { continue; }
        // history expansion: !! and !n
        let line = if t == "!!" { match sh.history.last() { Some(h) => { println!("{}", h); h.clone() } None => continue } }
            else if let Some(n) = t.strip_prefix('!').and_then(|n| n.parse::<usize>().ok()) { match sh.history.get(n.wrapping_sub(1)) { Some(h) => { println!("{}", h); h.clone() } None => { eprintln!("tsh: !{}: event not found", n); continue } } }
            else { line };
        if sh.history.last().map(|h| h != &line).unwrap_or(true) { sh.history.push(line.clone()); if sh.history.len() > 1000 { sh.history.remove(0); } }
        sh.run_str(&line);
        sh.loop_ctl = None;
        tnu::io::flush();
    }
}

fn save_history(sh: &Shell, path: &str) {
    let mut s = String::new();
    for h in sh.history.iter().rev().take(500).collect::<Vec<_>>().into_iter().rev() { if !h.contains('\n') { s.push_str(h); s.push('\n'); } }
    let _ = fs::write(path, s.as_bytes());
}
