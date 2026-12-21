//! xHCI (USB 3.x host controller) driver: devices on root ports and behind
//! USB 2/3 hubs (transaction translators for low/full-speed devices), HID
//! boot-protocol keyboards and mice, mass storage (bulk-only SCSI disks as
//! /dev/sdX). Event rings are polled from the timer tick, so no MSI/MSI-X
//! setup is needed. Devices are enumerated at boot and on hot-plug (root
//! port change events, hub status-change endpoints). Key reports become
//! PS/2 set-1 scancodes for the common keyboard layer (layouts, repeat).
use crate::arch::pit;
use crate::drivers::{keyboard, pci};
use crate::mm::{paging::map_phys, phys_to_virt, pmm};
use alloc::boxed::Box;
use alloc::string::String;
use alloc::vec::Vec;
use core::ptr::{read_volatile, write_volatile};
use spin::Mutex;

const TRB_NORMAL: u32 = 1;
const TRB_SETUP: u32 = 2;
const TRB_DATA: u32 = 3;
const TRB_STATUS: u32 = 4;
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
                write_volatile(&mut (*l)[3], (c & !1) | self.cycle);
            }
            self.idx = 0;
            self.cycle ^= 1;
        }
        at
    }
}

#[allow(dead_code)]
struct Keyboard { slot: u8, dci: u8, ring: Ring, buf_phys: u64, prev: [u8; 8], repeat_code: u16, repeat_at: u64, port: u8, mouse: bool }

#[derive(PartialEq)]
enum Kind { Other, Hid, Hub, Msc }

/// A configured device: where it sits, its control ring, and hub state
#[allow(dead_code)]
struct Dev {
    slot: u8, root: u8, route: u32, depth: u8, speed: u32, parent: u8, pport: u8, tt: (u8, u8),
    ep0: Ring, input: u64, buf: u64, kind: Kind,
    /// hubs: the slot on each port, the port count, the status-change endpoint
    children: [u8; 16], hub_ports: u8, hub_ss: bool, int_ring: Option<Ring>, int_dci: u8, int_changed: bool,
}

/// A bulk-only mass storage interface
#[allow(dead_code)]
struct Msc { id: u32, disk: Option<usize>, slot: u8, iface: u8, in_dci: u8, out_dci: u8, in_addr: u8, out_addr: u8, in_ring: Ring, out_ring: Ring, data: u64, cmd: u64, tag: u32, gone: bool, luns: u8 }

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
    /// ports left for after boot (boot-time enumeration budget exceeded)
    deferred: Vec<u8>,
}
unsafe impl Send for Hc {}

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
    // Boot-time budget: on real machines ports often carry hubs, webcams or
    // Bluetooth radios that are not keyboards; never let them stall the boot.
    let t0 = pit::uptime_ms();
    let budget: u64 = crate::cmdline_arg("xhci_budget").and_then(|v| v.parse().ok()).unwrap_or(2500);
    for d in devs {
        if pit::uptime_ms() - t0 > budget { crate::klog!("xhci {:02x}:{:02x}.{}: skipped (boot budget used)", d.bus, d.dev, d.func); continue; }
        match unsafe { Hc::start(&d) } {
            Some(mut hc) => {
                hc.index = HCS.lock().len();
                let ports = hc.max_ports;
                for p in 1..=ports {
                    if pit::uptime_ms() - t0 > budget { hc.deferred.push(p); continue; }
                    hc.probe_port(p);
                }
                if !hc.deferred.is_empty() { crate::klog!("xhci: {} port(s) deferred until after boot", hc.deferred.len()); }
                total += hc.kbds.iter().filter(|k| !k.mouse).count();
                let (op, idx) = (hc.op, hc.index);
                HCS.lock().push(hc);
                // event ring interrupts: keys and transfers are handled at once
                if crate::drivers::irq::request_msi(&d, "xhci", irq, idx).is_some() { w32(op, r32(op) | 4); } // USBCMD.INTE

            }
            None => crate::klog!("xhci {:02x}:{:02x}.{}: initialization failed", d.bus, d.dev, d.func),
        }
    }
    total
}

/// MSI: the event ring has new entries.
fn irq(i: usize) {
    let Some(mut hcs) = HCS.try_lock() else { return };
    let Some(hc) = hcs.get_mut(i) else { return };
    w32(hc.op + 4, 1 << 3);                      // USBSTS.EINT
    w32(hc.rt + 0x20, r32(hc.rt + 0x20) | 1);    // IMAN.IP (IE kept)
    hc.poll();
}

/// Called from the timer interrupt.
pub fn poll() {
    if let Some(mut hcs) = HCS.try_lock() {
        for hc in hcs.iter_mut() {
            hc.poll();
            // one deferred port per tick, so the system never stalls for long
            if let Some(p) = hc.deferred.pop() { if hc.port_dev[p as usize] == 0 { hc.probe_port(p); } }
        }
    }
}

impl Hc {
    unsafe fn start(d: &pci::PciDevice) -> Option<Hc> {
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
        while xecp != 0 {
            let cap = mmio + xecp;
            let v = r32(cap);
            if v & 0xFF == 1 {
                w32(cap, v | (1 << 24));
                let ok = wait(|| r32(cap) & (1 << 16) == 0, 1000);
                w32(cap + 4, r32(cap + 4) & 0xFFFF_1FEE); // disable SMIs
                crate::klog!("xhci: BIOS handoff {}", if ok { "complete" } else { "timed out (forced)" });
                break;
            }
            let next = (v >> 8) & 0xFF;
            xecp = if next == 0 { 0 } else { xecp + next as u64 * 4 };
        }

        // stop + reset
        w32(op, r32(op) & !1);
        wait(|| r32(op + 4) & 1 != 0, 100);
        w32(op, r32(op) | 2);
        if !wait(|| r32(op) & 2 == 0 && r32(op + 4) & (1 << 11) == 0, 1000) { return None; }

        w32(op + 0x38, max_slots as u32);
        let dcbaa = pmm::alloc_zeroed()?;
        let sp = (((hcs2 >> 21) & 0x1F) << 5) | ((hcs2 >> 27) & 0x1F);
        if sp > 0 {
            let arr = pmm::alloc_zeroed()?;
            for i in 0..sp.min(512) as usize {
                let pg = pmm::alloc_zeroed()?;
                *(phys_to_virt(arr) as *mut u64).add(i) = pg;
            }
            *(phys_to_virt(dcbaa) as *mut u64) = arr;
        }
        w64(op + 0x30, dcbaa);
        let cmd_ring = Ring::new()?;
        w64(op + 0x18, cmd_ring.phys | 1);

        // event ring (one segment) for interrupter 0
        let ev = pmm::alloc_zeroed()?;
        let erst = pmm::alloc_zeroed()?;
        let e = phys_to_virt(erst) as *mut u64;
        *e = ev;
        *(e.add(1)) = RING_TRBS as u64;
        let ir = rt + 0x20;
        w32(ir + 0x08, 1);
        w64(ir + 0x18, ev);
        w64(ir + 0x10, erst);
        w32(ir, r32(ir) | 2); // IE (we still poll)

        w32(op, r32(op) | 1); // run
        if !wait(|| r32(op + 4) & 1 == 0, 1000) { return None; }
        crate::klog!("xhci {:02x}:{:02x}.{}: xHCI {}.{}, {} ports, {} slots, {}-byte contexts",
            d.bus, d.dev, d.func, r32(mmio) >> 24, (r32(mmio) >> 16) & 0xFF, max_ports, max_slots, csz);
        Some(Hc { index: 0, devs: Vec::new(), mscs: Vec::new(), mmio, op, rt, db, csz, max_ports, dcbaa, cmd: cmd_ring, ev_phys: ev, ev_idx: 0, ev_cycle: 1, kbds: Vec::new(), port_dev: [0; 256], pending_ports: Vec::new(), deferred: Vec::new() })
    }

    fn portsc(&self, p: u8) -> u64 { self.op + 0x400 + 0x10 * (p as u64 - 1) }

    fn next_event(&mut self) -> Option<Trb> {
        let p = phys_to_virt(self.ev_phys + (self.ev_idx * 16) as u64) as *const Trb;
        let t = unsafe { read_volatile(p) };
        if t[3] & 1 != self.ev_cycle { return None; }
        self.ev_idx += 1;
        if self.ev_idx == RING_TRBS { self.ev_idx = 0; self.ev_cycle ^= 1; }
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
                    d.int_changed = true;
                    return;
                }
                if let Some(i) = self.kbds.iter().position(|k| k.slot == slot && k.dci == ep) {
                    let code = t[2] >> 24;
                    if code == 1 || code == 13 {
                        let rep: [u8; 8] = unsafe { read_volatile(phys_to_virt(self.kbds[i].buf_phys) as *const [u8; 8]) };
                        if self.kbds[i].mouse {
                            let len = 8 - (t[2] & 0xFF_FFFF).min(8) as usize;
                            crate::drivers::input::mouse(rep[1] as i8 as i32, rep[2] as i8 as i32, if len >= 4 { rep[3] as i8 as i32 } else { 0 }, rep[0] & 7);
                        } else {
                            process_report(&mut self.kbds[i], rep);
                        }
                    }
                    let k = &mut self.kbds[i];
                    k.ring.push([k.buf_phys as u32, (k.buf_phys >> 32) as u32, 8, (TRB_NORMAL << 10) | (1 << 5)]);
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
        while let Some(t) = self.next_event() { self.handle_async(t); n += 1; if n > 64 { break; } }
        // hot-plug: (dis)connections reported by port status change events
        while let Some(p) = self.pending_ports.pop() {
            if p == 0 || p > self.max_ports { continue; }
            let sc = r32(self.portsc(p));
            w32(self.portsc(p), (sc & 0x0E00_C3E0) | (sc & 0x00FE_0000)); // ack change bits
            if sc & 1 != 0 && self.port_dev[p as usize] == 0 && sc & (1 << 17) != 0 { self.probe_port(p); }
            if sc & 1 == 0 && self.port_dev[p as usize] != 0 {
                let slot = self.port_dev[p as usize];
                self.remove(slot);
                self.port_dev[p as usize] = 0;
                crate::klog!("usb: device on port {} disconnected", p);
            }
        }
        self.service_hubs();
        // software typematic repeat
        let now = pit::uptime_ms();
        for k in self.kbds.iter_mut() {
            if k.repeat_code != 0 && now >= k.repeat_at {
                feed(k.repeat_code, false);
                k.repeat_at = now + 33;
            }
        }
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
        if len > 0 { ring.push([buf as u32, (buf >> 32) as u32, len as u32, (TRB_DATA << 10) | if input { 1 << 16 } else { 0 }]); }
        let st = ring.push([0, 0, 0, (TRB_STATUS << 10) | (1 << 5) | if input && len > 0 { 0 } else { 1 << 16 }]);
        w32(self.db + 4 * slot as u64, 1);
        // Only the status stage interrupts on success; an error event for any
        // stage of this endpoint (a STALL halts EP0) ends the request early.
        let start = pit::uptime_us();
        while pit::uptime_us() - start < 300_000 {
            let Some(t) = self.next_event() else { continue };
            let ety = (t[3] >> 10) & 0x3F;
            if ety == EV_TRANSFER && (t[3] >> 24) as u8 == slot && (t[3] >> 16) & 0x1F == 1 {
                let c = t[2] >> 24;
                let ptr = t[0] as u64 | (t[1] as u64) << 32;
                if c == 1 || c == 13 { if ptr == st { return true; } continue; }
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

    fn probe_port(&mut self, port: u8) {
        let psc = self.portsc(port);
        let sc = r32(psc);
        if sc & 1 == 0 { return; }
        // USB3 ports enable themselves; USB2 ports need a reset
        if sc & 2 == 0 || (sc >> 5) & 0xF != 0 {
            w32(psc, (sc & 0x0E00_C3E0) | (1 << 4));
            wait(|| r32(psc) & (1 << 21) != 0, 120);
            let s2 = r32(psc);
            w32(psc, (s2 & 0x0E00_C3E0) | (1 << 21) | (1 << 17));
            pit::udelay(10_000);
        }
        let sc = r32(psc);
        if sc & 2 == 0 { return; }
        let speed = (sc >> 10) & 0xF;
        if let Some(slot) = self.enumerate(port, 0, 0, speed, 0, 0, (0, 0)) { self.port_dev[port as usize] = slot; }
    }

    /// Address a new device and set it up by class. `route`/`depth`: its
    /// place below hubs; `tt`: the high-speed hub (slot, port) translating
    /// for a low/full-speed device.
    fn enumerate(&mut self, root: u8, route: u32, depth: u8, speed: u32, parent: u8, pport: u8, tt: (u8, u8)) -> Option<u8> {
        let speed_name = match speed { 1 => "full", 2 => "low", 3 => "high", 4 => "super", _ => "super+" };
        let ev = self.command([0, 0, 0, TRB_ENABLE_SLOT << 10])?;
        let slot = (ev[3] >> 24) as u8;
        let r = self.setup_device(slot, root, route, depth, speed, parent, pport, tt);
        let place = if route == 0 { alloc::format!("{}", root) } else { alloc::format!("{}.{:x}", root, route) };
        match r {
            Some(kind) => { crate::klog!("usb 1-{}: new {}-speed USB device: {} (slot {})", place, speed_name, kind, slot); Some(slot) }
            None => {
                crate::klog!("usb 1-{}: {}-speed device: enumeration failed", place, speed_name);
                let _ = self.command([0, 0, 0, (TRB_DISABLE_SLOT << 10) | ((slot as u32) << 24)]);
                unsafe { *(phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize) = 0; }
                None
            }
        }
    }

    fn setup_device(&mut self, slot: u8, root: u8, route: u32, depth: u8, speed: u32, parent: u8, pport: u8, tt: (u8, u8)) -> Option<&'static str> {
        let out_ctx = pmm::alloc_zeroed()?;
        unsafe { *(phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize) = out_ctx; }
        let input = pmm::alloc_zeroed()?;
        let ep0 = Ring::new()?;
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
        self.command([input as u32, (input >> 32) as u32, 0, (TRB_ADDRESS_DEVICE << 10) | ((slot as u32) << 24)])?;
        let buf = pmm::alloc_zeroed()?;
        let bv = phys_to_virt(buf);
        let mut dev = Dev { slot, root, route, depth, speed, parent, pport, tt, ep0, input, buf, kind: Kind::Other, children: [0; 16], hub_ports: 0, hub_ss: false, int_ring: None, int_dci: 0, int_changed: false };
        // device descriptor (first 8 bytes) to learn the real EP0 max packet size
        if !self.control(slot, &mut dev.ep0, [0x80, 6, 0, 1, 0, 0, 8, 0], buf, 8) { pmm::free(buf); return None; }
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
            crate::drivers::wlan::usb_device(v, d, root);
        }
        // configuration descriptor (up to a page)
        if !self.control(slot, &mut dev.ep0, [0x80, 6, 0, 2, 0, 0, 9, 0], buf, 9) { return None; }
        let total = (unsafe { u16::from_le_bytes([*bv.add(2), *bv.add(3)]) } as usize).clamp(9, 4096);
        if !self.control(slot, &mut dev.ep0, [0x80, 6, 0, 2, 0, 0, (total & 0xFF) as u8, (total >> 8) as u8], buf, total as u16) { return None; }
        let cfg: Vec<u8> = unsafe { core::slice::from_raw_parts(bv, total) }.to_vec();
        let cfg_val = cfg[5];
        // interfaces we drive: HID boot keyboard/mouse, hub, mass storage (bulk-only SCSI)
        #[derive(Clone, Copy, PartialEq)] enum Want { None, Kbd, Mouse, Hub, Msc }
        let mut want = Want::None;
        let mut in_sel = false; // parsing the endpoints of the chosen interface
        let mut iface = 0u8;
        let mut eps: Vec<(u8, u8, u32, u8, u8)> = Vec::new(); // (address, attributes, max packet, interval, burst)
        let mut i = 0;
        while i + 2 <= cfg.len() {
            let len = cfg[i] as usize;
            if len < 2 || i + len > cfg.len() { break; }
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
        if !self.control(slot, &mut dev.ep0, [0x00, 9, cfg_val, 0, 0, 0, 0, 0], 0, 0) { return None; }
        let r = match want {
            Want::Kbd | Want::Mouse => {
                let &(ep_addr, _, ep_mps, ep_int, _) = eps.iter().find(|e| e.0 & 0x80 != 0 && e.1 == 3)?;
                self.control(slot, &mut dev.ep0, [0x21, 0x0B, 0, 0, iface, 0, 0, 0], 0, 0); // SET_PROTOCOL boot
                self.control(slot, &mut dev.ep0, [0x21, 0x0A, 0, 0, iface, 0, 0, 0], 0, 0); // SET_IDLE 0
                let dci = ((ep_addr & 0xF) * 2 + 1) as u32;
                let ring = Ring::new()?;
                self.configure(&dev, &[(dci, 7, ep_mps, ep_int, 0, ring.phys)], None)?;
                let kbuf = pmm::alloc_zeroed()?;
                let mut k = Keyboard { slot, dci: dci as u8, ring, buf_phys: kbuf, prev: [0; 8], repeat_code: 0, repeat_at: 0, port: root, mouse: want == Want::Mouse };
                k.ring.push([kbuf as u32, (kbuf >> 32) as u32, 8, (TRB_NORMAL << 10) | (1 << 5)]);
                w32(self.db + 4 * slot as u64, dci);
                self.kbds.push(k);
                dev.kind = Kind::Hid;
                if want == Want::Mouse { "HID boot mouse" } else { "HID boot keyboard" }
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
                // the highest LUN (stalls on single-LUN devices: then 0)
                let maxlun = if self.control(slot, &mut dev.ep0, [0xA1, 0xFE, 0, 0, iface, 0, 1, 0], buf, 1) { unsafe { *bv } } else { 0 };
                let id = MSC_ID.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
                self.mscs.push(Msc { id, disk: None, slot, iface, in_dci: in_dci as u8, out_dci: out_dci as u8, in_addr, out_addr, in_ring, out_ring, data, cmd, tag: 1, gone: false, luns: maxlun.min(7) + 1 });
                PENDING_MSC.lock().push((self.index, id));
                dev.kind = Kind::Msc;
                "mass storage"
            }
            Want::None => {
                // not ours (webcam, Bluetooth, audio...): addressed and configured, left alone
                "no driver"
            }
        };
        self.devs.push(dev);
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
                *e.add(4) = if ty & 3 == 3 { mps | (mps << 16) } else { 3072 };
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
        let ttt = if ss { 0 } else { ((chars >> 5) & 3) as u32 };
        self.configure(dev, &[(dci, 7, ep_mps, ep_int, 0, ring.phys)], Some((ports, proto == 2, ttt)))?;
        if ss { self.control(slot, &mut dev.ep0, [0x20, 12, dev.depth, 0, 0, 0, 0, 0], 0, 0); } // SET_HUB_DEPTH
        for p in 1..=ports { self.control(slot, &mut dev.ep0, [0x23, 3, 8, 0, p, 0, 0, 0], 0, 0); } // PORT_POWER
        pit::udelay((pwr as u64 * 2).max(20) * 1000 + 20_000);
        dev.kind = Kind::Hub;
        dev.hub_ports = ports;
        dev.hub_ss = ss;
        dev.int_dci = dci as u8;
        dev.int_ring = Some(ring);
        // every port once now (devices present at plug-in), then on status-change interrupts
        for p in 1..=ports { self.hub_port(dev, p); }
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

    /// Port `p` of a hub changed (or is looked at for the first time)
    fn hub_port(&mut self, dev: &mut Dev, p: u8) {
        let slot = dev.slot;
        let bv = phys_to_virt(dev.buf);
        if !self.control(slot, &mut dev.ep0, [0xA3, 0, 0, 0, p, 0, 4, 0], dev.buf, 4) { crate::klog!("usb: hub {} port {}: GET_STATUS failed", slot, p); return; }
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
        if !connected || dev.children[p as usize] != 0 { return; }
        // reset the port, then it is enabled with the device's speed
        self.control(slot, &mut dev.ep0, [0x23, 3, 4, 0, p, 0, 0, 0], 0, 0);
        let mut st = 0u16;
        for _ in 0..50 {
            pit::udelay(10_000);
            if !self.control(slot, &mut dev.ep0, [0xA3, 0, 0, 0, p, 0, 4, 0], dev.buf, 4) { return; }
            st = unsafe { u16::from_le_bytes([*bv, *bv.add(1)]) };
            let ch = unsafe { u16::from_le_bytes([*bv.add(2), *bv.add(3)]) };
            if st & (1 << 4) == 0 && (ch & (1 << 4) != 0 || st & 2 != 0) { break; }
        }
        let feats: &[u8] = if dev.hub_ss { &[20, 16, 29] } else { &[20, 16] };
        for &feat in feats { self.control(slot, &mut dev.ep0, [0x23, 1, feat, 0, p, 0, 0, 0], 0, 0); }
        if st & 2 == 0 { crate::klog!("usb: hub {} port {}: not enabled after reset (status {:04x})", slot, p, st); return; }
        pit::udelay(10_000); // reset recovery
        let speed = if dev.hub_ss { 4 } else if st & (1 << 9) != 0 { 2 } else if st & (1 << 10) != 0 { 3 } else { 1 };
        // a low/full-speed device behind a high-speed hub talks through the hub's TT
        let tt = if speed <= 2 && dev.speed == 3 { (slot, p) } else { dev.tt };
        let route = dev.route | ((p.min(15) as u32) << (4 * dev.depth as u32));
        if let Some(s) = self.enumerate(dev.root, route, dev.depth + 1, speed, slot, p, tt) { dev.children[p as usize] = s; }
    }

    /// A device went away: its children too, then its slot
    fn remove(&mut self, slot: u8) {
        let Some(i) = self.devs.iter().position(|d| d.slot == slot) else { return };
        let d = self.devs.remove(i);
        for &c in d.children.iter() { if c != 0 { self.remove(c); } }
        self.kbds.retain(|k| k.slot != slot);
        for m in self.mscs.iter_mut().filter(|m| m.slot == slot && !m.gone) {
            m.gone = true;
            if let Some(d) = m.disk { if let Some(mut g) = GONE_DISKS.try_lock() { g.push(d); } }
        }
        self.mscs.retain(|m| !m.gone);
        let _ = self.command([0, 0, 0, (TRB_DISABLE_SLOT << 10) | ((slot as u32) << 24)]);
        unsafe { *(phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize) = 0; }
        pmm::free(d.buf);
    }

    /// Hubs whose status-change endpoint fired: look at their ports
    fn service_hubs(&mut self) {
        let mut i = 0;
        while i < self.devs.len() {
            if !self.devs[i].int_changed { i += 1; continue; }
            let mut dev = self.devs.remove(i);
            dev.int_changed = false;
            let bits = unsafe { u32::from_le_bytes(*(phys_to_virt(dev.buf + 2048) as *const [u8; 4])) };
            for p in 1..=dev.hub_ports { if bits & (1 << p) != 0 { self.hub_port(&mut dev, p); } }
            self.arm_hub(&mut dev);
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
        if let Some(d) = self.devs.iter().position(|d| d.slot == slot) {
            let mut ep0 = core::mem::replace(&mut self.devs[d].ep0, Ring { phys: 0, virt: core::ptr::null_mut(), idx: 0, cycle: 0 });
            self.control(slot, &mut ep0, [0x02, 1, 0, 0, addr, 0, 0, 0], 0, 0);
            self.devs[d].ep0 = ep0;
        }
    }

    /// Queue `len` bytes of the data buffer on an endpoint, one TRB per page
    fn bulk(&mut self, mi: usize, input: bool, phys: u64, len: usize) -> Option<(u32, u32)> {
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
        self.wait_ep(slot, dci, 10_000)
    }

    /// One SCSI command: CBW, data, CSW. Returns the bytes moved.
    fn scsi(&mut self, mi: usize, lun: u8, cdb: &[u8], input: bool, len: usize) -> Result<usize, ()> {
        if self.mscs[mi].gone { return Err(()); }
        let (cmd, data) = (self.mscs[mi].cmd, self.mscs[mi].data);
        let tag = self.mscs[mi].tag;
        self.mscs[mi].tag = tag.wrapping_add(1);
        unsafe {
            let c = phys_to_virt(cmd);
            core::ptr::write_bytes(c, 0, 64);
            core::ptr::copy_nonoverlapping(0x4342_5355u32.to_le_bytes().as_ptr(), c, 4);
            core::ptr::copy_nonoverlapping(tag.to_le_bytes().as_ptr(), c.add(4), 4);
            core::ptr::copy_nonoverlapping((len as u32).to_le_bytes().as_ptr(), c.add(8), 4);
            *c.add(12) = if input { 0x80 } else { 0 };
            *c.add(13) = lun;
            *c.add(14) = cdb.len() as u8;
            core::ptr::copy_nonoverlapping(cdb.as_ptr(), c.add(15), cdb.len().min(16));
        }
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
        let csw = unsafe { core::slice::from_raw_parts(phys_to_virt(cmd + 64), 13) };
        if u32::from_le_bytes([csw[0], csw[1], csw[2], csw[3]]) != 0x5342_5355 || u32::from_le_bytes([csw[4], csw[5], csw[6], csw[7]]) != tag { return Err(()); }
        if csw[12] != 0 { return Err(()); }
        Ok(moved)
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
pub fn service() {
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
                info = Some((lun, last + 1, bs as usize, model, big));
                break;
            }
        }
        match info {
            Some((lun, sectors, bs, model, big)) => {
                crate::drivers::block::register(Box::new(UsbDisk { hc, id, lun, sectors, bs, model, big }), false);
                let n = crate::drivers::block::DISKS.lock().len();
                crate::drivers::block::scan_partitions(n - 1);
                if let Some(h) = HCS.lock().get_mut(hc) { if let Some(m) = h.mscs.iter_mut().find(|m| m.id == id && !m.gone) { m.disk = Some(n - 1); } }
                // still there? (it may have been pulled while we were busy)
                let present = HCS.lock().get(hc).map_or(false, |h| h.mscs.iter().any(|m| m.id == id && !m.gone));
                if !present { crate::drivers::block::remove_disk(n - 1); continue; }
                if crate::cmdline_arg("noautomount").is_none() {
                    for b in crate::drivers::block::volumes_of(n - 1) { crate::fs::volume::automount(b); }
                }
            }
            None => crate::klog!("usb: mass storage device {}: no medium or not a disk", id),
        }
    }
}

fn drop_wait(ms: u64) { let t = pit::uptime_us(); while pit::uptime_us() - t < ms * 1000 { core::hint::spin_loop(); } }

struct UsbDisk { hc: usize, id: u32, lun: u8, sectors: u64, bs: usize, model: String, big: bool }

impl UsbDisk {
    fn rw(&mut self, lba: u64, buf: *mut u8, len: usize, write: bool) -> bool {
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
            let op = if write { if self.big { 0x8A } else { 0x2A } } else if self.big { 0x88 } else { 0x28 };
            let cdb: Vec<u8> = if self.big {
                let mut c = alloc::vec![op, 0];
                c.extend_from_slice(&l.to_be_bytes());
                c.extend_from_slice(&(n as u32).to_be_bytes());
                c.extend_from_slice(&[0, 0]);
                c
            } else {
                let lb = (l as u32).to_be_bytes();
                alloc::vec![op, 0, lb[0], lb[1], lb[2], lb[3], 0, (n >> 8) as u8, n as u8, 0]
            };
            let mut ok = false;
            for _ in 0..3 {
                match h.scsi(mi, self.lun, &cdb, !write, n * self.bs) {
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
    fn write(&mut self, lba: u64, buf: &[u8]) -> bool { self.rw(lba, buf.as_ptr() as *mut u8, buf.len(), true) }
    fn flush(&mut self) -> bool {
        let mut hcs = HCS.lock();
        let Some(h) = hcs.get_mut(self.hc) else { return false };
        let Some(mi) = h.mscs.iter().position(|m| m.id == self.id && !m.gone) else { return false };
        h.scsi(mi, self.lun, &[0x35, 0, 0, 0, 0, 0, 0, 0, 0, 0], true, 0).is_ok()
    }
    fn model(&self) -> String { self.model.clone() }
    fn kind(&self) -> &'static str { "USB" }
}

// ------------------------------------------------------------ HID -> set 1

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

fn process_report(k: &mut Keyboard, rep: [u8; 8]) {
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
