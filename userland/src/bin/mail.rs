//! mail — FreeTNU mail user agent (BSD mailx-style), for the shell.
//!
//!   mail                          read your mailbox (/var/mail/$USER)
//!   mail -f FILE                  read another mbox file
//!   mail -H                       list message headers and exit
//!   mail [-s subj] [-c cc] [-b bcc] [-a file] to...
//!                                 send a message (body from stdin; on a
//!                                 terminal end it with "." or Ctrl-D)
//!   mail setup                    configure an internet mail account
//!   mail fetch                    download new mail over IMAP (TLS)
//!   mail test                     check the account settings
//!
//! Local users (alice, alice@localhost, alice@<hostname>) get mail through
//! /usr/libexec/mail.local. Internet addresses go out over SMTP with TLS
//! (STARTTLS on 587, implicit TLS on 465) and IMAP over TLS (993), using
//! curl for the TLS sessions: `tpkg install curl` once.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{fs, io, sys, time, users};
tnu::entry!(main);

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

// ------------------------------------------------------------------ helpers

fn me() -> users::User {
    users::by_uid(sys::getuid()).unwrap_or(users::User { name: String::from("nobody"), uid: sys::getuid(), gid: 0, gecos: String::new(), home: String::from("/tmp"), shell: String::new() })
}
fn hostname() -> String { fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()).unwrap_or_else(|_| String::from("localhost")) }
fn mailbox_path() -> String { format!("/var/mail/{}", me().name) }

fn random_hex(n: usize) -> String {
    let mut b = vec![0u8; n];
    let fd = sys::open("/dev/urandom", sys::O_RDONLY, 0);
    if fd >= 0 { sys::read(fd as i32, &mut b); sys::close(fd as i32); }
    b.iter().map(|x| format!("{:02x}", x)).collect()
}

fn b64_encode(d: &[u8]) -> String {
    let mut s = String::new();
    for c in d.chunks(3) {
        let n = (c[0] as u32) << 16 | (*c.get(1).unwrap_or(&0) as u32) << 8 | *c.get(2).unwrap_or(&0) as u32;
        for i in 0..4 {
            if i <= c.len() { s.push(B64[(n >> (18 - 6 * i)) as usize & 63] as char); } else { s.push('='); }
        }
    }
    s
}

fn b64_decode(s: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let (mut acc, mut bits) = (0u32, 0);
    for c in s.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' | b'-' => 62, b'/' | b'_' => 63, _ => continue } as u32;
        acc = acc << 6 | v; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); }
    }
    out
}

fn qp_decode(s: &str, header: bool) -> Vec<u8> {
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        match b[i] {
            b'=' if i + 1 < b.len() && b[i + 1] == b'\n' => i += 2,
            b'=' if i + 2 < b.len() => match u8::from_str_radix(core::str::from_utf8(&b[i + 1..i + 3]).unwrap_or("zz"), 16) {
                Ok(v) => { out.push(v); i += 3; }
                Err(_) => { out.push(b'='); i += 1; }
            },
            b'_' if header => { out.push(b' '); i += 1; }
            c => { out.push(c); i += 1; }
        }
    }
    out
}

/// RFC 2047 encoded words (=?UTF-8?B?...?= / =?charset?Q?...?=) → text
fn decode_words(s: &str) -> String {
    let mut out = String::new();
    let mut rest = s;
    while let Some(p) = rest.find("=?") {
        let Some(q) = rest[p + 2..].find("?=").map(|q| q + p + 2) else { break };
        let parts: Vec<&str> = rest[p + 2..q].splitn(3, '?').collect();
        if parts.len() != 3 { out.push_str(&rest[..p + 2]); rest = &rest[p + 2..]; continue; }
        let pre = &rest[..p];
        if !(pre.trim().is_empty() && !out.is_empty()) { out.push_str(pre); }
        let bytes = if parts[1].eq_ignore_ascii_case("b") { b64_decode(parts[2]) } else { qp_decode(parts[2], true) };
        if parts[0].to_ascii_lowercase().contains("8859") || parts[0].eq_ignore_ascii_case("windows-1252") {
            out.extend(bytes.iter().map(|&c| c as char));
        } else { out.push_str(&String::from_utf8_lossy(&bytes)); }
        rest = &rest[q + 2..];
    }
    out.push_str(rest);
    out
}

fn encode_header(s: &str) -> String {
    if s.is_ascii() { String::from(s) } else { format!("=?UTF-8?B?{}?=", b64_encode(s.as_bytes())) }
}

fn rfc2822_date(t: u64) -> String {
    let tm = time::gmtime(t);
    format!("{}, {:02} {} {} {:02}:{:02}:{:02} +0000", time::WDAYS[tm.wday as usize], tm.day, time::MONTHS[tm.month as usize - 1], tm.year, tm.hour, tm.min, tm.sec)
}

fn prompt(p: &str) -> Option<String> {
    print!("{}", p);
    io::flush();
    io::read_line_stdin().map(|s| s.trim_end_matches(['\r', '\n']).to_string())
}

/// Run a program, optionally feeding stdin, and capture its stdout.
fn capture(path: &str, argv: &[&str], input: Option<&[u8]>) -> (i32, Vec<u8>) {
    let Ok((r, w)) = sys::pipe() else { return (127, Vec::new()) };
    let inp = if input.is_some() { sys::pipe().ok() } else { None };
    io::flush();
    let pid = sys::fork();
    if pid == 0 {
        sys::dup2(w, 1);
        if let Some((ir, iw)) = inp { sys::dup2(ir, 0); sys::close(iw); sys::close(ir); }
        sys::close(r); sys::close(w);
        let env = tnu::env::vars();
        let e = sys::execve(path, argv, &env);
        eprintln!("mail: cannot run {}: {}", path, sys::strerror(e));
        sys::exit(127);
    }
    sys::close(w);
    if let Some((ir, iw)) = inp {
        sys::close(ir);
        io::write_all(iw, input.unwrap());
        sys::close(iw);
    }
    let mut out = Vec::new();
    let mut buf = [0u8; 8192];
    loop { let n = sys::read(r, &mut buf); if n <= 0 { break; } out.extend_from_slice(&buf[..n as usize]); }
    sys::close(r);
    if pid < 0 { return (127, out); }
    let mut st = 0;
    sys::wait4(pid as i32, &mut st, 0);
    (tnu::process::exit_code(st), out)
}

// ------------------------------------------------------------------ account

struct Account { name: String, address: String, smtp: String, imap: String, user: String, password: String }

fn account_path() -> String { format!("{}/.config/mail/account", me().home) }

fn load_account() -> Option<Account> {
    let t = fs::read_to_string(&account_path()).ok()?;
    let mut a = Account { name: String::new(), address: String::new(), smtp: String::new(), imap: String::new(), user: String::new(), password: String::new() };
    for l in t.lines() {
        let Some((k, v)) = l.split_once('=') else { continue };
        let v = v.trim().to_string();
        match k.trim() { "name" => a.name = v, "address" => a.address = v, "smtp" => a.smtp = v, "imap" => a.imap = v, "user" => a.user = v, "password" => a.password = v, _ => {} }
    }
    if a.address.is_empty() { None } else { Some(a) }
}

fn presets(domain: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match domain {
        "gmail.com" | "googlemail.com" => ("smtp.gmail.com:587", "imap.gmail.com:993", "Gmail needs an app password (Google account > Security > App passwords)"),
        "outlook.com" | "hotmail.com" | "live.com" | "msn.com" | "outlook.it" | "hotmail.it" => ("smtp-mail.outlook.com:587", "outlook.office365.com:993", "Outlook.com may require an app password"),
        "yahoo.com" | "yahoo.it" => ("smtp.mail.yahoo.com:465", "imap.mail.yahoo.com:993", "Yahoo needs an app password"),
        "icloud.com" | "me.com" | "mac.com" => ("smtp.mail.me.com:587", "imap.mail.me.com:993", "iCloud needs an app-specific password"),
        "libero.it" => ("smtp.libero.it:465", "imapmail.libero.it:993", ""),
        "gmx.com" | "gmx.net" | "gmx.de" => ("mail.gmx.com:587", "imap.gmx.com:993", "enable IMAP/POP in the GMX settings first"),
        "proton.me" | "protonmail.com" => ("127.0.0.1:1025", "127.0.0.1:1143", "Proton needs the Proton Mail Bridge running"),
        "fastmail.com" => ("smtp.fastmail.com:465", "imap.fastmail.com:993", "Fastmail needs an app password"),
        _ => return None,
    })
}

fn setup() -> i32 {
    let u = me();
    println!("Mail account setup — settings are stored in {} (mode 0600).", account_path());
    let address = prompt("Email address: ").unwrap_or_default();
    if !address.contains('@') { eprintln!("mail: invalid address"); return 1; }
    let name = prompt(&format!("Your name [{}]: ", if u.gecos.is_empty() { &u.name } else { &u.gecos })).unwrap_or_default();
    let name = if name.is_empty() { if u.gecos.is_empty() { u.name.clone() } else { u.gecos.clone() } } else { name };
    let domain = address.rsplit('@').next().unwrap_or("").to_ascii_lowercase();
    let (ds, di, note) = presets(&domain).map(|(a, b, c)| (a.to_string(), b.to_string(), c)).unwrap_or_else(|| (format!("smtp.{}:587", domain), format!("imap.{}:993", domain), ""));
    if !note.is_empty() { println!("Note: {}", note); }
    let smtp = prompt(&format!("SMTP server [{}]: ", ds)).unwrap_or_default();
    let imap = prompt(&format!("IMAP server [{}]: ", di)).unwrap_or_default();
    let user = prompt(&format!("Login name [{}]: ", address)).unwrap_or_default();
    let password = users::read_password("Password (app password): ");
    let cfg = format!("# FreeTNU mail account\nname={}\naddress={}\nsmtp={}\nimap={}\nuser={}\npassword={}\n",
        name, address, if smtp.is_empty() { ds } else { smtp }, if imap.is_empty() { di } else { imap }, if user.is_empty() { address.clone() } else { user }, password);
    let _ = fs::mkdir_p(&format!("{}/.config/mail", u.home), 0o700);
    if let Err(e) = fs::write_mode(&account_path(), cfg.as_bytes(), 0o600) { eprintln!("mail: cannot save settings: {}", sys::strerror(e)); return 1; }
    let _ = sys::chmod(&account_path(), 0o600);
    println!("Saved. Try: mail test");
    0
}

fn curl_path() -> Option<String> {
    ["/usr/bin/curl", "/bin/curl", "/usr/local/bin/curl"].iter().find(|p| fs::exists(p)).map(|p| p.to_string())
        .or_else(|| tnu::process::find_in_path("curl"))
}

/// A private netrc so the password never appears on a command line.
struct Netrc(String);
impl Netrc {
    fn new(a: &Account, host: &str) -> Option<Netrc> {
        let p = format!("/tmp/.mail-{}-{}", me().uid, random_hex(8));
        let h = host.split(':').next().unwrap_or(host);
        fs::write_mode(&p, format!("machine {} login {} password {}\n", h, a.user, a.password).as_bytes(), 0o600).ok()?;
        Some(Netrc(p))
    }
}
impl Drop for Netrc { fn drop(&mut self) { let _ = sys::unlink(&self.0); } }

fn smtp_url(hostport: &str) -> String {
    let port = hostport.rsplit(':').next().unwrap_or("587");
    if port == "465" { format!("smtps://{}", hostport) } else { format!("smtp://{}", hostport) }
}

// ------------------------------------------------------------------ sending

struct Draft { to: Vec<String>, cc: Vec<String>, bcc: Vec<String>, subject: String, body: String, attach: Vec<String>, in_reply_to: String }

fn is_local(addr: &str) -> Option<String> {
    let a = addr.trim().trim_start_matches('<').trim_end_matches('>');
    match a.split_once('@') {
        None => Some(a.to_string()),
        Some((u, h)) if h == "localhost" || h.eq_ignore_ascii_case(&hostname()) => Some(u.to_string()),
        _ => None,
    }
}

fn build_message(d: &Draft, from: &str) -> Vec<u8> {
    let mut m = String::new();
    m.push_str(&format!("Date: {}\n", rfc2822_date(time::now())));
    m.push_str(&format!("From: {}\n", from));
    m.push_str(&format!("To: {}\n", d.to.join(", ")));
    if !d.cc.is_empty() { m.push_str(&format!("Cc: {}\n", d.cc.join(", "))); }
    m.push_str(&format!("Subject: {}\n", encode_header(&d.subject)));
    m.push_str(&format!("Message-ID: <{}@{}>\n", random_hex(12), hostname()));
    if !d.in_reply_to.is_empty() { m.push_str(&format!("In-Reply-To: {}\nReferences: {}\n", d.in_reply_to, d.in_reply_to)); }
    m.push_str("MIME-Version: 1.0\nUser-Agent: FreeTNU mail\n");
    let text = format!("Content-Type: text/plain; charset=UTF-8\nContent-Transfer-Encoding: 8bit\n\n{}{}", d.body, if d.body.ends_with('\n') { "" } else { "\n" });
    if d.attach.is_empty() {
        m.push_str(&text);
    } else {
        let b = format!("=_freetnu_{}", random_hex(8));
        m.push_str(&format!("Content-Type: multipart/mixed; boundary=\"{}\"\n\nThis is a MIME message.\n--{}\n{}", b, b, text));
        for p in &d.attach {
            let data = fs::read(p).unwrap_or_default();
            let name = fs::basename(p);
            m.push_str(&format!("--{}\nContent-Type: application/octet-stream; name=\"{}\"\nContent-Disposition: attachment; filename=\"{}\"\nContent-Transfer-Encoding: base64\n\n", b, name, name));
            let enc = b64_encode(&data);
            for chunk in enc.as_bytes().chunks(76) { m.push_str(core::str::from_utf8(chunk).unwrap_or("")); m.push('\n'); }
        }
        m.push_str(&format!("--{}--\n", b));
    }
    m.into_bytes()
}

fn send(d: &Draft) -> i32 {
    let u = me();
    let acct = load_account();
    let all: Vec<String> = d.to.iter().chain(d.cc.iter()).chain(d.bcc.iter()).cloned().collect();
    let (local, remote): (Vec<String>, Vec<String>) = all.into_iter().partition(|a| is_local(a).is_some());
    let from = match &acct {
        Some(a) if a.name.is_empty() => a.address.clone(),
        Some(a) => format!("{} <{}>", encode_header(&a.name), a.address),
        None => format!("{} <{}@{}>", encode_header(if u.gecos.is_empty() { &u.name } else { &u.gecos }), u.name, hostname()),
    };
    let msg = build_message(d, &from);
    for a in &d.attach { if !fs::exists(a) { eprintln!("mail: {}: no such file", a); return 1; } }
    let mut rc = 0;
    for l in &local {
        let user = is_local(l).unwrap();
        let (r, _) = capture("/usr/libexec/mail.local", &["mail.local", &user], Some(&msg));
        if r != 0 { rc = 1; } else { println!("Delivered to {} (local)", user); }
    }
    if !remote.is_empty() {
        let Some(a) = acct else { eprintln!("mail: no account for internet mail; run 'mail setup' first"); return 1 };
        let Some(curl) = curl_path() else { eprintln!("mail: sending internet mail needs curl for TLS: sudo tpkg install curl"); return 1 };
        let Some(nr) = Netrc::new(&a, &a.smtp) else { eprintln!("mail: cannot create temporary file"); return 1 };
        let tmp = format!("/tmp/.mail-msg-{}-{}", u.uid, random_hex(8));
        if fs::write_mode(&tmp, &msg, 0o600).is_err() { eprintln!("mail: cannot write temporary file"); return 1; }
        let url = smtp_url(&a.smtp);
        let mut argv: Vec<String> = vec!["curl".into(), "-sS".into(), "--ssl-reqd".into(), "--netrc-file".into(), nr.0.clone(), "--url".into(), url,
            "--mail-from".into(), a.address.clone(), "--upload-file".into(), tmp.clone()];
        for r in &remote { argv.push("--mail-rcpt".into()); argv.push(r.trim().trim_start_matches('<').trim_end_matches('>').to_string()); }
        let av: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
        let (r, _) = capture(&curl, &av, None);
        let _ = sys::unlink(&tmp);
        if r != 0 { eprintln!("mail: SMTP delivery failed (curl exit {}); check 'mail test'", r); rc = 1; }
        else { println!("Sent to {} via {}", remote.join(", "), a.smtp); }
        // keep a copy in ~/sent
        let _ = fs::append(&format!("{}/sent", u.home), &[format!("From {} {}\n", a.address, time::format_date(time::now())).as_bytes(), &msg, b"\n"].concat());
    }
    rc
}

fn read_body_tty() -> String {
    println!("(end the message with a line containing only \".\" or Ctrl-D)");
    let mut body = String::new();
    loop {
        let Some(l) = io::read_line_stdin() else { break };
        if l == "." { break; }
        body.push_str(&l); body.push('\n');
    }
    body
}

fn compose(args: &[String]) -> i32 {
    let mut d = Draft { to: Vec::new(), cc: Vec::new(), bcc: Vec::new(), subject: String::new(), body: String::new(), attach: Vec::new(), in_reply_to: String::new() };
    let mut i = 0;
    let mut have_subject = false;
    while i < args.len() {
        let a = &args[i];
        let next = || args.get(i + 1).cloned().unwrap_or_default();
        match a.as_str() {
            "-s" => { d.subject = next(); have_subject = true; i += 1; }
            "-c" => { d.cc.extend(next().split(',').map(|s| s.trim().to_string())); i += 1; }
            "-b" => { d.bcc.extend(next().split(',').map(|s| s.trim().to_string())); i += 1; }
            "-a" => { d.attach.push(next()); i += 1; }
            _ => d.to.extend(a.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty())),
        }
        i += 1;
    }
    if d.to.is_empty() { eprintln!("mail: no recipients"); return 1; }
    let tty = io::is_tty(0);
    if !have_subject && tty { d.subject = prompt("Subject: ").unwrap_or_default(); }
    d.body = if tty { read_body_tty() } else { String::from_utf8_lossy(&io::Reader::new(0).read_all()).into_owned() };
    if tty && d.cc.is_empty() {
        if let Some(cc) = prompt("Cc: ") { d.cc.extend(cc.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty())); }
    }
    send(&d)
}

// ------------------------------------------------------------------ mailbox

#[derive(Clone)]
struct Msg { from_line: String, headers: Vec<(String, String)>, body: String, deleted: bool, read: bool }

impl Msg {
    fn h(&self, k: &str) -> String {
        self.headers.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| decode_words(v)).unwrap_or_default()
    }
    fn raw(&self) -> String {
        let mut s = format!("{}\n", self.from_line);
        for (k, v) in &self.headers {
            if k.eq_ignore_ascii_case("Status") { continue; }
            s.push_str(&format!("{}: {}\n", k, v));
        }
        if self.read { s.push_str("Status: RO\n"); }
        s.push('\n');
        for l in self.body.split_inclusive('\n') {
            if l.trim_start_matches('>').starts_with("From ") { s.push('>'); }
            s.push_str(l);
        }
        if !s.ends_with('\n') { s.push('\n'); }
        s.push('\n');
        s
    }
}

fn parse_headers(text: &str) -> (Vec<(String, String)>, String) {
    let mut headers: Vec<(String, String)> = Vec::new();
    let mut lines = text.split_inclusive('\n');
    for l in lines.by_ref() {
        let t = l.trim_end_matches(['\n', '\r']);
        if t.is_empty() { break; }
        if (t.starts_with(' ') || t.starts_with('\t')) && !headers.is_empty() {
            let last = headers.last_mut().unwrap();
            last.1.push(' '); last.1.push_str(t.trim());
        } else if let Some((k, v)) = t.split_once(':') {
            headers.push((k.trim().to_string(), v.trim().to_string()));
        }
    }
    (headers, lines.collect())
}

fn parse_mbox(text: &str) -> Vec<Msg> {
    let mut msgs = Vec::new();
    let mut cur: Option<(String, String)> = None;
    let mut prev_blank = true;
    for l in text.replace("\r\n", "\n").split_inclusive('\n') {
        if prev_blank && l.starts_with("From ") {
            if let Some((f, t)) = cur.take() { msgs.push(finish(f, &t)); }
            cur = Some((l.trim_end().to_string(), String::new()));
            prev_blank = false;
            continue;
        }
        prev_blank = l.trim_end_matches('\n').is_empty();
        if let Some((_, t)) = cur.as_mut() {
            let unq = if l.starts_with('>') && l.trim_start_matches('>').starts_with("From ") { &l[1..] } else { l };
            t.push_str(unq);
        }
    }
    if let Some((f, t)) = cur.take() { msgs.push(finish(f, &t)); }
    msgs
}

fn finish(from_line: String, t: &str) -> Msg {
    let (headers, mut body) = parse_headers(t);
    while body.ends_with("\n\n") { body.pop(); }
    let read = headers.iter().any(|(k, v)| k.eq_ignore_ascii_case("Status") && v.contains('R'));
    Msg { from_line, headers, body, deleted: false, read }
}

/// Text to show for a message: decodes transfer encodings and picks the
/// text/plain part of multipart mail; lists attachments.
fn render(m: &Msg) -> String {
    let ct = m.h("Content-Type");
    let cte = m.h("Content-Transfer-Encoding");
    let mut out = String::new();
    render_part(&ct, &cte, &m.body, &mut out, 0);
    out
}

fn param(ct: &str, name: &str) -> Option<String> {
    for p in ct.split(';').skip(1) {
        let (k, v) = p.split_once('=')?;
        if k.trim().eq_ignore_ascii_case(name) { return Some(v.trim().trim_matches('"').to_string()); }
    }
    None
}

fn decode_body(cte: &str, body: &str) -> String {
    match cte.to_ascii_lowercase().as_str() {
        "base64" => String::from_utf8_lossy(&b64_decode(body)).into_owned(),
        "quoted-printable" => String::from_utf8_lossy(&qp_decode(&body.replace("\r\n", "\n"), false)).into_owned(),
        _ => body.to_string(),
    }
}

fn strip_html(h: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in h.chars() {
        match c { '<' => tag = true, '>' => tag = false, _ if !tag => out.push(c), _ => {} }
    }
    out.replace("&nbsp;", " ").replace("&amp;", "&").replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"")
}

fn render_part(ct: &str, cte: &str, body: &str, out: &mut String, depth: u32) {
    let kind = ct.split(';').next().unwrap_or("text/plain").trim().to_ascii_lowercase();
    if kind.starts_with("multipart/") && depth < 5 {
        let Some(b) = param(ct, "boundary") else { out.push_str(body); return };
        let sep = format!("--{}", b);
        let mut shown_text = false;
        for part in body.split(&sep).skip(1) {
            if part.starts_with("--") { break; }
            let (h, pb) = parse_headers(part.trim_start_matches(['\r', '\n']));
            let get = |k: &str| h.iter().find(|(n, _)| n.eq_ignore_ascii_case(k)).map(|(_, v)| v.clone()).unwrap_or_default();
            let pct = get("Content-Type");
            let pk = pct.split(';').next().unwrap_or("text/plain").trim().to_ascii_lowercase();
            let disp = get("Content-Disposition");
            let fname = param(&disp, "filename").or_else(|| param(&pct, "name"));
            if disp.to_ascii_lowercase().starts_with("attachment") || (fname.is_some() && !pk.starts_with("text/")) {
                out.push_str(&format!("\n[attachment: {} ({}, {} bytes encoded)]\n", decode_words(&fname.unwrap_or_default()), pk, pb.len()));
            } else if pk.starts_with("multipart/") {
                render_part(&pct, &get("Content-Transfer-Encoding"), &pb, out, depth + 1);
                shown_text = true;
            } else if pk == "text/plain" && !shown_text {
                out.push_str(&decode_body(&get("Content-Transfer-Encoding"), &pb)); shown_text = true;
            } else if pk == "text/html" && !shown_text && kind != "multipart/alternative" {
                out.push_str(&strip_html(&decode_body(&get("Content-Transfer-Encoding"), &pb))); shown_text = true;
            } else if pk == "text/html" && !shown_text {
                out.push_str(&strip_html(&decode_body(&get("Content-Transfer-Encoding"), &pb))); shown_text = true;
            }
        }
        return;
    }
    let text = decode_body(cte, body);
    if kind == "text/html" { out.push_str(&strip_html(&text)); } else { out.push_str(&text); }
}

fn short_from(m: &Msg) -> String {
    let f = m.h("From");
    let f = if f.is_empty() { m.from_line.split_whitespace().nth(1).unwrap_or("").to_string() } else { f };
    match f.find('<') { Some(p) if p > 0 => f[..p].trim().trim_matches('"').to_string(), _ => f.trim_matches(['<', '>']).to_string() }
}

fn header_line(i: usize, m: &Msg, cur: usize) -> String {
    let flag = if m.deleted { 'D' } else if m.read { ' ' } else { 'N' };
    let mut from: String = short_from(m).chars().take(22).collect();
    while from.chars().count() < 22 { from.push(' '); }
    let date: String = m.h("Date").split_whitespace().skip(1).take(3).collect::<Vec<_>>().join(" ");
    let subj: String = m.h("Subject").chars().take(40).collect();
    format!("{}{} {:>3} {} {:<11} {}", if i == cur { '>' } else { ' ' }, flag, i + 1, from, date, subj)
}

fn reader(path: &str, headers_only: bool) -> i32 {
    let text = match fs::read_to_string(path) { Ok(t) => t, Err(_) => { println!("No mail for {}", me().name); return 1; } };
    let orig_len = text.len();
    let mut msgs = parse_mbox(&text);
    if msgs.is_empty() { println!("No mail for {}", me().name); return 1; }
    let new = msgs.iter().filter(|m| !m.read).count();
    println!("\"{}\": {} message{} {} new", path, msgs.len(), if msgs.len() == 1 { "" } else { "s" }, new);
    let mut cur = msgs.iter().position(|m| !m.read).unwrap_or(0);
    for (i, m) in msgs.iter().enumerate() { println!("{}", header_line(i, m, cur)); }
    if headers_only { return 0; }
    let mut dirty = false;
    loop {
        let Some(line) = prompt("& ") else { break };
        let w: Vec<&str> = line.split_whitespace().collect();
        let cmd = w.first().copied().unwrap_or("");
        let arg = |k: usize| w.get(k).and_then(|x| x.parse::<usize>().ok()).map(|n| n.wrapping_sub(1));
        let target = arg(1).filter(|&n| n < msgs.len()).unwrap_or(cur);
        match cmd {
            "" | "n" | "+" => {
                if cmd.is_empty() && !msgs[cur].read { show(&mut msgs[cur], cur); dirty = true; continue; }
                match (cur + 1..msgs.len()).find(|&k| !msgs[k].deleted) { Some(k) => { cur = k; show(&mut msgs[cur], cur); dirty = true; } None => println!("At EOF") }
            }
            "-" => { if let Some(k) = (0..cur).rev().find(|&k| !msgs[k].deleted) { cur = k; show(&mut msgs[cur], cur); dirty = true; } }
            "p" | "t" | "print" => { cur = target; show(&mut msgs[cur], cur); dirty = true; }
            "h" | "headers" => for (i, m) in msgs.iter().enumerate() { println!("{}", header_line(i, m, cur)); },
            "d" | "delete" => { msgs[target].deleted = true; dirty = true; if let Some(k) = (target + 1..msgs.len()).find(|&k| !msgs[k].deleted) { cur = k; } }
            "u" | "undelete" => { msgs[target].deleted = false; }
            "r" | "reply" | "R" => { cur = target; reply(&msgs[cur], cmd == "R"); }
            "m" | "mail" => { let rest: Vec<String> = w[1..].iter().map(|s| s.to_string()).collect(); compose(&rest); }
            "s" | "save" | "w" => {
                let file = w.last().filter(|_| w.len() >= 2).map(|s| s.to_string()).unwrap_or_else(|| format!("{}/mbox", me().home));
                let m = &msgs[target];
                if cmd == "w" {
                    let _ = fs::append(&file, render(m).as_bytes());
                } else { let _ = fs::append(&file, m.raw().as_bytes()); }
                println!("\"{}\" saved", file);
            }
            "f" | "fetch" => { if fetch(true) > 0 { println!("New mail arrived: quit and run mail again to read it."); } }
            "q" | "quit" => break,
            "x" | "exit" => return 0,
            "?" | "help" => println!("Enter next  <n> show  p [n] print  - previous  d [n] delete  u <n> undelete\nr [n] reply  R [n] reply all  m <addr> new mail  s [n] file save  w [n] file save text\nh headers  f fetch IMAP  q quit (save)  x exit (discard changes)"),
            _ => match cmd.parse::<usize>() {
                Ok(n) if n >= 1 && n <= msgs.len() => { cur = n - 1; show(&mut msgs[cur], cur); dirty = true; }
                _ => println!("Unknown command: {} (? for help)", cmd),
            },
        }
    }
    if dirty || msgs.iter().any(|m| m.deleted) {
        // mail may have arrived while reading: keep anything past what we parsed
        let now = fs::read_to_string(path).unwrap_or_default();
        let tail = if now.len() > orig_len && now.starts_with(&text[..orig_len.min(now.len())]) { now[orig_len..].to_string() } else { String::new() };
        let kept: String = msgs.iter().filter(|m| !m.deleted).map(|m| m.raw()).collect::<String>() + &tail;
        let deleted = msgs.iter().filter(|m| m.deleted).count();
        if fs::write_mode(path, kept.as_bytes(), 0o600).is_err() { eprintln!("mail: cannot update {}", path); return 1; }
        if deleted > 0 { println!("Deleted {} message{}", deleted, if deleted == 1 { "" } else { "s" }); }
        println!("Held {} message{} in {}", msgs.len() - deleted, if msgs.len() - deleted == 1 { "" } else { "s" }, path);
    }
    0
}

fn show(m: &mut Msg, i: usize) {
    println!("\x1b[1mMessage {}:\x1b[0m", i + 1);
    for k in ["From", "To", "Cc", "Date", "Subject"] {
        let v = m.h(k);
        if !v.is_empty() { println!("\x1b[1m{}:\x1b[0m {}", k, v); }
    }
    println!();
    print!("{}", render(m));
    println!();
    m.read = true;
}

fn reply(m: &Msg, all: bool) {
    let to = { let r = m.h("Reply-To"); if r.is_empty() { m.h("From") } else { r } };
    let mut d = Draft { to: vec![to], cc: Vec::new(), bcc: Vec::new(), subject: String::new(), body: String::new(), attach: Vec::new(), in_reply_to: m.h("Message-ID") };
    if all {
        let mine = load_account().map(|a| a.address).unwrap_or_default();
        for f in [m.h("To"), m.h("Cc")] {
            for a in f.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty() && (mine.is_empty() || !s.contains(&mine))) { d.cc.push(a); }
        }
    }
    let s = m.h("Subject");
    d.subject = if s.to_ascii_lowercase().starts_with("re:") { s } else { format!("Re: {}", s) };
    println!("To: {}\nSubject: {}", d.to.join(", "), d.subject);
    d.body = read_body_tty();
    d.body.push_str(&format!("\nOn {}, {} wrote:\n", m.h("Date"), short_from(m)));
    for l in render(m).lines() { d.body.push_str("> "); d.body.push_str(l); d.body.push('\n'); }
    send(&d);
}

// ------------------------------------------------------------------ IMAP

fn fetch(verbose: bool) -> i32 {
    let Some(a) = load_account() else { eprintln!("mail: no account configured; run 'mail setup'"); return -1 };
    let Some(curl) = curl_path() else { eprintln!("mail: fetching needs curl for TLS: sudo tpkg install curl"); return -1 };
    let Some(nr) = Netrc::new(&a, &a.imap) else { return -1 };
    let base = format!("imaps://{}/INBOX", a.imap);
    let (r, out) = capture(&curl, &["curl", "-sS", "--netrc-file", &nr.0, &base, "-X", "UID SEARCH UNSEEN"], None);
    if r != 0 { eprintln!("mail: IMAP login/search failed (curl exit {}); check 'mail test'", r); return -1; }
    let text = String::from_utf8_lossy(&out);
    let uids: Vec<String> = text.lines().filter(|l| l.starts_with("* SEARCH")).flat_map(|l| l.split_whitespace().skip(2).map(String::from).collect::<Vec<_>>()).collect();
    if uids.is_empty() { if verbose { println!("No new mail on {}", a.imap); } return 0; }
    let mut n = 0;
    for uid in &uids {
        let url = format!("{};UID={}", base, uid);
        let (r, raw) = capture(&curl, &["curl", "-sS", "--netrc-file", &nr.0, &url], None);
        if r != 0 || raw.is_empty() { eprintln!("mail: could not download message UID {}", uid); continue; }
        // hand it to the delivery agent, which writes the mbox envelope safely
        let (r, _) = capture("/usr/libexec/mail.local", &["mail.local", &me().name], Some(&raw));
        if r != 0 { eprintln!("mail: local delivery of UID {} failed", uid); continue; }
        n += 1;
    }
    if verbose { println!("Fetched {} new message{} from {}", n, if n == 1 { "" } else { "s" }, a.imap); }
    n
}

fn test() -> i32 {
    let Some(a) = load_account() else { eprintln!("mail: no account configured; run 'mail setup'"); return 1 };
    println!("Account: {} <{}>\nSMTP: {}\nIMAP: {}\nLogin: {}", a.name, a.address, smtp_url(&a.smtp), a.imap, a.user);
    let Some(curl) = curl_path() else { eprintln!("curl: not installed (sudo tpkg install curl)"); return 1 };
    let mut ok = true;
    if let Some(nr) = Netrc::new(&a, &a.imap) {
        let (r, out) = capture(&curl, &["curl", "-sS", "--netrc-file", &nr.0, &format!("imaps://{}/", a.imap), "-X", "NOOP"], None);
        let _ = out;
        println!("IMAP login: {}", if r == 0 { "\x1b[32mok\x1b[0m" } else { ok = false; "\x1b[31mfailed\x1b[0m" });
    }
    if let Some(nr) = Netrc::new(&a, &a.smtp) {
        let (r, _) = capture(&curl, &["curl", "-sS", "--ssl-reqd", "--netrc-file", &nr.0, "--url", &smtp_url(&a.smtp), "-X", "NOOP"], None);
        println!("SMTP login: {}", if r == 0 { "\x1b[32mok\x1b[0m" } else { ok = false; "\x1b[31mfailed\x1b[0m" });
    }
    if ok { 0 } else { 1 }
}

// ------------------------------------------------------------------ main

fn main() -> i32 {
    let args: Vec<String> = tnu::env::args().into_iter().skip(1).collect();
    match args.first().map(|s| s.as_str()) {
        None => reader(&mailbox_path(), false),
        Some("-H") => reader(&mailbox_path(), true),
        Some("-f") => reader(&args.get(1).cloned().unwrap_or_else(|| format!("{}/mbox", me().home)), false),
        Some("-e") => { if parse_mbox(&fs::read_to_string(&mailbox_path()).unwrap_or_default()).is_empty() { 1 } else { 0 } }
        Some("setup") => setup(),
        Some("fetch") => if fetch(true) < 0 { 1 } else { 0 },
        Some("test") => test(),
        Some("-h") | Some("--help") | Some("help") => {
            println!("usage: mail                     read your mailbox\n       mail -H | -f FILE | -e\n       mail [-s subject] [-c cc] [-b bcc] [-a file] address...\n       mail setup | fetch | test");
            0
        }
        _ => compose(&args),
    }
}
