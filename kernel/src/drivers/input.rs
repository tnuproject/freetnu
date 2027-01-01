//! Linux-compatible evdev devices:
//!   /dev/input/event0  keyboard (i8042 and USB HID keyboards)
//!   /dev/input/event1  pointer (PS/2 aux, USB HID mice, I2C HID touchpads in mouse mode)
//!   /dev/input/event2  ACPI buttons: power, sleep, lid switch, laptop hotkeys
//!                      (brightness, keyboard backlight, touchpad toggle, airplane mode)
//!   /dev/input/event3  I2C HID touchpad, multitouch
//!   /dev/input/event4  absolute USB pointer (graphics tablets as mice, virtual machines)
//! X11 (xf86-input-evdev or libinput), Wayland compositors (libinput), SDL and
//! friends work unmodified; sysfs under /sys/class/input describes each one
//! so libudev(-zero) tags them (ID_INPUT_KEYBOARD, _MOUSE, _SWITCH, _KEY).
use super::evdev::Client;
use crate::fs::devfile;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use spin::Mutex;

pub const EV_SYN: u16 = 0; pub const EV_KEY: u16 = 1; pub const EV_REL: u16 = 2; pub const EV_MSC: u16 = 4; pub const EV_SW: u16 = 5; pub const EV_LED: u16 = 0x11; pub const EV_REP: u16 = 0x14;
pub const BTN_LEFT: u16 = 0x110; pub const BTN_RIGHT: u16 = 0x111; pub const BTN_MIDDLE: u16 = 0x112;
pub const KBD: usize = 0; pub const MOUSE: usize = 1; pub const BUTTONS: usize = 2; pub const TOUCHPAD: usize = 3;
pub const TABLET: usize = 4;
pub const NDEV: usize = 5;
/// Range of the axes of TABLET (what QEMU, VirtualBox and VMware use)
pub const ABS_MAX: i32 = 32767;
pub const EV_ABS: u16 = 3;
pub const ABS_X: u16 = 0; pub const ABS_Y: u16 = 1; pub const ABS_MT_SLOT: u16 = 0x2f; pub const ABS_MT_POSITION_X: u16 = 0x35;
pub const ABS_MT_POSITION_Y: u16 = 0x36; pub const ABS_MT_TRACKING_ID: u16 = 0x39;
pub const BTN_TOOL_FINGER: u16 = 0x145; pub const BTN_TOOL_QUINTTAP: u16 = 0x148; pub const BTN_TOUCH: u16 = 0x14a;
pub const BTN_TOOL_DOUBLETAP: u16 = 0x14d; pub const BTN_TOOL_TRIPLETAP: u16 = 0x14e; pub const BTN_TOOL_QUADTAP: u16 = 0x14f;
pub const MT_SLOTS: usize = 5;

/// Touchpad axes (set by the touchpad driver): (max x, max y, resolution x, resolution y in units/mm), clickpad
pub struct PadInfo { pub max_x: i32, pub max_y: i32, pub res_x: i32, pub res_y: i32, pub clickpad: bool, pub name: String, pub vid: u16, pub pid: u16 }
pub static PAD: Mutex<Option<PadInfo>> = Mutex::new(None);
/// per-slot state for EVIOCGMTSLOTS: tracking id, x, y
static SLOTS: Mutex<[[i32; 3]; MT_SLOTS]> = Mutex::new([[-1, 0, 0]; MT_SLOTS]);
static CUR_SLOT: Mutex<i32> = Mutex::new(0);

// keys the ACPI button device can send
pub const KEY_POWER: u16 = 116; pub const KEY_SLEEP: u16 = 142; pub const KEY_PROG1: u16 = 148;
pub const KEY_BRIGHTNESSDOWN: u16 = 224; pub const KEY_BRIGHTNESSUP: u16 = 225; pub const KEY_SWITCHVIDEOMODE: u16 = 227;
pub const KEY_KBDILLUMTOGGLE: u16 = 228; pub const KEY_KBDILLUMDOWN: u16 = 229; pub const KEY_KBDILLUMUP: u16 = 230;
pub const KEY_WLAN: u16 = 238; pub const KEY_RFKILL: u16 = 247; pub const KEY_MICMUTE: u16 = 248;
pub const KEY_TOUCHPAD_TOGGLE: u16 = 0x212; pub const KEY_CAMERA_ACCESS_TOGGLE: u16 = 0x24b;
const BUTTON_KEYS: [u16; 14] = [KEY_POWER, KEY_SLEEP, KEY_PROG1, KEY_BRIGHTNESSDOWN, KEY_BRIGHTNESSUP, KEY_SWITCHVIDEOMODE,
    KEY_KBDILLUMTOGGLE, KEY_KBDILLUMDOWN, KEY_KBDILLUMUP, KEY_WLAN, KEY_RFKILL, KEY_MICMUTE, KEY_TOUCHPAD_TOGGLE, KEY_CAMERA_ACCESS_TOGGLE];
pub const SW_LID: u16 = 0;

struct Dev { down: [u64; 12], sw: u64 }
const NEW: Mutex<Dev> = Mutex::new(Dev { down: [0; 12], sw: 0 });
static DEVS: [Mutex<Dev>; NDEV] = [NEW, NEW, NEW, NEW, NEW];
#[allow(clippy::declare_interior_mutable_const)]
const ZERO: AtomicUsize = AtomicUsize::new(0);
static OPEN: [AtomicUsize; NDEV] = [ZERO; NDEV];
/// Who has a device open, each with events of its own: the session manager listens to a
/// keyboard for its power key while the desktop reads what is typed on it.
const NOBODY: Mutex<Vec<Arc<Client>>> = Mutex::new(Vec::new());
static READERS: [Mutex<Vec<Arc<Client>>>; NDEV] = [NOBODY; NDEV];
/// The one who wants a device alone (EVIOCGRAB); 0: nobody.
static GRAB: [AtomicUsize; NDEV] = [ZERO; NDEV];
static E0: AtomicBool = AtomicBool::new(false);
static MOUSE_BTNS: Mutex<u8> = Mutex::new(0);
/// how many devices hold each button down
static HELD: Mutex<[u16; 5]> = Mutex::new([0; 5]);
static TABLET_STATE: Mutex<(i32, i32, u8)> = Mutex::new((0, 0, 0));
const BTNS: [u16; 5] = [BTN_LEFT, BTN_RIGHT, BTN_MIDDLE, 0x113, 0x114];

fn ix(d: usize) -> usize { if d < NDEV { d } else { 0 } }
struct File { d: usize, me: Arc<Client>, node: Arc<crate::fs::vfs::Node> }
pub fn open(d: usize, node: Arc<crate::fs::vfs::Node>, flags: u32) -> i64 {
    if d >= NDEV { return -19; }
    let me = Arc::new(Client::new());
    READERS[d].lock().push(me.clone());
    OPEN[d].fetch_add(1, Ordering::Relaxed);
    devfile::install(Arc::new(File { d, me, node }), flags)
}
impl Drop for File {
    fn drop(&mut self) {
        OPEN[self.d].fetch_sub(1, Ordering::Relaxed);
        READERS[self.d].lock().retain(|c| c.id != self.me.id);
        let _ = GRAB[self.d].compare_exchange(self.me.id, 0, Ordering::AcqRel, Ordering::Relaxed);
    }
}
impl devfile::DevFile for File {
    fn label(&self) -> String { alloc::format!("/dev/input/event{}", self.d) }
    fn node(&self) -> Option<Arc<crate::fs::vfs::Node>> { Some(self.node.clone()) }
    fn read(&self, buf: &mut [u8]) -> i64 { self.me.read(buf) }
    fn write(&self, data: &[u8]) -> i64 { write(self.d, data) }
    fn poll(&self) -> u16 { !self.me.q.lock().is_empty() as u16 }
    fn edge(&self) -> u64 { self.me.q.lock().len() as u64 }
    fn stamp(&self) -> Option<u64> { Some(crate::proc::thing::INPUT + self.d as u64) }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        if req as u32 == 0x4004_4590 { // EVIOCGRAB
            let (from, to, no) = if arg == 0 { (self.me.id, 0, -22) } else { (0, self.me.id, -16) };
            return GRAB[self.d].compare_exchange(from, to, Ordering::AcqRel, Ordering::Relaxed).map_or(no, |_| 0);
        }
        let Some((out, r)) = ioctl(self.d, req, crate::syscall::get::<u32>(arg).unwrap_or(0)) else { return -25 };
        if r >= 0 && !out.is_empty() && req >> 30 & 2 != 0 { if let Err(e) = crate::syscall::put_bytes(arg, &out) { return e; } }
        r
    }
}
/// Does anybody have this device open?
pub fn listened(d: usize) -> bool { OPEN[ix(d)].load(Ordering::Relaxed) > 0 }
/// A program reads the keyboard through evdev (X server): keep keys out of the tty
/// while the console is in graphics mode.
pub fn kbd_grabbed() -> bool { OPEN[KBD].load(Ordering::Relaxed) > 0 && crate::drivers::console::graphics() || GRAB[KBD].load(Ordering::Relaxed) != 0 }

/// A text VT is on screen while a compositor owns another one: its input
/// devices go quiet (the keyboard types into the text VT instead).
static PAUSED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn pause(on: bool) {
    PAUSED.store(on, Ordering::SeqCst);
    if on { for d in [KBD, MOUSE, TOUCHPAD, TABLET] { for c in READERS[d].lock().iter() { c.q.lock().clear(); } } }
}

/// The keyboard's lamps as the program that reads it set them: LED_NUML,
/// LED_CAPSL, LED_SCROLLL.
static LEDS: core::sync::atomic::AtomicU8 = core::sync::atomic::AtomicU8::new(0);
const LAMPS: [usize; 3] = [0, 1, 2];
/// ... None while the console has the keyboard.
pub fn lamps() -> Option<u8> { (kbd_grabbed() && !PAUSED.load(Ordering::Relaxed)).then(|| LEDS.load(Ordering::Relaxed)) }

/// A program writes events: the lamps of a keyboard are the ones that do something.
pub fn write(d: usize, data: &[u8]) -> i64 {
    if data.len() < 24 { return -22; }
    let mut news = false;
    for e in data.chunks_exact(24) {
        let (typ, code) = (u16::from_le_bytes([e[16], e[17]]), u16::from_le_bytes([e[18], e[19]]));
        let on = e[20..24] != [0; 4];
        if ix(d) != KBD || typ != EV_LED || code > 2 { continue; }
        let old = if on { LEDS.fetch_or(1 << code, Ordering::Relaxed) } else { LEDS.fetch_and(!(1 << code), Ordering::Relaxed) };
        if (old & 1 << code != 0) != on { push(KBD, EV_LED, code, on as i32); news = true; }
    }
    if news { syn(KBD); }
    (data.len() / 24 * 24) as i64
}

/// Input events so far (keys, pointer, switches): wake-up source for s2idle.
static EVENTS: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
pub fn events() -> u64 { EVENTS.load(Ordering::Relaxed) }

/// Something was pressed or moved: what sleeps may want to wake.
pub fn stir() {
    EVENTS.fetch_add(1, Ordering::Relaxed);
    super::latency::used();
    if super::power::waiting() { super::power::look_now(); }
}
pub fn paused() -> bool { PAUSED.load(Ordering::Relaxed) }

/// struct input_event, now
pub fn event(typ: u16, code: u16, value: i32) -> [u8; 24] {
    let us = crate::arch::pit::uptime_us();
    let mut e = [0u8; 24];
    e[0..8].copy_from_slice(&((us / 1_000_000) as i64).to_le_bytes());
    e[8..16].copy_from_slice(&((us % 1_000_000) as i64).to_le_bytes());
    e[16..18].copy_from_slice(&typ.to_le_bytes());
    e[18..20].copy_from_slice(&code.to_le_bytes());
    e[20..24].copy_from_slice(&value.to_le_bytes());
    e
}

fn push(d: usize, typ: u16, code: u16, value: i32) {
    if typ != EV_SYN && typ != EV_LED { stir(); }
    if OPEN[d].load(Ordering::Relaxed) == 0 { return; }
    if paused() && d != BUTTONS { return; }
    let e = event(typ, code, value);
    let only = GRAB[d].load(Ordering::Relaxed);
    for c in READERS[d].lock().iter().filter(|c| only == 0 || only == c.id) { c.add(e); }
    // (a program is told of what belongs together at once)
    if typ == EV_SYN { crate::proc::tell(crate::proc::thing::INPUT + d as u64); }
}
fn syn(d: usize) { push(d, EV_SYN, 0, 0); }

/// Linux keycode for a set-1 scancode (with or without the E0 prefix).
fn keycode(ext: bool, code: u8) -> u16 {
    if !ext { return code as u16; }
    match code {
        0x1C => 96, 0x1D => 97, 0x35 => 98, 0x37 => 99, 0x38 => 100, 0x47 => 102, 0x48 => 103, 0x49 => 104,
        0x4B => 105, 0x4D => 106, 0x4F => 107, 0x50 => 108, 0x51 => 109, 0x52 => 110, 0x53 => 111,
        0x5B => 125, 0x5C => 126, 0x5D => 127, 0x20 => 113, 0x2E => 114, 0x30 => 115, 0x5E => 116,
        // laptop keyboards: media and hotkeys behind E0
        0x10 => 165, 0x19 => 163, 0x22 => 164, 0x24 => 166, 0x5F => 142, 0x63 => 143, 0x65 => 217, 0x66 => 156,
        0x6B => 157, 0x6C => 155, 0x6D => 226, 0x21 => 140, 0x32 => 172, 0x6A => 158, 0x69 => 159, 0x67 => 128,
        // play, pause, rewind, fast forward as keys of their own (no keyboard sends these codes)
        0x23 => 200, 0x25 => 201, 0x26 => 168, 0x27 => 208,
        0x68 => 182, 0x40 => 224, 0x41 => 225, // some firmware sends brightness as E0 40/41... (rare)
        _ => 0,
    }
}

fn key_state(d: usize, k: u16, release: bool) -> i32 {
    let mut g = DEVS[d].lock();
    let (w, b) = (k as usize / 64, 1u64 << (k % 64));
    if w >= g.down.len() { return if release { 0 } else { 1 }; }
    let was = g.down[w] & b != 0;
    if release { g.down[w] &= !b; 0 } else { g.down[w] |= b; if was { 2 } else { 1 } }
}

/// Called for every set-1 byte from any keyboard.
pub fn scancode(sc: u8) {
    if sc == 0xE0 { E0.store(true, Ordering::Relaxed); return; }
    let ext = E0.swap(false, Ordering::Relaxed);
    if sc == 0xE1 || (ext && (sc & 0x7F) == 0x2A) { return; } // fake shifts
    let k = keycode(ext, sc & 0x7F);
    if k == 0 || k >= 256 { return; }
    let release = sc & 0x80 != 0;
    let value = key_state(KBD, k, release);
    push(KBD, EV_MSC, 4, sc as i32 & 0x7F);
    push(KBD, EV_KEY, k, value);
    syn(KBD);
}

/// Relative pointer motion (dy positive = down) with button state bits 0..4 = L, R, M, side, extra.
/// `own`: the buttons this device held until now. There is one mouse for all of them, and one
/// that says "no button" does not let go of what is held on another.
pub fn mouse(own: &mut u8, dx: i32, dy: i32, wheel: i32, hwheel: i32, buttons: u8) {
    let mut h = HELD.lock();
    for (i, n) in h.iter_mut().enumerate() {
        match (*own >> i & 1, buttons >> i & 1) { (0, 1) => *n += 1, (1, 0) => *n = n.saturating_sub(1), _ => {} }
    }
    *own = buttons;
    let all = h.iter().enumerate().fold(0, |a, (i, n)| a | ((*n > 0) as u8) << i);
    drop(h);
    mouse_hv(dx, dy, wheel, hwheel, all);
}

fn mouse_hv(dx: i32, dy: i32, wheel: i32, hwheel: i32, buttons: u8) {
    let old = core::mem::replace(&mut *MOUSE_BTNS.lock(), buttons);
    for (i, b) in BTNS.iter().enumerate() {
        if (old ^ buttons) & (1 << i) != 0 { key_state(MOUSE, *b, buttons >> i & 1 == 0); push(MOUSE, EV_KEY, *b, (buttons >> i & 1) as i32); }
    }
    if dx != 0 { push(MOUSE, EV_REL, 0, dx); }
    if dy != 0 { push(MOUSE, EV_REL, 1, dy); }
    if hwheel != 0 { push(MOUSE, EV_REL, 6, hwheel); }
    if wheel != 0 { push(MOUSE, EV_REL, 8, wheel); }
    syn(MOUSE);
}

/// Absolute pointer position (0..=ABS_MAX) with wheels and buttons as `mouse_hv`.
pub fn tablet(x: i32, y: i32, wheel: i32, hwheel: i32, buttons: u8) {
    let old = core::mem::replace(&mut *TABLET_STATE.lock(), (x, y, buttons));
    if x != old.0 { push(TABLET, EV_ABS, ABS_X, x); }
    if y != old.1 { push(TABLET, EV_ABS, ABS_Y, y); }
    for (i, b) in BTNS.iter().enumerate() {
        if (old.2 ^ buttons) & (1 << i) != 0 { key_state(TABLET, *b, buttons >> i & 1 == 0); push(TABLET, EV_KEY, *b, (buttons >> i & 1) as i32); }
    }
    if hwheel != 0 { push(TABLET, EV_REL, 6, hwheel); }
    if wheel != 0 { push(TABLET, EV_REL, 8, wheel); }
    syn(TABLET);
}

/// A key press and release on the ACPI button device (power, hotkeys). One press
/// of the power button can come twice: as a fixed event, and from its device.
pub fn button(key: u16) {
    static LAST: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    if key == KEY_POWER {
        let now = crate::arch::pit::uptime_ms().max(1);
        let was = LAST.load(Ordering::Relaxed);
        if was != 0 && now - was < 300 { return; }
        LAST.store(now, Ordering::Relaxed);
    }
    for v in [1, 0] {
        key_state(BUTTONS, key, v == 0);
        push(BUTTONS, EV_KEY, key, v);
        syn(BUTTONS);
    }
}

/// A switch (SW_LID) changed: `on` = closed.
pub fn switch(sw: u16, on: bool) {
    {
        let mut g = DEVS[BUTTONS].lock();
        let was = g.sw & (1 << sw) != 0;
        if was == on { return; }
        if on { g.sw |= 1 << sw } else { g.sw &= !(1 << sw) }
    }
    push(BUTTONS, EV_SW, sw, on as i32);
    syn(BUTTONS);
    if sw == SW_LID { crate::net::uevent("change", "/sys/class/button/lid", "button", if on { "LID=closed" } else { "LID=open" }); }
}

/// One touchpad frame: contacts (tracking id, x, y) by slot (None = no finger), the
/// physical button, and the number of fingers on the pad.
pub fn touch_frame(contacts: &[Option<(i32, i32, i32)>; MT_SLOTS], button: bool, fingers: usize) {
    let d = TOUCHPAD;
    {
        let mut slots = SLOTS.lock();
        let mut cur = CUR_SLOT.lock();
        for (i, c) in contacts.iter().enumerate() {
            let want = match c { Some((id, x, y)) => [*id & 0xFFFF, *x, *y], None => [-1, slots[i][1], slots[i][2]] };
            if want == slots[i] { continue; }
            if *cur != i as i32 { push(d, EV_ABS, ABS_MT_SLOT, i as i32); *cur = i as i32; }
            if want[0] != slots[i][0] { push(d, EV_ABS, ABS_MT_TRACKING_ID, want[0]); }
            if want[0] >= 0 {
                if want[1] != slots[i][1] { push(d, EV_ABS, ABS_MT_POSITION_X, want[1]); }
                if want[2] != slots[i][2] { push(d, EV_ABS, ABS_MT_POSITION_Y, want[2]); }
            }
            slots[i] = want;
        }
        // single-touch emulation: the first finger
        if let Some((_, x, y)) = contacts.iter().flatten().next() {
            push(d, EV_ABS, ABS_X, *x);
            push(d, EV_ABS, ABS_Y, *y);
        }
    }
    let mut keys = [(BTN_TOUCH, fingers > 0), (BTN_TOOL_FINGER, fingers == 1), (BTN_TOOL_DOUBLETAP, fingers == 2),
        (BTN_TOOL_TRIPLETAP, fingers == 3), (BTN_TOOL_QUADTAP, fingers == 4), (BTN_TOOL_QUINTTAP, fingers >= 5), (BTN_LEFT, button)];
    for (k, on) in keys.iter_mut() {
        let was = { let g = DEVS[d].lock(); g.down[*k as usize / 64] & (1 << (*k % 64)) != 0 };
        if was != *on { key_state(d, *k, !*on); push(d, EV_KEY, *k, *on as i32); }
    }
    syn(d);
}

/// Is any key of a keyboard down?
pub fn key_down() -> bool { DEVS[KBD].lock().down.iter().any(|w| *w != 0) }
pub fn lid_closed() -> bool { DEVS[BUTTONS].lock().sw & 1 != 0 }

/// Has nobody read what came last?
pub fn unheard(d: usize) -> bool { READERS[ix(d)].lock().iter().all(|c| !c.q.lock().is_empty()) }

fn set_bits(out: &mut [u8], bits: impl Iterator<Item = usize>) { for b in bits { if b / 8 < out.len() { out[b / 8] |= 1 << (b % 8); } } }

// ------------------------------------------------------------------ device descriptions

struct Desc {
    name: &'static str, phys: &'static str, id: [u16; 4],
    ev: &'static [usize], keys: fn() -> Vec<usize>, rel: &'static [usize], msc: &'static [usize], sw: &'static [usize],
    abs: &'static [usize], props: fn() -> Vec<usize>,
    /// sysfs: parent device directory (under /sys/devices)
    parent: &'static str, uevent: &'static str,
}

fn kbd_keys() -> Vec<usize> { (1..256).collect() }
fn mouse_keys() -> Vec<usize> { BTNS.iter().map(|b| *b as usize).collect() }
fn button_keys() -> Vec<usize> { BUTTON_KEYS.iter().map(|k| *k as usize).collect() }
fn pad_keys() -> Vec<usize> {
    let mut k = alloc::vec![BTN_LEFT as usize, BTN_TOOL_FINGER as usize, BTN_TOOL_QUINTTAP as usize, BTN_TOUCH as usize,
        BTN_TOOL_DOUBLETAP as usize, BTN_TOOL_TRIPLETAP as usize, BTN_TOOL_QUADTAP as usize];
    if !PAD.lock().as_ref().map_or(true, |p| p.clickpad) { k.push(BTN_RIGHT as usize); }
    k
}
fn no_props() -> Vec<usize> { Vec::new() }
/// INPUT_PROP_POINTER, and INPUT_PROP_BUTTONPAD for clickpads (the whole pad is the button)
fn pad_props() -> Vec<usize> { if PAD.lock().as_ref().map_or(true, |p| p.clickpad) { alloc::vec![0, 2] } else { alloc::vec![0] } }
const PAD_ABS: [usize; 6] = [ABS_X as usize, ABS_Y as usize, ABS_MT_SLOT as usize, ABS_MT_POSITION_X as usize, ABS_MT_POSITION_Y as usize, ABS_MT_TRACKING_ID as usize];

fn desc(d: usize) -> Desc {
    match d {
        MOUSE => Desc { name: "ImPS/2 Generic Wheel Mouse", phys: "isa0060/serio1/input0", id: [0x11, 2, 2, 0xab41],
            ev: &[0, 1, 2, 4], keys: mouse_keys, rel: &[0, 1, 6, 8], msc: &[4], sw: &[], abs: &[], props: no_props,
            parent: "platform/i8042/serio1", uevent: "DRIVER=psmouse\nSERIO_TYPE=01\n" },
        BUTTONS => Desc { name: "FreeTNU ACPI Buttons and Lid Switch", phys: "PNP0C0D/button/input0", id: [0x19, 0, 5, 0],
            ev: &[0, 1, 5], keys: button_keys, rel: &[], msc: &[], sw: &[0], abs: &[], props: no_props,
            parent: "LNXSYSTM:00/LNXSYBUS:00/PNP0C0D:00", uevent: "DRIVER=button\n" },
        TOUCHPAD => Desc { name: "I2C HID Touchpad", phys: "i2c-PNP0C50:00/input0", id: [0x18, 0, 0, 0x100],
            ev: &[0, 1, 3], keys: pad_keys, rel: &[], msc: &[], sw: &[], abs: &PAD_ABS, props: pad_props,
            parent: "pci0000:00/i2c_designware.0/i2c-0/i2c-PNP0C50:00", uevent: "DRIVER=hid-multitouch\n" },
        TABLET => Desc { name: "USB HID Absolute Pointer", phys: "usb-0000:00/input0", id: [3, 0x627, 1, 0x111],
            ev: &[0, 1, 2, 3], keys: mouse_keys, rel: &[6, 8], msc: &[], sw: &[], abs: &[ABS_X as usize, ABS_Y as usize], props: no_props,
            parent: "pci0000:00/usb1/1-1/1-1:1.0", uevent: "DRIVER=usbhid\n" },
        _ => Desc { name: "AT Translated Set 2 keyboard", phys: "isa0060/serio0/input0", id: [0x11, 1, 1, 0xab41],
            ev: &[0, 1, 4, 0x11, 0x14], keys: kbd_keys, rel: &[], msc: &[4], sw: &[], abs: &[], props: no_props,
            parent: "platform/i8042/serio0", uevent: "DRIVER=atkbd\nSERIO_TYPE=06\n" },
    }
}

/// A capability bitmap as sysfs prints it: 64-bit words in hex, most significant first.
fn bitmap(bits: &[usize]) -> String {
    let Some(max) = bits.iter().max() else { return String::from("0") };
    let mut words = alloc::vec![0u64; max / 64 + 1];
    for b in bits { words[b / 64] |= 1 << (b % 64); }
    let mut s = String::new();
    for (i, w) in words.iter().rev().enumerate() {
        if i > 0 { s.push(' '); }
        if i == 0 { s.push_str(&format!("{:x}", w)) } else { s.push_str(&format!("{:x}", w)) }
    }
    s
}

/// What the files in /sys say of a device; `parent` is below /sys/devices.
pub struct Sys {
    pub d: usize, pub name: String, pub phys: String, pub id: [u16; 4], pub ev: Vec<usize>, pub tag_ev: Vec<usize>, pub keys: Vec<usize>, pub rel: Vec<usize>, pub msc: Vec<usize>, pub sw: Vec<usize>,
    pub led: Vec<usize>, pub ff: Vec<usize>, pub abs: Vec<usize>, pub props: Vec<usize>, pub parent: String, pub uevent: &'static str, pub tag: String, pub gid: u32,
}
fn sys(d: usize) -> Sys {
    let x = desc(d);
    // libudev-zero takes any device with EV_REL for a relative one, and then
    // finds no X and Y: the property it reads leaves the wheels out (programs
    // see them through EVIOCGBIT and capabilities/ev)
    let tag_ev = if d == TABLET { alloc::vec![0, 1, 3] } else { x.ev.to_vec() };
    let tag = match d { KBD => "KEYBOARD=1\nID_INPUT_KEY", MOUSE | TABLET => "MOUSE", TOUCHPAD => "TOUCHPAD", _ => "KEY" };
    Sys { d, name: dev_name(d), phys: String::from(x.phys), id: ids(d), ev: x.ev.to_vec(), tag_ev, keys: (x.keys)(), rel: x.rel.to_vec(), msc: x.msc.to_vec(), sw: x.sw.to_vec(),
        led: if d == KBD { LAMPS.to_vec() } else { Vec::new() }, ff: Vec::new(), abs: x.abs.to_vec(), props: (x.props)(), parent: String::from(x.parent), uevent: x.uevent, tag: format!("ID_INPUT=1\nID_INPUT_{}=1", tag), gid: 13 }
}
/// One of the fixed devices is there.
pub fn register(d: usize) { describe(&sys(d)); }

/// /dev/input/event<d> and its sysfs description (Linux layout: libudev(-zero)
/// enumerates /sys/dev/char and reads the capabilities to tag the device).
pub fn describe(x: &Sys) {
    use crate::fs::vfs::{self, Device, Kind};
    let d = x.d;
    let file = |p: &str, t: &str| { let _ = vfs::create(p, Kind::File(Vec::from(t.as_bytes())), 0o444, 0, 0); };
    let link = |p: &str, t: &str| { let _ = vfs::create(p, Kind::Symlink(String::from(t)), 0o777, 0, 0); };
    let _ = vfs::mkdir_p("/dev/input", 0o755, 0, 0);
    for p in ["/sys/class/input", "/sys/dev/char", "/sys/dev/block", "/sys/bus/serio/devices"] { let _ = vfs::mkdir_p(p, 0o755, 0, 0); }
    let pdir = format!("/sys/devices/{}", x.parent);
    let idir = format!("{}/input/input{}", pdir, d);
    let edir = format!("{}/event{}", idir, d);
    let _ = vfs::mkdir_p(&format!("{}/capabilities", idir), 0o755, 0, 0);
    let _ = vfs::mkdir_p(&format!("{}/id", idir), 0o755, 0, 0);
    let _ = vfs::mkdir_p(&edir, 0o755, 0, 0);
    // relative path back to /sys from a directory n levels below it
    let up = |dir: &str| "../".repeat(dir.trim_start_matches("/sys/").split('/').count());
    if !x.uevent.is_empty() { file(&format!("{}/uevent", pdir), x.uevent); link(&format!("{}/device", idir), "../.."); }
    if let Some(serio) = x.parent.strip_prefix("platform/i8042/") {
        link(&format!("{}/subsystem", pdir), &format!("{}bus/serio", up(&pdir)));
        link(&format!("/sys/bus/serio/devices/{}", serio), &format!("../../../devices/{}", x.parent));
    }
    let (ev, ff, key, rel, msc, sw, abs, led, props) = (bitmap(&x.ev), bitmap(&x.ff), bitmap(&x.keys), bitmap(&x.rel), bitmap(&x.msc), bitmap(&x.sw), bitmap(&x.abs), bitmap(&x.led), bitmap(&x.props));
    let id = x.id;
    let product = format!("{:x}/{:x}/{:x}/{:x}", id[0], id[1], id[2], id[3]);
    file(&format!("{}/name", idir), &format!("{}\n", x.name));
    file(&format!("{}/phys", idir), &format!("{}\n", x.phys));
    file(&format!("{}/properties", idir), &format!("{}\n", props));
    file(&format!("{}/uevent", idir), &format!("PRODUCT={}\nNAME=\"{}\"\nPHYS=\"{}\"\nPROP={}\nEV={}\nKEY={}\nREL={}\nABS={}\nMSC={}\nLED={}\nFF={}\nSW={}\n",
        product, x.name, x.phys, props, bitmap(&x.tag_ev), key, rel, abs, msc, led, ff, sw));
    link(&format!("{}/subsystem", idir), &format!("{}class/input", up(&idir)));
    for (f, v) in [("bustype", id[0]), ("vendor", id[1]), ("product", id[2]), ("version", id[3])] {
        file(&format!("{}/id/{}", idir, f), &format!("{:04x}\n", v));
    }
    for (f, v) in [("ev", &ev), ("key", &key), ("rel", &rel), ("abs", &abs), ("msc", &msc), ("led", &led),
        ("snd", &String::from("0")), ("sw", &sw), ("ff", &ff)] {
        file(&format!("{}/capabilities/{}", idir, f), &format!("{}\n", v));
    }
    file(&format!("{}/dev", edir), &format!("13:{}\n", 64 + d));
    file(&format!("{}/uevent", edir), &format!("MAJOR=13\nMINOR={}\nDEVNAME=input/event{}\n", 64 + d, d));
    link(&format!("{}/subsystem", edir), &format!("{}class/input", up(&edir)));
    link(&format!("{}/device", edir), &format!("../../input{}", d));
    let rel_i = format!("../../devices/{}/input/input{}", x.parent, d);
    link(&format!("/sys/class/input/input{}", d), &rel_i);
    link(&format!("/sys/class/input/event{}", d), &format!("{}/event{}", rel_i, d));
    link(&format!("/sys/dev/char/13:{}", 64 + d), &format!("../../devices/{}/input/input{}/event{}", x.parent, d, d));
    let _ = vfs::create(&format!("/dev/input/event{}", d), Kind::Dev(Device::Input(d as u8)), 0o660, 0, x.gid);
    crate::net::uevent("add", &idir, "input", &format!("PRODUCT={}\nNAME=\"{}\"\n{}", product, x.name, x.tag));
    crate::net::uevent("add", &edir, "input", &format!("MAJOR=13\nMINOR={}\nDEVNAME=input/event{}\n{}", 64 + d, d, x.tag));
}

/// Device `d`, which `describe` put below "virtual", is gone.
pub fn forget(d: usize) {
    use crate::fs::vfs;
    let idir = format!("/sys/devices/virtual/input/input{}", d);
    for p in [format!("/dev/input/event{}", d), format!("/sys/class/input/event{}", d), format!("/sys/class/input/input{}", d), format!("/sys/dev/char/13:{}", 64 + d)] { let _ = vfs::unlink(&p, false); }
    crate::net::uevent("remove", &format!("{}/event{}", idir, d), "input", &format!("MAJOR=13\nMINOR={}\nDEVNAME=input/event{}", 64 + d, d));
    crate::net::uevent("remove", &idir, "input", "");
    super::usbsysfs::rmtree(&idir);
}

/// Bus, vendor, product, version: programs look settings for a model up by them.
fn ids(d: usize) -> [u16; 4] {
    let mut id = desc(d).id;
    if d == TOUCHPAD { if let Some(p) = PAD.lock().as_ref() { id[1] = p.vid; id[2] = p.pid; } }
    id
}

fn dev_name(d: usize) -> String {
    if d == TOUCHPAD { if let Some(p) = PAD.lock().as_ref() { return p.name.clone(); } }
    String::from(desc(d).name)
}

/// input_absinfo for an axis: value, min, max, fuzz, flat, resolution
fn absinfo(d: usize, code: usize) -> Option<[i32; 6]> {
    if d == TABLET {
        let s = TABLET_STATE.lock();
        return Some([if code as u16 == ABS_X { s.0 } else { s.1 }, 0, ABS_MAX, 0, 0, 0]);
    }
    let g = PAD.lock();
    let p = g.as_ref()?;
    let slots = SLOTS.lock();
    Some(match code as u16 {
        ABS_X => [slots[0][1], 0, p.max_x, 0, 0, p.res_x],
        ABS_Y => [slots[0][2], 0, p.max_y, 0, 0, p.res_y],
        ABS_MT_POSITION_X => [0, 0, p.max_x, 0, 0, p.res_x],
        ABS_MT_POSITION_Y => [0, 0, p.max_y, 0, 0, p.res_y],
        ABS_MT_SLOT => [*CUR_SLOT.lock(), 0, MT_SLOTS as i32 - 1, 0, 0, 0],
        ABS_MT_TRACKING_ID => [-1, 0, 0xFFFF, 0, 0, 0],
        _ => return None,
    })
}

/// EVIOC* ioctls. Returns Some(bytes to copy out, return value) or None for ENOTTY.
/// `arg0` is the first u32 at the argument (the ABS code EVIOCGMTSLOTS asks for).
pub fn ioctl(d: usize, req: u64, arg0: u32) -> Option<(Vec<u8>, i64)> {
    if (req >> 8) & 0xFF != 0x45 { return None; }
    let d = ix(d);
    let x = desc(d);
    let nr = (req & 0xFF) as usize;
    let size = ((req >> 16) & 0x3FFF) as usize;
    let mut out = alloc::vec![0u8; size];
    let str_out = |s: &[u8], out: &mut Vec<u8>| { let k = s.len().min(out.len().saturating_sub(1)); out[..k].copy_from_slice(&s[..k]); (k + 1) as i64 };
    let r = match nr {
        0x01 => { out[..4.min(size)].copy_from_slice(&0x010001i32.to_le_bytes()[..4.min(size)]); 0 } // EVIOCGVERSION
        0x02 => { for (i, v) in ids(d).iter().enumerate() { if i * 2 + 2 <= size { out[i * 2..i * 2 + 2].copy_from_slice(&v.to_le_bytes()); } } 0 }
        0x03 => { if size >= 8 { out[..4].copy_from_slice(&250u32.to_le_bytes()); out[4..8].copy_from_slice(&33u32.to_le_bytes()); } 0 } // EVIOCGREP
        0x06 => str_out(dev_name(d).as_bytes(), &mut out),
        0x07 => str_out(x.phys.as_bytes(), &mut out),
        0x08 => return Some((out, -2)), // EVIOCGUNIQ: none
        0x09 => { set_bits(&mut out, (x.props)().into_iter()); size as i64 } // EVIOCGPROP
        0x0a => { // EVIOCGMTSLOTS: code, then one value per slot
            let slots = SLOTS.lock();
            let col = match arg0 as u16 { ABS_MT_TRACKING_ID => Some(0), ABS_MT_POSITION_X => Some(1), ABS_MT_POSITION_Y => Some(2), _ => None };
            if size >= 4 { out[..4].copy_from_slice(&arg0.to_le_bytes()); }
            for i in 0..MT_SLOTS {
                let v = match col { Some(c) if d == TOUCHPAD => slots[i][c], _ => 0 };
                let o = 4 + i * 4;
                if o + 4 <= size { out[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
            }
            0
        }
        0x18 => { // EVIOCGKEY: current key state
            let g = DEVS[d].lock();
            for i in 0..size.min(96) { out[i] = (g.down[i / 8] >> ((i % 8) * 8)) as u8; }
            size as i64
        }
        0x1b => { let g = DEVS[d].lock(); if size > 0 { out[0] = g.sw as u8; } size as i64 } // EVIOCGSW
        0x19 => { if size > 0 && d == KBD { out[0] = crate::drivers::keyboard::lamps(); } size as i64 } // EVIOCGLED
        0x1a => size as i64, // SND state
        0x20 => { set_bits(&mut out, x.ev.iter().copied()); size as i64 }
        0x21 => { set_bits(&mut out, (x.keys)().into_iter()); size as i64 }
        0x22 => { set_bits(&mut out, x.rel.iter().copied()); size as i64 }
        0x23 => { set_bits(&mut out, x.abs.iter().copied()); size as i64 }
        0x24 => { set_bits(&mut out, x.msc.iter().copied()); size as i64 }
        0x25 => { set_bits(&mut out, x.sw.iter().copied()); size as i64 }
        0x31 => { if d == KBD { set_bits(&mut out, LAMPS.into_iter()); } size as i64 }
        0x20..=0x3f => size as i64,      // other EVIOCGBIT: nothing
        0x91 | 0xa0 | 0x03..=0x05 => 0, // EVIOCREVOKE, EVIOCSCLOCKID, EVIOCSREP, keycodes
        0x40..=0x7f => { // EVIOCGABS
            if !x.abs.contains(&(nr - 0x40)) { return Some((out, -22)); }
            let Some(a) = absinfo(d, nr - 0x40) else { return Some((out, -22)) };
            for (i, v) in a.iter().enumerate() { if i * 4 + 4 <= size { out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes()); } }
            0
        }
        _ => return None,
    };
    Some((out, r))
}

/// /proc/bus/input/devices
pub fn devices() -> String {
    let mut s = String::new();
    let fixed = (0..NDEV).filter(|d| crate::fs::vfs::lookup(&format!("/dev/input/event{}", d), true).is_ok()).map(sys);
    for x in fixed.chain(super::evdev::list()) {
        s.push_str(&format!("I: Bus={:04x} Vendor={:04x} Product={:04x} Version={:04x}\nN: Name=\"{}\"\nP: Phys={}\nS: Sysfs=/devices/{}/input/input{}\nU: Uniq=\nH: Handlers=event{} \nB: PROP={}\nB: EV={}\n",
            x.id[0], x.id[1], x.id[2], x.id[3], x.name, x.phys, x.parent, x.d, x.d, bitmap(&x.props), bitmap(&x.ev)));
        for (n, l) in [("KEY", &x.keys), ("REL", &x.rel), ("ABS", &x.abs), ("MSC", &x.msc), ("LED", &x.led), ("FF", &x.ff), ("SW", &x.sw)] {
            if !l.is_empty() { s.push_str(&format!("B: {}={}\n", n, bitmap(l))); }
        }
        s.push('\n');
    }
    s
}
