//! Terminal control: raw mode, window size, key decoding, ANSI helpers.
use crate::sys;
use alloc::vec::Vec;

pub const MODE_CANON: u64 = 1;
pub const MODE_ECHO: u64 = 2;
pub const MODE_ISIG: u64 = 4;

/// struct termios (Linux TCGETS/TCSETS layout).
#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct Termios { pub iflag: u32, pub oflag: u32, pub cflag: u32, pub lflag: u32, pub line: u8, pub cc: [u8; 19] }
const ISIG: u32 = 0o1; const ICANON: u32 = 0o2; const ECHO: u32 = 0o10; const ECHOE: u32 = 0o20; const ECHOK: u32 = 0o40; const ECHOCTL: u32 = 0o1000; const ECHOKE: u32 = 0o4000; const IEXTEN: u32 = 0o100000;

pub fn tcgetattr(fd: i32) -> Option<Termios> { let mut t = Termios::default(); if sys::ioctl(fd, 0x5401, &mut t as *mut Termios as u64) < 0 { None } else { Some(t) } }
pub fn tcsetattr(fd: i32, t: &Termios) -> i64 { sys::ioctl(fd, 0x5402, t as *const Termios as u64) }

/// Compact mode word (MODE_CANON | MODE_ECHO | MODE_ISIG) derived from termios.
pub fn get_mode() -> u64 {
    let Some(t) = tcgetattr(0) else { return MODE_CANON | MODE_ECHO | MODE_ISIG };
    (if t.lflag & ICANON != 0 { MODE_CANON } else { 0 }) | (if t.lflag & ECHO != 0 { MODE_ECHO } else { 0 }) | (if t.lflag & ISIG != 0 { MODE_ISIG } else { 0 })
}
pub fn set_mode(m: u64) {
    let Some(mut t) = tcgetattr(0) else { return };
    t.lflag &= !(ICANON | ECHO | ISIG | ECHOE | ECHOK | ECHOCTL | ECHOKE | IEXTEN);
    if m & MODE_CANON != 0 { t.lflag |= ICANON | ECHOE | ECHOK | ECHOKE | IEXTEN; }
    if m & MODE_ECHO != 0 { t.lflag |= ECHO | ECHOCTL; }
    if m & MODE_ISIG != 0 { t.lflag |= ISIG; }
    t.cc[6] = 1; t.cc[5] = 0; // VMIN = 1, VTIME = 0
    tcsetattr(0, &t);
}
pub fn raw() -> u64 { let old = get_mode(); set_mode(0); old }
pub fn cooked() { set_mode(MODE_CANON | MODE_ECHO | MODE_ISIG); }
/// TIOCSPGRP takes a pointer to the process group (as on Linux)
/// (from the background too: SIGTTOU, which would stop us, is held back)
pub fn set_foreground(pgrp: i32) {
    let g = pgrp;
    let old = sys::sigblock(1 << (22 - 1));
    sys::ioctl(0, 0x5410, &g as *const i32 as u64);
    sys::sigmask(old);
}
pub fn size() -> (usize, usize) {
    let mut ws = [0u16; 4];
    if sys::ioctl(1, 0x5413, ws.as_mut_ptr() as u64) < 0 && sys::ioctl(0, 0x5413, ws.as_mut_ptr() as u64) < 0 { return (80, 25); }
    (ws[1] as usize, ws[0] as usize)
}

/// The size of the smallest terminal that shows our output, in raw mode. The
/// first virtual terminal is also on the serial port, and the kernel does not
/// know how large the terminal at the other end is: each of them is asked where
/// its cursor is after moving it as far as possible.
pub fn ask_size() -> (usize, usize) {
    let (mut cols, mut rows) = size();
    if cols == 0 || rows == 0 { (cols, rows) = (80, 25); }
    crate::print!("\x1b[999;999H\x1b[6n");
    crate::io::flush();
    let mut got: Vec<u8> = Vec::new();
    let mut t = [0u8; 64];
    // the kernel's own console answers at once, a serial terminal a little later
    while got.len() < 256 && sys::readable(0, 250) {
        let n = sys::read(0, &mut t);
        if n <= 0 { break; }
        got.extend_from_slice(&t[..n as usize]);
    }
    let text = alloc::string::String::from_utf8_lossy(&got);
    for a in text.split("\x1b[").skip(1) {
        let Some((r, c)) = a.split('R').next().and_then(|a| a.split_once(';')) else { continue };
        if let (Ok(r), Ok(c)) = (r.parse::<usize>(), c.parse::<usize>()) { if r >= 10 && c >= 40 { rows = rows.min(r); cols = cols.min(c); } }
    }
    (cols, rows)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Key { Char(char), Enter, Backspace, Delete, Tab, Esc, Up, Down, Left, Right, Home, End, PageUp, PageDown, Ctrl(u8), F(u8), Eof }

pub struct Keys { buf: Vec<u8> }
impl Keys {
    pub fn new() -> Self { Keys { buf: Vec::new() } }
    fn byte(&mut self) -> Option<u8> {
        if self.buf.is_empty() {
            let mut t = [0u8; 64];
            let n = sys::read(0, &mut t);
            if n <= 0 { return None; }
            self.buf.extend_from_slice(&t[..n as usize]);
        }
        Some(self.buf.remove(0))
    }
    /// Keys that arrived together with the last one (a paste).
    pub fn pending(&self) -> bool { !self.buf.is_empty() }
    /// Is the next waiting key an ASCII character?
    pub fn plain(&self) -> bool { self.buf.first().is_some_and(|b| (0x20..0x7f).contains(b)) }
    /// Forget what was typed so far (while the program was busy).
    pub fn flush(&mut self) { self.buf.clear(); sys::ioctl(0, 0x540B, 0); }
    /// Does the Escape go on? The rest of a function key may come later than its
    /// first byte: serial lines and networks deliver one byte at a time.
    fn peek_more(&self) -> bool { !self.buf.is_empty() || sys::readable(0, 60) }
    pub fn next(&mut self) -> Key {
        let Some(b) = self.byte() else { return Key::Eof };
        match b {
            b'\n' | b'\r' => Key::Enter,
            0x7f | 0x08 => Key::Backspace,
            b'\t' => Key::Tab,
            0x1b => {
                if !self.peek_more() { return Key::Esc; }
                let Some(c) = self.byte() else { return Key::Esc };
                if c == b'O' {
                    return match self.byte() { Some(b'P') => Key::F(1), Some(b'Q') => Key::F(2), Some(b'R') => Key::F(3), Some(b'S') => Key::F(4), Some(b'H') => Key::Home, Some(b'F') => Key::End, _ => Key::Esc };
                }
                if c != b'[' { return Key::Esc; }
                let mut num = 0u32;
                loop {
                    let Some(d) = self.byte() else { return Key::Esc };
                    match d {
                        b'0'..=b'9' => num = num * 10 + (d - b'0') as u32,
                        b'A' => return Key::Up, b'B' => return Key::Down,
                        b'C' => return Key::Right, b'D' => return Key::Left,
                        b'H' => return Key::Home, b'F' => return Key::End,
                        b'~' => return match num { 1 | 7 => Key::Home, 4 | 8 => Key::End, 3 => Key::Delete, 5 => Key::PageUp, 6 => Key::PageDown,
                            15 => Key::F(5), 17 => Key::F(6), 18 => Key::F(7), 19 => Key::F(8), 20 => Key::F(9), 21 => Key::F(10), _ => Key::Esc },
                        b';' | b'?' => {}
                        // not a key: a late answer of the terminal (see `ask_size`)
                        b'@'..=b'~' => return self.next(),
                        _ => return Key::Esc,
                    }
                }
            }
            0x01..=0x1a => Key::Ctrl(b + b'a' - 1),
            _ => {
                // UTF-8 decoding
                let len = if b & 0xE0 == 0xC0 { 2 } else if b & 0xF0 == 0xE0 { 3 } else if b & 0xF8 == 0xF0 { 4 } else { 1 };
                let mut v = alloc::vec![b];
                for _ in 1..len { if let Some(c) = self.byte() { v.push(c); } }
                Key::Char(core::str::from_utf8(&v).ok().and_then(|s| s.chars().next()).unwrap_or('?'))
            }
        }
    }
}

pub const RESET: &str = "\x1b[0m";
pub const BOLD: &str = "\x1b[1m";
pub fn goto(x: usize, y: usize) -> alloc::string::String { alloc::format!("\x1b[{};{}H", y + 1, x + 1) }
pub fn clear() { crate::print!("\x1b[2J\x1b[H"); crate::io::flush(); }
