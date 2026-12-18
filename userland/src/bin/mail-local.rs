//! mail.local — local mail delivery agent (installed setuid root at
//! /usr/libexec/mail.local, like BSD mail.local(8)).
//!
//!   mail.local <user>      append the RFC 5322 message on stdin to /var/mail/<user>
//!
//! The envelope sender is always the *real* uid of the caller, so it cannot
//! be forged. The mailbox is opened without following symlinks, is created
//! owned by the recipient with mode 0600, and must be a plain single-link file.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{fs, sys, users};
tnu::entry!(main);

const MAX: usize = 25 * 1024 * 1024;
const O_NOFOLLOW: u32 = 0o400000;

fn main() -> i32 {
    let args = tnu::env::args();
    let Some(rcpt) = args.get(1) else { eprintln!("usage: mail.local <user>"); return 64 };
    if rcpt.is_empty() || rcpt.contains('/') || rcpt.starts_with('.') { eprintln!("mail.local: bad recipient"); return 67; }
    let Some(u) = users::by_name(rcpt) else { eprintln!("mail.local: {}: no such user", rcpt); return 67 };
    let sender = users::name_of(sys::getuid());

    let mut msg = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = sys::read(0, &mut buf);
        if n <= 0 { break; }
        msg.extend_from_slice(&buf[..n as usize]);
        if msg.len() > MAX { eprintln!("mail.local: message too large"); return 73; }
    }
    if msg.is_empty() { eprintln!("mail.local: empty message"); return 65; }

    let _ = fs::mkdir_p("/var/mail", 0o755);
    let path = format!("/var/mail/{}", u.name);
    let existed = sys::lstat(&path).is_ok();
    if let Ok(st) = sys::lstat(&path) {
        if !st.is_file() || st.nlink != 1 || st.uid != u.uid { eprintln!("mail.local: {}: unsafe mailbox, not delivering", path); return 73; }
    }
    let fd = sys::open(&path, sys::O_WRONLY | sys::O_APPEND | sys::O_CREAT | O_NOFOLLOW, 0o600);
    if fd < 0 { eprintln!("mail.local: {}: {}", path, sys::strerror(fd)); return 73; }
    let fd = fd as i32;
    if !existed { let _ = sys::chown(&path, u.uid, u.gid); let _ = sys::chmod(&path, 0o600); }

    let host = fs::read_to_string("/etc/hostname").unwrap_or_else(|_| String::from("localhost"));
    let mut out = format!("From {}@{} {}\n", sender, host.trim(), ctime(tnu::time::now())).into_bytes();
    let text = String::from_utf8_lossy(&msg).replace("\r\n", "\n");
    let mut body_started = false;
    for line in text.split_inclusive('\n') {
        // mboxrd: quote "From " lines (and already quoted ones) in the body
        let l = line.trim_end_matches('\n');
        if body_started && l.trim_start_matches('>').starts_with("From ") { out.push(b'>'); }
        if l.is_empty() { body_started = true; }
        out.extend_from_slice(line.as_bytes());
    }
    if !out.ends_with(b"\n") { out.push(b'\n'); }
    out.push(b'\n');
    let ok = tnu::io::write_all(fd, &out);
    sys::close(fd);
    if !ok { eprintln!("mail.local: write error"); return 74; }
    0
}

fn ctime(t: u64) -> String {
    let tm = tnu::time::gmtime(t);
    format!("{} {} {:2} {:02}:{:02}:{:02} {}", tnu::time::WDAYS[tm.wday as usize], tnu::time::MONTHS[tm.month as usize - 1], tm.day, tm.hour, tm.min, tm.sec, tm.year)
}
