//! tnu-btd: Bluetooth.
//!
//! Drives the USB controller through usbfs (usb.rs, hci.rs; intel.rs loads
//! Intel's firmware) and speaks the protocols above it: L2CAP and service
//! discovery (l2cap.rs), Low Energy pairing and attributes (le.rs), audio
//! (audio.rs) and the buttons of headphones (avrcp.rs), headsets with a microphone (hfp.rs), serial lines (rfcomm.rs)
//! and the services programs build on them (profile.rs). Keyboards and mice become input devices through /dev/uhid.
//!
//! Two ways in: the D-Bus interface of BlueZ, org.bluez, which desktops use
//! (bluez.rs), and a socket for the command `bluetooth` (ctl.rs), which works
//! without D-Bus. Devices and their keys: /var/lib/tnu-btd/devices.
#![no_std]
#![no_main]
extern crate alloc;
mod audio;
mod avrcp;
mod bluez;
mod broadcom;
mod crypto;
mod ctl;
mod dev;
mod hci;
mod hfp;
mod intel;
mod realtek;
mod l2cap;
mod le;
mod mediatek;
mod profile;
mod qualcomm;
mod rfcomm;
mod usb;

use alloc::collections::VecDeque;
use dev::{Addr, Dev, CLASSIC};
use hci::{now, Hci};
use tnu::dbus::{Bus, Msg};
use tnu::prelude::*;
use tnu::{fs, sys};
use usb::Pkt;

tnu::entry!(main);

/// Who asked for something, and gets the answer when it is there
pub enum Reply { Bus(Msg), Ctl(u32), Nobody }
/// A question to the user, or something to show
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Ask { Confirm(u32), Allow, Show(u32), Passkey, Pin, ShowPin(u32) }

pub struct Conn {
    pub h: u16, pub le: bool, pub out: bool, pub enc: bool, pub peer: (Addr, u8),
    rx: Vec<u8>, pub sent: usize,
    pub chans: Vec<l2cap::Chan>, pub next: u16, pub sig: u8, pub held: Vec<(u8, u16, u16)>,
    pub sdp: Option<Vec<u8>>, pub smp: Option<le::Smp>, pub att: le::Att,
    pub since: u64, pub hf_tried: bool,
    /// made because a program wanted a line; when it was last in use
    pub for_prog: bool, pub quiet: u64,
}

pub struct Bt {
    pub hci: Hci, pub bus: Option<Bus>, pub on: bool, pub name: String,
    pub conns: Vec<Conn>, pub devs: Vec<Dev>, pub txq: VecDeque<(u16, Vec<u8>)>,
    pub streams: Vec<audio::Stream>, pub endpoints: Vec<audio::Endpoint>, pub serial: u32,
    /// headsets; the sound server that takes their voice
    pub hfs: Vec<hfp::Hf>, pub hf_agent: Option<hfp::Agent>,
    /// the buttons of headphones
    pub remotes: Vec<avrcp::Remote>,
    /// serial lines; services of programs, their connections, what they want to connect to
    pub muxes: Vec<rfcomm::Mux>, pub profiles: Vec<profile::Profile>, pub progs: Vec<profile::Prog>, pub wants: Vec<profile::Want>,
    pub dirty: bool, save: bool,
    /// discovery: wanted; what the radio does now (inquiry, LE scan) and until when
    pub scanning: bool, inquiry: bool, le_scan: u8, phase: u64, pub scan_owners: Vec<String>,
    pub visible: bool, pub visible_until: u64, le_busy: Option<(Addr, u64)>,
    pub agent: Option<(String, String)>, pub agents: Vec<(String, String)>, pub pair_by: Option<(Addr, String)>, pub asked: Vec<(u32, Addr, Ask)>,
    pub ctl: ctl::Ctl,
    pub cache: bluez::Objects, pub apps: Vec<(u32, Msg)>, pub bus_try: u64,
    /// /dev/rfkill and our index in it; whether the radio was on before it was blocked
    switch: (i32, u32), was_on: bool, pub scan_bus: bool,
}

impl Bt {
    pub fn conn(&mut self, h: u16) -> Option<&mut Conn> { self.conns.iter_mut().find(|c| c.h == h) }
    pub fn dev_of(&mut self, h: u16) -> Option<&mut Dev> { self.devs.iter_mut().find(|d| d.conn == Some(h)) }
    pub fn dev(&mut self, a: &Addr) -> Option<&mut Dev> { self.devs.iter_mut().find(|d| d.addr == *a) }
    /// The device behind an address on the air, new if it is unknown
    fn meet(&mut self, a: &Addr, kind: u8) -> &mut Dev {
        self.dirty = true;
        let i = match self.devs.iter().position(|d| d.is(a, kind)) { Some(i) => i, None => { self.devs.push(Dev::new(*a, kind)); self.devs.len() - 1 } };
        let d = &mut self.devs[i];
        if d.le() && d.addr != *a { d.now = Some(*a); }
        d.seen = now();
        d
    }
    pub fn changed(&mut self) { (self.dirty, self.save) = (true, true); }
    /// A channel for this service is there, or on its way.
    fn opening(&self, h: u16, psm: u16) -> bool { self.conns.iter().any(|c| c.h == h && c.chans.iter().any(|x| x.psm == psm)) }
    pub fn answer(&mut self, r: Reply, res: Result<(), (&str, &str)>) {
        match r {
            Reply::Bus(m) => match res { Ok(()) => if let Some(b) = self.bus.as_mut() { b.reply(&m, &[]) }, Err((n, t)) => self.dbus_error(&m, &format!("org.bluez.Error.{}", n), t) },
            Reply::Ctl(id) => self.ctl.finish(id, res.map_err(|e| e.1)),
            Reply::Nobody => {}
        }
    }

    // -------------------------------------------------------------- data out

    pub fn pump(&mut self) {
        while let Some((h, _)) = self.txq.front() {
            let h = *h;
            let Some(c) = self.conns.iter_mut().find(|c| c.h == h) else { self.txq.pop_front(); continue };
            let room = match (c.le, self.hci.lepool.as_mut()) { (true, Some(p)) => &mut p.0, _ => &mut self.hci.acl.0 };
            if *room == 0 { return; }
            *room -= 1;
            c.sent += 1;
            let (_, p) = self.txq.pop_front().unwrap();
            if self.hci.usb.acl(p).is_err() { return; }
        }
    }

    // -------------------------------------------------------------- connections

    /// Connect to a device, or get further with one that is connected.
    pub fn connect(&mut self, a: &Addr, pair: bool, r: Reply) {
        let on = self.on;
        let Some(d) = self.dev(a) else { return self.answer(r, Err(("DoesNotExist", "no such device"))) };
        if !on { return self.answer(r, Err(("NotReady", "Bluetooth is off"))); }
        if d.pairing.is_some() || d.connecting.is_some() { return self.answer(r, Err(("InProgress", "already under way"))); }
        if pair && d.bonded { return self.answer(r, Err(("AlreadyExists", "already paired"))); }
        if pair { d.pairing = Some(r) } else { d.connecting = Some(r) }
        d.deadline = now() + if pair { 60_000 } else { 30_000 };
        let (h, le, at, kind) = (d.conn, d.le(), d.now.unwrap_or(d.addr), d.kind);
        self.dirty = true;
        match h {
            Some(h) => if self.conns.iter().any(|c| c.h == h && c.enc) { self.profiles(h) } else { self.secure(h) },
            None if le => {
                self.stop_radio();
                self.le_busy = Some((*a, now() + 20_000));
                let kind = if at == *a { kind } else { dev::RANDOM };
                let mut p = vec![0x60, 0, 0x30, 0, 0, kind];
                p.extend_from_slice(&at);
                for v in [0u16, 0x18, 0x28, 0, 0x1F4, 0, 0] { p.extend_from_slice(&v.to_le_bytes()); }
                p.remove(12); // (own address: public; one byte, not two)
                self.hci.cmd(0x200D, &p);
            }
            None => {
                self.stop_radio();
                let mut p = at.to_vec();
                p.extend_from_slice(&[0x18, 0xCC, 1, 0, 0, 0, 1]);
                self.hci.cmd(0x0405, &p);
            }
        }
    }
    /// Pair, or prove that both still have the key; then encrypt.
    fn secure(&mut self, h: u16) {
        let Some(le) = self.conn(h).map(|c| c.le) else { return };
        if !le { return self.hci.cmd(0x0411, &h.to_le_bytes()); }
        if self.dev_of(h).is_some_and(|d| d.ltk.is_some()) { self.le_encrypt(h) } else { self.smp_begin(h) }
    }
    /// The link is encrypted: a new device is paired, an old one is itself.
    pub fn secured(&mut self, h: u16) {
        let Some(c) = self.conn(h) else { return };
        c.enc = true;
        let held = core::mem::take(&mut c.held);
        let Some(d) = self.dev_of(h) else { return };
        let mut done = None;
        if !d.bonded {
            d.bonded = true;
            d.trusted = true;
            sys::klog(&format!("tnu-btd: paired with {}", d.alias()));
        }
        if d.pairing.is_some() { done = d.pairing.take(); }
        self.save = true;
        self.dirty = true;
        for (id, psm, scid) in held { self.l2_accept(h, id, psm, scid); }
        if let Some(r) = done { self.answer(r, Ok(())); }
        self.profiles(h);
    }
    /// What the device offers is found out once; then its services are used.
    fn profiles(&mut self, h: u16) {
        let Some(d) = self.dev_of(h) else { return };
        if d.le() { return self.gatt_begin(h); }
        if d.uuids.is_empty() || (d.has(0x1124) && d.desc.is_empty()) || (d.has(0x111E) && d.hfp == 0) || !d.resolved && !d.bonded { self.sdp_start(h) } else { self.services_known(h) }
    }
    pub fn services_known(&mut self, h: u16) {
        self.save = true;
        self.dirty = true;
        let out = self.conn(h).is_some_and(|c| c.out);
        let Some(d) = self.dev_of(h) else { return };
        d.resolved = true;
        let (want, hid, audio, le, hf, files) = (d.connecting.is_some(), d.has(0x1124), d.has(0x110B), d.le(), d.hfp != 0, d.has(0x1105));
        if le {
            if d.has(0x1812) && !d.desc.is_empty() { self.hid_attach(h); }
            return self.connected_ok(h);
        }
        // a device that has come by itself opens its channels itself
        if !want && !out { return; }
        if hid && !self.opening(h, l2cap::HID_CTRL) { self.l2_open(h, l2cap::HID_CTRL); }
        else if audio && !self.opening(h, l2cap::AVDTP) { self.l2_open(h, l2cap::AVDTP); }
        else if !hid && !audio && hf { // a headset for calls only
            if !self.hf_wanted() { self.connect_failed(h, if self.hci.usb.voice() { "no sound server is running" } else { "this controller carries no voice" }); }
            else if self.hfs.iter().any(|x| x.h == h && x.ready) { self.connected_ok(h); }
            else if !self.rf_has(h, rfcomm::What::Hands) { self.hf_connect(h); }
        }
        // (a phone: files go there, and come from there)
        else if !hid && !audio && want && files { self.connected_ok(h); }
        else if !hid && !audio && want { self.connect_failed(h, "nothing on this device can be used: only keyboards, mice, audio and files can"); }
        else if hid && self.chan(h, l2cap::HID_INTR).is_some() || self.streams.iter().any(|s| s.h == h && s.now as u8 >= audio::Now::Ready as u8) { self.connected_ok(h); }
    }
    pub fn connected_ok(&mut self, h: u16) { self.dirty = true; if let Some(r) = self.dev_of(h).and_then(|d| d.connecting.take()) { self.answer(r, Ok(())); } }
    pub fn connect_failed(&mut self, h: u16, why: &str) { self.dirty = true; if let Some(r) = self.dev_of(h).and_then(|d| d.connecting.take()) { self.answer(r, Err(("Failed", why))); } }
    pub fn pair_failed(&mut self, h: u16, why: &str) {
        let Some(d) = self.dev_of(h) else { return };
        let (p, c, a) = (d.pairing.take(), d.connecting.take(), d.addr);
        self.withdraw(&a);
        for r in [p, c].into_iter().flatten() { self.answer(r, Err(("AuthenticationFailed", why))); }
        self.drop_link(h);
    }
    pub fn drop_link(&mut self, h: u16) { self.hci.cmd(0x0406, &[h as u8, (h >> 8) as u8, 0x13]); }

    /// A channel is open, or is gone.
    pub fn opened(&mut self, h: u16, x: l2cap::Chan) {
        match x.psm {
            l2cap::SDP if x.out => self.sdp_ask(h, &[]),
            l2cap::HID_CTRL if x.out => { self.l2_open(h, l2cap::HID_INTR); }
            l2cap::HID_INTR => { if self.dev_of(h).is_some_and(|d| d.desc.is_empty()) { self.sdp_start(h); } else { self.hid_attach(h); } self.connected_ok(h); }
            l2cap::AVDTP => self.audio_opened(h, x.cid, x.out),
            l2cap::RFCOMM => self.rf_channel(h, x.cid, x.out),
            l2cap::AVCTP => self.remote_opened(h),
            _ => {}
        }
    }
    pub fn closed(&mut self, h: u16, x: l2cap::Chan) {
        match x.psm {
            l2cap::SDP if x.out => { if let Some(c) = self.conn(h) { c.sdp = None; } self.connect_failed(h, "the device does not tell its services"); }
            l2cap::HID_CTRL | l2cap::HID_INTR => { self.hid_detach(h); self.connect_failed(h, "the device refused the connection"); if x.psm == l2cap::HID_INTR { self.drop_link(h); } }
            l2cap::AVDTP => { self.connect_failed(h, "the device refused the audio connection"); self.audio_close(h); }
            l2cap::AVCTP => self.remote_closed(h),
            l2cap::RFCOMM => if self.muxes.iter().any(|m| m.h == h && (m.cid == x.cid || m.cid == 0)) { self.rf_gone(h) },
            _ => {}
        }
    }

    // -------------------------------------------------------------- input devices

    fn hid_attach(&mut self, h: u16) {
        let Some((name, addr, ids, desc)) = self.dev_of(h).filter(|d| d.uhid.is_none() && !d.desc.is_empty()).map(|d| (d.alias(), d.addr, d.ids, d.desc.clone())) else { return };
        let Some(f) = self.uhid(&name, &addr, ids, &desc) else { return };
        if let Some(d) = self.dev_of(h) { d.uhid = Some(f); }
        sys::klog(&format!("tnu-btd: {} is an input device now", name));
    }
    /// A new input device
    fn uhid(&self, name: &str, addr: &dev::Addr, ids: (u16, u16, u16), desc: &[u8]) -> Option<i32> {
        let f = sys::open("/dev/uhid", sys::O_RDWR | 0o2000000 | 0o4000, 0) as i32;
        if f < 0 { eprintln!("tnu-btd: /dev/uhid: {}", sys::strerror(f as i64)); return None; }
        let mut e = vec![0u8; 280];
        e[0] = 11; // UHID_CREATE2
        let mut text = |at: usize, max: usize, t: &str| { let n = t.len().min(max - 1); e[at..at + n].copy_from_slice(&t.as_bytes()[..n]); };
        text(4, 128, name); text(132, 64, &dev::show(&self.hci.addr)); text(196, 64, &dev::show(addr));
        e[260..262].copy_from_slice(&(desc.len() as u16).to_le_bytes());
        e[262] = 5; // BUS_BLUETOOTH
        for (i, v) in [ids.0, ids.1, ids.2].iter().enumerate() { e[264 + i * 4..266 + i * 4].copy_from_slice(&v.to_le_bytes()); }
        e.extend_from_slice(desc);
        if sys::write(f, &e) < 0 { sys::close(f); return None; }
        Some(f)
    }
    fn hid_detach(&mut self, h: u16) { if let Some(f) = self.dev_of(h).and_then(|d| d.uhid.take()) { sys::close(f); } }
    pub fn hid_input(&mut self, h: u16, r: &[u8]) {
        if let Some(f) = self.dev_of(h).and_then(|d| d.uhid) { uhid_input(f, r); }
    }

    /// Its real address is known: the one it uses now is only for today.
    pub fn dev_renamed(&mut self, h: u16, a: Addr, t: u8) {
        self.devs.retain(|d| d.addr != a || d.conn == Some(h));
        if let Some(d) = self.dev_of(h) { if d.addr != a { d.now = Some(d.addr); (d.addr, d.kind) = (a, t & 1); } }
    }

    // -------------------------------------------------------------- questions

    pub fn agent_there(&self) -> bool { self.agent.is_some() || self.ctl.somebody() }
    pub fn ask(&mut self, h: u16, q: Ask) {
        let Some(d) = self.dev_of(h) else { return };
        let (a, ours) = (d.addr, d.pairing.is_some() || d.connecting.is_some());
        let by = match &d.pairing { Some(Reply::Ctl(id)) => Some(*id), _ => None };
        if let Some(id) = by { if self.ctl.ask(id, &a, q) { return; } }
        if self.dbus_ask(&a, q) { return; }
        // nobody to ask: only what this side began itself goes on
        match q { Ask::Confirm(_) | Ask::Allow => self.told(&a, q, if ours { Some(0) } else { None }), Ask::Passkey | Ask::Pin => self.told(&a, q, None), _ => {} }
    }
    /// The user's answer: a number (0: yes), or no.
    pub fn told(&mut self, a: &Addr, q: Ask, v: Option<u32>) {
        let Some(d) = self.dev(a) else { return };
        let Some(h) = d.conn else { return };
        let le = d.le();
        if le { return match q { Ask::Confirm(_) => self.smp_compared(h, v.is_some()), Ask::Passkey => self.smp_code(h, v), _ => {} }; }
        let mut p = a.to_vec();
        match (q, v) {
            (Ask::Confirm(_) | Ask::Allow, Some(_)) => self.hci.cmd(0x042C, &p),
            (Ask::Confirm(_) | Ask::Allow, None) => self.hci.cmd(0x042D, &p),
            (Ask::Passkey, Some(n)) => { p.extend_from_slice(&n.to_le_bytes()); self.hci.cmd(0x042E, &p) }
            (Ask::Passkey, None) => self.hci.cmd(0x042F, &p),
            _ => {}
        }
    }
    pub fn pin(&mut self, a: &Addr, pin: Option<&str>) {
        let mut p = a.to_vec();
        match pin.filter(|t| !t.is_empty() && t.len() <= 16) {
            Some(t) => { p.push(t.len() as u8); p.extend_from_slice(t.as_bytes()); p.resize(23, 0); self.hci.cmd(0x040D, &p) }
            None => self.hci.cmd(0x040E, &p),
        }
    }

    // -------------------------------------------------------------- the radio

    pub fn scan_mode(&mut self) { let m = if !self.on { 0 } else if self.visible { 3 } else { 2 }; self.hci.cmd(0x0C1A, &[m]); }
    fn stop_radio(&mut self) {
        if self.inquiry { self.hci.cmd(0x0402, &[]); self.inquiry = false; }
        if self.le_scan != 0 { self.hci.cmd(0x200C, &[0, 0]); self.le_scan = 0; }
        self.phase = now() + 3000;
    }
    fn le_listen(&mut self, active: bool) {
        if self.le_scan == 1 + active as u8 { return; }
        if self.le_scan != 0 { self.hci.cmd(0x200C, &[0, 0]); }
        self.hci.cmd(0x200B, &[active as u8, 0x60, 0, if active { 0x50 } else { 0x20 }, 0, 0, 0]);
        self.hci.cmd(0x200C, &[1, 0]);
        self.le_scan = 1 + active as u8;
    }
    /// Discovery takes turns: old Bluetooth, then Low Energy. Otherwise the
    /// radio listens now and then for LE devices that are known.
    fn radio(&mut self) {
        let t = now();
        if t < self.phase || !self.on || self.le_busy.is_some() || self.devs.iter().any(|d| d.conn.is_none() && d.connecting.is_some()) { return; }
        if self.scanning {
            if self.le_scan == 2 || !self.hci.le { self.stop_radio(); self.hci.cmd(0x0401, &[0x33, 0x8B, 0x9E, 4, 0]); self.inquiry = true; self.phase = t + 6000; }
            else { if self.inquiry { self.stop_radio(); } self.le_listen(true); self.phase = t + 5000; }
            return;
        }
        let known = self.hci.le && self.devs.iter().any(|d| d.bonded && d.le() && d.conn.is_none() && !d.blocked && d.input());
        if known { self.le_listen(false); } else if self.le_scan != 0 || self.inquiry { self.stop_radio(); }
        self.phase = t + 1000;
    }
    pub fn discover(&mut self, on: bool) { if self.scanning != on { self.scanning = on; self.stop_radio(); self.phase = 0; self.dirty = true; self.radio(); } }

    pub fn power(&mut self, on: bool) {
        if self.on == on { return; }
        if !on { self.discover(false); self.stop_radio(); let v: Vec<u16> = self.conns.iter().map(|c| c.h).collect(); for h in v { self.drop_link(h); } }
        self.on = on;
        self.scan_mode();
        (self.dirty, self.save) = (true, true);
    }
    pub fn forget(&mut self, a: &Addr) {
        if let Some(h) = self.dev(a).and_then(|d| d.conn) { self.drop_link(h); }
        if let Some(d) = self.dev(a) { (d.bonded, d.trusted, d.link_key, d.ltk, d.irk, d.hog, d.resolved, d.seen, d.hfp) = (false, false, None, None, None, None, false, 0, 0); d.desc.clear(); d.uuids.clear(); }
        self.devs.retain(|d| d.addr != *a || d.conn.is_some());
        (self.dirty, self.save) = (true, true);
    }

    // -------------------------------------------------------------- events

    fn acl(&mut self, p: &[u8]) {
        let hf = u16::from_le_bytes([p[0], p[1]]);
        let (h, first, d) = (hf & 0xFFF, hf >> 12 & 3 != 1, &p[4..]);
        let Some(c) = self.conn(h) else { return };
        if first { c.rx.clear(); }
        c.rx.extend_from_slice(d);
        if c.rx.len() < 4 { return; }
        let n = 4 + u16::from_le_bytes([c.rx[0], c.rx[1]]) as usize;
        if c.rx.len() < n { return; }
        let f = core::mem::take(&mut c.rx);
        self.l2_frame(h, u16::from_le_bytes([f[2], f[3]]), &f[4..n]);
    }

    fn linked(&mut self, h: u16, a: Addr, kind: u8, out: bool) {
        let d = self.meet(&a, kind);
        if d.blocked || (!d.bonded && !out && kind != CLASSIC) { return self.drop_link(h); }
        d.conn = Some(h);
        let (known, asked) = (d.bonded, d.pairing.is_some() || d.connecting.is_some());
        let nameless = d.name.is_empty();
        self.conns.push(Conn { h, le: kind != CLASSIC, out, enc: false, peer: (a, kind & 1), rx: Vec::new(), sent: 0, chans: Vec::new(), next: 0x3F, sig: 0, held: Vec::new(), sdp: None, smp: None, att: Default::default(), since: now(), hf_tried: false, for_prog: false, quiet: now() });
        self.phase = now() + 2000;
        if nameless && kind == CLASSIC { self.ask_name(&a); }
        if known || asked { self.secure(h); }
    }
    fn unlinked(&mut self, h: u16) {
        if self.hf_unlinked(h) { return; }
        self.audio_close(h);
        self.remote_gone(h);
        self.rf_gone(h);
        self.hid_detach(h);
        if let Some(c) = self.conns.iter().find(|c| c.h == h) { let n = c.sent; match (c.le, self.hci.lepool.as_mut()) { (true, Some(p)) => p.0 += n, _ => self.hci.acl.0 += n } }
        self.txq.retain(|q| q.0 != h);
        self.conns.retain(|c| c.h != h);
        let Some(d) = self.dev_of(h) else { return };
        (d.conn, d.resolved) = (None, d.resolved && d.le());
        let (p, c, a) = (d.pairing.take(), d.connecting.take(), d.addr);
        self.withdraw(&a);
        for r in [p, c].into_iter().flatten() { self.answer(r, Err(("Failed", "the device hung up"))); }
        self.dirty = true;
        self.pump();
    }
    fn ask_name(&mut self, a: &Addr) { if let Some(d) = self.dev(a) { if d.asked { return; } d.asked = true; } let mut p = a.to_vec(); p.extend_from_slice(&[1, 0, 0, 0]); self.hci.cmd(0x0419, &p); }
    fn no_link(&mut self, a: &Addr, kind: u8, why: u8) {
        let i = self.devs.iter().position(|d| d.is(a, kind));
        let Some(d) = i.map(|i| &mut self.devs[i]) else { return };
        let (p, c) = (d.pairing.take(), d.connecting.take());
        let t = match why { 4 | 8 | 0x3E | 2 => "the device does not answer: is it on, and near?", 5 | 6 => "the device has forgotten this computer: remove it and pair again", 0x0D..=0x0F => "the device refused", _ => "no connection" };
        for r in [p, c].into_iter().flatten() { self.answer(r, Err(("Failed", t))); }
        self.dirty = true;
    }

    fn event(&mut self, e: &[u8]) {
        let (code, p) = (e[0], &e[2..]);
        let need = match code { 3 => 11, 4 => 10, 5 => 4, 6 | 8 => 3, 0x0E => 3, 0x0F => 4, 0x16 | 0x17 | 0x31 => 6, 0x18 => 23, 0x32 => 9, 0x33 | 0x3B => 10, 0x34 => 6, 0x36 => 7, 0x3E => 2, 0x2C => 17, 0x2F => 255, 0x22 => 1, 2 => 1, 7 => 7, _ => 0 };
        if p.len() < need { return; }
        let a6 = |o: usize| -> Addr { p[o..o + 6].try_into().unwrap() };
        let h = |o: usize| u16::from_le_bytes([p[o], p[o + 1]]) & 0xFFF;
        match code {
            0x0E => { let op = u16::from_le_bytes([p[1], p[2]]); self.hci.answered(op); }
            0x0F => {
                let op = u16::from_le_bytes([p[2], p[3]]);
                self.hci.answered(op);
                if p[0] != 0 { match op {
                    0x200D => { if let Some((a, _)) = self.le_busy.take() { let k = self.dev(&a).map_or(0, |d| d.kind); self.no_link(&a, k, p[0]); } }
                    0x0405 => { let v: Vec<Addr> = self.devs.iter().filter(|d| !d.le() && d.conn.is_none() && (d.pairing.is_some() || d.connecting.is_some())).map(|d| d.addr).collect(); for a in v { self.no_link(&a, CLASSIC, p[0]); } }
                    0x0428 => { let v: Vec<Addr> = self.hfs.iter().filter(|x| x.voice == hfp::Voice::Linking).map(|x| x.dev).collect(); for a in v { self.hf_linked(&a, Err(p[0])); } }
                    0x2025 => self.smp_own_key(false, &[]), 0x2026 => self.smp_dhkey(false, &[]),
                    _ => {}
                } }
            }
            0x13 if !p.is_empty() => for x in p[1..].chunks_exact(4).take(p[0] as usize) {
                let (h, n) = (u16::from_le_bytes([x[0], x[1]]) & 0xFFF, u16::from_le_bytes([x[2], x[3]]) as usize);
                let Some(c) = self.conns.iter_mut().find(|c| c.h == h) else { continue };
                let n = n.min(c.sent);
                c.sent -= n;
                match (c.le, self.hci.lepool.as_mut()) { (true, Some(q)) => q.0 += n, _ => self.hci.acl.0 += n }
                self.pump();
            },
            // discovery
            1 => { self.inquiry = false; if self.scanning {
                self.phase = 0;
                let v: Vec<Addr> = self.devs.iter().filter(|d| !d.le() && d.name.is_empty() && !d.asked).map(|d| d.addr).take(4).collect();
                if !v.is_empty() { self.phase = now() + 2000; }
                for a in v { self.ask_name(&a); }
            } }
            2 | 0x22 => { let n = p[0] as usize; for i in 0..n { let o = 1 + i * 14; if p.len() < o + 14 { break; }
                let (a, c, r) = if code == 2 { (a6(o), &p[o + 9..o + 12], None) } else { (a6(o), &p[o + 8..o + 11], Some(p[o + 13] as i8 as i16)) };
                let c = c[0] as u32 | (c[1] as u32) << 8 | (c[2] as u32) << 16;
                let d = self.meet(&a, CLASSIC); d.class = c; d.rssi = r; } }
            0x2F => { let c = p[9] as u32 | (p[10] as u32) << 8 | (p[11] as u32) << 16; let d = self.meet(&a6(1), CLASSIC); d.class = c; d.rssi = Some(p[14] as i8 as i16); dev::eir(d, &p[15..]); }
            7 => if p[0] == 0 { let a = a6(1); let n = &p[7..]; let n = &n[..n.iter().position(|c| *c == 0).unwrap_or(n.len())]; let t = String::from_utf8_lossy(n).into_owned(); let d = self.meet(&a, CLASSIC); d.name = t; if d.bonded { self.save = true; } },
            // connections
            // a headset wants to talk: nothing here listens unless a program asks for it
            4 if p[9] != 1 => { let mut q = a6(0).to_vec(); q.push(0x0D); self.hci.cmd(0x042A, &q); }
            0x2C => { let a = a6(3); self.hf_linked(&a, if p[0] == 0 { Ok(h(1)) } else { Err(p[0]) }) }
            4 => { // a device calls
                let a = a6(0);
                let class = p[6] as u32 | (p[7] as u32) << 8 | (p[8] as u32) << 16;
                let known = self.devs.iter().any(|d| d.is(&a, CLASSIC) && d.bonded && !d.blocked);
                let mut q = a.to_vec();
                if self.on && (known || self.visible) { let d = self.meet(&a, CLASSIC); if class != 0 { d.class = class; } q.push(1); self.hci.cmd(0x0409, &q) } else { q.push(0x0F); self.hci.cmd(0x040A, &q) }
            }
            3 if p[9] == 1 => { let a = a6(3); if p[0] == 0 { let out = self.devs.iter().any(|d| d.is(&a, CLASSIC) && (d.pairing.is_some() || d.connecting.is_some())); self.linked(h(1), a, CLASSIC, out) } else { self.no_link(&a, CLASSIC, p[0]) } }
            5 if p[0] == 0 => self.unlinked(h(1)),
            6 => { let x = h(1); if p[0] == 0 { self.hci.cmd(0x0413, &[p[1], p[2], 1]); } else {
                if p[0] == 6 { if let Some(d) = self.dev_of(x) { d.link_key = None; } }
                self.pair_failed(x, match p[0] { 5 => "the code is wrong, or was not given", 6 => "the device has forgotten this computer: remove it and pair again", 0x18 => "the device does not pair now", _ => "authentication failed" });
            } }
            8 | 0x30 if p.len() >= 3 => { let x = h(1); let on = code == 0x30 || p.get(3).is_some_and(|v| *v != 0);
                if p[0] == 0 && on { if self.conns.iter().any(|c| c.h == x && c.le) { if let Some(c) = self.conn(x) { c.enc = true; } self.smp_encrypted(x) } else if self.conns.iter().any(|c| c.h == x && !c.enc) { self.secured(x) } }
                else if p[0] != 0 { self.pair_failed(x, if p[0] == 6 { "the device has forgotten this computer: remove it and pair again" } else { "encryption failed" }); } }
            // pairing of old Bluetooth: the controller does the work and asks
            0x17 => { let a = a6(0); let k = self.devs.iter().find(|d| d.is(&a, CLASSIC) && d.pairing.is_none()).and_then(|d| d.link_key); let mut q = a.to_vec(); match k { Some((k, _)) => { q.extend_from_slice(&k); self.hci.cmd(0x040B, &q) } None => self.hci.cmd(0x040C, &q) } }
            0x18 => { let a = a6(0); let mut k = [0u8; 16]; k.copy_from_slice(&p[6..22]); let t = p[22]; let d = self.meet(&a, CLASSIC); d.link_key = Some((k, t)); if d.bonded { self.save = true; } }
            0x16 => { // an old device: a code, typed on both
                let a = a6(0);
                let c = self.dev(&a).map_or(0, |d| d.class);
                match c >> 8 & 0x1F { 4 => self.pin(&a, Some("0000")), 5 if c & 0x40 != 0 => { let r = le::random(); let n = u32::from_le_bytes([r[0], r[1], r[2], r[3]]) % 1_000_000; self.pin(&a, Some(&format!("{:06}", n))); if let Some(h) = self.dev(&a).and_then(|d| d.conn) { self.ask(h, Ask::ShowPin(n)); } } _ => match self.dev(&a).and_then(|d| d.conn) { Some(h) => self.ask(h, Ask::Pin), None => self.pin(&a, None) } }
            }
            0x31 => { let a = a6(0); let ours = self.dev(&a).is_some_and(|d| d.pairing.is_some() || d.connecting.is_some()); let mut q = a.to_vec();
                if ours || self.visible { q.extend_from_slice(&[if self.agent_there() { 1 } else { 3 }, 0, if self.agent_there() { 5 } else { 4 }]); self.hci.cmd(0x042B, &q) } else { q.push(0x18); self.hci.cmd(0x0434, &q) } }
            0x32 => { let (a, io) = (a6(0), p[6]); if let Some(d) = self.dev(&a) { d.io = io; } }
            0x33 => { let a = a6(0); let n = u32::from_le_bytes([p[6], p[7], p[8], p[9]]); let there = self.agent_there();
                let Some(d) = self.dev(&a) else { return }; let (io, ours, h) = (d.io, d.pairing.is_some() || d.connecting.is_some(), d.conn);
                let plain = io == 3 || !there; // the number means something only if both can show it
                match h { Some(h) if !(plain && ours) => self.ask(h, if plain { Ask::Allow } else { Ask::Confirm(n) }), _ => self.told(&a, Ask::Confirm(n), ours.then_some(0)) } }
            0x34 => { let a = a6(0); match self.dev(&a).and_then(|d| d.conn) { Some(h) => self.ask(h, Ask::Passkey), None => self.told(&a, Ask::Passkey, None) } }
            0x3B => { let a = a6(0); let n = u32::from_le_bytes([p[6], p[7], p[8], p[9]]); if let Some(h) = self.dev(&a).and_then(|d| d.conn) { self.ask(h, Ask::Show(n)); } }
            0x3E => self.le_event(p[0], &p[1..]),
            0x10 => { eprintln!("tnu-btd: the controller reports a hardware error"); self.hci.usb.gone = true; }
            _ => {}
        }
    }
    fn le_event(&mut self, sub: u8, p: &[u8]) {
        match sub {
            1 | 0x0A if p.len() >= 11 => {
                let (h, kind, a) = (u16::from_le_bytes([p[1], p[2]]) & 0xFFF, p[4] & 1, <Addr>::try_from(&p[5..11]).unwrap());
                let busy = self.le_busy.take();
                if p[0] == 0 { return self.linked(h, a, kind, true); }
                if let Some((a, _)) = busy { let k = self.dev(&a).map_or(0, |d| d.kind); self.no_link(&a, k, p[0]); }
            }
            2 => { // advertising
                let mut b = &p[1.min(p.len())..];
                while b.len() >= 10 && b.len() >= 10 + b[8] as usize {
                    let (t, kind, a, n) = (b[0], b[1] & 1, <Addr>::try_from(&b[2..8]).unwrap(), b[8] as usize);
                    let (data, rssi) = (b[9..9 + n].to_vec(), b[9 + n] as i8 as i16);
                    b = &b[10 + n..];
                    let old = self.devs.iter().position(|d| d.is(&a, kind));
                    if old.is_none() && !self.scanning { continue; }
                    let scanning = self.scanning;
                    let d = self.meet(&a, kind);
                    dev::eir(d, &data);
                    if scanning { d.rssi = Some(rssi); }
                    // one that belongs to us is awake: take it back
                    let ours = d.bonded && !d.blocked && d.conn.is_none() && d.input() && d.connecting.is_none() && matches!(t, 0 | 1);
                    let who = d.addr;
                    if ours && self.le_busy.is_none() { self.connect(&who, false, Reply::Nobody); }
                }
            }
            5 if p.len() >= 2 => { let q = [p[0], p[1]]; self.hci.cmd(0x201B, &q); }
            8 if !p.is_empty() => self.smp_own_key(p[0] == 0, &p[1..]),
            9 if !p.is_empty() => self.smp_dhkey(p[0] == 0, &p[1..]),
            _ => {}
        }
    }

    fn tick(&mut self) {
        let t = now();
        self.hci.pump();
        self.radio();
        self.audio_tick();
        self.hf_tick();
        self.remote_tick();
        self.profile_tick();
        if self.bus.is_none() && t > self.bus_try { self.bus_connect(); }
        if self.visible && self.visible_until != 0 && t > self.visible_until { self.visible = false; self.scan_mode(); self.dirty = true; }
        if self.le_busy.is_some_and(|b| t > b.1) { self.hci.cmd(0x200E, &[]); let (a, _) = self.le_busy.unwrap(); self.le_busy = Some((a, t + 5000)); }
        let late: Vec<(Addr, Option<u16>, u8)> = self.devs.iter().filter(|d| (d.pairing.is_some() || d.connecting.is_some()) && t > d.deadline).map(|d| (d.addr, d.conn, d.kind)).collect();
        for (a, h, k) in late { match h { Some(h) => { self.connect_failed(h, "the device does not go on"); self.pair_failed(h, "the device does not go on") } None => self.no_link(&a, k, 4) } }
        // strangers who have not been heard for a while
        let (n, keep) = (self.devs.len(), if self.scanning { 60_000 } else { 180_000 });
        self.devs.retain(|d| d.bonded || d.conn.is_some() || d.pairing.is_some() || d.connecting.is_some() || t < d.seen + keep);
        if self.devs.len() != n { self.dirty = true; }
        if core::mem::take(&mut self.save) { dev::save(self.on, &self.devs); }
    }

    fn run(&mut self) {
        self.scan_mode();
        loop {
            while let Some(p) = self.hci.later.pop_front() { self.packet(p); }
            for p in self.hci.usb.reap() { self.packet(p); }
            if self.hci.usb.gone { return; }
            while let Some(b) = self.bus.as_mut() {
                match b.recv(0) { Ok(Some(m)) => self.dbus(m), Ok(None) => break, Err(()) => { self.bus = None; (self.agent, self.endpoints) = (None, Vec::new()); self.agents.clear(); self.hf_agent_left(); self.profile_left(""); } }
            }
            self.serve();
            self.tick();
            let hs: Vec<u16> = self.streams.iter().filter(|s| s.sock.is_some()).map(|s| s.h).collect();
            for h in &hs { self.audio_pump(*h); }
            self.hf_pump();
            self.prog_pump();
            if core::mem::take(&mut self.dirty) { self.publish(); }
            // the switch in /dev/rfkill
            let mut e = [0u8; 8];
            while self.switch.0 >= 0 && sys::read(self.switch.0, &mut e) == 8 {
                if u32::from_le_bytes([e[0], e[1], e[2], e[3]]) != self.switch.1 || e[4] != 2 || e[5] != 2 { continue; }
                let on = e[6] == 0;
                if !on { self.was_on = self.on; }
                self.power(on && self.was_on);
            }
            let mut f = vec![(self.hci.usb.fd, 4u16, 0u16)];
            if self.switch.0 >= 0 { f.push((self.switch.0, 1, 0)); }
            if let Some(b) = &self.bus { f.push((b.fd, 1, 0)); }
            f.extend(self.ctl.fds().into_iter().map(|x| (x, 1, 0)));
            if self.txq.len() <= 6 { f.extend(self.streams.iter().filter_map(|s| s.sock).map(|x| (x, 1, 0))); }
            f.extend(self.hfs.iter().filter_map(|x| x.sock).map(|x| (x, 1, 0)));
            f.extend(self.prog_fds());
            let soon = self.scanning || !self.conns.is_empty() || self.save || self.devs.iter().any(|d| d.pairing.is_some() || d.connecting.is_some());
            hci::poll(&mut f, if soon { 250 } else { 1000 });
        }
    }
    fn packet(&mut self, p: Pkt) { match p { Pkt::Event(e) => self.event(&e), Pkt::Acl(a) if a.len() >= 4 => self.acl(&a), Pkt::Sco(s) => self.hf_heard(&s), _ => {} } }
}

/// A report of an input device
pub fn uhid_input(f: i32, r: &[u8]) {
    let mut e = vec![12, 0, 0, 0]; // UHID_INPUT2
    e.extend_from_slice(&(r.len() as u16).to_le_bytes());
    e.extend_from_slice(r);
    sys::write(f, &e);
}

/// There is a controller, and it works: its address. (What Linux shows as /sys/class/bluetooth/hci0.)
const READY: &str = "/run/tnu-btd.ready";

fn main() -> i32 {
    if tnu::env::args().get(1).is_some_and(|a| a == "--selftest") { let ok = crypto::selftest(); println!("tnu-btd: cryptography {}", if ok { "ok" } else { "WRONG" }); return !ok as i32; }
    if tnu::env::args().get(1).is_some_and(|a| a == "--known") {
        let mut v = dev::load().1; let n = dev::come(&mut v);
        for d in &v { println!("{} {} \"{}\" class {:x} appearance {:x} {}{}{}{}", dev::show(&d.addr), match d.kind { 2 => "classic", 1 => "random", _ => "public" }, d.name, d.class, d.appearance, d.icon(), if d.link_key.is_some() { " link-key" } else { "" }, if d.ltk.is_some() { " ltk" } else { "" }, if d.irk.is_some() { " irk" } else { "" }); }
        println!("{} of BlueZ", n); return 0;
    }
    if !crypto::selftest() { eprintln!("tnu-btd: the cryptography does not work"); return 1; }
    let mut said = String::new();
    let mut ctl = ctl::Ctl::new();
    loop {
        let _ = fs::remove_all(READY);
        // a controller may come later: a dongle, or the card once its driver is there
        let found = usb::find();
        if found.is_empty() { ctl.nothing("no Bluetooth controller"); hci::poll(&mut [(ctl.fds()[0], 1, 0)], 3000); continue }
        let host = fs::read_to_string("/etc/hostname").map(|s| s.trim().to_string()).ok().filter(|s| !s.is_empty()).unwrap_or_else(|| String::from("freetnu"));
        // the first that works: one that does not must not keep a dongle from being used
        let (mut ready, mut why, mut soon) = (None, Vec::new(), false);
        for (path, id, loader) in found {
            if loader { match qualcomm::ar3011(&path) { Ok(()) => soon = true, Err(e) => why.push(format!("{:04x}:{:04x}: {}", id.0, id.1, e)) } continue; }
            let mut gone = false;
            match usb::Usb::open(&path).and_then(|u| { let mut h = Hci::new(u); let w = h.setup(&host).inspect_err(|_| gone = h.usb.gone)?; Ok((h, w)) }) {
                Ok(x) => { ready = Some(x); break; }
                Err(e) => { soon |= gone; why.push(format!("{:04x}:{:04x}: {}", id.0, id.1, e)); }
            }
        }
        let Some((hci, what)) = ready else {
            let e = why.join("; ");
            if e != said && !e.is_empty() { sys::klog(&format!("tnu-btd: {}", e)); said = e.clone(); }
            for _ in 0..if soon { 2 } else { 10 } { ctl.nothing(&e); hci::poll(&mut [(ctl.fds()[0], 1, 0)], 1000); }
            continue
        };
        sys::klog(&format!("tnu-btd: controller {} ({:04x}:{:04x}, Bluetooth {}{}): {}", dev::show(&hci.addr), hci.usb.vid, hci.usb.pid,
            match hci.version { 6 => "4.0", 7 => "4.1", 8 => "4.2", 9 => "5.0", 10 => "5.1", 11 => "5.2", 12 => "5.3", 13 => "5.4", v if v < 6 => "3.0 or older", _ => "6" }, if hci.le { ", Low Energy" } else { "" }, what));
        let _ = fs::write(READY, format!("{}\n", dev::show(&hci.addr)).as_bytes());
        let (on, mut devs) = dev::load();
        let came = dev::come(&mut devs);
        let mut b = Bt { hci, bus: None, on, name: host, conns: Vec::new(), devs, txq: VecDeque::new(), streams: Vec::new(), endpoints: Vec::new(), serial: 0, hfs: Vec::new(), hf_agent: None, remotes: Vec::new(), muxes: Vec::new(), profiles: Vec::new(), progs: Vec::new(), wants: Vec::new(), dirty: true, save: came > 0,
            scanning: false, inquiry: false, le_scan: 0, phase: 0, scan_owners: Vec::new(), visible: false, visible_until: 0, le_busy: None, agent: None, agents: Vec::new(), pair_by: None, asked: Vec::new(), ctl,
            cache: Default::default(), apps: Vec::new(), bus_try: 0, scan_bus: false, switch: (-1, 0), was_on: true };
        b.switch.0 = sys::open("/dev/rfkill", 2 | 0o4000 | 0o2000000, 0) as i32;
        if b.switch.0 >= 0 { b.switch.1 = sys::ioctl(b.switch.0, 0x5280, 2) as u32; }
        b.bus_connect();
        b.run();
        sys::klog("tnu-btd: the controller is gone");
        if b.switch.0 >= 0 { sys::close(b.switch.0); }
        for d in &b.devs { if let Some(f) = d.uhid { sys::close(f); } }
        ctl = b.ctl;
        ctl.reset();
    }
}
