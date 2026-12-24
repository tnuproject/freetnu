//! Who may do what as root: /etc/sudoers, for sudo and for the PolicyKit
//! service of the desktop.
use crate::prelude::*;
use crate::{fs, sys, users};

/// What /etc/sudoers (and /etc/sudoers.d) lets a user do. The usual syntax:
///   USER HOSTS=(RUNAS) [NOPASSWD:] COMMANDS     USER: name, %group, #uid, ALL
/// The last rule that matches counts, `!COMMAND` forbids. A line with only a
/// name allows everything, and so does the group wheel without any line.
/// Aliases are not supported: such a line gives no right.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Right { No, Password, Free }

pub fn sudoers() -> String {
    let mut t = fs::read_to_string("/etc/sudoers").unwrap_or_default();
    let mut names: Vec<String> = fs::read_dir("/etc/sudoers.d").unwrap_or_default().into_iter().map(|e| e.name).filter(|n| !n.contains('.') && !n.ends_with('~')).collect();
    names.sort();
    for n in names {
        let f = format!("/etc/sudoers.d/{}", n);
        // somebody else's file gives no rights
        if sys::stat(&f).is_ok_and(|s| s.uid == 0 && s.mode & 0o022 == 0) { t.push('\n'); t.push_str(&fs::read_to_string(&f).unwrap_or_default()); }
    }
    t.replace("\\\n", " ")
}

pub fn is_who(w: &str, u: &users::User, groups: &[String]) -> bool {
    let (w, no) = match w.strip_prefix('!') { Some(x) => (x, true), None => (w, false) };
    let r = w == "ALL" || w == u.name || w.strip_prefix('%').is_some_and(|g| groups.iter().any(|x| x == g)) || w.strip_prefix('#').is_some_and(|n| n.parse() == Ok(u.uid));
    r != no
}

pub fn may(text: &str, me: &users::User, groups: &[String], target: &users::User, cmd: Option<&str>, args: &[String]) -> Right {
    let mut right = if groups.iter().any(|g| g == "wheel" || g == "sudo") { Right::Password } else { Right::No };
    for l in text.lines() {
        let l = l.trim();
        // `#1000` at the start is a user, other `#` a comment
        if l.is_empty() || l.starts_with('@') || l.starts_with("Defaults") || (l.starts_with('#') && !l[1..].starts_with(|c: char| c.is_ascii_digit())) { continue; }
        let Some((left, spec)) = l.split_once('=') else {
            if l.split_whitespace().count() == 1 && l == me.name { right = Right::Password; }
            continue;
        };
        let mut f: Vec<&str> = left.split(|c: char| c == ',' || c.is_whitespace()).filter(|x| !x.is_empty()).collect();
        let host = f.pop().unwrap_or("");
        if host != "ALL" && host != sys::uname().nodename && host != "localhost" { continue; }
        if f.is_empty() || !f.iter().any(|w| is_who(w, me, groups)) { continue; }
        // (RUNAS) and the tags stay in force for the commands after them
        let (mut runas, mut tag) = (String::from("root"), Right::Password);
        for part in spec.split(',') {
            let mut c = part.trim();
            if let Some((r, rest)) = c.strip_prefix('(').and_then(|x| x.split_once(')')) { runas = r.split(':').next().unwrap_or("").trim().to_string(); c = rest.trim(); }
            while let Some((t, rest)) = c.split_once(':') {
                if t.is_empty() || !t.chars().all(|x| x.is_ascii_uppercase() || x == '_') { break; }
                match t { "NOPASSWD" => tag = Right::Free, "PASSWD" => tag = Right::Password, _ => {} }
                c = rest.trim();
            }
            if !(runas == "ALL" || runas == target.name || (runas.is_empty() && target.uid == me.uid)) { continue; }
            let (c, no) = match c.strip_prefix('!') { Some(x) => (x.trim(), true), None => (c, false) };
            let hit = c == "ALL" || cmd.is_some_and(|p| {
                let mut w = c.split_whitespace();
                let path = w.next().unwrap_or("");
                // the file itself and not its path: /bin is /usr/bin. The name counts
                // too, because one file has many names (cat, chmod, rm...)
                let one = |a: &str, b: &str| matches!((sys::stat(a), sys::stat(b)), (Ok(x), Ok(y)) if x.dev == y.dev && x.ino == y.ino);
                let dir = p.rsplit_once('/').map_or("/", |(d, _)| if d.is_empty() { "/" } else { d });
                let same = if path.ends_with('/') { one(path, dir) } else { fs::basename(path) == fs::basename(p) && one(path, p) };
                let want: Vec<&str> = w.collect();
                same && (want.is_empty() || (want == ["\"\""] && args.is_empty()) || want == args.iter().map(|a| a.as_str()).collect::<Vec<_>>())
            });
            if hit { right = if no { Right::No } else { tag }; }
        }
    }
    right
}

/// Whether a user administers this computer: may run everything as root,
/// after typing their password (Password) or without (Free: a rule says so, or
/// the account has no password).
pub fn admin(u: &users::User) -> Right {
    if u.uid == 0 { return Right::Free; }
    let Some(root) = users::by_uid(0) else { return Right::No };
    match may(&sudoers(), u, &users::groups_of(&u.name), &root, None, &[]) {
        Right::Password if !users::has_password(&u.name) => Right::Free,
        r => r,
    }
}
