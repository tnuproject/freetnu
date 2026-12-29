//! ACPI AML: the firmware's DSDT and SSDTs loaded into a namespace, so that
//! device methods can be evaluated (_HID, _CRS, _STA, _BST, _LID, _DSM, EC
//! queries, vendor methods such as ASUS ATKD/WMNB). Laptop drivers need it:
//! touchpads (I2C HID addresses and interrupts come from _CRS), batteries,
//! the lid, hotkeys and the keyboard backlight.
//!
//! The interpreter is in aml/vm.rs. The namespace is loaded once the system
//! starts its services (`acpi.aml=1`, or `echo 1 > /sys/firmware/acpi/aml`).
//!
//! Files: /sys/firmware/acpi/aml (state; write 1 to load), /proc/acpi/devices
//! (every device: path, _HID, _CID, _STA), /sys/firmware/acpi/call (write a
//! path such as `\_SB.BAT0._BST`, read the result back; root only).
use alloc::format;
use alloc::string::{String, ToString};
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use spin::Mutex;
use vm::Vm;

#[path = "aml/vm.rs"]
mod vm;

/// A value of the firmware's, as our drivers see it.
#[derive(Debug, Clone)]
pub enum Object {
    Uninitialized,
    Integer(u64),
    String(String),
    Buffer(Vec<u8>),
    Package(Vec<WrappedObject>),
    /// objects of the namespace, by their paths
    Device(String),
    Other(String),
}
pub type WrappedObject = Arc<Object>;

pub static RSDP: AtomicU64 = AtomicU64::new(0);
static STATE: Mutex<String> = Mutex::new(String::new());
static INTERP: Mutex<Option<Vm>> = Mutex::new(None);
static LAST_CALL: Mutex<String> = Mutex::new(String::new());

/// The answers to `_OSI`: what firmware asks to find out for which Windows it
/// should prepare the machine. ("Linux" is not among them, as on Linux.)
fn os_known(s: &[u8]) -> bool {
    matches!(s, b"Windows 2000" | b"Windows 2001" | b"Windows 2001 SP1" | b"Windows 2001 SP2" | b"Windows 2001.1" | b"Windows 2001.1 SP1" | b"Windows 2006" | b"Windows 2006 SP1"
        | b"Windows 2006 SP2" | b"Windows 2006.1" | b"Windows 2009" | b"Windows 2012" | b"Windows 2013" | b"Windows 2015" | b"Windows 2016" | b"Windows 2017" | b"Windows 2017.2"
        | b"Windows 2018" | b"Windows 2018.2" | b"Windows 2019" | b"Windows 2020" | b"Windows 2021" | b"Windows 2022"
        | b"Module Device" | b"Processor Device" | b"3.0 _SCP Extensions" | b"Processor Aggregator Device" | b"Extended Address Space Descriptor")
}

/// The machine, as the interpreter sees it.
pub mod host {
    use crate::arch::cpu::{inb, inl, inw, outb, outl, outw};
    fn virt(a: u64, n: usize) -> *mut u8 { crate::mm::paging::map_phys(a, n as u64, true); crate::mm::phys_to_virt(a) }
    fn good(a: u64, n: usize) -> bool { a >= 0x400 && a.checked_add(n as u64).is_some_and(|e| e < 1 << 46) }
    pub fn now_us() -> u64 { crate::arch::pit::uptime_us() }
    /// The clock without the time that methods slept: nobody waited for them then.
    pub fn worked_us() -> u64 { now_us().wrapping_sub(SLEPT.load(core::sync::atomic::Ordering::Relaxed)) }
    static SLEPT: core::sync::atomic::AtomicU64 = core::sync::atomic::AtomicU64::new(0);
    #[cfg(target_os = "none")]
    pub fn rest(ms: u64) {
        let t = now_us();
        crate::kthread::ksleep(&super::STATE as *const _ as usize, ms, false);
        SLEPT.fetch_add(now_us() - t, core::sync::atomic::Ordering::Relaxed);
    }
    pub fn stall(us: u64) {
        // (where a thread asks, only its processor waits: the interpreter is all it holds, and nobody spins for that)
        #[cfg(target_os = "none")]
        if us >= 5 && crate::drivers::pcipower::gentle() { crate::arch::smp::away(us); return; }
        let end = now_us() + us; while now_us() < end { core::hint::spin_loop(); }
    }
    /// Sleep(ms): for a driver that switches its device on, the others run
    /// meanwhile (see `eval`: nobody else gets at the interpreter then).
    pub fn sleep(ms: u64) {
        #[cfg(target_os = "none")]
        if crate::drivers::pcipower::gentle() { rest(ms + 1); return; }
        stall(ms * 1000)
    }
    pub fn mem_read(a: u64, n: usize) -> u64 {
        if !good(a, n) { return 0; }
        let v = virt(a, n);
        unsafe {
            if a % n as u64 != 0 { return (0..n).fold(0, |x, i| x | (core::ptr::read_volatile(v.add(i)) as u64) << (8 * i)); }
            match n { 1 => core::ptr::read_volatile(v) as u64, 2 => core::ptr::read_volatile(v as *const u16) as u64, 4 => core::ptr::read_volatile(v as *const u32) as u64, _ => core::ptr::read_volatile(v as *const u64) }
        }
    }
    pub fn mem_write(a: u64, n: usize, x: u64) {
        if !good(a, n) { return; }
        let v = virt(a, n);
        unsafe {
            if a % n as u64 != 0 { for i in 0..n { core::ptr::write_volatile(v.add(i), (x >> (8 * i)) as u8); } return; }
            match n { 1 => core::ptr::write_volatile(v, x as u8), 2 => core::ptr::write_volatile(v as *mut u16, x as u16), 4 => core::ptr::write_volatile(v as *mut u32, x as u32), _ => core::ptr::write_volatile(v as *mut u64, x) }
        }
    }
    pub fn io_read(p: u16, n: usize) -> u64 { unsafe { match n { 1 => inb(p) as u64, 2 => inw(p) as u64, 4 => inl(p) as u64, _ => inl(p) as u64 | (inl(p.wrapping_add(4)) as u64) << 32 } } }
    pub fn io_write(p: u16, n: usize, v: u64) { unsafe { match n { 1 => outb(p, v as u8), 2 => outw(p, v as u16), 4 => outl(p, v as u32), _ => { outl(p, v as u32); outl(p.wrapping_add(4), (v >> 32) as u32); } } } }
    pub fn pci_read(b: u8, d: u8, f: u8, off: u64, n: usize) -> u64 {
        if off + n as u64 > 4096 { return !0 >> (64 - 8 * n); }
        (0..n).fold(0, |x, i| { let o = off as u16 + i as u16; x | ((crate::drivers::pci::read_ext(b, d, f, o & !3) >> ((o & 3) * 8)) as u64 & 0xFF) << (8 * i) })
    }
    pub fn pci_write(b: u8, d: u8, f: u8, off: u64, n: usize, v: u64) {
        if off + n as u64 > 4096 { return; }
        let (mut i, end) = (0usize, n);
        while i < end {
            let o = off as u16 + i as u16;
            let (word, sh) = (o & !3, (o & 3) as usize);
            let k = (4 - sh).min(end - i);
            let old = if k == 4 { 0 } else { crate::drivers::pci::read_ext(b, d, f, word) };
            let m = ((!0u32) >> (32 - 8 * k)) << (8 * sh);
            crate::drivers::pci::write_ext(b, d, f, word, old & !m | ((v >> (8 * i)) as u32) << (8 * sh) & m);
            i += k;
        }
    }
    pub fn ec_read(a: u8) -> Option<u8> { super::Ec::get()?.read(a) }
    pub fn ec_write(a: u8, v: u8) -> bool { super::Ec::get().is_some_and(|e| e.write(a, v)) }
    pub fn cmos_read(a: u8) -> u8 { unsafe { outb(0x70, a & 0x7F); inb(0x71) } }
    /// A table by its signature: address and length.
    pub fn table(sig: &[u8]) -> Option<(u64, u64)> {
        super::tables().into_iter().find(|(p, _)| mem_read(*p, 4).to_le_bytes()[..4] == *sig)
    }
}

/// Address and length of every table the firmware lists, the DSDT first.
fn tables() -> Vec<(u64, u64)> {
    let len = |p: u64| host::mem_read(p + 4, 4);
    crate::drivers::acpi::addresses().into_iter().map(|p| (p, len(p))).filter(|(_, l)| (36..=16 << 20).contains(l)).collect()
}

#[cfg(target_os = "none")]
static STACK: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// Run on a stack of its own: firmware nests its terms and methods as it
/// likes, and a kernel stack is small. (Interrupts are off, nothing sleeps.)
fn on_stack<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(target_os = "none")]
    {
        let mut s = STACK.lock();
        if s.is_empty() { *s = alloc::vec![0; 512 * 1024]; }
        let top = (s.as_ptr() as usize + s.len()) & !63;
        struct Job<F, T>(Option<F>, Option<T>);
        extern "C" fn go<F: FnOnce() -> T, T>(j: *mut Job<F, T>) { unsafe { let j = &mut *j; let f = j.0.take().unwrap(); j.1 = Some(f()); } }
        fn entry<F: FnOnce() -> T, T>(_: &Job<F, T>) -> usize { go::<F, T> as *const () as usize }
        let mut j = Job(Some(f), None);
        unsafe { crate::arch::cpu::call_on(top, entry(&j), &raw mut j as usize); }
        return j.1.take().unwrap();
    }
    #[cfg(not(target_os = "none"))]
    f()
}

/// The stack of its own is free again after a failure (guard.rs).
fn free() { #[cfg(target_os = "none")] unsafe { STACK.force_unlock(); } }

static LOADED: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
pub fn loaded() -> bool { LOADED.load(Ordering::Relaxed) }
/// A method sleeps: the interpreter is taken, for a moment.
pub fn busy() -> bool { INTERP.is_locked() }
const BUSY: &str = "the firmware's code is busy";
/// The laptop's thread sleeps in the interpreter while it waits for the embedded controller: whoever can sleep
/// too waits until it is through, instead of hearing that there is no such thing. (So nobody comes here with
/// anything locked.)
fn turn() {
    #[cfg(target_os = "none")]
    for _ in 0..1000 {
        if !busy() || !crate::kthread::can_sleep() { return; }
        crate::kthread::ksleep(&STATE as *const _ as usize, 2, false);
    }
}

// ------------------------------------------------------------------ Embedded Controller

/// The ACPI Embedded Controller (PNP0C09): battery, AC, lid, fan, hotkeys and
/// keyboard backlight on laptops live behind its 256-byte address space.
pub struct Ec { data: u16, cmd: u16 }

const EC_OBF: u8 = 1; // output buffer full
const EC_IBF: u8 = 2; // input buffer full
pub static EC_PORTS: AtomicU32 = AtomicU32::new(0);

impl Ec {
    pub fn get() -> Option<Ec> {
        let p = EC_PORTS.load(Ordering::Relaxed);
        if p == 0 { None } else { Some(Ec { data: p as u16, cmd: (p >> 16) as u16 }) }
    }
    fn status(&self) -> u8 { unsafe { crate::arch::cpu::inb(self.cmd) } }
    fn wait(&self, mask: u8, set: bool) -> bool {
        let from = crate::arch::pit::uptime_us();
        loop {
            if (self.status() & mask != 0) == set { return true; }
            let t = crate::arch::pit::uptime_us() - from;
            if t > 20_000 { return false; }
            // (most answer within a moment; for the others the machine does not stand still)
            #[cfg(target_os = "none")]
            if t > 50 && crate::drivers::pcipower::gentle() { host::rest(1); continue; }
            #[cfg(target_os = "none")]
            if crate::drivers::pcipower::gentle() { crate::arch::smp::away(5); continue; }
            core::hint::spin_loop();
        }
    }
    fn send(&self, port: u16, v: u8) -> bool {
        if !self.wait(EC_IBF, false) { return false; }
        unsafe { crate::arch::cpu::outb(port, v) };
        true
    }
    pub fn read(&self, addr: u8) -> Option<u8> {
        // drain a stale byte
        if self.status() & EC_OBF != 0 { unsafe { crate::arch::cpu::inb(self.data) }; }
        if !self.send(self.cmd, 0x80) || !self.send(self.data, addr) || !self.wait(EC_OBF, true) { return None; }
        Some(unsafe { crate::arch::cpu::inb(self.data) })
    }
    pub fn write(&self, addr: u8, v: u8) -> bool {
        self.send(self.cmd, 0x81) && self.send(self.data, addr) && self.send(self.data, v) && self.wait(EC_IBF, false)
    }
    /// Query an SCI event: returns the _Qxx number, 0 when none is pending.
    pub fn query(&self) -> Option<u8> {
        if self.status() & 0x20 == 0 { return Some(0); } // SCI_EVT
        if !self.send(self.cmd, 0x84) || !self.wait(EC_OBF, true) { return None; }
        Some(unsafe { crate::arch::cpu::inb(self.data) })
    }
}

/// `_CRS` of the EC: the first two I/O port descriptors are data and command/status.
fn ec_ports(crs: &[u8]) -> Option<(u16, u16)> {
    let mut ports = Vec::new();
    let mut i = 0;
    while i < crs.len() {
        let tag = crs[i];
        if tag & 0x80 == 0 {
            let len = (tag & 7) as usize;
            let kind = (tag >> 3) & 0xF;
            if kind == 0x8 && len >= 7 && i + 7 < crs.len() + 1 { ports.push(u16::from_le_bytes([crs[i + 2], crs[i + 3]])); }
            if kind == 0x9 && len >= 3 { ports.push(u16::from_le_bytes([crs[i + 1], crs[i + 2]]) & 0x3FF); }
            if kind == 0xF { break; }
            i += 1 + len;
        } else {
            if i + 2 >= crs.len() { break; }
            i += 3 + u16::from_le_bytes([crs[i + 1], crs[i + 2]]) as usize;
        }
    }
    if ports.len() >= 2 { Some((ports[0], ports[1])) } else { None }
}

/// Find the EC (ECDT first, else the PNP0C09 device's _CRS) and tell the firmware
/// it is usable (_REG(3, 1)): DSDTs gate EC fields on that.
fn setup_ec(i: &mut Vm) {
    for d in i.devices() {
        let dev = i.path(d);
        let is_ec = match i.eval(&format!("{}._HID", dev), Vec::new()).as_deref() { Ok(Object::Integer(v)) => eisa(*v) == "PNP0C09", Ok(Object::String(s)) => s == "PNP0C09", _ => false };
        if !is_ec { continue; }
        let ports = match i.eval(&format!("{}._CRS", dev), Vec::new()).as_deref() { Ok(Object::Buffer(b)) => ec_ports(b), _ => None }.unwrap_or((0x62, 0x66));
        if EC_PORTS.load(Ordering::Relaxed) == 0 {
            EC_PORTS.store(ports.0 as u32 | (ports.1 as u32) << 16, Ordering::Relaxed);
        }
        crate::klog!("acpi: embedded controller {} (data {:#x}, command {:#x})", dev, ports.0, ports.1);
        *EC_PATH.lock() = dev.clone();
        let reg = format!("{}._REG", dev);
        if i.lookup(&reg).is_some() { if let Err(e) = i.eval(&reg, alloc::vec![vm::V::Int(3), vm::V::Int(1)]) { crate::klog!("acpi: {}: {}", reg, e); } }
    }
}

/// The ECDT (EC boot resources): ports before the namespace is up.
fn ecdt_ports() -> Option<(u16, u16)> {
    let (p, len) = host::table(b"ECDT")?;
    if len < 60 { return None; }
    // header 36, EC_CONTROL GAS (12) at 36, EC_DATA GAS (12) at 48: address at +4
    let (cmd, data) = (host::mem_read(p + 40, 8) as u16, host::mem_read(p + 52, 8) as u16);
    if cmd == 0 || data == 0 { None } else { Some((data, cmd)) }
}

/// Load the DSDT and SSDTs and initialize the namespace (_INI, _STA).
pub fn load() -> Result<usize, String> {
    if loaded() { return Ok(count_devices()); }
    if RSDP.load(Ordering::Relaxed) == 0 { return Err("no RSDP from the firmware".into()); }
    crate::klog!("acpi: loading the AML namespace (DSDT, SSDTs)...");
    let all = tables();
    let code = |(p, l): (u64, u64)| -> Vec<u8> { crate::mm::paging::map_phys(p, l, false); unsafe { core::slice::from_raw_parts(crate::mm::phys_to_virt(p).add(36), l as usize - 36) }.to_vec() };
    let is = |t: &(u64, u64), s: &[u8]| host::mem_read(t.0, 4).to_le_bytes()[..4] == *s;
    let Some(dsdt) = all.iter().copied().find(|t| is(t, b"DSDT")) else { return Err("no DSDT".into()) };
    if let Some((d, c)) = ecdt_ports() { EC_PORTS.store(d as u32 | (c as u32) << 16, Ordering::Relaxed); }
    // (a DSDT of revision 1 calculates with 32 bits)
    let mut i = Vm::new(host::mem_read(dsdt.0 + 8, 1) >= 2);
    let t0 = host::now_us();
    crate::guard::run("ACPI", || on_stack(|| {
        for t in core::iter::once(dsdt).chain(all.iter().copied().filter(|t| is(t, b"SSDT"))) {
            if let Err(e) = i.table(&code(t)) { crate::klog!("acpi: table at {:#x}: {}", t.0, e); }
        }
        i.again();
        setup_ec(&mut i);
        i.initialize();
    })).ok_or_else(|| { free(); RSDP.store(0, Ordering::Relaxed); String::from("the interpreter failed on this firmware's code") })?;
    *INTERP.lock() = Some(i);
    LOADED.store(true, Ordering::Relaxed);
    let n = count_devices();
    crate::klog!("acpi: AML namespace loaded, {} devices, {} ms", n, (host::now_us() - t0) / 1000);
    *STATE.lock() = format!("loaded, {} devices\n", n);
    crate::drivers::pciroom::assign();
    crate::drivers::xhci::again();
    crate::drivers::gpu::remember();
    crate::drivers::laptop::probe();
    crate::drivers::thermal::zones();
    if crate::guard::run("digital microphones", crate::drivers::acp::init).is_none() { crate::drivers::sound::let_go(); }
    Ok(n)
}

fn count_devices() -> usize { INTERP.try_lock().map_or(0, |g| g.as_ref().map_or(0, |i| i.devices().len())) }

/// EISA id (compressed integer) to text: 0x0A0CD041 -> "PNP0C0A"
fn eisa(v: u64) -> String {
    let v = (v as u32).swap_bytes();
    let c = |s: u32| (((v >> s) & 0x1F) as u8 + 0x40) as char;
    format!("{}{}{}{:04X}", c(26), c(21), c(16), v & 0xFFFF)
}

pub fn describe(o: &Object, depth: usize) -> String {
    match o {
        Object::Integer(v) => format!("{:#x}", v),
        Object::String(s) => format!("\"{}\"", s),
        Object::Buffer(b) => {
            let mut s = format!("buffer[{}]", b.len());
            for (i, x) in b.iter().take(1024).enumerate() { if i % 16 == 0 { s.push('\n'); s.push_str("    "); } let _ = write!(s, "{:02x} ", x); }
            s
        }
        Object::Package(p) => {
            if depth > 3 { return format!("package[{}]", p.len()); }
            let items: Vec<String> = p.iter().map(|x| describe(x, depth + 1)).collect();
            format!("{{{}}}", items.join(", "))
        }
        Object::Device(p) | Object::Other(p) => p.clone(),
        Object::Uninitialized => String::from("uninitialized"),
    }
}

/// Methods that ran out of time, and how often: the machine stands still
/// while one runs, so the third time it is not called any more.
static SLOW: Mutex<Vec<(String, u8)>> = Mutex::new(Vec::new());

/// Evaluate a path (a method is called with `args`).
pub fn eval(path: &str, args: Vec<WrappedObject>) -> Result<WrappedObject, String> {
    if SLOW.lock().iter().any(|(p, n)| *n >= 2 && p == path) { return Err(String::from("took too long before: not tried again")); }
    turn();
    let Some(mut g) = INTERP.try_lock() else { return Err(String::from(BUSY)) };
    let i = g.as_mut().ok_or("the AML namespace is not loaded")?;
    let args = args.iter().map(|a| Vm::import(a)).collect();
    let Some(r) = crate::guard::run("ACPI", || on_stack(|| i.eval(path, args))) else {
        free();
        SLOW.lock().push((String::from(path), 2));
        return Err(String::from("the interpreter failed: not tried again"));
    };
    if matches!(&r, Err(e) if e == vm::TOO_LONG) {
        let mut s = SLOW.lock();
        match s.iter_mut().find(|(p, _)| p == path) { Some((_, n)) => *n += 1, None => s.push((String::from(path), 1)) }
    }
    r
}

/// Does the path exist in the namespace?
pub fn exists(path: &str) -> bool { turn(); INTERP.try_lock().is_some_and(|g| g.as_ref().is_some_and(|i| i.lookup(path).is_some())) }

/// Evaluate if present: Ok(None) when the object does not exist.
pub fn eval_opt(path: &str, args: Vec<WrappedObject>) -> Result<Option<WrappedObject>, String> {
    turn();
    if busy() { return Err(String::from(BUSY)); }
    if !exists(path) { return Ok(None); }
    eval(path, args).map(Some)
}

pub fn int(v: u64) -> WrappedObject { WrappedObject::new(Object::Integer(v)) }
pub fn package() -> WrappedObject { WrappedObject::new(Object::Package(Vec::new())) }
pub fn buf(b: &[u8]) -> WrappedObject { WrappedObject::new(Object::Buffer(Vec::from(b))) }

/// The path of the EC device (for _Qxx queries)
pub static EC_PATH: Mutex<String> = Mutex::new(String::new());

/// Notify(object, value) executed by AML since the last call, as (device path, value).
pub fn take_notifications() -> Vec<(String, u64)> {
    INTERP.try_lock().and_then(|mut g| g.as_mut().map(|i| core::mem::take(&mut i.notes))).unwrap_or_default()
}

pub fn eval_int(path: &str) -> Option<u64> {
    match &*eval(path, Vec::new()).ok()? { Object::Integer(v) => Some(*v), _ => None }
}

pub fn id_of(path: &str) -> Option<String> {
    match &*eval(path, Vec::new()).ok()? {
        Object::Integer(v) => Some(eisa(*v)),
        Object::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// The paths of all devices, without asking them anything.
pub fn device_paths() -> Vec<String> { turn(); INTERP.try_lock().as_ref().and_then(|g| g.as_ref()).map(|i| i.devices().into_iter().map(|d| i.path(d)).collect()).unwrap_or_default() }

/// The paths of the thermal zones.
pub fn zone_paths() -> Vec<String> { turn(); INTERP.try_lock().as_ref().and_then(|g| g.as_ref()).map(|i| i.zones().into_iter().map(|d| i.path(d)).collect()).unwrap_or_default() }

/// A PCI host bridge: PNP0A03 (PCI) or PNP0A08 (PCI Express)?
pub fn is_pci_root(path: &str) -> bool {
    ["_HID", "_CID"].iter().any(|n| { let p = format!("{}.{}", path, n); exists(&p) && matches!(id_of(&p).as_deref(), Some("PNP0A03" | "PNP0A08")) })
}

/// The number of the first bus below a host bridge.
pub fn bus_of_root(path: &str) -> u8 { eval_int(&format!("{}._BBN", path)).unwrap_or(0) as u8 }

/// The first bus of the host bridge that a device is below. (There may be
/// several: Intel's Core Ultra 200 has its chipset on bus 0x80.)
pub fn root_bus(path: &str) -> u8 {
    let mut p = path;
    while let Some((up, _)) = p.rsplit_once('.') { if is_pci_root(up) { return bus_of_root(up); } p = up; }
    0
}

/// Every device in the namespace with its ids.
pub fn devices() -> Vec<(String, String, String, Option<u64>)> {
    device_paths().into_iter().map(|p| {
        let hid = id_of(&format!("{}._HID", p)).unwrap_or_default();
        let cid = match eval(&format!("{}._CID", p), Vec::new()).ok().as_deref() {
            Some(Object::Integer(v)) => eisa(*v),
            Some(Object::String(s)) => s.clone(),
            Some(Object::Package(l)) => l.iter().filter_map(|x| match &**x { Object::Integer(v) => Some(eisa(*v)), Object::String(s) => Some(s.clone()), _ => None }).collect::<Vec<_>>().join(","),
            _ => String::new(),
        };
        let sta = eval_int(&format!("{}._STA", p));
        (p, hid, cid, sta)
    }).collect()
}

pub fn report() -> String {
    if !loaded() { return String::from("the AML namespace is not loaded (boot with acpi.aml=1, or: echo 1 > /sys/firmware/acpi/aml)\n"); }
    let mut s = String::new();
    for (p, hid, cid, sta) in devices() {
        let _ = writeln!(s, "{:<32} hid={:<10} cid={:<16} sta={}", p, hid, cid, sta.map_or(String::from("-"), |v| format!("{:#x}", v)));
    }
    s
}

// ------------------------------------------------------------------ attribute files

pub const ATTR_AML: u16 = 300;
pub const ATTR_CALL: u16 = 301;

pub fn attr_read(id: u16) -> String {
    match id {
        ATTR_AML => {
            let s = STATE.lock().clone();
            if s.is_empty() { String::from("not loaded\n") } else { s }
        }
        ATTR_CALL => LAST_CALL.lock().clone(),
        _ => String::new(),
    }
}

pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    let t = core::str::from_utf8(data).unwrap_or("").trim().to_string();
    match id {
        ATTR_AML => {
            if t != "1" { return -22; }
            match load() {
                Ok(_) => data.len() as i64,
                Err(e) => { crate::klog!("\x1b[31macpi: {}\x1b[0m", e); *STATE.lock() = format!("error: {}\n", e); -5 }
            }
        }
        ATTR_CALL => {
            // "\_SB.BAT0._BST" or "\_SB.PCI0.LPCB.EC0._Q11 0x1 0x2" (integer arguments)
            let mut w = t.split_whitespace();
            let Some(path) = w.next() else { return -22 };
            let args: Vec<WrappedObject> = w.filter_map(|a| {
                let v = if let Some(h) = a.strip_prefix("0x") { u64::from_str_radix(h, 16).ok() } else { a.parse().ok() };
                v.map(|v| WrappedObject::new(Object::Integer(v)))
            }).collect();
            let r = match eval(path, args) { Ok(o) => describe(&o, 0), Err(e) => format!("error: {}", e) };
            *LAST_CALL.lock() = format!("{} = {}\n", path, r);
            data.len() as i64
        }
        _ => -13,
    }
}

pub fn init_files() {
    use crate::fs::vfs::{self, Device, Kind};
    let _ = vfs::mkdir_p("/sys/firmware/acpi", 0o755, 0, 0);
    let _ = vfs::create("/sys/firmware/acpi/aml", Kind::Dev(Device::Attr(ATTR_AML)), 0o644, 0, 0);
    let _ = vfs::create("/sys/firmware/acpi/call", Kind::Dev(Device::Attr(ATTR_CALL)), 0o600, 0, 0);
}
