//! The files in which the installed system differs from the live one. They are
//! collected in a directory first; the kernel copies the live tree without the
//! paths in `.whiteout` and then this directory over it.
use tnu::prelude::*;
use tnu::setup::{self, Kind};
use tnu::{bootd, fs, process, sys, users};
use crate::config::{self, Config};
use crate::system::{Target, SSH};

const UID: u32 = 1000;

struct Out<'a> { root: &'a str, gone: Vec<String> }

impl Out<'_> {
    fn path(&self, p: &str) -> String { format!("{}{}", self.root, p) }
    fn dir(&self, p: &str, mode: u32) -> Result<(), String> {
        let d = self.path(p);
        let r = fs::mkdir_p(&d, 0o755).err().unwrap_or(0);
        let r = if r == 0 { sys::chmod(&d, mode) } else { r };
        if r < 0 { Err(format!("{}: {}", d, sys::strerror(r))) } else { Ok(()) }
    }
    /// Written like this into the new system, whatever the live system has there.
    fn put(&self, p: &str, text: &str, mode: u32) -> Result<(), String> {
        let f = self.path(p);
        fs::mkdir_p(&fs::dirname(&f), 0o755).and_then(|_| bootd::put(&f, text.as_bytes(), mode)).map_err(|e| format!("{}: {}", f, sys::strerror(e)))
    }
    fn own(&self, p: &str, uid: u32) -> Result<(), String> {
        let f = self.path(p);
        let r = sys::lchown(&f, uid, uid);
        if r < 0 { return Err(format!("{}: {}", f, sys::strerror(r))); }
        if sys::lstat(&f).is_ok_and(|s| s.is_dir()) { for e in fs::read_dir(&f).unwrap_or_default() { self.own(&fs::join(p, &e.name), uid)?; } }
        Ok(())
    }
}

fn live(p: &str) -> String { fs::read_to_string(p).unwrap_or_default() }
fn lines<'a>(v: impl Iterator<Item = &'a str>) -> String { v.map(|l| format!("{}\n", l)).collect() }

/// Build the overlay in `root`; returns the fingerprint of the new SSH host key.
/// `parts`: how /etc/fstab names the root and the EFI partition. `local`: the
/// clock of the computer shows local time, because Windows is there too.
pub fn build(c: &Config, t: &Target, root: &str, config_file: Option<&str>, parts: (&str, &str), local: bool) -> Result<Option<String>, String> {
    if fs::exists(root) { fs::remove_all(root).map_err(|e| format!("{}: {}", root, sys::strerror(e)))?; }
    let mut o = Out { root, gone: Vec::new() };
    o.dir("", 0o755)?;
    o.dir("/etc/bootd", 0o755)?;
    base(c, &mut o, parts)?;
    if local { o.put("/etc/adjtime", "0.0 0 0.0\n0\nLOCAL\n", 0o644)?; }
    accounts(c, &o)?;
    language(c, &o)?;
    network(c, &mut o)?;
    system(c, t, &mut o)?;
    let key = ssh(c, t, &mut o)?;
    leftovers(&mut o, config_file)?;
    let w = o.gone.join("\n") + "\n";
    o.put("/.whiteout", &w, 0o600)?;
    Ok(key)
}

fn base(c: &Config, o: &mut Out, (root, esp): (&str, &str)) -> Result<(), String> {
    o.put("/etc/hostname", &format!("{}\n", c.hostname), 0o644)?;
    tnu::time::set_zone(o.root, &c.timezone).map_err(|e| format!("time zone {}: {}", c.timezone, sys::strerror(e)))?;
    o.dir("/boot", 0o755)?;
    o.dir("/boot/efi", 0o755)?;
    o.put("/etc/fstab", &format!("# / is an ext4 filesystem on the FreeTNU partition (mounted by the kernel\n# from root= on the boot command line; changes are committed every few seconds).\n# <device>  <mount>  <type>\n{}  /  ext4  defaults  0 1\n{}  /boot/efi  vfat  noauto  0 2\n", root, esp), 0o644)?;
    for p in tnu::setup::INSTALLED_FORMS {
        let f = format!("/{}", p);
        let t = live(&f);
        if t.is_empty() { continue; }
        if let Some(t) = tnu::setup::installed_form(p, &t) { o.put(&f, &t, 0o644)?; }
    }
    // tnu-update compares /etc with this list to know what the administrator changed
    let sums = tnu::setup::installed_sums(&live(tnu::setup::ETC_SUMS), |p| Some(live(&format!("/{}", p))).filter(|t| !t.is_empty()));
    if !sums.is_empty() { o.put(tnu::setup::ETC_SUMS, &sums, 0o644)?; }
    o.put(tnu::setup::DEVICE_GROUPS_DONE, "", 0o644)?;
    let upd: String = live("/etc/tnu-update.conf").lines().filter(|l| !l.starts_with("AutoCheck=")).map(|l| format!("{}\n", l)).collect();
    o.put("/etc/tnu-update.conf", &format!("{}AutoCheck={}\n", upd, if c.updates { "yes" } else { "no" }), 0o644)?;
    // its own identity: two machines with one id confuse DHCP servers and D-Bus
    let mut id = [0u8; 16];
    let f = fs::File::open("/dev/urandom").map_err(|e| format!("/dev/urandom: {}", sys::strerror(e)))?;
    if sys::read(f.fd, &mut id) != 16 { return Err(String::from("/dev/urandom: no random numbers")); }
    let id: String = id.iter().map(|b| format!("{:02x}", b)).collect();
    o.put("/etc/machine-id", &format!("{}\n", id), 0o444)?;
    if fs::is_dir("/var/lib/dbus") { o.put("/var/lib/dbus/machine-id", &format!("{}\n", id), 0o644)?; }
    Ok(())
}

fn accounts(c: &Config, o: &Out) -> Result<(), String> {
    let hash = |p: &str| if p.is_empty() { String::new() } else { users::hash_password(p) };
    let guest = setup::live_user();
    let not_live = |l: &&str| l.split(':').next() != Some(guest.as_str());
    let mut uid = UID;
    while users::by_uid(uid).is_some_and(|u| u.name != guest) { uid += 1; }
    let name = if c.fullname.is_empty() { &c.user } else { &c.fullname };
    o.put("/etc/passwd", &format!("{}{}:x:{}:{}:{}:/home/{}:/bin/tsh\n", lines(live("/etc/passwd").lines().filter(not_live)), c.user, uid, uid, name, c.user), 0o644)?;
    let day = users::today();
    let root = if c.root_password.is_empty() { String::from("!") } else { hash(&c.root_password) };
    let others = lines(live("/etc/shadow").lines().filter(not_live).filter(|l| !l.starts_with("root:")));
    o.put("/etc/shadow", &format!("root:{}:{}:0:99999:7:::\n{}{}:{}:{}:0:99999:7:::\n", root, day, others, c.user, hash(&c.user_password), day), 0o600)?;
    let mut group = String::new();
    for l in live("/etc/group").lines().filter(not_live) {
        let mut f: Vec<String> = l.split(':').map(String::from).collect();
        if f.len() < 4 { continue; }
        let mut mem: Vec<String> = f[3].split(',').filter(|m| !m.is_empty() && *m != guest).map(String::from).collect();
        if matches!(f[0].as_str(), "users" | "video" | "input" | "audio" | "seat") || (f[0] == "wheel" && c.admin) { mem.push(c.user.clone()); }
        f[3] = mem.join(",");
        group.push_str(&f.join(":"));
        group.push('\n');
    }
    o.put("/etc/group", &format!("{}{}:x:{}:\n", group, c.user, uid), 0o644)?;
    let home = format!("/home/{}", c.user);
    o.dir(&home, 0o755)?;
    for e in fs::read_dir("/etc/skel").unwrap_or_default() {
        let to = o.path(&fs::join(&home, &e.name));
        fs::copy_tree(&fs::join("/etc/skel", &e.name), &to).map_err(|e| format!("{}: {}", to, sys::strerror(e)))?;
    }
    if !c.ssh_keys.is_empty() {
        o.dir(&format!("{}/.ssh", home), 0o700)?;
        o.put(&format!("{}/.ssh/authorized_keys", home), &lines(c.ssh_keys.iter().map(|s| s.as_str())), 0o600)?;
    }
    o.own(&home, uid)
}

fn language(c: &Config, o: &Out) -> Result<(), String> {
    o.put("/etc/vconsole.conf", &format!("KEYMAP={}\n", c.keymap), 0o644)?;
    o.put("/etc/locale.conf", &format!("LANG={}\n", c.lang), 0o644)?;
    // for Plasma, now or installed later: defaults that every user can change
    let code = c.lang.split(['.', '@']).next().unwrap_or("");
    o.put("/etc/xdg/plasma-localerc", &format!("[Formats]\nLANG={}\n\n[Translations]\nLANGUAGE={}\n", c.lang, code), 0o644)?;
    // KWin reads this for the session, the lock screen and SDDM's login screen
    o.put("/etc/xdg/kxkbrc", &format!("[Layout]\nLayoutList={}\nVariantList={}\nOptions={}\nResetOldOptions=true\nUse=true\n", c.xkb_layout, c.xkb_variant, c.xkb_options), 0o644)?;
    let opt = |k: &str, v: &str| if v.trim_matches(',').is_empty() { String::new() } else { format!("    Option \"{}\" \"{}\"\n", k, v) };
    o.put("/etc/X11/xorg.conf.d/00-keyboard.conf", &format!("# written by sysinstall\nSection \"InputClass\"\n    Identifier \"system-keyboard\"\n    MatchIsKeyboard \"on\"\n{}{}{}EndSection\n",
        opt("XkbLayout", &c.xkb_layout), opt("XkbVariant", &c.xkb_variant), opt("XkbOptions", &c.xkb_options)), 0o644)
}

fn network(c: &Config, o: &mut Out) -> Result<(), String> {
    let wifi = fs::exists("/etc/wlan.conf");
    if c.fixed_ip || !c.net_dns.is_empty() {
        let mut t = String::from("# Network (format: /etc/bootd/scripts/network.sh)\n");
        if c.fixed_ip { t.push_str(format!("static {} {} {}", c.net_dev, c.net_addr, c.net_gw).trim_end()); t.push('\n'); }
        for d in &c.net_dns { t.push_str(&format!("dns {}\n", d)); }
        // other interfaces, wireless ones too, would wait for a DHCP server at every boot
        if c.fixed_ip && !wifi { t.push_str("dhcp no\n"); }
        o.put("/etc/network.conf", &t, 0o644)?;
    } else if fs::exists("/etc/network.conf") { o.gone.push(String::from("/etc/network.conf")); }
    let dns: String = c.net_dns.iter().map(|d| format!("nameserver {}\n", d)).collect();
    o.put("/etc/resolv.conf", &format!("# written when the network starts\n{}", dns), 0o644)?;
    if wifi { let t = live("/etc/wlan.conf"); o.put("/etc/wlan.conf", &t, 0o600)?; }
    // the full name first: that is what `hostname -f` and mail servers use
    let short = c.hostname.split('.').next().unwrap_or("");
    let names = if short == c.hostname { c.hostname.clone() } else { format!("{} {}", c.hostname, short) };
    let ip = if c.fixed_ip { c.net_addr.split('/').next().unwrap_or("127.0.1.1") } else { "127.0.1.1" };
    o.put("/etc/hosts", &format!("127.0.0.1\tlocalhost\n{}\t{}\n::1\t\tlocalhost ip6-localhost ip6-loopback\n", ip, names), 0o644)
}

fn system(c: &Config, t: &Target, o: &mut Out) -> Result<(), String> {
    t.state.write(o.root)?;
    setup::write_queue(o.root, &t.queue)?;
    if fs::exists(setup::OLD_QUEUE) { o.gone.push(String::from(setup::OLD_QUEUE)); }
    if let Some(p) = setup::items(Kind::Profile).iter().find(|p| p.id == t.state.profile) {
        setup::set_variant(o.root, p);
        setup::write_sysctl(o.root, p)?;
    }
    // bootd's marks: those of the live system stay where nothing else is said
    for s in &t.off {
        let e = |e| format!("service {}: {}", s, sys::strerror(e));
        bootd::set_enabled(o.root, s, false).map_err(e)?;
        o.gone.push(format!("/etc/bootd/enabled/{}", s));
        if let Some(u) = bootd::find_unit("", s) { o.gone.push(format!("/etc/bootd/enabled/{}", u)); }
    }
    if c.firewall {
        let rules: String = t.ports.iter().map(|p| { let (n, proto) = p.split_once('/').unwrap_or((p, "tcp")); format!("allow in {} {}\n", proto, n) }).collect();
        o.put("/etc/tnufw.conf", &format!("# Host firewall, managed by tnufw(8); after editing run: tnufw reload\n# The first rule that matches decides, then the default.\nenabled=yes\ndefault in drop\nallow in icmp\n{}", rules), 0o644)?;
    } else if fs::exists("/etc/tnufw.conf") { o.gone.push(String::from("/etc/tnufw.conf")); }
    if !c.gpu_driver.is_empty() {
        let mut a = vec!["invidio", "setup", "--driver", &c.gpu_driver, "--root", o.root, "--no-packages", "-y"];
        if let Some(on) = c.dgpu { a.extend(["--dgpu", if on { "on" } else { "off" }]); }
        let (code, out) = process::output_all(&a);
        if code != 0 { return Err(format!("graphics driver {}: {}", c.gpu_driver, out.trim().trim_start_matches("invidio: "))); }
    }
    if c.autologin { o.put("/etc/sddm.conf.d/20-autologin.conf", &format!("# written by sysinstall: no password at the first login screen\n[Autologin]\nUser={}\nSession=plasma.desktop\n", c.user), 0o644)?; }
    Ok(())
}

/// sshd's settings and keys of its own: the live system's are on every copy of
/// the medium that was booted before.
fn ssh(c: &Config, t: &Target, o: &mut Out) -> Result<Option<String>, String> {
    for e in fs::read_dir("/etc/ssh").unwrap_or_default() { if e.name.starts_with("ssh_host_") { o.gone.push(format!("/etc/ssh/{}", e.name)); } }
    let chosen = t.want.roles.iter().any(|r| r == SSH);
    let here = process::find_in_path("ssh-keygen").is_some();
    if !chosen && !here { return Ok(None); }
    let yn = |b: bool| if b { "yes" } else { "no" };
    o.put("/etc/ssh/sshd_config.d/10-freetnu.conf", &format!("# written by sysinstall; the first value of a setting wins, so a file that comes\n# before this one in the alphabet can change it\nPermitRootLogin {}\nPasswordAuthentication {}\nKbdInteractiveAuthentication no\n",
        if c.root_password.is_empty() { "no" } else { "prohibit-password" }, yn(c.ssh_password)), 0o600)?;
    // without ssh-keygen (packages that come later) sshd makes them when it first starts
    if !chosen || !here { return Ok(None); }
    let (code, out) = process::output_all(&["ssh-keygen", "-A", "-f", o.root]);
    let key = o.path("/etc/ssh/ssh_host_ed25519_key.pub");
    if code != 0 || !fs::exists(&key) { return Err(format!("making the SSH host keys failed: {}", out.trim())); }
    let (_, fp) = process::output(&["ssh-keygen", "-lf", &key]);
    Ok(fp.split_whitespace().nth(1).map(String::from))
}

/// The directories below `p` without their files.
fn empty_tree(o: &Out, p: &str) -> Result<(), String> {
    let Ok(st) = sys::lstat(p) else { return Ok(()) };
    if !st.is_dir() { return Ok(()); }
    o.dir(p, st.mode & 0o7777)?;
    sys::chown(&o.path(p), st.uid, st.gid);
    for e in fs::read_dir(p).unwrap_or_default() { empty_tree(o, &fs::join(p, &e.name))?; }
    Ok(())
}

/// No trace of the live medium, the installers or the session they ran in.
fn leftovers(o: &mut Out, config_file: Option<&str>) -> Result<(), String> {
    o.gone.push(format!("/home/{}", setup::live_user()).into());
    o.gone.extend([setup::LIVE, "/etc/sddm.conf.d/20-live-autologin.conf", "/usr/bin/sysinstall",
        "/var/log", "/var/lib/sddm/state.conf", "/var/lib/sddm/.cache", "/var/lib/sddm/.local",
        "/root/.tsh_history", "/root/.cache", "/root/.local", "/root/.ssh", "/var/lib/power-profiles-daemon", "/var/tpkg/cache",
        "/usr/share/applications/freetnu-installer.desktop", "/usr/share/applications/calamares.desktop",
        "/usr/share/calamares", "/etc/calamares", "/usr/lib/calamares", "/var/tpkg/installed/calamares"].iter().map(|s| s.to_string()));
    // services keep their directories in /var/log, with the owner they write as
    empty_tree(o, "/var/log")?;
    o.dir("/var/log/bootd", 0o755)?;
    o.dir("/var/tpkg/cache", 0o755)?;
    for f in live("/var/tpkg/installed/calamares/files").lines().filter(|f| f.starts_with('/') && !f.ends_with('/')) { if !fs::is_dir(f) { o.gone.push(String::from(f)); } }
    for e in fs::read_dir("/var/db").unwrap_or_default() { if e.name.starts_with("dhclient.leases") { o.gone.push(format!("/var/db/{}", e.name)); } }
    // it has the passwords in it
    if let Some(f) = config_file { o.gone.push(if f.starts_with('/') { String::from(f) } else { fs::join(&sys::getcwd(), f) }); }
    Ok(())
}

/// The ports the firewall will leave open, for people.
pub fn ports_text(c: &Config, t: &Target) -> String {
    if !config::has_firewall() { return String::from("none on this system"); }
    if !c.firewall { return String::from("off: every service can be reached"); }
    if t.ports.is_empty() { String::from("on, no open ports") } else { format!("on, open: {}", t.ports.join(" ")) }
}
