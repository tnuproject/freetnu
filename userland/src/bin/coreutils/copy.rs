//! cp, mv and ln.
use crate::{err, opts};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use tnu::sys::Stat;
use tnu::{eprintln, fs, print, println, sys};

const S_IFSOCK: u32 = 0o140000;

/// What to do with a file that is in the way, and what a copy keeps.
#[derive(Default)]
struct How {
    cmd: &'static str,
    rec: bool, links: bool, deref: bool,
    mode: bool, owner: bool, times: bool, xattr: bool,
    force: bool, ask: bool, noclobber: bool, update: bool, verbose: bool,
    hard: bool, soft: bool, one_fs: bool, backup: bool,
    /// Files with several names that were copied once: (dev, ino) -> copy.
    seen: BTreeMap<(u64, u64), String>,
    fail: bool,
}

impl How {
    fn bad(&mut self, what: String, e: i64) { err(self.cmd, &what, e); self.fail = true; }

    /// May `to` be replaced? Asks with -i. `from` is for -u.
    fn may(&mut self, from: &Stat, to: &str) -> bool {
        let Ok(t) = sys::lstat(to) else { return true };
        if self.noclobber { return false; }
        if self.update && !from.is_dir() && (t.mtime, t.mtime_ns) >= (from.mtime, from.mtime_ns) { return false; }
        if self.ask && !t.is_dir() {
            print!("{}: overwrite '{}'? ", self.cmd, to); tnu::io::flush();
            return tnu::io::read_line_stdin().is_some_and(|l| l.trim_start().starts_with(['y', 'Y']));
        }
        true
    }

    fn save(&self, to: &str) { if self.backup && sys::lstat(to).is_ok_and(|s| !s.is_dir()) { sys::rename(to, &format!("{}~", to)); } }

    fn keep(&mut self, from: &str, to: &str, st: &Stat, new: bool) {
        let link = st.is_link();
        if self.xattr {
            for n in sys::listxattr(from, true).unwrap_or_default() { if let Ok(v) = sys::getxattr(from, &n, true) { sys::setxattr(to, &n, &v, 0, true); } }
        }
        let mut mode = st.mode & 0o7777;
        // a set-user-ID program must not become one of somebody else's
        if self.owner { if sys::lchown(to, st.uid, st.gid) < 0 { mode &= 0o1777; } } else if !self.mode { mode &= 0o777; }
        if !link && (self.mode || (new && st.is_dir())) { sys::chmod(to, if self.mode { mode } else { mode & !sys_umask() }); }
        if self.times { sys::utimens(to, (st.atime, st.atime_ns), (st.mtime, st.mtime_ns), true); }
    }

    /// Copies `from` to the exact path `to`. `top`: named by the user.
    fn copy(&mut self, from: &str, to: &str, top: bool, dev: u64) {
        let follow = self.deref || (top && !self.links);
        let st = match if follow { sys::stat(from) } else { sys::lstat(from) } { Ok(s) => s, Err(e) => return self.bad(format!("cannot stat '{}'", from), e) };
        if st.is_dir() && !self.rec { eprintln!("{}: -r not specified; omitting directory '{}'", self.cmd, from); self.fail = true; return; }
        let there = sys::lstat(to).ok();
        if let Ok(t) = sys::stat(to) {
            if t.dev == st.dev && t.ino == st.ino && !(st.is_link() || self.hard) { eprintln!("{}: '{}' and '{}' are the same file", self.cmd, from, to); self.fail = true; return; }
        }
        if st.is_dir() { return self.dir(from, to, &st, there.as_ref(), if top { st.dev } else { dev }); }
        if there.is_some_and(|t| t.is_dir()) { eprintln!("{}: cannot overwrite directory '{}' with non-directory", self.cmd, to); self.fail = true; return; }
        if !self.may(&st, to) { return; }
        self.save(to);
        let kind = st.mode & sys::S_IFMT;
        let r = if self.hard { sys::unlink(to); sys::link(from, to) }
            else if self.soft { if self.force { sys::unlink(to); } sys::symlink(from, to) }
            else if st.nlink > 1 && self.links && self.seen.contains_key(&(st.dev, st.ino)) { sys::unlink(to); sys::link(&self.seen[&(st.dev, st.ino)].clone(), to) }
            else {
                let r = match kind {
                    sys::S_IFLNK => match sys::readlink(from) { Ok(t) => { sys::unlink(to); sys::symlink(&t, to) } Err(e) => e },
                    sys::S_IFREG => self.data(from, to, &st),
                    // devices, pipes and sockets are made anew with -r, read without
                    _ if self.rec => { sys::unlink(to); if kind == S_IFSOCK { eprintln!("{}: '{}' is a socket, not copied", self.cmd, from); return; } sys::mknod(to, st.mode, st.rdev) }
                    _ => self.data(from, to, &st),
                };
                if r >= 0 {
                    self.keep(from, to, &st, there.is_none());
                    if st.nlink > 1 { self.seen.insert((st.dev, st.ino), to.to_string()); }
                }
                r
            };
        if r < 0 { self.bad(format!("cannot create '{}'", to), r); } else if self.verbose { println!("'{}' -> '{}'", from, to); }
    }

    fn dir(&mut self, from: &str, to: &str, st: &Stat, there: Option<&Stat>, dev: u64) {
        // `cp -r a a/b` would never end
        let (a, b) = (real(from), real(to));
        if b == a || b.starts_with(&format!("{}/", a.trim_end_matches('/'))) { eprintln!("{}: cannot copy a directory, '{}', into itself, '{}'", self.cmd, from, to); self.fail = true; return; }
        match there {
            Some(_) if fs::is_dir(to) => {}
            Some(_) => { eprintln!("{}: cannot overwrite non-directory '{}' with directory", self.cmd, to); self.fail = true; return; }
            None => { let r = sys::mkdir(to, 0o700); if r < 0 { return self.bad(format!("cannot create directory '{}'", to), r); } }
        }
        if self.verbose { println!("'{}' -> '{}'", from, to); }
        if !(self.one_fs && st.dev != dev) {
            match fs::read_dir(from) {
                Ok(es) => for e in es { self.copy(&fs::join(from, &e.name), &fs::join(to, &e.name), false, dev); },
                Err(e) => self.bad(format!("cannot read directory '{}'", from), e),
            }
        }
        // last: the mode may forbid writing, and the files changed the time
        self.keep(from, to, st, there.is_none());
    }

    fn data(&self, from: &str, to: &str, st: &Stat) -> i64 {
        let src = sys::open(from, sys::O_RDONLY, 0);
        if src < 0 { return src; }
        let open = || sys::open(to, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, st.mode & 0o777 & if self.mode { 0o700 } else { 0o777 });
        let mut dst = open();
        if dst < 0 && self.force { sys::unlink(to); dst = open(); }
        if dst < 0 { sys::close(src as i32); return dst; }
        let mut buf = alloc::vec![0u8; 1 << 20];
        let (mut hole, mut pos, sparse) = (false, 0i64, (st.blocks as u64) * 512 < st.size);
        let r = loop {
            let k = sys::read(src as i32, &mut buf);
            if k <= 0 { break k; }
            let d = &buf[..k as usize];
            pos += k;
            // a disk image with holes keeps them
            if sparse && d.iter().all(|b| *b == 0) { hole = true; sys::lseek(dst as i32, pos, 0); continue; }
            hole = false;
            if !tnu::io::write_all(dst as i32, d) { break -28; }
        };
        if hole && r == 0 { sys::ftruncate(dst as i32, pos as u64); }
        sys::close(src as i32); sys::close(dst as i32);
        r
    }
}

fn sys_umask() -> u32 { let m = sys::umask(0o022); sys::umask(m); m }

/// Absolute path without links; the last component need not exist.
fn real(p: &str) -> String { crate::misc::resolve_as(p, 1).unwrap_or_else(|_| p.to_string()) }

/// The operands as (source, target), with `-t DIR` and `-T`.
fn pairs(cmd: &str, o: &crate::Opts, link_dir: bool) -> Option<Vec<(String, String)>> {
    let mut rest = o.rest.clone();
    let into = o.val('t').map(String::from).or_else(|| o.long.iter().find_map(|l| l.strip_prefix("target-directory=").map(String::from)));
    let plain = o.has('T') || o.lng("no-target-directory");
    let (dst, is_dir) = match into {
        Some(d) => { if !fs::is_dir(&d) { eprintln!("{}: target '{}' is not a directory", cmd, d); return None; } (d, true) }
        None => {
            if rest.is_empty() { eprintln!("{}: missing file operand", cmd); return None; }
            if rest.len() == 1 { eprintln!("{}: missing destination file operand after '{}'", cmd, rest[0]); return None; }
            let d = rest.pop().unwrap_or_default();
            let isd = !plain && fs::is_dir(&d) && (link_dir || !sys::lstat(&d).is_ok_and(|s| s.is_link()));
            (d, isd)
        }
    };
    if rest.is_empty() { eprintln!("{}: missing file operand", cmd); return None; }
    if rest.len() > 1 && !is_dir { eprintln!("{}: target '{}' is not a directory", cmd, dst); return None; }
    Some(rest.into_iter().map(|s| {
        let t = if is_dir { let c = s.trim_end_matches('/'); let b = fs::basename(c); if b == "." || b == ".." || b.is_empty() { dst.clone() } else { fs::join(&dst, b) } } else { dst.clone() };
        (s, t)
    }).collect())
}

pub fn cp(a: &[String]) -> i32 {
    let o = opts(a, "tS");
    let all = o.has('a') || o.lng("archive");
    let p = o.has('p') || all || o.lng("preserve");
    let keep: Vec<&str> = o.long.iter().filter_map(|l| l.strip_prefix("preserve=")).flat_map(|v| v.split(',')).collect();
    let k = |n: &str| keep.iter().any(|x| *x == n || *x == "all");
    let mut h = How {
        cmd: "cp",
        rec: all || o.has('r') || o.has('R') || o.lng("recursive"),
        deref: o.has('L') || o.lng("dereference"),
        mode: p || k("mode"), owner: p || k("ownership"), times: p || k("timestamps"), xattr: all || k("xattr"),
        force: o.has('f') || o.lng("force"), ask: o.has('i') || o.lng("interactive"), noclobber: o.has('n') || o.lng("no-clobber"),
        update: o.has('u') || o.lng("update"), verbose: o.has('v') || o.lng("verbose"),
        hard: o.has('l') || o.lng("link"), soft: o.has('s') || o.lng("symbolic-link"), one_fs: o.has('x') || o.lng("one-file-system"),
        backup: o.has('b') || o.long.iter().any(|l| l.starts_with("backup")),
        ..Default::default()
    };
    h.links = !h.deref && !o.has('H') && (h.rec || o.has('P') || o.has('d') || o.lng("no-dereference"));
    if let Some(l) = o.long.iter().find(|l| !["archive", "preserve", "recursive", "dereference", "force", "interactive", "no-clobber", "update", "verbose", "link", "symbolic-link", "one-file-system", "no-dereference", "no-target-directory", "parents"].contains(&l.as_str()) && !["preserve=", "no-preserve=", "backup", "target-directory=", "reflink", "sparse=", "suffix="].iter().any(|p| l.starts_with(p))) { eprintln!("cp: unrecognized option '--{}'", l); return 1; }
    let Some(ps) = pairs("cp", &o, true) else { return 1 };
    let parents = o.lng("parents");
    for (s, t) in ps {
        let t = if parents {
            let full = fs::join(o.rest.last().map(|s| s.as_str()).unwrap_or("."), s.trim_start_matches('/'));
            let _ = fs::mkdir_p(&fs::dirname(&full), 0o755); full
        } else { t };
        h.copy(&s, &t, true, 0);
    }
    h.fail as i32
}

pub fn mv(a: &[String]) -> i32 {
    let o = opts(a, "tS");
    let mut h = How {
        cmd: "mv", rec: true, links: true, mode: true, owner: true, times: true, xattr: true,
        force: true, ask: o.has('i') || o.lng("interactive"), noclobber: o.has('n') || o.lng("no-clobber"),
        update: o.has('u') || o.lng("update"), verbose: false, backup: o.has('b') || o.long.iter().any(|l| l.starts_with("backup")),
        ..Default::default()
    };
    let verbose = o.has('v') || o.lng("verbose");
    let Some(ps) = pairs("mv", &o, true) else { return 1 };
    let mut bad = false;
    for (s, t) in ps {
        let s = if s.len() > 1 { s.trim_end_matches('/').to_string() } else { s };
        let st = match sys::lstat(&s) { Ok(x) => x, Err(e) => { h.bad(format!("cannot stat '{}'", s), e); continue } };
        if let Ok(x) = sys::lstat(&t) {
            if x.dev == st.dev && x.ino == st.ino { if real(&s) == real(&t) || st.is_dir() { eprintln!("mv: '{}' and '{}' are the same file", s, t); bad = true; continue; } }
            if x.is_dir() != st.is_dir() { eprintln!("mv: cannot overwrite {}directory '{}' with {}directory", if x.is_dir() { "" } else { "non-" }, t, if x.is_dir() { "non-" } else { "" }); bad = true; continue; }
        }
        if !h.may(&st, &t) { continue; }
        h.save(&t);
        let mut r = sys::rename(&s, &t);
        if r == -18 {
            // another file system: copy everything, and only then delete
            (h.ask, h.noclobber, h.update) = (false, false, false);
            if st.is_dir() && sys::lstat(&t).is_ok() { let x = sys::rmdir(&t); if x < 0 { h.bad(format!("cannot move '{}' to '{}'", s, t), x); continue; } }
            let before = core::mem::replace(&mut h.fail, false);
            h.copy(&s, &t, true, 0);
            let failed = h.fail;
            h.fail |= before;
            if failed { eprintln!("mv: '{}' was not copied completely and stays where it is", s); continue; }
            r = fs::remove_all(&s).err().unwrap_or(0);
            if r < 0 { h.bad(format!("cannot remove '{}'", s), r); continue; }
        }
        if r < 0 { h.bad(format!("cannot move '{}' to '{}'", s, t), r); } else if verbose { println!("renamed '{}' -> '{}'", s, t); }
    }
    (h.fail || bad) as i32
}

pub fn ln(a: &[String]) -> i32 {
    let mut o = opts(a, "tS");
    let (soft, force) = (o.has('s') || o.lng("symbolic"), o.has('f') || o.lng("force"));
    let nofollow = o.has('n') || o.has('h') || o.lng("no-dereference");
    if o.rest.len() == 1 && o.val('t').is_none() { o.rest.push(String::from(".")); }
    let Some(ps) = pairs("ln", &o, !nofollow) else { return 1 };
    let mut st = 0;
    for (s, t) in ps {
        if sys::lstat(&t).is_ok_and(|x| !x.is_dir()) {
            if o.has('i') { print!("ln: replace '{}'? ", t); tnu::io::flush(); if !tnu::io::read_line_stdin().is_some_and(|l| l.starts_with(['y', 'Y'])) { continue; } }
            if !soft && matches!((sys::lstat(&s), sys::lstat(&t)), (Ok(x), Ok(y)) if x.ino == y.ino && x.dev == y.dev) { if !force { st = err("ln", &format!("failed to create hard link '{}'", t), -17); } continue; }
            if o.has('b') { sys::rename(&t, &format!("{}~", t)); } else if force || o.has('i') { sys::unlink(&t); }
        }
        let what = if soft && (o.has('r') || o.lng("relative")) { relative(&s, &t) } else { s.clone() };
        let r = if soft { sys::symlink(&what, &t) } else { sys::link(&s, &t) };
        if r < 0 { st = err("ln", &format!("failed to create {} link '{}'", if soft { "symbolic" } else { "hard" }, t), r); }
        else if o.has('v') || o.lng("verbose") { println!("'{}' {} '{}'", t, if soft { "->" } else { "=>" }, what); }
    }
    st
}

fn relative(target: &str, link: &str) -> String {
    let (t, l) = (real(target), real(&fs::dirname(link)));
    let (t, l): (Vec<&str>, Vec<&str>) = (t.split('/').filter(|x| !x.is_empty()).collect(), l.split('/').filter(|x| !x.is_empty()).collect());
    let same = t.iter().zip(&l).take_while(|(a, b)| a == b).count();
    let mut v: Vec<&str> = l[same..].iter().map(|_| "..").collect();
    v.extend(&t[same..]);
    if v.is_empty() { String::from(".") } else { v.join("/") }
}
