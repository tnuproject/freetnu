//! ACPI AML: the firmware's DSDT and SSDTs loaded into a namespace, so that
//! device methods can be evaluated (_HID, _CRS, _STA, _BST, _LID, _DSM, EC
//! queries, vendor methods such as ASUS ATKD/WMNB). Laptop drivers need it:
//! touchpads (I2C HID addresses and interrupts come from _CRS), batteries,
//! the lid, hotkeys and the keyboard backlight.
//!
//! The interpreter is the `acpi` crate's (rust-osdev). Loading it is opt-in
//! while it is new on real firmware: boot with `acpi.aml=1`, or run
//! `echo 1 > /sys/firmware/acpi/aml` (as root) on a running system.
//!
//! Files: /sys/firmware/acpi/aml (state; write 1 to load), /proc/acpi/devices
//! (every device: path, _HID, _CID, _STA), /sys/firmware/acpi/call (write a
//! path such as `\_SB.BAT0._BST`, read the result back; root only).
use acpi::aml::namespace::{AmlName, NamespaceLevelKind};
use acpi::aml::op_region::{OpRegion, RegionHandler, RegionSpace};
use acpi::aml::AmlError;
use acpi::aml::object::{Object, WrappedObject};
use acpi::aml::Interpreter;
use acpi::platform::AcpiPlatform;
use acpi::{AcpiTables, Handle, Handler, PciAddress, PhysicalMapping};
use alloc::format;
use alloc::string::{String, ToString};
use alloc::vec::Vec;
use core::fmt::Write;
use core::ptr::NonNull;
use core::str::FromStr;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

pub static RSDP: AtomicU64 = AtomicU64::new(0);
static STATE: Mutex<String> = Mutex::new(String::new());
static INTERP: Mutex<Option<Interpreter<K>>> = Mutex::new(None);
static LAST_CALL: Mutex<String> = Mutex::new(String::new());
static NEXT_MUTEX: AtomicU32 = AtomicU32::new(1);

#[derive(Clone)]
pub struct K;

fn virt(phys: usize, len: usize) -> *mut u8 {
    crate::mm::paging::map_phys(phys as u64, len.max(1) as u64, true);
    crate::mm::phys_to_virt(phys as u64)
}

impl Handler for K {
    unsafe fn map_physical_region<T>(&self, phys: usize, size: usize) -> PhysicalMapping<Self, T> {
        let v = virt(phys, size);
        PhysicalMapping { physical_start: phys, virtual_start: NonNull::new(v as *mut T).unwrap(), region_length: size, mapped_length: size, handler: self.clone() }
    }
    fn unmap_physical_region<T>(_region: &PhysicalMapping<Self, T>) {}
    fn read_u8(&self, a: usize) -> u8 { unsafe { core::ptr::read_volatile(virt(a, 1)) } }
    fn read_u16(&self, a: usize) -> u16 { unsafe { core::ptr::read_volatile(virt(a, 2) as *const u16) } }
    fn read_u32(&self, a: usize) -> u32 { unsafe { core::ptr::read_volatile(virt(a, 4) as *const u32) } }
    fn read_u64(&self, a: usize) -> u64 { unsafe { core::ptr::read_volatile(virt(a, 8) as *const u64) } }
    fn write_u8(&self, a: usize, v: u8) { unsafe { core::ptr::write_volatile(virt(a, 1), v) } }
    fn write_u16(&self, a: usize, v: u16) { unsafe { core::ptr::write_volatile(virt(a, 2) as *mut u16, v) } }
    fn write_u32(&self, a: usize, v: u32) { unsafe { core::ptr::write_volatile(virt(a, 4) as *mut u32, v) } }
    fn write_u64(&self, a: usize, v: u64) { unsafe { core::ptr::write_volatile(virt(a, 8) as *mut u64, v) } }
    fn read_io_u8(&self, p: u16) -> u8 { unsafe { crate::arch::cpu::inb(p) } }
    fn read_io_u16(&self, p: u16) -> u16 { unsafe { crate::arch::cpu::inw(p) } }
    fn read_io_u32(&self, p: u16) -> u32 { unsafe { crate::arch::cpu::inl(p) } }
    fn write_io_u8(&self, p: u16, v: u8) { unsafe { crate::arch::cpu::outb(p, v) } }
    fn write_io_u16(&self, p: u16, v: u16) { unsafe { crate::arch::cpu::outw(p, v) } }
    fn write_io_u32(&self, p: u16, v: u32) { unsafe { crate::arch::cpu::outl(p, v) } }
    fn read_pci_u8(&self, a: PciAddress, off: u16) -> u8 { (self.read_pci_u32(a, off & !3) >> ((off & 3) * 8)) as u8 }
    fn read_pci_u16(&self, a: PciAddress, off: u16) -> u16 { (self.read_pci_u32(a, off & !3) >> ((off & 2) * 8)) as u16 }
    fn read_pci_u32(&self, a: PciAddress, off: u16) -> u32 {
        if a.segment() != 0 || off > 0xFF { return 0xFFFF_FFFF; }
        crate::drivers::pci::read32(a.bus(), a.device(), a.function(), off as u8)
    }
    fn write_pci_u8(&self, a: PciAddress, off: u16, v: u8) {
        let sh = (off & 3) * 8;
        let old = self.read_pci_u32(a, off & !3);
        self.write_pci_u32(a, off & !3, (old & !(0xFF << sh)) | (v as u32) << sh);
    }
    fn write_pci_u16(&self, a: PciAddress, off: u16, v: u16) {
        let sh = (off & 2) * 8;
        let old = self.read_pci_u32(a, off & !3);
        self.write_pci_u32(a, off & !3, (old & !(0xFFFF << sh)) | (v as u32) << sh);
    }
    fn write_pci_u32(&self, a: PciAddress, off: u16, v: u32) {
        if a.segment() != 0 || off > 0xFF { return; }
        crate::drivers::pci::write32(a.bus(), a.device(), a.function(), off as u8, v)
    }
    fn nanos_since_boot(&self) -> u64 { crate::arch::pit::uptime_us() * 1000 }
    fn stall(&self, us: u64) {
        let end = crate::arch::pit::uptime_us() + us;
        while crate::arch::pit::uptime_us() < end { core::hint::spin_loop(); }
    }
    fn sleep(&self, ms: u64) { self.stall(ms.min(1000) * 1000); }
    fn create_mutex(&self) -> Handle { Handle(NEXT_MUTEX.fetch_add(1, Ordering::Relaxed)) }
    fn acquire(&self, _m: Handle, _timeout: u16) -> Result<(), acpi::aml::AmlError> { Ok(()) } // one CPU, interrupts off in the kernel
    fn release(&self, _m: Handle) {}
}

pub fn loaded() -> bool { INTERP.lock().is_some() }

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
        let end = crate::arch::pit::uptime_us() + 20_000;
        loop {
            if (self.status() & mask != 0) == set { return true; }
            if crate::arch::pit::uptime_us() > end { return false; }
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

struct EcRegion;

impl RegionHandler for EcRegion {
    fn read(&self, region: &OpRegion, offset: usize, length: usize) -> Result<u64, AmlError> {
        let ec = Ec::get().ok_or(AmlError::NoHandlerForRegionAccess(RegionSpace::EmbeddedControl))?;
        let mut v = 0u64;
        for i in 0..length {
            let a = region.base as usize + offset + i;
            let b = ec.read(a as u8).ok_or(AmlError::MutexAcquireTimeout)?;
            v |= (b as u64) << (8 * i);
        }
        Ok(v)
    }
    fn write(&self, region: &OpRegion, offset: usize, length: usize, value: u64) -> Result<(), AmlError> {
        let ec = Ec::get().ok_or(AmlError::NoHandlerForRegionAccess(RegionSpace::EmbeddedControl))?;
        for i in 0..length {
            let a = region.base as usize + offset + i;
            if !ec.write(a as u8, (value >> (8 * i)) as u8) { return Err(AmlError::MutexAcquireTimeout); }
        }
        Ok(())
    }
}

/// The CMOS/RTC address space (some firmware keeps flags there)
struct CmosRegion;

impl RegionHandler for CmosRegion {
    fn read(&self, region: &OpRegion, offset: usize, length: usize) -> Result<u64, AmlError> {
        let mut v = 0u64;
        for i in 0..length {
            let a = (region.base as usize + offset + i) as u8;
            let b = unsafe { crate::arch::cpu::outb(0x70, a & 0x7F); crate::arch::cpu::inb(0x71) };
            v |= (b as u64) << (8 * i);
        }
        Ok(v)
    }
    fn write(&self, _region: &OpRegion, _offset: usize, _length: usize, _value: u64) -> Result<(), AmlError> {
        Ok(()) // never let firmware methods rewrite the clock or the BIOS settings behind our back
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
fn setup_ec(i: &Interpreter<K>) {
    let mut ecs = Vec::new();
    let _ = i.namespace.lock().traverse(|name, level| {
        if matches!(level.kind, NamespaceLevelKind::Device) { ecs.push(name.clone()); }
        Ok(!matches!(level.kind, NamespaceLevelKind::MethodLocals))
    });
    for dev in ecs {
        let hid = |p: &str| i.evaluate(AmlName::from_str(&format!("{}.{}", dev, p)).ok()?, Vec::new()).ok();
        let is_ec = match hid("_HID").as_deref() {
            Some(Object::Integer(v)) => eisa(*v) == "PNP0C09",
            Some(Object::String(s)) => s == "PNP0C09",
            _ => false,
        };
        if !is_ec { continue; }
        let ports = match hid("_CRS").as_deref() { Some(Object::Buffer(b)) => ec_ports(b), _ => None }.unwrap_or((0x62, 0x66));
        if EC_PORTS.load(Ordering::Relaxed) == 0 {
            EC_PORTS.store(ports.0 as u32 | (ports.1 as u32) << 16, Ordering::Relaxed);
        }
        crate::klog!("acpi: embedded controller {} (data {:#x}, command {:#x})", dev, ports.0, ports.1);
        *EC_PATH.lock() = dev.to_string();
        if let Ok(reg) = AmlName::from_str(&format!("{}._REG", dev)) {
            let args = alloc::vec![WrappedObject::new(Object::Integer(3)), WrappedObject::new(Object::Integer(1))];
            if let Err(e) = i.evaluate_if_present(reg, args) { crate::klog!("acpi: {}._REG: {:?}", dev, e); }
        }
    }
}

/// The ECDT (EC boot resources): ports before the namespace is up.
fn ecdt_ports(tables: &AcpiTables<K>) -> Option<(u16, u16)> {
    let (phys, _) = tables.table_headers().find(|(_, h)| h.signature.as_str() == "ECDT")?;
    // header 36, EC_CONTROL GAS (12) at 36, EC_DATA GAS (12) at 48: address at +4
    let b = unsafe { core::slice::from_raw_parts(virt(phys, 60), 60) };
    let cmd = u64::from_le_bytes(b[40..48].try_into().ok()?) as u16;
    let data = u64::from_le_bytes(b[52..60].try_into().ok()?) as u16;
    if cmd == 0 || data == 0 { return None; }
    Some((data, cmd))
}

/// Load the DSDT and SSDTs and initialize the namespace (_INI, _STA).
pub fn load() -> Result<usize, String> {
    if loaded() { return Ok(count_devices()); }
    let rsdp = RSDP.load(Ordering::Relaxed);
    if rsdp == 0 { return Err("no RSDP from the firmware".into()); }
    crate::klog!("acpi: loading the AML namespace (DSDT, SSDTs)...");
    let tables = unsafe { AcpiTables::from_rsdp(K, rsdp as usize) }.map_err(|e| format!("tables: {:?}", e))?;
    if let Some((d, c)) = ecdt_ports(&tables) { EC_PORTS.store(d as u32 | (c as u32) << 16, Ordering::Relaxed); }
    let platform = AcpiPlatform::new(tables, K).map_err(|e| format!("platform: {:?}", e))?;
    let interp = Interpreter::new_from_platform(&platform).map_err(|e| format!("AML: {:?}", e))?;
    interp.install_region_handler(RegionSpace::EmbeddedControl, EcRegion);
    interp.install_region_handler(RegionSpace::SystemCmos, CmosRegion);
    setup_ec(&interp);
    interp.initialize_namespace();
    *INTERP.lock() = Some(interp);
    let n = count_devices();
    crate::klog!("acpi: AML namespace loaded, {} devices", n);
    *STATE.lock() = format!("loaded, {} devices\n", n);
    crate::drivers::laptop::probe();
    Ok(n)
}

fn count_devices() -> usize {
    let g = INTERP.lock();
    let Some(i) = g.as_ref() else { return 0 };
    let mut n = 0;
    let _ = i.namespace.lock().traverse(|_, level| { if matches!(level.kind, NamespaceLevelKind::Device) { n += 1; } Ok(true) });
    n
}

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
            for (i, x) in b.iter().take(64).enumerate() { if i % 16 == 0 { s.push('\n'); s.push_str("    "); } let _ = write!(s, "{:02x} ", x); }
            s
        }
        Object::Package(p) => {
            if depth > 3 { return format!("package[{}]", p.len()); }
            let items: Vec<String> = p.iter().map(|x| describe(x, depth + 1)).collect();
            format!("{{{}}}", items.join(", "))
        }
        Object::Device => String::from("device"),
        Object::Method { .. } | Object::NativeMethod { .. } => String::from("method"),
        Object::Reference { inner, .. } => describe(inner, depth + 1),
        Object::Uninitialized => String::from("uninitialized"),
        other => format!("{:?}", core::mem::discriminant(other)),
    }
}

/// Evaluate a path (a method is called with `args`).
pub fn eval(path: &str, args: Vec<WrappedObject>) -> Result<WrappedObject, String> {
    let g = INTERP.lock();
    let i = g.as_ref().ok_or("the AML namespace is not loaded")?;
    let name = AmlName::from_str(path).map_err(|e| format!("{:?}", e))?;
    i.evaluate(name, args).map_err(|e| format!("{:?}", e))
}

/// Does the path exist in the namespace?
pub fn exists(path: &str) -> bool {
    let g = INTERP.lock();
    let Some(i) = g.as_ref() else { return false };
    let Ok(name) = AmlName::from_str(path) else { return false };
    let r = i.namespace.lock().get(name).is_ok();
    r
}

/// Evaluate if present: Ok(None) when the object does not exist.
pub fn eval_opt(path: &str, args: Vec<WrappedObject>) -> Result<Option<WrappedObject>, String> {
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
    let Some(g) = INTERP.try_lock() else { return Vec::new() };
    let Some(i) = g.as_ref() else { return Vec::new() };
    let pending: Vec<(WrappedObject, u64)> = core::mem::take(&mut *i.notifications.lock());
    if pending.is_empty() { return Vec::new(); }
    let mut out = Vec::new();
    let mut ns = i.namespace.lock();
    for (obj, v) in pending {
        let mut found = None;
        let _ = ns.traverse(|name, level| {
            if found.is_some() { return Ok(false); }
            for (seg, (_, o)) in level.values.iter() {
                if o.same(&obj) {
                    let base = name.to_string();
                    found = Some(if base.ends_with('\\') { format!("\\{}", seg.as_str()) } else { format!("{}.{}", base, seg.as_str()) });
                    return Ok(false);
                }
            }
            Ok(!matches!(level.kind, NamespaceLevelKind::MethodLocals))
        });
        if let Some(p) = found { out.push((p, v)); }
    }
    out
}

pub fn eval_int(path: &str) -> Option<u64> {
    match &*eval(path, Vec::new()).ok()? { Object::Integer(v) => Some(*v), _ => None }
}

fn id_of(path: &str) -> Option<String> {
    match &*eval(path, Vec::new()).ok()? {
        Object::Integer(v) => Some(eisa(*v)),
        Object::String(s) => Some(s.clone()),
        _ => None,
    }
}

/// Every device in the namespace with its ids.
pub fn devices() -> Vec<(String, String, String, Option<u64>)> {
    let paths: Vec<String> = {
        let g = INTERP.lock();
        let Some(i) = g.as_ref() else { return Vec::new() };
        let mut v = Vec::new();
        let _ = i.namespace.lock().traverse(|name, level| {
            if matches!(level.kind, NamespaceLevelKind::Device) { v.push(name.to_string()); }
            Ok(!matches!(level.kind, NamespaceLevelKind::MethodLocals))
        });
        v
    };
    paths.into_iter().map(|p| {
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
