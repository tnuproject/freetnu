//! /dev/dri/card0: a DRM/KMS device on the firmware framebuffer, like
//! Linux's simpledrm.
//!
//! One CRTC, one connector (the boot display, at its fixed mode), one
//! encoder and one primary plane. Clients allocate dumb buffers (shared
//! memory they mmap), wrap them in framebuffers and show them with the
//! legacy calls (SETCRTC, PAGE_FLIP, SETPLANE, DIRTYFB) or with atomic
//! commits. Showing a framebuffer copies it to the real framebuffer, only
//! what changed if the client says so (FB_DAMAGE_CLIPS, DIRTYFB); page-flip
//! events are paced at 60 Hz. Enough for Wayland compositors (KWin, weston,
//! wlroots) with software rendering, and for Mesa's kms_swrast driver.
//!
//! What a client makes belongs to its open file (`Card`): nobody else can
//! name its buffers, except through a dma-buf it hands on. One open file at a
//! time is the master, and only that one changes what is on the screen.
//!
//! Locks: a card's `my` before `SCREEN`; under neither is anything of a
//! program's memory touched (that may sleep), and nothing copied to the screen.
use crate::arch::pit::uptime_us;
use crate::arch::smp;
use crate::compat::payers;
use crate::fs::devfile::{self, DevFile};
use crate::fs::file::{O_CLOEXEC, O_RDWR, POLLIN, POLLOUT};
use crate::fs::vfs::Node;
use crate::mm::paging::Backing;
use crate::mm::shm::ShmObj;
use crate::mm::{pmm, PAGE_SIZE};
use crate::syscall::{put_bytes, uslice};
use alloc::collections::BTreeMap;
use alloc::string::String;
use alloc::sync::{Arc, Weak};
use alloc::vec;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use spin::Mutex;

const CRTC: u32 = 31;
const CONNECTOR: u32 = 32;
const ENCODER: u32 = 33;
const PLANE: u32 = 34;

const OBJ_CRTC: u32 = 0xcccc_cccc;
const OBJ_FB: u32 = 0xfbfb_fbfb;

const XRGB8888: u32 = 0x3432_5258;
const ARGB8888: u32 = 0x3432_5241;
const XBGR8888: u32 = 0x3432_4258;
const ABGR8888: u32 = 0x3432_4241;
const FORMATS: [u32; 4] = [XRGB8888, ARGB8888, XBGR8888, ABGR8888];

/// Offsets returned by MAP_DUMB: handle << 32. A handle stays below HANDLES,
/// so that a 32-bit program can pass the offset on (mmap2 has 32 bits of pages).
const MAP_SHIFT: u32 = 32;

// property ids
const P_TYPE: u32 = 1;
const P_FB_ID: u32 = 2;
const P_CRTC_ID: u32 = 3;
const P_SRC_X: u32 = 4;
const P_SRC_Y: u32 = 5;
const P_SRC_W: u32 = 6;
const P_SRC_H: u32 = 7;
const P_CRTC_X: u32 = 8;
const P_CRTC_Y: u32 = 9;
const P_CRTC_W: u32 = 10;
const P_CRTC_H: u32 = 11;
const P_ACTIVE: u32 = 12;
const P_MODE_ID: u32 = 13;
const P_DPMS: u32 = 14;
const P_EDID: u32 = 15;
const P_LINK: u32 = 16;
const P_NONDESKTOP: u32 = 17;
const P_IN_FORMATS: u32 = 18;
const P_DAMAGE: u32 = 19;

const F_RANGE: u32 = 1 << 1;
const F_IMMUTABLE: u32 = 1 << 2;
const F_ENUM: u32 = 1 << 3;
const F_BLOB: u32 = 1 << 4;
const F_OBJECT: u32 = 1 << 6;
const F_SIGNED: u32 = 2 << 6;
const F_ATOMIC: u32 = 0x8000_0000;

/// What one open file may have: far more than any compositor needs.
const HANDLES: u32 = 4096;
const FBS: usize = 1024;
const BLOB_BYTES: usize = 1 << 20;
const EVENTS: usize = 128;

/// Time between two pictures (us); picture number n is due at n * FRAME.
const FRAME: u64 = 16_667;

struct Fb { obj: Arc<ShmObj>, width: u32, height: u32, pitch: u32, offset: u32, format: u32 }
type Blob = Arc<Vec<u8>>;

/// One open file of card0.
struct Card { node: Arc<Node>, /** the program that opened it */ opener: u64, my: Mutex<Mine> }
#[derive(Default)]
struct Mine {
    handles: BTreeMap<u32, Arc<ShmObj>>,
    fbs: BTreeMap<u32, Arc<Fb>>,
    blobs: BTreeMap<u32, Blob>,
    was_master: bool,
    /// when it is due (us), struct drm_event_vblank
    events: Vec<(u64, [u8; 32])>,
    /// events that were due and have been read
    past: u64,
}

struct Screen {
    /// the open file (`Card::key`) that may change the display; 0: none
    master: usize,
    /// what is on it, by its number, and the open file that put it there
    shown: Option<(u32, Arc<Fb>)>,
    by: usize,
    owner_tgid: u32,
    active: bool,
    mode: Option<(u32, Blob)>,
    dpms: u64,
    last_flip: u64,
    /// the screen does not have the whole of the last picture
    stale: bool,
}
static SCREEN: Mutex<Screen> = Mutex::new(Screen { master: 0, shown: None, by: 0, owner_tgid: 0, active: false, mode: None, dpms: 0, last_flip: 0, stale: true });

/// `Screen::by`, for the clock's interrupt.
static BY: AtomicUsize = AtomicUsize::new(0);
/// A virtual machine's host has the last picture (drivers/virtio/gpu.rs).
pub fn answered() { crate::proc::tell(BY.load(Ordering::Relaxed) as u64); }

/// Numbers of framebuffers and blobs are the same for all open files.
static NEXT_ID: AtomicU32 = AtomicU32::new(1000);
fn next_id() -> u32 {
    loop { let n = NEXT_ID.fetch_add(1, Ordering::Relaxed); if n >= 1000 && n != u32::MAX { return n; } }
}

/// The dumb buffers there are, wherever they went (another open file, a
/// dma-buf, a mapping), with the program that made each and its pages.
static MADE: Mutex<Vec<(Weak<ShmObj>, u64, u64)>> = Mutex::new(Vec::new());

/// Buffers nobody has any more no longer count for the program that made them.
pub fn settle() {
    MADE.lock().retain(|(o, who, pages)| { let there = o.strong_count() != 0; if !there { payers::dumb(*who, -(*pages as i64), 0); } there });
}
/// The program has let go of `obj`. If nobody else has it, its pages are given
/// back a few at a time, a screen has thousands: the others get their turn in
/// between. Called with nothing locked, by a system call or a kernel thread.
fn let_go(obj: Arc<ShmObj>) {
    while Arc::strong_count(&obj) == 1 && obj.shed(256) {
        // (the first is for those on this processor, the second for the rest)
        if crate::kthread::should_yield() { crate::kthread::yield_now(); } else { smp::breathe(); }
    }
    drop(obj);
    settle();
}

/// A dumb buffer as a descriptor, for another open file or another program: it
/// can be mapped and imported. Not a file of shared memory, whose size and
/// contents every holder could change with ftruncate and write. One made of a
/// part of a program's memory (/dev/udmabuf) is `len` bytes from `off`.
struct DmaBuf { obj: Arc<ShmObj>, off: u64, len: u64 }
impl DmaBuf {
    fn whole(obj: Arc<ShmObj>) -> DmaBuf { let len = obj.size(); DmaBuf { obj, off: 0, len } }
}

/// /dev/udmabuf: memory of a program (memfd_create) as a buffer for pictures.
/// Programs that draw with the processor hand their windows over with it, KWin
/// draws its own that way when there is no graphics card.
struct Udmabuf;
pub fn udmabuf(flags: u32) -> i64 { devfile::install(Arc::new(Udmabuf), flags) }

impl DevFile for Udmabuf {
    fn label(&self) -> String { String::from("/dev/udmabuf") }
    fn poll(&self) -> u16 { POLLIN | POLLOUT }
    fn waits(&self) -> bool { false }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        // struct udmabuf_create { u32 memfd; u32 flags; u64 offset; u64 size; };
        // struct udmabuf_create_list { u32 flags; u32 count; struct udmabuf_create_item { u32 memfd; u32 pad; u64 offset; u64 size; } list[]; }
        let (flags, fd, off, len) = match req {
            0x4018_7542 => match crate::syscall::get::<[u64; 3]>(arg) { Ok([a, off, len]) => ((a >> 32) as u32, a as u32, off, len), Err(e) => return e },
            0x4008_7543 => {
                let Ok(head) = crate::syscall::get::<u64>(arg) else { return -14 };
                // (pieces of several memories in one buffer: nobody asks for them)
                if head >> 32 != 1 { return -22; }
                match crate::syscall::get::<[u64; 3]>(arg + 8) { Ok([a, off, len]) => (head as u32, a as u32, off, len), Err(e) => return e }
            }
            _ => return -25,
        };
        if flags & !1 != 0 || off % PAGE_SIZE != 0 || len == 0 || len % PAGE_SIZE != 0 { return -22; }
        let f = match crate::syscall::get_fd(fd as u64) { Ok(f) => f, Err(e) => return e };
        let Some(n) = crate::fs::file::node_of(&f) else { return -77 };
        let obj = match &n.inner.lock().kind { crate::fs::vfs::Kind::Shm(o) => o.clone(), _ => return -77 }; // EBADFD
        // only a memfd that can no longer shrink, and may be written
        if !obj.sealed(crate::mm::shm::SEAL_SHRINK) || obj.sealed(crate::mm::shm::SEAL_WRITE) { return -22; }
        if off.checked_add(len).is_none_or(|end| end > crate::mm::align_up(obj.size(), PAGE_SIZE)) { return -22; }
        if len >> 20 > 64 { return -22; } // (Linux' own limit)
        if !obj.fill(off, len) { return -12; }
        devfile::install(Arc::new(DmaBuf { obj, off, len }), O_RDWR | if flags & 1 != 0 { O_CLOEXEC } else { 0 })
    }
}

impl DevFile for DmaBuf {
    fn label(&self) -> String { String::from("/dmabuf:") }
    fn any(&self) -> Option<&dyn core::any::Any> { Some(self) }
    fn size(&self) -> Option<u64> { Some(self.len) }
    /// No fences here: nobody has to wait for the picture (KWin asks).
    fn poll(&self) -> u16 { POLLIN | POLLOUT }
    fn stamp(&self) -> Option<u64> { Some(self as *const _ as u64) }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        match req {
            // DMA_BUF_IOCTL_SYNC: the program and the "card" use the same memory
            0x4008_6200 => match crate::syscall::get::<u64>(arg) { Ok(f) if f & !7 == 0 && f & 3 != 0 => 0, Ok(_) => -22, Err(e) => e },
            0x4004_6201 | 0x4008_6201 => 0, // DMA_BUF_SET_NAME
            _ => -25,
        }
    }
    fn mmap(&self, off: u64, len: u64, _prot: u32, shared: bool) -> Result<Backing, i64> {
        let size = crate::mm::align_up(self.len, PAGE_SIZE);
        if len > size || off > size - len { return Err(-22); }
        part(&self.obj, self.off + off, len, shared)
    }
}
impl Drop for DmaBuf {
    // (whoever closes it may have something locked)
    fn drop(&mut self) { let o = self.obj.clone(); crate::kthread::WORK.queue(move || let_go(o)); }
}

/// [offset, offset + len) of a buffer for a program's memory: no more of it
/// than there is.
fn part(obj: &Arc<ShmObj>, offset: u64, len: u64, shared: bool) -> Result<Backing, i64> {
    let size = crate::mm::align_up(obj.size(), PAGE_SIZE);
    if len > size || offset > size - len { return Err(-22); }
    Ok(Backing::Shm { obj: obj.clone(), offset, shared })
}

pub fn present() -> bool { super::fbdev::info().is_some() }

/// Where this card is in /sys: a platform device, as Linux's simpledrm on
/// the firmware framebuffer. With the boot option `gfxtest=pcicard` it is
/// listed below the PCI display controller the firmware used instead, the
/// place a real driver's card has (tests of the PCI layout without a driver).
fn sysfs_parent() -> super::gfxsysfs::Parent {
    if crate::cmdline_arg("gfxtest") == Some("pcicard") {
        if let Some(d) = super::gpu::boot_device() { return super::gfxsysfs::Parent::Pci(d); }
    }
    super::gfxsysfs::Parent::Platform("simple-framebuffer.0")
}

pub fn register_sysfs() {
    use super::gfxsysfs::{self, Connector};
    let parent = sysfs_parent();
    gfxsysfs::add_card(&parent, 0, None);
    let (w, h) = screen();
    gfxsysfs::set_connectors(&parent, 0, &[Connector { name: "Unknown-1", connected: true, enabled: true, edid: &[], modes: &[alloc::format!("{}x{}", w, h)] }]);
    if let gfxsysfs::Parent::Pci(d) = parent { gfxsysfs::pci_bound(&d, Some("simpledrm")); }
}

/// A driver image takes the card over: this one leaves /dev and /sys. (No
/// program uses it: images are loaded before the desktop starts.)
pub fn retire() {
    let parent = sysfs_parent();
    super::gfxsysfs::remove_card(&parent, 0, None);
    if let super::gfxsysfs::Parent::Pci(d) = parent { super::gfxsysfs::pci_bound(&d, None); }
}

/// Open files are told apart by the address of their OpenFile (sound, cameras).
pub fn key_of(of: &crate::fs::file::OpenFile) -> usize { of as *const _ as usize }

#[inline] fn r32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
#[inline] fn r64(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }
#[inline] fn w32(b: &mut [u8], o: usize, v: u32) { b[o..o + 4].copy_from_slice(&v.to_le_bytes()) }
#[inline] fn w64(b: &mut [u8], o: usize, v: u64) { b[o..o + 8].copy_from_slice(&v.to_le_bytes()) }

fn put_u32s(ptr: u64, v: &[u32]) -> Result<(), i64> {
    let mut b = Vec::with_capacity(v.len() * 4);
    for x in v { b.extend_from_slice(&x.to_le_bytes()); }
    if ptr != 0 && !b.is_empty() { put_bytes(ptr, &b)?; }
    Ok(())
}
fn put_u64s(ptr: u64, v: &[u64]) -> Result<(), i64> {
    let mut b = Vec::with_capacity(v.len() * 8);
    for x in v { b.extend_from_slice(&x.to_le_bytes()); }
    if ptr != 0 && !b.is_empty() { put_bytes(ptr, &b)?; }
    Ok(())
}

// ------------------------------------------------------------ the mode

fn screen() -> (u32, u32) { super::fbdev::info().map(|i| (i.width as u32, i.height as u32)).unwrap_or((1024, 768)) }

/// struct drm_mode_modeinfo (68 bytes) for the fixed boot mode at 60 Hz.
fn modeinfo() -> [u8; 68] {
    let (w, h) = screen();
    let (ht, vt) = (w + 160, h + 30);
    let mut m = [0u8; 68];
    w32(&mut m, 0, (ht as u64 * vt as u64 * 60 / 1000) as u32);
    let hs = |o: usize, v: u32, m: &mut [u8; 68]| m[o..o + 2].copy_from_slice(&(v as u16).to_le_bytes());
    hs(4, w, &mut m); hs(6, w + 48, &mut m); hs(8, w + 80, &mut m); hs(10, ht, &mut m); hs(12, 0, &mut m);
    hs(14, h, &mut m); hs(16, h + 3, &mut m); hs(18, h + 9, &mut m); hs(20, vt, &mut m); hs(22, 0, &mut m);
    w32(&mut m, 24, 60);
    w32(&mut m, 28, 0x5); // +HSYNC +VSYNC... (flags: PHSYNC 1, PVSYNC 4)
    w32(&mut m, 32, (1 << 3) | (1 << 6)); // PREFERRED | DRIVER
    let name = alloc::format!("{}x{}", w, h);
    m[36..36 + name.len().min(31)].copy_from_slice(&name.as_bytes()[..name.len().min(31)]);
    m
}

// ------------------------------------------------------------ properties

struct PropDef { id: u32, name: &'static str, flags: u32, values: &'static [u64], enums: &'static [(u64, &'static str)] }

const PROPS: &[PropDef] = &[
    PropDef { id: P_TYPE, name: "type", flags: F_ENUM | F_IMMUTABLE, values: &[0, 1, 2], enums: &[(0, "Overlay"), (1, "Primary"), (2, "Cursor")] },
    PropDef { id: P_FB_ID, name: "FB_ID", flags: F_OBJECT | F_ATOMIC, values: &[OBJ_FB as u64], enums: &[] },
    PropDef { id: P_CRTC_ID, name: "CRTC_ID", flags: F_OBJECT | F_ATOMIC, values: &[OBJ_CRTC as u64], enums: &[] },
    PropDef { id: P_SRC_X, name: "SRC_X", flags: F_RANGE | F_ATOMIC, values: &[0, u32::MAX as u64], enums: &[] },
    PropDef { id: P_SRC_Y, name: "SRC_Y", flags: F_RANGE | F_ATOMIC, values: &[0, u32::MAX as u64], enums: &[] },
    PropDef { id: P_SRC_W, name: "SRC_W", flags: F_RANGE | F_ATOMIC, values: &[0, u32::MAX as u64], enums: &[] },
    PropDef { id: P_SRC_H, name: "SRC_H", flags: F_RANGE | F_ATOMIC, values: &[0, u32::MAX as u64], enums: &[] },
    PropDef { id: P_CRTC_X, name: "CRTC_X", flags: F_SIGNED | F_ATOMIC, values: &[i32::MIN as i64 as u64, i32::MAX as u64], enums: &[] },
    PropDef { id: P_CRTC_Y, name: "CRTC_Y", flags: F_SIGNED | F_ATOMIC, values: &[i32::MIN as i64 as u64, i32::MAX as u64], enums: &[] },
    PropDef { id: P_CRTC_W, name: "CRTC_W", flags: F_RANGE | F_ATOMIC, values: &[0, i32::MAX as u64], enums: &[] },
    PropDef { id: P_CRTC_H, name: "CRTC_H", flags: F_RANGE | F_ATOMIC, values: &[0, i32::MAX as u64], enums: &[] },
    PropDef { id: P_ACTIVE, name: "ACTIVE", flags: F_RANGE | F_ATOMIC, values: &[0, 1], enums: &[] },
    PropDef { id: P_MODE_ID, name: "MODE_ID", flags: F_BLOB | F_ATOMIC, values: &[], enums: &[] },
    PropDef { id: P_DPMS, name: "DPMS", flags: F_ENUM, values: &[0, 1, 2, 3], enums: &[(0, "On"), (1, "Standby"), (2, "Suspend"), (3, "Off")] },
    PropDef { id: P_EDID, name: "EDID", flags: F_BLOB | F_IMMUTABLE, values: &[], enums: &[] },
    PropDef { id: P_LINK, name: "link-status", flags: F_ENUM, values: &[0, 1], enums: &[(0, "Good"), (1, "Bad")] },
    PropDef { id: P_NONDESKTOP, name: "non-desktop", flags: F_RANGE | F_IMMUTABLE, values: &[0, 1], enums: &[] },
    PropDef { id: P_IN_FORMATS, name: "IN_FORMATS", flags: F_BLOB | F_IMMUTABLE, values: &[], enums: &[] },
    PropDef { id: P_DAMAGE, name: "FB_DAMAGE_CLIPS", flags: F_BLOB | F_ATOMIC, values: &[], enums: &[] },
];

/// IN_FORMATS blob (struct drm_format_modifier_blob): the formats with the
/// linear modifier.
const IN_FORMATS_BLOB: u32 = 999;
fn in_formats_blob() -> Vec<u8> {
    let mut b = vec![0u8; 24];
    w32(&mut b, 0, 1); // version
    w32(&mut b, 8, FORMATS.len() as u32); // count_formats
    w32(&mut b, 12, 24); // formats_offset
    w32(&mut b, 16, 1); // count_modifiers
    for f in FORMATS { b.extend_from_slice(&f.to_le_bytes()); }
    while b.len() % 8 != 0 { b.push(0); }
    let mods_off = b.len() as u32;
    w32(&mut b, 20, mods_off);
    // struct drm_format_modifier { u64 formats; u32 offset; u32 pad; u64 modifier; }
    let mut m = [0u8; 24];
    w64(&mut m, 0, (1u64 << FORMATS.len()) - 1);
    b.extend_from_slice(&m);
    b
}

/// (no property of an object is asked for with a lock held)
fn object_props(id: u32) -> Option<Vec<(u32, u64)>> {
    let (w, h) = screen();
    let (active, fb, mode, dpms) = { let s = SCREEN.lock(); (s.active, s.shown.as_ref().map_or(0, |f| f.0), s.mode.as_ref().map_or(0, |m| m.0), s.dpms) };
    match id {
        CRTC => Some(vec![(P_ACTIVE, active as u64), (P_MODE_ID, mode as u64)]),
        CONNECTOR => Some(vec![(P_CRTC_ID, if active { CRTC as u64 } else { 0 }), (P_DPMS, dpms), (P_EDID, 0), (P_LINK, 0), (P_NONDESKTOP, 0)]),
        PLANE => Some(vec![
            (P_TYPE, 1), (P_FB_ID, fb as u64), (P_CRTC_ID, if fb != 0 { CRTC as u64 } else { 0 }),
            (P_SRC_X, 0), (P_SRC_Y, 0), (P_SRC_W, (w as u64) << 16), (P_SRC_H, (h as u64) << 16),
            (P_CRTC_X, 0), (P_CRTC_Y, 0), (P_CRTC_W, w as u64), (P_CRTC_H, h as u64), (P_IN_FORMATS, IN_FORMATS_BLOB as u64), (P_DAMAGE, 0),
        ]),
        ENCODER => Some(Vec::new()),
        _ => None,
    }
}

// ------------------------------------------------------------ scanout

/// Part of a picture: x0..x1, y0..y1.
#[derive(Clone, Copy)]
struct Rect { x0: i64, y0: i64, x1: i64, y1: i64 }

/// One picture at a time goes to the screen: the kernel lock is not held
/// while pixels are copied, and two at once would leave a mixture.
static PAINTING: AtomicBool = AtomicBool::new(false);
struct Turn;
impl Turn {
    fn wait() -> Turn {
        while PAINTING.swap(true, Ordering::Acquire) { crate::kthread::ksleep(&PAINTING as *const _ as usize, 20, false); }
        Turn
    }
}
impl Drop for Turn { fn drop(&mut self) { PAINTING.store(false, Ordering::Release); crate::kthread::kwakeup(&PAINTING as *const _ as usize); } }

/// Copy the picture that is shown now to the screen: `parts` of it, or all.
/// Sleeps; called with no lock held.
fn paint(parts: Option<&[Rect]>) {
    let _turn = Turn::wait();
    // a text VT is on screen: the compositor keeps rendering, nothing is shown
    let text = !super::console::graphics();
    let (fb, stale) = {
        let mut s = SCREEN.lock();
        let Some((_, fb)) = s.shown.clone() else { return };
        (fb, core::mem::replace(&mut s.stale, text))
    };
    let Some(i) = super::fbdev::info() else { return };
    if text { return; }
    let all = [Rect { x0: 0, y0: 0, x1: fb.width as i64, y1: fb.height as i64 }];
    let (w, h) = (fb.width.min(i.width as u32) as i64, fb.height.min(i.height as u32) as i64);
    for r in parts.filter(|_| !stale).unwrap_or(&all) {
        let r = Rect { x0: r.x0.clamp(0, w), y0: r.y0.clamp(0, h), x1: r.x1.clamp(0, w), y1: r.y1.clamp(0, h) };
        if r.x0 >= r.x1 || r.y0 >= r.y1 { continue; }
        if !copy(&fb, &i, r) {
            // the text console came meanwhile, and has some of the picture in it
            SCREEN.lock().stale = true;
            super::console::refresh();
            return;
        }
        super::fb::painted(r.y0 as usize, r.y1 as usize);
    }
    super::virtio::gpu::picture();
}

/// `r` lies within the framebuffer and the screen. False: no longer wanted.
fn copy(fb: &Fb, i: &super::console::FbInfo, r: Rect) -> bool {
    // pages held at a time; a row of the widest picture has 17
    const N: usize = 64;
    const PAGE: usize = PAGE_SIZE as usize;
    let (pitch, bytes) = (fb.pitch as usize, (r.x1 - r.x0) as usize * 4);
    let direct = i.bpp == 32 && (i.rshift, i.gshift, i.bshift) == (16, 8, 0) && matches!(fb.format, XRGB8888 | ARGB8888);
    let bgr = matches!(fb.format, XBGR8888 | ABGR8888);
    let bpp = i.bpp / 8;
    let screen = super::fbdev::base(i) as usize + r.x0 as usize * bpp;
    let mut y = r.y0 as usize;
    while y < r.y1 as usize {
        // (its size was checked when it was made: ADDFB)
        let from = fb.offset as usize + y * pitch + r.x0 as usize * 4;
        let first = from / PAGE;
        let rows = (1 + (N * PAGE - from % PAGE - bytes) / pitch).min(r.y1 as usize - y);
        let mut frames = [0u64; N];
        let n = (from + (rows - 1) * pitch + bytes).div_ceil(PAGE) - first;
        fb.obj.near(first as u64, &mut frames[..n]);
        // Others use the kernel meanwhile. The frames are ours until they are
        // freed below, the screen is always mapped.
        smp::unlocked(|| for k in 0..rows {
            let mut at = from + k * pitch - first * PAGE;
            let mut to = (screen + (y + k) * i.pitch) as *mut u8;
            let end = at + bytes;
            while at < end {
                let n = (PAGE - at % PAGE).min(end - at);
                let f = frames[at / PAGE];
                // SAFETY: n bytes of a page we hold, and as many pixels of the
                // screen's row (`r` lies within it).
                unsafe {
                    let src = crate::mm::phys_to_virt(f).add(at % PAGE);
                    match (f, direct) {
                        (0, _) => core::ptr::write_bytes(to, 0, n / 4 * bpp), // never written: black
                        (_, true) => core::ptr::copy_nonoverlapping(src, to, n),
                        _ => for x in 0..n / 4 {
                            let p = core::ptr::read_unaligned(src.add(x * 4) as *const [u8; 4]);
                            let (r, g, b) = if bgr { (p[0], p[1], p[2]) } else { (p[2], p[1], p[0]) };
                            let v = (r as u32) << i.rshift | (g as u32) << i.gshift | (b as u32) << i.bshift;
                            core::ptr::copy_nonoverlapping(v.to_le_bytes().as_ptr(), to.add(x * bpp), bpp.min(4));
                        },
                    }
                    to = to.add(n / 4 * bpp);
                }
                at += n;
            }
            smp::serve();
        });
        frames[..n].iter().filter(|f| **f != 0).for_each(|f| pmm::free(*f));
        if !super::console::graphics() { return false; }
        y += rows;
    }
    true
}

/// Back on the compositor's VT: show its last picture again. (From the
/// keyboard's interrupt, too.)
pub fn repaint() {
    { let mut s = SCREEN.lock(); s.stale = true; if s.shown.is_none() { return; } }
    crate::kthread::WORK.queue(|| paint(None));
}

// ------------------------------------------------------------ the open file

/// open(2) of /dev/dri/card0. The first one is the master, as on Linux.
pub fn open(node: &Arc<Node>, flags: u32) -> i64 {
    let c = Arc::new(Card { node: node.clone(), opener: payers::program(), my: Mutex::new(Mine::default()) });
    let first = { let mut s = SCREEN.lock(); let first = s.master == 0; if first { s.master = c.key(); } first };
    c.my.lock().was_master = first;
    devfile::install(c, flags)
}

impl Drop for Card {
    fn drop(&mut self) {
        let key = self.key();
        let mine = core::mem::take(self.my.get_mut());
        let tgid = {
            let mut s = SCREEN.lock();
            if s.master == key { s.master = 0; }
            // the display goes back to the console only when the compositor
            // showing it closes: SDDM starts the user's KWin while the
            // greeter's KWin still runs, and stops it a few seconds later
            if s.by == key {
                s.by = 0;
                BY.store(0, Ordering::Relaxed);
                s.shown = None;
                s.active = false;
                core::mem::replace(&mut s.owner_tgid, 0)
            } else { 0 }
        };
        super::console::release_display(tgid);
        // Not here, where the caller may have something locked.
        if mine.handles.is_empty() && mine.fbs.is_empty() { return; }
        crate::kthread::WORK.queue(move || {
            let Mine { handles, fbs, .. } = mine;
            for f in fbs.into_values() { if let Ok(f) = Arc::try_unwrap(f) { let_go(f.obj); } }
            for o in handles.into_values() { let_go(o); }
        });
    }
}

impl DevFile for Card {
    fn label(&self) -> String { String::from("/dev/dri/card0") }
    fn node(&self) -> Option<Arc<Node>> { Some(self.node.clone()) }
    fn stamp(&self) -> Option<u64> { Some(self.key() as u64) }
    fn poll(&self) -> u16 {
        let now = super::virtio::gpu::shown(uptime_us());
        POLLOUT | if self.my.lock().events.iter().any(|e| e.0 <= now) { POLLIN } else { 0 }
    }
    fn edge(&self) -> u64 { let now = super::virtio::gpu::shown(uptime_us()); let m = self.my.lock(); m.past + m.events.iter().filter(|e| e.0 <= now).count() as u64 }
    /// (one that is due and waits for a virtual machine's host is told of by
    /// `answered`; the time is for a host that is silent)
    fn until(&self) -> u64 {
        let now = uptime_us();
        self.my.lock().events.iter().map(|e| if e.0 < now { now + 2000 } else { e.0 } * 1000).min().unwrap_or(0)
    }
    fn read(&self, buf: &mut [u8]) -> i64 {
        let now = super::virtio::gpu::shown(uptime_us());
        let mut out = Vec::new();
        {
            let mut m = self.my.lock();
            if !m.events.iter().any(|e| e.0 <= now) { return -11; }
            let mut i = 0;
            while i < m.events.len() && out.len() + 32 <= buf.len() {
                if m.events[i].0 <= now { out.extend_from_slice(&m.events.remove(i).1); m.past += 1; } else { i += 1; }
            }
        }
        match put_bytes(buf.as_mut_ptr() as u64, &out) { Ok(()) => out.len() as i64, Err(e) => e }
    }
    /// A MAP_DUMB offset: one of this file's own buffers, and no more of it
    /// than there is.
    fn mmap(&self, off: u64, len: u64, _prot: u32, _shared: bool) -> Result<Backing, i64> {
        let obj = self.my.lock().handles.get(&((off >> MAP_SHIFT) as u32)).cloned().ok_or(-22i64)?;
        part(&obj, off & ((1 << MAP_SHIFT) - 1), len, true)
    }
    fn ioctl(&self, req: u64, arg: u64) -> i64 {
        if req >> 8 & 0xff != 0x64 { return -25; }
        let size = (req >> 16 & 0x3fff) as usize;
        let mut b = if size > 0 { match uslice(arg, size) { Ok(s) => s.to_vec(), Err(e) => return e } } else { Vec::new() };
        let r = self.handle((req & 0xff) as u32, &mut b);
        if r >= 0 && size > 0 && req & 2 << 30 != 0 { if let Err(e) = put_bytes(arg, &b) { return e; } }
        r
    }
}

/// These change the display, or say who may use it.
fn for_master(nr: u32) -> bool { matches!(nr, 0x11 | 0xA2 | 0xA3 | 0xA5 | 0xAB | 0xB0 | 0xB1 | 0xB7 | 0xBA | 0xBB | 0xBC) }

impl Card {
    fn key(&self) -> usize { self as *const _ as usize }
    fn is_master(&self) -> bool { SCREEN.lock().master == self.key() }

    /// SET_MASTER and DROP_MASTER are for the administrator, and for a program
    /// that opened the card itself and was its master before.
    fn may_be_master(&self) -> bool { self.my.lock().was_master && self.opener != 0 && self.opener == payers::program() || crate::proc::cred::capable(21) }

    /// Framebuffer `id` for this file: its own, or the one on the screen.
    fn fb(&self, id: u32) -> Option<Arc<Fb>> {
        let own = self.my.lock().fbs.get(&id).cloned();
        own.or_else(|| SCREEN.lock().shown.as_ref().filter(|f| f.0 == id).map(|f| f.1.clone()))
    }
    /// The same for a blob.
    fn blob(&self, id: u32) -> Option<Blob> {
        let own = self.my.lock().blobs.get(&id).cloned();
        own.or_else(|| SCREEN.lock().mode.as_ref().filter(|m| m.0 == id).map(|m| m.1.clone()))
    }

    /// Framebuffer `id` comes to the screen: `parts` of it have changed since
    /// the last picture (None: it may be another one altogether).
    fn show(&self, id: u32, fb: Arc<Fb>, parts: Option<&[Rect]>) {
        let tgid = crate::proc::with_current(|p| p.tgid);
        let new = {
            let mut s = SCREEN.lock();
            if s.shown.is_none() || s.by != self.key() { s.stale = true; }
            s.shown = Some((id, fb));
            s.by = self.key();
            BY.store(s.by, Ordering::Relaxed);
            s.active = true;
            core::mem::replace(&mut s.owner_tgid, tgid) != tgid
        };
        if new { super::console::claim_display_drm(tgid); }
        paint(parts);
    }

    /// An event of `kind` (1: vblank, 2: a flip is complete) at time `at`.
    fn queue(&self, kind: u32, at: u64, user_data: u64) -> i64 {
        let mut e = [0u8; 32];
        w32(&mut e, 0, kind);
        w32(&mut e, 4, 32);
        w64(&mut e, 8, user_data);
        w32(&mut e, 16, (at / 1_000_000) as u32);
        w32(&mut e, 20, (at % 1_000_000) as u32);
        w32(&mut e, 24, (at / FRAME) as u32);
        w32(&mut e, 28, CRTC);
        self.my.lock().events.push((at, e));
        crate::proc::tell(self.key() as u64);
        0
    }
    /// The picture that was just shown is complete: at once, but not sooner
    /// after the one before than a 60 Hz screen would take.
    fn queue_flip(&self, user_data: u64) -> i64 {
        let at = { let mut s = SCREEN.lock(); s.last_flip = uptime_us().max(s.last_flip + FRAME); s.last_flip };
        self.queue(2, at, user_data)
    }
    fn room_for_event(&self) -> bool { self.my.lock().events.len() < EVENTS }

    fn new_handle(&self, obj: Arc<ShmObj>) -> Result<u32, i64> {
        let mut m = self.my.lock();
        // the lowest free number
        let h = m.handles.keys().zip(1..).find(|(k, n)| **k != *n).map_or(m.handles.len() as u32 + 1, |(_, n)| n);
        if h >= HANDLES { return Err(-12); }
        m.handles.insert(h, obj);
        Ok(h)
    }

    /// PRIME: dumb buffers as dma-buf descriptors (struct drm_prime_handle
    /// { u32 handle; u32 flags; s32 fd; }). KWin's QPainter renderer exports its
    /// buffers and imports them again to make framebuffers.
    fn prime(&self, nr: u32, b: &mut [u8]) -> i64 {
        if b.len() < 12 { return -22; }
        if nr == 0x2d {
            let Some(obj) = self.my.lock().handles.get(&r32(b, 0)).cloned() else { return -2 };
            let fd = devfile::install(Arc::new(DmaBuf::whole(obj)), O_RDWR | r32(b, 4) & O_CLOEXEC);
            if fd < 0 { return fd; }
            w32(b, 8, fd as u32);
        } else {
            let fd = r32(b, 8) as i32;
            if fd < 0 { return -9; }
            // (shared memory of other kinds is no buffer: the program may only read it)
            let Some(obj) = devfile::get(fd as u64).and_then(|d| d.any()?.downcast_ref::<DmaBuf>().filter(|d| d.off == 0).map(|d| d.obj.clone())) else { return if crate::syscall::get_fd(fd as u64).is_ok() { -22 } else { -9 } };
            let found = self.my.lock().handles.iter().find(|(_, d)| Arc::ptr_eq(d, &obj)).map(|(h, _)| *h);
            match found.map_or_else(|| self.new_handle(obj), Ok) { Ok(h) => w32(b, 0, h), Err(e) => return e }
        }
        0
    }

    /// struct drm_mode_create_dumb
    fn create_dumb(&self, b: &mut [u8]) -> i64 {
        let (h, w, bpp) = (r32(b, 0), r32(b, 4), r32(b, 8));
        if w == 0 || h == 0 || w > 16384 || h > 16384 || bpp == 0 || bpp > 32 { return -22; }
        let pitch = (w * bpp.div_ceil(8) + 63) & !63;
        let size = pitch as u64 * h as u64;
        let pages = size.div_ceil(PAGE_SIZE);
        settle();
        // one program gets a quarter of the memory for pictures at most
        let who = payers::program();
        if !payers::dumb(who, pages as i64, pmm::stats().0 as i64 / 4) { return -12; }
        let obj = Arc::new(ShmObj::new(size));
        MADE.lock().push((Arc::downgrade(&obj), who, pages));
        let handle = match self.new_handle(obj) { Ok(h) => h, Err(e) => { settle(); return e } };
        w32(b, 16, handle);
        w32(b, 20, pitch);
        w64(b, 24, size);
        0
    }
    fn close_handle(&self, h: u32) -> bool {
        let gone = self.my.lock().handles.remove(&h);
        let was = gone.is_some();
        if let Some(o) = gone { let_go(o); }
        was
    }

    fn add_fb(&self, w: u32, h: u32, format: u32, handle: u32, pitch: u32, offset: u32) -> Result<u32, i64> {
        if w == 0 || h == 0 || w > 16384 || h > 16384 || (pitch as u64) < w as u64 * 4 || (pitch | offset) & 3 != 0 { return Err(-22); }
        let mut m = self.my.lock();
        let obj = m.handles.get(&handle).cloned().ok_or(-2i64)?;
        if offset as u64 + pitch as u64 * (h as u64 - 1) + w as u64 * 4 > obj.size() { return Err(-22); }
        if m.fbs.len() >= FBS { return Err(-12); }
        let id = next_id();
        m.fbs.insert(id, Arc::new(Fb { obj, width: w, height: h, pitch, offset, format }));
        Ok(id)
    }

    /// WAIT_VBLANK: until picture `sequence` is due (union drm_wait_vblank).
    fn wait_vblank(&self, b: &mut [u8]) -> i64 {
        const RELATIVE: u32 = 1;
        const EVENT: u32 = 0x400_0000;
        const NEXT_ON_MISS: u32 = 0x1000_0000;
        let kind = r32(b, 0);
        if kind & !(RELATIVE | EVENT | NEXT_ON_MISS) != 0 { return -22; } // another CRTC, a signal
        let cur = uptime_us() / FRAME;
        // (the program counts with 32 bits)
        let mut ahead = if kind & RELATIVE != 0 { r32(b, 4) } else { r32(b, 4).wrapping_sub(cur as u32) } as i32 as i64;
        if ahead <= 0 { ahead = (kind & NEXT_ON_MISS != 0) as i64; }
        let due = cur + ahead as u64;
        w32(b, 0, kind & !RELATIVE);
        w32(b, 4, due as u32);
        if kind & EVENT != 0 {
            if !self.room_for_event() { return -12; }
            return self.queue(1, due * FRAME, r64(b, 8));
        }
        let start = uptime_us();
        loop {
            let now = uptime_us();
            if now >= due * FRAME { break; }
            if now - start > 3_000_000 { return -16; } // as Linux: it gives up
            if crate::kthread::ksleep(self.key(), (due * FRAME - now).div_ceil(1000).min(1000), true) == crate::kthread::Wake::Interrupted { return -4; }
        }
        let cur = uptime_us() / FRAME;
        w32(b, 4, cur as u32);
        w64(b, 8, cur * FRAME / 1_000_000);
        w64(b, 16, cur * FRAME % 1_000_000);
        0
    }

    fn handle(&self, nr: u32, b: &mut [u8]) -> i64 {
        macro_rules! need { ($n:expr) => { if b.len() < $n { return -22; } } }
        if for_master(nr) && !self.is_master() { return -13; }
        match nr {
            0x00 => { // VERSION
                need!(64);
                w32(b, 0, 1); w32(b, 4, 0); w32(b, 8, 0);
                let strs: [(&[u8], usize); 3] = [(b"simpledrm", 16), (b"20200625", 32), (b"DRM driver for simple-framebuffer platform devices", 48)];
                for (s, o) in strs {
                    let cap = r64(b, o) as usize;
                    let ptr = r64(b, o + 8);
                    if ptr != 0 && cap > 0 { let n = s.len().min(cap); if put_bytes(ptr, &s[..n]).is_err() { return -14; } }
                    w64(b, o, s.len() as u64);
                }
                0
            }
            0x01 => { need!(16); w64(b, 0, 0); 0 } // GET_UNIQUE
            0x02 => { need!(4); w32(b, 0, 1); 0 } // GET_MAGIC
            0x11 => 0, // AUTH_MAGIC
            0x0c => { // GET_CAP
                need!(16);
                let v = match r64(b, 0) {
                    0x1 => 1,       // DUMB_BUFFER
                    0x3 => 24,      // DUMB_PREFERRED_DEPTH
                    0x4 => 1,       // DUMB_PREFER_SHADOW (scanout copies anyway)
                    0x5 => 3,       // PRIME: import | export
                    0x6 => 1,       // TIMESTAMP_MONOTONIC
                    0x8 | 0x9 => 64, // CURSOR_WIDTH/HEIGHT
                    0x10 => 1,      // ADDFB2_MODIFIERS
                    0x12 => 1,      // CRTC_IN_VBLANK_EVENT
                    _ => 0,
                };
                w64(b, 8, v);
                0
            }
            // SET_CLIENT_CAP: STEREO_3D, UNIVERSAL_PLANES, ATOMIC, ASPECT_RATIO
            0x0d => { need!(16); if (1..=4).contains(&r64(b, 0)) { 0 } else { -22 } }
            0x1e => { // SET_MASTER
                if !self.may_be_master() { return -13; }
                let key = self.key();
                { let mut s = SCREEN.lock(); if s.master != 0 && s.master != key { return -16; } s.master = key; }
                self.my.lock().was_master = true;
                0
            }
            0x1f => { // DROP_MASTER
                if !self.may_be_master() { return -13; }
                let mut s = SCREEN.lock();
                if s.master != self.key() { return -22; }
                s.master = 0;
                0
            }
            0x2d | 0x2e => self.prime(nr, b),
            0x09 => { need!(8); if self.close_handle(r32(b, 0)) { 0 } else { -22 } } // GEM_CLOSE
            0x3a => { need!(24); self.wait_vblank(b) }
            0xA0 => self.getresources(b),
            0xA1 => { // GETCRTC
                need!(104);
                if r32(b, 12) != CRTC { return -2; }
                let (fb, active) = { let s = SCREEN.lock(); (s.shown.as_ref().map_or(0, |f| f.0), s.active) };
                w32(b, 16, fb);
                w32(b, 20, 0); w32(b, 24, 0);
                w32(b, 28, 0); // gamma_size
                w32(b, 32, active as u32);
                b[36..104].copy_from_slice(&modeinfo());
                0
            }
            0xA2 => { // SETCRTC
                need!(104);
                if r32(b, 12) != CRTC { return -2; }
                let mut id = r32(b, 16);
                if id == u32::MAX { id = SCREEN.lock().shown.as_ref().map_or(0, |f| f.0); } // the one it has
                if id == 0 { let mut s = SCREEN.lock(); s.shown = None; if r32(b, 8) == 0 { s.active = false; } return 0; }
                let Some(fb) = self.fb(id) else { return -2 };
                self.show(id, fb, None);
                0
            }
            0xA3 | 0xBB => -6, // CURSOR, CURSOR2: no hardware cursor (ENXIO)
            0xA4 => -22, // GETGAMMA: no gamma table (gamma_size 0)
            0xA5 => 0, // SETGAMMA: accepted and ignored
            0xA6 => { // GETENCODER
                need!(20);
                if r32(b, 0) != ENCODER { return -2; }
                w32(b, 4, 0); // DRM_MODE_ENCODER_NONE
                w32(b, 8, CRTC);
                w32(b, 12, 1);
                w32(b, 16, 0);
                0
            }
            0xA7 => getconnector(b),
            0xAA => getproperty(b),
            0xAB => { need!(16); if r32(b, 12) == CONNECTOR && r32(b, 8) == P_DPMS { SCREEN.lock().dpms = r64(b, 0); } 0 } // SETPROPERTY
            0xAC => { // GETPROPBLOB
                need!(16);
                let id = r32(b, 0);
                let data = if id == IN_FORMATS_BLOB { Some(Arc::new(in_formats_blob())) } else { self.blob(id) };
                let Some(data) = data else { return -2 };
                let cap = r32(b, 4) as usize;
                let ptr = r64(b, 8);
                if ptr != 0 && cap >= data.len() { if put_bytes(ptr, &data).is_err() { return -14; } }
                w32(b, 4, data.len() as u32);
                0
            }
            0xAE => { // ADDFB
                need!(28);
                let (w, h, pitch, bpp, depth, handle) = (r32(b, 4), r32(b, 8), r32(b, 12), r32(b, 16), r32(b, 20), r32(b, 24));
                if bpp != 32 { return -22; }
                let format = if depth == 32 { ARGB8888 } else { XRGB8888 };
                match self.add_fb(w, h, format, handle, pitch, 0) { Ok(id) => { w32(b, 0, id); 0 } Err(e) => e }
            }
            0xB8 => { // ADDFB2
                need!(104);
                let (w, h, format, flags) = (r32(b, 4), r32(b, 8), r32(b, 12), r32(b, 16));
                // (flag 2: modifiers; there is only the linear one)
                if !FORMATS.contains(&format) || flags & 2 != 0 && r64(b, 72) != 0 { return -22; }
                match self.add_fb(w, h, format, r32(b, 20), r32(b, 36), r32(b, 52)) { Ok(id) => { w32(b, 0, id); 0 } Err(e) => e }
            }
            0xAF | 0xD0 => { // RMFB, CLOSEFB (which leaves the picture on the screen)
                need!(4);
                let id = r32(b, 0);
                let gone = self.my.lock().fbs.remove(&id);
                let Some(gone) = gone else { return -2 };
                { let mut s = SCREEN.lock(); if nr == 0xAF && s.shown.as_ref().is_some_and(|f| f.0 == id) { s.shown = None; } }
                if let Ok(f) = Arc::try_unwrap(gone) { let_go(f.obj); }
                0
            }
            0xAD => { // GETFB
                need!(28);
                let id = r32(b, 0);
                let Some(fb) = self.fb(id) else { return -2 };
                w32(b, 4, fb.width); w32(b, 8, fb.height); w32(b, 12, fb.pitch); w32(b, 16, 32); w32(b, 20, 24);
                w32(b, 24, 0); // its buffer is not handed out
                0
            }
            0xB0 => { // PAGE_FLIP
                need!(24);
                super::latency::used();
                if r32(b, 0) != CRTC { return -2; }
                let (id, event) = (r32(b, 4), r32(b, 8) & 1 != 0);
                let Some(fb) = self.fb(id) else { return -2 };
                if !SCREEN.lock().active { return -22; }
                if event && !self.room_for_event() { return -12; }
                self.show(id, fb, None);
                if event { self.queue_flip(r64(b, 16)) } else { 0 }
            }
            0xB1 => { // DIRTYFB
                need!(24);
                let (id, n, clips) = (r32(b, 0), r32(b, 12) as usize, r64(b, 16));
                if self.fb(id).is_none() { return -2; }
                if n > 256 { return -22; }
                let Ok(c) = uslice(clips, if clips == 0 { 0 } else { n * 8 }).map(|c| c.to_vec()) else { return -14 };
                if SCREEN.lock().shown.as_ref().is_none_or(|f| f.0 != id) { return 0; }
                let at = |c: &[u8], o: usize| u16::from_le_bytes([c[o], c[o + 1]]) as i64;
                let parts: Vec<Rect> = c.chunks_exact(8).map(|c| Rect { x0: at(c, 0), y0: at(c, 2), x1: at(c, 4), y1: at(c, 6) }).collect();
                paint(if parts.is_empty() { None } else { Some(&parts) });
                0
            }
            0xB2 => { need!(32); self.create_dumb(b) }
            0xB3 => { // MAP_DUMB
                need!(16);
                let h = r32(b, 0);
                if !self.my.lock().handles.contains_key(&h) { return -2; }
                w64(b, 8, (h as u64) << MAP_SHIFT);
                0
            }
            0xB4 => { need!(4); if self.close_handle(r32(b, 0)) { 0 } else { -2 } } // DESTROY_DUMB
            0xB5 => { // GETPLANERESOURCES
                need!(12);
                let ptr = r64(b, 0);
                if r32(b, 8) >= 1 && ptr != 0 { if put_u32s(ptr, &[PLANE]).is_err() { return -14; } }
                w32(b, 8, 1);
                0
            }
            0xB6 => { // GETPLANE
                need!(32);
                if r32(b, 0) != PLANE { return -2; }
                let id = SCREEN.lock().shown.as_ref().map_or(0, |f| f.0);
                w32(b, 4, if id != 0 { CRTC } else { 0 });
                w32(b, 8, id);
                w32(b, 12, 1);
                w32(b, 16, 0);
                let ptr = r64(b, 24);
                if r32(b, 20) >= FORMATS.len() as u32 && ptr != 0 { if put_u32s(ptr, &FORMATS).is_err() { return -14; } }
                w32(b, 20, FORMATS.len() as u32);
                0
            }
            0xB7 => { // SETPLANE
                need!(48);
                if r32(b, 0) != PLANE { return -2; }
                let id = r32(b, 8);
                if id == 0 { SCREEN.lock().shown = None; return 0; }
                let Some(fb) = self.fb(id) else { return -2 };
                self.show(id, fb, None);
                0
            }
            0xB9 => { // OBJ_GETPROPERTIES
                need!(32);
                let id = r32(b, 20);
                let Some(props) = object_props(id).or_else(|| self.fb(id).map(|_| Vec::new())) else { return -2 };
                let (pp, vp, cap) = (r64(b, 0), r64(b, 8), r32(b, 16) as usize);
                if cap >= props.len() {
                    let ids: Vec<u32> = props.iter().map(|p| p.0).collect();
                    let vals: Vec<u64> = props.iter().map(|p| p.1).collect();
                    if put_u32s(pp, &ids).is_err() || put_u64s(vp, &vals).is_err() { return -14; }
                }
                w32(b, 16, props.len() as u32);
                0
            }
            0xBA => { // OBJ_SETPROPERTY
                need!(24);
                if r32(b, 12) == CONNECTOR && r32(b, 8) == P_DPMS { SCREEN.lock().dpms = r64(b, 0); }
                0
            }
            0xBC => self.atomic(b),
            0xBD => { // CREATEPROPBLOB
                need!(16);
                let (ptr, len) = (r64(b, 0), r32(b, 8) as usize);
                if len == 0 || len > BLOB_BYTES { return -22; }
                let Ok(d) = uslice(ptr, len).map(|d| d.to_vec()) else { return -14 };
                let mut m = self.my.lock();
                // (what the kernel needs to remember one counts, too)
                if m.blobs.values().map(|b| b.len() + 128).sum::<usize>() + len > BLOB_BYTES { return -12; }
                let id = next_id();
                m.blobs.insert(id, Arc::new(d));
                w32(b, 12, id);
                0
            }
            0xBE => { need!(4); if self.my.lock().blobs.remove(&r32(b, 0)).is_some() { 0 } else { -2 } } // DESTROYPROPBLOB
            _ => -22,
        }
    }

    fn getresources(&self, b: &mut [u8]) -> i64 {
        if b.len() < 64 { return -22; }
        let fbs: Vec<u32> = self.my.lock().fbs.keys().copied().collect();
        let lists: [(usize, usize, Vec<u32>); 4] = [(0, 32, fbs), (8, 36, vec![CRTC]), (16, 40, vec![CONNECTOR]), (24, 44, vec![ENCODER])];
        for (po, co, ids) in lists.iter() {
            let ptr = r64(b, *po);
            if r32(b, *co) as usize >= ids.len() && ptr != 0 { if put_u32s(ptr, ids).is_err() { return -14; } }
            w32(b, *co, ids.len() as u32);
        }
        let (w, h) = screen();
        w32(b, 48, 1); w32(b, 52, w.max(4096)); w32(b, 56, 1); w32(b, 60, h.max(4096));
        0
    }

    fn atomic(&self, b: &mut [u8]) -> i64 {
        if b.len() < 56 { return -22; }
        let flags = r32(b, 0);
        let n = r32(b, 4) as usize;
        if n > 16 { return -22; }
        let (objs_p, counts_p, props_p, vals_p, user) = (r64(b, 8), r64(b, 16), r64(b, 24), r64(b, 32), r64(b, 48));
        let get = |p: u64, len: usize| uslice(p, len).map(|s| s.to_vec()).map_err(|_| -14i64);
        let (objs, counts) = match (get(objs_p, n * 4), get(counts_p, n * 4)) { (Ok(a), Ok(b)) => (a, b), _ => return -14 };
        let total: u64 = (0..n).map(|i| r32(&counts, i * 4) as u64).sum();
        if total > 256 { return -22; }
        let total = total as usize;
        let (props, vals) = match (get(props_p, total * 4), get(vals_p, total * 8)) { (Ok(a), Ok(b)) => (a, b), _ => return -14 };
        let (mut fb, mut active, mut mode) = { let s = SCREEN.lock(); (s.shown.clone(), s.active, s.mode.clone()) };
        let mut damage: Option<Blob> = None;
        let mut k = 0;
        for i in 0..n {
            let obj = r32(&objs, i * 4);
            for _ in 0..r32(&counts, i * 4) {
                let (p, v) = (r32(&props, k * 4), r64(&vals, k * 8));
                k += 1;
                match (obj, p) {
                    (PLANE, P_FB_ID) => fb = match v { 0 => None, _ => match self.fb(v as u32) { Some(f) => Some((v as u32, f)), None => return -2 } },
                    (PLANE, P_CRTC_ID) | (CONNECTOR, P_CRTC_ID) => if v != 0 && v != CRTC as u64 { return -22; },
                    (PLANE, P_DAMAGE) => damage = match v { 0 => None, _ => match self.blob(v as u32) { Some(d) if d.len() % 16 == 0 => Some(d), _ => return -22 } },
                    (CRTC, P_ACTIVE) => active = v != 0,
                    (CRTC, P_MODE_ID) => mode = match v {
                        0 => None,
                        _ => {
                            let Some(m) = self.blob(v as u32) else { return -2 };
                            // only the fixed mode can be set
                            let (w, h) = screen();
                            if m.len() < 68 || u16::from_le_bytes([m[4], m[5]]) as u32 != w || u16::from_le_bytes([m[14], m[15]]) as u32 != h { return -22; }
                            Some((v as u32, m))
                        }
                    },
                    (PLANE, _) | (CRTC, _) | (CONNECTOR, _) => {}
                    _ => return -2,
                }
            }
        }
        if flags & 0x100 != 0 { return 0; } // TEST_ONLY
        if flags & 1 != 0 && !self.room_for_event() { return -12; }
        // struct drm_mode_rect: what differs from the picture before
        let at = |c: &[u8], o: usize| r32(c, o) as i32 as i64;
        let parts: Option<Vec<Rect>> = damage.map(|d| d.chunks_exact(16).map(|c| Rect { x0: at(c, 0), y0: at(c, 4), x1: at(c, 8), y1: at(c, 12) }).collect());
        { let mut s = SCREEN.lock(); s.active = active; s.mode = mode; if !active || fb.is_none() { s.shown = fb.clone(); s.stale = true; } }
        if let Some((id, f)) = fb.filter(|_| active) { self.show(id, f, parts.as_deref()); }
        if flags & 1 != 0 { return self.queue_flip(user); }
        0
    }
}

fn getconnector(b: &mut [u8]) -> i64 {
    if b.len() < 80 { return -22; }
    if r32(b, 48) != CONNECTOR { return -2; }
    let props = object_props(CONNECTOR).unwrap_or_default();
    let (enc_p, modes_p, props_p, vals_p) = (r64(b, 0), r64(b, 8), r64(b, 16), r64(b, 24));
    let (c_modes, c_props, c_enc) = (r32(b, 32), r32(b, 36), r32(b, 40));
    if c_modes >= 1 && modes_p != 0 { if put_bytes(modes_p, &modeinfo()).is_err() { return -14; } }
    if c_props as usize >= props.len() {
        let ids: Vec<u32> = props.iter().map(|p| p.0).collect();
        let vals: Vec<u64> = props.iter().map(|p| p.1).collect();
        if put_u32s(props_p, &ids).is_err() || put_u64s(vals_p, &vals).is_err() { return -14; }
    }
    if c_enc >= 1 && enc_p != 0 { if put_u32s(enc_p, &[ENCODER]).is_err() { return -14; } }
    w32(b, 32, 1);
    w32(b, 36, props.len() as u32);
    w32(b, 40, 1);
    w32(b, 44, ENCODER);
    w32(b, 52, 0); // DRM_MODE_CONNECTOR_Unknown
    w32(b, 56, 1);
    w32(b, 60, 1); // connected
    let (w, h) = screen();
    w32(b, 64, w * 254 / 960); // mm at 96 dpi
    w32(b, 68, h * 254 / 960);
    w32(b, 72, 1); // subpixel unknown
    0
}

fn getproperty(b: &mut [u8]) -> i64 {
    if b.len() < 64 { return -22; }
    let id = r32(b, 16);
    let Some(p) = PROPS.iter().find(|p| p.id == id) else { return -2 };
    let (vals_p, enum_p) = (r64(b, 0), r64(b, 8));
    let (c_vals, c_enum) = (r32(b, 56), r32(b, 60));
    w32(b, 20, p.flags);
    b[24..56].fill(0);
    b[24..24 + p.name.len()].copy_from_slice(p.name.as_bytes());
    if c_vals as usize >= p.values.len() { if put_u64s(vals_p, p.values).is_err() { return -14; } }
    if c_enum as usize >= p.enums.len() && enum_p != 0 && !p.enums.is_empty() {
        let mut e = Vec::with_capacity(p.enums.len() * 40);
        for (v, n) in p.enums {
            let mut x = [0u8; 40];
            x[0..8].copy_from_slice(&v.to_le_bytes());
            x[8..8 + n.len()].copy_from_slice(n.as_bytes());
            e.extend_from_slice(&x);
        }
        if put_bytes(enum_p, &e).is_err() { return -14; }
    }
    w32(b, 56, p.values.len() as u32);
    w32(b, 60, p.enums.len() as u32);
    0
}
