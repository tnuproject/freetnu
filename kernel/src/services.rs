//! Small jobs that have to wait for a moment when nothing is locked: files for
//! a device that has come, the end of a mount. Whoever has one says so with `ask`, also with locks
//! held. The next system call sees it in one word; it does the short jobs
//! itself, and leaves to the thread `services` those that take their time, so
//! that they do not fall on a program that only wanted to know its number. A
//! task of real time leaves nearly all of them.
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::{AcqRel, Relaxed, Release}};
use crate::kthread;

/// Terminals whose master is gone: their sessions are told (pty.rs).
pub const HANGUPS: u32 = 1;
/// Volumes whose last mount is gone (fs::mount).
pub const VOLUMES: u32 = 2;
/// Files a driver wants (drivers::firmware).
pub const FIRMWARE: u32 = 4;
/// Devices that came or went, and the power button.
pub const DEVICES: u32 = 8;
/// Threads whose memory was not all there when they ended (proc::settle_ends).
pub const ENDS: u32 = 16;
/// Work of the file systems that can wait (diskroot::tend).
const TEND: u32 = 64;
/// Files with O_ASYNC became ready, perhaps (fs::owner).
const SIGNALS: u32 = 256;
/// Caches shrink, for a task that has no time for it (diskroot::relieve).
const ROOM: u32 = 128;
/// always for the thread
const SLOW: u32 = ENDS | TEND;

/// for the next system call, and for the thread
static WORK: AtomicU32 = AtomicU32::new(0);
static LEFT: AtomicU32 = AtomicU32::new(0);

pub fn ask(what: u32) { WORK.fetch_or(what, Release); }

/// At the entry of a system call, with nothing locked but the kernel.
#[inline]
pub fn here() {
    let hurry = crate::arch::smp::this().hurry;
    if WORK.load(Relaxed) != 0 {
        let w = WORK.swap(0, AcqRel);
        let left = w & if hurry { SLOW | FIRMWARE | DEVICES } else { SLOW };
        if left != 0 { leave(left); }
        jobs(w & !left);
    }
    if !hurry { crate::fs::diskroot::relieve(); } else if crate::mm::pmm::short() { leave(ROOM); }
    crate::net::virt::service();
    crate::cgroup::charge();
}

/// At the end of a trap, with nothing locked but the kernel: somebody may wait
/// for this, and no system call need come.
#[inline]
pub fn after() { if WORK.load(Relaxed) & ENDS != 0 { WORK.fetch_and(!ENDS, AcqRel); leave(ENDS); } }

fn leave(what: u32) { LEFT.fetch_or(what, Release); kthread::kwakeup(&LEFT as *const _ as usize); }

/// The timer of the first processor: what has to be looked at now and then is,
/// by the next system call. On a computer that does nothing nobody looks.
pub fn tick() {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let now = crate::arch::pit::uptime_ms();
    if now < NEXT.load(Relaxed) { return; }
    NEXT.store(now + 16, Relaxed);
    if crate::fs::owner::WATCHED.load(Relaxed) != 0 { ask(SIGNALS); }
    ask(DEVICES | if crate::fs::ext2::TEND.load(Relaxed) { TEND } else { 0 });
    // (the embedded controller of a laptop, the lid, what the firmware has to say)
    if crate::drivers::laptop::due(now) { crate::drivers::laptop::look(); }
}

#[cold]
fn jobs(w: u32) {
    if w & SIGNALS != 0 { crate::fs::owner::look(); }
    if w & HANGUPS != 0 { crate::pty::deliver_pending(); }
    if w & DEVICES != 0 {
        crate::drivers::acpi::poll_power_button();
        crate::drivers::xhci::service_usbfs();
        crate::drivers::ttyusb::service();
        crate::drivers::uvc::service();
        crate::drivers::uaudio::service();
    }
    if w & FIRMWARE != 0 { crate::drivers::firmware::service(); }
    if w & VOLUMES != 0 { crate::fs::mount::service(); }
    if w & ENDS != 0 { crate::proc::settle_ends(); }
    if w & ROOM != 0 { crate::fs::diskroot::relieve(); }
    if w & TEND != 0 { crate::fs::diskroot::tend(); }
}

pub fn start() {
    kthread::spawn("services", || loop {
        let w = LEFT.swap(0, AcqRel);
        // (one that fails does not take the others with it)
        for b in 0..32 { if w >> b & 1 != 0 { crate::guard::run("services", || jobs(1 << b)); } }
        // it does a little every other millisecond, until there is no more
        let more = w & TEND != 0 && crate::fs::ext2::TEND.load(Relaxed);
        if more { LEFT.fetch_or(TEND, Release); }
        if more || LEFT.load(Relaxed) == 0 { kthread::ksleep(&LEFT as *const _ as usize, if more { 2 } else { 0 }, false); }
    });
}
