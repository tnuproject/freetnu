//! tnu-logind — the subset of systemd-logind (org.freedesktop.login1 on the
//! D-Bus system bus) that Wayland compositors and display managers use.
//!
//! FreeTNU has one seat (seat0) and one graphical session at a time. KWin,
//! SDDM and Plasma use logind to find their session and seat, to take control
//! of the session, and to open the DRM and evdev devices (TakeDevice hands the
//! descriptor over with SCM_RIGHTS, so the compositor needs no privileges).
//! Power actions (PowerOff, Reboot) go to bootd.
#![no_std]
#![no_main]
use tnu::prelude::*;
use tnu::{fs, net, process, sys};

tnu::entry!(main);

const BUS: &str = "/run/dbus/system_bus_socket";
const ROOT: &str = "/org/freedesktop/login1";
const SESSION: &str = "/org/freedesktop/login1/session/c1";
const SEAT: &str = "/org/freedesktop/login1/seat/seat0";

// ------------------------------------------------------------------ wire format

struct W { b: Vec<u8> }
impl W {
    fn new() -> W { W { b: Vec::new() } }
    fn align(&mut self, n: usize) { while self.b.len() % n != 0 { self.b.push(0); } }
    fn y(&mut self, v: u8) { self.b.push(v); }
    fn u(&mut self, v: u32) { self.align(4); self.b.extend_from_slice(&v.to_le_bytes()); }
    fn t(&mut self, v: u64) { self.align(8); self.b.extend_from_slice(&v.to_le_bytes()); }
    fn bool(&mut self, v: bool) { self.u(v as u32); }
    fn s(&mut self, v: &str) { self.u(v.len() as u32); self.b.extend_from_slice(v.as_bytes()); self.b.push(0); }
    fn g(&mut self, v: &str) { self.b.push(v.len() as u8); self.b.extend_from_slice(v.as_bytes()); self.b.push(0); }
    /// Start an array whose elements align to `ea`: returns the length slot and the start.
    fn arr(&mut self, ea: usize) -> (usize, usize) { self.u(0); let slot = self.b.len() - 4; self.align(ea); (slot, self.b.len()) }
    fn end(&mut self, a: (usize, usize)) { let n = (self.b.len() - a.1) as u32; self.b[a.0..a.0 + 4].copy_from_slice(&n.to_le_bytes()); }
}

struct R<'a> { b: &'a [u8], p: usize }
impl<'a> R<'a> {
    fn align(&mut self, n: usize) { self.p = (self.p + n - 1) / n * n; }
    fn y(&mut self) -> Option<u8> { let v = *self.b.get(self.p)?; self.p += 1; Some(v) }
    fn u(&mut self) -> Option<u32> { self.align(4); let v = u32::from_le_bytes(self.b.get(self.p..self.p + 4)?.try_into().ok()?); self.p += 4; Some(v) }
    fn s(&mut self) -> Option<String> {
        let n = self.u()? as usize;
        let v = core::str::from_utf8(self.b.get(self.p..self.p + n)?).ok()?.to_string();
        self.p += n + 1;
        Some(v)
    }
    fn g(&mut self) -> Option<String> {
        let n = self.y()? as usize;
        let v = core::str::from_utf8(self.b.get(self.p..self.p + n)?).ok()?.to_string();
        self.p += n + 1;
        Some(v)
    }
}

#[derive(Default)]
struct Msg { kind: u8, serial: u32, path: String, iface: String, member: String, sender: String, sig: String, body: Vec<u8>, reply_to: u32 }

fn parse(m: &[u8]) -> Option<Msg> {
    if m.get(0) != Some(&b'l') { return None; }
    let mut r = R { b: m, p: 0 };
    r.p = 1;
    let mut msg = Msg { kind: r.y()?, ..Default::default() };
    r.p = 4;
    let blen = r.u()? as usize;
    msg.serial = r.u()?;
    let flen = r.u()? as usize;
    let fend = 16 + flen;
    while r.p < fend {
        r.align(8);
        if r.p >= fend { break; }
        let code = r.y()?;
        let sig = r.g()?;
        match sig.as_str() {
            "s" | "o" => { let v = r.s()?; match code { 1 => msg.path = v, 2 => msg.iface = v, 3 => msg.member = v, 7 => msg.sender = v, _ => {} } }
            "g" => { let v = r.g()?; if code == 8 { msg.sig = v; } }
            "u" => { let v = r.u()?; if code == 5 { msg.reply_to = v; } }
            _ => return None,
        }
    }
    let start = (fend + 7) / 8 * 8;
    msg.body = m.get(start..start + blen)?.to_vec();
    Some(msg)
}

fn header_field_s(w: &mut W, code: u8, sig: &str, v: &str) { w.align(8); w.y(code); w.g(sig); if sig == "g" { w.g(v) } else { w.s(v) } }
fn header_field_u(w: &mut W, code: u8, v: u32) { w.align(8); w.y(code); w.g("u"); w.u(v); }

struct Bus { fd: i32, serial: u32, buf: Vec<u8> }

impl Bus {
    fn connect() -> Result<Bus, String> {
        let fd = net::socket(net::AF_UNIX, net::SOCK_STREAM | net::SOCK_CLOEXEC, 0) as i32;
        if fd < 0 { return Err(String::from("socket")); }
        let mut sa = vec![1u8, 0];
        sa.extend_from_slice(BUS.as_bytes());
        sa.push(0);
        if net::connect(fd, &sa) < 0 { sys::close(fd); return Err(format!("cannot connect to {}", BUS)); }
        let uid = format!("{}", sys::getuid());
        let hex: String = uid.bytes().map(|c| format!("{:02x}", c)).collect();
        let mut b = Bus { fd, serial: 0, buf: Vec::new() };
        b.raw(format!("\0AUTH EXTERNAL {}\r\n", hex).as_bytes());
        if !b.line().starts_with("OK") { return Err(String::from("authentication refused")); }
        b.raw(b"NEGOTIATE_UNIX_FD\r\n");
        if !b.line().starts_with("AGREE_UNIX_FD") { return Err(String::from("the bus does not pass descriptors")); }
        b.raw(b"BEGIN\r\n");
        Ok(b)
    }
    fn raw(&self, d: &[u8]) { net::write_all(self.fd, d); }
    fn line(&mut self) -> String {
        loop {
            if let Some(p) = self.buf.windows(2).position(|w| w == b"\r\n") {
                let l = String::from_utf8_lossy(&self.buf[..p]).into_owned();
                self.buf.drain(..p + 2);
                return l;
            }
            let mut t = [0u8; 512];
            let n = sys::read(self.fd, &mut t);
            if n <= 0 { return String::new(); }
            self.buf.extend_from_slice(&t[..n as usize]);
        }
    }

    /// Next complete message (None when the bus went away).
    fn recv(&mut self) -> Option<Msg> {
        loop {
            if self.buf.len() >= 16 {
                let blen = u32::from_le_bytes(self.buf[4..8].try_into().unwrap()) as usize;
                let flen = u32::from_le_bytes(self.buf[12..16].try_into().unwrap()) as usize;
                let total = (16 + flen + 7) / 8 * 8 + blen;
                if self.buf.len() >= total {
                    let m: Vec<u8> = self.buf.drain(..total).collect();
                    if let Some(msg) = parse(&m) { return Some(msg); }
                    continue;
                }
            }
            // recvmsg: descriptors sent to us are closed (we never need them)
            let mut t = vec![0u8; 65536];
            let mut ctl = [0u8; 256];
            let mut iov = [t.as_mut_ptr() as u64, t.len() as u64];
            let mut mh = [0u64; 7];
            mh[2] = iov.as_mut_ptr() as u64; mh[3] = 1; mh[4] = ctl.as_mut_ptr() as u64; mh[5] = ctl.len() as u64;
            let n = unsafe { sys::syscall6(47, self.fd as u64, mh.as_mut_ptr() as u64, 0x40000000 /* MSG_CMSG_CLOEXEC */, 0, 0, 0) };
            if n <= 0 { return None; }
            let clen = mh[5] as usize;
            if clen >= 20 && ctl[12] == 1 {
                let l = u64::from_le_bytes(ctl[..8].try_into().unwrap()) as usize;
                let mut o = 16;
                while o + 4 <= l.min(clen) { sys::close(i32::from_le_bytes(ctl[o..o + 4].try_into().unwrap())); o += 4; }
            }
            self.buf.extend_from_slice(&t[..n as usize]);
        }
    }

    fn send(&mut self, kind: u8, fields: &dyn Fn(&mut W), sig: &str, body: &[u8], fd: Option<i32>) -> u32 {
        self.serial += 1;
        let mut w = W::new();
        w.y(b'l'); w.y(kind); w.y(if kind == 1 { 0 } else { 1 }); w.y(1);
        w.u(body.len() as u32);
        w.u(self.serial);
        let a = w.arr(8);
        fields(&mut w);
        if !sig.is_empty() { header_field_s(&mut w, 8, "g", sig); }
        if fd.is_some() { header_field_u(&mut w, 9, 1); }
        w.end(a);
        w.align(8);
        w.b.extend_from_slice(body);
        match fd {
            None => { net::write_all(self.fd, &w.b); }
            Some(f) => {
                let mut ctl = [0u8; 24];
                ctl[..8].copy_from_slice(&20u64.to_le_bytes());
                ctl[8..12].copy_from_slice(&1i32.to_le_bytes()); // SOL_SOCKET
                ctl[12..16].copy_from_slice(&1i32.to_le_bytes()); // SCM_RIGHTS
                ctl[16..20].copy_from_slice(&f.to_le_bytes());
                let mut iov = [w.b.as_ptr() as u64, w.b.len() as u64];
                let mut mh = [0u64; 7];
                mh[2] = iov.as_mut_ptr() as u64; mh[3] = 1; mh[4] = ctl.as_ptr() as u64; mh[5] = 24;
                let n = unsafe { sys::syscall6(46, self.fd as u64, mh.as_ptr() as u64, 0x4000 /* MSG_NOSIGNAL */, 0, 0, 0) };
                if n > 0 && (n as usize) < w.b.len() { net::write_all(self.fd, &w.b[n as usize..]); }
            }
        }
        self.serial
    }

    fn call(&mut self, dest: &str, path: &str, iface: &str, member: &str, sig: &str, body: &[u8]) -> u32 {
        let (d, p, i, m) = (dest.to_string(), path.to_string(), iface.to_string(), member.to_string());
        self.send(1, &|w| { header_field_s(w, 1, "o", &p); header_field_s(w, 2, "s", &i); header_field_s(w, 3, "s", &m); header_field_s(w, 6, "s", &d); }, sig, body, None)
    }
    fn reply(&mut self, to: &Msg, sig: &str, body: &[u8], fd: Option<i32>) {
        let (s, d) = (to.serial, to.sender.clone());
        self.send(2, &|w| { header_field_u(w, 5, s); if !d.is_empty() { header_field_s(w, 6, "s", &d); } }, sig, body, fd);
    }
    fn error(&mut self, to: &Msg, name: &str, text: &str) {
        let (s, d, n) = (to.serial, to.sender.clone(), name.to_string());
        let mut b = W::new(); b.s(text);
        self.send(3, &|w| { header_field_s(w, 4, "s", &n); header_field_u(w, 5, s); if !d.is_empty() { header_field_s(w, 6, "s", &d); } }, "s", &b.b, None);
    }
    fn signal(&mut self, path: &str, iface: &str, member: &str, sig: &str, body: &[u8]) {
        let (p, i, m) = (path.to_string(), iface.to_string(), member.to_string());
        self.send(4, &|w| { header_field_s(w, 1, "o", &p); header_field_s(w, 2, "s", &i); header_field_s(w, 3, "s", &m); }, sig, body, None);
    }
    /// Wait for the reply to `serial` (other traffic is queued for later).
    fn wait_reply(&mut self, serial: u32, later: &mut Vec<Msg>) -> Option<Msg> {
        loop {
            let m = self.recv()?;
            if (m.kind == 2 || m.kind == 3) && m.reply_to == serial { return Some(m); }
            later.push(m);
        }
    }
}

// ------------------------------------------------------------------ values

enum V { S(String), U(u32), B(bool), T(u64), So(String, String), Uo(u32, String), ASo(Vec<(String, String)>) }

impl V {
    fn sig(&self) -> &'static str {
        match self { V::S(_) => "s", V::U(_) => "u", V::B(_) => "b", V::T(_) => "t", V::So(..) => "(so)", V::Uo(..) => "(uo)", V::ASo(_) => "a(so)" }
    }
    fn put(&self, w: &mut W) {
        match self {
            V::S(s) => w.s(s), V::U(u) => w.u(*u), V::B(b) => w.bool(*b), V::T(t) => w.t(*t),
            V::So(a, b) => { w.align(8); w.s(a); w.s(b); }
            V::Uo(a, b) => { w.align(8); w.u(*a); w.s(b); }
            V::ASo(v) => { let a = w.arr(8); for (x, y) in v { w.align(8); w.s(x); w.s(y); } w.end(a); }
        }
    }
    fn variant(&self, w: &mut W) { w.g(self.sig()); self.put(w); }
}

// ------------------------------------------------------------------ state

struct State {
    uid: u32,
    controller: String,
    since: u64,
    devices: Vec<(u32, u32)>,
}

fn user_name(uid: u32) -> String {
    let pw = fs::read_to_string("/etc/passwd").unwrap_or_default();
    pw.lines().find_map(|l| { let f: Vec<&str> = l.split(':').collect(); if f.len() > 2 && f[2].parse() == Ok(uid) { Some(f[0].to_string()) } else { None } })
        .unwrap_or_else(|| format!("{}", uid))
}
fn user_path(uid: u32) -> String { format!("{}/user/_{}", ROOT, uid) }
fn uid_of_pid(pid: u32) -> Option<u32> {
    let st = fs::read_to_string(&format!("/proc/{}/status", pid)).ok()?;
    st.lines().find_map(|l| l.strip_prefix("Uid:")).and_then(|v| v.split_whitespace().next()).and_then(|v| v.parse().ok())
}

fn props(st: &State, iface: &str) -> Vec<(&'static str, V)> {
    let name = user_name(st.uid);
    match iface {
        "org.freedesktop.login1.Session" => vec![
            ("Id", V::S("c1".into())), ("User", V::Uo(st.uid, user_path(st.uid))), ("Name", V::S(name)),
            ("Timestamp", V::T(st.since)), ("TimestampMonotonic", V::T(st.since)), ("VTNr", V::U(1)),
            ("Seat", V::So("seat0".into(), SEAT.into())), ("TTY", V::S("tty1".into())), ("Display", V::S(String::new())),
            ("Remote", V::B(false)), ("RemoteHost", V::S(String::new())), ("RemoteUser", V::S(String::new())),
            ("Service", V::S("tnu-logind".into())), ("Desktop", V::S("KDE".into())), ("Scope", V::S(String::new())),
            ("Leader", V::U(1)), ("Audit", V::U(0)), ("Type", V::S("wayland".into())), ("Class", V::S("user".into())),
            ("Active", V::B(true)), ("State", V::S("active".into())), ("IdleHint", V::B(false)),
            ("IdleSinceHint", V::T(0)), ("IdleSinceHintMonotonic", V::T(0)), ("LockedHint", V::B(false)),
        ],
        "org.freedesktop.login1.Seat" => vec![
            ("Id", V::S("seat0".into())), ("ActiveSession", V::So("c1".into(), SESSION.into())),
            ("CanMultiSession", V::B(true)), ("CanTTY", V::B(true)), ("CanGraphical", V::B(true)),
            ("Sessions", V::ASo(vec![("c1".into(), SESSION.into())])), ("IdleHint", V::B(false)),
            ("IdleSinceHint", V::T(0)), ("IdleSinceHintMonotonic", V::T(0)),
        ],
        "org.freedesktop.login1.User" => vec![
            ("UID", V::U(st.uid)), ("GID", V::U(st.uid)), ("Name", V::S(name)), ("Timestamp", V::T(st.since)),
            ("TimestampMonotonic", V::T(st.since)), ("RuntimePath", V::S(format!("/run/user/{}", st.uid))),
            ("Service", V::S(String::new())), ("Slice", V::S(String::new())), ("Display", V::So("c1".into(), SESSION.into())),
            ("State", V::S("active".into())), ("Sessions", V::ASo(vec![("c1".into(), SESSION.into())])),
            ("IdleHint", V::B(false)), ("IdleSinceHint", V::T(0)), ("IdleSinceHintMonotonic", V::T(0)), ("Linger", V::B(false)),
        ],
        "org.freedesktop.login1.Manager" => vec![
            ("NAutoVTs", V::U(0)), ("KillUserProcesses", V::B(false)), ("IdleHint", V::B(false)), ("IdleSinceHint", V::T(0)),
            ("IdleSinceHintMonotonic", V::T(0)), ("BlockInhibited", V::S(String::new())), ("DelayInhibited", V::S(String::new())),
            ("InhibitDelayMaxUSec", V::T(5_000_000)), ("HandlePowerKey", V::S("poweroff".into())),
            ("HandleSuspendKey", V::S("ignore".into())), ("HandleHibernateKey", V::S("ignore".into())),
            ("HandleLidSwitch", V::S("ignore".into())), ("HandleLidSwitchExternalPower", V::S("ignore".into())),
            ("HandleLidSwitchDocked", V::S("ignore".into())), ("IdleAction", V::S("ignore".into())),
            ("PreparingForShutdown", V::B(false)), ("PreparingForSleep", V::B(false)), ("Docked", V::B(false)),
            ("LidClosed", V::B(false)), ("OnExternalPower", V::B(true)), ("RemoveIPC", V::B(false)),
        ],
        _ => Vec::new(),
    }
}

fn iface_of(path: &str) -> Option<&'static str> {
    if path == ROOT { Some("org.freedesktop.login1.Manager") }
    else if path.starts_with("/org/freedesktop/login1/session/") { Some("org.freedesktop.login1.Session") }
    else if path.starts_with("/org/freedesktop/login1/seat/") { Some("org.freedesktop.login1.Seat") }
    else if path.starts_with("/org/freedesktop/login1/user/") { Some("org.freedesktop.login1.User") }
    else { None }
}

fn introspect(st: &State, path: &str) -> String {
    let mut x = String::from("<!DOCTYPE node PUBLIC \"-//freedesktop//DTD D-BUS Object Introspection 1.0//EN\" \"http://www.freedesktop.org/standards/dbus/1.0/introspect.dtd\">\n<node>\n");
    x.push_str(" <interface name=\"org.freedesktop.DBus.Peer\"><method name=\"Ping\"/><method name=\"GetMachineId\"><arg type=\"s\" direction=\"out\"/></method></interface>\n");
    x.push_str(" <interface name=\"org.freedesktop.DBus.Introspectable\"><method name=\"Introspect\"><arg type=\"s\" direction=\"out\"/></method></interface>\n");
    x.push_str(" <interface name=\"org.freedesktop.DBus.Properties\"><method name=\"Get\"><arg type=\"s\" direction=\"in\"/><arg type=\"s\" direction=\"in\"/><arg type=\"v\" direction=\"out\"/></method><method name=\"GetAll\"><arg type=\"s\" direction=\"in\"/><arg type=\"a{sv}\" direction=\"out\"/></method><method name=\"Set\"><arg type=\"s\" direction=\"in\"/><arg type=\"s\" direction=\"in\"/><arg type=\"v\" direction=\"in\"/></method><signal name=\"PropertiesChanged\"><arg type=\"s\"/><arg type=\"a{sv}\"/><arg type=\"as\"/></signal></interface>\n");
    let m = |name: &str, args: &[(&str, &str)]| -> String {
        let mut s = format!("  <method name=\"{}\">", name);
        for (t, d) in args { s.push_str(&format!("<arg type=\"{}\" direction=\"{}\"/>", t, d)); }
        s.push_str("</method>\n");
        s
    };
    if let Some(i) = iface_of(path) {
        x.push_str(&format!(" <interface name=\"{}\">\n", i));
        let methods: Vec<String> = match i {
            "org.freedesktop.login1.Manager" => vec![
                m("GetSession", &[("s", "in"), ("o", "out")]), m("GetSessionByPID", &[("u", "in"), ("o", "out")]),
                m("GetUser", &[("u", "in"), ("o", "out")]), m("GetUserByPID", &[("u", "in"), ("o", "out")]),
                m("GetSeat", &[("s", "in"), ("o", "out")]), m("ListSessions", &[("a(susso)", "out")]),
                m("ListSeats", &[("a(so)", "out")]), m("ListUsers", &[("a(uso)", "out")]), m("ListInhibitors", &[("a(ssssuu)", "out")]),
                m("Inhibit", &[("s", "in"), ("s", "in"), ("s", "in"), ("s", "in"), ("h", "out")]),
                m("PowerOff", &[("b", "in")]), m("Reboot", &[("b", "in")]), m("Suspend", &[("b", "in")]), m("Hibernate", &[("b", "in")]),
                m("CanPowerOff", &[("s", "out")]), m("CanReboot", &[("s", "out")]), m("CanSuspend", &[("s", "out")]),
                m("CanHibernate", &[("s", "out")]), m("CanHybridSleep", &[("s", "out")]), m("CanSuspendThenHibernate", &[("s", "out")]),
                m("ActivateSession", &[("s", "in")]), m("LockSession", &[("s", "in")]), m("UnlockSession", &[("s", "in")]),
            ],
            "org.freedesktop.login1.Session" => vec![
                m("TakeControl", &[("b", "in")]), m("ReleaseControl", &[]), m("TakeDevice", &[("u", "in"), ("u", "in"), ("h", "out"), ("b", "out")]),
                m("ReleaseDevice", &[("u", "in"), ("u", "in")]), m("PauseDeviceComplete", &[("u", "in"), ("u", "in")]),
                m("Activate", &[]), m("Lock", &[]), m("Unlock", &[]), m("Terminate", &[]), m("SetIdleHint", &[("b", "in")]),
                m("SetLockedHint", &[("b", "in")]), m("SetType", &[("s", "in")]), m("SetBrightness", &[("s", "in"), ("s", "in"), ("u", "in")]),
            ],
            "org.freedesktop.login1.Seat" => vec![m("SwitchTo", &[("u", "in")]), m("ActivateSession", &[("s", "in")]), m("SwitchToNext", &[]), m("SwitchToPrevious", &[])],
            _ => vec![],
        };
        for s in methods { x.push_str(&s); }
        if i == "org.freedesktop.login1.Session" {
            x.push_str("  <signal name=\"PauseDevice\"><arg type=\"u\"/><arg type=\"u\"/><arg type=\"s\"/></signal>\n  <signal name=\"ResumeDevice\"><arg type=\"u\"/><arg type=\"u\"/><arg type=\"h\"/></signal>\n  <signal name=\"Lock\"/>\n  <signal name=\"Unlock\"/>\n");
        }
        if i == "org.freedesktop.login1.Manager" {
            x.push_str("  <signal name=\"SessionNew\"><arg type=\"s\"/><arg type=\"o\"/></signal>\n  <signal name=\"SessionRemoved\"><arg type=\"s\"/><arg type=\"o\"/></signal>\n  <signal name=\"SeatNew\"><arg type=\"s\"/><arg type=\"o\"/></signal>\n  <signal name=\"SeatRemoved\"><arg type=\"s\"/><arg type=\"o\"/></signal>\n  <signal name=\"PrepareForShutdown\"><arg type=\"b\"/></signal>\n  <signal name=\"PrepareForSleep\"><arg type=\"b\"/></signal>\n");
        }
        for (n, v) in props(st, i) { x.push_str(&format!("  <property name=\"{}\" type=\"{}\" access=\"read\"/>\n", n, v.sig())); }
        x.push_str(" </interface>\n");
    } else {
        // child nodes, so tools can walk the tree
        let kids: &[&str] = match path { "/" => &["org"], "/org" => &["freedesktop"], "/org/freedesktop" => &["login1"], _ => &[] };
        for k in kids { x.push_str(&format!(" <node name=\"{}\"/>\n", k)); }
    }
    if path == ROOT { x.push_str(" <node name=\"session\"/>\n <node name=\"seat\"/>\n <node name=\"user\"/>\n"); }
    x.push_str("</node>\n");
    x
}

/// The device node for a character device number.
fn device_path(major: u32, minor: u32) -> Option<String> {
    let guess = match major {
        226 if minor < 128 => format!("/dev/dri/card{}", minor),
        226 => format!("/dev/dri/renderD{}", minor),
        13 if minor >= 64 => format!("/dev/input/event{}", minor - 64),
        _ => String::new(),
    };
    let want = ((major as u64) << 8) | (minor as u64 & 0xff) | ((minor as u64 & !0xff) << 12);
    let is = |p: &str| sys::stat(p).map_or(false, |s| s.mode & sys::S_IFMT == sys::S_IFCHR && s.rdev == want);
    if !guess.is_empty() && is(&guess) { return Some(guess); }
    for dir in ["/dev/dri", "/dev/input", "/dev"] {
        for e in fs::read_dir(dir).unwrap_or_default() {
            let p = format!("{}/{}", dir, e.name);
            if is(&p) { return Some(p); }
        }
    }
    if !guess.is_empty() && fs::exists(&guess) { return Some(guess); }
    None
}

fn args_su(b: &[u8]) -> (Option<String>, Option<u32>, Option<u32>) {
    let mut r = R { b, p: 0 };
    let s = r.s();
    let mut r2 = R { b, p: 0 };
    let a = r2.u(); let c = r2.u();
    (s, a, c)
}

fn power(action: &str) {
    // bootd stops the services and syncs the disks
    let cmd = if action == "reboot" { "/sbin/reboot" } else { "/sbin/poweroff" };
    let _ = process::spawn(cmd, &[cmd], &[]);
}

/// The same facts as files, for sd_uid_get_display(3), sd_session_get_seat(3)
/// and friends of libelogind and libsystemd, which do not ask over D-Bus
/// (libseat, so Hyprland and Sway; xdg-desktop-portal, polkit agents).
fn publish(st: &State) {
    let d = "/run/systemd";
    for s in ["sessions", "users", "seats"] { let _ = fs::mkdir_p(&format!("{}/{}", d, s), 0o755); }
    for e in fs::read_dir(&format!("{}/users", d)).unwrap_or_default() { sys::unlink(&format!("{}/users/{}", d, e.name)); }
    let name = user_name(st.uid);
    let put = |f: String, t: String| { let _ = fs::write(&format!("{}/{}", d, f), t.as_bytes()); };
    put(String::from("sessions/c1"), format!("UID={}\nUSER={}\nACTIVE=1\nIS_DISPLAY=1\nSTATE=active\nREMOTE=0\nTYPE=wayland\nCLASS=user\nSEAT=seat0\nVTNR=1\nREALTIME={}\n", st.uid, name, st.since));
    put(format!("users/{}", st.uid), format!("NAME={}\nSTATE=active\nRUNTIME=/run/user/{}\nDISPLAY=c1\nSESSIONS=c1\nACTIVE_SESSIONS=c1\nSEATS=seat0\nACTIVE_SEATS=seat0\nONLINE_SESSIONS=c1\nONLINE_SEATS=seat0\n", name, st.uid));
    put(String::from("seats/seat0"), format!("IS_SEAT0=1\nCAN_MULTI_SESSION=0\nCAN_TTY=1\nCAN_GRAPHICAL=1\nACTIVE=c1\nACTIVE_UID={}\nSESSIONS=c1\nUIDS={}\n", st.uid, st.uid));
}

fn handle(bus: &mut Bus, st: &mut State, m: &Msg) {
    if m.kind != 1 { return; }
    let iface = m.iface.as_str();
    let member = m.member.as_str();
    match (iface, member) {
        ("org.freedesktop.DBus.Introspectable", "Introspect") | ("", "Introspect") => {
            let mut w = W::new(); w.s(&introspect(st, &m.path)); bus.reply(m, "s", &w.b, None); return;
        }
        ("org.freedesktop.DBus.Peer", "Ping") => { bus.reply(m, "", &[], None); return; }
        ("org.freedesktop.DBus.Peer", "GetMachineId") => {
            let id = fs::read_to_string("/etc/machine-id").unwrap_or_default();
            let mut w = W::new(); w.s(id.trim()); bus.reply(m, "s", &w.b, None); return;
        }
        ("org.freedesktop.DBus.Properties", "Get") => {
            let mut r = R { b: &m.body, p: 0 };
            let (i, n) = (r.s().unwrap_or_default(), r.s().unwrap_or_default());
            let i = if i.is_empty() { iface_of(&m.path).unwrap_or("").to_string() } else { i };
            match props(st, &i).into_iter().find(|(k, _)| *k == n) {
                Some((_, v)) => { let mut w = W::new(); v.variant(&mut w); bus.reply(m, "v", &w.b, None); }
                None => bus.error(m, "org.freedesktop.DBus.Error.UnknownProperty", &format!("unknown property {}", n)),
            }
            return;
        }
        ("org.freedesktop.DBus.Properties", "GetAll") => {
            let mut r = R { b: &m.body, p: 0 };
            let i = r.s().unwrap_or_default();
            let mut w = W::new();
            let a = w.arr(8);
            for (k, v) in props(st, &i) { w.align(8); w.s(k); v.variant(&mut w); }
            w.end(a);
            bus.reply(m, "a{sv}", &w.b, None);
            return;
        }
        ("org.freedesktop.DBus.Properties", "Set") => { bus.error(m, "org.freedesktop.DBus.Error.PropertyReadOnly", "read-only"); return; }
        _ => {}
    }
    let object = iface_of(&m.path);
    if object.is_none() { bus.error(m, "org.freedesktop.DBus.Error.UnknownObject", &format!("no object {}", m.path)); return; }
    let obj = object.unwrap();
    let o = |w: &mut W, p: &str| w.s(p);
    match (obj, member) {
        // ---- Manager
        ("org.freedesktop.login1.Manager", "GetSession") | ("org.freedesktop.login1.Manager", "GetSessionByPID") => {
            if member == "GetSessionByPID" {
                let (_, pid, _) = args_su(&m.body);
                // the session belongs to whoever runs it: the greeter (sddm) until a
                // user's session starts, which happens while the greeter still runs
                if let Some(u) = pid.filter(|p| *p != 0).and_then(uid_of_pid) { if st.controller.is_empty() || (u >= 1000 && u != st.uid) { st.uid = u; publish(st); } }
            }
            let mut w = W::new(); o(&mut w, SESSION); bus.reply(m, "o", &w.b, None);
        }
        ("org.freedesktop.login1.Manager", "GetSeat") => { let mut w = W::new(); o(&mut w, SEAT); bus.reply(m, "o", &w.b, None); }
        ("org.freedesktop.login1.Manager", "GetUser") | ("org.freedesktop.login1.Manager", "GetUserByPID") => {
            let (_, a, _) = args_su(&m.body);
            let uid = if member == "GetUser" { a.unwrap_or(st.uid) } else { a.and_then(uid_of_pid).unwrap_or(st.uid) };
            let mut w = W::new(); o(&mut w, &user_path(uid)); bus.reply(m, "o", &w.b, None);
        }
        ("org.freedesktop.login1.Manager", "ListSessions") => {
            let mut w = W::new(); let a = w.arr(8);
            w.align(8); w.s("c1"); w.u(st.uid); w.s(&user_name(st.uid)); w.s("seat0"); w.s(SESSION);
            w.end(a); bus.reply(m, "a(susso)", &w.b, None);
        }
        ("org.freedesktop.login1.Manager", "ListSeats") => {
            let mut w = W::new(); let a = w.arr(8); w.align(8); w.s("seat0"); w.s(SEAT); w.end(a); bus.reply(m, "a(so)", &w.b, None);
        }
        ("org.freedesktop.login1.Manager", "ListUsers") => {
            let mut w = W::new(); let a = w.arr(8); w.align(8); w.u(st.uid); w.s(&user_name(st.uid)); w.s(&user_path(st.uid)); w.end(a);
            bus.reply(m, "a(uso)", &w.b, None);
        }
        ("org.freedesktop.login1.Manager", "ListInhibitors") => { let mut w = W::new(); let a = w.arr(8); w.end(a); bus.reply(m, "a(ssssuu)", &w.b, None); }
        ("org.freedesktop.login1.Manager", "Inhibit") => {
            match sys::pipe() {
                Ok((r, wr)) => { sys::close(wr); bus.reply(m, "h", &0u32.to_le_bytes(), Some(r)); sys::close(r); }
                Err(_) => bus.error(m, "org.freedesktop.DBus.Error.Failed", "pipe"),
            }
        }
        ("org.freedesktop.login1.Manager", n) if n.starts_with("Can") => {
            // suspend = the kernel's suspend-to-idle (/sys/power/state)
            let can_sleep = fs::exists("/sys/power/state");
            let v = if n == "CanPowerOff" || n == "CanReboot" || (n == "CanSuspend" && can_sleep) { "yes" } else { "na" };
            let mut w = W::new(); w.s(v); bus.reply(m, "s", &w.b, None);
        }
        ("org.freedesktop.login1.Manager", "PowerOff") | ("org.freedesktop.login1.Manager", "Reboot") => {
            bus.reply(m, "", &[], None);
            let mut w = W::new(); w.bool(true);
            bus.signal(ROOT, "org.freedesktop.login1.Manager", "PrepareForShutdown", "b", &w.b);
            power(if member == "Reboot" { "reboot" } else { "poweroff" });
        }
        ("org.freedesktop.login1.Manager", "Suspend") if fs::exists("/sys/power/state") => {
            bus.reply(m, "", &[], None);
            let mut w = W::new(); w.bool(true);
            bus.signal(ROOT, "org.freedesktop.login1.Manager", "PrepareForSleep", "b", &w.b);
            // give the screen locker a moment to cover the session
            sys::sleep_ms(700);
            // returns after the wake-up (every task is frozen meanwhile)
            if fs::write("/sys/power/state", b"mem\n").is_err() { eprintln!("tnu-logind: suspend failed"); }
            let mut w = W::new(); w.bool(false);
            bus.signal(ROOT, "org.freedesktop.login1.Manager", "PrepareForSleep", "b", &w.b);
        }
        ("org.freedesktop.login1.Manager", "Suspend") | ("org.freedesktop.login1.Manager", "Hibernate") | ("org.freedesktop.login1.Manager", "HybridSleep") => {
            bus.error(m, "org.freedesktop.login1.SleepVerbNotSupported", "hibernation is not supported on FreeTNU");
        }
        // ---- Session
        ("org.freedesktop.login1.Session", "TakeControl") => {
            if !st.controller.is_empty() && st.controller != m.sender {
                // the previous controller went away without telling us (or
                // force): hand control over, like logind with force=true
                st.devices.clear();
            }
            st.controller = m.sender.clone();
            bus.reply(m, "", &[], None);
        }
        ("org.freedesktop.login1.Session", "ReleaseControl") => {
            if st.controller == m.sender { st.controller.clear(); st.devices.clear(); }
            bus.reply(m, "", &[], None);
        }
        ("org.freedesktop.login1.Session", "TakeDevice") => {
            if st.controller != m.sender { bus.error(m, "org.freedesktop.login1.NotInControl", "you are not in control of this session"); return; }
            let mut r = R { b: &m.body, p: 0 };
            let (maj, min) = (r.u().unwrap_or(0), r.u().unwrap_or(0));
            let Some(p) = device_path(maj, min) else { bus.error(m, "org.freedesktop.login1.DeviceNotFound", &format!("no device {}:{}", maj, min)); return; };
            let fd = sys::open(&p, 2 | 0o4000 | 0o2000000, 0); // O_RDWR | O_NONBLOCK | O_CLOEXEC
            if fd < 0 { bus.error(m, "org.freedesktop.DBus.Error.AccessDenied", &format!("cannot open {}: {}", p, sys::strerror(fd))); return; }
            let mut w = W::new(); w.u(0); w.bool(false);
            bus.reply(m, "hb", &w.b, Some(fd as i32));
            sys::close(fd as i32);
            if !st.devices.contains(&(maj, min)) { st.devices.push((maj, min)); }
        }
        ("org.freedesktop.login1.Session", "ReleaseDevice") => {
            let mut r = R { b: &m.body, p: 0 };
            let d = (r.u().unwrap_or(0), r.u().unwrap_or(0));
            st.devices.retain(|x| *x != d);
            bus.reply(m, "", &[], None);
        }
        ("org.freedesktop.login1.Session", "Lock") | ("org.freedesktop.login1.Session", "Unlock") => {
            bus.reply(m, "", &[], None);
            bus.signal(SESSION, "org.freedesktop.login1.Session", member, "", &[]);
        }
        ("org.freedesktop.login1.Session", "Terminate") => { bus.reply(m, "", &[], None); }
        ("org.freedesktop.login1.Session", "SetBrightness") => {
            // (subsystem "backlight" or "leds", device name, value): the session's user may set it without root
            let mut r = R { b: &m.body, p: 0 };
            let (sub, name, val) = (r.s().unwrap_or_default(), r.s().unwrap_or_default(), r.u().unwrap_or(0));
            if !matches!(sub.as_str(), "backlight" | "leds") || name.is_empty() || name.contains('/') || name.starts_with('.') {
                bus.error(m, "org.freedesktop.DBus.Error.InvalidArgs", "invalid device"); return;
            }
            match fs::write(&format!("/sys/class/{}/{}/brightness", sub, name), format!("{}\n", val).as_bytes()) {
                Ok(()) => bus.reply(m, "", &[], None),
                Err(_) => bus.error(m, "org.freedesktop.DBus.Error.Failed", &format!("cannot set the brightness of {}", name)),
            }
        }
        ("org.freedesktop.login1.Session", _) | ("org.freedesktop.login1.Seat", _) | ("org.freedesktop.login1.User", _)
        | ("org.freedesktop.login1.Manager", "ActivateSession") | ("org.freedesktop.login1.Manager", "LockSession")
        | ("org.freedesktop.login1.Manager", "UnlockSession") | ("org.freedesktop.login1.Manager", "ActivateSessionOnSeat") => {
            // Activate, PauseDeviceComplete, SetIdleHint, SetLockedHint, SetType, SwitchTo, ...: nothing to do with one session
            bus.reply(m, "", &[], None);
        }
        _ => bus.error(m, "org.freedesktop.DBus.Error.UnknownMethod", &format!("{}.{} is not implemented", obj, member)),
    }
}

fn main() -> i32 {
    // the bus may still be starting
    let mut bus = None;
    for _ in 0..100 {
        match Bus::connect() { Ok(b) => { bus = Some(b); break; } Err(_) => sys::sleep_ms(200) }
    }
    let Some(mut bus) = bus else { eprintln!("tnu-logind: cannot connect to the system bus at {}", BUS); return 1; };
    let mut later = Vec::new();
    let s = bus.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", "", &[]);
    if bus.wait_reply(s, &mut later).map_or(true, |m| m.kind != 2) { eprintln!("tnu-logind: Hello refused"); return 1; }
    let mut w = W::new(); w.s("org.freedesktop.login1"); w.u(4);
    let s = bus.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName", "su", &w.b);
    match bus.wait_reply(s, &mut later) {
        Some(m) if m.kind == 2 && R { b: &m.body, p: 0 }.u() == Some(1) => {}
        Some(m) if m.kind == 3 => { eprintln!("tnu-logind: cannot own org.freedesktop.login1 (missing bus policy?)"); return 1; }
        _ => { eprintln!("tnu-logind: org.freedesktop.login1 is already owned"); return 1; }
    }
    // follow clients that disconnect, to drop session control
    let mut w = W::new(); w.s("type='signal',sender='org.freedesktop.DBus',member='NameOwnerChanged'");
    bus.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", "s", &w.b);
    let mut st = State { uid: 1000, controller: String::new(), since: sys::clock_realtime().0 * 1_000_000, devices: Vec::new() };
    publish(&st);
    sys::klog("tnu-logind: providing org.freedesktop.login1 (seat0)");
    for m in later.drain(..) { handle(&mut bus, &mut st, &m); }
    while let Some(m) = bus.recv() {
        if m.kind == 4 && m.member == "NameOwnerChanged" {
            let mut r = R { b: &m.body, p: 0 };
            let (name, _old, new) = (r.s().unwrap_or_default(), r.s().unwrap_or_default(), r.s().unwrap_or_default());
            if new.is_empty() && name == st.controller { st.controller.clear(); st.devices.clear(); }
            continue;
        }
        handle(&mut bus, &mut st, &m);
    }
    eprintln!("tnu-logind: the system bus went away");
    1
}
