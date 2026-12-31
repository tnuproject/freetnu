//! Central trap dispatcher: exceptions, IRQs and system calls.
use crate::arch::idt::TrapFrame;
use crate::arch::{cpu, pic, pit};
use crate::{kprintln, proc, proc::alarm};
use core::sync::atomic::{AtomicU32, Ordering};

const EXC_NAMES: [&str; 32] = [
    "Divide Error", "Debug", "NMI", "Breakpoint", "Overflow", "Bound Range", "Invalid Opcode",
    "Device Not Available", "Double Fault", "Coprocessor Segment", "Invalid TSS", "Segment Not Present",
    "Stack-Segment Fault", "General Protection", "Page Fault", "Reserved", "x87 FP", "Alignment Check",
    "Machine Check", "SIMD FP", "Virtualization", "Control Protection", "Reserved", "Reserved", "Reserved",
    "Reserved", "Reserved", "Reserved", "Hypervisor Injection", "VMM Communication", "Security", "Reserved",
];

pub fn dispatch(frame: *mut TrapFrame) -> *mut TrapFrame {
    let tf = unsafe { &mut *frame };
    let mut v = tf.vector;
    // TLB shootdown and halt IPIs are served without the kernel lock
    if v >= 0xF0 && v <= 0xF2 && crate::arch::smp::ipi(v) { return frame; }
    if v == 2 { nmi(tf); return frame; }
    if v == 32 || v == alarm::VECTOR {
        let c = crate::arch::smp::this();
        c.timer_irqs.fetch_add(1, Ordering::Relaxed);
        // the processor's own timer: it ends sleeps too, not only ticks
        if (v != 32 || c.id != 0 || crate::arch::lapic::active()) && !alarm::came() {
            v = alarm::VECTOR;
            // (nobody sleeps until now any more)
            if c.bkl_depth == 0 && !alarm::due() { crate::arch::lapic::eoi(); return frame; }
        }
    }
    if v == 0xF1 { crate::arch::smp::this().calls.fetch_add(1, Ordering::Relaxed); }
    // a call without the kernel lock met a page that is not there
    if (v == 14 || v == 13) && !tf.from_user() && crate::swift::fault(tf) { crate::arch::smp::bkl_nest(); return frame; }
    // a page that is missing, and at hand
    if v == 14 && tf.from_user() && tf.error & 1 == 0 && crate::swift::page::page(tf) { return frame; }
    // the kernel loaded a selector of the user's that is not (or no longer)
    // valid: it becomes null. Before the lock, because a CPU does this while
    // another one, holding the lock, waits for it (LDT changes)
    if (v == 11 || v == 12 || v == 13) && !tf.from_user() && crate::arch::gdt::seg_fixup(tf) {
        crate::arch::smp::bkl_nest();
        return frame;
    }
    // a tick in the middle of a program's time slice: nothing to decide, so
    // not worth stopping every CPU for the kernel lock
    if v == 32 && tf.from_user() && crate::arch::smp::id() != 0 && proc::tick_alone() {
        crate::arch::smp::account_tick();
        ap_tick();
        return frame;
    }
    if tf.from_user() { crate::arch::smp::this().sys_from = cpu::rdtsc(); }
    // (what a device has to say is short, and somebody waits for it)
    // (and a task of real time waits for a processor that is called for it)
    let rush = v == 0xF1 && crate::arch::smp::this().rush.swap(false, Ordering::Relaxed);
    crate::arch::smp::bkl_enter_for(crate::arch::smp::this().hurry || rush || v == 33 || v == 44 || (0x90..=0xEF).contains(&v));
    { let c = crate::arch::smp::this(); if c.bkl_depth == 1 { c.why = if v == 0x80 { crate::arch::smp::why_call(tf.nr()) } else { crate::arch::smp::why_trap(v) }; } }
    // a task killed from another CPU while it ran: no more kernel work for it
    if (v < 32 || v == 0x80) && tf.from_user() && proc::current_dead() { return finish(frame); }
    let bsp = crate::arch::smp::id() == 0;
    // devices; not page faults or the CPUs' calls to each other
    if (0x90..=0xCF).contains(&v) { proc::device_event(); }
    if v == 32 && bsp { proc::tick_event(); }
    if v == 32 { crate::arch::smp::account_tick(); }
    // interrupts of devices and the tick run on the stack of whatever task
    // was here: they may not sleep (kthread::can_sleep)
    let irq = v >= 32 && v != 0x80;
    if irq { crate::arch::smp::this().in_irq += 1; }
    match v {
        32 if !bsp => ap_tick(),
        // (finish() looks for the tasks whose time has come)
        alarm::VECTOR => { crate::arch::lapic::eoi(); proc::timers::tick(); }
        0xF1 => { crate::arch::lapic::eoi(); if bsp { crate::drivers::power::hurry(); } } // reschedule IPI: finish() picks the work up
        0x90..=0xEF => { crate::drivers::irq::dispatch(v as u8); crate::arch::lapic::eoi(); }
        0..=31 => {
            if tf.from_user() {
                if v == 14 {
                    let addr = cpu::read_cr2();
                    // (a jump into data: the page is there and can be read, so
                    // nothing would be done for it, again and again)
                    let data = tf.error & 16 != 0 && !proc::runs(addr);
                    let write = tf.error & 2 != 0;
                    let mut hard = false;
                    let mut ok = !data && crate::mm::paging::waiting(|| { let c = crate::arch::smp::this(); c.lazy = true; let r = proc::handle_fault(addr, write); c.lazy = false; r });
                    // it has to come from the disk: the others go on meanwhile
                    if !ok && core::mem::take(&mut crate::arch::smp::this().wants) {
                        hard = true;
                        proc::bring(addr);
                        if proc::current_dead() { return finish(frame); }
                        ok = crate::mm::paging::waiting(|| proc::handle_fault(addr, write));
                    }
                    if ok { let c = crate::arch::smp::this(); if hard { c.major += 1; } else { c.minor += 1; } crate::cgroup::charge(); return finish(frame); }
                    // no memory left for it: the largest program goes, and
                    // this one tries again (or dies with it). The others run
                    // first: one of them has to end and give its memory back
                    if !data && crate::mm::paging::take_out_of_memory() && proc::kill_largest() { proc::give_way(); return finish(frame); }
                }
                #[cfg(target_arch = "x86_64")]
                if v == 13 && crate::arch::ports::carry_out(tf) { return finish(frame); }
                let sig = match v { 14 if !(tf.error & 16 != 0) && crate::mm::paging::take_nothing() => 7, 14 | 13 | 12 | 11 => 11, 0 | 16 | 19 => 8, 6 => 4, 3 | 1 => 5, 17 => 7, _ => 11 };
                let addr = if v == 14 { cpu::read_cr2() } else { tf.rip };
                // a place that is watched, or one step
                let cause = if v == 1 { cpu::debug_cause() } else { 0 };
                if v == 1 { proc::with_current(|p| if let Some(d) = p.dbg.as_mut() {
                    d[6] = cause;
                    // (the instruction stopped before it ran: past it now)
                    #[cfg(target_arch = "x86_64")]
                    if (0..4).any(|i| cause >> i & 1 != 0 && d[7] >> (16 + 4 * i) & 3 == 0) { tf.rflags |= 1 << 16; }
                }); }
                // SEGV_MAPERR: nothing there; SEGV_ACCERR: no such right.
                // A general protection fault has no address: the user sees 0.
                // BUS_ADRERR: the mapping is longer than what is behind it
                let (seen, code) = if sig == 7 && v == 14 { (addr, if crate::mm::paging::take_broken() { 4 } else { 2 }) } else if v == 1 { (addr, if cause & 15 != 0 { 4 } else { 2 }) } else if v == 3 && cfg!(target_arch = "x86_64") { (0, proc::signal::SI_KERNEL) } else if sig != 11 { (addr, 1) } else if v != 14 { (0, proc::signal::SI_KERNEL) } else { (addr, if proc::mapped(addr) { 2 } else { 1 }) };
                if proc::signal::fault_signal(sig, seen, code) { if TRACE_FAULTS.load(Ordering::Relaxed) { report_fault(tf, sig, addr, false); } } else {
                    report_fault(tf, sig, addr, true);
                    let pid = proc::current_pid();
                    let dumped = proc::coredump::dump(&proc::signal::Info { sig, errno: 0, code, f: [seen, 0, 0, 0] });
                    let mut procs = proc::PROCS.lock();
                    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
                    proc::exit_group_locked(&mut procs, tgid, sig as i32 | (dumped as i32) << 7);
                }
            } else if let (13, Some(to)) = (v, cpu::msr_fault(tf.rip)) {
                // it was asked whether the processor has this register
                tf.rip = to;
            } else if crate::drivers::efi::inside() && (v != 14 || cpu::read_cr2() < crate::mm::paging::USER_TOP) {
                // code of the firmware, on a page table of its own
                if v != 14 || !crate::drivers::efi::fault(cpu::read_cr2(), tf.error & 2 != 0) { kernel_fault(tf); }
            } else if v == 14 && crate::mm::kva::page_struct_fault(cpu::read_cr2()) {
                // first look at the driver code's description of a frame
            } else if v == 14 && crate::hardening::smap_fault(tf, cpu::read_cr2()) {
                // logged; allowed once more unless smap=strict
            } else if v == 14 && proc::handle_fault(cpu::read_cr2(), tf.error & 2 != 0) {
                // kernel touching a demand-paged user buffer
            } else if crate::kmod::give_up(&alloc::format!("{} (address {:#x})", EXC_NAMES[v as usize], cpu::read_cr2()), tf.rip) {
                backtrace(tf.rbp);
                tf.rip = crate::kmod::abandon as usize as u64;
                tf.rsp = (tf.rsp & !15) - crate::arch::idt::CALL_PUSH;
            } else {
                kernel_fault(tf);
            }
        }
        32 => {
            pit::tick();
            crate::drivers::power::cpu_tick();
            if crate::drivers::power::waiting() { crate::drivers::power::tick(); }
            else {
            crate::tty::poll_serial();
            crate::drivers::serial::pump();
            crate::drivers::keyboard::tick();
            crate::drivers::xhci::poll();
            crate::drivers::uhid::poll();
            { static OFF: AtomicU32 = AtomicU32::new(0); crate::guard::part("sound", &OFF, crate::drivers::sound::tick, crate::drivers::sound::free); }
            proc::tick();
            crate::kthread::tick();
            crate::services::tick();
            { static OFF: AtomicU32 = AtomicU32::new(0); crate::guard::part("clock of the drivers", &OFF, crate::compat::bsd::tick, || {}); }
            crate::drivers::irq::tick();
            crate::rng::interrupt();
            { static OFF: AtomicU32 = AtomicU32::new(0); crate::guard::part("virtio", &OFF, crate::drivers::virtio::tick, || {}); }
            { static OFF: AtomicU32 = AtomicU32::new(0); crate::guard::part("packets", &OFF, crate::net::poll, crate::net::free); }
            crate::drivers::console::tick();
            crate::drivers::power::pace();
            }
            report_nmis();
            if crate::arch::lapic::active() { crate::arch::lapic::eoi(); } else { pic::eoi(0); }
        }
        33 => {
            crate::drivers::keyboard::irq();
            pic::eoi(1);
        }
        44 => {
            crate::drivers::keyboard::irq();
            pic::eoi(12);
        }
        39 | 47 if !pic::in_service((v - 32) as u8) => pic::spurious((v - 32) as u8),
        34..=47 => { crate::drivers::irq::legacy((v - 32) as u8); pic::eoi((v - 32) as u8); }
        0x80 => {
            // the entry stubs say which instruction it was: 0 SYSCALL (64-bit
            // code only), 1 SYSCALL from 32-bit code, 2 int 0x80
            if tf.error != 0 { crate::syscall::compat::dispatch(tf); crate::swift::doubt(); } else { let n = tf.nr(); crate::syscall::dispatch(tf); crate::swift::after(n); }
        }
        _ => {}
    }
    if irq { crate::arch::smp::this().in_irq -= 1; }
    finish(frame)
}

/// Pick the task to return to and deliver its pending signals.
/// The timer of a CPU that is not the first (with or without the kernel lock).
fn ap_tick() {
    crate::arch::lapic::eoi();
    crate::drivers::power::cpu_tick();
}

fn finish(frame: *mut TrapFrame) -> *mut TrapFrame {
    // A trap inside a trap (the kernel faulting on a user buffer, with the
    // kernel lock counted twice) goes back to where it was: tasks are only
    // switched at the outermost level, where the lock is held exactly once
    // and the switch can hand it over
    if crate::arch::smp::this().bkl_depth != 1 { return frame; }
    { let c = crate::arch::smp::this(); if c.sys_from != 0 && unsafe { (*frame).from_user() } { c.sys += cpu::rdtsc().saturating_sub(c.sys_from); c.sys_from = 0; } }
    if unsafe { (*frame).from_user() } { proc::deferred_exit(); crate::mm::paging::call_undertaker(); crate::services::after(); if crate::syscall::uring::any() { crate::hardening::stac(); crate::syscall::uring::work(); crate::hardening::clac(); } }
    if proc::needs_resched() { switch_from(frame) } else { deliver_at(frame) }
}

/// A call that was done without the kernel lock changed what somebody waits
/// for: the scheduler looks.
#[no_mangle]
pub extern "C" fn swift_late(frame: *mut TrapFrame) -> *mut TrapFrame {
    let c = crate::arch::smp::this();
    c.sys_from = cpu::rdtsc();
    crate::arch::smp::bkl_enter_for(c.hurry);
    c.why = crate::arch::smp::why_call(1);
    finish(frame)
}

/// What the current task has to do on its way back to the program, on its own
/// stack: it writes to the program's memory, and may have to wait for it.
fn deliver_at(f: *mut TrapFrame) -> *mut TrapFrame {
    let tf = unsafe { &mut *f };
    let rem = core::mem::take(&mut crate::arch::smp::this().rem);
    if !tf.from_user() { return f; }
    if rem && !proc::rest_of_sleep() { proc::with_current(|p| p.rem = u64::MAX); } // (nowhere to say it)
    // (a signal ended or stopped it: the next one)
    if proc::signal::deliver(tf) { f } else { switch_from(f) }
}

/// Leave the current task (`frame` is where it continues) for the next one
/// to run; returns that one's frame. The caller switches to it and calls
/// `trap_switched` there.
pub fn switch_from(frame: *mut TrapFrame) -> *mut TrapFrame {
    let f = proc::schedule(frame);
    crate::arch::smp::this().fresh = true;
    f
}

/// On the stack of the frame that goes on now. A task that has just been
/// chosen gets its signals here; when that ends or stops it the answer is
/// another frame, to be switched to in the same way. Else the kernel lock goes.
#[no_mangle]
extern "C" fn trap_switched(f: *mut TrapFrame) -> *mut TrapFrame {
    while core::mem::take(&mut crate::arch::smp::this().fresh) {
        let g = deliver_at(f);
        if g != f { return g; }
    }
    crate::arch::smp::bkl_exit();
    f
}

// NMIs can interrupt anything, a holder of the console lock included: count
// them there, report them from the timer.
static NMIS: AtomicU32 = AtomicU32::new(0);
static NMIS_REPORTED: AtomicU32 = AtomicU32::new(0);

/// Only lockup.rs uses NMIs. Like Linux, take one of unknown origin (a
/// watchdog, a button, a chipset error) as a message, not as the end.
fn nmi(tf: &mut TrapFrame) { if !crate::lockup::nmi(tf) { NMIS.fetch_add(1, Ordering::Relaxed); } }

fn report_nmis() {
    let n = NMIS.load(Ordering::Relaxed);
    if n == NMIS_REPORTED.load(Ordering::Relaxed) || pit::ticks() % pit::HZ != 0 { return; }
    NMIS_REPORTED.store(n, Ordering::Relaxed);
    crate::klog!("trap: NMI of unknown origin ({} so far), continuing", n);
}

/// NMI, debug exception, machine check or double fault in ring 0, on its own
/// stack, possibly in the middle of kernel entry or exit.
pub fn paranoid(tf: &mut TrapFrame) {
    match tf.vector {
        2 => nmi(tf),
        // The kernel sets no breakpoints and never single-steps: disarm
        // whatever is left (from the firmware) and go on
        1 => {
            cpu::disarm();
            tf.step(false);
        }
        _ => kernel_fault(tf),
    }
}

fn kernel_fault(tf: &TrapFrame) -> ! {
    // (a machine check is not a driver's fault: it goes on being one)
    if tf.vector != 18 { crate::guard::rescue(|| alloc::format!("{} at {}, address {:#x}", EXC_NAMES[tf.vector as usize], place(tf.rip), cpu::read_cr2()), tf.rbp); }
    crate::arch::smp::halt_others();
    crate::mm::heap::spare();
    unsafe { crate::drivers::console::force_unlock(); }
    crate::drivers::serial::flush();
    kprintln!("\n\x1b[41;97m KERNEL PANIC \x1b[0m CPU exception: {} (vector {})", EXC_NAMES[tf.vector as usize], tf.vector);
    kprintln!("  at {:#018x}, error {:#x}, address {:#018x}, table {:#018x}", tf.rip, tf.error, cpu::read_cr2(), cpu::read_cr3());
    kprintln!("  {}", tf.text());
    kprintln!("  current pid={}", proc::current_pid());
    let trace = backtrace(tf.rbp);
    let (name, code) = crate::drivers::bsod::stop_name(tf.vector);
    let mut detail = alloc::vec![
        alloc::format!("{} at {}, address {:#x}", EXC_NAMES[tf.vector as usize], place(tf.rip), cpu::read_cr2()),
        alloc::format!("pid {} - call trace {}", proc::current_pid(), trace),
    ];
    if let Some(w) = crate::guard::work() { detail.push(alloc::format!("while: {}", w)); }
    detail.push(tf.text().chars().take(70).collect());
    crate::drivers::bsod::show(name, code, [cpu::read_cr2(), tf.error, tf.rip, tf.vector], &detail);
    cpu::halt_forever();
}

/// An address of code as a photograph of the stop screen has to give it: from the
/// start of the driver's image, or from that of the kernel, which is elsewhere at
/// every start.
pub fn place(a: u64) -> alloc::string::String {
    if let Some((name, off)) = crate::kmod::image_of(a) { return alloc::format!("{}+{:x}", name, off); }
    match crate::limine::EXECUTABLE_ADDRESS.response() { Some(r) if a >= r.virtual_base => alloc::format!("k+{:x}", a - r.virtual_base), _ => alloc::format!("{:x}", a) }
}

/// Print the call trace; returns the first return addresses, short form.
pub fn backtrace(rbp: u64) -> alloc::string::String {
    kprintln!("  Call trace:");
    trace(rbp, |ret| match crate::kmod::image_of(ret) {
        Some((name, off)) => kprintln!("    [<{:#018x}>] {}+{:#x}", ret, name, off),
        None => kprintln!("    [<{:#018x}>]", ret),
    })
}

/// The first eight return addresses, short form; each of the first sixteen to `each`.
pub fn trace(mut rbp: u64, each: impl Fn(u64)) -> alloc::string::String {
    let mut short = alloc::string::String::new();
    for i in 0..16 {
        if rbp < crate::mm::paging::KERNEL_BASE || rbp & 7 != 0 { break; }
        let ret = unsafe { *((rbp + 8) as *const u64) };
        if ret == 0 { break; }
        each(ret);
        if i < 8 { short.push_str(&place(ret)); short.push(' '); }
        rbp = unsafe { *(rbp as *const u64) };
    }
    short
}

/// Are faults that a program handles itself logged too?
/// (echo 1 > /proc/sys/debug/exception-trace)
pub static TRACE_FAULTS: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);

/// A program's fault in the log: where, with what registers, what is mapped there.
fn report_fault(tf: &TrapFrame, sig: u32, addr: u64, killed: bool) {
    let v = tf.vector;
    let pid = proc::current_pid();
    let name = proc::with_current(|p| p.name.clone());
    let mut extra = if v == 14 { alloc::format!(" addr={:#x}", addr) } else { alloc::string::String::new() };
    // where the faulting instruction is: file + offset
    let rip = tf.rip;
    let place = proc::with_current(|p| p.space.as_ref().and_then(|sp| sp.vmas.lock().at(rip)
        .map(|m| match (crate::mm::paging::map_name(&m.backing), &m.backing) {
            (Some(n), crate::mm::paging::Backing::File { offset, .. } | crate::mm::paging::Backing::Shm { offset, .. }) => alloc::format!(" in {}+{:#x}", n, rip - m.start + offset),
            _ => alloc::format!(" in [{}]+{:#x}", m.name, rip - m.start),
        })));
    if let Some(pl) = place { extra.push_str(&pl); }
    // a short backtrace: stack words that point into executable file mappings
    let rsp = tf.rsp;
    let bt: alloc::vec::Vec<alloc::string::String> = proc::with_current(|p| {
        let mut out = alloc::vec::Vec::new();
        let Some(sp) = p.space.as_ref() else { return out };
        let vmas = sp.vmas.lock();
        for i in 0..512u64 {
            let a = rsp.wrapping_add(i * 8);
            if a >= crate::mm::paging::USER_TOP { break; }
            let Some(ph) = crate::mm::paging::translate(sp.pml4, a) else { break };
            let v = unsafe { *(crate::mm::phys_to_virt(ph & !7) as *const u64) };
            if let Some(m) = vmas.at(v).filter(|m| m.prot & 4 != 0) {
                if let (Some(n), crate::mm::paging::Backing::File { offset, .. } | crate::mm::paging::Backing::Shm { offset, .. }) = (crate::mm::paging::map_name(&m.backing), &m.backing) {
                    out.push(alloc::format!("{}+{:#x}", n.rsplit('/').next().unwrap_or(&n), v - m.start + offset));
                } else if m.name == "elf" {
                    out.push(alloc::format!("[elf]+{:#x}", v - m.start));
                }
                if out.len() >= 12 { break; }
            }
        }
        out
    });
    crate::klog!("{}[{}]: {} at rip={:#x}{} err={:#x} (signal {}{})", name, pid, EXC_NAMES[v as usize], tf.rip, extra, tf.error, sig, if killed { ", killed" } else { "" });
    if !bt.is_empty() { crate::klog!("{}[{}]: stack: {}", name, pid, bt.join(" < ")); }
    crate::klog!("{}[{}]: {}", name, pid, tf.text());
    // what lies around a bad address: just past the end of a mapping, or nowhere near one
    if v == 14 {
        let addr = cpu::read_cr2();
        let show = |m: &crate::mm::paging::Vma| alloc::format!("{:x}-{:x} {}", m.start, m.end, crate::mm::paging::map_name(&m.backing).unwrap_or_else(|| m.name.into()));
        let near = proc::with_current(|p| p.space.as_ref().map(|sp| {
            let v = sp.vmas.lock();
            let below = v.iter().filter(|m| m.start <= addr).max_by_key(|m| m.start).map(&show);
            let above = v.iter().filter(|m| m.start > addr).min_by_key(|m| m.start).map(&show);
            alloc::format!("below: {}; above: {}", below.as_deref().unwrap_or("nothing"), above.as_deref().unwrap_or("nothing"))
        }));
        if let Some(n) = near { crate::klog!("{}[{}]: mappings {}", name, pid, n); }
    }
}
