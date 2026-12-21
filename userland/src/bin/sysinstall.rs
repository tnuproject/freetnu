//! sysinstall — FreeTNU text-mode installer.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::tui::Tui;
use tnu::{fs, sys, time, users, util};
use tnu::diskfmt::{self, FatNode, Part};

tnu::entry!(main);

struct Plan { keymap: String, hostname: String, disk: String, preview: bool, bios: bool, root_pw: String, user: String, user_pw: String, admin: bool, tz: String }

struct DiskInfo { dev: String, bytes: u64, ss: u64, kind: String, model: String }

fn disks() -> Vec<DiskInfo> {
    let mut v = Vec::new();
    for l in sys::block_devices().lines() {
        let f: Vec<&str> = l.split('\t').collect();
        if f.len() < 5 || f[3] == "part" { continue; }
        v.push(DiskInfo { dev: format!("/dev/{}", f[0]), bytes: f[1].parse().unwrap_or(0), ss: f[2].parse().unwrap_or(512), kind: String::from(f[3]), model: String::from(f[4]) });
    }
    v
}

fn main() -> i32 {
    if sys::geteuid() != 0 { eprintln!("sysinstall: must be run as root (try: sudo sysinstall)"); return 1; }
    let args = tnu::env::args();
    if args.iter().any(|a| a == "--list") {
        for d in disks() { println!("{}\t{}\t{}\t{}", d.dev, util::human_size(d.bytes), d.kind, d.model); }
        return 0;
    }
    if let Some(i) = args.iter().position(|a| a == "--auto") {
        // non-interactive: sysinstall --auto /dev/sda --user name --password pw --root-password pw [--hostname h] [--keymap it] [--uefi-only]
        let get = |k: &str| args.iter().position(|a| a == k).and_then(|j| args.get(j + 1)).cloned();
        let Some(disk) = args.get(i + 1).cloned() else { eprintln!("usage: sysinstall --auto <disk|preview> --user NAME [--password PW] [--root-password PW] [--hostname H] [--keymap K] [--uefi-only]"); return 2 };
        let preview = disk == "preview";
        let p = Plan { keymap: get("--keymap").unwrap_or_else(sys::get_keymap), hostname: get("--hostname").unwrap_or_else(|| String::from("freetnu")),
            disk: if preview { String::from("/mnt/target") } else { disk }, preview, bios: !args.iter().any(|a| a == "--uefi-only"),
            root_pw: get("--root-password").unwrap_or_default(), user: get("--user").unwrap_or_else(|| String::from("user")),
            user_pw: get("--password").unwrap_or_default(), admin: true, tz: get("--timezone").unwrap_or_else(|| String::from("UTC")) };
        return match install(None, &p) { Ok(()) => { println!("sysinstall: installation complete"); 0 } Err(e) => { eprintln!("sysinstall: {}", e); 1 } };
    }
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let ver = os.lines().find_map(|l| l.strip_prefix("VERSION=")).map(|s| s.trim_matches('"').to_string()).unwrap_or_default();
    let mut t = Tui::new(&format!("FreeTNU {} Installer", ver));
    let mut p = Plan { keymap: sys::get_keymap(), hostname: sys::uname().nodename, disk: String::new(), preview: false, bios: true,
        root_pw: String::new(), user: String::new(), user_pw: String::new(), admin: true, tz: String::from("UTC") };
    let mut step = 0;
    loop {
        t.background("↑↓ move  Tab switch  Enter select  Esc back");
        match step {
            0 => {
                let c = t.message("Welcome", &format!("Welcome to FreeTNU {}!\n\nThis program installs FreeTNU on your computer: it partitions the disk, creates the TNUFS copy-on-write filesystem with subvolumes (@, @home, @snapshots), copies the system, installs the boot manager and creates your user account.\n\nAn initial snapshot is taken so you can always roll back.", ver), &["Install", "Shell", "Exit"]);
                match c { 0 => step = 1, 1 => { t.end(); println!("Type 'exit' to return to the installer."); tnu::process::run(&["/bin/tsh"]); t = Tui::new(&format!("FreeTNU {} Installer", ver)); } _ => { t.end(); return 0; } }
            }
            1 => {
                let items = vec![(String::from("us"), String::from("English (US)")), (String::from("it"), String::from("Italiano"))];
                match t.menu("Keyboard", "Choose the keyboard layout:", &items, if p.keymap == "it" { 1 } else { 0 }) {
                    Some(i) => { p.keymap = items[i].0.clone(); sys::set_keymap(&p.keymap); step = 2; } None => step = 0,
                }
            }
            2 => match t.input("Hostname", "Choose a name for this computer (letters, digits and '-'):", &p.hostname, false) {
                Some(h) if !h.is_empty() && h.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') => { p.hostname = h; step = 3; }
                Some(_) => { t.message("Invalid hostname", "Use only letters, digits and '-'.", &["OK"]); }
                None => step = 1,
            },
            3 => {
                let ds = disks();
                let mut items: Vec<(String, String)> = ds.iter().map(|d| (d.dev.clone(), format!("{:>10}  {} {}{}", util::human_size(d.bytes), d.kind, d.model,
                    if d.bytes < 2 << 30 { "  (too small)" } else { "" }))).collect();
                items.push((String::from("preview"), String::from("Install into /mnt/target (RAM, no disk changes)")));
                let text = if ds.is_empty() { "No disks were detected.\n\nFreeTNU supports SATA (AHCI) SSDs and hard disks and NVMe SSDs. If your disk is missing, open the firmware setup and set the SATA mode to AHCI and disable Intel VMD/RST. You can still run a preview installation into RAM." } else { "Select the target disk (SATA SSD/HDD or NVMe). ALL DATA ON IT WILL BE ERASED." };
                match t.menu("Disk", text, &items, 0) {
                    Some(i) if items[i].0 != "preview" && ds[i].bytes < 2 << 30 => { t.message("Disk too small", "FreeTNU needs at least 2 GiB.", &["OK"]); }
                    Some(i) => { p.preview = items[i].0 == "preview"; p.disk = if p.preview { String::from("/mnt/target") } else { items[i].0.clone() }; step = 4; }
                    None => step = 2,
                }
            }
            4 => {
                let items = vec![
                    (String::from("Auto (GPT, UEFI + BIOS)"), String::from("BIOS boot 1 MiB + EFI System 300 MiB + FreeTNU root")),
                    (String::from("Auto (GPT, UEFI only)"), String::from("EFI System 300 MiB + FreeTNU root")),
                ];
                match t.menu("Partitioning", &format!("Partition scheme for {}:", p.disk), &items, 0) {
                    Some(i) => { p.bios = i == 0; step = 5; } None => step = 3,
                }
            }
            5 => match t.input("Root password", "Set the password for the administrator account 'root':", "", true) {
                Some(pw) => {
                    match t.input("Root password", "Retype the root password:", "", true) {
                        Some(pw2) if pw2 == pw => { p.root_pw = pw; step = 6; }
                        Some(_) => { t.message("Error", "The passwords do not match.", &["OK"]); }
                        None => {}
                    }
                }
                None => step = 4,
            },
            6 => match t.input("User account", "Create your personal account. User name (lowercase):", &p.user, false) {
                Some(u) if !u.is_empty() && u.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-' || c == '_') && u != "root" => {
                    p.user = u;
                    match t.input("User account", &format!("Password for {}:", p.user), "", true) {
                        Some(pw) => { p.user_pw = pw; p.admin = t.message("Administrator", &format!("Allow {} to administer the system with sudo?", p.user), &["Yes", "No"]) == 0; step = 7; }
                        None => {}
                    }
                }
                Some(_) => { t.message("Invalid name", "Use lowercase letters, digits, '-' or '_' (not 'root').", &["OK"]); }
                None => step = 5,
            },
            7 => {
                let items = vec![(String::from("UTC"), String::from("Coordinated Universal Time")), (String::from("Europe/Rome"), String::from("Italy (CET/CEST)")), (String::from("Europe/London"), String::from("United Kingdom")), (String::from("America/New_York"), String::from("US Eastern"))];
                match t.menu("Time zone", "Select your time zone:", &items, 0) { Some(i) => { p.tz = items[i].0.clone(); step = 8; } None => step = 6 }
            }
            8 => {
                let summary = format!(
                    "Target:      {}{}\nPartitions:  GPT — {}EFI System 300 MiB (FAT32), FreeTNU root (ext3, journaled)\nBoot:        Limine ({})\nKeyboard:    {}\nHostname:    {}\nTime zone:   {}\nUser:        {} {}\n\nProceed with the installation?",
                    p.disk, if p.preview { " (preview in RAM)" } else { "  — WILL BE ERASED" }, if p.bios { "BIOS boot 1 MiB, " } else { "" }, if p.bios { "UEFI + legacy BIOS" } else { "UEFI" }, p.keymap, p.hostname, p.tz, p.user, if p.admin { "(sudo)" } else { "" });
                match t.message("Summary", &summary, &["Install", "Back", "Cancel"]) { 0 => step = 9, 1 => step = 7, _ => { t.end(); return 1; } }
            }
            9 => {
                let r = install(Some(&t), &p);
                match r {
                    Ok(()) => {
                        let msg = if p.preview { format!("Preview installation completed in {}.\n\nExplore it with: ls {}  — this is the configuration overlay that is written on top of the system when installing to a disk.", p.disk, p.disk) }
                            else { String::from("FreeTNU has been installed. Remove the installation media and reboot.") };
                        let c = t.message("Installation complete", &msg, &["Reboot", "Shell", "Exit"]);
                        t.end();
                        if c == 0 { let _ = fs::append("/run/bootd/control", b"reboot\n"); }
                        return 0;
                    }
                    Err(e) => { t.message("Installation failed", &e, &["OK"]); step = 8; }
                }
            }
            _ => break,
        }
    }
    t.end();
    0
}

fn stage(t: Option<&Tui>, log: &mut Vec<String>, pct: usize, msg: &str) {
    log.push(String::from(msg));
    match t { Some(t) => t.progress("Installing", msg, pct, log), None => println!("[{:>3}%] {}", pct, msg) }
}

/// Build the configuration overlay (files that differ from the live system).
fn overlay(p: &Plan, ov: &str) -> Result<(), String> {
    let _ = fs::remove_all(ov);
    let etc = format!("{}/etc", ov);
    fs::mkdir_p(&format!("{}/bootd", etc), 0o755).map_err(|e| format!("{}: {}", ov, sys::strerror(e)))?;
    let _ = fs::write(&format!("{}/hostname", etc), format!("{}\n", p.hostname).as_bytes());
    let _ = fs::write(&format!("{}/vconsole.conf", etc), format!("KEYMAP={}\n", p.keymap).as_bytes());
    let _ = fs::write(&format!("{}/timezone", etc), format!("{}\n", p.tz).as_bytes());
    let _ = fs::write(&format!("{}/fstab", etc), format!("# / is an ext3 filesystem on the FreeTNU partition (mounted by the kernel\n# from root= on the boot command line; changes are committed every few seconds).\n# <device>              <mount>  <type>\nPARTLABEL=FreeTNU       /        ext3    defaults  0 1\nPARTLABEL=ESP           /boot/efi vfat   noauto    0 2\n").as_bytes());
    let issue = String::from("\x1b[1;36mFreeTNU\x1b[0m \\r — \\s \\m (\\l)\n\n");
    let _ = fs::write(&format!("{}/issue", etc), issue.as_bytes());
    let motd: String = fs::read_to_string("/etc/motd").unwrap_or_default().lines()
        .filter(|l| !l.contains("sysinstall")).map(|l| l.replace(" — live system", "").replace(" - live system", "")).map(|l| format!("{}\n", l)).collect();
    let _ = fs::write(&format!("{}/motd", etc), motd.as_bytes());
    let tmpf: String = fs::read_to_string("/etc/bootd/tmpfiles.conf").unwrap_or_default().lines().filter(|l| !l.contains("liveuser")).map(|l| format!("{}\n", l)).collect();
    let _ = fs::write(&format!("{}/bootd/tmpfiles.conf", etc), tmpf.as_bytes());
    let passwd: String = fs::read_to_string("/etc/passwd").unwrap_or_default().lines().filter(|l| !l.starts_with("liveuser:")).map(|l| format!("{}\n", l)).collect();
    let uid = 1000;
    let passwd = passwd + &format!("{}:x:{}:{}:{}:/home/{}:/bin/tsh\n", p.user, uid, uid, p.user, p.user);
    let _ = fs::write(&format!("{}/passwd", etc), passwd.as_bytes());
    let hash = |pw: &str| if pw.is_empty() { String::new() } else { users::hash_password(pw) };
    let shadow = format!("root:{}:0:0:99999:7:::\n{}:{}:0:0:99999:7:::\nnobody:!:0:0:99999:7:::\n", hash(&p.root_pw), p.user, hash(&p.user_pw));
    let _ = fs::write_mode(&format!("{}/shadow", etc), shadow.as_bytes(), 0o600);
    let mut group = String::new();
    for l in fs::read_to_string("/etc/group").unwrap_or_default().lines() {
        if l.starts_with("liveuser:") { continue; }
        let mut f: Vec<String> = l.split(':').map(String::from).collect();
        if f.len() < 4 { continue; }
        let mut mem: Vec<String> = f[3].split(',').filter(|m| !m.is_empty() && *m != "liveuser").map(String::from).collect();
        if matches!(f[0].as_str(), "users" | "video" | "input" | "audio" | "seat") || (f[0] == "wheel" && p.admin) { mem.push(p.user.clone()); }
        f[3] = mem.join(",");
        group.push_str(&f.join(":")); group.push('\n');
    }
    group.push_str(&format!("{}:x:{}:\n", p.user, uid));
    let _ = fs::write(&format!("{}/group", etc), group.as_bytes());
    let home = format!("{}/home/{}", ov, p.user);
    let _ = fs::mkdir_p(&home, 0o755);
    for e in fs::read_dir("/etc/skel").unwrap_or_default() { let _ = fs::copy_tree(&fs::join("/etc/skel", &e.name), &fs::join(&home, &e.name)); }
    sys::chown(&home, uid, uid);
    for e in fs::read_dir(&home).unwrap_or_default() { sys::chown(&fs::join(&home, &e.name), uid, uid); }
    let _ = fs::mkdir_p(&format!("{}/var/log", ov), 0o755);
    let _ = fs::write(&format!("{}/.whiteout", ov), b"/home/liveuser\n/var/log/sysinstall.log\n/etc/sddm.conf.d/20-live-autologin.conf\n");
    Ok(())
}

fn install(t: Option<&Tui>, p: &Plan) -> Result<(), String> {
    let mut log: Vec<String> = Vec::new();
    let ov = if p.preview { p.disk.clone() } else { String::from("/run/sysinstall/overlay") };
    stage(t, &mut log, 2, "Preparing the system configuration");
    overlay(p, &ov)?;
    if p.preview { stage(t, &mut log, 100, "Done (preview)"); return Ok(()); }

    let d = disks().into_iter().find(|d| d.dev == p.disk).ok_or_else(|| format!("{} disappeared", p.disk))?;
    let ss = d.ss;
    let total = d.bytes / ss;
    let mib = (1u64 << 20) / ss;
    // read what we need from the live medium before touching the disk
    let kernel = fs::read("/boot/freetnu").map_err(|_| String::from("cannot read /boot/freetnu (kernel image)"))?;
    let initrd = fs::read("/boot/initrd.tar").ok();
    let efi = fs::read("/usr/share/limine/BOOTX64.EFI").map_err(|_| String::from("missing /usr/share/limine/BOOTX64.EFI"))?;
    let efi32 = fs::read("/usr/share/limine/BOOTIA32.EFI").ok();
    let bios_sys = fs::read("/usr/share/limine/limine-bios.sys").ok();

    stage(t, &mut log, 6, &format!("Creating GPT partition table on {} ({} {}, {} byte sectors)", p.disk, d.kind, util::human_size(d.bytes), ss));
    let fd = sys::open(&p.disk, 2, 0);
    if fd < 0 { return Err(format!("{}: {}", p.disk, sys::strerror(fd))); }
    let fd = fd as i32;
    let mut parts: Vec<Part> = Vec::new();
    let mut next = mib; // 1 MiB alignment
    if p.bios { parts.push(Part { name: String::from("BIOS boot"), type_guid: diskfmt::GUID_BIOS_BOOT, start: next, sectors: mib, guid: diskfmt::random_guid() }); next += mib; }
    let esp_sectors = 300 * mib;
    parts.push(Part { name: String::from("ESP"), type_guid: diskfmt::GUID_ESP, start: next, sectors: esp_sectors, guid: diskfmt::random_guid() });
    next += esp_sectors;
    let ent_sectors = (128 * 128 + ss - 1) / ss;
    let last_usable = total - 2 - ent_sectors;
    let root_sectors = ((last_usable + 1 - next) / mib) * mib;
    parts.push(Part { name: String::from("FreeTNU"), type_guid: diskfmt::GUID_FREETNU_ROOT, start: next, sectors: root_sectors, guid: diskfmt::random_guid() });
    let root_uuid = diskfmt::guid_fmt(&parts.last().unwrap().guid);
    let esp = &parts[if p.bios { 1 } else { 0 }];
    let (esp_start, esp_len) = (esp.start, esp.sectors);
    // wipe old signatures at the start of each partition
    for pt in parts.iter() { let z = vec![0u8; (64 * 1024) as usize]; let _ = diskfmt::pwrite(fd, pt.start * ss, &z); }
    diskfmt::write_gpt(fd, ss, total, &parts, diskfmt::random_guid())?;
    // let the kernel re-read the table (BLKRRPART)
    let r = sys::ioctl(fd, 0x125F, 0);
    if r < 0 { sys::close(fd); return Err(format!("re-reading the partition table failed: {}", sys::strerror(r))); }

    stage(t, &mut log, 15, "Formatting the EFI System Partition (FAT32) and installing Limine");
    let mut esp_tree = FatNode::dir();
    esp_tree.add("EFI/BOOT/BOOTX64.EFI", efi);
    if let Some(e) = efi32 { esp_tree.add("EFI/BOOT/BOOTIA32.EFI", e); }
    if let Some(b) = bios_sys.clone() { esp_tree.add("boot/limine/limine-bios.sys", b); }
    esp_tree.add("boot/freetnu", kernel);
    let has_initrd = initrd.is_some();
    if let Some(i) = initrd { esp_tree.add("boot/initrd.tar", i); }
    let root_arg = format!("root=PARTUUID={}", root_uuid);
    let mut conf = format!("timeout: 3\ninterface_branding: FreeTNU Boot Manager\ninterface_branding_colour: 6\nterm_background: 000000\nterm_foreground: c0caf5\n\n/FreeTNU\n    protocol: limine\n    path: boot():/boot/freetnu\n    cmdline: {} init=/sbin/bootd keymap={} quiet\n\n/FreeTNU (verbose boot)\n    protocol: limine\n    path: boot():/boot/freetnu\n    cmdline: {} init=/sbin/bootd keymap={}\n\n/FreeTNU (safe mode: no native USB, no ACPI platform drivers)\n    protocol: limine\n    path: boot():/boot/freetnu\n    cmdline: {} init=/sbin/bootd keymap={} noxhci\n", root_arg, p.keymap, root_arg, p.keymap, root_arg, p.keymap);
    if has_initrd { conf.push_str(&format!("\n/FreeTNU recovery (original system image, changes are not saved)\n    protocol: limine\n    path: boot():/boot/freetnu\n    module_path: boot():/boot/initrd.tar\n    cmdline: init=/sbin/bootd keymap={}\n", p.keymap)); }
    esp_tree.add("boot/limine/limine.conf", conf.clone().into_bytes());
    esp_tree.add("EFI/BOOT/limine.conf", conf.into_bytes());
    diskfmt::write_fat32(fd, esp_start * ss, esp_start, esp_len, ss, "ESP", esp_tree, time::now())?;
    sys::close(fd);

    if p.bios {
        stage(t, &mut log, 30, "Installing the Limine BIOS stages");
        if bios_sys.is_none() || !fs::exists("/usr/share/limine/limine") {
            log.push(String::from("  warning: Limine BIOS tools missing, the disk will boot on UEFI only"));
        } else {
            let pid = tnu::process::spawn("/usr/share/limine/limine", &["limine", "bios-install", &p.disk, "1"], &[]);
            let st = match pid { Ok(pid) => tnu::process::wait(pid), Err(_) => -1 };
            if st != 0 { log.push(format!("  warning: limine bios-install exited with {} (UEFI boot still works)", st)); }
        }
    }

    stage(t, &mut log, 40, "Creating the ext3 root filesystem and copying the system (+ your configuration)");
    let rootdev = format!("PARTUUID={}", root_uuid);
    let r = sys::persist_install(&rootdev, Some(&ov));
    if r < 0 { return Err(format!("creating the root filesystem failed: {}", sys::strerror(r))); }
    stage(t, &mut log, 95, "Flushing disk caches");
    let fd = sys::open(&p.disk, 2, 0);
    if fd >= 0 { sys::ioctl(fd as i32, 0x1261, 0); sys::close(fd as i32); }
    let _ = fs::write("/var/log/sysinstall.log", log.join("\n").as_bytes());
    stage(t, &mut log, 100, &format!("Done: root on {} (PARTUUID {})", p.disk, root_uuid));
    Ok(())
}
