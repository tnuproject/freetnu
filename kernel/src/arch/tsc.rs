//! One time for all processors.
//!
//! Every processor counts its own time stamp counter. The kernel's clock and
//! many programs read whichever one they run on, so the counters have to agree:
//! else time jumps, also backwards, when a program moves to another processor.
//! They start together at reset, but firmware may leave them apart (seen: 0.42 s
//! between the cores of a laptop with a Tiger Lake processor; Steam and the
//! browsers did not survive it).
//!
//! Each processor compares its counter with the first one's when it starts and
//! moves it (IA32_TSC_ADJUST, or the counter itself). Firmware that changes it
//! again later, in system management mode, is noticed and undone (`watch`).
use super::cpu::{self, rdmsr, wrmsr};
use super::smp::MAX_CPUS;
use core::sync::atomic::{AtomicBool, AtomicI64, AtomicU32, AtomicU64, Ordering::*};

const MSR_TSC: u32 = 0x10;
const MSR_ADJUST: u32 = 0x3B;

static HAS_ADJUST: AtomicBool = AtomicBool::new(false);
/// What each processor's IA32_TSC_ADJUST is supposed to be.
static WANT: [AtomicU64; MAX_CPUS] = [const { AtomicU64::new(0) }; MAX_CPUS];
/// For a counter that cannot be moved: what to add when reading it.
static OFF: [AtomicI64; MAX_CPUS] = [const { AtomicI64::new(0) }; MAX_CPUS];
static SOFT: AtomicBool = AtomicBool::new(false);
static UNDONE: AtomicU32 = AtomicU32::new(0);
/// How far a counter was off (cycles), and by how much one still may be.
static WAS: [AtomicI64; MAX_CPUS] = [const { AtomicI64::new(0) }; MAX_CPUS];
static ERR: AtomicU64 = AtomicU64::new(0);

/// The counter, read after everything before it.
fn ordered() -> u64 {
    let (lo, hi): (u32, u32);
    unsafe { core::arch::asm!("mfence", "lfence", "rdtsc", "lfence", out("eax") lo, out("edx") hi, options(nostack)); }
    (hi as u64) << 32 | lo as u64
}

/// The time stamp counter, the same one on every processor.
#[inline]
pub fn now() -> u64 {
    let t = cpu::rdtsc();
    if !SOFT.load(Relaxed) { return t; }
    t.wrapping_add_signed(OFF[super::smp::id()].load(Relaxed))
}

/// The first processor, before its counter is used for anything.
pub fn init() {
    if cpu::cpuid(0, 0).eax < 7 || cpu::cpuid(7, 0).ebx & 2 == 0 { return; }
    unsafe { if rdmsr(MSR_ADJUST) != 0 { wrmsr(MSR_ADJUST, 0); } }
    HAS_ADJUST.store(true, Relaxed);
}

// ------------------------------------------------------------ comparing

static ASKED: AtomicU64 = AtomicU64::new(0);
static ANSWERED: AtomicU64 = AtomicU64::new(0);
static SAID: AtomicU64 = AtomicU64::new(0);

/// The first processor answers while it waits for another one to start.
pub fn answer() {
    let n = ASKED.load(Acquire);
    if n != ANSWERED.load(Relaxed) { SAID.store(ordered(), Relaxed); ANSWERED.store(n, Release); }
}

/// How far the first processor's counter is ahead of this one's, and how
/// exact that is (cycles): the quickest of many questions.
fn compare() -> Option<(i64, u64)> {
    let mut best: Option<(i64, u64)> = None;
    for _ in 0..200 {
        let n = ASKED.load(Relaxed) + 1;
        let t0 = ordered();
        ASKED.store(n, Release);
        let mut spins = 0u32;
        while ANSWERED.load(Acquire) != n { spins += 1; if spins > 200_000_000 { return best; } core::hint::spin_loop(); }
        let took = ordered().wrapping_sub(t0);
        let off = SAID.load(Relaxed).wrapping_sub(t0.wrapping_add(took / 2)) as i64;
        if best.is_none_or(|b| took < b.1) { best = Some((off, took)); }
    }
    best
}

fn shift(by: i64) {
    unsafe {
        if HAS_ADJUST.load(Relaxed) { wrmsr(MSR_ADJUST, rdmsr(MSR_ADJUST).wrapping_add_signed(by)); }
        else { wrmsr(MSR_TSC, ordered().wrapping_add_signed(by)); }
    }
}

/// Another processor starts: bring its counter in step with the first one's.
pub fn align(id: usize) {
    OFF[id].store(0, Relaxed);
    let adjust = HAS_ADJUST.load(Relaxed);
    // for tests: counters as that laptop's firmware leaves them
    if let Some(ms) = crate::cmdline_arg("tsc.skew").and_then(|v| v.parse::<i64>().ok()) {
        if id & 1 != 0 { shift(-ms * super::pit::tsc_khz() as i64); }
    }
    if crate::cmdline_arg("tsc.sync") == Some("off") {
        APART.store(true, Relaxed);
        if adjust { WANT[id].store(unsafe { rdmsr(MSR_ADJUST) }, Relaxed); }
        return;
    }
    let first = compare();
    if let Some((off, _)) = first { WAS[id].store(off, Relaxed); }
    if adjust && unsafe { rdmsr(MSR_ADJUST) } != 0 { unsafe { wrmsr(MSR_ADJUST, 0); } }
    let mut left = compare();
    for _ in 0..4 {
        let Some((off, err)) = left else { break };
        // as close as can be told
        if off.unsigned_abs() <= err { break; }
        shift(off);
        left = compare();
    }
    if let Some((off, err)) = left {
        if off.unsigned_abs() > err.max(2000) { OFF[id].store(off, Relaxed); SOFT.store(true, Release); }
        ERR.fetch_max(err, Relaxed);
    }
    if adjust { WANT[id].store(unsafe { rdmsr(MSR_ADJUST) }, Relaxed); }
}

static APART: AtomicBool = AtomicBool::new(false);
/// For tests (tsc.sync=off): time as it was before all this.
pub fn test_apart() -> bool { APART.load(Relaxed) }

/// Can programs read the counter themselves?
pub fn plain() -> bool { !SOFT.load(Relaxed) && !test_apart() }

/// All processors have started: what was found.
pub fn report(cpus: usize) {
    crate::vdso::update();
    let khz = super::pit::tsc_khz().max(1);
    let us = |c: u64| c * 1000 / khz;
    let far = (1..cpus).map(|i| (WAS[i].load(Relaxed), i)).max_by_key(|w| w.0.unsigned_abs());
    let Some((was, i)) = far else { return };
    if test_apart() { crate::klog!("tsc: the processors' counters are not compared (tsc.sync=off)"); return; }
    if us(was.unsigned_abs()) >= 5 {
        let n = (1..cpus).filter(|i| us(WAS[*i].load(Relaxed).unsigned_abs()) >= 5).count();
        crate::klog!("tsc: the firmware left the counters of {} processors out of step (CPU{}: {} us {}); {}", n, i, us(was.unsigned_abs()),
            if was > 0 { "behind" } else { "ahead" }, if SOFT.load(Relaxed) { "corrected when they are read" } else { "set right" });
    }
    crate::klog!("tsc: {} processors in step, to within {} ns", cpus, ERR.load(Relaxed) * 1_000_000 / khz / 2);
}

/// Now and then on every processor: has the firmware touched the counter?
pub fn watch() {
    if !HAS_ADJUST.load(Relaxed) { return; }
    let want = WANT[super::smp::id()].load(Relaxed);
    if unsafe { rdmsr(MSR_ADJUST) } != want { unsafe { wrmsr(MSR_ADJUST, want); } UNDONE.fetch_add(1, Relaxed); }
}

/// From the first processor's tick.
pub fn tell() {
    let n = UNDONE.swap(0, Relaxed);
    if n != 0 { crate::klog!("tsc: the firmware changed a counter at run time; undone ({} times)", n); }
}
