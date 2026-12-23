//! binfmt_misc: files of other formats that a program can run, by their first
//! bytes or by the ending of their name (package files, AppImages).
//!
//! /proc/sys/fs/binfmt_misc as on Linux: a rule `:name:M:offset:magic:mask:
//! interpreter:flags` or `:name:E::ending::interpreter:flags` goes to
//! `register`; `status` and each rule's own file take 1 (on), 0 (off) and -1
//! (forget). The flags P and F are known (O and C, which hand the program an
//! open file or its rights, are refused).
use crate::fs::vfs::{self, Device, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use spin::Mutex;

const EINVAL: i64 = -22; const EPERM: i64 = -1; const EEXIST: i64 = -17; const ENOSPC: i64 = -28;
const CAP_SYS_ADMIN: u32 = 21;
const DIR: &str = "/proc/sys/fs/binfmt_misc";
/// attribute files: `register`, `status`, then one per rule
pub const FIRST_ID: u16 = 2110;
pub const LAST_ID: u16 = 2110 + 1 + MAX as u16;
const MAX: usize = 32;

#[derive(Clone)]
struct Rule { name: String, on: bool, ending: bool, offset: usize, magic: Vec<u8>, mask: Vec<u8>, interp: String, keep_argv0: bool, flags: String }
struct Table { on: bool, rules: [Option<Rule>; MAX] }
static TABLE: Mutex<Table> = Mutex::new(Table { on: true, rules: [const { None }; MAX] });

/// The interpreter for this file, and whether it wants the original argv[0] too.
pub fn find(path: &str, data: &[u8]) -> Option<(String, bool)> {
    let t = TABLE.lock();
    if !t.on { return None; }
    let end = path.rsplit('/').next().unwrap_or("").rsplit_once('.').map(|x| x.1);
    t.rules.iter().flatten().find(|r| r.on && if r.ending { end.is_some_and(|e| e.as_bytes() == r.magic) } else {
        data.get(r.offset..r.offset + r.magic.len()).is_some_and(|d| d.iter().zip(&r.magic).enumerate().all(|(i, (a, b))| (a ^ b) & r.mask.get(i).copied().unwrap_or(0xff) == 0))
    }).map(|r| (r.interp.clone(), r.keep_argv0))
}

/// `\xHH` and plain bytes.
fn bytes(s: &str) -> Option<Vec<u8>> {
    let (b, mut out, mut i) = (s.as_bytes(), Vec::new(), 0);
    while i < b.len() {
        if b[i] == b'\\' && b.get(i + 1) == Some(&b'x') { out.push(u8::from_str_radix(s.get(i + 2..i + 4)?, 16).ok()?); i += 4; } else { out.push(b[i]); i += 1; }
    }
    Some(out)
}

fn parse(s: &str) -> Option<Rule> {
    let sep = s.chars().next()?;
    let f: Vec<&str> = s[sep.len_utf8()..].split(sep).collect();
    let [name, kind, offset, magic, mask, interp, flags] = f[..] else { return None };
    let ending = match kind { "E" => true, "M" => false, _ => return None };
    let r = Rule { name: name.into(), on: true, ending, offset: if offset.is_empty() { 0 } else { offset.parse().ok()? }, magic: bytes(magic)?, mask: bytes(mask)?, interp: interp.into(), keep_argv0: flags.contains('P'), flags: flags.into() };
    let good = !name.is_empty() && name != "." && name != ".." && name != "register" && name != "status" && !name.contains('/') && interp.starts_with('/') && interp.len() < 256
        && !r.magic.is_empty() && !magic.contains('/') && r.offset + r.magic.len() <= 256 && (r.mask.is_empty() || r.mask.len() == r.magic.len()) && flags.chars().all(|c| c == 'P' || c == 'F');
    good.then_some(r)
}

pub fn attr_read(id: u16) -> String {
    let t = TABLE.lock();
    match (id - FIRST_ID) as usize {
        0 => String::new(),
        1 => String::from(if t.on { "enabled\n" } else { "disabled\n" }),
        n => {
            let Some(r) = &t.rules[n - 2] else { return String::new() };
            let hex = |b: &[u8]| b.iter().map(|x| format!("{:02x}", x)).collect::<String>();
            let what = if r.ending { format!("extension .{}\n", String::from_utf8_lossy(&r.magic)) } else { format!("offset {}\nmagic {}\n{}", r.offset, hex(&r.magic), if r.mask.is_empty() { String::new() } else { format!("mask {}\n", hex(&r.mask)) }) };
            format!("{}\ninterpreter {}\nflags: {}\n{}", if r.on { "enabled" } else { "disabled" }, r.interp, r.flags, what)
        }
    }
}

pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    // (rules hold for everybody: only for the administrator of the machine)
    if !crate::proc::cred::capable(CAP_SYS_ADMIN) { return EPERM; }
    let Ok(s) = core::str::from_utf8(data) else { return EINVAL };
    let s = s.trim_end_matches('\n');
    let done = data.len() as i64;
    let n = (id - FIRST_ID) as usize;
    if n == 0 {
        let Some(r) = parse(s) else { return EINVAL };
        let path = format!("{}/{}", DIR, r.name);
        let slot = {
            let mut t = TABLE.lock();
            if t.rules.iter().flatten().any(|x| x.name == r.name) { return EEXIST; }
            let Some(i) = t.rules.iter().position(|x| x.is_none()) else { return ENOSPC };
            t.rules[i] = Some(r);
            i
        };
        return match vfs::create(&path, Kind::Dev(Device::Attr(FIRST_ID + 2 + slot as u16)), 0o644, 0, 0) { Ok(_) => done, Err(e) => { TABLE.lock().rules[slot] = None; e } };
    }
    let gone: Vec<String> = {
        let mut t = TABLE.lock();
        match (n, s) {
            (1, "1") => { t.on = true; Vec::new() }
            (1, "0") => { t.on = false; Vec::new() }
            (1, "-1") => t.rules.iter_mut().filter_map(|r| r.take()).map(|r| r.name).collect(),
            (_, "1" | "0") if n > 1 => { if let Some(r) = &mut t.rules[n - 2] { r.on = s == "1"; } Vec::new() }
            (_, "-1") if n > 1 => t.rules[n - 2].take().map(|r| r.name).into_iter().collect(),
            _ => return EINVAL,
        }
    };
    for g in gone { let _ = vfs::unlink(&format!("{}/{}", DIR, g), false); }
    done
}

pub fn init_files() {
    let _ = vfs::mkdir_p(DIR, 0o755, 0, 0);
    let _ = vfs::create(&format!("{}/register", DIR), Kind::Dev(Device::Attr(FIRST_ID)), 0o200, 0, 0);
    let _ = vfs::create(&format!("{}/status", DIR), Kind::Dev(Device::Attr(FIRST_ID + 1)), 0o644, 0, 0);
}
