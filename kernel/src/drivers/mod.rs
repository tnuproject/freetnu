pub mod smbios;
pub mod serial;
pub mod fb;
pub mod console;
pub mod splash;
pub mod bsod;
pub mod irq;
pub mod keyboard;
pub mod rtc;
pub mod acpi;
pub mod efi;
pub mod pci;
pub mod pcipower;
pub mod pciroom;
pub mod oldiso;
pub mod oldusb;
#[cfg(target_arch = "x86_64")]
pub mod vtd;
pub mod vmd;
pub mod xhci;
pub mod hid;
pub mod hiddev;
pub mod hidraw;
pub mod evdev;
pub mod ff;
pub mod rfkill;
pub mod ttyusb;
pub mod uhid;
pub mod usbsysfs;
pub mod uvc;
pub mod uaudio;
pub mod fbdev;
pub mod drm;
pub mod gpu;
pub mod gfxtest;
pub mod gfxsysfs;
pub mod aml;
pub mod laptop;
pub mod latency;
pub mod touchpad;
pub mod ps2pad;
pub mod sound;
pub mod cards;
pub mod hdmi;
pub mod ac97;
pub mod acp;
pub mod sof;
pub mod power;
pub mod cpufreq;
pub mod thermal;
pub mod gpio;
pub mod sleep;

/// A program was ended in the middle of a request to a driver (guard.rs): what it had locked is free
/// for the others.
pub fn let_go() { xhci::let_go(); sound::let_go(); uvc::let_go(); uaudio::let_go(); cards::let_go(); hdmi::let_go(); evdev::let_go(); hidraw::let_go(); uhid::let_go(); }
/// sysfs-style attribute files (vfs Device::Attr): 0-299 gpu, 300-379 ACPI, 380+ laptop,
/// 1000-1099 power, 2000-2099 /proc/sys and /proc/net/filter, 2100-2105 one file each
pub fn attr_read(id: u16) -> alloc::string::String {
    match id { crate::cgroup::FIRST_ID.. => crate::cgroup::attr_read(id), 0..=299 => gpu::attr_read(id), 300..=379 => aml::attr_read(id), 393 => input::devices(), 394 => xhci::report(), 395 => touchpad::report(), 396 => sound::cards(), 397 => sound::report(), 398 => alloc::string::String::new(), 399 => crate::guard::report(), 2103 => net::report(), 2104 => keyboard::escaped(), 1000..=1099 => power::attr_read(id), thermal::FIRST_ID..=thermal::LAST_ID => thermal::attr_read(id), 2101 => splash::read(), 2102 => crate::sysctl::uuid(), 2105 => crate::laststop::level_read(), 2000..=2099 => crate::sysctl::attr_read(id), crate::binfmt::FIRST_ID..=crate::binfmt::LAST_ID => crate::binfmt::attr_read(id), _ => laptop::attr_read(id) }
}
pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    match id { crate::cgroup::FIRST_ID.. => crate::cgroup::attr_write(id, data), 0..=299 => gpu::attr_write(id, data), 300..=379 => aml::attr_write(id, data), 398 => bsod::sysrq(data), 1000..=1099 => power::attr_write(id, data), thermal::FIRST_ID..=thermal::LAST_ID => -13, 2100 => crate::kmod::attr_write(data), 2101 => splash::write(data), 2105 => crate::laststop::level_write(data), 2000..=2099 => crate::sysctl::attr_write(id, data), crate::binfmt::FIRST_ID..=crate::binfmt::LAST_ID => crate::binfmt::attr_write(id, data), _ => laptop::attr_write(id, data) }
}
pub mod firmware;
pub mod fwcfg;
pub mod net;
pub mod block;
pub mod input;
pub mod wlan;
pub mod virtio;
