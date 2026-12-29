//! Power of PCI devices that can be switched off: the discrete GPU of a
//! laptop, which hangs off a PCI Express port of its own.
//!
//! Three things keep such a device from answering, and all three are undone
//! by `wake`, from the port next to the processor down to the device:
//!
//! - its supply: ACPI names the power resources of every state (_PR0) and
//!   has methods to change it (_PS0). On an Optimus laptop they belong to the
//!   port or to the GPU, and switch a regulator.
//! - the PCI power state in its configuration space (D3hot), of the device
//!   and of the port: nothing passes through a port that sleeps.
//! - its registers: what was without power has forgotten its addresses, the
//!   port its bus numbers and windows. They are saved while the device works
//!   and written back when they are gone.
//!
//! What a device needs afterwards is time: 100 ms before its first
//! configuration access after power came back (PCI Express 5.0, 6.6.1), up to
//! a second until it answers properly.
use super::{aml, pci};
use alloc::collections::BTreeMap;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, Ordering::Relaxed};
use spin::Mutex;

/// Bus, device, function.
pub type At = (u8, u8, u8);

fn rd(a: At, r: u8) -> u32 { pci::read32(a.0, a.1, a.2, r) }
fn wr(a: At, r: u8, v: u32) { pci::write32(a.0, a.1, a.2, r, v) }
/// A driver asks, on behalf of a program: the others go on meanwhile. (Not
/// while the machine goes to sleep or starts: there nobody else may run.)
static GENTLE: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0); // the task
/// The thread `laptop`: it has all the time the embedded controller wants.
pub static PATIENT: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0);
pub fn gentle() -> bool { let p = crate::proc::current_pid(); p != 0 && (GENTLE.load(Relaxed) == p || PATIENT.load(Relaxed) == p) && crate::kthread::can_sleep() }
fn pause(ms: u64) {
    if gentle() { crate::kthread::ksleep(&GENTLE as *const _ as usize, ms + 1, false); } else { super::net::spin_ms(ms) }
}
pub fn gently<R>(f: impl FnOnce() -> R) -> R {
    GENTLE.store(crate::proc::current_pid(), core::sync::atomic::Ordering::Relaxed);
    let r = f();
    GENTLE.store(0, core::sync::atomic::Ordering::Relaxed);
    r
}
fn name(a: At) -> String { format!("{:02x}:{:02x}.{}", a.0, a.1, a.2) }

/// Does somebody answer at this address?
pub fn present(a: At) -> bool { let v = rd(a, 0) & 0xFFFF; v != 0xFFFF && v != 0 }

/// The registers of devices that worked, the first 256 bytes.
static SAVED: Mutex<BTreeMap<At, [u32; 64]>> = Mutex::new(BTreeMap::new());
static PATHS: Mutex<BTreeMap<At, Option<String>>> = Mutex::new(BTreeMap::new());

/// A capability, in the registers `r`.
fn cap_in(r: impl Fn(u8) -> u32, id: u8) -> Option<u8> {
    if r(4) & 1 << 20 == 0 { return None; }
    let mut p = (r(0x34) & 0xFC) as u8;
    for _ in 0..48 {
        if p < 0x40 { return None; }
        let v = r(p);
        if v & 0xFF == id as u32 { return Some(p); }
        p = (v >> 8 & 0xFC) as u8;
    }
    None
}
/// Where a capability is; also of a device that has no power, if it was seen before.
pub fn cap(a: At, id: u8) -> Option<u8> {
    if let Some(s) = SAVED.lock().get(&a) { return cap_in(|r| s[r as usize / 4], id); }
    if present(a) { cap_in(|r| rd(a, r), id) } else { None }
}

fn is_bridge(a: At) -> bool {
    let h = match SAVED.lock().get(&a) { Some(s) => s[3], None => rd(a, 0x0C) };
    h >> 16 & 0x7F == 1
}

/// The functions on the way from the processor to `a`, which is the last.
pub fn chain(a: At) -> Vec<At> {
    let mut v = alloc::vec![a];
    while v[0].0 != 0 && v.len() < 8 {
        let bus = v[0].0;
        let up = pci::DEVICES.lock().iter().map(|d| (d.bus, d.dev, d.func)).find(|b| {
            let s = match SAVED.lock().get(b) { Some(s) => [s[3], s[6]], None => [rd(*b, 0x0C), rd(*b, 0x18)] };
            s[0] >> 16 & 0x7F == 1 && (s[1] >> 8) as u8 == bus
        });
        match up { Some(b) if !v.contains(&b) => v.insert(0, b), _ => break }
    }
    v
}

pub fn is_express(a: At) -> bool { cap(a, 0x10).is_some() }

/// Remember the registers of a device that works, and of the ports above it.
pub fn save(a: At) {
    for x in chain(a) {
        if !present(x) || state(x) != Some(0) { continue; }
        let mut s = [0u32; 64];
        for (i, v) in s.iter_mut().enumerate() { *v = rd(x, i as u8 * 4); }
        // (one that has lost its addresses is not worth remembering)
        if s[4] & !15 == 0 && s[5] == 0 && !(s[3] >> 16 & 0x7F == 1 && s[6] != 0) { continue; }
        SAVED.lock().insert(x, s);
    }
}

/// Write back what the device has forgotten. The command register comes last.
fn restore(a: At) -> bool {
    let Some(s) = SAVED.lock().get(&a).copied() else { return false };
    let bridge = s[3] >> 16 & 0x7F == 1;
    let regs: &[u8] = if bridge { &[0x10, 0x14, 0x18, 0x1C, 0x20, 0x24, 0x28, 0x2C, 0x30] } else { &[0x10, 0x14, 0x18, 0x1C, 0x20, 0x24, 0x30] };
    // (the status half of 0x1C of a bridge changes by itself)
    let keep = |r: u8| if bridge && r == 0x1C { 0xFFFF } else { !0 };
    // (what a driver has switched on since, like bus mastering, is not lost: only
    // a device that had no power, or was reset, has less on than it was saved with)
    let cmd = rd(a, 4);
    if regs.iter().all(|r| rd(a, *r) & keep(*r) == s[*r as usize / 4] & keep(*r)) && s[1] & 7 & !cmd == 0 { return false; }
    wr(a, 4, s[1] & 0xFFFF & !7);
    for r in regs { wr(a, *r, s[*r as usize / 4] & keep(*r)); }
    wr(a, 0x0C, s[3]);
    wr(a, 0x3C, s[15]);
    // PCI Express: device control, link control, their second halves (what is
    // next to them, the status, is cleared by writing ones)
    if let Some(c) = cap(a, 0x10) {
        let v = s[c as usize / 4] >> 16 & 15;
        for (o, second) in [(8u8, false), (0x10, false), (0x28, true), (0x30, true)] {
            if second && v < 2 || c as usize + o as usize > 0xFC { continue; }
            wr(a, c + o, s[(c + o) as usize / 4] & 0xFFFF);
        }
    }
    // where its interrupts go: address and data first, then the switch. (The
    // table of MSI-X is in the device's memory: irq.rs)
    if let Some(c) = cap(a, 5) {
        for o in [4u8, 8, 12] { if c as usize + (o as usize) < 0x100 { wr(a, c + o, s[(c + o) as usize / 4]); } }
        wr(a, c, s[c as usize / 4]);
    }
    if let Some(c) = cap(a, 0x11) { wr(a, c, s[c as usize / 4]); }
    wr(a, 4, (s[1] | cmd & 7) & 0xFFFF);
    true
}

/// A port passes on what its device writes to memory (its interrupts too)
/// only if it may master the bus itself. Firmware leaves that off where it
/// had no use for the device: a laptop's second GPU.
fn pass_on(port: At) {
    let c = rd(port, 4) & 0xFFFF;
    if c != 0xFFFF && c & 6 != 6 { wr(port, 4, c | 6); }
}

/// D0 to D3hot are 0 to 3; 4: no power at all, nobody answers.
/// None: the device has no power states.
pub fn state(a: At) -> Option<u8> {
    let c = cap(a, 1);
    if !present(a) { return if SAVED.lock().contains_key(&a) { Some(4) } else { None }; }
    Some((rd(a, c? + 4) & 3) as u8)
}

fn set_state(a: At, st: u8) {
    if let Some(c) = cap(a, 1) {
        let v = rd(a, c + 4);
        // (bit 15 is cleared by writing a one)
        if v != !0 && v & 3 != st as u32 { wr(a, c + 4, v & 0x7FFC | st as u32); }
    }
}

// ------------------------------------------------------------------ ACPI

/// The ACPI device of a PCI function.
pub fn acpi_path(a: At) -> Option<String> {
    if !aml::loaded() { return None; }
    if let Some(p) = PATHS.lock().get(&a) { return p.clone(); }
    let c = chain(a);
    let paths = aml::device_paths();
    // firmware may have several devices for one address (one for each kind of
    // processor): the best is one that is there, and that has a power switch
    let mut at: Vec<String> = Vec::new();
    // (a host bridge for each root bus; the chain ends at one of them)
    at.extend(paths.iter().filter(|p| aml::is_pci_root(p) && aml::bus_of_root(p) == c[0].0).cloned());
    for x in &c {
        let adr = (x.1 as u64) << 16 | x.2 as u64;
        at = paths.iter().filter(|p| p.rsplit_once('.').is_some_and(|(up, _)| at.iter().any(|a| a == up)))
            .filter(|p| aml::eval_int(&format!("{}._ADR", p)).is_some_and(|v| v == adr || v == adr | 0xFFFF)).cloned().collect();
    }
    let score = |p: &String| {
        let up = p.rsplit_once('.').map_or("", |u| u.0);
        let there = |p: &str| aml::eval_int(&format!("{}._STA", p)).map_or(true, |v| v & 1 != 0) as u32;
        let switch = |p: &str| (aml::exists(&format!("{}._PR0", p)) || aml::exists(&format!("{}._PS0", p))) as u32;
        there(p) * 4 + there(up) * 4 + switch(p) * 2 + switch(up)
    };
    let found = at.into_iter().rev().max_by_key(score);
    PATHS.lock().insert(a, found.clone());
    found
}

/// The power resources a device names for one of its states (_PR0, _PR3).
fn resources(path: &str, list: &str) -> Vec<String> {
    match aml::eval_opt(&format!("{}.{}", path, list), Vec::new()).ok().flatten().as_deref() {
        Some(aml::Object::Package(p)) => p.iter().filter_map(|r| match &**r { aml::Object::Device(r) | aml::Object::Other(r) | aml::Object::String(r) => Some(r.clone()), _ => None }).collect(),
        _ => Vec::new(),
    }
}

/// Switch on what an ACPI device needs to work: the power resources of D0
/// that are off, then _PS0 if it was not in D0. True: something was off.
pub fn acpi_on(path: &str, working: bool, note: &mut dyn FnMut(String)) -> bool {
    let mut switched = false;
    for r in resources(path, "_PR0") {
        if aml::eval_int(&format!("{}._STA", r)) == Some(1) { continue; }
        match aml::eval_opt(&format!("{}._ON", r), Vec::new()) {
            Ok(_) => { note(format!("{} on", r)); switched = true; }
            Err(e) => note(format!("{}._ON: {}", r, e)),
        }
    }
    if switched || !working || aml::eval_int(&format!("{}._PSC", path)).is_some_and(|v| v != 0) {
        if let Err(e) = aml::eval_opt(&format!("{}._PS0", path), Vec::new()) { note(format!("{}._PS0: {}", path, e)); }
    }
    switched
}

/// Take the supply away: _PS3, then every power resource that is on.
fn acpi_off(path: &str, note: &mut dyn FnMut(String)) -> bool {
    let mut list = resources(path, "_PR3");
    for r in resources(path, "_PR0") { if !list.contains(&r) { list.push(r); } }
    if let Err(e) = aml::eval_opt(&format!("{}._PS3", path), Vec::new()) { note(format!("{}._PS3: {}", path, e)); }
    let mut off = false;
    for r in list {
        if aml::eval_int(&format!("{}._STA", r)) == Some(0) { off = true; continue; }
        match aml::eval_opt(&format!("{}._OFF", r), Vec::new()) {
            Ok(_) => { note(format!("{} off", r)); off = true; }
            Err(e) => note(format!("{}._OFF: {}", r, e)),
        }
    }
    off
}

// ------------------------------------------------------------------ on and off

/// Wait until the link below a port is up. Ports that cannot tell: a tenth
/// of a second, if the device behind it is not there yet.
fn wait_link(port: At, below: At) {
    let Some(c) = cap(port, 0x10) else { return };
    let tells = rd(port, c + 0x0C) & 1 << 20 != 0;
    for _ in 0..100 {
        if present(below) { return; }
        if tells && rd(port, c + 0x10) >> 16 & 1 << 13 != 0 { break; }
        pause(10);
    }
    // (100 ms from the link to the first access)
    for _ in 0..10 { if present(below) { return; } pause(10); }
}

/// A device whose supply was taken away did not come back at the first try:
/// from then on supplies are left alone.
static STUBBORN: AtomicBool = AtomicBool::new(false);

/// Does the firmware say that the supply of this device may be taken away?
/// _PR3 names what stays on in D3hot; where it is there, on the device or on
/// its port, switching that off is the state below it (ACPI 6.5, 7.3.11).
pub fn has_switch(a: At) -> bool {
    if STUBBORN.load(Relaxed) || crate::cmdline_arg("d3cold") == Some("off") { return false; }
    let c = chain(a);
    c.len() > 1 && c[c.len() - 2..].iter().filter_map(|x| acpi_path(*x)).any(|p| !resources(&p, "_PR3").is_empty())
}

/// Bring a device to D0, whatever it is in now, with everything on the way to
/// it. Says why if it does not come back.
pub fn wake(a: At) -> Result<(), String> {
    let cold = !present(a) && SAVED.lock().contains_key(&a);
    let first = rouse(a);
    let Err(e) = &first else { return first };
    let c = chain(a);
    let paths: Vec<String> = c[c.len().saturating_sub(2)..].iter().rev().filter_map(|x| acpi_path(*x)).filter(|p| !resources(p, "_PR0").is_empty()).collect();
    if !cold || paths.is_empty() { return first; }
    // off and on once more
    crate::klog!("pci: {}; its supply goes off and on once more", e);
    STUBBORN.store(true, Relaxed);
    for p in paths { acpi_off(&p, &mut |s| crate::klog!("pci: {}: {}", name(a), s)); }
    pause(200);
    rouse(a)
}
fn rouse(a: At) -> Result<(), String> {
    let c = chain(a);
    for (i, &x) in c.iter().enumerate() {
        let was = state(x);
        let mut cold = !present(x);
        if let Some(p) = acpi_path(x) { cold |= acpi_on(&p, was.unwrap_or(0) == 0, &mut |s| crate::klog!("pci: {}: {}", name(x), s)); }
        if cold { pause(100); }
        for _ in 0..100 { if present(x) { break; } pause(10); }
        if !present(x) { return Err(format!("{} does not answer (no power, or its link is down)", name(x))); }
        if state(x).unwrap_or(0) != 0 {
            // out of D3hot a device needs 10 ms, and many take longer
            set_state(x, 0);
            pause(10);
            let mut n = 0;
            while state(x) != Some(0) {
                n += 1;
                if n == 50 { return Err(format!("{} stays in D{}", name(x), state(x).unwrap_or(9))); }
                if n == 20 { set_state(x, 0); }
                pause(10);
            }
        }
        if restore(x) { crate::klog!("pci: {}: registers written back after it was without power", name(x)); }
        if let Some(&below) = c.get(i + 1) { if is_bridge(x) { pass_on(x); wait_link(x, below); } }
    }
    save(a);
    Ok(())
}

/// Put a device to sleep: D3hot. With `cold`, also take the supply of it and
/// of its port away, where ACPI has a switch for that; true if it did.
/// `all`: the functions of the device, the one that is woken first last.
pub fn sleep(all: &[At], cold: bool) -> bool {
    for &x in all { save(x); }
    for &x in all { wr(x, 4, rd(x, 4) & 0xFFFF & !4); set_state(x, 3); }
    pause(10);
    let Some(&a) = all.last() else { return false };
    let c = chain(a);
    if !cold || c.len() < 2 { return false; }
    let port = c[c.len() - 2];
    // (only a port that ACPI can switch on again: a power resource on it or on the device)
    let (dp, pp) = (acpi_path(a), acpi_path(port));
    let has = |p: &Option<String>| p.as_ref().is_some_and(|p| !resources(p, "_PR0").is_empty());
    if !has(&dp) && !has(&pp) { return false; }
    set_state(port, 3);
    pause(10);
    let mut note = |s: String| crate::klog!("pci: {}: {}", name(a), s);
    let mut off = false;
    for p in [dp, pp].into_iter().flatten() { off |= acpi_off(&p, &mut note); }
    off
}

/// Reset one function (function-level reset), if it can: what a driver that
/// failed half way left in it is gone. Its registers are written back.
pub fn reset(a: At) -> bool {
    let Some(c) = cap(a, 0x10) else { return false };
    if rd(a, c + 4) & 1 << 28 == 0 || !present(a) { return false; }
    save(a);
    let cmd = rd(a, 4) & 0xFFFF;
    wr(a, 4, cmd & !7 | 0x400);
    // transactions under way: up to a tenth of a second
    for _ in 0..20 { if rd(a, c + 8) >> 16 & 1 << 5 == 0 { break; } pause(5); }
    wr(a, c + 8, rd(a, c + 8) & 0xFFFF | 1 << 15);
    pause(100);
    for _ in 0..100 { if present(a) { break; } pause(10); }
    if let Some(s) = SAVED.lock().get_mut(&a) { s[1] = s[1] & !0xFFFF | cmd as u32; }
    restore(a);
    crate::klog!("pci: {}: reset{}", name(a), if present(a) { "" } else { ", and it does not answer any more" });
    present(a)
}

/// For /proc/driver/gpu: how the GPU's supply looks to ACPI.
pub fn report(a: At) -> String {
    let mut s = String::new();
    for x in chain(a) {
        let st = match state(x) { Some(4) => String::from("no answer"), Some(n) => format!("D{}", n), None => String::from("-") };
        s.push_str(&format!("power: {} {}", name(x), st));
        if let Some(p) = acpi_path(x) {
            s.push_str(&format!(" {}", p));
            for r in resources(&p, "_PR0") { s.push_str(&format!(" {}={}", r, aml::eval_int(&format!("{}._STA", r)).map_or(String::from("?"), |v| format!("{}", v)))); }
        }
        s.push('\n');
    }
    s
}

// ------------------------------------------------------------------ for driver images

extern "C" fn c_wake(bus: i32, dev: i32, func: i32) -> i32 {
    match gently(|| wake((bus as u8, dev as u8, func as u8))) { Ok(()) => 0, Err(e) => { crate::klog!("pci: {}", e); -5 } }
}
/// A driver does not need its device for now: D3hot, or without its supply if
/// the firmware has a switch for that. All functions of it: `c_wake` wakes the
/// one the driver has, what is beside it (the sound of a GPU's HDMI) is woken by
/// who needs it.
extern "C" fn c_sleep(bus: i32, dev: i32, _func: i32) { gently(|| super::gpu::rest(bus as u8, dev as u8)); }
extern "C" fn c_reset(bus: i32, dev: i32, func: i32) -> i32 { gently(|| reset((bus as u8, dev as u8, func as u8))) as i32 }

/// Evaluate a method or object below the ACPI device of a PCI function
/// (`up`: of the port above it; `child_mask`: of a device below it, by its
/// _ADR; an absolute name is taken as it is). The
/// arguments: `n` integers and, for _DSM, a GUID in front and a buffer (or
/// an integer) behind. The result, as bytes, into `out`: the length, or a
/// negative error.
#[repr(C)]
pub struct Call { guid: *const u8, ints: [u32; 3], n: i32, data: *const u8, len: i32, data_is_int: i32, up: i32, child: u32, child_mask: u32 }
extern "C" fn c_acpi(bus: i32, dev: i32, func: i32, method: *const u8, call: *const Call, out: *mut u8, room: i32) -> i32 {
    let m = unsafe { core::ffi::CStr::from_ptr(method as *const _) }.to_str().unwrap_or("");
    let c = unsafe { &*call };
    let path = if m.starts_with('\\') { String::from(m) } else {
        let ch = chain((bus as u8, dev as u8, func as u8));
        let Some(&x) = ch.len().checked_sub(1 + c.up as usize).and_then(|i| ch.get(i)) else { return -2 };
        let Some(mut p) = acpi_path(x) else { return -2 };
        if c.child_mask != 0 {
            let kid = aml::device_paths().into_iter().find(|k| k.starts_with(&p) && k.as_bytes().get(p.len()) == Some(&b'.')
                && aml::eval_int(&format!("{}._ADR", k)).is_some_and(|v| v as u32 & c.child_mask == c.child));
            match kid { Some(k) => p = k, None => return -2 }
        }
        format!("{}.{}", p, m)
    };
    if !aml::exists(&path) { return -2; }
    let bytes = |p: *const u8, n: usize| if n == 0 { &[][..] } else { unsafe { core::slice::from_raw_parts(p, n) } };
    let mut args = Vec::new();
    if !c.guid.is_null() { args.push(aml::buf(bytes(c.guid, 16))); }
    for i in c.ints.iter().take(c.n as usize) { args.push(aml::int(*i as u64)); }
    if c.data_is_int != 0 { args.push(aml::int(u32::from_le_bytes(bytes(c.data, 4).try_into().unwrap()) as u64)); }
    else if !c.data.is_null() { args.push(aml::buf(bytes(c.data, c.len as usize))); }
    let mut b: Vec<u8> = Vec::new();
    fn flat(o: &aml::Object, b: &mut Vec<u8>) {
        match o {
            aml::Object::Integer(v) => if *v >> 32 != 0 { b.extend(v.to_le_bytes()) } else { b.extend((*v as u32).to_le_bytes()) },
            aml::Object::Buffer(x) => b.extend(x),
            aml::Object::Package(p) => for x in p { flat(x, b); },
            _ => {}
        }
    }
    match aml::eval(&path, args) {
        Ok(o) => flat(&o, &mut b),
        Err(e) => { crate::klog!("acpi: {}: {}", path, e); return -5; }
    }
    if b.len() > room as usize { return -28; }
    unsafe { core::ptr::copy_nonoverlapping(b.as_ptr(), out, b.len()); }
    b.len() as i32
}

extern "C" fn c_rsdp() -> u64 { aml::RSDP.load(core::sync::atomic::Ordering::Relaxed) }
extern "C" fn c_power_source() -> i32 { super::laptop::power_source() }

pub fn export_symbols() {
    crate::kmod::export("freetnu_acpi_rsdp", c_rsdp as *const () as u64);
    crate::kmod::export("freetnu_power_source", c_power_source as *const () as u64);
    crate::kmod::export("freetnu_pci_wake", c_wake as *const () as u64);
    crate::kmod::export("freetnu_pci_sleep", c_sleep as *const () as u64);
    crate::kmod::export("freetnu_pci_reset", c_reset as *const () as u64);
    crate::kmod::export("freetnu_acpi_call", c_acpi as *const () as u64);
}
