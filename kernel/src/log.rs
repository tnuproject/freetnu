//! Kernel log: Linux-style timestamped messages to the framebuffer console,
//! the serial port and an in-memory ring (read by `dmesg`).
use alloc::{collections::VecDeque, string::String, vec::Vec};
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

const DMESG_CAP: usize = 128 * 1024;
static DMESG: Mutex<VecDeque<u8>> = Mutex::new(VecDeque::new());
pub static QUIET: AtomicBool = AtomicBool::new(false);
/// What was asked for with `dmesg -n`; the messages here have no levels.
pub static LEVEL: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(7);
/// Bytes since the start, and how many of them were read with `unread`.
static TOTAL: AtomicU64 = AtomicU64::new(0);
static READ: AtomicU64 = AtomicU64::new(0);
/// What `dmesg` shows begins here (dmesg -c, -C).
static CLEARED: AtomicU64 = AtomicU64::new(0);
static HEAP_READY: AtomicBool = AtomicBool::new(false);

/// Is somebody writing at this moment? (guard.rs)
pub fn locked() -> bool { DMESG.is_locked() }
pub fn heap_ready() { HEAP_READY.store(true, Ordering::Relaxed); }

pub struct KWriter { pub to_console: bool }

impl Write for KWriter {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        // after boot (QUIET), messages only reach dmesg: the serial port can
        // mirror the user's terminal too, so it is silenced like the screen
        if self.to_console {
            crate::drivers::serial::write_str(s);
            crate::drivers::console::write_kernel(s.as_bytes());
        }
        if HEAP_READY.load(Ordering::Relaxed) {
            let mut d = DMESG.lock();
            for b in s.bytes() {
                if d.len() >= DMESG_CAP { d.pop_front(); }
                d.push_back(b);
            }
            TOTAL.fetch_add(s.len() as u64, Ordering::Relaxed);
            crate::proc::tell(crate::proc::thing::LOG);
        }
        Ok(())
    }
}

pub fn _print(args: fmt::Arguments) {
    let _ = KWriter { to_console: true }.write_fmt(args);
}

pub fn _log(args: fmt::Arguments) {
    let us = crate::arch::pit::uptime_us();
    let console = !QUIET.load(Ordering::Relaxed);
    let mut w = KWriter { to_console: console };
    let _ = write!(w, "\x1b[32m[{:5}.{:06}]\x1b[0m ", us / 1_000_000, us % 1_000_000);
    let _ = w.write_fmt(args);
    let _ = w.write_str("\n");
    crate::drivers::splash::messages();
}

/// The last whole lines, `max` bytes at most.
pub fn tail(max: usize) -> Vec<u8> {
    let d = DMESG.lock();
    let mut v: Vec<u8> = d.iter().skip(d.len().saturating_sub(max)).copied().collect();
    if d.len() > max { let n = v.iter().position(|b| *b == b'\n').map_or(0, |n| n + 1); v.drain(..n); }
    v
}

/// The same into `out`, if nobody is writing just now: how much it is.
pub fn try_tail(out: &mut [u8]) -> Option<usize> {
    let d = DMESG.try_lock()?;
    let n = out.len().min(d.len());
    for (i, b) in d.iter().skip(d.len() - n).enumerate() { out[i] = *b; }
    if d.len() == n { return Some(n); }
    let cut = out[..n].iter().position(|b| *b == b'\n').map_or(0, |i| i + 1);
    out.copy_within(cut..n, 0);
    Some(n - cut)
}

pub fn dmesg(out: &mut [u8]) -> usize {
    let d = DMESG.lock();
    let n = out.len().min(d.len()).min((TOTAL.load(Ordering::Relaxed) - CLEARED.load(Ordering::Relaxed)) as usize);
    let skip = d.len() - n;
    for (i, b) in d.iter().skip(skip).enumerate() { out[i] = *b; }
    n
}

pub fn clear() { CLEARED.store(TOTAL.load(Ordering::Relaxed), Ordering::Relaxed); }
/// Where the next message will be, and the first one after `clear`.
pub fn end() -> u64 { TOTAL.load(Ordering::Relaxed) }
pub fn cleared() -> u64 { CLEARED.load(Ordering::Relaxed) }

/// One message for a reader of /dev/kmsg that is at `pos`, in Linux's form
/// ("6,NUMBER,MICROSECONDS,-;TEXT"), and where the next one begins.
pub fn record(pos: u64) -> Option<(Vec<u8>, u64)> {
    let d = DMESG.lock();
    let start = TOTAL.load(Ordering::Relaxed) - d.len() as u64;
    let mut i = pos.saturating_sub(start) as usize;
    // (the first line in the ring can have lost its beginning)
    if pos < start { while i < d.len() && d[i] != b'\n' { i += 1; } i += 1; }
    if i >= d.len() { return None; }
    let len = d.range(i..).position(|b| *b == b'\n')?;
    let line: Vec<u8> = d.range(i..i + len).copied().collect();
    let next = start + (i + len + 1) as u64;
    drop(d);
    let line = String::from_utf8_lossy(&line);
    let (us, text) = match line.strip_prefix("\x1b[32m[").and_then(|l| l.split_once("]\x1b[0m ")) {
        Some((t, text)) => { let (s, u) = t.trim().split_once('.').unwrap_or(("0", "0")); (s.parse::<u64>().unwrap_or(0) * 1_000_000 + u.parse::<u64>().unwrap_or(0), text) }
        None => (0, &*line),
    };
    let mut o = alloc::format!("6,{},{},-;", next, us);
    let mut esc = false;
    for c in text.chars() {
        if esc { esc = !c.is_ascii_alphabetic(); } else if c == '\x1b' { esc = true; } else if c.is_control() && c != '\t' { let _ = write!(o, "\\x{:02x}", c as u32); } else { o.push(c); }
    }
    o.push('\n');
    Some((o.into_bytes(), next))
}

/// How much nobody has read yet with `unread`, which gives it out once.
pub fn unread_len() -> usize { (TOTAL.load(Ordering::Relaxed) - READ.load(Ordering::Relaxed)) as usize }
pub fn unread(out: &mut [u8]) -> usize {
    let d = DMESG.lock();
    let new = unread_len();
    let left = new.min(d.len());
    let n = out.len().min(left);
    for (i, b) in d.iter().skip(d.len() - left).take(n).enumerate() { out[i] = *b; }
    READ.fetch_add((new - left + n) as u64, Ordering::Relaxed);
    n
}

#[macro_export]
macro_rules! kprint { ($($a:tt)*) => { $crate::log::_print(format_args!($($a)*)) } }
#[macro_export]
macro_rules! kprintln { () => { $crate::kprint!("\n") }; ($($a:tt)*) => { $crate::log::_print(format_args!("{}\n", format_args!($($a)*))) } }
#[macro_export]
macro_rules! klog { ($($a:tt)*) => { $crate::log::_log(format_args!($($a)*)) } }
