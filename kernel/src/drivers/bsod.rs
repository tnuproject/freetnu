//! The kernel panic screen: a full-screen stop message in the style of the
//! Windows XP era (white text on blue, 80x25 cells scaled to the display).
//! It is drawn straight into the framebuffer, so it also appears over the
//! desktop. The same text goes to the serial console.
//!
//! `panic=N` on the command line restarts the machine after N seconds;
//! otherwise it stays on screen.
use super::console::fb_raw;
use alloc::format;
use alloc::string::String;
use alloc::vec::Vec;
use noto_sans_mono_bitmap::{get_raster, get_raster_width, FontWeight, RasterHeight};

const BLUE: u32 = 0x0000AA;
const WHITE: u32 = 0xFFFFFF;

/// Stop codes, named like the classic bug checks.
pub fn stop_name(vector: u64) -> (&'static str, u32) {
    match vector {
        0 => ("DIVIDE_BY_ZERO_IN_KERNEL_MODE", 0x0000_007F),
        6 => ("ILLEGAL_INSTRUCTION_IN_KERNEL_MODE", 0x0000_001E),
        8 => ("UNEXPECTED_KERNEL_MODE_TRAP", 0x0000_007F),
        13 => ("KMODE_EXCEPTION_NOT_HANDLED", 0x0000_001E),
        14 => ("PAGE_FAULT_IN_NONPAGED_AREA", 0x0000_0050),
        18 => ("MACHINE_CHECK_EXCEPTION", 0x0000_009C),
        _ => ("KMODE_EXCEPTION_NOT_HANDLED", 0x0000_001E),
    }
}

/// Draw the stop screen. `detail`: lines for the technical section.
pub fn show(name: &str, code: u32, params: [u64; 4], detail: &[String]) {
    let mut text: Vec<String> = Vec::new();
    text.push(String::from("A problem has been detected and FreeTNU has been shut down to prevent"));
    text.push(String::from("damage to your computer."));
    text.push(String::new());
    text.push(String::from(name));
    text.push(String::new());
    text.push(String::from("If this is the first time you've seen this stop screen, restart your"));
    text.push(String::from("computer. If this screen appears again, follow these steps:"));
    text.push(String::new());
    text.push(String::from("Check that any new hardware or drivers are properly installed. Boot"));
    text.push(String::from("the \"safe mode\" entry of the boot menu, or add acpi.aml=0 or noxhci to"));
    text.push(String::from("the kernel command line, to rule out a faulty device."));
    text.push(String::new());
    text.push(String::from("Technical information:"));
    text.push(String::new());
    text.push(format!("*** STOP: 0x{:08X} (0x{:016X},0x{:016X},", code, params[0], params[1]));
    text.push(format!("                       0x{:016X},0x{:016X})", params[2], params[3]));
    text.push(String::new());
    for d in detail.iter().take(3) {
        let mut s = format!("***  {}", d);
        if s.len() > 78 { s.truncate(78); }
        text.push(s);
    }
    text.push(String::new());
    let plain = super::splash::plain();
    let secs = crate::cmdline_arg("panic").and_then(|v| v.parse::<u64>().ok()).unwrap_or(if plain { 8 } else { 0 });
    text.push(String::from("Beginning dump of kernel state to the serial console"));
    text.push(String::from("Kernel state dump complete."));
    if secs > 0 { text.push(format!("The computer will restart in {} seconds.", secs)); }
    else { text.push(String::from("Press the power button to restart the computer.")); }

    for l in &text { crate::kprintln!("{}", l); }
    if plain { calm(secs > 0); } else { draw(&text); }
    if secs > 0 {
        let t = crate::arch::pit::uptime_ms();
        while crate::arch::pit::uptime_ms() < t + secs * 1000 { core::hint::spin_loop(); }
        crate::drivers::acpi::reboot();
    }
}

/// The same for people who only use the computer: what happened and what comes
/// next, nothing else (the details are in the log).
fn calm(restarts: bool) {
    let Some((addr, width, height, stride, rs, gs, bs)) = fb_raw() else { return };
    let px = |x: usize, y: usize, c: u32| { if x < width && y < height { unsafe { (addr as *mut u32).add(y * stride + x).write_volatile(c << rs | c << gs | c << bs); } } };
    for y in 0..height { for x in 0..width { px(x, y, 0); } }
    let size = RasterHeight::Size24;
    let cw = get_raster_width(FontWeight::Regular, size);
    let lines = ["The computer had a problem and had to stop.", if restarts { "It starts again by itself in a moment." } else { "Hold the power button to turn it off, then turn it on again." }];
    for (i, l) in lines.iter().enumerate() {
        let (x0, y0) = (width.saturating_sub(l.len() * cw) / 2, height / 2 - 30 + i * 38);
        for (n, ch) in l.chars().enumerate() {
            let Some(r) = get_raster(ch, FontWeight::Regular, size) else { continue };
            for (gy, row) in r.raster().iter().enumerate() { for (gx, a) in row.iter().enumerate() { if *a != 0 { px(x0 + n * cw + gx, y0 + gy, if i == 0 { *a as u32 } else { *a as u32 * 5 / 8 }); } } }
        }
    }
}

fn draw(lines: &[String]) {
    let Some((addr, width, height, stride, rs, gs, bs)) = fb_raw() else { return };
    let col = |rgb: u32| -> u32 { (((rgb >> 16) & 0xff) << rs) | (((rgb >> 8) & 0xff) << gs) | ((rgb & 0xff) << bs) };
    let cw = get_raster_width(FontWeight::Regular, RasterHeight::Size16);
    // 80x25 cells filling the screen, like a text-mode display (a small
    // margin on the left, as on the real thing)
    let (cellw, cellh) = (width * 1000 / 82, height * 1000 / 25); // in 1/1000 pixels
    let ox = cellw / 1000;
    let put = |x: usize, y: usize, c: u32| { if x < width && y < height { unsafe { (addr as *mut u32).add(y * stride + x).write_volatile(c); } } };
    let blue = col(BLUE);
    for y in 0..height { for x in 0..width { put(x, y, blue); } }
    let mut shade = [0u32; 256];
    for a in 0..256u32 {
        let mix = |s: u32| -> u32 { ((((WHITE >> s) & 0xff) * a + ((BLUE >> s) & 0xff) * (255 - a)) / 255) << s };
        shade[a as usize] = col(mix(16) | mix(8) | mix(0));
    }
    for (row, line) in lines.iter().enumerate().take(25) {
        let (y0, y1) = (row * cellh / 1000, (row + 1) * cellh / 1000);
        for (i, ch) in line.chars().enumerate().take(80) {
            if ch == ' ' { continue; }
            let Some(r) = get_raster(ch, FontWeight::Regular, RasterHeight::Size16) else { continue };
            let g = r.raster();
            let (x0, x1) = (ox + i * cellw / 1000, ox + (i + 1) * cellw / 1000);
            for ty in y0..y1 {
                let gy = (ty - y0) * 16 / (y1 - y0).max(1);
                let Some(gl) = g.get(gy) else { continue };
                for tx in x0..x1 {
                    let gx = (tx - x0) * cw / (x1 - x0).max(1);
                    let a = gl.get(gx).copied().unwrap_or(0);
                    if a != 0 { put(tx, ty, shade[a as usize]); }
                }
            }
        }
    }
}

/// /proc/sysrq-trigger (root only): c = crash (shows this screen), s = sync,
/// b = reboot now, o = power off now.
pub fn init() {
    use crate::fs::vfs::{self, Device, Kind};
    let _ = vfs::create("/proc/sysrq-trigger", Kind::Dev(Device::Attr(398)), 0o200, 0, 0);
}

pub fn sysrq(data: &[u8]) -> i64 {
    match data.first() {
        Some(b'c') => panic!("sysrq triggered crash"),
        Some(b's') => { crate::fs::persist::sync(false); }
        Some(b'b') => crate::drivers::acpi::reboot(),
        Some(b'o') => crate::drivers::acpi::poweroff(),
        _ => {}
    }
    data.len() as i64
}
