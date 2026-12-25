//! Buffered stdout/stderr, line readers.
use crate::sys;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::{self, Write};
use core::sync::atomic::{AtomicI64, Ordering};
use spin::Mutex;

struct Out { buf: Vec<u8>, tty: Option<bool> }
static STDOUT: Mutex<Out> = Mutex::new(Out { buf: Vec::new(), tty: None });

/// Error of the last failed write to standard output (0: none).
static OUT_ERROR: AtomicI64 = AtomicI64::new(0);

/// A failed write to standard output, reported once. A reader that went away
/// (`... | head`) is not an error, nor is having no standard output at all.
pub fn output_error() -> Option<i64> {
    match OUT_ERROR.swap(0, Ordering::Relaxed) { 0 | -32 | -9 => None, e => Some(e) }
}

pub fn write_all(fd: i32, mut b: &[u8]) -> bool {
    while !b.is_empty() {
        let n = sys::write(fd, b);
        if n == -4 { continue; } // a signal came first
        if n <= 0 { if fd == 1 { OUT_ERROR.store(n, Ordering::Relaxed); } return false; }
        b = &b[n as usize..];
    }
    true
}

pub fn is_tty(fd: i32) -> bool { crate::term::tcgetattr(fd).is_some() }

pub fn flush() {
    let mut o = STDOUT.lock();
    if !o.buf.is_empty() { let b = core::mem::take(&mut o.buf); write_all(1, &b); }
}

/// A byte that is no text of its own (printf '\377'), as a character of the last
/// private plane: strings here are UTF-8. `push` turns it back into the byte.
pub fn raw(b: u8) -> char { if b < 0x80 { b as char } else { char::from_u32(0x10fe00 + b as u32).unwrap_or('?') } }

/// The bytes of a string, with those `raw` made
pub fn push(out: &mut Vec<u8>, s: &str) {
    if !s.as_bytes().contains(&0xf4) { out.extend_from_slice(s.as_bytes()); return; }
    for c in s.chars() { let v = c as u32; if (0x10fe80..=0x10feff).contains(&v) { out.push(v as u8); } else { let mut b = [0u8; 4]; out.extend_from_slice(c.encode_utf8(&mut b).as_bytes()); } }
}

pub struct Stdout;
impl Write for Stdout {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let mut o = STDOUT.lock();
        if o.tty.is_none() { o.tty = Some(is_tty(1)); }
        push(&mut o.buf, s);
        if o.buf.len() > 8192 || (o.tty == Some(true) && s.contains('\n')) {
            let b = core::mem::take(&mut o.buf);
            drop(o);
            write_all(1, &b);
        }
        Ok(())
    }
}

pub struct Stderr;
impl Write for Stderr {
    fn write_str(&mut self, s: &str) -> fmt::Result { flush(); let mut b = Vec::new(); push(&mut b, s); write_all(2, &b); Ok(()) }
}

pub fn _print(a: fmt::Arguments) { let _ = Stdout.write_fmt(a); }
pub fn _eprint(a: fmt::Arguments) { let _ = Stderr.write_fmt(a); }

#[macro_export] macro_rules! print { ($($t:tt)*) => { $crate::io::_print(format_args!($($t)*)) } }
#[macro_export] macro_rules! println { () => { $crate::print!("\n") }; ($($t:tt)*) => { $crate::io::_print(format_args!("{}\n", format_args!($($t)*))) } }
#[macro_export] macro_rules! eprint { ($($t:tt)*) => { $crate::io::_eprint(format_args!($($t)*)) } }
#[macro_export] macro_rules! eprintln { () => { $crate::eprint!("\n") }; ($($t:tt)*) => { $crate::io::_eprint(format_args!("{}\n", format_args!($($t)*))) } }

/// Buffered reader over a file descriptor.
pub struct Reader { fd: i32, buf: Vec<u8>, pos: usize, eof: bool }

impl Reader {
    pub fn new(fd: i32) -> Self { Reader { fd, buf: Vec::new(), pos: 0, eof: false } }
    fn fill(&mut self) -> bool {
        if self.eof { return false; }
        self.buf.drain(..self.pos);
        self.pos = 0;
        // (a long line: larger pieces)
        let have = self.buf.len();
        self.buf.resize(have + 4096.max(have.min(1 << 20)), 0);
        let n = sys::read(self.fd, &mut self.buf[have..]);
        self.buf.truncate(have + n.max(0) as usize);
        if n <= 0 { self.eof = true; return false; }
        true
    }
    /// Next line without the trailing newline; None at EOF.
    pub fn read_line(&mut self) -> Option<String> {
        let mut seen = 0; // no line end in this much of it
        loop {
            if let Some(i) = self.buf[self.pos + seen..].iter().position(|&c| c == b'\n').map(|i| i + seen) {
                let line = String::from_utf8_lossy(&self.buf[self.pos..self.pos + i]).into_owned();
                self.pos += i + 1;
                return Some(line);
            }
            seen = self.buf.len() - self.pos;
            if !self.fill() {
                if self.pos < self.buf.len() {
                    let line = String::from_utf8_lossy(&self.buf[self.pos..]).into_owned();
                    self.pos = self.buf.len();
                    return Some(line);
                }
                return None;
            }
        }
    }
    pub fn read_all(&mut self) -> Vec<u8> {
        while self.fill() {}
        let v = self.buf[self.pos..].to_vec();
        self.pos = self.buf.len();
        v
    }
}

/// Read one line from the terminal (canonical mode).
pub fn read_line_stdin() -> Option<String> {
    let mut line = Vec::new();
    let mut b = [0u8; 1];
    loop {
        let n = sys::read(0, &mut b);
        if n <= 0 { return if line.is_empty() { None } else { Some(String::from_utf8_lossy(&line).into_owned()) }; }
        if b[0] == b'\n' { break; }
        line.push(b[0]);
    }
    Some(String::from_utf8_lossy(&line).into_owned())
}
