//! Suspend: to RAM (ACPI S3) and to idle (S0, the only way on many recent
//! laptops, where the platform powers itself down once every device and
//! every processor is asleep).
//!
//! A kernel thread on the boot processor does it, step by step:
//!
//! 1. programs stop (`power::frozen`), kernel threads go on;
//! 2. files are written out; the drivers from OpenBSD are told
//!    (DVACT_QUIESCE: they may sleep; displays go off here);
//! 3. nothing but this thread runs, the other processors stop;
//! 4. every driver puts its device to sleep;
//! 5. S3: the wake-up address goes to the firmware, the machine goes off,
//!    and comes back in arch/wake.rs; idle: this processor waits in its
//!    deepest state and looks for a reason to wake up now and then;
//! 6. everything again in the opposite order. After S3 the devices have
//!    forgotten everything: PCI configuration is written back and the drivers
//!    set their devices up again.
use super::{acpi, pci, power};
use crate::arch::{lapic, pic, pit, smp, wake};
use crate::kthread;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};

static BUSY: AtomicBool = AtomicBool::new(false);
static CHAN: u8 = 0;
/// how often it worked, and what went wrong last (/sys/power/suspend_stats)
pub static GOOD: AtomicU64 = AtomicU64::new(0);
pub static BAD: AtomicU64 = AtomicU64::new(0);

/// OpenBSD's DVACT_ numbers (sys/device.h)
const QUIESCE: i32 = 2;
const SUSPEND: i32 = 3;
const RESUME: i32 = 4;
const WAKEUP: i32 = 5;

/// Can this machine suspend to RAM? If not, why.
pub fn deep() -> Result<(), &'static str> {
    if crate::cmdline_arg("s3") == Some("off") { return Err("s3=off"); }
    if !acpi::has_s3() { return Err("the firmware has no S3 state"); }
    if wake::page() == 0 { return Err("no memory below 1 MiB"); }
    super::gpu::outlives_s3()
}

/// Start to suspend. The programs stop before they run another instruction,
/// this one included.
pub fn request(deep: bool) -> i64 {
    if BUSY.swap(true, Relaxed) { return -16; }
    if deep { if let Err(e) = self::deep() { crate::klog!("PM: no suspend to RAM: {}", e); BUSY.store(false, Relaxed); return -22; } }
    power::freeze(1, 0);
    kthread::spawn("suspend", move || {
        let ok = run(deep);
        if ok { GOOD.fetch_add(1, Relaxed); } else { BAD.fetch_add(1, Relaxed); }
        BUSY.store(false, Relaxed);
    });
    0
}

fn pause(ms: u64) { kthread::ksleep(&CHAN as *const u8 as usize, ms, false); }

fn run(deep: bool) -> bool {
    let me = crate::proc::with_current(|p| { p.cpus = 1; p.pid });
    let t0 = pit::uptime_ms();
    while smp::id() != 0 && pit::uptime_ms() - t0 < 1000 { kthread::yield_now(); pause(1); }
    crate::klog!("PM: suspend entry ({})", if deep { "deep" } else { "s2idle" });
    // programs that are in the kernel come out of it, or sleep there
    // (and the key that started it is let go)
    let t = pit::uptime_ms();
    loop { pause(20); if !super::input::key_down() || pit::uptime_ms() - t > 800 { break; } }
    crate::fs::volume::sync_all();
    let mut ok = smp::id() == 0;
    let mut quiet = false;
    let mut lost = false;
    if ok {
        quiet = true;
        super::touchpad::suspend();
        ok = crate::compat::bsd::activate(QUIESCE);
        if !ok { crate::klog!("PM: a device refuses to be suspended"); }
    }
    if ok {
        power::freeze(2, me);
        let t = pit::uptime_ms();
        while (1..smp::count()).any(|i| smp::cpu(i).current.load(Relaxed) != 0) && pit::uptime_ms() - t < 1000 { pause(2); }
        ok = smp::park_others();
        if ok { ok = if deep { lost = ram(); lost } else { idle() }; }
        // (in idle the caches are kept, but the processors start anew all the same)
        let n = smp::unpark();
        if n + 1 < smp::count() { crate::klog!("PM: {} of {} CPUs are back", n + 1, smp::count()); }
        super::xhci::resume();
        // programs may run from a USB disk: it has to be there again first
        let t = pit::uptime_ms();
        while !super::xhci::rejoin() && pit::uptime_ms() - t < 10_000 { pause(20); }
        super::xhci::give_up();
        super::sound::resume();
    }
    power::freeze(1, 0);
    crate::proc::runq::mark_all();
    if quiet { super::touchpad::resume(); crate::compat::bsd::activate(WAKEUP); }
    if lost { crate::net::with(|n| for i in n.ifs.iter_mut() { i.driver.resume(); }); }
    acpi::woke();
    power::freeze(0, 0);
    crate::proc::runq::mark_all();
    smp::kick_idle();
    crate::proc::event();
    crate::klog!("PM: suspend exit{}", if ok { "" } else { " (it did not work)" });
    ok
}

/// Drivers that must not sleep from here on: the deepest part.
fn devices_off(keys: bool) -> bool {
    super::sound::suspend();
    super::xhci::suspend(keys);
    super::virtio::suspend();
    let ok = crate::compat::bsd::activate(SUSPEND);
    super::block::suspend();
    ok
}
fn devices_on(lost: bool) {
    super::block::resume(lost);
    super::virtio::resume();
    crate::compat::bsd::activate(RESUME);
}

fn ram() -> bool {
    let config = pci::save();
    if !devices_off(false) { crate::klog!("PM: a device does not go to sleep"); devices_on(false); return false; }
    acpi::prepare_to_sleep(3);
    let display = super::gpu::save_mode();
    let (apic, legacy) = (lapic::save(), pic::save());
    let (before, clock) = (pit::uptime_us(), super::rtc::unix_time());
    let woke = wake::sleep(acpi::enter_s3);
    if !woke {
        crate::klog!("PM: the machine did not go to sleep");
        acpi::awake(3);
        devices_on(false);
        return false;
    }
    crate::arch::tsc::init();
    // the counter starts anywhere: the uptime goes on where it was
    pit::set_uptime_us(before);
    super::serial::init();
    pic::restore(legacy);
    pit::init();
    if let Some(a) = &apic { lapic::restore(a); }
    let off = super::rtc::unix_time().saturating_sub(clock);
    crate::time::slept(off * 1_000_000);
    power::lost();
    if !acpi::answers() {
        crate::klog!("PM: the firmware has not set up the chipset again");
        pci::restore_chipset(&config);
    }
    let why = acpi::awake(3);
    pci::restore(&config);
    super::irq::resume();
    super::gpu::restore_mode(display);
    super::keyboard::resume();
    crate::klog!("PM: awake after {} s ({})", off, why);
    devices_on(true);
    true
}

/// Every device that can goes to D3hot: a platform that powers itself down
/// waits for the last one. A PCI Express port follows when everything behind
/// it sleeps. Not the other bridges, not a USB controller that has to
/// tell of a key, and no display (its driver does that itself; without one the
/// picture would be gone). Says how many sleep, and who does not.
fn all_asleep() -> usize {
    if crate::cmdline_arg("d3") == Some("off") { return 0; }
    let all: alloc::vec::Vec<pci::PciDevice> = pci::DEVICES.lock().clone();
    let (mut n, mut up) = (0, alloc::string::String::new());
    for d in &all {
        if matches!(d.class, 3 | 6) { continue; }
        let usb = (d.class, d.subclass) == (0x0C, 3);
        match super::gpu::power_state(d) {
            Some(0) if !usb && super::gpu::set_power(d, 3) => n += 1,
            Some(3) => n += 1,
            _ => { let _ = core::fmt::Write::write_fmt(&mut up, format_args!(" {:02x}:{:02x}.{}", d.bus, d.dev, d.func)); }
        }
    }
    for d in all.iter().rev() {
        if (d.class, d.subclass) != (6, 4) || !super::pcipower::is_express((d.bus, d.dev, d.func)) { continue; }
        let r = pci::read32(d.bus, d.dev, d.func, 0x18);
        let behind = (r >> 8) as u8..=(r >> 16) as u8;
        if *behind.start() == 0 || all.iter().any(|x| behind.contains(&x.bus) && super::gpu::power_state(x) != Some(3)) { continue; }
        if super::gpu::power_state(d) == Some(0) && super::gpu::set_power(d, 3) { n += 1; }
    }
    crate::klog!("PM: {} devices in D3{}{}", n, if up.is_empty() { "" } else { ", awake:" }, up);
    n
}

fn idle() -> bool {
    let mut lost = false;
    let config = pci::save();
    let ok = devices_off(true);
    if ok {
        super::gpu::panel(false);
        lost = all_asleep() > 0;
        acpi::low_power_s0(true);
        let t = pit::uptime_us();
        let c = power::residency();
        power::wait_for_wakeup();
        // the boot processor idles now (this thread is the only one that may
        // run): its timer tick, slowed down, looks for a reason to wake up
        while power::waiting() { kthread::ksleep(power::wakeup_chan(), 10_000, false); }
        let us = pit::uptime_us() - t;
        acpi::low_power_s0(false);
        super::gpu::panel(true);
        // (a device that comes out of D3 may have reset itself)
        pci::restore(&config);
        super::irq::resume();
        crate::klog!("PM: awake after {} s ({}){}", us / 1_000_000, power::reason(), power::residency_report(&c, us));
    }
    devices_on(lost);
    ok
}
