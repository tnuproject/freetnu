//! unit-run NAME: does what a service unit of systemd says (tnu::units), for
//! bootd. The files a package brings stay as they are.
//!
//! Where nothing is left to do once the service runs, this becomes the service
//! itself; otherwise (daemons that go to the background, ExecStop=) it stays,
//! hands on the signals of bootd and ends when the service does.
//!
//! systemd-tmpfiles is this program too: files and directories that have to be
//! there, as tmpfiles.d says.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::units::{self, Unit};
use tnu::{env, fs, process, sys, users};

tnu::entry!(main);

type Res<T> = Result<T, String>;

fn main() -> i32 {
    let a = env::args();
    if fs::basename(&a[0]) == "systemd-tmpfiles" { return tmpfiles::main(&a[1..]); }
    let [_, name] = a.as_slice() else { eprintln!("usage: unit-run NAME (bootd calls it)"); return 2 };
    if sys::geteuid() != 0 { eprintln!("unit-run: only root starts services (bootctl start {})", name); return 1; }
    let Some(u) = units::read("", name, "service") else { eprintln!("unit-run: there is no {}.service", name); return 5 };
    match run(&u) { Ok(c) => c, Err(e) => { eprintln!("{}: {}", name, e); 1 } }
}

/// Who the service runs as, and with what.
struct Ctx { uid: u32, gid: u32, groups: Vec<u32>, env: Vec<String>, caps: u64, bound: u64, nnp: bool, limits: Vec<(u32, u64)>, dir: Option<String> }

const S: &str = "Service";

fn run(u: &Unit) -> Res<i32> {
    for (k, there) in [("ConditionPathExists", fs::exists as fn(&str) -> bool), ("ConditionPathIsDirectory", fs::is_dir), ("ConditionFileNotEmpty", |p| sys::stat(p).is_ok_and(|s| s.size > 0)), ("ConditionDirectoryNotEmpty", |p| fs::read_dir(p).is_ok_and(|d| !d.is_empty())), ("AssertPathExists", fs::exists)] {
        for v in u.all("Unit", k) {
            let v = v.trim_start_matches('|');
            let (no, p) = v.strip_prefix('!').map_or((false, v), |p| (true, p));
            if there(p) == no { println!("not started: {}={}", k, v); return Ok(if k.starts_with('A') { 1 } else { 0 }); }
        }
    }
    for n in u.before() { if let Some(b) = units::read("", &n, "service") { let r = run(&b)?; if r != 0 { eprintln!("{}: exit code {}", n, r); } } }
    let mut c = who(u)?;
    dirs(u, &mut c)?;
    set_env(u, &mut c)?;
    if let Some(m) = u.one(S, "UMask").and_then(|m| u32::from_str_radix(&m, 8).ok()) { sys::umask(m); }
    if let Some(n) = u.one(S, "OOMScoreAdjust") { let _ = fs::write("/proc/self/oom_score_adj", n.as_bytes()); }
    if let Some(n) = u.one(S, "Nice").and_then(|n| n.parse::<i32>().ok()) { unsafe { sys::syscall3(141, 0, 0, n as i64 as u64); } } // setpriority
    let fds = sockets(u)?;
    for k in ["ExecCondition", "ExecStartPre"] {
        for l in u.all(S, k) {
            let r = do_one(&c, &l, &[], None)?;
            if r != 0 { if k == "ExecCondition" && r < 255 { println!("not started: ExecCondition says {}", r); return Ok(0); } eprintln!("{}: exit code {}", l, r); return Ok(r); }
        }
    }
    let start = u.all(S, "ExecStart");
    let kind = u.kind();
    if kind == "oneshot" {
        for l in &start { let r = do_one(&c, l, &[], None)?; if r != 0 { eprintln!("{}: exit code {}", l, r); return Ok(r); } }
        for l in u.all(S, "ExecStartPost") { do_one(&c, &l, &[], None)?; }
        return Ok(0);
    }
    let Some(line) = start.last() else { return Err(String::from("it has no ExecStart=")) };
    if !u.attended() { return Err(become_it(&c, line, &[], &fds)); }
    attend(u, &c, line, &fds, kind == "forking")
}

/// The service in a process of its own, with this one beside it.
fn attend(u: &Unit, c: &Ctx, line: &str, fds: &[(i32, String)], forking: bool) -> Res<i32> {
    // whoever is left behind by its parent comes to us
    unsafe { sys::syscall3(157, 36, 1, 0); }
    let sig = sys::signal_fd(1 << 14 | 1 << 1 | 1 | 1 << 16) as i32; // TERM, INT, HUP, CHLD
    let first = fork(c, line, &[], Some(fds), true)?;
    let mut main = first;
    if forking {
        let r = process::wait(first);
        if r != 0 { return Ok(r); }
        let file = u.one(S, "PIDFile").map(|p| if p.starts_with('/') { p } else { format!("/run/{}", p) });
        main = 0;
        // (a daemon may write the file a moment after its parent has gone)
        for _ in 0..50 {
            if let Some(p) = file.as_ref().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| t.trim().parse::<i32>().ok()).filter(|p| sys::kill(*p, 0) == 0) { main = p; break; }
            if file.is_none() { main = children().first().copied().unwrap_or(0); break; }
            sys::sleep_ms(100);
        }
        if main == 0 { main = children().first().copied().ok_or("it went to the background and nothing of it is left")?; }
    }
    let with = |m: i32| vec![format!("MAINPID={}", m)];
    for l in u.all(S, "ExecStartPost") { let r = do_one(c, &l, &with(main), None)?; if r != 0 { eprintln!("{}: exit code {}", l, r); } }
    let kill = u.one(S, "KillSignal").as_deref().map_or(15, signal);
    let mut code = 0;
    let mut ending = false;
    let mut buf = [0u8; 128];
    loop {
        // (a daemon that is not our child has to be asked after)
        sys::readable(sig, 2000);
        while sys::read(sig, &mut buf) == 128 {
            match u32::from_ne_bytes([buf[0], buf[1], buf[2], buf[3]]) {
                1 => for l in u.all(S, "ExecReload") { do_one(c, &l, &with(main), None)?; },
                15 | 2 if !ending => {
                    ending = true;
                    for l in u.all(S, "ExecStop") { do_one(c, &l, &with(main), None)?; }
                    if u.one(S, "KillMode").as_deref() != Some("none") { sys::kill(main, kill); }
                }
                _ => {}
            }
        }
        let mut st = 0;
        loop { let p = sys::wait4(-1, &mut st, process::WNOHANG); if p <= 0 { break; } if p == main as i64 { code = process::exit_code(st); } }
        if sys::kill(main, 0) < 0 { break; }
    }
    if u.one(S, "KillMode").as_deref() != Some("process") { for p in children() { sys::kill(p, 15); } }
    for l in u.all(S, "ExecStopPost") { do_one(c, &l, &with(main), None)?; }
    // ended by the signal it was sent: that is how it should be
    Ok(if ending && (code == 128 + kill || code == 143) { 0 } else { code })
}

/// Processes whose parent this is.
fn children() -> Vec<i32> {
    let me = sys::getpid();
    fs::read_dir("/proc").unwrap_or_default().iter().filter_map(|e| e.name.parse::<i32>().ok())
        .filter(|p| fs::read_to_string(&format!("/proc/{}/stat", p)).ok().and_then(|s| s.rsplit_once(") ").map(|(_, r)| { let f: Vec<&str> = r.split(' ').collect(); f.first() != Some(&"Z") && f.get(1).and_then(|p| p.parse::<i32>().ok()) == Some(me) })).unwrap_or(false)).collect()
}

fn signal(s: &str) -> i32 { match s.trim_start_matches("SIG") { "HUP" => 1, "INT" => 2, "QUIT" => 3, "KILL" => 9, "USR1" => 10, "USR2" => 12, "WINCH" => 28, "RTMIN+3" => 37, x => x.parse().unwrap_or(15) } }

fn who(u: &Unit) -> Res<Ctx> {
    let mut c = Ctx { uid: 0, gid: 0, groups: Vec::new(), env: Vec::new(), caps: 0, bound: u64::MAX, nnp: u.yes(S, "NoNewPrivileges"), limits: Vec::new(), dir: u.one(S, "WorkingDirectory") };
    let mut home = String::from("/root");
    let mut name = String::from("root");
    let user = u.one(S, "User");
    if let Some(n) = &user {
        match users::by_name(n).or_else(|| n.parse().ok().and_then(users::by_uid)) {
            Some(x) => { c.uid = x.uid; c.gid = x.gid; home = x.home; name = x.name;
                for g in users::groups_of(&name) { if let Some(g) = users::gid_by_name(&g) { c.groups.push(g); } } }
            None if u.yes(S, "DynamicUser") => { c.uid = dynamic(n); c.gid = c.uid; name = n.clone(); home = String::from("/"); }
            None => return Err(format!("there is no user {} (systemd-sysusers makes those of packages)", n)),
        }
    } else if u.yes(S, "DynamicUser") { c.uid = dynamic(&u.name); c.gid = c.uid; name = u.name.clone(); home = String::from("/"); }
    let gid = |g: &str| users::gid_by_name(g).or_else(|| g.parse().ok()).ok_or_else(|| format!("there is no group {}", g));
    if let Some(g) = u.one(S, "Group") { if let Ok(g) = gid(&g) { c.gid = g; } else if !u.yes(S, "DynamicUser") { return Err(format!("there is no group {}", g)); } }
    for g in u.words(S, "SupplementaryGroups") { if let Ok(g) = gid(&g) { c.groups.push(g); } }
    if !c.groups.contains(&c.gid) { c.groups.insert(0, c.gid); }
    c.env = vec![String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin:/apps/.bin"), String::from("LANG=C.UTF-8")];
    if user.is_some() || c.uid != 0 { c.env.push(format!("HOME={}", home)); c.env.push(format!("LOGNAME={}", name)); c.env.push(format!("USER={}", name)); c.env.push(String::from("SHELL=/bin/sh")); }
    if c.dir.as_deref() == Some("~") { c.dir = Some(home); }
    // rights of root the user keeps (a web server on port 80), and those nobody gets
    for w in u.words(S, "AmbientCapabilities") { if let Some(n) = cap(w.trim_start_matches('~')) { c.caps |= 1 << n; } }
    if u.has(S, "CapabilityBoundingSet") {
        c.bound = 0;
        for l in u.all(S, "CapabilityBoundingSet") {
            let (not, l) = l.strip_prefix('~').map_or((false, l.as_str()), |r| (true, r));
            let set = units::split(l).iter().filter_map(|w| cap(w)).fold(0u64, |s, n| s | 1 << n);
            if not { c.bound = if c.bound == 0 { u64::MAX & !set } else { c.bound & !set }; } else { c.bound |= set; }
        }
    }
    for (k, n) in [("LimitCPU", 0), ("LimitFSIZE", 1), ("LimitDATA", 2), ("LimitSTACK", 3), ("LimitCORE", 4), ("LimitNPROC", 6), ("LimitNOFILE", 7), ("LimitMEMLOCK", 8), ("LimitAS", 9), ("LimitRTPRIO", 14)] {
        if let Some(v) = u.one(S, k) { let v = v.rsplit(':').next().unwrap_or("").to_string(); if let Some(v) = if v == "infinity" { Some(u64::MAX) } else { size(&v) } { c.limits.push((n, v)); } }
    }
    Ok(c)
}

fn size(v: &str) -> Option<u64> {
    let k = match v.as_bytes().last()? { b'K' => 10, b'M' => 20, b'G' => 30, _ => 0 };
    (if k == 0 { v } else { &v[..v.len() - 1] }).parse::<u64>().ok()?.checked_shl(k)
}

/// A number for a user that exists only while its service runs: always the same
/// one for a name (systemd's range and way).
fn dynamic(name: &str) -> u32 { let h = name.bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3)); 61184 + (h % (65519 - 61184)) as u32 }

const CAPS: [&str; 41] = ["chown", "dac_override", "dac_read_search", "fowner", "fsetid", "kill", "setgid", "setuid", "setpcap", "linux_immutable", "net_bind_service", "net_broadcast", "net_admin", "net_raw", "ipc_lock", "ipc_owner",
    "sys_module", "sys_rawio", "sys_chroot", "sys_ptrace", "sys_pacct", "sys_admin", "sys_boot", "sys_nice", "sys_resource", "sys_time", "sys_tty_config", "mknod", "lease", "audit_write", "audit_control", "setfcap",
    "mac_override", "mac_admin", "syslog", "wake_alarm", "block_suspend", "audit_read", "perfmon", "bpf", "checkpoint_restore"];
fn cap(n: &str) -> Option<u32> { let n = n.to_ascii_lowercase(); CAPS.iter().position(|c| Some(*c) == n.strip_prefix("cap_")).map(|i| i as u32) }

/// RuntimeDirectory= and its kin: made, and given to the user.
fn dirs(u: &Unit, c: &mut Ctx) -> Res<()> {
    for (k, base, var) in [("RuntimeDirectory", "/run", "RUNTIME_DIRECTORY"), ("StateDirectory", "/var/lib", "STATE_DIRECTORY"), ("CacheDirectory", "/var/cache", "CACHE_DIRECTORY"), ("LogsDirectory", "/var/log", "LOGS_DIRECTORY"), ("ConfigurationDirectory", "/etc", "CONFIGURATION_DIRECTORY")] {
        let v: Vec<String> = u.words(S, k).iter().filter_map(|w| w.split(':').next().map(String::from)).filter(|w| !w.starts_with('/') && !w.split('/').any(|p| p == "..")).collect();
        if v.is_empty() { continue; }
        let mode = u.one(S, &format!("{}Mode", k)).and_then(|m| u32::from_str_radix(&m, 8).ok()).unwrap_or(0o755);
        let mut all = Vec::new();
        for d in v {
            let p = format!("{}/{}", base, d);
            // what is inside follows when the directory itself was somebody else's
            let had = sys::lstat(&p).ok();
            if had.as_ref().is_some_and(|s| !s.is_dir()) { return Err(format!("{} is not a directory", p)); }
            fs::mkdir_p(&p, mode).map_err(|e| format!("{}: {}", p, sys::strerror(e)))?;
            sys::chmod(&p, mode);
            if k != "ConfigurationDirectory" && !had.is_some_and(|s| s.uid == c.uid && s.gid == c.gid) { give(&p, c.uid, c.gid); }
            all.push(p);
        }
        c.env.push(format!("{}={}", var, all.join(":")));
    }
    Ok(())
}
fn give(p: &str, uid: u32, gid: u32) {
    sys::lchown(p, uid, gid);
    if sys::lstat(p).is_ok_and(|s| s.is_dir()) { for e in fs::read_dir(p).unwrap_or_default() { give(&fs::join(p, &e.name), uid, gid); } }
}

fn set_env(u: &Unit, c: &mut Ctx) -> Res<()> {
    let put = |c: &mut Ctx, kv: &str| { if let Some((k, _)) = kv.split_once('=') { let k = format!("{}=", k); c.env.retain(|e| !e.starts_with(&k)); c.env.push(kv.to_string()); } };
    for w in u.words(S, "Environment") { put(c, &w); }
    for f in u.all(S, "EnvironmentFile") {
        let (may, p) = f.strip_prefix('-').map_or((false, f.as_str()), |p| (true, p));
        let Ok(t) = fs::read_to_string(p) else { if may { continue; } return Err(format!("{} (EnvironmentFile=) cannot be read", p)) };
        for l in t.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.starts_with(';')) {
            let Some((k, v)) = l.split_once('=') else { continue };
            let v = v.trim();
            let v = if v.len() > 1 && (v.starts_with('"') && v.ends_with('"') || v.starts_with('\'') && v.ends_with('\'')) { &v[1..v.len() - 1] } else { v };
            put(c, &format!("{}={}", k.trim().trim_start_matches("export "), v));
        }
    }
    Ok(())
}

/// The sockets a service wants to be handed (docker), opened here.
fn sockets(u: &Unit) -> Res<Vec<(i32, String)>> {
    let mut names = u.words(S, "Sockets");
    let own = format!("{}.socket", u.name);
    if ["Requires", "Wants", "BindsTo"].iter().any(|k| u.words("Unit", k).contains(&own)) { names.push(own); }
    names.sort(); names.dedup();
    let mut out = Vec::new();
    for n in names {
        let n = n.trim_end_matches(".socket");
        let Some(s) = units::read("", n, "socket") else { continue };
        let k = "Socket";
        let owner = |k2: &str, f: &dyn Fn(&str) -> Option<u32>| s.one(k, k2).and_then(|v| f(&v).or_else(|| v.parse().ok())).unwrap_or(0);
        let (uid, gid) = (owner("SocketUser", &|n| users::by_name(n).map(|u| u.uid)), owner("SocketGroup", &users::gid_by_name));
        let mode = s.one(k, "SocketMode").and_then(|m| u32::from_str_radix(&m, 8).ok()).unwrap_or(0o666);
        let label = s.one(k, "FileDescriptorName").unwrap_or_else(|| format!("{}.socket", n));
        for (key, kind) in [("ListenStream", 1u64), ("ListenDatagram", 2), ("ListenSequentialPacket", 5)] {
            for a in s.all(k, key) {
                let fd = listen(&a, kind, mode, uid, gid).map_err(|e| format!("{}: {}", a, sys::strerror(e)))?;
                out.push((fd, label.clone()));
            }
        }
    }
    Ok(out)
}
fn listen(a: &str, kind: u64, mode: u32, uid: u32, gid: u32) -> Result<i32, i64> {
    let (family, addr) = if a.starts_with('/') || a.starts_with('@') {
        if a.starts_with('/') { let _ = fs::mkdir_p(&fs::dirname(a), 0o755); if sys::lstat(a).is_ok_and(|s| s.mode & sys::S_IFMT == 0o140000) { sys::unlink(a); } }
        let mut b = 1u16.to_ne_bytes().to_vec();
        if let Some(n) = a.strip_prefix('@') { b.push(0); b.extend_from_slice(n.as_bytes()); } else { b.extend_from_slice(a.as_bytes()); b.push(0); }
        if b.len() > 110 { return Err(-36); }
        (1u64, b)
    } else {
        // a port alone: on every address, IPv6 and IPv4
        let (host, port) = a.rsplit_once(':').unwrap_or(("", a));
        let port: u16 = port.parse().map_err(|_| -22i64)?;
        let v4: Vec<u8> = host.split('.').filter_map(|p| p.parse().ok()).collect();
        if v4.len() == 4 { let mut b = 2u16.to_ne_bytes().to_vec(); b.extend_from_slice(&port.to_be_bytes()); b.extend_from_slice(&v4); b.resize(16, 0); (2, b) }
        else { let mut b = 10u16.to_ne_bytes().to_vec(); b.extend_from_slice(&port.to_be_bytes()); b.resize(28, 0); if host == "[::1]" { b[23] = 1; } (10, b) }
    };
    let ok = |r: i64| if r < 0 { Err(r) } else { Ok(r) };
    unsafe {
        let fd = ok(sys::syscall3(41, family, kind, 0))?;
        let on = 1u32;
        if family != 1 { sys::syscall6(54, fd as u64, 1, 2, &on as *const u32 as u64, 4, 0); }
        let old = sys::umask(0o777 & !mode);
        let r = sys::syscall3(49, fd as u64, addr.as_ptr() as u64, addr.len() as u64);
        sys::umask(old);
        ok(r)?;
        if a.starts_with('/') { sys::chown(a, uid, gid); }
        if kind != 2 { ok(sys::syscall3(50, fd as u64, 4096, 0))?; }
        Ok(fd as i32)
    }
}

/// A line of Exec...=: what is before the program, the words, the program.
struct Line { quiet: bool, root: bool, path: String, argv: Vec<String> }
fn read_line(l: &str, env: &[String]) -> Res<Line> {
    let mut words = units::split(l);
    if words.is_empty() { return Err(String::from("an empty command")); }
    let mut o = Line { quiet: false, root: false, path: String::new(), argv: Vec::new() };
    let (mut second, mut plain) = (false, false);
    let mut p = words.remove(0);
    while let Some(c) = p.chars().next().filter(|c| "-+!@:|".contains(*c)) { match c { '-' => o.quiet = true, '+' | '!' => o.root = true, '@' => second = true, ':' => plain = true, _ => {} } p.remove(0); }
    o.path = if p.starts_with('/') { p.clone() } else { process::find_in_path(&p).ok_or_else(|| format!("{}: there is no such program", p))? };
    o.argv.push(if second && !words.is_empty() { words.remove(0) } else { p });
    let get = |n: &str| env.iter().rev().find_map(|e| e.strip_prefix(n)?.strip_prefix('=').map(String::from)).unwrap_or_default();
    for w in words {
        if plain { o.argv.push(w); continue; }
        // $NAME alone becomes as many words as it holds, ${NAME} a part of its word
        if let Some(n) = w.strip_prefix('$').filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')) { o.argv.extend(units::split(&get(n))); continue; }
        let (mut s, mut rest) = (String::new(), w.as_str());
        while let Some(i) = rest.find('$') {
            s.push_str(&rest[..i]); rest = &rest[i + 1..];
            if let Some(r) = rest.strip_prefix('$') { s.push('$'); rest = r; }
            else if let Some((n, r)) = rest.strip_prefix('{').and_then(|r| r.split_once('}')) { s.push_str(&get(n)); rest = r; } else { s.push('$'); }
        }
        s.push_str(rest); o.argv.push(s);
    }
    Ok(o)
}

/// This process takes on the user and the limits, and turns into the program.
/// Comes back only with what went wrong.
fn become_it(c: &Ctx, l: &str, more: &[String], fds: &[(i32, String)]) -> String {
    let mut env = c.env.clone();
    env.extend_from_slice(more);
    let l = match read_line(l, &env) { Ok(l) => l, Err(e) => return e };
    if !fds.is_empty() {
        // from 3 on, in order, open in the program
        let hold: Vec<i64> = fds.iter().map(|(fd, _)| sys::fcntl(*fd, 0, 100)).collect();
        for (i, h) in hold.iter().enumerate() { sys::dup2(*h as i32, 3 + i as i32); sys::close(*h as i32); }
        env.push(format!("LISTEN_FDS={}", fds.len())); env.push(format!("LISTEN_PID={}", sys::getpid()));
        env.push(format!("LISTEN_FDNAMES={}", fds.iter().map(|f| f.1.clone()).collect::<Vec<_>>().join(":")));
    }
    sys::unblock_signals();
    for (n, v) in &c.limits { if let Err(e) = sys::rlimit(*n, Some([*v, *v])) { eprintln!("limit {}: {}", n, sys::strerror(e)); } }
    if let Some(d) = &c.dir { let (may, d) = d.strip_prefix('-').map_or((false, d.as_str()), |d| (true, d)); let r = sys::chdir(d); if r < 0 && !may { return format!("{}: {}", d, sys::strerror(r)); } } else { sys::chdir("/"); }
    let prctl = |a: u64, b: u64, x: u64| unsafe { sys::syscall6(157, a, b, x, 0, 0, 0) };
    if !l.root {
        if c.bound != u64::MAX { for n in 0..CAPS.len() as u64 { if c.bound & 1 << n == 0 { prctl(24, n, 0); } } } // PR_CAPBSET_DROP
        if c.uid != 0 || c.gid != 0 {
            if c.caps != 0 { prctl(8, 1, 0); } // PR_SET_KEEPCAPS
            let bad = [sys::setgroups(&c.groups), sys::setgid(c.gid), sys::setuid(c.uid)].into_iter().find(|r| *r < 0);
            if let Some(e) = bad { return format!("becoming user {}: {}", c.uid, sys::strerror(e)); }
            if c.caps != 0 {
                let (lo, hi) = (c.caps as u32, (c.caps >> 32) as u32);
                let (head, data) = ([0x2008_0522u32, 0], [lo, lo, lo, hi, hi, hi]);
                unsafe { sys::syscall3(126, head.as_ptr() as u64, data.as_ptr() as u64, 0); }
                for n in 0..CAPS.len() as u64 { if c.caps & 1 << n != 0 { prctl(47, 2, n); } } // PR_CAP_AMBIENT_RAISE
            }
        }
        if c.nnp { prctl(38, 1, 0); }
    }
    let r = sys::execve(&l.path, &process::args_of(&l.argv), &env);
    format!("{}: {}", l.path, sys::strerror(r))
}

/// `own`: a group of processes of its own, which ends with us.
fn fork(c: &Ctx, l: &str, more: &[String], fds: Option<&[(i32, String)]>, own: bool) -> Res<i32> {
    tnu::io::flush();
    let p = sys::fork();
    if p < 0 { return Err(format!("no new process: {}", sys::strerror(p))); }
    if p == 0 {
        if own { sys::setpgid(0, 0); }
        let e = become_it(c, l, more, fds.unwrap_or(&[]));
        eprintln!("{}", e);
        sys::exit(127);
    }
    Ok(p as i32)
}
/// Run a line to its end; one that begins with - may fail.
fn do_one(c: &Ctx, l: &str, more: &[String], fds: Option<&[(i32, String)]>) -> Res<i32> {
    let quiet = l.trim_start_matches(['+', '!', '@', ':']).starts_with('-');
    match fork(c, l, more, fds, false) { Ok(p) => { let r = process::wait(p); Ok(if quiet { 0 } else { r }) } Err(_) if quiet => Ok(0), Err(e) => Err(e) }
}

/// systemd-tmpfiles: tmpfiles.d(5).
mod tmpfiles {
    use super::*;
    const DIRS: [&str; 4] = ["/etc/tmpfiles.d", "/run/tmpfiles.d", "/usr/local/lib/tmpfiles.d", "/usr/lib/tmpfiles.d"];

    pub fn main(a: &[String]) -> i32 {
        let has = |o: &str| a.iter().any(|x| x == o);
        if a.is_empty() || has("--help") { println!("Usage: systemd-tmpfiles --create [--remove] [--boot] [FILE...]\n\nMakes the files and directories tmpfiles.d(5) names."); return a.is_empty() as i32; }
        if sys::geteuid() != 0 { eprintln!("systemd-tmpfiles: only root may do this"); return 1; }
        let named: Vec<&String> = a.iter().filter(|x| !x.starts_with('-')).collect();
        let mut files: Vec<(String, String)> = Vec::new();
        for d in DIRS { for e in fs::read_dir(d).unwrap_or_default() {
            if e.name.ends_with(".conf") && !files.iter().any(|f| f.0 == e.name) && (named.is_empty() || named.iter().any(|n| fs::basename(n) == e.name)) { files.push((e.name.clone(), format!("{}/{}", d, e.name))); }
        } }
        for n in named.iter().filter(|n| n.starts_with('/')) { if !files.iter().any(|f| f.1 == ***n) { files.push((n.to_string(), n.to_string())); } }
        files.sort();
        let mut lines = Vec::new();
        for (_, p) in files { for l in fs::read_to_string(&p).unwrap_or_default().lines() { let l = l.trim(); if !l.is_empty() && !l.starts_with('#') { lines.push(units::split(l)); } } }
        if has("--remove") { for l in &lines { step(l, has("--boot"), true); } }
        if has("--create") { for l in &lines { step(l, has("--boot"), false); } }
        0
    }

    fn fill(s: &str) -> String {
        let mut o = s.to_string();
        for (k, v) in [("%t", "/run"), ("%S", "/var/lib"), ("%C", "/var/cache"), ("%L", "/var/log"), ("%T", "/tmp"), ("%V", "/var/tmp"), ("%h", "/root"), ("%u", "root")] { if o.contains(k) { o = o.replace(k, v); } }
        if o.contains("%m") { o = o.replace("%m", fs::read_to_string("/etc/machine-id").unwrap_or_default().trim()); }
        o.replace("%%", "%")
    }

    /// The paths a pattern stands for now.
    fn glob(p: &str) -> Vec<String> {
        if !p.contains(['*', '?', '[']) { return if sys::lstat(p).is_ok() { vec![p.to_string()] } else { Vec::new() }; }
        let mut at = vec![String::new()];
        for part in p.split('/').filter(|x| !x.is_empty()) {
            let mut next = Vec::new();
            for d in at {
                if part.contains(['*', '?', '[']) { for e in fs::read_dir(if d.is_empty() { "/" } else { &d }).unwrap_or_default() { if tnu::util::glob_match(part, &e.name) && (part.starts_with('.') || !e.name.starts_with('.')) { next.push(format!("{}/{}", d, e.name)); } } }
                else { let n = format!("{}/{}", d, part); if sys::lstat(&n).is_ok() { next.push(n); } }
            }
            at = next;
        }
        at
    }

    fn step(w: &[String], boot: bool, remove: bool) {
        let (Some(t), Some(p)) = (w.first(), w.get(1)) else { return };
        let p = fill(p);
        let kind = t.chars().next().unwrap_or(' ');
        if t.contains('!') && !boot { return; }
        if remove { match kind { 'r' => for f in glob(&p) { sys::unlink(&f); sys::rmdir(&f); }, 'R' => for f in glob(&p) { let _ = fs::remove_all(&f); }, 'D' if boot => for e in fs::read_dir(&p).unwrap_or_default() { let _ = fs::remove_all(&fs::join(&p, &e.name)); }, _ => {} } return; }
        let field = |i: usize| w.get(i).map(|s| s.as_str()).filter(|s| *s != "-" && !s.is_empty());
        // ~: as far as what is there allows; ":" only when it is made
        let mode = field(2).map(|m| m.trim_start_matches(['~', ':'])).and_then(|m| u32::from_str_radix(m, 8).ok());
        let id = |v: Option<&str>, f: &dyn Fn(&str) -> Option<u32>| v.map(|v| v.trim_start_matches(':')).map(|v| f(v).or_else(|| v.parse().ok()));
        let (uid, gid) = (id(field(3), &|n| users::by_name(n).map(|u| u.uid)), id(field(4), &users::gid_by_name));
        // nobody by that name: not given to root's group in its place
        if uid == Some(None) || gid == Some(None) { eprintln!("systemd-tmpfiles: {}: no such user or group ({} {})", p, w.get(3).map_or("-", |s| s), w.get(4).map_or("-", |s| s)); return; }
        let (uid, gid) = (uid.flatten(), gid.flatten());
        let arg = || fill(&w.get(6..).unwrap_or(&[]).join(" "));
        let set = |p: &str, m: Option<u32>| {
            let link = sys::lstat(p).is_ok_and(|s| s.mode & sys::S_IFMT == sys::S_IFLNK);
            if uid.is_some() || gid.is_some() { sys::lchown(p, uid.unwrap_or(u32::MAX), gid.unwrap_or(u32::MAX)); }
            if let Some(m) = m.filter(|_| !link) { sys::chmod(p, m); }
        };
        let fresh = |p: &str| sys::lstat(p).is_err();
        let above = |p: &str| { let _ = fs::mkdir_p(&fs::dirname(p), 0o755); };
        match kind {
            'd' | 'D' | 'v' | 'q' | 'Q' => { let new = fresh(&p); if fs::mkdir_p(&p, mode.unwrap_or(0o755)).is_ok() && fs::is_dir(&p) { set(&p, mode.or(if new { Some(0o755) } else { None })); } }
            'e' => for f in glob(&p) { if fs::is_dir(&f) { set(&f, mode); } },
            'f' | 'F' => { above(&p); if fresh(&p) || kind == 'F' || t.contains('+') { let mut a = arg(); if !a.is_empty() && !a.ends_with('\n') && t.contains('~') { a.push('\n'); } let _ = fs::write_mode(&p, a.as_bytes(), mode.unwrap_or(0o644)); } set(&p, mode); }
            'w' => for f in glob(&p) { let _ = if t.contains('+') { fs::append(&f, arg().as_bytes()) } else { fs::write(&f, arg().as_bytes()) }; },
            'L' => { let to = if w.len() > 6 { arg() } else { format!("/usr/share/factory{}", p) }; if t.contains('?') && !fs::exists(&to) { return; } above(&p); if t.contains('+') && !sys::readlink(&p).is_ok_and(|l| l == to) { let _ = fs::remove_all(&p); } if fresh(&p) { sys::symlink(&to, &p); } }
            'C' => { let from = if w.len() > 6 { arg() } else { format!("/usr/share/factory{}", p) }; if fresh(&p) && fs::exists(&from) { above(&p); let _ = fs::copy_tree(&from, &p); set(&p, mode); } }
            'p' => { above(&p); if fresh(&p) { sys::mknod(&p, sys::S_IFIFO | mode.unwrap_or(0o644), 0); } set(&p, mode); }
            'c' | 'b' => { let a = arg(); if let Some((ma, mi)) = a.split_once(':').and_then(|(a, b)| Some((a.parse::<u64>().ok()?, b.parse::<u64>().ok()?))) { above(&p); if fresh(&p) { sys::mknod(&p, (if kind == 'c' { sys::S_IFCHR } else { 0o060000 }) | mode.unwrap_or(0o644), (ma & 0xfff) << 8 | (mi & 0xff) | (mi & !0xff) << 12); } set(&p, mode); } }
            'z' => for f in glob(&p) { set(&f, mode); },
            'Z' => for f in glob(&p) { all(&f, &|f, dir| set(f, mode.map(|m| if dir { m } else { m & !0o111 }))); },
            _ => {} // x, X, r, R, a, t, h: nothing to make
        }
    }
    fn all(p: &str, f: &dyn Fn(&str, bool)) {
        let dir = sys::lstat(p).is_ok_and(|s| s.is_dir());
        f(p, dir);
        if dir { for e in fs::read_dir(p).unwrap_or_default() { all(&fs::join(p, &e.name), f); } }
    }
}
