//! UEFI runtime services: ResetSystem for reboot and poweroff (used after
//! ACPI, as Linux does on EFI machines). The firmware keeps physical
//! addressing (SetVirtualAddressMap is never called), so the call runs on a
//! temporary page table that identity-maps the low 4 GiB plus the pages
//! around the runtime tables, and shares the kernel half.
use crate::mm::{phys_to_virt, pmm};
use core::sync::atomic::{AtomicU64, Ordering::Relaxed};

pub const RESET_COLD: u32 = 0;
pub const RESET_SHUTDOWN: u32 = 2;

static SYSTAB: AtomicU64 = AtomicU64::new(0);

pub fn init() -> bool {
    let Some(r) = crate::limine::EFI_SYSTEM_TABLE.response() else { return false };
    let mut st = r.address;
    if st == 0 { return false; }
    if st >= crate::mm::hhdm() { st -= crate::mm::hhdm(); }
    crate::mm::paging::map_phys(st, 128, false);
    // "IBI SYST" signature
    let sig = unsafe { core::ptr::read_unaligned(phys_to_virt(st) as *const u64) };
    if sig != 0x5453_5953_2049_4249 { return false; }
    SYSTAB.store(st, Relaxed);
    true
}

pub fn available() -> bool { SYSTAB.load(Relaxed) != 0 }

fn table(phys: u64) -> &'static mut [u64; 512] { unsafe { &mut *(phys_to_virt(phys) as *mut [u64; 512]) } }

/// Identity-map the 2 MiB page holding `addr` (lower half only).
fn map_2m(pml4: u64, addr: u64) -> Option<()> {
    const P: u64 = 1; const W: u64 = 2; const PS: u64 = 0x80; const A: u64 = 0x000f_ffff_ffff_f000;
    let (i4, i3, i2) = ((addr >> 39) & 511, (addr >> 30) & 511, (addr >> 21) & 511);
    if i4 >= 256 { return None; }
    let t4 = table(pml4);
    if t4[i4 as usize] & P == 0 { t4[i4 as usize] = pmm::alloc_zeroed()? | P | W; }
    let t3 = table(t4[i4 as usize] & A);
    if t3[i3 as usize] & P == 0 { t3[i3 as usize] = pmm::alloc_zeroed()? | P | W; }
    let t2 = table(t3[i3 as usize] & A);
    t2[i2 as usize] = (addr & !0x1f_ffff) | P | W | PS;
    Some(())
}

/// Call RT->ResetSystem. Returns only if the firmware call failed.
pub fn reset_system(kind: u32) {
    let st = SYSTAB.load(Relaxed);
    if st == 0 { return; }
    unsafe {
        let rt: u64 = core::ptr::read_unaligned(phys_to_virt(st + 88) as *const u64);
        if rt == 0 { return; }
        crate::mm::paging::map_phys(rt, 112, false);
        let f: u64 = core::ptr::read_unaligned(phys_to_virt(rt + 104) as *const u64);
        if f == 0 { return; }
        let Some(pml4) = pmm::alloc_zeroed() else { return };
        let k = table(crate::mm::paging::kernel_pml4());
        let n = table(pml4);
        n[256..].copy_from_slice(&k[256..]);
        let mut a = 0u64;
        while a < (4u64 << 30) { if map_2m(pml4, a).is_none() { return; } a += 2 << 20; }
        for p in [st, rt, f] {
            let base = p & !((32 << 20) - 1);
            for j in 0..16 { let _ = map_2m(pml4, base + j * (2 << 20)); }
        }
        let old = crate::arch::cpu::read_cr3();
        core::arch::asm!("mov cr3, {}", in(reg) pml4, options(nostack));
        let reset: extern "efiapi" fn(u32, u64, u64, *const u8) = core::mem::transmute(f);
        reset(kind, 0, 0, core::ptr::null());
        core::arch::asm!("mov cr3, {}", in(reg) old, options(nostack));
    }
}
