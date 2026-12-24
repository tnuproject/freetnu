//! tsh: the FreeTNU shell, /bin/sh. The POSIX shell language, plus what
//! people and scripts expect from bash: [[ ]], (( )), local, <<<, &>,
//! $'...', ${v/a/b}, history and completion. No arrays: scripts that need
//! them need the bash package.
//!
//! parse.rs: text to commands; expand.rs: words to fields; exec.rs: running;
//! builtin.rs: the commands inside the shell; edit.rs: the line editor.
#![no_std]
#![no_main]
extern crate alloc;
use alloc::rc::Rc;
use parse::{Cmd, PErr, Parser};
use tnu::collections::BTreeMap;
use tnu::prelude::*;
use tnu::term::Keys;
use tnu::{env, fs, sys, term};

mod builtin;
mod edit;
mod exec;
mod expand;
mod parse;

tnu::entry!(main);

#[derive(Clone, Default)]
pub struct Var { pub val: Option<String>, pub exported: bool, pub readonly: bool }

/// Why the commands that follow are not run.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Stop { Break(u32), Continue(u32), Return(i32), Exit(i32), /// back to the prompt
    Abort }

#[derive(Clone, Default)]
pub struct Opts { pub errexit: bool, pub nounset: bool, pub xtrace: bool, pub noglob: bool, pub noexec: bool, pub allexport: bool, pub noclobber: bool, pub verbose: bool, pub pipefail: bool }

pub struct Job { pub n: usize, pub pids: Vec<i32>, pub text: String, pub status: Option<i32>, /// by a signal (^Z)
    pub stopped: bool }

pub struct Shell {
    pub vars: BTreeMap<String, Var>,
    /// environment entries that are no shell variables, passed on as they are
    pub foreign: Vec<String>,
    pub aliases: Rc<BTreeMap<String, String>>,
    pub funcs: BTreeMap<String, Rc<Cmd>>,
    /// $0, $1, ...
    pub args: Vec<String>,
    pub last: i32,
    /// status of the last $(...) in the command being run
    pub subst: Option<i32>,
    pub history: Vec<String>,
    pub interactive: bool,
    pub pid: i32,
    pub pgid: i32,
    pub stop: Option<Stop>,
    pub opts: Opts,
    /// commands whose failure is being looked at: set -e does not apply
    pub tested: u32,
    pub loops: u32,
    pub calls: u32,
    /// what `local` hid, per function being run
    pub locals: Vec<Vec<(String, Option<Var>)>>,
    pub traps: BTreeMap<i32, String>,
    pub in_trap: bool,
    pub jobs: Vec<Job>,
    pub bg: i32,
    /// the command line being run, for the list of jobs
    pub now: String,
    pub line: u32,
    pub getopt: usize,
    pub start: u64,
}

impl Shell {
    pub fn var(&self, k: &str) -> Option<String> { self.vars.get(k).and_then(|v| v.val.clone()) }
    pub fn get(&self, k: &str) -> String { self.lookup(k).unwrap_or_default() }

    /// Any parameter: special, positional or variable.
    pub fn lookup(&self, k: &str) -> Option<String> {
        Some(match k {
            "?" => format!("{}", self.last),
            "$" => format!("{}", self.pid),
            "!" => return if self.bg > 0 { Some(format!("{}", self.bg)) } else { None },
            "#" => format!("{}", self.args.len() - 1),
            "-" => self.flags(),
            "@" | "*" => self.args[1..].join(" "),
            "RANDOM" => { let mut b = [0u8; 2]; if let Ok(f) = fs::File::open("/dev/urandom") { sys::read(f.fd, &mut b); } format!("{}", u16::from_le_bytes(b) % 32768) }
            "LINENO" => format!("{}", self.line),
            "PPID" => format!("{}", sys::getppid()),
            "SECONDS" => format!("{}", (sys::clock_monotonic_ms() - self.start) / 1000),
            "UID" => format!("{}", sys::getuid()),
            "EUID" => format!("{}", sys::geteuid()),
            _ if k.as_bytes().first().is_some_and(|c| c.is_ascii_digit()) => return k.parse::<usize>().ok().and_then(|n| self.args.get(n).cloned()),
            _ => return self.var(k),
        })
    }

    pub fn flags(&self) -> String {
        let o = &self.opts;
        [(o.allexport, 'a'), (o.errexit, 'e'), (o.noglob, 'f'), (self.interactive, 'i'), (o.nounset, 'u'), (o.verbose, 'v'), (o.xtrace, 'x'), (o.noclobber, 'C')].iter().filter(|f| f.0).map(|f| f.1).collect()
    }

    pub fn assign(&mut self, k: &str, v: &str) -> expand::Res<()> {
        let all = self.opts.allexport;
        let e = self.vars.entry(k.to_string()).or_default();
        if e.readonly { return self.fail(&format!("{}: is read only", k)); }
        e.val = Some(v.to_string());
        e.exported |= all;
        if k == "OPTIND" { self.getopt = 0; }
        if k == "PATH" || e.exported { env::set_var(k, v); }
        Ok(())
    }
    pub fn export(&mut self, k: &str) {
        let e = self.vars.entry(k.to_string()).or_default();
        e.exported = true;
        if let Some(v) = &e.val { env::set_var(k, v); }
    }
    pub fn unset(&mut self, k: &str) -> expand::Res<()> {
        if self.vars.get(k).is_some_and(|v| v.readonly) { return self.fail(&format!("{}: is read only", k)); }
        self.vars.remove(k);
        env::remove_var(k);
        Ok(())
    }
    /// Put a variable back as it was.
    pub fn restore_var(&mut self, k: &str, v: Option<Var>) {
        env::remove_var(k);
        match v { None => { self.vars.remove(k); } Some(v) => { if v.exported || k == "PATH" { if let Some(s) = &v.val { env::set_var(k, s); } } self.vars.insert(k.to_string(), v); } }
    }
    pub fn envp(&self) -> Vec<String> {
        let mut e = self.foreign.clone();
        for (k, v) in &self.vars { if let (true, Some(s)) = (v.exported, &v.val) { e.push(format!("{}={}", k, s)); } }
        e
    }

    pub fn error(&self, m: &str) {
        tnu::io::flush();
        if self.interactive || self.args[0].is_empty() { eprintln!("tsh: {}", m); } else { eprintln!("{}: line {}: {}", self.args[0], self.line, m); }
    }
    /// An error that ends a script, and at the prompt only the command.
    pub fn fail<T>(&mut self, m: &str) -> expand::Res<T> {
        self.error(m);
        self.last = 2;
        self.stop = Some(if self.interactive { Stop::Abort } else { Stop::Exit(2) });
        Err(())
    }

    /// Run a script, command by command.
    pub fn run_str(&mut self, src: &str) -> i32 {
        let mut p = Parser::new(src);
        self.last = 0;
        while self.stop.is_none() {
            p.aliases = self.aliases.clone();
            match p.next() {
                Ok(None) => break,
                Ok(Some(l)) => { if !self.opts.noexec { self.run_list(&l); } }
                Err(e) => {
                    let m = match e { PErr::Incomplete => String::from("syntax error: unexpected end of file"), PErr::Bad(m) => m };
                    let _: expand::Res<()> = self.fail(&m);
                }
            }
        }
        self.last
    }

    /// The end of the shell: the EXIT trap, then the status.
    pub fn finish(&mut self) -> i32 {
        let mut code = match self.stop.take() { Some(Stop::Exit(c)) => c, _ => self.last };
        if let Some(t) = self.traps.remove(&0) {
            self.last = code;
            self.run_str(&t);
            if let Some(Stop::Exit(c)) = self.stop.take() { code = c; }
        }
        tnu::io::flush();
        code & 0xff
    }
}

fn main() -> i32 {
    let argv = env::args();
    let name = argv.first().cloned().unwrap_or_default();
    let login = name.starts_with('-');
    let mut sh = Shell {
        vars: BTreeMap::new(), foreign: Vec::new(), aliases: Rc::new(BTreeMap::new()), funcs: BTreeMap::new(), args: vec![name], last: 0, subst: None, history: Vec::new(),
        interactive: false, pid: sys::getpid(), pgid: sys::getpgid(), stop: None, opts: Opts::default(), tested: 0, loops: 0, calls: 0, locals: Vec::new(), traps: BTreeMap::new(),
        in_trap: false, jobs: Vec::new(), bg: 0, now: String::new(), line: 1, getopt: 0, start: sys::clock_monotonic_ms(),
    };
    for kv in env::vars() {
        match kv.split_once('=') { Some((k, v)) if parse::is_name(k) => { sh.vars.insert(k.to_string(), Var { val: Some(v.to_string()), exported: true, readonly: false }); } _ => sh.foreign.push(kv) }
    }
    // IFS from the environment is not to be trusted
    sh.vars.insert(String::from("IFS"), Var { val: Some(String::from(" \t\n")), ..Var::default() });
    let set = |sh: &mut Shell, k: &str, v: &str| { let _ = sh.assign(k, v); sh.export(k); };
    if sh.var("PATH").is_none() { set(&mut sh, "PATH", "/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin:/Applications/.bin"); }
    if sh.var("HOME").is_none() { let h = tnu::users::by_uid(sys::getuid()).map(|u| u.home).unwrap_or(String::from("/")); set(&mut sh, "HOME", &h); }
    if sh.var("USER").is_none() { let u = tnu::users::name_of(sys::getuid()); set(&mut sh, "USER", &u); }
    if sh.var("SHELL").is_none() { set(&mut sh, "SHELL", "/bin/tsh"); }
    let pwd = sh.var("PWD").filter(|p| p.starts_with('/') && match (sys::stat(p), sys::stat(".")) { (Ok(a), Ok(b)) => (a.dev, a.ino) == (b.dev, b.ino), _ => false }).unwrap_or_else(sys::getcwd);
    set(&mut sh, "PWD", &pwd);
    let _ = sh.assign("OPTIND", "1");
    let _ = sh.assign("PS4", "+ ");
    let _ = sh.assign("TSH_VERSION", "0.2.0");

    let (mut command, mut stdin, mut login, mut inter) = (false, false, login, false);
    let mut i = 1;
    while i < argv.len() {
        let a = &argv[i];
        if a == "--" || a == "-" { i += 1; break; }
        if a == "--login" { login = true; i += 1; continue; }
        if a.starts_with("--") { i += 1; continue; } // --posix, --norc
        let Some(on) = (match a.chars().next() { Some('-') => Some(true), Some('+') => Some(false), _ => None }) else { break };
        for c in a[1..].chars() {
            match c {
                'c' => command = true, 's' => stdin = true, 'l' => login = true, 'i' => inter = true,
                'o' => { i += 1; let n = argv.get(i).cloned().unwrap_or_default(); if !sh.set_long(&n, on) { eprintln!("tsh: -o {}: no such option", n); return 2; } }
                c => if !sh.set_opt(c, on) { eprintln!("tsh: -{}: no such option", c); return 2; }
            }
        }
        i += 1;
    }
    let mut rest = argv[i.min(argv.len())..].to_vec();
    let mut script = None;
    if command {
        if rest.is_empty() { eprintln!("tsh: -c needs a command"); return 2; }
        script = Some(rest.remove(0));
        if !rest.is_empty() { sh.args = rest; }
    } else if !rest.is_empty() && !stdin {
        // a name without a slash is looked for here, then in PATH
        let f = if !rest[0].contains('/') && !fs::exists(&rest[0]) { sh.find(&rest[0]).unwrap_or(rest[0].clone()) } else { rest[0].clone() };
        match fs::read(&f) {
            Ok(b) => {
                if b.iter().take(256).any(|c| *c == 0) { eprintln!("tsh: {}: not a script", f); return 126; }
                script = Some(String::from_utf8_lossy(&b).into_owned());
            }
            Err(e) => { eprintln!("tsh: {}: {}", f, sys::strerror(e)); return 127; }
        }
        sh.args = rest;
    } else { sh.args.extend(rest); if !inter && !(tnu::io::is_tty(0) && tnu::io::is_tty(2)) { script = Some(String::from_utf8_lossy(&tnu::io::Reader::new(0).read_all()).into_owned()); } }
    if login { profile(&mut sh, "/etc/profile"); let p = fs::join(&sh.get("HOME"), ".profile"); profile(&mut sh, &p); }
    if let Some(s) = script {
        if sh.opts.verbose { eprint!("{}", s); }
        if sh.stop.is_none() { sh.run_str(&s); }
        return sh.finish();
    }
    interactive(sh, login)
}

fn profile(sh: &mut Shell, f: &str) { if let Ok(s) = fs::read_to_string(f) { sh.run_str(&s); if sh.stop == Some(Stop::Abort) { sh.stop = None; } } }

fn interactive(mut sh: Shell, login: bool) -> i32 {
    sh.interactive = true;
    sys::setpgid(0, 0);
    sh.pgid = sys::getpgid();
    exec::shell_signals(true);
    term::set_foreground(sh.pgid);
    if !login { profile(&mut sh, "/etc/profile"); }
    let home = sh.get("HOME");
    let rc = fs::join(&home, ".tshrc");
    profile(&mut sh, &rc);
    if let Some(e) = sh.var("ENV") { profile(&mut sh, &e); }
    let histfile = fs::join(&home, ".tsh_history");
    if let Ok(h) = fs::read_to_string(&histfile) { sh.history = h.lines().map(String::from).collect(); }

    let mut keys = Keys::new();
    loop {
        if let Some(Stop::Exit(_)) = sh.stop { break; }
        sh.stop = None;
        sh.tested = 0; sh.loops = 0; sh.calls = 0;
        sh.report_jobs();
        term::cooked();
        let ps = edit::prompt(&sh, "PS1");
        let Some(mut line) = edit::read_line(&mut sh, &mut keys, &ps) else { println!("logout"); break };
        // more lines while the command is incomplete
        loop {
            let mut p = Parser::new(&line);
            p.aliases = sh.aliases.clone();
            let more = loop { match p.next() { Ok(None) | Err(PErr::Bad(_)) => break false, Err(PErr::Incomplete) => break true, Ok(Some(_)) => {} } };
            if !more { break; }
            let ps2 = edit::prompt(&sh, "PS2");
            match edit::read_line(&mut sh, &mut keys, &ps2) { Some(m) => { line.push('\n'); line.push_str(&m); } None => break }
        }
        let t = line.trim();
        if t.is_empty() { continue; }
        // !! and !n
        let past = if t == "!!" { Some(sh.history.len()) } else { t.strip_prefix('!').and_then(|n| n.parse::<usize>().ok()) };
        if let Some(n) = past {
            let Some(h) = sh.history.get(n.wrapping_sub(1)).cloned() else { eprintln!("tsh: {}: event not found", t); continue };
            println!("{}", h);
            line = h;
        }
        if sh.history.last() != Some(&line) { sh.history.push(line.clone()); if sh.history.len() > 1000 { sh.history.remove(0); } }
        let mut p = Parser::new(&line);
        while sh.stop.is_none() {
            p.aliases = sh.aliases.clone();
            match p.next() {
                Ok(None) => break,
                Ok(Some(l)) => { sh.run_list(&l); }
                Err(PErr::Incomplete) => { let _: expand::Res<()> = sh.fail("syntax error: unexpected end of file"); }
                Err(PErr::Bad(m)) => { let _: expand::Res<()> = sh.fail(&m); }
            }
        }
        tnu::io::flush();
    }
    let mut s = String::new();
    for h in sh.history.iter().skip(sh.history.len().saturating_sub(500)) { if !h.contains('\n') { s.push_str(h); s.push('\n'); } }
    let _ = fs::write_mode(&histfile, s.as_bytes(), 0o600);
    sh.finish()
}
