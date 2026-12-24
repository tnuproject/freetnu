//! mount and umount, with /etc/fstab and names such as UUID= and LABEL=.
use crate::files::Args;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use tnu::{eprintln, fs, println, sys};

macro_rules! args { ($($x:tt)*) => { match Args::parse($($x)*) { Ok(o) => o, Err(c) => return c } } }

const RDONLY: u64 = 1;
const REMOUNT: u64 = 32;
const BIND: u64 = 4096;
const MOVE: u64 = 8192;
const REC: u64 = 16384;

/// Device, directory, type, options; and the fields of fstab for dump and pass
#[derive(Clone)]
pub struct Line { pub what: String, pub dir: String, pub ty: String, pub opts: String, pub pass: u32 }

pub fn lines(file: &str) -> Vec<Line> {
    let un = |s: &str| s.replace("\\040", " ").replace("\\011", "\t").replace("\\134", "\\");
    fs::read_to_string(file).unwrap_or_default().lines().map(|l| l.trim()).filter(|l| !l.is_empty() && !l.starts_with('#')).filter_map(|l| {
        let w: Vec<&str> = l.split_whitespace().collect();
        if w.len() < 3 { return None; }
        Some(Line { what: un(w[0]), dir: un(w[1]), ty: w[2].to_string(), opts: w.get(3).unwrap_or(&"defaults").to_string(), pass: w.get(5).and_then(|p| p.parse().ok()).unwrap_or(0) })
    }).collect()
}

/// Names and GUIDs of the GPT partitions of a disk: (number, name, GUID)
fn gpt(disk: &str) -> Vec<(u32, String, String)> {
    let Ok(f) = fs::File::open(disk) else { return Vec::new() };
    let read = |off: u64, n: usize| -> Vec<u8> { let mut b = vec![0u8; n]; sys::lseek(f.fd, off as i64, 0); let mut k = 0; while k < n { let r = sys::read(f.fd, &mut b[k..]); if r <= 0 { break; } k += r as usize; } b };
    for ss in [512u64, 4096] {
        let h = read(ss, 512);
        if &h[..8] != b"EFI PART" { continue; }
        let n = |o: usize, w: usize| h[o..o + w].iter().rev().fold(0u64, |v, c| v << 8 | *c as u64);
        let (lba, count, size) = (n(72, 8), n(80, 4).min(256) as usize, n(84, 4) as usize);
        if !(128..=4096).contains(&size) { return Vec::new(); }
        let t = read(lba * ss, (count * size).div_ceil(4096) * 4096);
        return t.chunks(size).take(count).enumerate().filter(|(_, e)| e.len() >= 128 && e[..16].iter().any(|b| *b != 0)).map(|(i, e)| {
            let name: String = char::decode_utf16(e[56..128].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0)).map(|c| c.unwrap_or('?')).collect();
            let g = &e[16..32]; let x = |r: &[u8]| r.iter().map(|b| format!("{:02x}", b)).collect::<String>(); let rev = |r: &[u8]| { let mut v = r.to_vec(); v.reverse(); x(&v) };
            (i as u32 + 1, name, format!("{}-{}-{}-{}-{}", rev(&g[..4]), rev(&g[4..6]), rev(&g[6..8]), x(&g[8..10]), x(&g[10..])))
        }).collect();
    }
    Vec::new()
}

/// The device a name of fstab stands for
pub fn device(s: &str) -> Option<String> {
    let Some((tag, v)) = s.split_once('=') else { return Some(s.to_string()) };
    let v = v.trim_matches('"');
    let devs: Vec<String> = fs::read_to_string("/proc/partitions").unwrap_or_default().lines().filter_map(|l| l.split_whitespace().nth(3)).filter(|n| *n != "name").map(|n| format!("/dev/{}", n)).collect();
    match tag {
        "UUID" | "LABEL" => devs.into_iter().find(|d| crate::extra::probe(d).iter().any(|t| t.0 == tag && (t.1 == v || (tag == "UUID" && t.1.eq_ignore_ascii_case(v))))),
        "PARTLABEL" | "PARTUUID" => {
            for d in &devs { for (n, name, id) in gpt(d) { if if tag == "PARTLABEL" { name == v } else { id.eq_ignore_ascii_case(v) } { return Some(format!("{}{}{}", d, if d.ends_with(|c: char| c.is_ascii_digit()) { "p" } else { "" }, n)); } } }
            None
        }
        _ => Some(s.to_string()),
    }
}

/// Options in words -> mount(2) flags, and what is left for the file system
fn flags(opts: &str) -> (u64, String) {
    let (mut f, mut data) = (0, Vec::new());
    for o in opts.split(',').filter(|o| !o.is_empty()) {
        match o {
            "ro" => f |= RDONLY, "rw" => f &= !RDONLY, "nosuid" => f |= 2, "suid" => f &= !2, "nodev" => f |= 4, "dev" => f &= !4, "noexec" => f |= 8, "exec" => f &= !8, "sync" => f |= 16, "async" => f &= !16,
            "remount" => f |= REMOUNT, "bind" => f |= BIND, "rbind" => f |= BIND | REC, "move" => f |= MOVE, "noatime" => f |= 1024, "nodiratime" => f |= 2048, "relatime" => f |= 1 << 21, "strictatime" => f |= 1 << 24,
            "private" => f |= 1 << 18, "rprivate" => f |= 1 << 18 | REC, "slave" => f |= 1 << 19, "rslave" => f |= 1 << 19 | REC, "shared" => f |= 1 << 20, "rshared" => f |= 1 << 20 | REC, "unbindable" => f |= 1 << 17,
            "defaults" | "auto" | "noauto" | "user" | "nouser" | "users" | "owner" | "group" | "nofail" | "atime" | "diratime" | "loud" | "silent" | "_netdev" => {}
            _ if o.starts_with("x-") || o.starts_with("comment=") => {}
            _ => data.push(o),
        }
    }
    (f, data.join(","))
}

fn one(l: &Line, verbose: bool, fake: bool) -> i32 {
    let (f, data) = flags(&l.opts);
    let bad = |m: &str| { eprintln!("mount: {} on {}: {}", l.what, l.dir, m); 32 };
    let Some(dev) = device(&l.what) else { return bad("no such device") };
    if verbose { println!("mount: {} on {} type {} ({})", dev, l.dir, if l.ty.is_empty() { "auto" } else { &l.ty }, l.opts); }
    if fake { return 0; }
    let ty = if l.ty == "auto" || l.ty == "none" { "" } else { &l.ty };
    let mut r = sys::mount_data(&dev, &l.dir, ty, f, &data);
    // a write-protected disk: read-only, as asked for or not
    if r == -13 && f & (RDONLY | BIND | REMOUNT) == 0 { r = sys::mount_data(&dev, &l.dir, ty, f | RDONLY, &data); if r >= 0 { eprintln!("mount: {} is write-protected, mounted read-only", dev); } }
    if r < 0 {
        return bad(match r { -15 => "not a block device", -16 => "already mounted", -19 => "unknown file system type", -22 if f & (BIND | REMOUNT | MOVE) != 0 => "not a mount point, or not possible here", -22 => "wrong file system type, bad superblock, or not supported (see dmesg)", -2 if !fs::exists(&l.dir) => "the directory does not exist", _ => sys::strerror(r) });
    }
    // the kernel takes the options of a bind mount in a second step
    let more = f & (RDONLY | 2 | 4 | 8);
    if f & BIND != 0 && f & REMOUNT == 0 && more != 0 { let r = sys::mount_data("none", &l.dir, "", more | BIND | REMOUNT, ""); if r < 0 { return bad(sys::strerror(r)); } }
    0
}

fn mounted() -> Vec<Line> { lines("/proc/mounts") }
fn real(p: &str) -> String { crate::misc::resolve_as(p, 1).unwrap_or_else(|_| p.to_string()) }

pub fn mount(a: &[String]) -> i32 {
    let o = args!("mount", "[-t type] [-o options] [-r | -w] device directory\n       mount [-o options] device | directory     as /etc/fstab says\n       mount --bind | --rbind | --move directory directory\n       mount -a [-t type]                        all of /etc/fstab", a, "aBfhilLMnRrsvVwo:t:U:L:T:\x01\x02:\x03\x04\x05:", &[("all", 'a'), ("bind", 'B'), ("rbind", 'R'), ("move", 'M'), ("fake", 'f'), ("no-mtab", 'n'), ("options", 'o'), ("read-only", 'r'), ("read-write", 'w'), ("rw", 'w'), ("types", 't'), ("verbose", 'v'), ("uuid", 'U'), ("label", 'L'), ("fstab", 'T'), ("source", '\x02'), ("target", '\x05'),
        ("make-private", '\x01'), ("make-rprivate", '\x01'), ("make-slave", '\x01'), ("make-rslave", '\x01'), ("make-unbindable", '\x01'), ("make-shared", '\x03'), ("make-rshared", '\x03'), ("mkdir", '\x04')]);
    let tab = o.val('T').unwrap_or("/etc/fstab");
    let ty = o.val('t').unwrap_or("").to_string();
    let kind = |t: &str| { let (no, l) = ty.strip_prefix("no").filter(|_| !ty.starts_with("none")).map(|l| (true, l)).unwrap_or((false, &ty)); ty.is_empty() || l.split(',').any(|x| x == t) != no };
    let mut opts: Vec<String> = o.all('o').map(String::from).collect();
    for (c, n) in [('r', "ro"), ('w', "rw"), ('B', "bind"), ('R', "rbind"), ('M', "move"), ('\x01', "private"), ('\x03', "shared")] { if o.has(c) { opts.push(n.into()); } }
    let opts = opts.join(",");
    let (v, fake) = (o.has('v'), o.has('f'));
    if o.has('a') {
        let now = mounted(); let mut st = 0;
        let mut t: Vec<Line> = lines(tab).into_iter().filter(|l| l.ty != "swap" && l.dir.starts_with('/') && l.dir != "/" && !l.opts.split(',').any(|x| x == "noauto") && kind(&l.ty)).collect();
        t.sort_by_key(|l| l.dir.matches('/').count() * (l.dir != "/") as usize);
        for l in t {
            if now.iter().any(|m| m.dir == l.dir.trim_end_matches('/')) { continue; }
            if l.opts.split(',').any(|x| x == "nofail") && device(&l.what).is_none_or(|d| d.starts_with("/dev/") && !fs::exists(&d)) { continue; }
            if !fs::exists(&l.dir) { let _ = fs::mkdir_p(&l.dir, 0o755); }
            if one(&l, v, fake) != 0 { st = 64; }
        }
        return st;
    }
    let mut rest = o.rest.clone();
    if let Some(u) = o.val('U') { rest.insert(0, format!("UUID={}", u)); } if let Some(u) = o.val('L') { rest.insert(0, format!("LABEL={}", u)); }
    if let Some(u) = o.val('\x02') { rest.insert(0, u.to_string()); } if let Some(u) = o.val('\x05') { rest.push(u.to_string()); }
    match rest.len() {
        0 => { for m in mounted() { if kind(&m.ty) { println!("{} on {} type {} ({})", m.what, m.dir, m.ty, m.opts); } } 0 }
        1 => {
            let (f, _) = flags(&opts); let p = &rest[0];
            if f & (REMOUNT | 0xf << 17) != 0 {
                // what is mounted there keeps what is not mentioned
                let Some(m) = mounted().into_iter().rev().find(|m| m.dir == real(p) || m.what == *p) else { eprintln!("mount: {}: not mounted", p); return 32 };
                let old = if f & REMOUNT != 0 { m.opts.split(',').filter(|x| matches!(*x, "ro" | "nosuid" | "nodev" | "noexec")).collect::<Vec<_>>().join(",") } else { String::new() };
                return one(&Line { opts: format!("{},{}", old, opts), ty: String::new(), ..m }, v, fake);
            }
            let q = real(p);
            let Some(l) = lines(tab).into_iter().find(|l| l.what == *p || l.dir == *p || l.dir.trim_end_matches('/') == q || (q.starts_with("/dev/") && device(&l.what).as_deref() == Some(&q))) else { eprintln!("mount: {}: not in {}", p, tab); return 1 };
            one(&Line { opts: format!("{},{}", l.opts, opts), ..l }, v, fake)
        }
        2 => { if o.has('\x04') { let _ = fs::mkdir_p(&rest[1], 0o755); } one(&Line { what: rest[0].clone(), dir: rest[1].clone(), ty, opts: if opts.is_empty() { "defaults".into() } else { opts }, pass: 0 }, v, fake) }
        _ => { eprintln!("mount: a device and a directory are needed (mount --help)"); 1 }
    }
}

pub fn umount(a: &[String]) -> i32 {
    let o = args!("umount", "[-flqrRv] directory | device ...\n       umount -a [-t type]", a, "adfilnqrRvt:", &[("all", 'a'), ("force", 'f'), ("lazy", 'l'), ("recursive", 'R'), ("verbose", 'v'), ("types", 't'), ("quiet", 'q'), ("read-only", 'r'), ("no-mtab", 'n')]);
    let now = mounted();
    let mut dirs: Vec<String> = Vec::new(); let mut st = 0;
    if o.has('a') {
        dirs = now.iter().rev().filter(|m| m.dir != "/" && !["/proc", "/sys", "/dev", "/run"].iter().any(|d| m.dir == *d || m.dir.starts_with(&format!("{}/", d))) && o.val('t').is_none_or(|t| { let (no, l) = t.strip_prefix("no").filter(|_| !t.starts_with("none")).map(|l| (true, l)).unwrap_or((false, t)); l.split(',').any(|x| x == m.ty) != no })).map(|m| m.dir.clone()).collect();
    } else if o.rest.is_empty() { eprintln!("umount: a directory or device is needed"); return 1; }
    for p in &o.rest {
        let q = real(p);
        // the last one mounted is on top
        let Some(m) = now.iter().rev().find(|m| m.dir == q).or_else(|| now.iter().rev().find(|m| m.what == *p || m.what == q)) else { if !o.has('q') { eprintln!("umount: {}: {}", p, if fs::exists(p) || p.starts_with("/dev/") { "not mounted" } else { "no such file or directory" }); } st = 32; continue };
        if o.has('R') { let mut below: Vec<String> = now.iter().filter(|x| x.dir.starts_with(&format!("{}/", m.dir))).map(|x| x.dir.clone()).collect(); below.sort_by_key(|d| core::cmp::Reverse(d.len())); dirs.extend(below); }
        dirs.push(m.dir.clone());
    }
    for d in dirs {
        let c = sys::cstr(&d);
        let r = unsafe { sys::syscall3(166, c.as_ptr() as u64, o.has('f') as u64 | (o.has('l') as u64) << 1, 0) };
        // -r: what is in use stays, but nothing more is written
        if r == -16 && o.has('r') && sys::mount_data("none", &d, "", REMOUNT | RDONLY, "") >= 0 { eprintln!("umount: {}: in use, now read-only", d); continue; }
        if r < 0 { eprintln!("umount: {}: {}", d, match r { -16 => "in use (umount -l lets go of it as soon as it can)", -22 => "not mounted", _ => sys::strerror(r) }); st = 32; } else if o.has('v') { println!("umount: {} unmounted", d); }
    }
    st
}
