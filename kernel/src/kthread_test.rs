//! Self-test of kernel threads, sleeps, the work queue and callouts, run on
//! request through /proc/sys/kernel/kthread_test (tests/qemu/kthread.txt,
//! tests/progs/ksleep.c):
//!
//!   echo "run N"    start the test in kernel threads (N sleep/wake-up
//!                   pairs in all) and wait for it; reading the file gives
//!                   the result, a line beginning with PASS or FAIL
//!   echo "sleep MS" the writing process sleeps MS in the kernel, where no
//!                   signal reaches it
//!   echo "isleep MS" the same, but a signal ends the sleep (EINTR)
use crate::kthread::{self, Wake};
use alloc::format;
use alloc::string::String;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use spin::Mutex;

static RESULT: Mutex<String> = Mutex::new(String::new());
static RUNNING: AtomicBool = AtomicBool::new(false);
static DONE_CHAN: u8 = 0;
/// sleeps of processes that ended by a signal / by their time
static INTERRUPTED: AtomicU32 = AtomicU32::new(0);
static SLEPT: AtomicU32 = AtomicU32::new(0);

pub fn read() -> String {
    let r = RESULT.lock().clone();
    format!("{}process sleeps: {} completed, {} interrupted\n", if r.is_empty() { String::from("not run\n") } else { r }, SLEPT.load(Ordering::Relaxed), INTERRUPTED.load(Ordering::Relaxed))
}

pub fn write(data: &[u8]) -> i64 {
    let Ok(s) = core::str::from_utf8(data) else { return -22 };
    let mut it = s.split_whitespace();
    let (cmd, n) = (it.next().unwrap_or(""), it.next().and_then(|v| v.parse::<u64>().ok()).unwrap_or(0));
    let chan = &DONE_CHAN as *const u8 as usize;
    match cmd {
        "run" => {
            if n == 0 || n > 10_000_000 { return -22; }
            if RUNNING.swap(true, Ordering::AcqRel) { return -16; }
            *RESULT.lock() = String::from("running\n");
            kthread::spawn("ktest", move || {
                let r = run(n);
                *RESULT.lock() = r;
                RUNNING.store(false, Ordering::Release);
                kthread::kwakeup(&DONE_CHAN as *const u8 as usize);
            });
            while RUNNING.load(Ordering::Acquire) {
                if kthread::ksleep(chan, 1000, true) == Wake::Interrupted { return -4; }
            }
            data.len() as i64
        }
        "sleep" | "isleep" => {
            let intr = cmd == "isleep";
            // a channel nobody wakes: this ends by its time or by a signal
            let local = 0u8;
            let end = crate::arch::pit::uptime_ms() + n;
            loop {
                let now = crate::arch::pit::uptime_ms();
                if now >= end { break; }
                if kthread::ksleep(&local as *const u8 as usize, end - now, intr) == Wake::Interrupted {
                    INTERRUPTED.fetch_add(1, Ordering::Relaxed);
                    return -4;
                }
            }
            SLEPT.fetch_add(1, Ordering::Relaxed);
            data.len() as i64
        }
        _ => -22,
    }
}

/// One side of a ping-pong pair.
struct Side { turn: AtomicBool, count: AtomicU64, lost: AtomicU32, moved: AtomicU32, bad: AtomicU32, waker: AtomicU32, cross: AtomicU32 }
impl Side { fn new() -> Side { Side { turn: AtomicBool::new(false), count: AtomicU64::new(0), lost: AtomicU32::new(0), moved: AtomicU32::new(0), bad: AtomicU32::new(0), waker: AtomicU32::new(0), cross: AtomicU32::new(0) } } }

/// The scheduler's own view of the running thread must agree with where it
/// runs: Running, on this CPU and on no other.
fn sane() -> bool {
    let me = crate::arch::smp::id() as u32 + 1;
    crate::proc::with_current(|p| p.on_cpu == me && matches!(p.state, crate::proc::State::Running) && p.kthread && !p.kctx)
}

fn pingpong(me: Arc<Side>, other: Arc<Side>, rounds: u64, finished: Arc<AtomicU32>) {
    // values that must survive every switch: callee-saved registers and stack
    let (a, b, c) = (0x1111_2222_3333_4444u64 ^ rounds, &me as *const _ as u64, crate::proc::current_pid());
    let mut cpu = crate::arch::smp::id();
    for i in 0..rounds {
        other.turn.store(true, Ordering::Release);
        other.waker.store(crate::arch::smp::id() as u32, Ordering::Release);
        kthread::kwakeup(Arc::as_ptr(&other) as usize);
        while !me.turn.swap(false, Ordering::AcqRel) {
            // the other side always wakes us: a timeout is a lost wake-up
            if kthread::ksleep(Arc::as_ptr(&me) as usize, 10_000, false) == Wake::Timeout && !me.turn.load(Ordering::Acquire) { me.lost.fetch_add(1, Ordering::Relaxed); }
            if !sane() || c != crate::proc::current_pid() { me.bad.fetch_add(1, Ordering::Relaxed); }
            let now = crate::arch::smp::id();
            if now != cpu { cpu = now; me.moved.fetch_add(1, Ordering::Relaxed); }
            if now as u32 != me.waker.load(Ordering::Acquire) { me.cross.fetch_add(1, Ordering::Relaxed); }
        }
        if a != 0x1111_2222_3333_4444u64 ^ rounds || b != &me as *const _ as u64 { me.bad.fetch_add(1, Ordering::Relaxed); }
        me.count.store(i + 1, Ordering::Release);
    }
    // let the other side finish its last round
    other.turn.store(true, Ordering::Release);
    kthread::kwakeup(Arc::as_ptr(&other) as usize);
    finished.fetch_add(1, Ordering::Release);
    kthread::kwakeup(Arc::as_ptr(&finished) as usize);
}

static FIRED: AtomicU64 = AtomicU64::new(0);
static ORDER_BAD: AtomicU32 = AtomicU32::new(0);
static LAST_FIRED: AtomicU64 = AtomicU64::new(0);
static CANCELLED_RAN: AtomicU32 = AtomicU32::new(0);

fn callout_ordered(n: usize) {
    // armed with deadlines that grow with n: they must fire in that order
    if (n as u64) < LAST_FIRED.swap(n as u64, Ordering::AcqRel) { ORDER_BAD.fetch_add(1, Ordering::Relaxed); }
    if kthread::can_sleep() { ORDER_BAD.fetch_add(1, Ordering::Relaxed); } // callouts are interrupt context
    FIRED.fetch_add(1, Ordering::AcqRel);
}
fn callout_never(_: usize) { CANCELLED_RAN.fetch_add(1, Ordering::Relaxed); }
fn callout_wake(chan: usize) { kthread::kwakeup(chan); }

/// Woken from the timer tick (an interrupt on the boot CPU), resumed by
/// whichever CPU is free: wake-ups that really cross CPUs.
fn tick_woken(me: Arc<Side>, rounds: u64, finished: Arc<AtomicU32>) {
    fn wake(side: usize) {
        let s = unsafe { &*(side as *const Side) };
        s.turn.store(true, Ordering::Release);
        s.waker.store(crate::arch::smp::id() as u32, Ordering::Release);
        kthread::kwakeup(side);
    }
    let mut cpu = crate::arch::smp::id();
    for i in 0..rounds {
        kthread::callout_after(1, wake, Arc::as_ptr(&me) as usize);
        while !me.turn.swap(false, Ordering::AcqRel) {
            if kthread::ksleep(Arc::as_ptr(&me) as usize, 10_000, false) == Wake::Timeout && !me.turn.load(Ordering::Acquire) { me.lost.fetch_add(1, Ordering::Relaxed); }
            if !sane() { me.bad.fetch_add(1, Ordering::Relaxed); }
            let now = crate::arch::smp::id();
            if now != cpu { cpu = now; me.moved.fetch_add(1, Ordering::Relaxed); }
            if now as u32 != me.waker.load(Ordering::Acquire) { me.cross.fetch_add(1, Ordering::Relaxed); }
        }
        me.count.store(i + 1, Ordering::Release);
    }
    finished.fetch_add(1, Ordering::Release);
    kthread::kwakeup(Arc::as_ptr(&finished) as usize);
}

fn run(total: u64) -> String {
    let t0 = crate::arch::pit::uptime_ms();
    let mut fails: Vec<String> = Vec::new();
    let mut check = |ok: bool, what: &str| if !ok { fails.push(String::from(what)); };

    // 1. sleeps end by their time, not before
    let local = 0u8;
    let chan = &local as *const u8 as usize;
    let t = crate::arch::pit::uptime_ms();
    let w = kthread::ksleep(chan, 30, false);
    let el = crate::arch::pit::uptime_ms() - t;
    check(w == Wake::Timeout && (30..2000).contains(&el), &format!("timed sleep: {:?} after {} ms", w, el));

    // 2. a callout wakes a sleeper before its time
    let t = crate::arch::pit::uptime_ms();
    kthread::callout_after(10, callout_wake, chan);
    let w = kthread::ksleep(chan, 5000, false);
    let el = crate::arch::pit::uptime_ms() - t;
    check(w == Wake::Woken && (9..2000).contains(&el), &format!("callout wake-up: {:?} after {} ms", w, el));

    // 3. callouts: in order, each once; a cancelled one never
    FIRED.store(0, Ordering::Release); LAST_FIRED.store(0, Ordering::Release); ORDER_BAD.store(0, Ordering::Release);
    for i in 0..100usize { kthread::callout_after(2 + i as u64 / 4, callout_ordered, i); }
    let gone = kthread::callout_after(20, callout_never, 0);
    check(kthread::callout_cancel(gone), "cancel of a pending callout");
    check(!kthread::callout_cancel(gone), "second cancel of the same callout");
    let t = crate::arch::pit::uptime_ms();
    while FIRED.load(Ordering::Acquire) < 100 && crate::arch::pit::uptime_ms() - t < 5000 { kthread::ksleep(chan, 5, false); }
    kthread::ksleep(chan, 40, false);
    check(FIRED.load(Ordering::Acquire) == 100, &format!("callouts fired: {} of 100", FIRED.load(Ordering::Acquire)));
    check(ORDER_BAD.load(Ordering::Acquire) == 0, "callout order or context");
    check(CANCELLED_RAN.load(Ordering::Acquire) == 0, "a cancelled callout ran");

    // 4. work items run in a thread, in order, and may sleep
    static WORKED: AtomicU64 = AtomicU64::new(0);
    static WORK_BAD: AtomicU32 = AtomicU32::new(0);
    WORKED.store(0, Ordering::Release); WORK_BAD.store(0, Ordering::Release);
    for i in 0..1000u64 {
        kthread::WORK.queue(move || {
            if !kthread::can_sleep() || WORKED.load(Ordering::Acquire) != i { WORK_BAD.fetch_add(1, Ordering::Relaxed); }
            if i % 100 == 0 { let l = 0u8; kthread::ksleep(&l as *const u8 as usize, 1, false); }
            WORKED.fetch_add(1, Ordering::AcqRel);
        });
    }
    kthread::WORK.flush();
    check(WORKED.load(Ordering::Acquire) == 1000 && WORK_BAD.load(Ordering::Acquire) == 0, &format!("work queue: {} of 1000 items, {} out of order", WORKED.load(Ordering::Acquire), WORK_BAD.load(Ordering::Acquire)));

    // 5. threads that end are reaped (their stacks freed)
    let before = crate::proc::PROCS.lock().len();
    let ran = Arc::new(AtomicU32::new(0));
    for _ in 0..200 {
        let r = ran.clone();
        kthread::spawn("ktest-short", move || { kthread::yield_now(); r.fetch_add(1, Ordering::AcqRel); });
    }
    let t = crate::arch::pit::uptime_ms();
    while (ran.load(Ordering::Acquire) < 200 || crate::proc::PROCS.lock().values().filter(|p| p.kthread && p.name == "ktest-short").count() > 0) && crate::arch::pit::uptime_ms() - t < 10_000 {
        kthread::ksleep(chan, 5, false);
    }
    let left = crate::proc::PROCS.lock().values().filter(|p| p.kthread && p.name == "ktest-short").count();
    check(ran.load(Ordering::Acquire) == 200 && left == 0, &format!("short threads: {} of 200 ran, {} not reaped (table {} -> {})", ran.load(Ordering::Acquire), left, before, crate::proc::PROCS.lock().len()));

    // 6. sleep/wake-up pairs: 4 pairs of threads, each waking the other
    const PAIRS: u64 = 4;
    let rounds = (total / (2 * PAIRS)).max(1);
    let finished = Arc::new(AtomicU32::new(0));
    let mut sides = Vec::new();
    for _ in 0..PAIRS {
        let (x, y) = (Arc::new(Side::new()), Arc::new(Side::new()));
        for (m, o) in [(x.clone(), y.clone()), (y.clone(), x.clone())] {
            let f = finished.clone();
            kthread::spawn("ktest-pp", move || pingpong(m, o, rounds, f));
        }
        sides.push(x); sides.push(y);
    }
    let t = crate::arch::pit::uptime_ms();
    while finished.load(Ordering::Acquire) < 2 * PAIRS as u32 && crate::arch::pit::uptime_ms() - t < 600_000 {
        kthread::ksleep(Arc::as_ptr(&finished) as usize, 1000, false);
    }
    // 7. sixteen threads woken by callouts, a tenth of the pairs' rounds
    let tick_rounds = (total / 160).max(1);
    let pairs_done = sides.len();
    let finished = Arc::new(AtomicU32::new(0));
    for _ in 0..16 {
        let s = Arc::new(Side::new());
        let (m, f) = (s.clone(), finished.clone());
        kthread::spawn("ktest-tick", move || tick_woken(m, tick_rounds, f));
        sides.push(s);
    }
    let t = crate::arch::pit::uptime_ms();
    while finished.load(Ordering::Acquire) < 16 && crate::arch::pit::uptime_ms() - t < 600_000 {
        kthread::ksleep(Arc::as_ptr(&finished) as usize, 1000, false);
    }
    let tick_count: u64 = sides[pairs_done..].iter().map(|s| s.count.load(Ordering::Acquire)).sum();
    let cross: u32 = sides.iter().map(|s| s.cross.load(Ordering::Acquire)).sum();
    check(tick_count == tick_rounds * 16, &format!("callout wake-ups: {} of {} rounds", tick_count, tick_rounds * 16));
    let count: u64 = sides.iter().map(|s| s.count.load(Ordering::Acquire)).sum();
    let lost: u32 = sides.iter().map(|s| s.lost.load(Ordering::Acquire)).sum();
    let moved: u32 = sides.iter().map(|s| s.moved.load(Ordering::Acquire)).sum();
    let bad: u32 = sides.iter().map(|s| s.bad.load(Ordering::Acquire)).sum();
    check(count - tick_count == rounds * 2 * PAIRS, &format!("ping-pong: {} of {} rounds", count - tick_count, rounds * 2 * PAIRS));
    check(lost == 0, &format!("{} lost wake-ups", lost));
    check(bad == 0, &format!("{} resumes with wrong state (registers, stack, CPU)", bad));

    let ms = crate::arch::pit::uptime_ms() - t0;
    let head = if fails.is_empty() { String::from("PASS") } else { format!("FAIL ({})", fails.join("; ")) };
    format!("{}: {} sleep/wake-ups ({} from the timer tick), {} lost, {} woken by another CPU than the one that resumed them, {} changed CPU, {} CPUs, {} ms\n", head, count, tick_count, lost, cross, moved, crate::arch::smp::count(), ms)
}
