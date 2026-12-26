//! What to install: the settings of docs/design/editions-contract.md, section 4,
//! read from a file or filled in by the text UI, and their validation.
use tnu::prelude::*;
use tnu::setup::{self, Kind};
use tnu::{fs, net, sys, users};
use crate::locale;

#[derive(Clone)]
pub struct Config {
    /// a device, or `preview`: only the configuration, written to /mnt/target
    pub disk: String,
    pub bios: bool,
    /// the passphrase of an encrypted root partition; empty: not encrypted
    pub passphrase: String,
    pub keymap: String,
    pub xkb_layout: String,
    pub xkb_variant: String,
    pub xkb_options: String,
    pub lang: String,
    pub timezone: String,
    pub hostname: String,
    pub user: String,
    pub fullname: String,
    pub user_password: String,
    /// an account without a password, confirmed in the text UI
    pub no_password: bool,
    pub admin: bool,
    /// empty: root cannot log in
    pub root_password: String,
    pub autologin: bool,
    pub profile: String,
    /// None: the profile's own
    pub roles: Option<Vec<String>>,
    /// in addition to those that belong to the desktop
    pub apps: Vec<String>,
    pub fixed_ip: bool,
    pub net_dev: String,
    pub net_addr: String,
    pub net_gw: String,
    pub net_dns: Vec<String>,
    pub ssh_keys: Vec<String>,
    pub ssh_password: bool,
    pub firewall: bool,
    pub updates: bool,
    pub gpu_driver: String,
    pub dgpu: Option<bool>,
    /// what the graphics driver needs (filled in by check)
    pub gpu_packages: Vec<String>,
    pub repo: bool,
    pub src: bool,
    /// name of the Wi-Fi network joined in the text UI (its key is in /etc/wlan.conf)
    pub wifi: String,
}

pub const PREVIEW: &str = "/mnt/target";

pub fn has_firewall() -> bool { tnu::process::find_in_path("tnufw").is_some() }

impl Config {
    pub fn new() -> Config {
        Config {
            disk: String::new(), bios: true, passphrase: String::new(), keymap: sys::get_keymap(), xkb_layout: String::new(), xkb_variant: String::new(), xkb_options: String::new(),
            lang: String::from("en_US.UTF-8"), timezone: String::from("UTC"), hostname: String::from("freetnu"),
            user: String::new(), fullname: String::new(), user_password: String::new(), no_password: false, admin: true, root_password: String::new(), autologin: false,
            profile: String::from("keep"), roles: None, apps: Vec::new(),
            fixed_ip: false, net_dev: String::new(), net_addr: String::new(), net_gw: String::new(), net_dns: Vec::new(),
            ssh_keys: Vec::new(), ssh_password: true, firewall: has_firewall(), updates: true, gpu_driver: String::new(), dgpu: None, gpu_packages: Vec::new(), repo: false, src: false, wifi: String::new(),
        }
    }
    pub fn preview(&self) -> bool { self.disk == "preview" }
}

fn yes_no(k: &str, v: &str) -> Result<bool, String> { match v { "yes" => Ok(true), "no" => Ok(false), _ => Err(format!("{}={}: must be yes or no", k, v)) } }
fn list(v: &str) -> Vec<String> { v.split(',').filter(|s| !s.is_empty()).map(String::from).collect() }

/// The value is everything after the first `=`, unchanged: passwords contain
/// spaces, quotes and `#`. Values that may be secret are never repeated in a message.
pub fn parse(text: &str) -> Result<Config, String> {
    let mut c = Config::new();
    let mut seen: Vec<&str> = Vec::new();
    for (n, l) in text.split('\n').enumerate() {
        let bad = |e: String| format!("line {}: {}", n + 1, e);
        if l.trim().is_empty() || l.trim_start().starts_with('#') { continue; }
        if l.ends_with('\r') { return Err(bad(String::from("Windows line ending; save the file with Unix line endings"))); }
        let Some((k, v)) = l.split_once('=') else { return Err(bad(String::from("not a `key=value` line"))) };
        if k != "ssh_key" { if seen.contains(&k) { return Err(bad(format!("{} is set twice", k))); } seen.push(k); }
        let s = String::from(v);
        let may_be_empty = matches!(k, "xkb_layout" | "xkb_variant" | "xkb_options" | "root_password" | "fullname" | "apps" | "roles" | "net_gw" | "net_dns" | "gpu_driver" | "user_password" | "encrypt_password");
        if v.is_empty() && !may_be_empty { return Err(bad(format!("{} is empty", k))); }
        match k {
            "disk" => c.disk = s,
            "boot" => c.bios = match v { "both" => true, "uefi" => false, _ => return Err(bad(format!("boot={}: must be both or uefi", v))) },
            "encrypt_password" => c.passphrase = s,
            "keymap" => c.keymap = s,
            "xkb_layout" => c.xkb_layout = s,
            "xkb_variant" => c.xkb_variant = s,
            "xkb_options" => c.xkb_options = s,
            "lang" => c.lang = s,
            "timezone" => c.timezone = s,
            "hostname" => c.hostname = s,
            "user" => c.user = s,
            "fullname" => c.fullname = s,
            "user_password" => c.user_password = s,
            "admin" => c.admin = yes_no(k, v).map_err(bad)?,
            "root_password" => c.root_password = s,
            "autologin" => c.autologin = yes_no(k, v).map_err(bad)?,
            "profile" => c.profile = s,
            "roles" => c.roles = Some(list(v)),
            "apps" => c.apps = list(v),
            "net" => c.fixed_ip = match v { "dhcp" => false, "static" => true, _ => return Err(bad(format!("net={}: must be dhcp or static", v))) },
            "net_dev" => c.net_dev = s,
            "net_addr" => c.net_addr = s,
            "net_gw" => c.net_gw = s,
            "net_dns" => c.net_dns = list(v),
            "ssh_key" => { let k = v.trim(); if !c.ssh_keys.iter().any(|x| x == k) { c.ssh_keys.push(String::from(k)); } }
            "ssh_password" => c.ssh_password = yes_no(k, v).map_err(bad)?,
            "firewall" => c.firewall = yes_no(k, v).map_err(bad)?,
            "updates" => c.updates = match v { "check" => true, "off" => false, _ => return Err(bad(format!("updates={}: must be check or off", v))) },
            "gpu_driver" => c.gpu_driver = s,
            "dgpu" => c.dgpu = Some(match v { "on" => true, "off" => false, _ => return Err(bad(format!("dgpu={}: must be on or off", v))) }),
            "repo" => c.repo = yes_no(k, v).map_err(bad)?,
            "src" => c.src = yes_no(k, v).map_err(bad)?,
            _ => return Err(bad(format!("unknown key '{}'", k))),
        }
    }
    if c.disk.is_empty() { return Err(String::from("disk= is missing")); }
    if c.user.is_empty() { return Err(String::from("user= is missing")); }
    Ok(c)
}

/// Read a configuration file. It carries passwords, so it must belong to root
/// and be closed to everybody else. `consume`: delete it when it is below /run.
pub fn read(path: &str, consume: bool) -> Result<Config, String> {
    let f = fs::File::open(path).map_err(|e| format!("{}: {}", path, sys::strerror(e)))?;
    // of the open file: the name could be exchanged in between
    let st = sys::fstat(f.fd).map_err(|e| format!("{}: {}", path, sys::strerror(e)))?;
    if !st.is_file() { return Err(format!("{}: not a regular file", path)); }
    if st.uid != 0 { return Err(format!("{}: must be owned by root (chown root {})", path, path)); }
    if st.mode & 0o077 != 0 { return Err(format!("{}: contains passwords and is accessible by other users (chmod 600 {})", path, path)); }
    if st.size > 1 << 20 { return Err(format!("{}: too large for a configuration file", path)); }
    let data = f.read_all();
    let abs = if path.starts_with('/') { String::from(path) } else { fs::join(&sys::getcwd(), path) };
    if consume && abs.starts_with("/run/") && !abs.contains("/../") { sys::unlink(&abs); }
    let text = String::from_utf8(data).map_err(|_| format!("{}: not a text file (UTF-8)", path))?;
    parse(&text).map_err(|e| format!("{}: {}", path, e))
}

// ------------------------------------------------------------ single settings

/// A host name, with or without a domain (RFC 1123).
pub fn hostname(h: &str) -> Result<(), String> {
    let label = |l: &str| !l.is_empty() && l.len() <= 63 && l.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-') && !l.starts_with('-') && !l.ends_with('-');
    if h.is_empty() || h.len() > 64 || !h.split('.').all(label) {
        return Err(format!("'{}' is not a valid host name: letters, digits and '-', at most 63 in each part, 64 in all; a domain is possible (box.example.org)", h));
    }
    if h.split('.').all(|l| l.bytes().all(|c| c.is_ascii_digit())) || h.eq_ignore_ascii_case("localhost") { return Err(format!("'{}' cannot be used as a host name", h)); }
    Ok(())
}

pub fn username(u: &str) -> Result<(), String> {
    let ok = |i: usize, c: u8| c.is_ascii_lowercase() || c == b'_' || (i > 0 && (c.is_ascii_digit() || c == b'-'));
    if u.is_empty() || u.len() > 31 || !u.bytes().enumerate().all(|(i, c)| ok(i, c)) { return Err(format!("'{}' is not a valid user name: lowercase letters, digits, '-' and '_', starting with a letter, at most 31", u)); }
    let group = fs::read_to_string("/etc/group").unwrap_or_default().lines().any(|l| l.split(':').next() == Some(u));
    if users::by_name(u).is_some() || group || u == tnu::setup::live_user() { return Err(format!("the name '{}' is used by the system, choose another one", u)); }
    Ok(())
}

pub fn fullname(n: &str) -> Result<(), String> {
    if n.len() > 200 || n.contains(':') || n.chars().any(|c| c.is_control()) { return Err(String::from("the full name must not contain ':' or control characters")); }
    Ok(())
}

pub fn timezone(z: &str) -> Result<(), String> {
    let ok = z == "UTC" || (!z.starts_with('/') && !z.contains("..") && sys::stat(&format!("/usr/share/zoneinfo/{}", z)).is_ok_and(|s| s.is_file()));
    if ok { Ok(()) } else { Err(format!("unknown time zone '{}' (Region/City, for example Europe/Rome)", z)) }
}

fn password(what: &str, p: &str) -> Result<(), String> {
    if p.len() > 256 || p.chars().any(|c| c.is_control()) { return Err(format!("{}: at most 256 bytes and no control characters", what)); }
    Ok(())
}

/// Why this password is a poor one, if it is.
pub fn weak(p: &str, user: &str) -> Option<&'static str> {
    let kinds = [p.chars().any(|c| c.is_lowercase()), p.chars().any(|c| c.is_uppercase()), p.chars().any(|c| c.is_ascii_digit()), p.chars().any(|c| !c.is_alphanumeric())].iter().filter(|x| **x).count();
    let n = p.chars().count();
    let low = p.to_lowercase();
    if n < 8 { return Some("it has fewer than 8 characters"); }
    if !user.is_empty() && low.contains(user) { return Some("it contains the user name"); }
    if ["password", "12345678", "qwerty", "freetnu", "letmein", "iloveyou"].iter().any(|w| low.contains(w)) { return Some("it is one of the first that attackers try"); }
    if p.chars().all(|c| Some(c) == p.chars().next()) { return Some("it repeats one character"); }
    if n < 14 && kinds < 2 { return Some("it uses one kind of characters only"); }
    None
}

fn base64(s: &str) -> Option<Vec<u8>> {
    let body = s.trim_end_matches('=');
    if s.len() % 4 != 0 || s.len() - body.len() > 2 { return None; }
    let (mut out, mut acc, mut bits) = (Vec::new(), 0u32, 0);
    for c in body.bytes() {
        let v = match c { b'A'..=b'Z' => c - b'A', b'a'..=b'z' => c - b'a' + 26, b'0'..=b'9' => c - b'0' + 52, b'+' => 62, b'/' => 63, _ => return None };
        acc = acc << 6 | v as u32; bits += 6;
        if bits >= 8 { bits -= 8; out.push((acc >> bits) as u8); acc &= (1 << bits) - 1; }
    }
    Some(out)
}

/// One line of an authorized_keys file: `TYPE BASE64 [COMMENT]`.
pub fn ssh_key(k: &str) -> Result<(), String> {
    if k.contains("PRIVATE KEY") { return Err(String::from("this is a private key: it must stay where it is; use the file that ends in .pub")); }
    let f: Vec<&str> = k.split_whitespace().collect();
    const TYPES: [&str; 7] = ["ssh-ed25519", "ecdsa-sha2-nistp256", "ecdsa-sha2-nistp384", "ecdsa-sha2-nistp521", "ssh-rsa", "sk-ssh-ed25519@openssh.com", "sk-ecdsa-sha2-nistp256@openssh.com"];
    let shown: String = k.chars().take(24).collect();
    if f.len() < 2 || !TYPES.contains(&f[0]) || k.chars().any(|c| c.is_control() && c != '\t') { return Err(format!("not an SSH public key: '{}...' (expected: ssh-ed25519 AAAA... name)", shown)); }
    // the type is repeated inside, after its length: catches cut and mixed up lines
    let d = base64(f[1]).unwrap_or_default();
    let n = f[0].len();
    let field = |at: usize| d.get(at..at + 4).map(|b| u32::from_be_bytes(b.try_into().unwrap()) as usize);
    let mut at = 0;
    let mut fields = 0;
    while let Some(len) = field(at) { at = at.saturating_add(4).saturating_add(len); fields += 1; if at >= d.len() { break; } }
    if field(0) != Some(n) || d.get(4..4 + n) != Some(f[0].as_bytes()) || at != d.len() || fields < 2 { return Err(format!("the SSH key '{}...' is damaged or incomplete", shown)); }
    Ok(())
}

/// Wired interfaces of this computer.
pub fn wired() -> Vec<String> {
    net::interfaces().into_iter().filter(|n| !n.starts_with("wlan") && net::ifinfo(n).is_some_and(|i| i.flags & 8 == 0)).collect()
}

/// `a.b.c.d/prefix` of a host.
pub fn address(a: &str) -> Result<([u8; 4], u32), String> {
    let e = || format!("'{}' is not an address with its prefix length (192.168.1.10/24)", a);
    let (ip, p) = a.split_once('/').ok_or_else(e)?;
    let (ip4, p) = (net::parse4(ip).ok_or_else(e)?, p.parse::<u32>().ok().filter(|p| (1..=32).contains(p)).ok_or_else(e)?);
    let n = u32::from_be_bytes(ip4);
    let mask = u32::MAX << (32 - p);
    if ip4[0] == 0 || ip4[0] == 127 || ip4[0] >= 224 { return Err(format!("{}: not an address for a computer", ip)); }
    if p < 31 && (n & !mask == 0 || n & !mask == !mask) { return Err(format!("{} is the {} of its network, not an address for a computer", ip, if n & !mask == 0 { "number" } else { "broadcast address" })); }
    Ok((ip4, p))
}

pub fn gateway(gw: &str, addr: &str) -> Result<(), String> {
    if gw.is_empty() { return Ok(()); }
    let (a, p) = address(addr)?;
    let g = net::parse4(gw).ok_or_else(|| format!("'{}' is not an IPv4 address", gw))?;
    let mask = u32::MAX << (32 - p);
    if g == a { return Err(format!("the gateway {} is this computer's own address", gw)); }
    if (u32::from_be_bytes(g) ^ u32::from_be_bytes(a)) & mask != 0 { return Err(format!("the gateway {} is not in the network of {}", gw, addr)); }
    Ok(())
}

pub fn dns(d: &str) -> Result<(), String> {
    match net::Ip::parse(d) { Some(net::Ip::V4([0, ..])) | None => Err(format!("'{}' is not the address of a name server", d)), _ => Ok(()) }
}

fn lang(l: &str) -> Result<(), String> {
    // it ends up in a file that shells read
    let ok = l.len() <= 32 && l.starts_with(|c: char| c.is_ascii_alphabetic()) && l.bytes().all(|c| c.is_ascii_alphanumeric() || b"_.-@".contains(&c));
    let utf8 = l.split('.').nth(1).map(|c| c.split('@').next().unwrap_or("").to_lowercase()).is_some_and(|c| c == "utf-8" || c == "utf8");
    if ok && utf8 { Ok(()) } else { Err(format!("lang={}: expected a UTF-8 locale such as it_IT.UTF-8", l)) }
}

impl Config {
    /// Everything that can be said without looking at the disk.
    pub fn check(&mut self) -> Result<(), String> {
        if tnu::kbd::path_of(&self.keymap).is_none() || self.keymap.contains('/') { return Err(format!("unknown console keymap '{}' (see: loadkeys -l)", self.keymap)); }
        if self.xkb_layout.is_empty() {
            let (l, v) = locale::xkb_of(&self.keymap);
            if self.xkb_variant.is_empty() { self.xkb_variant = String::from(v); }
            self.xkb_layout = String::from(l);
        }
        locale::check_xkb(&self.xkb_layout, &self.xkb_variant, &self.xkb_options)?;
        lang(&self.lang)?;
        timezone(&self.timezone)?;
        hostname(&self.hostname)?;
        username(&self.user)?;
        fullname(&self.fullname)?;
        if self.user_password.is_empty() && !self.no_password { return Err(format!("user_password is missing: {} needs a password", self.user)); }
        password("user_password", &self.user_password)?;
        password("root_password", &self.root_password)?;
        password("encrypt_password", &self.passphrase)?;
        if !self.admin && self.root_password.is_empty() { return Err(format!("nobody could administer this system: set a root password or make {} an administrator", self.user)); }
        if self.profile != "keep" { self.profile = String::from(setup::profile_id(&self.profile)); }
        if self.profile != "keep" && !setup::items(Kind::Profile).iter().any(|p| p.id == self.profile) { return Err(format!("unknown profile '{}' (keep, minimal, server or desktop)", self.profile)); }
        for k in &self.ssh_keys { ssh_key(k)?; }
        if self.fixed_ip {
            let w = wired();
            if self.net_dev.is_empty() { return Err(String::from("net=static needs net_dev")); }
            if !w.contains(&self.net_dev) { return Err(format!("net_dev={}: no such wired interface (this computer has: {})", self.net_dev, if w.is_empty() { String::from("none") } else { w.join(", ") })); }
            address(&self.net_addr)?;
            gateway(&self.net_gw, &self.net_addr)?;
        } else if !self.net_addr.is_empty() || !self.net_gw.is_empty() { return Err(String::from("net_addr and net_gw need net=static")); }
        for d in &self.net_dns { dns(d)?; }
        if self.firewall && !has_firewall() { return Err(String::from("firewall=yes: tnufw is not on this system")); }
        self.graphics()
    }

    /// The graphics choice is checked by the tool that will apply it.
    fn graphics(&mut self) -> Result<(), String> {
        if self.gpu_driver.is_empty() && self.dgpu.is_none() { return Ok(()); }
        if tnu::process::find_in_path("invidio").is_none() { return Err(String::from("gpu_driver, dgpu: invidio is not on this system")); }
        let (code, out) = tnu::process::output_all(&["invidio", "drivers", "--tsv"]);
        if code != 0 { return Err(format!("invidio drivers: {}", out.trim())); }
        let rows: Vec<Vec<&str>> = out.lines().map(|l| l.split('\t').collect::<Vec<_>>()).filter(|f| f.len() >= 8).collect();
        if self.gpu_driver.is_empty() {
            let Some(r) = rows.iter().find(|r| r[5] == "recommended").or_else(|| rows.iter().find(|r| r[5] == "available")) else { return Err(String::from("dgpu: no graphics driver can be set up here")) };
            self.gpu_driver = String::from(r[3]);
        }
        let Some(r) = rows.iter().find(|r| r[3] == self.gpu_driver) else { return Err(format!("gpu_driver={}: no such driver for this computer (see: invidio drivers)", self.gpu_driver)) };
        self.gpu_packages = r[6].split_whitespace().map(String::from).collect();
        let mut a = vec!["invidio", "setup", "--driver", &self.gpu_driver, "--no-packages", "--dry-run"];
        if let Some(on) = self.dgpu { a.extend(["--dgpu", if on { "on" } else { "off" }]); }
        let (code, out) = tnu::process::output_all(&a);
        if code != 0 { return Err(format!("gpu_driver={}: {}", self.gpu_driver, out.trim().trim_start_matches("invidio: "))); }
        Ok(())
    }
}
