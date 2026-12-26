//! The text menus. Every page reads its values from the configuration and
//! writes them back, so going back and forth loses nothing; the disk is not
//! touched before the last question.
use tnu::prelude::*;
use tnu::setup::{self, Kind, Pkgs, State};
use tnu::tui::{Check, Tui};
use tnu::{fs, net, process, sys, util};
use crate::config::{self, Config};
use crate::engine::{self, Out, Report};
use crate::system::{self, SSH};
use crate::{disks, locale, overlay};

enum Go { Next, Back, Stay, To(Page), Quit(i32) }
use Go::*;

#[derive(Clone, Copy, PartialEq)]
enum Page { Welcome, Profile, Language, Keyboard, Disk, Boot, Encrypt, Network, Hostname, Zone, User, Root, Ssh, Roles, Apps, Graphics, Firewall, Extras, Summary }

struct Ui { t: Tui, c: Config, live: State, pk: Pkgs, title: String, ver: String, lang_set: bool }

const FOOT: &str = "Up/Down move  Tab switch  Enter select  Esc back  Ctrl-C quit";
const FOOT_LIST: &str = "Up/Down move  Space choose  Enter confirm  Esc back  Ctrl-C quit";
const STICK: &str = "/run/sysinstall-usb";

fn pair(a: &str, b: &str) -> (String, String) { (String::from(a), String::from(b)) }

pub fn run() -> i32 {
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let ver = os.lines().find_map(|l| l.strip_prefix("VERSION=")).map(|s| s.trim_matches('"').to_string()).unwrap_or_default();
    let title = format!("FreeTNU {} Installer", ver);
    let live = State::current();
    let mut c = Config::new();
    c.profile = live.profile.clone();
    let host = sys::uname().nodename;
    if config::hostname(&host).is_ok() { c.hostname = host; }
    let mut u = Ui { t: Tui::new(&title), c, live, pk: Pkgs::load(), title, ver, lang_set: false };
    let (mut page, mut from_summary) = (Page::Welcome, false);
    let code = loop {
        u.t.background(FOOT);
        let go = u.show(page);
        if let Quit(c) = go { break c; }
        if core::mem::take(&mut u.t.cancel) {
            if u.msg("Quit", "Leave the installer? Nothing has been written to a disk.", &["Continue the installation", "Quit"]) == Some(1) { break 1; }
            u.t.cancel = false;
            continue;
        }
        // after the page: its answer may add or remove others
        let pages = u.pages();
        let i = pages.iter().position(|p| *p == page).unwrap_or(0);
        match go {
            Next | Back if from_summary => { page = Page::Summary; from_summary = false; }
            Next => page = pages[(i + 1).min(pages.len() - 1)],
            Back => page = pages[i.saturating_sub(1)],
            // one line of the summary is changed; everything else was answered
            To(p) => { from_summary = page == Page::Summary && p != Page::Summary; page = p; }
            Stay => {}
            Quit(c) => break c,
        }
    };
    u.t.end();
    code
}

impl Page {
    fn name(self) -> &'static str {
        use Page::*;
        match self {
            Welcome => "Start again", Profile => "System", Language => "Language", Keyboard => "Keyboard", Disk => "Disk", Boot => "Partitions and boot", Encrypt => "Encryption", Network => "Network", Hostname => "Host name",
            Zone => "Time zone", User => "User", Root => "root", Ssh => "Remote access (SSH)", Roles => "Server roles", Apps => "Applications", Graphics => "Graphics", Firewall => "Firewall", Extras => "Updates and extras", Summary => "Summary",
        }
    }
}

impl Ui {
    /// The pages of this flow: they depend on the medium and on what is installed.
    fn pages(&self) -> Vec<Page> {
        use Page::*;
        let mut v = vec![Welcome, Profile, Language, Keyboard, Disk];
        if !self.c.preview() { v.extend([Boot, Encrypt]); }
        v.extend([Network, Hostname, Zone, User, Root]);
        match self.c.profile.as_str() { "server" => v.extend([Ssh, Roles]), "desktop" => { v.push(Apps); if self.graphics_rows().len() > 1 { v.push(Graphics); } } _ => v.push(Ssh) }
        if config::has_firewall() { v.push(Firewall); }
        v.extend([Extras, Summary]);
        v
    }

    fn show(&mut self, p: Page) -> Go {
        match p {
            Page::Welcome => self.welcome(), Page::Profile => self.profile(), Page::Language => self.language(), Page::Keyboard => self.keyboard(),
            Page::Disk => self.disk(), Page::Boot => self.boot(), Page::Encrypt => self.encrypt(), Page::Network => self.network(), Page::Hostname => self.hostname(), Page::Zone => self.zone(),
            Page::User => self.user(), Page::Root => self.root(), Page::Ssh => self.ssh(), Page::Roles => self.roles(), Page::Apps => self.apps(),
            Page::Graphics => self.graphics(), Page::Firewall => self.firewall(), Page::Extras => self.extras(), Page::Summary => self.summary(),
        }
    }

    /// A message with one button, on a clean screen.
    fn say(&mut self, title: &str, text: &str) { self.msg(title, text, &["OK"]); }

    /// The button that was chosen; None for Esc.
    fn msg(&mut self, title: &str, text: &str, labels: &[&str]) -> Option<usize> {
        self.t.background(FOOT);
        let r = self.t.choose(title, text, labels);
        self.t.background(FOOT);
        r
    }

    fn roles_now(&self) -> Vec<String> { self.c.roles.clone().unwrap_or_else(|| system::default_roles(&self.c.profile, &self.live)) }
    fn has_ssh(&self) -> bool { self.roles_now().iter().any(|r| r == SSH) }

    fn welcome(&mut self) -> Go {
        let what = match self.live.profile.as_str() {
            "desktop" => "This medium installs the KDE Plasma desktop. There is a graphical installer too: \"Install FreeTNU\" on the desktop of the live system. Both do the same work.\n\n",
            "server" => "This medium installs a server: accounts, network, remote access, the services you choose and a firewall.\n\n",
            _ => "This medium installs a small text system, a server or a desktop; what is not on the medium comes from the network.\n\n",
        };
        let text = format!("Welcome to FreeTNU {}!\n\n{}One disk is erased: it gets a boot partition and a root partition with a journaled file system (ext4). Nothing is written before you confirm the summary at the end.", self.ver, what);
        match self.msg("Welcome", &text, &["Install", "Shell", "Exit"]) {
            Some(0) => Next,
            Some(1) => {
                self.t.end();
                println!("Type 'exit' to return to the installer.");
                process::run(&["/bin/tsh"]);
                self.t = Tui::new(&self.title);
                Stay
            }
            Some(_) => Quit(0),
            // Esc: there is nothing before this page
            None => { self.t.cancel = true; Stay }
        }
    }

    fn profile(&mut self) -> Go {
        // what this medium brings comes first
        let mut order = vec!["minimal", "server", "desktop"];
        order.sort_by_key(|p| *p != self.live.profile);
        let items: Vec<(String, String)> = order.iter().filter_map(|id| setup::items(Kind::Profile).into_iter().find(|p| p.id == *id)).map(|p| {
            let here = self.pk.has_all(&p.packages);
            (p.variant.clone(), format!("{}{}", match p.id.as_str() { "server" => "web, databases, files, backup, SSH", "desktop" => "KDE Plasma with its applications", _ => "text console, everything else later" }, if here || p.id == self.live.profile { String::new() } else { format!(" (downloads {} MB)", p.size) }))
        }).collect();
        let cur = order.iter().position(|p| *p == self.c.profile).unwrap_or(0);
        let net = if setup::has_network() { "The network is up: what is missing on this medium is downloaded now if the memory suffices, or at the first boot." } else { "There is no network now: what is missing on this medium is downloaded at the first boot of the installed system." };
        match self.t.menu("What to install", net, &items, cur) {
            Some(i) => { if order[i] != self.c.profile { self.c.profile = String::from(order[i]); self.c.roles = None; self.c.apps.clear(); self.c.autologin = false; } Next }
            None => Back,
        }
    }

    fn language(&mut self) -> Go {
        let items: Vec<(String, String)> = locale::LANGS.iter().map(|(l, n, ..)| pair(n, l)).collect();
        let cur = locale::LANGS.iter().position(|(l, ..)| *l == self.c.lang).unwrap_or(0);
        let Some(i) = self.t.menu("Language", "Language of the programs that have translations, and format of numbers and dates:", &items, cur) else { return Back };
        let (l, _, keymap, zone) = locale::LANGS[i];
        // suggestions for the pages that follow; not over a choice made there
        if !self.lang_set || l != self.c.lang {
            // a layout loaded before the installer started is one that works here
            if (self.lang_set || self.c.keymap == "us") && tnu::kbd::path_of(keymap).is_some() { self.c.keymap = String::from(keymap); }
            if config::timezone(zone).is_ok() { self.c.timezone = String::from(zone); }
        }
        self.c.lang = String::from(l);
        self.lang_set = true;
        Next
    }

    fn keyboard(&mut self) -> Go {
        let mut items = tnu::kbd::index("en");
        if items.is_empty() { items = vec![pair("us", "English (US)"), pair("it", "Italian")]; }
        let cur = items.iter().position(|(n, _)| *n == self.c.keymap).unwrap_or(0);
        let Some(i) = self.t.menu("Keyboard", "Keyboard layout, used from now on; the next pages with a text field are the place to try it:", &items, cur) else { return Back };
        self.c.keymap = items[i].0.clone();
        (self.c.xkb_layout, self.c.xkb_variant) = (String::new(), String::new());
        if let Err(e) = tnu::kbd::load(&self.c.keymap) { self.say("Keyboard", &format!("The layout cannot be loaded: {}", e)); return Stay; }
        Next
    }

    fn disk(&mut self) -> Go {
        self.t.background("Looking for disks...");
        let ds = disks::all(self.c.profile == "desktop");
        self.t.background(FOOT);
        let mut items: Vec<(String, String)> = ds.iter().map(|d| (d.dev.clone(), format!("{:>7}  {} {}{}", util::human_size(d.bytes), d.kind, d.model, if d.reason.is_some() { "  (not usable)" } else { "" }))).collect();
        items.push(pair("Look again", "after a disk was connected"));
        items.push(pair("No disk", "preview: write the configuration to /mnt/target only"));
        let text = if ds.is_empty() { "No disk was found. FreeTNU can be installed on NVMe, SATA (AHCI), eMMC, SD, USB and VirtIO disks. If the disk of this computer is missing, set the SATA mode to AHCI in the firmware setup and switch off RAID, Intel RST and VMD." } else { "Disk to install on. Everything on it will be erased." };
        // the first one that can be used, or the one that was chosen before
        let cur = if self.c.preview() { ds.len() + 1 } else { ds.iter().position(|d| d.dev == self.c.disk).or_else(|| ds.iter().position(|d| d.reason.is_none())).unwrap_or(0) };
        let Some(i) = self.t.menu("Disk", text, &items, cur) else { return Back };
        if i == ds.len() { return Stay; }
        let Some(d) = ds.get(i) else { self.c.disk = String::from("preview"); return Next };
        if let Some(r) = &d.reason {
            // sticks and external disks are mounted as soon as they are plugged in
            if d.mounts.is_empty() || !d.mounts.iter().all(|(_, at)| at.starts_with("/media/")) { self.say("Disk", &format!("{} cannot be used.\n\n{}.", d.dev, r)); return Stay; }
            let at: Vec<&str> = d.mounts.iter().map(|(_, at)| at.as_str()).collect();
            if self.msg("Disk", &format!("{} is mounted on {}. To install on it, it has to be unmounted first; nothing on it is changed by that.", d.dev, at.join(", ")), &["Unmount", "Back"]) == Some(0) {
                sys::sync();
                for m in at { let e = sys::umount_idle(m); if e < 0 { self.say("Disk", &format!("{} cannot be unmounted: {}. Close the programs that use it.", m, sys::strerror(e))); break; } }
            }
            return Stay;
        }
        let on = if d.parts.is_empty() { String::from("Nothing was recognized on this disk; it seems to be empty.") } else {
            let more = d.parts.len().saturating_sub(8);
            format!("This is on it now:\n\n{}{}", d.parts.iter().take(8).map(|p| format!("  {}", p)).collect::<Vec<_>>().join("\n"), if more > 0 { format!("\n  and {} more", more) } else { String::new() })
        };
        let text = format!("{}  {}  {} {}{}\n\n{}\n\nAll of it will be lost when the installation starts. Use this disk?", d.dev, util::human_size(d.bytes), d.kind, d.model, if d.serial == "-" { String::new() } else { format!("\nSerial number {}", d.serial) }, on);
        if self.msg("Disk", &text, &["Use this disk", "Back"]) != Some(0) { return Stay; }
        self.c.disk = d.dev.clone();
        Next
    }

    fn boot(&mut self) -> Go {
        let items = [pair("UEFI and BIOS", "starts on every PC, also if the disk moves to another one"), pair("UEFI only", "without the 1 MiB partition for BIOS boot")];
        match self.t.menu("Partitions and boot", &format!("{} gets a new GPT partition table: a boot partition (FAT32, 300 MiB or more) and FreeTNU's root partition with the rest.", self.c.disk), &items, !self.c.bios as usize) {
            Some(i) => { self.c.bios = i == 0; Next } None => Back,
        }
    }

    fn encrypt(&mut self) -> Go {
        let items = [pair("Not encrypted", "who has the disk can read it"), pair("Encrypted", "a passphrase is asked for at every start (LUKS2)")];
        match self.t.menu("Encryption", "Should the system and all your files be encrypted? Without the passphrase nobody can read them, not even you: there is no way back if it is forgotten.", &items, !self.c.passphrase.is_empty() as usize) {
            None => Back,
            Some(0) => { self.c.passphrase.clear(); Next }
            Some(_) => {
                if !self.c.passphrase.is_empty() {
                    match self.msg("Encryption", "The passphrase is set.", &["Keep it", "Change it", "Back"]) { Some(0) => return Next, Some(1) => {} _ => return Stay }
                }
                let Some(p) = self.password("Encryption", "the disk", "", false) else { return Stay };
                self.c.passphrase = p;
                Next
            }
        }
    }

    fn hostname(&mut self) -> Go {
        let text = "Name of this computer. A full name with its domain (box.example.org) is possible:";
        let Some(h) = self.t.input("Host name", text, &self.c.hostname, false) else { return Back };
        let h = h.trim().to_string();
        match config::hostname(&h) { Ok(()) => { self.c.hostname = h; Next } Err(e) => { self.say("Host name", &e); Stay } }
    }

    fn zone(&mut self) -> Go {
        let cur = self.c.timezone.clone();
        match tnu::tui::zone_menu(&mut self.t, &cur) { Some(z) => { self.c.timezone = z; Next } None => Back }
    }

    /// Ask for a password twice. None: back.
    fn password(&mut self, title: &str, who: &str, user: &str, may_be_empty: bool) -> Option<String> {
        loop {
            self.t.background(FOOT);
            let p = self.t.input(title, &format!("Password for {}:", who), "", true)?;
            if p.is_empty() {
                if !may_be_empty { self.say(title, "The password must not be empty."); continue; }
                if self.msg(title, &format!("No password: everybody at this computer can log in as {} and administer it. Remote logins are refused.\n\nReally without a password?", who), &["Choose a password", "No password"]) == Some(1) { return Some(p); }
                continue;
            }
            if let Some(why) = config::weak(&p, user) {
                if self.msg(title, &format!("This password is easy to guess: {}.\n\nAt least 8 characters of different kinds, or four words, are better.", why), &["Choose another", "Use it anyway"]) != Some(1) { continue; }
            }
            self.t.background(FOOT);
            let Some(q) = self.t.input(title, &format!("The same password for {} again:", who), "", true) else { continue };
            if p == q { return Some(p); }
            self.say(title, "The two passwords are different.");
        }
    }

    fn user(&mut self) -> Go {
        let Some(u) = self.t.input("Administrator", "Your account. It can administer the system with sudo.\n\nUser name (lowercase letters and digits):", &self.c.user, false) else { return Back };
        if let Err(e) = config::username(&u) { self.say("User name", &e); return Stay; }
        let known = self.c.user == u && (!self.c.user_password.is_empty() || self.c.no_password);
        self.c.user = u.clone();
        self.t.background(FOOT);
        let Some(n) = self.t.input("Administrator", &format!("Full name of {} (may be empty):", u), &self.c.fullname, false) else { return Stay };
        let n = n.trim().to_string();
        if let Err(e) = config::fullname(&n) { self.say("Full name", &e); return Stay; }
        self.c.fullname = n;
        if known {
            match self.msg("Password", &format!("The password of {} is set.", u), &["Keep it", "Change it", "Back"]) { Some(0) => return Next, Some(1) => {} _ => return Stay }
        }
        let Some(p) = self.password("Password", &u, &u, true) else { return Stay };
        self.c.no_password = p.is_empty();
        self.c.user_password = p;
        if self.c.profile == "desktop" {
            self.t.background(FOOT);
            let items = [pair("Ask for the password", ""), pair("Log in automatically", &format!("as {}; the password is still needed for sudo", u))];
            let Some(i) = self.t.menu("Login", "At the start of the desktop:", &items, self.c.autologin as usize) else { return Stay };
            self.c.autologin = i == 1;
        }
        Next
    }

    fn root(&mut self) -> Go {
        let items = [pair("Locked", &format!("nobody logs in as root; {} uses sudo (recommended)", self.c.user)), pair("With a password", "root can log in on the console, too")];
        match self.t.menu("root", "The account 'root' may do everything. How should it be used?", &items, !self.c.root_password.is_empty() as usize) {
            None => Back,
            Some(0) => { self.c.root_password.clear(); self.c.admin = true; Next }
            Some(_) => {
                if !self.c.root_password.is_empty() {
                    match self.msg("root", "The password of root is set.", &["Keep it", "Change it", "Back"]) { Some(0) => return Next, Some(1) => {} _ => return Stay }
                }
                let Some(p) = self.password("root", "root", "root", false) else { return Stay };
                let Some(k) = self.msg("root", &format!("May {} administer the system with sudo as well?", self.c.user), &["Yes", "No"]) else { return Stay };
                self.c.root_password = p;
                self.c.admin = k == 0;
                Next
            }
        }
    }

    // -------------------------------------------------------- remote access

    fn set_ssh(&mut self, on: bool) {
        let mut r = self.roles_now();
        r.retain(|x| x != SSH);
        if on { r.insert(0, String::from(SSH)); }
        self.c.roles = Some(r);
    }

    fn ssh(&mut self) -> Go {
        let items = [pair("Password or key", "log in with either"), pair("Key only", "no passwords over the network (safest)"), pair("Off", "no remote access")];
        let cur = if !self.has_ssh() { 2 } else if self.c.ssh_password { 0 } else { 1 };
        let Some(i) = self.t.menu("Remote access (SSH)", &format!("How does {} log in from other computers? root cannot log in with a password in any case.", self.c.user), &items, cur) else { return Back };
        self.set_ssh(i != 2);
        if i == 2 { self.c.ssh_password = true; return Next; }
        self.c.ssh_password = i == 0;
        loop {
            self.t.background(FOOT);
            let n = self.c.ssh_keys.len();
            let mut text = String::from("Public keys that may log in (the file ends in .pub):");
            for k in self.c.ssh_keys.iter().take(4) { let f: Vec<&str> = k.split_whitespace().collect(); text.push_str(&format!("\n  {} ...{} {}", f[0], f[1].get(f[1].len().saturating_sub(12)..).unwrap_or(""), f[2..].join(" "))); }
            if n > 4 { text.push_str(&format!("\n  and {} more", n - 4)); }
            let mut items = vec![pair("Continue", if n == 0 { "without a key" } else { "" }), pair("Type or paste a key", "ssh-ed25519 AAAA... name"), pair("Read from a USB stick", "*.pub or authorized_keys")];
            if n > 0 { items.push(pair("Remove all keys", "")); }
            match self.t.menu("SSH keys", &text, &items, 0) {
                None => return Stay,
                Some(0) => {
                    if n == 0 && !self.c.ssh_password { self.say("SSH keys", "With \"Key only\" and no key nobody could log in. Add a key, or go back and allow passwords."); continue; }
                    if n == 0 && self.c.no_password { self.say("SSH keys", &format!("{} has no password, and SSH refuses logins without one. Add a key or set a password.", self.c.user)); return To(Page::User); }
                    return Next;
                }
                Some(1) => { self.t.background(FOOT); if let Some(k) = self.t.input("SSH key", "The whole line of the .pub file:", "", false) { self.add_keys(&k, "the text"); } }
                Some(2) => self.keys_from_stick(),
                Some(_) => self.c.ssh_keys.clear(),
            }
        }
    }

    /// Take the keys of a text; says what was wrong when there is none.
    fn add_keys(&mut self, text: &str, from: &str) {
        let (mut new, mut why) = (0, None);
        for l in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            match config::ssh_key(l) { Ok(()) => { if !self.c.ssh_keys.iter().any(|k| k == l) { self.c.ssh_keys.push(String::from(l)); } new += 1; } Err(e) => why = Some(e) }
        }
        if new == 0 { self.say("SSH key", &why.unwrap_or_else(|| format!("There is no key in {}.", from))); }
    }

    fn keys_from_stick(&mut self) {
        self.t.background("Looking for key files...");
        let _ = fs::mkdir_p(STICK, 0o700);
        let mut found: Vec<(String, String, String)> = Vec::new();
        let mounted = fs::read_to_string("/proc/mounts").unwrap_or_default();
        for l in sys::block_devices().lines() {
            let f: Vec<&str> = l.split('\t').collect();
            let dev = format!("/dev/{}", f[0]);
            if f.len() < 5 || mounted.lines().any(|m| m.split_whitespace().next() == Some(dev.as_str())) || sys::mount_data(&dev, STICK, "", sys::MS_RDONLY, "ro") < 0 { continue; }
            for d in ["", ".ssh", "ssh", "keys"] {
                for e in fs::read_dir(&fs::join(STICK, d)).unwrap_or_default() {
                    let low = e.name.to_lowercase();
                    if !(low.ends_with(".pub") || low == "authorized_keys" || low == "authorized_keys.txt") { continue; }
                    let p = fs::join(&fs::join(STICK, d), &e.name);
                    if sys::stat(&p).is_ok_and(|s| s.is_file() && s.size < 1 << 16) { found.push((format!("{}{}{}", d, if d.is_empty() { "" } else { "/" }, e.name), String::from(f[0]), fs::read_to_string(&p).unwrap_or_default())); }
                }
            }
            sys::umount(STICK);
        }
        sys::rmdir(STICK);
        self.t.background(FOOT);
        if found.is_empty() { self.say("SSH key", "No key file was found. Copy the .pub file to the top directory of a USB stick (FAT32, ext2, ext3 or ext4), plug it in, wait a few seconds and try again."); return; }
        let items: Vec<(String, String)> = found.iter().map(|(n, d, _)| pair(n, &format!("on {}", d))).collect();
        if let Some(i) = self.t.menu("SSH key", "Take the keys of this file:", &items, 0) { let (n, _, t) = found.swap_remove(i); self.add_keys(&t, &n); }
    }

    // -------------------------------------------------------- roles, applications

    fn checks(&self, kind: Kind, on: &[String]) -> (Vec<String>, Vec<Check>) {
        setup::items(kind).into_iter().filter(|i| kind != Kind::Role || i.id != SSH).map(|i| {
            let note = if self.pk.has_all(&i.packages) { String::from("on the medium") } else { format!("{} MB", i.size.max(1)) };
            let ports = if i.ports.is_empty() { String::new() } else { format!(" Ports: {}.", i.ports.join(", ")) };
            let mut c = Check::new(&i.name, &note, &format!("{}.{}", i.description.trim_end_matches('.'), ports), on.contains(&i.id));
            // an empty list says that the package lists were never read, not that nothing exists
            if let (Err(p), false) = (self.pk.missing(&i.packages), self.pk.avail.is_empty()) { c.on = false; c.note = String::from("not available"); c.locked = Some(format!("the package {} is not in the repository yet", p)); }
            else if kind == Kind::App && i.base { c.on = true; c.locked = Some(String::from("belongs to the desktop")); }
            (i.id, c)
        }).unzip()
    }

    fn roles(&mut self) -> Go {
        let now = self.roles_now();
        let (ids, mut c) = self.checks(Kind::Role, &now);
        loop {
            self.t.background(FOOT_LIST);
            if !self.t.checklist("Server roles", "What should this server do? More can be added later with tnu-setup.", &mut c) { return Back; }
            let mut roles: Vec<String> = ids.iter().zip(&c).filter(|(_, c)| c.on).map(|(i, _)| i.clone()).collect();
            if now.iter().any(|r| r == SSH) { roles.insert(0, String::from(SSH)); }
            match setup::check(&State { profile: self.c.profile.clone(), roles: roles.clone(), ..State::default() }) { Ok(()) => { self.c.roles = Some(roles); return Next; } Err(e) => self.say("Server roles", &e) }
        }
    }

    fn apps(&mut self) -> Go {
        let (ids, mut c) = self.checks(Kind::App, &self.c.apps.clone());
        self.t.background(FOOT_LIST);
        if !self.t.checklist("Applications", "Applications in addition to those of the desktop. More can be added later with tnu-setup.", &mut c) { return Back; }
        self.c.apps = ids.iter().zip(&c).filter(|(_, c)| c.on && c.locked.is_none()).map(|(i, _)| i.clone()).collect();
        Next
    }

    /// Drivers for the graphics of this computer, one line each (invidio drivers --tsv).
    fn graphics_rows(&self) -> Vec<Vec<String>> {
        if process::find_in_path("invidio").is_none() { return Vec::new(); }
        let (code, out) = process::output(&["invidio", "drivers", "--tsv"]);
        let rows: Vec<Vec<String>> = if code == 0 { out.lines().map(|l| l.split('\t').map(String::from).collect::<Vec<_>>()).filter(|f| f.len() >= 8).collect() } else { Vec::new() };
        // the first adapter drives the display
        let first = rows.first().map(|r| r[0].clone()).unwrap_or_default();
        rows.into_iter().filter(|r| r[0] == first).collect()
    }

    fn graphics(&mut self) -> Go {
        let rows = self.graphics_rows();
        let items: Vec<(String, String)> = rows.iter().map(|r| pair(&r[4], match r[5].as_str() { "recommended" => "recommended", "available" => "possible", _ => "not possible on FreeTNU" })).collect();
        let cur = rows.iter().position(|r| r[3] == self.c.gpu_driver).or_else(|| rows.iter().position(|r| r[5] == "recommended")).unwrap_or(0);
        let Some(i) = self.t.menu("Graphics", &format!("Driver for {} {}:", rows[0][1], rows[0][2]), &items, cur) else { return Back };
        if rows[i][5] == "unsupported" { let why = rows[i][7].clone(); self.say("Graphics", &format!("This driver cannot be used.\n\n{}", why)); return Stay; }
        self.c.gpu_driver = rows[i][3].clone();
        Next
    }

    // -------------------------------------------------------- network

    fn network(&mut self) -> Go {
        let wired = config::wired();
        let wlan = net::interfaces().into_iter().find(|n| n.starts_with("wlan"));
        let mut text = String::new();
        for n in &wired { text.push_str(&format!("{}: {}\n", n, net::ifinfo(n).and_then(|i| i.addr).filter(|a| *a != [0; 4]).map(|a| format!("connected, {}", net::Ip::V4(a))).unwrap_or_else(|| String::from("no address")))); }
        if let Some(w) = &wlan { text.push_str(&format!("{}: {}\n", w, if self.c.wifi.is_empty() { String::from("wireless") } else { format!("joined \"{}\"", self.c.wifi) })); }
        if wired.is_empty() && wlan.is_none() { text.push_str("No network adapter was found. The installation works without; 'wifi hw' says more about wireless ones.\n"); }
        text.push_str("\nNetwork of the installed system:");
        let mut items = vec![(0, pair("Automatic (DHCP)", "the network assigns the address"))];
        if !wired.is_empty() { items.push((1, pair("Fixed address", if self.c.fixed_ip { &self.c.net_addr } else { "for servers that others must find" }))); }
        if wlan.is_some() { items.push((2, pair("Wi-Fi", if self.c.wifi.is_empty() { "join a network and remember it" } else { &self.c.wifi }))); }
        let list: Vec<(String, String)> = items.iter().map(|(_, p)| p.clone()).collect();
        let cur = if self.c.fixed_ip { items.iter().position(|(k, _)| *k == 1) } else if !self.c.wifi.is_empty() { items.iter().position(|(k, _)| *k == 2) } else { None }.unwrap_or(0);
        match self.t.menu("Network", &text, &list, cur).map(|i| items[i].0) {
            None => Back,
            Some(0) => { self.c.fixed_ip = false; self.c.net_addr.clear(); self.c.net_gw.clear(); self.c.net_dns.clear(); Next }
            Some(1) => if self.fixed(&wired) { Next } else { Stay },
            Some(_) => if self.wifi(&wlan.unwrap_or_default()) { self.c.fixed_ip = false; self.c.net_addr.clear(); self.c.net_gw.clear(); Next } else { Stay },
        }
    }

    /// Ask until the answer is valid; None: back.
    fn ask(&mut self, title: &str, text: &str, start: &str, ok: &dyn Fn(&str) -> Result<(), String>) -> Option<String> {
        let mut v = String::from(start);
        loop {
            self.t.background(FOOT);
            v = self.t.input(title, text, &v, false)?.trim().to_string();
            match ok(&v) { Ok(()) => return Some(v), Err(e) => self.say(title, &e) }
        }
    }

    fn fixed(&mut self, wired: &[String]) -> bool {
        self.t.background(FOOT);
        let mut dev = wired[0].clone();
        if wired.len() > 1 {
            let items: Vec<(String, String)> = wired.iter().map(|n| pair(n, &net::ifinfo(n).map(|i| i.mac.iter().map(|b| format!("{:02x}", b)).collect::<Vec<_>>().join(":")).unwrap_or_default())).collect();
            let Some(i) = self.t.menu("Fixed address", "Adapter:", &items, wired.iter().position(|w| *w == self.c.net_dev).unwrap_or(0)) else { return false };
            dev = wired[i].clone();
        }
        // what DHCP said is a good start
        let now = net::ifinfo(&dev);
        let bits = now.as_ref().map(|i| u32::from_be_bytes(i.mask).count_ones()).filter(|b| *b > 0).unwrap_or(24);
        let addr = if self.c.net_addr.is_empty() { now.and_then(|i| i.addr).filter(|a| *a != [0; 4]).map(|a| format!("{}/{}", net::Ip::V4(a), bits)).unwrap_or_default() } else { self.c.net_addr.clone() };
        let Some(addr) = self.ask("Fixed address", "Address and prefix length (192.168.1.10/24). It should be outside the range of the DHCP server:", &addr, &|v| config::address(v).map(|_| ())) else { return false };
        let gw = if self.c.net_gw.is_empty() { gateway().filter(|g| config::gateway(g, &addr).is_ok()).unwrap_or_default() } else { self.c.net_gw.clone() };
        let Some(gw) = self.ask("Fixed address", "Router (gateway); empty for a network without one:", &gw, &|v| config::gateway(v, &addr)) else { return false };
        let dns = if self.c.net_dns.is_empty() { net::nameservers().iter().map(|d| d.to_string()).collect::<Vec<_>>() } else { self.c.net_dns.clone() }.join(", ");
        let split = |v: &str| -> Vec<String> { v.split([',', ' ']).filter(|s| !s.is_empty()).map(String::from).collect() };
        let Some(dns) = self.ask("Fixed address", "Name servers (DNS), separated by commas:", &dns, &|v| split(v).iter().try_for_each(|d| config::dns(d))) else { return false };
        self.c.fixed_ip = true;
        (self.c.net_dev, self.c.net_addr, self.c.net_gw, self.c.net_dns) = (dev, addr, gw, split(&dns));
        true
    }

    /// Join a wireless network; the installed system does the same at every boot.
    fn wifi(&mut self, dev: &str) -> bool {
        loop {
            self.t.background("Scanning for wireless networks...");
            let (_, out) = process::output(&["wifi", "-i", dev, "scan", "--raw"]);
            let nets: Vec<Vec<&str>> = out.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|f| f.len() == 3).collect();
            let mut items: Vec<(String, String)> = nets.iter().map(|f| (String::from(f[0]), format!("{:>5} dBm  {}", f[1], f[2]))).collect();
            items.extend([pair("Rescan", ""), pair("Hidden network...", "")]);
            self.t.background(FOOT);
            let n = nets.len();
            let Some(i) = self.t.menu("Wi-Fi", if n == 0 { "No network was found yet." } else { "Network to join. It is saved in the installed system." }, &items, 0) else { return false };
            if i == n { continue; }
            let (ssid, open) = if i > n {
                match self.t.input("Hidden network", "Network name (SSID):", "", false) { Some(s) if !s.is_empty() => (s, false), _ => continue }
            } else { (String::from(nets[i][0]), nets[i][2].eq_ignore_ascii_case("open") || nets[i][2] == "-") };
            let mut pass = String::new();
            if !open { self.t.background(FOOT); match self.t.input("Wi-Fi", &format!("Passphrase for \"{}\":", ssid), "", true) { Some(p) => pass = p, None => continue } }
            self.t.background(&format!("Connecting to {}...", ssid));
            let argv = ["wifi", "-i", dev, "connect", &ssid, "--stdin"];
            let (code, out) = process::output_fed(&argv, &format!("{}\n", pass));
            self.t.background(FOOT);
            if code == 0 { self.c.wifi = ssid; return true; }
            self.say("Wi-Fi", &format!("Could not connect to \"{}\".\n\n{}", ssid, out.trim()));
        }
    }

    // -------------------------------------------------------- the rest

    fn firewall(&mut self) -> Go {
        let t = match system::target(&self.c) { Ok(t) => t, Err(e) => { self.say("Settings", &e); return Back; } };
        let mut text = String::from("Only what the chosen services need can be reached from the network:\n");
        for (_, i) in t.want.parts() { if !i.ports.is_empty() { text.push_str(&format!("\n  {}: {}", i.name, i.ports.join(" "))); } }
        if t.ports.is_empty() { text.push_str("\n  nothing (answers to this computer's own connections always arrive)"); }
        match self.t.menu("Firewall", &text, &[pair("On", "recommended; tnufw changes the rules later"), pair("Off", "everything can be reached")], !self.c.firewall as usize) { Some(i) => { self.c.firewall = i == 0; Next } None => Back }
    }

    fn extras(&mut self) -> Go {
        let mut c = [
            Check::new("Look for updates at every boot", "", "Says at the login when there is a new version; it is installed with: sudo tnu-update apply", self.c.updates),
            Check::new("Offline package repository", "several GB", "Every package in /var/tpkg/repo, downloaded in the background from the first boot on", self.c.repo),
            Check::new("FreeTNU sources", "", "Kernel, programs and tools in /usr/src/freetnu, downloaded at the first boot", self.c.src),
        ];
        self.t.background(FOOT_LIST);
        if !self.t.checklist("Updates and extras", "Optional:", &mut c) { return Back; }
        (self.c.updates, self.c.repo, self.c.src) = (c[0].on, c[1].on, c[2].on);
        Next
    }

    fn summary(&mut self) -> Go {
        self.t.background("Checking...");
        let mut c = self.c.clone();
        let t = match engine::check(&mut c) {
            Ok(t) => t,
            Err(e) => {
                self.t.background(FOOT);
                let pages: Vec<Page> = self.pages().into_iter().filter(|p| *p != Page::Summary).collect();
                let items: Vec<(String, String)> = pages.iter().map(|p| pair(p.name(), "")).collect();
                let cur = pages.iter().position(|p| *p == Page::Disk).unwrap_or(0);
                return match self.t.menu("Settings", &format!("This cannot be installed: {}.\n\nWhat do you want to change?", e.trim_end_matches('.')), &items, cur) { Some(i) => To(pages[i]), None => Back };
            }
        };
        let c = &self.c;
        let on = |b: bool| if b { "yes" } else { "no" };
        let names = |k: Kind, ids: &[String]| -> String { let v: Vec<String> = setup::items(k).into_iter().filter(|i| ids.contains(&i.id)).map(|i| i.id).collect(); if v.is_empty() { String::from("none") } else { v.join(", ") } };
        let mut v: Vec<(Option<Page>, &str, String)> = vec![
            (None, "Install now", String::new()),
            (Some(Page::Disk), "Disk", if c.preview() { String::from("preview in /mnt/target") } else { format!("{}, WILL BE ERASED", c.disk) }),
            (Some(if c.preview() { Page::Summary } else { Page::Boot }), "Boot", String::from(if c.bios { "UEFI and BIOS" } else { "UEFI" })),
            (Some(if c.preview() { Page::Summary } else { Page::Encrypt }), "Encryption", String::from(if c.passphrase.is_empty() { "none" } else { "LUKS2, with a passphrase" })),
            (Some(Page::Profile), "System", t.want.profile.clone()),
            (Some(Page::Language), "Language", c.lang.clone()),
            (Some(Page::Keyboard), "Keyboard", c.keymap.clone()),
            (Some(Page::Zone), "Time zone", c.timezone.clone()),
            (Some(Page::Hostname), "Host name", c.hostname.clone()),
            (Some(Page::Network), "Network", if c.fixed_ip { format!("{} {} via {}", c.net_dev, c.net_addr, if c.net_gw.is_empty() { "no router" } else { &c.net_gw }) } else if !c.wifi.is_empty() { format!("Wi-Fi \"{}\"", c.wifi) } else { String::from("automatic (DHCP)") }),
            (Some(Page::User), "User", format!("{}{}{}", c.user, if c.admin { ", administrator" } else { "" }, if c.no_password { ", NO PASSWORD" } else { "" })),
            (Some(Page::Root), "root", String::from(if c.root_password.is_empty() { "locked" } else { "with a password" })),
        ];
        if c.profile == "desktop" {
            v.push((Some(Page::Apps), "Applications", if c.apps.is_empty() { String::from("those of the desktop") } else { format!("also {}", names(Kind::App, &c.apps)) }));
            if !c.gpu_driver.is_empty() { v.push((Some(Page::Graphics), "Graphics", c.gpu_driver.clone())); }
            v.push((Some(Page::User), "Automatic login", String::from(on(c.autologin))));
        } else {
            v.push((Some(Page::Ssh), "SSH", if !self.has_ssh() { String::from("off") } else { format!("{}{}", if c.ssh_password { "password or key" } else { "key only" }, match c.ssh_keys.len() { 0 => String::new(), 1 => String::from(", 1 key"), n => format!(", {} keys", n) }) }));
            if c.profile == "server" { v.push((Some(Page::Roles), "Roles", names(Kind::Role, &t.want.roles))); }
        }
        if config::has_firewall() { v.push((Some(Page::Firewall), "Firewall", overlay::ports_text(c, &t))); }
        v.push((Some(Page::Extras), "Updates", format!("{}{}{}", if c.updates { "check at boot" } else { "not checked" }, if c.repo { ", offline repository" } else { "" }, if c.src { ", sources" } else { "" })));
        let items: Vec<(String, String)> = v.iter().map(|(_, a, b)| pair(a, b)).collect();
        self.t.background(FOOT);
        // Enter pressed too often must not answer the questions from here on
        self.t.keys.flush();
        let Some(i) = self.t.menu("Summary", "Everything is ready. \"Install now\" asks once more; select another line to change it.", &items, 0) else { return Back };
        if let Some(p) = v[i].0 { return To(p); }
        if !self.c.preview() && self.msg("Last question", &format!("{} is erased now and FreeTNU is installed on it. This cannot be undone.", self.c.disk), &["Back", "Erase and install"]) != Some(1) { return Stay; }
        self.install()
    }

    fn install(&mut self) -> Go {
        self.t.background("Installing: do not switch off the computer");
        let mut c = self.c.clone();
        let res = { let r = Report::new(Out::Screen(&self.t)); engine::install(&mut c, &r, None) };
        self.t.keys.flush();
        self.t.background(FOOT);
        let d = match res {
            Ok(d) => d,
            Err(e) => { self.msg("The installation failed", &format!("{}\n\nLog: {}", e, engine::LOG), &["Back"]); return To(Page::Summary); }
        };
        if self.c.preview() {
            self.say("Preview", "The configuration is in /mnt/target. It is what would be written over the copy of this system on a disk.");
            return Quit(0);
        }
        let text = self.result(&d);
        let k = self.msg("FreeTNU is installed", &text, &["Reboot", "Shell", "Exit"]);
        if k == Some(0) { let _ = fs::append("/run/bootd/control", b"reboot\n"); }
        if k == Some(1) { self.t.end(); println!("Type 'exit' to leave the installer."); process::run(&["/bin/tsh"]); }
        Quit(0)
    }

    fn result(&self, d: &engine::Done) -> String {
        let c = &self.c;
        let mut s = String::from("Remove the installation medium when the computer restarts.\n");
        let ip = if c.fixed_ip { c.net_addr.split('/').next().map(String::from) } else { engine::addresses().into_iter().next().map(|(_, a)| a) };
        s.push_str(&match &ip { Some(a) => format!("\nAddress      {}{}", a, if c.fixed_ip { "" } else { " now (DHCP; may change)" }), None => String::from("\nAddress      not known yet: ifconfig shows it") });
        let host = ip.unwrap_or_else(|| String::from("ADDRESS"));
        let roles = self.roles_now();
        if self.has_ssh() { s.push_str(&format!("\nConnect      ssh {}@{}", c.user, host)); if let Some(f) = &d.fingerprint { s.push_str(&format!("\nHost key     {}", f)); } }
        let parts: Vec<setup::Item> = setup::items(Kind::Role).into_iter().filter(|r| roles.contains(&r.id)).collect();
        if !parts.is_empty() && c.profile != "desktop" { s.push_str(&format!("\nServices     {}", parts.iter().flat_map(|r| r.services.iter().cloned()).collect::<Vec<_>>().join(", "))); }
        if parts.iter().any(|r| r.ports.iter().any(|p| p == "80/tcp")) { s.push_str(&format!("\nWeb          http://{}/", host)); }
        if let Some(l) = &d.later { s.push_str(&format!("\n\n{}.", l)); }
        else if !d.queue.is_empty() { s.push_str(&format!("\n\nThe first boot finishes: {}. The login screen shows the progress.", d.queue.join(", "))); }
        s
    }
}

/// The default route's router.
fn gateway() -> Option<String> {
    fs::read_to_string("/proc/net/route").ok()?.lines().skip(1).find_map(|l| {
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() < 3 || f[1] != "00000000" { return None; }
        let g = u32::from_str_radix(f[2], 16).ok().filter(|g| *g != 0)?;
        Some(net::Ip::V4(g.to_le_bytes()).to_string())
    })
}
