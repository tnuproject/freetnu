//! Linux-compatible evdev devices: /dev/input/event0 (keyboard) and
//! /dev/input/event1 (mouse). Every keyboard (i8042, USB HID) and every
//! pointer (PS/2 aux, USB HID boot mouse) feeds these, so X11 (xf86-input-evdev
//! or libinput), SDL and friends work unmodified.
use alloc::collections::VecDeque;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use spin::Mutex;

pub const EV_SYN: u16 = 0; pub const EV_KEY: u16 = 1; pub const EV_REL: u16 = 2; pub const EV_MSC: u16 = 4; pub const EV_REP: u16 = 0x14;
pub const BTN_LEFT: u16 = 0x110; pub const BTN_RIGHT: u16 = 0x111; pub const BTN_MIDDLE: u16 = 0x112;
pub const KBD: usize = 0; pub const MOUSE: usize = 1;

struct Dev { q: VecDeque<[u8; 24]>, down: [u64; 4] }
static DEVS: [Mutex<Dev>; 2] = [Mutex::new(Dev { q: VecDeque::new(), down: [0; 4] }), Mutex::new(Dev { q: VecDeque::new(), down: [0; 4] })];
static OPEN: [AtomicUsize; 2] = [AtomicUsize::new(0), AtomicUsize::new(0)];
static E0: AtomicBool = AtomicBool::new(false);
static MOUSE_BTNS: Mutex<u8> = Mutex::new(0);

pub fn open(d: usize) { OPEN[d & 1].fetch_add(1, Ordering::Relaxed); }
pub fn close(d: usize) { if OPEN[d & 1].fetch_sub(1, Ordering::Relaxed) == 1 { DEVS[d & 1].lock().q.clear(); } }
/// A program reads the keyboard through evdev (X server): keep keys out of the tty
/// while the console is in graphics mode.
pub fn kbd_grabbed() -> bool { OPEN[KBD].load(Ordering::Relaxed) > 0 && crate::drivers::console::graphics() }

fn push(d: usize, typ: u16, code: u16, value: i32) {
    if OPEN[d].load(Ordering::Relaxed) == 0 { return; }
    let us = crate::arch::pit::uptime_us();
    let mut e = [0u8; 24];
    e[0..8].copy_from_slice(&((us / 1_000_000) as i64).to_le_bytes());
    e[8..16].copy_from_slice(&((us % 1_000_000) as i64).to_le_bytes());
    e[16..18].copy_from_slice(&typ.to_le_bytes());
    e[18..20].copy_from_slice(&code.to_le_bytes());
    e[20..24].copy_from_slice(&value.to_le_bytes());
    let mut g = DEVS[d].lock();
    if g.q.len() >= 2048 { g.q.drain(..512); }
    g.q.push_back(e);
}
fn syn(d: usize) { push(d, EV_SYN, 0, 0); }

/// Linux keycode for a set-1 scancode (with or without the E0 prefix).
fn keycode(ext: bool, code: u8) -> u16 {
    if !ext { return code as u16; }
    match code {
        0x1C => 96, 0x1D => 97, 0x35 => 98, 0x37 => 99, 0x38 => 100, 0x47 => 102, 0x48 => 103, 0x49 => 104,
        0x4B => 105, 0x4D => 106, 0x4F => 107, 0x50 => 108, 0x51 => 109, 0x52 => 110, 0x53 => 111,
        0x5B => 125, 0x5C => 126, 0x5D => 127, 0x20 => 113, 0x2E => 114, 0x30 => 115, 0x5E => 116,
        _ => 0,
    }
}

/// Called for every set-1 byte from any keyboard.
pub fn scancode(sc: u8) {
    if sc == 0xE0 { E0.store(true, Ordering::Relaxed); return; }
    let ext = E0.swap(false, Ordering::Relaxed);
    if sc == 0xE1 || (ext && (sc & 0x7F) == 0x2A) { return; } // fake shifts
    let k = keycode(ext, sc & 0x7F);
    if k == 0 || k >= 256 { return; }
    let release = sc & 0x80 != 0;
    let value = {
        let mut g = DEVS[KBD].lock();
        let (w, b) = (k as usize / 64, 1u64 << (k % 64));
        let was = g.down[w] & b != 0;
        if release { g.down[w] &= !b; 0 } else { g.down[w] |= b; if was { 2 } else { 1 } }
    };
    push(KBD, EV_MSC, 4, sc as i32 & 0x7F);
    push(KBD, EV_KEY, k, value);
    syn(KBD);
}

/// Relative pointer motion (dy positive = down) with button state bits 0..2 = L, R, M.
pub fn mouse(dx: i32, dy: i32, wheel: i32, buttons: u8) {
    let old = core::mem::replace(&mut *MOUSE_BTNS.lock(), buttons);
    for (i, b) in [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE].iter().enumerate() {
        if (old ^ buttons) & (1 << i) != 0 { push(MOUSE, EV_KEY, *b, (buttons >> i & 1) as i32); }
    }
    if dx != 0 { push(MOUSE, EV_REL, 0, dx); }
    if dy != 0 { push(MOUSE, EV_REL, 1, dy); }
    if wheel != 0 { push(MOUSE, EV_REL, 8, wheel); }
    syn(MOUSE);
}

pub fn available(d: usize) -> bool { !DEVS[d & 1].lock().q.is_empty() }

pub fn read(d: usize, buf: &mut [u8]) -> usize {
    let mut g = DEVS[d & 1].lock();
    let n = (buf.len() / 24).min(g.q.len());
    for i in 0..n { let e = g.q.pop_front().unwrap(); buf[i * 24..i * 24 + 24].copy_from_slice(&e); }
    n * 24
}

fn set_bits(out: &mut [u8], bits: impl Iterator<Item = usize>) { for b in bits { if b / 8 < out.len() { out[b / 8] |= 1 << (b % 8); } } }

/// EVIOC* ioctls. Returns Some(bytes to copy out, return value) or None for ENOTTY.
pub fn ioctl(d: usize, req: u64) -> Option<(alloc::vec::Vec<u8>, i64)> {
    if (req >> 8) & 0xFF != 0x45 { return None; }
    let nr = (req & 0xFF) as usize;
    let size = ((req >> 16) & 0x3FFF) as usize;
    let mut out = alloc::vec![0u8; size];
    let name: &[u8] = if d == KBD { b"AT Translated Set 2 keyboard" } else { b"ImPS/2 Generic Wheel Mouse" };
    let str_out = |s: &[u8], out: &mut alloc::vec::Vec<u8>| { let k = s.len().min(out.len().saturating_sub(1)); out[..k].copy_from_slice(&s[..k]); (k + 1) as i64 };
    let r = match nr {
        0x01 => { out[..4.min(size)].copy_from_slice(&0x010001i32.to_le_bytes()[..4.min(size)]); 0 } // EVIOCGVERSION
        0x02 => { let id: [u16; 4] = [0x11, 1, if d == KBD { 1 } else { 2 }, 0xab41]; for (i, v) in id.iter().enumerate() { if i * 2 + 2 <= size { out[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes()); } } 0 }
        0x03 => { if size >= 8 { out[..4].copy_from_slice(&250u32.to_le_bytes()); out[4..8].copy_from_slice(&33u32.to_le_bytes()); } 0 } // EVIOCGREP
        0x06 => str_out(name, &mut out),
        0x07 => str_out(if d == KBD { b"isa0060/serio0/input0" } else { b"isa0060/serio1/input0" }, &mut out),
        0x08 => return Some((out, -2)), // EVIOCGUNIQ: none
        0x09 => size as i64,            // EVIOCGPROP: no properties
        0x18 => { // EVIOCGKEY: current key state
            let g = DEVS[d & 1].lock();
            for i in 0..size.min(32) { out[i] = (g.down[i / 8] >> ((i % 8) * 8)) as u8; }
            size as i64
        }
        0x19 | 0x1a | 0x1b => size as i64, // LED, SND, SW state
        0x20 => { set_bits(&mut out, if d == KBD { [0usize, 1, 4, 0x14].iter().copied() } else { [0usize, 1, 2, 4].iter().copied() }); size as i64 }
        0x21 => { if d == KBD { set_bits(&mut out, 1..128usize); } else { set_bits(&mut out, [0x110usize, 0x111, 0x112].iter().copied()); } size as i64 }
        0x22 => { if d == MOUSE { set_bits(&mut out, [0usize, 1, 8].iter().copied()); } size as i64 }
        0x24 => { set_bits(&mut out, [4usize].iter().copied()); size as i64 } // EV_MSC: MSC_SCAN
        0x20..=0x3f => size as i64,      // other EVIOCGBIT: nothing
        0x90 | 0x91 | 0xa0 | 0x03..=0x05 => 0, // EVIOCGRAB, EVIOCREVOKE, EVIOCSCLOCKID, EVIOCSREP, keycodes
        0x40..=0x7f => return Some((out, -22)), // EVIOCGABS: no absolute axes
        _ => return None,
    };
    Some((out, r))
}
