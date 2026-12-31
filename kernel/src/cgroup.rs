//! Control groups, version 2 (/sys/fs/cgroup): tasks in a tree of named
//! groups. A child starts in the group of its parent; a program that starts
//! others (a login service, a container engine) puts them in a group of their
//! own, finds all that came of them there, counts, limits and ends them
//! together.
//!
//! Directories of the tree are groups: mkdir makes one, rmdir removes it when
//! nobody is in it. Files: cgroup.procs, cgroup.threads, cgroup.controllers,
//! cgroup.subtree_control, cgroup.events (with inotify), cgroup.type,
//! cgroup.kill, cgroup.stat, cgroup.max.depth, cgroup.max.descendants,
//! cpu.stat, those of the controller `pids`, and those of `cpu`, `cpuset` and
//! `memory` with cgroup.freeze (limits.rs).
pub mod limits;
pub use limits::{charge, cpus, data, held, io, over, page, pay, ran, share, until, Data};
use crate::fs::vfs::{self, Device, Kind, Node};
use crate::proc::{self, ns, Process, State, PROCS};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use spin::Mutex;

pub const TOP: &str = "/sys/fs/cgroup";
/// The files are `Device::Attr` nodes: FIRST_ID + group * PER + file.
pub const FIRST_ID: u16 = 4096;
const PER: u16 = 64;
const MOST: usize = (u16::MAX - FIRST_ID) as usize / PER as usize;

const PROCS_: u16 = 0; const THREADS: u16 = 1; const CONTROLLERS: u16 = 2; const SUBTREE: u16 = 3; const EVENTS: u16 = 4; const TYPE: u16 = 5;
const KILL: u16 = 6; const STAT: u16 = 7; const DEPTH: u16 = 8; const DESCENDANTS: u16 = 9; const CPU: u16 = 10;
const PIDS: u16 = 11; const PIDS_MAX: u16 = 12; const PIDS_PEAK: u16 = 13; const PIDS_EVENTS: u16 = 14;
/// (name, number, mode, also at the top?)
const FILES: [(&str, u16, u32, bool); 15] = [("cgroup.procs", PROCS_, 0o644, true), ("cgroup.threads", THREADS, 0o644, true), ("cgroup.controllers", CONTROLLERS, 0o444, true),
    ("cgroup.subtree_control", SUBTREE, 0o644, true), ("cgroup.events", EVENTS, 0o444, false), ("cgroup.type", TYPE, 0o644, false), ("cgroup.kill", KILL, 0o200, false),
    ("cgroup.stat", STAT, 0o444, true), ("cgroup.max.depth", DEPTH, 0o644, true), ("cgroup.max.descendants", DESCENDANTS, 0o644, true), ("cpu.stat", CPU, 0o444, true),
    ("pids.current", PIDS, 0o444, false), ("pids.max", PIDS_MAX, 0o644, false), ("pids.peak", PIDS_PEAK, 0o444, false), ("pids.events", PIDS_EVENTS, 0o444, false)];

struct Group { dir: Arc<Node>, name: String, parent: u16, /** the controllers its children have */ gives: u8, most: Option<u32>, peak: u32, refused: u32, /** processor time of the tasks that ended in it */ past_us: u64, /** programs that decide about devices */ devs: Vec<Arc<crate::bpf::Prog>>, multi: bool, l: limits::Limits, /** file data and shared memory it pays for */ data: Arc<Data> }
static GROUPS: Mutex<Vec<Option<Group>>> = Mutex::new(Vec::new());
/// Is there any group besides the top one? (Most systems never have.)
static USED: AtomicBool = AtomicBool::new(false);
static PAST_US: AtomicU64 = AtomicU64::new(0);

fn fill(id: u16, dir: &Arc<Node>, uid: u32, gid: u32) {
    let mut g = dir.inner.lock();
    let Kind::Dir(m) = &mut g.kind else { return };
    for (name, n, mode, top) in FILES.into_iter().chain(limits::FILES) {
        if id == 0 && !top { continue; }
        m.insert(name.to_string(), Node::new(Kind::Dev(Device::Attr(FIRST_ID + id * PER + n)), mode, uid, gid));
    }
}

pub fn init() {
    let Ok(dir) = vfs::mkdir_p(TOP, 0o755, 0, 0) else { return };
    fill(0, &dir, 0, 0);
    GROUPS.lock().push(Some(Group { dir, name: String::new(), parent: 0, gives: limits::ALL, most: None, peak: 0, refused: 0, past_us: 0, devs: Vec::new(), multi: false, l: limits::Limits::new(), data: Default::default() }));
}

/// The group a directory is.
fn of(dir: u64) -> Option<u16> { GROUPS.lock().iter().position(|g| g.as_ref().is_some_and(|g| g.dir.ino == dir)).map(|i| i as u16) }

/// Is `id` the group `top` or one below it?
fn within(gs: &[Option<Group>], mut id: u16, top: u16) -> bool {
    loop {
        if id == top { return true; }
        if id == 0 { return false; }
        let Some(Some(g)) = gs.get(id as usize) else { return false };
        id = g.parent;
    }
}
fn inside(top: u16) -> Vec<bool> { let gs = GROUPS.lock(); (0..gs.len()).map(|i| gs[i].is_some() && within(&gs, i as u16, top)).collect() }

/// Path of a group, seen from the group `root` of a cgroup namespace.
fn path(id: u16, root: u16) -> String {
    let gs = GROUPS.lock();
    let way = |mut id: u16| { let mut v = Vec::new(); while id != 0 { let Some(Some(g)) = gs.get(id as usize) else { break }; v.push((id, g.name.clone())); id = g.parent; } v.reverse(); v };
    let (a, b) = (way(id), way(root));
    let same = a.iter().zip(&b).take_while(|(x, y)| x.0 == y.0).count();
    let mut s = String::new();
    for _ in same..b.len() { s.push_str("/.."); }
    for (_, n) in &a[same..] { s.push('/'); s.push_str(n); }
    if s.is_empty() { s.push('/'); }
    s
}

/// /proc/PID/cgroup
pub fn show(pid: u32) -> String {
    let id = PROCS.lock().get(&pid).map_or(0, |p| p.cgroup);
    format!("0::{}\n", path(id, view()))
}
/// The group at the top of the caller's cgroup namespace.
fn view() -> u16 { proc::with_current(|p| p.ns.cgroup.as_ref().map_or(0, |m| m.root)) }

/// What to mount for a caller.
pub fn root_dir() -> Option<Arc<Node>> { let v = view(); GROUPS.lock().get(v as usize)?.as_ref().map(|g| g.dir.clone()) }

/// Something is to be made in `dir`. None: an ordinary directory.
pub fn make(dir: &Arc<Node>, name: &str, kind: &Kind, uid: u32, gid: u32) -> Option<Result<Arc<Node>, i64>> {
    let parent = of(dir.ino)?;
    if !matches!(kind, Kind::Dir(_)) { return Some(Err(-13)); }
    if name.contains('\n') { return Some(Err(-22)); }
    if let Kind::Dir(m) = &dir.inner.lock().kind { if m.contains_key(name) { return Some(Err(-17)); } }
    // (there are only so many for everybody)
    if uid != 0 && GROUPS.lock().iter().flatten().filter(|g| g.dir.inner.lock().uid == uid).count() >= MOST / 4 { return Some(Err(-11)); }
    let node = Node::new_dir(0o755, uid, gid);
    let id = {
        let mut gs = GROUPS.lock();
        let at = match gs.iter().position(|g| g.is_none()) { Some(i) => i, None => { if gs.len() >= MOST { return Some(Err(-11)); } gs.push(None); gs.len() - 1 } };
        gs[at] = Some(Group { dir: node.clone(), name: name.to_string(), parent, gives: 0, most: None, peak: 0, refused: 0, past_us: 0, devs: Vec::new(), multi: false, l: limits::Limits::new(), data: Default::default() });
        limits::apply(&gs);
        at as u16
    };
    USED.store(true, Relaxed);
    fill(id, &node, uid, gid);
    if let Kind::Dir(m) = &mut dir.inner.lock().kind { m.insert(name.to_string(), node.clone()); }
    crate::fs::anonfd::notify(dir.ino, name, crate::fs::anonfd::IN_CREATE | crate::fs::anonfd::IN_ISDIR);
    Some(Ok(node))
}

/// `name` is to be removed from `dir`. None: an ordinary directory.
pub fn remove(dir: &Arc<Node>, name: &str, want_dir: bool) -> Option<Result<(), i64>> {
    of(dir.ino)?;
    let node = match &dir.inner.lock().kind { Kind::Dir(m) => m.get(name).cloned(), _ => None };
    let Some(node) = node else { return Some(Err(-2)) };
    let Some(id) = of(node.ino) else { return Some(Err(if want_dir { -20 } else { -1 })) };
    if !want_dir { return Some(Err(-21)); }
    if GROUPS.lock().iter().enumerate().any(|(i, g)| i != 0 && g.as_ref().is_some_and(|g| g.parent == id)) || PROCS.lock().values().any(|p| p.cgroup == id && !matches!(p.state, State::Zombie(_))) { return Some(Err(-16)); }
    let g = { let mut gs = GROUPS.lock(); let g = gs[id as usize].take(); limits::apply(&gs); g };
    // what it used counts for the group above
    if let Some(g) = g {
        add_past(g.parent, g.past_us);
        let above = if g.parent == 0 { None } else { GROUPS.lock().get(g.parent as usize).and_then(|p| p.as_ref()).map(|p| p.data.clone()) };
        g.data.move_to(above);
    }
    // the dead it had stay nowhere
    for p in PROCS.lock().values_mut() { if p.cgroup == id { p.cgroup = 0; } }
    if let Kind::Dir(m) = &mut node.inner.lock().kind { m.clear(); }
    node.inner.lock().nlink = 0;
    if let Kind::Dir(m) = &mut dir.inner.lock().kind { m.remove(name); }
    crate::fs::anonfd::notify(dir.ino, name, crate::fs::anonfd::IN_DELETE | crate::fs::anonfd::IN_ISDIR);
    Some(Ok(()))
}
fn add_past(id: u16, us: u64) { if id == 0 { PAST_US.fetch_add(us, Relaxed); } else if let Some(Some(g)) = GROUPS.lock().get_mut(id as usize) { g.past_us += us; } }

/// Is `dir` or what is in it part of the tree? (It cannot be renamed.)
pub fn holds(dir: &Arc<Node>) -> bool { of(dir.ino).is_some() }

// ------------------------------------------------------------ devices

/// Has any group a program that decides about devices?
static DEVS: AtomicBool = AtomicBool::new(false);

pub fn group_of(dir: &Arc<Node>) -> Option<u16> { of(dir.ino) }

/// `multi`: with others; otherwise instead of the one there. `old`: in its place.
pub fn attach(id: u16, p: Arc<crate::bpf::Prog>, multi: bool, old: Option<u32>) -> Result<(), i64> {
    let was = {
        let mut gs = GROUPS.lock();
        let Some(Some(g)) = gs.get_mut(id as usize) else { return Err(-19) };
        if !g.devs.is_empty() && g.multi != multi { return Err(-1); }
        let was = if let Some(o) = old { let i = g.devs.iter().position(|d| d.id == o).ok_or(-2i64)?; Some(core::mem::replace(&mut g.devs[i], p)) }
            else if !multi { let w = g.devs.pop(); g.devs.push(p); w }
            else if g.devs.iter().any(|d| d.id == p.id) { return Err(-22) }
            else if g.devs.len() >= 64 { return Err(-7) }
            else { g.devs.push(p); None };
        g.multi = multi;
        was
    };
    drop(was);
    DEVS.store(true, Relaxed);
    Ok(())
}
pub fn detach(id: u16, prog: Option<u32>) -> Result<(), i64> {
    let gone = {
        let mut gs = GROUPS.lock();
        let Some(Some(g)) = gs.get_mut(id as usize) else { return Err(-19) };
        let i = match prog { Some(p) => g.devs.iter().position(|d| d.id == p), None if !g.multi && !g.devs.is_empty() => Some(0), None => return Err(-22) };
        g.devs.remove(i.ok_or(-2i64)?)
    };
    drop(gone);
    Ok(())
}
pub fn attached(id: u16) -> (Vec<u32>, bool) { GROUPS.lock().get(id as usize).and_then(|g| g.as_ref()).map_or((Vec::new(), false), |g| (g.devs.iter().map(|d| d.id).collect(), g.multi)) }

/// May the caller use a device? `access`: 1 make a node, 2 read, 4 write.
/// Every program of its group and of those above has to agree.
pub fn may_use(d: Device, access: u32) -> bool {
    if !DEVS.load(Relaxed) || matches!(d, Device::Attr(_) | Device::BootFile(_) | Device::Efi(_)) { return true; }
    let mut id = proc::with_current(|p| p.cgroup);
    let mut all = Vec::new();
    {
        let gs = GROUPS.lock();
        loop {
            let Some(Some(g)) = gs.get(id as usize) else { break };
            all.extend(g.devs.iter().cloned());
            if id == 0 { break; }
            id = g.parent;
        }
    }
    all.iter().all(|p| p.device(matches!(d, Device::Blk(_)), access, crate::syscall::fs::rdev_of(d)))
}

/// May a task of group `id` have a child? (PROCS is locked.)
pub fn may_fork(id: u16, procs: &BTreeMap<u32, Process>) -> bool {
    if id == 0 { return true; }
    let mut gs = GROUPS.lock();
    let mut up = id;
    let mut full = None;
    while up != 0 {
        let Some(Some(g)) = gs.get(up as usize) else { break };
        let (most, parent) = (g.most, g.parent);
        let n = procs.values().filter(|p| p.cgroup != 0 && !matches!(p.state, State::Zombie(_)) && within(&gs, p.cgroup, up)).count() as u32 + 1;
        if most.is_some_and(|m| n > m) { full = Some(up); break; }
        if let Some(Some(g)) = gs.get_mut(up as usize) { g.peak = g.peak.max(n); }
        up = parent;
    }
    if let Some(Some(g)) = full.and_then(|f| gs.get_mut(f as usize)) { g.refused += 1; return false; }
    true
}

/// A task of group `id` ended after `us` of processor time (PROCS is locked,
/// the task a zombie already).
pub fn left(id: u16, us: u64, procs: &BTreeMap<u32, Process>) {
    if !USED.load(Relaxed) { PAST_US.fetch_add(us, Relaxed); return; }
    add_past(id, us);
    emptied(id, procs);
}

/// Tell who watches cgroup.events of the groups that have nobody any more.
fn emptied(id: u16, procs: &BTreeMap<u32, Process>) {
    let mut up = id;
    while up != 0 {
        let (dir, parent) = {
            let gs = GROUPS.lock();
            let Some(Some(g)) = gs.get(up as usize) else { return };
            if procs.values().any(|p| p.cgroup != 0 && !matches!(p.state, State::Zombie(_)) && within(&gs, p.cgroup, up)) { return; }
            (g.dir.clone(), g.parent)
        };
        changed(&dir);
        up = parent;
    }
}
fn changed(dir: &Arc<Node>) {
    crate::fs::anonfd::notify(dir.ino, "cgroup.events", crate::fs::anonfd::IN_MODIFY);
    let file = match &dir.inner.lock().kind { Kind::Dir(m) => m.get("cgroup.events").cloned(), _ => None };
    if let Some(f) = file { crate::fs::anonfd::notify(f.ino, "", crate::fs::anonfd::IN_MODIFY); }
}

pub fn attr_read(at: u16) -> String {
    let (id, file) = ((at - FIRST_ID) / PER, (at - FIRST_ID) % PER);
    let mut s = String::new();
    match file {
        PROCS_ | THREADS => {
            let pids: Vec<u32> = PROCS.lock().values().filter(|p| p.cgroup == id && !matches!(p.state, State::Zombie(_)) && (file == THREADS || p.pid == p.tgid)).map(|p| p.pid).collect();
            for p in pids { let _ = writeln!(s, "{}", ns::show(p)); }
        }
        // what the group above lets it use
        CONTROLLERS => { let gs = GROUPS.lock(); let up = gs.get(id as usize).and_then(|g| g.as_ref()).map_or(0, |g| g.parent); s.push_str(&limits::names(if id == 0 { limits::ALL } else { gs[up as usize].as_ref().map_or(0, |g| g.gives) })); s.push('\n'); }
        SUBTREE => { s.push_str(&limits::names(GROUPS.lock().get(id as usize).and_then(|g| g.as_ref()).map_or(0, |g| g.gives))); s.push('\n'); }
        EVENTS => { let i = inside(id); let any = PROCS.lock().values().any(|p| !matches!(p.state, State::Zombie(_)) && i.get(p.cgroup as usize) == Some(&true)); let _ = write!(s, "populated {}\nfrozen {}\n", any as u8, limits::frozen(id) as u8); }
        TYPE => s.push_str("domain\n"),
        STAT => { let n = inside(id).iter().filter(|x| **x).count().saturating_sub(1); let _ = write!(s, "nr_descendants {}\nnr_dying_descendants 0\n", n); }
        DEPTH | DESCENDANTS => s.push_str("max\n"),
        CPU => {
            let i = inside(id);
            let past: u64 = if id == 0 { PAST_US.load(Relaxed) } else { 0 } + GROUPS.lock().iter().zip(&i).filter(|x| *x.1).filter_map(|x| x.0.as_ref()).map(|g| g.past_us).sum::<u64>();
            let us = past + PROCS.lock().values().filter(|p| !matches!(p.state, State::Zombie(_)) && i.get(p.cgroup as usize) == Some(&true)).map(|p| p.cpu_us).sum::<u64>();
            let _ = write!(s, "usage_usec {}\nuser_usec {}\nsystem_usec 0\n", us, us);
            limits::stat(id, &mut s);
        }
        PIDS => { let i = inside(id); let n = PROCS.lock().values().filter(|p| !matches!(p.state, State::Zombie(_)) && i.get(p.cgroup as usize) == Some(&true)).count(); let _ = writeln!(s, "{}", n); }
        PIDS_MAX | PIDS_PEAK | PIDS_EVENTS => if let Some(Some(g)) = GROUPS.lock().get(id as usize) {
            let _ = match (file, g.most) { (PIDS_MAX, Some(n)) => writeln!(s, "{}", n), (PIDS_MAX, None) => writeln!(s, "max"), (PIDS_PEAK, _) => writeln!(s, "{}", g.peak), _ => writeln!(s, "max {}", g.refused) };
        },
        _ => limits::read(id, file, &mut s),
    }
    s
}

pub fn attr_write(at: u16, data: &[u8]) -> i64 {
    let (id, file) = ((at - FIRST_ID) / PER, (at - FIRST_ID) % PER);
    let Ok(t) = core::str::from_utf8(data) else { return -22 };
    let t = t.trim_end_matches(['\n', '\0']).trim();
    let done = data.len() as i64;
    match file {
        PROCS_ | THREADS => {
            let Ok(n) = t.parse::<u32>() else { return -22 };
            let (me, uid, space) = proc::with_current(|p| (p.tgid, p.uid, p.ns.pid.clone()));
            let Some(pid) = (if n == 0 { Some(me) } else { ns::outer(&space, n) }) else { return -3 };
            let to = match GROUPS.lock().get(id as usize) { Some(Some(g)) => g.dir.clone(), _ => return -19 };
            let mut procs = PROCS.lock();
            let Some((tgid, from, owner, kernel)) = procs.get(&pid).filter(|p| !matches!(p.state, State::Zombie(_))).map(|p| (p.tgid, p.cgroup, p.uid, p.kthread)) else { return -3 };
            if kernel { return -22; }
            // somebody else moves only their own, between groups given to them
            // or out of the top one, which limits nothing
            if uid != 0 {
                let mine = |g: u16| GROUPS.lock().get(g as usize).is_some_and(|x| x.as_ref().is_some_and(|x| x.dir.inner.lock().uid == uid));
                if owner != uid || !mine(id) || from != 0 && !mine(from) { return -13; }
            }
            let was = GROUPS.lock().get(id as usize).is_some_and(|_| !procs.values().any(|p| p.cgroup == id && !matches!(p.state, State::Zombie(_))));
            for p in procs.values_mut().filter(|p| p.tgid == tgid) { p.cgroup = id; proc::runq::mark(p.pid); }
            emptied(from, &procs);
            drop(procs);
            if tgid == me { crate::arch::smp::this().group = id; }
            if was && id != 0 { changed(&to); }
            done
        }
        SUBTREE => {
            let (mut on, mut off) = (0u8, 0u8);
            for w in t.split_whitespace() {
                let Some(name) = w.strip_prefix(['+', '-']) else { return -22 };
                let Some(i) = limits::NAMES.iter().position(|n| *n == name) else { return -2 };
                if w.starts_with('+') { on |= 1 << i; off &= !(1 << i); } else { off |= 1 << i; on &= !(1 << i); }
            }
            let mut gs = GROUPS.lock();
            // (only what it has itself)
            let up = gs.get(id as usize).and_then(|g| g.as_ref()).map_or(0, |g| g.parent);
            let has = if id == 0 { limits::ALL } else { gs[up as usize].as_ref().map_or(0, |g| g.gives) };
            if on & !has != 0 { return -2; }
            if let Some(Some(g)) = gs.get_mut(id as usize) { g.gives = g.gives & !off | on; }
            done
        }
        KILL => {
            if t != "1" { return -34; }
            end_all(id);
            done
        }
        PIDS_MAX => {
            let most = if t == "max" { None } else { match t.parse::<u32>() { Ok(n) => Some(n), Err(_) => return -22 } };
            if let Some(Some(g)) = GROUPS.lock().get_mut(id as usize) { g.most = most; }
            done
        }
        TYPE => if t == "domain" { done } else { -95 },
        DEPTH | DESCENDANTS => done,
        _ => match limits::write(id, file, t) { Ok(()) => done, Err(e) => e },
    }
}

/// May the caller start a task right in this group (CLONE_INTO_CGROUP)?
pub fn may_enter(id: u16) -> i64 {
    let (uid, from) = proc::with_current(|p| (p.uid, p.cgroup));
    let gs = GROUPS.lock();
    let mine = |g: u16| gs.get(g as usize).is_some_and(|x| x.as_ref().is_some_and(|x| x.dir.inner.lock().uid == uid));
    if gs.get(id as usize).is_none_or(|g| g.is_none()) { return -19; }
    if uid != 0 && (!mine(id) || from != 0 && !mine(from)) { return -13; }
    0
}
/// A task was started in it: if it is the only one, that is news.
pub fn entered(id: u16) {
    let n = PROCS.lock().values().filter(|p| p.cgroup == id && !matches!(p.state, State::Zombie(_))).count();
    let dir = match GROUPS.lock().get(id as usize) { Some(Some(g)) if id != 0 && n == 1 => g.dir.clone(), _ => return };
    changed(&dir);
}

/// Everybody in it and below ends.
fn end_all(id: u16) {
    let i = inside(id);
    let mut procs = PROCS.lock();
    let all: Vec<u32> = procs.values().filter(|p| p.pid == p.tgid && !matches!(p.state, State::Zombie(_)) && i.get(p.cgroup as usize) == Some(&true)).map(|p| p.pid).collect();
    for p in all { proc::signal::send_group(&mut procs, p, proc::signal::Info::new(9, 0x80)); }
}
