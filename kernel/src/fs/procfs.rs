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
        ("pci", ProcFile::Pci), ("wlandevs", ProcFile::WlanDevs), ("loadavg", ProcFile::Loadavg), ("stat", ProcFile::Stat),
        ("filesystems", ProcFile::Filesystems), ("interrupts", ProcFile::Interrupts), ("swaps", ProcFile::Swaps), ("partitions", ProcFile::Partitions), ("rootimage", ProcFile::RootImage),
    ] {
        let _ = vfs::create(&format!("/proc/{}", name), Kind::Proc(p), 0o444, 0, 0);
    }
    let _ = vfs::mkdir_p("/proc/net", 0o555, 0, 0);
    for (name, p) in [
        ("dev", ProcFile::NetDev), ("route", ProcFile::NetRoute), ("arp", ProcFile::NetArp), ("tcp", ProcFile::NetTcp),
        ("udp", ProcFile::NetUdp), ("tcp6", ProcFile::NetTcp6), ("udp6", ProcFile::NetUdp6), ("if_inet6", ProcFile::NetIfInet6),
        ("ipv6_route", ProcFile::NetIpv6Route), ("unix", ProcFile::NetUnix), ("wireless", ProcFile::NetWireless), ("wlan", ProcFile::NetWlan),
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
    let _ = vfs::mkdir_p("/proc/sys/kernel", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/sys/kernel/ostype", b"FreeTNU\n", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/osrelease", alloc::format!("6.6.0-freetnu-{}\n", crate::RELEASE).as_bytes(), 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/pid_max", b"4194304\n", 0o444);
    // bubblewrap and the Steam Runtime read these
    let _ = vfs::write_file("/proc/sys/kernel/overflowuid", b"65534\n", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/overflowgid", b"65534\n", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/cap_last_cap", b"40\n", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/unprivileged_userns_clone", b"1\n", 0o444);
    let _ = vfs::mkdir_p("/proc/sys/user", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/sys/user/max_user_namespaces", b"15000\n", 0o444);
    let _ = vfs::write_file("/proc/sys/user/max_mnt_namespaces", b"15000\n", 0o444);
    let _ = vfs::mkdir_p("/proc/sys/vm", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/sys/vm/overcommit_memory", b"0\n", 0o444);
    let _ = vfs::mkdir_p("/proc/sys/net/ipv4", 0o555, 0, 0);
    let _ = vfs::write_file("/proc/sys/net/ipv4/ip_forward", b"0\n", 0o444);
    if let Ok(n) = vfs::lookup("/proc", true) { vfs::PROC_ROOT_INO.store(n.ino, core::sync::atomic::Ordering::Relaxed); }
}

/// /proc/self and /proc/<pid>: generated on lookup.
pub fn dynamic(name: &str) -> Option<alloc::sync::Arc<Node>> {
    use crate::proc::{PROCS, current_pid};
    let procs = PROCS.lock();
    let pid = match name {
        "self" | "thread-self" => procs.get(&current_pid()).map(|p| p.tgid)?,
        n => { let pid: u32 = n.parse().ok()?; procs.get(&pid)?; pid }
    };
    let p = procs.get(&pid)?;
    let root = procs.get(&current_pid()).map(|c| c.root.clone()).unwrap_or_default();
    let (uid, gid) = (p.uid, p.gid);
    let exe = vfs::unchroot_path(&p.exe, &root);
    let cwd = vfs::unchroot_path(&vfs::chroot_join(&p.root, &p.cwd), &root);
    let proot = vfs::unchroot_path(&p.root, &root);
    let fds: alloc::vec::Vec<(usize, (String, bool))> = p.files.lock().fds.iter().enumerate()
        .filter_map(|(i, f)| f.as_ref().map(|f| (i, crate::fs::file::ns_path(f).map(|v| (v, true)).unwrap_or_else(|| (crate::fs::file::describe(f), false))))).collect();
    // file paths as the reader sees them (chroot, mount namespace)
    let fds: alloc::vec::Vec<(usize, String)> = fds.into_iter().map(|(i, (d, ns))| (i, if !ns && d.starts_with('/') { vfs::unchroot_path(&d, &root) } else { d })).collect();
    let nsid = p.mnt_ns.as_ref().map(|n| n.id).unwrap_or(0);
    let userns = p.userns.as_ref().map(|u| alloc::sync::Arc::as_ptr(u) as usize as u64 & 0xffff_ffff).unwrap_or(0);
    drop(procs);
    let dir = Node::new_dir(0o555, uid, gid);
    {
        let mut g = dir.inner.lock();
        let Kind::Dir(m) = &mut g.kind else { return None };
        let mut add = |n: &str, k: Kind, mode: u32| { m.insert(String::from(n), Node::new(k, mode, uid, gid)); };
        add("exe", Kind::Symlink(exe), 0o777);
        add("cwd", Kind::Symlink(cwd), 0o777);
        add("root", Kind::Symlink(proot), 0o777);
        add("stat", Kind::Proc(ProcFile::PidStat(pid)), 0o444);
        add("status", Kind::Proc(ProcFile::PidStatus(pid)), 0o444);
        add("cmdline", Kind::Proc(ProcFile::PidCmdline(pid)), 0o444);
        add("comm", Kind::Proc(ProcFile::PidComm(pid)), 0o444);
        add("maps", Kind::Proc(ProcFile::PidMaps(pid)), 0o444);
        add("environ", Kind::Proc(ProcFile::PidEnviron(pid)), 0o400);
        add("mounts", Kind::Proc(ProcFile::PidMounts(pid)), 0o444);
        add("mountinfo", Kind::Proc(ProcFile::PidMountinfo(pid)), 0o444);
        add("uid_map", Kind::Proc(ProcFile::PidUidMap(pid)), 0o644);
        add("gid_map", Kind::Proc(ProcFile::PidGidMap(pid)), 0o644);
        add("setgroups", Kind::Proc(ProcFile::PidSetgroups(pid)), 0o644);
        let ns = Node::new_dir(0o511, uid, gid);
        if let Kind::Dir(nm) = &mut ns.inner.lock().kind {
            for (n, id) in [("mnt", 4026531840u64 + nsid), ("user", 4026531837 + userns), ("pid", 4026531836), ("net", 4026531992), ("uts", 4026531838), ("ipc", 4026531839), ("cgroup", 4026531835)] {
                nm.insert(String::from(n), Node::new(Kind::Symlink(format!("{}:[{}]", n, id)), 0o777, uid, gid));
            }
        }
        m.insert(String::from("ns"), ns);
        let fd = Node::new_dir(0o500, uid, gid);
        if let Kind::Dir(fm) = &mut fd.inner.lock().kind {
            for (i, d) in fds { fm.insert(format!("{}", i), Node::new(Kind::Symlink(d), 0o700, uid, gid)); }
        }
        m.insert(String::from("fd"), fd);
    }
    Some(dir)
}

pub fn generate(p: ProcFile) -> Vec<u8> {
    let mut s = String::new();
    match p {
        ProcFile::Meminfo => {
            let (total, free) = crate::mm::pmm::stats();
            let (hs, hu) = crate::mm::heap::stats();
            let _ = writeln!(s, "MemTotal:     {:>10} kB", total * 4 + hs as u64 / 1024);
            let _ = writeln!(s, "MemFree:      {:>10} kB", free * 4 + (hs - hu) as u64 / 1024);
            let (cached, dirty) = crate::fs::diskroot::page_cache();
            let _ = writeln!(s, "MemAvailable: {:>10} kB", free * 4 + (hs - hu) as u64 / 1024 + cached / 1024);
            let _ = writeln!(s, "Buffers:      {:>10} kB", 0);
            let _ = writeln!(s, "Cached:       {:>10} kB", cached / 1024);
            let _ = writeln!(s, "Dirty:        {:>10} kB", dirty / 1024);
            let _ = writeln!(s, "KernelHeap:   {:>10} kB", hs / 1024);
            let _ = writeln!(s, "KernelHeapUsed:{:>9} kB", hu / 1024);
        }
        ProcFile::Uptime => {
            let us = crate::arch::pit::uptime_us();
            let _ = writeln!(s, "{}.{:02} 0.00", us / 1_000_000, (us / 10_000) % 100);
        }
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
                let _ = writeln!(s, "processor\t: {}\nvendor_id\t: {}\ncpu family\t: {}\nmodel\t\t: {}\nmodel name\t: {}\nstepping\t: {}", i, vendor, (c1.eax >> 8) & 0xF, ((c1.eax >> 4) & 0xF) | ((c1.eax >> 12) & 0xF0), model, c1.eax & 0xF);
                let _ = writeln!(s, "cpu MHz\t\t: {}.000\nphysical id\t: 0\nsiblings\t: {}\ncore id\t\t: {}\ncpu cores\t: {}\napicid\t\t: {}\nfpu\t\t: yes\nflags\t\t: {}\n", crate::arch::pit::tsc_mhz(), n, i, n, apic, f);
            }
        }
        ProcFile::Version => { let _ = writeln!(s, "{}", crate::VERSION_STRING); }
        ProcFile::Cmdline => { let _ = writeln!(s, "{}", crate::cmdline()); }
        ProcFile::PidMountinfo(_) => mountinfo(&mut s),
        ProcFile::PidUidMap(pid) | ProcFile::PidGidMap(pid) => {
            let gid = matches!(p, ProcFile::PidGidMap(_));
            let procs = crate::proc::PROCS.lock();
            match procs.get(&pid).and_then(|t| t.userns.clone()) {
                Some(u) => { if let Some((i, o, n)) = *if gid { u.gid_map.lock() } else { u.uid_map.lock() } { let _ = writeln!(s, "{:>10} {:>10} {:>10}", i, o, n); } }
                None => { let _ = writeln!(s, "{:>10} {:>10} {:>10}", 0, 0, 4294967295u32); }
            }
        }
        ProcFile::PidSetgroups(pid) => {
            let deny = crate::proc::PROCS.lock().get(&pid).and_then(|t| t.userns.clone()).map(|u| u.setgroups_deny.load(core::sync::atomic::Ordering::Relaxed)).unwrap_or(false);
            s.push_str(if deny { "deny\n" } else { "allow\n" });
        }
        ProcFile::Mounts | ProcFile::PidMounts(_) if crate::fs::vfs::cur_ns().is_some() => {
            let ns = crate::fs::vfs::cur_ns().unwrap();
            if !ns.mounts.lock().iter().any(|m| m.target == "/") { let _ = writeln!(s, "rootfs / rootfs rw 0 0"); }
            for m in ns.mounts.lock().iter() { let _ = writeln!(s, "{} {} {} {} 0 0", m.source, m.target, m.fstype, if m.ro { "ro" } else { "rw" }); }
        }
        ProcFile::Mounts | ProcFile::PidMounts(_) => {
            let root = crate::fs::diskroot::status();
            match root.lines().find_map(|l| l.strip_prefix("device=")).filter(|_| crate::fs::diskroot::mounted()) {
                Some(dev) => { let _ = writeln!(s, "{} / ext3 rw,relatime 0 0", dev); }
                None => { let _ = writeln!(s, "rootfs / tnuramfs rw 0 0"); }
            }
            if crate::fs::diskroot::mounted() { let _ = writeln!(s, "tmpfs /tmp tmpfs rw,nosuid,nodev 0 0\ntmpfs /run tmpfs rw,nosuid,nodev 0 0"); }
            let _ = writeln!(s, "proc /proc proc rw,nosuid,nodev,noexec 0 0\ndevfs /dev devtmpfs rw,nosuid 0 0\nsysfs /sys sysfs ro 0 0");
            for m in vfs::MOUNTS.lock().iter() { let _ = writeln!(s, "{} {} {} {} 0 0", m.source, m.target, m.fstype, crate::fs::volume::mount_opts(&m.target)); }
        }
        ProcFile::Stat => {
            // USER_HZ = 100: timer ticks are 1 ms
            use core::sync::atomic::Ordering::Relaxed;
            let n = crate::arch::smp::count();
            let per: alloc::vec::Vec<(u64, u64)> = (0..n).map(|i| { let c = crate::arch::smp::cpu(i); (c.busy_ticks.load(Relaxed) / 10, crate::arch::smp::idle_ticks(i) / 10) }).collect();
            let (tb, ti) = per.iter().fold((0, 0), |a, x| (a.0 + x.0, a.1 + x.1));
            let _ = writeln!(s, "cpu  {} 0 0 {} 0 0 0 0 0 0", tb, ti);
            for (i, (b, id)) in per.iter().enumerate() { let _ = writeln!(s, "cpu{} {} 0 0 {} 0 0 0 0 0 0", i, b, id); }
            let running = (0..n).filter(|&i| crate::arch::smp::cpu(i).current.load(Relaxed) != 0).count().max(1);
            let _ = writeln!(s, "btime {}\nprocesses {}\nprocs_running {}\nprocs_blocked 0", crate::time::boot_time(), crate::proc::count(), running);
        }
        ProcFile::Filesystems => { let _ = write!(s, "nodev\ttnuramfs\nnodev\tproc\nnodev\tdevtmpfs\nnodev\tsysfs\nnodev\ttmpfs\n\ttnufs\n"); }
        ProcFile::Interrupts => {
            let n = crate::arch::smp::count();
            s.push_str("     ");
            for i in 0..n { let _ = write!(s, "      CPU{}", i); }
            s.push('\n');
            let _ = write!(s, "  0:");
            for i in 0..n { let c = crate::arch::smp::cpu(i); let _ = write!(s, " {:>9}", c.busy_ticks.load(core::sync::atomic::Ordering::Relaxed) + crate::arch::smp::idle_ticks(i)); }
            let _ = writeln!(s, "  LAPIC     timer");
            crate::drivers::irq::report(&mut s);
        }
        ProcFile::Partitions => { s.push_str(&crate::drivers::block::proc_partitions()); }
        ProcFile::RootImage => { s.push_str(&crate::fs::persist::status()); }
        ProcFile::Swaps => { let _ = writeln!(s, "Filename\t\t\t\tType\t\tSize\t\tUsed\t\tPriority"); }
        ProcFile::NetDev | ProcFile::NetRoute | ProcFile::NetArp | ProcFile::NetTcp | ProcFile::NetUdp | ProcFile::NetTcp6
        | ProcFile::NetUdp6 | ProcFile::NetIfInet6 | ProcFile::NetIpv6Route | ProcFile::NetUnix | ProcFile::NetWireless | ProcFile::NetWlan => {
            crate::net::procfs(p, &mut s);
        }
        ProcFile::PidStat(pid) | ProcFile::PidStatus(pid) | ProcFile::PidCmdline(pid) | ProcFile::PidComm(pid)
        | ProcFile::PidMaps(pid) | ProcFile::PidEnviron(pid) => {
            let procs = crate::proc::PROCS.lock();
            if let Some(pr) = procs.get(&pid) {
                let st = match pr.state { crate::proc::State::Zombie(_) => 'Z', crate::proc::State::Blocked(_) => 'S', _ => 'R' };
                match p {
                    ProcFile::PidStat(_) => {
                        let _ = writeln!(s, "{} ({}) {} {} {} {} 0 {} 0 0 0 0 0 {} 0 0 0 20 0 1 0 {} {} {} 0 0 0 0 0 0 0 0 0 0 0 0 17 0 0 0 0 0 0",
                            pid, pr.name, st, pr.ppid, pr.pgid, pr.sid, pr.pgid, pr.cpu_ms / 10, pr.start_ms / 10,
                            pr.mem_kb() * 1024, pr.mem_kb() / 4);
                    }
                    ProcFile::PidStatus(_) => {
                        let threads = procs.values().filter(|t| t.tgid == pr.tgid).count();
                        let _ = write!(s, "Name:\t{}\nState:\t{}\nTgid:\t{}\nPid:\t{}\nPPid:\t{}\nUid:\t{}\t{}\t{}\t{}\nGid:\t{}\t{}\t{}\t{}\nVmRSS:\t{} kB\nThreads:\t{}\nSigPnd:\t{:016x}\nSigBlk:\t{:016x}\nSigIgn:\t{:016x}\n",
                            pr.name, st, pr.tgid, pr.pid, pr.ppid, pr.ruid, pr.uid, pr.suid, pr.uid, pr.rgid, pr.gid, pr.gid, pr.gid,
                            pr.mem_kb(), threads, pr.sig.pending, pr.sig.mask,
                            (1..65).filter(|&i| pr.sig.actions[i].handler == 1).fold(0u64, |m, i| m | 1 << (i - 1)));
                    }
                    ProcFile::PidCmdline(_) => { for a in &pr.cmdline { s.push_str(a); s.push('\0'); } }
                    ProcFile::PidComm(_) => { let _ = writeln!(s, "{}", pr.name); }
                    ProcFile::PidMaps(_) => {
                        if let Some(sp) = &pr.space {
                            for v in sp.vmas.lock().iter() {
                                let r = if v.prot & 1 != 0 { 'r' } else { '-' };
                                let w = if v.prot & 2 != 0 { 'w' } else { '-' };
                                let x = if v.prot & 4 != 0 { 'x' } else { '-' };
                                let file = crate::mm::paging::map_name(&v.backing);
                                let off = match &v.backing { crate::mm::paging::Backing::File { offset, .. } => *offset, _ => 0 };
                                let name = match (v.name, &file) { (_, Some(f)) => f.as_str(), ("stack", _) => "[stack]", ("heap", _) => "[heap]", ("elf", _) => pr.exe.as_str(), _ => "" };
                                let _ = writeln!(s, "{:012x}-{:012x} {}{}{}p {:08x} 00:00 0          {}", v.start, v.end, r, w, x, off, name);
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        ProcFile::WlanDevs => { s.push_str(&crate::drivers::wlan::proc_text()); }
        ProcFile::Loadavg => { let _ = writeln!(s, "0.00 0.00 0.00 1/{} 0", crate::proc::count()); }
        ProcFile::Gpu => s.push_str(&crate::drivers::gpu::report()),
        ProcFile::AcpiDevices => s.push_str(&crate::drivers::aml::report()),
        ProcFile::SysvShm => s.push_str(&crate::syscall::ipc::proc_shm()),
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

/// /proc/self/mountinfo: the namespace's mounts (or the global ones).
fn mountinfo(s: &mut String) {
    let mut rows: Vec<(u32, String, String, String, bool)> = Vec::new(); // id, target, fstype, source, ro
    match crate::fs::vfs::cur_ns() {
        Some(ns) => {
            let m = ns.mounts.lock();
            if !m.iter().any(|x| x.target == "/") { rows.push((1, String::from("/"), String::from("ext4"), String::from("rootfs"), false)); }
            for x in m.iter() { rows.push((x.id + 1, x.target.clone(), x.fstype.clone(), x.source.clone(), x.ro)); }
        }
        None => {
            rows.push((1, String::from("/"), String::from(if crate::fs::diskroot::mounted() { "ext4" } else { "tmpfs" }), String::from("rootfs"), false));
            for (t, f) in [("/proc", "proc"), ("/dev", "devtmpfs"), ("/sys", "sysfs")] { rows.push((rows.len() as u32 + 1, String::from(t), String::from(f), String::from(f), false)); }
            for m in vfs::MOUNTS.lock().iter() { rows.push((rows.len() as u32 + 1, m.target.clone(), m.fstype.clone(), m.source.clone(), false)); }
        }
    }
    let base = 20u32;
    for (i, (id, t, f, src, ro)) in rows.iter().enumerate() {
        // parent: the latest earlier mount containing this one
        let parent = rows[..i].iter().rev().find(|(_, pt, ..)| pt != t && (pt == "/" || t.starts_with(&format!("{}/", pt)))).map(|r| r.0).unwrap_or(*id);
        let esc: String = t.chars().flat_map(|c| match c { ' ' => "\\040".chars().collect::<Vec<_>>(), '\t' => "\\011".chars().collect(), '\n' => "\\012".chars().collect(), '\\' => "\\134".chars().collect(), c => alloc::vec![c] }).collect();
        let opt = if *ro { "ro" } else { "rw" };
        let _ = writeln!(s, "{} {} 0:{} / {} {},relatime - {} {} {}", base + id, base + parent, id, esc, opt, f, if src.is_empty() { "none" } else { src.as_str() }, opt);
    }
}

/// Writes to /proc/<pid>/uid_map, gid_map and setgroups (user namespaces).
/// `path` is the real path the file was opened with. None: not such a file.
pub fn write_ctl(path: &str, data: &[u8]) -> Option<i64> {
    let mut it = path.rsplit('/');
    let file = it.next()?;
    if !matches!(file, "uid_map" | "gid_map" | "setgroups") { return None; }
    let who = it.next()?;
    let pid = match who { "self" | "thread-self" => crate::proc::with_current(|p| p.tgid), n => n.parse().ok()? };
    let u = crate::proc::PROCS.lock().get(&pid).and_then(|p| p.userns.clone());
    let Some(u) = u else { return Some(-1) }; // EPERM: the initial namespace
    let text = core::str::from_utf8(data).ok()?.trim();
    if file == "setgroups" {
        match text {
            "deny" => u.setgroups_deny.store(true, core::sync::atomic::Ordering::Relaxed),
            "allow" => {}
            _ => return Some(-22),
        }
        return Some(data.len() as i64);
    }
    let gid = file == "gid_map";
    let mut slot = if gid { u.gid_map.lock() } else { u.uid_map.lock() };
    if slot.is_some() { return Some(-1); } // written once
    let v: Vec<u32> = text.lines().next()?.split_whitespace().filter_map(|x| x.parse().ok()).collect();
    if v.len() != 3 || v[2] == 0 { return Some(-22); }
    // an unprivileged writer may map only its own id (in the parent namespace)
    let (ruid, rgid, root) = crate::proc::with_current(|p| (p.ruid, p.rgid, p.uid == 0));
    let own = |outer: u32| -> bool {
        let real = match &u.parent { Some(pp) => pp.id_out(outer, gid), None => Some(outer) };
        real == Some(if gid { rgid } else { ruid })
    };
    if !root && (v[2] != 1 || !own(v[1])) { return Some(-1); }
    *slot = Some((v[0], v[1], v[2]));
    Some(data.len() as i64)
}
