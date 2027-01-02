//! /etc/passwd, /etc/shadow, /etc/group handling.
use alloc::string::String;
use alloc::vec::Vec;

#[derive(Clone, Debug)]
pub struct User { pub name: String, pub uid: u32, pub gid: u32, pub gecos: String, pub home: String, pub shell: String }

pub fn all() -> Vec<User> {
    let Ok(s) = crate::fs::read_to_string("/etc/passwd") else { return Vec::new() };
    s.lines().filter_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        if f.len() < 7 { return None; }
        Some(User { name: f[0].into(), uid: f[2].parse().ok()?, gid: f[3].parse().ok()?, gecos: f[4].into(), home: f[5].into(), shell: f[6].into() })
    }).collect()
}

pub fn by_name(n: &str) -> Option<User> { all().into_iter().find(|u| u.name == n) }
pub fn by_uid(uid: u32) -> Option<User> { all().into_iter().find(|u| u.uid == uid) }
pub fn name_of(uid: u32) -> String { by_uid(uid).map(|u| u.name).unwrap_or_else(|| alloc::format!("{}", uid)) }
/// The groups that sound cards and cameras belong to.
pub const DEVICE_GROUPS: [&str; 2] = ["audio", "video"];
pub fn gid_by_name(n: &str) -> Option<u32> {
    crate::fs::read_to_string("/etc/group").unwrap_or_default().lines()
        .find_map(|l| { let mut f = l.split(':'); if f.next()? != n { return None; } f.nth(1)?.trim().parse().ok() })
}
pub fn group_name(gid: u32) -> String {
    if let Ok(s) = crate::fs::read_to_string("/etc/group") {
        for l in s.lines() { let f: Vec<&str> = l.split(':').collect(); if f.len() >= 3 && f[2].parse() == Ok(gid) { return f[0].into(); } }
    }
    alloc::format!("{}", gid)
}
/// This process becomes the user: IDs, and the groups of /etc/group in place of
/// the caller's.
pub fn switch_to(u: &User) {
    let mut g = alloc::vec![u.gid];
    for x in groups_of(&u.name).iter().filter_map(|n| gid_by_name(n)) { if !g.contains(&x) { g.push(x); } }
    crate::sys::setgroups(&g);
    crate::sys::setgid(u.gid);
    crate::sys::setuid(u.uid);
}
pub fn groups_of(user: &str) -> Vec<String> {
    let mut v = Vec::new();
    if let Ok(s) = crate::fs::read_to_string("/etc/group") {
        for l in s.lines() { let f: Vec<&str> = l.split(':').collect(); if f.len() >= 4 && f[3].split(',').any(|m| m == user) { v.push(String::from(f[0])); } }
    }
    v
}

fn shadow_field(user: &str) -> Option<String> {
    let s = crate::fs::read_to_string("/etc/shadow").ok()?;
    s.lines().find_map(|l| { let mut it = l.split(':'); if it.next() == Some(user) { it.next().map(String::from) } else { None } })
}

/// A line's third field in /etc/shadow: today, in days. 0 would mean "expired,
/// change it now", and sshd refuses the login then.
pub fn today() -> u64 { (crate::time::now() / 86400).max(1) }

pub fn random(buf: &mut [u8]) { if let Ok(f) = crate::fs::File::open("/dev/urandom") { crate::sys::read(f.fd, buf); } }

const B64: &[u8; 64] = b"./0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz";

/// `$6$` (SHA-512 crypt): what crypt(3) of every libc knows, so programs that
/// read /etc/shadow themselves (sshd) accept the password too.
pub fn hash_password(pw: &str) -> String {
    let mut r = [0u8; 16];
    random(&mut r);
    let salt: String = r.iter().map(|b| B64[(b & 63) as usize] as char).collect();
    sha512_crypt(pw.as_bytes(), &salt, None)
}

/// SHA-512 crypt as specified by Ulrich Drepper ("Unix crypt using SHA-256 and
/// SHA-512"). `rounds`: only when the hash names them.
fn sha512_crypt(pw: &[u8], salt: &str, rounds: Option<u32>) -> String {
    use sha2::{Digest, Sha512};
    let salt = &salt.as_bytes()[..salt.len().min(16)];
    let n = rounds.unwrap_or(5000).clamp(1000, 999_999_999);
    let fill = |d: &[u8], len: usize| -> Vec<u8> { d.iter().copied().cycle().take(len).collect() };
    let b = Sha512::new().chain_update(pw).chain_update(salt).chain_update(pw).finalize();
    let mut a = Sha512::new().chain_update(pw).chain_update(salt).chain_update(fill(&b, pw.len()));
    let mut k = pw.len();
    while k > 0 { if k & 1 != 0 { a.update(b); } else { a.update(pw); } k >>= 1; }
    let mut c = a.finalize();
    let mut dp = Sha512::new();
    for _ in 0..pw.len() { dp.update(pw); }
    let p = fill(&dp.finalize(), pw.len());
    let mut ds = Sha512::new();
    for _ in 0..16 + c[0] as usize { ds.update(salt); }
    let s = fill(&ds.finalize(), salt.len());
    for i in 0..n {
        let mut h = Sha512::new();
        if i & 1 != 0 { h.update(&p); } else { h.update(c); }
        if i % 3 != 0 { h.update(&s); }
        if i % 7 != 0 { h.update(&p); }
        if i & 1 != 0 { h.update(c); } else { h.update(&p); }
        c = h.finalize();
    }
    let mut out = String::from("$6$");
    if let Some(r) = rounds { out.push_str(&alloc::format!("rounds={}$", r)); }
    out.extend(salt.iter().map(|&b| b as char));
    out.push('$');
    let mut enc = |w: u32, n: usize| for i in 0..n { out.push(B64[(w >> (6 * i) & 63) as usize] as char); };
    for i in 0..21 {
        // the bytes in the order of the specification: three columns, rotated
        let (x, y, z) = match i % 3 { 0 => (i, i + 21, i + 42), 1 => (i + 21, i + 42, i), _ => (i + 42, i, i + 21) };
        enc((c[x] as u32) << 16 | (c[y] as u32) << 8 | c[z] as u32, 4);
    }
    enc(c[63] as u32, 2);
    out
}

/// Does `pw` match the hash `f` of a shadow line?
fn matches(f: &str, pw: &str) -> bool {
    let parts: Vec<&str> = f.split('$').collect();
    // compare everything, whatever differs first
    let same = |a: &str, b: &str| a.len() == b.len() && a.bytes().zip(b.bytes()).fold(0, |d, (x, y)| d | (x ^ y)) == 0;
    match parts.as_slice() {
        ["", "6", r, salt, _] => match r.strip_prefix("rounds=").and_then(|r| r.parse().ok()) { Some(n) => same(&sha512_crypt(pw.as_bytes(), salt, Some(n)), f), None => false },
        ["", "6", salt, _] => same(&sha512_crypt(pw.as_bytes(), salt, None), f),
        // FreeTNU up to 0.5.0; a new password replaces it
        ["", "tnu", salt, hash] => same(&crate::sha256::hex(alloc::format!("{}{}", salt, pw).as_bytes()), hash),
        _ => false,
    }
}

/// Returns true if `pw` is correct. An empty shadow field means no password.
pub fn check_password(user: &str, pw: &str) -> bool {
    let Some(f) = shadow_field(user) else { return false };
    if f.is_empty() { return true; }
    if f.starts_with('!') || f.starts_with('*') { return false; }
    if f.starts_with("$6$") || f.starts_with("$tnu$") { matches(&f, pw) } else { pam_knows(user, pw) }
}

/// An account that comes from another system has its password in that one's way
/// (Debian and Arch Linux: yescrypt, `$y$`). crypt(3) of the C library knows them
/// all, and Linux-PAM's helper asks it for us, where it is installed.
fn pam_knows(user: &str, pw: &str) -> bool {
    use crate::sys;
    let Some(p) = ["/usr/bin/unix_chkpwd", "/usr/sbin/unix_chkpwd"].into_iter().find(|p| sys::stat(p).is_ok_and(|s| s.uid == 0 && s.mode & 0o022 == 0)) else { return false };
    if pw.len() > 511 || pw.contains('\0') { return false; }
    // (the pipe has room for it, so nobody has to read yet)
    let Ok((r, w)) = sys::pipe() else { return false };
    let said = crate::io::write_all(w, pw.as_bytes()) && crate::io::write_all(w, b"\0");
    sys::close(w);
    let pid = if said { sys::fork() } else { -1 };
    if pid == 0 {
        if r != 0 { sys::dup2(r, 0); sys::close(r); }
        // it tells anybody but root only about themselves
        sys::setresuid(0, 0, 0);
        sys::execve(p, &[p, user, "nonull"], &[]);
        sys::exit(127);
    }
    sys::close(r);
    let mut st = -1;
    pid > 0 && sys::wait4(pid as i32, &mut st, 0) == pid && st == 0
}

/// Why this account may not be used now, from the dates in /etc/shadow.
pub fn refused(user: &str) -> Option<&'static str> {
    let s = crate::fs::read_to_string("/etc/shadow").ok()?;
    let f: Vec<&str> = s.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f[0] == user)?;
    let n = |i: usize| f.get(i).and_then(|x| x.parse::<u64>().ok());
    if n(7).is_some_and(|e| today() >= e) { return Some("this account has expired"); }
    None
}
/// Must the password be changed before the session starts?
pub fn must_change(user: &str) -> bool {
    let s = crate::fs::read_to_string("/etc/shadow").unwrap_or_default();
    let Some(f) = s.lines().map(|l| l.split(':').collect::<Vec<_>>()).find(|f| f[0] == user) else { return false };
    let n = |i: usize| f.get(i).and_then(|x| x.parse::<u64>().ok());
    !f.get(1).is_none_or(|h| h.is_empty()) && n(2) == Some(0) || matches!((n(2), n(4)), (Some(d), Some(m)) if m < 99999 && today() > d + m)
}

/// Somebody has logged in at this computer, so its screen shows something:
/// the graphics driver on trial (gfx-driver.sh) has passed.
pub fn screen_works() {
    if crate::sys::rename("/var/lib/gfx/trying", "/var/lib/gfx/good") == 0 { crate::sys::sync(); }
}

/// Asks for a new password and sets it: for one that has run out.
pub fn renew(user: &str) -> bool {
    crate::println!("The password must be changed now.");
    let p = read_password("New password: ");
    let ok = !p.is_empty() && p == read_password("Retype new password: ") && !check_password(user, &p) && set_password(user, &p).is_ok();
    if !ok { crate::println!("The password was not changed."); }
    ok
}

/// (locked, has a password)
pub fn password_state(user: &str) -> (bool, bool) {
    let f = shadow_field(user).unwrap_or_default();
    (f.starts_with(['!', '*']), !f.trim_start_matches(['!', '*']).is_empty())
}

pub fn has_password(user: &str) -> bool { shadow_field(user).map(|f| !f.is_empty()).unwrap_or(true) }

pub fn set_password(user: &str, pw: &str) -> Result<(), i64> {
    let hash = if pw.is_empty() { String::new() } else { hash_password(pw) };
    // read under the lock too: two changes at once would lose one
    let _lock = PwLock::take();
    let s = crate::fs::read_to_string("/etc/shadow").unwrap_or_default();
    let mut out = String::new();
    let mut found = false;
    for l in s.lines() {
        let mut f: Vec<String> = l.split(':').map(String::from).collect();
        if f.first().map(|x| x.as_str()) == Some(user) { if f.len() < 2 { f.resize(2, String::new()); } f[1] = hash.clone(); if f.len() > 2 { f[2] = alloc::format!("{}", today()); } found = true; }
        out.push_str(&f.join(":")); out.push('\n');
    }
    if !found { out.push_str(&alloc::format!("{}:{}:{}:0:99999:7:::\n", user, hash, today())); }
    write_shadow(&out)
}

struct PwLock(i32);
impl PwLock {
    fn take() -> PwLock {
        let fd = crate::sys::open("/etc/.pwd.lock", crate::sys::O_WRONLY | crate::sys::O_CREAT | crate::sys::O_CLOEXEC, 0o600) as i32;
        if fd >= 0 { crate::sys::flock(fd, 2); }
        PwLock(fd)
    }
}
impl Drop for PwLock { fn drop(&mut self) { if self.0 >= 0 { crate::sys::close(self.0); } } }

/// The whole file at once: a crash or a full disk leaves the old one.
fn write_shadow(s: &str) -> Result<(), i64> {
    crate::sys::unlink("/etc/shadow+");
    crate::fs::write_mode("/etc/shadow+", s.as_bytes(), 0o600).and_then(|_| match crate::sys::rename("/etc/shadow+", "/etc/shadow") { 0 => Ok(()), e => Err(e) })
}

/// Change the password field of `user` as it is written.
pub fn edit_hash(user: &str, f: impl Fn(&str) -> String) -> Result<(), i64> {
    let _lock = PwLock::take();
    let s = crate::fs::read_to_string("/etc/shadow")?;
    let mut found = false;
    let out: String = s.lines().map(|l| {
        let mut v: Vec<String> = l.split(':').map(String::from).collect();
        if v[0] == user && v.len() > 1 { v[1] = f(&v[1]); found = true; }
        v.join(":") + "\n"
    }).collect();
    if found { write_shadow(&out) } else { Err(-2) }
}

/// Prompt for a password with echo off.
pub fn read_password(prompt: &str) -> String {
    crate::print!("{}", prompt); crate::io::flush();
    let old = crate::term::get_mode();
    crate::term::set_mode(crate::term::MODE_CANON | crate::term::MODE_ISIG);
    let pw = crate::io::read_line_stdin().unwrap_or_default();
    crate::term::set_mode(old);
    crate::println!();
    pw
}
