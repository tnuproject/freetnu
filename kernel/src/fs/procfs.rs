//! /proc: files whose contents are generated when opened.
use super::vfs::{self, Kind, Node, ProcFile};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;

pub fn init() {
    let _ = vfs::mkdir_p("/proc", 0o555, 0, 0);
    for (name, p) in [
        ("meminfo", ProcFile::Meminfo), ("uptime", ProcFile::Uptime), ("cpuinfo", ProcFile::Cpuinfo),
        ("version", ProcFile::Version), ("cmdline", ProcFile::Cmdline), ("mounts", ProcFile::Mounts),
        ("pci", ProcFile::Pci), ("wlandevs", ProcFile::WlanDevs), ("loadavg", ProcFile::Loadavg), ("sched_debug", ProcFile::SchedDebug), ("lock_stat", ProcFile::LockStat), ("bootimage", ProcFile::BootImage), ("free_debug", ProcFile::FreeDebug), ("stat", ProcFile::Stat),
        ("filesystems", ProcFile::Filesystems), ("interrupts", ProcFile::Interrupts), ("swaps", ProcFile::Swaps), ("keys", ProcFile::Keys), ("key-users", ProcFile::KeyUsers), ("diskstats", ProcFile::DiskStats), ("kallsyms", ProcFile::Kallsyms), ("partitions", ProcFile::Partitions), ("rootimage", ProcFile::RootImage),
    ] {
        let _ = vfs::create(&format!("/proc/{}", name), Kind::Proc(p), 0o444, 0, 0);
    }
    let _ = vfs::mkdir_p("/proc/net", 0o555, 0, 0);
    for (name, p) in [
        ("dev", ProcFile::NetDev), ("route", ProcFile::NetRoute), ("arp", ProcFile::NetArp), ("tcp", ProcFile::NetTcp),
        ("udp", ProcFile::NetUdp), ("tcp6", ProcFile::NetTcp6), ("udp6", ProcFile::NetUdp6), ("if_inet6", ProcFile::NetIfInet6),
        ("ipv6_route", ProcFile::NetIpv6Route), ("unix", ProcFile::NetUnix), ("wireless", ProcFile::NetWireless), ("wlan", ProcFile::NetWlan), ("wwan", ProcFile::NetWwan),
    ] {
        let _ = vfs::create(&format!("/proc/net/{}", name), Kind::Proc(p), 0o444, 0, 0);
    }
    let _ = vfs::mkdir_p("/proc/driver", 0o555, 0, 0);
    let _ = vfs::create("/proc/driver/gpu", Kind::Proc(ProcFile::Gpu), 0o444, 0, 0);
    let _ = vfs::mkdir_p("/proc/acpi", 0o555, 0, 0);
    let _ = vfs::create("/proc/acpi/devices", Kind::Proc(ProcFile::AcpiDevices), 0o444, 0, 0);
    let _ = vfs::mkdir_p("/proc/sysvipc", 0o555, 0, 0);
    let _ = vfs::create("/proc/sysvipc/shm", Kind::Proc(ProcFile::SysvShm), 0o444, 0, 0);
    let _ = vfs::create("/proc/sysvipc/sem", Kind::Proc(ProcFile::SysvSem), 0o444, 0, 0);
    let _ = vfs::create("/proc/sysvipc/msg", Kind::Proc(ProcFile::SysvMsg), 0o444, 0, 0);
    let _ = vfs::create("/proc/locks", Kind::Proc(ProcFile::Locks), 0o444, 0, 0);
    let _ = vfs::mkdir_p("/proc/sys/fs/mqueue", 0o555, 0, 0);
    let _ = vfs::mkdir_p("/proc/sys/kernel", 0o555, 0, 0);
    let _ = vfs::mkdir_p("/sys/kernel/mm/ksm", 0o755, 0, 0);
    for (i, n) in crate::mm::ksm::TOLD.iter().enumerate() { let _ = vfs::create(&format!("/sys/kernel/mm/ksm/{}", n), Kind::Proc(ProcFile::Ksm(i as u8)), 0o444, 0, 0); }
    crate::syscall::numa::publish();
    let _ = vfs::write_file("/proc/config.gz", &super::config::file(), 0o444);
    let _ = vfs::create("/proc/sys/kernel/ns_last_pid", Kind::Proc(ProcFile::LastPid), 0o644, 0, 0);
    let _ = vfs::write_file("/proc/sys/kernel/ostype", b"FreeTNU\n", 0o444);
    let _ = vfs::create("/proc/sys/kernel/osrelease", Kind::Proc(ProcFile::Release), 0o444, 0, 0);
    // bubblewrap and the Steam Runtime read these
    let _ = vfs::write_file("/proc/sys/kernel/overflowuid", b"65534\n", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/overflowgid", b"65534\n", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/cap_last_cap", b"40\n", 0o444);
    let _ = vfs::mkdir_p("/proc/sys/fs", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/sys/kernel/ngroups_max", b"65536\n", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/version", format!("{}\n", crate::BUILD).as_bytes(), 0o444);
    let _ = vfs::write_file("/proc/sys/fs/aio-nr", b"0\n", 0o444);
    let _ = vfs::write_file("/proc/sys/fs/overflowuid", b"65534\n", 0o444);
    let _ = vfs::write_file("/proc/sys/fs/overflowgid", b"65534\n", 0o444);
    let _ = vfs::mkdir_p("/proc/sys/kernel/seccomp", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/sys/kernel/seccomp/actions_avail", b"kill_process kill_thread trap errno user_notif trace log allow\n", 0o444);
    let _ = vfs::mkdir_p("/proc/sys/net/ipv4", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/sys/net/ipv4/tcp_available_congestion_control", b"reno\n", 0o444);
    let _ = vfs::write_file("/proc/sys/net/ipv4/tcp_congestion_control", b"reno\n", 0o444);
    let _ = vfs::write_file("/proc/sys/fs/file-max", b"9223372036854775807\n", 0o444);
    let _ = vfs::mkdir_p("/proc/sys/user", 0o555, 0, 0);
    let _ = vfs::mkdir_p("/proc/sys/vm", 0o555, 0, 0);
    let _ = vfs::create("/proc/kpageflags", Kind::Proc(ProcFile::PageFlags), 0o400, 0, 0);
    let _ = vfs::create("/proc/kpagecount", Kind::Proc(ProcFile::PageCount), 0o400, 0, 0);
    let _ = vfs::create("/proc/sys/vm/drop_caches", Kind::Proc(ProcFile::DropCaches), 0o200, 0, 0);
    let _ = vfs::mkdir_p("/proc/sys/debug", 0o555, 0, 0);
    let _ = vfs::create("/proc/sys/debug/exception-trace", Kind::Proc(ProcFile::FaultTrace), 0o644, 0, 0);
    let _ = vfs::mkdir_p("/proc/sys/fs/inotify", 0o555, 0, 0);
    let _ = vfs::mkdir_p("/proc/sys/net/ipv4", 0o555, 0, 0);
    for (i, d) in ["/proc/sys/net/ipv4/conf", "/proc/sys/net/ipv6/conf"].iter().enumerate() { if let Ok(n) = vfs::mkdir_p(d, 0o555, 0, 0) { CONF[i].store(n.ino, core::sync::atomic::Ordering::Relaxed); } }
    if let Ok(n) = vfs::lookup("/proc", true) { vfs::PROC_ROOT_INO.store(n.ino, core::sync::atomic::Ordering::Relaxed); }
}

/// /proc/sys/net/ipv4/conf and ipv6/conf: a directory for each interface the
/// caller's network has.
static CONF: [core::sync::atomic::AtomicU64; 2] = [const { core::sync::atomic::AtomicU64::new(u64::MAX) }; 2];
pub fn conf_dir(ino: u64) -> Option<bool> { CONF.iter().position(|c| c.load(core::sync::atomic::Ordering::Relaxed) == ino).map(|i| i == 1) }
pub fn conf(v6: bool, name: &str) -> Option<alloc::sync::Arc<Node>> {
    use crate::net::conf;
    let index = conf::index(name)?;
    // who runs this network may change it
    let uid = if crate::syscall::net_admin() { crate::proc::with_current(|p| p.uid) } else { 0 };
    let dir = Node::new_dir(0o555, uid, 0);
    let vars: alloc::vec::Vec<&str> = if v6 { conf::V6.iter().map(|v| v.0).collect() } else { conf::V4.iter().map(|v| v.0).collect() };
    if let Kind::Dir(m) = &mut dir.inner.lock().kind { for (i, v) in vars.iter().enumerate() { m.insert(String::from(*v), Node::new(Kind::Proc(ProcFile::NetConf(conf::id(v6, i, index))), 0o644, uid, 0)); } }
    Some(dir)
}

/// /proc/self and /proc/<pid>: generated on lookup. `space`: the pid
/// namespace this /proc shows, whoever looks.
pub fn dynamic(name: &str, space: u64) -> Option<alloc::sync::Arc<Node>> {
    use crate::proc::{ns, current_pid};
    let me = ns::by_id(space)?;
    let procs = crate::proc::PROCS.lock();
    let pid = match name {
        // (links to the directory of the one who looks, by its number here)
        "self" | "thread-self" => {
            let t = current_pid();
            let (k, own) = (ns::inner(&me, procs.get(&t)?.tgid), ns::inner(&me, t));
            if k == 0 { return None; }
            let l = Node::new(Kind::Symlink(if name == "self" { alloc::format!("{}", k) } else { alloc::format!("{}/task/{}", k, own) }), 0o777, 0, 0);
            l.inner.lock().disk_size = space;
            return Some(l);
        }
        n => { let k: u32 = n.parse().ok()?; let pid = ns::outer(&me, k)?; procs.get(&pid)?; pid }
    };
    let p = procs.get(&pid).filter(|p| ns::visible(&me, p))?;
    let view = procs.get(&current_pid()).and_then(|c| c.view.clone());
    // (a program on a volume that has been taken away is still at its place there)
    let show = |path: &str, at: Option<&super::mount::Pos>| { let s = super::mount::show_path(path, at, view.as_deref()); s.strip_prefix("(unreachable)").map(String::from).unwrap_or(s) };
    // of a task that changed its ids, only root may look at more
    let (uid, gid) = if p.dumpable == 0 && procs.get(&current_pid()).is_some_and(|c| c.tgid != p.tgid) { crate::proc::cred::owner_of_hidden(p) } else { (p.uid, p.gid) };
    let dead = matches!(p.state, crate::proc::State::Zombie(_));
    // paths as the reader sees them (chroot, mount namespace); empty for whom
    // they are not: where somebody works and what he runs is his affair
    let open = procs.get(&current_pid()).is_none_or(|c| crate::proc::cred::may_look(c, p));
    let [exe, cwd, proot] = if !open { [const { String::new() }; 3] } else {
        [show(&p.exe, p.exe_at.as_deref()), show(&p.cwd, p.cwd_at.as_deref()), match &p.view { Some(v) => show("/", Some(&v.root)), None => String::from("/") }]
    };
    let spaces = ns::ids(p);
    let began = p.start_ms;
    drop(procs);
    let dir = Node::new_dir(0o555, uid, gid);
    {
        let mut g = dir.inner.lock();
        // (which process of this number it is)
        g.disk_size = began;
        let Kind::Dir(m) = &mut g.kind else { return None };
        let mut add = |n: &str, k: Kind, mode: u32| { let n2 = Node::new(k, mode, uid, gid); n2.inner.lock().disk_size = space; m.insert(String::from(n), n2); };
        // (a dead task is nowhere)
        if !dead {
            add("exe", Kind::Symlink(exe), 0o777);
            add("cwd", Kind::Symlink(cwd), 0o777);
            add("root", Kind::Symlink(proot), 0o777);
        }
        add("stat", Kind::Proc(ProcFile::PidStat(pid)), 0o444);
        add("status", Kind::Proc(ProcFile::PidStatus(pid)), 0o444);
        add("cmdline", Kind::Proc(ProcFile::PidCmdline(pid)), 0o444);
        add("comm", Kind::Proc(ProcFile::PidComm(pid)), 0o644);
        add("maps", Kind::Proc(ProcFile::PidMaps(pid)), 0o444);
        add("environ", Kind::Proc(ProcFile::PidEnviron(pid)), 0o400);
        add("mem", Kind::Proc(ProcFile::PidMem(pid)), 0o600);
        add("auxv", Kind::Proc(ProcFile::PidAuxv(pid)), 0o400);
        add("pagemap", Kind::Proc(ProcFile::PidPages(pid)), 0o400);
        add("smaps", Kind::Proc(ProcFile::PidSmaps(pid, false)), 0o400);
        add("smaps_rollup", Kind::Proc(ProcFile::PidSmaps(pid, true)), 0o400);
        add("mounts", Kind::Proc(ProcFile::PidMounts(pid)), 0o444);
        add("mountinfo", Kind::Proc(ProcFile::PidMountinfo(pid)), 0o444);
        add("coredump_filter", Kind::Proc(ProcFile::PidDump(pid)), 0o644);
        add("timens_offsets", Kind::Proc(ProcFile::PidTimes(pid)), 0o644);
        add("uid_map", Kind::Proc(ProcFile::PidUidMap(pid)), 0o644);
        add("gid_map", Kind::Proc(ProcFile::PidGidMap(pid)), 0o644);
        add("setgroups", Kind::Proc(ProcFile::PidSetgroups(pid)), 0o644);
        add("limits", Kind::Proc(ProcFile::PidLimits(pid)), 0o444);
        add("statm", Kind::Proc(ProcFile::PidStatm(pid)), 0o444);
        add("io", Kind::Proc(ProcFile::PidIo(pid)), 0o400);
        add("oom_score", Kind::Proc(ProcFile::PidAuxZero(pid)), 0o444);
        add("oom_score_adj", Kind::Proc(ProcFile::PidOomAdj(pid)), 0o644);
        add("oom_adj", Kind::Proc(ProcFile::PidOomOld(pid)), 0o644);
        add("cgroup", Kind::Proc(ProcFile::PidCgroup(pid)), 0o444);
        add("loginuid", Kind::Proc(ProcFile::PidOom(pid)), 0o444);
        m.insert(String::from("stack"), Node::new(Kind::Proc(ProcFile::PidStack(pid)), 0o400, 0, 0));
        m.insert(String::from("ns"), ns_dir(spaces, uid, gid));
        // the descriptors, the threads: filled in when somebody goes there
        for (n, vol, mode) in [("fd", FDS, 0o500), ("fdinfo", FDINFO, 0o555), ("task", TASKS, 0o555)] {
            let d = Node::new_dir(mode, uid, gid);
            { let mut t = d.inner.lock(); (t.loaded, t.vol, t.disk, t.disk_size) = (false, vol, pid, space); }
            m.insert(String::from(n), d);
        }
    }
    Some(dir)
}

/// /proc/PID/ns: the namespaces of a task.
fn ns_dir(spaces: impl IntoIterator<Item = (&'static str, u64)>, uid: u32, gid: u32) -> alloc::sync::Arc<Node> {
    let ns = Node::new_dir(0o511, uid, gid);
    if let Kind::Dir(nm) = &mut ns.inner.lock().kind {
        for (n, id) in spaces { nm.insert(String::from(n), Node::new(Kind::Symlink(format!("{}:[{}]", n.trim_end_matches("_for_children"), id)), 0o777, uid, gid)); }
    }
    ns
}

/// The `vol` of a /proc/PID/task, fd or fdinfo directory; `disk` is the process.
pub const TASKS: u16 = u16::MAX;
const FDS: u16 = u16::MAX - 1;
pub const FDINFO: u16 = u16::MAX - 2;

pub fn load_dir(dir: &Node, vol: u16) { if vol == TASKS { load_tasks(dir) } else { load_fds(dir, vol == FDINFO) } }

/// /proc/PID/fd: links to what is open; fdinfo: a text about each.
/// A task's name as programs know it: at most 15 bytes.
fn comm(name: &str) -> &str { let mut n = name.len().min(15); while !name.is_char_boundary(n) { n -= 1; } &name[..n] }

fn load_fds(dir: &Node, info: bool) {
    let (pid, uid, gid) = { let g = dir.inner.lock(); (g.disk, g.uid, g.gid) };
    let (files, view) = {
        let p = crate::proc::PROCS.lock();
        (p.get(&pid).map(|p| p.files.clone()), p.get(&crate::proc::current_pid()).and_then(|c| c.view.clone()))
    };
    let fds: Vec<(usize, crate::fs::file::FileRef)> = files.map_or(Vec::new(), |f| f.lock().fds.iter().enumerate().filter_map(|(i, f)| Some((i, f.as_ref()?.clone()))).collect());
    let made: Vec<(String, alloc::sync::Arc<Node>)> = fds.into_iter().map(|(i, f)| {
        let n = if info { Node::new(Kind::Proc(ProcFile::PidFdInfo(pid, i as u32)), 0o400, uid, gid) } else {
            let (d, at) = (crate::fs::file::describe(&f), f.lock().at.clone());
            let d = if at.is_some() || d.starts_with('/') { super::mount::show_path(&d, at.as_deref(), view.as_deref()) } else { d };
            // (only getcwd says that a place cannot be reached: bwrap looks for
            // what these links name from its own mount namespace)
            Node::new(Kind::Symlink(d.strip_prefix("(unreachable)").map(String::from).unwrap_or(d)), 0o700, uid, gid)
        };
        (format!("{}", i), n)
    }).collect();
    let mut g = dir.inner.lock();
    g.loaded = true;
    if let Kind::Dir(m) = &mut g.kind { m.extend(made); }
}

/// /proc/PID/task: a directory for each thread.
pub fn load_tasks(dir: &Node) {
    let (pid, uid, gid, space) = { let g = dir.inner.lock(); (g.disk, g.uid, g.gid, g.disk_size) };
    let tids: Vec<u32> = { let p = crate::proc::PROCS.lock(); let tgid = p.get(&pid).map_or(0, |x| x.tgid); if tgid == 0 { Vec::new() } else { p.values().filter(|t| t.tgid == tgid).map(|t| t.pid).collect() } };
    let ns = crate::proc::ns::by_id(space);
    let mut g = dir.inner.lock();
    g.loaded = true;
    let (Some(ns), Kind::Dir(m)) = (ns, &mut g.kind) else { return };
    for t in tids {
        let d = Node::new_dir(0o555, uid, gid);
        // (a thread may have gone to other namespaces than the rest)
        let spaces = crate::proc::PROCS.lock().get(&t).map(crate::proc::ns::ids);
        if let Kind::Dir(f) = &mut d.inner.lock().kind {
            for (n, k, mode) in [("stat", ProcFile::PidStat(t), 0o444), ("status", ProcFile::PidStatus(t), 0o444), ("comm", ProcFile::PidComm(t), 0o644), ("cmdline", ProcFile::PidCmdline(t), 0o444), ("statm", ProcFile::PidStatm(t), 0o444), ("children", ProcFile::PidChildren(t), 0o444), ("mem", ProcFile::PidMem(t), 0o600), ("auxv", ProcFile::PidAuxv(t), 0o400), ("maps", ProcFile::PidMaps(t), 0o444)] {
                { let x = Node::new(Kind::Proc(k), mode, uid, gid); x.inner.lock().disk_size = space; f.insert(String::from(n), x); }
            }
            if let Some(s) = spaces { f.insert(String::from("ns"), ns_dir(s, uid, gid)); }
        }
        m.insert(format!("{}", crate::proc::ns::inner(&ns, t)), d);
    }
}

/// R, S, T, Z.
fn state_of(p: &crate::proc::Process) -> char {
    match p.state { crate::proc::State::Zombie(_) => 'Z', _ if crate::ptrace::held(p) => 't', _ if p.stop != 0 => 'T', crate::proc::State::Blocked(_) => 'S', _ => 'R' }
}

/// Bytes of address space.
fn vsize(p: &crate::proc::Process) -> u64 { p.space.as_ref().map_or(0, |s| s.vmas.lock().iter().map(|v| v.end - v.start).sum()) }

/// Of a program's memory: its arguments (a program may write another title
/// there, which can go on into the environment) or its environment.
fn block(pid: u32, env: bool) -> Option<Vec<u8>> {
    let (space, (a, e, end)) = { let g = crate::proc::PROCS.lock(); let p = g.get(&pid)?; (p.space.clone()?, p.args_at) };
    let get = |from: u64, to: u64| { let mut b = alloc::vec![0u8; to.saturating_sub(from).min(1 << 20) as usize]; space.read(from, &mut b).then_some(b) };
    if env { return get(e, end); }
    let mut b = get(a, e)?;
    if b.last().is_some_and(|c| *c != 0) {
        let more = get(e, end)?;
        b.extend(more.iter().take_while(|c| **c != 0));
        if let Some(n) = b.iter().position(|c| *c == 0) { b.truncate(n); }
        b.push(0);
    }
    Some(b)
}

/// /proc/PID/stack (root only): what every thread of the process waits for and
/// where it is, to find out why a program hangs.
fn stacks(pid: u32, s: &mut String) {
    use crate::mm::paging::{map_name, translate, Backing};
    use crate::proc::{Block, State};
    let procs = crate::proc::PROCS.lock();
    let Some(tgid) = procs.get(&pid).map(|p| p.tgid) else { return };
    let now = crate::arch::pit::uptime_ns();
    for (tid, p) in procs.iter().filter(|(_, p)| p.tgid == tgid) {
        let _ = write!(s, "{} {} ", tid, p.name);
        let left = |dl: u64| if dl == 0 { String::from("no timeout") } else { format!("{} ms left", (dl as i64 - now as i64) / 1_000_000) };
        let b = match &p.state {
            State::Blocked(b) => b,
            State::Zombie(_) => { s.push_str("zombie\n"); continue }
            _ => { let _ = writeln!(s, "running (cpu {})", p.on_cpu as i64 - 1); continue }
        };
        match b {
            Block::Files(v, dl) => {
                let _ = writeln!(s, "waits for files, {}", left(*dl));
                for (f, ev) in v { let _ = writeln!(s, "    {} events={:x} ready={:x}", crate::fs::file::describe(f), ev, crate::fs::file::poll(f)); }
            }
            Block::Epoll(e, dl) => { let _ = writeln!(s, "waits in epoll, {}", left(*dl)); e.lock().show(s); }
            Block::Futex(on, dl) => { let _ = writeln!(s, "waits for futex {:x?}, {}", on.first().map_or(0, |k| k.0.1), left(*dl)); }
            Block::Until(t) => { let _ = writeln!(s, "sleeps, {}", left(*t)); }
            Block::Tty(n) => { let _ = writeln!(s, "reads tty{}", n); }
            Block::PipeRead(q) => { let _ = writeln!(s, "reads {}", crate::fs::file::pipe_name(q)); }
            Block::Fifo(..) => { let _ = writeln!(s, "opens a FIFO"); }
            Block::PipeWrite(q) => { let _ = writeln!(s, "writes {}", crate::fs::file::pipe_name(q)); }
            Block::Child(c, _) => { let _ = writeln!(s, "waits for child {}", c); }
            Block::Vfork(c) => { let _ = writeln!(s, "waits for vfork child {}", c); }
            Block::Seq(_, _, dl) => { let _ = writeln!(s, "waits for a lock or a message, {}", left(*dl)); }
            Block::Forever => s.push_str("waits for a signal\n"),
            Block::Signal(set, dl) => { let _ = writeln!(s, "waits for the signals {:x}, {}", set, left(*dl)); }
            Block::Sleep(dl, intr) => { let _ = writeln!(s, "sleeps in the kernel{}, {}", if *intr { " (a signal ends it)" } else { "" }, left(*dl)); }
        }
        let Some(sp) = p.space.as_ref() else { continue };
        // the user's registers are in the frame of the system call
        let tf = unsafe { &*(p.frame as *const crate::arch::idt::TrapFrame) };
        let vmas = sp.vmas.lock();
        let place = |v: u64| vmas.at(v).filter(|m| m.prot & 4 != 0).and_then(|m| match (map_name(&m.backing), &m.backing) {
            (Some(n), Backing::File { offset, .. }) => Some(format!("{}+{:#x}", n.rsplit('/').next().unwrap_or(&n), v - m.start + offset)),
            _ => None,
        });
        let mut trace: Vec<String> = place(tf.rip).into_iter().collect();
        for i in 0..1024u64 {
            if trace.len() >= 16 { break; }
            let a = tf.rsp.wrapping_add(i * 8);
            if a >= crate::mm::paging::USER_TOP { break; }
            let Some(ph) = translate(sp.pml4, a) else { break };
            if let Some(t) = place(unsafe { *(crate::mm::phys_to_virt(ph & !7) as *const u64) }) { trace.push(t); }
        }
        let _ = writeln!(s, "    syscall {} ({:#x}, {:#x}, {:#x}, {:#x}): {}", tf.nr() as i64, tf.args()[0], tf.args()[1], tf.args()[2], tf.args()[3], trace.join(" < "));
    }
}

/// `space`: the pid namespace of the /proc it is in.
/// A line of /proc/PID/maps.
fn mapping(s: &mut String, v: &crate::mm::paging::Vma, exe: &str) {
    use crate::mm::paging::Backing;
    let r = if v.prot & 1 != 0 { 'r' } else { '-' };
    let w = if v.prot & 2 != 0 { 'w' } else { '-' };
    let x = if v.prot & 4 != 0 { 'x' } else { '-' };
    let file = crate::mm::paging::map_name(&v.backing);
    let off = match &v.backing { Backing::File { offset, .. } | Backing::Shm { offset, .. } | Backing::Dev { offset, .. } => *offset, _ => 0 };
    let shared = matches!(&v.backing, Backing::Shm { shared: true, .. } | Backing::Dev { .. } | Backing::Phys { .. });
    let name = match (v.name, &file) { ("vdso", _) => "[vdso]", ("vvar", _) => "[vvar]", (_, Some(f)) => f.as_str(), ("stack", _) => "[stack]", ("heap", _) => "[heap]", ("elf", _) => exe, _ => "" };
    let _ = writeln!(s, "{:012x}-{:012x} {}{}{}{} {:08x} 00:00 0          {}", v.start, v.end, r, w, x, if shared { 's' } else { 'p' }, off, name);
}

/// The part of /proc/PID/smaps that says what is in memory. (A page of a file
/// counts as clean: what is still to be written is the page cache's affair.)
fn in_memory(s: &mut String, u: &crate::mm::paging::Usage) {
    let k = &u.kinds;
    for (name, kb) in [("Rss", u.pages * 4), ("Pss", u.parts / 1024), ("Pss_Dirty", if u.pages == 0 { 0 } else { u.parts / 1024 * u.anon / u.pages }), ("Shared_Clean", k[2] * 4), ("Shared_Dirty", k[3] * 4), ("Private_Clean", k[0] * 4), ("Private_Dirty", k[1] * 4),
        ("Referenced", u.pages * 4), ("Anonymous", u.anon * 4), ("KSM", 0), ("LazyFree", 0), ("AnonHugePages", 0), ("ShmemPmdMapped", 0), ("FilePmdMapped", 0), ("Shared_Hugetlb", 0), ("Private_Hugetlb", 0), ("Swap", u.swapped * 4), ("SwapPss", u.swapped * 4)] {
        let _ = writeln!(s, "{}:{:>w$} kB", name, kb, w = 23 - name.len());
    }
}

pub fn generate(p: ProcFile, space: u64) -> Vec<u8> {
    let mut s = String::new();
    let Some(me) = crate::proc::ns::by_id(space) else { return Vec::new() };
    match p {
        ProcFile::Meminfo => {
            let (total, free) = crate::mm::pmm::stats();
            let (hs, hu) = crate::mm::heap::stats();
            let _ = writeln!(s, "MemTotal:     {:>10} kB", total * 4);
            let _ = writeln!(s, "MemFree:      {:>10} kB", free * 4);
            let (cached, dirty) = crate::fs::diskroot::page_cache();
            let _ = writeln!(s, "MemAvailable: {:>10} kB", crate::mm::pmm::available() * 4 + cached / 1024);
            let _ = writeln!(s, "Buffers:      {:>10} kB", 0);
            let _ = writeln!(s, "Cached:       {:>10} kB", cached / 1024);
            let _ = writeln!(s, "Dirty:        {:>10} kB", dirty / 1024);
            let _ = writeln!(s, "SwapCached:   {:>10} kB\nSwapTotal:    {:>10} kB\nSwapFree:     {:>10} kB\nShmem:        {:>10} kB\nSReclaimable: {:>10} kB", 0, crate::mm::swap::stats().0 * 4, (crate::mm::swap::stats().0.saturating_sub(crate::mm::swap::stats().1)) * 4, 0, 0);
            let _ = writeln!(s, "CommitLimit:  {:>10} kB\nCommitted_AS: {:>10} kB", crate::syscall::mem::commit_limit() / 1024, crate::syscall::mem::committed() / 1024);
            let _ = writeln!(s, "KernelHeap:   {:>10} kB", hs / 1024);
            let _ = writeln!(s, "KernelHeapUsed:{:>9} kB", hu / 1024);
        }
        ProcFile::Uptime => {
            let us = crate::arch::pit::uptime_us().saturating_add_signed(crate::proc::ns::time_off(true) / 1000);
            let idle: u64 = (0..crate::arch::smp::count()).map(crate::arch::smp::idle_ticks).sum();
            let _ = writeln!(s, "{}.{:02} {}.{:02}", us / 1_000_000, (us / 10_000) % 100, idle / 1000, idle / 10 % 100);
        }
        #[cfg(target_arch = "aarch64")]
        ProcFile::Cpuinfo => crate::arch::cpu::describe(&mut s),
        #[cfg(target_arch = "x86_64")]
        ProcFile::Cpuinfo => {
            let mut b = [0u8; 48]; let mut v = [0u8; 12];
            let (c1, c7) = (crate::arch::cpu::cpuid(1, 0), crate::arch::cpu::cpuid(7, 0));
            let x = crate::proc::xcr0();
            let mut f = String::from("fpu tsc cx8 apic cmov mmx fxsr sse sse2 ht syscall nx lm");
            for (bit, name) in [(0, "pni"), (1, "pclmulqdq"), (9, "ssse3"), (12, "fma"), (13, "cx16"), (19, "sse4_1"), (20, "sse4_2"), (21, "x2apic"), (22, "movbe"), (23, "popcnt"), (25, "aes"), (29, "f16c"), (30, "rdrand")] {
                if c1.ecx & (1 << bit) != 0 && (bit != 12 && bit != 29 || x & 4 != 0) { f.push(' '); f.push_str(name); }
            }
            if crate::proc::xsave_on() { f.push_str(" xsave"); }
            if x & 4 != 0 { f.push_str(" avx"); if c7.ebx & (1 << 5) != 0 { f.push_str(" avx2"); } }
            for (bit, name) in [(3, "bmi1"), (8, "bmi2"), (19, "adx"), (29, "sha_ni")] { if c7.ebx & (1 << bit) != 0 { f.push(' '); f.push_str(name); } }
            if x & 0xE0 == 0xE0 {
                for (bit, name) in [(16, "avx512f"), (17, "avx512dq"), (28, "avx512cd"), (30, "avx512bw"), (31, "avx512vl")] { if c7.ebx & (1 << bit) != 0 { f.push(' '); f.push_str(name); } }
            }
            let vendor = String::from(crate::arch::cpu::vendor(&mut v));
            let model = String::from(crate::arch::cpu::brand_string(&mut b));
            let n = crate::arch::smp::count();
            for i in 0..n {
                let apic = crate::arch::smp::cpu(i).lapic_id;
                let _ = writeln!(s, "processor\t: {}\nvendor_id\t: {}\ncpu family\t: {}\nmodel\t\t: {}\nmodel name\t: {}\nstepping\t: {}", i, vendor, match (c1.eax >> 8) & 0xF { 15 => 15 + (c1.eax >> 20 & 0xFF), n => n }, ((c1.eax >> 4) & 0xF) | ((c1.eax >> 12) & 0xF0), model, c1.eax & 0xF);
                let _ = writeln!(s, "cpu MHz\t\t: {}.000\nphysical id\t: 0\nsiblings\t: {}\ncore id\t\t: {}\ncpu cores\t: {}\napicid\t\t: {}\nfpu\t\t: yes\nflags\t\t: {}\nbugs\t\t: {}\n", crate::arch::pit::tsc_mhz(), n, i, n, apic, f, crate::arch::spec::bugs());
            }
        }
        ProcFile::Release => { let _ = writeln!(s, "{}", crate::syscall::process::release(false)); }
        ProcFile::Version => { let _ = writeln!(s, "{}", crate::VERSION_STRING); }
        ProcFile::Cmdline => { let more = crate::laststop::more(); let _ = writeln!(s, "{}{}{}", crate::cmdline(), if more.is_empty() { "" } else { " " }, more); }
        ProcFile::PidMountinfo(pid) => if let Some(v) = view_of(pid) { super::mount::mountinfo(v.as_deref(), &mut s) },
        ProcFile::PidMounts(pid) => if let Some(v) = view_of(pid) { super::mount::proc_mounts(v.as_deref(), &mut s) },
        ProcFile::Mounts => if let Some(v) = view_of(crate::proc::current_pid()) { super::mount::proc_mounts(v.as_deref(), &mut s) },
        ProcFile::PidStack(pid) => stacks(pid, &mut s),
        ProcFile::PidDump(pid) => { let v = crate::proc::PROCS.lock().get(&pid).map_or(0, |p| p.dump_filter); let _ = writeln!(s, "{:08x}", v); }
        ProcFile::PidTimes(pid) => crate::proc::ns::show_offsets(pid, &mut s),
        ProcFile::PidUidMap(pid) => crate::proc::cred::show_map(pid, false, &mut s),
        ProcFile::PidGidMap(pid) => crate::proc::cred::show_map(pid, true, &mut s),
        ProcFile::PidSetgroups(pid) => {
            let deny = crate::proc::PROCS.lock().get(&pid).and_then(|t| t.userns.clone()).map(|u| u.setgroups_deny.load(core::sync::atomic::Ordering::Relaxed)).unwrap_or(false);
            s.push_str(if deny { "deny\n" } else { "allow\n" });
        }
        ProcFile::Stat => {
            // USER_HZ = 100: timer ticks are 1 ms
            use core::sync::atomic::Ordering::Relaxed;
            let n = crate::arch::smp::count();
            let khz = crate::arch::pit::tsc_khz().max(1);
            // programs, the kernel, nothing to do
            let per: alloc::vec::Vec<[u64; 3]> = (0..n).map(|i| {
                let c = crate::arch::smp::cpu(i);
                let busy = c.busy_ticks.load(Relaxed) / 10;
                let sys = (c.sys_all.load(Relaxed) / khz / 10).min(busy);
                [busy - sys, sys, crate::arch::smp::idle_ticks(i) / 10]
            }).collect();
            let t = per.iter().fold([0; 3], |a, x| [a[0] + x[0], a[1] + x[1], a[2] + x[2]]);
            let _ = writeln!(s, "cpu  {} 0 {} {} 0 0 0 0 0 0", t[0], t[1], t[2]);
            for (i, p) in per.iter().enumerate() { let _ = writeln!(s, "cpu{} {} 0 {} {} 0 0 0 0 0 0", i, p[0], p[1], p[2]); }
            let running = (0..n).filter(|&i| crate::arch::smp::cpu(i).current.load(Relaxed) != 0).count().max(1);
            let _ = writeln!(s, "btime {}\nprocesses {}\nprocs_running {}\nprocs_blocked 0", crate::time::boot_time(), crate::proc::count(), running);
        }
        ProcFile::Filesystems => s.push_str(filesystems()),
        ProcFile::Interrupts => {
            let n = crate::arch::smp::count();
            s.push_str("     ");
            for i in 0..n { let _ = write!(s, "      CPU{}", i); }
            s.push('\n');
            let mut line = |name: &str, what: &str, of: &dyn Fn(&crate::arch::smp::PerCpu) -> u64| {
                let _ = write!(s, "{:>3}:", name);
                for i in 0..n { let _ = write!(s, " {:>9}", of(crate::arch::smp::cpu(i))); }
                let _ = writeln!(s, "  {}", what);
            };
            line("0", "LAPIC     timer", &|c| c.timer_irqs.load(core::sync::atomic::Ordering::Relaxed));
            line("RES", "Rescheduling interrupts", &|c| c.calls.load(core::sync::atomic::Ordering::Relaxed));
            crate::drivers::irq::report(&mut s);
        }
        ProcFile::Ksm(i) => { let _ = writeln!(s, "{}", crate::mm::ksm::told(i)); }
        ProcFile::NodeInfo => { s.push_str(&crate::syscall::numa::meminfo()); }
        ProcFile::LastPid => { let _ = writeln!(s, "{}", crate::proc::last_pid()); }
        ProcFile::DiskStats => { s.push_str(&crate::drivers::block::proc_stats()); }
        ProcFile::BlkStat(b) => { s.push_str(&crate::drivers::block::stat_line(b as usize)); s.push('\n'); }
        // (where the kernel is: only for those who may know)
        ProcFile::Kallsyms => {
            let may = crate::proc::cred::capable(crate::proc::cred::CAP_SYSLOG);
            let mut all: Vec<(u64, &str)> = crate::ksyms::all().collect();
            all.sort_unstable();
            s.reserve(all.len() * 40);
            for (a, n) in all { let _ = writeln!(s, "{:016x} T {}", if may { a } else { 0 }, n); }
        }
        ProcFile::Partitions => { s.push_str(&crate::drivers::block::proc_partitions()); }
        ProcFile::RootImage => { s.push_str(&crate::fs::persist::status()); }
        ProcFile::Keys => s.push_str(&crate::syscall::keys::show()),
        ProcFile::KeyUsers => s.push_str(&crate::syscall::keys::show_users()),
        ProcFile::Swaps => { s.push_str(&crate::mm::swap::report()); }
        ProcFile::NetDev | ProcFile::NetRoute | ProcFile::NetArp | ProcFile::NetTcp | ProcFile::NetUdp | ProcFile::NetTcp6
        | ProcFile::NetUdp6 | ProcFile::NetIfInet6 | ProcFile::NetIpv6Route | ProcFile::NetUnix | ProcFile::NetWireless | ProcFile::NetWlan | ProcFile::NetWwan => {
            crate::net::procfs(p, &mut s);
        }
        ProcFile::NetAttr(i, a) => s.push_str(&crate::net::sysfs::read(i, a).unwrap_or_default()),
        ProcFile::PidStatus(pid) => pid_status(pid, &me, &mut s),
        ProcFile::PidMem(_) | ProcFile::PidPages(_) | ProcFile::PageFlags | ProcFile::PageCount => {} // not text (FileKind::Mem, Pages)
        ProcFile::PidAuxv(pid) => {
            let Some((space, (at, n))) = crate::proc::PROCS.lock().get(&pid).and_then(|p| Some((p.space.clone()?, p.aux_at))) else { return Vec::new() };
            let mut b = alloc::vec![0u8; n as usize];
            return if space.read(at, &mut b) { b } else { Vec::new() };
        }
        ProcFile::PidEnviron(pid) => return block(pid, true).unwrap_or_default(),
        ProcFile::PidCmdline(pid) => match block(pid, false) {
            Some(b) if !b.is_empty() => return b,
            _ => if let Some(p) = crate::proc::PROCS.lock().get(&pid) { if p.space.is_some() { for a in &p.cmdline { s.push_str(a); s.push('\0'); } } }
        },
        ProcFile::DropCaches => {}
        ProcFile::FaultTrace => s.push_str(if crate::trap::TRACE_FAULTS.load(core::sync::atomic::Ordering::Relaxed) { "1\n" } else { "0\n" }),
        ProcFile::PidAuxZero(_) => s.push_str("0\n"),
        ProcFile::PidOomAdj(pid) => { let v = crate::proc::oom_adj(pid); let _ = writeln!(s, "{}", v); }
        ProcFile::PidOomOld(pid) => { let v = crate::proc::oom_adj(pid); let _ = writeln!(s, "{}", if v == 1000 { 15 } else { v * 17 / 1000 }); }
        ProcFile::PidFdInfo(pid, fd) => {
            let files = crate::proc::PROCS.lock().get(&pid).map(|p| p.files.clone());
            let Some(f) = files.and_then(|f| f.lock().fds.get(fd as usize).cloned().flatten()) else { return Vec::new() };
            let (pos, flags, mount) = { let g = f.lock(); (g.offset, g.flags, g.mount_id()) };
            let ino = super::file::node_of(&f).map_or(0, |n| n.number(&n.inner.lock()));
            let _ = write!(s, "pos:\t{}\nflags:\t0{:o}\nmnt_id:\t{}\nino:\t{}\n", pos, flags, mount, ino);
            let group = match &f.lock().kind { super::file::FileKind::Inotify(g) => Some(g.clone()), super::file::FileKind::Dev(d) => d.any().and_then(|a| a.downcast_ref::<super::notify::Fan>()).map(|f| f.0.clone()), _ => None };
            if let Some(g) = group { super::notify::show(&g, &mut s); }
            if let Ok((p, _)) = crate::syscall::pidfd::of(&f) {
                let n = crate::proc::ns::show(p);
                let n = if crate::proc::PROCS.lock().contains_key(&p) { n as i64 } else { -1 };
                let _ = write!(s, "Pid:\t{}\nNSpid:\t{}\n", n, n);
            }
        }
        ProcFile::PidCgroup(pid) => s.push_str(&crate::cgroup::show(pid)),
        ProcFile::PidOom(_) => s.push_str("4294967295\n"), // loginuid: not set
        ProcFile::PidIo(_) => s.push_str("rchar: 0\nwchar: 0\nsyscr: 0\nsyscw: 0\nread_bytes: 0\nwrite_bytes: 0\ncancelled_write_bytes: 0\n"),
        ProcFile::PidLimits(pid) => {
            let Some((l, n)) = crate::proc::PROCS.lock().get(&pid).map(|p| (p.limits, p.nofile)) else { return Vec::new() };
            let _ = writeln!(s, "{:<25} {:<20} {:<20} {:<10}", "Limit", "Soft Limit", "Hard Limit", "Units");
            let show = |v: u64| if v == u64::MAX { String::from("unlimited") } else { format!("{}", v) };
            for (i, (name, unit)) in [("Max cpu time", "seconds"), ("Max file size", "bytes"), ("Max data size", "bytes"), ("Max stack size", "bytes"), ("Max core file size", "bytes"), ("Max resident set", "bytes"), ("Max processes", "processes"), ("Max open files", "files"),
                ("Max locked memory", "bytes"), ("Max address space", "bytes"), ("Max file locks", "locks"), ("Max pending signals", "signals"), ("Max msgqueue size", "bytes"), ("Max nice priority", ""), ("Max realtime priority", ""), ("Max realtime timeout", "us")].iter().enumerate() {
                let (a, b) = if i == 7 { (n.0 as u64, n.1 as u64) } else { l[i] };
                let _ = writeln!(s, "{:<25} {:<20} {:<20} {:<10}", name, show(a), show(b), unit);
            }
        }
        ProcFile::NetConf(id) => if let Some(v) = crate::net::conf::read(id) { let _ = writeln!(s, "{}", v); },
        ProcFile::PidChildren(pid) => {
            // (a parent is a process here: its first thread has them all)
            let procs = crate::proc::PROCS.lock();
            for p in procs.values().filter(|p| p.is_leader() && p.ppid == pid) {
                let k = crate::proc::ns::inner(&me, p.pid);
                if k != 0 { let _ = write!(s, "{} ", k); }
            }
        }
        ProcFile::PidStatm(pid) => if let Some(p) = crate::proc::PROCS.lock().get(&pid) { let _ = writeln!(s, "{} {} 0 0 0 {} 0", vsize(p) / 4096, p.mem_kb() / 4, p.mem_kb() / 4); },
        ProcFile::PidStat(pid) | ProcFile::PidComm(pid) | ProcFile::PidMaps(pid) | ProcFile::PidSmaps(pid, _) => {
            let procs = crate::proc::PROCS.lock();
            let num = |v: u32| crate::proc::ns::inner(&me, v);
            if let Some(pr) = procs.get(&pid) {
                match p {
                    ProcFile::PidStat(_) => {
                        let (tty, fg) = if pr.sid == 0 { (0, -1) } else if let Some((n, fg)) = crate::tty::of_session(pr.sid) { (4 << 8 | n as u32 + 1, fg as i64) }
                            else if let Some((i, fg)) = crate::pty::of_session(pr.sid) { (136 << 8 | i as u32, fg as i64) } else { (0, -1) };
                        let threads = procs.values().filter(|t| t.tgid == pr.tgid).count();
                        let mut used = pr.own;
                        used.add(&pr.dead);
                        let us = pr.cpu_us + pr.dead_us;
                        let (sys, ksys) = (used.sys_us(us), pr.kids.sys_us(pr.child_us));
                        let prio = if pr.rtprio != 0 { -1 - pr.rtprio as i64 } else { 20 + pr.nice as i64 };
                        let _ = writeln!(s, "{} ({}) {} {} {} {} {} {} 0 {} {} {} {} {} {} {} {} {} {} {} 0 {} {} {} 18446744073709551615 0 0 0 0 0 {} {} 0 0 0 0 0 17 {} {} {} 0 0 0 0 0 0 0 0 0 0 0",
                            num(pid), comm(&pr.name), state_of(pr), num(pr.ppid), num(pr.pgid), num(pr.sid), tty, if fg > 0 { num(fg as u32) as i64 } else { fg }, used.minor, pr.kids.minor, used.major, pr.kids.major, (us - sys) / 10_000, sys / 10_000, (pr.child_us - ksys) / 10_000, ksys / 10_000, prio, pr.nice, threads, pr.start_ms / 10,
                            vsize(pr), pr.mem_kb() / 4, pr.sig.pending & 0x7fff_ffff, pr.sig.mask & 0x7fff_ffff, pr.home.load(core::sync::atomic::Ordering::Relaxed), pr.rtprio, pr.policy);
                    }
                    ProcFile::PidComm(_) => { let _ = writeln!(s, "{}", comm(&pr.name)); }
                    ProcFile::PidMaps(_) => if let Some(sp) = &pr.space { for v in sp.vmas.lock().iter() { mapping(&mut s, v, &pr.exe); } },
                    ProcFile::PidSmaps(_, all) => if let Some(sp) = &pr.space {
                        let mut sum = crate::mm::paging::Usage::default();
                        let (mut from, mut to) = (0, 0);
                        for v in sp.vmas.lock().iter() {
                            let u = sp.usage(v.start, v.end);
                            if from == 0 { from = v.start; }
                            to = v.end;
                            if all {
                                (sum.pages, sum.anon, sum.swapped, sum.parts) = (sum.pages + u.pages, sum.anon + u.anon, sum.swapped + u.swapped, sum.parts + u.parts);
                                for i in 0..4 { sum.kinds[i] += u.kinds[i]; }
                                continue;
                            }
                            mapping(&mut s, v, &pr.exe);
                            let _ = writeln!(s, "Size: {:>18} kB\nKernelPageSize: {:>8} kB\nMMUPageSize: {:>11} kB", (v.end - v.start) / 1024, 4, 4);
                            in_memory(&mut s, &u);
                            let locked = sp.locked_bytes(v.start, v.end);
                            let _ = writeln!(s, "Locked: {:>16} kB\nTHPeligible: {:>11}\nVmFlags:{}{}{}{}{}", if locked == 0 { 0 } else { u.parts / 1024 }, 0, if v.prot & 1 != 0 { " rd" } else { "" }, if v.prot & 2 != 0 { " wr" } else { "" }, if v.prot & 4 != 0 { " ex" } else { "" }, " mr mw me", if locked != 0 { " lo" } else { "" });
                        }
                        if all {
                            let _ = writeln!(s, "{:012x}-{:012x} ---p 00000000 00:00 0          [rollup]", from, to);
                            in_memory(&mut s, &sum);
                        }
                    },
                    _ => {}
                }
            }
        }
        ProcFile::WlanDevs => { s.push_str(&crate::drivers::wlan::proc_text()); }
        ProcFile::BootImage => s.push_str(&super::image::status()),
        ProcFile::LockStat => s.push_str(&crate::arch::smp::lock_stat()),
        ProcFile::SchedDebug => s.push_str(&crate::proc::sched_debug()),
        ProcFile::FreeDebug => s.push_str(&crate::mm::pmm::check_free()),
        ProcFile::Loadavg => {{
            use core::sync::atomic::Ordering::Relaxed;
            for l in &crate::proc::LOAD { let v = l.load(Relaxed) + 10; let _ = write!(s, "{}.{:02} ", v >> 11, (v & 2047) * 100 >> 11); }
            let g = crate::proc::PROCS.lock();
            let run = g.values().filter(|p| p.pid != 0 && state_of(p) == 'R').count();
            let _ = writeln!(s, "{}/{} {}", run, g.len(), g.keys().last().copied().unwrap_or(0));
        } }
        ProcFile::Gpu => s.push_str(&crate::drivers::gpu::report()),
        ProcFile::Modules => s.push_str(&crate::kmod::report()),
        ProcFile::AcpiDevices => s.push_str(&crate::drivers::aml::report()),
        ProcFile::SysvShm => s.push_str(&crate::syscall::ipc::proc_shm()),
        ProcFile::SysvMsg => s.push_str(&crate::syscall::ipc::proc_msg()),
        ProcFile::Locks => s.push_str(&super::locks::report(|p| p as u64)),
        ProcFile::SysvSem => s.push_str(&crate::syscall::ipc::proc_sem()),
        ProcFile::Pci => {
            for d in crate::drivers::pci::DEVICES.lock().iter() {
                let _ = writeln!(s, "{:02x}:{:02x}.{} {:04x}:{:04x} {:02x}{:02x}{:02x} {}", d.bus, d.dev, d.func, d.vendor, d.device,
                    d.class, d.subclass, d.prog_if, crate::drivers::pci::class_name(d.class, d.subclass, d.prog_if));
            }
        }
    }
    s.into_bytes()
}

/// The task a directory /proc/PID is about.
/// The process whose directory this is, and since when it runs.
pub fn pid_of(n: &alloc::sync::Arc<vfs::Node>) -> Option<(u32, u64)> {
    let g = n.inner.lock();
    let began = g.disk_size;
    let Kind::Dir(m) = &g.kind else { return None };
    let stat = m.get("stat")?.clone();
    drop(g);
    let g = stat.inner.lock();
    if let Kind::Proc(ProcFile::PidStat(p)) = &g.kind { Some((*p, began)) } else { None }
}

/// The view of a task that still has one: a dead task has left its mount
/// namespace, and what it shows then is nothing, not the initial one.
fn view_of(pid: u32) -> Option<Option<alloc::sync::Arc<super::mount::View>>> {
    crate::proc::PROCS.lock().get(&pid).filter(|p| !matches!(p.state, crate::proc::State::Zombie(_))).map(|p| p.view.clone())
}

/// The lines about memory in /proc/PID/status.
fn memory(s: &mut String, sp: &crate::mm::paging::AddressSpace, exe: &str) {
    let (mut size, mut data, mut stack, mut code, mut libs) = (0, 0, 0, 0, 0);
    for m in sp.vmas.lock().iter() {
        let n = (m.end - m.start) / 1024;
        size += n;
        let own = crate::mm::paging::map_name(&m.backing).is_none_or(|f| f == exe);
        if m.name == "stack" { stack += n; } else if m.prot & 4 != 0 { if own { code += n; } else { libs += n; } } else if m.prot & 2 != 0 && !matches!(m.backing, crate::mm::paging::Backing::Shm { shared: true, .. }) { data += n; }
    }
    let peak = sp.size_peak.fetch_max(size, core::sync::atomic::Ordering::Relaxed).max(size);
    let (rss, swapped) = sp.pages();
    for (name, kb) in [("VmPeak", peak), ("VmSize", size), ("VmLck", sp.locked_bytes(0, u64::MAX) / 1024), ("VmPin", 0), ("VmHWM", sp.rss_peak() * 4), ("VmRSS", rss * 4), ("VmData", data), ("VmStk", stack), ("VmExe", code), ("VmLib", libs), ("VmPTE", rss * 8 / 1024 + 12), ("VmSwap", swapped * 4)] {
        let _ = writeln!(s, "{}:\t{:>8} kB", name, kb);
    }
}

fn pid_status(pid: u32, me: &crate::proc::ns::PidNsRef, s: &mut String) {
    let procs = crate::proc::PROCS.lock();
    let Some(p) = procs.get(&pid) else { return };
    let reader = procs.get(&crate::proc::current_pid()).and_then(|c| c.userns.clone());
    let id = |v: u32, gid: bool| crate::proc::cred::show_id(&reader, v, gid);
    let state = match state_of(p) { 'R' => "R (running)", 'S' => "S (sleeping)", 'T' => "T (stopped)", 't' => "t (tracing stop)", _ => "Z (zombie)" };
    let threads = procs.values().filter(|t| t.tgid == p.tgid).count();
    let num = |v: u32| crate::proc::ns::inner(me, v);
    let _ = write!(s, "Name:\t{}\nState:\t{}\nTgid:\t{}\nPid:\t{}\nPPid:\t{}\nTracerPid:\t{}\n", comm(&p.name), state, num(p.tgid), num(p.pid), num(p.ppid), num(crate::ptrace::tracer(p)));
    for (name, v, gid) in [("Uid", [p.ruid, p.uid, p.suid, p.uid], false), ("Gid", [p.rgid, p.gid, p.cred.sgid, p.gid], true)] {
        let _ = writeln!(s, "{}:\t{}\t{}\t{}\t{}", name, id(v[0], gid), id(v[1], gid), id(v[2], gid), id(v[3], gid));
    }
    // its number in each namespace, from the reader's inwards
    s.push_str("NStgid:");
    for k in crate::proc::ns::numbers(p, me, p.tgid) { let _ = write!(s, "\t{}", k); }
    s.push_str("\nNSpid:");
    for k in crate::proc::ns::numbers(p, me, p.pid) { let _ = write!(s, "\t{}", k); }
    s.push_str("\nGroups:\t");
    for g in &p.groups { let _ = write!(s, "{} ", id(*g, true)); }
    let set = |handler: fn(u64) -> bool| (1..65).filter(|&i| handler(p.sig.actions[i].handler)).fold(0u64, |m, i| m | 1 << (i - 1));
    s.push('\n');
    if let Some(sp) = &p.space { memory(s, sp, &p.exe); }
    let _ = write!(s, "Threads:\t{}\nSigPnd:\t{:016x}\nSigBlk:\t{:016x}\nSigIgn:\t{:016x}\nSigCgt:\t{:016x}\n",
        threads, p.sig.pending, p.sig.mask, set(|h| h == 1), set(|h| h > 1));
    let c = &p.cred;
    for (name, v) in [("CapInh", c.inh), ("CapPrm", c.perm), ("CapEff", c.eff), ("CapBnd", c.bset), ("CapAmb", c.amb)] { let _ = writeln!(s, "{}:\t{:016x}", name, v); }
    let cpus = crate::cgroup::cpus(p) & if crate::arch::smp::count() >= 64 { !0 } else { (1u64 << crate::arch::smp::count()) - 1 };
    let _ = writeln!(s, "NoNewPrivs:\t{}\nSeccomp:\t{}\nCpus_allowed:\t{:x}", c.no_new_privs as u32, if p.seccomp.is_some() { 2 } else { 0 }, cpus);
}

/// /proc/filesystems
pub fn filesystems() -> &'static str { "nodev\ttnuramfs\nnodev\tproc\nnodev\tdevtmpfs\nnodev\tsysfs\nnodev\tcgroup2\nnodev\ttmpfs\nnodev\tdevpts\nnodev\tmqueue\nnodev\toverlay\nnodev\tfuse\nnodev\tefivarfs\n\text3\n\text2\n\text4\n\tvfat\n\tmsdos\n\texfat\n\tntfs3\n\txfs\n\tbtrfs\n\tiso9660\n\tsquashfs\n\tudf\n\ttnufs\n" }
