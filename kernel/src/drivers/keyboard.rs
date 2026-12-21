//! PS/2 keyboard (i8042), scancode set 1, with US and IT layouts.
//! USB keyboards are handled natively by drivers::xhci, which feeds
//! translated set-1 scancodes into `handle_scancode`.
use crate::arch::cpu::{inb, outb};
use core::sync::atomic::{AtomicBool, AtomicU8, Ordering};

static SHIFT: AtomicBool = AtomicBool::new(false);
static CTRL: AtomicBool = AtomicBool::new(false);
static ALT: AtomicBool = AtomicBool::new(false);
static ALTGR: AtomicBool = AtomicBool::new(false);
static CAPS: AtomicBool = AtomicBool::new(false);
static E0: AtomicBool = AtomicBool::new(false);
static LAYOUT: AtomicU8 = AtomicU8::new(0); // 0 = us, 1 = it
pub static PRESENT: AtomicBool = AtomicBool::new(false);

pub fn set_layout(name: &str) -> bool {
    match name {
        "us" => { LAYOUT.store(0, Ordering::Relaxed); true }
        "it" => { LAYOUT.store(1, Ordering::Relaxed); true }
        _ => false,
    }
}
pub fn layout() -> &'static str { if LAYOUT.load(Ordering::Relaxed) == 1 { "it" } else { "us" } }

fn wait_write() -> bool { for _ in 0..100_000 { if unsafe { inb(0x64) } & 2 == 0 { return true; } } false }
fn wait_read() -> bool { for _ in 0..100_000 { if unsafe { inb(0x64) } & 1 != 0 { return true; } } false }

pub fn init() -> bool {
    unsafe {
        if inb(0x64) == 0xFF { return false; } // no controller (legacy-free machine)
        wait_write(); outb(0x64, 0xAD); // disable port 1
        wait_write(); outb(0x64, 0xA7); // disable port 2
        for _ in 0..32 { if inb(0x64) & 1 != 0 { inb(0x60); } else { break; } }
        wait_write(); outb(0x64, 0x20);
        let mut cfg = if wait_read() { inb(0x60) } else { 0x45 };
        cfg |= 1 | 0x40; // IRQ1 on, translation on
        cfg &= !0x10;    // clock on
        wait_write(); outb(0x64, 0x60);
        wait_write(); outb(0x60, cfg);
        wait_write(); outb(0x64, 0xAE); // enable port 1
        // reset LEDs / enable scanning
        wait_write(); outb(0x60, 0xF4);
        if wait_read() { inb(0x60); }
    }
    PRESENT.store(true, Ordering::Relaxed);
    true
}

fn set_leds() {
    if !PRESENT.load(Ordering::Relaxed) { return; }
    let v = if CAPS.load(Ordering::Relaxed) { 4 } else { 0 };
    unsafe {
        if wait_write() { outb(0x60, 0xED); }
        if wait_write() { outb(0x60, v); }
    }
}

pub fn irq() {
    // the controller multiplexes both ports: bit 5 of the status says "aux"
    let st = unsafe { inb(0x64) };
    if st & 1 == 0 { return; }
    let b = unsafe { inb(0x60) };
    if st & 0x20 != 0 { mouse_byte(b); } else { handle_scancode(b); }
}

pub static MOUSE: AtomicBool = AtomicBool::new(false);
static MPKT: spin::Mutex<([u8; 4], usize)> = spin::Mutex::new(([0; 4], 0));
static MWHEEL: AtomicBool = AtomicBool::new(false);

fn mouse_byte(b: u8) {
    let mut g = MPKT.lock();
    let (ref mut p, ref mut n) = *g;
    if *n == 0 && b & 0x08 == 0 { return; } // resync: bit 3 is always set in byte 0
    p[*n] = b; *n += 1;
    let len = if MWHEEL.load(Ordering::Relaxed) { 4 } else { 3 };
    if *n < len { return; }
    *n = 0;
    if p[0] & 0xC0 != 0 { return; } // overflow
    let dx = p[1] as i32 - if p[0] & 0x10 != 0 { 256 } else { 0 };
    let dy = p[2] as i32 - if p[0] & 0x20 != 0 { 256 } else { 0 };
    let wheel = if len == 4 { -((p[3] as i8 as i32) << 28 >> 28) } else { 0 };
    let btn = p[0] & 7;
    drop(g);
    crate::drivers::input::mouse(dx, -dy, wheel, btn);
}

fn aux_cmd(c: u8) -> Option<u8> {
    unsafe {
        if !wait_write() { return None; }
        outb(0x64, 0xD4);
        if !wait_write() { return None; }
        outb(0x60, c);
        if wait_read() { Some(inb(0x60)) } else { None }
    }
}

/// Enable the PS/2 aux port (mouse / touchpad in PS/2 emulation) with the
/// IntelliMouse wheel extension when available.
pub fn init_mouse() -> bool {
    if !PRESENT.load(Ordering::Relaxed) || crate::cmdline_arg("nomouse").is_some() { return false; }
    unsafe {
        wait_write(); outb(0x64, 0xA8); // enable port 2
        wait_write(); outb(0x64, 0x20);
        let cfg = if wait_read() { inb(0x60) } else { return false };
        if cfg & 0x20 != 0 && { wait_write(); outb(0x64, 0x20); wait_read() && inb(0x60) & 0x20 != 0 } { return false; } // no aux clock
        if aux_cmd(0xF6) != Some(0xFA) { return false; }
        // IntelliMouse knock: sample rates 200, 100, 80 then read the ID
        for r in [200u8, 100, 80] { aux_cmd(0xF3); aux_cmd(r); }
        aux_cmd(0xF2);
        let id = if wait_read() { inb(0x60) } else { 0 };
        MWHEEL.store(id == 3, Ordering::Relaxed);
        aux_cmd(0xF3); aux_cmd(100);
        if aux_cmd(0xF4) != Some(0xFA) { return false; }
        wait_write(); outb(0x64, 0x20);
        let cfg = if wait_read() { inb(0x60) } else { 0x47 };
        wait_write(); outb(0x64, 0x60);
        wait_write(); outb(0x60, (cfg | 2) & !0x20); // IRQ12 on, aux clock on
    }
    MOUSE.store(true, Ordering::Relaxed);
    true
}

fn emit(s: &[u8]) {
    if super::console::KBD_TO_COMPOSITOR.load(Ordering::Relaxed) { return; }
    for &b in s { crate::tty::input_byte(b); }
}

static RAW: spin::Mutex<alloc::collections::VecDeque<u8>> = spin::Mutex::new(alloc::collections::VecDeque::new());
static RAW_OPEN: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
pub fn raw_open() { RAW_OPEN.fetch_add(1, Ordering::Relaxed); }
pub fn raw_close() { if RAW_OPEN.fetch_sub(1, Ordering::Relaxed) == 1 { RAW.lock().clear(); } }
pub fn raw_available() -> bool { !RAW.lock().is_empty() }
pub fn raw_read(buf: &mut [u8]) -> usize {
    let mut q = RAW.lock();
    let n = buf.len().min(q.len());
    for (i, b) in q.drain(..n).enumerate() { buf[i] = b; }
    n
}

pub fn handle_scancode(sc: u8) {
    crate::drivers::input::scancode(sc);
    let grabbed = crate::drivers::input::kbd_grabbed();
    let mut raw_owner = false;
    if !grabbed && RAW_OPEN.load(Ordering::Relaxed) > 0 {
        let mut q = RAW.lock();
        if q.len() < 4096 { q.push_back(sc); }
        // a full-screen program owns the keyboard: keep keys out of the tty
        raw_owner = crate::drivers::console::graphics();
    }
    // modifiers are tracked even while a compositor reads the keyboard, so
    // Ctrl+Alt+F<n> always switches virtual terminals
    if sc == 0xE0 { E0.store(true, Ordering::Relaxed); return; }
    let ext = E0.swap(false, Ordering::Relaxed);
    let release = sc & 0x80 != 0;
    let code = sc & 0x7F;
    match (ext, code) {
        (_, 0x2A) | (_, 0x36) => { SHIFT.store(!release, Ordering::Relaxed); return; }
        (_, 0x1D) => { CTRL.store(!release, Ordering::Relaxed); return; }
        (false, 0x38) => { ALT.store(!release, Ordering::Relaxed); return; }
        (true, 0x38) => { ALTGR.store(!release, Ordering::Relaxed); return; }
        _ => {}
    }
    if release { return; }
    if !ext && (0x3B..=0x40).contains(&code) && ALT.load(Ordering::Relaxed)
        && (CTRL.load(Ordering::Relaxed) || !crate::drivers::console::graphics()) {
        crate::drivers::console::switch_vt((code - 0x3B) as usize);
        return;
    }
    if grabbed || raw_owner { return; }
    if !ext && code == 0x3A { CAPS.fetch_xor(true, Ordering::Relaxed); set_leds(); return; }
    if ext {
        match code {
            0x48 => emit(b"\x1b[A"), 0x50 => emit(b"\x1b[B"),
            0x4D => emit(b"\x1b[C"), 0x4B => emit(b"\x1b[D"),
            0x47 => emit(b"\x1b[H"), 0x4F => emit(b"\x1b[F"),
            0x53 => emit(b"\x1b[3~"), 0x52 => emit(b"\x1b[2~"),
            0x49 => emit(b"\x1b[5~"), 0x51 => emit(b"\x1b[6~"),
            0x1C => emit(b"\r"), 0x35 => emit(b"/"),
            _ => {}
        }
        return;
    }
    match code {
        0x01 => { emit(b"\x1b"); return; }
        0x0E => { emit(b"\x7f"); return; }
        0x0F => { emit(b"\t"); return; }
        0x1C => { emit(b"\r"); return; }
        0x39 => { emit(b" "); return; }
        0x3B..=0x44 => { // F1-F10
            const F: [&[u8]; 10] = [b"\x1bOP", b"\x1bOQ", b"\x1bOR", b"\x1bOS", b"\x1b[15~", b"\x1b[17~", b"\x1b[18~", b"\x1b[19~", b"\x1b[20~", b"\x1b[21~"];
            emit(F[(code - 0x3B) as usize]); return;
        }
        _ => {}
    }
    let shift = SHIFT.load(Ordering::Relaxed);
    let altgr = ALTGR.load(Ordering::Relaxed) || (ALT.load(Ordering::Relaxed) && CTRL.load(Ordering::Relaxed));
    let s = if LAYOUT.load(Ordering::Relaxed) == 1 { map_it(code, shift, altgr) } else { map_us(code, shift) };
    let Some(s) = s else { return };
    let mut bytes = [0u8; 4];
    let mut st: &[u8] = s.as_bytes();
    if st.len() == 1 && st[0].is_ascii_alphabetic() {
        let mut c = st[0];
        if CAPS.load(Ordering::Relaxed) { c = if c.is_ascii_lowercase() { c.to_ascii_uppercase() } else { c.to_ascii_lowercase() }; }
        if CTRL.load(Ordering::Relaxed) && !altgr { c = c.to_ascii_lowercase() & 0x1F; }
        bytes[0] = c;
        st = &bytes[..1];
    }
    if ALT.load(Ordering::Relaxed) && !altgr && st.len() == 1 { emit(b"\x1b"); }
    emit(st);
}

fn pick(shift: bool, a: &'static str, b: &'static str) -> Option<&'static str> { Some(if shift { b } else { a }) }

fn letters(code: u8, shift: bool) -> Option<&'static str> {
    const ROW1: [&str; 10] = ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"];
    const ROW1S: [&str; 10] = ["Q", "W", "E", "R", "T", "Y", "U", "I", "O", "P"];
    const ROW2: [&str; 9] = ["a", "s", "d", "f", "g", "h", "j", "k", "l"];
    const ROW2S: [&str; 9] = ["A", "S", "D", "F", "G", "H", "J", "K", "L"];
    const ROW3: [&str; 7] = ["z", "x", "c", "v", "b", "n", "m"];
    const ROW3S: [&str; 7] = ["Z", "X", "C", "V", "B", "N", "M"];
    match code {
        0x10..=0x19 => Some(if shift { ROW1S } else { ROW1 }[(code - 0x10) as usize]),
        0x1E..=0x26 => Some(if shift { ROW2S } else { ROW2 }[(code - 0x1E) as usize]),
        0x2C..=0x32 => Some(if shift { ROW3S } else { ROW3 }[(code - 0x2C) as usize]),
        0x47..=0x53 => {
            const KP: [&str; 13] = ["7", "8", "9", "-", "4", "5", "6", "+", "1", "2", "3", "0", "."];
            Some(KP[(code - 0x47) as usize])
        }
        0x37 => Some("*"),
        _ => None,
    }
}

fn map_us(code: u8, shift: bool) -> Option<&'static str> {
    const NUM: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    const NUMS: [&str; 10] = ["!", "@", "#", "$", "%", "^", "&", "*", "(", ")"];
    match code {
        0x02..=0x0B => Some(if shift { NUMS } else { NUM }[(code - 2) as usize]),
        0x0C => pick(shift, "-", "_"), 0x0D => pick(shift, "=", "+"),
        0x1A => pick(shift, "[", "{"), 0x1B => pick(shift, "]", "}"),
        0x27 => pick(shift, ";", ":"), 0x28 => pick(shift, "'", "\""),
        0x29 => pick(shift, "`", "~"), 0x2B => pick(shift, "\\", "|"),
        0x33 => pick(shift, ",", "<"), 0x34 => pick(shift, ".", ">"),
        0x35 => pick(shift, "/", "?"), 0x56 => pick(shift, "\\", "|"),
        _ => letters(code, shift),
    }
}

fn map_it(code: u8, shift: bool, altgr: bool) -> Option<&'static str> {
    const NUM: [&str; 10] = ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"];
    const NUMS: [&str; 10] = ["!", "\"", "£", "$", "%", "&", "/", "(", ")", "="];
    if altgr {
        return match code {
            0x12 => Some("€"),
            0x1A => pick(shift, "[", "{"), 0x1B => pick(shift, "]", "}"),
            0x27 => Some("@"), 0x28 => Some("#"),
            0x0C => Some("`"), 0x0D => Some("~"),
            _ => None,
        };
    }
    match code {
        0x02..=0x0B => Some(if shift { NUMS } else { NUM }[(code - 2) as usize]),
        0x0C => pick(shift, "'", "?"), 0x0D => pick(shift, "ì", "^"),
        0x1A => pick(shift, "è", "é"), 0x1B => pick(shift, "+", "*"),
        0x27 => pick(shift, "ò", "ç"), 0x28 => pick(shift, "à", "°"),
        0x29 => pick(shift, "\\", "|"), 0x2B => pick(shift, "ù", "§"),
        0x33 => pick(shift, ",", ";"), 0x34 => pick(shift, ".", ":"),
        0x35 => pick(shift, "-", "_"), 0x56 => pick(shift, "<", ">"),
        _ => letters(code, shift),
    }
}
