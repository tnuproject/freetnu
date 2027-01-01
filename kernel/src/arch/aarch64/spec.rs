//! What processors do ahead of time and take back leaves traces (Spectre,
//! Meltdown). On ARM the identification registers say which of them are out of
//! the question; for the others this kernel has nothing yet, and says so.
use alloc::string::{String, ToString};

pub const NO_BYPASS: u8 = 1;
pub const NO_BRANCH: u8 = 2;
pub const BYPASS_FOR_GOOD: u8 = 4;
pub const BRANCH_FOR_GOOD: u8 = 8;
pub const BYPASS_UNTIL_EXEC: u8 = 16;
pub fn by_task() -> (bool, bool) { (false, false) }
pub fn subject() -> (bool, bool) { (report("spec_store_bypass") != "Not affected", report("spectre_v2") != "Not affected") }
#[inline(always)] pub fn switch(_: u64, _: u8) {}
#[inline(always)] pub fn before_sleep() {}
pub fn init() {}
pub fn on_cpu() {}
pub fn tables() {}

/// A number from a program that chooses from `n` things: 0 if it is too
/// large, also for a processor that goes on before it has looked.
#[inline(always)]
pub fn within(i: usize, n: usize) -> usize {
    let r: usize;
    unsafe { core::arch::asm!("cmp {i}, {n}", "csel {r}, {i}, xzr, lo", "csdb", i = in(reg) i, n = in(reg) n, r = out(reg) r, options(nomem, nostack)); }
    r
}

/// Nothing that follows begins before everything up to here is certain.
#[inline(always)]
pub fn settle() { unsafe { core::arch::asm!("dsb sy", "isb", options(nostack)); } }

pub const NAMES: [&str; 18] = ["gather_data_sampling", "ghostwrite", "indirect_target_selection", "itlb_multihit", "l1tf", "mds", "meltdown", "mmio_stale_data", "reg_file_data_sampling", "retbleed",
    "spec_rstack_overflow", "spec_store_bypass", "spectre_v1", "spectre_v2", "srbds", "tsa", "tsx_async_abort", "vmscape"];

pub fn report(name: &str) -> String {
    let (pfr0, midr): (u64, u64);
    unsafe { core::arch::asm!("mrs {}, id_aa64pfr0_el1", "mrs {}, midr_el1", out(reg) pfr0, out(reg) midr, options(nomem, nostack)); }
    // Cortex-A35, A53, A55, A510, A520: nothing ahead of time that is seen
    let simple = midr >> 24 & 0xff == 0x41 && matches!(midr >> 4 & 0xfff, 0xD04 | 0xD03 | 0xD05 | 0xD46 | 0xD80);
    let apple = midr >> 24 & 0xff == 0x61;
    match name {
        "meltdown" if simple || apple || pfr0 >> 60 != 0 => "Not affected",
        "meltdown" => "Vulnerable",
        "spectre_v1" => "Mitigation: __user pointer sanitization",
        "spectre_v2" if simple || pfr0 >> 56 & 15 != 0 => "Not affected",
        "spectre_v2" => "Vulnerable",
        "spec_store_bypass" if simple => "Not affected",
        "spec_store_bypass" => "Vulnerable",
        _ => "Not affected",
    }.to_string()
}
pub fn bugs() -> String { String::new() }
pub fn say() {}
