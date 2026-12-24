//! Manual page formatter: man(7) and mdoc(7) source to text for a terminal.
//!
//! Pure logic, no system calls: the same file is compiled on the build host
//! by tests/man_units.rs and tools/manhost.rs (the page checker). The roff
//! language is implemented as far as manual pages use it: comments, strings,
//! user macros, conditionals, a few requests and simple tbl(1) tables.
//! Output is ASCII; fonts become bold and underline when asked for.
use alloc::borrow::ToOwned;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;

pub const BOLD: u8 = 1;
pub const ITALIC: u8 = 2;
const NBSP: char = '\u{a0}';
/// `\-`: a minus sign, where a line is never broken.
const MINUS: char = '\u{2011}';
/// `\h'-N'`: one column back, into the indentation.
const BACK: char = '\u{8}';
/// Body indentation of man(7) pages and of mdoc(7) pages.
const MAN_INDENT: usize = 7;
const MDOC_INDENT: usize = 5;

#[derive(Clone, Copy, PartialEq)]
struct Cell { c: char, st: u8 }
type Cells = Vec<Cell>;

pub struct Options<'a> {
    /// Line length in columns.
    pub width: usize,
    /// Bold and underline as ANSI escape sequences.
    pub ansi: bool,
    /// What `.Os` without arguments prints ("FreeTNU 0.6.2").
    pub os: &'a str,
}

#[derive(Default)]
pub struct Page {
    pub text: String,
    /// (line, message): unknown macros and structural mistakes.
    pub problems: Vec<(usize, String)>,
    /// (name, section, line) of every `.Xr`.
    pub xrefs: Vec<(String, String, usize)>,
    pub title: String,
    pub section: String,
    pub mdoc: bool,
}

struct Word { cells: Cells, sp: u8 }
struct Tok { s: String, q: bool }

const L_TAG: u8 = 0; const L_BULLET: u8 = 1; const L_DASH: u8 = 2; const L_ENUM: u8 = 3; const L_ITEM: u8 = 4;
const L_OHANG: u8 = 5; const L_INSET: u8 = 6; const L_DIAG: u8 = 7; const L_COLUMN: u8 = 8;
struct List { kind: u8, base: usize, width: usize, compact: bool, n: usize, cols: Vec<usize>, outer: usize }

#[derive(Clone, Copy, PartialEq)]
enum Trap { Font(u8), Heading(usize), Tag }

struct R<'a> {
    opt: &'a Options<'a>,
    out: Vec<Cells>,
    words: Vec<Word>,
    fill: bool,
    /// left margin = base + off; continuation lines of a paragraph get `hang` more
    base: usize, off: usize, hang: usize,
    tag: Option<Cells>, tag_col: usize, tag_gap: usize,
    pend_blank: bool, no_space: bool,
    font: u8, prev_font: u8,
    glue: bool, sentence: bool,
    /// `\c` was seen: the next input line continues the last word
    cont: bool,
    line: usize,
    problems: Vec<(usize, String)>,
    xrefs: Vec<(String, String, usize)>,
    strings: Vec<(String, String)>,
    macros: Vec<(String, Vec<(usize, String)>)>,
    ie: Vec<bool>,
    mdoc: bool,
    title: String, section: String, date: String, source: String, volume: String,
    // man(7)
    prevail: usize, rs: Vec<(usize, usize, usize)>, pd: bool, trap: Option<Trap>, url: String, saved_in: usize,
    // mdoc(7)
    lists: Vec<List>, disps: Vec<(usize, bool)>, name: String, sec: String, sm: bool, head_open: bool,
    refs: Option<Vec<(char, String)>>, bf: Vec<u8>, fo: Option<usize>, seen: u8,
}

fn cells(s: &str, st: u8) -> Cells { s.chars().map(|c| Cell { c, st }).collect() }
fn pad(l: &mut Cells, n: usize) { while l.len() < n { l.push(Cell { c: ' ', st: 0 }); } }
fn is_close_delim(s: &str) -> bool { matches!(s, "." | "," | ":" | ";" | ")" | "]" | "?" | "!") }
fn is_open_delim(s: &str) -> bool { matches!(s, "(" | "[") }

/// Split macro arguments: blanks separate, "double quotes" group, "" inside
/// quotes is one quote. With `tabs` a tab is the column separator `Ta`.
fn split_args(s: &str, tabs: bool) -> Vec<Tok> {
    let cs: Vec<char> = s.chars().collect();
    let mut v = Vec::new();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == ' ' || (cs[i] == '\t' && !tabs) { i += 1; continue; }
        if cs[i] == '\t' { v.push(Tok { s: "Ta".to_string(), q: false }); i += 1; continue; }
        let mut t = String::new();
        if cs[i] == '"' {
            i += 1;
            while i < cs.len() {
                if cs[i] == '"' {
                    if i + 1 < cs.len() && cs[i + 1] == '"' { t.push('"'); i += 2; continue; }
                    i += 1;
                    break;
                }
                t.push(cs[i]); i += 1;
            }
            v.push(Tok { s: t, q: true });
        } else {
            while i < cs.len() && cs[i] != ' ' && cs[i] != '\t' {
                if cs[i] == '\\' && i + 1 < cs.len() { t.push(cs[i]); t.push(cs[i + 1]); i += 2; continue; }
                t.push(cs[i]); i += 1;
            }
            v.push(Tok { s: t, q: false });
        }
    }
    v
}

/// "4", "4n", "4m", "0.5i" as a number of columns.
fn units(s: &str) -> Option<usize> {
    let s = s.trim().trim_start_matches('+');
    let end = s.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(s.len());
    if end == 0 { return None; }
    let (num, unit) = s.split_at(end);
    let mut it = num.splitn(2, '.');
    let ip: usize = it.next().unwrap_or("").parse().unwrap_or(0);
    let fp: usize = it.next().and_then(|f| f.chars().next()).and_then(|c| c.to_digit(10)).unwrap_or(0) as usize;
    let tenths = ip.min(1000) * 10 + fp;
    match unit {
        "" | "n" | "m" | "en" | "em" => Some((tenths + 5) / 10),
        "i" => Some(tenths),
        "c" => Some(tenths * 4 / 10),
        "u" | "p" | "v" | "P" => Some(0),
        _ => None,
    }
}

/// Special characters `\(xx` and `\[name]`, as ASCII.
fn special(n: &str) -> &'static str {
    match n {
        "em" => "--", "en" | "hy" | "mi" | "-" => "-", "pl" => "+", "bu" => "o", "aq" | "cq" | "oq" | "aa" | "fm" => "'",
        "dq" | "lq" | "rq" | "sd" => "\"", "Bq" => ",,", "bq" => ",", "co" => "(C)", "rg" => "(R)", "tm" => "(TM)",
        "ha" | "a^" | "ua" => "^", "ti" | "a~" | "ap" => "~", "rs" => "\\", "ga" => "`", "sl" | "di" | "f/" => "/",
        "ul" | "ru" => "_", "or" | "ba" | "br" | "bv" | "bb" => "|", "ci" => "O", "de" => "o", "dg" => "+", "dd" => "++",
        "ps" => "P", "sc" => "S", "lh" | "<=" | "lA" => "<=", "rh" | "rA" => "=>", "->" => "->", "<-" => "<-", "<>" => "<->",
        "da" => "v", ">=" => ">=", "!=" => "!=", "==" => "==", "=~" | "~=" | "~~" => "~", "+-" => "+-", "mu" => "x",
        "**" => "*", "12" => "1/2", "14" => "1/4", "34" => "3/4", "lB" => "[", "rB" => "]", "lC" => "{", "rC" => "}",
        "la" | "fo" => "<", "ra" | "fc" => ">", "Fo" => "<<", "Fc" => ">>", "at" => "@", "sh" => "#", "Do" => "$",
        "ct" => "c", "Eu" | "eu" => "EUR", "Ye" => "Y", "Po" => "GBP", "Fn" => "f", "ss" => "ss", "ae" => "ae", "AE" => "AE",
        "oe" => "oe", "OE" => "OE", "pc" | "md" => ".", "a\"" => "\"", "eq" => "=", "if" => "infinity", "pi" => "pi",
        "tf" => "therefore", "nb" => "", "ff" => "ff", "fi" => "fi", "fl" => "fl", "Fi" => "ffi", "Fl" => "ffl",
        "cm" => ",", "rl" => "_", "lt" => "<", "gt" => ">", "tq" => "\"", "S1" => "1", "S2" => "2", "S3" => "3",
        "r!" => "!", "r?" => "?", "/L" => "L", "/l" => "l", "/O" => "O", "/o" => "o", "oA" => "A", "oa" => "a",
        "-D" => "D", "Sd" => "d", "TP" => "Th", "Tp" => "th", ".i" => "i", "IJ" => "IJ", "ij" => "ij",
        _ => "",
    }
}

/// Standards named by `.St`.
fn standard(n: &str) -> &'static str {
    match n {
        "-p1003.1-88" => "IEEE Std 1003.1-1988 (\"POSIX.1\")", "-p1003.1-90" => "IEEE Std 1003.1-1990 (\"POSIX.1\")",
        "-p1003.1-96" => "ISO/IEC 9945-1:1996 (\"POSIX.1\")", "-p1003.1-2001" => "IEEE Std 1003.1-2001 (\"POSIX.1\")",
        "-p1003.1-2004" => "IEEE Std 1003.1-2004 (\"POSIX.1\")", "-p1003.1-2008" => "IEEE Std 1003.1-2008 (\"POSIX.1\")",
        "-p1003.1" => "IEEE Std 1003.1 (\"POSIX.1\")", "-p1003.2" => "IEEE Std 1003.2 (\"POSIX.2\")",
        "-p1003.2-92" => "IEEE Std 1003.2-1992 (\"POSIX.2\")", "-p1003.1b-93" => "IEEE Std 1003.1b-1993 (\"POSIX.1b\")",
        "-p1003.1c-95" => "IEEE Std 1003.1c-1995 (\"POSIX.1c\")", "-p1003.1g-2000" => "IEEE Std 1003.1g-2000 (\"POSIX.1g\")",
        "-ansiC" | "-ansiC-89" => "ANSI X3.159-1989 (\"ANSI C89\")", "-isoC" | "-isoC-90" => "ISO/IEC 9899:1990 (\"ISO C90\")",
        "-isoC-99" => "ISO/IEC 9899:1999 (\"ISO C99\")", "-isoC-2011" => "ISO/IEC 9899:2011 (\"ISO C11\")",
        "-xpg3" => "X/Open Portability Guide Issue 3 (\"XPG3\")", "-xpg4" => "X/Open Portability Guide Issue 4 (\"XPG4\")",
        "-xpg4.2" => "X/Open Portability Guide Issue 4, Version 2 (\"XPG4.2\")",
        "-susv1" => "Version 1 of the Single UNIX Specification (\"SUSv1\")",
        "-susv2" => "Version 2 of the Single UNIX Specification (\"SUSv2\")",
        "-susv3" => "Version 3 of the Single UNIX Specification (\"SUSv3\")",
        "-susv4" => "Version 4 of the Single UNIX Specification (\"SUSv4\")",
        "-xbd5" => "X/Open Base Definitions Issue 5 (\"XBD5\")", "-xcu5" => "X/Open Commands and Utilities Issue 5 (\"XCU5\")",
        "-xsh5" => "X/Open System Interfaces and Headers Issue 5 (\"XSH5\")", "-xns5" => "X/Open Networking Services Issue 5 (\"XNS5\")",
        "-ieee754" => "IEEE Std 754-1985", "-ieee1275-94" => "IEEE Std 1275-1994 (\"Open Firmware\")",
        "-iso8802-3" => "ISO 8802-3: 1989", "-iso8601" => "ISO 8601", "-svid4" => "System V Interface Definition, Fourth Edition (\"SVID4\")",
        _ => "",
    }
}

fn volume(section: &str) -> &'static str {
    match section.chars().next() {
        Some('1') => "General Commands Manual", Some('2') => "System Calls Manual", Some('3') => "Library Functions Manual",
        Some('4') => "Device Drivers Manual", Some('5') => "File Formats Manual", Some('6') => "Games Manual",
        Some('7') => "Miscellaneous Information Manual", Some('8') => "System Manager's Manual",
        Some('9') => "Kernel Developer's Manual", _ => "Manual",
    }
}

/// Inline mdoc macros that only choose a font.
fn mdoc_font(m: &str) -> Option<u8> {
    Some(match m {
        "Fl" | "Cm" | "Ic" | "Nm" | "Sy" | "Cd" | "Ms" => BOLD,
        "Ar" | "Pa" | "Em" | "Va" | "Fa" | "Ft" | "Vt" | "Ad" | "Sx" => ITALIC,
        "Li" | "No" | "Ev" | "Dv" | "Er" | "Tn" | "An" | "Ot" | "Fr" | "Mt" => 0,
        _ => return None,
    })
}

/// Enclosures: (opening, closing, kind); kind 0 closes at the end of the
/// line, 1 only opens, 2 only closes.
fn mdoc_enclosure(m: &str) -> Option<(&'static str, &'static str, u8)> {
    Some(match m {
        "Op" | "Bq" => ("[", "]", 0), "Aq" => ("<", ">", 0), "Brq" => ("{", "}", 0), "Dq" | "Qq" => ("\"", "\"", 0),
        "Sq" | "Ql" => ("'", "'", 0), "Pq" => ("(", ")", 0), "En" => ("", "", 0),
        "Oo" | "Bo" => ("[", "", 1), "Ao" => ("<", "", 1), "Bro" => ("{", "", 1), "Do" | "Qo" => ("\"", "", 1),
        "So" => ("'", "", 1), "Po" => ("(", "", 1),
        "Oc" | "Bc" => ("", "]", 2), "Ac" => ("", ">", 2), "Brc" => ("", "}", 2), "Dc" | "Qc" => ("", "\"", 2),
        "Sc" => ("", "'", 2), "Pc" => ("", ")", 2),
        _ => return None,
    })
}

fn mdoc_callable(m: &str) -> bool {
    mdoc_font(m).is_some() || mdoc_enclosure(m).is_some()
        || matches!(m, "Ns" | "Ap" | "Pf" | "Xr" | "Ta" | "Ux" | "Bx" | "Fx" | "Nx" | "Ox" | "Dx" | "Bsx" | "At" | "St" | "Lk"
            | "Fn" | "Fo" | "Fc" | "In" | "Lb" | "Xo" | "Xc" | "Eo" | "Ec" | "Es" | "Tg")
}

/// Width of `-width`/`-offset` arguments.
fn mdoc_width(s: &str, offset: bool) -> usize {
    match s {
        "indent" => return 6, "indent-two" => return 12,
        "left" | "center" | "right" if offset => return 0,
        "Ds" | "Sy" => return 6, "Fl" | "Cm" | "Ic" | "Em" | "Nm" => return 10, "Ar" | "Va" | "Fa" => return 12,
        "Op" => return 14, "Ev" => return 15, "Li" | "Ql" | "Fn" => return 16, "Dv" | "Er" => return 17, "Pa" => return 32,
        _ => {}
    }
    if let Some(n) = units(s) { if s.ends_with(|c: char| c.is_ascii_digit() || c == 'n' || c == 'm') { return n; } }
    // any other string: as wide as it prints
    let mut n = 0;
    let cs: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '\\' && i + 1 < cs.len() {
            match cs[i + 1] { 'f' => { i += 3; continue; } '&' => { i += 2; continue; } _ => { i += 2; n += 1; continue; } }
        }
        n += 1; i += 1;
    }
    n
}

fn name_arg(cs: &[char], i: &mut usize) -> String {
    let mut n = String::new();
    if *i >= cs.len() { return n; }
    match cs[*i] {
        '(' => { *i += 1; for _ in 0..2 { if *i < cs.len() { n.push(cs[*i]); *i += 1; } } }
        '[' => { *i += 1; while *i < cs.len() && cs[*i] != ']' { n.push(cs[*i]); *i += 1; } *i += 1; }
        c => { n.push(c); *i += 1; }
    }
    n
}

fn quoted_arg(cs: &[char], i: &mut usize) -> String {
    let mut n = String::new();
    if *i >= cs.len() { return n; }
    let d = cs[*i];
    *i += 1;
    while *i < cs.len() && cs[*i] != d { n.push(cs[*i]); *i += 1; }
    *i += 1;
    n
}

/// Remove a roff comment (`\"` to the end of the line).
fn strip_comment(l: &str) -> &str {
    let b = l.as_bytes();
    let mut i = 0;
    while i + 1 < b.len() {
        if b[i] == b'\\' {
            if b[i + 1] == b'"' || b[i + 1] == b'#' { return &l[..i]; }
            i += 2;
        } else { i += 1; }
    }
    l
}

/// Source lines with their numbers: continuation lines joined, comments gone.
fn source_lines(src: &str) -> Vec<(usize, String)> {
    let mut v: Vec<(usize, String)> = Vec::new();
    let mut cont = false;
    for (n, raw) in src.split('\n').enumerate() {
        let raw = raw.strip_suffix('\r').unwrap_or(raw);
        let had_comment = strip_comment(raw).len() != raw.len();
        let mut l = strip_comment(raw).to_string();
        if had_comment {
            // a line that was only a comment vanishes
            let t = l.trim_end();
            if t.is_empty() || t == "." || t == "'" { if !cont { continue; } l.clear(); }
            else if t.starts_with('.') || t.starts_with('\'') { l = t.to_string(); }
        }
        let bs = l.bytes().rev().take_while(|&c| c == b'\\').count();
        let more = bs % 2 == 1;
        if more { l.pop(); }
        if cont { if let Some(last) = v.last_mut() { last.1.push_str(&l); } } else { v.push((n + 1, l)); }
        cont = more;
    }
    while v.last().map_or(false, |l| l.1.is_empty()) { v.pop(); }
    v
}

/// True if a text line ends a sentence: `.`, `?` or `!` at its end, also
/// inside closing quotes or brackets when a letter or digit comes before.
fn sentence_end(l: &str) -> bool {
    let (mut enclosed, mut found) = (false, false);
    for c in l.chars().rev() {
        match c {
            '"' | '\'' | ']' | ')' => { if !found { enclosed = true; } }
            '.' | '!' | '?' => found = true,
            _ => return found && (!enclosed || c.is_ascii_alphanumeric()),
        }
    }
    found && !enclosed
}

fn is_control(l: &str) -> bool { l.starts_with('.') || l.starts_with('\'') }

/// Name and arguments of a control line.
fn split_request(l: &str) -> (&str, &str) {
    let s = l[1..].trim_start_matches(|c| c == ' ' || c == '\t');
    let end = s.find(|c: char| c == ' ' || c == '\t' || c == '\\').unwrap_or(s.len());
    let rest = &s[end..];
    (&s[..end], if rest.starts_with('\\') { rest } else { rest.trim_start_matches(|c| c == ' ' || c == '\t') })
}

fn subst_args(l: &str, args: &[String]) -> String {
    if !l.contains("\\$") { return l.to_string(); }
    let cs: Vec<char> = l.chars().collect();
    let mut o = String::new();
    let mut i = 0;
    while i < cs.len() {
        if cs[i] == '\\' && i + 2 < cs.len() + 0 && cs[i + 1] == '$' {
            let c = cs[i + 2];
            if let Some(d) = c.to_digit(10) {
                if d >= 1 { if let Some(a) = args.get(d as usize - 1) { o.push_str(a); } }
                i += 3; continue;
            }
            if c == '*' || c == '@' { o.push_str(&args.join(" ")); i += 3; continue; }
        }
        if cs[i] == '\\' && i + 1 < cs.len() && cs[i + 1] != '$' { o.push(cs[i]); o.push(cs[i + 1]); i += 2; continue; }
        o.push(cs[i]); i += 1;
    }
    o
}

fn braces(l: &str) -> i32 { l.matches("\\{").count() as i32 - l.matches("\\}").count() as i32 }

/// A numeric expression of roff, evaluated left to right.
fn num_expr(s: &str) -> (i64, usize) {
    let b = s.as_bytes();
    let mut i = 0;
    fn term(b: &[u8], i: &mut usize) -> i64 {
        let neg = if *i < b.len() && b[*i] == b'-' { *i += 1; true } else { false };
        let mut v: i64 = 0;
        if *i < b.len() && b[*i] == b'(' {
            *i += 1;
            let (x, n) = num_expr(core::str::from_utf8(&b[*i..]).unwrap_or(""));
            v = x; *i += n;
            if *i < b.len() && b[*i] == b')' { *i += 1; }
        } else {
            while *i < b.len() && (b[*i].is_ascii_digit() || b[*i] == b'.') { if b[*i] != b'.' { v = v.saturating_mul(10).saturating_add((b[*i] - b'0') as i64); } *i += 1; }
            while *i < b.len() && matches!(b[*i], b'n' | b'm' | b'u' | b'v' | b'i' | b'p') { *i += 1; }
        }
        if neg { -v } else { v }
    }
    let mut v = term(b, &mut i);
    while i < b.len() {
        let two = if i + 1 < b.len() { &b[i..i + 2] } else { &b[i..i + 1] };
        let (op, n): (&[u8], usize) = match two { b"<=" | b">=" | b"==" | b"<>" => (two, 2), _ => (&b[i..i + 1], 1) };
        if !matches!(op, b"+" | b"-" | b"*" | b"/" | b"%" | b"<" | b">" | b"=" | b"<=" | b">=" | b"==" | b"<>" | b"&" | b":") { break; }
        i += n;
        let r = term(b, &mut i);
        v = match op {
            b"+" => v.saturating_add(r), b"-" => v.saturating_sub(r), b"*" => v.saturating_mul(r),
            b"/" => if r == 0 { 0 } else { v / r }, b"%" => if r == 0 { 0 } else { v % r },
            b"<" => (v < r) as i64, b">" => (v > r) as i64, b"=" | b"==" => (v == r) as i64, b"<=" => (v <= r) as i64,
            b">=" => (v >= r) as i64, b"<>" => (v != r) as i64, b"&" => (v > 0 && r > 0) as i64, _ => (v > 0 || r > 0) as i64,
        };
    }
    (v, i)
}

impl<'a> R<'a> {
    fn new(opt: &'a Options<'a>) -> Self {
        R {
            opt, out: Vec::new(), words: Vec::new(), fill: true, base: MAN_INDENT, off: 0, hang: 0, tag: None, tag_col: 0, tag_gap: 1,
            pend_blank: false, no_space: true, font: 0, prev_font: 0, glue: false, sentence: false, cont: false, line: 0,
            problems: Vec::new(), xrefs: Vec::new(), strings: Vec::new(), macros: Vec::new(), ie: Vec::new(), mdoc: false,
            title: String::new(), section: String::new(), date: String::new(), source: String::new(), volume: String::new(),
            prevail: MAN_INDENT, rs: Vec::new(), pd: true, trap: None, url: String::new(), saved_in: MAN_INDENT,
            lists: Vec::new(), disps: Vec::new(), name: String::new(), sec: String::new(), sm: true, head_open: false,
            refs: None, bf: Vec::new(), fo: None, seen: 0,
        }
    }

    fn problem(&mut self, m: String) { self.problems.push((self.line, m)); }

    // ------------------------------------------------------------ escapes

    fn set_font(&mut self, n: &str) {
        let f = match n {
            "B" | "3" | "CB" => BOLD, "I" | "2" | "CI" => ITALIC, "BI" | "4" => BOLD | ITALIC,
            "P" | "" => self.prev_font,
            _ => 0,
        };
        self.prev_font = self.font;
        self.font = f;
    }

    fn string(&self, n: &str) -> String {
        if let Some(s) = self.strings.iter().rev().find(|s| s.0 == n) { return s.1.clone(); }
        match n {
            "R" => "(R)", "Tm" => "(TM)", "lq" | "rq" | "q" | "Lq" | "Rq" => "\"", "Aq" => "'", "Ba" => "|", "Pm" => "+-",
            "Le" => "<=", "Ge" => ">=", "Ne" => "!=", "Lt" => "<", "Gt" => ">", "Am" => "&", "Pi" => "pi", "If" => "infinity",
            _ => "",
        }.to_string()
    }

    fn esc(&mut self, s: &str) -> Cells { let mut o = Vec::new(); self.esc_into(s, &mut o, 0); o }

    fn esc_styled(&mut self, s: &str, st: u8) -> Cells {
        let save = (self.font, self.prev_font);
        self.font = st;
        let c = self.esc(s);
        self.font = save.0; self.prev_font = save.1;
        c
    }

    fn esc_into(&mut self, s: &str, out: &mut Cells, depth: usize) {
        let cs: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < cs.len() {
            let c = cs[i];
            i += 1;
            if c != '\\' { out.push(Cell { c, st: self.font }); continue; }
            if i >= cs.len() { break; }
            let e = cs[i];
            i += 1;
            let st = self.font;
            let lit = |out: &mut Cells, t: &str| for c in t.chars() { out.push(Cell { c, st }); };
            match e {
                'f' => { let n = name_arg(&cs, &mut i); self.set_font(&n); }
                '-' => out.push(Cell { c: MINUS, st }),
                'e' | '\\' | 'E' => lit(out, "\\"),
                '&' | ')' | '%' | ':' | '|' | '^' | '/' | ',' | '{' | '}' | 'p' | 'd' | 'u' | 'r' | 'a' | 'z' => {}
                ' ' | '~' | '0' => out.push(Cell { c: NBSP, st }),
                'c' => { self.glue_after(); break; }
                '(' | '[' => {
                    i -= 1;
                    let n = name_arg(&cs, &mut i);
                    self.special_into(&n, out);
                }
                'C' => { let n = quoted_arg(&cs, &mut i); self.special_into(&n, out); }
                '*' => {
                    let n = name_arg(&cs, &mut i);
                    let v = self.string(&n);
                    if depth < 8 { self.esc_into(&v, out, depth + 1); }
                }
                'n' => {
                    if i < cs.len() && (cs[i] == '+' || cs[i] == '-') { i += 1; }
                    name_arg(&cs, &mut i);
                    lit(out, "0");
                }
                's' => {
                    if i < cs.len() && (cs[i] == '+' || cs[i] == '-') { i += 1; }
                    if i < cs.len() {
                        match cs[i] {
                            '(' | '[' => { name_arg(&cs, &mut i); }
                            '\'' => { quoted_arg(&cs, &mut i); }
                            '1' | '2' | '3' if i + 1 < cs.len() && cs[i + 1].is_ascii_digit() => i += 2,
                            c if c.is_ascii_digit() => i += 1,
                            _ => {}
                        }
                    }
                }
                'w' => { quoted_arg(&cs, &mut i); lit(out, "0"); }
                'o' => { let a = quoted_arg(&cs, &mut i); if let Some(c) = a.chars().next() { out.push(Cell { c, st }); } }
                'h' => {
                    // horizontal motion: blanks to the right, BACK to the left
                    let a = quoted_arg(&cs, &mut i);
                    let n = units(a.trim_start_matches(|c| c == '-' || c == '+')).unwrap_or(0).min(40);
                    for _ in 0..n { out.push(Cell { c: if a.starts_with('-') { BACK } else { NBSP }, st: 0 }); }
                }
                'v' | 'l' | 'L' | 'D' | 'b' | 'x' | 'X' | 'Z' | 'A' | 'B' | 'R' | 'S' | 'H' => { quoted_arg(&cs, &mut i); }
                'N' => { let a = quoted_arg(&cs, &mut i); if let Some(c) = a.parse::<u32>().ok().and_then(char::from_u32) { out.push(Cell { c, st }); } }
                'k' | 'm' | 'M' | 'F' | 'g' | 'V' | 'Y' => { name_arg(&cs, &mut i); }
                '$' => { while i < cs.len() && (cs[i].is_ascii_digit() || cs[i] == '*' || cs[i] == '@') { i += 1; } }
                't' => out.push(Cell { c: '\t', st }),
                '"' | '#' => break,
                c => out.push(Cell { c, st }),
            }
        }
    }

    fn special_into(&mut self, n: &str, out: &mut Cells) {
        let st = self.font;
        if let Some(h) = n.strip_prefix('u') {
            if h.len() >= 4 { if let Some(c) = u32::from_str_radix(h, 16).ok().and_then(char::from_u32) { out.push(Cell { c, st }); return; } }
        }
        let s = special(n);
        if !s.is_empty() { for c in s.chars() { out.push(Cell { c, st }); } return; }
        // accented letters: the letter alone
        let cs: Vec<char> = n.chars().collect();
        if cs.len() == 2 && matches!(cs[0], '\'' | '`' | '^' | ':' | '~' | ',' | 'o' | 'v') && cs[1].is_ascii_alphabetic() { out.push(Cell { c: cs[1], st }); }
    }

    fn glue_after(&mut self) { self.cont = true; }

    // ------------------------------------------------------------- output

    fn emit(&mut self, mut l: Cells) {
        if l.iter().any(|c| c.c == BACK) {
            let mut o: Cells = Vec::with_capacity(l.len());
            for c in l { if c.c != BACK { o.push(c); } else if o.last().map_or(false, |x| x.c == ' ' || x.c == NBSP) { o.pop(); } }
            l = o;
        }
        if self.pend_blank && self.out.last().map_or(false, |x| !x.is_empty()) { self.out.push(Vec::new()); }
        self.pend_blank = false;
        self.no_space = false;
        self.out.push(l);
    }

    fn blank(&mut self) {
        if self.pend_blank && self.out.last().map_or(false, |x| x.is_empty()) { self.pend_blank = false; return; }
        self.pend_blank = false;
        if !self.out.is_empty() { self.out.push(Vec::new()); }
    }

    /// Add text to the current paragraph, splitting it into words.
    fn put(&mut self, c: Cells) {
        let mut first = true;
        let mut gap = 0;
        for chunk in c.split(|x| x.c == ' ' || x.c == '\t') {
            if chunk.is_empty() { first = false; gap += 1; continue; }
            if first && self.glue && !self.words.is_empty() {
                self.words.last_mut().unwrap().cells.extend_from_slice(chunk);
            } else {
                // two blanks typed after a full stop stay two
                let sp = if self.words.is_empty() || (first && self.glue) { 0 } else if self.sentence || gap > 0 { 2 } else { 1 };
                self.words.push(Word { cells: chunk.to_vec(), sp });
            }
            self.glue = false;
            self.sentence = false;
            first = false;
            gap = 0;
        }
        if !self.sm && !self.words.is_empty() { self.glue = true; }
    }

    fn put_str(&mut self, s: &str, st: u8) { let c = self.esc_styled(s, st); self.put(c); }

    fn take_words(&mut self) -> Cells {
        let mut c = Vec::new();
        for w in core::mem::take(&mut self.words) {
            if !c.is_empty() { for _ in 0..w.sp.max(1) { c.push(Cell { c: ' ', st: 0 }); } }
            c.extend(w.cells);
        }
        self.glue = false;
        self.sentence = false;
        c
    }

    /// End the paragraph: write out the collected words.
    fn flush(&mut self) {
        let tag = self.tag.take();
        if self.words.is_empty() && tag.is_none() { self.glue = false; self.sentence = false; return; }
        let left = self.base + self.off;
        let width = self.opt.width.max(left + 20);
        let mut line: Cells = Vec::new();
        let mut any = false;
        if let Some(t) = tag {
            let col = self.tag_col.min(left);
            pad(&mut line, col);
            let fits = t.len() + self.tag_gap <= left - col;
            line.extend(t);
            if !fits || self.words.is_empty() { self.emit(core::mem::take(&mut line)); }
        }
        if !self.fill {
            let c = self.take_words();
            if !c.is_empty() { pad(&mut line, left); line.extend(c); self.emit(line); }
            return;
        }
        let mut first = true;
        for w in core::mem::take(&mut self.words) {
            let mut w = w;
            if any && line.len() + w.sp as usize + w.cells.len() > width {
                // a long word may be broken after a hyphen between letters
                let room = width.saturating_sub(line.len() + w.sp as usize);
                let c = &w.cells;
                let at = (1..c.len().saturating_sub(1).min(room)).rev().find(|&k| c[k].c == '-' && c[k].st == 0
                    && c[k - 1].c.is_alphabetic() && c[k + 1].c.is_alphabetic() && k >= 2);
                if let Some(k) = at.filter(|_| c[0].c != '-' && c[0].c != MINUS && !c.iter().any(|x| x.c == '/' || x.c == NBSP)) {
                    let rest = w.cells.split_off(k + 1);
                    for _ in 0..w.sp { line.push(Cell { c: ' ', st: 0 }); }
                    line.extend(w.cells);
                    w = Word { cells: rest, sp: 1 };
                }
                self.emit(core::mem::take(&mut line));
                any = false;
                first = false;
            }
            if !any { pad(&mut line, left + if first { 0 } else { self.hang }); }
            else { for _ in 0..w.sp { line.push(Cell { c: ' ', st: 0 }); } }
            line.extend(w.cells);
            any = true;
        }
        if any { self.emit(line); }
        self.glue = false;
        self.sentence = false;
    }

    fn vspace(&mut self) {
        self.flush();
        if !self.no_space { self.pend_blank = true; }
    }

    fn heading(&mut self, c: Cells, col: usize) {
        self.flush();
        self.pend_blank = true;
        let mut l = Vec::new();
        pad(&mut l, col);
        l.extend(c);
        self.emit(l);
        self.no_space = true;
    }

    fn literal(&mut self, l: &str) {
        if self.tag.is_some() || !self.words.is_empty() { self.flush(); }
        if l.is_empty() { self.blank(); return; }
        let c = self.esc(l);
        let left = self.base + self.off;
        let mut line = Vec::new();
        pad(&mut line, left);
        for x in c {
            if x.c == '\t' { let stop = if self.mdoc { 8 } else { 5 }; loop { line.push(Cell { c: ' ', st: 0 }); if (line.len() - left) % stop == 0 { break; } } }
            else { line.push(x); }
        }
        self.emit(line);
    }

    fn text_line(&mut self, l: &str) {
        if !self.fill && self.trap.is_none() && !self.head_open { self.literal(l); return; }
        if l.trim().is_empty() { self.vspace(); return; }
        let lead = l.len() - l.trim_start_matches(' ').len();
        let mut c = Vec::new();
        if lead > 0 { self.flush(); for _ in 0..lead { c.push(Cell { c: NBSP, st: 0 }); } }
        self.esc_into(l.trim_start_matches(' '), &mut c, 0);
        self.put(c);
        self.sentence = sentence_end(l.trim_end());
    }

    // -------------------------------------------------------- roff level

    fn condition<'s>(&mut self, s: &'s str) -> (bool, &'s str) {
        let s = s.trim_start();
        let (neg, s) = match s.strip_prefix('!') { Some(r) => (true, r), None => (false, s) };
        let Some(c) = s.chars().next() else { return (false, s) };
        let (v, rest): (bool, &str) = match c {
            'n' | 'o' => (true, &s[1..]),
            't' | 'e' | 'v' => (false, &s[1..]),
            'd' | 'r' | 'c' | 'm' | 'F' | 'S' if s[1..].starts_with(' ') || c == 'd' || c == 'r' => {
                let r = s[1..].trim_start();
                let end = r.find(' ').unwrap_or(r.len());
                let n = &r[..end];
                let def = c == 'd' && (self.macros.iter().any(|m| m.0 == n) || self.strings.iter().any(|m| m.0 == n));
                (def, &r[end..])
            }
            '\'' | '"' => {
                let mut it = s[1..].splitn(3, c);
                let (a, b, r) = (it.next().unwrap_or(""), it.next().unwrap_or(""), it.next().unwrap_or(""));
                let (a, b) = (self.esc_plain(a), self.esc_plain(b));
                (a == b, r)
            }
            _ => {
                let end = s.find(' ').unwrap_or(s.len());
                let e = self.esc_plain(&s[..end]);
                (num_expr(&e).0 > 0, &s[end..])
            }
        };
        (v != neg, rest)
    }

    fn esc_plain(&mut self, s: &str) -> String { self.esc_styled(s, 0).iter().map(|c| match c.c { NBSP => ' ', MINUS => '-', x => x }).collect() }

    fn run(&mut self, lines: &[(usize, String)], args: Option<&[String]>, depth: usize) {
        let mut i = 0;
        let mut pending: Option<String> = None;
        loop {
            let mut l = match pending.take() {
                Some(p) => p,
                None => {
                    if i >= lines.len() { break; }
                    if depth == 0 { self.line = lines[i].0; }
                    i += 1;
                    match args { Some(a) => subst_args(&lines[i - 1].1, a), None => lines[i - 1].1.clone() }
                }
            };
            if l.contains("\\}") { l = l.replace("\\}", ""); if l.trim() == "." || l.trim() == "'" { continue; } }
            if self.mdoc && self.fill && l.starts_with(|c| c == ' ' || c == '\t') {
                // mandoc accepts blanks before the control character
                let t = l.trim_start();
                if t.starts_with('.') { let n = split_request(t).0; if matches!(n, "El" | "It" | "Pp" | "Bl" | "Bd" | "Ed" | "Sh" | "Ss") || mdoc_callable(n) { l = t.to_string(); } }
            }
            if !is_control(&l) {
                let trap = self.trap.take();
                if let Some(Trap::Font(f)) = trap { self.font = f; }
                self.text_line(&l);
                if let Some(t) = trap { self.fire(t); }
                if self.cont { self.cont = false; self.glue = true; self.sentence = false; }
                continue;
            }
            let (name, rest) = split_request(&l);
            match name {
                "" | "." => continue,
                "de" | "de1" | "dei" | "am" | "am1" | "ami" | "ig" => {
                    let mut it = rest.split_whitespace();
                    let mname = it.next().unwrap_or("").to_string();
                    let end = if name == "ig" { mname.clone() } else { it.next().unwrap_or("").to_string() };
                    let mut body = Vec::new();
                    while i < lines.len() {
                        let b = &lines[i].1;
                        i += 1;
                        if is_control(b) { let n = split_request(b).0; if n == "." || (!end.is_empty() && n == end) { break; } }
                        body.push((self.line, b.replace("\\\\", "\\")));
                    }
                    if name != "ig" && !mname.is_empty() {
                        if name.starts_with("am") { if let Some(m) = self.macros.iter_mut().find(|m| m.0 == mname) { m.1.extend(body); continue; } }
                        self.macros.retain(|m| m.0 != mname);
                        self.macros.push((mname, body));
                    }
                    continue;
                }
                "if" | "ie" | "el" | "while" => {
                    let (truth, r) = if name == "el" { (!self.ie.pop().unwrap_or(true), rest) } else { self.condition(rest) };
                    if name == "ie" { self.ie.push(truth); }
                    if truth && name != "while" {
                        let r = r.trim_start_matches(|c| c == ' ' || c == '\t');
                        let r = r.strip_prefix("\\{").unwrap_or(r);
                        if !r.trim().is_empty() { pending = Some(r.trim_start_matches(' ').to_string()); }
                    } else {
                        let mut level = braces(r);
                        while level > 0 && i < lines.len() { level += braces(&lines[i].1); i += 1; }
                    }
                    continue;
                }
                "TS" => {
                    let mut body = Vec::new();
                    while i < lines.len() {
                        let b = lines[i].1.clone();
                        i += 1;
                        if b.starts_with(".TE") { break; }
                        body.push(b);
                    }
                    self.table(&body);
                    continue;
                }
                _ => {}
            }
            let (name, rest) = (name.to_string(), rest.to_string());
            if let Some(body) = self.macros.iter().find(|m| m.0 == name).map(|m| m.1.clone()) {
                if depth < 8 {
                    let a: Vec<String> = split_args(&rest, false).into_iter().map(|t| t.s).collect();
                    self.run(&body, Some(&a), depth + 1);
                }
                continue;
            }
            let trap = self.trap.take();
            if let Some(Trap::Font(f)) = trap { self.font = f; }
            let known = self.roff_request(&name, &rest) || if self.mdoc { self.mdoc_request(&name, &rest) } else { self.man_request(&name, &rest) };
            if !known { self.problem(format!("unknown macro .{}", name)); }
            if let Some(t) = trap {
                // requests that produce no text do not use up the trap
                if self.words.is_empty() && matches!(t, Trap::Tag | Trap::Heading(_)) && self.trap.is_none() && matches!(name.as_str(), "PD" | "na" | "ad" | "nh" | "hy" | "ne" | "IX") { self.trap = Some(t); }
                else { self.fire(t); }
            }
            if self.cont { self.cont = false; self.glue = true; self.sentence = false; }
            else if !self.fill && !self.words.is_empty() && self.trap.is_none() && !self.head_open { self.flush(); }
        }
    }

    /// Requests of the roff language itself.
    fn roff_request(&mut self, name: &str, rest: &str) -> bool {
        match name {
            "br" => self.flush(),
            "sp" => {
                self.flush();
                let n = units(rest.split_whitespace().next().unwrap_or("1")).unwrap_or(1);
                if n > 0 { if self.fill { self.pend_blank = true; } else { for _ in 0..n.min(10) { self.blank(); } } }
            }
            "nf" => { self.flush(); self.fill = false; }
            "fi" => { self.flush(); self.fill = true; }
            "ft" => { let n = rest.split_whitespace().next().unwrap_or("P").to_string(); self.set_font(&n); }
            "ds" | "ds1" | "as" | "as1" => {
                let r = rest.trim_start();
                let end = r.find(|c| c == ' ' || c == '\t').unwrap_or(r.len());
                let n = r[..end].to_string();
                let v = r[end..].trim_start_matches(|c| c == ' ' || c == '\t');
                let v = v.strip_prefix('"').unwrap_or(v).to_string();
                if n.is_empty() { return true; }
                if name.starts_with("as") { if let Some(s) = self.strings.iter_mut().find(|s| s.0 == n) { s.1.push_str(&v); return true; } }
                self.strings.retain(|s| s.0 != n);
                self.strings.push((n, v));
            }
            "in" => {
                self.flush();
                let a = rest.split_whitespace().next().unwrap_or("");
                let old = self.base;
                if a.is_empty() { self.base = self.saved_in; }
                else if let Some(n) = a.strip_prefix('+') { self.base += units(n).unwrap_or(0); }
                else if let Some(n) = a.strip_prefix('-') { self.base = self.base.saturating_sub(units(n).unwrap_or(0)); }
                else if let Some(n) = units(a) { self.base = n; }
                self.saved_in = old;
            }
            "ti" | "ce" | "bp" | "rj" => self.flush(),
            "so" | "mso" | "msoquiet" => {}
            "ne" | "na" | "ad" | "hy" | "nh" | "nr" | "rr" | "rm" | "rn" | "als" | "ll" | "ta" | "tr" | "ns" | "rs" | "ps" | "vs"
            | "cs" | "lf" | "mk" | "rt" | "po" | "pl" | "fam" | "color" | "hw" | "hym" | "hla" | "hlm" | "ss" | "cflags" | "char"
            | "eo" | "ec" | "tm" | "nop" | "do" | "cp" | "it" | "fc" | "wh" | "ev" | "evc" | "shift" | "return" | "pc" | "lt"
            | "tl" | "pn" | "bd" | "ul" | "cu" | "os" | "sv" | "af" | "aln" | "hc" | "lg" | "kern" | "tkf" | "uf" | "fp" | "ftr"
            | "fl" | "em" | "blm" | "lsm" | "ab" | "ex" | "nx" | "rchar" | "fzoom" | "gcolor" | "fcolor" | "defcolor" | "warn"
            | "nm" | "nn" | "mc" | "ls" | "hpf" | "hpfa" | "hy0" | "IX" | "ie1" | "T&" | "TE" | "EQ" | "EN" | "PS" | "PE" | "R"
            | "close" | "open" | "opena" | "write" | "writec" | "pso" | "sy" | "pi" | "trf" | "cf" | "length" | "substring"
            | "chop" | "asciify" | "unformat" | "di" | "da" | "box" | "boxa" | "vpt" | "ptr" | "pm" | "pnr" | "tmc" | "tm1"
            | "linetabs" | "nroff" | "troff" | "break" | "continue" | "schar" | "fschar" | "fspecial" | "special" | "sty"
            | "ochar" | "class" | "shc" | "brp" | "pvs" | "sizes" | "cc" | "c2" | "lc" | "tc" | "ecs" | "ecr" | "backtrace"
            | "dt" | "itc" | "ch" | "rnn" | "kern0" | "nh0" => {}
            _ => return false,
        }
        true
    }

    /// A simple tbl(1): columns as wide as their widest cell, the last one filled.
    fn table(&mut self, lines: &[String]) {
        self.flush();
        let mut i = 0;
        let mut tab = '\t';
        if lines.first().map_or(false, |l| l.trim_end().ends_with(';')) {
            if let Some(p) = lines[0].find("tab(") { if let Some(c) = lines[0][p + 4..].chars().next() { tab = c; } }
            i = 1;
        }
        let skip_format = |i: &mut usize| while *i < lines.len() { let done = lines[*i].trim_end().ends_with('.'); *i += 1; if done { break; } };
        skip_format(&mut i);
        let mut rows: Vec<Option<Vec<Cells>>> = Vec::new();
        while i < lines.len() {
            let l = &lines[i];
            i += 1;
            if l.starts_with(".T&") { skip_format(&mut i); continue; }
            if is_control(l) { continue; }
            if l == "_" || l == "=" { rows.push(None); continue; }
            let mut row = Vec::new();
            let mut fields: Vec<String> = l.split(tab).map(|s| s.to_string()).collect();
            let mut k = 0;
            while k < fields.len() {
                if fields[k].trim() == "T{" {
                    let mut text = String::new();
                    let mut tail: Vec<String> = Vec::new();
                    while i < lines.len() {
                        let b = &lines[i];
                        i += 1;
                        if let Some(r) = b.strip_prefix("T}") { tail = r.split(tab).skip(1).map(|s| s.to_string()).collect(); break; }
                        if is_control(b) { continue; }
                        if !text.is_empty() { text.push(' '); }
                        text.push_str(b);
                    }
                    let c = self.esc(&text);
                    row.push(c);
                    fields.truncate(k + 1);
                    fields.extend(tail);
                } else {
                    let f = fields[k].trim().to_string();
                    let c = if f == "_" || f == "=" || f == "\\^" { Vec::new() } else { self.esc(&f) };
                    row.push(c);
                }
                k += 1;
            }
            rows.push(Some(row));
        }
        let ncol = rows.iter().flatten().map(|r| r.len()).max().unwrap_or(0);
        if ncol == 0 { return; }
        let mut w = vec![0usize; ncol];
        for r in rows.iter().flatten() { for (k, c) in r.iter().enumerate() { if k + 1 < ncol || r.len() < ncol { w[k] = w[k].max(c.len()); } } }
        let left = self.base + self.off;
        let lead: usize = w[..ncol - 1].iter().map(|x| x + 2).sum();
        self.pend_blank = !self.no_space;
        for r in rows {
            let Some(r) = r else {
                let mut l = Vec::new();
                pad(&mut l, left);
                let n = (self.opt.width.saturating_sub(left)).min(lead + 20);
                l.extend(cells(&"-".repeat(n), 0));
                self.emit(l);
                continue;
            };
            let mut head: Cells = Vec::new();
            for (k, c) in r.iter().enumerate().take(ncol - 1) {
                let start: usize = w[..k].iter().map(|x| x + 2).sum();
                pad(&mut head, start);
                head.extend(c.iter().copied());
            }
            let save = (self.off, self.fill, self.tag_gap);
            self.fill = true;
            self.tag_gap = 1;
            self.tag_col = left;
            self.off += lead;
            // one space short of the column, so that a full cell still counts as fitting
            while head.last().map_or(false, |c| c.c == ' ') { head.pop(); }
            if head.len() >= lead && lead > 0 { head.truncate(lead - 1); }
            self.tag = Some(head);
            if let Some(c) = r.get(ncol - 1) { self.put(c.clone()); }
            self.flush();
            self.off = save.0; self.fill = save.1; self.tag_gap = save.2;
        }
        self.pend_blank = true;
    }

    fn fire(&mut self, t: Trap) {
        match t {
            Trap::Font(_) => { self.font = 0; self.prev_font = 0; }
            Trap::Heading(col) => { let mut c = self.take_words(); for x in c.iter_mut() { x.st |= BOLD; } self.heading(c, col); }
            Trap::Tag => { let c = self.take_words(); self.tag = Some(c); }
        }
    }

    // ------------------------------------------------------------- man(7)

    fn par(&mut self) {
        self.flush();
        if self.pd && !self.no_space { self.pend_blank = true; }
        self.hang = 0;
    }

    fn man_request(&mut self, name: &str, rest: &str) -> bool {
        let a: Vec<String> = split_args(rest, false).into_iter().map(|t| t.s).collect();
        match name {
            "TH" => {
                self.title = self.esc_plain(a.first().map(|s| s.as_str()).unwrap_or(""));
                self.section = self.esc_plain(a.get(1).map(|s| s.as_str()).unwrap_or(""));
                self.date = self.esc_plain(a.get(2).map(|s| s.as_str()).unwrap_or(""));
                self.source = self.esc_plain(a.get(3).map(|s| s.as_str()).unwrap_or(""));
                self.volume = self.esc_plain(a.get(4).map(|s| s.as_str()).unwrap_or(""));
            }
            "SH" | "SS" => {
                let col = if name == "SH" { 0 } else { 3 };
                self.flush();
                self.base = MAN_INDENT; self.off = 0; self.hang = 0; self.prevail = MAN_INDENT; self.rs.clear();
                self.fill = true; self.font = 0; self.prev_font = 0; self.pd = true; self.tag = None;
                if a.is_empty() { self.trap = Some(Trap::Heading(col)); }
                else { let c = self.esc_styled(&a.join(" "), BOLD); self.heading(c, col); self.font = 0; }
            }
            "PP" | "P" | "LP" => { self.par(); self.off = 0; self.prevail = MAN_INDENT; }
            "IP" => {
                self.par();
                if let Some(n) = a.get(1).and_then(|s| units(s)) { self.prevail = n; }
                self.off = self.prevail;
                self.tag_col = self.base;
                if let Some(t) = a.first() { let c = self.esc_styled(t, 0); self.tag = Some(c); }
            }
            "TP" | "TQ" => {
                if name == "TP" { self.par(); } else {
                    let tag = self.tag.take();
                    self.flush();
                    if let Some(t) = tag { let mut l = Vec::new(); pad(&mut l, self.tag_col); l.extend(t); self.emit(l); }
                }
                if let Some(n) = a.first().and_then(|s| units(s)) { self.prevail = n; }
                self.off = self.prevail;
                self.tag_col = self.base;
                self.trap = Some(Trap::Tag);
            }
            "HP" => {
                self.par();
                if let Some(n) = a.first().and_then(|s| units(s)) { self.prevail = n; }
                self.off = 0;
                self.hang = self.prevail;
            }
            "RS" => {
                self.flush();
                self.rs.push((self.base, self.prevail, self.off));
                self.base += a.first().and_then(|s| units(s)).unwrap_or(self.prevail);
                self.off = 0;
                self.prevail = MAN_INDENT;
            }
            "RE" => {
                self.flush();
                if let Some((b, p, o)) = self.rs.pop() { self.base = b; self.prevail = p; self.off = o; }
            }
            "EX" => { self.flush(); self.fill = false; }
            "EE" => { self.flush(); self.fill = true; }
            "B" | "I" | "SM" | "SB" => {
                let st = match name { "B" | "SB" => BOLD, "I" => ITALIC, _ => 0 };
                if a.is_empty() { self.trap = Some(Trap::Font(st)); }
                else { self.put_str(&a.join(" "), st); self.sentence = sentence_end(rest.trim_end()); }
            }
            "BR" | "BI" | "IR" | "IB" | "RB" | "RI" => {
                let st = |c: u8| match c { b'B' => BOLD, b'I' => ITALIC, _ => 0 };
                let (f1, f2) = (st(name.as_bytes()[0]), st(name.as_bytes()[1]));
                let mut c = Vec::new();
                for (k, s) in a.iter().enumerate() { let x = self.esc_styled(s, if k % 2 == 0 { f1 } else { f2 }); c.extend(x); }
                self.put(c);
                self.sentence = sentence_end(rest.trim_end());
            }
            "UR" | "MT" => self.url = a.first().cloned().unwrap_or_default(),
            "UE" | "ME" => {
                let u = core::mem::take(&mut self.url);
                if !u.is_empty() { self.put_str(&format!("<{}>", u), 0); }
                if let Some(t) = a.first() { self.glue = true; self.put_str(t, 0); }
            }
            "SY" => {
                self.par();
                let n = a.first().cloned().unwrap_or_default();
                self.put_str(&n, BOLD);
                self.hang = self.words.last().map_or(0, |w| w.cells.len() + 1);
            }
            "OP" => {
                let mut c = cells("[", 0);
                if let Some(f) = a.first() { c.extend(self.esc_styled(f, BOLD)); }
                if let Some(v) = a.get(1) { c.push(Cell { c: NBSP, st: 0 }); c.extend(self.esc_styled(v, ITALIC)); }
                c.push(Cell { c: ']', st: 0 });
                self.put(c);
            }
            "YS" => { self.flush(); self.hang = 0; }
            "PD" => self.pd = a.first().map_or(true, |s| units(s) != Some(0)),
            "DT" | "AT" | "UC" | "TA" | "Sp" | "Vb" | "Ve" | "LO" | "PU" | "ZN" => {
                // pod2man's macros, when a page uses them without their definitions
                match name { "Sp" => self.vspace(), "Vb" => { self.flush(); self.fill = false; } "Ve" => { self.flush(); self.fill = true; } _ => {} }
            }
            _ => return false,
        }
        true
    }

    // ------------------------------------------------------------ mdoc(7)

    fn mdoc_request(&mut self, name: &str, rest: &str) -> bool {
        let column = self.lists.last().map_or(false, |l| l.kind == L_COLUMN);
        let toks = split_args(rest, column && name == "It");
        let arg = |k: usize| toks.get(k).map(|t| t.s.as_str()).unwrap_or("");
        match name {
            "Dd" => {
                let d = rest.trim().trim_start_matches("$Mdocdate:").trim_end_matches('$').trim();
                self.date = self.esc_plain(d);
                // "December 22 2026" (from $Mdocdate$) gets its comma
                let w: Vec<&str> = self.date.split(' ').collect();
                if w.len() == 3 && w[1].bytes().all(|c| c.is_ascii_digit()) && w[2].len() == 4 { self.date = format!("{} {}, {}", w[0], w[1], w[2]); }
                self.seen |= 1;
            }
            "Dt" => { self.title = self.esc_plain(arg(0)); self.section = self.esc_plain(arg(1)); self.seen |= 2; }
            "Os" => { self.source = if rest.trim().is_empty() { self.opt.os.to_string() } else { self.esc_plain(rest.trim()) }; self.seen |= 4; }
            "Sh" | "Ss" => {
                if !self.lists.is_empty() || !self.disps.is_empty() {
                    self.problem(format!(".{} inside an open list or display", name));
                    self.flush(); self.lists.clear(); self.disps.clear(); self.fill = true;
                }
                let t: Vec<&str> = toks.iter().map(|t| t.s.as_str()).collect();
                let t = t.join(" ");
                if name == "Sh" { self.sec = self.esc_plain(&t).to_uppercase(); }
                let c = self.esc_styled(&t, BOLD);
                self.heading(c, if name == "Sh" { 0 } else { 3 });
                self.base = MDOC_INDENT; self.hang = 0; self.font = 0; self.sm = true;
            }
            "Pp" | "Lp" => { self.vspace(); self.hang = 0; }
            "Nd" => { self.put(cells("-", 0)); let c = self.esc_styled(rest.trim(), 0); self.put(c); }
            "Bl" => {
                self.flush();
                let mut l = List { kind: L_TAG, base: self.base, width: 0, compact: false, n: 0, cols: Vec::new(), outer: self.base };
                let (mut width, mut k, mut kind_given) = (None, 0, false);
                while k < toks.len() {
                    let t = toks[k].s.as_str();
                    k += 1;
                    let kind = match t {
                        "-tag" | "-hang" => Some(L_TAG), "-bullet" => Some(L_BULLET), "-dash" | "-hyphen" => Some(L_DASH),
                        "-enum" => Some(L_ENUM), "-item" => Some(L_ITEM), "-ohang" => Some(L_OHANG), "-inset" => Some(L_INSET),
                        "-diag" => Some(L_DIAG), "-column" => Some(L_COLUMN), _ => None,
                    };
                    if let Some(x) = kind { l.kind = x; kind_given = true; continue; }
                    match t {
                        "-width" => { width = Some(mdoc_width(arg(k), false)); k += 1; }
                        "-offset" => { l.base += mdoc_width(arg(k), true); k += 1; }
                        "-compact" => l.compact = true,
                        _ if l.kind == L_COLUMN => l.cols.push(mdoc_width(t, false)),
                        _ => self.problem(format!(".Bl: unknown argument {}", t)),
                    }
                }
                if !kind_given { self.problem(".Bl without a list type".to_string()); }
                l.width = match l.kind {
                    L_TAG => width.unwrap_or(6) + 2,
                    L_BULLET | L_DASH => width.map_or(4, |w| w + 2),
                    L_ENUM => width.map_or(5, |w| w + 2),
                    _ => 0,
                };
                self.base = l.base;
                self.lists.push(l);
            }
            "It" => {
                if self.head_open { self.head_open = false; self.finish_head(); }
                self.flush();
                let Some(l) = self.lists.last_mut() else { self.problem(".It outside a list".to_string()); return true };
                let (kind, lbase, width, compact, n) = (l.kind, l.base, l.width, l.compact, l.n);
                l.n += 1;
                if !compact && !(kind == L_COLUMN && n > 0) && !self.no_space { self.pend_blank = true; }
                self.tag_col = lbase;
                self.hang = 0;
                match kind {
                    L_TAG => { self.base = lbase + width; self.inline(&toks, false); if !self.head_open { self.finish_head(); } }
                    L_BULLET | L_DASH | L_ENUM => {
                        self.base = lbase + width;
                        self.tag = Some(cells(&match kind { L_BULLET => "o".to_string(), L_DASH => "-".to_string(), _ => format!("{}.", n + 1) }, 0));
                    }
                    L_COLUMN => {
                        let cols = self.lists.last().map(|l| l.cols.clone()).unwrap_or_default();
                        self.base = lbase;
                        let mut row: Vec<Cells> = Vec::new();
                        let mut start = 0;
                        for k in 0..=toks.len() {
                            if k == toks.len() || (!toks[k].q && toks[k].s == "Ta") {
                                self.inline(&toks[start..k], false);
                                row.push(self.take_words());
                                start = k + 1;
                            }
                        }
                        let ncol = row.len().max(1);
                        let mut head: Cells = Vec::new();
                        let mut lead = 0;
                        for (k, c) in row.iter().enumerate().take(ncol - 1) {
                            pad(&mut head, lead);
                            head.extend(c.iter().copied());
                            lead += cols.get(k).copied().unwrap_or(c.len()).max(1) + if cols.len() < 5 { 4 } else if cols.len() == 5 { 3 } else { 1 };
                            if head.len() + 2 > lead { lead = head.len() + 2; }
                        }
                        // text lines after the row continue its last cell
                        self.base = lbase + lead;
                        self.tag = Some(head);
                        if let Some(c) = row.pop() { self.put(c); }
                    }
                    _ => { self.base = lbase; self.inline(&toks, false); if !self.head_open { self.finish_head(); } }
                }
            }
            "El" => {
                if self.head_open { self.head_open = false; self.finish_head(); }
                self.flush();
                match self.lists.pop() { Some(l) => self.base = l.outer, None => self.problem(".El without .Bl".to_string()) }
            }
            "Bd" => {
                self.flush();
                let (mut literal, mut compact, mut off, mut k) = (false, false, 0, 0);
                while k < toks.len() {
                    match toks[k].s.as_str() {
                        "-literal" | "-unfilled" => literal = true,
                        "-filled" | "-ragged" | "-centered" => {}
                        "-compact" => compact = true,
                        "-offset" => { k += 1; off = mdoc_width(arg(k), true); }
                        "-file" => k += 1,
                        t => self.problem(format!(".Bd: unknown argument {}", t)),
                    }
                    k += 1;
                }
                if !compact && !self.no_space { self.pend_blank = true; }
                self.disps.push((self.base, self.fill));
                self.base += off;
                if literal { self.fill = false; }
            }
            "Ed" => {
                self.flush();
                match self.disps.pop() { Some((b, f)) => { self.base = b; self.fill = f; } None => self.problem(".Ed without .Bd".to_string()) }
            }
            "D1" | "Dl" => {
                self.flush();
                let save = (self.base, self.fill);
                self.base += 6;
                self.fill = true;
                self.inline(&toks, false);
                self.flush();
                self.base = save.0; self.fill = save.1;
            }
            "Rs" => { if self.sec == "SEE ALSO" { self.vspace(); } self.refs = Some(Vec::new()); }
            "Re" => {
                let Some(r) = self.refs.take() else { self.problem(".Re without .Rs".to_string()); return true };
                let authors: Vec<&str> = r.iter().filter(|x| x.0 == 'A').map(|x| x.1.as_str()).collect();
                let journal = r.iter().any(|x| x.0 == 'J' || x.0 == 'B');
                let mut parts: Vec<(String, u8)> = Vec::new();
                if !authors.is_empty() {
                    let a = match authors.len() { 1 => authors[0].to_string(), 2 => format!("{} and {}", authors[0], authors[1]),
                        n => format!("{}, and {}", authors[..n - 1].join(", "), authors[n - 1]) };
                    parts.push((a, 0));
                }
                for key in "TBIJRNVUPQCDO".chars() {
                    for x in r.iter().filter(|x| x.0 == key) {
                        match key {
                            'T' if journal => parts.push((format!("\"{}\"", x.1), 0)),
                            'T' | 'B' | 'J' => parts.push((x.1.clone(), ITALIC)),
                            _ => parts.push((x.1.clone(), 0)),
                        }
                    }
                }
                let n = parts.len();
                for (k, (s, st)) in parts.into_iter().enumerate() {
                    self.put_str(&s, st);
                    self.glue = true;
                    self.put(cells(if k + 1 == n { "." } else { "," }, 0));
                }
                self.sentence = true;
            }
            "Bf" => {
                self.bf.push(self.font);
                self.font = match arg(0) { "-emphasis" | "Em" => ITALIC, "-symbolic" | "Sy" => BOLD, _ => 0 };
            }
            "Ef" => match self.bf.pop() { Some(f) => self.font = f, None => self.problem(".Ef without .Bf".to_string()) },
            "Bk" | "Ek" | "Db" | "Tg" | "Hf" => {}
            "Sm" => { self.sm = match arg(0) { "on" => true, "off" => false, _ => !self.sm }; if self.sm { self.glue = false; } }
            "Ex" | "Rv" => {
                let mut names: Vec<String> = toks.iter().filter(|t| t.s != "-std").map(|t| t.s.clone()).collect();
                if names.is_empty() { names.push(self.name.clone()); }
                let n = names.len();
                if name == "Ex" { self.put(cells("The", 0)); }
                else { self.put(cells("The", 0)); }
                for (k, s) in names.iter().enumerate() {
                    self.put_str(s, BOLD);
                    if name == "Rv" { self.glue = true; self.put(cells("()", 0)); }
                    if n > 2 && k + 1 < n { self.glue = true; self.put(cells(",", 0)); }
                    if k + 2 == n { self.put(cells("and", 0)); }
                }
                let t = if name == "Ex" { if n > 1 { "utilities exit 0 on success, and >0 if an error occurs." } else { "utility exits 0 on success, and >0 if an error occurs." } }
                    else if n > 1 { "functions return the value 0 if successful; otherwise the value -1 is returned and the global variable errno is set to indicate the error." }
                    else { "function returns the value 0 if successful; otherwise the value -1 is returned and the global variable errno is set to indicate the error." };
                self.put(cells(t, 0));
                self.sentence = true;
            }
            "Ud" => { self.put(cells("currently under development.", 0)); self.sentence = true; }
            "Bt" => { self.put(cells("is currently in beta test.", 0)); self.sentence = true; }
            "Fd" => { self.flush(); self.put_str(rest.trim(), BOLD); self.flush(); }
            "In" if self.sec == "SYNOPSIS" => { self.flush(); self.put_str(&format!("#include <{}>", arg(0)), BOLD); self.flush(); }
            "Ft" if self.sec == "SYNOPSIS" => { self.vspace(); self.put_str(rest.trim(), ITALIC); self.flush(); }
            "Nm" => {
                if self.sec == "SYNOPSIS" {
                    self.flush();
                    let n = if toks.first().map_or(true, |t| is_close_delim(&t.s)) { self.name.clone() } else { toks[0].s.clone() };
                    let w = mdoc_width(&n, false) + 1;
                    self.hang = if w <= 24 { w } else { 8 };
                }
                self.inline_macro(name, &toks);
            }
            n if n.starts_with('%') && n.len() == 2 => {
                let k = n.chars().nth(1).unwrap_or(' ');
                match self.refs.as_mut() { Some(r) => r.push((k, rest.trim().to_string())), None => self.problem(format!(".{} outside .Rs", n)) }
            }
            _ => {
                if !mdoc_callable(name) { return false; }
                if (name == "Fn" || name == "Fo") && self.sec == "SYNOPSIS" { self.flush(); }
                self.inline_macro(name, &toks);
            }
        }
        true
    }

    fn inline_macro(&mut self, name: &str, toks: &[Tok]) {
        let mut all = vec![Tok { s: name.to_string(), q: false }];
        all.extend(toks.iter().map(|t| Tok { s: t.s.clone(), q: t.q }));
        self.inline(&all, true);
    }

    /// The head of a list item is complete.
    fn finish_head(&mut self) {
        let Some(l) = self.lists.last() else { return };
        let (kind, lbase) = (l.kind, l.base);
        match kind {
            L_TAG => { let c = self.take_words(); self.tag = Some(c); }
            L_OHANG => { let save = self.base; self.base = lbase; let f = self.fill; self.fill = true; self.flush(); self.fill = f; self.base = save; }
            L_DIAG => { for w in self.words.iter_mut() { for c in w.cells.iter_mut() { c.st |= BOLD; } } }
            _ => {}
        }
        self.glue = false;
        self.sentence = kind == L_DIAG;
    }

    /// Interpret the arguments of an mdoc line: macro names switch macros,
    /// punctuation is set in the roman font and attached to its neighbour.
    fn inline(&mut self, toks: &[Tok], _line_macro: bool) {
        let mut end = toks.len();
        while end > 0 && is_close_delim(&toks[end - 1].s) { end -= 1; }
        let mut closers: Vec<&'static str> = Vec::new();
        let first_word = if self.glue { self.words.len().saturating_sub(1) } else { self.words.len() };
        // current macro: name, font, number of arguments printed
        let mut cur: (&str, u8, usize) = ("", self.font, 0);
        let mut i = 0;
        while i < end {
            let t = &toks[i];
            i += 1;
            let s = t.s.as_str();
            let is_macro = |t: &Tok| !t.q && mdoc_callable(&t.s);
            if !t.q && mdoc_callable(s) {
                self.finish_macro(cur, true);
                cur = (s, 0, 0);
                if let Some(f) = mdoc_font(s) {
                    cur.1 = f;
                    if s == "An" { while i < end && (toks[i].s == "-split" || toks[i].s == "-nosplit") { i += 1; } }
                    continue;
                }
                if let Some((open, close, kind)) = mdoc_enclosure(s) {
                    match kind {
                        0 => { if !open.is_empty() { self.put(cells(open, 0)); self.glue = true; } closers.push(close); }
                        1 => { self.put(cells(open, 0)); self.glue = true; }
                        _ => { self.glue = true; self.put(cells(close, 0)); }
                    }
                    cur.0 = "";
                    continue;
                }
                let text_next = |i: usize| i < end && !is_macro(&toks[i]) && !is_close_delim(&toks[i].s);
                match s {
                    "Ns" => { self.glue = true; cur.0 = ""; }
                    "Ap" => { self.glue = true; self.put(cells("'", 0)); self.glue = true; cur.0 = ""; }
                    "Pf" => { if i < end { let p = toks[i].s.clone(); i += 1; self.put_str(&p, 0); self.glue = true; } cur.0 = ""; }
                    "Xr" => {
                        if text_next(i) {
                            let n = toks[i].s.clone();
                            i += 1;
                            let mut c = self.esc_styled(&n, BOLD);
                            let mut sec = String::new();
                            if text_next(i) { sec = toks[i].s.clone(); i += 1; c.extend(cells(&format!("({})", sec), 0)); }
                            else { self.problem(format!(".Xr {} without a section", n)); }
                            self.put(c);
                            self.xrefs.push((n, sec, self.line));
                        }
                        cur.0 = "";
                    }
                    "St" => {
                        if text_next(i) {
                            let n = toks[i].s.clone();
                            i += 1;
                            let t = standard(&n);
                            if t.is_empty() { self.problem(format!(".St: unknown standard {}", n)); self.put_str(n.trim_start_matches('-'), 0); }
                            else { self.put(cells(t, 0)); }
                        }
                        cur.0 = "";
                    }
                    "Lk" => {
                        if text_next(i) {
                            let u = toks[i].s.clone();
                            i += 1;
                            let mut text: Vec<String> = Vec::new();
                            while text_next(i) { text.push(toks[i].s.clone()); i += 1; }
                            if !text.is_empty() { self.put_str(&format!("{}:", text.join(" ")), ITALIC); }
                            self.put_str(&u, 0);
                        }
                        cur.0 = "";
                    }
                    "Ux" | "Fx" | "Nx" | "Ox" | "Dx" | "Bsx" => {
                        let n = match s { "Ux" => "Unix", "Fx" => "FreeBSD", "Nx" => "NetBSD", "Ox" => "OpenBSD", "Dx" => "DragonFly", _ => "BSD/OS" };
                        // the version stays on the line of the name
                        if text_next(i) { let v = toks[i].s.clone(); i += 1; self.put_str(&format!("{}\\ {}", n, v), 0); }
                        else { self.put(cells(n, 0)); }
                        cur.0 = "";
                    }
                    "Bx" => {
                        if text_next(i) { let v = toks[i].s.clone(); i += 1; self.put_str(&format!("{}BSD", v), 0); }
                        else { self.put(cells("BSD", 0)); }
                        cur.0 = "";
                    }
                    "At" => {
                        if text_next(i) {
                            let v = toks[i].s.clone();
                            i += 1;
                            let t = match v.as_str() {
                                "v1" | "v2" | "v3" | "v4" | "v5" | "v6" | "v7" => format!("Version {} AT&T UNIX", &v[1..]),
                                "32v" => "Version 32V AT&T UNIX".to_string(), "III" => "AT&T System III UNIX".to_string(),
                                "V" | "V.1" | "V.2" | "V.3" | "V.4" => format!("AT&T System {} UNIX", v),
                                _ => format!("AT&T UNIX {}", v),
                            };
                            self.put_str(&t, 0);
                        } else { self.put(cells("AT&T UNIX", 0)); }
                        cur.0 = "";
                    }
                    "Fn" | "Fo" => {
                        if i < end {
                            let n = toks[i].s.clone();
                            i += 1;
                            let mut c = self.esc_styled(&n, BOLD);
                            c.push(Cell { c: '(', st: 0 });
                            self.put(c);
                            self.glue = true;
                        }
                        if s == "Fo" { self.fo = Some(0); cur.0 = ""; continue; }
                        let mut k = 0;
                        while text_next(i) {
                            if k > 0 { self.glue = true; self.put(cells(",", 0)); }
                            let a = toks[i].s.replace(' ', "\\ ");
                            i += 1;
                            self.put_str(&a, ITALIC);
                            k += 1;
                        }
                        self.glue = true;
                        self.put(cells(if self.sec == "SYNOPSIS" { ");" } else { ")" }, 0));
                        cur.0 = "";
                    }
                    "Fc" => {
                        self.fo = None;
                        self.glue = true;
                        self.put(cells(if self.sec == "SYNOPSIS" { ");" } else { ")" }, 0));
                        if self.sec == "SYNOPSIS" { self.flush(); }
                        cur.0 = "";
                    }
                    "In" => { if text_next(i) { let f = toks[i].s.clone(); i += 1; self.put_str(&format!("<{}>", f), 0); } cur.0 = ""; }
                    "Lb" => { if text_next(i) { let f = toks[i].s.clone(); i += 1; self.put_str(&format!("library \"{}\"", f), 0); } cur.0 = ""; }
                    "Eo" => { if text_next(i) { let f = toks[i].s.clone(); i += 1; self.put_str(&f, 0); self.glue = true; } cur.0 = ""; }
                    "Ec" => { if i < end && !is_macro(&toks[i]) { let f = toks[i].s.clone(); i += 1; self.glue = true; self.put_str(&f, 0); } cur.0 = ""; }
                    "Xo" => { if self.lists.last().map_or(false, |l| l.kind != L_COLUMN) && self.tag.is_none() && _line_macro == false { self.head_open = true; } cur.0 = ""; }
                    "Xc" => { if self.head_open { self.head_open = false; for c in closers.drain(..).rev() { self.glue = true; self.put(cells(c, 0)); } self.finish_head(); } cur.0 = ""; }
                    "Es" | "Tg" => { if text_next(i) { i += 1; } if s == "Es" && text_next(i) { i += 1; } cur.0 = ""; }
                    _ => cur.0 = "", // Ta outside a column list
                }
                continue;
            }
            if !t.q && is_close_delim(s) { self.glue = true; self.put(cells(s, 0)); continue; }
            if !t.q && is_open_delim(s) { self.put(cells(s, 0)); self.glue = true; continue; }
            if !t.q && s == "|" { self.put(cells("|", 0)); continue; }
            // an argument of the current macro
            let mut c = Vec::new();
            match cur.0 {
                "Fl" => { c.push(Cell { c: '-', st: BOLD }); c.extend(self.esc_styled(s, BOLD)); }
                "Fa" if self.fo.is_some() => {
                    let k = self.fo.unwrap_or(0);
                    if k > 0 { self.glue = true; self.put(cells(",", 0)); }
                    self.fo = Some(k + 1);
                    c = self.esc_styled(&s.replace(' ', "\\ "), ITALIC);
                }
                "Nm" => { if self.name.is_empty() { self.name = self.esc_plain(s); } c = self.esc_styled(s, BOLD); }
                _ => c = self.esc_styled(s, cur.1),
            }
            if cur.0 == "" && cur.1 == 0 && self.font != 0 { for x in c.iter_mut() { x.st = self.font; } }
            self.put(c);
            cur.2 += 1;
        }
        self.finish_macro(cur, false);
        for c in closers.into_iter().rev() { self.glue = true; self.put(cells(c, 0)); }
        for t in &toks[end..] { self.glue = true; self.put(cells(&t.s, 0)); }
        if let Some(t) = toks.last() { self.sentence = matches!(t.s.as_str(), "." | "?" | "!") && end < toks.len(); }
        // in the SYNOPSIS the output of one macro line stays on one line
        if self.sec == "SYNOPSIS" && _line_macro && self.fill && self.words.len() > first_word + 1 {
            let len: usize = self.words[first_word..].iter().map(|w| w.cells.len() + 1).sum();
            if len + self.base + self.hang < self.opt.width {
                let rest: Vec<Word> = self.words.drain(first_word + 1..).collect();
                let w = &mut self.words[first_word];
                for x in rest { for _ in 0..x.sp { w.cells.push(Cell { c: NBSP, st: 0 }); } w.cells.extend(x.cells); }
            }
        }
    }

    /// What a macro without arguments prints.
    fn finish_macro(&mut self, cur: (&str, u8, usize), macro_follows: bool) {
        if cur.2 > 0 { return; }
        match cur.0 {
            "Fl" => { self.put(cells("-", BOLD)); if macro_follows { self.glue = true; } }
            "Ar" => self.put(cells("file\u{a0}...", ITALIC)),
            "Pa" => self.put(cells("~", ITALIC)),
            "Nm" => { let n = self.name.clone(); self.put_str(&n, BOLD); }
            _ => {}
        }
    }

    // -------------------------------------------------------------- page

    fn finish(mut self) -> Page {
        if self.head_open { self.finish_head(); }
        self.flush();
        if self.mdoc {
            self.line = 0;
            if !self.lists.is_empty() { self.problem(".Bl without .El".to_string()); }
            if !self.disps.is_empty() { self.problem(".Bd without .Ed".to_string()); }
            if self.refs.is_some() { self.problem(".Rs without .Re".to_string()); }
            for (bit, n) in [(1, ".Dd"), (2, ".Dt"), (4, ".Os")] { if self.seen & bit == 0 { self.problem(format!("{} is missing", n)); } }
        }
        while self.out.last().map_or(false, |l| l.is_empty()) { self.out.pop(); }
        let width = self.opt.width.max(20);
        let three = |l: &str, m: &str, r: &str| -> String {
            let (ll, ml, rl) = (l.chars().count(), m.chars().count(), r.chars().count());
            if ll + ml + rl + 2 > width { return if ll + rl + 1 <= width { format!("{}{}{}", l, " ".repeat(width - ll - rl), r) } else { l.to_string() }; }
            let start = ((width - ml) / 2).max(ll + 1);
            let start = start.min(width - rl - ml - 1).max(ll + 1);
            format!("{}{}{}{}{}", l, " ".repeat(start - ll), m, " ".repeat(width - rl - ml - start), r)
        };
        let mut text = String::new();
        if !self.title.is_empty() {
            let head = if self.section.is_empty() { self.title.clone() } else { format!("{}({})", self.title, self.section) };
            let vol = if !self.volume.is_empty() { self.volume.clone() } else if self.mdoc { format!("FreeTNU {}", volume(&self.section)) } else { volume(&self.section).to_string() };
            text.push_str(three(&head, &vol, &head).trim_end());
            text.push_str("\n\n");
        }
        for l in &self.out {
            let mut end = l.len();
            while end > 0 && (l[end - 1].c == ' ' || l[end - 1].c == NBSP) { end -= 1; }
            let mut st = 0;
            for c in &l[..end] {
                if self.opt.ansi && c.st != st {
                    if st != 0 { text.push_str("\x1b[0m"); }
                    match c.st { 1 => text.push_str("\x1b[1m"), 2 => text.push_str("\x1b[4m"), 3 => text.push_str("\x1b[1;4m"), _ => {} }
                    st = c.st;
                }
                text.push(match c.c { NBSP => ' ', MINUS => '-', x => x });
            }
            if self.opt.ansi && st != 0 { text.push_str("\x1b[0m"); }
            text.push('\n');
        }
        if !self.title.is_empty() {
            let head = if self.section.is_empty() { self.title.clone() } else { format!("{}({})", self.title, self.section) };
            text.push('\n');
            let foot = if self.mdoc { three(&self.source, &self.date, &self.source) } else { three(&self.source, &self.date, &head) };
            text.push_str(foot.trim_end());
            text.push('\n');
        }
        Page { text, problems: self.problems, xrefs: self.xrefs, title: self.title, section: self.section, mdoc: self.mdoc }
    }
}

/// True if the page is written in mdoc(7) rather than man(7).
fn is_mdoc(lines: &[(usize, String)]) -> bool {
    for (_, l) in lines {
        if !is_control(l) { continue; }
        match split_request(l).0 { "TH" | "SH" => return false, "Dd" | "Dt" | "Os" | "Sh" => return true, _ => {} }
    }
    false
}

/// Format a manual page.
pub fn render(src: &str, opt: &Options) -> Page {
    let lines = source_lines(src);
    let mut r = R::new(opt);
    r.mdoc = is_mdoc(&lines);
    if r.mdoc { r.base = MDOC_INDENT; r.tag_gap = 2; }
    r.run(&lines, None, 0);
    r.finish()
}

/// The file another page stands for: `.so man1/grep.1` as the first request.
pub fn so_target(src: &str) -> Option<&str> {
    for l in src.split('\n').take(20) {
        let l = l.trim_end();
        if l.is_empty() || l.starts_with(".\\\"") || l.starts_with("'\\\"") { continue; }
        return l.strip_prefix(".so ").map(|t| t.trim());
    }
    None
}

/// Names and one-line description from the NAME section: what whatis(1)
/// and apropos(1) show.
pub fn name_line(src: &str) -> Option<(Vec<String>, String)> {
    // only the part up to the second section heading is formatted
    let mut end = src.len();
    let (mut pos, mut heads) = (0, 0);
    for l in src.split('\n') {
        let t = l.trim_start_matches(|c| c == '.' || c == '\'').trim_start();
        if is_control(l) && (t.starts_with("SH") || t.starts_with("Sh")) && t[2..].chars().next().map_or(true, |c| c == ' ' || c == '\t') {
            heads += 1;
            if heads == 2 { end = pos; break; }
        }
        pos += l.len() + 1;
    }
    let p = render(&src[..end.min(src.len())], &Options { width: 100_000, ansi: false, os: "" });
    let mut text = String::new();
    let mut inside = false;
    for l in p.text.split('\n') {
        if !inside { inside = matches!(l.trim(), "NAME" | "Name" | "NOME" | "NOM" | "NOMBRE" | "BEZEICHNUNG"); continue; }
        if l.trim().is_empty() { if text.is_empty() { continue; } break; }
        if !l.starts_with(' ') { break; }
        if !text.is_empty() { text.push(' '); }
        text.push_str(l.trim());
    }
    let (names, desc) = [" - ", " -- ", " \u{2013} ", " \u{2014} "].iter().filter_map(|sep| text.find(sep).map(|i| (i, sep.len()))).min()
        .map(|(i, n)| (text[..i].to_owned(), text[i + n..].trim().to_owned()))?;
    let names: Vec<String> = names.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect();
    if names.is_empty() { None } else { Some((names, desc)) }
}
