//! The system console TTY with a Linux-compatible termios line discipline
//! (canonical/raw, echo, ICRNL/ONLCR, VMIN, signal characters), keyboard and
//! serial input.
use alloc::collections::VecDeque;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU32, Ordering};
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

struct Tty {
    t: Termios,
    line: Vec<u8>,
    ready: VecDeque<u8>,
    eof: usize,
    winsize: Option<(u16, u16)>,
}

static TTY: Mutex<Tty> = Mutex::new(Tty { t: Termios::default(), line: Vec::new(), ready: VecDeque::new(), eof: 0, winsize: None });
static FG_PGRP: AtomicU32 = AtomicU32::new(0);

pub fn set_fg(pgrp: u32) { FG_PGRP.store(pgrp, Ordering::Relaxed); }
pub fn fg() -> u32 { FG_PGRP.load(Ordering::Relaxed) }

pub fn termios() -> Termios { TTY.lock().t }
pub fn set_termios(n: Termios, flush: bool) {
    let mut t = TTY.lock();
    // switching from canonical to raw: hand the partial line over
    if t.t.lflag & ICANON != 0 && n.lflag & ICANON == 0 {
        let l = core::mem::take(&mut t.line);
        t.ready.extend(l);
    }
    if flush { t.ready.clear(); t.line.clear(); }
    t.t = n;
}
pub fn flush_input() { let mut t = TTY.lock(); t.ready.clear(); t.line.clear(); }
pub fn available() -> usize { TTY.lock().ready.len() }

pub fn winsize() -> (u16, u16) {
    if let Some(w) = TTY.lock().winsize { return w; }
    let (cols, rows) = crate::drivers::console::size();
    (rows as u16, cols as u16)
}
pub fn set_winsize(rows: u16, cols: u16) { TTY.lock().winsize = Some((rows, cols)); }

pub fn write(b: &[u8]) {
    let (opost, onlcr) = { let t = TTY.lock(); (t.t.oflag & OPOST != 0, t.t.oflag & ONLCR != 0) };
    let crlf = opost && onlcr;
    crate::drivers::console::set_lf_only(!crlf);
    crate::drivers::console::write_bytes(b);
    for &c in b {
        if c == b'\n' && crlf { crate::drivers::serial::write_byte(b'\r'); }
        crate::drivers::serial::write_byte(c);
    }
}

fn echo(b: &[u8]) { write(b); }

/// Called from IRQ context (keyboard / serial poll).
pub fn input_byte(mut b: u8) {
    let mut sig = 0u32;
    {
        let mut t = TTY.lock();
        let tc = t.t;
        if b == b'\r' {
            if tc.iflag & IGNCR != 0 { return; }
            if tc.iflag & ICRNL != 0 { b = b'\n'; }
        } else if b == b'\n' && tc.iflag & INLCR != 0 { b = b'\r'; }
        let echo_on = tc.lflag & ECHO != 0;
        if tc.lflag & ISIG != 0 && b != 0 && (b == tc.cc[VINTR] || b == tc.cc[VQUIT] || b == tc.cc[VSUSP]) {
            t.line.clear();
            t.ready.clear();
            sig = if b == tc.cc[VINTR] { 2 } else if b == tc.cc[VQUIT] { 3 } else { 20 };
            if echo_on {
                drop(t);
                echo(match sig { 2 => b"^C\n", 3 => b"^\\\n", _ => b"^Z\n" });
            }
        } else if tc.lflag & ICANON == 0 {
            t.ready.push_back(b);
            if echo_on { drop(t); echo(&[b]); }
        } else {
            match b {
                b'\n' => {
                    let mut l = core::mem::take(&mut t.line);
                    l.push(b'\n');
                    t.ready.extend(l);
                    if echo_on || tc.lflag & ECHONL != 0 { drop(t); echo(b"\n"); }
                }
                c if c == tc.cc[VERASE] || c == 0x08 => {
                    if !t.line.is_empty() {
                        while let Some(c) = t.line.pop() { if c & 0xC0 != 0x80 { break; } }
                        if echo_on { drop(t); echo(b"\x08 \x08"); }
                    }
                }
                c if c == tc.cc[VKILL] => {
                    let n = t.line.iter().filter(|&&c| c & 0xC0 != 0x80).count();
                    t.line.clear();
                    if echo_on { drop(t); for _ in 0..n { echo(b"\x08 \x08"); } }
                }
                c if c == tc.cc[VWERASE] => {
                    let mut n = 0;
                    while t.line.last() == Some(&b' ') { t.line.pop(); n += 1; }
                    while let Some(&c) = t.line.last() { if c == b' ' { break; } t.line.pop(); if c & 0xC0 != 0x80 { n += 1; } }
                    if echo_on { drop(t); for _ in 0..n { echo(b"\x08 \x08"); } }
                }
                c if c == tc.cc[VEOF] => {
                    if t.line.is_empty() { t.eof += 1; } else { let l = core::mem::take(&mut t.line); t.ready.extend(l); }
                }
                0x1B => { t.line.push(b); } // keep escape sequences out of echo
                _ => {
                    t.line.push(b);
                    if echo_on && b >= 0x20 { drop(t); echo(&[b]); }
                }
            }
        }
    }
    if sig != 0 {
        let pg = fg();
        if pg > 1 { crate::proc::signal_group(pg, sig); }
    }
}

pub fn has_input() -> bool {
    let t = TTY.lock();
    !t.ready.is_empty() || t.eof > 0 || (t.t.lflag & ICANON == 0 && t.t.cc[VMIN] == 0)
}

/// Non-blocking read; None means "would block".
pub fn read(buf: &mut [u8]) -> Option<usize> {
    let mut t = TTY.lock();
    let canon = t.t.lflag & ICANON != 0;
    if t.ready.is_empty() {
        if t.eof > 0 { t.eof -= 1; return Some(0); }
        if !canon && t.t.cc[VMIN] == 0 { return Some(0); }
        return None;
    }
    let mut n = 0;
    while n < buf.len() {
        let Some(c) = t.ready.pop_front() else { break };
        buf[n] = c;
        n += 1;
        if canon && c == b'\n' { break; }
    }
    Some(n)
}

/// Poll the serial port for input (headless use / automated testing).
pub fn poll_serial() {
    if !crate::drivers::serial::present() { return; }
    unsafe {
        for _ in 0..16 {
            if crate::arch::cpu::inb(0x3F8 + 5) & 1 == 0 { break; }
            let c = crate::arch::cpu::inb(0x3F8);
            input_byte(c);
        }
    }
}
