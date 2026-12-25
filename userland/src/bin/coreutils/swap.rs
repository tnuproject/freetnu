//! mkswap, swapon, swapoff, cryptdisks
use crate::files::Args;
use crate::mount::{device, lines};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec;
use alloc::vec::Vec;
use tnu::{eprintln, fs, println, sys, util};

macro_rules! args { ($($x:tt)*) => { match Args::parse($($x)*) { Ok(o) => o, Err(c) => return c } } }

/// /proc/swaps: name, kind, KiB, KiB in use, priority
fn areas() -> Vec<Vec<String>> {
    fs::read_to_string("/proc/swaps").unwrap_or_default().lines().skip(1).map(|l| l.split_whitespace().map(String::from).collect::<Vec<_>>()).filter(|w| w.len() >= 5).collect()
}
/// 512M, 4G, 1000 (bytes)
fn size_of(s: &str) -> Option<u64> {
    let s = s.trim_end_matches("iB").trim_end_matches('B');
    let (n, k) = match s.chars().last()? { 'k' | 'K' => (&s[..s.len() - 1], 10), 'm' | 'M' => (&s[..s.len() - 1], 20), 'g' | 'G' => (&s[..s.len() - 1], 30), 't' | 'T' => (&s[..s.len() - 1], 40), _ => (s, 0) };
    n.parse::<u64>().ok()?.checked_mul(1 << k)
}
fn write_all(fd: i32, mut b: &[u8]) -> Result<(), i64> {
    while !b.is_empty() { let n = sys::write(fd, b); if n <= 0 { return Err(if n == 0 { -28 } else { n as i64 }); } b = &b[n as usize..]; }
    Ok(())
}

pub fn mkswap(a: &[String]) -> i32 {
    let o = args!("mkswap", "[-f] [-L label] [-U uuid] device | file\n       mkswap -F [-s size] file       a new file (size with K, M, G; without: 1G)", a, "fFqL:U:s:p:", &[("force", 'f'), ("file", 'F'), ("label", 'L'), ("uuid", 'U'), ("size", 's'), ("pagesize", 'p'), ("quiet", 'q')]);
    let [path] = &o.rest[..] else { eprintln!("mkswap: one device or file is needed"); return 1; };
    if areas().iter().any(|w| w[0] == *path) || fs::read_to_string("/proc/mounts").unwrap_or_default().lines().any(|l| l.split_whitespace().next() == Some(path)) { eprintln!("mkswap: {}: in use", path); return 1; }
    let say = |e: i64| { eprintln!("mkswap: {}: {}", path, sys::strerror(e)); 1 };
    if o.has('F') {
        let size = match size_of(o.val('s').unwrap_or("1G")) { Some(n) if n >= 40960 => n / 4096 * 4096, _ => { eprintln!("mkswap: -s needs a size (at least 40K)"); return 1; } };
        if fs::exists(path) && !o.has('f') { eprintln!("mkswap: {}: exists already (-f writes over it)", path); return 1; }
        let f = match fs::File::create(path, 0o600) { Ok(f) => f, Err(e) => return say(e) };
        let _ = sys::chmod(path, 0o600);
        // (every block is really there: the kernel writes past the file system)
        let zero = vec![0u8; 1 << 20];
        let mut left = size;
        while left > 0 { let n = left.min(zero.len() as u64) as usize; if let Err(e) = write_all(f.fd, &zero[..n]) { drop(f); let _ = sys::unlink(path); return say(e); } left -= n as u64; }
    }
    let f = { let r = sys::open(path, sys::O_RDWR, 0); if r < 0 { return say(r as i64); } fs::File { fd: r as i32 } };
    let size = sys::lseek(f.fd, 0, 2);
    if size < 40960 { eprintln!("mkswap: {}: too small (at least 40 KiB)", path); return 1; }
    if let Some((_, t)) = crate::extra::probe(path).into_iter().find(|t| t.0 == "TYPE") {
        if t != "swap" && !o.has('f') { eprintln!("mkswap: {}: there is a {} on it; -f writes over it", path, t); return 1; }
    }
    let mut id = [0u8; 16];
    match o.val('U') {
        Some(u) => {
            let h: Vec<u32> = u.chars().filter(|c| *c != '-').filter_map(|c| c.to_digit(16)).collect();
            if h.len() != 32 { eprintln!("mkswap: {}: not a UUID", u); return 1; }
            for (i, c) in h.chunks(2).enumerate() { id[i] = (c[0] << 4 | c[1]) as u8; }
        }
        None => { if let Ok(r) = fs::File::open("/dev/urandom") { sys::read(r.fd, &mut id); } id[6] = id[6] & 0x0f | 0x40; id[8] = id[8] & 0x3f | 0x80; }
    }
    // the boot sector of a partition stays; the rest of the first page is ours
    let mut b = vec![0u8; 4096];
    let pages = (size as u64 / 4096).min(u32::MAX as u64);
    b[1024..1028].copy_from_slice(&1u32.to_le_bytes());
    b[1028..1032].copy_from_slice(&((pages - 1) as u32).to_le_bytes());
    b[1036..1052].copy_from_slice(&id);
    let l = o.val('L').unwrap_or("").as_bytes();
    let n = l.len().min(15);
    b[1052..1052 + n].copy_from_slice(&l[..n]);
    b[4086..].copy_from_slice(b"SWAPSPACE2");
    sys::lseek(f.fd, 0, 0);
    if let Err(e) = write_all(f.fd, &b) { return say(e); }
    let _ = sys::fsync(f.fd);
    if !o.has('q') {
        let h: String = id.iter().map(|x| format!("{:02x}", x)).collect();
        println!("{}: swap area of {}{}, UUID={}-{}-{}-{}-{}", path, util::human_size((pages - 1) * 4096), if n > 0 { format!(", LABEL={}", &o.val('L').unwrap_or("")[..n]) } else { String::new() }, &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..]);
    }
    0
}

fn call(nr: u64, path: &str, flags: u64) -> i64 { let c = sys::cstr(path); unsafe { sys::syscall3(nr, c.as_ptr() as u64, flags, 0) as i64 } }

fn why(e: i64, on: bool) -> String {
    match e { -22 if on => "no swap area (mkswap makes one), or a file with holes".to_string(), -22 => "not in use as swap".to_string(), -16 if on => "in use already".to_string(), -12 if !on => "there is not enough memory for what is in it".to_string(), e => sys::strerror(e).to_string() }
}

pub fn swapon(a: &[String]) -> i32 {
    let o = args!("swapon", "[-v] [-p priority] device | file ...\n       swapon -a              all of /etc/fstab\n       swapon [-s]            what is in use", a, "aesvp:o:L:U:\x01", &[("all", 'a'), ("ifexists", 'e'), ("summary", 's'), ("show", '\x01'), ("verbose", 'v'), ("priority", 'p'), ("options", 'o')]);
    let prio = |p: Option<&str>| p.and_then(|p| p.parse::<u64>().ok()).map_or(0, |p| 0x8000 | p.min(0x7fff));
    let mut list: Vec<(String, u64, bool)> = o.rest.iter().map(|s| (s.clone(), prio(o.val('p')), o.has('e'))).collect();
    for (c, t) in [('L', "LABEL"), ('U', "UUID")] { if let Some(v) = o.val(c) { list.push((format!("{}={}", t, v), prio(o.val('p')), o.has('e'))); } }
    if o.has('a') {
        for l in lines("/etc/fstab").into_iter().filter(|l| l.ty == "swap") {
            let w: Vec<&str> = l.opts.split(',').collect();
            if w.contains(&"noauto") { continue; }
            list.push((l.what.clone(), prio(w.iter().find_map(|x| x.strip_prefix("pri="))), o.has('e') || w.contains(&"nofail")));
        }
    } else if list.is_empty() {
        let l = areas();
        if o.has('s') { print_raw(); return 0; }
        if !l.is_empty() { println!("{:<24} {:<10} {:>8} {:>8} {:>5}", "NAME", "TYPE", "SIZE", "USED", "PRIO"); }
        for w in l { let k = |s: &str| util::human_size(s.parse::<u64>().unwrap_or(0) * 1024); println!("{:<24} {:<10} {:>8} {:>8} {:>5}", w[0], w[1], k(&w[2]), k(&w[3]), w[4]); }
        return 0;
    }
    let now = areas();
    let mut st = 0;
    for (s, flags, quiet) in list {
        let Some(d) = device(&s) else { if !quiet { eprintln!("swapon: {}: there is no such device", s); st = 1; } continue };
        if o.has('a') && now.iter().any(|w| w[0] == d) { continue; }
        if quiet && !fs::exists(&d) { continue; }
        let r = call(167, &d, flags);
        if r < 0 { eprintln!("swapon: {}: {}", d, why(r, true)); st = 1; } else if o.has('v') { println!("swapon: {}", d); }
    }
    st
}
fn print_raw() { tnu::print!("{}", fs::read_to_string("/proc/swaps").unwrap_or_default()); }

pub fn swapoff(a: &[String]) -> i32 {
    let o = args!("swapoff", "[-v] device | file ...\n       swapoff -a", a, "av", &[("all", 'a'), ("verbose", 'v')]);
    let mut list = o.rest.clone();
    if o.has('a') { list = areas().into_iter().map(|w| w[0].clone()).collect(); } else if list.is_empty() { eprintln!("swapoff: a device or file is needed"); return 1; }
    let mut st = 0;
    for s in list {
        let Some(d) = device(&s) else { eprintln!("swapoff: {}: there is no such device", s); st = 1; continue };
        let r = call(168, &d, 0);
        if r < 0 { eprintln!("swapoff: {}: {}", d, why(r, false)); st = 1; } else if o.has('v') { println!("swapoff: {}", d); }
    }
    st
}

/// /etc/crypttab (name, device, key file, options) and LVM's volumes. bootd
/// calls it with -b: then nothing is asked, and a volume that needs a
/// password waits for `cryptdisks start`.
pub fn cryptdisks(a: &[String]) -> i32 {
    const LVM: &str = "/sbin/vgchange";
    const SETUP: &str = "/sbin/cryptsetup";
    let o = args!("cryptdisks", "start [name ...]    open what /etc/crypttab names, and LVM's volumes\n       cryptdisks stop [name ...]", a, "b", &[("boot", 'b')]);
    let there = |n: &str| fs::exists(&format!("/dev/mapper/{}", n));
    let lvm = || if fs::exists(LVM) { tnu::process::run(&[LVM, "-q", "-q", "-ay"]) } else { 0 };
    let (what, names) = match o.rest.split_first() { Some((w, n)) if w == "start" || w == "stop" => (w.as_str(), n), _ => { eprintln!("usage: cryptdisks start | stop [name ...]"); return 1; } };
    let mut st = 0;
    let tab = fs::read_to_string("/etc/crypttab").unwrap_or_default();
    let list: Vec<Vec<&str>> = tab.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).filter(|w| w.len() >= 2 && !w[0].starts_with('#')).collect();
    for n in names { if !list.iter().any(|w| w[0] == n) { eprintln!("cryptdisks: {} is not in /etc/crypttab", n); st = 1; } }
    if what == "start" && lvm() != 0 { st = 1; }
    let mut opened = false;
    for w in &list {
        let (name, dev, key) = (w[0], w[1], w.get(2).copied().filter(|k| !matches!(*k, "none" | "-")));
        let opts: Vec<&str> = w.get(3).map_or(Vec::new(), |o| o.split(',').collect());
        if !names.is_empty() && !names.iter().any(|n| n == name) { continue; }
        if what == "stop" { if there(name) && tnu::process::run(&[SETUP, "close", name]) != 0 { st = 1; } continue; }
        if there(name) || names.is_empty() && opts.contains(&"noauto") { continue; }
        if o.has('b') && key.is_none() { println!("cryptdisks: {} needs its password: sudo cryptdisks start {}", name, name); continue; }
        if !fs::exists(SETUP) { eprintln!("cryptdisks: the package cryptsetup is not installed"); return 1; }
        let Some(d) = device(dev) else { if !opts.contains(&"nofail") { eprintln!("cryptdisks: {}: there is no device {}", name, dev); st = 1; } continue };
        let mut v: Vec<String> = [SETUP, "open"].iter().map(|s| s.to_string()).collect();
        if let Some(k) = key { v.push(format!("--key-file={}", k)); }
        let plain = opts.iter().any(|x| matches!(*x, "plain" | "swap"));
        if plain { v.push(String::from("--type=plain")); v.push(String::from("-q")); }
        for x in &opts {
            match x.split_once('=') {
                Some((k @ ("cipher" | "size" | "hash" | "offset" | "skip" | "sector-size" | "key-slot" | "header"), val)) => v.push(format!("--{}={}", if k == "size" { "key-size" } else { k }, val)),
                None if matches!(*x, "readonly" | "read-only") => v.push(String::from("--readonly")),
                _ => {}
            }
        }
        v.push(d); v.push(name.to_string());
        if tnu::process::run(&v.iter().map(|s| s.as_str()).collect::<Vec<_>>()) != 0 { eprintln!("cryptdisks: {} was not opened", name); st = 1; continue; }
        // new swap space each time (its key may be a random one)
        if opts.contains(&"swap") && mkswap(&["mkswap".to_string(), "-f".to_string(), format!("/dev/mapper/{}", name)]) != 0 { st = 1; }
        opened = true;
    }
    // (volumes of LVM in what was opened)
    if opened && lvm() != 0 { st = 1; }
    st
}
