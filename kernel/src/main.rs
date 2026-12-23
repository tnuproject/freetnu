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
pub mod trap;
mod hardening;
pub mod sysctl;
pub mod tty;
pub mod pty;

use alloc::string::String;
use arch::{cpu, gdt, idt, pic, pit, syscall_entry};
use drivers::{acpi, console, fb::Framebuffer, keyboard, pci, serial};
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
    cmdline().split_whitespace().find_map(|kv| {
        let mut it = kv.splitn(2, '=');
        if it.next() == Some(key) { Some(it.next().unwrap_or("")) } else { None }
    })
}

fn human(bytes: u64) -> (u64, &'static str) {
    if bytes >= 1 << 30 { (bytes >> 20, "MiB") } else if bytes >= 1 << 20 { (bytes >> 10, "KiB") } else { (bytes, "B") }
}

#[no_mangle]
extern "C" fn kmain() -> ! {
    cpu::cli();
    // stack canaries: a fresh random guard before any function that checks
    // one can return (kmain itself never returns)
    hardening::seed_canary();
    let has_serial = serial::init();
    pit::set_boot_tsc();

    if !limine::BASE_REVISION.supported() {
        serial::write_str("FreeTNU: bootloader does not support Limine base revision 3\n");
        cpu::halt_forever();
    }

    // ---------------------------------------------------------------- memory
    let hhdm = limine::HHDM.response().expect("no HHDM").offset;
    mm::set_hhdm(hhdm);
    let memmap = limine::MEMMAP.response().expect("no memory map");
    let mut largest = (0u64, 0u64);
    let mut usable = 0u64;
    for e in memmap.entries() {
        if e.kind == limine::MEMMAP_USABLE {
            usable += e.length;
            if e.length > largest.1 { largest = (e.base, e.length); }
        }
    }
    // the live root filesystem lives in the kernel heap: give it most of RAM
    let heap_size = (largest.1 / 8 * 5).clamp(16 << 20, 6 << 30).min(largest.1 - (4 << 20));
    let heap_base = mm::align_up(largest.0, 0x1000);
    mm::heap::init(mm::phys_to_virt(heap_base), heap_size as usize);
    log::heap_ready();
    for e in memmap.entries() {
        if e.kind != limine::MEMMAP_USABLE { continue; }
        if e.base == largest.0 {
            let start = heap_base + heap_size;
            mm::pmm::add_region(start, e.base + e.length - start);
        } else {
            mm::pmm::add_region(e.base, e.length);
        }
    }
    match mm::pmm::dma_pool() { Some(b) => klog!("mm: DMA pool of 16 MiB at {:#x}", b), None => klog!("mm: no DMA pool (no large region below 4 GiB)") }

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
                    phys: f.address as u64 - hhdm, width: w, height: h, pitch: f.pitch as usize, bpp: 32,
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
    klog!("x86/boot: Limine boot protocol, base revision 3, HHDM at {:#x}", hhdm);
    klog!("BIOS-provided physical RAM map:");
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
    klog!("Memory: {} {} usable, kernel heap {} MiB at phys {:#x}", us, uu, heap_size >> 20, heap_base);
    let (tf, ff) = mm::pmm::stats();
    klog!("pmm: {} page frames managed ({} MiB free)", tf, ff * 4 / 1024);
    if let Some((w, h, p, a)) = fb_info {
        let (cols, rows) = console::size();
        klog!("fbcon: {}x{} 32bpp pitch {} at {:#x}, console {}x{}", w, h, p, a, cols, rows);
    } else {
        klog!("fbcon: no usable framebuffer, serial console only");
    }
    klog!("serial: ttyS0 at I/O 0x3f8 (16550A) {}", if has_serial { "enabled" } else { "not present" });

    // ------------------------------------------------------------------ CPU
    let mut vb = [0u8; 12]; let mut bb = [0u8; 48];
    klog!("CPU: {} ({})", cpu::brand_string(&mut bb), cpu::vendor(&mut vb));
    let (nx, smep, umip) = cpu::enable_features();
    mm::paging::NX_ON.store(nx, core::sync::atomic::Ordering::Relaxed);
    let smap = crate::hardening::enable_smap();
    // KASLR: the kernel is a PIE that Limine loads at a random base
    let kaslr = crate::limine::EXECUTABLE_ADDRESS.response().map_or(false, |r| r.virtual_base != 0xffff_ffff_8000_0000);
    klog!("KASLR: kernel image {}", if kaslr { "loaded at a random address" } else { "at the link address (KASLR off)" });
    klog!("CPU: protections: WP on, NX {}, SMEP {}, SMAP {}, UMIP {}, stack canaries on", onoff(nx), onoff(smep), onoff(smap), onoff(umip));
    klog!("tsc: Detected {} MHz processor (source: {})", pit::tsc_mhz(), pit::tsc_source());

    gdt::init();
    crate::arch::smp::init_bsp();
    klog!("gdt: loaded, TSS with dedicated #DF stack (IST1)");
    idt::init();
    klog!("idt: 256 vectors installed");
    mm::paging::init();
    klog!("paging: 4-level, kernel half pre-populated, PML4 at {:#x}", mm::paging::kernel_pml4());
    if let Some((_, h, p, a)) = fb_info {
        let v = mm::paging::map_wc(a, h as u64 * p as u64);
        console::remap_framebuffer(v);
        klog!("fbcon: framebuffer remapped write-combining (PAT) at {:#x}", v);
    }
    syscall_entry::init();
    klog!("syscall: SYSCALL/SYSRET MSRs programmed (LSTAR fast path)");
    pic::init();
    pit::init();
    klog!("irq: 8259A PIC remapped to 0x20-0x2f, PIT at {} Hz", pit::HZ);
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
        klog!("irq: using the local APIC timer ({})", if clock == Some("lapic") { "clock=lapic" } else if !pit_ok { "the 8254 PIT is not counting" } else { "always-running APIC timer" });
        if pit::tsc_source() != "CPUID.15h" {
            let old = pit::tsc_mhz();
            if pit::calibrate_tsc_rtc() { klog!("tsc: re-measured against the RTC: {} MHz (was {} MHz)", pit::tsc_mhz(), old); }
            else { klog!("tsc: the RTC could not be used, keeping {} MHz", old); }
        }
        if !crate::arch::lapic::start_timer(pit::HZ) { klog!("irq: \x1b[31mno working timer: sleeping programs will not wake up\x1b[0m"); }
    }
    time::init();
    klog!("rtc: system clock set from CMOS, epoch {}", time::boot_time());

    if crate::drivers::efi::init() { klog!("efi: runtime services available (ResetSystem fallback for reboot/poweroff)"); }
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

    let n = pci::scan();
    klog!("pci: enumerated {} functions", n);
    for d in pci::DEVICES.lock().iter() {
        klog!("  pci {:02x}:{:02x}.{} [{:04x}:{:04x}] {}", d.bus, d.dev, d.func, d.vendor, d.device, pci::class_name(d.class, d.subclass, d.prog_if));
    }

    if keyboard::init() {
        klog!("input: AT Translated Set 2 keyboard on i8042 as /dev/input/event0");
        if keyboard::init_mouse() { klog!("input: PS/2 mouse on i8042 aux port as /dev/input/event1"); }
    }
    else { klog!("input: no i8042 controller found"); }
    let usb_kbds = crate::drivers::xhci::init();
    klog!("usb: {} HID keyboard(s) attached via native xHCI", usb_kbds);
    if let Some(k) = cmdline_arg("keymap") { if keyboard::set_layout(k) { klog!("input: keymap set to '{}'", k); } }

    // ---------------------------------------------------------- filesystems
    vfs::init();
    for d in ["/dev", "/dev/shm", "/dev/pts", "/tmp", "/proc", "/run", "/sys"] { let _ = vfs::mkdir_p(d, 0o755, 0, 0); }
    for (name, dev) in [("console", Device::Console), ("tty", Device::Console), ("tty0", Device::Console),
        ("null", Device::Null), ("zero", Device::Zero), ("random", Device::Random), ("urandom", Device::Random), ("kmsg", Device::Kmsg),
        ("fb0", Device::Fb), ("kbd", Device::Kbd), ("full", Device::Full), ("tty1", Device::Vt(0)), ("tty2", Device::Vt(1)), ("tty3", Device::Vt(2)), ("tty4", Device::Vt(3)), ("tty5", Device::Vt(4)), ("tty6", Device::Vt(5)), ("ptmx", Device::Ptmx)] {
        let _ = vfs::create(&alloc::format!("/dev/{}", name), Kind::Dev(dev), 0o666, 0, 0);
    }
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
    // evdev devices and their sysfs (see drivers/input.rs)
    drivers::input::register(drivers::input::KBD);
    drivers::input::register(drivers::input::MOUSE);
    fs::procfs::init();
    klog!("procfs: mounted on /proc");
    sysctl::init();
    drivers::gpu::init();
    drivers::power::init();
    drivers::sound::init();
    drivers::bsod::init();
    drivers::aml::init_files();
    if cmdline_arg("acpi.aml") == Some("1") {
        if let Err(e) = drivers::aml::load() { klog!("\x1b[31macpi: {}\x1b[0m", e); }
    }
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
        let _ = vfs::create("/sys/devices/platform/simple-framebuffer.0/uevent", Kind::File(alloc::vec::Vec::from(&b"DRIVER=simple-framebuffer\nOF_NAME=framebuffer\n"[..])), 0o444, 0, 0);
        let _ = vfs::create("/sys/bus/platform/devices/simple-framebuffer.0", Kind::Symlink(String::from("../../../devices/platform/simple-framebuffer.0")), 0o777, 0, 0);
        let _ = vfs::mkdir_p("/sys/dev/char", 0o755, 0, 0);
        // DRM: /dev/dri/card0 and the sysfs entries libudev(-zero) and
        // libdrm look up (drmGetDevice: /sys/dev/char/226:0/device/subsystem)
        let _ = vfs::mkdir_p("/dev/dri", 0o755, 0, 0);
        let _ = vfs::create("/dev/dri/card0", Kind::Dev(Device::Dri), 0o666, 0, 27);
        let _ = vfs::mkdir_p("/dev/dri/by-path", 0o755, 0, 0);
        let _ = vfs::create("/dev/dri/by-path/platform-simple-framebuffer.0-card", Kind::Symlink(String::from("../card0")), 0o777, 0, 0);
        let drm = "/sys/devices/platform/simple-framebuffer.0/drm/card0";
        let _ = vfs::mkdir_p(drm, 0o755, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/dev", drm), Kind::File(alloc::vec::Vec::from(&b"226:0\n"[..])), 0o444, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/uevent", drm), Kind::File(alloc::vec::Vec::from(&b"MAJOR=226\nMINOR=0\nDEVNAME=dri/card0\nDEVTYPE=drm_minor\n"[..])), 0o444, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/device", drm), Kind::Symlink(String::from("../../../simple-framebuffer.0")), 0o777, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/subsystem", drm), Kind::Symlink(String::from("../../../../../class/drm")), 0o777, 0, 0);
        let _ = vfs::mkdir_p(&alloc::format!("{}/card0-Unknown-1", drm), 0o755, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/card0-Unknown-1/status", drm), Kind::File(alloc::vec::Vec::from(&b"connected\n"[..])), 0o444, 0, 0);
        let _ = vfs::create(&alloc::format!("{}/card0-Unknown-1/enabled", drm), Kind::File(alloc::vec::Vec::from(&b"enabled\n"[..])), 0o444, 0, 0);
        let _ = vfs::mkdir_p("/sys/class/drm", 0o755, 0, 0);
        let _ = vfs::create("/sys/class/drm/card0", Kind::Symlink(String::from("../../devices/platform/simple-framebuffer.0/drm/card0")), 0o777, 0, 0);
        let _ = vfs::create("/sys/class/drm/card0-Unknown-1", Kind::Symlink(String::from("../../devices/platform/simple-framebuffer.0/drm/card0/card0-Unknown-1")), 0o777, 0, 0);
        let _ = vfs::create("/sys/class/drm/version", Kind::File(alloc::vec::Vec::from(&b"drm 1.1.0 20060810\n"[..])), 0o444, 0, 0);
        let _ = vfs::create("/sys/dev/char/226:0", Kind::Symlink(String::from("../../devices/platform/simple-framebuffer.0/drm/card0")), 0o777, 0, 0);
        let _ = vfs::create("/sys/dev/char/29:0", Kind::Symlink(String::from("../../devices/platform/simple-framebuffer.0/graphics/fb0")), 0o777, 0, 0);
    }
    net::init();
    // the drivers from OpenBSD take the devices that are left
    compat::bsd::init();
    // ------------------------------------------------------------- storage
    let ndisks = crate::drivers::block::init();
    klog!("block: {} disk(s) (AHCI SATA + NVMe)", ndisks);
    if let Some(k) = limine::EXECUTABLE_FILE.response() {
        let f = unsafe { &*k.file };
        crate::fs::persist::BOOT_FILES.lock()[0] = (f.address as u64, f.size);
    }
    let mut found_initrd = false;
    let mut root_loaded = false;
    if let Some(spec) = cmdline_arg("root") {
        match crate::drivers::block::find(spec) {
            Some(b) if crate::fs::ext2::probe(b) => match crate::fs::diskroot::mount_root(b) {
                Ok((inodes, _)) => { klog!("VFS: mounted root (ext3) from /dev/{} ({} inodes in use)", crate::drivers::block::name(b), inodes); root_loaded = true; }
                Err(e) => klog!("\x1b[31mVFS: cannot mount root from {}: {}; falling back to the boot image\x1b[0m", spec, e),
            },
            Some(b) => match crate::fs::persist::load(b) {
                Ok(st) => {
                    klog!("VFS: loaded the old-format root image from /dev/{} ({} files, {} dirs, {} links)", crate::drivers::block::name(b), st.files, st.dirs, st.links);
                    root_loaded = true;
                    // FreeTNU 0.2 kept the root as an image of a RAM tree: move it to ext3
                    if cmdline_arg("noconvert").is_none() {
                        match crate::fs::diskroot::convert_legacy(b) {
                            Ok(()) => {
                                *crate::fs::persist::ROOTDEV.lock() = None;
                                match crate::fs::diskroot::mount_root(b) {
                                    Ok((inodes, _)) => klog!("VFS: mounted root (ext3) from /dev/{} ({} inodes in use)", crate::drivers::block::name(b), inodes),
                                    Err(e) => klog!("\x1b[31mVFS: cannot mount the converted root: {}\x1b[0m", e),
                                }
                            }
                            Err(e) => {
                                klog!("\x1b[31mext3: conversion failed ({}); writing the old image back\x1b[0m", e);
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
        for (i, f) in m.modules().enumerate() {
            if i == 0 { crate::fs::persist::BOOT_FILES.lock()[1] = (f.address as u64, f.size); }
            if root_loaded { found_initrd = true; continue; }
            let mut data = unsafe { core::slice::from_raw_parts(f.address, f.size as usize) };
            if data.len() > 2 && data[0] == 0x1f && data[1] == 0x8b {
                let t0 = crate::arch::pit::uptime_us();
                match fs::initrd::gunzip(data) {
                    Ok((a, n)) => {
                        klog!("initramfs: unpacked {} MiB of gzip into {} MiB in {} ms", data.len() >> 20, n >> 20, (crate::arch::pit::uptime_us() - t0) / 1000);
                        data = unsafe { core::slice::from_raw_parts(a as *const u8, n as usize) };
                    }
                    Err(e) => { klog!("\x1b[31minitramfs: {}\x1b[0m", e); continue; }
                }
            }
            if i == 0 { *crate::fs::persist::IMAGE.lock() = (data.as_ptr() as u64, data.len() as u64); }
            let st = fs::initrd::load(data, if i == 0 { Some(0) } else { None });
            klog!("Unpacking initramfs {} ({} KiB): {} files, {} dirs, {} links",
                limine::cstr(f.path), f.size / 1024, st.files, st.dirs, st.links);
            found_initrd = true;
        }
    }
    if !found_initrd && !root_loaded { klog!("\x1b[31mNo initramfs found!\x1b[0m"); }
    let _ = vfs::mkdir_p("/boot", 0o755, 0, 0);
    if !crate::fs::persist::boot_file(0).is_empty() { let _ = vfs::unlink("/boot/freetnu", false); let _ = vfs::create("/boot/freetnu", Kind::Dev(Device::BootFile(0)), 0o444, 0, 0); }
    if !crate::fs::persist::boot_file(1).is_empty() { let _ = vfs::unlink("/boot/initrd.tar", false); let _ = vfs::create("/boot/initrd.tar", Kind::Dev(Device::BootFile(1)), 0o444, 0, 0); }
    if let Ok(n) = vfs::lookup("/tmp", true) { n.inner.lock().mode = 0o1777; }
    let host = vfs::read_file("/etc/hostname").and_then(|d| String::from_utf8(d).ok()).map(|s| String::from(s.trim())).unwrap_or(String::from("freetnu"));
    *syscall::HOSTNAME.lock() = host;

    // -------------------------------------------------------------- userland
    proc::init();
    let init = cmdline_arg("init").unwrap_or("/sbin/bootd");
    klog!("Run {} as init process", init);
    match proc::spawn_init(init, &[init]) {
        Ok(pid) => { klog!("init: started PID {}", pid); kthread::init(); }
        Err(e) => {
            klog!("\x1b[31mKernel panic - not syncing: no working init found (error {}). Try passing init= option.\x1b[0m", e);
            cpu::halt_forever();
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
    loop { cpu::sti(); cpu::hlt(); }
}

fn trace_word(rbp: u64, n: usize) -> u64 {
    let mut r = rbp;
    for i in 0..=n {
        if r < 0xffff_8000_0000_0000 || r & 7 != 0 { return 0; }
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
    crate::arch::smp::halt_others();
    unsafe { console::force_unlock(); }
    kprintln!("\n\x1b[41;97m KERNEL PANIC \x1b[0m {}", info);
    let rbp: u64;
    unsafe { core::arch::asm!("mov {}, rbp", out(reg) rbp); }
    let trace = trap::backtrace(rbp);
    let mut detail = alloc::vec::Vec::new();
    if let Some(l) = info.location() { detail.push(alloc::format!("{} line {}", l.file(), l.line())); }
    let msg = alloc::format!("{}", info.message());
    for chunk in msg.as_bytes().chunks(72).take(2) { detail.push(alloc::string::String::from_utf8_lossy(chunk).into_owned()); }
    detail.push(alloc::format!("pid {} - call trace {}", proc::current_pid(), trace));
    drivers::bsod::show("KERNEL_PANIC", 0x0000_00E2, [trace_word(rbp, 0), trace_word(rbp, 1), proc::current_pid() as u64, 0], &detail);
    cpu::halt_forever();
}
