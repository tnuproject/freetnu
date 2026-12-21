//! Console keymaps in the FreeBSD vt(4) `.kbd` format (/usr/share/vt/keymaps).
//!
//! `load("it")` parses `it.kbd` into the kernel's binary table ("TKM1") and
//! installs it with the keymap syscall. Names without `.kbd` are accepted
//! ("it", "fr.acc", "de.noacc"); the built-in "us"/"it" tables are the
//! fallback when the file is missing.
use crate::{fs, sys};
use alloc::{string::String, vec::Vec};

pub const DIR: &str = "/usr/share/vt/keymaps";

// action encoding shared with the kernel (drivers/keyboard.rs)
const SPECIAL: u32 = 0x8000_0000;
const MOD: u32 = 1 << 16;
const LOCK: u32 = 2 << 16;
const FKEY: u32 = 3 << 16;
const SCR: u32 = 4 << 16;
const DEAD: u32 = 5 << 16;
const BTAB: u32 = 6 << 16;
const NOP: u32 = 7 << 16;

const NKEYS: usize = 128;

const DEADS: [&str; 15] = ["dgra", "dacu", "dcir", "dtil", "dmac", "dbre", "ddot", "duml", "dsla", "drin", "dced", "dapo", "ddac", "dogo", "dcar"];

const CTRL_NAMES: [&str; 32] = ["nul", "soh", "stx", "etx", "eot", "enq", "ack", "bel", "bs", "ht", "nl", "vt", "ff", "cr", "so", "si",
    "dle", "dc1", "dc2", "dc3", "dc4", "nak", "syn", "etb", "can", "em", "sub", "esc", "fs", "gs", "rs", "us"];

fn action(tok: &str) -> Option<u32> {
    let t = tok.trim();
    if t.len() >= 3 && t.starts_with('\'') && t.ends_with('\'') {
        return t[1..t.len() - 1].chars().next().map(|c| c as u32);
    }
    if let Some(h) = t.strip_prefix("0x") { return u32::from_str_radix(h, 16).ok(); }
    if t.bytes().all(|b| b.is_ascii_digit()) { return t.parse().ok(); }
    if let Some(i) = CTRL_NAMES.iter().position(|n| *n == t) { return Some(i as u32); }
    if t == "del" { return Some(0x7f); }
    if t == "sp" { return Some(0x20); }
    if let Some(i) = DEADS.iter().position(|n| *n == t) { return Some(SPECIAL | DEAD | (i as u32 + 1)); }
    if let Some(n) = t.strip_prefix("fkey") { return n.parse::<u32>().ok().map(|n| SPECIAL | FKEY | n); }
    if let Some(n) = t.strip_prefix("scr") { return n.parse::<u32>().ok().map(|n| SPECIAL | SCR | n); }
    let m = |n: u32| Some(SPECIAL | MOD | n);
    let l = |n: u32| Some(SPECIAL | LOCK | n);
    match t {
        "lshift" | "lshifta" => m(0), "rshift" | "rshifta" => m(1),
        "lctrl" | "lctrla" => m(2), "rctrl" | "rctrla" => m(3),
        "lalt" | "lalta" => m(4), "ralt" | "ralta" => m(5),
        "meta" => m(6), "ashift" => m(7),
        "clock" => l(0), "nlock" => l(1), "slock" => l(2), "alock" => l(3),
        "btab" => Some(SPECIAL | BTAB),
        _ => Some(SPECIAL | NOP), // nop, boot, debug, susp, saver, panic, paste, pscr, nscr, ...
    }
}

/// Split a line into tokens; quoted characters ('x', ''', ' ') stay one token.
fn tokens(line: &str) -> Vec<String> {
    let mut out = Vec::new();
    let cs: Vec<char> = line.chars().collect();
    let mut i = 0;
    while i < cs.len() {
        let c = cs[i];
        if c == '#' { break; }
        if c.is_whitespace() { i += 1; continue; }
        if c == '(' || c == ')' { out.push(String::from(c)); i += 1; continue; }
        if c == '\'' && i + 2 < cs.len() && cs[i + 2] == '\'' {
            out.push(cs[i..i + 3].iter().collect());
            i += 3;
            continue;
        }
        let s = i;
        while i < cs.len() && !cs[i].is_whitespace() && cs[i] != '(' && cs[i] != ')' { i += 1; }
        out.push(cs[s..i].iter().collect());
    }
    out
}

/// Parse a `.kbd` file into the kernel table.
pub fn compile(name: &str, text: &str) -> Result<Vec<u8>, String> {
    let mut keys = alloc::vec![[SPECIAL | NOP; 8]; NKEYS];
    let mut locks = alloc::vec![0u8; NKEYS];
    // accents: (dead index, base char, pairs)
    let mut accents: Vec<(u32, u32, Vec<(u32, u32)>)> = Vec::new();
    let mut seen = 0;
    for line in text.lines() {
        let t = tokens(line);
        if t.is_empty() { continue; }
        if t[0].bytes().all(|b| b.is_ascii_digit()) && t.len() >= 10 {
            let code: usize = t[0].parse().map_err(|_| String::from("bad scancode"))?;
            if code >= NKEYS { continue; }
            for c in 0..8 { keys[code][c] = action(&t[1 + c]).ok_or_else(|| alloc::format!("bad action '{}'", t[1 + c]))?; }
            locks[code] = match t[9].as_str() { "C" => 1, "N" => 2, "B" => 3, _ => 0 };
            seen += 1;
            continue;
        }
        // accent lines: "dgra '`' ( 'a' 0xe0 ) ..." or continuation "( 'i' 0xec ) ..."
        let mut i = 0;
        if let Some(d) = DEADS.iter().position(|n| *n == t[0]) {
            let base = t.get(1).and_then(|b| action(b)).unwrap_or(0);
            accents.push((d as u32 + 1, base, Vec::new()));
            i = 2;
        } else if t[0] != "(" {
            continue;
        }
        let Some(acc) = accents.last_mut() else { continue };
        while i + 3 < t.len() {
            if t[i] == "(" && t[i + 3] == ")" {
                if let (Some(a), Some(b)) = (action(&t[i + 1]), action(&t[i + 2])) { acc.2.push((a, b)); }
                i += 4;
            } else { i += 1; }
        }
    }
    if seen < 50 { return Err(String::from("not a keymap (too few key lines)")); }
    let mut out = Vec::with_capacity(8 + 16 + NKEYS * 33 + 64);
    out.extend_from_slice(b"TKM1");
    let mut nm = [0u8; 16];
    let n = name.len().min(15);
    nm[..n].copy_from_slice(&name.as_bytes()[..n]);
    out.extend_from_slice(&nm);
    for k in &keys { for a in k { out.extend_from_slice(&a.to_le_bytes()); } }
    out.extend_from_slice(&locks);
    out.extend_from_slice(&(accents.len() as u32).to_le_bytes());
    for (d, base, pairs) in &accents {
        out.extend_from_slice(&d.to_le_bytes());
        out.extend_from_slice(&base.to_le_bytes());
        out.extend_from_slice(&(pairs.len() as u32).to_le_bytes());
        for (a, b) in pairs { out.extend_from_slice(&a.to_le_bytes()); out.extend_from_slice(&b.to_le_bytes()); }
    }
    Ok(out)
}

/// Path of a keymap by name ("it", "it.kbd", "/path/to/x.kbd").
pub fn path_of(name: &str) -> Option<String> {
    if name.contains('/') { return if fs::exists(name) { Some(String::from(name)) } else { None }; }
    let f = if name.ends_with(".kbd") { String::from(name) } else { alloc::format!("{}.kbd", name) };
    let p = alloc::format!("{}/{}", DIR, f);
    if fs::exists(&p) { Some(p) } else { None }
}

/// Load and install a console keymap. Falls back to the kernel's built-in
/// "us"/"it" tables when the keymap files are not installed.
pub fn load(name: &str) -> Result<(), String> {
    let short = name.rsplit('/').next().unwrap_or(name).trim_end_matches(".kbd");
    match path_of(name) {
        Some(p) => {
            let text = fs::read_to_string(&p).map_err(|_| alloc::format!("{}: cannot read", p))?;
            let blob = compile(short, &text)?;
            if sys::set_keymap_table(&blob) < 0 { return Err(String::from("the kernel refused the table")); }
            Ok(())
        }
        None => if sys::set_keymap(short) < 0 { Err(alloc::format!("unknown keymap '{}'", name)) } else { Ok(()) },
    }
}

/// (name, description) of every keymap in INDEX.keymaps, in `lang`
/// (falls back to English), sorted by description.
pub fn index(lang: &str) -> Vec<(String, String)> {
    let text = fs::read_to_string(&alloc::format!("{}/INDEX.keymaps", DIR)).unwrap_or_default();
    let mut en: Vec<(String, String)> = Vec::new();
    let mut loc: Vec<(String, String)> = Vec::new();
    for l in text.lines() {
        if l.starts_with('#') || l.starts_with("MENU:") || l.starts_with("FONT:") { continue; }
        let mut it = l.splitn(3, ':');
        let (Some(f), Some(langs), Some(d)) = (it.next(), it.next(), it.next()) else { continue };
        if !f.ends_with(".kbd") { continue; }
        let n = String::from(f.trim_end_matches(".kbd"));
        let ls: Vec<&str> = langs.split(',').collect();
        if ls.contains(&"en") { en.push((n.clone(), String::from(d))); }
        if ls.contains(&lang) { loc.push((n, String::from(d))); }
    }
    let mut out: Vec<(String, String)> = en.iter().map(|(n, d)| {
        let d = loc.iter().find(|(m, _)| m == n).map(|(_, d)| d.clone()).unwrap_or_else(|| d.clone());
        (n.clone(), d)
    }).collect();
    out.dedup_by(|a, b| a.0 == b.0);
    out.sort_by(|a, b| a.1.to_lowercase().cmp(&b.1.to_lowercase()));
    out
}
