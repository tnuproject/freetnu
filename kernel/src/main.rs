//! FreeTNU kernel — a modern Unix-like kernel for x86_64, written in Rust.
#![no_std]
#![no_main]

extern crate alloc;

#[macro_use]
pub mod log;
pub mod arch;
pub mod drivers;
pub mod fs;
pub mod limine;
pub mod mm;
pub mod net;
pub mod proc;
pub mod kthread;
pub mod compat;
pub mod ksyms;
mod kthread_test;
pub mod syscall;
pub mod time;
pub mod vdso;
pub mod trap;
pub mod swift;
mod futex;
pub mod services;
mod hardening;
mod rng;
mod binfmt;
mod bpf;
mod ptrace;
mod seccomp; mod landlock; mod lockup; pub mod guard; mod laststop;
pub mod cgroup;
pub mod sysctl;
pub mod kmod;
pub mod tty;
pub mod pty;

use alloc::string::String;
use arch::{cpu, gdt, idt, pic, pit, syscall_entry};
use drivers::{acpi, console, fb::Framebuffer, keyboard, pci, serial};
use fs::initrd::{Bodies, Unpacked};
use fs::vfs::{self, Device, Kind};
use spin::Once;

pub const RELEASE: &str = env!("FREETNU_RELEASE");
pub const BUILD: &str = concat!("#1 SMP PREEMPT ", env!("FREETNU_BUILD_DATE"));
pub const VERSION_STRING: &str = concat!(
    "FreeTNU version ", env!("FREETNU_RELEASE"), " (", env!("FREETNU_RUSTC"), ") #1 SMP PREEMPT ", env!("FREETNU_BUILD_DATE")
);

static CMDLINE: Once<String> = Once::new();
pub fn cmdline() -> &'static str { CMDLINE.get().map(|s| s.as_str()).unwrap_or("") }
pub fn cmdline_arg(key: &str) -> Option<&'static str> {
    cmdline().split_whitespace().chain(laststop::more().split_whitespace()).find_map(|kv| {
        let mut it = kv.splitn(2, '=');
        if it.next() == Some(key) { Some(it.next().unwrap_or("")) } else { None }
    })
}

fn human(bytes: u64) -> (u64, &'static str) {
    if bytes >= 1 << 30 { (bytes >> 20, "MiB") } else if bytes >= 1 << 20 { (bytes >> 10, "KiB") } else { (bytes, "B") }
}

/// A PC, with the devices every PC has?
const PC: bool = cfg!(target_arch = "x86_64");

/// The tables of the firmware.
fn start_acpi() {
    if cmdline_arg("acpi") == Some("off") {
        klog!("ACPI: disabled on the command line (acpi=off)");
    } else if let Some(r) = limine::RSDP.response() {
        drivers::aml::RSDP.store(r.address as u64, core::sync::atomic::Ordering::Relaxed);
        match acpi::init(r.address) {
            Some((rev, n)) => klog!("ACPI: RSDP revision {}, {} tables: {}", rev, n, acpi::describe()),
            None => klog!("ACPI: invalid RSDP"),
        }
    } else {
        klog!("ACPI: no RSDP provided by firmware");
    }
}

#[no_mangle]
extern "C" fn kmain() -> ! {
    cpu::cli();
    // stack canaries: a fresh random guard before any function that checks
    // one can return (kmain itself never returns)
    hardening::seed_canary();
    let mut has_serial = serial::init();
    arch::tsc::init();
    pit::set_boot_tsc();

    if !limine::BASE_REVISION.supported() {
        serial::write_str("FreeTNU: bootloader does not support Limine base revision 3\n");
        cpu::halt_forever();
    }

    // ---------------------------------------------------------------- memory
    let hhdm = limine::HHDM.response().expect("no HHDM").offset;
    mm::set_hhdm(hhdm);
    let memmap = limine::MEMMAP.response().expect("no memory map");
    let mut usable = 0u64;
    for e in memmap.entries() {
        if e.kind == limine::MEMMAP_USABLE {
            usable += e.length;
            // (the first pages below 1 MiB are for processors that start)
            let (base, len) = crate::arch::wake::reserve(e.base, e.length);
            mm::pmm::add_region(base, len);
        }
    }
    let (nx, smep, umip) = cpu::enable_features();
    mm::paging::NX_ON.store(nx, core::sync::atomic::Ordering::Relaxed);
    mm::paging::init();
    log::heap_ready();
    if !mm::pmm::selftest() { klog!("\x1b[31mpages: SELF-TEST FAILED\x1b[0m"); }
    if !mm::vmas::selftest() { klog!("\x1b[31mmappings: SELF-TEST FAILED\x1b[0m"); }
    if !drivers::gpio::self_test() { klog!("\x1b[31mgpio: SELF-TEST FAILED\x1b[0m"); }
    if !drivers::power::self_test() { klog!("\x1b[31mpower: SELF-TEST FAILED\x1b[0m"); }
    if !mm::heap::self_test() { klog!("\x1b[31mheap: SELF-TEST FAILED\x1b[0m"); }
    match mm::pmm::dma_pool() { Some(b) => klog!("mm: DMA pool of 16 MiB at {:#x}", b), None => klog!("mm: no DMA pool (no large region below 4 GiB)") }

    // Without a PC's devices the tables of the firmware say where everything
    // is, the serial line first
    #[cfg(target_arch = "aarch64")]
    { start_acpi(); has_serial = arch::tables::console(); }

    // ------------------------------------------------------------- console
    let mut fb_info = None;
    if let Some(r) = limine::FRAMEBUFFER.response() {
        if r.count > 0 {
            let f = unsafe { &**r.framebuffers };
            if f.bpp == 32 {
                let (w, h) = (f.width as usize, f.height as usize);
                console::init(Framebuffer {
                    addr: f.address as *mut u32, width: w, height: h, stride: f.pitch as usize / 4,
                    shadow: alloc::vec![0u32; w * h],
                    rshift: f.red_mask_shift, gshift: f.green_mask_shift, bshift: f.blue_mask_shift,
                    dirty: false, last_flush: 0, hidden: false,
                });
                fb_info = Some((w, h, f.pitch, f.address as u64 - hhdm));
                *console::FBINFO.lock() = Some(console::FbInfo {
                    phys: f.address as u64 - hhdm, virt: 0, width: w, height: h, pitch: f.pitch as usize, bpp: 32,
                    rshift: f.red_mask_shift, gshift: f.green_mask_shift, bshift: f.blue_mask_shift,
                });
            }
        }
    }
    let mut cl = limine::CMDLINE.response().map(|r| String::from(limine::cstr(r.cmdline))).unwrap_or_default();
    // a virtual machine's host may add options (they come first, so they
    // win over the boot image's): see drivers/fwcfg.rs
    if let Some(more) = drivers::fwcfg::file("opt/freetnu.cmdline") {
        cl = alloc::format!("{} {}", String::from_utf8_lossy(&more).trim(), cl);
    }
    CMDLINE.call_once(|| cl);
    if cmdline_arg("quiet").is_some() { log::QUIET.store(true, core::sync::atomic::Ordering::Relaxed); }
    drivers::splash::init();
    drivers::splash::at(3);

    pit::calibrate_tsc();
    pit::set_boot_tsc();

    kprintln!("\x1b[1;96m  _____              _____ _   _ _   _ \x1b[0m");
    kprintln!("\x1b[1;96m |  ___| __ ___  ___|_   _| \\ | | | | |\x1b[0m");
    kprintln!("\x1b[1;96m | |_ | '__/ _ \\/ _ \\ | | |  \\| | | | |\x1b[0m");
    kprintln!("\x1b[1;96m |  _|| | |  __/  __/ | | | |\\  | |_| |\x1b[0m");
    kprintln!("\x1b[1;96m |_|  |_|  \\___|\\___| |_| |_| \\_|\\___/ \x1b[0m  \x1b[90mmodern unix-like kernel\x1b[0m\n");

    klog!("{}", VERSION_STRING);
    klog!("Command line: {}", cmdline());
    if let Some(bl) = limine::BOOTLOADER_INFO.response() {
        klog!("Bootloader: {} {}", limine::cstr(bl.name), limine::cstr(bl.version));
    }
    klog!("boot: Limine boot protocol, base revision 3, HHDM at {:#x}", hhdm);
    klog!("Physical memory, as the firmware describes it:");
    for e in memmap.entries() {
        let kind = match e.kind {
            limine::MEMMAP_USABLE => "usable", limine::MEMMAP_RESERVED => "reserved",
            limine::MEMMAP_ACPI_RECLAIMABLE => "ACPI data", limine::MEMMAP_ACPI_NVS => "ACPI NVS",
            limine::MEMMAP_BAD => "unusable", limine::MEMMAP_BOOTLOADER_RECLAIMABLE => "bootloader reclaimable",
            limine::MEMMAP_KERNEL_AND_MODULES => "kernel and modules", limine::MEMMAP_FRAMEBUFFER => "framebuffer",
            _ => "unknown",
        };
        klog!("  mem: [{:#014x}-{:#014x}] {}", e.base, e.base + e.length - 1, kind);
    }
    let (us, uu) = human(usable);
    klog!("Memory: {} {} usable, shared by programs, caches and the kernel", us, uu);
    let (tf, ff) = mm::pmm::stats();
    klog!("pmm: {} page frames managed ({} MiB free)", tf, ff * 4 / 1024);
    if let Some((w, h, p, a)) = fb_info {
        let (cols, rows) = console::size();
        klog!("fbcon: {}x{} 32bpp pitch {} at {:#x}, console {}x{}", w, h, p, a, cols, rows);
    } else {
        klog!("fbcon: no usable framebuffer, serial console only");
    }
    klog!("serial: {} {}", if PC { "ttyS0 at I/O 0x3f8 (16550A)" } else { "the console of the firmware" }, if has_serial { "enabled" } else { "not present" });

    // ------------------------------------------------------------------ CPU
    let mut vb = [0u8; 12]; let mut bb = [0u8; 48];
    klog!("CPU: {} ({})", cpu::brand_string(&mut bb), cpu::vendor(&mut vb));
    swift::init();
    let smap = crate::hardening::enable_smap();
    lockup::init();
    // KASLR: the kernel is a PIE that Limine loads at a random base
    let kaslr = crate::limine::EXECUTABLE_ADDRESS.response().map_or(false, |r| r.virtual_base != 0xffff_ffff_8000_0000);
    klog!("KASLR: kernel image {}", if kaslr { "loaded at a random address" } else { "at the link address (KASLR off)" });
    if PC {
        klog!("CPU: protections: WP on, NX {}, SMEP {}, SMAP {}, UMIP {}, stack canaries on", onoff(nx), onoff(smep), onoff(smap), onoff(umip));
        klog!("tsc: Detected {} MHz processor (source: {})", pit::tsc_mhz(), pit::tsc_source());
    } else {
        klog!("CPU: protections: read-only memory, PXN and UXN on, PAN {}, stack canaries on", onoff(smap));
        klog!("clock: system counter at {} kHz ({})", pit::tsc_khz(), pit::tsc_source());
    }

    crate::arch::spec::init();
    gdt::init();
    crate::arch::smp::init_bsp();
    crate::arch::spec::on_cpu();
    if PC { klog!("gdt: loaded, TSS with dedicated #DF stack (IST1)"); }
    idt::init();
    crate::arch::spec::tables();
    crate::arch::spec::say();
    klog!("{}", if PC { "idt: 256 vectors installed" } else { "exceptions: vectors installed" });
    klog!("paging: 4-level, kernel half pre-populated, top table at {:#x}", mm::paging::kernel_pml4());
    if let Some((_, h, p, a)) = fb_info {
        let v = mm::paging::map_wc(a, h as u64 * p as u64);
        console::remap_framebuffer(v);
        klog!("fbcon: framebuffer remapped write-combining at {:#x}", v);
    }
    syscall_entry::init();
    if PC { klog!("syscall: SYSCALL/SYSRET MSRs programmed (LSTAR fast path)"); }
    pic::init();
    pit::init();
    serial::begin();
    if PC { klog!("irq: 8259A PIC remapped to 0x20-0x2f, PIT at {} Hz", pit::HZ); }
    // recent Intel chipsets may gate the 8254 clock: then IRQ0 never fires
    // and the local APIC timer becomes the tick (clock=lapic forces it)
    // The local APIC timer is the tick whenever the CPU keeps it running in
    // idle (ARAT): on recent laptops the 8254 may be gated or deliver IRQ0
    // far too slowly. clock=pit keeps the PIT, clock=lapic forces the APIC.
    let clock = cmdline_arg("clock");
    let arat = cpu::cpuid(0, 0).eax >= 6 && cpu::cpuid(6, 0).eax & (1 << 2) != 0;
    let pit_ok = crate::arch::lapic::pit_counts();
    let use_lapic = match clock { Some("lapic") => true, Some("pit") => !pit_ok && arat, _ => arat || !pit_ok };
    if use_lapic {
        if PC { klog!("irq: using the local APIC timer ({})", if clock == Some("lapic") { "clock=lapic" } else if !pit_ok { "the 8254 PIT is not counting" } else { "always-running APIC timer" }); }
        if PC && pit::tsc_source() != "CPUID.15h" {
            let old = pit::tsc_mhz();
            if pit::calibrate_tsc_rtc() { klog!("tsc: re-measured against the RTC: {} MHz (was {} MHz)", pit::tsc_mhz(), old); }
            else { klog!("tsc: the RTC could not be used, keeping {} MHz", old); }
        }
        if !crate::arch::lapic::start_timer(pit::HZ) { klog!("irq: \x1b[31mno working timer: sleeping programs will not wake up\x1b[0m"); }
    }
    if guard::run("UEFI", drivers::efi::init) == Some(true) { klog!("efi: runtime services available (ResetSystem fallback for reboot/poweroff)"); laststop::read(); }
    time::init();
    klog!("rtc: system clock set from {}, epoch {}", if PC { "CMOS" } else { "the firmware" }, time::boot_time());

    if PC { guard::run("ACPI", start_acpi); }
    // (before the first device is asked to do anything)
    #[cfg(target_arch = "x86_64")]
    guard::run("VT-d", drivers::vtd::quiet);

    drivers::splash::at(8);
    let n = pci::scan();
    klog!("pci: enumerated {} functions", n);
    for d in pci::DEVICES.lock().iter() {
        klog!("  pci {:02x}:{:02x}.{} [{:04x}:{:04x}] {}", d.bus, d.dev, d.func, d.vendor, d.device, pci::class_name(d.class, d.subclass, d.prog_if));
    }

    guard::run("virtio-gpu", drivers::virtio::gpu::probe);

    if guard::run("PS/2 keyboard", keyboard::init) == Some(true) {
        klog!("input: AT Translated Set 2 keyboard on i8042 as /dev/input/event0");
        if guard::run("PS/2 mouse", keyboard::init_mouse) == Some(true) { klog!("input: PS/2 mouse on i8042 aux port as /dev/input/event1"); }
    }
    else { klog!("input: no i8042 controller found"); }
    let usb_kbds = guard::run("USB", crate::drivers::xhci::init).unwrap_or(0);
    klog!("usb: {} HID keyboard(s) attached", usb_kbds);
    if let Some(k) = cmdline_arg("keymap") { if keyboard::set_layout(k) { klog!("input: keymap set to '{}'", k); } }
    // the others come as a module where a passphrase is asked for early
    if let Some(m) = limine::MODULES.response() {
        for f in m.modules() {
            let d: &'static [u8] = unsafe { core::slice::from_raw_parts(f.address, f.size as usize) };
            if keyboard::is_table(d) && keyboard::load_table(d) { klog!("input: keymap set to '{}'", keyboard::layout()); }
        }
    }

    drivers::splash::at(16);
    // ---------------------------------------------------------- filesystems
    vfs::init();
    for d in ["/dev", "/dev/shm", "/dev/pts", "/tmp", "/proc", "/run", "/sys"] { let _ = vfs::mkdir_p(d, 0o755, 0, 0); }
    crate::cgroup::init();
    for (name, dev) in [("console", Device::Console), ("tty", Device::Tty), ("tty0", Device::Console),
        ("null", Device::Null), ("zero", Device::Zero), ("random", Device::Random), ("urandom", Device::Urandom), ("kmsg", Device::Kmsg),
        ("fb0", Device::Fb), ("kbd", Device::Kbd), ("full", Device::Full), ("tty1", Device::Vt(0)), ("tty2", Device::Vt(1)), ("tty3", Device::Vt(2)), ("tty4", Device::Vt(3)), ("tty5", Device::Vt(4)), ("tty6", Device::Vt(5)), ("tty7", Device::Vt(6)), ("tty8", Device::Vt(7)), ("tty9", Device::Vt(8)), ("tty10", Device::Vt(9)), ("tty11", Device::Vt(10)), ("tty12", Device::Vt(11)), ("ptmx", Device::Ptmx)] {
        let _ = vfs::create(&alloc::format!("/dev/{}", name), Kind::Dev(dev), 0o666, 0, 0);
    }
    if drivers::gfxtest::enabled() { let _ = vfs::create("/dev/gfxtest", Kind::Dev(Device::GfxTest), 0o666, 0, 0); }
    *vfs::DEVICES.lock() = vfs::lookup("/dev", true).ok();
    // for a devpts mounted elsewhere, whose /dev/ptmx is a link to it
    let _ = vfs::create("/dev/pts/ptmx", Kind::Dev(Device::Ptmx), 0o666, 0, 0);
    if let Ok(n) = vfs::lookup("/dev/shm", true) {
        n.inner.lock().mode = 0o1777;
        vfs::SHM_DIR_INO.store(n.ino, core::sync::atomic::Ordering::Relaxed);
    }
    klog!("devfs: mounted on /dev");
    for (l, t) in [("/dev/fd", "/proc/self/fd"), ("/dev/stdin", "/proc/self/fd/0"), ("/dev/stdout", "/proc/self/fd/1"), ("/dev/stderr", "/proc/self/fd/2")] {
        let _ = vfs::create(l, Kind::Symlink(String::from(t)), 0o777, 0, 0);
    }
    if fs::vfs::lookup("/dev/net", true).is_err() { let _ = vfs::mkdir_p("/dev/net", 0o755, 0, 0); }
    let _ = vfs::create("/dev/net/tun", Kind::Dev(Device::Tun), 0o666, 0, 0);
    let _ = vfs::create("/dev/rfkill", Kind::Dev(Device::Rfkill), 0o664, 0, 10);
    let _ = vfs::mkdir_p("/dev/mapper", 0o755, 0, 0);
    // there before the first device: libusb looks for both as it starts, and
    // wants something in the first
    for d in ["/dev/bus/usb/001", "/sys/bus/usb/devices"] { let _ = vfs::mkdir_p(d, 0o755, 0, 0); }
    let _ = vfs::create("/dev/loop-control", Kind::Dev(Device::LoopControl), 0o660, 0, 6);
    let _ = vfs::create("/dev/mapper/control", Kind::Dev(Device::DmControl), 0o600, 0, 0);
    let _ = vfs::create("/dev/uhid", Kind::Dev(Device::Uhid), 0o600, 0, 0);
    let _ = vfs::create("/dev/udmabuf", Kind::Dev(Device::Udmabuf), 0o660, 0, 27);
    let _ = vfs::create("/dev/uinput", Kind::Dev(Device::Uinput), 0o660, 0, 13);
    let _ = vfs::create("/dev/fuse", Kind::Dev(Device::Fuse), 0o666, 0, 0);
    let _ = vfs::create("/dev/rtc0", Kind::Dev(Device::Rtc), 0o600, 0, 0);
    let _ = vfs::create("/dev/rtc", Kind::Symlink(String::from("rtc0")), 0o777, 0, 0);
    let _ = vfs::create("/dev/cpu_dma_latency", Kind::Dev(Device::Latency), 0o600, 0, 0);
    // evdev devices and their sysfs (see drivers/input.rs)
    drivers::input::register(drivers::input::KBD);
    drivers::input::register(drivers::input::MOUSE);
    fs::procfs::init();
    let _ = vfs::write_file("/proc/misc", b"125 udmabuf\n200 tun\n223 uinput\n236 device-mapper\n239 uhid\n242 rfkill\n259 cpu_dma_latency\n", 0o444);
    let _ = vfs::write_file("/proc/devices", b"Character devices:\n  1 mem\n  4 tty\n  5 /dev/tty\n 10 misc\n 13 input\n 29 fb\n 81 video4linux\n116 alsa\n128 ptm\n136 pts\n166 ttyACM\n188 ttyUSB\n189 usb_device\n195 nvidia\n195 nvidiactl\n195 nvidia-modeset\n226 drm\n\nBlock devices:\n  8 sd\n179 mmc\n253 device-mapper\n254 virtblk\n259 blkext\n", 0o444);
    klog!("procfs: mounted on /proc");
    sysctl::init();
    kmod::init();
    kmod::init_files();
    guard::run("graphics", drivers::gpu::init);
    guard::run("power management", drivers::power::init);
    let _ = vfs::mkdir_p("/proc/driver", 0o555, 0, 0);
    let _ = vfs::create("/proc/driver/failed", Kind::Dev(Device::Attr(399)), 0o444, 0, 0);
    let _ = vfs::create("/proc/driver/net", Kind::Dev(Device::Attr(2103)), 0o444, 0, 0);
    let _ = vfs::create("/proc/driver/escape", Kind::Dev(Device::Attr(2104)), 0o444, 0, 0);
    if cmdline_arg("snd") != Some("off") && guard::run("sound", drivers::sound::init).is_none() { drivers::sound::free(); }
    drivers::bsod::init();
    drivers::aml::init_files();
    if cmdline_arg("acpi.aml") == Some("1") {
        if let Err(e) = drivers::aml::load() { klog!("\x1b[31macpi: {}\x1b[0m", e); }
    }
    // how installers tell a computer that was started by UEFI
    if drivers::efi::available() { let _ = vfs::mkdir_p("/sys/firmware/efi", 0o755, 0, 0); let _ = vfs::write_file("/sys/firmware/efi/fw_platform_size", b"64\n", 0o444); drivers::efi::init_files(); }
    // minimal sysfs: what user-space graphics stacks look for (Xorg fbdevhw)
    if crate::drivers::fbdev::info().is_some() {
        let dev = "/sys/devices/platform/simple-framebuffer.0/graphics/fb0";
        let _ = vfs::mkdir_p(dev, 0o755, 0, 0);
        let _ = vfs::mkdir_p("/sys/class/graphics", 0o755, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/dev", dev), Kind::File(alloc::vec::Vec::from(&b"29:0\n"[..])), 0o444, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/name", dev), Kind::File(alloc::vec::Vec::from(&b"simplefb\n"[..])), 0o444, 0, 0);
        let _ = vfs::create("/sys/class/graphics/fb0", Kind::Symlink(String::from("../../devices/platform/simple-framebuffer.0/graphics/fb0")), 0o777, 0, 0);
        // Linux layout: fb0/device -> the platform device, whose subsystem is the platform bus
        let _ = vfs::create(&alloc::format!("{}/device", dev), Kind::Symlink(String::from("../../../simple-framebuffer.0")), 0o777, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/subsystem", dev), Kind::Symlink(String::from("../../../../../class/graphics")), 0o777, 0, 0);
        let _ = vfs::mkdir_p("/sys/bus/platform/devices", 0o755, 0, 0);
        let _ = vfs::create("/sys/devices/platform/simple-framebuffer.0/subsystem", Kind::Symlink(String::from("../../../bus/platform")), 0o777, 0, 0);
        // (libudev takes the driver from this link; nvtop's code, in Mission
        // Center, ends with a null pointer for a card without one)
        let _ = vfs::mkdir_p("/sys/bus/platform/drivers/simple-framebuffer", 0o755, 0, 0);
        let _ = vfs::create("/sys/bus/platform/drivers/simple-framebuffer/simple-framebuffer.0", Kind::Symlink(String::from("../../../../devices/platform/simple-framebuffer.0")), 0o777, 0, 0);
        let _ = vfs::create("/sys/devices/platform/simple-framebuffer.0/driver", Kind::Symlink(String::from("../../../bus/platform/drivers/simple-framebuffer")), 0o777, 0, 0);
        let _ = vfs::create("/sys/devices/platform/simple-framebuffer.0/uevent", Kind::File(alloc::vec::Vec::from(&b"DRIVER=simple-framebuffer\nOF_NAME=framebuffer\nMODALIAS=platform:simple-framebuffer\n"[..])), 0o444, 0, 0);
        let _ = vfs::create("/sys/bus/platform/devices/simple-framebuffer.0", Kind::Symlink(String::from("../../../devices/platform/simple-framebuffer.0")), 0o777, 0, 0);
        let _ = vfs::mkdir_p("/sys/dev/char", 0o755, 0, 0);
        // DRM: /dev/dri/card0 and the sysfs entries libudev(-zero) and
        // libdrm look up (drmGetDevice: /sys/dev/char/226:0/device/subsystem)
        let _ = vfs::mkdir_p("/dev/dri", 0o755, 0, 0);
        let _ = vfs::create("/dev/dri/card0", Kind::Dev(Device::Dri), 0o660, 0, 27);
        drivers::drm::register_sysfs();
        let _ = vfs::create("/sys/dev/char/29:0", Kind::Symlink(String::from("../../devices/platform/simple-framebuffer.0/graphics/fb0")), 0o777, 0, 0);
    }
    guard::run("SMBIOS", drivers::smbios::init);
    net::init();
    // the drivers from OpenBSD take the devices that are left
    if cmdline_arg("nobsd").is_none() { compat::bsd::init(); }
    drivers::splash::at(24);
    // ------------------------------------------------------------- storage
    guard::run("VMD", drivers::vmd::probe);
    let ndisks = guard::run("disks", crate::drivers::block::init).unwrap_or(0);
    klog!("block: {} disk(s) (SATA, NVMe, eMMC, VirtIO)", ndisks);
    guard::run("virtio", crate::drivers::virtio::init);
    if let Some(k) = limine::EXECUTABLE_FILE.response() {
        let f = unsafe { &*k.file };
        crate::fs::persist::BOOT_FILES.lock()[0] = (f.address as u64, f.size);
    }
    drivers::splash::at(32);
    let mut found_initrd = false;
    let mut why = None;
    let mut root_loaded = false;
    if let Some(spec) = cmdline_arg("root") {
        match crate::drivers::xhci::wait_for_root(spec).map(crate::drivers::block::luks::open_root) {
            Some(b) if crate::fs::ext2::probe(b) => match crate::fs::diskroot::mount_root(b) {
                Ok((inodes, _)) => { klog!("VFS: mounted root ({}) from /dev/{} ({} inodes in use)", crate::fs::diskroot::root_type(), crate::drivers::block::name(b), inodes); root_loaded = true; }
                Err(e) => klog!("\x1b[31mVFS: cannot mount root from {}: {}; falling back to the boot image\x1b[0m", spec, e),
            },
            Some(b) => match crate::fs::persist::load(b) {
                Ok(st) => {
                    klog!("VFS: loaded the old-format root image from /dev/{} ({} files, {} dirs, {} links)", crate::drivers::block::name(b), st.files, st.dirs, st.links);
                    root_loaded = true;
                    // FreeTNU 0.2 kept the root as an image of a RAM tree: move it to ext4
                    if cmdline_arg("noconvert").is_none() {
                        match crate::fs::diskroot::convert_legacy(b) {
                            Ok(()) => {
                                *crate::fs::persist::ROOTDEV.lock() = None;
                                match crate::fs::diskroot::mount_root(b) {
                                    Ok((inodes, _)) => klog!("VFS: mounted root ({}) from /dev/{} ({} inodes in use)", crate::fs::diskroot::root_type(), crate::drivers::block::name(b), inodes),
                                    Err(e) => klog!("\x1b[31mVFS: cannot mount the converted root: {}\x1b[0m", e),
                                }
                            }
                            Err(e) => {
                                klog!("\x1b[31mext4: conversion failed ({}); writing the old image back\x1b[0m", e);
                                *crate::fs::persist::ROOTDEV.lock() = Some(b);
                                let _ = crate::fs::persist::restore_image(b);
                            }
                        }
                    }
                }
                Err(e) => klog!("\x1b[31mVFS: cannot load root from {}: {}; falling back to the boot image\x1b[0m", spec, e),
            },
            None => klog!("\x1b[31mVFS: root device {} not found; falling back to the boot image\x1b[0m", spec),
        }
    }
    if let Some(m) = limine::MODULES.response() {
        let other = |f: &&limine::File| { let d = unsafe { core::slice::from_raw_parts(f.address, f.size as usize) }; drivers::splash::is_art(d) || keyboard::is_table(d) };
        for (i, f) in m.modules().filter(|f| !other(f)).enumerate() {
            if i == 0 { crate::fs::persist::BOOT_FILES.lock()[1] = (f.address as u64, f.size); }
            if root_loaded { found_initrd = true; continue; }
            let raw: &'static [u8] = unsafe { core::slice::from_raw_parts(f.address, f.size as usize) };
            if i == 0 { fs::medium::set(limine::cstr(f.path), raw); fs::medium::hurt(raw); }
            let mut data = raw;
            let mut bodies = if i == 0 { Bodies::Lazy } else { Bodies::Copy };
            let mut index = None;
            // (neither gzip nor tar: its beginning was read badly, perhaps)
            let packed = |d: &[u8]| d[0] == 0x1f && d[1] == 0x8b;
            let mut first = [0u8; 2];
            let known = data.len() > 512 && (packed(data) || &data[257..262] == b"ustar");
            if !known && data.len() > 512 && i == 0 && !(fs::medium::read(0, &mut first) && packed(&first)) {
                let e = fs::medium::compare(raw, 0);
                klog!("\x1b[31minitramfs: {}\x1b[0m", e); why = Some(e); continue;
            }
            if data.len() > 512 && (packed(data) || packed(&first)) {
                let t0 = crate::arch::pit::uptime_us();
                match fs::initrd::gunzip(data) {
                    Ok(Unpacked::Whole(a, n)) => {
                        klog!("initramfs: unpacked {} MiB of gzip into {} MiB in {} ms", data.len() >> 20, n >> 20, (crate::arch::pit::uptime_us() - t0) / 1000);
                        data = unsafe { core::slice::from_raw_parts(a as *const u8, n as usize) };
                    }
                    Ok(Unpacked::Packed(parts, size, (a, n, pages))) => {
                        klog!("initramfs: {} MiB of files packed in {} MiB, read when they are needed (index: {} KiB in {} ms)", size >> 20, data.len() >> 20, n >> 10, (crate::arch::pit::uptime_us() - t0) / 1000);
                        fs::image::set(raw, parts, size);
                        data = unsafe { core::slice::from_raw_parts(a as *const u8, n as usize) };
                        bodies = Bodies::Index;
                        index = Some((a, pages));
                    }
                    Err(e) => { klog!("\x1b[31minitramfs: {}\x1b[0m", e); why = Some(e); continue; }
                }
            }
            if bodies == Bodies::Lazy { fs::image::set(data, alloc::vec::Vec::new(), data.len() as u64); }
            let st = fs::initrd::load(data, bodies);
            if let Some((a, pages)) = index { crate::mm::paging::vmap_free(a, pages); }
            klog!("Unpacking initramfs {} ({} KiB): {} files, {} dirs, {} links",
                limine::cstr(f.path), f.size / 1024, st.files, st.dirs, st.links);
            found_initrd = true;
        }
    }
    drivers::splash::at(46);
    if !found_initrd && !root_loaded { klog!("\x1b[31mNo initramfs found!\x1b[0m"); }
    let _ = vfs::mkdir_p("/boot", 0o755, 0, 0);
    if !crate::fs::persist::boot_file(0).is_empty() { let _ = vfs::unlink("/boot/freetnu", false); let _ = vfs::create("/boot/freetnu", Kind::Dev(Device::BootFile(0)), 0o444, 0, 0); }
    if !crate::fs::persist::boot_file(1).is_empty() { let _ = vfs::unlink("/boot/initrd.tar", false); let _ = vfs::create("/boot/initrd.tar", Kind::Dev(Device::BootFile(1)), 0o444, 0, 0); }
    if let Ok(n) = vfs::lookup("/tmp", true) { n.inner.lock().mode = 0o1777; }
    let host = vfs::read_file("/etc/hostname").and_then(|d| String::from_utf8(d).ok()).map(|s| String::from(s.trim())).unwrap_or(String::from("freetnu"));
    *syscall::HOSTNAME.lock() = host;

    drivers::xhci::settle();

    // -------------------------------------------------------------- userland
    proc::init();
    // a driver knows its place on the bus only once it has attached
    net::sysfs::sync();
    // (its place until 0.8, which is written in the start entry of every
    // installed system; one that has just been updated has the old one there)
    let init = match cmdline_arg("init") { None | Some("/sbin/bootd") if vfs::lookup("/usr/bin/bootd", true).is_ok() => "/usr/bin/bootd", i => i.unwrap_or("/sbin/bootd") };
    klog!("Run {} as init process", init);
    match proc::spawn_init(init, &[init]) {
        Ok(pid) => { klog!("init: started PID {}", pid); laststop::test(); fs::medium::up(); kthread::init(); drivers::block::start(); time::refine(); laststop::start(); }
        Err(e) => {
            // (also with a quiet boot: this must not end in silence)
            let cannot = drivers::bsod::cannot;
            if let Some(r) = cmdline_arg("root").filter(|_| !root_loaded) { cannot("The disk with the system was not found, or it cannot be read.", "Check that it is connected, then turn the computer off and on again.", alloc::format!("the root filesystem {} was not found, and there is nothing else to start ({} disks)", r, ndisks)); }
            if let Some(e) = why {
                let (tf, _) = mm::pmm::stats();
                let why = alloc::format!("the live system cannot start: {}", e);
                if e.starts_with("not enough memory") { let why = alloc::format!("{} ({} MiB of memory; the desktop edition needs 4 GB, installed 2)", why, tf / 256); cannot("This computer has too little memory to start the system from here.", "4 GB are needed. Once it is installed, 2 GB are enough.", why); }
                if why.contains("not found again") || why.contains("cannot be read") { cannot("The system could not be read from this stick or disc.", "Try another USB port of the computer, then write the stick again.", why); }
                cannot("The system on this stick or disc is damaged.", "Try a USB port at the back, without a hub; then another stick.", why);
            }
            cannot("The system on this computer is damaged and cannot start.", "Start from the installation stick to repair it.", alloc::format!("no working init found (error {}): try the boot option init=", e));
        }
    }
    // the PIT interrupt only when it is the tick: with the APIC timer it would
    // never get its 8259 EOI and would block the keyboard behind it
    if !crate::arch::lapic::active() { pic::unmask(0); }
    if keyboard::PRESENT.load(core::sync::atomic::Ordering::Relaxed) { pic::unmask(1); }
    if keyboard::MOUSE.load(core::sync::atomic::Ordering::Relaxed) { pic::unmask(2); pic::unmask(12); }
    crate::arch::smp::start_aps();
    drivers::power::publish_cpus(crate::arch::smp::count());
    // after the APs left the bootloader's code (they wait in it, through the
    // direct map, until start_aps hands them our entry point)
    let (wx_fixed, text) = crate::hardening::wx_audit();
    klog!("W^X: kernel mappings checked: {} KiB executable (read-only), {} MiB were writable+executable and are now NX", text * 4, wx_fixed * 4 / 1024);
    loop { drivers::power::rest(); }
}

fn trace_word(rbp: u64, n: usize) -> u64 {
    let mut r = rbp;
    for i in 0..=n {
        if r < crate::mm::paging::KERNEL_BASE || r & 7 != 0 { return 0; }
        let ret = unsafe { *((r + 8) as *const u64) };
        if i == n { return ret; }
        r = unsafe { *(r as *const u64) };
    }
    0
}

fn onoff(b: bool) -> &'static str { if b { "on" } else { "off" } }

#[panic_handler]
fn panic(info: &core::panic::PanicInfo) -> ! {
    cpu::cli();
    let rbp = cpu::frame_pointer();
    guard::rescue(|| match info.location() { Some(l) => alloc::format!("{} ({} line {})", info.message(), l.file(), l.line()), None => alloc::format!("{}", info.message()) }, rbp);
    crate::arch::smp::halt_others();
    mm::heap::spare();
    unsafe { console::force_unlock(); }
    drivers::serial::flush();
    kprintln!("\n\x1b[41;97m KERNEL PANIC \x1b[0m {}", info);
    let trace = trap::backtrace(rbp);
    let mut detail = alloc::vec::Vec::new();
    if let Some(w) = guard::work() { detail.push(alloc::format!("while: {}", w)); }
    if let Some(l) = info.location() { detail.push(alloc::format!("{} line {}", l.file(), l.line())); }
    let msg = alloc::format!("{}", info.message());
    for chunk in msg.as_bytes().chunks(72).take(2) { detail.push(alloc::string::String::from_utf8_lossy(chunk).into_owned()); }
    detail.push(alloc::format!("pid {} - call trace {}", proc::current_pid(), trace));
    drivers::bsod::show("KERNEL_PANIC", 0x0000_00E2, [trace_word(rbp, 0), trace_word(rbp, 1), proc::current_pid() as u64, 0], &detail);
    cpu::halt_forever();
}
