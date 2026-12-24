//! Local APIC timer as the system tick, for machines whose chipset gates the
//! 8254 PIT clock (common on recent Intel laptops): there IRQ0 never fires,
//! so nothing that sleeps would ever wake up. Same vector (32) and rate as
//! the PIT tick; calibrated against the TSC. xAPIC (MMIO) and x2APIC (MSRs).
use super::cpu::{inb, outb, rdmsr, rdtsc, wrmsr};
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};

static ACTIVE: AtomicBool = AtomicBool::new(false);
static X2: AtomicBool = AtomicBool::new(false);
static MMIO: AtomicU64 = AtomicU64::new(0);
static PER_TICK: AtomicU64 = AtomicU64::new(0);
/// TSC-deadline mode (CPUID.1:ECX[24]): the application processors' timers
/// are one-shot deadlines in TSC cycles, re-armed on every tick and not
/// armed at all while the CPU is idle (tickless idle: an IPI wakes it).
static TSC_DL: AtomicBool = AtomicBool::new(false);
const MSR_TSC_DEADLINE: u32 = 0x6E0;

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
    let Some(per_tick) = setup(hz) else { return false };
    wr(LVT_TIMER, 1 << 17 | TIMER_VECTOR); // periodic, unmasked
    wr(TMR_INIT, per_tick as u32);
    ACTIVE.store(true, Ordering::Relaxed);
    crate::klog!("lapic: timer tick at {} Hz ({}, {} counts per tick)", hz, if X2.load(Ordering::Relaxed) { "x2APIC" } else { "xAPIC" }, per_tick);
    true
}

/// The BSP keeps the PIT as its tick, but the other CPUs need the local
/// APIC (IPIs, their own timers): enable it and calibrate, timer masked.
pub fn setup_for_smp(hz: u64) -> bool {
    if ACTIVE.load(Ordering::Relaxed) || PER_TICK.load(Ordering::Relaxed) != 0 { return true; }
    setup(hz).is_some()
}

/// This CPU's local APIC id.
pub fn id() -> u32 {
    if X2.load(Ordering::Relaxed) { unsafe { rdmsr(0x802) as u32 } } else { rd(0x20) >> 24 }
}

/// Enable this CPU's local APIC and calibrate its timer (left masked).
fn setup(hz: u64) -> Option<u64> {
    let c = super::cpu::cpuid(1, 0);
    if c.edx & (1 << 9) == 0 { crate::klog!("lapic: no local APIC"); return None; }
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
    if elapsed < 1000 { crate::klog!("lapic: timer does not count ({} in 10 ms)", elapsed); return None; }
    PER_TICK.store(per_tick, Ordering::Relaxed);
    // an invariant TSC is required too, or deadlines drift with the clock
    let dl = super::cpu::cpuid(1, 0).ecx & (1 << 24) != 0 && crate::cmdline_arg("notscdeadline").is_none();
    TSC_DL.store(dl, Ordering::Relaxed);
    Some(per_tick)
}

const ICR_LO: u32 = 0x300;
const ICR_HI: u32 = 0x310;

/// Fixed-delivery IPI to the CPU with local APIC id `dest`.
pub fn send_ipi(dest: u32, vector: u8) {
    if X2.load(Ordering::Relaxed) {
        unsafe { wrmsr(0x830, (dest as u64) << 32 | 1 << 14 | vector as u64); }
    } else {
        // wait for the previous IPI to be delivered
        for _ in 0..100_000 { if rd(ICR_LO) & (1 << 12) == 0 { break; } core::hint::spin_loop(); }
        wr(ICR_HI, dest << 24);
        wr(ICR_LO, 1 << 14 | vector as u32);
    }
}

fn icr(dest: u32, low: u32) {
    if X2.load(Ordering::Relaxed) { unsafe { wrmsr(0x830, (dest as u64) << 32 | low as u64); } } else {
        for _ in 0..100_000 { if rd(ICR_LO) & (1 << 12) == 0 { break; } core::hint::spin_loop(); }
        wr(ICR_HI, dest << 24);
        wr(ICR_LO, low);
    }
}
/// INIT: the processor waits for a start-up IPI.
pub fn send_init(dest: u32) { icr(dest, 0x4500); }
/// Start-up IPI: run the real mode code at `page` (below 1 MiB).
pub fn send_startup(dest: u32, page: u64) { icr(dest, 0x4600 | (page >> 12) as u32 & 0xFF); }
/// An NMI to the CPU with local APIC id `dest`: it arrives with interrupts
/// off too.
pub fn send_nmi(dest: u32) { icr(dest, 1 << 14 | 4 << 8); }

/// Registers of the boot processor's APIC that suspend to RAM loses.
const SAVED: [u32; 9] = [0x80, 0xD0, 0xE0, LVT_LINT0, LVT_LINT1, 0x370, 0x340, 0x330, TMR_DIV];
/// The boot processor's tick every `ms` (1: as always).
pub fn tick_every(ms: u64) {
    if ACTIVE.load(Ordering::Relaxed) { wr(TMR_INIT, (PER_TICK.load(Ordering::Relaxed) * ms).min(u32::MAX as u64) as u32); }
}

pub fn save() -> Option<[u32; 9]> {
    if !ACTIVE.load(Ordering::Relaxed) && PER_TICK.load(Ordering::Relaxed) == 0 { return None; }
    let x2 = X2.load(Ordering::Relaxed);
    // (the destination registers do not exist or are read-only in x2APIC mode)
    Some(SAVED.map(|r| if x2 && matches!(r, 0xD0 | 0xE0) { 0 } else { rd(r) }))
}
pub fn restore(s: &[u32; 9]) {
    let x2 = X2.load(Ordering::Relaxed);
    on(x2);
    wr(SVR, rd(SVR) | 0x1FF);
    for (r, v) in SAVED.iter().zip(s) { if !(x2 && matches!(*r, 0xD0 | 0xE0)) { wr(*r, *v); } }
    // forget what the firmware left unfinished
    for _ in 0..8 { wr(EOI, 0); }
    wr(TMR_INIT, 0);
    if ACTIVE.load(Ordering::Relaxed) {
        wr(LVT_TIMER, 1 << 17 | TIMER_VECTOR);
        wr(TMR_INIT, PER_TICK.load(Ordering::Relaxed) as u32);
    } else { wr(LVT_TIMER, 1 << 16 | TIMER_VECTOR); }
}

/// Enable this CPU's APIC in the mode the kernel uses: from off to x2APIC
/// goes only through xAPIC mode.
fn on(x2: bool) {
    let base = unsafe { rdmsr(0x1B) };
    if base & (1 << 11) == 0 { unsafe { wrmsr(0x1B, base | 1 << 11); } }
    if x2 { unsafe { wrmsr(0x1B, rdmsr(0x1B) | 3 << 10); } }
}

pub fn tsc_deadline() -> bool { TSC_DL.load(Ordering::Relaxed) }

fn tsc_period() -> u64 { (super::pit::tsc_mhz().max(1) * 1_000_000 / super::pit::HZ).max(1000) }

/// Arm this AP's timer for the next tick (TSC-deadline mode) or restart
/// its periodic count.
pub fn ap_timer_arm() {
    if TSC_DL.load(Ordering::Relaxed) {
        unsafe { wrmsr(MSR_TSC_DEADLINE, rdtsc() + tsc_period()); }
    } else {
        wr(TMR_INIT, PER_TICK.load(Ordering::Relaxed).max(1) as u32);
    }
}

/// Stop this AP's timer (it is going idle).
pub fn ap_timer_stop() {
    if TSC_DL.load(Ordering::Relaxed) { unsafe { wrmsr(MSR_TSC_DEADLINE, 0); } } else { wr(TMR_INIT, 0); }
}

/// Local APIC of an application processor: same mode as the BSP; its timer
/// uses TSC deadlines when the CPU has them (else the periodic mode with the
/// BSP's calibration: the APIC timers share the bus clock). The timer is
/// left stopped: the CPU starts idle.
pub fn ap_init() {
    on(X2.load(Ordering::Relaxed));
    wr(SVR, rd(SVR) | 0x1FF);
    wr(LVT_LINT0, 1 << 16);
    wr(LVT_LINT1, 0x400); // NMI
    wr(TMR_DIV, 0x3);
    if TSC_DL.load(Ordering::Relaxed) {
        wr(LVT_TIMER, 0b10 << 17 | TIMER_VECTOR);
        // the LVT write must be visible before the first deadline (SDM 10.5.4.1)
        unsafe { core::arch::asm!("mfence", options(nostack)); }
        unsafe { wrmsr(MSR_TSC_DEADLINE, 0); }
    } else {
        wr(LVT_TIMER, 1 << 17 | TIMER_VECTOR);
        wr(TMR_INIT, 0);
    }
}
