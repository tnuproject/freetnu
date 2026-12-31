//! Process number, host name, IPC, cgroup and network namespaces (clone, unshare,
//! setns). Mount namespaces are in fs::mount, user namespaces in cred.
//!
//! Inside the kernel a task has one number, the real one, and nothing else
//! uses any other. A namespace translates at the edge: the arguments and the
//! results of system calls (`translate_in`, `translate_out`), and the numbers
//! in structures where they are read and written. `None` is the first
//! namespace of each kind; while no other exists nothing is translated.
use super::cred::{self, UserNsRef};
use super::{current_pid, with_current, Process, PROCS};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use crate::net::{NetNs, NetNsRef};
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

pub type PidNsRef = Option<Arc<PidNs>>;

/// inode numbers in /proc/PID/ns
static NEXT_ID: AtomicU64 = AtomicU64::new(4_026_540_000);
/// Process namespaces alive.
static LIVE: AtomicU32 = AtomicU32::new(0);
const MAX_LEVEL: u32 = 32;

fn new_id() -> u64 { NEXT_ID.fetch_add(1, Ordering::Relaxed) }

pub struct PidNs {
    pub id: u64,
    pub parent: PidNsRef,
    level: u32,
    pub owner: UserNsRef,
    /// real number of its process 1, once it has one
    pub init: AtomicU32,
    last: AtomicU32,
    /// process 1 is gone: nobody can be born here
    dead: AtomicBool,
    /// number inside -> real, and the other way
    out: Mutex<BTreeMap<u32, u32>>,
    inn: Mutex<BTreeMap<u32, u32>>,
    /// the root of its /proc, while somebody has it mounted
    proc: Mutex<alloc::sync::Weak<crate::fs::vfs::Node>>,
}

static BY_ID: Mutex<BTreeMap<u64, alloc::sync::Weak<PidNs>>> = Mutex::new(BTreeMap::new());
impl Drop for PidNs { fn drop(&mut self) { LIVE.fetch_sub(1, Ordering::Relaxed); BY_ID.lock().remove(&self.id); } }

/// The namespace with this number (0: the first); None if it is gone.
pub fn by_id(id: u64) -> Option<PidNsRef> {
    if id == 0 { return Some(None); }
    let w = BY_ID.lock().get(&id).cloned();
    w?.upgrade().map(Some)
}
/// What `mount -t proc` shows in the current task: the tasks of its namespace.
pub fn proc_root() -> Result<Arc<crate::fs::vfs::Node>, i64> {
    use crate::fs::vfs;
    let Some(ns) = mine() else { return vfs::lookup("/proc", true) };
    let mut g = ns.proc.lock();
    if let Some(n) = g.upgrade() { return Ok(n); }
    let n = vfs::Node::proc_root(ns.id);
    *g = Arc::downgrade(&n);
    Ok(n)
}

impl PidNs {
    pub fn new(parent: PidNsRef, owner: UserNsRef) -> Result<Arc<PidNs>, i64> {
        let level = parent.as_ref().map_or(1, |p| p.level + 1);
        if level > MAX_LEVEL { return Err(-28); }
        LIVE.fetch_add(1, Ordering::Relaxed);
        let ns = Arc::new(PidNs { proc: Mutex::new(alloc::sync::Weak::new()), id: new_id(), parent, level, owner, init: AtomicU32::new(0), last: AtomicU32::new(0), dead: AtomicBool::new(false), out: Mutex::new(BTreeMap::new()), inn: Mutex::new(BTreeMap::new()) });
        BY_ID.lock().insert(ns.id, Arc::downgrade(&ns));
        Ok(ns)
    }
}

/// Namespaces from `ns` up to the one below the first.
fn chain(ns: &PidNsRef) -> impl Iterator<Item = &Arc<PidNs>> { core::iter::successors(ns.as_ref(), |n| n.parent.as_ref()) }

/// The numbers a task has in its namespaces; they are free when it is gone.
pub struct Numbers { ns: PidNsRef, pid: u32 }

impl Numbers {
    pub const fn none() -> Numbers { Numbers { ns: None, pid: 0 } }
    /// `pid` is born in `ns` (`leader`: as a process, not as a thread).
    pub fn give(ns: PidNsRef, pid: u32) -> Result<Numbers, i64> {
        if chain(&ns).any(|n| n.dead.load(Ordering::Relaxed)) { return Err(-12); }
        for n in chain(&ns) {
            let mut out = n.out.lock();
            let mut k = n.last.load(Ordering::Relaxed);
            loop {
                k = if k + 1 >= crate::sysctl::knobs::PID_MAX.get() as u32 { 300 } else { k + 1 };
                if !out.contains_key(&k) { break; }
            }
            n.last.store(k, Ordering::Relaxed);
            out.insert(k, pid);
            n.inn.lock().insert(pid, k);
            if n.init.load(Ordering::Relaxed) == 0 { n.init.store(pid, Ordering::Relaxed); }
        }
        Ok(Numbers { ns, pid })
    }
}

impl Drop for Numbers {
    fn drop(&mut self) {
        for n in chain(&self.ns) { if let Some(k) = n.inn.lock().remove(&self.pid) { n.out.lock().remove(&k); } }
    }
}

/// A host and a domain name of their own.
pub struct Uts { pub id: u64, pub owner: UserNsRef, pub host: Mutex<String>, pub domain: Mutex<String> }

/// IPC and cgroup namespaces: what belongs to one is marked with its number.
pub struct Mark { pub id: u64, pub owner: UserNsRef, ipc: bool, /** the group at the top of a cgroup namespace */ pub root: u16 }
impl Drop for Mark { fn drop(&mut self) { if self.ipc { ENDED.lock().push(self.id); } } }
/// IPC namespaces nobody is in any more, whose objects can go.
pub static ENDED: Mutex<Vec<u64>> = Mutex::new(Vec::new());

/// The namespaces of a task that are not kept elsewhere.
#[derive(Clone, Default)]
pub struct Set {
    pub pid: PidNsRef,
    /// where its children are born, if not here (unshare, setns)
    pub kids: Option<PidNsRef>,
    pub uts: Option<Arc<Uts>>,
    pub ipc: Option<Arc<Mark>>,
    pub cgroup: Option<Arc<Mark>>,
    pub net: NetNsRef,
}

pub const NEWCGROUP: u64 = 0x0200_0000;
pub const NEWUTS: u64 = 0x0400_0000;
pub const NEWIPC: u64 = 0x0800_0000;
pub const NEWPID: u64 = 0x2000_0000;
pub const NEWNET: u64 = 0x4000_0000;
pub const ALL: u64 = NEWNET | NEWCGROUP | NEWUTS | NEWIPC | NEWPID;

impl Set {
    pub fn birth(&self) -> PidNsRef { self.kids.clone().unwrap_or_else(|| self.pid.clone()) }
    /// After unshare(2) or clone(2) with `flags`; the new ones belong to
    /// user namespace `owner`.
    pub fn unshare(&self, flags: u64, owner: &UserNsRef) -> Result<Set, i64> {
        let mut s = self.clone();
        if flags & NEWPID != 0 { s.kids = Some(Some(PidNs::new(self.birth(), owner.clone())?)); }
        if flags & NEWUTS != 0 {
            let (h, d) = match &self.uts { Some(u) => (u.host.lock().clone(), u.domain.lock().clone()), None => (crate::syscall::HOSTNAME.lock().clone(), crate::syscall::DOMAINNAME.lock().clone()) };
            s.uts = Some(Arc::new(Uts { id: new_id(), owner: owner.clone(), host: Mutex::new(h), domain: Mutex::new(d) }));
        }
        if flags & NEWIPC != 0 { s.ipc = Some(Arc::new(Mark { id: new_id(), owner: owner.clone(), ipc: true, root: 0 })); }
        if flags & NEWCGROUP != 0 { s.cgroup = Some(Arc::new(Mark { id: new_id(), owner: owner.clone(), ipc: false, root: super::with_current(|p| p.cgroup) })); }
        if flags & NEWNET != 0 { s.net = Some(NetNs::new(new_id(), owner.clone())); }
        Ok(s)
    }
}

// ------------------------------------------------------------ translation

fn active() -> bool { LIVE.load(Ordering::Relaxed) != 0 }

/// The number of task `real` for somebody in `ns`; 0 if it is not there.
pub fn inner(ns: &PidNsRef, real: u32) -> u32 {
    match ns { Some(n) if real != 0 => n.inn.lock().get(&real).copied().unwrap_or(0), _ => real }
}
/// The other way.
pub fn outer(ns: &PidNsRef, k: u32) -> Option<u32> { match ns { Some(n) if k != 0 => n.out.lock().get(&k).copied(), _ => Some(k) } }

fn mine() -> PidNsRef { if active() { with_current(|p| p.ns.pid.clone()) } else { None } }
/// A real number as the current task sees it (not with PROCS locked).
pub fn show(real: u32) -> u32 { inner(&mine(), real) }
/// A number the current task gave; one that is nobody's stays so.
pub fn real(k: u32) -> u32 { outer(&mine(), k).unwrap_or(NOBODY) }
pub const NOBODY: u32 = 0x7fff_fffe;

/// The task a directory of /proc is of: self, thread-self or a number of `space`.
pub fn named(who: &str, space: u64) -> Option<u32> {
    match who { "self" => Some(with_current(|p| p.tgid)), "thread-self" => Some(current_pid()), w => outer(&by_id(space)?, w.parse().ok()?) }
}

/// Is there a namespace that hides anybody from the current task?
pub fn inside() -> bool { mine().is_some() }

/// Which arguments of a system call are numbers of tasks: (positive only,
/// with the sign of kill(2)).
fn arguments(n: u64, a: &[u64; 6]) -> (u8, u8) {
    match n {
        61 | 62 => (0, 1),
        // setpgid, tgkill, rt_tgsigqueueinfo, kcmp
        109 | 234 | 297 | 312 => (3, 0),
        // rt_sigqueueinfo, getpgid, getsid, sched_*, tkill, get_robust_list,
        // prlimit, process_vm_*, pidfd_open
        121 | 124 | 129 | 142..=145 | 148 | 200 | 203 | 204 | 274 | 302 | 310 | 311 | 314 | 315 | 434 => (1, 0),
        101 => (2, 0),
        // getpriority, setpriority: of a process or a group
        140 | 141 if a[0] <= 1 => (2, 0),
        // ioprio
        251 | 252 if a[0] == 1 || a[0] == 2 => (2, 0),
        247 if a[0] == 1 || a[0] == 2 => (2, 0),
        _ => (0, 0),
    }
}

pub fn translate_in(n: u64, a: &mut [u64; 6]) {
    if !active() { return; }
    let (plain, signed) = arguments(n, a);
    if plain | signed == 0 { return; }
    let ns = mine();
    if ns.is_none() { return; }
    for i in 0..2 {
        let v = a[i] as i32;
        if plain & 1 << i != 0 && v > 0 { a[i] = outer(&ns, v as u32).unwrap_or(NOBODY) as u64; }
        if signed & 1 << i != 0 && v != 0 && v != -1 {
            let r = outer(&ns, v.unsigned_abs()).unwrap_or(NOBODY) as i64;
            a[i] = if v < 0 { -r } else { r } as u64;
        }
    }
}

/// Results that are a number of a task.
pub fn translate_out(n: u64, r: i64) -> i64 {
    if r <= 0 || !active() { return r; }
    match n { 39 | 56 | 57 | 58 | 110 | 111 | 112 | 121 | 124 | 186 | 218 | 435 => show(r as u32) as i64, _ => r }
}

// ------------------------------------------------------------ process 1

/// Is `tgid` the first process of a namespace?
pub fn is_init(p: &Process) -> bool { p.ns.pid.as_ref().is_some_and(|n| n.init.load(Ordering::Relaxed) == p.tgid) }

/// Signals process 1 of a namespace never gets from inside it: those it
/// cannot handle. (What it does not handle is dropped in signal::send_info.)
pub fn shielded(procs: &BTreeMap<u32, Process>, to: u32, sig: u32) -> bool {
    if !active() || !matches!(sig, 9 | 19) { return false; }
    let (Some(t), Some(me)) = (procs.get(&to), procs.get(&current_pid())) else { return false };
    let tns = &t.ns.pid;
    is_init(t) && chain(&me.ns.pid).any(|n| tns.as_ref().is_some_and(|x| Arc::ptr_eq(x, n)))
}

/// Who adopts the children of `p`: process 1 of its namespace.
pub fn reaper(p: &Process) -> u32 {
    match &p.ns.pid { Some(n) if !n.dead.load(Ordering::Relaxed) => n.init.load(Ordering::Relaxed), Some(n) => n.parent.as_ref().map_or(1, |q| q.init.load(Ordering::Relaxed)), None => 1 }
}

/// Process 1 of a namespace ends: the namespace does. The others in it.
pub fn ended(procs: &BTreeMap<u32, Process>, tgid: u32) -> Vec<u32> {
    let Some(n) = procs.get(&tgid).filter(|p| is_init(p)).and_then(|p| p.ns.pid.clone()) else { return Vec::new() };
    n.dead.store(true, Ordering::Relaxed);
    procs.values().filter(|p| p.is_leader() && p.tgid != tgid && chain(&p.ns.pid).any(|x| Arc::ptr_eq(x, &n))).map(|p| p.pid).collect()
}

/// Can somebody in `ns` see the task?
pub fn visible(ns: &PidNsRef, p: &Process) -> bool { ns.is_none() || inner(ns, p.pid) != 0 }

/// What `real` is called in the namespaces of `p`, from the reader's inwards.
pub fn numbers(p: &Process, reader: &PidNsRef, real: u32) -> Vec<u32> {
    let mut v: Vec<u32> = Vec::new();
    for n in chain(&p.ns.pid) {
        v.push(n.inn.lock().get(&real).copied().unwrap_or(0));
        if reader.as_ref().is_some_and(|r| Arc::ptr_eq(r, n)) { v.reverse(); return v; }
    }
    if reader.is_none() { v.push(real); }
    v.reverse();
    v
}

// ------------------------------------------------------------ descriptors

/// An open /proc/PID/ns/NAME.
pub enum NsFile { Pid(PidNsRef), Uts(Option<Arc<Uts>>), Ipc(Option<Arc<Mark>>), Cgroup(Option<Arc<Mark>>), User(UserNsRef), Mnt(Option<Arc<crate::fs::mount::View>>), Net(NetNsRef) }

/// The number of the namespace of mounts a task is in.
pub fn ids_of_mounts(p: &mut Process) -> u64 { ids(p)[0].1 }

/// (name, number) of every namespace of a task, for /proc/PID/ns.
pub fn ids(p: &Process) -> [(&'static str, u64); 8] {
    let mnt = p.view.as_ref().and_then(|v| v.ns.as_ref()).map_or(0, |n| n.id);
    let user = p.userns.as_ref().map_or(0, |u| u.id);
    let pid = |n: &PidNsRef| n.as_ref().map_or(4_026_531_836, |n| n.id);
    [("mnt", if mnt == 0 { 4_026_531_840 } else { 4_026_532_000 + mnt * 2 }), ("user", if user == 0 { 4_026_531_837 } else { 4_026_532_001 + user * 2 }),
     ("pid", pid(&p.ns.pid)), ("pid_for_children", pid(&p.ns.birth())), ("net", p.ns.net.as_ref().map_or(4_026_531_992, |n| n.id)),
     ("uts", p.ns.uts.as_ref().map_or(4_026_531_838, |u| u.id)), ("ipc", p.ns.ipc.as_ref().map_or(4_026_531_839, |u| u.id)),
     ("cgroup", p.ns.cgroup.as_ref().map_or(4_026_531_835, |u| u.id))]
}

impl crate::fs::devfile::DevFile for (NsFile, String) {
    fn label(&self) -> String { self.1.clone() }
    fn ns(&self) -> Option<&NsFile> { Some(&self.0) }
}

/// Open namespace `name` of task `pid` (real number).
pub fn open(pid: u32, name: &str) -> Result<crate::fs::file::FileRef, i64> {
    crate::syscall::pidfd::may_look(pid)?;
    let procs = PROCS.lock();
    // (what has ended is in none)
    let p = procs.get(&pid).filter(|p| !matches!(p.state, super::State::Zombie(_))).ok_or(-2i64)?;
    let id = ids(p).iter().find(|x| x.0 == name).ok_or(-2i64)?.1;
    let f = match name {
        "pid" => NsFile::Pid(p.ns.pid.clone()), "pid_for_children" => NsFile::Pid(p.ns.birth()),
        "uts" => NsFile::Uts(p.ns.uts.clone()), "ipc" => NsFile::Ipc(p.ns.ipc.clone()), "cgroup" => NsFile::Cgroup(p.ns.cgroup.clone()),
        "user" => NsFile::User(p.userns.clone()), "mnt" => NsFile::Mnt(p.view.clone()), _ => NsFile::Net(p.ns.net.clone()),
    };
    drop(procs);
    let kind = if name == "pid_for_children" { "pid" } else { name };
    Ok(crate::fs::devfile::open(Arc::new((f, alloc::format!("{}:[{}]", kind, id))), 0))
}

/// setns(2): `fd` is one of these files, or a pidfd with the kinds to join.
pub fn setns(fd: u64, kinds: u64) -> i64 {
    let f = match crate::syscall::get_fd(fd) { Ok(f) => f, Err(e) => return e };
    if let Ok((pid, _)) = crate::syscall::pidfd::of(&f) {
        if kinds == 0 || kinds & !(ALL | super::CLONE_NEWNS | super::CLONE_NEWUSER) != 0 { return -22; }
        // the user namespace first: it gives the rights for the others
        for (bit, name) in [(super::CLONE_NEWUSER, "user"), (NEWCGROUP, "cgroup"), (NEWUTS, "uts"), (NEWIPC, "ipc"), (NEWPID, "pid"), (NEWNET, "net"), (super::CLONE_NEWNS, "mnt")] {
            if kinds & bit == 0 { continue; }
            let g = match open(pid, name) { Ok(g) => g, Err(e) => return e };
            let r = join(&g, bit);
            if r < 0 { return r; }
        }
        return 0;
    }
    join(&f, kinds)
}

/// The network of process `v`, or behind descriptor `v`, if the caller may put
/// interfaces there.
pub fn net_named(fd: bool, v: u32) -> Result<NetNsRef, i64> {
    let ns = if fd {
        let d = crate::fs::devfile::get(v as u64).ok_or(-9i64)?;
        match d.ns() { Some(NsFile::Net(n)) => n.clone(), _ => return Err(-22) }
    } else {
        let g = open(v as i32 as _, "net")?;
        let g = g.lock();
        let crate::fs::file::FileKind::Dev(d) = &g.kind else { return Err(-22) };
        match d.ns() { Some(NsFile::Net(n)) => n.clone(), _ => return Err(-22) }
    };
    let owner = ns.as_ref().and_then(|n| n.owner.clone());
    if with_current(|p| p.ns_capable(&owner, cred::CAP_NET_ADMIN)) { Ok(ns) } else { Err(-1) }
}

fn join(f: &crate::fs::file::FileRef, kind: u64) -> i64 {
    let g = f.lock();
    let crate::fs::file::FileKind::Dev(d) = &g.kind else { return -22 };
    let d = d.clone();
    drop(g);
    let Some(ns) = d.ns() else { return -22 };
    let is = match ns { NsFile::Pid(_) => NEWPID, NsFile::Uts(_) => NEWUTS, NsFile::Ipc(_) => NEWIPC, NsFile::Cgroup(_) => NEWCGROUP, NsFile::User(_) => super::CLONE_NEWUSER, NsFile::Mnt(_) => super::CLONE_NEWNS, NsFile::Net(_) => NEWNET };
    if kind != 0 && kind != is { return -22; }
    let may = |p: &Process, owner: &UserNsRef| p.ns_capable(owner, cred::CAP_SYS_ADMIN);
    if let NsFile::User(u) = ns {
        let mut procs = PROCS.lock();
        let Some(me) = procs.get(&current_pid()) else { return -3 };
        if cred::same_ns(&me.userns, u) { return -22; }
        if !may(me, u) { return -1; }
        let t = me.tgid;
        if procs.values().filter(|p| p.tgid == t && !matches!(p.state, super::State::Zombie(_))).count() > 1 { return -22; }
        if let Some(p) = procs.get_mut(&current_pid()) {
            p.userns = u.clone();
            p.cred = cred::Cred { sgid: p.cred.sgid, no_new_privs: p.cred.no_new_privs, ..cred::Cred::root() };
        }
        return 0;
    }
    if let NsFile::Mnt(v) = ns {
        let owner = v.as_ref().and_then(|v| v.ns.as_ref()).and_then(|n| n.owner.clone());
        return with_current(|p| {
            if !may(p, &owner) { return -1; }
            // the root of the namespace is the new working directory
            p.cwd_at = v.as_ref().map(|v| v.root.clone());
            p.cwd = String::from("/");
            p.cwd_in = None;
            p.view = v.clone();
            super::own_fs(p);
            0
        });
    }
    with_current(|p| match ns {
        NsFile::Pid(n) => {
            if !may(p, &n.as_ref().and_then(|n| n.owner.clone())) { return -1; }
            // only down: a parent that went up would be born after its child
            if p.ns.pid.is_some() && !chain(n).any(|x| p.ns.pid.as_ref().is_some_and(|m| Arc::ptr_eq(m, x))) { return -22; }
            p.ns.kids = Some(n.clone()); 0
        }
        NsFile::Uts(u) => { if !may(p, &u.as_ref().and_then(|n| n.owner.clone())) { return -1; } p.ns.uts = u.clone(); 0 }
        NsFile::Ipc(u) => { if !may(p, &u.as_ref().and_then(|n| n.owner.clone())) { return -1; } p.ns.ipc = u.clone(); 0 }
        NsFile::Cgroup(u) => { if !may(p, &u.as_ref().and_then(|n| n.owner.clone())) { return -1; } p.ns.cgroup = u.clone(); 0 }
        NsFile::Net(u) => { if !may(p, &u.as_ref().and_then(|n| n.owner.clone())) { return -1; } p.ns.net = u.clone(); 0 }
        _ => -22,
    })
}
