//! Central trap dispatcher: exceptions, IRQs and system calls.
use crate::arch::idt::TrapFrame;
use crate::arch::{cpu, pic, pit};
use crate::{kprintln, proc};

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
    crate::arch::smp::bkl_enter();
    proc::sync_root();
    // a task killed from another CPU while it ran: no more kernel work for it
    if (v < 32 || v == 0x80) && tf.from_user() && proc::current_dead() { return finish(frame); }
    let bsp = crate::arch::smp::id() == 0;
    if v == 32 { crate::arch::smp::account_tick(); }
    match v {
        32 if !bsp => {
            crate::arch::lapic::eoi();
            crate::drivers::power::cpu_tick();
            if crate::arch::lapic::tsc_deadline() && crate::arch::smp::this().tickless_since.load(core::sync::atomic::Ordering::Relaxed) == 0 {
                crate::arch::lapic::ap_timer_arm();
            }
        }
        0xF1 => { crate::arch::lapic::eoi(); } // reschedule IPI: finish() picks the work up
        0x90..=0xCF => { crate::drivers::irq::dispatch(v as u8); crate::arch::lapic::eoi(); }
        0..=31 => {
            if tf.from_user() {
                if v == 14 {
                    let addr = cpu::read_cr2();
                    if proc::handle_fault(addr, tf.error & 2 != 0) { return finish(frame); }
                }
                let sig = match v { 14 | 13 | 12 | 11 => 11, 0 | 16 | 19 => 8, 6 => 4, 3 | 1 => 5, 17 => 7, _ => 11 };
                let addr = if v == 14 { cpu::read_cr2() } else { tf.rip };
                if !proc::signal::fault_signal(sig, addr) {
                    let pid = proc::current_pid();
                    let name = proc::with_current(|p| p.name.clone());
                    let mut extra = if v == 14 { alloc::format!(" addr={:#x}", addr) } else { alloc::string::String::new() };
                    // where the faulting instruction is: file + offset
                    let rip = tf.rip;
                    let place = proc::with_current(|p| p.space.as_ref().and_then(|sp| sp.vmas.lock().iter().find(|m| m.start <= rip && rip < m.end)
                        .map(|m| match (crate::mm::paging::map_name(&m.backing), &m.backing) {
                            (Some(n), crate::mm::paging::Backing::File { offset, .. }) => alloc::format!(" in {}+{:#x}", n, rip - m.start + offset),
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
                            let a = rsp + i * 8;
                            let Some(ph) = crate::mm::paging::translate(sp.pml4, a) else { break };
                            let v = unsafe { *(crate::mm::phys_to_virt(ph & !7) as *const u64) };
                            if let Some(m) = vmas.iter().find(|m| m.start <= v && v < m.end && m.prot & 4 != 0) {
                                if let (Some(n), crate::mm::paging::Backing::File { offset, .. }) = (crate::mm::paging::map_name(&m.backing), &m.backing) {
                                    out.push(alloc::format!("{}+{:#x}", n.rsplit('/').next().unwrap_or(&n), v - m.start + offset));
                                    if out.len() >= 8 { break; }
                                }
                            }
                        }
                        out
                    });
                    crate::klog!("{}[{}]: {} at rip={:#x}{} err={:#x} - killed (signal {})", name, pid, EXC_NAMES[v as usize], tf.rip, extra, tf.error, sig);
                    if !bt.is_empty() { crate::klog!("{}[{}]: stack: {}", name, pid, bt.join(" < ")); }
                    let mut procs = proc::PROCS.lock();
                    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
                    proc::exit_group_locked(&mut procs, tgid, sig as i32 | 0x80);
                }
            } else if v == 14 && crate::hardening::smap_fault(tf, cpu::read_cr2()) {
                // logged; allowed once more unless smap=strict
            } else if v == 14 && proc::handle_fault(cpu::read_cr2(), tf.error & 2 != 0) {
                // kernel touching a demand-paged user buffer
            } else {
                kernel_fault(tf);
            }
        }
        32 => {
            pit::tick();
            crate::drivers::power::cpu_tick();
            crate::drivers::power::tick();
            crate::tty::poll_serial();
            crate::drivers::xhci::poll();
            crate::drivers::touchpad::poll();
            crate::drivers::sound::tick();
            proc::tick();
            crate::drivers::irq::tick();
            crate::net::poll();
            crate::drivers::console::tick();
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
        39 | 47 => {} // spurious
        34..=47 => { pic::eoi((v - 32) as u8); }
        0x80 => {
            if tf.cs == crate::arch::gdt::USER32_CS as u64 { crate::syscall::compat::dispatch(tf); } else { crate::syscall::dispatch(tf); }
        }
        _ => {}
    }
    finish(frame)
}

/// Pick the task to return to and deliver its pending signals.
fn finish(frame: *mut TrapFrame) -> *mut TrapFrame {
    let f = if proc::needs_resched() { proc::schedule(frame) } else { frame };
    let tf = unsafe { &mut *f };
    if tf.from_user() { proc::signal::deliver(tf); }
    f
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
        kprintln!("    [<{:#018x}>]", ret);
        if i < 3 { short.push_str(&alloc::format!("{:x} ", ret & 0xFFFF_FFFF)); }
        rbp = unsafe { *(rbp as *const u64) };
    }
    short
}
