//! Connections that pass through or end here, and what their addresses are
//! turned into. Works for IPv4 and IPv6; used only while something needs it:
//! rules of nftables (nft), or those of /proc/net/nat (nat).
//!
//! A packet goes through five places: PRE (it came in), IN (for a program
//! here), FWD (on to another), OUT (a program here sent it) and POST (it
//! leaves). At each the steps run in the order of their priority: finding the
//! connection, translating addresses, and the chains of rules.
//!
//! `orig` is what the first packet looked like, `reply` what the answers look
//! like when they arrive. A packet of one direction turns into the reverse of
//! what the other direction has: its destination when it comes in, its source
//! when it leaves.
use super::addr::IpAddr;
use super::iface::IfKind;
use super::nft::{Step, Verdict};
use super::{checksum, now_ms, NetState};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

pub const PRE: usize = 0; pub const IN: usize = 1; pub const FWD: usize = 2; pub const OUT: usize = 3; pub const POST: usize = 4;

pub const TCP: u8 = 6; pub const UDP: u8 = 17; pub const ICMP: u8 = 1; pub const ICMP6: u8 = 58;

// what a packet is to its connection (bits: ct state of nftables)
pub const INVALID: u32 = 1; pub const ESTABLISHED: u32 = 2; pub const RELATED: u32 = 4; pub const NEW: u32 = 8; pub const UNTRACKED: u32 = 64;

// status
pub const SEEN_REPLY: u32 = 2; pub const ASSURED: u32 = 4; pub const CONFIRMED: u32 = 8;
pub const SRC_NAT: u32 = 16; pub const DST_NAT: u32 = 32; const SRC_DONE: u32 = 128; const DST_DONE: u32 = 256;

/// How many there may be (net.netfilter.nf_conntrack_max).
pub static MAX: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(65536);

/// An echo has its identifier on the side of who asked.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct Tuple { pub proto: u8, pub src: IpAddr, pub sport: u16, pub dst: IpAddr, pub dport: u16 }
impl Tuple { pub fn back(&self) -> Tuple { Tuple { proto: self.proto, src: self.dst, sport: self.dport, dst: self.src, dport: self.sport } } }

pub struct Conn {
    pub orig: Tuple, pub reply: Tuple, pub mark: u32, pub status: u32, pub until: u64,
    /// TCP: the number Linux has for the state
    pub tcp: u8, fins: u8,
    pub pkts: [u64; 2], pub bytes: [u64; 2],
    /// by a line of /proc/net/nat: the answer has to come back here
    pub hide: bool,
    pub labels: u128,
}

#[derive(Default)]
pub struct Table { pub conns: BTreeMap<u32, Conn>, keys: BTreeMap<Tuple, u32>, last: u32 }

/// The connection of a packet; `id` 0: none.
#[derive(Clone, Copy, PartialEq)]
pub struct Seen { pub id: u32, pub reply: bool, pub state: u32 }

pub struct Pkt {
    /// from the IP header on, in one piece
    pub d: Vec<u8>, pub v6: bool,
    /// where the header after that of IP begins, and whose it is
    pub l4: usize, pub proto: u8,
    pub iif: u32, pub oif: u32, pub mark: u32, pub ct: Option<Seen>,
    pub trace: bool, pub prio: u32,
}

impl Pkt {
    pub fn new(d: Vec<u8>, iif: u32, ct: Option<Seen>) -> Pkt {
        let v6 = d[0] >> 4 == 6;
        let (mut l4, mut proto) = if v6 { (40, d[6]) } else { ((d[0] & 15) as usize * 4, d[9]) };
        while v6 && matches!(proto, 0 | 43 | 60) && l4 + 8 <= d.len() { proto = d[l4]; l4 += (d[l4 + 1] as usize + 1) * 8; }
        l4 = l4.min(d.len());
        Pkt { d, v6, l4, proto, iif, oif: 0, mark: 0, ct, trace: false, prio: 0 }
    }
    pub fn src(&self) -> IpAddr { if self.v6 { IpAddr::V6(self.d[8..24].try_into().unwrap()) } else { IpAddr::V4(self.d[12..16].try_into().unwrap()) } }
    pub fn dst(&self) -> IpAddr { if self.v6 { IpAddr::V6(self.d[24..40].try_into().unwrap()) } else { IpAddr::V4(self.d[16..20].try_into().unwrap()) } }
    pub fn port(&self, second: bool) -> Option<u16> {
        if !matches!(self.proto, 6 | 17 | 33 | 132 | 136) { return None; }
        let o = self.l4 + second as usize * 2;
        self.d.get(o..o + 2).map(|x| u16::from_be_bytes([x[0], x[1]]))
    }
}

/// `x`: an IP packet or the beginning of one; `l4`: where its second header is.
fn tuple(x: &[u8], v6: bool, l4: usize, proto: u8) -> Option<Tuple> {
    let (src, dst) = if v6 { (IpAddr::V6(x.get(8..24)?.try_into().ok()?), IpAddr::V6(x.get(24..40)?.try_into().ok()?)) } else { (IpAddr::V4(x.get(12..16)?.try_into().ok()?), IpAddr::V4(x.get(16..20)?.try_into().ok()?)) };
    let t = &x[l4.min(x.len())..];
    let w = |o: usize| t.get(o..o + 2).map(|b| u16::from_be_bytes([b[0], b[1]]));
    let (sport, dport) = match (proto, t.first().copied()) {
        (TCP | UDP | 33 | 132 | 136, _) => (w(0)?, w(2)?),
        (ICMP, Some(8 | 13)) | (ICMP6, Some(128)) => (w(4)?, 0),
        (ICMP, Some(0 | 14)) | (ICMP6, Some(129)) => (0, w(4)?),
        (ICMP | ICMP6, _) => return None,
        _ => (0, 0),
    };
    Some(Tuple { proto, src, sport, dst, dport })
}

/// What NAT may choose from.
#[derive(Clone, Copy, Default)]
pub struct Range { pub ip: Option<(IpAddr, IpAddr)>, pub port: Option<(u16, u16)>, pub base: u16, pub flags: u32 }
pub const RANDOM: u32 = 4; pub const PERSISTENT: u32 = 8; pub const FULLY_RANDOM: u32 = 16; pub const OFFSET: u32 = 32; pub const NETMAP: u32 = 64;

fn bits(a: &IpAddr) -> u128 { match a { IpAddr::V4(v) => u32::from_be_bytes(*v) as u128, IpAddr::V6(v) => u128::from_be_bytes(*v) } }
fn like(a: &IpAddr, v: u128) -> IpAddr { match a { IpAddr::V4(_) => IpAddr::V4((v as u32).to_be_bytes()), IpAddr::V6(_) => IpAddr::V6(v.to_be_bytes()) } }

fn lasts(c: &Conn) -> u64 {
    let seen = c.status & SEEN_REPLY != 0;
    1000 * match c.orig.proto {
        TCP => match c.tcp { 1 => 120, 2 => 60, 3 if !seen => 300, 3 => 432_000, 4 => 120, 5 => 60, 6 => 30, 7 => 120, 8 => 10, _ => 60 },
        UDP | 136 => if seen { 120 } else { 30 },
        ICMP | ICMP6 => 30,
        _ => 600,
    }
}

impl Table {
    pub fn len(&self) -> usize { self.conns.len() }
    pub fn find(&self, t: &Tuple) -> Option<(u32, bool)> { let id = *self.keys.get(t)?; Some((id, self.conns.get(&id)?.orig != *t)) }
    pub fn expire(&mut self) {
        let now = now_ms();
        if self.conns.values().all(|c| c.until > now) { return; }
        self.conns.retain(|_, c| c.until > now);
        let conns = &self.conns;
        self.keys.retain(|_, id| conns.contains_key(id));
    }
    pub fn forget(&mut self, id: u32) {
        let Some(c) = self.conns.remove(&id) else { return };
        for t in [c.orig, c.reply] { if self.keys.get(&t) == Some(&id) { self.keys.remove(&t); } }
    }
    pub fn clear(&mut self) { self.conns.clear(); self.keys.clear(); }

    fn add(&mut self, t: Tuple, tcp: u8, mark: u32) -> u32 {
        let max = MAX.load(core::sync::atomic::Ordering::Relaxed);
        if self.conns.len() >= max {
            self.expire();
            if self.conns.len() >= max {
                // whatever is over soonest; what has not been answered first
                let Some(id) = self.conns.iter().min_by_key(|(_, c)| (c.status & ASSURED != 0, c.until)).map(|(id, _)| *id) else { return 0 };
                self.forget(id);
            }
        }
        loop { self.last = self.last.wrapping_add(1); if self.last != 0 && !self.conns.contains_key(&self.last) { break; } }
        let mut c = Conn { orig: t, reply: t.back(), mark, status: 0, until: 0, tcp, fins: 0, pkts: [0; 2], bytes: [0; 2], hide: false, labels: 0 };
        c.until = now_ms() + lasts(&c);
        self.keys.insert(t, self.last);
        self.keys.entry(t.back()).or_insert(self.last);
        self.conns.insert(self.last, c);
        self.last
    }

    /// What this program wrote on its connections comes as `reply` from now on.
    fn answers(&mut self, id: u32, reply: Tuple) {
        let Some(c) = self.conns.get_mut(&id) else { return };
        let was = core::mem::replace(&mut c.reply, reply);
        if was != c.orig && self.keys.get(&was) == Some(&id) { self.keys.remove(&was); }
        self.keys.insert(reply, id);
    }
}

/// Is `reply` that of nobody else? (`here`: also not of a program on this host)
fn unique(n: &NetState, id: u32, reply: &Tuple) -> bool {
    if n.ct.keys.get(reply).is_some_and(|k| *k != id) { return false; }
    reply.proto != TCP || n.tcp.conn(&(reply.dport, reply.sport, reply.dst, reply.src)).is_none() || n.ct.conns.get(&id).is_some_and(|c| c.reply == *reply)
}

/// Decide what the source (`src`) or destination of connection `id` turns into.
pub fn setup(n: &mut NetState, id: u32, src: bool, r: &Range) {
    let Some(c) = n.ct.conns.get(&id) else { return };
    if c.status & if src { SRC_DONE } else { DST_DONE } != 0 { return; }
    let now = c.reply.back();
    let mut to = now;
    let mut rnd = [0u8; 4];
    crate::fs::file::random_bytes(&mut rnd);
    let rnd = u32::from_le_bytes(rnd);
    let old = if src { now.src } else { now.dst };
    if let Some((lo, hi)) = r.ip {
        let (a, b) = (bits(&lo), bits(&hi).max(bits(&lo)));
        let new = if r.flags & NETMAP != 0 { let host = a ^ b; a & !host | bits(&old) & host }
            else if a == b { a }
            // the same client gets the same address
            else { let h = bits(&now.src) ^ if r.flags & PERSISTENT != 0 { 0 } else { bits(&now.dst).rotate_left(16) }; a + (h.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 7) % (b - a + 1) };
        if src { to.src = like(&old, new); } else { to.dst = like(&old, new); }
    }
    let port = if src { now.sport } else { now.dport };
    let ported = matches!(now.proto, TCP | UDP | 33 | 132 | 136) || src && matches!(now.proto, ICMP | ICMP6);
    let mut put = |to: &mut Tuple, p: u16| if src { to.sport = p } else { to.dport = p };
    let (lo, hi, choose) = match r.port {
        Some((lo, _)) if r.flags & OFFSET != 0 => { let p = lo.wrapping_add(port.wrapping_sub(r.base)); (p, p, true) }
        Some((lo, hi)) if ported => (lo, hi.max(lo), true),
        // others of the same kind: programs may ask for one below 1024
        _ => if port < 512 { (1, 511, false) } else if port < 1024 { (600, 1023, false) } else { (1024, 65535, false) },
    };
    let random = r.flags & (RANDOM | FULLY_RANDOM) != 0;
    // it stays as it is if it can
    let keep = !random && (!choose || lo <= port && port <= hi) && unique(n, id, &to.back());
    if ported && !keep && (choose || src) {
        let count = (hi - lo) as u32 + 1;
        let start = if random || !choose || src { rnd % count } else { 0 };
        let mut free = None;
        for k in 0..count {
            put(&mut to, lo + ((start + k) % count) as u16);
            if free.is_none() { free = Some(to); }
            if unique(n, id, &to.back()) { free = Some(to); break; }
        }
        if let Some(t) = free { to = t; }
    }
    if to != now { n.ct.answers(id, to.back()); }
    if let Some(c) = n.ct.conns.get_mut(&id) {
        if to != now { c.status |= if src { SRC_NAT } else { DST_NAT }; }
        c.status |= if src { SRC_DONE } else { DST_DONE };
    }
}

// ------------------------------------------------------------- packets

/// The checksum at `at` after `old` became `new` (RFC 1624).
pub fn fix(x: &mut [u8], at: usize, old: &[u8], new: &[u8]) {
    let mut sum = !u16::from_be_bytes([x[at], x[at + 1]]) as u32;
    let w = |c: &[u8]| u16::from_be_bytes([c[0], if c.len() > 1 { c[1] } else { 0 }]);
    for c in old.chunks(2) { sum += !w(c) as u32; }
    for c in new.chunks(2) { sum += w(c) as u32; }
    let c = super::csum_fold(sum);
    x[at..at + 2].copy_from_slice(&c.to_be_bytes());
}

pub fn header_sum(d: &mut [u8]) {
    if d[0] >> 4 != 4 { return; }
    let hl = (d[0] & 15) as usize * 4;
    d[10..12].fill(0);
    let c = checksum(&d[..hl]);
    d[10..12].copy_from_slice(&c.to_be_bytes());
}

/// Where the checksum of the header after IP is, if it covers the addresses.
pub fn sum_at(d: &[u8], l4: usize, proto: u8) -> Option<usize> {
    match proto {
        TCP if d.len() >= l4 + 18 => Some(l4 + 16),
        // (0 means there is none)
        UDP if d.len() >= l4 + 8 && (d[0] >> 4 == 6 || d[l4 + 6..l4 + 8] != [0, 0]) => Some(l4 + 6),
        ICMP6 if d.len() >= l4 + 4 => Some(l4 + 2),
        _ => None,
    }
}

/// The source or destination of the packet that begins at `d` becomes `ip` and
/// `port`. `sum`: its own checksum is to stay right (not inside an error).
fn turn(d: &mut [u8], l4: usize, proto: u8, src: bool, ip: &IpAddr, port: u16, sum: bool) {
    let (at, new): (usize, &[u8]) = match ip { IpAddr::V4(a) => (if src { 12 } else { 16 }, a), IpAddr::V6(a) => (if src { 8 } else { 24 }, a) };
    let mut old = [0u8; 16];
    let old = &mut old[..new.len()];
    old.copy_from_slice(&d[at..at + new.len()]);
    let sat = if sum { sum_at(d, l4, proto) } else { None };
    if old != new {
        d[at..at + new.len()].copy_from_slice(new);
        if let Some(s) = sat { fix(d, s, old, new); }
        header_sum(d);
    }
    let q = match (proto, d.get(l4)) {
        (TCP | UDP | 33 | 132 | 136, _) => l4 + !src as usize * 2,
        (ICMP, Some(8 | 13)) | (ICMP6, Some(128)) if src => l4 + 4,
        (ICMP, Some(0 | 14)) | (ICMP6, Some(129)) if !src => l4 + 4,
        _ => return,
    };
    if d.len() < q + 2 { return; }
    let was = [d[q], d[q + 1]];
    if was == port.to_be_bytes() { return; }
    d[q..q + 2].copy_from_slice(&port.to_be_bytes());
    let sat = sat.or(if proto == ICMP && sum { Some(l4 + 2) } else { None });
    if let Some(s) = sat { fix(d, s, &was, &port.to_be_bytes()); if proto == UDP && d[s..s + 2] == [0, 0] { d[s..s + 2].fill(0xff); } }
}

/// The packet an ICMP error is about: where it begins, where its second header is.
fn inner(p: &Pkt) -> Option<(usize, usize, u8)> {
    let x = p.d.get(p.l4..)?;
    let at = p.l4 + 8;
    let i = p.d.get(at..)?;
    match (p.proto, x.first()?) {
        (ICMP, 3 | 4 | 5 | 11 | 12) if i.len() >= 28 && i[0] >> 4 == 4 => Some((at, at + (i[0] & 15) as usize * 4, i[9])),
        (ICMP6, 1..=4) if i.len() >= 48 && i[0] >> 4 == 6 => Some((at, at + 40, i[6])),
        _ => None,
    }
}

/// Which connection is this packet of?
fn track(n: &mut NetState, p: &mut Pkt) {
    if p.ct.is_some() { return; }
    let none = |state| Some(Seen { id: 0, reply: false, state });
    let now = now_ms();
    if let Some((at, l4, proto)) = inner(p) {
        let of = tuple(&p.d[at..], p.v6, l4 - at, proto).and_then(|t| n.ct.find(&t.back()));
        p.ct = match of { Some((id, reply)) => Some(Seen { id, reply, state: RELATED }), None => none(INVALID) };
        return;
    }
    // neighbour discovery and group membership are of no connection
    if p.proto == ICMP6 && matches!(p.d.get(p.l4), Some(130..=137 | 143)) { p.ct = none(UNTRACKED); return; }
    let Some(t) = tuple(&p.d, p.v6, p.l4, p.proto) else { p.ct = none(INVALID); return };
    let fl = if p.proto == TCP { match p.d.get(p.l4 + 13) { Some(f) => *f, None => { p.ct = none(INVALID); return } } } else { 0 };
    let (syn, ack, fin, rst) = (fl & 2 != 0, fl & 16 != 0, fl & 1 != 0, fl & 4 != 0);
    let mut hit = n.ct.find(&t).filter(|(id, _)| n.ct.conns[id].until > now);
    // the same ports again after the end
    if let Some((id, reply)) = hit { if p.proto == TCP && syn && !ack && !reply && matches!(n.ct.conns[&id].tcp, 7 | 8) { n.ct.forget(id); hit = None; } }
    let len = p.d.len() as u64;
    if let Some((id, reply)) = hit {
        let Some(c) = n.ct.conns.get_mut(&id) else { return };
        if reply { c.status |= SEEN_REPLY; }
        if p.proto == TCP {
            if rst { c.tcp = 8; }
            else if fin { c.fins |= 1 << reply as u8; c.tcp = if c.fins == 3 { 6 } else { 4 }; }
            else if syn && ack && reply { c.tcp = 2; }
            else if ack && c.tcp == 6 { c.tcp = 7; }
            else if ack && matches!(c.tcp, 2) && !reply { c.tcp = 3; }
            if c.tcp == 3 && c.status & SEEN_REPLY != 0 { c.status |= ASSURED; }
        } else if c.pkts[0] + c.pkts[1] > 2 && c.status & SEEN_REPLY != 0 { c.status |= ASSURED; }
        c.pkts[reply as usize] += 1; c.bytes[reply as usize] += len;
        c.until = now + lasts(c);
        let new = !reply && c.status & SEEN_REPLY == 0;
        p.ct = Some(Seen { id, reply, state: if new { NEW } else { ESTABLISHED } });
        return;
    }
    if p.proto == TCP && (rst || syn && ack) { p.ct = none(INVALID); return; }
    if n.ct.keys.contains_key(&t) { n.ct.expire(); }
    let id = n.ct.add(t, if p.proto != TCP { 0 } else if syn { 1 } else { 3 }, 0);
    if let Some(c) = n.ct.conns.get_mut(&id) { c.pkts[0] = 1; c.bytes[0] = len; }
    p.ct = Some(Seen { id, reply: false, state: if id == 0 { INVALID } else { NEW } });
}

/// Choose (for a new connection) and do the translation at `hook`.
fn translate(n: &mut NetState, hook: usize, p: &mut Pkt, fx: &mut Vec<super::nft::Effect>) -> bool {
    let Some(s) = p.ct.filter(|s| s.id != 0) else { return true };
    let src = hook == IN || hook == POST;
    let Some(c) = n.ct.conns.get(&s.id) else { return true };
    if s.state == NEW && !s.reply && c.status & if src { SRC_DONE } else { DST_DONE } == 0 {
        if !super::nft::nat(n, hook, p, fx) { return false; }
        super::nat::choose(n, hook, p, s.id);
        // two inside may use the same port to the same place
        setup(n, s.id, src, &Range::default());
    }
    apply(n, src, p, s);
    true
}

fn apply(n: &NetState, src: bool, p: &mut Pkt, s: Seen) {
    let Some(c) = n.ct.conns.get(&s.id) else { return };
    if c.status & if src != s.reply { SRC_NAT } else { DST_NAT } == 0 { return; }
    let to = if s.reply { c.orig } else { c.reply }.back();
    if s.state != RELATED {
        let (ip, port) = if src { (to.src, to.sport) } else { (to.dst, to.dport) };
        return turn(&mut p.d, p.l4, p.proto, src, &ip, port, true);
    }
    // the packet inside went the other way
    let Some((at, l4, proto)) = inner(p) else { return };
    let other = to.back();
    let (ip, port) = if src { (other.dst, other.dport) } else { (other.src, other.sport) };
    turn(&mut p.d[at..], l4 - at, proto, !src, &ip, port, false);
    let ip = if src { to.src } else { to.dst };
    turn(&mut p.d, p.l4, 0, src, &ip, 0, false);
    let l4 = p.l4;
    p.d[l4 + 2..l4 + 4].fill(0);
    let c = if p.v6 { super::pseudo_checksum(&p.src(), &p.dst(), ICMP6, &p.d[l4..]) } else { checksum(&p.d[l4..]) };
    p.d[l4 + 2..l4 + 4].copy_from_slice(&c.to_be_bytes());
}

/// Undo what was done to a packet on its way here: for an answer to who sent it.
pub fn as_sent(n: &NetState, p: &Pkt) -> Vec<u8> {
    let mut d = p.d.clone();
    let Some(s) = p.ct.filter(|s| s.id != 0 && s.state != RELATED) else { return d };
    let Some(c) = n.ct.conns.get(&s.id) else { return d };
    let t = if s.reply { c.reply } else { c.orig };
    turn(&mut d, p.l4, p.proto, true, &t.src, t.sport, true);
    turn(&mut d, p.l4, p.proto, false, &t.dst, t.dport, true);
    d
}

/// Everything there is to do at `hook`. False: the packet goes no further.
pub fn run(n: &mut NetState, hook: usize, p: &mut Pkt) -> bool {
    let steps = n.nft.steps(p.v6, hook);
    let mut fx = Vec::new();
    let mut ok = true;
    for st in steps.iter() {
        ok = match st {
            Step::Track => { track(n, p); true }
            Step::Nat => translate(n, hook, p, &mut fx),
            Step::Chain(t, c) => super::nft::chain(n, hook, p, *t, *c, &mut fx) != Verdict::DROP,
        };
        if !ok { break; }
    }
    if let Some(s) = p.ct.filter(|s| s.id != 0) {
        match n.ct.conns.get_mut(&s.id) {
            Some(c) if ok && matches!(hook, IN | POST) => c.status |= CONFIRMED,
            // it never was
            Some(c) if !ok && c.status & CONFIRMED == 0 => {
                super::nft::effects(n, p, core::mem::take(&mut fx));
                n.ct.forget(s.id);
            }
            _ => {}
        }
    }
    if !fx.is_empty() { super::nft::effects(n, p, fx); }
    ok
}

/// Does anything look at packets?
pub fn active(n: &NetState) -> bool { n.nft.active() || n.nat.rules() || !n.ct.conns.is_empty() }

/// The user and group whose program sent this (0xffff_ffff: not known).
pub fn owner(n: &NetState, p: &Pkt) -> Option<(u32, u32)> {
    let (l, r) = (p.port(false)?, p.port(true)?);
    let (src, dst) = (p.src(), p.dst());
    let id = if p.proto == TCP { n.tcp.conn(&(l, r, src, dst)) } else { None };
    let s = match id { Some(id) => n.sockets.get(&id)?, None => n.dgrams.iter().filter_map(|i| n.sockets.get(i)).find(|s| s.local.port == l && p.proto == UDP)? };
    Some((s.uid, s.gid))
}

// ------------------------------------------------------- what is shown

pub fn proto_name(p: u8) -> &'static str { match p { TCP => "tcp", UDP => "udp", ICMP => "icmp", ICMP6 => "icmpv6", 132 => "sctp", 33 => "dccp", 47 => "gre", 50 => "esp", _ => "unknown" } }
pub fn show(a: &IpAddr) -> String { match a { IpAddr::V4(v) => super::addr::fmt4(v), IpAddr::V6(v) => { let mut s = String::new(); for (i, c) in v.chunks(2).enumerate() { let _ = write!(s, "{}{:02x}{:02x}", if i > 0 { ":" } else { "" }, c[0], c[1]); } s } } }

/// /proc/net/nf_conntrack
pub fn text(n: &NetState) -> String {
    let now = now_ms();
    let mut s = String::new();
    for c in n.ct.conns.values().filter(|c| c.until > now) {
        let v6 = c.orig.src.is_v6();
        let _ = write!(s, "{:<8} {} {:<8} {} {} ", if v6 { "ipv6" } else { "ipv4" }, if v6 { 10 } else { 2 }, proto_name(c.orig.proto), c.orig.proto, (c.until - now) / 1000);
        if c.orig.proto == TCP { let _ = write!(s, "{} ", ["NONE", "SYN_SENT", "SYN_RECV", "ESTABLISHED", "FIN_WAIT", "CLOSE_WAIT", "LAST_ACK", "TIME_WAIT", "CLOSE"].get(c.tcp as usize).unwrap_or(&"NONE")); }
        for (i, t) in [c.orig, c.reply].iter().enumerate() {
            let _ = write!(s, "src={} dst={} ", show(&t.src), show(&t.dst));
            match t.proto { ICMP | ICMP6 => { let _ = write!(s, "type={} code=0 id={} ", match (t.proto, i) { (ICMP, 0) => 8, (ICMP, _) => 0, (_, 0) => 128, _ => 129 }, t.sport.max(t.dport)); } _ => { let _ = write!(s, "sport={} dport={} ", t.sport, t.dport); } }
            let _ = write!(s, "packets={} bytes={} ", c.pkts[i], c.bytes[i]);
            if i == 0 && c.status & SEEN_REPLY == 0 { s.push_str("[UNREPLIED] "); }
        }
        if c.status & ASSURED != 0 { s.push_str("[ASSURED] "); }
        let _ = writeln!(s, "mark={} use=1", c.mark);
    }
    s
}

/// SO_ORIGINAL_DST: where a connection of this socket was going before a rule sent it here.
pub fn original(n: &NetState, local: (IpAddr, u16), remote: (IpAddr, u16)) -> Option<(IpAddr, u16)> {
    let t = Tuple { proto: TCP, src: local.0, sport: local.1, dst: remote.0, dport: remote.1 };
    let (id, _) = n.ct.find(&t)?;
    let c = n.ct.conns.get(&id)?;
    Some((c.orig.dst, c.orig.dport))
}

pub fn is_lo(n: &NetState, idx: u32) -> bool { n.ifp(idx).is_some_and(|i| i.kind == IfKind::Loopback) }
