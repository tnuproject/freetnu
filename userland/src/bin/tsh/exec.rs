//! Running commands: lists, pipelines, redirections, processes, traps.
use crate::expand::{matches, plain, Res};
use crate::parse::{AndOr, Cmd, List, Pipeline, Redir, Rop, TestTok, Word};
use crate::{builtin, Job, Opts, Shell, Stop};
use alloc::rc::Rc;
use core::sync::atomic::Ordering::SeqCst;
use tnu::posix::{self, quote};
use tnu::prelude::*;
use tnu::sys::{self, Sig};
use tnu::{fs, process, term};

/// INT, QUIT, TERM, TSTP, TTIN, TTOU: not for the shell at a prompt.
pub fn shell_signals(on: bool) {
    sys::signal(2, if on { Sig::Catch } else { Sig::Default });
    for s in [3, 15, 20, 21, 22] { sys::signal(s, if on { Sig::Ignore } else { Sig::Default }); }
}

impl Shell {
    // ------------------------------------------------------------ processes

    /// Fork; in the child the shell is a subshell: no prompt, no jobs, traps
    /// back to their defaults.
    pub fn fork(&mut self) -> i64 {
        tnu::io::flush();
        let pid = sys::fork();
        if pid == 0 {
            if self.interactive { shell_signals(false); self.interactive = false; }
            self.traps.retain(|s, t| { if t.is_empty() { return true; } if *s > 0 { sys::signal(*s, Sig::Default); } false });
            sys::CAUGHT.store(0, SeqCst);
            self.jobs.clear();
            self.loops = 0;
        }
        pid
    }
    /// The rest of a subshell's life.
    pub fn child_exit(&mut self, f: impl FnOnce(&mut Shell) -> i32) -> ! {
        self.last = f(self);
        let c = self.finish();
        sys::exit(c)
    }

    /// Wait for a child in the foreground.
    pub fn wait_child(&mut self, pid: i32) -> i32 { self.wait_group(&[pid], None) }

    /// Wait for the children of one command line. If they are stopped (^Z)
    /// they become a job; `job`: they are that one already.
    pub fn wait_group(&mut self, pids: &[i32], job: Option<usize>) -> i32 {
        let (mut last, mut bad) = (0, 0);
        for &pid in pids {
            let mut st = 0;
            let how = if self.interactive { process::WUNTRACED } else { 0 };
            loop { let r = sys::wait4(pid, &mut st, how); if r == -4 { continue; } if r < 0 { st = 127 << 8; } break; }
            if let Some(s) = process::stopped(st) {
                let k = job.unwrap_or_else(|| {
                    let n = self.jobs.iter().map(|j| j.n).max().unwrap_or(0) + 1;
                    self.jobs.push(Job { n, pids: Vec::new(), text: self.now.clone(), status: None, stopped: true });
                    self.jobs.len() - 1
                });
                let j = &mut self.jobs[k];
                // (the ones before this have ended; the first names the group)
                if job.is_none() { j.pids = pids.to_vec(); }
                j.stopped = true;
                println!();
                Self::show_job(j);
                if self.loops > 0 { self.stop = Some(Stop::Abort); }
                return 128 + s;
            }
            last = self.ended(st);
            if last != 0 { bad = last; }
        }
        if self.opts.pipefail { bad } else { last }
    }

    /// What a child's end means for the shell, and its status.
    fn ended(&mut self, st: i32) -> i32 {
        // ^C at the prompt ends the whole command line, not one step of it
        if self.interactive && st & 0x7f == 2 { println!(); self.stop = Some(Stop::Abort); }
        else if st & 0x7f != 0 && !matches!(st & 0x7f, 2 | 13) && (self.interactive || st & 0x7f != 15) {
            let s = st & 0x7f;
            tnu::io::flush();
            eprintln!("{}{}", match s { 11 => "Segmentation fault", 6 => "Aborted", 9 => "Killed", 15 => "Terminated", 7 => "Bus error", 8 => "Floating point exception", 4 => "Illegal instruction", _ => posix::SIGNALS.get(s as usize).copied().unwrap_or("Killed by a signal") }, if st & 0x80 != 0 { " (core dumped)" } else { "" });
        }
        process::exit_code(st)
    }

    /// The program a command name stands for, from PATH.
    pub fn find(&self, name: &str) -> Option<String> {
        if name.contains('/') { return if fs::exists(name) { Some(name.to_string()) } else { None }; }
        if name.is_empty() { return None; }
        let path = self.var("PATH").unwrap_or_default();
        let mut found = None;
        for d in path.split(':') {
            let p = if d.is_empty() { format!("./{}", name) } else { fs::join(d, name) };
            if let Ok(s) = sys::stat(&p) { if s.is_file() { if s.mode & 0o111 != 0 { return Some(p); } found = found.or(Some(p)); } }
        }
        found
    }

    /// Become the program. Returns only the status of a failure.
    pub fn exec(&mut self, argv: &[String]) -> i32 {
        let Some(path) = self.find(&argv[0]) else {
            self.error(&format!("{}: {}", argv[0], if argv[0].contains('/') { "no such file or directory" } else { "command not found" }));
            return 127;
        };
        let a: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        tnu::io::flush();
        let mut r = sys::execve(&path, &a, &self.envp());
        if r == -8 {
            // no #! line: a shell script all the same, unless it is binary
            let head = fs::File::open(&path).map(|f| { let mut b = [0u8; 128]; let n = sys::read(f.fd, &mut b).max(0) as usize; b[..n].contains(&0) }).unwrap_or(true);
            if !head { let mut v = vec!["sh", path.as_str()]; v.extend(&a[1..]); r = sys::execve("/bin/sh", &v, &self.envp()); }
        }
        // a package file opens in the package manager, executable or not
        if (r == -13 || r == -8) && path.ends_with(".tpkg") && fs::exists(&path) { r = sys::execve("/usr/bin/tpkg", &["tpkg", "open", &path], &self.envp()); }
        let m = if fs::is_dir(&path) { "is a directory" } else { sys::strerror(r) };
        self.error(&format!("{}: {}", argv[0], m));
        126
    }

    // ---------------------------------------------------------------- lists

    pub fn run_list(&mut self, l: &List) -> i32 {
        for ao in l {
            if self.stop.is_some() { break; }
            if self.interactive && self.calls == 0 { self.now.clone_from(&ao.text); }
            if ao.background { self.background(ao); } else { self.last = self.run_andor(ao); }
            self.run_traps();
        }
        self.last
    }

    fn background(&mut self, ao: &AndOr) {
        let at_prompt = self.interactive;
        let pid = self.fork();
        if pid < 0 { self.error(&format!("fork: {}", sys::strerror(pid))); self.last = 1; return; }
        if pid == 0 {
            if at_prompt { sys::setpgid(0, 0); }
            else {
                sys::signal(2, Sig::Ignore); sys::signal(3, Sig::Ignore);
                let n = sys::open("/dev/null", sys::O_RDONLY, 0);
                if n > 0 { sys::dup2(n as i32, 0); sys::close(n as i32); }
            }
            let one = ao.rest.is_empty() && ao.first.cmds.len() == 1 && !ao.first.negate && !ao.first.time;
            self.child_exit(|sh| if one { sh.run_cmd(&ao.first.cmds[0], true) } else { sh.run_andor(ao) });
        }
        let pid = pid as i32;
        if at_prompt { sys::setpgid(pid, pid); }
        let n = self.jobs.iter().map(|j| j.n).max().unwrap_or(0) + 1;
        self.jobs.push(Job { n, pids: vec![pid], text: ao.text.clone(), status: None, stopped: false });
        if at_prompt { println!("[{}] {}", n, pid); }
        self.bg = pid;
        self.last = 0;
    }

    fn run_andor(&mut self, ao: &AndOr) -> i32 {
        let n = ao.rest.len();
        // set -e looks at the last command only, and not if it was skipped
        let mut st = self.run_pipeline(&ao.first, n > 0);
        for (k, (and, p)) in ao.rest.iter().enumerate() {
            if self.stop.is_some() { break; }
            if (st == 0) == *and { st = self.run_pipeline(p, k + 1 < n); }
        }
        st
    }

    fn run_pipeline(&mut self, p: &Pipeline, tested: bool) -> i32 {
        let t0 = if p.time { Some((sys::clock_monotonic_ms(), sys::times())) } else { None };
        let quiet = tested || p.negate;
        if quiet { self.tested += 1; }
        let st = match p.cmds.len() { 0 => 0, 1 => self.run_cmd(&p.cmds[0], false), _ => self.pipe(&p.cmds) };
        if quiet { self.tested -= 1; }
        if let Some((ms, t)) = t0 {
            let (ms, n) = (sys::clock_monotonic_ms() - ms, sys::times());
            let show = |k: &str, ms: u64| eprintln!("{}\t{}m{}.{:03}s", k, ms / 60000, ms / 1000 % 60, ms % 1000);
            tnu::io::flush();
            eprintln!();
            show("real", ms);
            show("user", (n[0] + n[2] - t[0] - t[2]) * 10);
            show("sys", (n[1] + n[3] - t[1] - t[3]) * 10);
        }
        self.last = if p.negate { (st == 0) as i32 } else { st };
        if st != 0 && !quiet && self.tested == 0 && self.opts.errexit && self.stop.is_none() { self.stop = Some(Stop::Exit(st)); }
        self.last
    }

    fn pipe(&mut self, cmds: &[Cmd]) -> i32 {
        let at_prompt = self.interactive;
        let (mut pids, mut from, mut group) = (Vec::new(), -1, 0);
        for (i, c) in cmds.iter().enumerate() {
            let last = i + 1 == cmds.len();
            let (r, w) = if last { (-1, -1) } else { match sys::pipe() { Ok(x) => x, Err(e) => { self.error(&format!("pipe: {}", sys::strerror(e))); break; } } };
            let pid = self.fork();
            if pid == 0 {
                if at_prompt { sys::setpgid(0, group); }
                if r >= 0 { sys::close(r); }
                if from > 0 { sys::dup2(from, 0); sys::close(from); }
                if w >= 0 && w != 1 { sys::dup2(w, 1); sys::close(w); }
                self.child_exit(|sh| sh.run_cmd(c, true));
            }
            if from >= 0 { sys::close(from); }
            if w >= 0 { sys::close(w); }
            from = r;
            if pid < 0 { self.error(&format!("fork: {}", sys::strerror(pid))); break; }
            let pid = pid as i32;
            if at_prompt { if group == 0 { group = pid; term::set_foreground(pid); } sys::setpgid(pid, group); }
            pids.push(pid);
        }
        if from >= 0 { sys::close(from); }
        let st = if pids.is_empty() { 1 } else { self.wait_group(&pids, None) };
        self.foreground_back();
        st
    }
    fn foreground_back(&self) { if self.interactive { term::set_foreground(self.pgid); term::cooked(); } }

    // --------------------------------------------------------- redirections

    /// Redirect; what the descriptors were is returned for `restore`
    /// (-1: closed). On failure all is as before.
    pub fn redirect(&mut self, rs: &[Redir]) -> Res<Vec<(i32, i32)>> {
        let mut saved = Vec::new();
        tnu::io::flush();
        for r in rs { if self.redirect_one(r, &mut saved).is_err() { self.restore(saved); return Err(()); } }
        Ok(saved)
    }
    fn redirect_one(&mut self, r: &Redir, saved: &mut Vec<(i32, i32)>) -> Res<()> {
        let text = self.text(&r.word.borrow())?;
        let mut save = |fd: i32| { if !saved.iter().any(|s| s.0 == fd) { saved.push((fd, sys::fcntl(fd, 1030, 10).max(-1) as i32)); } }; // F_DUPFD_CLOEXEC
        let wr = sys::O_WRONLY | sys::O_CREAT;
        let flags = match r.op {
            Rop::In => sys::O_RDONLY,
            Rop::Out if self.opts.noclobber => { if sys::stat(&text).is_ok_and(|s| s.is_file()) { self.error(&format!("{}: file exists", text)); return Err(()); } wr | sys::O_TRUNC }
            Rop::Out | Rop::Clobber | Rop::Both => wr | sys::O_TRUNC,
            Rop::Append | Rop::BothAppend => wr | sys::O_APPEND,
            Rop::ReadWrite => sys::O_RDWR | sys::O_CREAT,
            Rop::DupIn | Rop::DupOut => {
                let (t, close) = match text.strip_suffix('-') { Some(t) => (t, true), None => (text.as_str(), false) };
                save(r.fd);
                if t.is_empty() { if close { sys::close(r.fd); return Ok(()); } }
                let Ok(from) = t.parse::<i32>() else { self.error(&format!("{}: not a file descriptor", text)); return Err(()) };
                let e = if from == r.fd { sys::fcntl(from, 1, 0) } else { sys::dup2(from, r.fd) };
                if e < 0 { self.error(&format!("{}: {}", from, sys::strerror(e))); return Err(()); }
                if close && from != r.fd { sys::close(from); }
                return Ok(());
            }
            Rop::Here | Rop::HereStr => {
                let fd = sys::memfd("here-document") as i32;
                if fd < 0 { self.error("cannot store the here-document"); return Err(()); }
                tnu::io::write_all(fd, text.as_bytes());
                if r.op == Rop::HereStr { tnu::io::write_all(fd, b"\n"); }
                sys::lseek(fd, 0, 0);
                save(r.fd);
                if fd != r.fd { sys::dup2(fd, r.fd); sys::close(fd); }
                return Ok(());
            }
        };
        // save first: the file may land on the descriptor itself
        save(r.fd);
        let both = matches!(r.op, Rop::Both | Rop::BothAppend);
        if both { save(2); }
        let fd = sys::open(&text, flags, 0o666);
        if fd < 0 { self.error(&format!("{}: {}", text, sys::strerror(fd))); return Err(()); }
        let fd = fd as i32;
        if fd != r.fd { sys::dup2(fd, r.fd); sys::close(fd); }
        if both { sys::dup2(r.fd, 2); }
        Ok(())
    }
    pub fn restore(&self, saved: Vec<(i32, i32)>) {
        tnu::io::flush();
        for (fd, b) in saved.into_iter().rev() { if b >= 0 { sys::dup2(b, fd); sys::close(b); } else { sys::close(fd); } }
    }

    // ------------------------------------------------------------- commands

    /// `last`: nothing follows in this process, a program may replace it.
    pub fn run_cmd(&mut self, c: &Cmd, last: bool) -> i32 {
        match c {
            Cmd::Simple { assigns, words, redirs, line } => { self.line = *line; self.subst = None; self.simple(assigns, words, redirs, last).unwrap_or(if self.last == 0 { 1 } else { self.last }) }
            Cmd::Redirected(c, r) => {
                let Ok(s) = self.redirect(r) else { return if self.stop.is_some() { self.last } else { 1 } };
                let st = self.run_cmd(c, false);
                self.restore(s);
                st
            }
            Cmd::Group(l) => { self.last = 0; self.run_list(l) }
            Cmd::Subshell(l) => {
                if last { self.last = 0; return self.run_list(l); }
                let at_prompt = self.interactive;
                let pid = self.fork();
                if pid == 0 { if at_prompt { sys::setpgid(0, 0); } self.child_exit(|sh| sh.run_list(l)); }
                if pid < 0 { self.error("cannot fork"); return 1; }
                if at_prompt { sys::setpgid(pid as i32, pid as i32); term::set_foreground(pid as i32); }
                let st = self.wait_child(pid as i32);
                self.foreground_back();
                st
            }
            Cmd::If(arms, els) => {
                for (c, b) in arms { let ok = self.condition(c); if self.stop.is_some() { return self.last; } if ok { self.last = 0; return self.run_list(b); } }
                self.last = 0;
                els.as_ref().map_or(0, |e| self.run_list(e))
            }
            Cmd::For { var, items, body } => {
                let list = match items {
                    None => self.args[1..].to_vec(),
                    Some(ws) => { let mut v = Vec::new(); for w in ws { match self.expand(w) { Ok(x) => v.extend(x), Err(()) => return self.last } } v }
                };
                self.last = 0;
                self.loops += 1;
                for it in list { if self.assign(var, &it).is_err() { break; } self.run_list(body); if self.leave_loop() { break; } }
                self.loops -= 1;
                self.last
            }
            Cmd::ForArith(a, b, c, body) => {
                if self.arith(a).is_err() { return self.last; }
                self.last = 0;
                self.loops += 1;
                loop {
                    let go = if b.is_empty() { Ok(1) } else { self.arith(b) };
                    if !go.is_ok_and(|v| v != 0) { break; }
                    self.run_list(body);
                    if self.leave_loop() || self.arith(c).is_err() { break; }
                }
                self.loops -= 1;
                self.last
            }
            Cmd::While { cond, body, until } => {
                let mut st = 0;
                self.loops += 1;
                loop {
                    let ok = self.condition(cond);
                    if self.stop.is_some() { if self.leave_loop() { break; } continue; }
                    if ok == *until { break; }
                    st = self.run_list(body);
                    if self.leave_loop() { break; }
                }
                self.loops -= 1;
                if self.stop.is_some() { self.last } else { st }
            }
            Cmd::Case(w, arms) => {
                let Ok(t) = self.text(w) else { return self.last };
                let t: Vec<char> = t.chars().collect();
                self.last = 0;
                let mut run = false;
                for (pats, body, fall) in arms {
                    if !run { for p in pats { match self.pattern(p) { Ok(p) => if matches(&p, &t) { run = true; break; }, Err(()) => return self.last } } }
                    if run { self.run_list(body); if !fall { break; } }
                }
                self.last
            }
            Cmd::Func(n, b) => { self.funcs.insert(n.clone(), b.clone()); 0 }
            Cmd::Arith(w) => match self.arith(w) { Ok(v) => (v == 0) as i32, Err(()) => self.last },
            Cmd::Test(t) => { let mut i = 0; match self.cond_or(t, &mut i, true) { Ok(v) if i == t.len() => !v as i32, Ok(_) => { self.error("[[: syntax error"); 2 } Err(()) => if self.stop.is_some() { self.last } else { 2 } } }
        }
    }

    fn condition(&mut self, l: &List) -> bool { self.tested += 1; self.last = 0; let st = self.run_list(l); self.tested -= 1; st == 0 }
    /// After a round of a loop: is it over?
    fn leave_loop(&mut self) -> bool {
        match self.stop {
            None => false,
            Some(Stop::Break(n)) => { self.stop = if n > 1 { Some(Stop::Break(n - 1)) } else { None }; true }
            Some(Stop::Continue(n)) if n > 1 => { self.stop = Some(Stop::Continue(n - 1)); true }
            Some(Stop::Continue(_)) => { self.stop = None; false }
            _ => true,
        }
    }

    fn simple(&mut self, assigns: &[(String, bool, Word)], words: &[Word], redirs: &[Redir], last: bool) -> Res<i32> {
        let mut argv = Vec::new();
        for w in words { argv.extend(self.expand(w)?); }
        let mut set = Vec::new();
        if argv.is_empty() {
            let saved = self.redirect(redirs)?;
            for (k, add, w) in assigns {
                let mut v = self.text(w)?;
                if *add { v = self.get(k) + &v; }
                if self.opts.xtrace { self.trace(&format!("{}={}", k, quote(&v))); }
                self.assign(k, &v)?;
            }
            self.restore(saved);
            return Ok(self.subst.unwrap_or(0));
        }
        for (k, add, w) in assigns { let v = self.text(w)?; set.push((k.clone(), if *add { self.get(k) + &v } else { v })); }
        if self.opts.xtrace { let t: Vec<String> = set.iter().map(|(k, v)| format!("{}={}", k, quote(v))).chain(argv.iter().map(|a| quote(a))).collect(); self.trace(&t.join(" ")); }

        let func = self.funcs.get(&argv[0]).cloned();
        let built = func.is_none() && builtin::BUILTINS.contains(&argv[0].as_str());
        if func.is_some() || built {
            let saved = self.redirect(redirs)?;
            // variables set for a special built-in stay, the others go with it
            let keep = built && builtin::SPECIAL.contains(&argv[0].as_str());
            let mut old = Vec::new();
            for (k, v) in &set { if !keep { old.push((k.clone(), self.vars.get(k).cloned())); } self.assign(k, v)?; if !keep { self.export(k); } }
            let st = match func { Some(f) => self.call(&f, argv), None => { let r = self.builtin(&argv); if argv[0] == "exec" && self.stop.is_none() { for (_, b) in saved { if b >= 0 { sys::close(b); } } return Ok(r); } r } };
            for (k, v) in old.into_iter().rev() { self.restore_var(&k, v); }
            self.restore(saved);
            return Ok(st);
        }
        if last {
            self.redirect(redirs)?;
            for (k, v) in &set { self.assign(k, v)?; self.export(k); }
            return Ok(self.exec(&argv));
        }
        let at_prompt = self.interactive;
        let pid = self.fork();
        if pid < 0 { self.error(&format!("fork: {}", sys::strerror(pid))); return Ok(1); }
        if pid == 0 {
            if at_prompt { sys::setpgid(0, 0); term::set_foreground(sys::getpid()); }
            self.traps.remove(&0);
            if self.redirect(redirs).is_err() { sys::exit(1); }
            for (k, v) in &set { let _ = self.assign(k, v); self.export(k); }
            let c = self.exec(&argv);
            sys::exit(c);
        }
        let pid = pid as i32;
        if at_prompt { sys::setpgid(pid, pid); term::set_foreground(pid); }
        let st = self.wait_child(pid);
        self.foreground_back();
        Ok(st)
    }

    pub fn trace(&mut self, t: &str) { let p = self.get("PS4"); tnu::io::flush(); eprintln!("{}{}", p, t); }

    pub fn call(&mut self, f: &Rc<Cmd>, mut argv: Vec<String>) -> i32 {
        if self.calls >= 500 { self.error(&format!("{}: too many calls inside each other", argv[0])); self.stop = Some(if self.interactive { Stop::Abort } else { Stop::Exit(2) }); return 2; }
        argv[0] = self.args[0].clone();
        let old = core::mem::replace(&mut self.args, argv);
        let loops = core::mem::take(&mut self.loops);
        self.calls += 1;
        self.locals.push(Vec::new());
        self.last = 0;
        let mut st = self.run_cmd(f, false);
        for (k, v) in self.locals.pop().unwrap_or_default().into_iter().rev() { self.restore_var(&k, v); }
        self.calls -= 1;
        self.loops = loops;
        self.args = old;
        if let Some(Stop::Return(c)) = self.stop { self.stop = None; st = c; }
        st
    }

    // ---------------------------------------------------------------- [[ ]]

    fn cond_or(&mut self, t: &[TestTok], i: &mut usize, live: bool) -> Res<bool> {
        let mut r = self.cond_and(t, i, live)?;
        while matches!(t.get(*i), Some(TestTok::Op(o)) if o == "||") { *i += 1; let x = self.cond_and(t, i, live && !r)?; r |= x; }
        Ok(r)
    }
    fn cond_and(&mut self, t: &[TestTok], i: &mut usize, live: bool) -> Res<bool> {
        let mut r = self.cond_term(t, i, live)?;
        while matches!(t.get(*i), Some(TestTok::Op(o)) if o == "&&") { *i += 1; let x = self.cond_term(t, i, live && r)?; r &= x; }
        Ok(r)
    }
    fn cond_term(&mut self, t: &[TestTok], i: &mut usize, live: bool) -> Res<bool> {
        let bare = |t: Option<&TestTok>| match t { Some(TestTok::Op(o)) => Some(o.clone()), Some(TestTok::Word(w)) => match w.as_slice() { [crate::parse::Seg::Lit(s, false)] => Some(s.clone()), _ => None }, None => None };
        match t.get(*i) {
            Some(TestTok::Op(o)) if o == "(" => {
                *i += 1;
                let r = self.cond_or(t, i, live)?;
                if !matches!(t.get(*i), Some(TestTok::Op(o)) if o == ")") { self.error("[[: ')' expected"); return Err(()); }
                *i += 1;
                Ok(r)
            }
            Some(TestTok::Word(w)) => {
                let first = bare(t.get(*i));
                if first.as_deref() == Some("!") { *i += 1; return Ok(!self.cond_term(t, i, live)?); }
                let op = bare(t.get(*i + 1)).filter(|o| posix::is_binary(o) || o == "=~");
                if let (Some(op), Some(TestTok::Word(y))) = (op, t.get(*i + 2)) {
                    *i += 3;
                    if !live { return Ok(false); }
                    let x = self.text(w)?;
                    if matches!(op.as_str(), "=" | "==" | "!=") { let p = self.pattern(y)?; return Ok(matches(&p, &x.chars().collect::<Vec<_>>()) == (op != "!=")); }
                    if op == "=~" {
                        let p = self.pattern(y)?.iter().map(|(c, q)| if *q && !c.is_alphanumeric() { format!("\\{}", c) } else { c.to_string() }).collect::<String>();
                        return match tnu::regex::Regex::new(&p, true, false) { Ok(r) => Ok(r.is_match(&x)), Err(e) => { self.error(&e); Err(()) } };
                    }
                    let y = self.text(y)?;
                    if op.starts_with('-') && !matches!(op.as_str(), "-nt" | "-ot" | "-ef") { let (a, b) = (self.calc(&x, 0)?, self.calc(&y, 0)?); return Ok(posix::binary(&format!("{}", a), &op, &format!("{}", b)).unwrap_or(false)); }
                    return posix::binary(&x, &op, &y).map_err(|e| self.error(&e));
                }
                if let (Some(op), Some(TestTok::Word(x))) = (first.filter(|o| posix::is_unary(o)), t.get(*i + 1)) {
                    *i += 2;
                    if !live { return Ok(false); }
                    let x = self.text(x)?;
                    return Ok(posix::unary(&op, &x));
                }
                *i += 1;
                if !live { return Ok(false); }
                Ok(!plain(&self.pattern(w)?).is_empty())
            }
            _ => { self.error("[[: syntax error"); Err(()) }
        }
    }

    // ------------------------------------------------------- traps and jobs

    /// Run the traps of the signals that arrived.
    pub fn run_traps(&mut self) {
        if self.in_trap || sys::CAUGHT.load(SeqCst) == 0 { return; }
        let c = sys::CAUGHT.swap(0, SeqCst);
        for s in 1..64 {
            if c & (1 << s) == 0 { continue; }
            match self.traps.get(&s).cloned() {
                Some(t) => {
                    let last = self.last;
                    self.in_trap = true;
                    self.run_str(&t);
                    self.in_trap = false;
                    if self.stop.is_none() { self.last = last; }
                }
                None if s == 2 && self.interactive => { println!(); self.last = 130; self.stop = Some(Stop::Abort); }
                None => {}
            }
        }
    }

    pub fn poll_jobs(&mut self) {
        for j in &mut self.jobs {
            if j.status.is_some() { continue; }
            let mut st = 0;
            let p = *j.pids.last().unwrap();
            let r = sys::wait4(p, &mut st, process::WNOHANG | process::WUNTRACED | process::WCONTINUED);
            if r == p as i64 && process::stopped(st).is_some() { j.stopped = true; } else if r == p as i64 && st == process::CONTINUED { j.stopped = false; }
            else if r == p as i64 { j.status = Some(process::exit_code(st)); } else if r < 0 && r != -4 { j.status = Some(127); }
        }
    }
    pub fn show_job(j: &Job) { println!("[{}]  {:<22} {}", j.n, match j.status { None if j.stopped => String::from("Stopped"), None => String::from("Running"), Some(0) => String::from("Done"), Some(c) if c > 128 => String::from(posix::SIGNALS.get(c as usize - 128).copied().unwrap_or("Killed")), Some(c) => format!("Exit {}", c) }, j.text); }
    pub fn report_jobs(&mut self) {
        self.poll_jobs();
        for j in &self.jobs { if j.status.is_some() { Self::show_job(j); } }
        self.jobs.retain(|j| j.status.is_none());
    }

    // -------------------------------------------------------------- options

    pub fn set_opt(&mut self, c: char, on: bool) -> bool {
        let o: &mut Opts = &mut self.opts;
        match c { 'e' => o.errexit = on, 'u' => o.nounset = on, 'x' => o.xtrace = on, 'f' => o.noglob = on, 'n' => o.noexec = on, 'a' => o.allexport = on, 'C' => o.noclobber = on, 'v' => o.verbose = on, 'b' | 'm' | 'h' | 'p' | 'B' | 'E' | 'H' | 'T' | 'P' => {} _ => return false }
        true
    }
    pub const LONG: [(&'static str, char); 9] = [("allexport", 'a'), ("errexit", 'e'), ("noclobber", 'C'), ("noexec", 'n'), ("noglob", 'f'), ("nounset", 'u'), ("verbose", 'v'), ("xtrace", 'x'), ("pipefail", '|')];
    pub fn set_long(&mut self, n: &str, on: bool) -> bool {
        if n == "pipefail" { self.opts.pipefail = on; return true; }
        if matches!(n, "posix" | "monitor" | "notify" | "emacs" | "vi" | "ignoreeof" | "nolog" | "errtrace" | "functrace") { return true; }
        match Self::LONG.iter().find(|l| l.0 == n) { Some((_, c)) => self.set_opt(*c, on), None => false }
    }
}
