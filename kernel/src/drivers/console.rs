//! Framebuffer text console with a VT100/ANSI subset (enough for the shell,
//! colored boot log and full-screen TUIs such as `sysinstall`).
use super::fb::Framebuffer;
use alloc::vec;
use alloc::vec::Vec;
use noto_sans_mono_bitmap::{get_raster, get_raster_width, FontWeight, RasterHeight};
use spin::Mutex;

pub const PALETTE: [u32; 16] = [
    0x000000, 0xf7768e, 0x9ece6a, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5,
    0x414868, 0xff7a93, 0xb9f27c, 0xff9e64, 0x7da6ff, 0xc9a7ff, 0x0db9d7, 0xffffff,
];
const DEFAULT_FG: u8 = 7;
const DEFAULT_BG: u8 = 0;
const CH: usize = 16;

#[derive(Clone, Copy)]
struct Cell { ch: char, fg: u32, bg: u32, bold: bool }

enum State { Normal, Esc, Csi, Charset(u8), Osc }

pub struct Console {
    fb: Framebuffer,
    cw: usize,
    pub cols: usize,
    pub rows: usize,
    cx: usize,
    cy: usize,
    saved: (usize, usize),
    fg: u32,
    bg: u32,
    bold: bool,
    reverse: bool,
    cursor_visible: bool,
    cursor_drawn: bool,
    grid: Vec<Cell>,
    state: State,
    params: [u16; 8],
    nparams: usize,
    private: bool,
    /// a CSI sequence that is none of those known here
    other: bool,
    top: usize,
    bot: usize,
    g0_gfx: bool,
    g1_gfx: bool,
    shift_out: bool,
    alt: Option<(Vec<Cell>, usize, usize)>,
    utf8_buf: u32,
    utf8_left: u8,
}

/// One screen per virtual terminal; only the active one owns the real framebuffer.
pub static CONSOLE: Mutex<Vec<Console>> = Mutex::new(Vec::new());
/// VT whose screen belongs to a graphical program (X, a Wayland compositor)
static GFX_VT: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(usize::MAX);
static SAVED_KBD: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
use core::sync::atomic::Ordering as AO;

pub fn init(fb: Framebuffer) {
    let cw = get_raster_width(FontWeight::Regular, RasterHeight::Size16);
    let cols = fb.width / cw;
    let rows = fb.height / CH;
    let bg = PALETTE[DEFAULT_BG as usize];
    let fg = PALETTE[DEFAULT_FG as usize];
    let mut c = Console {
        fb, cw, cols, rows, cx: 0, cy: 0, saved: (0, 0), fg, bg, bold: false, reverse: false,
        cursor_visible: true, cursor_drawn: false,
        grid: vec![Cell { ch: ' ', fg, bg, bold: false }; cols * rows],
        state: State::Normal, params: [0; 8], nparams: 0, private: false, other: false, utf8_buf: 0, utf8_left: 0,
        top: 0, bot: rows - 1, g0_gfx: false, g1_gfx: false, shift_out: false, alt: None,
    };
    let bgc = c.fb.color(bg);
    let (w, h) = (c.fb.width, c.fb.height);
    c.fb.fill_rect(0, 0, w, h, bgc);
    let mut all = Vec::new();
    for _ in 1..crate::tty::NVT {
        let mut o = Console {
            fb: c.fb.detached(), cw, cols, rows, cx: 0, cy: 0, saved: (0, 0), fg, bg, bold: false, reverse: false,
            cursor_visible: true, cursor_drawn: false,
            grid: vec![Cell { ch: ' ', fg, bg, bold: false }; cols * rows],
            state: State::Normal, params: [0; 8], nparams: 0, private: false, other: false, utf8_buf: 0, utf8_left: 0,
            top: 0, bot: rows - 1, g0_gfx: false, g1_gfx: false, shift_out: false, alt: None,
        };
        o.fb.hidden = true;
        all.push(o);
    }
    all.insert(0, c);
    *CONSOLE.lock() = all;
}

pub fn size() -> (usize, usize) {
    CONSOLE.lock().first().map(|c| (c.cols, c.rows)).unwrap_or((80, 25))
}

/// Ctrl+Alt+F<n>: bring virtual terminal `n` (0-based) to the screen.
pub fn switch_vt(n: usize) {
    let cur = crate::tty::active();
    if n == cur || n >= crate::tty::NVT || super::splash::locked() { return; }
    let gfx = GFX_VT.load(AO::SeqCst);
    {
        let mut all = CONSOLE.lock();
        if n >= all.len() { return; }
        // hand the framebuffer (and its shadow buffer) to the new VT
        let (a, b) = if cur < n { let (l, r) = all.split_at_mut(n); (&mut l[cur], &mut r[0]) } else { let (l, r) = all.split_at_mut(cur); (&mut r[0], &mut l[n]) };
        core::mem::swap(&mut a.fb, &mut b.fb);
        crate::tty::set_active(n);
        if gfx == cur {
            GRAPHICS.store(false, AO::SeqCst);
            SAVED_KBD.store(KBD_TO_COMPOSITOR.swap(false, AO::SeqCst), AO::SeqCst);
            crate::drivers::input::pause(true);
        }
        if gfx != n { all[n].cursor_drawn = false; all[n].redraw(); }
    }
    if gfx == cur || gfx == n { use crate::compat::gfx::{switch, Vt}; switch(if gfx == n { Vt::Back } else { Vt::Away }); }
    if gfx == n {
        GRAPHICS.store(true, AO::SeqCst);
        KBD_TO_COMPOSITOR.store(SAVED_KBD.load(AO::SeqCst), AO::SeqCst);
        crate::drivers::input::pause(false);
        crate::drivers::drm::repaint();
    }
}

/// The text console is on the screen, and something else drew over it.
pub fn refresh() {
    let mut all = CONSOLE.lock();
    if let Some(c) = all.get_mut(crate::tty::active()).filter(|_| !graphics()) { c.cursor_drawn = false; c.redraw(); }
}

static LF_ONLY: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn set_lf_only(on: bool) { LF_ONLY.store(on, core::sync::atomic::Ordering::Relaxed); }
/// Kernel log output always uses CR+LF semantics.
pub fn write_kernel(b: &[u8]) { write_vt(0, b, false); }
pub static GRAPHICS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

#[derive(Clone, Copy)]
/// (`virt`: where the kernel has it mapped, for a driver's own framebuffer: that
/// can be in the card's window, which is not in the map of all memory; else 0)
pub struct FbInfo { pub phys: u64, pub virt: u64, pub width: usize, pub height: usize, pub pitch: usize, pub bpp: usize, pub rshift: u8, pub gshift: u8, pub bshift: u8 }
pub static FBINFO: Mutex<Option<FbInfo>> = Mutex::new(None);

pub fn graphics() -> bool { GRAPHICS.load(core::sync::atomic::Ordering::Relaxed) }

/// Process (thread group) that mapped /dev/fb0 for writing: it owns the
/// display until it exits, like a DRM master (X servers that skip VT setup).
pub static FB_OWNER: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);

pub fn claim_display(tgid: u32) {
    super::fb::MAPPED.store(true, AO::SeqCst);
    own(tgid);
}
fn own(tgid: u32) {
    FB_OWNER.store(tgid, core::sync::atomic::Ordering::SeqCst);
    set_graphics(true);
}

/// A DRM compositor (KWin, weston) reads the keyboard through evdev: while it
/// owns the display the keyboard does not also type into the text console
/// (logind does this on Linux with KDSKBMODE K_OFF).
pub static KBD_TO_COMPOSITOR: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn claim_display_drm(tgid: u32) {
    KBD_TO_COMPOSITOR.store(true, core::sync::atomic::Ordering::SeqCst);
    super::fb::MAPPED.store(false, AO::SeqCst);
    own(tgid);
}

/// Called when a thread group exits.
pub fn release_display(tgid: u32) {
    if tgid != 0 && FB_OWNER.compare_exchange(tgid, 0, core::sync::atomic::Ordering::SeqCst, core::sync::atomic::Ordering::SeqCst).is_ok() {
        KBD_TO_COMPOSITOR.store(false, core::sync::atomic::Ordering::SeqCst);
        super::fb::MAPPED.store(false, AO::SeqCst);
        set_graphics(false);
    }
}

/// KD_GRAPHICS / KD_TEXT: an application owns the framebuffer.
pub fn set_graphics(on: bool) {
    if on {
        super::splash::yield_screen();
        let cur = crate::tty::active();
        let old = GFX_VT.swap(cur, AO::SeqCst);
        GRAPHICS.store(true, AO::SeqCst);
        // a login screen on another terminal had the display until now, and
        // was put on hold when this one came to the front: the new program
        // must not inherit that (its page flips would never finish)
        if old != usize::MAX && old != cur {
            crate::drivers::input::pause(false);
            use crate::compat::gfx::{switch, Vt};
            switch(Vt::Back);
        }
        return;
    }
    let gfx = GFX_VT.swap(usize::MAX, AO::SeqCst);
    crate::drivers::input::pause(false);
    let was = GRAPHICS.swap(false, AO::SeqCst);
    if gfx != usize::MAX { crate::compat::gfx::switch(crate::compat::gfx::Vt::Text); }
    if super::splash::hides() { if was { super::splash::back(); } return; }
    if was || gfx == crate::tty::active() {
        if let Some(c) = CONSOLE.lock().get_mut(crate::tty::active()) { c.redraw(); }
    }
}

/// The text is to be seen from now on (`splash::write`).
pub fn again() {
    if GRAPHICS.load(AO::SeqCst) { return; }
    if let Some(c) = CONSOLE.lock().get_mut(crate::tty::active()) { c.redraw(); c.fb.flush(true); }
}

/// Bytes the terminal wants to send back (DSR/DA replies).
pub static REPLY: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Output to virtual terminal `vt`. `lf_only`: the tty does not map NL to CR NL.
pub fn write_vt(vt: usize, b: &[u8], lf_only: bool) {
    // the VT under a graphical program keeps its text but is not drawn
    let on_screen = vt == crate::tty::active() && !GRAPHICS.load(AO::Relaxed) && !super::splash::hides();
    let reply = {
        let mut all = CONSOLE.lock();
        let old = LF_ONLY.swap(lf_only, AO::Relaxed);
        if let Some(c) = all.get_mut(vt) {
            if on_screen { c.hide_cursor(); }
            let hidden = c.fb.hidden;
            if !on_screen { c.fb.hidden = true; }
            for &x in b { c.feed(x); }
            c.fb.hidden = hidden;
            if on_screen { c.show_cursor(); c.fb.flush(false); }
        }
        LF_ONLY.store(old, AO::Relaxed);
        core::mem::take(&mut *REPLY.lock())
    };
    for x in reply { crate::tty::input_vt(vt, x); }
}

/// Timer tick: push batched scrolls to the screen.
pub fn tick() {
    if GRAPHICS.load(core::sync::atomic::Ordering::Relaxed) { return; }
    if super::splash::hides() { super::splash::tick(); return; }
    if let Some(mut g) = CONSOLE.try_lock() { if let Some(c) = g.get_mut(crate::tty::active()) { c.fb.flush(false); } }
}

/// Flush everything now (panic, shutdown).
pub fn sync() { if super::splash::hides() { return; } if let Some(mut g) = CONSOLE.try_lock() { if let Some(c) = g.get_mut(crate::tty::active()) { c.fb.flush(true); } } }

/// Re-point the console at a write-combining mapping of the framebuffer.
pub fn remap_framebuffer(virt: u64) {
    let hides = super::splash::hides();
    for c in CONSOLE.lock().iter_mut() { c.fb.addr = virt as *mut u32; if !hides { c.fb.dirty = true; c.fb.flush(true); } }
    if hides { super::splash::moved(); }
}

/// A graphics driver has set the screen up anew, with its own framebuffer
/// (`addr`, 32 bits per pixel, blue in the low byte, `pitch` bytes a line):
/// the text consoles move there, and so does /dev/fb0. Their text is kept,
/// reflowed only in the sense that lines are cut or padded.
pub fn adopt(addr: u64, width: usize, height: usize, pitch: usize) {
    let mut all = CONSOLE.lock();
    let on_screen = !GRAPHICS.load(AO::SeqCst) && !super::splash::hides();
    let active = crate::tty::active();
    for (i, c) in all.iter_mut().enumerate() {
        let hidden = i != active;
        c.fb = Framebuffer {
            addr: addr as *mut u32, width, height, stride: pitch / 4,
            shadow: if hidden { Vec::new() } else { vec![0; width * height] },
            rshift: 16, gshift: 8, bshift: 0, dirty: false, last_flush: 0, hidden,
        };
        c.resize(width / c.cw, height / CH);
        c.cursor_drawn = false;
        if !hidden && on_screen { c.redraw(); c.fb.flush(true); }
    }
    let at = |v: u64| crate::compat::bsd::freetnu_vtophys(v as *const u8);
    let phys = at(addr);
    // (/dev/fb0 is one contiguous piece; a scattered framebuffer has none)
    let end = at(addr + (pitch * height) as u64 - 1);
    *FBINFO.lock() = if phys != 0 && end == phys + (pitch * height) as u64 - 1 {
        Some(FbInfo { phys, virt: addr, width, height, pitch, bpp: 32, rshift: 16, gshift: 8, bshift: 0 })
    } else { None };
    drop(all);
    if super::splash::hides() { super::splash::moved(); }
    crate::tty::resized();
}

/// The same for the picture of the start, which waits for nobody (it is also
/// drawn by the timer). The screen belongs to the console in front.
pub fn fb_try() -> Option<(usize, usize, usize, usize, u8, u8, u8)> {
    CONSOLE.try_lock()?.get(crate::tty::active()).map(|c| (c.fb.addr as usize, c.fb.width, c.fb.height, c.fb.stride, c.fb.rshift, c.fb.gshift, c.fb.bshift))
}

/// The framebuffer for the panic screen: (address, width, height, stride, r/g/b shifts).
pub fn fb_raw() -> Option<(usize, usize, usize, usize, u8, u8, u8)> {
    unsafe { CONSOLE.force_unlock(); }
    CONSOLE.lock().first().map(|c| (c.fb.addr as usize, c.fb.width, c.fb.height, c.fb.stride, c.fb.rshift, c.fb.gshift, c.fb.bshift))
}

/// Used by the panic handler: never deadlock on the console lock.
pub fn locked() -> bool { CONSOLE.is_locked() }
pub unsafe fn force_unlock() { CONSOLE.force_unlock(); }

impl Console {
    /// New number of columns and rows; the last lines stay in view.
    fn resize(&mut self, cols: usize, rows: usize) {
        if (cols, rows) == (self.cols, self.rows) || cols == 0 || rows == 0 { return; }
        let blank = Cell { ch: ' ', fg: self.fg, bg: self.bg, bold: false };
        let skip = (self.cy + 1).saturating_sub(rows);
        let (oc, or) = (self.cols, self.rows);
        let fit = |g: &Vec<Cell>, skip: usize| {
            let mut n = vec![blank; cols * rows];
            for y in 0..rows.min(or - skip) { for x in 0..cols.min(oc) { n[y * cols + x] = g[(y + skip) * oc + x]; } }
            n
        };
        self.grid = fit(&self.grid, skip);
        if let Some((g, _, _)) = &mut self.alt { *g = fit(g, 0); }
        self.cols = cols;
        self.rows = rows;
        self.cx = self.cx.min(cols - 1);
        self.cy = (self.cy - skip).min(rows - 1);
        self.saved = (self.saved.0.min(cols - 1), self.saved.1.min(rows - 1));
        if let Some((_, x, y)) = &mut self.alt { *x = (*x).min(cols - 1); *y = (*y).min(rows - 1); }
        self.top = 0;
        self.bot = rows - 1;
    }

    fn feed(&mut self, b: u8) {
        match self.state {
            State::Normal => {
                if self.utf8_left > 0 {
                    if b & 0xC0 == 0x80 {
                        self.utf8_buf = (self.utf8_buf << 6) | (b & 0x3F) as u32;
                        self.utf8_left -= 1;
                        if self.utf8_left == 0 {
                            let ch = char::from_u32(self.utf8_buf).unwrap_or('?');
                            self.put_char(ch);
                        }
                        return;
                    }
                    self.utf8_left = 0;
                }
                match b {
                    0x1B => { self.state = State::Esc; }
                    0x0E => { self.shift_out = true; }
                    0x0F => { self.shift_out = false; }
                    b'\n' | 0x0B | 0x0C => { if !LF_ONLY.load(core::sync::atomic::Ordering::Relaxed) { self.cx = 0; } self.newline(); }
                    b'\r' => { self.cx = 0; }
                    0x08 => { if self.cx > 0 { self.cx -= 1; } }
                    b'\t' => { let n = 8 - (self.cx % 8); for _ in 0..n { self.put_char(' '); } }
                    0x07 => {}
                    0x00..=0x1F => {}
                    0x80..=0xFF => {
                        if b & 0xE0 == 0xC0 { self.utf8_buf = (b & 0x1F) as u32; self.utf8_left = 1; }
                        else if b & 0xF0 == 0xE0 { self.utf8_buf = (b & 0x0F) as u32; self.utf8_left = 2; }
                        else if b & 0xF8 == 0xF0 { self.utf8_buf = (b & 0x07) as u32; self.utf8_left = 3; }
                        else { self.put_char('?'); }
                    }
                    _ => {
                        let gfx = if self.shift_out { self.g1_gfx } else { self.g0_gfx };
                        if gfx { self.put_char(dec_graphics(b)); } else { self.put_char(b as char); }
                    }
                }
            }
            State::Charset(which) => {
                let g = b == b'0';
                if which == b'(' { self.g0_gfx = g; } else { self.g1_gfx = g; }
                self.state = State::Normal;
            }
            // (it ends with BEL or ESC \, and that ESC may begin something else)
            State::Osc => { if b == 0x07 { self.state = State::Normal; } else if b == 0x1B { self.state = State::Esc; } }
            State::Esc => {
                match b {
                    b'(' | b')' => { self.state = State::Charset(b); }
                    // OSC, and the strings nobody here reads: DCS, SOS, PM, APC
                    b']' | b'P' | b'X' | b'^' | b'_' => { self.state = State::Osc; }
                    b'M' => { if self.cy == self.top { self.scroll_down(1); } else if self.cy > 0 { self.cy -= 1; } self.state = State::Normal; }
                    b'D' => { self.newline(); self.state = State::Normal; }
                    b'E' => { self.cx = 0; self.newline(); self.state = State::Normal; }
                    b'[' => { self.state = State::Csi; self.params = [0; 8]; self.nparams = 0; self.private = false; self.other = false; }
                    b'c' => { self.reset(); self.clear_all(); self.state = State::Normal; }
                    b'7' => { self.saved = (self.cx, self.cy); self.state = State::Normal; }
                    b'8' => { (self.cx, self.cy) = self.saved; self.state = State::Normal; }
                    _ => { self.state = State::Normal; }
                }
            }
            State::Csi => {
                match b {
                    b'0'..=b'9' => {
                        if self.nparams == 0 { self.nparams = 1; }
                        let i = self.nparams - 1;
                        if i < 8 { self.params[i] = self.params[i].saturating_mul(10).saturating_add((b - b'0') as u16); }
                    }
                    b';' => { if self.nparams == 0 { self.nparams = 1; } if self.nparams < 8 { self.nparams += 1; } }
                    b'?' => { self.private = true; }
                    // CSI > 4 ; 1 m, CSI 2 SP q...: not what the last letter says alone
                    b'<' | b'=' | b'>' | 0x20..=0x2F => { self.other = true; }
                    // (of those with ? there are only modes here, and CSI ? u asks
                    // for the keyboard protocol where CSI u moves the cursor)
                    0x40..=0x7E => { if !self.other && (!self.private || matches!(b, b'h' | b'l' | b'J' | b'K')) { self.csi(b); } self.state = State::Normal; }
                    _ => { self.state = State::Normal; }
                }
            }
        }
    }

    fn p(&self, i: usize, def: u16) -> usize {
        if i < self.nparams && self.params[i] != 0 { self.params[i] as usize } else { def as usize }
    }

    fn csi(&mut self, f: u8) {
        match f {
            b'm' => {
                if self.nparams == 0 { self.reset(); return; }
                let mut i = 0;
                while i < self.nparams.min(8) {
                    let v = self.params[i];
                    i += 1;
                    match v {
                        38 | 48 if i < self.nparams => {
                            let col = if self.params[i] == 5 && i + 1 < self.nparams + 1 {
                                let c = xterm256(self.params[(i + 1).min(7)] as u8); i += 2; c
                            } else if self.params[i] == 2 {
                                let c = ((self.params[(i + 1).min(7)] as u32 & 255) << 16) | ((self.params[(i + 2).min(7)] as u32 & 255) << 8) | (self.params[(i + 3).min(7)] as u32 & 255);
                                i += 4; c
                            } else { i += 1; continue };
                            if v == 38 { self.fg = col; } else { self.bg = col; }
                        }
                        10 => self.shift_out = false,
                        11 => self.shift_out = true,
                        0 => self.reset(),
                        1 => self.bold = true,
                        22 => self.bold = false,
                        7 => self.reverse = true,
                        27 => self.reverse = false,
                        30..=37 => self.fg = PALETTE[(v - 30) as usize],
                        39 => self.fg = PALETTE[DEFAULT_FG as usize],
                        40..=47 => self.bg = PALETTE[(v - 40) as usize],
                        49 => self.bg = PALETTE[DEFAULT_BG as usize],
                        90..=97 => self.fg = PALETTE[(v - 90 + 8) as usize],
                        100..=107 => self.bg = PALETTE[(v - 100 + 8) as usize],
                        _ => {}
                    }
                }
            }
            b'H' | b'f' => {
                self.cy = (self.p(0, 1) - 1).min(self.rows - 1);
                self.cx = (self.p(1, 1) - 1).min(self.cols - 1);
            }
            b'A' => { self.cy = self.cy.saturating_sub(self.p(0, 1)); }
            b'B' => { self.cy = (self.cy + self.p(0, 1)).min(self.rows - 1); }
            b'C' => { self.cx = (self.cx + self.p(0, 1)).min(self.cols - 1); }
            b'D' => { self.cx = self.cx.saturating_sub(self.p(0, 1)); }
            b'G' => { self.cx = (self.p(0, 1) - 1).min(self.cols - 1); }
            b'd' => { self.cy = (self.p(0, 1) - 1).min(self.rows - 1); }
            b'J' => {
                let mode = if self.nparams == 0 { 0 } else { self.params[0] };
                match mode {
                    0 => {
                        self.clear_range(self.cy * self.cols + self.cx, self.cols * self.rows);
                    }
                    1 => { self.clear_range(0, self.cy * self.cols + self.cx + 1); }
                    _ => { self.clear_range(0, self.cols * self.rows); }
                }
            }
            b'K' => {
                let mode = if self.nparams == 0 { 0 } else { self.params[0] };
                let row = self.cy * self.cols;
                match mode {
                    0 => self.clear_range(row + self.cx, row + self.cols),
                    1 => self.clear_range(row, row + self.cx + 1),
                    _ => self.clear_range(row, row + self.cols),
                }
            }
            b'r' => {
                let t = self.p(0, 1) - 1;
                let b = (self.p(1, self.rows as u16) - 1).min(self.rows - 1);
                if t < b { self.top = t; self.bot = b; } else { self.top = 0; self.bot = self.rows - 1; }
                self.cx = 0; self.cy = 0;
            }
            b'L' => { if self.cy >= self.top && self.cy <= self.bot { let t = self.top; self.top = self.cy; self.scroll_down(self.p(0, 1)); self.top = t; } }
            b'M' => { if self.cy >= self.top && self.cy <= self.bot { let t = self.top; self.top = self.cy; self.scroll_up(self.p(0, 1)); self.top = t; } }
            b'S' => { self.scroll_up(self.p(0, 1)); }
            b'T' => { self.scroll_down(self.p(0, 1)); }
            b'P' => {
                let n = self.p(0, 1).min(self.cols - self.cx.min(self.cols));
                let row = self.cy * self.cols;
                let cx = self.cx.min(self.cols);
                self.grid.copy_within(row + cx + n..row + self.cols, row + cx);
                let blank = self.blank();
                for c in &mut self.grid[row + self.cols - n..row + self.cols] { *c = blank; }
                for x in cx..self.cols { self.draw_cell(x, self.cy); }
            }
            b'@' => {
                let cx = self.cx.min(self.cols);
                let n = self.p(0, 1).min(self.cols - cx);
                let row = self.cy * self.cols;
                self.grid.copy_within(row + cx..row + self.cols - n, row + cx + n);
                let blank = self.blank();
                for c in &mut self.grid[row + cx..row + cx + n] { *c = blank; }
                for x in cx..self.cols { self.draw_cell(x, self.cy); }
            }
            b'X' => {
                let row = self.cy * self.cols;
                let cx = self.cx.min(self.cols);
                let n = self.p(0, 1).min(self.cols - cx);
                self.clear_range(row + cx, row + cx + n);
            }
            b'E' => { self.cx = 0; self.cy = (self.cy + self.p(0, 1)).min(self.rows - 1); }
            b'F' => { self.cx = 0; self.cy = self.cy.saturating_sub(self.p(0, 1)); }
            b'`' => { self.cx = (self.p(0, 1) - 1).min(self.cols - 1); }
            b'e' => { self.cy = (self.cy + self.p(0, 1)).min(self.rows - 1); }
            b'a' => { self.cx = (self.cx + self.p(0, 1)).min(self.cols - 1); }
            b'n' => {
                if self.p(0, 0) == 6 {
                    let r = alloc::format!("\x1b[{};{}R", self.cy + 1, self.cx.min(self.cols - 1) + 1);
                    REPLY.lock().extend_from_slice(r.as_bytes());
                } else if self.p(0, 0) == 5 { REPLY.lock().extend_from_slice(b"\x1b[0n"); }
            }
            b'c' if !self.private => { REPLY.lock().extend_from_slice(b"\x1b[?6c"); }
            b'h' | b'l' if self.private => {
                let on = f == b'h';
                for i in 0..self.nparams.max(1) {
                    match self.params[i] {
                        25 => self.cursor_visible = on,
                        1049 | 47 | 1047 => {
                            if on && self.alt.is_none() {
                                self.alt = Some((self.grid.clone(), self.cx, self.cy));
                                self.clear_range(0, self.cols * self.rows);
                            } else if !on {
                                if let Some((g, x, y)) = self.alt.take() { self.grid = g; self.cx = x; self.cy = y; self.redraw(); }
                            }
                        }
                        _ => {}
                    }
                }
            }
            b's' => { self.saved = (self.cx, self.cy); }
            b'u' => { (self.cx, self.cy) = self.saved; }
            _ => {}
        }
    }

    fn reset(&mut self) {
        self.fg = PALETTE[DEFAULT_FG as usize];
        self.bg = PALETTE[DEFAULT_BG as usize];
        self.bold = false;
        self.reverse = false;
    }

    fn clear_all(&mut self) { self.clear_range(0, self.cols * self.rows); self.cx = 0; self.cy = 0; }

    fn clear_range(&mut self, from: usize, to: usize) {
        let bg = if self.reverse { self.fg } else { self.bg };
        let to = to.min(self.cols * self.rows);
        if from == 0 && to == self.cols * self.rows {
            for c in self.grid.iter_mut() { *c = Cell { ch: ' ', fg: self.fg, bg, bold: false }; }
            let col = self.fb.color(bg);
            let (w, h) = (self.fb.width, self.fb.height);
            self.fb.fill_rect(0, 0, w, h, col);
            return;
        }
        for i in from..to {
            self.grid[i] = Cell { ch: ' ', fg: self.fg, bg, bold: false };
            self.draw_cell(i % self.cols, i / self.cols);
        }
    }

    fn put_char(&mut self, ch: char) {
        if self.cx >= self.cols { self.cx = 0; self.newline(); }
        let (fg, bg) = if self.reverse { (self.bg, self.fg) } else { (self.fg, self.bg) };
        let i = self.cy * self.cols + self.cx;
        self.grid[i] = Cell { ch, fg, bg, bold: self.bold };
        self.draw_cell(self.cx, self.cy);
        self.cx += 1;
    }

    fn newline(&mut self) {
        if self.cy == self.bot && (self.top != 0 || self.bot != self.rows - 1) { self.scroll_up(1); return; }
        if self.cy + 1 >= self.rows {
            let cols = self.cols;
            self.grid.copy_within(cols.., 0);
            let blank = Cell { ch: ' ', fg: self.fg, bg: PALETTE[DEFAULT_BG as usize], bold: false };
            let n = self.grid.len();
            for c in &mut self.grid[n - cols..] { *c = blank; }
            let bg = self.fb.color(PALETTE[DEFAULT_BG as usize]);
            self.fb.scroll(CH, bg);
        } else {
            self.cy += 1;
        }
    }

    fn redraw(&mut self) {
        self.fb.dirty = true;
        for y in 0..self.rows { for x in 0..self.cols { self.draw_cell(x, y); } }
        self.fb.flush(true);
    }

    fn blank(&self) -> Cell { Cell { ch: ' ', fg: self.fg, bg: if self.reverse { self.fg } else { self.bg }, bold: false } }

    /// Scroll the scroll region up by n lines.
    fn scroll_up(&mut self, n: usize) {
        let (t, b, cols) = (self.top, self.bot, self.cols);
        let n = n.min(b - t + 1);
        if t == 0 && b == self.rows - 1 && n == 1 {
            self.grid.copy_within(cols.., 0);
            let blank = self.blank();
            let len = self.grid.len();
            for c in &mut self.grid[len - cols..] { *c = blank; }
            let bg = self.fb.color(blank.bg);
            self.fb.scroll(CH, bg);
            return;
        }
        self.grid.copy_within((t + n) * cols..(b + 1) * cols, t * cols);
        let blank = self.blank();
        for c in &mut self.grid[(b + 1 - n) * cols..(b + 1) * cols] { *c = blank; }
        for y in t..=b { for x in 0..cols { self.draw_cell(x, y); } }
    }

    fn scroll_down(&mut self, n: usize) {
        let (t, b, cols) = (self.top, self.bot, self.cols);
        let n = n.min(b - t + 1);
        self.grid.copy_within(t * cols..(b + 1 - n) * cols, (t + n) * cols);
        let blank = self.blank();
        for c in &mut self.grid[t * cols..(t + n) * cols] { *c = blank; }
        for y in t..=b { for x in 0..cols { self.draw_cell(x, y); } }
    }

    fn draw_cell(&mut self, x: usize, y: usize) {
        let cell = self.grid[y * self.cols + x];
        self.draw_glyph(x, y, cell, false);
    }

    fn draw_glyph(&mut self, x: usize, y: usize, cell: Cell, invert: bool) {
        let (fgc, bgc) = if invert { (cell.bg, cell.fg) } else { (cell.fg, cell.bg) };
        let px = x * self.cw;
        let py = y * CH;
        if let Some(bits) = box_glyph(cell.ch, self.cw) {
            let fg = self.fb.color(fgc);
            let bg = self.fb.color(bgc);
            for row in 0..CH {
                for col in 0..self.cw {
                    let on = bits(col, row, self.cw, CH);
                    self.fb.put(px + col, py + row, if on { fg } else { bg });
                }
            }
            return;
        }
        let weight = if cell.bold { FontWeight::Bold } else { FontWeight::Regular };
        let ch = match cell.ch {
            '\u{2010}'..='\u{2015}' | '\u{2212}' => '-',
            '\u{2018}' | '\u{2019}' | '\u{201A}' => '\'',
            '\u{201C}' | '\u{201D}' | '\u{201E}' => '"',
            '\u{2022}' => '*',
            '\u{2026}' => '.',
            '\u{2192}' => '>', '\u{2190}' => '<', '\u{2191}' => '^', '\u{2193}' => 'v',
            c => c,
        };
        let r = get_raster(ch, weight, RasterHeight::Size16)
            .or_else(|| get_raster('?', weight, RasterHeight::Size16));
        let Some(r) = r else { return };
        for (row, line) in r.raster().iter().enumerate() {
            for (col, &a) in line.iter().enumerate() {
                let c = blend(bgc, fgc, a);
                let c = self.fb.color(c);
                if px + col < self.fb.width && py + row < self.fb.height {
                    self.fb.put(px + col, py + row, c);
                }
            }
        }
    }

    fn show_cursor(&mut self) {
        if !self.cursor_visible || self.cx >= self.cols { return; }
        let cell = self.grid[self.cy * self.cols + self.cx];
        let c = self.fb.color(cell.fg);
        let px = self.cx * self.cw;
        let py = self.cy * CH;
        self.fb.fill_rect(px, py + CH - 2, self.cw, 2, c);
        self.cursor_drawn = true;
    }

    fn hide_cursor(&mut self) {
        if self.cursor_drawn && self.cx < self.cols {
            self.draw_cell(self.cx, self.cy);
        }
        self.cursor_drawn = false;
    }
}

/// DEC special graphics (line drawing) charset.
fn dec_graphics(b: u8) -> char {
    match b {
        b'j' => '┘', b'k' => '┐', b'l' => '┌', b'm' => '└', b'n' => '┼', b'q' => '─', b't' => '├', b'u' => '┤',
        b'v' => '┴', b'w' => '┬', b'x' => '│', b'a' => '▒', b'0' => '█', b'`' => '*', b'~' => '·', b'f' => '°',
        b'g' => '±', b'y' => '<', b'z' => '>', b'{' => 'π', b'|' => '≠', b'}' => '£', b'h' => '▒', b'+' => '>', b',' => '<',
        b'-' => '^', b'.' => 'v', b'o' | b'p' => '─', b'r' | b's' => '_',
        c => c as char,
    }
}

fn xterm256(n: u8) -> u32 {
    match n {
        0..=15 => PALETTE[n as usize],
        16..=231 => {
            let n = n - 16;
            let lv = |v: u8| if v == 0 { 0 } else { 55 + v as u32 * 40 };
            (lv(n / 36) << 16) | (lv((n / 6) % 6) << 8) | lv(n % 6)
        }
        _ => { let g = 8 + (n as u32 - 232) * 10; (g << 16) | (g << 8) | g }
    }
}

fn blend(bg: u32, fg: u32, a: u8) -> u32 {
    let a = a as u32;
    let ch = |s: u32| -> u32 {
        let b = (bg >> s) & 0xff; let f = (fg >> s) & 0xff;
        ((f * a + b * (255 - a)) / 255) << s
    };
    ch(16) | ch(8) | ch(0)
}

type BoxFn = fn(usize, usize, usize, usize) -> bool;

/// Procedural box-drawing / block glyphs (the bitmap font lacks them).
fn box_glyph(c: char, _cw: usize) -> Option<BoxFn> {
    // segments: left, right, up, down; double lines handled as thick
    fn seg(x: usize, y: usize, w: usize, h: usize, l: bool, r: bool, u: bool, d: bool, dbl: bool) -> bool {
        let mx = w / 2; let my = h / 2;
        let t = if dbl { 1 } else { 0 };
        let on_h = (y as isize - my as isize).unsigned_abs() <= t
            && ((l && x <= mx) || (r && x >= mx));
        let on_v = (x as isize - mx as isize).unsigned_abs() <= t
            && ((u && y <= my) || (d && y >= my));
        on_h || on_v
    }
    Some(match c {
        '─' => |x, y, w, h| seg(x, y, w, h, true, true, false, false, false),
        '│' => |x, y, w, h| seg(x, y, w, h, false, false, true, true, false),
        '┌' => |x, y, w, h| seg(x, y, w, h, false, true, false, true, false),
        '┐' => |x, y, w, h| seg(x, y, w, h, true, false, false, true, false),
        '└' => |x, y, w, h| seg(x, y, w, h, false, true, true, false, false),
        '┘' => |x, y, w, h| seg(x, y, w, h, true, false, true, false, false),
        '├' => |x, y, w, h| seg(x, y, w, h, false, true, true, true, false),
        '┤' => |x, y, w, h| seg(x, y, w, h, true, false, true, true, false),
        '┬' => |x, y, w, h| seg(x, y, w, h, true, true, false, true, false),
        '┴' => |x, y, w, h| seg(x, y, w, h, true, true, true, false, false),
        '┼' => |x, y, w, h| seg(x, y, w, h, true, true, true, true, false),
        '═' => |x, y, w, h| seg(x, y, w, h, true, true, false, false, true),
        '║' => |x, y, w, h| seg(x, y, w, h, false, false, true, true, true),
        '╔' => |x, y, w, h| seg(x, y, w, h, false, true, false, true, true),
        '╗' => |x, y, w, h| seg(x, y, w, h, true, false, false, true, true),
        '╚' => |x, y, w, h| seg(x, y, w, h, false, true, true, false, true),
        '╝' => |x, y, w, h| seg(x, y, w, h, true, false, true, false, true),
        '█' => |_, _, _, _| true,
        '▀' => |_, y, _, h| y < h / 2,
        '▄' => |_, y, _, h| y >= h / 2,
        '░' => |x, y, _, _| (x + y * 2) % 4 == 0,
        '▒' => |x, y, _, _| (x + y) % 2 == 0,
        '▓' => |x, y, _, _| (x + y * 2) % 4 != 0,
        '▶' => |x, y, w, h| { let my = h / 2; let dy = (y as isize - my as isize).unsigned_abs(); x >= 1 && x < w - 1 && dy <= (w - 1 - x).min(h / 3) && y > 2 && y < h - 2 },
        _ => return None,
    })
}
