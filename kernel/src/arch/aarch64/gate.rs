//! The kernel's half has page tables of its own here (TTBR1): what the gate of
//! a PC is for is not needed.
pub fn set_kernel_stack(_: u64) {}
pub fn twin_new(_: u64) -> bool { true }
pub fn twin_sync(_: u64, _: usize) {}
pub fn twin_drop(_: u64) {}
