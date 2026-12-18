//! tnusnap — snapshots, rollback and backups of the FreeTNU system.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{env, snap, time, util};

tnu::entry!(main);

fn usage() -> i32 {
    println!("Usage: tnusnap <command>\n");
    println!("  list                       list snapshots");
    println!("  create [name] [-d desc]    take a snapshot of the system");
    println!("  rollback <id>              restore the system to snapshot <id>");
    println!("  delete <id>                delete a snapshot");
    println!("  backup <file.tar>          write a backup archive (etc, home, root, Applications, var)");
    println!("  restore <file.tar>         restore a backup archive");
    0
}

fn main() -> i32 {
    let a = env::args();
    let Some(cmd) = a.get(1) else { return usage() };
    match cmd.as_str() {
        "list" | "ls" => {
            let l = snap::list();
            if l.is_empty() { println!("No snapshots. Create one with: tnusnap create"); return 0; }
            println!("\x1b[1m{:>4}  {:<20} {:<12} {:<19} {:>8}  {}\x1b[0m", "ID", "NAME", "TYPE", "DATE", "SIZE", "DESCRIPTION");
            for s in l { println!("{:>4}  {:<20} {:<12} {:<19} {:>8}  {}", s.id, s.name, s.kind, time::format_iso(s.date), util::human_size(s.bytes), s.desc); }
            0
        }
        "create" => {
            let mut name = format!("snap-{}", time::format_iso(time::now()).replace(' ', "_").replace(':', ""));
            let mut desc = String::from("manual snapshot");
            let mut i = 2;
            while i < a.len() { if a[i] == "-d" { desc = a.get(i + 1).cloned().unwrap_or_default(); i += 1; } else { name = a[i].clone(); } i += 1; }
            print!("Creating snapshot '{}' ", name);
            match snap::create(&name, "manual", &desc, |_| { print!("."); tnu::io::flush(); }) {
                Ok(s) => { println!(" done\nSnapshot {} created ({}).", s.id, util::human_size(s.bytes)); 0 }
                Err(e) => { println!(); eprintln!("tnusnap: {}", e); 1 }
            }
        }
        "rollback" => {
            let Some(id) = a.get(2).and_then(|s| s.parse().ok()) else { eprintln!("tnusnap: rollback needs a snapshot id"); return 1 };
            println!("Rolling back to snapshot {} ...", id);
            match snap::rollback(id, |t| println!("  restoring {}", t)) {
                Ok(()) => { println!("Rollback complete. Restart services or reboot to apply everywhere."); 0 }
                Err(e) => { eprintln!("tnusnap: {}", e); 1 }
            }
        }
        "delete" | "rm" => {
            let Some(id) = a.get(2).and_then(|s| s.parse().ok()) else { eprintln!("tnusnap: delete needs a snapshot id"); return 1 };
            match snap::delete(id) { Ok(()) => { println!("Deleted snapshot {}.", id); 0 } Err(e) => { eprintln!("tnusnap: {}", e); 1 } }
        }
        "backup" => {
            let dest = a.get(2).cloned().unwrap_or_else(|| format!("/tmp/freetnu-backup-{}.tar", time::now()));
            match snap::backup(&dest) { Ok(n) => { println!("Backup written to {} ({}).", dest, util::human_size(n)); 0 } Err(e) => { eprintln!("tnusnap: {}", e); 1 } }
        }
        "restore" => {
            let Some(src) = a.get(2) else { eprintln!("tnusnap: restore needs an archive"); return 1 };
            match snap::restore_backup(src) { Ok(n) => { println!("Restored {} entries from {}.", n, src); 0 } Err(e) => { eprintln!("tnusnap: {}", e); 1 } }
        }
        _ => usage(),
    }
}
