//! SVC is an exception like the others (idt.rs), and the stack is right
//! after every way out of the kernel.
pub const SYSCALL_VECTOR: u64 = 0x80;
pub fn init() {}
