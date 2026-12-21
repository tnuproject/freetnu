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
    let _ = vfs::write_file("/proc/sys/kernel/osrelease", alloc::format!("{}\n", crate::RELEASE).as_bytes(), 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/pid_max", b"4194304\n", 0o444);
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
    let fds: alloc::vec::Vec<(usize, String)> = p.files.lock().fds.iter().enumerate()
        .filter_map(|(i, f)| f.as_ref().map(|f| (i, crate::fs::file::describe(f)))).collect();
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
            let per: alloc::vec::Vec<(u64, u64)> = (0..n).map(|i| { let c = crate::arch::smp::cpu(i); (c.busy_ticks.load(Relaxed) / 10, c.idle_ticks.load(Relaxed) / 10) }).collect();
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
            for i in 0..n { let c = crate::arch::smp::cpu(i); let _ = write!(s, " {:>9}", c.busy_ticks.load(core::sync::atomic::Ordering::Relaxed) + c.idle_ticks.load(core::sync::atomic::Ordering::Relaxed)); }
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
