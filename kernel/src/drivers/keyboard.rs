//! PS/2 keyboard (i8042), scancode set 1: built-in US and IT layouts and
//! loadable FreeBSD vt(4) keymaps (all of /usr/share/vt/keymaps).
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

static NUM: AtomicBool = AtomicBool::new(true);
static SCROLL: AtomicBool = AtomicBool::new(false);
/// pending dead key (accent index, 0 = none)
static DEADK: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

/// A console keymap loaded from a FreeBSD vt(4) .kbd file (compiled by
/// libtnu's `kbd` module): 8 columns per key (base, shift, ctrl, ctrl+shift,
/// then the same with Alt), the lock behaviour of each key and the dead-key
/// accent tables.
pub struct Keymap {
    name: [u8; 16],
    keys: [[u32; 8]; 128],
    locks: [u8; 128],
    acc: alloc::vec::Vec<(u32, u32, alloc::vec::Vec<(u32, u32)>)>,
}
static KMAP: core::sync::atomic::AtomicPtr<Keymap> = core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

const SPECIAL: u32 = 0x8000_0000;

pub fn set_layout(name: &str) -> bool {
    let l = match name { "us" => 0, "it" => 1, _ => return false };
    LAYOUT.store(l, Ordering::Relaxed);
    // a replaced table is leaked on purpose: the interrupt handler may be
    // reading it (a few KiB, only when the layout changes)
    KMAP.store(core::ptr::null_mut(), Ordering::SeqCst);
    true
}

pub fn is_table(b: &[u8]) -> bool { b.starts_with(b"TKM1") }
/// Install a compiled keymap ("TKM1" table).
pub fn load_table(b: &[u8]) -> bool {
    let rd = |o: usize| -> Option<u32> { b.get(o..o + 4).map(|x| u32::from_le_bytes([x[0], x[1], x[2], x[3]])) };
    if b.len() < 4 + 16 + 128 * 32 + 128 + 4 || &b[..4] != b"TKM1" { return false; }
    let mut km = alloc::boxed::Box::new(Keymap { name: [0; 16], keys: [[0; 8]; 128], locks: [0; 128], acc: alloc::vec::Vec::new() });
    km.name.copy_from_slice(&b[4..20]);
    let mut o = 20;
    for k in 0..128 { for c in 0..8 { km.keys[k][c] = rd(o).unwrap_or(0); o += 4; } }
    km.locks.copy_from_slice(&b[o..o + 128]);
    o += 128;
    let n = rd(o).unwrap_or(0).min(32);
    o += 4;
    for _ in 0..n {
        let (Some(d), Some(base), Some(np)) = (rd(o), rd(o + 4), rd(o + 8)) else { return false };
        o += 12;
        let mut pairs = alloc::vec::Vec::new();
        for _ in 0..np.min(256) {
            let (Some(x), Some(y)) = (rd(o), rd(o + 4)) else { return false };
            pairs.push((x, y));
            o += 8;
        }
        km.acc.push((d, base, pairs));
    }
    DEADK.store(0, Ordering::Relaxed);
    KMAP.store(alloc::boxed::Box::into_raw(km), Ordering::SeqCst);
    true
}

pub fn layout() -> alloc::string::String {
    let p = KMAP.load(Ordering::SeqCst);
    if !p.is_null() {
        let n = unsafe { &(*p).name };
        let l = n.iter().position(|&c| c == 0).unwrap_or(16);
        return alloc::string::String::from(core::str::from_utf8(&n[..l]).unwrap_or("custom"));
    }
    alloc::string::String::from(if LAYOUT.load(Ordering::Relaxed) == 1 { "it" } else { "us" })
}

/// FreeBSD keycode of a set-1 scancode (E0-prefixed keys are 89..107).
fn keycode(ext: bool, code: u8) -> Option<usize> {
    if !ext { return Some(code as usize); }
    Some(match code {
        0x1C => 89, 0x1D => 90, 0x35 => 91, 0x37 => 92, 0x38 => 93, 0x47 => 94, 0x48 => 95, 0x49 => 96,
        0x4B => 97, 0x4D => 98, 0x4F => 99, 0x50 => 100, 0x51 => 101, 0x52 => 102, 0x53 => 103,
        0x5B => 105, 0x5C => 106, 0x5D => 107, _ => return None,
    })
}

struct Buf { b: [u8; 24], n: usize }
impl Buf {
    fn new() -> Buf { Buf { b: [0; 24], n: 0 } }
    fn put(&mut self, s: &[u8]) { for &c in s { if self.n < 24 { self.b[self.n] = c; self.n += 1; } } }
    fn num(&mut self, v: u32) { if v >= 10 { self.num(v / 10); } self.put(&[b'0' + (v % 10) as u8]); }
    fn ch(&mut self, c: u32) { let mut t = [0u8; 4]; if let Some(c) = char::from_u32(c) { self.put(c.encode_utf8(&mut t).as_bytes()); } }
    fn get(&self) -> &[u8] { &self.b[..self.n] }
}

/// Escape sequence of a FreeBSD function-key action (fkey01..fkey64).
fn fkey(n: u32, out: &mut Buf) {
    let shift = SHIFT.load(Ordering::Relaxed);
    let ctrl = CTRL.load(Ordering::Relaxed);
    match n {
        1..=48 => {
            let f = (n - 1) % 12;
            let m = [0, 2, 5, 6][((n - 1) / 12) as usize];
            const C: [u32; 8] = [15, 17, 18, 19, 20, 21, 23, 24];
            if f < 4 {
                if m == 0 { out.put(b"\x1bO"); } else { out.put(b"\x1b[1;"); out.num(m); }
                out.put(&[b'P' + f as u8]);
            } else {
                out.put(b"\x1b["); out.num(C[f as usize - 4]);
                if m != 0 { out.put(b";"); out.num(m); }
                out.put(b"~");
            }
        }
        52 => out.put(b"-"),
        56 => out.put(b"+"),
        49..=61 => {
            let m = 1 + shift as u32 + 4 * ctrl as u32;
            let (letter, tilde) = match n {
                49 => (b'H', 0), 50 => (b'A', 0), 51 => (0, 5), 53 => (b'D', 0), 54 => (b'E', 0), 55 => (b'C', 0),
                57 => (b'F', 0), 58 => (b'B', 0), 59 => (0, 6), 60 => (0, 2), _ => (0, 3),
            };
            out.put(b"\x1b[");
            if letter != 0 {
                if m > 1 { out.put(b"1;"); out.num(m); }
                out.put(&[letter]);
            } else {
                out.num(tilde);
                if m > 1 { out.put(b";"); out.num(m); }
                out.put(b"~");
            }
        }
        _ => {}
    }
}

/// Translate a key press with a loaded keymap.
fn translate(km: &Keymap, ext: bool, code: u8) {
    let Some(k) = keycode(ext, code) else { return };
    if k >= 128 { return; }
    let lock = km.locks[k];
    let caps = CAPS.load(Ordering::Relaxed);
    let num = NUM.load(Ordering::Relaxed);
    let mut shift = SHIFT.load(Ordering::Relaxed);
    if (lock & 1 != 0 && caps) ^ (lock & 2 != 0 && num) { shift = !shift; }
    let ctrl = CTRL.load(Ordering::Relaxed);
    let base = shift as usize | (ctrl as usize) << 1;
    let plain = km.keys[k][base];
    // AltGr picks the Alt columns where they differ; any other Alt is Meta
    // (ESC prefix), as on Linux and in xterm
    let (a, meta) = if ALTGR.load(Ordering::Relaxed) && km.keys[k][base | 4] != plain {
        (km.keys[k][base | 4], false)
    } else {
        (plain, ALT.load(Ordering::Relaxed) || ALTGR.load(Ordering::Relaxed))
    };
    let mut out = Buf::new();
    if a & SPECIAL == 0 {
        let mut c = a;
        if k == 14 && c == 8 { c = 0x7f; } // Backspace sends DEL, like Linux (VERASE)
        let d = DEADK.swap(0, Ordering::Relaxed);
        if d != 0 {
            if let Some((_, accent, pairs)) = km.acc.iter().find(|x| x.0 == d) {
                match pairs.iter().find(|p| p.0 == c) {
                    Some(p) => c = p.1,
                    None => { out.ch(*accent); if c == ' ' as u32 { c = 0; } }
                }
            }
        }
        if c != 0 || k == 3 || k == 57 {
            if meta && c < 0x80 { out.put(b"\x1b"); }
            out.ch(c);
        }
        emit(out.get());
        return;
    }
    let arg = a & 0xFFFF;
    match (a >> 16) & 0x7FFF {
        2 => {
            match arg {
                0 => { CAPS.fetch_xor(true, Ordering::Relaxed); }
                1 => { NUM.fetch_xor(true, Ordering::Relaxed); }
                2 => { SCROLL.fetch_xor(true, Ordering::Relaxed); }
                _ => {}
            }
        }
        3 => { if meta { out.put(b"\x1b"); } fkey(arg, &mut out); emit(out.get()); }
        4 => { if arg >= 1 { crate::drivers::console::switch_vt(arg as usize - 1); } }
        5 => {
            let d = DEADK.swap(arg, Ordering::Relaxed);
            if d == arg {
                // the same dead key twice types the accent itself
                DEADK.store(0, Ordering::Relaxed);
                if let Some(x) = km.acc.iter().find(|x| x.0 == arg) { out.ch(x.1); emit(out.get()); }
            }
        }
        6 => emit(b"\x1b[Z"),
        _ => {}
    }
}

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

// ---- the lamps

/// What the lamps should show, as the output report of a USB keyboard has it
/// (and evdev numbers them): bit 0 Num Lock, bit 1 Caps Lock, bit 2 Scroll
/// Lock. A compositor that reads the keyboard decides for itself.
pub fn lamps() -> u8 {
    if let Some(v) = crate::drivers::input::lamps() { return v; }
    NUM.load(Ordering::Relaxed) as u8 | (CAPS.load(Ordering::Relaxed) as u8) << 1 | (SCROLL.load(Ordering::Relaxed) as u8) << 2
}

/// The conversation with a PS/2 keyboard: the command, its answer (FA, or FE:
/// say it again), the lamps, the answer. The answers come as interrupts among
/// the keys, so nothing waits for them here.
struct Lamps { step: u8, shown: u8, sending: u8, tries: u8, until: u64 }
static LAMPS: spin::Mutex<Lamps> = spin::Mutex::new(Lamps { step: 0, shown: 0xFF, sending: 0, tries: 0, until: 0 });

/// A byte to the keyboard itself, if the controller takes it soon.
fn send(b: u8) -> bool {
    for _ in 0..2000 { if unsafe { inb(0x64) } & 2 == 0 { unsafe { outb(0x60, b); } return true; } }
    false
}

impl Lamps {
    fn say(&mut self) {
        if self.tries == 0 { self.step = 0; self.shown = self.sending; return; } // it has no lamps, or does not talk: until the next change
        self.tries -= 1;
        self.step = 1;
        self.until = crate::arch::pit::uptime_ms() + 200;
        send(0xED);
    }
    fn answer(&mut self, b: u8) {
        match (b, self.step) {
            (0xFA, 1) => {
                // USB: Num, Caps, Scroll; PS/2: Scroll, Num, Caps
                let v = self.sending;
                self.step = 2;
                self.until = crate::arch::pit::uptime_ms() + 200;
                send(v >> 2 & 1 | (v & 3) << 1);
            }
            (0xFA, _) => { self.step = 0; self.shown = self.sending; }
            _ => self.say(),
        }
    }
}

/// On every timer tick: lamps that show something else than they should.
pub fn tick() {
    if !PRESENT.load(Ordering::Relaxed) { return; }
    let Some(mut l) = LAMPS.try_lock() else { return };
    if l.step != 0 {
        if crate::arch::pit::uptime_ms() < l.until { return; }
        l.say();
        if l.step != 0 { return; }
    }
    let want = lamps();
    if want != l.shown { l.sending = want; l.tries = 4; l.say(); }
}

pub fn irq() {
    // the controller multiplexes both ports: bit 5 of the status says "aux"
    let st = unsafe { inb(0x64) };
    if st & 1 == 0 { return; }
    let b = unsafe { inb(0x60) };
    if st & 0x20 != 0 { mouse_byte(b); return; }
    if matches!(b, 0xFA | 0xFE) {
        // no key has these codes
        if let Some(mut l) = LAMPS.try_lock() { if l.step != 0 { l.answer(b); } }
        return;
    }
    handle_scancode(b);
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
    if !ext && ((0x3B..=0x44).contains(&code) || code == 0x57 || code == 0x58) && ALT.load(Ordering::Relaxed)
        && (CTRL.load(Ordering::Relaxed) || !crate::drivers::console::graphics()) {
        crate::drivers::console::switch_vt(if code >= 0x57 { code - 0x4D } else { code - 0x3B } as usize);
        return;
    }
    if grabbed || raw_owner { return; }
    let km = KMAP.load(Ordering::SeqCst);
    if !km.is_null() { translate(unsafe { &*km }, ext, code); return; }
    if !ext && code == 0x3A { CAPS.fetch_xor(true, Ordering::Relaxed); return; }
    if !ext && code == 0x45 { NUM.fetch_xor(true, Ordering::Relaxed); return; }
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
        0x57 => { emit(b"\x1b[23~"); return; } // F11
        0x58 => { emit(b"\x1b[24~"); return; } // F12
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

/// After suspend to RAM: the controller and what hangs off it, as at boot.
pub fn resume() {
    if PRESENT.load(Ordering::Relaxed) { init(); }
    if MOUSE.load(Ordering::Relaxed) { init_mouse(); }
    *MPKT.lock() = ([0; 4], 0);
    { let mut l = LAMPS.lock(); l.step = 0; l.shown = 0xFF; }
}
