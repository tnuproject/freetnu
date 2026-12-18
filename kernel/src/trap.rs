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
    match v {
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
                    let extra = if v == 14 { alloc::format!(" addr={:#x}", addr) } else { alloc::string::String::new() };
                    crate::klog!("{}[{}]: {} at rip={:#x}{} err={:#x} - killed (signal {})", name, pid, EXC_NAMES[v as usize], tf.rip, extra, tf.error, sig);
                    let mut procs = proc::PROCS.lock();
                    let tgid = procs.get(&pid).map(|p| p.tgid).unwrap_or(pid);
                    proc::exit_group_locked(&mut procs, tgid, sig as i32 | 0x80);
                }
            } else if v == 14 && proc::handle_fault(cpu::read_cr2(), tf.error & 2 != 0) {
                // kernel touching a demand-paged user buffer
            } else {
                kernel_fault(tf);
            }
        }
        32 => {
            pit::tick();
            crate::tty::poll_serial();
            crate::drivers::xhci::poll();
            proc::tick();
            crate::net::poll();
            crate::drivers::console::tick();
            pic::eoi(0);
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
        0x80 => { crate::syscall::dispatch(tf); }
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
    unsafe { crate::drivers::console::force_unlock(); }
    kprintln!("\n\x1b[41;97m KERNEL PANIC \x1b[0m CPU exception: {} (vector {})", EXC_NAMES[tf.vector as usize], tf.vector);
    kprintln!("  RIP={:#018x} CS={:#x} RFLAGS={:#x} ERR={:#x}", tf.rip, tf.cs, tf.rflags, tf.error);
    kprintln!("  RSP={:#018x} SS={:#x} CR2={:#018x} CR3={:#018x}", tf.rsp, tf.ss, cpu::read_cr2(), cpu::read_cr3());
    kprintln!("  RAX={:#018x} RBX={:#018x} RCX={:#018x} RDX={:#018x}", tf.rax, tf.rbx, tf.rcx, tf.rdx);
    kprintln!("  RSI={:#018x} RDI={:#018x} RBP={:#018x} R8 ={:#018x}", tf.rsi, tf.rdi, tf.rbp, tf.r8);
    kprintln!("  current pid={}", proc::current_pid());
    backtrace(tf.rbp);
    kprintln!("System halted.");
    cpu::halt_forever();
}

pub fn backtrace(mut rbp: u64) {
    kprintln!("  Call trace:");
    for _ in 0..16 {
        if rbp < 0xffff_8000_0000_0000 || rbp & 7 != 0 { break; }
        let ret = unsafe { *((rbp + 8) as *const u64) };
        if ret == 0 { break; }
        kprintln!("    [<{:#018x}>]", ret);
        rbp = unsafe { *(rbp as *const u64) };
    }
}
