//! PCs: x86_64.
/// A piece of assembler that is taken out at the start where the processor does
/// not need it (spec.rs says what the numbers stand for).
macro_rules! fix {
    ($what:literal, $($line:literal),* $(,)?) => { concat!("661:\n", $($line, "\n",)* "662:\n.pushsection .fixes, \"a\"\n.long 661b - .\n.2byte 662b - 661b, ", $what, "\n.popsection\n") };
}
use fix;
mod copy;
pub mod cpu;
pub mod fpu;
pub mod gdt;
pub mod gate;
pub mod idt;
pub mod lapic;
pub mod pic;
pub mod pit;
pub mod ports;
pub mod spec;
pub mod start;
pub mod syscall_entry;
pub mod tsc;
pub mod user;
pub mod vdso;
pub mod wake;
use super::smp;
