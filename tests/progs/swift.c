// Calls that go without the kernel lock (kernel/src/swift.rs): what they say,
// that nobody sleeps on, and that nothing breaks when a program ends, closes
// or unmaps what another of its threads is using.
#define _GNU_SOURCE
#include <errno.h>
#include <fcntl.h>
#include <poll.h>
#include <pthread.h>
#include <signal.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include <sys/epoll.h>
#include <sys/eventfd.h>
#include <sys/mman.h>
#include <sys/prctl.h>
#include <sys/syscall.h>
#include <sys/time.h>
#include <sys/wait.h>
#include <time.h>
#include <unistd.h>

static int wrong;
static void ok(int c, const char *what) { if (!c) { wrong++; printf("WRONG %s (errno %d %s)\n", what, errno, strerror(errno)); fflush(stdout); } }
static double now(void) { struct timespec t; clock_gettime(CLOCK_MONOTONIC, &t); return t.tv_sec + t.tv_nsec / 1e9; }
static unsigned rnd(void) { static __thread unsigned s; if (!s) s = 12345 + (unsigned)syscall(SYS_gettid); s = s * 1103515245 + 12345; return s >> 8; }

static void numbers(void) {
    pid_t me = getpid();
    int up[2], down[2]; char b;
    ok(!pipe(up) && !pipe(down), "pipe");
    pid_t c = fork();
    if (!c) {
        int bad = 0;
        bad |= syscall(SYS_getpid) != (long)syscall(SYS_gettid) || syscall(SYS_getppid) != me;
        write(up[1], "a", 1); read(down[0], &b, 1);
        bad |= (getpgrp() != getpid()) << 1;            // the parent did that
        ok(!setresuid(1000, 1001, 0), "setresuid");
        bad |= (syscall(SYS_getuid) != 1000 || syscall(SYS_geteuid) != 1001) << 2;
        setresuid(0, 0, 0);
        pid_t g = fork();
        if (!g) {
            // its parent goes: somebody else is the parent then
            pid_t p = getppid();
            for (int i = 0; i < 2000 && getppid() == p; i++) usleep(1000);
            _exit(getppid() == p);
        }
        int st; (void)st;
        write(up[1], bad ? "x" : "b", 1);
        _exit(bad);
    }
    ok(read(up[0], &b, 1) == 1 && b == 'a', "child says a");
    ok(!setpgid(c, c), "setpgid");
    write(down[1], "g", 1);
    int st; ok(waitpid(c, &st, 0) == c && st == 0, "numbers of the child");
    struct timespec a, d; ok(!syscall(SYS_clock_gettime, CLOCK_MONOTONIC, &a) && !syscall(SYS_clock_gettime, CLOCK_MONOTONIC, &d) && (d.tv_sec > a.tv_sec || d.tv_nsec >= a.tv_nsec), "clock");
    errno = 0; ok(syscall(SYS_clock_gettime, CLOCK_MONOTONIC, (void *)8) == -1 && errno == EFAULT, "clock to nowhere");
    close(up[0]); close(up[1]); close(down[0]); close(down[1]);
}

static void files(void) {
    char name[] = "/tmp/swift-XXXXXX";
    int f = mkstemp(name); unlink(name);
    static char w[300000], r[300000];
    for (unsigned i = 0; i < sizeof w; i++) w[i] = i * 7 + i / 251;
    ok(write(f, w, sizeof w) == sizeof w, "write a file");
    ok(lseek(f, 0, SEEK_CUR) == sizeof w && lseek(f, 0, SEEK_END) == sizeof w && lseek(f, 0, SEEK_SET) == 0, "lseek");
    errno = 0; ok(lseek(f, -1, SEEK_SET) == -1 && errno == EINVAL, "lseek before the start");
    for (int k = 0; k < 3000; k++) {
        size_t at = rnd() % sizeof w, n = rnd() % (k & 7 ? 200 : 20000);
        size_t want = n < sizeof w - at ? n : sizeof w - at;
        if (k & 1) ok(pread(f, r, n, at) == (ssize_t)want && !memcmp(r, w + at, want), "pread");
        else { lseek(f, at, SEEK_SET); ok(read(f, r, n) == (ssize_t)want && !memcmp(r, w + at, want) && lseek(f, 0, SEEK_CUR) == (off_t)(at + want), "read"); }
    }
    ok(pread(f, r, 10, sizeof w) == 0 && pread(f, r, 10, 1l << 40) == 0, "read past the end");
    // into pages that are not there yet, only readable, not there at all
    char *m = mmap(0, 16384, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    ok(pread(f, m + 100, 9000, 5) == 9000 && !memcmp(m + 100, w + 5, 9000), "read into fresh pages");
    mprotect(m + 4096, 4096, PROT_READ);
    errno = 0; ssize_t n = pread(f, m, 16384, 0); ok(n == -1 && errno == EFAULT || n > 0 && n <= 4096, "read over a page that cannot be written");
    munmap(m + 8192, 4096);
    errno = 0; ok(pread(f, m + 8192, 100, 0) == -1 && errno == EFAULT, "read to nowhere");
    errno = 0; ok(read(f, (void *)0xffff800000000000, 100) == -1 && errno == EFAULT, "read into the kernel");
    errno = 0; ok(read(99, r, 1) == -1 && errno == EBADF, "no such descriptor");
    int o = open("/dev/null", O_WRONLY); errno = 0; ok(read(o, r, 1) == -1 && errno == EBADF && write(o, r, 5) == 5, "null");
    int z = open("/dev/zero", O_RDONLY); memset(r, 1, 5000); ok(read(z, r + 1, 4990) == 4990 && r[0] == 1 && r[4991] == 1 && !r[1] && !r[4990] && !memcmp(r + 1, r + 2, 4989), "zero");
    errno = 0; ok(write(z, r, 1) == -1 && errno == EBADF, "write what is open for reading");
    close(o); close(z); close(f);
}

static void pipes(void) {
    int p[2]; ok(!pipe2(p, O_NONBLOCK), "pipe2");
    static unsigned char w[100000], r[200000];
    unsigned in = 0, out = 0, there = 0;
    for (int k = 0; k < 20000; k++) {
        if (rnd() & 1) {
            unsigned n = rnd() % (k & 15 ? 700 : 70000) + 1;
            for (unsigned i = 0; i < n; i++) w[i] = (in + i) * 31 >> 3;
            errno = 0; ssize_t g = write(p[1], w, n);
            if (g < 0) { ok(errno == EAGAIN && 65536 - there < n, "write: EAGAIN"); g = 0; }
            else if (n <= 4096) ok((unsigned)g == n, "a short write is whole");
            in += g; there += g;
        } else {
            unsigned n = rnd() % (k & 15 ? 700 : 70000) + 1;
            errno = 0; ssize_t g = read(p[0], r, n);
            if (g < 0) { ok(errno == EAGAIN && !there, "read: EAGAIN"); continue; }
            ok((unsigned)g == (n < there ? n : there), "read what is there");
            for (ssize_t i = 0; i < g; i++) if (r[i] != (unsigned char)((out + i) * 31 >> 3)) { ok(0, "bytes of the pipe"); break; }
            out += g; there -= g;
        }
    }
    while (read(p[0], r, sizeof r) > 0) {}
    // out of memory that is not there: nothing comes in, nothing is lost
    errno = 0; ok(write(p[1], (void *)4096, 10) == -1 && errno == EFAULT, "write from nowhere");
    ok(write(p[1], "abc", 3) == 3, "write"); errno = 0; ok(read(p[0], (void *)4096, 10) == -1 && errno == EFAULT, "read to nowhere");
    ok(read(p[0], r, 10) == 3 && !memcmp(r, "abc", 3), "it is still there");
    signal(SIGPIPE, SIG_IGN); close(p[0]); errno = 0; ok(write(p[1], "x", 1) == -1 && errno == EPIPE, "EPIPE"); close(p[1]);
    pipe(p); close(p[1]); ok(read(p[0], r, 10) == 0, "the end"); close(p[0]);
    int e = eventfd(3, EFD_NONBLOCK); uint64_t v = 4; ok(write(e, &v, 8) == 8 && read(e, &v, 8) == 8 && v == 7, "eventfd"); errno = 0; ok(read(e, &v, 8) == -1 && errno == EAGAIN, "eventfd empty"); close(e);
}

// back and forth, with every way to wait
static void game(int way, int rounds) {
    int a[2], b[2]; pipe(a); pipe(b);
    double worst = 0, t0 = now();
    pid_t c = fork();
    int in = c ? b[0] : a[0], out = c ? a[1] : b[1], ep = epoll_create1(0);
    struct epoll_event ev = { .events = EPOLLIN | (way == 3 ? EPOLLET : 0) }; epoll_ctl(ep, EPOLL_CTL_ADD, in, &ev);
    if (way == 3) fcntl(in, F_SETFL, O_NONBLOCK);
    for (int i = 0; i < rounds; i++) {
        char x = i;
        if (c) write(out, &x, 1);
        double t = now();
        if (way == 1) { struct pollfd f = { in, POLLIN, 0 }; ok(poll(&f, 1, 5000) == 1, "poll"); }
        if (way >= 2) { ok(epoll_wait(ep, &ev, 1, 5000) == 1, "epoll_wait"); }
        char y; ok(read(in, &y, 1) == 1 && y == x, "the ball");
        t = now() - t; if (t > worst) worst = t;
        if (!c) write(out, &x, 1);
    }
    if (!c) _exit(wrong != 0);
    int st; waitpid(c, &st, 0); ok(st == 0, "the other player");
    printf("way %d: %.1f us each, the longest %.1f ms\n", way, (now() - t0) / rounds * 1e6, worst * 1e3);
    ok(worst < 0.5, "nobody sleeps on");
    close(a[0]); close(a[1]); close(b[0]); close(b[1]); close(ep);
}

static int shared; static volatile int stop; static char *hole;
static void *reads(void *x) { char b[4096]; long n = 0; while (!stop) { ssize_t g = x ? pread(shared, b, 4096, 4096) : read(shared, b, 7); if (g < 0 && errno != EBADF) { ok(0, "read meanwhile"); break; } if (x && g == 4096) for (int i = 0; i < 4096; i += 512) if (b[i] != 'q') { ok(0, "what was read meanwhile"); break; } n++; } return (void *)n; }
static void *closes(void *x) { while (!stop) { int f = open("/tmp/swift-q", O_RDONLY); if (f >= 0) { dup2(f, shared); close(f); } if (x) close(shared); } return 0; }
static void *into(void *x) { (void)x; while (!stop) { ssize_t g = pread(shared, hole, 4096, 0); if (g < 0 && errno != EFAULT) { ok(0, "read into what goes"); break; } } return 0; }
static void *maps(void *x) { (void)x; while (!stop) { mmap(hole, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0); mmap(hole, 4096, PROT_NONE, MAP_PRIVATE | MAP_ANONYMOUS | MAP_FIXED, -1, 0);
    char *n = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0); for (int i = 0; i < 4096; i += 64) if (n[i]) { ok(0, "a fresh page has something in it"); break; } munmap(n, 4096); } return 0; }
static void threads(double secs) {
    int f = open("/tmp/swift-q", O_RDWR | O_CREAT | O_TRUNC, 0600); char q[4096]; memset(q, 'q', 4096); for (int i = 0; i < 16; i++) write(f, q, 4096); close(f);
    shared = open("/tmp/swift-q", O_RDONLY);
    hole = mmap(0, 4096, PROT_READ | PROT_WRITE, MAP_PRIVATE | MAP_ANONYMOUS, -1, 0);
    for (int k = 0; k < 3; k++) {
        pthread_t t[4]; stop = 0;
        pthread_create(&t[0], 0, k == 2 ? into : reads, (void *)1); pthread_create(&t[1], 0, k == 2 ? into : reads, (void *)(long)(k == 0));
        pthread_create(&t[2], 0, k == 2 ? maps : closes, (void *)(long)k); pthread_create(&t[3], 0, k == 2 ? maps : reads, (void *)1);
        usleep(secs * 1e6); stop = 1;
        for (int i = 0; i < 4; i++) pthread_join(t[i], 0);
        shared = open("/tmp/swift-q", O_RDONLY);
    }
    unlink("/tmp/swift-q");
}

static void *spins(void *x) { int *p = x; char b[64]; for (;;) { write(p[1], b, 64); read(p[0], b, 64); syscall(SYS_getppid); } return 0; }
static void ends(int n) {
    for (int i = 0; i < n; i++) {
        int p[2]; pipe2(p, O_NONBLOCK);
        pid_t c = fork();
        if (!c) { pthread_t t; for (int k = 0; k < 3; k++) pthread_create(&t, 0, spins, p); if (i & 1) { usleep(rnd() % 3000); _exit(0); } spins(p); }
        close(p[1]);
        usleep(rnd() % 3000);
        double t = now();
        if (!(i & 1)) kill(c, SIGKILL);
        // when all of its threads are gone the pipe has no writer
        fcntl(p[0], F_SETFL, 0); char b[4096]; while (read(p[0], b, sizeof b) > 0) {}
        int st; ok(waitpid(c, &st, 0) == c, "wait"); ok(now() - t < 2, "the end comes at once"); close(p[0]);
    }
}

static volatile int rang; static void ring(int s) { (void)s; rang++; }
static void signals(void) {
    signal(SIGALRM, ring); struct itimerval v = { { 0, 2000 }, { 0, 2000 } }; setitimer(ITIMER_REAL, &v, 0);
    int p[2]; pipe(p); char b[8]; double t = now(); while (now() - t < 1) { syscall(SYS_getppid); write(p[1], b, 8); read(p[0], b, 8); }
    v.it_value.tv_usec = v.it_interval.tv_usec = 0; setitimer(ITIMER_REAL, &v, 0);
    printf("signals in a second: %d\n", rang); ok(rang > 50, "signals come through");
    // a call that is made again after a signal, and others in the handler
    sigset_t s, o; sigemptyset(&s); sigaddset(&s, SIGUSR1); sigprocmask(SIG_BLOCK, &s, &o); raise(SIGUSR1); signal(SIGUSR1, ring); rang = 0; sigprocmask(SIG_SETMASK, &o, 0); ok(rang == 1, "a signal let in");
}

static void *bump(void *x) { uint64_t v = 1; for (int i = 0; i < 20000; i++) write((int)(long)x, &v, 8); return 0; }
static void counters(void) {
    int e = eventfd(0, 0); pthread_t t[3]; for (int i = 0; i < 3; i++) pthread_create(&t[i], 0, bump, (void *)(long)e);
    uint64_t sum = 0, v; double worst = 0; while (sum < 60000) { double a = now(); if (read(e, &v, 8) != 8) { ok(0, "read a counter"); break; } sum += v; a = now() - a; if (a > worst) worst = a; }
    ok(sum == 60000 && worst < 0.5, "every one is counted"); for (int i = 0; i < 3; i++) pthread_join(t[i], 0); close(e);
}

static double each(int what, int n) {
    int p[2]; pipe(p); int z = open("/dev/zero", O_RDONLY), f = open("/bin/sh", O_RDONLY); static char b[65536]; pread(f, b, 65536, 0);
    double t = now();
    for (int i = 0; i < n; i++) switch (what) {
        case 0: syscall(SYS_getppid); break;
        case 1: read(z, b, 1); break;
        case 2: write(p[1], b, 1); read(p[0], b, 1); break;
        case 3: pread(f, b, 4096, 4096 * (i & 7)); break;
        case 4: write(p[1], b, 65536); read(p[0], b, 65536); break;
    }
    t = (now() - t) / n * 1e9; close(p[0]); close(p[1]); close(z); close(f); return t;
}

int main(int n, char **v) {
    double secs = n > 1 ? atof(v[1]) : 1; int rounds = secs * 2000;
    printf("swift: "); const char *names[] = { "getppid", "read-1", "pipe-write-read", "pread-4K", "pipe-64K" };
    for (int i = 0; i < 5; i++) printf("%s %.0f ns  ", names[i], each(i, i == 4 ? 2000 : 20000)); printf("\n"); fflush(stdout);
    numbers(); printf("numbers\n"); fflush(stdout);
    files(); printf("files\n"); fflush(stdout);
    pipes(); printf("pipes\n"); fflush(stdout);
    for (int i = 0; i < 4; i++) { game(i, rounds); fflush(stdout); }
    counters(); printf("counters\n"); fflush(stdout);
    signals(); fflush(stdout);
    threads(secs); printf("threads\n"); fflush(stdout);
    ends(secs * 40); printf("ends\n");
    printf("swift: %d wrong\n", wrong);
    return wrong != 0;
}
