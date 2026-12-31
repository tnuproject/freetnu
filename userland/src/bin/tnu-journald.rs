//! tnu-journald: what programs write to the journal of systemd (sd_journal(3):
//! Qt, SDDM, NetworkManager...) and to the system log (syslog(3), /dev/log).
//! A line of a service goes where its other output goes, /var/log/bootd/NAME.log
//! (bootctl logs NAME); everybody else's into /var/log/messages.
#![no_std]
#![no_main]

use tnu::prelude::*;
use tnu::{bootd, fs, net, sys};

tnu::entry!(main);

const DIR: &str = "/run/systemd/journal";
const MESSAGES: &str = "/var/log/messages";
const MOST: u64 = 2 << 20;

fn listen(path: &str) -> i32 {
    let fd = net::socket(net::AF_UNIX, net::SOCK_DGRAM | net::SOCK_CLOEXEC, 0) as i32;
    if fd < 0 { return -1; }
    sys::unlink(path);
    let mut sa = vec![1u8, 0];
    sa.extend_from_slice(path.as_bytes()); sa.push(0);
    if net::bind(fd, &sa) < 0 { sys::close(fd); return -1; }
    sys::chmod(path, 0o666);
    net::setsockopt_int(fd, 1, 16, 1); // SO_PASSCRED
    fd
}

/// One message, who sent it (pid, uid) and a file that came with it.
fn receive(fd: i32, buf: &mut [u8]) -> Option<(usize, u32, u32, Option<i32>)> {
    let iov = [buf.as_mut_ptr() as u64, buf.len() as u64];
    let mut ctl = [0u64; 32];
    let mut hdr = [0u64, 0, iov.as_ptr() as u64, 1, ctl.as_mut_ptr() as u64, 256, 0];
    let n = unsafe { sys::syscall6(47, fd as u64, hdr.as_mut_ptr() as u64, 0x4000_0040, 0, 0, 0) }; // CMSG_CLOEXEC | DONTWAIT
    if n < 0 { return None; }
    let c: &[u8] = unsafe { core::slice::from_raw_parts(ctl.as_ptr() as *const u8, (hdr[5] as usize).min(256)) };
    let word = |at: usize| u32::from_le_bytes(c[at..at + 4].try_into().unwrap());
    let (mut at, mut pid, mut uid, mut file) = (0, 0, 0, None);
    while at + 16 <= c.len() {
        let len = word(at) as usize;
        if len < 16 || at + len > c.len() { break; }
        match word(at + 12) { 2 if len >= 28 => (pid, uid) = (word(at + 16), word(at + 20)), 1 if len >= 20 => file = Some(word(at + 16) as i32), _ => {} }
        at += (len + 7) & !7;
    }
    Some((n as usize, pid, uid, file))
}

/// The fields of the journal's own protocol: KEY=VALUE lines, or KEY, a length
/// and that many bytes.
fn fields(mut b: &[u8]) -> Vec<(String, String)> {
    let mut out = Vec::new();
    while let Some(e) = b.iter().position(|c| *c == b'\n') {
        let line = &b[..e];
        match line.iter().position(|c| *c == b'=') {
            Some(q) => { out.push((String::from_utf8_lossy(&line[..q]).into_owned(), String::from_utf8_lossy(&line[q + 1..]).into_owned())); b = &b[e + 1..]; }
            None => {
                let rest = &b[e + 1..];
                if rest.len() < 8 { break; }
                let n = u64::from_le_bytes(rest[..8].try_into().unwrap()) as usize;
                if rest.len() - 8 < n { break; }
                out.push((String::from_utf8_lossy(line).into_owned(), String::from_utf8_lossy(&rest[8..8 + n]).into_owned()));
                b = &rest[(8 + n + 1).min(rest.len())..];
            }
        }
    }
    out
}

/// The service a program belongs to: it or one of its parents is the one bootd started.
fn unit_of(mut pid: u32) -> Option<String> {
    let st = fs::read_to_string("/run/bootd/status").ok()?;
    for _ in 0..12 {
        if pid <= 1 { return None; }
        if let Some(l) = st.lines().find(|l| l.split('\t').nth(2).and_then(|p| p.parse::<u32>().ok()) == Some(pid)) { return l.split('\t').next().map(String::from); }
        let s = fs::read_to_string(&format!("/proc/{}/stat", pid)).ok()?;
        pid = s.rsplit_once(')')?.1.split_whitespace().nth(1)?.parse().ok()?;
    }
    None
}

fn write(pid: u32, uid: u32, who: &str, text: &str) {
    let file = if uid == 0 || pid == 0 { unit_of(pid).map(|n| format!("{}/{}.log", bootd::LOGS, n)) } else { None }.unwrap_or_else(|| String::from(MESSAGES));
    if file == MESSAGES && sys::stat(MESSAGES).is_ok_and(|s| s.size > MOST) { sys::rename(MESSAGES, "/var/log/messages.1"); }
    let when = tnu::time::format_date(tnu::time::now());
    let mut s = String::new();
    for l in text.lines().filter(|l| !l.trim().is_empty()) { s.push_str(&if file == MESSAGES { format!("{} {}[{}]: {}\n", when, who, pid, l) } else { format!("{}: {}\n", who, l) }); }
    let _ = fs::append(&file, s.as_bytes());
}

fn main() -> i32 {
    if fs::mkdir_p(DIR, 0o755).is_err() { return 1; }
    let (journal, log) = (listen(&format!("{}/socket", DIR)), listen(&format!("{}/dev-log", DIR)));
    if journal < 0 || log < 0 { eprintln!("tnu-journald: no sockets in {}", DIR); return 1; }
    sys::unlink("/dev/log");
    sys::symlink(&format!("{}/dev-log", DIR), "/dev/log");
    if !fs::exists(MESSAGES) { let _ = fs::write(MESSAGES, b""); sys::chmod(MESSAGES, 0o640); }
    let mut buf = vec![0u8; 256 << 10];
    loop {
        let mut p = [journal, log].map(|fd| sys::PollFd { fd, events: 1, revents: 0 });
        sys::poll(&mut p, -1);
        while let Some((n, pid, uid, file)) = receive(journal, &mut buf) {
            // (a long one comes as a file)
            let long = file.map(|f| { let mut v = vec![0u8; 256 << 10]; let n = unsafe { sys::syscall6(17, f as u64, v.as_mut_ptr() as u64, v.len() as u64, 0, 0, 0) }; sys::close(f); v.truncate(n.max(0) as usize); v });
            let f = fields(long.as_deref().unwrap_or(&buf[..n]));
            let get = |k: &str| f.iter().find(|x| x.0 == k).map(|x| x.1.as_str());
            if get("PRIORITY").and_then(|p| p.trim().parse::<u32>().ok()).unwrap_or(6) > 6 { continue; }
            let comm = fs::read_to_string(&format!("/proc/{}/comm", pid)).unwrap_or_default();
            let who = get("SYSLOG_IDENTIFIER").filter(|w| !w.is_empty()).unwrap_or(comm.trim());
            if let Some(m) = get("MESSAGE") { write(pid, uid, who, m); }
        }
        while let Some((n, pid, uid, _)) = receive(log, &mut buf) {
            let t = String::from_utf8_lossy(&buf[..n]).into_owned();
            let t = t.trim_end_matches(['\0', '\n']);
            // <PRI>Mmm dd hh:mm:ss NAME[PID]: TEXT
            let (pri, t) = match t.strip_prefix('<').and_then(|r| r.split_once('>')) { Some((p, r)) => (p.parse::<u32>().unwrap_or(13), r), None => (13, t) };
            if pri & 7 > 6 { continue; }
            let t = if t.len() > 16 && t.as_bytes()[3] == b' ' && t.as_bytes()[15] == b' ' && t.is_char_boundary(16) { &t[16..] } else { t };
            let (who, m) = t.split_once(": ").unwrap_or(("", t));
            write(pid, uid, who.split('[').next().unwrap_or(who), m);
        }
    }
}
