//! Rules for packets, set with nftables (nft, and iptables-nft, which most
//! systems have as iptables): tables of chains of rules, and sets. This file
//! has what there is and the netlink messages that show and change it; `eval`
//! runs the rules, `xt` has the matches and targets of iptables.
//!
//! A batch of messages changes everything or nothing: it works on a copy
//! (whose parts are shared until they change), which then takes the place of
//! the old. Counters and such are shared by both, so they go on.
mod eval;
mod xt;
pub use eval::{chain, effects, masquerade, nat, Effect};

use super::netlink::{attr, find, msg};
use super::{ct, NetState};
use alloc::collections::{BTreeMap, BTreeSet};
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

const EPERM: i64 = -1; const ENOENT: i64 = -2; const EBUSY: i64 = -16; const EEXIST: i64 = -17; const EINVAL: i64 = -22; const ENFILE: i64 = -23;
const ERANGE: i64 = -34; const ELOOP: i64 = -40; const EOPNOTSUPP: i64 = -95; const EPROTONOSUPPORT: i64 = -93;

pub struct Verdict;
impl Verdict { pub const DROP: i32 = 0; pub const ACCEPT: i32 = 1; pub const CONTINUE: i32 = -1; pub const BREAK: i32 = -2; pub const JUMP: i32 = -3; pub const GOTO: i32 = -4; pub const RETURN: i32 = -5; }

#[derive(Clone, Copy)]
pub enum Step { Track, Nat, Chain(usize, usize) }
type Steps = Arc<Vec<Step>>;

#[derive(Clone)]
pub struct Nft { tables: Vec<Arc<Table>>, gen: u32, by: (u32, String), handle: u64, chains: usize, steps: [[Steps; 5]; 2], nats: [[Steps; 5]; 2] }

#[derive(Clone)]
struct Table { name: String, family: u8, handle: u64, last: u64, flags: u32, udata: Option<Vec<u8>>, chains: Vec<Arc<Chain>>, sets: Vec<Arc<Set>>, objs: Vec<Arc<Obj>>, cidx: BTreeMap<String, usize>, sidx: BTreeMap<String, usize>, dirty: bool }

#[derive(Clone)]
struct Base { ty: String, hook: u32, prio: i32, policy: i32, counters: Option<Arc<Count>> }
#[derive(Clone)]
struct Chain { name: String, handle: u64, id: u32, flags: u32, base: Option<Base>, udata: Option<Vec<u8>>, rules: Vec<Arc<Rule>> }
struct Rule { handle: u64, id: u32, exprs: Vec<Expr>, compat: Option<Vec<u8>>, udata: Option<Vec<u8>> }
struct Obj { name: String, handle: u64, ty: u32, expr: Expr, udata: Option<Vec<u8>> }

#[derive(Default)]
pub struct Count { pkts: AtomicU64, bytes: AtomicU64 }

/// An expression as it was sent, and what it is.
#[derive(Clone)]
struct Expr { name: String, raw: Vec<u8>, op: Op }

#[derive(Clone)]
enum Data { Value(Vec<u8>), Verdict(i32, String) }

/// How many in how long; `over`: true when there are more.
struct Limit { rate: u64, unit: u64, burst: u64, bytes: bool, over: bool, state: spin::Mutex<(u64, u64)> }

#[derive(Clone)]
enum Op {
    Payload { base: u32, off: usize, len: usize, reg: usize },
    PayloadSet { base: u32, off: usize, len: usize, reg: usize, sum: Option<usize>, pseudo: bool },
    Cmp { reg: usize, op: u32, data: Vec<u8> },
    Range { reg: usize, not: bool, from: Vec<u8>, to: Vec<u8> },
    Bitwise { from: usize, second: Option<usize>, to: usize, len: usize, op: u32, mask: Vec<u8>, xor: Vec<u8> },
    Swap { from: usize, to: usize, len: usize, size: usize },
    Put { reg: usize, data: Vec<u8> },
    Go(i32, String),
    Lookup { set: String, reg: usize, to: Option<usize>, map: bool, not: bool },
    Dynset { set: String, op: u32, key: usize, data: Option<usize>, timeout: u64, not: bool, exprs: Vec<Expr> },
    Meta { key: u32, reg: usize }, MetaSet { key: u32, reg: usize },
    Ct { key: u32, reg: usize, dir: Option<bool> }, CtSet { key: u32, reg: usize },
    Counter(Arc<Count>), Limit(Arc<Limit>), Quota { max: u64, over: bool, used: Arc<AtomicU64> }, Connlimit { max: u32, over: bool }, Last(Arc<AtomicU64>),
    Log { prefix: String, level: u32 },
    Reject { ty: u32, code: u8 },
    Nat { src: bool, addr: Option<(usize, usize)>, port: Option<(usize, usize)>, flags: u32, v6: bool }, Masq { port: Option<(usize, usize)>, flags: u32 }, Redir { port: Option<(usize, usize)>, flags: u32 },
    Exthdr { op: u32, ty: u8, off: usize, len: usize, present: bool, reg: usize, set: bool },
    Rt { key: u32, reg: usize }, Fib { result: u32, flags: u32, reg: usize },
    Hash { reg: Option<(usize, usize)>, to: usize, modulus: u32, seed: u32, offset: u32 }, Numgen { to: usize, modulus: u32, offset: u32, next: Option<Arc<AtomicU64>> },
    Obj(String), ObjMap { set: String, reg: usize },
    Notrack, Queue { bypass: bool }, Nothing,
    Match(Arc<xt::Ext>), Target(Arc<xt::Ext>),
}

#[derive(Clone)]
struct Set {
    name: String, handle: u64, id: u32, flags: u32, key_type: u32, key_len: usize, data_type: u32, data_len: usize, obj: u32, policy: Option<u32>,
    desc: Option<Vec<u8>>, size: usize, fields: Vec<usize>, timeout: u64, gc: u32, udata: Option<Vec<u8>>, exprs: Vec<Expr>,
    elems: BTreeMap<Vec<u8>, Slot>, ranges: Vec<(Vec<u8>, Vec<u8>, Elem)>, all: Option<Elem>,
}
/// Of a set of intervals: one begins here, another ends just before.
#[derive(Clone, Default)]
struct Slot { start: Option<Elem>, end: Option<Elem> }
#[derive(Clone)]
struct Elem { data: Option<Data>, obj: Option<String>, timeout: u64, until: u64, udata: Option<Vec<u8>>, exprs: Vec<Expr> }

const ANONYMOUS: u32 = 1; const INTERVAL: u32 = 4; const MAP: u32 = 8; const OBJECT: u32 = 64;
const BASE: u32 = 1; const BINDING: u32 = 4;

impl Elem { fn live(&self) -> bool { self.until == 0 || self.until > super::now_ms() } }

impl Set {
    fn get(&self, key: &[u8]) -> Option<&Elem> {
        let hit = if !self.ranges.is_empty() {
            let inside = |a: &[u8], b: &[u8]| { let mut at = 0; let whole = [key.len()]; let f = if self.fields.is_empty() { &whole[..] } else { &self.fields[..] };
                f.iter().all(|l| { let r = at..(at + l).min(key.len()); at += (l + 3) & !3; a[r.clone()] <= key[r.clone()] && key[r.clone()] <= b[r] }) };
            self.ranges.iter().find(|(a, b, e)| a.len() == key.len() && b.len() == key.len() && e.live() && inside(a, b)).map(|r| &r.2)
        } else { None };
        let hit = hit.or_else(|| if self.flags & INTERVAL != 0 && self.fields.is_empty() {
            self.elems.range::<[u8], _>((core::ops::Bound::Unbounded, core::ops::Bound::Included(key))).next_back().and_then(|(_, s)| s.start.as_ref())
        } else { self.elems.get(key).and_then(|s| s.start.as_ref()) });
        hit.filter(|e| e.live()).or(self.all.as_ref().filter(|e| e.live()))
    }
    fn len(&self) -> usize { self.elems.values().filter(|s| s.start.is_some()).count() + self.ranges.len() }
}

// ----------------------------------------------------------------- numbers

fn be32(v: &[u8]) -> Option<u32> { v.get(..4).map(|b| u32::from_be_bytes(b.try_into().unwrap())) }
fn num(d: &[u8], ty: u16) -> Option<u32> { find(d, ty).and_then(be32) }
fn num64(d: &[u8], ty: u16) -> Option<u64> { find(d, ty).and_then(|v| v.get(..8)).map(|b| u64::from_be_bytes(b.try_into().unwrap())) }
fn text(d: &[u8], ty: u16) -> Option<String> { find(d, ty).map(|v| String::from_utf8_lossy(v.split(|c| *c == 0).next().unwrap_or(&[])).into_owned()) }
fn copy(d: &[u8], ty: u16) -> Option<Vec<u8>> { find(d, ty).map(|v| v.to_vec()) }
fn put32(v: &mut Vec<u8>, ty: u16, x: u32) { attr(v, ty, &x.to_be_bytes()); }
fn put64(v: &mut Vec<u8>, ty: u16, x: u64) { attr(v, ty, &x.to_be_bytes()); }
fn puts(v: &mut Vec<u8>, ty: u16, s: &str) { let mut b = s.as_bytes().to_vec(); b.push(0); attr(v, ty, &b); }

/// Every attribute, as (type, contents).
fn each(d: &[u8]) -> Vec<(u16, &[u8])> {
    let (mut at, mut v) = (0, Vec::new());
    while at + 4 <= d.len() {
        let len = u16::from_le_bytes([d[at], d[at + 1]]) as usize;
        if len < 4 || at + len > d.len() { break; }
        v.push((u16::from_le_bytes([d[at + 2], d[at + 3]]) & 0x3fff, &d[at + 4..at + len]));
        at += (len + 3) & !3;
    }
    v
}

/// The same attributes with that of type `ty` replaced, and without `not`.
fn swap(d: &[u8], ty: u16, new: &[u8], not: u16) -> Vec<u8> {
    let mut v = Vec::new();
    for (t, x) in each(d) { if t == not { continue; } attr(&mut v, t, if t == ty { new } else { x }); }
    v
}

/// The place of a register among the 64 bytes there are.
fn reg(d: &[u8], ty: u16, len: usize) -> Result<usize, i64> {
    let at = match num(d, ty).ok_or(EINVAL)? { r @ 1..=4 => (r as usize - 1) * 16, r @ 8..=23 => (r as usize - 8) * 4, _ => return Err(EINVAL) };
    if len > 64 || at + len > 64 { return Err(ERANGE); }
    Ok(at)
}

// ------------------------------------------------------------- expressions

fn value(d: &[u8]) -> Result<Vec<u8>, i64> { find(d, 1).filter(|v| !v.is_empty() && v.len() <= 64).map(|v| v.to_vec()).ok_or(EINVAL) }

impl Table {
    fn chain(&self, name: &str) -> Option<usize> { if self.dirty { self.chains.iter().position(|c| c.name == name) } else { self.cidx.get(name).copied() } }
    fn set(&self, name: &str) -> Option<usize> { if self.dirty { self.sets.iter().position(|c| c.name == name) } else { self.sidx.get(name).copied() } }
    /// A set by its name, or by the number it has in this batch.
    fn set_of(&self, name: Option<String>, id: Option<u32>) -> Result<&Arc<Set>, i64> {
        if let Some(i) = name.as_ref().and_then(|n| self.set(n)) { return Ok(&self.sets[i]); }
        id.filter(|i| *i != 0).and_then(|i| self.sets.iter().rev().find(|s| s.id == i)).ok_or(ENOENT)
    }

    fn data(&self, d: &[u8]) -> Result<Data, i64> {
        let Some(v) = find(d, 2) else { return Ok(Data::Value(value(d)?)) };
        let code = num(v, 1).ok_or(EINVAL)? as i32;
        let to = match code {
            Verdict::JUMP | Verdict::GOTO => {
                let c = match (text(v, 2), num(v, 3)) { (Some(n), _) => self.chain(&n), (None, Some(id)) => self.chains.iter().rposition(|c| c.id == id && id != 0), _ => return Err(EINVAL) }.ok_or(ENOENT)?;
                if self.chains[c].base.is_some() { return Err(EOPNOTSUPP); }
                self.chains[c].name.clone()
            }
            Verdict::DROP | Verdict::ACCEPT | Verdict::CONTINUE | Verdict::BREAK | Verdict::RETURN => String::new(),
            _ => return Err(EINVAL),
        };
        Ok(Data::Verdict(code, to))
    }

    fn expr(&self, e: &[u8], v6: bool) -> Result<Expr, i64> {
        let name = text(e, 1).ok_or(EINVAL)?;
        let d = find(e, 2).unwrap_or(&[]);
        let mut raw = d.to_vec();
        let pair = |a: u16, b: u16, len: usize| -> Result<Option<(usize, usize)>, i64> {
            if find(d, a).is_none() { return Ok(None); }
            let lo = reg(d, a, len)?;
            Ok(Some((lo, if find(d, b).is_some() { reg(d, b, len)? } else { lo })))
        };
        let n = |ty| num(d, ty);
        let op = match name.as_str() {
            "payload" => {
                let (base, off, len) = (n(2).ok_or(EINVAL)?, n(3).ok_or(EINVAL)? as usize, n(4).ok_or(EINVAL)? as usize);
                // (what is before the IP header is not kept)
                if base == 0 || base > 3 { return Err(EOPNOTSUPP); }
                if len == 0 || off > 65535 { return Err(EINVAL); }
                if find(d, 5).is_some() { Op::PayloadSet { base, off, len, reg: reg(d, 5, len)?, sum: (n(6) == Some(1)).then(|| n(7).unwrap_or(0) as usize), pseudo: n(8).unwrap_or(0) & 1 != 0 } }
                else { Op::Payload { base, off, len, reg: reg(d, 1, len)? } }
            }
            "cmp" => { let data = value(find(d, 3).ok_or(EINVAL)?)?; Op::Cmp { reg: reg(d, 1, data.len())?, op: n(2).filter(|o| *o < 6).ok_or(EINVAL)?, data } }
            "range" => { let (from, to) = (value(find(d, 3).ok_or(EINVAL)?)?, value(find(d, 4).ok_or(EINVAL)?)?); if from.len() != to.len() { return Err(EINVAL); } Op::Range { reg: reg(d, 1, from.len())?, not: n(2) == Some(1), from, to } }
            "bitwise" => {
                let (len, op) = (n(3).ok_or(EINVAL)? as usize, n(6).unwrap_or(0));
                let val = |ty| find(d, ty).map_or(Err(EINVAL), value);
                let second = if find(d, 8).is_some() { Some(reg(d, 8, len)?) } else { None };
                let (mask, xor) = match op { 0 => (val(4)?, val(5)?), 1 | 2 => (val(7)?, Vec::new()), 3..=5 => (Vec::new(), Vec::new()), _ => return Err(EOPNOTSUPP) };
                if op == 0 && (mask.len() != len || xor.len() != len) || matches!(op, 1 | 2) && (mask.len() != 4 || mask[0] > 31) || op > 2 && second.is_none() { return Err(EINVAL); }
                Op::Bitwise { from: reg(d, 1, len)?, second, to: reg(d, 2, len)?, len, op, mask, xor }
            }
            "byteorder" => { let (len, size) = (n(4).ok_or(EINVAL)? as usize, n(5).ok_or(EINVAL)? as usize); if !matches!(size, 2 | 4 | 8) { return Err(EINVAL); } Op::Swap { from: reg(d, 1, len)?, to: reg(d, 2, len)?, len, size } }
            "immediate" => {
                let x = self.data(find(d, 2).ok_or(EINVAL)?)?;
                match x {
                    Data::Value(v) => Op::Put { reg: reg(d, 1, v.len())?, data: v },
                    Data::Verdict(c, to) => {
                        if n(1) != Some(0) { return Err(EINVAL); }
                        // (a chain known by its number has a name by now)
                        raw = Vec::new(); put32(&mut raw, 1, 0); let mut x = Vec::new(); show_data(&mut x, &Data::Verdict(c, to.clone())); attr(&mut raw, 2, &x);
                        Op::Go(c, to)
                    }
                }
            }
            "lookup" => {
                let s = self.set_of(text(d, 1), n(4))?;
                let mut z = s.name.as_bytes().to_vec(); z.push(0);
                raw = swap(d, 1, &z, 4);
                let to = if find(d, 3).is_some() { if s.flags & MAP == 0 { return Err(EINVAL); } if n(3) == Some(0) { None } else { Some(reg(d, 3, s.data_len)?) } } else { None };
                Op::Lookup { set: s.name.clone(), reg: reg(d, 2, s.key_len)?, to, map: find(d, 3).is_some(), not: n(5).unwrap_or(0) & 1 != 0 }
            }
            "dynset" => {
                let s = self.set_of(text(d, 1), n(2))?;
                let mut z = s.name.as_bytes().to_vec(); z.push(0);
                raw = swap(d, 1, &z, 2);
                let mut exprs = Vec::new();
                if let Some(x) = find(d, 7) { exprs.push(self.expr(x, v6)?); }
                if let Some(x) = find(d, 10) { for (_, x) in each(x) { exprs.push(self.expr(x, v6)?); } }
                let data = if find(d, 5).is_some() { Some(reg(d, 5, s.data_len)?) } else { None };
                Op::Dynset { set: s.name.clone(), op: n(3).ok_or(EINVAL)?, key: reg(d, 4, s.key_len)?, data, timeout: num64(d, 6).unwrap_or(0), not: n(9).unwrap_or(0) & 1 != 0, exprs }
            }
            "meta" => { let key = n(2).ok_or(EINVAL)?; if find(d, 3).is_some() { if !matches!(key, 2 | 3 | 12 | 19) { return Err(EOPNOTSUPP); } Op::MetaSet { key, reg: reg(d, 3, 4)? } } else { if !eval::META.contains(&key) { return Err(EOPNOTSUPP); } Op::Meta { key, reg: reg(d, 1, if matches!(key, 6 | 7 | 26 | 27) { 16 } else { 4 })? } } }
            "ct" => {
                let key = n(2).ok_or(EINVAL)?;
                if find(d, 4).is_some() { if !matches!(key, 3 | 13 | 17 | 18) { return Err(EOPNOTSUPP); } Op::CtSet { key, reg: reg(d, 4, if key == 13 { 16 } else { 4 })? } }
                else { if key > 23 || matches!(key, 4 | 6) { return Err(EOPNOTSUPP); } Op::Ct { key, reg: reg(d, 1, match key { 8 | 9 | 13 | 21 | 22 => 16, 14..=16 => 8, _ => 4 })?, dir: find(d, 3).and_then(|v| v.first()).map(|d| *d != 0) } }
            }
            "counter" => Op::Counter(Arc::new(Count { bytes: num64(d, 1).unwrap_or(0).into(), pkts: num64(d, 2).unwrap_or(0).into() })),
            "limit" => {
                let (rate, unit, bytes) = (num64(d, 1).unwrap_or(0), num64(d, 2).unwrap_or(0), n(4) == Some(1));
                if rate == 0 || unit == 0 || unit > 1 << 32 { return Err(EINVAL); }
                Op::Limit(Arc::new(Limit::new(rate, unit, n(3).unwrap_or(0) as u64, bytes, n(5).unwrap_or(0) & 1 != 0)))
            }
            "quota" => Op::Quota { max: num64(d, 1).ok_or(EINVAL)?, over: n(2).unwrap_or(0) & 1 != 0, used: Arc::new(num64(d, 4).unwrap_or(0).into()) },
            "connlimit" => Op::Connlimit { max: n(1).ok_or(EINVAL)?, over: n(2).unwrap_or(0) & 1 != 0 },
            "last" => Op::Last(Arc::new(0.into())),
            "log" => {
                if find(d, 1).is_some() && n(5).is_none() && find(d, 1).is_some_and(|g| g.len() == 2) { Op::Log { prefix: text(d, 2).unwrap_or_default(), level: 7 } }
                else { Op::Log { prefix: text(d, 2).unwrap_or_default(), level: n(5).unwrap_or(4) } }
            }
            "reject" => Op::Reject { ty: n(1).filter(|t| *t < 3).ok_or(EINVAL)?, code: find(d, 2).and_then(|v| v.first()).copied().unwrap_or(0) },
            "nat" => {
                let fam = n(2).ok_or(EINVAL)?;
                let len = match fam { 2 => 4, 10 => 16, _ => return Err(EOPNOTSUPP) };
                Op::Nat { src: match n(1) { Some(0) => true, Some(1) => false, _ => return Err(EINVAL) }, addr: pair(3, 4, len)?, port: pair(5, 6, 2)?, flags: n(7).unwrap_or(0), v6: fam == 10 }
            }
            "masq" => Op::Masq { flags: n(1).unwrap_or(0), port: pair(2, 3, 2)? },
            "redir" => Op::Redir { port: pair(1, 2, 2)?, flags: n(3).unwrap_or(0) },
            "exthdr" => {
                let (op, off, len) = (n(6).unwrap_or(0), n(3).ok_or(EINVAL)? as usize, n(4).ok_or(EINVAL)? as usize);
                if op > 1 { return Err(EOPNOTSUPP); }
                let set = find(d, 7).is_some();
                if set && (op != 1 || len != 2) || len == 0 && !set { return Err(EOPNOTSUPP); }
                Op::Exthdr { op, ty: find(d, 2).and_then(|v| v.first()).copied().ok_or(EINVAL)?, off, len, present: n(5).unwrap_or(0) & 1 != 0, reg: reg(d, if set { 7 } else { 1 }, len)?, set }
            }
            "rt" => { let key = n(2).ok_or(EINVAL)?; if !matches!(key, 1..=3) { return Err(EOPNOTSUPP); } Op::Rt { key, reg: reg(d, 1, if key == 2 { 16 } else { 4 })? } }
            "fib" => { let (result, flags) = (n(2).ok_or(EINVAL)?, n(3).ok_or(EINVAL)?); if !(1..=3).contains(&result) || (flags & 1 != 0) == (flags & 2 != 0) { return Err(EINVAL); } Op::Fib { result, flags, reg: reg(d, 1, if result == 2 { 16 } else { 4 })? } }
            "hash" => {
                let len = n(3).unwrap_or(0) as usize;
                Op::Hash { reg: if n(7).unwrap_or(0) == 0 { Some((reg(d, 1, len)?, len)) } else { None }, to: reg(d, 2, 4)?, modulus: n(4).filter(|m| *m > 0).ok_or(ERANGE)?, seed: n(5).unwrap_or(0), offset: n(6).unwrap_or(0) }
            }
            "numgen" => Op::Numgen { to: reg(d, 1, 4)?, modulus: n(2).filter(|m| *m > 0).ok_or(ERANGE)?, offset: n(4).unwrap_or(0), next: match n(3) { Some(0) => Some(Arc::new(0.into())), Some(1) => None, _ => return Err(EINVAL) } },
            "objref" => match text(d, 2) {
                Some(o) => { if !self.objs.iter().any(|x| x.name == o && Some(x.ty) == n(1)) { return Err(ENOENT); } Op::Obj(o) }
                None => {
                    let s = self.set_of(text(d, 4), n(5))?;
                    if s.flags & OBJECT == 0 { return Err(EINVAL); }
                    let mut z = s.name.as_bytes().to_vec(); z.push(0);
                    raw = swap(d, 4, &z, 5);
                    Op::ObjMap { set: s.name.clone(), reg: reg(d, 3, s.key_len)? }
                }
            },
            "notrack" => Op::Notrack,
            "queue" => Op::Queue { bypass: find(d, 3).is_some_and(|v| v.len() >= 2 && v[1] & 1 != 0) },
            // (a faster way past the rules: they are always gone through here)
            "flow_offload" => return Err(EOPNOTSUPP),
            "match" => Op::Match(Arc::new(xt::Ext::new(false, &text(d, 1).ok_or(EINVAL)?, n(2).unwrap_or(0), find(d, 3).unwrap_or(&[]), v6)?)),
            "target" => Op::Target(Arc::new(xt::Ext::new(true, &text(d, 1).ok_or(EINVAL)?, n(2).unwrap_or(0), find(d, 3).unwrap_or(&[]), v6)?)),
            _ => return Err(ENOENT),
        };
        Ok(Expr { name, raw, op })
    }

    fn exprs(&self, list: &[u8]) -> Result<Vec<Expr>, i64> {
        let mut v: Vec<Expr> = Vec::new();
        for (_, e) in each(list) {
            if v.len() >= 128 { return Err(-75); }
            let mut e = self.expr(e, self.family == 10)?;
            // rules made for Linux call the loopback `lo`; so does `meta iifname` here
            if let (Op::Cmp { reg: r, data, .. }, Some(Op::Meta { key: 6 | 7, reg: m })) = (&mut e.op, v.last().map(|e| &e.op)) { if r == m && data.starts_with(b"lo0\0") { data[2] = 0; } }
            v.push(e);
        }
        Ok(v)
    }

    fn touch(&mut self) { self.dirty = true; }
    fn handle(&mut self) -> u64 { self.last += 1; self.last }

    /// Which chains and sets something refers to.
    /// How many rules and elements go to this chain.
    fn jumps(&self, name: &str) -> usize {
        self.chains.iter().flat_map(|c| c.rules.iter()).flat_map(|r| r.exprs.iter()).filter(|e| matches!(&e.op, Op::Go(_, to) if to == name)).count()
            + self.sets.iter().filter(|s| s.flags & MAP != 0).flat_map(|s| s.elems.values().filter_map(|x| x.start.as_ref()).chain(s.ranges.iter().map(|r| &r.2)).chain(s.all.as_ref())).filter(|e| matches!(&e.data, Some(Data::Verdict(_, to)) if to == name)).count()
    }
    fn refs(&self) -> (BTreeSet<&str>, BTreeSet<&str>) {
        let (mut c, mut s) = (BTreeSet::new(), BTreeSet::new());
        for r in self.chains.iter().flat_map(|c| c.rules.iter()) {
            for e in &r.exprs { match &e.op {
                Op::Go(_, to) if !to.is_empty() => { c.insert(to.as_str()); }
                Op::Lookup { set, .. } | Op::Dynset { set, .. } | Op::ObjMap { set, .. } => { s.insert(set.as_str()); }
                _ => {}
            } }
        }
        for e in self.sets.iter().filter(|s| s.flags & MAP != 0).flat_map(|s| s.elems.values().filter_map(|x| x.start.as_ref()).chain(s.ranges.iter().map(|r| &r.2)).chain(s.all.as_ref())) {
            if let Some(Data::Verdict(_, to)) = &e.data { if !to.is_empty() { c.insert(to.as_str()); } }
        }
        (c, s)
    }

    /// Do the chains lead back to where one was?
    fn loops(&self) -> bool {
        fn go(t: &Table, i: usize, seen: &mut Vec<u8>, deep: usize) -> bool {
            if deep > 16 || seen[i] == 1 { return true; }
            if seen[i] == 2 { return false; }
            seen[i] = 1;
            for r in &t.chains[i].rules { for e in &r.exprs {
                let to: Vec<&String> = match &e.op {
                    Op::Go(_, to) if !to.is_empty() => alloc::vec![to],
                    Op::Lookup { set, map: true, .. } => t.set(set).map_or(Vec::new(), |s| { let s = &t.sets[s]; s.elems.values().filter_map(|x| x.start.as_ref()).chain(s.ranges.iter().map(|r| &r.2)).chain(s.all.as_ref()).filter_map(|e| match &e.data { Some(Data::Verdict(_, to)) if !to.is_empty() => Some(to), _ => None }).collect() }),
                    _ => continue,
                };
                for to in to { if t.chain(to).is_some_and(|c| go(t, c, seen, deep + 1)) { return true; } }
            } }
            seen[i] = 2;
            false
        }
        let mut seen = alloc::vec![0u8; self.chains.len()];
        (0..self.chains.len()).any(|i| self.chains[i].base.is_some() && go(self, i, &mut seen, 0))
    }
}

impl Limit {
    fn new(rate: u64, unit: u64, burst: u64, bytes: bool, over: bool) -> Limit { let l = Limit { rate, unit, burst: if burst == 0 && !bytes { 5 } else { burst }, bytes, over, state: spin::Mutex::new((0, crate::arch::pit::uptime_us())) }; l.state.lock().0 = l.most(); l }
    /// (in microseconds)
    fn most(&self) -> u64 { let n = if self.bytes { self.rate + self.burst } else { self.burst }; ((self.unit as u128 * 1_000_000 * n as u128) / self.rate as u128) as u64 }
    /// Is this packet among those the rule is for?
    fn ok(&self, len: usize) -> bool {
        let cost = (self.unit as u128 * 1_000_000 * if self.bytes { len as u128 } else { 1 } / self.rate as u128) as u64;
        let now = crate::arch::pit::uptime_us();
        let mut s = self.state.lock();
        let have = (s.0 + now.saturating_sub(s.1)).min(self.most());
        s.1 = now;
        if have >= cost { s.0 = have - cost; !self.over } else { s.0 = have; self.over }
    }
}

/// A copy for another element: with what it counts from zero.
fn fresh(e: &Expr) -> Expr {
    let op = match &e.op {
        Op::Counter(_) => Op::Counter(Arc::new(Count::default())),
        Op::Limit(l) => Op::Limit(Arc::new(Limit::new(l.rate, l.unit, l.burst, l.bytes, l.over))),
        Op::Quota { max, over, .. } => Op::Quota { max: *max, over: *over, used: Arc::new(0.into()) },
        Op::Last(_) => Op::Last(Arc::new(0.into())),
        o => o.clone(),
    };
    Expr { name: e.name.clone(), raw: e.raw.clone(), op }
}

// ------------------------------------------------------------- what is shown

fn show_data(b: &mut Vec<u8>, d: &Data) {
    match d {
        Data::Value(v) => attr(b, 1, v),
        Data::Verdict(c, to) => { let mut x = Vec::new(); put32(&mut x, 1, *c as u32); if !to.is_empty() { puts(&mut x, 2, to); } attr(b, 2, &x); }
    }
}

fn show_expr(e: &Expr, reset: bool) -> Vec<u8> {
    let mut b = Vec::new();
    puts(&mut b, 1, &e.name);
    let read = |a: &AtomicU64| if reset { a.swap(0, Relaxed) } else { a.load(Relaxed) };
    let raw = match &e.op {
        Op::Counter(c) => { let mut d = Vec::new(); put64(&mut d, 1, read(&c.bytes)); put64(&mut d, 2, read(&c.pkts)); d }
        Op::Quota { max, over, used } => { let mut d = Vec::new(); put64(&mut d, 1, *max); let u = read(used); put64(&mut d, 4, u.min(*max)); put32(&mut d, 2, *over as u32 | if u >= *max { 2 } else { 0 }); d }
        Op::Last(t) => { let mut d = Vec::new(); let t = read(t); put32(&mut d, 1, (t != 0) as u32); put64(&mut d, 2, if t != 0 { super::now_ms().saturating_sub(t) } else { 0 }); d }
        _ => e.raw.clone(),
    };
    attr(&mut b, 2, &raw);
    b
}

fn show_table(t: &Table) -> Vec<u8> {
    let mut b = Vec::new();
    puts(&mut b, 1, &t.name); put32(&mut b, 2, t.flags); put32(&mut b, 3, (t.chains.len() + t.sets.len() + t.objs.len()) as u32); put64(&mut b, 4, t.handle);
    if let Some(u) = &t.udata { attr(&mut b, 6, u); }
    b
}

fn show_chain(t: &Table, c: &Chain) -> Vec<u8> {
    let mut b = Vec::new();
    puts(&mut b, 1, &t.name); put64(&mut b, 2, c.handle); puts(&mut b, 3, &c.name);
    if let Some(x) = &c.base {
        let mut h = Vec::new();
        put32(&mut h, 1, x.hook); put32(&mut h, 2, x.prio as u32);
        attr(&mut b, 4, &h);
        put32(&mut b, 5, x.policy as u32); puts(&mut b, 7, &x.ty);
        if let Some(n) = &x.counters { let mut d = Vec::new(); put64(&mut d, 1, n.bytes.load(Relaxed)); put64(&mut d, 2, n.pkts.load(Relaxed)); attr(&mut b, 8, &d); }
    }
    if c.flags != 0 { put32(&mut b, 10, c.flags); }
    // rules, and jumps to it
    put32(&mut b, 6, (c.rules.len() + t.jumps(&c.name)) as u32);
    if let Some(u) = &c.udata { attr(&mut b, 12, u); }
    b
}

fn show_rule(t: &Table, c: &Chain, i: usize, reset: bool) -> Vec<u8> {
    let r = &c.rules[i];
    let mut b = Vec::new();
    puts(&mut b, 1, &t.name); puts(&mut b, 2, &c.name); put64(&mut b, 3, r.handle);
    if i > 0 { put64(&mut b, 6, c.rules[i - 1].handle); }
    let mut l = Vec::new();
    for e in &r.exprs { attr(&mut l, 1, &show_expr(e, reset)); }
    attr(&mut b, 4, &l);
    if let Some(x) = &r.compat { attr(&mut b, 5, x); }
    if let Some(u) = &r.udata { attr(&mut b, 7, u); }
    b
}

fn show_set(t: &Table, s: &Set) -> Vec<u8> {
    let mut b = Vec::new();
    puts(&mut b, 1, &t.name); puts(&mut b, 2, &s.name); put64(&mut b, 16, s.handle);
    if s.flags != 0 { put32(&mut b, 3, s.flags); }
    put32(&mut b, 4, s.key_type); put32(&mut b, 5, s.key_len as u32);
    if s.flags & MAP != 0 { put32(&mut b, 6, s.data_type); put32(&mut b, 7, s.data_len as u32); }
    if s.flags & OBJECT != 0 { put32(&mut b, 15, s.obj); }
    if s.timeout != 0 { put64(&mut b, 11, s.timeout); }
    if s.gc != 0 { put32(&mut b, 12, s.gc); }
    if let Some(p) = s.policy { put32(&mut b, 8, p); }
    if let Some(u) = &s.udata { attr(&mut b, 13, u); }
    attr(&mut b, 9, s.desc.as_deref().unwrap_or(&[]));
    if s.exprs.len() == 1 { attr(&mut b, 17, &show_expr(&s.exprs[0], false)); }
    else if !s.exprs.is_empty() { let mut l = Vec::new(); for e in &s.exprs { attr(&mut l, 1, &show_expr(e, false)); } attr(&mut b, 18, &l); }
    b
}

fn show_elem(s: &Set, key: Option<&[u8]>, end: Option<&[u8]>, flags: u32, e: &Elem, reset: bool) -> Vec<u8> {
    let mut b = Vec::new();
    let val = |b: &mut Vec<u8>, ty, v: &[u8]| { let mut x = Vec::new(); attr(&mut x, 1, v); attr(b, ty, &x); };
    if let Some(k) = key { val(&mut b, 1, k); }
    if let Some(k) = end { val(&mut b, 10, k); }
    if let Some(d) = &e.data { let mut x = Vec::new(); show_data(&mut x, d); attr(&mut b, 2, &x); }
    if e.exprs.len() == 1 { attr(&mut b, 7, &show_expr(&e.exprs[0], reset)); }
    else if !e.exprs.is_empty() { let mut l = Vec::new(); for x in &e.exprs { attr(&mut l, 1, &show_expr(x, reset)); } attr(&mut b, 11, &l); }
    if let Some(o) = &e.obj { puts(&mut b, 9, o); }
    if flags != 0 { put32(&mut b, 3, flags); }
    if e.until != 0 { if e.timeout != s.timeout { put64(&mut b, 4, e.timeout); } put64(&mut b, 5, e.until.saturating_sub(super::now_ms())); }
    if let Some(u) = &e.udata { attr(&mut b, 6, u); }
    b
}

fn show_elems(t: &Table, s: &Set, reset: bool) -> Vec<Vec<u8>> {
    let mut all: Vec<Vec<u8>> = Vec::new();
    for (k, x) in &s.elems {
        if let Some(e) = x.end.as_ref() { all.push(show_elem(s, Some(k), None, 1, e, reset)); }
        if let Some(e) = x.start.as_ref().filter(|e| e.live()) { all.push(show_elem(s, Some(k), None, 0, e, reset)); }
    }
    for (a, z, e) in s.ranges.iter().filter(|r| r.2.live()) { all.push(show_elem(s, Some(a), Some(z), 0, e, reset)); }
    if let Some(e) = &s.all { all.push(show_elem(s, None, None, 2, e, reset)); }
    // (an attribute holds 64 KiB)
    let mut out = Vec::new();
    let mut i = 0;
    while i < all.len() || out.is_empty() {
        let (mut b, mut l) = (Vec::new(), Vec::new());
        puts(&mut b, 1, &t.name); puts(&mut b, 2, &s.name);
        while i < all.len() && (l.is_empty() || l.len() + all[i].len() < 3500) { attr(&mut l, 1, &all[i]); i += 1; }
        attr(&mut b, 3, &l);
        out.push(b);
    }
    out
}

fn show_obj(t: &Table, o: &Obj, reset: bool) -> Vec<u8> {
    let mut b = Vec::new();
    puts(&mut b, 1, &t.name); puts(&mut b, 2, &o.name); put32(&mut b, 3, o.ty); put32(&mut b, 5, 0); put64(&mut b, 6, o.handle);
    attr(&mut b, 4, find(&show_expr(&o.expr, reset), 2).unwrap_or(&[]));
    if let Some(u) = &o.udata { attr(&mut b, 8, u); }
    b
}

// ------------------------------------------------------------- changes

impl Nft {
    pub fn new() -> Nft {
        let mut n = Nft { tables: Vec::new(), gen: 1, by: (0, String::new()), handle: 0, chains: 0, steps: Default::default(), nats: Default::default() };
        n.compile();
        n
    }
    pub fn active(&self) -> bool { self.chains != 0 }
    pub fn steps(&self, v6: bool, hook: usize) -> Steps { self.steps[v6 as usize][hook].clone() }

    fn compile(&mut self) {
        self.chains = 0;
        for t in self.tables.iter_mut().filter(|t| t.dirty) {
            let t = Arc::make_mut(t);
            t.cidx = t.chains.iter().enumerate().map(|(i, c)| (c.name.clone(), i)).collect();
            t.sidx = t.sets.iter().enumerate().map(|(i, c)| (c.name.clone(), i)).collect();
            t.dirty = false;
        }
        for v6 in [false, true] { for hook in 0..5 {
            let (mut st, mut nat): (Vec<(i32, Step)>, Vec<(i32, Step)>) = (Vec::new(), Vec::new());
            if matches!(hook, ct::PRE | ct::OUT) { st.push((-200, Step::Track)); st.push((-100, Step::Nat)); }
            if matches!(hook, ct::IN | ct::POST) { st.push((100, Step::Nat)); }
            for (i, t) in self.tables.iter().enumerate() {
                // (dormant: not now)
                if t.flags & 1 != 0 || !(t.family == 1 || t.family == if v6 { 10 } else { 2 }) { continue; }
                for (k, c) in t.chains.iter().enumerate() {
                    let Some(b) = c.base.as_ref().filter(|b| b.hook == hook as u32) else { continue };
                    self.chains += 1;
                    if b.ty == "nat" { nat.push((b.prio, Step::Chain(i, k))); } else { st.push((b.prio, Step::Chain(i, k))); }
                }
            }
            st.sort_by_key(|s| s.0); nat.sort_by_key(|s| s.0);
            self.steps[v6 as usize][hook] = Arc::new(st.into_iter().map(|s| s.1).collect());
            self.nats[v6 as usize][hook] = Arc::new(nat.into_iter().map(|s| s.1).collect());
        } }
    }

    fn table(&self, family: u8, name: &str) -> Option<usize> { self.tables.iter().position(|t| t.family == family && t.name == name) }
    fn table_of(&mut self, family: u8, a: &[u8]) -> Result<&mut Table, i64> {
        let i = self.table(family, &text(a, 1).ok_or(EINVAL)?).ok_or(ENOENT)?;
        Ok(Arc::make_mut(&mut self.tables[i]))
    }

    /// What nobody refers to any more, of what belongs to rules.
    fn sweep(&mut self) {
        for t in self.tables.iter_mut().filter(|t| t.dirty) {
            loop {
                let (c, s) = t.refs();
                let sets: Vec<usize> = t.sets.iter().enumerate().filter(|(_, x)| x.flags & ANONYMOUS != 0 && !s.contains(x.name.as_str())).map(|x| x.0).collect();
                let chains: Vec<usize> = t.chains.iter().enumerate().filter(|(_, x)| x.flags & BINDING != 0 && !c.contains(x.name.as_str())).map(|x| x.0).collect();
                if sets.is_empty() && chains.is_empty() { break; }
                let t = Arc::make_mut(t);
                for i in sets.into_iter().rev() { t.sets.remove(i); }
                for i in chains.into_iter().rev() { t.chains.remove(i); }
            }
            // numbers are only for one batch
            let t = Arc::make_mut(t);
            for s in t.sets.iter_mut().filter(|s| s.id != 0) { Arc::make_mut(s).id = 0; }
            for c in t.chains.iter_mut().filter(|c| c.id != 0) { Arc::make_mut(c).id = 0; }
        }
    }

    /// One message of a batch. `echo` gets what was made.
    fn change(&mut self, cmd: u16, fl: u16, family: u8, a: &[u8], echo: &mut Vec<(u16, Vec<u8>)>) -> Result<(), i64> {
        const REPLACE: u16 = 0x100; const EXCL: u16 = 0x200; const APPEND: u16 = 0x800; const NONREC: u16 = 0x100;
        // DESTROY: the same as DEL, but that nothing may be there
        if let Some(del) = match cmd { 26 => Some(2), 27 => Some(5), 28 => Some(8), 29 => Some(11), 30 => Some(14), 31 => Some(20), _ => None } {
            return match self.change(del, fl, family, a, echo) { Err(ENOENT) => Ok(()), r => r };
        }
        let excl = fl & EXCL != 0;
        match cmd {
            0 => {
                let name = text(a, 1).filter(|n| !n.is_empty()).ok_or(EINVAL)?;
                if !matches!(family, 1 | 2 | 3 | 7 | 10) { return Err(EOPNOTSUPP); }
                let flags = num(a, 2);
                if flags.unwrap_or(0) & !7 != 0 { return Err(EOPNOTSUPP); }
                if let Some(i) = self.table(family, &name) {
                    if excl { return Err(EEXIST); }
                    if fl & REPLACE != 0 { return Err(EOPNOTSUPP); }
                    if let Some(f) = flags { let t = Arc::make_mut(&mut self.tables[i]); t.flags = f; t.touch(); }
                    return Ok(());
                }
                self.handle += 1;
                let t = Table { name, family, handle: self.handle, last: 0, flags: flags.unwrap_or(0), udata: copy(a, 6), chains: Vec::new(), sets: Vec::new(), objs: Vec::new(), cidx: BTreeMap::new(), sidx: BTreeMap::new(), dirty: true };
                echo.push((0, show_table(&t)));
                self.tables.push(Arc::new(t));
            }
            2 => {
                let at = match (text(a, 1), num64(a, 4)) {
                    (None, None) => { self.tables.retain(|t| family != 0 && t.family != family); return Ok(()); }
                    (_, Some(h)) => self.tables.iter().position(|t| t.handle == h),
                    (Some(n), _) => self.table(family, &n),
                }.ok_or(ENOENT)?;
                if fl & NONREC != 0 && !(self.tables[at].chains.is_empty() && self.tables[at].sets.is_empty()) { return Err(EBUSY); }
                self.tables.remove(at);
            }
            3 => {
                let auto = self.handle;
                let t = self.table_of(family, a)?;
                let (name, handle) = (text(a, 3), num64(a, 2));
                let flags = num(a, 10).unwrap_or(0);
                if flags & !7 != 0 || flags & 2 != 0 { return Err(EOPNOTSUPP); }
                let hook = find(a, 4);
                let policy = match num(a, 5).map(|p| p as i32) { None => None, Some(p @ (0 | 1)) => Some(p), _ => return Err(EINVAL) };
                let counters = find(a, 8).map(|c| Arc::new(Count { bytes: num64(c, 1).unwrap_or(0).into(), pkts: num64(c, 2).unwrap_or(0).into() }));
                let at = match (handle, &name) { (Some(h), _) => Some(t.chains.iter().position(|c| c.handle == h).ok_or(ENOENT)?), (None, Some(n)) => t.chain(n), _ => None };
                if let Some(i) = at {
                    if excl { return Err(EEXIST); }
                    if fl & REPLACE != 0 { return Err(EOPNOTSUPP); }
                    if let (Some(h), base) = (hook, &t.chains[i].base) {
                        let Some(b) = base else { return Err(EEXIST) };
                        if num(h, 1).is_some_and(|n| n != b.hook) || num(h, 2).is_some_and(|p| p as i32 != b.prio) || text(a, 7).is_some_and(|x| x != b.ty) { return Err(EEXIST); }
                    }
                    if let Some(n) = name.filter(|n| handle.is_some() && *n != t.chains[i].name) {
                        if t.chain(&n).is_some() { return Err(EEXIST); }
                        // what jumps to it goes by its name
                        if t.refs().0.contains(t.chains[i].name.as_str()) { let old = t.chains[i].name.clone(); t.renamed(&old, &n); }
                        Arc::make_mut(&mut t.chains[i]).name = n;
                        t.touch();
                    }
                    let c = Arc::make_mut(&mut t.chains[i]);
                    if policy.is_some() || counters.is_some() {
                        let Some(b) = &mut c.base else { return Err(EOPNOTSUPP) };
                        if let Some(p) = policy { b.policy = p; }
                        if counters.is_some() { b.counters = counters; }
                    }
                    return Ok(());
                }
                let name = match name { Some(n) if n.is_empty() => return Err(EINVAL), Some(n) => n, None if flags & BINDING != 0 => { let mut k = auto + t.last; loop { let n = alloc::format!("__chain{}", k); if t.chain(&n).is_none() { break n; } k += 1; } } None => return Err(EINVAL) };
                let base = match hook {
                    None => { if policy.is_some() || flags & BASE != 0 { return Err(EOPNOTSUPP); } None }
                    Some(h) => {
                        if !matches!(t.family, 1 | 2 | 10) { return Err(EOPNOTSUPP); }
                        let (hook, prio) = (num(h, 1).ok_or(ENOENT)?, num(h, 2).ok_or(ENOENT)? as i32);
                        let ty = text(a, 7).unwrap_or("filter".to_string());
                        if hook > 4 || find(h, 3).is_some() || find(h, 4).is_some() { return Err(EOPNOTSUPP); }
                        match ty.as_str() { "filter" => {} "route" if hook == ct::OUT as u32 => {} "nat" if hook != ct::FWD as u32 && prio > -200 => {} "route" | "nat" => return Err(EOPNOTSUPP), _ => return Err(ENOENT) }
                        Some(Base { ty, hook, prio, policy: policy.unwrap_or(Verdict::ACCEPT), counters })
                    }
                };
                let c = Chain { name, handle: t.handle(), id: num(a, 11).unwrap_or(0), flags: flags & BINDING | base.is_some() as u32, base, udata: copy(a, 12), rules: Vec::new() };
                echo.push((3, show_chain(t, &c)));
                t.chains.push(Arc::new(c));
                t.touch();
            }
            5 => {
                let t = self.table_of(family, a)?;
                let i = match (num64(a, 2), text(a, 3)) {
                    (Some(h), _) => t.chains.iter().position(|c| c.handle == h).ok_or(ENOENT)?,
                    (_, Some(n)) => t.chain(&n).ok_or(ENOENT)?,
                    // all of them, but those that are jumped to
                    _ => { let keep: Vec<String> = t.refs().0.into_iter().map(String::from).collect(); t.chains.retain(|c| keep.contains(&c.name)); t.touch(); return Ok(()); }
                };
                if fl & NONREC != 0 && !t.chains[i].rules.is_empty() { return Err(EBUSY); }
                if t.refs().0.contains(t.chains[i].name.as_str()) { return Err(EBUSY); }
                t.chains.remove(i);
                t.touch();
            }
            6 => {
                let t = self.table_of(family, a)?;
                let i = match (text(a, 2), num(a, 11)) { (Some(n), _) => t.chain(&n), (None, Some(id)) => t.chains.iter().rposition(|c| c.id == id), _ => return Err(EINVAL) }.ok_or(ENOENT)?;
                let c = &t.chains[i];
                let by = |h: u64| c.rules.iter().position(|r| r.handle == h).ok_or(ENOENT);
                let old = match num64(a, 3) { Some(h) => { let k = by(h)?; if excl { return Err(EEXIST); } if fl & REPLACE == 0 { return Err(EOPNOTSUPP); } Some(k) } None => None };
                let pos = match (num64(a, 6), num(a, 10)) { (Some(h), _) => Some(by(h)?), (_, Some(id)) => Some(c.rules.iter().position(|r| r.id == id).ok_or(ENOENT)?), _ => None };
                let exprs = t.exprs(find(a, 4).unwrap_or(&[]))?;
                eval::allowed(t.family, c.base.as_ref().map(|b| (b.ty.as_str(), b.hook)), &exprs)?;
                let r = Arc::new(Rule { handle: 0, id: num(a, 9).unwrap_or(0), exprs, compat: copy(a, 5), udata: copy(a, 7) });
                let handle = t.handle();
                let Ok(mut r) = Arc::try_unwrap(r) else { return Err(EINVAL) };
                r.handle = handle;
                let append = fl & APPEND != 0;
                let c = Arc::make_mut(&mut t.chains[i]);
                let at = match (old, pos) { (Some(k), _) => { c.rules.remove(k); k } (_, Some(k)) => k + append as usize, _ => if append { c.rules.len() } else { 0 } };
                c.rules.insert(at, Arc::new(r));
                let shown = show_rule(t, &t.chains[i], at, false);
                echo.push((6, shown));
                t.touch();
            }
            8 => {
                let t = self.table_of(family, a)?;
                t.touch();
                let Some(name) = text(a, 2) else { if find(a, 3).is_some() { return Err(EINVAL); } for c in t.chains.iter_mut().filter(|c| !c.rules.is_empty()) { Arc::make_mut(c).rules.clear(); } return Ok(()); };
                let i = t.chain(&name).ok_or(ENOENT)?;
                let c = Arc::make_mut(&mut t.chains[i]);
                match (num64(a, 3), num(a, 9)) {
                    (Some(h), _) => { let k = c.rules.iter().position(|r| r.handle == h).ok_or(ENOENT)?; c.rules.remove(k); }
                    (_, Some(id)) => { let k = c.rules.iter().position(|r| r.id == id).ok_or(ENOENT)?; c.rules.remove(k); }
                    _ => c.rules.clear(),
                }
            }
            9 => {
                let t = self.table_of(family, a)?;
                let name = text(a, 2).filter(|n| !n.is_empty()).ok_or(EINVAL)?;
                let flags = num(a, 3).unwrap_or(0);
                if t.set(&name).is_some() { return if excl { Err(EEXIST) } else if fl & REPLACE != 0 { Err(EOPNOTSUPP) } else { Ok(()) }; }
                // `__set%d`: the first number that is free
                let name = if let Some((pre, _)) = name.split_once("%d") { let mut k = 0; loop { let n = alloc::format!("{}{}", pre, k); if t.set(&n).is_none() { break n; } k += 1; } } else { name };
                let key_len = num(a, 5).filter(|l| (1..=64).contains(l)).ok_or(EINVAL)? as usize;
                let data_type = num(a, 6).unwrap_or(0);
                let data_len = if flags & MAP != 0 { if data_type == 0xffff_ff00 { 16 } else { num(a, 7).filter(|l| (1..=64).contains(l)).ok_or(EINVAL)? as usize } } else { 0 };
                let desc = copy(a, 9);
                let d = desc.as_deref().unwrap_or(&[]);
                let fields = find(d, 2).map_or(Vec::new(), |f| each(f).iter().filter_map(|(_, x)| num(x, 1)).map(|l| l as usize).collect());
                if fields.len() > 16 || !fields.is_empty() && fields.iter().map(|l: &usize| (l + 3) & !3).sum::<usize>() != key_len { return Err(EINVAL); }
                let mut exprs = Vec::new();
                if let Some(x) = find(a, 17) { exprs.push(t.expr(x, family == 10)?); }
                if let Some(x) = find(a, 18) { for (_, x) in each(x) { exprs.push(t.expr(x, family == 10)?); } }
                let s = Set { name, handle: t.handle(), id: num(a, 10).unwrap_or(0), flags, key_type: num(a, 4).unwrap_or(0), key_len, data_type, data_len, obj: num(a, 15).unwrap_or(0), policy: num(a, 8), size: num(d, 1).unwrap_or(0) as usize, desc, fields,
                    timeout: num64(a, 11).unwrap_or(0), gc: num(a, 12).unwrap_or(0), udata: copy(a, 13), exprs, elems: BTreeMap::new(), ranges: Vec::new(), all: None };
                echo.push((9, show_set(t, &s)));
                t.sets.push(Arc::new(s));
                t.touch();
            }
            11 => {
                let t = self.table_of(family, a)?;
                let i = match num64(a, 16) { Some(h) => t.sets.iter().position(|s| s.handle == h), None => t.set(&text(a, 2).ok_or(EINVAL)?) }.ok_or(ENOENT)?;
                if t.refs().1.contains(t.sets[i].name.as_str()) { return Err(EBUSY); }
                t.sets.remove(i);
                t.touch();
            }
            12 | 14 => {
                let t = self.table_of(family, a)?;
                let name = t.set_of(text(a, 2), num(a, 4))?.name.clone();
                let i = t.sets.iter().position(|s| s.name == name).ok_or(ENOENT)?;
                let list = find(a, 3);
                if cmd == 14 && list.is_none() { let s = Arc::make_mut(&mut t.sets[i]); s.elems.clear(); s.ranges.clear(); s.all = None; return Ok(()); }
                for (_, e) in each(list.ok_or(EINVAL)?) {
                    let s = &t.sets[i];
                    let flags = num(e, 3).unwrap_or(0);
                    let key = |ty| match find(e, ty) { Some(k) => { let k = value(k)?; if k.len() != s.key_len { return Err(EINVAL); } Ok(Some(k)) } None => Ok(None) };
                    let (k, end) = (key(1)?, key(10)?);
                    if k.is_none() != (flags & 2 != 0) { return Err(EINVAL); }
                    if cmd == 14 {
                        let s = Arc::make_mut(&mut t.sets[i]);
                        match (k, end) {
                            (None, _) => { s.all.take().ok_or(ENOENT)?; }
                            (Some(k), Some(z)) => { let p = s.ranges.iter().position(|r| r.0 == k && r.1 == z).ok_or(ENOENT)?; s.ranges.remove(p); }
                            (Some(k), None) if !s.fields.is_empty() && s.flags & INTERVAL != 0 => { let p = s.ranges.iter().position(|r| r.0 == k && r.1 == k).ok_or(ENOENT)?; s.ranges.remove(p); }
                            (Some(k), None) => {
                                let x = s.elems.get_mut(&k).ok_or(ENOENT)?;
                                if flags & 1 != 0 { &mut x.end } else { &mut x.start }.take().ok_or(ENOENT)?;
                                if x.start.is_none() && x.end.is_none() { s.elems.remove(&k); }
                            }
                        }
                        continue;
                    }
                    let data = if flags & 1 != 0 { None } else { find(e, 2).map(|d| t.data(d)).transpose()? };
                    if flags & 1 == 0 && (s.flags & MAP != 0) != data.is_some() || matches!(&data, Some(Data::Value(v)) if v.len() != s.data_len) { return Err(EINVAL); }
                    let obj = text(e, 9);
                    if obj.as_ref().is_some_and(|o| !t.objs.iter().any(|x| x.name == *o)) { return Err(ENOENT); }
                    let mut exprs = Vec::new();
                    if let Some(x) = find(e, 7) { exprs.push(t.expr(x, family == 10)?); }
                    if let Some(x) = find(e, 11) { for (_, x) in each(x) { exprs.push(t.expr(x, family == 10)?); } }
                    if exprs.is_empty() && flags & 1 == 0 { exprs = s.exprs.iter().map(fresh).collect(); }
                    let timeout = num64(e, 4).unwrap_or(s.timeout);
                    let left = num64(e, 5).unwrap_or(timeout);
                    let el = Elem { data, obj, timeout, until: if timeout != 0 { super::now_ms() + left } else { 0 }, udata: copy(e, 6), exprs };
                    let same = |o: &Elem| match (&o.data, &el.data) { (Some(Data::Value(a)), Some(Data::Value(b))) => a == b, (Some(Data::Verdict(a, x)), Some(Data::Verdict(b, y))) => a == b && x == y, (None, None) => o.obj == el.obj, _ => false };
                    if s.size != 0 && s.len() >= s.size && flags & 3 == 0 && !k.as_ref().is_some_and(|k| s.elems.contains_key(k)) { return Err(ENFILE); }
                    let s = Arc::make_mut(&mut t.sets[i]);
                    let old = |o: &Elem| if !same(o) { Err(EBUSY) } else if excl { Err(EEXIST) } else { Ok(()) };
                    match (k, end) {
                        (None, _) => { if let Some(o) = &s.all { old(o)?; continue; } s.all = Some(el); }
                        (Some(k), z) if z.is_some() || !s.fields.is_empty() && s.flags & INTERVAL != 0 => {
                            let z = z.unwrap_or_else(|| k.clone());
                            if let Some(o) = s.ranges.iter().find(|r| r.0 == k && r.1 == z && r.2.live()) { old(&o.2)?; continue; }
                            s.ranges.retain(|r| r.2.live());
                            s.ranges.push((k, z, el));
                        }
                        (Some(k), _) => {
                            let x = s.elems.entry(k).or_default();
                            let x = if flags & 1 != 0 { &mut x.end } else { &mut x.start };
                            if let Some(o) = x.as_ref().filter(|o| o.live()) { if flags & 1 == 0 { old(o)?; } continue; }
                            *x = Some(el);
                        }
                    }
                }
                // (a verdict map may lead somewhere else now)
                if t.sets[i].data_type == 0xffff_ff00 { t.touch(); }
            }
            18 => {
                let t = self.table_of(family, a)?;
                let (name, ty) = (text(a, 2).filter(|n| !n.is_empty()).ok_or(EINVAL)?, num(a, 3).ok_or(EINVAL)?);
                if t.objs.iter().any(|o| o.name == name && o.ty == ty) { return if excl { Err(EEXIST) } else { Ok(()) }; }
                let kind = match ty { 1 => "counter", 2 => "quota", 4 => "limit", 5 => "connlimit", _ => return Err(EOPNOTSUPP) };
                let mut e = Vec::new();
                puts(&mut e, 1, kind); attr(&mut e, 2, find(a, 4).unwrap_or(&[]));
                let o = Obj { name, handle: t.handle(), ty, expr: t.expr(&e, false)?, udata: copy(a, 8) };
                echo.push((18, show_obj(t, &o, false)));
                t.objs.push(Arc::new(o));
            }
            20 => {
                let t = self.table_of(family, a)?;
                let (name, handle) = (text(a, 2), num64(a, 6));
                let i = t.objs.iter().position(|o| match handle { Some(h) => o.handle == h, None => Some(&o.name) == name.as_ref() && num(a, 3).is_none_or(|t| t == o.ty) }).ok_or(ENOENT)?;
                let n = &t.objs[i].name;
                if t.chains.iter().flat_map(|c| c.rules.iter()).flat_map(|r| r.exprs.iter()).any(|e| matches!(&e.op, Op::Obj(o) if o == n)) { return Err(EBUSY); }
                t.objs.remove(i);
            }
            _ => return Err(EOPNOTSUPP),
        }
        Ok(())
    }

    /// Requests that show something: (type, message) for each.
    fn show(&self, cmd: u16, dump: bool, family: u8, a: &[u8]) -> Result<Vec<(u16, u8, Vec<u8>)>, i64> {
        let mut out = Vec::new();
        let of = |t: &&Arc<Table>| (family == 0 && dump || t.family == family) && text(a, 1).is_none_or(|n| n == t.name);
        let one = |ty: u16| if dump { None } else { text(a, ty) };
        match cmd {
            1 => for t in self.tables.iter().filter(of) { out.push((0, t.family, show_table(t))); },
            4 => { let n = one(3); for t in self.tables.iter().filter(of) { for c in t.chains.iter().filter(|c| n.as_ref().is_none_or(|n| *n == c.name)) { out.push((3, t.family, show_chain(t, c))); } } }
            7 | 25 => {
                let (ch, h) = (text(a, 2), num64(a, 3));
                if !dump && h.is_none() { return Err(EINVAL); }
                for t in self.tables.iter().filter(of) { for c in t.chains.iter().filter(|c| ch.as_ref().is_none_or(|n| *n == c.name)) { for i in 0..c.rules.len() { if h.is_none_or(|h| h == c.rules[i].handle) { out.push((6, t.family, show_rule(t, c, i, cmd == 25))); } } } }
            }
            10 => { let n = one(2); for t in self.tables.iter().filter(of) { for s in t.sets.iter().filter(|s| n.as_ref().is_none_or(|n| *n == s.name)) { out.push((9, t.family, show_set(t, s))); } } }
            13 | 33 => {
                let t = self.tables.iter().find(of).ok_or(ENOENT)?;
                let s = &t.sets[t.set(&text(a, 2).ok_or(EINVAL)?).ok_or(ENOENT)?];
                if dump { for b in show_elems(t, s, cmd == 33) { out.push((12, t.family, b)); } return Ok(out); }
                for (_, e) in each(find(a, 3).ok_or(EINVAL)?) {
                    let k = find(e, 1).map(value).transpose()?.unwrap_or_default();
                    let hit = if let Some(x) = s.elems.get(&k).filter(|_| num(e, 3).unwrap_or(0) & 1 != 0).and_then(|x| x.end.as_ref()) { show_elem(s, Some(&k), None, 1, x, false) } else {
                        let e = s.get(&k).ok_or(ENOENT)?;
                        // the interval it is in, not the key asked for
                        let (from, to) = if let Some(r) = s.ranges.iter().find(|r| core::ptr::eq(&r.2, e)) { (r.0.clone(), Some(r.1.clone())) } else { (s.elems.range::<[u8], _>((core::ops::Bound::Unbounded, core::ops::Bound::Included(&k[..]))).next_back().map_or(k.clone(), |x| x.0.clone()), None) };
                        show_elem(s, Some(&from), to.as_deref(), 0, e, cmd == 33)
                    };
                    let (mut b, mut l) = (Vec::new(), Vec::new());
                    puts(&mut b, 1, &t.name); puts(&mut b, 2, &s.name); attr(&mut l, 1, &hit); attr(&mut b, 3, &l);
                    out.push((12, t.family, b));
                }
            }
            19 | 21 => { let n = one(2).or(text(a, 2)); let ty = num(a, 3).filter(|t| *t != 0); for t in self.tables.iter().filter(of) { for o in t.objs.iter().filter(|o| n.as_ref().is_none_or(|n| *n == o.name) && ty.is_none_or(|t| t == o.ty)) { out.push((18, t.family, show_obj(t, o, cmd == 21))); } } }
            16 => { let mut b = Vec::new(); put32(&mut b, 1, self.gen); put32(&mut b, 2, self.by.0); puts(&mut b, 3, &self.by.1); out.push((15, 0, b)); }
            23 => {}
            _ => return Err(EINVAL),
        }
        if out.is_empty() && !dump { return Err(ENOENT); }
        Ok(out)
    }
}

impl Table {
    fn renamed(&mut self, old: &str, new: &str) {
        let go = |e: &mut Expr| if let Op::Go(c, to) = &mut e.op { if to == old { *to = new.to_string(); let mut x = Vec::new(); show_data(&mut x, &Data::Verdict(*c, new.to_string())); e.raw = Vec::new(); put32(&mut e.raw, 1, 0); attr(&mut e.raw, 2, &x); } };
        for c in self.chains.iter_mut() {
            let c = Arc::make_mut(c);
            for r in c.rules.iter_mut() {
                if !r.exprs.iter().any(|e| matches!(&e.op, Op::Go(_, to) if to == old)) { continue; }
                let mut exprs = r.exprs.clone();
                exprs.iter_mut().for_each(go);
                *r = Arc::new(Rule { handle: r.handle, id: r.id, exprs, compat: r.compat.clone(), udata: r.udata.clone() });
            }
        }
        for s in self.sets.iter_mut().filter(|s| s.data_type == 0xffff_ff00) {
            let s = Arc::make_mut(s);
            for e in s.elems.values_mut().filter_map(|x| x.start.as_mut()).chain(s.ranges.iter_mut().map(|r| &mut r.2)).chain(s.all.as_mut()) { if let Some(Data::Verdict(_, to)) = &mut e.data { if to == old { *to = new.to_string(); } } }
        }
    }
}

// ------------------------------------------------------------- netlink

const F_ACK: u16 = 4; const F_ECHO: u16 = 8; const F_MULTI: u16 = 2;

/// NETLINK_NETFILTER: what a program wrote. The answers go to `out`.
pub fn request(n: &mut NetState, data: &[u8], pid: u32, admin: bool, who: (u32, &str)) -> Vec<Vec<u8>> {
    let mut out: Vec<Vec<u8>> = Vec::new();
    let error = |m: &[u8], seq: u32, e: i64| { let mut b = (e as i32).to_le_bytes().to_vec(); b.extend_from_slice(if e == 0 { &m[..16] } else { m }); msg(2, if e == 0 { 0x100 } else { 0 }, seq, pid, &b) };
    // while a batch goes on: the rules before it, and the answers so far
    let mut batch: Option<(Nft, bool, Vec<Vec<u8>>)> = None;
    let mut at = 0;
    while at + 16 <= data.len() {
        let len = u32::from_le_bytes(data[at..at + 4].try_into().unwrap()) as usize;
        if len < 16 || at + len > data.len() { break; }
        let m = &data[at..at + len];
        at += (len + 3) & !3;
        let (ty, fl, seq) = (u16::from_le_bytes([m[4], m[5]]), u16::from_le_bytes([m[6], m[7]]), u32::from_le_bytes(m[8..12].try_into().unwrap()));
        if ty < 16 { continue; }
        if !admin { out.push(error(m, seq, EPERM)); continue; }
        if m.len() < 20 { out.push(error(m, seq, EINVAL)); continue; }
        let (family, a) = (m[16], &m[20..]);
        match ty {
            // NFNL_MSG_BATCH_BEGIN
            16 => {
                if u16::from_be_bytes([m[18], m[19]]) != 10 { out.push(error(m, seq, EOPNOTSUPP)); return out; }
                // made for rules that have changed since
                if num(a, 1).is_some_and(|g| g != n.nft.gen) { out.push(error(m, seq, -85)); return out; }
                batch = Some((n.nft.clone(), false, Vec::new()));
                if fl & F_ACK != 0 { if let Some(b) = &mut batch { b.2.push(error(m, seq, 0)); } }
                continue;
            }
            17 => {
                let Some((old, bad, mut said)) = batch.take() else { continue };
                let mut bad = bad;
                if !bad && n.nft.tables.iter().any(|t| t.dirty && t.loops()) { said.push(error(m, seq, ELOOP)); bad = true; }
                if bad { n.nft = old; } else {
                    n.nft.sweep(); n.nft.compile();
                    n.nft.gen = n.nft.gen.wrapping_add(1).max(1);
                    n.nft.by = (who.0, who.1.to_string());
                    if fl & F_ACK != 0 { said.push(error(m, seq, 0)); }
                }
                out.extend(said);
                continue;
            }
            _ => {}
        }
        let (sub, cmd) = (ty >> 8, ty & 0xff);
        if let Some((_, bad, said)) = &mut batch {
            let mut echo = Vec::new();
            let r = if sub == 10 { n.nft.change(cmd, fl, family, a, &mut echo) } else { Err(EINVAL) };
            if let Err(e) = r { *bad = true; said.push(error(m, seq, e)); continue; }
            if fl & F_ECHO != 0 { for (t, b) in echo { said.push(msg(10 << 8 | t, 0, seq, pid, &with_head(family, n.nft.gen + 1, &b))); } }
            if fl & F_ACK != 0 { said.push(error(m, seq, 0)); }
            continue;
        }
        let dump = fl & 0x300 == 0x300;
        let gen = n.nft.gen;
        let r = match sub {
            10 => n.nft.show(cmd, dump, family, a).map(|v| v.into_iter().map(|(t, f, b)| (t, with_head(f, gen, &b))).collect()),
            11 => compat(cmd, family, a),
            1 => connections(n, cmd, dump, family, a),
            _ => Err(EINVAL),
        };
        match r {
            Err(e) => out.push(error(m, seq, e)),
            Ok(v) => {
                let mut page: Vec<u8> = Vec::new();
                for (t, b) in v {
                    let x = msg(sub << 8 | t, if dump { F_MULTI } else { 0 }, seq, pid, &b);
                    if page.len() + x.len() > 4096 && !page.is_empty() { out.push(core::mem::take(&mut page)); }
                    page.extend(x);
                }
                if !page.is_empty() { out.push(page); }
                if dump { out.push(msg(3, F_MULTI, seq, pid, &0i32.to_le_bytes())); } else if fl & F_ACK != 0 { out.push(error(m, seq, 0)); }
            }
        }
    }
    // (a batch without an end was only looked at)
    if let Some((old, _, said)) = batch { n.nft = old; out.extend(said); }
    out
}

/// struct nfgenmsg, then the attributes
fn with_head(family: u8, gen: u32, b: &[u8]) -> Vec<u8> { let g = (gen as u16).to_be_bytes(); let mut v = alloc::vec![family, 0, g[0], g[1]]; v.extend_from_slice(b); v }

/// iptables asks which form of its matches and targets the kernel knows.
fn compat(cmd: u16, family: u8, a: &[u8]) -> Result<Vec<(u16, Vec<u8>)>, i64> {
    if cmd != 0 { return Err(EINVAL); }
    let (name, rev, target) = (text(a, 1).ok_or(EINVAL)?, num(a, 2).ok_or(EINVAL)?, num(a, 3) == Some(1));
    let best = xt::newest(target, &name).ok_or(ENOENT)?;
    if rev > best { return Err(EPROTONOSUPPORT); }
    let mut b = Vec::new();
    puts(&mut b, 1, &name); put32(&mut b, 2, best); put32(&mut b, 3, target as u32);
    Ok(alloc::vec![(0, with_head(family, 0, &b))])
}

// ----------------------------------------------------- conntrack (ctnetlink)

fn show_tuple(t: &ct::Tuple, reply: bool) -> Vec<u8> {
    let (mut b, mut ip, mut pr) = (Vec::new(), Vec::new(), Vec::new());
    for (k, a) in [t.src, t.dst].iter().enumerate() { match a { super::IpAddr::V4(v) => attr(&mut ip, 1 + k as u16, v), super::IpAddr::V6(v) => attr(&mut ip, 3 + k as u16, v) } }
    attr(&mut pr, 1, &[t.proto]);
    match t.proto {
        ct::ICMP | ct::ICMP6 => { let o = if t.proto == ct::ICMP { 4 } else { 7 }; attr(&mut pr, o, &t.sport.max(t.dport).to_be_bytes()); attr(&mut pr, o + 1, &[match (t.proto, reply) { (ct::ICMP, false) => 8, (ct::ICMP, true) => 0, (_, false) => 128, _ => 129 }]); attr(&mut pr, o + 2, &[0]); }
        _ => { attr(&mut pr, 2, &t.sport.to_be_bytes()); attr(&mut pr, 3, &t.dport.to_be_bytes()); }
    }
    attr(&mut b, 1 | 0x8000, &ip); attr(&mut b, 2 | 0x8000, &pr);
    b
}

fn read_tuple(d: &[u8]) -> Option<ct::Tuple> {
    let (ip, pr) = (find(d, 1)?, find(d, 2)?);
    let addr = |k: u16| find(ip, 1 + k).and_then(|v| v.try_into().ok()).map(super::IpAddr::V4).or_else(|| find(ip, 3 + k).and_then(|v| v.try_into().ok()).map(super::IpAddr::V6));
    let port = |ty| find(pr, ty).and_then(|v| v.get(..2)).map_or(0, |v| u16::from_be_bytes([v[0], v[1]]));
    let proto = *find(pr, 1)?.first()?;
    let (sport, dport) = match proto { ct::ICMP | ct::ICMP6 => { let o = if proto == ct::ICMP { 4 } else { 7 }; let answer = matches!(find(pr, o + 1).and_then(|v| v.first()), Some(0 | 129)); if answer { (0, port(o)) } else { (port(o), 0) } } _ => (port(2), port(3)) };
    Some(ct::Tuple { proto, src: addr(0)?, sport, dst: addr(1)?, dport })
}

fn connections(n: &mut NetState, cmd: u16, dump: bool, family: u8, a: &[u8]) -> Result<Vec<(u16, Vec<u8>)>, i64> {
    let now = super::now_ms();
    let asked = || [1u16, 2].iter().find_map(|k| find(a, *k)).map(|t| read_tuple(t).ok_or(EINVAL)).transpose();
    let of = |c: &ct::Conn| family == 0 || (family == 10) == c.orig.src.is_v6();
    match cmd {
        1 | 3 => {
            let one = if dump { None } else { Some(asked()?.and_then(|t| n.ct.find(&t)).ok_or(ENOENT)?.0) };
            let (mark, mask) = (num(a, 8), num(a, 21).unwrap_or(!0));
            let mut out = Vec::new();
            for (id, c) in n.ct.conns.iter_mut().filter(|(id, c)| c.until > now && one.map_or(of(c), |o| o == **id) && mark.is_none_or(|m| c.mark & mask == m)) {
                let mut b = alloc::vec![if c.orig.src.is_v6() { 10 } else { 2 }, 0, 0, 0];
                attr(&mut b, 1 | 0x8000, &show_tuple(&c.orig, false)); attr(&mut b, 2 | 0x8000, &show_tuple(&c.reply, true));
                put32(&mut b, 3, c.status); put32(&mut b, 7, ((c.until - now) / 1000) as u32); put32(&mut b, 8, c.mark); put32(&mut b, 12, *id); put32(&mut b, 11, 1);
                for k in 0..2 { let mut x = Vec::new(); put64(&mut x, 1, c.pkts[k]); put64(&mut x, 2, c.bytes[k]); attr(&mut b, (9 + k as u16) | 0x8000, &x); }
                if c.orig.proto == ct::TCP { let (mut x, mut y) = (Vec::new(), Vec::new()); attr(&mut y, 1, &[c.tcp]); attr(&mut x, 1 | 0x8000, &y); attr(&mut b, 4 | 0x8000, &x); }
                if cmd == 3 { c.pkts = [0; 2]; c.bytes = [0; 2]; }
                out.push((0, b));
            }
            Ok(out)
        }
        2 => {
            match asked()? {
                Some(t) => { let id = n.ct.find(&t).ok_or(ENOENT)?.0; if num(a, 12).is_some_and(|i| i != id) { return Err(ENOENT); } n.ct.forget(id); }
                None => {
                    let (mark, mask) = (num(a, 8), num(a, 21).unwrap_or(!0));
                    let gone: Vec<u32> = n.ct.conns.iter().filter(|(_, c)| of(c) && mark.is_none_or(|m| c.mark & mask == m)).map(|(i, _)| *i).collect();
                    for i in gone { n.ct.forget(i); }
                }
            }
            Ok(Vec::new())
        }
        0 => {
            let id = asked()?.and_then(|t| n.ct.find(&t)).ok_or(EOPNOTSUPP)?.0;
            if let (Some(m), Some(c)) = (num(a, 8), n.ct.conns.get_mut(&id)) { let k = num(a, 21).unwrap_or(!0); c.mark = c.mark & !k | m & k; }
            Ok(Vec::new())
        }
        5 => { let mut b = alloc::vec![0u8; 4]; put32(&mut b, 1, n.ct.len() as u32); Ok(alloc::vec![(5, b)]) }
        _ => Err(EOPNOTSUPP),
    }
}
