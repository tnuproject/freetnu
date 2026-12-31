//! PCs: x86_64.
mod copy;
pub mod cpu;
pub mod fpu;
pub mod gdt;
pub mod idt;
pub mod lapic;
pub mod pic;
pub mod pit;
pub mod ports;
pub mod start;
pub mod syscall_entry;
pub mod tsc;
pub mod user;
pub mod vdso;
pub mod wake;
use super::smp;
