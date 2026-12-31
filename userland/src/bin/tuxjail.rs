//! tuxjail — Linux subsystem manager for FreeTNU.
//!
//! A subsystem is a complete Linux distribution root filesystem (Arch,
//! Ubuntu, or any rootfs tarball) under /var/lib/tuxjail/<name>. Its
//! programs are ordinary Linux ELF binaries for this processor that run natively on the
//! FreeTNU kernel's Linux syscall ABI — no VM, no emulation. Each
//! subsystem is integrated into the host:
//!
//! * the host's /home, /tmp (and so the X11 socket /tmp/.X11-unix), /dev,
//!   /proc, /run and /etc/resolv.conf are shared with it;
//! * the host's whole file system is visible inside at /mnt/freetnu;
//! * `tuxjail export` puts Linux commands (wine, firefox, a desktop
//!   session...) on the host PATH, `export-apps` turns every .desktop entry
//!   into a host launcher in /apps/.bin;
//! * the user keeps the same uid/gid, username and home directory.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{env, fs, process, sys, tar};

tnu::entry!(main);

const BASE: &str = "/var/lib/tuxjail";
/// What is installed when nobody says what (Arch Linux is for x86-64 only).
const DEFAULT: &str = if cfg!(target_arch = "x86_64") { "arch" } else { "ubuntu" };
const ARCH_MIRROR: &str = "https://geo.mirror.pkgbuild.com";
const EXPORT_DIR: &str = "/usr/local/bin";

struct Distro { id: &'static str, desc: &'static str, pkg: &'static str, shell: &'static str }
const DISTROS: &[Distro] = &[
    #[cfg(target_arch = "x86_64")]
    Distro { id: "arch", desc: "Arch Linux (rolling, pacman): the packages FreeTNU's own come from, the default", pkg: "pacman", shell: "/bin/bash" },
    Distro { id: "ubuntu", desc: "Ubuntu 24.04 LTS base (apt)", pkg: "apt", shell: "/bin/bash" },
    Distro { id: "custom", desc: "any Linux rootfs tarball: tuxjail install custom <name> <url|file>", pkg: "", shell: "/bin/sh" },
];

fn die(msg: &str) -> i32 { eprintln!("tuxjail: {}", msg); 1 }
fn root_of(name: &str) -> String { format!("{}/{}/rootfs", BASE, name) }
fn conf_of(name: &str) -> String { format!("{}/{}/jail.conf", BASE, name) }

fn conf_get(name: &str, key: &str) -> Option<String> {
    fs::read_to_string(&conf_of(name)).ok()?.lines().find_map(|l| l.strip_prefix(&format!("{}=", key)).map(String::from))
}

fn valid_name(n: &str) -> bool { !n.is_empty() && n.len() <= 32 && n.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') }

fn default_jail() -> Option<String> {
    if let Ok(d) = fs::read_to_string(&format!("{}/default", BASE)) { let d = d.trim().to_string(); if fs::is_dir(&root_of(&d)) { return Some(d); } }
    jails().into_iter().next()
}

fn jails() -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(BASE).unwrap_or_default().into_iter().filter(|e| fs::exists(&conf_of(&e.name))).map(|e| e.name).collect();
    v.sort(); v
}

fn real_ids() -> (u32, u32) { (sys::getuid(), sys::getgid()) }

/// The caller is root. The program is setuid root so that everyone can enter a
/// subsystem as themselves: the effective uid is 0 for every caller and says
/// nothing about who asks.
fn is_root() -> bool { sys::getuid() == 0 && sys::geteuid() == 0 }

/// `name` is an installed subsystem. Names become paths used with root's
/// rights: one with "../" would make a directory of the caller's the root
/// directory, with setuid programs and a password file of their choice in it.
fn installed(name: &str) -> bool { valid_name(name) && fs::exists(&conf_of(name)) }

// ------------------------------------------------------------ download / unpack

fn curl(url: &str, out: &str) -> Result<(), String> {
    let curl = process::find_in_path("curl").ok_or("curl is needed to download root filesystems: tpkg install curl")?;
    match process::spawn(&curl, &["curl", "-fL", "--retry", "3", "--progress-bar", "-o", out, url], &env::vars()) {
        Ok(pid) => if process::wait(pid) == 0 { Ok(()) } else { Err(format!("download failed: {}", url)) },
        Err(e) => Err(String::from(sys::strerror(e))),
    }
}

fn curl_text(url: &str) -> Result<String, String> {
    let tmp = format!("/tmp/.tuxjail-{}", sys::getpid());
    let curl = process::find_in_path("curl").ok_or("curl is needed: tpkg install curl")?;
    let code = match process::spawn(&curl, &["curl", "-fsSL", "-o", &tmp, url], &env::vars()) { Ok(p) => process::wait(p), Err(_) => 126 };
    let r = fs::read_to_string(&tmp); sys::unlink(&tmp);
    if code != 0 { return Err(format!("cannot fetch {}", url)); }
    r.map_err(|_| String::from("read failed"))
}

/// Where the root filesystem is, and its SHA-256 if the distribution says it.
fn rootfs_url(distro: &str) -> Result<(String, Option<String>), String> {
    match distro {
        "arch" => {
            let base = format!("{}/iso/latest", ARCH_MIRROR);
            let sums = curl_text(&format!("{}/sha256sums.txt", base))?;
            let (sum, f) = sums.lines().filter_map(|l| l.split_once("  ")).find(|(_, f)| f.starts_with("archlinux-bootstrap-2") && f.ends_with(".tar.zst")).ok_or("no bootstrap archive in the list")?;
            Ok((format!("{}/{}", base, f.trim()), Some(String::from(sum))))
        }
        "ubuntu" => {
            let base = "https://cdimage.ubuntu.com/ubuntu-base/releases/24.04/release";
            let html = curl_text(&format!("{}/", base))?;
            let mut best = String::new();
            let end = format!("-base-{}.tar.gz", if sys::MACHINE == "aarch64" { "arm64" } else { "amd64" });
            for part in html.split('"') {
                if part.starts_with("ubuntu-base-24.04") && part.ends_with(&end) && (part.len(), part) > (best.len(), best.as_str()) { best = String::from(part); }
            }
            if best.is_empty() { return Err(String::from("no ubuntu-base tarball found")); }
            let sum = curl_text(&format!("{}/SHA256SUMS", base))?.lines().find(|l| l.ends_with(&best)).and_then(|l| l.split_whitespace().next()).map(String::from);
            Ok((format!("{}/{}", base, best), sum))
        }
        _ => Err(format!("unknown distribution '{}' (see: tuxjail available)", distro)),
    }
}

/// An unpacked archive: in memory, or a file that is looked at a piece at a time
/// (Arch's is half a gigabyte).
enum Tar { Mem(Vec<u8>), File(u64, usize) }
impl Tar {
    fn bytes(&self) -> &[u8] { match self { Tar::Mem(v) => v, Tar::File(p, n) => unsafe { core::slice::from_raw_parts(*p as *const u8, *n) } } }
    fn file(path: &str) -> Result<Tar, String> {
        let n = sys::stat(path).map(|s| s.size as usize).unwrap_or(0);
        let fd = sys::open(path, sys::O_RDONLY, 0);
        let p = if fd >= 0 && n > 0 { unsafe { sys::syscall6(9, 0, n as u64, 1, 2, fd as u64, 0) } } else { fd.min(-22) };
        if fd >= 0 { sys::close(fd as i32); }
        if p < 0 { Err(format!("{}: {}", path, sys::strerror(p))) } else { Ok(Tar::File(p as u64, n)) }
    }
}

fn decompress(path: &str) -> Result<Tar, String> {
    let data = fs::read(path).map_err(|e| format!("{}: {}", path, sys::strerror(e)))?;
    if tnu::inflate::is_gzip(&data) { return tnu::inflate::gunzip(&data).map(Tar::Mem).map_err(String::from); }
    let tool = if data.starts_with(&[0xfd, b'7', b'z', b'X', b'Z']) { Some(("xz", "xz")) } else if data.starts_with(&[0x28, 0xb5, 0x2f, 0xfd]) { Some(("zstd", "zstd")) } else { None };
    if let Some((bin, pkg)) = tool {
        let exe = process::find_in_path(bin).ok_or(format!("{} archive: install the decompressor first (tpkg install {})", bin, pkg))?;
        let out = format!("{}.tar", path);
        let sh = format!("{} -dc '{}' > '{}'", exe, path, out);
        if process::run(&["/bin/tsh", "-c", &sh]) != 0 { return Err(format!("{} failed", bin)); }
        let r = Tar::file(&out);
        sys::unlink(&out);
        return r;
    }
    Ok(Tar::Mem(data))
}

fn unpack(tarball: &[u8], root: &str) -> usize {
    let mut n = 0usize;
    let mut links: Vec<(String, String)> = Vec::new();
    tar::each(tarball, |e| {
        // (Arch's has everything below root.x86_64)
        let bare = |p: &str| String::from(p.strip_prefix("root.x86_64/").unwrap_or(p));
        let path = bare(&e.path);
        if path.starts_with('/') || path.split('/').any(|c| c == "..") { return; }
        let dest = format!("{}/{}", root, path.trim_end_matches('/'));
        match e.kind {
            b'5' => { let _ = fs::mkdir_p(&dest, 0o755); sys::chmod(&dest, e.mode & 0o7777); sys::chown(&dest, e.uid, e.gid); }
            b'2' => { let _ = fs::mkdir_p(&fs::dirname(&dest), 0o755); sys::unlink(&dest); sys::symlink(&e.link, &dest); sys::lchown(&dest, e.uid, e.gid); }
            b'1' => links.push((dest, format!("{}/{}", root, bare(e.link.trim_start_matches("./"))))),
            b'0' | b'7' => {
                let _ = fs::mkdir_p(&fs::dirname(&dest), 0o755);
                if sys::lstat(&dest).map(|s| s.is_link()).unwrap_or(false) { sys::unlink(&dest); }
                if fs::write_mode(&dest, &e.data, e.mode & 0o777).is_ok() { sys::chown(&dest, e.uid, e.gid); sys::chmod(&dest, e.mode & 0o7777); }
            }
            _ => {} // device nodes, fifos: the host /dev is bind-mounted instead
        }
        n += 1;
        if n % 500 == 0 { print!("."); tnu::io::flush(); }
    });
    for (d, t) in links { sys::unlink(&d); if sys::link(&t, &d) < 0 { let _ = fs::copy_file(&t, &d); } }
    n
}

// ------------------------------------------------------------ integration

/// Host files that keep the subsystem in sync with FreeTNU.
fn integrate(name: &str) {
    let r = root_of(name);
    for d in ["proc", "dev", "sys", "tmp", "run", "home", "root", "mnt/freetnu", "etc"] { let _ = fs::mkdir_p(&format!("{}/{}", r, d), 0o755); }
    sys::chmod(&format!("{}/tmp", r), 0o1777);
    // DNS + host name follow the host
    let _ = fs::write(&format!("{}/etc/resolv.conf", r), &fs::read("/etc/resolv.conf").unwrap_or_default());
    let host = fs::read_to_string("/etc/hostname").unwrap_or(String::from("freetnu\n"));
    let _ = fs::write(&format!("{}/etc/hostname", r), host.as_bytes());
    let mut hosts = fs::read_to_string("/etc/hosts").unwrap_or_default();
    if !hosts.contains(host.trim()) { hosts.push_str(&format!("127.0.1.1\t{}\n", host.trim())); }
    let _ = fs::write(&format!("{}/etc/hosts", r), hosts.as_bytes());
    // same users and groups as the host: merge host accounts (uid >= 1000) into the jail
    for (file, min) in [("passwd", 1000u32), ("group", 1000u32)] {
        let jail_path = format!("{}/etc/{}", r, file);
        let mut jail = fs::read_to_string(&jail_path).unwrap_or_default();
        for l in fs::read_to_string(&format!("/etc/{}", file)).unwrap_or_default().lines() {
            let f: Vec<&str> = l.split(':').collect();
            if f.len() < 3 { continue; }
            let id: u32 = f[2].parse().unwrap_or(0);
            if id < min || id == 65534 { continue; }
            if jail.lines().any(|x| x.split(':').next() == Some(f[0])) { continue; }
            let line = if file == "passwd" && f.len() >= 7 {
                // keep the host home, but a shell that exists in the jail
                let shell = if fs::exists(&format!("{}{}", r, f[6])) { f[6] } else if fs::exists(&format!("{}/bin/bash", r)) { "/bin/bash" } else { "/bin/sh" };
                format!("{}:x:{}:{}:{}:{}:{}", f[0], f[2], f[3], f[4], f[5], shell)
            } else { String::from(l) };
            if !jail.ends_with('\n') && !jail.is_empty() { jail.push('\n'); }
            jail.push_str(&line); jail.push('\n');
        }
        let _ = fs::write(&jail_path, jail.as_bytes());
    }
    let sh_path = format!("{}/etc/shadow", r);
    if let Ok(mut sh) = fs::read_to_string(&sh_path) {
        for l in fs::read_to_string("/etc/passwd").unwrap_or_default().lines() {
            let f: Vec<&str> = l.split(':').collect();
            if f.len() > 2 && f[2].parse::<u32>().unwrap_or(0) >= 1000 && !sh.lines().any(|x| x.split(':').next() == Some(f[0])) { sh.push_str(&format!("{}:!:19000:0:99999:7:::\n", f[0])); }
        }
        let _ = fs::write_mode(&sh_path, sh.as_bytes(), 0o640);
    }
    // a profile snippet that makes the integration visible
    let _ = fs::mkdir_p(&format!("{}/etc/profile.d", r), 0o755);
    let _ = fs::write(&format!("{}/etc/profile.d/tuxjail.sh", r), format!(
        "# written by tuxjail\nexport TUXJAIL={name}\nexport FREETNU_ROOT=/mnt/freetnu\n[ -z \"$DISPLAY\" ] && [ -S /tmp/.X11-unix/X0 ] && export DISPLAY=:0\nPS1='[{name}] \\u@\\h:\\w\\$ '\n", name = name).as_bytes());
}

/// Mount the shared directories (idempotent: skips what is already mounted).
fn mounts(name: &str) -> Result<(), String> {
    let r = root_of(name);
    let mounted = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let is_m = |p: &str| mounted.lines().any(|l| l.split_whitespace().nth(1) == Some(p));
    let binds = [("/dev", "dev"), ("/tmp", "tmp"), ("/home", "home"), ("/run", "run"), ("/", "mnt/freetnu")];
    for (src, dst) in binds {
        let t = format!("{}/{}", r, dst);
        if is_m(&t) { continue; }
        let _ = fs::mkdir_p(&t, 0o755);
        let x = sys::mount(src, &t, "", sys::MS_BIND | sys::MS_REC);
        if x < 0 { return Err(format!("bind mount {} -> {}: {}", src, t, sys::strerror(x))); }
    }
    let p = format!("{}/proc", r);
    if !is_m(&p) { let x = sys::mount("proc", &p, "proc", 0); if x < 0 { return Err(format!("mount proc: {}", sys::strerror(x))); } }
    let s = format!("{}/sys", r);
    if !is_m(&s) { let _ = sys::mount("sysfs", &s, "sysfs", 0); }
    // extra devices the kernel may expose (graphics, sound, input): shared automatically
    let _ = fs::write(&format!("{}/etc/resolv.conf", r), &fs::read("/etc/resolv.conf").unwrap_or_default());
    Ok(())
}

fn unmount_all(name: &str) {
    let r = root_of(name);
    let mounted = fs::read_to_string("/proc/mounts").unwrap_or_default();
    let mut targets: Vec<String> = mounted.lines().filter_map(|l| l.split_whitespace().nth(1)).filter(|t| t.starts_with(&r)).map(String::from).collect();
    targets.sort_by(|a, b| b.len().cmp(&a.len()));
    for t in targets { sys::umount(&t); }
}

/// chroot into the subsystem and exec `argv` as the calling user.
fn exec_in(name: &str, argv: &[String], as_root: bool, workdir: Option<String>) -> i32 {
    if sys::geteuid() != 0 { return die("must run as root or setuid root (installed as /usr/sbin/tuxjail with mode 4755)"); }
    if as_root && !is_root() { return die("this needs root (use sudo)"); }
    let r = root_of(name);
    if !installed(name) || !fs::is_dir(&r) { return die(&format!("no subsystem named '{}' (tuxjail list)", name)); }
    if let Err(e) = mounts(name) { return die(&e); }
    let (uid, gid) = real_ids();
    let (uid, gid) = if as_root { (0, 0) } else { (uid, gid) };
    let user = tnu::users::by_uid(uid);
    let home = user.as_ref().map(|u| u.home.clone()).unwrap_or(String::from("/root"));
    let uname = user.as_ref().map(|u| u.name.clone()).unwrap_or(String::from("root"));
    let cwd = workdir.unwrap_or_else(|| { let c = sys::getcwd(); if c.starts_with("/home") || c.starts_with("/tmp") { c } else { home.clone() } });
    // environment: keep the useful host variables, use the jail's PATH
    let mut envv: Vec<String> = Vec::new();
    for kv in env::vars() {
        let k = kv.split('=').next().unwrap_or("");
        if ["TERM", "LANG", "LC_ALL", "DISPLAY", "WAYLAND_DISPLAY", "XAUTHORITY", "COLORTERM", "TZ", "PULSE_SERVER", "EDITOR"].contains(&k) { envv.push(kv); }
    }
    envv.push(String::from("PATH=/usr/local/sbin:/usr/local/bin:/usr/sbin:/usr/bin:/sbin:/bin"));
    envv.push(format!("HOME={}", home)); envv.push(format!("USER={}", uname)); envv.push(format!("LOGNAME={}", uname));
    envv.push(format!("TUXJAIL={}", name));
    if !envv.iter().any(|e| e.starts_with("TERM=")) { envv.push(String::from("TERM=linux")); }
    if !envv.iter().any(|e| e.starts_with("DISPLAY=")) && fs::exists("/tmp/.X11-unix/X0") { envv.push(String::from("DISPLAY=:0")); }
    let names = if as_root { Vec::new() } else { tnu::users::groups_of(&uname) };
    let groups: Vec<u32> = fs::read_to_string("/etc/group").unwrap_or_default().lines().filter_map(|l| {
        let f: Vec<&str> = l.split(':').collect();
        if f.len() >= 3 && names.iter().any(|n| n == f[0]) { f[2].parse().ok() } else { None }
    }).collect();
    let x = sys::chroot(&r);
    if x < 0 { return die(&format!("chroot {}: {}", r, sys::strerror(x))); }
    sys::chdir("/");
    if sys::setgroups(&groups) < 0 || sys::setresgid(gid, gid, gid) < 0 || sys::setresuid(uid, uid, uid) < 0 { return die("cannot drop privileges"); }
    // with the user's own rights: root could enter directories they cannot
    if sys::chdir(&cwd) < 0 && sys::chdir(&home) < 0 { sys::chdir("/"); }
    let shell = conf_get_after_chroot().unwrap_or(String::from("/bin/sh"));
    let argv: Vec<String> = if argv.is_empty() { vec![shell.clone(), String::from("-l")] } else { argv.to_vec() };
    let prog = if argv[0].contains('/') { argv[0].clone() } else {
        ["/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"].iter().map(|d| format!("{}/{}", d, argv[0])).find(|p| fs::exists(p)).unwrap_or(argv[0].clone())
    };
    let a: Vec<&str> = argv.iter().map(|s| s.as_str()).collect();
    let e = sys::execve(&prog, &a, &envv);
    eprintln!("tuxjail: {}: {}", argv[0], sys::strerror(e));
    127
}

fn conf_get_after_chroot() -> Option<String> {
    // inside the chroot: pick the login shell of the jail
    for s in ["/bin/bash", "/bin/ash", "/bin/sh"] { if fs::exists(s) { return Some(String::from(s)); } }
    None
}

// ------------------------------------------------------------ commands

fn install(args: &[String]) -> i32 {
    if !is_root() { return die("installing a subsystem requires root (sudo tuxjail install ...)"); }
    let distro = args.first().cloned().unwrap_or(String::from(DEFAULT));
    let name = args.get(1).cloned().unwrap_or(distro.clone());
    if !valid_name(&name) { return die("invalid name (letters, digits, - and _ only)"); }
    if fs::exists(&conf_of(&name)) { return die(&format!("'{}' already exists (tuxjail remove {} first)", name, name)); }
    let Some(d) = DISTROS.iter().find(|d| d.id == distro) else { return die(&format!("unknown distribution '{}' (tuxjail available)", distro)) };
    let (src, sum) = if distro == "custom" {
        match args.get(2) { Some(s) => (s.clone(), None), None => return die("usage: tuxjail install custom <name> <url|/path/to/rootfs.tar[.gz|.xz|.zst]>") }
    } else {
        print!("Resolving {} root filesystem... ", distro); tnu::io::flush();
        match rootfs_url(&distro) { Ok(u) => { println!("ok"); u } Err(e) => { println!(); return die(&e); } }
    };
    let dir = format!("{}/{}", BASE, name);
    let _ = fs::mkdir_p(&dir, 0o755);
    let tarball = if src.starts_with("http://") || src.starts_with("https://") {
        let t = format!("{}/rootfs.download", dir);
        println!("Downloading {}", src);
        if let Err(e) = curl(&src, &t) { let _ = fs::remove_all(&dir); return die(&e); }
        if sum.is_some_and(|s| s != fs::read(&t).map(|d| tnu::sha256::hex(&d)).unwrap_or_default()) { let _ = fs::remove_all(&dir); return die("the archive is not the one its distribution made (SHA-256)"); }
        t
    } else { src.clone() };
    print!("Unpacking "); tnu::io::flush();
    let data = match decompress(&tarball) { Ok(d) => d, Err(e) => { let _ = fs::remove_all(&dir); return die(&e); } };
    if tarball.ends_with(".download") { sys::unlink(&tarball); }
    let root = root_of(&name);
    let _ = fs::mkdir_p(&root, 0o755);
    let n = unpack(data.bytes(), &root);
    drop(data);
    println!(" {} entries", n);
    integrate(&name);
    if d.pkg == "pacman" { pacman(&root); }
    let _ = fs::write(&conf_of(&name), format!("name={}\ndistro={}\npkg={}\nshell={}\nsource={}\ncreated={}\n", name, distro, d.pkg, d.shell, src, tnu::time::now()).as_bytes());
    if default_jail().is_none() || jails().len() == 1 { let _ = fs::write(&format!("{}/default", BASE), name.as_bytes()); }
    if d.pkg == "pacman" {
        println!("Making pacman's keys...");
        let pid = sys::fork();
        if pid == 0 { sys::exit(exec_in(&name, &["/bin/bash", "-c", "pacman-key --init && pacman-key --populate archlinux && pacman -Sy"].map(String::from), true, Some(String::from("/")))); }
        if pid < 0 || process::wait(pid as i32) != 0 { eprintln!("tuxjail: the keys are not ready; try again with: sudo tuxjail root {} , then pacman-key --init; pacman-key --populate archlinux", name); }
    }
    println!("\x1b[32mSubsystem '{}' ({}) is ready.\x1b[0m", name, distro);
    println!("  tuxjail shell {}            open a shell inside it", name);
    println!("  sudo tuxjail pkg {} ...     use its package manager ({})", name, if d.pkg.is_empty() { "native" } else { d.pkg });
    println!("  sudo tuxjail export {} <cmd> make a Linux command available on FreeTNU", name);
    0
}

/// pacman in a subsystem: a mirror (none is chosen in the archive), and no
/// looking for the partition the packages go to: in a changed root there is none.
fn pacman(root: &str) {
    let _ = fs::write(&format!("{}/etc/pacman.d/mirrorlist", root), format!("# written by tuxjail\nServer = {}/$repo/os/$arch\n", ARCH_MIRROR).as_bytes());
    let conf = format!("{}/etc/pacman.conf", root);
    if let Ok(t) = fs::read_to_string(&conf) { let _ = fs::write(&conf, t.replace("\nCheckSpace", "\n#CheckSpace").as_bytes()); }
}

fn pkg(args: &[String]) -> i32 {
    let Some(name) = args.first() else { return die("usage: tuxjail pkg <name> <package manager arguments...>") };
    if !is_root() { return die("the package manager requires root (sudo tuxjail pkg ...)"); }
    if !installed(name) { return die(&format!("no subsystem named '{}' (tuxjail list)", name)); }
    let kind = conf_get(name, "pkg").unwrap_or_default();
    let mut argv: Vec<String> = match kind.as_str() {
        "apk" => vec![String::from("/sbin/apk")],
        "apt" => vec![String::from("/usr/bin/apt-get")],
        "pacman" => vec![String::from("/usr/bin/pacman")],
        _ => return die("this subsystem has no known package manager; use: tuxjail run <name> -- <command>"),
    };
    let rest = &args[1..];
    // friendly verbs
    let mapped: Vec<String> = match (kind.as_str(), rest.first().map(|s| s.as_str())) {
        ("apk", Some("install")) => { let mut v = vec![String::from("add")]; v.extend_from_slice(&rest[1..]); v }
        ("apk", Some("remove")) => { let mut v = vec![String::from("del")]; v.extend_from_slice(&rest[1..]); v }
        ("pacman", Some(v @ ("install" | "remove" | "update" | "upgrade" | "search"))) => {
            let a: &[&str] = match v { "install" => &["-S", "--needed", "--noconfirm"], "remove" => &["-Rs", "--noconfirm"], "update" => &["-Sy"], "upgrade" => &["-Syu", "--noconfirm"], _ => &["-Ss"] };
            a.iter().map(|s| String::from(*s)).chain(rest[1..].iter().cloned()).collect()
        }
        ("apt", Some("install")) => { let mut v = vec![String::from("install"), String::from("-y")]; v.extend_from_slice(&rest[1..]); v }
        _ => rest.to_vec(),
    };
    argv.extend(mapped);
    exec_in(name, &argv, true, Some(String::from("/")))
}

fn export(args: &[String]) -> i32 {
    if !is_root() { return die("exporting requires root"); }
    if args.len() < 2 { return die("usage: tuxjail export <name> <command> [host-name]"); }
    let (name, cmd) = (&args[0], &args[1]);
    if !installed(name) { return die(&format!("no subsystem named '{}' (tuxjail list)", name)); }
    let host = args.get(2).cloned().unwrap_or(String::from(cmd.rsplit('/').next().unwrap_or(cmd)));
    let r = root_of(name);
    let found = ["/usr/local/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin", "/usr/games"].iter().map(|d| format!("{}/{}", d, cmd)).find(|p| sys::lstat(&format!("{}{}", r, p)).is_ok());
    let Some(inner) = (if cmd.starts_with('/') { Some(cmd.clone()) } else { found }) else { return die(&format!("'{}' not found in subsystem '{}' (install it with: sudo tuxjail pkg {} install <package>)", cmd, name, name)) };
    let _ = fs::mkdir_p(EXPORT_DIR, 0o755);
    let path = format!("{}/{}", EXPORT_DIR, host);
    let script = format!("#!/bin/tsh\n# tuxjail export: {inner} from Linux subsystem '{name}'\nexec /usr/sbin/tuxjail run {name} -- {inner} \"$@\"\n");
    if let Err(e) = fs::write_mode(&path, script.as_bytes(), 0o755) { return die(&format!("{}: {}", path, sys::strerror(e))); }
    let _ = fs::append(&format!("{}/{}/exports", BASE, name), format!("{}\n", path).as_bytes());
    println!("exported {} → {} ({} on FreeTNU's PATH)", inner, path, host);
    0
}

fn export_apps(args: &[String]) -> i32 {
    if !is_root() { return die("exporting requires root"); }
    let Some(name) = args.first() else { return die("usage: tuxjail export-apps <name>") };
    if !installed(name) { return die(&format!("no subsystem named '{}' (tuxjail list)", name)); }
    let dir = format!("{}/usr/share/applications", root_of(name));
    let mut n = 0;
    let _ = fs::mkdir_p("/apps/.bin", 0o755);
    for e in fs::read_dir(&dir).unwrap_or_default() {
        if !e.name.ends_with(".desktop") { continue; }
        let t = fs::read_to_string(&format!("{}/{}", dir, e.name)).unwrap_or_default();
        if t.lines().any(|l| l == "NoDisplay=true") { continue; }
        let Some(exec) = t.lines().find_map(|l| l.strip_prefix("Exec=")) else { continue };
        let cmd: Vec<&str> = exec.split_whitespace().filter(|w| !w.starts_with('%')).collect();
        if cmd.is_empty() { continue; }
        let host = format!("{}", e.name.trim_end_matches(".desktop").to_lowercase().replace(' ', "-"));
        let script = format!("#!/bin/tsh\n# Linux app from tuxjail subsystem '{}': {}\nexec /usr/sbin/tuxjail run {} -- {} \"$@\"\n", name, t.lines().find_map(|l| l.strip_prefix("Name=")).unwrap_or(""), name, cmd.join(" "));
        let path = format!("/apps/.bin/{}", host);
        if fs::write_mode(&path, script.as_bytes(), 0o755).is_ok() { let _ = fs::append(&format!("{}/{}/exports", BASE, name), format!("{}\n", path).as_bytes()); println!("  {} → {}", host, cmd.join(" ")); n += 1; }
    }
    println!("{} application launcher(s) exported to /apps/.bin", n);
    0
}

fn remove(args: &[String]) -> i32 {
    if !is_root() { return die("removing requires root"); }
    let Some(name) = args.first() else { return die("usage: tuxjail remove <name>") };
    if !installed(name) { return die(&format!("no subsystem named '{}'", name)); }
    unmount_all(name);
    let still = fs::read_to_string("/proc/mounts").unwrap_or_default().lines().any(|l| l.split_whitespace().nth(1).map_or(false, |t| t.starts_with(&root_of(name))));
    if still { return die("some mounts are busy; close programs running in the subsystem and retry"); }
    for p in fs::read_to_string(&format!("{}/{}/exports", BASE, name)).unwrap_or_default().lines() { sys::unlink(p); }
    let _ = fs::remove_all(&format!("{}/{}", BASE, name));
    if fs::read_to_string(&format!("{}/default", BASE)).map(|d| d.trim() == name).unwrap_or(false) { sys::unlink(&format!("{}/default", BASE)); }
    println!("removed subsystem '{}'", name);
    0
}

fn list() -> i32 {
    let js = jails();
    if js.is_empty() { println!("No Linux subsystems installed. Try: sudo tuxjail install {}", DEFAULT); return 0; }
    let def = default_jail().unwrap_or_default();
    println!("{:<2}{:<16} {:<12} {:<6} {}", "", "NAME", "DISTRO", "PKG", "EXPORTS");
    for j in js {
        let ex = fs::read_to_string(&format!("{}/{}/exports", BASE, j)).unwrap_or_default().lines().count();
        println!("{:<2}{:<16} {:<12} {:<6} {}", if j == def { "*" } else { "" }, j, conf_get(&j, "distro").unwrap_or_default(), conf_get(&j, "pkg").unwrap_or_default(), ex);
    }
    0
}

fn status() -> i32 {
    println!("tuxjail: Linux binaries run natively on the FreeTNU kernel (Linux {} syscall ABI).", sys::MACHINE);
    let u = sys::uname();
    println!("  host kernel:     {} {} — inside a subsystem uname reports Linux", u.sysname, u.release);
    for (what, path, hint) in [
        ("graphics (fbdev)", "/dev/fb0", "Xorg with xf86-video-fbdev"),
        ("graphics (DRM)", "/dev/dri/card0", "Mesa/Wayland (needs a DRM driver)"),
        ("sound (ALSA)", "/dev/snd/controlC0", "PipeWire/PulseAudio (needs an audio driver)"),
        ("input (evdev)", "/dev/input/event0", "libinput"),
        ("network", "/proc/net/dev", "shared host TCP/IP stack"),
    ] {
        let ok = fs::exists(path);
        println!("  {:<17} {} {}", what, if ok { "\x1b[32mavailable\x1b[0m  " } else { "\x1b[33mnot present\x1b[0m" }, if ok { String::from(hint) } else { format!("({})", hint) });
    }
    println!("  devices present in the host /dev are shared with every subsystem automatically.");
    0
}

fn usage() -> i32 {
    println!("tuxjail 1.0.1 — Linux subsystem manager for FreeTNU\n");
    println!("  tuxjail available                         distributions that can be installed");
    println!("  sudo tuxjail install <distro> [name]      install a subsystem (arch, ubuntu, custom)");
    println!("  tuxjail list                              installed subsystems (* = default)");
    println!("  tuxjail shell [name]                      interactive shell as your user");
    println!("  tuxjail run [name] -- <cmd> [args]        run one Linux command");
    println!("  sudo tuxjail root [name]                  shell as root inside the subsystem");
    println!("  sudo tuxjail pkg <name> install|remove|... use the subsystem's package manager");
    println!("  sudo tuxjail export <name> <cmd> [as]     put a Linux command on the FreeTNU PATH");
    println!("  sudo tuxjail export-apps <name>           launchers for all its desktop applications");
    println!("  sudo tuxjail default <name>               choose the default subsystem");
    println!("  sudo tuxjail remove <name>                delete a subsystem");
    println!("  tuxjail status                            integration status (graphics, sound, input, network)\n");
    println!("Examples:  sudo tuxjail install arch && sudo tuxjail pkg arch install wine xfce4");
    println!("           sudo tuxjail export arch wine   →   wine app.exe");
    0
}

fn main() -> i32 {
    let a = env::args();
    let Some(cmd) = a.get(1).cloned() else { return usage() };
    let rest: Vec<String> = a[2..].to_vec();
    match cmd.as_str() {
        "available" => { for d in DISTROS { println!("{:<12} {}", d.id, d.desc); } 0 }
        "install" => install(&rest),
        "list" | "ls" => list(),
        "status" => status(),
        "shell" | "enter" | "root" => {
            let name = rest.first().cloned().or_else(default_jail);
            let Some(name) = name else { return die("no subsystems installed (sudo tuxjail install)") };
            exec_in(&name, &[], cmd == "root", None)
        }
        "run" | "exec" => {
            let (name, argv) = match rest.iter().position(|x| x == "--") {
                Some(0) => (default_jail(), rest[1..].to_vec()),
                Some(p) => (Some(rest[0].clone()), rest[p + 1..].to_vec()),
                None => (default_jail(), rest.clone()),
            };
            let Some(name) = name else { return die("no subsystems installed") };
            if argv.is_empty() { return die("usage: tuxjail run [name] -- <command> [args]"); }
            exec_in(&name, &argv, false, None)
        }
        "pkg" => pkg(&rest),
        "export" => export(&rest),
        "export-apps" => export_apps(&rest),
        "default" => {
            if !is_root() { return die("requires root"); }
            match rest.first() { Some(n) if installed(n) => { let _ = fs::write(&format!("{}/default", BASE), n.as_bytes()); 0 } _ => die("usage: tuxjail default <installed-name>") }
        }
        "remove" | "rm" | "delete" => remove(&rest),
        "umount" | "stop" => { if !is_root() { return die("requires root"); } for j in rest.iter().cloned().chain(if rest.is_empty() { jails() } else { Vec::new() }) { unmount_all(&j); } 0 }
        "help" | "-h" | "--help" => usage(),
        _ => { eprintln!("tuxjail: unknown command '{}'", cmd); usage(); 1 }
    }
}
