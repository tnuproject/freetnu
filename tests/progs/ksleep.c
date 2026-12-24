// Processes that sleep inside the kernel (kernel/src/kthread.rs), through the
// self-test file /proc/sys/kernel/kthread_test:
//   - the FPU/SSE registers of a task survive a sleep in the kernel while
//     other tasks use the same CPU's registers
//   - SIGKILL ends a task asleep in the kernel only at the system call
//     boundary: at once if the sleep can be interrupted, after it if not
//   - a signal with a handler ends an interruptible sleep with EINTR
//   - exit_group waits for a thread that sleeps in the kernel
//   ksleep            all of the above        ksleep run N    the kernel's own test
// tests/progs/build.sh, tests/qemu/kthread.txt
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

#define FILE_ "/proc/sys/kernel/kthread_test"
static int fails;
#define CHECK(c, ...) do { if (!(c)) { fails++; printf("FAIL: " __VA_ARGS__); printf("\n"); } } while (0)

static long ms(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec * 1000 + t.tv_nsec / 1000000; }

static long cmd(const char *s) {
    int fd = open(FILE_, O_WRONLY);
    if (fd < 0) { perror(FILE_); exit(2); }
    long r = write(fd, s, strlen(s));
    if (r < 0) r = -errno;
    close(fd);
    return r;
}

// write(fd, buf, len) with every XMM register loaded before and stored after,
// in one piece of assembly: the compiler has no chance to use them in between
static long write_keeping_xmm(int fd, const char *buf, long len, uint64_t in[32], uint64_t out[32]) {
    register uint64_t *pin __asm__("r12") = in;
    register uint64_t *pout __asm__("r13") = out;
    long r;
    __asm__ volatile(
        "movdqu 0(%%r12), %%xmm0\n movdqu 16(%%r12), %%xmm1\n movdqu 32(%%r12), %%xmm2\n movdqu 48(%%r12), %%xmm3\n"
        "movdqu 64(%%r12), %%xmm4\n movdqu 80(%%r12), %%xmm5\n movdqu 96(%%r12), %%xmm6\n movdqu 112(%%r12), %%xmm7\n"
        "movdqu 128(%%r12), %%xmm8\n movdqu 144(%%r12), %%xmm9\n movdqu 160(%%r12), %%xmm10\n movdqu 176(%%r12), %%xmm11\n"
        "movdqu 192(%%r12), %%xmm12\n movdqu 208(%%r12), %%xmm13\n movdqu 224(%%r12), %%xmm14\n movdqu 240(%%r12), %%xmm15\n"
        "syscall\n"
        "movdqu %%xmm0, 0(%%r13)\n movdqu %%xmm1, 16(%%r13)\n movdqu %%xmm2, 32(%%r13)\n movdqu %%xmm3, 48(%%r13)\n"
        "movdqu %%xmm4, 64(%%r13)\n movdqu %%xmm5, 80(%%r13)\n movdqu %%xmm6, 96(%%r13)\n movdqu %%xmm7, 112(%%r13)\n"
        "movdqu %%xmm8, 128(%%r13)\n movdqu %%xmm9, 144(%%r13)\n movdqu %%xmm10, 160(%%r13)\n movdqu %%xmm11, 176(%%r13)\n"
        "movdqu %%xmm12, 192(%%r13)\n movdqu %%xmm13, 208(%%r13)\n movdqu %%xmm14, 224(%%r13)\n movdqu %%xmm15, 240(%%r13)\n"
        : "=a"(r)
        : "a"(1L), "D"((long)fd), "S"(buf), "d"(len), "r"(pin), "r"(pout)
        : "rcx", "r11", "memory", "xmm0", "xmm1", "xmm2", "xmm3", "xmm4", "xmm5", "xmm6", "xmm7", "xmm8", "xmm9", "xmm10", "xmm11", "xmm12", "xmm13", "xmm14", "xmm15");
    return r;
}

static void noise(void) {
    // other tasks on the CPUs: every register of theirs holds something else
    volatile double x = 1.0;
    uint64_t junk[32], back[32];
    for (unsigned i = 0;; i++) {
        for (int k = 0; k < 32; k++) junk[k] = 0xdead0000beef0000ull + i * 31 + k;
        x = x * 1.0000001 + i;
        write_keeping_xmm(-1, "", 0, junk, back);
    }
}

static void fpu_test(void) {
    pid_t kids[6];
    for (int i = 0; i < 6; i++) { kids[i] = fork(); if (kids[i] == 0) noise(); }
    int fd = open(FILE_, O_WRONLY);
    uint64_t in[32], out[32];
    int bad = 0;
    long t0 = ms();
    for (int round = 0; round < 40; round++) {
        for (int k = 0; k < 32; k++) in[k] = 0x0123456789abcdefull * (k + 1) + round;
        memset(out, 0, sizeof out);
        long r = write_keeping_xmm(fd, "sleep 25", 8, in, out);
        if (r != 8) { CHECK(0, "sleep in the kernel returned %ld", r); break; }
        if (memcmp(in, out, sizeof in)) bad++;
    }
    long el = ms() - t0;
    close(fd);
    for (int i = 0; i < 6; i++) { kill(kids[i], SIGKILL); waitpid(kids[i], 0, 0); }
    CHECK(bad == 0, "XMM registers changed over a sleep in the kernel (%d of 40 rounds)", bad);
    CHECK(el >= 40 * 25, "40 sleeps of 25 ms took only %ld ms", el);
    printf("fpu: 40 sleeps in the kernel with 6 noisy tasks, %ld ms, %d corrupted\n", el, bad);
}

static void kill_test(const char *what, long sleep_ms, long min_ms, long max_ms) {
    char c[64];
    snprintf(c, sizeof c, "%s %ld", what, sleep_ms);
    long t0 = ms();
    pid_t p = fork();
    if (p == 0) { cmd(c); _exit(7); }
    usleep(200 * 1000);
    kill(p, SIGKILL);
    int st = 0;
    waitpid(p, &st, 0);
    long el = ms() - t0;
    CHECK(WIFSIGNALED(st) && WTERMSIG(st) == SIGKILL, "%s: child ended with status %#x, not by SIGKILL", what, st);
    CHECK(el >= min_ms && el <= max_ms, "%s %ld: killed child was gone after %ld ms (expected %ld..%ld)", what, sleep_ms, el, min_ms, max_ms);
    printf("kill: %s %ld ms, SIGKILL at 200 ms, gone after %ld ms, status %#x\n", what, sleep_ms, el, st);
}

static volatile int got;
static void handler(int s) { (void)s; got = 1; }

static void eintr_test(void) {
    int pfd[2];
    if (pipe(pfd)) exit(2);
    pid_t p = fork();
    if (p == 0) {
        struct sigaction sa = { .sa_handler = handler };
        sigaction(SIGUSR1, &sa, 0);
        long t0 = ms();
        long r = cmd("isleep 5000");
        long el = ms() - t0;
        // the handler runs on the way out of the system call
        _exit(r == -EINTR && got && el < 3000 ? 0 : r == -EINTR ? 3 : 4);
    }
    usleep(300 * 1000);
    kill(p, SIGUSR1);
    int st = 0;
    waitpid(p, &st, 0);
    CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 0, "interruptible sleep with a handler: child status %#x", st);
    printf("eintr: signal with a handler ended the sleep, status %#x\n", st);
}

static void *sleeper(void *a) { (void)a; cmd("sleep 1200"); return 0; }

static void group_test(void) {
    long t0 = ms();
    pid_t p = fork();
    if (p == 0) {
        pthread_t t;
        pthread_create(&t, 0, sleeper, 0);
        usleep(200 * 1000);
        _exit(5); // exit_group while the other thread sleeps in the kernel
    }
    int st = 0;
    waitpid(p, &st, 0);
    long el = ms() - t0;
    CHECK(WIFEXITED(st) && WEXITSTATUS(st) == 5, "exit_group with a sleeping thread: status %#x", st);
    CHECK(el >= 1100 && el < 4000, "exit_group with a thread asleep for 1200 ms returned to the parent after %ld ms", el);
    printf("group: exit_group at 200 ms, thread asleep in the kernel for 1200 ms, parent saw the exit after %ld ms\n", el);
}

int main(int argc, char **argv) {
    setvbuf(stdout, 0, _IONBF, 0);
    if (argc > 2 && !strcmp(argv[1], "run")) {
        char c[64], buf[512];
        snprintf(c, sizeof c, "run %s", argv[2]);
        long r = cmd(c);
        int fd = open(FILE_, O_RDONLY);
        long n = read(fd, buf, sizeof buf - 1);
        buf[n > 0 ? n : 0] = 0;
        printf("%s", buf);
        return r > 0 && !strncmp(buf, "PASS", 4) ? 0 : 1;
    }
    fpu_test();
    kill_test("sleep", 1500, 1400, 4000);   // not before the sleep is over
    kill_test("isleep", 5000, 150, 1500);   // at once
    eintr_test();
    group_test();
    printf(fails ? "ksleep: %d FAILED\n" : "ksleep: all passed\n", fails);
    return fails != 0;
}
