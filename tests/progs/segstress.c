/* Regression and stress test of the kernel's handling of user-controlled
 * CPU state: segment selectors, LDT and TLS descriptors, FS/GS bases, signal
 * frames, flags and stack pointers. Every case must end in the right result
 * or in a clean SIGSEGV of the process, never in a kernel fault.
 *
 *   segstress            every case once, each in its own process
 *   segstress -s SECS    the same cases for SECS seconds, 8 at a time
 *   segstress NAME       one case
 *
 * Linked below 4 GiB (not PIE) so that its 32-bit code can be reached
 * through 32-bit segments. Also runs on Linux (cases marked "FreeTNU" there
 * check stricter behaviour than Linux has). See build.sh. */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <sched.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/mman.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <ucontext.h>
#include <unistd.h>

typedef uint64_t u64;
typedef uint32_t u32;
typedef uint16_t u16;

#define SEL(i) ((u16)((i) << 3 | 7)) /* LDT entry i, ring 3 */
#define CHECK(c) do { if (!(c)) { printf("  line %d: %s\n", __LINE__, #c); fflush(stdout); _exit(1); } } while (0)

/* system calls that do not touch errno (it is %fs-relative) */
static inline long sc6(long n, long a, long b, long c, long d, long e, long f) {
    long r;
    register long r10 asm("r10") = d; register long r8 asm("r8") = e; register long r9 asm("r9") = f;
    asm volatile("syscall" : "=a"(r) : "a"(n), "D"(a), "S"(b), "d"(c), "r"(r10), "r"(r8), "r"(r9) : "rcx", "r11", "memory");
    return r;
}
#define sc(n, a, b, c) sc6(n, (long)(a), (long)(b), (long)(c), 0, 0, 0)

struct udesc { u32 entry, base, limit, flags; };
enum { D32 = 1, DCODE = 2 << 1, DRO = 8, DPAGES = 16, DNP = 32, DUSE = 64, DLM = 128 };
#define FLAT_DATA (D32 | DPAGES | DUSE)
#define FLAT_CODE (D32 | DPAGES | DUSE | DCODE)

static inline long set_ldt(u32 e, u32 base, u32 limit, u32 flags) {
    struct udesc d = { e, base, limit, flags };
    return sc(SYS_modify_ldt, 0x11, &d, sizeof d);
}
static inline long clear_ldt(u32 e) { return set_ldt(e, 0, 0, DRO | DNP); }

static inline void yield(void) { sc(SYS_sched_yield, 0, 0, 0); }
/* off the CPU for certain, and most likely back on another one */
static inline void nap(void) { struct timespec t = { 0, 3000000 }; sc(SYS_nanosleep, &t, 0, 0); }

#define GETSEG(s) ({ u32 v_; asm volatile("mov %%" #s ", %0" : "=r"(v_)); (u16)v_; })
#define SETSEG(s, v) asm volatile("mov %0, %%" #s : : "r"((u32)(v)))
static inline u32 gs0(void) { u32 v; asm volatile("movl %%gs:0, %0" : "=r"(v)); return v; }
static inline u32 fs0(void) { u32 v; asm volatile("movl %%fs:0, %0" : "=r"(v)); return v; }

static inline u64 get_base(int code) { u64 v = 0; sc(SYS_arch_prctl, code, &v, 0); return v; }
#define ARCH_SET_GS 0x1001
#define ARCH_SET_FS 0x1002
#define ARCH_GET_FS 0x1003
#define ARCH_GET_GS 0x1004

/* memory a 32-bit base or pointer reaches */
static void *low(size_t n) {
    void *p = mmap(0, n, PROT_READ | PROT_WRITE | PROT_EXEC, MAP_PRIVATE | MAP_ANONYMOUS | MAP_32BIT, -1, 0);
    CHECK(p != MAP_FAILED);
    return p;
}

/* ------------------------------------------------ 32-bit code */

/* call32(entry, cs, ss, sp): run 32-bit code that ends in lret; its eax */
long call32(void (*entry)(void), u32 cs, u32 ss, u32 sp);
asm(".text\n.globl call32\ncall32:\n"
    "push %rbx; push %rbp; push %r12; push %r13; push %r14; push %r15\n"
    "mov %rsp, %r15\n"
    "sub $8, %ecx\n"
    "movl $call32_back, (%rcx)\n"
    "movl $0x33, 4(%rcx)\n"
    "push %rdx; push %rcx; pushfq; push %rsi; push %rdi\n"
    "iretq\n"
    "call32_back:\n"
    "mov %r15, %rsp\n"
    "mov $0x2b, %edx; mov %edx, %ss\n"
    "pop %r15; pop %r14; pop %r13; pop %r12; pop %rbp; pop %rbx\n"
    "ret\n");

volatile u32 v32_flag, v32_sel;
struct udesc v32_desc;
#define CODE32(name, body) void name(void); asm(".text\n.code32\n.globl " #name "\n" #name ":\n" body "\n.code64\n")
CODE32(c32_pid, "mov $20, %eax; int $0x80; lret");
CODE32(c32_exit42, "mov $1, %eax; mov $42, %ebx; int $0x80; ud2");
/* until v32_flag: with values in the registers a signal could lose */
CODE32(c32_wait, "mov $0x11223344, %ebx; mov $0x55667788, %esi; mov $0x99aabbcc, %edi; mov $0xddeeff00, %ebp\n"
    "1: pause; cmpl $0, v32_flag; je 1b\n"
    "xor %eax, %eax\n"
    "cmp $0x11223344, %ebx; jne 2f; cmp $0x55667788, %esi; jne 2f; cmp $0x99aabbcc, %edi; jne 2f; cmp $0xddeeff00, %ebp; jne 2f\n"
    "mov %cs, %eax\n"
    "2: lret");
/* modify_ldt(0x11, &v32_desc, 16) */
CODE32(c32_modldt, "mov $123, %eax; mov $0x11, %ebx; mov $v32_desc, %ecx; mov $16, %edx; int $0x80; lret");
/* %ds and %es = v32_sel; 200 times sched_yield, then both must still show
   the segment's own first word (in %esi) */
CODE32(c32_ds, "mov v32_sel, %eax; mov %eax, %ds; mov %eax, %es; movl (0), %esi; mov $200, %edi\n"
    "1: mov $158, %eax; int $0x80\n"
    "cmpl %esi, (0); jne 2f; cmpl %esi, %es:(0); jne 2f; dec %edi; jnz 1b\n"
    "mov %esi, %eax; jmp 3f\n"
    "2: mov $-1, %eax\n"
    "3: mov $0x2b, %edx; mov %edx, %ds; mov %edx, %es; lret");

static u32 stack32(void) { return (u32)(uintptr_t)low(65536) + 65536 - 64; }

/* ------------------------------------------------ SIGSEGV to a handler */

static sigjmp_buf jb;
static volatile u64 seg_cs, seg_ss;
static volatile int nsig;
static char altstack[65536] __attribute__((aligned(4096)));

static void on_segv(int s, siginfo_t *i, void *c) {
    greg_t *g = ((ucontext_t *)c)->uc_mcontext.gregs;
    seg_cs = g[REG_CSGSFS] & 0xffff; seg_ss = (u64)g[REG_CSGSFS] >> 48;
    /* the handler itself is always 64-bit code */
    if (GETSEG(cs) != 0x33 || GETSEG(ss) != 0x2b) _exit(99);
    siglongjmp(jb, 1);
}
static void handler(int sig, void (*f)(int, siginfo_t *, void *), int flags) {
    stack_t st = { .ss_sp = altstack, .ss_size = sizeof altstack };
    CHECK(sigaltstack(&st, 0) == 0);
    struct sigaction sa = { .sa_sigaction = f, .sa_flags = SA_SIGINFO | SA_ONSTACK | flags };
    CHECK(sigaction(sig, &sa, 0) == 0);
}

/* ------------------------------------------------ cases: LDT */

static void t_ldt_rules(void) {
    char b[32];
    CHECK(sc(SYS_modify_ldt, 0, b, 32) == 0);                       /* no LDT yet */
    CHECK(set_ldt(8192, 0, 1, FLAT_DATA) == -EINVAL);
    CHECK(set_ldt(0, 0, 0xfffff, FLAT_DATA & ~D32) == -EINVAL);     /* 16-bit */
    CHECK(set_ldt(0, 0, 0xfffff, (FLAT_CODE & ~D32)) == -EINVAL);
    CHECK(set_ldt(0, 0, 0xfffff, FLAT_DATA | 3 << 1) == -EINVAL);   /* conforming code */
    CHECK(set_ldt(1, 0x12345678, 0xabcde, FLAT_CODE | DLM) == 0);   /* never 64-bit */
    CHECK(sc(SYS_modify_ldt, 0, b, 16) == 16);
    u64 d; memcpy(&d, b + 8, 8);
    CHECK(d == 0x12dafb345678bcdeULL);
    CHECK(sc(SYS_modify_ldt, 0, (void *)-4096L, 16) == -EFAULT);
    CHECK(sc(SYS_modify_ldt, 0x11, 0, 16) == -EFAULT);
    CHECK(sc(SYS_modify_ldt, 0x11, b, 15) == -EINVAL);
    CHECK(sc(SYS_modify_ldt, 77, b, 16) == -ENOSYS);
}

/* selectors whose entry goes away, then context switches */
static void t_cleared_data(void) {
    u64 fsb = get_base(ARCH_GET_FS);
    int bad = 0;
    for (int round = 0; round < 6; round++) {
        if (set_ldt(3, 0, 0xfffff, FLAT_DATA)) bad = 1;
        SETSEG(gs, SEL(3)); SETSEG(ds, SEL(3)); SETSEG(es, SEL(3)); SETSEG(fs, SEL(3));
        nap();
        if (GETSEG(fs) != SEL(3) || GETSEG(gs) != SEL(3) || GETSEG(ds) != SEL(3) || GETSEG(es) != SEL(3)) bad = 2;
        long r = round & 1 ? clear_ldt(3) : set_ldt(3, 0, 0xfffff, FLAT_DATA | DNP);
        if (r) bad = 3;
        if (round & 2) nap(); else yield();
        if (GETSEG(fs) || GETSEG(gs) || GETSEG(ds) || GETSEG(es)) bad = 4;
        nap();
    }
    SETSEG(ds, 0x2b); SETSEG(es, 0x2b);
    sc(SYS_arch_prctl, ARCH_SET_FS, fsb, 0);
    CHECK(bad == 0);
}

/* the CS or SS in use is cleared by a system call: IRETQ cannot return */
static void cleared_ret(int ss) {
    u32 sp = stack32();
    handler(SIGSEGV, on_segv, 0);
    for (volatile int i = 0; i < 20; i++) {
        CHECK(set_ldt(5, 0, 0xfffff, ss ? FLAT_DATA : FLAT_CODE) == 0);
        v32_desc = (struct udesc){ 5, 0, 0, DRO | DNP };
        if (sigsetjmp(jb, 1) == 0) {
            call32(c32_modldt, ss ? 0x23 : SEL(5), ss ? SEL(5) : 0x2b, sp);
            CHECK(!"returned on a cleared segment");
        }
        CHECK((ss ? seg_ss : seg_cs) == SEL(5));
    }
}
static void t_cleared_cs(void) { cleared_ret(0); }
static void t_cleared_ss(void) { cleared_ret(1); }
static void t_cleared_cs_kill(void) {
    CHECK(set_ldt(5, 0, 0xfffff, FLAT_CODE) == 0);
    v32_desc = (struct udesc){ 5, 0, 0, DRO | DNP };
    call32(c32_modldt, SEL(5), 0x2b, stack32());
}

static volatile int stop;
static void *flipper(void *a) {
    while (!stop) {
        set_ldt(6, 0, 0xfffff, FLAT_CODE); set_ldt(7, 0, 0xfffff, FLAT_DATA);
        for (volatile int i = 0; i < 2000; i++) ;
        clear_ldt(6); clear_ldt(7);
    }
    return 0;
}
/* ... or by another thread at any moment, also between the kernel's last
   check and IRETQ */
static void t_cleared_race(void) {
    pthread_t t;
    u32 sp = stack32();
    volatile int ok = 0, segv = 0;
    CHECK(pthread_create(&t, 0, flipper, 0) == 0);
    handler(SIGSEGV, on_segv, 0);
    for (volatile int i = 0; i < 4000; i++) {
        if (sigsetjmp(jb, 1) == 0) {
            SETSEG(gs, SEL(7));
            u32 r = call32(c32_pid, SEL(6), SEL(7), sp);
            CHECK(r == (u32)getpid());
            ok++;
        } else segv++;
    }
    SETSEG(gs, 0);
    stop = 1;
    pthread_join(t, 0);
    CHECK(ok + segv == 4000);
}

static u32 *words; /* one page per process or thread, first word its number */
static void t_same_selector(void) {
    pid_t p[6];
    words = low(6 * 4096);
    for (int i = 0; i < 6; i++) words[i * 1024] = 100 + i;
    for (int i = 0; i < 6; i++) {
        if ((p[i] = fork()) == 0) {
            u64 fsb = get_base(ARCH_GET_FS);
            u32 base = (u32)(uintptr_t)(words + i * 1024), bad = 0;
            if (set_ldt(0, base, 4095, D32 | DUSE)) bad++;
            SETSEG(gs, SEL(0)); SETSEG(fs, SEL(0));
            for (int k = 0; k < 1500; k++) {
                if (gs0() != 100u + i || fs0() != 100u + i) bad++;
                if (k % 100 == 0) nap(); else yield();
            }
            sc(SYS_arch_prctl, ARCH_SET_FS, fsb, 0);
            _exit(bad ? 1 : 0);
        }
        CHECK(p[i] > 0);
    }
    for (int i = 0; i < 6; i++) { int st; CHECK(waitpid(p[i], &st, 0) == p[i]); CHECK(st == 0); }
}

/* %ds and %es of 32-bit code, in processes with different LDTs */
static void t_ds_es(void) {
    pid_t p[5];
    words = low(5 * 4096);
    for (int i = 0; i < 5; i++) words[i * 1024] = 200 + i;
    for (int i = 0; i < 5; i++) {
        if ((p[i] = fork()) == 0) {
            u32 sp = stack32();
            CHECK(set_ldt(2, (u32)(uintptr_t)(words + i * 1024), 4095, D32 | DUSE) == 0);
            v32_sel = SEL(2);
            for (int k = 0; k < 5; k++) CHECK(call32(c32_ds, 0x23, 0x2b, sp) == 200 + i);
            _exit(0);
        }
        CHECK(p[i] > 0);
    }
    for (int i = 0; i < 5; i++) { int st; CHECK(waitpid(p[i], &st, 0) == p[i]); CHECK(st == 0); }
}

/* threads already running on other CPUs when the LDT appears, and when an
   entry they have loaded changes; they make no system call in between */
#define NT 3
static volatile int phase, ready[NT], seen[NT][3];
static void *ldt_user(void *a) {
    int i = (int)(long)a;
    ready[i] = 1;
    while (phase < 1) ;
    SETSEG(gs, SEL(4));
    seen[i][1] = gs0();
    ready[i] = 2;
    while (phase < 2) ;
    seen[i][2] = gs0();
    SETSEG(gs, 0);
    return 0;
}
static void all_ready(int n) { for (int i = 0; i < NT; i++) while (ready[i] < n) yield(); }
static void t_shared_ldt(void) {
    pthread_t t[NT];
    u32 *w = low(8192);
    w[0] = 11; w[1024] = 22;
    for (long i = 0; i < NT; i++) CHECK(pthread_create(&t[i], 0, ldt_user, (void *)i) == 0);
    all_ready(1);
    nap(); /* now they spin on CPUs of their own */
    CHECK(set_ldt(4, (u32)(uintptr_t)w, 4095, D32 | DUSE) == 0);
    phase = 1;
    all_ready(2);
    CHECK(set_ldt(4, (u32)(uintptr_t)(w + 1024), 4095, D32 | DUSE) == 0); /* FreeTNU: seen at once in %gs too */
    phase = 2;
    for (int i = 0; i < NT; i++) pthread_join(t[i], 0);
    for (int i = 0; i < NT; i++) { CHECK(seen[i][1] == 11); CHECK(seen[i][2] == 22); }
}

/* fork, threads and exec with selectors loaded */
static long int80(long n, long b, long c, long d) {
    long r;
    asm volatile("int $0x80" : "=a"(r) : "a"(n), "b"(b), "c"(c), "d"(d) : "memory", "cc");
    return r;
}
static u32 inherit_gs;
static void *inherit_thread(void *a) {
    for (int k = 0; k < 20; k++) { if (GETSEG(gs) != inherit_gs || gs0() != 77) return (void *)1; nap(); }
    return 0;
}
static void inherit(u32 sel) {
    inherit_gs = sel;
    SETSEG(gs, sel);
    CHECK(gs0() == 77);
    for (int k = 0; k < 5; k++) {
        pid_t p = fork();
        if (p == 0) _exit(inherit_thread(0) ? 1 : 0);
        int st;
        CHECK(waitpid(p, &st, 0) == p); CHECK(st == 0);
        pthread_t t; void *r;
        CHECK(pthread_create(&t, 0, inherit_thread, 0) == 0);
        pthread_join(t, &r);
        CHECK(r == 0);
        /* fork by int 0x80: the FS base (TLS) must survive as well */
        p = int80(2, 0, 0, 0);
        if (p == 0) { errno = 5; _exit(errno == 5 && !inherit_thread(0) ? 0 : 1); }
        CHECK(waitpid(p, &st, 0) == p); CHECK(st == 0);
    }
}
static void t_inherit_ldt(void) {
    u32 *w = low(4096); w[0] = 77;
    CHECK(set_ldt(9, (u32)(uintptr_t)w, 4095, D32 | DUSE) == 0);
    inherit(SEL(9));
}
static void t_inherit_tls(void) {
    u32 *w = low(8192); w[0] = 77;
    struct udesc *d = (void *)(w + 1024);
    *d = (struct udesc){ -1, (u32)(uintptr_t)w, 4095, D32 | DUSE };
    CHECK(int80(243, (long)d, 0, 0) == 0);
    CHECK(d->entry >= 12 && d->entry <= 14);
    inherit(d->entry << 3 | 3);
    /* refused descriptors, and a cleared one in use */
    struct udesc ok = *d;
    d->flags = DUSE; CHECK(int80(243, (long)d, 0, 0) == -EINVAL);
    d->flags = FLAT_CODE; CHECK(int80(243, (long)d, 0, 0) == -EINVAL);
    *d = (struct udesc){ ok.entry, 0, 0, DRO | DNP };
    CHECK(int80(243, (long)d, 0, 0) == 0);
    nap();
    CHECK(GETSEG(gs) == 0);
}
static void t_exec(void) {
    CHECK(set_ldt(1, 0, 0xfffff, FLAT_DATA) == 0);
    SETSEG(gs, SEL(1)); SETSEG(ds, SEL(1)); SETSEG(es, SEL(1));
    execl("/proc/self/exe", "segstress", "after-exec", (char *)0);
    CHECK(!"exec");
}
static void t_after_exec(void) {
    char b[16];
    CHECK(GETSEG(gs) == 0 && GETSEG(fs) == 0);
    CHECK(GETSEG(ds) != SEL(1) && GETSEG(es) != SEL(1));
    CHECK(sc(SYS_modify_ldt, 0, b, 16) == 0);
    CHECK(get_base(ARCH_GET_GS) == 0);
    nap();
}

/* ------------------------------------------------ cases: bases */

static u64 gsword = 0x1122334455667788ULL;
static void t_fs_gs_base(void) {
    u64 fsb = get_base(ARCH_GET_FS), v, w;
    for (int k = 0; k < 200; k++) {
        CHECK(sc(SYS_arch_prctl, ARCH_SET_GS, &gsword, 0) == 0);
        asm volatile("mov %%fs:0, %0" : "=r"(v)); CHECK(v == fsb); /* TLS self pointer */
        CHECK(sc(SYS_arch_prctl, ARCH_SET_FS, fsb, 0) == 0);
        asm volatile("mov %%gs:0, %0" : "=r"(w)); CHECK(w == gsword);
        if (k & 1) yield();
        if (k % 50 == 0) nap();
        asm volatile("mov %%fs:0, %0; mov %%gs:0, %1" : "=r"(v), "=r"(w)); CHECK(v == fsb && w == gsword);
        CHECK(get_base(ARCH_GET_GS) == (u64)&gsword && get_base(ARCH_GET_FS) == fsb);
    }
}
static const u64 noncanon[] = { 0x800000000000ULL, 0x7ffffffff000ULL, 0xffff7fffffffffffULL, 0xffff800000000000ULL, 0x8000000000000000ULL, ~0ULL };
static void t_noncanon_base(void) {
    u64 fsb = get_base(ARCH_GET_FS);
    for (int i = 0; i < 6; i++) {
        CHECK(sc(SYS_arch_prctl, ARCH_SET_GS, noncanon[i], 0) == -EPERM);
        CHECK(sc(SYS_arch_prctl, ARCH_SET_FS, noncanon[i], 0) == -EPERM);
        /* CLONE_VM | SIGCHLD | CLONE_SETTLS */
        CHECK(sc6(SYS_clone, 0x80000 | 0x100 | 17, (long)(altstack + 32768), 0, 0, noncanon[i], 0) == -EPERM);
    }
    CHECK(sc(SYS_arch_prctl, ARCH_SET_GS, 0x7fffffffefffULL, 0) == 0);
    nap();
    CHECK(get_base(ARCH_GET_GS) == 0x7fffffffefffULL && get_base(ARCH_GET_FS) == fsb);
}

/* ------------------------------------------------ cases: signal frames */

static u64 want_rip, want_rsp, want_segs, want_flags;
static void on_usr1(int s, siginfo_t *i, void *c) {
    ucontext_t *u = c;
    greg_t *g = u->uc_mcontext.gregs;
    if (want_rip) g[REG_RIP] = want_rip;
    if (want_rsp) g[REG_RSP] = want_rsp;
    if (want_segs) g[REG_CSGSFS] = want_segs;
    if (want_flags) g[REG_EFL] |= want_flags;
}
/* sigreturn to a bad context: SIGSEGV, to a handler that can go on */
static void bad_return(void) {
    handler(SIGUSR1, on_usr1, 0);
    handler(SIGSEGV, on_segv, 0);
    for (volatile int k = 0; k < 3; k++)
        if (sigsetjmp(jb, 1) == 0) { raise(SIGUSR1); CHECK(!"returned to a bad context"); }
}
static void t_sigreturn_rip(void) { for (volatile int i = 0; i < 6; i++) { want_rip = noncanon[i]; bad_return(); } }
static void t_sigreturn_rsp(void) { for (volatile int i = 0; i < 6; i++) { want_rsp = noncanon[i]; bad_return(); } }
static void t_sigreturn_rip_kill(void) { want_rip = 1ULL << 47; handler(SIGUSR1, on_usr1, 0); raise(SIGUSR1); }
static void t_sigreturn_segs(void) {
    static const u16 cs[] = { 0, 3, 8, 0x0b, 0x10, 0x13, 0x2b, 0x43, 0x4b, 0x53, 0x5b, 0x63, 0x83, 7, 0xffff };
    static const u16 ss[] = { 0, 3, 8, 0x10, 0x13, 0x23, 0x33, 0x43, 0x53, 0x63, 0x83, 7, 0xfff7 };
    for (volatile unsigned i = 0; i < sizeof cs / 2; i++) { want_segs = 0x002b000000000000ULL | cs[i]; bad_return(); }
    for (volatile unsigned i = 0; i < sizeof ss / 2; i++) { want_segs = (u64)ss[i] << 48 | 0x33; if (want_segs >> 48 == 0x2b) continue; bad_return(); }
}
static void bad_handler(u64 addr, int flags) {
    struct sigaction sa = { .sa_flags = flags };
    sa.sa_handler = (void (*)(int))addr;
    CHECK(sigaction(SIGSEGV, &sa, 0) == 0);
    raise(SIGSEGV);
}
static void t_bad_handler(void) { bad_handler(1ULL << 47, 0); }
/* every fault pushes one more frame: the kernel's stack must not grow */
static void t_bad_handler_nodefer(void) { bad_handler(1ULL << 63, SA_NODEFER); }

static volatile u64 sig_cs;
static void on_count(int s, siginfo_t *i, void *c) {
    sig_cs = ((ucontext_t *)c)->uc_mcontext.gregs[REG_CSGSFS] & 0xffff;
    if (GETSEG(cs) != 0x33) _exit(98);
    if (++nsig >= 50) v32_flag = 1;
}
/* signals while the program runs 32-bit code */
static void signal32(u32 cs, u32 ss) {
    u32 sp = stack32();
    pid_t me = getpid();
    nsig = 0; v32_flag = 0;
    handler(SIGUSR2, on_count, 0);
    pid_t p = fork();
    if (p == 0) { for (;;) { kill(me, SIGUSR2); nap(); } }
    CHECK(p > 0);
    CHECK(call32(c32_wait, cs, ss, sp) == cs);
    signal(SIGUSR2, SIG_IGN);
    kill(p, SIGKILL);
    waitpid(p, 0, 0);
    CHECK(nsig >= 50);
}
static void t_signal_code32(void) { signal32(0x23, 0x2b); CHECK(sig_cs == 0x23 || sig_cs == 0x33); }
static void t_signal_ldt_code(void) {
    CHECK(set_ldt(10, 0, 0xfffff, FLAT_CODE) == 0 && set_ldt(11, 0, 0xfffff, FLAT_DATA) == 0);
    signal32(SEL(10), SEL(11));
}

/* a signal with the stack pointer somewhere it must not write */
static void signal_at(u64 rsp) {
    handler(SIGUSR1, on_usr1, 0);
    struct sigaction sa = { .sa_sigaction = on_usr1, .sa_flags = SA_SIGINFO }; /* on the current stack */
    CHECK(sigaction(SIGUSR1, &sa, 0) == 0);
    long pid = getpid();
    asm volatile("mov %0, %%rsp; syscall; ud2" : : "r"(rsp), "a"((long)SYS_kill), "D"(pid), "S"((long)SIGUSR1) : "rcx", "r11");
}
static void t_stack_kernel1(void) { signal_at(0xffffffff80100000ULL); }
static void t_stack_kernel2(void) { signal_at(0xffff800000100000ULL); }
static void t_stack_noncanon(void) { signal_at(0x900000000000ULL); }
static void t_stack_zero(void) { signal_at(0); }
static void t_stack_readonly(void) {
    char *p = mmap(0, 65536, PROT_READ, MAP_SHARED | MAP_ANONYMOUS, -1, 0);
    CHECK(p != MAP_FAILED);
    for (int i = 0; i < 65536; i++) CHECK(p[i] == 0); /* every page present */
    pid_t c = fork();
    if (c == 0) signal_at((u64)(p + 65536 - 64));
    int st;
    CHECK(waitpid(c, &st, 0) == c && WIFSIGNALED(st) && WTERMSIG(st) == SIGSEGV);
    for (int i = 0; i < 65536; i++) CHECK(p[i] == 0);
}
/* a frame written after fork must not show up in the other process */
static void t_frame_cow(void) {
    memset(altstack, 0x5a, sizeof altstack);
    handler(SIGUSR1, on_usr1, 0);
    pid_t c = fork();
    if (c == 0) { raise(SIGUSR1); _exit(0); }
    int st;
    CHECK(waitpid(c, &st, 0) == c && st == 0);
    for (unsigned i = 0; i < sizeof altstack; i++) CHECK(altstack[i] == 0x5a);
}

/* ------------------------------------------------ cases: entry and flags */

static void t_int80_ldt(void) {
    u32 sp = stack32();
    CHECK(set_ldt(0, 0, 0xfffff, FLAT_CODE) == 0);
    for (int i = 0; i < 100; i++) CHECK(call32(c32_pid, SEL(0), 0x2b, sp) == getpid());
    CHECK(call32(c32_pid, 0x23, 0x2b, sp) == getpid());
    CHECK(int80(20, 0, 0, 0) == getpid()); /* from 64-bit code too */
    pid_t p = fork();
    if (p == 0) call32(c32_exit42, SEL(0), 0x2b, sp);
    int st;
    CHECK(waitpid(p, &st, 0) == p && WIFEXITED(st) && WEXITSTATUS(st) == 42);
}
/* NT set: IRETQ in the kernel would fault if SYSCALL did not clear it */
static void t_flag_nt(void) {
    long pid = getpid();
    for (int i = 0; i < 100; i++) {
        long r = i & 1 ? SYS_getpid : SYS_sched_yield;
        asm volatile("pushfq; orq $0x44000, (%%rsp); popfq; syscall; pushfq; andq $~0x44000, (%%rsp); popfq" : "+a"(r) : : "rcx", "r11", "memory", "cc");
        CHECK(r == (i & 1 ? pid : 0));
    }
}
static volatile int traps;
static void on_trap(int s, siginfo_t *i, void *c) { traps++; }
static void t_flag_tf(void) {
    handler(SIGTRAP, on_trap, 0);
    long r = SYS_getpid;
    asm volatile("pushfq; orq $0x100, (%%rsp); popfq; nop; nop; syscall; nop; int $0x80; nop; pushfq; andq $~0x100, (%%rsp); popfq" : "+a"(r) : : "rcx", "r11", "memory", "cc");
    CHECK(traps >= 5);
    /* and set by sigreturn */
    traps = 0;
    want_flags = 0x100;
    handler(SIGUSR1, on_usr1, 0);
    raise(SIGUSR1);
    asm volatile("nop; nop; pushfq; andq $~0x100, (%%rsp); popfq" : : : "memory", "cc");
    CHECK(traps >= 1);
}

/* memory calls on addresses that are not the program's */
static void t_kernel_addresses(void) {
    static const u64 at[] = { 0xffffffff80000000ULL, 0xffff800000100000ULL, 0x7ffffffff000ULL, 0x800000000000ULL, 0xfffffffffffff000ULL };
    for (int i = 0; i < 5; i++) {
        CHECK(sc(SYS_mprotect, at[i], 4096, 7) == -ENOMEM);
        CHECK(sc(SYS_munmap, at[i], 4096, 0) == -EINVAL);
        long r = sc6(SYS_mmap, at[i], 8192, 3, MAP_FIXED | MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        CHECK(r == -EINVAL || r == -ENOMEM);
        void *p = mmap(0, 4096, 3, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
        CHECK(sc6(SYS_mremap, (long)p, 4096, 8192, 3, at[i], 0) == -EINVAL);
        r = sc6(SYS_mremap, at[i], 4096, 8192, 1, 0, 0);
        CHECK(r == -EINVAL || r == -EFAULT);
        munmap(p, 4096);
    }
    CHECK(sc(SYS_mprotect, 0x1000, -4096L, 7) == -ENOMEM);
    CHECK(sc(SYS_munmap, 0x1000, -4096L, 0) == -EINVAL);
}

/* ------------------------------------------------ driver */

#define OK 0
#define KILLED SIGSEGV
static const struct { const char *name; void (*f)(void); int want; } cases[] = {
    { "ldt-rules", t_ldt_rules, OK }, { "cleared-data", t_cleared_data, OK },
    { "cleared-cs", t_cleared_cs, OK }, { "cleared-ss", t_cleared_ss, OK },
    { "cleared-cs-kill", t_cleared_cs_kill, KILLED }, { "cleared-race", t_cleared_race, OK },
    { "same-selector", t_same_selector, OK }, { "ds-es", t_ds_es, OK }, { "shared-ldt", t_shared_ldt, OK },
    { "inherit-ldt", t_inherit_ldt, OK }, { "inherit-tls", t_inherit_tls, OK }, { "exec", t_exec, OK },
    { "fs-gs-base", t_fs_gs_base, OK }, { "noncanon-base", t_noncanon_base, OK },
    { "sigreturn-rip", t_sigreturn_rip, OK }, { "sigreturn-rsp", t_sigreturn_rsp, OK },
    { "sigreturn-rip-kill", t_sigreturn_rip_kill, KILLED }, { "sigreturn-segs", t_sigreturn_segs, OK },
    { "bad-handler", t_bad_handler, KILLED }, { "bad-handler-nodefer", t_bad_handler_nodefer, KILLED },
    { "signal-code32", t_signal_code32, OK }, { "signal-ldt-code", t_signal_ldt_code, OK },
    { "stack-kernel1", t_stack_kernel1, KILLED }, { "stack-kernel2", t_stack_kernel2, KILLED },
    { "stack-noncanon", t_stack_noncanon, KILLED }, { "stack-zero", t_stack_zero, KILLED },
    { "stack-readonly", t_stack_readonly, OK }, { "frame-cow", t_frame_cow, OK },
    { "int80-ldt", t_int80_ldt, OK }, { "flag-nt", t_flag_nt, OK }, { "flag-tf", t_flag_tf, OK },
    { "kernel-addresses", t_kernel_addresses, OK },
};
#define NCASES (int)(sizeof cases / sizeof *cases)

static pid_t start(int i) {
    fflush(stdout);
    pid_t p = fork();
    if (p == 0) { cases[i].f(); fflush(stdout); _exit(0); }
    return p;
}
static int good(int i, int st) { return cases[i].want == OK ? st == 0 : WIFSIGNALED(st) && WTERMSIG(st) == cases[i].want; }

int main(int c, char **v) {
    if (c > 1 && !strcmp(v[1], "after-exec")) { t_after_exec(); return 0; }
    int failed = 0, ran = 0;
    if (c > 2 && !strcmp(v[1], "-s")) {
        enum { PAR = 8 };
        pid_t p[PAR] = { 0 }; int which[PAR], next = 0, live = 0;
        time_t end = time(0) + atoi(v[2]);
        for (;;) {
            for (int k = 0; k < PAR && time(0) < end; k++)
                if (!p[k]) { which[k] = next; p[k] = start(next); if (p[k] < 0) { perror("fork"); return 1; } next = (next + 1) % NCASES; live++; }
            if (!live) break;
            int st; pid_t q = wait(&st);
            for (int k = 0; k < PAR; k++) if (p[k] == q) {
                p[k] = 0; live--; ran++;
                if (!good(which[k], st)) { failed++; printf("FAIL %s (status %#x)\n", cases[which[k]].name, st); }
            }
        }
    } else for (int i = 0; i < NCASES; i++) {
        if (c > 1 && strcmp(v[1], cases[i].name)) continue;
        int st; pid_t p = start(i);
        if (p < 0 || waitpid(p, &st, 0) != p) { perror("fork"); return 1; }
        ran++;
        if (good(i, st)) printf("ok   %s\n", cases[i].name);
        else { failed++; printf("FAIL %s (status %#x)\n", cases[i].name, st); }
    }
    printf("segstress: %d ran, %d failed\n", ran, failed);
    return failed || !ran;
}
