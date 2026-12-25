//! Kernel log: Linux-style timestamped messages to the framebuffer console,
//! the serial port and an in-memory ring (read by `dmesg`).
use alloc::collections::VecDeque;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use spin::Mutex;

const DMESG_CAP: usize = 128 * 1024;
static DMESG: Mutex<VecDeque<u8>> = Mutex::new(VecDeque::new());
pub static QUIET: AtomicBool = AtomicBool::new(false);
/// Bytes since the start, and how many of them were read with `unread`.
static TOTAL: AtomicU64 = AtomicU64::new(0);
static READ: AtomicU64 = AtomicU64::new(0);
static HEAP_READY: AtomicBool = AtomicBool::new(false);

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
}

pub fn dmesg(out: &mut [u8]) -> usize {
    let d = DMESG.lock();
    let n = out.len().min(d.len());
    let skip = d.len() - n;
    for (i, b) in d.iter().skip(skip).enumerate() { out[i] = *b; }
    n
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
