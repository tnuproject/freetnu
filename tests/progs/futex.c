/* FUTEX_WAKE_OP changes the second word in one step, as threads that never
 * enter the kernel do; a semaphore built like Qt's loses neither a token nor
 * a wake-up.   prints "FUTEX-OK" */
#include <errno.h>
#include <linux/futex.h>
#include <pthread.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdint.h>
#include <stdio.h>
#include <sys/syscall.h>
#include <time.h>
#include <unistd.h>
static int bad, n;
#define CHECK(c, ...) do { n++; if (!(c)) { bad++; printf("FAIL "); printf(__VA_ARGS__); printf("\n"); } } while (0)
static long fx(void *a, int op, unsigned v, void *t, void *b, unsigned v3) { return syscall(SYS_futex, a, op | FUTEX_PRIVATE_FLAG, v, t, b, v3); }

static _Atomic uint32_t word, other, go;
enum { ADDS = 400000, THREADS = 3 };
static void *adder(void *a) { while (!go) ; for (int i = 0; i < ADDS; i++) word++; return a; }

/* tokens in the low bits; WAIT set while somebody sleeps for several */
#define WAIT 0x80000000u
static _Atomic uint32_t sem, low;
static _Atomic int round_no, stop;
static void release(void) {
    uint32_t old = atomic_fetch_add(&sem, 1);
    if (old & WAIT) fx((void *)&low, FUTEX_WAKE_OP, 1, (void *)(uintptr_t)INT32_MAX, (void *)&sem, FUTEX_OP(FUTEX_OP_ANDN | FUTEX_OP_OPARG_SHIFT, 31, FUTEX_OP_CMP_NE, 0));
}
static void *helper(void *a) {
    for (int r = 1;; r++) {
        while (round_no < r) { if (stop) return a; sched_yield(); }
        release();
    }
}
/* 0, or -1 when no token arrived for two seconds */
static int acquire(uint32_t want) {
    for (;;) {
        uint32_t v = sem;
        if ((v & ~WAIT) >= want) { if (atomic_compare_exchange_weak(&sem, &v, v - want)) return 0; continue; }
        if (!(v & WAIT) && !atomic_compare_exchange_weak(&sem, &v, v | WAIT)) continue;
        struct timespec t = { 2, 0 };
        if (fx((void *)&sem, FUTEX_WAIT, v | WAIT, &t, 0, 0) == -1 && errno == ETIMEDOUT) return -1;
    }
}

int main(void) {
    /* what each operation does, and its signed arguments */
    struct { int op, arg, cmp, cmparg; uint32_t from, to; } t[] = {
        { FUTEX_OP_SET, 5, FUTEX_OP_CMP_EQ, 1, 1, 5 }, { FUTEX_OP_ADD, 7, FUTEX_OP_CMP_EQ, 1, 1, 8 }, { FUTEX_OP_ADD, -1, FUTEX_OP_CMP_LT, 0, 9, 8 },
        { FUTEX_OP_OR, 6, FUTEX_OP_CMP_EQ, 1, 1, 7 }, { FUTEX_OP_ANDN, 3, FUTEX_OP_CMP_EQ, 7, 7, 4 }, { FUTEX_OP_XOR, 3, FUTEX_OP_CMP_EQ, 1, 1, 2 },
        { FUTEX_OP_OR | FUTEX_OP_OPARG_SHIFT, 31, FUTEX_OP_CMP_EQ, 1, 1, 0x80000001u },
    };
    for (unsigned i = 0; i < sizeof t / sizeof *t; i++) {
        word = t[i].from;
        long r = fx((void *)&other, FUTEX_WAKE_OP, 1, (void *)1, (void *)&word, FUTEX_OP(t[i].op, (t[i].arg & 0xfff), t[i].cmp, (t[i].cmparg & 0xfff)));
        CHECK(r == 0 && word == t[i].to, "operation %d: %ld, %#x instead of %#x", i, r, word, t[i].to);
    }
    /* threads add while the kernel sets and clears the top bit */
    pthread_t th[THREADS + 1];
    word = 0;
    for (int i = 0; i < THREADS; i++) pthread_create(&th[i], 0, adder, 0);
    go = 1;
    long ops = 0;
    while ((word & 0x7fffffff) < ADDS * THREADS / 10 * 9 && ops < 3000000) {
        fx((void *)&other, FUTEX_WAKE_OP, 1, (void *)1, (void *)&word, FUTEX_OP(ops & 1 ? FUTEX_OP_ANDN | FUTEX_OP_OPARG_SHIFT : FUTEX_OP_OR | FUTEX_OP_OPARG_SHIFT, 31, FUTEX_OP_CMP_EQ, 0));
        ops++;
    }
    for (int i = 0; i < THREADS; i++) pthread_join(th[i], 0);
    CHECK((word & 0x7fffffff) == ADDS * THREADS, "%u of %u additions left after %ld kernel operations", word & 0x7fffffff, ADDS * THREADS, ops);
    /* a main thread waits for all its helpers, over and over */
    for (int i = 0; i < THREADS; i++) pthread_create(&th[i], 0, helper, 0);
    int r = 0;
    for (; r < 20000; r++) { round_no = r + 1; if (acquire(THREADS)) break; }
    CHECK(r == 20000, "semaphore stuck in round %d with %#x", r, sem);
    stop = 1;
    if (bad) printf("FUTEX-BAD %d of %d\n", bad, n); else printf("FUTEX-OK %d/%d, %ld kernel operations\n", n, n, ops);
    return bad != 0;
}
