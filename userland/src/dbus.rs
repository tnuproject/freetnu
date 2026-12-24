//! A small D-Bus client for FreeTNU's system services: the wire format
//! (little endian), typed values marshalled by signature, and a connection to
//! the system bus with SCM_RIGHTS descriptor passing.
//!
//! Values carry their own type (`Val`), so nested containers such as the
//! `a{sa{sv}}` connection settings of NetworkManager can be read and written.
use alloc::{boxed::Box, format, string::{String, ToString}, vec, vec::Vec};
use crate::{net, sys};

pub const SYSTEM_BUS: &str = "/run/dbus/system_bus_socket";

// ------------------------------------------------------------------ values

#[derive(Clone, Debug, PartialEq)]
pub enum Val {
    Y(u8), B(bool), N(i16), Q(u16), I(i32), U(u32), X(i64), T(u64), D(f64),
    S(String), O(String), G(String),
    /// Unix descriptor: the index into the message's descriptor list
    H(u32),
    /// Array: element signature and elements
    A(String, Vec<Val>),
    /// Dictionary entry (only inside an array)
    E(Box<Val>, Box<Val>),
    /// Struct
    R(Vec<Val>),
    /// Variant
    V(Box<Val>),
}

impl Val {
    pub fn sig(&self) -> String {
        match self {
            Val::Y(_) => "y".into(), Val::B(_) => "b".into(), Val::N(_) => "n".into(), Val::Q(_) => "q".into(),
            Val::I(_) => "i".into(), Val::U(_) => "u".into(), Val::X(_) => "x".into(), Val::T(_) => "t".into(),
            Val::D(_) => "d".into(), Val::S(_) => "s".into(), Val::O(_) => "o".into(), Val::G(_) => "g".into(),
            Val::H(_) => "h".into(), Val::V(_) => "v".into(),
            Val::A(e, _) => format!("a{}", e),
            Val::E(k, v) => format!("{{{}{}}}", k.sig(), v.sig()),
            Val::R(f) => { let mut s = String::from("("); for x in f { s.push_str(&x.sig()); } s.push(')'); s }
        }
    }
    pub fn str(&self) -> Option<&str> { match self { Val::S(s) | Val::O(s) | Val::G(s) => Some(s), Val::V(v) => v.str(), _ => None } }
    pub fn u32(&self) -> Option<u32> {
        match self { Val::U(v) => Some(*v), Val::I(v) => Some(*v as u32), Val::Y(v) => Some(*v as u32), Val::Q(v) => Some(*v as u32), Val::B(b) => Some(*b as u32), Val::V(v) => v.u32(), _ => None }
    }
    pub fn bool(&self) -> Option<bool> { match self { Val::B(b) => Some(*b), Val::V(v) => v.bool(), _ => None } }
    /// The bytes of an `ay`
    pub fn bytes(&self) -> Option<Vec<u8>> {
        match self {
            Val::A(_, v) => v.iter().map(|x| if let Val::Y(b) = x { Some(*b) } else { None }).collect(),
            Val::V(v) => v.bytes(),
            _ => None,
        }
    }
    /// Look a key up in a dictionary (`a{s?}`); variants are unwrapped.
    pub fn get(&self, key: &str) -> Option<&Val> {
        match self {
            Val::A(_, v) => v.iter().find_map(|e| match e {
                Val::E(k, x) if k.str() == Some(key) => Some(match &**x { Val::V(i) => &**i, o => o }),
                _ => None,
            }),
            Val::V(v) => v.get(key),
            _ => None,
        }
    }
    pub fn items(&self) -> &[Val] { match self { Val::A(_, v) => v, Val::R(v) => v, _ => &[] } }
}

pub fn s(v: &str) -> Val { Val::S(v.to_string()) }
pub fn o(v: &str) -> Val { Val::O(v.to_string()) }
pub fn v(x: Val) -> Val { Val::V(Box::new(x)) }
pub fn ay(b: &[u8]) -> Val { Val::A("y".into(), b.iter().map(|x| Val::Y(*x)).collect()) }
pub fn ao(paths: &[String]) -> Val { Val::A("o".into(), paths.iter().map(|p| Val::O(p.clone())).collect()) }
pub fn as_(items: &[&str]) -> Val { Val::A("s".into(), items.iter().map(|x| s(x)).collect()) }
/// `a{sv}` from (name, value) pairs
pub fn asv(items: Vec<(&str, Val)>) -> Val {
    Val::A("{sv}".into(), items.into_iter().map(|(k, x)| Val::E(Box::new(s(k)), Box::new(v(x)))).collect())
}
/// `a{sa{sv}}` (NetworkManager connection settings)
pub fn asasv(groups: Vec<(&str, Vec<(&str, Val)>)>) -> Val {
    Val::A("{sa{sv}}".into(), groups.into_iter().map(|(k, g)| Val::E(Box::new(s(k)), Box::new(asv(g)))).collect())
}

fn align_of(sig: u8) -> usize {
    match sig { b'y' | b'g' | b'v' => 1, b'n' | b'q' => 2, b'x' | b't' | b'd' | b'(' | b'{' => 8, _ => 4 }
}

/// End index of the single complete type starting at `i`.
fn type_end(sig: &[u8], i: usize) -> usize {
    match sig.get(i) {
        Some(b'a') => type_end(sig, i + 1),
        Some(b'(') | Some(b'{') => {
            let mut j = i + 1;
            while j < sig.len() && sig[j] != b')' && sig[j] != b'}' { j = type_end(sig, j); }
            j + 1
        }
        Some(_) => i + 1,
        None => i,
    }
}

// ------------------------------------------------------------------ wire format

pub struct W { pub b: Vec<u8> }
impl W {
    pub fn new() -> W { W { b: Vec::new() } }
    pub fn align(&mut self, n: usize) { while self.b.len() % n != 0 { self.b.push(0); } }
    pub fn y(&mut self, x: u8) { self.b.push(x); }
    pub fn u(&mut self, x: u32) { self.align(4); self.b.extend_from_slice(&x.to_le_bytes()); }
    pub fn s(&mut self, x: &str) { self.u(x.len() as u32); self.b.extend_from_slice(x.as_bytes()); self.b.push(0); }
    pub fn g(&mut self, x: &str) { self.b.push(x.len() as u8); self.b.extend_from_slice(x.as_bytes()); self.b.push(0); }
    pub fn put(&mut self, x: &Val) {
        match x {
            Val::Y(n) => self.y(*n),
            Val::B(b) => self.u(*b as u32),
            Val::N(n) => { self.align(2); self.b.extend_from_slice(&n.to_le_bytes()); }
            Val::Q(n) => { self.align(2); self.b.extend_from_slice(&n.to_le_bytes()); }
            Val::I(n) => { self.align(4); self.b.extend_from_slice(&n.to_le_bytes()); }
            Val::U(n) | Val::H(n) => self.u(*n),
            Val::X(n) => { self.align(8); self.b.extend_from_slice(&n.to_le_bytes()); }
            Val::T(n) => { self.align(8); self.b.extend_from_slice(&n.to_le_bytes()); }
            Val::D(n) => { self.align(8); self.b.extend_from_slice(&n.to_bits().to_le_bytes()); }
            Val::S(t) | Val::O(t) => self.s(t),
            Val::G(t) => self.g(t),
            Val::V(i) => { self.g(&i.sig()); self.put(i); }
            Val::A(es, items) => {
                self.u(0);
                let slot = self.b.len() - 4;
                self.align(align_of(es.as_bytes()[0]));
                let start = self.b.len();
                for it in items { self.put(it); }
                let n = (self.b.len() - start) as u32;
                self.b[slot..slot + 4].copy_from_slice(&n.to_le_bytes());
            }
            Val::E(k, x) => { self.align(8); self.put(k); self.put(x); }
            Val::R(f) => { self.align(8); for x in f { self.put(x); } }
        }
    }
}

pub struct R<'a> { pub b: &'a [u8], pub p: usize }
impl<'a> R<'a> {
    pub fn new(b: &'a [u8]) -> R<'a> { R { b, p: 0 } }
    fn align(&mut self, n: usize) { self.p = (self.p + n - 1) / n * n; }
    fn take(&mut self, n: usize) -> Option<&'a [u8]> { let v = self.b.get(self.p..self.p + n)?; self.p += n; Some(v) }
    fn u(&mut self) -> Option<u32> { self.align(4); Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?)) }
    fn str(&mut self, n: usize) -> Option<String> { let v = core::str::from_utf8(self.take(n)?).ok()?.to_string(); self.p += 1; Some(v) }
    /// One value of the complete type at `sig[i..]`
    pub fn get(&mut self, sig: &[u8], i: usize) -> Option<Val> {
        Some(match *sig.get(i)? {
            b'y' => Val::Y(self.take(1)?[0]),
            b'b' => Val::B(self.u()? != 0),
            b'n' => { self.align(2); Val::N(i16::from_le_bytes(self.take(2)?.try_into().ok()?)) }
            b'q' => { self.align(2); Val::Q(u16::from_le_bytes(self.take(2)?.try_into().ok()?)) }
            b'i' => Val::I(self.u()? as i32),
            b'u' => Val::U(self.u()?),
            b'h' => Val::H(self.u()?),
            b'x' => { self.align(8); Val::X(i64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
            b't' => { self.align(8); Val::T(u64::from_le_bytes(self.take(8)?.try_into().ok()?)) }
            b'd' => { self.align(8); Val::D(f64::from_bits(u64::from_le_bytes(self.take(8)?.try_into().ok()?))) }
            b's' => { let n = self.u()? as usize; Val::S(self.str(n)?) }
            b'o' => { let n = self.u()? as usize; Val::O(self.str(n)?) }
            b'g' => { let n = self.take(1)?[0] as usize; Val::G(self.str(n)?) }
            b'v' => {
                let n = self.take(1)?[0] as usize;
                let inner = self.str(n)?;
                Val::V(Box::new(self.get(inner.as_bytes(), 0)?))
            }
            b'a' => {
                let n = self.u()? as usize;
                let es = i + 1;
                self.align(align_of(*sig.get(es)?));
                let end = self.p + n;
                if end > self.b.len() { return None; }
                let mut items = Vec::new();
                while self.p < end { items.push(self.get(sig, es)?); }
                Val::A(core::str::from_utf8(&sig[es..type_end(sig, es)]).ok()?.to_string(), items)
            }
            b'{' => {
                self.align(8);
                let k = self.get(sig, i + 1)?;
                let x = self.get(sig, type_end(sig, i + 1))?;
                Val::E(Box::new(k), Box::new(x))
            }
            b'(' => {
                self.align(8);
                let mut f = Vec::new();
                let mut j = i + 1;
                while j < sig.len() && sig[j] != b')' { f.push(self.get(sig, j)?); j = type_end(sig, j); }
                Val::R(f)
            }
            _ => return None,
        })
    }
    /// Every value of a message body with signature `sig`
    pub fn all(&mut self, sig: &str) -> Option<Vec<Val>> {
        let b = sig.as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < b.len() { out.push(self.get(b, i)?); i = type_end(b, i); }
        Some(out)
    }
}

// ------------------------------------------------------------------ messages

pub const CALL: u8 = 1; pub const RETURN: u8 = 2; pub const ERROR: u8 = 3; pub const SIGNAL: u8 = 4;

#[derive(Default, Clone, Debug)]
pub struct Msg {
    pub kind: u8, pub flags: u8, pub serial: u32, pub reply_to: u32,
    pub path: String, pub iface: String, pub member: String, pub error: String,
    pub dest: String, pub sender: String, pub sig: String, pub body: Vec<u8>,
}

impl Msg {
    /// The body as typed values (empty when it does not parse)
    pub fn args(&self) -> Vec<Val> { R::new(&self.body).all(&self.sig).unwrap_or_default() }
    pub fn no_reply(&self) -> bool { self.flags & 1 != 0 }
}

fn parse(m: &[u8]) -> Option<Msg> {
    if m.first() != Some(&b'l') { return None; }
    let mut r = R::new(m);
    r.p = 1;
    let mut msg = Msg { kind: r.take(1)?[0], flags: r.take(1)?[0], ..Default::default() };
    r.p = 4;
    let blen = r.u()? as usize;
    msg.serial = r.u()?;
    let flen = r.u()? as usize;
    let fend = 16 + flen;
    while r.p < fend {
        r.align(8);
        if r.p >= fend { break; }
        let code = r.take(1)?[0];
        let x = r.get(b"v", 0)?;
        let x = match x { Val::V(i) => *i, o => o };
        match (code, &x) {
            (1, Val::O(t)) => msg.path = t.clone(),
            (2, Val::S(t)) => msg.iface = t.clone(),
            (3, Val::S(t)) => msg.member = t.clone(),
            (4, Val::S(t)) => msg.error = t.clone(),
            (5, Val::U(n)) => msg.reply_to = *n,
            (6, Val::S(t)) => msg.dest = t.clone(),
            (7, Val::S(t)) => msg.sender = t.clone(),
            (8, Val::G(t)) => msg.sig = t.clone(),
            _ => {}
        }
    }
    let start = (fend + 7) / 8 * 8;
    msg.body = m.get(start..start + blen)?.to_vec();
    Some(msg)
}

fn field(w: &mut W, code: u8, x: Val) { w.align(8); w.y(code); w.put(&v(x)); }

// ------------------------------------------------------------------ connection

pub struct Bus { pub fd: i32, serial: u32, buf: Vec<u8>, pub queue: Vec<Msg>, pub name: String }

impl Bus {
    /// Connect and authenticate (EXTERNAL, with descriptor passing); then Hello.
    pub fn connect(path: &str) -> Result<Bus, String> {
        let fd = net::socket(net::AF_UNIX, net::SOCK_STREAM | net::SOCK_CLOEXEC, 0) as i32;
        if fd < 0 { return Err("socket".into()); }
        let mut sa = vec![1u8, 0];
        sa.extend_from_slice(path.as_bytes());
        sa.push(0);
        if net::connect(fd, &sa) < 0 { sys::close(fd); return Err(format!("cannot connect to {}", path)); }
        let uid = format!("{}", sys::geteuid());
        let hex: String = uid.bytes().map(|c| format!("{:02x}", c)).collect();
        let mut b = Bus { fd, serial: 0, buf: Vec::new(), queue: Vec::new(), name: String::new() };
        b.raw(format!("\0AUTH EXTERNAL {}\r\n", hex).as_bytes());
        if !b.line().starts_with("OK") { return Err("authentication refused".into()); }
        b.raw(b"NEGOTIATE_UNIX_FD\r\n");
        let _ = b.line();
        b.raw(b"BEGIN\r\n");
        let r = b.call_wait("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "Hello", &[]).ok_or("Hello refused")?;
        b.name = r.args().first().and_then(|x| x.str().map(String::from)).unwrap_or_default();
        Ok(b)
    }
    /// RequestName with DO_NOT_QUEUE: true when we are the primary owner.
    pub fn own(&mut self, name: &str) -> bool {
        match self.call_wait("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "RequestName", &[s(name), Val::U(4)]) {
            Some(m) if m.kind == RETURN => m.args().first().and_then(|x| x.u32()) == Some(1),
            _ => false,
        }
    }
    pub fn add_match(&mut self, rule: &str) {
        self.call("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "AddMatch", &[s(rule)]);
    }
    /// The Unix uid of a bus client
    pub fn uid_of(&mut self, sender: &str) -> Option<u32> {
        let m = self.call_wait("org.freedesktop.DBus", "/org/freedesktop/DBus", "org.freedesktop.DBus", "GetConnectionUnixUser", &[s(sender)])?;
        if m.kind != RETURN { return None; }
        m.args().first().and_then(|x| x.u32())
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

    fn take_buffered(&mut self) -> Option<Msg> {
        while self.buf.len() >= 16 {
            let blen = u32::from_le_bytes(self.buf[4..8].try_into().unwrap()) as usize;
            let flen = u32::from_le_bytes(self.buf[12..16].try_into().unwrap()) as usize;
            let total = (16 + flen + 7) / 8 * 8 + blen;
            if self.buf.len() < total { return None; }
            let m: Vec<u8> = self.buf.drain(..total).collect();
            if let Some(msg) = parse(&m) { return Some(msg); }
        }
        None
    }

    /// Wait up to `ms` milliseconds (-1: forever) for a message.
    /// Ok(None) on timeout, Err when the bus went away.
    pub fn recv(&mut self, ms: i32) -> Result<Option<Msg>, ()> {
        if !self.queue.is_empty() { return Ok(Some(self.queue.remove(0))); }
        loop {
            if let Some(m) = self.take_buffered() { return Ok(Some(m)); }
            let mut pfd = [0u8; 8];
            pfd[..4].copy_from_slice(&self.fd.to_le_bytes());
            pfd[4..6].copy_from_slice(&1u16.to_le_bytes()); // POLLIN
            let r = unsafe { sys::syscall3(7, pfd.as_mut_ptr() as u64, 1, ms as i64 as u64) };
            if r == 0 { return Ok(None); }
            if r < 0 { if r == -4 { continue; } return Err(()); }
            // recvmsg: descriptors sent to us are closed (we never need them)
            let mut t = vec![0u8; 65536];
            let mut ctl = [0u8; 256];
            let mut iov = [t.as_mut_ptr() as u64, t.len() as u64];
            let mut mh = [0u64; 7];
            mh[2] = iov.as_mut_ptr() as u64; mh[3] = 1; mh[4] = ctl.as_mut_ptr() as u64; mh[5] = ctl.len() as u64;
            let n = unsafe { sys::syscall6(47, self.fd as u64, mh.as_mut_ptr() as u64, 0x40000000, 0, 0, 0) };
            if n == -4 || n == -11 { continue; }
            if n <= 0 { return Err(()); }
            let clen = mh[5] as usize;
            if clen >= 20 && ctl[12] == 1 {
                let l = u64::from_le_bytes(ctl[..8].try_into().unwrap()) as usize;
                let mut o = 16;
                while o + 4 <= l.min(clen) { sys::close(i32::from_le_bytes(ctl[o..o + 4].try_into().unwrap())); o += 4; }
            }
            self.buf.extend_from_slice(&t[..n as usize]);
        }
    }

    fn send(&mut self, kind: u8, fields: &dyn Fn(&mut W), body: &[Val], fd: Option<i32>) -> u32 {
        self.serial += 1;
        let mut bw = W::new();
        let mut sig = String::new();
        for x in body { bw.put(x); sig.push_str(&x.sig()); }
        let mut w = W::new();
        w.y(b'l'); w.y(kind); w.y(if kind == CALL { 0 } else { 1 }); w.y(1);
        w.u(bw.b.len() as u32);
        w.u(self.serial);
        w.u(0);
        let slot = w.b.len() - 4;
        fields(&mut w);
        if !sig.is_empty() { field(&mut w, 8, Val::G(sig)); }
        if fd.is_some() { field(&mut w, 9, Val::U(1)); }
        let n = (w.b.len() - 16) as u32;
        w.b[slot..slot + 4].copy_from_slice(&n.to_le_bytes());
        w.align(8);
        w.b.extend_from_slice(&bw.b);
        match fd {
            None => { net::write_all(self.fd, &w.b); }
            Some(f) => {
                let mut ctl = [0u8; 24];
                ctl[..8].copy_from_slice(&20u64.to_le_bytes());
                ctl[8..12].copy_from_slice(&1i32.to_le_bytes());
                ctl[12..16].copy_from_slice(&1i32.to_le_bytes());
                ctl[16..20].copy_from_slice(&f.to_le_bytes());
                let mut iov = [w.b.as_ptr() as u64, w.b.len() as u64];
                let mut mh = [0u64; 7];
                mh[2] = iov.as_mut_ptr() as u64; mh[3] = 1; mh[4] = ctl.as_ptr() as u64; mh[5] = 24;
                let n = unsafe { sys::syscall6(46, self.fd as u64, mh.as_ptr() as u64, 0x4000, 0, 0, 0) };
                if n > 0 && (n as usize) < w.b.len() { net::write_all(self.fd, &w.b[n as usize..]); }
            }
        }
        self.serial
    }

    pub fn call(&mut self, dest: &str, path: &str, iface: &str, member: &str, body: &[Val]) -> u32 {
        let (d, p, i, m) = (dest.to_string(), path.to_string(), iface.to_string(), member.to_string());
        self.send(CALL, &|w| { field(w, 1, Val::O(p.clone())); field(w, 2, s(&i)); field(w, 3, s(&m)); field(w, 6, s(&d)); }, body, None)
    }
    /// Call and wait for the answer; other traffic is queued for `recv`.
    pub fn call_wait(&mut self, dest: &str, path: &str, iface: &str, member: &str, body: &[Val]) -> Option<Msg> { self.call_wait_for(25_000, dest, path, iface, member, body) }
    pub fn call_wait_for(&mut self, ms: i32, dest: &str, path: &str, iface: &str, member: &str, body: &[Val]) -> Option<Msg> {
        let serial = self.call(dest, path, iface, member, body);
        let mut later = Vec::new();
        let r = loop {
            match self.recv_raw(ms) {
                Some(m) if (m.kind == RETURN || m.kind == ERROR) && m.reply_to == serial => break Some(m),
                Some(m) => later.push(m),
                None => break None,
            }
        };
        self.queue.extend(later);
        r
    }
    fn recv_raw(&mut self, ms: i32) -> Option<Msg> {
        loop {
            if let Some(m) = self.take_buffered() { return Some(m); }
            // bypass the queue: it holds what we already deferred
            let q = core::mem::take(&mut self.queue);
            let r = self.recv(ms);
            self.queue = q;
            return r.ok().flatten();
        }
    }
    pub fn reply(&mut self, to: &Msg, body: &[Val]) { self.reply_fd(to, body, None); }
    pub fn reply_fd(&mut self, to: &Msg, body: &[Val], fd: Option<i32>) {
        if to.no_reply() { return; }
        let (sr, d) = (to.serial, to.sender.clone());
        self.send(RETURN, &|w| { field(w, 5, Val::U(sr)); if !d.is_empty() { field(w, 6, s(&d)); } }, body, fd);
    }
    pub fn error(&mut self, to: &Msg, name: &str, text: &str) {
        if to.no_reply() { return; }
        let (sr, d, n) = (to.serial, to.sender.clone(), name.to_string());
        self.send(ERROR, &|w| { field(w, 4, s(&n)); field(w, 5, Val::U(sr)); if !d.is_empty() { field(w, 6, s(&d)); } }, &[s(text)], None);
    }
    pub fn signal(&mut self, path: &str, iface: &str, member: &str, body: &[Val]) {
        let (p, i, m) = (path.to_string(), iface.to_string(), member.to_string());
        self.send(SIGNAL, &|w| { field(w, 1, Val::O(p.clone())); field(w, 2, s(&i)); field(w, 3, s(&m)); }, body, None);
    }
    /// org.freedesktop.DBus.Properties.PropertiesChanged
    pub fn props_changed(&mut self, path: &str, iface: &str, changed: Vec<(&str, Val)>) {
        if changed.is_empty() { return; }
        self.signal(path, "org.freedesktop.DBus.Properties", "PropertiesChanged", &[s(iface), asv(changed), Val::A("s".into(), Vec::new())]);
    }
}
