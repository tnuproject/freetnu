//! bootctl — control the bootd service manager.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{fs, sys};

tnu::entry!(main);

fn usage() -> i32 {
    println!("Usage: bootctl <command> [service]\n");
    println!("  list                 list all services");
    println!("  status [service]     show service status");
    println!("  start|stop|restart <service>");
    println!("  enable|disable <service>");
    println!("  poweroff|reboot|halt");
    0
}

fn send(cmd: &str) -> i32 {
    if sys::geteuid() != 0 { eprintln!("bootctl: {}: Permission denied (are you root?)", cmd); return 1; }
    match fs::append("/run/bootd/control", format!("{}\n", cmd).as_bytes()) {
        Ok(()) => 0,
        Err(e) => { eprintln!("bootctl: cannot reach bootd: {}", sys::strerror(e)); 1 }
    }
}

fn main() -> i32 {
    let args = tnu::env::args();
    let name = fs::basename(&args[0]).to_string();
    // poweroff / reboot / halt symlinks
    if matches!(name.as_str(), "poweroff" | "reboot" | "halt" | "shutdown") {
        let cmd = if name == "shutdown" { if args.iter().any(|a| a == "-r") { "reboot" } else { "poweroff" } } else { name.as_str() };
        return send(cmd);
    }
    let Some(cmd) = args.get(1) else { return usage() };
    match cmd.as_str() {
        "list" | "status" => {
            let st = fs::read_to_string("/run/bootd/status").unwrap_or_default();
            let filter = args.get(2);
            if filter.is_none() { println!("\x1b[1m{:<22} {:<10} {:>6} {:<9} {}\x1b[0m", "UNIT", "STATE", "PID", "ENABLED", "DESCRIPTION"); }
            for l in st.lines() {
                let f: Vec<&str> = l.split('\t').collect();
                if f.len() < 7 { continue; }
                if let Some(n) = filter { let n = n.trim_end_matches(".service"); if f[0] != n && f[0].split_once('-').map(|(p, r)| !p.bytes().all(|b| b.is_ascii_digit()) || r != n).unwrap_or(true) { continue; } }
                let color = match f[1] { "running" => "\x1b[32m", "failed" => "\x1b[31m", "exited" => "\x1b[36m", _ => "\x1b[90m" };
                if filter.is_some() {
                    println!("\x1b[1m● {}.service\x1b[0m - {}", f[0], f[6]);
                    println!("     Loaded: /etc/bootd/services/{}.service; {}", f[0], f[5]);
                    println!("     Active: {}{}\x1b[0m{}", color, f[1], if f[2] != "0" { format!(" (pid {})", f[2]) } else { String::new() });
                    println!("  Last exit: {}   Restarts: {}", f[4], f[3]);
                } else {
                    println!("{:<22} {}{:<10}\x1b[0m {:>6} {:<9} {}", f[0], color, f[1], if f[2] == "0" { "-" } else { f[2] }, f[5], f[6]);
                }
            }
            0
        }
        "start" | "stop" | "restart" | "enable" | "disable" => match args.get(2) {
            Some(s) => send(&format!("{} {}", cmd, s.trim_end_matches(".service"))),
            None => { eprintln!("bootctl: {} requires a service name", cmd); 1 }
        },
        "poweroff" | "reboot" | "halt" => send(cmd),
        "-h" | "--help" | "help" => usage(),
        _ => { eprintln!("bootctl: unknown command '{}'", cmd); 1 }
    }
}
