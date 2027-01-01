//! tpkg — the FreeTNU package manager (APT-like).
//!
//! * Type `app` packages install into /apps/<Name>/ (launchers are
//!   linked into /apps/.bin, which is on $PATH).
//! * Type `legacy` packages are classic POSIX software installed into the
//!   usual hierarchy (/bin, /usr/bin, /usr/share, ...).
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::collections::BTreeMap;
use tnu::{env, fs, sys, tar, util};
use tnu::util::vercmp;

tnu::entry!(main);

const STATE: &str = "/var/tpkg";
const SOURCES: &str = "/etc/tpkg/sources.list";

#[derive(Clone, Default, Debug)]
struct Pkg { name: String, version: String, kind: String, arch: String, depends: Vec<String>, desc: String, size: u64, disk: u64, sha256: String, filename: String, repo: String, app_name: String, section: String, /** what it is made from (alpine/..., cachyos/...) */ origin: String, /** names of packages whose place it takes */ replaces: Vec<String> }

fn parse_stanzas(text: &str) -> Vec<Pkg> {
    let mut out = Vec::new();
    for block in text.split("\n\n") {
        let mut p = Pkg::default();
        for l in block.lines() {
            let Some((k, v)) = l.split_once(':') else { continue };
            let v = v.trim().to_string();
            match k.trim() {
                "Package" => p.name = v, "Version" => p.version = v, "Type" => p.kind = v, "Architecture" => p.arch = v,
                "Depends" => p.depends = v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(),
                "Description" => p.desc = v, "Size" => p.size = v.parse().unwrap_or(0), "Installed-Size" => p.disk = v.parse::<u64>().unwrap_or(0) << 10, "SHA256" => p.sha256 = v,
                "Filename" => p.filename = v, "Origin" => p.origin = v, "Replaces" => p.replaces = v.split(',').map(|s| s.trim().to_string()).filter(|s| !s.is_empty()).collect(), "App-Name" => p.app_name = v, "Section" => p.section = v, _ => {}
            }
        }
        if !p.name.is_empty() { out.push(p); }
    }
    out
}

fn available() -> BTreeMap<String, Pkg> {
    let mut m: BTreeMap<String, Pkg> = BTreeMap::new();
    // the list of a repository that is no longer configured offers nothing
    let names: Vec<String> = sources().into_iter().map(|s| s.name).collect();
    for e in fs::read_dir(&format!("{}/lists", STATE)).unwrap_or_default() {
        let repo = e.name.trim_end_matches(".Packages").to_string();
        if !names.contains(&repo) { continue; }
        for mut p in parse_stanzas(&fs::read_to_string(&format!("{}/lists/{}", STATE, e.name)).unwrap_or_default()) {
            p.repo = repo.clone();
            match m.get(&p.name) { Some(old) if vercmp(&old.version, &p.version) != core::cmp::Ordering::Less => {} _ => { m.insert(p.name.clone(), p); } }
        }
    }
    m
}

fn installed() -> BTreeMap<String, Pkg> {
    let mut m = BTreeMap::new();
    for e in fs::read_dir(&format!("{}/installed", STATE)).unwrap_or_default() {
        if let Some(mut p) = parse_stanzas(&fs::read_to_string(&format!("{}/installed/{}/manifest", STATE, e.name)).unwrap_or_default()).into_iter().next() {
            p.repo = fs::read_to_string(&format!("{}/installed/{}/origin", STATE, e.name)).unwrap_or_default();
            m.insert(p.name.clone(), p);
        }
    }
    m
}

/// Names packages had before, and those they have now (openssh-server: openssh).
fn renamed(av: &BTreeMap<String, Pkg>) -> BTreeMap<String, String> { av.values().flat_map(|p| p.replaces.iter().map(move |r| (r.clone(), p.name.clone()))).collect() }

/// Is this one installed? Asked for every package of a transaction, so without
/// reading the whole database: with hundreds of packages that took minutes.
fn is_installed(name: &str) -> bool { fs::exists(&format!("{}/installed/{}/manifest", STATE, name)) }

/// A configured repository: `repo <name> <url> [suite] [options]`.
#[derive(Clone)]
struct Source { name: String, url: String, suite: String, insecure: bool }

fn sources() -> Vec<Source> {
    let mut v = Vec::new();
    let mut text = fs::read_to_string(SOURCES).unwrap_or_default();
    for e in fs::read_dir("/etc/tpkg/sources.list.d").unwrap_or_default() {
        if e.name.ends_with(".list") { text.push('\n'); text.push_str(&fs::read_to_string(&format!("/etc/tpkg/sources.list.d/{}", e.name)).unwrap_or_default()); }
    }
    for l in text.lines() {
        let l = l.trim(); if l.is_empty() || l.starts_with('#') { continue; }
        let f: Vec<&str> = l.split_whitespace().collect();
        if f.len() >= 3 && f[0] == "repo" {
            let suite = f.get(3).filter(|x| !x.starts_with('[')).map(|x| x.to_string()).unwrap_or(String::from("stable"));
            v.push(Source { name: f[1].to_string(), url: f[2].trim_end_matches('/').to_string(), suite, insecure: f.iter().any(|x| *x == "[insecure]" || *x == "[trusted]") });
        }
    }
    v
}

/// GitHub-hosted repositories keep the signed index in git and the
/// packages as release assets: github.com/<owner>/<repo>.
fn github(url: &str) -> Option<(String, String)> {
    let rest = url.strip_prefix("https://github.com/")?;
    let mut it = rest.trim_end_matches(".git").splitn(3, '/');
    Some((it.next()?.to_string(), it.next()?.to_string()))
}

fn index_url(s: &Source, file: &str) -> String {
    match github(&s.url) {
        Some((o, r)) => format!("https://raw.githubusercontent.com/{}/{}/main/dists/{}/{}", o, r, s.suite, file),
        None => format!("{}/{}", s.url, file),
    }
}

fn package_url(s: &Source, filename: &str) -> String {
    if filename.starts_with("https://") || filename.starts_with("http://") { return filename.to_string(); }
    match github(&s.url) {
        Some((o, r)) => format!("https://github.com/{}/{}/releases/download/{}", o, r, filename),
        None => format!("{}/{}", s.url, filename),
    }
}

fn fetch(url: &str) -> Result<Vec<u8>, String> {
    if let Some(p) = url.strip_prefix("file://") { return fs::read(p).map_err(|e| format!("{}: {}", p, sys::strerror(e))); }
    let tmp = fs::temp_file("tpkg", 0o600).map_err(|e| format!("/tmp: {}", sys::strerror(e)))?;
    let r = fetch_to(url, &tmp).and_then(|_| fs::read(&tmp).map_err(|e| format!("{}: {}", tmp, sys::strerror(e))));
    sys::unlink(&tmp);
    r
}

/// Download into a file.
fn fetch_to(url: &str, to: &str) -> Result<(), String> {
    if url.starts_with("https://") || url.starts_with("http://") {
        // TLS comes from curl (universev2 package, preinstalled in the base system)
        if let Some(curl) = tnu::process::find_in_path("curl") {
            let code = match tnu::process::spawn(&curl, &["curl", "-fsSL", "--retry", "3", "--connect-timeout", "15", "--speed-limit", "200", "--speed-time", "60", "-A", "tpkg/0.2 (FreeTNU)", "-o", to, url], &env::vars()) {
                Ok(pid) => tnu::process::wait(pid), Err(e) => return Err(format!("{}: cannot start curl: {}", url, sys::strerror(e))),
            };
            if code != 0 { sys::unlink(to); }
            return match code {
                0 => Ok(()),
                22 => Err(format!("{}: HTTP error (not found?)", url)),
                6 => Err(format!("{}: could not resolve host (is the network up? try: dhclient)", url)),
                7 => Err(format!("{}: could not connect", url)),
                28 => Err(format!("{}: no answer (timeout)", url)),
                23 => Err(format!("{}: could not be written (disk full?)", url)),
                c => Err(format!("{}: download failed (curl exit {})", url, c)),
            };
        }
        if let Some(rest) = url.strip_prefix("http://") { return store(to, &http_get(rest)?); }
        return Err(String::from("https needs curl: install it with 'tpkg install curl' from a local repository"));
    }
    Err(format!("unsupported URL scheme: {}", url))
}

/// Minimal native HTTP/1.1 client (plain http mirrors, no curl needed).
fn http_get(rest: &str) -> Result<Vec<u8>, String> {
    let (hostport, path) = match rest.find('/') { Some(i) => (&rest[..i], &rest[i..]), None => (rest, "/") };
    let (h, port) = match hostport.rsplit_once(':') { Some((h, p)) => (h, p.parse().unwrap_or(80)), None => (hostport, 80) };
    let fd = tnu::net::tcp_connect(h, port)?;
    let req = format!("GET {} HTTP/1.1\r\nHost: {}\r\nUser-Agent: tpkg/0.2 (FreeTNU)\r\nConnection: close\r\n\r\n", path, hostport);
    tnu::net::write_all(fd, req.as_bytes());
    let mut data = Vec::new(); let mut b = vec![0u8; 65536];
    loop { let n = sys::read(fd, &mut b); if n <= 0 { break; } data.extend_from_slice(&b[..n as usize]); }
    sys::close(fd);
    let hend = data.windows(4).position(|w| w == b"\r\n\r\n").ok_or("malformed HTTP response")?;
    let head = String::from_utf8_lossy(&data[..hend]).into_owned();
    let status: u32 = head.split_whitespace().nth(1).and_then(|c| c.parse().ok()).unwrap_or(0);
    if (300..400).contains(&status) {
        if let Some(loc) = head.lines().find_map(|l| l.strip_prefix("Location: ").or_else(|| l.strip_prefix("location: "))) { return fetch(loc.trim()); }
    }
    if status != 200 { return Err(format!("HTTP {}", status)); }
    let body = data[hend + 4..].to_vec();
    if !head.to_ascii_lowercase().contains("transfer-encoding: chunked") { return Ok(body); }
    let mut out = Vec::new(); let mut i = 0;
    while i < body.len() {
        let Some(e) = body[i..].windows(2).position(|w| w == b"\r\n") else { break };
        let sz = usize::from_str_radix(core::str::from_utf8(&body[i..i + e]).unwrap_or("0").split(';').next().unwrap_or("0").trim(), 16).unwrap_or(0);
        if sz == 0 { break; }
        let st = i + e + 2; out.extend_from_slice(&body[st..(st + sz).min(body.len())]); i = st + sz + 2;
    }
    Ok(out)
}

/// Check `Packages.sig` (hex Ed25519 signature) against /etc/tpkg/keys/*.pub.
fn verify_index(data: &[u8], sig_hex: &str) -> Option<String> {
    let sig = tnu::sign::hex_decode(sig_hex.split_whitespace().next().unwrap_or(""))?;
    for e in fs::read_dir("/etc/tpkg/keys").unwrap_or_default() {
        let Ok(k) = fs::read_to_string(&format!("/etc/tpkg/keys/{}", e.name)) else { continue };
        let Some(kb) = tnu::sign::hex_decode(k.lines().find(|l| !l.starts_with('#')).unwrap_or("")) else { continue };
        let Ok(kb): Result<[u8; 32], _> = kb.try_into() else { continue };
        if tnu::sign::verify(&kb, data, &sig) { return Some(e.name.clone()); }
    }
    None
}

fn need_root() -> bool { if sys::geteuid() != 0 { eprintln!("tpkg: this operation requires root (try: sudo tpkg ...)"); return false; } true }

fn confirm(yes: bool, q: &str) -> bool {
    if yes { return true; }
    print!("{} [Y/n] ", q); tnu::io::flush();
    let a = tnu::io::read_line_stdin().unwrap_or_default();
    let a = a.trim().to_lowercase();
    a.is_empty() || a == "y" || a == "yes" || a == "s" || a == "si"
}

fn update() -> i32 {
    if !need_root() { return 1; }
    let _ = fs::mkdir_p(&format!("{}/lists", STATE), 0o755);
    let mut st = 0;
    for src in sources() {
        let url = index_url(&src, "Packages");
        match fetch(&url) {
            Ok(d) => {
                let remote = !src.url.starts_with("file://");
                match fetch(&index_url(&src, "Packages.sig")) {
                    Ok(sig) => match verify_index(&d, &String::from_utf8_lossy(&sig)) {
                        Some(k) => println!("\x1b[32mSig\x1b[0m {}: good Ed25519 signature ({})", src.name, k),
                        None => { println!("\x1b[31mErr\x1b[0m {}: BAD signature on the package index, ignoring repository", src.name); st = 1; continue; }
                    },
                    Err(_) if remote && !src.insecure => { println!("\x1b[31mErr\x1b[0m {}: index is not signed (add [insecure] to trust it)", src.name); st = 1; continue; }
                    Err(_) => {}
                }
                let n = parse_stanzas(&String::from_utf8_lossy(&d)).len();
                let _ = fs::write(&format!("{}/lists/{}.Packages", STATE, src.name), &d);
                println!("\x1b[32mHit\x1b[0m {} {} {} [{} packages]", src.name, src.url, src.suite, n);
            }
            Err(e) => { println!("\x1b[31mErr\x1b[0m {} {}: {}", src.name, src.url, e); st = 1; }
        }
    }
    let up = upgradable().len();
    // "up to date" would be a guess when a list could not be read
    if st != 0 { println!("Some package lists could not be updated: the previous ones are used, where there are any."); return st; }
    println!("Reading package lists... Done");
    if up > 0 { println!("{} package(s) can be upgraded. Run 'tpkg list --upgradable' to see them.", up); } else { println!("All packages are up to date."); }
    st
}

fn upgradable() -> Vec<(Pkg, Pkg)> {
    let av = available();
    installed().into_values().filter_map(|i| av.get(&i.name).filter(|a| vercmp(&a.version, &i.version) == core::cmp::Ordering::Greater).map(|a| (i, a.clone()))).collect()
}

fn resolve(names: &[String], av: &BTreeMap<String, Pkg>, inst: &BTreeMap<String, Pkg>) -> Result<Vec<Pkg>, String> {
    let mut order: Vec<Pkg> = Vec::new();
    fn visit(n: &str, av: &BTreeMap<String, Pkg>, inst: &BTreeMap<String, Pkg>, order: &mut Vec<Pkg>, stack: &mut Vec<String>, explicit: bool) -> Result<(), String> {
        let n = n.split_whitespace().next().unwrap_or(n);
        if order.iter().any(|p| p.name == n) { return Ok(()); }
        if !explicit && inst.contains_key(n) { return Ok(()); }
        if stack.iter().any(|s| s == n) { return Ok(()); }
        let p = match av.get(n) { Some(p) => p, None => {
            // by the name it had before
            let new = av.values().find(|p| p.replaces.iter().any(|r| r == n)).ok_or_else(|| format!("unable to locate package {}", n))?;
            return visit(&new.name, av, inst, order, stack, explicit);
        } };
        stack.push(n.to_string());
        for d in &p.depends { visit(d, av, inst, order, stack, false)?; }
        stack.pop();
        order.push(p.clone());
        Ok(())
    }
    for n in names { visit(n, av, inst, &mut order, &mut Vec::new(), true)?; }
    Ok(order)
}

/// Libraries change what they offer from one version to the next, and the
/// packages of a repository are made for each other: whatever the new ones
/// need becomes as new as they are, and so does whoever uses what changes.
fn together(plan: &mut Vec<Pkg>, av: &BTreeMap<String, Pkg>, inst: &BTreeMap<String, Pkg>) {
    let newer = |n: &str| -> Option<Pkg> { let (a, i) = (av.get(n)?, inst.get(n)?); if vercmp(&a.version, &i.version) == core::cmp::Ordering::Greater { Some(a.clone()) } else { None } };
    let mut have: tnu::collections::BTreeSet<String> = plan.iter().map(|p| p.name.clone()).collect();
    loop {
        let mut more: Vec<Pkg> = Vec::new();
        for p in plan.iter() { for d in &p.depends { if !have.contains(d) { if let Some(n) = newer(d) { have.insert(n.name.clone()); more.push(n); } } } }
        for i in inst.values() {
            if have.contains(&i.name) || !i.depends.iter().any(|d| plan.iter().any(|p| p.name == *d && inst.contains_key(d) && newer(d).is_some())) { continue; }
            if let Some(n) = newer(&i.name) { have.insert(n.name.clone()); more.push(n); }
        }
        if more.is_empty() { break; }
        // what they need that is not there yet
        let names: Vec<String> = more.iter().map(|p| p.name.clone()).collect();
        for p in resolve(&names, av, inst).unwrap_or_default() { if have.insert(p.name.clone()) || names.contains(&p.name) { plan.push(p); } }
    }
}

/// What is known of a package before its first file: the manifest and the
/// script. With `conf`, the whole archive is looked through for configuration
/// files, and their checksums come along.
struct Head { pkg: Pkg, man: Vec<u8>, post: Option<Vec<u8>>, conf: Vec<(String, String)> }
fn head(path: &str, conf: bool) -> Result<Head, String> {
    let mut r = tnu::inflate::Reader::open(path).map_err(String::from)?;
    let mut t = tar::Stream::new(&mut r);
    let (mut man, mut post, mut list) = (None, None, Vec::new());
    while let Some((e, _)) = t.next().map_err(String::from)? {
        if e.path == "TPKG/manifest" { man = Some(t.whole().map_err(String::from)?); }
        else if e.path == "TPKG/postinst" { post = Some(t.whole().map_err(String::from)?); }
        else if let Some(rel) = e.path.strip_prefix("files/") {
            // (the packages of the repository begin with what is about them)
            if !conf && man.is_some() { break; }
            let dest = format!("/{}", rel);
            if !matches!(e.kind, b'1' | b'2' | b'5') && is_conf(&dest) { list.push((dest, tnu::sha256::hex(&t.whole().map_err(String::from)?))); }
        }
    }
    let man = man.ok_or("not a tpkg package (missing TPKG/manifest)")?;
    let pkg = parse_stanzas(&String::from_utf8_lossy(&man)).into_iter().next().ok_or("invalid manifest")?;
    Ok(Head { pkg, man, post, conf: list })
}

/// Unpack a file of an archive to `dest`, a piece at a time; the checksum when
/// it is wanted.
fn unpack(t: &mut tar::Stream, dest: &str, mode: u32, buf: &mut [u8], hash: bool) -> Result<String, String> {
    let bad = |er: i64| format!("{}: {}", dest, if er == -5 { "cannot write (disk full?)" } else { sys::strerror(er) });
    let f = fs::File::create(dest, mode).map_err(bad)?;
    let mut h = tnu::sha256::Sha256::new();
    loop {
        let n = t.body(buf).map_err(|e| format!("{}: {}", dest, e))?;
        if n == 0 { break; }
        if hash { h.update(&buf[..n]); }
        if !f.write(&buf[..n]) { return Err(bad(-5)); }
    }
    Ok(if hash { h.finish().iter().map(|b| format!("{:02x}", b)).collect() } else { String::new() })
}

fn install_archive(path: &str, origin: &str) -> Result<Pkg, String> {
    let mut h = head(path, false)?;
    if is_installed(&h.pkg.name) || fs::exists(KEPT) { h = head(path, true)?; }
    let p = h.pkg;
    if !p.arch.is_empty() && p.arch != sys::MACHINE && p.arch != "all" { return Err(format!("{}: architecture {} not supported", p.name, p.arch)); }
    let app_dir = format!("/apps/{}", if p.app_name.is_empty() { cap(&p.name) } else { p.app_name.clone() });
    let root = if p.kind == "app" { app_dir.clone() } else { String::new() };
    // configuration the administrator changed stays (the package's own version
    // goes next to it as FILE.tpkg-new); the rest of a previous version goes first
    let mine = edited_conf(&p.name, &h.conf);
    if is_installed(&p.name) { remove_files_except(&p.name, false, &mine)?; }
    let mut files = Vec::new();
    let mut conf = String::new();
    let one = root.is_empty() && tnu::merge::done();
    let mut post = h.post;
    let mut buf = vec![0u8; 1 << 18];
    let mut r = tnu::inflate::Reader::open(path).map_err(String::from)?;
    let mut t = tar::Stream::new(&mut r);
    while let Some((e, _)) = t.next().map_err(|e| format!("{}: {}", p.name, e))? {
        if e.path == "TPKG/postinst" { post = Some(t.whole().map_err(String::from)?); continue; }
        let Some(rel) = e.path.strip_prefix("files/") else { continue };
        if rel.is_empty() { continue; }
        let named = format!("{}/{}", root, rel.trim_end_matches('/'));
        // (/bin and /usr/sbin are /usr/bin: one file, one name)
        let dest = if one { tnu::merge::place(&named) } else { named.clone() };
        match e.kind {
            b'5' => {
                let new = sys::lstat(&dest).is_err();
                let _ = fs::mkdir_p(&dest, 0o755);
                if new && (e.uid != 0 || e.gid != 0 || e.mode & 0o7777 != 0o755) { sys::lchown(&dest, e.uid, e.gid); sys::chmod(&dest, e.mode & 0o7777); }
            }
            b'2' => {
                let _ = fs::mkdir_p(&fs::dirname(&dest), 0o755);
                if sys::lstat(&dest).map(|s| s.is_dir()).unwrap_or(false) { continue; } // keep real directories
                let Some((dest, text)) = (if one { tnu::merge::link(&named, &e.link) } else { Some((dest, e.link.clone())) }) else { continue };
                clear(&dest); sys::symlink(&text, &dest); files.push(dest);
            }
            b'1' => {
                let target = format!("{}/{}", root, e.link.trim_start_matches("./").strip_prefix("files/").unwrap_or(&e.link));
                let target = if one { tnu::merge::place(&target) } else { target };
                if target == dest { continue; }
                let _ = fs::mkdir_p(&fs::dirname(&dest), 0o755);
                clear(&dest);
                if sys::link(&target, &dest) < 0 { if let Ok(d) = fs::read(&target) { let _ = fs::write_mode(&dest, &d, e.mode & 0o7777); } }
                files.push(dest);
            }
            _ => {
                fs::mkdir_p(&fs::dirname(&dest), 0o755).map_err(|er| format!("{}: {}", dest, sys::strerror(er)))?;
                let keep = mine.contains(&dest);
                // always a new inode, as dpkg and apk do: never write through a
                // symlink (e.g. /bin/bash -> tsh) or into a hard link shared with
                // other names (FreeTNU's multi-call coreutils: /usr/bin/groups
                // from shadow would otherwise replace every coreutils command)
                let to = if keep { println!("  {}: changed on this system, kept (new version: {}.tpkg-new)", dest, dest); format!("{}.tpkg-new", dest) } else { clear(&dest); dest.clone() };
                let sum = unpack(&mut t, &to, e.mode & 0o7777, &mut buf, is_conf(&dest))?;
                if is_conf(&dest) { conf.push_str(&format!("{}  {}\n", sum, dest)); }
                // (what a daemon's user has to own; first this, chown takes set-user-id away)
                if e.uid != 0 || e.gid != 0 { sys::lchown(&to, e.uid, e.gid); }
                sys::chmod(&to, e.mode & 0o7777);
                if !keep && !e.caps.is_empty() { sys::setxattr(&dest, "security.capability", &e.caps, 0, true); }
                files.push(dest);
            }
        }
    }
    if p.kind == "app" {
        tnu::apps::migrate();
        for b in fs::read_dir(&format!("{}/bin", app_dir)).unwrap_or_default() {
            let link = format!("/apps/.bin/{}", b.name);
            sys::unlink(&link);
            sys::symlink(&format!("{}/bin/{}", app_dir, b.name), &link);
            files.push(link);
        }
        files.push(app_dir.clone());
    }
    for f in &files { mark_triggers(f); }
    bus_rules(&files);
    owned(|m| for f in &files { *m.entry(f.clone()).or_insert(0) += 1; });
    let db = format!("{}/installed/{}", STATE, p.name);
    let _ = fs::mkdir_p(&db, 0o755);
    let _ = fs::write(&format!("{}/manifest", db), &h.man);
    let _ = fs::write(&format!("{}/files", db), (files.join("\n") + "\n").as_bytes());
    let _ = fs::write(&format!("{}/origin", db), origin.as_bytes());
    if conf.is_empty() { sys::unlink(&format!("{}/conffiles", db)); } else { let _ = fs::write(&format!("{}/conffiles", db), conf.as_bytes()); }
    if let Some(post) = post {
        if let Err(e) = fs::run_script("postinst", &post) { eprintln!("tpkg: {}: the setup script did not run: {}", p.name, sys::strerror(e)); }
    }
    Ok(p)
}

fn cap(s: &str) -> String { let mut c = s.chars(); match c.next() { Some(f) => f.to_uppercase().collect::<String>() + c.as_str(), None => String::new() } }

/// Files the administrator may edit. Units are not: bootd keeps its enable
/// state elsewhere, and a new version of a daemon may need its new unit.
fn is_conf(path: &str) -> bool { path.starts_with("/etc/") && !path.starts_with("/etc/bootd/services/") && !path.starts_with("/etc/init.d/") }

/// Configuration files of a package that differ from what the package shipped.
/// The checksums at install time are in installed/NAME/conffiles; without a
/// record (installed by an older tpkg) every difference counts as an edit.
fn edited_conf(name: &str, new: &[(String, String)]) -> Vec<String> {
    let kept = fs::read_to_string(KEPT).unwrap_or_default();
    if !is_installed(name) { return if kept.is_empty() { Vec::new() } else { new.iter().filter(|(f, _)| kept.lines().any(|k| k == f)).map(|(f, _)| f.clone()).collect() }; }
    let rec = fs::read_to_string(&format!("{}/installed/{}/conffiles", STATE, name)).unwrap_or_default();
    new.iter().filter_map(|(dest, sum)| {
        if sys::lstat(dest).map(|s| !s.is_file()).unwrap_or(true) { return None; }
        let now = tnu::sha256::hex(&fs::read(dest).ok()?);
        let shipped = rec.lines().find_map(|l| l.split_once("  ").filter(|(_, f)| f == dest).map(|(h, _)| h));
        if now == *sum || shipped == Some(now.as_str()) { None } else { Some(dest.clone()) }
    }).collect()
}

/// Those of an installed package somebody has changed.
fn changed_conf(name: &str) -> Vec<String> {
    fs::read_to_string(&format!("{}/installed/{}/conffiles", STATE, name)).unwrap_or_default().lines().filter_map(|l| l.split_once("  "))
        .filter(|(h, f)| sys::lstat(f).is_ok_and(|s| s.is_file()) && fs::read(f).is_ok_and(|d| tnu::sha256::hex(&d) != *h)).map(|(_, f)| String::from(f)).collect()
}
/// Settings that outlived their package (tpkg rebase): the next one that brings
/// such a file finds it changed.
const KEPT: &str = "/var/tpkg/rebase-kept";

/// A configuration file as its package installed it (false when it was edited,
/// is missing or belongs to no package).
fn pristine(path: &str) -> bool {
    let Ok(d) = fs::read(path) else { return false };
    let line = format!("{}  {}", tnu::sha256::hex(&d), path);
    installed().keys().any(|n| fs::read_to_string(&format!("{}/installed/{}/conffiles", STATE, n)).unwrap_or_default().lines().any(|l| l == line))
}

fn remove_files(name: &str, verbose: bool) -> Result<usize, String> { remove_files_except(name, verbose, &[]) }

fn remove_files_except(name: &str, verbose: bool, keep: &[String]) -> Result<usize, String> {
    let db = format!("{}/installed/{}", STATE, name);
    let list = fs::read_to_string(&format!("{}/files", db)).map_err(|_| format!("package {} is not installed", name))?;
    let mut n = 0;
    let mut dirs = Vec::new();
    let base = fs::exists("/var/tpkg/rebase") && rebase::manifest_origin(&db).starts_with("alpine/");
    for f in list.lines().rev() {
        if f.is_empty() || keep.iter().any(|k| k == f) { continue; }
        // (what an old package has in /var stays where a new base comes in:
        // snapshots do not hold it, and who goes back needs it)
        if base && f.starts_with("/var/") { continue; }
        if fs::is_dir(f) && sys::lstat(f).map(|s| !s.is_link()).unwrap_or(false) { dirs.push(f.to_string()); continue; }
        // another package may have the same file
        let others = owned(|m| match m.get_mut(f) { Some(k) if *k > 1 => { *k -= 1; true } _ => { m.remove(f); false } });
        if others { continue; }
        // the base system's own file takes its place in one step
        let gone = if sys::rename(&format!("{}{}", BASE, f), f) >= 0 { true } else { sys::unlink(f) == 0 };
        if gone { n += 1; mark_triggers(f); if verbose { println!("  removed {}", f); } }
    }
    // a system from before base files were kept
    if sys::lstat("/bin/sh").is_err() { sys::symlink("tsh", "/bin/sh"); }
    // (an application has its directory to itself; elsewhere one that stands in
    // the place of a file or a link is somebody's own)
    for d in dirs { if d.starts_with("/apps/") { let _ = fs::remove_all(&d); } }
    Ok(n)
}

/// The services of a package that goes stop before their files do.
fn stop_services(name: &str) {
    for f in fs::read_to_string(&format!("{}/installed/{}/files", STATE, name)).unwrap_or_default().lines() {
        let Some(u) = f.strip_prefix("/etc/bootd/services/").and_then(|u| u.strip_suffix(".service")) else { continue };
        tnu::process::output_all(&["bootctl", "disable", "--now", u.trim_start_matches(|c: char| c.is_ascii_digit()).trim_start_matches('-')]);
    }
}

fn auto_snapshot(what: &str) {
    let conf = fs::read_to_string("/etc/tpkg/tpkg.conf").unwrap_or_default();
    if conf.lines().any(|l| l.trim() == "AutoSnapshot=yes") {
        print!("Creating pre-transaction snapshot ");
        match tnu::snap::create(&format!("pre-{}", what), "pre-tpkg", &format!("before tpkg {}", what), |_| { print!("."); tnu::io::flush(); }) {
            Ok(s) => println!(" #{}", s.id), Err(e) => println!(" failed: {}", e),
        }
    }
}

// ------------------------------------------------------------------ triggers
//
// What has to be made anew after packages change: the users of daemons and
// their directories, the loader's list of libraries, GSettings schemas (GTK,
// GLib programs abort without them), the MIME database (KDE file types),
// fonts, GDK pixbuf loaders, GIO modules, desktop files.
const TRIGGERS: &[(&str, &[&str])] = &[
    ("/usr/lib/sysusers.d/", &["systemd-sysusers"]),
    ("/usr/lib/tmpfiles.d/", &["systemd-tmpfiles", "--create"]),
    ("/usr/lib/lib", &["ldconfig"]),
    ("/usr/share/glib-2.0/schemas/", &["glib-compile-schemas", "/usr/share/glib-2.0/schemas"]),
    ("/usr/share/mime/packages/", &["update-mime-database", "/usr/share/mime"]),
    ("/usr/share/fonts/", &["fc-cache", "-s"]),
    ("/usr/lib/gdk-pixbuf-2.0/2.10.0/loaders/", &["gdk-pixbuf-query-loaders", "--update-cache"]),
    ("/usr/lib/gio/modules/", &["gio-querymodules", "/usr/lib/gio/modules"]),
    ("/usr/share/applications/", &["update-desktop-database", "-q", "/usr/share/applications"]),
];
/// Icon themes a transaction touched: GTK programs read thousands of
/// directories at every start when a theme has no cache.
static THEMES: Themes = Themes(core::cell::RefCell::new(tnu::collections::BTreeSet::new()));
struct Themes(core::cell::RefCell<tnu::collections::BTreeSet<String>>);
unsafe impl Sync for Themes {} // tpkg has one thread
static TRIGGERED: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
fn mark_triggers(path: &str) {
    if let Some((t, _)) = path.strip_prefix("/usr/share/icons/").and_then(|r| r.split_once('/')) { if !THEMES.0.borrow().contains(t) { THEMES.0.borrow_mut().insert(String::from(t)); } }
    for (i, (prefix, _)) in TRIGGERS.iter().enumerate() {
        if path.starts_with(prefix) { TRIGGERED.fetch_or(1 << i, core::sync::atomic::Ordering::Relaxed); }
    }
}
/// Who may take which name on the system's bus is written in files of packages.
/// The bus has read them when it started: it is told at once, since the setup
/// script of this package or of the next one may start such a service (avahi).
fn bus_rules(files: &[String]) {
    if !files.iter().any(|f| f.contains("/dbus-1/system.d/")) || !fs::exists("/run/dbus/system_bus_socket") { return; }
    let Some(bin) = tnu::process::find_in_path("dbus-send") else { return };
    if let Ok(pid) = tnu::process::spawn(&bin, &["dbus-send", "--system", "--type=method_call", "--dest=org.freedesktop.DBus", "/", "org.freedesktop.DBus.ReloadConfig"], &env::vars()) { tnu::process::wait(pid); }
}
fn run_triggers() {
    let set = TRIGGERED.swap(0, core::sync::atomic::Ordering::Relaxed);
    run_trigger_set(set);
}
/// `tpkg triggers`: rebuild every cache (after packages were unpacked
/// without tpkg, e.g. preinstalled in the image).
fn all_triggers() -> i32 {
    if !need_root() { return 1; }
    run_trigger_set(u32::MAX);
    sys::unlink(&format!("{}/triggers-pending", STATE));
    0
}
fn run_trigger_set(set: u32) {
    // update-mime-database would sync the disk after each of its thousands of
    // files (many minutes for a desktop); once at the end is as safe
    let mut vars = env::vars();
    vars.push(String::from("PKGSYSTEM_ENABLE_FSYNC=0"));
    for (i, (prefix, cmd)) in TRIGGERS.iter().enumerate() {
        if set & (1 << i) == 0 || !fs::is_dir(&prefix[..prefix.rfind('/').unwrap_or(0)]) { continue; }
        let Some(bin) = tnu::process::find_in_path(cmd[0]) else { continue };
        println!("Processing triggers: {}", cmd.join(" "));
        progress_text(&format!("updating the caches ({})", cmd[0]));
        if let Ok(pid) = tnu::process::spawn(&bin, cmd, &vars) { tnu::process::wait(pid); }
    }
    if set == u32::MAX { for e in fs::read_dir("/usr/share/icons").unwrap_or_default() { THEMES.0.borrow_mut().insert(e.name); } }
    let themes = core::mem::take(&mut *THEMES.0.borrow_mut());
    if let Some(bin) = tnu::process::find_in_path("gtk-update-icon-cache") {
        for t in &themes {
            let dir = format!("/usr/share/icons/{}", t);
            if !fs::exists(&format!("{}/index.theme", dir)) { if fs::is_dir(&dir) { sys::unlink(&format!("{}/icon-theme.cache", dir)); let _ = sys::rmdir(&dir); } continue; }
            progress_text("updating the caches (icons)");
            if let Ok(pid) = tnu::process::spawn(&bin, &["gtk-update-icon-cache", "-q", "-t", "-f", &dir], &vars) { tnu::process::wait(pid); }
        }
    }
    if set != 0 || !themes.is_empty() { sys::sync(); }
}

fn install(names: &[String], yes: bool, reinstall: bool, only_download: bool) -> i32 {
    let r = install_inner(names, yes, reinstall, only_download);
    run_triggers();
    r
}

/// For programs that show the progress in their own way (tnu-setup): they name
/// a file in $TPKG_PROGRESS and read one line of text from it.
fn progress(what: &str, i: usize, n: usize, name: &str) { progress_text(&format!("{} {} of {} ({})", what, i, n, name)); }
fn progress_text(t: &str) {
    if let Some(f) = env::var("TPKG_PROGRESS") { let _ = tnu::bootd::put(&f, format!("{}\n", t).as_bytes(), 0o644); }
}

fn cache_path(p: &Pkg) -> String { format!("{}/cache/{}", STATE, p.filename.rsplit('/').next().unwrap_or(&p.filename)) }

/// Is this file what the signed list says? (Hashed while it is read.)
fn verified(p: &Pkg, path: &str) -> bool {
    let Ok(f) = fs::File::open(path) else { return false };
    if p.sha256.is_empty() { return true; }
    let mut h = tnu::sha256::Sha256::new();
    let mut b = vec![0u8; 1 << 18];
    loop { let n = sys::read(f.fd, &mut b); if n < 0 { return false; } if n == 0 { break; } h.update(&b[..n as usize]); }
    h.finish().iter().map(|b| format!("{:02x}", b)).collect::<String>() == p.sha256
}

/// Bring a package into the cache unless it is there with the right checksum.
fn download(p: &Pkg, url: &str) -> Result<(), String> {
    let dst = cache_path(p);
    if fs::exists(&dst) {
        if !p.sha256.is_empty() && verified(p, &dst) { return Ok(()); }
        sys::unlink(&dst);
    }
    // straight into the cache, under another name until it is proven
    let _ = fs::mkdir_p(&fs::dirname(&dst), 0o755);
    let part = format!("{}.part", dst);
    fetch_to(url, &part)?;
    if !verified(p, &part) { sys::unlink(&part); return Err(format!("checksum mismatch for {}", p.name)); }
    let r = sys::rename(&part, &dst);
    if r < 0 { return Err(format!("{}: {}", dst, sys::strerror(r as i64))); }
    Ok(())
}

/// Fetch what is missing from the cache eight at a time over connections that
/// stay open: a desktop is hundreds of files. What does not arrive or does not
/// match is left to `download`, which says why.
fn prefetch(plan: &[Pkg], urls: &[String]) {
    let Some(curl) = tnu::process::find_in_path("curl") else { return };
    let todo: Vec<(&Pkg, &String)> = plan.iter().zip(urls).filter(|(p, u)| u.starts_with("http") && !fs::exists(&cache_path(p))).collect();
    if todo.len() < 2 { return; }
    let _ = fs::mkdir_p(&format!("{}/cache", STATE), 0o755);
    let (mut done, mut bytes) = (0, 0u64);
    let total: u64 = todo.iter().map(|(p, _)| p.size).sum();
    for some in todo.chunks(24) {
        progress("downloading", done + 1, todo.len(), &some[0].0.name);
        let parts: Vec<String> = some.iter().map(|(p, _)| format!("{}.part", cache_path(p))).collect();
        let mut argv = vec!["curl", "-fsL", "--parallel", "--parallel-max", "8", "--retry", "3", "--connect-timeout", "15", "--speed-limit", "200", "--speed-time", "60", "-A", "tpkg/0.2 (FreeTNU)"];
        for ((_, u), f) in some.iter().zip(&parts) { argv.extend(["-o", f.as_str(), u.as_str()]); }
        if let Ok(pid) = tnu::process::spawn(&curl, &argv, &env::vars()) { tnu::process::wait(pid); }
        for ((p, _), f) in some.iter().zip(&parts) {
            if verified(p, f) && sys::rename(f, &cache_path(p)) >= 0 {
                bytes += p.size;
                println!("Get: {} {} [{}] \x1b[32m✓ verified\x1b[0m", p.name, p.version, util::human_size(p.size));
            } else { sys::unlink(f); }
        }
        done += some.len();
        println!("     {} of {} packages, {} of {}", done, todo.len(), util::human_size(bytes), util::human_size(total));
    }
}

fn store(dst: &str, data: &[u8]) -> Result<(), String> {
    let _ = fs::mkdir_p(&fs::dirname(dst), 0o755);
    tnu::bootd::put(dst, data, 0o644).map_err(|e| format!("{}: {}", dst, if e == -5 { "cannot write (disk full?)" } else { sys::strerror(e) }))
}

fn install_inner(names: &[String], yes: bool, reinstall: bool, only_download: bool) -> i32 {
    // -q: the caller has shown the plan already
    let brief = yes && env::args().iter().any(|a| a == "-q" || a == "--quiet");
    if !need_root() { return 1; }
    let mut local: Vec<String> = names.iter().filter(|n| n.ends_with(".tpkg") || n.contains('/')).cloned().collect();
    let asked: Vec<&str> = names.iter().map(|s| s.as_str()).collect();
    let mut repo: Vec<String> = names.iter().filter(|n| !local.contains(n)).cloned().collect();
    let av = available();
    let inst = installed();
    // asked for by name now: no longer only somebody's dependency
    if !only_download { for n in &repo { sys::unlink(&auto_mark(n)); } }
    // what a package file needs comes from the repositories, or from another
    // file named with it
    let mut heads = Vec::new();
    for f in &local {
        // (all of it is read once, so that a damaged file changes nothing)
        match head(f, true) { Ok(h) => heads.push(h.pkg), Err(e) => { eprintln!("E: {}: {}", f, e); return 100; } }
    }
    for d in heads.iter().flat_map(|p| &p.depends) {
        let n = d.split_whitespace().next().unwrap_or(d);
        if !inst.contains_key(n) && !repo.iter().any(|r| r == n) && !heads.iter().any(|h| h.name == n) { repo.push(String::from(n)); }
    }
    let plan = match resolve(&repo, &av, &if reinstall { BTreeMap::new() } else { inst.clone() }) { Ok(p) => p, Err(e) => { eprintln!("E: {}", e); return 100; } };
    let mut plan = plan;
    if !repo.is_empty() { together(&mut plan, &av, &inst); }
    let plan: Vec<Pkg> = plan.into_iter().filter(|p| (reinstall && names.contains(&p.name)) || inst.get(&p.name).map_or(true, |i| vercmp(&p.version, &i.version) == core::cmp::Ordering::Greater)).collect();
    if plan.is_empty() && local.is_empty() { for n in &repo { if let Some(i) = inst.get(n) { println!("{} is already the newest version ({}).", n, i.version); } } return 0; }
    if !plan.is_empty() {
        if !brief { println!("The following packages will be \x1b[1minstalled\x1b[0m:"); }
        if !brief { println!("  {}", plan.iter().map(|p| format!("{} ({}) [{}]", p.name, p.version, p.kind)).collect::<Vec<_>>().join("\n  ")); }
        let total: u64 = plan.iter().map(|p| p.size).sum();
        if !brief { println!("Need to get {} of archives.", util::human_size(total)); }
        // the archives and the unpacked files are on the disk together for a while
        let need = total + if only_download { 0 } else { plan.iter().map(|p| p.disk).sum::<u64>() };
        if let Ok((bs, _, free)) = sys::statfs(STATE) {
            if bs * free < need { eprintln!("E: not enough free space: {} needed, {} free", util::human_size(need), util::human_size(bs * free)); return 100; }
        }
        if !confirm(yes, "Do you want to continue?") { println!("Abort."); return 1; }
    }
    let srcs: BTreeMap<String, Source> = sources().into_iter().map(|s| (s.name.clone(), s)).collect();
    let mut urls = Vec::new();
    for p in &plan {
        match srcs.get(&p.repo) { Some(s) => urls.push(package_url(s, &p.filename)), None => { eprintln!("E: {}: repository '{}' is no longer configured", p.name, p.repo); return 100; } }
    }
    // first everything is fetched and verified, then the first file is unpacked:
    // a connection that breaks half way changes nothing, and the next run finds
    // the finished downloads in the cache
    prefetch(&plan, &urls);
    for (i, (p, url)) in plan.iter().zip(&urls).enumerate() {
        if let Some(f) = url.strip_prefix("file://") {
            if !fs::exists(f) { eprintln!("\x1b[31mE:\x1b[0m {}: {} is missing", p.name, f); return 100; }
            continue;
        }
        progress("downloading", i + 1, plan.len(), &p.name);
        let cached = fs::exists(&cache_path(p));
        if !cached { print!("Get: {} {} [{}] ", p.name, p.version, util::human_size(p.size)); tnu::io::flush(); }
        if let Err(e) = download(p, url) { println!("\n\x1b[31mE:\x1b[0m {}", e); return 100; }
        if !cached { println!("\x1b[32m✓ verified\x1b[0m"); }
    }
    if only_download { return 0; }
    auto_snapshot("install");
    let keep = fs::read_to_string("/etc/tpkg/tpkg.conf").unwrap_or_default().lines().any(|l| l.trim() == "KeepCache=yes");
    for (i, (p, url)) in plan.iter().zip(&urls).enumerate() {
        progress("installing", i + 1, plan.len(), &p.name);
        let local = url.strip_prefix("file://");
        let src = local.map(String::from).unwrap_or_else(|| cache_path(p));
        if !verified(p, &src) { eprintln!("\x1b[31mE:\x1b[0m checksum mismatch for {}", p.name); return 100; }
        match install_archive(&src, &p.repo) {
            Ok(q) => { if !asked.contains(&q.name.as_str()) && !inst.contains_key(&q.name) { let _ = fs::write(&auto_mark(&q.name), b""); } println!("Setting up {} ({}) {}", q.name, q.version, if q.kind == "app" { format!("→ /apps/{}", if q.app_name.is_empty() { cap(&q.name) } else { q.app_name.clone() }) } else { String::from("→ /") }) }
            Err(e) => { eprintln!("\x1b[31mE:\x1b[0m {}", e); return 100; }
        }
        if local.is_none() && !keep { sys::unlink(&src); }
    }
    for p in plan.iter().filter(|p| asked.contains(&p.name.as_str()) && !inst.contains_key(&p.name)) { services_of(&p.name); }
    for f in local.drain(..) {
        match install_archive(&f, "local") { Ok(q) => println!("Setting up {} ({}) from {}", q.name, q.version, f), Err(e) => { eprintln!("E: {}: {}", f, e); return 100; } }
    }
    0
}

/// A service of a package starts only when somebody wants it to: this is how.
fn services_of(name: &str) {
    let files = fs::read_to_string(&format!("{}/installed/{}/files", STATE, name)).unwrap_or_default();
    let v: Vec<&str> = files.lines().filter_map(|f| f.strip_prefix("/usr/lib/systemd/system/").or(f.strip_prefix("/etc/bootd/services/"))?.strip_suffix(".service")).filter(|n| !n.contains('/') && !n.contains('@'))
        .filter(|n| tnu::units::read("", n, "service").map_or(true, |u| u.has("Install", "WantedBy"))).map(|n| tnu::bootd::short(n)).collect();
    if v.len() == 1 { println!("To start it now and at every start: sudo bootctl enable --now {}", v[0]); }
    else if !v.is_empty() { println!("Services of {} (sudo bootctl enable --now NAME starts one): {}", name, v.join(" ")); }
}

/// A file of the base system that a package replaces waits here, and comes back
/// when the package goes (/bin/sh and dash, tar and GNU tar).
const BASE: &str = tnu::setup::REPLACED;

/// Path -> number of installed packages that have it.
static OWNED: Shared = Shared(core::cell::RefCell::new(None));
struct Shared(core::cell::RefCell<Option<BTreeMap<String, u32>>>);
unsafe impl Sync for Shared {} // tpkg has one thread
fn owned<R>(f: impl FnOnce(&mut BTreeMap<String, u32>) -> R) -> R {
    f(OWNED.0.borrow_mut().get_or_insert_with(|| {
        let mut m = BTreeMap::new();
        for p in fs::read_dir(&format!("{}/installed", STATE)).unwrap_or_default() {
            for l in fs::read_to_string(&format!("{}/installed/{}/files", STATE, p.name)).unwrap_or_default().lines() { *m.entry(String::from(l)).or_insert(0) += 1; }
        }
        m
    }))
}

/// Make room for a package's file at `dest`.
fn clear(dest: &str) {
    if !sys::lstat(dest).is_ok_and(|s| !s.is_dir()) { return; }
    let base = format!("{}{}", BASE, dest);
    if !owned(|m| m.contains_key(dest)) && sys::lstat(&base).is_err() {
        let _ = fs::mkdir_p(&fs::dirname(&base), 0o755);
        if sys::rename(dest, &base) >= 0 { return; }
    }
    sys::unlink(dest);
}

/// This file: the package came only because another one needed it.
fn auto_mark(name: &str) -> String { format!("{}/installed/{}/auto", STATE, name) }

/// tpkg autoremove: packages that came as dependencies and that nothing
/// installed needs any more.
fn autoremove(yes: bool) -> i32 {
    if !need_root() { return 1; }
    let inst = installed();
    let mut needed: Vec<&String> = inst.keys().filter(|n| !fs::exists(&auto_mark(n))).collect();
    let mut seen: tnu::collections::BTreeSet<&str> = needed.iter().map(|s| s.as_str()).collect();
    while let Some(n) = needed.pop() {
        for d in inst.get(n).map(|p| &p.depends[..]).unwrap_or(&[]) {
            if let Some((k, _)) = inst.get_key_value(d.split_whitespace().next().unwrap_or(d)) { if seen.insert(k) { needed.push(k); } }
        }
    }
    let gone: Vec<String> = inst.keys().filter(|n| !seen.contains(n.as_str())).cloned().collect();
    if gone.is_empty() { println!("Nothing to remove."); return 0; }
    remove(&gone, yes)
}

fn remove(names: &[String], yes: bool) -> i32 {
    if !need_root() { return 1; }
    let inst = installed();
    let mut st = 0;
    let targets: Vec<&String> = names.iter().filter(|n| { if !inst.contains_key(*n) { eprintln!("Package '{}' is not installed, so not removed", n); st = 1; false } else { true } }).collect();
    if targets.is_empty() { return st; }
    for n in &targets {
        let users: Vec<&String> = inst.values().filter(|p| p.depends.iter().any(|d| d.split_whitespace().next() == Some(n.as_str())) && !targets.contains(&&p.name)).map(|p| &p.name).collect();
        if !users.is_empty() { eprintln!("E: {} is required by: {}", n, users.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(", ")); return 1; }
    }
    println!("The following packages will be \x1b[1mREMOVED\x1b[0m:\n  {}", targets.iter().map(|s| s.as_str()).collect::<Vec<_>>().join(" "));
    if !confirm(yes, "Do you want to continue?") { println!("Abort."); return 1; }
    auto_snapshot("remove");
    for n in targets {
        stop_services(n);
        match remove_files(n, false) { Ok(c) => { let _ = fs::remove_all(&format!("{}/installed/{}", STATE, n)); println!("Removing {} ({} files)", n, c); } Err(e) => { eprintln!("E: {}", e); st = 1; } }
    }
    run_triggers();
    st
}

fn build(dir: &str, out: Option<&String>) -> i32 {
    let man = match fs::read_to_string(&fs::join(dir, "TPKG/manifest")) { Ok(m) => m, Err(_) => { eprintln!("tpkg build: {}/TPKG/manifest not found", dir); return 1; } };
    let Some(p) = parse_stanzas(&man).into_iter().next() else { eprintln!("tpkg build: invalid manifest"); return 1 };
    let mut ar = Vec::new();
    fn add(ar: &mut Vec<u8>, base: &str, rel: &str) {
        let full = fs::join(base, rel);
        let Ok(s) = sys::lstat(&full) else { return };
        if s.is_dir() { tar::write_entry(ar, &format!("{}/", rel), 0o755, b'5', &[]); for e in fs::read_dir(&full).unwrap_or_default() { add(ar, base, &format!("{}/{}", rel, e.name)); } }
        else { tar::write_entry(ar, rel, s.mode & 0o7777, b'0', &fs::read(&full).unwrap_or_default()); }
    }
    add(&mut ar, dir, "TPKG");
    add(&mut ar, dir, "files");
    tar::finish(&mut ar);
    let name = out.cloned().unwrap_or_else(|| format!("{}_{}.tpkg", p.name, p.version));
    if let Err(e) = fs::write(&name, &ar) { eprintln!("tpkg build: {}: {}", name, sys::strerror(e)); return 1; }
    println!("Built {} ({}, sha256 {})", name, util::human_size(ar.len() as u64), &tnu::sha256::hex(&ar)[..16]);
    0
}

/// tpkg open FILE: what a double click on a package or `./NAME.tpkg` does.
/// Shows what it is, asks, and becomes root for the installation.
fn open(file: &str) -> i32 {
    let gui = env::args().iter().any(|a| a == "--window");
    let r = open_inner(file);
    if gui { print!("\nPress Enter to close. "); tnu::io::flush(); let _ = tnu::io::read_line_stdin(); }
    r
}

fn open_inner(file: &str) -> i32 {
    let p = match manifest(file) { Ok(p) => p, Err(e) => { eprintln!("E: {}: {}", file, e); return 1; } };
    println!("\x1b[1m{}\x1b[0m {}\n{}\n", p.name, p.version, p.desc);
    match installed().get(&p.name) {
        Some(i) => println!("Installed now: {}", i.version),
        None => println!("Not installed yet."),
    }
    if !p.depends.is_empty() { println!("Needs: {}", p.depends.join(", ")); }
    println!("\x1b[33mA package file is not checked against a repository's signature: install it only if you trust where it comes from.\x1b[0m\n");
    if !confirm(false, "Install it?") { println!("Nothing was changed."); return 1; }
    // (an absolute name: it cannot be taken for a package of the repository)
    let path = if file.starts_with('/') { String::from(file) } else { format!("{}/{}", sys::getcwd(), file.trim_start_matches("./")) };
    if sys::geteuid() == 0 { return install(&[path], true, false, false); }
    tnu::process::exit_code(tnu::process::run(&["/usr/bin/sudo", "/usr/bin/tpkg", "install", "-y", &path]))
}

fn manifest(path: &str) -> Result<Pkg, String> { head(path, false).map(|h| h.pkg) }

fn usage() -> i32 {
    println!("tpkg 0.2.0 — FreeTNU package manager (default repository: universev2)\n");
    println!("Usage: tpkg <command> [options] [packages]\n");
    println!("  update                  refresh package lists from repositories");
    println!("  upgrade                 upgrade all upgradable packages");
    println!("  install <pkg|file.tpkg> install packages (with dependencies)");
    println!("  open <file.tpkg>        show a package file and offer to install it");
    println!("  reinstall <pkg>         reinstall packages");
    println!("  remove <pkg>            remove packages");
    println!("  autoremove              remove packages that nothing needs any more");
    println!("  search <term>           search package names and descriptions");
    println!("  show <pkg>              show package details");
    println!("  list [--installed|--upgradable|--apps|--legacy]");
    println!("  files <pkg>             list files installed by a package");
    println!("  pristine <file>         succeeds if a configuration file was never changed");
    println!("  build <dir> [out.tpkg]  build a package from a directory");
    println!("  clean                   clear the download cache\n");
    println!("Options: -y/--yes assume yes; -d/--download-only only fetch into the cache.  App packages go to /apps, legacy packages to /bin, /usr, ...");
    0
}

fn main() -> i32 {
    let a = env::args();
    let yes = a.iter().any(|x| x == "-y" || x == "--yes");
    let quiet = a.iter().any(|x| x == "--quiet" || x == "-q");
    let args: Vec<String> = a.iter().skip(1).filter(|x| !x.starts_with('-')).cloned().collect();
    let only_download = a.iter().any(|x| x == "--download-only" || x == "-d");
    let flags: Vec<&String> = a.iter().skip(1).filter(|x| x.starts_with("--")).collect();
    let Some(cmd) = args.first() else { return usage() };
    let rest = &args[1..];
    match cmd.as_str() {
        "update" => update(),
        "upgrade" | "full-upgrade" | "dist-upgrade" => {
            if !rebase::old(&installed()).is_empty() && available().contains_key("glibc") { return rebase::prepare(yes, only_download); }
            let ups = upgradable();
            if ups.is_empty() { println!("0 upgraded, 0 newly installed, 0 to remove."); return 0; }
            for (i, n) in &ups { println!("  {} {} → {}", i.name, i.version, n.version); }
            let names: Vec<String> = ups.iter().map(|u| u.0.name.clone()).collect();
            install(&names, yes, false, only_download)
        }
        "install" => { if rest.is_empty() { eprintln!("E: no packages specified"); return 1; } install(rest, yes, false, only_download) }
        "open" => match rest.first() { Some(f) => open(f), None => { eprintln!("usage: tpkg open <file.tpkg>"); 2 } },
        "reinstall" => install(rest, yes, true, only_download),
        "triggers" => all_triggers(),
        "rebase" => rebase::finish(),
        // for setup scripts: is FILE exactly what its package installed?
        "pristine" => match rest.first() { Some(f) => if pristine(f) { 0 } else { 1 }, None => { eprintln!("usage: tpkg pristine <file>"); 2 } },
        "remove" | "purge" | "uninstall" => remove(rest, yes),
        "autoremove" => autoremove(yes),
        "search" => {
            let q = rest.join(" ").to_lowercase();
            let inst = installed();
            for p in available().values() {
                if p.name.contains(&q) || p.desc.to_lowercase().contains(&q) {
                    println!("\x1b[1;32m{}\x1b[0m/{} {} {} [{}]{}", p.name, p.repo, p.version, p.arch, p.kind, if inst.contains_key(&p.name) { " \x1b[36m[installed]\x1b[0m" } else { "" });
                    println!("  {}\n", p.desc);
                }
            }
            0
        }
        "show" | "info" => {
            let av = available(); let inst = installed();
            let mut st = 0;
            for n in rest {
                let Some(p) = av.get(n).or(inst.get(n)) else { eprintln!("E: no package {}", n); st = 1; continue };
                println!("Package: {}\nVersion: {}\nType: {} ({})\nArchitecture: {}\nDepends: {}\nSize: {}\nRepository: {}\nInstalled: {}\nDescription: {}\n",
                    p.name, p.version, p.kind, if p.kind == "app" { "/apps" } else { "legacy POSIX hierarchy" }, p.arch, p.depends.join(", "), util::human_size(p.size), p.repo,
                    inst.get(n).map(|i| i.version.clone()).unwrap_or(String::from("no")), p.desc);
            }
            st
        }
        "list" => {
            let inst = installed();
            let up: Vec<String> = upgradable().into_iter().map(|u| u.0.name).collect();
            let show_inst = flags.iter().any(|f| *f == "--installed"); let show_up = flags.iter().any(|f| *f == "--upgradable");
            let apps = flags.iter().any(|f| *f == "--apps"); let legacy = flags.iter().any(|f| *f == "--legacy");
            let src: Vec<Pkg> = if show_inst || show_up { inst.values().cloned().collect() } else { let mut m = available(); for (k, v) in &inst { m.entry(k.clone()).or_insert(v.clone()); } m.into_values().collect() };
            for p in src {
                if show_up && !up.contains(&p.name) { continue; }
                if apps && p.kind != "app" { continue; } if legacy && p.kind != "legacy" { continue; }
                let tag = if up.contains(&p.name) { " [upgradable]" } else if inst.contains_key(&p.name) { " [installed]" } else { "" };
                println!("\x1b[32m{}\x1b[0m/{} {} {} [{}]\x1b[36m{}\x1b[0m", p.name, if p.repo.is_empty() { "local" } else { &p.repo }, inst.get(&p.name).map(|i| i.version.clone()).unwrap_or(p.version.clone()), p.arch, p.kind, tag);
            }
            0
        }
        "files" => { for n in rest { print!("{}", fs::read_to_string(&format!("{}/installed/{}/files", STATE, n)).unwrap_or_else(|_| format!("package {} is not installed\n", n))); } 0 }
        "mirror" => mirror(rest.first().map(|s| s.as_str()).unwrap_or("/var/tpkg/repo")),
        "src" => fetch_src(rest.first().map(|s| s.as_str()).unwrap_or("/usr/src/freetnu")),
        "build" => match rest.first() { Some(d) => build(d, rest.get(1)), None => { eprintln!("usage: tpkg build <dir> [out.tpkg]"); 1 } },
        "clean" => { if !need_root() { return 1; } let _ = fs::remove_all(&format!("{}/cache", STATE)); let _ = fs::mkdir_p(&format!("{}/cache", STATE), 0o755); println!("Cache cleaned."); 0 }
        "rebuild-index" => { let n = installed().len(); if !quiet { println!("{} packages installed", n); } 0 }
        _ => { eprintln!("E: invalid operation {}", cmd); usage(); 1 }
    }
}

/// From one distribution's packages to another's. Until FreeTNU 0.7 they came
/// from Alpine Linux (musl), since 0.8 from CachyOS (glibc): libraries of the
/// two have the same names, so all of them change places in one go. FreeTNU's
/// own programs, tpkg among them, need neither.
///
/// First everything new is fetched and verified. What is to be done is written
/// down (PLAN), and when somebody is at the desktop, whose programs would lose
/// their libraries under their hands, it waits for the next start. A computer
/// that is switched off in the middle goes on where it was.
mod rebase {
    use super::*;
    const PLAN: &str = "/var/tpkg/rebase";

    /// The installed packages of the distribution before.
    pub fn old(inst: &BTreeMap<String, Pkg>) -> Vec<&Pkg> { inst.values().filter(|p| p.origin.starts_with("alpine/")).collect() }

    /// Programs made with glibc find their loader only where /lib64 is /usr/lib:
    /// bootd sees to that at the first start of 0.8.
    fn ready() -> bool {
        if tnu::merge::done() { return true; }
        eprintln!("E: the update of the system has not come to its end. Run:  sudo tnu-update apply\n   then restart, and then upgrade the packages. Nothing was changed.");
        false
    }

    pub fn prepare(yes: bool, only_download: bool) -> i32 {
        if !need_root() || !ready() { return 1; }
        let (av, inst) = (available(), installed());
        let new = renamed(&av);
        let old = old(&inst);
        // asked for: what somebody named, or what nothing else needs. The rest
        // comes back by itself where it is needed
        let needed: tnu::collections::BTreeSet<&str> = inst.values().flat_map(|p| p.depends.iter().map(|d| d.as_str())).collect();
        let (mut want, mut lost): (Vec<String>, Vec<&str>) = (Vec::new(), Vec::new());
        for p in &old {
            let name = new.get(&p.name).cloned().or_else(|| av.get(&p.name).filter(|a| !a.origin.starts_with("alpine/")).map(|a| a.name.clone()));
            let listed = new.contains_key(&p.name);
            let dep = needed.contains(p.name.as_str()) || fs::exists(&auto_mark(&p.name));
            match name { Some(n) if listed || !dep => if !want.contains(&n) { want.push(n) }, None if !dep => lost.push(&p.name), _ => {} }
        }
        // what stays may be there in a newer version, with other needs
        for p in inst.values().filter(|p| !p.origin.starts_with("alpine/")) { if av.contains_key(&p.name) && !want.contains(&p.name) { want.push(p.name.clone()); } }
        if !want.iter().any(|w| w == "glibc") { want.insert(0, String::from("glibc")); }
        let stay: BTreeMap<String, Pkg> = inst.iter().filter(|(_, p)| !p.origin.starts_with("alpine/")).map(|(k, v)| (k.clone(), v.clone())).collect();
        let plan: Vec<Pkg> = match resolve(&want, &av, &stay) { Ok(p) => p, Err(e) => { eprintln!("E: {}", e); return 100; } }.into_iter()
            .filter(|p| stay.get(&p.name).map_or(true, |i| vercmp(&p.version, &i.version) == core::cmp::Ordering::Greater)).collect();
        println!("The packages of FreeTNU come from another distribution now: CachyOS, with the C\nlibrary most programs are made for (glibc), in place of Alpine Linux (musl).\n");
        println!("  {} packages go, {} take their place.", old.len(), plan.len());
        if !lost.is_empty() { println!("  Not there any more: {}", lost.join(", ")); }
        println!("  Your files and the settings you changed stay.\n");
        let total: u64 = plan.iter().map(|p| p.size).sum();
        println!("Need to get {} of archives.", util::human_size(total));
        let gone: u64 = old.iter().map(|p| p.disk).sum();
        let need = (total + plan.iter().map(|p| p.disk).sum::<u64>()).saturating_sub(gone / 2);
        if let Ok((bs, _, free)) = sys::statfs(STATE) { if bs * free < need { eprintln!("E: not enough free space: {} needed, {} free", util::human_size(need), util::human_size(bs * free)); return 100; } }
        if !confirm(yes, "Do you want to continue?") { println!("Abort."); return 1; }
        if let Err(e) = get(&plan) { eprintln!("\x1b[31mE:\x1b[0m {}", e); return 100; }
        if only_download { return 0; }
        // three columns: - NAME, or + NAME and whether it was asked for, then its archive
        let mut t = String::new();
        for p in &old { t.push_str(&format!("- {}\n", p.name)); }
        for p in &plan { t.push_str(&format!("+ {} {} {} {} {}\n", p.name, if want.contains(&p.name) { "asked" } else { "auto" }, p.sha256, cache_path(p), p.repo)); }
        t.push_str("end\n");
        if let Err(e) = tnu::bootd::put(PLAN, t.as_bytes(), 0o600) { eprintln!("E: {}: {}", PLAN, sys::strerror(e)); return 100; }
        sys::sync();
        if tnu::bootd::state("sddm").is_some_and(|(s, _)| s == "running") {
            println!("\nEverything is there. The packages change places at the \x1b[1mnext start\x1b[0m, before the\ndesktop comes up; it takes a few minutes. Restart when it suits you.");
            return 0;
        }
        finish()
    }

    fn get(plan: &[Pkg]) -> Result<(), String> {
        let srcs: BTreeMap<String, Source> = sources().into_iter().map(|s| (s.name.clone(), s)).collect();
        let mut urls = Vec::new();
        for p in plan { urls.push(package_url(srcs.get(&p.repo).ok_or_else(|| format!("{}: repository '{}' is no longer configured", p.name, p.repo))?, &p.filename)); }
        prefetch(plan, &urls);
        for (i, (p, url)) in plan.iter().zip(&urls).enumerate() {
            progress("downloading", i + 1, plan.len(), &p.name);
            // (also what lies on this computer goes through the cache: one place to go on from)
            match url.strip_prefix("file://") { Some(f) => if !verified(p, &cache_path(p)) { fs::copy_file(f, &cache_path(p)).map_err(|e| format!("{}: {}", f, sys::strerror(e)))?; }, None => download(p, url)? }
        }
        Ok(())
    }

    /// The second half; at the start of the system too (tpkg rebase).
    pub fn finish() -> i32 {
        if !need_root() { return 1; }
        let Ok(t) = fs::read_to_string(PLAN) else { return 0 };
        if !t.ends_with("end\n") { sys::unlink(PLAN); return 0; }
        if !ready() { return 1; }
        let lines: Vec<Vec<&str>> = t.lines().map(|l| l.split(' ').collect()).collect();
        // nothing goes before all that comes is there
        for l in lines.iter().filter(|l| l[0] == "+" && l.len() == 6) {
            if is_installed(l[1]) && fs::exists(&done(l[1])) { continue; }
            if !verified(&Pkg { sha256: String::from(l[3]), ..Pkg::default() }, l[4]) { eprintln!("E: {} is missing or damaged; nothing was changed. Run: tpkg upgrade", l[4]); sys::unlink(PLAN); return 100; }
        }
        let (gone, new): (Vec<&Vec<&str>>, Vec<&Vec<&str>>) = (lines.iter().filter(|l| l[0] == "-").collect(), lines.iter().filter(|l| l[0] == "+").collect());
        let names: Vec<&str> = gone.iter().map(|l| l[1]).collect();
        // servers end in order while all of the old is there, and what a newer
        // version cannot read is written out for it
        if !fs::exists(SAVED) {
            let running = stop(&names);
            if data("before", &names) == 3 { start(&running); sys::unlink(PLAN); return 100; }
            auto_snapshot("rebase");
            let _ = fs::write(SAVED, format!("{}\n", running.join(" ")).as_bytes());
        }
        let all = gone.len() + new.len();
        for (i, l) in gone.iter().enumerate() {
            // (one of the new ones may have the name already)
            let db = format!("{}/installed/{}", STATE, l[1]);
            if !manifest_origin(&db).starts_with("alpine/") { continue; }
            print!("\r\x1b[KRemoving {} of {}: {}", i + 1, gone.len(), l[1]); tnu::io::flush();
            far(i * 30 / all.max(1));
            // configuration somebody changed stays where it is
            let mine = changed_conf(l[1]);
            for f in &mine { println!("\r\x1b[K  {}: changed on this system, kept", f); let _ = fs::append(KEPT, format!("{}\n", f).as_bytes()); }
            let _ = remove_files_except(l[1], false, &mine);
            let _ = fs::remove_all(&db);
        }
        for (i, l) in new.iter().enumerate() {
            if fs::exists(&done(l[1])) { continue; }
            print!("\r\x1b[KInstalling {} of {}: {}", i + 1, new.len(), l[1]); tnu::io::flush();
            far(30 + i * 70 / new.len().max(1));
            match install_archive(l[4], l[5]) {
                Ok(_) => { if l[2] == "auto" { let _ = fs::write(&auto_mark(l[1]), b""); } let _ = fs::write(&done(l[1]), b""); }
                Err(e) => { eprintln!("\n\x1b[31mE:\x1b[0m {} (it goes on at the next start, or with: tpkg rebase)", e); return 100; }
            }
        }
        println!("\r\x1b[K{} packages are in place.", new.len());
        // services by the names they have now
        for (a, b) in SERVICES { for d in ["enabled", "disabled"] { let p = format!("/etc/bootd/{}/{}", d, a); if fs::exists(&p) { sys::unlink(&p); let _ = fs::write(&format!("/etc/bootd/{}/{}", d, b), b""); } } }
        run_trigger_set(u32::MAX);
        data("after", &names);
        for l in &new { sys::unlink(&done(l[1])); sys::unlink(l[4]); }
        let running = fs::read_to_string(SAVED).unwrap_or_default();
        sys::unlink(PLAN); sys::unlink(KEPT); sys::unlink(SAVED);
        sys::sync();
        start(&running.split_whitespace().map(|s| SERVICES.iter().find(|n| n.0 == s).map_or(s, |n| n.1).to_string()).collect::<Vec<String>>());
        0
    }
    /// It is done as soon as this is there; the servers that ran before.
    const SAVED: &str = "/var/tpkg/rebase.saved";
    fn data(when: &str, names: &[&str]) -> i32 {
        let mut a = Vec::from(["/usr/libexec/freetnu/rebase-data", when]);
        a.extend(names);
        println!("\r\x1b[KData of the servers:");
        tnu::process::run(&a)
    }
    /// Servers of these packages that run now, and run no more. Not the one
    /// somebody may be connected through. (At the start of the system none
    /// runs yet, and bootd would not answer.)
    fn stop(names: &[&str]) -> Vec<String> {
        let mut v = Vec::new();
        for n in names {
            for f in fs::read_to_string(&format!("{}/installed/{}/files", STATE, n)).unwrap_or_default().lines() {
                let Some(u) = f.strip_prefix("/etc/bootd/services/").and_then(|u| u.strip_suffix(".service")) else { continue };
                let u = tnu::bootd::short(u);
                if u == "sshd" || !tnu::bootd::state(u).is_some_and(|s| s.0 == "running") { continue; }
                println!("\r\x1b[KStopping {}", u);
                if tnu::bootd::request(&format!("stop {}", u)).is_ok() { v.push(String::from(u)); }
            }
        }
        v
    }
    fn start(l: &[String]) { for u in l { if let Err(e) = tnu::bootd::request(&format!("start {}", u)) { eprintln!("W: {}: {}", u, e.1); } } }
    const SERVICES: [(&str, &str); 11] = [("apache2", "httpd"), ("smbd", "smb"), ("redis", "valkey"), ("crond", "cronie"), ("cupsd", "cups"), ("node-exporter", "prometheus-node-exporter"), ("php-fpm83", "php-fpm"), ("avahi", "avahi-daemon"), ("ftpd", "vsftpd"), ("docker-engine", "docker"), ("postgresql17", "postgresql")];
    fn done(name: &str) -> String { format!("{}/installed/{}/rebased", STATE, name) }
    fn far(percent: usize) { let _ = fs::write("/proc/sys/kernel/splash", format!("{}", percent).as_bytes()); }
    pub fn manifest_origin(db: &str) -> String { parse_stanzas(&fs::read_to_string(&format!("{}/manifest", db)).unwrap_or_default()).into_iter().next().map(|p| p.origin).unwrap_or_default() }
}

/// tpkg mirror [DIR]: copy the whole universe repository (signed index and
/// every package, checked against the index) into DIR, the offline
/// repository `repo local file:///var/tpkg/repo` reads (like FreeBSD's
/// `pkg fetch -a`). Packages already there with the right checksum are kept.
fn mirror(dir: &str) -> i32 {
    if !need_root() { return 1; }
    let Some(src) = sources().into_iter().find(|s| !s.url.starts_with("file://")) else { eprintln!("E: no remote repository configured"); return 1 };
    let idx = match fetch(&index_url(&src, "Packages")) { Ok(d) => d, Err(e) => { eprintln!("E: {}", e); return 1; } };
    let sig = match fetch(&index_url(&src, "Packages.sig")) { Ok(d) => d, Err(e) => { eprintln!("E: {}", e); return 1; } };
    if verify_index(&idx, &String::from_utf8_lossy(&sig)).is_none() { eprintln!("E: bad signature on the {} index", src.name); return 1; }
    let pkgs = parse_stanzas(&String::from_utf8_lossy(&idx));
    let total: u64 = pkgs.iter().map(|p| p.size).sum();
    println!("Mirroring {} ({} packages, {}) into {}", src.name, pkgs.len(), tnu::util::human_size(total), dir);
    let _ = fs::mkdir_p(dir, 0o755);
    let (mut got, mut kept, mut bad) = (0, 0, 0);
    for (i, p) in pkgs.iter().enumerate() {
        let dst = format!("{}/{}", dir, p.filename);
        if let Ok(d) = fs::read(&dst) { if tnu::sha256::hex(&d) == p.sha256 { kept += 1; continue; } }
        progress("mirroring", i + 1, pkgs.len(), &p.name);
        print!("\r[{}/{}] {:<40}", i + 1, pkgs.len(), p.name);
        tnu::io::flush();
        match fetch(&package_url(&src, &p.filename)) {
            Ok(d) if p.sha256.is_empty() || tnu::sha256::hex(&d) == p.sha256 => {
                if let Some((parent, _)) = dst.rsplit_once('/') { let _ = fs::mkdir_p(parent, 0o755); }
                if fs::write(&dst, &d).is_err() { println!("\nE: cannot write {} (disk full?)", dst); return 1; }
                got += 1;
            }
            Ok(_) => { println!("\nW: {}: checksum mismatch, skipped", p.name); bad += 1; }
            Err(e) => { println!("\nW: {}", e); bad += 1; }
        }
    }
    // the index last: the mirror is only advertised once it is complete
    let _ = fs::write(&format!("{}/Packages", dir), &idx);
    let _ = fs::write(&format!("{}/Packages.sig", dir), &sig);
    println!("\nDone: {} downloaded, {} already present, {} failed. Offline repository: file://{}", got, kept, bad, dir);
    if bad > 0 { 1 } else { 0 }
}

/// tpkg src [DIR]: the FreeTNU source tree of the running version (kernel,
/// userland, tools, rootfs) from GitHub into DIR (default /usr/src/freetnu),
/// like FreeBSD's src distribution set.
fn fetch_src(dir: &str) -> i32 {
    if !need_root() { return 1; }
    let os = fs::read_to_string("/etc/os-release").unwrap_or_default();
    let ver = os.lines().find_map(|l| l.strip_prefix("VERSION_ID=")).or_else(|| os.lines().find_map(|l| l.strip_prefix("VERSION=")))
        .map(|v| v.trim_matches('"').split_whitespace().next().unwrap_or("").to_string()).unwrap_or_default();
    let urls = [format!("https://github.com/tnuproject/freetnu/archive/refs/tags/v{}.tar.gz", ver),
                String::from("https://github.com/tnuproject/freetnu/archive/refs/heads/main.tar.gz")];
    let mut data = None;
    for u in urls.iter().filter(|u| !u.contains("/v.tar.gz")) {
        println!("Fetching {}", u);
        match fetch(u) { Ok(d) => { data = Some(d); break; } Err(e) => println!("W: {}", e) }
    }
    let Some(gz) = data else { eprintln!("E: could not download the sources"); return 1 };
    let tar = match tnu::inflate::gunzip(&gz) { Ok(t) => t, Err(e) => { eprintln!("E: {}", e); return 1; } };
    drop(gz);
    let _ = fs::mkdir_p(dir, 0o755);
    let mut n = 0;
    tnu::tar::each(&tar, |e| {
        // strip the "freetnu-<ref>/" top directory
        let Some((_, rel)) = e.path.split_once('/') else { return };
        if rel.is_empty() || rel.contains("..") { return; }
        let p = format!("{}/{}", dir, rel.trim_end_matches('/'));
        match e.kind {
            b'5' => { let _ = fs::mkdir_p(&p, 0o755); }
            b'2' => { sys::unlink(&p); sys::symlink(&e.link, &p); }
            b'0' | b'7' => {
                if let Some((parent, _)) = p.rsplit_once('/') { let _ = fs::mkdir_p(parent, 0o755); }
                if fs::write_mode(&p, &e.data, e.mode & 0o777).is_ok() { n += 1; }
            }
            _ => {}
        }
    });
    println!("{} files in {} (build: cd {} && make iso)", n, dir, dir);
    0
}
