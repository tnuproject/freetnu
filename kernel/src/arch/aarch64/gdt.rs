//! What a program has besides its registers: the pointer to its thread's data
//! (TPIDR_EL0). The segments of the PC exist in name only.
use super::cpu::sysreg;

pub const KERNEL_CS: u16 = 0;
pub const KERNEL_DS: u16 = 0;
pub const USER32_CS: u16 = 0;
pub const USER_DS: u16 = 0;
pub const USER_CS: u16 = 0;
pub const LDT_ENTRIES: usize = 0;
pub const TLS_MIN: usize = 12;

pub fn init() {}
pub fn init_cpu(_: usize) {}
pub fn reload(_: usize) {}
pub fn set_tls(_: &[u64; 3]) {}
pub fn set_ldt(_: Option<u64>) {}
pub fn is_null(_: u16) -> bool { true }
pub fn seg_fixup(_: &mut super::idt::TrapFrame) -> bool { false }
pub fn load_fs(_: u16, base: u64) { sysreg!(write "tpidr_el0", base); }
pub fn load_gs(_: u16, _: u64) {}
pub fn load_ds_es(_: u16, _: u16) {}
pub fn user_segs() -> (u16, u16) { (0, 0) }
pub fn user_ds_es() -> (u16, u16) { (0, 0) }
pub fn reload_user_segs() {}
pub fn desc_from_user(_: u32, _: u32, _: u32) -> Option<u64> { None }
pub fn tls_desc(_: u32, _: u32, _: u32) -> Option<u64> { None }
/// A program sets the pointer itself, without a system call: what it is now.
pub fn thread_pointer() -> Option<u64> { Some(sysreg!(read "tpidr_el0")) }
