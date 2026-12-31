//! Tunables under /proc/sys and the kernel profile that sets several of them
//! at once. What can be written changes what the kernel does, but for the advice
//! at the end of sysctl/knobs.rs; the others (fs/procfs.rs creates them) refuse
//! writes, also from root.
//!
//! The files are `Device::Attr` nodes 2000-2099 (drivers/mod.rs hands reads
//! and writes over), and so is /proc/net/filter (net/filter.rs).
pub mod knobs;
use crate::fs::vfs::{self, Device, Kind};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, AtomicUsize, Ordering};

const EPERM: i64 = -1;
const EINVAL: i64 = -22;

/// One number that can be read without a lock.
pub struct Var(AtomicU64);
impl Var {
    const fn new(v: u64) -> Var { Var(AtomicU64::new(v)) }
    pub fn get(&self) -> u64 { self.0.load(Ordering::Relaxed) }
    fn set(&self, v: u64) { self.0.store(v, Ordering::Relaxed) }
}

/// How long a task may run while others wait (ms); see proc/fair.rs.
pub static TIMESLICE: Var = Var::new(10);
/// A task that wakes up may take the CPU from one that had this much more of
/// it (ms); 0: it waits for the end of the time slice.
pub static WAKEUP: Var = Var::new(4);
/// Changed file data in memory that makes the kernel write it to disk.
pub static DIRTY_BYTES: Var = Var::new(64 << 20);
/// Upper limit for the backlog of listen(2).
pub static SOMAXCONN: Var = Var::new(4096);
/// Keepalive defaults for sockets that do not set their own (s, s, count).
pub static KEEPALIVE_TIME: Var = Var::new(7200);
pub static KEEPALIVE_INTVL: Var = Var::new(75);
pub static KEEPALIVE_PROBES: Var = Var::new(9);
/// Seconds a closed connection waits for the peer's FIN.
pub static FIN_TIMEOUT: Var = Var::new(60);
/// Are programs, libraries, stacks and heaps put at random places? (0: no)
pub static RANDOMIZE: Var = Var::new(2);
/// io_uring: 0 for everybody, 1 for the superuser, 2 for nobody.
pub static IO_URING_DISABLED: Var = Var::new(0);
/// Ephemeral ports, low << 16 | high (one value: both change at once).
static PORT_RANGE: Var = Var::new(32768 << 16 | 60999);
pub fn port_range() -> (u16, u16) { let v = PORT_RANGE.get(); ((v >> 16) as u16, v as u16) }

/// path below /proc/sys, value, least, most (0: half of the memory). The
/// index is the attribute id - 2000.
static VARS: [(&str, &Var, u64, u64); 10] = [
    ("kernel/sched_timeslice_ms", &TIMESLICE, 1, 1000),
    ("kernel/sched_wakeup_granularity_ms", &WAKEUP, 0, 1000),
    ("vm/dirty_background_bytes", &DIRTY_BYTES, 1 << 20, 0),
    ("net/core/somaxconn", &SOMAXCONN, 1, 65535),
    ("net/ipv4/tcp_keepalive_time", &KEEPALIVE_TIME, 1, 32767),
    ("net/ipv4/tcp_keepalive_intvl", &KEEPALIVE_INTVL, 1, 32767),
    ("net/ipv4/tcp_keepalive_probes", &KEEPALIVE_PROBES, 1, 127),
    ("net/ipv4/tcp_fin_timeout", &FIN_TIMEOUT, 1, 3600),
    ("kernel/randomize_va_space", &RANDOMIZE, 0, 2),
    ("kernel/io_uring_disabled", &IO_URING_DISABLED, 0, 2),
];
/// Values that never change: 2400.. to 2499.
const FIXED_ID: u16 = 2400;
const FIXED_END: u16 = 2500;
/// The numbers of knobs.rs, its texts, and names of the caller's namespace.
const KNOB_ID: u16 = 2200;
const TEXT_ID: u16 = 2500;
const HOST_ID: u16 = 2600;
const DOMAIN_ID: u16 = 2601;
const PRINTK_ID: u16 = 2602;
const FILE_NR_ID: u16 = 2603;
static TEXTS: spin::Mutex<Vec<String>> = spin::Mutex::new(Vec::new());
/// Where a core goes (nowhere yet), as it was written.
pub fn text(path: &str) -> String { knobs::TEXTS.iter().position(|t| t.0 == path).and_then(|i| TEXTS.lock().get(i).cloned()).unwrap_or_default() }
static FIXED: spin::Mutex<Vec<String>> = spin::Mutex::new(Vec::new());
const PROFILE_ID: u16 = 2090;
const PORTS_ID: u16 = 2091;
const FILTER_ID: u16 = 2092;
const FORWARD_ID: u16 = 2094;
const NAT_ID: u16 = 2095;
const PING_ID: u16 = 2096;
/// connections (net/ct.rs): all of them, how many, how many at most
const CONNS_ID: u16 = 2097;
const CONN_COUNT_ID: u16 = 2098;
const CONN_MAX_ID: u16 = 2099;
/// proc/cred.rs: user namespaces there may be below the caller's
pub const MAX_USERNS_ID: u16 = 2106;
/// kthread_test.rs: the self-test of kernel threads and sleeps
const KTEST_ID: u16 = 2093;

/// Time slice, wake-up granularity (ms), share of the memory that may hold
/// unwritten file data, and its limits in MiB.
struct Profile { name: &'static str, slice: u64, wakeup: u64, dirty_div: u64, dirty_mib: (u64, u64) }
/// docs/kernel-profiles.md explains the numbers.
static PROFILES: [Profile; 3] = [
    Profile { name: "balanced", slice: 10, wakeup: 4, dirty_div: 16, dirty_mib: (16, 256) },
    Profile { name: "desktop", slice: 5, wakeup: 1, dirty_div: 32, dirty_mib: (8, 64) },
    Profile { name: "server", slice: 20, wakeup: 10, dirty_div: 8, dirty_mib: (32, 1024) },
];
static PROFILE: AtomicUsize = AtomicUsize::new(0);

fn ram() -> u64 { crate::mm::pmm::stats().0 * 4096 }

fn set_profile(name: &str) -> bool {
    let Some(i) = PROFILES.iter().position(|p| p.name == name) else { return false };
    let p = &PROFILES[i];
    TIMESLICE.set(p.slice);
    WAKEUP.set(p.wakeup);
    DIRTY_BYTES.set((ram() / p.dirty_div).clamp(p.dirty_mib.0 << 20, p.dirty_mib.1 << 20) & !4095);
    PROFILE.store(i, Ordering::Relaxed);
    true
}

/// Root may write to any plain file, and a changed text would only pretend
/// that the setting changed: turn those files into ones that refuse.
fn fix(dir: &Arc<vfs::Node>, fixed: &mut Vec<String>) {
    let g = dir.inner.lock();
    let Kind::Dir(m) = &g.kind else { return };
    for n in m.values() {
        if n.is_dir() { fix(n, fixed); continue; }
        let mut f = n.inner.lock();
        let text = match &f.kind { Kind::File(d) => String::from_utf8_lossy(d).into_owned(), _ => continue };
        if FIXED_ID as usize + fixed.len() >= FIXED_END as usize { crate::klog!("sysctl: too many files that never change"); return; }
        f.kind = Kind::Dev(Device::Attr(FIXED_ID + fixed.len() as u16));
        fixed.push(text);
    }
}

/// Sixteen random bytes in the usual form (version 4), and a new line.
pub fn uuid() -> String {
    let mut b = [0u8; 16];
    crate::rng::random_bytes(&mut b);
    b[6] = b[6] & 15 | 0x40;
    b[8] = b[8] & 63 | 0x80;
    let mut o = String::new();
    for (i, x) in b.iter().enumerate() { if matches!(i, 4 | 6 | 8 | 10) { o.push('-'); } o.push_str(&format!("{:02x}", x)); }
    o.push('\n');
    o
}

pub fn init() {
    // (boot_id: one for as long as the machine runs; uuid: a new one each time)
    let _ = vfs::mkdir_p("/proc/sys/kernel/random", 0o555, 0, 0);
    let _ = vfs::mkdir_p("/sys/kernel/security", 0o755, 0, 0);
    let _ = vfs::write_file("/sys/kernel/security/lsm", b"capability,landlock", 0o444);
    let _ = vfs::write_file("/proc/sys/kernel/random/boot_id", uuid().as_bytes(), 0o444);
    for n in ["entropy_avail", "poolsize"] { let _ = vfs::write_file(&format!("/proc/sys/kernel/random/{}", n), b"256\n", 0o444); }
    if let Ok(d) = vfs::lookup("/proc/sys", true) { fix(&d, &mut FIXED.lock()); }
    for d in ["/proc/sys/net/core", "/proc/net"] { let _ = vfs::mkdir_p(d, 0o555, 0, 0); }
    let file = |path: &str, id: u16, mode: u32| {
        if vfs::create(path, Kind::Dev(Device::Attr(id)), mode, 0, 0).is_err() { crate::klog!("sysctl: cannot create {}", path); }
    };
    for (i, v) in VARS.iter().enumerate() { file(&format!("/proc/sys/{}", v.0), 2000 + i as u16, 0o644); }
    let knob = |path: &str, id: u16| { let path = if path.starts_with('/') { String::from(path) } else { format!("/proc/sys/{}", path) }; if let Some((d, _)) = path.rsplit_once('/') { let _ = vfs::mkdir_p(d, 0o555, 0, 0); } file(&path, id, 0o644); };
    knobs::MIN_FREE.set((ram() >> 20).clamp(16, 1024) as i64 * 64);
    for (i, k) in knobs::ALL.iter().enumerate() { knob(k.path, KNOB_ID + i as u16); }
    for (i, t) in knobs::TEXTS.iter().enumerate() { TEXTS.lock().push(String::from(t.1)); knob(t.0, TEXT_ID + i as u16); }
    knob("kernel/hostname", HOST_ID); knob("kernel/domainname", DOMAIN_ID); knob("kernel/printk", PRINTK_ID);
    file("/proc/sys/fs/file-nr", FILE_NR_ID, 0o444);
    file("/proc/sys/kernel/profile", PROFILE_ID, 0o644);
    file("/proc/sys/kernel/splash", 2101, 0o644);
    file("/proc/sys/kernel/careful", 2105, 0o644);
    file("/proc/sys/kernel/random/uuid", 2102, 0o444);
    file("/proc/sys/user/max_user_namespaces", MAX_USERNS_ID, 0o644);
    file("/proc/sys/net/ipv4/ip_local_port_range", PORTS_ID, 0o644);
    // the rules tell an intruder what is worth trying: root only
    file("/proc/net/filter", FILTER_ID, 0o600);
    file("/proc/net/nat", NAT_ID, 0o600);
    file("/proc/net/nf_conntrack", CONNS_ID, 0o400);
    let _ = vfs::mkdir_p("/proc/sys/net/netfilter", 0o555, 0, 0);
    file("/proc/sys/net/netfilter/nf_conntrack_count", CONN_COUNT_ID, 0o444);
    file("/proc/sys/net/netfilter/nf_conntrack_max", CONN_MAX_ID, 0o644);
    file("/proc/sys/net/ipv4/ip_forward", FORWARD_ID, 0o644);
    file("/proc/sys/net/ipv4/ping_group_range", PING_ID, 0o644);
    file("/proc/sys/kernel/kthread_test", KTEST_ID, 0o600);
    let want = crate::cmdline_arg("profile").unwrap_or("balanced");
    if !set_profile(want) {
        crate::klog!("sysctl: unknown profile '{}' on the command line, using balanced", want);
        set_profile("balanced");
    }
    crate::klog!("sysctl: profile {}: time slice {} ms, wake-up {} ms, write-back at {} MiB", PROFILES[PROFILE.load(Ordering::Relaxed)].name, TIMESLICE.get(), WAKEUP.get(), DIRTY_BYTES.get() >> 20);
}

pub fn attr_read(id: u16) -> String {
    match id {
        PROFILE_ID => format!("{}\n", PROFILES[PROFILE.load(Ordering::Relaxed)].name),
        PORTS_ID => { let (a, b) = port_range(); format!("{}\t{}\n", a, b) }
        PING_ID => { let (a, b) = crate::net::with_mine(|n| n.ping_groups); let v = |g| crate::proc::cred::view_id(g, true); if a > b { String::from("1\t0\n") } else { format!("{}\t{}\n", v(a), v(b)) } }
        FILTER_ID => crate::net::filter::text(),
        NAT_ID => crate::net::nat::text(),
        CONNS_ID => crate::net::with_mine(|n| crate::net::ct::text(n)),
        CONN_COUNT_ID => format!("{}\n", crate::net::with_mine(|n| n.ct.len())),
        CONN_MAX_ID => format!("{}\n", crate::net::ct::MAX.load(Ordering::Relaxed)),
        FORWARD_ID => format!("{}\n", crate::net::conf::read(crate::net::conf::id(false, 0, crate::net::conf::ALL)).unwrap_or(0)),
        KTEST_ID => crate::kthread_test::read(),
        FIXED_ID..FIXED_END => FIXED.lock().get((id - FIXED_ID) as usize).cloned().unwrap_or_default(),
        KNOB_ID..FIXED_ID => knobs::ALL.get((id - KNOB_ID) as usize).map(|k| format!("{}\n", k.get())).unwrap_or_default(),
        HOST_ID | DOMAIN_ID => format!("{}\n", { let s = crate::syscall::process::name_of(id == DOMAIN_ID); if s.is_empty() { String::from("(none)") } else { s } }),
        PRINTK_ID => { let q = crate::log::QUIET.load(Ordering::Relaxed); format!("{}\t4\t1\t7\n", if q { 1 } else { crate::log::LEVEL.load(Ordering::Relaxed) }) }
        FILE_NR_ID => format!("{}\t0\t9223372036854775807\n", crate::fs::file::OPEN.load(Ordering::Relaxed)),
        TEXT_ID..HOST_ID => TEXTS.lock().get((id - TEXT_ID) as usize).map(|s| format!("{}\n", s)).unwrap_or_default(),
        _ => VARS.get((id - 2000) as usize).map(|v| format!("{}\n", v.1.get())).unwrap_or_default(),
    }
}

/// Decimal, or as C writes hexadecimal and octal.
fn number(s: &str) -> Option<i64> {
    let (neg, d) = match s.strip_prefix('-') { Some(d) => (true, d), None => (false, s) };
    let v = if let Some(h) = d.strip_prefix("0x") { i64::from_str_radix(h, 16) } else if d.len() > 1 && d.starts_with('0') { i64::from_str_radix(d, 8) } else { d.parse() }.ok()?;
    if s.contains('+') { None } else { Some(if neg { -v } else { v }) }
}

/// Settings each network namespace has of its own: who runs it may change them.
pub fn of_network(id: u16) -> bool { matches!(id, FORWARD_ID | PING_ID) }
/// The same for the names of the machine.
pub fn of_names(id: u16) -> bool { matches!(id, HOST_ID | DOMAIN_ID) }

pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    if id == FILTER_ID { return crate::net::filter::replace(data); }
    if id == NAT_ID { return crate::net::nat::replace(data); }
    if id == KTEST_ID { return crate::kthread_test::write(data); }
    if (FIXED_ID..FIXED_END).contains(&id) || id == FILE_NR_ID { return EPERM; }
    let Ok(s) = core::str::from_utf8(data) else { return EINVAL };
    let s = s.trim_matches(|c: char| c.is_ascii_whitespace() || c == '\0');
    if of_network(id) && !crate::syscall::net_admin() { return EPERM; }
    let ok = match id {
        PROFILE_ID => set_profile(s),
        CONN_MAX_ID => match s.parse::<usize>() { Ok(v @ 64..=4_194_304) => { crate::net::ct::MAX.store(v, Ordering::Relaxed); true } _ => false },
        CONNS_ID | CONN_COUNT_ID => return EPERM,
        KNOB_ID..FIXED_ID => match (knobs::ALL.get((id - KNOB_ID) as usize), number(s)) {
            // (what is tainted stays so)
            (Some(k), Some(v)) if core::ptr::eq(*k, &knobs::RT_RUNTIME) && v > knobs::RT_PERIOD.get() || core::ptr::eq(*k, &knobs::RT_PERIOD) && v < knobs::RT_RUNTIME.get() => { let _ = k; false }
            // (nothing or less: as it was at first)
            (Some(k), Some(v)) if core::ptr::eq(*k, &knobs::RR_SLICE) && v <= 0 => { k.set(100); true }
            (Some(k), Some(v)) if v >= k.min && v <= k.max => { k.set(if core::ptr::eq(*k, &knobs::TAINTED) { k.get() | v } else { v }); if core::ptr::eq(*k, &knobs::KSM_RUN) { crate::mm::ksm::asked(); } true }
            _ => false,
        },
        TEXT_ID..HOST_ID => { if s.len() > 255 { return EINVAL; } if let Some(t) = TEXTS.lock().get_mut((id - TEXT_ID) as usize) { *t = String::from(s); } true }
        HOST_ID | DOMAIN_ID => { let r = crate::syscall::process::set_name(id == DOMAIN_ID, &s[..s.len().min(64)]); if r < 0 { return r; } true }
        PRINTK_ID => match s.split_whitespace().next().and_then(number) {
            Some(v @ 0..=15) => { crate::log::QUIET.store(v <= 1, Ordering::Relaxed); crate::log::LEVEL.store(v as u8, Ordering::Relaxed); true }
            _ => false,
        },
        FORWARD_ID => match s { "0" | "1" => { crate::net::with_mine(|n| crate::net::conf::set_forward(n, s == "1")); true } _ => false },
        PING_ID => {
            // (the wrong way round: nobody)
            let v: Vec<Option<u32>> = s.split_whitespace().map(|w| w.parse().ok().and_then(|g| crate::proc::cred::real_id(g, true))).collect();
            match v[..] { [Some(a), Some(b)] => { crate::net::with_mine(|n| n.ping_groups = if a > b { (1, 0) } else { (a, b) }); true } _ => false }
        }
        PORTS_ID => {
            let mut it = s.split_whitespace().map(|w| w.parse::<u16>().ok());
            match (it.next().flatten(), it.next().flatten(), it.next()) {
                (Some(a), Some(b), None) if a >= 1024 && a <= b => { PORT_RANGE.set((a as u64) << 16 | b as u64); true }
                _ => false,
            }
        }
        _ => match (VARS.get((id - 2000) as usize), s.parse::<u64>()) {
            (Some(&(_, var, min, max)), Ok(v)) if v >= min && v <= if max == 0 { ram() / 2 } else { max } => { var.set(v); true }
            _ => false,
        },
    };
    if ok { data.len() as i64 } else { EINVAL }
}
