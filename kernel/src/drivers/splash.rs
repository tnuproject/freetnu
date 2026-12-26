//! The start of the system without text (option `splash`): a picture in the
//! middle of the screen and, below it, a line that fills up while the system
//! comes up. The picture is a module of the boot loader whose name ends in
//! `.splash`, so it is there before anything else is; the boot loader can show
//! the same picture as its wallpaper, and nobody sees where one ends and the
//! other begins.
//!
//! `/proc/sys/kernel/splash` takes how far the start is, 0 to 100, and
//! `vt=off` closes the text consoles altogether: no Ctrl+Alt+F1 to F12, and
//! nothing that is written to one is ever drawn.
//!
//! The file: "TNUSPL1\n", then as 16-bit little endian numbers the width and
//! height of the picture, the distance of the line's top from the middle of the
//! screen, its width and height, three bytes of the colour of its track, three
//! of the filled part, two of padding; then the picture, four bytes a pixel
//! (red, green, blue, 255), over black.
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::{Relaxed, SeqCst}};
use spin::{Mutex, Once};

struct Art { w: usize, h: usize, gap: usize, bw: usize, bh: usize, track: [u8; 3], fill: [u8; 3], px: &'static [u8] }
static ART: Once<Art> = Once::new();
/// The start is on the screen (until a program takes the display).
static ON: AtomicBool = AtomicBool::new(false);
static LOCKED: AtomicBool = AtomicBool::new(false);
/// A passphrase is being asked for: the field is there instead of the line.
static ASKING: AtomicBool = AtomicBool::new(false);
/// Where the line should be and where it is drawn, in 1/65536 of its length.
static GOAL: AtomicU32 = AtomicU32::new(0);
static AT: AtomicU32 = AtomicU32::new(0);
static LAST: AtomicU64 = AtomicU64::new(0);
/// What is on the screen: the filled length in 1/16 pixel.
static DRAWN: Mutex<usize> = Mutex::new(0);

pub fn is_art(m: &[u8]) -> bool { m.starts_with(b"TNUSPL1\n") }

/// From the options and the modules of the boot loader.
pub fn init() {
    if crate::cmdline_arg("vt") == Some("off") { LOCKED.store(true, SeqCst); }
    if crate::cmdline_arg("splash").is_none() { return; }
    let Some(m) = crate::limine::MODULES.response() else { return };
    for f in m.modules() {
        let d: &'static [u8] = unsafe { core::slice::from_raw_parts(f.address, f.size as usize) };
        if !is_art(d) || d.len() < 26 { continue; }
        let n = |i: usize| u16::from_le_bytes([d[8 + i * 2], d[9 + i * 2]]) as usize;
        let a = Art { w: n(0), h: n(1), gap: n(2), bw: n(3), bh: n(4), track: [d[18], d[19], d[20]], fill: [d[21], d[22], d[23]], px: &d[26..] };
        if a.w == 0 || a.h == 0 || a.bw == 0 || a.bh == 0 || a.bh > 64 || a.px.len() < a.w * a.h * 4 { return; }
        ART.call_once(|| a);
        ON.store(true, SeqCst);
        paint();
        return;
    }
}

/// Whether the text consoles stay off the screen.
pub fn hides() -> bool { ON.load(Relaxed) || ASKING.load(Relaxed) || LOCKED.load(Relaxed) }
/// Whether the text consoles cannot be switched to.
pub fn locked() -> bool { LOCKED.load(Relaxed) }
/// Whether the machine is one whose user is not shown technical text.
pub fn plain() -> bool { ART.get().is_some() }

/// The start has come so far (0 to 100); never backwards.
pub fn at(percent: u32) {
    if !ON.load(Relaxed) { return; }
    GOAL.fetch_max(percent.min(100) * 65536 / 100, SeqCst);
    step();
}
/// /proc/sys/kernel/splash
pub fn read() -> alloc::string::String { alloc::format!("{}\n", if ON.load(Relaxed) { GOAL.load(Relaxed) * 100 / 65536 } else { 100 }) }
pub fn write(d: &[u8]) -> i64 {
    match core::str::from_utf8(d).ok().and_then(|t| t.trim().parse::<u32>().ok()) { Some(n) if n <= 100 => { at(n); d.len() as i64 } _ => -22 }
}

/// A program has taken the display, or has given it back: then the picture
/// stands there again, without its line.
pub fn yield_screen() { ON.store(false, SeqCst); }
pub fn back() { if ART.get().is_some() { GOAL.store(0, SeqCst); AT.store(0, SeqCst); paint_with(false); } else { wipe(); } }

/// The screen was set up anew.
pub fn moved() { if ON.load(Relaxed) { paint(); } else if LOCKED.load(Relaxed) && !super::console::graphics() { back(); } }

/// Timer tick, a thousand times a second.
pub fn tick() {
    if !ON.load(Relaxed) { return; }
    let now = crate::arch::pit::uptime_ms();
    if now.saturating_sub(LAST.load(Relaxed)) >= 16 { step(); }
}

/// One step of the line towards its goal, and a little beyond it while there
/// is no news, so that it never seems to have stopped.
fn step() {
    let now = crate::arch::pit::uptime_ms();
    let dt = now.saturating_sub(LAST.swap(now, Relaxed)).min(100) as i64;
    let (goal, at) = (GOAL.load(Relaxed) as i64, AT.load(Relaxed) as i64);
    let new = if at < goal { at + ((goal - at) * dt / 260).max(1) } else { at + ((goal + 65536 / 14).min(65536 * 97 / 100) - at).max(0) * dt / 6000 };
    let new = new.clamp(at, 65536);
    AT.store(new as u32, Relaxed);
    let Some(a) = ART.get() else { return };
    line(a, new as usize, false);
}

fn screen() -> Option<(*mut u32, usize, usize, usize, impl Fn([u32; 3]) -> u32)> {
    let (addr, w, h, stride, r, g, b) = super::console::fb_try()?;
    Some((addr as *mut u32, w, h, stride, move |c: [u32; 3]| c[0] << r | c[1] << g | c[2] << b))
}
fn wipe() {
    let Some((fb, w, h, stride, _)) = screen() else { return };
    for y in 0..h { for x in 0..w { unsafe { fb.add(y * stride + x).write_volatile(0); } } }
}
fn paint() { paint_with(true) }
fn paint_with(bar: bool) {
    let (Some(a), Some((fb, w, h, stride, col))) = (ART.get(), screen()) else { return };
    let (ox, oy) = (w.saturating_sub(a.w) / 2, h.saturating_sub(a.h) / 2);
    for y in 0..h {
        for x in 0..w {
            let c = if x >= ox && x < ox + a.w && y >= oy && y < oy + a.h { let i = ((y - oy) * a.w + x - ox) * 4; col([a.px[i] as u32, a.px[i + 1] as u32, a.px[i + 2] as u32]) } else { 0 };
            unsafe { fb.add(y * stride + x).write_volatile(c); }
        }
    }
    if bar { line(a, AT.load(Relaxed) as usize, true); }
}

/// A padlock and a field with `dots` dots, `aside` pixels to the right of its
/// place; None: the line again.
pub fn field(dots: Option<usize>, aside: i32) {
    let (Some(a), Some((fb, w, h, stride, col))) = (ART.get(), screen()) else { return };
    // everything in units: the height of the line
    let u = a.bh.max(3);
    let (fw, fh, lh) = (48 * u, 8 * u, 13 * u);
    // (a little lower than the line: the lock is above it)
    let mid = h / 2 + a.gap + 4 * u;
    let (top, high) = (mid.saturating_sub(lh), lh + fh + u);
    if top + high > h || fw + 8 * u > w { return; }
    let left = (w - fw) / 2;
    let clear = |x0: usize, x1: usize| for y in top..top + high { for x in x0..x1 { unsafe { fb.add(y * stride + x).write_volatile(0); } } };
    let Some(dots) = dots else {
        if ASKING.swap(false, SeqCst) { clear(left - 4 * u, left + fw + 4 * u); LAST.store(crate::arch::pit::uptime_ms(), Relaxed); line(a, AT.load(Relaxed) as usize, true); ON.store(true, SeqCst); }
        return;
    };
    ON.store(false, SeqCst);
    ASKING.store(true, SeqCst);
    // in 1/16 pixel from the middle of the lock's bottom and of the field
    let s = 16 * u as i64;
    let round = |x: i64, y: i64, hw: i64, hh: i64, r: i64| { let (dx, dy) = ((x.abs() - hw + r).max(0), (y.abs() - hh + r).max(0)); dx * dx + dy * dy <= r * r };
    let lock = |x: i64, y: i64| {
        let (up, d2) = (-y, x * x + (y + 7 * s) * (y + 7 * s));
        let (big, small) = (s * 9 / 4, s * 5 / 4);
        let bow = if up > 7 * s { d2 <= big * big && d2 >= small * small } else { up > 5 * s && x.abs() <= big && x.abs() >= small };
        bow || round(x, y + s * 11 / 4, s * 7 / 2, s * 11 / 4, s)
    };
    let show = dots.min(14) as i64;
    let paint = |x: i64, y: i64| -> [u8; 3] {
        // (the lock stands over the field; y counts from the field's middle)
        if lock(x, y + 6 * s) { return [235; 3]; }
        if !round(x, y, 24 * s, 4 * s, 4 * s) { return [0; 3]; }
        let k = (x + show * s * 3 / 2).div_euclid(3 * s);
        let cx = k * 3 * s + s * 3 / 2 - show * s * 3 / 2;
        if k >= 0 && k < show && (x - cx) * (x - cx) + y * y <= s * s { return [235; 3]; }
        a.track
    };
    let (cx, cy) = (w as i64 / 2 + aside as i64, (mid + fh / 2) as i64);
    for y in top..top + high {
        for x in left - 4 * u..left + fw + 4 * u {
            let mut c = [0u32; 3];
            for sy in 0..4 { for sx in 0..4 {
                let p = paint((x as i64 - cx) * 16 + sx * 4 + 2, (y as i64 - cy) * 16 + sy * 4 + 2);
                for i in 0..3 { c[i] += p[i] as u32; }
            } }
            unsafe { fb.add(y * stride + x).write_volatile(col([c[0] / 16, c[1] / 16, c[2] / 16])); }
        }
    }
}

/// How much of a pixel (0 to 16) at (x, y) a line with round ends covers that
/// is `len` (in 1/16 pixel) long and `h` pixels high.
fn cover(x: usize, y: usize, len: usize, h: usize) -> u32 {
    let r = h * 8; // half the height, in 1/16 pixel
    if len < 2 * r { return 0; }
    let mut n = 0;
    for sy in 0..4 { for sx in 0..4 {
        let (px, py) = ((x * 16 + sx * 4 + 2) as i64, (y * 16 + sy * 4 + 2) as i64);
        let cx = px.clamp(r as i64, (len - r) as i64);
        let (dx, dy) = (px - cx, py - r as i64);
        if dx * dx + dy * dy <= (r * r) as i64 { n += 1; }
    } }
    n
}
/// The line. Only the part that has changed, unless `all`.
fn line(a: &Art, at: usize, all: bool) {
    let Some(mut drawn) = DRAWN.try_lock() else { return };
    let whole = a.bw * 16;
    let len = a.bh * 16 + (whole - (a.bh * 16).min(whole)) * at.min(65536) / 65536;
    if !all && len == *drawn { return; }
    let Some((fb, w, h, stride, col)) = screen() else { return };
    let (ox, oy) = (w.saturating_sub(a.bw) / 2, h / 2 + a.gap);
    if oy + a.bh > h || a.bw > w { return; }
    let from = if all { 0 } else { (drawn.min(len) / 16).saturating_sub(a.bh) };
    let to = if all { a.bw } else { (drawn.max(len) / 16 + 2).min(a.bw) };
    for y in 0..a.bh {
        for x in from..to {
            let (t, f) = (cover(x, y, whole, a.bh), cover(x, y, len, a.bh));
            let mix = |i: usize| (a.track[i] as u32 * (t - f.min(t)) + a.fill[i] as u32 * f) / 16;
            unsafe { fb.add((oy + y) * stride + ox + x).write_volatile(col([mix(0), mix(1), mix(2)])); }
        }
    }
    *drawn = len;
}
