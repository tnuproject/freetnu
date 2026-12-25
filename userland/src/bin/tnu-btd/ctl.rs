//! The socket of the command `bluetooth` (/run/tnu-btd.sock): lines of text.
//! A request is one line; the answer is lines and then "OK" or "ERR why".
//! In between may come "SHOW what" and "ASK what", which wants a line back.
use crate::dev::{self, Addr, Dev};
use crate::{Ask, Bt, Reply};
use tnu::prelude::*;
use tnu::{fs, net, sys, users};

pub const SOCK: &str = "/run/tnu-btd.sock";
struct Client { id: u32, fd: i32, buf: Vec<u8>, busy: bool, asking: Option<(Addr, Ask)>, dead: bool }
pub struct Ctl { fd: i32, last: u32, v: Vec<Client> }

impl Ctl {
    pub fn new() -> Ctl {
        sys::unlink(SOCK);
        let fd = net::socket(net::AF_UNIX, net::SOCK_STREAM | net::SOCK_CLOEXEC | net::SOCK_NONBLOCK, 0) as i32;
        let mut sa = vec![1u8, 0];
        sa.extend_from_slice(SOCK.as_bytes());
        sa.push(0);
        net::bind(fd, &sa);
        // root and the group bluetooth; without such a group, the administrators
        let groups = fs::read_to_string("/etc/group").unwrap_or_default();
        let gid = |name: &str| groups.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':')?.split(':').nth(1)?.parse().ok());
        sys::chown(SOCK, 0, gid("bluetooth").or_else(|| gid("wheel")).unwrap_or(0));
        sys::chmod(SOCK, 0o660);
        net::listen(fd, 8);
        let _ = users::by_uid(0);
        Ctl { fd, last: 0, v: Vec::new() }
    }
    pub fn fds(&self) -> Vec<i32> { let mut f = vec![self.fd]; f.extend(self.v.iter().map(|c| c.fd)); f }
    pub fn somebody(&self) -> bool { self.v.iter().any(|c| c.busy) }
    fn say(&mut self, id: u32, t: &str) { if let Some(c) = self.v.iter_mut().find(|c| c.id == id) { if !net::write_all(c.fd, format!("{}\n", t).as_bytes()) { c.dead = true; } } }
    pub fn finish(&mut self, id: u32, r: Result<(), &str>) {
        if let Some(c) = self.v.iter_mut().find(|c| c.id == id) { (c.busy, c.asking) = (false, None); }
        match r { Ok(()) => self.say(id, "OK"), Err(e) => self.say(id, &format!("ERR {}", e)) }
    }
    pub fn ask(&mut self, id: u32, a: &Addr, q: Ask) -> bool {
        let t = match q { Ask::Confirm(n) => format!("ASK confirm {:06}", n), Ask::Allow => String::from("ASK allow"), Ask::Show(n) | Ask::ShowPin(n) => format!("SHOW {:06}", n), Ask::Passkey => String::from("ASK passkey"), Ask::Pin => String::from("ASK pin") };
        let Some(c) = self.v.iter_mut().find(|c| c.id == id && !c.dead) else { return false };
        if !matches!(q, Ask::Show(_) | Ask::ShowPin(_)) { c.asking = Some((*a, q)); }
        self.say(id, &t);
        true
    }
    /// Whole lines that have come: (client, line)
    fn lines(&mut self) -> Vec<(u32, String)> {
        loop {
            let f = net::accept(self.fd) as i32;
            if f < 0 { break; }
            sys::fcntl(f, 4, 0o4000);
            self.last += 1;
            self.v.push(Client { id: self.last, fd: f, buf: Vec::new(), busy: false, asking: None, dead: false });
        }
        let mut out = Vec::new();
        for c in self.v.iter_mut() {
            let mut b = [0u8; 512];
            loop { let n = sys::read(c.fd, &mut b); if n > 0 { c.buf.extend_from_slice(&b[..n as usize]); if c.buf.len() > 4096 { c.dead = true; break; } } else { if n != -11 { c.dead = true; } break; } }
            while let Some(p) = c.buf.iter().position(|x| *x == b'\n') { let l: Vec<u8> = c.buf.drain(..=p).collect(); out.push((c.id, String::from_utf8_lossy(&l).trim().to_string())); }
        }
        self.v.retain(|c| { if c.dead { sys::close(c.fd); } !c.dead });
        out
    }
    /// There is no controller: say so to whoever asks.
    pub fn nothing(&mut self, why: &str) { for (id, _) in self.lines() { self.finish(id, Err(why)); } }
    pub fn reset(&mut self) { let v: Vec<u32> = self.v.iter().filter(|c| c.busy).map(|c| c.id).collect(); for id in v { self.finish(id, Err("the controller is gone")); } }
}

fn line(d: &Dev) -> String {
    let mut f = Vec::new();
    if d.conn.is_some() { f.push("connected"); }
    if d.bonded { f.push("paired"); }
    if d.blocked { f.push("blocked"); }
    format!("{}\t{}\t{}\t{}\t{}\t{}", dev::show(&d.addr), d.icon(), if f.is_empty() { String::from("new") } else { f.join(",") }, d.rssi.map_or(String::from("-"), |r| format!("{}", r)), d.battery.map_or(String::from("-"), |b| format!("{}", b)), d.alias())
}

impl Bt {
    pub fn serve(&mut self) {
        for (id, l) in self.ctl.lines() {
            // an answer to a question
            if let Some((a, q)) = self.ctl.v.iter_mut().find(|c| c.id == id).and_then(|c| c.asking.take()) {
                match q { Ask::Pin => self.pin(&a, Some(&l)), Ask::Passkey => self.told(&a, q, l.parse().ok()), _ => self.told(&a, q, (l == "yes").then_some(0)) }
                continue;
            }
            let (cmd, x) = l.split_once(' ').unwrap_or((&l, ""));
            // a device by its address or its name
            let a = dev::parse(x).or_else(|| self.devs.iter().find(|d| !x.is_empty() && d.name.eq_ignore_ascii_case(x)).map(|d| d.addr));
            match (cmd, a) {
                ("status", _) => {
                    let t = format!("{}\t{}\t{}\t{}", dev::show(&self.hci.addr), if self.on { "on" } else { "off" }, if self.scanning { "scanning" } else { "-" }, if self.visible { "visible" } else { "-" });
                    self.ctl.say(id, &t);
                    self.ctl.finish(id, Ok(()));
                }
                ("devices", _) => { let v: Vec<String> = self.devs.iter().map(line).collect(); for t in v { self.ctl.say(id, &t); } self.ctl.finish(id, Ok(())); }
                ("scan" | "power" | "visible", _) => {
                    let on = x == "on";
                    match cmd { "scan" if on && !self.on => return self.ctl.finish(id, Err("Bluetooth is off")), "scan" => self.discover(on), "power" => self.power(on), _ => { self.visible = on; self.visible_until = crate::hci::now() + 180_000; self.scan_mode(); self.dirty = true; } }
                    self.ctl.finish(id, Ok(()));
                }
                ("pair" | "connect", Some(a)) => { if let Some(c) = self.ctl.v.iter_mut().find(|c| c.id == id) { c.busy = true; } self.connect(&a, cmd == "pair", Reply::Ctl(id)); }
                ("disconnect", Some(a)) => { match self.dev(&a).and_then(|d| d.conn) { Some(h) => { self.drop_link(h); self.ctl.finish(id, Ok(())) } None => self.ctl.finish(id, Err("not connected")) } }
                ("remove", Some(a)) => if self.dev(&a).is_some() { self.forget(&a); self.ctl.finish(id, Ok(())) } else { self.ctl.finish(id, Err("no such device")) },
                ("pair" | "connect" | "disconnect" | "remove", None) => self.ctl.finish(id, Err("no such device: look for it with 'bluetooth scan'")),
                _ => self.ctl.finish(id, Err("what?")),
            }
        }
    }
}
