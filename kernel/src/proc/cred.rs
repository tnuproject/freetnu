//! Credentials beyond the user and group ids: capabilities, securebits,
//! no_new_privs, and user namespaces.
//!
//! Ids are always stored as real (initial namespace) ids. A user namespace
//! only translates them for what its members see and pass, and says over
//! what their capabilities count: a task that is "root" in its own
//! namespace has every capability there and none over the system.
use super::{with_current, Process};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

pub const CAP_DAC_READ_SEARCH: u32 = 2;
pub const CAP_LEASE: u32 = 28;
pub const CAP_CHOWN: u32 = 0;
pub const CAP_DAC_OVERRIDE: u32 = 1;
pub const CAP_FOWNER: u32 = 3;
pub const CAP_FSETID: u32 = 4;
pub const CAP_KILL: u32 = 5;
pub const CAP_SETGID: u32 = 6;
pub const CAP_SETUID: u32 = 7;
pub const CAP_SETPCAP: u32 = 8;
pub const CAP_LINUX_IMMUTABLE: u32 = 9;
pub const CAP_NET_BIND_SERVICE: u32 = 10;
pub const CAP_NET_ADMIN: u32 = 12;
pub const CAP_NET_RAW: u32 = 13;
pub const CAP_IPC_OWNER: u32 = 15;
pub const CAP_SYS_CHROOT: u32 = 18;
pub const CAP_SYS_PTRACE: u32 = 19;
pub const CAP_SYS_RAWIO: u32 = 17;
pub const CAP_SYS_ADMIN: u32 = 21;
pub const CAP_SYS_BOOT: u32 = 22;
pub const CAP_SYS_NICE: u32 = 23;
pub const CAP_SYS_RESOURCE: u32 = 24;
pub const CAP_SYS_TIME: u32 = 25;
pub const CAP_SYSLOG: u32 = 34;
pub const CAP_SYS_MODULE: u32 = 16;
pub const CAP_LAST: u32 = 40;
pub const CAP_ALL: u64 = (1 << (CAP_LAST + 1)) - 1;

// securebits (each has a lock bit right above it)
pub const SECURE_NOROOT: u32 = 1 << 0;
pub const SECURE_NO_SETUID_FIXUP: u32 = 1 << 2;
pub const SECURE_KEEP_CAPS: u32 = 1 << 4;
pub const SECURE_NO_CAP_AMBIENT_RAISE: u32 = 1 << 6;
pub const SECURE_ALL_BITS: u32 = 0x55;
pub const SECURE_ALL_LOCKS: u32 = SECURE_ALL_BITS << 1;

#[derive(Clone, Copy)]
pub struct Cred {
    pub sgid: u32,
    pub perm: u64,
    pub eff: u64,
    pub inh: u64,
    pub bset: u64,
    pub amb: u64,
    pub secure: u32,
    pub no_new_privs: bool,
}

impl Cred {
    pub const fn root() -> Cred { Cred { sgid: 0, perm: CAP_ALL, eff: CAP_ALL, inh: 0, bset: CAP_ALL, amb: 0, secure: 0, no_new_privs: false } }
    pub fn has(&self, cap: u32) -> bool { self.eff & (1 << cap) != 0 }
}

pub type UserNsRef = Option<Arc<UserNs>>;

/// A user namespace (CLONE_NEWUSER); the initial one is `None`.
pub struct UserNs {
    /// inode number of /proc/<pid>/ns/user
    pub id: u64,
    pub parent: UserNsRef,
    /// creator (real ids): in the parent it has every capability here
    pub owner: u32,
    pub group: u32,
    level: u32,
    /// (first id inside, first id in the parent, count), written once
    pub uid_map: Mutex<Vec<(u32, u32, u32)>>,
    pub gid_map: Mutex<Vec<(u32, u32, u32)>>,
    pub setgroups_deny: AtomicBool,
    /// user namespaces below this one, and how many there may be
    below: AtomicU32,
    max_below: AtomicU32,
}

pub const OVERFLOW_ID: u32 = 65534;
/// Nesting limit, as on Linux: id translation walks up the parents.
const MAX_LEVEL: u32 = 33;
const MAX_EXTENTS: usize = 340;
static NEXT_ID: AtomicU64 = AtomicU64::new(1);
/// How many there may be altogether (user.max_user_namespaces).
static MAX_LIVE: AtomicU32 = AtomicU32::new(15000);
/// Namespaces alive: while there are none, ids need no translation.
static LIVE: AtomicU32 = AtomicU32::new(0);

impl Drop for UserNs { fn drop(&mut self) { leave(&self.parent, None); } }

/// One more namespace below `ns`: it counts in all those above it too, and
/// each has a limit of its own.
fn count(ns: &UserNsRef) -> Result<(), i64> {
    let mut at = ns;
    while let Some(n) = at {
        if n.below.fetch_add(1, Ordering::Relaxed) >= n.max_below.load(Ordering::Relaxed) { n.below.fetch_sub(1, Ordering::Relaxed); leave(ns, Some(n)); return Err(-28); } // ENOSPC
        at = &n.parent;
    }
    if LIVE.fetch_add(1, Ordering::Relaxed) >= MAX_LIVE.load(Ordering::Relaxed) { leave(ns, None); return Err(-28); }
    Ok(())
}
/// One less, up to `end` (None: all the way).
fn leave(ns: &UserNsRef, end: Option<&Arc<UserNs>>) {
    let mut at = ns;
    while let Some(n) = at {
        if end.is_some_and(|e| Arc::ptr_eq(e, n)) { return; }
        n.below.fetch_sub(1, Ordering::Relaxed);
        at = &n.parent;
    }
    LIVE.fetch_sub(1, Ordering::Relaxed);
}

/// /proc/sys/user/max_user_namespaces is about the reader's own namespace.
pub fn max_userns() -> u32 { with_current(|p| p.userns.as_ref().map_or(MAX_LIVE.load(Ordering::Relaxed), |n| n.max_below.load(Ordering::Relaxed))) }
/// Who runs a namespace may limit it: bubblewrap allows one more, enters
/// that, and what is in it can neither make another nor change the limit.
pub fn may_limit() -> bool { with_current(|p| p.cred.has(CAP_SYS_RESOURCE)) }
pub fn set_max_userns(data: &[u8]) -> i64 {
    if !may_limit() { return -1; }
    let Some(v) = core::str::from_utf8(data).ok().and_then(|s| s.trim().parse::<u32>().ok()).filter(|v| *v <= i32::MAX as u32) else { return -22 };
    with_current(|p| p.userns.as_ref().map_or(&MAX_LIVE, |n| &n.max_below).store(v, Ordering::Relaxed));
    data.len() as i64
}

fn find(m: &[(u32, u32, u32)], id: u32, inner: bool) -> Option<u32> {
    m.iter().find_map(|&(i, o, n)| {
        let (from, to) = if inner { (i, o) } else { (o, i) };
        if id >= from && id - from < n { Some(to + (id - from)) } else { None }
    })
}

impl UserNs {
    /// A namespace made by a task with these ids. Linux wants the creator
    /// mapped in its own namespace, and limits the nesting.
    pub fn new(parent: UserNsRef, uid: u32, gid: u32) -> Result<Arc<UserNs>, i64> {
        let level = parent.as_ref().map_or(1, |p| p.level + 1);
        if level > MAX_LEVEL { return Err(-28); } // ENOSPC
        if let Some(p) = &parent { if p.id_in(uid, false).is_none() || p.id_in(gid, true).is_none() { return Err(-1); } }
        // what its parent gave up it does not get back
        let deny = parent.as_ref().is_some_and(|p| p.setgroups_deny.load(Ordering::Relaxed));
        count(&parent)?;
        Ok(Arc::new(UserNs { id: NEXT_ID.fetch_add(1, Ordering::Relaxed), parent, owner: uid, group: gid, level,
            uid_map: Mutex::new(Vec::new()), gid_map: Mutex::new(Vec::new()), setgroups_deny: AtomicBool::new(deny), below: AtomicU32::new(0), max_below: AtomicU32::new(i32::MAX as u32) }))
    }
    fn map(&self, gid: bool) -> &Mutex<Vec<(u32, u32, u32)>> { if gid { &self.gid_map } else { &self.uid_map } }
    /// real id -> id inside this namespace
    pub fn id_in(&self, real: u32, gid: bool) -> Option<u32> {
        let v = match &self.parent { Some(p) => p.id_in(real, gid)?, None => real };
        find(&self.map(gid).lock(), v, false)
    }
    /// The same without the kernel lock (swift/path.rs); None: not now.
    pub fn show_now(&self, real: u32, gid: bool) -> Option<u32> {
        let (mut v, mut up, mut at) = (real, [core::ptr::null::<UserNs>(); MAX_LEVEL as usize + 1], Some(self));
        let mut n = 0;
        while let Some(u) = at { *up.get_mut(n)? = u; n += 1; at = u.parent.as_deref(); }
        // (from the outermost inwards; each keeps the one it is in)
        for u in up[..n].iter().rev() { match find(&crate::swift::grab(unsafe { &**u }.map(gid))?, v, false) { Some(x) => v = x, None => return Some(OVERFLOW_ID) } }
        Some(v)
    }
    /// id inside this namespace -> real id
    pub fn id_out(&self, inner: u32, gid: bool) -> Option<u32> {
        let v = find(&self.map(gid).lock(), inner, true)?;
        match &self.parent { Some(p) => p.id_out(v, gid), None => Some(v) }
    }
}

pub fn same_ns(a: &UserNsRef, b: &UserNsRef) -> bool {
    match (a, b) { (None, None) => true, (Some(a), Some(b)) => Arc::ptr_eq(a, b), _ => false }
}

fn ns_in(ns: &UserNsRef, real: u32, gid: bool) -> Option<u32> { match ns { Some(u) => u.id_in(real, gid), None => Some(real) } }
fn ns_out(ns: &UserNsRef, id: u32, gid: bool) -> Option<u32> { match ns { Some(u) => u.id_out(id, gid), None => Some(id) } }

/// An id as members of `ns` see it.
pub fn show_id(ns: &UserNsRef, real: u32, gid: bool) -> u32 { ns_in(ns, real, gid).unwrap_or(OVERFLOW_ID) }

/// A user and a group id as the current task sees them.
pub fn view_ids(uid: u32, gid: u32) -> (u32, u32) {
    if LIVE.load(Ordering::Relaxed) == 0 { return (uid, gid); }
    let ns = with_current(|p| p.userns.clone());
    (show_id(&ns, uid, false), show_id(&ns, gid, true))
}
pub fn view_id(real: u32, gid: bool) -> u32 { let v = view_ids(real, real); if gid { v.1 } else { v.0 } }

/// An id passed by the current task as a real id (-1, "no change", stays).
pub fn real_id(id: u32, gid: bool) -> Option<u32> {
    if id == u32::MAX || LIVE.load(Ordering::Relaxed) == 0 { return Some(id); }
    ns_out(&with_current(|p| p.userns.clone()), id, gid)
}

// ------------------------------------------------------------ capabilities

/// Does a task with these credentials have `cap` over things of namespace
/// `target`? Its own capabilities count in its namespace; the creator of a
/// namespace has them all in it and in the ones below.
pub fn cred_cap(cred: &Cred, euid: u32, ns: &UserNsRef, target: &UserNsRef, cap: u32) -> bool {
    let mut t = target.clone();
    loop {
        if same_ns(ns, &t) { return cred.has(cap); }
        let Some(x) = t else { return false }; // reached the initial namespace: not ours
        if same_ns(ns, &x.parent) && x.owner == euid { return true; }
        t = x.parent.clone();
    }
}

impl Process {
    pub fn ns_capable(&self, target: &UserNsRef, cap: u32) -> bool { cred_cap(&self.cred, self.uid, &self.userns, target, cap) }
    /// Over the system itself: only from the initial user namespace.
    pub fn capable(&self, cap: u32) -> bool { self.userns.is_none() && self.cred.has(cap) }
    /// Over a file: its owner and group must exist in our namespace.
    pub fn inode_capable(&self, uid: u32, gid: u32, cap: u32) -> bool {
        self.cred.has(cap) && (self.userns.is_none() || self.inode_mapped(uid, gid))
    }
    pub fn inode_mapped(&self, uid: u32, gid: u32) -> bool { ns_in(&self.userns, uid, false).is_some() && ns_in(&self.userns, gid, true).is_some() }
    pub fn real_root(&self) -> bool { self.ns_root() == Some(self.ruid) }
    pub fn in_group(&self, gid: u32) -> bool { self.gid == gid || self.groups.contains(&gid) }
    /// Real id of this namespace's root (None: not mapped).
    fn ns_root(&self) -> Option<u32> { ns_out(&self.userns, 0, false) }
}

/// Do both ids exist in `ns`?
pub fn mapped(ns: &UserNsRef, uid: u32, gid: u32) -> bool { ns_in(ns, uid, false).is_some() && ns_in(ns, gid, true).is_some() }
pub fn capable(cap: u32) -> bool { with_current(|p| p.capable(cap)) }
/// In the current task's own user namespace.
pub fn own_capable(cap: u32) -> bool { with_current(|p| p.cred.has(cap)) }

// ------------------------------------------------------------ changing ids

/// set*uid changed the ids: root's capabilities come and go with them.
fn fix_caps(p: &mut Process, old: (u32, u32, u32)) {
    if p.cred.secure & SECURE_NO_SETUID_FIXUP != 0 { return; }
    let Some(root) = p.ns_root() else { return };
    let is = |(r, e, s): (u32, u32, u32)| r == root || e == root || s == root;
    if is(old) && !is((p.ruid, p.uid, p.suid)) {
        if p.cred.secure & SECURE_KEEP_CAPS == 0 { p.cred.perm = 0; p.cred.eff = 0; }
        p.cred.amb = 0;
    }
    if old.1 == root && p.uid != root { p.cred.eff = 0; }
    if old.1 != root && p.uid == root { p.cred.eff = p.cred.perm; }
}

/// setresuid (and setreuid, setuid through it), real ids; -1: unchanged.
pub fn set_uids(p: &mut Process, r: u32, e: u32, s: u32) -> i64 {
    let ok = p.cred.has(CAP_SETUID) || [r, e, s].iter().all(|&v| v == u32::MAX || v == p.ruid || v == p.uid || v == p.suid);
    if !ok { return -1; }
    let old = (p.ruid, p.uid, p.suid);
    if r != u32::MAX { p.ruid = r; }
    if e != u32::MAX { p.uid = e; }
    if s != u32::MAX { p.suid = s; }
    p.fs_ids = p.fs_ids.map(|(_, g)| (p.uid, g));
    if e != u32::MAX && e != old.1 { p.dumpable = 0; p.pdeath = 0; }
    fix_caps(p, old);
    crate::syscall::keys::owner(p);
    0
}

pub fn set_gids(p: &mut Process, r: u32, e: u32, s: u32) -> i64 {
    let ok = p.cred.has(CAP_SETGID) || [r, e, s].iter().all(|&v| v == u32::MAX || v == p.rgid || v == p.gid || v == p.cred.sgid);
    if !ok { return -1; }
    if e != u32::MAX && e != p.gid { p.dumpable = 0; p.pdeath = 0; }
    if r != u32::MAX { p.rgid = r; }
    if e != u32::MAX { p.gid = e; }
    if s != u32::MAX { p.cred.sgid = s; }
    p.fs_ids = p.fs_ids.map(|(u, _)| (u, p.gid));
    crate::syscall::keys::owner(p);
    0
}

/// setfsuid, setfsgid (a real id; None: there is no such one): the id that was.
pub fn set_fs_id(p: &mut Process, to: Option<u32>, group: bool) -> u32 {
    // CHOWN, DAC_OVERRIDE, DAC_READ_SEARCH, FOWNER, FSETID, LINUX_IMMUTABLE, MKNOD, MAC_OVERRIDE
    const FILES: u64 = 0x1f | 1 << 9 | 1 << 27 | 1 << 32;
    let (u, g) = p.fs_ids.unwrap_or((p.uid, p.gid));
    let old = if group { g } else { u };
    let Some(to) = to else { return old };
    if group {
        if [p.rgid, p.gid, p.cred.sgid, g].contains(&to) || p.cred.has(CAP_SETGID) { p.fs_ids = Some((u, to)); }
    } else if [p.ruid, p.uid, p.suid, u].contains(&to) || p.cred.has(CAP_SETUID) {
        p.fs_ids = Some((to, g));
        let root = p.ns_root();
        if p.cred.secure & SECURE_NO_SETUID_FIXUP == 0 {
            if Some(u) == root && Some(to) != root { p.cred.eff &= !FILES; }
            if Some(u) != root && Some(to) == root { p.cred.eff |= p.cred.perm & FILES; }
        }
    }
    if p.fs_ids == Some((p.uid, p.gid)) { p.fs_ids = None; }
    crate::syscall::keys::owner(p);
    old
}

/// Capabilities a file gives who runs it (the attribute security.capability).
#[derive(Clone, Copy, Default)]
pub struct FileCaps { perm: u64, inh: u64, eff: bool }
impl FileCaps {
    /// Version 2 (20 bytes), or 3 (24): with the id of the root it is for.
    pub fn parse(v: &[u8]) -> Option<(FileCaps, u32)> {
        let w = |i: usize| v.get(i * 4..i * 4 + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
        let root = match (w(0)? >> 24, v.len()) { (2, 20) => 0, (3, 24) => w(5)?, _ => return None };
        Some((FileCaps { perm: w(1)? as u64 | (w(3)? as u64) << 32, inh: w(2)? as u64 | (w(4)? as u64) << 32, eff: w(0)? & 1 != 0 }, root))
    }
    /// They count for `p`: made by the root of the system, or of its namespace.
    pub fn of(p: &Process, v: &[u8]) -> Option<FileCaps> { Self::parse(v).filter(|(_, r)| *r == 0 || Some(*r) == p.ns_root()).map(|x| x.0) }
    /// What it gives `p` that may be used at once; `None`: it needs more than it can get.
    pub fn for_task(&self, p: &Process) -> Option<u64> {
        let got = p.cred.bset & self.perm | p.cred.inh & self.inh;
        if self.eff && self.perm & !got != 0 { None } else { Some(got) }
    }
}
/// How the attribute is kept for a file changed by `p`: that of another user
/// namespace counts for that one only.
pub fn caps_to_disk(p: &Process, v: &[u8]) -> Option<Vec<u8>> {
    FileCaps::parse(v)?;
    let root = p.ns_root()?;
    if root == 0 { return Some(v.to_vec()); }
    let mut o = v[..20].to_vec();
    o[3] = 3;
    o.extend_from_slice(&root.to_le_bytes());
    Some(o)
}
pub fn caps_from_disk(p: &Process, v: Vec<u8>) -> Vec<u8> {
    if v.len() == 24 && p.ns_root().is_some_and(|r| r.to_le_bytes() == v[20..24]) { let mut o = v[..20].to_vec(); o[3] = 2; return o; }
    v
}

/// Ids and capabilities after execve of a file whose set-id bits give
/// `suid`/`sgid` (None: no such bit, or it does not count).
pub fn exec(p: &mut Process, suid: Option<u32>, sgid: Option<u32>, file: Option<FileCaps>) {
    let given = file.and_then(|f| f.for_task(p));
    p.exec_ns = p.userns.clone();
    let (uid, gid) = (suid.unwrap_or(p.uid), sgid.unwrap_or(p.gid));
    let changed = uid != p.uid || gid != p.gid;
    p.uid = uid; p.suid = uid;
    p.gid = gid; p.cred.sgid = gid;
    p.fs_ids = None;
    let root = if p.cred.secure & SECURE_NOROOT == 0 { p.ns_root() } else { None };
    let c = &mut p.cred;
    if changed || file.is_some() { c.amb = 0; }
    // root's programs carry every capability, limited by the bounding set
    let (all, on) = (root.is_some_and(|r| r == uid || r == p.ruid), root == Some(uid));
    c.perm = if all { c.inh | c.bset } else { 0 } | c.amb | given.unwrap_or(0);
    c.eff = if on || file.is_some_and(|f| f.eff) { c.perm } else { c.amb };
    let more = !all && given.is_some_and(|g| g != 0);
    c.secure &= !SECURE_KEEP_CAPS;
    p.dumpable = if changed || more || p.ruid != uid || p.rgid != gid { 0 } else { 1 };
    if changed { p.pdeath = 0; }
}

/// Who has the files in /proc of a task whose memory is not for others: the
/// root of the user namespace its program was started in.
pub fn owner_of_hidden(p: &Process) -> (u32, u32) { (ns_out(&p.exec_ns, 0, false).unwrap_or(0), ns_out(&p.exec_ns, 0, true).unwrap_or(0)) }

/// May `me` look into `t` (its memory, its files): ptrace's rule.
pub fn may_look(me: &Process, t: &Process) -> bool {
    if me.tgid == t.tgid { return true; }
    if !crate::landlock::may_trace(&me.land, &t.land) { return false; }
    let same = me.uid == t.uid && me.uid == t.ruid && me.uid == t.suid && me.gid == t.gid && me.gid == t.rgid && me.gid == t.cred.sgid;
    let cap = me.ns_capable(&t.userns, CAP_SYS_PTRACE);
    (cap || same && same_ns(&me.userns, &t.userns) && t.cred.perm & !me.cred.perm == 0) && (t.dumpable == 1 || me.ns_capable(&t.exec_ns, CAP_SYS_PTRACE))
}

/// May `me` signal `t`?
pub fn may_signal(me: &Process, t: &Process, sig: u32) -> bool {
    me.tgid == t.tgid || (me.uid == t.suid || me.uid == t.ruid || me.ruid == t.suid || me.ruid == t.ruid
        || me.ns_capable(&t.userns, CAP_KILL) || sig == 18 && me.sid == t.sid) && !crate::landlock::outside(&me.land, &t.land, crate::landlock::SIGNAL)
}

// ------------------------------------------------------------ uid_map, gid_map, setgroups

/// Who opened one of these files, and on which namespace: a descriptor
/// passed to a more privileged program must not gain its rights.
pub struct MapFile { pub what: MapKind, ns: UserNsRef, cred: Cred, uid: u32, gid: u32, opener: UserNsRef }
#[derive(Clone, Copy, PartialEq)]
pub enum MapKind { /** timens_offsets */ Times(u32), /** coredump_filter */ Dump(u32), Uid, Gid, Setgroups, /** the name of a thread */ Comm(u32), /** oom_score_adj, oom_adj */ OomAdj(u32, bool), /** log faults that programs handle */ FaultTrace, /** give back the memory of the page cache */ DropCaches, /** a setting of an interface */ NetConf(u32), /** the number of the last process */ LastPid }

impl MapFile {
    pub fn open(what: MapKind, pid: u32) -> Option<MapFile> {
        let ns = super::PROCS.lock().get(&pid)?.userns.clone();
        with_current(|p| Some(MapFile { what, ns, cred: p.cred, uid: p.uid, gid: p.gid, opener: p.userns.clone() }))
    }

    fn can(&self, target: &UserNsRef, cap: u32) -> bool { cred_cap(&self.cred, self.uid, &self.opener, target, cap) }

    pub fn write(&self, off: u64, data: &[u8]) -> i64 {
        if let MapKind::Comm(tid) = self.what {
            // a thread of one's own process: pthread_setname_np
            let me = with_current(|p| p.tgid);
            let text = alloc::string::String::from_utf8_lossy(data);
            let mut g = super::PROCS.lock();
            let Some(p) = g.get_mut(&tid) else { return -3 };
            if p.tgid != me { return -22; }
            p.name = text.trim_end_matches(|c| c == '\n' || c == '\0').chars().take(15).collect();
            return data.len() as i64;
        }
        if let MapKind::OomAdj(pid, old) = self.what {
            let Some(v) = core::str::from_utf8(data).ok().and_then(|t| t.trim_matches(|c: char| c.is_whitespace() || c == '\0').parse::<i32>().ok()) else { return -22 };
            if if old { !(-17..=15).contains(&v) } else { !(-1000..=1000).contains(&v) } { return -22; }
            let v = if !old { v } else if v == 15 { 1000 } else { v * 1000 / 17 };
            let mut g = super::PROCS.lock();
            let Some(tgid) = g.get(&pid).map(|p| p.tgid) else { return -3 };
            let Some(p) = g.get_mut(&tgid) else { return -3 };
            // less likely than it was set to be: only with the right to
            if v < p.oom_min && !cred_cap(&self.cred, self.uid, &self.opener, &None, CAP_SYS_RESOURCE) { return -13; }
            if cred_cap(&self.cred, self.uid, &self.opener, &None, CAP_SYS_RESOURCE) { p.oom_min = v; }
            p.oom_adj = v;
            return data.len() as i64;
        }
        if self.what == MapKind::DropCaches { if matches!(data.first(), Some(b'1'..=b'7')) { crate::fs::diskroot::reclaim_pages(usize::MAX); crate::fs::notify::evict(); } return data.len() as i64; }
        if self.what == MapKind::FaultTrace { crate::trap::TRACE_FAULTS.store(data.first() == Some(&b'1'), Ordering::Relaxed); return data.len() as i64; }
        if off != 0 || data.len() >= 4096 { return -22; }
        if let MapKind::Dump(pid) = self.what {
            let Some(v) = core::str::from_utf8(data).ok().map(|t| t.trim_matches(|c: char| c.is_whitespace() || c == '\0')).and_then(|t| match t.strip_prefix("0x").or(t.strip_prefix("0X")) { Some(h) => u32::from_str_radix(h, 16).ok(), None if t.len() > 1 && t.starts_with('0') => u32::from_str_radix(t, 8).ok(), None => t.parse().ok() }) else { return -22 };
            let mut g = super::PROCS.lock();
            let Some(tgid) = g.get(&pid).map(|p| p.tgid) else { return -3 };
            for p in g.values_mut().filter(|p| p.tgid == tgid) { p.dump_filter = v & 0x1ff; }
            return data.len() as i64;
        }
        if let MapKind::Times(pid) = self.what {
            let r = match core::str::from_utf8(data) { Ok(t) => super::ns::set_offsets(pid, t, |u| self.can(u, CAP_SYS_TIME)), Err(_) => -22 };
            return if r < 0 { r } else { data.len() as i64 };
        }
        if self.what == MapKind::LastPid {
            if !self.can(&with_current(|p| p.userns.clone()), CAP_SYS_ADMIN) { return -1; }
            let Some(v) = core::str::from_utf8(data).ok().and_then(|t| t.trim_matches(|c: char| c.is_whitespace() || c == '\0').parse::<u32>().ok()).filter(|v| *v as i64 <= crate::sysctl::knobs::PID_MAX.get()) else { return -22 };
            super::set_last_pid(v);
            return data.len() as i64;
        }
        if let MapKind::NetConf(id) = self.what {
            let r = match core::str::from_utf8(data) { Ok(t) => crate::net::conf::write(id, t), Err(_) => -22 };
            return if r < 0 { r } else { data.len() as i64 };
        }
        let Ok(text) = core::str::from_utf8(data) else { return -22 };
        let Some(u) = &self.ns else { return -1 }; // the initial namespace's are fixed
        let r = if self.what == MapKind::Setgroups { self.set_groups(u, text.trim()) } else { self.set_map(u, text) };
        match r { Ok(()) => data.len() as i64, Err(e) => e }
    }

    fn set_groups(&self, u: &Arc<UserNs>, text: &str) -> Result<(), i64> {
        if !self.can(&self.ns, CAP_SYS_ADMIN) { return Err(-1); }
        let denied = u.setgroups_deny.load(Ordering::Relaxed);
        match text {
            "deny" => {
                // too late once group ids are mapped
                if !denied && !u.gid_map.lock().is_empty() { return Err(-1); }
                u.setgroups_deny.store(true, Ordering::Relaxed);
                Ok(())
            }
            "allow" if !denied => Ok(()),
            "allow" => Err(-1),
            _ => Err(-22),
        }
    }

    fn set_map(&self, u: &Arc<UserNs>, text: &str) -> Result<(), i64> {
        let gid = self.what == MapKind::Gid;
        let mut map: Vec<(u32, u32, u32)> = Vec::new();
        for l in text.lines().filter(|l| !l.trim().is_empty()) {
            let mut it = l.split_whitespace().map(|x| x.parse::<u32>());
            let (Some(Ok(i)), Some(Ok(o)), Some(Ok(n)), None) = (it.next(), it.next(), it.next(), it.next()) else { return Err(-22) };
            // (id_t)-1 is "no id", and ranges must not wrap or overlap
            if n == 0 || i.checked_add(n).is_none() || o.checked_add(n).is_none() || map.len() == MAX_EXTENTS { return Err(-22); }
            let meets = |a: u32, b: u32, m: u32| (a as u64) < b as u64 + m as u64 && (b as u64) < a as u64 + n as u64;
            if map.iter().any(|&(i2, o2, n2)| meets(i, i2, n2) || meets(o, o2, n2)) { return Err(-22); }
            map.push((i, o, n));
        }
        if map.is_empty() { return Err(-22); }
        if !u.map(gid).lock().is_empty() { return Err(-1); } // written once
        let me = with_current(|p| p.userns.clone());
        if !same_ns(&me, &self.ns) && !same_ns(&me, &u.parent) { return Err(-1); }
        if !self.can(&self.ns, CAP_SYS_ADMIN) || !self.permitted(u, &map, gid)? { return Err(-1); }
        // each range has to lie in one range of the parent
        if let Some(p) = &u.parent {
            let pm = p.map(gid).lock();
            if !map.iter().all(|&(_, o, n)| pm.iter().any(|&(i2, _, n2)| o >= i2 && o as u64 + n as u64 <= i2 as u64 + n2 as u64)) { return Err(-1); }
        }
        *u.map(gid).lock() = map;
        Ok(())
    }

    /// Without privileges in the parent namespace only one's own id can be
    /// mapped, and group ids only once setgroups is off: leaving a group
    /// can grant access that membership denies.
    fn permitted(&self, u: &Arc<UserNs>, map: &[(u32, u32, u32)], gid: bool) -> Result<bool, i64> {
        if let ([(_, o, 1)], true) = (map, u.owner == self.uid) {
            let real = ns_out(&u.parent, *o, gid);
            if !gid && real == Some(self.uid) { return Ok(true); }
            if gid && real == Some(self.gid) && u.setgroups_deny.load(Ordering::Relaxed) { return Ok(true); }
        }
        let cap = if gid { CAP_SETGID } else { CAP_SETUID };
        Ok(self.can(&u.parent, cap) && with_current(|p| p.ns_capable(&u.parent, cap)))
    }
}

/// The map of task `pid`'s namespace with the outer ids as the reader sees
/// them (its own namespace: the parent's ids).
pub fn show_map(pid: u32, gid: bool, s: &mut alloc::string::String) {
    use core::fmt::Write;
    let (ns, me) = {
        let procs = super::PROCS.lock();
        let Some(p) = procs.get(&pid) else { return };
        (p.userns.clone(), procs.get(&super::current_pid()).and_then(|p| p.userns.clone()))
    };
    let Some(u) = &ns else { let _ = writeln!(s, "{:>10} {:>10} {:>10}", 0, 0, u32::MAX); return };
    let reader = if same_ns(&ns, &me) { u.parent.clone() } else { me };
    let map = u.map(gid).lock().clone();
    for (i, o, n) in map {
        let o = ns_out(&u.parent, o, gid).and_then(|r| ns_in(&reader, r, gid)).unwrap_or(u32::MAX);
        let _ = writeln!(s, "{:>10} {:>10} {:>10}", i, o, n);
    }
}

// ------------------------------------------------------------ capget, capset, prctl

/// capset(2), after the header was checked.
pub fn capset(p: &mut Process, eff: u64, perm: u64, inh: u64) -> i64 {
    let c = &mut p.cred;
    let (eff, perm, inh) = (eff & CAP_ALL, perm & CAP_ALL, inh & CAP_ALL);
    if !c.has(CAP_SETPCAP) && inh & !(c.inh | c.perm) != 0 { return -1; }
    if inh & !(c.inh | c.bset) != 0 || perm & !c.perm != 0 || eff & !perm != 0 { return -1; }
    c.eff = eff; c.perm = perm; c.inh = inh;
    c.amb &= perm & inh;
    0
}

/// The prctl options about privileges; None: not one of them.
pub fn prctl(opt: u64, a: u64, b: u64, c: u64, d: u64) -> Option<i64> {
    let zero = b | c | d == 0;
    Some(with_current(|p| {
        let cr = &mut p.cred;
        match opt {
            7 => (cr.secure & SECURE_KEEP_CAPS != 0) as i64,
            8 => { // PR_SET_KEEPCAPS
                if a > 1 { return -22; }
                if cr.secure & (SECURE_KEEP_CAPS << 1) != 0 { return -1; }
                cr.secure = cr.secure & !SECURE_KEEP_CAPS | if a == 1 { SECURE_KEEP_CAPS } else { 0 };
                0
            }
            23 | 24 if a > CAP_LAST as u64 => -22,
            23 => (cr.bset >> a & 1) as i64,
            24 => { if !cr.has(CAP_SETPCAP) { return -1; } cr.bset &= !(1 << a); 0 }
            27 => cr.secure as i64,
            28 => { // PR_SET_SECUREBITS: locked bits stay, locks stay
                let (n, locks) = (a as u32, cr.secure & SECURE_ALL_LOCKS);
                if a > u32::MAX as u64 || n & !(SECURE_ALL_BITS | SECURE_ALL_LOCKS) != 0 || (locks >> 1) & (cr.secure ^ n) != 0 || locks & !n != 0 || !cr.has(CAP_SETPCAP) { return -1; }
                cr.secure = n;
                0
            }
            38 => { if a != 1 || !zero { return -22; } cr.no_new_privs = true; 0 }
            39 => { if a != 0 || !zero { return -22; } cr.no_new_privs as i64 }
            47 => {
                if a == 4 { if !zero { return -22; } cr.amb = 0; return 0; }
                if b > CAP_LAST as u64 || c | d != 0 { return -22; }
                let bit = 1u64 << b;
                match a {
                    1 => (cr.amb & bit != 0) as i64,
                    2 => {
                        if cr.perm & cr.inh & bit == 0 || cr.secure & SECURE_NO_CAP_AMBIENT_RAISE != 0 { return -1; }
                        cr.amb |= bit;
                        0
                    }
                    3 => { cr.amb &= !bit; 0 }
                    _ => -22,
                }
            }
            _ => i64::MIN,
        }
    })).filter(|r| *r != i64::MIN)
}
