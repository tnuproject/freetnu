//! The commands inside the shell.
use crate::parse::is_name;
use crate::{Shell, Stop};
use alloc::rc::Rc;
use tnu::posix::{self, quote};
use tnu::prelude::*;
use tnu::sys::{self, Sig};
use tnu::{fs, process, term};

pub const SPECIAL: [&str; 15] = [":", ".", "break", "continue", "eval", "exec", "exit", "export", "readonly", "return", "set", "shift", "times", "trap", "unset"];
pub const BUILTINS: [&str; 50] = [":", ".", "break", "continue", "eval", "exec", "exit", "export", "readonly", "return", "set", "shift", "times", "trap", "unset",
    "[", "alias", "bg", "builtin", "cd", "command", "declare", "echo", "false", "fg", "getopts", "hash", "help", "history", "jobs", "kill", "let", "local", "logout", "printf", "pwd",
    "read", "shopt", "source", "test", "true", "type", "typeset", "ulimit", "umask", "unalias", "wait", "disown", "bind", "enable"];

/// -t, -P...: the word split into its letters; false if one is not in `ok`.
fn letters(a: &str, ok: &str) -> bool { a.len() > 1 && a.starts_with('-') && a[1..].chars().all(|c| ok.contains(c)) }

impl Shell {
    fn bad(&self, name: &str, m: &str, st: i32) -> i32 { self.error(&format!("{}: {}", name, m)); st }

    pub fn builtin(&mut self, a: &[String]) -> i32 {
        let name = a[0].as_str();
        let arg = |i: usize| a.get(i).map(|s| s.as_str());
        match name {
            ":" | "true" | "hash" | "bind" | "enable" | "shopt" => 0,
            "false" => 1,
            "[" | "test" => posix::test(name, &a[1..]),
            "echo" => {
                let (mut nl, mut esc, mut i) = (true, false, 1);
                while i < a.len() && letters(&a[i], "neE") { for c in a[i][1..].chars() { match c { 'n' => nl = false, 'e' => esc = true, _ => esc = false } } i += 1; }
                let mut s = a[i..].join(" ");
                if esc { let (t, stop) = posix::unescape(&s, true); s = t; nl &= !stop; }
                if nl { s.push('\n'); }
                self.output(name, &s)
            }
            "printf" => {
                let (var, k) = if arg(1) == Some("-v") { (a.get(2).cloned(), 3) } else { (None, if arg(1) == Some("--") { 2 } else { 1 }) };
                let Some(f) = arg(k) else { return self.bad(name, "missing format", 2) };
                let (s, errs) = posix::printf(f, &a[k + 1..]);
                let st = match var { Some(v) => self.assign(&v, &s).is_err() as i32, None => self.output(name, &s) };
                for e in &errs { self.bad(name, e, 1); }
                if errs.is_empty() { st } else { 1 }
            }
            "pwd" => { let p = if arg(1) == Some("-P") { sys::getcwd() } else { self.get("PWD") }; self.output(name, &(p + "\n")) }
            "cd" => self.cd(a),
            "exit" | "logout" => { let c = match arg(1) { None => self.last, Some(s) => s.parse().unwrap_or_else(|_| self.bad(name, &format!("{}: not a number", s), 2)) }; self.stop = Some(Stop::Exit(c & 0xff)); c & 0xff }
            "return" => { let c = arg(1).and_then(|s| s.parse::<i32>().ok()).unwrap_or(self.last) & 0xff; self.stop = Some(Stop::Return(c)); c }
            "break" | "continue" => {
                let Some(n) = arg(1).map_or(Some(1), |s| s.parse::<u32>().ok()).filter(|n| *n > 0) else { return self.bad(name, "bad number", 2) };
                if self.loops > 0 { let n = n.min(self.loops); self.stop = Some(if name == "break" { Stop::Break(n) } else { Stop::Continue(n) }); }
                0
            }
            "shift" => {
                let Some(n) = arg(1).map_or(Some(1), |s| s.parse::<usize>().ok()) else { return self.bad(name, "bad number", 2) };
                if n >= self.args.len() { return self.bad(name, "not that many arguments", 1); }
                self.args.drain(1..1 + n);
                0
            }
            "eval" => { let s = a[1..].join(" "); self.run_str(&s) }
            "." | "source" => {
                let Some(f) = arg(1) else { return self.bad(name, "file name expected", 2) };
                let p = if f.contains('/') { f.to_string() } else { self.find(f).unwrap_or(f.to_string()) };
                match fs::read_to_string(&p) {
                    Ok(s) => {
                        let old = if a.len() > 2 { let mut n = vec![self.args[0].clone()]; n.extend_from_slice(&a[2..]); Some(core::mem::replace(&mut self.args, n)) } else { None };
                        let line = self.line;
                        let mut st = self.run_str(&s);
                        self.line = line;
                        if let Some(o) = old { self.args = o; }
                        if let Some(Stop::Return(c)) = self.stop { self.stop = None; st = c; }
                        st
                    }
                    Err(e) => { let m = format!("{}: {}", f, sys::strerror(e)); if name == "." { let _: Result<(), ()> = self.fail(&m); 2 } else { self.bad(name, &m, 1) } }
                }
            }
            "exec" => {
                let mut v = &a[1..];
                if v.first().is_some_and(|s| s == "--") { v = &v[1..]; }
                if v.is_empty() { return 0; }
                let was = self.interactive;
                if was { crate::exec::shell_signals(false); }
                let c = self.exec(v);
                if was { crate::exec::shell_signals(true); } else { self.stop = Some(Stop::Exit(c)); }
                c
            }
            "export" | "readonly" => {
                let ro = name == "readonly";
                let (mut un, mut i) = (false, 1);
                while i < a.len() && letters(&a[i], "pnf") { un |= a[i].contains('n'); i += 1; }
                if i == a.len() {
                    let s: String = self.vars.iter().filter(|(_, v)| if ro { v.readonly } else { v.exported }).map(|(k, v)| match &v.val { Some(x) => format!("{} {}={}\n", name, k, quote(x)), None => format!("{} {}\n", name, k) }).collect();
                    return self.output(name, &s);
                }
                self.declare(name, &a[i..], |sh, k| if ro { sh.vars.entry(k.to_string()).or_default().readonly = true } else if un { if let Some(v) = sh.vars.get_mut(k) { v.exported = false; } tnu::env::remove_var(k); } else { sh.export(k) })
            }
            "local" | "declare" | "typeset" => {
                if name == "local" && self.locals.is_empty() { return self.bad(name, "only inside a function", 1); }
                let (mut x, mut r, mut int, mut global, mut i) = (false, false, false, false, 1);
                while i < a.len() && (a[i].starts_with('-') || a[i].starts_with('+')) {
                    for c in a[i][1..].chars() { match c { 'x' => x = true, 'r' => r = true, 'i' => int = true, 'g' => global = true, 'p' | '-' | 'l' | 'u' => {} 'f' | 'F' => { let s: String = self.funcs.keys().map(|k| format!("{}\n", k)).collect(); return self.output(name, &s); } _ => return self.bad(name, &format!("{}: not supported", a[i]), 2) } }
                    i += 1;
                }
                if i == a.len() && name != "local" { return self.list_vars(); }
                if !self.locals.is_empty() && !global {
                    for kv in &a[i..] {
                        let k = kv.split('=').next().unwrap().trim_end_matches('+').to_string();
                        if !is_name(&k) || self.locals.last().unwrap().iter().any(|l| l.0 == k) { continue; }
                        let old = self.vars.get(&k).cloned();
                        // the new one starts unset but keeps the export mark
                        if !kv.contains('=') { if let Some(v) = self.vars.get_mut(&k) { v.val = None; } }
                        self.locals.last_mut().unwrap().push((k, old));
                    }
                }
                let mut args = a[i..].to_vec();
                if int { for kv in &mut args { if let Some((k, v)) = kv.clone().split_once('=') { let Ok(n) = self.calc(v, 0) else { return 1 }; *kv = format!("{}={}", k, n); } } }
                self.declare(name, &args, |sh, k| { if x { sh.export(k); } if r { sh.vars.entry(k.to_string()).or_default().readonly = true; } })
            }
            "unset" => {
                let (mut funcs, mut i) = (false, 1);
                while i < a.len() && letters(&a[i], "fv") { funcs = a[i].contains('f'); i += 1; }
                for k in &a[i..] { if funcs { self.funcs.remove(k); } else if self.vars.contains_key(k) { if self.unset(k).is_err() { return 1; } } else { self.funcs.remove(k); } }
                0
            }
            "set" => {
                if a.len() == 1 { return self.list_vars(); }
                let mut i = 1;
                while i < a.len() {
                    let w = &a[i];
                    if w == "--" { i += 1; self.args.truncate(1); break; }
                    if w == "-" { self.opts.xtrace = false; self.opts.verbose = false; i += 1; break; }
                    let on = w.starts_with('-');
                    if w.len() < 2 || !(on || w.starts_with('+')) { break; }
                    for c in w[1..].chars() {
                        if c != 'o' { if !self.set_opt(c, on) { return self.bad(name, &format!("-{}: no such option", c), 2); } continue; }
                        i += 1;
                        match a.get(i) {
                            Some(n) => if !self.set_long(n, on) { return self.bad(name, &format!("{}: no such option", n), 2); },
                            None => { let f = self.flags(); let s: String = Self::LONG.iter().map(|(n, c)| format!("{:<16}{}\n", n, if f.contains(*c) || (*c == '|' && self.opts.pipefail) { "on" } else { "off" })).collect(); return self.output(name, &s); }
                        }
                    }
                    i += 1;
                }
                if i < a.len() { self.args.truncate(1); self.args.extend_from_slice(&a[i..]); }
                0
            }
            "alias" => {
                if a.len() == 1 { let s: String = self.aliases.iter().map(|(k, v)| format!("alias {}={}\n", k, quote(v))).collect(); return self.output(name, &s); }
                let mut st = 0;
                for kv in &a[1..] {
                    match kv.split_once('=') {
                        Some((k, v)) => { Rc::make_mut(&mut self.aliases).insert(k.to_string(), v.to_string()); }
                        None => match self.aliases.get(kv).cloned() { Some(v) => { self.output(name, &format!("alias {}={}\n", kv, quote(&v))); } None => st = self.bad(name, &format!("{}: not found", kv), 1) },
                    }
                }
                st
            }
            "unalias" => { let m = Rc::make_mut(&mut self.aliases); if arg(1) == Some("-a") { m.clear(); return 0; } let mut st = 0; for k in &a[1..] { if m.remove(k).is_none() { st = 1; } } st }
            "history" => {
                if arg(1) == Some("-c") { self.history.clear(); return 0; }
                let n = arg(1).and_then(|s| s.parse().ok()).unwrap_or(usize::MAX);
                let s: String = self.history.iter().enumerate().skip(self.history.len().saturating_sub(n)).map(|(i, h)| format!("{:5}  {}\n", i + 1, h)).collect();
                self.output(name, &s)
            }
            "command" | "builtin" | "type" => {
                let (mut i, mut short, mut long) = (1, false, name == "type");
                let (mut only_path, mut word) = (false, false);
                while i < a.len() && letters(&a[i], "pvVtaPf") { for c in a[i][1..].chars() { match c { 'v' => short = true, 'V' => long = true, 't' => word = true, 'P' => only_path = true, _ => {} } } i += 1; }
                if a.get(i).is_some_and(|s| s == "--") { i += 1; }
                if short || long {
                    let mut st = 0;
                    for n in &a[i..] { match self.describe(n, short, word, only_path) { Some(s) => { self.output(name, &(s + "\n")); } None => { if long && !word && !only_path { self.bad(name, &format!("{}: not found", n), 1); } st = 1; } } }
                    return st;
                }
                let v = &a[i..];
                if v.is_empty() { return 0; }
                if BUILTINS.contains(&v[0].as_str()) { return self.builtin(v); }
                if name == "builtin" { return self.bad(name, &format!("{}: not a built-in", v[0]), 1); }
                let at_prompt = self.interactive;
                let pid = self.fork();
                if pid == 0 { if at_prompt { sys::setpgid(0, 0); term::set_foreground(sys::getpid()); } self.traps.remove(&0); let c = self.exec(v); sys::exit(c); }
                if pid < 0 { return self.bad(name, "cannot fork", 1); }
                let st = self.wait_child(pid as i32);
                if at_prompt { term::set_foreground(self.pgid); term::cooked(); }
                st
            }
            "let" => { let mut v = 0; for e in &a[1..] { match self.calc(e, 0) { Ok(n) => v = n, Err(()) => return self.last } } (v == 0) as i32 }
            "read" => self.read(a),
            "getopts" => self.getopts(a),
            "umask" => {
                let old = sys::umask(0);
                sys::umask(old);
                match arg(1) {
                    None => self.output(name, &format!("{:04o}\n", old)),
                    Some("-S") => { let p = |s: u32| { let m = !old >> s & 7; format!("{}{}{}", if m & 4 != 0 { "r" } else { "" }, if m & 2 != 0 { "w" } else { "" }, if m & 1 != 0 { "x" } else { "" }) }; self.output(name, &format!("u={},g={},o={}\n", p(6), p(3), p(0))) }
                    Some(s) => match u32::from_str_radix(s, 8) { Ok(m) if m < 0o1000 => { sys::umask(m); 0 } _ => self.bad(name, &format!("{}: not an octal mode", s), 1) },
                }
            }
            "ulimit" => self.ulimit(a),
            "times" => { let t = sys::times(); let f = |t: u64| format!("{}m{}.{:02}s", t / 6000, t / 100 % 60, t % 100); self.output(name, &format!("{} {}\n{} {}\n", f(t[0]), f(t[1]), f(t[2]), f(t[3]))) }
            "trap" => self.trap(a),
            "jobs" => { self.poll_jobs(); if arg(1) == Some("-p") { for j in &self.jobs { println!("{}", j.pids[0]); } } else { for j in &self.jobs { Self::show_job(j); } } self.jobs.retain(|j| j.status.is_none()); 0 }
            "disown" => { match arg(1).map(|s| self.job(s)) { Some(Some(k)) => { self.jobs.remove(k); } Some(None) => return self.bad(name, "no such job", 1), None => { self.jobs.pop(); } } 0 }
            "fg" | "bg" => {
                let k = match arg(1) { Some(s) => self.job(s), None => self.jobs.len().checked_sub(1) };
                let Some(k) = k else { return self.bad(name, "no such job", 1) };
                let p = self.jobs[k].pids[0];
                self.poll_jobs();
                if name == "bg" {
                    if self.jobs[k].stopped { self.jobs[k].stopped = false; println!("[{}] {} &", self.jobs[k].n, self.jobs[k].text); tnu::io::flush(); sys::kill(-p, 18); }
                    return 0;
                }
                println!("{}", self.jobs[k].text);
                tnu::io::flush();
                if self.interactive { term::set_foreground(p); }
                self.jobs[k].stopped = false;
                sys::kill(-p, 18);
                let pids = self.jobs[k].pids.clone();
                let st = match self.jobs[k].status { Some(s) => s, None => self.wait_group(&pids, Some(k)) };
                if self.interactive { term::set_foreground(self.pgid); term::cooked(); }
                if !self.jobs[k].stopped { self.jobs.remove(k); }
                st
            }
            "wait" => self.wait(a),
            "kill" => self.kill(a),
            "help" => {
                println!("\x1b[1mtsh\x1b[0m, the FreeTNU shell: the POSIX shell language with bash's usual additions.\n");
                println!("Built in: {}\n", BUILTINS.join(" "));
                println!("Keys: arrows, Home/End, ^A ^E ^U ^K ^W ^L ^C ^D; up and down for history, Tab completes. !! repeats, !N runs line N.");
                0
            }
            _ => 127,
        }
    }

    fn output(&self, name: &str, s: &str) -> i32 {
        print!("{}", s);
        tnu::io::flush();
        match tnu::io::output_error() { Some(e) => self.bad(name, &format!("write error: {}", sys::strerror(e)), 1), None => 0 }
    }

    fn list_vars(&self) -> i32 { let s: String = self.vars.iter().filter_map(|(k, v)| v.val.as_ref().map(|x| format!("{}={}\n", k, quote(x)))).collect(); self.output("set", &s) }

    fn declare(&mut self, name: &str, a: &[String], mark: impl Fn(&mut Shell, &str)) -> i32 {
        for kv in a {
            let (k, v) = match kv.split_once('=') { Some((k, v)) => (k, Some(v)), None => (kv.as_str(), None) };
            let (k, add) = match k.strip_suffix('+') { Some(k) if v.is_some() => (k, true), _ => (k, false) };
            if !is_name(k) { return self.bad(name, &format!("{}: not a name", kv), 1); }
            if let Some(v) = v { let v = if add { self.get(k) + v } else { v.to_string() }; if self.assign(k, &v).is_err() { return 1; } }
            mark(self, k);
        }
        // export x=$(false) tells what the substitution did only through $?
        0
    }

    fn describe(&self, n: &str, short: bool, word: bool, only_path: bool) -> Option<String> {
        let say = |kind: &str, s: String, l: String| Some(if word { kind.to_string() } else if short { s } else { l });
        if !only_path {
            if let Some(v) = self.aliases.get(n) { return say("alias", format!("alias {}={}", n, quote(v)), format!("{} is an alias for {}", n, v)); }
            if ["if", "then", "else", "elif", "fi", "for", "while", "until", "do", "done", "case", "esac", "in", "{", "}", "!", "[[", "function", "time"].contains(&n) { return say("keyword", n.to_string(), format!("{} is a shell keyword", n)); }
            if self.funcs.contains_key(n) { return say("function", n.to_string(), format!("{} is a function", n)); }
            if BUILTINS.contains(&n) { return say("builtin", n.to_string(), format!("{} is a shell builtin", n)); }
        }
        let p = self.find(n).filter(|p| sys::stat(p).is_ok_and(|s| s.is_file() && s.mode & 0o111 != 0))?;
        if only_path { return Some(p); }
        say("file", p.clone(), format!("{} is {}", n, p))
    }

    fn cd(&mut self, a: &[String]) -> i32 {
        let (mut phys, mut i) = (false, 1);
        while i < a.len() && letters(&a[i], "LP") { phys = a[i].ends_with('P'); i += 1; }
        if a.get(i).is_some_and(|s| s == "--") { i += 1; }
        let mut show = false;
        let to = match a.get(i).map(|s| s.as_str()) {
            None => match self.var("HOME") { Some(h) if !h.is_empty() => h, _ => return self.bad("cd", "HOME is not set", 1) },
            Some("-") => { show = true; match self.var("OLDPWD") { Some(o) => o, None => return self.bad("cd", "OLDPWD is not set", 1) } }
            Some(p) => p.to_string(),
        };
        let mut to = to;
        if !to.starts_with('/') && !to.starts_with("./") && !to.starts_with("../") && to != "." && to != ".." {
            for d in self.get("CDPATH").split(':').filter(|d| !d.is_empty()) { let p = fs::join(d, &to); if fs::is_dir(&p) { to = p; show = true; break; } }
        }
        let old = self.get("PWD");
        // the path as typed: .. undoes the last name, even a symbolic link
        let full = if to.starts_with('/') { to.clone() } else { format!("{}/{}", old, to) };
        let mut parts: Vec<&str> = Vec::new();
        for p in full.split('/') { match p { "" | "." => {} ".." => { parts.pop(); } p => parts.push(p) } }
        let logical = format!("/{}", parts.join("/"));
        let mut r = if phys { -2 } else { sys::chdir(&logical) };
        let mut pwd = logical;
        if r < 0 { r = sys::chdir(&to); pwd = sys::getcwd(); }
        if r < 0 { return self.bad("cd", &format!("{}: {}", to, sys::strerror(r)), 1); }
        let _ = self.assign("OLDPWD", &old);
        let _ = self.assign("PWD", &pwd);
        if show { println!("{}", pwd); }
        0
    }

    fn read(&mut self, a: &[String]) -> i32 {
        let (mut raw, mut silent, mut prompt, mut delim, mut count, mut timeout, mut fd) = (false, false, String::new(), b'\n', usize::MAX, None, 0);
        let mut i = 1;
        while i < a.len() && a[i].starts_with('-') && a[i].len() > 1 {
            if a[i] == "--" { i += 1; break; }
            let c: Vec<char> = a[i][1..].chars().collect();
            let mut k = 0;
            while k < c.len() {
                match c[k] {
                    'r' => raw = true, 's' => silent = true, 'e' => {}
                    o @ ('p' | 'd' | 'n' | 'N' | 't' | 'u') => {
                        let v: String = if k + 1 < c.len() { c[k + 1..].iter().collect() } else { i += 1; match a.get(i) { Some(v) => v.clone(), None => return self.bad("read", &format!("-{}: value expected", o), 2) } };
                        match o { 'p' => prompt = v, 'd' => delim = v.bytes().next().unwrap_or(0), 'n' | 'N' => count = v.parse().unwrap_or(1), 'u' => fd = v.parse().unwrap_or(0), _ => timeout = v.parse::<f64>().ok() }
                        break;
                    }
                    o => return self.bad("read", &format!("-{}: no such option", o), 2),
                }
                k += 1;
            }
            i += 1;
        }
        let names: Vec<String> = if i < a.len() { a[i..].to_vec() } else { vec![String::from("REPLY")] };
        if let Some(n) = names.iter().find(|n| !is_name(n)) { return self.bad("read", &format!("{}: not a name", n), 2); }
        let tty = tnu::io::is_tty(fd);
        if !prompt.is_empty() && tty { tnu::io::flush(); eprint!("{}", prompt); }
        let mode = term::get_mode();
        if tty && (silent || count != usize::MAX) { term::set_mode(if count != usize::MAX { mode & !term::MODE_CANON } else { mode } & if silent { !term::MODE_ECHO } else { !0 }); }
        let end = timeout.map(|t| sys::clock_monotonic_ms() + (t * 1000.0) as u64);
        // bytes, and whether a backslash protected them
        let (mut b, mut ended, mut late): (Vec<(u8, bool)>, bool, bool) = (Vec::new(), false, false);
        let mut quoted = false;
        while b.len() < count {
            if let Some(e) = end {
                let left = e.saturating_sub(sys::clock_monotonic_ms());
                let mut p = [fd as u32, 1u32]; // struct pollfd: fd, events POLLIN
                if unsafe { sys::syscall3(7, p.as_mut_ptr() as u64, 1, left) } <= 0 { late = true; break; }
            }
            let mut c = [0u8];
            let n = sys::read(fd, &mut c);
            if n == -4 { self.run_traps(); if self.stop.is_some() { break; } continue; }
            if n <= 0 { break; }
            if quoted { quoted = false; if c[0] != b'\n' { b.push((c[0], true)); } continue; }
            if c[0] == delim { ended = true; break; }
            if c[0] == b'\\' && !raw { quoted = true; continue; }
            if c[0] != 0 { b.push((c[0], false)); }
        }
        if b.len() >= count { ended = true; }
        if tty { term::set_mode(mode); if silent && ended { eprintln!(); } }
        let ifs = self.var("IFS").unwrap_or(String::from(" \t\n")).into_bytes();
        let sep = |c: &(u8, bool)| !c.1 && ifs.contains(&c.0);
        let white = |c: &(u8, bool)| sep(c) && c.0.is_ascii_whitespace();
        let text = |v: &[(u8, bool)]| String::from_utf8_lossy(&v.iter().map(|c| c.0).collect::<Vec<_>>()).into_owned();
        let mut pos = 0;
        for (k, n) in names.iter().enumerate() {
            while a.len() > i && b.get(pos).is_some_and(white) { pos += 1; }
            let v = if k + 1 == names.len() {
                let mut e = b.len();
                if a.len() > i {
                    while e > pos && white(&b[e - 1]) { e -= 1; }
                    // one field left, ended by a separator: that goes too
                    if e > pos && sep(&b[e - 1]) && b[pos..e - 1].iter().all(|c| !sep(c)) { e -= 1; }
                }
                text(&b[pos..e])
            } else {
                let e = b[pos..].iter().position(sep).map_or(b.len(), |x| pos + x);
                let v = text(&b[pos..e]);
                pos = e;
                while b.get(pos).is_some_and(white) { pos += 1; }
                if b.get(pos).is_some_and(|c| sep(c)) && (pos == e || !white(&b[pos])) { pos += 1; }
                v
            };
            if self.assign(n, &v).is_err() { return 1; }
        }
        if late { 142 } else { !ended as i32 }
    }

    fn getopts(&mut self, a: &[String]) -> i32 {
        if a.len() < 3 { return self.bad("getopts", "usage: getopts OPTIONS NAME [ARG...]", 2); }
        let (opts, name) = (&a[1], &a[2]);
        let args: Vec<String> = if a.len() > 3 { a[3..].to_vec() } else { self.args[1..].to_vec() };
        let mut ind: usize = self.get("OPTIND").parse().unwrap_or(1).max(1);
        let mut at = self.getopt.max(1);
        let quiet = opts.starts_with(':');
        let word: Vec<char> = args.get(ind - 1).map_or(Vec::new(), |w| w.chars().collect());
        if word.len() < 2 || word[0] != '-' || (at == 1 && word == ['-', '-']) {
            if word == ['-', '-'] { ind += 1; }
            let _ = self.assign("OPTIND", &format!("{}", ind));
            let _ = self.assign(name, "?");
            return 1;
        }
        let c = word[at.min(word.len() - 1)];
        at += 1;
        let done = at >= word.len();
        let known = if c == ':' { None } else { opts.chars().skip(quiet as usize).position(|o| o == c).map(|p| p + quiet as usize) };
        let _ = self.unset("OPTARG");
        let mut out = c.to_string();
        let mut next = if done { ind += 1; 0 } else { at };
        match known {
            None => { out = String::from("?"); if quiet { let _ = self.assign("OPTARG", &c.to_string()); } else { self.error(&format!("-{}: no such option", c)); } }
            Some(p) if opts.chars().nth(p + 1) == Some(':') => {
                let v = if !done { ind += 1; Some(word[at..].iter().collect::<String>()) } else { let v = args.get(ind - 1).cloned(); if v.is_some() { ind += 1; } v };
                next = 0;
                match v {
                    Some(v) => { let _ = self.assign("OPTARG", &v); }
                    None if quiet => { out = String::from(":"); let _ = self.assign("OPTARG", &c.to_string()); }
                    None => { out = String::from("?"); self.error(&format!("-{}: value expected", c)); }
                }
            }
            _ => {}
        }
        let _ = self.assign("OPTIND", &format!("{}", ind));
        self.getopt = next;
        self.assign(name, &out).is_err() as i32
    }

    fn ulimit(&mut self, a: &[String]) -> i32 {
        const L: [(char, u32, u64, &str); 9] = [('c', 4, 512, "core file size (blocks)"), ('d', 2, 1024, "data size (KiB)"), ('f', 1, 512, "file size (blocks)"), ('l', 8, 1024, "locked memory (KiB)"), ('n', 7, 1, "open files"), ('s', 3, 1024, "stack size (KiB)"), ('t', 0, 1, "CPU time (seconds)"), ('u', 6, 1, "processes"), ('v', 9, 1024, "address space (KiB)")];
        let (mut which, mut hard, mut soft, mut all, mut value) = ('f', false, false, false, None);
        for w in &a[1..] { if w.starts_with('-') { for c in w[1..].chars() { match c { 'H' => hard = true, 'S' => soft = true, 'a' => all = true, c => which = c } } } else { value = Some(w.clone()); } }
        let show = |v: u64, unit: u64| if v == u64::MAX { String::from("unlimited") } else { format!("{}", v / unit) };
        if all { let mut s = String::new(); for (c, r, u, t) in L { if let Ok(v) = sys::rlimit(r, None) { s.push_str(&format!("-{}  {:<26}{}\n", c, t, show(v[hard as usize], u))); } } return self.output("ulimit", &s); }
        let Some((_, r, unit, _)) = L.iter().find(|l| l.0 == which) else { return self.bad("ulimit", &format!("-{}: no such limit", which), 2) };
        let old = match sys::rlimit(*r, None) { Ok(o) => o, Err(e) => return self.bad("ulimit", sys::strerror(e), 1) };
        let Some(v) = value else { return self.output("ulimit", &(show(old[hard as usize], *unit) + "\n")) };
        let v = match v.as_str() { "unlimited" => u64::MAX, "hard" => old[1], "soft" => old[0], s => match s.parse::<u64>() { Ok(n) => n.saturating_mul(*unit), Err(_) => return self.bad("ulimit", &format!("{}: not a number", s), 2) } };
        let both = hard == soft;
        match sys::rlimit(*r, Some([if soft || both { v } else { old[0] }, if hard || both { v } else { old[1] }])) { Ok(_) => 0, Err(e) => self.bad("ulimit", sys::strerror(e), 1) }
    }

    fn trap(&mut self, a: &[String]) -> i32 {
        let v = if a.get(1).is_some_and(|s| s == "--" || s == "-p") { &a[2..] } else { &a[1..] };
        if v.is_empty() { let s: String = self.traps.iter().map(|(n, t)| format!("trap -- '{}' {}\n", t.replace('\'', "'\\''"), posix::SIGNALS.get(*n as usize).copied().unwrap_or("?"))).collect(); return self.output("trap", &s); }
        // "trap INT": a signal and no command resets it
        let (cmd, sigs) = if v.len() == 1 || v[0].parse::<i32>().is_ok() { (None, v) } else if v[0] == "-" { (None, &v[1..]) } else { (Some(v[0].clone()), &v[1..]) };
        let mut st = 0;
        for s in sigs {
            let Some(n) = posix::signal_number(s) else { if !matches!(s.as_str(), "ERR" | "DEBUG" | "RETURN") { st = self.bad("trap", &format!("{}: no such signal", s), 1); } continue };
            // ignored when the shell started: stays so
            if n > 0 && !self.traps.contains_key(&n) && !self.interactive && sys::is_ignored(n) { continue; }
            match &cmd {
                None => { self.traps.remove(&n); if n > 0 { sys::signal(n, if !self.interactive { Sig::Default } else if n == 2 { Sig::Catch } else if [3, 15, 20, 21, 22].contains(&n) { Sig::Ignore } else { Sig::Default }); } }
                Some(c) => { self.traps.insert(n, c.clone()); if n > 0 { sys::signal(n, if c.is_empty() { Sig::Ignore } else { Sig::Catch }); } }
            }
        }
        st
    }

    /// %N, %%, %+, %-, %text or a pid: the place in the list.
    fn job(&self, s: &str) -> Option<usize> {
        let Some(j) = s.strip_prefix('%') else { let p: i32 = s.parse().ok()?; return self.jobs.iter().position(|j| j.pids.contains(&p)) };
        match j { "" | "%" | "+" => self.jobs.len().checked_sub(1), "-" => self.jobs.len().checked_sub(2), j => match j.parse::<usize>() { Ok(n) => self.jobs.iter().position(|x| x.n == n), Err(_) => self.jobs.iter().position(|x| x.text.starts_with(j)) } }
    }

    fn wait(&mut self, a: &[String]) -> i32 {
        let which: Vec<Option<usize>> = if a.len() == 1 { (0..self.jobs.len()).map(Some).collect() } else { a[1..].iter().filter(|s| *s != "-n").map(|s| self.job(s)).collect() };
        let mut st = 0;
        let mut done = Vec::new();
        for k in which {
            let Some(k) = k else { st = 127; continue };
            while self.jobs[k].status.is_none() {
                let p = *self.jobs[k].pids.last().unwrap();
                let mut s = 0;
                let r = sys::wait4(p, &mut s, 0);
                if r == p as i64 { self.jobs[k].status = Some(process::exit_code(s)); }
                else if r == -4 { let c = sys::CAUGHT.load(core::sync::atomic::Ordering::SeqCst); if c != 0 { return 128 + c.trailing_zeros() as i32; } }
                else { self.jobs[k].status = Some(127); }
            }
            st = self.jobs[k].status.unwrap();
            done.push(self.jobs[k].n);
        }
        self.jobs.retain(|j| !done.contains(&j.n));
        if a.len() == 1 { 0 } else { st }
    }

    fn kill(&mut self, a: &[String]) -> i32 {
        let (mut sig, mut i) = (15, 1);
        if let Some(o) = a.get(1).filter(|o| o.len() > 1 && o.starts_with('-') && *o != "--") {
            i = 2;
            if o == "-l" {
                let Some(n) = a.get(2) else { let s = posix::SIGNALS[1..].join(" ") + "\n"; return self.output("kill", &s) };
                let r = match n.parse::<i32>() { Ok(n) => posix::SIGNALS.get((if n > 128 { n - 128 } else { n }) as usize).map(|s| s.to_string()), Err(_) => posix::signal_number(n).map(|n| format!("{}", n)) };
                return match r { Some(s) => self.output("kill", &(s + "\n")), None => self.bad("kill", &format!("{}: no such signal", n), 1) };
            }
            let n = if o == "-s" || o == "-n" { i = 3; a.get(2).cloned().unwrap_or_default() } else { o[1..].to_string() };
            sig = match posix::signal_number(&n) { Some(s) => s, None => return self.bad("kill", &format!("{}: no such signal", n), 2) };
        }
        if a.get(i).is_some_and(|s| s == "--") { i += 1; }
        if i >= a.len() { return self.bad("kill", "usage: kill [-SIGNAL] PID | %JOB ...", 2); }
        let mut st = 0;
        for t in &a[i..] {
            let p = if t.starts_with('%') { self.job(t).map(|k| if self.interactive { -self.jobs[k].pids[0] } else { self.jobs[k].pids[0] }) } else { t.parse().ok() };
            let Some(p) = p else { st = self.bad("kill", &format!("{}: no such process or job", t), 1); continue };
            let r = sys::kill(p, sig);
            // a stopped job can only end once it goes on
            if r == 0 && matches!(sig, 1 | 15) && t.starts_with('%') { sys::kill(p, 18); }
            if r < 0 { st = self.bad("kill", &format!("{}: {}", t, sys::strerror(r)), 1); }
        }
        st
    }
}
