//! The page of every processor that the way into the kernel needs before
//! anything else: GS points at it while the kernel runs (SWAPGS). Where the
//! processor reads ahead into memory it may not see (Meltdown, spec.rs),
//! programs run on page tables of their own, and of the kernel they hold only
//! what has to be there when a program is interrupted: this page, the code in
//! `.text.gate`, the descriptor tables and the stacks of the exceptions.
use core::arch::asm;
use crate::mm::{paging, pte::Table, pmm};
use core::sync::atomic::{AtomicU64, Ordering::*};
use super::{cpu, smp::{PerCpu, MAX_CPUS}};

/// (The offsets are written out in idt.rs and syscall_entry.rs.)
#[repr(C, align(4096))]
pub struct Gate {
    /// 0: top of the kernel stack of the task here
    kstack: u64,
    /// 8: one register, for a moment
    spare: u64,
    /// 16: number of the processor
    id: u64,
    /// 24: its block (smp::PerCpu)
    own: u64,
    /// 32: CR3 in the kernel, where programs have tables of their own
    kcr3: u64,
    /// 40: CR3 on the way out, and 48: what stands there from then on (the
    /// same without forgetting what the processor knows of these tables)
    ucr3: u64,
    ucr3_kept: u64,
    /// 56: the five words IRETQ loads, on the stack below
    out: u64,
    /// 64, 72: SPEC_CTRL in the kernel and in the program
    spec: u64,
    spec_user: u64,
    /// 80: this page
    me: u64,
    _a: [u64; 4],
    /// 120: as in PerCpu, for the C code in compat/bsd
    curproc: u64,
    /// up to 1024: where an interrupted program is written down first
    stack: [u64; 112],
}
const TOP: u64 = 1024;
const _: () = assert!(core::mem::offset_of!(Gate, curproc) == 120 && core::mem::offset_of!(Gate, stack) + 112 * 8 == TOP as usize);

const BLANK: Gate = Gate { kstack: 0, spare: 0, id: 0, own: 0, kcr3: 0, ucr3: 0, ucr3_kept: 0, out: 0, spec: 0, spec_user: 0, me: 0, _a: [0; 4], curproc: 0, stack: [0; 112] };
static mut GATES: [Gate; MAX_CPUS] = [BLANK; MAX_CPUS];

fn of(i: usize) -> &'static mut Gate { unsafe { &mut (*(&raw mut GATES))[i] } }
/// This processor's.
#[inline(always)] fn here() -> &'static mut Gate { let p: *mut Gate; unsafe { asm!("mov {}, gs:[80]", out(reg) p, options(nostack, readonly, preserves_flags)); &mut *p } }

/// GS_BASE is the kernel's while in ring 0, KERNEL_GS_BASE the user's (SWAPGS).
pub unsafe fn set_own_block(p: u64) {
    let c = &*(p as *const PerCpu);
    let g = of(c.id as usize);
    g.id = c.id; g.own = p; g.me = g as *mut Gate as u64; g.out = g.me + TOP - 40; g.kcr3 = paging::kernel_pml4();
    cpu::wrmsr(0xC000_0101, g.me);
    cpu::wrmsr(0xC000_0102, 0);
}
#[inline(always)] pub fn set_curproc(p: u64) { here().curproc = p; }

/// The stack a system call, and an interrupt of a program, begins with.
pub fn set_kernel_stack(top: u64) {
    let g = here();
    g.kstack = top;
    super::gdt::set_kernel_stack(if apart() { g.me + TOP } else { top });
}
/// SPEC_CTRL in the kernel and in the program that runs next.
pub fn set_spec(kernel: u64, user: u64) { let g = here(); g.spec = kernel; g.spec_user = user; }

// ------------------------------------------------- page tables for programs

/// Top table whose upper half is the one programs see; 0: they run on the
/// kernel's.
static SEEN: AtomicU64 = AtomicU64::new(0);
#[inline(always)] pub fn apart() -> bool { SEEN.load(Relaxed) != 0 }

/// In the upper half of a program's top table, where the kernel has nothing:
/// not there for the processor, for us the top table the program runs on.
const TWIN: usize = 510;
const ADDR: u64 = 0x000f_ffff_ffff_f000;
fn table(p: u64) -> &'static mut Table { unsafe { &mut *(crate::mm::phys_to_virt(p) as *mut Table) } }

/// A new address space gets its second top table.
pub fn twin_new(pml4: u64) -> bool {
    let s = SEEN.load(Relaxed);
    if s == 0 { return true; }
    let Some(t) = pmm::alloc_zeroed() else { return false };
    table(t)[256..].copy_from_slice(&table(s)[256..]);
    table(pml4)[TWIN].set(t);
    true
}
/// The same entry in both, for the program's half.
#[inline] pub fn twin_sync(pml4: u64, i: usize) {
    if !apart() || i >= 256 { return; }
    let t = table(pml4);
    let w = t[TWIN].get();
    // (the kernel's own table and the firmware's have none)
    if w & 1 == 0 && w != 0 { let e = t[i].get(); table(w & ADDR)[i].set(e); }
}
pub fn twin_drop(pml4: u64) { if apart() { let w = table(pml4)[TWIN].get(); if w & 1 == 0 && w != 0 { table(pml4)[TWIN].set(0); pmm::free(w & ADDR); } } }

/// Programs may run with [at, at + len) in reach (of the processor, not of
/// theirs: the pages stay the kernel's).
pub fn show(at: u64, len: u64) {
    let s = SEEN.load(Relaxed);
    if s == 0 { return; }
    let mut v = at & !0xfff;
    while v < at + len {
        let Some(p) = paging::translate(paging::kernel_pml4(), v) else { panic!("gate: nothing at {:#x}", v) };
        let code = v >= start() && v < end();
        let mut t = table(s);
        for sh in [39, 30, 21] {
            let e = &mut t[(v >> sh & 511) as usize];
            if *e & 1 == 0 { let f = pmm::alloc_reserve_zeroed().expect("gate: out of memory"); e.set(f | 3); }
            t = table(*e & ADDR);
        }
        t[(v >> 12 & 511) as usize].set(p & ADDR | 1 | if code { 0 } else { 2 | paging::nx() });
        v += 4096;
    }
}
/// And no longer: a table of descriptors that is given back.
pub fn hide(at: u64, len: u64) {
    let s = SEEN.load(Relaxed);
    if s == 0 { return; }
    let mut v = at & !0xfff;
    while v < at + len {
        if let Some(e) = paging::pte_of(s, v) { e.set(0); }
        v += 4096;
    }
    super::smp::flush_tlb_kernel();
}

extern "C" { static __gate_start: u8; static __gate_end: u8; }
fn start() -> u64 { &raw const __gate_start as u64 }
fn end() -> u64 { &raw const __gate_end as u64 }

/// Programs get page tables of their own from now on (none has run yet).
pub fn part() {
    let s = pmm::alloc_zeroed().expect("gate: out of memory");
    // every entry of the top table is there from the start: what is shown
    // later is in all address spaces
    for i in 256..512 { if i != TWIN { table(s)[i].set(pmm::alloc_zeroed().expect("gate: out of memory") | 3); } }
    SEEN.store(s, SeqCst);
    show(start(), end() - start());
    show(&raw const GATES as u64, core::mem::size_of::<[Gate; MAX_CPUS]>() as u64);
    let (at, len) = super::idt::place(); show(at, len);
    for (at, len) in super::gdt::places() { show(at, len); }
}

// ------------------------------------------------------- what is remembered

/// A processor remembers the translations of the last address spaces it ran,
/// each with a number of its own (PCID): going back to one of them it finds
/// them again. `gen` is what the count of changes (GENS) was when it last
/// looked. `late`: what its programs see is still to be forgotten, and it went
/// off the processor before it went back to them.
const TAGS: usize = 6;
#[derive(Clone, Copy)]
struct Tag { pml4: u64, gen: u32, late: bool }
struct Tags { t: [Tag; TAGS], now: usize, next: usize }
static mut KNOWN: [Tags; MAX_CPUS] = [const { Tags { t: [Tag { pml4: 0, gen: 0, late: false }; TAGS], now: 0, next: 0 } }; MAX_CPUS];
/// How often something was taken away from an address space (several may share
/// a count: then one forgets too much).
static GENS: [core::sync::atomic::AtomicU32; 1024] = [const { core::sync::atomic::AtomicU32::new(0) }; 1024];
#[inline(always)] fn gen(pml4: u64) -> &'static core::sync::atomic::AtomicU32 { let n = pml4 >> 12; &GENS[((n ^ n >> 10 ^ n >> 20) & 1023) as usize] }

static PCID: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
static INVPCID: core::sync::atomic::AtomicBool = core::sync::atomic::AtomicBool::new(false);
/// Bit 63 of CR3: nothing is forgotten.
const KEEP: u64 = 1 << 63;
/// The numbers of the tables programs run on: those of the kernel's and this.
const OURS: u64 = 0x80;
#[inline(always)] fn known(i: usize) -> &'static mut Tags { unsafe { &mut (*(&raw mut KNOWN))[i] } }

/// Numbers for address spaces, if the processor has them. Pages of the kernel
/// are remembered whatever the number is (G), unless programs must not see them.
pub fn remember() {
    let c1 = cpu::cpuid(1, 0);
    unsafe {
        let mut cr4 = cpu::read_cr4();
        if c1.edx & 1 << 13 != 0 && !apart() { cr4 |= 1 << 7; }
        if c1.ecx & 1 << 17 != 0 && crate::cmdline_arg("nopcid").is_none() && !super::spec::bad_invlpg() && cpu::read_cr3() & 0xfff == 0 { cr4 |= 1 << 17; PCID.store(true, SeqCst); }
        cpu::write_cr4(cr4);
        if cpu::cpuid(0, 0).eax >= 7 && cpu::cpuid(7, 0).ebx & 1 << 10 != 0 && PCID.load(Relaxed) { INVPCID.store(true, SeqCst); }
        if cr4 & 1 << 7 != 0 { paging::set_global(); }
    }
    crate::klog!("paging: kernel pages {}, {}{}", if apart() { "apart from programs" } else { "global" }, if PCID.load(Relaxed) { "address spaces numbered (PCID)" } else { "no PCID" }, if INVPCID.load(Relaxed) { ", INVPCID" } else { "" });
}
#[inline] unsafe fn invpcid(kind: u64, pcid: u64, at: u64) { let d = [pcid, at]; asm!("invpcid {}, [{}]", in(reg) kind, in(reg) &d, options(nostack)); }

/// The top table that is loaded.
#[inline(always)] pub fn loaded() -> u64 { cpu::read_cr3() & ADDR }

/// Go on with this address space.
pub fn load_space(pml4: u64) {
    if loaded() == pml4 { return; }
    let c = super::smp::this();
    let g = here();
    if !PCID.load(Relaxed) {
        if apart() { let w = table(pml4)[TWIN].get(); g.kcr3 = pml4; g.ucr3 = w & ADDR; g.ucr3_kept = g.ucr3; }
        unsafe { cpu::write_cr3(pml4); }
        c.cr3.store(pml4, Release);
        return;
    }
    // (told first, then asked how often it changed: whoever takes something
    // away counts first and then looks who is told)
    c.cr3.store(pml4, SeqCst);
    let k = known(c.id as usize);
    if apart() && g.ucr3 != 0 && g.ucr3 & KEEP == 0 { k.t[k.now].late = true; g.ucr3 = g.ucr3_kept; }
    if pml4 == paging::kernel_pml4() { unsafe { cpu::write_cr3(pml4 | KEEP); } g.kcr3 = pml4 | KEEP; return; }
    let n = gen(pml4).load(SeqCst);
    let (i, keep) = match k.t.iter().position(|t| t.pml4 == pml4) {
        Some(i) => (i, k.t[i].gen == n),
        None => { let i = k.next; k.next = (i + 1) % TAGS; (i, false) }
    };
    let late = core::mem::replace(&mut k.t[i], Tag { pml4, gen: n, late: false }).late;
    k.now = i;
    let num = i as u64 + 1;
    if apart() {
        let w = table(pml4)[TWIN].get() & ADDR | num | OURS;
        g.kcr3 = pml4 | num | KEEP;
        g.ucr3_kept = w | KEEP;
        g.ucr3 = if keep && !late { w | KEEP } else { w };
    }
    unsafe { cpu::write_cr3(pml4 | num | if keep { KEEP } else { 0 }); }
}

/// Something was taken away from this address space, and this processor, if it
/// runs it, has forgotten it already: the others will before they go on with it.
#[inline] pub fn changed(pml4: u64) {
    if !PCID.load(Relaxed) { return; }
    let n = gen(pml4).fetch_add(1, SeqCst);
    if loaded() != pml4 { return; }
    let k = known(super::smp::id());
    let t = &mut k.t[k.now];
    if t.pml4 == pml4 && t.gen == n { t.gen = n.wrapping_add(1); }
}

/// Forget what is known of the address space that is loaded.
pub fn flush_space() {
    let v = cpu::read_cr3();
    if PCID.load(Relaxed) && v & 0xfff != 0 {
        let k = known(super::smp::id());
        let now = k.now;
        k.t[now].gen = gen(k.t[now].pml4).load(SeqCst);
    }
    if apart() { let g = here(); g.ucr3 = g.ucr3_kept & !KEEP; }
    unsafe { cpu::write_cr3(v); }
}
/// Forget everything, the kernel's pages too.
pub fn flush_kernel() {
    unsafe {
        if INVPCID.load(Relaxed) { invpcid(2, 0, 0); }
        else {
            let v = cpu::read_cr4();
            if v & 1 << 7 != 0 { cpu::write_cr4(v & !(1 << 7)); cpu::write_cr4(v); }
            else if PCID.load(Relaxed) { cpu::write_cr4(v | 1 << 7); cpu::write_cr4(v); }
            else { cpu::write_cr3(cpu::read_cr3()); }
        }
    }
    if apart() && super::smp::ready() { let g = here(); g.ucr3 = g.ucr3_kept & !KEEP; }
}
/// Forget one page, of the kernel or of the address space that is loaded.
#[inline] pub unsafe fn invlpg(at: u64) {
    asm!("invlpg [{}]", in(reg) at, options(nostack));
    if !apart() || !PCID.load(Relaxed) { return; }
    if at >= paging::KERNEL_BASE { flush_kernel(); return; }
    let n = cpu::read_cr3() & 0xfff;
    if n == 0 { return; }
    if INVPCID.load(Relaxed) { invpcid(0, n | OURS, at); } else { let g = here(); g.ucr3 = g.ucr3_kept & !KEEP; }
}
