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
pub mod xhci;
pub mod hid;
pub mod rfkill;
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
pub mod touchpad;
pub mod sound;
pub mod sof;
pub mod power;
pub mod sleep;

/// sysfs-style attribute files (vfs Device::Attr): 0-299 gpu, 300-379 ACPI, 380+ laptop,
/// 1000-1099 power, 2000-2099 /proc/sys and /proc/net/filter
pub fn attr_read(id: u16) -> alloc::string::String {
    match id { crate::cgroup::FIRST_ID.. => crate::cgroup::attr_read(id), 0..=299 => gpu::attr_read(id), 300..=379 => aml::attr_read(id), 393 => input::devices(), 394 => xhci::report(), 395 => touchpad::report(), 396 => sound::cards(), 397 => sound::report(), 398 => alloc::string::String::new(), 1000..=1099 => power::attr_read(id), 2101 => splash::read(), 2102 => crate::sysctl::uuid(), 2000..=2099 => crate::sysctl::attr_read(id), crate::binfmt::FIRST_ID..=crate::binfmt::LAST_ID => crate::binfmt::attr_read(id), _ => laptop::attr_read(id) }
}
pub fn attr_write(id: u16, data: &[u8]) -> i64 {
    match id { crate::cgroup::FIRST_ID.. => crate::cgroup::attr_write(id, data), 0..=299 => gpu::attr_write(id, data), 300..=379 => aml::attr_write(id, data), 398 => bsod::sysrq(data), 1000..=1099 => power::attr_write(id, data), 2100 => crate::kmod::attr_write(data), 2101 => splash::write(data), 2000..=2099 => crate::sysctl::attr_write(id, data), crate::binfmt::FIRST_ID..=crate::binfmt::LAST_ID => crate::binfmt::attr_write(id, data), _ => laptop::attr_write(id, data) }
}
pub mod firmware;
pub mod fwcfg;
pub mod net;
pub mod block;
pub mod input;
pub mod wlan;
pub mod virtio;
