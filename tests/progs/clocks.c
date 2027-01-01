/* clocks: is time the same on every processor? A thread on each one takes the
 * latest time anybody has seen, reads the clock itself, and must not get less.
 * tests/qemu/clocks.txt */
#define _GNU_SOURCE
#include <pthread.h>
#include <sys/timex.h>
#include <sched.h>
#include <stdatomic.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <time.h>
#include <unistd.h>
#include <x86intrin.h>
enum { MONO, REAL, TSC, KINDS };
static const char *const names[KINDS] = { "monotonic", "realtime", "rdtsc" };
static _Atomic unsigned long long latest[KINDS];
static _Atomic long long back[KINDS];
static _Atomic int go;
static unsigned long long rd(int k) {
    struct timespec t;
    if (k == TSC) { _mm_mfence(); _mm_lfence(); return __rdtsc(); }
    clock_gettime(k == MONO ? CLOCK_MONOTONIC : CLOCK_REALTIME, &t);
    return t.tv_sec * 1000000000ull + t.tv_nsec;
}
static void *look(void *a) {
    cpu_set_t s; CPU_ZERO(&s); CPU_SET((long)a, &s);
    if (sched_setaffinity(0, sizeof s, &s)) perror("sched_setaffinity");
    go++;
    while (go < sysconf(_SC_NPROCESSORS_ONLN)) ;
    for (int n = 0; n < 60000; n++) for (int k = 0; k < KINDS; k++) {
        unsigned long long seen = latest[k], t = rd(k);
        long long d = seen - t, was = back[k];
        while (d > was && !atomic_compare_exchange_weak(&back[k], &was, d)) ;
        while (t > seen && !atomic_compare_exchange_weak(&latest[k], &seen, t)) ;
    }
    return 0;
}
int main(void) {
    long n = sysconf(_SC_NPROCESSORS_ONLN);
    pthread_t t[64];
    int bad = 0;
    for (long i = 0; i < n; i++) pthread_create(&t[i], 0, look, (void *)i);
    for (long i = 0; i < n; i++) pthread_join(t[i], 0);
    for (int k = 0; k < KINDS; k++) {
        /* rdtsc itself: the processors agree to within a few hundred ns */
        int ok = back[k] <= (k == TSC ? 20000 : 0);
        printf("%s: %s, at most %lld back on %ld processors\n", names[k], ok ? "ok" : "BAD", (long long)back[k], n);
        bad |= !ok;
    }
    /* how chrony finds out whether the clock can jump (test_step_offset): a jump, be it by nothing, makes the error the largest */
    struct timex c = { .modes = MOD_MAXERROR }; int ok = adjtimex(&c) >= 0 && c.maxerror == 0;
    c.modes = ADJ_SETOFFSET | ADJ_NANO; c.time.tv_sec = 0; c.time.tv_usec = 0;
    if (adjtimex(&c) < 0 || c.maxerror < 100000 || !(c.status & STA_UNSYNC)) ok = 0;
    printf("chrony's question: %s\n", ok ? "ok" : "BAD"); bad |= !ok;
    puts(bad ? "CLOCKS-BAD" : "CLOCKS-OK");
    return bad;
}
