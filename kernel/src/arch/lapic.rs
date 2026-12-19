//! Local APIC timer as the system tick, for machines whose chipset gates the
//! 8254 PIT clock (common on recent Intel laptops): there IRQ0 never fires,
//! so nothing that sleeps would ever wake up. Same vector (32) and rate as
//! the PIT tick; calibrated against the TSC. xAPIC (MMIO) and x2APIC (MSRs).
use super::cpu::{inb, outb, rdmsr, rdtsc, wrmsr};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static X2: AtomicBool = AtomicBool::new(false);
static MMIO: AtomicU64 = AtomicU64::new(0);

const SVR: u32 = 0xF0;
const EOI: u32 = 0xB0;
const LVT_TIMER: u32 = 0x320;
const LVT_LINT0: u32 = 0x350;
const LVT_LINT1: u32 = 0x360;
const TMR_INIT: u32 = 0x380;
const TMR_CUR: u32 = 0x390;
const TMR_DIV: u32 = 0x3E0;
const TIMER_VECTOR: u32 = 32;

pub fn active() -> bool { ACTIVE.load(Ordering::Relaxed) }

fn rd(reg: u32) -> u32 {
    if X2.load(Ordering::Relaxed) { unsafe { rdmsr(0x800 + (reg >> 4)) as u32 } }
    else { unsafe { core::ptr::read_volatile((MMIO.load(Ordering::Relaxed) + reg as u64) as *const u32) } }
}
fn wr(reg: u32, v: u32) {
    if X2.load(Ordering::Relaxed) { unsafe { wrmsr(0x800 + (reg >> 4), v as u64) } }
    else { unsafe { core::ptr::write_volatile((MMIO.load(Ordering::Relaxed) + reg as u64) as *mut u32, v) } }
}

pub fn eoi() { wr(EOI, 0); }

/// True if PIT channel 0 is counting (read its counter twice, ~2 ms apart).
pub fn pit_counts() -> bool {
    let read = || unsafe { outb(0x43, 0x00); let lo = inb(0x40) as u16; let hi = inb(0x40) as u16; lo | hi << 8 };
    let a = read();
    let mut changed = false;
    let start = rdtsc();
    let span = super::pit::tsc_mhz().max(1) * 2_000; // ~2 ms
    while rdtsc() - start < span {
        if read() != a { changed = true; break; }
    }
    changed
}

fn delay_us(us: u64) {
    let start = rdtsc();
    let span = super::pit::tsc_mhz().max(1) * us;
    while rdtsc() - start < span { core::hint::spin_loop(); }
}

/// Start the LAPIC timer at `hz`. Returns false if there is no usable APIC.
pub fn start_timer(hz: u64) -> bool {
    let c = super::cpu::cpuid(1, 0);
    if c.edx & (1 << 9) == 0 { crate::klog!("lapic: no local APIC"); return false; }
    let mut base = unsafe { rdmsr(0x1B) };
    if base & (1 << 11) == 0 { base |= 1 << 11; unsafe { wrmsr(0x1B, base) }; }
    if base & (1 << 10) != 0 {
        X2.store(true, Ordering::Relaxed);
    } else {
        let phys = base & 0xFFFF_F000;
        MMIO.store(crate::drivers::net::map_mmio(phys, 0x1000), Ordering::Relaxed);
    }
    // software-enable, spurious vector 0xFF; keep the 8259 reachable through
    // LINT0 (ExtINT) if the firmware left it masked
    wr(SVR, rd(SVR) | 0x1FF);
    if rd(LVT_LINT0) & (1 << 16) != 0 { wr(LVT_LINT0, 0x700); }
    if rd(LVT_LINT1) & (1 << 16) != 0 { wr(LVT_LINT1, 0x400); }
    // calibrate: count down from max for 10 ms (masked, one-shot)
    wr(TMR_DIV, 0x3); // divide by 16
    wr(LVT_TIMER, 1 << 16 | TIMER_VECTOR);
    wr(TMR_INIT, 0xFFFF_FFFF);
    delay_us(10_000);
    let elapsed = 0xFFFF_FFFFu32 - rd(TMR_CUR);
    wr(TMR_INIT, 0);
    let per_tick = (elapsed as u64 * 100 / hz).max(1);
    if elapsed < 1000 { crate::klog!("lapic: timer does not count ({} in 10 ms)", elapsed); return false; }
    wr(LVT_TIMER, 1 << 17 | TIMER_VECTOR); // periodic, unmasked
    wr(TMR_INIT, per_tick as u32);
    ACTIVE.store(true, Ordering::Relaxed);
    crate::klog!("lapic: timer tick at {} Hz ({}, {} counts per tick)", hz, if X2.load(Ordering::Relaxed) { "x2APIC" } else { "xAPIC" }, per_tick);
    true
}
