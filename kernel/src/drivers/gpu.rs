//! invidio, kernel side: graphics hardware discovery and the parts of GPU
//! drivers a laptop needs before 3D acceleration.
//!
//! - Every display controller (PCI class 03) is identified: vendor, family
//!   and generation (Intel Gen9 ... Xe, NVIDIA Maxwell ... Blackwell, AMD).
//! - Intel integrated graphics: the panel backlight, as Linux's
//!   `intel_backlight`. The firmware (GOP) has already lit the panel; we drive
//!   its brightness through the PCH PWM (LCD panels) or, for panels that take
//!   their brightness over the eDP AUX channel (most OLED panels), through the
//!   VESA eDP DPCD backlight registers.
//! - A discrete GPU without a driver (NVIDIA on Optimus laptops) can be put in
//!   D3hot through PCI power management, as Linux does for unbound devices
//!   with `power/control = auto`.
//!
//! Files: /sys/class/backlight/intel_backlight/{brightness, max_brightness,
//! actual_brightness, bl_power, type}, /sys/bus/pci/devices/<addr>/power/
//! {control, runtime_status}, and /proc/driver/gpu (a report for invidio).
use crate::drivers::pci::{self, PciDevice};
use crate::drivers::pcipower;
use crate::fs::vfs::{self, Device, Kind};
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use core::fmt::Write;
use core::sync::atomic::{AtomicU8, Ordering};
use spin::Mutex;

pub struct Gpu {
    pub pci: PciDevice,
    pub vendor: &'static str,
    pub family: &'static str,
    /// Intel display generation (9 = Skylake..Comet Lake, 11 = Ice Lake, 12 = Tiger Lake..Raptor Lake, 14+ = Meteor Lake and later)
    pub gen: u8,
    /// the GPU the firmware lit the display with
    pub boot: bool,
    mmio: u64,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Method { None, PwmSpt, PwmCnp, Dpcd { wide: bool } }

struct Backlight { method: Method, max: u32, level: u32, on: bool }

static GPUS: Mutex<Vec<Gpu>> = Mutex::new(Vec::new());
static BL: Mutex<Backlight> = Mutex::new(Backlight { method: Method::None, max: 0, level: 0, on: true });
/// the attribute files under /sys/bus/pci/devices: (gpu index, attribute)
static PM: Mutex<Vec<(usize, u8)>> = Mutex::new(Vec::new());
static NOTES: Mutex<String> = Mutex::new(String::new());

/// What the kernel command line says about graphics drivers
/// (docs/design/graphics.md, section 6).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Policy {
    /// load the driver that matches the hardware
    Auto,
    /// `gfx=safe` or `nomodeset`: stay on the firmware framebuffer
    Safe,
    /// `gfx=NAME`: this driver, whatever the hardware looks like
    Force(&'static str),
}

pub fn policy() -> Policy {
    match crate::cmdline_arg("gfx") {
        Some("safe") | Some("off") | Some("none") => Policy::Safe,
        Some("") | Some("auto") | None => if crate::cmdline_arg("nomodeset").is_some() { Policy::Safe } else { Policy::Auto },
        Some(name) => Policy::Force(name),
    }
}

/// Drivers that attached: (name, the device it runs). Loaded driver images
/// add themselves here; the names appear in /proc/driver/gpu, which is what
/// invidio and the graphical session decide by.
static BOUND: Mutex<Vec<(&'static str, PciDevice)>> = Mutex::new(Vec::new());

fn same(a: &PciDevice, b: &PciDevice) -> bool { (a.bus, a.dev, a.func) == (b.bus, b.dev, b.func) }

/// A driver attached to `d` and drives it from now on.
pub fn bind(name: &'static str, d: &PciDevice) {
    let mut b = BOUND.lock();
    b.retain(|(_, x)| !same(x, d));
    b.push((name, *d));
    drop(b);
    super::gfxsysfs::pci_bound(d, Some(name));
    crate::klog!("gpu: {:02x}:{:02x}.{} bound to {}", d.bus, d.dev, d.func, name);
    super::hdmi::kick();
}

/// The driver of `d` is gone (attach failed or the driver was unloaded).
pub fn unbind(d: &PciDevice) {
    BOUND.lock().retain(|(_, x)| !same(x, d));
    super::gfxsysfs::pci_bound(d, None);
}

pub fn bound_driver(d: &PciDevice) -> Option<&'static str> { BOUND.lock().iter().find(|(_, x)| same(x, d)).map(|(n, _)| *n) }

/// Driver names live as long as the kernel; there is one copy of each.
pub fn static_name(name: &str) -> &'static str {
    static NAMES: Mutex<Vec<&'static str>> = Mutex::new(Vec::new());
    let mut names = NAMES.lock();
    if let Some(x) = names.iter().find(|x| **x == name) { return x; }
    let x: &'static str = alloc::boxed::Box::leak(String::from(name).into_boxed_str());
    names.push(x);
    x
}

/// For driver images: `void freetnu_gpu_bound(int bus, int dev, int func,
/// const char *driver)` when a driver has attached to a device and drives
/// it, `freetnu_gpu_unbound(bus, dev, func)` when it let go.
extern "C" fn c_bound(bus: i32, dev: i32, func: i32, driver: *const u8) {
    let mut n = 0;
    let name = unsafe {
        while !driver.is_null() && n < 32 && *driver.add(n) != 0 { n += 1; }
        if driver.is_null() { return; }
        core::str::from_utf8(core::slice::from_raw_parts(driver, n)).unwrap_or("?")
    };
    let name = static_name(name);
    let found = pci::DEVICES.lock().iter().find(|d| (d.bus as i32, d.dev as i32, d.func as i32) == (bus, dev, func)).copied();
    if let Some(d) = found { bind(name, &d); }
}
extern "C" fn c_unbound(bus: i32, dev: i32, func: i32) {
    let found = pci::DEVICES.lock().iter().find(|d| (d.bus as i32, d.dev as i32, d.func as i32) == (bus, dev, func)).copied();
    if let Some(d) = found { unbind(&d); }
}

pub fn export_symbols() {
    crate::kmod::export("freetnu_gpu_bound", c_bound as usize as u64);
    crate::kmod::export("freetnu_gpu_unbound", c_unbound as usize as u64);
}

/// The image for a PCI device, from /lib/modules/freetnu/modules.pci
/// (`vvvv:dddd name` per line, written with the images at build time).
/// NVIDIA's are not listed one by one: nouveau looks at the chip itself. It
/// has run on a simulated card only, so it is used where someone asked for it:
/// with the package nouveau-firmware (or `gfx=nouveau`), and without NVIDIA's
/// own driver.
fn image_for(d: &PciDevice) -> Option<String> {
    if d.vendor == 0x10DE {
        let theirs = nvidia_runs(d) && crate::cmdline_arg("nvidia") != Some("off") && vfs::lookup(&nvidia_dir(), true).is_ok();
        let asked = vfs::lookup("/lib/firmware/nvidia/tu102", true).is_ok();
        return if theirs || !asked || !crate::kmod::exists("nouveau") { None } else { Some(String::from("nouveau")) };
    }
    let table = crate::kmod::read_table("modules.pci")?;
    let want = format!("{:04x}:{:04x}", d.vendor, d.device);
    core::str::from_utf8(&table).ok()?.lines().find_map(|l| {
        let mut f = l.split_whitespace();
        if f.next()? == want { f.next().map(String::from) } else { None }
    })
}

/// Drivers that nobody has seen work on a real card yet. The one report there
/// is of amdgpu (an Athlon with Vega 3) is of a screen that stood still: they
/// are started where somebody asks for them. A card that is to be tried without being
/// asked for is named here: ATI's Cedar (Radeon HD 5450, 6350, 7350, 8350). If its
/// picture does not come, the next start goes without the driver (gfx-driver.sh).
fn on_request(d: &PciDevice, name: &str) -> bool { matches!(name, "amdgpu" | "radeon") && (choice(name) == Some(false) || (d.vendor, d.device) != (0x1002, 0x68F9)) }

/// Whose drivers are to be tried: `NAME=on` in this file, or `NAME=off`.
const CHOICES: &str = "/etc/gfx.conf";
fn requested(name: &str) -> bool { choice(name) == Some(true) }
fn choice(name: &str) -> Option<bool> { says(core::str::from_utf8(&crate::kmod::read_config(CHOICES)?).unwrap_or(""), name) }
fn says(text: &str, name: &str) -> Option<bool> {
    text.lines().rev().find_map(|l| l.split('#').next()?.split_once('=').filter(|(k, _)| k.trim() == name)).map(|(_, v)| matches!(v.trim(), "on" | "1" | "yes"))
}

/// Load the driver image for the GPU of the display, as the command line
/// allows (`@gfx` written to /proc/sys/kernel/kmod_load, once the root file
/// system is there). Nothing to load is not an error. Whatever goes wrong,
/// the display stays on the firmware framebuffer: nothing is taken from it
/// before a driver has attached.
pub fn load_driver() -> Result<(), i64> {
    let r = load_display_driver();
    load_nvidia();
    rest_unused();
    r
}

/// NVIDIA's driver is for Turing and later: it left Maxwell, Pascal and Volta (GeForce
/// 900 and 10, MX100 to MX350) behind with version 590.
fn nvidia_runs(d: &PciDevice) -> bool { d.vendor == 0x10DE && d.device >= 0x1E00 }

fn nvidia_dir() -> String { format!("/lib/firmware/nvidia/{}", crate::compat::nvidia::VERSION) }

/// The GPU that is not the display's in a laptop with two (Optimus), or an
/// NVIDIA card of its own: NVIDIA's driver runs it if the system has the
/// firmware that belongs to it (package nvidia-driver). Without it nothing
/// is loaded, and the GPU can be powered down.
fn load_nvidia() {
    if matches!(policy(), Policy::Safe) || crate::cmdline_arg("nvidia") == Some("off") { return; }
    let cards: Vec<PciDevice> = GPUS.lock().iter().map(|g| g.pci).filter(|d| d.vendor == 0x10DE).collect();
    if cards.is_empty() { return; }
    // (not woken for nothing: rest_unused switches it off)
    let cards: Vec<PciDevice> = cards.into_iter().filter(|d| { let ok = nvidia_runs(d); if !ok { crate::klog!("gpu: {:04x}:{:04x} ({}) is too old for NVIDIA's driver {}", d.vendor, d.device, nvidia_family(d.device), crate::compat::nvidia::VERSION); } ok }).collect();
    if cards.is_empty() { return; }
    if BOUND.lock().iter().any(|(n, _)| *n == "nouveau") { return; }
    let dir = nvidia_dir();
    if vfs::lookup(&dir, true).is_err() {
        crate::klog!("gpu: an NVIDIA GPU is not used: {} is missing (invidio, or the package nvidia-driver)", dir);
        return;
    }
    if crate::kmod::loaded("nvidia") { return; }
    // it may have been switched off to save energy
    for d in cards { for f in functions(&d) { if let Err(e) = pcipower::wake(at(&f)) { crate::klog!("gpu: cannot wake the NVIDIA GPU: {}", e); } } }
    // NVIDIA's binary resource manager, where its package is installed; the
    // one built from source otherwise, or with nvidia=open
    let object = format!("{}/nv-kernel.o_binary", dir);
    let closed = crate::cmdline_arg("nvidia") != Some("open") && vfs::lookup(&object, true).is_ok();
    if closed && crate::kmod::load_with_object("nvidia", "nvidia-closed", &object).is_ok() { crate::klog!("gpu: the NVIDIA driver uses NVIDIA's binary resource manager"); }
    else if crate::kmod::load("nvidia").is_err() { return; }
    let _ = crate::kmod::load("nvidia-modeset");
}

fn load_display_driver() -> Result<(), i64> {
    let name = match policy() {
        Policy::Safe => { crate::klog!("gpu: safe graphics: no driver image is loaded"); return Ok(()); }
        Policy::Force(n) => String::from(n),
        Policy::Auto => {
            let Some(d) = boot_device().or_else(|| GPUS.lock().first().map(|g| g.pci)) else { return Ok(()) };
            match image_for(&d) {
                Some(n) if on_request(&d, &n) && !requested(&n) => {
                    crate::klog!("gpu: {} is there for {:04x}:{:04x} but has not proved itself on real cards: the display stays on the firmware framebuffer ('{}=on' in {} or gfx={} on the kernel command line tries it)", n, d.vendor, d.device, n, CHOICES, n);
                    return Ok(());
                }
                Some(n) => n,
                None if crate::drivers::virtio::gpu::active() => return Ok(()),
                None => {
                    crate::klog!("gpu: no driver image for {:04x}:{:04x}: the display stays on the firmware framebuffer{}", d.vendor, d.device,
                        if d.vendor == 0x10DE { " (drivers: invidio, or the package nouveau-firmware)" } else { "" });
                    return Ok(());
                }
            }
        }
    };
    if crate::kmod::loaded(&name) { return Ok(()); }
    crate::kmod::load(&name).map_err(|e| {
        crate::klog!("gpu: driver '{}' was not started: the display stays on the firmware framebuffer", name);
        super::virtio::gpu::take_back();
        e
    })
}

/// Driver images that have to do with displays.
pub fn is_image(name: &str) -> bool { name.starts_with("nvidia") || ["drm", "bochs", "virtio_gpu", "amdgpu", "radeon", "nouveau", "i915", "xe"].contains(&name) }

/// The driver failed while it started: the display controllers are kept from
/// interrupting and from reaching memory, and nobody drives them. `nvidia`:
/// it was NVIDIA's driver, the display of another GPU goes on.
pub fn give_up(nvidia: bool) {
    let list: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 3 && (!nvidia || d.vendor == 0x10DE)).copied().collect();
    for d in list {
        super::irq::drop_device(&d);
        let c = pci::read32(d.bus, d.dev, d.func, 4) & 0xffff;
        pci::write32(d.bus, d.dev, d.func, 4, c & !4 | 0x400);
        unbind(&d);
    }
    if !nvidia {
        crate::klog!("gpu: the display stays on the firmware framebuffer");
        crate::compat::gfx::card_down();
        super::virtio::gpu::take_back();
    }
}

/// The display controller the firmware lit the screen with.
pub fn boot_device() -> Option<PciDevice> { GPUS.lock().iter().find(|g| g.boot).map(|g| g.pci) }

fn note(s: &str) { let mut n = NOTES.lock(); n.push_str(s); n.push('\n'); }

// ------------------------------------------------------------------ identification

fn intel_family(id: u16) -> (&'static str, u8) {
    match id {
        0x0042 | 0x0046 => ("Ironlake (Gen5)", 5),
        0x0102 | 0x0106 | 0x010A | 0x0112 | 0x0116 | 0x0122 | 0x0126 => ("Sandy Bridge (Gen6)", 6),
        0x0152 | 0x0156 | 0x015A | 0x0162 | 0x0166 | 0x016A => ("Ivy Bridge (Gen7)", 7),
        0x0155 | 0x0157 | 0x0F30..=0x0F33 => ("Bay Trail (Gen7)", 7),
        0x0402..=0x042E | 0x0A02..=0x0A2E | 0x0C02..=0x0C2E | 0x0D02..=0x0D2E => ("Haswell (Gen7.5)", 7),
        0x1602..=0x163E => ("Broadwell (Gen8)", 8),
        0x22B0..=0x22B3 => ("Braswell (Gen8)", 8),
        0x1900..=0x19FF => ("Skylake (Gen9)", 9),
        0x5900..=0x59FF | 0x87C0 | 0x87CA => ("Kaby Lake (Gen9.5)", 9),
        0x3E90..=0x3EFF => ("Coffee Lake (Gen9.5)", 9),
        0x9B00..=0x9BFF => ("Comet Lake (Gen9.5)", 9),
        0x5A00..=0x5AFF | 0x3184 | 0x3185 => ("Gemini Lake / Apollo Lake", 9),
        0x8A50..=0x8A5F | 0x8A70 | 0x8A71 => ("Ice Lake (Gen11)", 11),
        0x4E50..=0x4E7F => ("Jasper Lake (Gen11)", 11),
        0x9A40..=0x9AFF => ("Tiger Lake (Xe, Gen12)", 12),
        0x4C80..=0x4C9F => ("Rocket Lake (Xe, Gen12)", 12),
        0x4600..=0x46FF => ("Alder Lake (Xe, Gen12)", 12),
        0xA700..=0xA7FF => ("Raptor Lake (Xe, Gen12)", 12),
        0x4905 | 0x4906 | 0x4907 | 0x4908 => ("DG1 (Xe)", 12),
        0x5690..=0x56FF => ("Arc Alchemist (Xe-HPG)", 13),
        0x7D00..=0x7DFF => ("Meteor Lake / Arrow Lake (Xe-LPG)", 14),
        0x6400..=0x64FF => ("Lunar Lake (Xe2)", 20),
        0xE200..=0xE2FF => ("Battlemage (Xe2)", 20),
        0xB080..=0xB0BF => ("Panther Lake (Xe3)", 30),
        0xFD80 | 0xFD81 => ("Wildcat Lake (Xe3)", 30),
        _ => ("unknown Intel GPU", 0),
    }
}

// Fermi shares ranges with Kepler: the exceptions come first
fn nvidia_family(id: u16) -> &'static str {
    match id {
        0x1040..=0x109F | 0x1140..=0x117F | 0x1200..=0x127F => "Fermi",
        0x0FC0..=0x103F | 0x1180..=0x12BF | 0x130B => "Kepler",
        0x15C0..=0x15FF | 0x1720..=0x172F | 0x1B00..=0x1D7F => "Pascal",
        0x1340..=0x143F | 0x1600..=0x17FF => "Maxwell",
        0x1D80..=0x1DFF => "Volta",
        0x1E00..=0x1FFF | 0x2180..=0x21FF => "Turing",
        0x2300..=0x23FF => "Hopper",
        0x2000..=0x20FF | 0x2200..=0x25FF => "Ampere",
        0x2600..=0x28FF => "Ada Lovelace",
        0x2900..=0x2FFF | 0x3180..=0x31FF | 0x3340..=0x337F => "Blackwell",
        _ => "unknown NVIDIA GPU",
    }
}

// invidio names the chips one by one (data/gpus.tbl)
fn amd_family(id: u16) -> &'static str {
    match id {
        0x68E0..=0x68FF => "Cedar (TeraScale 2, Radeon HD 5400 to 8350)",
        0x68C0..=0x68DF => "Redwood (TeraScale 2)",
        0x68A0..=0x68BF => "Juniper (TeraScale 2)",
        0x6880..=0x689F => "Cypress (TeraScale 2)",
        0x6760..=0x677F => "Caicos (TeraScale 2, Radeon HD 6450 to 8490)",
        0x6740..=0x675F => "Turks (TeraScale 2)",
        0x15D8 | 0x15DD | 0x15E7 | 0x1636 | 0x1638 | 0x164C => "Raven / Renoir / Cezanne (Vega, integrated)",
        0x15BF | 0x15C8 | 0x164F | 0x1900..=0x190F => "Phoenix / Hawk Point (RDNA3, integrated)",
        0x7310..=0x737F | 0x73A0..=0x73EF | 0x73F1..=0x73FF | 0x7420..=0x743F => "Navi 1x/2x (RDNA, RDNA2)",
        0x73F0 | 0x7440..=0x749F => "Navi 3x (RDNA3)",
        0x7550..=0x759F => "Navi 4x (RDNA4)",
        _ => "AMD GPU",
    }
}

// ------------------------------------------------------------------ Intel registers

impl Gpu {
    fn rd(&self, r: u32) -> u32 { unsafe { core::ptr::read_volatile((self.mmio + r as u64) as *const u32) } }
    fn wr(&self, r: u32, v: u32) { unsafe { core::ptr::write_volatile((self.mmio + r as u64) as *mut u32, v) } }
}

// PCH backlight PWM. SPT/KBP (Gen9): CTL2 = period << 16 | duty.
// CNP and later (Gen9.5 with 300-series PCH, Gen11, Gen12): CTL / FREQ / DUTY.
const BLC_CTL1: u32 = 0xC8250;
const BLC_CTL2_FREQ: u32 = 0xC8254;
const BLC_DUTY: u32 = 0xC8258;
const BLC_ENABLE: u32 = 1 << 31;

// eDP AUX channel A (Gen9 .. Gen12)
const AUX_CTL: u32 = 0x64010;
const AUX_DATA: u32 = 0x64014;
const AUX_BUSY: u32 = 1 << 31;
const AUX_DONE: u32 = 1 << 30;
const AUX_TIMEOUT: u32 = 1 << 28;
const AUX_RX_ERR: u32 = 1 << 25;
// Gen11+: the AUX A power well (driver request register)
const PWR_WELL_CTL_AUX2: u32 = 0x45444;
const PWR_WELL_CTL_AUX1: u32 = 0x45440;

fn aux_xfer(g: &Gpu, msg: &[u8], reply: &mut [u8; 20]) -> Option<usize> {
    for _ in 0..5 {
        // wait until the channel is idle
        let mut n = 0;
        while g.rd(AUX_CTL) & AUX_BUSY != 0 { n += 1; if n > 100_000 { return None; } core::hint::spin_loop(); }
        for i in 0..5 {
            let mut w = [0u8; 4];
            for (j, b) in w.iter_mut().enumerate() { *b = *msg.get(i * 4 + j).unwrap_or(&0); }
            g.wr(AUX_DATA + 4 * i as u32, u32::from_be_bytes(w));
        }
        // timeout 4 ms (Gen11+ encoding; 1.6 ms on Gen9), fw sync 18, sync 32 pulses
        let ctl = AUX_BUSY | AUX_DONE | AUX_TIMEOUT | (3 << 26) | AUX_RX_ERR | ((msg.len() as u32) << 20) | ((18 - 1) << 5) | (32 - 1);
        g.wr(AUX_CTL, ctl);
        let start = crate::arch::pit::uptime_us();
        let mut st;
        loop {
            st = g.rd(AUX_CTL);
            if st & AUX_BUSY == 0 { break; }
            if crate::arch::pit::uptime_us() - start > 10_000 { break; }
            core::hint::spin_loop();
        }
        g.wr(AUX_CTL, st | AUX_DONE | AUX_TIMEOUT | AUX_RX_ERR); // write-1-to-clear
        if st & AUX_BUSY != 0 || st & (AUX_TIMEOUT | AUX_RX_ERR) != 0 || st & AUX_DONE == 0 { continue; }
        let len = ((st >> 20) & 0x1F) as usize;
        for i in 0..5 {
            let w = g.rd(AUX_DATA + 4 * i as u32).to_be_bytes();
            reply[i * 4..i * 4 + 4].copy_from_slice(&w);
        }
        // AUX_ACK = 0 in the high nibble; DEFER: try again
        match reply[0] >> 4 { 0 => return Some(len.min(20)), 2 => { crate::drivers::net::spin_ms(1); continue; } _ => return None }
    }
    None
}

fn dpcd_read(g: &Gpu, addr: u32, out: &mut [u8]) -> bool {
    let n = out.len().min(16);
    let msg = [0x90 | ((addr >> 16) & 0xF) as u8, (addr >> 8) as u8, addr as u8, (n - 1) as u8];
    let mut r = [0u8; 20];
    match aux_xfer(g, &msg, &mut r) {
        Some(len) if len > n => { out[..n].copy_from_slice(&r[1..1 + n]); true }
        _ => false,
    }
}

fn dpcd_write(g: &Gpu, addr: u32, data: &[u8]) -> bool {
    let mut msg = Vec::from([0x80 | ((addr >> 16) & 0xF) as u8, (addr >> 8) as u8, addr as u8, (data.len() - 1) as u8]);
    msg.extend_from_slice(&data[..data.len().min(16)]);
    let mut r = [0u8; 20];
    aux_xfer(g, &msg, &mut r).is_some()
}

/// Gen11+: make sure the AUX A power well is on (the firmware used it to
/// light the panel, but may have dropped its request since).
fn aux_power(g: &Gpu) {
    if g.gen < 11 { return; }
    let st = g.rd(PWR_WELL_CTL_AUX1) | g.rd(PWR_WELL_CTL_AUX2);
    if st & 1 != 0 { return; }
    g.wr(PWR_WELL_CTL_AUX2, g.rd(PWR_WELL_CTL_AUX2) | 2);
    let start = crate::arch::pit::uptime_us();
    while g.rd(PWR_WELL_CTL_AUX2) & 1 == 0 && crate::arch::pit::uptime_us() - start < 2000 { core::hint::spin_loop(); }
}

fn intel_backlight(g: &Gpu) {
    let mut bl = BL.lock();
    // 1. PCH PWM, if the firmware enabled it
    let ctl = g.rd(BLC_CTL1);
    if ctl & BLC_ENABLE != 0 {
        if g.gen >= 11 || g.pci.device >= 0x3E90 && g.pci.device <= 0x3EFF || (0x9B00..=0x9BFF).contains(&g.pci.device) {
            let (freq, duty) = (g.rd(BLC_CTL2_FREQ), g.rd(BLC_DUTY));
            note(&format!("pwm (CNP+): ctl {:#010x} freq {} duty {}", ctl, freq, duty));
            if freq > 0 && duty <= freq { *bl = Backlight { method: Method::PwmCnp, max: freq, level: duty, on: true }; return; }
        }
        let v = g.rd(BLC_CTL2_FREQ);
        let (freq, duty) = (v >> 16, v & 0xFFFF);
        note(&format!("pwm (SPT): ctl {:#010x} freq {} duty {}", ctl, freq, duty));
        if freq > 0 && duty <= freq { *bl = Backlight { method: Method::PwmSpt, max: freq, level: duty, on: true }; return; }
    } else {
        note(&format!("pwm: disabled (ctl {:#010x})", ctl));
    }
    // 2. VESA eDP backlight over the AUX channel (OLED panels)
    if g.gen < 9 || g.gen >= 14 { note("aux: not supported on this generation yet"); return; }
    aux_power(g);
    let mut caps = [0u8; 4];
    if !dpcd_read(g, 0x700, &mut caps) { note("aux: no answer from the panel on AUX A"); return; }
    note(&format!("aux: eDP DPCD 0x700 = {:02x} {:02x} {:02x} {:02x}", caps[0], caps[1], caps[2], caps[3]));
    let mut intel = [0u8; 4];
    if dpcd_read(g, 0x340, &mut intel) { note(&format!("aux: DPCD 0x340 (Intel HDR TCON) = {:02x} {:02x} {:02x} {:02x}", intel[0], intel[1], intel[2], intel[3])); }
    // 0x701 bit 2: BACKLIGHT_AUX_ENABLE_CAP; 0x702 bit 1: BRIGHTNESS_AUX_SET_CAP, bit 2: 16-bit brightness
    let aux_set = caps[2] & 0x02 != 0;
    if !aux_set { note("aux: the panel does not take its brightness over AUX (VESA)"); return; }
    let wide = caps[2] & 0x04 != 0;
    let mut cur = [0u8; 4];
    let _ = dpcd_read(g, 0x720, &mut cur);
    note(&format!("aux: DPCD 0x720 = {:02x} {:02x} {:02x} {:02x}", cur[0], cur[1], cur[2], cur[3]));
    let max = if wide { 0xFFFF } else { 0xFF };
    let level = if wide { (cur[2] as u32) << 8 | cur[3] as u32 } else { cur[2] as u32 };
    *bl = Backlight { method: Method::Dpcd { wide }, max, level: if level == 0 { max } else { level }, on: true };
}

fn apply(level: u32) -> bool {
    let gpus = GPUS.lock();
    let Some(g) = gpus.iter().find(|g| g.pci.vendor == 0x8086 && g.mmio != 0) else { return false };
    let mut bl = BL.lock();
    let level = level.min(bl.max);
    let ok = match bl.method {
        Method::None => false,
        Method::PwmCnp => { g.wr(BLC_DUTY, level); true }
        Method::PwmSpt => { let v = g.rd(BLC_CTL2_FREQ); g.wr(BLC_CTL2_FREQ, (v & 0xFFFF_0000) | level); true }
        Method::Dpcd { wide } => {
            // DPCD brightness mode (0x721 = 2), then the level (MSB first)
            let _ = dpcd_write(g, 0x721, &[0x02]);
            if wide { dpcd_write(g, 0x722, &[(level >> 8) as u8, level as u8]) } else { dpcd_write(g, 0x722, &[level as u8]) }
        }
    };
    if ok { bl.level = level; }
    ok
}

// ------------------------------------------------------------------ PCI power management

fn at(d: &PciDevice) -> pcipower::At { (d.bus, d.dev, d.func) }

/// 0 to 3: D0 to D3hot; 4: without power (D3cold).
pub fn power_state(d: &PciDevice) -> Option<u8> { pcipower::state(at(d)) }

/// The device alone, without what is above it. True if it is in that state now.
pub fn set_power(d: &PciDevice, state: u8) -> bool {
    if state == 0 {
        if let Err(e) = pcipower::wake(at(d)) { crate::klog!("pci: {}", e); return false; }
        return true;
    }
    pcipower::sleep(&[at(d)], false);
    power_state(d) == Some(state)
}

/// The GPUs work now, or did when the system started: their registers, and
/// those of the ports they hang off, are remembered.
pub fn remember() {
    let list: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|d| d.class == 3).copied().collect();
    for d in list { for f in functions(&d) { pcipower::save(at(&f)); } }
}

/// Whether switching a GPU off may take its supply away as well
/// (power/d3cold_allowed): 0 no, 1 yes, 2 if the firmware says it can.
static COLD: AtomicU8 = AtomicU8::new(2);
fn cold(d: &PciDevice) -> bool {
    match COLD.load(Ordering::Relaxed) { 0 => false, 1 => true, _ => pcipower::has_switch(at(d)) }
}

/// Put a GPU that nobody uses to sleep, with the functions beside it (the
/// sound of its HDMI output). It stays awake if a USB controller on it (USB-C
/// of some GPUs) is in use. What it is in then: 3 D3hot, 4 without its supply.
pub fn rest(bus: u8, dev: u8) -> u8 {
    // the function that is woken first goes last
    let mut f: Vec<PciDevice> = pci::DEVICES.lock().iter().filter(|x| x.bus == bus && x.dev == dev).copied().collect();
    f.sort_by_key(|x| core::cmp::Reverse(x.func));
    let Some(d) = f.last().copied() else { return 0 };
    if f.iter().any(|x| (x.class, x.subclass) == (0x0C, 3) && super::xhci::runs(x)) { return power_state(&d).unwrap_or(0); }
    if power_state(&d) == Some(4) { return 4; }
    let f: Vec<pcipower::At> = f.iter().map(at).collect();
    if pcipower::sleep(&f, cold(&d)) { 4 } else { power_state(&d).unwrap_or(0) }
}

/// A GPU of its own (not the one of the display, and not a part of the
/// processor) that no driver has taken: nobody will use it, but left alone it
/// draws several watts and warms the machine, awake and asleep. It is switched
/// off; a driver that comes later wakes it, and so does `power/control = on`.
fn rest_unused() {
    if matches!(policy(), Policy::Safe) || crate::cmdline_arg("gpu.rest") == Some("off") { return; }
    let list: Vec<(PciDevice, String)> = {
        let g = GPUS.lock();
        if !g.iter().any(|g| g.boot) { return; }
        g.iter().filter(|g| !g.boot && g.pci.bus != 0 && bound_driver(&g.pci).is_none()).map(|g| (g.pci, format!("{} {}", g.vendor, g.family))).collect()
    };
    if list.is_empty() { return; }
    crate::kthread::spawn("gpurest", move || {
        for (d, what) in list {
            if bound_driver(&d).is_some() || power_state(&d) != Some(0) { continue; }
            let st = pcipower::gently(|| rest(d.bus, d.dev));
            crate::klog!("gpu: {:02x}:{:02x}.{} ({}) is not used: {}", d.bus, d.dev, d.func, what,
                match st { 4 => "switched off (D3cold)", 3 => "powered down (D3hot)", _ => "it does not power down" });
        }
    });
}

/// May this display controller sleep while the machine does? Yes if its
/// driver has put its state away before (they all do when they are told), and
/// if there is none and the picture does not come from it. NVIDIA's own
/// driver does it itself.
pub fn may_sleep(d: &PciDevice) -> bool {
    match bound_driver(d) {
        Some("i915" | "xe" | "nouveau") => true,
        Some(_) => false,
        None => d.bus != 0 && GPUS.lock().iter().any(|g| g.boot && !(g.pci.bus == d.bus && g.pci.dev == d.dev)),
    }
}

/// The functions of a GPU's PCI device (the GPU and its HDMI audio).
fn functions(d: &PciDevice) -> Vec<PciDevice> {
    pci::DEVICES.lock().iter().filter(|x| x.bus == d.bus && x.dev == d.dev).copied().collect()
}

// ------------------------------------------------------------------ files

const ATTR_BRIGHTNESS: u16 = 0; const ATTR_MAX: u16 = 1; const ATTR_ACTUAL: u16 = 2; const ATTR_BLPOWER: u16 = 3; const ATTR_TYPE: u16 = 4;
const ATTR_PM: u16 = 100;

pub fn attr_read(id: u16) -> String {
    match id {
        ATTR_BRIGHTNESS | ATTR_ACTUAL => format!("{}\n", BL.lock().level),
        ATTR_MAX => format!("{}\n", BL.lock().max),
        ATTR_BLPOWER => format!("{}\n", if BL.lock().on { 0 } else { 4 }),
        ATTR_TYPE => String::from("raw\n"),
        n if n >= ATTR_PM => {
            let pm = PM.lock();
            let Some(&(gi, a)) = pm.get((n - ATTR_PM) as usize) else { return String::new() };
            let gpus = GPUS.lock();
            let Some(g) = gpus.get(gi) else { return String::new() };
            let st = power_state(&g.pci);
            match a {
                0 => String::from(if matches!(st, Some(3 | 4)) { "auto\n" } else { "on\n" }),
                2 => format!("{}\n", cold(&g.pci) as u8),
                _ => String::from(match st { Some(0) => "active\n", Some(3 | 4) => "suspended\n", Some(_) => "suspending\n", None => "unsupported\n" }),
            }
        }
        _ => String::new(),
    }
}

pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    let s = core::str::from_utf8(data).unwrap_or("").trim();
    match id {
        ATTR_BRIGHTNESS => {
            let Ok(v) = s.parse::<u32>() else { return -22 };
            if v > BL.lock().max { return -22; }
            if apply(v) { data.len() as i64 } else { -6 }
        }
        ATTR_BLPOWER => {
            let on = s == "0";
            let saved = BL.lock().level;
            if !apply(if on { saved.max(1) } else { 0 }) { return -6; }
            let mut b = BL.lock();
            b.on = on;
            b.level = saved; // the level comes back when the panel is switched on again
            data.len() as i64
        }
        n if n >= ATTR_PM => {
            let Some((gi, a)) = PM.lock().get((n - ATTR_PM) as usize).copied() else { return -22 };
            if a == 2 {
                let v = match s { "0" => false, "1" => true, _ => return -22 };
                COLD.store(v as u8, Ordering::Relaxed);
                return data.len() as i64;
            }
            if a != 0 { return -13; }
            let Some((d, boot, what)) = GPUS.lock().get(gi).map(|g| (g.pci, g.boot, format!("{} {}", g.vendor, g.family))) else { return -19 };
            if boot { return -16; } // the display hangs off it
            let state = match s { "auto" => 3, "on" => 0, _ => return -22 };
            // its driver decides, and wakes it when a program opens it
            if bound_driver(&d) == Some("nvidia") { return if state == 0 { data.len() as i64 } else { -16 }; }
            let said = if state == 3 {
                match rest(d.bus, d.dev) { 4 => "switched off (D3cold)", 3 => "powered down (D3hot)", _ => return -16 }
            } else {
                for x in functions(&d).iter().map(at) {
                    if let Err(e) = pcipower::wake(x) { crate::klog!("gpu: cannot wake the {} GPU: {}", what, e); return -5; }
                }
                "powered up (D0)"
            };
            crate::klog!("gpu: {:02x}:{:02x}.{} ({}) {}", d.bus, d.dev, d.func, what, said);
            data.len() as i64
        }
        _ => -13,
    }
}

/// Brightness hotkeys: one step (1/16 of the range) up or down; never fully off.
pub fn brightness_step(up: bool) -> bool {
    let (level, max) = { let b = BL.lock(); (b.level, b.max) };
    if max == 0 { return false; }
    let step = (max / 16).max(1);
    let v = if up { (level + step).min(max) } else { level.saturating_sub(step).max(max / 100).max(1) };
    let ok = apply(v);
    if ok { crate::net::uevent("change", "/sys/class/backlight/intel_backlight", "backlight", "SOURCE=hotkey"); }
    ok
}

pub fn report() -> String {
    let mut s = String::new();
    // the display drivers of this kernel: invidio offers a driver only if it is
    // named here. A new driver adds its name (and reports it in driver= below).
    let fb = crate::drivers::fbdev::info().is_some();
    s.push_str(if fb { "drivers: simpledrm" } else { "drivers:" });
    let mut names: Vec<&str> = BOUND.lock().iter().map(|(n, _)| *n).collect();
    // (an image that waits for its firmware: invidio installs that)
    if vfs::lookup("/lib/modules/freetnu/nvidia.kmod", true).is_ok() { names.push("nvidia"); }
    names.sort(); names.dedup();
    for n in names { if n != "simpledrm" { s.push(' '); s.push_str(n); } }
    s.push('\n');
    let _ = writeln!(s, "policy: {}", match policy() { Policy::Auto => String::from("auto"), Policy::Safe => String::from("safe"), Policy::Force(n) => format!("force {}", n) });
    let gpus = GPUS.lock();
    for g in gpus.iter() {
        let st = match power_state(&g.pci) { Some(0) => "D0", Some(1) => "D1", Some(2) => "D2", Some(3) => "D3hot", Some(4) => "D3cold", _ => "?" };
        let driver = bound_driver(&g.pci).unwrap_or(if g.boot && fb { "simpledrm" } else { "none" });
        let _ = write!(s, "gpu: {:02x}:{:02x}.{} vendor={} id={:04x}:{:04x} family=\"{}\" gen={} boot_display={} power={} driver={}",
            g.pci.bus, g.pci.dev, g.pci.func, g.vendor, g.pci.vendor, g.pci.device, g.family, g.gen, g.boot as u8, st, driver);
        // (only a virtual machine's display may have a driver and yet no 3D)
        if driver == "virtio_gpu" { s.push_str(if crate::compat::gfx::renders() { " render=host" } else { " render=none" }); }
        s.push('\n');
    }
    for g in gpus.iter().filter(|g| !g.boot && g.pci.bus != 0) { s.push_str(&pcipower::report(at(&g.pci))); }
    s.push_str(&crate::compat::nvidia::report());
    let bl = BL.lock();
    let m = match bl.method { Method::None => "none", Method::PwmSpt => "pch-pwm", Method::PwmCnp => "pch-pwm-cnp", Method::Dpcd { .. } => "edp-aux-dpcd" };
    let _ = writeln!(s, "backlight: method={} level={} max={}", m, bl.level, bl.max);
    s.push_str(&NOTES.lock());
    // (a driver that could be tried)
    drop(gpus);
    if let Some(n) = boot_device().and_then(|d| image_for(&d).filter(|n| on_request(&d, n))) { let _ = writeln!(s, "on-request: {} {}", n, if requested(&n) { "on" } else { "off" }); }
    s
}

fn attr_file(path: &str, id: u16, mode: u32) {
    let _ = vfs::unlink(path, false);
    let _ = vfs::create(path, Kind::Dev(Device::Attr(id)), mode, 0, 0);
}

pub fn init() {
    let fb = crate::drivers::fbdev::info().map(|i| i.phys).unwrap_or(0);
    let mut list: Vec<Gpu> = Vec::new();
    // the boot display: the framebuffer lies inside one of its BARs. Another
    // GPU's BARs may be just below it, so only the nearest one counts.
    let mut nearest: Option<(u64, usize)> = None;
    for d in pci::DEVICES.lock().iter().filter(|d| d.class == 0x03) {
        let (vendor, family, gen) = match d.vendor {
            0x8086 => { let (f, g) = intel_family(d.device); ("intel", f, g) }
            0x10DE => ("nvidia", nvidia_family(d.device), 0),
            0x1002 => ("amd", amd_family(d.device), 0),
            0x1234 => ("qemu", "QEMU standard VGA", 0),
            0x1AF4 => ("virtio", "virtio-gpu", 0),
            0x15AD => ("vmware", "VMware SVGA", 0),
            _ => ("other", "display controller", 0),
        };
        // the BAR that starts closest below the framebuffer, if it is near enough
        for b in 0..6u8 {
            let (base, io) = crate::drivers::net::bar(d, b);
            if io || base == 0 || base > fb || fb - base >= 1 << 30 { continue; }
            if nearest.map_or(true, |(n, _)| base > n) { nearest = Some((base, list.len())); }
        }
        list.push(Gpu { pci: *d, vendor, family, gen, boot: false, mmio: 0 });
    }
    if let Some((_, i)) = nearest { list[i].boot = true; }
    // with one GPU, it is the boot display
    if list.len() == 1 { list[0].boot = true; }
    for g in list.iter() {
        crate::klog!("gpu: {:02x}:{:02x}.{} {} {} ({:04x}:{:04x}){}", g.pci.bus, g.pci.dev, g.pci.func, g.vendor, g.family, g.pci.vendor, g.pci.device,
            if g.boot { ", boot display" } else { "" });
    }
    // Intel: map the register BAR and find the backlight
    for g in list.iter_mut().filter(|g| g.vendor == "intel" && g.gen >= 9) {
        let (base, io) = crate::drivers::net::bar(&g.pci, 0);
        if io || base == 0 { continue; }
        g.mmio = crate::drivers::net::map_mmio(base, 4 << 20);
        let cmd = pci::read32(g.pci.bus, g.pci.dev, g.pci.func, 0x04);
        if cmd & 2 == 0 { pci::write32(g.pci.bus, g.pci.dev, g.pci.func, 0x04, cmd | 2); }
    }
    *GPUS.lock() = list;
    remember();
    super::gfxsysfs::pci_devices(boot_device());
    match policy() {
        Policy::Auto => {}
        Policy::Safe => crate::klog!("gpu: safe graphics: no GPU driver will be loaded, the display stays on the firmware framebuffer"),
        Policy::Force(n) => crate::klog!("gpu: driver '{}' forced on the command line", n),
    }
    if let Some(g) = GPUS.lock().iter().find(|g| g.mmio != 0 && g.boot) { intel_backlight(g); }
    let method = BL.lock().method;
    if method != Method::None {
        let dir = "/sys/class/backlight/intel_backlight";
        let _ = vfs::mkdir_p(dir, 0o755, 0, 0);
        attr_file(&format!("{}/brightness", dir), ATTR_BRIGHTNESS, 0o644);
        attr_file(&format!("{}/actual_brightness", dir), ATTR_ACTUAL, 0o444);
        attr_file(&format!("{}/max_brightness", dir), ATTR_MAX, 0o444);
        attr_file(&format!("{}/bl_power", dir), ATTR_BLPOWER, 0o644);
        attr_file(&format!("{}/type", dir), ATTR_TYPE, 0o444);
        let b = BL.lock();
        crate::klog!("gpu: panel backlight {:?}, level {} of {}", b.method, b.level, b.max);
    }
    // power control for GPUs that are not driving the display
    let gpus = GPUS.lock();
    let mut pm = PM.lock();
    for (i, g) in gpus.iter().enumerate() {
        if g.boot || power_state(&g.pci).is_none() { continue; }
        let dir = format!("{}/power", super::gfxsysfs::pci_dir(&g.pci));
        let _ = vfs::mkdir_p(&dir, 0o755, 0, 0);
        pm.push((i, 0));
        attr_file(&format!("{}/control", dir), ATTR_PM + (pm.len() - 1) as u16, 0o644);
        pm.push((i, 1));
        attr_file(&format!("{}/runtime_status", dir), ATTR_PM + (pm.len() - 1) as u16, 0o444);
        pm.push((i, 2));
        let _ = vfs::mkdir_p(&super::gfxsysfs::pci_dir(&g.pci), 0o755, 0, 0);
        attr_file(&format!("{}/d3cold_allowed", super::gfxsysfs::pci_dir(&g.pci)), ATTR_PM + (pm.len() - 1) as u16, 0o644);
    }
}

// ------------------------------------------------------------------ suspend

/// QEMU's standard card and VirtualBox's: the mode is in a few registers.
fn bochs(d: &PciDevice) -> bool { matches!((d.vendor, d.device), (0x1234, 0x1111) | (0x80EE, 0xBEEF)) }
unsafe fn dispi(i: u16) -> u16 { crate::arch::cpu::outw(0x1CE, i); crate::arch::cpu::inw(0x1CF) }

/// Can the screen be set up again after S3? With a driver of its own, or a
/// card we know, or when there is no screen.
pub fn outlives_s3() -> Result<(), &'static str> {
    let gpus = GPUS.lock();
    if gpus.iter().any(|g| bound_driver(&g.pci) == Some("nvidia")) { return Err("the NVIDIA driver cannot do it yet"); }
    match gpus.iter().find(|g| g.boot) {
        None => Ok(()),
        // (what its programs have made is only in the host's memory)
        Some(g) if bound_driver(&g.pci) == Some("virtio_gpu") && crate::compat::gfx::renders() => Err("the 3D of this virtual machine would be lost"),
        Some(g) if bound_driver(&g.pci).is_some() || bochs(&g.pci) => Ok(()),
        Some(_) => Err("no driver could light the screen again"),
    }
}

/// The mode of a card without a driver.
pub fn save_mode() -> Option<[u16; 10]> {
    let g = GPUS.lock();
    let d = g.iter().find(|g| g.boot && bochs(&g.pci) && bound_driver(&g.pci).is_none())?;
    let _ = d;
    unsafe { (dispi(0) & 0xFFF0 == 0xB0C0).then(|| core::array::from_fn(|i| dispi(i as u16))) }
}
pub fn restore_mode(m: Option<[u16; 10]>) {
    let Some(m) = m else { return };
    unsafe {
        let set = |i: u16, v: u16| { crate::arch::cpu::outw(0x1CE, i); crate::arch::cpu::outw(0x1CF, v) };
        // unblank the VGA side (attribute controller), then the mode, off and on
        crate::arch::cpu::inb(0x3DA);
        crate::arch::cpu::outb(0x3C0, 0x20);
        set(4, 0);
        for i in [1u16, 2, 3, 5, 6, 7, 8, 9] { set(i, m[i as usize]); }
        // (do not clear the memory)
        set(4, m[4] | 0x80);
        for i in [8u16, 9] { set(i, m[i as usize]); }
    }
}

/// The panel's backlight off and on, when no driver does it.
pub fn panel(on: bool) {
    if GPUS.lock().iter().any(|g| g.boot && matches!(bound_driver(&g.pci), Some("i915" | "xe"))) { return; }
    let _ = attr_write(ATTR_BLPOWER, if on { b"0" } else { b"4" });
}
