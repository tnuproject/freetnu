//! xHCI (USB 3.x host controller) driver: devices on root ports and behind
//! USB 2/3 hubs (transaction translators for low/full-speed devices), HID
//! boot-protocol keyboards and mice, mass storage (bulk-only SCSI disks as
//! /dev/sdX). Event rings are polled from the timer tick, so no MSI/MSI-X
//! setup is needed. Devices are enumerated at boot and on hot-plug (root
//! port change events, hub status-change endpoints). Key reports become
//! PS/2 set-1 scancodes for the common keyboard layer (layouts, repeat).
//!
//! usbfs: every device is also /dev/bus/usb/BBB/DDD with the Linux usbdevfs
//! interface (descriptors by read(), control/bulk/interrupt URBs, claiming
//! interfaces), so libusb and the user-space drivers built on it
//! (libfprint fingerprint readers, SANE scanners, game controllers, SDR,
//! firmware tools) drive devices the kernel has no driver for.
//! Isochronous transfers exist inside the kernel only (`Stream`: webcams,
//! drivers/uvc.rs); usbfs refuses them.
//!
//! Devices of no class above are offered to OpenBSD's drivers (Ethernet and
//! wireless adapters, phones): the calls at the end of this file, and
//! compat/bsd/freetnu/usb.c on the other side.
use crate::arch::pit;
use crate::drivers::{hid::Hid, pci, touchpad::{self, Field}};
use crate::mm::{paging::map_phys, phys_to_virt, pmm};
use alloc::boxed::Box;
use alloc::collections::VecDeque;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::{read_volatile, write_volatile};
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use spin::Mutex;

const TRB_NORMAL: u32 = 1;
const TRB_SETUP: u32 = 2;
const TRB_DATA: u32 = 3;
const TRB_STATUS: u32 = 4;
const TRB_ISOCH: u32 = 5;
const TRB_LINK: u32 = 6;
const TRB_ENABLE_SLOT: u32 = 9;
const TRB_ADDRESS_DEVICE: u32 = 11;
const TRB_CONFIGURE_EP: u32 = 12;
const TRB_EVALUATE_CTX: u32 = 13;
const TRB_DISABLE_SLOT: u32 = 10;
const TRB_RESET_EP: u32 = 14;
const TRB_SET_TR_DEQ: u32 = 16;
const EV_TRANSFER: u32 = 32;
const EV_CMD_COMPLETE: u32 = 33;
const EV_PORT_CHANGE: u32 = 34;
const RING_TRBS: usize = 256;
/// The event ring: a camera makes 8 events in a millisecond
const EV_TRBS: usize = 1024;

type Trb = [u32; 4];

struct Ring { phys: u64, virt: *mut Trb, idx: usize, cycle: u32 }
unsafe impl Send for Ring {}

impl Ring {
    fn new() -> Option<Ring> {
        let phys = pmm::alloc_zeroed()?;
        let virt = phys_to_virt(phys) as *mut Trb;
        unsafe { write_volatile(virt.add(RING_TRBS - 1), [phys as u32, (phys >> 32) as u32, 0, (TRB_LINK << 10) | 2]); }
        Some(Ring { phys, virt, idx: 0, cycle: 1 })
    }
    fn push(&mut self, t: Trb) -> u64 {
        let at = self.phys + (self.idx * 16) as u64;
        unsafe {
            let p = self.virt.add(self.idx);
            write_volatile(&mut (*p)[0], t[0]);
            write_volatile(&mut (*p)[1], t[1]);
            write_volatile(&mut (*p)[2], t[2]);
            write_volatile(&mut (*p)[3], (t[3] & !1) | self.cycle);
        }
        self.idx += 1;
        if self.idx == RING_TRBS - 1 {
            unsafe {
                let l = self.virt.add(RING_TRBS - 1);
                let c = read_volatile(&(*l)[3]);
                // inside a chained transfer the link is part of the chain
                let chain = if matches!((t[3] >> 10) & 0x3F, TRB_NORMAL | TRB_ISOCH) { t[3] & (1 << 4) } else { 0 };
                write_volatile(&mut (*l)[3], (c & !(1 | 1 << 4)) | chain | self.cycle);
            }
            self.idx = 0;
            self.cycle ^= 1;
        }
        at
    }
}

#[allow(dead_code)]
struct Keyboard { slot: u8, dci: u8, ring: Ring, buf_phys: u64, port: u8, mouse: bool,
    /// bytes asked for; the fields of the reports (report protocol) and keys held
    len: usize, h: Hid,
    /// the endpoint's address; its transfer ended in an error: when to start it again, and how often in a row
    addr: u8, again: Option<u64>, errs: u8,
    /// keyboards: the interface that has the lamps, and what they show
    leds: Option<(u8, u8)> }

/// A port to look at later. A plug bounces while it goes in, so a new
/// connection has to hold for 100 ms before the port is reset, and a device
/// that did not answer the first time gets more chances, with longer waits.
/// `hub`: the slot of the hub the port is on, 0: the controller's own.
struct Later { hub: u8, port: u8, at: u64, tries: u8 }
/// tries before a port is left alone (until something is plugged in again)
const TRIES: u8 = 5;

#[derive(PartialEq)]
enum Kind { Other, Hid, Hub, Msc, Video, Audio }

/// A configured device: where it sits, its control ring, and hub state
#[allow(dead_code)]
struct Dev {
    /// never used again, unlike the slot (compat/bsd/freetnu/usb.c)
    uid: u32,
    /// EP0 stopped after an error of a transfer of OpenBSD's
    ep0_halted: bool,
    slot: u8, root: u8, route: u32, depth: u8, speed: u32, parent: u8, pport: u8, tt: (u8, u8),
    ep0: Ring, input: u64, buf: u64, kind: Kind,
    /// usbfs: device descriptor + configuration descriptor, configuration value,
    /// endpoints opened for user space, claimed interfaces (interface, file key)
    desc: Vec<u8>, cfg_val: u8, ueps: Vec<UEp>, max_dci: u32, claims: Vec<(u8, usize)>,
    /// hubs: the slot on each port, the port count, the status-change endpoint
    audio: bool, children: [u8; 16], hub_ports: u8, hub_ss: bool, int_ring: Option<Ring>, int_dci: u8, int_addr: u8, int_changed: bool, int_errs: u8, int_failed: bool,
}

/// An endpoint opened through usbfs
struct UEp { addr: u8, dci: u8, iface: u8, ring: Ring, halted: bool, mps: u32 }

/// UEp.iface of an endpoint one of OpenBSD's drivers has opened
const BSD_IFACE: u8 = 0xFE;

/// A transfer of one of OpenBSD's drivers. `short`: bytes that arrived, once
/// a control request's data stage has ended early.
struct BsdXfer { uid: u32, slot: u8, dci: u8, cookie: usize, trbs: Vec<(u64, u32)>, len: u32, short: Option<u32> }

/// A usbfs request block in flight or completed
struct Urb {
    key: usize, uptr: u64, slot: u8, dci: u8, ty: u8, flags: u32,
    ubuf: u64, len: usize, pages: Vec<u64>, trbs: Vec<(u64, u32)>, first: (u64, u32),
    done: bool, status: i32, actual: usize, seq: u64,
}

/// Data that keeps coming in, for a driver of the kernel: every transfer goes
/// back to the ring when `sink` has seen what it brought (in the interrupt).
struct Stream { uid: u32, slot: u8, dci: u8, ep: u8, ring: Ring, iso: bool, burst: u32, mps: u32, size: usize,
    /// every how many transfers there is an interrupt
    every: usize,
    /// the buffer of each transfer, contiguous, and the pages they lie in
    bufs: Vec<u64>, pages: Vec<u64>,
    /// by position in the ring: transfer (0: none, else its number + 1) and bytes before this part
    at: Vec<(u16, u32)>,
    /// the transfers on the ring, oldest first
    order: VecDeque<u16>,
    side: Side }

/// Who takes what arrives (device, endpoint, the bytes), or gives what is to
/// be sent (fills in a transfer and returns its length).
#[derive(Clone, Copy)]
pub enum Side { In(fn(u32, u8, &[u8])), Out(fn(u32, u8, &mut [u8]) -> usize) }

/// How a stream is to run.
pub struct Way { pub ep: u8, pub iso: bool,
    /// bytes in a packet, packets more than one in a service interval (or a burst), bInterval
    pub mps: u32, pub burst: u8, pub int: u8,
    /// bytes in a transfer; transfers on their way; an interrupt every so many
    pub size: usize, pub count: usize, pub every: usize }

/// A bulk-only mass storage interface
#[allow(dead_code)]
struct Msc { id: u32, disk: Option<usize>, slot: u8, iface: u8, in_dci: u8, out_dci: u8, in_addr: u8, out_addr: u8, in_ring: Ring, out_ring: Ring, data: u64, cmd: u64, tag: u32, gone: bool, luns: u8, serial: String,
    /// The command that goes on by itself.
    job: Option<Job> }
/// A command that goes on without anybody holding the controller: its stages
/// follow each other as the controller reports them.
struct Job { stage: Stage, len: usize, since: u64, read: bool }
#[derive(Clone, Copy, PartialEq)]
enum Stage { Command, Data, Status, Done(bool) }

#[allow(dead_code)]
struct Hc {
    index: usize,
    devs: Vec<Dev>,
    mscs: Vec<Msc>,
    mmio: u64,
    op: u64,
    rt: u64,
    db: u64,
    csz: usize,
    max_ports: u8,
    dcbaa: u64,
    cmd: Ring,
    ev_phys: u64,
    ev_idx: usize,
    ev_cycle: u32,
    kbds: Vec<Keyboard>,
    port_dev: [u8; 256],
    pending_ports: Vec<u8>,
    later: Vec<Later>,
    /// our own ports: SuperSpeed, left alone after too many tries, the last failure
    usb3: [bool; 256], failed: [bool; 256], why: &'static str, whys: Vec<(u8, String)>,
    /// when every port is compared with what is known of it
    check_at: u64,
    /// pages of the device being set up, freed if that fails
    scratch: Vec<u64>,
    place: (u8, u8, u8),
    /// usbfs URBs, and the residual of the last control data stage
    urbs: Vec<Urb>, ctrl_resid: u32, urb_seq: u64,
    bsd: Vec<BsdXfer>,
    streams: Vec<Stream>,
    /// QEMU's controller: usb-net refuses a read while it has no frame and
    /// does not say when it has one, so waiting reads are asked for again
    /// at every tick (a doorbell changes nothing for a real controller)
    qemu: bool,
    pci: pci::PciDevice,
    /// pages the controller reads and writes for itself (scratchpads, event ring)
    own: Vec<u64>,
    /// asleep with the machine
    off: bool,
}
unsafe impl Send for Hc {}

/// A disk from before the suspend: found again by its serial number and its
/// size, or where it was if it has no number.
struct Kept { hc: usize, id: u32, disk: usize, serial: String, root: u8, route: u32, size: (u64, usize) }
static KEPT: Mutex<Vec<Kept>> = Mutex::new(Vec::new());

/// For OpenBSD's drivers: transfers that have ended (cookie, completion
/// code, bytes) and devices without a driver here (uid, speed; 0: gone).
static BSD_DONE: Mutex<VecDeque<(usize, u32, u32)>> = Mutex::new(VecDeque::new());
static BSD_DEVS: Mutex<VecDeque<(u32, u8)>> = Mutex::new(VecDeque::new());
/// devices to be found again (usb_needs_reattach)
static BSD_RESET: Mutex<Vec<u32>> = Mutex::new(Vec::new());
static BSD_NEWS: AtomicBool = AtomicBool::new(false);
static UID: AtomicU32 = AtomicU32::new(1);
/// completion code of a transfer whose device is gone
const CODE_GONE: u32 = 255;

extern "C" { fn freetnu_usb_intr(); }

/// Tell the C side what has happened, with no lock of ours held.
fn bsd_news() { if BSD_NEWS.swap(false, Ordering::AcqRel) { unsafe { freetnu_usb_intr() } } }

static HCS: Mutex<Vec<Hc>> = Mutex::new(Vec::new());

#[inline] fn r32(a: u64) -> u32 { unsafe { read_volatile(a as *const u32) } }
#[inline] fn w32(a: u64, v: u32) { unsafe { write_volatile(a as *mut u32, v) } }
#[inline] fn w64(a: u64, v: u64) { w32(a, v as u32); w32(a + 4, (v >> 32) as u32); }

fn wait(mut f: impl FnMut() -> bool, ms: u64) -> bool {
    let start = pit::uptime_us();
    while pit::uptime_us() - start < ms * 1000 { if f() { return true; } core::hint::spin_loop(); }
    false
}

/// Probe every xHCI controller. Returns the number of keyboards found.
pub fn init() -> usize {
    if crate::cmdline_arg("noxhci").is_some() { crate::klog!("xhci: disabled by 'noxhci'"); return 0; }
    let devs: Vec<pci::PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 0x0C && d.subclass == 0x03 && d.prog_if == 0x30).cloned().collect();
    let mut total = 0;
    // Every controller is started (a laptop has a second one for its Type-C
    // ports, often the first in the list). Within a budget the ports are
    // looked at now: a keyboard may be needed; the others follow after boot.
    let budget: u64 = crate::cmdline_arg("xhci_budget").and_then(|v| v.parse().ok()).unwrap_or(2500);
    let mut new = Vec::new();
    for d in devs {
        match unsafe { Hc::start(&d) } {
            Some(hc) => new.push((d, hc)),
            None => crate::klog!("xhci {:02x}:{:02x}.{}: initialization failed", d.bus, d.dev, d.func),
        }
    }
    // the ports have just been powered: what is plugged in shows after 100 ms
    if !new.is_empty() { crate::drivers::net::spin_ms(100); }
    let t1 = pit::uptime_ms();
    for (d, mut hc) in new {
        hc.index = HCS.lock().len();
        for p in 1..=hc.max_ports {
            if r32(hc.portsc(p)) & 1 == 0 { continue; }
            if pit::uptime_ms() - t1 > budget { hc.look_later(0, p, 0, 0); } else { hc.try_port(p, 0); }
        }
        if !hc.later.is_empty() { crate::klog!("xhci: {} port(s) are looked at again after boot", hc.later.len()); }
        total += hc.kbds.iter().filter(|k| !k.mouse).count();
        let (op, idx) = (hc.op, hc.index);
        HCS.lock().push(hc);
        // event ring interrupts: keys and transfers are handled at once
        if crate::drivers::irq::request_msi(&d, "xhci", irq, idx).is_some() { w32(op, r32(op) | 4); } // USBCMD.INTE
    }
    total
}

/// MSI: the event ring has new entries.
fn irq(i: usize) {
    {
        let Some(mut hcs) = HCS.try_lock() else { return };
        let Some(hc) = hcs.get_mut(i).filter(|h| !h.off) else { return };
        w32(hc.op + 4, 1 << 3);                      // USBSTS.EINT
        w32(hc.rt + 0x20, r32(hc.rt + 0x20) | 1);    // IMAN.IP (IE kept)
        hc.poll();
    }
    bsd_news();
}

/// Called from the timer interrupt.
pub fn poll() {
    if let Some(mut hcs) = HCS.try_lock() {
        for hc in hcs.iter_mut() {
            if hc.off { continue; }
            hc.poll();
            hc.service_later();
            hc.service_hid();
            hc.service_resets();
            if hc.qemu { for x in hc.bsd.iter().filter(|x| x.dci > 1 && x.dci & 1 == 1) { w32(hc.db + 4 * x.slot as u64, x.dci as u32); } }
        }
    }
    bsd_news();
}

// PORTSC: connected, enabled, reset, power; connection changed, every change;
// the warm reset of SuperSpeed ports; what a write must leave as it is
const CCS: u32 = 1; const PED: u32 = 2; const PR: u32 = 1 << 4; const PP: u32 = 1 << 9; const CSC: u32 = 1 << 17;
const CHANGES: u32 = 0x00FE_0000; const WPR: u32 = 1 << 31; const KEEP: u32 = 0x0E00_C3E0;

impl Hc {
    unsafe fn start(d: &pci::PciDevice) -> Option<Hc> {
        // awake, with the address the firmware gave it (D3 to D0 may lose it)
        let bars = [pci::read32(d.bus, d.dev, d.func, 0x10), pci::read32(d.bus, d.dev, d.func, 0x14)];
        if super::gpu::power_state(d).unwrap_or(0) != 0 {
            super::gpu::set_power(d, 0);
            crate::drivers::net::spin_ms(10);
            if pci::read32(d.bus, d.dev, d.func, 0x10) & !0xF != bars[0] & !0xF { for i in 0..2 { pci::write32(d.bus, d.dev, d.func, 0x10 + 4 * i as u8, bars[i]); } }
        }
        // Series 7 to 9 chipsets give their ports to the USB 2 controllers
        // until told otherwise: SuperSpeed on, then the USB 2 lines over here
        if d.vendor == 0x8086 && matches!(d.device, 0x1e31 | 0x8c31 | 0x9c31 | 0x8cb1 | 0x9cb1) {
            for (to, can) in [(0xD8, 0xDC), (0xD0, 0xD4)] { pci::write32(d.bus, d.dev, d.func, to, pci::read32(d.bus, d.dev, d.func, can)); }
        }
        // enable memory space + bus mastering
        let cmd = pci::read32(d.bus, d.dev, d.func, 0x04);
        pci::write32(d.bus, d.dev, d.func, 0x04, cmd | 0x6);
        let bar0 = pci::read32(d.bus, d.dev, d.func, 0x10);
        let mut base = (bar0 & !0xF) as u64;
        if bar0 & 0x6 == 0x4 { base |= (pci::read32(d.bus, d.dev, d.func, 0x14) as u64) << 32; }
        if base == 0 { return None; }
        map_phys(base, 0x10000, true);
        let mmio = phys_to_virt(base) as u64;
        let caplen = (r32(mmio) & 0xFF) as u64;
        let hcs1 = r32(mmio + 4);
        let hcs2 = r32(mmio + 8);
        let hcc1 = r32(mmio + 0x10);
        let max_slots = (hcs1 & 0xFF) as u8;
        let max_ports = (hcs1 >> 24) as u8;
        let csz = if hcc1 & 4 != 0 { 64 } else { 32 };
        let op = mmio + caplen;
        let rt = mmio + (r32(mmio + 0x18) & !0x1F) as u64;
        let db = mmio + (r32(mmio + 0x14) & !0x3) as u64;
        map_phys(base, (rt - mmio).max(db - mmio) + 0x1000, true);

        // BIOS -> OS handoff (USB Legacy Support capability)
        let mut xecp = ((hcc1 >> 16) & 0xFFFF) as u64 * 4;
        let mut usb3 = [false; 256];
        while xecp != 0 {
            let cap = mmio + xecp;
            let v = r32(cap);
            if v & 0xFF == 1 {
                w32(cap, v | (1 << 24));
                let ok = wait(|| r32(cap) & (1 << 16) == 0, 1000);
                w32(cap + 4, r32(cap + 4) & 0xFFFF_1FEE); // disable SMIs
                crate::klog!("xhci: BIOS handoff {}", if ok { "complete" } else { "timed out (forced)" });
            } else if v & 0xFF == 2 { // Supported Protocol: which ports are SuperSpeed
                let r = r32(cap + 8);
                for p in (r & 0xFF)..((r & 0xFF) + (r >> 8 & 0xFF)).min(256) { usb3[p as usize] = v >> 24 >= 3; }
            }
            let next = (v >> 8) & 0xFF;
            xecp = if next == 0 { 0 } else { xecp + next as u64 * 4 };
        }

        // stop + reset
        w32(op, r32(op) & !1);
        wait(|| r32(op + 4) & 1 != 0, 100);
        w32(op, r32(op) | 2);
        pit::udelay(1000); // Intel's may hang the machine when read sooner
        if !wait(|| r32(op) & 2 == 0 && r32(op + 4) & (1 << 11) == 0, 1000) { return None; }

        w32(op + 0x38, max_slots as u32);
        let mut own = Vec::new();
        let dcbaa = pmm::alloc_zeroed()?;
        own.push(dcbaa);
        let sp = (((hcs2 >> 21) & 0x1F) << 5) | ((hcs2 >> 27) & 0x1F);
        if sp > 0 {
            let arr = pmm::alloc_zeroed()?;
            own.push(arr);
            for i in 0..sp.min(512) as usize {
                let pg = pmm::alloc_zeroed()?;
                own.push(pg);
                *(phys_to_virt(arr) as *mut u64).add(i) = pg;
            }
            *(phys_to_virt(dcbaa) as *mut u64) = arr;
        }
        w64(op + 0x30, dcbaa);
        let cmd_ring = Ring::new()?;
        w64(op + 0x18, cmd_ring.phys | 1);

        // event ring (one segment) for interrupter 0
        let ev = pmm::alloc_contig(EV_TRBS / 256)?;
        let erst = pmm::alloc_zeroed()?;
        own.push(erst);
        own.push(cmd_ring.phys);
        for i in 0..EV_TRBS / 256 { own.push(ev + i as u64 * 4096); }
        let e = phys_to_virt(erst) as *mut u64;
        *e = ev;
        *(e.add(1)) = EV_TRBS as u64;
        let ir = rt + 0x20;
        w32(ir + 0x08, 1);
        w64(ir + 0x18, ev);
        w64(ir + 0x10, erst);
        w32(ir, r32(ir) | 2); // IE (we still poll)

        w32(op, r32(op) | 1); // run
        if !wait(|| r32(op + 4) & 1 == 0, 1000) { return None; }
        for p in 0..max_ports as u64 { let a = op + 0x400 + 0x10 * p; let v = r32(a); if v & PP == 0 { w32(a, v & KEEP | PP); } }
        crate::klog!("xhci {:02x}:{:02x}.{}: xHCI {}.{}, {} ports, {} slots, {}-byte contexts",
            d.bus, d.dev, d.func, r32(mmio) >> 24, (r32(mmio) >> 16) & 0xFF, max_ports, max_slots, csz);
        Some(Hc { index: 0, devs: Vec::new(), mscs: Vec::new(), mmio, op, rt, db, csz, max_ports, dcbaa, cmd: cmd_ring, ev_phys: ev, ev_idx: 0, ev_cycle: 1, kbds: Vec::new(), port_dev: [0; 256], pending_ports: Vec::new(), later: Vec::new(), usb3, failed: [false; 256], why: "", whys: Vec::new(), check_at: 0, scratch: Vec::new(), place: (d.bus, d.dev, d.func), urbs: Vec::new(), ctrl_resid: 0, urb_seq: 0, bsd: Vec::new(), streams: Vec::new(), qemu: d.vendor == 0x1b36 && d.device == 0x000d, pci: *d, own, off: false })
    }

    fn portsc(&self, p: u8) -> u64 { self.op + 0x400 + 0x10 * (p as u64 - 1) }

    fn next_event(&mut self) -> Option<Trb> {
        let p = phys_to_virt(self.ev_phys + (self.ev_idx * 16) as u64) as *const Trb;
        let t = unsafe { read_volatile(p) };
        if t[3] & 1 != self.ev_cycle { return None; }
        self.ev_idx += 1;
        if self.ev_idx == EV_TRBS { self.ev_idx = 0; self.ev_cycle ^= 1; }
        w64(self.rt + 0x20 + 0x18, (self.ev_phys + (self.ev_idx * 16) as u64) | 8);
        Some(t)
    }

    fn handle_async(&mut self, t: Trb) {
        let ty = (t[3] >> 10) & 0x3F;
        match ty {
            EV_TRANSFER => {
                let slot = (t[3] >> 24) as u8;
                let ep = ((t[3] >> 16) & 0x1F) as u8;
                if let Some(d) = self.devs.iter_mut().find(|d| d.slot == slot && d.int_dci == ep && d.kind == Kind::Hub) {
                    match t[2] >> 24 { 1 | 13 => { d.int_changed = true; d.int_errs = 0; } 26 | 27 => {} _ => { d.int_failed = true; d.int_errs = d.int_errs.saturating_add(1); } }
                    return;
                }
                if self.stream_event(slot, ep, t) || self.bsd_event(slot, ep, t) || self.urb_event(slot, ep, t) || self.job_event(slot, ep, t) { return; }
                if let Some(i) = self.kbds.iter().position(|k| k.slot == slot && k.dci == ep) {
                    let code = t[2] >> 24;
                    if matches!(code, 26 | 27) { return; } // stopped by us
                    if code != 1 && code != 13 {
                        // the endpoint is halted: service_hid() starts it again
                        let k = &mut self.kbds[i];
                        k.again = Some(pit::uptime_ms() + (5 << k.errs.min(6)));
                        k.errs = k.errs.saturating_add(1);
                        return;
                    }
                    self.kbds[i].errs = 0;
                    {
                        let rep: [u8; 8] = unsafe { read_volatile(phys_to_virt(self.kbds[i].buf_phys) as *const [u8; 8]) };
                        if !self.kbds[i].h.fields.is_empty() {
                            let k = &mut self.kbds[i];
                            let n = k.len - ((t[2] & 0xFF_FFFF) as usize).min(k.len);
                            let r = unsafe { core::slice::from_raw_parts(phys_to_virt(k.buf_phys) as *const u8, n) };
                            k.h.report(r);
                        } else if self.kbds[i].mouse {
                            let len = 8 - (t[2] & 0xFF_FFFF).min(8) as usize;
                            crate::drivers::input::mouse(rep[1] as i8 as i32, rep[2] as i8 as i32, if len >= 4 { rep[3] as i8 as i32 } else { 0 }, rep[0] & 7);
                        } else {
                            self.kbds[i].h.boot(rep);
                        }
                    }
                    let k = &mut self.kbds[i];
                    k.ring.push([k.buf_phys as u32, (k.buf_phys >> 32) as u32, k.len as u32, (TRB_NORMAL << 10) | (1 << 5)]);
                    w32(self.db + 4 * slot as u64, ep as u32);
                }
            }
            EV_PORT_CHANGE => {
                let port = (t[0] >> 24) as u8;
                self.pending_ports.push(port);
            }
            _ => {}
        }
    }

    fn poll(&mut self) {
        let mut n = 0;
        while let Some(t) = self.next_event() { self.handle_async(t); n += 1; if n > EV_TRBS { break; } }
        // hot-plug: (dis)connections reported by port status change events
        while let Some(p) = self.pending_ports.pop() { if p != 0 && p <= self.max_ports { self.port_changed(p); } }
        self.service_hubs();
        // software typematic repeat
        for k in self.kbds.iter_mut() { k.h.repeat(); }
    }

    /// Wait for a completion event of a specific TRB, dispatching others.
    fn wait_for(&mut self, trb_phys: u64, ty: u32, ms: u64) -> Option<Trb> {
        let start = pit::uptime_us();
        while pit::uptime_us() - start < ms * 1000 {
            if let Some(t) = self.next_event() {
                let ety = (t[3] >> 10) & 0x3F;
                let ptr = t[0] as u64 | (t[1] as u64) << 32;
                if ety == ty && ptr == trb_phys { return Some(t); }
                self.handle_async(t);
            }
        }
        None
    }

    fn command(&mut self, t: Trb) -> Option<Trb> {
        let at = self.cmd.push(t);
        w32(self.db, 0);
        let ev = self.wait_for(at, EV_CMD_COMPLETE, 150)?;
        if ev[2] >> 24 != 1 { crate::klog!("xhci: command {} failed (code {})", (t[3] >> 10) & 0x3F, ev[2] >> 24); return None; }
        Some(ev)
    }

    fn control(&mut self, slot: u8, ring: &mut Ring, req: [u8; 8], buf: u64, len: u16) -> bool {
        let rt = req[0];
        let lo = u32::from_le_bytes([req[0], req[1], req[2], req[3]]);
        let hi = u32::from_le_bytes([req[4], req[5], req[6], req[7]]);
        let input = rt & 0x80 != 0;
        let trt = if len == 0 { 0 } else if input { 3 } else { 2 };
        ring.push([lo, hi, 8, (TRB_SETUP << 10) | (1 << 6) | (trt << 16)]);
        self.ctrl_resid = 0;
        // (IN data: interrupt on short packet, for the length actually returned)
        let data_trb = if len > 0 { ring.push([buf as u32, (buf >> 32) as u32, len as u32, (TRB_DATA << 10) | if input { (1 << 16) | (1 << 2) } else { 0 }]) } else { 0 };
        let st = ring.push([0, 0, 0, (TRB_STATUS << 10) | (1 << 5) | if input && len > 0 { 0 } else { 1 << 16 }]);
        w32(self.db + 4 * slot as u64, 1);
        // Only the status stage interrupts on success; an error event for any
        // stage of this endpoint (a STALL halts EP0) ends the request early.
        let start = pit::uptime_us();
        while pit::uptime_us() - start < 300_000 {
            let Some(t) = self.next_event() else { continue };
            let ety = (t[3] >> 10) & 0x3F;
            if ety == EV_TRANSFER && (t[3] >> 24) as u8 == slot && (t[3] >> 16) & 0x1F == 1 {
                if self.bsd_event(slot, 1, t) { continue; }
                let c = t[2] >> 24;
                let ptr = t[0] as u64 | (t[1] as u64) << 32;
                if c == 1 || c == 13 {
                    if ptr == st { return true; }
                    if ptr == data_trb && c == 13 { self.ctrl_resid = t[2] & 0xFF_FFFF; }
                    continue;
                }
                self.reset_ep(slot, 1, ring);
                return false;
            }
            self.handle_async(t);
        }
        // no answer: the endpoint may be stuck; reset it so the next request can go through
        self.reset_ep(slot, 1, ring);
        false
    }

    /// Recover a halted endpoint: Reset Endpoint, then point its dequeue at
    /// the ring's enqueue position (the TRBs of the failed transfer are skipped)
    fn reset_ep(&mut self, slot: u8, dci: u8, ring: &Ring) {
        let _ = self.command([0, 0, 0, (TRB_RESET_EP << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]);
        let ptr = ring.phys + (ring.idx * 16) as u64 | ring.cycle as u64;
        let _ = self.command([ptr as u32, (ptr >> 32) as u32, 0, (TRB_SET_TR_DEQ << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]);
    }

    fn ctx(&self, base: u64, idx: usize) -> *mut u32 { phys_to_virt(base + (idx * self.csz) as u64) as *mut u32 }

    /// Look at a port in `ms` milliseconds.
    fn look_later(&mut self, hub: u8, port: u8, ms: u64, tries: u8) {
        self.later.retain(|l| (l.hub, l.port) != (hub, port));
        self.later.push(Later { hub, port, at: pit::uptime_ms() + ms, tries });
    }

    /// Something happened on one of our own ports (or it is just checked).
    fn port_changed(&mut self, p: u8) {
        let psc = self.portsc(p);
        let before = r32(psc);
        // A port with any change bit still set reports nothing new: all of
        // them go, and those that come while they are cleared.
        let mut sc = before;
        for _ in 0..4 { if sc & CHANGES == 0 { break; } w32(psc, sc & KEEP | sc & CHANGES); sc = r32(psc); }
        let (i, plugged) = (p as usize, before & CSC != 0);
        if self.port_dev[i] != 0 && (sc & CCS == 0 || plugged) {
            let slot = core::mem::take(&mut self.port_dev[i]);
            self.remove(slot);
            crate::klog!("usb: device on port {} disconnected", p);
        }
        if sc & CCS == 0 {
            self.later.retain(|l| (l.hub, l.port) != (0, p));
            self.failed[i] = false;
            // a SuperSpeed link that gave up (Inactive, Compliance) stays so until a warm reset
            if self.usb3[i] && matches!(sc >> 5 & 0xF, 6 | 10) { w32(psc, sc & KEEP | WPR); }
            return;
        }
        if plugged { self.failed[i] = false; }
        if self.port_dev[i] == 0 && !self.failed[i] && (plugged || !self.later.iter().any(|l| (l.hub, l.port) == (0, p))) { self.look_later(0, p, 100, 0); }
    }

    fn try_port(&mut self, p: u8, tries: u8) {
        let i = p as usize;
        if self.port_dev[i] != 0 || r32(self.portsc(p)) & CCS == 0 { return; }
        self.why = "";
        if self.probe_port(p, tries) { self.whys.retain(|w| w.0 != p); return; }
        if r32(self.portsc(p)) & CCS == 0 { return; } // pulled out meanwhile
        let sc = r32(self.portsc(p));
        self.whys.retain(|w| w.0 != p);
        self.whys.push((p, String::from(self.why)));
        if tries + 1 < TRIES { self.look_later(0, p, 200 << tries, tries + 1); }
        else { self.failed[i] = true; crate::klog!("usb: port {}: the device does not work after {} tries: {} (status {:08x})", p, TRIES, self.why, sc); }
    }

    /// Reset a port and set up the device on it.
    fn probe_port(&mut self, port: u8, tries: u8) -> bool {
        let psc = self.portsc(port);
        let sc = r32(psc);
        let link = sc >> 5 & 0xF;
        let ss = self.usb3[port as usize];
        // the third time: off and on again, as if it had been pulled out
        if tries == 3 {
            w32(psc, sc & KEEP & !PP);
            crate::drivers::net::spin_ms(150);
            w32(psc, r32(psc) & KEEP | PP);
            wait(|| r32(psc) & CCS != 0, 500);
            crate::drivers::net::spin_ms(100);
        }
        // USB 3 ports enable themselves; USB 2 ports need a reset
        if sc & PED == 0 || link != 0 || tries > 0 {
            let warm = ss && (tries > 0 || matches!(link, 6 | 10));
            w32(psc, r32(psc) & KEEP | if warm { WPR } else { PR });
            if !wait(|| { let v = r32(psc); v & (1 << 21) != 0 && v & PR == 0 }, 300) { self.why = "the port does not finish its reset"; }
            // recovery: 10 ms are the rule, not every device keeps to it
            crate::drivers::net::spin_ms(15 + 35 * tries.min(2) as u64);
        }
        let sc = r32(psc);
        w32(psc, sc & KEEP | sc & CHANGES);
        if sc & (CCS | PED) != CCS | PED { if self.why.is_empty() { self.why = "the port is not enabled after the reset"; } return false; }
        let speed = match sc >> 10 & 0xF { 0 => if ss { 4 } else { 1 }, v => v };
        match self.enumerate(port, 0, 0, speed, 0, 0, (0, 0)) { Some(slot) => { self.port_dev[port as usize] = slot; true } None => false }
    }

    /// One port per tick, so the system never stands still for long.
    fn service_later(&mut self) {
        let now = pit::uptime_ms();
        if now >= self.check_at {
            // an event may have been missed: compare the ports with what is known
            self.check_at = now + 1000;
            for p in 1..=self.max_ports {
                let sc = r32(self.portsc(p));
                let have = self.port_dev[p as usize] != 0;
                if sc & CSC != 0 || (sc & CCS != 0) != have && !(self.failed[p as usize] && sc & CCS != 0) { self.port_changed(p); }
            }
        }
        let Some(i) = self.later.iter().position(|l| l.at <= now) else { return };
        let l = self.later.swap_remove(i);
        if l.hub == 0 { self.try_port(l.port, l.tries); return; }
        let Some(i) = self.devs.iter().position(|d| d.slot == l.hub) else { return };
        let mut hub = self.devs.remove(i);
        self.hub_try(&mut hub, l.port, l.tries);
        let at = i.min(self.devs.len());
        self.devs.insert(at, hub);
    }

    /// A control request without data to a device that is set up.
    fn request(&mut self, slot: u8, req: [u8; 8]) -> bool { self.request_data(slot, req, 0, 0) }
    fn request_data(&mut self, slot: u8, req: [u8; 8], buf: u64, len: u16) -> bool {
        let Some(d) = self.devs.iter().position(|d| d.slot == slot) else { return false };
        let mut ep0 = core::mem::replace(&mut self.devs[d].ep0, Ring { phys: 0, virt: core::ptr::null_mut(), idx: 0, cycle: 0 });
        let ok = self.control(slot, &mut ep0, req, buf, len);
        if let Some(d) = self.devs.iter_mut().find(|d| d.slot == slot) { d.ep0 = ep0; }
        ok
    }

    /// Keyboards and pointers: start endpoints again that an error has
    /// stopped, and light the lamps.
    fn service_hid(&mut self) {
        let now = pit::uptime_ms();
        let lamps = crate::drivers::keyboard::lamps();
        for i in 0..self.kbds.len() {
            let Some(k) = self.kbds.get_mut(i) else { return };
            let (slot, dci, addr, errs) = (k.slot, k.dci, k.addr, k.errs);
            if k.again.is_some_and(|t| t <= now) {
                k.again = None;
                if errs >= 8 { k.errs = 0; self.restart(slot); return; }
                let ring = core::mem::replace(&mut k.ring, Ring { phys: 0, virt: core::ptr::null_mut(), idx: 0, cycle: 0 });
                self.reset_ep(slot, dci, &ring);
                self.request(slot, [0x02, 1, 0, 0, addr, 0, 0, 0]); // CLEAR_FEATURE(HALT): both sides start at DATA0
                let Some(k) = self.kbds.get_mut(i) else { return };
                k.ring = ring;
                k.ring.push([k.buf_phys as u32, (k.buf_phys >> 32) as u32, k.len as u32, (TRB_NORMAL << 10) | (1 << 5)]);
                w32(self.db + 4 * slot as u64, dci as u32);
                return;
            }
            if let Some((iface, shown)) = k.leds.filter(|l| l.1 != lamps) {
                let _ = shown;
                k.leds = Some((iface, lamps));
                let Some(buf) = self.devs.iter().find(|d| d.slot == slot).map(|d| d.buf) else { continue };
                unsafe { write_volatile(phys_to_virt(buf), lamps); }
                self.request_data(slot, [0x21, 9, 0, 2, iface, 0, 1, 0], buf, 1); // SET_REPORT(output)
                return;
            }
        }
    }

    /// Set a device up from the start: its port is reset.
    fn restart(&mut self, slot: u8) {
        let Some(d) = self.devs.iter().find(|d| d.slot == slot) else { return };
        let (root, parent, pport) = (d.root, d.parent, d.pport);
        crate::klog!("usb: device in slot {} is started again", slot);
        self.remove(slot);
        // (tries = 1: a reset even where the port is enabled)
        if parent == 0 { self.port_dev[root as usize] = 0; self.look_later(0, root, 0, 1); }
        else if let Some(h) = self.devs.iter_mut().find(|d| d.slot == parent) { h.children[pport as usize] = 0; self.look_later(parent, pport, 0, 1); }
    }

    /// Address a new device and set it up by class. `route`/`depth`: its
    /// place below hubs; `tt`: the high-speed hub (slot, port) translating
    /// for a low/full-speed device.
    fn enumerate(&mut self, root: u8, route: u32, depth: u8, speed: u32, parent: u8, pport: u8, tt: (u8, u8)) -> Option<u8> {
        let speed_name = match speed { 1 => "full", 2 => "low", 3 => "high", 4 => "super", _ => "super+" };
        self.why = "the controller has no slot for it";
        let ev = self.command([0, 0, 0, TRB_ENABLE_SLOT << 10])?;
        self.why = "";
        let slot = (ev[3] >> 24) as u8;
        self.scratch.clear();
        let r = self.setup_device(slot, root, route, depth, speed, parent, pport, tt);
        let place = if route == 0 { alloc::format!("{}", root) } else { alloc::format!("{}.{:x}", root, route) };
        match r {
            Some(kind) => { crate::klog!("usb 1-{}: new {}-speed USB device: {} (slot {})", place, speed_name, kind, slot); Some(slot) }
            None => {
                crate::klog!("usb 1-{}: {}-speed device: {}", place, speed_name, if self.why.is_empty() { "cannot be set up" } else { self.why });
                self.kbds.retain(|k| k.slot != slot);
                let off = self.command([0, 0, 0, (TRB_DISABLE_SLOT << 10) | ((slot as u32) << 24)]).is_some();
                unsafe { *(phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize) = 0; }
                let pages = core::mem::take(&mut self.scratch);
                if off { for p in pages { pmm::free(p); } }
                None
            }
        }
    }

    fn setup_device(&mut self, slot: u8, root: u8, route: u32, depth: u8, speed: u32, parent: u8, pport: u8, tt: (u8, u8)) -> Option<&'static str> {
        let out_ctx = pmm::alloc_zeroed()?;
        unsafe { *(phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize) = out_ctx; }
        let input = pmm::alloc_zeroed()?;
        let ep0 = Ring::new()?;
        self.scratch.extend([out_ctx, input, ep0.phys]);
        let mps: u32 = match speed { 2 => 8, 1 => 64, 3 => 64, _ => 512 };
        let slot_dw0 = route | (speed << 20) | (1 << 27);
        let slot_dw1 = (root as u32) << 16;
        let slot_dw2 = tt.0 as u32 | (tt.1 as u32) << 8;
        unsafe {
            *self.ctx(input, 0).add(1) = 0b11; // add slot + ep0
            let s = self.ctx(input, 1);
            *s = slot_dw0; *s.add(1) = slot_dw1; *s.add(2) = slot_dw2;
            let e = self.ctx(input, 2);
            *e.add(1) = (3 << 1) | (4 << 3) | (mps << 16);
            *e.add(2) = (ep0.phys as u32) | 1;
            *e.add(3) = (ep0.phys >> 32) as u32;
            *e.add(4) = 8;
        }
        self.why = "it does not take an address";
        self.command([input as u32, (input >> 32) as u32, 0, (TRB_ADDRESS_DEVICE << 10) | ((slot as u32) << 24)])?;
        crate::drivers::net::spin_ms(10); // it may take 2 ms to listen to its new address, some take more
        let buf = pmm::alloc_zeroed()?;
        self.scratch.push(buf);
        let bv = phys_to_virt(buf);
        let mut dev = Dev { uid: UID.fetch_add(1, Ordering::Relaxed), ep0_halted: false, slot, root, route, depth, speed, parent, pport, tt, ep0, input, buf, kind: Kind::Other, audio: false, children: [0; 16], hub_ports: 0, hub_ss: false, int_ring: None, int_dci: 0, int_addr: 0, int_changed: false, int_errs: 0, int_failed: false,
            desc: Vec::new(), cfg_val: 0, ueps: Vec::new(), max_dci: 1, claims: Vec::new() };
        // device descriptor (first 8 bytes) to learn the real EP0 max packet size
        self.why = "it does not answer";
        let mut ok = false;
        for i in 0..3 {
            if i > 0 { crate::drivers::net::spin_ms(20); }
            if self.control(slot, &mut dev.ep0, [0x80, 6, 0, 1, 0, 0, 8, 0], buf, 8) && unsafe { *bv.add(1) } == 1 { ok = true; break; }
        }
        if !ok { return None; }
        let real_mps = unsafe { *bv.add(7) } as u32;
        if speed <= 3 && real_mps != 0 && real_mps != mps {
            unsafe {
                core::ptr::write_bytes(phys_to_virt(input), 0, 4096);
                *self.ctx(input, 0).add(1) = 0b10;
                *self.ctx(input, 2).add(1) = (3 << 1) | (4 << 3) | (real_mps << 16);
            }
            self.command([input as u32, (input >> 32) as u32, 0, (TRB_EVALUATE_CTX << 10) | ((slot as u32) << 24)])?;
        }
        let mut dev_class = 0u8;
        let mut dev_proto = 0u8;
        // full device descriptor: identify WiFi adapters from the BSD tables
        if self.control(slot, &mut dev.ep0, [0x80, 6, 0, 1, 0, 0, 18, 0], buf, 18) {
            let (v, d) = unsafe { (u16::from_le_bytes([*bv.add(8), *bv.add(9)]), u16::from_le_bytes([*bv.add(10), *bv.add(11)])) };
            dev_class = unsafe { *bv.add(4) };
            dev_proto = unsafe { *bv.add(6) };
            dev.desc = unsafe { core::slice::from_raw_parts(bv, 18) }.to_vec();
            crate::drivers::wlan::usb_device(v, d, root);
        }
        // configuration descriptor (up to a page)
        self.why = "it does not give its configuration";
        if !self.control(slot, &mut dev.ep0, [0x80, 6, 0, 2, 0, 0, 9, 0], buf, 9) { return None; }
        let total = (unsafe { u16::from_le_bytes([*bv.add(2), *bv.add(3)]) } as usize).clamp(9, 4096);
        if !self.control(slot, &mut dev.ep0, [0x80, 6, 0, 2, 0, 0, (total & 0xFF) as u8, (total >> 8) as u8], buf, total as u16) { return None; }
        let cfg: Vec<u8> = unsafe { core::slice::from_raw_parts(bv, total) }.to_vec();
        let cfg_val = cfg[5];
        if dev.desc.len() == 18 { dev.desc.extend_from_slice(&cfg); }
        dev.cfg_val = cfg_val;
        // interfaces we drive: HID boot keyboard/mouse, hub, mass storage (bulk-only SCSI)
        #[derive(Clone, Copy, PartialEq)] enum Want { None, Kbd, Mouse, Hub, Msc }
        let mut want = Want::None;
        let mut in_sel = false; // parsing the endpoints of the chosen interface
        let mut iface = 0u8;
        let mut eps: Vec<(u8, u8, u32, u8, u8)> = Vec::new(); // (address, attributes, max packet, interval, burst)
        let mut hids: Vec<HidIf> = Vec::new();
        let mut in_hid = false;
        let mut i = 0;
        while i + 2 <= cfg.len() {
            let len = cfg[i] as usize;
            if len < 2 || i + len > cfg.len() { break; }
            // every HID interface of the device: receivers and gaming mice have several
            match cfg[i + 1] {
                4 if len >= 9 => {
                    in_hid = cfg[i + 5] == 3 && cfg[i + 3] == 0;
                    if in_hid { hids.push(HidIf { iface: cfg[i + 2], boot: cfg[i + 6] == 1, proto: cfg[i + 7], rlen: 0, ep: None, fields: Vec::new() }); }
                }
                0x21 if len >= 9 && in_hid && cfg[i + 6] == 0x22 => if let Some(h) = hids.last_mut() { h.rlen = u16::from_le_bytes([cfg[i + 7], cfg[i + 8]]); },
                5 if len >= 7 && in_hid && cfg[i + 2] & 0x80 != 0 && cfg[i + 3] & 3 == 3 => if let Some(h) = hids.last_mut() {
                    if h.ep.is_none() { h.ep = Some((cfg[i + 2], (u16::from_le_bytes([cfg[i + 4], cfg[i + 5]]) & 0x7FF) as u32, cfg[i + 6])); }
                },
                _ => {}
            }
            match cfg[i + 1] {
                4 if len >= 9 => {
                    let (c, sc, p) = (cfg[i + 5], cfg[i + 6], cfg[i + 7]);
                    let w = match (c, sc, p) {
                        (3, 1, 1) => Want::Kbd, (3, 1, 2) => Want::Mouse, (9, _, _) => Want::Hub,
                        (8, 6, 0x50) => Want::Msc, _ => Want::None,
                    };
                    // the first interface (alternate setting 0) we can drive wins; a hub device is only a hub
                    in_sel = want == Want::None && w != Want::None && cfg[i + 3] == 0 && (dev_class != 9 || w == Want::Hub);
                    if in_sel { want = w; iface = cfg[i + 2]; }
                }
                5 if len >= 7 && in_sel => {
                    eps.push((cfg[i + 2], cfg[i + 3] & 3, (u16::from_le_bytes([cfg[i + 4], cfg[i + 5]]) & 0x7FF) as u32, cfg[i + 6], 0));
                }
                0x30 if len >= 6 && in_sel => { if let Some(e) = eps.last_mut() { e.4 = cfg[i + 2]; } }
                _ => {}
            }
            i += len;
        }
        self.why = "it does not take its configuration";
        if !self.control(slot, &mut dev.ep0, [0x00, 9, cfg_val, 0, 0, 0, 0, 0], 0, 0) { return None; }
        self.why = "its endpoints cannot be opened";
        let audio = super::uaudio::is_audio(&cfg);
        // report descriptors: pointers of any kind, and the media keys beside a keyboard
        if matches!(want, Want::None | Want::Kbd | Want::Mouse) && dev_class != 9 {
            for h in hids.iter_mut().filter(|h| h.ep.is_some() && !(h.boot && h.proto == 1)) {
                let l = h.rlen.min(4096);
                if l == 0 || !self.control(slot, &mut dev.ep0, [0x81, 6, 0, 0x22, h.iface, 0, l as u8, (l >> 8) as u8], buf, l) { continue; }
                h.fields = touchpad::parse_descriptor(unsafe { core::slice::from_raw_parts(bv, l as usize) });
                h.fields.retain(|f| f.kind == touchpad::Kind::Input);
            }
            hids.retain(|h| h.ep.is_some() && (h.boot && matches!(h.proto, 1 | 2) || h.pointer() || h.media()));
            // (the buttons of a headset too)
            if hids.iter().any(|h| h.boot && matches!(h.proto, 1 | 2) || h.pointer() || audio && h.media()) {
                if want == Want::None { want = Want::Mouse; }
            } else { hids.clear(); }
        }
        let r = match want {
            Want::Kbd | Want::Mouse => {
                let mut conf = Vec::new();
                let mut new = Vec::new();
                let (mut kbd, mut ptr) = (false, false);
                for h in hids {
                    let Some((addr, mps, int)) = h.ep else { continue };
                    let is_kbd = h.boot && h.proto == 1;
                    let abs = h.pointer() && h.fields.iter().any(|f| (f.page, f.usage) == (1, 0x30) && !f.relative && f.top.0 != 0x0D);
                    // boot keyboards in the boot protocol; the rest say what their reports hold
                    if h.boot { self.control(slot, &mut dev.ep0, [0x21, 0x0B, !h.fields.is_empty() as u8, 0, h.iface, 0, 0, 0], 0, 0); } // SET_PROTOCOL
                    self.control(slot, &mut dev.ep0, [0x21, 0x0A, 0, 0, h.iface, 0, 0, 0], 0, 0); // SET_IDLE 0
                    let dci = ((addr & 0xF) * 2 + 1) as u32;
                    let ring = Ring::new()?;
                    conf.push((dci, 7, mps, int, 0, ring.phys));
                    dev.claims.push((h.iface, 0));
                    if is_kbd { kbd = true } else if h.fields.is_empty() || h.pointer() { ptr = true }
                    if abs { TABLET_NEW.store(true, Ordering::Release); }
                    let len = if h.fields.is_empty() { 8 } else { mps.clamp(8, 1024) as usize };
                    new.push(Keyboard { slot, dci: dci as u8, ring, buf_phys: pmm::alloc_zeroed()?, port: root, mouse: !is_kbd, len, h: Hid::new(h.fields), addr, again: None, errs: 0, leds: if is_kbd { Some((h.iface, 0xFF)) } else { None } });
                }
                self.configure(&dev, &conf, None)?;
                for mut k in new {
                    k.ring.push([k.buf_phys as u32, (k.buf_phys >> 32) as u32, k.len as u32, (TRB_NORMAL << 10) | (1 << 5)]);
                    w32(self.db + 4 * slot as u64, k.dci as u32);
                    self.kbds.push(k);
                }
                dev.kind = Kind::Hid;
                match (kbd, ptr) { (true, true) => "HID keyboard and pointer", (true, _) => "HID keyboard", (_, true) => "HID pointer", _ => "audio device with buttons" }
            }
            Want::Hub => {
                if depth >= 5 { return None; }
                self.setup_hub(&mut dev, dev_proto, &eps)?;
                "hub"
            }
            Want::Msc => {
                let &(in_addr, _, in_mps, _, in_burst) = eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 == 2)?;
                let &(out_addr, _, out_mps, _, out_burst) = eps.iter().find(|e| e.0 & 0x80 == 0 && e.1 == 2)?;
                let (in_dci, out_dci) = (((in_addr & 0xF) * 2 + 1) as u32, ((out_addr & 0xF) * 2) as u32);
                let (in_ring, out_ring) = (Ring::new()?, Ring::new()?);
                self.configure(&dev, &[(in_dci, 6, in_mps, 0, in_burst, in_ring.phys), (out_dci, 2, out_mps, 0, out_burst, out_ring.phys)], None)?;
                let data = pmm::alloc_contig(MSC_BUF / 4096)?;
                let cmd = pmm::alloc_zeroed()?;
                // serial number: string descriptor iSerialNumber, UTF-16 in US English
                let sn = dev.desc.get(16).copied().unwrap_or(0);
                let serial = if sn != 0 && self.control(slot, &mut dev.ep0, [0x80, 6, sn, 3, 0x09, 0x04, 255, 0], buf, 255) {
                    let d = unsafe { core::slice::from_raw_parts(bv, 255) };
                    let n = if d[1] == 3 { (d[0] as usize).clamp(2, 254) & !1 } else { 2 };
                    crate::drivers::block::ident(char::decode_utf16(d[2..n].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).filter_map(|c| c.ok()))
                } else { String::new() };
                // the highest LUN (stalls on single-LUN devices: then 0)
                let maxlun = if self.control(slot, &mut dev.ep0, [0xA1, 0xFE, 0, 0, iface, 0, 1, 0], buf, 1) { unsafe { *bv } } else { 0 };
                let id = MSC_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                self.mscs.push(Msc { id, disk: None, slot, iface, in_dci: in_dci as u8, out_dci: out_dci as u8, in_addr, out_addr, in_ring, out_ring, data, cmd, tag: 1, gone: false, luns: maxlun.min(7) + 1, serial, job: None });
                PENDING_MSC.lock().push((self.index, id));
                dev.claims.push((iface, 0));
                dev.kind = Kind::Msc;
                "mass storage"
            }
            Want::None if crate::drivers::uvc::is_camera(&cfg) => {
                for f in crate::drivers::uvc::interfaces(&cfg) { dev.claims.push((f, 0)); }
                dev.kind = Kind::Video;
                VIDEO.lock().push((dev.uid, self.index as u8 + 1, slot + 1, Some(dev.desc.clone())));
                "camera"
            }
            Want::None if audio => { dev.kind = Kind::Audio; "audio device" }
            Want::None => {
                // not ours: addressed and configured, and offered to OpenBSD's drivers
                BSD_DEVS.lock().push_back((dev.uid, speed as u8));
                BSD_NEWS.store(true, Ordering::Release);
                "no driver of its own"
            }
        };
        if audio {
            for f in super::uaudio::interfaces(&cfg) { dev.claims.push((f, 0)); }
            dev.audio = true;
            AUDIO.lock().push((dev.uid, self.index as u8 + 1, slot + 1, Some(dev.desc.clone())));
        }
        let mut names = [String::new(), String::new(), String::new()];
        for (k, n) in names.iter_mut().enumerate() { let id = dev.desc.get(14 + k).copied().unwrap_or(0); if id != 0 { match self.string(slot, &mut dev.ep0, id, buf) { Some(s) => *n = s, None => break } } }
        let mut ports = alloc::vec![dev.root];
        for k in 0..dev.depth { let p = ((dev.route >> (4 * k)) & 0xF) as u8; if p != 0 { ports.push(p); } }
        let info = super::usbsysfs::Info { bus: self.index as u8 + 1, num: slot + 1, pci: super::gfxsysfs::pci_dir(&self.pci), ports, speed: dev.speed, desc: dev.desc.clone(), names, hub_ports: dev.hub_ports, root_ports: self.max_ports.min(31) };
        USB_NODES.lock().push((info.bus, info.num, Some(alloc::boxed::Box::new(info))));
        self.devs.push(dev);
        self.why = "";
        Some(r)
    }

    /// Configure Endpoint: `eps` = (DCI, type, max packet, interval, burst, ring); `hub` = (ports, multi-TT, TT think time)
    fn configure(&mut self, dev: &Dev, eps: &[(u32, u32, u32, u8, u8, u64)], hub: Option<(u8, bool, u32)>) -> Option<()> {
        let input = dev.input;
        let max_dci = eps.iter().map(|e| e.0).max().unwrap_or(1);
        unsafe {
            core::ptr::write_bytes(phys_to_virt(input), 0, 4096);
            let mut add = 1u32;
            for e in eps { add |= 1 << e.0; }
            *self.ctx(input, 0).add(1) = add;
            let s = self.ctx(input, 1);
            let (hub_bit, mtt, nports, ttt) = match hub { Some((n, m, t)) => (1u32 << 26, (m as u32) << 25, (n as u32) << 24, t << 16), None => (0, 0, 0, 0) };
            *s = dev.route | (dev.speed << 20) | (max_dci << 27) | hub_bit | mtt;
            *s.add(1) = (dev.root as u32) << 16 | nports;
            *s.add(2) = dev.tt.0 as u32 | (dev.tt.1 as u32) << 8 | ttt;
            for &(dci, ty, mps, int, burst, ring) in eps {
                let interval: u32 = if ty & 3 != 3 { 0 } else if dev.speed >= 3 { (int.clamp(1, 16) - 1) as u32 } else {
                    let frames = int.max(1) as u32 * 8; let mut l = 0; while (1u32 << (l + 1)) <= frames { l += 1; } l.clamp(3, 10)
                };
                let e = self.ctx(input, dci as usize + 1);
                *e = interval << 16;
                *e.add(1) = (3 << 1) | (ty << 3) | ((burst as u32) << 8) | (mps << 16);
                *e.add(2) = (ring as u32) | 1;
                *e.add(3) = (ring >> 32) as u32;
                *e.add(4) = if ty & 3 == 3 { mps | ((mps * (burst as u32 + 1)) << 16) } else { 3072 };
            }
        }
        self.command([input as u32, (input >> 32) as u32, 0, (TRB_CONFIGURE_EP << 10) | ((dev.slot as u32) << 24)])?;
        Some(())
    }

    // ------------------------------------------------------------ hubs

    fn setup_hub(&mut self, dev: &mut Dev, proto: u8, eps: &[(u8, u8, u32, u8, u8)]) -> Option<()> {
        let ss = dev.speed >= 4;
        let bv = phys_to_virt(dev.buf);
        let slot = dev.slot;
        // hub descriptor: USB 2 (0x29) or SuperSpeed (0x2A)
        let dt: u8 = if ss { 0x2A } else { 0x29 };
        if !self.control(slot, &mut dev.ep0, [0xA0, 6, 0, dt, 0, 0, 12, 0], dev.buf, 12) { return None; }
        let (ports, chars, pwr) = unsafe { (*bv.add(2), u16::from_le_bytes([*bv.add(3), *bv.add(4)]), *bv.add(5)) };
        let ports = ports.min(15);
        let &(ep_addr, _, ep_mps, ep_int, _) = eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 == 3)?;
        let dci = ((ep_addr & 0xF) * 2 + 1) as u32;
        let ring = Ring::new()?;
        // (A hub with a translator for each port, protocol 2, uses one for all of
        // them until its alternate setting is chosen: one is enough here.)
        let _ = proto;
        let ttt = if ss { 0 } else { ((chars >> 5) & 3) as u32 };
        self.configure(dev, &[(dci, 7, ep_mps, ep_int, 0, ring.phys)], Some((ports, false, ttt)))?;
        if ss { self.control(slot, &mut dev.ep0, [0x20, 12, dev.depth, 0, 0, 0, 0, 0], 0, 0); } // SET_HUB_DEPTH
        for p in 1..=ports { self.control(slot, &mut dev.ep0, [0x23, 3, 8, 0, p, 0, 0, 0], 0, 0); } // PORT_POWER
        crate::drivers::net::spin_ms((pwr as u64 * 2).clamp(20, 510) + 100); // and the 100 ms a connection has to hold
        dev.kind = Kind::Hub;
        dev.hub_ports = ports;
        dev.hub_ss = ss;
        dev.int_dci = dci as u8;
        dev.int_addr = ep_addr;
        dev.int_ring = Some(ring);
        // every port once now (devices present at plug-in), then on status-change interrupts
        for p in 1..=ports { if self.hub_port(dev, p) { self.hub_try(dev, p, 0); } }
        self.arm_hub(dev);
        Some(())
    }

    fn arm_hub(&mut self, dev: &mut Dev) {
        let buf = dev.buf + 2048;
        if let Some(r) = dev.int_ring.as_mut() {
            r.push([buf as u32, (buf >> 32) as u32, 4, (TRB_NORMAL << 10) | (1 << 5) | (1 << 2)]);
            w32(self.db + 4 * dev.slot as u64, dev.int_dci as u32);
        }
    }

    /// Port `p` of a hub changed (or is looked at for the first time). Is
    /// there a device that is not known yet?
    fn hub_port(&mut self, dev: &mut Dev, p: u8) -> bool {
        let slot = dev.slot;
        let bv = phys_to_virt(dev.buf);
        if !self.control(slot, &mut dev.ep0, [0xA3, 0, 0, 0, p, 0, 4, 0], dev.buf, 4) { crate::klog!("usb: hub {} port {}: GET_STATUS failed", slot, p); return false; }
        let (st, ch) = unsafe { (u16::from_le_bytes([*bv, *bv.add(1)]), u16::from_le_bytes([*bv.add(2), *bv.add(3)])) };
        // acknowledge the changes
        let feats: &[(u32, u8)] = if dev.hub_ss { &[(0, 16), (3, 19), (4, 20), (5, 29), (6, 25), (7, 26)] } else { &[(0, 16), (1, 17), (2, 18), (3, 19), (4, 20)] };
        for &(bit, feat) in feats {
            if ch & (1 << bit) != 0 { self.control(slot, &mut dev.ep0, [0x23, 1, feat, 0, p, 0, 0, 0], 0, 0); }
        }
        let connected = st & 1 != 0;
        let child = dev.children[p as usize];
        if child != 0 && (!connected || ch & 1 != 0) {
            self.remove(child);
            dev.children[p as usize] = 0;
            crate::klog!("usb: device on hub {} port {} disconnected", slot, p);
        }
        if !connected { self.later.retain(|l| (l.hub, l.port) != (slot, p)); }
        connected && dev.children[p as usize] == 0
    }

    /// Set up the device on a hub's port, or see to it that this is tried again.
    fn hub_try(&mut self, dev: &mut Dev, p: u8, tries: u8) {
        if dev.children[p as usize] != 0 || !self.hub_port(dev, p) { return; }
        self.why = "";
        if self.hub_probe(dev, p, tries) { return; }
        if tries + 1 < TRIES { self.look_later(dev.slot, p, 200 << tries, tries + 1); }
        else { crate::klog!("usb: hub {} port {}: the device does not work after {} tries: {}", dev.slot, p, TRIES, self.why); }
    }

    fn hub_probe(&mut self, dev: &mut Dev, p: u8, tries: u8) -> bool {
        let slot = dev.slot;
        let bv = phys_to_virt(dev.buf);
        // reset the port (a warm reset for a SuperSpeed one that failed), then
        // it is enabled with the device's speed
        self.control(slot, &mut dev.ep0, [0x23, 3, if dev.hub_ss && tries > 0 { 28 } else { 4 }, 0, p, 0, 0, 0], 0, 0);
        let mut st = 0u16;
        for _ in 0..50 {
            pit::udelay(10_000);
            if !self.control(slot, &mut dev.ep0, [0xA3, 0, 0, 0, p, 0, 4, 0], dev.buf, 4) { self.why = "the hub does not answer"; return false; }
            st = unsafe { u16::from_le_bytes([*bv, *bv.add(1)]) };
            let ch = unsafe { u16::from_le_bytes([*bv.add(2), *bv.add(3)]) };
            if st & (1 << 4) == 0 && (ch & (1 << 4) != 0 || st & 2 != 0) { break; }
        }
        let feats: &[u8] = if dev.hub_ss { &[20, 16, 29, 25] } else { &[20, 16, 17] };
        for &feat in feats { self.control(slot, &mut dev.ep0, [0x23, 1, feat, 0, p, 0, 0, 0], 0, 0); }
        if st & 2 == 0 { crate::klog!("usb: hub {} port {}: not enabled after reset (status {:04x})", slot, p, st); self.why = "the port is not enabled after the reset"; return false; }
        crate::drivers::net::spin_ms(15 + 35 * tries.min(2) as u64); // reset recovery
        let speed = if dev.hub_ss { 4 } else if st & (1 << 9) != 0 { 2 } else if st & (1 << 10) != 0 { 3 } else { 1 };
        // a low/full-speed device behind a high-speed hub talks through the hub's TT
        let tt = if speed <= 2 && dev.speed == 3 { (slot, p) } else { dev.tt };
        let route = dev.route | ((p.min(15) as u32) << (4 * dev.depth as u32));
        match self.enumerate(dev.root, route, dev.depth + 1, speed, slot, p, tt) { Some(s) => { dev.children[p as usize] = s; true } None => false }
    }

    /// String descriptor `id`, in US English.
    fn string(&mut self, slot: u8, ep0: &mut Ring, id: u8, buf: u64) -> Option<String> {
        if !self.control(slot, ep0, [0x80, 6, id, 3, 0x09, 0x04, 255, 0], buf, 255) { return None; }
        let d = unsafe { core::slice::from_raw_parts(phys_to_virt(buf) as *const u8, 255) };
        let n = if d[1] == 3 { (d[0] as usize).clamp(2, 254) & !1 } else { 2 };
        let s: String = char::decode_utf16(d[2..n].chunks(2).map(|c| u16::from_le_bytes([c[0], c[1]]))).filter_map(|c| c.ok()).filter(|c| !c.is_control()).collect();
        Some(String::from(s.trim()))
    }

    /// A device went away: its children too, then its slot
    fn remove(&mut self, slot: u8) {
        let Some(i) = self.devs.iter().position(|d| d.slot == slot) else { return };
        let d = self.devs.remove(i);
        for &c in d.children.iter() { if c != 0 { self.remove(c); } }
        if let Some(mut n) = USB_NODES.try_lock() { n.push((self.index as u8 + 1, slot + 1, None)); }
        for e in d.ueps.iter() { pmm::free(e.ring.phys); }
        while let Some(k) = self.streams.iter().position(|x| x.slot == slot) { self.stream_free(k); }
        if d.audio { AUDIO.lock().push((d.uid, self.index as u8 + 1, slot + 1, None)); }
        if d.kind == Kind::Video { VIDEO.lock().push((d.uid, self.index as u8 + 1, slot + 1, None)); }
        // URBs of the device end with ENODEV (their buffers are freed when reaped)
        for u in self.urbs.iter_mut().filter(|u| u.slot == slot && !u.done) { u.done = true; u.status = -19; u.actual = 0; }
        for x in self.bsd.extract_if(.., |x| x.uid == d.uid) { BSD_DONE.lock().push_back((x.cookie, CODE_GONE, 0)); }
        if d.kind == Kind::Other { BSD_DEVS.lock().push_back((d.uid, 0)); }
        BSD_NEWS.store(true, Ordering::Release);
        // unplugged with keys down: they go up
        for k in self.kbds.iter_mut().filter(|k| k.slot == slot) {
            k.h.release();
        }
        let mut pages: Vec<u64> = self.kbds.iter().filter(|k| k.slot == slot).map(|k| k.ring.phys).collect();
        self.kbds.retain(|k| k.slot != slot);
        for m in self.mscs.iter_mut().filter(|m| m.slot == slot && !m.gone) {
            m.gone = true;
            if let Some(d) = m.disk { if let Some(mut g) = GONE_DISKS.try_lock() { g.push(d); } }
        }
        for m in self.mscs.iter().filter(|m| m.gone) {
            pages.extend([m.in_ring.phys, m.out_ring.phys, m.cmd]);
            pages.extend((0..MSC_BUF / 4096).map(|i| m.data + i as u64 * 4096));
        }
        self.mscs.retain(|m| !m.gone);
        self.later.retain(|l| l.hub != slot);
        let off = self.command([0, 0, 0, (TRB_DISABLE_SLOT << 10) | ((slot as u32) << 24)]).is_some();
        let ctx = unsafe { let p = (phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize); core::mem::replace(&mut *p, 0) };
        pmm::free(d.buf);
        if off { for p in [ctx, d.input, d.ep0.phys].into_iter().chain(pages) { if p != 0 { pmm::free(p); } } }
    }

    /// Hubs whose status-change endpoint fired: look at their ports
    fn service_hubs(&mut self) {
        let mut i = 0;
        while i < self.devs.len() {
            if !self.devs[i].int_changed && !self.devs[i].int_failed { i += 1; continue; }
            let mut dev = self.devs.remove(i);
            let failed = core::mem::take(&mut dev.int_failed);
            dev.int_changed = false;
            // after an error: every port, for what was not reported
            let bits = if failed { !0 } else { unsafe { u32::from_le_bytes(*(phys_to_virt(dev.buf + 2048) as *const [u8; 4])) } };
            if failed && dev.int_errs < 8 {
                if let Some(r) = dev.int_ring.take() { self.reset_ep(dev.slot, dev.int_dci, &r); dev.int_ring = Some(r); }
                let (slot, addr) = (dev.slot, dev.int_addr);
                self.control(slot, &mut dev.ep0, [0x02, 1, 0, 0, addr, 0, 0, 0], 0, 0);
            }
            // (a new connection has to hold for 100 ms: hub_try() comes back for it)
            if dev.int_errs < 8 { for p in 1..=dev.hub_ports { if bits & (1 << p) != 0 && self.hub_port(&mut dev, p) { self.look_later(dev.slot, p, 100, 0); } } }
            if dev.int_errs < 8 { self.arm_hub(&mut dev); } else if dev.int_errs == 8 { crate::klog!("usb: hub {} does not answer any more", dev.slot); }
            // hub_port may have removed or added devices: put it back where it was
            let at = i.min(self.devs.len());
            self.devs.insert(at, dev);
            i += 1;
        }
    }

    // ------------------------------------------------------------ mass storage (bulk-only transport)

    /// Wait for the transfer event of an endpoint (other events are handled meanwhile)
    fn wait_ep(&mut self, slot: u8, dci: u8, ms: u64) -> Option<(u32, u32)> {
        let start = pit::uptime_us();
        while pit::uptime_us() - start < ms * 1000 {
            if let Some(t) = self.next_event() {
                let ty = (t[3] >> 10) & 0x3F;
                if ty == EV_TRANSFER && (t[3] >> 24) as u8 == slot && ((t[3] >> 16) & 0x1F) as u8 == dci {
                    return Some((t[2] >> 24, t[2] & 0xFF_FFFF));
                }
                self.handle_async(t);
            }
        }
        None
    }

    /// Clear a halted bulk endpoint: Reset Endpoint, a fresh dequeue pointer, CLEAR_FEATURE(HALT)
    fn unstall(&mut self, mi: usize, dci: u8) {
        let slot = self.mscs[mi].slot;
        let _ = self.command([0, 0, 0, (TRB_RESET_EP << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]);
        let (ptr, addr) = {
            let m = &self.mscs[mi];
            let r = if dci == m.in_dci { &m.in_ring } else { &m.out_ring };
            (r.phys + (r.idx * 16) as u64 | r.cycle as u64, if dci == m.in_dci { m.in_addr } else { m.out_addr })
        };
        let _ = self.command([ptr as u32, (ptr >> 32) as u32, 0, (TRB_SET_TR_DEQ << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]);
        // (control() recovers EP0 itself if CLEAR_FEATURE is refused)
        self.request(slot, [0x02, 1, 0, 0, addr, 0, 0, 0]);
    }

    /// Queue `len` bytes of the data buffer on an endpoint, one TRB per page,
    /// and wait for the end.
    fn bulk(&mut self, mi: usize, input: bool, phys: u64, len: usize) -> Option<(u32, u32)> {
        let (slot, dci) = self.send(mi, input, phys, len);
        self.wait_ep(slot, dci, 10_000)
    }
    fn send(&mut self, mi: usize, input: bool, phys: u64, len: usize) -> (u8, u8) {
        let m = &mut self.mscs[mi];
        let (slot, dci) = (m.slot, if input { m.in_dci } else { m.out_dci });
        let ring = if input { &mut m.in_ring } else { &mut m.out_ring };
        let mut off = 0;
        while off < len {
            let n = (4096 - ((phys + off as u64) & 0xFFF) as usize).min(len - off);
            let last = off + n >= len;
            let a = phys + off as u64;
            // chain, interrupt on short packet; interrupt on completion at the end
            let flags = (TRB_NORMAL << 10) | (1 << 2) | if last { 1 << 5 } else { 1 << 4 };
            ring.push([a as u32, (a >> 32) as u32, n as u32, flags]);
            off += n;
        }
        w32(self.db + 4 * slot as u64, dci as u32);
        (slot, dci)
    }

    /// Begin a command that moves `len` bytes of the buffer, or none.
    fn begin(&mut self, mi: usize, lun: u8, cdb: &[u8], read: bool, len: usize) {
        self.wrap(mi, lun, cdb, read, len);
        self.mscs[mi].job = Some(Job { stage: Stage::Command, len, since: pit::uptime_us(), read });
        self.send(mi, false, self.mscs[mi].cmd, 31);
    }
    fn job_event(&mut self, slot: u8, dci: u8, t: Trb) -> bool {
        let Some(mi) = self.mscs.iter().position(|m| m.slot == slot && (m.in_dci == dci || m.out_dci == dci) && m.job.is_some()) else { return false };
        let m = &self.mscs[mi];
        let j = m.job.as_ref().unwrap();
        let (code, stage, len, read, cmd, data, input) = (t[2] >> 24, j.stage, j.len, j.read, m.cmd, m.data, m.in_dci == dci);
        let next = match stage {
            Stage::Command if code == 1 && !input && len > 0 => { self.send(mi, read, data, len); Stage::Data }
            Stage::Command | Stage::Data if code == 1 && input == (read && stage == Stage::Data) => { self.send(mi, true, cmd + 64, 13); Stage::Status }
            Stage::Status if matches!(code, 1 | 13) && input => Stage::Done(self.answer(mi)),
            Stage::Done(ok) => Stage::Done(ok),
            _ => Stage::Done(false),
        };
        self.mscs[mi].job.as_mut().unwrap().stage = next;
        true
    }
    /// Take the event that is next, if it is one of this device's job.
    fn own_event(&mut self, mi: usize) -> bool {
        let t = unsafe { read_volatile(phys_to_virt(self.ev_phys + (self.ev_idx * 16) as u64) as *const Trb) };
        let (m, dci) = (&self.mscs[mi], (t[3] >> 16 & 0x1F) as u8);
        if t[3] & 1 != self.ev_cycle || (t[3] >> 10) & 0x3F != EV_TRANSFER || (t[3] >> 24) as u8 != m.slot || dci != m.in_dci && dci != m.out_dci { return false; }
        self.next_event().is_some_and(|t| self.job_event((t[3] >> 24) as u8, dci, t))
    }
    /// The status the device sent: is it for our command, and good?
    fn answer(&self, mi: usize) -> bool {
        let csw = unsafe { core::slice::from_raw_parts(phys_to_virt(self.mscs[mi].cmd + 64), 13) };
        let n = |k: usize| u32::from_le_bytes([csw[k], csw[k + 1], csw[k + 2], csw[k + 3]]);
        n(0) == 0x5342_5355 && n(4) == self.mscs[mi].tag.wrapping_sub(1) && csw[12] == 0
    }
    /// The command block for the device.
    fn wrap(&mut self, mi: usize, lun: u8, cdb: &[u8], input: bool, len: usize) {
        let (cmd, tag) = (self.mscs[mi].cmd, self.mscs[mi].tag);
        self.mscs[mi].tag = tag.wrapping_add(1);
        unsafe {
            let c = phys_to_virt(cmd);
            core::ptr::write_bytes(c, 0, 96);
            core::ptr::copy_nonoverlapping(0x4342_5355u32.to_le_bytes().as_ptr(), c, 4);
            core::ptr::copy_nonoverlapping(tag.to_le_bytes().as_ptr(), c.add(4), 4);
            core::ptr::copy_nonoverlapping((len as u32).to_le_bytes().as_ptr(), c.add(8), 4);
            *c.add(12) = if input { 0x80 } else { 0 };
            *c.add(13) = lun;
            *c.add(14) = cdb.len() as u8;
            core::ptr::copy_nonoverlapping(cdb.as_ptr(), c.add(15), cdb.len().min(16));
        }
    }

    /// One SCSI command: CBW, data, CSW. Returns the bytes moved.
    fn scsi(&mut self, mi: usize, lun: u8, cdb: &[u8], input: bool, len: usize) -> Result<usize, ()> {
        if self.mscs[mi].gone { return Err(()); }
        let (cmd, data) = (self.mscs[mi].cmd, self.mscs[mi].data);
        self.wrap(mi, lun, cdb, input, len);
        let (code, _) = self.bulk(mi, false, cmd, 31).ok_or(())?;
        if code == 6 { self.unstall(mi, self.mscs[mi].out_dci); return Err(()); }
        if code != 1 { return Err(()); }
        let mut moved = 0;
        if len > 0 {
            let (code, residual) = self.bulk(mi, input, data, len).ok_or(())?;
            match code {
                1 => moved = len,
                13 => moved = len - (residual as usize).min(len),
                6 => { let d = if input { self.mscs[mi].in_dci } else { self.mscs[mi].out_dci }; self.unstall(mi, d); }
                _ => return Err(()),
            }
        }
        // status; a stalled first try is retried once after clearing the halt
        let in_dci = self.mscs[mi].in_dci;
        let mut st = self.bulk(mi, true, cmd + 64, 13).ok_or(())?;
        if st.0 == 6 { self.unstall(mi, in_dci); st = self.bulk(mi, true, cmd + 64, 13).ok_or(())?; }
        if st.0 != 1 && st.0 != 13 { return Err(()); }
        if self.answer(mi) { Ok(moved) } else { Err(()) }
    }
}

// ------------------------------------------------------------ USB disks

const MSC_BUF: usize = 64 * 1024;

/// Mass storage devices found by the controller (in interrupt context),
/// brought up later from process context: SCSI setup and block registration.
static PENDING_MSC: Mutex<Vec<(usize, u32)>> = Mutex::new(Vec::new());
static MSC_ID: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(1);
/// USB disks unplugged (block layer disk indices), handled in process context
static GONE_DISKS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Run from syscall context: register new USB disks.
pub fn service() { disks(true); }

/// The system starts from a disk that is not there yet: USB disks take
/// seconds to appear. They are not mounted anywhere before the root is.
pub fn wait_for_root(spec: &str) -> Option<usize> {
    let t = pit::uptime_ms();
    let mut said = false;
    loop {
        if let Some(b) = crate::drivers::block::find(spec) {
            LATE.lock().retain(|d| !crate::drivers::block::volumes_of(*d).contains(&b));
            return Some(b);
        }
        if HCS.lock().is_empty() || pit::uptime_ms() - t > 15_000 { return None; }
        if !said { crate::klog!("usb: waiting for the disk with the root filesystem"); said = true; }
        poll();
        disks(false);
        drop_wait(20);
    }
}
/// Disks found while waiting, still to be mounted
static LATE: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn disks(mount: bool) {
    if mount && !LATE.lock().is_empty() {
        let late = core::mem::take(&mut *LATE.lock());
        if crate::cmdline_arg("noautomount").is_none() { for d in late { for b in crate::drivers::block::volumes_of(d) { crate::fs::volume::automount(b); } } }
    }
    let gone = GONE_DISKS.try_lock().map(|mut p| core::mem::take(&mut *p)).unwrap_or_default();
    for d in gone {
        crate::fs::volume::device_gone(&crate::drivers::block::blocks_of(d));
        crate::drivers::block::remove_disk(d);
    }
    let Some(pending) = PENDING_MSC.try_lock().map(|mut p| core::mem::take(&mut *p)) else { return };
    for (hc, id) in pending {
        let mut info = None;
        {
            let mut hcs = HCS.lock();
            let Some(h) = hcs.get_mut(hc) else { continue };
            let Some(mi) = h.mscs.iter().position(|m| m.id == id && !m.gone) else { continue };
            // the first LUN that answers with a medium
            for lun in 0..h.mscs[mi].luns {
                let mut model = String::new();
                if h.scsi(mi, lun, &[0x12, 0, 0, 0, 36, 0], true, 36).is_ok() {
                    let d = unsafe { core::slice::from_raw_parts(phys_to_virt(h.mscs[mi].data), 36) };
                    if d[0] & 0x1F != 0 && d[0] & 0x1F != 0x0E { continue; } // not a direct-access device
                    model = alloc::format!("{} {}", core::str::from_utf8(&d[8..16]).unwrap_or("").trim(), core::str::from_utf8(&d[16..32]).unwrap_or("").trim());
                }
                // spin up: TEST UNIT READY (with REQUEST SENSE) for up to 5 s
                let mut ready = false;
                for _ in 0..50 {
                    if h.scsi(mi, lun, &[0, 0, 0, 0, 0, 0], true, 0).is_ok() { ready = true; break; }
                    let _ = h.scsi(mi, lun, &[0x03, 0, 0, 0, 18, 0], true, 18);
                    drop_wait(100);
                }
                if !ready { continue; }
                if h.scsi(mi, lun, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], true, 8).is_err() { continue; }
                let d = unsafe { core::slice::from_raw_parts(phys_to_virt(h.mscs[mi].data), 32) };
                let (mut last, mut bs) = (u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as u64, u32::from_be_bytes([d[4], d[5], d[6], d[7]]));
                let mut big = false;
                if last == 0xFFFF_FFFF {
                    // more than 2 TiB: READ CAPACITY (16)
                    let cdb = [0x9E, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0];
                    if h.scsi(mi, lun, &cdb, true, 32).is_err() { continue; }
                    let d = unsafe { core::slice::from_raw_parts(phys_to_virt(h.mscs[mi].data), 32) };
                    last = u64::from_be_bytes(d[0..8].try_into().unwrap());
                    bs = u32::from_be_bytes([d[8], d[9], d[10], d[11]]);
                    big = true;
                }
                if bs == 0 || bs > 4096 || last == 0 { continue; }
                info = Some((lun, last + 1, bs as usize, model, h.mscs[mi].serial.clone(), big));
                break;
            }
        }
        match info {
            Some((lun, sectors, bs, model, serial, big)) => {
                crate::drivers::block::register(Box::new(UsbDisk { hc, id, lun, sectors, bs, model, serial, big, going: None, failed: false, no_cache: false }), false);
                let n = crate::drivers::block::disks().len();
                crate::drivers::block::scan_partitions(n - 1);
                if let Some(h) = HCS.lock().get_mut(hc) { if let Some(m) = h.mscs.iter_mut().find(|m| m.id == id && !m.gone) { m.disk = Some(n - 1); } }
                // still there? (it may have been pulled while we were busy)
                let present = HCS.lock().get(hc).map_or(false, |h| h.mscs.iter().any(|m| m.id == id && !m.gone));
                if !present { crate::drivers::block::remove_disk(n - 1); continue; }
                if !mount { LATE.lock().push(n - 1); }
                else if crate::cmdline_arg("noautomount").is_none() {
                    for b in crate::drivers::block::volumes_of(n - 1) { crate::fs::volume::automount(b); }
                }
            }
            None => crate::klog!("usb: mass storage device {}: no medium or not a disk", id),
        }
    }
}

fn drop_wait(ms: u64) { let t = pit::uptime_us(); while pit::uptime_us() - t < ms * 1000 { core::hint::spin_loop(); } }

struct UsbDisk { hc: usize, id: u32, lun: u8, sectors: u64, bs: usize, model: String, serial: String, big: bool,
    /// What `Msc::job` does: a write (block, bytes), or a flush of no bytes.
    going: Option<(u64, usize)>, failed: bool,
    /// It does not know SYNCHRONIZE CACHE: there is nothing to empty.
    no_cache: bool }

impl UsbDisk {
    fn cdb(&self, write: bool, l: u64, n: usize) -> ([u8; 16], usize) {
        let mut c = [0u8; 16];
        c[0] = if write { if self.big { 0x8A } else { 0x2A } } else if self.big { 0x88 } else { 0x28 };
        if self.big { c[2..10].copy_from_slice(&l.to_be_bytes()); c[10..14].copy_from_slice(&(n as u32).to_be_bytes()); (c, 16) }
        else { c[2..6].copy_from_slice(&(l as u32).to_be_bytes()); c[7..9].copy_from_slice(&(n as u16).to_be_bytes()); (c, 10) }
    }
    /// Look at the command that goes on by itself. True: it still does.
    fn look(&mut self) -> bool {
        let Some((lba, len)) = self.going else { return false };
        {
            let mut hcs = HCS.lock();
            let m = hcs.get_mut(self.hc).and_then(|h| {
                while let Some(t) = h.next_event() { h.handle_async(t); }
                let id = self.id;
                h.mscs.iter_mut().find(|m| m.id == id && !m.gone)
            });
            let Some(m) = m else { self.going = None; self.failed = true; return false };
            match &m.job {
                Some(j) if !matches!(j.stage, Stage::Done(_)) && pit::uptime_us() - j.since < if len == 0 { 60_000_000 } else { 15_000_000 } => return true,
                Some(Job { stage: Stage::Done(true), .. }) => { m.job = None; self.going = None; return false; }
                _ => { m.job = None; }
            }
        }
        // once more, with patience (the buffer still holds what is to be written)
        self.going = None;
        let ok = if len == 0 { self.empty() } else { self.repeat(lba, len) };
        if !ok { crate::klog!("usb: {} of block {} (+{}) failed", if len == 0 { "emptying the cache" } else { "writing" }, lba, len / self.bs); self.failed = true; }
        false
    }
    /// The write that is in the buffer, again.
    fn repeat(&mut self, lba: u64, len: usize) -> bool {
        let (c, l) = self.cdb(true, lba, len / self.bs);
        let mut hcs = HCS.lock();
        let Some(h) = hcs.get_mut(self.hc) else { return false };
        let Some(mi) = h.mscs.iter().position(|m| m.id == self.id && !m.gone) else { return false };
        for _ in 0..3 {
            // Bulk-Only Mass Storage Reset, then both pipes from the beginning
            let (slot, iface) = (h.mscs[mi].slot, h.mscs[mi].iface);
            h.request(slot, [0x21, 0xFF, 0, 0, iface, 0, 0, 0]);
            for d in [h.mscs[mi].in_dci, h.mscs[mi].out_dci] { h.unstall(mi, d); }
            // (what went wrong is read into the command's page, not over the data)
            let _ = h.scsi(mi, self.lun, &[0, 0, 0, 0, 0, 0], true, 0);
            if h.scsi(mi, self.lun, &c[..l], false, len) == Ok(len) { return true; }
        }
        false
    }
    fn empty(&mut self) -> bool {
        let mut hcs = HCS.lock();
        let Some(h) = hcs.get_mut(self.hc) else { return false };
        let Some(mi) = h.mscs.iter().position(|m| m.id == self.id && !m.gone) else { return false };
        if h.scsi(mi, self.lun, &[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], false, 0).is_ok() { return true; }
        // ILLEGAL REQUEST: many sticks do not know the command
        if h.scsi(mi, self.lun, &[0x03, 0, 0, 0, 18, 0], true, 18).is_ok() { self.no_cache = unsafe { *phys_to_virt(h.mscs[mi].data).add(2) } & 15 == 5; }
        self.no_cache
    }
    fn wait(&mut self) { while self.look() { crate::arch::smp::serve(); core::hint::spin_loop(); } }
    fn rw(&mut self, lba: u64, buf: *mut u8, len: usize, write: bool) -> bool {
        self.wait();
        let mut hcs = HCS.lock();
        let Some(h) = hcs.get_mut(self.hc) else { return false };
        let Some(mi) = h.mscs.iter().position(|m| m.id == self.id && !m.gone) else { return false };
        let data = phys_to_virt(h.mscs[mi].data);
        let per = MSC_BUF / self.bs;
        let mut done = 0usize;
        while done < len {
            let n = ((len - done) / self.bs).min(per);
            if n == 0 { return false; }
            let l = lba + (done / self.bs) as u64;
            if write { unsafe { core::ptr::copy_nonoverlapping(buf.add(done), data, n * self.bs); } }
            let (c, cl) = self.cdb(write, l, n);
            let mut ok = false;
            for _ in 0..3 {
                match h.scsi(mi, self.lun, &c[..cl], !write, n * self.bs) {
                    Ok(m) if m == n * self.bs => { ok = true; break; }
                    _ => { let _ = h.scsi(mi, self.lun, &[0x03, 0, 0, 0, 18, 0], true, 18); }
                }
            }
            if !ok { return false; }
            if !write { unsafe { core::ptr::copy_nonoverlapping(data, buf.add(done), n * self.bs); } }
            done += n * self.bs;
        }
        true
    }
}

impl crate::drivers::block::Disk for UsbDisk {
    fn sector_size(&self) -> usize { self.bs }
    fn sectors(&self) -> u64 { self.sectors }
    fn max_xfer(&self) -> usize { MSC_BUF }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> bool { self.rw(lba, buf.as_mut_ptr(), buf.len(), false) }
    /// The controller is free for others while the device works; what it reports
    /// about them is left for those who have the kernel lock.
    fn fetch(&mut self, lba: u64, bytes: usize, sink: &mut dyn FnMut(usize, &[u8])) -> bool {
        let (n, id) = (bytes / self.bs, self.id);
        if self.going.is_some() || n == 0 || bytes > MSC_BUF || lba + n as u64 > self.sectors { return false; }
        let (c, l) = self.cdb(false, lba, n);
        let mut begun = false;
        let since = pit::uptime_us();
        loop {
            if let Some(mut hcs) = HCS.try_lock() {
                let Some(h) = hcs.get_mut(self.hc) else { return false };
                let Some(mi) = h.mscs.iter().position(|m| m.id == id && !m.gone) else { return false };
                if !begun { h.begin(mi, self.lun, &c[..l], true, bytes); begun = true; }
                while h.own_event(mi) {}
                match h.mscs[mi].job.as_ref().map(|j| j.stage) {
                    Some(Stage::Done(ok)) => {
                        h.mscs[mi].job = None;
                        if !ok { return false; }
                        break;
                    }
                    Some(_) if pit::uptime_us() - since < 10_000_000 => {}
                    // (`read` clears it up and tries again)
                    _ => { h.mscs[mi].job = None; return false; }
                }
            }
            crate::arch::smp::serve();
            core::hint::spin_loop();
        }
        // (nobody else uses the buffer: the disk is ours)
        let data = { let Some(hcs) = HCS.try_lock() else { return false }; hcs.get(self.hc).and_then(|h| h.mscs.iter().find(|m| m.id == id && !m.gone)).map(|m| m.data) };
        let Some(data) = data else { return false };
        sink(0, unsafe { core::slice::from_raw_parts(phys_to_virt(data), bytes) });
        true
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool { self.rw(lba, buf.as_ptr() as *mut u8, buf.len(), true) }
    fn flush(&mut self) -> bool { self.wait(); self.no_cache || self.empty() }
    fn begin_write(&mut self, lba: u64, buf: &[u8]) -> bool {
        self.wait();
        let n = buf.len() / self.bs;
        if n == 0 || buf.len() > MSC_BUF || lba + n as u64 > self.sectors { return false; }
        let (c, l) = self.cdb(true, lba, n);
        let mut hcs = HCS.lock();
        let Some(h) = hcs.get_mut(self.hc) else { return false };
        let Some(mi) = h.mscs.iter().position(|m| m.id == self.id && !m.gone) else { return false };
        unsafe { core::ptr::copy_nonoverlapping(buf.as_ptr(), phys_to_virt(h.mscs[mi].data), n * self.bs); }
        h.begin(mi, self.lun, &c[..l], false, n * self.bs);
        self.going = Some((lba, n * self.bs));
        true
    }
    fn begin_flush(&mut self) -> bool {
        self.wait();
        if self.no_cache { return true; }
        let mut hcs = HCS.lock();
        let Some(h) = hcs.get_mut(self.hc) else { return false };
        let Some(mi) = h.mscs.iter().position(|m| m.id == self.id && !m.gone) else { return false };
        h.begin(mi, self.lun, &[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], false, 0);
        self.going = Some((0, 0));
        true
    }
    fn poll(&mut self) -> (bool, bool) { if !self.look() { return (false, false); } let write = self.going.is_some_and(|g| g.1 > 0); (write, !write) }
    fn room(&mut self) -> Option<bool> { Some(!self.look()) }
    fn finish(&mut self) { self.wait(); }
    fn failed(&mut self) -> bool { core::mem::take(&mut self.failed) }
    fn model(&self) -> String { self.model.clone() }
    fn serial(&self) -> String { self.serial.clone() }
    fn kind(&self) -> &'static str { "USB" }
}

/// An interface of class HID: interrupt endpoint (address, max packet, interval), input fields
struct HidIf { iface: u8, boot: bool, proto: u8, rlen: u16, ep: Option<(u8, u32, u8)>, fields: Vec<Field> }
impl HidIf {
    fn has(&self, page: u16, usage: u16) -> bool { self.fields.iter().any(|f| f.page == page && f.usage == usage && f.variable && f.top.0 != 0x0D) }
    fn pointer(&self) -> bool { self.has(1, 0x30) && self.has(1, 0x31) && self.has(9, 1) && !self.fields.iter().any(|f| matches!(f.top, (1, 4) | (1, 5))) } // (no joysticks)
    fn media(&self) -> bool { self.fields.iter().any(|f| f.page == 0x0C && f.top.0 == 0x0C) }
}
/// An absolute pointer has appeared: /dev/input/event4 is made in process context
static TABLET_NEW: AtomicBool = AtomicBool::new(false);

// ------------------------------------------------------------ usbfs (/dev/bus/usb)

/// Cameras found (with their descriptors) or gone: (uid, bus, device number)
static VIDEO: Mutex<Vec<(u32, u8, u8, Option<Vec<u8>>)>> = Mutex::new(Vec::new());
pub fn video_news() -> Vec<(u32, u8, u8, Option<Vec<u8>>)> { VIDEO.try_lock().map(|mut v| core::mem::take(&mut *v)).unwrap_or_default() }
/// The same for sound
static AUDIO: Mutex<Vec<(u32, u8, u8, Option<Vec<u8>>)>> = Mutex::new(Vec::new());
pub fn audio_news() -> Vec<(u32, u8, u8, Option<Vec<u8>>)> { AUDIO.try_lock().map(|mut v| core::mem::take(&mut *v)).unwrap_or_default() }

/// Devices added (true) or removed: (bus, device number = slot); the nodes
/// are made in process context (service_usbfs).
///
/// To the outside a device's number is its slot + 1: the first is the
/// controller, as everywhere.
static USB_NODES: Mutex<Vec<(u8, u8, Option<alloc::boxed::Box<super::usbsysfs::Info>>)>> = Mutex::new(Vec::new());

/// Create and remove /dev/bus/usb nodes (from syscall context).
pub fn service_usbfs() {
    use crate::fs::vfs;
    if TABLET_NEW.swap(false, Ordering::AcqRel) && vfs::lookup("/dev/input/event4", true).is_err() { crate::drivers::input::register(crate::drivers::input::TABLET); }
    let Some(ev) = USB_NODES.try_lock().map(|mut n| core::mem::take(&mut *n)) else { return };
    for (bus, num, info) in ev { match info { Some(i) => super::usbsysfs::add(&i), None => super::usbsysfs::remove(bus, num) } }
}

fn dev_of(hc: &Hc, slot: u8) -> Option<usize> { hc.devs.iter().position(|d| d.slot == slot) }

/// read(): the device descriptor followed by the configuration descriptor
pub fn usbfs_read(id: u16, off: u64, buf: &mut [u8]) -> i64 {
    let hcs = HCS.lock();
    let Some(hc) = hcs.get(((id >> 8) as usize).wrapping_sub(1)) else { return -19 };
    let Some(d) = dev_of(hc, id as u8) else { return -19 };
    let desc = &hc.devs[d].desc;
    if off as usize >= desc.len() { return 0; }
    let n = buf.len().min(desc.len() - off as usize);
    buf[..n].copy_from_slice(&desc[off as usize..off as usize + n]);
    n as i64
}

pub fn usbfs_poll(id: u16, key: usize) -> u16 {
    let Some(hcs) = HCS.try_lock() else { return 0 };
    let Some(hc) = hcs.get(((id >> 8) as usize).wrapping_sub(1)) else { return 0x18 };
    if dev_of(hc, id as u8).is_none() { return 0x18 | 4; } // POLLERR | POLLHUP (and reapable)
    if hc.urbs.iter().any(|u| u.key == key && u.done) { 4 | 0x100 } else { 0 } // POLLOUT | POLLWRNORM
}

/// The open file is closed: cancel its URBs, release its interfaces.
pub fn usbfs_close(id: u16, key: usize) {
    let mut hcs = HCS.lock();
    let Some(hc) = hcs.get_mut(((id >> 8) as usize).wrapping_sub(1)) else { return };
    let slot = id as u8;
    let eps: Vec<u8> = hc.urbs.iter().filter(|u| u.key == key && !u.done && u.slot == slot && u.dci > 1).map(|u| u.dci).collect();
    for dci in eps { hc.urb_cancel_ep(slot, dci, Some(key)); }
    let mut i = 0;
    while i < hc.urbs.len() {
        if hc.urbs[i].key == key { let u = hc.urbs.remove(i); for p in u.pages { pmm::free(p); } } else { i += 1; }
    }
    if let Some(d) = dev_of(hc, slot) { hc.devs[d].claims.retain(|c| c.1 != key); }
}

pub enum UIoctl { Done(i64), Block(u64) }

fn rd32(b: &[u8], o: usize) -> u32 { u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) }
fn rd64(b: &[u8], o: usize) -> u64 { u64::from_le_bytes(b[o..o + 8].try_into().unwrap()) }

pub fn usbfs_ioctl(id: u16, key: usize, req: u64, arg: u64, nonblock: bool) -> UIoctl {
    use UIoctl::Done;
    if (req >> 8) & 0xFF != 0x55 { return Done(-25); }
    let nr = (req & 0xFF) as u32;
    let size = ((req >> 16) & 0x3FFF) as usize;
    // (usbdevfs reads the argument also for its _IOR requests)
    let inb: Vec<u8> = if size > 0 { match crate::syscall::uslice(arg, size) { Ok(s) => s.to_vec(), Err(e) => return Done(e) } } else { Vec::new() };
    if inb.len() < size.min(24) { return Done(-14); }
    let mut hcs = HCS.lock();
    let Some(hc) = hcs.get_mut(((id >> 8) as usize).wrapping_sub(1)) else { return Done(-19) };
    let slot = id as u8;
    let Some(di) = dev_of(hc, slot) else {
        // gone: completed URBs can still be reaped
        if nr == 12 || nr == 13 { if let Some(r) = hc.reap(key, arg) { return Done(r); } }
        return Done(-19);
    };
    let put = |b: &[u8]| crate::syscall::put_bytes(arg, b);
    match nr {
        0 => { // CONTROL { bRequestType, bRequest, wValue, wIndex, wLength, timeout, data }
            let setup: [u8; 8] = inb[0..8].try_into().unwrap();
            let len = u16::from_le_bytes([setup[6], setup[7]]) as usize;
            let data = rd64(&inb, 16);
            match hc.ctrl_xfer(di, setup, data, len, true) { Ok(n) => Done(n as i64), Err(e) => Done(e) }
        }
        2 => { // BULK { ep, len, timeout, data }: synchronous through a URB
            let (ep, len, timeout, data) = (rd32(&inb, 0) as u8, rd32(&inb, 4) as usize, rd32(&inb, 8) as u64, rd64(&inb, 16));
            let r = hc.submit(di, key, 0, 3, ep, 0, data, len);
            if r < 0 { return Done(r); }
            // wait here (bounded) for the transfer: the BKL is held, so poll the ring
            let start = pit::uptime_ms();
            let limit = if timeout == 0 { 5000 } else { timeout.min(10_000) };
            loop {
                hc.poll();
                if let Some(i) = hc.urbs.iter().position(|u| u.key == key && u.uptr == 0 && u.done) {
                    let u = hc.urbs.remove(i);
                    let res = if u.status < 0 { u.status as i64 } else {
                        if ep & 0x80 != 0 { copy_out(&u, data, 0) }
                        u.actual as i64
                    };
                    for p in u.pages { pmm::free(p); }
                    return Done(res);
                }
                if pit::uptime_ms() - start > limit {
                    let dci = ep_dci(ep);
                    hc.urb_cancel_ep(slot, dci, Some(key));
                    if let Some(i) = hc.urbs.iter().position(|u| u.key == key && u.uptr == 0) { let u = hc.urbs.remove(i); for p in u.pages { pmm::free(p); } }
                    return Done(-110);
                }
            }
        }
        3 | 21 => { // RESETEP, CLEAR_HALT
            let ep = rd32(&inb, 0) as u8;
            let dci = ep_dci(ep);
            if let Some(k) = hc.devs[di].ueps.iter().position(|e| e.dci == dci) {
                hc.reset_uep(di, k);
                if nr == 21 { let _ = hc.ctrl_xfer(di, [0x02, 1, 0, 0, ep, 0, 0, 0], 0, 0, false); }
            } else if nr == 21 { let _ = hc.ctrl_xfer(di, [0x02, 1, 0, 0, ep, 0, 0, 0], 0, 0, false); }
            Done(0)
        }
        4 => { // SETINTERFACE { interface, altsetting }
            let (iface, alt) = (rd32(&inb, 0) as u8, rd32(&inb, 4) as u8);
            if hc.devs[di].claims.iter().any(|c| c.0 == iface && c.1 == 0) { return Done(-16); }
            if let Err(e) = hc.ctrl_xfer(di, [0x01, 11, alt, 0, iface, 0, 0, 0], 0, 0, false) { if alt != 0 { return Done(e); } }
            Done(hc.open_iface(di, iface, alt))
        }
        5 => { // SETCONFIGURATION
            let v = rd32(&inb, 0) as i32;
            if v == hc.devs[di].cfg_val as i32 { return Done(0); }
            if hc.devs[di].kind != Kind::Other { return Done(-16); }
            if v < 0 { return Done(0); }
            match hc.ctrl_xfer(di, [0x00, 9, v as u8, 0, 0, 0, 0, 0], 0, 0, false) { Ok(_) => { hc.devs[di].cfg_val = v as u8; Done(0) } Err(e) => Done(e) }
        }
        8 => { // GETDRIVER { interface, driver[256] }
            let iface = rd32(&inb, 0) as u8;
            let name = match (hc.devs[di].claims.iter().any(|c| c.0 == iface && c.1 == 0), &hc.devs[di].kind) {
                (true, Kind::Hid) => "usbhid", (true, Kind::Msc) => "usb-storage", (true, Kind::Video) => "uvcvideo", (_, Kind::Hub) => "hub", _ => return Done(-61),
            };
            let mut out = alloc::vec![0u8; 260];
            out[0..4].copy_from_slice(&(iface as u32).to_le_bytes());
            out[4..4 + name.len()].copy_from_slice(name.as_bytes());
            match put(&out) { Ok(()) => Done(0), Err(e) => Done(e) }
        }
        10 => { // SUBMITURB
            let u = match crate::syscall::uslice(arg, 56) { Ok(s) => s.to_vec(), Err(e) => return Done(e) };
            let (ty, ep, flags) = (u[0], u[1], rd32(&u, 8));
            let (buf, len) = (rd64(&u, 16), rd32(&u, 24) as usize);
            Done(hc.submit(di, key, arg, ty, ep, flags, buf, len))
        }
        11 => { // DISCARDURB (arg = the URB's user address)
            let Some(i) = hc.urbs.iter().position(|u| u.key == key && u.uptr == arg) else { return Done(-22) };
            if hc.urbs[i].done { return Done(-22); }
            let dci = hc.urbs[i].dci;
            hc.urbs[i].done = true; hc.urbs[i].status = -2; hc.urbs[i].actual = 0;
            hc.urb_cancel_ep(slot, dci, None);
            Done(0)
        }
        12 | 13 => { // REAPURB, REAPURBNDELAY
            if let Some(r) = hc.reap(key, arg) { return Done(r); }
            if nr == 13 || nonblock { return Done(-11); }
            UIoctl::Block(pit::uptime_ms() + 20)
        }
        15 => { // CLAIMINTERFACE
            let iface = rd32(&inb, 0) as u8;
            Done(hc.claim(di, iface, key))
        }
        16 => { // RELEASEINTERFACE
            let iface = rd32(&inb, 0) as u8;
            hc.devs[di].claims.retain(|c| !(c.0 == iface && c.1 == key));
            Done(0)
        }
        17 => { // CONNECTINFO { devnum, slow }
            let mut out = [0u8; 8];
            out[0..4].copy_from_slice(&(slot as u32 + 1).to_le_bytes());
            out[4] = (hc.devs[di].speed == 2) as u8;
            match put(&out) { Ok(()) => Done(0), Err(e) => Done(e) }
        }
        18 => { // IOCTL { ifno, ioctl_code, data }: DISCONNECT / CONNECT a kernel driver
            let (iface, code) = (rd32(&inb, 0) as u8, rd32(&inb, 4));
            let kernel = hc.devs[di].claims.iter().any(|c| c.0 == iface && c.1 == 0);
            match code & 0xFF { 22 => Done(if kernel { -16 } else { -61 }), 23 => Done(0), _ => Done(-25) }
        }
        20 => Done(0), // RESET (the port is not reset; endpoints keep their state)
        26 => match put(&0u32.to_le_bytes()) { Ok(()) => Done(0), Err(e) => Done(e) }, // GET_CAPABILITIES
        27 => { // DISCONNECT_CLAIM { interface, flags, driver }
            let iface = rd32(&inb, 0) as u8;
            Done(hc.claim(di, iface, key))
        }
        30 => Done(0), // DROP_PRIVILEGES
        31 => Done(match hc.devs[di].speed { 2 => 1, 1 => 2, 3 => 3, 4 => 5, _ => 6 }), // GET_SPEED
        32 => { // CONNINFO_EX(size) { size, busnum, devnum, speed, num_ports, ports[7] }
            let d = &hc.devs[di];
            let mut out = alloc::vec![0u8; 24];
            out[0..4].copy_from_slice(&24u32.to_le_bytes());
            out[4..8].copy_from_slice(&((id >> 8) as u32).to_le_bytes());
            out[8..12].copy_from_slice(&(slot as u32 + 1).to_le_bytes());
            out[12..16].copy_from_slice(&(match d.speed { 2 => 1u32, 1 => 2, 3 => 3, 4 => 5, _ => 6 }).to_le_bytes());
            let mut ports = alloc::vec![d.root];
            for k in 0..d.depth { let p = ((d.route >> (4 * k)) & 0xF) as u8; if p != 0 { ports.push(p); } }
            out[16] = ports.len().min(7) as u8;
            for (k, p) in ports.iter().take(7).enumerate() { out[17 + k] = *p; }
            let n = size.min(24);
            match put(&out[..n]) { Ok(()) => Done(0), Err(e) => Done(e) }
        }
        _ => Done(-25),
    }
}

fn ep_dci(ep: u8) -> u8 { (ep & 0xF) * 2 + if ep & 0x80 != 0 { 1 } else { 0 } }

/// Copy the received bytes of a URB into user memory at `ubuf + skip`
fn copy_out(u: &Urb, ubuf: u64, skip: usize) {
    let mut done = 0;
    for &p in &u.pages {
        if done >= u.actual { break; }
        let n = (u.actual - done).min(4096);
        let src = unsafe { core::slice::from_raw_parts(phys_to_virt(p), n) };
        let _ = crate::syscall::put_bytes(ubuf + (skip + done) as u64, src);
        done += n;
    }
}

impl Hc {
    /// A transfer event for a usbfs endpoint. True when it was one.
    fn urb_event(&mut self, slot: u8, dci: u8, t: Trb) -> bool {
        let ptr = t[0] as u64 | (t[1] as u64) << 32;
        let code = t[2] >> 24;
        let resid = (t[2] & 0xFF_FFFF) as usize;
        let mut ours = false;
        if let Some(i) = self.urbs.iter().position(|u| u.slot == slot && u.dci == dci && !u.done && u.trbs.iter().any(|x| x.0 == ptr)) {
            ours = true;
            if code == 26 || code == 27 { return true; } // stopped (a cancel is in progress)
            let u = &mut self.urbs[i];
            let j = u.trbs.iter().position(|x| x.0 == ptr).unwrap_or(0);
            let before: usize = u.trbs[..j].iter().map(|x| x.1 as usize).sum();
            u.actual = (before + u.trbs[j].1 as usize).saturating_sub(resid).min(u.len);
            u.status = match code {
                1 => 0,
                13 => if u.flags & 1 != 0 && u.ty != 1 { -121 } else { 0 }, // URB_SHORT_NOT_OK -> EREMOTEIO
                6 => -32, 3 => -75, 4 => -71, 22 => -75, _ => -71,
            };
            u.done = true;
            if code != 1 && code != 13 {
                if let Some(d) = self.devs.iter_mut().find(|d| d.slot == slot) { if let Some(e) = d.ueps.iter_mut().find(|e| e.dci == dci) { e.halted = true; } }
            }
        } else if self.devs.iter().any(|d| d.slot == slot && d.ueps.iter().any(|e| e.dci == dci)) {
            ours = true; // a late event of a finished or cancelled URB
        }
        ours
    }

    fn reap(&mut self, key: usize, arg: u64) -> Option<i64> {
        let i = self.urbs.iter().enumerate().filter(|(_, u)| u.key == key && u.done && u.uptr != 0).min_by_key(|(_, u)| u.seq).map(|(i, _)| i)?;
        let u = self.urbs.remove(i);
        if u.status >= 0 && u.actual > 0 && (u.ty == 2 || u.dci & 1 == 1) {
            // IN data (control: after the 8-byte setup packet)
            copy_out(&u, u.ubuf, if u.ty == 2 { 8 } else { 0 });
        }
        let _ = crate::syscall::put_bytes(u.uptr + 4, &(u.status).to_le_bytes());
        let _ = crate::syscall::put_bytes(u.uptr + 28, &(u.actual as i32).to_le_bytes());
        let _ = crate::syscall::put_bytes(u.uptr + 40, &0i32.to_le_bytes());
        for p in u.pages { pmm::free(p); }
        Some(match crate::syscall::put_bytes(arg, &u.uptr.to_le_bytes()) { Ok(()) => 0, Err(e) => e })
    }

    /// A control transfer on EP0 (synchronous). `data` is a user buffer.
    fn ctrl_xfer(&mut self, di: usize, setup: [u8; 8], data: u64, len: usize, user: bool) -> Result<usize, i64> {
        if len > 4096 * 4 { return Err(-22); }
        let input = setup[0] & 0x80 != 0;
        let pages = len.div_ceil(4096).max(1);
        let buf = pmm::alloc_contig(pages).ok_or(-12i64)?;
        if !input && len > 0 && user {
            match crate::syscall::uslice(data, len) { Ok(s) => unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), phys_to_virt(buf), len) }, Err(e) => { for k in 0..pages { pmm::free(buf + 4096 * k as u64); } return Err(e); } }
        }
        let slot = self.devs[di].slot;
        let mut ep0 = core::mem::replace(&mut self.devs[di].ep0, Ring { phys: 0, virt: core::ptr::null_mut(), idx: 0, cycle: 0 });
        let ok = self.control(slot, &mut ep0, setup, buf, len as u16);
        let resid = self.ctrl_resid as usize;
        if let Some(d) = dev_of(self, slot) { self.devs[d].ep0 = ep0; }
        let n = if input { len.saturating_sub(resid) } else { len };
        let r = if !ok { Err(-32) } else {
            if input && n > 0 && user {
                let src = unsafe { core::slice::from_raw_parts(phys_to_virt(buf), n) };
                if let Err(e) = crate::syscall::put_bytes(data, src) { Err(e) } else { Ok(n) }
            } else { Ok(n) }
        };
        for k in 0..pages { pmm::free(buf + 4096 * k as u64); }
        r
    }

    /// Claim an interface for a file: fails when a kernel driver has it.
    fn claim(&mut self, di: usize, iface: u8, key: usize) -> i64 {
        if let Some(c) = self.devs[di].claims.iter().find(|c| c.0 == iface) { return if c.1 == key { 0 } else { -16 }; }
        if !self.iface_exists(di, iface) { return -22; }
        self.devs[di].claims.push((iface, key));
        if !self.devs[di].ueps.iter().any(|e| e.iface == iface) { let r = self.open_iface(di, iface, 0); if r < 0 { return r; } }
        0
    }

    fn iface_exists(&self, di: usize, iface: u8) -> bool {
        let c = &self.devs[di].desc;
        let mut i = 18;
        while i + 2 <= c.len() { let l = c[i] as usize; if l < 2 { break; } if c[i + 1] == 4 && i + 2 < c.len() && c[i + 2] == iface { return true; } i += l; }
        false
    }

    /// (Re)configure the endpoints of an interface's alternate setting.
    fn open_iface(&mut self, di: usize, iface: u8, alt: u8) -> i64 {
        let c = self.devs[di].desc.clone();
        let mut eps: Vec<(u8, u8, u32, u8, u8)> = Vec::new();
        let (mut i, mut sel) = (18, false);
        while i + 2 <= c.len() {
            let l = c[i] as usize;
            if l < 2 || i + l > c.len() { break; }
            match c[i + 1] {
                4 if l >= 9 => sel = c[i + 2] == iface && c[i + 3] == alt,
                5 if l >= 7 && sel => eps.push((c[i + 2], c[i + 3] & 3, (u16::from_le_bytes([c[i + 4], c[i + 5]]) & 0x7FF) as u32, c[i + 6], 0)),
                0x30 if l >= 6 && sel => { if let Some(e) = eps.last_mut() { e.4 = c[i + 2]; } }
                _ => {}
            }
            i += l;
        }
        // drop the interface's previous endpoints
        let old: Vec<u8> = self.devs[di].ueps.iter().filter(|e| e.iface == iface).map(|e| e.dci).collect();
        let mut add: Vec<(u32, u32, u32, u8, u8, u64)> = Vec::new();
        let mut new_eps: Vec<UEp> = Vec::new();
        for (addr, attr, mps, int, burst) in eps {
            if attr == 1 { continue; } // isochronous: not supported
            let Some(ring) = Ring::new() else { return -12 };
            let dci = ep_dci(addr);
            let ty = attr as u32 + if addr & 0x80 != 0 { 4 } else { 0 };
            add.push((dci as u32, ty, mps, int, burst, ring.phys));
            new_eps.push(UEp { addr, dci, iface, ring, halted: false, mps });
        }
        let mut drop_mask = 0u32;
        for d in &old { drop_mask |= 1 << d; }
        let keep_max = self.devs[di].ueps.iter().filter(|e| e.iface != iface).map(|e| e.dci as u32).max().unwrap_or(1);
        let max_dci = add.iter().map(|e| e.0).max().unwrap_or(1).max(keep_max).max(if self.devs[di].int_dci != 0 { self.devs[di].int_dci as u32 } else { 1 });
        if add.is_empty() && drop_mask == 0 { return 0; }
        if self.cfg_eps(di, drop_mask, &add, max_dci).is_none() { return -5; }
        for e in self.devs[di].ueps.iter().filter(|e| e.iface == iface) { pmm::free(e.ring.phys); }
        self.devs[di].ueps.retain(|e| e.iface != iface);
        self.devs[di].ueps.extend(new_eps);
        self.devs[di].max_dci = max_dci;
        0
    }

    /// Configure Endpoint with drop and add flags (usbfs endpoints)
    fn cfg_eps(&mut self, di: usize, drop_mask: u32, eps: &[(u32, u32, u32, u8, u8, u64)], max_dci: u32) -> Option<()> {
        let (input, slot, route, speed, root, tt) = { let d = &self.devs[di]; (d.input, d.slot, d.route, d.speed, d.root, d.tt) };
        unsafe {
            core::ptr::write_bytes(phys_to_virt(input), 0, 4096);
            let mut add = 1u32;
            for e in eps { add |= 1 << e.0; }
            *self.ctx(input, 0) = drop_mask & !add;
            *self.ctx(input, 0).add(1) = add;
            let s = self.ctx(input, 1);
            *s = route | (speed << 20) | (max_dci << 27);
            *s.add(1) = (root as u32) << 16;
            *s.add(2) = tt.0 as u32 | (tt.1 as u32) << 8;
            for &(dci, ty, mps, int, burst, ring) in eps {
                let interval: u32 = if ty & 3 == 1 { int.clamp(1, 16) as u32 - 1 + if speed >= 3 { 0 } else { 3 } } else if ty & 3 != 3 { 0 } else if speed >= 3 { (int.clamp(1, 16) - 1) as u32 } else {
                    let frames = int.max(1) as u32 * 8; let mut l = 0; while (1u32 << (l + 1)) <= frames { l += 1; } l.clamp(3, 10)
                };
                let e = self.ctx(input, dci as usize + 1);
                *e = interval << 16;
                *e.add(1) = (if ty & 3 == 1 { 0 } else { 3 } << 1) | (ty << 3) | ((burst as u32) << 8) | (mps << 16);
                *e.add(2) = (ring as u32) | 1;
                *e.add(3) = (ring >> 32) as u32;
                *e.add(4) = if ty & 3 == 1 { let n = mps * (burst as u32 + 1); n | n << 16 } else if ty & 3 == 3 { mps | (mps << 16) } else { 3072 };
            }
        }
        self.command([input as u32, (input >> 32) as u32, 0, (TRB_CONFIGURE_EP << 10) | ((slot as u32) << 24)])?;
        Some(())
    }

    /// Queue a URB. Control URBs run at once; bulk/interrupt ones complete
    /// from the event ring.
    fn submit(&mut self, di: usize, key: usize, uptr: u64, ty: u8, ep: u8, flags: u32, ubuf: u64, len: usize) -> i64 {
        let slot = self.devs[di].slot;
        self.urb_seq += 1;
        let seq = self.urb_seq;
        match ty {
            2 => {
                if len < 8 { return -22; }
                let setup: [u8; 8] = match crate::syscall::uslice(ubuf, 8) { Ok(s) => s.try_into().unwrap(), Err(e) => return e };
                let wl = (u16::from_le_bytes([setup[6], setup[7]]) as usize).min(len - 8);
                let input = setup[0] & 0x80 != 0;
                // run it now; the IN data is kept in pages until reaped
                let pages_n = wl.div_ceil(4096).max(1);
                let buf = match pmm::alloc_contig(pages_n) { Some(b) => b, None => return -12 };
                if !input && wl > 0 {
                    match crate::syscall::uslice(ubuf + 8, wl) { Ok(s) => unsafe { core::ptr::copy_nonoverlapping(s.as_ptr(), phys_to_virt(buf), wl) }, Err(e) => { for k in 0..pages_n { pmm::free(buf + 4096 * k as u64); } return e; } }
                }
                // SET_CONFIGURATION / SET_INTERFACE through a control URB keep our state right
                let mut ep0 = core::mem::replace(&mut self.devs[di].ep0, Ring { phys: 0, virt: core::ptr::null_mut(), idx: 0, cycle: 0 });
                let ok = self.control(slot, &mut ep0, setup, buf, wl as u16);
                let resid = self.ctrl_resid as usize;
                if let Some(d) = dev_of(self, slot) { self.devs[d].ep0 = ep0; }
                if ok && setup[0] == 0 && setup[1] == 9 { if let Some(d) = dev_of(self, slot) { self.devs[d].cfg_val = setup[2]; } }
                if ok && setup[0] == 1 && setup[1] == 11 { if let Some(d) = dev_of(self, slot) { self.open_iface(d, setup[4], setup[2]); } }
                let pages: Vec<u64> = (0..pages_n).map(|k| buf + 4096 * k as u64).collect();
                let actual = if !ok { 0 } else if input { wl.saturating_sub(resid) } else { wl };
                self.urbs.push(Urb { key, uptr, slot, dci: 1, ty, flags, ubuf, len, pages, trbs: Vec::new(), first: (0, 0), done: true, status: if ok { 0 } else { -32 }, actual, seq });
                0
            }
            1 | 3 => {
                let dci = ep_dci(ep);
                if !self.devs[di].ueps.iter().any(|e| e.dci == dci) {
                    // as Linux, the first use of an endpoint claims its interface
                    let c = self.devs[di].desc.clone();
                    let (mut i, mut cur) = (18, None);
                    let mut found = None;
                    while i + 2 <= c.len() {
                        let l = c[i] as usize; if l < 2 || i + l > c.len() { break; }
                        if c[i + 1] == 4 && l >= 9 { cur = if c[i + 3] == 0 { Some(c[i + 2]) } else { None }; }
                        if c[i + 1] == 5 && l >= 7 && c[i + 2] == ep { if let Some(f) = cur { found = Some(f); break; } }
                        i += l;
                    }
                    let Some(iface) = found else { return -2 }; // ENOENT: no such endpoint
                    let r = self.claim(di, iface, key);
                    if r < 0 { return r; }
                    if !self.devs[di].ueps.iter().any(|e| e.dci == dci) { return -2; }
                }
                let k = self.devs[di].ueps.iter().position(|e| e.dci == dci).unwrap();
                if self.devs[di].ueps[k].halted { self.reset_uep(di, k); }
                if len > 1 << 20 { return -22; }
                let n = len.div_ceil(4096).max(1);
                let mut pages = Vec::new();
                for _ in 0..n { match pmm::alloc_zeroed() { Some(p) => pages.push(p), None => { for p in pages { pmm::free(p); } return -12; } } }
                if ep & 0x80 == 0 && len > 0 {
                    let src = match crate::syscall::uslice(ubuf, len) { Ok(s) => s, Err(e) => { for p in pages { pmm::free(p); } return e; } };
                    for (j, &p) in pages.iter().enumerate() {
                        let a = j * 4096; let m = (len - a).min(4096);
                        unsafe { core::ptr::copy_nonoverlapping(src[a..].as_ptr(), phys_to_virt(p), m); }
                    }
                }
                let ring = &mut self.devs[di].ueps[k].ring;
                let first = (ring.phys + (ring.idx * 16) as u64, ring.cycle);
                let mut trbs = Vec::new();
                for (j, &p) in pages.iter().enumerate() {
                    let m = if len == 0 { 0 } else { (len - j * 4096).min(4096) };
                    let last = j + 1 == n;
                    let fl = (TRB_NORMAL << 10) | (1 << 2) | if last { 1 << 5 } else { 1 << 4 };
                    let at = ring.push([p as u32, (p >> 32) as u32, m as u32 | (((n - 1 - j) as u32).min(31) << 17), fl]);
                    trbs.push((at, m as u32));
                }
                w32(self.db + 4 * slot as u64, dci as u32);
                self.urbs.push(Urb { key, uptr, slot, dci, ty, flags, ubuf, len, pages, trbs, first, done: false, status: -115, actual: 0, seq });
                0
            }
            _ => -22, // isochronous (webcams, USB audio): not supported
        }
    }

    /// Recover a halted usbfs endpoint and restart it at its oldest pending URB.
    fn reset_uep(&mut self, di: usize, k: usize) {
        let (slot, dci) = (self.devs[di].slot, self.devs[di].ueps[k].dci);
        let _ = self.command([0, 0, 0, (TRB_RESET_EP << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]);
        self.set_deq(slot, dci);
        if let Some(d) = dev_of(self, slot) { if let Some(e) = self.devs[d].ueps.iter_mut().find(|e| e.dci == dci) { e.halted = false; } }
        if self.urbs.iter().any(|u| u.slot == slot && u.dci == dci && !u.done) { w32(self.db + 4 * slot as u64, dci as u32); }
    }

    /// Point an endpoint's dequeue at its oldest pending URB, or at the enqueue position.
    fn set_deq(&mut self, slot: u8, dci: u8) {
        let ptr = match self.urbs.iter().filter(|u| u.slot == slot && u.dci == dci && !u.done).min_by_key(|u| u.seq) {
            Some(u) => u.first.0 | u.first.1 as u64,
            None => {
                let Some(d) = dev_of(self, slot) else { return };
                let Some(e) = self.devs[d].ueps.iter().find(|e| e.dci == dci) else { return };
                e.ring.phys + (e.ring.idx * 16) as u64 | e.ring.cycle as u64
            }
        };
        let _ = self.command([ptr as u32, (ptr >> 32) as u32, 0, (TRB_SET_TR_DEQ << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]);
    }

    /// Cancel URBs on an endpoint (all of `key`'s, or only those already marked
    /// done): Stop Endpoint, skip their TRBs, restart the rest.
    fn urb_cancel_ep(&mut self, slot: u8, dci: u8, key: Option<usize>) {
        let _ = self.command([0, 0, 0, (15 << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]); // Stop Endpoint
        if let Some(k) = key {
            for u in self.urbs.iter_mut().filter(|u| u.slot == slot && u.dci == dci && u.key == k && !u.done) { u.done = true; u.status = -2; u.actual = 0; }
        }
        // the cancelled URBs' TRBs become No-Ops: the ring may still run over them
        for u in self.urbs.iter_mut().filter(|u| u.slot == slot && u.dci == dci && u.done && u.status == -2 && !u.trbs.is_empty()) {
            for &(at, _) in &u.trbs {
                let p = phys_to_virt(at) as *mut u32;
                unsafe { let v = read_volatile(p.add(3)); write_volatile(p.add(3), (v & !((0x3F << 10) | (1 << 5) | (1 << 2))) | (8 << 10)); }
            }
            u.trbs.clear();
        }
        self.set_deq(slot, dci);
        if self.urbs.iter().any(|u| u.slot == slot && u.dci == dci && !u.done) { w32(self.db + 4 * slot as u64, dci as u32); }
    }
}

// ------------------------------------------------------------ OpenBSD's drivers (compat/bsd/freetnu/usb.c)

impl Hc {
    /// A transfer event of one of OpenBSD's transfers. True when it was one.
    fn bsd_event(&mut self, slot: u8, dci: u8, t: Trb) -> bool {
        let ptr = t[0] as u64 | (t[1] as u64) << 32;
        let (code, resid) = (t[2] >> 24, t[2] & 0xFF_FFFF);
        let Some(i) = self.bsd.iter().position(|x| x.slot == slot && x.dci == dci && x.trbs.iter().any(|b| b.0 == ptr)) else { return false };
        if code == 26 || code == 27 || code == 28 { return true; } // stopped: bsd_stop() is at work
        let x = &mut self.bsd[i];
        let j = x.trbs.iter().position(|b| b.0 == ptr).unwrap_or(0);
        let got = (x.trbs[..j].iter().map(|b| b.1).sum::<u32>() + x.trbs[j].1).saturating_sub(resid).min(x.len);
        let ok = code == 1 || code == 13;
        if dci == 1 && ok && j + 1 != x.trbs.len() {
            // the data stage ended early; the status stage is still to come
            x.short = Some(got);
            return true;
        }
        let actual = if dci == 1 && ok { x.short.unwrap_or(x.len) } else { got };
        let x = self.bsd.swap_remove(i);
        if !ok {
            if let Some(d) = self.devs.iter_mut().find(|d| d.uid == x.uid) {
                if dci == 1 { d.ep0_halted = true; } else if let Some(e) = d.ueps.iter_mut().find(|e| e.dci == dci) { e.halted = true; }
            }
        }
        BSD_DONE.lock().push_back((x.cookie, code, actual));
        BSD_NEWS.store(true, Ordering::Release);
        true
    }

    fn bsd_start(&mut self, uid: u32, ep: u8, req: Option<[u8; 8]>, pa: u64, len: u32, zlp: bool, cookie: usize) -> i32 {
        let Some(di) = self.devs.iter().position(|d| d.uid == uid) else { return 19 };
        let slot = self.devs[di].slot;
        let mut trbs = Vec::new();
        let dci = if let Some(r) = req {
            if self.devs[di].ep0_halted {
                self.devs[di].ep0_halted = false;
                let ring = core::mem::replace(&mut self.devs[di].ep0, Ring { phys: 0, virt: core::ptr::null_mut(), idx: 0, cycle: 0 });
                self.reset_ep(slot, 1, &ring);
                // (events handled meanwhile do not add or remove devices)
                self.devs[di].ep0 = ring;
            }
            let ring = &mut self.devs[di].ep0;
            let input = r[0] & 0x80 != 0;
            let trt = if len == 0 { 0 } else if input { 3 } else { 2 };
            let w = |i: usize| u32::from_le_bytes([r[i], r[i + 1], r[i + 2], r[i + 3]]);
            trbs.push((ring.push([w(0), w(4), 8, (TRB_SETUP << 10) | (1 << 6) | (trt << 16)]), 0));
            if len > 0 { trbs.push((ring.push([pa as u32, (pa >> 32) as u32, len, (TRB_DATA << 10) | if input { (1 << 16) | (1 << 2) } else { 0 }]), len)); }
            trbs.push((ring.push([0, 0, 0, (TRB_STATUS << 10) | (1 << 5) | if input && len > 0 { 0 } else { 1 << 16 }]), 0));
            // the configuration a program sees through usbfs
            if r[0] == 0 && r[1] == 9 { self.devs[di].cfg_val = r[2]; }
            1
        } else {
            let dci = ep_dci(ep);
            let Some(k) = self.devs[di].ueps.iter().position(|e| e.dci == dci && e.iface == BSD_IFACE) else { return 22 };
            if self.devs[di].ueps[k].halted { self.reset_uep(di, k); }
            let e = &mut self.devs[di].ueps[k];
            let mps = e.mps.max(1);
            // a TRB does not cross a 64 KiB boundary
            let (mut at, mut left) = (pa, len);
            loop {
                let n = left.min(0x1_0000 - (at & 0xFFFF) as u32);
                left -= n;
                let fl = (TRB_NORMAL << 10) | if ep & 0x80 != 0 { 1 << 2 } else { 0 } | if left > 0 { 1 << 4 } else if zlp { 0 } else { 1 << 5 };
                trbs.push((e.ring.push([at as u32, (at >> 32) as u32, n | (left.div_ceil(mps).min(31) << 17), fl]), n));
                at += n as u64;
                if left == 0 { break; }
            }
            if zlp { trbs.push((e.ring.push([0, 0, 0, (TRB_NORMAL << 10) | (1 << 5)]), 0)); }
            dci
        };
        self.bsd.push(BsdXfer { uid, slot, dci, cookie, trbs, len, short: None });
        core::sync::atomic::fence(Ordering::SeqCst);
        w32(self.db + 4 * slot as u64, dci as u32);
        0
    }

    /// Take back the transfer of an endpoint. False when it has just ended.
    fn bsd_stop(&mut self, uid: u32, ep: u8) -> bool {
        let dci = if ep == 0 { 1 } else { ep_dci(ep) };
        let find = |h: &Hc| h.bsd.iter().position(|x| x.uid == uid && x.dci == dci);
        let Some(i) = find(self) else { return false };
        let slot = self.bsd[i].slot;
        let _ = self.command([0, 0, 0, (15 << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]); // Stop Endpoint
        let Some(i) = find(self) else { return false };
        self.bsd.swap_remove(i);
        if dci == 1 {
            let Some(d) = self.devs.iter().find(|d| d.uid == uid) else { return true };
            let ptr = d.ep0.phys + (d.ep0.idx * 16) as u64 | d.ep0.cycle as u64;
            let _ = self.command([ptr as u32, (ptr >> 32) as u32, 0, (TRB_SET_TR_DEQ << 10) | (1 << 16) | ((slot as u32) << 24)]);
        } else {
            self.set_deq(slot, dci);
        }
        true
    }

    fn bsd_max_dci(&self, di: usize) -> u32 {
        let d = &self.devs[di];
        d.ueps.iter().map(|e| e.dci).chain([1, d.int_dci]).max().unwrap_or(1) as u32
    }

    fn bsd_open(&mut self, uid: u32, ep: u8, ty: u8, mps: u32, int: u8, burst: u8) -> i32 {
        let Some(di) = self.devs.iter().position(|d| d.uid == uid) else { return 19 };
        let dci = ep_dci(ep);
        if self.devs[di].ueps.iter().any(|e| e.dci == dci) { return 16; }
        let Some(ring) = Ring::new() else { return 12 };
        let max = self.bsd_max_dci(di).max(dci as u32);
        let kind = ty as u32 + if ep & 0x80 != 0 { 4 } else { 0 };
        if self.cfg_eps(di, 0, &[(dci as u32, kind, mps, int, burst, ring.phys)], max).is_none() { pmm::free(ring.phys); return 5; }
        self.devs[di].ueps.push(UEp { addr: ep, dci, iface: BSD_IFACE, ring, halted: false, mps });
        self.devs[di].max_dci = max;
        0
    }

    fn bsd_close(&mut self, uid: u32, ep: u8) {
        self.bsd_stop(uid, ep);
        let Some(di) = self.devs.iter().position(|d| d.uid == uid) else { return };
        let dci = ep_dci(ep);
        let Some(k) = self.devs[di].ueps.iter().position(|e| e.dci == dci && e.iface == BSD_IFACE) else { return };
        let e = self.devs[di].ueps.swap_remove(k);
        let max = self.bsd_max_dci(di);
        // the ring is freed only when the controller has let go of it
        if self.cfg_eps(di, 1 << dci, &[], max).is_some() { pmm::free(e.ring.phys); }
        self.devs[di].max_dci = max;
    }

    /// Devices that want to be enumerated again: gone, then found on the same port.
    fn service_resets(&mut self) {
        let Some(mut q) = BSD_RESET.try_lock() else { return };
        let mine: Vec<u32> = q.extract_if(.., |u| self.devs.iter().any(|d| d.uid == *u)).collect();
        drop(q);
        for uid in mine { if let Some(slot) = self.devs.iter().find(|d| d.uid == uid).map(|d| d.slot) { self.restart(slot); } }
    }
}

/// The controller that has a device, for the calls from C.
fn bsd_hc<R>(uid: u32, f: impl FnOnce(&mut Hc) -> R) -> Option<R> {
    HCS.lock().iter_mut().find(|h| h.devs.iter().any(|d| d.uid == uid)).map(f)
}

#[no_mangle]
pub extern "C" fn freetnu_usb_event(uid: *mut u32, speed: *mut i32) -> i32 {
    let Some((u, s)) = BSD_DEVS.lock().pop_front() else { return 0 };
    // OpenBSD counts low, full, high, super; the controller full, low, high
    let sp = match s { 1 => 2, 2 => 1, 3 => 3, _ => 4 };
    unsafe { *uid = u; *speed = sp; }
    if s == 0 { 2 } else { 1 }
}
#[no_mangle]
pub extern "C" fn freetnu_usb_done(cookie: *mut usize, code: *mut i32, actlen: *mut u32) -> i32 {
    let Some((c, k, n)) = BSD_DONE.lock().pop_front() else { return 0 };
    unsafe { *cookie = c; *code = k as i32; *actlen = n; }
    1
}
#[no_mangle]
pub extern "C" fn freetnu_usb_open(uid: u32, ep: i32, ty: i32, mps: i32, interval: i32, burst: i32) -> i32 {
    bsd_hc(uid, |h| h.bsd_open(uid, ep as u8, ty as u8, mps as u32, interval.clamp(1, 255) as u8, burst as u8)).unwrap_or(19)
}
#[no_mangle]
pub extern "C" fn freetnu_usb_close(uid: u32, ep: i32) { if ep & 0xF != 0 { bsd_hc(uid, |h| h.bsd_close(uid, ep as u8)); } }
#[no_mangle]
pub extern "C" fn freetnu_usb_start(uid: u32, ep: i32, req: *const [u8; 8], pa: u64, len: u32, zlp: i32, cookie: usize) -> i32 {
    let r = if req.is_null() { None } else { Some(unsafe { core::ptr::read_unaligned(req) }) };
    bsd_hc(uid, |h| h.bsd_start(uid, ep as u8, r, pa, len, zlp != 0, cookie)).unwrap_or(19)
}
#[no_mangle]
pub extern "C" fn freetnu_usb_stop(uid: u32, ep: i32) -> i32 { bsd_hc(uid, |h| h.bsd_stop(uid, ep as u8)).unwrap_or(false) as i32 }
/// A driver has the interface (-1: the whole device): not for usbfs.
#[no_mangle]
pub extern "C" fn freetnu_usb_claim(uid: u32, iface: i32) {
    bsd_hc(uid, |h| {
        let Some(di) = h.devs.iter().position(|d| d.uid == uid) else { return };
        for i in 0..32u8 { if (iface < 0 || iface == i as i32) && h.iface_exists(di, i) && !h.devs[di].claims.iter().any(|c| c.0 == i) { h.devs[di].claims.push((i, 0)); } }
    });
}
#[no_mangle]
pub extern "C" fn freetnu_usb_reset(uid: u32) { let mut q = BSD_RESET.lock(); if !q.contains(&uid) { q.push(uid); } }

// ------------------------------------------------------------ streams (cameras)

fn with_uid<R>(uid: u32, f: impl FnOnce(&mut Hc, usize) -> Result<R, i64>) -> Result<R, i64> {
    for hc in HCS.lock().iter_mut() { if let Some(di) = hc.devs.iter().position(|d| d.uid == uid) { return f(hc, di); } }
    Err(-19)
}

/// A control request of a driver of the kernel; the bytes transferred.
pub fn control(uid: u32, setup: [u8; 8], data: &mut [u8]) -> Result<usize, i64> {
    let len = u16::from_le_bytes([setup[6], setup[7]]) as usize;
    if len > data.len() || len > 4096 { return Err(-22); }
    with_uid(uid, |hc, di| {
        let page = pmm::alloc_zeroed().ok_or(-12i64)?;
        let v = phys_to_virt(page);
        let input = setup[0] & 0x80 != 0;
        if !input { unsafe { core::ptr::copy_nonoverlapping(data.as_ptr(), v, len) } }
        let slot = hc.devs[di].slot;
        let mut ep0 = core::mem::replace(&mut hc.devs[di].ep0, Ring { phys: 0, virt: core::ptr::null_mut(), idx: 0, cycle: 0 });
        let ok = hc.control(slot, &mut ep0, setup, page, len as u16);
        let n = if input { len.saturating_sub(hc.ctrl_resid as usize) } else { len };
        if let Some(d) = dev_of(hc, slot) { hc.devs[d].ep0 = ep0; }
        if ok && input { unsafe { core::ptr::copy_nonoverlapping(v, data.as_mut_ptr(), n) } }
        pmm::free(page);
        if ok { Ok(n) } else { Err(-32) }
    })
}

/// Low, full, high or super speed, as xHCI numbers them.
pub fn speed(uid: u32) -> u32 { with_uid(uid, |hc, di| Ok(hc.devs[di].speed)).unwrap_or(0) }

/// Keep transfers going to or from an endpoint.
pub fn stream_start(uid: u32, w: &Way, side: Side) -> Result<(), i64> {
    with_uid(uid, |hc, di| {
        let dci = ep_dci(w.ep);
        if hc.streams.iter().any(|x| x.uid == uid && x.dci == dci) { return Err(-16); }
        let n = w.count.min(RING_TRBS - 16);
        if n < 2 || w.size == 0 { return Err(-22); }
        let ring = Ring::new().ok_or(-12i64)?;
        let (mut bufs, mut pages) = (Vec::new(), Vec::new());
        let give_up = |pages: &Vec<u64>, ring: &Ring| { for p in pages { pmm::free(*p); } pmm::free(ring.phys); };
        // (small ones share a page)
        let (each, per) = if w.size > 2048 { (w.size.div_ceil(4096), 1) } else { (1, 4096 / w.size.next_power_of_two()) };
        while bufs.len() < n {
            let Some(b) = pmm::alloc_contig(each) else { give_up(&pages, &ring); return Err(-12) };
            for k in 0..each { pages.push(b + 4096 * k as u64); }
            for k in 0..per { if bufs.len() < n { bufs.push(b + (k * 4096 / per) as u64); } }
        }
        let max = (dci as u32).max(hc.used_dci(di));
        let ty = if w.iso { 1 } else { 2 } + if w.ep & 0x80 != 0 { 4 } else { 0 };
        if hc.cfg_eps(di, 0, &[(dci as u32, ty, w.mps, w.int, w.burst, ring.phys)], max).is_none() { give_up(&pages, &ring); return Err(-28); }
        hc.devs[di].max_dci = max;
        let slot = hc.devs[di].slot;
        let mut s = Stream { uid, slot, dci, ep: w.ep, ring, iso: w.iso, burst: w.burst as u32, mps: w.mps, size: w.size, every: w.every.max(1), bufs, pages, at: alloc::vec![(0, 0); RING_TRBS], order: VecDeque::new(), side };
        for i in 0..n { s.queue(i); }
        hc.streams.push(s);
        w32(hc.db + 4 * slot as u64, dci as u32);
        Ok(())
    })
}

pub fn stream_stop(uid: u32, ep: u8) {
    let _ = with_uid(uid, |hc, di| {
        let dci = ep_dci(ep);
        if let Some(k) = hc.streams.iter().position(|x| x.uid == uid && x.dci == dci) {
            let slot = hc.streams[k].slot;
            let _ = hc.command([0, 0, 0, (15 << 10) | ((dci as u32) << 16) | ((slot as u32) << 24)]); // Stop Endpoint
            let max = hc.used_dci_but(di, dci);
            let _ = hc.cfg_eps(di, 1 << dci, &[], max);
            hc.devs[di].max_dci = max;
            hc.stream_free(k);
        }
        Ok(())
    });
}

impl Stream {
    /// Put transfer `i` on the ring.
    fn queue(&mut self, i: usize) {
        let size = match self.side {
            Side::In(_) => self.size,
            Side::Out(f) => f(self.uid, self.ep, unsafe { core::slice::from_raw_parts_mut(phys_to_virt(self.bufs[i]), self.size) }).min(self.size),
        };
        let pages = size.div_ceil(4096).max(1);
        for k in 0..pages {
            let (off, last) = (k * 4096, k + 1 == pages);
            let len = (size - off).min(4096) as u32;
            let left = ((size - off - len as usize) as u32).div_ceil(self.mps.max(1)).min(31);
            let mut ctl = if k == 0 && self.iso {
                // start as soon as possible; packets of the last burst
                let packets = (size as u32).div_ceil(self.mps).max(1);
                let per = self.burst + 1;
                (TRB_ISOCH << 10) | 1 << 31 | (packets.div_ceil(per) - 1) << 7 | ((packets - 1) % per) << 16
            } else { TRB_NORMAL << 10 };
            ctl |= 1 << 2 | if last { 1 << 5 } else { 1 << 4 };
            // every so many transfers interrupt, the others only leave their event
            if self.iso && i % self.every != self.every - 1 { ctl |= 1 << 9; }
            let slot = self.ring.idx;
            let p = self.bufs[i] + off as u64;
            self.ring.push([p as u32, (p >> 32) as u32, len | left << 17, ctl]);
            self.at[slot] = (i as u16 + 1, off as u32);
        }
        self.order.push_back(i as u16);
    }
}

impl Hc {
    fn stream_free(&mut self, k: usize) {
        let s = self.streams.remove(k);
        for p in &s.pages { pmm::free(*p); }
        pmm::free(s.ring.phys);
    }

    /// The highest endpoint in use on a device, whoever uses it.
    fn used_dci(&self, di: usize) -> u32 { self.used_dci_but(di, 0) }
    fn used_dci_but(&self, di: usize, but: u8) -> u32 {
        let slot = self.devs[di].slot;
        self.bsd_max_dci(di).max(self.streams.iter().filter(|s| s.slot == slot && s.dci != but).map(|s| s.dci as u32).max().unwrap_or(1))
            .max(self.kbds.iter().filter(|k| k.slot == slot).map(|k| k.dci as u32).max().unwrap_or(1))
            .max(self.mscs.iter().filter(|m| m.slot == slot && !m.gone).map(|m| m.in_dci.max(m.out_dci) as u32).max().unwrap_or(1))
    }

    fn stream_event(&mut self, slot: u8, dci: u8, t: Trb) -> bool {
        let Some(s) = self.streams.iter_mut().find(|s| s.slot == slot && s.dci == dci) else { return false };
        let code = t[2] >> 24;
        let bell = self.db + 4 * slot as u64;
        if code == 26 || code == 27 || code == 28 { return true; } // being stopped
        // underrun or overrun: nothing was queued in time; it names no transfer
        if code == 14 || code == 15 { w32(bell, dci as u32); return true; }
        let ptr = t[0] as u64 | (t[1] as u64) << 32;
        let k = (ptr.wrapping_sub(s.ring.phys) / 16) as usize;
        if k >= RING_TRBS { return true; }
        let (n, off) = s.at[k];
        if n == 0 { return true; }          // the second event of a short transfer
        let i = n as usize - 1;
        let part = (s.size - off as usize).min(4096);
        let got = off as usize + part.saturating_sub((t[2] & 0xFF_FFFF) as usize);
        if (code == 1 || code == 13) && got > 0 { if let Side::In(f) = s.side { f(s.uid, s.ep, unsafe { core::slice::from_raw_parts(phys_to_virt(s.bufs[i]), got) }); } }
        if !s.iso && !matches!(code, 1 | 13) {
            // a bulk endpoint stops at an error: everything is queued anew behind it
            let ring = Ring { phys: s.ring.phys, virt: s.ring.virt, idx: s.ring.idx, cycle: s.ring.cycle };
            self.reset_ep(slot, dci, &ring);
            let Some(s) = self.streams.iter_mut().find(|s| s.slot == slot && s.dci == dci) else { return true };
            for a in s.at.iter_mut() { a.0 = 0; }
            for i in core::mem::take(&mut s.order) { s.queue(i as usize); }
        } else {
            // transfers end in their order: one older than this was left out
            // (its time was missed) and says nothing of its own
            while let Some(o) = s.order.pop_front() {
                for a in s.at.iter_mut().filter(|a| a.0 == o + 1) { a.0 = 0; }
                s.queue(o as usize);
                if o as usize == i { break; }
            }
        }
        w32(bell, dci as u32);
        true
    }
}

/// /proc/driver/usb: every port, what is on it, and what went wrong.
pub fn report() -> String {
    use core::fmt::Write;
    let mut s = String::new();
    let hcs = HCS.lock();
    if hcs.is_empty() { s.push_str("no xHCI controller\n"); }
    for hc in hcs.iter() {
        let _ = writeln!(s, "controller {:02x}:{:02x}.{}: {} ports, status {:#x}", hc.place.0, hc.place.1, hc.place.2, hc.max_ports, r32(hc.op + 4));
        for p in 1..=hc.max_ports {
            let v = r32(hc.portsc(p));
            let _ = write!(s, "  port {:<2} USB {}  {:08x}  {}", p, if hc.usb3[p as usize] { 3 } else { 2 }, v, if v & PP == 0 { "no power" } else if v & CCS == 0 { "empty" } else if v & PED == 0 { "connected, not enabled" } else { "enabled" });
            let slot = hc.port_dev[p as usize];
            if slot != 0 { let _ = write!(s, ", slot {}", slot); }
            if let Some(l) = hc.later.iter().find(|l| (l.hub, l.port) == (0, p)) { let _ = write!(s, ", try {} to come", l.tries + 1); }
            if hc.failed[p as usize] { s.push_str(", left alone"); }
            if let Some(w) = hc.whys.iter().find(|w| w.0 == p) { let _ = write!(s, ": {}", w.1); }
            s.push('\n');
        }
        for d in hc.devs.iter() {
            let id = if d.desc.len() >= 12 { (u16::from_le_bytes([d.desc[8], d.desc[9]]), u16::from_le_bytes([d.desc[10], d.desc[11]])) } else { (0, 0) };
            let _ = write!(s, "  slot {:<2} {:04x}:{:04x}  port {}", d.slot, id.0, id.1, d.root);
            if d.parent != 0 { let _ = write!(s, ", port {} of the hub in slot {}", d.pport, d.parent); }
            let _ = write!(s, ", {}", match d.speed { 1 => "full speed", 2 => "low speed", 3 => "high speed", 4 => "SuperSpeed", _ => "SuperSpeed+" });
            let _ = write!(s, ", {}", match d.kind { Kind::Hid => "keyboard or pointer", Kind::Hub => "hub", Kind::Msc => "disk", Kind::Video => "camera", Kind::Audio => "sound", Kind::Other => "other" });
            for k in hc.kbds.iter().filter(|k| k.slot == d.slot && k.errs > 0) { let _ = write!(s, ", endpoint {:#x}: {} errors in a row", k.addr, k.errs); }
            s.push('\n');
        }
    }
    s
}

// ------------------------------------------------------------------ suspend

/// The machine goes to sleep. Every device is let go and found again
/// afterwards: a controller forgets them in S3, and in s2idle one that runs
/// keeps the whole platform awake. With `keys` (s2idle) a controller with a
/// keyboard goes on, so that a key wakes the machine.
pub fn suspend(keys: bool) {
    let sizes: Vec<(u64, usize)> = crate::drivers::block::disks().iter().map(|d| (d.sectors, d.ss())).collect();
    let mut hcs = HCS.lock();
    let mut kept = KEPT.lock();
    kept.clear();
    for h in hcs.iter_mut() {
        if h.off || keys && h.kbds.iter().any(|k| !k.mouse) { continue; }
        for mi in 0..h.mscs.len() {
            let _ = h.scsi(mi, 0, &[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], true, 0);
            let m = &mut h.mscs[mi];
            // (without a name of its own yet: it is found as a new one)
            let Some(disk) = m.disk.take() else { continue };
            let Some(d) = h.devs.iter().find(|d| d.slot == m.slot) else { continue };
            kept.push(Kept { hc: h.index, id: m.id, disk, serial: m.serial.clone(), root: d.root, route: d.route, size: sizes.get(disk).copied().unwrap_or((0, 0)) });
        }
        for p in 1..=h.max_ports {
            let slot = core::mem::take(&mut h.port_dev[p as usize]);
            if slot != 0 { h.remove(slot); }
        }
        h.pending_ports.clear();
        h.later.clear();
        w32(h.op, r32(h.op) & !(1 | 4));
        wait(|| r32(h.op + 4) & 1 != 0, 100);
        h.off = true;
        crate::drivers::gpu::set_power(&h.pci, 3);
    }
    PENDING_MSC.lock().retain(|(hc, id)| hcs.get(*hc).is_some_and(|h| h.mscs.iter().any(|m| m.id == *id)));
}

/// Does this controller run? (One that is a part of a GPU keeps it awake.)
pub fn runs(d: &super::pci::PciDevice) -> bool { HCS.lock().iter().any(|h| !h.off && (h.pci.bus, h.pci.dev, h.pci.func) == (d.bus, d.dev, d.func)) }

/// Start the controllers again and look at their ports.
pub fn resume() {
    let mut hcs = HCS.lock();
    for i in 0..hcs.len() {
        if !hcs[i].off { continue; }
        let d = hcs[i].pci;
        if crate::drivers::gpu::power_state(&d).unwrap_or(0) != 0 { crate::drivers::gpu::set_power(&d, 0); }
        let Some(mut n) = (unsafe { Hc::start(&d) }) else {
            crate::klog!("xhci {:02x}:{:02x}.{}: does not come back", d.bus, d.dev, d.func);
            continue;
        };
        n.index = i;
        n.urb_seq = hcs[i].urb_seq;
        // what programs still have to fetch
        n.urbs = core::mem::take(&mut hcs[i].urbs);
        for f in core::mem::take(&mut hcs[i].own) { pmm::free(f); }
        hcs[i] = n;
    }
    // Disks have to be there before the programs go on. Everything else is
    // found like something that is plugged in, one port at a time, while they
    // run already. (An empty port never finishes a reset: not tried)
    let disks = !KEPT.lock().is_empty();
    if disks && !hcs.is_empty() { drop_wait(100); }
    for h in hcs.iter_mut().filter(|h| !h.off) {
        for p in 1..=h.max_ports { if disks && h.port_dev[p as usize] == 0 && r32(h.portsc(p)) & CCS != 0 { h.probe_port(p, 0); } }
        w32(h.op, r32(h.op) | 4);
        h.check_at = pit::uptime_ms() + 100;
    }
}

/// Give the disks that are back their old place; true: all are.
pub fn rejoin() -> bool {
    let mut kept = KEPT.lock();
    if kept.is_empty() { return true; }
    let mut hcs = HCS.lock();
    let news = core::mem::take(&mut *PENDING_MSC.lock());
    for (hc, id) in news {
        let mut found = false;
        if let Some(h) = hcs.get_mut(hc) {
            if let Some(mi) = h.mscs.iter().position(|m| m.id == id && !m.gone) {
                let slot = h.mscs[mi].slot;
                let (root, route) = h.devs.iter().find(|d| d.slot == slot).map_or((0, 0), |d| (d.root, d.route));
                let serial = h.mscs[mi].serial.clone();
                let k = kept.iter().position(|k| k.serial == serial && (!serial.is_empty() || (k.hc, k.root, k.route) == (hc, root, route)));
                if let Some(k) = k {
                    let mut size = (0, 0);
                    for lun in 0..h.mscs[mi].luns {
                        for _ in 0..50 {
                            if h.scsi(mi, lun, &[0, 0, 0, 0, 0, 0], true, 0).is_ok() { break; }
                            let _ = h.scsi(mi, lun, &[0x03, 0, 0, 0, 18, 0], true, 18);
                            drop_wait(100);
                        }
                        if let Some(z) = h.capacity(mi, lun) { size = z; if z == kept[k].size { break; } }
                    }
                    if size == kept[k].size {
                        let k = kept.remove(k);
                        // the disk goes on under its number
                        h.mscs[mi].id = k.id;
                        h.mscs[mi].disk = Some(k.disk);
                        found = true;
                    }
                }
            }
        }
        if !found { PENDING_MSC.lock().push((hc, id)); }
    }
    kept.is_empty()
}

/// Those that did not come back are gone.
pub fn give_up() {
    for k in KEPT.lock().drain(..) {
        crate::klog!("usb: disk {} is not there after the suspend", k.serial);
        GONE_DISKS.lock().push(k.disk);
    }
}

impl Hc {
    /// Number of sectors and their size.
    fn capacity(&mut self, mi: usize, lun: u8) -> Option<(u64, usize)> {
        self.scsi(mi, lun, &[0x25, 0, 0, 0, 0, 0, 0, 0, 0, 0], true, 8).ok()?;
        let d = unsafe { core::slice::from_raw_parts(phys_to_virt(self.mscs[mi].data), 32) };
        let (last, bs) = (u32::from_be_bytes([d[0], d[1], d[2], d[3]]) as u64, u32::from_be_bytes([d[4], d[5], d[6], d[7]]));
        if last != 0xFFFF_FFFF { return Some((last + 1, bs as usize)); }
        self.scsi(mi, lun, &[0x9E, 0x10, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 32, 0, 0], true, 32).ok()?;
        let d = unsafe { core::slice::from_raw_parts(phys_to_virt(self.mscs[mi].data), 32) };
        Some((u64::from_be_bytes(d[0..8].try_into().unwrap()) + 1, u32::from_be_bytes([d[8], d[9], d[10], d[11]]) as usize))
    }
}
