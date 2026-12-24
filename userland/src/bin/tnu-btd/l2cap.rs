//! L2CAP: channels over a connection, and the Service Discovery Protocol,
//! which tells what a device offers.
use crate::dev::{uuid128, uuid16};
use crate::Bt;
use tnu::prelude::*;

pub const SDP: u16 = 1; pub const HID_CTRL: u16 = 0x11; pub const HID_INTR: u16 = 0x13; pub const AVDTP: u16 = 0x19;
const OUR_MTU: u16 = 1024;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum St { Asked, Config, Open }
#[derive(Clone)]
pub struct Chan { pub cid: u16, pub dcid: u16, pub psm: u16, pub st: St, ours: bool, theirs: bool, pub mtu: usize, pub out: bool, id: u8 }

fn w(v: &[u16]) -> Vec<u8> { v.iter().flat_map(|x| x.to_le_bytes()).collect() }
fn r16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }

impl Bt {
    /// One frame to a channel of the other side, cut to the controller's packet size.
    pub fn l2_send(&mut self, h: u16, cid: u16, d: &[u8]) {
        let Some(c) = self.conns.iter().find(|c| c.h == h) else { return };
        let le = c.le;
        let size = match (le, self.hci.lepool) { (true, Some(p)) => p.1, _ => self.hci.acl.1 }.max(27);
        let mut f = w(&[d.len() as u16, cid]);
        f.extend_from_slice(d);
        for (i, part) in f.chunks(size).enumerate() {
            let pb = if i > 0 { 1 } else if le { 0 } else { 2 };
            let mut p = w(&[h | pb << 12, part.len() as u16]);
            p.extend_from_slice(part);
            self.txq.push_back((h, p));
        }
        self.pump();
    }
    fn signal(&mut self, h: u16, code: u8, id: u8, d: &[u8]) {
        let le = self.conns.iter().any(|c| c.h == h && c.le);
        let mut p = vec![code, id];
        p.extend_from_slice(&(d.len() as u16).to_le_bytes());
        p.extend_from_slice(d);
        self.l2_send(h, if le { 5 } else { 1 }, &p);
    }

    pub fn l2_open(&mut self, h: u16, psm: u16) -> Option<u16> {
        let c = self.conn(h)?;
        (c.next, c.sig) = (c.next + 1, c.sig % 250 + 1);
        let (cid, id) = (c.next, c.sig);
        c.chans.push(Chan { cid, dcid: 0, psm, st: St::Asked, ours: false, theirs: false, mtu: 672, out: true, id });
        self.signal(h, 2, id, &w(&[psm, cid]));
        Some(cid)
    }
    pub fn l2_close(&mut self, h: u16, cid: u16) {
        let Some(c) = self.conn(h) else { return };
        let Some(i) = c.chans.iter().position(|x| x.cid == cid) else { return };
        let x = c.chans.remove(i);
        c.sig = c.sig % 250 + 1;
        let id = c.sig;
        if x.st != St::Asked { self.signal(h, 6, id, &w(&[x.dcid, x.cid])); }
    }
    pub fn chan(&self, h: u16, psm: u16) -> Option<Chan> { self.conns.iter().find(|c| c.h == h)?.chans.iter().find(|x| x.psm == psm && x.st == St::Open).cloned() }
    fn config(&mut self, h: u16, dcid: u16) {
        let Some(c) = self.conn(h) else { return };
        c.sig = c.sig % 250 + 1;
        let id = c.sig;
        let mut p = w(&[dcid, 0]);
        p.extend_from_slice(&[1, 2]);
        p.extend_from_slice(&OUR_MTU.to_le_bytes());
        self.signal(h, 4, id, &p);
    }

    /// A whole frame has arrived.
    pub fn l2_frame(&mut self, h: u16, cid: u16, d: &[u8]) {
        match cid {
            1 | 5 => {
                let mut b = d;
                while b.len() >= 4 {
                    let n = r16(b, 2) as usize;
                    if b.len() < 4 + n { break; }
                    self.l2_signal(h, b[0], b[1], &b[4..4 + n].to_vec());
                    b = &b[4 + n..];
                }
            }
            4 => self.att(h, d),
            6 => self.smp(h, d),
            _ => {
                let Some(psm) = self.conns.iter().find(|c| c.h == h).and_then(|c| c.chans.iter().find(|x| x.cid == cid)).map(|x| (x.psm, x.out)) else { return };
                match psm {
                    (SDP, true) => self.sdp_answer(h, cid, d),
                    (SDP, false) => self.sdp_serve(h, cid, d),
                    (HID_INTR | HID_CTRL, _) => if d.first() == Some(&0xA1) { self.hid_input(h, &d[1..]) } else if d.first() == Some(&0x15) { self.drop_link(h) },
                    (AVDTP, _) => self.avdtp(h, cid, d),
                    _ => {}
                }
            }
        }
    }

    fn l2_signal(&mut self, h: u16, code: u8, id: u8, d: &[u8]) {
        match code {
            1 => { // refused: whatever was asked with this number
                if let Some(c) = self.conn(h) { if let Some(i) = c.chans.iter().position(|x| x.id == id && x.st == St::Asked) { let x = c.chans.remove(i); self.closed(h, x); } }
            }
            2 if d.len() >= 4 => { // connection request
                let (psm, scid) = (r16(d, 0), r16(d, 2));
                let Some(c) = self.conn(h) else { return };
                let enc = c.enc;
                let bonded = self.dev_of(h).is_some_and(|d| d.bonded);
                if psm != SDP && bonded && !enc {
                    // it has a key: first the encryption, then the answer
                    if let Some(c) = self.conn(h) { c.held.push((id, psm, scid)); }
                    return self.signal(h, 3, id, &w(&[0, scid, 1, 1]));
                }
                self.l2_accept(h, id, psm, scid);
            }
            3 if d.len() >= 8 => { // connection response
                let (dcid, scid, res) = (r16(d, 0), r16(d, 2), r16(d, 4));
                let Some(c) = self.conn(h) else { return };
                let Some(i) = c.chans.iter().position(|x| x.cid == scid) else { return };
                match res {
                    0 => { c.chans[i].dcid = dcid; c.chans[i].st = St::Config; self.config(h, dcid); }
                    1 => {}
                    _ => { let x = c.chans.remove(i); self.closed(h, x); }
                }
            }
            4 if d.len() >= 4 => { // configuration request
                let cid = r16(d, 0);
                let (mut mtu, mut o) = (None, 4);
                while o + 2 <= d.len() && o + 2 + d[o + 1] as usize <= d.len() { if d[o] & 0x7F == 1 { mtu = Some(r16(d, o + 2) as usize); } o += 2 + d[o + 1] as usize; }
                let Some(c) = self.conn(h) else { return };
                let Some(x) = c.chans.iter_mut().find(|x| x.cid == cid) else { return };
                if let Some(m) = mtu { x.mtu = m.max(48); }
                x.theirs = r16(d, 2) & 1 == 0;
                let dcid = x.dcid;
                self.signal(h, 5, id, &w(&[dcid, r16(d, 2) & 1, 0]));
                self.l2_ready(h, cid);
            }
            5 if d.len() >= 6 => {
                let (cid, res) = (r16(d, 0), r16(d, 4));
                if let Some(x) = self.conn(h).and_then(|c| c.chans.iter_mut().find(|x| x.cid == cid)) { if res == 0 { x.ours = true; } }
                if res != 0 && res != 4 { return self.l2_close(h, cid); }
                self.l2_ready(h, cid);
            }
            6 if d.len() >= 4 => {
                self.signal(h, 7, id, d);
                if let Some(c) = self.conn(h) { if let Some(i) = c.chans.iter().position(|x| x.cid == r16(d, 0)) { let x = c.chans.remove(i); self.closed(h, x); } }
            }
            8 => self.signal(h, 9, id, d),
            10 => { // what this side can do: nothing but the basics
                let t = r16(d, 0);
                match t { 2 => self.signal(h, 11, id, &[2, 0, 0, 0, 0x80, 0, 0, 0]), 3 => self.signal(h, 11, id, &[3, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0, 0]), _ => self.signal(h, 11, id, &w(&[t, 1])) }
            }
            0x12 if d.len() >= 8 => { // an LE device wants other intervals
                let v = [r16(d, 0), r16(d, 2), r16(d, 4), r16(d, 6)];
                let ok = v[0] >= 6 && v[1] >= v[0] && v[1] <= 3200 && v[2] < 500 && (10..=3200).contains(&v[3]);
                self.signal(h, 0x13, id, &w(&[!ok as u16]));
                if ok { self.hci.cmd(0x2013, &w(&[h, v[0], v[1], v[2], v[3], 0, 0])); }
            }
            3 | 5 | 7 | 9 | 11 | 0x13 => {}
            _ => self.signal(h, 1, id, &[0, 0]),
        }
    }
    pub fn l2_accept(&mut self, h: u16, id: u8, psm: u16, scid: u16) {
        let ok = match psm { SDP => true, HID_CTRL | HID_INTR | AVDTP => self.dev_of(h).is_some_and(|d| d.bonded && !d.blocked), _ => false };
        let Some(c) = self.conn(h) else { return };
        if !ok { return self.signal(h, 3, id, &w(&[0, scid, if matches!(psm, HID_CTRL | HID_INTR | AVDTP) { 3 } else { 2 }, 0])); }
        c.next += 1;
        let cid = c.next;
        c.chans.push(Chan { cid, dcid: scid, psm, st: St::Config, ours: false, theirs: false, mtu: 672, out: false, id: 0 });
        self.signal(h, 3, id, &w(&[cid, scid, 0, 0]));
        self.config(h, scid);
    }
    fn l2_ready(&mut self, h: u16, cid: u16) {
        let Some(x) = self.conn(h).and_then(|c| c.chans.iter_mut().find(|x| x.cid == cid)) else { return };
        if x.ours && x.theirs && x.st == St::Config { x.st = St::Open; let x = x.clone(); self.opened(h, x); }
    }

    // -------------------------------------------------------------- SDP

    pub fn sdp_start(&mut self, h: u16) {
        let Some(c) = self.conn(h) else { return };
        if c.sdp.is_some() { return; }
        c.sdp = Some(Vec::new());
        self.l2_open(h, SDP);
    }
    /// Everything about every service that speaks L2CAP
    pub fn sdp_ask(&mut self, h: u16, cont: &[u8]) {
        let Some(x) = self.chan(h, SDP) else { return };
        let mut p = vec![0x35, 3, 0x19, 1, 0];
        p.extend_from_slice(&1000u16.to_be_bytes());
        p.extend_from_slice(&[0x35, 5, 0x0A, 0, 0, 0xFF, 0xFF, cont.len() as u8]);
        p.extend_from_slice(cont);
        let mut q = vec![6, 0, 1];
        q.extend_from_slice(&(p.len() as u16).to_be_bytes());
        q.extend_from_slice(&p);
        self.l2_send(h, x.dcid, &q);
    }
    fn sdp_answer(&mut self, h: u16, cid: u16, d: &[u8]) {
        let n = if d.len() >= 7 { u16::from_be_bytes([d[5], d[6]]) as usize } else { 0 };
        let good = d.first() == Some(&7) && d.len() > 7 + n;
        let mut cont = Vec::new();
        if good {
            let k = d[7 + n] as usize;
            cont = d.get(8 + n..8 + n + k).unwrap_or(&[]).to_vec();
            if let Some(b) = self.conn(h).and_then(|c| c.sdp.as_mut()) { b.extend_from_slice(&d[7..7 + n]); if b.len() > 1 << 16 { cont.clear(); } }
        }
        if !cont.is_empty() { return self.sdp_ask(h, &cont); }
        let b = self.conn(h).and_then(|c| c.sdp.take()).unwrap_or_default();
        self.l2_close(h, cid);
        let Some(dev) = self.dev_of(h) else { return };
        for rec in De::parse(&b).map(|x| x.0.list()).unwrap_or_default() {
            let a = rec.list();
            let at = |n: u64| a.chunks_exact(2).find(|p| p[0] == De::Int(n)).map(|p| p[1].clone()).unwrap_or(De::Nil);
            let classes: Vec<String> = at(1).list().into_iter().filter_map(|x| if let De::Uuid(u) = x { Some(u) } else { None }).collect();
            for u in &classes { dev.add_uuid(u.clone()); }
            if classes.contains(&uuid16(0x1124)) { for l in at(0x206).list() { if let Some(De::Str(s)) = l.list().get(1) { dev.desc = s.clone(); } } }
            if classes.contains(&uuid16(0x1200)) { let n = |i| if let De::Int(v) = at(i) { v as u16 } else { 0 }; dev.ids = (n(0x201), n(0x202), n(0x203)); }
        }
        self.services_known(h);
    }

    /// What others see of this computer: a source of music.
    fn sdp_serve(&mut self, h: u16, cid: u16, d: &[u8]) {
        let Some(x) = self.conns.iter().find(|c| c.h == h).and_then(|c| c.chans.iter().find(|x| x.cid == cid)).cloned() else { return };
        if d.len() < 7 { return; }
        let (body, tid) = (&d[5..], [d[1], d[2]]);
        let send = |bt: &mut Bt, op: u8, p: Vec<u8>| { let mut q = vec![op, tid[0], tid[1]]; q.extend_from_slice(&(p.len() as u16).to_be_bytes()); q.extend_from_slice(&p); bt.l2_send(h, x.dcid, &q); };
        // the record of the audio source (class 110A over AVDTP, profile 110D version 1.3)
        const REC: [u8; 64] = [9, 0, 0, 0x0A, 0, 1, 0, 1, 9, 0, 1, 0x35, 3, 0x19, 0x11, 0x0A, 9, 0, 4, 0x35, 16, 0x35, 6, 0x19, 1, 0, 9, 0, 0x19, 0x35, 6, 0x19, 0, 0x19, 9, 1, 3,
            9, 0, 5, 0x35, 3, 0x19, 0x10, 2, 9, 0, 9, 0x35, 8, 0x35, 6, 0x19, 0x11, 0x0D, 9, 1, 3, 9, 3, 0x11, 9, 0, 1];
        let Some((want, used)) = De::parse(body) else { return };
        let hit = d[0] == 4 || want.list().iter().all(|u| [0x110A, 0x100, 0x19, 0x1002, 0x110D].iter().any(|k| *u == De::Uuid(uuid16(*k))));
        let handles: &[u8] = if hit { &[0, 1, 0, 1] } else { &[] };
        match d[0] {
            2 => { let n = handles.len() as u8 / 4; let mut p = vec![0, n, 0, n]; p.extend_from_slice(handles); p.push(0); send(self, 3, p) }
            4 | 6 => {
                let _ = used;
                let mut rec = Vec::new();
                if hit { rec.extend_from_slice(&[0x35, REC.len() as u8]); rec.extend_from_slice(&REC); }
                if d[0] == 6 { let n = rec.len() as u8; rec.splice(0..0, [0x35, n]); }
                let mut p = (rec.len() as u16).to_be_bytes().to_vec();
                p.extend_from_slice(&rec);
                p.push(0);
                send(self, d[0] + 1, p)
            }
            _ => send(self, 1, vec![0, 3]),
        }
    }
}

/// An SDP data element
#[derive(Clone, PartialEq, Debug)]
pub enum De { Nil, Int(u64), Uuid(String), Str(Vec<u8>), Seq(Vec<De>) }
impl De {
    pub fn list(&self) -> Vec<De> { if let De::Seq(v) = self { v.clone() } else { Vec::new() } }
    pub fn parse(b: &[u8]) -> Option<(De, usize)> { De::at(b, 0) }
    fn at(b: &[u8], depth: u8) -> Option<(De, usize)> {
        let h = *b.first()?;
        let be = |o: usize, n: usize| b.get(o..o + n).map(|x| x.iter().fold(0u64, |a, c| a << 8 | *c as u64));
        let (skip, len): (usize, usize) = match h & 7 { 5 => (2, be(1, 1)? as usize), 6 => (3, be(1, 2)? as usize), 7 => (5, be(1, 4)? as usize), _ if h == 0 => (1, 0), k => (1, 1usize << k) };
        let x = b.get(skip..skip.checked_add(len)?)?;
        let v = match h >> 3 {
            1 | 2 | 5 => De::Int(x.iter().take(8).fold(0, |a, c| a << 8 | *c as u64)),
            3 => De::Uuid(match len { 2 => uuid16(u16::from_be_bytes([x[0], x[1]])), 4 => uuid16(u16::from_be_bytes([x[2], x[3]])), _ => { let r: Vec<u8> = x.iter().rev().copied().collect(); uuid128(&r) } }),
            4 | 8 => De::Str(x.to_vec()),
            6 | 7 if depth < 8 => { let (mut v, mut o) = (Vec::new(), 0); while o < x.len() { let (e, n) = De::at(&x[o..], depth + 1)?; v.push(e); o += n; } De::Seq(v) }
            _ => De::Nil,
        };
        Some((v, skip + len))
    }
}
