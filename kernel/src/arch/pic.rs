//! Legacy 8259 PIC: remapped to vectors 0x20..0x2F.
use super::cpu::{inb, io_wait, outb};

pub const IRQ_BASE: u8 = 0x20;

pub fn init() {
    unsafe {
        outb(0x20, 0x11); io_wait();
        outb(0xA0, 0x11); io_wait();
        outb(0x21, IRQ_BASE); io_wait();
        outb(0xA1, IRQ_BASE + 8); io_wait();
        outb(0x21, 4); io_wait();
        outb(0xA1, 2); io_wait();
        outb(0x21, 1); io_wait();
        outb(0xA1, 1); io_wait();
        outb(0x21, 0xFF);
        outb(0xA1, 0xFF);
    }
}

pub fn unmask(irq: u8) {
    unsafe {
        if irq < 8 {
            outb(0x21, inb(0x21) & !(1 << irq));
        } else {
            outb(0xA1, inb(0xA1) & !(1 << (irq - 8)));
            outb(0x21, inb(0x21) & !(1 << 2));
        }
    }
}

pub fn eoi(irq: u8) {
    unsafe {
        if irq >= 8 { outb(0xA0, 0x20); }
        outb(0x20, 0x20);
    }
}
