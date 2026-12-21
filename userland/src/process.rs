//! Process helpers: spawn, wait, PATH lookup.
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;

pub const WNOHANG: u32 = 1;

pub fn exit_code(status: i32) -> i32 { if status & 0x7f != 0 { 128 + (status & 0x7f) } else { (status >> 8) & 0xff } }

pub fn find_in_path(cmd: &str) -> Option<String> {
    if cmd.contains('/') { return if crate::fs::exists(cmd) { Some(String::from(cmd)) } else { None }; }
    let path = crate::env::var("PATH").unwrap_or_else(|| String::from("/bin:/sbin:/usr/bin:/usr/sbin"));
    for dir in path.split(':') {
        let p = crate::fs::join(dir, cmd);
        if let Ok(st) = sys::stat(&p) { if st.is_file() && st.mode & 0o111 != 0 { return Some(p); } }
    }
    None
}

/// fork + exec, returns the child pid.
pub fn spawn(path: &str, argv: &[&str], env: &[String]) -> Result<i32, i64> {
    crate::io::flush();
    let pid = sys::fork();
    if pid < 0 { return Err(pid); }
    if pid == 0 {
        let r = sys::execve(path, argv, env);
        crate::eprintln!("{}: {}", argv.first().copied().unwrap_or(path), sys::strerror(r));
        sys::exit(127);
    }
    Ok(pid as i32)
}

pub fn wait(pid: i32) -> i32 {
    let mut st = 0;
    loop {
        let r = sys::wait4(pid, &mut st, 0);
        if r == pid as i64 || r < 0 { break; }
    }
    exit_code(st)
}

/// Run a command and collect its standard output (stderr is discarded).
pub fn output(argv: &[&str]) -> (i32, String) {
    let Some(path) = find_in_path(argv[0]) else { return (127, String::new()) };
    let tmp = alloc::format!("/tmp/.out-{}-{}", sys::getpid(), sys::clock_monotonic_ms());
    crate::io::flush();
    let pid = sys::fork();
    if pid < 0 { return (126, String::new()); }
    if pid == 0 {
        let fd = sys::open(&tmp, (sys::O_WRONLY | sys::O_CREAT | sys::O_TRUNC) as _, 0o600);
        let null = sys::open("/dev/null", sys::O_WRONLY as _, 0);
        if fd >= 0 { sys::dup2(fd as i32, 1); }
        if null >= 0 { sys::dup2(null as i32, 2); }
        let r = sys::execve(&path, argv, &crate::env::vars());
        sys::exit(if r < 0 { 127 } else { 0 });
    }
    let code = wait(pid as i32);
    let out = crate::fs::read_to_string(&tmp).unwrap_or_default();
    sys::unlink(&tmp);
    (code, out)
}

/// Run a command line synchronously, returning its exit code.
pub fn run(argv: &[&str]) -> i32 {
    let Some(path) = find_in_path(argv[0]) else { return 127 };
    match spawn(&path, argv, &crate::env::vars()) { Ok(pid) => wait(pid), Err(_) => 126 }
}

pub fn args_of(v: &[String]) -> Vec<&str> { v.iter().map(|s| s.as_str()).collect() }
