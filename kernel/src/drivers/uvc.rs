//! USB cameras (USB Video Class 1.0 to 1.5) as /dev/videoN with the V4L2
//! interface: formats and frame rates the camera names, memory-mapped buffers,
//! the usual controls (brightness, exposure, focus...).
//!
//! Each streaming interface is a device of its own: laptops with a face-login
//! camera have a second one that sees infrared.
//!
//! The camera announces its formats in class descriptors, agrees on one in a
//! probe/commit exchange, and sends payloads: a header that says which picture
//! the bytes belong to (a bit that toggles with every picture) and where it
//! ends. `sink` puts them together, in the interrupt, straight into the buffer
//! the program has queued.
//!
//! Lock order: xhci calls `sink` with its lock held, so nothing here calls
//! xhci with CAMS locked.
use super::xhci::{self, UIoctl};
use crate::arch::pit;
use crate::mm::shm::ShmObj;
use alloc::collections::VecDeque;
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use spin::Mutex;

/// A picture size of a format, and the intervals (100 ns units) it comes in
struct Frame { index: u8, w: u32, h: u32, size: u32, default: u32, intervals: Vec<u32>, range: bool }
struct Format { index: u8, fourcc: u32, bpp: u32, compressed: bool, name: &'static str, frames: Vec<Frame> }
/// An alternate setting: bytes in a packet, more packets per interval, bInterval
struct Alt { alt: u8, mps: u32, burst: u8, int: u8 }
struct Ctrl { id: u32, unit: u8, sel: u8, len: u8, name: &'static str, kind: u32, signed: bool, range: Option<[i32; 4]> }

struct Buf { obj: Arc<ShmObj>, queued: bool, done: bool, used: u32, error: bool, us: u64, seq: u32 }

struct Cam {
    n: u8, uid: u32, bus: u8, dev: u8, name: String, ids: (u16, u16),
    vc: u8, vs: u8, ep: u8, bulk: bool, uvc: u16,
    formats: Vec<Format>, alts: Vec<Alt>, ctrls: Vec<Ctrl>,
    /// what is set: format, frame (positions), interval
    fmt: usize, frame: usize, interval: u32, size: u32, payload: u32,
    /// the open file that has the buffers
    owner: usize, bufs: Vec<Buf>, queue: VecDeque<usize>, ready: VecDeque<usize>,
    on: bool, seq: u32,
    /// the picture being put together: its toggle bit, buffer, bytes, damage
    fid: u8, cur: Option<usize>, got: usize, bad: bool, wait: bool, t0: u64,
    /// bulk: bytes of the payload still to come
    rest: usize, skip: bool,
}

static CAMS: Mutex<Vec<Cam>> = Mutex::new(Vec::new());

fn u16at(d: &[u8], o: usize) -> u16 { d.get(o..o + 2).map_or(0, |b| u16::from_le_bytes([b[0], b[1]])) }
fn u32at(d: &[u8], o: usize) -> u32 { d.get(o..o + 4).map_or(0, |b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])) }
const fn cc(s: &[u8; 4]) -> u32 { u32::from_le_bytes(*s) }

/// The descriptors of a configuration, one after the other
fn each(d: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut i = 0;
    core::iter::from_fn(move || {
        let l = *d.get(i)? as usize;
        if l < 2 || i + l > d.len() { return None; }
        i += l;
        Some(&d[i - l..i])
    })
}

pub fn is_camera(cfg: &[u8]) -> bool {
    let has = |sub| each(cfg).any(|d| d.len() >= 9 && d[1] == 4 && d[5] == 0x0E && d[6] == sub);
    has(1) && has(2)
}

/// Its interfaces of the video class
pub fn interfaces(cfg: &[u8]) -> Vec<u8> {
    let mut v: Vec<u8> = each(cfg).filter(|d| d.len() >= 9 && d[1] == 4 && d[5] == 0x0E).map(|d| d[2]).collect();
    v.sort_unstable(); v.dedup();
    v
}

fn fourcc(guid: &[u8]) -> Option<(u32, &'static str)> {
    Some(match &guid[..4] {
        b"YUY2" => (cc(b"YUYV"), "YUYV 4:2:2"), b"NV12" => (cc(b"NV12"), "Y/UV 4:2:0"), b"UYVY" => (cc(b"UYVY"), "UYVY 4:2:2"),
        b"I420" => (cc(b"YU12"), "Planar YUV 4:2:0"), b"YV12" => (cc(b"YV12"), "Planar YVU 4:2:0"),
        b"Y800" | b"Y8  " | b"GREY" => (cc(b"GREY"), "8-bit Greyscale"), b"Y16 " => (cc(b"Y16 "), "16-bit Greyscale"),
        b"H264" => (cc(b"H264"), "H.264"), b"H265" | b"HEVC" => (cc(b"HEVC"), "HEVC"),
        // D3DFMT_L8, the infrared cameras of face login
        [0x32, 0, 0, 0] => (cc(b"GREY"), "8-bit Greyscale"),
        _ => return None,
    })
}

const INT: u32 = 1; const BOOL: u32 = 2; const MENU: u32 = 3;
/// Controls of the processing unit: bit in bmControls, selector, bytes, V4L2 number
const PU: [(u32, u8, u8, u32, &str, u32, bool); 11] = [
    (0, 2, 2, 0x980900, "Brightness", INT, true), (1, 3, 2, 0x980901, "Contrast", INT, false), (3, 7, 2, 0x980902, "Saturation", INT, false),
    (2, 6, 2, 0x980903, "Hue", INT, true), (12, 11, 1, 0x98090C, "White Balance, Automatic", BOOL, false), (5, 9, 2, 0x980910, "Gamma", INT, false),
    (9, 4, 2, 0x980913, "Gain", INT, false), (10, 5, 1, 0x980918, "Power Line Frequency", MENU, false), (6, 10, 2, 0x98091A, "White Balance Temperature", INT, false),
    (4, 8, 2, 0x98091B, "Sharpness", INT, false), (8, 1, 2, 0x98091C, "Backlight Compensation", INT, false),
];
/// Controls of the camera terminal
const CT: [(u32, u8, u8, u32, &str, u32, bool); 5] = [
    (1, 2, 1, 0x9A0901, "Auto Exposure", MENU, false), (3, 4, 4, 0x9A0902, "Exposure Time, Absolute", INT, false),
    (5, 6, 2, 0x9A090A, "Focus, Absolute", INT, false), (17, 8, 1, 0x9A090C, "Focus, Automatic Continuous", BOOL, false),
    (9, 11, 2, 0x9A090D, "Zoom, Absolute", INT, false),
];
const EXPOSURE_AUTO: u32 = 0x9A0901;
const LINE_FREQ: u32 = 0x980918;
const MENUS: [(u32, &[&str]); 2] = [(LINE_FREQ, &["Disabled", "50 Hz", "60 Hz"]), (EXPOSURE_AUTO, &["Auto Mode", "Manual Mode", "Shutter Priority Mode", "Aperture Priority Mode"])];

/// Make a device of every streaming interface of a camera.
fn found(uid: u32, bus: u8, dev: u8, desc: &[u8]) {
    let cfg = &desc[18.min(desc.len())..];
    let (mut class, mut iface, mut alt) = ((0, 0), 0u8, 0u8);
    let (mut vc, mut uvc, mut ctrls) = (0u8, 0u16, Vec::new());
    let mut cams: Vec<Cam> = Vec::new();
    let name = product(uid, desc);
    for d in each(cfg) {
        match d[1] {
            4 if d.len() >= 9 => {
                class = (d[5], d[6]); iface = d[2]; alt = d[3];
                if class == (0x0E, 1) { vc = iface; }
                if class == (0x0E, 2) && !cams.iter().any(|c| c.vs == iface) {
                    cams.push(Cam { n: 0, uid, bus, dev, name: name.clone(), ids: (u16at(desc, 8), u16at(desc, 10)), vc, vs: iface, ep: 0, bulk: false, uvc,
                        formats: Vec::new(), alts: Vec::new(), ctrls: Vec::new(), fmt: 0, frame: 0, interval: 0, size: 0, payload: 0,
                        owner: 0, bufs: Vec::new(), queue: VecDeque::new(), ready: VecDeque::new(), on: false, seq: 0,
                        fid: 2, cur: None, got: 0, bad: false, wait: false, t0: 0, rest: 0, skip: false });
                }
            }
            0x24 if class == (0x0E, 1) && d.len() >= 5 => {
                let mut add = |unit: u8, bits: u32, table: &[(u32, u8, u8, u32, &'static str, u32, bool)]| for t in table {
                    if bits >> t.0 & 1 != 0 { ctrls.push(Ctrl { id: t.3, unit, sel: t.1, len: t.2, name: t.4, kind: t.5, signed: t.6, range: None }); }
                };
                let bits = |o: usize, n: usize| (0..n.min(4)).fold(0u32, |a, k| a | (*d.get(o + k).unwrap_or(&0) as u32) << (8 * k));
                match d[2] {
                    1 => uvc = u16at(d, 3),
                    2 if u16at(d, 4) == 0x0201 && d.len() >= 15 => add(d[3], bits(15, d[14] as usize), &CT),
                    5 if d.len() >= 8 => add(d[3], bits(8, d[7] as usize), &PU),
                    _ => {}
                }
            }
            0x24 if class == (0x0E, 2) && d.len() >= 4 => {
                let Some(c) = cams.last_mut() else { continue };
                match d[2] {
                    1 if d.len() >= 7 => c.ep = d[6],
                    4 if d.len() >= 22 => { let (f, n) = fourcc(&d[5..]).unwrap_or((0, "")); c.formats.push(Format { index: d[3], fourcc: f, bpp: d[21] as u32, compressed: false, name: n, frames: Vec::new() }); }
                    6 => c.formats.push(Format { index: d[3], fourcc: cc(b"MJPG"), bpp: 0, compressed: true, name: "Motion-JPEG", frames: Vec::new() }),
                    0x10 if d.len() >= 22 => { let (f, n) = fourcc(&d[5..]).unwrap_or((0, "")); c.formats.push(Format { index: d[3], fourcc: f, bpp: d[21] as u32, compressed: true, name: n, frames: Vec::new() }); }
                    k @ (5 | 7 | 0x11) if d.len() >= 26 => {
                        let Some(f) = c.formats.last_mut() else { continue };
                        // the frame-based descriptor has no buffer size, but a line length in its place
                        let (size, default, count, first) = if k == 0x11 { (0, u32at(d, 17), d[21], 26) } else { (u32at(d, 17), u32at(d, 21), d[25], 26) };
                        let v: Vec<u32> = (0..if count == 0 { 3 } else { count as usize }).map(|i| u32at(d, first + 4 * i)).filter(|&i| i > 0).collect();
                        let (w, h) = (u16at(d, 5) as u32, u16at(d, 7) as u32);
                        if v.is_empty() || w == 0 || h == 0 { continue; }
                        let size = if f.compressed { size.max(w * h) } else { w * h * f.bpp / 8 };
                        f.frames.push(Frame { index: d[3], w, h, size, default: if default == 0 { v[0] } else { default }, intervals: v, range: count == 0 });
                    }
                    _ => {}
                }
            }
            5 if class == (0x0E, 2) && d.len() >= 7 => if let Some(c) = cams.last_mut() {
                if d[2] != c.ep { continue; }
                let m = u16at(d, 4) as u32;
                if d[3] & 3 == 2 { c.bulk = true; }
                c.alts.push(Alt { alt, mps: m & 0x7FF, burst: (m >> 11 & 3) as u8, int: d[6] });
            },
            0x30 if class == (0x0E, 2) && d.len() >= 6 => if let Some(a) = cams.last_mut().and_then(|c| c.alts.last_mut()) { a.burst = d[2]; },
            _ => {}
        }
        let _ = iface;
    }
    for (k, mut c) in cams.into_iter().enumerate() {
        for f in c.formats.iter_mut() { if f.fourcc == 0 { f.frames.clear(); } }
        c.formats.retain(|f| !f.frames.is_empty());
        if c.formats.is_empty() || c.alts.is_empty() { crate::klog!("uvc: {}: no picture format this driver knows", c.name); continue; }
        if k == 0 { c.ctrls = core::mem::take(&mut ctrls); c.ctrls.sort_by_key(|c| c.id); }
        c.interval = c.formats[0].frames[0].default; c.size = c.formats[0].frames[0].size;
        let mut all = CAMS.lock();
        c.n = (0..64).find(|n| !all.iter().any(|c| c.n == *n)).unwrap_or(63);
        crate::klog!("uvc: {} is /dev/video{}: {}", c.name, c.n, c.formats.iter().map(|f| format!("{} up to {}x{}", f.name, f.frames.iter().map(|x| x.w).max().unwrap_or(0), f.frames.iter().map(|x| x.h).max().unwrap_or(0))).collect::<Vec<_>>().join(", "));
        files(&c, k);
        all.push(c);
    }
}

fn product(uid: u32, desc: &[u8]) -> String {
    let mut b = [0u8; 255];
    let s = desc.get(15).copied().unwrap_or(0);
    if s != 0 {
        if let Ok(n) = xhci::control(uid, [0x80, 6, s, 3, 0x09, 0x04, 255, 0], &mut b) {
            let n = n.min(b[0] as usize) & !1;
            let t: String = char::decode_utf16(b[2..n.max(2)].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).filter_map(|c| c.ok()).filter(|c| !c.is_control()).collect();
            if !t.trim().is_empty() { return String::from(t.trim()); }
        }
    }
    String::from("USB Camera")
}

/// /dev/videoN and what udev's libraries read about it
fn files(c: &Cam, index: usize) {
    use crate::fs::vfs::{self, Device, Kind};
    let file = |p: &str, t: &str| { let _ = vfs::unlink(p, false); let _ = vfs::create(p, Kind::File(Vec::from(t.as_bytes())), 0o444, 0, 0); };
    let link = |p: &str, t: &str| { let _ = vfs::unlink(p, false); let _ = vfs::create(p, Kind::Symlink(String::from(t)), 0o777, 0, 0); };
    let n = c.n;
    let _ = vfs::unlink(&format!("/dev/video{}", n), false);
    // group video; like the sound devices usable by the user at the desktop
    let _ = vfs::create(&format!("/dev/video{}", n), Kind::Dev(Device::Video(n)), 0o666, 0, 27);
    let usb = format!("/sys/devices/virtual/usb/{}-{}:1.{}", c.bus, c.dev, c.vs);
    let d = format!("{}/video4linux/video{}", usb, n);
    for p in ["/sys/class/video4linux", "/sys/dev/char", d.as_str()] { let _ = vfs::mkdir_p(p, 0o755, 0, 0); }
    file(&format!("{}/name", d), &format!("{}\n", c.name));
    file(&format!("{}/index", d), &format!("{}\n", index));
    file(&format!("{}/dev", d), &format!("81:{}\n", n));
    file(&format!("{}/uevent", d), &format!("MAJOR=81\nMINOR={}\nDEVNAME=video{}\n", n, n));
    file(&format!("{}/uevent", usb), &format!("DEVTYPE=usb_interface\nDRIVER=uvcvideo\nPRODUCT={:x}/{:x}/1\n", c.ids.0, c.ids.1));
    file(&format!("{}/idVendor", usb), &format!("{:04x}\n", c.ids.0));
    file(&format!("{}/idProduct", usb), &format!("{:04x}\n", c.ids.1));
    link(&format!("{}/subsystem", d), "/sys/class/video4linux");
    link(&format!("{}/device", d), "../..");
    link(&format!("/sys/class/video4linux/video{}", n), &d);
    link(&format!("/sys/dev/char/81:{}", n), &d);
}

/// Cameras plugged in or out since the last look (from a system call).
pub fn service() {
    for (uid, bus, dev, desc) in xhci::video_news() {
        if let Some(d) = desc { found(uid, bus, dev, &d); continue; }
        let gone: Vec<Cam> = CAMS.lock().extract_if(.., |c| c.uid == uid).collect();
        for c in gone {
            for p in [format!("/dev/video{}", c.n), format!("/sys/class/video4linux/video{}", c.n), format!("/sys/dev/char/81:{}", c.n)] { let _ = crate::fs::vfs::unlink(&p, false); }
            crate::klog!("uvc: {} (/dev/video{}) is gone", c.name, c.n);
        }
        crate::proc::event();
    }
}

// ------------------------------------------------------------ the pictures

impl Cam {
    fn format(&self) -> &Format { &self.formats[self.fmt] }

    /// A piece of a picture, header included.
    fn payload(&mut self, d: &[u8]) -> bool {
        if d.len() < 2 || d[0] < 2 || d[0] as usize > d.len() { self.bad = true; return false; }
        let (fid, flags, d) = (d[1] & 1, d[1], &d[d[0] as usize..]);
        let mut news = false;
        if fid != self.fid {
            // the last one had no end mark
            if self.got > 0 && !self.wait { news = self.finish(); }
            self.fid = fid; self.wait = false; self.got = 0; self.bad = false;
        }
        if self.wait { return news; }
        if self.got == 0 && !d.is_empty() { self.t0 = pit::uptime_us(); if self.cur.is_none() { self.cur = self.queue.pop_front(); } }
        if flags & 0x40 != 0 { self.bad = true; }
        self.data(d);
        if flags & 2 != 0 && self.got > 0 { news |= self.finish(); self.wait = true; }
        news
    }

    fn data(&mut self, d: &[u8]) {
        let room = (self.size as usize).saturating_sub(self.got);
        if d.len() > room { self.bad = true; }
        if let Some(b) = self.cur { self.bufs[b].obj.write(self.got as u64, &d[..d.len().min(room)]); }
        self.got += d.len().min(room);
    }

    /// The picture is complete. A damaged one is dropped, its buffer used again.
    fn finish(&mut self) -> bool {
        self.seq = self.seq.wrapping_add(1);
        let whole = !self.bad && (self.format().compressed || self.got == self.size as usize);
        let Some(b) = self.cur else { return false };
        if !whole { return false; }
        self.cur = None;
        let (seq, got, us) = (self.seq, self.got as u32, self.t0);
        let x = &mut self.bufs[b];
        x.queued = false; x.done = true; x.used = got; x.us = us; x.seq = seq; x.error = false;
        self.ready.push_back(b);
        true
    }

    /// A transfer of a bulk endpoint: payloads may be longer than one.
    fn bulk(&mut self, d: &[u8]) -> bool {
        let max = self.payload as usize;
        let short = d.len() % (32 * 1024) != 0;
        if self.rest == 0 {
            let before = (self.got, self.fid);
            let news = self.payload(d);
            self.skip = self.wait || before == (self.got, self.fid) && d.len() > 12;
            self.rest = if short || d.len() >= max { 0 } else { max - d.len() };
            return news;
        }
        if !self.skip { self.data(d); }
        self.rest = if short { 0 } else { self.rest.saturating_sub(d.len()) };
        false
    }

    fn drop_buffers(&mut self) { self.bufs.clear(); self.queue.clear(); self.ready.clear(); self.cur = None; }
}

fn sink(uid: u32, _ep: u8, d: &[u8]) {
    let Some(mut cams) = CAMS.try_lock() else { return };
    // both cameras of one device do not send at once: there is one stream
    let Some(c) = cams.iter_mut().find(|c| c.uid == uid && c.on) else { return };
    if if c.bulk { c.bulk(d) } else { c.payload(d) } { drop(cams); crate::proc::event(); }
}

/// Bytes of the probe/commit block of the camera's version of the class
fn probe_len(uvc: u16) -> usize { if uvc >= 0x150 { 48 } else if uvc >= 0x110 { 34 } else { 26 } }

/// Agree with the camera on what it will send. Returns (bytes of a picture, bytes of a payload).
fn negotiate(uid: u32, vs: u8, uvc: u16, format: u8, frame: u8, interval: u32, commit: bool) -> Result<(u32, u32, u32), i64> {
    let len = probe_len(uvc);
    let req = |r: u8, cs: u8| [if r & 0x80 != 0 { 0xA1 } else { 0x21 }, r, 0, cs, vs, 0, len as u8, 0];
    let mut b = [0u8; 48];
    b[0] = 1; b[2] = format; b[3] = frame; b[4..8].copy_from_slice(&interval.to_le_bytes());
    xhci::control(uid, req(0x01, 1), &mut b)?;
    let mut got = [0u8; 48];
    xhci::control(uid, req(0x81, 1), &mut got)?;
    if commit { let mut c = got; xhci::control(uid, req(0x01, 2), &mut c)?; }
    Ok((u32at(&got, 18), u32at(&got, 22), u32at(&got, 4)))
}

fn start(n: u8) -> Result<(), i64> {
    let (uid, vs, uvc, fi, fr, iv, bulk, ep) = {
        let g = CAMS.lock(); let c = g.iter().find(|c| c.n == n).ok_or(-19i64)?;
        if c.on { return Ok(()); }
        if c.bufs.is_empty() { return Err(-22); }
        if g.iter().any(|o| o.uid == c.uid && o.on) { return Err(-16); }
        (c.uid, c.vs, c.uvc, c.format().index, c.format().frames[c.frame].index, c.interval, c.bulk, c.ep)
    };
    let (_, payload, _) = negotiate(uid, vs, uvc, fi, fr, iv, true)?;
    // the narrowest setting that carries it: others share the bus
    let (alt, mps, burst, int, size) = {
        let mut g = CAMS.lock(); let c = g.iter_mut().find(|c| c.n == n).ok_or(-19i64)?;
        c.payload = payload; c.rest = 0; c.fid = 2; c.wait = false; c.got = 0; c.bad = false; c.seq = 0; c.on = true;
        let room = |a: &Alt| a.mps * (a.burst as u32 + 1);
        let a = c.alts.iter().filter(|a| room(a) >= payload).min_by_key(|a| room(a)).or(c.alts.iter().max_by_key(|a| room(a))).ok_or(-22i64)?;
        (a.alt, a.mps, a.burst, a.int, if bulk { payload.clamp(512, 32 * 1024) } else { room(a) })
    };
    let r = (if alt != 0 || !bulk { xhci::control(uid, [0x01, 11, alt, 0, vs, 0, 0, 0], &mut []).map(|_| ()) } else { Ok(()) })
        .and_then(|_| {
            // 24 ms of a high-speed camera; at least two transfers
            let count = (240 / (size as usize).div_ceil(4096).max(1)).min(if bulk { 16 } else { 192 });
            xhci::stream_start(uid, &xhci::Way { ep, iso: !bulk, mps, burst, int, size: size as usize, count, every: 8 }, xhci::Side::In(sink))
        });
    if r.is_err() { stop(n); }
    r
}

fn stop(n: u8) {
    let Some((uid, vs, bulk, ep)) = CAMS.lock().iter_mut().find(|c| c.n == n && c.on).map(|c| { c.on = false; (c.uid, c.vs, c.bulk, c.ep) }) else { return };
    xhci::stream_stop(uid, ep);
    // the camera rests (and its light goes out)
    let _ = if bulk { xhci::control(uid, [0x02, 1, 0, 0, ep, 0, 0, 0], &mut []) } else { xhci::control(uid, [0x01, 11, 0, 0, vs, 0, 0, 0], &mut []) };
}

// ------------------------------------------------------------ V4L2

pub fn poll(n: u8, key: usize) -> u16 {
    let Some(g) = CAMS.try_lock() else { return 0 };
    let Some(c) = g.iter().find(|c| c.n == n) else { return 0x18 };
    if c.owner != key || !c.on { return 8; }
    if c.ready.is_empty() { 0 } else { 0x41 }
}

pub fn close(n: u8, key: usize) {
    if !CAMS.lock().iter().any(|c| c.n == n && c.owner == key) { return; }
    stop(n);
    if let Some(c) = CAMS.lock().iter_mut().find(|c| c.n == n) { c.drop_buffers(); c.owner = 0; }
}

fn span(size: u32) -> u64 { (size as u64).next_multiple_of(4096) }

pub fn mmap_obj(n: u8, off: u64) -> Option<Arc<ShmObj>> {
    let g = CAMS.lock();
    let c = g.iter().find(|c| c.n == n)?;
    let first = c.bufs.first()?.obj.size();
    if off % first != 0 { return None; }
    c.bufs.get((off / first) as usize).map(|b| b.obj.clone())
}

fn w(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()); }
fn text(b: &mut [u8], o: usize, max: usize, s: &str) { let n = s.len().min(max - 1); b[o..o + n].copy_from_slice(&s.as_bytes()[..n]); }

impl Cam {
    fn put_buffer(&self, b: &mut [u8], i: usize) {
        let x = &self.bufs[i];
        b.fill(0);
        w(b, 0, i as u32); w(b, 4, 1); w(b, 8, x.used);
        w(b, 12, 1 | if x.queued { 2 } else { 0 } | if x.done { 4 } else { 0 } | if x.error { 0x40 } else { 0 } | 0x2000 | 0x10000);
        w(b, 16, 1);
        b[24..32].copy_from_slice(&(x.us / 1_000_000).to_le_bytes()); b[32..40].copy_from_slice(&(x.us % 1_000_000).to_le_bytes());
        w(b, 56, x.seq); w(b, 60, 1);
        b[64..72].copy_from_slice(&(i as u64 * x.obj.size()).to_le_bytes());
        w(b, 72, self.size);
    }

    fn put_format(&self, b: &mut [u8], fmt: usize, frame: usize) {
        let (f, r) = (&self.formats[fmt], &self.formats[fmt].frames[frame]);
        b[8..].fill(0);
        w(b, 8, r.w); w(b, 12, r.h); w(b, 16, f.fourcc); w(b, 20, 1);
        w(b, 24, if f.compressed { 0 } else { r.w * if matches!(&f.fourcc.to_le_bytes(), b"NV12" | b"YU12" | b"YV12") { 8 } else { f.bpp } / 8 });
        w(b, 28, r.size); w(b, 32, 8); w(b, 36, 0xFEED_CAFE);
    }

    /// The format and size nearest to what is asked for
    fn nearest(&self, b: &[u8]) -> (usize, usize) {
        let (wd, h, four) = (u32at(b, 8), u32at(b, 12), u32at(b, 16));
        let f = self.formats.iter().position(|f| f.fourcc == four).unwrap_or(0);
        let r = self.formats[f].frames.iter().enumerate().min_by_key(|(_, r)| (r.w as i64 - wd as i64).abs() * r.h as i64 + (r.h as i64 - h as i64).abs() * wd as i64).map_or(0, |x| x.0);
        (f, r)
    }

    fn nearest_interval(&self, fmt: usize, frame: usize, want: u32) -> u32 {
        let r = &self.formats[fmt].frames[frame];
        if want == 0 { return r.default; }
        if r.range && r.intervals.len() == 3 { return want.clamp(r.intervals[0], r.intervals[1]); }
        r.intervals.iter().copied().min_by_key(|i| i.abs_diff(want)).unwrap_or(r.default)
    }

    fn put_parm(&self, b: &mut [u8]) {
        b[4..].fill(0);
        let (mut n, mut d) = (self.interval, 10_000_000u32);
        let g = { let (mut a, mut b) = (n, d); while b != 0 { (a, b) = (b, a % b); } a.max(1) };
        n /= g; d /= g;
        w(b, 4, 0x1000); w(b, 12, n); w(b, 16, d); w(b, 24, 2);
    }
}

fn ctrl_get(uid: u32, vc: u8, c: (u8, u8, u8, bool), req: u8) -> Result<i32, i64> {
    let mut b = [0u8; 4];
    xhci::control(uid, [0xA1, req, 0, c.1, vc, c.0, c.2, 0], &mut b[..c.2 as usize])?;
    Ok(match (c.2, c.3) { (1, _) => b[0] as i32, (2, true) => i16::from_le_bytes([b[0], b[1]]) as i32, (2, false) => u16::from_le_bytes([b[0], b[1]]) as i32, _ => u32at(&b, 0) as i32 })
}

/// Between the class's exposure modes (a bit each) and V4L2's
fn mode_out(v: i32) -> i32 { match v { 1 => 1, 4 => 2, 8 => 3, _ => 0 } }
fn mode_in(v: i32) -> i32 { match v { 1 => 1, 2 => 4, 3 => 8, _ => 2 } }

/// What a control can be set to, asked of the camera once: minimum, maximum, step, default.
fn range(n: u8, id: u32) -> Result<[i32; 4], i64> {
    let (uid, vc, c, kind) = {
        let g = CAMS.lock(); let m = g.iter().find(|c| c.n == n).ok_or(-19i64)?;
        let c = m.ctrls.iter().find(|c| c.id == id).ok_or(-22i64)?;
        if let Some(r) = c.range { return Ok(r); }
        (m.uid, m.vc, (c.unit, c.sel, c.len, c.signed), c.kind)
    };
    let def = ctrl_get(uid, vc, c, 0x87).unwrap_or(0);
    let r = match kind {
        BOOL => [0, 1, 1, def], MENU if id == EXPOSURE_AUTO => [0, 3, 1, mode_out(def)], MENU => [0, 2, 1, def.min(2)],
        _ => [ctrl_get(uid, vc, c, 0x82)?, ctrl_get(uid, vc, c, 0x83)?, ctrl_get(uid, vc, c, 0x84).unwrap_or(1).max(1), def],
    };
    if let Some(c) = CAMS.lock().iter_mut().find(|c| c.n == n).and_then(|m| m.ctrls.iter_mut().find(|c| c.id == id)) { c.range = Some(r); }
    Ok(r)
}

fn ctrl(n: u8, id: u32, set: Option<i32>) -> Result<i32, i64> {
    let (uid, vc, c) = {
        let g = CAMS.lock(); let m = g.iter().find(|c| c.n == n).ok_or(-19i64)?;
        let c = m.ctrls.iter().find(|c| c.id == id).ok_or(-22i64)?;
        (m.uid, m.vc, (c.unit, c.sel, c.len, c.signed))
    };
    let Some(v) = set else { let v = ctrl_get(uid, vc, c, 0x81)?; return Ok(if id == EXPOSURE_AUTO { mode_out(v) } else { v }); };
    let r = range(n, id)?;
    let v = v.clamp(r[0], r[1].max(r[0]));
    let mut b = if id == EXPOSURE_AUTO { mode_in(v) } else { v }.to_le_bytes();
    xhci::control(uid, [0x21, 0x01, 0, c.1, vc, c.0, c.2, 0], &mut b[..c.2 as usize])?;
    Ok(v)
}

pub fn ioctl(n: u8, key: usize, req: u64, arg: u64, nonblock: bool) -> UIoctl {
    match call(n, key, req as u32, arg, nonblock) { Ok(Some(v)) => UIoctl::Done(v), Ok(None) => UIoctl::Block(0), Err(e) => UIoctl::Done(e) }
}

fn call(n: u8, key: usize, req: u32, arg: u64, nonblock: bool) -> Result<Option<i64>, i64> {
    if req >> 8 & 0xFF != b'V' as u32 { return Err(-25); }
    let (nr, len) = (req & 0xFF, (req >> 16 & 0x3FFF) as usize);
    let size = match nr { 0 => 104, 2 => 64, 4 | 5 | 64 => 208, 8 => 20, 9 | 15 | 17 => 88, 18 | 19 | 38 | 39 | 67 | 68 => 4, 21 | 22 => 204, 26 => 80, 27 | 28 => 8, 36 => 68, 37 => 44, 71..=73 => 32, 74 => 44, 75 => 52, 103 => 232, _ => return Err(-25) };
    if len != size { return Err(-25); }
    let mut b: Vec<u8> = crate::syscall::uslice(arg, size)?.to_vec();
    let video = |b: &[u8], o: usize| if u32at(b, o) == 1 { Ok(()) } else { Err(-22i64) };
    let mut block = false;
    match nr {
        8 | 5 | 18 | 19 => {
            // these change what another program may be using
            video(&b, if nr == 8 { 4 } else { 0 })?;
            let g = CAMS.lock(); let c = g.iter().find(|c| c.n == n).ok_or(-19i64)?;
            if c.owner != 0 && c.owner != key { return Err(-16); }
            if nr == 5 && !c.bufs.is_empty() { return Err(-16); }
        }
        _ => {}
    }
    match nr {
        18 => { start(n)?; return Ok(Some(0)); }
        19 => {
            stop(n);
            if let Some(c) = CAMS.lock().iter_mut().find(|c| c.n == n) { c.queue.clear(); c.ready.clear(); c.cur = None; for x in c.bufs.iter_mut() { x.queued = false; x.done = false; } }
            crate::proc::event();
            return Ok(Some(0));
        }
        27 => { let v = ctrl(n, u32at(&b, 0), None)?; w(&mut b, 4, v as u32); }
        28 => { let v = ctrl(n, u32at(&b, 0), Some(u32at(&b, 4) as i32))?; w(&mut b, 4, v as u32); }
        36 | 103 => {
            let want = u32at(&b, 0);
            let next = want & 0xC000_0000 != 0;
            let id = {
                let g = CAMS.lock(); let c = g.iter().find(|c| c.n == n).ok_or(-19i64)?;
                let id = want & 0x3FFF_FFFF;
                c.ctrls.iter().find(|c| if next { c.id > id } else { c.id == id }).map(|c| (c.id, c.kind, c.name)).ok_or(-22i64)?
            };
            // (a camera that names a control and does not know it: disabled)
            let (r, off) = match range(n, id.0) { Ok(r) => (r, 0), Err(-19) => return Err(-19), Err(_) => ([0, 0, 1, 0], 1) };
            b.fill(0); w(&mut b, 0, id.0); w(&mut b, 4, id.1); text(&mut b, 8, 32, id.2);
            if nr == 36 { for (k, v) in r.iter().enumerate() { w(&mut b, 40 + 4 * k, *v as u32); } w(&mut b, 56, off); }
            else { for (k, v) in r.iter().enumerate() { b[40 + 8 * k..48 + 8 * k].copy_from_slice(&(*v as i64).to_le_bytes()); } w(&mut b, 72, off); w(&mut b, 76, 4); w(&mut b, 80, 1); }
        }
        37 => {
            let (id, i) = (u32at(&b, 0), u32at(&b, 4) as usize);
            if !CAMS.lock().iter().any(|c| c.n == n && c.ctrls.iter().any(|c| c.id == id)) { return Err(-22); }
            let t = MENUS.iter().find(|m| m.0 == id).and_then(|m| m.1.get(i)).ok_or(-22i64)?;
            b[8..].fill(0); text(&mut b, 8, 32, t);
        }
        71..=73 => {
            let (count, p) = (u32at(&b, 4) as usize, u64::from_le_bytes(b[24..32].try_into().unwrap()));
            if count > 64 { return Err(-22); }
            for k in 0..count {
                let at = p + 20 * k as u64;
                let e = crate::syscall::uslice(at, 20)?.to_vec();
                let v = u32at(&e, 12) as i32;
                let r = match nr { 71 => ctrl(n, u32at(&e, 0), None), 72 => ctrl(n, u32at(&e, 0), Some(v)), _ => range(n, u32at(&e, 0)).map(|r| v.clamp(r[0], r[1].max(r[0]))) };
                match r {
                    Ok(v) => crate::syscall::put(at + 12, v)?,
                    Err(e) => { w(&mut b, 8, if nr == 73 { k as u32 } else { count as u32 }); let _ = crate::syscall::put_bytes(arg, &b); return Err(e); }
                }
            }
        }
        5 | 64 | 22 => {
            video(&b, 0)?;
            // the camera has the last word on size and rate
            let (uid, vs, uvc, fmt, frame, iv, ids) = {
                let g = CAMS.lock(); let c = g.iter().find(|c| c.n == n).ok_or(-19i64)?;
                if nr == 22 && c.on { return Err(-16); }
                let (fmt, frame) = if nr == 22 { (c.fmt, c.frame) } else { c.nearest(&b) };
                let want = if nr != 22 { 0 } else { let (num, den) = (u32at(&b, 12) as u64, u32at(&b, 16) as u64); if num == 0 || den == 0 { 0 } else { (num * 10_000_000 / den).min(u32::MAX as u64) as u32 } };
                (c.uid, c.vs, c.uvc, fmt, frame, c.nearest_interval(fmt, frame, want), (c.formats[fmt].index, c.formats[fmt].frames[frame].index))
            };
            let said = if nr == 64 { None } else { Some(negotiate(uid, vs, uvc, ids.0, ids.1, iv, false)?) };
            let mut g = CAMS.lock(); let c = g.iter_mut().find(|c| c.n == n).ok_or(-19i64)?;
            if let Some((size, _, got)) = said {
                let f = &mut c.formats[fmt];
                if f.compressed && size > 0 && size < 1 << 26 { f.frames[frame].size = size; }
                c.size = f.frames[frame].size;
                (c.fmt, c.frame, c.interval) = (fmt, frame, if got > 0 { got } else { iv });
            }
            if nr == 22 { c.put_parm(&mut b) } else { c.put_format(&mut b, fmt, frame) }
        }
        _ => {
            let mut g = CAMS.lock(); let c = g.iter_mut().find(|c| c.n == n).ok_or(-19i64)?;
            let i = u32at(&b, 0) as usize;
            match nr {
                0 => {
                    b.fill(0); text(&mut b, 0, 16, "uvcvideo"); text(&mut b, 16, 32, &c.name); text(&mut b, 48, 32, &format!("usb-{}-{}", c.bus, c.dev));
                    // picture source, buffers by streaming, the extended format fields
                    let caps = 1 | 0x0400_0000 | 0x0020_0000;
                    w(&mut b, 80, 6 << 16 | 12 << 8); w(&mut b, 84, caps | 0x8000_0000); w(&mut b, 88, caps);
                }
                2 => {
                    video(&b, 4)?; let f = c.formats.get(i).ok_or(-22i64)?;
                    b[8..].fill(0); w(&mut b, 8, f.compressed as u32); text(&mut b, 12, 32, f.name); w(&mut b, 44, f.fourcc);
                }
                4 => { video(&b, 0)?; c.put_format(&mut b, c.fmt, c.frame); }
                8 => {
                    let want = u32at(&b, 0);
                    if u32at(&b, 8) != 1 { return Err(-22); }        // mapped memory only
                    if c.on { return Err(-16); }
                    c.drop_buffers(); c.owner = if want == 0 { 0 } else { key };
                    let size = span(c.size);
                    for _ in 0..want.min(32) {
                        let o = ShmObj::new(size);
                        if !(0..size / 4096).all(|p| o.frame(p as usize).is_some()) { break; }
                        c.bufs.push(Buf { obj: Arc::new(o), queued: false, done: false, used: 0, error: false, us: 0, seq: 0 });
                    }
                    if want > 0 && c.bufs.is_empty() { c.owner = 0; return Err(-12); }
                    w(&mut b, 0, c.bufs.len() as u32); w(&mut b, 12, 1); w(&mut b, 16, 0);
                }
                9 => { video(&b, 4)?; if i >= c.bufs.len() { return Err(-22); } c.put_buffer(&mut b, i); }
                15 => {
                    video(&b, 4)?;
                    if c.owner != key || i >= c.bufs.len() || u32at(&b, 60) != 1 || c.bufs[i].queued || c.bufs[i].done { return Err(-22); }
                    c.bufs[i].queued = true; c.bufs[i].used = 0; c.queue.push_back(i); c.put_buffer(&mut b, i);
                }
                17 => {
                    video(&b, 4)?;
                    if c.owner != key { return Err(-22); }
                    match c.ready.pop_front() {
                        Some(i) => { c.bufs[i].done = false; c.put_buffer(&mut b, i); }
                        None if !c.on => return Err(-22),
                        None if nonblock => return Err(-11),
                        None => block = true,
                    }
                }
                21 => { video(&b, 0)?; c.put_parm(&mut b); }
                26 => { if i != 0 { return Err(-22); } b.fill(0); text(&mut b, 4, 32, "Camera 1"); w(&mut b, 36, 2); }
                38 => w(&mut b, 0, 0),
                39 => if i != 0 { return Err(-22); },
                67 => w(&mut b, 0, 2),
                68 => {}
                74 => {
                    let f = c.formats.iter().find(|f| f.fourcc == u32at(&b, 4)).ok_or(-22i64)?;
                    let r = f.frames.get(i).ok_or(-22i64)?;
                    b[8..].fill(0); w(&mut b, 8, 1); w(&mut b, 12, r.w); w(&mut b, 16, r.h);
                }
                75 => {
                    let f = c.formats.iter().find(|f| f.fourcc == u32at(&b, 4)).ok_or(-22i64)?;
                    let r = f.frames.iter().find(|r| (r.w, r.h) == (u32at(&b, 8), u32at(&b, 12))).ok_or(-22i64)?;
                    if r.range && i > 0 { return Err(-22); }
                    let first = *r.intervals.get(i).ok_or(-22i64)?;
                    b[16..].fill(0);
                    if r.range && r.intervals.len() == 3 { w(&mut b, 16, 3); for k in 0..3 { w(&mut b, 20 + 8 * k, r.intervals[k]); w(&mut b, 24 + 8 * k, 10_000_000); } }
                    else { w(&mut b, 16, 1); w(&mut b, 20, first); w(&mut b, 24, 10_000_000); }
                }
                _ => return Err(-25),
            }
        }
    }
    if block { return Ok(None); }
    if req >> 30 & 2 != 0 { crate::syscall::put_bytes(arg, &b)?; }
    Ok(Some(0))
}
