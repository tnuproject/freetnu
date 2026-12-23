//! The line editor: prompt, keys, history, completion.
use crate::builtin::BUILTINS;
use crate::Shell;
use tnu::prelude::*;
use tnu::term::{Key, Keys};
use tnu::{fs, sys, term};

/// PS1 or PS2, with bash's escapes.
pub fn prompt(sh: &Shell, which: &str) -> String {
    let ps1 = sh.var(which).unwrap_or_else(|| String::from(if which == "PS2" { "> " } else { "\\[\\e[1;32m\\]\\u@\\h\\[\\e[0m\\]:\\[\\e[1;34m\\]\\w\\[\\e[0m\\]\\$ " }));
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

pub fn read_line(sh: &mut Shell, keys: &mut Keys, ps: &str) -> Option<String> {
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
