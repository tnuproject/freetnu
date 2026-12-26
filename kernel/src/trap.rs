//! Central trap dispatcher: exceptions, IRQs and system calls.
use crate::arch::idt::TrapFrame;
use crate::arch::{cpu, pic, pit};
use crate::{kprintln, proc};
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
    let v = tf.vector;
    // TLB shootdown and halt IPIs are served without the kernel lock
    if v >= 0xF0 && v <= 0xF2 && crate::arch::smp::ipi(v) { return frame; }
    if v == 2 { nmi(tf); return frame; }
    if v == 32 { crate::arch::smp::this().timer_irqs.fetch_add(1, Ordering::Relaxed); }
    if v == 0xF1 { crate::arch::smp::this().calls.fetch_add(1, Ordering::Relaxed); }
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
    // (what a device has to say is short, and somebody waits for it)
    crate::arch::smp::bkl_enter_for(crate::arch::smp::this().hurry || v == 33 || v == 44 || (0x90..=0xEF).contains(&v));
    { let c = crate::arch::smp::this(); if c.bkl_depth == 1 { c.why = if v == 0x80 { crate::arch::smp::why_call(tf.rax) } else { crate::arch::smp::why_trap(v) }; } }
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
                    let mut ok = !data && crate::mm::paging::waiting(|| { let c = crate::arch::smp::this(); c.lazy = true; let r = proc::handle_fault(addr, write); c.lazy = false; r });
                    // it has to come from the disk: the others go on meanwhile
                    if !ok && core::mem::take(&mut crate::arch::smp::this().wants) {
                        proc::bring(addr);
                        if proc::current_dead() { return finish(frame); }
                        ok = crate::mm::paging::waiting(|| proc::handle_fault(addr, write));
                    }
                    if ok { crate::cgroup::charge(); return finish(frame); }
                    // no memory left for it: the largest program goes, and
                    // this one tries again (or dies with it). The others run
                    // first: one of them has to end and give its memory back
                    if !data && crate::mm::paging::take_out_of_memory() && proc::kill_largest() { proc::give_way(); return finish(frame); }
                }
                let sig = match v { 14 | 13 | 12 | 11 => 11, 0 | 16 | 19 => 8, 6 => 4, 3 | 1 => 5, 17 => 7, _ => 11 };
                let addr = if v == 14 { cpu::read_cr2() } else { tf.rip };
                // SEGV_MAPERR: nothing there; SEGV_ACCERR: no such right.
                // A general protection fault has no address: the user sees 0.
                let (seen, code) = if sig != 11 { (addr, 1) } else if v != 14 { (0, proc::signal::SI_KERNEL) } else { (addr, if proc::mapped(addr) { 2 } else { 1 }) };
                if proc::signal::fault_signal(sig, seen, code) { if TRACE_FAULTS.load(Ordering::Relaxed) { report_fault(tf, sig, addr, false); } } else {
                    report_fault(tf, sig, addr, true);
                    let pid = proc::current_pid();
                    let mut procs = proc::PROCS.lock();
                    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
                    proc::exit_group_locked(&mut procs, tgid, sig as i32 | 0x80);
                }
            } else if v == 14 && crate::mm::kva::page_struct_fault(cpu::read_cr2()) {
                // first look at the driver code's description of a frame
            } else if v == 14 && crate::hardening::smap_fault(tf, cpu::read_cr2()) {
                // logged; allowed once more unless smap=strict
            } else if v == 14 && proc::handle_fault(cpu::read_cr2(), tf.error & 2 != 0) {
                // kernel touching a demand-paged user buffer
            } else if crate::kmod::give_up(&alloc::format!("{} (address {:#x})", EXC_NAMES[v as usize], cpu::read_cr2()), tf.rip) {
                backtrace(tf.rbp);
                tf.rip = crate::kmod::abandon as usize as u64;
                tf.rsp = (tf.rsp & !15) - 8;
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
            crate::drivers::keyboard::tick();
            crate::drivers::xhci::poll();
            crate::drivers::uhid::poll();
            crate::drivers::sound::tick();
            proc::tick();
            crate::kthread::tick();
            crate::compat::bsd::tick();
            crate::drivers::irq::tick();
            crate::rng::interrupt();
            crate::drivers::virtio::tick();
            crate::net::poll();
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
        39 | 47 if !pic::in_service((v - 32) as u8) => {} // spurious
        34..=47 => { crate::drivers::irq::legacy((v - 32) as u8); pic::eoi((v - 32) as u8); }
        0x80 => {
            // the entry stubs say which instruction it was: 0 SYSCALL (64-bit
            // code only), 1 SYSCALL from 32-bit code, 2 int 0x80
            if tf.error != 0 { crate::syscall::compat::dispatch(tf); } else { crate::syscall::dispatch(tf); }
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
    if crate::arch::lapic::tsc_deadline() && crate::arch::smp::this().tickless_since.load(core::sync::atomic::Ordering::Relaxed) == 0 {
        crate::arch::lapic::ap_timer_arm();
    }
}

fn finish(frame: *mut TrapFrame) -> *mut TrapFrame {
    // A trap inside a trap (the kernel faulting on a user buffer, with the
    // kernel lock counted twice) goes back to where it was: tasks are only
    // switched at the outermost level, where the lock is held exactly once
    // and the switch can hand it over
    if crate::arch::smp::this().bkl_depth != 1 { return frame; }
    if unsafe { (*frame).from_user() } { proc::deferred_exit(); crate::mm::paging::call_undertaker(); if crate::syscall::uring::any() { crate::hardening::stac(); crate::syscall::uring::work(); crate::hardening::clac(); } }
    if proc::needs_resched() { switch_from(frame) } else { deliver_at(frame) }
}

fn deliver_at(mut f: *mut TrapFrame) -> *mut TrapFrame {
    loop {
        let tf = unsafe { &mut *f };
        if !tf.from_user() || proc::signal::deliver(tf) { return f; }
        // a signal ended or stopped it
        f = proc::schedule(f);
    }
}

/// Leave the current task (`frame` is where it continues) for the next one
/// to run; returns that one's frame, signals delivered. The caller switches
/// to it and then lets go of the kernel lock (trap_switched).
pub fn switch_from(frame: *mut TrapFrame) -> *mut TrapFrame { deliver_at(proc::schedule(frame)) }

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
            unsafe { core::arch::asm!("mov dr7, {0}", "mov dr6, {0}", in(reg) 0u64, options(nomem, nostack)); }
            tf.rflags &= !(1 << 8);
        }
        _ => kernel_fault(tf),
    }
}

fn kernel_fault(tf: &TrapFrame) -> ! {
    crate::arch::smp::halt_others();
    unsafe { crate::drivers::console::force_unlock(); }
    kprintln!("\n\x1b[41;97m KERNEL PANIC \x1b[0m CPU exception: {} (vector {})", EXC_NAMES[tf.vector as usize], tf.vector);
    kprintln!("  RIP={:#018x} CS={:#x} RFLAGS={:#x} ERR={:#x}", tf.rip, tf.cs, tf.rflags, tf.error);
    kprintln!("  RSP={:#018x} SS={:#x} CR2={:#018x} CR3={:#018x}", tf.rsp, tf.ss, cpu::read_cr2(), cpu::read_cr3());
    kprintln!("  RAX={:#018x} RBX={:#018x} RCX={:#018x} RDX={:#018x}", tf.rax, tf.rbx, tf.rcx, tf.rdx);
    kprintln!("  RSI={:#018x} RDI={:#018x} RBP={:#018x} R8 ={:#018x}", tf.rsi, tf.rdi, tf.rbp, tf.r8);
    kprintln!("  current pid={}", proc::current_pid());
    let trace = backtrace(tf.rbp);
    let (name, code) = crate::drivers::bsod::stop_name(tf.vector);
    let detail = alloc::vec![
        alloc::format!("{} at RIP {:#x}, CR2 {:#x}", EXC_NAMES[tf.vector as usize], tf.rip, cpu::read_cr2()),
        alloc::format!("RAX {:x} RBX {:x} RCX {:x} RDX {:x}", tf.rax, tf.rbx, tf.rcx, tf.rdx),
        alloc::format!("pid {} - call trace {}", proc::current_pid(), trace),
    ];
    crate::drivers::bsod::show(name, code, [cpu::read_cr2(), tf.error, tf.rip, tf.vector], &detail);
    cpu::halt_forever();
}

/// Print the call trace; returns the first return addresses, short form.
pub fn backtrace(mut rbp: u64) -> alloc::string::String {
    kprintln!("  Call trace:");
    let mut short = alloc::string::String::new();
    for i in 0..16 {
        if rbp < 0xffff_8000_0000_0000 || rbp & 7 != 0 { break; }
        let ret = unsafe { *((rbp + 8) as *const u64) };
        if ret == 0 { break; }
        match crate::kmod::image_of(ret) {
            Some((name, off)) => kprintln!("    [<{:#018x}>] {}+{:#x}", ret, name, off),
            None => kprintln!("    [<{:#018x}>]", ret),
        }
        if i < 3 { short.push_str(&alloc::format!("{:x} ", ret & 0xFFFF_FFFF)); }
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
    crate::klog!("{}[{}]: rax={:x} rbx={:x} rcx={:x} rdx={:x} rsi={:x} rdi={:x} rbp={:x} rsp={:x} r8={:x} r9={:x} r10={:x} r11={:x} r12={:x} r13={:x} r14={:x} r15={:x}",
        name, pid, tf.rax, tf.rbx, tf.rcx, tf.rdx, tf.rsi, tf.rdi, tf.rbp, tf.rsp, tf.r8, tf.r9, tf.r10, tf.r11, tf.r12, tf.r13, tf.r14, tf.r15);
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
