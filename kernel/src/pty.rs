//! Unix98 pseudo-terminals: /dev/ptmx hands out a master, /dev/pts/N is the
//! matching slave. The slave side runs the same termios line discipline as
//! the console (tty::Ldisc); the master sees the slave's processed output.
//! Used by xterm, screen/tmux, ssh servers and `script`.
use crate::fs::vfs::{self, Device, Kind};
use crate::tty::{Ldisc, Termios};
use alloc::collections::VecDeque;
use alloc::format;
use alloc::vec::Vec;
use spin::Mutex;

pub const MAX_PTYS: usize = 64;
const OUT_CAP: usize = 64 * 1024;

pub struct Pty {
    pub ld: Ldisc,
    /// slave output, read by the master
    out: VecDeque<u8>,
    masters: usize,
    slaves: usize,
    slave_seen: bool,
    pub fg: u32,
    /// session that has this pty as its controlling terminal (0 = none)
    pub sid: u32,
    pub locked: bool,
}

static PTYS: Mutex<Vec<Option<Pty>>> = Mutex::new(Vec::new());

fn with<R>(i: u16, f: impl FnOnce(&mut Pty) -> R) -> Option<R> {
    let mut t = PTYS.lock();
    t.get_mut(i as usize).and_then(|p| p.as_mut()).map(f)
}

/// Allocate a new pty for /dev/ptmx and create its /dev/pts/N node.
pub fn alloc(uid: u32) -> Result<u16, i64> {
    let idx = {
        let mut t = PTYS.lock();
        let i = match t.iter().position(|p| p.is_none()) {
            Some(i) => i,
            None if t.len() < MAX_PTYS => { t.push(None); t.len() - 1 }
            None => return Err(-28), // ENOSPC
        };
        t[i] = Some(Pty { ld: Ldisc::new(), out: VecDeque::new(), masters: 1, slaves: 0, slave_seen: false, fg: 0, sid: 0, locked: true });
        i as u16
    };
    let path = format!("/dev/pts/{}", idx);
    let _ = vfs::unlink(&path, false);
    let _ = vfs::create(&path, Kind::Dev(Device::Pts(idx)), 0o620, uid, 5);
    Ok(idx)
}

fn release_if_unused(i: u16) {
    let free = {
        let mut t = PTYS.lock();
        match t.get_mut(i as usize) {
            Some(slot @ Some(_)) if slot.as_ref().map(|p| p.masters == 0 && p.slaves == 0).unwrap_or(false) => { *slot = None; true }
            _ => false,
        }
    };
    if free { let _ = vfs::unlink(&format!("/dev/pts/{}", i), false); }
}

pub fn master_close(i: u16) {
    let hup = with(i, |p| {
        p.masters = p.masters.saturating_sub(1);
        if p.masters == 0 { Some((p.fg, p.sid)) } else { None }
    }).flatten();
    crate::proc::tell(crate::proc::thing::PTY + i as u64);
    // the terminal went away: hang up its session (SIGHUP, then SIGCONT).
    // Deferred: the last close can happen while the process table is locked
    // (exit), so the signals go out from deliver_pending().
    if let Some((fg, sid)) = hup {
        let mut q = HANGUPS.lock();
        for g in [fg, sid] { if g > 1 { q.push(g); } }
        crate::services::ask(crate::services::HANGUPS);
    }
    release_if_unused(i);
}

/// TIOCVHANGUP: its session is told that the terminal is gone, and has it no more.
pub fn hang_up(i: u16) {
    if let Some((fg, sid)) = with(i, |p| (p.fg, p.sid)) {
        HANGUPS.lock().extend([fg, sid].into_iter().filter(|g| *g > 1));
        crate::services::ask(crate::services::HANGUPS);
    }
    clear_ctty(i);
}

static HANGUPS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

/// Send queued SIGHUPs (called from syscall entry, with no locks held).
pub fn deliver_pending() {
    if HANGUPS.lock().is_empty() { return; }
    let q = core::mem::take(&mut *HANGUPS.lock());
    for g in q { crate::proc::signal_group(g, 1); crate::proc::signal_group(g, 18); }
}

/// Returns false if the pty is locked or gone (open fails with EIO).
pub fn slave_open(i: u16, noctty: bool) -> bool {
    let (sid, pid, pgid) = crate::proc::with_current(|p| (p.sid, p.pid, p.pgid));
    let leader_without_ctty = sid == pid && ctty_of(sid).is_none();
    with(i, |p| {
        if p.locked || p.masters == 0 { return false; }
        p.slaves += 1;
        p.slave_seen = true;
        // a session leader without a controlling terminal acquires this one
        if !noctty && leader_without_ctty && p.sid == 0 { p.sid = sid; p.fg = pgid; }
        true
    }).unwrap_or(false)
}

pub fn slave_close(i: u16) {
    with(i, |p| p.slaves = p.slaves.saturating_sub(1));
    crate::proc::tell(crate::proc::thing::PTY + i as u64);
    release_if_unused(i);
}


/// Master read: None = would block, Some(-5) = EIO (slave side closed).
pub fn master_read(i: u16, buf: &mut [u8]) -> Option<i64> {
    with(i, |p| {
        if p.out.is_empty() {
            return if p.slave_seen && p.slaves == 0 { Some(-5) } else { None };
        }
        let n = buf.len().min(p.out.len());
        for (k, b) in p.out.drain(..n).enumerate() { buf[k] = b; }
        Some(n as i64)
    }).unwrap_or(Some(-5))
}

/// Master write = keyboard input of the slave.
pub fn master_write(i: u16, data: &[u8]) -> i64 {
    let mut sigs = Vec::new();
    let r = with(i, |p| {
        let mut echo = Vec::new();
        for &b in data {
            let s = p.ld.input(b, &mut echo);
            if s != 0 { sigs.push((p.fg, s)); }
        }
        if !echo.is_empty() { let t = p.ld.t; crate::tty::opost(&t, &echo, &mut p.out); }
        data.len() as i64
    }).unwrap_or(-5);
    for (g, s) in sigs { if g > 1 { crate::proc::signal_group(g, s); } }
    r
}

/// Slave read: None = would block, Some(0) = hang-up/EOF.
pub fn slave_read(i: u16, buf: &mut [u8]) -> Option<i64> {
    with(i, |p| {
        match p.ld.read(buf) {
            Some(n) => Some(n as i64),
            None if p.masters == 0 => Some(0),
            None => None,
        }
    }).unwrap_or(Some(0))
}

/// Slave write: None = would block (master not draining), Some(n) written.
pub fn slave_write(i: u16, data: &[u8]) -> Option<i64> {
    with(i, |p| {
        if p.masters == 0 { return Some(-5); }
        if p.out.len() >= OUT_CAP { return None; }
        let n = data.len().min(OUT_CAP - p.out.len()).max(1).min(data.len());
        let t = p.ld.t;
        crate::tty::opost(&t, &data[..n], &mut p.out);
        Some(n as i64)
    }).unwrap_or(Some(-5))
}

pub fn master_poll(i: u16) -> (bool, bool) {
    with(i, |p| (!p.out.is_empty() || (p.slave_seen && p.slaves == 0), true)).unwrap_or((true, true))
}
pub fn slave_poll(i: u16) -> (bool, bool, bool) {
    with(i, |p| (p.ld.has_input(), p.out.len() < OUT_CAP, p.masters == 0)).unwrap_or((true, true, true))
}

pub fn ctty_of(sid: u32) -> Option<u16> {
    if sid == 0 { return None; }
    PTYS.lock().iter().position(|p| p.as_ref().map(|p| p.sid == sid).unwrap_or(false)).map(|i| i as u16)
}

pub fn termios(i: u16) -> Termios { with(i, |p| p.ld.t).unwrap_or(Termios::default()) }
pub fn set_termios(i: u16, t: Termios, flush: bool) { with(i, |p| p.ld.set_termios(t, flush)); }
pub fn flush(i: u16, input: bool, output: bool) { with(i, |p| { if input { p.ld.flush(); } if output { p.out.clear(); } }); }
pub fn pixels(i: u16) -> (u16, u16) { with(i, |p| p.ld.pixels).unwrap_or((0, 0)) }
pub fn set_pixels(i: u16, x: u16, y: u16) { with(i, |p| p.ld.pixels = (x, y)); }
pub fn winsize(i: u16) -> (u16, u16) { with(i, |p| p.ld.winsize.unwrap_or((24, 80))).unwrap_or((24, 80)) }
pub fn set_winsize(i: u16, rows: u16, cols: u16) {
    let fg = with(i, |p| {
        let changed = p.ld.winsize != Some((rows, cols));
        p.ld.winsize = Some((rows, cols));
        if changed { p.fg } else { 0 }
    }).unwrap_or(0);
    if fg > 1 { crate::proc::signal_group(fg, 28); } // SIGWINCH
}
pub fn fg(i: u16) -> u32 { with(i, |p| p.fg).unwrap_or(0) }
pub fn set_fg(i: u16, g: u32) { with(i, |p| p.fg = g); }
/// The terminal of session `sid` and its foreground group.
pub fn of_session(sid: u32) -> Option<(u16, u32)> { PTYS.lock().iter().enumerate().find_map(|(i, p)| p.as_ref().filter(|p| p.sid == sid).map(|p| (i as u16, p.fg))) }
pub fn sid(i: u16) -> u32 { with(i, |p| p.sid).unwrap_or(0) }
pub fn set_ctty(i: u16, sid: u32, pgid: u32) { with(i, |p| { p.sid = sid; p.fg = pgid; }); }
pub fn clear_ctty(i: u16) { with(i, |p| { p.sid = 0; }); }
pub fn set_locked(i: u16, l: bool) { with(i, |p| p.locked = l); }
pub fn locked(i: u16) -> bool { with(i, |p| p.locked).unwrap_or(true) }
pub fn input_pending(i: u16, master: bool) -> usize { with(i, |p| if master { p.out.len() } else { p.ld.available() }).unwrap_or(0) }
