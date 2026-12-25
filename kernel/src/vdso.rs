//! The clock without a system call. Every 64-bit program finds a small shared
//! library in its memory (AT_SYSINFO_EHDR, [vdso] in /proc/PID/maps), whose
//! functions read the processor's counter themselves; the page before it
//! ([vvar]) says how the counter becomes the time. Browsers, games and graphics
//! drivers ask for the time some hundred thousand times a second: that must not
//! cost the kernel lock.
//!
//! Where the counters of the processors cannot be made to agree (arch::tsc),
//! `MODE` is 0 and the functions make the system call.
use crate::mm::shm::ShmObj;
use alloc::sync::Arc;
use alloc::vec::Vec;
use core::sync::atomic::{AtomicU64, Ordering::*};

/// The words of [vvar]. `SEQ` is odd while the others change.
const SEQ: usize = 0;
const MODE: usize = 1;
const TSC0: usize = 2;
const NS_PER: usize = 3; // ns per cycle, 32 bits of fraction
const WALL: usize = 4; // wall clock at uptime 0, in ns
const DRIFT: usize = 5; // how much faster the wall clock runs (40 bits of fraction)
const DRIFT_AT: usize = 6; // since when (uptime in ns)
const SLEPT: usize = 7; // CLOCK_BOOTTIME - CLOCK_MONOTONIC, in ns

const CODE: usize = 0x800;

core::arch::global_asm!(r#"
.pushsection .rodata.vdso, "a"
.balign 64
.globl vdso_code
vdso_code:
# in: ecx = 0 since the start, 1 wall clock, 2 with the time asleep.
# out: rax = ns, or CF set: ask the kernel. Changes rcx rdx r8 r9 r10.
2:  lea r8, [rip + vdso_code - 0x1800]
3:  mov r9, [r8]
    test r9b, 1
    jnz 4f
    cmp qword ptr [r8 + 8], 1
    jne 5f
    lfence
    rdtsc
    shl rdx, 32
    or rax, rdx
    xor edx, edx
    sub rax, [r8 + 16]
    cmovs rax, rdx
    mul qword ptr [r8 + 24]
    shrd rax, rdx, 32
    test ecx, ecx
    jz 6f
    cmp ecx, 2
    je 7f
    mov r10, rax
    cmp qword ptr [r8 + 40], 0
    je 8f
    xor edx, edx
    sub rax, [r8 + 48]
    cmovs rax, rdx
    imul qword ptr [r8 + 40]
    shrd rax, rdx, 40
    add r10, rax
8:  mov rax, [r8 + 32]
    add rax, r10
    jmp 6f
7:  add rax, [r8 + 56]
6:  cmp r9, [r8]
    jne 3b
    clc
    ret
4:  pause
    jmp 3b
5:  stc
    ret

.balign 32
.globl vdso_clock_gettime
vdso_clock_gettime:
    endbr64
    cmp edi, 11
    ja 9f
    mov eax, 0x921          # REALTIME, REALTIME_COARSE, REALTIME_ALARM, TAI
    mov ecx, 1
    bt eax, edi
    jc 1f
    mov eax, 0x52           # MONOTONIC, MONOTONIC_RAW, MONOTONIC_COARSE
    xor ecx, ecx
    bt eax, edi
    jc 1f
    mov eax, 0x280          # BOOTTIME, BOOTTIME_ALARM
    mov ecx, 2
    bt eax, edi
    jnc 9f
1:  call 2b
    jc 9f
    mov rcx, rax
    shr rax, 9
    movabs rdx, 0x44B82FA09B5A53
    mul rdx
    shr rdx, 11
    imul rax, rdx, 1000000000
    sub rcx, rax
    mov [rsi], rdx
    mov [rsi + 8], rcx
    xor eax, eax
    ret
9:  mov eax, 228
    syscall
    ret

.balign 32
.globl vdso_gettimeofday
vdso_gettimeofday:
    endbr64
    test rsi, rsi
    jnz 9f
    test rdi, rdi
    jz 9f
    mov ecx, 1
    call 2b
    jc 9f
    mov rcx, rax
    shr rax, 9
    movabs rdx, 0x44B82FA09B5A53
    mul rdx
    shr rdx, 11
    imul rax, rdx, 1000000000
    sub rcx, rax
    mov [rdi], rdx
    mov rax, rcx
    movabs rdx, 0x20C49BA5E353F7D
    mul rdx
    shr rdx, 3
    mov [rdi + 8], rdx
    xor eax, eax
    ret
9:  mov eax, 96
    syscall
    ret

.balign 32
.globl vdso_time
vdso_time:
    endbr64
    mov ecx, 1
    call 2b
    jc 9f
    shr rax, 9
    movabs rdx, 0x44B82FA09B5A53
    mul rdx
    shr rdx, 11
    mov rax, rdx
    test rdi, rdi
    jz 1f
    mov [rdi], rax
1:  ret
9:  mov eax, 201
    syscall
    ret
.globl vdso_code_end
vdso_code_end:
.popsection
"#);

extern "C" {
    static vdso_code: u8;
    static vdso_clock_gettime: u8;
    static vdso_gettimeofday: u8;
    static vdso_time: u8;
    static vdso_code_end: u8;
}

/// The shared library, one page: headers and tables, then the code.
fn image() -> Vec<u8> {
    let at = |s: *const u8| s as usize - (&raw const vdso_code) as usize;
    let len = at(&raw const vdso_code_end);
    let mut p = alloc::vec![0u8; 4096];
    p[CODE..CODE + len].copy_from_slice(unsafe { core::slice::from_raw_parts(&raw const vdso_code, len) });
    let fns: [(&str, usize); 3] = [("__vdso_clock_gettime", at(&raw const vdso_clock_gettime)), ("__vdso_gettimeofday", at(&raw const vdso_gettimeofday)), ("__vdso_time", at(&raw const vdso_time))];
    // names
    let mut names: Vec<u8> = alloc::vec![0];
    let mut name = |s: &str| { let a = names.len() as u32; names.extend_from_slice(s.as_bytes()); names.push(0); a };
    let (soname, version) = (name("linux-vdso.so.1"), name("LINUX_2.6"));
    let fnames = fns.map(|f| name(f.0));
    fn hash(s: &str) -> u32 { s.bytes().fold(0u32, |h, c| { let h = (h << 4).wrapping_add(c as u32); let g = h & 0xf000_0000; (h ^ g >> 24) & !g }) }
    let mut put = |at: usize, b: &[u8]| p[at..at + b.len()].copy_from_slice(b);
    let words = |w: &[u64]| -> Vec<u8> { w.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let halves = |w: &[u32]| -> Vec<u8> { w.iter().flat_map(|w| w.to_le_bytes()).collect() };
    let (dynsym, versym, verdef, chain, dynamic, strtab) = (0x140, 0x1a0, 0x1b0, 0x210, 0x240, 0x340);
    // ELF header: 64-bit, little endian, a shared object for x86-64
    put(0, &[0x7f, b'E', b'L', b'F', 2, 1, 1, 0]);
    put(16, &halves(&[3 | 62 << 16, 1]));
    put(24, &words(&[(CODE + at(&raw const vdso_clock_gettime)) as u64, 64, 0]));
    put(52, &halves(&[64 | 56 << 16, 2 | 64 << 16, 0]));
    // PT_LOAD (read, execute) and PT_DYNAMIC (read)
    put(64, &words(&[1 | 5 << 32, 0, 0, 0, 4096, 4096, 4096]));
    put(120, &words(&[2 | 4 << 32, dynamic as u64, dynamic as u64, dynamic as u64, 0x100, 0x100, 8]));
    for (i, f) in fns.iter().enumerate() {
        // global function, in "section" 1
        put(dynsym + 24 * (i + 1), &words(&[fnames[i] as u64 | 0x12 << 32 | 1 << 48, (CODE + f.1) as u64, 32]));
        put(versym + 2 * (i + 1), &2u16.to_le_bytes());
    }
    // version 1 is the file itself, version 2 is LINUX_2.6
    put(verdef, &halves(&[1 | 1 << 16, 1 | 1 << 16, hash("linux-vdso.so.1"), 20, 28, soname, 0]));
    put(verdef + 28, &halves(&[1, 2 | 1 << 16, hash("LINUX_2.6"), 20, 0, version, 0]));
    // one bucket with all of them
    put(chain, &halves(&[1, 4, 1, 0, 2, 3, 0]));
    put(strtab, &names);
    put(dynamic, &words(&[4, chain as u64, 5, strtab as u64, 6, dynsym as u64, 10, names.len() as u64, 11, 24, 14, soname as u64, 0x6fff_fffc, verdef as u64, 0x6fff_fffd, 2, 0x6fff_fff0, versym as u64, 0, 0]));
    assert!(strtab + names.len() <= CODE && CODE + len <= 4096);
    p
}

static PAGES: spin::Once<Arc<ShmObj>> = spin::Once::new();
/// Where the kernel writes [vvar].
static VARS: AtomicU64 = AtomicU64::new(0);

fn var(i: usize) -> Option<&'static AtomicU64> { let v = VARS.load(Relaxed); (v != 0).then(|| unsafe { &*((v + i as u64 * 8) as *const AtomicU64) }) }

/// [vvar] and [vdso], to be mapped one after the other, private and never
/// writable: a program that wants to change them gets a copy.
pub fn pages() -> &'static Arc<ShmObj> {
    PAGES.call_once(|| {
        let mut b = alloc::vec![0u8; 4096];
        b.extend_from_slice(&image());
        let o = Arc::new(ShmObj::from_bytes(&b).expect("vdso"));
        VARS.store(crate::mm::phys_to_virt(o.frame(0).expect("vdso")) as u64, Relaxed);
        update();
        o
    })
}

/// The clock was set, or goes on after a pause: tell the programs.
pub fn update() {
    let Some(seq) = var(SEQ) else { return };
    let n = seq.load(Relaxed);
    seq.store(n | 1, SeqCst);
    let set = |i: usize, v: u64| var(i).unwrap().store(v, SeqCst);
    let (tsc0, per) = crate::arch::pit::tsc_scale();
    let (wall, drift, at) = crate::time::scale();
    set(MODE, (crate::arch::tsc::plain() && crate::arch::pit::tsc_khz() > 1000 && crate::cmdline_arg("vdso") != Some("off")) as u64);
    set(TSC0, tsc0); set(NS_PER, per);
    set(WALL, wall); set(DRIFT, drift as u64); set(DRIFT_AT, at);
    set(SLEPT, crate::time::slept_us() * 1000);
    seq.store((n | 1) + 1, SeqCst);
}
