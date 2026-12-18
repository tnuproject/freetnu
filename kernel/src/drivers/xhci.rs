//! xHCI (USB 3.x host controller) driver with a USB HID boot-protocol
//! keyboard class driver. Event rings are polled from the timer tick, so no
//! MSI/MSI-X setup is needed. Devices on root-hub ports are enumerated at
//! boot and on hot-plug. Key reports are translated to PS/2 set-1 scancodes
//! and fed to the common keyboard layer (layouts, modifiers, repeat).
use crate::arch::pit;
use crate::drivers::{keyboard, pci};
use crate::mm::{paging::map_phys, phys_to_virt, pmm};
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

#[allow(dead_code)]
struct Hc {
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
                let ports = hc.max_ports;
                for p in 1..=ports {
                    if pit::uptime_ms() - t0 > budget { hc.deferred.push(p); continue; }
                    hc.probe_port(p);
                }
                if !hc.deferred.is_empty() { crate::klog!("xhci: {} port(s) deferred until after boot", hc.deferred.len()); }
                total += hc.kbds.iter().filter(|k| !k.mouse).count();
                HCS.lock().push(hc);
            }
            None => crate::klog!("xhci {:02x}:{:02x}.{}: initialization failed", d.bus, d.dev, d.func),
        }
    }
    total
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
        Some(Hc { mmio, op, rt, db, csz, max_ports, dcbaa, cmd: cmd_ring, ev_phys: ev, ev_idx: 0, ev_cycle: 1, kbds: Vec::new(), port_dev: [0; 256], pending_ports: Vec::new(), deferred: Vec::new() })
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
                self.kbds.retain(|k| k.slot != slot);
                self.port_dev[p as usize] = 0;
                crate::klog!("usb: device on port {} disconnected", p);
            }
        }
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
        match self.wait_for(st, EV_TRANSFER, 300) { Some(ev) => { let c = ev[2] >> 24; c == 1 || c == 13 } None => false }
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
        let speed_name = match speed { 1 => "full", 2 => "low", 3 => "high", 4 => "super", _ => "super+" };
        let Some(ev) = self.command([0, 0, 0, TRB_ENABLE_SLOT << 10]) else { return };
        let slot = (ev[3] >> 24) as u8;
        if self.setup_device(slot, port, speed).is_none() {
            crate::klog!("usb {}-{}: {}-speed device: enumeration failed or not a keyboard", 1, port, speed_name);
            return;
        }
        let kind = if self.kbds.last().map_or(false, |k| k.mouse) { "HID boot mouse" } else { "HID boot keyboard" };
        crate::klog!("usb {}-{}: new {}-speed USB device: {} (slot {})", 1, port, speed_name, kind, slot);
    }

    fn setup_device(&mut self, slot: u8, port: u8, speed: u32) -> Option<()> {
        let out_ctx = pmm::alloc_zeroed()?;
        unsafe { *(phys_to_virt(self.dcbaa) as *mut u64).add(slot as usize) = out_ctx; }
        let input = pmm::alloc_zeroed()?;
        let mut ep0 = Ring::new()?;
        let mps: u32 = match speed { 2 => 8, 1 => 64, 3 => 64, _ => 512 };
        unsafe {
            *self.ctx(input, 0).add(1) = 0b11; // add slot + ep0
            let s = self.ctx(input, 1);
            *s = (speed << 20) | (1 << 27);
            *s.add(1) = (port as u32) << 16;
            let e = self.ctx(input, 2);
            *e.add(1) = (3 << 1) | (4 << 3) | (mps << 16);
            *e.add(2) = (ep0.phys as u32) | 1;
            *e.add(3) = (ep0.phys >> 32) as u32;
            *e.add(4) = 8;
        }
        self.command([input as u32, (input >> 32) as u32, 0, (TRB_ADDRESS_DEVICE << 10) | ((slot as u32) << 24)])?;
        self.port_dev[port as usize] = slot;
        let buf = pmm::alloc_zeroed()?;
        let bv = phys_to_virt(buf);
        // device descriptor (first 8 bytes) to learn the real EP0 max packet size
        if !self.control(slot, &mut ep0, [0x80, 6, 0, 1, 0, 0, 8, 0], buf, 8) { return None; }
        let real_mps = unsafe { *bv.add(7) } as u32;
        if speed <= 3 && real_mps != 0 && real_mps != mps {
            unsafe {
                core::ptr::write_bytes(phys_to_virt(input), 0, 4096);
                *self.ctx(input, 0).add(1) = 0b10;
                *self.ctx(input, 2).add(1) = (3 << 1) | (4 << 3) | (real_mps << 16);
            }
            self.command([input as u32, (input >> 32) as u32, 0, (TRB_EVALUATE_CTX << 10) | ((slot as u32) << 24)])?;
        }
        // full device descriptor: identify WiFi adapters from the BSD tables
        if self.control(slot, &mut ep0, [0x80, 6, 0, 1, 0, 0, 18, 0], buf, 18) {
            let (v, d) = unsafe { (u16::from_le_bytes([*bv.add(8), *bv.add(9)]), u16::from_le_bytes([*bv.add(10), *bv.add(11)])) };
            crate::drivers::wlan::usb_device(v, d, port);
        }
        // configuration descriptor
        if !self.control(slot, &mut ep0, [0x80, 6, 0, 2, 0, 0, 0, 1], buf, 256) { return None; }
        let cfg = unsafe { core::slice::from_raw_parts(bv, 256) };
        let total = (u16::from_le_bytes([cfg[2], cfg[3]]) as usize).min(256);
        let cfg_val = cfg[5];
        let (mut iface, mut ep_addr, mut ep_mps, mut ep_int) = (None, 0u8, 8u32, 10u8);
        let mut cur_kbd = false;
        let mut is_mouse = false;
        let mut i = 0;
        while i + 2 <= total {
            let len = cfg[i] as usize;
            if len < 2 { break; }
            match cfg[i + 1] {
                4 => {
                    cur_kbd = iface.is_none() && cfg[i + 5] == 3 && cfg[i + 6] == 1 && (cfg[i + 7] == 1 || cfg[i + 7] == 2);
                    if cur_kbd { iface = Some(cfg[i + 2]); is_mouse = cfg[i + 7] == 2; }
                }
                5 if cur_kbd && ep_addr == 0 && cfg[i + 2] & 0x80 != 0 && cfg[i + 3] & 3 == 3 => {
                    ep_addr = cfg[i + 2]; ep_mps = (u16::from_le_bytes([cfg[i + 4], cfg[i + 5]]) & 0x7FF) as u32; ep_int = cfg[i + 6];
                }
                _ => {}
            }
            i += len;
        }
        let iface = iface?;
        if ep_addr == 0 { return None; }
        if !self.control(slot, &mut ep0, [0x00, 9, cfg_val, 0, 0, 0, 0, 0], 0, 0) { return None; }
        self.control(slot, &mut ep0, [0x21, 0x0B, 0, 0, iface, 0, 0, 0], 0, 0); // SET_PROTOCOL boot
        self.control(slot, &mut ep0, [0x21, 0x0A, 0, 0, iface, 0, 0, 0], 0, 0); // SET_IDLE 0
        let dci = ((ep_addr & 0xF) * 2 + 1) as u32;
        let ring = Ring::new()?;
        let interval: u32 = if speed >= 3 { (ep_int.clamp(1, 16) - 1) as u32 } else {
            let frames = ep_int.max(1) as u32 * 8; let mut l = 0; while (1u32 << (l + 1)) <= frames { l += 1; } l.clamp(3, 10)
        };
        unsafe {
            core::ptr::write_bytes(phys_to_virt(input), 0, 4096);
            *self.ctx(input, 0).add(1) = 1 | (1 << dci);
            let s = self.ctx(input, 1);
            *s = (speed << 20) | (dci << 27);
            *s.add(1) = (port as u32) << 16;
            let e = self.ctx(input, dci as usize + 1);
            *e = interval << 16;
            *e.add(1) = (3 << 1) | (7 << 3) | (ep_mps << 16);
            *e.add(2) = (ring.phys as u32) | 1;
            *e.add(3) = (ring.phys >> 32) as u32;
            *e.add(4) = ep_mps | (ep_mps << 16);
        }
        self.command([input as u32, (input >> 32) as u32, 0, (TRB_CONFIGURE_EP << 10) | ((slot as u32) << 24)])?;
        let kbuf = pmm::alloc_zeroed()?;
        let mut k = Keyboard { slot, dci: dci as u8, ring, buf_phys: kbuf, prev: [0; 8], repeat_code: 0, repeat_at: 0, port, mouse: is_mouse };
        k.ring.push([kbuf as u32, (kbuf >> 32) as u32, 8, (TRB_NORMAL << 10) | (1 << 5)]);
        w32(self.db + 4 * slot as u64, dci);
        self.kbds.push(k);
        Some(())
    }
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
