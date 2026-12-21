//! A small backtracking regular expression engine for grep, pgrep and
//! friends: POSIX extended syntax (ERE) or basic syntax (BRE, where `\|`,
//! `\(`, `\)`, `\+`, `\?` and `\{` are the operators).
//!
//! Supported: literals, `.`, bracket expressions (`[a-z]`, `[^...]`,
//! `[[:alpha:]]` classes), `^`, `$`, `*`, `+`, `?`, `{m,n}`, alternation,
//! groups, `\w \W \s \S \d \D \b`, and case-insensitive matching.
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
enum Node {
    Char(char),
    Any,
    Class(Vec<(char, char)>, bool),
    Start,
    End,
    WordB,
    Group(Box<Node>),
    Alt(Vec<Node>),
    Seq(Vec<Node>),
    Rep(Box<Node>, usize, usize),
}

pub struct Regex { root: Node, icase: bool }

struct P<'a> { s: &'a [char], i: usize, ere: bool }

impl<'a> P<'a> {
    fn peek(&self) -> Option<char> { self.s.get(self.i).copied() }
    fn op(&self, c: char) -> bool {
        // is the next token the operator `c`? (ERE: bare; BRE: backslash-escaped, except * ^ $ [ .)
        if self.ere || matches!(c, '*' | '[' | '.' | '^' | '$') { self.peek() == Some(c) }
        else { self.peek() == Some('\\') && self.s.get(self.i + 1) == Some(&c) }
    }
    fn eat_op(&mut self, c: char) -> bool {
        if !self.op(c) { return false; }
        self.i += if self.ere || matches!(c, '*' | '[' | '.' | '^' | '$') { 1 } else { 2 };
        true
    }
    fn alt(&mut self) -> Result<Node, String> {
        let mut v = alloc::vec![self.seq()?];
        while self.eat_op('|') { v.push(self.seq()?); }
        Ok(if v.len() == 1 { v.pop().unwrap() } else { Node::Alt(v) })
    }
    fn seq(&mut self) -> Result<Node, String> {
        let mut v = Vec::new();
        while self.i < self.s.len() && !self.op('|') && !self.op(')') {
            let atom = self.atom(v.is_empty())?;
            let atom = self.postfix(atom)?;
            v.push(atom);
        }
        Ok(Node::Seq(v))
    }
    fn postfix(&mut self, mut a: Node) -> Result<Node, String> {
        loop {
            if self.eat_op('*') { a = Node::Rep(Box::new(a), 0, usize::MAX); }
            else if self.eat_op('+') { a = Node::Rep(Box::new(a), 1, usize::MAX); }
            else if self.eat_op('?') { a = Node::Rep(Box::new(a), 0, 1); }
            else if self.op('{') {
                let save = self.i;
                self.eat_op('{');
                let num = |p: &mut P| { let st = p.i; while p.peek().map_or(false, |c| c.is_ascii_digit()) { p.i += 1; } p.s[st..p.i].iter().collect::<String>().parse::<usize>().ok() };
                let lo = num(self);
                let hi = if self.peek() == Some(',') { self.i += 1; num(self).unwrap_or(usize::MAX) } else { lo.unwrap_or(0) };
                if lo.is_none() || !self.eat_op('}') { self.i = save; return Ok(a); }
                a = Node::Rep(Box::new(a), lo.unwrap(), hi);
            } else { return Ok(a); }
        }
    }
    fn atom(&mut self, first: bool) -> Result<Node, String> {
        if self.eat_op('(') {
            let n = self.alt()?;
            if !self.eat_op(')') { return Err(String::from("unmatched (")); }
            return Ok(Node::Group(Box::new(n)));
        }
        let c = self.peek().unwrap();
        self.i += 1;
        Ok(match c {
            '.' => Node::Any,
            '^' if first || self.ere => Node::Start,
            '$' if self.ere || self.i == self.s.len() || self.op('|') || self.op(')') => Node::End,
            '[' => self.bracket()?,
            '\\' => {
                let e = self.peek().ok_or_else(|| String::from("trailing backslash"))?;
                self.i += 1;
                let d = alloc::vec![('0', '9')];
                let w = alloc::vec![('a', 'z'), ('A', 'Z'), ('0', '9'), ('_', '_')];
                let sp = alloc::vec![(' ', ' '), ('\t', '\r')];
                match e {
                    'd' => Node::Class(d, false), 'D' => Node::Class(d, true),
                    'w' => Node::Class(w, false), 'W' => Node::Class(w, true),
                    's' => Node::Class(sp, false), 'S' => Node::Class(sp, true),
                    'b' => Node::WordB,
                    'n' => Node::Char('\n'), 't' => Node::Char('\t'),
                    x => Node::Char(x),
                }
            }
            '*' if first => Node::Char('*'),
            x => Node::Char(x),
        })
    }
    fn bracket(&mut self) -> Result<Node, String> {
        let mut neg = false;
        if self.peek() == Some('^') { neg = true; self.i += 1; }
        let mut v = Vec::new();
        let mut first = true;
        loop {
            let c = self.peek().ok_or_else(|| String::from("unmatched ["))?;
            if c == ']' && !first { self.i += 1; break; }
            first = false;
            if c == '[' && self.s.get(self.i + 1) == Some(&':') {
                let rest: String = self.s[self.i + 2..].iter().collect();
                if let Some(end) = rest.find(":]") {
                    let name = &rest[..end];
                    self.i += 2 + end + 2;
                    let r: &[(char, char)] = match name {
                        "alpha" => &[('a', 'z'), ('A', 'Z')], "digit" => &[('0', '9')], "alnum" => &[('a', 'z'), ('A', 'Z'), ('0', '9')],
                        "upper" => &[('A', 'Z')], "lower" => &[('a', 'z')], "space" => &[(' ', ' '), ('\t', '\r')], "blank" => &[(' ', ' '), ('\t', '\t')],
                        "xdigit" => &[('0', '9'), ('a', 'f'), ('A', 'F')], "punct" => &[('!', '/'), (':', '@'), ('[', '`'), ('{', '~')],
                        "print" => &[(' ', '~')], "graph" => &[('!', '~')], "cntrl" => &[('\0', '\x1f'), ('\x7f', '\x7f')],
                        _ => return Err(alloc::format!("unknown class [:{}:]", name)),
                    };
                    v.extend_from_slice(r);
                    continue;
                }
            }
            self.i += 1;
            if self.peek() == Some('-') && self.s.get(self.i + 1).map_or(false, |x| *x != ']') {
                let hi = self.s[self.i + 1];
                self.i += 2;
                v.push((c, hi));
            } else { v.push((c, c)); }
        }
        Ok(Node::Class(v, neg))
    }
}

fn lower(c: char) -> char { c.to_lowercase().next().unwrap_or(c) }
fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

impl Regex {
    pub fn new(pat: &str, extended: bool, icase: bool) -> Result<Regex, String> {
        let chars: Vec<char> = pat.chars().collect();
        let mut p = P { s: &chars, i: 0, ere: extended };
        let root = p.alt()?;
        if p.i < chars.len() { return Err(String::from("unmatched )")); }
        Ok(Regex { root, icase })
    }

    /// The first match in `text`: (start, end) in char indices.
    pub fn find_chars(&self, t: &[char]) -> Option<(usize, usize)> {
        for s in 0..=t.len() {
            let mut end = None;
            self.m(&self.root, t, s, &mut |e| { end = Some(e); true });
            if let Some(e) = end { return Some((s, e)); }
        }
        None
    }

    pub fn is_match(&self, text: &str) -> bool {
        let t: Vec<char> = text.chars().collect();
        self.find_chars(&t).is_some()
    }

    /// Does the whole of `text` match?
    pub fn full_match(&self, text: &str) -> bool {
        let t: Vec<char> = text.chars().collect();
        let n = t.len();
        self.m(&self.root, &t, 0, &mut |e| e == n)
    }

    fn ceq(&self, a: char, b: char) -> bool { if self.icase { lower(a) == lower(b) } else { a == b } }

    fn in_class(&self, r: &[(char, char)], neg: bool, c: char) -> bool {
        let hit = |c: char| r.iter().any(|(lo, hi)| *lo <= c && c <= *hi);
        let h = hit(c) || (self.icase && (hit(lower(c)) || c.to_uppercase().next().map_or(false, hit)));
        h != neg
    }

    /// Match `n` at `i`; `k` gets each possible end and says whether to stop.
    fn m(&self, n: &Node, t: &[char], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        match n {
            Node::Char(c) => i < t.len() && self.ceq(t[i], *c) && k(i + 1),
            Node::Any => i < t.len() && t[i] != '\n' && k(i + 1),
            Node::Class(r, neg) => i < t.len() && self.in_class(r, *neg, t[i]) && k(i + 1),
            Node::Start => i == 0 && k(i),
            Node::End => i == t.len() && k(i),
            Node::WordB => {
                let a = i > 0 && is_word(t[i - 1]);
                let b = i < t.len() && is_word(t[i]);
                a != b && k(i)
            }
            Node::Group(g) => self.m(g, t, i, k),
            Node::Alt(v) => v.iter().any(|x| self.m(x, t, i, k)),
            Node::Seq(v) => self.seq(v, 0, t, i, k),
            Node::Rep(x, lo, hi) => self.rep(x, *lo, *hi, 0, t, i, k),
        }
    }

    fn seq(&self, v: &[Node], j: usize, t: &[char], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        if j == v.len() { return k(i); }
        self.m(&v[j], t, i, &mut |e| self.seq(v, j + 1, t, e, k))
    }

    /// Greedy repetition: try one more first, then stop here.
    fn rep(&self, x: &Node, lo: usize, hi: usize, count: usize, t: &[char], i: usize, k: &mut dyn FnMut(usize) -> bool) -> bool {
        if count < hi && self.m(x, t, i, &mut |e| e != i && self.rep(x, lo, hi, count + 1, t, e, k)) { return true; }
        count >= lo && k(i)
    }
}
