//! A processor that keeps the kernel lock for ever stops the whole machine:
//! interrupts are off while it is held, and every other processor waits. The
//! ones that wait notice (`Watch`), and ask the holder where it is with an
//! NMI, which gets through all the same. The answer goes to the kernel log.
//!
//! When the holder goes round in a graphics driver, on behalf of a program,
//! only that program is worth ending: its task is led out of the driver and
//! exits, the lock is free again, and the rest goes on. (A driver may sleep
//! anywhere, so the kernel's own code above it holds nothing that others spin
//! on.) Long work of the kernel itself, such as writing out much data to a
//! slow disk, is only reported.
use crate::arch::{lapic, smp};
use crate::arch::idt::TrapFrame;
use core::sync::atomic::{AtomicU32, AtomicU64, Ordering::*};

/// Milliseconds of waiting for one holder until it is asked (`lockup.ms=` on
/// the command line finds what makes a system stutter), and seconds until a
/// program stuck in a driver is ended. Drivers give up on their hardware by
/// themselves within less (atombios: 20 s, but that is while they start).
static ASK: AtomicU64 = AtomicU64::new(1000);
pub fn init() { if let Some(n) = crate::cmdline_arg("lockup.ms").and_then(|v| v.parse::<u64>().ok()) { ASK.store(n.clamp(5, 8000), Relaxed); } }
const END: u64 = 12;
const END_THREAD: u64 = 30;

const IDLE: u32 = 0;
const ASKED: u32 = 1;
const ANSWERED: u32 = 2;
const REPORTED: u32 = 3;
const LEAVE: u32 = 4;
static STATE: AtomicU32 = AtomicU32::new(IDLE);
/// The processor that is asked, and which of its turns with the lock it was.
static WHO: AtomicU32 = AtomicU32::new(0);
static TURN: AtomicU32 = AtomicU32::new(0);
static TRACE: [AtomicU64; 16] = [const { AtomicU64::new(0) }; 16];
static PID: AtomicU32 = AtomicU32::new(0);
static ENDED: AtomicU32 = AtomicU32::new(0);

/// What one processor knows about the holder it waits for.
pub struct Watch { owner: u32, turn: u32, last: u64, spent: u64, asked: u64 }

impl Watch {
    pub const fn new() -> Self { Watch { owner: 0, turn: 0, last: 0, spent: 0, asked: 0 } }

    /// Every few thousand rounds of waiting; `owner` is what the lock says
    /// (processor + 1, 0: free just now).
    pub fn look(&mut self, owner: u32) {
        let now = unsafe { core::arch::x86_64::_rdtsc() };
        let turn = if owner == 0 { 0 } else { smp::cpu(owner as usize - 1).bkl_turn.load(Relaxed) };
        if owner == 0 || owner != self.owner || turn != self.turn {
            *self = Watch { owner, turn, last: now, spent: 0, asked: 0 };
            return;
        }
        // (a virtual machine that was stopped for a while, or a clock that
        // jumped, is no lockup: one look counts for 50 ms at most)
        let ms = crate::arch::pit::tsc_mhz().max(1) * 1000;
        self.spent += now.wrapping_sub(self.last).min(50 * ms);
        self.last = now;
        if self.spent < ASK.load(Relaxed) * ms || !smp::started() { return; }
        self.held(owner as usize - 1, turn, self.spent / ms, now, ms);
    }

    #[cold]
    fn held(&mut self, who: usize, turn: u32, spent: u64, now: u64, ms: u64) {
        let mine = || WHO.load(Relaxed) == who as u32 && TURN.load(Relaxed) == turn;
        match STATE.load(Acquire) {
            // nobody asked yet, or what was asked is about an older case
            s if s == IDLE || !mine() => {
                if STATE.compare_exchange(s, ASKED, AcqRel, Relaxed).is_err() { return; }
                WHO.store(who as u32, Relaxed);
                TURN.store(turn, Release);
                self.asked = now;
                lapic::send_nmi(smp::cpu(who).lapic_id);
            }
            ANSWERED if STATE.compare_exchange(ANSWERED, REPORTED, AcqRel, Relaxed).is_ok() => report(who, spent),
            REPORTED if now.wrapping_sub(self.asked) > 20 * ms => {
                self.asked = now;
                let pid = PID.load(Relaxed);
                let after = if pid != 0 && !crate::proc::is_kthread_quiet(pid) { END } else { END_THREAD };
                if spent < after * 1000 || STATE.compare_exchange(REPORTED, LEAVE, AcqRel, Relaxed).is_err() { return; }
                lapic::send_nmi(smp::cpu(who).lapic_id);
            }
            _ => {}
        }
    }
}

/// The holder's answer, by a processor that waits. (Without the kernel lock:
/// nothing here may allocate.)
fn report(who: usize, ms: u64) {
    // (enough to know what it was, not so much that the log holds nothing else)
    static TOLD: AtomicU32 = AtomicU32::new(0);
    if TOLD.fetch_add(1, Relaxed) >= 100 && ms < 8000 { return; }
    crate::klog!("\x1b[31mlockup: processor {} has kept the kernel busy for {}.{:03} s, for task {}; it is at\x1b[0m", who, ms / 1000, ms % 1000, PID.load(Relaxed));
    for a in &TRACE {
        let a = a.load(Relaxed);
        if a == 0 { break; }
        crate::kmod::with_image(a, |place| match place {
            Some((name, off)) => crate::klog!("lockup:   [<{:#018x}>] {}+{:#x}", a, name, off),
            None => crate::klog!("lockup:   [<{:#018x}>]", a),
        });
    }
}

/// An NMI: is it one of ours? On the NMI's own stack, whatever the processor
/// was doing.
pub fn nmi(tf: &mut TrapFrame) -> bool {
    let s = STATE.load(Acquire);
    let c = smp::this();
    if s != ASKED && s != LEAVE || WHO.load(Relaxed) != c.id as u32 { return false; }
    // (it let go of the lock in the meantime)
    let still = !tf.from_user() && c.bkl_depth > 0 && c.bkl_turn.load(Relaxed) == TURN.load(Acquire);
    if !still { STATE.store(IDLE, Release); return true; }
    if s == ASKED {
        PID.store(c.current.load(Relaxed), Relaxed);
        for a in &TRACE { a.store(0, Relaxed); }
        TRACE[0].store(tf.rip, Relaxed);
        let mut rbp = tf.rbp;
        for a in &TRACE[1..] {
            // a frame lies on the stack that was interrupted, above RSP
            if rbp & 7 != 0 || rbp < tf.rsp || rbp - tf.rsp > 256 * 1024 { break; }
            a.store(unsafe { *((rbp + 8) as *const u64) }, Relaxed);
            let up = unsafe { *(rbp as *const u64) };
            if up <= rbp { break; }
            rbp = up;
        }
        STATE.store(ANSWERED, Release);
        return true;
    }
    // Out of the driver: only from the driver's own code (it may be inside a
    // function of the kernel at this moment: asked again soon), and only
    // where the task could have slept
    let may = c.bkl_depth == 1 && c.in_irq == 0 && c.current.load(Relaxed) != 0;
    if may && crate::kmod::with_image(tf.rip, |p| p.is_some()) {
        ENDED.store(c.current.load(Relaxed), Relaxed);
        tf.rip = leave as *const () as u64;
        tf.rsp = (tf.rsp - 512 & !15) - 8;
        tf.rflags &= !(1 << 10);
        STATE.store(IDLE, Release);
    } else {
        STATE.store(REPORTED, Release);
    }
    true
}

/// Where the stuck task continues, with the kernel lock: it ends here.
extern "C" fn leave() -> ! {
    crate::klog!("\x1b[31mlockup: task {} was ended, to free the system; the graphics driver may not work properly until the next start\x1b[0m", ENDED.load(Relaxed));
    crate::kmod::abandon()
}
