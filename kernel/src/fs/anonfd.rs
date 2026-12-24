//! Anonymous-inode file descriptors used by event loops (wayland-server,
//! Qt, GLib, systemd-style daemons): timerfd, signalfd and inotify.
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec::Vec;
use spin::Mutex;

// ------------------------------------------------------------ timerfd

/// Times are in microseconds of uptime (CLOCK_MONOTONIC base).
pub struct TimerFd { pub next_us: u64, pub interval_us: u64, pub realtime: bool, pub boottime: bool }

fn now_us() -> u64 { crate::arch::pit::uptime_us() }

impl TimerFd {
    /// Expirations since the last read (and re-arm periodic timers).
    pub fn take(&mut self) -> u64 {
        let now = now_us();
        if self.next_us == 0 || now < self.next_us { return 0; }
        if self.interval_us == 0 { self.next_us = 0; return 1; }
        let n = 1 + (now - self.next_us) / self.interval_us;
        self.next_us += n * self.interval_us;
        n
    }
    pub fn ready(&self) -> bool { self.next_us != 0 && now_us() >= self.next_us }
    /// Moves at every expiration, read or not.
    pub fn edge(&self) -> u64 {
        if !self.ready() { return 0; }
        let n = if self.interval_us == 0 { 0 } else { (now_us() - self.next_us) / self.interval_us };
        super::epoll::fold(&[self.next_us, n])
    }
    /// (remaining µs, interval µs) for timerfd_gettime.
    pub fn get(&self) -> (u64, u64) {
        if self.next_us == 0 { return (0, self.interval_us); }
        (self.next_us.saturating_sub(now_us()).max(1), self.interval_us)
    }
    /// ms deadline for the scheduler (0 = none).
    pub fn deadline_ms(&self) -> u64 { if self.next_us == 0 { 0 } else { (self.next_us + 999) / 1000 } }
}

// ------------------------------------------------------------ signalfd

pub struct SigFd { pub tgid: u32, pub mask: u64, pub pending: u64 }

static SIGFDS: Mutex<Vec<Weak<Mutex<SigFd>>>> = Mutex::new(Vec::new());

pub fn register_sigfd(s: &Arc<Mutex<SigFd>>) {
    let mut v = SIGFDS.lock();
    v.retain(|w| w.strong_count() > 0);
    v.push(Arc::downgrade(s));
}

/// A signal became pending for thread group `tgid` (called with the process
/// table locked, so it must not touch it).
pub fn signal_sent(tgid: u32, sig: u32) {
    let bit = 1u64 << (sig - 1);
    let Some(v) = SIGFDS.try_lock() else { return };
    for w in v.iter() {
        if let Some(s) = w.upgrade() {
            if let Some(mut g) = s.try_lock() { if g.tgid == tgid && g.mask & bit != 0 { g.pending |= bit; crate::proc::event(); } }
        }
    }
}

/// Pending signals of thread group `tgid` were discarded (not read).
pub fn signal_dropped(tgid: u32, bit: u64) {
    for s in SIGFDS.lock().iter().filter_map(|w| w.upgrade()) { let mut g = s.lock(); if g.tgid == tgid { g.pending &= !bit; } }
}

// ------------------------------------------------------------ inotify

/// Watches are recorded and reported as valid; change events are generated
/// for files created, deleted, moved or written through the VFS.
pub struct Inotify { pub watches: BTreeMap<i32, (u64, u32, String)>, pub next_wd: i32, pub queue: Vec<u8> }

static INOTIFIES: Mutex<Vec<Weak<Mutex<Inotify>>>> = Mutex::new(Vec::new());

pub fn register_inotify(i: &Arc<Mutex<Inotify>>) {
    let mut v = INOTIFIES.lock();
    v.retain(|w| w.strong_count() > 0);
    v.push(Arc::downgrade(i));
}

pub const IN_MODIFY: u32 = 0x2;
pub const IN_ATTRIB: u32 = 0x4;
pub const IN_MOVED_FROM: u32 = 0x40;
pub const IN_MOVED_TO: u32 = 0x80;
pub const IN_CREATE: u32 = 0x100;
pub const IN_DELETE: u32 = 0x200;
pub const IN_ISDIR: u32 = 0x4000_0000;

/// Something changed in directory node `dir_ino` (entry `name`), or the node
/// `dir_ino` itself when `name` is empty.
pub fn notify(dir_ino: u64, name: &str, mask: u32) {
    let Some(v) = INOTIFIES.try_lock() else { return };
    if v.is_empty() { return; }
    for w in v.iter() {
        let Some(i) = w.upgrade() else { continue };
        let Some(mut g) = i.try_lock() else { continue };
        let hits: Vec<i32> = g.watches.iter().filter(|(_, (ino, m, _))| *ino == dir_ino && *m & mask & 0xfff != 0).map(|(wd, _)| *wd).collect();
        if !hits.is_empty() { crate::proc::stamp(crate::proc::stamp_of(Arc::as_ptr(&i) as *const u8 as u64)); }
        for wd in hits {
            if g.queue.len() > 64 * 1024 { break; }
            // struct inotify_event { int wd; u32 mask, cookie, len; char name[len]; }
            let nl = if name.is_empty() { 0 } else { (name.len() + 1 + 15) & !15 };
            g.queue.extend_from_slice(&wd.to_le_bytes());
            g.queue.extend_from_slice(&mask.to_le_bytes());
            g.queue.extend_from_slice(&0u32.to_le_bytes());
            g.queue.extend_from_slice(&(nl as u32).to_le_bytes());
            let start = g.queue.len();
            g.queue.extend_from_slice(name.as_bytes());
            g.queue.resize(start + nl, 0);
        }
    }
}
