//! The virtual terminals (tty1..tty12; login prompts are on the first six) with a Linux-compatible termios line discipline
//! (canonical/raw, echo, ICRNL/ONLCR, VMIN, signal characters), keyboard and
//! serial input.
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicUsize, Ordering};
use spin::Mutex;

// c_iflag
pub const IGNCR: u32 = 0o200;
pub const ICRNL: u32 = 0o400;
pub const INLCR: u32 = 0o100;
pub const IXON: u32 = 0o2000;
// c_oflag
pub const OPOST: u32 = 0o1;
pub const ONLCR: u32 = 0o4;
// c_lflag
pub const ISIG: u32 = 0o1;
pub const ICANON: u32 = 0o2;
pub const ECHO: u32 = 0o10;
pub const ECHOE: u32 = 0o20;
pub const ECHOK: u32 = 0o40;
pub const ECHONL: u32 = 0o100;
pub const ECHOCTL: u32 = 0o1000;
pub const ECHOKE: u32 = 0o4000;
pub const IEXTEN: u32 = 0o100000;

pub const VINTR: usize = 0;
pub const VQUIT: usize = 1;
pub const VERASE: usize = 2;
pub const VKILL: usize = 3;
pub const VEOF: usize = 4;
pub const VTIME: usize = 5;
pub const VMIN: usize = 6;
pub const VSUSP: usize = 10;
pub const VWERASE: usize = 14;

/// struct termios as used by the Linux TCGETS/TCSETS ioctls (36 bytes).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct Termios { pub iflag: u32, pub oflag: u32, pub cflag: u32, pub lflag: u32, pub line: u8, pub cc: [u8; 19] }

impl Termios {
    pub const fn default() -> Self {
        let mut cc = [0u8; 19];
        cc[VINTR] = 3; cc[VQUIT] = 0x1c; cc[VERASE] = 0x7f; cc[VKILL] = 0x15; cc[VEOF] = 4;
        cc[VTIME] = 0; cc[VMIN] = 1; cc[8] = 0x11; cc[9] = 0x13; cc[VSUSP] = 0x1a; cc[12] = 0x12; cc[VWERASE] = 0x17; cc[15] = 0x16;
        Termios { iflag: ICRNL | IXON, oflag: OPOST | ONLCR, cflag: 0o277 /* B38400|CS8|CREAD */ | 0o200 | 0o60,
                  lflag: ISIG | ICANON | ECHO | ECHOE | ECHOK | ECHOCTL | ECHOKE | IEXTEN, line: 0, cc }
    }
}

/// A termios line discipline: canonical line editing, echo, signal keys.
/// Used by the system console and by every pseudo-terminal slave.
pub struct Ldisc {
    pub t: Termios,
    line: Vec<u8>,
    ready: VecDeque<u8>,
    eof: usize,
    pub winsize: Option<(u16, u16)>,
    /// the same in pixels, as a program told it
    pub pixels: (u16, u16),
}

/// The old struct termio (TCGETA): halves of the words, eight characters.
pub fn old_form(t: &Termios) -> [u8; 18] {
    let mut b = [0u8; 18];
    for (i, w) in [t.iflag, t.oflag, t.cflag, t.lflag].into_iter().enumerate() { b[i * 2..i * 2 + 2].copy_from_slice(&(w as u16).to_le_bytes()); }
    b[8] = t.line; b[9..17].copy_from_slice(&t.cc[..8]);
    b
}
pub fn from_old(mut t: Termios, b: &[u8; 18]) -> Termios {
    let w = |i: usize, was: u32| was & 0xffff_0000 | u16::from_le_bytes([b[i * 2], b[i * 2 + 1]]) as u32;
    (t.iflag, t.oflag, t.cflag, t.lflag) = (w(0, t.iflag), w(1, t.oflag), w(2, t.cflag), w(3, t.lflag));
    t.line = b[8]; t.cc[..8].copy_from_slice(&b[9..17]);
    t
}
const SPEEDS: [u32; 16] = [0, 50, 75, 110, 134, 150, 200, 300, 600, 1200, 1800, 2400, 4800, 9600, 19200, 38400];
const FAST: [u32; 15] = [57600, 115200, 230400, 460800, 500000, 576000, 921600, 1000000, 1152000, 1500000, 2000000, 2500000, 3000000, 3500000, 4000000];
/// struct termios2 (TCGETS2): with the speeds as numbers.
pub fn with_speed(t: &Termios) -> [u32; 11] {
    let mut b = [0u32; 11];
    b[..9].copy_from_slice(unsafe { &*(t as *const Termios as *const [u32; 9]) });
    let c = t.cflag & 0o10017;
    let v = if c & 0o10000 == 0 { SPEEDS[c as usize & 15] } else { FAST.get((c as usize & 15).wrapping_sub(1)).copied().unwrap_or(38400) };
    b[9] = v; b[10] = v;
    b
}
pub fn from_speed(b: &[u32; 11]) -> Termios {
    let mut t = unsafe { *(b.as_ptr() as *const Termios) };
    if t.cflag & 0o10017 == 0o10000 { // BOTHER: the number counts
        let code = SPEEDS.iter().position(|s| *s == b[10]).map(|i| i as u32).or_else(|| FAST.iter().position(|s| *s == b[10]).map(|i| i as u32 + 1 | 0o10000)).unwrap_or(15);
        t.cflag = t.cflag & !0o10017 | code;
    }
    t
}

impl Ldisc {
    pub const fn new() -> Self { Ldisc { t: Termios::default(), line: Vec::new(), ready: VecDeque::new(), eof: 0, winsize: None, pixels: (0, 0) } }

    pub fn set_termios(&mut self, n: Termios, flush: bool) {
        // switching from canonical to raw: hand the partial line over
        if self.t.lflag & ICANON != 0 && n.lflag & ICANON == 0 {
            let l = core::mem::take(&mut self.line);
            self.ready.extend(l);
        }
        if flush { self.flush(); }
        self.t = n;
    }
    pub fn flush(&mut self) { self.ready.clear(); self.line.clear(); }
    pub fn available(&self) -> usize { self.ready.len() }
    /// Would a program that waits for something find it?
    pub fn waiting(&self) -> bool { !self.ready.is_empty() || self.eof > 0 }
    pub fn has_input(&self) -> bool {
        !self.ready.is_empty() || self.eof > 0 || (self.t.lflag & ICANON == 0 && self.t.cc[VMIN] == 0)
    }

    /// Feed one input byte. Bytes to echo are appended to `echo` (before
    /// output processing); returns the signal to raise (0 = none).
    pub fn input(&mut self, mut b: u8, echo: &mut Vec<u8>) -> u32 {
        let tc = self.t;
        if b == b'\r' {
            if tc.iflag & IGNCR != 0 { return 0; }
            if tc.iflag & ICRNL != 0 { b = b'\n'; }
        } else if b == b'\n' && tc.iflag & INLCR != 0 { b = b'\r'; }
        let echo_on = tc.lflag & ECHO != 0;
        if tc.lflag & ISIG != 0 && b != 0 && (b == tc.cc[VINTR] || b == tc.cc[VQUIT] || b == tc.cc[VSUSP]) {
            self.flush();
            let sig = if b == tc.cc[VINTR] { 2 } else if b == tc.cc[VQUIT] { 3 } else { 20 };
            if echo_on { echo.extend_from_slice(match sig { 2 => b"^C\n", 3 => b"^\\\n", _ => b"^Z\n" }); }
            return sig;
        }
        if tc.lflag & ICANON == 0 {
            self.ready.push_back(b);
            if echo_on { echo.push(b); }
            return 0;
        }
        match b {
            b'\n' => {
                let mut l = core::mem::take(&mut self.line);
                l.push(b'\n');
                self.ready.extend(l);
                if echo_on || tc.lflag & ECHONL != 0 { echo.push(b'\n'); }
            }
            c if c == tc.cc[VERASE] || c == 0x08 => {
                if !self.line.is_empty() {
                    while let Some(c) = self.line.pop() { if c & 0xC0 != 0x80 { break; } }
                    if echo_on { echo.extend_from_slice(b"\x08 \x08"); }
                }
            }
            c if c == tc.cc[VKILL] => {
                let n = self.line.iter().filter(|&&c| c & 0xC0 != 0x80).count();
                self.line.clear();
                if echo_on { for _ in 0..n { echo.extend_from_slice(b"\x08 \x08"); } }
            }
            c if c == tc.cc[VWERASE] => {
                let mut n = 0;
                while self.line.last() == Some(&b' ') { self.line.pop(); n += 1; }
                while let Some(&c) = self.line.last() { if c == b' ' { break; } self.line.pop(); if c & 0xC0 != 0x80 { n += 1; } }
                if echo_on { for _ in 0..n { echo.extend_from_slice(b"\x08 \x08"); } }
            }
            c if c == tc.cc[VEOF] => {
                if self.line.is_empty() { self.eof += 1; } else { let l = core::mem::take(&mut self.line); self.ready.extend(l); }
            }
            0x1B => { self.line.push(b); } // keep escape sequences out of echo
            _ => {
                self.line.push(b);
                if echo_on && b >= 0x20 { echo.push(b); }
            }
        }
        0
    }

    /// Non-blocking read; None means "would block".
    pub fn read(&mut self, buf: &mut [u8]) -> Option<usize> {
        let canon = self.t.lflag & ICANON != 0;
        if self.ready.is_empty() {
            if self.eof > 0 { self.eof -= 1; return Some(0); }
            if !canon && self.t.cc[VMIN] == 0 { return Some(0); }
            return None;
        }
        let mut n = 0;
        while n < buf.len() {
            let Some(c) = self.ready.pop_front() else { break };
            buf[n] = c;
            n += 1;
            if canon && c == b'\n' { break; }
        }
        Some(n)
    }
}

/// Output processing (OPOST/ONLCR) into a byte queue.
pub fn opost(t: &Termios, data: &[u8], out: &mut VecDeque<u8>) {
    let crlf = t.oflag & OPOST != 0 && t.oflag & ONLCR != 0;
    for &c in data {
        if c == b'\n' && crlf { out.push_back(b'\r'); }
        out.push_back(c);
    }
}

/// Virtual terminals tty1..tty6 (index 0..5). VT 0 is also /dev/console
/// and gets the serial console's output and input.
pub const NVT: usize = 12;

pub struct Vt { pub ld: Ldisc, pub fg: u32, pub sid: u32 }

static VTS: [Mutex<Vt>; NVT] = [const { Mutex::new(Vt { ld: Ldisc::new(), fg: 0, sid: 0 }) }; NVT];
static ACTIVE: AtomicUsize = AtomicUsize::new(0);

fn vt(n: usize) -> &'static Mutex<Vt> { &VTS[n.min(NVT - 1)] }

/// The VT on screen (keyboard input goes there).
pub fn active() -> usize { ACTIVE.load(Ordering::Relaxed) }
pub fn set_active(n: usize) { ACTIVE.store(n.min(NVT - 1), Ordering::Relaxed); }

pub fn set_fg(n: usize, pgrp: u32) { vt(n).lock().fg = pgrp; }
pub fn fg(n: usize) -> u32 { vt(n).lock().fg }

pub fn termios(n: usize) -> Termios { vt(n).lock().ld.t }
pub fn set_termios(n: usize, t: Termios, flush: bool) { vt(n).lock().ld.set_termios(t, flush); }
pub fn flush_input(n: usize) { vt(n).lock().ld.flush(); }
pub fn available(n: usize) -> usize { vt(n).lock().ld.available() }

pub fn winsize(n: usize) -> (u16, u16) {
    if let Some(w) = vt(n).lock().ld.winsize { return w; }
    let (cols, rows) = crate::drivers::console::size();
    (rows as u16, cols as u16)
}
/// The screen has another size now: programs on the consoles look again.
pub fn resized() {
    for n in 0..NVT {
        let pg = { let mut v = vt(n).lock(); v.ld.winsize = None; v.fg };
        if pg > 1 { crate::proc::signal_group(pg, 28); }
    }
}
pub fn pixels(n: usize) -> (u16, u16) { vt(n).lock().ld.pixels }
pub fn set_pixels(n: usize, x: u16, y: u16) { vt(n).lock().ld.pixels = (x, y); }
pub fn set_winsize(n: usize, rows: u16, cols: u16) { vt(n).lock().ld.winsize = Some((rows, cols)); }

/// The VT that is session `sid`'s controlling terminal.
pub fn ctty_of(sid: u32) -> Option<usize> {
    if sid == 0 { return None; }
    (0..NVT).find(|&i| vt(i).lock().sid == sid)
}
/// open(2) of a VT: a session leader without a controlling terminal acquires it.
pub fn open(n: usize, noctty: bool) {
    let (sid, pid, pgid) = crate::proc::with_current(|p| (p.sid, p.pid, p.pgid));
    if noctty || sid != pid || ctty_of(sid).is_some() || crate::pty::ctty_of(sid).is_some() { return; }
    let mut v = vt(n).lock();
    // the previous session on this VT is gone when its leader no longer exists
    if v.sid != 0 && !crate::proc::exists(v.sid) { v.sid = 0; }
    if v.sid == 0 { v.sid = sid; v.fg = pgid; }
}
pub fn set_ctty(n: usize, sid: u32, pgid: u32) { let mut v = vt(n).lock(); v.sid = sid; v.fg = pgid; }
pub fn clear_ctty(n: usize) { vt(n).lock().sid = 0; }
/// The terminal of session `sid` and its foreground group.
pub fn of_session(sid: u32) -> Option<(usize, u32)> { (0..NVT).find_map(|i| { let v = vt(i).lock(); (v.sid == sid).then_some((i, v.fg)) }) }
pub fn sid_of(n: usize) -> u32 { let v = vt(n).lock(); if v.sid != 0 && crate::proc::exists(v.sid) { v.sid } else { 0 } }

pub fn write(n: usize, b: &[u8]) {
    let (opost, onlcr) = { let t = vt(n).lock(); (t.ld.t.oflag & OPOST != 0, t.ld.t.oflag & ONLCR != 0) };
    let crlf = opost && onlcr;
    crate::drivers::console::write_vt(n, b, !crlf);
    if n == 0 {
        for &c in b {
            if c == b'\n' && crlf { crate::drivers::serial::write_byte(b'\r'); }
            crate::drivers::serial::write_byte(c);
        }
    }
}

/// Keyboard input: goes to the VT on screen. Called from IRQ context.
pub fn input_byte(b: u8) { input_vt(active(), b) }

pub fn input_vt(n: usize, b: u8) {
    let mut echo = Vec::new();
    let (sig, pg) = { let mut v = vt(n).lock(); let s = v.ld.input(b, &mut echo); (s, v.fg) };
    crate::proc::tell(crate::proc::thing::TTY + n as u64);
    if !echo.is_empty() { write(n, &echo); }
    if sig != 0 && pg > 1 { crate::proc::signal_group(pg, sig); }
}

pub fn has_input(n: usize) -> bool { vt(n).lock().ld.has_input() }

/// Non-blocking read; None means "would block".
pub fn read(n: usize, buf: &mut [u8]) -> Option<usize> { vt(n).lock().ld.read(buf) }

/// Poll the serial port for input (headless use / automated testing).
pub fn poll_serial() {
    for _ in 0..16 { let Some(c) = crate::drivers::serial::read_byte() else { return }; input_vt(0, c); }
}
