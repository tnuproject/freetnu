//! man(1), apropos(1) and whatis(1): find manual pages and show them.
//! The formatter is roff.rs; this file is the lookup and the command line.
use crate::prelude::*;
use crate::{env, fs, inflate, io, process, roff, sys, term};

const DEFAULT_PATH: &str = "/usr/share/man:/usr/local/share/man";
/// The order in which sections are searched.
const SECTIONS: &[&str] = &["1", "8", "2", "3", "4", "5", "6", "7", "9", "n", "l"];

const USAGE: &str = "usage: man [-aw] [-M path] [-P pager] [-s section] [section] name ...
       man -k keyword ...        search names and descriptions (apropos)
       man -f name ...           one-line descriptions (whatis)
       man file                  format a file (a name with a slash)

  -a  all pages of that name, not only the first    -w  print the file names instead
  Sections: 1 commands, 5 file formats, 7 overviews, 8 administration.  Start with: man intro";

fn manpath(over: Option<&str>) -> Vec<String> {
    let p = match over { Some(p) => p.to_string(), None => env::var("MANPATH").filter(|p| !p.is_empty()).unwrap_or_else(|| DEFAULT_PATH.to_string()) };
    p.split(':').filter(|d| !d.is_empty()).map(|d| d.trim_end_matches('/').to_string()).collect()
}

/// "1", "3p", "1ssl", "n": what may stand before a name as its section.
fn is_section(s: &str) -> bool {
    s == "n" || s == "l" || (s.len() <= 4 && s.as_bytes().first().map_or(false, |c| c.is_ascii_digit()) && s[1..].bytes().all(|c| c.is_ascii_lowercase()))
}

/// The section of a page file: "tpkg.8.gz" -> "8".
fn file_section(file: &str) -> &str {
    let f = file.strip_suffix(".gz").unwrap_or(file);
    f.rsplit('.').next().unwrap_or("")
}

/// The section directories below `root`, in search order.
fn section_dirs(root: &str, section: Option<&str>) -> Vec<String> {
    let mut have: Vec<String> = fs::read_dir(root).unwrap_or_default().into_iter().filter(|e| e.name.starts_with("man") && e.name.len() > 3).map(|e| e.name).collect();
    have.sort();
    let mut v = Vec::new();
    match section {
        Some(s) => {
            // man3p, then man3 (a page "name.3p" may live in either)
            for d in [format!("man{}", s), format!("man{}", &s[..1])] { if have.contains(&d) && !v.contains(&d) { v.push(d); } }
        }
        None => {
            for s in SECTIONS { let d = format!("man{}", s); if have.contains(&d) { v.push(d); } }
            for d in have { if !v.contains(&d) { v.push(d); } }
        }
    }
    v
}

/// Every file of the page `name`, best match first.
fn find(paths: &[String], section: Option<&str>, name: &str, all: bool) -> Vec<String> {
    let mut found: Vec<String> = Vec::new();
    let roots: Vec<(&String, Vec<String>)> = paths.iter().map(|r| (r, section_dirs(r, section))).collect();
    // sections in order, each over all directories of the path
    let mut order: Vec<&String> = Vec::new();
    for (_, dirs) in &roots { for d in dirs { if !order.contains(&d) { order.push(d); } } }
    for d in order {
        for (root, dirs) in &roots {
            if !dirs.contains(d) { continue; }
            let dir = fs::join(root, d);
            let sec = section.unwrap_or(&d[3..]);
            for f in [format!("{}.{}", name, sec), format!("{}.{}.gz", name, sec)] {
                let p = fs::join(&dir, &f);
                if sys::stat(&p).map_or(false, |s| !s.is_dir()) && !found.contains(&p) { found.push(p); }
            }
            if !found.is_empty() && !all { return found; }
            // subsections: name.3p in man3, name.1ssl in man1
            let prefix = format!("{}.", name);
            let mut more: Vec<String> = fs::read_dir(&dir).unwrap_or_default().into_iter().map(|e| e.name)
                .filter(|f| f.starts_with(&prefix) && { let s = file_section(f); s.len() + prefix.len() == f.strip_suffix(".gz").unwrap_or(f).len() && s.starts_with(sec) }).collect();
            more.sort();
            for f in more { let p = fs::join(&dir, &f); if !found.contains(&p) { found.push(p); } }
            if !found.is_empty() && !all { return found; }
        }
    }
    found
}

/// The source of a page: read, decompressed, `.so` followed.
fn load(path: &str) -> Result<String, String> {
    let mut path = path.to_string();
    for _ in 0..4 {
        let raw = fs::read(&path).map_err(|e| format!("{}: {}", path, sys::strerror(e)))?;
        let data = if inflate::is_gzip(&raw) { inflate::gunzip(&raw).map_err(|e| format!("{}: {}", path, e))? } else { raw };
        let text = String::from_utf8_lossy(&data).into_owned();
        let Some(t) = roff::so_target(&text) else { return Ok(text) };
        // relative to the directory above manN, or to the directory of the file
        let dir = fs::dirname(&path);
        let cands = [fs::join(&fs::dirname(&dir), t), fs::join(&dir, t)];
        let mut next = None;
        for c in cands.iter() { for p in [c.clone(), format!("{}.gz", c)] { if next.is_none() && fs::exists(&p) { next = Some(p); } } }
        match next { Some(n) => path = n, None => return Err(format!("{}: .so {}: not found", path, t)) }
    }
    Err(format!("{}: too many levels of .so", path))
}

fn os_name() -> String {
    let rel = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let get = |k: &str| rel.lines().find_map(|l| l.strip_prefix(k).and_then(|v| v.strip_prefix('='))).map(|v| v.trim_matches('"').to_string());
    match (get("NAME"), get("VERSION_ID")) {
        (Some(n), Some(v)) => format!("{} {}", n, v),
        (Some(n), None) => n,
        _ => "FreeTNU".to_string(),
    }
}

/// Send text through the pager; without one, print it.
fn page_out(text: &str, pager: &str) -> i32 {
    let argv: Vec<&str> = pager.split_whitespace().collect();
    let path = argv.first().and_then(|p| process::find_in_path(p));
    let (Some(path), Ok((r, w))) = (path, sys::pipe()) else { print!("{}", text); return 0 };
    io::flush();
    let pid = sys::fork();
    if pid < 0 { sys::close(r); sys::close(w); print!("{}", text); return 0; }
    if pid == 0 {
        sys::dup2(r, 0);
        sys::close(r);
        sys::close(w);
        let mut e = env::vars();
        // less(1) shows bold and underline only with -R
        if env::var("LESS").is_none() { e.push("LESS=-R".to_string()); }
        let rc = sys::execve(&path, &argv, &e);
        eprintln!("man: {}: {}", path, sys::strerror(rc));
        sys::exit(127);
    }
    sys::close(r);
    io::write_all(w, text.as_bytes()); // fails when the pager was left early: not an error
    sys::close(w);
    process::wait(pid as i32)
}

/// Every page below the manual path: (names, section, description).
fn index(paths: &[String]) -> Vec<(Vec<String>, String, String)> {
    let mut v = Vec::new();
    for root in paths {
        for d in section_dirs(root, None) {
            let dir = fs::join(root, &d);
            let mut files: Vec<String> = fs::read_dir(&dir).unwrap_or_default().into_iter().filter(|e| !e.is_dir()).map(|e| e.name).collect();
            files.sort();
            for f in files {
                let path = fs::join(&dir, &f);
                let Ok(raw) = fs::read(&path) else { continue };
                let data = if inflate::is_gzip(&raw) { match inflate::gunzip(&raw) { Ok(d) => d, Err(_) => continue } } else { raw };
                let text = String::from_utf8_lossy(&data);
                if roff::so_target(&text).is_some() { continue; } // listed with the page it points to
                let sec = file_section(&f).to_string();
                match roff::name_line(&text) {
                    Some((names, desc)) => v.push((names, sec, desc)),
                    None => { let n = f.strip_suffix(".gz").unwrap_or(&f); v.push((vec![n[..n.len().saturating_sub(sec.len() + 1)].to_string()], sec, String::new())); }
                }
            }
        }
    }
    v
}

/// apropos (`exact` false: the keyword anywhere in names or description,
/// letter case ignored) and whatis (`exact`: a page of that name).
fn search(cmd: &str, paths: &[String], section: Option<&str>, words: &[String], exact: bool) -> i32 {
    let idx = index(paths);
    let mut rc = 0;
    for w in words {
        let lw = w.to_lowercase();
        let mut lines: Vec<String> = Vec::new();
        for (names, sec, desc) in &idx {
            if section.map_or(false, |s| !sec.starts_with(s)) { continue; }
            let hit = if exact { names.iter().any(|n| n == w) } else { names.iter().any(|n| n.to_lowercase().contains(&lw)) || desc.to_lowercase().contains(&lw) };
            if hit { let l = format!("{}({}) - {}", names.join(", "), sec, desc); if !lines.contains(&l) { lines.push(l); } }
        }
        lines.sort();
        if lines.is_empty() { eprintln!("{}: {}: nothing appropriate", cmd, w); rc = 1; }
        for l in lines { println!("{}", l); }
    }
    rc
}

fn run(cmd: &str, a: &[String], mut mode: u8) -> i32 {
    let (mut all, mut wflag, mut path, mut pager, mut section): (bool, bool, Option<String>, Option<String>, Option<String>) = (false, false, None, None, None);
    let mut names: Vec<String> = Vec::new();
    let mut i = 1;
    let mut opts = true;
    while i < a.len() {
        let s = a[i].as_str();
        i += 1;
        if !opts || !s.starts_with('-') || s == "-" { names.push(s.to_string()); continue; }
        if s == "--" { opts = false; continue; }
        if s == "--help" { println!("{}", USAGE); return 0; }
        let cs: Vec<char> = s[1..].chars().collect();
        let mut k = 0;
        while k < cs.len() {
            let c = cs[k];
            k += 1;
            match c {
                'a' => all = true,
                'w' => wflag = true,
                'k' => mode = 1,
                'f' => mode = 2,
                'h' => { println!("{}", USAGE); return 0; }
                'M' | 'P' | 's' | 'S' => {
                    let v: String = if k < cs.len() { cs[k..].iter().collect() } else { i += 1; match a.get(i - 1) { Some(v) => v.clone(), None => { eprintln!("{}: option -{} needs an argument", cmd, c); return 1; } } };
                    k = cs.len();
                    match c { 'M' => path = Some(v), 'P' => pager = Some(v), _ => section = Some(v) }
                }
                _ => { eprintln!("{}: unknown option -{}\n{}", cmd, c, USAGE); return 1; }
            }
        }
    }
    let paths = manpath(path.as_deref());
    if mode != 0 {
        if names.is_empty() { eprintln!("usage: {} keyword ...", if mode == 1 { "apropos" } else { "whatis" }); return 1; }
        return search(cmd, &paths, section.as_deref(), &names, mode == 2);
    }
    if section.is_none() && names.len() > 1 && is_section(&names[0]) { section = Some(names.remove(0)); }
    if names.is_empty() { eprintln!("{}", USAGE); return 1; }

    let tty = io::is_tty(1);
    let width = env::var("MANWIDTH").and_then(|w| w.parse::<usize>().ok()).filter(|w| *w >= 20)
        .unwrap_or_else(|| if tty { term::size().0.saturating_sub(2).clamp(40, 100) } else { 78 });
    let os = os_name();
    let opt = roff::Options { width, ansi: tty, os: &os };
    let mut out = String::new();
    let mut rc = 0;
    for n in &names {
        let files = if n.contains('/') { vec![n.clone()] } else {
            let mut f = find(&paths, section.as_deref(), n, all);
            // "man tpkg.8" for "man 8 tpkg"
            if f.is_empty() && section.is_none() { if let Some((base, sec)) = n.rsplit_once('.') { if is_section(sec) && !base.is_empty() { f = find(&paths, Some(sec), base, all); } } }
            f
        };
        if files.is_empty() {
            match &section { Some(s) => eprintln!("man: no manual entry for {} in section {}", n, s), None => eprintln!("man: no manual entry for {}", n) }
            rc = 1;
            continue;
        }
        for f in files.iter().take(if all || n.contains('/') { files.len() } else { 1 }) {
            if wflag { println!("{}", f); continue; }
            match load(f) {
                Ok(src) => { if !out.is_empty() { out.push('\n'); } out.push_str(&roff::render(&src, &opt).text); }
                Err(e) => { eprintln!("man: {}", e); rc = 1; }
            }
        }
    }
    if out.is_empty() { return rc; }
    if !tty { print!("{}", out); return rc; }
    let pager = pager.or_else(|| env::var("MANPAGER").filter(|p| !p.is_empty())).or_else(|| env::var("PAGER").filter(|p| !p.is_empty())).unwrap_or_else(|| "less".to_string());
    page_out(&out, &pager);
    rc
}

pub fn man(a: &[String]) -> i32 { run("man", a, 0) }
pub fn apropos(a: &[String]) -> i32 { run("apropos", a, 1) }
pub fn whatis(a: &[String]) -> i32 { run("whatis", a, 2) }
