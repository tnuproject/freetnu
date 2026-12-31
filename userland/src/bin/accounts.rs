//! Accounts and groups: useradd, adduser, usermod, userdel, deluser, groupadd,
//! addgroup, groupmod, groupdel, delgroup, gpasswd, chage, pwck,
//! systemd-sysusers (the accounts packages need, sysusers.d).
//!
//! The four files are changed under one lock, and each is replaced whole.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{env, fs, sys, users};

tnu::entry!(main);

type Res<T> = Result<T, String>;
type Rows = Vec<Vec<String>>;

const PASSWD: &str = "/etc/passwd";
const SHADOW: &str = "/etc/shadow";
const GROUP: &str = "/etc/group";
const LOCK: &str = "/etc/.pwd.lock";

fn main() -> i32 {
    let a = env::args();
    let me = fs::basename(&a[0]).to_string();
    let r = match me.as_str() {
        "useradd" => useradd(&a[1..]), "adduser" => adduser(&a[1..]), "usermod" => usermod(&a[1..]),
        "userdel" | "deluser" => userdel(&a[1..], me == "deluser"),
        "groupadd" | "addgroup" => groupadd(&a[1..], me == "addgroup"), "groupmod" => groupmod(&a[1..]),
        "groupdel" | "delgroup" => groupdel(&a[1..], me == "delgroup"),
        "gpasswd" => gpasswd(&a[1..]), "chage" => chage(&a[1..]), "pwck" => pwck(), "systemd-sysusers" => sysusers(&a[1..]),
        x => Err(format!("unknown name {}", x)),
    };
    match r { Ok(c) => c, Err(e) => { eprintln!("{}: {}", me, e); 1 } }
}

// ------------------------------------------------------------- the files

struct Db { passwd: Rows, shadow: Rows, group: Rows, was: [String; 3], _lock: Lock }

struct Lock(i32);
impl Drop for Lock { fn drop(&mut self) { sys::close(self.0); } }

fn rows(p: &str) -> (String, Rows) {
    let s = fs::read_to_string(p).unwrap_or_default();
    let r = s.lines().filter(|l| !l.trim().is_empty()).map(|l| l.split(':').map(String::from).collect()).collect();
    (s, r)
}
fn text(r: &Rows) -> String { r.iter().map(|l| l.join(":") + "\n").collect() }

fn replace(path: &str, data: &str, mode: u32) -> Res<()> {
    let tmp = format!("{}+", path);
    sys::unlink(&tmp);
    let fail = |e: i64| format!("{}: {}", path, sys::strerror(e));
    let f = fs::File::create(&tmp, mode).map_err(fail)?;
    if !f.write(data.as_bytes()) { sys::unlink(&tmp); return Err(fail(-28)); }
    sys::fsync(f.fd);
    drop(f);
    let r = sys::rename(&tmp, path);
    if r < 0 { return Err(fail(r)); }
    Ok(())
}

impl Db {
    fn open() -> Res<Db> {
        if sys::geteuid() != 0 { return Err(String::from("only root may do this")); }
        let fd = sys::open(LOCK, sys::O_WRONLY | sys::O_CREAT | sys::O_CLOEXEC, 0o600);
        if fd < 0 { return Err(format!("{}: {}", LOCK, sys::strerror(fd))); }
        let lock = Lock(fd as i32);
        sys::flock(lock.0, 2);
        let ((a, passwd), (b, shadow), (c, group)) = (rows(PASSWD), rows(SHADOW), rows(GROUP));
        Ok(Db { passwd, shadow, group, was: [a, b, c], _lock: lock })
    }
    fn save(self) -> Res<()> {
        // the secrets first: an account is never there without its lock
        for (p, r, was, mode) in [(SHADOW, &self.shadow, &self.was[1], 0o600), (GROUP, &self.group, &self.was[2], 0o644), (PASSWD, &self.passwd, &self.was[0], 0o644)] {
            let t = text(r);
            if t != *was { replace(p, &t, mode)?; }
        }
        Ok(())
    }
    fn user(&mut self, name: &str) -> Res<&mut Vec<String>> { self.passwd.iter_mut().find(|r| r[0] == name && r.len() >= 7).ok_or_else(|| format!("user '{}' does not exist", name)) }
    fn has_user(&self, name: &str) -> bool { self.passwd.iter().any(|r| r[0] == name) }
    fn uid_used(&self, id: u32) -> bool { self.passwd.iter().any(|r| num(r, 2) == Some(id)) }
    fn gid_used(&self, id: u32) -> bool { self.group.iter().any(|r| num(r, 2) == Some(id)) }
    fn gid(&self, g: &str) -> Res<u32> {
        self.group.iter().find(|r| r[0] == g).and_then(|r| num(r, 2))
            .or_else(|| g.parse().ok().filter(|&n| self.gid_used(n))).ok_or_else(|| format!("group '{}' does not exist", g))
    }
    fn free(&self, system: bool, user: bool) -> Res<u32> {
        let used = |i: u32| self.gid_used(i) || user && self.uid_used(i);
        let r = if system { (100..1000).rev().find(|&i| !used(i)) } else {
            let top = self.passwd.iter().chain(&self.group).filter_map(|r| num(r, 2)).filter(|n| (1000..60000).contains(n)).max().map_or(1000, |m| m + 1);
            (top..60000).chain(1000..top).find(|&i| !used(i))
        };
        r.ok_or_else(|| String::from("no ID is free"))
    }
    fn shadow(&mut self, name: &str) -> &mut Vec<String> {
        let i = match self.shadow.iter().position(|r| r[0] == name) {
            Some(i) => i,
            None => { self.shadow.push([name, "!", &format!("{}", users::today()), "0", "99999", "7", "", "", ""].map(String::from).to_vec()); self.shadow.len() - 1 }
        };
        self.shadow[i].resize(9, String::new());
        &mut self.shadow[i]
    }
    fn join(&mut self, user: &str, groups: &[String]) -> Res<()> {
        for g in groups {
            let id = self.gid(g)?;
            for r in self.group.iter_mut().filter(|r| num(r, 2) == Some(id)) {
                r.resize(4, String::new());
                if !r[3].split(',').any(|m| m == user) { if !r[3].is_empty() { r[3].push(','); } r[3].push_str(user); }
            }
        }
        Ok(())
    }
    /// Take `user` out of the groups for which `out` says so.
    fn leave(&mut self, user: &str, out: impl Fn(&str) -> bool) {
        for r in self.group.iter_mut().filter(|r| r.len() > 3 && out(&r[0])) { r[3] = r[3].split(',').filter(|m| !m.is_empty() && *m != user).collect::<Vec<_>>().join(","); }
    }
    fn add_group(&mut self, name: &str, id: u32) { self.group.push(vec![name.to_string(), String::from("x"), format!("{}", id), String::new()]); }
}
fn num(r: &[String], i: usize) -> Option<u32> { r.get(i)?.parse().ok() }

fn good_name(n: &str) -> Res<()> {
    let ok = n.len() <= 32 && n.starts_with(|c: char| c.is_ascii_lowercase() || c == '_')
        && n.trim_end_matches('$').chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-' || c == '.');
    if ok { Ok(()) } else { Err(format!("'{}': a name begins with a small letter or '_' and has small letters, digits, '-', '_' and '.'", n)) }
}
fn good_field(what: &str, v: &str) -> Res<()> { if v.contains(':') || v.contains('\n') { Err(format!("{} may not contain ':' or a new line", what)) } else { Ok(()) } }
fn list(s: &str) -> Vec<String> { s.split(',').filter(|x| !x.is_empty()).map(String::from).collect() }
fn id(s: &str) -> Res<u32> { s.parse().ok().filter(|&n: &u32| n < u32::MAX - 1).ok_or_else(|| format!("invalid ID '{}'", s)) }

// ------------------------------------------------------------- options

/// `spec`: "a" a flag, "b:" one with a value, "b:base-dir" with its long name.
struct Opts { set: Vec<(char, String)>, rest: Vec<String> }
fn opts(a: &[String], spec: &[&str], usage: &str) -> Res<Opts> {
    let find = |n: &str, long: bool| spec.iter().find(|s| if long { s[1..].trim_start_matches(':') == n } else { s[..1] == *n }).map(|s| (s.chars().next().unwrap_or(' '), s[1..].starts_with(':')));
    let mut o = Opts { set: Vec::new(), rest: Vec::new() };
    let mut it = a.iter();
    let bad = |x: &str| Err(format!("unknown option {}\nusage: {}", x, usage));
    while let Some(x) = it.next() {
        if x == "--" { o.rest.extend(it.by_ref().cloned()); break; }
        if x == "--help" || x == "-h" && find("h", false).is_none() { println!("usage: {}", usage); sys::exit({ tnu::io::flush(); 0 }); }
        if let Some(l) = x.strip_prefix("--") {
            let (n, v) = match l.split_once('=') { Some((n, v)) => (n, Some(v.to_string())), None => (l, None) };
            let Some((c, takes)) = find(n, true) else { return bad(x) };
            let v = if takes { match v.or_else(|| it.next().cloned()) { Some(v) => v, None => return Err(format!("{} needs a value", x)) } } else { String::new() };
            o.set.push((c, v));
        } else if x.len() > 1 && x.starts_with('-') {
            let cs = &x[1..];
            for (i, c) in cs.char_indices() {
                let Some((c, takes)) = find(&cs[i..i + c.len_utf8()], false) else { return bad(x) };
                if !takes { o.set.push((c, String::new())); continue; }
                let v = if i + 1 < cs.len() { cs[i + 1..].to_string() } else { match it.next() { Some(v) => v.clone(), None => return Err(format!("-{} needs a value", c)) } };
                o.set.push((c, v));
                break;
            }
        } else { o.rest.push(x.clone()); }
    }
    Ok(o)
}
impl Opts {
    fn has(&self, c: char) -> bool { self.set.iter().any(|s| s.0 == c) }
    fn val(&self, c: char) -> Option<&str> { self.set.iter().rev().find(|s| s.0 == c).map(|s| s.1.as_str()) }
    fn one(&self, usage: &str) -> Res<&str> { match self.rest.as_slice() { [n] => Ok(n), _ => Err(format!("usage: {}", usage)) } }
}

// ------------------------------------------------------------- users

struct New { name: String, uid: Option<u32>, group: Option<String>, groups: Vec<String>, gecos: String, home: Option<String>, shell: Option<String>, skel: String, make_home: bool, system: bool, hash: Option<String>, own_group: bool }

fn own(p: &str, u: u32, g: u32) {
    sys::lchown(p, u, g);
    if sys::lstat(p).is_ok_and(|s| s.is_dir()) { for e in fs::read_dir(p).unwrap_or_default() { own(&fs::join(p, &e.name), u, g); } }
}

fn create(n: New) -> Res<(u32, String)> {
    good_name(&n.name)?;
    good_field("the comment", &n.gecos)?;
    let mut db = Db::open()?;
    if db.has_user(&n.name) { return Err(format!("user '{}' already exists", n.name)); }
    let uid = match n.uid { Some(u) if db.uid_used(u) => return Err(format!("user ID {} is taken", u)), Some(u) => u, None => db.free(n.system, true)? };
    let gid = match &n.group {
        Some(g) => db.gid(g)?,
        None if !n.own_group => db.gid("users").or_else(|_| db.gid("100"))?,
        None => match db.gid(&n.name) {
            Ok(_) => return Err(format!("group '{}' already exists: name it with -g to use it", n.name)),
            Err(_) => { let g = if db.gid_used(uid) { db.free(n.system, true)? } else { uid }; db.add_group(&n.name, g); g }
        },
    };
    let home = n.home.unwrap_or_else(|| if n.system { String::from("/") } else { format!("/home/{}", n.name) });
    let shell = n.shell.unwrap_or_else(|| String::from(if n.system { "/sbin/nologin" } else { "/bin/tsh" }));
    good_field("the home directory", &home)?;
    good_field("the shell", &shell)?;
    if !home.starts_with('/') { return Err(String::from("the home directory must be an absolute path")); }
    if !n.system && !fs::exists(&shell) { eprintln!("warning: {} does not exist", shell); }
    db.join(&n.name, &n.groups)?;
    db.passwd.push([&n.name, "x", &format!("{}", uid), &format!("{}", gid), &n.gecos, &home, &shell].map(String::from).to_vec());
    // locked until a password is set
    db.shadow(&n.name)[1] = n.hash.unwrap_or_else(|| String::from("!"));
    db.save()?;
    if n.make_home {
        if fs::exists(&home) { eprintln!("{} exists already: used as it is", home); } else {
            fs::mkdir_p(&home, 0o755).map_err(|e| format!("{}: {}", home, sys::strerror(e)))?;
            for e in fs::read_dir(&n.skel).unwrap_or_default() { let _ = fs::copy_tree(&fs::join(&n.skel, &e.name), &fs::join(&home, &e.name)); }
            own(&home, uid, gid);
        }
    }
    Ok((uid, home))
}

fn blank(name: &str) -> New { New { name: name.to_string(), uid: None, group: None, groups: Vec::new(), gecos: String::new(), home: None, shell: None, skel: String::from("/etc/skel"), make_home: true, system: false, hash: None, own_group: true } }

fn useradd(a: &[String]) -> Res<i32> {
    const U: &str = "useradd [-mMrNU] [-c comment] [-d home] [-e date] [-g group] [-G group,...] [-k skel] [-p hash] [-s shell] [-u uid] name";
    let o = opts(a, &["m:create-home", "Mno-create-home", "rsystem", "Nno-user-group", "Uuser-group", "c:comment", "d:home-dir", "e:expiredate", "g:gid", "G:groups", "k:skel", "p:password", "s:shell", "u:uid", "f:inactive", "K:key", "b:base-dir"]
        .map(|s| if s.starts_with("m:") { "mcreate-home" } else { s }), U)?;
    let mut n = blank(o.one(U)?);
    n.system = o.has('r');
    n.make_home = !o.has('M') && (!n.system || o.has('m'));
    n.own_group = !o.has('N');
    n.uid = o.val('u').map(id).transpose()?;
    n.group = o.val('g').map(String::from);
    n.groups = list(o.val('G').unwrap_or(""));
    n.gecos = o.val('c').unwrap_or("").to_string();
    n.home = o.val('d').map(String::from).or_else(|| o.val('b').map(|b| fs::join(b, &n.name)));
    n.shell = o.val('s').filter(|s| !s.is_empty()).map(String::from);
    if let Some(k) = o.val('k') { n.skel = k.to_string(); }
    n.hash = o.val('p').map(String::from);
    let expire = o.val('e').map(day).transpose()?;
    let (name, quiet) = (n.name.clone(), n.system || n.hash.is_some());
    let (uid, _) = create(n)?;
    if let Some(e) = expire { let mut db = Db::open()?; db.shadow(&name)[7] = e; db.save()?; }
    if !quiet { println!("useradd: created user {} (uid {}), locked until it has a password: passwd {}", name, uid, name); }
    Ok(0)
}

/// The options of Alpine's (busybox) and Debian's adduser; with a terminal and
/// no option against it, it asks for the password.
fn adduser(a: &[String]) -> Res<i32> {
    const U: &str = "adduser [-SDH] [-h home] [-g comment] [-s shell] [-G group] [-u uid] [-k skel] name\n       adduser name group";
    let o = opts(a, &["Ssystem", "Ddisabled-password", "Hno-create-home", "h:home", "g:gecos", "s:shell", "G:ingroup", "u:uid", "k:skel", "Xgroup", "Ldisabled-login", "qquiet", "c:comment"], U)?;
    if let [user, group] = o.rest.as_slice() {
        let mut db = Db::open()?;
        db.user(user)?;
        db.join(user, &[group.clone()])?;
        db.save()?;
        return Ok(0);
    }
    let mut n = blank(o.one(U)?);
    n.system = o.has('S');
    n.make_home = !o.has('H') && (!n.system || o.has('h'));
    n.own_group = !n.system || o.has('X');
    if n.system && !n.own_group && o.val('G').is_none() { n.group = Some(String::from("nobody")); }
    n.uid = o.val('u').map(id).transpose()?;
    n.group = o.val('G').map(String::from).or(n.group);
    n.gecos = o.val('g').or(o.val('c')).unwrap_or("").to_string();
    n.home = o.val('h').map(String::from);
    n.shell = o.val('s').map(String::from);
    if let Some(k) = o.val('k') { n.skel = k.to_string(); }
    // people hear sound and use the camera; services do not
    if !n.system { n.groups = users::DEVICE_GROUPS.iter().filter(|g| users::gid_by_name(g).is_some()).map(|g| g.to_string()).collect(); }
    let ask = !n.system && !o.has('D') && !o.has('L') && tnu::io::is_tty(0);
    let name = n.name.clone();
    let (uid, home) = create(n)?;
    if !o.has('q') { println!("adduser: {} (uid {}), home {}", name, uid, home); }
    if ask { return Ok(tnu::process::run(&["passwd", &name])); }
    Ok(0)
}

fn usermod(a: &[String]) -> Res<i32> {
    const U: &str = "usermod [-aLU] [-c comment] [-d home [-m]] [-e date] [-g group] [-G group,...] [-r] [-l name] [-p hash] [-s shell] [-u uid] user";
    let o = opts(a, &["aappend", "Llock", "Uunlock", "mmove-home", "rremove", "oopt-non-unique", "c:comment", "d:home", "e:expiredate", "g:gid", "G:groups", "l:login", "p:password", "s:shell", "u:uid", "f:inactive"], U)?;
    let name = o.one(U)?.to_string();
    if o.set.is_empty() { return Err(format!("nothing to change\nusage: {}", U)); }
    let mut db = Db::open()?;
    let old = db.user(&name)?.clone();
    let (ouid, ogid) = (num(&old, 2).unwrap_or(0), num(&old, 3).unwrap_or(0));
    for (c, what) in [('c', "the comment"), ('d', "the home directory"), ('s', "the shell")] { if let Some(v) = o.val(c) { good_field(what, v)?; } }
    let uid = match o.val('u').map(id).transpose()? { Some(u) if u != ouid && db.uid_used(u) && !o.has('o') => return Err(format!("user ID {} is taken", u)), Some(u) => u, None => ouid };
    let gid = match o.val('g') { Some(g) => db.gid(g)?, None => ogid };
    if let Some(g) = o.val('G') {
        let g = list(g);
        for x in &g { db.gid(x)?; }
        if o.has('r') { db.leave(&name, |n| g.iter().any(|x| x == n)); } else {
            if !o.has('a') { db.leave(&name, |n| !g.iter().any(|x| x == n)); }
            db.join(&name, &g)?;
        }
    }
    let r = db.user(&name)?;
    r[2] = format!("{}", uid);
    r[3] = format!("{}", gid);
    if let Some(v) = o.val('c') { r[4] = v.to_string(); }
    if let Some(v) = o.val('d') { if !v.starts_with('/') { return Err(String::from("the home directory must be an absolute path")); } r[5] = v.to_string(); }
    if let Some(v) = o.val('s') { if !fs::exists(v) { eprintln!("warning: {} does not exist", v); } r[6] = v.to_string(); }
    let home = r[5].clone();
    let sh = db.shadow(&name);
    if let Some(p) = o.val('p') { sh[1] = p.to_string(); sh[2] = format!("{}", users::today()); }
    if let Some(e) = o.val('e') { sh[7] = day(e)?; }
    if o.has('L') && !sh[1].starts_with('!') { sh[1].insert(0, '!'); }
    if o.has('U') {
        if sh[1].trim_start_matches('!').is_empty() { return Err(String::from("there is no password to unlock: set one with passwd")); }
        sh[1] = sh[1].trim_start_matches('!').to_string();
    }
    if let Some(n) = o.val('l').filter(|n| *n != name) {
        good_name(n)?;
        if db.has_user(n) { return Err(format!("user '{}' already exists", n)); }
        db.user(&name)?[0] = n.to_string();
        db.shadow(&name)[0] = n.to_string();
        for r in db.group.iter_mut().filter(|r| r.len() > 3) { r[3] = r[3].split(',').map(|m| if m == name { n } else { m }).collect::<Vec<_>>().join(","); }
    }
    db.save()?;
    if o.has('m') && home != old[5] && fs::is_dir(&old[5]) {
        if fs::exists(&home) { return Err(format!("{} exists: {} was not moved", home, old[5])); }
        let _ = fs::mkdir_p(&fs::dirname(&home), 0o755);
        if sys::rename(&old[5], &home) < 0 {
            if tnu::process::run(&["cp", "-a", &old[5], &home]) != 0 { return Err(format!("cannot copy {} to {}", old[5], home)); }
            fs::remove_all(&old[5]).map_err(|e| format!("{}: {}", old[5], sys::strerror(e)))?;
        }
    }
    if (uid, gid) != (ouid, ogid) && home.len() > 1 && fs::is_dir(&home) { move_ids(&home, ouid, ogid, uid, gid); }
    Ok(0)
}
fn move_ids(p: &str, ou: u32, og: u32, u: u32, g: u32) {
    let Ok(s) = sys::lstat(p) else { return };
    if s.uid == ou || s.gid == og { sys::lchown(p, if s.uid == ou { u } else { s.uid }, if s.gid == og { g } else { s.gid }); }
    if s.is_dir() { for e in fs::read_dir(p).unwrap_or_default() { move_ids(&fs::join(p, &e.name), ou, og, u, g); } }
}

fn userdel(a: &[String], deb: bool) -> Res<i32> {
    let u = if deb { "deluser [--remove-home] user [group]" } else { "userdel [-fr] user" };
    let o = opts(a, &["rremove", "fforce", "Rremove-home", "qquiet", "Ssystem"], u)?;
    if let (true, [user, group]) = (deb, o.rest.as_slice()) { return gone(user, group); }
    let name = o.one(u)?;
    let mut db = Db::open()?;
    let r = db.user(name)?.clone();
    let uid = num(&r, 2).unwrap_or(0);
    if uid == 0 { return Err(format!("'{}' is the administrator: not removed", name)); }
    if !o.has('f') && in_use(uid) { return Err(format!("user '{}' has running programs: end them first, or use -f", name)); }
    db.passwd.retain(|r| r[0] != name);
    db.shadow.retain(|r| r[0] != name);
    db.leave(name, |_| true);
    // its own group goes too, when nobody else has it
    let used: Vec<Option<u32>> = db.passwd.iter().map(|r| num(r, 3)).collect();
    db.group.retain(|g| g[0] != name || used.contains(&num(g, 2)) || g.get(3).is_some_and(|m| !m.is_empty()));
    db.save()?;
    if o.has('r') || o.has('R') {
        // never somebody else's directory, nor one of the system
        let mine = sys::lstat(&r[5]).is_ok_and(|s| s.is_dir() && s.uid == uid);
        if mine && r[5].matches('/').count() >= 2 { fs::remove_all(&r[5]).map_err(|e| format!("{}: {}", r[5], sys::strerror(e)))?; }
        else if fs::exists(&r[5]) { eprintln!("{} is not the user's own: left there", r[5]); }
        for d in ["/var/mail", "/var/spool/cron/crontabs"] { sys::unlink(&fs::join(d, name)); }
    }
    Ok(0)
}
fn in_use(uid: u32) -> bool {
    fs::read_dir("/proc").unwrap_or_default().iter().filter(|e| e.name.starts_with(|c: char| c.is_ascii_digit()))
        .any(|e| sys::stat(&format!("/proc/{}", e.name)).is_ok_and(|s| s.uid == uid))
}
fn gone(user: &str, group: &str) -> Res<i32> {
    let mut db = Db::open()?;
    db.gid(group)?;
    if !users::groups_of(user).iter().any(|g| g == group) { return Err(format!("'{}' is not a member of '{}'", user, group)); }
    db.leave(user, |g| g == group);
    db.save()?;
    Ok(0)
}

// ------------------------------------------------------------- groups

fn groupadd(a: &[String], deb: bool) -> Res<i32> {
    let u = if deb { "addgroup [-S] [-g gid] group\n       addgroup user group" } else { "groupadd [-fr] [-g gid] [-U user,...] group" };
    let o = opts(a, &["rsystem", "Ssystem", "fforce", "g:gid", "U:users", "oopt-non-unique", "qquiet"], u)?;
    if let (true, [user, group]) = (deb, o.rest.as_slice()) {
        let mut db = Db::open()?;
        db.user(user)?;
        db.join(user, &[group.clone()])?;
        db.save()?;
        return Ok(0);
    }
    let name = o.one(u)?;
    good_name(name)?;
    let mut db = Db::open()?;
    if db.group.iter().any(|r| r[0] == name) { return if o.has('f') { Ok(0) } else { Err(format!("group '{}' already exists", name)) }; }
    let g = match o.val('g').map(id).transpose()? {
        Some(g) if db.gid_used(g) && !o.has('o') => { if !o.has('f') { return Err(format!("group ID {} is taken", g)); } db.free(false, false)? }
        Some(g) => g,
        None => db.free(o.has('r') || o.has('S'), false)?,
    };
    db.add_group(name, g);
    for u in list(o.val('U').unwrap_or("")) { db.user(&u)?; db.join(&u, &[name.to_string()])?; }
    db.save()?;
    Ok(0)
}

fn groupmod(a: &[String]) -> Res<i32> {
    const U: &str = "groupmod [-g gid] [-n name] [-a] [-U user,...] group";
    let o = opts(a, &["g:gid", "n:new-name", "aappend", "U:users", "oopt-non-unique"], U)?;
    let name = o.one(U)?.to_string();
    let mut db = Db::open()?;
    let old = db.gid(&name)?;
    if let Some(g) = o.val('g').map(id).transpose()?.filter(|&g| g != old) {
        if db.gid_used(g) && !o.has('o') { return Err(format!("group ID {} is taken", g)); }
        let s = format!("{}", g);
        for r in db.group.iter_mut().filter(|r| r[0] == name) { r[2] = s.clone(); }
        for r in db.passwd.iter_mut().filter(|r| num(r, 3) == Some(old)) { r[3] = s.clone(); }
    }
    if let Some(u) = o.val('U') {
        for r in db.group.iter_mut().filter(|r| r[0] == name && !o.has('a') && r.len() > 3) { r[3].clear(); }
        for u in list(u) { db.user(&u)?; db.join(&u, &[name.clone()])?; }
    }
    if let Some(n) = o.val('n').filter(|n| *n != name) {
        good_name(n)?;
        if db.group.iter().any(|r| r[0] == n) { return Err(format!("group '{}' already exists", n)); }
        for r in db.group.iter_mut().filter(|r| r[0] == name) { r[0] = n.to_string(); }
    }
    db.save()?;
    Ok(0)
}

fn groupdel(a: &[String], deb: bool) -> Res<i32> {
    let u = if deb { "delgroup group\n       delgroup user group" } else { "groupdel [-f] group" };
    let o = opts(a, &["fforce", "qquiet", "Ssystem"], u)?;
    if let (true, [user, group]) = (deb, o.rest.as_slice()) { return gone(user, group); }
    let name = o.one(u)?;
    let mut db = Db::open()?;
    let g = db.gid(name)?;
    if let Some(p) = db.passwd.iter().find(|r| num(r, 3) == Some(g)).filter(|_| !o.has('f')) { return Err(format!("it is the first group of user '{}'", p[0])); }
    db.group.retain(|r| r[0] != name);
    db.save()?;
    Ok(0)
}

fn gpasswd(a: &[String]) -> Res<i32> {
    const U: &str = "gpasswd -a user group | -d user group | -M user,... group";
    let o = opts(a, &["a:add", "d:delete", "M:members"], U)?;
    let g = o.one(U)?.to_string();
    if let Some(u) = o.val('d') { gone(u, &g)?; println!("Removing user {} from group {}", u, g); return Ok(0); }
    let mut db = Db::open()?;
    db.gid(&g)?;
    let add = match (o.val('a'), o.val('M')) {
        (Some(u), _) => { println!("Adding user {} to group {}", u, g); vec![u.to_string()] }
        (_, Some(m)) => { for r in db.group.iter_mut().filter(|r| r[0] == g && r.len() > 3) { r[3].clear(); } list(m) }
        _ => return Err(format!("usage: {}", U)),
    };
    for u in add { db.user(&u)?; db.join(&u, &[g.clone()])?; }
    db.save()?;
    Ok(0)
}

// ------------------------------------------------------------- ageing

/// YYYY-MM-DD, or days since 1970, or "" (-1) for never.
fn day(s: &str) -> Res<String> {
    if s.is_empty() || s == "-1" { return Ok(String::new()); }
    if let Ok(n) = s.parse::<u32>() { return Ok(format!("{}", n)); }
    let v: Vec<i64> = s.split('-').filter_map(|x| x.parse().ok()).collect();
    match v.as_slice() { [y, m, d] if (1..=12).contains(m) && (1..=31).contains(d) && *y >= 1970 => Ok(format!("{}", days(*y, *m, *d))), _ => Err(format!("invalid date '{}': use YYYY-MM-DD", s)) }
}
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y / 400, y % 400);
    era * 146097 + yoe * 365 + yoe / 4 - yoe / 100 + (153 * ((m + 9) % 12) + 2) / 5 + d - 1 - 719468
}
fn date(n: &str, none: &str) -> String {
    let Ok(z) = n.parse::<i64>() else { return none.to_string() };
    let z = z + 719468;
    let (era, doe) = (z / 146097, z % 146097);
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    format!("{:04}-{:02}-{:02}", yoe + era * 400 + (m <= 2) as i64, m, doy - (153 * mp + 2) / 5 + 1)
}

fn chage(a: &[String]) -> Res<i32> {
    const U: &str = "chage -l user | [-d date] [-E date] [-I days] [-m days] [-M days] [-W days] user";
    let o = opts(a, &["llist", "d:lastday", "E:expiredate", "I:inactive", "m:mindays", "M:maxdays", "W:warndays"], U)?;
    let name = o.one(U)?.to_string();
    let mut db = Db::open()?;
    db.user(&name)?;
    if o.has('l') || o.set.is_empty() {
        let s = db.shadow(&name).clone();
        let plus = |a: &str, b: &str| match (a.parse::<i64>(), b.parse::<i64>()) { (Ok(a), Ok(b)) if b < 99999 => date(&format!("{}", a + b), "never"), _ => String::from("never") };
        println!("Last password change:           {}", if s[2] == "0" { String::from("must be changed at the next login") } else { date(&s[2], "never") });
        println!("Password expires:               {}", plus(&s[2], &s[4]));
        println!("Account expires:                {}", date(&s[7], "never"));
        println!("Days between changes, at least: {}", if s[3].is_empty() { "0" } else { &s[3] });
        println!("Days between changes, at most:  {}", if s[4].is_empty() { "-" } else { &s[4] });
        println!("Days of warning:                {}", if s[5].is_empty() { "-" } else { &s[5] });
        return Ok(0);
    }
    for (c, i) in [('d', 2), ('m', 3), ('M', 4), ('W', 5), ('I', 6), ('E', 7)] { if let Some(v) = o.val(c) { let v = day(v)?; db.shadow(&name)[i] = v; } }
    db.save()?;
    Ok(0)
}

/// What sysusers.d says: users and groups of daemons, made where they are missing.
fn sysusers(a: &[String]) -> Res<i32> {
    let mut files: Vec<(String, String)> = Vec::new();
    for d in ["/etc/sysusers.d", "/run/sysusers.d", "/usr/local/lib/sysusers.d", "/usr/lib/sysusers.d"] {
        for e in fs::read_dir(d).unwrap_or_default() { if e.name.ends_with(".conf") && !files.iter().any(|f| f.0 == e.name) { files.push((e.name.clone(), format!("{}/{}", d, e.name))); } }
    }
    for f in a.iter().filter(|f| !f.starts_with('-')) { let n = fs::basename(f).to_string(); files.retain(|x| x.0 != n); files.push((n, f.clone())); }
    files.sort();
    let lines: Vec<Vec<String>> = files.iter().flat_map(|f| fs::read_to_string(&f.1).unwrap_or_default().lines().map(tnu::units::split).filter(|w| w.len() > 1 && !w[0].starts_with('#')).collect::<Vec<_>>()).collect();
    let field = |w: &[String], i: usize| w.get(i).map(|s| s.as_str()).filter(|s| *s != "-" && !s.is_empty()).map(String::from);
    let mut db = Db::open()?;
    let was = (db.passwd.len(), db.group.len());
    let mut joined = false;
    // the groups first: users name them
    for w in lines.iter().filter(|w| w[0].starts_with('g')) {
        if db.gid(&w[1]).is_ok() { continue; }
        good_name(&w[1])?;
        let g = match field(w, 2).and_then(|n| n.parse().ok()).filter(|g| !db.gid_used(*g)) { Some(g) => g, None => db.free(true, false)? };
        db.add_group(&w[1], g);
    }
    for w in lines.iter().filter(|w| w[0].starts_with('u')) {
        let n = &w[1];
        if db.has_user(n) { continue; }
        good_name(n)?;
        let ids = field(w, 2).unwrap_or_default();
        let (u, g) = ids.split_once(':').unwrap_or((&ids, ""));
        let uid = match u.parse().ok().filter(|u| !db.uid_used(*u)) { Some(u) => u, None => db.free(true, true)? };
        let gid = if !g.is_empty() { db.gid(g)? } else if let Ok(g) = db.gid(n) { g } else { let g = if db.gid_used(uid) { db.free(true, false)? } else { uid }; db.add_group(n, g); g };
        let (gecos, home, shell) = (field(w, 3).unwrap_or_default(), field(w, 4).unwrap_or_else(|| String::from("/")), field(w, 5).unwrap_or_else(|| String::from("/usr/bin/nologin")));
        good_field("the comment", &gecos)?; good_field("the home directory", &home)?; good_field("the shell", &shell)?;
        db.passwd.push([n, "x", &format!("{}", uid), &format!("{}", gid), &gecos, &home, &shell].map(String::from).to_vec());
        db.shadow(n)[1] = String::from("!*");
    }
    for w in lines.iter().filter(|w| w[0].starts_with('m') && w.len() > 2) {
        if !db.has_user(&w[1]) { continue; }
        if db.gid(&w[2]).is_err() { good_name(&w[2])?; let g = db.free(true, false)?; db.add_group(&w[2], g); }
        if db.group.iter().any(|r| r[0] == w[2] && r.get(3).is_some_and(|m| m.split(',').any(|x| *x == w[1]))) { continue; }
        db.join(&w[1], &[w[2].clone()])?; joined = true;
    }
    if joined || was != (db.passwd.len(), db.group.len()) { db.save()?; }
    Ok(0)
}

fn pwck() -> Res<i32> {
    let db = Db::open()?;
    let mut bad = 0;
    let mut say = |m: String| { println!("{}", m); bad = 2; };
    for (i, r) in db.passwd.iter().enumerate() {
        if r.len() != 7 || num(r, 2).is_none() || num(r, 3).is_none() { say(format!("{}: line of '{}' is not valid", PASSWD, r[0])); continue; }
        if db.passwd[..i].iter().any(|x| x[0] == r[0]) { say(format!("user '{}' is there twice", r[0])); }
        if num(r, 3).is_some_and(|g| !db.gid_used(g)) { say(format!("user '{}': no group {}", r[0], r[3])); }
        let person = num(r, 2).is_some_and(|u| u == 0 || (1000..60000).contains(&u));
        if person && !fs::is_dir(&r[5]) { say(format!("user '{}': no directory {}", r[0], r[5])); }
        if !r[6].is_empty() && !fs::exists(&r[6]) { say(format!("user '{}': no shell {}", r[0], r[6])); }
        if person && !db.shadow.iter().any(|s| s[0] == r[0]) { say(format!("user '{}': no line in {}", r[0], SHADOW)); }
    }
    for r in &db.shadow { if !db.has_user(&r[0]) { say(format!("{}: '{}' is no user", SHADOW, r[0])); } }
    for (i, r) in db.group.iter().enumerate() {
        if r.len() < 3 || num(r, 2).is_none() { say(format!("{}: line of '{}' is not valid", GROUP, r[0])); continue; }
        if db.group[..i].iter().any(|x| x[0] == r[0]) { say(format!("group '{}' is there twice", r[0])); }
        for m in r.get(3).map_or("", |s| s).split(',').filter(|m| !m.is_empty()) { if !db.has_user(m) { say(format!("group '{}': member '{}' is no user", r[0], m)); } }
    }
    Ok(bad)
}
