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

pub fn hash_password(pw: &str) -> String {
    let mut salt = [0u8; 8];
    if let Ok(f) = crate::fs::File::open("/dev/urandom") { crate::sys::read(f.fd, &mut salt); }
    let salt: String = salt.iter().map(|b| alloc::format!("{:02x}", b)).collect();
    let mut d = salt.clone().into_bytes(); d.extend_from_slice(pw.as_bytes());
    alloc::format!("$tnu${}${}", salt, crate::sha256::hex(&d))
}

/// Returns true if `pw` is correct. An empty shadow field means no password.
pub fn check_password(user: &str, pw: &str) -> bool {
    let Some(f) = shadow_field(user) else { return false };
    if f.is_empty() { return true; }
    if f.starts_with('!') || f.starts_with('*') { return false; }
    let parts: Vec<&str> = f.split('$').collect(); // ["", "tnu", salt, hash]
    if parts.len() != 4 || parts[1] != "tnu" { return false; }
    let mut d = String::from(parts[2]).into_bytes(); d.extend_from_slice(pw.as_bytes());
    crate::sha256::hex(&d) == parts[3]
}

pub fn has_password(user: &str) -> bool { shadow_field(user).map(|f| !f.is_empty()).unwrap_or(true) }

pub fn set_password(user: &str, pw: &str) -> Result<(), i64> {
    let s = crate::fs::read_to_string("/etc/shadow").unwrap_or_default();
    let hash = if pw.is_empty() { String::new() } else { hash_password(pw) };
    let mut out = String::new();
    let mut found = false;
    for l in s.lines() {
        let mut f: Vec<String> = l.split(':').map(String::from).collect();
        if f.first().map(|x| x.as_str()) == Some(user) { if f.len() < 2 { f.resize(2, String::new()); } f[1] = hash.clone(); found = true; }
        out.push_str(&f.join(":")); out.push('\n');
    }
    if !found { out.push_str(&alloc::format!("{}:{}:0:0:99999:7:::\n", user, hash)); }
    crate::fs::write_mode("/etc/shadow", out.as_bytes(), 0o600)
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
