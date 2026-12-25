//! The matches and targets of iptables, as iptables-nft sends them: a name, a
//! number for the form, and a C structure. Their layout is the interface.
use super::eval::{clamp, kind_of, log, masquerade, random, redirect, room};
use super::*;
use crate::net::addr::IpAddr;
use crate::net::ct::{Pkt, Range, Seen};

/// (is it a target, name, the newest form known here)
const KNOWN: [(bool, &str, u32); 34] = [
    (false, "conntrack", 3), (false, "state", 0), (false, "addrtype", 1), (false, "comment", 0), (false, "multiport", 1), (false, "mark", 1), (false, "connmark", 1),
    (false, "iprange", 1), (false, "limit", 0), (false, "tcp", 0), (false, "udp", 0), (false, "icmp", 0), (false, "icmp6", 0), (false, "owner", 1), (false, "pkttype", 0),
    (false, "statistic", 0), (false, "length", 0), (false, "ttl", 0), (false, "hl", 0), (false, "tcpmss", 0), (false, "recent", 1), (false, "tos", 1), (false, "dscp", 0), (false, "rpfilter", 0),
    (true, "MASQUERADE", 0), (true, "DNAT", 2), (true, "SNAT", 2), (true, "REDIRECT", 0), (true, "REJECT", 0), (true, "LOG", 0), (true, "MARK", 2), (true, "CONNMARK", 1), (true, "TCPMSS", 0), (true, "CT", 2),
];
const MORE: [(bool, &str, u32); 2] = [(true, "NETMAP", 0), (true, "CHECKSUM", 0)];

pub fn newest(target: bool, name: &str) -> Option<u32> { KNOWN.iter().chain(&MORE).find(|k| k.0 == target && k.1 == name).map(|k| k.2) }

pub struct Ext { name: &'static str, rev: u32, d: Vec<u8>, v6: bool, limit: Option<Limit>, count: AtomicU64 }

/// Who was seen last and when, by the name of the list (`recent`).
static RECENT: spin::Mutex<BTreeMap<String, BTreeMap<IpAddr, Vec<u64>>>> = spin::Mutex::new(BTreeMap::new());

impl Ext {
    pub fn new(target: bool, name: &str, rev: u32, d: &[u8], v6: bool) -> Result<Ext, i64> {
        let k = KNOWN.iter().chain(&MORE).find(|k| k.0 == target && k.1 == name).ok_or(ENOENT)?;
        if rev > k.2 { return Err(ENOENT); }
        let mut e = Ext { name: k.1, rev, d: d.to_vec(), v6, limit: None, count: 0.into() };
        // one packet costs `avg` ten-thousandths of a second
        if k.1 == "limit" { let avg = e.u32(0).max(1) as u64; e.limit = Some(Limit::new(10_000, avg, e.u32(4) as u64, false, false)); }
        Ok(e)
    }
    fn u8(&self, at: usize) -> u8 { self.d.get(at).copied().unwrap_or(0) }
    fn u16(&self, at: usize) -> u16 { self.u8(at) as u16 | (self.u8(at + 1) as u16) << 8 }
    fn be16(&self, at: usize) -> u16 { self.u16(at).swap_bytes() }
    fn u32(&self, at: usize) -> u32 { self.u16(at) as u32 | (self.u16(at + 2) as u32) << 16 }
    fn addr(&self, at: usize, v6: bool) -> IpAddr { let mut b = [0u8; 16]; for (i, x) in b.iter_mut().enumerate() { *x = self.u8(at + i); } if v6 { IpAddr::V6(b) } else { IpAddr::V4(b[..4].try_into().unwrap()) } }
    fn word(&self, at: usize, len: usize) -> String { let d = self.d.get(at..(at + len).min(self.d.len())).unwrap_or(&[]); String::from_utf8_lossy(d.split(|c| *c == 0).next().unwrap_or(&[])).into_owned() }

    /// Does it translate the source, the destination?
    pub fn nat(&self) -> (bool, bool) { match self.name { "MASQUERADE" | "SNAT" => (true, false), "DNAT" | "REDIRECT" => (false, true), _ => (false, false) } }

    pub fn matches(&self, n: &NetState, p: &Pkt, hook: usize) -> bool {
        let conn = p.ct.and_then(|s| n.ct.conns.get(&s.id));
        let state = p.ct.map_or(ct::UNTRACKED, |s| s.state);
        match self.name {
            "comment" => true,
            // the bits are those of nftables, but for `untracked`
            "state" => self.u32(0) & (state & 15 | if state == ct::UNTRACKED { 1 << 6 } else { 0 }) != 0,
            "conntrack" => self.conntrack(p, conn, state),
            "addrtype" => {
                let (src, dst) = (self.u16(0) as u32, self.u16(2) as u32);
                let (not_s, not_d, only) = if self.rev == 0 { (self.u32(4) != 0, self.u32(8) != 0, 0) } else { let f = self.u32(4); (f & 1 != 0, f & 2 != 0, if f & 4 != 0 { p.iif } else if f & 8 != 0 { p.oif } else { 0 }) };
                (src == 0 || (1 << kind_of(n, &p.src(), only) & src != 0) != not_s) && (dst == 0 || (1 << kind_of(n, &p.dst(), only) & dst != 0) != not_d)
            }
            "multiport" => {
                let (Some(s), Some(d)) = (p.port(false), p.port(true)) else { return false };
                let (fl, count) = (self.u8(0), (self.u8(1) as usize).min(15));
                let hit = |q: u16| { let mut i = 0; while i < count { let a = self.u16(2 + i * 2); if self.rev == 1 && self.u8(32 + i) != 0 { i += 1; if a <= q && q <= self.u16(2 + i * 2) { return true; } } else if a == q { return true; } i += 1; } false };
                (fl != 1 && hit(s) || fl != 0 && hit(d)) != (self.rev == 1 && self.u8(47) != 0)
            }
            "mark" => (p.mark & self.u32(4) == self.u32(0)) != (self.u8(8) != 0),
            "connmark" => conn.is_some_and(|c| (c.mark & self.u32(4) == self.u32(0)) != (self.u8(8) != 0)),
            "iprange" => {
                let f = self.u8(64);
                let inside = |a: IpAddr, at: usize| self.addr(at, p.v6) <= a && a <= self.addr(at + 16, p.v6);
                (f & 1 == 0 || inside(p.src(), 0) != (f & 16 != 0)) && (f & 2 == 0 || inside(p.dst(), 32) != (f & 32 != 0))
            }
            "limit" => self.limit.as_ref().is_some_and(|l| l.ok(p.d.len())),
            "tcp" => {
                if p.proto != ct::TCP { return false; }
                let (Some(s), Some(d), Some(f)) = (p.port(false), p.port(true), p.d.get(p.l4 + 13)) else { return false };
                let inv = self.u8(11);
                (self.u16(0) <= s && s <= self.u16(2)) != (inv & 1 != 0) && (self.u16(4) <= d && d <= self.u16(6)) != (inv & 2 != 0) && (f & self.u8(9) == self.u8(10)) != (inv & 4 != 0)
                    && (self.u8(8) == 0 || super::eval::has_option(p, self.u8(8)) != (inv & 8 != 0))
            }
            "udp" => {
                if p.proto != ct::UDP { return false; }
                let (Some(s), Some(d)) = (p.port(false), p.port(true)) else { return false };
                let inv = self.u8(8);
                (self.u16(0) <= s && s <= self.u16(2)) != (inv & 1 != 0) && (self.u16(4) <= d && d <= self.u16(6)) != (inv & 2 != 0)
            }
            "icmp" | "icmp6" => {
                let Some(m) = p.d.get(p.l4..p.l4 + 2).filter(|_| p.proto == if self.name == "icmp" { ct::ICMP } else { ct::ICMP6 }) else { return false };
                ((self.u8(0) == 255 && self.name == "icmp") || m[0] == self.u8(0) && self.u8(1) <= m[1] && m[1] <= self.u8(2)) != (self.u8(3) & 1 != 0)
            }
            "owner" => {
                let Some((uid, gid)) = ct::owner(n, p).filter(|_| matches!(hook, ct::OUT | ct::POST)) else { return self.u8(16) & self.u8(17) & 4 != 0 };
                let (m, inv) = (self.u8(16), self.u8(17));
                (m & 1 == 0 || (self.u32(0) <= uid && uid <= self.u32(4)) != (inv & 1 != 0)) && (m & 2 == 0 || (self.u32(8) <= gid && gid <= self.u32(12)) != (inv & 2 != 0)) && (m & 4 == 0 || inv & 4 == 0)
            }
            "pkttype" => (match kind_of(n, &p.dst(), 0) { 3 => 1, 5 => 2, _ => 0 } == self.u32(0)) != (self.u32(4) != 0),
            "statistic" => {
                let hit = if self.u16(0) == 0 { random() >> 1 < self.u32(4) } else { let every = self.u32(4) as u64 + 1; self.count.fetch_add(1, Relaxed) % every == self.u32(8) as u64 };
                hit != (self.u16(2) & 1 != 0)
            }
            "length" => (self.u16(0) as usize <= p.d.len() && p.d.len() <= self.u16(2) as usize) != (self.u8(4) != 0),
            "ttl" | "hl" => { let t = if p.v6 { p.d[7] } else { p.d[8] }; let w = self.u8(1); match self.u8(0) { 0 => t == w, 1 => t != w, 2 => t < w, _ => t > w } }
            "tos" => { let t = tos(p); (t & self.u8(0) == self.u8(1)) != (self.u8(2) != 0) }
            "dscp" => (tos(p) >> 2 == self.u8(0)) != (self.u8(1) != 0),
            "tcpmss" => match super::eval::mss(p) { Some(m) => (self.u16(0) <= m && m <= self.u16(2)) != (self.u8(4) != 0), None => self.u8(4) != 0 },
            // does an answer go out where this came in? (flags: loose 1, invert 8)
            "rpfilter" => { let f = self.u8(0); let ok = match p.src() { IpAddr::V4(a) => crate::net::ip::route(n, &a, 0).map(|r| r.0), IpAddr::V6(a) => crate::net::ip6::route(n, &a, 0).map(|r| r.0) }.is_ok_and(|o| f & 1 != 0 || o == p.iif || ct::is_lo(n, p.iif)); ok != (f & 8 != 0) }
            "recent" => self.recent(p),
            _ => false,
        }
    }

    fn conntrack(&self, p: &Pkt, conn: Option<&ct::Conn>, state: u32) -> bool {
        // four addresses with masks; then expiry, protocol, ports, flags, state and status
        let (flags, inv) = (self.u16(146), self.u16(148));
        let (states, statuses) = if self.rev == 1 { (self.u8(150) as u32, self.u8(151) as u32) } else { (self.u16(150) as u32, self.u16(152) as u32) };
        if flags & 1 != 0 {
            let mut now = if state == ct::UNTRACKED { 1 << 8 } else { state };
            if let Some(c) = conn { if c.status & ct::SRC_NAT != 0 { now |= 1 << 6; } if c.status & ct::DST_NAT != 0 { now |= 1 << 7; } }
            if (now & states != 0) == (inv & 1 != 0) { return false; }
        }
        if flags & !1 == 0 { return true; }
        // (what is of no connection is only asked for its state)
        let Some(c) = conn else { return flags & 1 != 0 };
        let seen = p.ct.map_or(false, |s| s.reply);
        if flags & 1 << 12 != 0 && seen == (inv & 1 << 12 != 0) { return false; }
        if flags & 2 != 0 && (c.orig.proto as u16 == self.u16(136)) == (inv & 2 != 0) { return false; }
        for (i, a) in [c.orig.src, c.orig.dst, c.reply.src, c.reply.dst].iter().enumerate() {
            let bit = 4u16 << i;
            if flags & bit == 0 { continue; }
            let b: Vec<u8> = match a { IpAddr::V4(v) => v.to_vec(), IpAddr::V6(v) => v.to_vec() };
            let hit = b.iter().enumerate().all(|(k, x)| x & self.u8(i * 32 + 16 + k) == self.u8(i * 32 + k));
            if hit == (inv & bit != 0) { return false; }
        }
        for (i, q) in [c.orig.sport, c.orig.dport, c.reply.sport, c.reply.dport].iter().enumerate() {
            let bit = 1u16 << (8 + i);
            if flags & bit == 0 { continue; }
            let hit = if self.rev == 3 { self.u16(138 + i * 2) <= *q && *q <= self.u16(154 + i * 2).max(self.u16(138 + i * 2)) } else { self.be16(138 + i * 2) == *q };
            if hit == (inv & bit != 0) { return false; }
        }
        if flags & 1 << 6 != 0 && (c.status & statuses != 0 || statuses == 0 && c.status & 7 == 0) == (inv & 1 << 6 != 0) { return false; }
        if flags & 1 << 7 != 0 { let left = (c.until.saturating_sub(crate::net::now_ms()) / 1000) as u32; if (self.u32(128) <= left && left <= self.u32(132)) == (inv & 1 << 7 != 0) { return false; } }
        true
    }

    /// seconds, how many hits, what to do, inverted, the name (200), source or destination
    fn recent(&self, p: &Pkt) -> bool {
        let (secs, hits, what, inv) = (self.u32(0) as u64, self.u32(4) as usize, self.u8(8), self.u8(9) != 0);
        let who = if self.u8(210) == 0 { p.src() } else { p.dst() };
        let now = crate::net::now_ms();
        let mut all = RECENT.lock();
        let list = all.entry(self.word(10, 200)).or_default();
        // check 1, set 2, update 4, remove 8
        if what & 2 != 0 {
            if list.len() >= 1000 && !list.contains_key(&who) { if let Some(k) = list.iter().min_by_key(|(_, v)| v.last().copied().unwrap_or(0)).map(|(k, _)| *k) { list.remove(&k); } }
            let v = list.entry(who).or_default(); if v.len() >= 32 { v.remove(0); } v.push(now);
            return !inv;
        }
        if what & 8 != 0 { return list.remove(&who).is_some() != inv; }
        let Some(v) = list.get_mut(&who) else { return inv };
        let count = v.iter().filter(|t| secs == 0 || **t + secs * 1000 >= now).count();
        let hit = count >= hits.max(1);
        if what & 4 != 0 && hit != inv { if v.len() >= 32 { v.remove(0); } v.push(now); }
        hit != inv
    }

    /// `None`: go on with the next rule.
    pub fn act(&self, n: &mut NetState, p: &mut Pkt, hook: usize, fx: &mut Vec<Effect>) -> Option<i32> {
        let id = p.ct.map_or(0, |s| s.id);
        match self.name {
            "MASQUERADE" => { let r = self.range(p.v6, true); Some(if masquerade(n, p, r.port, r.flags) { Verdict::ACCEPT } else { Verdict::DROP }) }
            "REDIRECT" => { let r = self.range(p.v6, true); Some(if redirect(n, p, hook, r.port, r.flags) { Verdict::ACCEPT } else { Verdict::DROP }) }
            "SNAT" | "DNAT" => { let r = self.range(p.v6, false); if id != 0 { ct::setup(n, id, self.name == "SNAT", &r); } Some(Verdict::ACCEPT) }
            "NETMAP" => { let r = self.range(p.v6, false); if id != 0 { ct::setup(n, id, matches!(hook, ct::POST | ct::IN), &Range { flags: r.flags | ct::NETMAP, ..r }); } Some(Verdict::ACCEPT) }
            "REJECT" => {
                let w = self.u32(0);
                let reset = if p.v6 { w == 6 } else { w == 7 };
                if !matches!((p.v6, w), (_, 4)) || p.v6 { fx.push(if p.v6 { Effect::Reject { reset, code: 0, v6code: match w { 0 => 0, 1 => 1, 2 => 2, 3 => 3, 7 => 5, 8 => 6, _ => 4 } } } else { Effect::Reject { reset, code: match w { 0 => 0, 1 => 1, 2 => 2, 5 => 9, 6 => 10, 8 => 13, _ => 3 }, v6code: 0 } }); }
                Some(Verdict::DROP)
            }
            "LOG" => { log(n, p, &self.word(2, 30)); None }
            "MARK" => { p.mark = p.mark & !self.u32(4) ^ self.u32(0); None }
            "CONNMARK" => {
                let (mark, cmask, nmask) = (self.u32(0), self.u32(4), self.u32(8));
                if let Some(c) = n.ct.conns.get_mut(&id) { match self.u8(12) { 0 => c.mark = c.mark & !cmask ^ mark, 1 => c.mark = c.mark & !cmask ^ (p.mark & nmask), _ => p.mark = p.mark & !nmask ^ (c.mark & cmask) } }
                None
            }
            // (0xffff: what fits on the way)
            "TCPMSS" => { let m = self.u16(0); let m = if m == 0xffff { room(n, p) } else { m }; if p.proto == ct::TCP { clamp(p, m); } None }
            "CT" => { if self.u16(0) & 1 != 0 && p.ct.is_none() { p.ct = Some(Seen { id: 0, reply: false, state: ct::UNTRACKED }); } None }
            _ => None,
        }
    }

    /// Of iptables the older form is a list with one range, addresses of 4 bytes; ip6tables has 16.
    fn range(&self, v6: bool, own_addr: bool) -> Range {
        let old = !v6 && self.rev == 0;
        let (flags, a, b, lo, hi, base) = if old { (self.u32(4), self.addr(8, false), self.addr(12, false), self.be16(16), self.be16(18), 0) } else { (self.u32(0), self.addr(4, v6), self.addr(20, v6), self.be16(36), self.be16(38), if self.rev == 2 { self.be16(40) } else { 0 }) };
        Range { ip: (flags & 1 != 0 && !own_addr).then_some((a, b)), port: (flags & 2 != 0).then_some((lo, hi)), base, flags: flags & !3 }
    }
}

fn tos(p: &Pkt) -> u8 { if p.v6 { p.d[0] << 4 | p.d[1] >> 4 } else { p.d[1] } }
