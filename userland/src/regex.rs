//! Regular expressions for sh, grep, sed, awk and friends: POSIX extended
//! syntax (ERE) or basic syntax (BRE, where `\|`, `\(`, `\)`, `\+`, `\?` and
//! `\{` are the operators), the leftmost longest match, groups.
//!
//! Supported: literals, `.`, bracket expressions with classes, `^`, `$`, `*`,
//! `+`, `?`, `{m,n}`, alternation, groups, back references, `\w \W \s \S \d
//! \D \b \B \< \>`, case-insensitive matching.
//!
//! A pattern becomes a small program; all its paths advance together over the
//! text, so the time is at most pattern x text. Back references cannot be done
//! that way: those patterns are tried path by path, with a limit on the work.
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
enum Node {
    Char(char), Any, Class(Vec<(char, char)>, bool),
    Start, End, WordB, NotWordB, WordStart, WordEnd,
    Back(usize), Group(Box<Node>, usize), Alt(Vec<Node>), Seq(Vec<Node>), Rep(Box<Node>, usize, usize),
}

#[derive(Clone, Debug)]
enum I { Char(char), Any, Class(Vec<(char, char)>, bool), Start, End, WordB, NotWordB, WordStart, WordEnd, Back(usize), Split(usize, usize), Jmp(usize), Save(usize), /// loops: where this round began; a round that took nothing ends them
    Mark(usize), Moved(usize), Match }

pub struct Regex { prog: Vec<I>, icase: bool, groups: usize, marks: usize, back: bool, first: Option<Vec<(char, char)>>, /// the pattern is this text and nothing else
    literal: Option<Vec<char>> }
pub type Caps = Vec<Option<(usize, usize)>>;

struct P<'a> { s: &'a [char], i: usize, ere: bool, groups: usize, depth: u32 }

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
        while self.i < self.s.len() && !self.op('|') && !(self.op(')') && self.depth > 0) {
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
            self.groups += 1;
            self.depth += 1;
            if self.depth > 100 { return Err(String::from("groups nested too deeply")); }
            let g = self.groups;
            let n = self.alt()?;
            if !self.eat_op(')') { return Err(String::from("unmatched (")); }
            self.depth -= 1;
            return Ok(Node::Group(Box::new(n), g));
        }
        let c = self.peek().unwrap();
        self.i += 1;
        Ok(match c {
            '.' => Node::Any,
            '^' if first || self.ere => Node::Start,
            '$' if self.ere || self.i == self.s.len() || self.op('|') || self.op(')') || self.peek() == Some('\n') => Node::End,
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
                    'b' => Node::WordB, 'B' => Node::NotWordB, '<' => Node::WordStart, '>' => Node::WordEnd,
                    '1'..='9' => { let g = e as usize - '0' as usize; if g > self.groups { return Err(String::from("no such group")); } Node::Back(g) }
                    'n' => Node::Char('\n'), 't' => Node::Char('\t'), 'r' => Node::Char('\r'), 'f' => Node::Char('\x0c'), 'v' => Node::Char('\x0b'), 'a' => Node::Char('\x07'),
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
            // awk and sed write \n, \t, \/ and \] in brackets too
            let c = if c == '\\' { match self.peek() { Some('n') => { self.i += 1; '\n' } Some('t') => { self.i += 1; '\t' } Some(x @ ('\\' | '/' | ']' | '"')) if x != ']' || self.s[self.i + 1..].contains(&']') => { self.i += 1; x } _ => c } } else { c };
            if self.peek() == Some('-') && self.s.get(self.i + 1).map_or(false, |x| *x != ']') {
                let hi = self.s[self.i + 1];
                self.i += 2;
                v.push((c, hi));
            } else { v.push((c, c)); }
        }
        Ok(Node::Class(v, neg))
    }
}

fn lower(c: char) -> char { if c.is_ascii() { c.to_ascii_lowercase() } else { c.to_lowercase().next().unwrap_or(c) } }
fn is_word(c: char) -> bool { c.is_alphanumeric() || c == '_' }

impl Regex {
    pub fn new(pat: &str, extended: bool, icase: bool) -> Result<Regex, String> {
        let chars: Vec<char> = pat.chars().collect();
        let mut p = P { s: &chars, i: 0, ere: extended, groups: 0, depth: 0 };
        let root = p.alt()?;
        if p.i < chars.len() { return Err(String::from("unmatched )")); }
        let mut r = Regex { prog: Vec::new(), icase, groups: p.groups, marks: 0, back: false, first: None, literal: None };
        r.emit(&root)?;
        r.prog.push(I::Match);
        let mut set = Vec::new();
        if r.starts(0, &mut set, &mut alloc::vec![false; r.prog.len()]) { r.first = Some(set); }
        if !icase && r.prog.len() > 1 { r.literal = r.prog[..r.prog.len() - 1].iter().map(|i| if let I::Char(c) = i { Some(*c) } else { None }).collect(); }
        Ok(r)
    }
    pub fn groups(&self) -> usize { self.groups }

    fn emit(&mut self, n: &Node) -> Result<(), String> {
        if self.prog.len() > 60000 { return Err(String::from("expression too big")); }
        match n {
            Node::Char(c) => self.prog.push(I::Char(if self.icase { lower(*c) } else { *c })),
            Node::Any => self.prog.push(I::Any),
            Node::Class(v, neg) => self.prog.push(I::Class(v.clone(), *neg)),
            Node::Start => self.prog.push(I::Start), Node::End => self.prog.push(I::End),
            Node::WordB => self.prog.push(I::WordB), Node::NotWordB => self.prog.push(I::NotWordB),
            Node::WordStart => self.prog.push(I::WordStart), Node::WordEnd => self.prog.push(I::WordEnd),
            Node::Back(g) => { self.back = true; self.prog.push(I::Back(*g)); }
            Node::Group(x, g) => { self.prog.push(I::Save(2 * g)); self.emit(x)?; self.prog.push(I::Save(2 * g + 1)); }
            Node::Seq(v) => for x in v { self.emit(x)?; },
            Node::Alt(v) => {
                let mut ends = Vec::new();
                for (k, x) in v.iter().enumerate() {
                    if k + 1 == v.len() { self.emit(x)?; break; }
                    let s = self.prog.len();
                    self.prog.push(I::Match);
                    self.emit(x)?;
                    ends.push(self.prog.len());
                    self.prog.push(I::Match);
                    self.prog[s] = I::Split(s + 1, self.prog.len());
                }
                for e in ends { self.prog[e] = I::Jmp(self.prog.len()); }
            }
            Node::Rep(x, lo, hi) => {
                for _ in 0..*lo { self.emit(x)?; }
                if *hi == usize::MAX {
                    let m = self.marks;
                    self.marks += 1;
                    let s = self.prog.len();
                    self.prog.push(I::Match);
                    self.prog.push(I::Mark(m));
                    self.emit(x)?;
                    self.prog.push(I::Moved(m));
                    self.prog.push(I::Jmp(s));
                    self.prog[s] = I::Split(s + 1, self.prog.len());
                } else {
                    let mut splits = Vec::new();
                    for _ in *lo..*hi { splits.push(self.prog.len()); self.prog.push(I::Match); self.emit(x)?; }
                    for s in splits { self.prog[s] = I::Split(s + 1, self.prog.len()); }
                }
            }
        }
        Ok(())
    }

    /// The characters a match can begin with; false if that says nothing.
    fn starts(&self, pc: usize, set: &mut Vec<(char, char)>, seen: &mut [bool]) -> bool {
        if core::mem::replace(&mut seen[pc], true) { return true; }
        match &self.prog[pc] {
            I::Char(c) => { set.push((*c, *c)); true }
            I::Class(v, false) if !self.icase => { set.extend_from_slice(v); true }
            I::Split(a, b) => self.starts(*a, set, seen) && self.starts(*b, set, seen),
            I::Jmp(a) => self.starts(*a, set, seen),
            I::Save(_) | I::Mark(_) | I::Moved(_) => self.starts(pc + 1, set, seen),
            _ => false,
        }
    }

    fn ch(&self, c: char) -> char { if self.icase { lower(c) } else { c } }
    fn takes(&self, i: &I, c: char) -> bool {
        match i {
            I::Char(x) => *x == self.ch(c),
            I::Any => true,
            I::Class(r, neg) => {
                let hit = |c: char| r.iter().any(|(lo, hi)| *lo <= c && c <= *hi);
                (hit(c) || (self.icase && (hit(lower(c)) || c.to_uppercase().next().map_or(false, hit)))) != *neg
            }
            _ => false,
        }
    }
    fn holds(&self, i: &I, t: &[char], p: usize) -> bool {
        let (a, b) = (p > 0 && is_word(t[p - 1]), p < t.len() && is_word(t[p]));
        match i { I::Start => p == 0, I::End => p == t.len(), I::WordB => a != b, I::NotWordB => a == b, I::WordStart => !a && b, _ => a && !b }
    }

    /// The leftmost longest match that begins at `from` or later (`^` is still
    /// the start of `t`): the whole match, then the groups.
    pub fn captures(&self, t: &[char], from: usize) -> Option<Caps> { self.run(t, from, 2 * (self.groups + 1), false, false) }

    fn run(&self, t: &[char], from: usize, slots: usize, any: bool, anchored: bool) -> Option<Caps> {
        if from > t.len() { return None; }
        if let (Some(l), false) = (&self.literal, anchored) {
            let n = l.len();
            if t.len() < n { return None; }
            return (from..=t.len() - n).find(|i| t[*i] == l[0] && t[*i..*i + n] == l[..]).map(|i| alloc::vec![Some((i, i + n))]);
        }
        if self.back { return (from..=if anchored { from } else { t.len() }).find_map(|s| self.track(t, s)); }
        const NONE: usize = usize::MAX;
        // a thread: its place in the program and its slots
        struct Threads { pcs: Vec<usize>, caps: Vec<usize>, mark: Vec<usize> }
        let new = || Threads { pcs: Vec::new(), caps: Vec::new(), mark: alloc::vec![NONE; self.prog.len()] };
        let (mut now, mut next) = (new(), new());
        let mut stack: Vec<(usize, usize, usize)> = Vec::new();
        let mut cur = alloc::vec![NONE; slots];
        // follow the jumps from pc; `cur` holds the slots, put back on the way out
        let add = |l: &mut Threads, pc: usize, p: usize, cur: &mut Vec<usize>, stack: &mut Vec<(usize, usize, usize)>| {
            stack.push((pc, NONE, 0));
            while let Some((pc, slot, old)) = stack.pop() {
                if slot != NONE { cur[slot] = old; continue; }
                if l.mark[pc] == p { continue; }
                l.mark[pc] = p;
                match &self.prog[pc] {
                    I::Jmp(a) => stack.push((*a, NONE, 0)),
                    I::Split(a, b) => { stack.push((*b, NONE, 0)); stack.push((*a, NONE, 0)); }
                    I::Save(s) => { if *s < slots { stack.push((0, *s, cur[*s])); cur[*s] = p; } stack.push((pc + 1, NONE, 0)); }
                    I::Mark(_) | I::Moved(_) => stack.push((pc + 1, NONE, 0)),
                    i @ (I::Start | I::End | I::WordB | I::NotWordB | I::WordStart | I::WordEnd) => if self.holds(i, t, p) { stack.push((pc + 1, NONE, 0)); },
                    _ => { l.pcs.push(pc); l.caps.extend_from_slice(cur); }
                }
            }
        };
        let mut best: Option<Vec<usize>> = None;
        let mut p = from;
        loop {
            if best.is_none() && (p == from || !anchored) {
                if now.pcs.is_empty() && !anchored {
                    if let Some(f) = &self.first { while p < t.len() && !f.iter().any(|(a, b)| { let c = self.ch(t[p]); *a <= c && c <= *b }) { p += 1; } if p == t.len() { return None; } }
                }
                cur.fill(NONE);
                cur[0] = p;
                add(&mut now, 0, p, &mut cur, &mut stack);
            }
            if now.pcs.is_empty() && (best.is_some() || p >= t.len() || anchored) { break; }
            next.pcs.clear();
            next.caps.clear();
            for k in 0..now.pcs.len() {
                let c = &now.caps[k * slots..(k + 1) * slots];
                if best.as_ref().is_some_and(|b| b[0] < c[0]) { break; } // those after began later
                let i = &self.prog[now.pcs[k]];
                if let I::Match = i {
                    if best.as_ref().map_or(true, |b| c[0] < b[0] || p > b[1]) { let mut c = c.to_vec(); c[1] = p; best = Some(c); if any { return Some(Vec::new()); } }
                } else if p < t.len() && self.takes(i, t[p]) {
                    cur.copy_from_slice(c);
                    add(&mut next, now.pcs[k] + 1, p + 1, &mut cur, &mut stack);
                }
            }
            if p >= t.len() { break; }
            core::mem::swap(&mut now, &mut next);
            p += 1;
        }
        best.map(|b| b.chunks(2).map(|c| if c[0] == NONE || c[1] == NONE { None } else { Some((c[0], c[1])) }).collect())
    }

    /// Back references: one path at a time, the last choice first.
    fn track(&self, t: &[char], s: usize) -> Option<Caps> {
        let n = 2 * (self.groups + 1);
        let mut v = alloc::vec![usize::MAX; n + self.marks];
        let mut todo = alloc::vec![(0usize, s, usize::MAX, 0usize)];
        let mut work = 0;
        while let Some((mut pc, mut p, slot, old)) = todo.pop() {
            if slot != usize::MAX { v[slot] = old; continue; }
            loop {
                work += 1;
                if work > 5_000_000 { return None; }
                match &self.prog[pc] {
                    I::Match => { v[0] = s; v[1] = p; return Some(v[..n].chunks(2).map(|c| if c[0] == usize::MAX || c[1] == usize::MAX { None } else { Some((c[0], c[1])) }).collect()); }
                    I::Jmp(a) => pc = *a,
                    I::Split(a, b) => { todo.push((*b, p, usize::MAX, 0)); pc = *a; }
                    I::Save(k) => { todo.push((0, 0, *k, v[*k])); v[*k] = p; pc += 1; }
                    I::Mark(m) => { todo.push((0, 0, n + m, v[n + m])); v[n + m] = p; pc += 1; }
                    I::Moved(m) => { if v[n + m] == p { break; } pc += 1; }
                    I::Back(g) => {
                        let (a, b) = (v[2 * g], v[2 * g + 1]);
                        if a == usize::MAX || b == usize::MAX || p + b - a > t.len() || !(a..b).all(|k| self.ch(t[k]) == self.ch(t[p + k - a])) { break; }
                        p += b - a;
                        pc += 1;
                    }
                    i @ (I::Char(_) | I::Any | I::Class(..)) => { if p >= t.len() || !self.takes(i, t[p]) { break; } p += 1; pc += 1; }
                    i => { if !self.holds(i, t, p) { break; } pc += 1; }
                }
            }
        }
        None
    }

    /// The first match in `t`: (start, end).
    pub fn find_chars(&self, t: &[char]) -> Option<(usize, usize)> { self.find_from(t, 0) }
    pub fn find_from(&self, t: &[char], from: usize) -> Option<(usize, usize)> { self.run(t, from, 2, false, false)?[0] }
    pub fn is_match(&self, text: &str) -> bool { let t: Vec<char> = text.chars().collect(); self.matches(&t) }
    pub fn matches(&self, t: &[char]) -> bool { self.run(t, 0, 2, true, false).is_some() }
    /// Does the whole of `text` match?
    pub fn full_match(&self, text: &str) -> bool { let t: Vec<char> = text.chars().collect(); self.run(&t, 0, 2, false, true).is_some_and(|c| c[0] == Some((0, t.len()))) }
}
