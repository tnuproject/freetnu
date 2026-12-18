//! 16550 UART on COM1, used as a mirror of the kernel console.
use crate::arch::cpu::{inb, outb};
use core::sync::atomic::{AtomicBool, Ordering};

const COM1: u16 = 0x3F8;
static PRESENT: AtomicBool = AtomicBool::new(false);

pub fn init() -> bool {
    unsafe {
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x80);
        outb(COM1, 0x01); // 115200 baud
        outb(COM1 + 1, 0x00);
        outb(COM1 + 3, 0x03);
        outb(COM1 + 2, 0xC7);
        outb(COM1 + 4, 0x1E); // loopback test
        outb(COM1, 0xAE);
        if inb(COM1) != 0xAE { return false; }
        outb(COM1 + 4, 0x0F);
    }
    PRESENT.store(true, Ordering::Relaxed);
    true
}

pub fn write_byte(b: u8) {
    if !PRESENT.load(Ordering::Relaxed) { return; }
    unsafe {
        let mut guard = 0;
        while inb(COM1 + 5) & 0x20 == 0 && guard < 100_000 { guard += 1; }
        outb(COM1, b);
    }
}

pub fn write_str(s: &str) {
    for b in s.bytes() {
        if b == b'\n' { write_byte(b'\r'); }
        write_byte(b);
    }
}

pub fn present() -> bool { PRESENT.load(Ordering::Relaxed) }
