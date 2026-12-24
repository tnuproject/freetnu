//! Privilege tools (installed setuid root): su, sudo, passwd, chpasswd, chsh,
//! pkexec and the helper of the desktop's password window (PolicyKit).
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::sudoers::{is_who, may, sudoers, Right};
use tnu::{dbus, env, fs, process, sys, users};

tnu::entry!(main);

fn main() -> i32 {
    let a = env::args();
    match fs::basename(&a[0]) {
        "su" => su(&a), "sudo" => sudo(&a), "passwd" => passwd(&a), "chpasswd" => chpasswd(),
        "chsh" => chsh(&a),
        "tnu-checkpass" => checkpass(),
        "polkit-agent-helper-1" => agent_helper(&a),
        "pkexec" => pkexec(&a),
        x => { eprintln!("tnu-auth: unknown applet {}", x); 1 }
    }
}

/// PAM helper for display managers (pam_exec.so expose_authtok): the user
/// is in PAM_USER, the password on standard input. Only root may ask.
fn checkpass() -> i32 {
    if sys::getuid() != 0 && sys::geteuid() != 0 { return 1; }
    if sys::getuid() != 0 { return 1; } // the setuid bit alone is not enough
    // pam_exec runs the helper for pam_setcred too (PAM_TYPE=setcred), with no
    // password on stdin: there are no credentials to set. Failing here made
    // SDDM report "setCred: Permission denied" after a correct password and
    // go back to the greeter, again and again.
    match env::var("PAM_TYPE").as_deref() {
        Some("auth") | None => {}
        Some(_) => return 0,
    }
    let user = env::var("PAM_USER").unwrap_or_default();
    if user.is_empty() { return 1; }
    let mut buf = [0u8; 512];
    let mut n = 0;
    loop {
        let r = sys::read(0, &mut buf[n..]);
        if r <= 0 { break; }
        n += r as usize;
        if n == buf.len() { break; }
    }
    let pw = core::str::from_utf8(&buf[..n]).unwrap_or("").trim_end_matches(|c| c == '\0' || c == '\n');
    if users::check_password(&user, pw) { users::screen_works(); 0 } else { sys::sleep_ms(1000); 1 }
}

// -------------------------------------------------------------- PolicyKit

const POLKIT: &str = "org.freedesktop.PolicyKit1";
const AUTHORITY: &str = "/org/freedesktop/PolicyKit1/Authority";

fn read_line() -> Option<String> {
    let mut v = Vec::new();
    let mut c = [0u8; 1];
    while v.len() < 4096 {
        if sys::read(0, &mut c) != 1 { return if v.is_empty() { None } else { String::from_utf8(v).ok() }; }
        if c[0] == b'\n' { return String::from_utf8(v).ok(); }
        v.push(c[0]);
    }
    None
}

/// polkit-agent-helper-1 USER: the desktop's agent starts it, writes the
/// cookie of the question and then the password on its standard input. If the
/// password is USER's, the authority hears it from here, as root.
fn agent_helper(a: &[String]) -> i32 {
    let ok = answer_agent(a);
    println!("{}", if ok { "SUCCESS" } else { "FAILURE" });
    tnu::io::flush();
    // the agent's library reads the answer and the end of the pipe as two
    // events; it crashes if they arrive together
    sys::sleep_ms(200);
    !ok as i32
}

fn answer_agent(a: &[String]) -> bool {
    let me = sys::getuid();
    if sys::geteuid() != 0 { eprintln!("polkit-agent-helper-1: needs to be setuid root"); return false; }
    let (Some(user), Some(cookie)) = (a.get(1).and_then(|u| users::by_name(u)), read_line()) else { return false };
    if users::has_password(&user.name) {
        println!("PAM_PROMPT_ECHO_OFF Password: ");
        tnu::io::flush();
        let Some(pw) = read_line() else { return false };
        if !users::check_password(&user.name, &pw) { sys::sleep_ms(1500); return false; }
    }
    if let Some(why) = users::refused(&user.name) { println!("PAM_ERROR_MSG {}", why); return false; }
    users::screen_works();
    sys::setuid(0);
    let told = dbus::Bus::connect(dbus::SYSTEM_BUS).ok().and_then(|mut b| b.call_wait(POLKIT, AUTHORITY, "org.freedesktop.PolicyKit1.Authority", "AuthenticationAgentResponse2",
        &[dbus::Val::U(me), dbus::s(&cookie), dbus::Val::R(vec![dbus::s("unix-user"), dbus::asv(vec![("uid", dbus::Val::U(user.uid))])])]));
    told.is_some_and(|m| m.kind == dbus::RETURN)
}

/// pkexec [--user USER] PROGRAM [ARGUMENT...]: PROGRAM as root (or USER), if
/// the authority agrees. It asks in a window; without one, here.
fn pkexec(a: &[String]) -> i32 {
    const USAGE: &str = "usage: pkexec [--disable-internal-agent] [--user USER] PROGRAM [ARGUMENT...]";
    let (mut i, mut target) = (1, String::from("root"));
    while i < a.len() && a[i].starts_with('-') {
        match a[i].as_str() {
            "--user" | "-u" if i + 1 < a.len() => { target = a[i + 1].clone(); i += 2; }
            "--disable-internal-agent" | "--keep-cwd" => i += 1,
            "--help" | "-h" => { println!("{}", USAGE); return 0; }
            "--version" => { println!("pkexec version 125 (FreeTNU)"); return 0; }
            _ => { eprintln!("{}", USAGE); return 127; }
        }
    }
    let me = invoker();
    let Some(user) = users::by_name(&target) else { eprintln!("pkexec: user {} does not exist", target); return 127 };
    let Some(prog) = a.get(i).and_then(|p| if p.starts_with('/') { Some(p.clone()) } else {
        ["/usr/sbin", "/usr/bin", "/sbin", "/bin"].iter().map(|d| format!("{}/{}", d, p)).find(|f| sys::stat(f).is_ok_and(|s| s.mode & 0o111 != 0))
    }).filter(|p| sys::stat(p).is_ok()) else { eprintln!("{}", if a.len() > i { format!("pkexec: {}: not found", a[i]) } else { String::from(USAGE) }); return 127 };
    if me.uid != 0 {
        // the program that asks is the one that started pkexec
        let pid = sys::getppid() as u32;
        let subject = dbus::Val::R(vec![dbus::s("unix-process"), dbus::asv(vec![("pid", dbus::Val::U(pid)), ("start-time", dbus::Val::T(0)), ("uid", dbus::Val::I(me.uid as i32))])]);
        let details = dbus::Val::A("{ss}".into(), [("user", target.as_str()), ("program", prog.as_str()), ("command_line", a[i..].join(" ").as_str())].iter().map(|(k, v)| dbus::Val::E(Box::new(dbus::s(k)), Box::new(dbus::s(v)))).collect());
        let action = tnu::polkit::for_program(&prog).unwrap_or_else(|| String::from("org.freedesktop.policykit.exec"));
        let real = sys::getuid();
        sys::setresuid(real, 0, 0);
        let r = dbus::Bus::connect(dbus::SYSTEM_BUS).ok().and_then(|mut b| b.call_wait_for(120_000, POLKIT, AUTHORITY, "org.freedesktop.PolicyKit1.Authority", "CheckAuthorization",
            &[subject, dbus::s(&action), details, dbus::Val::U(1), dbus::s("")]));
        let (yes, ask) = match r.as_ref().and_then(|m| if m.kind == dbus::RETURN { m.args().into_iter().next() } else { None }) {
            Some(dbus::Val::R(v)) => (v.first().and_then(|x| x.bool()).unwrap_or(false), v.get(1).and_then(|x| x.bool()).unwrap_or(false)),
            _ => (false, r.is_none()),
        };
        let mut yes = yes;
        if !yes && ask && tnu::io::is_tty(2) {
            // no window to ask in: as sudo does
            match tnu::sudoers::admin(&me) {
                Right::Free => yes = true,
                Right::Password => { let pw = users::read_password(&format!("[pkexec] password for {}: ", me.name)); yes = users::check_password(&me.name, &pw); if !yes { sys::sleep_ms(1500); } }
                Right::No => {}
            }
        }
        if !yes { eprintln!("Error executing command as another user: Not authorized"); return if ask { 126 } else { 127 }; }
    }
    sys::klog(&format!("pkexec: {} runs {} as {}", me.name, prog, target));
    users::switch_to(&user);
    let mut envp = vec![format!("HOME={}", user.home), format!("USER={}", user.name), format!("LOGNAME={}", user.name), format!("SHELL={}", user.shell), format!("PKEXEC_UID={}", me.uid),
        String::from("PATH=/usr/sbin:/usr/bin:/sbin:/bin")];
    envp.extend(env::vars().into_iter().filter(|v| ["LANG=", "LC_ALL=", "TERM="].iter().any(|n| v.starts_with(n)) && !v.contains('/') && !v.contains('%')));
    sys::chdir(&user.home);
    let argv: Vec<&str> = core::iter::once(prog.as_str()).chain(a[i + 1..].iter().map(|x| x.as_str())).collect();
    tnu::io::flush();
    let r = sys::execve(&prog, &argv, &envp);
    eprintln!("pkexec: cannot execute {}: {}", prog, sys::strerror(r));
    127
}

fn invoker() -> users::User {
    let uid = sys::getuid();
    users::by_uid(uid).unwrap_or(users::User { name: format!("{}", uid), uid, gid: uid, gecos: String::new(), home: String::from("/"), shell: String::from("/bin/tsh") })
}

/// A login starts with a clean environment, in the home directory.
fn exec_shell(u: &users::User, login: bool, keep: bool, args: &[&str]) -> i32 {
    users::switch_to(u);
    let ours = |v: &String| ["HOME=", "USER=", "LOGNAME=", "SHELL=", "PATH="].iter().any(|n| v.starts_with(n));
    let mut envp: Vec<String> = env::vars().into_iter().filter(|v| if login { v.starts_with("TERM=") || v.starts_with("LANG=") } else { keep || !ours(v) }).collect();
    if !keep || login {
        envp.push(format!("HOME={}", u.home)); envp.push(format!("USER={}", u.name)); envp.push(format!("LOGNAME={}", u.name)); envp.push(format!("SHELL={}", u.shell));
        envp.push(String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin:/Applications/.bin"));
    }
    if login && sys::chdir(&u.home) < 0 { sys::chdir("/"); }
    let argv0 = if login { format!("-{}", fs::basename(&u.shell)) } else { fs::basename(&u.shell).to_string() };
    let mut argv = vec![argv0.as_str()];
    argv.extend(args);
    tnu::io::flush();
    let r = sys::execve(&u.shell, &argv, &envp);
    eprintln!("cannot execute {}: {}", u.shell, sys::strerror(r));
    if r == -2 { 127 } else { 126 }
}

fn su(a: &[String]) -> i32 {
    const USAGE: &str = "usage: su [-] [-lmp] [-c command] [-s shell] [user [argument ...]]";
    let (mut login, mut keep, mut cmd, mut shell, mut rest, mut i) = (false, false, None, None, Vec::<&str>::new(), 1);
    // -lmc is -l -m -c
    let mut v: Vec<String> = Vec::new();
    let mut open = true;
    for (k, w) in a.iter().enumerate() {
        if k > 0 && (w == "--" || !w.starts_with('-') && !matches!(v.last().map(|s| s.as_str()), Some("-c" | "-s" | "--command" | "--shell"))) { open = false; }
        if k == 0 || !open || w.starts_with("--") || w.len() < 3 || !w.starts_with('-') || matches!(v.last().map(|s| s.as_str()), Some("-c" | "-s" | "--command" | "--shell")) { v.push(w.clone()); continue; }
        for (j, c) in w.char_indices().skip(1) { v.push(format!("-{}", c)); if (c == 'c' || c == 's') && j + 1 < w.len() { v.push(w[j + 1..].to_string()); break; } }
    }
    let a = &v;
    while i < a.len() {
        let x = a[i].as_str();
        let value = |i: &mut usize| { *i += 1; a.get(*i).cloned() };
        match x {
            // after the user, everything is for the shell
            _ if !rest.is_empty() => { rest.extend(a[i..].iter().map(|s| s.as_str())); break; }
            "-" | "-l" | "--login" => login = true,
            "-m" | "-p" | "--preserve-environment" => keep = true,
            "-c" | "--command" => cmd = value(&mut i),
            "-s" | "--shell" => shell = value(&mut i),
            "-h" | "--help" => { println!("{}", USAGE); return 0; }
            "--" => { rest.extend(a[i + 1..].iter().map(|s| s.as_str())); break; }
            _ if x.starts_with("--command=") => cmd = Some(String::from(&x[10..])),
            _ if x.starts_with("--shell=") => shell = Some(String::from(&x[8..])),
            _ if x.starts_with('-') => { eprintln!("su: unknown option {}\n{}", x, USAGE); return 1; }
            _ => rest.push(x),
        }
        i += 1;
    }
    let target = rest.first().copied().unwrap_or("root");
    let Some(mut u) = users::by_name(target) else { eprintln!("su: user {} does not exist", target); return 1 };
    let root = sys::getuid() == 0;
    if !root && users::has_password(target) {
        let pw = users::read_password("Password: ");
        if !users::check_password(target, &pw) { sys::sleep_ms(1500); eprintln!("su: Authentication failure"); return 1; }
    }
    if let Some(why) = users::refused(target).filter(|_| !root) { eprintln!("su: {}", why); return 1; }
    if !root && users::must_change(target) && !users::renew(target) { return 1; }
    if let Some(s) = shell {
        // an account with a shell that is none (nologin) stays closed to others
        let allowed = fs::read_to_string("/etc/shells").unwrap_or_default();
        if root || allowed.lines().any(|l| l == u.shell) { u.shell = s; } else { eprintln!("su: using the shell of {}: {}", target, u.shell); }
    }
    let mut args = Vec::new();
    if let Some(c) = &cmd { args.extend(["-c", c]); }
    args.extend(rest.iter().skip(1));
    exec_shell(&u, login, keep, &args)
}

// ------------------------------------------------------------------- sudo

fn sudo(a: &[String]) -> i32 {
    let me = invoker();
    let mut back = false;
    let (mut target, mut shell, mut login, mut quiet, mut stdin, mut keep, mut home, mut list, mut check) = (String::from("root"), false, false, false, false, false, false, false, false);
    let mut prompt = format!("[sudo] password for {}: ", me.name);
    let mut set: Vec<String> = Vec::new();
    let stamp = format!("/run/sudo.{}", me.uid);
    let mut i = 1;
    let usage = || { eprintln!("usage: sudo [-bEHknSv] [-p PROMPT] [-u USER] [-i | -s] [NAME=VALUE...] [COMMAND [ARGUMENT...]]\n       sudo -l"); 1 };
    'o: while i < a.len() && a[i].starts_with('-') {
        match a[i].as_str() {
            "--" => { i += 1; break; }
            "--user" | "--prompt" => { let v = a.get(i + 1).cloned().unwrap_or_default(); if a[i] == "--user" { target = v } else { prompt = v } i += 2; continue; }
            "--login" => { login = true; i += 1; continue; } "--shell" => { shell = true; i += 1; continue; }
            "--non-interactive" => { quiet = true; i += 1; continue; } "--preserve-env" => { keep = true; i += 1; continue; } "--background" => { back = true; i += 1; continue; }
            x if x.starts_with("--") => return usage(),
            _ => {}
        }
        let o: Vec<char> = a[i].chars().skip(1).collect();
        for (k, c) in o.iter().enumerate() {
            match c {
                'i' => login = true, 's' => shell = true, 'n' => quiet = true, 'S' => stdin = true, 'E' => keep = true, 'H' => home = true, 'l' => list = true, 'v' => check = true, 'b' => back = true,
                'k' | 'K' => { sys::unlink(&stamp); if a.len() == 2 { return 0; } }
                'u' | 'p' => {
                    let rest: String = o[k + 1..].iter().collect();
                    let v = if rest.is_empty() { i += 1; a.get(i).cloned().unwrap_or_default() } else { rest };
                    if *c == 'u' { target = v } else { prompt = v }
                    i += 1;
                    continue 'o;
                }
                _ => return usage(),
            }
        }
        i += 1;
    }
    while i < a.len() && a[i].split_once('=').is_some_and(|(n, _)| !n.is_empty() && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')) { set.push(a[i].clone()); i += 1; }
    let cmd = &a[i.min(a.len())..];
    let u = match target.strip_prefix('#').and_then(|n| n.parse().ok()) { Some(n) => users::by_uid(n), None => users::by_name(&target) };
    let Some(u) = u else { eprintln!("sudo: unknown user {}", target); return 1 };
    if cmd.is_empty() && !(shell || login || list || check) { return usage(); }
    const PATH: &str = "/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin:/Applications/.bin";
    env::set_var("PATH", PATH);
    // a shell for a command goes through `SHELL -c`: that is what is allowed
    let path = if shell || login { Some(u.shell.clone()) } else if cmd.is_empty() { None } else { match process::find_in_path(&cmd[0]) { Some(p) => Some(p), None => { eprintln!("sudo: {}: command not found", cmd[0]); return 1; } } };
    let real = path.as_ref().map(|p| if p.starts_with('/') { p.clone() } else { format!("{}/{}", sys::getcwd(), p.trim_start_matches("./")) });
    let mut groups = users::groups_of(&me.name);
    groups.push(users::group_name(me.gid));
    if me.uid != 0 {
        let text = sudoers();
        let right = may(&text, &me, &groups, &u, real.as_deref(), cmd.get(1..).unwrap_or(&[]));
        let any = right != Right::No || ((list || check) && text.lines().any(|l| l.split_once('=').is_some_and(|(w, _)| w.split(|c: char| c == ',' || c.is_whitespace()).any(|w| !w.is_empty() && w != "ALL" && is_who(w, &me, &groups)))));
        if !any {
            if real.is_some() && (text.lines().any(|l| l.contains(&me.name)) || groups.iter().any(|g| text.contains(&format!("%{}", g)))) { eprintln!("Sorry, user {} is not allowed to execute '{}' as {}.", me.name, cmd.join(" "), u.name); }
            else { eprintln!("{} is not in the sudoers file. This incident will be reported.", me.name); }
            sys::klog(&format!("sudo: {} denied: {}", me.name, cmd.join(" ")));
            return 1;
        }
        let fresh = sys::stat(&stamp).map(|s| s.uid == 0 && tnu::time::now().saturating_sub(s.mtime) < 300).unwrap_or(false);
        if right != Right::Free && users::has_password(&me.name) && !fresh {
            if quiet { eprintln!("sudo: a password is required"); return 1; }
            // the terminal, unless -S: standard input may be a file or a pipe
            let tty = if stdin { -1 } else { sys::open("/dev/tty", sys::O_RDWR, 0) as i32 };
            let mut ok = false;
            let saved = if tty > 2 { let o = sys::fcntl(0, 1030, 10) as i32; sys::dup2(tty, 0); o } else { -1 }; // F_DUPFD_CLOEXEC
            for n in 1..=3 {
                let pw = users::read_password(&prompt);
                if users::check_password(&me.name, &pw) { ok = true; break; }
                if pw.is_empty() && stdin { break; }
                sys::sleep_ms(1500);
                if n < 3 { eprintln!("Sorry, try again."); }
            }
            if tty > 2 { if saved >= 0 { sys::dup2(saved, 0); sys::close(saved); } sys::close(tty); }
            if !ok { eprintln!("sudo: 3 incorrect password attempts"); sys::klog(&format!("sudo: {}: wrong password", me.name)); return 1; }
        }
        if right != Right::Free { let _ = fs::write_mode(&stamp, b"", 0o600); }
        if list {
            println!("User {} may run the following commands on {}:", me.name, sys::uname().nodename);
            let mut rules: Vec<String> = Vec::new();
            if groups.iter().any(|g| g == "wheel" || g == "sudo") { rules.push(String::from("(ALL) ALL")); }
            for l in text.lines().filter(|l| !l.trim_start().starts_with("Defaults")) {
                let Some((w, r)) = l.split_once('=') else { continue };
                let who: Vec<&str> = w.split(|c: char| c == ',' || c.is_whitespace()).filter(|w| !w.is_empty()).collect();
                if who.len() > 1 && who[..who.len() - 1].iter().any(|w| is_who(w, &me, &groups)) && !rules.iter().any(|x| x == r.trim()) { rules.push(r.trim().to_string()); }
            }
            for r in rules { println!("    {}", r); }
            return 0;
        }
        if check && cmd.is_empty() { return 0; }
    } else if list || (check && cmd.is_empty()) { if list { println!("    (ALL) ALL"); } return 0; }
    sys::klog(&format!("sudo: {} : USER={} ; COMMAND={}", me.name, u.name, if cmd.is_empty() { u.shell.clone() } else { cmd.join(" ") }));

    // a clean environment: what a program trusts (LD_PRELOAD, PYTHONPATH...)
    // does not come along, unless everything may be run anyway (-E)
    const KEEP: [&str; 16] = ["TERM", "COLORTERM", "DISPLAY", "XAUTHORITY", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "XDG_SESSION_TYPE", "XDG_CURRENT_DESKTOP", "LANG", "LANGUAGE", "TZ", "LS_COLORS", "EDITOR", "VISUAL", "COLUMNS", "LINES"];
    let mut envp: Vec<String> = env::vars().into_iter().filter(|v| {
        let n = v.split('=').next().unwrap_or("");
        if ["PATH", "HOME", "USER", "LOGNAME", "SHELL", "SUDO_USER", "SUDO_UID", "SUDO_GID", "SUDO_COMMAND"].contains(&n) || set.iter().any(|s| s.split('=').next() == Some(n)) { return false; }
        if keep { !n.starts_with("LD_") } else { KEEP.contains(&n) || n.starts_with("LC_") }
    }).collect();
    envp.extend(set.into_iter().filter(|s| !s.starts_with("LD_") || me.uid == 0));
    let caller_home = env::var("HOME").unwrap_or_default();
    envp.push(format!("HOME={}", if keep && !home && !login { caller_home } else { u.home.clone() }));
    for (n, v) in [("PATH", PATH), ("USER", &u.name), ("LOGNAME", &u.name), ("SHELL", &u.shell), ("SUDO_USER", &me.name), ("SUDO_UID", &format!("{}", me.uid)), ("SUDO_GID", &format!("{}", me.gid)), ("SUDO_COMMAND", &cmd.join(" "))] { envp.push(format!("{}={}", n, v)); }
    users::switch_to(&u);
    if login { sys::chdir(&u.home); }
    let base = fs::basename(&u.shell).to_string();
    let args: Vec<String> = if shell || login {
        let mut v = vec![if login { format!("-{}", base) } else { base }];
        if !cmd.is_empty() { v.push(String::from("-c")); v.push(cmd.iter().map(|w| format!("'{}'", w.replace('\'', "'\\''"))).collect::<Vec<_>>().join(" ")); }
        v
    } else { cmd.to_vec() };
    let p = path.unwrap_or_default();
    tnu::io::flush();
    if back { if sys::fork() > 0 { return 0; } }
    let r = sys::execve(&p, &args.iter().map(|s| s.as_str()).collect::<Vec<_>>(), &envp);
    eprintln!("sudo: {}: {}", p, sys::strerror(r));
    1
}

/// Lines `USER:PASSWORD` on standard input, for scripts that install systems.
fn chpasswd() -> i32 {
    if sys::getuid() != 0 { eprintln!("chpasswd: Permission denied (run as root)"); return 1; }
    let mut code = 0;
    while let Some(l) = tnu::io::read_line_stdin() {
        let l = l.trim_end_matches('\n');
        if l.is_empty() { continue; }
        let r = match l.split_once(':') {
            Some((n, p)) if users::by_name(n).is_some() => users::set_password(n, p).map_err(|e| format!("{}: {}", n, sys::strerror(e))),
            Some((n, _)) => Err(format!("user '{}' does not exist", n)),
            None => Err(String::from("a line is not USER:PASSWORD")),
        };
        if let Err(e) = r { eprintln!("chpasswd: {}", e); code = 1; }
    }
    code
}

/// The login shell: one's own among /etc/shells; root anybody's, any program.
fn chsh(a: &[String]) -> i32 {
    let me = invoker();
    let root = sys::getuid() == 0;
    let shells: Vec<String> = fs::read_to_string("/etc/shells").unwrap_or_default().lines().filter(|l| l.starts_with('/')).map(String::from).collect();
    let (mut shell, mut user, mut i) = (None, me.name.clone(), 1);
    while i < a.len() {
        match a[i].as_str() {
            "-l" | "--list-shells" => { for s in &shells { println!("{}", s); } return 0; }
            "-s" | "--shell" => { i += 1; shell = a.get(i).cloned(); }
            x if x.starts_with('-') => { eprintln!("usage: chsh [-s shell] [user] | chsh -l"); return 1; }
            x => user = String::from(x),
        }
        i += 1;
    }
    if !root && user != me.name { eprintln!("chsh: only root may change the shell of {}", user); return 1; }
    let Some(u) = users::by_name(&user) else { eprintln!("chsh: user '{}' does not exist", user); return 1 };
    let shell = shell.unwrap_or_else(|| { print!("Login shell of {} [{}]: ", user, u.shell); tnu::io::flush(); String::from(tnu::io::read_line_stdin().unwrap_or_default().trim()) });
    if shell.is_empty() || shell == u.shell { return 0; }
    if shell.contains(':') || shell.contains('\n') || !shell.starts_with('/') || !fs::exists(&shell) { eprintln!("chsh: {} is not a program", shell); return 1; }
    if !root && (!shells.contains(&shell) || !shells.contains(&u.shell)) { eprintln!("chsh: {} is not in /etc/shells", if shells.contains(&shell) { &u.shell } else { &shell }); return 1; }
    if !root && users::has_password(&user) && !users::check_password(&user, &users::read_password("Password: ")) { eprintln!("chsh: wrong password"); return 1; }
    sys::setuid(0);
    process::run(&["/usr/sbin/usermod", "-s", &shell, &user])
}

fn passwd(a: &[String]) -> i32 {
    let me = invoker();
    let flags: Vec<&str> = a.iter().skip(1).filter(|x| x.starts_with('-')).map(|x| x.as_str()).collect();
    let named = a.iter().skip(1).find(|x| !x.starts_with('-')).cloned();
    if flags.len() > 1 { eprintln!("passwd: one option at a time"); return 1; }
    if let Some(&f) = flags.first() {
        let t = named.unwrap_or(me.name.clone());
        if users::by_name(&t).is_none() { eprintln!("passwd: user '{}' does not exist", t); return 1; }
        let own = matches!(f, "-S" | "--status") && t == me.name;
        if sys::getuid() != 0 && !own { eprintln!("passwd: only root may do this"); return 1; }
        let r = match f {
            "-l" | "--lock" => users::edit_hash(&t, |h| if h.starts_with('!') { String::from(h) } else { format!("!{}", h) }),
            "-u" | "--unlock" => {
                if !users::password_state(&t).1 { eprintln!("passwd: there is no password to unlock: set one"); return 1; }
                users::edit_hash(&t, |h| String::from(h.trim_start_matches('!')))
            }
            "-d" | "--delete" => users::edit_hash(&t, |_| String::new()),
            "-e" | "--expire" => return process::run(&["/usr/sbin/chage", "-d", "0", &t]),
            "-S" | "--status" => { println!("{} {}", t, match users::password_state(&t) { (true, _) => "L (locked)", (_, true) => "P (has a password)", _ => "NP (no password: anybody gets in)" }); return 0; }
            _ => { eprintln!("usage: passwd [-l | -u | -d | -e | -S] [user]"); return 1; }
        };
        return match r { Ok(()) => 0, Err(e) => { eprintln!("passwd: {}", sys::strerror(e)); 1 } };
    }
    let a: Vec<String> = [a[0].clone()].into_iter().chain(named).collect();
    let target = a.get(1).cloned().unwrap_or(me.name.clone());
    if sys::getuid() != 0 && target != me.name { eprintln!("passwd: You may not view or modify password information for {}.", target); return 1; }
    if users::by_name(&target).is_none() { eprintln!("passwd: user '{}' does not exist", target); return 1; }
    println!("Changing password for {}.", target);
    if sys::getuid() != 0 && users::has_password(&target) {
        let cur = users::read_password("Current password: ");
        if !users::check_password(&target, &cur) { eprintln!("passwd: Authentication token manipulation error"); return 1; }
    }
    let p1 = users::read_password("New password: ");
    let p2 = users::read_password("Retype new password: ");
    if p1 != p2 { eprintln!("Sorry, passwords do not match."); return 1; }
    match users::set_password(&target, &p1) { Ok(()) => { println!("passwd: password updated successfully"); 0 } Err(e) => { eprintln!("passwd: {}", sys::strerror(e)); 1 } }
}
