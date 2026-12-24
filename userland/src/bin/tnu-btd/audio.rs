//! Music to headphones and speakers: AVDTP, as the source. The sound server
//! (PipeWire) offers its codecs through org.bluez.Media1, compresses the
//! sound itself, and writes the packets to a socket; they go out here.
use crate::dev::{Addr, uuid16};
use crate::l2cap::AVDTP;
use crate::Bt;
use tnu::dbus::{ay, o, s, Msg, Val};
use tnu::prelude::*;
use tnu::sys;

pub struct Endpoint { pub owner: String, pub path: String, pub uuid: String, pub codec: u8, pub caps: Vec<u8> }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Now { Asking, Choosing, Setting, Opening, Ready, Starting, Playing, Stopping }

pub struct Stream {
    pub dev: Addr, pub h: u16, pub now: Now, sig: u16, media: u16, tid: u8,
    /// what the device can take: (its number, codec, capabilities)
    seps: Vec<(u8, u8, Vec<u8>)>, todo: Vec<u8>, asked: u8,
    acp: u8, pub conf: Vec<u8>, pub ep: Option<(String, String)>, pub codec: u8,
    pub path: String, pub sock: Option<i32>, acquire: Option<Msg>, mtu: usize,
    since: u64, choosing: u32, theirs: bool,
}

impl Bt {
    /// The device has AVDTP open: find out what it can play.
    pub fn audio_opened(&mut self, h: u16, cid: u16, out: bool) {
        let Some(addr) = self.dev_of(h).map(|d| d.addr) else { return };
        if let Some(i) = self.streams.iter().position(|x| x.h == h) {
            // the second channel is the one for the sound
            if self.streams[i].media == 0 || self.streams[i].media == cid {
                let mtu = self.conns.iter().find(|c| c.h == h).and_then(|c| c.chans.iter().find(|x| x.cid == cid)).map_or(672, |x| x.mtu);
                let x = &mut self.streams[i];
                (x.media, x.mtu, x.now) = (cid, mtu, Now::Ready);
                self.dirty = true;
                self.connected_ok(h);
            }
            return;
        }
        if self.endpoints.is_empty() { self.l2_close(h, cid); return self.connect_failed(h, "no sound server is running"); }
        self.serial += 1;
        self.streams.push(Stream { dev: addr, h, now: Now::Asking, sig: cid, media: 0, tid: 0, seps: Vec::new(), todo: Vec::new(), asked: 0, acp: 0, conf: Vec::new(), ep: None, codec: 0,
            path: format!("{}/fd{}", crate::bluez::path(&addr), self.serial), sock: None, acquire: None, mtu: 672, since: crate::hci::now(), choosing: 0, theirs: !out });
        // a device that connects by itself may want to begin: it has a second
        if out { self.av(h, 1, &[]); }
    }
    pub fn audio_tick(&mut self) {
        let t = crate::hci::now();
        let late: Vec<u16> = self.streams.iter_mut().filter(|x| x.theirs && x.now == Now::Asking && t > x.since + 1000).map(|x| { x.theirs = false; x.h }).collect();
        for h in late { self.av(h, 1, &[]); }
    }
    /// A command to the device
    fn av(&mut self, h: u16, sig: u8, d: &[u8]) {
        let Some(x) = self.streams.iter_mut().find(|x| x.h == h) else { return };
        x.tid = (x.tid + 1) & 15;
        let mut p = vec![x.tid << 4, sig];
        p.extend_from_slice(d);
        let cid = x.sig;
        self.av_raw(h, cid, &p);
    }
    fn av_raw(&mut self, h: u16, cid: u16, p: &[u8]) {
        if let Some(d) = self.conns.iter().find(|c| c.h == h).and_then(|c| c.chans.iter().find(|x| x.cid == cid)).map(|x| x.dcid) { self.l2_send(h, d, p); }
    }

    pub fn avdtp(&mut self, h: u16, cid: u16, d: &[u8]) {
        let Some(i) = self.streams.iter().position(|x| x.h == h && x.sig == cid) else { return };
        if d.len() < 2 || d[0] & 0x0C != 0 { return; }
        let (tid, kind, sig, b) = (d[0] >> 4, d[0] & 3, d[1] & 0x3F, &d[2..]);
        if kind == 0 { return self.av_asked(h, cid, tid, sig, b); }
        let x = &mut self.streams[i];
        if tid != x.tid { return; }
        if kind != 2 {
            sys::klog(&format!("tnu-btd: the audio device refused step {} ({})", sig, crate::dev::hex(b)));
            if matches!(sig, 7 | 9) { x.now = Now::Ready; if let (Some(m), Some(bus)) = (x.acquire.take(), self.bus.as_mut()) { bus.error(&m, "org.bluez.Error.Failed", "the device refused"); } self.dirty = true; return; }
            if sig == 2 || sig == 0x0C { return self.av_next(h); }
            self.connect_failed(h, "the device refused the audio connection");
            return self.audio_close(h);
        }
        match sig {
            1 => { x.todo = b.chunks_exact(2).filter(|e| e[0] & 2 == 0 && e[1] >> 4 == 0 && e[1] & 8 != 0).map(|e| e[0] >> 2).collect(); x.todo.reverse(); self.av_next(h); }
            2 | 0x0C => { if let Some((codec, caps)) = codec_of(b) { let n = x.asked; x.seps.push((n, codec, caps)); } self.av_next(h); }
            3 => { x.now = Now::Opening; let a = x.acp; self.av(h, 6, &[a << 2]); }
            6 => { self.l2_open(h, AVDTP); }
            7 => self.av_playing(h),
            9 => { x.now = Now::Ready; if let Some(f) = x.sock.take() { sys::close(f); } self.dirty = true; }
            _ => {}
        }
    }
    /// Ask for the next capability, or choose.
    fn av_next(&mut self, h: u16) {
        let Some(x) = self.streams.iter_mut().find(|x| x.h == h) else { return };
        if let Some(n) = x.todo.pop() { x.asked = n; return self.av(h, 2, &[n << 2]); }
        // the sound server's order is its preference
        let Some((e, sep)) = self.endpoints.iter().filter(|e| e.uuid.eq_ignore_ascii_case(&uuid16(0x110A)))
            .find_map(|e| x.seps.iter().find(|p| p.1 == e.codec && (e.codec != 0xFF || p.2.get(..6) == e.caps.get(..6))).map(|p| (e, p.clone()))) else {
            self.connect_failed(h, "no common audio codec");
            return self.audio_close(h);
        };
        (x.now, x.acp, x.codec, x.ep) = (Now::Choosing, sep.0, sep.1, Some((e.owner.clone(), e.path.clone())));
        let (owner, path) = (e.owner.clone(), e.path.clone());
        if let Some(b) = self.bus.as_mut() { x.choosing = b.call(&owner, &path, "org.bluez.MediaEndpoint1", "SelectConfiguration", &[ay(&sep.2)]); }
    }
    /// An answer from the sound server: the configuration it wants.
    pub fn audio_reply(&mut self, m: &Msg) -> bool {
        let Some(x) = self.streams.iter_mut().find(|x| x.choosing == m.reply_to && x.choosing != 0) else { return false };
        x.choosing = 0;
        let h = x.h;
        let conf = m.args().first().and_then(|a| a.bytes()).unwrap_or_default();
        if x.now == Now::Choosing {
            if m.kind != tnu::dbus::RETURN || conf.is_empty() { self.connect_failed(h, "the sound server chose no configuration"); self.audio_close(h); return true; }
            x.conf = conf;
            x.now = Now::Setting;
            let mut p = vec![x.acp << 2, 1 << 2, 1, 0, 7, x.conf.len() as u8 + 2, 0, x.codec];
            p.extend_from_slice(&x.conf);
            self.audio_offer(h);
            self.av(h, 3, &p);
        }
        true
    }
    /// Tell the sound server about the transport.
    fn audio_offer(&mut self, h: u16) {
        let Some(x) = self.streams.iter().find(|x| x.h == h) else { return };
        let (Some((owner, ep)), Some(b)) = (x.ep.clone(), self.bus.as_mut()) else { return };
        let props = self::props(x);
        b.call(&owner, &ep, "org.bluez.MediaEndpoint1", "SetConfiguration", &[o(&x.path), tnu::dbus::asv(props)]);
    }

    /// What the device asks of this side (headphones often begin themselves)
    fn av_asked(&mut self, h: u16, cid: u16, tid: u8, sig: u8, b: &[u8]) {
        let mut ok = vec![tid << 4 | 2, sig];
        let Some(i) = self.streams.iter().position(|x| x.h == h) else { return };
        self.streams[i].theirs = true;
        let own: Vec<(String, String, u8, Vec<u8>)> = self.endpoints.iter().filter(|e| e.uuid.eq_ignore_ascii_case(&uuid16(0x110A))).map(|e| (e.owner.clone(), e.path.clone(), e.codec, e.caps.clone())).collect();
        let n = b.first().map_or(0, |v| v >> 2) as usize;
        let bad = |c: u8| vec![tid << 4 | 3, sig, c];
        match sig {
            1 => for k in 0..own.len().min(20) { ok.extend_from_slice(&[(k as u8 + 1) << 2, 0]); },
            2 | 0x0C => match own.get(n.wrapping_sub(1)) { Some(e) => { ok.extend_from_slice(&[1, 0, 7, e.3.len() as u8 + 2, 0, e.2]); ok.extend_from_slice(&e.3); } None => ok = bad(0x12) },
            3 => match (own.get(n.wrapping_sub(1)), codec_of(b.get(2..).unwrap_or(&[]))) {
                (Some(e), Some((c, conf))) if c == e.2 => {
                    let x = &mut self.streams[i];
                    (x.now, x.acp, x.codec, x.conf, x.ep) = (Now::Opening, b[1] >> 2, c, conf, Some((e.0.clone(), e.1.clone())));
                    self.audio_offer(h);
                }
                _ => { ok = bad(0); ok.push(0x29); }
            },
            6 => {}
            7 => {}
            8 | 0x0A => { self.av_raw(h, cid, &ok); return self.audio_close(h); }
            9 => { let x = &mut self.streams[i]; x.now = Now::Ready; if let Some(f) = x.sock.take() { sys::close(f); } self.dirty = true; }
            0x0D => {}
            _ => ok = bad(0x19),
        }
        self.av_raw(h, cid, &ok);
        if sig == 7 { self.av_playing(h); }
    }

    pub fn audio_acquire(&mut self, m: Msg, wait: bool) {
        let Some(x) = self.streams.iter_mut().find(|x| x.path == m.path) else { return self.dbus_error(&m, "org.bluez.Error.Failed", "no such transport") };
        let h = x.h;
        match x.now {
            Now::Ready if wait => { x.acquire = Some(m); x.now = Now::Starting; let a = x.acp; self.av(h, 7, &[a << 2]); }
            Now::Playing if x.sock.is_none() => { x.acquire = Some(m); self.av_playing(h); }
            Now::Ready => self.dbus_error(&m, "org.bluez.Error.NotAvailable", "not playing"),
            _ => self.dbus_error(&m, "org.bluez.Error.InProgress", "busy"),
        }
    }
    fn av_playing(&mut self, h: u16) {
        let Some(x) = self.streams.iter_mut().find(|x| x.h == h) else { return };
        x.now = Now::Playing;
        self.dirty = true;
        let Some(m) = x.acquire.take() else { return };
        let mut f = [0i32; 2];
        // SOCK_SEQPACKET: one write is one packet
        if unsafe { sys::syscall6(53, 1, 5 | 0o4000 | 0o2000000, 0, f.as_mut_ptr() as u64, 0, 0) } < 0 { return self.dbus_error(&m, "org.bluez.Error.Failed", "no socket"); }
        let mtu = x.mtu.min(1000) as u16;
        x.sock = Some(f[0]);
        if let Some(b) = self.bus.as_mut() { b.reply_fd(&m, &[Val::H(0), Val::Q(mtu), Val::Q(mtu)], Some(f[1])); }
        sys::close(f[1]);
    }
    pub fn audio_release(&mut self, h: u16) {
        let Some(x) = self.streams.iter_mut().find(|x| x.h == h) else { return };
        if let Some(f) = x.sock.take() { sys::close(f); }
        if x.now == Now::Playing { x.now = Now::Stopping; let a = x.acp; self.av(h, 9, &[a << 2]); }
        self.dirty = true;
    }
    /// Packets from the sound server, as many as the air takes.
    pub fn audio_pump(&mut self, h: u16) {
        for _ in 0..8 {
            if self.txq.len() > 6 { return; }
            let Some((f, media)) = self.streams.iter().find(|x| x.h == h).and_then(|x| Some((x.sock?, x.media))) else { return };
            let mut b = [0u8; 1024];
            let n = sys::read(f, &mut b);
            if n == -11 || n == -4 { return; }
            if n <= 0 { return self.audio_release(h); }
            self.av_raw(h, media, &b[..n as usize]);
        }
    }
    pub fn audio_close(&mut self, h: u16) {
        let Some(i) = self.streams.iter().position(|x| x.h == h) else { return };
        let x = self.streams.remove(i);
        if let Some(f) = x.sock { sys::close(f); }
        if let (Some((owner, ep)), Some(b)) = (&x.ep, self.bus.as_mut()) { if x.now as u8 >= Now::Setting as u8 { b.call(owner, ep, "org.bluez.MediaEndpoint1", "ClearConfiguration", &[o(&x.path)]); } }
        if let (Some(m), Some(b)) = (&x.acquire, self.bus.as_mut()) { b.error(m, "org.bluez.Error.Failed", "the device is gone"); }
        for c in [x.media, x.sig] { if c != 0 { self.l2_close(h, c); } }
        self.dirty = true;
    }
}

/// The media codec among a list of capabilities: (codec, what it says of it)
fn codec_of(mut b: &[u8]) -> Option<(u8, Vec<u8>)> {
    while b.len() >= 2 && b.len() >= 2 + b[1] as usize {
        let v = &b[2..2 + b[1] as usize];
        if b[0] == 7 && v.len() >= 2 && v[0] >> 4 == 0 { return Some((v[1], v[2..].to_vec())); }
        b = &b[2 + v.len()..];
    }
    None
}

pub fn props(x: &Stream) -> Vec<(&'static str, Val)> {
    let mut v = vec![("Device", o(&crate::bluez::path(&x.dev))), ("UUID", s(&uuid16(0x110A))), ("Codec", Val::Y(x.codec)), ("Configuration", ay(&x.conf)), ("Delay", Val::Q(0)),
        ("State", s(match x.now { Now::Playing if x.sock.is_some() => "active", Now::Playing => "pending", _ => "idle" }))];
    if let Some(e) = &x.ep { v.push(("Endpoint", o(&e.1))); }
    v
}
