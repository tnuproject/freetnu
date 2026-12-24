//! Low Energy: pairing (the Security Manager, always as the initiator), and
//! the attribute protocol as far as keyboards, mice and battery levels need.
use crate::crypto::{self, rev, B16};
use crate::dev::{uuid16, Hog};
use crate::{Ask, Bt};
use alloc::collections::VecDeque;
use tnu::prelude::*;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum How { JustWorks, Compare, Show, Enter }

pub struct Smp {
    preq: [u8; 7], pres: [u8; 7], how: How, sc: bool,
    /// ours and theirs (most significant byte first)
    na: B16, nb: B16, cb: B16, tk: B16, pass: Option<u32>, round: u8,
    pka: [u8; 64], pkb: [u8; 64], dh: Option<[u8; 32]>, mackey: B16, ltk: B16, eb: B16,
    /// the user has compared the numbers, or need not
    compared: bool,
    /// keys to come, and those that are here (they may overtake the news that the link is encrypted)
    pub waiting_keys: u8, have: u8, got: (Option<B16>, u16, [u8; 8]),
}

fn r16(b: &[u8], o: usize) -> u16 { b.get(o..o + 2).map_or(0, |x| u16::from_le_bytes([x[0], x[1]])) }
fn be32(b: &[u8]) -> [u8; 32] { rev::<32>(b) }
pub fn random() -> B16 { let mut b = [0u8; 16]; unsafe { tnu::sys::syscall3(318, b.as_mut_ptr() as u64, 16, 0) }; b }

impl Bt {
    pub fn smp_begin(&mut self, h: u16) {
        if self.conns.iter().any(|c| c.h == h && c.smp.is_some()) { return; }
        // KeyboardDisplay if somebody can be asked, else nothing; bonding, secure connections
        let io = if self.agent_there() { 4 } else { 3 };
        let preq = [1, io, 0, 1 | if io == 4 { 4 } else { 0 } | 8, 16, 0, 3];
        let Some(c) = self.conn(h) else { return };
        c.smp = Some(Smp { preq, pres: [0; 7], how: How::JustWorks, sc: false, na: random(), nb: [0; 16], cb: [0; 16], tk: [0; 16], pass: None, round: 0,
            pka: [0; 64], pkb: [0; 64], dh: None, mackey: [0; 16], ltk: [0; 16], eb: [0; 16], compared: false, waiting_keys: 0, have: 0, got: (None, 0, [0; 8]) });
        self.l2_send(h, 6, &preq);
    }
    fn smp_fail(&mut self, h: u16, why: u8, text: &str) {
        self.l2_send(h, 6, &[5, why]);
        if let Some(c) = self.conn(h) { c.smp = None; }
        self.pair_failed(h, text);
    }
    /// Addresses as the functions want them: type, then the address, most significant byte first
    fn smp_ends(&self, h: u16) -> ([u8; 7], [u8; 7]) {
        let c = self.conns.iter().find(|c| c.h == h).unwrap();
        let f = |t: u8, a: &[u8; 6]| { let mut r = [0u8; 7]; r[0] = t; r[1..].copy_from_slice(&rev::<6>(a)); r };
        (f(0, &self.hci.addr), f(c.peer.1, &c.peer.0))
    }

    pub fn smp(&mut self, h: u16, d: &[u8]) {
        let Some(c) = self.conns.iter_mut().find(|c| c.h == h) else { return };
        if d.is_empty() { return; }
        if d[0] == 0x0B { // the device asks for security
            if !c.enc && c.smp.is_none() {
                let known = self.dev_of(h).is_some_and(|x| x.ltk.is_some());
                if known { self.le_encrypt(h); } else if self.dev_of(h).is_some_and(|x| x.pairing.is_some() || x.connecting.is_some()) { self.smp_begin(h); } else { self.l2_send(h, 6, &[5, 5]); }
            }
            return;
        }
        let Some(mut s) = c.smp.take() else { if d[0] != 5 { self.l2_send(h, 6, &[5, 8]); } return };
        let need = match d[0] { 2 => 7, 3 | 4 | 0x0D | 6 | 8 | 0x0A => 17, 7 => 11, 9 => 8, 0x0C => 65, _ => 1 };
        if d.len() < need { c.smp = Some(s); return self.smp_fail(h, 0x0A, "the device sent nonsense"); }
        let val = |d: &[u8]| rev::<16>(&d[1..17]);
        match d[0] {
            2 => {
                s.pres.copy_from_slice(&d[..7]);
                s.sc = d[3] & 8 != 0;
                if d[4] < 7 { c.smp = Some(s); return self.smp_fail(h, 6, "the device's key is too short"); }
                let (io, mitm) = (d[1], (s.preq[3] | d[3]) & 4 != 0);
                s.how = if !mitm || s.preq[1] == 3 || io == 3 { How::JustWorks } else { match io { 0 => How::Enter, 1 if s.sc => How::Compare, 1 => How::Enter, 2 => How::Show, _ if s.sc => How::Compare, _ => How::Show } };
                let (sc, how) = (s.sc, s.how);
                c.smp = Some(s);
                if sc { self.hci.cmd(0x2025, &[]); } else {
                    match how { How::JustWorks | How::Compare => self.smp_confirm(h), _ => self.smp_passkey(h) }
                }
                return;
            }
            0x0C => {
                s.pkb.copy_from_slice(&d[1..65]);
                if s.pkb[..32] == s.pka[..32] { c.smp = Some(s); return self.smp_fail(h, 0x0A, "the device sent our own key back"); }
                let (pk, how) = (s.pkb, s.how);
                c.smp = Some(s);
                self.hci.cmd(0x2026, &pk);
                if matches!(how, How::Show | How::Enter) { self.smp_passkey(h); }
                return;
            }
            3 => { // their confirm value
                s.cb = val(d);
                let n: Vec<u8> = s.na.iter().rev().copied().collect();
                c.smp = Some(s);
                let mut p = vec![4];
                p.extend_from_slice(&n);
                return self.l2_send(h, 6, &p);
            }
            4 => {
                s.nb = val(d);
                let sc = s.sc;
                if !sc {
                    let (pq, ps, tk, nb, na, cb) = (s.preq, s.pres, s.tk, s.nb, s.na, s.cb);
                    let peer = c.peer;
                    c.smp = Some(s);
                    if crypto::c1(&tk, &nb, &pq, &ps, 0, &self.hci.addr, peer.1, &peer.0) != cb { return self.smp_fail(h, 4, "the code is wrong"); }
                    let stk = crypto::s1(&tk, &nb, &na);
                    return self.le_start(h, &stk, 0, &[0; 8]);
                }
                let (pa, pb) = (be32(&s.pka[..32]), be32(&s.pkb[..32]));
                let r = match (s.how, s.pass) { (How::Show | How::Enter, Some(p)) => 0x80 | (p >> s.round & 1) as u8, _ => 0 };
                if crypto::f4(&pb, &pa, &s.nb, r) != s.cb { c.smp = Some(s); return self.smp_fail(h, 4, "the code is wrong"); }
                if r != 0 && s.round < 19 { s.round += 1; s.na = random(); c.smp = Some(s); return self.smp_confirm(h); }
                let n = crypto::g2(&pa, &pb, &s.na, &s.nb);
                s.compared = s.how != How::Compare;
                let ask = !s.compared;
                c.smp = Some(s);
                if ask { return self.ask(h, Ask::Confirm(n)); }
                return self.smp_check(h);
            }
            0x0D => {
                let good = val(d) == s.eb;
                let ltk = s.ltk;
                c.smp = Some(s);
                if !good { return self.smp_fail(h, 0x0B, "the check of the key failed"); }
                return self.le_start(h, &ltk, 0, &[0; 8]);
            }
            5 => {
                let text = match d.get(1) { Some(1) => "no code was given", Some(3) => "the device cannot show or take a code", Some(4) | Some(0x0B) => "the code is wrong", Some(5) => "the device does not pair now", Some(9) => "too many attempts: wait a little", _ => "the device gave up" };
                return self.pair_failed(h, text);
            }
            6 => s.got.0 = Some(val(d)),
            7 => { s.got.1 = r16(d, 1); s.got.2.copy_from_slice(&d[3..11]); s.have |= 1; let g = s.got; if let (Some(k), Some(x)) = (g.0, self.dev_of(h)) { x.ltk = Some((k, g.1, g.2)); } }
            8 => { let k = val(d); if let Some(x) = self.dev_of(h) { x.irk = Some(k); } }
            9 => { // who it really is, behind its changing address
                s.have |= 2;
                let (t, mut a) = (d[1], [0u8; 6]);
                a.copy_from_slice(&d[2..8]);
                self.dev_renamed(h, a, t);
            }
            _ => {}
        }
        let done = s.waiting_keys != 0 && s.waiting_keys & !s.have == 0;
        if !done { if let Some(c) = self.conn(h) { c.smp = Some(s); } } else { self.secured(h); }
    }

    /// The passkey: shown here, or asked for
    fn smp_passkey(&mut self, h: u16) {
        let Some(s) = self.conn(h).and_then(|c| c.smp.as_mut()) else { return };
        if s.how == How::Enter { return self.ask(h, Ask::Passkey); }
        let r = random();
        let n = u32::from_le_bytes([r[0], r[1], r[2], r[3]]) % 1_000_000;
        self.ask(h, Ask::Show(n));
        self.smp_code(h, Some(n));
    }
    /// The user has given the code (or none).
    pub fn smp_code(&mut self, h: u16, n: Option<u32>) {
        let Some(s) = self.conn(h).and_then(|c| c.smp.as_mut()) else { return };
        let Some(n) = n else { return self.smp_fail(h, 1, "no code was given") };
        s.pass = Some(n);
        s.tk = (n as u128).to_be_bytes();
        self.smp_confirm(h);
    }
    /// The user has compared the two numbers.
    pub fn smp_compared(&mut self, h: u16, ok: bool) {
        let Some(s) = self.conn(h).and_then(|c| c.smp.as_mut()) else { return };
        if !ok { return self.smp_fail(h, 0x0C, "the numbers are not the same"); }
        s.compared = true;
        self.smp_check(h);
    }
    fn smp_confirm(&mut self, h: u16) {
        let us = self.hci.addr;
        let Some(c) = self.conn(h) else { return };
        let peer = c.peer;
        let Some(s) = c.smp.as_ref() else { return };
        let v = if s.sc { crypto::f4(&be32(&s.pka[..32]), &be32(&s.pkb[..32]), &s.na, s.pass.map_or(0, |p| 0x80 | (p >> s.round & 1) as u8)) }
            else { crypto::c1(&s.tk, &s.na, &s.preq, &s.pres, 0, &us, peer.1, &peer.0) };
        let mut p = vec![3];
        p.extend(v.iter().rev());
        self.l2_send(h, 6, &p);
    }
    /// The controller's public key, for whoever pairs now
    pub fn smp_own_key(&mut self, ok: bool, k: &[u8]) {
        let Some(h) = self.conns.iter().find(|c| c.smp.as_ref().is_some_and(|s| s.sc && s.pka == [0; 64])).map(|c| c.h) else { return };
        if !ok || k.len() < 64 { return self.smp_fail(h, 8, "the controller made no key"); }
        if let Some(s) = self.conn(h).and_then(|c| c.smp.as_mut()) { s.pka.copy_from_slice(&k[..64]); }
        let mut p = vec![0x0C];
        p.extend_from_slice(&k[..64]);
        self.l2_send(h, 6, &p);
    }
    pub fn smp_dhkey(&mut self, ok: bool, k: &[u8]) {
        let Some(h) = self.conns.iter().find(|c| c.smp.as_ref().is_some_and(|s| s.sc && s.pkb != [0; 64] && s.dh.is_none())).map(|c| c.h) else { return };
        if !ok || k.len() < 32 { return self.smp_fail(h, 0x0B, "the device's key is not valid"); }
        if let Some(s) = self.conn(h).and_then(|c| c.smp.as_mut()) { s.dh = Some(be32(k)); }
        self.smp_check(h);
    }
    /// Secure connections, last step: prove that both have the same key.
    fn smp_check(&mut self, h: u16) {
        let (a, b) = self.smp_ends(h);
        let Some(s) = self.conn(h).and_then(|c| c.smp.as_mut()) else { return };
        let Some(dh) = s.dh else { return };
        if !s.compared || s.eb != [0; 16] { return; }
        (s.mackey, s.ltk) = crypto::f5(&dh, &s.na, &s.nb, &a, &b);
        let r: B16 = (s.pass.unwrap_or(0) as u128).to_be_bytes();
        let ea = crypto::f6(&s.mackey, &s.na, &s.nb, &r, &[s.preq[3], s.preq[2], s.preq[1]], &a, &b);
        s.eb = crypto::f6(&s.mackey, &s.nb, &s.na, &r, &[s.pres[3], s.pres[2], s.pres[1]], &b, &a);
        let mut p = vec![0x0D];
        p.extend(ea.iter().rev());
        self.l2_send(h, 6, &p);
    }

    fn le_start(&mut self, h: u16, key: &B16, ediv: u16, rand: &[u8; 8]) {
        let mut p = h.to_le_bytes().to_vec();
        p.extend_from_slice(rand);
        p.extend_from_slice(&ediv.to_le_bytes());
        p.extend(key.iter().rev());
        self.hci.cmd(0x2019, &p);
    }
    pub fn le_encrypt(&mut self, h: u16) { if let Some((k, e, r)) = self.dev_of(h).and_then(|d| d.ltk) { self.le_start(h, &k, e, &r); } }
    /// The link is encrypted now: with the keys of a pairing under way, or old ones.
    pub fn smp_encrypted(&mut self, h: u16) {
        let Some(s) = self.conn(h).and_then(|c| c.smp.as_mut()) else { return self.secured(h) };
        // what the device still sends: its key (unless both made it), identity, signature key
        s.waiting_keys = s.pres[6] & if s.sc { 2 } else { 3 };
        let (keys, have, sc, ltk) = (s.waiting_keys, s.have, s.sc, s.ltk);
        if sc { if let Some(d) = self.dev_of(h) { d.ltk = Some((ltk, 0, [0; 8])); } }
        if keys & !have == 0 { if let Some(c) = self.conn(h) { c.smp = None; } self.secured(h); }
    }
}

// ------------------------------------------------------------------ attributes

#[derive(Clone, Debug, PartialEq)]
enum Step { Mtu, Services(u16), Chars(u16, u16, u16), Descs(u16, u16, u16), Read(u16, u16), Blob(u16), Write(u16, Vec<u8>) }

#[derive(Default)]
pub struct Att { steps: VecDeque<Step>, busy: Option<Step>, map: Vec<u8>, map_at: u16, hog: Hog, last_report: u16, services: Vec<(u16, u16, u16)>, chars: Vec<(u16, u16, u8)>, searching: bool }

impl Bt {
    /// Look for the services; or, if they are known, just listen.
    pub fn gatt_begin(&mut self, h: u16) {
        let Some(d) = self.dev_of(h) else { return };
        let known = d.hog.clone().filter(|_| d.resolved || !d.desc.is_empty());
        let Some(c) = self.conn(h) else { return };
        if c.att.busy.is_some() { return; } // under way
        c.att = Att::default();
        match known {
            Some(g) => { for x in &g.cccs { c.att.steps.push_back(Step::Write(*x, vec![1, 0])); } if g.battery != 0 { c.att.steps.push_back(Step::Read(g.battery, 0x2A19)); } }
            None => { c.att.searching = true; c.att.steps.extend([Step::Mtu, Step::Services(1)]); }
        }
        if known_empty(&c.att) { return self.services_known(h); }
        self.att_next(h);
    }
    fn att_next(&mut self, h: u16) {
        let Some(c) = self.conn(h) else { return };
        if c.att.busy.is_some() { return; }
        let Some(s) = c.att.steps.pop_front() else { return self.att_done(h) };
        let mut p = Vec::new();
        let mut put = |op: u8, v: &[u16]| { p.push(op); for x in v { p.extend_from_slice(&x.to_le_bytes()); } };
        match &s {
            Step::Mtu => put(2, &[247]),
            Step::Services(a) => put(0x10, &[*a, 0xFFFF, 0x2800]),
            Step::Chars(_, a, z) => put(8, &[*a, *z, 0x2803]),
            Step::Descs(_, a, z) => put(4, &[*a, *z]),
            Step::Read(a, _) => put(0x0A, &[*a]),
            Step::Blob(o) => { let m = c.att.map_at; put(0x0C, &[m, *o]) }
            Step::Write(a, v) => { put(0x12, &[*a]); p.extend_from_slice(v); }
        }
        c.att.busy = Some(s);
        self.l2_send(h, 4, &p);
    }
    fn att_done(&mut self, h: u16) {
        let Some(c) = self.conn(h) else { return };
        if !core::mem::take(&mut c.att.searching) { return self.services_known(h); }
        let (hog, map, s) = (c.att.hog.clone(), core::mem::take(&mut c.att.map), c.att.services.clone());
        let Some(d) = self.dev_of(h) else { return };
        for x in s { d.add_uuid(uuid16(x.2)); }
        if !map.is_empty() { d.desc = map; }
        d.hog = Some(hog);
        self.services_known(h);
    }

    pub fn att(&mut self, h: u16, d: &[u8]) {
        if d.is_empty() { return; }
        match d[0] {
            0x1B | 0x1D if d.len() >= 3 => { // a notification
                let (a, v) = (r16(d, 1), &d[3..]);
                if d[0] == 0x1D { self.l2_send(h, 4, &[0x1E]); }
                let Some(x) = self.dev_of(h) else { return };
                let Some(g) = &x.hog else { return };
                if a == g.battery && !v.is_empty() { x.battery = Some(v[0].min(100)); return; }
                if let Some(r) = g.reports.iter().find(|r| r.0 == a) {
                    let mut p = Vec::new();
                    if r.1 != 0 { p.push(r.1); }
                    p.extend_from_slice(v);
                    self.hid_input(h, &p);
                }
                return;
            }
            // this side has no attributes of its own
            2 => return self.l2_send(h, 4, &[3, 247, 0]),
            op if op & 1 == 0 && op & 0x40 == 0 && op != 0x1E => return self.l2_send(h, 4, &[1, op, d.get(1).copied().unwrap_or(0), d.get(2).copied().unwrap_or(0), if op == 0x10 || op == 8 || op == 4 || op == 6 { 0x0A } else { 6 }]),
            _ => {}
        }
        if d[0] & 1 == 0 { return; }
        let mut battery = None;
        let Some(c) = self.conn(h) else { return };
        let g = &mut c.att;
        let Some(s) = g.busy.take() else { return };
        let good = d[0] != 1;
        match s {
            Step::Services(_) => {
                let mut last = 0xFFFF;
                if good && d.len() > 2 && d[1] >= 6 { for e in d[2..].chunks_exact(d[1] as usize) { last = r16(e, 2); if e.len() == 6 { g.services.push((r16(e, 0), last, r16(e, 4))); } } }
                if good && last < 0xFFFF { g.steps.push_front(Step::Services(last + 1)); }
                else { for s in g.services.clone() { if matches!(s.2, 0x1812 | 0x180F | 0x180A) { g.steps.push_back(Step::Chars(s.2, s.0, s.1)); } } }
            }
            Step::Chars(svc, a, z) => {
                let mut last = a;
                if good && d.len() > 2 && d[1] >= 7 { for e in d[2..].chunks_exact(d[1] as usize) { last = r16(e, 0); if e.len() == 7 { g.chars.push((r16(e, 3), r16(e, 5), e[2])); } else { g.chars.push((r16(e, 3), 0, e[2])); } } }
                if good && last < z { g.steps.push_front(Step::Chars(svc, last + 1, z)); }
                else {
                    let all = core::mem::take(&mut g.chars);
                    for (i, (at, u, props)) in all.iter().enumerate() {
                        let end = all.get(i + 1).map_or(z, |n| n.0 - 2);
                        match u {
                            0x2A4B => { g.map_at = *at; g.steps.push_back(Step::Read(*at, *u)); }
                            0x2A50 => g.steps.push_back(Step::Read(*at, *u)),
                            0x2A19 => { g.hog.battery = *at; g.steps.push_back(Step::Read(*at, *u)); if props & 0x10 != 0 && *at < end { g.steps.push_back(Step::Descs(*at, at + 1, end)); } }
                            0x2A4D if props & 0x10 != 0 && *at < end => { g.hog.reports.push((*at, 0)); g.steps.push_back(Step::Descs(*at, at + 1, end)); }
                            _ => {}
                        }
                    }
                }
            }
            Step::Descs(ch, _, z) => {
                let mut last = z;
                if good && d.len() > 2 && d[1] == 1 { for e in d[2..].chunks_exact(4) { last = r16(e, 0); match r16(e, 2) {
                    0x2902 => { g.hog.cccs.push(last); g.steps.push_back(Step::Write(last, vec![1, 0])); }
                    0x2908 => { g.steps.push_front(Step::Read(last, 0x2908)); g.last_report = ch; }
                    _ => {}
                } } }
                if good && last < z { g.steps.push_back(Step::Descs(ch, last + 1, z)); }
            }
            Step::Read(at, u) if good => match u {
                0x2A4B => { g.map = d[1..].to_vec(); if d.len() > 22 { g.steps.push_front(Step::Blob(g.map.len() as u16)); } }
                0x2908 => { let (r, k) = (g.last_report, d.get(1).copied().unwrap_or(0)); if d.get(2) == Some(&1) { if let Some(x) = g.hog.reports.iter_mut().find(|x| x.0 == r) { x.1 = k; } } else { g.hog.reports.retain(|x| x.0 != r); } }
                0x2A19 => battery = d.get(1).copied(),
                0x2A50 if d.len() >= 8 => { let i = (r16(d, 2), r16(d, 4), r16(d, 6)); if let Some(x) = self.dev_of(h) { x.ids = i; } }
                _ => { let _ = at; }
            },
            Step::Blob(o) if good && d.len() > 1 && g.map.len() < 4096 => { g.map.extend_from_slice(&d[1..]); if d.len() > 22 { g.steps.push_front(Step::Blob(o + d.len() as u16 - 1)); } }
            _ => {}
        }
        if let (Some(b), Some(x)) = (battery, self.dev_of(h)) { x.battery = Some(b.min(100)); }
        self.att_next(h);
    }
}
fn known_empty(a: &Att) -> bool { a.steps.is_empty() }
