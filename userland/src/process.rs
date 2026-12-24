//! Process helpers: spawn, wait, PATH lookup.
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;

pub const WNOHANG: u32 = 1;
/// also children that a signal stopped, or that go on after that
pub const WUNTRACED: u32 = 2;
pub const WCONTINUED: u32 = 8;
/// The signal that stopped the child, if it was stopped and did not end.
pub fn stopped(status: i32) -> Option<i32> { if status & 0xff == 0x7f { Some(status >> 8 & 0xff) } else { None } }
pub const CONTINUED: i32 = 0xffff;

pub fn exit_code(status: i32) -> i32 { if status & 0x7f != 0 { 128 + (status & 0x7f) } else { (status >> 8) & 0xff } }

pub fn find_in_path(cmd: &str) -> Option<String> {
    if cmd.contains('/') { return if crate::fs::exists(cmd) { Some(String::from(cmd)) } else { None }; }
    let path = crate::env::var("PATH").unwrap_or_else(|| String::from("/usr/local/sbin:/usr/local/bin:/usr/sbin:/sbin:/usr/bin:/bin"));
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

/// fork + exec with standard input closed off and the output going to `log`
/// (created for its owner only, or appended to). `err`: standard error too;
/// otherwise it is discarded.
pub fn spawn_logged(path: &str, argv: &[&str], env: &[String], log: &str, err: bool) -> Result<i32, i64> { spawn_fed(path, argv, env, log, err, None) }

/// `input`: a few lines for standard input, at most what a pipe holds (4 kB).
fn spawn_fed(path: &str, argv: &[&str], env: &[String], log: &str, err: bool, input: Option<&str>) -> Result<i32, i64> {
    crate::io::flush();
    let feed = match input {
        Some(t) => { let (r, w) = sys::pipe()?; let ok = crate::io::write_all(w, t.as_bytes()); sys::close(w); if !ok { sys::close(r); return Err(-5); } Some(r) }
        None => None,
    };
    let pid = sys::fork();
    if pid != 0 { if let Some(r) = feed { sys::close(r); } }
    if pid < 0 { return Err(pid); }
    if pid == 0 {
        let fd = sys::open(log, sys::O_WRONLY | sys::O_CREAT | sys::O_APPEND, 0o600);
        let null = sys::open("/dev/null", sys::O_RDWR, 0);
        if null >= 0 { sys::dup2(null as i32, 0); sys::dup2(null as i32, 2); }
        if let Some(r) = feed { sys::dup2(r, 0); }
        if fd >= 0 { sys::dup2(fd as i32, 1); if err { sys::dup2(fd as i32, 2); } }
        let r = sys::execve(path, argv, env);
        crate::eprintln!("{}: {}", argv.first().copied().unwrap_or(path), sys::strerror(r));
        sys::exit(127);
    }
    Ok(pid as i32)
}

fn collect(argv: &[&str], err: bool, input: Option<&str>) -> (i32, String) {
    let Some(path) = find_in_path(argv[0]) else { return (127, if err { alloc::format!("{}: command not found", argv[0]) } else { String::new() }) };
    let tmp = alloc::format!("/run/.out-{}-{}", sys::getpid(), sys::clock_monotonic_ms());
    // /run is not writable for everybody; /tmp is, but not a place to trust as root
    let tmp = if sys::geteuid() == 0 { tmp } else { tmp.replace("/run/", "/tmp/") };
    sys::unlink(&tmp);
    let code = match spawn_fed(&path, argv, &crate::env::vars(), &tmp, err, input) { Ok(pid) => wait(pid), Err(_) => 126 };
    let out = crate::fs::read_to_string(&tmp).unwrap_or_default();
    sys::unlink(&tmp);
    (code, out)
}

/// Run a command and collect its standard output (stderr is discarded).
pub fn output(argv: &[&str]) -> (i32, String) { collect(argv, false, None) }
/// The same with what it prints on standard error.
pub fn output_all(argv: &[&str]) -> (i32, String) { collect(argv, true, None) }
/// `output_all` with something on standard input: secrets do not belong into argv.
pub fn output_fed(argv: &[&str], input: &str) -> (i32, String) { collect(argv, true, Some(input)) }

/// Run a command line synchronously, returning its exit code.
pub fn run(argv: &[&str]) -> i32 {
    let Some(path) = find_in_path(argv[0]) else { return 127 };
    match spawn(&path, argv, &crate::env::vars()) { Ok(pid) => wait(pid), Err(_) => 126 }
}

pub fn args_of(v: &[String]) -> Vec<&str> { v.iter().map(|s| s.as_str()).collect() }
