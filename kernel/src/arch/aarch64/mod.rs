//! 64-bit ARM: computers that start by UEFI and describe themselves with ACPI
//! (QEMU's `virt`, servers, a Raspberry Pi with UEFI firmware).
//!
//! What a PC has and these do not (ports, the 8259 and 8254, segments, MSRs)
//! is here as something that finds nothing, so that drivers which look for it
//! need no conditions of their own.
mod copy;
pub mod cpu;
pub mod fpu;
pub mod gate;
pub mod gdt;
pub mod gic;
pub mod idt;
pub mod its;
pub mod lapic;
pub mod nr;
pub mod pic;
pub mod pit;
pub mod spec;
pub mod start;
pub mod syscall_entry;
pub mod tables;
pub mod tsc;
pub mod user;
pub mod vdso;
pub mod wake;
use super::smp;
