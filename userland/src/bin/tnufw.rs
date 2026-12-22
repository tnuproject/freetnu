//! tnufw — the host firewall: keeps /etc/tnufw.conf and loads it into the
//! kernel's packet filter (/proc/net/filter).
//!
//! The file holds `enabled=yes|no` and rule lines in the kernel's own syntax
//! (tnu::fwrule); comments and the order of the lines are kept. The first
//! rule that matches decides, so a new rule goes in front of wider rules that
//! say the opposite: `deny from 192.0.2.7` works although `allow ssh` was
//! there before.
//!
//! What must never happen is an administrator locked out of a remote machine
//! or a machine that silently boots without its firewall: see `keep_ssh`,
//! `locked_out` and `boot`.
#![no_std]
#![no_main]
use tnu::fwrule::{self, Cidr, Line, Packet, Proto, Rule, RuleSet};
use tnu::prelude::*;
use tnu::{fs, net, sys};

tnu::entry!(main);

const CONF: &str = "/etc/tnufw.conf";
const FILTER: &str = "/proc/net/filter";
const LOCK: &str = "/run/tnufw.pid";
const HEADER: &str = "# Host firewall, managed by tnufw(8); after editing run: tnufw reload\n# The first rule that matches decides, then the default.\n";

fn usage() {
    println!("Usage: tnufw COMMAND

  status                       rules with the number of packets they matched
  enable | disable             now and at every boot
  allow WHAT [from ADDRESS[/BITS]] [on INTERFACE]
  deny  WHAT [from ADDRESS[/BITS]] [on INTERFACE]
  delete [allow|deny] WHAT ... remove a rule
  default drop | accept        what happens to everything else
  reload                       load {} again after editing it

WHAT is a port (443), a range (8000-8100), a name (ssh), each with /tcp or
/udp to select one protocol; or tcp, udp, icmp, any. Without WHAT: any.

Only new incoming traffic is filtered: replies, loopback and what this
machine starts itself always pass.

  --force                      do it even if it cuts off your SSH access", CONF);
}

fn fail(msg: &str) -> i32 { eprintln!("tnufw: {}", msg); 1 }

// ------------------------------------------------------------ configuration

enum What { Other, Enabled(bool), Default(bool), Rule(Rule) }

/// The file line by line, so that comments survive changes.
struct Conf { lines: Vec<(String, What)> }

impl Conf {
    fn new() -> Conf { Conf { lines: HEADER.lines().map(|l| (l.to_string(), What::Other)).collect() } }

    fn parse(text: &str) -> Result<Conf, String> {
        let mut c = Conf { lines: Vec::new() };
        for (i, l) in text.lines().enumerate() {
            let bare = l.split('#').next().unwrap_or("").trim();
            let what = if let Some((k, v)) = bare.split_once('=') {
                match (k.trim(), v.trim()) {
                    ("enabled", "yes") => What::Enabled(true),
                    ("enabled", "no") => What::Enabled(false),
                    _ => return Err(format!("{}: line {}: expected enabled=yes or enabled=no", CONF, i + 1)),
                }
            } else {
                match fwrule::parse_line(l) {
                    Ok(None) => What::Other,
                    Ok(Some(Line::Default(a))) => What::Default(a),
                    Ok(Some(Line::Rule(r))) => What::Rule(r),
                    Err(e) => return Err(format!("{}: line {}: {}", CONF, i + 1, e)),
                }
            };
            let twice = match what { What::Enabled(_) => c.enabled().is_some(), What::Default(_) => c.default().is_some(), _ => false };
            if twice { return Err(format!("{}: line {}: this is set twice", CONF, i + 1)); }
            c.lines.push((l.to_string(), what));
        }
        if c.rules().count() > fwrule::MAX_RULES { return Err(format!("{}: more than {} rules", CONF, fwrule::MAX_RULES)); }
        Ok(c)
    }

    /// The configuration, or an empty one when there is none yet.
    fn load() -> Result<Conf, String> {
        match fs::read(CONF) {
            Ok(b) => Conf::parse(core::str::from_utf8(&b).map_err(|_| format!("{}: not a text file", CONF))?),
            Err(-2) => Ok(Conf::new()),
            Err(e) => Err(format!("{}: {}", CONF, sys::strerror(e))),
        }
    }

    fn enabled(&self) -> Option<bool> { self.lines.iter().find_map(|l| if let What::Enabled(b) = l.1 { Some(b) } else { None }) }
    fn default(&self) -> Option<bool> { self.lines.iter().find_map(|l| if let What::Default(b) = l.1 { Some(b) } else { None }) }
    fn rules(&self) -> impl Iterator<Item = &Rule> { self.lines.iter().filter_map(|l| if let What::Rule(r) = &l.1 { Some(r) } else { None }) }

    /// What the kernel gets. A firewall without a default line drops.
    fn set(&self) -> RuleSet {
        if self.enabled() != Some(true) { return RuleSet { accept: Some(true), rules: Vec::new() }; }
        RuleSet { accept: Some(self.default().unwrap_or(false)), rules: self.rules().cloned().collect() }
    }

    fn set_enabled(&mut self, on: bool) {
        let new = (format!("enabled={}", if on { "yes" } else { "no" }), What::Enabled(on));
        match self.lines.iter().position(|l| matches!(l.1, What::Enabled(_))) {
            Some(i) => self.lines[i] = new,
            None => { let i = self.lines.iter().position(|l| !matches!(l.1, What::Other)).unwrap_or(self.lines.len()); self.lines.insert(i, new); }
        }
    }

    fn set_default(&mut self, accept: bool) {
        let new = (format!("default in {}", if accept { "accept" } else { "drop" }), What::Default(accept));
        match self.lines.iter().position(|l| matches!(l.1, What::Default(_))) {
            Some(i) => self.lines[i] = new,
            None => { let i = self.lines.iter().position(|l| matches!(l.1, What::Rule(_))).unwrap_or(self.lines.len()); self.lines.insert(i, new); }
        }
    }

    /// False: the rule was there already.
    fn add(&mut self, r: Rule) -> bool {
        let line = |r: &Rule| (r.to_string(), What::Rule(r.clone()));
        if let Some(i) = self.lines.iter().position(|l| matches!(&l.1, What::Rule(o) if o.same_match(&r))) {
            if matches!(&self.lines[i].1, What::Rule(o) if o.allow == r.allow) { return false; }
            self.lines.remove(i); // the opposite was asked for before
        }
        // before the first wider (or equally wide) rule it makes an exception from
        let i = self.lines.iter().position(|l| matches!(&l.1, What::Rule(o) if o.allow != r.allow && o.overlaps(&r) && r.specificity() >= o.specificity())).unwrap_or(self.lines.len());
        self.lines.insert(i, line(&r));
        true
    }

    fn text(&self) -> String { let mut s = String::new(); for l in &self.lines { s.push_str(&l.0); s.push('\n'); } s }
}

// ------------------------------------------------------------ kernel

fn render(s: &RuleSet) -> String {
    let mut t = format!("default in {}\n", if s.accept == Some(false) { "drop" } else { "accept" });
    for r in &s.rules { t.push_str(&format!("{}\n", r)); }
    t
}

/// Replace the kernel's rules (one write is one complete set).
fn load(text: &str) -> Result<(), String> {
    let fd = sys::open(FILTER, sys::O_WRONLY, 0);
    if fd < 0 { return Err(format!("{}: {}", FILTER, sys::strerror(fd))); }
    let r = sys::write(fd as i32, text.as_bytes());
    sys::close(fd as i32);
    if r == text.len() as i64 { Ok(()) } else { Err(format!("the kernel refused the rules ({}), the old ones stay active", sys::strerror(if r < 0 { r } else { -5 }))) }
}

/// The active rules. One large read: the counters change between two.
fn active() -> Result<String, String> {
    let fd = sys::open(FILTER, sys::O_RDONLY, 0);
    if fd < 0 { return Err(format!("{}: {}", FILTER, sys::strerror(fd))); }
    let mut b = vec![0u8; 512 * 1024];
    let r = sys::read(fd as i32, &mut b);
    sys::close(fd as i32);
    if r < 0 { return Err(format!("{}: {}", FILTER, sys::strerror(r))); }
    Ok(String::from_utf8_lossy(&b[..r as usize]).into_owned())
}

/// Save and activate, so that file and kernel agree whatever goes wrong: the
/// new file is complete on disk before the kernel is asked, and only
/// replaces the old one once the kernel has taken the rules.
fn commit(c: &Conf) -> Result<(), String> {
    let new = format!("{}.new", CONF);
    let bad = |e: i64| format!("{}: {}", new, sys::strerror(e));
    sys::unlink(&new);
    let fd = sys::open(&new, sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC, 0o600);
    if fd < 0 { return Err(bad(fd)); }
    let text = c.text();
    let ok = tnu::io::write_all(fd as i32, text.as_bytes());
    let synced = sys::fsync(fd as i32);
    sys::close(fd as i32);
    if !ok || synced < 0 { sys::unlink(&new); return Err(bad(if ok { synced } else { -28 })); }
    let before = active()?;
    if let Err(e) = load(&render(&c.set())) { sys::unlink(&new); return Err(e); }
    let r = sys::rename(&new, CONF);
    if r < 0 {
        sys::unlink(&new);
        let back = load(&before);
        return Err(format!("{}: {}{}", CONF, sys::strerror(r), if back.is_err() { "; the new rules are active but not saved" } else { "" }));
    }
    Ok(())
}

/// One tnufw at a time: each reads the file, changes it and writes it back.
struct Lock;
impl Lock {
    fn take() -> Result<Lock, String> {
        const O_EXCL: u32 = 0x80;
        for _ in 0..50 {
            let fd = sys::open(LOCK, sys::O_WRONLY | sys::O_CREAT | O_EXCL, 0o600);
            if fd >= 0 {
                let ok = tnu::io::write_all(fd as i32, format!("{}\n", sys::getpid()).as_bytes());
                sys::close(fd as i32);
                if !ok { sys::unlink(LOCK); return Err(format!("{}: cannot write", LOCK)); }
                return Ok(Lock);
            }
            if fd != -17 { return Err(format!("{}: {}", LOCK, sys::strerror(fd))); }
            // left behind by one that was killed?
            if let Ok(pid) = fs::read_to_string(LOCK).unwrap_or_default().trim().parse::<i32>() { if sys::kill(pid, 0) == -3 { sys::unlink(LOCK); continue; } }
            sys::sleep_ms(100);
        }
        Err(format!("another tnufw is running ({})", LOCK))
    }
}
impl Drop for Lock { fn drop(&mut self) { sys::unlink(LOCK); } }

// ------------------------------------------------------------ SSH

/// A remote login in progress, as the filter would see it connect again.
struct Session { port: u16, peer: core::net::IpAddr, iface: String }

fn std_ip(ip: net::Ip) -> core::net::IpAddr { match ip { net::Ip::V4(a) => core::net::IpAddr::V4(a.into()), net::Ip::V6(a) => core::net::IpAddr::V6(a.into()) } }

fn ssh_ports() -> Vec<u16> {
    let mut v: Vec<u16> = Vec::new();
    for l in fs::read_to_string("/etc/ssh/sshd_config").unwrap_or_default().lines() {
        let mut w = l.split(|c: char| c.is_whitespace() || c == '=').filter(|s| !s.is_empty());
        if w.next().map_or(false, |k| k.eq_ignore_ascii_case("port")) { if let Some(p) = w.next().and_then(|p| p.parse().ok()) { v.push(p); } }
    }
    if v.is_empty() { v.push(22); }
    // the session this command runs in may use another port (-p)
    if let Some(p) = tnu::env::var("SSH_CONNECTION").and_then(|c| c.split_whitespace().nth(3).and_then(|p| p.parse().ok())) { if !v.contains(&p) { v.push(p); } }
    v
}

/// "0100007F:0016" from /proc/net/tcp and tcp6: 32-bit words, each in the
/// machine's byte order.
fn proc_addr(s: &str) -> Option<(core::net::IpAddr, u16)> {
    let (a, p) = s.split_once(':')?;
    let port = u16::from_str_radix(p, 16).ok()?;
    let mut b = Vec::new();
    for i in 0..a.len() / 8 { b.extend_from_slice(&u32::from_str_radix(a.get(i * 8..i * 8 + 8)?, 16).ok()?.to_le_bytes()); }
    let ip: core::net::IpAddr = match b.len() { 4 => <[u8; 4]>::try_from(&b[..]).ok()?.into(), 16 => <[u8; 16]>::try_from(&b[..]).ok()?.into(), _ => return None };
    Some((ip, port))
}

/// Connections to this host in a state of /proc/net/tcp ("01" established,
/// "0A" listening): local and remote end.
fn connections(state: &str) -> Vec<((core::net::IpAddr, u16), (core::net::IpAddr, u16))> {
    let mut v = Vec::new();
    for f in ["/proc/net/tcp", "/proc/net/tcp6"] {
        for l in fs::read_to_string(f).unwrap_or_default().lines().skip(1) {
            let w: Vec<&str> = l.split_whitespace().collect();
            if w.len() < 4 || w[3] != state { continue; }
            if let (Some(a), Some(b)) = (proc_addr(w[1]), proc_addr(w[2])) { v.push((a, b)); }
        }
    }
    v
}

/// The interface with this address of ours.
fn iface_of(ip: core::net::IpAddr) -> String {
    match ip {
        core::net::IpAddr::V4(a) => net::interfaces().into_iter().find(|n| net::ifinfo(n).map_or(false, |i| i.addr == Some(a.octets()))),
        core::net::IpAddr::V6(a) => {
            let hex: String = a.octets().iter().map(|b| format!("{:02x}", b)).collect();
            fs::read_to_string("/proc/net/if_inet6").unwrap_or_default().lines().filter(|l| l.starts_with(&hex)).find_map(|l| l.split_whitespace().last().map(|s| s.to_string()))
        }
    }.unwrap_or_default()
}

fn ssh_sessions() -> Vec<Session> {
    let ports = ssh_ports();
    let mut v: Vec<Session> = Vec::new();
    for ((lip, lport), (peer, _)) in connections("01") {
        if !ports.contains(&lport) || peer.is_loopback() || v.iter().any(|s| s.port == lport && s.peer == peer) { continue; }
        v.push(Session { port: lport, peer, iface: iface_of(lip) });
    }
    v
}

fn reachable(set: &RuleSet, s: &Session) -> bool { set.judge(&Packet { proto: 6, port: Some(s.port), src: s.peer, iface: &s.iface }).1 }

/// Sessions that could connect again under `old` but not under `new`.
fn locked_out(old: &RuleSet, new: &RuleSet) -> Vec<Session> { ssh_sessions().into_iter().filter(|s| reachable(old, s) && !reachable(new, s)).collect() }

/// Enabling: the way in that is being used right now stays open.
fn keep_ssh(c: &mut Conf) {
    for s in ssh_sessions() {
        if reachable(&c.set(), &s) { continue; }
        let mut r = Rule { allow: true, proto: Proto::Tcp, ports: Some((s.port, s.port)), from: None, on: None };
        c.add(r.clone());
        if !reachable(&c.set(), &s) {
            // a rule for this address or network says no: except the address
            r.from = Some(Cidr { net: s.peer, len: if s.peer.is_ipv4() { 32 } else { 128 } });
            c.add(r.clone());
        }
        println!("An SSH session from {} is active: added '{}'\nso that you can log in again (--force leaves it out).", s.peer, r);
    }
    let set = c.set();
    let open = |p: u16| set.accept == Some(true) && !set.rules.iter().any(|r| !r.allow) || set.rules.iter().any(|r| r.allow && matches!(r.proto, Proto::Tcp | Proto::Any) && r.ports.map_or(true, |(a, b)| a <= p && p <= b));
    let listening = connections("0A");
    for p in ssh_ports() { if listening.iter().any(|(l, _)| l.1 == p) && !open(p) { println!("Note: sshd is running, but port {} is closed now (tnufw allow {}/tcp opens it).", p, p); } }
}

// ------------------------------------------------------------ commands

/// WHAT [from ...] [on ...] -> rules (a service name may be two: tcp and
/// udp). The bool: no protocol was given.
fn spec(allow: bool, words: &[String]) -> Result<(Vec<Rule>, bool), String> {
    let mut w: Vec<&str> = words.iter().map(|s| s.as_str()).collect();
    if w.first() == Some(&"in") { w.remove(0); } // a line copied from the file
    let i = w.iter().position(|s| matches!(*s, "from" | "on")).unwrap_or(w.len());
    let mut tail: Vec<&str> = w.split_off(i);
    if let Some(i) = tail.iter().position(|s| *s == "from") { if tail.get(i + 1) == Some(&"any") { tail.drain(i..i + 2); } }
    let mut open = false;
    let heads: Vec<(String, String)> = match w[..] {
        [] if tail.is_empty() => return Err("what? Give a port, a name or an address (see tnufw help)".into()),
        [] => vec![("any".into(), String::new())],
        [p @ ("tcp" | "udp" | "icmp" | "any")] => vec![(p.into(), String::new())],
        [p @ ("tcp" | "udp" | "any"), ports] => vec![(p.into(), ports.into())],
        [what] => {
            let (name, proto) = match what.split_once('/') {
                Some((n, p @ ("tcp" | "udp"))) => (n, Some(p)),
                Some(_) => return Err(format!("{}: only /tcp and /udp have ports", what)),
                None => (what, None),
            };
            open = proto.is_none();
            if name.bytes().next().map_or(false, |b| b.is_ascii_digit()) { vec![(proto.unwrap_or("any").into(), name.into())] }
            else {
                let v: Vec<(String, String)> = service(name).into_iter().filter(|(p, _)| proto.map_or(true, |x| x == p)).collect();
                if v.is_empty() { return Err(format!("{}: no such service in /etc/services", what)); }
                v
            }
        }
        _ => return Err(format!("{}: unexpected words", w.join(" "))),
    };
    let mut out = Vec::new();
    for (p, ports) in &heads {
        let mut line: Vec<&str> = vec![p];
        if !ports.is_empty() { line.push(ports); }
        line.extend_from_slice(&tail);
        out.push(Rule::parse(allow, &line).map_err(|e| format!("{}: {}", line.join(" "), e))?);
    }
    Ok((out, open))
}

/// Protocols and ports of a name in /etc/services.
fn service(name: &str) -> Vec<(String, String)> {
    let mut v = Vec::new();
    for l in fs::read_to_string("/etc/services").unwrap_or_default().lines() {
        let w: Vec<&str> = l.split('#').next().unwrap_or("").split_whitespace().collect();
        if w.len() < 2 || w[0] != name && !w[2..].contains(&name) { continue; }
        if let Some((port, p @ ("tcp" | "udp"))) = w[1].split_once('/') { v.push((p.to_string(), port.to_string())); }
    }
    v
}

fn status() -> Result<i32, String> {
    let text = active()?;
    let set = RuleSet::parse(&text).map_err(|(l, e)| format!("{}: line {}: {}", FILTER, l, e))?;
    let count = |l: &str| l.split_once("packets=").map_or("0", |p| p.1).to_string();
    let conf = Conf::load();
    let on = !set.rules.is_empty() || set.accept == Some(false);
    println!("Firewall: {}", if on { "active" } else { "inactive (everything is accepted)" });
    if on {
        let mut l = text.lines();
        let first = l.next().unwrap_or("");
        println!("\n  {:>10}  RULE", "PACKETS");
        for (r, l) in set.rules.iter().zip(l) { println!("  {:>10}  {}", count(l), r); }
        println!("  {:>10}  default in {}", count(first), if set.accept == Some(false) { "drop" } else { "accept" });
        println!("\n  {:>10}  replies and packets of existing connections", count(text.lines().last().unwrap_or("")));
    } else if let Ok(c) = &conf {
        let n = c.rules().count();
        if n > 0 { println!("{} rule{} in {}, used after 'tnufw enable':", n, if n == 1 { "" } else { "s" }, CONF); for r in c.rules() { println!("  {}", r); } }
    }
    match conf {
        Err(e) => { println!(); Err(e) }
        Ok(c) => { if render(&c.set()) != render(&set) { println!("\nThe active rules differ from {} (tnufw reload loads the file).", CONF); } Ok(0) }
    }
}

/// At boot, before any network service. A broken file must not leave the
/// machine open, nor unreachable: SSH only until somebody repairs it.
fn boot() -> i32 {
    let e = match Conf::load() {
        Ok(c) => {
            if c.enabled() != Some(true) { println!("firewall disabled"); return 0; }
            match load(&render(&c.set())) { Ok(()) => { println!("firewall active, {} rules", c.set().rules.len()); return 0; } Err(e) => e }
        }
        Err(e) => {
            // broken, but clearly switched off
            let off = fs::read(CONF).map_or(false, |b| String::from_utf8_lossy(&b).lines().any(|l| l.split('#').next().unwrap_or("").split_whitespace().collect::<String>() == "enabled=no"));
            if off { return fail(&e); }
            e
        }
    };
    let rules = ssh_ports().into_iter().map(|p| Rule { allow: true, proto: Proto::Tcp, ports: Some((p, p)), from: None, on: None }).collect();
    fail(&e);
    match load(&render(&RuleSet { accept: Some(false), rules })) {
        Ok(()) => fail("only SSH is reachable until this is repaired (then: tnufw reload)"),
        Err(e) => fail(&format!("NO FIREWALL: {}", e)),
    }
}

fn change(cmd: &str, args: &[String], force: bool) -> Result<i32, String> {
    let _lock = Lock::take()?;
    let mut c = Conf::load()?;
    let old = c.set();
    let mut done: Vec<String> = Vec::new();
    match cmd {
        "enable" => {
            c.set_enabled(true);
            if c.default().is_none() { c.set_default(false); }
            if !force { keep_ssh(&mut c); }
            done.push(format!("Firewall enabled, now and at every boot. Everything else is {}.", if c.default() == Some(true) { "accepted" } else { "dropped" }));
        }
        "disable" => { c.set_enabled(false); done.push("Firewall disabled, now and at every boot. The rules are kept.".into()); }
        "default" => {
            let accept = match args { [a] if a == "accept" => true, [a] if a == "drop" => false, _ => return Err("default: say drop or accept".into()) };
            c.set_default(accept);
            done.push(format!("Default for incoming traffic: {}.", args[0]));
        }
        "allow" | "deny" => {
            for r in spec(cmd == "allow", args)?.0 { let t = r.to_string(); done.push(if c.add(r) { format!("Added: {}", t) } else { format!("Already there: {}", t) }); }
            if c.rules().count() > fwrule::MAX_RULES { return Err(format!("there can be {} rules at most", fwrule::MAX_RULES)); }
        }
        _ => {
            let (verdict, words) = match args.first().map(|s| s.as_str()) { Some("allow") => (Some(true), &args[1..]), Some("deny") => (Some(false), &args[1..]), _ => (None, args) };
            let (want, open) = spec(true, words)?;
            // "delete 22" also finds the rule for 22/tcp
            let hit = |o: &Rule| verdict.map_or(true, |v| v == o.allow) && want.iter().any(|w| { let mut w = w.clone(); if open { w.proto = o.proto; } w.same_match(o) });
            c.lines.retain(|l| match &l.1 { What::Rule(r) if hit(r) => { done.push(format!("Deleted: {}", r)); false } _ => true });
            if done.is_empty() { return Err("no such rule (tnufw status lists them)".into()); }
        }
    }
    if c.enabled().is_none() { c.set_enabled(false); }
    if cmd != "enable" && !force {
        let out = locked_out(&old, &c.set());
        if let Some(s) = out.first() { return Err(format!("not done: the SSH session from {} could not connect again\n(--force does it anyway)", s.peer)); }
    }
    commit(&c)?;
    for l in done { println!("{}", l); }
    if c.enabled() != Some(true) && cmd != "disable" { println!("The firewall is disabled: this counts after 'tnufw enable'."); }
    Ok(0)
}

fn reload() -> Result<i32, String> {
    let _lock = Lock::take()?;
    let old = RuleSet::parse(&active()?).unwrap_or_default();
    let c = Conf::load()?;
    load(&render(&c.set()))?;
    for s in locked_out(&old, &c.set()) { eprintln!("tnufw: warning: the SSH session from {} cannot connect again with these rules", s.peer); }
    println!("{}", if c.enabled() == Some(true) { format!("Firewall active, {} rules loaded.", c.rules().count()) } else { "Firewall disabled in the configuration: everything is accepted.".into() });
    Ok(0)
}

fn main() -> i32 {
    let mut args: Vec<String> = tnu::env::args().into_iter().skip(1).collect();
    let n = args.len();
    args.retain(|a| a != "--force" && a != "-f");
    let force = args.len() != n;
    let cmd = if args.is_empty() { String::new() } else { args.remove(0) };
    match cmd.as_str() {
        "" | "help" | "-h" | "--help" => { usage(); return if cmd.is_empty() { 2 } else { 0 }; }
        "status" | "enable" | "disable" | "reload" | "boot" if !args.is_empty() => { eprintln!("tnufw: {} takes no arguments", cmd); return 2; }
        "status" | "enable" | "disable" | "reload" | "boot" | "allow" | "deny" | "delete" | "default" => {}
        _ => { eprintln!("tnufw: unknown command '{}' (tnufw help)", cmd); return 2; }
    }
    if sys::geteuid() != 0 { return fail("only root can do this (sudo tnufw ...)"); }
    let r = match cmd.as_str() { "status" => status(), "boot" => return boot(), "reload" => reload(), c => change(c, &args, force) };
    r.unwrap_or_else(|e| fail(&e))
}
