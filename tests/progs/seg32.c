/* The i386 side of segstress.c: signal frames, TLS and LDT of a 32-bit
 * process (int 0x80 sigreturn, %ds/%es in frames). */
#define _GNU_SOURCE
#include <errno.h>
#include <pthread.h>
#include <setjmp.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>
#include <sys/syscall.h>
#include <sys/wait.h>
#include <time.h>
#include <ucontext.h>
#include <unistd.h>

#define CHECK(c) do { if (!(c)) { printf("  line %d: %s\n", __LINE__, #c); fflush(stdout); _exit(1); } } while (0)
#define SEL(i) ((i) << 3 | 7)
#define GETSEG(s) ({ uint32_t v_; __asm__ volatile("mov %%" #s ", %0" : "=r"(v_)); v_ & 0xffff; })
#define SETSEG(s, v) __asm__ volatile("mov %0, %%" #s : : "r"((uint32_t)(v)))

struct udesc { uint32_t entry, base, limit, flags; };
enum { FLAT_DATA = 1 | 16 | 64, FLAT_CODE = FLAT_DATA | 4, EMPTY = 8 | 32 };
static long set_ldt(uint32_t e, uint32_t limit, uint32_t flags) {
    struct udesc d = { e, 0, limit, flags };
    return syscall(SYS_modify_ldt, 0x11, &d, sizeof d);
}
static void nap(void) { struct timespec t = { 0, 3000000 }; nanosleep(&t, 0); }

static sigjmp_buf jb;
static volatile int which, val, hits, h_ds, h_es, h_cs;
static char alt[65536];
static void on_usr1(int s, siginfo_t *i, void *c) {
    greg_t *g = ((ucontext_t *)c)->uc_mcontext.gregs;
    h_ds = g[REG_DS] & 0xffff; h_es = g[REG_ES] & 0xffff; h_cs = GETSEG(cs);
    hits += GETSEG(ds) == 0x2b && GETSEG(es) == 0x2b && GETSEG(ss) == 0x2b;
    if (which >= 0) g[which] = val;
}
static void on_segv(int s, siginfo_t *i, void *c) { if (GETSEG(cs) != 0x23) _exit(99); siglongjmp(jb, 1); }
static void handlers(void) {
    stack_t st = { .ss_sp = alt, .ss_size = sizeof alt };
    CHECK(sigaltstack(&st, 0) == 0);
    struct sigaction a = { .sa_sigaction = on_usr1, .sa_flags = SA_SIGINFO | SA_ONSTACK };
    CHECK(sigaction(SIGUSR1, &a, 0) == 0);
    a.sa_sigaction = on_segv;
    CHECK(sigaction(SIGSEGV, &a, 0) == 0);
}

/* %ds and %es are saved, flat in the handler, and come back */
static void t_frame_segs(void) {
    which = -1;
    handlers();
    CHECK(set_ldt(1, 0xfffff, FLAT_DATA) == 0);
    long pid = getpid();
    for (int k = 0; k < 50; k++) {
        uint32_t d, e; long r;
        __asm__ volatile("mov %4, %%ds; mov %4, %%es; int $0x80; mov %%ds, %1; mov %%es, %2; mov %5, %%ds; mov %5, %%es"
            : "=a"(r), "=S"(d), "=D"(e) : "0"(SYS_kill), "r"(SEL(1)), "r"(0x2b), "b"(pid), "c"(SIGUSR1) : "memory");
        CHECK(r == 0 && (d & 0xffff) == SEL(1) && (e & 0xffff) == SEL(1));
        CHECK(h_ds == SEL(1) && h_es == SEL(1) && h_cs == 0x23);
    }
    CHECK(hits == 50);
}
/* sigreturn to selectors that cannot be loaded */
static void t_bad_cs_ss(void) {
    static const int bad[] = { 0, 3, 8, 0x0b, 0x10, 0x13, 0x43, 0x53, 0x73, 7, 0xffff };
    handlers();
    for (volatile int k = 0; k < 22; k++) {
        which = k & 1 ? REG_CS : REG_SS; val = bad[k / 2];
        if (sigsetjmp(jb, 1) == 0) { raise(SIGUSR1); CHECK(!"returned"); }
    }
}
static void t_bad_data(void) {
    static const int bad[] = { 8, 0x10, 0x43, 0x53, 0x73, 7, 0xffff };
    handlers();
    for (int k = 0; k < 7; k++) {
        which = REG_FS; val = bad[k];
        raise(SIGUSR1);
        CHECK(GETSEG(fs) == 0);
        nap();
        /* no %ds: the next access faults, and the handler has a good one
           (QEMU's TCG does not check limits: there the access works) */
        which = REG_DS;
        if (sigsetjmp(jb, 1) == 0) {
            raise(SIGUSR1);
            int d = GETSEG(ds);
            SETSEG(ds, 0x2b);
            CHECK(d == 0);
        }
        CHECK(GETSEG(ds) == 0x2b);
    }
}
static void t_cleared(void) {
    CHECK(set_ldt(2, 0xfffff, FLAT_DATA) == 0);
    SETSEG(fs, SEL(2)); SETSEG(es, SEL(2));
    nap();
    int f = GETSEG(fs), e = GETSEG(es);
    struct udesc d = { 2, 0, 0, EMPTY };
    long r = syscall(SYS_modify_ldt, 0x11, &d, sizeof d);
    int f2 = GETSEG(fs), e2 = GETSEG(es);
    SETSEG(es, 0x2b);
    CHECK(f == SEL(2) && e == SEL(2) && r == 0 && f2 == 0 && e2 == 0);
}
static __thread int tv = 5;
static void *thr(void *a) {
    tv = (int)(intptr_t)a;
    for (int k = 0; k < 100; k++) { if (tv != (int)(intptr_t)a) return (void *)1; if (k % 10) sched_yield(); else nap(); }
    return 0;
}
static void t_tls(void) {
    pthread_t t[6]; void *r;
    for (intptr_t i = 0; i < 6; i++) CHECK(pthread_create(&t[i], 0, thr, (void *)(100 + i)) == 0);
    for (int i = 0; i < 6; i++) { pthread_join(t[i], &r); CHECK(r == 0); }
    CHECK(tv == 5);
    pid_t p = fork();
    if (p == 0) _exit(thr((void *)9) ? 1 : 0);
    int st;
    CHECK(waitpid(p, &st, 0) == p && st == 0 && tv == 5);
}

int main(void) {
    static const struct { const char *n; void (*f)(void); } c[] = {
        { "frame-segs", t_frame_segs }, { "bad-cs-ss", t_bad_cs_ss }, { "bad-data", t_bad_data }, { "cleared", t_cleared }, { "tls", t_tls } };
    int failed = 0;
    for (int i = 0; i < 5; i++) {
        fflush(stdout);
        pid_t p = fork();
        if (p == 0) { c[i].f(); _exit(0); }
        int st = -1;
        waitpid(p, &st, 0);
        printf("%s %s (status %#x)\n", st ? "FAIL" : "ok  ", c[i].n, st);
        failed += st != 0;
    }
    printf("seg32: 5 ran, %d failed\n", failed);
    return failed != 0;
}
