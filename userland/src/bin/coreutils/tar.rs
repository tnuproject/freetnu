//! tar: archives as streams. Reads ustar, GNU and pax; writes ustar with GNU
//! entries for names that do not fit. Compression runs in a filter program.
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use tnu::{env, eprintln, fs, println, process, sys, time, users, util};

const HELP: &str = "usage: tar -c|-x|-t|-r|-u [-ahJjkmOpvz] [-C directory] [-f archive] [-T file] [-X file]\n           [--exclude=pattern] [--strip-components=n] [--no-same-owner] [file ...]";

#[derive(Default)]
struct Opt {
    mode: char, verbose: u32, file: String, filter: Option<&'static str>, fargs: Vec<String>, update: bool, auto: bool,
    keep: bool, keep_newer: bool, no_mtime: bool, stdout: bool, perms: bool, owner: bool, follow: bool, one_fs: bool, numeric: bool,
    no_recurse: bool, absolute: bool, strip: usize, exclude: Vec<String>, uid: Option<(u32, String)>, gid: Option<(u32, String)>, mtime: Option<u64>, omode: Option<u32>,
    overwrite_dir: bool, wildcards: bool, remove: bool,
    /// names in order, with the directory in force for each
    names: Vec<(String, String)>, dir: String,
}

fn fail(m: &str) -> i32 { eprintln!("tar: {}", m); 2 }

fn id_of(v: &str, group: bool) -> (u32, String) {
    let (n, i) = v.split_once(':').unwrap_or((v, ""));
    let id = i.parse().ok().or_else(|| if group { users::gid_by_name(n) } else { users::by_name(n).map(|u| u.uid) }).or_else(|| n.parse().ok()).unwrap_or(0);
    (id, if n.parse::<u32>().is_ok() { String::new() } else { n.to_string() })
}

/// The program of -I, and its options
fn program(o: &mut Opt, p: &str) -> Result<(), i32> {
    let mut w = p.split_whitespace();
    o.filter = Some(match w.next().map(fs::basename) { Some("xz") => "xz", Some("bzip2") => "bzip2", Some("zstd") => "zstd", Some("pigz" | "gzip") => "gzip", _ => return Err(fail(&format!("cannot use {} as a filter", p))) });
    o.fargs = w.map(String::from).collect();
    Ok(())
}

fn parse(a: &[String]) -> Result<Opt, i32> {
    let mut o = Opt { file: String::new(), owner: sys::geteuid() == 0, perms: sys::geteuid() == 0, dir: String::from("."), ..Default::default() };
    let mut args: Vec<String> = Vec::new();
    // the old form: a word of letters whose values follow in order
    let mut rest = a[1..].to_vec();
    if let Some(w) = rest.first().filter(|w| !w.starts_with('-') && !w.is_empty()).cloned() {
        rest.remove(0);
        for c in w.chars() { args.push(format!("-{}", c)); if "fCTXb".contains(c) && !rest.is_empty() { args.push(rest.remove(0)); } }
    }
    args.extend(rest);
    let lists = |f: &str| -> Result<Vec<String>, i32> {
        let d = if f == "-" { tnu::io::Reader::new(0).read_all() } else { fs::read(f).map_err(|e| fail(&format!("{}: {}", f, sys::strerror(e))))? };
        let sep = if d.contains(&0) { 0 } else { b'\n' };
        Ok(d.split(|b| *b == sep).filter(|l| !l.is_empty()).map(|l| String::from_utf8_lossy(l).into_owned()).collect())
    };
    let (mut i, mut done) = (0, false);
    while i < args.len() {
        let w = args[i].clone(); i += 1;
        if done || w == "-" || !w.starts_with('-') { let d = o.dir.clone(); o.names.push((w, d)); continue; }
        if w == "--" { done = true; continue; }
        if let Some(l) = w.strip_prefix("--") {
            let (k, v) = l.split_once('=').map(|(k, v)| (k, Some(v.to_string()))).unwrap_or((l, None));
            let mut val = || -> Result<String, i32> { match &v { Some(v) => Ok(v.clone()), None => { i += 1; args.get(i - 1).cloned().ok_or_else(|| fail(&format!("--{} needs a value", k))) } } };
            match k {
                "create" => o.mode = 'c', "extract" | "get" => o.mode = 'x', "list" => o.mode = 't', "append" => o.mode = 'r', "update" => { o.mode = 'r'; o.update = true; }
                "file" => o.file = val()?, "verbose" => o.verbose += 1, "directory" => { let d = val()?; o.dir = fs::join(&o.dir, &d); }
                "gzip" | "gunzip" | "ungzip" => o.filter = Some("gzip"), "bzip2" => o.filter = Some("bzip2"), "xz" => o.filter = Some("xz"), "zstd" => o.filter = Some("zstd"), "auto-compress" => o.auto = true,
                "use-compress-program" => { let p = val()?; program(&mut o, &p)?; }
                "exclude" => { let p = val()?; o.exclude.push(p); } "exclude-from" => { let p = val()?; o.exclude.extend(lists(&p)?); }
                "exclude-vcs" => o.exclude.extend([".git", ".gitignore", ".gitmodules", ".gitattributes", ".hg", ".svn", "CVS"].map(String::from)),
                "files-from" => { let p = val()?; let d = o.dir.clone(); o.names.extend(lists(&p)?.into_iter().map(|n| (n, d.clone()))); }
                "strip-components" | "strip" => o.strip = val()?.parse().map_err(|_| fail("--strip-components needs a number"))?,
                "same-owner" => o.owner = true, "no-same-owner" => o.owner = false, "preserve-permissions" | "same-permissions" => o.perms = true, "no-same-permissions" => o.perms = false,
                "numeric-owner" => o.numeric = true, "owner" => o.uid = Some(id_of(&val()?, false)), "group" => o.gid = Some(id_of(&val()?, true)),
                "mode" => { let m = val()?; o.omode = Some(u32::from_str_radix(&m, 8).map_err(|_| fail("--mode needs an octal number"))?); }
                "mtime" => { let m = val()?; o.mtime = Some(m.strip_prefix('@').and_then(|x| x.parse().ok()).or_else(|| sys::stat(&m).ok().map(|s| s.mtime)).or_else(|| time::parse_when(&m, (time::now() as i64, 0), false).map(|t| t.0.max(0) as u64)).ok_or_else(|| fail("--mtime needs a date or a file"))?); }
                "keep-old-files" | "skip-old-files" => o.keep = true, "keep-newer-files" => o.keep_newer = true, "touch" => o.no_mtime = true, "to-stdout" => o.stdout = true,
                "dereference" => o.follow = true, "one-file-system" => o.one_fs = true, "no-recursion" => o.no_recurse = true, "recursion" => o.no_recurse = false,
                "absolute-names" => o.absolute = true, "keep-directory-symlink" => o.overwrite_dir = true, "wildcards" => o.wildcards = true, "remove-files" => o.remove = true,
                "sort" | "format" | "blocking-factor" | "record-size" | "warning" | "pax-option" => { val()?; }
                "overwrite" | "unlink-first" | "sparse" | "null" | "no-wildcards" | "anchored" | "no-anchored" | "totals" | "force-local" | "no-xattrs" | "xattrs" | "acls" | "no-acls" | "selinux" | "no-selinux" | "posix" | "delay-directory-restore" | "no-overwrite-dir" | "overwrite-dir" | "wildcards-match-slash" | "no-wildcards-match-slash" | "verbatim-files-from" | "ignore-failed-read" => {}
                "help" => { println!("{}", HELP); return Err(0); } "version" => { println!("tar (FreeTNU) {}", env!("CARGO_PKG_VERSION")); return Err(0); }
                _ => return Err(fail(&format!("unknown option --{}\n{}", k, HELP))),
            }
            continue;
        }
        let cs: Vec<char> = w[1..].chars().collect();
        let mut j = 0;
        while j < cs.len() {
            let c = cs[j]; j += 1;
            let mut val = || -> Result<String, i32> { if j < cs.len() { let v = cs[j..].iter().collect(); j = cs.len(); Ok(v) } else { i += 1; args.get(i - 1).cloned().ok_or_else(|| fail(&format!("-{} needs a value", c))) } };
            match c {
                'c' | 'x' | 't' | 'r' => o.mode = c, 'u' => { o.mode = 'r'; o.update = true; } 'v' => o.verbose += 1, 'f' => o.file = val()?, 'C' => { let d = val()?; o.dir = fs::join(&o.dir, &d); }
                'z' => o.filter = Some("gzip"), 'j' => o.filter = Some("bzip2"), 'J' => o.filter = Some("xz"), 'a' => o.auto = true,
                'k' => o.keep = true, 'm' => o.no_mtime = true, 'O' => o.stdout = true, 'p' => o.perms = true, 'h' => o.follow = true, 'P' => o.absolute = true, 'o' => o.owner = false,
                'T' => { let p = val()?; let d = o.dir.clone(); o.names.extend(lists(&p)?.into_iter().map(|n| (n, d.clone()))); } 'X' => { let p = val()?; o.exclude.extend(lists(&p)?); }
                'b' | 'I' if c == 'b' => { val()?; } 'S' | 'U' | 'B' | 'l' => {}
                'I' => { let p = val()?; program(&mut o, &p)?; }
                _ => return Err(fail(&format!("unknown option -{}\n{}", c, HELP))),
            }
        }
    }
    if o.mode == '\0' { eprintln!("tar: one of -c, -x, -t or -r is needed\n{}", HELP); return Err(2); }
    if o.file.is_empty() { o.file = env::var("TAPE").unwrap_or_else(|| String::from("-")); }
    Ok(o)
}

// ---------------------------------------------------------------- streams

struct In { fd: i32, head: Vec<u8>, at: usize, short: bool }
impl In {
    /// Fills `b`; false at the end of the data.
    fn get(&mut self, b: &mut [u8]) -> bool {
        let mut n = 0;
        if self.at < self.head.len() { n = b.len().min(self.head.len() - self.at); b[..n].copy_from_slice(&self.head[self.at..self.at + n]); self.at += n; }
        while n < b.len() { let k = sys::read(self.fd, &mut b[n..]); if k == -4 { continue; } if k <= 0 { self.short = n > 0; return false; } n += k as usize; }
        true
    }
    fn skip(&mut self, mut n: u64) {
        let mut b = vec![0u8; 65536];
        while n > 0 { let k = n.min(b.len() as u64) as usize; if !self.get(&mut b[..k]) { return; } n -= k as u64; }
    }
}

/// Starts `filter` with `input` as its standard input; returns a pipe with its
/// output, or (for `input` = -1) a pipe into it whose output goes to `out`.
fn filter(prog: &str, flag: &str, more: &[String], input: i32, out: i32) -> Result<(i32, i32), i32> {
    let Some(p) = process::find_in_path(prog) else { return Err(fail(&format!("{} is not installed (tpkg install {})", prog, prog))) };
    let (r, w) = sys::pipe().map_err(|e| fail(sys::strerror(e)))?;
    tnu::io::flush();
    let pid = sys::fork();
    if pid < 0 { return Err(fail(sys::strerror(pid))); }
    if pid == 0 {
        if input >= 0 { sys::dup2(input, 0); sys::dup2(w, 1); } else { sys::dup2(r, 0); sys::dup2(out, 1); }
        sys::close(r); sys::close(w);
        let mut a = vec![prog, flag]; a.extend(more.iter().map(|s| s.as_str()));
        sys::execve(&p, &a, &env::vars());
        sys::exit(127);
    }
    if input >= 0 { sys::close(w); Ok((r, pid as i32)) } else { sys::close(r); Ok((w, pid as i32)) }
}

fn magic(d: &[u8]) -> Option<&'static str> {
    if d.starts_with(&[0x1f, 0x8b]) { Some("gzip") } else if d.starts_with(b"BZh") { Some("bzip2") } else if d.starts_with(b"\xfd7zXZ") { Some("xz") } else if d.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) { Some("zstd") } else { None }
}

/// The archive to read, decompressed whatever -z and friends say.
fn open_in(o: &Opt) -> Result<(In, Vec<i32>), i32> {
    let fd = if o.file == "-" { 0 } else { let r = sys::open(&o.file, sys::O_RDONLY, 0); if r < 0 { return Err(fail(&format!("{}: {}", o.file, sys::strerror(r)))); } r as i32 };
    let mut i = In { fd, head: Vec::new(), at: 0, short: false };
    let mut h = vec![0u8; 512]; let mut n = 0;
    while n < h.len() { let k = sys::read(fd, &mut h[n..]); if k <= 0 { break; } n += k as usize; }
    h.truncate(n);
    let Some(prog) = magic(&h) else { i.head = h; return Ok((i, Vec::new())) };
    let mut pids = Vec::new();
    let src = if sys::lseek(fd, 0, 0) == 0 { fd } else {
        // a pipe cannot go back: a child puts the first block in front again
        let (r, w) = sys::pipe().map_err(|e| fail(sys::strerror(e)))?;
        let pid = sys::fork();
        if pid == 0 {
            sys::close(r);
            let mut ok = tnu::io::write_all(w, &h); let mut b = vec![0u8; 65536];
            while ok { let k = sys::read(fd, &mut b); if k == -4 { continue; } if k <= 0 { break; } ok = tnu::io::write_all(w, &b[..k as usize]); }
            sys::exit(0);
        }
        sys::close(w); pids.push(pid as i32); r
    };
    let (r, pid) = filter(prog, "-dc", &[], src, -1)?;
    if src != 0 { sys::close(src); }
    pids.push(pid); i.fd = r;
    Ok((i, pids))
}

// ---------------------------------------------------------------- reading

#[derive(Default, Clone)]
struct Head { path: String, link: String, kind: u8, mode: u32, uid: u32, gid: u32, user: String, group: String, size: u64, mtime: u64, mtime_ns: u64, dev: u64 }

fn num(f: &[u8]) -> u64 {
    if f[0] & 0x80 != 0 { return f[1..].iter().fold((f[0] & 0x3f) as u64, |v, c| v << 8 | *c as u64); }
    f.iter().skip_while(|c| **c == b' ').take_while(|c| (b'0'..=b'7').contains(*c)).fold(0, |v, c| v * 8 + (*c - b'0') as u64)
}
fn text(f: &[u8]) -> String { String::from_utf8_lossy(&f[..f.iter().position(|c| *c == 0).unwrap_or(f.len())]).into_owned() }

fn checksum(h: &[u8]) -> u32 { h.iter().enumerate().map(|(i, b)| if (148..156).contains(&i) { 32 } else { *b as u32 }).sum() }

/// The next member; None at the end.
fn next(i: &mut In) -> Result<Option<Head>, i32> {
    let mut x: BTreeMap<String, String> = BTreeMap::new();
    let (mut name, mut link) = (None, None);
    loop {
        let mut h = [0u8; 512];
        if !i.get(&mut h) { return if i.short { Err(fail("this does not look like a tar archive")) } else { Ok(None) }; }
        if h.iter().all(|b| *b == 0) { return Ok(None); }
        if checksum(&h) as u64 != num(&h[148..156]) { return Err(fail("this does not look like a tar archive")); }
        let size = num(&h[124..136]);
        let kind = if h[156] == 0 { b'0' } else { h[156] };
        if matches!(kind, b'L' | b'K' | b'x' | b'g' | b'X') {
            if size > 1 << 20 { return Err(fail("a name in the archive is too long")); }
            let mut b = vec![0u8; ((size + 511) & !511) as usize];
            if !i.get(&mut b) { return Err(fail("unexpected end of the archive")); }
            b.truncate(size as usize);
            match kind {
                b'L' => name = Some(text(&b)), b'K' => link = Some(text(&b)),
                b'g' => {}
                _ => { let mut r = &b[..]; while let Some(sp) = r.iter().position(|c| *c == b' ') {
                    let n = core::str::from_utf8(&r[..sp]).ok().and_then(|t| t.parse::<usize>().ok()).unwrap_or(0);
                    if n <= sp + 1 || n > r.len() { break; }
                    let t = String::from_utf8_lossy(&r[sp + 1..n - 1]).into_owned();
                    if let Some((k, v)) = t.split_once('=') { x.insert(k.to_string(), v.to_string()); }
                    r = &r[n..];
                } }
            }
            continue;
        }
        let mut path = text(&h[..100]);
        if &h[257..263] == b"ustar\0" { let p = text(&h[345..500]); if !p.is_empty() { path = format!("{}/{}", p, path); } }
        let xn = |k: &str| x.get(k).and_then(|v| v.split('.').next()).and_then(|v| v.parse::<u64>().ok());
        let mut e = Head {
            path: x.get("path").cloned().or(name).unwrap_or(path), link: x.get("linkpath").cloned().or(link).unwrap_or_else(|| text(&h[157..257])), kind,
            mode: num(&h[100..108]) as u32 & 0o7777, uid: xn("uid").unwrap_or(num(&h[108..116])) as u32, gid: xn("gid").unwrap_or(num(&h[116..124])) as u32,
            user: x.get("uname").cloned().unwrap_or_else(|| text(&h[265..297])), group: x.get("gname").cloned().unwrap_or_else(|| text(&h[297..329])),
            size: xn("size").unwrap_or(size), mtime: xn("mtime").unwrap_or(num(&h[136..148])),
            mtime_ns: x.get("mtime").and_then(|v| v.split_once('.')).and_then(|(_, f)| format!("{:0<9}", f)[..9].parse().ok()).unwrap_or(0),
            dev: { let (a, b) = (num(&h[329..337]), num(&h[337..345])); (b & 0xff) | (a & 0xfff) << 8 | (b & !0xff) << 12 },
        };
        if e.path.ends_with('/') && kind == b'0' { e.kind = b'5'; }
        if matches!(e.kind, b'1' | b'2' | b'3' | b'4' | b'5' | b'6') { e.size = 0; }
        return Ok(Some(e));
    }
}

fn excluded(o: &Opt, p: &str) -> bool {
    let p = p.trim_end_matches('/');
    let bare = p.strip_prefix("./").unwrap_or(p);
    o.exclude.iter().any(|x| {
        let x = x.trim_end_matches('/');
        util::glob_match(x, p) || util::glob_match(x, bare) || util::glob_match(x.strip_prefix("./").unwrap_or(x), bare)
            // a pattern may match from any component on
            || bare.match_indices('/').any(|(i, _)| util::glob_match(x, &bare[i + 1..]) || util::glob_match(x, &bare[..i]))
            || (!x.contains('/') && bare.split('/').any(|c| util::glob_match(x, c)))
    })
}

fn listing(o: &Opt, e: &Head) {
    let suffix = match e.kind { b'2' => format!(" -> {}", e.link), b'1' => format!(" link to {}", e.link), _ => String::new() };
    if o.verbose == 0 || (o.mode != 't' && o.verbose == 1) { if o.stdout || o.file == "-" && matches!(o.mode, 'c' | 'r') { eprintln!("{}", e.path) } else { println!("{}", e.path) }; return; }
    let t = match e.kind { b'5' => sys::S_IFDIR, b'2' => sys::S_IFLNK, b'3' => sys::S_IFCHR, b'4' => 0o060000, b'6' => sys::S_IFIFO, _ => sys::S_IFREG };
    let (tm, _, _) = time::localtime(e.mtime);
    let who = |n: &str, id: u32| if o.numeric || n.is_empty() { id.to_string() } else { n.to_string() };
    let size = if matches!(e.kind, b'3' | b'4') { format!("{},{}", (e.dev >> 8) & 0xfff, (e.dev & 0xff) | (e.dev >> 12 & !0xff)) } else { e.size.to_string() };
    let own = format!("{}/{}", who(&e.user, e.uid), who(&e.group, e.gid));
    let line = format!("{} {} {:>w$} {:04}-{:02}-{:02} {:02}:{:02} {}{}", util::mode_string(e.mode | t), own, size, tm.year, tm.month, tm.day, tm.hour, tm.min, e.path, suffix, w = 19usize.saturating_sub(own.len()).max(size.len()));
    if o.stdout || o.file == "-" && o.mode == 'c' { eprintln!("{}", line) } else { println!("{}", line) }
}

/// The path under the target directory, or None for a member to leave out.
fn target(o: &Opt, p: &str) -> Option<String> {
    let mut v: Vec<&str> = p.split('/').filter(|c| !c.is_empty() && *c != ".").collect();
    if !o.absolute && v.contains(&"..") { eprintln!("tar: {}: contains '..': skipped", p); return None; }
    if o.strip > 0 { if v.len() <= o.strip { return None; } v.drain(..o.strip); }
    Some(if o.absolute && p.starts_with('/') { format!("/{}", v.join("/")) } else if v.is_empty() { String::from(".") } else { v.join("/") })
}

/// Does the way to `p` lead out of the directory by a link that this archive
/// made? (`made`: device and inode of those links.) Links that were there
/// before, such as /bin, are the administrator's and are followed.
fn astray(p: &str, made: &BTreeSet<(u64, u64)>, root: &str) -> bool {
    if made.is_empty() { return false; }
    let ends: Vec<usize> = p.match_indices('/').map(|x| x.0).filter(|i| *i > 0).collect();
    for i in ends {
        let Ok(s) = sys::lstat(&p[..i]) else { return false };
        if !s.is_link() || !made.contains(&(s.dev, s.ino)) { continue; }
        let Ok(real) = crate::misc::resolve_as(&p[..i], 1) else { return true };
        if real != root && !real.starts_with(&format!("{}/", root.trim_end_matches('/'))) { return true; }
    }
    false
}

fn extract(o: &Opt) -> i32 {
    let (mut i, pids) = match open_in(o) { Ok(x) => x, Err(c) => return c };
    let mut st = 0;
    let mut found = vec![false; o.names.len()];
    if o.mode == 'x' && !o.stdout {
        let d = if o.names.is_empty() { o.dir.clone() } else { o.names[0].1.clone() };
        let r = sys::chdir(&d); if r < 0 { return fail(&format!("{}: {}", d, sys::strerror(r))); }
    }
    let mut ids: BTreeMap<String, Option<u32>> = BTreeMap::new();
    let mut dirs: Vec<(String, Head)> = Vec::new();
    let mut made = String::new();
    let (mut links, root) = (BTreeSet::new(), crate::misc::resolve_as(".", 1).unwrap_or_else(|_| sys::getcwd()));
    let mut buf = vec![0u8; 256 << 10];
    let mask = sys::umask(0); sys::umask(mask);
    loop {
        let e = match next(&mut i) { Ok(Some(e)) => e, Ok(None) => break, Err(c) => { st = c; break } };
        let pad = (512 - e.size % 512) % 512;
        let norm = |p: &str| p.strip_prefix("./").unwrap_or(p).trim_end_matches('/').to_string();
        let want = o.names.is_empty() || { let p = norm(&e.path); let mut hit = false; for (k, (n, _)) in o.names.iter().enumerate() { let n = norm(n); if p == n || p.starts_with(&format!("{}/", n)) || (o.wildcards && util::glob_match(&n, &p)) { found[k] = true; hit = true; } } hit };
        if !want || excluded(o, &e.path) { i.skip(e.size + pad); continue; }
        if o.mode == 't' { listing(o, &e); i.skip(e.size + pad); continue; }
        let Some(p) = target(o, &e.path) else { i.skip(e.size + pad); continue };
        if o.verbose > 0 { listing(o, &e); }
        let mut bad = |what: &str, r: i64| { eprintln!("tar: {}: {}: {}", p, what, sys::strerror(r)); st = 2; };
        if !o.stdout && !o.absolute && astray(&p, &links, &root) { eprintln!("tar: {}: goes out of the directory through a link of the archive: skipped", p); st = 2; i.skip(e.size + pad); continue; }
        let old = if o.stdout { None } else { sys::lstat(&p).ok() };
        if e.kind != b'5' && !o.stdout {
            if let Some(s) = &old { if o.keep || (o.keep_newer && s.mtime >= e.mtime) { i.skip(e.size + pad); continue; } }
            let up = fs::dirname(&p);
            if up != made { if !fs::is_dir(&up) { let _ = fs::mkdir_p(&up, 0o755); } made = up; }
            // never write through what is there: a link could lead anywhere
            if let Some(s) = &old { if s.is_dir() { sys::rmdir(&p); } else { sys::unlink(&p); } }
        }
        let uid = if o.numeric { e.uid } else { ids.entry(format!("u{}", e.user)).or_insert_with(|| users::by_name(&e.user).map(|u| u.uid)).unwrap_or(e.uid) };
        let gid = if o.numeric { e.gid } else { ids.entry(format!("g{}", e.group)).or_insert_with(|| users::gid_by_name(&e.group)).unwrap_or(e.gid) };
        let mode = if o.perms { e.mode } else { e.mode & 0o777 & !mask };
        let own = |p: &str| { if o.owner { let r = sys::lchown(p, uid, gid); if r < 0 && sys::geteuid() == 0 { return r; } } 0 };
        match e.kind {
            b'5' => {
                if o.stdout { continue; }
                match old { Some(s) if s.is_dir() || (s.is_link() && o.overwrite_dir && fs::is_dir(&p)) => {}
                    Some(_) => { sys::unlink(&p); if let Err(r) = fs::mkdir_p(&p, 0o700) { bad("cannot make the directory", r); continue; } }
                    None => if let Err(r) = fs::mkdir_p(&p, 0o755) { bad("cannot make the directory", r); continue; } }
                let mut e = e; e.uid = uid; e.gid = gid; e.mode = mode;
                dirs.push((p.clone(), e));
            }
            b'2' => { if o.stdout { continue; } let r = sys::symlink(&e.link, &p); if r < 0 { bad("cannot make the link", r); } else { if let Ok(s) = sys::lstat(&p) { links.insert((s.dev, s.ino)); } own(&p); if !o.no_mtime { sys::utimens(&p, (e.mtime, 0), (e.mtime, e.mtime_ns), true); } } }
            b'1' => { if o.stdout { continue; } let Some(t) = target(o, &e.link) else { continue }; if !o.absolute && astray(&t, &links, &root) { eprintln!("tar: {}: links to a file outside the directory: skipped", p); st = 2; continue; } let r = sys::link(&t, &p); if r < 0 { bad(&format!("cannot link to {}", t), r); } }
            b'3' | b'4' | b'6' => {
                if o.stdout { continue; }
                let t = match e.kind { b'3' => sys::S_IFCHR, b'4' => 0o060000, _ => sys::S_IFIFO };
                let r = sys::mknod(&p, t | mode, e.dev); if r < 0 { bad("cannot make the device", r); } else { own(&p); sys::chmod(&p, mode); }
            }
            _ => {
                let fd = if o.stdout { 1 } else { let r = sys::open(&p, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o600); if r < 0 { bad("cannot create", r); i.skip(e.size + pad); continue; } r as i32 };
                if o.stdout { tnu::io::flush(); }
                let mut left = e.size; let mut ok = true;
                while left > 0 {
                    let n = left.min(buf.len() as u64) as usize;
                    if !i.get(&mut buf[..n]) { eprintln!("tar: unexpected end of the archive"); return 2; }
                    if ok && !tnu::io::write_all(fd, &buf[..n]) { eprintln!("tar: {}: cannot write: no space left or I/O error", p); st = 2; ok = false; }
                    left -= n as u64;
                }
                i.skip(pad);
                if fd != 1 {
                    sys::close(fd); own(&p); sys::chmod(&p, mode);
                    if !o.no_mtime { sys::utimens(&p, (e.mtime, e.mtime_ns), (e.mtime, e.mtime_ns), true); }
                }
            }
        }
    }
    // directories last: writing into them changes their time, and one without
    // write permission could not be filled
    for (p, e) in dirs.iter().rev() {
        // it may have become a link since
        if !sys::lstat(p).is_ok_and(|s| s.is_dir() || o.overwrite_dir) || (!o.absolute && astray(p, &links, &root)) { continue; }
        if o.owner { sys::lchown(p, e.uid, e.gid); }
        sys::chmod(p, e.mode);
        if !o.no_mtime { sys::utimens(p, (e.mtime, 0), (e.mtime, e.mtime_ns), true); }
    }
    // let the filter finish: what follows the end mark is padding
    if !pids.is_empty() { let mut b = vec![0u8; 65536]; while sys::read(i.fd, &mut b) > 0 {} sys::close(i.fd); }
    for p in pids { if process::exit_code(process::wait(p)) != 0 && st == 0 { st = fail("the filter failed: the archive is damaged"); } }
    for (k, f) in found.iter().enumerate() { if !f { eprintln!("tar: {}: not found in the archive", o.names[k].0); st = 2; } }
    st
}

// ---------------------------------------------------------------- writing

fn put(h: &mut [u8], v: u64) {
    let w = h.len() - 1;
    let s = format!("{:0w$o}", v);
    if s.len() <= w { h[..w].copy_from_slice(s.as_bytes()); } else { let n = h.len(); for k in 0..n { h[n - 1 - k] = if k < 8 { (v >> (8 * k)) as u8 } else { 0 }; } h[0] = 0x80; }
}

struct Out { fd: i32, buf: Vec<u8>, total: u64, bad: bool }
impl Out {
    fn put(&mut self, d: &[u8]) { self.total += d.len() as u64; self.buf.extend_from_slice(d); if self.buf.len() >= 256 << 10 { self.flush(); } }
    fn flush(&mut self) { if !self.bad && !tnu::io::write_all(self.fd, &self.buf) { self.bad = true; } self.buf.clear(); }
    fn pad(&mut self, n: u64) { let k = ((n - self.total % n) % n) as usize; self.put(&vec![0u8; k]); }
    fn long(&mut self, kind: u8, s: &str) {
        let mut b = s.as_bytes().to_vec(); b.push(0);
        self.head(&Head { path: String::from("././@LongLink"), kind, size: b.len() as u64, mode: 0o644, ..Default::default() });
        self.put(&b); self.pad(512);
    }
    fn head(&mut self, e: &Head) {
        let mut h = [0u8; 512];
        let p = e.path.as_bytes();
        // split at a slash into prefix and name, or say it in an entry of its own
        let cut = if p.len() <= 100 { None } else { (p.len().saturating_sub(101)..p.len().min(156)).find(|i| p[*i] == b'/' && *i > 0 && p.len() - i - 1 <= 100 && p.len() - i > 1) };
        match cut {
            Some(i) => { h[345..345 + i].copy_from_slice(&p[..i]); h[..p.len() - i - 1].copy_from_slice(&p[i + 1..]); }
            None => { if p.len() > 100 { self.long(b'L', &e.path); } let n = p.len().min(100); h[..n].copy_from_slice(&p[..n]); }
        }
        let l = e.link.as_bytes();
        if l.len() > 100 { self.long(b'K', &e.link); }
        h[157..157 + l.len().min(100)].copy_from_slice(&l[..l.len().min(100)]);
        put(&mut h[100..108], e.mode as u64); put(&mut h[108..116], e.uid as u64); put(&mut h[116..124], e.gid as u64);
        put(&mut h[124..136], e.size); put(&mut h[136..148], e.mtime);
        h[156] = e.kind; h[257..263].copy_from_slice(b"ustar\0"); h[263..265].copy_from_slice(b"00");
        for (at, s) in [(265, &e.user), (297, &e.group)] { let b = s.as_bytes(); let n = b.len().min(31); h[at..at + n].copy_from_slice(&b[..n]); }
        if matches!(e.kind, b'3' | b'4') { put(&mut h[329..337], e.dev >> 8 & 0xfff); put(&mut h[337..345], (e.dev & 0xff) | (e.dev >> 12 & !0xff)); }
        let s = format!("{:06o}\0 ", checksum(&h)); h[148..156].copy_from_slice(s.as_bytes());
        self.put(&h);
    }
}

struct Walk { links: BTreeMap<(u64, u64), String>, users: BTreeMap<u32, String>, groups: BTreeMap<u32, String>, skip: Option<(u64, u64)>, there: BTreeMap<String, u64>, st: i32, warned: bool }

fn name_of(e: &Head) -> &str { e.path.trim_end_matches('/') }

fn add(o: &Opt, w: &mut Walk, out: &mut Out, p: &str, dev: Option<u64>) {
    if excluded(o, p) || out.bad { return; }
    let s = match if o.follow { sys::stat(p) } else { sys::lstat(p) } { Ok(s) => s, Err(e) => { eprintln!("tar: {}: {}", p, sys::strerror(e)); w.st = 2; return; } };
    if w.skip == Some((s.dev, s.ino)) { eprintln!("tar: {}: is the archive itself: left out", p); return; }
    let mut name = p.to_string();
    if !o.absolute && name.starts_with('/') { if !w.warned { eprintln!("tar: removing leading '/' from member names"); w.warned = true; } name = name.trim_start_matches('/').to_string(); if name.is_empty() { name.push('.'); } }
    if s.is_dir() && !name.ends_with('/') { name.push('/'); }
    let (uid, user) = o.uid.clone().unwrap_or_else(|| (s.uid, if o.numeric { String::new() } else { w.users.entry(s.uid).or_insert_with(|| users::by_uid(s.uid).map(|u| u.name).unwrap_or_default()).clone() }));
    let (gid, group) = o.gid.clone().unwrap_or_else(|| (s.gid, if o.numeric { String::new() } else { w.groups.entry(s.gid).or_insert_with(|| { let g = users::group_name(s.gid); if g == s.gid.to_string() { String::new() } else { g } }).clone() }));
    let mut e = Head { path: name.clone(), mode: o.omode.unwrap_or(s.mode & 0o7777), uid, gid, user, group, mtime: o.mtime.unwrap_or(s.mtime), dev: s.rdev, ..Default::default() };
    e.kind = match s.mode & sys::S_IFMT { sys::S_IFDIR => b'5', sys::S_IFLNK => b'2', sys::S_IFCHR => b'3', 0o060000 => b'4', sys::S_IFIFO => b'6', sys::S_IFREG => b'0', _ => { eprintln!("tar: {}: socket ignored", p); return; } };
    if e.kind == b'2' { e.link = sys::readlink(p).unwrap_or_default(); }
    if e.kind != b'5' && s.nlink > 1 && !w.there.contains_key(name_of(&e)) { match w.links.get(&(s.dev, s.ino)) { Some(l) => { e.kind = b'1'; e.link = l.clone(); } None => { w.links.insert((s.dev, s.ino), name); } } }
    // -u: only what is newer than the archive has it
    let have = w.there.get(name_of(&e)).is_some_and(|t| *t >= s.mtime);
    let mut fd = -1;
    if e.kind == b'0' && !have { e.size = s.size; let r = sys::open(p, sys::O_RDONLY, 0); if r < 0 { eprintln!("tar: {}: {}", p, sys::strerror(r)); w.st = 2; return; } fd = r as i32; }
    if !have { if o.verbose > 0 { listing(o, &e); } out.head(&e); }
    if fd >= 0 {
        let mut left = e.size; let mut b = vec![0u8; left.clamp(1, 256 << 10) as usize];
        while left > 0 {
            let n = left.min(b.len() as u64) as usize; let k = sys::read(fd, &mut b[..n]);
            if k == -4 { continue; }
            // shorter than its size said: the archive needs that many bytes
            if k <= 0 { eprintln!("tar: {}: changed while it was read; padded with zeros", p); w.st = w.st.max(1); b.fill(0); while left > 0 { let n = left.min(b.len() as u64) as usize; out.put(&b[..n]); left -= n as u64; } break; }
            out.put(&b[..k as usize]); left -= k as u64;
        }
        sys::close(fd); out.pad(512);
    }
    if s.is_dir() && !o.no_recurse && !(o.one_fs && dev.is_some_and(|d| d != s.dev)) {
        match fs::read_dir(p) {
            Ok(mut v) => { v.sort_by(|a, b| a.name.cmp(&b.name)); for x in v { add(o, w, out, &if p.ends_with('/') { format!("{}{}", p, x.name) } else { format!("{}/{}", p, x.name) }, Some(dev.unwrap_or(s.dev))); } }
            Err(r) => { eprintln!("tar: {}: {}", p, sys::strerror(r)); w.st = 2; }
        }
    }
    if o.remove { if s.is_dir() { sys::rmdir(p); } else { sys::unlink(p); } }
}

fn create(o: &Opt) -> i32 {
    if o.names.is_empty() { return fail("no files given: an empty archive is not made"); }
    let mut prog = o.filter;
    if o.auto && prog.is_none() { prog = [(".gz", "gzip"), (".tgz", "gzip"), (".bz2", "bzip2"), (".tbz", "bzip2"), (".xz", "xz"), (".txz", "xz"), (".zst", "zstd")].iter().find(|(s, _)| o.file.ends_with(s)).map(|x| x.1); }
    let mut end = 0;
    let mut there: BTreeMap<String, u64> = BTreeMap::new();
    let fd = if o.file == "-" { if tnu::io::is_tty(1) { return fail("an archive is not written to a terminal (use -f)"); } 1 } else {
        let r = sys::open(&o.file, if o.mode == 'r' { 2 | sys::O_CREAT } else { sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC }, 0o666);
        if r < 0 { return fail(&format!("{}: {}", o.file, sys::strerror(r))); } r as i32
    };
    if o.mode == 'r' {
        if prog.is_some() || fd == 1 { return fail("files cannot be added to a compressed archive or a pipe"); }
        let mut i = In { fd, head: Vec::new(), at: 0, short: false };
        loop { match next(&mut i) { Ok(Some(e)) => { if o.update { let t = there.entry(e.path.trim_end_matches('/').to_string()).or_insert(0); *t = e.mtime.max(*t); } let n = e.size + (512 - e.size % 512) % 512; sys::lseek(fd, n as i64, 1); end = sys::lseek(fd, 0, 1) as u64; } Ok(None) => break, Err(c) => return c } }
        sys::lseek(fd, end as i64, 0); sys::ftruncate(fd, end);
    }
    let skip = if fd == 1 { None } else { sys::fstat(fd).ok().map(|s| (s.dev, s.ino)) };
    let (to, pid) = match prog { Some(p) => match filter(p, "-c", &o.fargs, -1, fd) { Ok(x) => x, Err(c) => return c }, None => (fd, 0) };
    let mut out = Out { fd: to, buf: Vec::new(), total: end, bad: false };
    let mut w = Walk { links: BTreeMap::new(), users: BTreeMap::new(), groups: BTreeMap::new(), skip, there, st: 0, warned: false };
    let home = sys::getcwd();
    let mut cur = String::from(".");
    for (n, d) in &o.names {
        if *d != cur { sys::chdir(&home); let r = sys::chdir(d); if r < 0 { return fail(&format!("{}: {}", d, sys::strerror(r))); } cur = d.clone(); }
        add(o, &mut w, &mut out, if n.len() > 1 { n.trim_end_matches('/') } else { n }, None);
    }
    out.put(&[0u8; 1024]); out.pad(10240); out.flush();
    if to != 1 { sys::close(to); }
    if pid > 0 && process::exit_code(process::wait(pid)) != 0 { return fail("the filter failed"); }
    if out.bad { return fail(&format!("{}: cannot write: no space left or I/O error", o.file)); }
    w.st
}

pub fn tar(a: &[String]) -> i32 {
    let o = match parse(a) { Ok(o) => o, Err(c) => return c };
    let r = if matches!(o.mode, 'c' | 'r') { create(&o) } else { extract(&o) };
    tnu::io::flush();
    r
}
