//! Running the rules on a packet.
use super::*;
use crate::net::addr::IpAddr;
use crate::net::ct::{Pkt, Range, Seen};
use crate::net::iface::IfKind;
use crate::net::{ip, ip6, IpAddr as Ip};

/// What can be asked of a packet with `meta`.
pub(super) const META: [u32; 27] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 19, 20, 21, 22, 23, 24, 26, 27, 30, 31];

/// What a rule wants done when all are through: the rules themselves are in
/// use while they run.
pub enum Effect {
    /// type and code as in the `reject` expression, those of ICMP given
    Reject { reset: bool, code: u8, v6code: u8 },
    Elem { table: (u8, String), set: String, key: Vec<u8>, elem: Option<ElemBox> },
}
pub struct ElemBox(Elem);

enum Flow { Next, Stop, End(i32), Go(i32, String) }

struct Env<'a> { n: &'a mut NetState, p: &'a mut Pkt, hook: usize, r: [u8; 64], fx: &'a mut Vec<Effect> }

/// Does it make sense where it is?
pub(super) fn allowed(family: u8, base: Option<(&str, u32)>, exprs: &[Expr]) -> Result<(), i64> {
    for e in exprs {
        let (src, dst) = match &e.op {
            Op::Nat { src, v6, .. } => { if family != 1 && (family == 10) != *v6 { return Err(EOPNOTSUPP); } (*src, !*src) }
            Op::Masq { .. } => (true, false), Op::Redir { .. } => (false, true),
            Op::Target(t) => t.nat(),
            _ => continue,
        };
        // (of another chain it is not known from where it is jumped to)
        let Some((ty, hook)) = base else { continue };
        if src || dst { if ty != "nat" || src && !matches!(hook as usize, ct::POST | ct::IN) || dst && !matches!(hook as usize, ct::PRE | ct::OUT) { return Err(if matches!(e.op, Op::Target(_)) { EINVAL } else { EOPNOTSUPP }); } }
    }
    Ok(())
}

/// The base chain `c` of table `t`.
pub fn chain(n: &mut NetState, hook: usize, p: &mut Pkt, t: usize, c: usize, fx: &mut Vec<Effect>) -> i32 {
    let Some(table) = n.nft.tables.get(t).cloned() else { return Verdict::ACCEPT };
    let Some(b) = table.chains.get(c).and_then(|c| c.base.as_ref()) else { return Verdict::ACCEPT };
    let mut e = Env { n, p, hook, r: [0; 64], fx };
    match walk(&table, c, &mut e, 0) {
        v @ (Verdict::ACCEPT | Verdict::DROP) => v,
        _ => { if let Some(k) = &b.counters { k.pkts.fetch_add(1, Relaxed); k.bytes.fetch_add(e.p.d.len() as u64, Relaxed); } b.policy }
    }
}

/// The chains that choose addresses, for the first packet of a connection.
pub fn nat(n: &mut NetState, hook: usize, p: &mut Pkt, fx: &mut Vec<Effect>) -> bool {
    let steps = n.nft.nats[p.v6 as usize][hook].clone();
    for s in steps.iter() {
        let Step::Chain(t, c) = s else { continue };
        if chain(n, hook, p, *t, *c, fx) == Verdict::DROP { return false; }
        // the first one that decides
        if let Some(c) = p.ct.and_then(|s| n.ct.conns.get(&s.id)) { if c.status & if matches!(hook, ct::IN | ct::POST) { 128 } else { 256 } != 0 { break; } }
    }
    true
}

fn walk(t: &Table, c: usize, e: &mut Env, deep: usize) -> i32 {
    if deep > 16 { return Verdict::DROP; }
    'rules: for r in t.chains[c].rules.iter() {
        for x in &r.exprs {
            match step(t, x, e) {
                Flow::Next => {}
                Flow::Stop => continue 'rules,
                Flow::End(v) => { if e.p.trace { crate::klog!("nft trace: {} {} rule {}: {}", t.name, t.chains[c].name, r.handle, match v { 0 => "drop", 1 => "accept", _ => "return" }); } match v { Verdict::CONTINUE | Verdict::BREAK => continue 'rules, v => return v } }
                Flow::Go(kind, to) => {
                    if e.p.trace { crate::klog!("nft trace: {} {} rule {}: to {}", t.name, t.chains[c].name, r.handle, to); }
                    let Some(to) = t.chain(&to) else { continue 'rules };
                    match walk(t, to, e, deep + 1) {
                        v @ (Verdict::ACCEPT | Verdict::DROP) => return v,
                        _ if kind == Verdict::GOTO => return Verdict::RETURN,
                        _ => continue 'rules,
                    }
                }
            }
        }
    }
    Verdict::RETURN
}

fn load<'a>(e: &'a Env, at: usize, len: usize) -> &'a [u8] { &e.r[at..at + len] }
/// The rest of the last register is cleared.
fn store(e: &mut Env, at: usize, v: &[u8]) { let end = (at + ((v.len() + 3) & !3)).min(64); e.r[at..end].fill(0); e.r[at..at + v.len()].copy_from_slice(v); }
fn is(b: bool) -> Flow { if b { Flow::Next } else { Flow::Stop } }

fn base(p: &Pkt, b: u32) -> Option<usize> {
    match b {
        1 => Some(0),
        2 => Some(p.l4),
        3 => match p.proto { ct::TCP => Some(p.l4 + (*p.d.get(p.l4 + 12)? >> 4) as usize * 4), ct::UDP => Some(p.l4 + 8), _ => None },
        _ => None,
    }
}

fn go(d: &Data) -> Flow { match d { Data::Verdict(c @ (Verdict::JUMP | Verdict::GOTO), to) => Flow::Go(*c, to.clone()), Data::Verdict(c, _) => Flow::End(*c), _ => Flow::Next } }

pub(super) fn name16(s: &str) -> [u8; 16] { let mut b = [0u8; 16]; let l = s.len().min(15); b[..l].copy_from_slice(&s.as_bytes()[..l]); b }
pub(super) fn ifname<'a>(n: &'a NetState, idx: u32) -> &'a str { n.ifp(idx).map_or("", |i| if i.kind == IfKind::Loopback { "lo" } else { &i.name }) }

/// What kind of address it is (the numbers of RTN_): unicast 1, local 2, broadcast 3, multicast 5, no route 7.
pub(super) fn kind_of(n: &NetState, a: &IpAddr, only: u32) -> u32 {
    let own = if only != 0 { n.ifp(only).is_some_and(|i| i.has_addr(a)) } else { n.is_local(a) || a.is_loopback() };
    if own { return 2; }
    if a.is_multicast() { return 5; }
    match a {
        Ip::V4(v) => if *v == [255; 4] || n.ifs.iter().any(|i| n.is_bcast4(i.index, v)) { 3 } else if ip::route(n, v, 0).is_ok() { 1 } else { 7 },
        Ip::V6(v) => if ip6::route(n, v, 0).is_ok() { 1 } else { 7 },
    }
}

fn hash(d: &[u8], seed: u32) -> u32 { let mut h = 0x811c_9dc5u32 ^ seed.wrapping_mul(0x9e37_79b1); for b in d { h = (h ^ *b as u32).wrapping_mul(0x0100_0193); } h ^= h >> 15; h = h.wrapping_mul(0x85eb_ca6b); h ^ h >> 13 }
pub(super) fn random() -> u32 { let mut r = [0u8; 4]; crate::fs::file::random_bytes(&mut r); u32::from_le_bytes(r) }

/// Look for a TCP option: where it begins, and how long it is.
fn tcp_option(p: &Pkt, kind: u8) -> Option<(usize, usize)> {
    if p.proto != ct::TCP { return None; }
    let end = (p.l4 + (*p.d.get(p.l4 + 12)? >> 4) as usize * 4).min(p.d.len());
    let mut at = p.l4 + 20;
    while at < end {
        let k = p.d[at];
        if k == 0 { return None; }
        let len = if k == 1 { 1 } else { *p.d.get(at + 1)? as usize };
        if len < 1 || k != 1 && len < 2 || at + len > end { return None; }
        if k == kind { return Some((at, len)); }
        at += len;
    }
    None
}

pub(super) fn has_option(p: &Pkt, kind: u8) -> bool { tcp_option(p, kind).is_some() }
pub(super) fn mss(p: &Pkt) -> Option<u16> { tcp_option(p, 2).filter(|o| o.1 == 4).map(|(at, _)| u16::from_be_bytes([p.d[at + 2], p.d[at + 3]])) }

/// The largest segment may be no larger than this (it is never made larger).
pub(super) fn clamp(p: &mut Pkt, most: u16) {
    if p.d.get(p.l4 + 13).is_none_or(|f| f & 2 == 0) { return; }
    let Some((at, 4)) = tcp_option(p, 2) else { return };
    let was = [p.d[at + 2], p.d[at + 3]];
    if u16::from_be_bytes(was) <= most { return; }
    let l4 = p.l4;
    p.d[at + 2..at + 4].copy_from_slice(&most.to_be_bytes());
    // (the sum goes by pairs from the beginning of the header)
    if (at - l4) % 2 == 0 { ct::fix(&mut p.d, l4 + 16, &was, &most.to_be_bytes()); } else { let (o, n) = ([p.d[at + 1], was[0], was[1], 0], [p.d[at + 1], p.d[at + 2], p.d[at + 3], 0]); ct::fix(&mut p.d, l4 + 16, &o, &n); }
}

/// What fits a segment on the way this packet goes.
pub(super) fn room(n: &NetState, p: &Pkt) -> u16 {
    let mtu = |i: u32| n.ifp(i).map_or(1500, |i| i.mtu);
    let back = match p.src() { Ip::V4(a) => ip::route(n, &a, 0).map(|r| r.0), Ip::V6(a) => ip6::route(n, &a, 0).map(|r| r.0) }.map_or(1500, mtu);
    (mtu(p.oif).min(back).min(65535) - if p.v6 { 60 } else { 40 }) as u16
}

/// `a` of what is at the registers, by the family of the packet
fn at_reg(e: &Env, at: usize, v6: bool) -> IpAddr { if v6 { Ip::V6(load(e, at, 16).try_into().unwrap()) } else { Ip::V4(load(e, at, 4).try_into().unwrap()) } }

/// The address this host has where the packet leaves or came in.
pub(super) fn own(n: &NetState, idx: u32, to: &IpAddr) -> Option<IpAddr> {
    let i = n.ifp(idx)?;
    match to {
        Ip::V4(d) => { let hop = ip::route(n, d, 0).ok().filter(|r| r.0 == idx).map_or(*d, |r| r.1); i.v4.iter().find(|a| crate::net::addr::match4(&a.addr, &hop, a.prefix)).or(i.v4.first()).map(|a| Ip::V4(a.addr)) }
        Ip::V6(d) => i.source6(d).map(Ip::V6),
    }
}

pub fn masquerade(n: &mut NetState, p: &Pkt, port: Option<(u16, u16)>, flags: u32) -> bool {
    let Some(id) = p.ct.map(|s| s.id).filter(|i| *i != 0) else { return true };
    let Some(a) = own(n, p.oif, &p.dst()) else { return false };
    ct::setup(n, id, true, &Range { ip: Some((a, a)), port, flags, base: 0 });
    true
}
pub(super) fn redirect(n: &mut NetState, p: &Pkt, hook: usize, port: Option<(u16, u16)>, flags: u32) -> bool {
    let Some(id) = p.ct.map(|s| s.id).filter(|i| *i != 0) else { return true };
    let a = if hook == ct::OUT { if p.v6 { Ip::V6(crate::net::addr::LOOPBACK6) } else { Ip::V4([127, 0, 0, 1]) } } else { match own(n, p.iif, &p.src()) { Some(a) => a, None => return false } };
    ct::setup(n, id, false, &Range { ip: Some((a, a)), port, flags, base: 0 });
    true
}

pub(super) fn log(e_n: &NetState, p: &Pkt, prefix: &str) {
    use core::fmt::Write;
    let mut s = String::new();
    let _ = write!(s, "{}IN={} OUT={} SRC={} DST={} LEN={}", prefix, ifname(e_n, p.iif), ifname(e_n, p.oif), ct::show(&p.src()), ct::show(&p.dst()), p.d.len());
    if !p.v6 { let _ = write!(s, " TOS=0x{:02X} TTL={} ID={}{}", p.d[1], p.d[8], u16::from_be_bytes([p.d[4], p.d[5]]), if p.d[6] & 0x40 != 0 { " DF" } else { "" }); } else { let _ = write!(s, " HOPLIMIT={}", p.d[7]); }
    let _ = write!(s, " PROTO={}", match p.proto { 1 => "ICMP", 6 => "TCP", 17 => "UDP", 58 => "ICMPv6", _ => "" });
    if !matches!(p.proto, 1 | 6 | 17 | 58) { let _ = write!(s, "{}", p.proto); }
    if let (Some(a), Some(b)) = (p.port(false), p.port(true)) { let _ = write!(s, " SPT={} DPT={}", a, b); }
    if let (ct::TCP, Some(f)) = (p.proto, p.d.get(p.l4 + 13)) { for (b, w) in [(32, "URG"), (16, "ACK"), (8, "PSH"), (4, "RST"), (2, "SYN"), (1, "FIN")] { if f & b != 0 { let _ = write!(s, " {}", w); } } }
    if let (1 | 58, Some(t)) = (p.proto, p.d.get(p.l4..p.l4 + 2)) { let _ = write!(s, " TYPE={} CODE={}", t[0], t[1]); }
    if p.mark != 0 { let _ = write!(s, " MARK=0x{:x}", p.mark); }
    crate::klog!("{}", s);
}

fn obj(op: &Op, e: &mut Env) -> Flow {
    match op {
        Op::Counter(c) => { c.pkts.fetch_add(1, Relaxed); c.bytes.fetch_add(e.p.d.len() as u64, Relaxed); Flow::Next }
        Op::Limit(l) => is(l.ok(e.p.d.len())),
        Op::Quota { max, over, used } => { let u = used.fetch_add(e.p.d.len() as u64, Relaxed) + e.p.d.len() as u64; is((u > *max) == *over) }
        Op::Connlimit { max, over } => { let me = e.p.ct.and_then(|s| e.n.ct.conns.get(&s.id)).map(|c| c.orig.src); let now = e.n.ct.conns.values().filter(|c| Some(c.orig.src) == me && c.tcp != 7 && c.tcp != 8).count() as u32; is((now > *max) == *over) }
        Op::Last(t) => { t.store(crate::net::now_ms().max(1), Relaxed); Flow::Next }
        _ => Flow::Next,
    }
}

fn step(t: &Table, x: &Expr, e: &mut Env) -> Flow {
    match &x.op {
        Op::Payload { base: b, off, len, reg } => {
            let Some(at) = base(e.p, *b).map(|a| a + off) else { return Flow::Stop };
            let mut v = [0u8; 64];
            let Some(x) = e.p.d.get(at..at + len) else { return Flow::Stop };
            v[..*len].copy_from_slice(x);
            store(e, *reg, &v[..*len]);
            Flow::Next
        }
        Op::PayloadSet { base: b, off, len, reg, sum, pseudo } => {
            let Some(b0) = base(e.p, *b) else { return Flow::Stop };
            let at = b0 + off;
            if e.p.d.len() < at + len { return Flow::Stop; }
            let mut new = [0u8; 64];
            new[..*len].copy_from_slice(load(e, *reg, *len));
            let new = &new[..*len];
            // whole pairs, as the sums go
            let (a, z) = (at - (at - b0) % 2, at + len + (at + len - b0) % 2);
            let old = e.p.d[a..z.min(e.p.d.len())].to_vec();
            e.p.d[at..at + len].copy_from_slice(new);
            let now = e.p.d[a..z.min(e.p.d.len())].to_vec();
            let (l4, proto) = (e.p.l4, e.p.proto);
            if *pseudo && *b == 1 { if let Some(s) = ct::sum_at(&e.p.d, l4, proto) { ct::fix(&mut e.p.d, s, &old, &now); } }
            if let Some(s) = sum { let s = b0 + s; if *b == 1 { ct::header_sum(&mut e.p.d); } else if e.p.d.len() >= s + 2 && !(proto == ct::UDP && e.p.d[s..s + 2] == [0, 0]) { ct::fix(&mut e.p.d, s, &old, &now); } }
            Flow::Next
        }
        Op::Cmp { reg, op, data } => { let o = load(e, *reg, data.len()).cmp(&data[..]); is(match op { 0 => o.is_eq(), 1 => o.is_ne(), 2 => o.is_lt(), 3 => o.is_le(), 4 => o.is_gt(), _ => o.is_ge() }) }
        Op::Range { reg, not, from, to } => { let v = load(e, *reg, from.len()); is((v >= &from[..] && v <= &to[..]) != *not) }
        Op::Bitwise { from, second, to, len, op, mask, xor } => {
            let mut v = [0u8; 64];
            v[..*len].copy_from_slice(load(e, *from, *len));
            match op {
                0 => for i in 0..*len { v[i] = v[i] & mask[i] ^ xor[i]; },
                1 | 2 => {
                    let by = u32::from_le_bytes(mask[..4].try_into().unwrap());
                    let words = len.div_ceil(4);
                    let mut carry = 0u32;
                    for k in 0..words {
                        let i = if *op == 1 { words - 1 - k } else { k } * 4;
                        let w = u32::from_le_bytes(v[i..i + 4].try_into().unwrap());
                        let r = if by == 0 { w } else if *op == 1 { w << by | carry } else { carry | w >> by };
                        carry = if by == 0 { 0 } else if *op == 1 { w >> (32 - by) } else { w << (32 - by) };
                        v[i..i + 4].copy_from_slice(&r.to_le_bytes());
                    }
                }
                _ => { let s = second.unwrap_or(0); for i in 0..*len { let b = e.r[s + i]; v[i] = match op { 3 => v[i] & b, 4 => v[i] | b, _ => v[i] ^ b }; } }
            }
            store(e, *to, &v[..*len]);
            Flow::Next
        }
        Op::Swap { from, to, len, size } => {
            let mut v = [0u8; 64];
            v[..*len].copy_from_slice(load(e, *from, *len));
            for c in v[..*len].chunks_mut(*size) { c.reverse(); }
            store(e, *to, &v[..*len]);
            Flow::Next
        }
        Op::Put { reg, data } => { store(e, *reg, data); Flow::Next }
        Op::Go(c, to) => if to.is_empty() { Flow::End(*c) } else { Flow::Go(*c, to.clone()) },
        Op::Lookup { set, reg, to, map, not } => {
            let Some(s) = t.set(set).map(|i| &t.sets[i]) else { return Flow::Stop };
            let hit = s.get(load(e, *reg, s.key_len));
            if hit.is_some() == *not { return Flow::Stop; }
            let Some(h) = hit else { return Flow::Next };
            for x in &h.exprs { if let Flow::Stop = obj(&x.op, e) { return Flow::Stop; } }
            if !*map { return Flow::Next; }
            match (&h.data, to) { (Some(Data::Value(v)), Some(r)) => { store(e, *r, v); Flow::Next } (Some(d), None) => go(d), _ => Flow::Stop }
        }
        Op::Dynset { set, op, key, data, timeout, not, exprs } => {
            let Some(s) = t.set(set).map(|i| &t.sets[i]) else { return Flow::Stop };
            let k = load(e, *key, s.key_len).to_vec();
            let table = (t.family, t.name.clone());
            let old = s.elems.get(&k).and_then(|x| x.start.as_ref()).filter(|x| x.live());
            if *op == 2 { if old.is_some() { e.fx.push(Effect::Elem { table, set: set.clone(), key: k, elem: None }); } return is(!*not); }
            let time = if *timeout != 0 { *timeout } else { s.timeout };
            let until = if time != 0 { crate::net::now_ms() + time } else { 0 };
            let el = match old {
                Some(x) if *op == 0 || time == 0 => { let x = x.exprs.clone(); return is(run_all(&x, e) != *not); }
                Some(x) => Elem { until, timeout: time, ..x.clone() },
                None => {
                    if s.size != 0 && s.elems.len() >= s.size && s.elems.values().filter(|x| x.start.as_ref().is_some_and(|x| x.live())).count() >= s.size { return is(*not); }
                    Elem { data: data.map(|d| Data::Value(load(e, d, s.data_len).to_vec())), obj: None, timeout: time, until, udata: None, exprs: if exprs.is_empty() { &s.exprs } else { exprs }.iter().map(fresh).collect() }
                }
            };
            let x = el.exprs.clone();
            e.fx.push(Effect::Elem { table, set: set.clone(), key: k, elem: Some(ElemBox(el)) });
            is(run_all(&x, e) != *not)
        }
        Op::Meta { key, reg } => meta(e, *key, *reg),
        Op::MetaSet { key, reg } => { let v = u32::from_le_bytes(load(e, *reg, 4).try_into().unwrap()); match key { 3 => e.p.mark = v, 2 => e.p.prio = v, 12 => e.p.trace = v & 0xff != 0, _ => {} } Flow::Next }
        Op::Ct { key, reg, dir } => conn(e, *key, *reg, *dir),
        Op::CtSet { key, reg } => {
            let v: [u8; 16] = { let mut b = [0; 16]; let l = if *key == 13 { 16 } else { 4 }; b[..l].copy_from_slice(load(e, *reg, l)); b };
            if let Some(c) = e.p.ct.and_then(|s| e.n.ct.conns.get_mut(&s.id)) { match key { 3 => c.mark = u32::from_le_bytes(v[..4].try_into().unwrap()), 13 => c.labels |= u128::from_le_bytes(v), _ => {} } }
            Flow::Next
        }
        o @ (Op::Counter(_) | Op::Limit(_) | Op::Quota { .. } | Op::Connlimit { .. } | Op::Last(_)) => obj(o, e),
        Op::Log { prefix, level } => { if *level < 8 { log(e.n, e.p, prefix); } Flow::Next }
        Op::Reject { ty, code } => {
            // icmpx: one code for both families
            let (v4, v6) = match (ty, code) { (2, 0) => (0, 0), (2, 1) => (3, 4), (2, 2) => (1, 3), (2, _) => (13, 1), _ => (*code, *code) };
            if *ty == 1 && e.p.proto != ct::TCP { return Flow::Stop; }
            e.fx.push(Effect::Reject { reset: *ty == 1, code: v4, v6code: v6 });
            Flow::End(Verdict::DROP)
        }
        Op::Nat { src, addr, port, flags, v6 } => {
            if *v6 != e.p.v6 { return Flow::Stop; }
            let Some(id) = e.p.ct.map(|s| s.id).filter(|i| *i != 0) else { return Flow::End(Verdict::ACCEPT) };
            let w = |e: &Env, at: usize| u16::from_be_bytes([e.r[at], e.r[at + 1]]);
            let r = Range { ip: addr.map(|(a, b)| (at_reg(e, a, *v6), at_reg(e, b, *v6))), port: port.map(|(a, b)| (w(e, a), w(e, b))), flags: *flags, base: 0 };
            ct::setup(e.n, id, *src, &r);
            Flow::End(Verdict::ACCEPT)
        }
        Op::Masq { port, flags } => { let r = port.map(|(a, b)| (u16::from_be_bytes([e.r[a], e.r[a + 1]]), u16::from_be_bytes([e.r[b], e.r[b + 1]]))); Flow::End(if masquerade(e.n, e.p, r, *flags) { Verdict::ACCEPT } else { Verdict::DROP }) }
        Op::Redir { port, flags } => { let r = port.map(|(a, b)| (u16::from_be_bytes([e.r[a], e.r[a + 1]]), u16::from_be_bytes([e.r[b], e.r[b + 1]]))); Flow::End(if redirect(e.n, e.p, e.hook, r, *flags) { Verdict::ACCEPT } else { Verdict::DROP }) }
        Op::Exthdr { op, ty, off, len, present, reg, set } => {
            let at = if *op == 1 { tcp_option(e.p, *ty) } else { header6(e.p, *ty) };
            if *present { store(e, *reg, &[at.is_some() as u8]); return Flow::Next; }
            let Some((at, l)) = at else { return Flow::Stop };
            if *set { if *ty == 2 && *off == 2 { let m = u16::from_be_bytes([e.r[*reg], e.r[*reg + 1]]); clamp(e.p, m); } return Flow::Next; }
            if off + len > l { return Flow::Stop; }
            let v = e.p.d[at + off..at + off + len].to_vec();
            store(e, *reg, &v);
            Flow::Next
        }
        Op::Rt { key, reg } => {
            match key {
                3 => { let m = room(e.n, e.p); store(e, *reg, &m.to_le_bytes()); }
                _ => match e.p.dst() {
                    Ip::V4(d) if *key == 1 => { let Ok(r) = ip::route(e.n, &d, 0) else { return Flow::Stop }; store(e, *reg, &r.1); }
                    Ip::V6(d) if *key == 2 => { let Ok(r) = ip6::route(e.n, &d, 0) else { return Flow::Stop }; store(e, *reg, &r.1); }
                    _ => return Flow::Stop,
                },
            }
            Flow::Next
        }
        Op::Fib { result, flags, reg } => {
            let a = if flags & 1 != 0 { e.p.src() } else { e.p.dst() };
            let only = if flags & 8 != 0 { e.p.iif } else if flags & 16 != 0 { e.p.oif } else { 0 };
            if *result == 3 { let k = kind_of(e.n, &a, only); store(e, *reg, &k.to_le_bytes()); return Flow::Next; }
            let out = match a { Ip::V4(v) => ip::route(e.n, &v, 0).map(|r| r.0), Ip::V6(v) => ip6::route(e.n, &v, 0).map(|r| r.0) }.ok().filter(|o| only == 0 || *o == only || e.n.is_local(&a));
            if flags & 32 != 0 { store(e, *reg, &[out.is_some() as u8]); }
            else if *result == 1 { store(e, *reg, &out.unwrap_or(0).to_le_bytes()); }
            else { let w = name16(ifname(e.n, out.unwrap_or(0))); store(e, *reg, &w); }
            Flow::Next
        }
        Op::Hash { reg, to, modulus, seed, offset } => {
            let h = match reg { Some((r, l)) => hash(load(e, *r, *l), *seed), None => { let mut b = [0u8; 40]; let (s, d) = (e.p.src(), e.p.dst()); for (i, a) in [s, d].iter().enumerate() { match a { Ip::V4(v) => b[i * 16..i * 16 + 4].copy_from_slice(v), Ip::V6(v) => b[i * 16..i * 16 + 16].copy_from_slice(v) } } b[32..34].copy_from_slice(&e.p.port(false).unwrap_or(0).to_be_bytes()); b[34..36].copy_from_slice(&e.p.port(true).unwrap_or(0).to_be_bytes()); hash(&b, *seed) } };
            store(e, *to, &(offset + h % modulus).to_le_bytes());
            Flow::Next
        }
        Op::Numgen { to, modulus, offset, next } => { let v = match next { Some(n) => (n.fetch_add(1, Relaxed) % *modulus as u64) as u32, None => random() % modulus }; store(e, *to, &(offset + v).to_le_bytes()); Flow::Next }
        Op::Obj(name) => { let Some(o) = t.objs.iter().find(|o| o.name == *name) else { return Flow::Stop }; obj(&o.expr.op, e) }
        Op::ObjMap { set, reg } => {
            let Some(s) = t.set(set).map(|i| &t.sets[i]) else { return Flow::Stop };
            let Some(o) = s.get(load(e, *reg, s.key_len)).and_then(|x| x.obj.as_ref()).and_then(|n| t.objs.iter().find(|o| o.name == *n)) else { return Flow::Stop };
            obj(&o.expr.op, e)
        }
        Op::Notrack => { if e.p.ct.is_none() { e.p.ct = Some(Seen { id: 0, reply: false, state: ct::UNTRACKED }); } Flow::Next }
        // nobody waits for them
        Op::Queue { bypass } => Flow::End(if *bypass { Verdict::ACCEPT } else { Verdict::DROP }),
        Op::Nothing => Flow::Next,
        Op::Match(m) => is(m.matches(e.n, e.p, e.hook)),
        Op::Target(m) => match m.act(e.n, e.p, e.hook, e.fx) { Some(v) => Flow::End(v), None => Flow::Next },
    }
}

fn run_all(x: &[Expr], e: &mut Env) -> bool { x.iter().all(|x| !matches!(obj(&x.op, e), Flow::Stop)) }

/// An extension header of IPv6.
fn header6(p: &Pkt, kind: u8) -> Option<(usize, usize)> {
    if !p.v6 { return None; }
    let (mut nh, mut at) = (p.d[6], 40);
    while at < p.l4 { let len = (*p.d.get(at + 1)? as usize + 1) * 8; if nh == kind { return Some((at, len)); } nh = p.d[at]; at += len; }
    None
}

fn meta(e: &mut Env, key: u32, reg: usize) -> Flow {
    let dev = |e: &Env, i: u32| e.n.ifp(i).map(|i| match i.kind { IfKind::Loopback => 772u16, IfKind::Tun => 65534, _ => 1 });
    let out = match key {
        0 => e.p.d.len() as u32, 2 => e.p.prio, 3 => e.p.mark,
        1 => { store(e, reg, if e.p.v6 { &[0x86, 0xdd] } else { &[8, 0] }); return Flow::Next; }
        4 | 5 => { let i = if key == 4 { e.p.iif } else { e.p.oif }; if i == 0 { return Flow::Stop; } i }
        6 | 7 => { let i = if key == 6 { e.p.iif } else { e.p.oif }; let w = name16(ifname(e.n, i)); store(e, reg, &w); return Flow::Next; }
        8 | 9 => { let Some(t) = dev(e, if key == 8 { e.p.iif } else { e.p.oif }) else { return Flow::Stop }; store(e, reg, &t.to_le_bytes()); return Flow::Next; }
        10 | 11 => { let Some(o) = ct::owner(e.n, e.p).filter(|_| matches!(e.hook, ct::OUT | ct::POST)) else { return Flow::Stop }; if key == 10 { o.0 } else { o.1 } }
        15 => { store(e, reg, &[if e.p.v6 { 10 } else { 2 }]); return Flow::Next; }
        16 => { let v = e.p.proto; store(e, reg, &[v]); return Flow::Next; }
        19 => { let k = match kind_of(e.n, &e.p.dst(), 0) { 3 => 1, 5 => 2, _ => 0 }; store(e, reg, &[k]); return Flow::Next; }
        20 => crate::arch::smp::this().id as u32,
        24 => random(),
        26 | 27 => { let i = if key == 26 { e.p.iif } else { e.p.oif }; let w = name16(e.n.ifp(i).and_then(|i| i.driver.virt()).unwrap_or("")); store(e, reg, &w); return Flow::Next; }
        30 => { let t = crate::time::now() * 1_000_000_000; store(e, reg, &t.to_le_bytes()); return Flow::Next; }
        31 => { store(e, reg, &[((crate::time::now() / 86400 + 4) % 7) as u8]); return Flow::Next; }
        // class, mark of security, groups of interfaces, control group
        _ => 0,
    };
    store(e, reg, &out.to_le_bytes());
    Flow::Next
}

fn conn(e: &mut Env, key: u32, reg: usize, dir: Option<bool>) -> Flow {
    let s = e.p.ct.unwrap_or(Seen { id: 0, reply: false, state: ct::UNTRACKED });
    if key == 0 { store(e, reg, &s.state.to_le_bytes()); return Flow::Next; }
    let Some(c) = e.n.ct.conns.get(&s.id) else { return Flow::Stop };
    let t = if dir.unwrap_or(false) { c.reply } else { c.orig };
    let addr = |a: IpAddr| match a { Ip::V4(v) => v.to_vec(), Ip::V6(v) => v.to_vec() };
    let sum = |v: [u64; 2]| match dir { Some(d) => v[d as usize], None => v[0] + v[1] };
    let v: Vec<u8> = match key {
        1 => alloc::vec![s.reply as u8],
        2 => c.status.to_le_bytes().to_vec(),
        3 => c.mark.to_le_bytes().to_vec(),
        5 => (c.until.saturating_sub(crate::net::now_ms()) as u32).to_le_bytes().to_vec(),
        7 => alloc::vec![if t.src.is_v6() { 10 } else { 2 }],
        8 => addr(t.src), 9 => addr(t.dst),
        19 | 21 => { if t.src.is_v6() != (key == 21) { return Flow::Stop; } addr(t.src) }
        20 | 22 => { if t.src.is_v6() != (key == 22) { return Flow::Stop; } addr(t.dst) }
        10 => alloc::vec![t.proto],
        11 => t.sport.to_be_bytes().to_vec(), 12 => t.dport.to_be_bytes().to_vec(),
        13 => c.labels.to_le_bytes().to_vec(),
        14 => sum(c.pkts).to_le_bytes().to_vec(), 15 => sum(c.bytes).to_le_bytes().to_vec(),
        16 => (sum(c.bytes) / sum(c.pkts).max(1)).to_le_bytes().to_vec(),
        17 => alloc::vec![0, 0],
        23 => s.id.to_be_bytes().to_vec(),
        _ => return Flow::Stop,
    };
    store(e, reg, &v);
    Flow::Next
}

/// Now that no rule runs.
pub fn effects(n: &mut NetState, p: &Pkt, fx: Vec<Effect>) {
    for f in fx {
        match f {
            Effect::Reject { reset, code, v6code } => {
                if reset { answer_reset(n, p); continue; }
                let d = ct::as_sent(n, p);
                if p.v6 { ip6::refuse(n, p.iif, &d, 1, v6code, 0); } else { ip::refuse(n, p.iif, &d, 3, code, 0); }
            }
            Effect::Elem { table, set, key, elem } => {
                let Some(t) = n.nft.table(table.0, &table.1) else { continue };
                let t = Arc::make_mut(&mut n.nft.tables[t]);
                let Some(i) = t.set(&set) else { continue };
                let s = Arc::make_mut(&mut t.sets[i]);
                let Some(e) = elem else { s.elems.remove(&key); continue };
                if s.size != 0 && s.elems.len() >= s.size { s.elems.retain(|_, x| x.start.as_ref().is_some_and(|x| x.live())); }
                s.elems.entry(key).or_default().start = Some(e.0);
            }
        }
    }
}

/// "There is no such connection", to who sent the packet.
fn answer_reset(n: &mut NetState, p: &Pkt) {
    let d = ct::as_sent(n, p);
    let q = Pkt::new(d, p.iif, None);
    let Some(h) = q.d.get(q.l4..q.l4 + 20) else { return };
    if q.proto != ct::TCP || h[13] & 4 != 0 { return; }
    let (seq, ack) = (u32::from_be_bytes(h[4..8].try_into().unwrap()), u32::from_be_bytes(h[8..12].try_into().unwrap()));
    let len = q.d.len() as u32 - q.l4 as u32 - (h[12] >> 4) as u32 * 4 + (h[13] & 3).count_ones();
    let mut r = [0u8; 20];
    r[..2].copy_from_slice(&h[2..4]); r[2..4].copy_from_slice(&h[..2]);
    if h[13] & 16 != 0 { r[4..8].copy_from_slice(&ack.to_be_bytes()); r[13] = 4; } else { r[8..12].copy_from_slice(&seq.wrapping_add(len).to_be_bytes()); r[13] = 0x14; }
    r[12] = 5 << 4;
    let (from, to) = (q.dst(), q.src());
    let c = crate::net::pseudo_checksum(&from, &to, ct::TCP, &r);
    r[16..18].copy_from_slice(&c.to_be_bytes());
    match (from, to) {
        (Ip::V4(a), Ip::V4(b)) => { let _ = ip::output(n, Some(a), b, ct::TCP, &r, ip::OutOpts { quiet: true, ..Default::default() }); }
        (Ip::V6(a), Ip::V6(b)) => { let _ = ip6::output(n, Some(a), b, ct::TCP, &r, ip6::OutOpts6 { quiet: true, ..Default::default() }); }
        _ => {}
    }
}
