//! Landlock: a program gives up, for itself and all it will start, what it
//! does not need of the files, of the network and of the others. No rights are
//! wanted for it, and nothing given up ever comes back.
//!
//! What a task gave up is a chain of layers, the newest first. Each layer names
//! the accesses it is about (`Rules::fs`, `net`, `scoped`); those are refused
//! unless one of its rules grants them: for a file or any directory above it,
//! or for a port. All layers must agree.
use crate::fs::devfile::{self, DevFile};
use crate::fs::file::{FileRef, O_ACCMODE, O_CLOEXEC, O_RDONLY, O_RDWR, O_TRUNC, O_WRONLY};
use crate::fs::mount::{self, Pos};
use crate::fs::vfs::Node;
use crate::proc;
use crate::syscall::path::At;
use crate::syscall::*;
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

pub const EXECUTE: u32 = 1; pub const WRITE_FILE: u32 = 2; pub const READ_FILE: u32 = 4; pub const READ_DIR: u32 = 8;
pub const REMOVE_DIR: u32 = 0x10; pub const REMOVE_FILE: u32 = 0x20; pub const MAKE_CHAR: u32 = 0x40; pub const MAKE_DIR: u32 = 0x80;
pub const MAKE_REG: u32 = 0x100; pub const MAKE_SOCK: u32 = 0x200; pub const MAKE_FIFO: u32 = 0x400; pub const MAKE_BLOCK: u32 = 0x800;
pub const MAKE_SYM: u32 = 0x1000; pub const REFER: u32 = 0x2000; pub const TRUNCATE: u32 = 0x4000; pub const IOCTL_DEV: u32 = 0x8000;
const ALL_FS: u64 = 0xffff;
/// what makes sense for a file that is no directory
const OF_FILES: u32 = EXECUTE | WRITE_FILE | READ_FILE | TRUNCATE | IOCTL_DEV;
pub const BIND_TCP: u32 = 1; pub const CONNECT_TCP: u32 = 2;
pub const ABSTRACT: u32 = 1; pub const SIGNAL: u32 = 2;
const VERSION: i64 = 7;
const MOST: usize = 16;
const EBADFD: i64 = -77; const ENOMSG: i64 = -42;

#[derive(Clone, Default)]
struct Rules { fs: u32, net: u32, scoped: u32, files: Vec<(Arc<Node>, u32)>, ports: BTreeMap<u16, u32> }
/// The layers of a task: this one, and those it had before.
pub struct Domain { up: Option<Arc<Domain>>, depth: usize, own: Rules }
pub type DomainRef = Option<Arc<Domain>>;
struct Ruleset(Mutex<Rules>);

impl DevFile for Ruleset {
    fn label(&self) -> String { String::from("anon_inode:[landlock-ruleset]") }
    fn waits(&self) -> bool { false }
    fn any(&self) -> Option<&dyn core::any::Any> { Some(self) }
}

impl Rules {
    /// What the rules grant for a file with these directories above it.
    fn grant(&self, way: &[Arc<Node>]) -> u32 {
        self.files.iter().filter(|(n, _)| way.iter().any(|w| Arc::ptr_eq(w, n) || w.ino == n.ino)).fold(0, |a, r| a | r.1)
    }
}
impl Domain {
    fn layers(&self) -> impl Iterator<Item = &Domain> { core::iter::successors(Some(self), |d| d.up.as_deref()) }
    /// What of `want` is refused. (Moving a file to another directory is, by
    /// every layer that does not allow it, also by those that never heard of it.)
    fn refused(&self, way: &[Arc<Node>], want: u32) -> u32 {
        self.layers().fold(0, |no, d| { let about = want & (d.own.fs | REFER); no | if about == 0 { 0 } else { about & !d.own.grant(way) } })
    }
    fn about(&self, what: impl Fn(&Domain) -> u32) -> bool { self.layers().any(|d| what(d) != 0) }
}

pub fn mine() -> DomainRef { proc::with_current(|p| p.land.clone()) }

/// The file at `p` and all directories above it, over the mounts.
fn nodes(p: &Pos) -> Vec<Arc<Node>> { p.chain.iter().map(|c| c.1.node.clone()).collect() }

fn error(no: u32) -> Result<(), i64> { if no == 0 { Ok(()) } else { Err(EACCES) } }

/// May the caller do `want` to the file at `at`?
pub fn file(at: &At, want: u32) -> Result<(), i64> {
    let Some(d) = mine() else { return Ok(()) };
    if !d.about(|d| d.own.fs & want) { return Ok(()); }
    match at.above(true) { Some(p) => error(d.refused(&nodes(&p), want)), None => Ok(()) }
}
/// May the caller do `want` (make, remove) in the directory of `at`?
pub fn entry(at: &At, want: u32) -> Result<(), i64> {
    let Some(d) = mine() else { return Ok(()) };
    if !d.about(|d| d.own.fs & want) { return Ok(()); }
    match at.above(false) { Some(p) => error(d.refused(&nodes(&p), want)), None => Ok(()) }
}
/// The access to make a file of this type.
pub fn making(mode: u32) -> u32 {
    match mode & 0o170000 { 0o120000 => MAKE_SYM, 0o040000 => MAKE_DIR, 0o020000 => MAKE_CHAR, 0o060000 => MAKE_BLOCK, 0o010000 => MAKE_FIFO, 0o140000 => MAKE_SOCK, _ => MAKE_REG }
}
pub fn removing(dir: bool) -> u32 { if dir { REMOVE_DIR } else { REMOVE_FILE } }

/// May `at` be opened with these flags? What the open file may still not be
/// used for is returned: to be cut, and for ioctls of a device.
pub fn open(at: &At, flags: u32, dir: bool, device: bool, created: bool) -> Result<u32, i64> {
    let Some(d) = mine() else { return Ok(0) };
    if !d.about(|d| d.own.fs) { return Ok(0); }
    let Some(p) = at.above(true) else { return Ok(0) };
    let want = if dir { READ_DIR } else { match flags & O_ACCMODE { O_RDONLY => READ_FILE, O_WRONLY => WRITE_FILE, _ => READ_FILE | WRITE_FILE } };
    let no = d.refused(&nodes(&p), want | TRUNCATE | IOCTL_DEV);
    if no & want != 0 || no & TRUNCATE != 0 && flags & O_TRUNC != 0 && !created { return Err(EACCES); }
    Ok(no & (TRUNCATE | if device { IOCTL_DEV } else { 0 }))
}

/// A name for the file `from` (which stays: link) in the directory of `to`;
/// `swap`: that one comes here for it. In another directory it must not be
/// possible to do more with a file than before.
pub fn refer(from: &At, to: &At, stays: bool, swap: bool) -> Result<(), i64> {
    let Some(d) = mine() else { return Ok(()) };
    if !d.about(|d| d.own.fs) { return Ok(()); }
    let kind = |a: &At| a.node().ok().map(|n| { let t = n.type_bits(); (making(t), n.is_dir(), n.clone()) });
    let (Some(old), new) = (kind(from), kind(to)) else { return Ok(()) };
    let (Some(a), Some(b)) = (from.above(false), to.above(false)) else { return Ok(()) };
    let (a, b) = (nodes(&a), nodes(&b));
    let mut here = if stays { 0 } else { removing(old.1) };
    let mut there = old.0 | new.as_ref().map_or(0, |n| removing(n.1));
    if swap { if let Some(n) = &new { here |= n.0; } }
    if a.last().zip(b.last()).is_some_and(|(x, y)| Arc::ptr_eq(x, y)) { return error(d.refused(&a, here | there)); }
    (here, there) = (here | REFER, there | REFER);
    let (no_here, no_there) = (d.refused(&a, here), d.refused(&b, there));
    if (no_here | no_there) & !REFER != 0 { return Err(EACCES); }
    if no_here | no_there != 0 { return Err(EXDEV); }
    // every layer: what is granted there and not here
    let more = |n: &(u32, bool, Arc<Node>), a: &[Arc<Node>], b: &[Arc<Node>]| d.layers().any(|l| {
        let own = l.own.grant(core::slice::from_ref(&n.2));
        let of = if n.1 { ALL_FS as u32 } else { OF_FILES };
        l.own.fs & of & (l.own.grant(b) | own) & !(l.own.grant(a) | own) != 0
    });
    if more(&old, &a, &b) || swap && new.as_ref().is_some_and(|n| more(n, &b, &a)) { return Err(EXDEV); }
    Ok(())
}

/// Nobody with rules about files changes what is mounted where.
pub fn mounts() -> bool { mine().is_some_and(|d| d.about(|d| d.own.fs)) }

/// bind(), connect() of a TCP socket.
pub fn port(sa: &[u8], six: bool, want: u32) -> Result<(), i64> {
    let Some(d) = mine() else { return Ok(()) };
    if !d.about(|d| d.own.net & want) { return Ok(()); }
    if sa.len() < 2 { return Err(EINVAL); }
    match u16::from_le_bytes([sa[0], sa[1]]) {
        // (connect: the end of a connection)
        0 if want == CONNECT_TCP => return Ok(()),
        0 if !six && sa.len() >= 16 => if sa[4..8] != [0; 4] { return Err(-97); },
        2 if sa.len() < 16 => return Err(EINVAL),
        10 if sa.len() < 24 => return Err(EINVAL),
        2 if !six => {}
        10 if six => {}
        _ => return Err(if want == BIND_TCP && !six { -97 } else { EINVAL }),
    }
    let port = u16::from_be_bytes([sa[2], sa[3]]);
    if d.layers().any(|l| l.own.net & want & !l.own.ports.get(&port).copied().unwrap_or(0) != 0) { Err(EACCES) } else { Ok(()) }
}

/// Is `other` out of reach for `me` in the matter `scope`: outside of the
/// layer of `me` that says so?
pub fn outside(me: &DomainRef, other: &DomainRef, scope: u32) -> bool {
    let (mut c, mut s) = (me.as_deref(), other.as_deref());
    let depth = |d: Option<&Domain>| d.map_or(0, |d| d.depth);
    while depth(c) > depth(s) { let d = c.unwrap(); if d.own.scoped & scope != 0 { return true; } c = d.up.as_deref(); }
    while depth(s) > depth(c) { s = s.unwrap().up.as_deref(); }
    while let Some(d) = c {
        if d.own.scoped & scope != 0 { return !s.is_some_and(|s| core::ptr::eq(s, d)); }
        (c, s) = (d.up.as_deref(), s.and_then(|s| s.up.as_deref()));
    }
    false
}
/// May a task look into one with the layers `t` (ptrace)? It must have all of
/// the first one's.
pub fn may_trace(me: &DomainRef, t: &DomainRef) -> bool {
    let Some(m) = me else { return true };
    t.as_ref().is_some_and(|t| t.layers().any(|d| core::ptr::eq(d, &**m)))
}

/// These ioctls are the business of every file, not of a device.
pub fn common(req: u32) -> bool {
    matches!(req, 0x5450..=0x5452 | 0x5421 | 0x5460 | 0xc004_5877 | 0xc004_5878 | 0xc020_660b | 2 | 0x4004_9409 | 0x4020_940d | 0xc018_9436
        | 0x801c_581f | 0x401c_5820 | 0x8011_1500 | 0x8010_1501)
}

fn ruleset(fd: u64, write: bool) -> Result<Arc<dyn DevFile>, i64> {
    let f: FileRef = get_fd(fd)?;
    let flags = f.lock().flags & O_ACCMODE;
    let d = devfile::get(fd).filter(|d| d.any().is_some_and(|a| a.is::<Ruleset>())).ok_or(EBADFD)?;
    if flags != O_RDWR && flags != if write { O_WRONLY } else { O_RDONLY } { return Err(EPERM); }
    Ok(d)
}

pub fn sys_create_ruleset(attr: u64, size: u64, flags: u32) -> i64 {
    if flags != 0 {
        if attr != 0 || size != 0 { return EINVAL; }
        // (the version; which mistakes of older ones are not here)
        return match flags { 1 => VERSION, 2 => 7, _ => EINVAL };
    }
    if attr == 0 { return EFAULT; }
    if size < 8 { return EINVAL; }
    if size > 4096 { return E2BIG; }
    let mut a = [0u8; 24];
    let b = match uslice(attr, size as usize) { Ok(b) => b, Err(e) => return e };
    if b.iter().skip(24).any(|x| *x != 0) { return E2BIG; }
    let n = b.len().min(24);
    a[..n].copy_from_slice(&b[..n]);
    let [fs, net, scoped] = core::array::from_fn(|i| u64::from_le_bytes(a[i * 8..i * 8 + 8].try_into().unwrap()));
    if fs & !ALL_FS != 0 || net & !3 != 0 || scoped & !3 != 0 { return EINVAL; }
    if fs | net | scoped == 0 { return ENOMSG; }
    devfile::install(Arc::new(Ruleset(Mutex::new(Rules { fs: fs as u32, net: net as u32, scoped: scoped as u32, ..Rules::default() }))), O_RDWR | O_CLOEXEC)
}

pub fn sys_add_rule(fd: u64, kind: u32, attr: u64, flags: u32) -> i64 { add_rule(fd, kind, attr, flags).err().unwrap_or(0) }
fn add_rule(fd: u64, kind: u32, attr: u64, flags: u32) -> Result<(), i64> {
    if flags != 0 { return Err(EINVAL); }
    let d = ruleset(fd, true)?;
    let r = d.any().and_then(|a| a.downcast_ref::<Ruleset>()).ok_or(EBADFD)?;
    let of = |n: usize, k: usize, b: &[u8]| -> u64 { b[n..n + k].iter().rev().fold(0, |a, x| a << 8 | *x as u64) };
    match kind {
        1 => {
            let (allow, parent) = { let b = uslice(attr, 12)?; (of(0, 8, b), of(8, 4, b) as u32 as i32) };
            if allow == 0 { return Err(ENOMSG); }
            if allow & !(r.0.lock().fs as u64) != 0 { return Err(EINVAL); }
            let f = get_fd_path(parent as i64 as u64)?;
            // (what is in no directory, and another set of rules, has none)
            let n = crate::fs::file::loc(&f).ok_or(EBADFD)?.node;
            if !n.is_dir() && allow as u32 & !OF_FILES != 0 { return Err(EINVAL); }
            let mut g = r.0.lock();
            match g.files.iter_mut().find(|x| Arc::ptr_eq(&x.0, &n)) { Some(x) => x.1 |= allow as u32, None => g.files.push((n, allow as u32)) }
        }
        2 => {
            let (allow, port) = { let b = uslice(attr, 16)?; (of(0, 8, b), of(8, 8, b)) };
            if allow == 0 { return Err(ENOMSG); }
            let mut g = r.0.lock();
            if allow & !(g.net as u64) != 0 || port > 65535 { return Err(EINVAL); }
            *g.ports.entry(port as u16).or_insert(0) |= allow as u32;
        }
        _ => return Err(EINVAL),
    }
    Ok(())
}

pub fn sys_restrict_self(fd: i32, flags: u32) -> i64 {
    if !proc::with_current(|p| p.cred.no_new_privs || p.cred.has(proc::cred::CAP_SYS_ADMIN)) { return EPERM; }
    // (which refusals are logged: none is here)
    if flags & !7 != 0 { return EINVAL; }
    if fd == -1 && flags == 4 { return 0; }
    let d = match ruleset(fd as i64 as u64, false) { Ok(d) => d, Err(e) => return e };
    let Some(r) = d.any().and_then(|a| a.downcast_ref::<Ruleset>()) else { return EBADFD };
    let own = r.0.lock().clone();
    let up = mine();
    let depth = up.as_ref().map_or(0, |d| d.depth) + 1;
    if depth > MOST { return E2BIG; }
    let new = Arc::new(Domain { up, depth, own });
    proc::with_current(|p| p.land = Some(new.clone()));
    0
}
