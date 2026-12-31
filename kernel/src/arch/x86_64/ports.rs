//! IN and OUT of programs that asked for ports (ioperm, iopl). The processor
//! never lets a program touch one: it faults, and the instruction is carried
//! out here if the program may. So nobody can switch the interrupts off, as
//! IOPL 3 would let them, and there is no table to load at each switch.
use super::{cpu, idt::TrapFrame};
use crate::proc;

/// The program's general protection fault: was it one of these?
pub fn carry_out(tf: &mut TrapFrame) -> bool {
    let (all, map) = proc::with_current(|p| (p.iopl == 3, p.ports.clone()));
    if !all && map.is_none() { return false; }
    let Some(space) = proc::current_space() else { return false };
    let mut code = [0u8; 15];
    // (the instruction may be the last one of its page)
    let there = if space.read(tf.rip, &mut code) { 15 } else { let n = (4096 - (tf.rip & 4095)).min(15) as usize; if !space.read(tf.rip, &mut code[..n]) { return false; } n };
    let (mut i, mut word, mut rep) = (0, false, false);
    while i < there {
        match code[i] {
            0x66 => word = true,
            0xF2 | 0xF3 => rep = true,
            0x67 | 0x2E | 0x36 | 0x3E | 0x26 | 0x64 | 0x65 => {}
            0x40..=0x4F if tf.cs & 0xffff == super::gdt::USER_CS as u64 => {}
            _ => break,
        }
        i += 1;
    }
    if i >= there { return false; }
    let op = code[i];
    let (port, len) = match op {
        0xE4..=0xE7 if i + 1 < there => (code[i + 1] as u16, i + 2),
        0xEC..=0xEF | 0x6C..=0x6F => (tf.rdx as u16, i + 1),
        _ => return false,
    };
    let size = if op & 1 == 0 { 1 } else if word { 2 } else { 4 };
    let may = |p: u32| all || p < 65536 && map.as_ref().is_some_and(|m| m[p as usize / 8] >> (p % 8) & 1 == 0);
    if !(0..size).all(|k| may(port as u32 + k as u32)) { return false; }
    let get = || unsafe { match size { 1 => cpu::inb(port) as u32, 2 => cpu::inw(port) as u32, _ => cpu::inl(port) } };
    let set = |v: u32| unsafe { match size { 1 => cpu::outb(port, v as u8), 2 => cpu::outw(port, v as u16), _ => cpu::outl(port, v) } };
    if op >= 0x6C && op <= 0x6F {
        // INS, OUTS: some at a time, the rest is the same instruction again
        let step = if tf.rflags & 1 << 10 != 0 { (size as u64).wrapping_neg() } else { size as u64 };
        let mut left = if rep { tf.rcx } else { 1 };
        for _ in 0..left.min(1024) {
            let mut b = [0u8; 4];
            if op < 0x6E {
                b = get().to_le_bytes();
                if !space.write(tf.rdi, &b[..size]) { return false; }
                tf.rdi = tf.rdi.wrapping_add(step);
            } else {
                if !space.read(tf.rsi, &mut b[..size]) { return false; }
                set(u32::from_le_bytes(b));
                tf.rsi = tf.rsi.wrapping_add(step);
            }
            left -= 1;
            if rep { tf.rcx = left; }
        }
        if left != 0 { return true; }
    } else if op & 2 == 0 {
        let v = get() as u64;
        tf.rax = match size { 1 => tf.rax & !0xff | v, 2 => tf.rax & !0xffff | v, _ => v };
    } else { set(tf.rax as u32); }
    tf.rip += len as u64;
    true
}
