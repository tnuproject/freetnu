//! What the reports of HID keyboards, pointers and media keys mean, whichever
//! way they come: USB (xhci.rs) or a program (uhid.rs: Bluetooth).
use super::touchpad::{self, Field, Kind};
use crate::arch::pit;
use crate::drivers::keyboard;
use alloc::vec::Vec;

/// One device: the fields of its reports, and the keys that are down
pub(super) struct Hid { pub(super) fields: Vec<Field>, prev: [u8; 8], repeat_code: u16, repeat_at: u64, media: u16 }

impl Hid {
    pub(super) fn new(fields: Vec<Field>) -> Hid { Hid { fields, prev: [0; 8], repeat_code: 0, repeat_at: 0, media: 0 } }
    /// a report as the descriptor lays it out
    pub(super) fn report(&mut self, r: &[u8]) { hid_report(self, r) }
    /// a report of the keyboards' boot protocol
    pub(super) fn boot(&mut self, r: [u8; 8]) { process_report(self, r) }
    /// a key held down types again
    pub(super) fn repeat(&mut self) {
        let now = pit::uptime_ms();
        if self.repeat_code != 0 && now >= self.repeat_at { feed(self.repeat_code, false); self.repeat_at = now + 33; }
    }
    /// the device is gone: nothing stays pressed
    pub(super) fn release(&mut self) {
        process_report(self, [0; 8]);
        if self.has(9, 1) && !self.absolute() { super::input::mouse(0, 0, 0, 0); }
        if self.media != 0 { feed(core::mem::take(&mut self.media), true); }
    }
    fn has(&self, page: u16, usage: u16) -> bool { self.fields.iter().any(|f| f.kind == Kind::Input && f.page == page && f.usage == usage && f.variable && f.top.0 != 0x0D) }
    pub(super) fn absolute(&self) -> bool { self.fields.iter().any(|f| f.kind == Kind::Input && (f.page, f.usage) == (1, 0x30) && !f.relative && !matches!(f.top, (0x0D, _) | (1, 4) | (1, 5))) && self.has(9, 1) }
}

fn usage_to_set1(u: u8) -> u16 {
    const LETTERS: [u8; 26] = [0x1E, 0x30, 0x2E, 0x20, 0x12, 0x21, 0x22, 0x23, 0x17, 0x24, 0x25, 0x26, 0x32, 0x31, 0x18, 0x19, 0x10, 0x13, 0x1F, 0x14, 0x16, 0x2F, 0x11, 0x2D, 0x15, 0x2C];
    match u {
        0x04..=0x1D => LETTERS[(u - 4) as usize] as u16,
        0x1E..=0x27 => (u - 0x1E + 2) as u16,
        0x28 => 0x1C, 0x29 => 0x01, 0x2A => 0x0E, 0x2B => 0x0F, 0x2C => 0x39, 0x2D => 0x0C, 0x2E => 0x0D,
        0x2F => 0x1A, 0x30 => 0x1B, 0x31 | 0x32 => 0x2B, 0x33 => 0x27, 0x34 => 0x28, 0x35 => 0x29,
        0x36 => 0x33, 0x37 => 0x34, 0x38 => 0x35, 0x39 => 0x3A,
        0x3A..=0x43 => (u - 0x3A + 0x3B) as u16, 0x44 => 0x57, 0x45 => 0x58,
        0x49 => 0xE052, 0x4A => 0xE047, 0x4B => 0xE049, 0x4C => 0xE053, 0x4D => 0xE04F, 0x4E => 0xE051,
        0x4F => 0xE04D, 0x50 => 0xE04B, 0x51 => 0xE050, 0x52 => 0xE048,
        0x54 => 0xE035, 0x55 => 0x37, 0x56 => 0x4A, 0x57 => 0x4E, 0x58 => 0xE01C,
        0x59 => 0x4F, 0x5A => 0x50, 0x5B => 0x51, 0x5C => 0x4B, 0x5D => 0x4C, 0x5E => 0x4D, 0x5F => 0x47, 0x60 => 0x48, 0x61 => 0x49,
        0x62 => 0x52, 0x63 => 0x53, 0x64 => 0x56,
        _ => 0,
    }
}

const MOD_CODES: [u16; 8] = [0x1D, 0x2A, 0x38, 0xE05B, 0xE01D, 0x36, 0xE038, 0xE05C];

fn feed(code: u16, release: bool) {
    if code > 0xFF { keyboard::handle_scancode(0xE0); }
    keyboard::handle_scancode((code as u8 & 0x7F) | if release { 0x80 } else { 0 });
}

/// A report in the report protocol: pointer motion, media keys.
fn hid_report(k: &mut Hid, r: &[u8]) {
    let ids = k.fields.iter().any(|f| f.rid != 0);
    if r.is_empty() { return; }
    let (rid, data) = if ids { (r[0], &r[1..]) } else { (0, r) };
    touchpad::pointer_report(&k.fields, rid, data);
    // keys: bits (modifiers, or a whole keyboard of them) and lists of those down
    let (mut keys, mut boot, mut n) = (false, [0u8; 8], 2);
    for f in k.fields.iter().filter(|f| f.kind == Kind::Input && f.rid == rid && f.page == 7) {
        keys = true;
        for u in touchpad::usages(f, data) {
            match u { 0xE0..=0xE7 => boot[0] |= 1 << (u - 0xE0), 4..=0xDF if n < 8 => { boot[n] = u as u8; n += 1; } _ => {} }
        }
    }
    if keys { process_report(k, boot); }
    let (mut seen, mut now) = (false, 0u16);
    for f in k.fields.iter().filter(|f| f.kind == Kind::Input && f.rid == rid && f.page == 0x0C && f.top.0 == 0x0C) {
        seen = true;
        for usage in touchpad::usages(f, data) {
        let c = match usage {
            0xE9 => 0xE030, 0xEA => 0xE02E, 0xE2 => 0xE020, 0xCD => 0xE022, 0xB5 => 0xE019, 0xB6 => 0xE010, 0xB7 => 0xE024,
            0x6F => 0xE041, 0x70 => 0xE040, 0x192 => 0xE021, 0x18A => 0xE06C, 0x223 => 0xE032, 0x224 => 0xE06A, 0x225 => 0xE069, _ => 0,
        };
        if c != 0 { now = c; }
        }
    }
    if seen && now != k.media {
        if k.media != 0 { feed(k.media, true); }
        if now != 0 { feed(now, false); }
        k.media = now;
    }
}

fn process_report(k: &mut Hid, rep: [u8; 8]) {
    if rep[2] == 1 { return; } // phantom / rollover error
    let (old, new) = (k.prev[0], rep[0]);
    for b in 0..8 {
        let (was, is) = (old & (1 << b) != 0, new & (1 << b) != 0);
        if was != is { feed(MOD_CODES[b], !is); }
    }
    for &u in &k.prev[2..] { if u > 3 && !rep[2..].contains(&u) { let c = usage_to_set1(u); if c != 0 { feed(c, true); } if k.repeat_code == c { k.repeat_code = 0; } } }
    for &u in &rep[2..] {
        if u > 3 && !k.prev[2..].contains(&u) {
            let c = usage_to_set1(u);
            if c != 0 {
                feed(c, false);
                if c != 0x3A { k.repeat_code = c; k.repeat_at = pit::uptime_ms() + 500; }
            }
        }
    }
    k.prev = rep;
}
