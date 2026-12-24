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

pub fn mask(irq: u8) {
    unsafe {
        if irq < 8 { outb(0x21, inb(0x21) | 1 << irq); } else { outb(0xA1, inb(0xA1) | 1 << (irq - 8)); }
    }
}

/// Is `irq` really being served (IRQ 7 and 15 are also what the 8259 reports
/// when a request went away before it was acknowledged)?
pub fn in_service(irq: u8) -> bool {
    unsafe {
        let port = if irq < 8 { 0x20 } else { 0xA0 };
        outb(port, 0x0B); // read ISR
        let isr = inb(port);
        outb(port, 0x0A); // back to IRR
        isr & (1 << (irq & 7)) != 0
    }
}

/// Level-triggered (PCI) rather than edge-triggered (ISA), from the ELCR.
pub fn level_triggered(irq: u8) -> bool {
    unsafe { (inb(0x4D0) as u16 | (inb(0x4D1) as u16) << 8) & (1 << irq) != 0 }
}

/// The masks and the trigger modes, for suspend to RAM.
pub fn save() -> [u8; 4] { unsafe { [inb(0x21), inb(0xA1), inb(0x4D0), inb(0x4D1)] } }
pub fn restore(s: [u8; 4]) {
    init();
    unsafe { outb(0x4D0, s[2]); outb(0x4D1, s[3]); outb(0x21, s[0]); outb(0xA1, s[1]); }
}
