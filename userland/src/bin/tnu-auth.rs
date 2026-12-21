//! Privilege tools (installed setuid root): su, sudo, passwd, useradd, userdel.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{env, fs, process, sys, users};

tnu::entry!(main);

fn main() -> i32 {
    let a = env::args();
    match fs::basename(&a[0]) {
        "su" => su(&a), "sudo" => sudo(&a), "passwd" => passwd(&a),
        "useradd" | "adduser" => useradd(&a), "userdel" => userdel(&a),
        "tnu-checkpass" => checkpass(),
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
    if users::check_password(&user, pw) { 0 } else { sys::sleep_ms(1000); 1 }
}

fn invoker() -> users::User {
    let uid = sys::getuid();
    users::by_uid(uid).unwrap_or(users::User { name: format!("{}", uid), uid, gid: uid, gecos: String::new(), home: String::from("/"), shell: String::from("/bin/tsh") })
}

fn exec_shell(u: &users::User, login: bool, cmd: Option<&str>) -> i32 {
    sys::setgid(u.gid);
    sys::setuid(u.uid);
    let mut envp: Vec<String> = env::vars().into_iter().filter(|v| !v.starts_with("HOME=") && !v.starts_with("USER=") && !v.starts_with("LOGNAME=") && !v.starts_with("PATH=")).collect();
    envp.push(format!("HOME={}", u.home)); envp.push(format!("USER={}", u.name)); envp.push(format!("LOGNAME={}", u.name));
    envp.push(String::from(if u.uid == 0 { "PATH=/bin:/sbin:/usr/bin:/usr/sbin:/Applications/.bin" } else { "PATH=/bin:/usr/bin:/Applications/.bin" }));
    if login { sys::chdir(&u.home); }
    let argv0 = if login { format!("-{}", fs::basename(&u.shell)) } else { fs::basename(&u.shell).to_string() };
    let r = match cmd { Some(c) => sys::execve(&u.shell, &[&argv0, "-c", c], &envp), None => sys::execve(&u.shell, &[&argv0], &envp) };
    eprintln!("cannot execute {}: {}", u.shell, sys::strerror(r));
    1
}

fn su(a: &[String]) -> i32 {
    let mut login = false; let mut target = String::from("root"); let mut cmd = None; let mut i = 1;
    while i < a.len() {
        match a[i].as_str() { "-" | "-l" | "--login" => login = true, "-c" => { cmd = a.get(i + 1).cloned(); i += 1; } x => target = x.to_string() }
        i += 1;
    }
    let Some(u) = users::by_name(&target) else { eprintln!("su: user {} does not exist", target); return 1 };
    if sys::getuid() != 0 && users::has_password(&target) {
        let pw = users::read_password("Password: ");
        if !users::check_password(&target, &pw) { sys::sleep_ms(1500); eprintln!("su: Authentication failure"); return 1; }
    }
    exec_shell(&u, login, cmd.as_deref())
}

fn allowed_sudo(name: &str) -> bool {
    if users::groups_of(name).iter().any(|g| g == "wheel" || g == "sudo") { return true; }
    fs::read_to_string("/etc/sudoers").unwrap_or_default().lines().any(|l| { let l = l.trim(); !l.starts_with('#') && l.split_whitespace().next() == Some(name) })
}

fn sudo(a: &[String]) -> i32 {
    let me = invoker();
    if a.len() < 2 { eprintln!("usage: sudo [-i] [-u user] command [args...]"); return 1; }
    if sys::getuid() != 0 {
        if !allowed_sudo(&me.name) { eprintln!("{} is not in the sudoers file. This incident will be reported.", me.name); sys::klog(&format!("sudo: {} denied", me.name)); return 1; }
        let stamp = format!("/run/sudo.{}", me.uid);
        let fresh = sys::stat(&stamp).map(|s| tnu::time::now().saturating_sub(s.mtime) < 300).unwrap_or(false);
        if users::has_password(&me.name) && !fresh {
            let pw = users::read_password(&format!("[sudo] password for {}: ", me.name));
            if !users::check_password(&me.name, &pw) { sys::sleep_ms(1500); eprintln!("sudo: 1 incorrect password attempt"); return 1; }
        }
        let _ = fs::write(&stamp, b"");
    }
    let mut i = 1; let mut target = String::from("root"); let mut shell = false;
    while i < a.len() && a[i].starts_with('-') { match a[i].as_str() { "-i" | "-s" => shell = true, "-u" => { target = a.get(i + 1).cloned().unwrap_or_default(); i += 1; } _ => {} } i += 1; }
    let Some(u) = users::by_name(&target) else { eprintln!("sudo: unknown user {}", target); return 1 };
    sys::klog(&format!("sudo: {} : COMMAND={}", me.name, a[i..].join(" ")));
    if shell || i >= a.len() { return exec_shell(&u, true, None); }
    sys::setgid(u.gid); sys::setuid(u.uid);
    env::set_var("PATH", "/bin:/sbin:/usr/bin:/usr/sbin:/Applications/.bin");
    let Some(p) = process::find_in_path(&a[i]) else { eprintln!("sudo: {}: command not found", a[i]); return 1 };
    let args: Vec<&str> = a[i..].iter().map(|s| s.as_str()).collect();
    let mut envp = env::vars();
    envp.retain(|v| !v.starts_with("PATH=")); envp.push(String::from("PATH=/bin:/sbin:/usr/bin:/usr/sbin:/Applications/.bin"));
    let r = sys::execve(&p, &args, &envp);
    eprintln!("sudo: {}: {}", a[i], sys::strerror(r));
    1
}

fn passwd(a: &[String]) -> i32 {
    let me = invoker();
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

pub fn add_user(name: &str, gecos: &str, groups: &[&str], password: &str) -> Result<u32, String> {
    if users::by_name(name).is_some() { return Err(format!("user '{}' already exists", name)); }
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-') { return Err(String::from("invalid user name")); }
    let uid = users::all().iter().map(|u| u.uid).filter(|&u| u >= 1000 && u < 60000).max().map(|m| m + 1).unwrap_or(1000);
    let home = format!("/home/{}", name);
    let _ = fs::append("/etc/passwd", format!("{}:x:{}:{}:{}:{}:/bin/tsh\n", name, uid, uid, gecos, home).as_bytes());
    let mut grp = fs::read_to_string("/etc/group").unwrap_or_default();
    grp.push_str(&format!("{}:x:{}:\n", name, uid));
    let grp: Vec<String> = grp.lines().map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        if f.len() >= 4 && groups.contains(&f[0]) { let mut m: Vec<&str> = f[3].split(',').filter(|x| !x.is_empty()).collect(); m.push(name); format!("{}:{}:{}:{}", f[0], f[1], f[2], m.join(",")) } else { l.to_string() }
    }).collect();
    let _ = fs::write("/etc/group", (grp.join("\n") + "\n").as_bytes());
    users::set_password(name, password).map_err(|e| String::from(sys::strerror(e)))?;
    let _ = fs::mkdir_p(&home, 0o755);
    if let Ok(es) = fs::read_dir("/etc/skel") { for e in es { let _ = fs::copy_tree(&fs::join("/etc/skel", &e.name), &fs::join(&home, &e.name)); } }
    fn own(p: &str, u: u32) { sys::chown(p, u, u); if fs::is_dir(p) { if let Ok(es) = fs::read_dir(p) { for e in es { own(&fs::join(p, &e.name), u); } } } }
    own(&home, uid);
    Ok(uid)
}

fn useradd(a: &[String]) -> i32 {
    if sys::geteuid() != 0 || sys::getuid() != 0 { eprintln!("useradd: Permission denied (run as root)"); return 1; }
    let mut name = None; let mut groups = String::new(); let mut gecos = String::new(); let mut i = 1;
    while i < a.len() { match a[i].as_str() { "-G" => { groups = a.get(i + 1).cloned().unwrap_or_default(); i += 1; } "-c" => { gecos = a.get(i + 1).cloned().unwrap_or_default(); i += 1; } "-m" => {} x => name = Some(x.to_string()) } i += 1; }
    let Some(name) = name else { eprintln!("usage: useradd [-m] [-G group,...] [-c comment] NAME"); return 1 };
    let gs: Vec<&str> = groups.split(',').filter(|g| !g.is_empty()).collect();
    match add_user(&name, &gecos, &gs, "") { Ok(uid) => { println!("useradd: created user {} (uid {}); set a password with 'passwd {}'", name, uid, name); 0 } Err(e) => { eprintln!("useradd: {}", e); 1 } }
}

fn userdel(a: &[String]) -> i32 {
    if sys::getuid() != 0 { eprintln!("userdel: Permission denied"); return 1; }
    let Some(name) = a.iter().skip(1).find(|x| !x.starts_with('-')) else { eprintln!("usage: userdel [-r] NAME"); return 1 };
    if name == "root" { eprintln!("userdel: refusing to delete root"); return 1; }
    let Some(u) = users::by_name(name) else { eprintln!("userdel: user '{}' does not exist", name); return 1 };
    for f in ["/etc/passwd", "/etc/shadow"] {
        let s = fs::read_to_string(f).unwrap_or_default();
        let out: String = s.lines().filter(|l| l.split(':').next() != Some(name)).map(|l| format!("{}\n", l)).collect();
        let _ = fs::write_mode(f, out.as_bytes(), if f.ends_with("shadow") { 0o600 } else { 0o644 });
    }
    if a.iter().any(|x| x == "-r") { let _ = fs::remove_all(&u.home); }
    println!("userdel: removed {}", name);
    0
}
