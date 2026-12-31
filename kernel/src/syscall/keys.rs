//! The kernel's key service (keyrings(7)): add_key, request_key, keyctl.
//! Keys are small secrets with an owner, permissions and an end; keyrings hold
//! links to them. A task finds what lies in the rings of its thread, its
//! process and its session, and what it finds that way it "possesses".
use super::*;
use crate::drivers::block::{aes, kdf};
use crate::proc::cred::{self, UserNsRef};
use crate::proc::Process;
use crate::sysctl::knobs;
use alloc::collections::BTreeMap;
use alloc::sync::{Arc, Weak};
use alloc::{format, vec};

const EDEADLK: i64 = -35; const ELOOP: i64 = -40; const EBADMSG: i64 = -74; const EOVERFLOW: i64 = -75; const EMSGSIZE: i64 = -90;
const EDQUOT: i64 = -122; const ENOKEY: i64 = -126; const EKEYEXPIRED: i64 = -127; const EKEYREVOKED: i64 = -128; const EKEYREJECTED: i64 = -129;

const VIEW: u32 = 1; const READ: u32 = 2; const WRITE: u32 = 4; const SEARCH: u32 = 8; const LINK: u32 = 16; const SETATTR: u32 = 32;
const POS: u32 = 24; const USR: u32 = 16; const GRP: u32 = 8; const ALL: u32 = 0x3f;
/// How deep rings may lie in rings.
const DEEP: u32 = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Type { Ring, User, Logon, Big, Asym, Encrypted }
impl Type {
    fn named(s: &str) -> Option<Type> { Some(match s { "keyring" => Type::Ring, "user" => Type::User, "logon" => Type::Logon, "big_key" => Type::Big, "asymmetric" => Type::Asym, "encrypted" => Type::Encrypted, _ => return None }) }
    fn name(self) -> &'static str { match self { Type::Ring => "keyring", Type::User => "user", Type::Logon => "logon", Type::Big => "big_key", Type::Asym => "asymmetric", Type::Encrypted => "encrypted" } }
    fn reads(self) -> bool { !matches!(self, Type::Logon | Type::Asym) }
    fn updates(self) -> bool { matches!(self, Type::User | Type::Logon | Type::Big | Type::Encrypted) }
}
struct Rsa { n: Vec<u8>, private: bool }
enum Data { None, Bytes(Vec<u8>), Ring(Vec<Arc<Key>>), Rsa(Rsa),
    /// format, name of the master key, the secret, the vector it is encrypted with
    Encrypted(String, String, Vec<u8>, [u8; 16]) }
#[derive(Clone, PartialEq)]
enum Only { Any, Nothing, /// only what a trusted key has signed, and there is none
    Trusted, Signed(Weak2) }
#[derive(Clone)]
struct Weak2(#[allow(dead_code)] Option<Weak<Key>>);
impl PartialEq for Weak2 { fn eq(&self, _: &Weak2) -> bool { false } }
struct Inner { uid: u32, gid: u32, perm: u32, /// uptime in ms, 0: never
    end: u64, revoked: bool, dead: bool, /// it is known that there is no such key: the error
    no: i64, data: Data, /// what it takes of its owner's quota
    cost: usize, only: Only }
pub struct Key { id: i32, kind: Type, desc: String, ns: u64, counted: bool, inner: Mutex<Inner> }

static ALL_KEYS: Mutex<BTreeMap<i32, Weak<Key>>> = Mutex::new(BTreeMap::new());
/// What every user has: keys, bytes.
static USERS: Mutex<BTreeMap<u32, (i64, i64)>> = Mutex::new(BTreeMap::new());
/// The rings of a user, and of a user's sessions; the ones that stay (GET_PERSISTENT).
static RINGS: Mutex<BTreeMap<(u64, u32, u8), Arc<Key>>> = Mutex::new(BTreeMap::new());

impl Drop for Key {
    fn drop(&mut self) {
        let i = self.inner.get_mut();
        if self.counted { if let Some(u) = USERS.lock().get_mut(&i.uid) { u.0 -= 1; u.1 -= i.cost as i64; } }
        if let Data::Bytes(b) | Data::Encrypted(_, _, b, _) = &mut i.data { kdf::wipe(b); }
    }
}

/// What a task has: the ring of its thread, of its process (its threads share it), of
/// its session, and where request_key puts what it finds.
#[derive(Default)]
pub struct Mine { thread: Option<Arc<Key>>, process: Arc<Mutex<Option<Arc<Key>>>>, session: Option<Arc<Key>>, dest: i32 }
impl Mine {
    pub fn inherit(&self, thread: bool) -> Mine { Mine { thread: None, process: if thread { self.process.clone() } else { Default::default() }, session: self.session.clone(), dest: self.dest } }
    /// It runs another program.
    pub fn exec(&mut self) { self.thread = None; self.process = Default::default(); }
    /// setfsuid and the like: the ring of the thread goes with it.
    pub fn owner(&self, uid: u32, gid: u32) { if let Some(t) = &self.thread { let mut i = t.inner.lock(); if i.uid != uid && t.counted { let c = i.cost as i64; let mut u = USERS.lock(); if let Some(o) = u.get_mut(&i.uid) { o.0 -= 1; o.1 -= c; } let n = u.entry(uid).or_default(); n.0 += 1; n.1 += c; } i.uid = uid; i.gid = gid; } }
}

fn ns_of(n: &UserNsRef) -> u64 { n.as_ref().map_or(0, |n| Arc::as_ptr(n) as u64) }
fn now() -> u64 { crate::arch::pit::uptime_ms() }

fn quota(uid: u32, keys: i64, bytes: i64) -> Result<(), i64> {
    let (mk, mb) = if uid == 0 { (knobs::KEYS_ROOT.get(), knobs::KEY_BYTES_ROOT.get()) } else { (knobs::KEYS.get(), knobs::KEY_BYTES.get()) };
    let mut u = USERS.lock(); let e = u.entry(uid).or_default();
    if keys > 0 && e.0 + keys > mk || bytes > 0 && e.1 + bytes > mb { return Err(EDQUOT); }
    e.0 += keys; e.1 += bytes; Ok(())
}

impl Key {
    /// `forced`: also when the owner has too many.
    fn make(kind: Type, desc: &str, uid: u32, gid: u32, perm: u32, data: Data, forced: bool) -> Result<Arc<Key>, i64> {
        let cost = desc.len() + 1 + match &data { Data::Bytes(b) => if kind == Type::Big { 16 } else { b.len() }, Data::Encrypted(_, _, b, _) => b.len() + 64, _ => 0 };
        if forced { let mut u = USERS.lock(); let e = u.entry(uid).or_default(); e.0 += 1; e.1 += cost as i64; } else { quota(uid, 1, cost as i64)?; }
        let ns = proc::with_current(|p| ns_of(&p.userns));
        let mut k = Key { id: 0, kind, desc: String::from(desc), ns, counted: true, inner: Mutex::new(Inner { uid, gid, perm, end: 0, revoked: false, dead: false, no: 0, data, cost, only: Only::Any }) };
        let mut all = ALL_KEYS.lock();
        if all.len() > 256 && all.len() % 256 == 0 { all.retain(|_, w| w.strong_count() > 0); }
        loop {
            let mut b = [0; 4]; crate::rng::random_bytes(&mut b); let id = i32::from_le_bytes(b) & 0x7fff_ffff;
            if id < 3 || all.get(&id).is_some_and(|w| w.strong_count() > 0) { continue; }
            k.id = id; let k = Arc::new(k); all.insert(id, Arc::downgrade(&k)); return Ok(k);
        }
    }
    fn ring(desc: &str, uid: u32, gid: u32, perm: u32, forced: bool) -> Result<Arc<Key>, i64> { Key::make(Type::Ring, desc, uid, gid, perm, Data::Ring(Vec::new()), forced) }
    /// Can it be used? (Not whether it says "there is none".)
    fn valid(&self) -> Result<(), i64> { let i = self.inner.lock(); if i.dead { Err(ENOKEY) } else if i.revoked { Err(EKEYREVOKED) } else if i.end != 0 && now() >= i.end { Err(EKEYEXPIRED) } else { Ok(()) } }
    fn may(&self, have: bool, need: u32) -> Result<(), i64> {
        let i = self.inner.lock();
        let who = proc::with_current(|p| { let (u, g) = p.fs_ids.unwrap_or((p.uid, p.gid)); if i.uid == u { USR } else if i.perm >> GRP & ALL != 0 && (i.gid == g || p.groups.contains(&i.gid)) { GRP } else { 0 } });
        let mut m = i.perm >> who; if have { m |= i.perm >> POS; }
        if m & need == need { Ok(()) } else { Err(EACCES) }
    }
    /// What lies in it, without what is gone.
    fn links(&self) -> Option<Vec<Arc<Key>>> {
        let (mut out, mut old) = (None, Vec::new());
        if let Data::Ring(v) = &mut self.inner.lock().data { let mut k = 0; while k < v.len() { if v[k].inner.try_lock().is_some_and(|i| i.dead) { old.push(v.remove(k)); } else { k += 1; } } out = Some(v.clone()); }
        out
    }
    fn is(&self, kind: Type, desc: &str) -> bool { self.kind == kind && self.desc == desc }
    /// Is `k` in here, however deep?
    fn holds(&self, k: &Key, deep: u32) -> Result<bool, i64> {
        for l in self.links().unwrap_or_default() { if l.id == k.id { return Ok(true); } if l.kind == Type::Ring { if deep >= DEEP { return Err(ELOOP); } if l.holds(k, deep + 1)? { return Ok(true); } } }
        Ok(false)
    }
    /// Put `k` in: what had its type and name goes.
    fn link(self: &Arc<Key>, k: &Arc<Key>) -> Result<(), i64> {
        if self.kind != Type::Ring { return Err(ENOTDIR); }
        if k.kind == Type::Ring && (k.id == self.id || k.holds(self, 0)?) { return Err(EDEADLK); }
        let only = self.inner.lock().only.clone();
        match only { Only::Any => {} Only::Nothing => return Err(EPERM), Only::Trusted | Only::Signed(_) => return Err(if k.kind == Type::Asym { ENOKEY } else { EOPNOTSUPP }) }
        self.put(k)
    }
    fn put(self: &Arc<Key>, k: &Arc<Key>) -> Result<(), i64> {
        self.links();
        let old; let mut i = self.inner.lock(); let uid = i.uid;
        let Data::Ring(v) = &mut i.data else { return Err(ENOTDIR) };
        if let Some(at) = v.iter().position(|l| l.is(k.kind, &k.desc) && l.ns == k.ns) { old = Some(core::mem::replace(&mut v[at], k.clone())); }
        else { if self.counted { quota(uid, 0, 4)?; } v.push(k.clone()); i.cost += 4; old = None; }
        drop(i); drop(old); Ok(())
    }
    fn unlink(&self, k: &Key) -> Result<(), i64> {
        let old = { let mut i = self.inner.lock(); let uid = i.uid; let Data::Ring(v) = &mut i.data else { return Err(ENOTDIR) }; let at = v.iter().position(|l| l.id == k.id).ok_or(ENOENT)?; let o = v.remove(at); i.cost -= 4; if self.counted { let _ = quota(uid, 0, -4); } o };
        drop(old); Ok(())
    }
    fn set(&self, data: Data) -> Result<(), i64> {
        let old = { let mut i = self.inner.lock(); let len = |d: &Data| match d { Data::Bytes(b) => if self.kind == Type::Big { 16 } else { b.len() }, Data::Encrypted(_, _, b, _) => b.len() + 64, _ => 0 } as i64;
            let more = len(&data) - len(&i.data); if self.counted { quota(i.uid, 0, more)?; } i.cost = (i.cost as i64 + more) as usize; i.no = 0; i.end = 0; core::mem::replace(&mut i.data, data) };
        drop(old); Ok(())
    }
}

/// Look for a key in a ring and in the rings that lie in it. Err(EAGAIN): it is not there.
fn seek(ring: &Arc<Key>, have: bool, kind: Type, desc: &str, ns: u64, deep: u32, any: bool) -> Result<Arc<Key>, i64> {
    let mut said = EAGAIN; let l = ring.links().ok_or(ENOTDIR)?;
    if deep == 0 { ring.may(have, SEARCH)?; }
    for k in l.iter().filter(|k| k.is(kind, desc) && k.ns == ns) {
        if !any { if let Err(e) = k.valid() { said = if e == EKEYEXPIRED { e } else { EKEYREVOKED }; continue; } }
        if k.may(have, SEARCH).is_err() { said = EACCES; continue; }
        let no = k.inner.lock().no; if no != 0 && !any { said = no; continue; }
        return Ok(k.clone());
    }
    if deep < DEEP { for k in l.iter().filter(|k| k.kind == Type::Ring) { if k.valid().is_err() || k.may(have, SEARCH).is_err() { continue; } match seek(k, have, kind, desc, ns, deep + 1, any) { Ok(k) => return Ok(k), Err(EAGAIN) => {} Err(e) => said = e } } }
    Err(said)
}
/// The rings a task looks into, one after the other.
fn own_rings() -> Vec<Arc<Key>> {
    let (t, p, s) = proc::with_current(|p| (p.keys.thread.clone(), p.keys.process.lock().clone(), p.keys.session.clone()));
    let s = s.or_else(|| users_ring(1).ok()); t.into_iter().chain(p).chain(s).collect()
}
fn seek_own(kind: Type, desc: &str, ns: u64) -> Result<Arc<Key>, i64> {
    let (mut ret, mut err) = (0, EAGAIN);
    for r in own_rings() { match seek(&r, true, kind, desc, ns, 0, false) { Ok(k) => return Ok(k), Err(EAGAIN) => if ret == 0 { ret = EAGAIN; }, Err(e @ (ENOKEY | EKEYREVOKED | EKEYEXPIRED | EKEYREJECTED)) => ret = e, Err(e) => err = e } }
    Err(if ret != 0 { ret } else { err })
}
/// Does the task come to this key over its own rings?
fn possessed(k: &Arc<Key>) -> bool {
    fn within(r: &Arc<Key>, k: &Arc<Key>, deep: u32) -> bool {
        if r.may(true, SEARCH).is_err() { return false; }
        for l in r.links().unwrap_or_default() { if l.id == k.id { return l.may(true, SEARCH).is_ok(); } if l.kind == Type::Ring && deep < DEEP && l.valid().is_ok() && within(&l, k, deep + 1) { return true; } }
        false
    }
    own_rings().iter().any(|r| r.id == k.id || within(r, k, 0))
}

/// The ring of the user (0), of the user's sessions (1).
fn users_ring(which: u8) -> Result<Arc<Key>, i64> {
    let (uid, gid, ns, shown) = proc::with_current(|p| (p.ruid, p.rgid, ns_of(&p.userns), cred::show_id(&p.userns, p.ruid, false)));
    if let Some(k) = RINGS.lock().get(&(ns, uid, which)) { if k.valid().is_ok() { return Ok(k.clone()); } }
    let perm = (ALL & !SETATTR) << POS | ALL << USR;
    let k = Key::ring(&format!("{}.{}", if which == 0 { "_uid" } else { "_uid_ses" }, shown), uid, gid, perm, true)?;
    if which == 1 { let u = users_ring(0)?; k.put(&u)?; }
    let old = RINGS.lock().insert((ns, uid, which), k.clone()); drop(old); Ok(k)
}
fn new_session(name: Option<&str>) -> Result<Arc<Key>, i64> {
    let (uid, gid, ns, had) = proc::with_current(|p| { let (u, g) = p.fs_ids.unwrap_or((p.uid, p.gid)); (u, g, ns_of(&p.userns), p.keys.session.is_some()) });
    let k = match name {
        None => Key::ring("_ses", uid, gid, ALL << POS | (VIEW | READ) << USR, !had)?,
        Some(n) => {
            let l: Vec<Arc<Key>> = ALL_KEYS.lock().values().filter_map(|w| w.upgrade()).collect();
            match l.into_iter().find(|k| k.is(Type::Ring, n) && k.ns == ns && k.valid().is_ok() && k.may(false, SEARCH).is_ok()) { Some(k) => k, None => Key::ring(n, uid, gid, ALL << POS | (VIEW | READ | LINK) << USR, false)? }
        }
    };
    let old = proc::with_current(|p| p.keys.session.replace(k.clone())); drop(old); Ok(k)
}
fn small_ring(thread: bool) -> Result<Arc<Key>, i64> {
    let (uid, gid) = creds(); let k = Key::ring(if thread { "_tid" } else { "_pid" }, uid, gid, ALL << POS | VIEW << USR, true)?;
    proc::with_current(|p| if thread { p.keys.thread = Some(k.clone()); } else { *p.keys.process.lock() = Some(k.clone()); }); Ok(k)
}

/// The key a number means, and whether the task possesses it. `make`: a ring that is not
/// there yet is made; `partial`: also one that has ended or says that there is none.
fn find(id: i32, make: bool, partial: bool, need: u32) -> Result<(Arc<Key>, bool), i64> {
    let (k, have) = match id {
        -1 | -2 => { let t = id == -1; let k = proc::with_current(|p| if t { p.keys.thread.clone() } else { p.keys.process.lock().clone() }); (match k { Some(k) => k, None if make => small_ring(t)?, None => return Err(ENOKEY) }, true) }
        -3 => { let s = proc::with_current(|p| p.keys.session.clone()); let of_user = users_ring(1)?;
            (match s { Some(s) if !(make && s.id == of_user.id) => s, _ if make => new_session(None)?, _ => { proc::with_current(|p| p.keys.session = Some(of_user.clone())); of_user } }, true) }
        -4 => (users_ring(0)?, true), -5 => (users_ring(1)?, true),
        -6 => return Err(EINVAL), -7 | -8 => return Err(ENOKEY),
        i if i < 1 => return Err(EINVAL),
        i => { let k = ALL_KEYS.lock().get(&i).and_then(|w| w.upgrade()).ok_or(ENOKEY)?; let h = possessed(&k); (k, h) }
    };
    if !partial { k.valid()?; }
    if need != 0 { k.may(have, need)?; }
    Ok((k, have))
}

// ------------------------------------------------------------ what is in a key

fn hex(b: &[u8]) -> String { b.iter().map(|x| format!("{x:02x}")).collect() }
fn unhex(s: &str) -> Option<Vec<u8>> { if s.len() % 2 != 0 || !s.is_ascii() { return None; } (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect() }

/// The master key of an encrypted one ("user:NAME"; there is no TPM for "trusted:").
fn master(name: &str) -> Result<Vec<u8>, i64> {
    let n = name.strip_prefix("user:").ok_or(if name.starts_with("trusted:") { ENOKEY } else { EINVAL })?;
    let k = seek_own(Type::User, n, proc::with_current(|p| ns_of(&p.userns))).or_else(|_| seek_own(Type::User, name, proc::with_current(|p| ns_of(&p.userns)))).map_err(|_| ENOKEY)?;
    let i = k.inner.lock(); if let Data::Bytes(b) = &i.data { Ok(b.clone()) } else { Err(ENOKEY) }
}
fn derived(what: &str, m: &[u8]) -> [u8; 32] { let mut b = Vec::from(what.as_bytes()); b.push(0); b.resize(b.len().max(what.len() + 1), 0); b.extend_from_slice(m); if b.len() < 32 { b.resize(32, 0); } aes::sha256(&b) }
fn hmac(key: &[u8], data: &[u8]) -> [u8; 32] {
    let mut k = [0u8; 64]; if key.len() > 64 { k[..32].copy_from_slice(&aes::sha256(key)); } else { k[..key.len()].copy_from_slice(key); }
    let mut a: Vec<u8> = k.iter().map(|x| x ^ 0x36).collect(); a.extend_from_slice(data); let h = aes::sha256(&a);
    let mut a: Vec<u8> = k.iter().map(|x| x ^ 0x5c).collect(); a.extend_from_slice(&h); aes::sha256(&a)
}
/// "new [FORMAT] MASTER LENGTH [SECRET]", "load [FORMAT] MASTER LENGTH BLOB", "update MASTER"
fn encrypted(text: &[u8]) -> Result<Data, i64> {
    let s = core::str::from_utf8(text).map_err(|_| EINVAL)?.trim_end_matches('\0'); let mut w = s.split_ascii_whitespace();
    let verb = w.next().ok_or(EINVAL)?; let mut next = w.next().ok_or(EINVAL)?;
    let format = if matches!(next, "default" | "ecryptfs" | "enc32") { let f = next; next = w.next().ok_or(EINVAL)?; f } else { "default" };
    if !next.starts_with("user:") && !next.starts_with("trusted:") || next.ends_with(':') { return Err(EINVAL); }
    let len: usize = w.next().ok_or(EINVAL)?.parse().map_err(|_| EINVAL)?; let rest = w.next();
    if !(20..=4096).contains(&len) || format == "ecryptfs" && len != 64 || format == "enc32" && len != 32 { return Err(EINVAL); }
    match verb {
        "new" => {
            let secret = match rest { Some(h) => { let b = unhex(h).ok_or(EINVAL)?; if b.len() != len { return Err(EINVAL); } b } None => { let mut b = vec![0; len]; crate::rng::random_bytes(&mut b); b } };
            master(next)?; let mut iv = [0; 16]; crate::rng::random_bytes(&mut iv); Ok(Data::Encrypted(String::from(format), String::from(next), secret, iv))
        }
        "load" => {
            let b = unhex(rest.ok_or(EINVAL)?).ok_or(EINVAL)?; let full = len.div_ceil(16) * 16; if b.len() != 16 + full + 32 { return Err(EINVAL); }
            let m = master(next)?; let (iv, mut enc) = (<[u8; 16]>::try_from(&b[..16]).unwrap(), Vec::from(&b[16..16 + full]));
            if hmac(&derived("AUTH_KEY", &m), &blob(format, next, len, &iv, &enc)) != b[16 + full..] { return Err(EINVAL); }
            aes::cbc(&aes::Aes::new(&derived("ENC_KEY", &m), false).ok_or(EINVAL)?, iv, &mut enc, true); enc.truncate(len);
            Ok(Data::Encrypted(String::from(format), String::from(next), enc, iv))
        }
        _ => Err(EINVAL),
    }
}
fn blob(format: &str, name: &str, len: usize, iv: &[u8], enc: &[u8]) -> Vec<u8> { let mut b = format!("{format}\0{name}\0{len}\0").into_bytes(); b.extend_from_slice(iv); b.extend_from_slice(enc); b }

/// One part of DER: what it is, what is in it, what follows.
fn der(b: &[u8]) -> Option<(u8, &[u8], &[u8])> {
    let (&t, &l) = (b.first()?, b.get(1)?); let (len, at) = if l < 0x80 { (l as usize, 2) } else { let n = (l & 0x7f) as usize; if n == 0 || n > 4 { return None; } (b.get(2..2 + n)?.iter().fold(0, |a, x| a << 8 | *x as usize), 2 + n) };
    Some((t, b.get(at..at + len)?, &b[at + len..]))
}
const RSA_OID: [u8; 9] = [0x2a, 0x86, 0x48, 0x86, 0xf7, 0x0d, 1, 1, 1];
/// A certificate (X.509) or a private key (PKCS #8) with RSA: the key, and a name for it.
fn asymmetric(b: &[u8]) -> Result<(Data, String), i64> { asym(b).ok_or(EBADMSG) }
fn asym(b: &[u8]) -> Option<(Data, String)> {
    let (0x30, outer, _) = der(b)? else { return None };
    let first = der(outer)?; let strip = |n: &[u8]| Vec::from(&n[n.iter().take_while(|x| **x == 0).count()..]);
    let id = |n: &[u8]| hex(&kdf::hash(kdf::Hash::named("sha256").unwrap(), n)[..4]);
    if first.0 == 2 {
        // version, algorithm, OCTET STRING of { version, n, e, d, ... }
        let (0x30, alg, rest) = der(first.2)? else { return None }; if der(alg)?.1 != RSA_OID { return None; }
        let (4, inner, _) = der(rest)? else { return None }; let (0x30, key, _) = der(inner)? else { return None };
        let n = strip(der(der(key)?.2)?.1); let name = id(&n); return Some((Data::Rsa(Rsa { n, private: true }), name));
    }
    if first.0 != 0x30 { return None; }
    // the certificate: [0] version, serial, algorithm, issuer, validity, subject, key
    let mut p = first.1; let mut part = der(p)?; if part.0 == 0xa0 { p = part.2; part = der(p)?; } let serial = part.1;
    for _ in 0..4 { part = der(part.2)?; } let subject = part.1; let (0x30, spki, _) = der(part.2)? else { return None };
    let (0x30, alg, rest) = der(spki)? else { return None }; if der(alg)?.1 != RSA_OID { return None; }
    let (3, bits, _) = der(rest)? else { return None }; let (0x30, key, _) = der(bits.get(1..)?)? else { return None };
    let n = strip(der(key)?.1); let mut cn = String::new(); let mut s = subject;
    while let Some((0x31, set, more)) = der(s) { s = more; if let Some((0x30, pair, _)) = der(set) { if let Some((6, oid, v)) = der(pair) { if oid == [0x55, 4, 3] { if let Some((_, t, _)) = der(v) { cn = String::from_utf8_lossy(t).into_owned(); } } } } }
    Some((Data::Rsa(Rsa { n, private: false }), format!("{cn}: {}", hex(serial))))
}
/// What add_key was given, made into what a key of this type holds.
fn prepare(kind: Type, desc: &str, b: Vec<u8>) -> Result<(Data, Option<String>), i64> {
    Ok(match kind {
        Type::Ring => if b.is_empty() { (Data::Ring(Vec::new()), None) } else { return Err(EINVAL) },
        Type::User | Type::Logon => { if b.is_empty() || b.len() > 32767 || kind == Type::Logon && desc.find(':').map_or(true, |i| i == 0) { return Err(EINVAL); } (Data::Bytes(b), None) }
        Type::Big => if b.is_empty() || b.len() > 1 << 20 { return Err(EINVAL) } else { (Data::Bytes(b), None) },
        Type::Asym => { let (d, n) = asymmetric(&b)?; (d, Some(n)) }
        Type::Encrypted => (encrypted(&b)?, None),
    })
}

// ------------------------------------------------------------ the three calls

fn type_arg(p: u64) -> Result<String, i64> { let s = ustr_max(p, 32, EINVAL)?; if s.is_empty() || s.len() >= 32 { Err(EINVAL) } else if s.starts_with('.') { Err(EPERM) } else { Ok(s) } }
fn text_arg(p: u64) -> Result<String, i64> { ustr_max(p, 4096, EINVAL) }

fn add_key(ty: u64, desc: u64, data: u64, len: usize, ring: i32) -> Result<i64, i64> {
    if len > (1 << 20) - 1 { return Err(EINVAL); }
    let ty = type_arg(ty)?; let mut desc = if desc != 0 { text_arg(desc)? } else { String::new() };
    if desc.starts_with('.') && ty.starts_with("keyring") { return Err(EPERM); }
    let bytes = if len > 0 { Vec::from(uslice(data, len)?) } else { Vec::new() };
    let (ring, have) = find(ring, true, false, WRITE)?;
    let kind = Type::named(&ty).ok_or(ENODEV)?; if ring.kind != Type::Ring { return Err(ENOTDIR); }
    let (what, name) = prepare(kind, &desc, bytes)?; if desc.is_empty() { desc = name.ok_or(EINVAL)?; }
    let (uid, gid) = creds(); let ns = proc::with_current(|p| ns_of(&p.userns));
    let only = ring.inner.lock().only.clone();
    match only { Only::Any => {} Only::Nothing => return Err(EPERM), _ => return Err(if kind == Type::Asym { ENOKEY } else { EOPNOTSUPP }) }
    if kind.updates() { if let Some(k) = ring.links().unwrap_or_default().into_iter().find(|k| k.is(kind, &desc) && k.ns == ns && { let i = k.inner.lock(); !i.revoked && !i.dead }) { k.may(have, WRITE)?; k.set(what)?; return Ok(k.id as i64); } }
    let perm = (VIEW | SEARCH | LINK | SETATTR | if kind.reads() { READ } else { 0 } | if kind == Type::Ring || kind.updates() { WRITE } else { 0 }) << POS | VIEW << USR;
    let k = Key::make(kind, &desc, uid, gid, perm, what, false)?; ring.put(&k)?; Ok(k.id as i64)
}

/// Where request_key puts what it was not told a ring for.
fn usual_dest() -> Result<Arc<Key>, i64> {
    let (d, t, p, s) = proc::with_current(|p| (p.keys.dest, p.keys.thread.clone(), p.keys.process.lock().clone(), p.keys.session.clone()));
    let first = |v: [Option<Arc<Key>>; 3]| v.into_iter().flatten().next();
    let k = match d { 1 => t, 2 => p, 3 => s, 4 => Some(users_ring(0)?), 5 => None, _ => first([t, p, s]) };
    let k = match k { Some(k) => k, None => users_ring(1)? }; if d != 0 || true { k.may(true, WRITE)?; } Ok(k)
}
fn request_key(ty: u64, desc: u64, info: u64, dest: i32) -> Result<i64, i64> {
    let ty = type_arg(ty)?; let desc = text_arg(desc)?; let info = if info != 0 { Some(text_arg(info)?) } else { None };
    let dest = if dest != 0 { Some(find(dest, true, false, WRITE)?.0) } else { None };
    let kind = Type::named(&ty).ok_or(ENOKEY)?; let ns = proc::with_current(|p| ns_of(&p.userns));
    match seek_own(kind, &desc, ns) {
        Ok(k) => { if let Some(d) = dest { k.may(true, LINK)?; d.link(&k)?; } Ok(k.id as i64) }
        Err(EAGAIN) if info.is_none() => Err(ENOKEY),
        Err(EAGAIN) => {
            // nobody to ask (/sbin/request-key): that there is none is remembered for a minute
            let d = match dest { Some(d) => d, None => usual_dest()? }; let (uid, gid) = creds();
            let perm = (VIEW | SEARCH | LINK | SETATTR | if kind.reads() { READ } else { 0 } | if kind == Type::Ring || kind.updates() { WRITE } else { 0 }) << POS | VIEW << USR;
            let k = Key::make(kind, &desc, uid, gid, perm, Data::None, false)?;
            { let mut i = k.inner.lock(); i.no = ENOKEY; i.end = now() + 60_000; } d.link(&k)?; Err(ENOKEY)
        }
        Err(e) => Err(e),
    }
}

/// Give `b` to a program that has room for `len`, all or nothing; how long it is.
fn give(to: u64, len: usize, b: &[u8]) -> Result<i64, i64> { if to != 0 && len >= b.len() && !b.is_empty() { put_bytes(to, b)?; } Ok(b.len() as i64) }

fn read(id: i32, to: u64, len: usize) -> Result<i64, i64> {
    let (k, have) = find(id, false, false, 0).map_err(|e| if e == EINVAL { e } else { if e == EKEYREVOKED || e == EKEYEXPIRED { e } else { ENOKEY } })?;
    let no = k.inner.lock().no; if no != 0 { return Err(no); }
    if k.may(have, READ).is_err() && !have { return Err(EACCES); }
    if !k.kind.reads() { return Err(EOPNOTSUPP); }
    if k.kind == Type::Ring { let b: Vec<u8> = k.links().unwrap_or_default().iter().flat_map(|l| l.id.to_le_bytes()).collect(); return give(to, len, &b); }
    let b = match &k.inner.lock().data {
        Data::Bytes(b) => b.clone(),
        Data::Encrypted(f, name, secret, iv) => (f.clone(), name.clone(), secret.clone(), *iv).into_text()?,
        _ => return Err(EKEYREVOKED),
    };
    give(to, len, &b)
}
trait IntoText { fn into_text(self) -> Result<Vec<u8>, i64>; }
impl IntoText for (String, String, Vec<u8>, [u8; 16]) {
    fn into_text(self) -> Result<Vec<u8>, i64> {
        let (f, name, mut b, iv) = self; let len = b.len(); let m = master(&name)?; b.resize(len.div_ceil(16) * 16, 0);
        aes::cbc(&aes::Aes::new(&derived("ENC_KEY", &m), false).ok_or(EINVAL)?, iv, &mut b, false); let h = hmac(&derived("AUTH_KEY", &m), &blob(&f, &name, len, &iv, &b));
        Ok(format!("{f} {name} {len} {}{}{}", hex(&iv), hex(&b), hex(&h)).into_bytes())
    }
}

/// base^exp mod n, big-endian numbers, as long as n.
fn power(base: &[u8], exp: &[u8], n: &[u8]) -> Vec<u8> {
    let w = n.len().div_ceil(8); let load = |b: &[u8]| { let mut v = vec![0u64; w.max(b.len().div_ceil(8))]; for (i, x) in b.iter().rev().enumerate() { v[i / 8] |= (*x as u64) << (i % 8 * 8); } v };
    let m = load(n); let m = &m[..w];
    // a*2+bit mod m, on w words and a carry
    let shift = |a: &mut [u64], bit: u64| { let mut c = bit; for x in a.iter_mut() { let t = *x >> 63; *x = *x << 1 | c; c = t; } if c != 0 || !less(a, m) { sub(a, m); } };
    let mut inv = 1u64; for _ in 0..6 { inv = inv.wrapping_mul(2u64.wrapping_sub(m[0].wrapping_mul(inv))); } let inv = inv.wrapping_neg();
    let mont = |a: &[u64], b: &[u64]| -> Vec<u64> {
        let mut t = vec![0u64; w + 2];
        for i in 0..w {
            let mut c = 0u128; for j in 0..w { let x = t[j] as u128 + a[i] as u128 * b[j] as u128 + c; t[j] = x as u64; c = x >> 64; } let x = t[w] as u128 + c; t[w] = x as u64; t[w + 1] = (x >> 64) as u64;
            let q = t[0].wrapping_mul(inv); let mut c = (t[0] as u128 + q as u128 * m[0] as u128) >> 64; for j in 1..w { let x = t[j] as u128 + q as u128 * m[j] as u128 + c; t[j - 1] = x as u64; c = x >> 64; } let x = t[w] as u128 + c; t[w - 1] = x as u64; t[w] = t[w + 1] + (x >> 64) as u64;
        }
        let over = t[w] != 0; t.truncate(w); if over || !less(&t, m) { sub(&mut t, m); } t
    };
    let mut one = vec![0u64; w]; one[0] = 1; if w == 1 && m[0] == 1 { return vec![0; n.len()]; } for _ in 0..64 * w { shift(&mut one, 0); }
    let mut b = vec![0u64; w]; for x in base { for k in (0..8).rev() { shift(&mut b, (x >> k & 1) as u64); } } for _ in 0..64 * w { shift(&mut b, 0); }
    let mut r = one; for x in exp { for k in (0..8).rev() { r = mont(&r, &r); if x >> k & 1 != 0 { r = mont(&r, &b); } } }
    let mut u = vec![0u64; w]; u[0] = 1; let r = mont(&r, &u); (0..n.len()).rev().map(|i| (r[i / 8] >> (i % 8 * 8)) as u8).collect()
}
fn less(a: &[u64], b: &[u64]) -> bool { for i in (0..a.len()).rev() { if a[i] != b[i] { return a[i] < b[i]; } } false }
fn sub(a: &mut [u64], b: &[u64]) { let mut c = false; for i in 0..a.len() { let (x, p) = a[i].overflowing_sub(b[i]); let (x, q) = x.overflowing_sub(c as u64); a[i] = x; c = p | q; } }

/// What a "user" key holds, for a number of KEYCTL_DH_COMPUTE.
fn number(id: i32) -> Result<Vec<u8>, i64> {
    let (k, _) = find(id, false, false, READ).map_err(|_| ENOKEY)?; if k.kind != Type::User { return Err(EOPNOTSUPP); }
    let i = k.inner.lock(); if let Data::Bytes(b) = &i.data { Ok(b.clone()) } else { Err(ENOKEY) }
}
fn dh(params: u64, to: u64, len: usize, kdf_at: u64) -> Result<i64, i64> {
    if params == 0 || to == 0 && len != 0 { return Err(EINVAL); }
    let [private, prime, base] = get::<[i32; 3]>(params)?;
    let kd = if kdf_at != 0 { let k = get::<[u64; 7]>(kdf_at)?; let (n, spare) = (k[2] as u32 as usize, [k[2] >> 32, k[3], k[4], k[5], k[6]]); if spare.iter().any(|x| *x != 0) { return Err(EINVAL); } if len > 1024 || n > 64 { return Err(EMSGSIZE); }
        let h = ustr_max(k[0], 128, EINVAL)?; let h = kdf::Hash::named(&h).ok_or(ENOENT)?; if len % h.size() != 0 && false { return Err(EINVAL); } Some((h, if n > 0 { Vec::from(uslice(k[1], n)?) } else { Vec::new() })) } else { None };
    let p = number(prime)?; let g = number(base)?; let x = number(private)?;
    let p = &p[p.iter().take_while(|x| **x == 0).count()..]; if p.len() < 64 || p.len() > 1024 || p[p.len() - 1] & 1 == 0 { return Err(EINVAL); }
    if kd.is_none() { if len == 0 { return Ok(p.len() as i64); } if len < p.len() { return Err(EOVERFLOW); } }
    let mut z = power(&g, &x, p);
    let n = match kd { None => { put_bytes(to, &z)?; z.len() } Some((h, info)) => { let mut out = Vec::new(); let mut c = 1u32; while out.len() < len { let mut b = Vec::from(c.to_be_bytes()); b.extend_from_slice(&z); b.extend_from_slice(&info); out.extend_from_slice(&kdf::hash(h, &b)); kdf::wipe(&mut b); c += 1; } put_bytes(to, &out[..len])?; len } };
    kdf::wipe(&mut z); Ok(n as i64)
}
/// Size of the key in bits, what can be done with it, the largest sizes.
fn pkey_query(id: i32, info: u64, to: u64) -> Result<i64, i64> {
    let info = if info != 0 { text_arg(info)? } else { String::new() }; let (k, _) = find(id, false, false, SEARCH)?;
    let i = k.inner.lock(); let Data::Rsa(r) = &i.data else { return Err(EOPNOTSUPP) };
    let (mut enc, mut _hash) = ("raw", ""); for w in info.split_ascii_whitespace() { match w.split_once('=') { Some(("enc", e)) if !e.is_empty() => enc = e, Some(("hash", h)) if !h.is_empty() => _hash = h, _ => return Err(EINVAL) } } if !matches!(enc, "raw" | "pkcs1") { return Err(ENOENT); }
    let n = r.n.len() as u16; let bits = r.n.len() as u32 * 8 - r.n[0].leading_zeros();
    let mut o = [0u8; 48]; o[..4].copy_from_slice(&(if r.private { 1 | 2 | 4 | 8u32 } else { 1 | 8 }).to_le_bytes()); o[4..8].copy_from_slice(&bits.to_le_bytes()); for a in [8, 10, 12, 14] { o[a..a + 2].copy_from_slice(&n.to_le_bytes()); }
    drop(i); put(to, o)?; Ok(0)
}

fn admin() -> bool { capable(CAP_SYS_ADMIN) }

fn keyctl(op: i32, a: u64, b: u64, c: u64, d: u64) -> Result<i64, i64> {
    let ns = || proc::with_current(|p| ns_of(&p.userns));
    Ok(match op {
        0 => find(a as i32, b as i32 != 0, false, SEARCH)?.0.id as i64,
        1 => { let n = if a != 0 { let n = text_arg(a)?; if n.starts_with('.') { return Err(EPERM); } Some(n) } else { None }; new_session(n.as_deref())?.id as i64 }
        2 => {
            if c > 4096 { return Err(EINVAL); } let bytes = if c > 0 { Vec::from(uslice(b, c as usize)?) } else { Vec::new() };
            let (k, _) = find(a as i32, false, false, WRITE)?; if !k.kind.updates() { return Err(EOPNOTSUPP); }
            let what = if k.kind == Type::Encrypted { let s = core::str::from_utf8(&bytes).map_err(|_| EINVAL)?; let n = s.trim_end_matches('\0').strip_prefix("update ").ok_or(EINVAL)?.trim(); master(n)?; let i = k.inner.lock(); let Data::Encrypted(f, _, x, iv) = &i.data else { return Err(ENOKEY) }; Data::Encrypted(f.clone(), String::from(n), x.clone(), *iv) } else { prepare(k.kind, &k.desc, bytes)?.0 };
            k.set(what)?; 0
        }
        3 => { let (k, _) = match find(a as i32, false, false, WRITE) { Err(EACCES) => find(a as i32, false, false, SETATTR)?, r => r? }; let old = { let mut i = k.inner.lock(); i.revoked = true; if k.kind == Type::Ring { core::mem::replace(&mut i.data, Data::Ring(Vec::new())) } else { if let Data::Bytes(b) = &mut i.data { kdf::wipe(b); } core::mem::replace(&mut i.data, Data::None) } }; drop(old); 0 }
        4 => {
            let (uid, gid) = (b as u32, c as u32); if uid == !0 && gid == !0 { return Ok(0); }
            let to = |id: u32, g: bool| if id == !0 { Ok(None) } else { cred::real_id(id, g).map(Some).ok_or(EINVAL) }; let (uid, gid) = (to(uid, false)?, to(gid, true)?);
            let (k, _) = find(a as i32, true, true, SETATTR)?; let mut i = k.inner.lock();
            if !admin() { if uid.is_some_and(|u| u != i.uid) || gid.is_some_and(|g| g != i.gid && !proc::with_current(|p| p.in_group(g))) { return Err(EACCES); } }
            if let Some(u) = uid.filter(|u| *u != i.uid) { quota(u, 1, i.cost as i64)?; let _ = quota(i.uid, -1, -(i.cost as i64)); i.uid = u; } if let Some(g) = gid { i.gid = g; } 0
        }
        5 => { let perm = b as u32; if perm & !0x3f3f_3f3f != 0 { return Err(EINVAL); } let (k, _) = find(a as i32, true, true, SETATTR)?; let mut i = k.inner.lock(); if i.uid != creds().0 && !admin() { return Err(EACCES); } i.perm = perm; 0 }
        6 => { let (k, _) = find(a as i32, false, true, VIEW)?; let s = { let i = k.inner.lock(); let (u, g) = cred::view_ids(i.uid, i.gid); format!("{};{};{};{:08x};{}\0", k.kind.name(), u as i32, g as i32, i.perm, k.desc) }; give(b, c as usize, s.as_bytes())? }
        7 => { let (k, _) = find(a as i32, true, false, WRITE)?; if k.kind != Type::Ring { return Err(ENOTDIR); } let old = { let mut i = k.inner.lock(); let n = if let Data::Ring(v) = &i.data { v.len() } else { 0 }; let _ = quota(i.uid, 0, -(4 * n as i64)); i.cost -= 4 * n; core::mem::replace(&mut i.data, Data::Ring(Vec::new())) }; drop(old); 0 }
        8 => { let (r, _) = find(b as i32, true, false, WRITE)?; let (k, _) = find(a as i32, true, false, LINK)?; r.link(&k)?; 0 }
        9 => { let (r, _) = find(b as i32, false, false, WRITE)?; let (k, _) = find(a as i32, false, true, 0)?; r.unlink(&k)?; 0 }
        10 => {
            let ty = type_arg(b)?; let desc = text_arg(c)?; let (r, have) = find(a as i32, false, false, SEARCH)?; let dest = if d as i32 != 0 { Some(find(d as i32, true, false, WRITE)?.0) } else { None };
            let kind = Type::named(&ty).ok_or(ENOKEY)?; let k = seek(&r, have, kind, &desc, ns(), 0, false).map_err(|e| if e == EAGAIN { ENOKEY } else { e })?;
            if let Some(t) = dest { k.may(have, LINK)?; t.link(&k)?; } k.id as i64
        }
        11 => read(a as i32, b, c as usize)?,
        // instantiate, negate, reject, instantiate from pieces: only who was asked for a key may
        12 | 13 | 19 | 20 => { if op == 19 { let e = c as i32; if !(1..4096).contains(&e) || (512..=516).contains(&e) { return Err(EINVAL); } } return Err(EPERM) }
        14 => { let old = proc::with_current(|p| p.keys.dest); let to = a as i32; match to { -1 => {} 1 | 2 => { find(-to, true, false, 0)?; } 0 | 3 | 4 | 5 | 7 => {} _ => return Err(EINVAL) } if to != -1 { proc::with_current(|p| p.keys.dest = to); } old as i64 }
        15 => { let (k, _) = find(a as i32, true, true, SETATTR)?; let mut i = k.inner.lock(); i.end = if b as u32 == 0 { 0 } else { now() + b as u32 as u64 * 1000 }; 0 }
        16 => { let id = a as i32; if id < 0 { return Err(EINVAL); } if id == 0 { 0 } else { return Err(ENOKEY) } }
        17 => { find(a as i32, false, true, VIEW).map_err(|e| if e == EACCES { ENOKEY } else { e })?; if b != 0 && c > 0 { put_bytes(b, &[0])?; } 1 }
        18 => {
            let (s, me, ids, parent) = proc::with_current(|p| (p.keys.session.clone(), p.tgid, [p.uid, p.ruid, p.suid, p.gid, p.rgid, p.cred.sgid], p.ppid)); let s = match s { Some(s) => s, None => users_ring(1)? }; s.may(true, LINK)?;
            let owner = s.inner.lock().uid; let mut l = proc::PROCS.lock(); let p = l.get_mut(&parent).ok_or(EPERM)?; if parent <= 1 || me <= 1 || p.kthread { return Err(EPERM); }
            if [p.uid, p.ruid, p.suid, p.gid, p.rgid, p.cred.sgid] != ids || owner != ids[0] || p.keys.session.as_ref().is_some_and(|k| k.inner.lock().uid != ids[0]) { return Err(EPERM); }
            let old = p.keys.session.replace(s); drop(l); drop(old); 0
        }
        21 => { let (k, _) = find(a as i32, false, false, SEARCH)?; let old = { let mut i = k.inner.lock(); i.dead = true; core::mem::replace(&mut i.data, if k.kind == Type::Ring { Data::Ring(Vec::new()) } else { Data::None }) }; drop(old); 0 }
        22 => {
            let uid = if a as u32 == !0 { proc::with_current(|p| p.ruid) } else { cred::real_id(a as u32, false).ok_or(EINVAL)? }; if uid != proc::with_current(|p| p.ruid) && uid != effective().0 && !cred::own_capable(cred::CAP_SETUID) { return Err(EPERM); }
            let (dest, _) = find(b as i32, true, false, WRITE)?; if dest.kind != Type::Ring { return Err(ENOTDIR); }
            let had = RINGS.lock().get(&(ns(), uid, 2)).cloned().filter(|k| k.valid().is_ok()); let k = match had { Some(k) => k, None => { let k = Key::ring(&format!("_persistent.{}", cred::view_id(uid, false)), uid, !0, (ALL & !SETATTR) << POS | (VIEW | READ) << USR, true)?; let o = RINGS.lock().insert((ns(), uid, 2), k.clone()); drop(o); k } };
            k.may(true, LINK)?; dest.link(&k)?; k.inner.lock().end = now() + knobs::KEYS_STAY.get() as u64 * 1000; k.id as i64
        }
        23 => dh(a, b, c as usize, d)?,
        24 => { if b != 0 { return Err(EINVAL); } pkey_query(a as i32, c, d)? }
        25..=28 => { return Err(EOPNOTSUPP) }
        29 => {
            let (r, _) = find(a as i32, false, false, SETATTR)?; if (b == 0) != (c == 0) { return Err(EINVAL); }
            let only = if b == 0 { None } else { let ty = type_arg(b)?; Some((ty, text_arg(c)?)) }; if r.kind != Type::Ring { return Err(ENOTDIR); }
            let only = match only { None => Only::Nothing, Some((ty, what)) => { let kind = Type::named(&ty).ok_or(ENOKEY)?; if kind != Type::Asym { return Err(ENOENT); }
                match what.as_str() { "builtin_trusted" | "builtin_and_secondary_trusted" => Only::Trusted, w => { let mut p = w.split(':'); if p.next() != Some("key_or_keyring") { return Err(EINVAL); } let id: i32 = p.next().and_then(|x| x.parse().ok()).ok_or(EINVAL)?; let end = p.next(); if end.is_some_and(|e| e != "chain") || p.next().is_some() { return Err(EINVAL); }
                    if id == 0 { Only::Signed(Weak2(None)) } else { let k = ALL_KEYS.lock().get(&id).and_then(|w| w.upgrade()).ok_or(ENOKEY)?; if !matches!(k.kind, Type::Ring | Type::Asym) { return Err(ENOTDIR); } if k.id == r.id || k.kind == Type::Ring && k.holds(&r, 0)? { return Err(EDEADLK); } Only::Signed(Weak2(Some(Arc::downgrade(&k)))) } } } } };
            let mut i = r.inner.lock(); if i.only != Only::Any { return Err(EEXIST); } i.only = only; 0
        }
        30 => {
            if d & !1 != 0 { return Err(EINVAL); } let (k, _) = find(a as i32, true, false, LINK)?; let (from, _) = find(b as i32, false, false, WRITE)?; let (to, _) = find(c as i32, true, false, WRITE)?;
            if from.id == to.id { return Ok(0); } if from.kind != Type::Ring || to.kind != Type::Ring { return Err(ENOTDIR); }
            if !from.links().unwrap_or_default().iter().any(|l| l.id == k.id) { return Err(ENOENT); } if d & 1 != 0 && to.links().unwrap_or_default().iter().any(|l| l.is(k.kind, &k.desc)) { return Err(EEXIST); }
            to.link(&k)?; from.unlink(&k)?; 0
        }
        31 => { let caps = [0xffu8, 0x03]; let n = (b as usize).min(2); if n > 0 { put_bytes(a, &caps[..n])?; for i in n..b as usize { put_bytes(a + i as u64, &[0])?; } } 2 }
        _ => return Err(EOPNOTSUPP),
    })
}

pub fn dispatch(n: u64, a: u64, b: u64, c: u64, d: u64, e: u64) -> i64 {
    match n { 248 => add_key(a, b, c, d as usize, e as i32), 249 => request_key(a, b, c, d as i32), _ => keyctl(a as i32, b, c, d, e) }.unwrap_or_else(|e| e)
}

/// /proc/keys: what the reader may see of them.
pub fn show() -> String {
    let ns = proc::with_current(|p| ns_of(&p.userns)); let l: Vec<Arc<Key>> = ALL_KEYS.lock().values().filter_map(|w| w.upgrade()).collect(); let mut s = String::new();
    for k in l.iter().filter(|k| k.ns == ns && k.may(possessed(k), VIEW).is_ok()) {
        let i = k.inner.lock(); let left = if i.end == 0 { String::from("perm") } else if now() >= i.end { String::from("expd") } else { let t = (i.end - now()) / 1000; match t { 0..=59 => format!("{t}s"), 60..=3599 => format!("{}m", t / 60), 3600..=86399 => format!("{}h", t / 3600), 86400..=604799 => format!("{}d", t / 86400), _ => format!("{}w", t / 604800) } };
        let (u, g) = cred::view_ids(i.uid, i.gid); let what = match &i.data { Data::Ring(v) if v.is_empty() => String::from(": empty"), Data::Ring(v) => format!(": {}", v.len()), Data::Bytes(b) if k.kind == Type::Big => format!(": {} [buff]", b.len()), Data::Bytes(b) => format!(": {}", b.len()), Data::Encrypted(_, _, b, _) => format!(": {}", b.len()), Data::Rsa(_) => String::from(": X509.rsa"), Data::None => String::new() };
        s.push_str(&format!("{:08x} I{}{}{}-{}{} {:5} {:>4} {:08x} {:5} {:5} {:<9.9} {}{}\n", k.id, if i.revoked { 'R' } else { '-' }, if i.dead { 'D' } else { '-' }, if k.counted { 'Q' } else { '-' }, if i.no != 0 { 'N' } else { '-' }, if i.dead { 'i' } else { '-' }, Arc::strong_count(k) - 1, left, i.perm, u as i32, g as i32, k.kind.name(), k.desc, what));
    }
    s
}
/// /proc/key-users
pub fn show_users() -> String {
    let mut n: BTreeMap<u32, usize> = BTreeMap::new(); let l: Vec<Arc<Key>> = ALL_KEYS.lock().values().filter_map(|w| w.upgrade()).collect(); for k in &l { *n.entry(k.inner.lock().uid).or_default() += 1; } drop(l);
    let u = USERS.lock().clone(); u.iter().filter(|x| x.1.0 > 0).map(|(id, (k, b))| { let c = n.get(id).copied().unwrap_or(0); let (mk, mb) = if *id == 0 { (knobs::KEYS_ROOT.get(), knobs::KEY_BYTES_ROOT.get()) } else { (knobs::KEYS.get(), knobs::KEY_BYTES.get()) }; format!("{:5}: {:5} {}/{} {}/{} {}/{}\n", id, c, c, c, k, mk, b, mb) }).collect()
}
/// setfsuid, setresuid ...: see `Mine::owner`.
pub fn owner(p: &Process) { let (u, g) = p.fs_ids.unwrap_or((p.uid, p.gid)); p.keys.owner(u, g); }
