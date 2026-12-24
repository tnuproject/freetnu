//! rfkill — the switches of the radios (/dev/rfkill).
//!
//!   rfkill [list]                 which radios there are, and which are blocked
//!   rfkill block|unblock|toggle WHAT    an index, bluetooth, wlan or all
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::sys;
tnu::entry!(main);

const TYPES: [&str; 9] = ["all", "wlan", "bluetooth", "uwb", "wimax", "wwan", "gps", "fm", "nfc"];

fn main() -> i32 {
    let a: Vec<String> = tnu::env::args().into_iter().skip(1).collect();
    let cmd = a.first().map(|s| s.as_str()).unwrap_or("list");
    let set = matches!(cmd, "block" | "unblock" | "toggle");
    if !(set && a.len() == 2) && !(cmd == "list" && a.len() <= 1) { eprintln!("usage: rfkill [list | block WHAT | unblock WHAT | toggle WHAT]   (WHAT: an index, bluetooth, wlan, all)"); return 2; }
    let fd = sys::open("/dev/rfkill", if set { 2 } else { 0 } | 0o4000, 0) as i32;
    if fd < 0 { eprintln!("rfkill: /dev/rfkill: {}", if fd == -13 { "permission denied" } else { "cannot be opened" }); return 1; }
    let mut radios: Vec<[u8; 8]> = Vec::new();
    let mut e = [0u8; 8];
    while sys::read(fd, &mut e) == 8 { if e[5] == 0 { radios.push(e); } }
    if !set {
        println!("ID TYPE       SOFT      HARD");
        for r in &radios { println!("{:>2} {:<10} {:<9} {}", r[0], TYPES.get(r[4] as usize).unwrap_or(&"?"), if r[6] != 0 { "blocked" } else { "unblocked" }, if r[7] != 0 { "blocked" } else { "unblocked" }); }
        return 0;
    }
    let what = a[1].as_str();
    let kind = TYPES.iter().position(|t| *t == what || (*t == "wlan" && what == "wifi"));
    let mut n = 0;
    for r in &radios {
        if !(kind == Some(0) || kind == Some(r[4] as usize) || what.parse::<u8>().ok() == Some(r[0])) { continue; }
        let mut c = *r;
        c[5] = 2;
        c[6] = match cmd { "block" => 1, "unblock" => 0, _ => (r[6] == 0) as u8 };
        if sys::write(fd, &c) != 8 { eprintln!("rfkill: could not change radio {}", r[0]); return 1; }
        n += 1;
    }
    if n == 0 { eprintln!("rfkill: no such radio: {}", what); return 1; }
    0
}
