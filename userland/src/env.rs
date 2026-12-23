//! Arguments and environment.
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

static ARGS: Mutex<Vec<String>> = Mutex::new(Vec::new());
static ENV: Mutex<Vec<String>> = Mutex::new(Vec::new());

unsafe fn cs(p: *const u8) -> String {
    let mut n = 0; while *p.add(n) != 0 { n += 1; }
    String::from_utf8_lossy(core::slice::from_raw_parts(p, n)).into_owned()
}

pub(crate) unsafe fn init(argc: usize, argv: *const *const u8, envp: *const *const u8) {
    let mut a = Vec::with_capacity(argc);
    for i in 0..argc { a.push(cs(*argv.add(i))); }
    let mut e = Vec::new();
    let mut i = 0;
    while !(*envp.add(i)).is_null() { e.push(cs(*envp.add(i))); i += 1; }
    *ARGS.lock() = a;
    *ENV.lock() = e;
}

pub fn args() -> Vec<String> { ARGS.lock().clone() }
pub fn vars() -> Vec<String> { ENV.lock().clone() }
pub fn var(k: &str) -> Option<String> {
    ENV.lock().iter().find_map(|kv| kv.strip_prefix(k).and_then(|r| r.strip_prefix('=')).map(String::from))
}
pub fn set_var(k: &str, v: &str) {
    let mut e = ENV.lock();
    let entry = alloc::format!("{}={}", k, v);
    if let Some(x) = e.iter_mut().find(|kv| kv.split('=').next() == Some(k)) { *x = entry; } else { e.push(entry); }
}
pub fn remove_var(k: &str) { ENV.lock().retain(|kv| kv.split('=').next() != Some(k)); }

/// The language of the system (LANG= in /etc/locale.conf, written by the installers).
pub fn system_lang() -> String {
    crate::fs::read_to_string("/etc/locale.conf").unwrap_or_default().lines()
        .find_map(|l| l.trim().strip_prefix("LANG=")).map(|v| v.trim_matches(|c| c == '"' || c == '\'')).filter(|v| !v.is_empty())
        .map(String::from).unwrap_or_else(|| String::from("C.UTF-8"))
}
